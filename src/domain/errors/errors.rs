use thiserror::Error;

#[derive(Debug, Error)]
pub enum ArgosError {
    #[error("Authentication error (HTTP {status}): {message}")]
    Authentication {
        message: String,
        status: u16,
        body: String,
    },

    #[error("Rate limit exceeded (HTTP {status}): retry after {retry_after}s")]
    RateLimit {
        message: String,
        status: u16,
        body: String,
        retry_after: f64,
    },

    #[error("Circuit breaker is open — requests paused temporarily")]
    CircuitOpen,

    #[error("Request timeout: {0}")]
    Timeout(String),

    #[error("Server error (HTTP {status}): {message}")]
    Server {
        message: String,
        status: u16,
        body: String,
    },

    #[error("API error (HTTP {status}): {message}")]
    Api {
        message: String,
        status: u16,
        body: String,
    },

    #[error("HTTP client error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Validation error: {0}")]
    Validation(String),

    #[error("Unknown error: {0}")]
    Unknown(String),
}
