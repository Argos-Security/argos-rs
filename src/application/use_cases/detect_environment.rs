use std::sync::Arc;

use crate::application::services::ResponseInterpreter;
use crate::ports::outbound::{ArgosTransport, Diagnostics, TransportRequest};

/// Best-effort env_id detection via `GET /api/v1/me`. Mirrors the Go
/// reference SDK behaviour — fired by the composition root at construction.
pub struct DetectEnvironmentUseCase {
    transport: Arc<dyn ArgosTransport>,
    env_id: Arc<std::sync::RwLock<Option<String>>>,
    diag: Arc<dyn Diagnostics>,
}

impl DetectEnvironmentUseCase {
    pub fn new(
        transport: Arc<dyn ArgosTransport>,
        env_id: Arc<std::sync::RwLock<Option<String>>>,
        diag: Arc<dyn Diagnostics>,
    ) -> Self {
        Self {
            transport,
            env_id,
            diag,
        }
    }

    pub async fn execute(&self) {
        if self.env_id.read().unwrap().is_some() {
            return;
        }
        match self
            .transport
            .send(TransportRequest::new(reqwest::Method::GET, "/api/v1/me"))
            .await
        {
            Ok(res) => {
                if let Ok(text) = ResponseInterpreter::interpret(res) {
                    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
                    if let Some(eid) = v.get("environment_id").and_then(|x| x.as_str()) {
                        *self.env_id.write().unwrap() = Some(eid.to_string());
                        self.diag.info(&format!("[Argos] environment_id: {eid}"));
                    }
                }
            }
            Err(e) => self.diag.warn(&format!("[Argos] initialize() failed: {e}")),
        }
    }
}
