use std::time::Duration;
use argos_sdk::domain::resilience::CircuitBreaker;

#[test]
fn test_starts_closed() {
    let mut cb = CircuitBreaker::new(3, Duration::from_secs(60));
    assert!(!cb.is_open());
}

#[test]
fn test_opens_after_threshold() {
    let mut cb = CircuitBreaker::new(3, Duration::from_secs(60));
    cb.record_failure();
    cb.record_failure();
    assert!(!cb.is_open()); // 2 < threshold
    cb.record_failure();
    assert!(cb.is_open()); // 3 == threshold → open
}

#[test]
fn test_closes_after_timeout() {
    let mut cb = CircuitBreaker::new(1, Duration::from_millis(1));
    cb.record_failure();
    assert!(cb.is_open());
    std::thread::sleep(Duration::from_millis(5));
    assert!(!cb.is_open()); // half-open after timeout
}

#[test]
fn test_success_resets_failures() {
    let mut cb = CircuitBreaker::new(3, Duration::from_secs(60));
    cb.record_failure();
    cb.record_failure();
    cb.record_success();
    cb.record_failure();
    assert!(!cb.is_open()); // failure_count reset to 1
}
