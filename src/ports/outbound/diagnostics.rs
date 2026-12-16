/// Outbound port for diagnostics. Host apps can plug their preferred
/// logger (`tracing`, `log`, custom) without touching SDK code.
pub trait Diagnostics: Send + Sync {
    fn info(&self, message: &str);
    fn warn(&self, message: &str);
    fn error(&self, message: &str);
}

/// Default [Diagnostics] — forwards to the `log` crate.
#[derive(Debug, Default, Clone, Copy)]
pub struct LogDiagnostics;

impl Diagnostics for LogDiagnostics {
    fn info(&self, m: &str) {
        log::info!("{m}");
    }
    fn warn(&self, m: &str) {
        log::warn!("{m}");
    }
    fn error(&self, m: &str) {
        log::error!("{m}");
    }
}
