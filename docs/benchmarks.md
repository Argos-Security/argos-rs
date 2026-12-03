# Benchmarks

```bash
cargo run --release --example bench
```

In-process only (no network, no sleeping). 2,000 warm-up iterations, then
100,000 measured iterations.

## Recorded run

Environment: rustc 1.100.0, release profile, Linux x86_64.

| Case | ns/op | M ops/s |
|---|---:|---:|
| Blocklist cache hit | 53.7 | 18.6 |
| `build_payload` (middleware) | 2 222 | 0.4 |
| `normalize_payload` (flat→v2) | 1 509 | 0.7 |
| Retry delay calculation | 21.0 | 47.6 |

## Interpretation

- The README's "sub-millisecond for repeated IPs" is supported: a cache hit is
  ~54 ns, six orders of magnitude below a millisecond, and it avoids the
  blocklist HTTP round-trip entirely.
- `build_payload` clones headers and serialises JSON; ~2.2 µs is the main
  per-request SDK cost in a middleware. Network latency is not included.
- `normalize_payload` is ~1.5 µs; a request that already sends the structured
  v2 shape skips most of the allocation work.
- Retry delay calculation is ~21 ns; the backoff sleeps, not the calculator.

Micro-benchmarks measure SDK overhead, not gateway throughput. A real capacity
plan must account for network RTT, payload size and service limits.
