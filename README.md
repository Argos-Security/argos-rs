# Argos Security SDK for Rust

[![CI](https://github.com/Argos-Security/argos-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Argos-Security/argos-rs/actions/workflows/ci.yml)

Real-time threat detection and blocklist enforcement for Rust HTTP services.
The SDK sends every monitored request to the Argos ingestion API, turns a
`BLOCK` verdict into `403`, and can cache/auto-block offending IPs.

Ships middleware for **Actix-web, Axum, Rocket, Warp, Tide, Loco, Poem and
Salvo**, each behind an optional Cargo feature.

---

## Install

The crate is published on crates.io as `argossecops-sdk`; the library target
is still `argos_sdk`, so imports do not change.

```bash
cargo add argossecops-sdk
cargo add argossecops-sdk --features axum   # with framework middleware
```

Or add it to `Cargo.toml` directly:

```toml
[dependencies]
# Core client only
argossecops-sdk = "1.0"

# With a framework middleware
argossecops-sdk = { version = "1.0", features = ["axum"] }
```

Features: `actix-web`, `axum`, `rocket`, `warp`, `tide`, `loco`, `poem`,
`salvo`.

---

## Quick start

```rust
use std::collections::HashMap;
use argos_sdk::{ArgosClient, ArgosConfig};
use serde_json::json;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = ArgosClient::new(
        ArgosConfig::new("your-api-key")
            // Required by the ingestion service (X-Environment-ID).
            // Auto-detection is best-effort, so set it explicitly.
            .environment_id("00000000-0000-0000-0000-000000000000"),
    )
    .await?;

    // The ergonomic flat event is normalised to the strict v2 shape.
    let event = client
        .ingest(
            HashMap::from([
                ("event_type".to_string(), json!("login")),
                ("user_id".to_string(), json!("user123")),
                ("ip".to_string(), json!("203.0.113.7")),
            ]),
            None,
        )
        .await?;

    if event.is_blocked() {
        println!("blocked: {}", event.get_reason().unwrap_or_default());
    } else {
        println!("verdict: {}", event.get_verdict());
    }
    Ok(())
}
```

Axum:

```rust
use axum::{routing::get, Router};
use argos_sdk::middleware::axum::ArgosLayer;
use argos_sdk::middleware::{MiddlewareConfig, Mode};

let app = Router::new()
    .route("/", get(handler))
    .layer(ArgosLayer::new(client, MiddlewareConfig::new().mode(Mode::Sync)));
```

A flat event without any event type, or a structured event missing
`event.type`/`method`/`path`/`actor.ip`, returns
`ArgosError::Validation` naming the field **before** any HTTP call.

### Verified local run

`examples/demo.rs` starts an in-process strict mock of the ingestion service
and runs the SDK against it:

```bash
cargo run --example demo --features axum
```

Actual output:

```text
benign  -> verdict=ALLOW blocked=false
xss     -> verdict=BLOCK blocked=true reason=xss detected (mock)
sent    -> event={"method":"POST","path":"/","timestamp":"2026-12-03T04:15:49Z","type":"login"} actor={"ip":"198.51.100.7","ua":"","user_id":"attacker"}
```

The last line is the payload the mock received: a v2 `event`/`actor` shape,
not the flat input.

---

## Capabilities and proof

`cargo test --features axum,actix-web` runs 49 tests.

| Capability | Implementation | Proving test |
|---|---|---|
| Ingest returns `ALLOW`/`BLOCK` | `application/use_cases/ingest_event.rs`, `models/event.rs` | `tests/test_client.rs` |
| Contract headers (`X-API-Key`, `X-Environment-ID`, no `Authorization`) | `adapters/http/transport.rs` | `tests/test_contract.rs` → "test_outgoing_headers_match_contract" |
| Flat event normalised to v2 | `domain/events/event_normalizer.rs` | `tests/test_contract.rs` → "test_flat_event_is_normalised_to_v2" |
| Invalid event rejected with field name | `event_normalizer.rs` | `tests/test_contract.rs` → three rejection tests |
| 403 `verdict:BLOCK` surfaced as a block + reason | `ingest_event.rs`, `models/event.rs` | `tests/test_contract.rs` → "test_block_response_is_surfaced" |
| Axum middleware blocks inline | `middleware/axum.rs` | `tests/test_middleware_axum.rs` |
| Actix-web middleware blocks inline | `middleware/actix.rs` | `tests/test_middleware_actix.rs` |
| Auto-block on BLOCK caches the IP | `ingest_event.rs` | `tests/test_client.rs` → "test_auto_block_caches_offending_ip" |
| Blocklist admin (block IP/user, list, unblock) | `use_cases/block_entity.rs` | `tests/test_blocklist_admin.rs` |
| TTL blocklist cache | `domain/caching/blocklist_cache.rs` | `tests/test_blocklist_cache.rs` |
| Circuit breaker | `domain/resilience/circuit_breaker.rs` | `tests/test_circuit_breaker.rs` |
| Retry/backoff calculation | `domain/resilience/retry.rs` | `tests/test_retry.rs` |
| Metadata validation | `domain/validation/metadata_validator.rs` | `tests/test_validation.rs` |
| OpenAPI request validation | `domain/validation/openapi_validator.rs` | `tests/test_spec_validator.rs` |
| Eight framework features compile | `middleware/*` | CI `feature-build` matrix |

---

## Middleware notes

| Feature | Entry point |
|---|---|
| `actix-web` | `middleware::actix::ArgosMiddlewareFactory` |
| `axum` | `middleware::axum::ArgosLayer` |
| `rocket` | `middleware::rocket::ArgosFairing` |
| `warp` | `middleware::warp::{argos_filter, handle_argos_rejection}` |
| `tide` | `middleware::tide::ArgosMiddleware` |
| `loco` | `middleware::loco::ArgosLayer` (re-uses Axum) |
| `poem` | `middleware::poem::ArgosMiddlewarePo` |
| `salvo` | `middleware::salvo::ArgosHandler` |

---

## Limits

See [docs/limits.md](docs/limits.md). Key ones:

- Detection runs in the Argos service; there is no local ML.
- Set `environment_id` explicitly; auto-detection is asynchronous and a
  request before it completes omits `X-Environment-ID` and is rejected.
- Only Axum and Actix-web have executable middleware tests. Rocket, Warp,
  Tide, Loco, Poem and Salvo are compile-tested, not behaviour-tested.
- The `tide` feature pulls `async-h1` → `async-io 1.13` → `rustix 0.37`,
  which does not build under recent Clippy runs; `cargo check --features tide`
  succeeds, but Clippy is run without the tide feature.

---

## Development

```bash
cargo test
cargo test --features axum,actix-web
cargo clippy --all-targets -- -D warnings
cargo run --release --example bench
cargo run --example demo --features axum
```

See [docs/architecture.md](docs/architecture.md),
[docs/verification.md](docs/verification.md),
[docs/benchmarks.md](docs/benchmarks.md).

## License

MIT. See [LICENSE](LICENSE). Copyright (C) 2026 Argos-Security <contact@argossecops.com>.
