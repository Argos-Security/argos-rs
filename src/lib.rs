//! Argos Security SDK for Rust.
//!
//! Hexagonal architecture layout:
//!   * `domain/`        — pure business logic, zero I/O
//!   * `ports/`         — inbound + outbound trait interfaces
//!   * `application/`   — use cases that compose the ports
//!   * `adapters/http/` — concrete outbound port implementations (reqwest)
//!   * `composition/`   — [`ArgosClient`] facade that wires everything together
//!   * `middleware/`    — framework-specific driving adapters (feature-gated)

pub mod adapters;
pub mod application;
pub mod composition;
pub mod domain;
pub mod middleware;
pub mod ports;
pub mod utils;

// ─── Public surface (kept stable for downstream consumers) ──────────────
pub use application::services::SpecValidationService;
pub use composition::ArgosClient;
pub use domain::configuration::ArgosConfig;
pub use domain::errors::ArgosError;
pub use domain::events::build_payload;
pub use domain::models::{BlockStatus, BlocklistEntry, Decision, Event, Verdict};
pub use domain::validation::{validate_metadata, SdkValidationResult, SdkValidationViolation};
pub use ports::outbound::{
    ArgosTransport, Clock, Diagnostics, LogDiagnostics, SpecSource, SystemClock, TransportRequest,
    TransportResponse,
};
