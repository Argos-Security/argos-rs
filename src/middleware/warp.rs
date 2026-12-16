//! Warp filter middleware (feature = "warp")
//!
//! # Usage
//! ```rust,ignore
//! use warp::Filter;
//! use argos_sdk::{ArgosClient, ArgosConfig};
//! use argos_sdk::middleware::warp::argos_filter;
//!
//! #[tokio::main]
//! async fn main() {
//!     let client = ArgosClient::new(ArgosConfig::new("YOUR_API_KEY")).await.unwrap();
//!     let routes = argos_filter(client).and(warp::path("api").and(my_handler()));
//!     warp::serve(routes).run(([0,0,0,0], 8080)).await;
//! }
//! ```

use std::collections::HashMap;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;

use bytes::Bytes;
use serde_json::json;
use warp::{
    http::StatusCode,
    reject::Rejection,
    reply::{json as wjson, with_status},
    Filter, Reply,
};

use crate::middleware::{build_payload, MiddlewareConfig, Mode};
use crate::utils::extract_client_ip;
use crate::ArgosClient;

/// Returns a Warp filter that performs Argos security checks before the route.
/// Attach with `.and(argos_filter(client, config))` in your filter chain.
pub fn argos_filter(
    client: ArgosClient,
    config: MiddlewareConfig,
) -> impl Filter<Extract = (), Error = Rejection> + Clone {
    let client = Arc::new(client);
    let config = Arc::new(config);

    warp::any()
        .and(warp::addr::remote())
        .and(warp::header::optional::<String>("x-forwarded-for"))
        .and(warp::header::optional::<String>("x-real-ip"))
        .and(warp::method())
        .and(warp::path::full())
        .and_then(
            move |peer: Option<SocketAddr>,
                  xff: Option<String>,
                  xri: Option<String>,
                  method: warp::http::Method,
                  path: warp::path::FullPath| {
                let client = client.clone();
                let config = config.clone();
                async move {
                    let peer_str = peer.map(|a| a.ip().to_string());
                    let client_ip =
                        extract_client_ip(peer_str.as_deref(), xff.as_deref(), xri.as_deref());
                    let path_str = path.as_str().to_string();

                    if config
                        .exclude_paths
                        .iter()
                        .any(|p| path_str.starts_with(p.as_str()))
                    {
                        return Ok::<(), Rejection>(());
                    }

                    // Blocklist check
                    if config.check_blocklist {
                        if let Ok(status) = client.check_access(Some(&client_ip), None).await {
                            if status.blocked {
                                return Err(warp::reject::custom(ArgosBlocked {
                                    reason: status.block_reason.unwrap_or_else(|| "blocked".into()),
                                }));
                            }
                        }
                    }

                    let payload = build_payload(
                        method.as_str(),
                        &path_str,
                        &client_ip,
                        "anonymous",
                        HashMap::new(),
                        "",
                        "",
                    );
                    let mut meta = HashMap::new();
                    meta.insert("source".into(), "middleware-warp".into());
                    meta.insert("client_ip".into(), client_ip.clone());

                    if config.mode == Mode::Sync {
                        if let Ok(ev) = client
                            .ingest(
                                payload
                                    .as_object()
                                    .unwrap()
                                    .iter()
                                    .map(|(k, v)| (k.clone(), v.clone()))
                                    .collect(),
                                Some(meta),
                            )
                            .await
                        {
                            if ev.is_blocked() {
                                return Err(warp::reject::custom(ArgosBlocked {
                                    reason: "blocked by Argos".into(),
                                }));
                            }
                        }
                    } else {
                        let client2 = (*client).clone();
                        tokio::spawn(async move {
                            let _ = client2
                                .ingest(
                                    payload
                                        .as_object()
                                        .unwrap()
                                        .iter()
                                        .map(|(k, v)| (k.clone(), v.clone()))
                                        .collect(),
                                    Some(meta),
                                )
                                .await;
                        });
                    }

                    Ok::<(), Rejection>(())
                }
            },
        )
        .untuple_one()
}

/// Returns a Warp filter that performs Argos security checks **including
/// request body inspection**. Use this on POST/PUT/PATCH routes to catch
/// payload-based attacks (XSS, SQLi in body, etc.).
///
/// Extracts `Bytes` so the downstream handler still has access to the body:
/// ```ignore
/// let routes = argos_filter_with_body(client, config)
///     .and(warp::body::json())  // or whatever your handler expects
///     .and_then(my_handler);
/// ```
pub fn argos_filter_with_body(
    client: ArgosClient,
    config: MiddlewareConfig,
) -> impl Filter<Extract = (Bytes,), Error = Rejection> + Clone {
    let client = Arc::new(client);
    let config = Arc::new(config);

    warp::any()
        .and(warp::addr::remote())
        .and(warp::header::optional::<String>("x-forwarded-for"))
        .and(warp::header::optional::<String>("x-real-ip"))
        .and(warp::header::optional::<String>("content-type"))
        .and(warp::method())
        .and(warp::path::full())
        .and(warp::body::bytes())
        .and_then(
            move |peer: Option<SocketAddr>,
                  xff: Option<String>,
                  xri: Option<String>,
                  content_type: Option<String>,
                  method: warp::http::Method,
                  path: warp::path::FullPath,
                  body: Bytes| {
                let client = client.clone();
                let config = config.clone();
                async move {
                    let peer_str = peer.map(|a| a.ip().to_string());
                    let client_ip =
                        extract_client_ip(peer_str.as_deref(), xff.as_deref(), xri.as_deref());
                    let path_str = path.as_str().to_string();
                    let ct = content_type.clone().unwrap_or_default();

                    if config
                        .exclude_paths
                        .iter()
                        .any(|p| path_str.starts_with(p.as_str()))
                    {
                        return Ok::<Bytes, Rejection>(body);
                    }

                    if config.check_blocklist {
                        if let Ok(status) = client.check_access(Some(&client_ip), None).await {
                            if status.blocked {
                                return Err(warp::reject::custom(ArgosBlocked {
                                    reason: status.block_reason.unwrap_or_else(|| "blocked".into()),
                                }));
                            }
                        }
                    }

                    let body_str = std::str::from_utf8(&body).unwrap_or("").to_string();
                    let payload = build_payload(
                        method.as_str(),
                        &path_str,
                        &client_ip,
                        "anonymous",
                        HashMap::new(),
                        &body_str,
                        &ct,
                    );
                    let mut meta = HashMap::new();
                    meta.insert("source".into(), "middleware-warp".into());
                    meta.insert("client_ip".into(), client_ip.clone());

                    if config.mode == Mode::Sync {
                        if let Ok(ev) = client
                            .ingest(
                                payload
                                    .as_object()
                                    .unwrap()
                                    .iter()
                                    .map(|(k, v)| (k.clone(), v.clone()))
                                    .collect(),
                                Some(meta),
                            )
                            .await
                        {
                            if ev.is_blocked() {
                                return Err(warp::reject::custom(ArgosBlocked {
                                    reason: "blocked by Argos".into(),
                                }));
                            }
                        }
                    } else {
                        let client2 = (*client).clone();
                        tokio::spawn(async move {
                            let _ = client2
                                .ingest(
                                    payload
                                        .as_object()
                                        .unwrap()
                                        .iter()
                                        .map(|(k, v)| (k.clone(), v.clone()))
                                        .collect(),
                                    Some(meta),
                                )
                                .await;
                        });
                    }

                    Ok(body)
                }
            },
        )
}

/// Rejection type returned when Argos blocks a request.
#[derive(Debug)]
pub struct ArgosBlocked {
    pub reason: String,
}
impl warp::reject::Reject for ArgosBlocked {}

/// Handle `ArgosBlocked` rejections and return a proper 403 JSON response
/// with the standard `X-Argos-Verdict` / `X-Argos-Reason` headers that the
/// other SDK middlewares set.
pub async fn handle_argos_rejection(err: Rejection) -> Result<Box<dyn Reply>, Infallible> {
    if let Some(blocked) = err.find::<ArgosBlocked>() {
        let body = json!({"error": "blocked", "reason": blocked.reason});
        let reply = with_status(wjson(&body), StatusCode::FORBIDDEN);
        let reply = warp::reply::with_header(reply, "X-Argos-Verdict", "BLOCK");
        let reply = warp::reply::with_header(reply, "X-Argos-Reason", blocked.reason.clone());
        Ok(Box::new(reply))
    } else {
        let body = json!({"error": "not_found"});
        Ok(Box::new(with_status(wjson(&body), StatusCode::NOT_FOUND)))
    }
}
