use argos_sdk::middleware::tide::{build_client, ArgosMiddleware};
use argos_sdk::middleware::{MiddlewareConfig, Mode};
use argos_sdk::ArgosConfig;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

#[derive(Clone, Serialize)]
struct Todo { id: u32, text: String, completed: bool }

#[derive(Deserialize)]
struct CreateTodo { text: Option<String> }

#[derive(Clone)]
struct State { todos: Arc<Mutex<Vec<Todo>>>, next: Arc<Mutex<u32>> }

#[async_std::main]
async fn main() -> tide::Result<()> {
    let api_key = std::env::var("ARGOS_API_KEY")
        .unwrap_or_else(|_| "argus_env_f52569707c0778c53a85203022e59a95".into());
    // Tide uses async-std; build the client on the SDK's dedicated Tokio
    // runtime via the bridge helper.
    let client = build_client(ArgosConfig::new(api_key)).await.unwrap();
    let port: u16 = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(18605);

    let state = State {
        todos: Arc::new(Mutex::new(vec![
            Todo { id: 1, text: "Learn Rust".into(), completed: false },
            Todo { id: 2, text: "Integrate Argos".into(), completed: true },
        ])),
        next: Arc::new(Mutex::new(3)),
    };

    let mut app = tide::with_state(state);
    app.with(ArgosMiddleware::new(client, MiddlewareConfig::new().mode(Mode::Sync).check_blocklist(false)));

    app.at("/").get(|_| async { Ok(tide::Body::from_json(&serde_json::json!({"ok": true, "framework": "tide"}))?) });
    app.at("/api/todos").get(|req: tide::Request<State>| async move {
        let s = req.state();
        Ok(tide::Body::from_json(&s.todos.lock().unwrap().clone())?)
    });
    app.at("/api/todos").post(|mut req: tide::Request<State>| async move {
        let body: CreateTodo = req.body_json().await.unwrap_or(CreateTodo { text: None });
        let s = req.state().clone();
        let mut n = s.next.lock().unwrap();
        let todo = Todo { id: *n, text: body.text.unwrap_or_default(), completed: false };
        *n += 1;
        s.todos.lock().unwrap().push(todo.clone());
        Ok(tide::Body::from_json(&todo)?)
    });

    println!("[tide] http://localhost:{port}");
    app.listen(format!("0.0.0.0:{port}")).await?;
    Ok(())
}
