use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;

use crate::ports::outbound::{ArgosTransport, SpecSource, TransportRequest};

/// Default [SpecSource] — fetches the OpenAPI document from
/// `GET /api/v1/spec` via [ArgosTransport].
pub struct HttpSpecSource {
    transport: Arc<dyn ArgosTransport>,
}

impl HttpSpecSource {
    pub fn new(transport: Arc<dyn ArgosTransport>) -> Self {
        Self { transport }
    }
}

#[async_trait]
impl SpecSource for HttpSpecSource {
    async fn fetch(&self) -> Result<Option<String>, String> {
        let res = self
            .transport
            .send(TransportRequest::new(reqwest::Method::GET, "/api/v1/spec"))
            .await
            .map_err(|e| format!("failed to fetch spec: {e}"))?;

        if !res.is_success() {
            return Err(format!("failed to fetch spec: status {}", res.status));
        }

        let envelope: Value = serde_json::from_str(&res.body)
            .map_err(|e| format!("failed to parse spec envelope: {e}"))?;
        let raw = match envelope.get("spec") {
            Some(v) => v,
            None => return Ok(None),
        };
        match raw {
            Value::String(s) => {
                if s.is_empty() {
                    Ok(None)
                } else {
                    Ok(Some(s.clone()))
                }
            }
            other => Ok(Some(other.to_string())),
        }
    }
}
