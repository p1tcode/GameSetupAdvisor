use super::*;
use crate::test_fixtures::ReportBuilder;
use gsa_collect::collection::{
    AntiCheatHint, Area, Binary, DistroFamily, HostCapabilities, Launcher, LocalProtonfix,
    NvapiDeclaration, NvapiValue, ProtonfixEnvVar, ProtonfixSummary, Wrapper,
    controllers::{Controller, Controllers},
    graphics::{Checkout, Component, Metadata, Tag},
    pacing::{
        Declaration as PacingDecl, Layer as PacingLayer, OptionKey, Selection,
        Source as PacingSource, Value as PacingVal,
    },
    system::{HostTelemetry, MountFilesystem, RlimitNofile},
    vulkan_probe::VulkanDriverId,
};
use gsa_core::{
    model::{ComponentFamily, FactKind, GpuVendor, SettingValue},
    versions::{Revision, VersionLabel},
};
use gsa_launch::gamescope_types::{GamescopeInvocation, GamescopeLimit, GamescopeLimitKind};
use std::collections::BTreeSet;

fn find_rule<'a>(report: &'a Report, rule_id: &str) -> Option<&'a Finding> {
    report.findings.iter().find(|f| f.rule_id == rule_id)
}

#[test]
fn telemetry_rules_positive_and_negative_fixtures() {
    // 1. Windows filesystem (NTFS/exFAT/VFAT)
    let ntfs = ReportBuilder::windows_steam(100)
        .with_telemetry(HostTelemetry {
            game_fs_type: Some(MountFilesystem::Ntfs),
            vm_max_map_count: Some(65_530),
            split_lock_mitigate: Some(1),
            rlimit_nofile: Some(RlimitNofile {
                soft: Some(1024),
                hard: Some(4096),
            }),
            ..Default::default()
        })
        .build();
    let assessed = assess(&ntfs, false).unwrap();
    for rule_id in [
        "cpu.windows_filesystem",
        "cpu.vm_max_map_count",
        "cpu.split_lock_mitigate",
        "cpu.rlimit_nofile",
    ] {
        assert!(
            find_rule(&assessed, rule_id).is_some(),
            "expected positive finding for {rule_id}"
        );
    }
    let vm_finding = find_rule(&assessed, "cpu.vm_max_map_count").unwrap();
    assert!(
        vm_finding.rationale.contains("65530") && !vm_finding.rationale.contains("{actual}"),
        "expected rendered rationale for cpu.vm_max_map_count, got: {}",
        vm_finding.rationale
    );
    let rlimit_finding = find_rule(&assessed, "cpu.rlimit_nofile").unwrap();
    assert!(
        rlimit_finding.rationale.contains("4096") && !rlimit_finding.rationale.contains("{actual}"),
        "expected rendered rationale for cpu.rlimit_nofile, got: {}",
        rlimit_finding.rationale
    );

    // Negative: healthy ext4, high vm.max_map_count, split_lock=0, systemd soft=1024 + hard=1048576
    let healthy = ReportBuilder::windows_steam(100)
        .with_telemetry(HostTelemetry {
            game_fs_type: Some(MountFilesystem::Ext4),
            prefix_fs_type: Some(MountFilesystem::Btrfs),
            vm_max_map_count: Some(2_147_483_642),
            split_lock_mitigate: Some(0),
            rlimit_nofile: Some(RlimitNofile {
                soft: Some(1024),
                hard: Some(1_048_576),
            }),
            vulkan_icd_count: Some(2),
            ..Default::default()
        })
        .build();
    let clean = assess(&healthy, false).unwrap();
    for rule_id in [
        "cpu.windows_filesystem",
        "cpu.vm_max_map_count",
        "cpu.split_lock_mitigate",
        "cpu.rlimit_nofile",
    ] {
        assert!(
            find_rule(&clean, rule_id).is_none(),
            "unexpected false-positive for {rule_id}"
        );
    }

    // RLIM_INFINITY maps to hard: None in rustix; must never trigger cpu.rlimit_nofile.
    let unlimited_hard = ReportBuilder::windows_steam(100)
        .with_telemetry(HostTelemetry {
            rlimit_nofile: Some(RlimitNofile {
                soft: Some(1024),
                hard: None,
            }),
            ..Default::default()
        })
        .build();
    let unlimited_assessed = assess(&unlimited_hard, false).unwrap();
    assert!(
        find_rule(&unlimited_assessed, "cpu.rlimit_nofile").is_none(),
        "RLIM_INFINITY (hard: None) must never trigger cpu.rlimit_nofile"
    );
}

#[test]
fn vulkan_icd_llvmpipe_and_32bit_icd_checks() {
    use gsa_collect::inspection::{
        Architecture, EvidenceKind, FileReport, PeEvidence, PeFormat, Unknown,
    };

    // llvmpipe-only triggers graphics.vulkan_icd_health
    let llvmpipe = ReportBuilder::windows_steam(101)
        .with_vulkan(GpuVendor::Other, "0000", VulkanDriverId::MesaLvp)
        .build();
    assert!(
        find_rule(
            &assess(&llvmpipe, false).unwrap(),
            "graphics.vulkan_icd_health"
        )
        .is_some()
    );

    // 32-bit binary with single ICD and no WoW64 triggers 32-bit ICD guidance
    let mut bit32 = ReportBuilder::windows_steam(101)
        .with_vulkan(GpuVendor::Amd, "744c", VulkanDriverId::MesaRadv)
        .with_telemetry(HostTelemetry {
            vulkan_icd_count: Some(1),
            ..Default::default()
        })
        .build();
    bit32.inspection.binaries.push(Binary {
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
                import_count: 0,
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
    });
    let r32 = assess(&bit32, false).unwrap();
    assert!(find_rule(&r32, "graphics.vulkan_icd_health").is_some());

    // Negative: hardware Vulkan + 2 ICDs (or WoW64 enabled) clears legacy fallback
    bit32.system.telemetry.as_mut().unwrap().vulkan_icd_count = Some(2);
    assert!(
        find_rule(
            &assess(&bit32, false).unwrap(),
            "graphics.vulkan_icd_health"
        )
        .is_none()
    );

    // Explicit architecture detection: dual 64-bit ICDs with 0 32-bit ICDs still triggers!
    bit32
        .system
        .telemetry
        .as_mut()
        .unwrap()
        .vulkan_icd_has_32bit = Some(false);
    assert!(
        find_rule(
            &assess(&bit32, false).unwrap(),
            "graphics.vulkan_icd_health"
        )
        .is_some(),
        "dual 64-bit ICDs with vulkan_icd_has_32bit=Some(false) must still warn"
    );

    // Explicit architecture detection: single multi-arch NVIDIA ICD with 32-bit present clears it!
    bit32.system.telemetry.as_mut().unwrap().vulkan_icd_count = Some(1);
    bit32
        .system
        .telemetry
        .as_mut()
        .unwrap()
        .vulkan_icd_has_32bit = Some(true);
    assert!(
        find_rule(
            &assess(&bit32, false).unwrap(),
            "graphics.vulkan_icd_health"
        )
        .is_none(),
        "single multi-arch ICD with vulkan_icd_has_32bit=Some(true) must not false-positive"
    );

    // Legacy NVIDIA-only snapshot (vulkan_icd_has_32bit=None, vulkan_icd_count=1) must not false-positive
    let mut nv_legacy = bit32.clone();
    nv_legacy.system.gpus = vec![gsa_collect::collection::Gpu {
        vendor: GpuVendor::Nvidia,
        pci_device: "2c02".into(),
        name: None,
        driver: Some("nvidia".into()),
        driver_version: Some("595.45".into()),
    }];
    nv_legacy
        .system
        .telemetry
        .as_mut()
        .unwrap()
        .vulkan_icd_has_32bit = None;
    assert!(
        find_rule(
            &assess(&nv_legacy, false).unwrap(),
            "graphics.vulkan_icd_health"
        )
        .is_none(),
        "legacy NVIDIA-only snapshot with single nvidia_icd.json must not false-positive"
    );
}

#[test]
fn conflicting_fps_caps_missing_wrappers_protonfix_overlap_and_sched_ext() {
    let mut r = ReportBuilder::windows_steam(202)
        .with_host_capabilities(HostCapabilities {
            distro: Some(DistroFamily::Arch),
            sched_ext_active: true,
            gamemoderun_installed: false,
            mangohud_installed: true,
            gamescope_installed: true,
            ..Default::default()
        })
        .with_graphics_env("VKD3D_CONFIG", "no_upload_hvv", "steam.launch_options")
        .build();
    r.launch.chain.wrappers.push(Wrapper::Gamemode);
    // Gamescope `-r 120` (Foreground nested refresh rate) alone with MangoHud must NOT conflict.
    let mut r_refresh_only = r.clone();
    r_refresh_only
        .launch
        .chain
        .gamescope
        .push(GamescopeInvocation {
            wrapper_index: 1,
            source: "steam.launch_options".into(),
            limits: vec![GamescopeLimit {
                kind: GamescopeLimitKind::Foreground,
                value: 120,
            }],
            mangoapp_requested: false,
            flags: Vec::new(),
        });
    r_refresh_only.configuration.pacing.push(PacingLayer {
        source: PacingSource::MangoExplicit,
        origin: None,
        preset: None,
        selection: Selection::Configured,
        declarations: vec![PacingDecl {
            option: OptionKey::MangoFpsLimit,
            value: PacingVal::Rates(vec![60.0]),
            section: 1,
            scope: gsa_collect::collection::pacing::Scope::MatchingExecutable,
        }],
        issue: None,
    });
    assert!(
        find_rule(
            &assess(&r_refresh_only, false).unwrap(),
            "pacing.conflicting_fps_caps"
        )
        .is_none(),
        "Gamescope -r (--nested-refresh) is display refresh rate, not a conflicting FPS cap"
    );

    r.launch.chain.gamescope.push(GamescopeInvocation {
        wrapper_index: 1,
        source: "steam.launch_options".into(),
        limits: vec![GamescopeLimit {
            kind: GamescopeLimitKind::RefreshDivisor,
            value: 120,
        }],
        mangoapp_requested: false,
        flags: Vec::new(),
    });
    r.configuration.pacing.push(PacingLayer {
        source: PacingSource::MangoExplicit,
        origin: None,
        preset: None,
        selection: Selection::Configured,
        declarations: vec![PacingDecl {
            option: OptionKey::MangoFpsLimit,
            value: PacingVal::Rates(vec![60.0]),
            section: 1,
            scope: gsa_collect::collection::pacing::Scope::MatchingExecutable,
        }],
        issue: None,
    });
    // Unselected compatibility-tool protonfix must NOT trigger local_protonfix_overlap.
    let mut r_unselected = r.clone();
    r_unselected.runner.local_protonfixes.push(LocalProtonfix {
        source_kind: "compatibility_tool".into(),
        app_id: 202,
        workarounds: ProtonfixSummary {
            has_fix: true,
            vkd3d_config_tokens: vec!["no_upload_hvv".into()],
            env_vars: vec![ProtonfixEnvVar {
                key: "VKD3D_CONFIG".into(),
                value: "no_upload_hvv".into(),
            }],
            ..Default::default()
        },
    });
    assert!(
        find_rule(
            &assess(&r_unselected, false).unwrap(),
            "proton.local_protonfix_overlap"
        )
        .is_none(),
        "protonfixes from unselected compatibility tools must not trigger overlap"
    );

    r.runner.local_protonfixes.push(LocalProtonfix {
        source_kind: gsa_collect::collection::protonfixes::SOURCE_SELECTED_RUNNER.into(),
        app_id: 202,
        workarounds: ProtonfixSummary {
            has_fix: true,
            vkd3d_config_tokens: vec!["no_upload_hvv".into()],
            env_vars: vec![ProtonfixEnvVar {
                key: "VKD3D_CONFIG".into(),
                value: "no_upload_hvv".into(),
            }],
            ..Default::default()
        },
    });
    r.assessment
        .advice_context
        .as_mut()
        .unwrap()
        .environment
        .insert(
            "VKD3D_CONFIG".into(),
            Declaration {
                value: Value::Tokens(vec!["no_upload_hvv".into()]),
                source: "steam.launch_options".into(),
                kind: FactKind::Configured,
            },
        );
    r.inspection.controllers = Some(Controllers {
        observed: vec![Controller::AnanicyCpp],
        ..Default::default()
    });

    let assessed = assess(&r, false).unwrap();
    assert!(find_rule(&assessed, "pacing.conflicting_fps_caps").is_some());
    let missing_wrapper = find_rule(&assessed, "proton.missing_wrapper").unwrap();
    assert!(
        missing_wrapper
            .basis
            .iter()
            .any(|b| b.contains("gamemoderun") && !b.contains("{details}")),
        "expected missing wrapper details in basis: {:?}",
        missing_wrapper.basis
    );
    let mw_action = missing_wrapper.action.as_ref().unwrap();
    assert_eq!(mw_action.target, "gamemoderun");
    assert!(
        mw_action.instruction.contains("gamemoderun")
            && !mw_action.instruction.contains("{details}"),
        "expected missing wrapper details in instruction: {}",
        mw_action.instruction
    );
    assert!(find_rule(&assessed, "proton.local_protonfix_overlap").is_some());
    assert!(find_rule(&assessed, "cpu.sched_ext_conflict").is_some());
}

#[test]
fn outdated_proton_stale_prefix_obsolete_radv_perftest_and_nvapi() {
    let mut r = ReportBuilder::windows_steam(303)
        .with_gpu(GpuVendor::Amd, "744c", "amdgpu")
        .with_vulkan(GpuVendor::Amd, "744c", VulkanDriverId::MesaRadv)
        .with_graphics_env("RADV_PERFTEST", "aco,gpl,sam,rt", "steam.launch_options")
        .build();
    r.launch.facts.runner.family = ComponentFamily::ValveProton;
    r.launch.facts.runner.version = VersionLabel::new("9.0-4").unwrap();
    r.configuration
        .game_declarations
        .insert("prefix.proton_major".into(), SettingValue::Integer(8));

    // Normal 1-major forward migration (Proton 8 -> 9) must be suppressed.
    let assessed_one_major = assess(&r, false).unwrap();
    assert!(
        find_rule(&assessed_one_major, "proton.stale_prefix_version").is_none(),
        "Normal 1-major forward migration (8 -> 9) should not trigger stale_prefix_version"
    );
    assert!(find_rule(&assessed_one_major, "proton.outdated_runner").is_none());

    // Large forward jump (>= 2 majors: Proton 7 -> 9) must trigger.
    r.configuration
        .game_declarations
        .insert("prefix.proton_major".into(), SettingValue::Integer(7));
    let assessed_jump = assess(&r, false).unwrap();
    assert!(
        find_rule(&assessed_jump, "proton.stale_prefix_version").is_some(),
        "2-major forward jump (7 -> 9) must trigger stale_prefix_version"
    );

    // Prefix downgrade (Proton 10 -> 9) must trigger.
    r.configuration
        .game_declarations
        .insert("prefix.proton_major".into(), SettingValue::Integer(10));
    let assessed = assess(&r, false).unwrap();
    assert!(
        find_rule(&assessed, "proton.stale_prefix_version").is_some(),
        "Prefix downgrade (10 -> 9) must trigger stale_prefix_version"
    );

    let radv = find_rule(&assessed, "graphics.obsolete_radv_perftest")
        .unwrap()
        .action
        .as_ref()
        .unwrap();
    assert_eq!(radv.operation, Operation::Set);
    assert_eq!(radv.value, Some(Value::Tokens(vec!["rt".into()])));

    // Outdated Proton 8 triggers outdated_runner; NVAPI misconfig triggers nvapi_capability
    r.launch.facts.runner.version = VersionLabel::new("8.0-5").unwrap();
    r.configuration.nvapi.declarations.insert(
        "PROTON_FORCE_NVAPI".into(),
        NvapiDeclaration {
            value: NvapiValue::Integer(1),
            source: "steam.launch_options".into(),
            kind: FactKind::Configured,
            sources: vec!["G003".into()],
        },
    );
    let assessed_old = assess(&r, false).unwrap();
    let outdated = find_rule(&assessed_old, "proton.outdated_runner").unwrap();
    assert!(
        outdated.rationale.contains("Proton 8.x") && !outdated.rationale.contains("{actual}"),
        "expected rendered rationale for proton.outdated_runner, got: {}",
        outdated.rationale
    );
    assert!(find_rule(&assessed_old, "graphics.nvapi_capability").is_some());
}

#[test]
fn hybrid_prime_nvidia_dgpu_skips_mesa_cache_nag_and_clean_local_cache() {
    let hybrid = ReportBuilder::windows_steam(404)
        .with_host_capabilities(HostCapabilities {
            distro: Some(DistroFamily::Arch),
            ..Default::default()
        })
        .with_gpu(GpuVendor::Amd, "164e", "amdgpu")
        .with_gpu(GpuVendor::Nvidia, "2c02", "nvidia")
        .with_graphics_env("__NV_PRIME_RENDER_OFFLOAD", "1", "steam.launch_options")
        .with_proton_env("PROTON_LOCAL_SHADER_CACHE", "1", "steam.launch_options")
        .build();
    let assessed = assess(&hybrid, false).unwrap();
    // Hybrid laptop targeting NVIDIA dGPU skips Mesa shader cache nag
    assert!(find_rule(&assessed, "graphics.shader_cache_size").is_none());
    // PROTON_LOCAL_SHADER_CACHE=1 suppresses NVIDIA shader cache disk-size nag
    assert!(find_rule(&assessed, "graphics.nvidia_shader_cache").is_none());

    // Conflicting PRIME offload on hybrid laptop (both __NV_PRIME_RENDER_OFFLOAD and DRI_PRIME)
    let conflict = ReportBuilder::windows_steam(404)
        .with_gpu(GpuVendor::Intel, "9a49", "i915")
        .with_gpu(GpuVendor::Nvidia, "2c02", "nvidia")
        .with_graphics_env("__NV_PRIME_RENDER_OFFLOAD", "1", "steam.launch_options")
        .with_graphics_env("DRI_PRIME", "1", "steam.launch_options")
        .build();
    assert!(
        find_rule(
            &assess(&conflict, false).unwrap(),
            "graphics.hybrid_prime_offload"
        )
        .is_some()
    );
}

#[test]
fn wow64_gated_on_anticheat_no_masking_and_generalized_native_cleanup() {
    use gsa_collect::inspection::{EvidenceKind, FileReport, PeEvidence, PeFormat, Unknown};

    // 1. 32-bit game with anti-cheat does NOT recommend PROTON_USE_WOW64=1, and removes it if set
    let mut ac = ReportBuilder::windows_steam(505)
        .with_host_capabilities(HostCapabilities {
            distro: Some(DistroFamily::Arch),
            ..Default::default()
        })
        .with_proton_env("PROTON_USE_WOW64", "1", "steam.launch_options")
        .build();
    ac.inspection.anti_cheat_hints.push(AntiCheatHint::BattlEye);
    ac.runner.capabilities = Some(gsa_collect::collection::RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec!["PROTON_USE_WOW64".into()],
    });
    ac.inspection.binaries.push(Binary {
        area: Area::Game,
        role: "executable".into(),
        result: FileReport {
            slot: 1,
            identity: None,
            sha256: None,
            evidence: Some(PeEvidence {
                format: PeFormat::Pe32,
                architecture: gsa_collect::inspection::Architecture::X86,
                kind: EvidenceKind::Included,
                import_count: 0,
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
    });
    let ac_assessed = assess(&ac, false).unwrap();
    let wow = find_rule(&ac_assessed, "proton.wow64_and_laa").unwrap();
    assert_eq!(
        wow.action.as_ref().unwrap().operation,
        Operation::RemoveDeclaration
    );

    // 2. Multiple DXVK/debug issues all emit without early-return masking
    let mut multi = ReportBuilder::windows_steam(506)
        .with_graphics_env("DXVK_ASYNC", "1", "steam.launch_options")
        .with_graphics_env("DXVK_STATE_CACHE", "0", "steam.launch_options")
        .with_proton_env("PROTON_DLSS_INDICATOR", "1", "steam.launch_options")
        .build();
    multi.runner.components.push(Metadata {
        component: Component::Dxvk,
        revision: Revision::try_from("b".repeat(40)).unwrap(),
        tag: Some(Tag {
            major: 2,
            minor: 4,
            patch: None,
            commits_after_tag: None,
        }),
        checkout: Checkout::Recorded,
    });
    let multi_assessed = assess(&multi, false).unwrap();
    let dxvk_findings: Vec<_> = multi_assessed
        .findings
        .iter()
        .filter(|f| f.rule_id == "graphics.obsolete_dxvk")
        .collect();
    assert_eq!(dxvk_findings.len(), 3);

    // 3. Native Linux game on Lutris gets generalized Windows/Proton variable cleanup
    let mut lutris_native = ReportBuilder::native_launcher(Launcher::Lutris, "native-hero")
        .with_graphics_env("DXVK_HUD", "fps", "lutris.game")
        .build();
    lutris_native
        .assessment
        .advice_context
        .as_mut()
        .unwrap()
        .environment
        .insert(
            "DXVK_HUD".into(),
            Declaration {
                value: Value::Tokens(vec!["fps".into()]),
                source: "lutris.game".into(),
                kind: FactKind::Configured,
            },
        );
    let lutris_assessed = assess(&lutris_native, false).unwrap();
    let cleanup = find_rule(&lutris_assessed, "cs2.native_proton_declarations").unwrap();
    assert_eq!(
        cleanup.action.as_ref().unwrap().value,
        Some(Value::Tokens(vec!["DXVK_HUD".into()]))
    );
    assert!(
        cleanup
            .action
            .as_ref()
            .unwrap()
            .instruction
            .contains("Lutris")
    );
}

#[test]
fn dsl_rules_apply_finalize_action_for_shared_origin_and_faugus_envar() {
    use gsa_collect::collection::{
        launcher_config::{EnvironmentOrder, LauncherConfiguration},
        pacing::Origin,
    };

    // 1. Shared/global RemoveDeclaration on DSL rule rewrites instruction & rollback to global profile.
    let mut shared = ReportBuilder::windows_steam(601)
        .with_gpu(GpuVendor::Amd, "744c", "amdgpu")
        .with_vulkan(GpuVendor::Amd, "744c", VulkanDriverId::MesaRadv)
        .with_graphics_env("RADV_PERFTEST", "aco,gpl", "gsa.global")
        .build();
    shared.configuration.graphics[0].origin = Some(Origin::GsaGlobal);
    let shared_assessed = assess(&shared, false).unwrap();
    let radv_shared = find_rule(&shared_assessed, "graphics.obsolete_radv_perftest").unwrap();
    let act_shared = radv_shared.action.as_ref().unwrap();
    assert_eq!(act_shared.operation, Operation::RemoveDeclaration);
    assert!(
        act_shared.instruction.contains("GSA global profile"),
        "expected global profile location in instruction: {}",
        act_shared.instruction
    );
    assert!(
        act_shared
            .rollback
            .as_deref()
            .is_some_and(|rb| rb.contains("GSA global profile")),
        "expected global profile location in rollback: {:?}",
        act_shared.rollback
    );
    assert!(
        act_shared
            .conditions
            .iter()
            .any(|c| c.contains("shared/global profile")),
        "expected shared-profile condition: {:?}",
        act_shared.conditions
    );

    // 2. Faugus global envar.json suppresses DSL Operation::Set that would be clobbered.
    let mut faugus = ReportBuilder::windows_steam(602)
        .with_gpu(GpuVendor::Amd, "744c", "amdgpu")
        .with_vulkan(GpuVendor::Amd, "744c", VulkanDriverId::MesaRadv)
        .with_graphics_env("RADV_PERFTEST", "aco,rt", "faugus.environment")
        .build();
    faugus.integration.launcher = Launcher::Faugus;
    faugus.launch.launcher_configuration = Some(LauncherConfiguration {
        wine: None,
        complete: true,
        launch_unresolved: false,
        controls: Vec::new(),
        environment_order: EnvironmentOrder::FaugusGlobalLast,
    });
    faugus.configuration.graphics[0].origin = Some(Origin::FaugusEnvironment);
    let faugus_assessed = assess(&faugus, false).unwrap();
    let radv_faugus = find_rule(&faugus_assessed, "graphics.obsolete_radv_perftest").unwrap();
    assert_eq!(radv_faugus.status, Status::NeedsEvidence);
    assert!(radv_faugus.action.is_none());
    assert!(
        radv_faugus.missing.iter().any(|m| m.contains("envar.json")),
        "expected Faugus envar.json blocker in missing: {:?}",
        radv_faugus.missing
    );
}

#[test]
fn leftover_debug_flags_uses_consolidated_facts_has_mangohud() {
    use gsa_collect::collection::pacing::Choice;

    let mut r = ReportBuilder::windows_steam(603)
        .with_graphics_env("DXVK_HUD", "fps", "steam.launch_options")
        .build();
    // Disabled pacing layer does not report overlapping MangoHud.
    r.configuration.pacing.push(PacingLayer {
        source: PacingSource::MangoExplicit,
        origin: None,
        preset: None,
        selection: Selection::Disabled,
        declarations: vec![PacingDecl {
            option: OptionKey::MangoMethod,
            value: PacingVal::Choice(Choice::Late),
            section: 1,
            scope: gsa_collect::collection::pacing::Scope::MatchingExecutable,
        }],
        issue: None,
    });
    let disabled_out = assess(&r, false).unwrap();
    let hud_disabled = find_rule(&disabled_out, "graphics.leftover_debug_flags").unwrap();
    assert!(
        hud_disabled
            .basis
            .iter()
            .all(|b| !b.contains("overlapping overlays")),
        "disabled MangoHud pacing layer must not claim overlapping overlays: {:?}",
        hud_disabled.basis
    );

    // Configured MangoMethod pacing layer triggers overlapping overlays basis via facts.has_mangohud.
    r.configuration.pacing[0].selection = Selection::Configured;
    let configured_out = assess(&r, false).unwrap();
    let hud_configured = find_rule(&configured_out, "graphics.leftover_debug_flags").unwrap();
    assert!(
        hud_configured
            .basis
            .iter()
            .any(|b| b.contains("overlapping overlays")),
        "configured MangoHud pacing layer should trigger overlapping overlays basis: {:?}",
        hud_configured.basis
    );
}

#[test]
fn missing_steam_runtime_ntsync_rlimit_dxvk3_fps_cap_and_enable_hdr_wsi_guards() {
    use gsa_collect::collection::{RuntimeSelection, SteamRuntime};

    // 1. proton.missing_steam_runtime fires when Steam runtime dependency is not installed
    let mut r_rt = ReportBuilder::windows_steam(701).build();
    r_rt.runner.execution.as_mut().unwrap().steam_runtime = Some(RuntimeSelection {
        runtime: SteamRuntime::Sniper,
        source: "runner.toolmanifest".into(),
        installation_found: false,
    });
    let out_rt = assess(&r_rt, false).unwrap();
    let rt_finding = find_rule(&out_rt, "proton.missing_steam_runtime")
        .expect("missing Sniper runtime should fire proton.missing_steam_runtime");
    assert!(
        rt_finding
            .basis
            .iter()
            .any(|b| b.contains("Steam Linux Runtime 3.0 (sniper)") && b.contains("1628350")),
        "expected runtime name and App ID in basis: {:?}",
        rt_finding.basis
    );
    r_rt.runner
        .execution
        .as_mut()
        .unwrap()
        .steam_runtime
        .as_mut()
        .unwrap()
        .installation_found = true;
    assert!(
        find_rule(
            &assess(&r_rt, false).unwrap(),
            "proton.missing_steam_runtime"
        )
        .is_none(),
        "installed Steam Linux Runtime must not fire"
    );

    // 2. cpu.rlimit_nofile is suppressed when /dev/ntsync is available on the host
    let mut r_lim = ReportBuilder::windows_steam(702)
        .with_telemetry(HostTelemetry {
            rlimit_nofile: Some(RlimitNofile {
                soft: Some(1024),
                hard: Some(4096),
            }),
            ..Default::default()
        })
        .with_host_capabilities(HostCapabilities {
            ntsync_device: true,
            ..Default::default()
        })
        .build();
    assert!(
        find_rule(&assess(&r_lim, false).unwrap(), "cpu.rlimit_nofile").is_none(),
        "cpu.rlimit_nofile should be suppressed when host has /dev/ntsync"
    );
    r_lim
        .system
        .host_capabilities
        .as_mut()
        .unwrap()
        .ntsync_device = false;
    assert!(
        find_rule(&assess(&r_lim, false).unwrap(), "cpu.rlimit_nofile").is_some(),
        "cpu.rlimit_nofile should fire when /dev/ntsync is absent"
    );

    // 3. pacing.conflicting_fps_caps ignores DXVK_FRAME_RATE on DXVK 3.x+
    let mut r_fps = ReportBuilder::windows_steam(703).build();
    r_fps.configuration.pacing.push(PacingLayer {
        source: PacingSource::MangoExplicit,
        origin: None,
        preset: None,
        selection: Selection::Configured,
        declarations: vec![PacingDecl {
            option: OptionKey::MangoFpsLimit,
            value: PacingVal::Rates(vec![120.0]),
            section: 1,
            scope: gsa_collect::collection::pacing::Scope::MatchingExecutable,
        }],
        issue: None,
    });
    r_fps.configuration.pacing.push(PacingLayer {
        source: PacingSource::DxvkEnvironment,
        origin: None,
        preset: None,
        selection: Selection::Configured,
        declarations: vec![PacingDecl {
            option: OptionKey::DxvkFpsEnvironment,
            value: PacingVal::Rates(vec![60.0]),
            section: 1,
            scope: gsa_collect::collection::pacing::Scope::Global,
        }],
        issue: None,
    });
    r_fps.runner.components = vec![Metadata {
        component: Component::Dxvk,
        revision: Revision::try_from("1".repeat(40)).unwrap(),
        tag: Some(Tag {
            major: 3,
            minor: 1,
            patch: Some(0),
            commits_after_tag: None,
        }),
        checkout: Checkout::Recorded,
    }];
    assert!(
        find_rule(
            &assess(&r_fps, false).unwrap(),
            "pacing.conflicting_fps_caps"
        )
        .is_none(),
        "DXVK 3.x ignores DXVK_FRAME_RATE and must not trigger conflicting FPS caps"
    );
    r_fps.runner.components[0].tag.as_mut().unwrap().major = 2;
    assert!(
        find_rule(
            &assess(&r_fps, false).unwrap(),
            "pacing.conflicting_fps_caps"
        )
        .is_some(),
        "DXVK 2.x still honors DXVK_FRAME_RATE and should trigger conflicting FPS caps"
    );

    // 4. ENABLE_HDR_WSI=1 on Wayland is flagged for removal on Mesa >= 25.1 / NVIDIA >= 595,
    //    and preserved on older drivers.
    let mut r_wsi = ReportBuilder::windows_steam(704).build();
    r_wsi.system.session = Some("wayland".into());
    r_wsi.system.vulkan_devices = vec![gsa_collect::collection::vulkan_probe::VulkanDevice {
        vendor: GpuVendor::Amd,
        pci_device: "744c".into(),
        api_version: "1.4.305".into(),
        driver_id: VulkanDriverId::MesaRadv,
        driver_version: Some("25.1.3".into()),
        extensions: Vec::new(),
    }];
    r_wsi
        .assessment
        .advice_context
        .as_mut()
        .unwrap()
        .environment
        .insert(
            "ENABLE_HDR_WSI".into(),
            Declaration {
                value: Value::Integer(1),
                source: "steam.launch_options".into(),
                kind: FactKind::Configured,
            },
        );
    let wsi_out = assess(&r_wsi, false).unwrap();
    let wsi_finding = find_rule(&wsi_out, "proton.hdr_prerequisites")
        .expect("Mesa 25.1+ with ENABLE_HDR_WSI=1 on Wayland should recommend removal");
    assert_eq!(
        wsi_finding.action.as_ref().unwrap().target,
        "ENABLE_HDR_WSI"
    );
    assert_eq!(
        wsi_finding.action.as_ref().unwrap().operation,
        Operation::RemoveDeclaration
    );

    r_wsi.system.vulkan_devices[0].driver_version = Some("24.3.4".into());
    assert!(
        find_rule(&assess(&r_wsi, false).unwrap(), "proton.hdr_prerequisites").is_none(),
        "Mesa 24.3 lacks native color-management-v1 and must not flag ENABLE_HDR_WSI=1"
    );
}

#[test]
fn deep_rule_audit_regression_guards() {
    use gsa_collect::collection::graphics::{Checkout, Component, Metadata, Tag};
    use gsa_collect::collection::system::{CpuTopology, CpuVendor, HostTelemetry, RlimitNofile};
    use gsa_collect::collection::{Binary, RunnerCapabilities};
    use gsa_collect::inspection::{
        Architecture, EvidenceKind, FileReport, Library, PeEvidence, PeFormat, Unknown,
    };
    use gsa_core::versions::Revision;
    use std::collections::BTreeSet;

    // 1. split_lock_mitigate: suppressed on AMD Zen 1-4 (cpu_has_split_or_bus_lock_detect=Some(false)),
    //    fires on AMD Zen 5 (Some(true)) on Windows games, suppressed on native Linux.
    let mut r_sl = ReportBuilder::windows_steam(801)
        .with_telemetry(HostTelemetry {
            split_lock_mitigate: Some(1),
            cpu_topology: Some(CpuTopology {
                logical_cpus: 16,
                physical_cores: Some(8),
                vendor: Some(CpuVendor::Amd),
                ..Default::default()
            }),
            cpu_has_split_or_bus_lock_detect: Some(false),
            ..Default::default()
        })
        .build();
    assert!(
        find_rule(&assess(&r_sl, false).unwrap(), "cpu.split_lock_mitigate").is_none(),
        "AMD Zen 1-4 without split_lock_detect/bus_lock_detect must not trigger split_lock_mitigate"
    );
    r_sl.system
        .telemetry
        .as_mut()
        .unwrap()
        .cpu_has_split_or_bus_lock_detect = Some(true);
    assert!(
        find_rule(&assess(&r_sl, false).unwrap(), "cpu.split_lock_mitigate").is_some(),
        "AMD Zen 5 with bus_lock_detect should trigger split_lock_mitigate on Windows games"
    );

    // 2. rlimit_nofile: suppressed on Linux 6.8 with FSync active, fires when PROTON_NO_FSYNC=1.
    let mut r_nf = ReportBuilder::windows_steam(802)
        .with_telemetry(HostTelemetry {
            rlimit_nofile: Some(RlimitNofile {
                soft: Some(1024),
                hard: Some(4096),
            }),
            ..Default::default()
        })
        .build();
    r_nf.system.kernel = Some("6.8.0".into());
    assert!(
        find_rule(&assess(&r_nf, false).unwrap(), "cpu.rlimit_nofile").is_none(),
        "Linux 6.8 with active FSync does not use ESync eventfds"
    );
    gsa_collect::collection::proton_config::record(
        &mut r_nf.configuration.proton,
        "PROTON_NO_FSYNC",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );
    assert!(
        find_rule(&assess(&r_nf, false).unwrap(), "cpu.rlimit_nofile").is_some(),
        "With PROTON_NO_FSYNC=1 and no ntsync, low RLIMIT_NOFILE affects ESync"
    );

    // 3. CachyOS v3/v4 microarch suffix must NOT parse as Proton 3 / 4.
    let mut r_v3 = ReportBuilder::windows_steam(803).build();
    r_v3.runner.selection = Some(gsa_collect::collection::RunnerSelection {
        name: "proton-cachyos-20260501-x86_64-v3".into(),
        source: "steam.app_mapping".into(),
        installation_found: true,
    });
    assert!(
        find_rule(&assess(&r_v3, false).unwrap(), "proton.outdated_runner").is_none(),
        "x86_64-v3 suffix must not be parsed as Proton major version 3"
    );

    // 4. Mesa NVK (nouveau) gets Mesa shader cache and never proprietary NVIDIA cache or DLSS upgrade.
    let mut r_nvk = ReportBuilder::windows_steam(804)
        .with_gpu(GpuVendor::Nvidia, "2c02", "nouveau")
        .with_vulkan(GpuVendor::Nvidia, "2c02", VulkanDriverId::MesaNvk)
        .with_host_capabilities(HostCapabilities {
            distro: Some(DistroFamily::Arch),
            ..Default::default()
        })
        .build();
    r_nvk.runner.capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec!["PROTON_DLSS_UPGRADE".into()],
    });
    r_nvk.inspection.binaries.push(Binary {
        area: Area::Game,
        role: "dlss_component".into(),
        result: FileReport {
            slot: 1,
            identity: None,
            sha256: None,
            evidence: None,
            issue: None,
        },
    });
    let nvk_out = assess(&r_nvk, false).unwrap();
    assert!(
        find_rule(&nvk_out, "graphics.nvidia_shader_cache").is_none(),
        "NVK must not recommend proprietary __GL_SHADER_DISK_CACHE_SIZE"
    );
    assert!(
        find_rule(&nvk_out, "proton.dlss_upgrade").is_none(),
        "NVK must not recommend proprietary PROTON_DLSS_UPGRADE=1"
    );
    assert_eq!(
        find_rule(&nvk_out, "graphics.shader_cache_size")
            .and_then(|f| f.action.as_ref())
            .map(|a| a.target.as_str()),
        Some("MESA_SHADER_CACHE_MAX_SIZE"),
        "NVK uses Mesa shader cache"
    );

    // 5. Hybrid AMD iGPU (Mesa 25.1+) + NVIDIA dGPU (< 595) must NOT remove ENABLE_HDR_WSI=1.
    let mut r_hyb = ReportBuilder::windows_steam(805)
        .with_gpu(GpuVendor::Amd, "15bf", "amdgpu")
        .with_gpu(GpuVendor::Nvidia, "2c02", "nvidia")
        .build();
    r_hyb.system.session = Some("wayland".into());
    r_hyb.system.vulkan_devices = vec![
        gsa_collect::collection::vulkan_probe::VulkanDevice {
            vendor: GpuVendor::Amd,
            pci_device: "15bf".into(),
            api_version: "1.4.305".into(),
            driver_id: VulkanDriverId::MesaRadv,
            driver_version: Some("25.1.3".into()),
            extensions: Vec::new(),
        },
        gsa_collect::collection::vulkan_probe::VulkanDevice {
            vendor: GpuVendor::Nvidia,
            pci_device: "2c02".into(),
            api_version: "1.4.305".into(),
            driver_id: VulkanDriverId::NvidiaProprietary,
            driver_version: Some("580.82.09".into()),
            extensions: Vec::new(),
        },
    ];
    r_hyb
        .assessment
        .advice_context
        .as_mut()
        .unwrap()
        .environment
        .insert(
            "ENABLE_HDR_WSI".into(),
            Declaration {
                value: Value::Integer(1),
                source: "steam.launch_options".into(),
                kind: FactKind::Configured,
            },
        );
    assert!(
        find_rule(&assess(&r_hyb, false).unwrap(), "proton.hdr_prerequisites").is_none(),
        "Hybrid AMD iGPU (Mesa 25.1+) + NVIDIA dGPU (<595) must not remove ENABLE_HDR_WSI=1"
    );

    // 6. Ryzen RDNA 3 iGPU + NVIDIA RTX dGPU must NOT ask to redirect FSR 4 to the iGPU.
    r_hyb.runner.capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec![
            "PROTON_FSR4_UPGRADE".into(),
            "PROTON_FSR4_RDNA3_UPGRADE".into(),
        ],
    });
    r_hyb.inspection.binaries.push(Binary {
        area: Area::Game,
        role: "fsr31_component".into(),
        result: FileReport {
            slot: 1,
            identity: None,
            sha256: None,
            evidence: None,
            issue: None,
        },
    });
    assert!(
        find_rule(&assess(&r_hyb, false).unwrap(), "proton.fsr4_upgrade").is_none(),
        "Hybrid Ryzen RDNA 3 iGPU + NVIDIA dGPU must not emit FSR4 NeedsEvidence asking to target the iGPU"
    );

    // 7. VKD3D-Proton 3.2+ (default_on) must NOT recommend setting removed descriptor_heap token.
    let mut r_vkd3d = ReportBuilder::windows_steam(806)
        .with_gpu(GpuVendor::Nvidia, "2c02", "nvidia")
        .build();
    r_vkd3d.system.vulkan_devices = vec![gsa_collect::collection::vulkan_probe::VulkanDevice {
        vendor: GpuVendor::Nvidia,
        pci_device: "2c02".into(),
        api_version: "1.4.357".into(),
        driver_id: VulkanDriverId::NvidiaProprietary,
        driver_version: Some("620.85.02".into()),
        extensions: vec![gsa_collect::collection::vulkan_probe::VulkanExtension::ExtDescriptorHeap],
    }];
    r_vkd3d.runner.components = vec![Metadata {
        component: Component::Vkd3dProton,
        revision: Revision::try_from("b".repeat(40)).unwrap(),
        tag: Some(Tag {
            major: 3,
            minor: 2,
            patch: Some(0),
            commits_after_tag: None,
        }),
        checkout: Checkout::Recorded,
    }];
    r_vkd3d.inspection.binaries.push(Binary {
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
                imported_libraries: BTreeSet::from([Library::D3d12]),
                imported_symbols: BTreeSet::new(),
                exported_symbols: BTreeSet::new(),
                fixed_version: None,
                configured_use: Unknown::Unknown,
                runtime_use: Unknown::Unknown,
                component_identity: Unknown::Unknown,
            }),
            issue: None,
        },
    });
    let vkd3d_out = assess(&r_vkd3d, false).unwrap();
    let vkd3d_finding = find_rule(&vkd3d_out, "graphics.vkd3d_descriptor_heap")
        .expect("VKD3D-Proton 3.2+ should emit Keep for descriptor_heap");
    assert_eq!(
        vkd3d_finding.action.as_ref().unwrap().operation,
        Operation::Keep,
        "VKD3D-Proton 3.2+ enables descriptor_heap by default and must not emit Set descriptor_heap"
    );

    // 8. Unreal saved FrameRateLimit=0 (Unlimited) clears default FrameRateLimit=60.
    let mut r_ue = ReportBuilder::windows_steam(807).build();
    r_ue.configuration.game_declarations.insert(
        "unreal.default.FrameRateLimit".into(),
        SettingValue::Integer(60),
    );
    r_ue.configuration.game_declarations.insert(
        "unreal.saved_windows.FrameRateLimit".into(),
        SettingValue::Integer(0),
    );
    r_ue.configuration.pacing.push(PacingLayer {
        source: PacingSource::MangoExplicit,
        origin: None,
        preset: None,
        selection: Selection::Configured,
        declarations: vec![PacingDecl {
            option: OptionKey::MangoFpsLimit,
            value: PacingVal::Rates(vec![120.0]),
            section: 1,
            scope: gsa_collect::collection::pacing::Scope::MatchingExecutable,
        }],
        issue: None,
    });
    assert!(
        find_rule(
            &assess(&r_ue, false).unwrap(),
            "pacing.conflicting_fps_caps"
        )
        .is_none(),
        "unreal.saved_windows.FrameRateLimit=0 clears unreal.default.FrameRateLimit=60"
    );

    // 9. Root-owned ananicy-cpp in controllers.name_only triggers sched_ext_conflict.
    let mut r_scx = ReportBuilder::windows_steam(808)
        .with_host_capabilities(HostCapabilities {
            sched_ext_active: true,
            ..Default::default()
        })
        .build();
    r_scx.inspection.controllers = Some(Controllers {
        name_only: vec![Controller::AnanicyCpp],
        ..Default::default()
    });
    assert!(
        find_rule(&assess(&r_scx, false).unwrap(), "cpu.sched_ext_conflict").is_some(),
        "Root-owned ananicy-cpp in controllers.name_only must be detected by sched_ext_conflict"
    );

    // 10. Global gsa.global Proton var must NOT trigger cs2.native_proton_declarations on native Linux.
    let mut r_nat = ReportBuilder::windows_steam(809).build();
    r_nat.runner.execution.as_mut().unwrap().platform =
        gsa_collect::collection::LaunchPlatform::NativeLinux;
    gsa_collect::collection::proton_config::record(
        &mut r_nat.configuration.proton,
        "PROTON_USE_NTSYNC",
        "1",
        "gsa.global",
        Selection::Configured,
    );
    assert!(
        find_rule(
            &assess(&r_nat, false).unwrap(),
            "cs2.native_proton_declarations"
        )
        .is_none(),
        "Shared gsa.global Proton defaults must not be flagged for per-game removal on native Linux"
    );
}

#[test]
fn m4_track1_fact_view_mangohud_and_env_vars() {
    use crate::advice::facts::FactView;
    use gsa_core::advice_model::{Context, Declaration};

    let ctx = Context::default();

    // 1. MANGOHUD=1 -> has_mangohud == true, env_value readable
    let r_mh1 = ReportBuilder::windows_steam(901)
        .with_graphics_env("MANGOHUD", "1", "steam.launch_options")
        .with_graphics_env("ENABLE_VKBASALT", "1", "steam.launch_options")
        .with_graphics_env(
            "MESA_VK_WSI_PRESENT_MODE",
            "mailbox",
            "steam.launch_options",
        )
        .with_graphics_env(
            "DXVK_FILTER_DEVICE_NAME",
            "Radeon RX 7900 XTX",
            "steam.launch_options",
        )
        .build();
    let fv1 = FactView::build(&r_mh1, &ctx);
    assert!(fv1.has_mangohud);
    assert_eq!(fv1.env_value("MANGOHUD"), Some("1"));
    assert_eq!(fv1.env_value("ENABLE_VKBASALT"), Some("1"));
    assert_eq!(fv1.env_value("MESA_VK_WSI_PRESENT_MODE"), Some("mailbox"));
    assert_eq!(
        fv1.env_value("DXVK_FILTER_DEVICE_NAME"),
        Some("Radeon RX 7900 XTX")
    );

    // 2. MANGOHUD_DLSYM=1 or MANGOHUD_CONFIG alone -> has_mangohud == true
    let r_dlsym = ReportBuilder::windows_steam(902)
        .with_graphics_env("MANGOHUD_DLSYM", "1", "steam.launch_options")
        .build();
    let fv_dlsym = FactView::build(&r_dlsym, &ctx);
    assert!(fv_dlsym.has_mangohud);
    assert_eq!(fv_dlsym.env_value("MANGOHUD_DLSYM"), Some("1"));

    let mut r_cfg = ReportBuilder::windows_steam(903).build();
    r_cfg
        .configuration
        .pacing
        .push(gsa_collect::collection::pacing::Layer {
            source: gsa_collect::collection::pacing::Source::MangoEnvironment,
            origin: Some(gsa_collect::collection::pacing::Origin::SteamLaunchOptions),
            preset: None,
            selection: Selection::Configured,
            declarations: Vec::new(),
            issue: None,
        });
    let mut ctx_cfg = Context::default();
    ctx_cfg.environment.insert(
        "MANGOHUD_CONFIG".into(),
        Declaration {
            kind: gsa_core::model::FactKind::Configured,
            value: Value::Tokens(vec!["fps_limit=60".into()]),
            source: "steam.launch_options".into(),
        },
    );
    assert!(FactView::build(&r_cfg, &ctx_cfg).has_mangohud);

    // 3. Explicit MANGOHUD=0 overrides MANGOHUD_CONFIG -> has_mangohud == false
    let mut r_off = ReportBuilder::windows_steam(904)
        .with_graphics_env("MANGOHUD", "0", "steam.launch_options")
        .build();
    r_off
        .configuration
        .pacing
        .push(gsa_collect::collection::pacing::Layer {
            source: gsa_collect::collection::pacing::Source::MangoEnvironment,
            origin: Some(gsa_collect::collection::pacing::Origin::SteamLaunchOptions),
            preset: None,
            selection: Selection::Configured,
            declarations: Vec::new(),
            issue: None,
        });
    assert!(!FactView::build(&r_off, &ctx_cfg).has_mangohud);
}

#[test]
fn m4_track2_launcher_toggles_and_wrappers() {
    use gsa_collect::collection::{
        AntiCheatHint, Area, Binary, Wrapper,
        wrappers::{WrapperFile, WrapperLocation},
    };
    use gsa_collect::inspection::{
        Architecture, EvidenceKind, FileReport, Library, PeEvidence, PeFormat, Symbol, Unknown,
    };
    use std::collections::BTreeSet;

    // 1. Heroic EAC runtime disabled on matching anti-cheat game
    let mut r_eac = ReportBuilder::windows_steam(910).build();
    r_eac.integration.launcher = Launcher::Heroic;
    r_eac
        .configuration
        .tools
        .insert("heroic.eacRuntime".into(), SettingValue::Boolean(false));
    r_eac
        .inspection
        .anti_cheat_hints
        .push(AntiCheatHint::EasyAntiCheat);
    let a_eac = assess(&r_eac, false).unwrap();
    assert!(
        find_rule(&a_eac, "proton.launcher_anticheat_runtime").is_some(),
        "Expected proton.launcher_anticheat_runtime in {:?}",
        a_eac
            .findings
            .iter()
            .map(|f| &f.rule_id)
            .collect::<Vec<_>>()
    );

    // Without anti-cheat game declaration/hint, should not trigger
    r_eac.inspection.anti_cheat_hints.clear();
    assert!(
        find_rule(
            &assess(&r_eac, false).unwrap(),
            "proton.launcher_anticheat_runtime"
        )
        .is_none()
    );

    // 2. Lutris BattlEye disabled on BattlEye game + missing umu on Proton layout
    let mut r_be = ReportBuilder::windows_steam(911).build();
    r_be.integration.launcher = Launcher::Lutris;
    r_be.inspection
        .anti_cheat_hints
        .push(AntiCheatHint::BattlEye);
    r_be.launch.launcher_configuration = Some(
        gsa_collect::collection::launcher_config::LauncherConfiguration {
            environment_order:
                gsa_collect::collection::launcher_config::EnvironmentOrder::LutrisCascade,
            wine: Some(gsa_collect::collection::lutris_wine::Setup {
                layout: gsa_collect::collection::lutris_wine::Layout::Proton,
                umu_found: false,
                issue: None,
                dxvk: Default::default(),
                vkd3d: Default::default(),
                dll_overrides: false,
            }),
            complete: true,
            launch_unresolved: false,
            controls: Vec::new(),
        },
    );
    r_be.configuration
        .tools
        .insert("lutris.wine.battleye".into(), SettingValue::Boolean(false));
    r_be.launch.facts.runner.family = ComponentFamily::ValveProton;
    let a_be = assess(&r_be, false).unwrap();
    assert!(
        find_rule(&a_be, "proton.launcher_anticheat_runtime").is_some(),
        "Expected proton.launcher_anticheat_runtime in {:?}",
        a_be.findings.iter().map(|f| &f.rule_id).collect::<Vec<_>>()
    );
    assert!(
        find_rule(&a_be, "proton.lutris_missing_umu").is_some(),
        "Expected proton.lutris_missing_umu in {:?}",
        a_be.findings.iter().map(|f| &f.rule_id).collect::<Vec<_>>()
    );

    // 3. Launcher DXVK/VKD3D disabled on D3D11/D3D12 Windows game vs WineD3D
    let make_d3d11_exe = || Binary {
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
                imported_libraries: [Library::D3d11].into_iter().collect(),
                imported_symbols: [Symbol::D3d11CreateDevice].into_iter().collect(),
                exported_symbols: BTreeSet::new(),
                fixed_version: None,
                configured_use: Unknown::Unknown,
                runtime_use: Unknown::Unknown,
                component_identity: Unknown::Unknown,
            }),
            issue: None,
        },
    };
    let mut r_dxvk = ReportBuilder::windows_steam(912).build();
    r_dxvk.integration.launcher = Launcher::Heroic;
    r_dxvk.inspection.binaries.push(make_d3d11_exe());
    r_dxvk.configuration.tools.insert(
        "heroic.autoInstallDxvk".into(),
        SettingValue::Boolean(false),
    );
    assert!(
        find_rule(
            &assess(&r_dxvk, false).unwrap(),
            "graphics.launcher_dxvk_vkd3d_disabled"
        )
        .is_some()
    );

    // Suppressed when game intentionally uses WineD3D
    let mut r_wined3d = ReportBuilder::windows_steam(913)
        .with_proton_env("PROTON_USE_WINED3D", "1", "steam.launch_options")
        .build();
    r_wined3d.integration.launcher = Launcher::Heroic;
    r_wined3d.inspection.binaries.push(make_d3d11_exe());
    r_wined3d.configuration.tools.insert(
        "heroic.autoInstallDxvk".into(),
        SettingValue::Boolean(false),
    );
    assert!(
        find_rule(
            &assess(&r_wined3d, false).unwrap(),
            "graphics.launcher_dxvk_vkd3d_disabled"
        )
        .is_none()
    );

    // 4. Launcher NVAPI disabled on NVIDIA RTX + DLSS/Streamline vs pre-RTX GTX
    let mut r_nvapi = ReportBuilder::windows_steam(914)
        .with_gpu(GpuVendor::Nvidia, "2684", "nvidia") // RTX 4090
        .build();
    r_nvapi.integration.launcher = Launcher::Heroic;
    r_nvapi.configuration.tools.insert(
        "heroic.autoInstallNvapi".into(),
        SettingValue::Boolean(false),
    );
    r_nvapi.inspection.binaries.push(Binary {
        area: Area::Game,
        role: "dlss_component".into(),
        result: FileReport {
            slot: 1,
            identity: None,
            sha256: None,
            evidence: None,
            issue: None,
        },
    });
    assert!(
        find_rule(
            &assess(&r_nvapi, false).unwrap(),
            "graphics.launcher_nvapi_disabled"
        )
        .is_some()
    );

    let mut r_gtx = ReportBuilder::windows_steam(915)
        .with_gpu(GpuVendor::Nvidia, "1b80", "nvidia") // GTX 1080
        .build();
    r_gtx.integration.launcher = Launcher::Heroic;
    r_gtx.configuration.tools.insert(
        "heroic.autoInstallNvapi".into(),
        SettingValue::Boolean(false),
    );
    r_gtx.inspection.binaries.push(Binary {
        area: Area::Game,
        role: "dlss_component".into(),
        result: FileReport {
            slot: 1,
            identity: None,
            sha256: None,
            evidence: None,
            issue: None,
        },
    });
    assert!(
        find_rule(
            &assess(&r_gtx, false).unwrap(),
            "graphics.launcher_nvapi_disabled"
        )
        .is_none()
    );

    // 5. Explicit non-executable WrapperFile blocks setup -> proton.missing_wrapper
    let mut r_wrap = ReportBuilder::windows_steam(916).build();
    r_wrap.launch.wrapper_files.push(WrapperFile {
        wrapper: Wrapper::Mangohud,
        location: WrapperLocation::ExplicitPath,
        bytes: Some(64),
        executable_bits: Some(false),
        issue: None,
    });
    assert!(
        find_rule(&assess(&r_wrap, false).unwrap(), "proton.missing_wrapper").is_some(),
        "Non-executable explicit wrapper script must trigger proton.missing_wrapper"
    );
}

#[test]
fn m4_track2_extended_vulkan_and_d3d12_trailing_args() {
    use crate::advice::game_api::{D3d12Evidence, classify_d3d12};
    use gsa_collect::collection::{
        Area, Binary, Method, Observation,
        cyberpunk::{Mode, SOURCE as CYBERPUNK_SOURCE, Settings as CyberpunkSettings},
        system::HostTelemetry,
        vulkan_probe::{ExtendedVulkanDevice, ExtendedVulkanExtension, VulkanDriverId},
    };
    use gsa_collect::inspection::{
        Architecture, EvidenceKind, FileReport, Library, PeEvidence, PeFormat, Symbol, Unknown,
    };
    use gsa_core::{advice_model::Context, model::FactKind};
    use std::collections::BTreeSet;

    // 1. VKD3D_CONFIG=dxr without KHR RT extensions -> graphics.vkd3d_dxr_unsupported
    let mut r_dxr = ReportBuilder::windows_steam(920)
        .with_gpu(GpuVendor::Amd, "744c", "amdgpu")
        .with_vulkan(GpuVendor::Amd, "744c", VulkanDriverId::MesaRadv)
        .with_graphics_env("VKD3D_CONFIG", "dxr", "steam.launch_options")
        .build();
    let amd_vk_dev = r_dxr.system.vulkan_devices[0].clone();
    r_dxr.system.telemetry = Some(HostTelemetry {
        extended_vulkan: vec![ExtendedVulkanDevice {
            device: amd_vk_dev.clone(),
            driver_info_version: None,
            extended_extensions: vec![ExtendedVulkanExtension::ExtGraphicsPipelineLibrary],
        }],
        ..Default::default()
    });
    assert!(
        find_rule(
            &assess(&r_dxr, false).unwrap(),
            "graphics.vkd3d_dxr_unsupported"
        )
        .is_some()
    );

    // With KHR RT extensions -> suppressed
    r_dxr.system.telemetry.as_mut().unwrap().extended_vulkan[0]
        .extended_extensions
        .extend([
            ExtendedVulkanExtension::KhrRayTracingPipeline,
            ExtendedVulkanExtension::KhrAccelerationStructure,
        ]);
    assert!(
        find_rule(
            &assess(&r_dxr, false).unwrap(),
            "graphics.vkd3d_dxr_unsupported"
        )
        .is_none()
    );

    // 2. PROTON_ENABLE_HDR=1 without ExtHdrMetadata, and DXVK_HDR=1 on X11
    let mut r_hdr = ReportBuilder::windows_steam(921)
        .with_gpu(GpuVendor::Amd, "744c", "amdgpu")
        .with_vulkan(GpuVendor::Amd, "744c", VulkanDriverId::MesaRadv)
        .with_proton_env("PROTON_ENABLE_HDR", "1", "steam.launch_options")
        .with_graphics_env("DXVK_HDR", "1", "steam.launch_options")
        .with_telemetry(HostTelemetry {
            extended_vulkan: vec![ExtendedVulkanDevice {
                device: amd_vk_dev.clone(),
                driver_info_version: None,
                extended_extensions: vec![ExtendedVulkanExtension::ExtGraphicsPipelineLibrary],
            }],
            ..Default::default()
        })
        .build();
    r_hdr.system.session = Some("x11".into());
    assert!(find_rule(&assess(&r_hdr, false).unwrap(), "proton.hdr_prerequisites").is_some());

    // 3. DXVK_ASYNC gated on ExtGraphicsPipelineLibrary
    let mut r_async = ReportBuilder::windows_steam(922)
        .with_gpu(GpuVendor::Amd, "744c", "amdgpu")
        .with_vulkan(GpuVendor::Amd, "744c", VulkanDriverId::MesaRadv)
        .with_graphics_env("DXVK_ASYNC", "1", "steam.launch_options")
        .with_telemetry(HostTelemetry {
            extended_vulkan: vec![ExtendedVulkanDevice {
                device: amd_vk_dev,
                driver_info_version: None,
                extended_extensions: vec![],
            }],
            ..Default::default()
        })
        .build();
    r_async
        .runner
        .components
        .push(gsa_collect::collection::graphics::Metadata {
            component: gsa_collect::collection::graphics::Component::Dxvk,
            revision: gsa_core::versions::Revision::try_from("b".repeat(40)).unwrap(),
            tag: Some(gsa_collect::collection::graphics::Tag {
                major: 2,
                minor: 5,
                patch: None,
                commits_after_tag: None,
            }),
            checkout: gsa_collect::collection::graphics::Checkout::Recorded,
        });
    r_async
        .assessment
        .advice_context
        .get_or_insert_with(Context::default)
        .environment
        .insert(
            "DXVK_ASYNC".into(),
            gsa_core::advice_model::Declaration {
                kind: FactKind::Configured,
                value: Value::Tokens(vec!["1".into()]),
                source: "steam.launch_options".into(),
            },
        );
    assert!(
        find_rule(&assess(&r_async, false).unwrap(), "graphics.obsolete_dxvk").is_none(),
        "DXVK_ASYNC should not be flagged obsolete without ExtGraphicsPipelineLibrary"
    );
    r_async.system.telemetry.as_mut().unwrap().extended_vulkan[0]
        .extended_extensions
        .push(ExtendedVulkanExtension::ExtGraphicsPipelineLibrary);
    let a_async = assess(&r_async, false).unwrap();
    assert!(
        find_rule(&a_async, "graphics.obsolete_dxvk").is_some(),
        "Expected graphics.obsolete_dxvk in {:?}",
        a_async
            .findings
            .iter()
            .map(|f| &f.rule_id)
            .collect::<Vec<_>>()
    );

    // 4. Cyberpunk DLSS FG gated on NvOpticalFlow when extended_vulkan is populated
    let mut r_cp = ReportBuilder::windows_steam(1091500)
        .with_gpu(GpuVendor::Nvidia, "2684", "nvidia")
        .with_vulkan(GpuVendor::Nvidia, "2684", VulkanDriverId::NvidiaProprietary)
        .with_proton_env("PROTON_VKD3D_LOWLATENCY", "1", "steam.launch_options")
        .build();
    r_cp.launch.chain.status = gsa_collect::collection::ChainStatus::Supported;
    r_cp.system.pci_inventory = Some(gsa_collect::collection::PciInventory {
        complete: true,
        devices_checked: 1,
    });
    r_cp.system.gpus[0].driver_version = Some("570.124.04".into());
    r_cp.system.host_capabilities = Some(Default::default());
    r_cp.launch.facts.runner.family = ComponentFamily::CachyosProton;
    r_cp.launch.facts.environment.insert(
        gsa_core::model::EnvironmentKey::Vkd3dLowLatency,
        gsa_core::model::Fact {
            value: Some(SettingValue::Boolean(true)),
            origin: gsa_core::model::Origin::LaunchOptions,
            kind: FactKind::Configured,
        },
    );
    let nv_vk_dev = r_cp.system.vulkan_devices[0].clone();
    r_cp.system.telemetry = Some(HostTelemetry {
        extended_vulkan: vec![ExtendedVulkanDevice {
            device: nv_vk_dev,
            driver_info_version: None,
            extended_extensions: vec![ExtendedVulkanExtension::ExtGraphicsPipelineLibrary],
        }],
        ..Default::default()
    });
    r_cp.evidence.observations.push(Observation {
        source: CYBERPUNK_SOURCE.into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("0".repeat(64)),
    });
    r_cp.inspection.binaries.push(Binary {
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
                imported_libraries: [Library::D3d12].into_iter().collect(),
                imported_symbols: [Symbol::D3d12CreateDevice].into_iter().collect(),
                exported_symbols: BTreeSet::new(),
                fixed_version: None,
                configured_use: Unknown::Unknown,
                runtime_use: Unknown::Unknown,
                component_identity: Unknown::Unknown,
            }),
            issue: None,
        },
    });
    r_cp.inspection.binaries.push(Binary {
        area: Area::Game,
        role: "dlss_component".into(),
        result: FileReport {
            slot: 2,
            identity: None,
            sha256: None,
            evidence: None,
            issue: None,
        },
    });
    r_cp.inspection.game_probes.insert(
        "cyberpunk".into(),
        gsa_collect::collection::GameProbe::Cyberpunk(CyberpunkSettings {
            mode: Mode::Dlss,
            multiplier: None,
            replacement_detected: Some(false),
        }),
    );
    let a_cp_no_of = assess(&r_cp, false).unwrap();
    let cp_no_of = a_cp_no_of
        .findings
        .iter()
        .find(|f| f.rule_id == "cyberpunk.frame_generation_gpu")
        .unwrap_or_else(|| {
            panic!(
                "Expected cyberpunk.frame_generation_gpu without NvOpticalFlow; gpus={} pci={:?} saved={:?} got: {:?}",
                r_cp.system.gpus.len(),
                r_cp.system.pci_inventory,
                gsa_collect::collection::cyberpunk::saved(&r_cp).is_some(),
                a_cp_no_of
                    .findings
                    .iter()
                    .map(|f| (&f.rule_id, f.status))
                    .collect::<Vec<_>>()
            )
        });
    assert!(
        cp_no_of.action.is_some()
            || cp_no_of
                .limitations
                .iter()
                .chain(std::iter::once(&cp_no_of.rationale))
                .any(|s| s.to_ascii_lowercase().contains("support")
                    || s.to_ascii_lowercase().contains("hardware")
                    || s.to_ascii_lowercase().contains("optical")
                    || s.to_ascii_lowercase().contains("disable")),
        "Missing NvOpticalFlow must flag unsupported FG; got: {cp_no_of:?}"
    );
    r_cp.system.telemetry.as_mut().unwrap().extended_vulkan[0]
        .extended_extensions
        .push(ExtendedVulkanExtension::NvOpticalFlow);
    let a_cp_with_of = assess(&r_cp, false).unwrap();
    assert!(
        a_cp_with_of
            .findings
            .iter()
            .find(|f| f.rule_id == "cyberpunk.frame_generation_gpu")
            .is_none_or(|f| f.action.is_none()),
        "With NvOpticalFlow on RTX 4090 (Mode::Dlss), no disable action should be advised; got: {:?}",
        a_cp_with_of
            .findings
            .iter()
            .find(|f| f.rule_id == "cyberpunk.frame_generation_gpu")
    );

    // 5. trailing_args `-dx11` / `-dx12` / `-vulkan` in classify_d3d12 + PROTON_NO_D3D11=1
    let ctx = Context::default();
    let mut r_d3d11 = ReportBuilder::windows_steam(923)
        .with_proton_env("PROTON_NO_D3D11", "1", "steam.launch_options")
        .build();
    r_d3d11.launch.chain.trailing_args = vec!["-dx11".into()];
    r_d3d11.inspection.binaries.push(Binary {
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
                imported_libraries: [Library::D3d11].into_iter().collect(),
                imported_symbols: [Symbol::D3d11CreateDevice].into_iter().collect(),
                exported_symbols: BTreeSet::new(),
                fixed_version: None,
                configured_use: Unknown::Unknown,
                runtime_use: Unknown::Unknown,
                component_identity: Unknown::Unknown,
            }),
            issue: None,
        },
    });
    assert!(matches!(
        classify_d3d12(&r_d3d11, &ctx),
        D3d12Evidence::ConfirmedNonD3d12 { .. }
    ));
    let a_d3d11 = assess(&r_d3d11, false).unwrap();
    assert!(
        find_rule(&a_d3d11, "graphics.proton_no_d3d11_on_d3d11_only").is_some(),
        "Expected graphics.proton_no_d3d11_on_d3d11_only; got: {:?}",
        a_d3d11
            .findings
            .iter()
            .map(|f| &f.rule_id)
            .collect::<Vec<_>>()
    );

    let mut r_dx12 = ReportBuilder::windows_steam(924).build();
    r_dx12.launch.chain.trailing_args = vec!["-dx12".into()];
    assert!(!matches!(
        classify_d3d12(&r_dx12, &ctx),
        D3d12Evidence::ConfirmedNonD3d12 { .. }
    ));
}

#[test]
fn m4_track2_cpu_scaling_x3d_and_hybrid_pe() {
    use gsa_collect::collection::Wrapper;
    use gsa_collect::collection::controllers::{
        Controller, Controllers,
        power::{CpuDriver, CpuPolicy, Governor, PowerSetup},
    };
    use gsa_collect::collection::host_health::AmdX3dMode;
    use gsa_collect::collection::system::{CpuTopology, CpuVendor, HostTelemetry};

    // 1. AcpiCpufreq + Powersave + AMD AcpiCpufreq + dual-CCD X3D frequency mode
    let mut r_cpu = ReportBuilder::windows_steam(930)
        .with_telemetry(HostTelemetry {
            cpu_topology: Some(CpuTopology {
                vendor: Some(CpuVendor::Amd),
                amd_x3d_dual_ccd: true,
                hybrid_pe: false,
                ..Default::default()
            }),
            amd_x3d_mode: Some(AmdX3dMode::Frequency),
            ..Default::default()
        })
        .build();
    r_cpu.inspection.controllers = Some(Controllers {
        power: Some(PowerSetup {
            policies: vec![CpuPolicy {
                driver: CpuDriver::AcpiCpufreq,
                governor: Some(Governor::Powersave),
                epp_available: false,
            }],
            ..Default::default()
        }),
        ..Default::default()
    });
    let a_cpu = assess(&r_cpu, false).unwrap();
    assert!(find_rule(&a_cpu, "cpu.scaling_driver_policy").is_some());
    assert!(find_rule(&a_cpu, "cpu.amd_x3d_vcache_mode").is_some());

    // Cache mode -> amd_x3d_vcache_mode suppressed
    r_cpu.system.telemetry.as_mut().unwrap().amd_x3d_mode = Some(AmdX3dMode::Cache);
    assert!(find_rule(&assess(&r_cpu, false).unwrap(), "cpu.amd_x3d_vcache_mode").is_none());

    // 2. GameMode + game-performance overlap on CpuDriver::AmdPstateEpp
    let mut r_overlap = ReportBuilder::windows_steam(931).build();
    r_overlap.launch.chain.status = gsa_collect::collection::ChainStatus::Supported;
    r_overlap.system.host_capabilities = Some(gsa_collect::collection::HostCapabilities {
        game_performance_installed: true,
        ..Default::default()
    });
    r_overlap.launch.chain.wrappers.push(Wrapper::Gamemode);
    r_overlap
        .launch
        .chain
        .wrappers
        .push(Wrapper::GamePerformance);
    r_overlap.inspection.controllers = Some(Controllers {
        observed: vec![Controller::GameMode],
        power: Some(PowerSetup {
            policies: vec![CpuPolicy {
                driver: CpuDriver::AmdPstateEpp,
                governor: Some(Governor::Powersave),
                epp_available: true,
            }],
            ..Default::default()
        }),
        ..Default::default()
    });
    assert!(find_rule(&assess(&r_overlap, false).unwrap(), "cpu.power_wrapper").is_some());

    // 3. Intel Hybrid P+E topology without WINE_CPU_TOPOLOGY
    let r_hybrid = ReportBuilder::windows_steam(932)
        .with_telemetry(HostTelemetry {
            cpu_topology: Some(CpuTopology {
                vendor: Some(CpuVendor::Intel),
                amd_x3d_dual_ccd: false,
                hybrid_pe: true,
                ..Default::default()
            }),
            ..Default::default()
        })
        .build();
    assert!(find_rule(&assess(&r_hybrid, false).unwrap(), "cpu.hybrid_pe_topology").is_some());
}

#[test]
fn m4_track3_flatpak_rebar_nvidia_disk_prefix_swap_audio_dpm_vrr_umu() {
    use gsa_collect::collection::{
        Area, Binary, HostCapabilities, InstallationKind,
        flatpak_overrides::FlatpakOverrides,
        host_health::{
            ActiveAudioDaemon, AmdDpmPerformanceLevel, DiskFreeSpace, DisplayTelemetry,
            GpuPciHealth, MemoryTelemetry, NvidiaKernelModuleKind, NvidiaModuleHealth,
        },
        prefix_integrity::{
            PrefixArch, PrefixDllKey, PrefixDllMode, PrefixDllOverride, PrefixIntegrity,
        },
        system::HostTelemetry,
        vulkan_probe::VulkanDriverId,
    };
    use gsa_collect::inspection::{
        Architecture, EvidenceKind, FileReport, PeEvidence, PeFormat, Unknown,
    };
    use std::collections::BTreeSet;

    // 1. Flatpak sandbox overrides, NVIDIA module health, ReBAR/PCIe, Disk < 5 GiB, Tight cache (< 16 GiB) suppresses 12 GiB cache recommendation, swap=0
    let mut r1 = ReportBuilder::windows_steam(940)
        .with_gpu(GpuVendor::Nvidia, "2684", "nvidia")
        .with_vulkan(GpuVendor::Nvidia, "2684", VulkanDriverId::NvidiaProprietary)
        .with_proton_env("PROTON_USE_NTSYNC", "1", "steam.launch_options")
        .with_proton_env("PROTON_ENABLE_WAYLAND", "1", "steam.launch_options")
        .with_graphics_env(
            "MANGOHUD_CONFIGFILE",
            "/tmp/MangoHud.conf",
            "steam.launch_options",
        )
        .with_graphics_env("DXVK_CONFIG_FILE", "/tmp/dxvk.conf", "steam.launch_options")
        .with_telemetry(HostTelemetry {
            flatpak_overrides: Some(FlatpakOverrides {
                has_device_all: Some(false),
                has_wayland_socket: Some(false),
                game_dir_accessible: Some(false),
                mangohud_configfile_accessible: Some(false),
                dxvk_config_file_accessible: Some(false),
            }),
            gpu_pci_health: vec![GpuPciHealth {
                vendor: GpuVendor::Nvidia,
                pci_device: "2684".into(),
                vram_bar_bytes: Some(256 * 1024 * 1024),
                rebar_enabled: Some(false),
                current_link_width: Some(8),
                max_link_width: Some(16),
            }],
            nvidia_module_health: Some(NvidiaModuleHealth {
                modeset: Some(false),
                fbdev: None,
                preserve_video_memory_allocations: Some(0),
                module_kind: Some(NvidiaKernelModuleKind::Proprietary),
            }),
            disk_free: Some(DiskFreeSpace {
                game_free_bytes: Some(2 * 1024 * 1024 * 1024),
                prefix_free_bytes: Some(10 * 1024 * 1024 * 1024),
                cache_free_bytes: Some(12 * 1024 * 1024 * 1024), // < 16 GiB suppresses 12 GiB cache rec
            }),
            memory: Some(MemoryTelemetry {
                mem_total_kib: Some(16 * 1024 * 1024),
                swap_total_kib: Some(0),
                swappiness: Some(60),
                ..Default::default()
            }),
            prefix_integrity: Some(PrefixIntegrity {
                arch: Some(PrefixArch::Win32),
                dll_overrides: vec![PrefixDllOverride {
                    dll: PrefixDllKey::Dxgi,
                    mode: PrefixDllMode::NativeBuiltin,
                }],
            }),
            active_audio_daemon: Some(ActiveAudioDaemon::PulseAudio),
            displays: Some(DisplayTelemetry {
                connected_count: 0,
                preferred_width: None,
                preferred_height: None,
                vrr_capable: None,
            }),
            ..Default::default()
        })
        .build();
    r1.system.session = Some("wayland".into());
    r1.system.host_capabilities = Some(HostCapabilities {
        ntsync_device: true,
        ..Default::default()
    });
    r1.integration.installation = InstallationKind::Flatpak;
    r1.integration.launcher = Launcher::Heroic;
    r1.inspection.binaries.push(Binary {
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
    });
    r1.configuration.proton.clear();
    gsa_collect::collection::proton_config::record(
        &mut r1.configuration.proton,
        "PROTON_USE_PIPEWIRE",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );

    let a1 = assess(&r1, false).unwrap();
    assert!(find_rule(&a1, "cpu.flatpak_sandbox_overrides").is_some());
    assert!(find_rule(&a1, "graphics.gpu_rebar_and_pcie").is_some());
    assert!(find_rule(&a1, "graphics.nvidia_module_health").is_some());
    assert!(find_rule(&a1, "cpu.low_disk_space").is_some());
    assert!(
        find_rule(&a1, "graphics.nvidia_shader_cache").is_none(),
        "12 GiB NVIDIA shader cache recommendation must be suppressed when cache disk < 16 GiB"
    );
    assert!(find_rule(&a1, "cpu.memory_swap_health").is_some());
    assert!(find_rule(&a1, "proton.prefix_arch_mismatch").is_some());
    assert!(find_rule(&a1, "proton.prefix_dll_overrides").is_some());
    assert!(find_rule(&a1, "proton.pipewire").is_some());
    assert!(find_rule(&a1, "cpu.headless_display").is_some());

    // 2. ZRAM with high swappiness (150) must be EXEMPTED from memory_swap_health
    let r_zram = ReportBuilder::windows_steam(941)
        .with_telemetry(HostTelemetry {
            memory: Some(MemoryTelemetry {
                mem_total_kib: Some(16 * 1024 * 1024),
                swap_total_kib: Some(8 * 1024 * 1024),
                swappiness: Some(150),
                has_zram_swap: true,
                ..Default::default()
            }),
            ..Default::default()
        })
        .build();
    assert!(
        find_rule(&assess(&r_zram, false).unwrap(), "cpu.memory_swap_health").is_none(),
        "ZRAM with high swappiness=150 must be exempted"
    );

    // 3. AMD DPM stuck Low + VRR not capable (AMD/Intel-only)
    let mut r_amd_vrr = ReportBuilder::windows_steam(942)
        .with_gpu(GpuVendor::Amd, "744c", "amdgpu")
        .with_vulkan(GpuVendor::Amd, "744c", VulkanDriverId::MesaRadv)
        .with_telemetry(HostTelemetry {
            amd_dpm_performance_level: Some(AmdDpmPerformanceLevel::Low),
            displays: Some(DisplayTelemetry {
                connected_count: 1,
                preferred_width: Some(2560),
                preferred_height: Some(1440),
                vrr_capable: Some(false),
            }),
            ..Default::default()
        })
        .build();
    r_amd_vrr
        .launch
        .chain
        .gamescope
        .push(gsa_collect::collection::GamescopeInvocation {
            wrapper_index: 0,
            source: "steam.launch_options".into(),
            limits: Default::default(),
            mangoapp_requested: false,
            flags: vec!["--adaptive-sync".into()],
        });
    let a_amd = assess(&r_amd_vrr, false).unwrap();
    assert!(find_rule(&a_amd, "graphics.amd_dpm_low").is_some());
    assert!(find_rule(&a_amd, "graphics.vrr_not_capable").is_some());
}

#[test]
fn m4_track4_smooth_motion_and_retired_vkd3d_heap() {
    use gsa_collect::collection::{
        Method, Observation,
        cyberpunk::{Mode, SOURCE as CYBERPUNK_SOURCE, Settings as CyberpunkSettings},
    };
    use gsa_core::model::FactKind;

    // 1. NVPRESENT_ENABLE_SMOOTH_MOTION=1 + in-game DLSS FG -> conflict
    let mut r_sm = ReportBuilder::windows_steam(1091500)
        .with_gpu(GpuVendor::Nvidia, "2684", "nvidia")
        .build();
    r_sm.assessment
        .advice_context
        .get_or_insert_with(gsa_core::advice_model::Context::default)
        .environment
        .insert(
            "NVPRESENT_ENABLE_SMOOTH_MOTION".into(),
            gsa_core::advice_model::Declaration {
                kind: FactKind::Configured,
                value: Value::Tokens(vec!["1".into()]),
                source: "steam.launch_options".into(),
            },
        );
    r_sm.evidence.observations.push(Observation {
        source: CYBERPUNK_SOURCE.into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("0".repeat(64)),
    });
    r_sm.inspection.game_probes.insert(
        "cyberpunk".into(),
        gsa_collect::collection::GameProbe::Cyberpunk(CyberpunkSettings {
            mode: Mode::Dlss,
            multiplier: None,
            replacement_detected: None,
        }),
    );
    assert!(
        find_rule(
            &assess(&r_sm, false).unwrap(),
            "graphics.smooth_motion_dlss_fg_conflict"
        )
        .is_some()
    );

    // Without in-game DLSS FG -> no conflict
    r_sm.inspection.game_probes.clear();
    assert!(
        find_rule(
            &assess(&r_sm, false).unwrap(),
            "graphics.smooth_motion_dlss_fg_conflict"
        )
        .is_none()
    );

    // 2. Retired PROTON_VKD3D_HEAP -> proton.retired_vkd3d_heap
    let mut r_heap = ReportBuilder::windows_steam(950).build();
    r_heap
        .assessment
        .advice_context
        .get_or_insert_with(gsa_core::advice_model::Context::default)
        .environment
        .insert(
            "PROTON_VKD3D_HEAP".into(),
            gsa_core::advice_model::Declaration {
                kind: FactKind::Configured,
                value: Value::Tokens(vec!["1".into()]),
                source: "steam.launch_options".into(),
            },
        );
    assert!(
        find_rule(
            &assess(&r_heap, false).unwrap(),
            "proton.retired_vkd3d_heap"
        )
        .is_some()
    );
}
