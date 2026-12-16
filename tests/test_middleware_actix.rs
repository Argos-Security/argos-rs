#![cfg(feature = "actix-web")]

mod support;

use actix_web::{test, web, App, HttpResponse};
use argos_sdk::middleware::actix::ArgosMiddlewareFactory;
use argos_sdk::middleware::{MiddlewareConfig, Mode};
use argos_sdk::{ArgosClient, ArgosConfig};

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

macro_rules! app {
    ($client:expr) => {
        test::init_service(
            App::new()
                .wrap(ArgosMiddlewareFactory::new(
                    $client,
                    MiddlewareConfig::new().mode(Mode::Sync),
                ))
                .route(
                    "/",
                    web::get().to(|| async { HttpResponse::Ok().body("ok") }),
                )
                .route(
                    "/health",
                    web::get().to(|| async { HttpResponse::Ok().body("healthy") }),
                )
                .route(
                    "/api/todos",
                    web::post().to(|body: String| async move { HttpResponse::Ok().body(body) }),
                ),
        )
        .await
    };
}

#[actix_web::test]
async fn allow_passes_through() {
    let server = StrictServer::start().await;
    let client = make_client(&server).await;
    let app = app!(client);

    let req = test::TestRequest::get()
        .uri("/")
        .insert_header(("x-forwarded-for", "198.51.100.10"))
        .to_request();
    let res = test::call_service(&app, req).await;

    assert!(res.status().is_success());
}

#[actix_web::test]
async fn block_returns_403_with_verdict_and_reason() {
    let server = StrictServer::start().await;
    let client = make_client(&server).await;
    let app = app!(client);

    let req = test::TestRequest::post()
        .uri("/api/todos")
        .insert_header(("x-forwarded-for", "198.51.100.11"))
        .insert_header(("content-type", "application/json"))
        .set_payload(r#"{"text":"<script>alert(1)</script>"}"#)
        .to_request();
    let res = test::call_service(&app, req).await;

    assert_eq!(res.status(), 403);
    assert_eq!(res.headers().get("x-argos-verdict").unwrap(), "BLOCK");
    assert_eq!(res.headers().get("x-argos-reason").unwrap(), "xss detected");
}

#[actix_web::test]
async fn excluded_path_is_not_ingested() {
    let server = StrictServer::start().await;
    let client = make_client(&server).await;
    let app = app!(client);

    let req = test::TestRequest::get().uri("/health").to_request();
    let res = test::call_service(&app, req).await;

    assert!(res.status().is_success());
    assert!(server.ingest_requests().await.is_empty());
}
