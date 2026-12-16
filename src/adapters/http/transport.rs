use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::Mutex;

use crate::domain::configuration::ArgosConfig;
use crate::domain::errors::ArgosError;
use crate::domain::resilience::{CircuitBreaker, RetryCalculator};
use crate::ports::outbound::{ArgosTransport, TransportRequest, TransportResponse};

/// Default outbound transport adapter. Wraps `reqwest::Client`, applies
/// the SDK headers, runs the retry loop, and feeds success / failure into
/// the shared circuit breaker.
pub struct HttpArgosTransport {
    config: ArgosConfig,
    http: reqwest::Client,
    breaker: Arc<Mutex<CircuitBreaker>>,
    retry: RetryCalculator,
    env_id: Arc<std::sync::RwLock<Option<String>>>,
}

impl HttpArgosTransport {
    pub fn new(
        config: ArgosConfig,
        http: reqwest::Client,
        breaker: Arc<Mutex<CircuitBreaker>>,
        env_id: Arc<std::sync::RwLock<Option<String>>>,
    ) -> Self {
        let retry = RetryCalculator::new(&config);
        Self {
            config,
            http,
            breaker,
            retry,
            env_id,
        }
    }
}

#[async_trait]
impl ArgosTransport for HttpArgosTransport {
    async fn send(&self, request: TransportRequest) -> Result<TransportResponse, ArgosError> {
        if self.breaker.lock().await.is_open() {
            return Err(ArgosError::CircuitOpen);
        }

        let url = format!(
            "{}{}",
            self.config.base_url.trim_end_matches('/'),
            request.endpoint
        );
        let mut last_err: Option<ArgosError> = None;

        for attempt in 0..=self.config.max_retries {
            let mut req = self
                .http
                .request(request.method.clone(), &url)
                .header("X-API-Key", &self.config.api_key)
                .header("User-Agent", "Argos-Rust-SDK/1.0.0")
                .header("X-Argos-Schema-Version", "2");

            if let Some(eid) = self.env_id.read().unwrap().clone() {
                req = req.header("X-Environment-ID", eid);
            }
            for (k, v) in &request.extra_headers {
                req = req.header(k, v);
            }
            if let Some(ref b) = request.body {
                req = req.json(b);
            }

            match req.send().await {
                Ok(resp) => {
                    let status = resp.status();
                    let text = resp.text().await.unwrap_or_default();
                    if status.is_success() {
                        self.breaker.lock().await.record_success();
                        return Ok(TransportResponse {
                            status,
                            body: text,
                            retry_after_secs: None,
                        });
                    }
                    // Server-side errors feed the breaker (after retries are
                    // exhausted) and may retry. 4xx flow straight through.
                    if status.as_u16() >= 500 && attempt < self.config.max_retries {
                        let delay = self.retry.calculate_delay(attempt + 1);
                        tokio::time::sleep(delay).await;
                        continue;
                    }
                    if status.as_u16() >= 500 {
                        self.breaker.lock().await.record_failure();
                    }
                    let retry_after = if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                        Some(60.0)
                    } else {
                        None
                    };
                    return Ok(TransportResponse {
                        status,
                        body: text,
                        retry_after_secs: retry_after,
                    });
                }
                Err(e) if e.is_timeout() => last_err = Some(ArgosError::Timeout(e.to_string())),
                Err(e) => last_err = Some(ArgosError::Http(e)),
            }

            if attempt < self.config.max_retries {
                let delay = self.retry.calculate_delay(attempt + 1);
                tokio::time::sleep(delay).await;
            } else {
                self.breaker.lock().await.record_failure();
            }
        }

        Err(last_err.unwrap_or(ArgosError::Unknown("Max retries exceeded".into())))
    }
}
