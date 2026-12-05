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
fn goverlay_setup_guide_splits_global_per_game_and_copies_custom_vars_individually() {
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
            goverlay_items: vec![
                GoverlayItem {
                    name: "PROTON_USE_NTSYNC".into(),
                    value: Some("1".into()),
                    control: GoverlayControlKind::PremadeToggle {
                        location: "Tweaks → Proton → NTSync",
                    },
                    scope: GoverlayScopeAdvice::GlobalDefault,
                    action: GoverlayAction::Enable,
                    scope_reason: "Host kernel supports NTSync — good default for most Proton games; turn off per game if needed",
                },
                GoverlayItem {
                    name: "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP".into(),
                    value: Some("1".into()),
                    control: GoverlayControlKind::CustomVariable,
                    scope: GoverlayScopeAdvice::GlobalDefault,
                    action: GoverlayAction::Enable,
                    scope_reason: "NVIDIA driver shader cache baseline — helps most games on this GPU",
                },
                GoverlayItem {
                    name: "VKD3D_CONFIG".into(),
                    value: Some("descriptor_heap".into()),
                    control: GoverlayControlKind::PremadeToggle {
                        location: "Tweaks → Experimental → VKD3D Descriptor Heap",
                    },
                    scope: GoverlayScopeAdvice::PerGameOnly,
                    action: GoverlayAction::Enable,
                    scope_reason: "Specific to Direct3D 12 games on compatible VKD3D and Vulkan driver combinations",
                },
                GoverlayItem {
                    name: "PROTON_DXVK_D3D8".into(),
                    value: Some("1".into()),
                    control: GoverlayControlKind::CustomVariable,
                    scope: GoverlayScopeAdvice::PerGameOnly,
                    action: GoverlayAction::Enable,
                    scope_reason: "Specific to legacy Direct3D 8 games",
                },
            ],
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

        let gov_toggle = descendants(&card)
            .into_iter()
            .find(|w| w.widget_name() == "quick-apply-goverlay-mode")
            .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
            .expect("Quick Apply GOverlay mode button");
        gov_toggle.set_active(true);
        settle();
        let gov_exp = descendants(&card)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Expander>().ok())
            .find(|e| e.label().as_deref() == Some("Manual GOverlay checklist"))
            .expect("Manual GOverlay checklist expander");
        gov_exp.set_expanded(true);
        settle();

        let labels = all_labels(&card);
        assert!(labels.iter().any(|l| l == "GOverlay setup"));
        assert!(labels.iter().any(|l| l == "Global profile (most games)"));
        assert!(
            labels
                .iter()
                .any(|l| l == "This game only (per-game profile)")
        );
        assert!(labels.iter().any(|l| l == "Built-in toggle"));
        assert!(labels.iter().any(|l| l == "Custom variable"));

        // Premade toggles must NOT spawn Copy KEY=VALUE buttons; custom vars must, plus Import button.
        let button_names: Vec<String> = descendants(&card)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .map(|b| b.widget_name().to_string())
            .collect();
        assert!(button_names.contains(&"import-to-goverlay".into()));
        assert!(!button_names.contains(&"copy-goverlay-pair-PROTON_USE_NTSYNC".into()));
        assert!(!button_names.contains(&"copy-goverlay-pair-VKD3D_CONFIG".into()));
        assert!(
            button_names.contains(&"copy-goverlay-pair-__GL_SHADER_DISK_CACHE_SKIP_CLEANUP".into())
        );
        assert!(button_names.contains(&"copy-goverlay-pair-PROTON_DXVK_D3D8".into()));

        // Clicking Copy KEY=VALUE puts exact single-line KEY=VALUE on clipboard.
        let copy_pair = descendants(&card)
            .into_iter()
            .find(|w| w.widget_name() == "copy-goverlay-pair-__GL_SHADER_DISK_CACHE_SKIP_CLEANUP")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .unwrap();
        copy_pair.emit_clicked();
        settle();
        assert_eq!(
            read_clipboard_text(&copy_pair).as_deref(),
            Some("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP=1")
        );

        // Open Import to GOverlay dialog against a synthetic GOverlay root and verify end-to-end import.
        let tmp = tempfile::tempdir().unwrap();
        let gov_root = tmp.path().join("goverlay");
        let global_dir = gov_root.join("gameconfig/global");
        std::fs::create_dir_all(&global_dir).unwrap();
        std::fs::write(
            global_dir.join("bgmod.conf"),
            "[Config]\nGOVERLAY_MANGOHUD=1\n",
        )
        .unwrap();
        let install = crate::workspace::goverlay_export::inspect_custom_folder(&gov_root).unwrap();
        let imported: Rc<
            RefCell<Option<crate::workspace::goverlay_export::GoverlayImportOutcome>>,
        > = Rc::new(RefCell::new(None));
        let imported_slot = imported.clone();
        let dialog = crate::desktop::goverlay_dialog::open_with_installs(
            &window,
            "Space Marine 2",
            "steam-native-2183900-0123456789ab",
            launch.goverlay_items.clone(),
            vec![install],
            move |outcome| {
                imported_slot.replace(Some(outcome));
            },
        );
        crate::desktop::tests::until(|| dialog.is_mapped());
        settle();
        screenshot(&window, "goverlay-import-dialog-dark.png");

        let confirm = descendants(&dialog)
            .into_iter()
            .find(|w| w.widget_name() == "confirm-goverlay-import")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .unwrap();
        let preview = descendants(&dialog)
            .into_iter()
            .find(|w| w.widget_name() == "goverlay-import-preview")
            .and_then(|w| w.downcast::<gtk::Label>().ok())
            .unwrap();
        let select_all = descendants(&dialog)
            .into_iter()
            .find(|w| w.widget_name() == "goverlay-select-all")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .unwrap();
        let select_none = descendants(&dialog)
            .into_iter()
            .find(|w| w.widget_name() == "goverlay-select-none")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .unwrap();
        let item_toggles: Vec<adw::SwitchRow> = descendants(&dialog)
            .into_iter()
            .filter(|w| w.widget_name().starts_with("goverlay-item-toggle-"))
            .filter_map(|w| w.downcast::<adw::SwitchRow>().ok())
            .collect();
        assert_eq!(item_toggles.len(), launch.goverlay_items.len());
        assert!(item_toggles.iter().all(adw::SwitchRow::is_active));
        assert!(!select_all.is_sensitive());
        assert!(select_none.is_sensitive());
        assert!(confirm.is_sensitive());

        // Clicking None deselects every setting, updates preview, and disables Import.
        select_none.emit_clicked();
        settle();
        assert!(item_toggles.iter().all(|row| !row.is_active()));
        assert!(select_all.is_sensitive());
        assert!(!select_none.is_sensitive());
        assert!(!confirm.is_sensitive());
        assert!(preview.text().contains("Select at least one setting"));

        // Clicking All restores everything.
        select_all.emit_clicked();
        settle();
        assert!(item_toggles.iter().all(adw::SwitchRow::is_active));
        assert!(confirm.is_sensitive());

        // By default, game-specific items target Per-game profile ONLY (avoiding unnecessary double-import).
        let apply_global_row = descendants(&dialog)
            .into_iter()
            .find(|w| w.widget_name() == "goverlay-apply-global")
            .and_then(|w| w.downcast::<adw::SwitchRow>().ok())
            .expect("apply global switch");
        let apply_per_game_row = descendants(&dialog)
            .into_iter()
            .find(|w| w.widget_name() == "goverlay-apply-per-game")
            .and_then(|w| w.downcast::<adw::SwitchRow>().ok())
            .expect("apply per-game switch");
        assert!(!apply_global_row.is_active());
        assert!(apply_per_game_row.is_active());

        // Toggle off all per-game items: dialog auto-switches to Global profile ONLY.
        let per_game_toggles: Vec<&adw::SwitchRow> = item_toggles
            .iter()
            .filter(|row| {
                row.subtitle()
                    .is_some_and(|s| s.starts_with("This game only"))
            })
            .collect();
        assert!(!per_game_toggles.is_empty());
        for row in &per_game_toggles {
            row.set_active(false);
        }
        settle();
        assert!(apply_global_row.is_active());
        assert!(!apply_per_game_row.is_active());
        for row in &per_game_toggles {
            row.set_active(true);
        }
        settle();
        assert!(!apply_global_row.is_active());
        assert!(apply_per_game_row.is_active());

        // Toggle off one global item and one per-game item, explicitly opt into Global as well,
        // and verify live preview + written files omit deselected items.
        let skip_global = item_toggles
            .iter()
            .find(|row| row.title().contains("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP"))
            .expect("global shader cache toggle");
        let skip_per_game = item_toggles
            .iter()
            .find(|row| row.title().contains("PROTON_DXVK_D3D8"))
            .expect("per-game d3d8 toggle");
        skip_global.set_active(false);
        skip_per_game.set_active(false);
        apply_global_row.set_active(true);
        settle();

        // With both profiles active, the warning banner offers a 1-click "Use one profile" button.
        let banner_btn = descendants(&dialog)
            .into_iter()
            .find(|w| w.widget_name() == "goverlay-banner-action")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .expect("banner action button");
        assert!(banner_btn.is_visible());
        assert_eq!(banner_btn.label().as_deref(), Some("Use one profile"));
        banner_btn.emit_clicked();
        settle();
        assert!(!apply_global_row.is_active());
        assert!(apply_per_game_row.is_active());
        // Re-enable Global to verify dual-profile import writes both files cleanly.
        apply_global_row.set_active(true);
        settle();
        assert!(
            !preview
                .text()
                .contains("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP")
        );
        assert!(!preview.text().contains("PROTON_DXVK_D3D8"));
        assert!(preview.text().contains("PROTON_USE_NTSYNC=1"));
        assert!(preview.text().contains("VKD3D_CONFIG=descriptor_heap"));
        assert!(confirm.is_sensitive());
        confirm.emit_clicked();
        crate::desktop::tests::until(|| !dialog.is_mapped());
        settle();

        let outcome = imported.borrow().clone().expect("import callback fired");
        assert_eq!(outcome.written_files.len(), 2);
        assert_eq!(outcome.backup_files.len(), 1);
        let global_written = std::fs::read_to_string(global_dir.join("bgmod.conf")).unwrap();
        assert!(global_written.contains("GOVERLAY_MANGOHUD=1"));
        assert!(global_written.contains("GOVERLAY_TWEAKS=1"));
        assert!(global_written.contains("PROTON_USE_NTSYNC=1"));
        assert!(!global_written.contains("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP"));
        assert!(!global_written.contains("VKD3D_CONFIG"));
        let game_written =
            std::fs::read_to_string(gov_root.join("gameconfig/Space Marine 2/bgmod.conf")).unwrap();
        assert!(game_written.contains("VKD3D_CONFIG=descriptor_heap"));
        assert!(!game_written.contains("PROTON_DXVK_D3D8"));
        assert!(!game_written.contains("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP"));
        assert!(game_written.contains("PROTON_USE_NTSYNC=1"));

        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
        window.close();
        settle();
    });
}
