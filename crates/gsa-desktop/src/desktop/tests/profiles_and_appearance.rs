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
        online_lookups_enabled: false,
    };
    prefs.save_to(&path).unwrap();
    let loaded = DesktopPreferences::load_from(&path);
    assert_eq!(loaded, prefs);
    assert_eq!(loaded.resolved_color_scheme(), adw::ColorScheme::ForceDark);
    assert_eq!(loaded.resolved_palette(), ThemePalette::CachyOsTeal);
    assert_eq!(loaded.resolved_sort(), LibrarySort::RecentlyAssessed);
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
