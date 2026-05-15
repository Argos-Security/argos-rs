//! Tide middleware (feature = "tide")
//!
//! # Usage
//! ```rust,ignore
//! use argos_sdk::{ArgosClient, ArgosConfig};
//! use argos_sdk::middleware::tide::{ArgosMiddleware, MiddlewareConfig};
//!
//! #[async_std::main]
//! async fn main() {
//!     let client = ArgosClient::new(ArgosConfig::new("YOUR_API_KEY")).await.unwrap();
//!     let mut app = tide::new();
//!     app.with(ArgosMiddleware::new(client, MiddlewareConfig::default()));
//!     app.at("/").get(|_| async { Ok("Hello") });
//!     app.listen("0.0.0.0:8080").await.unwrap();
//! }
//! ```

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::json;
use tide::{Next, Request, Response, Result, StatusCode};

use crate::client::ArgosClient;
use crate::middleware::{build_payload, MiddlewareConfig, Mode};
use crate::utils::extract_client_ip;

pub struct ArgosMiddleware {
    client: ArgosClient,
    config: Arc<MiddlewareConfig>,
}

impl ArgosMiddleware {
    pub fn new(client: ArgosClient, config: MiddlewareConfig) -> Self {
        Self { client, config: Arc::new(config) }
    }
}

#[tide::utils::async_trait]
impl<State: Clone + Send + Sync + 'static> tide::Middleware<State> for ArgosMiddleware {
    async fn handle(&self, req: Request<State>, next: Next<'_, State>) -> Result {
        let path = req.url().path().to_string();

        if self.config.exclude_paths.iter().any(|p| path.starts_with(p.as_str())) {
            return Ok(next.run(req).await);
        }

        let xff = req.header("x-forwarded-for").map(|h| h.as_str().to_string());
        let xri = req.header("x-real-ip").map(|h| h.as_str().to_string());
        let peer = req.peer_addr().map(|s| s.to_string());
        let client_ip = extract_client_ip(peer.as_deref(), xff.as_deref(), xri.as_deref());

        let user_id = req.header(&self.config.identity_header as &str)
            .map(|h| h.as_str().to_string())
            .unwrap_or_else(|| "anonymous".into());

        // Blocklist check
        if self.config.check_blocklist {
            if let Ok(status) = self.client.check_access(Some(&client_ip), Some(&user_id)).await {
                if status.blocked {
                    let reason = status.block_reason.unwrap_or_else(|| "blocked".into());
                    let mut res = Response::new(StatusCode::Forbidden);
                    res.set_content_type("application/json");
                    res.insert_header("X-Argos-Verdict", "BLOCK");
                    res.set_body(json!({"error": "blocked", "reason": reason}).to_string());
                    return Ok(res);
                }
            }
        }

        let headers: HashMap<String, String> = req.iter().map(|(k, v)| (k.to_string(), v.as_str().to_string())).collect();
        let method  = req.method().to_string();
        let payload = build_payload(&method, &path, &client_ip, &user_id, headers, "", "");

        let mut metadata = HashMap::new();
        metadata.insert("source".into(), "middleware-tide".into());
        metadata.insert("client_ip".into(), client_ip.clone());

        if self.config.mode == Mode::Sync {
            if let Ok(ev) = self.client.ingest(
                payload.as_object().unwrap().iter().map(|(k,v)|(k.clone(),v.clone())).collect(),
                Some(metadata),
            ).await {
                if ev.is_blocked() {
                    let mut res = Response::new(StatusCode::Forbidden);
                    res.set_content_type("application/json");
                    res.insert_header("X-Argos-Verdict", "BLOCK");
                    res.set_body(json!({"error": "blocked", "reason": "blocked by Argos"}).to_string());
                    return Ok(res);
                }
            }
        } else {
            let client2 = self.client.clone();
            tokio::spawn(async move {
                let _ = client2.ingest(
                    payload.as_object().unwrap().iter().map(|(k,v)|(k.clone(),v.clone())).collect(),
                    Some(metadata),
                ).await;
            });
        }

        Ok(next.run(req).await)
    }
}
