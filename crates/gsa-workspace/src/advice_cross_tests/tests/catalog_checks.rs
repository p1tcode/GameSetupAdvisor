use super::*;

#[test]
fn graphics_restoration_is_conditional_reviewable_and_never_a_measurement_request() {
    let r = gsa_advice::test_fixtures::graphics_config_example();
    for preview in [false, true] {
        let result = assess(&r, preview).unwrap();
        let findings: Vec<_> = result
            .findings
            .iter()
            .filter(|f| graphics_key(&f.rule_id).is_some())
            .collect();
        assert_eq!(findings.len(), 2);
        for f in findings {
            assert_eq!(f.status, Status::Conditional);
            assert!(f.review.is_some() && f.proposed_action.is_none());
            let action = f.action.as_ref().unwrap();
            assert_eq!(action.operation, Operation::Set);
            assert_eq!(action.value, Some(Value::Boolean(false)));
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
            assert_eq!(f.status, Status::Draft);
            assert!(f.review.is_none() && f.action.is_none());
            assert_eq!(f.proposed_action.is_some(), preview);
        }
    }
}

#[test]
fn graphics_restoration_withholds_for_unknown_scope_shared_profiles_and_interruptions() {
    use gsa_collect::collection::{
        graphics_config::Key,
        pacing::{Origin as InputOrigin, Selection},
    };
    for mode in 0..12 {
        let mut r = gsa_advice::test_fixtures::graphics_config_example();
        r.configuration.graphics.retain(|d| d.key == Key::Software);
        match mode {
            0 => r.system.gpus.clear(),
            1 => r.launch.chain.status = ChainStatus::Unsupported,
            2 => r.configuration.graphics[0].origin = Some(InputOrigin::HeroicGlobal),
            3 => r.configuration.graphics[0].selection = Selection::Candidate,
            4 => r.guard.state = GuardState::Aborted,
            5 => r.configuration.graphics[0].value = None,
            6 => r.configuration.graphics[0].selection = Selection::Disabled,
            7 => {
                r.configuration.graphics[0].origin = Some(InputOrigin::GoverlayConfig);
                r.launch.goverlay_profiles[0].scope =
                    gsa_collect::collection::environment::GoverlayScope::Global;
            }
            8 => {
                r.configuration.graphics[0].origin = Some(InputOrigin::GoverlayConfig);
                r.launch.goverlay_profiles.clear();
            }
            9 => r.system.gpus[0].driver = Some("nvidia".into()),
            10 => {
                r.configuration.graphics[0].origin = Some(InputOrigin::GoverlayConfig);
                r.launch.goverlay_profiles[0].selected.tweaks_enabled = false;
            }
            _ => {
                r.configuration.graphics[0].origin = Some(InputOrigin::GoverlayConfig);
                r.launch
                    .goverlay_profiles
                    .push(r.launch.goverlay_profiles[0].clone());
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
    let mut r = gsa_advice::test_fixtures::graphics_config_example();
    for d in &mut r.configuration.graphics {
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
    r.launch
        .facts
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
        Some(Value::Integer(1))
    );
    assert!(advice::text(&preview).contains("DRAFT ADVICE PREVIEW"));
    assert!(advice::text(&preview).contains("Your saved mode is Enabled + Boost (2)"));
    assert!(!advice::text(&ordinary).contains("Proposed action:"));
    let published = assess_with(&r, &approved(), false);
    assert_eq!(published.findings[0].status, Status::Conditional);
    assert!(published.findings[0].action.is_some());
}

#[test]
fn cs2_requires_identity_native_scope_saved_mode_and_matching_nvidia_device() {
    for case in 0..6 {
        let mut r = cs2();
        match case {
            0 => r.assessment.advice_context.as_mut().unwrap().steam_app_id = Some(999),
            1 => r.runner.execution.as_mut().unwrap().platform = LaunchPlatform::Windows,
            2 => r.configuration.game_declarations.clear(),
            3 => r.system.gpus[0].pci_device = "ffff".into(),
            4 => {
                r.configuration
                    .game_declarations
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
        r.configuration.game_declarations.insert(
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
            "graphics.gamescope_nvidia_upscale_fifo",
            "cpu.windows_filesystem",
            "cpu.vm_max_map_count",
            "cpu.split_lock_mitigate",
            "cpu.rlimit_nofile",
            "cpu.flatpak_sandbox_overrides",
            "cpu.low_disk_space",
            "cpu.memory_swap_health",
            "cpu.headless_display",
            "pacing.conflicting_fps_caps",
            "proton.local_protonfix_overlap",
            "proton.outdated_runner",
            "proton.stale_prefix_version",
            "proton.missing_wrapper",
            "proton.missing_steam_runtime",
            "proton.launcher_anticheat_runtime",
            "proton.lutris_missing_umu",
            "proton.missing_umu_runtime",
            "proton.prefix_arch_mismatch",
            "proton.prefix_dll_overrides",
            "proton.retired_vkd3d_heap",
            "graphics.vulkan_icd_health",
            "graphics.hybrid_prime_offload",
            "graphics.obsolete_radv_perftest",
            "graphics.nvapi_capability",
            "graphics.launcher_dxvk_vkd3d_disabled",
            "graphics.launcher_nvapi_disabled",
            "graphics.vkd3d_dxr_unsupported",
            "graphics.proton_no_d3d11_on_d3d11_only",
            "graphics.gpu_rebar_and_pcie",
            "graphics.nvidia_module_health",
            "graphics.amd_dpm_low",
            "graphics.vrr_not_capable",
            "graphics.smooth_motion_dlss_fg_conflict",
            "graphics.gamescope_double_upscaling",
            "cpu.sched_ext_conflict",
            "cpu.scaling_driver_policy",
            "cpu.amd_x3d_vcache_mode",
            "cpu.hybrid_pe_topology",
            "bodycam.dlss_frame_generation",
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
        gsa_advice::test_fixtures::graphics_config_example(),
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
            let rendered = advice::text(&result);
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
        r.configuration.tools.insert(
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
        Some(Value::Tokens(vec![
            "PROTON_ENABLE_HDR".into(),
            "PROTON_ENABLE_WAYLAND".into()
        ]))
    );
    assert!(
        f.basis
            .iter()
            .any(|s| s.contains("declaration in selected Goverlay fgmod script"))
    );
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
    r.launch.facts.runner_script.as_mut().unwrap().revision =
        Some(gsa_core::versions::Revision::try_from("a".repeat(40)).unwrap());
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
    r.launch.facts.runner.family = ComponentFamily::CachyosProton;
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
        assert_eq!(d.value, Value::Unknown);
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
        &serde_json::from_str(include_str!("../../../../../schemas/automatic-v3.json")).unwrap(),
    )
    .unwrap();
    let snapshot_schema = jsonschema::validator_for(
        &serde_json::from_str(include_str!("../../../../../schemas/snapshot-v1.json")).unwrap(),
    )
    .unwrap();
    let reassessment = jsonschema::validator_for(
        &serde_json::from_str(include_str!("../../../../../schemas/reassessment-v1.json")).unwrap(),
    )
    .unwrap();
    let mut sm2 = report(2183900, false);
    declaration(&mut sm2, "VKD3D_CONFIG", "descriptor_heap");
    declaration(&mut sm2, "PROTON_ENABLE_NVAPI", "1");
    for r in [cs2(), sm2] {
        for catalog in [Catalog::builtin().unwrap(), approved()] {
            let mut r = r.clone();
            r.assessment.advice = Some(assess_with(&r, &catalog, true));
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
    r.assessment.advice = Some(assess(&r, true).unwrap());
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
    r.assessment.advice_context = None;
    r.assessment.advice = None;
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

    // 1. Unfamiliar Steam game with PE D3D12 imports + vkd3d 3.1 + VK_EXT_descriptor_heap -> Set descriptor_heap
    let mut r = report(999_999, false);
    r.launch.chain.status = ChainStatus::Supported;
    r.evidence.observations.push(Observation {
        source: "steam.launch_options".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("0".repeat(64)),
    });
    r.inspection.binaries = vec![make_pe(
        &[Library::D3d12, Library::D3d11],
        &[Symbol::D3d12CreateDevice],
    )];
    r.runner.components = vec![make_vkd3d_meta(3, 1, None)];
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

    // 2. Sibling VKD3D_CONFIG token is preserved when adding descriptor_heap
    graphics_config::record(
        &mut r.configuration.graphics,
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

    // 3. User-set descriptor_heap on supported D3D12 setup -> green Keep
    r.configuration.graphics.clear();
    graphics_config::record(
        &mut r.configuration.graphics,
        "VKD3D_CONFIG",
        "descriptor_heap",
        "steam.launch_options",
        Selection::Configured,
    );
    let f = find_rule(&r).unwrap();
    assert_eq!(f.status, Status::Recommended);
    assert_eq!(f.action.as_ref().unwrap().operation, Operation::Keep);

    // 4. Runner built-in default already sets descriptor_heap -> optional cleanup when user also sets it
    r.runner.app_defaults = Some(RunnerAppDefaults {
        source: "runner.protonfixes".into(),
        vkd3d_config_tokens: vec!["descriptor_heap".into()],
    });
    let f = find_rule(&r).unwrap();
    assert_eq!(f.status, Status::Conditional);
    assert_eq!(
        f.action.as_ref().unwrap().operation,
        Operation::RemoveDeclaration
    );
    r.runner.app_defaults = None;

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
    r.runner.components = vec![make_vkd3d_meta(2, 14, None)];
    let f = find_rule(&r).unwrap();
    assert_eq!(f.status, Status::Conditional);
    assert_eq!(
        f.action.as_ref().unwrap().operation,
        Operation::RemoveDeclaration
    );

    // 7. Confirmed non-D3D12 (D3D11-only PE, complete search) with descriptor_heap set -> cleanup
    r.runner.components = vec![make_vkd3d_meta(3, 1, None)];
    r.inspection.binaries = vec![make_pe(&[Library::D3d11], &[Symbol::D3d11CreateDevice])];
    let f = find_rule(&r).unwrap();
    assert_eq!(f.status, Status::Conditional);
    assert_eq!(
        f.action.as_ref().unwrap().operation,
        Operation::RemoveDeclaration
    );

    // 8. Multi-GPU disagreement without selector while descriptor_heap is set -> NeedsEvidence
    r.inspection.binaries = vec![make_pe(&[Library::D3d12], &[Symbol::D3d12CreateDevice])];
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

    // 9. Heroic multi-launcher crash remediation unlocks when per-game config order is resolved
    r.configuration.graphics.clear();
    r.integration.launcher = Launcher::Heroic;
    r.assessment.advice_context.as_mut().unwrap().steam_app_id = None;
    r.launch.chain.status = ChainStatus::NotCollected;
    r.launch.launcher_configuration = Some(LauncherConfiguration {
        wine: None,
        environment_order: EnvironmentOrder::HeroicGameList,
        complete: true,
        launch_unresolved: false,
        controls: Vec::new(),
    });
    r.runner.components = vec![make_vkd3d_meta(3, 2, None)];
    r.inspection.d3d12_crash_evidence = Some(gsa_collect::collection::D3d12CrashEvidence {
        d3d12core_crash_count: 1,
        error_kind: Some("EXCEPTION_ACCESS_VIOLATION".into()),
        engine_version: Some("5.5.4".into()),
        source: "unreal_crash_context".into(),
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
        Some(Value::Tokens(vec!["no_descriptor_heap".into()]))
    );

    // 10. Faugus blocks per-game edit when global envar.json sets VKD3D_CONFIG
    r.integration.launcher = Launcher::Faugus;
    r.launch
        .launcher_configuration
        .as_mut()
        .unwrap()
        .environment_order = EnvironmentOrder::FaugusGlobalLast;
    graphics_config::record(
        &mut r.configuration.graphics,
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
fn bodycam_dlss_frame_generation_is_strictly_scoped_and_escalates_on_crashes() {
    use crate::{AttemptToken, FindingPriority, ReportView};
    use gsa_core::model::SettingValue;

    let mut r = gsa_advice::test_fixtures::defaults_clean();
    r.assessment.advice_context.as_mut().unwrap().steam_app_id = Some(2406770);
    r.game.title = "Bodycam".into();

    let find = |rep: &AutomaticReport| {
        assess(rep, false)
            .unwrap()
            .findings
            .into_iter()
            .find(|f| f.rule_id == "bodycam.dlss_frame_generation")
    };

    // 1. Absent or false -> no finding
    assert!(find(&r).is_none());
    r.configuration.game_declarations.insert(
        "bodycam.saved.allow_dlssg_swapchain".into(),
        SettingValue::Boolean(false),
    );
    assert!(find(&r).is_none());

    // 2. Enabled in Bodycam Engine.ini without crash dumps -> Medium priority
    r.configuration.game_declarations.insert(
        "bodycam.saved.allow_dlssg_swapchain".into(),
        SettingValue::Boolean(true),
    );
    let f = find(&r).expect("Bodycam with AllowDLSSGSwapchain=1 should emit finding");
    assert_eq!(f.status, Status::Conditional);
    assert_eq!(
        f.action.as_ref().map(|a| a.target.as_str()),
        Some("AllowDLSSGSwapchain")
    );
    let mut r_with_advice = r.clone();
    r_with_advice.assessment.advice = Some(assess(&r, false).unwrap());
    let view = ReportView::project(r_with_advice, AttemptToken(1)).unwrap();
    let row = view
        .settings
        .into_iter()
        .find(|s| s.title == "Bodycam · DLSS Frame Generation")
        .expect("should project Bodycam advice card");
    assert_eq!(row.priority, FindingPriority::Medium);
    assert!(row.is_game_specific_advice());

    // 3. With prefix RHIThread crash dump -> escalates to High priority
    r.configuration.game_declarations.insert(
        "bodycam.saved.rhi_thread_crashes".into(),
        SettingValue::Boolean(true),
    );
    let mut r_crash = r.clone();
    r_crash.assessment.advice = Some(assess(&r, false).unwrap());
    let view_high = ReportView::project(r_crash, AttemptToken(2)).unwrap();
    let row_high = view_high
        .settings
        .into_iter()
        .find(|s| s.title == "Bodycam · DLSS Frame Generation")
        .expect("should project Bodycam advice card with crash");
    assert_eq!(row_high.priority, FindingPriority::High);

    // 4. Non-Bodycam game with the same declaration key -> strictly ignored
    let mut other = report(1091500, false);
    other.game.title = "Cyberpunk 2077".into();
    other.integration.id = "1091500".into();
    other.configuration.game_declarations.insert(
        "bodycam.saved.allow_dlssg_swapchain".into(),
        SettingValue::Boolean(true),
    );
    assert!(find(&other).is_none());
}
