use super::*;
use crate::desktop::library_view::LibrarySort;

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
        default_tweaks_filter: "compatible".into(),
        onboarding_dismissed: true,
    };
    prefs.save_to(&path).unwrap();
    let loaded = DesktopPreferences::load_from(&path);
    assert_eq!(loaded, prefs);
    assert_eq!(loaded.resolved_color_scheme(), adw::ColorScheme::ForceDark);
    assert_eq!(loaded.resolved_palette(), ThemePalette::CachyOsTeal);
    assert_eq!(loaded.resolved_sort(), LibrarySort::RecentlyAssessed);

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
