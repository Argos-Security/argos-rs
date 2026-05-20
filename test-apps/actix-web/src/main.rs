use actix_web::{web, App, HttpResponse, HttpServer, Responder};
use argos_sdk::middleware::actix::ArgosMiddlewareFactory;
use argos_sdk::middleware::{MiddlewareConfig, Mode};
use argos_sdk::{ArgosClient, ArgosConfig};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

#[derive(Clone, Serialize)]
struct Todo { id: u32, text: String, completed: bool }

#[derive(Deserialize)]
struct CreateTodo { text: Option<String> }

struct State { todos: Mutex<Vec<Todo>>, next: Mutex<u32> }

async fn index() -> impl Responder {
    HttpResponse::Ok().json(serde_json::json!({"ok": true, "framework": "actix-web"}))
}

async fn list(s: web::Data<State>) -> impl Responder {
    HttpResponse::Ok().json(s.todos.lock().unwrap().clone())
}

async fn create(s: web::Data<State>, body: web::Json<CreateTodo>) -> impl Responder {
    let mut next = s.next.lock().unwrap();
    let todo = Todo { id: *next, text: body.text.clone().unwrap_or_default(), completed: false };
    *next += 1;
    s.todos.lock().unwrap().push(todo.clone());
    HttpResponse::Ok().json(todo)
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    let api_key = std::env::var("ARGOS_API_KEY")
        .unwrap_or_else(|_| "argus_env_f52569707c0778c53a85203022e59a95".into());
    let client = ArgosClient::new(ArgosConfig::new(api_key)).await
        .expect("argos client");
    let mw = MiddlewareConfig::new().mode(Mode::Sync).check_blocklist(false);
    let port: u16 = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(18601);
    let state = web::Data::new(State {
        todos: Mutex::new(vec![
            Todo { id: 1, text: "Learn Rust".into(), completed: false },
            Todo { id: 2, text: "Integrate Argos".into(), completed: true },
        ]),
        next: Mutex::new(3),
    });
    println!("[actix-web] http://localhost:{port}");
    HttpServer::new(move || {
        App::new()
            .wrap(ArgosMiddlewareFactory::new(client.clone(), mw.clone()))
            .app_data(state.clone())
            .route("/", web::get().to(index))
            .route("/api/todos", web::get().to(list))
            .route("/api/todos", web::post().to(create))
    })
    .bind(("0.0.0.0", port))?
    .run()
    .await
}
