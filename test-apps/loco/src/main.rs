// Loco-rs is built on Axum. The `loco` feature on the Argos SDK is a
// re-export of the Axum middleware. This file proves the feature
// compiles and runs against the same shape as a Loco controller.

use argos_sdk::middleware::loco::ArgosLayer;
use argos_sdk::middleware::{MiddlewareConfig, Mode};
use argos_sdk::{ArgosClient, ArgosConfig};
use axum::{routing::get, Json, Router, extract::State};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

#[derive(Clone, Serialize)]
struct Todo { id: u32, text: String, completed: bool }

#[derive(Deserialize)]
struct CreateTodo { text: Option<String> }

#[derive(Clone)]
struct AppState { todos: Arc<Mutex<Vec<Todo>>>, next: Arc<Mutex<u32>> }

async fn index() -> Json<serde_json::Value> {
    Json(serde_json::json!({"ok": true, "framework": "loco"}))
}

async fn list(State(s): State<AppState>) -> Json<Vec<Todo>> {
    Json(s.todos.lock().unwrap().clone())
}

async fn create(State(s): State<AppState>, Json(body): Json<CreateTodo>) -> Json<Todo> {
    let mut n = s.next.lock().unwrap();
    let todo = Todo { id: *n, text: body.text.unwrap_or_default(), completed: false };
    *n += 1;
    s.todos.lock().unwrap().push(todo.clone());
    Json(todo)
}

#[tokio::main]
async fn main() {
    let api_key = std::env::var("ARGOS_API_KEY")
        .unwrap_or_else(|_| "argus_env_f52569707c0778c53a85203022e59a95".into());
    let client = ArgosClient::new(ArgosConfig::new(api_key)).await.unwrap();
    let port: u16 = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(18606);

    let state = AppState {
        todos: Arc::new(Mutex::new(vec![
            Todo { id: 1, text: "Learn Rust".into(), completed: false },
            Todo { id: 2, text: "Integrate Argos".into(), completed: true },
        ])),
        next: Arc::new(Mutex::new(3)),
    };

    let app = Router::new()
        .route("/", get(index))
        .route("/api/todos", get(list).post(create))
        .with_state(state)
        .layer(ArgosLayer::new(client, MiddlewareConfig::new().mode(Mode::Sync).check_blocklist(false)));

    println!("[loco] http://localhost:{port}");
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}
