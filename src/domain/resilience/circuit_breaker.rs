use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
enum State {
    Closed,
    Open { opened_at: Instant },
    HalfOpen,
}

/// Pure state machine: counts consecutive failures, opens after `threshold`
/// hits, auto-closes (transitions through HalfOpen) after `timeout`.
#[derive(Debug, Clone)]
pub struct CircuitBreaker {
    state: State,
    failure_count: u32,
    threshold: u32,
    timeout: Duration,
}

impl CircuitBreaker {
    pub fn new(threshold: u32, timeout: Duration) -> Self {
        Self {
            state: State::Closed,
            failure_count: 0,
            threshold,
            timeout,
        }
    }

    pub fn is_open(&mut self) -> bool {
        match &self.state {
            State::Closed | State::HalfOpen => false,
            State::Open { opened_at } => {
                if opened_at.elapsed() >= self.timeout {
                    self.state = State::HalfOpen;
                    false
                } else {
                    true
                }
            }
        }
    }

    pub fn record_success(&mut self) {
        self.failure_count = 0;
        self.state = State::Closed;
    }

    pub fn record_failure(&mut self) {
        self.failure_count += 1;
        if self.failure_count >= self.threshold {
            self.state = State::Open {
                opened_at: Instant::now(),
            };
        }
    }
}
