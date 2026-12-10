//! Deterministic assessment of explicitly supplied, privacy-filtered game facts.

pub mod advice;
pub mod catalog;
pub mod collection;
#[cfg(feature = "desktop")]
pub mod desktop;
pub mod gamescope_profile;
pub mod guard;
pub mod inspection;
pub mod launch;
pub mod launch_profile;
pub mod launcher_setup;
pub mod model;
pub mod network;
pub mod privacy;
pub mod remediation;
pub mod reports;
pub mod rules;
pub mod snapshots;
pub mod storage;
pub mod tweak_catalog;
pub mod versions;
pub mod workspace;

/// Stable identifier for serialized data and application-owned directories.
pub const TOOL_ID: &str = "gamesetupadvisor";

/// Human-readable project name.
pub const DISPLAY_NAME: &str = "GameSetupAdvisor";

/// Version of this build.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
