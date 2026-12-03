# Verification

```bash
cargo test                                   # default features
cargo test --features axum,actix-web         # + middleware tests
cargo clippy --all-targets -- -D warnings
cargo check --no-default-features --features <framework>   # per feature
```

CI runs tests on stable and beta, Clippy on default and on axum+actix-web,
a per-feature `cargo check` matrix for all eight frameworks, and rustdoc with
warnings denied.

## Test inventory

| File | Proves |
|---|---|
| `tests/test_client.rs` | ingest allow/block, synthetic 403, auth error, cache hit, auto-block |
| `tests/test_contract.rs` | headers, flat→v2 normalisation, structured pass-through, BLOCK surfacing, client-side rejection |
| `tests/test_middleware_axum.rs` | Axum allow, 403 + reason, excluded path, body forwarding |
| `tests/test_middleware_actix.rs` | Actix allow, 403 + reason, excluded path |
| `tests/test_blocklist_admin.rs` | block IP/user, list, unblock |
| `tests/test_blocklist_cache.rs` | TTL hit/miss/expiry/overwrite |
| `tests/test_circuit_breaker.rs` | open, reset, half-open |
| `tests/test_retry.rs` | delay growth and cap |
| `tests/test_validation.rs` | metadata key/value/total size rules |
| `tests/test_spec_validator.rs` | OpenAPI cache and violation taxonomy |

Total: 49 tests with `--features axum,actix-web`.

## Strict ingest server

`tests/support/mod.rs` is an in-process Axum server that behaves like the
service: it requires `X-API-Key` and `X-Environment-ID`, rejects
`Authorization`, returns `400` naming the first missing v2 field, and returns
`403 {"verdict":"BLOCK","reason":"xss detected"}` for a malicious body. It
records every request so the header contract can be asserted.

## Not verified

- The live Argos service. The strict server models `CONTRACT.md`.
- Rocket, Warp, Tide, Loco, Poem and Salvo middleware behaviour. They are
  compile-tested by `cargo check --features <name>` only; only Axum and
  Actix-web have executable middleware tests.
- The `test-apps/` workspace and the `todo/` demo end-to-end against the live
  API (they need `ARGOS_API_KEY`).
