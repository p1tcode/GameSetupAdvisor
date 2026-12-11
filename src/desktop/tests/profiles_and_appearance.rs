use super::*;
use crate::desktop::library_view::LibrarySort;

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
