//! Tests target [SpecValidationService] directly through its outbound
//! ports (`SpecSource` + `Clock`) — no HTTP, no real time, no wiremock.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use argos_sdk::application::services::SpecValidationService;
use argos_sdk::ports::outbound::{Clock, Diagnostics, SpecSource};
use async_trait::async_trait;
use serde_json::json;

fn mini_spec_json() -> String {
    serde_json::to_string(&json!({
        "openapi": "3.0.0",
        "paths": {
            "/api/todos": {
                "get":  { "summary": "list" },
                "post": {
                    "summary": "create",
                    "requestBody": { "content": { "application/json": { "schema": {} } } }
                }
            },
            "/api/todos/{id}": {
                "patch":  { "summary": "update" },
                "delete": { "summary": "destroy" }
            }
        }
    }))
    .unwrap()
}

// ─── Stub ports ──────────────────────────────────────────────────────────

struct StubSpecSource {
    call_count: Mutex<usize>,
    response: Mutex<Option<String>>,
}

#[async_trait]
impl SpecSource for StubSpecSource {
    async fn fetch(&self) -> Result<Option<String>, String> {
        *self.call_count.lock().unwrap() += 1;
        Ok(self.response.lock().unwrap().clone())
    }
}

struct StubClock {
    now: Mutex<Instant>,
}

impl Clock for StubClock {
    fn now(&self) -> Instant {
        *self.now.lock().unwrap()
    }
}

struct NullDiagnostics;
impl Diagnostics for NullDiagnostics {
    fn info(&self, _: &str) {}
    fn warn(&self, _: &str) {}
    fn error(&self, _: &str) {}
}

fn make(
    return_spec: bool,
    ttl: Duration,
) -> (SpecValidationService, Arc<StubSpecSource>, Arc<StubClock>) {
    let response = if return_spec {
        Some(mini_spec_json())
    } else {
        None
    };
    let src = Arc::new(StubSpecSource {
        call_count: Mutex::new(0),
        response: Mutex::new(response),
    });
    let clock = Arc::new(StubClock {
        now: Mutex::new(Instant::now()),
    });
    let svc = SpecValidationService::new(
        src.clone() as Arc<dyn SpecSource>,
        Some(clock.clone() as Arc<dyn Clock>),
        Arc::new(NullDiagnostics),
        ttl,
    );
    (svc, src, clock)
}

// ─── Tests ───────────────────────────────────────────────────────────────

#[tokio::test]
async fn initialize_loads_spec() {
    let (svc, _, _) = make(true, Duration::from_secs(3600));
    svc.initialize().await;
    assert!(svc.is_loaded().await);
    assert_eq!(svc.path_count().await, 2);
}

#[tokio::test]
async fn initialize_swallows_errors() {
    let (svc, _, _) = make(false, Duration::from_secs(3600));
    svc.initialize().await;
    assert!(!svc.is_loaded().await);
}

#[tokio::test]
async fn validate_returns_none_when_spec_not_loaded() {
    let (svc, _, _) = make(false, Duration::from_secs(3600));
    let r = svc
        .validate("GET", "/api/todos", &HashMap::new(), &HashMap::new(), None)
        .await;
    assert!(r.is_none());
}

#[tokio::test]
async fn validate_happy_path() {
    let (svc, _, _) = make(true, Duration::from_secs(3600));
    svc.initialize().await;
    let r = svc
        .validate("GET", "/api/todos", &HashMap::new(), &HashMap::new(), None)
        .await
        .unwrap();
    assert!(r.valid);
    assert!(r.route_matched);
    assert_eq!(r.matched_path.as_deref(), Some("/api/todos"));
    assert!(r.violations.is_empty());
}

#[tokio::test]
async fn validate_param_path() {
    let (svc, _, _) = make(true, Duration::from_secs(3600));
    svc.initialize().await;
    let r = svc
        .validate(
            "PATCH",
            "/api/todos/42",
            &HashMap::new(),
            &HashMap::new(),
            None,
        )
        .await
        .unwrap();
    assert!(r.valid);
    assert_eq!(r.matched_path.as_deref(), Some("/api/todos/{id}"));
}

#[tokio::test]
async fn validate_unknown_route_severity_80() {
    let (svc, _, _) = make(true, Duration::from_secs(3600));
    svc.initialize().await;
    let r = svc
        .validate("GET", "/no/such", &HashMap::new(), &HashMap::new(), None)
        .await
        .unwrap();
    assert!(!r.valid);
    assert!(!r.route_matched);
    assert_eq!(r.violations.len(), 1);
    assert_eq!(r.violations[0].kind, "UNKNOWN_ROUTE");
    assert_eq!(r.violations[0].severity, 80);
}

#[tokio::test]
async fn validate_method_not_allowed_reports_unknown_route() {
    let (svc, _, _) = make(true, Duration::from_secs(3600));
    svc.initialize().await;
    let r = svc
        .validate("PUT", "/api/todos", &HashMap::new(), &HashMap::new(), None)
        .await
        .unwrap();
    assert!(!r.valid);
    assert!(r.route_matched);
    assert_eq!(r.violations[0].kind, "UNKNOWN_ROUTE");
    assert!(r.violations[0].message.contains("PUT"));
}

#[tokio::test]
async fn validate_malformed_body_severity_50() {
    let (svc, _, _) = make(true, Duration::from_secs(3600));
    svc.initialize().await;
    let r = svc
        .validate(
            "POST",
            "/api/todos",
            &HashMap::new(),
            &HashMap::new(),
            Some("this is not json"),
        )
        .await
        .unwrap();
    assert!(!r.valid);
    assert!(r.route_matched);
    assert_eq!(r.violations[0].kind, "INVALID_BODY");
    assert_eq!(r.violations[0].severity, 50);
}

#[tokio::test]
async fn cache_refreshes_after_ttl() {
    let (svc, src, clock) = make(true, Duration::from_secs(1800));
    svc.initialize().await;
    assert_eq!(*src.call_count.lock().unwrap(), 1);

    svc.validate("GET", "/api/todos", &HashMap::new(), &HashMap::new(), None)
        .await;
    assert_eq!(*src.call_count.lock().unwrap(), 1, "still cached");

    // jump past TTL
    *clock.now.lock().unwrap() += Duration::from_secs(3600);
    svc.validate("GET", "/api/todos", &HashMap::new(), &HashMap::new(), None)
        .await;
    assert_eq!(*src.call_count.lock().unwrap(), 2, "refreshed");
}
