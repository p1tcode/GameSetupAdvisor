use crate::{
    collection::{Area, Binary, ChainStatus, CollectionIssue, Execution, Gap, Method, Observation},
    inspection::{
        Architecture, EvidenceKind, FileIdentity, FileIssue, FileReport, PeEvidence, PeFormat,
        Unknown,
    },
    workspace::{AttemptToken, FindingPriority, FindingState, ReportView},
};
use gsa_collect::catalog::Catalog;
use gsa_collect::collection::{low_latency::*, *};
use gsa_core::model::*;

pub fn example() -> AutomaticReport {
    let mut report = crate::tests::capture();
    let catalog = Catalog::builtin().unwrap();
    let reference = &catalog.runner_artifacts[0];
    report.launch.facts = gsa_core::launch::parse("PROTON_VKD3D_LOWLATENCY=1 %command%", &[]);
    report.launch.chain.status = ChainStatus::Supported;
    report.runner.execution = Some(Execution {
        platform: LaunchPlatform::Windows,
        ..Default::default()
    });
    report.launch.setting_sources.insert(
        EnvironmentKey::Vkd3dLowLatency,
        "steam.launch_options".into(),
    );
    report.launch.facts.runner_script = Some(ComponentIdentity {
        family: ComponentFamily::CachyosProton,
        origin: Origin::RunnerMetadata,
        revision: Some(reference.runner_revision.clone()),
        ..Default::default()
    });
    report.launch.facts.bundled_low_latency = Some(ComponentIdentity {
        family: ComponentFamily::Vkd3dLowLatency,
        origin: Origin::BinaryInspection,
        revision: Some(reference.component_revision.clone()),
        ..Default::default()
    });
    report.evidence.observations.push(Observation {
        source: "runner.entry_script".into(),
        method: Method::Configuration,
        kind: FactKind::Included,
        sha256: Some(reference.script_sha256.as_str().into()),
    });
    report.inspection.binaries = reference
        .files
        .iter()
        .enumerate()
        .map(|(index, file)| Binary {
            area: Area::Runner,
            role: if file.relative.ends_with("/d3d12core.dll") {
                "low_latency_d3d12core"
            } else {
                "low_latency_d3d12"
            }
            .into(),
            result: FileReport {
                slot: index as u32 + 1,
                issue: None,
                sha256: Some(file.sha256.clone()),
                identity: Some(FileIdentity {
                    device: 1,
                    inode: index as u64 + 1,
                    size: file.size,
                    modified_seconds: 0,
                    modified_nanoseconds: 0,
                    changed_seconds: 0,
                    changed_nanoseconds: 0,
                }),
                evidence: Some(PeEvidence {
                    format: if file.architecture == Architecture::X86 {
                        PeFormat::Pe32
                    } else {
                        PeFormat::Pe32Plus
                    },
                    architecture: file.architecture,
                    kind: EvidenceKind::Included,
                    import_count: 0,
                    export_count: 0,
                    imported_libraries: Default::default(),
                    imported_symbols: Default::default(),
                    exported_symbols: Default::default(),
                    fixed_version: None,
                    configured_use: Unknown::Unknown,
                    runtime_use: Unknown::Unknown,
                    component_identity: Unknown::Unknown,
                }),
            },
        })
        .collect();
    report.assessment.settings = gsa_advice::rules::assess_settings(&report.launch.facts, &catalog);
    report
}

#[test]
fn setup_proof_is_visible_without_promoting_drafts_or_frame_generation_advice() {
    let mut report = example();
    report.launch.facts.features.saved_frame_generation_enabled = Some(Fact {
        value: Some(true),
        origin: Origin::GameConfig,
        kind: FactKind::Configured,
    });
    let original = serde_json::to_vec(&report).unwrap();
    let setup = setup(&report, EnvironmentKey::Vkd3dLowLatency).unwrap();
    assert_eq!(
        setup.summary,
        "Request recognized · matching component installed"
    );
    let text = crate::report_text(&report);
    assert!(text.contains(setup.summary));
    let view = ReportView::project(report.clone(), AttemptToken(170)).unwrap();
    assert!(view.finalizable());
    assert!(view.explanation.starts_with("Collection finished."));
    let rows: Vec<_> = view
        .settings
        .iter()
        .filter(|r| {
            r.control
                .as_ref()
                .is_some_and(|c| c.name == "PROTON_VKD3D_LOWLATENCY")
        })
        .collect();
    assert_eq!(rows.len(), 1);
    let row = rows[0];
    assert_eq!(row.state, FindingState::Draft);
    assert_eq!(row.priority, FindingPriority::None);
    assert_eq!(row.card_summary(false).title, "PROTON_VKD3D_LOWLATENCY=1");
    assert_eq!(
        row.card_summary(false).value.as_deref(),
        Some(setup.summary)
    );
    assert!(row.card_summary(false).action.is_none());
    assert!(row.detail.facts[0].starts_with("Setup check:"));
    assert_eq!(
        row.detail
            .facts
            .iter()
            .filter(|f| f.starts_with("Setup check:"))
            .count(),
        1
    );
    assert!(row.matches_search("LOWLATENCY matching component installed", false));
    assert!(
        report
            .assessment
            .settings
            .iter()
            .all(|s| s.recommendation == Recommendation::InsufficientBasis)
    );
    assert_eq!(serde_json::to_vec(&report).unwrap(), original);
}

#[test]
fn incomplete_custom_duplicate_and_metadata_only_bundles_do_not_verify() {
    for case in 0..12 {
        let mut report = example();
        match case {
            0 => report.launch.facts.runner_script = None,
            1 => report.evidence.observations.last_mut().unwrap().sha256 = Some("0".repeat(64)),
            2 => report.inspection.binaries[0].result.issue = Some(FileIssue::Changed),
            3 => {
                report.inspection.binaries.pop();
            }
            4 => report
                .inspection
                .binaries
                .push(report.inspection.binaries[0].clone()),
            5 => {
                report.inspection.binaries[0]
                    .result
                    .identity
                    .as_mut()
                    .unwrap()
                    .size += 1
            }
            6 => {
                report.inspection.binaries[0]
                    .result
                    .evidence
                    .as_mut()
                    .unwrap()
                    .architecture = Architecture::Unknown
            }
            7 => report.inspection.binaries[0].role = "d3d12_component".into(),
            8 => report.launch.facts.bundled_low_latency = None,
            9 => report.launch.facts.runner_script.as_mut().unwrap().origin = Origin::Manual,
            10 => report.evidence.coverage.push(Gap {
                area: Area::Runner,
                source: "runner.entry_script".into(),
                issue: CollectionIssue::Changed,
            }),
            _ => {
                report.inspection.binaries[0]
                    .result
                    .evidence
                    .as_mut()
                    .unwrap()
                    .format = PeFormat::Pe32Plus
            }
        }
        let summary = setup(&report, EnvironmentKey::Vkd3dLowLatency)
            .unwrap()
            .summary;
        assert!(
            !summary.contains("matching component installed"),
            "case {case}"
        );
        assert!(!summary.contains("missing") && !summary.contains("broken"));
    }
}

#[test]
fn unfinished_attempt_explains_the_missing_verification_and_recovers_on_retry() {
    use gsa_collect::guard::{GuardReason, GuardState};
    for (reason, expected) in [
        (Some(GuardReason::TargetRunning), "game detected"),
        (
            Some(GuardReason::MissingInsight),
            "process visibility incomplete",
        ),
        (Some(GuardReason::HostVisibility), "launch environment"),
        (Some(GuardReason::MonitorStale), "game monitoring timed out"),
        (
            Some(GuardReason::InvalidTarget),
            "installation not validated",
        ),
        (None, "assessment unfinished"),
    ] {
        let mut report = example();
        report.status = AnalysisStatus::Aborted;
        report.guard.state = GuardState::Aborted;
        report.guard.reason = reason;
        let original = serde_json::to_vec(&report).unwrap();
        assert!(setup(&report, EnvironmentKey::Vkd3dLowLatency).is_none());
        let view = ReportView::project(report.clone(), AttemptToken(174)).unwrap();
        let rows: Vec<_> = view
            .settings
            .iter()
            .filter(|row| {
                row.control
                    .as_ref()
                    .is_some_and(|c| c.name == "PROTON_VKD3D_LOWLATENCY")
            })
            .collect();
        assert_eq!(rows.len(), 1);
        let row = rows[0];
        for preview in [false, true] {
            let card = row.card_summary(preview);
            assert_eq!(card.title, "PROTON_VKD3D_LOWLATENCY=1");
            assert_eq!(card.status, "Assessment incomplete");
            assert!(card.value.as_ref().unwrap().contains(expected));
            assert!(card.action.is_some());
            assert_eq!(card.note, Some("Saved value · assessment unfinished"));
            assert!(row.change(preview).is_none());
            assert_eq!(row.comparison(preview).0, "Next step");
        }
        assert_eq!(row.priority, FindingPriority::None);
        assert_eq!(row.state, FindingState::Withheld);
        assert!(row.matches_search(expected, false));
        let facts = &row.detail.facts;
        assert!(facts[0].contains(expected));
        assert!(facts[0].contains("Collection guard: aborted"));
        assert_eq!(
            facts
                .iter()
                .filter(|s| s.starts_with("Setup verification unavailable:"))
                .count(),
            1
        );
        assert!(!facts.join("\n").contains("Request recognized"));
        assert!(
            view.groups[crate::SetupArea::Graphics as usize]
                .findings
                .iter()
                .all(|finding| finding.facts[0].contains(expected))
        );
        assert_eq!(serde_json::to_vec(&report).unwrap(), original);
        // A later successful capture must clear the interruption context and show proof.
        report.status = AnalysisStatus::Partial;
        let inconsistent = ReportView::project(report.clone(), AttemptToken(175)).unwrap();
        assert_eq!(inconsistent.status, "Assessment incomplete");
        assert!(!inconsistent.explanation.contains("Collection finished."));
        report.guard.state = GuardState::Completed;
        report.guard.reason = None;
        let retry = ReportView::project(report, AttemptToken(175)).unwrap();
        let row = retry
            .settings
            .iter()
            .find(|row| {
                row.control
                    .as_ref()
                    .is_some_and(|c| c.name == "PROTON_VKD3D_LOWLATENCY")
            })
            .unwrap();
        assert_eq!(
            row.card_summary(false).value.as_deref(),
            Some("Request recognized · matching component installed")
        );
        assert!(
            !row.detail
                .facts
                .join("\n")
                .contains("Setup verification unavailable:")
        );
    }
}

#[test]
fn disabled_requests_ranges_and_unresolved_launches_remain_distinct() {
    let mut report = example();
    report
        .launch
        .facts
        .environment
        .get_mut(&EnvironmentKey::Vkd3dLowLatency)
        .unwrap()
        .value = Some(SettingValue::Boolean(false));
    report.inspection.binaries.clear();
    assert_eq!(
        setup(&report, EnvironmentKey::Vkd3dLowLatency)
            .unwrap()
            .summary,
        "Override recognized · alternate component not requested"
    );
    let mut report = example();
    report.launch.facts.environment.insert(
        EnvironmentKey::LowLatencyOffset,
        Fact::manual(Some(SettingValue::Integer(150)), FactKind::Configured),
    );
    report.launch.setting_sources.insert(
        EnvironmentKey::LowLatencyOffset,
        "steam.launch_options".into(),
    );
    assert_eq!(
        setup(&report, EnvironmentKey::LowLatencyOffset)
            .unwrap()
            .summary,
        "Documented range: 0–500 µs · default: 100 µs"
    );
    for case in 0..8 {
        let mut report = example();
        match case {
            0 => report.guard.state = gsa_collect::guard::GuardState::Aborted,
            1 => {
                report
                    .launch
                    .facts
                    .diagnostics
                    .insert(Diagnostic::UnsupportedLaunchSyntax);
            }
            2 => report.launch.chain.status = ChainStatus::Unsupported,
            3 => report.runner.execution.as_mut().unwrap().platform = LaunchPlatform::NativeLinux,
            4 => report.launch.facts.environment.clear(),
            5 => {
                report
                    .launch
                    .facts
                    .environment
                    .get_mut(&EnvironmentKey::Vkd3dLowLatency)
                    .unwrap()
                    .value = Some(SettingValue::Unknown)
            }
            6 => report.launch.setting_sources.clear(),
            _ => {
                report
                    .launch
                    .facts
                    .environment
                    .get_mut(&EnvironmentKey::Vkd3dLowLatency)
                    .unwrap()
                    .kind = FactKind::HistoricallyObserved
            }
        }
        assert!(
            setup(&report, EnvironmentKey::Vkd3dLowLatency).is_none(),
            "case {case}"
        );
    }
}

#[test]
fn offset_collection_never_changes_base_prefixed_or_noncanonical_spelling() {
    for raw in ["0100", "0x64", "+100", "-0", "00", "100garbage", "PRIVATE"] {
        let report =
            gsa_core::launch::parse(&format!("VKD3D_LOW_LATENCY_OFFSET={raw} %command%"), &[]);
        assert_eq!(
            report.environment[&EnvironmentKey::LowLatencyOffset].value,
            Some(SettingValue::Unknown)
        );
        let declaration =
            gsa_advice::advice::parse("VKD3D_LOW_LATENCY_OFFSET", raw, "steam.launch_options")
                .unwrap();
        assert_eq!(declaration.value, gsa_advice::advice::Value::Unknown);
        assert!(!serde_json::to_string(&report).unwrap().contains("PRIVATE"));
    }
    for value in [-1, 0, 100, 500, 600] {
        let report =
            gsa_core::launch::parse(&format!("VKD3D_LOW_LATENCY_OFFSET={value} %command%"), &[]);
        assert_eq!(
            report.environment[&EnvironmentKey::LowLatencyOffset].value,
            Some(SettingValue::Integer(value))
        );
    }
}

pub(crate) fn space_marine_with_frame_generation() -> AutomaticReport {
    use crate::{
        advice,
        collection::environment::{Layer, Source},
    };
    let mut report = example();
    report.assessment.advice_context = Some(advice::Context {
        steam_app_id: Some(2183900),
        ..Default::default()
    });
    report.launch.facts.features.saved_frame_generation_enabled = Some(Fact {
        value: Some(true),
        origin: Origin::GameConfig,
        kind: FactKind::Configured,
    });
    report.configuration.game_declarations.insert(
        "space_marine_2.saved.frame_generation_enabled".into(),
        SettingValue::Boolean(true),
    );
    report.launch.environment_layers = vec![Layer {
        source: Source::SteamLaunchOptions,
        values: [(EnvironmentKey::Vkd3dLowLatency, SettingValue::Boolean(true))].into(),
    }];
    report.assessment.advice = Some(advice::assess(&report, false).unwrap());
    report
}

#[test]
fn frame_generation_advice_requires_matching_game_settings_component_and_edit_location() {
    use crate::{
        advice,
        collection::{
            Wrapper,
            environment::{GoverlayProfile, GoverlaySaved, GoverlayScope, Source},
        },
    };
    let id = "space_marine_2.frame_generation_pacing";
    let has_action = |r: &AutomaticReport| {
        advice::assess(r, false)
            .unwrap()
            .findings
            .into_iter()
            .find(|f| f.rule_id == id)
            .and_then(|f| f.action)
    };
    let baseline = space_marine_with_frame_generation();
    let action = has_action(&baseline).unwrap();
    assert_eq!(action.value, Some(advice::Value::Integer(0)));
    assert!(action.instruction.contains("Launch Options"));
    assert!(
        action
            .rollback
            .unwrap()
            .contains("PROTON_VKD3D_LOWLATENCY=1")
    );
    let mut goverlay = baseline.clone();
    let key = EnvironmentKey::Vkd3dLowLatency;
    goverlay.launch.chain.wrappers.push(Wrapper::Goverlay);
    goverlay.launch.environment_layers[0].source = Source::GoverlayConfig;
    goverlay
        .launch
        .setting_sources
        .insert(key, "goverlay.selected_config".into());
    goverlay.launch.goverlay_profiles = vec![GoverlayProfile {
        scope: GoverlayScope::PerGame,
        selected: GoverlaySaved {
            tweaks_enabled: true,
            values: [(key, SettingValue::Boolean(true))].into(),
            game_performance: None,
            gamemode: None,
        },
        unselected_global: None,
    }];
    assert!(
        has_action(&goverlay)
            .unwrap()
            .instruction
            .contains("bgmod.conf")
    );
    let view = ReportView::project(baseline.clone(), AttemptToken(321)).unwrap();
    let controls: Vec<_> = view
        .settings
        .iter()
        .filter(|row| {
            row.control
                .as_ref()
                .is_some_and(|c| c.name == "PROTON_VKD3D_LOWLATENCY")
        })
        .collect();
    assert_eq!(controls.len(), 1);
    assert_eq!(controls[0].state, FindingState::Conditional);
    assert!(
        controls[0]
            .control
            .as_ref()
            .unwrap()
            .recommended
            .as_ref()
            .unwrap()
            .contains("PROTON_VKD3D_LOWLATENCY=0")
    );
    for scenario in 0..10 {
        let mut report = goverlay.clone();
        match scenario {
            0 => {
                report
                    .assessment
                    .advice_context
                    .as_mut()
                    .unwrap()
                    .steam_app_id = Some(730)
            }
            1 => report.launch.facts.features.saved_frame_generation_enabled = None,
            2 => report.configuration.game_declarations.clear(),
            3 => {
                report
                    .launch
                    .facts
                    .features
                    .saved_frame_generation_enabled
                    .as_mut()
                    .unwrap()
                    .value = Some(false)
            }
            4 => {
                report.inspection.binaries.pop();
            }
            5 => report.launch.facts.runner_script = None,
            6 => report.launch.goverlay_profiles[0].scope = GoverlayScope::Global,
            7 => report
                .launch
                .environment_layers
                .push(baseline.launch.environment_layers[0].clone()),
            8 => report.guard.state = gsa_collect::guard::GuardState::Aborted,
            _ => {
                report.launch.facts.environment.get_mut(&key).unwrap().value =
                    Some(SettingValue::Boolean(false))
            }
        }
        assert!(
            has_action(&report).is_none(),
            "scenario {scenario} published an action"
        );
    }
}
