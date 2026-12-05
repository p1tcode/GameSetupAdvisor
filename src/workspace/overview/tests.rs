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
    let mut report = crate::workspace::tests::capture();
    report.launch_chain.status = ChainStatus::Supported;
    report.execution = Some(Execution {
        platform: LaunchPlatform::Windows,
        steam_runtime: Some(RuntimeSelection {
            runtime: SteamRuntime::Sniper,
            source: "steam.compatibility_mapping".into(),
            installation_found: true,
        }),
        ..Default::default()
    });
    report.anti_cheat_hints = vec![AntiCheatHint::EasyAntiCheat];
    report.binaries = vec![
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
    report.runner_selection = Some(RunnerSelection {
        name: "cachyos-10.0-slr".into(),
        source: "steam.global_mapping".into(),
        installation_found: true,
    });
    report.facts.runner.family = ComponentFamily::CachyosProton;
    report.facts.runner.version = VersionLabel::new("10.0.20260101-slr").unwrap();
    report.facts.bundled_low_latency = Some(crate::model::ComponentIdentity {
        family: ComponentFamily::Vkd3dLowLatency,
        version: VersionLabel::default(),
        revision: Some(Revision::try_from("a".repeat(40)).unwrap()),
        origin: crate::model::Origin::BinaryInspection,
    });
    report.runner_capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec!["PROTON_USE_NTSYNC".into(), "SECRET_UNLISTED_VAR".into()],
    });
    report.runner_app_defaults = Some(RunnerAppDefaults {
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
        &mut report.graphics_configuration,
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
    tampered.runner_selection.as_mut().unwrap().name = "/PRIVATE-INSTALL/user@host/$SECRET".into();
    tampered.facts.runner.version = VersionLabel::new("/PRIVATE/1.0").unwrap();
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
    use crate::collection::{
        ChainStatus, HostCapabilities, Method, Observation, RunnerCapabilities,
        pacing::{Origin, Selection},
        proton_config::{Declaration, Key},
    };
    use crate::model::FactKind;

    let mut report = crate::advice::tests::report(999_999, false);
    report.game.key = "steam-native-999999-0123456789ab".into();
    report.launch_chain.status = ChainStatus::Supported;
    report.observations.push(Observation {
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
    report.runner_capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec!["PROTON_USE_NTSYNC".into(), "PROTON_ENABLE_WAYLAND".into()],
    });
    report.proton_configuration.push(Declaration {
        key: Key::UseNtsync,
        value: Some("/home/user@host/$SECRET/<script>\\path".into()),
        origin: Some(Origin::SteamLaunchOptions),
        selection: Selection::Configured,
        issue: None,
    });
    report.proton_configuration.push(Declaration {
        key: Key::EnableWayland,
        value: Some("1".into()),
        origin: Some(Origin::SteamLaunchOptions),
        selection: Selection::Configured,
        issue: None,
    });
    report.advice = Some(crate::advice::assess(&report, false).unwrap());
    // Simulate a tampered value injected into a persisted finalizable snapshot after assessment.
    report.proton_configuration[1].value = Some("/home/user@host/$WAYLAND_SECRET/<tag>".into());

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
