use argos_sdk::middleware::salvo::ArgosHandler;
use argos_sdk::{ArgosClient, ArgosConfig};
use salvo::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Serialize)]
struct Todo { id: u32, text: String, completed: bool }

#[derive(Deserialize)]
struct CreateTodo { text: Option<String> }

// Global state — salvo's affix_state crate isn't in the default feature set
// across all versions, so we use a OnceLock for the test app.
static TODOS: OnceLock<Mutex<Vec<Todo>>> = OnceLock::new();
static NEXT: OnceLock<Mutex<u32>> = OnceLock::new();

fn todos() -> &'static Mutex<Vec<Todo>> {
    TODOS.get_or_init(|| Mutex::new(vec![
        Todo { id: 1, text: "Learn Rust".into(), completed: false },
        Todo { id: 2, text: "Integrate Argos".into(), completed: true },
    ]))
}

fn next() -> &'static Mutex<u32> {
    NEXT.get_or_init(|| Mutex::new(3))
}

#[handler]
async fn index(res: &mut Response) {
    res.render(Json(serde_json::json!({"ok": true, "framework": "salvo"})));
}

#[handler]
async fn list(res: &mut Response) {
    res.render(Json(todos().lock().unwrap().clone()));
}

#[handler]
async fn create(req: &mut Request, res: &mut Response) {
    let body: CreateTodo = req.parse_json().await.unwrap_or(CreateTodo { text: None });
    let mut n = next().lock().unwrap();
    let todo = Todo { id: *n, text: body.text.unwrap_or_default(), completed: false };
    *n += 1;
    todos().lock().unwrap().push(todo.clone());
    res.render(Json(todo));
}

#[tokio::main]
async fn main() {
    let api_key = std::env::var("ARGOS_API_KEY")
        .unwrap_or_else(|_| "argus_env_f52569707c0778c53a85203022e59a95".into());
    let client = ArgosClient::new(ArgosConfig::new(api_key)).await.unwrap();
    let port: u16 = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(18608);

    let router = Router::with_hoop(ArgosHandler::new(client))
        .get(index)
        .push(Router::with_path("api/todos").get(list).post(create));

    println!("[salvo] http://localhost:{port}");
    let acceptor = TcpListener::new(format!("0.0.0.0:{port}")).bind().await;
    Server::new(acceptor).serve(router).await;
}
