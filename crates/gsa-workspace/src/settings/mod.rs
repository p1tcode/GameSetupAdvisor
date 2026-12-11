//! Pure per-setting status, guidance, and review projection.
use super::*;
#[allow(unused_imports)]
use gsa_core::model::{
    Diagnostic, EnvironmentKey, EvidenceStrength, Fact, FactKind, Recommendation, Report,
    ResolutionOutcome, Review,
};
#[cfg(any(test, feature = "test-fixtures"))]
#[allow(unused_imports)]
use helpers::advice_value;

mod advice_cards;
mod declarations;
mod helpers;
mod session_log;
mod types;

pub(super) use helpers::public_text;
pub use types::*;

pub(super) fn project(
    report: &AutomaticReport,
    installation: &InstallationView,
    token: AttemptToken,
    groups: &[GroupView],
) -> Vec<SettingView> {
    let mut rows = super::overview::settings(report, installation, token);
    rows.extend(super::graphics::settings(report, installation, token));
    session_log::project_session_log(report, installation, token, &mut rows);
    declarations::project(report, installation, token, groups, &mut rows);
    advice_cards::project(report, installation, token, &mut rows);
    if !finalizable(report) {
        let (summary, next) = incomplete_context(report);
        let detail = incomplete_detail(report);
        for row in rows
            .iter_mut()
            .filter(|row| row.state == FindingState::Withheld)
        {
            row.suggested = next.into();
            if let Some(control) = &mut row.control {
                control.context = Some(summary.into());
                if control.value.is_some() {
                    control.note = Some("Saved value · assessment unfinished");
                }
            }
            // Identical draft checks may have been merged; explain the interrupted
            // attempt once, before either check's technical/review details.
            row.detail
                .facts
                .retain(|fact| !fact.starts_with("Setup verification unavailable:"));
            row.detail.facts.insert(0, detail.clone());
        }
    }
    rows.sort_by_key(helpers::review_order);
    rows
}

#[cfg(any(test, feature = "test-fixtures"))]
#[cfg_attr(
    not(test),
    allow(dead_code, unused_imports, clippy::unwrap_used, clippy::expect_used)
)]
#[doc(hidden)]
pub mod tests;
