//! Argos Security SDK for Rust.
//!
//! Hexagonal architecture layout:
//!   * `domain/`        — pure business logic, zero I/O
//!   * `ports/`         — inbound + outbound trait interfaces
//!   * `application/`   — use cases that compose the ports
//!   * `adapters/http/` — concrete outbound port implementations (reqwest)
//!   * `composition/`   — [`ArgosClient`] facade that wires everything together
//!   * `middleware/`    — framework-specific driving adapters (feature-gated)

pub mod domain;
pub mod ports;
pub mod application;
pub mod adapters;
pub mod composition;
pub mod utils;
pub mod middleware;

// ─── Public surface (kept stable for downstream consumers) ──────────────
pub use composition::ArgosClient;
pub use domain::configuration::ArgosConfig;
pub use domain::errors::ArgosError;
pub use domain::models::{Event, Decision, BlocklistEntry, BlockStatus, Verdict};
pub use domain::validation::{
    validate_metadata,
    SdkValidationResult, SdkValidationViolation,
};
pub use domain::events::build_payload;
pub use application::services::SpecValidationService;
pub use ports::outbound::{
    ArgosTransport, TransportRequest, TransportResponse,
    SpecSource, Clock, SystemClock, Diagnostics, LogDiagnostics,
};
