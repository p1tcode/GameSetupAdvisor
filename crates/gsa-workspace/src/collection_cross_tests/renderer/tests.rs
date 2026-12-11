use crate::collection_cross_tests::*;
use crate::{
    advice,
    collection::{
        self,
        environment::{GoverlayProfile, GoverlaySaved, GoverlayScope, Layer, Source},
    },
    model::{Fact, Origin},
    workspace::{AttemptToken, FindingPriority, FindingState, ReportView},
};
use gsa_collect::collection::renderer::*;

pub fn example() -> AutomaticReport {
    let mut report = crate::collection_cross_tests::low_latency::tests::example();
    report.launch.facts.environment.insert(
        EnvironmentKey::UseWined3d,
        Fact {
            value: Some(SettingValue::Boolean(true)),
            origin: Origin::LauncherConfig,
            kind: FactKind::Configured,
        },
    );
    report
        .launch
        .setting_sources
        .insert(EnvironmentKey::UseWined3d, "steam.launch_options".into());
    report.launch.environment_layers = vec![Layer {
        source: Source::SteamLaunchOptions,
        values: [(EnvironmentKey::UseWined3d, SettingValue::Boolean(true))].into(),
    }];
    report.assessment.advice_context = Some(advice::Context::default());
    report.assessment.settings = gsa_advice::rules::assess_settings(
        &report.launch.facts,
        &gsa_collect::catalog::Catalog::builtin().unwrap(),
    );
    report.assessment.advice = Some(advice::assess(&report, false).unwrap());
    report
}

fn finding(report: &AutomaticReport) -> Option<advice::Finding> {
    advice::assess(report, false)
        .unwrap()
        .findings
        .into_iter()
        .find(|f| f.rule_id == "graphics.wined3d_low_latency")
}

#[test]
fn exact_renderer_interaction_is_conditional_and_one_clear_card_retains_original_evidence() {
    let report = example();
    let setup = collection::low_latency::setup(&report, EnvironmentKey::Vkd3dLowLatency).unwrap();
    assert_eq!(setup.summary, "WineD3D request skips VKD3D selection");
    assert!(setup.matched_alternate_bundle && !setup.verified_alternate_request);
    let finding = finding(&report).unwrap();
    assert_eq!(finding.status, advice::Status::Conditional);
    let action = finding.action.unwrap();
    assert_eq!(action.value, Some(advice::Value::Integer(0)));
    assert!(
        action.instruction.contains("PROTON_USE_WINED3D=0")
            && action.instruction.contains("numeric 0")
    );
    assert!(action.rollback.unwrap().contains("PROTON_USE_WINED3D=1"));
    let text = crate::report_text(&report);
    assert!(text.contains(setup.summary) && text.contains("PROTON_USE_WINED3D=0"));
    let view = ReportView::project(report, AttemptToken(210)).unwrap();
    let cards: Vec<_> = view
        .settings
        .iter()
        .filter(|row| {
            row.control
                .as_ref()
                .is_some_and(|c| c.name == "PROTON_USE_WINED3D")
        })
        .collect();
    assert_eq!(cards.len(), 1);
    let card = cards[0];
    assert_eq!(card.state, FindingState::Conditional);
    assert_eq!(card.priority, FindingPriority::Medium);
    assert_eq!(card.card_summary(false).title, "PROTON_USE_WINED3D=1");
    assert_eq!(
        card.control.as_ref().unwrap().recommended.as_deref(),
        Some("Set PROTON_USE_WINED3D=0 · if the low-latency D3D12 path is intended")
    );
    assert!(card.detail.facts.iter().any(|f| f.contains("Source: K003")));
    assert!(
        card.detail
            .facts
            .iter()
            .any(|f| f.contains("Related renderer setting evidence"))
    );
}

#[test]
fn renderer_compatibility_flag_is_explained_but_explicit_zero_takes_precedence() {
    let mut report = example();
    report
        .launch
        .facts
        .environment
        .remove(&EnvironmentKey::UseWined3d);
    report
        .launch
        .setting_sources
        .remove(&EnvironmentKey::UseWined3d);
    report.launch.environment_layers.clear();
    report
        .launch
        .setting_sources
        .insert(EnvironmentKey::CompatConfig, "steam.launch_options".into());
    report.launch.facts.environment.insert(
        EnvironmentKey::CompatConfig,
        Fact {
            value: Some(SettingValue::CompatFlags([CompatFlag::Wined3d].into())),
            origin: Origin::LauncherConfig,
            kind: FactKind::Configured,
        },
    );
    let setup = collection::low_latency::setup(&report, EnvironmentKey::Vkd3dLowLatency).unwrap();
    assert_eq!(setup.wined3d_blocker, Some(EnvironmentKey::CompatConfig));
    assert!(!setup.verified_alternate_request);
    assert!(finding(&report).is_none());
    report
        .launch
        .setting_sources
        .insert(EnvironmentKey::UseWined3d, "steam.launch_options".into());
    for (value, expected) in [
        (SettingValue::Boolean(false), Wined3d::OverrideOff),
        (SettingValue::Unknown, Wined3d::Unresolved),
    ] {
        report.launch.facts.environment.insert(
            EnvironmentKey::UseWined3d,
            Fact {
                value: Some(value),
                origin: Origin::LauncherConfig,
                kind: FactKind::Configured,
            },
        );
        assert_eq!(wined3d(&report), expected);
        let setup =
            collection::low_latency::setup(&report, EnvironmentKey::Vkd3dLowLatency).unwrap();
        assert_eq!(
            setup.verified_alternate_request,
            expected == Wined3d::OverrideOff
        );
    }
}

#[test]
fn renderer_advice_requires_each_collected_prerequisite_and_exact_script_evidence() {
    for case in 0..16 {
        let mut report = example();
        match case {
            0 => report.launch.chain.status = collection::ChainStatus::Unsupported,
            1 => report.integration.installation = collection::InstallationKind::Flatpak,
            2 => {
                report.runner.execution.as_mut().unwrap().platform =
                    collection::LaunchPlatform::NativeLinux
            }
            3 => {
                report.launch.facts.features.graphics_api.value =
                    Some(gsa_core::model::GraphicsApi::D3d11)
            }
            4 => {
                report.launch.facts.features.graphics_api.value =
                    Some(gsa_core::model::GraphicsApi::Vulkan)
            }
            5 => report.launch.facts.runner_script = None,
            6 => report
                .evidence
                .observations
                .retain(|o| o.source != "runner.entry_script"),
            7 => report.evidence.observations[0].sha256 = Some("0".repeat(64)),
            8 => report
                .evidence
                .observations
                .push(report.evidence.observations[0].clone()),
            9 => {
                report.inspection.binaries.pop();
            }
            10 => {
                report
                    .launch
                    .facts
                    .environment
                    .get_mut(&EnvironmentKey::Vkd3dLowLatency)
                    .unwrap()
                    .value = Some(SettingValue::Boolean(false))
            }
            11 => report
                .launch
                .environment_layers
                .push(report.launch.environment_layers[0].clone()),
            12 => report.launch.environment_layers[0]
                .values
                .insert(EnvironmentKey::UseWined3d, SettingValue::Boolean(false))
                .map(|_| ())
                .unwrap(),
            13 => {
                report
                    .launch
                    .setting_sources
                    .remove(&EnvironmentKey::UseWined3d);
            }
            14 => report.guard.state = gsa_collect::guard::GuardState::Aborted,
            _ => report.status = gsa_core::model::AnalysisStatus::Aborted,
        }
        assert!(finding(&report).is_none(), "case {case}");
    }
}

#[test]
fn renderer_edit_location_is_selected_per_game_and_never_shared_or_disabled() {
    let mut report = example();
    report
        .launch
        .chain
        .wrappers
        .push(collection::Wrapper::Goverlay);
    report.launch.environment_layers[0].source = Source::GoverlayConfig;
    report.launch.setting_sources.insert(
        EnvironmentKey::UseWined3d,
        "goverlay.selected_config".into(),
    );
    report.launch.goverlay_profiles = vec![GoverlayProfile {
        scope: GoverlayScope::PerGame,
        selected: GoverlaySaved {
            tweaks_enabled: true,
            values: Default::default(),
            game_performance: None,
            gamemode: None,
        },
        unselected_global: None,
    }];
    assert!(
        finding(&report)
            .unwrap()
            .action
            .unwrap()
            .instruction
            .contains("GOverlay config")
    );
    for scope in [GoverlayScope::Global, GoverlayScope::BesideWrapper] {
        report.launch.goverlay_profiles[0].scope = scope;
        assert!(finding(&report).is_none());
    }
    report.launch.goverlay_profiles[0].scope = GoverlayScope::PerGame;
    report.launch.goverlay_profiles[0].selected.tweaks_enabled = false;
    assert!(finding(&report).is_none());
}

#[test]
fn renderer_blocker_withholds_cache_guidance_requiring_an_eligible_vkd3d_request() {
    let mut report = example();
    collection::graphics_config::record(
        &mut report.configuration.graphics,
        "VKD3D_SHADER_CACHE_PATH",
        "0",
        "steam.launch_options",
        collection::pacing::Selection::Configured,
    );
    assert!(
        !advice::assess(&report, false)
            .unwrap()
            .findings
            .iter()
            .any(|f| f.rule_id == "graphics.vkd3d_shader_cache")
    );
    report
        .launch
        .facts
        .environment
        .get_mut(&EnvironmentKey::UseWined3d)
        .unwrap()
        .value = Some(SettingValue::Boolean(false));
    assert!(
        advice::assess(&report, false)
            .unwrap()
            .findings
            .iter()
            .any(|f| f.rule_id == "graphics.vkd3d_shader_cache")
    );
}
