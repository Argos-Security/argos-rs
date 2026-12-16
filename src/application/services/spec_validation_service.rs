use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::RwLock;

use crate::domain::validation::{OpenApiSpec, OpenApiValidator, SdkValidationResult};
use crate::ports::outbound::{Clock, Diagnostics, SpecSource, SystemClock};

struct Cache {
    spec: Option<OpenApiSpec>,
    last_fetch: Option<Instant>,
}

/// Application-level service: owns the cached [OpenApiSpec] (refreshed via
/// [SpecSource] with the configured TTL) and delegates pure validation to
/// [OpenApiValidator]. Fails open — fetch/parse errors yield `None` from
/// `validate` (callers treat as "skipped").
pub struct SpecValidationService {
    source: Arc<dyn SpecSource>,
    clock: Arc<dyn Clock>,
    diag: Arc<dyn Diagnostics>,
    ttl: Duration,
    cache: RwLock<Cache>,
}

impl SpecValidationService {
    pub fn new(
        source: Arc<dyn SpecSource>,
        clock: Option<Arc<dyn Clock>>,
        diag: Arc<dyn Diagnostics>,
        ttl: Duration,
    ) -> Self {
        Self {
            source,
            clock: clock.unwrap_or_else(|| Arc::new(SystemClock)),
            diag,
            ttl,
            cache: RwLock::new(Cache {
                spec: None,
                last_fetch: None,
            }),
        }
    }

    pub async fn is_loaded(&self) -> bool {
        self.cache.read().await.spec.is_some()
    }
    pub async fn path_count(&self) -> usize {
        self.cache
            .read()
            .await
            .spec
            .as_ref()
            .map(|s| s.paths.len())
            .unwrap_or(0)
    }
    pub async fn last_fetch(&self) -> Option<Instant> {
        self.cache.read().await.last_fetch
    }

    /// Eagerly fetch the spec. Errors are swallowed.
    pub async fn initialize(&self) {
        if let Err(e) = self.fetch_and_load().await {
            self.diag.warn(&format!(
                "[Argos-SDK] Spec validator will retry/initialize on demand: {e}"
            ));
        }
    }

    /// Validate a single outbound request. Returns `None` when no spec is
    /// loaded (validation skipped).
    pub async fn validate(
        &self,
        method: &str,
        path: &str,
        headers: &HashMap<String, String>,
        query: &HashMap<String, String>,
        body: Option<&str>,
    ) -> Option<SdkValidationResult> {
        self.ensure_fresh().await;
        let cache = self.cache.read().await;
        let spec = cache.spec.as_ref()?;
        Some(OpenApiValidator::validate(
            spec, method, path, headers, query, body,
        ))
    }

    async fn ensure_fresh(&self) {
        let now = self.clock.now();
        let stale = {
            let c = self.cache.read().await;
            c.spec.is_none()
                || c.last_fetch
                    .map(|t| now.saturating_duration_since(t) > self.ttl)
                    .unwrap_or(true)
        };
        if !stale {
            return;
        }
        if let Err(e) = self.fetch_and_load().await {
            self.diag
                .warn(&format!("[Argos-SDK] Background spec refresh failed: {e}"));
            let backoff = self.ttl.saturating_sub(Duration::from_secs(300));
            let mut c = self.cache.write().await;
            c.last_fetch = Some(now - backoff);
        }
    }

    async fn fetch_and_load(&self) -> Result<(), String> {
        let raw = self
            .source
            .fetch()
            .await?
            .ok_or_else(|| "fetched empty openapi spec".to_string())?;
        let parsed = OpenApiSpec::parse(&raw)?;
        let count = parsed.paths.len();
        let mut c = self.cache.write().await;
        c.spec = Some(parsed);
        c.last_fetch = Some(self.clock.now());
        self.diag
            .info(&format!("[Argos-SDK] OpenAPI spec loaded ({count} paths)"));
        Ok(())
    }
}
