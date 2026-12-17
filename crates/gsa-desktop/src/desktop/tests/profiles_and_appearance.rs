use super::*;
use crate::desktop::library_view::{LibrarySort, LibraryViewMode};

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn unified_workspace_unlocks_unassessed_tabs_and_exports_diagnostics() {
    on_gtk_thread(|| {
        let settings = crate::desktop::settings_view::SettingsView::new();
        let stack = descendants(&settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "workspace-tabs")
            .and_then(|w| w.downcast::<adw::ViewStack>().ok())
            .expect("workspace-tabs ViewStack");
        assert_eq!(stack.pages().n_items(), 4);
        assert_eq!(settings.visible_tab().as_deref(), Some("advice"));

        // Unassessed game immediately unlocks Tweaks & Gamescope tabs and exposes single "Assess Setup" CTA
        let assessed = Rc::new(Cell::new(false));
        let assessed_c = assessed.clone();
        let steam_inst = InstallationView {
            key: "steam-native-2183900-0123456789ab".into(),
            title: "Space Marine 2".into(),
            launcher: "Steam",
            kind: "Native Steam",
            manual_profile: None,
            cover: None,
        };
        settings.clear_report_with_context(crate::desktop::settings_view::UnassessedContext {
            installation: steam_inst,
            lookup: None,
            launcher_target: None,
            on_assess: Some(Rc::new(move || assessed_c.set(true))),
            on_detail: None,
            on_saved: None,
        });
        settle();

        let ready_labels: Vec<_> = all_labels(&settings.root)
            .into_iter()
            .filter(|l| l == "Ready to assess")
            .collect();
        assert_eq!(
            ready_labels.len(),
            1,
            "Ready to assess must not be duplicated on unassessed Advice view"
        );

        let assess_cta = descendants(&settings.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.widget_name() == "empty-state-assess")
            .expect("empty-state-assess pill CTA");
        assert!(assess_cta.has_css_class("suggested-action"));
        assert!(assess_cta.has_css_class("pill"));
        assess_cta.emit_clicked();
        assert!(assessed.get());

        settings.switch_tab("tweaks");
        settle();
        assert!(
            descendants(&settings.root)
                .into_iter()
                .any(|w| w.widget_name() == "gsa-tweaks-catalog"),
            "Tweaks catalog must be unlocked before running Assess"
        );
        settings.switch_tab("gamescope");
        settle();
        assert!(
            descendants(&settings.root)
                .into_iter()
                .any(|w| w.widget_name() == "gsa-gamescope-panel"),
            "Gamescope panel must be unlocked before running Assess"
        );

        settings.switch_tab("diagnostics");
        settle();
        assert!(
            descendants(&settings.root)
                .into_iter()
                .any(|w| w.widget_name() == "export-diagnostics-bundle"),
            "Export Diagnostics Bundle button must appear in Diagnostics & Evidence tab"
        );

        let tmp = tempfile::tempdir().unwrap();
        let exported = crate::desktop::settings_view::export_diagnostics_to_dir(
            tmp.path(),
            &["game=Space Marine 2".into()],
        )
        .expect("export_diagnostics_to_dir succeeds");
        assert!(exported.exists());
        assert_eq!(
            exported.file_name().and_then(|n| n.to_str()),
            Some("gsa-diagnostics.json")
        );

        // Inspector 1-click Stage / Apply buttons appear on assessed recommendations
        let rich = ReportView::project(rich_steam_report(), AttemptToken(512)).unwrap();
        settings.render_with_recheck(&rich, |_| {}, None, Some(Rc::new(|| {})), None, None, None);
        settle();
        let stage_btn = descendants(&settings.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.widget_name() == "inspector-stage-tweak")
            .expect("1-click Stage in Tweaks button in inspector");
        assert!(
            descendants(&settings.root)
                .into_iter()
                .any(|w| w.widget_name() == "inspector-apply-tweak"),
            "1-click Apply… button must appear in inspector"
        );
        assert!(!settings.has_unsaved_edits());
        stage_btn.emit_clicked();
        settle();
        assert!(settings.has_unsaved_edits());
        settings.discard_unsaved_edits();
        settle();
        assert!(!settings.has_unsaved_edits());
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
        controller.window.destroy();
        settle();
        assert!(controller.service.take().unwrap().finish_idle().is_ok());
    });
}

#[test]
fn desktop_preferences_roundtrip_and_invalid_json_fallback() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("desktop.json");
    assert_eq!(
        DesktopPreferences::load_from(&path),
        DesktopPreferences::default()
    );

    std::fs::write(&path, "{not valid json").unwrap();
    assert_eq!(
        DesktopPreferences::load_from(&path),
        DesktopPreferences::default()
    );

    let prefs = DesktopPreferences {
        color_scheme: "dark".into(),
        palette: "cachyos-teal".into(),
        library_sort: "recent".into(),
        library_view_mode: "list".into(),
        default_tweaks_filter: "compatible".into(),
        onboarding_dismissed: true,
    };
    prefs.save_to(&path).unwrap();
    let loaded = DesktopPreferences::load_from(&path);
    assert_eq!(loaded, prefs);
    assert_eq!(loaded.resolved_color_scheme(), adw::ColorScheme::ForceDark);
    assert_eq!(loaded.resolved_palette(), ThemePalette::CachyOsTeal);
    assert_eq!(loaded.resolved_sort(), LibrarySort::RecentlyAssessed);
    assert_eq!(loaded.resolved_view_mode(), LibraryViewMode::List);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    // Legacy desktop.json containing removed "online_lookups_enabled" field must still load cleanly.
    std::fs::write(
        &path,
        r#"{"color_scheme":"light","palette":"obsidian-copper","library_sort":"title","default_tweaks_filter":"all","onboarding_dismissed":true,"online_lookups_enabled":false}"#,
    )
    .unwrap();
    let legacy = DesktopPreferences::load_from(&path);
    assert_eq!(legacy.color_scheme, "light");
    assert_eq!(legacy.palette, "obsidian-copper");
    assert_eq!(legacy.resolved_view_mode(), LibraryViewMode::Grid);
    assert!(legacy.onboarding_dismissed);
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn preferences_and_shortcuts_dialogs_present_and_persist_cleanly() {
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

        let tmp = tempfile::tempdir().unwrap();
        let prefs_path = tmp.path().join("desktop.json");
        let app = adw::Application::builder()
            .application_id("io.github.p1tcode.GameSetupAdvisor.PrefsTest")
            .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(None::<&gtk::gio::Cancellable>).unwrap();
        let service = WorkspaceService::with_backend(StaticBackend).unwrap();
        let history = history::Service::with_store(Store::testing(
            tmp.path().join("history"),
            tmp.path().join("state"),
        ))
        .unwrap();
        let controller = DesktopController::with_services_and_prefs(
            &app,
            "Display backend: X11",
            false,
            Some(service),
            Some(history),
            Some(prefs_path.clone()),
        );
        until(|| {
            controller.window.is_mapped()
                && !controller.session.borrow().busy()
                && controller.library.assess_all.is_sensitive()
        });
        settle();

        controller.show_preferences();
        until(|| {
            controller
                .prefs_dialog
                .borrow()
                .as_ref()
                .is_some_and(|d| d.is_mapped())
        });
        settle();

        let prefs_dlg = controller.prefs_dialog.borrow().clone().unwrap();
        assert_eq!(prefs_dlg.widget_name(), "desktop-preferences-dialog");
        let sort_row = descendants(&prefs_dlg)
            .into_iter()
            .filter_map(|w| w.downcast::<adw::ComboRow>().ok())
            .find(|r| r.title() == "Library sort order")
            .expect("Library sort order ComboRow");
        sort_row.set_selected(2); // Recently assessed
        settle();
        until(|| prefs_path.exists());
        let saved = DesktopPreferences::load_from(&prefs_path);
        assert_eq!(saved.library_sort, "recent");

        prefs_dlg.close();
        until(|| controller.prefs_dialog.borrow().is_none());

        controller.show_shortcuts();
        until(|| {
            controller
                .shortcuts_dialog
                .borrow()
                .as_ref()
                .is_some_and(|d| d.is_mapped())
        });
        settle();
        let sc_dlg = controller.shortcuts_dialog.borrow().clone().unwrap();
        assert_eq!(sc_dlg.widget_name(), "keyboard-shortcuts-dialog");
        sc_dlg.close();
        until(|| controller.shortcuts_dialog.borrow().is_none());

        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
        controller.remove_source();
        controller.history.finish();
        controller.window.close();
        until(|| !controller.window.is_visible());
        controller.window.destroy();
        settle();
        controller.service.take().unwrap().shutdown();
    });
}

#[test]
fn relative_xdg_config_home_is_rejected_by_storage_and_preferences_path() {
    if std::env::var_os("GSA_TEST_REL_XDG").is_some() {
        let xdg_err =
            gsa_storage::xdg_config_home().expect_err("relative XDG_CONFIG_HOME must fail");
        assert!(
            xdg_err.to_lowercase().contains("relative")
                || xdg_err.to_lowercase().contains("absolute"),
            "unexpected error: {xdg_err}"
        );
        assert!(crate::desktop::default_preferences_path().is_none());
        assert!(crate::desktop::ignored_rules::default_ignored_rules_path().is_none());
        return;
    }
    let exe = std::env::current_exe().expect("current test exe");
    let out = std::process::Command::new(exe)
        .env("XDG_CONFIG_HOME", "relative/config/path")
        .env("GSA_TEST_REL_XDG", "1")
        .args([
            "--exact",
            "desktop::tests::profiles_and_appearance::relative_xdg_config_home_is_rejected_by_storage_and_preferences_path",
            "--nocapture",
        ])
        .output()
        .expect("spawn subprocess for relative XDG_CONFIG_HOME test");
    assert!(
        out.status.success(),
        "subprocess failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn stale_undo_and_rail_switch_callbacks_do_not_corrupt_switched_game_workspace() {
    on_gtk_thread(|| {
        let assess_log = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let assess_log_bg = assess_log.clone();
        struct SwitchGateBackend {
            log: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        }
        impl Backend for SwitchGateBackend {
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
                self.log.lock().unwrap().push(key.to_owned());
                let mut report = rich_steam_report();
                if key == "lutris-native-0123456789ab" {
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
                }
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
        let service =
            WorkspaceService::with_backend(SwitchGateBackend { log: assess_log_bg }).unwrap();
        let app = adw::Application::builder()
            .application_id("io.github.p1tcode.GameSetupAdvisor.StaleCallbackGateTest")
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

        // 1. Open Game A (Space Marine 2) and assess it so render_workspace captures Game A's key.
        let card_a = descendants(&controller.library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| {
                b.has_css_class("gsa-game-card")
                    && all_labels(b).iter().any(|t| t == "Space Marine 2")
            })
            .expect("Space Marine 2 card");
        card_a.emit_clicked();
        until(|| controller.visible_page_tag().as_deref() == Some("workspace"));
        settle();

        // Capture Game A's UnassessedContext on_saved + on_profile_saved hooks before assessing.
        let saved_hook = controller
            .settings
            .on_profile_saved_for_test()
            .expect("on_profile_saved hook");

        controller.workspace_rail.assess_btn.emit_clicked();
        until(|| !controller.session.borrow().busy() && assess_log.lock().unwrap().len() == 1);
        settle();
        let reassess_game_a = controller
            .settings
            .on_reassess_for_test()
            .expect("Game A on_reassess hook");

        // 2. Navigate back and open Game B (Cyberpunk 2077), mark wrapper active on Game B.
        controller.workspace_rail.back_btn.emit_clicked();
        until(|| controller.visible_page_tag().as_deref() == Some("library"));
        let card_b = descendants(&controller.library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| {
                b.has_css_class("gsa-game-card")
                    && all_labels(b).iter().any(|t| t == "Cyberpunk 2077")
            })
            .expect("Cyberpunk 2077 card");
        card_b.emit_clicked();
        until(|| {
            controller.visible_page_tag().as_deref() == Some("workspace")
                && controller
                    .session
                    .borrow()
                    .selected()
                    .is_some_and(|s| s.key == "lutris-native-0123456789ab")
        });
        controller.workspace_rail.set_wrapper_active(true);
        let status_lbl_b = descendants(&controller.workspace_rail.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Label>().ok())
            .find(|l| l.text() == "gsa-run active")
            .expect("Game B gsa-run active label");

        // 3. Fire stale Game A Undo callbacks -> must NOT overwrite Game B's gsa-run active
        // status or launch SessionIntent::Assess against Game B.
        saved_hook(
            Some("steam-native-2183900-0123456789ab".to_owned()),
            Some(false),
        );
        reassess_game_a();
        settle();
        assert_eq!(status_lbl_b.text(), "gsa-run active");
        assert_eq!(assess_log.lock().unwrap().len(), 1);
        assert_eq!(
            assess_log.lock().unwrap()[0],
            "steam-native-2183900-0123456789ab"
        );

        controller.remove_source();
        controller.history.finish();
        controller.window.close();
        until(|| !controller.window.is_visible());
        controller.window.destroy();
        settle();
        controller.service.take().unwrap().shutdown();
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn preferences_and_ignored_rules_coalesce_rapid_edits_and_flush_on_shutdown() {
    const SUBPROC_ENV: &str = "GSA_TEST_SAVE_COALESCE_SUBPROC";
    if std::env::var_os(SUBPROC_ENV).is_none() {
        let tmp = tempfile::tempdir().unwrap();
        let exe = std::env::current_exe().expect("current test exe");
        let out = std::process::Command::new(exe)
            .env("XDG_CONFIG_HOME", tmp.path())
            .env("GSA_CONFIG_DIR", tmp.path())
            .env(SUBPROC_ENV, "1")
            .args([
                "--exact",
                "--ignored",
                "desktop::tests::profiles_and_appearance::preferences_and_ignored_rules_coalesce_rapid_edits_and_flush_on_shutdown",
                "--nocapture",
            ])
            .output()
            .expect("spawn isolated XDG subprocess");
        assert!(
            out.status.success(),
            "subprocess failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        return;
    }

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

        let xdg_root = PathBuf::from(std::env::var_os("XDG_CONFIG_HOME").unwrap());
        let prefs_path = xdg_root.join("gamesetupadvisor/desktop.json");
        let ignored_path = crate::desktop::ignored_rules::default_ignored_rules_path()
            .expect("isolated ignored_rules path");

        let app = adw::Application::builder()
            .application_id("io.github.p1tcode.GameSetupAdvisor.SaveCoalesceTest")
            .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(None::<&gtk::gio::Cancellable>).unwrap();
        let service = WorkspaceService::with_backend(StaticBackend).unwrap();
        let history = history::Service::with_store(Store::testing(
            xdg_root.join("history"),
            xdg_root.join("state"),
        ))
        .unwrap();
        let controller = DesktopController::with_services_and_prefs(
            &app,
            "Display backend: X11",
            false,
            Some(service),
            Some(history),
            Some(prefs_path.clone()),
        );
        until(|| {
            controller.window.is_mapped()
                && !controller.session.borrow().busy()
                && controller.library.assess_all.is_sensitive()
        });
        settle();

        // 1. Rapidly mutate both DesktopPreferences and IgnoredRules without yielding;
        //    coalesced background writes must persist the latest values on disk.
        controller.prefs.borrow_mut().library_sort = "recent".into();
        controller.save_preferences();
        controller.prefs.borrow_mut().color_scheme = "dark".into();
        controller.save_preferences();
        {
            let mut prefs = controller.prefs.borrow_mut();
            prefs.palette = "cachyos-teal".into();
            prefs.onboarding_dismissed = true;
        }
        controller.save_preferences();

        controller
            .ignored_rules
            .borrow_mut()
            .ignore_global("env:PROTON_USE_NTSYNC");
        controller.save_ignored_rules();
        controller
            .ignored_rules
            .borrow_mut()
            .ignore_game("steam-native-2183900-0123456789ab", "env:DXVK_HUD");
        controller.save_ignored_rules();
        controller
            .ignored_rules
            .borrow_mut()
            .ignore_global("env:MESA_SHADER_CACHE_MAX_SIZE");
        controller.save_ignored_rules();

        until(|| {
            let p = DesktopPreferences::load_from(&prefs_path);
            let r = crate::desktop::ignored_rules::IgnoredRules::load_from(&ignored_path);
            p.library_sort == "recent"
                && p.color_scheme == "dark"
                && p.palette == "cachyos-teal"
                && p.onboarding_dismissed
                && r.is_ignored_globally("env:PROTON_USE_NTSYNC")
                && r.is_ignored_globally("env:MESA_SHADER_CACHE_MAX_SIZE")
                && r.is_ignored("steam-native-2183900-0123456789ab", "env:DXVK_HUD")
        });

        // 2. Verify OnlineController::flush_pending_save synchronously persists pending
        //    opt-in state to disk before returning, without spinning the main loop.
        {
            let net_path = xdg_root.join("gamesetupadvisor/network.json");
            let _ = std::fs::remove_file(&net_path);
            let online = crate::desktop::online_panel::OnlineController::with_opted_in(false);
            online.set_opted_in(true, None);
            online.set_opted_in(false, None);
            online.set_opted_in(true, None);
            online.flush_pending_save();
            assert!(
                net_path.is_file(),
                "flush_pending_save must create network.json synchronously"
            );
            assert!(
                crate::network::load_preferences()
                    .expect("flushed network preferences")
                    .enabled
            );
            settle();
            assert!(
                crate::network::load_preferences()
                    .expect("network preferences after settle")
                    .enabled
            );
        }

        // 3. Mutate preferences, ignored rules, and online opt-in immediately before shutdown(),
        //    then verify synchronous flush persists all three to disk without main-loop spins.
        {
            let mut prefs = controller.prefs.borrow_mut();
            prefs.palette = "obsidian-copper".into();
            prefs.default_tweaks_filter = "all".into();
        }
        controller.save_preferences();
        controller
            .ignored_rules
            .borrow_mut()
            .ignore_global("env:PROTON_ENABLE_WAYLAND");
        controller.save_ignored_rules();
        controller.settings.set_online_opted_in(false, None);

        controller.shutdown();

        let flushed_prefs = DesktopPreferences::load_from(&prefs_path);
        assert_eq!(flushed_prefs.palette, "obsidian-copper");
        assert_eq!(flushed_prefs.default_tweaks_filter, "all");
        let flushed_rules = crate::desktop::ignored_rules::IgnoredRules::load_from(&ignored_path);
        assert!(flushed_rules.is_ignored_globally("env:PROTON_ENABLE_WAYLAND"));
        assert!(
            !crate::network::load_preferences()
                .expect("flushed network preferences on shutdown")
                .enabled
        );

        // Idempotent second shutdown must not panic.
        controller.shutdown();

        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
        controller.window.close();
        until(|| !controller.window.is_visible());
        controller.window.destroy();
        settle();
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn unwritable_save_path_recovers_save_state_and_surfaces_toast() {
    const SUBPROC_ENV: &str = "GSA_TEST_UNWRITABLE_SAVE_SUBPROC";
    if std::env::var_os(SUBPROC_ENV).is_none() {
        let tmp = tempfile::tempdir().unwrap();
        let exe = std::env::current_exe().expect("current test exe");
        let out = std::process::Command::new(exe)
            .env("XDG_CONFIG_HOME", tmp.path())
            .env("GSA_CONFIG_DIR", tmp.path())
            .env(SUBPROC_ENV, "1")
            .args([
                "--exact",
                "--ignored",
                "desktop::tests::profiles_and_appearance::unwritable_save_path_recovers_save_state_and_surfaces_toast",
                "--nocapture",
            ])
            .output()
            .expect("spawn isolated XDG subprocess");
        assert!(
            out.status.success(),
            "subprocess failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        return;
    }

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

        let xdg_root = PathBuf::from(std::env::var_os("XDG_CONFIG_HOME").unwrap());
        let cfg_dir = xdg_root.join("gamesetupadvisor");
        std::fs::create_dir_all(&cfg_dir).unwrap();
        let outside = xdg_root.join("outside.json");
        std::fs::write(&outside, b"do-not-overwrite").unwrap();
        let prefs_path = cfg_dir.join("desktop.json");
        std::os::unix::fs::symlink(&outside, &prefs_path).unwrap();

        let app = adw::Application::builder()
            .application_id("io.github.p1tcode.GameSetupAdvisor.UnwritableSaveTest")
            .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(None::<&gtk::gio::Cancellable>).unwrap();
        let service = WorkspaceService::with_backend(StaticBackend).unwrap();
        let history = history::Service::with_store(Store::testing(
            xdg_root.join("history"),
            xdg_root.join("state"),
        ))
        .unwrap();
        let controller = DesktopController::with_services_and_prefs(
            &app,
            "Display backend: X11",
            false,
            Some(service),
            Some(history),
            Some(prefs_path.clone()),
        );
        until(|| {
            controller.window.is_mapped()
                && !controller.session.borrow().busy()
                && controller.library.assess_all.is_sensitive()
        });
        settle();

        let overlay = crate::desktop::toast_overlay_for(&controller.nav)
            .expect("nav must be inside ToastOverlay");

        // Trigger save while prefs_path is a symlink -> write_private_file rejects it,
        // CoalescedSaver surfaces the failure toast via &self.nav, and returns to Idle.
        controller.prefs.borrow_mut().library_sort = "recent".into();
        controller.save_preferences();
        until(|| {
            all_labels(&overlay)
                .iter()
                .any(|t| t == "Could not save preferences.")
        });
        assert_eq!(std::fs::read(&outside).unwrap(), b"do-not-overwrite");

        // Restore a valid path without recreating the controller and save again -> must succeed.
        std::fs::remove_file(&prefs_path).unwrap();
        controller.prefs.borrow_mut().color_scheme = "dark".into();
        controller.save_preferences();
        until(|| prefs_path.is_file());
        let saved = DesktopPreferences::load_from(&prefs_path);
        assert_eq!(saved.library_sort, "recent");
        assert_eq!(saved.color_scheme, "dark");

        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
        controller.shutdown();
        controller.window.close();
        until(|| !controller.window.is_visible());
        controller.window.destroy();
        settle();
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn rapid_badge_and_recommendations_refresh_ignores_stale_results() {
    const SUBPROC_ENV: &str = "GSA_TEST_BADGE_RECS_SUBPROC";
    if std::env::var_os(SUBPROC_ENV).is_none() {
        let tmp = tempfile::tempdir().unwrap();
        let exe = std::env::current_exe().expect("current test exe");
        let out = std::process::Command::new(exe)
            .env("XDG_CONFIG_HOME", tmp.path())
            .env("GSA_CONFIG_DIR", tmp.path())
            .env(SUBPROC_ENV, "1")
            .args([
                "--exact",
                "--ignored",
                "desktop::tests::profiles_and_appearance::rapid_badge_and_recommendations_refresh_ignores_stale_results",
                "--nocapture",
            ])
            .output()
            .expect("spawn isolated XDG subprocess");
        assert!(
            out.status.success(),
            "subprocess failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        return;
    }

    on_gtk_thread(|| {
        // 1. Deterministic RequestGate ordering check: slow request 1 finishes AFTER fast request 2
        //    and must be dropped without overwriting state.
        {
            use std::sync::{Arc, Mutex, mpsc};
            let gate = crate::desktop::async_guard::RequestGate::new();
            let applied = Rc::new(RefCell::new(Vec::<&'static str>::new()));
            let (req1_entered_tx, req1_entered_rx) = mpsc::channel::<()>();
            let (req1_release_tx, req1_release_rx) = mpsc::channel::<()>();
            let req1_release_rx = Arc::new(Mutex::new(req1_release_rx));

            let applied_1 = applied.clone();
            crate::desktop::async_guard::spawn_gated(
                &gate,
                move || {
                    let _ = req1_entered_tx.send(());
                    let _ = req1_release_rx.lock().unwrap().recv();
                    "stale-1"
                },
                move |val| applied_1.borrow_mut().push(val),
            );
            until(|| req1_entered_rx.try_recv().is_ok());

            let applied_2 = applied.clone();
            let done_2 = Rc::new(Cell::new(false));
            let done_2_cb = done_2.clone();
            crate::desktop::async_guard::spawn_gated(
                &gate,
                || "fresh-2",
                move |val| {
                    applied_2.borrow_mut().push(val);
                    done_2_cb.set(true);
                },
            );
            until(|| done_2.get());
            assert_eq!(*applied.borrow(), vec!["fresh-2"]);

            req1_release_tx.send(()).unwrap();
            settle();
            assert_eq!(
                *applied.borrow(),
                vec!["fresh-2"],
                "stale RequestGate completion must be dropped after newer request completed"
            );
        }

        // 2. Live DesktopController overlapping badge + recommendations refreshes.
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

        let xdg_root = PathBuf::from(std::env::var_os("XDG_CONFIG_HOME").unwrap());
        let store = gsa_launch::launch_profile::GsaProfileStore::from_environment()
            .expect("isolated GsaProfileStore");

        let app = adw::Application::builder()
            .application_id("io.github.p1tcode.GameSetupAdvisor.BadgeRecsGateTest")
            .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(None::<&gtk::gio::Cancellable>).unwrap();
        let service = WorkspaceService::with_backend(StaticBackend).unwrap();
        let history = history::Service::with_store(Store::testing(
            xdg_root.join("history"),
            xdg_root.join("state"),
        ))
        .unwrap();
        let controller = DesktopController::with_services_and_prefs(
            &app,
            "Display backend: X11",
            false,
            Some(service),
            Some(history),
            Some(xdg_root.join("gamesetupadvisor/desktop.json")),
        );
        until(|| {
            controller.window.is_mapped()
                && !controller.session.borrow().busy()
                && controller.library.assess_all.is_sensitive()
        });
        settle();

        // Assess Space Marine 2 so collect_global_advice() has recommendations.
        controller
            .session
            .borrow_mut()
            .intent(SessionIntent::Activate(
                "steam-native-2183900-0123456789ab".into(),
            ));
        let steam_row = controller.session.borrow().selected().cloned().unwrap();
        controller.prepare(steam_row);
        controller.assess.emit_clicked();
        until(|| !controller.session.borrow().busy() && controller.rendered.borrow().is_some());
        settle();
        controller.back.emit_clicked();
        until(|| controller.visible_page_tag().as_deref() == Some("library"));
        settle();

        let (_, _, _, _, advice) = controller.collect_global_advice();
        assert!(advice.assessed_games >= 1);
        let unapplied_all = advice.unapplied_items(None);
        assert!(
            !unapplied_all.is_empty(),
            "expected global recommendations for rich_steam_report"
        );

        // Save a global profile on disk satisfying ALL recommendations so an async load
        // would hide global_recs_bar if not gated out.
        let mut satisfied_global = gsa_launch::launch_profile::GsaLaunchProfile::default();
        for agg in &unapplied_all {
            let item = &agg.item;
            if let Some(spec) = gsa_launch::tweak_catalog::find_spec(&item.name) {
                match (spec.target, item.action) {
                    (
                        gsa_launch::tweak_catalog::TweakTarget::Env(key),
                        gsa_workspace::ProfileAction::Enable | gsa_workspace::ProfileAction::Keep,
                    ) => {
                        let val = item.value.as_deref().unwrap_or(spec.default_on);
                        satisfied_global.env.insert(key.to_owned(), val.to_owned());
                    }
                    (
                        gsa_launch::tweak_catalog::TweakTarget::Wrapper(w),
                        gsa_workspace::ProfileAction::Enable | gsa_workspace::ProfileAction::Keep,
                    ) => {
                        if !satisfied_global.wrappers.contains(&w) {
                            satisfied_global.wrappers.push(w);
                        }
                    }
                    (
                        gsa_launch::tweak_catalog::TweakTarget::Env(key),
                        gsa_workspace::ProfileAction::Disable,
                    ) => {
                        if let Some(val) = &item.value {
                            satisfied_global.env.insert(key.to_owned(), val.clone());
                        }
                    }
                    (
                        gsa_launch::tweak_catalog::TweakTarget::Wrapper(_),
                        gsa_workspace::ProfileAction::Disable,
                    ) => {}
                }
            }
        }
        store.save_global(&satisfied_global).unwrap();

        let recs_bar = descendants(&controller.library.root)
            .into_iter()
            .find(|w| w.widget_name() == "library-global-recs-bar")
            .expect("library-global-recs-bar");
        let badge_lbl = descendants(&controller.library.global_profile)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Label>().ok())
            .find(|l| l.has_css_class("gsa-rail-badge"))
            .expect("global_profile_badge gtk::Label");

        // Trigger async refresh (would observe satisfied_global -> hide bar), then immediately
        // supersede synchronously with an empty Global profile (invalidates recs_gate).
        controller.refresh_global_recommendations_bar(None);
        controller.refresh_global_recommendations_bar(Some(
            &gsa_launch::launch_profile::GsaLaunchProfile::default(),
        ));
        assert!(recs_bar.is_visible());
        settle();
        assert!(
            recs_bar.is_visible(),
            "stale async recs load must not hide global_recs_bar after recs_gate invalidation"
        );

        // Overlapping badge refreshes: issue call 1 with 1 env var, immediately update disk to
        // satisfied_global + extra tweak and issue call 2 -> final badge reflects call 2 and
        // stays stable after settling.
        let mut prof_1 = gsa_launch::launch_profile::GsaLaunchProfile::default();
        prof_1.env.insert("PROTON_USE_NTSYNC".into(), "1".into());
        store.save_global(&prof_1).unwrap();
        controller.refresh_global_profile_badge();

        satisfied_global
            .env
            .insert("PROTON_LOCAL_SHADER_CACHE".into(), "1".into());
        store.save_global(&satisfied_global).unwrap();
        let remaining_recs = advice.unapplied_items(Some(&satisfied_global)).len();
        let expected_badge = if remaining_recs > 0 {
            remaining_recs
        } else {
            satisfied_global.env.len()
                + satisfied_global.custom_env.len()
                + satisfied_global.wrappers.len()
        };
        controller.refresh_global_profile_badge();

        until(|| badge_lbl.is_visible() && badge_lbl.text() == expected_badge.to_string());
        settle();
        assert_eq!(badge_lbl.text(), expected_badge.to_string());

        controller.shutdown();
        controller.window.close();
        until(|| !controller.window.is_visible());
        controller.window.destroy();
        settle();
    });
}
