use super::*;

pub(super) fn selected_goverlay_profile_and_unset_values_are_visible() {
    let report = ReportView::project(
        crate::workspace::goverlay_profile_example(),
        AttemptToken(75),
    )
    .unwrap();
    let settings = SettingsView::new();
    settings.render_inventory(&report, |_| {});
    let window = adw::Window::builder()
        .title("Selected GOverlay configuration")
        .default_width(620)
        .default_height(900)
        .content(&crate::desktop::scroll(&settings.root))
        .build();
    window.add_css_class("gsa-workspace");
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    window.present();
    dropdown(&settings.root, "category-filter").set_selected(SetupArea::Launcher as u32 + 1);
    settle();
    let card = visible_cards(&settings.root)
        .into_iter()
        .find(|card| card.widget_name().contains("goverlay-profile"))
        .unwrap();
    assert!(card.has_css_class("gsa-neutral"));
    assert!(card.width() <= window.width());
    let text = descendants(&card)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|l| l.text().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        text.contains("Per-game profile") && text.contains("1 saved option differs from global")
    );
    screenshot(&window, "goverlay-profile-narrow-dark.png");
    dropdown(&settings.root, "category-filter").set_selected(SetupArea::Graphics as u32 + 1);
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
    settle();
    let cards = visible_cards(&settings.root);
    assert_eq!(cards.len(), 2);
    for card in &cards {
        assert!(
            descendants(card)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Label>().ok())
                .any(|label| label.text() == "Not set in selected configuration")
        );
        assert!(card.width() <= window.width());
    }
    screenshot(&window, "unset-options-narrow-light.png");
    let mut configured = crate::workspace::goverlay_profile_example();
    for (key, on) in [
        (model::EnvironmentKey::Vkd3dLowLatency, true),
        (model::EnvironmentKey::UseWined3d, false),
    ] {
        configured.facts.environment.insert(
            key,
            model::Fact {
                value: Some(model::SettingValue::Boolean(on)),
                origin: model::Origin::LauncherConfig,
                kind: model::FactKind::Configured,
            },
        );
        configured
            .setting_sources
            .insert(key, "goverlay.selected_config".into());
        configured.goverlay_profiles[0]
            .selected
            .values
            .insert(key, model::SettingValue::Boolean(on));
    }
    configured.settings = crate::rules::assess_settings(
        &configured.facts,
        &crate::catalog::Catalog::builtin().unwrap(),
    );
    let configured = ReportView::project(configured, AttemptToken(76)).unwrap();
    let facts = Rc::new(RefCell::new(Vec::new()));
    let received = facts.clone();
    settings.render_inventory(&configured, move |detail| {
        received.replace(detail.evidence().facts.clone());
    });
    window.set_default_size(1200, 900);
    settle();
    let visible = visible_cards(&settings.root);
    assert_eq!(visible.len(), 4);
    let labels: Vec<_> = visible
        .iter()
        .flat_map(descendants)
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|l| l.text().to_string())
        .collect();
    for expected in [
        "PROTON_VKD3D_LOWLATENCY=1",
        "PROTON_USE_WINED3D=0",
        "No recommendation yet",
        "More info",
    ] {
        assert!(
            labels.iter().any(|s| s == expected),
            "missing concise card content: {expected}"
        );
    }
    assert!(!labels.iter().any(|s| s == "Pending review"
        || s == "Advice awaiting review"
        || s.starts_with("Source:")));
    let latency = visible
        .iter()
        .find(|card| {
            descendants(*card)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Label>().ok())
                .any(|l| l.text() == "PROTON_VKD3D_LOWLATENCY=1")
        })
        .unwrap();
    assert!(latency.has_css_class("gsa-neutral"));
    latency
        .clone()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    assert!(
        facts
            .borrow()
            .iter()
            .any(|f| f.contains("Low latency with frame generation"))
    );
    screenshot(&window, "concise-settings-wide-light.png");
    window.set_default_size(620, 900);
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    settle();
    for card in visible_cards(&settings.root) {
        assert!(card.width() <= window.width());
    }
    screenshot(&window, "concise-settings-narrow-dark.png");
    window.close();
    settle();
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn gsa_profile_quick_apply_dialog_and_manager_save_cascading_profiles() {
    on_gtk_thread(|| {
        let launch = SuggestedLaunch {
            steam_command: Some(
                "PROTON_USE_NTSYNC=1 VKD3D_CONFIG=descriptor_heap __GL_SHADER_DISK_CACHE_SKIP_CLEANUP=1 game-performance %command%"
                    .into(),
            ),
            goverlay_env: Some(
                "PROTON_USE_NTSYNC=1\nVKD3D_CONFIG=descriptor_heap\n__GL_SHADER_DISK_CACHE_SKIP_CLEANUP=1"
                    .into(),
            ),
            profile_items: vec![
                ProfileItem {
                    name: "PROTON_USE_NTSYNC".into(),
                    value: Some("1".into()),
                    scope: ProfileScopeAdvice::GlobalDefault,
                    action: ProfileAction::Enable,
                    scope_reason: "Host kernel supports NTSync — good default for most Proton games; override per game if needed",
                },
                ProfileItem {
                    name: "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP".into(),
                    value: Some("1".into()),
                    scope: ProfileScopeAdvice::GlobalDefault,
                    action: ProfileAction::Enable,
                    scope_reason: "NVIDIA driver shader cache baseline — helps most games on this GPU",
                },
                ProfileItem {
                    name: "VKD3D_CONFIG".into(),
                    value: Some("descriptor_heap".into()),
                    scope: ProfileScopeAdvice::PerGameOnly,
                    action: ProfileAction::Enable,
                    scope_reason: "Specific to Direct3D 12 games on compatible VKD3D and Vulkan driver combinations",
                },
                ProfileItem {
                    name: "PROTON_DXVK_D3D8".into(),
                    value: Some("1".into()),
                    scope: ProfileScopeAdvice::PerGameOnly,
                    action: ProfileAction::Enable,
                    scope_reason: "Specific to legacy Direct3D 8 games",
                },
            ],
            gsa_wrapper_active: false,
            gsa_setup_label: Some("Steam → Properties → General → Launch Options".into()),
            gsa_setup_command: Some("gsa-run %command%".into()),
            gsa_setup_note: Some("Paste this once into Steam Launch Options.".into()),
            launcher_label: Some("Steam Launch Options".into()),
            launcher_command: Some(
                "PROTON_USE_NTSYNC=1 VKD3D_CONFIG=descriptor_heap __GL_SHADER_DISK_CACHE_SKIP_CLEANUP=1 game-performance %command%"
                    .into(),
            ),
            changes: vec![
                "Add game-performance wrapper".into(),
                "Set PROTON_USE_NTSYNC=1".into(),
                "Set VKD3D_CONFIG=descriptor_heap".into(),
                "Set __GL_SHADER_DISK_CACHE_SKIP_CLEANUP=1".into(),
            ],
        };

        let display = gtk::gdk::Display::default().expect("display");
        let _theme = crate::desktop::theme::ThemeState::new(&display);
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);

        let card = suggested_launch_card(&launch, "Steam");
        let wrapper = gtk::Box::new(gtk::Orientation::Vertical, 0);
        wrapper.set_margin_top(20);
        wrapper.set_margin_bottom(20);
        wrapper.set_margin_start(20);
        wrapper.set_margin_end(20);
        wrapper.append(&card);
        let overlay = adw::ToastOverlay::new();
        overlay.set_child(Some(&wrapper));
        let window = adw::Window::builder()
            .default_width(920)
            .default_height(820)
            .content(&overlay)
            .build();
        window.add_css_class("gsa-workspace");
        window.present();
        crate::desktop::tests::until(|| window.is_mapped());
        settle();

        let gsa_toggle = descendants(&card)
            .into_iter()
            .find(|w| w.widget_name() == "quick-apply-gsa-mode")
            .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
            .expect("Quick Apply GSA Profile mode button");
        gsa_toggle.set_active(true);
        settle();

        let button_names: Vec<String> = descendants(&card)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .map(|b| b.widget_name().to_string())
            .collect();
        assert!(button_names.contains(&"apply-to-gsa-profile".into()));
        assert!(button_names.contains(&"manage-gsa-profiles".into()));

        // Open Apply to GSA Launch Profile dialog against an isolated store and verify end-to-end save.
        let tmp = tempfile::tempdir().unwrap();
        let store = crate::launch_profile::GsaProfileStore::with_root(tmp.path().join("launch"));
        let applied: Rc<RefCell<Option<crate::launch_profile::GsaApplyOutcome>>> =
            Rc::new(RefCell::new(None));
        let applied_slot = applied.clone();
        let dialog = crate::desktop::apply_profile_dialog::open_with_store(
            store.clone(),
            "Steam",
            "Space Marine 2",
            "steam-native-2183900-0123456789ab",
            Some(crate::launch_profile::GsaLookupEntry {
                launcher: "steam".into(),
                local_id: "2183900".into(),
                install_dir: "/games/SpaceMarine2".into(),
                executable: None,
                prefix_dir: None,
            }),
            false,
            launch.gsa_setup_label.as_deref(),
            launch.gsa_setup_command.as_deref(),
            launch.gsa_setup_note.as_deref(),
            launch.profile_items.clone(),
            move |outcome| {
                applied_slot.replace(Some(outcome));
            },
        );
        dialog.present(Some(&window));
        crate::desktop::tests::until(|| dialog.is_mapped());
        settle();

        // Setup banner must be visible when gsa-run is not yet active.
        assert!(
            descendants(&dialog)
                .into_iter()
                .any(|w| w.widget_name() == "gsa-setup-banner")
        );

        let confirm = descendants(&dialog)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-apply-confirm")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .unwrap();
        let preview = descendants(&dialog)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-apply-preview")
            .and_then(|w| w.downcast::<gtk::Label>().ok())
            .unwrap();
        let select_all = descendants(&dialog)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-apply-select-all")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .unwrap();
        let select_none = descendants(&dialog)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-apply-select-none")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .unwrap();
        let item_toggles: Vec<adw::SwitchRow> = descendants(&dialog)
            .into_iter()
            .filter(|w| w.widget_name().starts_with("gsa-apply-item-"))
            .filter_map(|w| w.downcast::<adw::SwitchRow>().ok())
            .collect();
        assert_eq!(item_toggles.len(), launch.profile_items.len());
        assert!(item_toggles.iter().all(adw::SwitchRow::is_active));
        assert!(confirm.is_sensitive());

        // Clicking None deselects everything and disables Apply.
        select_none.emit_clicked();
        settle();
        assert!(item_toggles.iter().all(|row| !row.is_active()));
        assert!(!confirm.is_sensitive());

        // Clicking All restores everything.
        select_all.emit_clicked();
        settle();
        assert!(item_toggles.iter().all(adw::SwitchRow::is_active));
        assert!(confirm.is_sensitive());

        // Deselect one global and one per-game item, then confirm Apply.
        item_toggles
            .iter()
            .find(|r| r.title().contains("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP"))
            .unwrap()
            .set_active(false);
        item_toggles
            .iter()
            .find(|r| r.title().contains("PROTON_DXVK_D3D8"))
            .unwrap()
            .set_active(false);
        settle();

        assert!(preview.text().contains("PROTON_USE_NTSYNC=1"));
        assert!(preview.text().contains("VKD3D_CONFIG=descriptor_heap"));
        assert!(
            !preview
                .text()
                .contains("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP")
        );
        assert!(!preview.text().contains("PROTON_DXVK_D3D8"));
        confirm.emit_clicked();
        crate::desktop::tests::until(|| !dialog.is_mapped());
        settle();

        let outcome = applied.borrow().clone().expect("apply callback fired");
        assert_eq!(outcome.written_files.len(), 2);

        // Global file contains ONLY the global item; per-game contains ONLY the per-game item (no copying!).
        let saved_global = store.load_global().unwrap().unwrap();
        assert_eq!(
            saved_global
                .env
                .get("PROTON_USE_NTSYNC")
                .map(String::as_str),
            Some("1")
        );
        assert!(!saved_global.env.contains_key("VKD3D_CONFIG"));
        let saved_game = store
            .load_game("steam-native-2183900-0123456789ab")
            .unwrap()
            .unwrap();
        assert_eq!(
            saved_game.env.get("VKD3D_CONFIG").map(String::as_str),
            Some("descriptor_heap")
        );
        assert!(!saved_game.env.contains_key("PROTON_USE_NTSYNC"));

        // Verify local index.json was written alongside the per-game profile for bare gsa-run auto-lookup.
        let saved_index = store.load_index().unwrap();
        assert_eq!(
            saved_index
                .entries
                .get("steam-native-2183900-0123456789ab")
                .map(|e| e.local_id.as_str()),
            Some("2183900")
        );

        // Verify Manage GSA Launch Profiles dialog opens and deletes the global profile cleanly.
        let mgr_changed = Rc::new(Cell::new(false));
        let mgr_flag = mgr_changed.clone();
        let mgr = crate::desktop::apply_profile_dialog::open_manager_with_store(
            store.clone(),
            Some("steam-native-2183900-0123456789ab"),
            Some("Space Marine 2"),
            move || mgr_flag.set(true),
        );
        mgr.present(Some(&window));
        crate::desktop::tests::until(|| mgr.is_mapped());
        settle();
        let del_global = descendants(&mgr)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-delete-global-profile")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .expect("delete global profile button");
        del_global.emit_clicked();
        settle();
        assert!(mgr_changed.get());
        assert!(store.load_global().unwrap().is_none());
        mgr.close();
        settle();

        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
        window.close();
        settle();
    });
}
