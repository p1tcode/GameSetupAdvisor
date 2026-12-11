pub(crate) use gsa_collect::collection::{
    adapters::Collector,
    io::{Data, Entry, Host, ReadOnly},
    *,
};
pub(crate) use gsa_collect::guard::GuardState;
pub(crate) use gsa_core::{model::*, versions::Revision};
pub(crate) use std::{
    cell::RefCell,
    collections::BTreeMap,
    path::{Path, PathBuf},
};

pub(crate) fn analyze_guarded(
    game: &Game,
    paths: &discovery::Paths,
    root: &Path,
    guard: &gsa_collect::guard::Guard,
) -> Result<AutomaticReport, &'static str> {
    gsa_collect::collection::analyze_guarded(
        game,
        paths,
        root,
        guard,
        &gsa_advice::AdviceAssessmentEngine,
    )
}

pub(crate) fn analyze_guarded_observed(
    game: &Game,
    paths: &discovery::Paths,
    root: &Path,
    guard: &gsa_collect::guard::Guard,
    host: &impl Host,
    observer: &mut AnalysisObserver<'_>,
) -> Result<AutomaticReport, &'static str> {
    gsa_collect::collection::analyze_guarded_observed(
        game,
        paths,
        root,
        guard,
        host,
        observer,
        &gsa_advice::AdviceAssessmentEngine,
    )
}

pub(crate) fn analyze_guarded_with_log(
    game: &Game,
    paths: &discovery::Paths,
    root: &Path,
    guard: &gsa_collect::guard::Guard,
    host: &impl Host,
    observer: &mut AnalysisObserver<'_>,
    log: Option<&Path>,
) -> Result<AutomaticReport, &'static str> {
    gsa_collect::collection::analyze_guarded_with_log(
        game,
        paths,
        root,
        guard,
        host,
        observer,
        log,
        &gsa_advice::AdviceAssessmentEngine,
    )
}

#[path = "controller_policies_tests.rs"]
mod controller_policies;
#[path = "controllers_tests.rs"]
mod controller_rules;
#[path = "environment_tests.rs"]
mod environment_coverage;
#[path = "graphics_tests.rs"]
mod graphics_coverage;
#[path = "launcher_config_tests.rs"]
mod launcher_profiles;
#[path = "pacing_tests.rs"]
mod pacing_coverage;
#[path = "setup_tests.rs"]
mod setup;
#[path = "wrappers_tests.rs"]
mod wrapper_files;

#[path = "graphics/artifacts/tests.rs"]
pub mod graphics_artifacts_tests;
pub mod graphics_config {
    #[path = "../graphics_config/cache_tests.rs"]
    pub mod cache_tests;
    #[path = "../graphics_config/config_tests.rs"]
    pub mod config_tests;
    #[path = "../graphics_config/loader_tests.rs"]
    pub mod loader_tests;
    #[path = "../graphics_config/tests.rs"]
    pub mod tests;
}
pub mod low_latency {
    #[path = "../low_latency/tests.rs"]
    pub mod tests;
}
pub mod proton_config {
    #[path = "../proton_config/tests.rs"]
    pub mod tests;
}
pub mod renderer {
    #[path = "../renderer/tests.rs"]
    pub mod tests;
}

#[path = "tests/launcher_sources.rs"]
mod launcher_sources;
#[path = "tests/non_steam_proton.rs"]
mod non_steam_proton;
#[path = "tests/steam_runners_and_wrappers.rs"]
mod steam_runners_and_wrappers;
