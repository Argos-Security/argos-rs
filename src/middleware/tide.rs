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
use std::sync::{Arc, OnceLock};

use serde_json::json;
use tide::{Next, Request, Response, Result, StatusCode};
use tokio::runtime::{Handle, Runtime};

use crate::middleware::{build_payload, MiddlewareConfig, Mode};
use crate::utils::extract_client_ip;
use crate::ArgosClient;

/// A dedicated Tokio runtime that lives for the lifetime of the process.
///
/// Tide uses async-std for its own runtime, but the Argos SDK is built on
/// Tokio (via reqwest). When a Tide handler calls `client.ingest(...).await`,
/// Tokio panics with "there is no reactor running, must be called from the
/// context of a Tokio 1.x runtime."
///
/// The fix: every Argos call from inside a Tide handler is wrapped in
/// `sdk_runtime().handle().spawn(async { ... }).await`, which dispatches the
/// reqwest call onto a Tokio worker thread we own.
fn sdk_runtime() -> &'static Runtime {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        Runtime::new().expect("Failed to start dedicated Tokio runtime for Argos Tide middleware")
    })
}

/// Run a future on the Argos-owned Tokio runtime and await the result.
async fn on_tokio<F, T>(fut: F) -> T
where
    F: std::future::Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    let handle: Handle = sdk_runtime().handle().clone();
    handle
        .spawn(fut)
        .await
        .expect("Argos Tide tokio spawn failed")
}

/// Construct an `ArgosClient` from inside a Tide (async-std) program.
///
/// `ArgosClient::new` uses reqwest, which requires a Tokio runtime. Calling
/// it directly from an `#[async_std::main]` panics with "there is no reactor
/// running." This helper builds the client on the SDK's dedicated Tokio
/// runtime so it works regardless of the host runtime.
pub async fn build_client(
    config: crate::ArgosConfig,
) -> std::result::Result<ArgosClient, crate::ArgosError> {
    on_tokio(async move { ArgosClient::new(config).await }).await
}

pub struct ArgosMiddleware {
    client: ArgosClient,
    config: Arc<MiddlewareConfig>,
}

impl ArgosMiddleware {
    pub fn new(client: ArgosClient, config: MiddlewareConfig) -> Self {
        Self {
            client,
            config: Arc::new(config),
        }
    }
}

#[tide::utils::async_trait]
impl<State: Clone + Send + Sync + 'static> tide::Middleware<State> for ArgosMiddleware {
    async fn handle(&self, req: Request<State>, next: Next<'_, State>) -> Result {
        let path = req.url().path().to_string();

        if self
            .config
            .exclude_paths
            .iter()
            .any(|p| path.starts_with(p.as_str()))
        {
            return Ok(next.run(req).await);
        }

        let xff = req
            .header("x-forwarded-for")
            .map(|h| h.as_str().to_string());
        let xri = req.header("x-real-ip").map(|h| h.as_str().to_string());
        let peer = req.peer_addr().map(|s| s.to_string());
        let client_ip = extract_client_ip(peer.as_deref(), xff.as_deref(), xri.as_deref());

        let user_id = req
            .header(&self.config.identity_header as &str)
            .map(|h| h.as_str().to_string())
            .unwrap_or_else(|| "anonymous".into());

        // Blocklist check — must run on the Argos Tokio runtime
        if self.config.check_blocklist {
            let client = self.client.clone();
            let ip = client_ip.clone();
            let uid = user_id.clone();
            let access =
                on_tokio(async move { client.check_access(Some(&ip), Some(&uid)).await }).await;
            if let Ok(status) = access {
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

        let headers: HashMap<String, String> = req
            .iter()
            .map(|(k, v)| (k.to_string(), v.as_str().to_string()))
            .collect();
        let method = req.method().to_string();
        let content_type = headers
            .get("content-type")
            .or_else(|| headers.get("Content-Type"))
            .cloned()
            .unwrap_or_default();

        // Read body so we can inspect it. tide's Request::body_bytes() consumes
        // the body, so we read once and reconstruct the request for downstream.
        let mut req = req;
        let body_bytes = req.body_bytes().await.unwrap_or_default();
        let body_str = std::str::from_utf8(&body_bytes).unwrap_or("").to_string();
        req.set_body(body_bytes);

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
        metadata.insert("source".into(), "middleware-tide".into());
        metadata.insert("client_ip".into(), client_ip.clone());

        if self.config.mode == Mode::Sync {
            let client = self.client.clone();
            let p = payload.clone();
            let m = metadata.clone();
            let ev = on_tokio(async move {
                client
                    .ingest(
                        p.as_object()
                            .unwrap()
                            .iter()
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect(),
                        Some(m),
                    )
                    .await
            })
            .await;
            if let Ok(ev) = ev {
                if ev.is_blocked() {
                    let mut res = Response::new(StatusCode::Forbidden);
                    res.set_content_type("application/json");
                    res.insert_header("X-Argos-Verdict", "BLOCK");
                    res.set_body(
                        json!({"error": "blocked", "reason": "blocked by Argos"}).to_string(),
                    );
                    return Ok(res);
                }
            }
        } else {
            let client = self.client.clone();
            let p = payload.clone();
            let m = metadata.clone();
            // Fire-and-forget on the Argos runtime
            sdk_runtime().handle().spawn(async move {
                let _ = client
                    .ingest(
                        p.as_object()
                            .unwrap()
                            .iter()
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect(),
                        Some(m),
                    )
                    .await;
            });
        }

        Ok(next.run(req).await)
    }
}
