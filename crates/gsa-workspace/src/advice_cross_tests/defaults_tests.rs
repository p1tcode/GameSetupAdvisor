use crate::{AttemptToken, FindingState, ReportView};
use gsa_advice::advice::{self, Context, Operation};
use gsa_collect::{
    collection::{
        self, Area, AutomaticReport, ChainStatus, CollectionIssue, Gap, LaunchPlatform, Method,
        Observation, RunnerSelection, Wrapper, pacing::Selection, proton_config,
    },
    guard::GuardState,
};
use gsa_core::model::{EnvironmentKey, FactKind};

pub(crate) fn clean() -> AutomaticReport {
    let mut r = gsa_advice::test_fixtures::artifacts_example();
    r.launch.facts.environment.clear();
    r.launch.setting_sources.clear();
    r.launch.environment_layers.clear();
    r.configuration.proton.clear();
    r.runner.selection = Some(RunnerSelection {
        name: "Reviewed runner".into(),
        source: "steam.global_mapping".into(),
        installation_found: true,
    });
    r.evidence.observations.push(Observation {
        source: "steam.launch_options".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("1".repeat(64)),
    });
    r.assessment.advice_context = Some(Context {
        steam_app_id: Some(1091500),
        proton_options_checked: true,
        ..Default::default()
    });
    r.assessment.advice = Some(advice::assess(&r, false).unwrap());
    r
}

fn actions(r: &AutomaticReport) -> Vec<(String, Operation)> {
    advice::assess(r, false)
        .unwrap()
        .findings
        .into_iter()
        .filter_map(|f| f.action.map(|a| (a.target, a.operation)))
        .collect()
}

#[test]
fn kept_defaults_include_exact_unset_options_and_matching_game_sources() {
    let r = clean();
    let found = actions(&r);
    assert_eq!(found.len(), 3);
    for key in [
        "PROTON_USE_WINED3D",
        "PROTON_NO_FSYNC",
        "VKD3D_SHADER_CACHE_PATH",
    ] {
        assert!(found.contains(&(key.into(), Operation::Keep)), "{key}");
    }
    let cache = r
        .assessment
        .advice
        .as_ref()
        .unwrap()
        .findings
        .iter()
        .find(|f| f.rule_id == "graphics.vkd3d_shader_cache")
        .unwrap();
    assert!(cache.sources.iter().any(|id| id == "K019"));
    assert!(!cache.sources.iter().any(|id| id == "K020"));
    let view = ReportView::project(r, AttemptToken(260)).unwrap();
    for row in view
        .settings
        .iter()
        .filter(|s| s.state == FindingState::Keep)
    {
        let decision = row.reviewed_change().unwrap();
        let (current, suggested) = row.reviewed_values(decision);
        assert!(current.ends_with("Unset in launch settings"), "{current}");
        assert_eq!(suggested, "Leave unset");
        assert!(decision.steps.as_ref().unwrap().undo.is_none());
    }
}

#[test]
fn per_game_overrides_get_reversible_actions_and_unrelated_defaults_stay_separate() {
    let mut r = clean();
    for key in ["PROTON_NO_FSYNC", "PROTON_LOG"] {
        proton_config::record(
            &mut r.configuration.proton,
            key,
            "1",
            "steam.launch_options",
            Selection::Configured,
        );
    }
    collection::graphics_config::record(
        &mut r.configuration.graphics,
        "VKD3D_SHADER_CACHE_PATH",
        "0",
        "steam.launch_options",
        Selection::Configured,
    );
    let findings = advice::assess(&r, false).unwrap().findings;
    for key in ["PROTON_NO_FSYNC", "PROTON_LOG", "VKD3D_SHADER_CACHE_PATH"] {
        let action = findings
            .iter()
            .filter_map(|f| f.action.as_ref())
            .find(|a| a.target == key)
            .unwrap();
        assert_eq!(action.operation, Operation::RemoveDeclaration, "{key}");
        assert!(!action.conditions.is_empty());
        assert!(action.rollback.as_ref().unwrap().contains(key));
    }
    let c = r.assessment.advice_context.as_mut().unwrap();
    c.environment.insert(
        "VKD3D_CONFIG".into(),
        advice::parse(
            "VKD3D_CONFIG",
            "pipeline_library_app_cache",
            "steam.launch_options",
        )
        .unwrap(),
    );
    assert!(
        !actions(&r)
            .iter()
            .any(|(key, _)| key == "VKD3D_SHADER_CACHE_PATH")
    );
    r.assessment
        .advice_context
        .as_mut()
        .unwrap()
        .environment
        .clear();
    r.inspection
        .binaries
        .retain(|b| b.role != "d3d12_component");
    assert!(
        !actions(&r)
            .iter()
            .any(|(key, _)| key == "VKD3D_SHADER_CACHE_PATH")
    );
}

#[test]
fn unsupported_or_incomplete_scope_and_older_captures_never_earn_defaults() {
    for case in 0..9 {
        let mut r = clean();
        match case {
            0 => {
                r.assessment
                    .advice_context
                    .as_mut()
                    .unwrap()
                    .proton_options_checked = false
            }
            1 => r.launch.chain.status = ChainStatus::Unsupported,
            2 => r
                .evidence
                .observations
                .retain(|o| o.source != "steam.launch_options"),
            3 => r.evidence.coverage.push(Gap {
                area: Area::Launcher,
                source: "steam.account_selection".into(),
                issue: CollectionIssue::Ambiguous,
            }),
            4 => r.runner.execution.as_mut().unwrap().platform = LaunchPlatform::NativeLinux,
            5 => r.guard.state = GuardState::Aborted,
            6 => r.runner.selection.as_mut().unwrap().installation_found = false,
            7 => r
                .evidence
                .observations
                .retain(|o| o.source != "runner.entry_script"),
            _ => r.launch.chain.wrappers.push(Wrapper::Goverlay),
        }
        assert!(actions(&r).is_empty(), "case {case}");
    }
    let mut r = clean();
    r.assessment
        .advice_context
        .as_mut()
        .unwrap()
        .proton_options_checked = false;
    let json = serde_json::to_string(r.assessment.advice_context.as_ref().unwrap()).unwrap();
    assert!(!json.contains("proton_options_checked"));
    assert!(
        !serde_json::from_str::<Context>(&json)
            .unwrap()
            .proton_options_checked
    );
}

#[test]
fn aliases_duplicates_external_policies_and_unknown_values_are_not_change_requests() {
    let mut r = clean();
    r.assessment.advice_context.as_mut().unwrap().steam_app_id = Some(900000001);
    r.system = gsa_advice::test_fixtures::graphics_config_example().system;
    r.system.vulkan_manifest_api_versions = vec!["1.3.0".into()];
    proton_config::record(
        &mut r.configuration.proton,
        "PROTON_USE_WINED3D",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );
    assert!(actions(&r).contains(&("PROTON_USE_WINED3D".into(), Operation::RemoveDeclaration)));
    proton_config::record(
        &mut r.configuration.proton,
        "PROTON_USE_WINED3D11",
        "0",
        "steam.launch_options",
        Selection::Configured,
    );
    assert!(
        !actions(&r)
            .iter()
            .any(|(key, _)| key == "PROTON_USE_WINED3D")
    );
    for (raw, source, selection) in [
        ("off", "steam.launch_options", Selection::Configured),
        ("1", "goverlay.selected_config", Selection::Configured),
        ("1", "steam.launch_options", Selection::Disabled),
        ("PRIVATE", "steam.launch_options", Selection::Configured),
    ] {
        r.configuration.proton.clear();
        proton_config::record(
            &mut r.configuration.proton,
            "PROTON_LOG",
            raw,
            source,
            selection,
        );
        assert!(!actions(&r).iter().any(|(key, _)| key == "PROTON_LOG"));
    }
    r.configuration.proton.clear();
    for _ in 0..2 {
        proton_config::record(
            &mut r.configuration.proton,
            "PROTON_LOG",
            "1",
            "steam.launch_options",
            Selection::Configured,
        );
    }
    assert!(!actions(&r).iter().any(|(key, _)| key == "PROTON_LOG"));
    r.launch.facts.environment =
        gsa_core::launch::parse("STEAM_COMPAT_CONFIG=nofsync %command%", &[]).environment;
    r.launch
        .setting_sources
        .insert(EnvironmentKey::CompatConfig, "steam.launch_options".into());
    assert!(actions(&r).is_empty());
}

#[test]
fn only_the_matching_valve_script_is_cited_for_each_release() {
    for (digest, source) in [
        (
            "a4f94c208355639c87877ba63e8faf1f26d8c0731db04f722dee66cdfcfbf478",
            Some("K018"),
        ),
        (
            "f07e19d289a4c7a1a9047bb123a2f630b54ceef1ee2ba0d96d1990a68055635e",
            Some("K022"),
        ),
        (
            "ccb67e21ef0d81cc4142ee3af74a16702292623bad11ec7047dbd6c97be62eed",
            Some("K023"),
        ),
        (
            "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
            None,
        ),
    ] {
        let mut r = clean();
        r.launch.facts.runner_script = None;
        r.evidence
            .observations
            .iter_mut()
            .find(|o| o.source == "runner.entry_script")
            .unwrap()
            .sha256 = Some(digest.into());
        let findings = advice::assess(&r, false).unwrap().findings;
        let decisions: Vec<_> = findings.iter().filter(|f| f.action.is_some()).collect();
        if let Some(source) = source {
            assert_eq!(decisions.len(), 2);
            for decision in decisions {
                assert_eq!(decision.sources, ["K017", source]);
            }
        } else {
            assert!(decisions.is_empty());
        }
        for name in ["PROTON_LOG", "PROTON_NO_FSYNC", "PROTON_USE_WINED3D"] {
            proton_config::record(
                &mut r.configuration.proton,
                name,
                "1",
                "steam.launch_options",
                Selection::Configured,
            );
        }
        for setting in proton_config::settings(&r) {
            assert_eq!(setting.request, source.map(|_| true));
            if let Some(id) = source {
                assert!(setting.facts.iter().any(|s| s.contains(id)));
                assert!(
                    !setting
                        .facts
                        .iter()
                        .any(|s| s.contains("No interpretation"))
                );
            }
        }
    }
}

#[test]
fn goverlay_edits_match_the_selected_profile_and_preserve_shared_settings() {
    let mut r = clean();
    r.launch.chain.wrappers.push(Wrapper::Goverlay);
    r.launch.goverlay_profiles = gsa_advice::test_fixtures::graphics_config_example()
        .launch
        .goverlay_profiles;
    r.evidence.observations.push(Observation {
        source: "goverlay.selected_config".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("2".repeat(64)),
    });
    proton_config::record(
        &mut r.configuration.proton,
        "PROTON_LOG",
        "1",
        "goverlay.selected_config",
        Selection::Configured,
    );
    let logging = |r: &AutomaticReport| {
        advice::assess(r, false)
            .unwrap()
            .findings
            .into_iter()
            .filter_map(|f| f.action)
            .find(|a| a.target == "PROTON_LOG")
    };
    let change = logging(&r).unwrap();
    assert!(change.instruction.contains("GOverlay profile"));
    assert!(!change.instruction.contains("%command%"));
    assert!(change.rollback.unwrap().contains("PROTON_LOG=1"));
    let saved = proton_config::settings(&r)
        .into_iter()
        .find(|s| s.key == proton_config::Key::Log)
        .unwrap();
    assert!(saved.recognized && saved.request == Some(true));
    r.launch.goverlay_profiles[0].selected.tweaks_enabled = false;
    assert!(logging(&r).is_none());
    r.launch.goverlay_profiles[0].selected.tweaks_enabled = true;
    r.launch.goverlay_profiles[0].scope = collection::environment::GoverlayScope::Global;
    assert!(logging(&r).is_none());
}

#[test]
fn wined3d_also_warns_on_d3d12_games() {
    let mut r = clean();
    r.launch.facts.features.graphics_api.value = Some(gsa_core::model::GraphicsApi::D3d12);
    r.system = gsa_advice::test_fixtures::graphics_config_example().system;
    r.system.vulkan_manifest_api_versions = vec!["1.3.0".into()];
    proton_config::record(
        &mut r.configuration.proton,
        "PROTON_USE_WINED3D",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );
    assert!(actions(&r).contains(&("PROTON_USE_WINED3D".into(), Operation::RemoveDeclaration)));
}
