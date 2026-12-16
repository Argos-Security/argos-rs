#![cfg(feature = "axum")]

mod support;

use argos_sdk::middleware::axum::ArgosLayer;
use argos_sdk::middleware::{MiddlewareConfig, Mode};
use argos_sdk::{ArgosClient, ArgosConfig};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::routing::{get, post};
use axum::Router;
use tower::ServiceExt;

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

fn app(client: ArgosClient) -> Router {
    Router::new()
        .route("/", get(|| async { "ok" }))
        .route("/health", get(|| async { "healthy" }))
        .route(
            "/api/todos",
            post(|body: String| async move { format!("got:{body}") }),
        )
        .layer(ArgosLayer::new(
            client,
            MiddlewareConfig::new().mode(Mode::Sync),
        ))
}

#[tokio::test]
async fn allow_passes_through() {
    let server = StrictServer::start().await;
    let client = make_client(&server).await;

    let res = app(client)
        .oneshot(
            Request::builder()
                .uri("/")
                .header("x-forwarded-for", "198.51.100.10")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn block_returns_403_with_verdict_and_reason() {
    let server = StrictServer::start().await;
    let client = make_client(&server).await;

    let res = app(client)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/todos")
                .header("x-forwarded-for", "198.51.100.11")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"text":"<script>alert(1)</script>"}"#))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    assert_eq!(res.headers().get("x-argos-verdict").unwrap(), "BLOCK");
    assert_eq!(res.headers().get("x-argos-reason").unwrap(), "xss detected");
}

#[tokio::test]
async fn excluded_path_is_not_ingested() {
    let server = StrictServer::start().await;
    let client = make_client(&server).await;

    let res = app(client)
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::OK);
    assert!(server.ingest_requests().await.is_empty());
}

#[tokio::test]
async fn body_is_forwarded_to_the_handler() {
    let server = StrictServer::start().await;
    let client = make_client(&server).await;
    let body = r#"{"text":"buy milk"}"#;

    let res = app(client)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/todos")
                .header("x-forwarded-for", "198.51.100.12")
                .header("content-type", "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&bytes), format!("got:{body}"));
}
