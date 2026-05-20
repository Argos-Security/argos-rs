use std::time::Duration;

use rand::Rng;

use crate::domain::configuration::ArgosConfig;

/// Computes exponential-backoff delays with ±10% jitter for retries.
/// Pure — no I/O, no sleeping.
#[derive(Debug, Clone)]
pub struct RetryCalculator {
    base_delay: Duration,
    max_delay: Duration,
    multiplier: f64,
}

impl RetryCalculator {
    pub fn new(config: &ArgosConfig) -> Self {
        let _ = config; // reserved for future per-config tuning
        Self {
            base_delay: Duration::from_millis(500),
            max_delay: Duration::from_secs(30),
            multiplier: 2.0,
        }
    }

    /// Returns the delay for `attempt` (1-indexed).
    pub fn calculate_delay(&self, attempt: u32) -> Duration {
        let base_ms = self.base_delay.as_millis() as f64;
        let raw = base_ms * self.multiplier.powi((attempt as i32) - 1);
        let capped = raw.min(self.max_delay.as_millis() as f64);
        let jitter = rand::thread_rng().gen_range(0.0..capped * 0.1);
        Duration::from_millis((capped + jitter) as u64)
    }
}
