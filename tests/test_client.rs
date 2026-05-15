use argos_sdk::{ArgosClient, ArgosConfig};
use wiremock::{Mock, MockServer, ResponseTemplate, matchers::{method, path}};
use serde_json::json;

async fn make_client(base_url: &str) -> ArgosClient {
    ArgosClient::new(
        ArgosConfig::new("test_api_key")
            .base_url(base_url)
            .auto_block_on_block(false),  // avoid side-effects in tests
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn test_ingest_allow() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/api/v1/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"environment_id":"env1"})))
        .mount(&server).await;
    Mock::given(method("POST")).and(path("/api/v1/ingest"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id":"ev1","signal":"ALLOW"})))
        .mount(&server).await;

    let client = make_client(&server.uri()).await;
    let event = client.ingest(
        std::collections::HashMap::from([("test".to_string(), json!("value"))]),
        None,
    ).await.unwrap();

    assert_eq!(event.get_verdict(), "ALLOW");
    assert!(!event.is_blocked());
}

#[tokio::test]
async fn test_ingest_block_on_403() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/api/v1/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(&server).await;
    Mock::given(method("POST")).and(path("/api/v1/ingest"))
        .respond_with(ResponseTemplate::new(403).set_body_json(json!({"id":"ev2","signal":"BLOCK"})))
        .mount(&server).await;

    let client = make_client(&server.uri()).await;
    let event = client.ingest(
        std::collections::HashMap::from([("xss".to_string(), json!("<script>alert(1)</script>"))]),
        None,
    ).await.unwrap();  // Must NOT return Err — 403 is a valid BLOCK signal

    assert_eq!(event.get_verdict(), "BLOCK");
    assert!(event.is_blocked());
}

#[tokio::test]
async fn test_ingest_block_synthetic_when_no_body() {
    // 403 with empty body → synthetic BLOCK event
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/api/v1/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(&server).await;
    Mock::given(method("POST")).and(path("/api/v1/ingest"))
        .respond_with(ResponseTemplate::new(403).set_body_string(""))
        .mount(&server).await;

    let client = make_client(&server.uri()).await;
    let event = client.ingest(std::collections::HashMap::new(), None).await.unwrap();
    assert_eq!(event.get_verdict(), "BLOCK");
}

#[tokio::test]
async fn test_ingest_401_returns_auth_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/api/v1/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(&server).await;
    Mock::given(method("POST")).and(path("/api/v1/ingest"))
        .respond_with(ResponseTemplate::new(401).set_body_string("Unauthorized"))
        .mount(&server).await;

    let client = make_client(&server.uri()).await;
    let err = client.ingest(std::collections::HashMap::new(), None).await.unwrap_err();
    assert!(matches!(err, argos_sdk::ArgosError::Authentication { .. }));
}

#[tokio::test]
async fn test_is_blocked_cache_hit() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path("/api/v1/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(&server).await;
    Mock::given(method("GET")).and(path("/api/v1/admin/blocklist/ip/check"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"blocked":true,"reason":"test"})))
        .expect(1)  // Must only be called once; second call hits cache
        .mount(&server).await;

    let client = make_client(&server.uri()).await;
    let (b1, _) = client.is_blocked("1.2.3.4").await.unwrap();
    let (b2, _) = client.is_blocked("1.2.3.4").await.unwrap();  // cache hit
    assert!(b1);
    assert!(b2);
}
