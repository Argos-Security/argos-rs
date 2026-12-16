//! Axum middleware (feature = "axum") — uses tower Layer.
//!
//! # Usage
//! ```rust,ignore
//! use axum::{Router, routing::get};
//! use argos_sdk::{ArgosClient, ArgosConfig};
//! use argos_sdk::middleware::axum::{ArgosLayer, MiddlewareConfig};
//!
//! #[tokio::main]
//! async fn main() {
//!     let client = ArgosClient::new(ArgosConfig::new("YOUR_API_KEY")).await.unwrap();
//!     let app = Router::new()
//!         .route("/", get(handler))
//!         .layer(ArgosLayer::new(client, MiddlewareConfig::default()));
//!     axum::serve(tokio::net::TcpListener::bind("0.0.0.0:8080").await.unwrap(), app)
//!         .await.unwrap();
//! }
//! ```

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use axum::{
    body::Body,
    extract::Request,
    http::{header, StatusCode},
    response::{IntoResponse, Response},
};
use http_body_util::BodyExt;
use serde_json::json;
use tower::{Layer, Service};

use crate::middleware::{build_payload, MiddlewareConfig, Mode};
use crate::utils::extract_client_ip;
use crate::ArgosClient;

// ─── Layer ────────────────────────────────────────────────────────────────────

#[derive(Clone)]
pub struct ArgosLayer {
    client: ArgosClient,
    config: Arc<MiddlewareConfig>,
}

impl ArgosLayer {
    pub fn new(client: ArgosClient, config: MiddlewareConfig) -> Self {
        Self {
            client,
            config: Arc::new(config),
        }
    }
}

impl<S> Layer<S> for ArgosLayer {
    type Service = ArgosMiddleware<S>;
    fn layer(&self, inner: S) -> Self::Service {
        ArgosMiddleware {
            inner,
            client: self.client.clone(),
            config: self.config.clone(),
        }
    }
}

// ─── Service ──────────────────────────────────────────────────────────────────

#[derive(Clone)]
pub struct ArgosMiddleware<S> {
    inner: S,
    client: ArgosClient,
    config: Arc<MiddlewareConfig>,
}

impl<S> Service<Request> for ArgosMiddleware<S>
where
    S: Service<Request, Response = Response, Error = std::convert::Infallible>
        + Clone
        + Send
        + 'static,
    S::Future: Send + 'static,
{
    type Response = Response;
    type Error = std::convert::Infallible;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: Request) -> Self::Future {
        let client = self.client.clone();
        let config = self.config.clone();
        let mut inner = self.inner.clone();

        Box::pin(async move {
            let path = req.uri().path().to_string();

            if config
                .exclude_paths
                .iter()
                .any(|p| path.starts_with(p.as_str()))
            {
                return inner.call(req).await;
            }

            // Extract IP from headers
            let xff = req
                .headers()
                .get("x-forwarded-for")
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
            let xri = req
                .headers()
                .get("x-real-ip")
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
            let client_ip = extract_client_ip(None, xff.as_deref(), xri.as_deref());

            let user_id = req
                .headers()
                .get(config.identity_header.to_lowercase().as_str())
                .and_then(|v| v.to_str().ok())
                .unwrap_or("anonymous")
                .to_string();

            // Blocklist check
            if config.check_blocklist {
                if let Ok(status) = client.check_access(Some(&client_ip), Some(&user_id)).await {
                    if status.blocked {
                        let reason = status.block_reason.unwrap_or_else(|| "blocked".into());
                        return Ok(blocked_response(&reason));
                    }
                }
            }

            let headers: HashMap<String, String> = if config.include_headers {
                req.headers()
                    .iter()
                    .filter_map(|(k, v)| v.to_str().ok().map(|v| (k.to_string(), v.to_string())))
                    .collect()
            } else {
                HashMap::new()
            };

            let method = req.method().to_string();

            // Read body if needed (then reconstruct request)
            let (parts, body_raw) = req.into_parts();
            let body_bytes = body_raw
                .collect()
                .await
                .map(|b| b.to_bytes())
                .unwrap_or_default();
            let body_str = if config.include_body {
                String::from_utf8_lossy(&body_bytes).to_string()
            } else {
                String::new()
            };

            let content_type = parts
                .headers
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            let payload = build_payload(
                &method,
                &path,
                &client_ip,
                &user_id,
                headers,
                &body_str,
                &content_type,
            );

            let mut metadata = HashMap::new();
            metadata.insert("source".into(), "middleware-axum-sync".into());
            metadata.insert("client_ip".into(), client_ip.clone());

            if config.mode == Mode::Sync {
                if let Ok(event) = client
                    .ingest(
                        payload
                            .as_object()
                            .unwrap()
                            .iter()
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect(),
                        Some(metadata),
                    )
                    .await
                {
                    if event.is_blocked() {
                        return Ok(blocked_response(
                            &event
                                .get_reason()
                                .unwrap_or_else(|| "request blocked by Argos".into()),
                        ));
                    }
                }
            } else {
                let client2 = client.clone();
                let meta2 = {
                    let mut m = HashMap::new();
                    m.insert("source".into(), "middleware-axum-async".into());
                    m
                };
                tokio::spawn(async move {
                    let _ = client2
                        .ingest(
                            payload
                                .as_object()
                                .unwrap()
                                .iter()
                                .map(|(k, v)| (k.clone(), v.clone()))
                                .collect(),
                            Some(meta2),
                        )
                        .await;
                });
            }

            let req = Request::from_parts(parts, Body::from(body_bytes));
            inner.call(req).await
        })
    }
}

fn blocked_response(reason: &str) -> Response {
    let body = json!({"error": "blocked", "reason": reason}).to_string();
    (
        StatusCode::FORBIDDEN,
        [
            (header::CONTENT_TYPE, "application/json"),
            (header::HeaderName::from_static("x-argos-verdict"), "BLOCK"),
            (header::HeaderName::from_static("x-argos-reason"), reason),
        ],
        body,
    )
        .into_response()
}
