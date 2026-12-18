use super::*;

pub(super) fn non_steam_launch_card_and_polish_checks() {
    // 1. Pre-assessment SettingsView exposes all 4 unified tabs without adw::StatusPage.
    let pre_assess = SettingsView::new();
    assert_eq!(pre_assess.visible_tab().as_deref(), Some("advice"));
    let stack = result_stack(&pre_assess);
    for tab in ["advice", "tweaks", "gamescope", "diagnostics"] {
        stack.set_visible_child_name(tab);
        let child = stack.visible_child().unwrap();
        assert!(
            descendants(&child)
                .into_iter()
                .all(|w| !w.is::<adw::StatusPage>()),
            "Pre-assessment tab {tab} must not embed adw::StatusPage"
        );
    }
    stack.set_visible_child_name("advice");

    // 2. Real Launcher::Faugus + Wrapper::Gamemode report must default Quick Apply to launcher
    //    mode (without %command%) and "Copy launch arguments", never "Copy Steam launch options".
    let mut faugus_capture = gsa_advice::test_fixtures::space_marine_with_frame_generation();
    faugus_capture.integration.launcher = collection::Launcher::Faugus;
    faugus_capture.integration.id = "faugus-native".into();
    faugus_capture.game.instance = "faugus-native".into();
    faugus_capture.game.key = "faugus-native-0123456789ab".into();
    faugus_capture.launch.chain.status = collection::ChainStatus::Supported;
    faugus_capture.launch.chain.wrappers = vec![collection::Wrapper::Gamemode];
    faugus_capture.system.host_capabilities = Some(collection::HostCapabilities {
        ntsync_device: true,
        ..Default::default()
    });
    faugus_capture.runner.capabilities = Some(collection::RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec!["PROTON_USE_NTSYNC".into()],
    });
    faugus_capture.launch.launcher_configuration =
        Some(collection::launcher_config::LauncherConfiguration {
            wine: None,
            environment_order: collection::launcher_config::EnvironmentOrder::FaugusGlobalLast,
            complete: true,
            launch_unresolved: false,
            controls: Vec::new(),
        });
    if let Some(ctx) = faugus_capture.assessment.advice_context.as_mut() {
        ctx.steam_app_id = None;
    }
    faugus_capture.assessment.advice =
        Some(gsa_advice::advice::assess(&faugus_capture, false).unwrap());
    let faugus_view = ReportView::project(faugus_capture, AttemptToken(202)).unwrap();
    let faugus_launch = faugus_view
        .suggested_launch
        .as_ref()
        .expect("Faugus suggested launch");
    assert!(faugus_launch.steam_command.is_none());
    assert!(faugus_launch.launcher_command.is_some());
    assert_eq!(
        faugus_launch.launcher_label.as_deref(),
        Some("Faugus Launch Arguments")
    );

    let faugus_settings = SettingsView::new();
    faugus_settings.render(&faugus_view, |_| {});
    let faugus_card = descendants(&faugus_settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "suggested-launch-options")
        .expect("Faugus suggested launch card");
    let faugus_cmd_exp = descendants(&faugus_card)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Expander>().ok())
        .find(|e| e.label().as_deref() == Some("View launch command"))
        .expect("Faugus View launch command expander");
    assert!(!faugus_cmd_exp.is_expanded());
    faugus_cmd_exp.set_expanded(true);
    let faugus_labels = all_labels(&faugus_card).join("\n");
    faugus_cmd_exp.set_expanded(false);
    assert!(
        faugus_labels.contains("Faugus Launch Arguments"),
        "{faugus_labels}"
    );
    assert!(
        !faugus_labels.contains("%command%"),
        "Faugus card must not display %command%: {faugus_labels}"
    );
    let faugus_buttons: Vec<(String, String)> = descendants(&faugus_card)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .map(|b| {
            (
                b.widget_name().to_string(),
                b.label().unwrap_or_default().to_string(),
            )
        })
        .collect();
    assert!(
        faugus_buttons
            .iter()
            .any(|(n, l)| n == "copy-launcher-command" && l == "Copy launch arguments"),
        "Expected Copy launch arguments button, got {faugus_buttons:?}"
    );
    assert!(
        !faugus_buttons
            .iter()
            .any(|(n, l)| n == "copy-steam-launch-options" || l == "Copy Steam launch options"),
        "Faugus card must not expose Copy Steam launch options: {faugus_buttons:?}"
    );

    // 3. Lutris without GSA profile items renders Lutris Environment Variables without %command% or Steam button.
    let lutris_launch = SuggestedLaunch {
        steam_command: Some("PROTON_USE_NTSYNC=1 gamemoderun %command%".into()),
        goverlay_env: Some("PROTON_USE_NTSYNC=1".into()),
        profile_items: Vec::new(),
        gsa_wrapper_active: false,
        gsa_setup_label: None,
        gsa_setup_command: None,
        gsa_setup_note: None,
        launcher_label: Some("Lutris Environment Variables".into()),
        launcher_command: Some("PROTON_USE_NTSYNC=1".into()),
        changes: vec!["Enable NTSYNC".into()],
    };
    let lutris_card = suggested_launch_card(&lutris_launch, "Lutris");
    let lutris_labels = all_labels(&lutris_card).join("\n");
    assert!(!lutris_labels.contains("%command%"), "{lutris_labels}");
    let lutris_buttons: Vec<String> = descendants(&lutris_card)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .map(|b| b.widget_name().to_string())
        .collect();
    assert_eq!(lutris_buttons, ["copy-launcher-env"]);
    assert!(
        descendants(&lutris_card)
            .into_iter()
            .all(|w| w.widget_name() != "quick-apply-primary-mode")
    );

    // 3a. Single-env-var Faugus must show Faugus | GSA Profile mode toggle and Copy launch arguments.
    let single_var_faugus = SuggestedLaunch {
        steam_command: None,
        goverlay_env: Some("PROTON_USE_NTSYNC=1".into()),
        profile_items: vec![ProfileItem {
            name: "PROTON_USE_NTSYNC".into(),
            value: Some("1".into()),
            scope: ProfileScopeAdvice::GlobalDefault,
            action: ProfileAction::Enable,
            scope_reason: "Host kernel supports NTSync",
        }],
        gsa_wrapper_active: false,
        gsa_setup_label: Some("Faugus → Edit game → Launch arguments".into()),
        gsa_setup_command: Some("gsa-run --game faugus-native-abcd --".into()),
        gsa_setup_note: Some("Paste this once into Launch arguments in Faugus.".into()),
        launcher_label: Some("Faugus Launch Arguments".into()),
        launcher_command: Some("PROTON_USE_NTSYNC=1".into()),
        changes: vec!["Set PROTON_USE_NTSYNC=1".into()],
    };
    let single_faugus_card = suggested_launch_card(&single_var_faugus, "Faugus");
    let single_faugus_primary = descendants(&single_faugus_card)
        .into_iter()
        .find(|w| w.widget_name() == "quick-apply-primary-mode")
        .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
        .expect("Faugus single-var primary mode toggle");
    assert_eq!(single_faugus_primary.label().as_deref(), Some("Faugus"));
    assert!(!single_faugus_primary.is_active());
    let single_faugus_gsa = descendants(&single_faugus_card)
        .into_iter()
        .find(|w| w.widget_name() == "quick-apply-gsa-mode")
        .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
        .expect("Faugus single-var GSA Profile mode toggle");
    assert!(single_faugus_gsa.is_active());
    let single_faugus_copy = descendants(&single_faugus_card)
        .into_iter()
        .find(|w| w.widget_name() == "copy-launcher-command")
        .and_then(|w| w.downcast::<gtk::Button>().ok())
        .expect("Faugus single-var Copy launch arguments button");
    assert_eq!(
        single_faugus_copy.label().as_deref(),
        Some("Copy launch arguments")
    );
    let single_faugus_win = adw::Window::builder()
        .default_width(500)
        .default_height(400)
        .content(&single_faugus_card)
        .build();
    single_faugus_win.present();
    crate::desktop::tests::until(|| single_faugus_win.is_mapped());
    settle();
    assert!(!single_faugus_copy.is_visible());
    single_faugus_primary.set_active(true);
    settle();
    assert!(single_faugus_copy.is_visible());
    single_faugus_gsa.set_active(true);
    settle();
    assert!(!single_faugus_copy.is_visible());
    single_faugus_win.close();
    settle();

    // 3b. Non-Steam launcher with wrapper-only steam_command fallback must never say Steam Launch Options.
    let lutris_wrapper_only = SuggestedLaunch {
        steam_command: Some("gamemoderun %command%".into()),
        goverlay_env: None,
        profile_items: Vec::new(),
        gsa_wrapper_active: false,
        gsa_setup_label: None,
        gsa_setup_command: None,
        gsa_setup_note: None,
        launcher_label: None,
        launcher_command: None,
        changes: vec!["Add gamemoderun wrapper".into()],
    };
    let lutris_fallback_card = suggested_launch_card(&lutris_wrapper_only, "Lutris");
    let fallback_labels = all_labels(&lutris_fallback_card).join("\n");
    assert!(
        !fallback_labels.contains("Steam Launch Options"),
        "Non-Steam fallback must not label as Steam Launch Options: {fallback_labels}"
    );
    let fallback_buttons: Vec<String> = descendants(&lutris_fallback_card)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .map(|b| b.widget_name().to_string())
        .collect();
    assert_eq!(fallback_buttons, ["copy-wrapper-launch-options"]);

    // 4. Changes-only SuggestedLaunch must not append an empty actions FlowBox.
    let empty_actions_launch = SuggestedLaunch {
        steam_command: None,
        goverlay_env: None,
        profile_items: Vec::new(),
        gsa_wrapper_active: false,
        gsa_setup_label: None,
        gsa_setup_command: None,
        gsa_setup_note: None,
        launcher_label: None,
        launcher_command: None,
        changes: vec!["Remove PROTON_LOG".into()],
    };
    let changes_only_card = suggested_launch_card(&empty_actions_launch, "Steam");
    assert!(
        descendants(&changes_only_card)
            .into_iter()
            .all(|w| !w.is::<gtk::FlowBox>() && !w.is::<gtk::Button>()),
        "Changes-only launch card must not append empty actions"
    );

    // 5. Assessed single-column Advice workspace must traverse focus smoothly across advice cards and Quick Apply.
    let test_win = adw::Window::builder()
        .default_width(1100)
        .default_height(800)
        .content(&faugus_settings.root)
        .build();
    test_win.present();
    settle();
    let details_btn = descendants(&faugus_settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "gsa-advice-card-details")
        .and_then(|w| w.downcast::<gtk::Button>().ok())
        .expect("Faugus advice card Details button");
    assert!(details_btn.grab_focus());
    settle();
    let mut visited_apply = false;
    for _ in 0..24 {
        let _ = test_win.child_focus(gtk::DirectionType::TabForward);
        settle();
        let focused = gtk::prelude::GtkWindowExt::focus(&test_win).expect("focused widget");
        if focused.widget_name() == "apply-to-gsa-profile" {
            visited_apply = true;
            break;
        }
    }
    assert!(
        visited_apply,
        "Forward Tab from Advice card must reach Quick Apply button"
    );
    test_win.close();
    settle();
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn diagnostics_panel_and_multi_launcher_launch_cards_cover_all_paths() {
    on_gtk_thread(|| {
        // 1. Rich Steam report inside ToastOverlay: Full diagnostics switch, rich DiagnosticsOverview,
        //    High/Medium/Low/Keep + Conditions + Undo + combined Steam + GOverlay clipboard & toasts.
        let mut steam_capture = crate::desktop::tests::rich_steam_report();
        steam_capture
            .inspection
            .anti_cheat_hints
            .push(collection::AntiCheatHint::BattlEye);
        steam_capture.assessment.advice =
            Some(gsa_advice::advice::assess(&steam_capture, false).unwrap());
        let steam_view = ReportView::project(steam_capture, AttemptToken(301)).unwrap();

        let settings = SettingsView::new();
        let opened = Rc::new(RefCell::new(None));
        let opened_sink = opened.clone();
        settings.render(&steam_view, move |d| {
            opened_sink.replace(Some(d));
        });

        let overlay = adw::ToastOverlay::new();
        overlay.set_child(Some(&settings.root));
        let window = adw::Window::builder()
            .default_width(1100)
            .default_height(850)
            .content(&overlay)
            .build();
        window.add_css_class("gsa-workspace");
        window.present();
        crate::desktop::tests::until(|| window.is_mapped());
        settle();

        // Check single-column Advice view has High + Medium + Low cards + collapsed Already good (Keep)
        // without inline Conditions/Undo clutter before expanding.
        let advice_page = &settings.advice_page;
        let advice_col = descendants(advice_page)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-advice-column")
            .expect("advice column");
        let advice_labels = all_labels(&advice_col).join("\n");
        assert!(!advice_labels.contains("Conditions: "), "{advice_labels}");
        assert!(!advice_labels.contains("Undo: "), "{advice_labels}");
        assert!(
            all_labels(&advice_col)
                .iter()
                .any(|l| l.starts_with("Already good (")),
            "Expected collapsed Already good disclosure in advice column"
        );
        assert!(
            descendants(&advice_col)
                .iter()
                .any(|w| w.has_css_class("gsa-advice-card") && w.has_css_class("gsa-high")),
            "Expected High priority advice card"
        );
        assert!(
            descendants(&advice_col)
                .iter()
                .any(|w| w.has_css_class("gsa-advice-card") && w.has_css_class("gsa-medium")),
            "Expected Medium priority advice card"
        );
        assert!(
            descendants(&advice_col)
                .iter()
                .any(|w| w.has_css_class("gsa-advice-card") && w.has_css_class("gsa-low")),
            "Expected Low priority advice card"
        );
        let keep_exp = descendants(&advice_col)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Expander>().ok())
            .find(|e| e.widget_name() == "already-good-expander")
            .expect("Expected Already good expander");
        assert!(!keep_exp.is_expanded());
        keep_exp.set_expanded(true);
        settle();
        assert!(
            descendants(&keep_exp)
                .iter()
                .any(|w| w.has_css_class("gsa-check-row") && w.has_css_class("gsa-good")),
            "Expected Keep checklist row inside Already good"
        );
        keep_exp.set_expanded(false);
        settle();

        // Verify Quick Apply GSA Profile (default) + Steam clipboard readback & ToastOverlay notifications
        let gsa_toggle = descendants(&advice_col)
            .into_iter()
            .find(|w| w.widget_name() == "quick-apply-gsa-mode")
            .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
            .expect("GSA Profile mode toggle");
        assert!(gsa_toggle.is_active());
        let primary_toggle = descendants(&advice_col)
            .into_iter()
            .find(|w| w.widget_name() == "quick-apply-primary-mode")
            .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
            .expect("Steam mode toggle");
        primary_toggle.set_active(true);
        settle();
        let copy_steam = descendants(&window)
            .into_iter()
            .find(|w| w.widget_name() == "copy-steam-launch-options")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .expect("Steam copy button");
        copy_steam.emit_clicked();
        crate::desktop::tests::until(|| {
            all_labels(&overlay)
                .iter()
                .any(|t| t == "Copied Steam launch options")
        });
        let clip_steam = read_clipboard_text(&copy_steam).unwrap_or_default();
        assert!(clip_steam.contains("%command%"), "{clip_steam}");

        gsa_toggle.set_active(true);
        settle();
        let setup_exp = descendants(&advice_col)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Expander>().ok())
            .find(|e| e.label().as_deref() == Some("One-time wrapper setup"))
            .expect("One-time wrapper setup expander");
        setup_exp.set_expanded(true);
        settle();
        let copy_setup = descendants(&window)
            .into_iter()
            .find(|w| w.widget_name() == "copy-gsa-setup-command")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .expect("Copy gsa-run setup button");
        copy_setup.emit_clicked();
        crate::desktop::tests::until(|| {
            all_labels(&overlay)
                .iter()
                .any(|t| t == "Copied gsa-run setup command")
        });
        let clip_setup = read_clipboard_text(&copy_setup).unwrap_or_default();
        assert!(
            clip_setup.contains("gsa-run") && !clip_setup.contains("--game"),
            "{clip_setup}"
        );

        // Switch to Diagnostics & Evidence tab -> verify 2x2 grid + all diagnostic fields + 1-col collapse
        settings.switch_tab("diagnostics");
        settle();
        assert_eq!(
            result_stack(&settings).visible_child_name().as_deref(),
            Some("diagnostics")
        );
        let diag_child = result_stack(&settings).visible_child().unwrap();
        let diag_grid = descendants(&diag_child)
            .into_iter()
            .find(|w| w.widget_name() == "diagnostics-grid")
            .and_then(|w| w.downcast::<gtk::Box>().ok())
            .expect("diagnostics 2x2 grid");
        assert!(!diag_grid.can_focus());
        let diag_rows: Vec<gtk::Box> = descendants(&diag_grid)
            .into_iter()
            .filter(|w| w.has_css_class("gsa-diag-row"))
            .filter_map(|w| w.downcast::<gtk::Box>().ok())
            .collect();
        assert_eq!(diag_rows.len(), 2);
        assert!(
            diag_rows
                .iter()
                .all(|r| r.orientation() == gtk::Orientation::Horizontal)
        );
        let diag_text = all_labels(&diag_child).join("\n");
        for expected in [
            "Game & Binaries",
            "Proton & Runner",
            "GPU & Vulkan",
            "Host Capabilities",
            "Direct3D 12 (D3D12)",
            "DLSS",
            "FSR",
            "XeSS",
            "Easy Anti-Cheat (EasyAntiCheat)",
            "BattlEye",
            "Anti-cheat present",
            "PROTON_USE_NTSYNC",
            "PROTON_DLSS_UPGRADE",
            "Protonfixes",
            "descriptor_heap",
            "Bundled (revision",
            "CachyOS",
            "ntsync: Available",
            "sched_ext: Available",
            "PipeWire: Available",
            "game-performance, gamemoderun, mangohud, gamescope",
            "NVIDIA GeForce RTX 5080",
            "VK_EXT_descriptor_heap",
            "VK_NV_low_latency2",
            "Active Settings",
            "Conflicts & Cleanup",
        ] {
            assert!(
                diag_text.contains(expected),
                "Missing {expected} in {diag_text}"
            );
        }
        window.set_default_size(390, 800);
        settle();
        assert!(
            diag_rows
                .iter()
                .all(|r| r.orientation() == gtk::Orientation::Vertical),
            "Diagnostics grid must collapse to 1 column at 390px"
        );
        for row in &diag_rows {
            let mut card = row.first_child();
            while let Some(child) = card {
                assert!(
                    !child.is_focusable(),
                    "Diagnostics card container must not be focusable"
                );
                assert!(
                    child.width() <= window.width(),
                    "Diagnostics card {} px exceeds narrow window {} px",
                    child.width(),
                    window.width()
                );
                card = child.next_sibling();
            }
        }
        window.set_default_size(1100, 850);
        settle();

        // Test DetailView::show with Keep setting & DetailContent::Evidence + #copy-evidence toast
        let keep_setting = steam_view
            .settings
            .iter()
            .find(|s| s.state == FindingState::Keep)
            .expect("Keep setting")
            .clone();
        let detail_view = crate::desktop::detail_view::DetailView::new();
        detail_view.show(
            &DetailContent::Setting {
                setting: Box::new(keep_setting),
                preview: false,
            },
            &window,
        );
        crate::desktop::tests::until(|| detail_view.root.is_mapped());
        settle();
        let detail_labels = all_labels(&detail_view.root).join("\n");
        assert!(detail_labels.contains("Setting"));
        assert!(
            detail_labels.contains("Recommended setup") || detail_labels.contains("Full evidence")
        );
        let evidence_exp = descendants(&detail_view.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Expander>().ok())
            .find(|e| e.label().as_deref() == Some("Full evidence & sources"))
            .unwrap();
        evidence_exp.set_expanded(true);
        settle();
        let copy_ev = descendants(&detail_view.root)
            .into_iter()
            .find(|w| w.widget_name() == "copy-evidence")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .unwrap();
        copy_ev.emit_clicked();
        settle();
        assert!(all_labels(&detail_view.root).iter().any(|t| t == "Copied"));
        let ev_clip = read_clipboard_text(&copy_ev).unwrap_or_default();
        assert!(!ev_clip.is_empty());
        button_by_label(&window, "Close details").emit_clicked();
        crate::desktop::tests::until(|| !detail_view.root.is_mapped());

        // Also test DetailContent::Evidence directly via DetailView::show
        let ev_row = steam_view.binaries.first().cloned().unwrap_or(EvidenceRow {
            id: "ev-1".into(),
            title: "Binary evidence".into(),
            facts: vec!["PE32+ X86_64".into()],
        });
        detail_view.show(&DetailContent::Evidence(ev_row), &window);
        crate::desktop::tests::until(|| detail_view.root.is_mapped());
        settle();
        let copy_ev_2 = descendants(&detail_view.root)
            .into_iter()
            .find(|w| w.widget_name() == "copy-evidence")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .unwrap();
        copy_ev_2.emit_clicked();
        settle();
        assert!(all_labels(&detail_view.root).iter().any(|t| t == "Copied"));
        button_by_label(&window, "Close details").emit_clicked();
        crate::desktop::tests::until(|| !detail_view.root.is_mapped());

        // 2. Diagnostics panel edge cases + Pango markup safety (& < >)
        let mut edge_view = ReportView::project(
            crate::desktop::tests::rich_steam_report(),
            AttemptToken(302),
        )
        .unwrap();
        edge_view.diagnostics.game.binary_scan_complete = false;
        edge_view.diagnostics.runner.selection_found = false;
        edge_view.diagnostics.runner.selection_name = Some("Proton & <Experimental>".into());
        edge_view.diagnostics.runner.script_scanned = false;
        edge_view.diagnostics.runner.supported_proton_vars.clear();
        edge_view.diagnostics.system.gpus = vec![
            GpuDiagnostic {
                vendor: "AMD",
                pci_device: "744c".into(),
                model_name: Some("Radeon & <RX> 7900".into()),
                kernel_driver: Some("amdgpu"),
                kernel_driver_version: None,
                vulkan_driver: Some("RADV"),
                vulkan_driver_version: Some("25.1".into()),
                vulkan_api_version: Some("1.4.300".into()),
                is_hardware: true,
                ext_descriptor_heap: false,
                ext_descriptor_buffer: false,
                ext_nv_low_latency2: false,
            },
            GpuDiagnostic {
                vendor: "Intel",
                pci_device: "56a0".into(),
                model_name: None,
                kernel_driver: None,
                kernel_driver_version: None,
                vulkan_driver: None,
                vulkan_driver_version: None,
                vulkan_api_version: None,
                is_hardware: true,
                ext_descriptor_heap: false,
                ext_descriptor_buffer: false,
                ext_nv_low_latency2: false,
            },
            GpuDiagnostic {
                vendor: "Other",
                pci_device: "0001".into(),
                model_name: Some("llvmpipe".into()),
                kernel_driver: None,
                kernel_driver_version: None,
                vulkan_driver: None,
                vulkan_driver_version: None,
                vulkan_api_version: None,
                is_hardware: false,
                ext_descriptor_heap: false,
                ext_descriptor_buffer: false,
                ext_nv_low_latency2: false,
            },
        ];
        edge_view.diagnostics.settings_summary.withheld = true;
        let edge_panel = overview::diagnostics_panel(&edge_view);
        let edge_labels = all_labels(&edge_panel).join("\n");
        assert!(edge_labels.contains("Scan incomplete"));
        assert!(edge_labels.contains("Not found"));
        assert!(edge_labels.contains("Runner script not scanned"));
        assert!(edge_labels.contains("Advice withheld"));
        assert!(edge_labels.contains("Proton & <Experimental>"));
        assert!(edge_labels.contains("Radeon & <RX> 7900"));
        let gpu_expanders: Vec<adw::ExpanderRow> = descendants(&edge_panel)
            .into_iter()
            .filter_map(|w| w.downcast::<adw::ExpanderRow>().ok())
            .filter(|e| {
                let s = e.subtitle();
                s.contains("AMD") || s.contains("Intel") || s.contains("Other")
            })
            .collect();
        assert_eq!(gpu_expanders.len(), 3);
        assert!(gpu_expanders.iter().all(|e| !e.is_expanded()));

        edge_view.diagnostics.system.gpus.clear();
        let no_gpu_panel = overview::diagnostics_panel(&edge_view);
        assert!(
            all_labels(&no_gpu_panel)
                .join("\n")
                .contains("No GPU or Vulkan probe data")
        );

        // 3. Multi-launcher ReportView::project -> SettingsView -> ToastOverlay + Clipboard readback
        //    for Faugus, Lutris, Heroic, and Wrapper-fallback
        for (launcher, id, instance_id, format, expected_btn, expected_toast, forbid_cmd) in [
            (
                collection::Launcher::Faugus,
                "faugus-native",
                "faugus-native",
                "faugus-ini",
                "copy-launcher-command",
                "Copied launch arguments",
                true,
            ),
            (
                collection::Launcher::Lutris,
                "lutris-native",
                "lutris-native",
                "lutris-sqlite",
                "copy-launcher-env",
                "Copied Lutris environment variables",
                true,
            ),
            (
                collection::Launcher::Heroic,
                "heroic-native",
                "heroic-native",
                "heroic-json",
                "copy-launcher-env",
                "Copied Heroic environment variables",
                true,
            ),
        ] {
            let mut r = crate::desktop::tests::rich_steam_report();
            r.integration = collection::Instance {
                id: instance_id.into(),
                launcher,
                installation: collection::InstallationKind::Native,
                policy: collection::IntegrationPolicy::Enabled,
                detected: true,
                format: format.into(),
            };
            r.game.instance = instance_id.into();
            r.game.key = format!("{id}-0123456789ab");
            r.launch.launcher_configuration =
                Some(collection::launcher_config::LauncherConfiguration {
                    wine: None,
                    environment_order:
                        collection::launcher_config::EnvironmentOrder::FaugusGlobalLast,
                    complete: true,
                    launch_unresolved: false,
                    controls: Vec::new(),
                });
            if let Some(ctx) = r.assessment.advice_context.as_mut() {
                ctx.steam_app_id = None;
            }
            r.assessment.advice = Some(gsa_advice::advice::assess(&r, false).unwrap());
            let projected = ReportView::project(r, AttemptToken(310)).unwrap();
            assert!(projected.suggested_launch.is_some());

            let launcher_settings = SettingsView::new();
            launcher_settings.render(&projected, |_| {});
            let l_overlay = adw::ToastOverlay::new();
            l_overlay.set_child(Some(&crate::desktop::scroll(&launcher_settings.root)));
            let l_win = adw::Window::builder()
                .default_width(960)
                .default_height(700)
                .content(&l_overlay)
                .build();
            l_win.add_css_class("gsa-workspace");
            l_win.present();
            crate::desktop::tests::until(|| l_win.is_mapped());
            settle();

            if let Some(primary_toggle) = descendants(&l_win)
                .into_iter()
                .find(|w| w.widget_name() == "quick-apply-primary-mode")
                .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
            {
                primary_toggle.set_active(true);
                settle();
            }
            let btn = descendants(&l_win)
                .into_iter()
                .find(|w| w.widget_name() == expected_btn)
                .and_then(|w| w.downcast::<gtk::Button>().ok())
                .unwrap_or_else(|| panic!("Missing {expected_btn} for {launcher:?}"));
            btn.emit_clicked();
            settle();
            let clip = read_clipboard_text(&btn).unwrap_or_default();
            assert!(!clip.is_empty());
            if forbid_cmd {
                assert!(!clip.contains("%command%"), "{clip}");
            }
            assert!(
                all_labels(&l_overlay).iter().any(|t| t == expected_toast),
                "Missing toast {expected_toast:?} for {launcher:?}"
            );
            l_win.close();
            settle();
        }

        // Wrapper-fallback toast + clipboard
        let wrapper_card = suggested_launch_card(
            &SuggestedLaunch {
                steam_command: Some("gamemoderun %command%".into()),
                goverlay_env: None,
                profile_items: Vec::new(),
                gsa_wrapper_active: false,
                gsa_setup_label: None,
                gsa_setup_command: None,
                gsa_setup_note: None,
                launcher_label: None,
                launcher_command: None,
                changes: vec!["Add gamemoderun wrapper".into()],
            },
            "Lutris",
        );
        let w_overlay = adw::ToastOverlay::new();
        w_overlay.set_child(Some(&wrapper_card));
        let w_win = adw::Window::builder()
            .default_width(700)
            .default_height(400)
            .content(&w_overlay)
            .build();
        w_win.add_css_class("gsa-workspace");
        w_win.present();
        crate::desktop::tests::until(|| w_win.is_mapped());
        settle();
        let w_btn = descendants(&w_win)
            .into_iter()
            .find(|w| w.widget_name() == "copy-wrapper-launch-options")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .unwrap();
        w_btn.emit_clicked();
        settle();
        assert_eq!(
            read_clipboard_text(&w_btn).as_deref(),
            Some("gamemoderun %command%")
        );
        assert!(
            all_labels(&w_overlay)
                .iter()
                .any(|t| t == "Copied launch options")
        );
        w_win.close();
        settle();

        // 4. Overlapping settings section on Advice tab
        let overlap_view =
            ReportView::project(gsa_workspace::overlap_example(), AttemptToken(320)).unwrap();
        let overlap_settings = SettingsView::new();
        overlap_settings.render(&overlap_view, |_| {});
        assert!(
            all_labels(&overlap_settings.root)
                .iter()
                .any(|t| t == "Overlapping settings")
        );

        window.close();
        settle();
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn disable_gsa_run_and_restore_backup_run_via_spawn_blocking_and_reassess() {
    use crate::desktop::tests::until;
    on_gtk_thread(|| {
        let tmp = tempfile::tempdir().unwrap();
        let game_yaml = tmp.path().join("lutris/games/sample.yml");
        let system_yaml = tmp.path().join("lutris/system.yml");
        std::fs::create_dir_all(game_yaml.parent().unwrap()).unwrap();
        std::fs::write(&game_yaml, "game:\n  exe: /games/S/s.exe\n").unwrap();

        let target = gsa_actions::launcher_setup::LauncherTarget::Lutris {
            game_yaml: game_yaml.clone(),
            system_yaml,
        };
        gsa_actions::launcher_setup::enable_gsa_run(
            &target,
            gsa_actions::launcher_setup::LauncherWriteScope::PerGame,
        )
        .unwrap();
        assert!(
            std::fs::read_to_string(&game_yaml)
                .unwrap()
                .contains("gsa-run")
        );

        let mut capture = gsa_advice::test_fixtures::space_marine_with_frame_generation();
        capture.integration.launcher = collection::Launcher::Lutris;
        capture.integration.id = "lutris-native".into();
        capture.game.instance = "lutris-native".into();
        capture.game.key = "lutris-native-0123456789ab".into();
        capture.launch.chain.status = collection::ChainStatus::Supported;
        capture.launch.chain.wrappers = vec![collection::Wrapper::GsaRun];
        let view = ReportView::project(capture, AttemptToken(321)).unwrap();

        let overlay = adw::ToastOverlay::new();
        let settings = SettingsView::new();
        overlay.set_child(Some(&settings.root));
        let window = adw::Window::builder()
            .default_width(960)
            .default_height(780)
            .content(&overlay)
            .build();
        window.add_css_class("gsa-workspace");
        window.present();
        until(|| window.is_mapped());
        settle();

        let reassess_count = std::rc::Rc::new(std::cell::Cell::new(0usize));
        let r_cb = reassess_count.clone();
        settings.render_with_recheck(
            &view,
            |_| {},
            None,
            Some(std::rc::Rc::new(move || {
                r_cb.set(r_cb.get() + 1);
            })),
            None,
            Some(target.clone()),
            None,
        );
        settle();

        let disable_btn = descendants(&settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-status-disable-launcher")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .expect("gsa-status-disable-launcher button");
        disable_btn.emit_clicked();
        until(|| {
            descendants(&window)
                .into_iter()
                .filter_map(|w| w.downcast::<adw::AlertDialog>().ok())
                .any(|d| d.is_mapped())
        });
        let alert = descendants(&window)
            .into_iter()
            .filter_map(|w| w.downcast::<adw::AlertDialog>().ok())
            .find(|d| d.is_mapped())
            .unwrap();
        settle();
        button_by_label(&alert, "Disable gsa-run").emit_clicked();
        until(|| reassess_count.get() == 1 && !alert.is_mapped());
        assert!(
            !std::fs::read_to_string(&game_yaml)
                .unwrap()
                .contains("gsa-run")
        );

        until(|| {
            descendants(&settings.root)
                .into_iter()
                .any(|w| w.widget_name() == "gsa-status-restore-backup")
        });
        let restore_btn = descendants(&settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-status-restore-backup")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .expect("gsa-status-restore-backup button");
        restore_btn.emit_clicked();
        until(|| {
            descendants(&window)
                .into_iter()
                .filter_map(|w| w.downcast::<adw::AlertDialog>().ok())
                .any(|d| {
                    d.is_mapped()
                        && d.heading()
                            .as_deref()
                            .is_some_and(|h| h.contains("Restore"))
                })
        });
        let restore_alert = descendants(&window)
            .into_iter()
            .filter_map(|w| w.downcast::<adw::AlertDialog>().ok())
            .find(|d| {
                d.is_mapped()
                    && d.heading()
                        .as_deref()
                        .is_some_and(|h| h.contains("Restore"))
            })
            .unwrap();
        settle();
        button_by_label(&restore_alert, "Restore backup").emit_clicked();
        until(|| reassess_count.get() == 2);
        assert!(
            std::fs::read_to_string(&game_yaml)
                .unwrap()
                .contains("gsa-run")
        );

        window.close();
        settle();
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn keep_only_profile_items_hide_stage_all_and_quick_apply_buttons() {
    on_gtk_thread(|| {
        let mut capture = crate::desktop::tests::rich_steam_report();
        capture.assessment.advice = Some(gsa_advice::advice::assess(&capture, false).unwrap());
        let mut view = ReportView::project(capture, AttemptToken(321)).unwrap();
        view.suggested_launch = Some(SuggestedLaunch {
            steam_command: Some(
                "PROTON_LOCAL_SHADER_CACHE=1 game-performance gsa-run %command%".into(),
            ),
            goverlay_env: Some("PROTON_LOCAL_SHADER_CACHE=1".into()),
            profile_items: vec![
                ProfileItem {
                    name: "PROTON_LOCAL_SHADER_CACHE".into(),
                    value: Some("1".into()),
                    action: ProfileAction::Keep,
                    scope: ProfileScopeAdvice::GlobalDefault,
                    scope_reason: "Already active",
                },
                ProfileItem {
                    name: "game-performance".into(),
                    value: None,
                    action: ProfileAction::Keep,
                    scope: ProfileScopeAdvice::GlobalDefault,
                    scope_reason: "Already active",
                },
            ],
            gsa_wrapper_active: true,
            gsa_setup_label: None,
            gsa_setup_command: Some("gsa-run %command%".into()),
            gsa_setup_note: None,
            launcher_label: Some("Steam Launch Options".into()),
            launcher_command: Some(
                "PROTON_LOCAL_SHADER_CACHE=1 game-performance gsa-run %command%".into(),
            ),
            changes: vec![
                "Verified baseline: keep PROTON_LOCAL_SHADER_CACHE=1".into(),
                "Verified baseline: keep game-performance wrapper".into(),
            ],
        });

        let settings = SettingsView::new();
        settings.render(&view, |_| {});
        settle();

        assert!(
            all_labels(&settings.advice_page)
                .iter()
                .any(|t| t.starts_with("RECOMMENDED MANUAL CHANGES")),
            "expected RECOMMENDED MANUAL CHANGES header for non-stageable recommendations"
        );
        assert!(
            !descendants(&settings.advice_page)
                .into_iter()
                .any(|w| w.widget_name() == "gsa-stage-all-recommended"),
            "Stage all must stay hidden when only Keep baseline items exist"
        );
        assert!(
            !descendants(&settings.advice_page)
                .into_iter()
                .any(|w| w.widget_name() == "gsa-compact-quick-apply"),
            "Quick apply must stay hidden when only Keep baseline items exist"
        );
        assert!(
            !descendants(&settings.advice_page)
                .into_iter()
                .any(|w| w.widget_name() == "inspector-stage-unavailable"),
            "Manual recommendations must not render a misleading disabled Stage button"
        );
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn goverlay_global_removal_card_surfaces_source_and_inline_hint() {
    on_gtk_thread(|| {
        use gsa_collect::collection::{
            Gpu, HostCapabilities, Method, Observation, environment::GoverlayScope,
            graphics_config, pacing::Selection,
        };
        use gsa_core::model::{FactKind, GpuVendor};

        let mut capture = gsa_advice::test_fixtures::defaults_clean();
        capture.system.host_capabilities = Some(HostCapabilities::default());
        capture.launch.goverlay_profiles = gsa_advice::test_fixtures::goverlay_profile_example()
            .launch
            .goverlay_profiles;
        capture.launch.goverlay_profiles[0].scope = GoverlayScope::Global;
        capture.evidence.observations.push(Observation {
            source: "goverlay.selected_config".into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some("0".repeat(64)),
        });
        capture.system.gpus = vec![Gpu {
            vendor: GpuVendor::Nvidia,
            pci_device: "2c02".into(),
            name: None,
            driver: Some("nvidia".into()),
            driver_version: Some("620.85.02".into()),
        }];
        graphics_config::record(
            &mut capture.configuration.graphics,
            "MESA_SHADER_CACHE_MAX_SIZE",
            "12G",
            "goverlay.selected_config",
            Selection::Configured,
        );
        capture.assessment.advice = Some(gsa_advice::advice::assess(&capture, false).unwrap());

        let view = ReportView::project(capture, AttemptToken(322)).unwrap();
        let settings = SettingsView::new();
        settings.render(&view, |_| {});
        settle();

        let labels = all_labels(&settings.advice_page);
        assert!(
            labels
                .iter()
                .any(|t| t == "From: GOverlay · Global profile"),
            "expected prominent top source pill From: GOverlay · Global profile; got {labels:?}"
        );
        assert!(
            labels.iter().any(|t| t == "GOverlay · Global profile"),
            "expected Current tile header to display GOverlay · Global profile; got {labels:?}"
        );
        assert!(
            labels
                .iter()
                .any(|t| t == "Remove MESA_SHADER_CACHE_MAX_SIZE from GOverlay global profile"),
            "expected Recommended tile to name GOverlay global profile; got {labels:?}"
        );
        assert!(
            labels.iter().any(|t| {
                t == "Set in GOverlay global profile — remove it in GOverlay to fix all games, or enable gsa-run to override for this game only."
            }),
            "expected inline GOverlay guidance note on card; got {labels:?}"
        );
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn overlapping_and_conflicting_sources_render_outside_details_on_advice_and_overlap_cards() {
    on_gtk_thread(|| {
        use gsa_collect::collection::{
            Gpu, HostCapabilities, Method, Observation, environment::GoverlayScope,
            graphics_config, pacing::Selection, proton_config,
        };
        use gsa_core::model::{FactKind, GpuVendor};

        let mut capture = gsa_advice::test_fixtures::defaults_clean();
        capture.system.host_capabilities = Some(HostCapabilities::default());
        capture.launch.goverlay_profiles = gsa_advice::test_fixtures::goverlay_profile_example()
            .launch
            .goverlay_profiles;
        capture.launch.goverlay_profiles[0].scope = GoverlayScope::Global;
        capture.evidence.observations.push(Observation {
            source: "goverlay.selected_config".into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some("0".repeat(64)),
        });
        capture.system.gpus = vec![Gpu {
            vendor: GpuVendor::Nvidia,
            pci_device: "2c02".into(),
            name: None,
            driver: Some("nvidia".into()),
            driver_version: Some("620.85.02".into()),
        }];
        graphics_config::record(
            &mut capture.configuration.graphics,
            "MESA_SHADER_CACHE_MAX_SIZE",
            "12G",
            "goverlay.selected_config",
            Selection::Configured,
        );
        graphics_config::record(
            &mut capture.configuration.graphics,
            "MESA_SHADER_CACHE_MAX_SIZE",
            "4G",
            "gsa.global",
            Selection::Configured,
        );
        proton_config::record(
            &mut capture.configuration.proton,
            "PROTON_LOCAL_SHADER_CACHE",
            "1",
            "goverlay.selected_config",
            Selection::Configured,
        );
        proton_config::record(
            &mut capture.configuration.proton,
            "PROTON_LOCAL_SHADER_CACHE",
            "1",
            "gsa.global",
            Selection::Configured,
        );
        capture.assessment.advice = Some(gsa_advice::advice::assess(&capture, false).unwrap());

        let view = ReportView::project(capture, AttemptToken(323)).unwrap();
        let settings = SettingsView::new();
        settings.render(&view, |_| {});
        settle();

        let labels = all_labels(&settings.advice_page);
        assert!(
            labels
                .iter()
                .any(|t| t == "Conflict: GOverlay · Global profile vs GSA · Global profile"),
            "expected Conflict source pill on advice card; got {labels:?}"
        );
        assert!(
            labels.iter().any(|t| {
                t == "Conflicting values across 2 sources: GOverlay · Global profile (=12G) → GSA · Global profile (=4G) [active]. Changing or removing it in only one source leaves the other active."
            }),
            "expected conflicting-sources callout on advice card; got {labels:?}"
        );
        assert!(
            labels
                .iter()
                .any(|t| t == "Overlap: GOverlay · Global profile + GSA · Global profile"),
            "expected Overlap source pill on overlapping settings card; got {labels:?}"
        );
        assert!(
            labels.iter().any(|t| {
                t == "Set in 2 sources: GOverlay · Global profile (=1) → GSA · Global profile (=1) [active]. Keep it in one source to avoid confusion."
            }),
            "expected overlapping-sources callout on overlap card; got {labels:?}"
        );
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn no_advice_summary_notes_when_both_gsa_and_goverlay_affect_the_game() {
    on_gtk_thread(|| {
        use gsa_collect::collection::{Wrapper, environment::GoverlayScope};

        let mut capture = gsa_advice::test_fixtures::defaults_clean();
        capture.launch.chain.wrappers = vec![Wrapper::Goverlay, Wrapper::GsaRun];
        capture.launch.goverlay_profiles = gsa_advice::test_fixtures::goverlay_profile_example()
            .launch
            .goverlay_profiles;
        capture.launch.goverlay_profiles[0].scope = GoverlayScope::Global;
        capture.assessment.advice = Some(gsa_advice::advice::assess(&capture, false).unwrap());

        let mut view = ReportView::project(capture, AttemptToken(324)).unwrap();
        // Ensure zero actionable advice/overlap items so the empty/Already good summary card renders.
        view.settings
            .retain(|s| !s.state.actionable() && s.state != FindingState::Overlap);
        if let Some(launch) = &mut view.suggested_launch {
            launch.gsa_wrapper_active = true;
            launch.profile_items.clear();
        } else {
            view.suggested_launch = Some(SuggestedLaunch {
                steam_command: Some("gsa-run %command%".into()),
                goverlay_env: None,
                profile_items: Vec::new(),
                gsa_wrapper_active: true,
                gsa_setup_label: None,
                gsa_setup_command: Some("gsa-run %command%".into()),
                gsa_setup_note: None,
                launcher_label: None,
                launcher_command: None,
                changes: Vec::new(),
            });
        }

        let settings = SettingsView::new();
        settings.render(&view, |_| {});
        settle();

        let labels = all_labels(&settings.advice_page);
        assert!(
            labels.iter().any(|t| {
                t == "Multiple active sources: This game is affected by both GameSetupAdvisor (gsa-run) and GOverlay · Global profile. Settings from both sources apply at launch."
            }),
            "expected multi-source note inside Already good/empty summary card; got {labels:?}"
        );
    });
}
