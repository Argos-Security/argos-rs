# Argos Security SDK for Rust

<p align="center">
  <a href="https://crates.io/crates/argos-sdk">
    <img src="https://img.shields.io/crates/v/argos-sdk.svg" alt="Crates.io Version">
  </a>
  <a href="https://docs.rs/argos-sdk">
    <img src="https://docs.rs/argos-sdk/badge.svg" alt="Docs.rs">
  </a>
  <a href="https://opensource.org/licenses/MIT">
    <img src="https://img.shields.io/crates/l/argos-sdk.svg" alt="License: MIT">
  </a>
</p>

A production-grade Rust SDK for real-time threat detection and fraud prevention. Argos monitors every HTTP request, scores risk using ML models, and lets you block threats instantly or asynchronously — across **8 Rust web frameworks**.

---

## 🚀 Features

- **AI-Powered Detection**: ML models analyse requests in real-time and return risk scores
- **8 Framework Middlewares**: Actix-web, Axum, Rocket, Warp, Tide, Loco, Poem, Salvo
- **Smart Caching**: Built-in TTL cache for blocklist checks — sub-millisecond for repeated IPs
- **Circuit Breaker + Retry**: Exponential backoff with jitter; fails open to protect your app
- **Auto IP Blocking**: Automatically blocks offending IPs on `BLOCK` verdict
- **Tokio Native**: Fully async, built on Tokio — zero blocking calls
- **Feature Flags**: Pay only for what you use — each framework is an optional Cargo feature

---

## 📦 Installation

```toml
# Cargo.toml

[dependencies]
# Core only
argos-sdk = "1.0"

# With Actix-web middleware
argos-sdk = { version = "1.0", features = ["actix-web"] }

# With Axum middleware
argos-sdk = { version = "1.0", features = ["axum"] }

# With Rocket middleware
argos-sdk = { version = "1.0", features = ["rocket"] }

# With Warp middleware
argos-sdk = { version = "1.0", features = ["warp"] }

# With Tide middleware
argos-sdk = { version = "1.0", features = ["tide"] }

# With Loco middleware (Axum-based)
argos-sdk = { version = "1.0", features = ["loco"] }

# With Poem middleware
argos-sdk = { version = "1.0", features = ["poem"] }

# With Salvo middleware
argos-sdk = { version = "1.0", features = ["salvo"] }
```

---

## ⚡ Quick Start

```rust
use argos_sdk::{ArgosClient, ArgosConfig};
use std::collections::HashMap;

#[tokio::main]
async fn main() {
    let client = ArgosClient::new(
        ArgosConfig::new("your-api-key")
    ).await.unwrap();

    // Ingest an event for analysis
    let event = client.ingest(
        HashMap::from([
            ("event_type".to_string(), serde_json::json!("login")),
            ("user_id".to_string(),    serde_json::json!("user123")),
        ]),
        None,
    ).await.unwrap();

    if event.is_blocked() {
        println!("🚫 Threat detected! Verdict: {}", event.get_verdict());
    }
}
```

---

## ⚙️ Configuration

```rust
use argos_sdk::ArgosConfig;
use std::time::Duration;

let config = ArgosConfig::new("your-api-key")
    .base_url("https://api.argossecops.com")   // default
    .timeout(Duration::from_secs(5))            // HTTP timeout
    .max_retries(3)                             // retry on transient failures
    .blocklist_cache_ttl(Duration::from_secs(60)) // cache TTL
    .auto_block_on_block(true);                 // auto-block IP on BLOCK verdict
```

### Configuration Options

| Option | Default | Description |
|--------|---------|-------------|
| `api_key` | **required** | Your Argos API key |
| `base_url` | `https://api.argossecops.com` | Argos API base URL |
| `timeout` | `5s` | HTTP request timeout |
| `max_retries` | `3` | Retries on transient failures |
| `circuit_breaker_threshold` | `5` | Failures before circuit opens |
| `circuit_breaker_timeout` | `60s` | How long circuit stays open |
| `blocklist_cache_ttl` | `60s` | Blocklist cache TTL |
| `auto_block_on_block` | `true` | Auto-block IP on BLOCK verdict |
| `queue_size` | `1000` | Max events in async queue |

---

## 🧩 Middleware Integration

### Actix-web 4

```rust
use actix_web::{App, HttpServer, web};
use argos_sdk::{ArgosClient, ArgosConfig};
use argos_sdk::middleware::actix::ArgosMiddlewareFactory;
use argos_sdk::middleware::{MiddlewareConfig, Mode};

#[actix_web::main]
async fn main() {
    let client = ArgosClient::new(ArgosConfig::new("YOUR_API_KEY")).await.unwrap();

    HttpServer::new(move || {
        App::new()
            .wrap(ArgosMiddlewareFactory::new(
                client.clone(),
                MiddlewareConfig::new().mode(Mode::Sync),
            ))
            .route("/", web::get().to(handler))
    })
    .bind("0.0.0.0:8080").unwrap()
    .run().await.unwrap();
}
```

### Axum 0.7

```rust
use axum::{Router, routing::get};
use argos_sdk::{ArgosClient, ArgosConfig};
use argos_sdk::middleware::axum::ArgosLayer;
use argos_sdk::middleware::{MiddlewareConfig, Mode};

#[tokio::main]
async fn main() {
    let client = ArgosClient::new(ArgosConfig::new("YOUR_API_KEY")).await.unwrap();

    let app = Router::new()
        .route("/", get(handler))
        .layer(ArgosLayer::new(client, MiddlewareConfig::new().mode(Mode::Sync)));

    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080").await.unwrap();
    axum::serve(listener, app).await.unwrap();
}
```

### Rocket 0.5

```rust
use rocket::{launch, get, routes};
use argos_sdk::{ArgosClient, ArgosConfig};
use argos_sdk::middleware::rocket::ArgosFairing;

#[launch]
async fn rocket() -> _ {
    let client = ArgosClient::new(ArgosConfig::new("YOUR_API_KEY")).await.unwrap();
    rocket::build()
        .attach(ArgosFairing::new(client))
        .mount("/", routes![index])
}
```

### Warp 0.3

```rust
use warp::Filter;
use argos_sdk::{ArgosClient, ArgosConfig};
use argos_sdk::middleware::warp::{argos_filter, handle_argos_rejection};
use argos_sdk::middleware::MiddlewareConfig;

#[tokio::main]
async fn main() {
    let client = ArgosClient::new(ArgosConfig::new("YOUR_API_KEY")).await.unwrap();

    let routes = argos_filter(client, MiddlewareConfig::default())
        .and(my_routes())
        .recover(handle_argos_rejection);

    warp::serve(routes).run(([0,0,0,0], 8080)).await;
}
```

### Tide 0.16

```rust
use argos_sdk::{ArgosClient, ArgosConfig};
use argos_sdk::middleware::tide::ArgosMiddleware;
use argos_sdk::middleware::MiddlewareConfig;

#[async_std::main]
async fn main() {
    let client = ArgosClient::new(ArgosConfig::new("YOUR_API_KEY")).await.unwrap();
    let mut app = tide::new();
    app.with(ArgosMiddleware::new(client, MiddlewareConfig::default()));
    app.at("/").get(|_| async { Ok("Hello") });
    app.listen("0.0.0.0:8080").await.unwrap();
}
```

### Loco

```rust
// Loco is built on Axum — use the same ArgosLayer:
use argos_sdk::middleware::loco::ArgosLayer;

router.layer(ArgosLayer::new(client, MiddlewareConfig::default()))
```

### Poem 3

```rust
use poem::{listen::TcpListener, Route, Server, EndpointExt};
use argos_sdk::{ArgosClient, ArgosConfig};
use argos_sdk::middleware::poem::ArgosMiddlewarePo;

#[tokio::main]
async fn main() {
    let client = ArgosClient::new(ArgosConfig::new("YOUR_API_KEY")).await.unwrap();
    let app = Route::new()
        .at("/", handler)
        .with(ArgosMiddlewarePo::new(client));
    Server::new(TcpListener::bind("0.0.0.0:8080")).run(app).await.unwrap();
}
```

### Salvo 0.72

```rust
use salvo::prelude::*;
use argos_sdk::{ArgosClient, ArgosConfig};
use argos_sdk::middleware::salvo::ArgosHandler;

#[tokio::main]
async fn main() {
    let client = ArgosClient::new(ArgosConfig::new("YOUR_API_KEY")).await.unwrap();
    let router = Router::with_hoop(ArgosHandler::new(client)).get(index_handler);
    let acceptor = TcpListener::new("0.0.0.0:8080").bind().await;
    Server::new(acceptor).serve(router).await;
}
```

---

## 🛡️ Blocklist Management

```rust
// Check if an IP is blocked (uses local TTL cache)
let (blocked, reason) = client.is_blocked("1.2.3.4").await.unwrap();

// Check both IP and user
let status = client.check_access(Some("1.2.3.4"), Some("user123")).await.unwrap();
if status.blocked {
    println!("Access denied: {:?}", status.block_reason);
}

// Manually block an IP
client.block_ip("1.2.3.4", "env_id", Some("Suspicious XSS")).await.unwrap();

// Block a user
client.block_user("user123", "env_id", Some("Fraud")).await.unwrap();

// Unblock
client.unblock("entry_id").await.unwrap();

// Get full blocklist
let list = client.get_blocklist().await.unwrap();
```

---

## 🧪 Running Tests

```bash
# All tests
cargo test

# Specific test
cargo test test_circuit_breaker
cargo test test_blocklist_cache
cargo test test_ingest_block_on_403
```

---

## 🎮 Demo: Todo app

A working Actix-web demo lives in [`todo/`](todo/) — protected by Argos middleware in **sync mode**.

### Run it

```bash
cd todo
ARGOS_API_KEY=your_key cargo run
```

Then open [http://localhost:3001](http://localhost:3001) and try:

| Input | Expected |
|---|---|
| `Buy milk` | ✅ Saved |
| `<script>alert('xss')</script>` | 🚫 Blocked with `403` and `X-Argos-Verdict: BLOCK` |
| `'; DROP TABLE users; --` | 🚫 Blocked |

### Argos admin endpoints (dev only)

```bash
# OpenAPI spec validator status
curl http://localhost:3001/api/argos/spec-status

# Manually run a spec validation
curl -X POST http://localhost:3001/api/argos/validate \
  -H "content-type: application/json" \
  -d '{"method":"POST","path":"/api/todos","body":"{\"text\":\"hi\"}"}'
```

### 🧠 OpenAPI Spec Validation

The SDK fetches your OpenAPI document from `/api/v1/spec` on startup and
caches it for 1 hour. Every outbound `ingest()` call is validated locally
against the spec; the result is attached to the event's metadata under
`sdk_validation`.

Violation taxonomy (matches all other Argos SDKs):

| `type` | Severity | When |
|---|---|---|
| `UNKNOWN_ROUTE` | 80 | No path in the spec matches `method + path` |
| `MISSING_PARAM` | 60 | Required parameter missing |
| `INVALID_BODY` | 50 | Body is not valid JSON |
| `TYPE_MISMATCH` | 30 | Path/query param type check fails |

Validation **never blocks** ingestion — any error during fetch/parse/validate
is logged and the event is sent unmodified.

---

## 📄 License

MIT License — see [LICENSE](LICENSE) for details.

## 🤝 Contributing

- **Support**: team@tachyonix.net
- **Documentation**: [docs.argos.dev](https://docs.argos.dev)
