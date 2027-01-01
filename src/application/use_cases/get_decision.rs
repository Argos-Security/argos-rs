use std::sync::Arc;

use crate::application::services::ResponseInterpreter;
use crate::domain::errors::ArgosError;
use crate::domain::models::Decision;
use crate::ports::outbound::{ArgosTransport, TransportRequest};

pub struct GetDecisionUseCase {
    transport: Arc<dyn ArgosTransport>,
}

impl GetDecisionUseCase {
    pub fn new(transport: Arc<dyn ArgosTransport>) -> Self {
        Self { transport }
    }

    pub async fn execute(&self, event_id: &str) -> Result<Decision, ArgosError> {
        let endpoint = format!("/api/v1/events/{}/decision", url_encode(event_id));
        let req = TransportRequest::new(reqwest::Method::GET, endpoint);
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
