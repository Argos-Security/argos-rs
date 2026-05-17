use std::collections::HashMap;
use std::time::{Duration, Instant};

use log::{debug, warn};
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use tokio::sync::RwLock;

#[derive(Debug, Clone, Serialize)]
pub struct SdkValidationViolation {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    pub message: String,
    pub severity: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct SdkValidationResult {
    pub valid: bool,
    pub route_matched: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matched_path: Option<String>,
    pub violations: Vec<SdkValidationViolation>,
}

#[derive(Debug, Clone)]
struct CompiledPath {
    template: String,
    regex: Regex,
    operations: HashMap<String, Value>,
}

struct Cache {
    paths: Option<Vec<CompiledPath>>,
    last_fetch: Option<Instant>,
}

/// Fetches the Argos OpenAPI document from `/api/v1/spec`, caches it for an
/// hour, and validates outbound payloads locally. Mirrors the Go reference
/// implementation. Always fails open.
pub struct SpecValidator {
    base_url: String,
    api_key: String,
    http: reqwest::Client,
    ttl: Duration,
    cache: RwLock<Cache>,
}

impl SpecValidator {
    pub fn new(base_url: impl Into<String>, api_key: impl Into<String>, http: reqwest::Client) -> Self {
        Self::with_ttl(base_url, api_key, http, Duration::from_secs(3600))
    }

    pub fn with_ttl(
        base_url: impl Into<String>,
        api_key: impl Into<String>,
        http: reqwest::Client,
        ttl: Duration,
    ) -> Self {
        let base = base_url.into();
        Self {
            base_url: base.trim_end_matches('/').to_string(),
            api_key: api_key.into(),
            http,
            ttl,
            cache: RwLock::new(Cache { paths: None, last_fetch: None }),
        }
    }

    pub async fn is_loaded(&self) -> bool {
        self.cache.read().await.paths.is_some()
    }

    pub async fn path_count(&self) -> usize {
        self.cache
            .read()
            .await
            .paths
            .as_ref()
            .map(|v| v.len())
            .unwrap_or(0)
    }

    pub async fn last_fetch(&self) -> Option<Instant> {
        self.cache.read().await.last_fetch
    }

    /// Eagerly fetch the spec. Errors are swallowed.
    pub async fn initialize(&self) {
        if let Err(e) = self.fetch_and_load().await {
            warn!("[Argos-SDK] Spec validator will retry/initialize on demand: {e}");
        }
    }

    async fn fetch_and_load(&self) -> Result<(), String> {
        let url = format!("{}/api/v1/spec", self.base_url);
        let res = self
            .http
            .get(&url)
            .header("X-API-Key", &self.api_key)
            .header("Content-Type", "application/json")
            .send()
            .await
            .map_err(|e| format!("failed to fetch spec: {e}"))?;

        if !res.status().is_success() {
            return Err(format!("failed to fetch spec: status {}", res.status()));
        }

        let envelope: Value = res
            .json()
            .await
            .map_err(|e| format!("failed to parse spec envelope: {e}"))?;

        let raw = envelope
            .get("spec")
            .ok_or_else(|| "fetched empty openapi spec".to_string())?;

        let spec: Value = match raw {
            Value::String(s) => {
                if s.is_empty() {
                    return Err("fetched empty openapi spec".to_string());
                }
                serde_json::from_str(s).map_err(|e| format!("failed to parse spec: {e}"))?
            }
            other => other.clone(),
        };

        let mut compiled = Vec::new();
        if let Some(paths) = spec.get("paths").and_then(|v| v.as_object()) {
            for (template, item) in paths {
                let regex_pattern = template_to_regex(template);
                let regex = Regex::new(&regex_pattern)
                    .map_err(|e| format!("invalid path pattern {template}: {e}"))?;
                let mut operations = HashMap::new();
                if let Some(obj) = item.as_object() {
                    for (op_name, op_value) in obj {
                        operations.insert(op_name.to_lowercase(), op_value.clone());
                    }
                }
                compiled.push(CompiledPath {
                    template: template.clone(),
                    regex,
                    operations,
                });
            }
        }

        let count = compiled.len();
        let mut cache = self.cache.write().await;
        cache.paths = Some(compiled);
        cache.last_fetch = Some(Instant::now());
        debug!("[Argos-SDK] OpenAPI spec loaded ({count} paths)");
        Ok(())
    }

    async fn ensure_fresh(&self) {
        let stale = {
            let cache = self.cache.read().await;
            cache.paths.is_none()
                || cache
                    .last_fetch
                    .map(|t| t.elapsed() > self.ttl)
                    .unwrap_or(true)
        };
        if !stale {
            return;
        }

        if let Err(e) = self.fetch_and_load().await {
            warn!("[Argos-SDK] Background spec refresh failed: {e}");
            // Defer next attempt by 5 minutes
            let backoff = self.ttl.saturating_sub(Duration::from_secs(300));
            let mut cache = self.cache.write().await;
            cache.last_fetch = Some(Instant::now() - backoff);
        }
    }

    /// Validate a single outbound request. Returns `None` when the spec is
    /// not loaded (i.e. validation skipped).
    pub async fn validate(
        &self,
        method: &str,
        path: &str,
        _headers: &HashMap<String, String>,
        _query: &HashMap<String, String>,
        body: Option<&str>,
    ) -> Option<SdkValidationResult> {
        self.ensure_fresh().await;

        let cache = self.cache.read().await;
        let paths = cache.paths.as_ref()?;
        let normalized_method = method.to_lowercase();

        let matched = paths.iter().find(|p| p.regex.is_match(path));
        let matched = match matched {
            Some(m) => m,
            None => {
                return Some(SdkValidationResult {
                    valid: false,
                    route_matched: false,
                    matched_path: None,
                    violations: vec![SdkValidationViolation {
                        kind: "UNKNOWN_ROUTE".to_string(),
                        field: None,
                        message: "No route matched in spec".to_string(),
                        severity: 80,
                    }],
                });
            }
        };

        let operation = matched.operations.get(&normalized_method);
        let operation = match operation {
            Some(o) => o,
            None => {
                return Some(SdkValidationResult {
                    valid: false,
                    route_matched: true,
                    matched_path: Some(matched.template.clone()),
                    violations: vec![SdkValidationViolation {
                        kind: "UNKNOWN_ROUTE".to_string(),
                        field: None,
                        message: format!(
                            "Method {} not allowed for {}",
                            method.to_uppercase(),
                            matched.template
                        ),
                        severity: 80,
                    }],
                });
            }
        };

        let mut violations = Vec::new();
        let has_json_body = operation
            .get("requestBody")
            .and_then(|rb| rb.get("content"))
            .and_then(|c| c.get("application/json"))
            .is_some();

        if has_json_body {
            if let Some(b) = body {
                if !b.is_empty() {
                    if let Err(e) = serde_json::from_str::<Value>(b) {
                        violations.push(SdkValidationViolation {
                            kind: "INVALID_BODY".to_string(),
                            field: None,
                            message: format!("Body is not valid JSON: {e}"),
                            severity: 50,
                        });
                    }
                }
            }
        }

        Some(SdkValidationResult {
            valid: violations.is_empty(),
            route_matched: true,
            matched_path: Some(matched.template.clone()),
            violations,
        })
    }
}

fn template_to_regex(template: &str) -> String {
    let param_re = Regex::new(r"\{[^}]+\}").unwrap();
    let pattern = param_re.replace_all(template, "([^/]+)");
    format!("^{pattern}$")
}
