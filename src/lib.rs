//! Shared identity for GameSetupAdvisor's interface-independent core.
//!
//! Collection, assessment and reporting are introduced in later phases.

/// Stable identifier for serialized data and application-owned directories.
pub const TOOL_ID: &str = "gamesetupadvisor";

/// Human-readable project name.
pub const DISPLAY_NAME: &str = "GameSetupAdvisor";

/// Version of this build.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
