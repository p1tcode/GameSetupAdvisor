use super::*;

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
    r.launch.chain.status = ChainStatus::Supported;
    r.evidence.observations.push(Observation {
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
        ..Default::default()
    });
    r.launch.facts.runner.family = crate::model::ComponentFamily::CachyosProton;
    r.runner.capabilities = Some(RunnerCapabilities {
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
    r.inspection.binaries = vec![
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
    assert!(
        !assessed
            .findings
            .iter()
            .any(|f| f.rule_id == "proton.wayland"),
        "non-HDR Wayland must not proactively push PROTON_ENABLE_WAYLAND=1"
    );
    assert!(has_set("proton.dlss_upgrade", "PROTON_DLSS_UPGRADE"));
    assert!(has_set(
        "proton.local_shader_cache",
        "PROTON_LOCAL_SHADER_CACHE"
    ));
    // CachyOS / Proton-CachyOS defaults PipeWire audio on -> must not nag.
    assert!(
        !assessed
            .findings
            .iter()
            .any(|f| f.rule_id == "proton.pipewire"),
        "CachyOS default-on PipeWire must not trigger a nag"
    );
    assert!(has_set("proton.wow64_and_laa", "PROTON_USE_WOW64"));
    assert!(has_set(
        "graphics.nvidia_shader_cache",
        "__GL_SHADER_DISK_CACHE_SIZE"
    ));
    assert!(has_set("cpu.power_wrapper", "game-performance"));

    // Non-Proton-CachyOS runner gets optional opt-in PipeWire advice with mic warning.
    let mut r_arch = r.clone();
    r_arch.system.host_capabilities.as_mut().unwrap().distro = Some(DistroFamily::Arch);
    r_arch.launch.facts.runner.family = crate::model::ComponentFamily::GeProton;
    let assessed_arch = assess(&r_arch, false).unwrap();
    let pw = assessed_arch
        .findings
        .iter()
        .find(|f| f.rule_id == "proton.pipewire")
        .expect("non-CachyOS host offers optional PipeWire opt-in");
    assert_eq!(pw.action.as_ref().unwrap().operation, Operation::Set);
    assert!(
        pw.action
            .as_ref()
            .unwrap()
            .conditions
            .iter()
            .any(|c| c.contains("microphone"))
    );

    // Anti-cheat suppresses proactive DLSS upgrade and warns if user set it
    r.inspection.anti_cheat_hints = vec![AntiCheatHint::EasyAntiCheat];
    let assessed = assess(&r, false).unwrap();
    assert!(
        !assessed
            .findings
            .iter()
            .any(|f| f.rule_id == "proton.dlss_upgrade")
    );
    proton_config::record(
        &mut r.configuration.proton,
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

    // Unsupported Proton flag (PROTON_FSR4_UPGRADE absent from scanned script AND non-AMD host):
    // proton.fsr4_upgrade owns the removal and resolution.rs deduplicates proton.unsupported_flag.
    proton_config::record(
        &mut r.configuration.proton,
        "PROTON_FSR4_UPGRADE",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );
    let assessed = assess(&r, false).unwrap();
    assert!(assessed.findings.iter().any(|f| {
        f.rule_id == "proton.fsr4_upgrade"
            && f.action.as_ref().is_some_and(|a| {
                a.operation == Operation::RemoveDeclaration && a.target == "PROTON_FSR4_UPGRADE"
            })
    }));
    assert!(
        !assessed
            .findings
            .iter()
            .any(|f| f.rule_id == "proton.unsupported_flag"),
        "proton.unsupported_flag must be deduplicated when proton.fsr4_upgrade already removes the same var"
    );

    // Unsupported Proton flag with no specialized removal (PROTON_USE_SDL absent from scanned script) -> flagged
    proton_config::record(
        &mut r.configuration.proton,
        "PROTON_USE_SDL",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );
    let assessed = assess(&r, false).unwrap();
    assert!(assessed.findings.iter().any(|f| {
        f.rule_id == "proton.unsupported_flag"
            && f.action.as_ref().is_some_and(|a| {
                a.operation == Operation::RemoveDeclaration && a.target == "PROTON_USE_SDL"
            })
    }));

    // DXVK 3.0 + DXVK_FRAME_RATE -> flagged as obsolete
    r.runner.components = vec![Metadata {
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
    r.launch.chain.wrappers.push(Wrapper::Gamemode);
    let assessed = assess(&r, false).unwrap();
    assert!(assessed.findings.iter().any(|f| {
        f.rule_id == "cpu.power_wrapper"
            && f.action.as_ref().is_some_and(|a| {
                a.operation == Operation::RemoveDeclaration && a.target == "gamemoderun"
            })
    }));

    // Unused RADV_PERFTEST on NVIDIA-only host -> flagged
    graphics_config::record(
        &mut r.configuration.graphics,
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
    base.launch.chain.status = ChainStatus::Supported;
    base.evidence.observations.push(Observation {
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
        ..Default::default()
    });

    // 1. D3D8 import -> PROTON_DXVK_D3D8=1, Proton 11+ PROTON_NO_NTSYNC -> Keep,
    //    Mesa host -> MESA_SHADER_CACHE_MAX_SIZE=12G, hybrid GPU FSR4 -> NeedsEvidence -> Conditional
    let mut r1 = base.clone();
    r1.runner.capabilities = Some(RunnerCapabilities {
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
    r1.inspection.binaries = vec![
        make_exe(PeFormat::Pe32, &[Library::D3d8]),
        Binary {
            area: Area::Game,
            role: "fsr31_component".into(),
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
        &mut r1.configuration.graphics,
        "MESA_VK_DEVICE_SELECT",
        "1002:744c!",
        "steam.launch_options",
        Selection::Configured,
    );
    let assessed = assess(&r1, false).unwrap();
    let fsr_action = assessed
        .findings
        .iter()
        .find(|f| f.rule_id == "proton.fsr4_upgrade")
        .unwrap()
        .action
        .as_ref()
        .unwrap();
    assert_eq!(fsr_action.operation, Operation::Set);
    assert_eq!(fsr_action.target, "PROTON_FSR4_RDNA3_UPGRADE");

    // 2. RADV_DEBUG, DXVK_HUD (with MangoHud overlap), AMD_VULKAN_ICD=AMDVLK,
    //    NTSync vs FSync/ESync conflict, SDL alias, NVAPI conflicts, OptiScaler + Anti-Cheat High priority
    let mut r2 = r1.clone();
    // Clear the AMD-only MESA_VK_DEVICE_SELECT from r1 so the NVIDIA dGPU added below is active.
    r2.configuration
        .graphics
        .retain(|d| d.key != graphics_config::Key::MesaDevice);
    r2.runner
        .capabilities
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
    r2.inspection.anti_cheat_hints = vec![AntiCheatHint::EasyAntiCheat];
    r2.launch.chain.wrappers.push(Wrapper::Mangohud);
    r2.inspection.binaries.push(Binary {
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
        &mut r2.configuration.graphics,
        "RADV_DEBUG",
        "nocache",
        "steam.launch_options",
        Selection::Configured,
    );
    graphics_config::record(
        &mut r2.configuration.graphics,
        "DXVK_HUD",
        "fps",
        "steam.launch_options",
        Selection::Configured,
    );
    graphics_config::record(
        &mut r2.configuration.graphics,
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
            &mut r2.configuration.proton,
            k,
            v,
            "steam.launch_options",
            Selection::Configured,
        );
    }
    declaration(&mut r2, "WINEFSYNC", "1");
    r2.assessment.advice = Some(assess(&r2, false).unwrap());
    let advice_r2 = r2.assessment.advice.as_ref().unwrap();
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
    let amd_icd = advice_r2
        .findings
        .iter()
        .find(|f| f.rule_id == "graphics.amd_vulkan_icd")
        .unwrap()
        .action
        .as_ref()
        .unwrap();
    // Only RADV is installed in this fixture -> recommend removing AMD_VULKAN_ICD cleanly.
    assert_eq!(amd_icd.operation, Operation::RemoveDeclaration);
    assert_eq!(amd_icd.target, "AMD_VULKAN_ICD");

    // When both RADV and AMDVLK/proprietary are present, switch to RADV explicitly.
    let mut r2_both_amd = r2.clone();
    r2_both_amd.system.vulkan_devices.push(VulkanDevice {
        vendor: GpuVendor::Amd,
        pci_device: "744c".into(),
        api_version: "1.4.357".into(),
        driver_id: VulkanDriverId::AmdProprietary,
        driver_version: Some("25.0.0".into()),
        extensions: Vec::new(),
    });
    let assessed_both = assess(&r2_both_amd, false).unwrap();
    assert_eq!(
        assessed_both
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
    flatpak.runner.capabilities = Some(RunnerCapabilities {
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
    lutris.runner.execution.as_mut().unwrap().source = Some("lutris.library.runner".into());
    lutris
        .assessment
        .advice_context
        .as_mut()
        .unwrap()
        .steam_app_id = None;
    lutris.evidence.observations.push(Observation {
        source: "lutris.library_index".into(),
        method: Method::Index,
        kind: FactKind::Included,
        sha256: Some("4".repeat(64)),
    });
    lutris.evidence.observations.push(Observation {
        source: "lutris.game".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("5".repeat(64)),
    });
    lutris.launch.launcher_configuration = Some(LauncherConfiguration {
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
    fsr_both.inspection.binaries = vec![make_exe(PeFormat::Pe32Plus, &[Library::D3d12])];
    for k in ["PROTON_FSR4_UPGRADE", "PROTON_FSR4_RDNA3_UPGRADE"] {
        proton_config::record(
            &mut fsr_both.configuration.proton,
            k,
            "1",
            "steam.launch_options",
            Selection::Configured,
        );
    }
    fsr_both.assessment.advice = Some(assess(&fsr_both, false).unwrap());
    let fsr_finding = fsr_both
        .assessment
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
    let fsr_launch = crate::launch_builder::build(&fsr_both).unwrap();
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
    nv_radv.runner.capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec!["PROTON_USE_NTSYNC".into()],
    });
    graphics_config::record(
        &mut nv_radv.configuration.graphics,
        "RADV_DEBUG",
        "nocache",
        "steam.launch_options",
        Selection::Configured,
    );
    nv_radv.assessment.advice = Some(assess(&nv_radv, false).unwrap());
    let nv_advice = nv_radv.assessment.advice.as_ref().unwrap();
    assert!(nv_advice.findings.iter().any(|f| {
        f.rule_id == "graphics.nvidia_shader_cache"
            && f.action.as_ref().is_some_and(|a| {
                a.operation == Operation::RemoveDeclaration && a.target == "RADV_DEBUG"
            })
    }));
    assert!(nv_advice.findings.iter().any(|f| {
        f.action.as_ref().is_some_and(|a| {
            a.operation == Operation::Set
                && a.target == "__GL_SHADER_DISK_CACHE_SIZE"
                && a.value == Some(Value::Tokens(vec!["12884901888".into()]))
        })
    }));
    let nv_launch = crate::launch_builder::build(&nv_radv).unwrap();
    let nv_cmd = nv_launch.steam_command.as_deref().unwrap();
    assert!(nv_cmd.contains("__GL_SHADER_DISK_CACHE_SIZE=12884901888"));
    assert!(!nv_cmd.contains("RADV_DEBUG"));
}

#[test]
fn power_wrapper_fires_launcher_gamemode_on_non_steam_when_game_performance_installed() {
    use gsa_collect::collection::{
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
        r.assessment.advice_context.as_mut().unwrap().steam_app_id = None;
        if launcher == Launcher::Lutris {
            r.runner.execution.as_mut().unwrap().source = Some("lutris.library.runner".into());
            r.evidence.observations.push(Observation {
                source: "lutris.library_index".into(),
                method: Method::Index,
                kind: FactKind::Included,
                sha256: Some("4".repeat(64)),
            });
            r.evidence.observations.push(Observation {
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
        r.launch.launcher_configuration = Some(LauncherConfiguration {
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
        if matches!(launcher, Launcher::Bottles) {
            assert_eq!(act.target, "launcher.gamemode");
        } else {
            assert_eq!(act.target, "game-performance");
        }

        // When launcher GameMode toggle is already true, emits Keep("launcher.gamemode")
        r.launch.launcher_configuration.as_mut().unwrap().controls[0].value = Some(true);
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
    base.launch.chain.status = ChainStatus::Supported;
    base.evidence.observations.push(Observation {
        source: "steam.launch_options".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("0".repeat(64)),
    });
    base.system.host_capabilities = Some(HostCapabilities {
        ntsync_device: true,
        ..Default::default()
    });
    base.runner.capabilities = Some(RunnerCapabilities {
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
        &mut wl.configuration.proton,
        "PROTON_ENABLE_HDR",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );
    wl.assessment.advice = Some(assess(&wl, false).unwrap());
    let wayland_sets: Vec<_> = wl
        .assessment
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
            &mut x11.configuration.proton,
            var,
            "1",
            "steam.launch_options",
            Selection::Configured,
        );
    }
    x11.assessment.advice = Some(assess(&x11, false).unwrap());
    let findings = &x11.assessment.advice.as_ref().unwrap().findings;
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
    base.launch.chain.status = ChainStatus::Supported;
    base.evidence.observations.push(Observation {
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
    unsup.runner.capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: Vec::new(),
    });
    for var in ["PROTON_USE_NTSYNC", "PROTON_NO_FSYNC"] {
        proton_config::record(
            &mut unsup.configuration.proton,
            var,
            "1",
            "steam.launch_options",
            Selection::Configured,
        );
    }
    unsup.assessment.advice = Some(assess(&unsup, false).unwrap());
    let unsup_findings = &unsup.assessment.advice.as_ref().unwrap().findings;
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
    nokern.runner.capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec!["PROTON_USE_NTSYNC".into(), "PROTON_NO_NTSYNC".into()],
    });
    for var in ["PROTON_USE_NTSYNC", "PROTON_NO_NTSYNC"] {
        proton_config::record(
            &mut nokern.configuration.proton,
            var,
            "1",
            "steam.launch_options",
            Selection::Configured,
        );
    }
    nokern.assessment.advice = Some(assess(&nokern, false).unwrap());
    let f_nt = nokern
        .assessment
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
    r.launch.chain.status = ChainStatus::Supported;
    r.evidence.observations.push(Observation {
        source: "steam.launch_options".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("0".repeat(64)),
    });
    r.system.host_capabilities = Some(HostCapabilities {
        ntsync_device: true,
        ..Default::default()
    });
    r.runner.capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec!["PROTON_USE_NTSYNC".into()],
    });
    r.inspection.anti_cheat_hints = vec![AntiCheatHint::EasyAntiCheat];
    for var in [
        "PROTON_PREFER_SDL",
        "PROTON_USE_SDL",
        "PROTON_USE_OPTISCALER",
    ] {
        proton_config::record(
            &mut r.configuration.proton,
            var,
            "1",
            "steam.launch_options",
            Selection::Configured,
        );
    }
    r.assessment.advice = Some(assess(&r, false).unwrap());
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

#[test]
fn goverlay_game_performance_keeps_instead_of_recommending_add() {
    use gsa_collect::collection::{
        ChainStatus, HostCapabilities, Method, Observation,
        environment::{GoverlayPerformance, GoverlayProfile, GoverlaySaved, GoverlayScope},
    };

    let mut r = report(999_998, false);
    r.launch.chain.status = ChainStatus::Supported;
    r.evidence.observations.push(Observation {
        source: "steam.launch_options".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("0".repeat(64)),
    });
    r.evidence.observations.push(Observation {
        source: "goverlay.selected_config".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("1".repeat(64)),
    });
    r.system.host_capabilities = Some(HostCapabilities {
        game_performance_installed: true,
        ..Default::default()
    });
    r.launch.chain.wrappers.push(Wrapper::Goverlay);
    r.launch.goverlay_profiles = vec![GoverlayProfile {
        scope: GoverlayScope::Global,
        selected: GoverlaySaved {
            tweaks_enabled: true,
            values: BTreeMap::new(),
            game_performance: Some(GoverlayPerformance::FlagOrOne),
            gamemode: None,
        },
        unselected_global: None,
    }];
    let out = assess(&r, false).unwrap();
    let finding = out
        .findings
        .iter()
        .find(|f| f.rule_id == "cpu.power_wrapper")
        .expect("cpu.power_wrapper finding");
    let act = finding.action.as_ref().expect("keep action");
    assert_eq!(act.operation, Operation::Keep);
    assert_eq!(act.target, "game-performance");

    // When Tweaks gate is OFF in GOverlay, game-performance is not active so Set still fires.
    r.launch.goverlay_profiles[0].selected.tweaks_enabled = false;
    let out_off = assess(&r, false).unwrap();
    let finding_off = out_off
        .findings
        .iter()
        .find(|f| f.rule_id == "cpu.power_wrapper")
        .expect("cpu.power_wrapper finding when tweaks off");
    assert_eq!(
        finding_off.action.as_ref().unwrap().operation,
        Operation::Set
    );
}

#[test]
fn cross_launcher_proactive_guards_gamescope_wined3d_faugus_envar_and_goverlay_flags() {
    use crate::{
        collection::{
            AntiCheatHint, Area, Binary, ChainStatus, HostCapabilities, Method, Observation,
            RunnerCapabilities, graphics_config,
            launcher_config::{
                ControlSource, EnvironmentOrder, LauncherConfiguration, LauncherControl,
                SavedControl,
            },
            lutris_wine::{Layout, Setup, Switch},
            pacing::Selection,
            proton_config,
        },
        inspection::{
            Architecture, EvidenceKind, FileReport, Library, PeEvidence, PeFormat, Unknown,
        },
    };
    use std::collections::BTreeSet;

    // 1. GOverlay OptiScaler anti-cheat + GOverlay MangoHud DXVK_HUD overlap
    let mut gov = report(999_990, false);
    gov.launch.chain.status = ChainStatus::Supported;
    gov.evidence.observations.push(Observation {
        source: "steam.launch_options".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("0".repeat(64)),
    });
    gov.inspection
        .anti_cheat_hints
        .push(AntiCheatHint::EasyAntiCheat);
    gov.configuration.tools.insert(
        "goverlay.GOVERLAY_OPTISCALER".into(),
        SettingValue::Boolean(true),
    );
    gov.configuration.tools.insert(
        "goverlay.GOVERLAY_MANGOHUD".into(),
        SettingValue::Boolean(true),
    );
    graphics_config::record(
        &mut gov.configuration.graphics,
        "DXVK_HUD",
        "fps",
        "steam.launch_options",
        Selection::Configured,
    );
    let gov_out = assess(&gov, false).unwrap();
    assert!(
        gov_out
            .findings
            .iter()
            .any(|f| f.rule_id == "proton.optiscaler_anticheat" && f.action.is_some()),
        "GOverlay OptiScaler on anti-cheat game must trigger warning"
    );
    assert!(
        gov_out
            .findings
            .iter()
            .any(|f| f.rule_id == "graphics.leftover_debug_flags" && f.action.is_some()),
        "DXVK_HUD + GOverlay MangoHud must trigger overlap cleanup"
    );

    // 2. Heroic launcher-requested Gamescope suppresses Wayland Set and satisfies HDR prerequisite
    let mut heroic = report(999_991, false);
    heroic.integration.launcher = Launcher::Heroic;
    heroic
        .assessment
        .advice_context
        .as_mut()
        .unwrap()
        .steam_app_id = None;
    heroic.system.session = Some("wayland".into());
    heroic.system.host_capabilities = Some(HostCapabilities {
        ntsync_device: true,
        game_performance_installed: true,
        ..Default::default()
    });
    heroic.runner.capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec![
            "PROTON_USE_NTSYNC".into(),
            "PROTON_ENABLE_WAYLAND".into(),
            "PROTON_ENABLE_HDR".into(),
        ],
    });
    heroic.launch.launcher_configuration = Some(LauncherConfiguration {
        wine: None,
        complete: true,
        launch_unresolved: false,
        environment_order: EnvironmentOrder::HeroicGameList,
        controls: vec![SavedControl {
            key: LauncherControl::Gamescope,
            value: Some(true),
            source: ControlSource::HeroicGame,
        }],
    });
    heroic.launch.chain.wrappers.push(Wrapper::GamePerformance);
    proton_config::record(
        &mut heroic.configuration.proton,
        "PROTON_ENABLE_HDR",
        "1",
        "heroic.game",
        Selection::Configured,
    );
    let heroic_out = assess(&heroic, false).unwrap();
    assert!(
        !heroic_out
            .findings
            .iter()
            .any(|f| f.rule_id == "proton.wayland" && f.action.is_some()),
        "Heroic gamescope toggle must suppress PROTON_ENABLE_WAYLAND recommendation"
    );
    assert!(
        !heroic_out
            .findings
            .iter()
            .any(|f| f.rule_id == "proton.hdr_prerequisites" && f.action.is_some()),
        "Heroic gamescope toggle must satisfy HDR prerequisite"
    );
    let gp = heroic_out
        .findings
        .iter()
        .find(|f| f.rule_id == "cpu.power_wrapper")
        .expect("Heroic wrapperOptions game-performance must emit Keep");
    assert_eq!(gp.action.as_ref().unwrap().operation, Operation::Keep);
    assert_eq!(gp.action.as_ref().unwrap().target, "game-performance");

    // 3. Lutris wine.dxvk=false suppresses proton.dxvk_d3d8
    let mut lutris = heroic.clone();
    lutris.integration.launcher = Launcher::Lutris;
    lutris.runner.execution.as_mut().unwrap().source = Some("lutris.library.runner".into());
    lutris.evidence.observations.push(Observation {
        source: "lutris.library_index".into(),
        method: Method::Index,
        kind: FactKind::Included,
        sha256: Some("4".repeat(64)),
    });
    lutris.evidence.observations.push(Observation {
        source: "lutris.game".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("5".repeat(64)),
    });
    lutris.launch.launcher_configuration = Some(LauncherConfiguration {
        wine: Some(Setup {
            layout: Layout::Proton,
            issue: None,
            dxvk: Some(Switch {
                value: Some(false),
                source: ControlSource::LutrisGame,
            }),
            vkd3d: None,
            dll_overrides: false,
            umu_found: false,
        }),
        complete: true,
        launch_unresolved: false,
        environment_order: EnvironmentOrder::LutrisCascade,
        controls: Vec::new(),
    });
    lutris
        .runner
        .capabilities
        .as_mut()
        .unwrap()
        .supported_vars
        .push("PROTON_DXVK_D3D8".into());
    lutris.inspection.binaries = vec![Binary {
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
                imported_libraries: [Library::D3d8].into_iter().collect(),
                imported_symbols: BTreeSet::new(),
                exported_symbols: BTreeSet::new(),
                fixed_version: None,
                configured_use: Unknown::Unknown,
                runtime_use: Unknown::Unknown,
                component_identity: Unknown::Unknown,
            }),
            issue: None,
        },
    }];
    let lutris_out = assess(&lutris, false).unwrap();
    assert!(
        !lutris_out
            .findings
            .iter()
            .any(|f| f.rule_id == "proton.dxvk_d3d8" && f.action.is_some()),
        "Lutris wine.dxvk=false must suppress PROTON_DXVK_D3D8 recommendation"
    );

    // 4. Faugus envar.json guard suppresses clobbered Set and rewrites shared-layer RemoveDeclaration
    let mut faugus = report(999_992, false);
    faugus.integration.launcher = Launcher::Faugus;
    faugus
        .assessment
        .advice_context
        .as_mut()
        .unwrap()
        .steam_app_id = None;
    faugus.system.session = Some("x11".into());
    faugus.system.host_capabilities = Some(HostCapabilities {
        ntsync_device: true,
        ..Default::default()
    });
    faugus.runner.capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec!["PROTON_USE_NTSYNC".into(), "PROTON_ENABLE_WAYLAND".into()],
    });
    faugus.launch.launcher_configuration = Some(LauncherConfiguration {
        wine: None,
        complete: true,
        launch_unresolved: false,
        environment_order: EnvironmentOrder::FaugusGlobalLast,
        controls: Vec::new(),
    });
    // envar.json sets PROTON_USE_NTSYNC=0 -> Set in Launch arguments would be clobbered!
    proton_config::record(
        &mut faugus.configuration.proton,
        "PROTON_USE_NTSYNC",
        "0",
        "faugus.environment",
        Selection::Configured,
    );
    // envar.json sets PROTON_ENABLE_WAYLAND=1 on X11 -> RemoveDeclaration must point to envar.json!
    proton_config::record(
        &mut faugus.configuration.proton,
        "PROTON_ENABLE_WAYLAND",
        "1",
        "faugus.environment",
        Selection::Configured,
    );
    let faugus_out = assess(&faugus, false).unwrap();
    let ntsync = faugus_out
        .findings
        .iter()
        .find(|f| f.rule_id == "proton.ntsync");
    assert!(
        ntsync.is_none_or(|f| f.action.is_none()),
        "Faugus envar.json override must suppress clobbered per-game Set"
    );
    let wayland_rm = faugus_out
        .findings
        .iter()
        .find(|f| f.rule_id == "proton.wayland")
        .and_then(|f| f.action.as_ref())
        .expect("PROTON_ENABLE_WAYLAND on X11 removal");
    assert_eq!(wayland_rm.operation, Operation::RemoveDeclaration);
    assert!(
        wayland_rm.instruction.contains("envar.json"),
        "shared RemoveDeclaration must point to envar.json, got: {}",
        wayland_rm.instruction
    );
    assert!(
        wayland_rm
            .conditions
            .iter()
            .any(|c| c.contains("shared/global profile"))
    );
}

#[test]
fn c8_c9_gpu_generations_fsr31_streamline_reflex_xess_ac_pinned_upscalers_and_wayland_opt_in() {
    use crate::{
        collection::{
            AntiCheatHint, Area, Binary, ChainStatus, Gpu, HostCapabilities, Method, Observation,
            RunnerCapabilities, pacing::Selection, proton_config,
        },
        inspection::{
            Architecture, EvidenceKind, FileReport, Library, PeEvidence, PeFormat, Unknown,
        },
        model::GpuVendor,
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

    let base_amd = |pci: &str, fsr_role: &str| {
        let mut r = report(999_999, false);
        r.launch.chain.status = ChainStatus::Supported;
        r.evidence.observations.push(Observation {
            source: "steam.launch_options".into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some("0".repeat(64)),
        });
        r.system.gpus = vec![Gpu {
            vendor: GpuVendor::Amd,
            pci_device: pci.into(),
            name: None,
            driver: Some("amdgpu".into()),
            driver_version: None,
        }];
        r.runner.capabilities = Some(RunnerCapabilities {
            script_scanned: true,
            supported_vars: vec![
                "PROTON_FSR4_UPGRADE".into(),
                "PROTON_FSR4_RDNA3_UPGRADE".into(),
                "PROTON_DLSS_UPGRADE".into(),
                "PROTON_XESS_UPGRADE".into(),
                "PROTON_ENABLE_WAYLAND".into(),
            ],
        });
        r.inspection.binaries = vec![
            make_exe(PeFormat::Pe32Plus, &[Library::D3d12]),
            Binary {
                area: Area::Game,
                role: fsr_role.into(),
                result: FileReport {
                    slot: 2,
                    identity: None,
                    sha256: None,
                    evidence: None,
                    issue: None,
                },
            },
        ];
        r
    };

    // 1. RDNA 4 (7550) + fsr31_component -> Set PROTON_FSR4_UPGRADE=1
    let rdna4 = assess(&base_amd("7550", "fsr31_component"), false).unwrap();
    let f_rdna4 = rdna4
        .findings
        .iter()
        .find(|f| f.rule_id == "proton.fsr4_upgrade")
        .unwrap()
        .action
        .as_ref()
        .unwrap();
    assert_eq!(f_rdna4.operation, Operation::Set);
    assert_eq!(f_rdna4.target, "PROTON_FSR4_UPGRADE");

    // 2. RDNA 3 (744c) with PROTON_FSR4_UPGRADE=1 -> RemoveDeclaration advising RDNA3 var
    let mut rdna3_wrong = base_amd("744c", "fsr31_component");
    proton_config::record(
        &mut rdna3_wrong.configuration.proton,
        "PROTON_FSR4_UPGRADE",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );
    let f_rdna3 = assess(&rdna3_wrong, false)
        .unwrap()
        .findings
        .into_iter()
        .find(|f| f.rule_id == "proton.fsr4_upgrade")
        .unwrap()
        .action
        .unwrap();
    assert_eq!(f_rdna3.operation, Operation::RemoveDeclaration);
    assert_eq!(f_rdna3.target, "PROTON_FSR4_UPGRADE");

    // 3. Steam Deck (163f) / RDNA 2 (73bf) / Polaris (67df) -> never recommend FSR4, remove if set
    for legacy_pci in ["163f", "73bf", "67df"] {
        let legacy_unset = assess(&base_amd(legacy_pci, "fsr31_component"), false).unwrap();
        assert!(
            !legacy_unset
                .findings
                .iter()
                .any(|f| f.rule_id == "proton.fsr4_upgrade"),
            "legacy GPU {legacy_pci} must not be offered FSR4"
        );
        let mut legacy_set = base_amd(legacy_pci, "fsr31_component");
        proton_config::record(
            &mut legacy_set.configuration.proton,
            "PROTON_FSR4_UPGRADE",
            "1",
            "steam.launch_options",
            Selection::Configured,
        );
        let rm = assess(&legacy_set, false)
            .unwrap()
            .findings
            .into_iter()
            .find(|f| f.rule_id == "proton.fsr4_upgrade")
            .unwrap()
            .action
            .unwrap();
        assert_eq!(rm.operation, Operation::RemoveDeclaration);
    }

    // 4. Legacy FSR 2.x/3.0 (fsr_component) on RDNA 4 -> never recommend FSR4, remove if set
    let legacy_fsr_unset = assess(&base_amd("7550", "fsr_component"), false).unwrap();
    assert!(
        !legacy_fsr_unset
            .findings
            .iter()
            .any(|f| f.rule_id == "proton.fsr4_upgrade")
    );
    let mut legacy_fsr_set = base_amd("7550", "fsr_component");
    proton_config::record(
        &mut legacy_fsr_set.configuration.proton,
        "PROTON_FSR4_UPGRADE",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );
    let rm_legacy_fsr = assess(&legacy_fsr_set, false)
        .unwrap()
        .findings
        .into_iter()
        .find(|f| f.rule_id == "proton.fsr4_upgrade")
        .unwrap()
        .action
        .unwrap();
    assert_eq!(rm_legacy_fsr.operation, Operation::RemoveDeclaration);

    // 5. NVIDIA GTX 10/16 (1b80 / 2184 / 1f82) -> never recommend DLSS upgrade, remove if set
    for gtx_pci in ["1b80", "2184", "1f82"] {
        let mut r = base_amd(gtx_pci, "dlss_component");
        r.system.gpus[0].vendor = GpuVendor::Nvidia;
        assert!(
            !assess(&r, false)
                .unwrap()
                .findings
                .iter()
                .any(|f| f.rule_id == "proton.dlss_upgrade")
        );
        proton_config::record(
            &mut r.configuration.proton,
            "PROTON_DLSS_UPGRADE",
            "1",
            "steam.launch_options",
            Selection::Configured,
        );
        let rm = assess(&r, false)
            .unwrap()
            .findings
            .into_iter()
            .find(|f| f.rule_id == "proton.dlss_upgrade")
            .unwrap()
            .action
            .unwrap();
        assert_eq!(rm.operation, Operation::RemoveDeclaration);
    }

    // 6. Streamline Reflex-only (streamline_reflex_component) on RTX 20+ -> no DLSS upgrade
    let mut reflex_only = base_amd("2c02", "streamline_reflex_component");
    reflex_only.system.gpus[0].vendor = GpuVendor::Nvidia;
    assert!(
        !assess(&reflex_only, false)
            .unwrap()
            .findings
            .iter()
            .any(|f| f.rule_id == "proton.dlss_upgrade")
    );

    // 7. XeSS anti-cheat removal + new AntiCheatHint variants + version-pinned DLSS upgrade
    for ac in [
        AntiCheatHint::GameGuard,
        AntiCheatHint::Ace,
        AntiCheatHint::Vac,
        AntiCheatHint::DenuvoAntiCheat,
    ] {
        let mut r = base_amd("2c02", "xess_component");
        r.system.gpus[0].vendor = GpuVendor::Nvidia;
        r.inspection.binaries.push(Binary {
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
        r.inspection.anti_cheat_hints = vec![ac];
        proton_config::record(
            &mut r.configuration.proton,
            "PROTON_XESS_UPGRADE",
            "1",
            "steam.launch_options",
            Selection::Configured,
        );
        proton_config::record(
            &mut r.configuration.proton,
            "PROTON_DLSS_UPGRADE",
            "310.2.1",
            "steam.launch_options",
            Selection::Configured,
        );
        let out = assess(&r, false).unwrap();
        let xess_rm = out
            .findings
            .iter()
            .find(|f| f.rule_id == "proton.xess_upgrade")
            .unwrap()
            .action
            .as_ref()
            .unwrap();
        assert_eq!(xess_rm.operation, Operation::RemoveDeclaration);
        let dlss_rm = out
            .findings
            .iter()
            .find(|f| f.rule_id == "proton.dlss_upgrade")
            .unwrap()
            .action
            .as_ref()
            .unwrap();
        assert_eq!(dlss_rm.operation, Operation::RemoveDeclaration);
    }

    // 8. Wayland Keep warns "Disables Steam Overlay" when user explicitly enabled it
    let mut wl_keep = base_amd("7550", "fsr31_component");
    wl_keep.system.session = Some("wayland".into());
    wl_keep.system.host_capabilities = Some(HostCapabilities::default());
    proton_config::record(
        &mut wl_keep.configuration.proton,
        "PROTON_ENABLE_WAYLAND",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );
    let keep_action = assess(&wl_keep, false)
        .unwrap()
        .findings
        .into_iter()
        .find(|f| f.rule_id == "proton.wayland")
        .unwrap()
        .action
        .unwrap();
    assert_eq!(keep_action.operation, Operation::Keep);
    assert!(
        keep_action.instruction.contains("Disables Steam Overlay")
            || keep_action
                .conditions
                .iter()
                .any(|c| c.contains("Disables Steam Overlay"))
    );
}
