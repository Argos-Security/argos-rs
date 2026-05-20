use std::time::Instant;

/// Outbound port for time. Lets tests advance "now" without sleeping.
pub trait Clock: Send + Sync {
    fn now(&self) -> Instant;
}

/// Default [Clock] — wraps `Instant::now()`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}
