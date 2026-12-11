use super::*;
use crate::tests::capture;

pub fn overlap_example() -> AutomaticReport {
    use collection::environment::{Layer, Source};
    let mut report = capture();
    report.launch.chain.status = collection::ChainStatus::Supported;
    report.launch.environment_layers = vec![
        Layer {
            source: Source::SteamLaunchOptions,
            values: [
                (EnvironmentKey::Vkd3dLowLatency, SettingValue::Boolean(true)),
                (EnvironmentKey::UseWined3d, SettingValue::Boolean(false)),
            ]
            .into(),
        },
        Layer {
            source: Source::GoverlayConfig,
            values: [
                (
                    EnvironmentKey::Vkd3dLowLatency,
                    SettingValue::Boolean(false),
                ),
                (EnvironmentKey::UseWined3d, SettingValue::Boolean(false)),
            ]
            .into(),
        },
    ];
    for key in [EnvironmentKey::Vkd3dLowLatency, EnvironmentKey::UseWined3d] {
        report.launch.facts.environment.insert(
            key,
            Fact {
                value: Some(SettingValue::Boolean(false)),
                origin: Origin::LauncherConfig,
                kind: FactKind::Configured,
            },
        );
        report
            .launch
            .setting_sources
            .insert(key, "goverlay.selected_config".into());
    }
    report
}

#[test]
fn overlap_cards_distinguish_duplicates_mismatches_and_unresolved_precedence() {
    let report = overlap_example();
    let cli = crate::report_text(&report);
    assert!(cli.contains("matching values") && cli.contains("different values"));
    let view = ReportView::project(report.clone(), AttemptToken(1)).unwrap();
    assert_eq!(view.settings.len(), 2);
    let mismatch = &view.settings[0];
    assert_eq!(mismatch.state, FindingState::Overlap);
    assert_eq!(mismatch.priority, FindingPriority::Medium);
    assert!(
        mismatch
            .current
            .contains("Steam launch options: PROTON_VKD3D_LOWLATENCY=1")
            && mismatch
                .current
                .contains("GOverlay config: PROTON_VKD3D_LOWLATENCY=0")
    );
    assert_eq!(
        mismatch.suggested,
        "PROTON_VKD3D_LOWLATENCY=0 · GOverlay config"
    );
    assert_eq!(mismatch.comparison(false).0, "Configured precedence");
    assert_eq!(view.settings[1].priority, FindingPriority::Low);
    let card = mismatch.card_summary(false);
    assert_eq!(card.title, "PROTON_VKD3D_LOWLATENCY=0");
    assert_eq!(card.value.as_deref(), Some(mismatch.current.as_str()));
    let guidance = card.action.as_deref().unwrap();
    assert!(guidance.contains("edit GOverlay config") && cli.contains(guidance));
    assert!(
        view.settings[1]
            .card_summary(false)
            .action
            .unwrap()
            .starts_with("Optional cleanup:")
    );
    for case in 0..5 {
        let mut report = report.clone();
        match case {
            0 => report.launch.chain.status = collection::ChainStatus::Unsupported,
            1 => {
                report
                    .launch
                    .facts
                    .diagnostics
                    .insert(Diagnostic::WrapperEffectsUnverified);
            }
            2 => report.guard.state = GuardState::Aborted,
            3 => report.launch.facts.environment.clear(),
            _ => {
                report.launch.environment_layers[1]
                    .values
                    .insert(EnvironmentKey::Vkd3dLowLatency, SettingValue::Unknown);
            }
        }
        assert!(
            collection::environment::overlaps(&report)
                .iter()
                .find(|o| o.key == EnvironmentKey::Vkd3dLowLatency)
                .unwrap()
                .configured
                .is_none()
        );
        let view = ReportView::project(report, AttemptToken(2)).unwrap();
        let row = view
            .settings
            .iter()
            .find(|s| s.title.starts_with("Low latency"))
            .unwrap();
        assert_eq!(
            row.suggested,
            if case == 2 {
                "Retry; if it repeats, copy Assessment details."
            } else {
                "Unresolved"
            }
        );
        if case == 2 {
            assert!(row.change(false).is_none());
        }
        if case == 4 {
            assert_eq!(row.priority, FindingPriority::None);
        }
        let card = row.card_summary(false);
        assert_eq!(card.title, "PROTON_VKD3D_LOWLATENCY");
        assert!(
            card.action
                .as_ref()
                .is_none_or(|a| !a.contains("takes precedence"))
        );
    }
    let mut unresolved = launch_assignment_example();
    unresolved.launch.environment_layers = report.launch.environment_layers;
    unresolved.launch.environment_layers[1]
        .values
        .insert(EnvironmentKey::Vkd3dLowLatency, SettingValue::Boolean(true));
    let view = ReportView::project(unresolved, AttemptToken(3)).unwrap();
    let row = view
        .settings
        .iter()
        .find(|s| s.title == "Low-latency integration")
        .unwrap();
    assert_eq!(row.current, "On · declared");
    assert_eq!(row.suggested, "Check launch options");
    assert!(
        row.detail
            .facts
            .iter()
            .any(|fact| fact.contains("Saved declaration from GOverlay config: On"))
    );
}

pub fn launch_assignment_example() -> AutomaticReport {
    let mut report = capture();
    report.launch.chain.status = collection::ChainStatus::Unsupported;
    report
        .launch
        .facts
        .diagnostics
        .insert(Diagnostic::UnsupportedLaunchSyntax);
    report.configuration.tools.insert(
        "launch.misplaced.PROTON_VKD3D_LOWLATENCY".into(),
        SettingValue::Boolean(true),
    );
    report.evidence.coverage.push(collection::Gap {
        area: collection::Area::Launcher,
        source: "launch.assignment_after_wrapper".into(),
        issue: collection::CollectionIssue::UnsupportedChain,
    });
    report.assessment.settings = gsa_advice::rules::assess_settings(
        &report.launch.facts,
        &gsa_collect::catalog::Catalog::builtin().unwrap(),
    );
    report
}

#[test]
fn launch_syntax_issue_is_distinct_from_recommendation_review() {
    let mut report = launch_assignment_example();
    report.configuration.tools.insert(
        "launch.misplaced.SECRET".into(),
        SettingValue::Boolean(true),
    );
    let cli = crate::report_text(&report);
    assert!(cli.contains(collection::ASSIGNMENT_FIX));
    assert!(cli.contains("PROTON_VKD3D_LOWLATENCY=1"));
    assert!(!cli.contains("SECRET"));
    let view = ReportView::project(report.clone(), AttemptToken(1)).unwrap();
    let issue = view
        .settings
        .iter()
        .find(|s| s.state == FindingState::LaunchUnresolved)
        .unwrap();
    assert_eq!(issue.priority, FindingPriority::None);
    assert_eq!(issue.comparison(false).0, "Check");
    assert_eq!(
        issue.change(false).unwrap().targets,
        ["PROTON_VKD3D_LOWLATENCY=1"]
    );
    assert!(
        !issue.state.actionable(),
        "syntax diagnostics are not approved tuning advice"
    );
    assert!(
        view.settings
            .iter()
            .filter(|s| s.state != FindingState::LaunchUnresolved)
            .all(|s| s.state == FindingState::Unknown && s.current == "Launch options unresolved")
    );
    let facts = view
        .settings
        .iter()
        .flat_map(|s| &s.detail.facts)
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!facts.contains("unsupported value"));
    assert!(!facts.contains("SECRET"));
    assert!(facts.contains("Saved declarations below do not establish runtime use"));
    report.status = AnalysisStatus::Aborted;
    report.guard.state = GuardState::Aborted;
    assert!(!crate::report_text(&report).contains(collection::ASSIGNMENT_FIX));
    let view = ReportView::project(report, AttemptToken(2)).unwrap();
    assert!(
        view.settings
            .iter()
            .all(|s| s.state == FindingState::Withheld
                && s.change(false).is_none()
                && s.priority == FindingPriority::None)
    );
}

#[test]
fn collected_low_latency_values_and_sources_survive_draft_review() {
    for (value, source, label) in [
        (true, "goverlay.selected_config", "GOverlay selected config"),
        (false, "steam.launch_options", "Steam launch options"),
    ] {
        let mut report = capture();
        report.launch.facts.environment.insert(
            EnvironmentKey::Vkd3dLowLatency,
            Fact {
                value: Some(SettingValue::Boolean(value)),
                origin: Origin::LauncherConfig,
                kind: FactKind::Configured,
            },
        );
        report
            .launch
            .setting_sources
            .insert(EnvironmentKey::Vkd3dLowLatency, source.into());
        report.assessment.settings = gsa_advice::rules::assess_settings(
            &report.launch.facts,
            &gsa_collect::catalog::Catalog::builtin().unwrap(),
        );
        let view = ReportView::project(report, AttemptToken(1)).unwrap();
        for row in view
            .settings
            .iter()
            .filter(|s| s.title.starts_with("Low latency") || s.title == "Low-latency integration")
        {
            assert_eq!(row.current, if value { "On" } else { "Off" });
            assert_eq!(row.state, FindingState::Draft);
            assert_eq!(row.headline(false), "Advice awaiting review");
            assert!(row.detail.facts.iter().any(|f| f.contains(label)));
        }
    }
}

pub fn goverlay_profile_example() -> AutomaticReport {
    let mut report = capture();
    report.launch.chain.status = collection::ChainStatus::Supported;
    report.launch.chain.wrappers = vec![collection::Wrapper::Goverlay];
    report.launch.facts.environment.clear();
    report.launch.setting_sources.clear();
    report.assessment.settings = gsa_advice::rules::assess_settings(
        &report.launch.facts,
        &gsa_collect::catalog::Catalog::builtin().unwrap(),
    );
    report.evidence.observations = ["steam.launch_options", "goverlay.selected_config"]
        .into_iter()
        .map(|source| collection::Observation {
            source: source.into(),
            method: collection::Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some("0".repeat(64)),
        })
        .collect();
    use collection::environment::{GoverlayProfile, GoverlaySaved, GoverlayScope};
    report.launch.goverlay_profiles = vec![GoverlayProfile {
        scope: GoverlayScope::PerGame,
        selected: GoverlaySaved {
            tweaks_enabled: true,
            values: Default::default(),
            game_performance: None,
            gamemode: None,
        },
        unselected_global: Some(GoverlaySaved {
            tweaks_enabled: true,
            values: [(EnvironmentKey::Vkd3dLowLatency, SettingValue::Boolean(true))].into(),
            game_performance: None,
            gamemode: None,
        }),
    }];
    report
}

pub fn pacing_example() -> AutomaticReport {
    let mut report = capture();
    report.configuration.pacing = serde_json::from_value(serde_json::json!([
        {"source":"mango_explicit", "selection":"configured", "issue":null, "declarations":[
            {"option":"mango_fps_limit","value":{"type":"rates","value":[30.0]},"section":0,"scope":"global"},
            {"option":"mango_method","value":{"type":"choice","value":"early"},"section":0,"scope":"global"}
        ]},
        {"source":"mango_environment", "selection":"configured", "issue":null, "declarations":[
            {"option":"mango_fps_limit","value":{"type":"rates","value":[59.94,120.0,0.0]},"section":0,"scope":"global"}
        ]},
        {"source":"dxvk_explicit", "selection":"configured", "issue":null, "declarations":[
            {"option":"dxgi_max_frame_rate","value":{"type":"rates","value":[60.0]},"section":0,"scope":"global"},
            {"option":"dxgi_max_frame_rate","value":{"type":"rates","value":[90.0]},"section":1,"scope":"unknown_executable"}
        ]},
        {"source":"dxvk_environment", "selection":"configured", "issue":null, "declarations":[
            {"option":"dxvk_latency_sleep","value":{"type":"choice","value":"auto"},"section":0,"scope":"global"}
        ]},
        {"source":"vkd3d_fps_environment", "origin":"steam_launch_options", "selection":"configured", "issue":null, "declarations":[
            {"option":"vkd3d_fps_environment","value":{"type":"rates","value":[59.94]},"section":0,"scope":"global"}
        ]},
        {"source":"dxvk_fps_environment", "origin":"steam_launch_options", "selection":"configured", "issue":null, "declarations":[
            {"option":"dxvk_fps_environment","value":{"type":"rates","value":[120.0]},"section":0,"scope":"global"}
        ]}
    ])).unwrap();
    report
}

#[test]
fn pacing_cards_share_cli_values_and_keep_uncertainty_and_interruption() {
    let mut report = pacing_example();
    // Mixed captures keep old fields readable without duplicate setting cards.
    report
        .configuration
        .tools
        .insert("mangohud.fps_limit".into(), SettingValue::Integer(30));
    let text = crate::report_text(&report);
    let view = ReportView::project(report.clone(), AttemptToken(1)).unwrap();
    assert_eq!(view.settings.len(), 6);
    for row in &view.settings {
        assert!(text.contains(&row.current));
        assert!(row.preview.is_none() && row.change.is_none());
        assert_eq!(row.priority, FindingPriority::None);
        assert_eq!(row.suggested, "Not assessed");
    }
    let fps = view
        .settings
        .iter()
        .find(|s| s.title == "MangoHud · Frame-limit choices")
        .unwrap();
    assert_eq!(fps.current, "59.94 FPS / 120 FPS / Unlimited");
    assert_eq!(fps.state, FindingState::Observed);
    assert!(fps.detail.facts.iter().any(|f| f.contains("30 FPS")));
    assert!(fps.detail.facts.iter().any(|f| f.contains("C016")));
    let dxgi = view
        .settings
        .iter()
        .find(|s| s.title == "DXVK · DXGI frame limit")
        .unwrap();
    assert_eq!(dxgi.state, FindingState::Unknown);
    assert_eq!(dxgi.area, SetupArea::Graphics);
    let mut interrupted = report;
    interrupted.status = AnalysisStatus::Aborted;
    interrupted.guard.state = GuardState::Aborted;
    let view = ReportView::project(interrupted, AttemptToken(2)).unwrap();
    assert!(
        view.settings
            .iter()
            .all(|s| s.state == FindingState::Withheld
                && s.suggested == "Retry; if it repeats, copy Assessment details."
                && s.change(false).is_none())
    );
}

pub fn gamescope_example() -> AutomaticReport {
    let mut report = capture();
    report.launch.chain = serde_json::from_value(serde_json::json!({
        "status": "supported", "wrappers": ["gamescope"], "gamescope": [{
            "wrapper_index": 0, "source": "steam.launch_options", "mangoapp_requested": true,
            "limits": [
                {"kind": "foreground", "value": 120},
                {"kind": "foreground", "value": 144},
                {"kind": "refresh_divisor", "value": 59}
            ]
        }]
    }))
    .unwrap();
    report
}

#[test]
fn gamescope_cards_and_cli_keep_scope_precedence_and_uncertainty() {
    let report = gamescope_example();
    let text = crate::report_text(&report);
    assert!(text.contains("144 FPS · configured"));
    assert!(text.contains("120 -> 144"));
    assert!(text.contains("Background rate (--nested-unfocused-refresh): Not declared"));
    assert!(text.contains("59 · refresh-dependent"));
    assert!(!text.contains("59 FPS"));
    let view = ReportView::project(report, AttemptToken(1)).unwrap();
    assert_eq!(view.settings.len(), 3);
    let row = view
        .settings
        .iter()
        .find(|row| row.title.ends_with("Foreground rate"))
        .unwrap();
    assert_eq!(row.current, "144 FPS · configured");
    assert_eq!(row.state, FindingState::Observed);
    assert!(
        row.detail
            .facts
            .iter()
            .any(|fact| fact.contains("120 → 144"))
    );
    assert!(
        row.detail
            .facts
            .iter()
            .any(|fact| fact.contains("Steam launch options"))
    );
    let background = view
        .settings
        .iter()
        .find(|row| row.title.ends_with("Background rate"))
        .unwrap();
    assert_eq!(background.current, "Not declared");
    assert_eq!(background.state, FindingState::Unknown);
    assert!(
        view.settings
            .iter()
            .all(|row| row.priority == FindingPriority::None
                && row.change(true).is_none()
                && row.preview.is_none())
    );
}

#[test]
fn gamescope_nested_and_incomplete_evidence_never_becomes_advice() {
    let mut report = gamescope_example();
    let mut inner = report.launch.chain.gamescope[0].clone();
    inner.wrapper_index = 1;
    inner.source = "/private/SECRET".into();
    inner.limits.clear();
    report
        .launch
        .chain
        .wrappers
        .push(collection::Wrapper::Gamescope);
    report.launch.chain.gamescope.push(inner);
    assert!(!crate::report_text(&report).contains("SECRET"));
    let view = ReportView::project(report.clone(), AttemptToken(1)).unwrap();
    assert_eq!(view.settings.len(), 6);
    assert!(
        view.settings.iter().any(
            |row| row.title == "Gamescope 2 · Foreground rate" && row.current == "Not declared"
        )
    );
    assert!(!format!("{:?}", view.settings).contains("SECRET"));
    report.status = AnalysisStatus::Aborted;
    report.guard.state = GuardState::Aborted;
    let view = ReportView::project(report, AttemptToken(2)).unwrap();
    assert!(
        view.settings
            .iter()
            .all(|row| row.state == FindingState::Withheld
                && row.suggested == "Retry; if it repeats, copy Assessment details."
                && row.change(false).is_none())
    );
}

fn prepared_cs2() -> AutomaticReport {
    let mut report = crate::advice_cross_tests::cs2();
    report.game.key = "steam-native-730-0123456789ab".into();
    report.assessment.advice = Some(advice::assess(&report, false).unwrap());
    report
}

pub fn session_log_example() -> AutomaticReport {
    let mut report = prepared_cs2();
    report.inspection.session_log = Some(
        collection::session_log::parse(
            include_bytes!("../../../../tests/fixtures/proton-session.txt"),
            730,
            "a".repeat(64),
            Some(1_800_000_000_000),
        )
        .unwrap(),
    );
    report
}

#[test]
fn session_log_cards_are_historical_neutral_and_withheld_after_interruption() {
    let mut report = session_log_example();
    let cli = crate::report_text(&report);
    let view = ReportView::project(report.clone(), AttemptToken(30)).unwrap();
    let rows: Vec<_> = view
        .settings
        .iter()
        .filter(|s| s.detail.id.contains(":session-log:"))
        .collect();
    assert_eq!(rows.len(), 9);
    assert!(rows.iter().all(|s| s.state == FindingState::Historical
        && s.priority == FindingPriority::None
        && s.change(true).is_none()));
    assert!(
        rows.iter()
            .any(|s| s.current == "99.9% reported" && cli.contains(&s.current))
    );
    assert!(
        rows.iter()
            .any(|s| s.current == "Enable, sleep + markers accepted" && cli.contains(&s.current))
    );
    for current in ["3 graphics DLL names reported", "VKD3D mode on reported"] {
        assert!(
            rows.iter()
                .any(|s| s.current == current && cli.contains(current))
        );
    }
    assert!(
        rows.iter()
            .any(|s| s.suggested == "Pacing execution unverified")
    );
    assert!(rows.iter().all(|s| s.comparison(false).0 == "Verification"));
    report.guard.state = GuardState::Aborted;
    report.status = AnalysisStatus::Aborted;
    let view = ReportView::project(report.clone(), AttemptToken(31)).unwrap();
    assert!(
        view.settings
            .iter()
            .filter(|s| s.detail.id.contains(":session-log:"))
            .all(|s| s.state == FindingState::Withheld && s.current == "Unverified")
    );
    assert!(!crate::report_text(&report).contains("99.9% reported"));
}

#[test]
fn current_configuration_guidance_is_independent_of_optional_log_coverage() {
    let mut report = overlap_example();
    let imported = session_log_example();
    report.assessment.advice_context = imported.assessment.advice_context;
    let summaries = |r| {
        ReportView::project(r, AttemptToken(34))
            .unwrap()
            .settings
            .into_iter()
            .filter(|s| !s.is_diagnostic())
            .map(|s| {
                let c = s.card_summary(false);
                (c.title, c.value, c.action, s.priority)
            })
            .collect::<Vec<_>>()
    };
    let without_log = summaries(report.clone());
    report.inspection.session_log = imported.inspection.session_log;
    for mode in 0..3 {
        match mode {
            1 => report.inspection.session_log.as_mut().unwrap().runtime = Some(Default::default()),
            2 => report.inspection.session_log.as_mut().unwrap().runtime = None,
            _ => (),
        }
        assert_eq!(summaries(report.clone()), without_log);
        let cli = crate::report_text(&report);
        assert!(!cli.contains("Next evidence") && !cli.contains("PROTON_LOG=1"));
        assert!(!cli.contains("controlled benefit measurement"));
    }
}

#[test]
fn missing_path_messages_stay_historical_without_capture_or_measurement_tasks() {
    let mut report = session_log_example();
    let log = report.inspection.session_log.as_mut().unwrap();
    log.waitable = None;
    let swapchain = &mut log.runtime.as_mut().unwrap().swapchain;
    swapchain.mode_on_seen = false;
    swapchain.present_frame_id_seen = false;
    let view = ReportView::project(report, AttemptToken(33)).unwrap();
    let path = view
        .settings
        .iter()
        .find(|s| s.detail.id.ends_with(":session-log:pacing-path"))
        .unwrap();
    assert_eq!(path.current, "No path message observed");
    assert_eq!(path.suggested, "Path coverage unknown");
    let detail = path.detail.facts.join("\n");
    assert!(!detail.contains("Next evidence") && !detail.contains("PROTON_LOG=1"));
    assert_eq!(path.state, FindingState::Historical);
    assert_eq!(path.priority, FindingPriority::None);
    assert!(path.change(true).is_none());
    let waitable = view
        .settings
        .iter()
        .find(|s| s.detail.id.ends_with(":session-log:waitable"))
        .unwrap();
    assert_eq!(waitable.current, "No counter observed");
    assert_eq!(waitable.suggested, "Handle setup reported; use unknown");
}

#[test]
fn session_log_failure_explains_the_import_without_claiming_a_setup_problem() {
    let mut report = session_log_example();
    report.inspection.session_log = None;
    for issue in [
        collection::CollectionIssue::UnsupportedFormat,
        collection::CollectionIssue::Ambiguous,
        collection::CollectionIssue::GameMismatch,
        collection::CollectionIssue::UnexpectedLogHeader,
        collection::CollectionIssue::Changed,
        collection::CollectionIssue::TooLarge,
    ] {
        report.evidence.coverage = vec![collection::Gap {
            area: collection::Area::Game,
            source: "session_log.import".into(),
            issue,
        }];
        let cli = crate::report_text(&report);
        let view = ReportView::project(report.clone(), AttemptToken(32)).unwrap();
        let rows: Vec<_> = view
            .settings
            .iter()
            .filter(|s| s.detail.id.contains(":session-log:"))
            .collect();
        assert_eq!(rows.len(), 1);
        let row = rows[0];
        assert_eq!(row.state, FindingState::ImportFailed);
        assert_eq!(row.headline(false), "Log import failed");
        assert_eq!(row.comparison(false).0, "Next step");
        assert_eq!(row.priority, FindingPriority::None);
        assert!(!row.state.actionable() && row.change(false).is_none());
        assert!(cli.contains(&row.current) && cli.contains(&row.suggested));
    }
}

pub fn priority_examples() -> AutomaticReport {
    let mut report = prepared_cs2();
    report.configuration.tools.insert(
        "goverlay.fgmod.export.PROTON_ENABLE_WAYLAND".into(),
        SettingValue::Integer(1),
    );
    report.assessment.advice = Some(advice::assess(&report, false).unwrap());
    let manual: Report =
        serde_json::from_str(include_str!("../../../../tests/golden/manual.json")).unwrap();
    report.assessment.settings = manual.settings;
    for setting in report.assessment.settings.iter_mut().take(3) {
        setting.review_status = ReviewStatus::SourceVerified;
        setting.review = Some(Review {
            reviewer: "Synthetic reviewer".into(),
            date: "2026-11-05".into(),
            source_revisions: Default::default(),
            frame_generation_variants: vec![],
        });
    }
    report.assessment.settings[0]
        .resolution
        .as_mut()
        .unwrap()
        .outcome = ResolutionOutcome::Conflict;
    report.assessment.settings[1].recommendation = Recommendation::ReviewManualDisable;
    report.assessment.settings[1].configured.value = Some(SettingValue::Boolean(true));
    report.assessment.settings[2].recommendation = Recommendation::KeepConfigured;
    report.assessment.settings[2].configured.value = Some(SettingValue::Boolean(true));
    report
}

#[test]
fn review_priority_ranks_changes_and_cleanup_without_ranking_uncertainty() {
    let report = priority_examples();
    let view = ReportView::project(report.clone(), AttemptToken(1)).unwrap();
    let priorities: Vec<_> = view
        .settings
        .iter()
        .take(4)
        .map(|row| (row.state, row.priority))
        .collect();
    assert_eq!(
        priorities,
        vec![
            (FindingState::Conditional, FindingPriority::Medium),
            (FindingState::Conditional, FindingPriority::Low),
            (FindingState::Keep, FindingPriority::None),
            (FindingState::Conflict, FindingPriority::None),
        ]
    );
    assert!(
        view.settings
            .iter()
            .filter(|r| matches!(
                r.state,
                FindingState::Draft
                    | FindingState::Observed
                    | FindingState::Conflict
                    | FindingState::Unknown
            ))
            .all(|r| r.priority == FindingPriority::None && r.change(false).is_none())
    );
    assert!(
        view.settings
            .iter()
            .all(|r| r.priority != FindingPriority::High)
    );
    let cleanup = &view.settings[1];
    assert_eq!(cleanup.headline(false), "Remove unused Proton options");
    assert_eq!(
        cleanup.change(false).unwrap().targets,
        ["PROTON_ENABLE_WAYLAND"]
    );
    let draft = view.settings.iter().find(|r| r.preview.is_some()).unwrap();
    assert!(draft.change(true).is_some());
    assert_eq!(
        draft.priority,
        FindingPriority::None,
        "preview is never a ranked recommendation"
    );

    let mut interrupted = report;
    interrupted.status = AnalysisStatus::Aborted;
    interrupted.guard.state = GuardState::Aborted;
    let view = ReportView::project(interrupted, AttemptToken(2)).unwrap();
    assert!(
        view.settings
            .iter()
            .all(|r| r.priority == FindingPriority::None && r.change(true).is_none())
    );
}

#[test]
fn draft_preview_is_explicit_matches_cli_and_merges_the_collected_setting() {
    let report = prepared_cs2();
    let before = serde_json::to_vec(&report).unwrap();
    let cli = advice::assess(&report, true).unwrap();
    let view = ReportView::project(report, AttemptToken(1)).unwrap();
    let rows: Vec<_> = view
        .settings
        .iter()
        .filter(|s| s.title == "CS2 · Low latency")
        .collect();
    assert_eq!(rows.len(), 1);
    let row = rows[0];
    assert_eq!(row.current, "Enabled + Boost (2)");
    assert_eq!(row.comparison(false), ("Recommended", "Pending review"));
    assert_eq!(row.comparison(true), ("Proposed · draft", "Enabled (1)"));
    assert_eq!(row.state, FindingState::Draft);
    assert!(!row.state.actionable());
    let action = cli.findings[0].proposed_action.as_ref().unwrap();
    let steps = row.change(true).unwrap().steps.as_ref().unwrap();
    assert_eq!(steps.instruction, action.instruction);
    assert_eq!(steps.conditions, action.conditions);
    assert_eq!(steps.undo, action.rollback);
    assert!(row.change(false).is_none());
    let details = row.details(true).facts.join("\n");
    assert!(details.contains(&action.instruction));
    assert!(
        action
            .conditions
            .iter()
            .all(|condition| details.contains(condition))
    );
    assert!(details.contains(action.rollback.as_ref().unwrap()));
    assert!(
        !row.details(false)
            .facts
            .join("\n")
            .contains(&action.instruction)
    );
    assert_eq!(serde_json::to_vec(&view._captured).unwrap(), before);
}

#[test]
fn preview_requires_current_catalog_complete_collection_and_matching_evidence() {
    for case in 0..6 {
        let mut report = prepared_cs2();
        match case {
            0 => report.assessment.advice.as_mut().unwrap().catalog_sha256 = "old-catalog".into(),
            1 => report.assessment.advice.as_mut().unwrap().catalog_version = "old-version".into(),
            2 => report.assessment.advice.as_mut().unwrap().findings[0].rule_version += 1,
            3 => report.guard.state = GuardState::Aborted,
            4 => report.status = AnalysisStatus::Failed,
            _ => report.system.gpus.clear(),
        }
        let view = ReportView::project(report, AttemptToken(1)).unwrap();
        assert!(
            view.settings.iter().all(|s| s.preview.is_none()),
            "case {case}"
        );
    }
    let mut report = prepared_cs2();
    report.assessment.advice.as_mut().unwrap().findings[0].proposed_action =
        with_advice().assessment.advice.unwrap().findings[0]
            .proposed_action
            .clone();
    let view = ReportView::project(report, AttemptToken(1)).unwrap();
    assert!(!format!("{:?}", view.settings).contains("Unapproved proposal"));
    assert!(
        view.settings
            .iter()
            .all(|s| s.priority == FindingPriority::None)
    );
}

#[test]
fn cleanup_remains_actionable_while_upload_heap_reports_stay_context_only() {
    let mut report = prepared_cs2();
    report.configuration.tools.insert(
        "goverlay.fgmod.export.PROTON_ENABLE_WAYLAND".into(),
        SettingValue::Integer(1),
    );
    report.assessment.advice = Some(advice::assess(&report, false).unwrap());
    let action = report
        .assessment
        .advice
        .as_ref()
        .unwrap()
        .findings
        .iter()
        .find(|f| f.rule_id == "cs2.native_proton_declarations")
        .unwrap()
        .action
        .clone()
        .unwrap();
    let mut tampered = report.clone();
    let tampered_action = tampered
        .assessment
        .advice
        .as_mut()
        .unwrap()
        .findings
        .iter_mut()
        .find(|f| f.rule_id == "cs2.native_proton_declarations")
        .unwrap()
        .action
        .as_mut()
        .unwrap();
    tampered_action.instruction = "/PRIVATE-INSTALL/SECRET".into();
    tampered_action
        .conditions
        .push("/PRIVATE-CONDITION/SECRET".into());
    tampered_action.rollback = Some("/PRIVATE-UNDO/SECRET".into());
    assert!(
        !format!(
            "{:?}",
            ReportView::project(tampered, AttemptToken(2))
                .unwrap()
                .settings
        )
        .contains("/PRIVATE-")
    );
    let view = ReportView::project(report, AttemptToken(1)).unwrap();
    let row = view
        .settings
        .iter()
        .find(|s| s.title == "Native game · Proton declarations")
        .unwrap();
    assert_eq!(
        view.settings[0].detail.id, row.detail.id,
        "reviewed advice appears before drafts and observations"
    );
    assert_eq!(row.current, "1 declaration");
    assert_eq!(row.state, FindingState::Conditional);
    assert_eq!(row.priority, FindingPriority::Low);
    assert!(row.preview.is_none());
    assert_eq!(row.comparison(false), ("Recommended", "Remove declaration"));
    let steps = row.change(false).unwrap().steps.as_ref().unwrap();
    assert_eq!(steps.instruction, action.instruction);
    assert_eq!(steps.conditions, action.conditions);
    assert_eq!(steps.undo, action.rollback);
    let details = row.details(false).facts.join("\n");
    assert!(
        details.contains(&action.instruction),
        "trusted wording containing a slash must remain readable"
    );
    assert!(action.conditions.iter().all(|c| details.contains(c)));
    assert!(details.contains(action.rollback.as_ref().unwrap()));
    assert!(
        row.details(true)
            .facts
            .iter()
            .any(|s| s.contains("PROTON_ENABLE_WAYLAND"))
    );

    let mut report = gsa_advice::test_fixtures::advice_report_fixture(2183900, false);
    report.game.key = "steam-native-2183900-0123456789ab".into();
    report
        .assessment
        .advice_context
        .as_mut()
        .unwrap()
        .environment
        .insert(
            "VKD3D_CONFIG".into(),
            advice::parse(
                "VKD3D_CONFIG",
                "descriptor_heap",
                "synthetic.launch_options",
            )
            .unwrap(),
        );
    report.configuration.tools.insert(
        "goverlay.fgmod.export.PROTON_ENABLE_NVAPI".into(),
        SettingValue::Integer(1),
    );
    report.assessment.advice = Some(advice::assess(&report, false).unwrap());
    let view = ReportView::project(report, AttemptToken(1)).unwrap();
    let row = view
        .settings
        .iter()
        .find(|s| s.title == "Space Marine 2 · VKD3D context")
        .unwrap();
    assert_eq!(row.current, "descriptor_heap");
    assert_eq!(row.state, FindingState::Unknown);
    assert_eq!(row.priority, FindingPriority::None);
    assert!(row.preview.is_none() && row.change(true).is_none());
    assert!(
        row.details(true)
            .facts
            .iter()
            .any(|s| s.contains("100 to 88"))
    );
    let row = view
        .settings
        .iter()
        .find(|s| s.title == "Legacy NVAPI toggle")
        .unwrap();
    assert_eq!(row.current, "1", "include selected wrapper declarations");
    assert_eq!(row.state, FindingState::Conditional);
    assert_eq!(row.comparison(false).1, "Remove declaration");
    assert_eq!(row.priority, FindingPriority::Low);
    assert_eq!(row.change(false).unwrap().targets, ["PROTON_ENABLE_NVAPI"]);
    assert!(row.preview.is_none());
}

fn with_advice() -> AutomaticReport {
    let mut report = capture();
    report.assessment.advice = Some(advice::Report {
        catalog_version: "synthetic".into(),
        catalog_sha256: String::new(),
        preview: true,
        sources: vec![],
        findings: vec![advice::Finding {
            rule_id: "cs2.in_game_low_latency".into(),
            rule_version: 1,
            title: "Private title".into(),
            status: advice::Status::Draft,
            review: None,
            evidence_strength: EvidenceStrength::B,
            basis: vec![],
            rationale: "A synthetic reason.".into(),
            limitations: vec![],
            missing: vec![],
            sources: vec!["K001".into()],
            related_cases: vec![],
            action: None,
            proposed_action: Some(advice::Action {
                operation: advice::Operation::Set,
                target: "cs2.r_low_latency".into(),
                value: Some(advice::Value::Integer(1)),
                instruction: "Unapproved proposal".into(),
                conditions: vec![],
                rollback: None,
            }),
        }],
    });
    report
}

#[test]
fn drafts_and_interrupted_actions_never_become_recommendations() {
    let report = with_advice();
    let view = ReportView::project(report.clone(), AttemptToken(1)).unwrap();
    assert_eq!(view.settings[0].state, FindingState::Draft);
    assert_eq!(view.settings[0].suggested, "Pending review");
    assert!(!format!("{:?}", view.settings).contains("Unapproved proposal"));
    let mut interrupted = report;
    interrupted.status = AnalysisStatus::Aborted;
    interrupted.guard.state = GuardState::Aborted;
    let view = ReportView::project(interrupted, AttemptToken(2)).unwrap();
    assert_eq!(view.settings[0].state, FindingState::Withheld);
    assert_eq!(
        view.settings[0].suggested,
        "Retry; if it repeats, copy Assessment details."
    );
    assert!(view.settings[0].change(true).is_none());
}

#[test]
fn captured_prose_urls_and_tokens_cannot_expose_private_paths() {
    let mut report = with_advice();
    let finding = &mut report.assessment.advice.as_mut().unwrap().findings[0];
    finding.rationale = "/PRIVATE-INSTALL/SECRET".into();
    finding.basis.push("/home/private/account".into());
    finding.title = "/home/private/title".into();
    finding.proposed_action.as_mut().unwrap().target = "/home/private/target".into();
    let view = ReportView::project(report, AttemptToken(1)).unwrap();
    let visible = format!("{:?}", view.settings);
    assert!(!visible.contains("PRIVATE-INSTALL") && !visible.contains("/home/private"));
    assert!(visible.contains("https://www.nvidia.com"));
    assert_eq!(
        advice_value(&advice::Value::Tokens(vec!["/private/token".into()])),
        "Unknown"
    );
}

#[test]
fn approved_conditional_advice_keeps_conditions_and_undo_but_not_on_abort() {
    let mut report = with_advice();
    let finding = &mut report.assessment.advice.as_mut().unwrap().findings[0];
    finding.status = advice::Status::Conditional;
    finding.review = Some(advice::Review {
        reviewer: "Synthetic reviewer".into(),
        date: "2026-11-05".into(),
        source_revisions: Default::default(),
    });
    finding.action = finding.proposed_action.take();
    let action = finding.action.as_mut().unwrap();
    action.instruction = "Synthetic manual action".into();
    action.conditions.push("Synthetic condition".into());
    action.rollback = Some("Synthetic undo".into());
    let view = ReportView::project(report.clone(), AttemptToken(1)).unwrap();
    assert_eq!(view.settings[0].state, FindingState::Conditional);
    assert_eq!(view.settings[0].suggested, "Enabled (1)");
    let details = view.settings[0].detail.facts.join("\n");
    assert!(details.contains("Synthetic condition") && details.contains("Synthetic undo"));
    report.status = AnalysisStatus::Aborted;
    report.guard.state = GuardState::Aborted;
    let view = ReportView::project(report, AttemptToken(2)).unwrap();
    let visible = format!("{:?}", view.settings);
    assert_eq!(view.settings[0].state, FindingState::Withheld);
    assert_eq!(view.settings[0].priority, FindingPriority::None);
    assert!(view.settings[0].change(false).is_none());
    assert!(!visible.contains("Synthetic manual action") && !visible.contains("Synthetic undo"));
}

#[test]
fn multi_target_remove_declaration_displays_active_redacted_declarations() {
    use gsa_collect::collection::{
        ChainStatus, HostCapabilities, Method, Observation, RunnerCapabilities, graphics_config,
        pacing::Selection, proton_config,
    };
    use gsa_core::model::FactKind;

    let mut report = gsa_advice::test_fixtures::advice_report_fixture(999_999, false);
    report.game.key = "steam-native-999999-0123456789ab".into();
    report.launch.chain.status = ChainStatus::Supported;
    report.evidence.observations.push(Observation {
        source: "steam.launch_options".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("0".repeat(64)),
    });
    report.system.host_capabilities = Some(HostCapabilities {
        ntsync_device: true,
        ..Default::default()
    });
    report.runner.capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec!["PROTON_USE_NTSYNC".into()],
    });
    for (k, v) in [("PROTON_USE_NTSYNC", "1"), ("PROTON_NO_FSYNC", "1")] {
        proton_config::record(
            &mut report.configuration.proton,
            k,
            v,
            "steam.launch_options",
            Selection::Configured,
        );
    }
    for (k, v) in [("WINEFSYNC", "1"), ("WINEESYNC", "1")] {
        report
            .assessment
            .advice_context
            .as_mut()
            .unwrap()
            .environment
            .insert(
                k.into(),
                advice::parse(k, v, "steam.launch_options").unwrap(),
            );
    }
    graphics_config::record(
        &mut report.configuration.graphics,
        "RADV_DEBUG",
        "nocache,nodcc",
        "steam.launch_options",
        Selection::Configured,
    );
    graphics_config::record(
        &mut report.configuration.graphics,
        "DXVK_HUD",
        "full",
        "steam.launch_options",
        Selection::Configured,
    );
    report.assessment.advice = Some(advice::assess(&report, false).unwrap());

    let view = ReportView::project(report, AttemptToken(1)).unwrap();
    let ntsync_row = view
        .settings
        .iter()
        .find(|s| s.title == "Proton NTSync synchronization")
        .unwrap();
    assert_eq!(
        ntsync_row.current,
        "PROTON_NO_FSYNC=1, WINEFSYNC=1, WINEESYNC=1"
    );
    assert_eq!(ntsync_row.suggested, "Remove 3 declarations");

    let debug_row = view
        .settings
        .iter()
        .find(|s| s.title == "Leftover graphics debug flags")
        .unwrap();
    assert_eq!(debug_row.current, "RADV_DEBUG=nocache,nodcc, DXVK_HUD=full");
    assert_eq!(debug_row.suggested, "Remove 2 declarations");
}
