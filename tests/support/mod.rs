// Each integration-test crate compiles this module independently and uses a
// different subset of it, so unused-item lints would otherwise fire.
#![allow(dead_code)]

// Strict stand-in for the Argos ingestion service, used by the ingest tests.
//
// It enforces the contract in CONTRACT.md: X-API-Key + X-Environment-ID and no
// Authorization, `payload.event.{type,method,path}` + `payload.actor.ip`,
// 400 naming a missing field, and 403 with `verdict: BLOCK` for a malicious
// event. Requests are captured so tests can assert what the SDK sent.

use std::sync::Arc;

use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};
use tokio::{net::TcpListener, sync::Mutex, task::JoinHandle};

#[derive(Clone, Debug)]
pub struct CapturedRequest {
    pub path: String,
    pub api_key: Option<String>,
    pub environment_id: Option<String>,
    pub authorization: Option<String>,
    pub body: Option<Value>,
    pub raw_body: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Behavior {
    Normal,
    Unauthorized,
    ForbiddenEmpty,
    ServerError,
}

#[derive(Clone)]
struct Ctx {
    captured: Arc<Mutex<Vec<CapturedRequest>>>,
    behavior: Behavior,
    blocklist_blocked: bool,
}

pub struct StrictServer {
    pub base_url: String,
    pub captured: Arc<Mutex<Vec<CapturedRequest>>>,
    handle: JoinHandle<()>,
}

impl Drop for StrictServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

impl StrictServer {
    pub async fn start() -> Self {
        Self::with_behavior(Behavior::Normal).await
    }

    /// A server whose blocklist check reports the IP as blocked.
    pub async fn blocked() -> Self {
        Self::with_blocklist(Behavior::Normal, true).await
    }

    pub async fn with_behavior(behavior: Behavior) -> Self {
        Self::with_blocklist(behavior, false).await
    }

    async fn with_blocklist(behavior: Behavior, blocklist_blocked: bool) -> Self {
        let captured = Arc::new(Mutex::new(Vec::new()));
        let ctx = Ctx {
            captured: captured.clone(),
            behavior,
            blocklist_blocked,
        };

        let app = Router::new()
            .route("/api/v1/ingest", post(ingest))
            .route(
                "/api/v1/admin/blocklist",
                get(list_blocklist).post(create_block),
            )
            .route(
                "/api/v1/admin/blocklist/:id",
                axum::routing::delete(delete_block),
            )
            .route("/api/v1/admin/blocklist/ip/check", get(blocklist_check))
            .fallback(fallback)
            .with_state(ctx);

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        Self {
            base_url: format!("http://{addr}"),
            captured,
            handle,
        }
    }

    pub async fn ingest_requests(&self) -> Vec<CapturedRequest> {
        self.captured
            .lock()
            .await
            .iter()
            .filter(|r| r.path == "/api/v1/ingest")
            .cloned()
            .collect()
    }

    pub async fn blocklist_checks(&self) -> usize {
        self.captured
            .lock()
            .await
            .iter()
            .filter(|r| r.path == "/api/v1/admin/blocklist/ip/check")
            .count()
    }
}

async fn ingest(State(ctx): State<Ctx>, headers: HeaderMap, body: Bytes) -> impl IntoResponse {
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
    };
    let raw = String::from_utf8_lossy(&body).to_string();
    let parsed: Option<Value> = serde_json::from_str(&raw).ok();

    ctx.captured.lock().await.push(CapturedRequest {
        path: "/api/v1/ingest".into(),
        api_key: header("x-api-key"),
        environment_id: header("x-environment-id"),
        authorization: header("authorization"),
        body: parsed.clone(),
        raw_body: raw.clone(),
    });

    match ctx.behavior {
        Behavior::Unauthorized => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "unauthorized" })),
            )
        }
        Behavior::ServerError => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "boom" })),
            )
        }
        Behavior::ForbiddenEmpty => return (StatusCode::FORBIDDEN, Json(json!({}))),
        Behavior::Normal => {}
    }

    if header("authorization").is_some() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Authorization must not be used" })),
        );
    }
    if header("x-api-key").is_none() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "missing required header: X-API-Key" })),
        );
    }
    if header("x-environment-id").is_none() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "missing required header: X-Environment-ID" })),
        );
    }

    let Some(Value::Object(obj)) = parsed else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "missing required field: payload" })),
        );
    };
    let payload = obj.get("payload").cloned().unwrap_or(Value::Null);

    if let Some(missing) = missing_field(&payload) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("missing required field: {missing}") })),
        );
    }

    let lowered = raw.to_lowercase();
    if lowered.contains("<script") || lowered.contains("drop table") {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({
                "verdict": "BLOCK",
                "anomaly_score": 0.97,
                "event_id": "evt_block",
                "reason": "xss detected",
            })),
        );
    }

    (
        StatusCode::OK,
        Json(json!({
            "verdict": "ALLOW",
            "anomaly_score": 0.01,
            "event_id": "evt_allow",
        })),
    )
}

fn missing_field(payload: &Value) -> Option<&'static str> {
    let event = payload.get("event")?;
    if !event.is_object() {
        return Some("event.type");
    }
    for field in ["type", "method", "path"] {
        let present = event
            .get(field)
            .and_then(Value::as_str)
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false);
        if !present {
            return Some(match field {
                "type" => "event.type",
                "method" => "event.method",
                _ => "event.path",
            });
        }
    }
    let ip_present = payload
        .get("actor")
        .and_then(|a| a.get("ip"))
        .and_then(Value::as_str)
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false);
    if !ip_present {
        return Some("actor.ip");
    }
    None
}

async fn blocklist_check(State(ctx): State<Ctx>) -> impl IntoResponse {
    ctx.captured.lock().await.push(CapturedRequest {
        path: "/api/v1/admin/blocklist/ip/check".into(),
        api_key: None,
        environment_id: None,
        authorization: None,
        body: None,
        raw_body: String::new(),
    });
    let blocked = ctx.blocklist_blocked;
    (
        StatusCode::OK,
        Json(json!({ "blocked": blocked, "reason": if blocked { "test" } else { "" } })),
    )
}

async fn create_block() -> impl IntoResponse {
    (
        StatusCode::OK,
        Json(json!({
            "id": "blk_1",
            "type": "ip",
            "value": "203.0.113.9",
            "reason": "test",
            "environment_id": "00000000-0000-0000-0000-000000000000",
        })),
    )
}

async fn list_blocklist() -> impl IntoResponse {
    Json(json!([{
        "id": "blk_1",
        "type": "ip",
        "value": "203.0.113.9",
        "reason": "test",
        "environment_id": "00000000-0000-0000-0000-000000000000",
    }]))
}

async fn delete_block() -> impl IntoResponse {
    (StatusCode::OK, Json(json!({ "ok": true })))
}

async fn fallback() -> impl IntoResponse {
    (StatusCode::OK, Json(json!({})))
}
