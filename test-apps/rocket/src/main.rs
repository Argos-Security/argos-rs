#[macro_use] extern crate rocket;

use argos_sdk::middleware::rocket::ArgosFairing;
use argos_sdk::{ArgosClient, ArgosConfig};
use rocket::{State, serde::json::Json};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

#[derive(Clone, Serialize)]
struct Todo { id: u32, text: String, completed: bool }

#[derive(Deserialize)]
struct CreateTodo { text: Option<String> }

struct AppState { todos: Mutex<Vec<Todo>>, next: Mutex<u32> }

#[get("/")]
fn index() -> Json<serde_json::Value> {
    Json(serde_json::json!({"ok": true, "framework": "rocket"}))
}

#[get("/api/todos")]
fn list(s: &State<AppState>) -> Json<Vec<Todo>> {
    Json(s.todos.lock().unwrap().clone())
}

#[post("/api/todos", data = "<body>")]
fn create(s: &State<AppState>, body: Json<CreateTodo>) -> Json<Todo> {
    let mut next = s.next.lock().unwrap();
    let todo = Todo { id: *next, text: body.text.clone().unwrap_or_default(), completed: false };
    *next += 1;
    s.todos.lock().unwrap().push(todo.clone());
    Json(todo)
}

#[launch]
async fn rocket() -> _ {
    let api_key = std::env::var("ARGOS_API_KEY")
        .unwrap_or_else(|_| "argus_env_f52569707c0778c53a85203022e59a95".into());
    let client = ArgosClient::new(ArgosConfig::new(api_key)).await
        .expect("argos client");
    let port: u16 = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(18603);

    let figment = rocket::Config::figment()
        .merge(("port", port))
        .merge(("address", "0.0.0.0"));

    rocket::custom(figment)
        .attach(ArgosFairing::new(client))
        .manage(AppState {
            todos: Mutex::new(vec![
                Todo { id: 1, text: "Learn Rust".into(), completed: false },
                Todo { id: 2, text: "Integrate Argos".into(), completed: true },
            ]),
            next: Mutex::new(3),
        })
        .mount("/", routes![index, list, create])
}
