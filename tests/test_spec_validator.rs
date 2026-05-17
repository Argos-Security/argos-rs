use std::collections::HashMap;
use std::time::Duration;

use argos_sdk::validation::SpecValidator;
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn mini_spec() -> serde_json::Value {
    json!({
        "openapi": "3.0.0",
        "paths": {
            "/api/todos": {
                "get":  { "summary": "list" },
                "post": {
                    "summary": "create",
                    "requestBody": {
                        "content": { "application/json": { "schema": {} } }
                    }
                }
            },
            "/api/todos/{id}": {
                "patch":  { "summary": "update" },
                "delete": { "summary": "destroy" }
            }
        }
    })
}

async fn mount_spec(server: &MockServer, status: u16) {
    Mock::given(method("GET"))
        .and(path("/api/v1/spec"))
        .respond_with(if status == 200 {
            ResponseTemplate::new(200).set_body_json(json!({
                "spec": serde_json::to_string(&mini_spec()).unwrap()
            }))
        } else {
            ResponseTemplate::new(status)
        })
        .mount(server)
        .await;
}

fn make_validator(server_url: &str) -> SpecValidator {
    SpecValidator::new(server_url.to_string(), "key".to_string(), reqwest::Client::new())
}

#[tokio::test]
async fn initialize_loads_spec() {
    let server = MockServer::start().await;
    mount_spec(&server, 200).await;
    let v = make_validator(&server.uri());
    v.initialize().await;
    assert!(v.is_loaded().await);
    assert_eq!(v.path_count().await, 2);
}

#[tokio::test]
async fn initialize_swallows_errors() {
    let server = MockServer::start().await;
    mount_spec(&server, 500).await;
    let v = make_validator(&server.uri());
    v.initialize().await;
    assert!(!v.is_loaded().await);
}

#[tokio::test]
async fn validate_returns_none_when_spec_not_loaded() {
    let server = MockServer::start().await;
    mount_spec(&server, 500).await;
    let v = make_validator(&server.uri());
    let result = v
        .validate("GET", "/api/todos", &HashMap::new(), &HashMap::new(), None)
        .await;
    assert!(result.is_none());
}

#[tokio::test]
async fn validate_happy_path() {
    let server = MockServer::start().await;
    mount_spec(&server, 200).await;
    let v = make_validator(&server.uri());
    v.initialize().await;

    let result = v
        .validate("GET", "/api/todos", &HashMap::new(), &HashMap::new(), None)
        .await
        .expect("loaded");
    assert!(result.valid);
    assert!(result.route_matched);
    assert_eq!(result.matched_path.as_deref(), Some("/api/todos"));
    assert!(result.violations.is_empty());
}

#[tokio::test]
async fn validate_param_path() {
    let server = MockServer::start().await;
    mount_spec(&server, 200).await;
    let v = make_validator(&server.uri());
    v.initialize().await;

    let result = v
        .validate("PATCH", "/api/todos/42", &HashMap::new(), &HashMap::new(), None)
        .await
        .expect("loaded");
    assert!(result.valid);
    assert_eq!(result.matched_path.as_deref(), Some("/api/todos/{id}"));
}

#[tokio::test]
async fn validate_unknown_route_severity_80() {
    let server = MockServer::start().await;
    mount_spec(&server, 200).await;
    let v = make_validator(&server.uri());
    v.initialize().await;

    let result = v
        .validate("GET", "/no/such", &HashMap::new(), &HashMap::new(), None)
        .await
        .expect("loaded");
    assert!(!result.valid);
    assert!(!result.route_matched);
    assert_eq!(result.violations.len(), 1);
    assert_eq!(result.violations[0].kind, "UNKNOWN_ROUTE");
    assert_eq!(result.violations[0].severity, 80);
}

#[tokio::test]
async fn validate_method_not_allowed_reports_unknown_route() {
    let server = MockServer::start().await;
    mount_spec(&server, 200).await;
    let v = make_validator(&server.uri());
    v.initialize().await;

    let result = v
        .validate("PUT", "/api/todos", &HashMap::new(), &HashMap::new(), None)
        .await
        .expect("loaded");
    assert!(!result.valid);
    assert!(result.route_matched);
    assert_eq!(result.violations[0].kind, "UNKNOWN_ROUTE");
    assert!(result.violations[0].message.contains("PUT"));
}

#[tokio::test]
async fn validate_malformed_body_severity_50() {
    let server = MockServer::start().await;
    mount_spec(&server, 200).await;
    let v = make_validator(&server.uri());
    v.initialize().await;

    let result = v
        .validate(
            "POST",
            "/api/todos",
            &HashMap::new(),
            &HashMap::new(),
            Some("this is not json"),
        )
        .await
        .expect("loaded");
    assert!(!result.valid);
    assert!(result.route_matched);
    assert_eq!(result.violations[0].kind, "INVALID_BODY");
    assert_eq!(result.violations[0].severity, 50);
}

#[tokio::test]
async fn cache_refreshes_after_ttl() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/spec"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "spec": serde_json::to_string(&mini_spec()).unwrap()
        })))
        .mount(&server)
        .await;

    let v = SpecValidator::with_ttl(
        server.uri(),
        "key",
        reqwest::Client::new(),
        Duration::from_millis(30),
    );
    v.initialize().await;
    let received_before = server.received_requests().await.unwrap().len();
    assert_eq!(received_before, 1);

    v.validate("GET", "/api/todos", &HashMap::new(), &HashMap::new(), None).await;
    assert_eq!(server.received_requests().await.unwrap().len(), 1);

    tokio::time::sleep(Duration::from_millis(60)).await;
    v.validate("GET", "/api/todos", &HashMap::new(), &HashMap::new(), None).await;
    assert_eq!(server.received_requests().await.unwrap().len(), 2);
}
