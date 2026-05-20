use async_trait::async_trait;

/// Outbound port: where the SDK obtains the OpenAPI document.
///
/// The default adapter is [crate::adapters::http::HttpSpecSource] which
/// fetches from `GET /api/v1/spec`; tests can supply a static string.
#[async_trait]
pub trait SpecSource: Send + Sync {
    /// Fetch the raw OpenAPI document. Implementations should return
    /// `Ok(None)` (rather than `Err`) when the document is unavailable
    /// — callers will treat the validator as inactive.
    async fn fetch(&self) -> Result<Option<String>, String>;
}
