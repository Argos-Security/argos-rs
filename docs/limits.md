# Limits

## Detection

- The ML scoring and verdict live in the Argos service. The SDK does not
  classify traffic locally.
- Middleware fails open on transport/API errors; an outage means requests are
  not inspected.
- `auto_block_on_block` trusts the verdict; a false positive can block a
  legitimate IP until the blocklist entry or cache TTL expires.

## Contract

- `X-Environment-ID` is required. The client auto-detects it via
  `GET /api/v1/me`, but that is fire-and-forget; a request issued before it
  completes omits the header and the real service rejects it. Set
  `.environment_id(...)` explicitly for guaranteed compliance.
- Payloads must be v2. Flat events are normalised; a flat event with no
  `event_type`/`type` or a structured event missing a required field returns
  `ArgosError::Validation` naming the field.
- `verdict` is the authoritative response field; legacy `signal` is accepted.

## Middleware

- Only Axum and Actix-web have executable tests. Rocket, Warp, Tide, Loco,
  Poem and Salvo are compile-checked; their runtime behaviour is not proven by
  this repo's tests.
- `tide 0.16` pulls `async-h1`/`async-io 1.13`/`rustix 0.37`. `cargo check
  --features tide` succeeds, but Clippy recompiles `rustix 0.37`, which fails
  on current toolchains. CI therefore runs Clippy without `tide`. This is an
  upstream dependency issue, tracked in `docs/verification.md`.
- Async middleware spawns a task per request; memory is bounded by Tokio, not
  by the SDK.

## Client

- The async event queue is in-process and bounded (`queue_size`); a crash
  loses queued events.
- Retries apply to 5xx and transport failures, not 4xx.
- The circuit breaker fails open. While open, `ingest` returns
  `ArgosError::CircuitOpen`.
- Request bodies are buffered for inspection; there is no streaming mode.

## Packaging

- The crate is private. Release is a deliberate tag-only action.
- `test-apps/` and `todo/` are excluded from the published package.
