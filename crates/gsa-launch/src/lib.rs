//! Launch-profile persistence, Gamescope profile configuration, tweak catalog,
//! and allowlisted environment-variable registry shared by `gsa-run` and higher crates.

#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

pub mod env_registry;
pub mod gamescope_profile;
pub mod gamescope_types;
pub mod launch_profile;
pub mod tweak_catalog;
