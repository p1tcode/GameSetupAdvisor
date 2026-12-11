//! Core domain models, privacy redaction, registration persistence,
//! typed errors (`thiserror`), and path-redacted `tracing` diagnostics.

#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

pub mod advice_model;
pub mod error;
pub mod launch;
pub mod links;
pub mod logging;
pub mod model;
pub mod privacy;
pub mod registry;
pub mod reports;
pub mod versions;

pub use gsa_storage::{DISPLAY_NAME, TOOL_ID};

/// Version of this build.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
