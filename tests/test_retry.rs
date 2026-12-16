use argos_sdk::domain::resilience::RetryCalculator;
use argos_sdk::ArgosConfig;
use std::time::Duration;

fn calculator() -> RetryCalculator {
    RetryCalculator::new(&ArgosConfig::new("k"))
}

#[test]
fn test_delay_increases_with_attempt() {
    let rc = calculator();
    let d1 = rc.calculate_delay(1);
    let d2 = rc.calculate_delay(2);
    let d3 = rc.calculate_delay(3);
    assert!(d2 > d1, "delay should increase: {:?} > {:?}", d2, d1);
    assert!(d3 > d2);
}

#[test]
fn test_delay_does_not_exceed_max() {
    let rc = calculator();
    for attempt in 1..=20 {
        let delay = rc.calculate_delay(attempt);
        assert!(
            delay <= Duration::from_secs(33),
            "delay exceeded max at attempt {}",
            attempt
        );
    }
}

#[test]
fn test_first_attempt_is_reasonable() {
    let rc = calculator();
    let d = rc.calculate_delay(1);
    assert!(d >= Duration::from_millis(400)); // at least 400 ms
    assert!(d <= Duration::from_millis(700)); // at most 700 ms with jitter
}
