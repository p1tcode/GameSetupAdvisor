//! Deterministic assessment of explicitly supplied, privacy-filtered game facts.
//!
//! Facade crate re-exporting the decoupled `gsa-*` workspace crates for root
//! integration tests and `fuzz/`.

pub use gsa_actions::{launcher_setup, pacing_cleanup, remediation, system_fix};
pub use gsa_advice::{advice, rules};
pub use gsa_collect::{catalog, guard, inspection, network};
pub use gsa_core::{
    DISPLAY_NAME, TOOL_ID, VERSION, error, launch, links, logging, model, privacy, versions,
};
#[cfg(feature = "desktop")]
pub use gsa_desktop::desktop;
pub use gsa_launch::{gamescope_profile, launch_profile, tweak_catalog};
pub use gsa_snapshots as snapshots;
pub use gsa_workspace as workspace;

pub mod collection {
    pub use gsa_advice::{
        analyze, analyze_batch, analyze_with_log, analyze_with_observer,
        analyze_with_snapshot_and_log,
    };
    pub use gsa_collect::collection::*;
    pub use gsa_workspace::report_text as text;
}

pub mod reports {
    pub use gsa_advice::manual_report_text as text;
    pub use gsa_core::reports::*;
}

pub mod storage {
    pub use gsa_core::registry::Registry;
    pub use gsa_storage::*;
}
