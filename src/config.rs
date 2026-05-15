use std::time::Duration;

/// Configuration for the Argos SDK client.
#[derive(Debug, Clone)]
pub struct ArgosConfig {
    /// Your Argos API key (required)
    pub api_key: String,

    /// Base URL for the Argos API (default: https://api.argossecops.com)
    pub base_url: String,

    /// Environment ID — auto-detected via /api/v1/me if not set
    pub environment_id: Option<String>,

    /// HTTP request timeout (default: 5 s)
    pub timeout: Duration,

    /// Max retry attempts on transient failures (default: 3)
    pub max_retries: u32,

    /// Circuit breaker opens after this many consecutive failures (default: 5)
    pub circuit_breaker_threshold: u32,

    /// Circuit breaker stays open for this duration (default: 60 s)
    pub circuit_breaker_timeout: Duration,

    /// Blocklist cache TTL (default: 60 s)
    pub blocklist_cache_ttl: Duration,

    /// Auto-block IP when ingest returns BLOCK verdict (default: true)
    pub auto_block_on_block: bool,

    /// Max events in the async queue (default: 1 000)
    pub queue_size: usize,

    /// Interval for flushing the async event queue (default: 5 s)
    pub flush_interval: Duration,
}

impl ArgosConfig {
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            base_url: "https://api.argossecops.com".to_string(),
            environment_id: None,
            timeout: Duration::from_secs(5),
            max_retries: 3,
            circuit_breaker_threshold: 5,
            circuit_breaker_timeout: Duration::from_secs(60),
            blocklist_cache_ttl: Duration::from_secs(60),
            auto_block_on_block: true,
            queue_size: 1_000,
            flush_interval: Duration::from_secs(5),
        }
    }

    /// Builder: set base URL
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = url.into();
        self
    }

    /// Builder: set environment ID
    pub fn environment_id(mut self, id: impl Into<String>) -> Self {
        self.environment_id = Some(id.into());
        self
    }

    /// Builder: set timeout
    pub fn timeout(mut self, t: Duration) -> Self {
        self.timeout = t;
        self
    }

    /// Builder: set max retries
    pub fn max_retries(mut self, n: u32) -> Self {
        self.max_retries = n;
        self
    }

    /// Builder: enable/disable auto-block
    pub fn auto_block_on_block(mut self, v: bool) -> Self {
        self.auto_block_on_block = v;
        self
    }

    /// Builder: set blocklist cache TTL
    pub fn blocklist_cache_ttl(mut self, ttl: Duration) -> Self {
        self.blocklist_cache_ttl = ttl;
        self
    }
}
