//! Poem middleware (feature = "poem")
//!
//! # Usage
//! ```rust,ignore
//! use poem::{listen::TcpListener, Route, Server, get, handler, EndpointExt};
//! use argos_sdk::{ArgosClient, ArgosConfig};
//! use argos_sdk::middleware::poem::ArgosMiddleware;
//!
//! #[tokio::main]
//! async fn main() {
//!     let client = ArgosClient::new(ArgosConfig::new("YOUR_API_KEY")).await.unwrap();
//!     let app = Route::new()
//!         .at("/", get(handler))
//!         .with(ArgosMiddleware::new(client));
//!     Server::new(TcpListener::bind("0.0.0.0:8080")).run(app).await.unwrap();
//! }
//! ```

use std::collections::HashMap;
use std::sync::Arc;

use poem::{http::StatusCode, Endpoint, IntoResponse, Middleware, Request, Response, Result};
use serde_json::json;

use crate::middleware::{build_payload, MiddlewareConfig, Mode};
use crate::utils::extract_client_ip;
use crate::ArgosClient;

pub struct ArgosMiddlewarePo {
    client: ArgosClient,
    config: Arc<MiddlewareConfig>,
}

impl ArgosMiddlewarePo {
    pub fn new(client: ArgosClient) -> Self {
        Self {
            client,
            config: Arc::new(MiddlewareConfig::default()),
        }
    }

    pub fn with_config(client: ArgosClient, config: MiddlewareConfig) -> Self {
        Self {
            client,
            config: Arc::new(config),
        }
    }
}

impl<E: Endpoint> Middleware<E> for ArgosMiddlewarePo {
    type Output = ArgosEndpoint<E>;

    fn transform(&self, ep: E) -> Self::Output {
        ArgosEndpoint {
            ep,
            client: self.client.clone(),
            config: self.config.clone(),
        }
    }
}

pub struct ArgosEndpoint<E> {
    ep: E,
    client: ArgosClient,
    config: Arc<MiddlewareConfig>,
}

impl<E: Endpoint> Endpoint for ArgosEndpoint<E> {
    type Output = Response;

    async fn call(&self, req: Request) -> Result<Self::Output> {
        let path = req.uri().path().to_string();

        if self
            .config
            .exclude_paths
            .iter()
            .any(|p| path.starts_with(p.as_str()))
        {
            return self.ep.call(req).await.map(IntoResponse::into_response);
        }

        let xff = req.header("x-forwarded-for").map(|s| s.to_string());
        let xri = req.header("x-real-ip").map(|s| s.to_string());
        let peer = req
            .remote_addr()
            .as_socket_addr()
            .map(|a| a.ip().to_string());
        let client_ip = extract_client_ip(peer.as_deref(), xff.as_deref(), xri.as_deref());

        let user_id = req
            .header(&self.config.identity_header as &str)
            .map(|s| s.to_string())
            .unwrap_or_else(|| "anonymous".into());

        // Blocklist check
        if self.config.check_blocklist {
            if let Ok(status) = self
                .client
                .check_access(Some(&client_ip), Some(&user_id))
                .await
            {
                if status.blocked {
                    return Ok(blocked_response(
                        status.block_reason.as_deref().unwrap_or("blocked"),
                    ));
                }
            }
        }

        let headers: HashMap<String, String> = req
            .headers()
            .iter()
            .filter_map(|(k, v)| v.to_str().ok().map(|v| (k.to_string(), v.to_string())))
            .collect();
        let method = req.method().to_string();
        let content_type = headers
            .get("content-type")
            .or_else(|| headers.get("Content-Type"))
            .cloned()
            .unwrap_or_default();

        // Read body for inspection, then rebuild request so downstream
        // handler can still read it.
        let (parts, body) = req.into_parts();
        let body_bytes = body.into_bytes().await.unwrap_or_default();
        let body_str = std::str::from_utf8(&body_bytes).unwrap_or("").to_string();
        let new_body = poem::Body::from(body_bytes);
        let req = poem::Request::from_parts(parts, new_body);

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
        metadata.insert("source".into(), "middleware-poem".into());
        metadata.insert("client_ip".into(), client_ip.clone());

        if self.config.mode == Mode::Sync {
            if let Ok(ev) = self
                .client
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
                if ev.is_blocked() {
                    return Ok(blocked_response("blocked by Argos"));
                }
            }
        } else {
            let client2 = self.client.clone();
            tokio::spawn(async move {
                let _ = client2
                    .ingest(
                        payload
                            .as_object()
                            .unwrap()
                            .iter()
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect(),
                        Some(metadata),
                    )
                    .await;
            });
        }

        self.ep.call(req).await.map(IntoResponse::into_response)
    }
}

fn blocked_response(reason: &str) -> Response {
    let body = json!({"error": "blocked", "reason": reason}).to_string();
    Response::builder()
        .status(StatusCode::FORBIDDEN)
        .header("Content-Type", "application/json")
        .header("X-Argos-Verdict", "BLOCK")
        .body(body)
}
