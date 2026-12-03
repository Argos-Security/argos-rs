mod support;

use std::collections::HashMap;

use argos_sdk::{ArgosClient, ArgosConfig, ArgosError};
use serde_json::{json, Value};
use support::StrictServer;

async fn make_client(server: &StrictServer) -> ArgosClient {
    ArgosClient::new(
        ArgosConfig::new("test_api_key")
            .base_url(&server.base_url)
            .environment_id("00000000-0000-0000-0000-000000000000"),
    )
    .await
    .unwrap()
}

fn flat(event_type: &str) -> HashMap<String, Value> {
    HashMap::from([
        ("event_type".to_string(), json!(event_type)),
        ("user_id".to_string(), json!("u1")),
        ("ip".to_string(), json!("198.51.100.10")),
    ])
}

#[tokio::test]
async fn test_outgoing_headers_match_contract() {
    let server = StrictServer::start().await;
    let client = make_client(&server).await;

    client.ingest(flat("login"), None).await.unwrap();

    let requests = server.ingest_requests().await;
    let req = requests.first().expect("an ingest request");
    assert_eq!(req.api_key.as_deref(), Some("test_api_key"));
    assert_eq!(
        req.environment_id.as_deref(),
        Some("00000000-0000-0000-0000-000000000000")
    );
    assert!(req.authorization.is_none(), "must not send Authorization");
}

#[tokio::test]
async fn test_flat_event_is_normalised_to_v2() {
    let server = StrictServer::start().await;
    let client = make_client(&server).await;

    let mut payload = flat("login");
    payload.insert("user_agent".into(), json!("contract-test"));
    client.ingest(payload, None).await.unwrap();

    let req = server.ingest_requests().await.remove(0);
    let body = req.body.expect("JSON body");
    let payload = &body["payload"];
    assert_eq!(payload["schema_version"], 2);
    assert_eq!(payload["event"]["type"], "login");
    assert_eq!(payload["event"]["method"], "POST");
    assert_eq!(payload["event"]["path"], "/");
    assert!(payload["event"]["timestamp"].as_str().is_some());
    assert_eq!(payload["actor"]["ip"], "198.51.100.10");
    assert_eq!(payload["actor"]["user_id"], "u1");
    assert_eq!(payload["actor"]["ua"], "contract-test");
}

#[tokio::test]
async fn test_structured_event_passes_through() {
    let server = StrictServer::start().await;
    let client = make_client(&server).await;

    let payload = HashMap::from([
        ("schema_version".to_string(), json!(2)),
        (
            "event".to_string(),
            json!({"type": "purchase", "method": "POST", "path": "/pay"}),
        ),
        (
            "actor".to_string(),
            json!({"ip": "198.51.100.12", "user_id": "u2"}),
        ),
        ("data".to_string(), json!({"body": "{\"amount\":10}"})),
    ]);
    client.ingest(payload, None).await.unwrap();

    let req = server.ingest_requests().await.remove(0);
    let body = req.body.expect("JSON body");
    assert_eq!(body["payload"]["event"]["type"], "purchase");
    assert_eq!(body["payload"]["actor"]["ip"], "198.51.100.12");
}

#[tokio::test]
async fn test_rejects_flat_event_without_event_type() {
    let server = StrictServer::start().await;
    let client = make_client(&server).await;

    let payload = HashMap::from([("user_id".to_string(), json!("u1"))]);
    let err = client.ingest(payload, None).await.unwrap_err();

    match err {
        ArgosError::Validation(message) => assert!(
            message.contains("event.type"),
            "error must name event.type: {message}"
        ),
        other => panic!("expected Validation, got {other:?}"),
    }
    assert!(server.ingest_requests().await.is_empty());
}

#[tokio::test]
async fn test_rejects_structured_event_missing_type() {
    let server = StrictServer::start().await;
    let client = make_client(&server).await;

    let payload = HashMap::from([
        (
            "event".to_string(),
            json!({"method": "POST", "path": "/"}),
        ),
        ("actor".to_string(), json!({"ip": "198.51.100.14"})),
    ]);
    let err = client.ingest(payload, None).await.unwrap_err();

    match err {
        ArgosError::Validation(message) => assert!(message.contains("event.type")),
        other => panic!("expected Validation, got {other:?}"),
    }
    assert!(server.ingest_requests().await.is_empty());
}

#[tokio::test]
async fn test_rejects_when_actor_ip_cannot_be_derived() {
    let server = StrictServer::start().await;
    let client = make_client(&server).await;

    let payload = HashMap::from([(
        "event".to_string(),
        json!({"type": "login", "method": "POST", "path": "/"}),
    )]);
    let err = client.ingest(payload, None).await.unwrap_err();

    match err {
        ArgosError::Validation(message) => assert!(message.contains("actor.ip")),
        other => panic!("expected Validation, got {other:?}"),
    }
    assert!(server.ingest_requests().await.is_empty());
}

#[tokio::test]
async fn test_block_response_is_surfaced() {
    let server = StrictServer::start().await;
    let client = make_client(&server).await;

    let mut payload = flat("login");
    payload.insert("body".into(), json!("<script>alert(1)</script>"));

    let event = client.ingest(payload, None).await.unwrap();
    assert_eq!(event.get_verdict(), "BLOCK");
    assert_eq!(event.get_reason().as_deref(), Some("xss detected"));
}
