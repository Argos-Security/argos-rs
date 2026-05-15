use actix_files::Files;
use actix_web::{
    delete, get, patch, post,
    web::{Data, Json, Path},
    App, HttpResponse, HttpServer, Responder,
};
use argos_sdk::{
    middleware::actix::ArgosMiddlewareFactory,
    middleware::{MiddlewareConfig, Mode},
    ArgosClient, ArgosConfig,
};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

// ─── Models ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Todo {
    id:        u32,
    text:      String,
    completed: bool,
}

struct AppState {
    todos:   Mutex<Vec<Todo>>,
    next_id: Mutex<u32>,
}

#[derive(Deserialize)]
struct CreateTodo {
    text: String,
}

#[derive(Deserialize)]
struct PatchTodo {
    completed: Option<bool>,
}

// ─── Handlers ─────────────────────────────────────────────────────────────────

#[get("/api/todos")]
async fn get_todos(state: Data<AppState>) -> impl Responder {
    let todos = state.todos.lock().unwrap();
    HttpResponse::Ok().json(todos.clone())
}

#[post("/api/todos")]
async fn create_todo(
    state: Data<AppState>,
    body:  Json<CreateTodo>,
) -> impl Responder {
    let mut todos   = state.todos.lock().unwrap();
    let mut next_id = state.next_id.lock().unwrap();

    let todo = Todo {
        id:        *next_id,
        text:      body.text.clone(),
        completed: false,
    };
    todos.push(todo.clone());
    *next_id += 1;

    HttpResponse::Ok().json(todo)
}

#[delete("/api/todos/{id}")]
async fn delete_todo(
    state: Data<AppState>,
    id:    Path<u32>,
) -> impl Responder {
    let mut todos = state.todos.lock().unwrap();
    todos.retain(|t| t.id != *id);
    HttpResponse::Ok().json(serde_json::json!({"success": true}))
}

#[patch("/api/todos/{id}")]
async fn patch_todo(
    state: Data<AppState>,
    id:    Path<u32>,
    body:  Json<PatchTodo>,
) -> impl Responder {
    let mut todos = state.todos.lock().unwrap();
    if let Some(todo) = todos.iter_mut().find(|t| t.id == *id) {
        if let Some(completed) = body.completed {
            todo.completed = completed;
        }
        return HttpResponse::Ok().json(todo.clone());
    }
    HttpResponse::NotFound().json(serde_json::json!({"error": "not found"}))
}

// ─── Main ─────────────────────────────────────────────────────────────────────

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    env_logger::init_from_env(env_logger::Env::default().default_filter_or("info"));

    // ── Argos setup ──────────────────────────────────────────────────────────
    let api_key = std::env::var("ARGOS_API_KEY")
        .unwrap_or_else(|_| "argus_env_f52569707c0778c53a85203022e59a95".to_string());

    let argos_client = ArgosClient::new(
        ArgosConfig::new(api_key)
            .base_url("https://api.argossecops.com")
            .auto_block_on_block(true),
    )
    .await
    .expect("Failed to create Argos client");

    let mw_config = MiddlewareConfig::new()
        .mode(Mode::Sync)
        .include_body(true)
        .check_blocklist(true)
        .exclude_paths(vec!["/static".into(), "/health".into()]);

    // ── App state ─────────────────────────────────────────────────────────────
    let state = Data::new(AppState {
        todos: Mutex::new(vec![
            Todo { id: 1, text: "Learn Rust".to_string(),            completed: false },
            Todo { id: 2, text: "Integrate Argos Security".to_string(), completed: true },
        ]),
        next_id: Mutex::new(3),
    });

    let argos_client_clone = argos_client.clone();

    println!("🚀  Argos Rust Todo App running on http://localhost:3001");
    println!("🛡️   Argos Security middleware active (sync mode)");
    println!("📝  Try adding: <script>alert('xss')</script>");

    HttpServer::new(move || {
        App::new()
            // Argos middleware — must be registered before routes
            .wrap(ArgosMiddlewareFactory::new(
                argos_client_clone.clone(),
                mw_config.clone(),
            ))
            .app_data(state.clone())
            // API routes
            .service(get_todos)
            .service(create_todo)
            .service(delete_todo)
            .service(patch_todo)
            // Serve static frontend from ./static/
            .service(Files::new("/", "./static").index_file("index.html"))
    })
    .bind("0.0.0.0:3001")?
    .run()
    .await
}
