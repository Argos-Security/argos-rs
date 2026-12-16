mod support;

use std::collections::HashMap;

use argos_sdk::{ArgosClient, ArgosConfig};
use serde_json::{json, Value};
use support::{Behavior, StrictServer};

async fn make_client(server: &StrictServer, auto_block: bool) -> ArgosClient {
    ArgosClient::new(
        ArgosConfig::new("test_api_key")
            .base_url(&server.base_url)
            .environment_id("00000000-0000-0000-0000-000000000000")
            .auto_block_on_block(auto_block),
    )
    .await
    .unwrap()
}

/// Flat convenience event; normalised to v2 by the SDK.
fn flat(event_type: &str) -> HashMap<String, Value> {
    HashMap::from([
        ("event_type".to_string(), json!(event_type)),
        ("user_id".to_string(), json!("u1")),
        ("ip".to_string(), json!("198.51.100.10")),
    ])
}

#[tokio::test]
async fn test_ingest_allow() {
    let server = StrictServer::start().await;
    let client = make_client(&server, false).await;

    let event = client.ingest(flat("login"), None).await.unwrap();

    assert_eq!(event.get_verdict(), "ALLOW");
    assert!(!event.is_blocked());
}

#[tokio::test]
async fn test_ingest_block_on_403() {
    let server = StrictServer::start().await;
    let client = make_client(&server, false).await;

    let mut payload = flat("login");
    payload.insert("body".into(), json!("<script>alert(1)</script>"));

    let event = client.ingest(payload, None).await.unwrap();

    assert_eq!(event.get_verdict(), "BLOCK");
    assert!(event.is_blocked());
    assert_eq!(event.get_reason().as_deref(), Some("xss detected"));
}

#[tokio::test]
async fn test_ingest_block_synthetic_when_no_body() {
    let server = StrictServer::with_behavior(Behavior::ForbiddenEmpty).await;
    let client = make_client(&server, false).await;

    let event = client.ingest(flat("login"), None).await.unwrap();
    assert_eq!(event.get_verdict(), "BLOCK");
}

#[tokio::test]
async fn test_ingest_401_returns_auth_error() {
    let server = StrictServer::with_behavior(Behavior::Unauthorized).await;
    let client = make_client(&server, false).await;

    let err = client.ingest(flat("login"), None).await.unwrap_err();
    assert!(matches!(err, argos_sdk::ArgosError::Authentication { .. }));
}

#[tokio::test]
async fn test_is_blocked_cache_hit() {
    let server = StrictServer::blocked().await;
    let client = make_client(&server, false).await;

    let (b1, _) = client.is_blocked("1.2.3.4").await.unwrap();
    let (b2, _) = client.is_blocked("1.2.3.4").await.unwrap();

    assert!(b1);
    assert!(b2);
    assert_eq!(
        server.blocklist_checks().await,
        1,
        "second call must hit the cache"
    );
}

#[tokio::test]
async fn test_auto_block_caches_offending_ip() {
    let server = StrictServer::start().await;
    let client = make_client(&server, true).await;

    let mut payload = flat("login");
    payload.insert("ip".into(), json!("198.51.100.20"));
    payload.insert("body".into(), json!("'; DROP TABLE users; --"));

    let event = client.ingest(payload, None).await.unwrap();
    assert!(event.is_blocked());

    // The BLOCK verdict populated the local cache synchronously.
    let (blocked, reason) = client.is_blocked("198.51.100.20").await.unwrap();
    assert!(blocked);
    assert!(reason.unwrap_or_default().contains("Auto-blocked"));
    assert_eq!(server.blocklist_checks().await, 0);
}
