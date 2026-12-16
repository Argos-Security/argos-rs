// Micro-benchmarks behind the performance claims in the README.
//
//   cargo run --release --example bench
//
// In-process only: no network, no sleeping. See docs/benchmarks.md for the
// recorded run and methodology.

use std::collections::HashMap;
use std::hint::black_box;
use std::time::{Duration, Instant};

use argos_sdk::build_payload;
use argos_sdk::domain::caching::BlocklistCache;
use argos_sdk::domain::configuration::ArgosConfig;
use argos_sdk::domain::events::normalize_payload;
use argos_sdk::domain::resilience::RetryCalculator;
use serde_json::json;

fn bench(mut f: impl FnMut()) -> f64 {
    for _ in 0..2_000 {
        f();
    }
    let iterations = 100_000;
    let start = Instant::now();
    for _ in 0..iterations {
        f();
    }
    let elapsed = start.elapsed();
    elapsed.as_nanos() as f64 / iterations as f64
}

fn main() {
    println!("Argos Rust SDK — in-process micro-benchmarks");
    println!("build: release\n");

    // 1. The cache hit path: claim is "sub-millisecond for repeated IPs".
    let mut cache = BlocklistCache::new(Duration::from_secs(60));
    cache.set("ip:203.0.113.7", true, Some("bench".into()));
    let ns = bench(|| {
        black_box(cache.get(black_box("ip:203.0.113.7")));
    });
    println!(
        "blocklist cache hit          {:>10.1} ns/op  ({:.1} M ops/s)",
        ns,
        1e3 / ns
    );

    // 2. Middleware payload construction.
    let headers = HashMap::from([
        ("content-type".to_string(), "application/json".to_string()),
        ("user-agent".to_string(), "bench/1.0".to_string()),
    ]);
    let ns = bench(|| {
        black_box(build_payload(
            black_box("POST"),
            black_box("/api/todos"),
            black_box("203.0.113.7"),
            black_box("user-1"),
            headers.clone(),
            black_box(r#"{"text":"buy milk"}"#),
            black_box("application/json"),
        ));
    });
    println!(
        "build_payload (middleware)   {:>10.1} ns/op  ({:.1} M ops/s)",
        ns,
        1e3 / ns
    );

    // 3. Client-side normalisation of a flat convenience event.
    let flat: HashMap<String, serde_json::Value> = HashMap::from([
        ("event_type".into(), json!("login")),
        ("user_id".into(), json!("user-1")),
        ("ip".into(), json!("203.0.113.7")),
    ]);
    let metadata = HashMap::new();
    let ns = bench(|| {
        black_box(normalize_payload(black_box(&flat), black_box(&metadata)).unwrap());
    });
    println!(
        "normalize_payload (flat→v2)  {:>10.1} ns/op  ({:.1} M ops/s)",
        ns,
        1e3 / ns
    );

    // 4. Retry delay calculation (jittered, no sleeping).
    let retry = RetryCalculator::new(&ArgosConfig::new("bench"));
    let ns = bench(|| {
        black_box(retry.calculate_delay(black_box(3)));
    });
    println!(
        "retry delay calculation      {:>10.1} ns/op  ({:.1} M ops/s)",
        ns,
        1e3 / ns
    );
}
