use std::sync::Arc;

use serde_json::json;

use crate::application::services::ResponseInterpreter;
use crate::domain::errors::ArgosError;
use crate::domain::models::BlocklistEntry;
use crate::ports::outbound::{ArgosTransport, TransportRequest};

pub struct BlockEntityUseCase {
    transport: Arc<dyn ArgosTransport>,
}

impl BlockEntityUseCase {
    pub fn new(transport: Arc<dyn ArgosTransport>) -> Self {
        Self { transport }
    }

    pub async fn block_ip(
        &self,
        ip: &str,
        env_id: &str,
        reason: Option<&str>,
    ) -> Result<BlocklistEntry, ArgosError> {
        let req = TransportRequest::new(reqwest::Method::POST, "/api/v1/admin/blocklist")
            .with_body(json!({
                "type": "ip",
                "value": ip,
                "environment_id": env_id,
                "reason": reason.unwrap_or("blocked by Argos SDK"),
            }));
        let text = ResponseInterpreter::interpret(self.transport.send(req).await?)?;
        Ok(serde_json::from_str(&text)?)
    }

    pub async fn block_user(
        &self,
        user_id: &str,
        env_id: &str,
        reason: Option<&str>,
    ) -> Result<BlocklistEntry, ArgosError> {
        let req = TransportRequest::new(reqwest::Method::POST, "/api/v1/admin/blocklist")
            .with_body(json!({
                "type": "user",
                "value": user_id,
                "environment_id": env_id,
                "reason": reason.unwrap_or("blocked by Argos SDK"),
            }));
        let text = ResponseInterpreter::interpret(self.transport.send(req).await?)?;
        Ok(serde_json::from_str(&text)?)
    }

    pub async fn unblock(&self, entry_id: &str) -> Result<(), ArgosError> {
        let endpoint = format!("/api/v1/admin/blocklist/{}", url_encode(entry_id));
        let req = TransportRequest::new(reqwest::Method::DELETE, endpoint);
        ResponseInterpreter::interpret(self.transport.send(req).await?)?;
        Ok(())
    }

    pub async fn list(&self) -> Result<Vec<BlocklistEntry>, ArgosError> {
        let req = TransportRequest::new(reqwest::Method::GET, "/api/v1/admin/blocklist");
        let text = ResponseInterpreter::interpret(self.transport.send(req).await?)?;
        Ok(serde_json::from_str(&text)?)
    }
}

fn url_encode(s: &str) -> String {
    s.chars()
        .flat_map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '~') {
                vec![c]
            } else {
                format!("%{:02X}", c as u32).chars().collect()
            }
        })
        .collect()
}
