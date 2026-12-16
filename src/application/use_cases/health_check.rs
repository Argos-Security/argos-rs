use std::sync::Arc;

use crate::ports::outbound::{ArgosTransport, TransportRequest};

pub struct HealthCheckUseCase {
    transport: Arc<dyn ArgosTransport>,
}

impl HealthCheckUseCase {
    pub fn new(transport: Arc<dyn ArgosTransport>) -> Self {
        Self { transport }
    }

    pub async fn execute(&self) -> bool {
        self.transport
            .send(TransportRequest::new(reqwest::Method::GET, "/health"))
            .await
            .map(|r| r.is_success())
            .unwrap_or(false)
    }
}
