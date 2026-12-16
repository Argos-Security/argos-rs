// End-to-end demo against an in-process strict mock of the ingestion service.
//
//   cargo run --example demo --features axum
//
// The mock enforces the same headers and v2 fields as the real service, so this
// exercises normalisation, transport, verdict parsing and BLOCK handling with
// no API key or network.

use std::collections::HashMap;
use std::sync::Arc;

use argos_sdk::{ArgosClient, ArgosConfig};
use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::post,
    Json, Router,
};
use serde_json::{json, Value};
use tokio::sync::Mutex;

#[derive(Clone)]
struct Ctx {
    seen: Arc<Mutex<Vec<Value>>>,
}

fn header(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
}

fn missing_field(payload: &Value) -> Option<&'static str> {
    let event = payload.get("event")?.as_object()?;
    for field in ["type", "method", "path"] {
        if event
            .get(field)
            .and_then(Value::as_str)
            .map(|v| v.trim().is_empty())
            .unwrap_or(true)
        {
            return Some(match field {
                "type" => "event.type",
                "method" => "event.method",
                _ => "event.path",
            });
        }
    }
    let ip = payload
        .get("actor")
        .and_then(|a| a.get("ip"))
        .and_then(Value::as_str)
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false);
    if !ip {
        return Some("actor.ip");
    }
    None
}

async fn ingest(State(ctx): State<Ctx>, headers: HeaderMap, body: Bytes) -> impl IntoResponse {
    let raw = String::from_utf8_lossy(&body).to_string();
    let parsed: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
    ctx.seen.lock().await.push(parsed.clone());

    if header(&headers, "authorization").is_some() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "Authorization must not be used"})),
        );
    }
    if header(&headers, "x-api-key").is_none() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "missing X-API-Key"})),
        );
    }
    if header(&headers, "x-environment-id").is_none() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "missing X-Environment-ID"})),
        );
    }

    let payload = parsed.get("payload").cloned().unwrap_or(Value::Null);
    if let Some(missing) = missing_field(&payload) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": format!("missing required field: {missing}")})),
        );
    }

    if raw.to_lowercase().contains("<script") || raw.to_lowercase().contains("drop table") {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({
                "verdict": "BLOCK",
                "anomaly_score": 0.97,
                "event_id": "evt_block",
                "reason": "xss detected (mock)",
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

async fn fallback() -> impl IntoResponse {
    (StatusCode::OK, Json(json!({})))
}

#[tokio::main]
async fn main() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new()
        .route("/api/v1/ingest", post(ingest))
        .fallback(fallback)
        .with_state(Ctx { seen: seen.clone() });

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client = ArgosClient::new(
        ArgosConfig::new("demo-key")
            .base_url(format!("http://{addr}"))
            .environment_id("00000000-0000-0000-0000-000000000000")
            .auto_block_on_block(false),
    )
    .await
    .unwrap();

    let benign = HashMap::from([
        ("event_type".to_string(), json!("login")),
        ("user_id".to_string(), json!("user123")),
        ("ip".to_string(), json!("203.0.113.7")),
    ]);
    let event = client.ingest(benign, None).await.unwrap();
    println!(
        "benign  -> verdict={} blocked={}",
        event.get_verdict(),
        event.is_blocked()
    );

    let malicious = HashMap::from([
        ("event_type".to_string(), json!("login")),
        ("user_id".to_string(), json!("attacker")),
        ("ip".to_string(), json!("198.51.100.7")),
        ("body".to_string(), json!("<script>alert(1)</script>")),
    ]);
    let event = client.ingest(malicious, None).await.unwrap();
    println!(
        "xss     -> verdict={} blocked={} reason={}",
        event.get_verdict(),
        event.is_blocked(),
        event.get_reason().unwrap_or_default()
    );

    // Show that the SDK actually sent v2, not the flat input.
    let sent = seen.lock().await;
    let payload = &sent[sent.len() - 1]["payload"];
    println!(
        "sent    -> event={} actor={}",
        payload["event"], payload["actor"]
    );
}
