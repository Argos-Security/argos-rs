use argos_sdk::middleware::warp::{argos_filter, argos_filter_with_body, handle_argos_rejection};
use argos_sdk::middleware::{MiddlewareConfig, Mode};
use argos_sdk::{ArgosClient, ArgosConfig};
use bytes::Bytes;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use warp::Filter;

#[derive(Clone, Serialize)]
struct Todo { id: u32, text: String, completed: bool }

#[derive(Deserialize)]
struct CreateTodo { text: Option<String> }

#[tokio::main]
async fn main() {
    let api_key = std::env::var("ARGOS_API_KEY")
        .unwrap_or_else(|_| "argus_env_f52569707c0778c53a85203022e59a95".into());
    let client = ArgosClient::new(ArgosConfig::new(api_key)).await.unwrap();
    let port: u16 = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(18604);

    let todos: Arc<Mutex<Vec<Todo>>> = Arc::new(Mutex::new(vec![
        Todo { id: 1, text: "Learn Rust".into(), completed: false },
        Todo { id: 2, text: "Integrate Argos".into(), completed: true },
    ]));
    let next = Arc::new(Mutex::new(3u32));

    let mw = MiddlewareConfig::new().mode(Mode::Sync).check_blocklist(false);

    // GET routes: header-only Argos check
    let argos_get = argos_filter(client.clone(), mw.clone());
    let todos_get = todos.clone();
    let list = argos_get.clone().and(warp::path!("api" / "todos")).and(warp::get()).map(move || {
        warp::reply::json(&todos_get.lock().unwrap().clone())
    });
    let root = argos_get.and(warp::path::end()).and(warp::get()).map(|| {
        warp::reply::json(&serde_json::json!({"ok": true, "framework": "warp"}))
    });

    // POST route: full Argos check (body inspection)
    let todos_post = todos.clone();
    let next_post = next.clone();
    let create = warp::path!("api" / "todos")
        .and(warp::post())
        .and(argos_filter_with_body(client, mw))
        .map(move |body: Bytes| {
            let create_req: CreateTodo = serde_json::from_slice(&body).unwrap_or(CreateTodo { text: None });
            let mut n = next_post.lock().unwrap();
            let todo = Todo { id: *n, text: create_req.text.unwrap_or_default(), completed: false };
            *n += 1;
            todos_post.lock().unwrap().push(todo.clone());
            warp::reply::json(&todo)
        });

    let routes = root.or(list).or(create).recover(handle_argos_rejection);

    println!("[warp] http://localhost:{port}");
    warp::serve(routes).run(([0, 0, 0, 0], port)).await;
}
