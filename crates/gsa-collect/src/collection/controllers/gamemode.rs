//! Reconcile a saved GOverlay checkbox with the separately saved Steam command.
use super::super::{
    AutomaticReport, ChainStatus, InstallationKind, Launcher, Wrapper,
    environment::{GoverlayGamemode, GoverlayProfile, GoverlayScope},
};

pub const SOURCE: &str = "C036 / K014 · GOverlay GameMode switch and launch command\nhttps://github.com/benjamimgois/goverlay/blob/1e7284a695bc3e6097b37f4d10edc52515f72d27/tweaks_md3.pas#L2016-L2021\nhttps://github.com/benjamimgois/goverlay/blob/1e7284a695bc3e6097b37f4d10edc52515f72d27/overlayunit.pas#L10080-L10107\nhttps://github.com/benjamimgois/goverlay/blob/1e7284a695bc3e6097b37f4d10edc52515f72d27/bgmod.lpr\nRevision: 1e7284a695bc3e6097b37f4d10edc52515f72d27";

fn steam_command(report: &AutomaticReport) -> bool {
    report.integration.launcher == Launcher::Steam
        && report.integration.installation == InstallationKind::Native
        && report.launch.chain.status == ChainStatus::Supported
}

/// Count only explicit launch wrappers. The checkbox never adds another request.
pub fn request_count(report: &AutomaticReport) -> usize {
    report
        .launch
        .chain
        .wrappers
        .iter()
        .filter(|w| **w == Wrapper::Gamemode)
        .count()
}

pub fn removable_request(report: &AutomaticReport) -> bool {
    steam_command(report) && request_count(report) == 1
}

fn comparable(report: &AutomaticReport) -> bool {
    steam_command(report)
        && matches!(
            report.status,
            gsa_core::model::AnalysisStatus::Completed | gsa_core::model::AnalysisStatus::Partial
        )
        && report.guard.state == crate::guard::GuardState::Completed
        && report.guard.reason.is_none()
        && report.launch.goverlay_profiles.len() == 1
        && report
            .launch
            .chain
            .wrappers
            .iter()
            .filter(|w| **w == Wrapper::Goverlay)
            .count()
            == 1
}

/// A shared profile must never acquire a per-game checkbox edit instruction.
pub fn per_game_switch_on(report: &AutomaticReport) -> bool {
    comparable(report)
        && report.launch.goverlay_profiles[0].scope == GoverlayScope::PerGame
        && report.launch.goverlay_profiles[0].selected.gamemode == Some(GoverlayGamemode::On)
}

pub fn comparison(report: &AutomaticReport, control: GoverlayGamemode) -> &'static str {
    if !comparable(report) {
        return "Launch comparison unavailable";
    }
    if control == GoverlayGamemode::OtherValue {
        return "Saved switch value not recognized";
    }
    match (control, request_count(report)) {
        (_, 2..) => "Repeated gamemoderun entries · one service",
        (GoverlayGamemode::On, 0) => "Switch on · gamemoderun missing",
        (GoverlayGamemode::Off, 1) => "Switch off · gamemoderun remains",
        (GoverlayGamemode::On, 1) => "Switch and gamemoderun agree",
        (GoverlayGamemode::Off, 0) => "Switch off · no gamemoderun entry",
        (GoverlayGamemode::NotSet, 0) => "No gamemoderun entry",
        (GoverlayGamemode::NotSet, 1) => "gamemoderun is in launch options",
        _ => "Launch comparison unavailable",
    }
}

pub fn facts(report: &AutomaticReport, profile: &GoverlayProfile) -> Vec<String> {
    let mut facts = profile.facts(None);
    if let Some(control) = profile.selected.gamemode {
        facts.insert(
            0,
            format!(
                "GameMode setup: {}. {} in GOverlay [Config].",
                comparison(report, control),
                control.label()
            ),
        );
    }
    if comparable(report) {
        facts.push(format!("Collected Steam launch options contain {} gamemoderun wrapper(s). Repeated entries target one GameMode service, not independent controllers.", request_count(report)));
    }
    facts.push("The reviewed GOverlay UI saves this checkbox in [Config] and adds gamemoderun when generating the launch command. Its bgmod wrapper does not turn gamemode=1 into a request by itself. The command generator does not check the Tweaks gate for GameMode; turning Tweaks off does not remove a saved gamemoderun from Steam.".into());
    if profile.scope == GoverlayScope::PerGame {
        facts.push("If the switch and Steam command disagree, choose the intended GameMode state, save it in the game's GOverlay profile and check the generated command against Steam → Properties → Launch Options. Preserve %command% and unrelated options. GSA does not choose an on/off setting from this mismatch. Save the original command and checkbox state so you can restore both.".into());
    } else {
        facts.push("This selected GOverlay profile is shared or its per-game scope is unverified. Do not change a shared checkbox to resolve one game's setup; inspect that game's Steam launch options instead.".into());
    }
    facts.push("Installed GOverlay behavior, inherited preload requests and game-internal GameMode clients remain unverified. Neither the checkbox nor the launch command proves that GameMode is active.".into());
    facts.push(SOURCE.into());
    facts
}

#[cfg(any(test, feature = "test-fixtures"))]
pub fn example_unassessed() -> AutomaticReport {
    use super::super::environment::{GoverlayPerformance, GoverlaySaved};
    let mut report = super::policy_example_unassessed();
    report.launch.chain.wrappers.insert(0, Wrapper::Goverlay);
    report.launch.goverlay_profiles = vec![GoverlayProfile {
        scope: GoverlayScope::PerGame,
        selected: GoverlaySaved {
            tweaks_enabled: true,
            values: Default::default(),
            game_performance: Some(GoverlayPerformance::NotSet),
            gamemode: Some(GoverlayGamemode::On),
        },
        unselected_global: None,
    }];
    report
}
