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
    model::{AnalysisStatus, ComponentFamily, GpuVendor, SchemaVersion, SettingValue, Tool},
    snapshots::Store,
    versions::VersionLabel,
};
use std::{
    cell::Cell,
    collections::BTreeSet,
    sync::{OnceLock, mpsc},
};

mod attempts;
mod library_states;
mod navigation;
mod profiles_and_appearance;
mod unsaved_guards;
mod workspace_history;

static GTK_DISPATCH: OnceLock<mpsc::Sender<Box<dyn FnOnce() + Send>>> = OnceLock::new();
static LAST_GTK_PANIC: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub(super) fn on_gtk_thread<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> R {
    let sender = GTK_DISPATCH.get_or_init(|| {
        let prev_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if std::thread::current().name() == Some("desktop-gtk-test")
                && let Ok(mut slot) = LAST_GTK_PANIC.lock()
            {
                *slot = Some(info.to_string());
            }
            prev_hook(info);
        }));
        let (tx, rx) = mpsc::channel::<Box<dyn FnOnce() + Send>>();
        std::thread::Builder::new()
            .name("desktop-gtk-test".into())
            .spawn(move || {
                adw::init().expect("GTK display required");
                if let Some(settings) = gtk::Settings::default() {
                    settings.set_gtk_enable_animations(false);
                }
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
    if let Ok(mut slot) = LAST_GTK_PANIC.lock() {
        *slot = None;
    }
    let (done_tx, done_rx) = mpsc::sync_channel(1);
    sender
        .send(Box::new(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
            let _ = done_tx.send(result);
        }))
        .expect("GTK test thread alive");
    match done_rx.recv().expect("GTK test thread response") {
        Ok(value) => value,
        Err(payload) => {
            if let Some(detail) = LAST_GTK_PANIC.lock().ok().and_then(|mut s| s.take()) {
                panic!("GTK thread panic: {detail}");
            }
            std::panic::resume_unwind(payload);
        }
    }
}

pub(in crate::desktop) fn settle() {
    let until_time = Instant::now() + Duration::from_millis(180);
    while Instant::now() < until_time {
        while glib::MainContext::default().iteration(false) {}
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[track_caller]
pub(in crate::desktop) fn until(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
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

#[track_caller]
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

#[track_caller]
pub(in crate::desktop) fn resize_and_settle(
    window: &impl IsA<gtk::Window>,
    width: i32,
    height: i32,
) {
    let win = window.as_ref();
    win.set_default_size(width, height);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !(win.is_mapped()
        && (win.default_size().0 - width).abs() <= 20
        && (win.default_size().1 - height).abs() <= 20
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
    let mut report = gsa_advice::test_fixtures::space_marine_with_frame_generation();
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
    report.launch.chain.status = ChainStatus::Supported;
    report.launch.chain.wrappers = vec![Wrapper::Gamemode];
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
    report.inspection.binaries.extend([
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
    report.runner.selection = Some(RunnerSelection {
        name: "cachyos-10.0-slr".into(),
        source: "steam.global_mapping".into(),
        installation_found: true,
    });
    report.launch.facts.runner.family = ComponentFamily::CachyosProton;
    report.launch.facts.runner.version = VersionLabel::new("10.0.20260101-slr").unwrap();
    report
        .evidence
        .observations
        .push(gsa_collect::collection::Observation {
            source: "steam.launch_options".into(),
            method: gsa_collect::collection::Method::Configuration,
            kind: gsa_core::model::FactKind::Configured,
            sha256: Some("0".repeat(64)),
        });
    report.runner.capabilities = Some(RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec![
            "PROTON_USE_NTSYNC".into(),
            "PROTON_DLSS_UPGRADE".into(),
            "PROTON_DXVK_D3D8".into(),
            "PROTON_ENABLE_WAYLAND".into(),
            "PROTON_LOG".into(),
        ],
    });
    report.runner.app_defaults = Some(RunnerAppDefaults {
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
    gsa_collect::collection::proton_config::record(
        &mut report.configuration.proton,
        "PROTON_USE_OPTISCALER",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );
    gsa_collect::collection::proton_config::record(
        &mut report.configuration.proton,
        "PROTON_USE_NTSYNC",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );
    gsa_collect::collection::proton_config::record(
        &mut report.configuration.proton,
        "PROTON_PREFER_SDL",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );
    gsa_collect::collection::proton_config::record(
        &mut report.configuration.proton,
        "PROTON_USE_SDL",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );
    graphics_config::record(
        &mut report.configuration.graphics,
        "MESA_SHADER_CACHE_DISABLE",
        "true",
        "steam.launch_options",
        Selection::Configured,
    );
    graphics_config::record(
        &mut report.configuration.graphics,
        "DXVK_HUD",
        "fps",
        "steam.launch_options",
        Selection::Configured,
    );
    report.configuration.tools.insert(
        "goverlay.fgmod.export.PROTON_ENABLE_NVAPI".into(),
        SettingValue::Integer(1),
    );
    report.assessment.advice = Some(gsa_advice::advice::assess(&report, false).unwrap());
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
        settle();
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
    controller.window.destroy();
    settle();
    assert!(
        controller.quit_dialog.borrow().is_none(),
        "Idle close needs no confirmation"
    );
    assert!(controller.service.take().unwrap().finish_idle().is_ok());
}

#[test]
fn can_announce_on_requires_realized_dbus_and_enabled_a11y() {
    use std::ffi::OsStr;

    let dbus = Some(OsStr::new("unix:path=/run/user/1000/bus"));
    let empty_dbus = Some(OsStr::new(""));
    let a11y_none = Some(OsStr::new("none"));
    let a11y_atspi = Some(OsStr::new("atspi"));

    assert!(!can_announce_on(false, dbus, None));
    assert!(!can_announce_on(true, None, None));
    assert!(!can_announce_on(true, empty_dbus, None));
    assert!(!can_announce_on(true, dbus, a11y_none));
    assert!(can_announce_on(true, dbus, None));
    assert!(can_announce_on(true, dbus, a11y_atspi));
}
