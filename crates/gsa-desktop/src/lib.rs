//! GTK4/libadwaita desktop frontend for GameSetupAdvisor.

#[cfg(feature = "desktop")]
use gsa_actions::launcher_setup;
#[cfg(all(test, feature = "desktop"))]
use gsa_collect::inspection;
#[cfg(feature = "desktop")]
use gsa_collect::{collection, guard, network};
#[cfg(all(test, feature = "desktop"))]
use gsa_core::versions;
#[cfg(feature = "desktop")]
use gsa_core::{model, privacy};
#[cfg(feature = "desktop")]
use gsa_launch::{gamescope_profile, launch_profile, tweak_catalog};
#[cfg(feature = "desktop")]
use gsa_snapshots as snapshots;
#[cfg(feature = "desktop")]
use gsa_workspace as workspace;

#[cfg(feature = "desktop")]
pub mod desktop;
