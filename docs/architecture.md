# Architecture

Hexagonal layout; the domain does no I/O.

```
src/
  domain/        config, event/decision/verdict/blocklist models, cache,
                 circuit breaker, retry, metadata + OpenAPI validation,
                 event normalisation and payload building
  ports/         outbound traits - ArgosTransport, SpecSource, Clock,
                 Diagnostics
  application/   use cases - ingest, block, check access, decision, health,
                 environment detection, event queue; services - response
                 interpreter, spec validation
  adapters/      reqwest transport and HTTP spec source
  composition/   ArgosClient facade wiring the graph
  middleware/    framework adapters behind Cargo features
  utils/         client IP extraction
```

## Ingest flow

1. `ArgosClient::ingest` calls `IngestEventUseCase::execute`.
2. `normalize_metadata` fills `env_id`, `client_ip` and `externalID`; the
   metadata validator checks key/value sizes.
3. `normalize_payload` produces the strict v2 payload (`schema_version`,
   `event`, `actor`, `data`, `performance`) or returns
   `ArgosError::Validation`.
4. `SpecValidationService` attaches `sdk_validation` when a spec is loaded.
5. `HttpArgosTransport` sends `{payload, metadata}` with `X-API-Key` and
   `X-Environment-ID`, retrying 5xx with backoff and feeding the breaker.
6. A 403 body is parsed as the `BLOCK` event; `auto_block_on_block` caches the
   IP and posts it to the dashboard blocklist.

## The contract

The ingestion service requires `X-API-Key` and `X-Environment-ID` and parses
`payload.event.{type,method,path}` plus `payload.actor.ip`. Responses are
`{verdict, anomaly_score, event_id, reason}` with HTTP 403 for `BLOCK`. This behaviour is
exercised by the test apps under `test-apps/`.

## Middleware

Each adapter follows the same shape: skip excluded paths, extract the client
IP/user id, check the cache, build a v2 payload, then ingest (sync) or spawn
the ingest (async). On `BLOCK` it returns 403 with `x-argos-verdict` and
`x-argos-reason`; other errors fail open.

## Feature design

Framework dependencies are optional Cargo features. The core client and
domain compile with no framework feature. `loco` re-uses the Axum layer.
