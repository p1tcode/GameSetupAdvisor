//! Setup advice engine, rule evaluation, and compatibility adapters.
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

pub mod advice;
pub mod manual_check;

#[doc(hidden)]
pub mod rules {
    pub use crate::manual_check::{
        assess, assess_rule, assess_settings, resolution, withhold_interrupted,
    };
}

#[cfg(any(test, feature = "test-fixtures"))]
#[doc(hidden)]
pub mod test_fixtures;

use gsa_collect::{
    catalog::Catalog,
    collection::{
        AnalysisObserver, AssessmentEngine, AutomaticReport, CancelToken, Game, HostSnapshot,
        RulesAssessment, capabilities,
        presentation::{self, PresentationHooks},
    },
};
use gsa_core::{model::Registration, privacy::PrivatePath};

pub use gsa_core::{DISPLAY_NAME, TOOL_ID, VERSION};

/// Assess a manual setup registration (`report-v1` manual check flow).
pub fn assess_manual(reg: &Registration) -> Result<gsa_core::model::Report, &'static str> {
    manual_check::assess(reg)
}

/// Full rule and advice assessment engine wiring `advice` into `gsa-collect`.
#[derive(Clone, Copy, Debug, Default)]
pub struct AdviceAssessmentEngine;

impl AssessmentEngine for AdviceAssessmentEngine {
    fn assess_rules(
        &self,
        _registration: &Registration,
        _interrupted: bool,
    ) -> Result<RulesAssessment, &'static str> {
        let sources = capabilities::catalog_sources()?;
        let knowledge_version = capabilities::catalog_version()?.to_owned();
        let knowledge_sha256 = capabilities::builtin_hash().to_owned();
        Ok(RulesAssessment {
            settings: Vec::new(),
            sources: sources.to_vec(),
            knowledge_version,
            knowledge_sha256,
        })
    }

    fn assess_advice(
        &self,
        report: &AutomaticReport,
    ) -> Result<Option<gsa_core::advice_model::Report>, &'static str> {
        Ok(Some(advice::assess(report, false)?))
    }
}

pub fn analyze(game: &Game) -> Result<AutomaticReport, &'static str> {
    gsa_collect::collection::analyze_with_engine(game, &AdviceAssessmentEngine)
}

pub fn analyze_with_observer(
    game: &Game,
    observer: &mut AnalysisObserver<'_>,
) -> Result<AutomaticReport, &'static str> {
    gsa_collect::collection::analyze_with_observer_and_engine(
        game,
        observer,
        &AdviceAssessmentEngine,
    )
}

pub fn analyze_with_log(
    game: &Game,
    log: &PrivatePath,
    observer: &mut AnalysisObserver<'_>,
) -> Result<AutomaticReport, &'static str> {
    gsa_collect::collection::analyze_with_log_and_engine(
        game,
        log,
        observer,
        &AdviceAssessmentEngine,
    )
}

pub fn analyze_with_snapshot_and_log(
    game: &Game,
    snapshot: Option<&HostSnapshot>,
    log: Option<&PrivatePath>,
    cancel: Option<&CancelToken>,
    observer: &mut AnalysisObserver<'_>,
) -> Result<AutomaticReport, &'static str> {
    gsa_collect::collection::analyze_with_snapshot_and_log_and_engine(
        game,
        snapshot,
        log,
        cancel,
        observer,
        &AdviceAssessmentEngine,
    )
}

pub fn analyze_batch<F>(
    games: &[Game],
    snapshot: Option<&HostSnapshot>,
    cancel: &CancelToken,
    on_progress: F,
) -> Vec<(String, Result<AutomaticReport, &'static str>)>
where
    F: FnMut(usize, usize, &str) + Send,
{
    gsa_collect::collection::analyze_batch_with_engine(
        games,
        snapshot,
        cancel,
        &AdviceAssessmentEngine,
        on_progress,
    )
}

/// Render an automatic report including advice-layer Cyberpunk coverage.
pub fn collection_text(report: &AutomaticReport) -> String {
    let coverage = |report: &AutomaticReport| advice::cyberpunk::coverage(report).to_owned();
    let hooks = PresentationHooks {
        cyberpunk_coverage: Some(&coverage),
        launch_options: None,
    };
    presentation::text_with_hooks(report, &hooks)
}

/// Render a manual `report-v1` report using the built-in rule catalog descriptions.
pub fn manual_report_text(report: &gsa_core::model::Report) -> String {
    match Catalog::builtin() {
        Ok(catalog) => gsa_core::reports::text_with_descriptions(report, |rule_id| {
            catalog
                .rules
                .iter()
                .find(|r| r.id == rule_id)
                .map(|r| r.description.clone())
        }),
        Err(_) => gsa_core::reports::text_with_descriptions(report, |_| None),
    }
}
