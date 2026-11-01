//! Deterministic assessment of explicitly supplied, privacy-filtered game facts.

pub mod advice;
pub mod catalog;
pub mod collection;
pub mod guard;
pub mod inspection;
pub mod launch;
pub mod model;
pub mod privacy;
pub mod reports;
pub mod rules;
pub mod snapshots;
pub mod storage;
pub mod versions;

/// Stable identifier for serialized data and application-owned directories.
pub const TOOL_ID: &str = "gamesetupadvisor";

/// Human-readable project name.
pub const DISPLAY_NAME: &str = "GameSetupAdvisor";

/// Version of this build.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
