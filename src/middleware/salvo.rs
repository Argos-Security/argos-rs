//! Salvo middleware (feature = "salvo")
//!
//! # Usage
//! ```rust,ignore
//! use salvo::prelude::*;
//! use argos_sdk::{ArgosClient, ArgosConfig};
//! use argos_sdk::middleware::salvo::ArgosHandler;
//!
//! #[tokio::main]
//! async fn main() {
//!     let client = ArgosClient::new(ArgosConfig::new("YOUR_API_KEY")).await.unwrap();
//!     let router = Router::with_hoop(ArgosHandler::new(client))
//!         .get(index_handler);
//!     let acceptor = TcpListener::new("0.0.0.0:8080").bind().await;
//!     Server::new(acceptor).serve(router).await;
//! }
//! ```

use std::collections::HashMap;
use std::sync::Arc;

use salvo::prelude::*;
use serde_json::json;

use crate::middleware::{build_payload, MiddlewareConfig, Mode};
use crate::utils::extract_client_ip;
use crate::ArgosClient;

pub struct ArgosHandler {
    client: ArgosClient,
    config: Arc<MiddlewareConfig>,
}

impl ArgosHandler {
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

#[async_trait]
impl Handler for ArgosHandler {
    async fn handle(
        &self,
        req: &mut Request,
        depot: &mut Depot,
        res: &mut Response,
        ctrl: &mut FlowCtrl,
    ) {
        let path = req.uri().path().to_string();

        if self
            .config
            .exclude_paths
            .iter()
            .any(|p| path.starts_with(p.as_str()))
        {
            ctrl.call_next(req, depot, res).await;
            return;
        }

        let xff = req.header::<String>("x-forwarded-for");
        let xri = req.header::<String>("x-real-ip");
        let addr = req.remote_addr();
        let peer = addr
            .as_ipv4()
            .map(|ip| ip.to_string())
            .or_else(|| addr.as_ipv6().map(|ip| ip.to_string()));
        let client_ip = extract_client_ip(peer.as_deref(), xff.as_deref(), xri.as_deref());

        let user_id = req
            .header::<String>(&self.config.identity_header)
            .unwrap_or_else(|| "anonymous".into());

        // Blocklist check
        if self.config.check_blocklist {
            if let Ok(status) = self
                .client
                .check_access(Some(&client_ip), Some(&user_id))
                .await
            {
                if status.blocked {
                    let reason = status.block_reason.unwrap_or_else(|| "blocked".into());
                    res.status_code(StatusCode::FORBIDDEN);
                    res.headers_mut()
                        .insert("X-Argos-Verdict", "BLOCK".parse().unwrap());
                    res.headers_mut()
                        .insert("Content-Type", "application/json".parse().unwrap());
                    res.render(Text::Json(
                        json!({"error":"blocked","reason":reason}).to_string(),
                    ));
                    ctrl.skip_rest();
                    return;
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
        // Read the request body so we can inspect it. payload() consumes the
        // stream — salvo keeps a cached copy, so the downstream handler can
        // still read it via req.payload() again.
        let body_str = req
            .payload()
            .await
            .ok()
            .and_then(|bytes| std::str::from_utf8(bytes).ok().map(|s| s.to_string()))
            .unwrap_or_default();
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
        metadata.insert("source".into(), "middleware-salvo".into());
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
                    res.status_code(StatusCode::FORBIDDEN);
                    res.headers_mut()
                        .insert("X-Argos-Verdict", "BLOCK".parse().unwrap());
                    res.headers_mut()
                        .insert("Content-Type", "application/json".parse().unwrap());
                    res.render(Text::Json(
                        json!({"error":"blocked","reason":"blocked by Argos"}).to_string(),
                    ));
                    ctrl.skip_rest();
                    return;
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

        ctrl.call_next(req, depot, res).await;
    }
}
