use super::*;
use crate::{
    collection::{
        AnalysisObserver, AnalysisStage, AntiCheatHint, Area, AutomaticReport, Binary, ChainStatus,
        CollectionIssue, DiscoveryEnvelope, DiscoveryReport, DistroFamily, Execution, GameSummary,
        Gap, Gpu, GpuName, GpuNameSource, HostCapabilities, InstallationKind, Instance,
        IntegrationPolicy, LaunchPlatform, Launcher, RunnerAppDefaults, RunnerCapabilities,
        RunnerSelection, RuntimeSelection, SteamRuntime, Wrapper,
        graphics_config::{self},
        pacing::Selection,
        vulkan_probe::{VulkanDevice, VulkanDriverId, VulkanExtension},
    },
    guard::{GuardReason, GuardState},
    inspection::{
        Architecture, EvidenceKind, FileReport, FixedVersion, Library, PeEvidence, PeFormat,
        Unknown,
    },
    model::{
        AnalysisStatus, ComponentFamily, FrameGeneration, GameId, GpuVendor, GraphicsApi,
        SchemaVersion, SettingValue, Tool,
    },
    snapshots::Store,
    storage::Registry,
    versions::VersionLabel,
};
use std::{
    cell::Cell,
    collections::BTreeSet,
    sync::{OnceLock, mpsc},
};

static GTK_DISPATCH: OnceLock<mpsc::Sender<Box<dyn FnOnce() + Send>>> = OnceLock::new();

pub(super) fn on_gtk_thread<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> R {
    let sender = GTK_DISPATCH.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Box<dyn FnOnce() + Send>>();
        std::thread::Builder::new()
            .name("desktop-gtk-test".into())
            .spawn(move || {
                adw::init().expect("GTK display required");
                let style = gtk::CssProvider::new();
                style.load_from_string(include_str!("style.css"));
                gtk::style_context_add_provider_for_display(
                    &gtk::gdk::Display::default().expect("initialized display"),
                    &style,
                    gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
                );
                while let Ok(job) = rx.recv() {
                    job();
                }
            })
            .expect("GTK test thread");
        tx
    });
    let (done_tx, done_rx) = mpsc::sync_channel(1);
    sender
        .send(Box::new(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
            let _ = done_tx.send(result);
        }))
        .expect("GTK test thread alive");
    match done_rx.recv().expect("GTK test thread response") {
        Ok(value) => value,
        Err(payload) => std::panic::resume_unwind(payload),
    }
}

pub(in crate::desktop) fn settle() {
    let until_time = Instant::now() + Duration::from_millis(180);
    while Instant::now() < until_time {
        while glib::MainContext::default().iteration(false) {}
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub(in crate::desktop) fn until(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ready() {
        assert!(Instant::now() < deadline, "GTK state did not settle");
        while glib::MainContext::default().iteration(false) {}
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub(in crate::desktop) fn descendants(root: &impl IsA<gtk::Widget>) -> Vec<gtk::Widget> {
    let mut result = Vec::new();
    let mut child = root.as_ref().first_child();
    while let Some(widget) = child {
        result.extend(descendants(&widget));
        child = widget.next_sibling();
        result.push(widget);
    }
    result
}

pub(in crate::desktop) fn all_labels(root: &impl IsA<gtk::Widget>) -> Vec<String> {
    descendants(root)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|l| l.text().to_string())
        .collect()
}

pub(in crate::desktop) fn button_by_label(
    root: &impl IsA<gtk::Widget>,
    caption: &str,
) -> gtk::Button {
    descendants(root)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.label().as_deref() == Some(caption) && b.is_visible())
        .unwrap_or_else(|| panic!("Missing visible button {caption:?}"))
}

pub(in crate::desktop) fn read_clipboard_text(widget: &impl IsA<gtk::Widget>) -> Option<String> {
    let slot: Rc<RefCell<Option<Option<String>>>> = Rc::new(RefCell::new(None));
    let out = slot.clone();
    let clipboard = widget.clipboard();
    glib::spawn_future_local(async move {
        let text = clipboard
            .read_text_future()
            .await
            .ok()
            .flatten()
            .map(|s| s.to_string());
        out.replace(Some(text));
    });
    until(|| slot.borrow().is_some());
    slot.borrow_mut().take().flatten()
}

pub(in crate::desktop) fn resize_and_settle(
    window: &impl IsA<gtk::Window>,
    width: i32,
    height: i32,
) {
    let win = window.as_ref();
    win.set_default_size(width, height);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !(win.is_mapped()
        && win.default_size() == (width, height)
        && (win.width() - width).abs() <= 20
        && (win.height() - height).abs() <= 20)
    {
        assert!(
            Instant::now() < deadline,
            "GTK window did not resize to {width}x{height}; mapped={} default={:?} actual={}x{}",
            win.is_mapped(),
            win.default_size(),
            win.width(),
            win.height()
        );
        while glib::MainContext::default().iteration(false) {}
        std::thread::sleep(Duration::from_millis(5));
    }
    settle();
}

pub(in crate::desktop) fn screenshot(window: &impl IsA<gtk::Window>, name: &str) {
    let Some(directory) = std::env::var_os("GSA_TEST_SCREENSHOT_DIR") else {
        return;
    };
    let win = window.as_ref();
    until(|| win.is_mapped() && win.width() > 0 && win.height() > 0);
    settle();
    let widget = win.upcast_ref::<gtk::Widget>();
    let native = win.upcast_ref::<gtk::Native>();
    let paintable = gtk::WidgetPaintable::new(Some(widget));
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(&snapshot, f64::from(win.width()), f64::from(win.height()));
    let node = snapshot.to_node().expect("rendered window");
    let texture = native
        .renderer()
        .expect("window renderer")
        .render_texture(&node, None);
    texture
        .save_to_png(std::path::Path::new(&directory).join(name))
        .unwrap();
}

pub(in crate::desktop) fn scroll_to_widget(
    scroll: &gtk::ScrolledWindow,
    target: &impl IsA<gtk::Widget>,
    top_padding: f64,
) {
    let Some(content) = scroll.child().and_then(|w| {
        w.clone()
            .downcast::<gtk::Viewport>()
            .ok()
            .and_then(|v| v.child())
            .or(Some(w))
    }) else {
        return;
    };
    let Some(bounds) = target.as_ref().compute_bounds(&content) else {
        return;
    };
    let adj = scroll.vadjustment();
    let max = (adj.upper() - adj.page_size()).max(0.0);
    let y = (f64::from(bounds.y()) - top_padding).clamp(0.0, max);
    adj.set_value(y);
    settle();
}

pub(in crate::desktop) fn capture_scene_variants_at(
    window: &impl IsA<gtk::Window>,
    scene: &str,
    prepare_size: impl Fn(),
    check_bounds: impl Fn(),
) {
    let win = window.as_ref();
    let manager = adw::StyleManager::default();
    for (width, height, size_label) in [(1280, 900, "1280x900"), (390, 800, "390x800")] {
        resize_and_settle(win, width, height);
        prepare_size();
        for (scheme, theme_label) in [
            (adw::ColorScheme::ForceLight, "light"),
            (adw::ColorScheme::ForceDark, "dark"),
        ] {
            manager.set_color_scheme(scheme);
            settle();
            assert!((win.width() - width).abs() <= 20);
            check_bounds();
            screenshot(
                win,
                &format!("scene-{scene}-{size_label}-{theme_label}.png"),
            );
        }
    }
    manager.set_color_scheme(adw::ColorScheme::Default);
    settle();
}

pub(in crate::desktop) fn capture_scene_variants(
    window: &impl IsA<gtk::Window>,
    scene: &str,
    check_bounds: impl Fn(),
) {
    capture_scene_variants_at(window, scene, || {}, check_bounds);
}

pub(in crate::desktop) fn rich_steam_report() -> AutomaticReport {
    let mut report = crate::collection::low_latency::tests::space_marine_with_frame_generation();
    report.game = GameSummary {
        key: "steam-native-2183900-0123456789ab".into(),
        title: "Space Marine 2".into(),
        instance: "steam-native".into(),
        build: Some("18004210".into()),
    };
    report.integration = Instance {
        id: "steam-native".into(),
        launcher: Launcher::Steam,
        installation: InstallationKind::Native,
        policy: IntegrationPolicy::Enabled,
        detected: true,
        format: "steam-vdf".into(),
    };
    report.launch_chain.status = ChainStatus::Supported;
    report.launch_chain.wrappers = vec![Wrapper::Gamemode];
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
    report.binaries.extend([
        Binary {
            area: Area::Game,
            role: "executable".into(),
            result: FileReport {
                slot: 10,
                identity: None,
                sha256: None,
                evidence: Some(PeEvidence {
                    format: PeFormat::Pe32Plus,
                    architecture: Architecture::X86_64,
                    kind: EvidenceKind::Included,
                    import_count: 4,
                    export_count: 0,
                    imported_libraries: [
                        Library::D3d12,
                        Library::Dxgi,
                        Library::Nvapi,
                        Library::Nvngx,
                    ]
                    .into_iter()
                    .collect(),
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
                slot: 11,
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
        Binary {
            area: Area::Game,
            role: "fsr_component".into(),
            result: FileReport {
                slot: 12,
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
                        file: [3, 1, 2, 0],
                        product: [3, 1, 2, 0],
                    }),
                    configured_use: Unknown::Unknown,
                    runtime_use: Unknown::Unknown,
                    component_identity: Unknown::Unknown,
                }),
                issue: None,
            },
        },
        Binary {
            area: Area::Game,
            role: "xess_component".into(),
            result: FileReport {
                slot: 13,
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
                        file: [1, 3, 1, 0],
                        product: [1, 3, 1, 0],
                    }),
                    configured_use: Unknown::Unknown,
                    runtime_use: Unknown::Unknown,
                    component_identity: Unknown::Unknown,
                }),
                issue: None,
            },
        },
    ]);
    report.runner_selection = Some(RunnerSelection {
        name: "cachyos-10.0-slr".into(),
        source: "steam.global_mapping".into(),
        installation_found: true,
    });
    report.facts.runner.family = ComponentFamily::CachyosProton;
    report.facts.runner.version = VersionLabel::new("10.0.20260101-slr").unwrap();
    report.observations.push(crate::collection::Observation {
        source: "steam.launch_options".into(),
        method: crate::collection::Method::Configuration,
        kind: crate::model::FactKind::Configured,
        sha256: Some("0".repeat(64)),
    });
    report.runner_capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec![
            "PROTON_USE_NTSYNC".into(),
            "PROTON_DLSS_UPGRADE".into(),
            "PROTON_DXVK_D3D8".into(),
            "PROTON_ENABLE_WAYLAND".into(),
            "PROTON_LOG".into(),
        ],
    });
    report.runner_app_defaults = Some(RunnerAppDefaults {
        source: "runner.protonfixes".into(),
        vkd3d_config_tokens: vec!["descriptor_heap".into()],
    });
    report.system.kernel = Some("6.14.2-cachyos".into());
    report.system.session = Some("wayland".into());
    report.system.host_capabilities = Some(HostCapabilities {
        distro: Some(DistroFamily::Cachyos),
        ntsync_device: true,
        sched_ext_active: true,
        pipewire_present: true,
        game_performance_installed: true,
        gamemoderun_installed: true,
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
            VulkanExtension::ExtDescriptorBuffer,
            VulkanExtension::NvLowLatency2,
        ],
    }];
    // Add proactive triggers (High anti-cheat OptiScaler, Medium shader cache/debug, Low alias)
    // alongside Space Marine 2 frame-gen low-latency rule.
    crate::collection::proton_config::record(
        &mut report.proton_configuration,
        "PROTON_USE_OPTISCALER",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );
    crate::collection::proton_config::record(
        &mut report.proton_configuration,
        "PROTON_USE_NTSYNC",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );
    crate::collection::proton_config::record(
        &mut report.proton_configuration,
        "PROTON_PREFER_SDL",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );
    crate::collection::proton_config::record(
        &mut report.proton_configuration,
        "PROTON_USE_SDL",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );
    graphics_config::record(
        &mut report.graphics_configuration,
        "MESA_SHADER_CACHE_DISABLE",
        "true",
        "steam.launch_options",
        Selection::Configured,
    );
    graphics_config::record(
        &mut report.graphics_configuration,
        "DXVK_HUD",
        "fps",
        "steam.launch_options",
        Selection::Configured,
    );
    report.configured_tools.insert(
        "goverlay.fgmod.export.PROTON_ENABLE_NVAPI".into(),
        SettingValue::Integer(1),
    );
    report.advice = Some(crate::advice::assess(&report, false).unwrap());
    report
}

fn multi_launcher_discovery() -> DiscoveryReport {
    DiscoveryReport {
        schema_version: SchemaVersion::V1,
        envelope: DiscoveryEnvelope::Discovery,
        tool: Tool::Gamesetupadvisor,
        tool_version: "synthetic".into(),
        games: vec![
            GameSummary {
                key: "steam-native-2183900-0123456789ab".into(),
                title: "Space Marine 2".into(),
                instance: "steam-native".into(),
                build: Some("18004210".into()),
            },
            GameSummary {
                key: "lutris-native-0123456789ab".into(),
                title: "Cyberpunk 2077".into(),
                instance: "lutris-native".into(),
                build: None,
            },
            GameSummary {
                key: "heroic-native-0123456789ab".into(),
                title: "Alan Wake 2".into(),
                instance: "heroic-native".into(),
                build: None,
            },
            GameSummary {
                key: "faugus-native-0123456789ab".into(),
                title: "Expedition 33".into(),
                instance: "faugus-native".into(),
                build: None,
            },
            GameSummary {
                key: "manual-0123456789ab".into(),
                title: "retro-quest (default)".into(),
                instance: "manual".into(),
                build: None,
            },
        ],
        instances: vec![
            Instance {
                id: "steam-native".into(),
                launcher: Launcher::Steam,
                installation: InstallationKind::Native,
                policy: IntegrationPolicy::Enabled,
                detected: true,
                format: "steam-vdf".into(),
            },
            Instance {
                id: "lutris-native".into(),
                launcher: Launcher::Lutris,
                installation: InstallationKind::Native,
                policy: IntegrationPolicy::Enabled,
                detected: true,
                format: "lutris-sqlite".into(),
            },
            Instance {
                id: "heroic-native".into(),
                launcher: Launcher::Heroic,
                installation: InstallationKind::Native,
                policy: IntegrationPolicy::Enabled,
                detected: true,
                format: "heroic-json".into(),
            },
            Instance {
                id: "faugus-native".into(),
                launcher: Launcher::Faugus,
                installation: InstallationKind::Native,
                policy: IntegrationPolicy::Enabled,
                detected: true,
                format: "faugus-ini".into(),
            },
            Instance {
                id: "manual".into(),
                launcher: Launcher::Manual,
                installation: InstallationKind::Manual,
                policy: IntegrationPolicy::Enabled,
                detected: true,
                format: "registration-v1".into(),
            },
        ],
        support_tools: vec![GameSummary {
            key: "steam-native-228980-0123456789ab".into(),
            title: "Steamworks Common Redistributables".into(),
            instance: "steam-native".into(),
            build: None,
        }],
        coverage: vec![Gap {
            area: Area::System,
            source: "runtime_display".into(),
            issue: CollectionIssue::NotCollected,
        }],
    }
}

#[test]
fn announcements_follow_the_attempt_owner_and_include_recovery() {
    let capture = crate::workspace::tests::capture();
    let installation = InstallationView::from_summary(&capture.game, &capture.integration).unwrap();
    let key = installation.key.clone();
    let mut session = WorkspaceSession::default();
    session.intent(SessionIntent::Refresh).unwrap();
    assert!(session.apply(JobEvent::Discovered {
        token: AttemptToken(1),
        result: Ok(DiscoveryView {
            installations: vec![installation],
            gaps: vec![],
            integrations: vec![],
            excluded_support_tools: 0,
            withheld_installations: 0,
        }),
    }));
    session.intent(SessionIntent::Activate(key));
    let request = session.intent(SessionIntent::Assess).unwrap();
    session.intent(SessionIntent::Library);
    assert_eq!(
        attempt_view::operation_announcement(&session, &request).as_deref(),
        Some("Starting assessment for Synthetic Observatory Ω."),
    );
    session.tick(Instant::now() + Duration::from_secs(2));
    session.fail_active(ServiceError::Failed);
    let failed = attempt_view::operation_announcement(&session, &request).unwrap();
    assert!(failed.starts_with("Synthetic Observatory Ω. Assessment failed. "));
    assert!(failed.contains("Retry"));
    assert!(!failed.contains("Elapsed"));
    let retry = session.intent(SessionIntent::Retry).unwrap();
    assert!(attempt_view::operation_announcement(&session, &request).is_none());
    assert!(attempt_view::operation_announcement(&session, &retry).is_some());
}

#[test]
fn interrupted_assessment_copy_keeps_the_failure_detail_and_recovery() {
    use crate::{guard::*, model::AnalysisStatus};
    use std::{sync::Arc, time::SystemTime};

    let detail = InsightDetail {
        stage: InsightStage::CommandLine,
        issue: InsightIssue::EmptyCommandLine,
        os_error: None,
        process_state: Some(InsightState::Running),
        process_flags: Some(0x40000c),
        process_threads: Some(2),
    };
    let schema = serde_json::from_str(include_str!("../../schemas/automatic-v2.json")).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    // Older captures lack a diagnostic; other stop reasons must not inherit it.
    for (reason, diagnostic) in [
        (GuardReason::MissingInsight, Some(detail)),
        (GuardReason::MissingInsight, None),
        (GuardReason::MonitorStale, Some(detail)),
    ] {
        let mut capture = crate::collection::low_latency::tests::example();
        capture.status = AnalysisStatus::Aborted;
        capture.guard.state = GuardState::Aborted;
        capture.guard.reason = Some(reason);
        capture.guard.insight = diagnostic;
        let json = serde_json::to_value(&capture).unwrap();
        validator.validate(&json).unwrap();
        let report = ReportView::project(capture, AttemptToken(17)).unwrap();
        assert!(!report.finalizable());
        let recovery = report.recovery.unwrap();
        let expected_detail = reason == GuardReason::MissingInsight && diagnostic.is_some();
        let setting = report
            .settings
            .iter()
            .find(|setting| {
                setting
                    .control
                    .as_ref()
                    .is_some_and(|control| control.name == "PROTON_VKD3D_LOWLATENCY")
            })
            .expect("retained low-latency setting");
        let text = setting.details(false).facts.join("\n\n");
        assert!(text.contains(recovery));
        assert_eq!(text.contains(&detail.text()), expected_detail);
        assert!(!text.contains("Request recognized"));
        let attempt = Arc::new(AttemptRecord {
            token: report.token,
            number: 17,
            owner_key: report.installation.key.clone(),
            installation: report.installation.clone(),
            started_wall: SystemTime::UNIX_EPOCH,
            started_monotonic: Instant::now(),
            stage: None,
            duration: Some(Duration::ZERO),
            elapsed: "Elapsed 00:00".into(),
            outcome: Some(AttemptOutcome::Returned(Arc::new(report))),
        });
        let mut session = InstallationSession::default();
        session.viewed_result = Some(ViewedResult::AttemptEvidence(attempt));
        let text = attempt_view::summary_text(Some(&session));
        assert!(text.starts_with("Evidence from interrupted attempt — Attempt 17"));
        assert!(text.contains(recovery));
        assert_eq!(text.contains(&detail.text()), expected_detail);
        assert!(text.contains("Advice from this attempt is withheld"));
        assert!(!text.contains("Check that the application can inspect"));
    }
}

#[test]
fn attempt_summary_text_covers_ready_new_evidence_failure_and_previous_result() {
    use std::{sync::Arc, time::SystemTime};

    // 1. None -> Ready to assess
    let ready = attempt_view::summary_text(None);
    assert!(ready.starts_with("Ready to assess\n"));
    assert!(ready.contains("Choose Assess to begin."));

    let finalized_report =
        Arc::new(ReportView::project(rich_steam_report(), AttemptToken(1)).unwrap());
    let attempt_1 = Arc::new(AttemptRecord {
        token: AttemptToken(1),
        number: 1,
        owner_key: finalized_report.installation.key.clone(),
        installation: finalized_report.installation.clone(),
        started_wall: SystemTime::UNIX_EPOCH,
        started_monotonic: Instant::now(),
        stage: None,
        duration: Some(Duration::from_secs(1)),
        elapsed: "Elapsed 00:01".into(),
        outcome: Some(AttemptOutcome::Returned(finalized_report)),
    });

    // 2. can_view_new()
    let mut session_new = InstallationSession::default();
    session_new.latest_attempt = Some((*attempt_1).clone());
    session_new.last_finalized = Some(attempt_1.clone());
    assert_eq!(
        attempt_view::summary_text(Some(&session_new)),
        "A new result is available. Choose View new result to read its evidence and limits."
    );

    // 3. can_view_evidence()
    let mut aborted = rich_steam_report();
    aborted.status = AnalysisStatus::Aborted;
    aborted.guard.state = GuardState::Aborted;
    aborted.guard.reason = Some(GuardReason::MonitorStale);
    let aborted_report = Arc::new(ReportView::project(aborted, AttemptToken(2)).unwrap());
    let attempt_2_ev = AttemptRecord {
        token: AttemptToken(2),
        number: 2,
        owner_key: aborted_report.installation.key.clone(),
        installation: aborted_report.installation.clone(),
        started_wall: SystemTime::UNIX_EPOCH,
        started_monotonic: Instant::now(),
        stage: None,
        duration: Some(Duration::from_secs(1)),
        elapsed: "Elapsed 00:01".into(),
        outcome: Some(AttemptOutcome::Returned(aborted_report)),
    };
    let mut session_ev = InstallationSession::default();
    session_ev.latest_attempt = Some(attempt_2_ev);
    assert_eq!(
        attempt_view::summary_text(Some(&session_ev)),
        "Choose View attempt evidence to read the safely retained evidence from this attempt. Advice from this attempt is withheld."
    );

    // 4. ServiceFailure without can_view_previous()
    let failed_attempt = AttemptRecord {
        token: AttemptToken(3),
        number: 3,
        owner_key: attempt_1.owner_key.clone(),
        installation: attempt_1.installation.clone(),
        started_wall: SystemTime::UNIX_EPOCH,
        started_monotonic: Instant::now(),
        stage: None,
        duration: Some(Duration::from_secs(1)),
        elapsed: "Elapsed 00:01".into(),
        outcome: Some(AttemptOutcome::ServiceFailure(ServiceError::Failed)),
    };
    let mut session_fail_no_prev = InstallationSession::default();
    session_fail_no_prev.latest_attempt = Some(failed_attempt.clone());
    assert_eq!(
        attempt_view::summary_text(Some(&session_fail_no_prev)),
        "No report available for this attempt"
    );

    // 5. ServiceFailure with can_view_previous()
    let mut session_fail_with_prev = InstallationSession::default();
    session_fail_with_prev.latest_attempt = Some(failed_attempt.clone());
    session_fail_with_prev.last_finalized = Some(attempt_1.clone());
    assert_eq!(
        attempt_view::summary_text(Some(&session_fail_with_prev)),
        "No report available for this attempt\nYour previous result is still available."
    );

    // 6. Previous result — Attempt N
    let mut session_prev = InstallationSession::default();
    session_prev.latest_attempt = Some(failed_attempt);
    session_prev.last_finalized = Some(attempt_1.clone());
    session_prev.viewed_result = Some(ViewedResult::Finalized(attempt_1));
    let prev_text = attempt_view::summary_text(Some(&session_prev));
    assert!(prev_text.starts_with("Previous result — Attempt 1\n"));
    assert!(prev_text.contains("not the result of the latest attempt"));
}

// Called by the opt-in widget test on its GTK thread. A controlled backend keeps
// discovery active without relying on thousands of files slowing down a build.
pub(super) fn discovery_confirmation_keeps_the_operation() {
    struct Controlled {
        started: mpsc::SyncSender<()>,
        release: mpsc::Receiver<()>,
    }
    impl Backend for Controlled {
        fn discover(
            &mut self,
            observer: &mut AnalysisObserver<'_>,
        ) -> Result<DiscoveryReport, ServiceError> {
            observer(AnalysisStage::DiscoveringGames);
            self.started.send(()).unwrap();
            self.release.recv_timeout(Duration::from_secs(15)).unwrap();
            Err(ServiceError::Failed)
        }

        fn assess(
            &mut self,
            _: &str,
            _: &mut AnalysisObserver<'_>,
        ) -> Result<AutomaticReport, ServiceError> {
            panic!("Discovery dismissal must not start an assessment")
        }
    }
    let temp = tempfile::tempdir().unwrap();
    let history = history::Service::with_store(Store::testing(
        temp.path().join("data"),
        temp.path().join("state"),
    ))
    .unwrap();
    let (started, entered) = mpsc::sync_channel(1);
    let (release, blocked) = mpsc::sync_channel(1);
    let service = WorkspaceService::with_backend(Controlled {
        started,
        release: blocked,
    })
    .unwrap();
    let app = adw::Application::builder()
        .application_id("io.github.p1tcode.GameSetupAdvisor.Test")
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(None::<&gtk::gio::Cancellable>).unwrap();
    let controller = DesktopController::with_test_services(
        &app,
        "Synthetic GTK test",
        false,
        Some(service),
        Some(history),
    );
    entered.recv_timeout(Duration::from_secs(5)).unwrap();
    until(|| controller.window.is_mapped());
    let operation = controller.session.borrow().active().cloned();
    assert!(matches!(operation, Some(JobRequest::Discover { .. })));

    for default_activation in [true, false] {
        controller.library.root.grab_focus();
        let previous_focus = gtk::prelude::GtkWindowExt::focus(&controller.window);
        assert!(previous_focus.is_some());
        assert_eq!(controller.request_close(), glib::Propagation::Stop);
        let dialog = controller.quit_dialog.borrow().as_ref().unwrap().clone();
        assert_eq!(controller.request_close(), glib::Propagation::Stop);
        assert_eq!(controller.quit_dialog.borrow().as_ref(), Some(&dialog));
        until(|| dialog.is_mapped());
        assert_eq!(dialog.heading().as_deref(), Some("Quit during discovery?"));
        assert_eq!(dialog.default_response().as_deref(), Some("keep"));
        assert_eq!(dialog.close_response(), "keep");
        assert_eq!(dialog.focus(), dialog.default_widget());
        if default_activation {
            let button = dialog
                .default_widget()
                .unwrap()
                .downcast::<gtk::Button>()
                .unwrap();
            assert_eq!(button.label().as_deref(), Some("Keep discovering"));
            button.emit_clicked();
        } else {
            // Native dialog dismissal uses the same safe response as Escape.
            assert!(dialog.close());
        }
        until(|| controller.quit_dialog.borrow().is_none());
        assert!(controller.window.is_visible());
        assert_eq!(controller.session.borrow().active(), operation.as_ref());
        assert_eq!(
            gtk::prelude::GtkWindowExt::focus(&controller.window),
            previous_focus
        );
        assert!(
            entered.try_recv().is_err(),
            "Keep must not restart discovery"
        );
    }

    release.send(()).unwrap();
    until(|| !controller.session.borrow().busy());
    assert_eq!(
        controller.session.borrow().heading(),
        "Could not load the game library"
    );
    assert!(
        controller.refresh.is_sensitive(),
        "Discovery failure must allow explicit retry"
    );
    controller.remove_source();
    controller.history.finish();
    controller.window.close();
    until(|| !controller.window.is_visible());
    assert!(
        controller.quit_dialog.borrow().is_none(),
        "Idle close needs no confirmation"
    );
    assert!(controller.service.take().unwrap().finish_idle().is_ok());
}

#[derive(Clone, Copy)]
struct TabExpectations {
    compact_bar: bool,
    inspect_toggle: bool,
    inspect_ui: bool,
    settings_controls: bool,
    attempt_controls: bool,
    min_distinct: usize,
}

fn assert_tab_traversal(controller: &DesktopController, context: &str, expect: TabExpectations) {
    let banners_scroll = descendants(&controller.workspace_page)
        .into_iter()
        .find(|w| w.widget_name() == "workspace-banners-scroll")
        .expect("workspace-banners-scroll");
    assert!(
        !banners_scroll.is_focusable(),
        "{context}: banners_scroll must remain non-focusable"
    );
    let compact_bar = controller
        .compact_assess
        .parent()
        .expect("compact_bar parent");
    let detail_pane = descendants(&controller.settings.root)
        .into_iter()
        .find(|w| w.has_css_class("gsa-detail-pane"));

    for direction in [
        gtk::DirectionType::TabForward,
        gtk::DirectionType::TabBackward,
    ] {
        assert!(
            controller.back.grab_focus(),
            "{context} ({direction:?}): failed to grab initial focus on back button"
        );
        settle();

        let mut distinct: Vec<gtk::Widget> = Vec::new();
        let mut visited_back = false;
        let mut visited_more = false;
        let mut visited_inspect_btn = false;
        let mut visited_compact_bar = false;
        let mut visited_attempt = false;
        let mut visited_attempt_details = false;
        let mut visited_settings = false;
        let mut visited_back_to_advice = false;

        for step in 0..96 {
            controller
                .window
                .emit_by_name::<()>("move-focus", &[&direction]);
            while glib::MainContext::default().iteration(false) {}

            let focused =
                gtk::prelude::GtkWindowExt::focus(&controller.window).unwrap_or_else(|| {
                    panic!("{context} ({direction:?}) step {step}: window.focus() dropped to None")
                });

            assert!(
                focused.is_visible() && focused.is_sensitive(),
                "{context} ({direction:?}) step {step}: focused hidden/insensitive widget {:?}",
                focused.widget_name()
            );
            assert_ne!(
                focused, banners_scroll,
                "{context} ({direction:?}) step {step}: trapped on banners_scroll"
            );
            if !banners_scroll.is_visible() {
                assert!(
                    !focused.is_ancestor(&banners_scroll),
                    "{context} ({direction:?}) step {step}: hidden banners_scroll descendant received focus"
                );
            }
            if !expect.compact_bar {
                assert!(
                    !focused.is_ancestor(&compact_bar) && focused != compact_bar,
                    "{context} ({direction:?}) step {step}: hidden compact_bar received focus"
                );
            }
            if let Some(dp) = &detail_pane
                && !dp.is_visible()
            {
                assert!(
                    !focused.is_ancestor(dp) && focused != *dp,
                    "{context} ({direction:?}) step {step}: hidden detail_pane received focus"
                );
            }

            if !distinct.contains(&focused) {
                distinct.push(focused.clone());
            }
            if focused == *controller.back.upcast_ref::<gtk::Widget>() {
                visited_back = true;
            }
            if focused == *controller.more_menu.upcast_ref::<gtk::Widget>()
                || focused.is_ancestor(&controller.more_menu)
            {
                visited_more = true;
            }
            if (!expect.compact_bar && focused == *controller.inspect.upcast_ref::<gtk::Widget>())
                || (expect.compact_bar
                    && focused.is_ancestor(&compact_bar)
                    && focused.downcast_ref::<gtk::ToggleButton>().is_some())
            {
                visited_inspect_btn = true;
            }
            if focused.is_ancestor(&compact_bar) {
                visited_compact_bar = true;
            }
            if focused.is_ancestor(&controller.attempt.root) {
                visited_attempt = true;
            }
            if focused.widget_name() == "attempt-details" {
                visited_attempt_details = true;
            }
            if focused.is_ancestor(&controller.settings.root) {
                visited_settings = true;
            }
            if focused.widget_name() == "back-to-advice" {
                visited_back_to_advice = true;
            }
        }

        assert!(
            visited_back && visited_more,
            "{context} ({direction:?}): focus did not wrap through workspace_header (visited_back={visited_back}, visited_more={visited_more}, distinct={})",
            distinct.len()
        );
        assert_eq!(
            visited_inspect_btn, expect.inspect_toggle,
            "{context} ({direction:?}): Inspect toggle reachability mismatch"
        );
        assert_eq!(
            visited_compact_bar, expect.compact_bar,
            "{context} ({direction:?}): compact_bar reachability mismatch"
        );
        assert_eq!(
            visited_attempt, expect.attempt_controls,
            "{context} ({direction:?}): attempt.root controls reachability mismatch"
        );
        let details_shown = descendants(&controller.attempt.root)
            .into_iter()
            .any(|w| w.widget_name() == "attempt-details" && w.is_visible());
        if expect.attempt_controls && details_shown {
            assert!(
                visited_attempt_details,
                "{context} ({direction:?}): status strip Details button never reached"
            );
        }
        if expect.inspect_ui {
            assert!(
                visited_back_to_advice,
                "{context} ({direction:?}): Back to Advice never reached in Inspect"
            );
        }
        if expect.settings_controls {
            assert!(
                visited_settings,
                "{context} ({direction:?}): settings.root controls never reached"
            );
        }
        assert!(
            distinct.len() >= expect.min_distinct,
            "{context} ({direction:?}): expected >= {} distinct focus stops, got {}",
            expect.min_distinct,
            distinct.len()
        );
    }
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn desktop_controller_navigation_breakpoints_and_screenshots() {
    on_gtk_thread(|| {
        struct ScriptedBackend {
            discovery_calls: usize,
            assess_calls: usize,
            block_assess: Option<mpsc::Sender<()>>,
            release_assess: Option<mpsc::Receiver<()>>,
        }
        impl Backend for ScriptedBackend {
            fn discover(
                &mut self,
                observer: &mut AnalysisObserver<'_>,
            ) -> Result<DiscoveryReport, ServiceError> {
                observer(AnalysisStage::DiscoveringGames);
                self.discovery_calls += 1;
                let mut report = multi_launcher_discovery();
                if self.discovery_calls >= 2 {
                    // Omit Steam game on second refresh to trigger availability banner.
                    report
                        .games
                        .retain(|g| g.key != "steam-native-2183900-0123456789ab");
                }
                Ok(report)
            }

            fn assess(
                &mut self,
                key: &str,
                observer: &mut AnalysisObserver<'_>,
            ) -> Result<AutomaticReport, ServiceError> {
                observer(AnalysisStage::CheckingGame);
                self.assess_calls += 1;
                if self.assess_calls == 3 {
                    if let Some(tx) = self.block_assess.take() {
                        let _ = tx.send(());
                    }
                    if let Some(rx) = self.release_assess.take() {
                        let _ = rx.recv_timeout(Duration::from_secs(10));
                    }
                    return Err(ServiceError::Failed);
                }
                let mut report = rich_steam_report();
                if self.assess_calls >= 4 {
                    assert_eq!(key, "lutris-native-0123456789ab");
                    report.game = GameSummary {
                        key: "lutris-native-0123456789ab".into(),
                        title: "Cyberpunk 2077".into(),
                        instance: "lutris-native".into(),
                        build: None,
                    };
                    report.integration = Instance {
                        id: "lutris-native".into(),
                        launcher: Launcher::Lutris,
                        installation: InstallationKind::Native,
                        policy: IntegrationPolicy::Enabled,
                        detected: true,
                        format: "lutris-sqlite".into(),
                    };
                    report.status = AnalysisStatus::Aborted;
                    report.guard.state = GuardState::Aborted;
                    report.guard.reason = Some(GuardReason::HostVisibility);
                    return Ok(report);
                }
                report.status = AnalysisStatus::Completed;
                report.guard.state = GuardState::Completed;
                report.guard.reason = None;
                if self.assess_calls == 2 {
                    // Simulate recheck verification changing PROTON_VKD3D_LOWLATENCY=0
                    if let Some(entry) = report
                        .facts
                        .environment
                        .get_mut(&crate::model::EnvironmentKey::Vkd3dLowLatency)
                    {
                        entry.value = Some(SettingValue::Boolean(false));
                    }
                    report.configured_tools.insert(
                        "goverlay.fgmod.export.PROTON_ENABLE_NVAPI".into(),
                        SettingValue::Integer(1),
                    );
                    report.advice = Some(crate::advice::assess(&report, false).unwrap());
                }
                assert_eq!(key, "steam-native-2183900-0123456789ab");
                Ok(report)
            }
        }

        let temp = tempfile::tempdir().unwrap();
        let history = history::Service::with_store(Store::testing(
            temp.path().join("data"),
            temp.path().join("state"),
        ))
        .unwrap();
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let service = WorkspaceService::with_backend(ScriptedBackend {
            discovery_calls: 0,
            assess_calls: 0,
            block_assess: Some(entered_tx),
            release_assess: Some(release_rx),
        })
        .unwrap();

        let app = adw::Application::builder()
            .application_id("io.github.p1tcode.GameSetupAdvisor.ShellTest")
            .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(None::<&gtk::gio::Cancellable>).unwrap();
        let controller = DesktopController::with_test_services(
            &app,
            "Display backend: X11",
            false,
            Some(service),
            Some(history),
        );

        until(|| {
            controller.window.is_mapped()
                && !controller.session.borrow().busy()
                && controller.session.borrow().discovery().is_some()
        });
        settle();

        // 1. Library view & Scene 1 screenshots (1280x900 & 390x800, Light & Dark)
        assert_eq!(
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref(),
            Some("library")
        );
        let lib_labels = all_labels(&controller.library.root);
        assert!(lib_labels.iter().any(|l| l == "Space Marine 2"));
        assert!(lib_labels.iter().any(|l| l == "Cyberpunk 2077"));
        assert!(lib_labels.iter().any(|l| l == "Alan Wake 2"));
        assert!(lib_labels.iter().any(|l| l == "Expedition 33"));

        capture_scene_variants(&controller.window, "library", || {
            assert!(controller.library.root.width() <= controller.window.width());
            let tools = controller
                .library
                .history
                .parent()
                .and_downcast::<gtk::Box>()
                .unwrap();
            assert_eq!(tools.orientation(), gtk::Orientation::Horizontal);
            let scroller = descendants(&controller.library.root)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
                .find(|s| s.min_content_height() == 80)
                .expect("library scroller with min_content_height == 80");
            assert!(scroller.is_visible());
            let changes_filter = descendants(&controller.library.root)
                .into_iter()
                .find(|w| w.widget_name() == "library-changes-filter")
                .expect("library-changes-filter");
            assert!(
                changes_filter
                    .ancestor(gtk::FlowBox::static_type())
                    .is_some()
            );
        });
        resize_and_settle(&controller.window, 360, 640);
        assert!(controller.library.root.width() <= controller.window.width());
        let assert_workspace_fits = |width: i32, height: i32| {
            resize_and_settle(&controller.window, width, height);
            let inner_w = controller.nav.width();
            let inner_h = controller.nav.height();
            assert!(
                controller.settings.root.width() <= controller.window.width(),
                "settings.root width {} > window width {} at {width}x{height}",
                controller.settings.root.width(),
                controller.window.width()
            );
            assert!(
                controller.settings.root.height() <= controller.window.height(),
                "settings.root height {} > window height {} at {width}x{height}",
                controller.settings.root.height(),
                controller.window.height()
            );
            assert!(
                controller
                    .settings
                    .root
                    .parent()
                    .and_then(|p| p.ancestor(gtk::ScrolledWindow::static_type()))
                    .is_none(),
                "Outer ScrolledWindow must never wrap settings.root at {width}x{height}"
            );
            let header = descendants(&controller.workspace_page)
                .into_iter()
                .filter_map(|w| w.downcast::<adw::HeaderBar>().ok())
                .next()
                .expect("workspace AdwHeaderBar");
            let (header_min, _) = header.preferred_size();
            assert!(
                header_min.width() <= inner_w,
                "workspace_header min width {} > inner width {inner_w} at {width}x{height}",
                header_min.width()
            );
            let toolbar = controller.workspace_page.child().unwrap();
            let (toolbar_min, _) = toolbar.preferred_size();
            assert!(
                toolbar_min.width() <= inner_w && toolbar_min.height() <= inner_h,
                "workspace toolbar min {}x{} > inner {inner_w}x{inner_h} at {width}x{height}",
                toolbar_min.width(),
                toolbar_min.height()
            );
            let (toolbar_min_for_w, _, _, _) = toolbar.measure(gtk::Orientation::Vertical, inner_w);
            assert!(
                toolbar_min_for_w <= inner_h,
                "workspace toolbar height-for-width min {toolbar_min_for_w} > inner_h {inner_h} at {width}x{height}"
            );
            let visible_about = descendants(&controller.window)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .filter(|b| {
                    b.tooltip_text().as_deref() == Some("About GameSetupAdvisor") && b.is_visible()
                })
                .count();
            assert_eq!(
                visible_about, 1,
                "Expected 1 visible About button at {width}x{height}"
            );
            if width <= 560 {
                assert!(controller.compact_assess.is_visible());
                assert!(!controller.assess.is_visible());
                assert_eq!(controller.compact_assess.label(), controller.assess.label());
                assert_eq!(
                    controller.compact_assess.is_sensitive(),
                    controller.assess.is_sensitive()
                );
            } else {
                assert!(!controller.compact_assess.is_visible());
                assert!(controller.assess.is_visible());
            }
        };

        // 2. Non-Steam Lutris selection disables Steam-only import_log while keeping Collection details available
        controller
            .library
            .render(&controller.session.borrow().clone());
        controller
            .session
            .borrow_mut()
            .intent(SessionIntent::Activate("lutris-native-0123456789ab".into()));
        let lutris_row = controller.session.borrow().selected().cloned().unwrap();
        controller.prepare(lutris_row);
        until(|| {
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref()
                == Some("workspace")
        });
        settle();
        assert_eq!(controller.workspace_title.title(), "Cyberpunk 2077");
        assert!(controller.workspace_title.subtitle().contains("Lutris"));
        assert!(controller.outcome.is_visible());
        assert!(
            all_labels(&controller.outcome)
                .join("\n")
                .contains("Ready to assess")
        );
        assert!(!controller.attempt.root.is_visible());
        assert!(!controller.import_log.is_sensitive());
        assert!(controller.history.open.is_sensitive());
        assert!(!controller.history.save.is_sensitive());
        assert!(controller.collection_details.is_sensitive());

        // Regression: 390x640 and 360x640 pre-assess ("Ready to assess" outcome visible) in Advice & Inspect
        assert_workspace_fits(390, 640);
        assert_workspace_fits(360, 640);
        let pre_banners_scroll = descendants(&controller.workspace_page)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
            .find(|s| s.widget_name() == "workspace-banners-scroll")
            .expect("workspace-banners-scroll");
        assert!(pre_banners_scroll.is_visible());
        assert!(!pre_banners_scroll.can_focus());
        for (w, h) in [(390, 800), (1280, 900)] {
            resize_and_settle(&controller.window, w, h);
            assert_tab_traversal(
                &controller,
                &format!("PreAssess-Advice@{w}x{h}"),
                TabExpectations {
                    compact_bar: w <= 560,
                    inspect_toggle: true,
                    inspect_ui: false,
                    settings_controls: false,
                    attempt_controls: false,
                    min_distinct: 6,
                },
            );
        }
        controller.inspect.set_active(true);
        settle();
        assert!(controller.settings.is_inspect_mode());
        assert_workspace_fits(390, 640);
        assert_workspace_fits(360, 640);
        assert!(pre_banners_scroll.is_visible());
        assert!(!pre_banners_scroll.can_focus());
        for (w, h) in [(390, 800), (1280, 900)] {
            resize_and_settle(&controller.window, w, h);
            assert_tab_traversal(
                &controller,
                &format!("PreAssess-Inspect@{w}x{h}"),
                TabExpectations {
                    compact_bar: w <= 560,
                    inspect_toggle: true,
                    inspect_ui: true,
                    settings_controls: true,
                    attempt_controls: false,
                    min_distinct: 9,
                },
            );
        }
        button_by_label(&controller.settings.root, "Back to Advice").emit_clicked();
        settle();
        assert!(!controller.settings.is_inspect_mode());
        assert!(!controller.inspect.is_active());
        resize_and_settle(&controller.window, 390, 800);

        // Open More -> check import_log hidden for non-Steam & open Collection details before assessing
        controller.more_menu.popup();
        settle();
        assert!(!controller.import_log.is_visible());
        controller.collection_details.emit_clicked();
        until(|| {
            descendants(&controller.window)
                .into_iter()
                .any(|w| w.widget_name() == "collection-details-dialog" && w.is_mapped())
        });
        settle();
        assert!(!controller.more_popover.is_visible());
        let details_dialog = descendants(&controller.window)
            .into_iter()
            .find(|w| w.widget_name() == "collection-details-dialog")
            .and_then(|w| w.downcast::<adw::Dialog>().ok())
            .expect("collection-details-dialog");
        assert!(
            all_labels(&details_dialog)
                .join("\n")
                .contains("Ready to assess")
        );
        button_by_label(&details_dialog, "Close").emit_clicked();
        until(|| !details_dialog.is_mapped());
        settle();

        // Back button restores library page
        controller.back.emit_clicked();
        until(|| {
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref()
                == Some("library")
        });
        settle();

        // 3. Activate Steam game -> slim headerbar + More popover -> Assess -> quiet banner + split Advice
        let steam_card = descendants(&controller.library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| {
                b.has_css_class("gsa-game-card")
                    && all_labels(b).iter().any(|t| t == "Space Marine 2")
            })
            .expect("Steam game card button");
        steam_card.emit_clicked();
        until(|| {
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref()
                == Some("workspace")
        });
        settle();
        assert_eq!(controller.workspace_page.title(), "Space Marine 2");
        assert_eq!(controller.workspace_title.title(), "Space Marine 2");
        assert!(!controller.workspace_title.subtitle().is_empty());
        assert!(controller.assess.is_sensitive());
        assert!(controller.inspect.is_sensitive());
        assert!(!controller.inspect.is_active());
        assert!(controller.more_menu.is_sensitive());
        assert!(controller.import_log.is_sensitive());
        controller.more_menu.popup();
        settle();
        assert!(controller.import_log.is_visible());
        controller.more_popover.popdown();
        settle();
        assert!(controller.import_log.is_ancestor(&controller.more_popover));
        assert!(
            controller
                .history
                .save
                .is_ancestor(&controller.more_popover)
        );
        assert!(
            controller
                .history
                .open
                .is_ancestor(&controller.more_popover)
        );
        assert!(
            controller
                .collection_details
                .is_ancestor(&controller.more_popover)
        );
        assert!(
            !descendants(&controller.workspace_page)
                .iter()
                .any(|w| w.has_css_class("gsa-workspace-header")),
            "Old gsa-workspace-header card must be removed"
        );
        assert!(
            controller
                .settings
                .root
                .parent()
                .and_then(|p| p.ancestor(gtk::ScrolledWindow::static_type()))
                .is_none(),
            "Outer workspace_scroll must not wrap settings.root"
        );

        let menu_buttons: Vec<gtk::MenuButton> = descendants(&controller.window)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::MenuButton>().ok())
            .filter(|b| b.tooltip_text().as_deref() == Some("Appearance and display"))
            .collect();
        assert_eq!(menu_buttons.len(), 2);
        assert_eq!(
            menu_buttons.iter().filter(|b| b.is_visible()).count(),
            1,
            "Only workspace appearance button should be visible"
        );

        // Trigger Assess -> wait for finalized Advice report & quiet clean success
        controller.assess.emit_clicked();
        until(|| {
            !controller.session.borrow().busy()
                && controller.rendered.borrow().is_some()
                && !controller.settings.is_inspect_mode()
        });
        settle();
        assert!(
            !controller.attempt.root.is_visible(),
            "quiet_on_clean_success must collapse attempt.root on clean Completed result"
        );
        assert!(
            !controller.outcome.is_visible(),
            "outcome must stay hidden on clean finalized report"
        );
        let banners_scroll = descendants(&controller.workspace_page)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
            .find(|s| s.widget_name() == "workspace-banners-scroll")
            .expect("workspace-banners-scroll");
        assert!(!banners_scroll.is_focusable());
        assert_eq!(
            banners_scroll.height(),
            0,
            "Empty banner scroll area must occupy 0 px on clean success"
        );
        assert!(controller.history.save.is_sensitive());
        assert_eq!(
            controller.history.save.label().as_deref(),
            Some("Save assessment")
        );

        // 4. Split Two-Pane Advice View at 1280x900: independent panes, row 0 auto-selected, Up/Down nav, Already good
        resize_and_settle(&controller.window, 1280, 900);
        let master_pane = descendants(&controller.settings.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
            .find(|w| w.has_css_class("gsa-master-pane"))
            .expect("gsa-master-pane ScrolledWindow");
        let detail_pane = descendants(&controller.settings.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
            .find(|w| w.has_css_class("gsa-detail-pane"))
            .expect("gsa-detail-pane ScrolledWindow");
        assert!(master_pane.is_visible());
        assert!(detail_pane.is_visible());
        assert_ne!(master_pane, detail_pane);
        assert_ne!(master_pane.vadjustment(), detail_pane.vadjustment());
        assert!(
            (360..=400).contains(&master_pane.width()),
            "Expected master pane width in 360..=400, got {}",
            master_pane.width()
        );
        assert!(detail_pane.width() > master_pane.width());

        let report = controller
            .session
            .borrow()
            .report("steam-native-2183900-0123456789ab")
            .expect("Steam report")
            .clone();
        let rec_ids: Vec<String> = report
            .suggested_changes()
            .map(|s| s.detail.id.clone())
            .collect();
        assert!(rec_ids.len() >= 2, "Expected >= 2 recommended items");
        assert_eq!(
            controller.settings.selected_advice_item().as_deref(),
            Some(rec_ids[0].as_str())
        );

        let rec_list = descendants(&master_pane)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ListBox>().ok())
            .next()
            .expect("Recommended changes ListBox");
        let row0 = rec_list.row_at_index(0).expect("row 0");
        assert!(row0.grab_focus());
        settle();
        rec_list.emit_move_cursor(gtk::MovementStep::DisplayLines, 1, false, false);
        settle();
        assert_eq!(
            controller.settings.selected_advice_item().as_deref(),
            Some(rec_ids[1].as_str())
        );
        let second_headline = report.suggested_changes().nth(1).unwrap().headline(false);
        assert!(
            all_labels(&detail_pane)
                .iter()
                .any(|l| l == second_headline),
            "Right Pane must update live on Down arrow navigation"
        );
        rec_list.emit_move_cursor(gtk::MovementStep::DisplayLines, -1, false, false);
        settle();
        assert_eq!(
            controller.settings.selected_advice_item().as_deref(),
            Some(rec_ids[0].as_str())
        );

        // Already good collapsed by default, expanding & selecting updates Right Pane cleanly
        let keep_exp = descendants(&master_pane)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Expander>().ok())
            .find(|e| e.widget_name() == "already-good-expander")
            .expect("already-good-expander");
        assert!(!keep_exp.is_expanded());
        keep_exp.set_expanded(true);
        settle();
        let keep_list = descendants(&keep_exp)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ListBox>().ok())
            .next()
            .expect("Keep ListBox");
        let keep_row = keep_list.row_at_index(0).expect("First Keep row");
        keep_list.select_row(Some(&keep_row));
        settle();
        assert!(all_labels(&detail_pane).iter().any(|l| l == "Keep"));
        assert!(rec_list.selected_row().is_none());

        // Restore row 0 & collapse Already good before capturing Advice scene variants
        rec_list.select_row(Some(&row0));
        keep_exp.set_expanded(false);
        settle();
        capture_scene_variants(&controller.window, "advice", || {
            assert!(controller.settings.root.width() <= controller.window.width());
        });

        // Quick Apply Steam | GOverlay mode switching, clipboard & ToastOverlay
        resize_and_settle(&controller.window, 1280, 900);
        let overlay = descendants(&controller.window)
            .into_iter()
            .find_map(|w| w.downcast::<adw::ToastOverlay>().ok())
            .expect("DesktopController ToastOverlay");
        let primary_mode = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "quick-apply-primary-mode")
            .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
            .expect("quick-apply-primary-mode");
        let goverlay_mode = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "quick-apply-goverlay-mode")
            .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
            .expect("quick-apply-goverlay-mode");
        assert!(primary_mode.is_active());

        let copy_steam = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "copy-steam-launch-options")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .expect("copy-steam-launch-options button");
        copy_steam.emit_clicked();
        until(|| {
            all_labels(&overlay)
                .iter()
                .any(|t| t == "Copied Steam launch options")
        });
        let steam_clip = read_clipboard_text(&copy_steam).unwrap_or_default();
        assert!(steam_clip.contains("%command%"), "{steam_clip}");

        goverlay_mode.set_active(true);
        settle();
        let import_goverlay = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "import-to-goverlay")
            .expect("import-to-goverlay button");
        assert!(import_goverlay.is_visible());
        let manual_gov_exp = descendants(&controller.settings.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Expander>().ok())
            .find(|e| e.label().as_deref() == Some("Manual GOverlay checklist"))
            .expect("Manual GOverlay checklist expander");
        assert!(!manual_gov_exp.is_expanded());
        manual_gov_exp.set_expanded(true);
        settle();
        let copy_goverlay = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "copy-goverlay-env")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .expect("copy-goverlay-env button");
        copy_goverlay.emit_clicked();
        until(|| {
            all_labels(&overlay)
                .iter()
                .any(|t| t == "Copied GOverlay [Env]")
        });
        let gov_clip = read_clipboard_text(&copy_goverlay).unwrap_or_default();
        assert!(
            !gov_clip.contains("%command%") && gov_clip.contains('='),
            "{gov_clip}"
        );
        until(|| {
            !all_labels(&overlay)
                .iter()
                .any(|t| t == "Copied GOverlay [Env]")
        });
        primary_mode.set_active(true);
        settle();

        // Regression: Collapsed banners (Advice) & AvailOnly (availability revealed alone) Tab traversal
        assert!(!banners_scroll.is_visible());
        assert!(!banners_scroll.can_focus());
        for (w, h) in [(390, 800), (1280, 900)] {
            resize_and_settle(&controller.window, w, h);
            assert_tab_traversal(
                &controller,
                &format!("Collapsed-Advice@{w}x{h}"),
                TabExpectations {
                    compact_bar: w <= 560,
                    inspect_toggle: true,
                    inspect_ui: false,
                    settings_controls: true,
                    attempt_controls: false,
                    min_distinct: if w <= 560 { 10 } else { 12 },
                },
            );
        }

        assert!(!controller.attempt.root.is_visible());
        assert!(!controller.outcome.is_visible());
        controller.availability.set_revealed(true);
        settle();
        assert!(banners_scroll.is_visible());
        assert!(!banners_scroll.can_focus());
        for (w, h) in [(390, 800), (1280, 900)] {
            resize_and_settle(&controller.window, w, h);
            assert_tab_traversal(
                &controller,
                &format!("AvailOnly-Advice@{w}x{h}"),
                TabExpectations {
                    compact_bar: w <= 560,
                    inspect_toggle: true,
                    inspect_ui: false,
                    settings_controls: true,
                    attempt_controls: false,
                    min_distinct: if w <= 560 { 10 } else { 12 },
                },
            );
        }
        controller.inspect.set_active(true);
        settle();
        assert!(banners_scroll.is_visible());
        assert!(!banners_scroll.can_focus());
        for (w, h) in [(390, 800), (1280, 900)] {
            resize_and_settle(&controller.window, w, h);
            assert_tab_traversal(
                &controller,
                &format!("AvailOnly-Inspect@{w}x{h}"),
                TabExpectations {
                    compact_bar: w <= 560,
                    inspect_toggle: true,
                    inspect_ui: true,
                    settings_controls: true,
                    attempt_controls: false,
                    min_distinct: 9,
                },
            );
        }
        controller.inspect.set_active(false);
        controller.availability.set_revealed(false);
        resize_and_settle(&controller.window, 1280, 900);
        assert!(!banners_scroll.is_visible());
        assert!(!banners_scroll.can_focus());
        assert_eq!(banners_scroll.height(), 0);

        // 5. More (...) popover flows: Collection details (while attempt.root collapsed), Save assessment, Saved assessments, Import Proton log
        controller.more_menu.popup();
        settle();
        controller.collection_details.emit_clicked();
        until(|| {
            descendants(&controller.window)
                .into_iter()
                .any(|w| w.widget_name() == "collection-details-dialog" && w.is_mapped())
        });
        settle();
        assert!(!controller.more_popover.is_visible());
        let details_dialog = descendants(&controller.window)
            .into_iter()
            .find(|w| w.widget_name() == "collection-details-dialog")
            .and_then(|w| w.downcast::<adw::Dialog>().ok())
            .expect("collection-details-dialog");
        let details_text = all_labels(&details_dialog).join("\n");
        let details_body_tv = descendants(&details_dialog)
            .into_iter()
            .find(|w| w.widget_name() == "assessment-text")
            .and_then(|w| w.downcast::<gtk::TextView>().ok())
            .expect("assessment-text TextView");
        let details_buf = details_body_tv.buffer();
        let details_body = details_buf
            .text(&details_buf.start_iter(), &details_buf.end_iter(), false)
            .to_string();
        for expected in [
            "Attempt 1",
            "Assessment finished",
            "Guard: Monitoring completed",
        ] {
            assert!(
                details_text.contains(expected),
                "Missing {expected} in {details_text}"
            );
        }
        assert!(
            details_body.contains("Collected setup"),
            "Missing Collected setup in {details_body}"
        );
        button_by_label(&details_dialog, "Close").emit_clicked();
        until(|| !details_dialog.is_mapped());
        settle();

        controller.more_menu.popup();
        until(|| controller.more_popover.is_visible());
        settle();
        assert!(controller.history.save.grab_focus());
        settle();
        assert!(controller.history.save.has_focus());
        controller.history.save.emit_clicked();
        until(|| {
            !controller.history.busy()
                && controller.history.save.label().as_deref() == Some("Assessment saved")
        });
        settle();
        assert!(controller.more_popover.is_visible());
        assert!(!controller.history.save.is_sensitive());
        assert!(!controller.history.status.text().is_empty());
        assert!(controller.history.status.is_visible());
        let after_save_focus = gtk::prelude::GtkWindowExt::focus(&controller.window).expect(
            "Focus must remain inside open More popover after Save assessment becomes insensitive",
        );
        assert!(
            after_save_focus.is_ancestor(&controller.more_popover),
            "Expected focus inside More popover after Save assessment, got {:?}",
            after_save_focus.widget_name()
        );
        assert!(after_save_focus.is_sensitive() && after_save_focus.is_visible());
        // Dismissing More popover (Escape/popdown path) returns focus cleanly to More MenuButton.
        controller.more_popover.popdown();
        until(|| !controller.more_popover.is_visible());
        settle();
        let after_more_close_focus = gtk::prelude::GtkWindowExt::focus(&controller.window)
            .expect("Focus must return to More MenuButton after popover dismissal");
        assert!(
            after_more_close_focus == *controller.more_menu.upcast_ref::<gtk::Widget>()
                || after_more_close_focus.is_ancestor(&controller.more_menu),
            "Expected focus on More MenuButton after popover popdown, got {:?}",
            after_more_close_focus.widget_name()
        );
        controller.more_menu.popup();
        until(|| controller.more_popover.is_visible());
        settle();

        // Focus `Saved assessments` inside the open `More` popover, then open & close via button
        assert!(controller.history.focus_open());
        settle();
        controller.history.open.emit_clicked();
        until(|| {
            descendants(&controller.window)
                .into_iter()
                .filter_map(|w| w.downcast::<adw::Dialog>().ok())
                .any(|d| d.title() == "Saved assessments" && d.is_mapped())
        });
        settle();
        assert!(!controller.more_popover.is_visible());
        let history_dialog = descendants(&controller.window)
            .into_iter()
            .filter_map(|w| w.downcast::<adw::Dialog>().ok())
            .find(|d| d.title() == "Saved assessments")
            .expect("Saved assessments dialog");
        button_by_label(&history_dialog, "Close history").emit_clicked();
        until(|| !history_dialog.is_mapped());
        settle();
        let after_btn_close_focus = gtk::prelude::GtkWindowExt::focus(&controller.window)
            .expect("Window focus must not be lost after closing Saved assessments");
        assert!(
            after_btn_close_focus == *controller.more_menu.upcast_ref::<gtk::Widget>()
                || after_btn_close_focus.is_ancestor(&controller.more_menu),
            "Expected focus on More MenuButton after Close history, got {:?}",
            after_btn_close_focus.widget_name()
        );

        // Re-open from More popover, dismiss via dialog.close() (Escape path), verify focus & Tab
        controller.more_menu.popup();
        until(|| controller.more_popover.is_visible());
        settle();
        assert!(controller.history.focus_open());
        settle();
        controller.history.open.emit_clicked();
        until(|| {
            descendants(&controller.window)
                .into_iter()
                .filter_map(|w| w.downcast::<adw::Dialog>().ok())
                .any(|d| d.title() == "Saved assessments" && d.is_mapped())
        });
        settle();
        assert!(!controller.more_popover.is_visible());
        let history_dialog = descendants(&controller.window)
            .into_iter()
            .filter_map(|w| w.downcast::<adw::Dialog>().ok())
            .find(|d| d.title() == "Saved assessments")
            .expect("Saved assessments dialog");
        history_dialog.close();
        until(|| !history_dialog.is_mapped());
        settle();
        let after_esc_close_focus = gtk::prelude::GtkWindowExt::focus(&controller.window)
            .expect("Window focus must not be lost after dismissing Saved assessments");
        assert!(
            after_esc_close_focus == *controller.more_menu.upcast_ref::<gtk::Widget>()
                || after_esc_close_focus.is_ancestor(&controller.more_menu),
            "Expected focus on More MenuButton after dialog dismissal, got {:?}",
            after_esc_close_focus.widget_name()
        );
        for direction in [
            gtk::DirectionType::TabForward,
            gtk::DirectionType::TabBackward,
        ] {
            let before_step = gtk::prelude::GtkWindowExt::focus(&controller.window)
                .expect("Focus must stay valid before Tab traversal step");
            controller
                .window
                .emit_by_name::<()>("move-focus", &[&direction]);
            while glib::MainContext::default().iteration(false) {}
            let next_focus = gtk::prelude::GtkWindowExt::focus(&controller.window)
                .expect("Tab traversal must keep working after closing Saved assessments");
            assert_ne!(next_focus, before_step);
        }

        controller.more_menu.popup();
        settle();
        controller.import_log.emit_clicked();
        until(|| {
            descendants(&controller.window)
                .into_iter()
                .any(|w| w.widget_name() == "session-log-dialog" && w.is_mapped())
        });
        settle();
        assert!(!controller.more_popover.is_visible());
        let log_dialog = descendants(&controller.window)
            .into_iter()
            .find(|w| w.widget_name() == "session-log-dialog")
            .and_then(|w| w.downcast::<adw::Dialog>().ok())
            .expect("session-log-dialog");
        assert!(
            all_labels(&log_dialog)
                .join("\n")
                .contains("steam-2183900.log")
        );
        button_by_label(&log_dialog, "Close").emit_clicked();
        until(|| !log_dialog.is_mapped());
        settle();

        // 6. Inspect toggle, 2x2 Diagnostics grid, ViewSwitcher breakpoints, Settings, Evidence & Back to Advice sync
        controller.inspect.emit_clicked();
        settle();
        assert!(controller.settings.is_inspect_mode());
        assert!(controller.inspect.is_active());
        assert_eq!(
            controller.settings.stack.visible_child_name().as_deref(),
            Some("diagnostics")
        );
        let diag_labels = all_labels(&controller.settings.root).join("\n");
        for expected in [
            "Game & Binaries",
            "Proton & Runner",
            "GPU & Vulkan",
            "Host Capabilities",
            "Settings Summary",
            "NVIDIA GeForce RTX 5080",
            "VK_EXT_descriptor_heap",
            "VK_NV_low_latency2",
            "PROTON_USE_NTSYNC",
        ] {
            assert!(
                diag_labels.contains(expected),
                "Missing {expected} in {diag_labels}"
            );
        }

        let view_switcher = descendants(&controller.settings.root)
            .into_iter()
            .find_map(|w| w.downcast::<adw::ViewSwitcher>().ok())
            .expect("Inspect ViewSwitcher");
        let view_switcher_bar = descendants(&controller.settings.root)
            .into_iter()
            .find_map(|w| w.downcast::<adw::ViewSwitcherBar>().ok())
            .expect("Inspect ViewSwitcherBar");
        let diag_rows: Vec<gtk::Box> = descendants(&controller.settings.root)
            .into_iter()
            .filter(|w| w.has_css_class("gsa-diag-row"))
            .filter_map(|w| w.downcast::<gtk::Box>().ok())
            .collect();
        assert_eq!(diag_rows.len(), 2);

        resize_and_settle(&controller.window, 1280, 900);
        assert!(view_switcher.is_visible());
        assert!(!view_switcher_bar.is_visible());
        for row in &diag_rows {
            assert_eq!(row.orientation(), gtk::Orientation::Horizontal);
        }
        assert!(!banners_scroll.is_visible());
        assert!(!banners_scroll.can_focus());
        assert_tab_traversal(
            &controller,
            "Collapsed-Inspect@1280x900",
            TabExpectations {
                compact_bar: false,
                inspect_toggle: true,
                inspect_ui: true,
                settings_controls: true,
                attempt_controls: false,
                min_distinct: 9,
            },
        );

        resize_and_settle(&controller.window, 390, 800);
        assert!(!view_switcher.is_visible());
        assert!(view_switcher_bar.is_visible() && view_switcher_bar.reveals());
        for row in &diag_rows {
            assert_eq!(row.orientation(), gtk::Orientation::Vertical);
        }
        assert!(!banners_scroll.is_visible());
        assert!(!banners_scroll.can_focus());
        assert_tab_traversal(
            &controller,
            "Collapsed-Inspect@390x800",
            TabExpectations {
                compact_bar: true,
                inspect_toggle: true,
                inspect_ui: true,
                settings_controls: true,
                attempt_controls: false,
                min_distinct: 9,
            },
        );

        let inspect_scroll = descendants(&controller.settings.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
            .find(|s| s.min_content_height() == 80)
            .expect("inspect ScrolledWindow");
        assert_workspace_fits(390, 640);
        assert_workspace_fits(360, 640);
        let diag_overview = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "diagnostics-overview")
            .expect("diagnostics-overview");
        capture_scene_variants_at(
            &controller.window,
            "diagnostics",
            || scroll_to_widget(&inspect_scroll, &diag_overview, 8.0),
            || assert!(controller.settings.root.width() <= controller.window.width()),
        );

        controller.settings.show_inspect_tab("settings");
        settle();
        capture_scene_variants(&controller.window, "settings", || {
            assert!(controller.settings.root.width() <= controller.window.width());
        });

        controller.settings.show_inspect_tab("evidence");
        settle();
        capture_scene_variants(&controller.window, "evidence", || {
            assert!(controller.settings.root.width() <= controller.window.width());
        });

        button_by_label(&controller.settings.root, "Back to Advice").emit_clicked();
        settle();
        assert!(!controller.settings.is_inspect_mode());
        assert!(!controller.inspect.is_active());

        // 7. ResultAnchor persistence + Compact 390x800 DetailView fallback + Recheck banner visibility
        resize_and_settle(&controller.window, 1280, 900);
        let master_pane = descendants(&controller.settings.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
            .find(|w| w.has_css_class("gsa-master-pane"))
            .expect("gsa-master-pane");
        let rec_list = descendants(&master_pane)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ListBox>().ok())
            .next()
            .expect("Recommended changes ListBox");
        let row1 = rec_list.row_at_index(1).expect("row 1");
        rec_list.select_row(Some(&row1));
        settle();
        assert_eq!(
            controller.settings.selected_advice_item().as_deref(),
            Some(rec_ids[1].as_str())
        );
        controller.remember_reading();
        assert_eq!(
            controller
                .session
                .borrow()
                .installation("steam-native-2183900-0123456789ab")
                .unwrap()
                .view_anchor
                .item
                .as_deref(),
            Some(rec_ids[1].as_str())
        );

        // Compact 390x640, 360x640 & 390x800 post-assess Advice; activating a checklist row opens DetailView
        assert_workspace_fits(390, 640);
        assert_workspace_fits(360, 640);
        resize_and_settle(&controller.window, 390, 800);
        let detail_pane = descendants(&controller.settings.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
            .find(|w| w.has_css_class("gsa-detail-pane"))
            .expect("gsa-detail-pane");
        let divider = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.has_css_class("gsa-pane-divider"))
            .expect("gsa-pane-divider");
        assert!(!detail_pane.is_visible());
        assert!(!divider.is_visible());
        row1.emit_activate();
        until(|| controller.detail.root.is_mapped());
        settle();

        capture_scene_variants(&controller.window, "detail", || {
            assert!(controller.detail.root.width() <= controller.window.width());
        });

        // Copy evidence inside DetailView -> verifies "Copied" label and clipboard
        let supporting = descendants(&controller.detail.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Expander>().ok())
            .find(|e| e.widget_name() == "supporting-evidence")
            .expect("supporting-evidence expander");
        supporting.set_expanded(true);
        settle();
        let copy_ev = descendants(&controller.detail.root)
            .into_iter()
            .find(|w| w.widget_name() == "copy-evidence")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .expect("copy-evidence button");
        copy_ev.emit_clicked();
        settle();
        assert!(
            all_labels(&controller.detail.root)
                .iter()
                .any(|t| t == "Copied")
        );
        let ev_clip = read_clipboard_text(&copy_ev).unwrap_or_default();
        assert!(!ev_clip.is_empty());

        // Trigger offer_recheck inside DetailView ("Recheck this change")
        if let Some(recheck_btn) = descendants(&controller.detail.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.label().as_deref() == Some("Recheck this change"))
        {
            recheck_btn.emit_clicked();
            until(|| !controller.detail.root.is_mapped() && !controller.session.borrow().busy());
            settle();
            assert!(
                controller.attempt.root.is_visible(),
                "quiet_on_clean_success must keep attempt.root visible when recheck banner is shown"
            );
            let recheck_label = descendants(&controller.attempt.root)
                .into_iter()
                .find(|w| w.has_css_class("gsa-recheck"))
                .expect("recheck label");
            assert!(recheck_label.is_visible());
        } else {
            button_by_label(&controller.window, "Close details").emit_clicked();
            until(|| !controller.detail.root.is_mapped());
        }

        // Pop back to library & refresh to trigger availability banner when Steam game disappears
        controller.back.emit_clicked();
        until(|| {
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref()
                == Some("library")
        });
        controller.refresh.emit_clicked();
        until(|| !controller.session.borrow().busy());
        settle();
        assert!(
            !controller
                .session
                .borrow()
                .available("steam-native-2183900-0123456789ab")
        );

        // Click retained unavailable button in Coverage to open unavailable installation -> banner revealed
        let cov_exp = descendants(&controller.library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Expander>().ok())
            .find(|e| e.label().as_deref() == Some("Discovery coverage"))
            .unwrap();
        cov_exp.set_expanded(true);
        settle();
        let retained_btn = descendants(&controller.library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| {
                all_labels(b).iter().any(|t| t.contains("Space Marine 2"))
                    && !b.has_css_class("gsa-game-card")
            })
            .expect("retained unavailable button");
        retained_btn.emit_clicked();
        until(|| {
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref()
                == Some("workspace")
        });
        assert!(controller.availability.is_revealed());
        settle();
        let retained_attempt_controls = controller.attempt.root.is_visible();
        assert_eq!(banners_scroll.can_focus(), retained_attempt_controls);
        for (w, h) in [(390, 800), (1280, 900)] {
            resize_and_settle(&controller.window, w, h);
            assert_tab_traversal(
                &controller,
                &format!("RetainedMissing-Advice@{w}x{h}"),
                TabExpectations {
                    compact_bar: w <= 560,
                    inspect_toggle: true,
                    inspect_ui: false,
                    settings_controls: true,
                    attempt_controls: retained_attempt_controls,
                    min_distinct: 10,
                },
            );
        }
        controller.inspect.set_active(true);
        settle();
        for (w, h) in [(390, 800), (1280, 900)] {
            resize_and_settle(&controller.window, w, h);
            assert_tab_traversal(
                &controller,
                &format!("RetainedMissing-Inspect@{w}x{h}"),
                TabExpectations {
                    compact_bar: w <= 560,
                    inspect_toggle: true,
                    inspect_ui: true,
                    settings_controls: true,
                    attempt_controls: retained_attempt_controls,
                    min_distinct: 9,
                },
            );
        }
        controller.inspect.set_active(false);
        resize_and_settle(&controller.window, 390, 800);

        // Test quit_confirmation(false) during active assessment + error visibility
        controller.back.emit_clicked();
        until(|| {
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref()
                == Some("library")
        });
        controller
            .session
            .borrow_mut()
            .intent(SessionIntent::Activate("lutris-native-0123456789ab".into()));
        let lutris_row = controller.session.borrow().selected().cloned().unwrap();
        controller.prepare(lutris_row);
        assert!(controller.assess.is_sensitive());
        controller.assess.emit_clicked();
        entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        settle();
        assert!(controller.attempt.root.is_visible());
        assert!(banners_scroll.is_visible());
        assert!(!banners_scroll.can_focus());
        for (w, h) in [(390, 800), (1280, 900)] {
            resize_and_settle(&controller.window, w, h);
            assert_tab_traversal(
                &controller,
                &format!("Pending-Advice@{w}x{h}"),
                TabExpectations {
                    compact_bar: w <= 560,
                    inspect_toggle: false,
                    inspect_ui: false,
                    settings_controls: false,
                    attempt_controls: false,
                    min_distinct: 4,
                },
            );
        }
        controller.settings.set_inspect_mode(true);
        settle();
        assert!(controller.settings.is_inspect_mode());
        assert!(!banners_scroll.can_focus());
        for (w, h) in [(390, 800), (1280, 900)] {
            resize_and_settle(&controller.window, w, h);
            assert_tab_traversal(
                &controller,
                &format!("Pending-Inspect@{w}x{h}"),
                TabExpectations {
                    compact_bar: w <= 560,
                    inspect_toggle: false,
                    inspect_ui: true,
                    settings_controls: true,
                    attempt_controls: false,
                    min_distinct: 7,
                },
            );
        }
        controller.settings.set_inspect_mode(false);
        resize_and_settle(&controller.window, 390, 800);
        assert!(!controller.assess.is_sensitive());
        assert!(!controller.inspect.is_sensitive());
        assert!(!controller.import_log.is_sensitive());
        assert!(!controller.history.open.is_sensitive());
        assert_eq!(controller.request_close(), glib::Propagation::Stop);
        let qdialog = controller.quit_dialog.borrow().as_ref().unwrap().clone();
        until(|| qdialog.is_mapped());
        assert_eq!(
            qdialog.heading().as_deref(),
            Some("Quit during assessment?")
        );
        assert_eq!(
            qdialog
                .default_widget()
                .and_downcast::<gtk::Button>()
                .unwrap()
                .label()
                .as_deref(),
            Some("Keep assessing")
        );
        assert!(qdialog.close());
        until(|| controller.quit_dialog.borrow().is_none());
        release_tx.send(()).unwrap();
        until(|| !controller.session.borrow().busy());
        settle();
        assert!(controller.attempt.root.is_visible());
        assert!(controller.outcome.is_visible());
        assert_eq!(controller.assess.label().as_deref(), Some("Retry"));
        assert!(
            all_labels(&controller.outcome)
                .join("\n")
                .contains("No report available for this attempt")
        );

        // Regression: post-assess failure ("Retry" with attempt.root + outcome visible) fits at 390x640, 360x640, 360x480 in Advice & Inspect
        assert!(!controller.settings.is_inspect_mode());
        for (w, h) in [(390, 640), (360, 640), (360, 480)] {
            assert_workspace_fits(w, h);
        }
        assert!(banners_scroll.is_visible());
        assert!(banners_scroll.can_focus());
        for (w, h) in [(390, 800), (1280, 900)] {
            resize_and_settle(&controller.window, w, h);
            assert_tab_traversal(
                &controller,
                &format!("PostAssessFailed-Advice@{w}x{h}"),
                TabExpectations {
                    compact_bar: w <= 560,
                    inspect_toggle: true,
                    inspect_ui: false,
                    settings_controls: false,
                    attempt_controls: true,
                    min_distinct: 7,
                },
            );
        }
        controller.inspect.set_active(true);
        settle();
        assert!(controller.settings.is_inspect_mode());
        for (w, h) in [(390, 640), (360, 640), (360, 480)] {
            assert_workspace_fits(w, h);
        }
        assert!(banners_scroll.is_visible());
        assert!(banners_scroll.can_focus());
        for (w, h) in [(390, 800), (1280, 900)] {
            resize_and_settle(&controller.window, w, h);
            assert_tab_traversal(
                &controller,
                &format!("PostAssessFailed-Inspect@{w}x{h}"),
                TabExpectations {
                    compact_bar: w <= 560,
                    inspect_toggle: true,
                    inspect_ui: true,
                    settings_controls: true,
                    attempt_controls: true,
                    min_distinct: 10,
                },
            );
        }
        controller.inspect.set_active(false);
        settle();
        assert!(!controller.settings.is_inspect_mode());

        // Regression: post-assess Aborted/Retry with WorkspaceAdvice mounted alongside attempt.root + outcome
        controller.assess.emit_clicked();
        until(|| !controller.session.borrow().busy() && controller.rendered.borrow().is_some());
        settle();
        assert!(controller.attempt.root.is_visible());
        assert!(controller.outcome.is_visible());
        assert_eq!(controller.assess.label().as_deref(), Some("Retry"));
        assert!(banners_scroll.is_visible());
        assert!(banners_scroll.can_focus());
        for (w, h) in [(390, 640), (360, 640), (360, 480), (390, 800), (1280, 900)] {
            assert_workspace_fits(w, h);
            if (w, h) == (1280, 900) || (w, h) == (390, 800) {
                screenshot(
                    &controller.window,
                    &format!("workspace-status-strip-{w}x{h}.png"),
                );
            }
            if h >= 800 {
                let adj = banners_scroll.vadjustment();
                assert!(
                    adj.upper() <= adj.page_size() + 1.0,
                    "banners_scroll must not need scrolling at {w}x{h} (upper={}, page={})",
                    adj.upper(),
                    adj.page_size()
                );
                assert_tab_traversal(
                    &controller,
                    &format!("PostAssessAborted-Advice@{w}x{h}"),
                    TabExpectations {
                        compact_bar: w <= 560,
                        inspect_toggle: true,
                        inspect_ui: false,
                        settings_controls: true,
                        attempt_controls: true,
                        min_distinct: 9,
                    },
                );
            }
        }
        controller.inspect.set_active(true);
        settle();
        assert!(controller.settings.is_inspect_mode());
        assert!(banners_scroll.is_visible());
        assert!(banners_scroll.can_focus());
        for (w, h) in [(390, 640), (360, 640), (360, 480), (390, 800), (1280, 900)] {
            assert_workspace_fits(w, h);
            if h >= 800 {
                let adj = banners_scroll.vadjustment();
                assert!(
                    adj.upper() <= adj.page_size() + 1.0,
                    "banners_scroll must not need scrolling in Inspect at {w}x{h} (upper={}, page={})",
                    adj.upper(),
                    adj.page_size()
                );
                assert_tab_traversal(
                    &controller,
                    &format!("PostAssessAborted-Inspect@{w}x{h}"),
                    TabExpectations {
                        compact_bar: w <= 560,
                        inspect_toggle: true,
                        inspect_ui: true,
                        settings_controls: true,
                        attempt_controls: true,
                        min_distinct: 10,
                    },
                );
            }
        }
        controller.inspect.set_active(false);
        settle();

        // Clean shutdown
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
        controller.remove_source();
        controller.history.finish();
        controller.window.close();
        until(|| !controller.window.is_visible());
        assert!(controller.service.take().unwrap().finish_idle().is_ok());
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn library_view_empty_error_coverage_and_retained_states() {
    on_gtk_thread(|| {
        let library = LibraryView::new();
        let window = adw::Window::builder()
            .default_width(1000)
            .default_height(800)
            .content(&crate::desktop::scroll(&library.root))
            .build();
        window.add_css_class("gsa-workspace");
        window.present();
        settle();

        // 1. Pending state
        let mut session = WorkspaceSession::default();
        let discover_1 = session.intent(SessionIntent::Refresh).unwrap();
        library.render(&session);
        let cov_exp = descendants(&library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Expander>().ok())
            .find(|e| e.label().as_deref() == Some("Discovery coverage"))
            .unwrap();
        let cov_child = cov_exp.child().unwrap();
        let labels = all_labels(&cov_child).join("\n");
        assert!(
            labels.contains("Discovery coverage is pending."),
            "Pending labels were:\n{labels}"
        );

        // 2. Failed discovery state
        let JobRequest::Discover { token } = discover_1 else {
            panic!("expected Discover");
        };
        assert!(session.apply(JobEvent::Discovered {
            token,
            result: Err(ServiceError::Failed),
        }));
        library.render(&session);
        let labels = all_labels(&cov_child).join("\n");
        assert!(labels.contains("Discovery coverage is unavailable."));

        // 3. Ready(empty) state
        let JobRequest::Discover { token } = session.intent(SessionIntent::Refresh).unwrap() else {
            panic!("expected Discover");
        };
        assert!(session.apply(JobEvent::Discovered {
            token,
            result: Ok(DiscoveryView {
                installations: vec![],
                gaps: vec![],
                integrations: vec![],
                excluded_support_tools: 0,
                withheld_installations: 0,
            }),
        }));
        library.render(&session);
        let empty_box = descendants(&library.root)
            .into_iter()
            .find(|w| all_labels(w).iter().any(|t| t == "No games found"))
            .unwrap();
        assert!(empty_box.is_visible());
        let search_entry = descendants(&library.root)
            .into_iter()
            .find(|w| w.widget_name() == "library-search")
            .unwrap();
        assert!(search_entry.is_sensitive());

        // 4. set_saved(Err) notice
        library.set_saved(Err("history unavailable"));
        let labels = all_labels(&library.root).join("\n");
        assert!(
            labels
                .contains("Saved assessment badges are unavailable. Refresh the library to retry.")
        );

        // 5. Coverage rows (gaps, excluded_support_tools, withheld_installations, integrations) + RefreshFailed + retained_unavailable
        let mut discovery = multi_launcher_discovery();
        discovery.games.push(GameSummary {
            key: "invalid-withheld-key".into(),
            title: "Withheld Game".into(),
            instance: "unknown-instance".into(),
            build: None,
        });
        let JobRequest::Discover { token } = session.intent(SessionIntent::Refresh).unwrap() else {
            panic!("expected Discover");
        };
        assert!(session.apply(JobEvent::Discovered {
            token,
            result: Ok(DiscoveryView::project(&discovery)),
        }));
        // Assess Steam game so it becomes retained when later omitted on refresh
        session.intent(SessionIntent::Activate(
            "steam-native-2183900-0123456789ab".into(),
        ));
        let JobRequest::Assess { token, key, .. } = session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        let report = ReportView::project(rich_steam_report(), token).unwrap();
        assert!(session.apply(JobEvent::Finished {
            token,
            key,
            result: Ok(Box::new(report)),
        }));
        session.intent(SessionIntent::Library);

        // Refresh omitting steam game -> retained_unavailable() populated
        let mut discovery_reduced = multi_launcher_discovery();
        discovery_reduced
            .games
            .retain(|g| g.key != "steam-native-2183900-0123456789ab");
        discovery_reduced.games.push(GameSummary {
            key: "invalid-withheld-key".into(),
            title: "Withheld Game".into(),
            instance: "unknown-instance".into(),
            build: None,
        });
        let JobRequest::Discover { token } = session.intent(SessionIntent::Refresh).unwrap() else {
            panic!("expected Discover");
        };
        assert!(session.apply(JobEvent::Discovered {
            token,
            result: Ok(DiscoveryView::project(&discovery_reduced)),
        }));
        // Trigger RefreshFailed
        let JobRequest::Discover { token } = session.intent(SessionIntent::Refresh).unwrap() else {
            panic!("expected Discover");
        };
        assert!(session.apply(JobEvent::Discovered {
            token,
            result: Err(ServiceError::Failed),
        }));

        library.render(&session);
        let cov_labels = all_labels(&cov_child).join("\n");
        for expected in [
            " · Previous discovery",
            "1 recorded discovery gaps",
            "1 support tools excluded from the game library",
            "1 installation identities could not be safely displayed or selected.",
            "Launcher integrations",
            "Retained session results",
        ] {
            assert!(
                cov_labels.contains(expected),
                "Missing {expected} in {cov_labels}"
            );
        }

        // Verify clicking retained unavailable button emits SessionIntent::Activate
        let emitted = Rc::new(RefCell::new(None));
        let out = emitted.clone();
        library.connect_intent(move |intent| {
            if let SessionIntent::Activate(k) = intent {
                out.replace(Some(k));
            }
        });
        let cov_exp = descendants(&library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Expander>().ok())
            .find(|e| e.label().as_deref() == Some("Discovery coverage"))
            .unwrap();
        cov_exp.set_expanded(true);
        settle();
        let retained_btn = descendants(&library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| {
                all_labels(b).iter().any(|t| t.contains("Space Marine 2"))
                    && !b.has_css_class("gsa-game-card")
            })
            .expect("retained button");
        retained_btn.emit_clicked();
        assert_eq!(
            emitted.borrow().as_deref(),
            Some("steam-native-2183900-0123456789ab")
        );

        window.close();
        settle();
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn attempt_view_states_actions_and_recheck_badges() {
    on_gtk_thread(|| {
        let attempt_view = AttemptView::new();
        let emitted: Rc<RefCell<Vec<&'static str>>> = Rc::new(RefCell::new(Vec::new()));
        let log = emitted.clone();
        attempt_view.connect_intent(move |intent| {
            let name = match intent {
                SessionIntent::ViewAttempt => "ViewAttempt",
                SessionIntent::ViewPreviousResult => "ViewPreviousResult",
                SessionIntent::ViewAttemptEvidence => "ViewAttemptEvidence",
                SessionIntent::ViewNewResult => "ViewNewResult",
                _ => "Other",
            };
            log.borrow_mut().push(name);
        });
        let window = adw::Window::builder()
            .default_width(820)
            .default_height(600)
            .content(&attempt_view.root)
            .build();
        window.add_css_class("gsa-workspace");
        window.present();
        settle();

        // 1. Active discovery -> busy banner + spinner
        let mut session = WorkspaceSession::default();
        let JobRequest::Discover { token } = session.intent(SessionIntent::Refresh).unwrap() else {
            panic!("expected Discover");
        };
        attempt_view.render(&session, true);
        let banners: Vec<adw::Banner> = descendants(&attempt_view.root)
            .into_iter()
            .filter_map(|w| w.downcast::<adw::Banner>().ok())
            .collect();
        assert!(banners[0].is_revealed());
        assert!(
            banners[0]
                .title()
                .contains("Library discovery is in progress")
        );
        let spinner = descendants(&attempt_view.root)
            .into_iter()
            .find_map(|w| w.downcast::<gtk::Spinner>().ok())
            .unwrap();
        assert!(spinner.is_visible() && spinner.is_spinning());

        assert!(session.apply(JobEvent::Discovered {
            token,
            result: Ok(DiscoveryView::project(&multi_launcher_discovery())),
        }));

        // 2. Finalized Steam result -> recheck Confirmed / Different / Unverified
        session.intent(SessionIntent::Activate(
            "steam-native-2183900-0123456789ab".into(),
        ));
        let JobRequest::Assess { token, key, .. } = session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        let report_1 = ReportView::project(rich_steam_report(), token).unwrap();
        assert!(session.apply(JobEvent::Finished {
            token,
            key: key.clone(),
            result: Ok(Box::new(report_1)),
        }));
        let recheck_id = session
            .report(&key)
            .unwrap()
            .settings
            .iter()
            .find(|s| {
                s.control
                    .as_ref()
                    .is_some_and(|c| c.name == "PROTON_VKD3D_LOWLATENCY")
            })
            .unwrap()
            .detail
            .id
            .clone();

        // Trigger Recheck -> Confirmed (same state)
        let JobRequest::Assess { token: r_tok, .. } = session
            .intent(SessionIntent::Recheck {
                token,
                card: recheck_id.clone(),
            })
            .unwrap()
        else {
            panic!("expected Recheck");
        };
        // While active, switch selection to Lutris -> foreign assessment busy banner + ViewAttempt button
        session.intent(SessionIntent::Activate("lutris-native-0123456789ab".into()));
        attempt_view.render(&session, false);
        assert!(banners[0].is_revealed());
        assert!(
            banners[0]
                .title()
                .contains("Assessment in progress for Space Marine 2")
        );
        let view_attempt_btn = button_by_label(&attempt_view.root, "View attempt");
        view_attempt_btn.emit_clicked();
        assert_eq!(emitted.borrow().last().copied(), Some("ViewAttempt"));

        // Finish recheck -> Different (changed value)
        session.intent(SessionIntent::Activate(key.clone()));
        let mut changed_report = rich_steam_report();
        changed_report
            .facts
            .environment
            .get_mut(&crate::model::EnvironmentKey::Vkd3dLowLatency)
            .unwrap()
            .value = Some(SettingValue::Boolean(false));
        changed_report.advice = Some(crate::advice::assess(&changed_report, false).unwrap());
        let report_2 = ReportView::project(changed_report, r_tok).unwrap();
        assert!(session.apply(JobEvent::Finished {
            token: r_tok,
            key: key.clone(),
            result: Ok(Box::new(report_2)),
        }));
        attempt_view.render(&session, false);
        let recheck_label = descendants(&attempt_view.root)
            .into_iter()
            .find(|w| w.has_css_class("gsa-recheck"))
            .and_then(|w| w.downcast::<gtk::Label>().ok())
            .unwrap();
        assert!(recheck_label.is_visible());
        assert!(
            recheck_label.has_css_class("gsa-good") || recheck_label.has_css_class("gsa-medium")
        );

        // Unverified recheck (ServiceFailure) -> payload_notice + View previous result button
        let JobRequest::Assess {
            token: fail_tok, ..
        } = session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        let _ = session.apply(JobEvent::Finished {
            token: fail_tok,
            key: key.clone(),
            result: Err(ServiceError::Failed),
        });
        attempt_view.render(&session, false);
        assert!(banners[2].is_revealed());
        assert!(
            banners[2]
                .title()
                .contains("No report available for this attempt")
        );
        button_by_label(&attempt_view.root, "View previous result").emit_clicked();
        assert_eq!(emitted.borrow().last().copied(), Some("ViewPreviousResult"));

        // Inconsistent report -> diagnostic banner + View attempt evidence button
        let mut bad = rich_steam_report();
        bad.status = AnalysisStatus::Completed;
        bad.guard.state = GuardState::Aborted;
        bad.guard.reason = Some(GuardReason::MissingInsight);
        let bad_report = ReportView::project(bad, AttemptToken(99)).unwrap();
        assert!(!bad_report.consistent());
        let JobRequest::Assess { token: bad_tok, .. } =
            session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        let bad_report = ReportView::project(
            {
                let mut r = rich_steam_report();
                r.status = AnalysisStatus::Completed;
                r.guard.state = GuardState::Aborted;
                r.guard.reason = Some(GuardReason::MissingInsight);
                r
            },
            bad_tok,
        )
        .unwrap();
        assert!(session.apply(JobEvent::Finished {
            token: bad_tok,
            key: key.clone(),
            result: Ok(Box::new(bad_report)),
        }));
        attempt_view.render(&session, false);
        assert!(banners[1].is_revealed());
        assert!(banners[1].title().contains("inconsistent"));
        button_by_label(&attempt_view.root, "View attempt evidence").emit_clicked();
        assert_eq!(
            emitted.borrow().last().copied(),
            Some("ViewAttemptEvidence")
        );

        // View new result button when viewing an older attempt while newer finalized exists
        let JobRequest::Assess { token: tok_a, .. } =
            session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        let rep_a = ReportView::project(rich_steam_report(), tok_a).unwrap();
        assert!(session.apply(JobEvent::Finished {
            token: tok_a,
            key: key.clone(),
            result: Ok(Box::new(rep_a)),
        }));
        // Fail tok_b so can_view_previous becomes true, start tok_c, view previous while tok_c is in flight, then finish tok_c!
        let JobRequest::Assess { token: tok_b, .. } =
            session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        session.apply(JobEvent::Finished {
            token: tok_b,
            key: key.clone(),
            result: Err(ServiceError::Failed),
        });
        let JobRequest::Assess { token: tok_c, .. } =
            session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        session.intent(SessionIntent::ViewPreviousResult);
        let rep_c = ReportView::project(rich_steam_report(), tok_c).unwrap();
        session.apply(JobEvent::Finished {
            token: tok_c,
            key,
            result: Ok(Box::new(rep_c)),
        });
        attempt_view.render(&session, false);
        button_by_label(&attempt_view.root, "View new result").emit_clicked();
        assert_eq!(emitted.borrow().last().copied(), Some("ViewNewResult"));

        window.close();
        settle();

        // Verify quiet_on_clean_success mode collapses only clean Completed reports with no banners/switchers
        let mut quiet_view = AttemptView::new();
        quiet_view.set_quiet_on_clean_success(true);
        let q_win = adw::Window::builder()
            .default_width(820)
            .default_height(400)
            .content(&quiet_view.root)
            .build();
        q_win.add_css_class("gsa-workspace");
        q_win.present();
        settle();

        let mut q_session = WorkspaceSession::default();
        let JobRequest::Discover { token: q_disc } =
            q_session.intent(SessionIntent::Refresh).unwrap()
        else {
            panic!("expected Discover");
        };
        assert!(q_session.apply(JobEvent::Discovered {
            token: q_disc,
            result: Ok(DiscoveryView::project(&multi_launcher_discovery())),
        }));
        q_session.intent(SessionIntent::Activate(
            "steam-native-2183900-0123456789ab".into(),
        ));
        // Clean Completed -> collapsed
        let JobRequest::Assess {
            token: q_tok1,
            key: q_key,
            ..
        } = q_session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        let mut completed_cap = rich_steam_report();
        completed_cap.status = AnalysisStatus::Completed;
        completed_cap.guard.state = GuardState::Completed;
        completed_cap.guard.reason = None;
        let q_rep1 = ReportView::project(completed_cap.clone(), q_tok1).unwrap();
        assert!(q_session.apply(JobEvent::Finished {
            token: q_tok1,
            key: q_key.clone(),
            result: Ok(Box::new(q_rep1)),
        }));
        quiet_view.render(&q_session, false);
        assert!(!quiet_view.root.is_visible());

        // Partial + Completed guard -> stays visible
        let JobRequest::Assess { token: q_tok2, .. } =
            q_session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        let mut partial_cap = rich_steam_report();
        partial_cap.status = AnalysisStatus::Partial;
        let q_rep2 = ReportView::project(partial_cap, q_tok2).unwrap();
        assert!(q_session.apply(JobEvent::Finished {
            token: q_tok2,
            key: q_key.clone(),
            result: Ok(Box::new(q_rep2)),
        }));
        quiet_view.render(&q_session, false);
        assert!(quiet_view.root.is_visible());

        // Inconsistent Completed + Aborted guard -> stays visible
        let JobRequest::Assess { token: q_tok3, .. } =
            q_session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        let mut inc_cap = rich_steam_report();
        inc_cap.status = AnalysisStatus::Completed;
        inc_cap.guard.state = GuardState::Aborted;
        inc_cap.guard.reason = Some(GuardReason::MissingInsight);
        let q_rep3 = ReportView::project(inc_cap, q_tok3).unwrap();
        assert!(q_session.apply(JobEvent::Finished {
            token: q_tok3,
            key: q_key.clone(),
            result: Ok(Box::new(q_rep3)),
        }));
        quiet_view.render(&q_session, false);
        assert!(quiet_view.root.is_visible());

        // Aborted -> stays visible
        let JobRequest::Assess { token: q_tok4, .. } =
            q_session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        let mut aborted_cap = rich_steam_report();
        aborted_cap.status = AnalysisStatus::Aborted;
        aborted_cap.guard.state = GuardState::Aborted;
        aborted_cap.guard.reason = Some(GuardReason::MonitorStale);
        let q_rep4 = ReportView::project(aborted_cap, q_tok4).unwrap();
        assert!(q_session.apply(JobEvent::Finished {
            token: q_tok4,
            key: q_key.clone(),
            result: Ok(Box::new(q_rep4)),
        }));
        quiet_view.render(&q_session, false);
        assert!(quiet_view.root.is_visible());

        // Completed with recheck_result.is_some() -> stays visible
        let JobRequest::Assess { token: q_tok5, .. } =
            q_session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        let q_rep5 = ReportView::project(completed_cap.clone(), q_tok5).unwrap();
        assert!(q_session.apply(JobEvent::Finished {
            token: q_tok5,
            key: q_key.clone(),
            result: Ok(Box::new(q_rep5)),
        }));
        q_session.intent(SessionIntent::ViewNewResult);
        let prev_tok = q_session.report(&q_key).unwrap().token;
        let q_recheck_id = q_session
            .report(&q_key)
            .unwrap()
            .settings
            .iter()
            .find(|s| {
                s.control
                    .as_ref()
                    .is_some_and(|c| c.name == "PROTON_VKD3D_LOWLATENCY")
            })
            .unwrap()
            .detail
            .id
            .clone();
        let JobRequest::Assess { token: q_tok6, .. } = q_session
            .intent(SessionIntent::Recheck {
                token: prev_tok,
                card: q_recheck_id,
            })
            .unwrap()
        else {
            panic!("expected Recheck");
        };
        let q_rep6 = ReportView::project(completed_cap, q_tok6).unwrap();
        assert!(q_session.apply(JobEvent::Finished {
            token: q_tok6,
            key: q_key,
            result: Ok(Box::new(q_rep6)),
        }));
        quiet_view.render(&q_session, false);
        assert!(quiet_view.root.is_visible());

        q_win.close();
        settle();
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn profiles_validation_cancel_overrides_and_empty_state() {
    on_gtk_thread(|| {
        let window = adw::Window::builder()
            .default_width(1280)
            .default_height(900)
            .build();
        window.add_css_class("gsa-workspace");
        window.present();
        settle();

        // 1. Registry Err banner
        let refreshed = Rc::new(Cell::new(false));
        let flag = refreshed.clone();
        let err_dialog = profiles::open(&window, Err("Registry storage offline"), move || {
            flag.set(true)
        });
        until(|| err_dialog.is_mapped());
        settle();
        let banner = descendants(&err_dialog)
            .into_iter()
            .find_map(|w| w.downcast::<adw::Banner>().ok())
            .unwrap();
        assert!(banner.is_revealed());
        assert_eq!(banner.title(), "Registry storage offline");
        err_dialog.close();
        until(|| !err_dialog.is_mapped());
        assert!(!refreshed.get(), "Closing without saving must not refresh");

        // 2. Empty state + Cancel + Validation error + ComboRow overrides persistence + Screenshots
        let temp = tempfile::tempdir().unwrap();
        let registry = Registry::testing(temp.path());
        let refreshed = Rc::new(Cell::new(false));
        let flag = refreshed.clone();
        let dialog = profiles::open(&window, Ok(registry.clone()), move || flag.set(true));
        until(|| dialog.is_mapped());
        settle();
        assert!(
            all_labels(&dialog)
                .iter()
                .any(|t| t == "No manual profiles yet"),
            "Empty state must be visible"
        );

        // Add -> Cancel returns to list without refresh
        button_by_label(&dialog, "Add profile").emit_clicked();
        settle();
        button_by_label(&dialog, "Cancel").emit_clicked();
        settle();
        assert!(
            all_labels(&dialog)
                .iter()
                .any(|t| t == "No manual profiles yet")
        );

        // Add with invalid ID / relative path -> reveals validation banner
        button_by_label(&dialog, "Add profile").emit_clicked();
        settle();
        let entry = |name: &str| {
            descendants(&dialog)
                .into_iter()
                .find(|w| w.widget_name() == name)
                .unwrap()
                .downcast::<gtk::Editable>()
                .unwrap()
        };
        entry("Game ID").set_text("INVALID SPACE!");
        entry("Game folder").set_text("relative/path");
        button_by_label(&dialog, "Save profile").emit_clicked();
        settle();
        let val_banner = descendants(&dialog)
            .into_iter()
            .find_map(|w| w.downcast::<adw::Banner>().ok())
            .unwrap();
        assert!(val_banner.is_revealed());

        // Fix ID & path + set ComboRow overrides (Graphics API = Vulkan, Frame generation = FSR)
        entry("Game ID").set_text("sample-game");
        entry("Game folder").set_text("/sample/game/dir");
        let combo = |title: &str| {
            descendants(&dialog)
                .into_iter()
                .filter_map(|w| w.downcast::<adw::ComboRow>().ok())
                .find(|c| c.title() == title)
                .unwrap_or_else(|| panic!("Missing ComboRow {title}"))
        };
        combo("Graphics API").set_selected(3); // Vulkan
        combo("Frame generation").set_selected(3); // FSR
        button_by_label(&dialog, "Save profile").emit_clicked();
        settle();
        assert!(!val_banner.is_revealed());

        // Capture Scene 5 bonus screenshots of Manual Profiles list across 1280x900 & 390x800 Light/Dark
        capture_scene_variants(&window, "profiles", || {
            assert!(dialog.width() <= window.width());
        });

        // Reopen Edit and confirm ComboRow selections persisted
        button_by_label(&dialog, "Edit").emit_clicked();
        settle();
        assert_eq!(combo("Graphics API").selected(), 3);
        assert_eq!(combo("Frame generation").selected(), 3);
        let saved = registry
            .load(
                &GameId::try_from("sample-game".to_owned()).unwrap(),
                &GameId::try_from("default".to_owned()).unwrap(),
            )
            .unwrap();
        assert_eq!(
            saved.profile.features.graphics_api.value,
            Some(GraphicsApi::Vulkan)
        );
        assert_eq!(
            saved.profile.features.frame_generation.value,
            Some(FrameGeneration::Fsr)
        );

        button_by_label(&dialog, "Cancel").emit_clicked();
        settle();
        dialog.close();
        until(|| !dialog.is_mapped());
        assert!(
            refreshed.get(),
            "Saving a profile must trigger refresh on close"
        );

        window.close();
        settle();
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn library_assess_all_updates_badges_filters_and_supports_stop() {
    on_gtk_thread(|| {
        struct BatchBackend {
            gate: Option<(mpsc::Sender<String>, mpsc::Receiver<()>)>,
        }
        impl Backend for BatchBackend {
            fn discover(
                &mut self,
                observer: &mut AnalysisObserver<'_>,
            ) -> Result<DiscoveryReport, ServiceError> {
                observer(AnalysisStage::DiscoveringGames);
                Ok(multi_launcher_discovery())
            }

            fn assess(
                &mut self,
                key: &str,
                observer: &mut AnalysisObserver<'_>,
            ) -> Result<AutomaticReport, ServiceError> {
                observer(AnalysisStage::CheckingGame);
                observer(AnalysisStage::CollectingEvidence);
                if let Some((entered, release)) = &self.gate {
                    let _ = entered.send(key.to_owned());
                    let _ = release.recv_timeout(Duration::from_secs(10));
                }
                let discovery = multi_launcher_discovery();
                let game = discovery
                    .games
                    .into_iter()
                    .find(|g| g.key == key)
                    .expect("discovered game");
                let instance = discovery
                    .instances
                    .into_iter()
                    .find(|i| i.id == game.instance)
                    .expect("discovered instance");
                let mut report = rich_steam_report();
                report.game = game;
                report.integration = instance;
                match key {
                    // Game with suggested changes
                    "steam-native-2183900-0123456789ab" => Ok(report),
                    // Simulated running game (guard blocked -> skipped without aborting batch)
                    "lutris-native-0123456789ab" => {
                        report.status = AnalysisStatus::Blocked;
                        report.guard.state = GuardState::Blocked;
                        report.guard.reason = Some(GuardReason::TargetRunning);
                        report.advice = None;
                        Ok(report)
                    }
                    // Remaining games: finalized with no suggested changes
                    _ => {
                        if let Some(advice) = report.advice.as_mut() {
                            advice.findings.clear();
                        }
                        Ok(report)
                    }
                }
            }
        }

        let temp = tempfile::tempdir().unwrap();
        let history = history::Service::with_store(Store::testing(
            temp.path().join("data"),
            temp.path().join("state"),
        ))
        .unwrap();
        let service = WorkspaceService::with_backend(BatchBackend { gate: None }).unwrap();
        let app = adw::Application::builder()
            .application_id("io.github.p1tcode.GameSetupAdvisor.BatchTest")
            .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(None::<&gtk::gio::Cancellable>).unwrap();
        let controller = DesktopController::with_test_services(
            &app,
            "Display backend: X11",
            false,
            Some(service),
            Some(history),
        );

        until(|| {
            controller.window.is_mapped()
                && !controller.session.borrow().busy()
                && controller.library.assess_all.is_sensitive()
        });
        settle();

        // Full sequential batch run across all 4 discovered installations.
        controller.library.assess_all.emit_clicked();
        until(|| {
            controller.batch.borrow().is_none()
                && !controller.session.borrow().busy()
                && controller.library.assess_all.is_sensitive()
        });
        settle();

        // Verify library stayed visible and all 4 installations recorded attempts.
        assert_eq!(
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref(),
            Some("library")
        );
        {
            let session = controller.session.borrow();
            assert!(
                session
                    .report("steam-native-2183900-0123456789ab")
                    .is_some_and(|r| r.suggested_changes().next().is_some())
            );
            assert!(session.report("lutris-native-0123456789ab").is_none());
            assert!(
                session
                    .installation("lutris-native-0123456789ab")
                    .and_then(|s| s.latest_attempt.as_ref())
                    .is_some()
            );
            assert!(
                session
                    .report("heroic-native-0123456789ab")
                    .is_some_and(|r| r.suggested_changes().next().is_none())
            );
            assert!(
                session
                    .report("faugus-native-0123456789ab")
                    .is_some_and(|r| r.suggested_changes().next().is_none())
            );
            assert!(
                session
                    .report("manual-0123456789ab")
                    .is_some_and(|r| r.suggested_changes().next().is_none())
            );
        }

        // Toggling "Has suggested changes" filters directly to Space Marine 2.
        let changes_filter = descendants(&controller.library.root)
            .into_iter()
            .find(|w| w.widget_name() == "library-changes-filter")
            .unwrap()
            .downcast::<gtk::CheckButton>()
            .unwrap();
        changes_filter.set_active(true);
        settle();
        let labels = all_labels(&controller.library.root);
        assert!(labels.iter().any(|l| l == "Space Marine 2"));
        assert!(labels.iter().any(|l| l.contains("suggested change")));
        assert!(!labels.iter().any(|l| l == "Alan Wake 2"));
        changes_filter.set_active(false);
        settle();

        // Clicking an assessed game opens its cached report immediately without re-assessing.
        controller
            .session
            .borrow_mut()
            .intent(SessionIntent::Activate(
                "steam-native-2183900-0123456789ab".into(),
            ));
        let steam_row = controller.session.borrow().selected().cloned().unwrap();
        controller.prepare(steam_row);
        until(|| {
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref()
                == Some("workspace")
        });
        assert!(controller.rendered.borrow().is_some());
        controller.back.emit_clicked();
        until(|| {
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref()
                == Some("library")
        });
        controller.remove_source();
        controller.history.finish();
        controller.window.close();
        until(|| !controller.window.is_visible());
        assert!(controller.service.take().unwrap().finish_idle().is_ok());

        // Second controller with a gated backend to verify mid-batch progress card, compact layout & Stop.
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let gated_service = WorkspaceService::with_backend(BatchBackend {
            gate: Some((entered_tx, release_rx)),
        })
        .unwrap();
        let history2 = history::Service::with_store(Store::testing(
            temp.path().join("data2"),
            temp.path().join("state2"),
        ))
        .unwrap();
        let controller2 = DesktopController::with_test_services(
            &app,
            "Display backend: X11",
            false,
            Some(gated_service),
            Some(history2),
        );
        until(|| {
            controller2.window.is_mapped()
                && !controller2.session.borrow().busy()
                && controller2.library.assess_all.is_sensitive()
        });
        settle();

        controller2.library.assess_all.emit_clicked();
        let first_key = entered_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("first batch assessment started");
        assert_eq!(first_key, "heroic-native-0123456789ab");
        settle();

        let batch_card = descendants(&controller2.library.root)
            .into_iter()
            .find(|w| w.widget_name() == "library-batch-status")
            .unwrap();
        assert!(batch_card.is_visible());
        assert!(!controller2.library.assess_all.is_sensitive());
        assert!(controller2.library.assess_stop.is_sensitive());

        // Verify compact 390x800 layout fits while batch progress card is visible & narrow LibraryView invariants hold.
        resize_and_settle(&controller2.window, 390, 800);
        assert!(controller2.library.root.width() <= controller2.window.width());
        let tools = controller2
            .library
            .history
            .parent()
            .and_downcast::<gtk::Box>()
            .unwrap();
        assert_eq!(tools.orientation(), gtk::Orientation::Horizontal);
        assert!(
            descendants(&controller2.library.root)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
                .any(|s| s.min_content_height() == 80)
        );

        // Click Stop while first game is in flight: finishes cleanly without queuing game 2.
        controller2.library.assess_stop.emit_clicked();
        settle();
        assert!(!controller2.library.assess_stop.is_sensitive());
        release_tx.send(()).unwrap();
        until(|| controller2.batch.borrow().is_none() && !controller2.session.borrow().busy());
        settle();

        assert!(!batch_card.is_visible());
        assert!(controller2.library.assess_all.is_sensitive());
        assert!(
            controller2
                .session
                .borrow()
                .report("heroic-native-0123456789ab")
                .is_some()
        );
        assert!(
            controller2
                .session
                .borrow()
                .installation("lutris-native-0123456789ab")
                .is_none(),
            "Stopping mid-batch must not start subsequent games"
        );

        controller2.remove_source();
        controller2.history.finish();
        controller2.window.close();
        until(|| !controller2.window.is_visible());
        assert!(controller2.service.take().unwrap().finish_idle().is_ok());
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn appearance_theme_palettes_sync_and_render_cleanly() {
    on_gtk_thread(|| {
        struct StaticBackend;
        impl Backend for StaticBackend {
            fn discover(
                &mut self,
                observer: &mut AnalysisObserver<'_>,
            ) -> Result<DiscoveryReport, ServiceError> {
                observer(AnalysisStage::DiscoveringGames);
                Ok(multi_launcher_discovery())
            }
            fn assess(
                &mut self,
                _key: &str,
                observer: &mut AnalysisObserver<'_>,
            ) -> Result<AutomaticReport, ServiceError> {
                observer(AnalysisStage::CheckingGame);
                Ok(rich_steam_report())
            }
        }

        let temp = tempfile::tempdir().unwrap();
        let history = history::Service::with_store(Store::testing(
            temp.path().join("data"),
            temp.path().join("state"),
        ))
        .unwrap();
        let service = WorkspaceService::with_backend(StaticBackend).unwrap();
        let app = adw::Application::builder()
            .application_id("io.github.p1tcode.GameSetupAdvisor.ThemeTest")
            .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(None::<&gtk::gio::Cancellable>).unwrap();
        let controller = DesktopController::with_test_services(
            &app,
            "Display backend: X11",
            false,
            Some(service),
            Some(history),
        );

        until(|| {
            controller.window.is_mapped()
                && !controller.session.borrow().busy()
                && controller.library.assess_all.is_sensitive()
        });
        settle();

        assert_eq!(controller.theme.palette(), ThemePalette::MidnightTelemetry);
        let manager = adw::StyleManager::default();
        for scheme in [adw::ColorScheme::ForceDark, adw::ColorScheme::ForceLight] {
            controller.theme.set_color_scheme(scheme);
            for palette in ThemePalette::ALL {
                controller.theme.set_palette(palette);
                settle();
                assert_eq!(controller.theme.palette(), palette);
            }
        }
        controller
            .theme
            .set_color_scheme(adw::ColorScheme::ForceDark);
        controller
            .theme
            .set_palette(ThemePalette::MidnightTelemetry);
        resize_and_settle(&controller.window, 1280, 900);
        screenshot(&controller.window, "theme-midnight-dark-library.png");

        controller.theme.set_palette(ThemePalette::ObsidianCopper);
        settle();
        screenshot(&controller.window, "theme-copper-dark-library.png");

        controller.theme.set_palette(ThemePalette::CachyOsTeal);
        settle();
        screenshot(&controller.window, "theme-teal-dark-library.png");

        manager.set_color_scheme(adw::ColorScheme::Default);
        controller.remove_source();
        controller.history.finish();
        controller.window.close();
        until(|| !controller.window.is_visible());
        assert!(controller.service.take().unwrap().finish_idle().is_ok());
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn desktop_controller_restores_result_anchor_across_games_and_history_switches() {
    on_gtk_thread(|| {
        struct AnchorBackend {
            steam_calls: usize,
            block_steam: Option<mpsc::Sender<()>>,
            release_steam: Option<mpsc::Receiver<()>>,
        }
        impl Backend for AnchorBackend {
            fn discover(
                &mut self,
                observer: &mut AnalysisObserver<'_>,
            ) -> Result<DiscoveryReport, ServiceError> {
                observer(AnalysisStage::DiscoveringGames);
                Ok(multi_launcher_discovery())
            }

            fn assess(
                &mut self,
                key: &str,
                observer: &mut AnalysisObserver<'_>,
            ) -> Result<AutomaticReport, ServiceError> {
                observer(AnalysisStage::CheckingGame);
                if key == "steam-native-2183900-0123456789ab" {
                    self.steam_calls += 1;
                    if self.steam_calls == 2 {
                        if let Some(tx) = self.block_steam.take() {
                            let _ = tx.send(());
                        }
                        if let Some(rx) = self.release_steam.take() {
                            let _ = rx.recv_timeout(Duration::from_secs(10));
                        }
                    }
                    let mut report = rich_steam_report();
                    report.status = AnalysisStatus::Completed;
                    report.guard.state = GuardState::Completed;
                    report.guard.reason = None;
                    return Ok(report);
                }
                assert_eq!(key, "lutris-native-0123456789ab");
                let mut report = rich_steam_report();
                report.game = GameSummary {
                    key: "lutris-native-0123456789ab".into(),
                    title: "Cyberpunk 2077".into(),
                    instance: "lutris-native".into(),
                    build: None,
                };
                report.integration = Instance {
                    id: "lutris-native".into(),
                    launcher: Launcher::Lutris,
                    installation: InstallationKind::Native,
                    policy: IntegrationPolicy::Enabled,
                    detected: true,
                    format: "lutris-sqlite".into(),
                };
                report.status = AnalysisStatus::Completed;
                report.guard.state = GuardState::Completed;
                report.guard.reason = None;
                Ok(report)
            }
        }

        let temp = tempfile::tempdir().unwrap();
        let history = history::Service::with_store(Store::testing(
            temp.path().join("data"),
            temp.path().join("state"),
        ))
        .unwrap();
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let service = WorkspaceService::with_backend(AnchorBackend {
            steam_calls: 0,
            block_steam: Some(entered_tx),
            release_steam: Some(release_rx),
        })
        .unwrap();

        let app = adw::Application::builder()
            .application_id("io.github.p1tcode.GameSetupAdvisor.AnchorTest")
            .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(None::<&gtk::gio::Cancellable>).unwrap();
        let controller = DesktopController::with_test_services(
            &app,
            "Display backend: X11",
            false,
            Some(service),
            Some(history),
        );

        until(|| {
            controller.window.is_mapped()
                && !controller.session.borrow().busy()
                && controller.session.borrow().discovery().is_some()
        });
        resize_and_settle(&controller.window, 1280, 900);

        let steam_key = "steam-native-2183900-0123456789ab";
        let lutris_key = "lutris-native-0123456789ab";

        // 1. Open and assess Game A (Steam), select the second recommended item.
        controller
            .session
            .borrow_mut()
            .intent(SessionIntent::Activate(steam_key.into()));
        let steam_row = controller.session.borrow().selected().cloned().unwrap();
        controller.prepare(steam_row.clone());
        controller.assess.emit_clicked();
        until(|| !controller.session.borrow().busy() && controller.rendered.borrow().is_some());
        settle();

        let steam_report = controller
            .session
            .borrow()
            .installation(steam_key)
            .and_then(|s| s.viewed_result.as_ref())
            .and_then(|v| v.attempt().report())
            .cloned()
            .unwrap();
        let rec_ids: Vec<String> = steam_report
            .suggested_changes()
            .map(|s| s.detail.id.clone())
            .collect();
        assert!(rec_ids.len() >= 2);
        let second_id = rec_ids[1].clone();
        let second_headline = steam_report
            .suggested_changes()
            .nth(1)
            .unwrap()
            .headline(false)
            .to_owned();
        let keep_setting = steam_report
            .settings
            .iter()
            .find(|s| s.state == FindingState::Keep && s.reviewed_change().is_some())
            .cloned()
            .expect("Keep setting");
        let keep_id = keep_setting.detail.id.clone();

        assert!(controller.settings.select_advice_item(&second_id));
        settle();
        assert_eq!(
            controller.settings.selected_advice_item().as_deref(),
            Some(second_id.as_str())
        );

        // 2. Return to Library, open & assess Game B (Lutris), then switch back to Game A.
        controller.back.emit_clicked();
        until(|| {
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref()
                == Some("library")
        });
        assert_eq!(
            controller
                .session
                .borrow()
                .installation(steam_key)
                .unwrap()
                .view_anchor
                .item
                .as_deref(),
            Some(second_id.as_str())
        );

        controller
            .session
            .borrow_mut()
            .intent(SessionIntent::Activate(lutris_key.into()));
        let lutris_row = controller.session.borrow().selected().cloned().unwrap();
        controller.prepare(lutris_row);
        controller.assess.emit_clicked();
        until(|| !controller.session.borrow().busy() && controller.rendered.borrow().is_some());
        settle();

        // Switch back to Game A -> DesktopController::render_workspace must restore rec_ids[1] in UI.
        controller.back.emit_clicked();
        until(|| {
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref()
                == Some("library")
        });
        controller
            .session
            .borrow_mut()
            .intent(SessionIntent::Activate(steam_key.into()));
        controller.prepare(steam_row);
        settle();
        assert_eq!(
            controller.settings.selected_advice_item().as_deref(),
            Some(second_id.as_str()),
            "Switching Game A -> Game B -> Game A must restore second recommended item"
        );
        let detail_pane = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.has_css_class("gsa-detail-pane"))
            .expect("Detail pane");
        assert!(
            all_labels(&detail_pane)
                .iter()
                .any(|l| l == &second_headline),
            "Right Pane must render restored recommended item headline"
        );

        // 3. Select an Already good item on Game A, start a 2nd assessment, view previous while
        //    pending, finish 2nd assessment, then switch ViewNewResult -> ViewPreviousResult.
        assert!(controller.settings.select_advice_item(&keep_id));
        settle();
        assert_eq!(
            controller.settings.selected_advice_item().as_deref(),
            Some(keep_id.as_str())
        );

        controller.assess.emit_clicked();
        entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        settle();
        button_by_label(&controller.attempt.root, "View previous result").emit_clicked();
        settle();
        assert_eq!(
            controller.settings.selected_advice_item().as_deref(),
            Some(keep_id.as_str()),
            "ViewPreviousResult must restore Already good item"
        );
        let keep_exp = descendants(&controller.settings.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Expander>().ok())
            .find(|e| e.widget_name() == "already-good-expander")
            .expect("already-good-expander");
        assert!(keep_exp.is_expanded());
        let detail_pane = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.has_css_class("gsa-detail-pane"))
            .expect("Detail pane");
        assert!(all_labels(&detail_pane).iter().any(|l| l == "Keep"));

        // Finish 2nd assessment while viewing Attempt 1 -> ViewNewResult becomes available.
        release_tx.send(()).unwrap();
        until(|| !controller.session.borrow().busy());
        settle();
        button_by_label(&controller.attempt.root, "View new result").emit_clicked();
        settle();
        let new_rec_id = controller
            .session
            .borrow()
            .installation(steam_key)
            .and_then(|s| s.viewed_result.as_ref())
            .and_then(|v| v.attempt().report())
            .and_then(|r| r.suggested_changes().next())
            .map(|s| s.detail.id.clone())
            .expect("New finalized result first recommended item");
        assert_ne!(new_rec_id, rec_ids[0]);
        assert_eq!(
            controller.settings.selected_advice_item().as_deref(),
            Some(new_rec_id.as_str()),
            "New finalized result starts at first recommended item"
        );

        controller.remove_source();
        controller.history.finish();
        controller.window.close();
        until(|| !controller.window.is_visible());
        assert!(controller.service.take().unwrap().finish_idle().is_ok());
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn desktop_controller_back_pop_followed_immediately_by_prepare_settles_on_new_workspace() {
    on_gtk_thread(|| {
        struct PopRaceBackend;
        impl Backend for PopRaceBackend {
            fn discover(
                &mut self,
                observer: &mut AnalysisObserver<'_>,
            ) -> Result<DiscoveryReport, ServiceError> {
                observer(AnalysisStage::DiscoveringGames);
                Ok(multi_launcher_discovery())
            }

            fn assess(
                &mut self,
                _key: &str,
                observer: &mut AnalysisObserver<'_>,
            ) -> Result<AutomaticReport, ServiceError> {
                observer(AnalysisStage::CheckingGame);
                Ok(rich_steam_report())
            }
        }

        let gtk_settings = gtk::Settings::default().expect("GTK settings");
        let prev_animations = gtk_settings.is_gtk_enable_animations();
        gtk_settings.set_gtk_enable_animations(true);

        let temp = tempfile::tempdir().unwrap();
        let history = history::Service::with_store(Store::testing(
            temp.path().join("data"),
            temp.path().join("state"),
        ))
        .unwrap();
        let service = WorkspaceService::with_backend(PopRaceBackend).unwrap();

        let app = adw::Application::builder()
            .application_id("io.github.p1tcode.GameSetupAdvisor.PopRaceTest")
            .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(None::<&gtk::gio::Cancellable>).unwrap();
        let controller = DesktopController::with_test_services(
            &app,
            "Display backend: X11",
            false,
            Some(service),
            Some(history),
        );
        controller.nav.set_animate_transitions(true);

        until(|| {
            controller.window.is_mapped()
                && !controller.session.borrow().busy()
                && controller.session.borrow().discovery().is_some()
        });
        resize_and_settle(&controller.window, 1280, 900);

        let lutris_key = "lutris-native-0123456789ab";
        let steam_key = "steam-native-2183900-0123456789ab";

        let shown_count = Rc::new(Cell::new(0usize));
        {
            let shown_count = shown_count.clone();
            controller.workspace_page.connect_shown(move |_| {
                shown_count.set(shown_count.get() + 1);
            });
        }

        // 1. Open Lutris game workspace and wait for it to finish showing.
        let lutris_card = descendants(&controller.library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| {
                b.has_css_class("gsa-game-card")
                    && all_labels(b).iter().any(|t| t == "Cyberpunk 2077")
            })
            .expect("Lutris game card button");
        lutris_card.emit_clicked();
        until(|| {
            shown_count.get() >= 1
                && controller
                    .nav
                    .visible_page()
                    .and_then(|p| p.tag())
                    .as_deref()
                    == Some("workspace")
        });
        settle();
        assert_eq!(controller.workspace_title.title(), "Cyberpunk 2077");

        // 2. Trigger Back pop AND immediately activate Steam game without waiting for pop completion.
        let steam_card = descendants(&controller.library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| {
                b.has_css_class("gsa-game-card")
                    && all_labels(b).iter().any(|t| t == "Space Marine 2")
            })
            .expect("Steam game card button");
        let prev_shown = shown_count.get();
        controller.back.emit_clicked();
        steam_card.emit_clicked();

        // Allow any animated pop (~250ms) and workspace push to complete.
        until(|| {
            shown_count.get() > prev_shown
                && controller
                    .nav
                    .visible_page()
                    .and_then(|p| p.tag())
                    .as_deref()
                    == Some("workspace")
                && !controller.popping_workspace.get()
                && !controller.pending_workspace_push.get()
        });
        // Settle an extra 350ms so any late popped/animation callbacks would have fired.
        let extra = Instant::now() + Duration::from_millis(350);
        while Instant::now() < extra {
            while glib::MainContext::default().iteration(false) {}
            std::thread::sleep(Duration::from_millis(5));
        }

        assert_eq!(
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref(),
            Some("workspace"),
            "Window must settle on workspace_page rather than snapping back to Library"
        );
        assert!(
            !controller.session.borrow().library_visible(),
            "Session must not be reset to Library after deferred push"
        );
        assert_eq!(
            controller
                .session
                .borrow()
                .selected()
                .map(|s| s.key.as_str()),
            Some(steam_key)
        );
        assert_eq!(controller.workspace_title.title(), "Space Marine 2");
        assert_eq!(controller.workspace_page.title(), "Space Marine 2");
        assert!(!controller.popping_workspace.get());
        assert!(!controller.pending_workspace_push.get());

        // 3. Exercise the exact mid-pop window (after hiding / visible_page="library", before popped)
        //    by calling prepare(lutris_row) during visible_page_notify while workspace_page is popping.
        let lutris_row = controller
            .session
            .borrow()
            .installations()
            .iter()
            .find(|r| r.key == lutris_key)
            .cloned()
            .unwrap();
        let prev_shown = shown_count.get();
        let saw_deferred = Rc::new(Cell::new(false));
        let armed = Rc::new(Cell::new(true));
        {
            let weak = Rc::downgrade(&controller);
            let saw_deferred = saw_deferred.clone();
            let armed = armed.clone();
            let lutris_row = lutris_row.clone();
            controller.nav.connect_visible_page_notify(move |nav| {
                if armed.get()
                    && nav.visible_page().and_then(|p| p.tag()).as_deref() == Some("library")
                    && let Some(c) = weak.upgrade()
                {
                    armed.set(false);
                    assert!(
                        c.popping_workspace.get(),
                        "workspace_page must be marked mid-pop before popped fires"
                    );
                    c.session
                        .borrow_mut()
                        .intent(SessionIntent::Activate(lutris_key.into()));
                    c.prepare(lutris_row.clone());
                    assert!(
                        c.pending_workspace_push.get(),
                        "Mid-pop prepare() must defer workspace push until popped completes"
                    );
                    saw_deferred.set(true);
                }
            });
        }
        controller.nav.pop();
        assert!(
            saw_deferred.get(),
            "Expected mid-pop prepare() hook to execute during nav.pop()"
        );

        until(|| {
            shown_count.get() > prev_shown
                && controller
                    .nav
                    .visible_page()
                    .and_then(|p| p.tag())
                    .as_deref()
                    == Some("workspace")
                && !controller.popping_workspace.get()
                && !controller.pending_workspace_push.get()
        });
        let extra = Instant::now() + Duration::from_millis(350);
        while Instant::now() < extra {
            while glib::MainContext::default().iteration(false) {}
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref(),
            Some("workspace")
        );
        assert!(!controller.session.borrow().library_visible());
        assert_eq!(
            controller
                .session
                .borrow()
                .selected()
                .map(|s| s.key.as_str()),
            Some(lutris_key)
        );
        assert_eq!(controller.workspace_title.title(), "Cyberpunk 2077");
        assert_eq!(controller.workspace_page.title(), "Cyberpunk 2077");

        gtk_settings.set_gtk_enable_animations(prev_animations);
        controller.remove_source();
        controller.history.finish();
        controller.window.close();
        until(|| !controller.window.is_visible());
        assert!(controller.service.take().unwrap().finish_idle().is_ok());
    });
}
