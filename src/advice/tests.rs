use super::*;
use crate::{
    collection::*,
    guard::GuardSummary,
    model::{self, *},
    snapshots,
};
use std::collections::BTreeMap;

pub(crate) fn report(app: u32, native: bool) -> AutomaticReport {
    let (nvapi, sources) = crate::collection::nvapi::assess(&[], BTreeMap::new()).unwrap();
    AutomaticReport {
        runner_components: Vec::new(),
        runner_app_defaults: None,
        runner_capabilities: None,
        anti_cheat_hints: Vec::new(),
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
            insight: None,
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
        environment_layers: Vec::new(),
        goverlay_profiles: Vec::new(),
        system: System::default(),
        pacing: Vec::new(),
        graphics_configuration: Vec::new(),
        proton_configuration: Vec::new(),
        launcher_configuration: None,
        wrapper_files: Vec::new(),
        session_log: None,
        controllers: None,
        target_fps: None,
        maximum_fps: false,
        configured_tools: BTreeMap::new(),
        cyberpunk: None,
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
pub(crate) fn cs2() -> AutomaticReport {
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
        name: None,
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
fn graphics_restoration_is_conditional_reviewable_and_never_a_measurement_request() {
    let r = crate::collection::graphics_config::tests::example();
    for preview in [false, true] {
        let result = assess(&r, preview).unwrap();
        let findings: Vec<_> = result
            .findings
            .iter()
            .filter(|f| graphics_key(&f.rule_id).is_some())
            .collect();
        assert_eq!(findings.len(), 2);
        for f in findings {
            assert_eq!(f.status, super::Status::Conditional);
            assert!(f.review.is_some() && f.proposed_action.is_none());
            let action = f.action.as_ref().unwrap();
            assert_eq!(action.operation, Operation::Set);
            assert_eq!(action.value, Some(super::Value::Boolean(false)));
            assert!(action.rollback.as_ref().unwrap().contains("=true"));
            assert!(action.conditions.len() >= 3);
            assert!(
                action
                    .conditions
                    .iter()
                    .any(|c| c.contains("Last collected assignment"))
            );
            assert!(!action.instruction.contains("measure"));
        }
    }
    // A future rule without a recorded review must still stay in preview.
    let mut unreviewed = Catalog::builtin().unwrap();
    for rule in &mut unreviewed.rules {
        if graphics_key(&rule.id).is_some() {
            rule.review = None;
        }
    }
    for preview in [false, true] {
        for f in assess_with(&r, &unreviewed, preview).findings {
            assert_eq!(f.status, super::Status::Draft);
            assert!(f.review.is_none() && f.action.is_none());
            assert_eq!(f.proposed_action.is_some(), preview);
        }
    }
}

#[test]
fn graphics_restoration_withholds_for_unknown_scope_shared_profiles_and_interruptions() {
    use crate::collection::{
        graphics_config::Key,
        pacing::{Origin as InputOrigin, Selection},
    };
    for mode in 0..12 {
        let mut r = crate::collection::graphics_config::tests::example();
        r.graphics_configuration.retain(|d| d.key == Key::Software);
        match mode {
            0 => r.system.gpus.clear(),
            1 => r.launch_chain.status = ChainStatus::Unsupported,
            2 => r.graphics_configuration[0].origin = Some(InputOrigin::HeroicGlobal),
            3 => r.graphics_configuration[0].selection = Selection::Candidate,
            4 => r.guard.state = GuardState::Aborted,
            5 => r.graphics_configuration[0].value = None,
            6 => r.graphics_configuration[0].selection = Selection::Disabled,
            7 => {
                r.graphics_configuration[0].origin = Some(InputOrigin::GoverlayConfig);
                r.goverlay_profiles[0].scope =
                    crate::collection::environment::GoverlayScope::Global;
            }
            8 => {
                r.graphics_configuration[0].origin = Some(InputOrigin::GoverlayConfig);
                r.goverlay_profiles.clear();
            }
            9 => r.system.gpus[0].driver = Some("nvidia".into()),
            10 => {
                r.graphics_configuration[0].origin = Some(InputOrigin::GoverlayConfig);
                r.goverlay_profiles[0].selected.tweaks_enabled = false;
            }
            _ => {
                r.graphics_configuration[0].origin = Some(InputOrigin::GoverlayConfig);
                r.goverlay_profiles.push(r.goverlay_profiles[0].clone());
            }
        }
        for preview in [false, true] {
            for f in assess_with(&r, &approved(), preview).findings {
                assert!(
                    f.action.is_none() && f.proposed_action.is_none(),
                    "mode {mode}"
                );
            }
        }
    }
    let mut r = crate::collection::graphics_config::tests::example();
    for d in &mut r.graphics_configuration {
        if matches!(d.key, Key::Software | Key::MesaCache) {
            d.value = Some("false".into());
        }
    }
    assert!(
        assess(&r, true)
            .unwrap()
            .findings
            .iter()
            .all(|f| graphics_key(&f.rule_id).is_none())
    );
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
                Operation::Set
            }
        );
    }
}

#[test]
fn builtin_publishes_only_the_reviewed_checks() {
    let catalog = Catalog::builtin().unwrap();
    let reviewed: Vec<_> = catalog
        .rules
        .iter()
        .filter(|r| r.review.is_some())
        .map(|r| r.id.as_str())
        .collect();
    assert_eq!(
        reviewed,
        [
            "cpu.gamemode_ananicy_priority",
            "cpu.gamemode_power_profile",
            "cpu.gamemode_falcond",
            "graphics.stale_dri_prime",
            "graphics.stale_mesa_device",
            "graphics.mesa_shader_cache",
            "graphics.vkd3d_shader_cache",
            "graphics.mesa_software_rendering",
            "cs2.native_proton_declarations",
            "cachyos.legacy_nvapi_toggle",
            "graphics.wined3d_low_latency",
            "graphics.vulkan_driver_filter",
            "space_marine_2.frame_generation_pacing",
            "proton.renderer_default",
            "proton.fsync_default",
            "proton.session_logging",
            "cyberpunk.frame_generation_gpu",
            "steam.wrapper_argument",
            "steam.gamescope_overlay",
            "graphics.vkd3d_descriptor_heap",
            "proton.ntsync",
            "proton.wayland",
            "proton.hdr_prerequisites",
            "proton.dlss_upgrade",
            "proton.fsr4_upgrade",
            "proton.xess_upgrade",
            "proton.local_shader_cache",
            "proton.wow64_and_laa",
            "proton.pipewire",
            "proton.unsupported_flag",
            "graphics.nvidia_shader_cache",
            "graphics.obsolete_dxvk",
            "cpu.power_wrapper",
            "proton.dxvk_d3d8",
            "proton.nvapi_policy",
            "proton.optiscaler_anticheat",
            "proton.sdl_alias",
            "graphics.shader_cache_size",
            "graphics.leftover_debug_flags",
            "graphics.amd_vulkan_icd",
            "graphics.nvidia_shader_cache_retention",
        ]
    );
    let mut native = cs2();
    declaration(&mut native, "PROTON_ENABLE_WAYLAND", "1");
    let mut windows = report(2183900, false);
    declaration(&mut windows, "PROTON_ENABLE_NVAPI", "1");
    declaration(&mut windows, "VKD3D_CONFIG", "descriptor_heap");
    for r in [
        native,
        windows,
        crate::collection::graphics_config::tests::example(),
    ] {
        for preview in [false, true] {
            let result = assess(&r, preview).unwrap();
            assert_eq!(result.findings.len(), 2);
            for f in &result.findings {
                if reviewed.contains(&f.rule_id.as_str()) {
                    assert_eq!(f.status, Status::Conditional);
                    assert!(f.review.is_some() && f.proposed_action.is_none());
                    let action = f.action.as_ref().unwrap();
                    assert_eq!(
                        action.operation,
                        if graphics_key(&f.rule_id).is_some() {
                            Operation::Set
                        } else {
                            Operation::RemoveDeclaration
                        }
                    );
                    assert!(!action.conditions.is_empty() && action.rollback.is_some());
                } else if f.rule_id == "sm2.upload_heap_trial" {
                    assert_eq!(f.status, Status::NeedsEvidence);
                    assert!(f.review.is_none() && f.action.is_none());
                    assert!(f.proposed_action.is_none());
                } else {
                    assert_eq!(f.status, Status::Draft);
                    assert!(f.review.is_none() && f.action.is_none());
                    assert_eq!(f.proposed_action.is_some(), preview);
                }
            }
            let rendered = super::text(&result);
            assert!(
                rendered.contains("Action: ")
                    && rendered.contains("Condition: ")
                    && rendered.contains("Undo: ")
            );
            assert_eq!(
                rendered.contains("Proposed action: "),
                result.findings.iter().any(|f| f.proposed_action.is_some())
            );
        }
    }
    for source in ["K003", "K007"] {
        let mut changed = Catalog::builtin().unwrap();
        changed
            .sources
            .iter_mut()
            .find(|s| s.id == source)
            .unwrap()
            .revision
            .push_str("-changed");
        assert!(changed.validate().is_err());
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
    let p = assess(&r, false).unwrap();
    let f = p
        .findings
        .iter()
        .find(|f| f.rule_id.ends_with("native_proton_declarations"))
        .unwrap();
    assert_eq!(f.status, Status::Conditional);
    assert!(f.review.is_some() && f.proposed_action.is_none());
    let action = f.action.as_ref().unwrap();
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
        assess(&r, false)
            .unwrap()
            .findings
            .iter()
            .find(|f| f.rule_id.ends_with("legacy_nvapi_toggle"))
            .unwrap()
            .action
            .is_some()
    );
    r.facts.runner_script.as_mut().unwrap().revision =
        Some(crate::versions::Revision::try_from("a".repeat(40)).unwrap());
    let p = assess(&r, false).unwrap();
    let f = p
        .findings
        .iter()
        .find(|f| f.rule_id.ends_with("legacy_nvapi_toggle"))
        .unwrap();
    assert_eq!(f.status, Status::NeedsEvidence);
    assert!(f.action.is_none() && f.proposed_action.is_none());
}

#[test]
fn old_upload_heap_reports_never_propose_trials_or_invent_applicability() {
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
    assert_eq!(f.status, Status::NeedsEvidence);
    assert!(f.action.is_none() && f.proposed_action.is_none());
    for value in [
        "descriptor_heap",
        "descriptor_heap,no_upload_hvv",
        "private=/home/secret",
    ] {
        declaration(&mut r, "VKD3D_CONFIG", value);
        for preview in [false, true] {
            // Even review cannot substitute for applicable setup evidence.
            for catalog in [Catalog::builtin().unwrap(), approved()] {
                let result = assess_with(&r, &catalog, preview);
                let finding = result
                    .findings
                    .iter()
                    .find(|f| f.rule_id.ends_with("upload_heap_trial"))
                    .unwrap();
                assert!(finding.action.is_none() && finding.proposed_action.is_none());
                assert_eq!(finding.status, Status::NeedsEvidence);
            }
        }
    }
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
            name: None,
            driver: Some("amdgpu".into()),
            driver_version: None,
        },
        Gpu {
            vendor: GpuVendor::Nvidia,
            pci_device: "2c02".into(),
            name: None,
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
            declaration(&mut r, "PROTON_ENABLE_NVAPI", "1");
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

#[test]
fn vkd3d_descriptor_heap_evaluates_game_pe_driver_runner_defaults_and_launchers() {
    use crate::{
        collection::{
            Area, Binary, ChainStatus, Launcher, Method, Observation, RunnerAppDefaults,
            graphics::{Checkout, Component, Metadata, Tag},
            graphics_config::{self, Key},
            launcher_config::{EnvironmentOrder, LauncherConfiguration},
            pacing::Selection,
            vulkan_probe::{VulkanDevice, VulkanDriverId, VulkanExtension},
        },
        inspection::{
            Architecture, EvidenceKind, FileReport, Library, PeEvidence, PeFormat, Symbol, Unknown,
        },
        model::{FactKind, GpuVendor},
        versions::Revision,
    };
    use std::collections::BTreeSet;

    let make_pe = |libs: &[Library], syms: &[Symbol]| Binary {
        area: Area::Game,
        role: "executable".into(),
        result: FileReport {
            slot: 1,
            identity: None,
            sha256: None,
            evidence: Some(PeEvidence {
                format: PeFormat::Pe32Plus,
                architecture: Architecture::X86_64,
                kind: EvidenceKind::Included,
                import_count: 1,
                export_count: 0,
                imported_libraries: libs.iter().copied().collect::<BTreeSet<_>>(),
                imported_symbols: syms.iter().copied().collect::<BTreeSet<_>>(),
                exported_symbols: BTreeSet::new(),
                fixed_version: None,
                configured_use: Unknown::Unknown,
                runtime_use: Unknown::Unknown,
                component_identity: Unknown::Unknown,
            }),
            issue: None,
        },
    };
    let make_vk = |vendor, pci: &str, driver_id, has_heap: bool| VulkanDevice {
        vendor,
        pci_device: pci.into(),
        api_version: "1.4.357".into(),
        driver_id,
        driver_version: Some("620.73.4.0".into()),
        extensions: if has_heap {
            vec![VulkanExtension::ExtDescriptorHeap]
        } else {
            Vec::new()
        },
    };
    let make_vkd3d_meta = |major, minor, commits| Metadata {
        component: Component::Vkd3dProton,
        revision: Revision::try_from("a".repeat(40)).unwrap(),
        tag: Some(Tag {
            major,
            minor,
            patch: None,
            commits_after_tag: commits,
        }),
        checkout: Checkout::Recorded,
    };
    let find_rule = |r: &AutomaticReport| {
        assess(r, false)
            .unwrap()
            .findings
            .into_iter()
            .find(|f| f.rule_id == "graphics.vkd3d_descriptor_heap")
    };

    // 1. Unfamiliar Steam game with PE D3D12 imports + vkd3d 3.1 + VK_EXT_descriptor_heap -> Conditional Set
    let mut r = report(999_999, false);
    r.launch_chain.status = ChainStatus::Supported;
    r.observations.push(Observation {
        source: "steam.launch_options".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("0".repeat(64)),
    });
    r.binaries = vec![make_pe(
        &[Library::D3d12, Library::D3d11],
        &[Symbol::D3d12CreateDevice],
    )];
    r.runner_components = vec![make_vkd3d_meta(3, 1, None)];
    r.system.vulkan_devices = vec![
        make_vk(
            GpuVendor::Nvidia,
            "2c02",
            VulkanDriverId::NvidiaProprietary,
            true,
        ),
        make_vk(GpuVendor::Amd, "13c0", VulkanDriverId::MesaRadv, true),
    ];
    let f = find_rule(&r).unwrap();
    assert_eq!(f.status, Status::Conditional);
    let act = f.action.as_ref().unwrap();
    assert_eq!(act.operation, Operation::Set);
    assert_eq!(
        act.value,
        Some(Value::Tokens(vec!["descriptor_heap".into()]))
    );
    assert!(act.instruction.contains("Steam Properties"));
    assert!(act.conditions.iter().any(|c| c.contains("DirectX 12 mode")));
    assert!(act.rollback.is_some());

    // 2. Preserves sibling VKD3D_CONFIG tokens when recommending descriptor_heap
    graphics_config::record(
        &mut r.graphics_configuration,
        "VKD3D_CONFIG",
        "dxr",
        "steam.launch_options",
        Selection::Configured,
    );
    let f = find_rule(&r).unwrap();
    assert_eq!(
        f.action.as_ref().unwrap().value,
        Some(Value::Tokens(vec!["descriptor_heap".into(), "dxr".into()]))
    );

    // 3. Already set -> green Keep
    r.graphics_configuration.clear();
    graphics_config::record(
        &mut r.graphics_configuration,
        "VKD3D_CONFIG",
        "descriptor_heap",
        "steam.launch_options",
        Selection::Configured,
    );
    let f = find_rule(&r).unwrap();
    assert_eq!(f.status, Status::Recommended);
    assert_eq!(f.action.as_ref().unwrap().operation, Operation::Keep);

    // 4. Runner built-in default already sets descriptor_heap -> optional cleanup when user also sets it
    r.runner_app_defaults = Some(RunnerAppDefaults {
        source: "runner.protonfixes".into(),
        vkd3d_config_tokens: vec!["descriptor_heap".into()],
    });
    let f = find_rule(&r).unwrap();
    assert_eq!(f.status, Status::Conditional);
    assert_eq!(
        f.action.as_ref().unwrap().operation,
        Operation::RemoveDeclaration
    );
    r.runner_app_defaults = None;

    // 5. Unsupported Vulkan driver with descriptor_heap set -> conditional RemoveDeclaration
    r.system.vulkan_devices = vec![make_vk(
        GpuVendor::Nvidia,
        "2c02",
        VulkanDriverId::NvidiaProprietary,
        false,
    )];
    let f = find_rule(&r).unwrap();
    assert_eq!(f.status, Status::Conditional);
    assert_eq!(
        f.action.as_ref().unwrap().operation,
        Operation::RemoveDeclaration
    );

    // 6. Older VKD3D-Proton (v2.14) with descriptor_heap set -> conditional RemoveDeclaration
    r.system.vulkan_devices = vec![make_vk(
        GpuVendor::Nvidia,
        "2c02",
        VulkanDriverId::NvidiaProprietary,
        true,
    )];
    r.runner_components = vec![make_vkd3d_meta(2, 14, None)];
    let f = find_rule(&r).unwrap();
    assert_eq!(f.status, Status::Conditional);
    assert_eq!(
        f.action.as_ref().unwrap().operation,
        Operation::RemoveDeclaration
    );

    // 7. Confirmed non-D3D12 (D3D11-only PE, complete search) with descriptor_heap set -> cleanup
    r.runner_components = vec![make_vkd3d_meta(3, 1, None)];
    r.binaries = vec![make_pe(&[Library::D3d11], &[Symbol::D3d11CreateDevice])];
    let f = find_rule(&r).unwrap();
    assert_eq!(f.status, Status::Conditional);
    assert_eq!(
        f.action.as_ref().unwrap().operation,
        Operation::RemoveDeclaration
    );

    // 8. Multi-GPU disagreement without selector -> NeedsEvidence
    r.binaries = vec![make_pe(&[Library::D3d12], &[Symbol::D3d12CreateDevice])];
    r.graphics_configuration.clear();
    r.system.vulkan_devices = vec![
        make_vk(
            GpuVendor::Nvidia,
            "2c02",
            VulkanDriverId::NvidiaProprietary,
            true,
        ),
        make_vk(GpuVendor::Amd, "13c0", VulkanDriverId::MesaRadv, false),
    ];
    let f = find_rule(&r).unwrap();
    assert_eq!(f.status, Status::NeedsEvidence);
    assert!(f.action.is_none());
    assert!(f.missing.iter().any(|m| m.contains("1 of 2")));

    // 9. Heroic multi-launcher advice unlocks when per-game config order is resolved
    r.integration.launcher = Launcher::Heroic;
    r.advice_context.as_mut().unwrap().steam_app_id = None;
    r.launch_chain.status = ChainStatus::NotCollected;
    r.launcher_configuration = Some(LauncherConfiguration {
        wine: None,
        environment_order: EnvironmentOrder::HeroicGameList,
        complete: true,
        launch_unresolved: false,
        controls: Vec::new(),
    });
    r.system.vulkan_devices = vec![make_vk(
        GpuVendor::Nvidia,
        "2c02",
        VulkanDriverId::NvidiaProprietary,
        true,
    )];
    let f = find_rule(&r).unwrap();
    assert_eq!(f.status, Status::Conditional);
    assert!(f.action.as_ref().unwrap().instruction.contains("Heroic"));
    assert_eq!(
        f.action.as_ref().unwrap().value,
        Some(Value::Tokens(vec!["descriptor_heap".into()]))
    );

    // 10. Faugus blocks per-game edit when global envar.json sets VKD3D_CONFIG
    r.integration.launcher = Launcher::Faugus;
    r.launcher_configuration.as_mut().unwrap().environment_order =
        EnvironmentOrder::FaugusGlobalLast;
    graphics_config::record(
        &mut r.graphics_configuration,
        "VKD3D_CONFIG",
        "no_upload_hvv",
        "faugus.environment",
        Selection::Configured,
    );
    let f = find_rule(&r).unwrap();
    assert_eq!(f.status, Status::NeedsEvidence);
    assert!(f.action.is_none());
    let _ = Key::Vkd3dConfig;
}

#[test]
fn proactive_rules_cover_ntsync_wayland_upscalers_anticheat_dead_flags_dxvk_and_distros() {
    use crate::{
        collection::{
            AntiCheatHint, Area, Binary, ChainStatus, DistroFamily, Gpu, HostCapabilities, Method,
            Observation, RunnerCapabilities, Wrapper,
            graphics::{Checkout, Component, Metadata, Tag},
            graphics_config,
            pacing::Selection,
            proton_config,
        },
        inspection::{Architecture, EvidenceKind, FileReport, PeEvidence, PeFormat, Unknown},
        model::{FactKind, GpuVendor},
        versions::Revision,
    };
    use std::collections::BTreeSet;

    let mut r = report(999_999, false);
    r.launch_chain.status = ChainStatus::Supported;
    r.observations.push(Observation {
        source: "steam.launch_options".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("0".repeat(64)),
    });
    r.system.session = Some("wayland".into());
    r.system.gpus = vec![Gpu {
        vendor: GpuVendor::Nvidia,
        pci_device: "2c02".into(),
        name: None,
        driver: Some("nvidia".into()),
        driver_version: Some("620.73.04".into()),
    }];
    r.system.host_capabilities = Some(HostCapabilities {
        distro: Some(DistroFamily::Cachyos),
        ntsync_device: true,
        sched_ext_active: true,
        pipewire_present: true,
        game_performance_installed: true,
        gamemoderun_installed: false,
        mangohud_installed: true,
        gamescope_installed: true,
    });
    r.runner_capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec![
            "PROTON_USE_NTSYNC".into(),
            "PROTON_ENABLE_WAYLAND".into(),
            "PROTON_DLSS_UPGRADE".into(),
            "PROTON_LOCAL_SHADER_CACHE".into(),
            "PROTON_USE_PIPEWIRE".into(),
            "PROTON_USE_WOW64".into(),
        ],
    });
    r.binaries = vec![
        Binary {
            area: Area::Game,
            role: "executable".into(),
            result: FileReport {
                slot: 1,
                identity: None,
                sha256: None,
                evidence: Some(PeEvidence {
                    format: PeFormat::Pe32,
                    architecture: Architecture::X86,
                    kind: EvidenceKind::Included,
                    import_count: 1,
                    export_count: 0,
                    imported_libraries: BTreeSet::new(),
                    imported_symbols: BTreeSet::new(),
                    exported_symbols: BTreeSet::new(),
                    fixed_version: None,
                    configured_use: Unknown::Unknown,
                    runtime_use: Unknown::Unknown,
                    component_identity: Unknown::Unknown,
                }),
                issue: None,
            },
        },
        Binary {
            area: Area::Game,
            role: "dlss_component".into(),
            result: FileReport {
                slot: 2,
                identity: None,
                sha256: None,
                evidence: None,
                issue: None,
            },
        },
    ];

    let assessed = assess(&r, false).unwrap();
    let has_set = |rule_id: &str, target: &str| {
        assessed.findings.iter().any(|f| {
            f.rule_id == rule_id
                && f.action
                    .as_ref()
                    .is_some_and(|a| a.operation == Operation::Set && a.target == target)
        })
    };
    assert!(has_set("proton.ntsync", "PROTON_USE_NTSYNC"));
    assert!(has_set("proton.wayland", "PROTON_ENABLE_WAYLAND"));
    assert!(has_set("proton.dlss_upgrade", "PROTON_DLSS_UPGRADE"));
    assert!(has_set(
        "proton.local_shader_cache",
        "PROTON_LOCAL_SHADER_CACHE"
    ));
    assert!(has_set("proton.pipewire", "PROTON_USE_PIPEWIRE"));
    assert!(has_set("proton.wow64_and_laa", "PROTON_USE_WOW64"));
    assert!(has_set(
        "graphics.nvidia_shader_cache",
        "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP"
    ));
    assert!(has_set("cpu.power_wrapper", "game-performance"));

    // Anti-cheat suppresses proactive DLSS upgrade and warns if user set it
    r.anti_cheat_hints = vec![AntiCheatHint::EasyAntiCheat];
    let assessed = assess(&r, false).unwrap();
    assert!(
        !assessed
            .findings
            .iter()
            .any(|f| f.rule_id == "proton.dlss_upgrade")
    );
    proton_config::record(
        &mut r.proton_configuration,
        "PROTON_DLSS_UPGRADE",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );
    let assessed = assess(&r, false).unwrap();
    assert!(assessed.findings.iter().any(|f| {
        f.rule_id == "proton.dlss_upgrade"
            && f.action
                .as_ref()
                .is_some_and(|a| a.operation == Operation::RemoveDeclaration)
    }));

    // Unsupported Proton flag (PROTON_FSR4_UPGRADE absent from scanned script) -> flagged
    proton_config::record(
        &mut r.proton_configuration,
        "PROTON_FSR4_UPGRADE",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );
    let assessed = assess(&r, false).unwrap();
    assert!(assessed.findings.iter().any(|f| {
        f.rule_id == "proton.unsupported_flag"
            && f.action.as_ref().is_some_and(|a| {
                a.operation == Operation::RemoveDeclaration && a.target == "PROTON_FSR4_UPGRADE"
            })
    }));

    // DXVK 3.0 + DXVK_FRAME_RATE -> flagged as obsolete
    r.runner_components = vec![Metadata {
        component: Component::Dxvk,
        revision: Revision::try_from("b".repeat(40)).unwrap(),
        tag: Some(Tag {
            major: 3,
            minor: 0,
            patch: None,
            commits_after_tag: None,
        }),
        checkout: Checkout::Recorded,
    }];
    declaration(&mut r, "DXVK_FRAME_RATE", "120");
    let assessed = assess(&r, false).unwrap();
    assert!(assessed.findings.iter().any(|f| {
        f.rule_id == "graphics.obsolete_dxvk"
            && f.action.as_ref().is_some_and(|a| {
                a.operation == Operation::RemoveDeclaration && a.target == "DXVK_FRAME_RATE"
            })
    }));

    // Bazzite + gamemoderun -> warns to remove gamemoderun
    r.system.host_capabilities.as_mut().unwrap().distro = Some(DistroFamily::Bazzite);
    r.launch_chain.wrappers.push(Wrapper::Gamemode);
    let assessed = assess(&r, false).unwrap();
    assert!(assessed.findings.iter().any(|f| {
        f.rule_id == "cpu.power_wrapper"
            && f.action.as_ref().is_some_and(|a| {
                a.operation == Operation::RemoveDeclaration && a.target == "gamemoderun"
            })
    }));

    // Unused RADV_PERFTEST on NVIDIA-only host -> flagged
    graphics_config::record(
        &mut r.graphics_configuration,
        "RADV_PERFTEST",
        "gpl",
        "steam.launch_options",
        Selection::Configured,
    );
    let assessed = assess(&r, false).unwrap();
    assert!(assessed.findings.iter().any(|f| {
        f.rule_id == "graphics.nvidia_shader_cache"
            && f.action.as_ref().is_some_and(|a| {
                a.operation == Operation::RemoveDeclaration && a.target == "RADV_PERFTEST"
            })
    }));
}

#[test]
fn m1_expanded_proactive_rules_flatpak_hybrid_gpu_and_redaction_invariants() {
    use crate::{
        collection::{
            AntiCheatHint, Area, Binary, ChainStatus, DistroFamily, Gpu, HostCapabilities,
            InstallationKind, Launcher, Method, Observation, RunnerCapabilities, Wrapper,
            graphics_config,
            launcher_config::{
                ControlSource, EnvironmentOrder, LauncherConfiguration, LauncherControl,
                SavedControl,
            },
            pacing::Selection,
            proton_config,
            vulkan_probe::{VulkanDevice, VulkanDriverId},
        },
        inspection::{
            Architecture, EvidenceKind, FileReport, Library, PeEvidence, PeFormat, Unknown,
        },
        model::{FactKind, GpuVendor},
        workspace::{AttemptToken, FindingPriority, ReportView},
    };
    use std::collections::BTreeSet;

    let make_exe = |format: PeFormat, libs: &[Library]| Binary {
        area: Area::Game,
        role: "executable".into(),
        result: FileReport {
            slot: 1,
            identity: None,
            sha256: None,
            evidence: Some(PeEvidence {
                format,
                architecture: if format == PeFormat::Pe32 {
                    Architecture::X86
                } else {
                    Architecture::X86_64
                },
                kind: EvidenceKind::Included,
                import_count: libs.len() as u32,
                export_count: 0,
                imported_libraries: libs.iter().copied().collect::<BTreeSet<_>>(),
                imported_symbols: BTreeSet::new(),
                exported_symbols: BTreeSet::new(),
                fixed_version: None,
                configured_use: Unknown::Unknown,
                runtime_use: Unknown::Unknown,
                component_identity: Unknown::Unknown,
            }),
            issue: None,
        },
    };

    let mut base = report(999_999, false);
    base.launch_chain.status = ChainStatus::Supported;
    base.observations.push(Observation {
        source: "steam.launch_options".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("0".repeat(64)),
    });
    base.system.session = Some("wayland".into());
    base.system.host_capabilities = Some(HostCapabilities {
        distro: Some(DistroFamily::Arch),
        ntsync_device: true,
        sched_ext_active: false,
        pipewire_present: true,
        game_performance_installed: false,
        gamemoderun_installed: true,
        mangohud_installed: true,
        gamescope_installed: true,
    });

    // 1. D3D8 import -> PROTON_DXVK_D3D8=1, Proton 11+ PROTON_NO_NTSYNC -> Keep,
    //    Mesa host -> MESA_SHADER_CACHE_MAX_SIZE=12G, hybrid GPU FSR4 -> NeedsEvidence -> Conditional
    let mut r1 = base.clone();
    r1.runner_capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec![
            "PROTON_DXVK_D3D8".into(),
            "PROTON_NO_NTSYNC".into(),
            "PROTON_FSR4_UPGRADE".into(),
            "PROTON_FSR4_RDNA3_UPGRADE".into(),
        ],
    });
    r1.system.gpus = vec![
        Gpu {
            vendor: GpuVendor::Intel,
            pci_device: "a780".into(),
            name: None,
            driver: Some("i915".into()),
            driver_version: None,
        },
        Gpu {
            vendor: GpuVendor::Amd,
            pci_device: "744c".into(),
            name: None,
            driver: Some("amdgpu".into()),
            driver_version: None,
        },
    ];
    r1.system.vulkan_devices = vec![
        VulkanDevice {
            vendor: GpuVendor::Intel,
            pci_device: "a780".into(),
            api_version: "1.4.357".into(),
            driver_id: VulkanDriverId::MesaAnv,
            driver_version: Some("25.0.0".into()),
            extensions: Vec::new(),
        },
        VulkanDevice {
            vendor: GpuVendor::Amd,
            pci_device: "744c".into(),
            api_version: "1.4.357".into(),
            driver_id: VulkanDriverId::MesaRadv,
            driver_version: Some("25.0.0".into()),
            extensions: Vec::new(),
        },
    ];
    r1.binaries = vec![
        make_exe(PeFormat::Pe32, &[Library::D3d8]),
        Binary {
            area: Area::Game,
            role: "fsr_component".into(),
            result: FileReport {
                slot: 2,
                identity: None,
                sha256: None,
                evidence: None,
                issue: None,
            },
        },
    ];

    let assessed = assess(&r1, false).unwrap();
    let d3d8 = assessed
        .findings
        .iter()
        .find(|f| f.rule_id == "proton.dxvk_d3d8")
        .unwrap();
    assert_eq!(d3d8.action.as_ref().unwrap().operation, Operation::Set);
    assert!(d3d8.action.as_ref().unwrap().rollback.is_some());
    assert_eq!(
        assessed
            .findings
            .iter()
            .find(|f| f.rule_id == "proton.ntsync")
            .unwrap()
            .action
            .as_ref()
            .unwrap()
            .target,
        "PROTON_NO_NTSYNC"
    );
    let cache = assessed
        .findings
        .iter()
        .find(|f| f.rule_id == "graphics.shader_cache_size")
        .unwrap();
    assert_eq!(
        cache.action.as_ref().unwrap().value,
        Some(Value::Tokens(vec!["12G".into()]))
    );
    let fsr_ambiguous = assessed
        .findings
        .iter()
        .find(|f| f.rule_id == "proton.fsr4_upgrade")
        .unwrap();
    assert_eq!(fsr_ambiguous.status, Status::NeedsEvidence);

    // Selecting AMD GPU unlocks FSR4 Set
    graphics_config::record(
        &mut r1.graphics_configuration,
        "MESA_VK_DEVICE_SELECT",
        "1002:744c!",
        "steam.launch_options",
        Selection::Configured,
    );
    let assessed = assess(&r1, false).unwrap();
    assert_eq!(
        assessed
            .findings
            .iter()
            .find(|f| f.rule_id == "proton.fsr4_upgrade")
            .unwrap()
            .action
            .as_ref()
            .unwrap()
            .operation,
        Operation::Set
    );

    // 2. RADV_DEBUG, DXVK_HUD (with MangoHud overlap), AMD_VULKAN_ICD=AMDVLK,
    //    NTSync vs FSync/ESync conflict, SDL alias, NVAPI conflicts, OptiScaler + Anti-Cheat High priority
    let mut r2 = r1.clone();
    r2.runner_capabilities
        .as_mut()
        .unwrap()
        .supported_vars
        .push("PROTON_USE_NTSYNC".into());
    r2.game.key = "steam-native-999999-0123456789ab".into();
    r2.system.gpus.push(Gpu {
        vendor: GpuVendor::Nvidia,
        pci_device: "2c02".into(),
        name: None,
        driver: Some("nvidia".into()),
        driver_version: None,
    });
    r2.anti_cheat_hints = vec![AntiCheatHint::EasyAntiCheat];
    r2.launch_chain.wrappers.push(Wrapper::Mangohud);
    r2.binaries.push(Binary {
        area: Area::Game,
        role: "dlss_component".into(),
        result: FileReport {
            slot: 3,
            identity: None,
            sha256: None,
            evidence: None,
            issue: None,
        },
    });
    graphics_config::record(
        &mut r2.graphics_configuration,
        "RADV_DEBUG",
        "nocache",
        "steam.launch_options",
        Selection::Configured,
    );
    graphics_config::record(
        &mut r2.graphics_configuration,
        "DXVK_HUD",
        "fps",
        "steam.launch_options",
        Selection::Configured,
    );
    graphics_config::record(
        &mut r2.graphics_configuration,
        "AMD_VULKAN_ICD",
        "AMDVLK",
        "steam.launch_options",
        Selection::Configured,
    );
    for (k, v) in [
        ("PROTON_USE_NTSYNC", "1"),
        ("PROTON_NO_FSYNC", "1"),
        ("PROTON_PREFER_SDL", "1"),
        ("PROTON_USE_SDL", "1"),
        ("PROTON_DISABLE_NVAPI", "1"),
        ("PROTON_USE_OPTISCALER", "1"),
    ] {
        proton_config::record(
            &mut r2.proton_configuration,
            k,
            v,
            "steam.launch_options",
            Selection::Configured,
        );
    }
    declaration(&mut r2, "WINEFSYNC", "1");
    r2.advice = Some(assess(&r2, false).unwrap());
    let advice_r2 = r2.advice.as_ref().unwrap();
    let dbg = advice_r2
        .findings
        .iter()
        .find(|f| f.rule_id == "graphics.leftover_debug_flags")
        .unwrap();
    assert_eq!(
        dbg.action.as_ref().unwrap().value,
        Some(Value::Tokens(vec!["RADV_DEBUG".into(), "DXVK_HUD".into()]))
    );
    assert!(dbg.basis.iter().any(|b| b.contains("overlapping overlays")));
    assert_eq!(
        advice_r2
            .findings
            .iter()
            .find(|f| f.rule_id == "graphics.amd_vulkan_icd")
            .unwrap()
            .action
            .as_ref()
            .unwrap()
            .value,
        Some(Value::Tokens(vec!["RADV".into()]))
    );
    let ntsync_conflict = advice_r2
        .findings
        .iter()
        .find(|f| f.rule_id == "proton.ntsync")
        .unwrap();
    assert_eq!(
        ntsync_conflict.action.as_ref().unwrap().value,
        Some(Value::Tokens(vec![
            "PROTON_NO_FSYNC".into(),
            "WINEFSYNC".into()
        ]))
    );
    assert!(
        advice_r2
            .findings
            .iter()
            .any(|f| f.rule_id == "proton.sdl_alias")
    );
    assert!(
        advice_r2
            .findings
            .iter()
            .any(|f| f.rule_id == "proton.nvapi_policy")
    );
    let view_r2 = ReportView::project(r2.clone(), AttemptToken(99)).unwrap();
    let optiscaler_row = view_r2
        .settings
        .iter()
        .find(|s| {
            s.control
                .as_ref()
                .is_some_and(|c| c.name == "PROTON_USE_OPTISCALER")
        })
        .unwrap();
    assert_eq!(optiscaler_row.priority, FindingPriority::High);

    // Verify zero prohibited characters in any published prose (public_text invariant)
    for finding in &advice_r2.findings {
        let mut texts = vec![finding.rationale.as_str()];
        texts.extend(finding.limitations.iter().map(String::as_str));
        if let Some(act) = &finding.action {
            texts.push(&act.instruction);
            texts.extend(act.conditions.iter().map(String::as_str));
            if let Some(rb) = &act.rollback {
                texts.push(rb);
            }
        }
        for txt in texts {
            assert!(
                !txt.chars().any(|c| "/\\@$<>".contains(c)),
                "prohibited character in {}: {txt}",
                finding.rule_id
            );
        }
    }

    // 3. Flatpak unlocks proactive env rules with sandbox caveats while restricting host wrappers
    let mut flatpak = base.clone();
    flatpak.integration.installation = InstallationKind::Flatpak;
    flatpak.runner_capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec![
            "PROTON_USE_NTSYNC".into(),
            "PROTON_ENABLE_WAYLAND".into(),
            "PROTON_USE_PIPEWIRE".into(),
        ],
    });
    let assessed_fp = assess(&flatpak, false).unwrap();
    let fp_ntsync = assessed_fp
        .findings
        .iter()
        .find(|f| f.rule_id == "proton.ntsync")
        .unwrap();
    assert!(
        fp_ntsync
            .action
            .as_ref()
            .unwrap()
            .conditions
            .iter()
            .any(|c| c.contains("Flatpak installation"))
    );
    assert!(
        !assessed_fp
            .findings
            .iter()
            .any(|f| f.rule_id == "cpu.power_wrapper")
    );

    // 4. Lutris / Heroic / Faugus native GameMode toggle recommendation + cascade resolution
    let mut lutris = base.clone();
    lutris.integration.launcher = Launcher::Lutris;
    lutris.execution.as_mut().unwrap().source = Some("lutris.library.runner".into());
    lutris.advice_context.as_mut().unwrap().steam_app_id = None;
    lutris.observations.push(Observation {
        source: "lutris.library_index".into(),
        method: Method::Index,
        kind: FactKind::Included,
        sha256: Some("4".repeat(64)),
    });
    lutris.observations.push(Observation {
        source: "lutris.game".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("5".repeat(64)),
    });
    lutris.launcher_configuration = Some(LauncherConfiguration {
        wine: None,
        complete: true,
        launch_unresolved: false,
        environment_order: EnvironmentOrder::LutrisCascade,
        controls: vec![
            SavedControl {
                key: LauncherControl::GameMode,
                value: Some(true),
                source: ControlSource::LutrisSystem,
            },
            SavedControl {
                key: LauncherControl::GameMode,
                value: Some(false),
                source: ControlSource::LutrisGame,
            },
        ],
    });
    let assessed_lutris = assess(&lutris, false).unwrap();
    let gm = assessed_lutris
        .findings
        .iter()
        .find(|f| f.rule_id == "cpu.power_wrapper")
        .unwrap();
    assert_eq!(gm.action.as_ref().unwrap().target, "launcher.gamemode");
    assert_eq!(gm.action.as_ref().unwrap().operation, Operation::Set);

    // 5. Dual FSR4 cleanup: both PROTON_FSR4_UPGRADE and PROTON_FSR4_RDNA3_UPGRADE are removed together
    let mut fsr_both = r1.clone();
    fsr_both.game.key = "steam-native-999999-0123456789ab".into();
    fsr_both.binaries = vec![make_exe(PeFormat::Pe32Plus, &[Library::D3d12])];
    for k in ["PROTON_FSR4_UPGRADE", "PROTON_FSR4_RDNA3_UPGRADE"] {
        proton_config::record(
            &mut fsr_both.proton_configuration,
            k,
            "1",
            "steam.launch_options",
            Selection::Configured,
        );
    }
    fsr_both.advice = Some(assess(&fsr_both, false).unwrap());
    let fsr_finding = fsr_both
        .advice
        .as_ref()
        .unwrap()
        .findings
        .iter()
        .find(|f| f.rule_id == "proton.fsr4_upgrade")
        .unwrap();
    let fsr_action = fsr_finding.action.as_ref().unwrap();
    assert_eq!(fsr_action.operation, Operation::RemoveDeclaration);
    assert_eq!(
        fsr_action.value,
        Some(Value::Tokens(vec![
            "PROTON_FSR4_UPGRADE".into(),
            "PROTON_FSR4_RDNA3_UPGRADE".into(),
        ]))
    );
    let fsr_launch = crate::workspace::launch_builder::build(&fsr_both).unwrap();
    let fsr_cmd = fsr_launch.steam_command.as_deref().unwrap();
    assert!(!fsr_cmd.contains("PROTON_FSR4_UPGRADE"));
    assert!(!fsr_cmd.contains("PROTON_FSR4_RDNA3_UPGRADE"));
    let fsr_view = ReportView::project(fsr_both, AttemptToken(100)).unwrap();
    let fsr_row = fsr_view
        .settings
        .iter()
        .find(|s| s.title == "Proton FSR 4 upgrade")
        .unwrap();
    assert_eq!(
        fsr_row.current,
        "PROTON_FSR4_UPGRADE=1, PROTON_FSR4_RDNA3_UPGRADE=1"
    );

    // 6. NVIDIA-only host with RADV_DEBUG=nocache still recommends __GL_SHADER_DISK_CACHE_SKIP_CLEANUP=1 AND cleans up RADV_DEBUG
    let mut nv_radv = base.clone();
    nv_radv.system.gpus = vec![Gpu {
        vendor: GpuVendor::Nvidia,
        pci_device: "2c02".into(),
        name: None,
        driver: Some("nvidia".into()),
        driver_version: Some("620.73.04".into()),
    }];
    nv_radv.runner_capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec!["PROTON_USE_NTSYNC".into()],
    });
    graphics_config::record(
        &mut nv_radv.graphics_configuration,
        "RADV_DEBUG",
        "nocache",
        "steam.launch_options",
        Selection::Configured,
    );
    nv_radv.advice = Some(assess(&nv_radv, false).unwrap());
    let nv_advice = nv_radv.advice.as_ref().unwrap();
    assert!(nv_advice.findings.iter().any(|f| {
        f.rule_id == "graphics.nvidia_shader_cache"
            && f.action.as_ref().is_some_and(|a| {
                a.operation == Operation::RemoveDeclaration && a.target == "RADV_DEBUG"
            })
    }));
    assert!(nv_advice.findings.iter().any(|f| {
        f.action.as_ref().is_some_and(|a| {
            a.operation == Operation::Set
                && a.target == "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP"
                && a.value == Some(Value::Integer(1))
        })
    }));
    let nv_launch = crate::workspace::launch_builder::build(&nv_radv).unwrap();
    let nv_cmd = nv_launch.steam_command.as_deref().unwrap();
    assert!(nv_cmd.contains("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP=1"));
    assert!(!nv_cmd.contains("RADV_DEBUG"));
}

#[test]
fn power_wrapper_fires_launcher_gamemode_on_non_steam_when_game_performance_installed() {
    use crate::collection::{
        DistroFamily, HostCapabilities, InstallationKind, Launcher,
        launcher_config::{
            ControlSource, EnvironmentOrder, LauncherConfiguration, LauncherControl, SavedControl,
        },
    };
    for (launcher, env_order, ctrl_src) in [
        (
            Launcher::Lutris,
            EnvironmentOrder::LutrisCascade,
            ControlSource::LutrisGame,
        ),
        (
            Launcher::Heroic,
            EnvironmentOrder::HeroicGameList,
            ControlSource::HeroicGame,
        ),
        (
            Launcher::Faugus,
            EnvironmentOrder::FaugusGlobalLast,
            ControlSource::FaugusGame,
        ),
    ] {
        let mut r = report(999_999, false);
        r.integration.launcher = launcher;
        r.integration.installation = InstallationKind::Native;
        r.advice_context.as_mut().unwrap().steam_app_id = None;
        if launcher == Launcher::Lutris {
            r.execution.as_mut().unwrap().source = Some("lutris.library.runner".into());
            r.observations.push(Observation {
                source: "lutris.library_index".into(),
                method: Method::Index,
                kind: FactKind::Included,
                sha256: Some("4".repeat(64)),
            });
            r.observations.push(Observation {
                source: "lutris.game".into(),
                method: Method::Configuration,
                kind: FactKind::Configured,
                sha256: Some("5".repeat(64)),
            });
        }
        r.system.host_capabilities = Some(HostCapabilities {
            distro: Some(DistroFamily::Cachyos),
            game_performance_installed: true,
            gamemoderun_installed: true,
            ..Default::default()
        });
        r.launcher_configuration = Some(LauncherConfiguration {
            wine: None,
            environment_order: env_order,
            complete: true,
            launch_unresolved: false,
            controls: vec![SavedControl {
                key: LauncherControl::GameMode,
                value: Some(false),
                source: ctrl_src,
            }],
        });

        let assessed = assess(&r, false).unwrap();
        let gm = assessed
            .findings
            .iter()
            .find(|f| f.rule_id == "cpu.power_wrapper")
            .unwrap_or_else(|| panic!("expected cpu.power_wrapper Set for {launcher:?}"));
        let act = gm.action.as_ref().unwrap();
        assert_eq!(act.operation, Operation::Set);
        assert_eq!(act.target, "launcher.gamemode");

        // When launcher GameMode toggle is already true, emits Keep("launcher.gamemode")
        r.launcher_configuration.as_mut().unwrap().controls[0].value = Some(true);
        let assessed_keep = assess(&r, false).unwrap();
        let gm_keep = assessed_keep
            .findings
            .iter()
            .find(|f| f.rule_id == "cpu.power_wrapper")
            .unwrap();
        let act_keep = gm_keep.action.as_ref().unwrap();
        assert_eq!(act_keep.operation, Operation::Keep);
        assert_eq!(act_keep.target, "launcher.gamemode");
    }
}

#[test]
fn wayland_and_hdr_deduplicate_on_wayland_and_clean_both_on_x11() {
    use crate::{
        collection::{
            ChainStatus, HostCapabilities, Method, Observation, RunnerCapabilities,
            pacing::Selection,
        },
        workspace::{AttemptToken, ReportView, launch_builder},
    };
    let mut base = report(999_999, false);
    base.launch_chain.status = ChainStatus::Supported;
    base.observations.push(Observation {
        source: "steam.launch_options".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("0".repeat(64)),
    });
    base.system.host_capabilities = Some(HostCapabilities {
        ntsync_device: true,
        ..Default::default()
    });
    base.runner_capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec![
            "PROTON_USE_NTSYNC".into(),
            "PROTON_ENABLE_WAYLAND".into(),
            "PROTON_ENABLE_HDR".into(),
        ],
    });

    // (a) Wayland + PROTON_ENABLE_HDR=1 + PROTON_ENABLE_WAYLAND unset -> exactly 1 Set PROTON_ENABLE_WAYLAND=1
    let mut wl = base.clone();
    wl.game.key = "steam-native-999999-0123456789ab".into();
    wl.system.session = Some("wayland".into());
    proton_config::record(
        &mut wl.proton_configuration,
        "PROTON_ENABLE_HDR",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );
    wl.advice = Some(assess(&wl, false).unwrap());
    let wayland_sets: Vec<_> = wl
        .advice
        .as_ref()
        .unwrap()
        .findings
        .iter()
        .filter(|f| {
            f.action.as_ref().is_some_and(|a| {
                a.operation == Operation::Set && a.target == "PROTON_ENABLE_WAYLAND"
            })
        })
        .collect();
    assert_eq!(wayland_sets.len(), 1, "findings: {wayland_sets:?}");
    let built = launch_builder::build(&wl).unwrap();
    assert_eq!(
        built
            .changes
            .iter()
            .filter(|c| *c == "Set PROTON_ENABLE_WAYLAND=1")
            .count(),
        1
    );
    let view = ReportView::project(wl, AttemptToken(1)).unwrap();
    let wayland_cards = view
        .settings
        .iter()
        .filter(|s| {
            s.control
                .as_ref()
                .is_some_and(|c| c.name == "PROTON_ENABLE_WAYLAND")
        })
        .count();
    assert_eq!(wayland_cards, 1);

    // (b) X11 + PROTON_ENABLE_WAYLAND=1 + PROTON_ENABLE_HDR=1 -> both flagged for removal
    let mut x11 = base;
    x11.system.session = Some("x11".into());
    for var in ["PROTON_ENABLE_WAYLAND", "PROTON_ENABLE_HDR"] {
        proton_config::record(
            &mut x11.proton_configuration,
            var,
            "1",
            "steam.launch_options",
            Selection::Configured,
        );
    }
    x11.advice = Some(assess(&x11, false).unwrap());
    let findings = &x11.advice.as_ref().unwrap().findings;
    assert!(findings.iter().any(|f| {
        f.rule_id == "proton.wayland"
            && f.action.as_ref().is_some_and(|a| {
                a.operation == Operation::RemoveDeclaration && a.target == "PROTON_ENABLE_WAYLAND"
            })
    }));
    assert!(findings.iter().any(|f| {
        f.rule_id == "proton.hdr_prerequisites"
            && f.action.as_ref().is_some_and(|a| {
                a.operation == Operation::RemoveDeclaration && a.target == "PROTON_ENABLE_HDR"
            })
    }));
    let x11_cmd = launch_builder::build(&x11).unwrap().steam_command.unwrap();
    assert!(!x11_cmd.contains("PROTON_ENABLE_WAYLAND"));
    assert!(!x11_cmd.contains("PROTON_ENABLE_HDR"));
}

#[test]
fn ntsync_skips_keep_conflict_when_unsupported_and_flags_both_on_non_ntsync_kernel() {
    use crate::{
        collection::{
            ChainStatus, HostCapabilities, Method, Observation, RunnerCapabilities,
            pacing::Selection,
        },
        workspace::launch_builder,
    };
    let mut base = report(999_999, false);
    base.launch_chain.status = ChainStatus::Supported;
    base.observations.push(Observation {
        source: "steam.launch_options".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("0".repeat(64)),
    });

    // (a) ntsync_device=true, PROTON_USE_NTSYNC=1 + PROTON_NO_FSYNC=1, supported_vars=[]
    let mut unsup = base.clone();
    unsup.system.host_capabilities = Some(HostCapabilities {
        ntsync_device: true,
        ..Default::default()
    });
    unsup.runner_capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: Vec::new(),
    });
    for var in ["PROTON_USE_NTSYNC", "PROTON_NO_FSYNC"] {
        proton_config::record(
            &mut unsup.proton_configuration,
            var,
            "1",
            "steam.launch_options",
            Selection::Configured,
        );
    }
    unsup.advice = Some(assess(&unsup, false).unwrap());
    let unsup_findings = &unsup.advice.as_ref().unwrap().findings;
    assert!(
        !unsup_findings.iter().any(|f| f.rule_id == "proton.ntsync"),
        "proton.ntsync must not contradict proton.unsupported_flag: {unsup_findings:?}"
    );
    let f_unsup = unsup_findings
        .iter()
        .find(|f| f.rule_id == "proton.unsupported_flag")
        .unwrap();
    assert_eq!(
        f_unsup.action.as_ref().unwrap().value,
        Some(Value::Tokens(vec![
            "PROTON_NO_FSYNC".into(),
            "PROTON_USE_NTSYNC".into(),
        ]))
    );
    let built_unsup = launch_builder::build(&unsup).unwrap();
    assert_eq!(
        built_unsup
            .changes
            .iter()
            .filter(|c| *c == "Remove PROTON_NO_FSYNC")
            .count(),
        1
    );

    // (b) ntsync_device=false, PROTON_USE_NTSYNC=1 + PROTON_NO_NTSYNC=1 -> both flagged for removal
    let mut nokern = base;
    nokern.system.host_capabilities = Some(HostCapabilities {
        ntsync_device: false,
        ..Default::default()
    });
    nokern.runner_capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec!["PROTON_USE_NTSYNC".into(), "PROTON_NO_NTSYNC".into()],
    });
    for var in ["PROTON_USE_NTSYNC", "PROTON_NO_NTSYNC"] {
        proton_config::record(
            &mut nokern.proton_configuration,
            var,
            "1",
            "steam.launch_options",
            Selection::Configured,
        );
    }
    nokern.advice = Some(assess(&nokern, false).unwrap());
    let f_nt = nokern
        .advice
        .as_ref()
        .unwrap()
        .findings
        .iter()
        .find(|f| f.rule_id == "proton.ntsync")
        .unwrap();
    let act = f_nt.action.as_ref().unwrap();
    assert_eq!(act.operation, Operation::RemoveDeclaration);
    assert_eq!(
        act.value,
        Some(Value::Tokens(vec![
            "PROTON_USE_NTSYNC".into(),
            "PROTON_NO_NTSYNC".into()
        ]))
    );
    let built_nokern = launch_builder::build(&nokern).unwrap();
    assert!(built_nokern.steam_command.is_none());
    assert!(
        built_nokern
            .changes
            .contains(&"Remove PROTON_USE_NTSYNC".to_owned())
    );
    assert!(
        built_nokern
            .changes
            .contains(&"Remove PROTON_NO_NTSYNC".to_owned())
    );
}

#[test]
fn launch_builder_deduplicates_identical_changes_bullets_preserving_order() {
    use crate::{
        collection::{
            AntiCheatHint, ChainStatus, HostCapabilities, Method, Observation, RunnerCapabilities,
            pacing::Selection,
        },
        workspace::launch_builder,
    };
    let mut r = report(999_999, false);
    r.launch_chain.status = ChainStatus::Supported;
    r.observations.push(Observation {
        source: "steam.launch_options".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("0".repeat(64)),
    });
    r.system.host_capabilities = Some(HostCapabilities {
        ntsync_device: true,
        ..Default::default()
    });
    r.runner_capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec!["PROTON_USE_NTSYNC".into()],
    });
    r.anti_cheat_hints = vec![AntiCheatHint::EasyAntiCheat];
    for var in [
        "PROTON_PREFER_SDL",
        "PROTON_USE_SDL",
        "PROTON_USE_OPTISCALER",
    ] {
        proton_config::record(
            &mut r.proton_configuration,
            var,
            "1",
            "steam.launch_options",
            Selection::Configured,
        );
    }
    r.advice = Some(assess(&r, false).unwrap());
    let built = launch_builder::build(&r).unwrap();
    let unique: std::collections::BTreeSet<&str> =
        built.changes.iter().map(String::as_str).collect();
    assert_eq!(
        unique.len(),
        built.changes.len(),
        "changes: {:?}",
        built.changes
    );
    assert_eq!(
        built
            .changes
            .iter()
            .filter(|c| *c == "Remove PROTON_PREFER_SDL")
            .count(),
        1
    );
    assert_eq!(
        built
            .changes
            .iter()
            .filter(|c| *c == "Remove PROTON_USE_OPTISCALER")
            .count(),
        1
    );
}
