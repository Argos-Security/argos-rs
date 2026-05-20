use argos_sdk::middleware::poem::ArgosMiddlewarePo;
use argos_sdk::middleware::{MiddlewareConfig, Mode};
use argos_sdk::{ArgosClient, ArgosConfig};
use poem::{get, post, handler, listener::TcpListener, web::Json, EndpointExt, Route, Server};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

#[derive(Clone, Serialize)]
struct Todo { id: u32, text: String, completed: bool }

#[derive(Deserialize)]
struct CreateTodo { text: Option<String> }

type SharedTodos = Arc<Mutex<Vec<Todo>>>;
type SharedNext = Arc<Mutex<u32>>;

#[handler]
fn index() -> Json<serde_json::Value> {
    Json(serde_json::json!({"ok": true, "framework": "poem"}))
}

#[handler]
fn list(todos: poem::web::Data<&SharedTodos>) -> Json<Vec<Todo>> {
    Json(todos.lock().unwrap().clone())
}

#[handler]
fn create(
    todos: poem::web::Data<&SharedTodos>,
    next: poem::web::Data<&SharedNext>,
    Json(body): Json<CreateTodo>,
) -> Json<Todo> {
    let mut n = next.lock().unwrap();
    let todo = Todo { id: *n, text: body.text.unwrap_or_default(), completed: false };
    *n += 1;
    todos.lock().unwrap().push(todo.clone());
    Json(todo)
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let api_key = std::env::var("ARGOS_API_KEY")
        .unwrap_or_else(|_| "argus_env_f52569707c0778c53a85203022e59a95".into());
    let client = ArgosClient::new(ArgosConfig::new(api_key)).await.unwrap();
    let port: u16 = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(18607);

    let todos: SharedTodos = Arc::new(Mutex::new(vec![
        Todo { id: 1, text: "Learn Rust".into(), completed: false },
        Todo { id: 2, text: "Integrate Argos".into(), completed: true },
    ]));
    let next: SharedNext = Arc::new(Mutex::new(3));

    let app = Route::new()
        .at("/", get(index))
        .at("/api/todos", get(list).post(create))
        .data(todos)
        .data(next)
        .with(ArgosMiddlewarePo::new(client));

    println!("[poem] http://localhost:{port}");
    Server::new(TcpListener::bind(format!("0.0.0.0:{port}"))).run(app).await
}
