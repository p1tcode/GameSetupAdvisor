use super::*;
use crate::{
    collection::{
        AntiCheatHint, Area, Binary, ChainStatus, DistroFamily, Execution, Gpu, GpuName,
        GpuNameSource, HostCapabilities, LaunchPlatform, RunnerAppDefaults, RunnerCapabilities,
        RunnerSelection, RuntimeSelection, SteamRuntime,
        graphics_config::{self, Key},
        pacing::Selection,
        vulkan_probe::{VulkanDevice, VulkanDriverId, VulkanExtension},
    },
    guard::GuardState,
    inspection::{
        Architecture, EvidenceKind, FileReport, FixedVersion, Library, PeEvidence, PeFormat,
        Unknown,
    },
    versions::{Revision, VersionLabel},
};

#[test]
fn diagnostics_projection_surfaces_game_runner_host_gpu_and_settings_and_redacts_secrets() {
    let mut report = crate::tests::capture();
    report.launch.chain.status = ChainStatus::Supported;
    report.runner.execution = Some(Execution {
        platform: LaunchPlatform::Windows,
        steam_runtime: Some(RuntimeSelection {
            runtime: SteamRuntime::Sniper,
            source: "steam.compatibility_mapping".into(),
            installation_found: true,
        }),
        ..Default::default()
    });
    report.inspection.anti_cheat_hints = vec![AntiCheatHint::EasyAntiCheat];
    report.inspection.binaries = vec![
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
                    import_count: 2,
                    export_count: 0,
                    imported_libraries: [Library::D3d12, Library::Nvapi].into_iter().collect(),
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
                evidence: Some(PeEvidence {
                    format: PeFormat::Pe32Plus,
                    architecture: Architecture::X86_64,
                    kind: EvidenceKind::Included,
                    import_count: 0,
                    export_count: 0,
                    imported_libraries: BTreeSet::new(),
                    imported_symbols: BTreeSet::new(),
                    exported_symbols: BTreeSet::new(),
                    fixed_version: Some(FixedVersion {
                        file: [3, 7, 10, 0],
                        product: [3, 7, 10, 0],
                    }),
                    configured_use: Unknown::Unknown,
                    runtime_use: Unknown::Unknown,
                    component_identity: Unknown::Unknown,
                }),
                issue: None,
            },
        },
    ];
    report.runner.selection = Some(RunnerSelection {
        name: "cachyos-10.0-slr".into(),
        source: "steam.global_mapping".into(),
        installation_found: true,
    });
    report.launch.facts.runner.family = ComponentFamily::CachyosProton;
    report.launch.facts.runner.version = VersionLabel::new("10.0.20260101-slr").unwrap();
    report.launch.facts.bundled_low_latency = Some(gsa_core::model::ComponentIdentity {
        family: ComponentFamily::Vkd3dLowLatency,
        version: VersionLabel::default(),
        revision: Some(Revision::try_from("a".repeat(40)).unwrap()),
        origin: gsa_core::model::Origin::BinaryInspection,
    });
    report.runner.capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec!["PROTON_USE_NTSYNC".into(), "SECRET_UNLISTED_VAR".into()],
    });
    report.runner.app_defaults = Some(RunnerAppDefaults {
        source: "runner.protonfixes".into(),
        vkd3d_config_tokens: vec!["descriptor_heap".into(), "/private/token".into()],
    });
    report.system.kernel = Some("6.14.2".into());
    report.system.session = Some("wayland".into());
    report.system.host_capabilities = Some(HostCapabilities {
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
    report.system.gpus = vec![Gpu {
        vendor: GpuVendor::Nvidia,
        pci_device: "2c02".into(),
        name: Some(GpuName {
            label: "NVIDIA GeForce RTX 5080".into(),
            source: GpuNameSource::Hwdata,
        }),
        driver: Some("nvidia".into()),
        driver_version: Some("580.82.09".into()),
    }];
    report.system.vulkan_devices = vec![VulkanDevice {
        vendor: GpuVendor::Nvidia,
        pci_device: "2c02".into(),
        api_version: "1.4.357".into(),
        driver_id: VulkanDriverId::NvidiaProprietary,
        driver_version: Some("580.82.09".into()),
        extensions: vec![
            VulkanExtension::ExtDescriptorHeap,
            VulkanExtension::NvLowLatency2,
        ],
    }];
    graphics_config::record(
        &mut report.configuration.graphics,
        Key::MesaCacheMaxSize.name(),
        "12G",
        "steam.launch_options",
        Selection::Configured,
    );

    let view = ReportView::project(report.clone(), AttemptToken(1)).unwrap();
    let d = &view.diagnostics;
    assert_eq!(d.game.platform, "Windows");
    assert_eq!(d.game.architecture, Some("64-bit"));
    assert_eq!(d.game.graphics_apis, vec!["Direct3D 12", "NVAPI"]);
    assert_eq!(d.game.components[0].kind, "DLSS");
    assert_eq!(
        d.game.components[0].fixed_version.as_deref(),
        Some("3.7.10.0")
    );
    assert_eq!(d.game.anti_cheat_hints, vec!["Easy Anti-Cheat"]);
    assert!(d.game.binary_scan_complete);

    assert_eq!(d.runner.selection_name.as_deref(), Some("cachyos-10.0-slr"));
    assert_eq!(d.runner.supported_proton_vars, vec!["PROTON_USE_NTSYNC"]);
    assert_eq!(d.runner.app_defaults_source, Some("Protonfixes"));
    assert_eq!(d.runner.app_defaults_vkd3d_tokens, vec!["descriptor_heap"]);
    assert!(d.runner.bundled_vkd3d_low_latency);
    assert!(
        d.runner
            .steam_linux_runtime
            .as_deref()
            .is_some_and(|s| s.contains("sniper") && s.contains("installed"))
    );

    assert_eq!(d.system.distro, Some("CachyOS"));
    assert_eq!(d.system.kernel.as_deref(), Some("6.14.2"));
    assert_eq!(d.system.session, Some("Wayland"));
    assert_eq!(d.system.ntsync_available, Some(true));
    assert_eq!(d.system.sched_ext_active, Some(true));
    assert!(d.system.wrappers.as_ref().unwrap().game_performance);
    assert_eq!(d.system.gpus[0].vulkan_driver, Some("NVIDIA proprietary"));
    assert!(d.system.gpus[0].ext_descriptor_heap);
    assert!(d.system.gpus[0].ext_nv_low_latency2);

    // Tamper report with private strings and incomplete guard -> strict redaction
    let mut tampered = report;
    tampered.guard.state = GuardState::Aborted;
    tampered.runner.selection.as_mut().unwrap().name = "/PRIVATE-INSTALL/user@host/$SECRET".into();
    tampered.launch.facts.runner.version = VersionLabel::new("/PRIVATE/1.0").unwrap();
    tampered.system.kernel = Some("/PRIVATE/kernel".into());
    tampered.system.gpus[0].pci_device = "bad$id".into();
    tampered.system.gpus[0].name.as_mut().unwrap().label = "/home/user@host/GPU".into();
    tampered.system.gpus[0].driver = Some("/custom/driver".into());
    let tampered_view = ReportView::project(tampered, AttemptToken(2)).unwrap();
    let debug = format!(
        "{:?}{:?}",
        tampered_view.diagnostics, tampered_view.suggested_launch
    );
    assert!(!debug.contains("PRIVATE-INSTALL"));
    assert!(!debug.contains("$SECRET"));
    assert!(!debug.contains("user@host"));
    assert!(!debug.contains("/custom/driver"));
    assert!(tampered_view.diagnostics.settings_summary.withheld);
    assert_eq!(tampered_view.diagnostics.runner.version, "unknown");
    assert_eq!(
        tampered_view.diagnostics.system.gpus[0].pci_device,
        "unknown"
    );
}

#[test]
fn redacts_tampered_proton_configuration_values_in_finalizable_settings_and_overview() {
    use gsa_collect::collection::{
        ChainStatus, HostCapabilities, Method, Observation, RunnerCapabilities,
        pacing::{Origin, Selection},
        proton_config::{Declaration, Key},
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
    report.system.session = Some("wayland".into());
    report.system.host_capabilities = Some(HostCapabilities {
        ntsync_device: true,
        ..Default::default()
    });
    report.runner.capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec!["PROTON_USE_NTSYNC".into(), "PROTON_ENABLE_WAYLAND".into()],
    });
    report.configuration.proton.push(Declaration {
        key: Key::UseNtsync,
        value: Some("/home/user@host/$SECRET/<script>\\path".into()),
        origin: Some(Origin::SteamLaunchOptions),
        selection: Selection::Configured,
        issue: None,
    });
    report.configuration.proton.push(Declaration {
        key: Key::EnableWayland,
        value: Some("1".into()),
        origin: Some(Origin::SteamLaunchOptions),
        selection: Selection::Configured,
        issue: None,
    });
    report.assessment.advice = Some(gsa_advice::advice::assess(&report, false).unwrap());
    // Simulate a tampered value injected into a persisted finalizable snapshot after assessment.
    report.configuration.proton[1].value = Some("/home/user@host/$WAYLAND_SECRET/<tag>".into());

    let view = ReportView::project(report, AttemptToken(3)).unwrap();
    let serialized_settings = format!("{:?}", view.settings);
    let serialized_summary = format!("{:?}", view.diagnostics.settings_summary);
    for secret in [
        "/home/user",
        "@host",
        "$SECRET",
        "$WAYLAND_SECRET",
        "<script>",
        "<tag>",
        "\\path",
    ] {
        assert!(
            !serialized_settings.contains(secret),
            "settings leaked `{secret}`: {serialized_settings}"
        );
        assert!(
            !serialized_summary.contains(secret),
            "settings_summary leaked `{secret}`: {serialized_summary}"
        );
    }
    for row in &view.settings {
        if let Some(ctrl) = &row.control {
            assert!(ctrl.value.is_none());
        }
    }
    assert!(view.diagnostics.settings_summary.active_labels.is_empty());
}

#[test]
fn mod_hygiene_projects_high_priority_warning_with_safe_relative_labels() {
    use gsa_collect::collection::{ModArtifact, ModArtifactKind, ModHygieneReport};

    let mut report = crate::tests::capture();
    report.inspection.anti_cheat_hints = vec![AntiCheatHint::EasyAntiCheat];
    report.inspection.mod_hygiene = Some(ModHygieneReport {
        conflict_detected: true,
        anti_cheat_engines: vec![AntiCheatHint::EasyAntiCheat],
        artifacts: vec![
            ModArtifact {
                kind: ModArtifactKind::ProxyDll,
                relative_path: "dxgi.dll".into(),
                is_directory: false,
            },
            ModArtifact {
                kind: ModArtifactKind::AsiInjector,
                relative_path: "Binaries/Win64/plugins/mod.asi".into(),
                is_directory: false,
            },
            ModArtifact {
                kind: ModArtifactKind::ProxyDll,
                relative_path: "/home/secret/evil.dll".into(),
                is_directory: false,
            },
        ],
    });

    let view = ReportView::project(report, AttemptToken(9)).unwrap();
    assert_eq!(
        view.diagnostics.game.mod_conflicts,
        vec![
            "dxgi.dll".to_owned(),
            "Binaries/Win64/plugins/mod.asi".to_owned()
        ]
    );
    let row = view
        .settings
        .iter()
        .find(|s| s.title == "Anti-cheat · Mod/proxy DLL conflict")
        .expect("mod_hygiene SettingView row");
    assert_eq!(row.priority, FindingPriority::High);
    assert_eq!(row.state, FindingState::Change);
    assert_eq!(row.area, SetupArea::Game);
    assert!(row.current.contains("Binaries/Win64/plugins/mod.asi"));
    assert!(!row.current.contains("/home/secret"));
    assert_eq!(view.diagnostics.settings_summary.conflict_count, 1);
}

#[test]
fn local_protonfixes_and_links_project_and_redact_tampered_entries() {
    use gsa_collect::collection::{LocalProtonfix, ProtonfixEnvVar, ProtonfixSummary};

    let mut report = crate::tests::capture();
    report.assessment.advice_context = Some(gsa_advice::advice::Context {
        steam_app_id: Some(1091500),
        environment: Default::default(),
        proton_options_checked: true,
    });
    report.runner.local_protonfixes = vec![
        LocalProtonfix {
            source_kind: "Installed GE-Proton".into(),
            app_id: 1091500,
            workarounds: ProtonfixSummary {
                has_fix: true,
                vkd3d_config_tokens: vec!["descriptor_heap".into(), "/secret/token".into()],
                env_vars: vec![
                    ProtonfixEnvVar {
                        key: "PROTON_DXVK_D3D8".into(),
                        value: "1".into(),
                    },
                    ProtonfixEnvVar {
                        key: "SECRET_PATH".into(),
                        value: "/home/user/private".into(),
                    },
                ],
                protontricks: vec!["vcrun2022".into(), "/bad/verb".into()],
                winedll_overrides: vec!["dxgi=n,b".into(), "bad=/path".into()],
                flags: vec!["disable_nvapi".into(), "arbitrary_code()".into()],
            },
        },
        LocalProtonfix {
            source_kind: "/home/user/GE-Proton9-20-secret".into(),
            app_id: 1091500,
            workarounds: ProtonfixSummary {
                has_fix: true,
                ..Default::default()
            },
        },
    ];

    let view = ReportView::project(report.clone(), AttemptToken(12)).unwrap();
    assert_eq!(
        view.links.protondb_url,
        "https://www.protondb.com/app/1091500"
    );
    assert_eq!(
        view.links.pcgamingwiki_url,
        "https://www.pcgamingwiki.com/api/appid.php?appid=1091500"
    );
    assert_eq!(view.local_protonfixes.len(), 1);
    assert_eq!(view.diagnostics.runner.local_protonfixes.len(), 1);
    let summary = &view.local_protonfixes[0].workarounds;
    assert_eq!(summary.vkd3d_config_tokens, vec!["descriptor_heap"]);
    assert_eq!(
        summary.env_vars,
        vec![ProtonfixEnvVar {
            key: "PROTON_DXVK_D3D8".into(),
            value: "1".into(),
        }]
    );
    assert_eq!(summary.protontricks, vec!["vcrun2022"]);
    assert_eq!(summary.winedll_overrides, vec!["dxgi=n,b"]);
    assert_eq!(summary.flags, vec!["disable_nvapi"]);

    let debug = format!("{:?}{:?}", view.local_protonfixes, view.diagnostics.runner);
    assert!(!debug.contains("/secret"));
    assert!(!debug.contains("/home/user"));
    assert!(!debug.contains("arbitrary_code"));

    let text = crate::report_text(&report);
    assert!(text.contains("Installed GE-Proton"));
    assert!(text.contains("https://www.protondb.com/app/1091500"));
    assert!(text.contains("https://www.pcgamingwiki.com/api/appid.php?appid=1091500"));
    assert!(!text.contains("/home/user/GE-Proton9-20-secret"));
    assert!(!text.contains("/home/user/private"));
}
