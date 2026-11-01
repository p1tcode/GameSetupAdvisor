use super::*;
use crate::{
    collection::*,
    guard::GuardSummary,
    model::{self, *},
    snapshots,
};
use std::collections::BTreeMap;

fn report(app: u32, native: bool) -> AutomaticReport {
    let (nvapi, sources) = crate::collection::nvapi::assess(&[], BTreeMap::new()).unwrap();
    AutomaticReport {
        schema_version: AutomaticSchemaVersion::V2,
        envelope: AutomaticEnvelope::AutomaticAssessment,
        tool: Tool::Gamesetupadvisor,
        tool_version: crate::VERSION.into(),
        status: AnalysisStatus::Partial,
        game: GameSummary {
            key: "steam-native-fixture".into(),
            title: "Fixture".into(),
            instance: "steam-native".into(),
            build: Some("100".into()),
        },
        integration: Instance {
            id: "steam-native".into(),
            launcher: Launcher::Steam,
            installation: InstallationKind::Native,
            policy: IntegrationPolicy::Auto,
            detected: true,
            format: "fixture".into(),
        },
        level1_while_running: RunningPolicy::Block,
        guard: GuardSummary {
            state: GuardState::Completed,
            reason: None,
            transitions: vec![],
            partial_insight_processes: 0,
            poll_ms: 100,
            stale_ms: 250,
            maximum_scan_ms: 1,
        },
        facts: LaunchProfile {
            runner_script: Some(ComponentIdentity {
                family: ComponentFamily::CachyosProton,
                revision: Some(crate::versions::Revision::try_from(RUNNER.to_owned()).unwrap()),
                ..Default::default()
            }),
            ..Default::default()
        },
        launch_chain: LaunchChain::default(),
        runner_selection: None,
        execution: Some(Execution {
            platform: if native {
                LaunchPlatform::NativeLinux
            } else {
                LaunchPlatform::Windows
            },
            ..Default::default()
        }),
        setting_sources: BTreeMap::new(),
        system: System::default(),
        configured_tools: BTreeMap::new(),
        game_declarations: BTreeMap::new(),
        observations: vec![],
        binaries: vec![],
        nvapi,
        coverage: vec![],
        settings: vec![],
        sources,
        knowledge_version: "0.2.1".into(),
        knowledge_sha256: crate::catalog::Catalog::builtin_hash(),
        advice_context: Some(Context {
            steam_app_id: Some(app),
            ..Default::default()
        }),
        advice: None,
    }
}
fn cs2() -> AutomaticReport {
    let mut r = report(730, true);
    for (k, v) in [
        ("vendorid", 0x10de),
        ("deviceid", 0x2c02),
        ("setting.r_low_latency", 2),
    ] {
        r.game_declarations
            .insert(format!("cs2.saved.{k}"), SettingValue::Integer(v));
    }
    r.system.gpus.push(Gpu {
        vendor: GpuVendor::Nvidia,
        pci_device: "2c02".into(),
        driver: Some("nvidia".into()),
        driver_version: None,
    });
    r
}
fn declaration(r: &mut AutomaticReport, key: &str, value: &str) {
    r.advice_context.as_mut().unwrap().environment.insert(
        key.into(),
        parse(key, value, "fixture.launch_options").unwrap(),
    );
}
// Synthetic approval exercises publication semantics; never approves catalog claims.
fn approved() -> Catalog {
    let mut c = Catalog::builtin().unwrap();
    for r in &mut c.rules {
        r.review = Some(super::Review {
            reviewer: "synthetic-fixture-only".into(),
            date: "2026-11-01".into(),
            source_revisions: c
                .sources
                .iter()
                .filter(|s| r.sources.contains(&s.id))
                .map(|s| (s.id.clone(), s.revision.clone()))
                .collect(),
        });
    }
    c.validate().unwrap();
    c
}

#[test]
fn explicit_preview_never_promotes_drafts_and_independent_unknowns_do_not_hide_candidates() {
    let mut r = cs2();
    r.facts
        .diagnostics
        .insert(Diagnostic::WrapperEffectsUnverified);
    let ordinary = assess(&r, false).unwrap();
    assert!(
        ordinary
            .findings
            .iter()
            .all(|f| f.action.is_none() && f.proposed_action.is_none())
    );
    let preview = assess(&r, true).unwrap();
    let f = &preview.findings[0];
    assert_eq!(f.status, Status::Draft);
    assert!(f.action.is_none() && f.review.is_none());
    assert_eq!(
        f.proposed_action.as_ref().unwrap().value,
        Some(super::Value::Integer(1))
    );
    assert!(super::text(&preview).contains("DRAFT ADVICE PREVIEW"));
    assert!(super::text(&preview).contains("Your saved mode is Enabled + Boost (2)"));
    assert!(!super::text(&ordinary).contains("Proposed action:"));
    let published = assess_with(&r, &approved(), false);
    assert_eq!(published.findings[0].status, Status::Conditional);
    assert!(published.findings[0].action.is_some());
}

#[test]
fn cs2_requires_identity_native_scope_saved_mode_and_matching_nvidia_device() {
    for case in 0..6 {
        let mut r = cs2();
        match case {
            0 => r.advice_context.as_mut().unwrap().steam_app_id = Some(999),
            1 => r.execution.as_mut().unwrap().platform = LaunchPlatform::Windows,
            2 => r.game_declarations.clear(),
            3 => r.system.gpus[0].pci_device = "ffff".into(),
            4 => {
                r.game_declarations
                    .insert("cs2.saved.vendorid".into(), SettingValue::Integer(0x1002));
            }
            _ => r.integration.launcher = Launcher::Manual,
        }
        let p = assess_with(&r, &approved(), true);
        assert!(
            p.findings
                .iter()
                .all(|f| f.action.is_none() && f.proposed_action.is_none()),
            "case {case}"
        );
    }
    let mut r = cs2();
    for mode in 0..=2 {
        r.game_declarations.insert(
            "cs2.saved.setting.r_low_latency".into(),
            SettingValue::Integer(mode),
        );
        let p = assess(&r, true).unwrap();
        assert_eq!(
            p.findings[0].proposed_action.as_ref().unwrap().operation,
            if mode == 1 {
                Operation::Keep
            } else {
                Operation::Trial
            }
        );
    }
}

#[test]
fn native_cleanup_uses_declaration_provenance_and_excludes_native_hdr_controls() {
    let mut r = cs2();
    for key in [
        "PROTON_ENABLE_WAYLAND",
        "PROTON_ENABLE_HDR",
        "ENABLE_HDR_WSI",
    ] {
        r.configured_tools.insert(
            format!("goverlay.fgmod.export.{key}"),
            SettingValue::Integer(1),
        );
    }
    let p = assess(&r, true).unwrap();
    let f = p
        .findings
        .iter()
        .find(|f| f.rule_id.ends_with("native_proton_declarations"))
        .unwrap();
    let action = f.proposed_action.as_ref().unwrap();
    assert_eq!(
        action.value,
        Some(super::Value::Tokens(vec![
            "PROTON_ENABLE_WAYLAND".into(),
            "PROTON_ENABLE_HDR".into()
        ]))
    );
    assert!(f.basis.iter().all(|s| s.contains("execution unverified")));
    assert!(action.conditions.iter().any(|s| s.contains("shared")));
}

#[test]
fn legacy_nvapi_claim_requires_exact_script_not_a_runner_label() {
    let mut r = report(2183900, false);
    declaration(&mut r, "PROTON_ENABLE_NVAPI", "1");
    assert!(
        assess(&r, true)
            .unwrap()
            .findings
            .iter()
            .find(|f| f.rule_id.ends_with("legacy_nvapi_toggle"))
            .unwrap()
            .proposed_action
            .is_some()
    );
    r.facts.runner_script.as_mut().unwrap().revision =
        Some(crate::versions::Revision::try_from("a".repeat(40)).unwrap());
    let p = assess_with(&r, &approved(), true);
    let f = p
        .findings
        .iter()
        .find(|f| f.rule_id.ends_with("legacy_nvapi_toggle"))
        .unwrap();
    assert_eq!(f.status, Status::NeedsEvidence);
    assert!(f.action.is_none() && f.proposed_action.is_none());
}

#[test]
fn trial_preserves_tokens_exposes_opposing_cases_and_does_not_invent_symptoms() {
    let mut r = report(2183900, false);
    r.facts.runner.family = ComponentFamily::CachyosProton;
    declaration(&mut r, "VKD3D_CONFIG", "descriptor_heap");
    let p = assess(&r, true).unwrap();
    let f = p
        .findings
        .iter()
        .find(|f| f.rule_id.ends_with("upload_heap_trial"))
        .unwrap();
    assert_eq!(f.evidence_strength, EvidenceStrength::D);
    assert_eq!(f.related_cases.len(), 3);
    assert!(
        f.related_cases
            .iter()
            .any(|c| c.outcome.contains("100 to 88"))
    );
    assert!(
        f.related_cases
            .iter()
            .flat_map(|c| &c.comparisons)
            .any(|d| d.dimension == "runner" && d.comparison == Match::Differs)
    );
    assert!(
        f.related_cases
            .iter()
            .flat_map(|c| &c.comparisons)
            .filter(|d| d.dimension == "bottleneck_or_symptom")
            .all(|d| d.comparison == Match::Unknown)
    );
    let a = f.proposed_action.as_ref().unwrap();
    assert_eq!(a.operation, Operation::Trial);
    assert_eq!(
        a.value,
        Some(super::Value::Tokens(vec![
            "descriptor_heap".into(),
            "no_upload_hvv".into()
        ]))
    );
    assert!(a.conditions.iter().any(|s| s.contains("symptom")) && a.rollback.is_some());
    declaration(&mut r, "VKD3D_CONFIG", "descriptor_heap,no_upload_hvv");
    let p = assess(&r, true).unwrap();
    assert_eq!(
        p.findings[0].proposed_action.as_ref().unwrap().value,
        Some(super::Value::Tokens(vec!["descriptor_heap".into()]))
    );
    declaration(&mut r, "VKD3D_CONFIG", "private=/home/secret");
    assert!(
        assess(&r, true).unwrap().findings[0]
            .proposed_action
            .is_none()
    );
}

#[test]
fn declaration_allowlist_discards_secrets_and_invalid_values() {
    for key in [
        "TOKEN",
        "STEAM_ACCOUNT",
        "UNKNOWN_PROTON_SETTING",
        "LD_PRELOAD",
    ] {
        assert!(parse(key, "/home/private/secret", "fixture").is_none());
    }
    for (key, value) in [
        ("PROTON_ENABLE_NVAPI", "secret"),
        ("VKD3D_CONFIG", "no_upload_hvv,/private"),
        ("VKD3D_CONFIG", "$(touch sentinel)"),
    ] {
        let d = parse(key, value, "fixture").unwrap();
        assert_eq!(d.value, super::Value::Unknown);
        assert!(!serde_json::to_string(&d).unwrap().contains(value));
    }
}

#[test]
fn case_driver_comparison_never_substitutes_another_vendors_known_driver() {
    let mut r = report(2183900, false);
    r.system.gpus = vec![
        Gpu {
            vendor: GpuVendor::Amd,
            pci_device: "13c0".into(),
            driver: Some("amdgpu".into()),
            driver_version: None,
        },
        Gpu {
            vendor: GpuVendor::Nvidia,
            pci_device: "2c02".into(),
            driver: Some("nvidia".into()),
            driver_version: Some("615.78.08".into()),
        },
    ];
    let p = assess(&r, true).unwrap();
    for case in &p.findings[0].related_cases {
        let driver = case
            .comparisons
            .iter()
            .find(|d| d.dimension == "installed_driver_for_reported_vendor")
            .unwrap();
        if case.id.ends_with("nvidia") {
            assert_eq!(driver.collected.as_deref(), Some("615.78.08"));
            assert_eq!(driver.comparison, Match::Differs);
        } else {
            assert!(driver.collected.is_none());
            assert_eq!(driver.comparison, Match::Unknown);
        }
    }
}

#[test]
fn guard_withholds_both_published_actions_and_draft_previews() {
    for state in [GuardState::Blocked, GuardState::Aborted, GuardState::Failed] {
        for app in [730, 2183900] {
            let mut r = if app == 730 {
                cs2()
            } else {
                report(app, false)
            };
            r.guard.state = state;
            for catalog in [Catalog::builtin().unwrap(), approved()] {
                let result = assess_with(&r, &catalog, true);
                assert!(!result.findings.is_empty());
                assert!(
                    result
                        .findings
                        .iter()
                        .all(|f| f.status == Status::CollectionIncomplete
                            && f.action.is_none()
                            && f.proposed_action.is_none())
                );
            }
        }
    }
}

#[test]
fn reviews_are_invalidated_when_a_referenced_source_changes() {
    let mut c = approved();
    c.sources[0].revision.push_str("-changed");
    assert!(c.validate().is_err());
}

#[test]
fn populated_advice_actions_cases_and_context_validate_against_published_schemas() {
    let automatic = jsonschema::validator_for(
        &serde_json::from_str(include_str!("../../schemas/automatic-v2.json")).unwrap(),
    )
    .unwrap();
    let snapshot_schema = jsonschema::validator_for(
        &serde_json::from_str(include_str!("../../schemas/snapshot-v1.json")).unwrap(),
    )
    .unwrap();
    let reassessment = jsonschema::validator_for(
        &serde_json::from_str(include_str!("../../schemas/reassessment-v1.json")).unwrap(),
    )
    .unwrap();
    let mut sm2 = report(2183900, false);
    declaration(&mut sm2, "VKD3D_CONFIG", "descriptor_heap");
    declaration(&mut sm2, "PROTON_ENABLE_NVAPI", "1");
    for r in [cs2(), sm2] {
        for catalog in [Catalog::builtin().unwrap(), approved()] {
            let mut r = r.clone();
            r.advice = Some(assess_with(&r, &catalog, true));
            automatic
                .validate(&serde_json::to_value(&r).unwrap())
                .unwrap();
            let key = snapshots::ComparisonKey {
                local_instance: snapshots::Id::try_from("1".repeat(64)).unwrap(),
                game: GameId::try_from(r.game.key.clone()).unwrap(),
                profile: GameId::try_from("automatic".to_owned()).unwrap(),
            };
            let snapshot = snapshots::Snapshot::new(snapshots::Capture {
                key,
                started_unix_ms: 1,
                finished_unix_ms: 2,
                report: r,
            })
            .unwrap();
            snapshot_schema
                .validate(&serde_json::to_value(&snapshot).unwrap())
                .unwrap();
            reassessment
                .validate(&serde_json::to_value(snapshots::reassess(&snapshot).unwrap()).unwrap())
                .unwrap();
        }
    }
}

#[test]
fn snapshots_keep_old_bytes_and_reassess_new_context_without_preview_or_live_reads() {
    let mut r = cs2();
    r.advice = Some(assess(&r, true).unwrap());
    let key = snapshots::ComparisonKey {
        local_instance: snapshots::Id::try_from("1".repeat(64)).unwrap(),
        game: GameId::try_from(r.game.key.clone()).unwrap(),
        profile: GameId::try_from("automatic".to_owned()).unwrap(),
    };
    let snapshot = snapshots::Snapshot::new(snapshots::Capture {
        key: key.clone(),
        started_unix_ms: 1,
        finished_unix_ms: 2,
        report: r.clone(),
    })
    .unwrap();
    let before = serde_json::to_vec(&snapshot).unwrap();
    let derived = snapshots::reassess(&snapshot).unwrap();
    assert!(
        derived
            .advice
            .as_ref()
            .unwrap()
            .findings
            .iter()
            .all(|f| f.action.is_none() && f.proposed_action.is_none())
    );
    assert_eq!(serde_json::to_vec(&snapshot).unwrap(), before);
    r.advice_context = None;
    r.advice = None;
    let old = snapshots::Snapshot::new(snapshots::Capture {
        key,
        started_unix_ms: 1,
        finished_unix_ms: 2,
        report: r,
    })
    .unwrap();
    let bytes = serde_json::to_vec(&old).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("advice"));
    let restored: snapshots::Snapshot = serde_json::from_slice(&bytes).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored.id, old.id);
    assert_eq!(serde_json::to_vec(&restored).unwrap(), bytes);
    assert!(
        snapshots::reassess(&old)
            .unwrap()
            .advice
            .unwrap()
            .findings
            .is_empty()
    );
    let diff = snapshots::compare(&old, &snapshot).unwrap();
    assert!(diff.setup_changed && diff.knowledge_changed);
    assert!(
        diff.changes
            .iter()
            .any(|c| c.area == snapshots::ChangeArea::Assessment && c.field.starts_with("advice."))
    );
    // The settings recommendation vocabulary remains separate from draft previews.
    assert!(
        derived
            .settings
            .iter()
            .all(|s| s.recommendation == model::Recommendation::InsufficientBasis)
    );
}
