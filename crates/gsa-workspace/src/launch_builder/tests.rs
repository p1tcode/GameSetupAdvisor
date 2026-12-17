use super::*;
use crate::{
    advice,
    collection::{
        Area, Binary, ChainStatus, DistroFamily, HostCapabilities, Method, Observation,
        RunnerCapabilities,
        graphics::{Checkout, Component, Metadata, Tag},
        vulkan_probe::{VulkanDevice, VulkanDriverId, VulkanExtension},
    },
    inspection::{
        Architecture, EvidenceKind, FileReport, Library, PeEvidence, PeFormat, Symbol, Unknown,
    },
    model::{FactKind, GpuVendor},
    versions::Revision,
};
use std::collections::BTreeSet;

#[test]
fn synthesizes_combined_steam_and_goverlay_launch_options_from_proactive_advice() {
    let mut r = gsa_advice::test_fixtures::advice_report_fixture(999_999, false);
    r.launch.chain.status = ChainStatus::Supported;
    r.evidence.observations.push(Observation {
        source: "steam.launch_options".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("0".repeat(64)),
    });
    r.system.session = Some("wayland".into());
    r.system.gpus = vec![gsa_collect::collection::Gpu {
        vendor: GpuVendor::Nvidia,
        pci_device: "2c02".into(),
        name: None,
        driver: Some("nvidia".into()),
        driver_version: Some("620.73.04".into()),
    }];
    r.system.vulkan_devices = vec![VulkanDevice {
        vendor: GpuVendor::Nvidia,
        pci_device: "2c02".into(),
        api_version: "1.4.357".into(),
        driver_id: VulkanDriverId::NvidiaProprietary,
        driver_version: Some("620.73.4.0".into()),
        extensions: vec![VulkanExtension::ExtDescriptorHeap],
    }];
    r.system.host_capabilities = Some(HostCapabilities {
        distro: Some(DistroFamily::Arch),
        ntsync_device: true,
        sched_ext_active: false,
        pipewire_present: true,
        game_performance_installed: true,
        gamemoderun_installed: false,
        mangohud_installed: true,
        gamescope_installed: true,
        ..Default::default()
    });
    r.runner.capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec![
            "PROTON_USE_NTSYNC".into(),
            "PROTON_ENABLE_WAYLAND".into(),
            "PROTON_DLSS_UPGRADE".into(),
            "PROTON_LOCAL_SHADER_CACHE".into(),
            "PROTON_USE_PIPEWIRE".into(),
        ],
    });
    r.runner.components = vec![Metadata {
        component: Component::Vkd3dProton,
        revision: Revision::try_from("a".repeat(40)).unwrap(),
        tag: Some(Tag {
            major: 3,
            minor: 1,
            patch: None,
            commits_after_tag: None,
        }),
        checkout: Checkout::Recorded,
    }];
    r.inspection.binaries = vec![
        Binary {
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
                    imported_libraries: [Library::D3d12].into_iter().collect::<BTreeSet<_>>(),
                    imported_symbols: [Symbol::D3d12CreateDevice]
                        .into_iter()
                        .collect::<BTreeSet<_>>(),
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
    r.assessment.advice = Some(advice::assess(&r, false).unwrap());

    let built = build(&r).expect("should synthesize combined launch options");
    let cmd = built.steam_command.as_deref().unwrap();
    assert!(cmd.contains("PROTON_USE_NTSYNC=1"));
    assert!(!cmd.contains("PROTON_ENABLE_WAYLAND=1"));
    assert!(cmd.contains("PROTON_DLSS_UPGRADE=1"));
    assert!(cmd.contains("PROTON_LOCAL_SHADER_CACHE=1"));
    assert!(cmd.contains("PROTON_USE_PIPEWIRE=1"));
    assert!(cmd.contains("VKD3D_CONFIG=descriptor_heap"));
    assert!(cmd.contains("__GL_SHADER_DISK_CACHE_SIZE=12884901888"));
    assert!(cmd.ends_with("game-performance %command%"));
    let goverlay = built.goverlay_env.as_deref().unwrap();
    assert!(goverlay.contains("PROTON_USE_NTSYNC=1"));
    assert!(goverlay.contains("VKD3D_CONFIG=descriptor_heap"));
    assert!(!goverlay.contains("%command%"));
}

#[test]
fn preserves_gamescope_flags_fgmod_pacing_trailing_args_and_formats_launchers() {
    use gsa_collect::collection::{
        FgmodInvocation, GamescopeInvocation, GamescopeLimit, GamescopeLimitKind, Wrapper,
        launcher_config::{EnvironmentOrder, LauncherConfiguration},
        nvapi::{NvapiDeclaration, NvapiValue},
        pacing::{
            Choice, Declaration as PDecl, Layer as PLayer, OptionKey, Scope, Selection, Source,
            Value as PVal,
        },
        proton_config,
    };
    let mut r = gsa_advice::test_fixtures::advice_report_fixture(999_999, false);
    r.launch.chain.status = ChainStatus::Supported;
    r.launch.chain.wrappers = vec![Wrapper::Gamescope, Wrapper::GoverlayFgmod];
    r.launch.chain.fgmod_invocation = Some(FgmodInvocation::LocalRelative);
    r.launch.chain.trailing_args = vec!["-novid".into(), "-dx12".into()];
    r.launch.chain.gamescope = vec![GamescopeInvocation {
        wrapper_index: 0,
        source: "steam.launch_options".into(),
        limits: vec![GamescopeLimit {
            kind: GamescopeLimitKind::Foreground,
            value: 144,
        }],
        mangoapp_requested: true,
        flags: vec![
            "-W".into(),
            "2560".into(),
            "-H".into(),
            "1440".into(),
            "-f".into(),
        ],
    }];
    r.system.host_capabilities = Some(HostCapabilities {
        ntsync_device: true,
        ..Default::default()
    });
    r.runner.capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec!["PROTON_USE_NTSYNC".into()],
    });
    r.evidence.observations.push(Observation {
        source: "steam.launch_options".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("0".repeat(64)),
    });
    r.configuration.nvapi.declarations.insert(
        "DXVK_NVAPI_VKREFLEX".into(),
        NvapiDeclaration {
            value: NvapiValue::Integer(1),
            source: "steam.launch_options".into(),
            kind: FactKind::Configured,
            sources: vec![],
        },
    );
    r.configuration.pacing.push(PLayer {
        source: Source::MangoEnvironment,
        origin: None,
        preset: None,
        selection: Selection::Configured,
        declarations: vec![PDecl {
            option: OptionKey::MangoPresentMode,
            value: PVal::Choice(Choice::Mailbox),
            section: 0,
            scope: Scope::Global,
        }],
        issue: None,
    });
    r.assessment
        .advice_context
        .as_mut()
        .unwrap()
        .environment
        .insert(
            "WINEDLLOVERRIDES".into(),
            gsa_advice::advice::Declaration {
                value: Value::Unknown,
                source: "steam.launch_options".into(),
                kind: FactKind::Configured,
            },
        );
    r.assessment.advice = Some(advice::assess(&r, false).unwrap());
    let built = build(&r).unwrap();
    let cmd = built.steam_command.as_deref().unwrap();
    assert!(cmd.contains("PROTON_USE_NTSYNC=1"));
    assert!(cmd.contains("DXVK_NVAPI_VKREFLEX=1"));
    assert!(cmd.contains("MANGOHUD_CONFIG=vulkan_present_mode=mailbox"));
    assert!(cmd.contains("gamescope -W 2560 -H 1440 -f --nested-refresh 144 --mangoapp -- ./fgmod %command% -novid -dx12"));
    assert!(!cmd.contains("WINEDLLOVERRIDES="));
    assert!(built.changes.iter().any(|c| c.contains("WINEDLLOVERRIDES")));

    // steam.gamescope_overlay replaces standalone mangohud with gamescope --mangoapp
    let mut overlay = gsa_advice::test_fixtures::advice_report_fixture(999_999, false);
    overlay.launch.chain.status = ChainStatus::Supported;
    overlay.launch.chain.wrappers = vec![Wrapper::Gamescope, Wrapper::Mangohud];
    overlay.launch.chain.gamescope = vec![GamescopeInvocation {
        wrapper_index: 0,
        source: "steam.launch_options".into(),
        limits: Vec::new(),
        mangoapp_requested: false,
        flags: vec!["-f".into()],
    }];
    overlay.evidence.observations.push(Observation {
        source: "steam.launch_options".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("0".repeat(64)),
    });
    overlay.assessment.advice = Some(advice::assess(&overlay, false).unwrap());
    let overlay_built = build(&overlay).unwrap();
    assert_eq!(
        overlay_built.steam_command.as_deref(),
        Some("gamescope -f --mangoapp -- %command%")
    );

    // Verified Keep-only baseline emits snippet when concrete env exists, and None when all unset.
    let mut keep_only = gsa_advice::test_fixtures::advice_report_fixture(999_999, false);
    keep_only.launch.chain.status = ChainStatus::Supported;
    keep_only.evidence.observations.push(Observation {
        source: "steam.launch_options".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("0".repeat(64)),
    });
    keep_only.system.host_capabilities = Some(HostCapabilities {
        ntsync_device: true,
        ..Default::default()
    });
    keep_only.runner.capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec!["PROTON_USE_NTSYNC".into()],
    });
    proton_config::record(
        &mut keep_only.configuration.proton,
        "PROTON_USE_NTSYNC",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );
    keep_only.assessment.advice = Some(advice::assess(&keep_only, false).unwrap());
    let baseline = build(&keep_only).unwrap();
    assert_eq!(
        baseline.steam_command.as_deref(),
        Some("PROTON_USE_NTSYNC=1 %command%")
    );
    assert!(
        baseline
            .changes
            .iter()
            .any(|c| c.contains("Verified baseline: keep PROTON_USE_NTSYNC=1"))
    );

    // Non-Steam Faugus formats space-separated args without %command%
    let mut faugus = keep_only.clone();
    faugus.integration.launcher = Launcher::Faugus;
    faugus
        .assessment
        .advice_context
        .as_mut()
        .unwrap()
        .steam_app_id = None;
    faugus.launch.launcher_configuration = Some(LauncherConfiguration {
        wine: None,
        environment_order: EnvironmentOrder::FaugusGlobalLast,
        complete: true,
        launch_unresolved: false,
        controls: Vec::new(),
    });
    faugus.configuration.proton.clear();
    faugus.assessment.advice = Some(advice::assess(&faugus, false).unwrap());
    let faugus_built = build(&faugus).unwrap();
    assert!(faugus_built.steam_command.is_none());
    assert_eq!(
        faugus_built.launcher_label.as_deref(),
        Some("Faugus Launch Arguments")
    );
    let f_cmd = faugus_built.launcher_command.as_deref().unwrap();
    assert!(f_cmd.contains("PROTON_USE_NTSYNC=1"));
    assert!(!f_cmd.contains("%command%"));
}

#[test]
fn revalidates_tampered_gamescope_flags_and_trailing_args_at_projection_boundary() {
    use gsa_collect::collection::{
        GamescopeInvocation, GamescopeLimit, GamescopeLimitKind, Wrapper,
    };
    let mut r = gsa_advice::test_fixtures::advice_report_fixture(999_999, false);
    r.launch.chain.status = ChainStatus::Supported;
    r.launch.chain.wrappers = vec![Wrapper::Gamescope];
    r.launch.chain.gamescope = vec![GamescopeInvocation {
        wrapper_index: 0,
        source: "steam.launch_options".into(),
        limits: vec![GamescopeLimit {
            kind: GamescopeLimitKind::Foreground,
            value: 144,
        }],
        mangoapp_requested: true,
        flags: vec![
            "-W".into(),
            "2560".into(),
            "-f".into(),
            "/home/secretuser/evil".into(),
            ";rm -rf /".into(),
            "$(id)".into(),
            "-H".into(),
            "999999".into(),
        ],
    }];
    r.launch.chain.trailing_args = vec![
        "-novid".into(),
        "/home/secretuser/save".into(),
        "$API_TOKEN".into(),
        "$(whoami)".into(),
        "-safe;evil".into(),
        "(subshell)".into(),
        "foo=(bar)".into(),
        "x=hello world".into(),
        "foo={a,b}".into(),
        "-dx12".into(),
    ];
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
    r.assessment.advice = Some(advice::assess(&r, false).unwrap());

    let built = build(&r).unwrap();
    let cmd = built.steam_command.as_deref().unwrap();
    assert!(cmd.contains(
        "gamescope -W 2560 -f --nested-refresh 144 --mangoapp -- %command% -novid -dx12"
    ));
    for forbidden in [
        "secretuser",
        ";rm",
        "$(id)",
        "999999",
        "$API_TOKEN",
        "$(whoami)",
        "evil",
        "subshell",
        "(bar)",
        "hello world",
        "{a,b}",
    ] {
        assert!(!cmd.contains(forbidden), "leaked `{forbidden}` in {cmd}");
    }
    assert!(built.changes.iter().any(|c| c.contains("game arguments")));
    assert!(
        built
            .changes
            .iter()
            .any(|c| c.contains("gamescope options"))
    );
}

#[test]
fn profile_items_classify_global_vs_per_game_scope_and_convert_to_apply_operations() {
    let mut r = gsa_advice::test_fixtures::space_marine_with_frame_generation();
    r.inspection.anti_cheat_hints.clear();

    assert_eq!(
        classify_profile_scope("PROTON_USE_NTSYNC", ProfileAction::Enable, &r).0,
        ProfileScopeAdvice::GlobalDefault
    );
    assert_eq!(
        classify_profile_scope("PROTON_USE_PIPEWIRE", ProfileAction::Enable, &r).0,
        ProfileScopeAdvice::PerGameOnly
    );
    assert_eq!(
        classify_profile_scope(
            "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP",
            ProfileAction::Enable,
            &r
        )
        .0,
        ProfileScopeAdvice::GlobalDefault
    );
    assert_eq!(
        classify_profile_scope("PROTON_DLSS_UPGRADE", ProfileAction::Enable, &r).0,
        ProfileScopeAdvice::PerGameOnly
    );
    assert_eq!(
        classify_profile_scope("PROTON_XESS_UPGRADE", ProfileAction::Enable, &r).0,
        ProfileScopeAdvice::PerGameOnly
    );
    assert_eq!(
        classify_profile_scope("PROTON_FSR4_UPGRADE", ProfileAction::Enable, &r).0,
        ProfileScopeAdvice::PerGameOnly
    );
    assert_eq!(
        classify_profile_scope("PROTON_FSR4_RDNA3_UPGRADE", ProfileAction::Enable, &r).0,
        ProfileScopeAdvice::PerGameOnly
    );
    assert_eq!(
        classify_profile_scope("VKD3D_CONFIG", ProfileAction::Enable, &r).0,
        ProfileScopeAdvice::PerGameOnly
    );
    assert_eq!(
        classify_profile_scope("PROTON_USE_WOW64", ProfileAction::Enable, &r).0,
        ProfileScopeAdvice::PerGameOnly
    );
    assert_eq!(
        classify_profile_scope("PROTON_USE_NTSYNC", ProfileAction::Disable, &r).0,
        ProfileScopeAdvice::PerGameOnly
    );

    // Anti-cheat hints also keep upscaler upgrades PerGameOnly with anti-cheat rationale.
    r.inspection
        .anti_cheat_hints
        .push(gsa_collect::collection::AntiCheatHint::EasyAntiCheat);
    let (ac_scope, ac_reason) =
        classify_profile_scope("PROTON_DLSS_UPGRADE", ProfileAction::Enable, &r);
    assert_eq!(ac_scope, ProfileScopeAdvice::PerGameOnly);
    assert!(ac_reason.contains("Anti-cheat"));

    // Check conversion into ApplyOperation
    let ntsync = ProfileItem {
        name: "PROTON_USE_NTSYNC".into(),
        value: Some("1".into()),
        scope: ProfileScopeAdvice::GlobalDefault,
        action: ProfileAction::Enable,
        scope_reason: "",
    };
    assert_eq!(
        ntsync.to_apply_operation(),
        Some(ApplyOperation::SetEnv {
            key: "PROTON_USE_NTSYNC".into(),
            value: "1".into()
        })
    );
    let remove_var = ProfileItem {
        name: "PROTON_ENABLE_WAYLAND".into(),
        value: None,
        scope: ProfileScopeAdvice::PerGameOnly,
        action: ProfileAction::Disable,
        scope_reason: "",
    };
    assert_eq!(
        remove_var.to_apply_operation(),
        Some(ApplyOperation::RemoveEnv {
            key: "PROTON_ENABLE_WAYLAND".into()
        })
    );
    let perf = ProfileItem {
        name: "game-performance".into(),
        value: None,
        scope: ProfileScopeAdvice::GlobalDefault,
        action: ProfileAction::Enable,
        scope_reason: "",
    };
    assert_eq!(
        perf.to_apply_operation(),
        Some(ApplyOperation::EnableWrapper {
            wrapper: GsaWrapper::GamePerformance
        })
    );
}

#[test]
fn gsa_setup_details_adapt_to_launcher_goverlay_and_flatpak() {
    let mut r = gsa_advice::test_fixtures::advice_report_fixture(999_993, false);
    r.game.key = "steam-native-999993-abcd".into();
    r.integration.launcher = Launcher::Steam;
    r.integration.installation = InstallationKind::Native;

    let (label, cmd, note) = gsa_setup_details(&r, false);
    assert!(label.unwrap().contains("Steam"));
    assert!(cmd.as_deref().unwrap().ends_with("gsa-run %command%"));
    assert!(note.is_some());

    // With GOverlay active, still emits valid Steam `gsa-run %command%` with bgmod placement note
    let (_label, cmd_gov, note_gov) = gsa_setup_details(&r, true);
    assert!(cmd_gov.as_deref().unwrap().ends_with("gsa-run %command%"));
    assert!(note_gov.unwrap().contains("bgmod"));

    // Flatpak omits gsa-run setup cleanly
    r.integration.installation = InstallationKind::Flatpak;
    assert_eq!(gsa_setup_details(&r, false), (None, None, None));
}

#[test]
fn non_steam_launch_builder_omits_steam_command_and_faugus_globals() {
    use gsa_collect::collection::{
        HostCapabilities, RunnerCapabilities,
        launcher_config::{EnvironmentOrder, LauncherConfiguration},
        pacing::Selection,
    };
    let mut faugus = gsa_advice::test_fixtures::advice_report_fixture(999_993, false);
    faugus.integration.launcher = Launcher::Faugus;
    faugus
        .assessment
        .advice_context
        .as_mut()
        .unwrap()
        .steam_app_id = None;
    faugus.system.host_capabilities = Some(HostCapabilities {
        ntsync_device: true,
        ..Default::default()
    });
    faugus.runner.capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec![
            "PROTON_USE_NTSYNC".into(),
            "PROTON_LOCAL_SHADER_CACHE".into(),
        ],
    });
    faugus.launch.launcher_configuration = Some(LauncherConfiguration {
        wine: None,
        environment_order: EnvironmentOrder::FaugusGlobalLast,
        complete: true,
        launch_unresolved: false,
        controls: Vec::new(),
    });
    faugus.launch.chain.wrappers.push(Wrapper::GamePerformance);
    proton_config::record(
        &mut faugus.configuration.proton,
        "PROTON_LOCAL_SHADER_CACHE",
        "1",
        "faugus.environment",
        Selection::Configured,
    );
    faugus.assessment.advice = Some(advice::assess(&faugus, false).unwrap());
    let built = build(&faugus).expect("Faugus suggested launch");
    assert!(
        built.steam_command.is_none(),
        "non-Steam launcher must never emit steam_command with %command%"
    );
    let cmd = built.launcher_command.as_deref().unwrap();
    assert!(cmd.contains("PROTON_USE_NTSYNC=1"));
    assert!(
        !cmd.contains("PROTON_LOCAL_SHADER_CACHE"),
        "Faugus global envar.json must not leak into per-game Launch Arguments: {cmd}"
    );
}

#[test]
fn profile_scope_classification_env_targets_and_control_views_cover_expanded_keys() {
    let mut r = gsa_advice::test_fixtures::defaults_clean();
    assert_eq!(
        classify_profile_scope("PROTON_ENABLE_WAYLAND", ProfileAction::Enable, &r).0,
        ProfileScopeAdvice::PerGameOnly,
        "PROTON_ENABLE_WAYLAND must be PerGameOnly to avoid breaking Steam Overlay globally"
    );

    r.inspection.anti_cheat_hints = vec![gsa_collect::collection::AntiCheatHint::EasyAntiCheat];
    for key in [
        "PROTON_FSR4_RDNA3_UPGRADE",
        "PROTON_USE_OPTISCALER",
        "PROTON_USE_WOW64",
    ] {
        assert_eq!(
            classify_profile_scope(key, ProfileAction::Disable, &r).0,
            ProfileScopeAdvice::PerGameOnly,
            "{key} disable under anti-cheat must be PerGameOnly"
        );
    }

    for key in [
        "MANGOHUD",
        "MANGOHUD_DLSYM",
        "MANGOHUD_CONFIG",
        "MANGOHUD_FPS_LIMIT",
        "ENABLE_VKBASALT",
        "MESA_VK_WSI_PRESENT_MODE",
    ] {
        assert!(is_env_target(key), "is_env_target should recognize {key}");
    }

    for key in ["DXVK_ENABLE_NVAPI", "PROTON_USE_WOW64", "WINEFSYNC"] {
        assert!(
            crate::cards::environment(&r, key, Some("1".into()), Some("steam.launch_options"))
                .is_some(),
            "cards::environment should provide ControlView for {key}"
        );
    }
}
