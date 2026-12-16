use std::collections::HashMap;

use async_trait::async_trait;
use serde_json::Value;

use crate::domain::errors::ArgosError;

/// Request envelope handed to [ArgosTransport].
#[derive(Debug, Clone)]
pub struct TransportRequest {
    pub method: reqwest::Method,
    pub endpoint: String,
    pub body: Option<Value>,
    pub extra_headers: HashMap<String, String>,
}

impl TransportRequest {
    pub fn new(method: reqwest::Method, endpoint: impl Into<String>) -> Self {
        Self {
            method,
            endpoint: endpoint.into(),
            body: None,
            extra_headers: HashMap::new(),
        }
    }
    pub fn with_body(mut self, body: Value) -> Self {
        self.body = Some(body);
        self
    }
    pub fn with_header(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.extra_headers.insert(key.into(), value.into());
        self
    }
}

/// Raw transport response — bytes + status only. The application layer
/// is responsible for deserializing into typed models.
#[derive(Debug, Clone)]
pub struct TransportResponse {
    pub status: reqwest::StatusCode,
    pub body: String,
    pub retry_after_secs: Option<f64>,
}

impl TransportResponse {
    pub fn is_success(&self) -> bool {
        self.status.is_success()
    }
}

/// Outbound port: how the application layer talks to the Argos gateway.
/// Default adapter is [crate::adapters::http::HttpArgosTransport]; tests
/// supply in-memory implementations.
#[async_trait]
pub trait ArgosTransport: Send + Sync {
    async fn send(&self, request: TransportRequest) -> Result<TransportResponse, ArgosError>;
}
