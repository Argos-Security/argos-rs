//! Actix-web middleware (feature = "actix-web")
//!
//! # Usage
//! ```rust,ignore
//! use actix_web::{App, HttpServer, web};
//! use argos_sdk::{ArgosClient, ArgosConfig};
//! use argos_sdk::middleware::actix::{ArgosMiddlewareFactory, MiddlewareConfig};
//!
//! #[actix_web::main]
//! async fn main() {
//!     let client = ArgosClient::new(ArgosConfig::new("YOUR_API_KEY")).await.unwrap();
//!     HttpServer::new(move || {
//!         App::new()
//!             .wrap(ArgosMiddlewareFactory::new(client.clone(), MiddlewareConfig::default()))
//!             .route("/", web::get().to(handler))
//!     })
//!     .bind("0.0.0.0:8080").unwrap()
//!     .run().await.unwrap();
//! }
//! ```

use std::collections::HashMap;
use std::future::{ready, Ready};
use std::rc::Rc;
use std::sync::Arc;

use actix_web::{
    body::{BoxBody, MessageBody},
    dev::{forward_ready, Service, ServiceRequest, ServiceResponse, Transform},
    Error, HttpMessage, HttpResponse,
};
use futures_util::{future::LocalBoxFuture, StreamExt};
use serde_json::json;

use crate::middleware::{build_payload, MiddlewareConfig, Mode};
use crate::utils::extract_client_ip;
use crate::ArgosClient;

// ─── Factory ──────────────────────────────────────────────────────────────────

pub struct ArgosMiddlewareFactory {
    client: ArgosClient,
    config: Arc<MiddlewareConfig>,
}

impl ArgosMiddlewareFactory {
    pub fn new(client: ArgosClient, config: MiddlewareConfig) -> Self {
        Self {
            client,
            config: Arc::new(config),
        }
    }
}

impl<S, B> Transform<S, ServiceRequest> for ArgosMiddlewareFactory
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error> + 'static,
    S::Future: 'static,
    B: MessageBody + 'static,
{
    type Response = ServiceResponse<BoxBody>;
    type Error = Error;
    type InitError = ();
    type Transform = ArgosMiddlewareService<S>;
    type Future = Ready<Result<Self::Transform, Self::InitError>>;

    fn new_transform(&self, service: S) -> Self::Future {
        ready(Ok(ArgosMiddlewareService {
            service: Rc::new(service),
            client: self.client.clone(),
            config: self.config.clone(),
        }))
    }
}

// ─── Service ──────────────────────────────────────────────────────────────────

pub struct ArgosMiddlewareService<S> {
    service: Rc<S>,
    client: ArgosClient,
    config: Arc<MiddlewareConfig>,
}

impl<S, B> Service<ServiceRequest> for ArgosMiddlewareService<S>
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error> + 'static,
    S::Future: 'static,
    B: MessageBody + 'static,
{
    type Response = ServiceResponse<BoxBody>;
    type Error = Error;
    type Future = LocalBoxFuture<'static, Result<Self::Response, Self::Error>>;

    forward_ready!(service);

    fn call(&self, mut req: ServiceRequest) -> Self::Future {
        let service = Rc::clone(&self.service);
        let client = self.client.clone();
        let config = self.config.clone();

        Box::pin(async move {
            let path = req.path().to_string();

            // Skip excluded paths
            if config
                .exclude_paths
                .iter()
                .any(|p| path.starts_with(p.as_str()))
            {
                let res = service.call(req).await?;
                return Ok(res.map_into_boxed_body());
            }

            // Extract IP
            let peer = req.peer_addr().map(|a| a.ip().to_string());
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
            let client_ip = extract_client_ip(peer.as_deref(), xff.as_deref(), xri.as_deref());

            // Extract user id from common headers
            let user_id = extract_user_id(&req, &config.identity_header);

            // Check blocklist first (fast path — uses local cache)
            if config.check_blocklist {
                if let Ok(status) = client.check_access(Some(&client_ip), Some(&user_id)).await {
                    if status.blocked {
                        let reason = status
                            .block_reason
                            .unwrap_or_else(|| "blocked by Argos".into());
                        return Ok(req
                            .into_response(blocked_http_response(&reason))
                            .map_into_boxed_body());
                    }
                }
            }

            // Build headers map
            let headers: HashMap<String, String> = if config.include_headers {
                req.headers()
                    .iter()
                    .filter_map(|(k, v)| v.to_str().ok().map(|v| (k.to_string(), v.to_string())))
                    .collect()
            } else {
                HashMap::new()
            };

            let method = req.method().to_string();

            // Read body — buffer it then put it back so the handler can still read it
            let body_str = if config.include_body {
                use actix_web::web::Bytes;
                let mut buf = Vec::<u8>::new();
                let mut payload = req.take_payload();
                while let Some(chunk) = payload.next().await {
                    match chunk {
                        Ok(b) => buf.extend_from_slice(b.as_ref()),
                        Err(_) => break,
                    }
                }
                let body_bytes = Bytes::from(buf);
                let body_string = String::from_utf8_lossy(&body_bytes).to_string();

                // Reconstruct payload so the route handler can read the body again
                let (_, mut pl) = actix_http::h1::Payload::create(true);
                if !body_bytes.is_empty() {
                    pl.unread_data(body_bytes);
                }
                req.set_payload(pl.into());

                body_string
            } else {
                String::new()
            };

            // Get content-type for JSON detection
            let content_type = req
                .headers()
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
            metadata.insert("source".into(), "middleware-actix-sync".into());
            metadata.insert("client_ip".into(), client_ip.clone());
            metadata.insert("schema_version".into(), "2".into());

            if config.mode == Mode::Sync {
                match client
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
                    Ok(event) if event.is_blocked() => {
                        let reason = event
                            .get_reason()
                            .unwrap_or_else(|| "request blocked by Argos".into());
                        return Ok(req
                            .into_response(blocked_http_response(&reason))
                            .map_into_boxed_body());
                    }
                    _ => {}
                }
            } else {
                let client2 = client.clone();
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

            let res = service.call(req).await?;
            Ok(res.map_into_boxed_body())
        })
    }
}

// ─── Helpers ──────────────────────────────────────────────────────────────────

fn extract_user_id(req: &ServiceRequest, identity_header: &str) -> String {
    // Check configured identity header first
    if let Some(v) = req
        .headers()
        .get(identity_header)
        .and_then(|v| v.to_str().ok())
    {
        return v.to_string();
    }
    // Fallback common headers
    for h in &[
        "X-User-ID",
        "X-Auth-User-ID",
        "Remote-User",
        "X-Authenticated-User",
    ] {
        if let Some(v) = req.headers().get(*h).and_then(|v| v.to_str().ok()) {
            return v.to_string();
        }
    }
    "anonymous".to_string()
}

fn blocked_http_response(reason: &str) -> HttpResponse {
    let body = json!({"error": "blocked", "reason": reason}).to_string();
    HttpResponse::Forbidden()
        .insert_header(("X-Argos-Verdict", "BLOCK"))
        .insert_header(("X-Argos-Reason", reason))
        .content_type("application/json")
        .body(body)
}
