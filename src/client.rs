use std::collections::HashMap;
use std::sync::Arc;
use std::collections::VecDeque;

use serde_json::{json, Value};
use tokio::sync::Mutex;
use log::{warn, debug};

use crate::config::ArgosConfig;
use crate::core::{BlocklistCache, CircuitBreaker, RetryCalculator};
use crate::errors::ArgosError;
use crate::models::{BlocklistEntry, BlockStatus, Decision, Event};
use crate::validation::{validate_metadata, SpecValidator};

type Payload  = HashMap<String, Value>;
type Metadata = HashMap<String, String>;

struct QueuedEvent {
    payload:  Payload,
    metadata: Metadata,
}

/// Inner shared state — wrapped in `Arc` so `ArgosClient` is cheap to clone.
struct Inner {
    config:          ArgosConfig,
    environment_id:  std::sync::RwLock<Option<String>>,
    http:            reqwest::Client,
    circuit_breaker: Mutex<CircuitBreaker>,
    blocklist_cache: Mutex<BlocklistCache>,
    event_queue:     Mutex<VecDeque<QueuedEvent>>,
    retry:           RetryCalculator,
    spec_validator:  SpecValidator,
}

/// The main Argos SDK client.  Clone is O(1) — all state is reference-counted.
#[derive(Clone)]
pub struct ArgosClient {
    inner: Arc<Inner>,
}

impl ArgosClient {
    // ──────────────────────────────────────────────────────────────────────
    // Constructor
    // ──────────────────────────────────────────────────────────────────────

    pub async fn new(config: ArgosConfig) -> Result<Self, ArgosError> {
        let http = reqwest::Client::builder()
            .timeout(config.timeout)
            .build()?;

        let cb  = CircuitBreaker::new(config.circuit_breaker_threshold, config.circuit_breaker_timeout);
        let blc = BlocklistCache::new(config.blocklist_cache_ttl);
        let rc  = RetryCalculator::new(&config);
        let sv  = SpecValidator::new(config.base_url.clone(), config.api_key.clone(), http.clone());

        let env_id = config.environment_id.clone();
        let client = Self {
            inner: Arc::new(Inner {
                http,
                circuit_breaker: Mutex::new(cb),
                blocklist_cache: Mutex::new(blc),
                event_queue: Mutex::new(VecDeque::new()),
                retry: rc,
                spec_validator: sv,
                environment_id: std::sync::RwLock::new(env_id),
                config,
            }),
        };

        // Auto-detect environment_id
        client.initialize().await;
        // Eagerly fetch the OpenAPI spec in the background
        let bg = client.clone();
        tokio::spawn(async move { bg.inner.spec_validator.initialize().await });
        Ok(client)
    }

    pub fn spec_validator(&self) -> &SpecValidator {
        &self.inner.spec_validator
    }

    pub fn config(&self) -> &ArgosConfig {
        &self.inner.config
    }

    // ──────────────────────────────────────────────────────────────────────
    // Initialise — fetches environment_id from /api/v1/me
    // ──────────────────────────────────────────────────────────────────────

    pub async fn initialize(&self) {
        if self.inner.environment_id.read().unwrap().is_some() {
            return;
        }
        match self.raw_request(reqwest::Method::GET, "/api/v1/me", None).await {
            Ok(body) => {
                if let Some(eid) = body.get("environment_id").and_then(|v| v.as_str()) {
                    *self.inner.environment_id.write().unwrap() = Some(eid.to_string());
                    debug!("[Argos] environment_id: {}", eid);
                }
            }
            Err(e) => warn!("[Argos] initialize() failed: {}", e),
        }
    }

    // ──────────────────────────────────────────────────────────────────────
    // Ingest
    // ──────────────────────────────────────────────────────────────────────

    pub async fn ingest(
        &self,
        payload:  Payload,
        metadata: Option<Metadata>,
    ) -> Result<Event, ArgosError> {
        if self.inner.circuit_breaker.lock().await.is_open() {
            return Err(ArgosError::CircuitOpen);
        }

        let mut meta = self.normalize_metadata(&payload, metadata);
        validate_metadata(&meta)?;
        self.validate_spec_locally(&payload, &mut meta).await;

        let body = json!({ "payload": payload, "metadata": meta });

        // Make raw request — handle 403 as BLOCK (not an auth error)
        let (status, text) = self.raw_request_text(reqwest::Method::POST, "/api/v1/ingest", Some(body)).await?;

        let mut event = if status == 403 {
            // 403 = BLOCK verdict from the ML engine — NOT an auth failure
            let mut ev = serde_json::from_str::<Event>(&text).unwrap_or_default();
            if ev.get_verdict().is_empty() {
                ev.signal = Some("BLOCK".to_string());
            }
            ev
        } else if status.is_success() {
            serde_json::from_str::<Event>(&text)?
        } else {
            return Err(self.status_to_error(status, text));
        };

        event.payload = Some(payload.clone());

        // Auto-block IP on BLOCK verdict
        if self.inner.config.auto_block_on_block && event.is_blocked() {
            if let (Some(ip), Some(env_id)) = (
                meta.get("client_ip").cloned(),
                meta.get("env_id")
                    .cloned()
                    .or_else(|| self.inner.environment_id.read().unwrap().clone()),
            ) {
                // Immediately update the local cache
                self.inner
                    .blocklist_cache
                    .lock()
                    .await
                    .set(format!("ip:{ip}"), true, Some("Auto-blocked: BLOCK verdict".to_string()));

                // Fire-and-forget remote block
                let self2 = self.clone();
                tokio::spawn(async move {
                    if let Err(e) = self2.block_ip(&ip, &env_id, Some("Auto-blocked: BLOCK verdict")).await {
                        warn!("[Argos] auto block_ip failed: {}", e);
                    }
                });
            }
        }

        Ok(event)
    }

    // ──────────────────────────────────────────────────────────────────────
    // Blocklist helpers
    // ──────────────────────────────────────────────────────────────────────

    pub async fn is_blocked(&self, ip: &str) -> Result<(bool, Option<String>), ArgosError> {
        let key = format!("ip:{ip}");
        if let Some(cached) = self.inner.blocklist_cache.lock().await.get(&key) {
            return Ok(cached);
        }
        if self.inner.circuit_breaker.lock().await.is_open() {
            return Ok((false, None));
        }
        let endpoint = format!("/api/v1/admin/blocklist/ip/check?ip={}", urlencoding(ip));
        match self.raw_request(reqwest::Method::GET, &endpoint, None).await {
            Ok(body) => {
                let blocked = body.get("blocked").and_then(|v| v.as_bool()).unwrap_or(false);
                let reason  = body.get("reason").and_then(|v| v.as_str()).map(|s| s.to_string());
                self.inner.blocklist_cache.lock().await.set(key, blocked, reason.clone());
                Ok((blocked, reason))
            }
            Err(_) => Ok((false, None)),
        }
    }

    pub async fn is_user_blocked(&self, user_id: &str) -> Result<(bool, Option<String>), ArgosError> {
        let key = format!("user:{user_id}");
        if let Some(cached) = self.inner.blocklist_cache.lock().await.get(&key) {
            return Ok(cached);
        }
        if self.inner.circuit_breaker.lock().await.is_open() {
            return Ok((false, None));
        }
        let endpoint = format!("/api/v1/admin/blocklist/user/check?user_id={}", urlencoding(user_id));
        match self.raw_request(reqwest::Method::GET, &endpoint, None).await {
            Ok(body) => {
                let blocked = body.get("blocked").and_then(|v| v.as_bool()).unwrap_or(false);
                let reason  = body.get("reason").and_then(|v| v.as_str()).map(|s| s.to_string());
                self.inner.blocklist_cache.lock().await.set(key, blocked, reason.clone());
                Ok((blocked, reason))
            }
            Err(_) => Ok((false, None)),
        }
    }

    pub async fn check_access(
        &self,
        ip:      Option<&str>,
        user_id: Option<&str>,
    ) -> Result<BlockStatus, ArgosError> {
        let mut status = BlockStatus::default();
        if let Some(ip) = ip {
            if let Ok((blocked, reason)) = self.is_blocked(ip).await {
                if blocked {
                    status.ip_blocked = true;
                    status.ip_reason  = reason.clone();
                    status.blocked    = true;
                    status.block_reason = reason;
                }
            }
        }
        if let Some(uid) = user_id {
            if let Ok((blocked, reason)) = self.is_user_blocked(uid).await {
                if blocked {
                    status.user_blocked = true;
                    status.user_reason  = reason.clone();
                    status.blocked      = true;
                    if status.block_reason.is_none() {
                        status.block_reason = reason;
                    }
                }
            }
        }
        Ok(status)
    }

    pub async fn block_ip(
        &self,
        ip:     &str,
        env_id: &str,
        reason: Option<&str>,
    ) -> Result<BlocklistEntry, ArgosError> {
        let body = json!({
            "type": "ip",
            "value": ip,
            "environment_id": env_id,
            "reason": reason.unwrap_or("blocked by Argos SDK"),
        });
        let (_, text) = self.raw_request_text(reqwest::Method::POST, "/api/v1/admin/blocklist", Some(body)).await?;
        Ok(serde_json::from_str(&text)?)
    }

    pub async fn block_user(
        &self,
        user_id: &str,
        env_id:  &str,
        reason:  Option<&str>,
    ) -> Result<BlocklistEntry, ArgosError> {
        let body = json!({
            "type": "user",
            "value": user_id,
            "environment_id": env_id,
            "reason": reason.unwrap_or("blocked by Argos SDK"),
        });
        let (_, text) = self.raw_request_text(reqwest::Method::POST, "/api/v1/admin/blocklist", Some(body)).await?;
        Ok(serde_json::from_str(&text)?)
    }

    pub async fn unblock(&self, entry_id: &str) -> Result<(), ArgosError> {
        let endpoint = format!("/api/v1/admin/blocklist/{}", urlencoding(entry_id));
        self.raw_request(reqwest::Method::DELETE, &endpoint, None).await?;
        Ok(())
    }

    pub async fn get_blocklist(&self) -> Result<Vec<BlocklistEntry>, ArgosError> {
        let (_, text) = self.raw_request_text(reqwest::Method::GET, "/api/v1/admin/blocklist", None).await?;
        Ok(serde_json::from_str(&text)?)
    }

    pub async fn get_decision(&self, event_id: &str) -> Result<Decision, ArgosError> {
        let endpoint = format!("/api/v1/events/{}/decision", urlencoding(event_id));
        let (_, text) = self.raw_request_text(reqwest::Method::GET, &endpoint, None).await?;
        Ok(serde_json::from_str(&text)?)
    }

    // ──────────────────────────────────────────────────────────────────────
    // Async queue
    // ──────────────────────────────────────────────────────────────────────

    pub async fn queue_event(&self, payload: Payload, metadata: Option<Metadata>) {
        let mut q = self.inner.event_queue.lock().await;
        if q.len() >= self.inner.config.queue_size {
            q.pop_front();
        }
        q.push_back(QueuedEvent {
            payload,
            metadata: metadata.unwrap_or_default(),
        });
    }

    pub async fn flush_queue(&self) -> Vec<Event> {
        let events: Vec<QueuedEvent> = {
            let mut q = self.inner.event_queue.lock().await;
            q.drain(..).collect()
        };
        let mut results = Vec::new();
        for ev in events {
            match self.ingest(ev.payload, Some(ev.metadata)).await {
                Ok(e)  => results.push(e),
                Err(e) => warn!("[Argos] flush_queue ingest error: {}", e),
            }
        }
        results
    }

    // ──────────────────────────────────────────────────────────────────────
    // Health check
    // ──────────────────────────────────────────────────────────────────────

    pub async fn health_check(&self) -> bool {
        self.raw_request(reqwest::Method::GET, "/health", None).await.is_ok()
    }

    // ──────────────────────────────────────────────────────────────────────
    // Internal helpers
    // ──────────────────────────────────────────────────────────────────────

    async fn validate_spec_locally(&self, payload: &Payload, meta: &mut Metadata) {
        let event = match payload.get("event").and_then(|v| v.as_object()) {
            Some(e) => e,
            None => return,
        };
        let method = match event.get("method").and_then(|v| v.as_str()) {
            Some(m) => m.to_string(),
            None => return,
        };
        let path = match event.get("path").and_then(|v| v.as_str()) {
            Some(p) => p.to_string(),
            None => return,
        };

        let mut headers: HashMap<String, String> = HashMap::new();
        let mut query: HashMap<String, String> = HashMap::new();
        let mut body: Option<String> = None;

        if let Some(data) = payload.get("data").and_then(|d| d.as_object()) {
            if let Some(h) = data.get("headers").and_then(|h| h.as_object()) {
                for (k, v) in h {
                    if let Some(s) = v.as_str() {
                        headers.insert(k.clone(), s.to_string());
                    }
                }
            }
            if let Some(q) = data.get("query").and_then(|q| q.as_object()) {
                for (k, v) in q {
                    if let Some(s) = v.as_str() {
                        query.insert(k.clone(), s.to_string());
                    }
                }
            }
            if let Some(b) = data.get("body").and_then(|b| b.as_str()) {
                body = Some(b.to_string());
            }
        }

        if let Some(result) = self
            .inner
            .spec_validator
            .validate(&method, &path, &headers, &query, body.as_deref())
            .await
        {
            match serde_json::to_string(&result) {
                Ok(s) => {
                    meta.insert("sdk_validation".into(), s);
                }
                Err(e) => warn!("[Argos-SDK] failed to serialize spec validation: {e}"),
            }
        }
    }

    fn normalize_metadata(&self, payload: &Payload, extra: Option<Metadata>) -> Metadata {
        let mut m = extra.unwrap_or_default();

        if !m.contains_key("env_id") {
            if let Some(eid) = self.inner.environment_id.read().unwrap().clone() {
                m.insert("env_id".into(), eid);
            }
        }

        if !m.contains_key("client_ip") {
            // Try to pull IP from payload actor
            if let Some(actor) = payload.get("actor").and_then(|a| a.as_object()) {
                if let Some(ip) = actor.get("ip").and_then(|v| v.as_str()) {
                    m.insert("client_ip".into(), ip.to_string());
                }
            }
        }

        if !m.contains_key("externalID") && !m.contains_key("external_id") {
            m.insert("externalID".into(), "anonymous".to_string());
        }

        m
    }

    async fn raw_request(
        &self,
        method:   reqwest::Method,
        endpoint: &str,
        body:     Option<Value>,
    ) -> Result<Value, ArgosError> {
        let (status, text) = self.raw_request_text(method, endpoint, body).await?;
        if status.is_success() {
            if text.is_empty() {
                return Ok(Value::Null);
            }
            return Ok(serde_json::from_str(&text)?);
        }
        Err(self.status_to_error(status, text))
    }

    async fn raw_request_text(
        &self,
        method:   reqwest::Method,
        endpoint: &str,
        body:     Option<Value>,
    ) -> Result<(reqwest::StatusCode, String), ArgosError> {
        let url = format!("{}{}", self.inner.config.base_url.trim_end_matches('/'), endpoint);
        let mut last_err: Option<ArgosError> = None;

        for attempt in 0..=self.inner.config.max_retries {
            let mut req = self
                .inner
                .http
                .request(method.clone(), &url)
                .header("X-API-Key", &self.inner.config.api_key)
                .header("User-Agent", "Argos-Rust-SDK/1.0.0")
                .header("X-Argos-Schema-Version", "2");

            if let Some(eid) = self.inner.environment_id.read().unwrap().clone() {
                req = req.header("X-Environment-ID", eid);
            }

            if let Some(ref b) = body {
                req = req.json(b);
            }

            match req.send().await {
                Ok(resp) => {
                    self.inner.circuit_breaker.lock().await.record_success();
                    let status = resp.status();
                    let text   = resp.text().await.unwrap_or_default();

                    if status == reqwest::StatusCode::UNAUTHORIZED {
                        return Err(ArgosError::Authentication {
                            message: "Invalid API key".into(),
                            status: 401,
                            body: text,
                        });
                    }
                    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                        return Err(ArgosError::RateLimit {
                            message: "Rate limit exceeded".into(),
                            status: 429,
                            body: text,
                            retry_after: 60.0,
                        });
                    }
                    return Ok((status, text));
                }
                Err(e) if e.is_timeout() => {
                    last_err = Some(ArgosError::Timeout(e.to_string()));
                }
                Err(e) => {
                    last_err = Some(ArgosError::Http(e));
                }
            }

            if attempt < self.inner.config.max_retries {
                let delay = self.inner.retry.calculate_delay(attempt + 1);
                tokio::time::sleep(delay).await;
            } else {
                self.inner.circuit_breaker.lock().await.record_failure();
            }
        }

        Err(last_err.unwrap_or(ArgosError::Unknown("Max retries exceeded".into())))
    }

    fn status_to_error(&self, status: reqwest::StatusCode, body: String) -> ArgosError {
        let code = status.as_u16();
        if code >= 500 {
            ArgosError::Server { message: format!("Server error: {code}"), status: code, body }
        } else {
            ArgosError::Api { message: format!("API error: {code}"), status: code, body }
        }
    }
}

fn urlencoding(s: &str) -> String {
    s.chars()
        .flat_map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' || c == '~' {
                vec![c]
            } else {
                let encoded = format!("%{:02X}", c as u32);
                encoded.chars().collect()
            }
        })
        .collect()
}
