//! Loco middleware (feature = "loco") — re-uses the Axum tower Layer.
//!
//! Loco is built on Axum, so `ArgosLayer` from `argos_sdk::middleware::axum`
//! works directly with Loco's `AppRoutes`.
//!
//! # Usage
//! ```rust,ignore
//! // In your Loco app's `routes()`:
//! use argos_sdk::middleware::loco::ArgosLayer;
//! router.layer(ArgosLayer::new(client, MiddlewareConfig::default()))
//! ```

// Re-export the Axum layer — no additional code needed.
pub use crate::middleware::axum::{ArgosLayer, ArgosMiddleware};
pub use crate::middleware::MiddlewareConfig;
