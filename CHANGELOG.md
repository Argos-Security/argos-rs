# Changelog

All notable changes to `argossecops-sdk` are documented here. This project follows
[Semantic Versioning](https://semver.org/).

## [1.0.0] - 2026-12-03

### Published

- The crate is published as `argossecops-sdk`. The library target remains
  `argos_sdk`, so every import and framework integration is unchanged.

### Added
- Middleware for Actix-web, Axum, Rocket, Warp, Tide, Loco, Poem and Salvo,
  each behind a Cargo feature.
- `ArgosClient` facade: ingest, blocklist checks, block IP/user, list/unblock,
  decision lookup, health check and async event queue.
- TTL blocklist cache, circuit breaker and jittered exponential backoff.
- OpenAPI request validation attached to event metadata as `sdk_validation`.
- Flat-event normalisation to the strict v2 ingestion contract, with
  `ArgosError::Validation` naming any missing required field.
- `Event::get_reason` and `x-argos-reason` on Axum BLOCK responses.
- Axum and Actix-web middleware tests plus a strict ingest test server.
- Examples: `bench` and `demo`.

### Fixed
- BLOCK responses now carry the service's reason instead of a generic string.
- Removed unused imports and the unused `wiremock` dev-dependency.
- Clippy on the stable-channel toolchain: the leap-year arithmetic in the
  timestamp builder uses `u64::is_multiple_of` instead of `% n == 0`, clearing
  `clippy::manual_is_multiple_of` under `-D warnings`.

### Toolchain
- Declared `rust-version = "1.88"` (the highest MSRV among the resolved
  dependency graph; `u64::is_multiple_of` is stable since 1.87) and added an
  MSRV check job to CI.

[1.0.0]: https://github.com/Argos-Security/argos-rs/releases/tag/v1.0.0
