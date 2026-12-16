//! Framework-specific driving adapters.
//!
//! Each module is gated behind a Cargo feature flag:
//!
//! | Feature    | Framework                       |
//! |------------|---------------------------------|
//! | `actix-web`| Actix-web 4 (Transform + Service)|
//! | `axum`     | Axum 0.7 (tower Layer)          |
//! | `rocket`   | Rocket 0.5 (Fairing)            |
//! | `warp`     | Warp 0.3 (Filter)               |
//! | `tide`     | Tide 0.16 (Middleware trait)    |
//! | `loco`     | Loco (re-uses axum layer)       |
//! | `poem`     | Poem 3 (Middleware trait)       |
//! | `salvo`    | Salvo 0.72 (Handler)            |

#[cfg(feature = "actix-web")]
pub mod actix;
#[cfg(feature = "axum")]
pub mod axum;
#[cfg(feature = "loco")]
pub mod loco;
#[cfg(feature = "poem")]
pub mod poem;
#[cfg(feature = "rocket")]
pub mod rocket;
#[cfg(feature = "salvo")]
pub mod salvo;
#[cfg(feature = "tide")]
pub mod tide;
#[cfg(feature = "warp")]
pub mod warp;

// Shared payload builder lives in the domain. Re-exported here so existing
// middleware imports `use crate::middleware::build_payload;` keep compiling.
pub use crate::domain::events::build_payload;

// ─── Middleware-config shared by every framework adapter ─────────────────

/// Whether to block the request inline (sync) or just log it (async).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Mode {
    #[default]
    Sync,
    Async,
}

#[derive(Debug, Clone)]
pub struct MiddlewareConfig {
    pub mode: Mode,
    pub include_headers: bool,
    pub include_body: bool,
    pub exclude_paths: Vec<String>,
    pub check_blocklist: bool,
    pub identity_header: String,
}

impl Default for MiddlewareConfig {
    fn default() -> Self {
        Self {
            mode: Mode::Sync,
            include_headers: true,
            include_body: true,
            exclude_paths: vec!["/health".into(), "/metrics".into()],
            check_blocklist: true,
            identity_header: "X-User-ID".into(),
        }
    }
}

impl MiddlewareConfig {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn mode(mut self, m: Mode) -> Self {
        self.mode = m;
        self
    }
    pub fn include_body(mut self, v: bool) -> Self {
        self.include_body = v;
        self
    }
    pub fn check_blocklist(mut self, v: bool) -> Self {
        self.check_blocklist = v;
        self
    }
    pub fn exclude_paths(mut self, paths: Vec<String>) -> Self {
        self.exclude_paths = paths;
        self
    }
}
