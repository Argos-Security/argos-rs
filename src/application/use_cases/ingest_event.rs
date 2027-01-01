use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{json, Value};
use tokio::sync::Mutex;

use crate::application::services::{ResponseInterpreter, SpecValidationService};
use crate::domain::caching::BlocklistCache;
use crate::domain::configuration::ArgosConfig;
use crate::domain::errors::ArgosError;
use crate::domain::events::{normalize_metadata, normalize_payload};
use crate::domain::models::Event;
use crate::domain::resilience::CircuitBreaker;
use crate::domain::validation::validate_metadata;
use crate::ports::outbound::{ArgosTransport, Diagnostics, TransportRequest};

use super::BlockEntityUseCase;

pub type Payload = HashMap<String, Value>;
pub type Metadata = HashMap<String, String>;

/// Single responsibility: ingest one event. Composes metadata
/// normalization → metadata validation → spec validation → transport →
/// optional auto-block.
pub struct IngestEventUseCase {
    config: ArgosConfig,
    transport: Arc<dyn ArgosTransport>,
    spec: Arc<SpecValidationService>,
    cache: Arc<Mutex<BlocklistCache>>,
    breaker: Arc<Mutex<CircuitBreaker>>,
    block: Arc<BlockEntityUseCase>,
    diag: Arc<dyn Diagnostics>,
    env_id: Arc<std::sync::RwLock<Option<String>>>,
}

impl IngestEventUseCase {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        config: ArgosConfig,
        transport: Arc<dyn ArgosTransport>,
        spec: Arc<SpecValidationService>,
        cache: Arc<Mutex<BlocklistCache>>,
        breaker: Arc<Mutex<CircuitBreaker>>,
        block: Arc<BlockEntityUseCase>,
        diag: Arc<dyn Diagnostics>,
        env_id: Arc<std::sync::RwLock<Option<String>>>,
    ) -> Self {
        Self {
            config,
            transport,
            spec,
            cache,
            breaker,
            block,
            diag,
            env_id,
        }
    }

    pub async fn execute(
        &self,
        payload: Payload,
        metadata: Option<Metadata>,
    ) -> Result<Event, ArgosError> {
        if self.breaker.lock().await.is_open() {
            return Err(ArgosError::CircuitOpen);
        }

        let env_id_str = self.env_id.read().unwrap().clone();
        let mut meta = normalize_metadata(&payload, metadata, env_id_str.as_deref());
        validate_metadata(&meta)?;
        let normalized = normalize_payload(&payload, &meta)?;
        self.attach_spec_validation(&normalized, &mut meta).await;

        let req = TransportRequest::new(reqwest::Method::POST, "/api/v1/ingest")
            .with_body(json!({ "payload": normalized.clone(), "metadata": meta }));
        let res = self.transport.send(req).await?;

        let (status, text) = ResponseInterpreter::interpret_ingest(res)?;
        let mut event = if status == reqwest::StatusCode::FORBIDDEN {
            let mut ev = serde_json::from_str::<Event>(&text).unwrap_or_default();
            if ev.get_verdict().is_empty() {
                ev.signal = Some("BLOCK".to_string());
            }
            ev
        } else {
            serde_json::from_str::<Event>(&text)?
        };
        event.payload = Some(normalized);

        if self.config.auto_block_on_block && event.is_blocked() {
            self.queue_auto_block(&meta).await;
        }

        Ok(event)
    }

    async fn attach_spec_validation(&self, payload: &Payload, meta: &mut Metadata) {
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

        let mut headers = HashMap::new();
        let mut query = HashMap::new();
        let mut body = None::<String>;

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
            .spec
            .validate(&method, &path, &headers, &query, body.as_deref())
            .await
        {
            match serde_json::to_string(&result) {
                Ok(s) => {
                    meta.insert("sdk_validation".into(), s);
                }
                Err(e) => self.diag.warn(&format!(
                    "[Argos-SDK] failed to serialize spec validation: {e}"
                )),
            }
        }
    }

    async fn queue_auto_block(&self, meta: &Metadata) {
        let ip = meta.get("client_ip").cloned();
        let env = meta
            .get("env_id")
            .cloned()
            .or_else(|| self.env_id.read().unwrap().clone());
        let (ip, env) = match (ip, env) {
            (Some(i), Some(e)) => (i, e),
            _ => return,
        };

        self.cache.lock().await.set(
            format!("ip:{ip}"),
            true,
            Some("Auto-blocked: BLOCK verdict".to_string()),
        );

        let block = self.block.clone();
        let diag = self.diag.clone();
        tokio::spawn(async move {
            if let Err(e) = block
                .block_ip(&ip, &env, Some("Auto-blocked: BLOCK verdict"))
                .await
            {
                diag.error(&format!("[Argos] auto block_ip failed: {e}"));
            }
        });
    }
}
