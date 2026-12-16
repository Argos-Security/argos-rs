use crate::domain::errors::ArgosError;
use crate::ports::outbound::TransportResponse;

/// Translates raw [TransportResponse] into typed results, or maps to the
/// right [ArgosError] subtype. Centralizes wire-format quirks (verdict-
/// bearing 403s, 401 auth, 429 rate limits, 5xx server errors) in one place.
pub struct ResponseInterpreter;

impl ResponseInterpreter {
    /// Generic interpret: success → return body text, error → mapped error.
    pub fn interpret(res: TransportResponse) -> Result<String, ArgosError> {
        if res.is_success() {
            return Ok(res.body);
        }
        Err(Self::map_error(res))
    }

    /// 403 on /ingest = ML BLOCK verdict. Returns the body text so the
    /// caller can parse it as an Event with signal=BLOCK.
    pub fn interpret_ingest(
        res: TransportResponse,
    ) -> Result<(reqwest::StatusCode, String), ArgosError> {
        if res.is_success() || res.status == reqwest::StatusCode::FORBIDDEN {
            return Ok((res.status, res.body));
        }
        Err(Self::map_error(res))
    }

    fn map_error(res: TransportResponse) -> ArgosError {
        let code = res.status.as_u16();
        if res.status == reqwest::StatusCode::UNAUTHORIZED {
            return ArgosError::Authentication {
                message: "Invalid API key".into(),
                status: 401,
                body: res.body,
            };
        }
        if res.status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return ArgosError::RateLimit {
                message: "Rate limit exceeded".into(),
                status: 429,
                body: res.body,
                retry_after: res.retry_after_secs.unwrap_or(60.0),
            };
        }
        if code >= 500 {
            return ArgosError::Server {
                message: format!("Server error: {code}"),
                status: code,
                body: res.body,
            };
        }
        ArgosError::Api {
            message: format!("API error: {code}"),
            status: code,
            body: res.body,
        }
    }
}
