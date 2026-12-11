use super::*;

pub(super) fn steam_wrapper_corrections_open_from_advice() {
    let settings = SettingsView::new();
    let window = adw::Window::builder()
        .default_width(1100)
        .default_height(760)
        .content(&settings.root)
        .build();
    window.add_css_class("gsa-workspace");
    window.present();
    settle();

    for (saved, current, suggested, instruction) in [
        (
            "mangohud",
            "mangohud",
            "mangohud %command%",
            "replace mangohud with mangohud %command%",
        ),
        (
            "gamescope -f -- mangohud %command% -novid",
            "mangohud wrapper",
            "--mangoapp",
            "Keep the Gamescope executable, its other options",
        ),
    ] {
        let view = ReportView::project(
            gsa_advice::test_fixtures::steam_wrapper_report(saved),
            AttemptToken(280),
        )
        .unwrap();
        let opened = Rc::new(RefCell::new(None));
        let signal = opened.clone();
        settings.render(&view, move |detail| {
            signal.replace(Some(detail));
        });
        assert_eq!(settings.visible_tab().as_deref(), Some("advice"));

        // Wide (> 820 sp): Right Pane displays selected item inline; activating row does not open modal.
        window.set_default_size(1100, 760);
        settle();
        let detail_pane = descendants(&settings.root)
            .into_iter()
            .find(|w| w.has_css_class("gsa-detail-pane"))
            .expect("Right detail pane");
        assert!(detail_pane.is_visible());
        let right_labels = all_labels(&detail_pane);
        for needed in [
            current,
            suggested,
            gsa_advice::advice::steam_wrappers::LOCATION,
            "Where to change",
        ] {
            assert!(right_labels.iter().any(|l| l == needed), "{right_labels:?}");
        }
        let row = descendants(&settings.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ListBoxRow>().ok())
            .find(|r| r.has_css_class("gsa-check-row") && r.has_css_class("gsa-medium"))
            .expect("Medium priority checklist row");
        row.emit_activate();
        settle();
        assert!(
            opened.borrow().is_none(),
            "Wide mode should inspect inline without opening DetailView"
        );

        // Compact (<= 820 sp): Right Pane hides and activating row opens DetailView.
        window.set_default_size(820, 485);
        settle();
        assert!(!detail_pane.is_visible());
        row.emit_activate();
        settle();
        let details = opened
            .borrow_mut()
            .take()
            .expect("Compact row activation must open DetailView")
            .evidence()
            .facts
            .join("\n");
        for needed in [instruction, "Condition:", "Undo:", "Source: K028"] {
            assert!(details.contains(needed), "{details}");
        }
        if saved == "mangohud" {
            screenshot(&window, "steam-wrapper-correction.png");
        }
    }
    window.close();
    settle();
}

pub(super) fn wrapper_host_checks_remain_neutral_and_distinguish_candidates() {
    use collection::wrappers::{WrapperFile, WrapperLocation};
    let mut capture = capture();
    capture.launch.wrapper_files = vec![
        WrapperFile {
            wrapper: collection::Wrapper::Goverlay,
            location: WrapperLocation::ExplicitPath,
            bytes: None,
            executable_bits: None,
            issue: Some(collection::CollectionIssue::Missing),
        },
        WrapperFile {
            wrapper: collection::Wrapper::Gamemode,
            location: WrapperLocation::HostCandidate,
            bytes: Some(321),
            executable_bits: Some(true),
            issue: None,
        },
    ];
    let report = ReportView::project(capture, AttemptToken(231)).unwrap();
    let settings = SettingsView::new();
    settings.render_inventory(&report, |_| {});
    let search = descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "settings-search")
        .unwrap()
        .downcast::<gtk::SearchEntry>()
        .unwrap();
    search.set_text("Wrapper file");
    assert_eq!(visible_cards(&settings.root).len(), 2);
    assert_eq!(priority_count(&settings.root, "gsa-high"), "0");
    let labels = descendants(&settings.root)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|l| l.text().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(labels.contains("Explicit wrapper path not found on the host"));
    assert!(labels.contains("Host candidate found · launch selection unverified"));
    let window = adw::Window::builder()
        .default_width(620)
        .default_height(800)
        .content(&crate::desktop::scroll(&settings.root))
        .build();
    window.add_css_class("gsa-workspace");
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    window.present();
    settle();
    for card in visible_cards(&settings.root) {
        assert!(card.width() <= window.width());
    }
    screenshot(&window, "wrapper-files-narrow-dark.png");
    window.close();
    settle();
}

pub(super) fn launcher_configuration_shows_selected_sources_and_checkbox_values() {
    let report =
        ReportView::project(collection::launcher_config::example(), AttemptToken(230)).unwrap();
    let settings = SettingsView::new();
    settings.render_inventory(&report, |_| {});
    let search = descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "settings-search")
        .unwrap()
        .downcast::<gtk::SearchEntry>()
        .unwrap();
    search.set_text("gamemode");
    let cards = visible_cards(&settings.root);
    assert_eq!(cards.len(), 1);
    let labels = descendants(&cards[0])
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|l| l.text().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(labels.contains("gamemode=false") && labels.contains("Lutris game settings"));
    assert!(labels.contains("other requests may exist"));
    search.set_text("Lutris");
    let window = adw::Window::builder()
        .default_width(1100)
        .default_height(900)
        .content(&crate::desktop::scroll(&settings.root))
        .build();
    window.add_css_class("gsa-workspace");
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
    window.present();
    settle();
    screenshot(&window, "launcher-profiles-light.png");
    window.set_default_size(620, 780);
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    settle();
    for card in visible_cards(&settings.root) {
        assert!(card.width() <= window.width());
    }
    screenshot(&window, "launcher-profiles-narrow-dark.png");
    window.close();
    settle();
}

pub(super) fn proton_switch_literals_and_aliases_stay_neutral() {
    let report = ReportView::project(
        gsa_advice::test_fixtures::proton_config_example(),
        AttemptToken(229),
    )
    .unwrap();
    let settings = SettingsView::new();
    settings.render_inventory(&report, |_| {});
    let page = crate::desktop::column();
    page.append(&settings.root);
    let window = adw::Window::builder()
        .default_width(1100)
        .default_height(850)
        .content(&crate::desktop::scroll(&page))
        .build();
    window.add_css_class("gsa-workspace");
    let search = descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "settings-search")
        .unwrap()
        .downcast::<gtk::SearchEntry>()
        .unwrap();
    search.set_text("PROTON_NO_FSYNC");
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
    window.present();
    settle();
    assert_eq!(visible_cards(&settings.root).len(), 1);
    let labels = descendants(&settings.root)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|l| l.text().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(labels.contains("PROTON_NO_FSYNC=false"));
    assert!(labels.contains("Text value still enables this runner request"));
    assert_eq!(priority_count(&settings.root, "gsa-high"), "0");
    screenshot(&window, "proton-switch-light.png");
    search.set_text("WAYLAND");
    window.set_default_size(620, 780);
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    settle();
    assert_eq!(visible_cards(&settings.root).len(), 2);
    for card in visible_cards(&settings.root) {
        assert!(card.width() <= window.width());
    }
    screenshot(&window, "proton-aliases-narrow-dark.png");
    window.close();
    settle();
}

pub(super) fn vkd3d_options_keep_distinct_meanings() {
    let report = ReportView::project(
        crate::workspace::collection_cross_tests::graphics_config::config_tests::example(),
        AttemptToken(228),
    )
    .unwrap();
    let settings = SettingsView::new();
    settings.render_inventory(&report, |_| {});
    let page = crate::desktop::column();
    page.append(&settings.root);
    let window = adw::Window::builder()
        .default_width(620)
        .default_height(780)
        .content(&crate::desktop::scroll(&page))
        .build();
    window.add_css_class("gsa-workspace");
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    window.present();
    settle();
    let labels = descendants(&settings.root)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|l| l.text().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(labels.contains("VKD3D_CONFIG=descriptor_heap"));
    assert!(labels.contains("alternative way to track DirectX 12 graphics resources"));
    assert!(!labels.contains("Space Marine 2 · Upload heaps"));
    screenshot(&window, "vkd3d-options-narrow.png");
    window.close();
    settle();
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
}

pub(super) fn controller_policy_guidance_is_clear_and_copyable() {
    let report = ReportView::project(
        gsa_advice::test_fixtures::gamemode_example(),
        AttemptToken(184),
    )
    .unwrap();
    let settings = SettingsView::new();
    settings.render_inventory(&report, |_| {});
    dropdown(&settings.root, "category-filter").set_selected(SetupArea::System as u32 + 1);
    let window = adw::Window::builder()
        .title("Controller policy guidance")
        .default_width(1100)
        .default_height(950)
        .content(&crate::desktop::scroll(&settings.root))
        .build();
    window.add_css_class("gsa-workspace");
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
    window.present();
    settle();
    let cards = visible_cards(&settings.root);
    assert_eq!(
        cards
            .iter()
            .filter(|c| c.has_css_class("gsa-medium"))
            .count(),
        2
    );
    assert!(!cards.iter().any(|c| c.has_css_class("gsa-high")));
    let labels = cards
        .iter()
        .flat_map(descendants)
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|w| w.text().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    for assignment in [
        "desiredgov=performance",
        "scaling_governor=powersave",
        "enable_performance_mode=true",
        "performance_mode=true",
        "gamemoderun",
        "gamemode=1",
        "Switch and gamemoderun agree",
    ] {
        assert!(labels.contains(assignment), "{assignment}");
    }
    screenshot(&window, "controller-policies-wide-light.png");
    window.set_default_size(620, 950);
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    settle();
    assert!(
        visible_cards(&settings.root)
            .iter()
            .all(|c| c.width() <= window.width())
    );
    screenshot(&window, "controller-policies-narrow-dark.png");
    for title in [
        "GameMode · Power-policy overlap",
        "GameMode · falcond overlap",
    ] {
        let setting = report.settings.iter().find(|s| s.title == title).unwrap();
        let detail = crate::desktop::detail_view::DetailView::new();
        crate::desktop::detail_view::render(
            &detail.root,
            &crate::desktop::detail_view::DetailContent::Setting {
                setting: Box::new(setting.clone()),
                preview: false,
            },
        );
        descendants(&detail.root)
            .into_iter()
            .find(|w| w.widget_name() == "supporting-evidence")
            .unwrap()
            .downcast::<gtk::Expander>()
            .unwrap()
            .set_expanded(true);
        let view = descendants(&detail.root)
            .into_iter()
            .find(|w| w.widget_name() == "evidence-text")
            .unwrap()
            .downcast::<gtk::TextView>()
            .unwrap();
        let buffer = view.buffer();
        let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), true);
        assert!(
            text.contains("%command%")
                && text.contains("original position")
                && text.contains("GAMEMODERUNEXEC")
        );
        assert!(text.contains("Source: K008"));
        assert!(text.contains("Source: K014") && text.contains("gamemode=0"));
        assert!(text.contains("restore gamemode=1") && text.contains("checkbox alone"));
        assert!(!view.is_editable());
        view.emit_select_all(true);
        let (start, end) = buffer.selection_bounds().unwrap();
        assert_eq!(buffer.text(&start, &end, true), text);
    }
    window.close();
    settle();
}

pub(super) fn gamemode_switch_mismatches_are_neutral() {
    use collection::environment::GoverlayGamemode as Switch;
    let settings = SettingsView::new();
    let window = adw::Window::builder()
        .title("GameMode configuration comparison")
        .default_width(620)
        .default_height(850)
        .content(&crate::desktop::scroll(&settings.root))
        .build();
    window.add_css_class("gsa-workspace");
    window.present();
    for (index, switch, count, note) in [
        (0, Switch::On, 0, "Switch on · gamemoderun missing"),
        (1, Switch::Off, 1, "Switch off · gamemoderun remains"),
        (
            2,
            Switch::On,
            2,
            "Repeated gamemoderun entries · one service",
        ),
    ] {
        let mut report = gsa_advice::test_fixtures::gamemode_example();
        report.launch.goverlay_profiles[0].selected.gamemode = Some(switch);
        report
            .launch
            .chain
            .wrappers
            .retain(|w| *w != collection::Wrapper::Gamemode);
        report
            .launch
            .chain
            .wrappers
            .extend(std::iter::repeat_n(collection::Wrapper::Gamemode, count));
        report.assessment.advice = Some(gsa_advice::advice::assess(&report, false).unwrap());
        let report = ReportView::project(report, AttemptToken(190 + index)).unwrap();
        settings.render_inventory(&report, |_| {});
        descendants(&settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "settings-search")
            .unwrap()
            .downcast::<gtk::SearchEntry>()
            .unwrap()
            .set_text(switch.label());
        settle();
        let cards = visible_cards(&settings.root);
        assert_eq!(cards.len(), 1);
        assert!(
            !cards[0].has_css_class("gsa-high")
                && !cards[0].has_css_class("gsa-medium")
                && !cards[0].has_css_class("gsa-low")
        );
        assert!(cards[0].width() <= window.width());
        let labels = descendants(&cards[0])
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Label>().ok())
            .map(|w| w.text().to_string())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(labels.contains(switch.label()) && labels.contains(note));
        assert!(labels.contains("Configuration check"));
        if index == 0 {
            screenshot(&window, "gamemode-missing-request-narrow.png");
        }
    }
    window.close();
    settle();
}
