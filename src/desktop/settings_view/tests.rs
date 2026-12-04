use super::*;
use crate::{
    collection,
    desktop::tests::{
        all_labels, button_by_label, descendants, on_gtk_thread, read_clipboard_text, screenshot,
        settle,
    },
    model,
    workspace::tests::capture,
};
use gtk::glib;
use std::time::{Duration, Instant};

fn result_stack(settings: &SettingsView) -> adw::ViewStack {
    descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "result-views")
        .unwrap()
        .downcast()
        .unwrap()
}

impl SettingsView {
    fn render_inventory(&self, report: &ReportView, open: impl Fn(DetailContent) + 'static) {
        self.render(report, open);
        assert!(!self.is_inspect_mode());
        self.show_inspect_tab("settings");
    }
}

fn dropdown(root: &gtk::Box, name: &str) -> gtk::DropDown {
    descendants(root)
        .into_iter()
        .find(|w| w.widget_name() == name)
        .unwrap()
        .downcast()
        .unwrap()
}

fn visible_cards(root: &gtk::Box) -> Vec<gtk::Widget> {
    descendants(root)
        .into_iter()
        .filter(|w| {
            w.has_css_class("gsa-setting")
                && w.parent().unwrap().is::<gtk::FlowBoxChild>()
                && w.parent().unwrap().is_visible()
        })
        .collect()
}

fn priority_filter(root: &gtk::Box, tone: &str) -> gtk::ToggleButton {
    descendants(root)
        .into_iter()
        .find(|w| w.has_css_class("gsa-priority-filter") && w.has_css_class(tone))
        .unwrap()
        .downcast()
        .unwrap()
}

fn priority_count(root: &gtk::Box, tone: &str) -> String {
    descendants(&priority_filter(root, tone))
        .into_iter()
        .find(|w| w.has_css_class("gsa-filter-count"))
        .unwrap()
        .downcast::<gtk::Label>()
        .unwrap()
        .text()
        .to_string()
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn filters_details_and_responsive_layout() {
    on_gtk_thread(|| {
        let mut report = capture();
        let manual: model::Report =
            serde_json::from_str(include_str!("../../../tests/golden/manual.json")).unwrap();
        report.settings = manual.settings;
        report.game_declarations.insert(
            "cs2.saved.setting.r_low_latency".into(),
            model::SettingValue::Integer(1),
        );
        report.configured_tools.insert(
            "mangohud.fps_limit".into(),
            model::SettingValue::Integer(120),
        );
        report.coverage.push(collection::Gap {
            area: collection::Area::System,
            source: "runtime_display".into(),
            issue: collection::CollectionIssue::NotCollected,
        });
        decisions_and_profile_management();
        non_steam_launch_card_and_polish_checks();
        reviewed_defaults_and_edits();
        steam_wrapper_corrections_open_from_advice();
        collapsed_expanders_traverse_focus_without_criticals();
        let report = ReportView::project(report, AttemptToken(7)).unwrap();
        let settings = SettingsView::new();
        let selected = Rc::new(RefCell::new(None));
        let received = selected.clone();
        settings.render_inventory(&report, move |row| {
            received.replace(Some(row.evidence().id.clone()));
        });
        let page = crate::desktop::column();
        page.append(&label("Synthetic Observatory", "display"));
        page.append(&label(
            "Steam · Native installation · Synthetic test data",
            "metadata",
        ));
        page.append(&settings.root);
        let shell = adw::ToolbarView::new();
        shell.add_top_bar(&adw::HeaderBar::new());
        shell.set_content(Some(&crate::desktop::scroll(&page)));
        let window = adw::Window::builder()
            .title("GameSetupAdvisor")
            .default_width(1100)
            .default_height(850)
            .content(&shell)
            .build();
        window.add_css_class("gsa-workspace");
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
        window.present();
        settle();
        assert_eq!(visible_cards(&settings.root).len(), 5);
        screenshot(&window, "settings-wide.png");
        dropdown(&settings.root, "status-filter").set_selected(2);
        assert_eq!(
            visible_cards(&settings.root).len(),
            3,
            "draft filter excludes collected-only settings"
        );
        dropdown(&settings.root, "category-filter").set_selected(SetupArea::Runner as u32 + 1);
        let cards = visible_cards(&settings.root);
        assert_eq!(cards.len(), 1, "category and status filters intersect");
        cards[0]
            .clone()
            .downcast::<gtk::Button>()
            .unwrap()
            .emit_clicked();
        assert_eq!(
            selected.borrow().as_deref(),
            Some(report.settings[0].detail.id.as_str())
        );
        settings.render_inventory(&report, |_| {});
        assert_eq!(
            dropdown(&settings.root, "status-filter").selected(),
            2,
            "same-result filters survive navigation"
        );
        dropdown(&settings.root, "status-filter").set_selected(1);
        assert!(
            visible_cards(&settings.root).is_empty(),
            "drafts cannot populate approved advice"
        );
        dropdown(&settings.root, "status-filter").set_selected(0);
        dropdown(&settings.root, "category-filter").set_selected(0);
        window.set_default_size(620, 780);
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
        settle();
        for card in visible_cards(&settings.root) {
            assert!(
                card.width() <= window.width(),
                "card must fit the narrow window"
            );
        }
        screenshot(&window, "settings-narrow-dark.png");
        window.close();
        settle();
        library_separates_manual_profiles();
        draft_preview_is_explicit();
        priorities_are_visible();
        structured_details_keep_conditions_and_draft_boundaries();
        gamescope_limits_are_readable();
        pacing_sources_are_readable();
        component_session_labels_are_visible();
        fps_overview_is_paused_and_optional_context_remains_accessible();
        selected_goverlay_profile_and_unset_values_are_visible();
        unresolved_launch_syntax_stays_neutral_and_separate_from_drafts();
        overlapping_sources_are_visible();
        graphics_configuration_is_searchable_and_reviewable();
        low_latency_setup_proof_is_visible_and_neutral();
        session_log_evidence_is_visually_separate();
        controller_policy_guidance_is_clear_and_copyable();
        gamemode_switch_mismatches_are_neutral();
        crate::desktop::tests::discovery_confirmation_keeps_the_operation();
        crate::desktop::history_view::tests::save_reopen_compare_and_failure_stay_local();
        vkd3d_options_keep_distinct_meanings();
        proton_switch_literals_and_aliases_stay_neutral();
        launcher_configuration_shows_selected_sources_and_checkbox_values();
        wrapper_host_checks_remain_neutral_and_distinguish_candidates();
        about_dialog_is_readable_and_dismissible();
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
    });
}

fn steam_wrapper_corrections_open_from_advice() {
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
        let view = ReportView::project(collection::steam_wrapper_report(saved), AttemptToken(280))
            .unwrap();
        let opened = Rc::new(RefCell::new(None));
        let signal = opened.clone();
        settings.render(&view, move |detail| {
            signal.replace(Some(detail));
        });
        assert!(!settings.is_inspect_mode());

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
            crate::advice::steam_wrappers::LOCATION,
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

fn wrapper_host_checks_remain_neutral_and_distinguish_candidates() {
    use collection::wrappers::{WrapperFile, WrapperLocation};
    let mut capture = capture();
    capture.wrapper_files = vec![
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

fn about_dialog_is_readable_and_dismissible() {
    gtk::IconTheme::for_display(&gtk::gdk::Display::default().unwrap())
        .add_search_path(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/icons"));
    let window = adw::Window::builder()
        .default_width(750)
        .default_height(800)
        .content(&label("Synthetic library", "title-1"))
        .build();
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
    window.present();
    let dialog = crate::desktop::about_dialog();
    let closed = Rc::new(std::cell::Cell::new(false));
    let observed = closed.clone();
    dialog.connect_closed(move |_| observed.set(true));
    dialog.present(Some(&window));
    settle();
    screenshot(&window, "about-dialog-light.png");
    dialog.close();
    settle();
    assert!(closed.get());
    window.close();
    settle();
}

fn launcher_configuration_shows_selected_sources_and_checkbox_values() {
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

fn proton_switch_literals_and_aliases_stay_neutral() {
    let report = ReportView::project(
        collection::proton_config::tests::example(),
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

fn vkd3d_options_keep_distinct_meanings() {
    let report = ReportView::project(
        collection::graphics_config::config_tests::example(),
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

fn controller_policy_guidance_is_clear_and_copyable() {
    let report = ReportView::project(
        collection::controllers::gamemode::example(),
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

fn gamemode_switch_mismatches_are_neutral() {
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
        let mut report = collection::controllers::gamemode::example();
        report.goverlay_profiles[0].selected.gamemode = Some(switch);
        report
            .launch_chain
            .wrappers
            .retain(|w| *w != collection::Wrapper::Gamemode);
        report
            .launch_chain
            .wrappers
            .extend(std::iter::repeat_n(collection::Wrapper::Gamemode, count));
        report.advice = Some(crate::advice::assess(&report, false).unwrap());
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

fn session_log_evidence_is_visually_separate() {
    let report =
        ReportView::project(crate::workspace::session_log_example(), AttemptToken(30)).unwrap();
    let settings = SettingsView::new();
    settings.render_inventory(&report, |_| {});
    dropdown(&settings.root, "status-filter").set_selected(4);
    dropdown(&settings.root, "category-filter").set_selected(SetupArea::Graphics as u32 + 1);
    let cards: Vec<_> = visible_cards(&settings.root)
        .into_iter()
        .filter(|w| w.widget_name().contains(":session-log:"))
        .collect();
    assert!(
        cards.is_empty(),
        "session diagnostics belong behind More info, not in the settings grid"
    );
    let panel = descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "session-evidence-overview")
        .unwrap()
        .downcast::<gtk::Expander>()
        .unwrap();
    assert!(!panel.is_expanded());
    let received = Rc::new(RefCell::new(Vec::new()));
    let captured = received.clone();
    settings.render_inventory(&report, move |detail| {
        captured.replace(detail.evidence().facts.clone());
    });
    let panel = descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "session-evidence-overview")
        .unwrap()
        .downcast::<gtk::Expander>()
        .unwrap();
    panel.set_expanded(true);
    descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "session-log-details")
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    for historical in report
        .settings
        .iter()
        .filter(|s| s.state == FindingState::Historical)
    {
        assert!(received.borrow().contains(&historical.title));
        for fact in &historical.detail.facts {
            assert!(received.borrow().contains(fact));
        }
    }
    let scroller = crate::desktop::scroll(&settings.root);
    let window = adw::Window::builder()
        .title("Session evidence")
        .default_width(1300)
        .default_height(950)
        .content(&scroller)
        .build();
    window.add_css_class("gsa-workspace");
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
    window.present();
    settle();
    screenshot(&window, "session-log-light.png");
    let adjustment = scroller.vadjustment();
    adjustment.set_value(f64::from(panel.compute_bounds(&settings.root).unwrap().y()));
    settle();
    screenshot(&window, "session-runtime-light.png");
    window.set_default_size(620, 900);
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    settle();
    adjustment.set_value(f64::from(panel.compute_bounds(&settings.root).unwrap().y()));
    settle();
    for card in visible_cards(&settings.root) {
        assert!(card.width() <= window.width());
    }
    screenshot(&window, "session-log-narrow-dark.png");
    let mut failed = crate::workspace::session_log_example();
    failed.session_log = None;
    failed.coverage.push(collection::Gap {
        area: collection::Area::Game,
        source: "session_log.import".into(),
        issue: collection::CollectionIssue::UnsupportedFormat,
    });
    settings.render_inventory(
        &ReportView::project(failed, AttemptToken(31)).unwrap(),
        |_| {},
    );
    dropdown(&settings.root, "status-filter").set_selected(3);
    let cards: Vec<_> = visible_cards(&settings.root)
        .into_iter()
        .filter(|w| w.widget_name().contains(":session-log:"))
        .collect();
    assert_eq!(cards.len(), 1);
    assert!(cards[0].has_css_class("gsa-neutral"));
    let labels: Vec<_> = descendants(&cards[0])
        .into_iter()
        .filter_map(|w| {
            w.downcast::<gtk::Label>()
                .ok()
                .map(|l| l.text().to_string())
        })
        .collect();
    for expected in ["Log import failed", "Log format not supported", "More info"] {
        assert!(labels.iter().any(|s| s == expected));
    }
    assert!(!labels.iter().any(|s| s == "Current" || s == "Recommended"));
    settle();
    screenshot(&window, "session-log-failure-dark.png");
    window.close();
    settle();
}

fn fps_overview_is_paused_and_optional_context_remains_accessible() {
    let settings = SettingsView::new();
    for (maximum_fps, target_fps) in [(false, None), (true, None), (false, Some(120))] {
        let mut input = crate::workspace::pacing_example();
        input.maximum_fps = maximum_fps;
        input.target_fps = target_fps;
        let report = ReportView::project(input, AttemptToken(70)).unwrap();
        assert!(
            !report.frame_limits.is_empty(),
            "collection remains available"
        );
        settings.render_inventory(&report, |_| {});
        assert!(
            descendants(&settings.root).iter().all(|widget| !matches!(
                widget.widget_name().as_str(),
                "frame-limit-overview"
                    | "frame-goal"
                    | "frame-target-fps"
                    | "frame-goal-explanation"
            )),
            "paused FPS controls must not enter the visual or accessible tree"
        );
        assert!(
            descendants(&result_stack(&settings).visible_child().unwrap())
                .iter()
                .any(|widget| widget
                    .downcast_ref::<gtk::Label>()
                    .is_some_and(|label| label.text() == "Collected settings"))
        );
    }
    let find = |name: &str| {
        descendants(&settings.root)
            .into_iter()
            .find(|w| w.widget_name() == name)
            .unwrap_or_else(|| panic!("Missing context control: {name}"))
    };
    let window = adw::Window::builder()
        .title("Configuration guidance")
        .default_width(620)
        .default_height(900)
        .content(&crate::desktop::scroll(&settings.root))
        .build();
    window.add_css_class("gsa-workspace");
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    window.present();
    settle();
    screenshot(&window, "settings-without-fps-overview.png");

    let mut input = crate::workspace::session_log_example();
    input.session_log.as_mut().unwrap().runtime =
        Some(collection::session_log::LogRuntime::default());
    let report = ReportView::project(input, AttemptToken(73)).unwrap();
    let details = Rc::new(RefCell::new(None));
    let received = details.clone();
    settings.render_inventory(&report, move |d| {
        received.replace(Some(d.evidence().facts.clone()));
    });
    let panel = find("session-evidence-overview")
        .downcast::<gtk::Expander>()
        .unwrap();
    assert!(!panel.is_expanded());
    panel.set_expanded(true);
    assert!(
        !descendants(&settings.root)
            .iter()
            .any(|w| w.widget_name() == "copy-diagnostic-prefix")
    );
    find("session-log-details")
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    let text = details.borrow().as_ref().unwrap().join("\n");
    assert!(!text.contains("PROTON_LOG=1") && !text.contains("Next evidence"));
    settle();
    screenshot(&window, "session-context-narrow-dark.png");
    let mut input = capture();
    input.controllers = Some(collection::controllers::Controllers {
        observed: vec![collection::controllers::Controller::GameMode],
        name_only: vec![collection::controllers::Controller::AnanicyCpp],
        scan_issue: Some(collection::CollectionIssue::Limit),
        gamemode_configs: vec![],
        ananicy_configs: vec![],
        game_rules: None,
        power: None,
        falcond: None,
    });
    input.launch_chain.wrappers = vec![
        collection::Wrapper::Gamemode,
        collection::Wrapper::GamePerformance,
    ];
    let report = ReportView::project(input, AttemptToken(74)).unwrap();
    settings.render_inventory(&report, |_| {});
    dropdown(&settings.root, "category-filter").set_selected(SetupArea::System as u32 + 1);
    let cards = visible_cards(&settings.root);
    assert_eq!(cards.len(), 1);
    assert!(cards[0].has_css_class("gsa-neutral"));
    settle();
    assert!(cards[0].width() <= window.width());
    screenshot(&window, "cpu-controllers-narrow-dark.png");
    let report = ReportView::project(collection::controllers::example(), AttemptToken(75)).unwrap();
    settings.render_inventory(&report, |_| {});
    dropdown(&settings.root, "category-filter").set_selected(SetupArea::System as u32 + 1);
    let cards = visible_cards(&settings.root);
    assert_eq!(cards.len(), 3);
    assert!(cards.iter().all(|card| card.has_css_class("gsa-neutral")));
    let text = cards
        .iter()
        .flat_map(descendants)
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|label| label.text().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "renice=10",
        "apply_nice=true",
        "rule_load=true",
        "Both configurations enable priority changes",
    ] {
        assert!(text.contains(expected));
    }
    settle();
    assert!(cards.iter().all(|card| card.width() <= window.width()));
    screenshot(&window, "cpu-priority-settings-narrow-dark.png");
    window.set_default_size(1100, 950);
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
    settle();
    screenshot(&window, "cpu-priority-settings-wide-light.png");
    let report =
        ReportView::project(collection::controllers::overlap_example(), AttemptToken(76)).unwrap();
    settings.render_inventory(&report, |_| {});
    dropdown(&settings.root, "category-filter").set_selected(SetupArea::System as u32 + 1);
    let cards = visible_cards(&settings.root);
    assert_eq!(cards.len(), 5);
    assert_eq!(
        cards
            .iter()
            .filter(|card| card.has_css_class("gsa-medium"))
            .count(),
        1
    );
    let text = cards
        .iter()
        .flat_map(descendants)
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|label| label.text().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "nice=-5",
        "gamemoderun",
        "If ananicy",
        "Check before changing",
    ] {
        assert!(text.contains(expected), "{expected}");
    }
    settle();
    screenshot(&window, "cpu-priority-overlap-wide-light.png");
    window.set_default_size(560, 950);
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    settle();
    assert!(cards.iter().all(|card| card.width() <= window.width()));
    screenshot(&window, "cpu-priority-overlap-narrow-dark.png");
    let mut input = capture();
    input.goverlay_profiles = serde_json::from_value(serde_json::json!([{
        "scope":"per_game", "selected":{"tweaks_enabled":true,"values":{},"game_performance":"zero"}, "unselected_global":null
    }])).unwrap();
    let report = ReportView::project(input.clone(), AttemptToken(77)).unwrap();
    settings.render_inventory(&report, |_| {});
    dropdown(&settings.root, "category-filter").set_selected(SetupArea::System as u32 + 1);
    let cards = visible_cards(&settings.root);
    assert_eq!(cards.len(), 2);
    assert!(cards.iter().all(|card| card.has_css_class("gsa-neutral")));
    let text = cards
        .iter()
        .flat_map(descendants)
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|label| label.text().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("game-performance=0") && text.contains("=0 still requests this wrapper"));
    settle();
    screenshot(&window, "goverlay-power-request-narrow-dark.png");
    input.goverlay_profiles[0].selected.tweaks_enabled = false;
    let report = ReportView::project(input, AttemptToken(78)).unwrap();
    settings.render_inventory(&report, |_| {});
    dropdown(&settings.root, "category-filter").set_selected(SetupArea::System as u32 + 1);
    let text = visible_cards(&settings.root)
        .iter()
        .flat_map(descendants)
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|label| label.text().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("Tweaks off · saved wrapper request disabled"));
    assert!(!text.contains("game-performance requested"));
    settle();
    screenshot(&window, "goverlay-power-disabled-narrow-dark.png");
    window.close();
    settle();
}

fn graphics_configuration_is_searchable_and_reviewable() {
    let report = ReportView::project(
        collection::graphics_config::tests::example(),
        AttemptToken(89),
    )
    .unwrap();
    let settings = SettingsView::new();
    settings.render_inventory(&report, |_| {});
    dropdown(&settings.root, "category-filter").set_selected(SetupArea::Graphics as u32 + 1);
    let search = || {
        descendants(&settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "settings-search")
            .unwrap()
            .downcast::<gtk::SearchEntry>()
            .unwrap()
    };
    let text = || {
        visible_cards(&settings.root)
            .iter()
            .flat_map(descendants)
            .filter_map(|w| w.downcast::<gtk::Label>().ok())
            .map(|l| l.text().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(visible_cards(&settings.root).len(), 5);
    assert_eq!(priority_count(&settings.root, "gsa-high"), "0");
    assert_eq!(priority_count(&settings.root, "gsa-medium"), "2");
    for expected in [
        "DRI_PRIME=1002:744c!",
        "MESA_SHADER_CACHE_DISABLE=true",
        "LIBGL_ALWAYS_SOFTWARE=true",
        "__GLX_VENDOR_LIBRARY_NAME=mesa",
        "amdgpu",
        "AMD Radeon Fixture GPU",
    ] {
        assert!(text().contains(expected), "{expected}");
    }
    let window = adw::Window::builder()
        .title("GPU configuration")
        .default_width(1100)
        .default_height(1050)
        .content(&crate::desktop::scroll(&settings.root))
        .build();
    window.add_css_class("gsa-workspace");
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
    window.present();
    settle();
    screenshot(&window, "graphics-settings-wide-light.png");
    search().set_text("shader goverlay");
    assert_eq!(visible_cards(&settings.root).len(), 1);
    assert!(text().contains("MESA_SHADER_CACHE_DISABLE=true"));
    assert!(text().contains("Check before changing"));
    assert!(text().contains("Set MESA_SHADER_CACHE_DISABLE=false"));
    assert!(text().contains("for Mesa games, if disabling the cache was unintended"));
    assert!(!text().contains("Unreviewed idea"));
    window.set_default_size(620, 900);
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    settle();
    screenshot(&window, "graphics-search-conditional-narrow-dark.png");
    for card in visible_cards(&settings.root) {
        assert!(card.width() <= window.width());
    }
    // Search belongs to this assessment and survives re-rendering.
    settings.render_inventory(&report, |_| {});
    assert_eq!(search().text(), "shader goverlay");
    assert_eq!(visible_cards(&settings.root).len(), 1);
    search().set_text("no-such-option");
    assert!(visible_cards(&settings.root).is_empty());
    assert!(
        descendants(&settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "settings-no-matches")
            .unwrap()
            .is_visible()
    );
    descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "reset-filters")
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    assert!(search().text().is_empty());
    assert_eq!(visible_cards(&settings.root).len(), 6);
    assert!(text().contains("Check before changing"));
    assert!(!text().contains("Unreviewed idea"));
    let next = ReportView::project(
        collection::graphics_config::tests::example(),
        AttemptToken(90),
    )
    .unwrap();
    search().set_text("LIBGL_ALWAYS_SOFTWARE=true");
    assert_eq!(visible_cards(&settings.root).len(), 1);
    settings.render_inventory(&next, |_| {});
    assert!(search().text().is_empty());
    search().set_text("DRI_PRIME Radeon");
    assert_eq!(visible_cards(&settings.root).len(), 1);
    assert!(text().contains("Matches AMD Radeon Fixture GPU in the PCI inventory"));
    let stale = ReportView::project(
        collection::graphics_config::tests::stale_selector_example(),
        AttemptToken(91),
    )
    .unwrap();
    settings.render_inventory(&stale, |_| {});
    search().set_text("DRI_PRIME");
    assert_eq!(visible_cards(&settings.root).len(), 1);
    for expected in [
        "DRI_PRIME=1002:abcd!",
        "No installed PCI GPU matches this ID",
        "Remove DRI_PRIME · only if this GPU is no longer used",
        "Check before changing",
    ] {
        assert!(text().contains(expected), "{expected}");
    }
    assert_eq!(priority_count(&settings.root, "gsa-high"), "0");
    assert_eq!(priority_count(&settings.root, "gsa-medium"), "1");
    settle();
    for card in visible_cards(&settings.root) {
        assert!(card.width() <= window.width());
    }
    screenshot(&window, "obsolete-gpu-selector-narrow-dark.png");
    window.set_default_size(1100, 1050);
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
    settle();
    screenshot(&window, "obsolete-gpu-selector-wide-light.png");
    window.close();
    settle();
}

fn low_latency_setup_proof_is_visible_and_neutral() {
    let settings = SettingsView::new();
    let report =
        ReportView::project(collection::low_latency::tests::example(), AttemptToken(172)).unwrap();
    let received = Rc::new(RefCell::new(None));
    let details = received.clone();
    settings.render_inventory(&report, move |d| {
        details.replace(Some(d.evidence().facts.clone()));
    });
    let search = descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "settings-search")
        .unwrap()
        .downcast::<gtk::SearchEntry>()
        .unwrap();
    search.set_text("PROTON_VKD3D_LOWLATENCY matching component");
    let cards = visible_cards(&settings.root);
    assert_eq!(cards.len(), 1);
    assert!(cards[0].has_css_class("gsa-neutral"));
    assert_eq!(priority_count(&settings.root, "gsa-high"), "0");
    assert_eq!(priority_count(&settings.root, "gsa-medium"), "0");
    let text = descendants(&cards[0])
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|label| label.text().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "PROTON_VKD3D_LOWLATENCY=1",
        "Request recognized · matching component installed",
        "No recommendation yet",
        "DirectX 12",
    ] {
        assert!(text.contains(expected), "{expected}");
    }
    cards[0]
        .clone()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    assert!(received.borrow().as_ref().unwrap()[0].starts_with("Setup check:"));
    let window = adw::Window::builder()
        .title("Low-latency setup")
        .default_width(620)
        .default_height(900)
        .content(&crate::desktop::scroll(&settings.root))
        .build();
    window.add_css_class("gsa-workspace");
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    window.present();
    settle();
    assert!(cards[0].width() <= window.width());
    screenshot(&window, "low-latency-setup-narrow-dark.png");
    window.set_default_size(1100, 1050);
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
    settle();
    screenshot(&window, "low-latency-setup-wide-light.png");
    let cache = ReportView::project(
        collection::graphics_config::cache_tests::example(),
        AttemptToken(173),
    )
    .unwrap();
    settings.render_inventory(&cache, |_| {});
    descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "settings-search")
        .unwrap()
        .downcast::<gtk::SearchEntry>()
        .unwrap()
        .set_text("VKD3D_SHADER_CACHE_PATH");
    let cards = visible_cards(&settings.root);
    assert_eq!(cards.len(), 1);
    assert!(cards[0].has_css_class("gsa-medium"));
    assert_eq!(priority_count(&settings.root, "gsa-high"), "0");
    assert_eq!(priority_count(&settings.root, "gsa-medium"), "1");
    let text = descendants(&cards[0])
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|label| label.text().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "VKD3D_SHADER_CACHE_PATH=0",
        "Remove VKD3D_SHADER_CACHE_PATH=0",
        "if disabling this cache was unintended",
    ] {
        assert!(text.contains(expected), "{expected}");
    }
    settle();
    screenshot(&window, "vkd3d-cache-wide-light.png");
    window.set_default_size(620, 900);
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    settle();
    assert!(cards[0].width() <= window.width());
    screenshot(&window, "vkd3d-cache-narrow-dark.png");
    let renderer =
        ReportView::project(collection::renderer::tests::example(), AttemptToken(211)).unwrap();
    settings.render_inventory(&renderer, |_| {});
    descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "settings-search")
        .unwrap()
        .downcast::<gtk::SearchEntry>()
        .unwrap()
        .set_text("PROTON_USE_WINED3D");
    let cards = visible_cards(&settings.root);
    assert_eq!(cards.len(), 1);
    assert!(cards[0].has_css_class("gsa-medium"));
    assert_eq!(priority_count(&settings.root, "gsa-high"), "0");
    let text = descendants(&cards[0])
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|label| label.text().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "PROTON_USE_WINED3D=1",
        "Set PROTON_USE_WINED3D=0",
        "if the low-latency D3D12 path is intended",
        "WineD3D request skips VKD3D selection",
    ] {
        assert!(text.contains(expected), "{expected}");
    }
    settle();
    assert!(cards[0].width() <= window.width());
    screenshot(&window, "renderer-selection-narrow-dark.png");
    let loader = ReportView::project(
        collection::graphics_config::loader_tests::example(),
        AttemptToken(222),
    )
    .unwrap();
    settings.render_inventory(&loader, |_| {});
    descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "settings-search")
        .unwrap()
        .downcast::<gtk::SearchEntry>()
        .unwrap()
        .set_text("VK_LOADER_DRIVERS_DISABLE");
    let cards = visible_cards(&settings.root);
    assert_eq!(cards.len(), 1);
    assert!(cards[0].has_css_class("gsa-medium"));
    let text = descendants(&cards[0])
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|l| l.text().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("VK_LOADER_DRIVERS_DISABLE=*"));
    assert!(text.contains("if disabling all drivers was unintended"));
    settle();
    assert!(cards[0].width() <= window.width());
    screenshot(&window, "vulkan-driver-filter-narrow-dark.png");
    let mut stopped = collection::low_latency::tests::example();
    stopped.status = model::AnalysisStatus::Aborted;
    stopped.guard.state = crate::guard::GuardState::Aborted;
    stopped.guard.reason = Some(crate::guard::GuardReason::MonitorStale);
    let stopped = ReportView::project(stopped, AttemptToken(174)).unwrap();
    settings.render_inventory(&stopped, |_| {});
    assert!(
        !descendants(&settings.root)
            .iter()
            .any(|w| w.has_css_class("gsa-recommended") || w.has_css_class("gsa-check-row"))
    );
    assert!(
        all_labels(&settings.root)
            .iter()
            .any(|l| l == "Recommendations unavailable")
    );
    descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "settings-search")
        .unwrap()
        .downcast::<gtk::SearchEntry>()
        .unwrap()
        .set_text("PROTON_VKD3D_LOWLATENCY");
    let cards = visible_cards(&settings.root);
    assert_eq!(cards.len(), 1);
    assert!(cards[0].has_css_class("gsa-neutral"));
    let text = descendants(&cards[0])
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|label| label.text().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "PROTON_VKD3D_LOWLATENCY=1",
        "Verification stopped · game monitoring timed out",
        "Assessment incomplete",
        "Retry the assessment.",
        "Saved value · assessment unfinished",
    ] {
        assert!(text.contains(expected), "{expected}");
    }
    assert!(!text.contains("Request recognized"));
    settle();
    screenshot(&window, "low-latency-stopped-narrow-dark.png");
    let detail = crate::desktop::detail_view::DetailView::new();
    let setting = stopped
        .settings
        .iter()
        .find(|row| {
            row.control
                .as_ref()
                .is_some_and(|c| c.name == "PROTON_VKD3D_LOWLATENCY")
        })
        .unwrap();
    crate::desktop::detail_view::render(
        &detail.root,
        &crate::desktop::detail_view::DetailContent::Setting {
            setting: Box::new(setting.clone()),
            preview: false,
        },
    );
    let evidence = descendants(&detail.root)
        .into_iter()
        .find(|w| w.widget_name() == "evidence-text")
        .unwrap()
        .downcast::<gtk::TextView>()
        .unwrap();
    let buffer = evidence.buffer();
    let copy = buffer.text(&buffer.start_iter(), &buffer.end_iter(), true);
    assert!(copy.starts_with("Setup verification unavailable:"));
    assert!(copy.contains("Reason: monitor_stale"));
    assert_eq!(copy.matches("Setup verification unavailable:").count(), 1);
    window.close();
    settle();
}

fn overlapping_sources_are_visible() {
    let report =
        ReportView::project(crate::workspace::overlap_example(), AttemptToken(15)).unwrap();
    let settings = SettingsView::new();
    settings.render_inventory(&report, |_| {});
    assert_eq!(priority_count(&settings.root, "gsa-medium"), "1");
    assert_eq!(priority_count(&settings.root, "gsa-low"), "1");
    dropdown(&settings.root, "status-filter").set_selected(3);
    assert_eq!(visible_cards(&settings.root).len(), 2);
    let text = visible_cards(&settings.root)
        .iter()
        .flat_map(descendants)
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|label| label.text().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("Steam launch options: PROTON_VKD3D_LOWLATENCY=1"));
    assert!(text.contains("GOverlay config: PROTON_VKD3D_LOWLATENCY=0"));
    assert!(text.contains("edit GOverlay config"));
    let window = adw::Window::builder()
        .title("Configuration overlaps")
        .default_width(700)
        .default_height(900)
        .content(&crate::desktop::scroll(&settings.root))
        .build();
    window.add_css_class("gsa-workspace");
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
    window.present();
    settle();
    screenshot(&window, "overlap-cards-light.png");
    window.set_default_size(620, 900);
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    settle();
    for card in visible_cards(&settings.root) {
        assert!(card.width() <= window.width());
    }
    screenshot(&window, "overlap-cards-narrow-dark.png");
    window.close();
    settle();
}

fn selected_goverlay_profile_and_unset_values_are_visible() {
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

fn unresolved_launch_syntax_stays_neutral_and_separate_from_drafts() {
    let report = ReportView::project(
        crate::workspace::launch_assignment_example(),
        AttemptToken(14),
    )
    .unwrap();
    let settings = SettingsView::new();
    settings.render_inventory(&report, |_| {});
    assert_eq!(priority_count(&settings.root, "gsa-high"), "0");
    assert!(
        visible_cards(&settings.root)
            .iter()
            .all(|c| c.has_css_class("gsa-neutral"))
    );
    dropdown(&settings.root, "status-filter").set_selected(3);
    assert_eq!(visible_cards(&settings.root).len(), report.settings.len());
    let detail = crate::desktop::column();
    super::super::detail_view::render(
        &detail,
        &DetailContent::Setting {
            setting: Box::new(
                report
                    .settings
                    .iter()
                    .find(|s| s.state == FindingState::LaunchUnresolved)
                    .unwrap()
                    .clone(),
            ),
            preview: false,
        },
    );
    let text = descendants(&detail)
        .iter()
        .filter_map(|w| w.downcast_ref::<gtk::Label>())
        .map(|w| w.text().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("PROTON_VKD3D_LOWLATENCY=1"));
    assert!(text.contains("NAME=value wrapper %command%"));
    assert!(text.contains("use its generated launch line"));
    assert!(!text.contains("Insert env"));
    assert!(!text.contains("Pending review"));
    let window = adw::Window::builder()
        .title("Launch options · Environment placement")
        .default_width(680)
        .default_height(840)
        .content(&crate::desktop::scroll(&detail))
        .build();
    window.add_css_class("gsa-workspace");
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    window.present();
    settle();
    screenshot(&window, "launch-syntax-details-dark.png");
    window.close();
    settle();
}

fn component_session_labels_are_visible() {
    let mut input = crate::workspace::pacing_example();
    input.pacing.clear();
    input.advice_context = crate::advice::tests::report(730, false).advice_context;
    input.runner_components = serde_json::from_value(serde_json::json!([{
        "component":"dxvk", "revision":"0123456789abcdef0123456789abcdef01234567",
        "tag":{"major":3,"minor":1,"patch":1,"commits_after_tag":97}, "checkout":"recorded"
    }]))
    .unwrap();
    let text = include_str!("../../../tests/fixtures/proton-session.txt")
        .replace("DXVK: v3.1.1", "DXVK: v3.1.1-97-g0123456789abcde-pcos");
    input.session_log = Some(
        crate::collection::session_log::parse(text.as_bytes(), 730, "a".repeat(64), None).unwrap(),
    );
    let report = ReportView::project(input, AttemptToken(40)).unwrap();
    let selected = Rc::new(RefCell::new(None));
    let received = selected.clone();
    let panel = overview::components_panel(
        &report,
        Rc::new(move |detail| {
            received.replace(Some(detail.evidence().facts.clone()));
        }),
    );
    let window = adw::Window::builder()
        .title("Component session comparison")
        .default_width(620)
        .default_height(900)
        .content(&crate::desktop::scroll(&panel))
        .build();
    window.add_css_class("gsa-workspace");
    window.present();
    settle();
    let labels: Vec<_> = descendants(&panel)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|l| l.text().to_string())
        .collect();
    for expected in [
        "Selected runner",
        "Imported session",
        "3.1.1 + 97 commits",
        "v3.1.1-97-g0123456789abcde-pcos",
        "Revision prefix matches",
        "Runner build unavailable",
    ] {
        assert!(
            labels.iter().any(|l| l == expected),
            "Missing component comparison: {expected}"
        );
    }
    for button in descendants(&panel)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
    {
        assert!(button.width() <= window.width());
        if button.widget_name() == "component-summary-DXVK" {
            button.emit_clicked();
        }
    }
    assert!(
        selected
            .borrow()
            .as_ref()
            .unwrap()
            .iter()
            .any(|f| f.contains("custom-build"))
    );
    assert!(
        descendants(&panel)
            .iter()
            .all(|w| !w.has_css_class("gsa-high") && !w.has_css_class("gsa-positive"))
    );
    screenshot(&window, "component-session-narrow.png");
    window.close();
    settle();

    let report = ReportView::project(
        crate::collection::graphics::artifacts::tests::example(),
        AttemptToken(218),
    )
    .unwrap();
    let panel = overview::components_panel(&report, Rc::new(|_| {}));
    let window = adw::Window::builder()
        .title("Installed component reference matches")
        .default_width(620)
        .default_height(900)
        .content(&crate::desktop::scroll(&panel))
        .build();
    window.add_css_class("gsa-workspace");
    window.present();
    settle();
    let labels: Vec<_> = descendants(&panel)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|l| l.text().to_string())
        .collect();
    for expected in [
        "8 of 8 reference DLLs matched",
        "4 of 4 reference DLLs matched",
        "2 of 2 reference DLLs matched",
    ] {
        assert!(labels.iter().any(|l| l == expected));
    }
    assert!(
        descendants(&panel)
            .iter()
            .all(|w| !w.has_css_class("gsa-high") && !w.has_css_class("gsa-positive"))
    );
    screenshot(&window, "component-artifacts-narrow.png");
    window.close();
    settle();
}

fn pacing_sources_are_readable() {
    let mut input = crate::workspace::pacing_example();
    input.runner_components = serde_json::from_value(serde_json::json!([{
        "component":"dxvk", "revision":"0123456789abcdef0123456789abcdef01234567",
        "tag":{"major":3,"minor":1,"patch":1,"commits_after_tag":null}, "checkout":"recorded"
    }]))
    .unwrap();
    let report = ReportView::project(input, AttemptToken(12)).unwrap();
    let settings = SettingsView::new();
    let selected = Rc::new(RefCell::new(None));
    let received = selected.clone();
    settings.render_inventory(&report, move |detail| {
        received.replace(Some(detail.evidence().facts.clone()));
    });
    let window = adw::Window::builder()
        .title("Frame-pacing sources")
        .default_width(1000)
        .default_height(900)
        .content(&crate::desktop::scroll(&settings.root))
        .build();
    window.add_css_class("gsa-workspace");
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
    window.present();
    settle();
    assert_eq!(visible_cards(&settings.root).len(), 6);
    result_stack(&settings).set_visible_child_name("evidence");
    settle();
    let component_panel = descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "graphics-components-overview")
        .unwrap();
    assert!(
        component_panel.is_mapped(),
        "versions must be visible without expanding evidence"
    );
    let component_button = |name: &str| {
        descendants(&component_panel)
            .into_iter()
            .find(|w| w.widget_name() == format!("component-summary-{name}"))
            .unwrap()
            .downcast::<gtk::Button>()
            .unwrap()
    };
    component_button("DXVK").emit_clicked();
    assert!(
        selected
            .borrow()
            .as_ref()
            .unwrap()
            .iter()
            .any(|f| f.contains("0123456789abcdef0123456789abcdef01234567"))
    );
    component_button("VKD3D-Proton").emit_clicked();
    assert!(
        selected
            .borrow()
            .as_ref()
            .unwrap()
            .iter()
            .any(|f| f.contains("does not mean it is missing or broken"))
    );
    dropdown(&settings.root, "category-filter").set_selected(SetupArea::System as u32 + 1);
    assert!(
        component_panel.is_mapped(),
        "setting filters must not hide version information"
    );
    dropdown(&settings.root, "category-filter").set_selected(0);
    descendants(&settings.root)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Expander>().ok())
        .find(|e| e.label().as_deref() == Some("Graphics components"))
        .unwrap()
        .set_expanded(true);
    settle();
    let metadata_button = descendants(&settings.root)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| {
            descendants(b)
                .iter()
                .filter_map(|w| w.downcast_ref::<gtk::Label>())
                .any(|l| l.text() == "DXVK · Selected runner: 3.1.1")
        })
        .expect("runner build metadata belongs under Evidence & coverage");
    metadata_button.emit_clicked();
    assert!(
        selected
            .borrow()
            .as_ref()
            .unwrap()
            .iter()
            .any(|f| f.contains("0123456789abcdef0123456789abcdef01234567"))
    );
    let card = visible_cards(&settings.root)
        .into_iter()
        .find(|c| c.widget_name().ends_with(":pacing:fps_limit"))
        .unwrap();
    card.downcast::<gtk::Button>().unwrap().emit_clicked();
    assert!(
        selected
            .borrow()
            .as_ref()
            .unwrap()
            .iter()
            .any(|f| f.contains("30 FPS"))
    );
    let labels: Vec<_> = descendants(&settings.root)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .map(|l| l.text().to_string())
        .collect();
    assert!(
        labels
            .iter()
            .any(|s| s == "59.94 FPS / 120 FPS / Unlimited")
    );
    assert!(labels.iter().any(|s| s == "Executable section unresolved"));
    for expected in [
        "VKD3D_FRAME_RATE=59.94",
        "DXVK_FRAME_RATE=120",
        "Legacy option · removed in upstream DXVK 3.0",
    ] {
        assert!(
            labels.iter().any(|s| s == expected),
            "Missing pacing label: {expected}"
        );
    }
    result_stack(&settings).set_visible_child_name("settings");
    settle();
    screenshot(&window, "pacing-sources-light.png");
    window.set_default_size(620, 900);
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    settle();
    for card in visible_cards(&settings.root) {
        assert!(card.width() <= window.width());
    }
    screenshot(&window, "pacing-sources-narrow-dark.png");
    window.close();
    settle();
    assessment_details_can_be_copied(report);
}

fn assessment_details_can_be_copied(report: ReportView) {
    use std::{sync::Arc, time::SystemTime};
    let attempt = Arc::new(AttemptRecord {
        token: report.token,
        number: 1,
        owner_key: report.installation.key.clone(),
        installation: report.installation.clone(),
        started_wall: SystemTime::UNIX_EPOCH,
        started_monotonic: Instant::now(),
        stage: None,
        duration: Some(Duration::from_secs(1)),
        elapsed: "1 second".into(),
        outcome: Some(AttemptOutcome::Returned(Arc::new(report))),
    });
    let mut session = InstallationSession::default();
    session.viewed_result = Some(ViewedResult::Finalized(attempt));
    let summary = crate::desktop::attempt_view::summary_text(Some(&session));
    assert!(summary.contains("DXVK: 3.1.1") && summary.contains("6 settings"));
    assert!(summary.contains("VKD3D-Proton: Not available"));
    let root = crate::desktop::column();
    crate::desktop::attempt_view::render_summary(&root, &summary);
    descendants(&root)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::Expander>().ok())
        .unwrap()
        .set_expanded(true);
    let window = adw::Window::builder()
        .title("Assessment details")
        .default_width(620)
        .default_height(900)
        .content(&crate::desktop::scroll(&root))
        .build();
    window.add_css_class("gsa-workspace");
    window.present();
    settle();
    let text = descendants(&root)
        .into_iter()
        .find(|w| w.widget_name() == "assessment-text")
        .unwrap()
        .downcast::<gtk::TextView>()
        .unwrap();
    assert!(!text.is_editable() && !text.accepts_tab());
    let buffer = text.buffer();
    let expected = buffer.text(&buffer.start_iter(), &buffer.end_iter(), true);
    assert!(
        expected.starts_with(&summary) && expected.contains("Results are not saved automatically")
    );
    text.grab_focus();
    text.emit_select_all(true);
    let (start, end) = buffer.selection_bounds().unwrap();
    assert_eq!(buffer.text(&start, &end, true), expected);
    text.emit_copy_clipboard();
    assert_eq!(
        glib::MainContext::default()
            .block_on(text.clipboard().read_text_future())
            .unwrap()
            .unwrap(),
        expected
    );
    buffer.select_range(&buffer.start_iter(), &buffer.iter_at_offset(5));
    text.clipboard().set_text("Synthetic previous clipboard");
    descendants(&root)
        .into_iter()
        .find(|w| w.widget_name() == "copy-assessment")
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    assert_eq!(
        glib::MainContext::default()
            .block_on(text.clipboard().read_text_future())
            .unwrap()
            .unwrap(),
        expected
    );
    settle();
    screenshot(&window, "assessment-copy-dark.png");
    window.close();
    settle();
}

fn gamescope_limits_are_readable() {
    let report =
        ReportView::project(crate::workspace::gamescope_example(), AttemptToken(11)).unwrap();
    let settings = SettingsView::new();
    let selected = Rc::new(RefCell::new(None));
    let received = selected.clone();
    settings.render_inventory(&report, move |detail| {
        received.replace(Some(detail.evidence().facts.clone()));
    });
    let window = adw::Window::builder()
        .title("Configured frame limits")
        .default_width(1000)
        .default_height(850)
        .content(&settings.root)
        .build();
    window.add_css_class("gsa-workspace");
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
    window.present();
    settle();
    assert_eq!(visible_cards(&settings.root).len(), 3);
    let labels: Vec<_> = descendants(&settings.root)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Label>().ok())
        .map(|label| label.text().to_string())
        .collect();
    assert!(labels.iter().any(|text| text == "144 FPS · configured"));
    assert!(labels.iter().any(|text| text == "Not declared"));
    assert!(labels.iter().any(|text| text == "59 · refresh-dependent"));
    let foreground = visible_cards(&settings.root)
        .into_iter()
        .find(|card| card.widget_name().ends_with(":--nested-refresh"))
        .unwrap();
    foreground.downcast::<gtk::Button>().unwrap().emit_clicked();
    assert!(
        selected
            .borrow()
            .as_ref()
            .unwrap()
            .iter()
            .any(|fact| fact.contains("120 → 144"))
    );
    screenshot(&window, "gamescope-limits-light.png");
    window.set_default_size(620, 850);
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    settle();
    for card in visible_cards(&settings.root) {
        assert!(card.width() <= window.width());
    }
    screenshot(&window, "gamescope-limits-narrow-dark.png");
    window.close();
    settle();
}

fn structured_details_keep_conditions_and_draft_boundaries() {
    use crate::desktop::detail_view::{self, DetailContent, DetailView};
    let view =
        ReportView::project(crate::workspace::priority_examples(), AttemptToken(10)).unwrap();
    let cleanup = view
        .settings
        .iter()
        .find(|s| s.priority == FindingPriority::Low)
        .unwrap();
    let draft = view.settings.iter().find(|s| s.preview.is_some()).unwrap();
    let settings = SettingsView::new();
    let page = crate::desktop::column();
    page.append(&label("Synthetic recommendation details", "display"));
    page.append(&settings.root);
    let window = adw::Window::builder()
        .title("GameSetupAdvisor")
        .default_width(1000)
        .default_height(1000)
        .content(&crate::desktop::scroll(&page))
        .build();
    window.add_css_class("gsa-workspace");
    let detail = Rc::new(DetailView::new());
    let received = detail.clone();
    let parent = window.downgrade();
    settings.render_inventory(&view, move |content| {
        if let Some(window) = parent.upgrade() {
            received.show(&content, &window);
        }
    });
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
    window.present();
    settle();
    descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == cleanup.detail.id)
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    settle();
    assert!(
        detail.root.is_mapped(),
        "the real card opens the detail dialog"
    );
    let mut sections = vec![];
    let mut child = detail.root.first_child();
    while let Some(widget) = child {
        sections.push(widget.widget_name().to_string());
        child = widget.next_sibling();
    }
    let position = |name: &str| sections.iter().position(|s| s == name).unwrap();
    assert!(position("change-conditions") < position("change-instruction"));
    assert!(position("change-instruction") < position("change-undo"));
    assert!(position("change-undo") < position("supporting-evidence"));
    let evidence = descendants(&detail.root)
        .into_iter()
        .find(|w| w.widget_name() == "supporting-evidence")
        .unwrap()
        .downcast::<gtk::Expander>()
        .unwrap();
    assert!(!evidence.is_expanded());
    screenshot(&window, "change-details-light.png");
    let scroll = detail
        .root
        .ancestor(gtk::ScrolledWindow::static_type())
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    scroll.vadjustment().set_value(scroll.vadjustment().upper());
    settle();
    let undo = descendants(&detail.root)
        .into_iter()
        .find(|w| w.widget_name() == "change-undo")
        .unwrap();
    let bounds = undo.compute_bounds(&scroll).unwrap();
    assert!(
        bounds.y() >= 0.0 && bounds.y() + bounds.height() <= scroll.height() as f32,
        "undo instructions must be reachable in the scrolled dialog"
    );
    screenshot(&window, "change-details-undo.png");
    evidence.set_expanded(true);
    settle();
    let evidence_text = descendants(&detail.root)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::TextView>().ok())
        .unwrap();
    assert!(!evidence_text.is_editable() && !evidence_text.accepts_tab());
    let expected = cleanup.detail.facts.join("\n\n");
    assert!(expected.contains("github.com/CachyOS"));
    evidence_text.emit_select_all(true);
    let buffer = evidence_text.buffer();
    let (start, end) = buffer.selection_bounds().unwrap();
    assert_eq!(buffer.text(&start, &end, true), expected);
    evidence_text.emit_copy_clipboard();
    let clipboard = evidence_text.clipboard();
    let copied = glib::MainContext::default()
        .block_on(clipboard.read_text_future())
        .unwrap()
        .unwrap();
    assert_eq!(copied, expected);
    // Copy all must ignore the current partial selection and replace prior contents.
    buffer.select_range(&buffer.start_iter(), &buffer.iter_at_offset(6));
    clipboard.set_text("Synthetic previous clipboard");
    descendants(&detail.root)
        .into_iter()
        .find(|w| w.widget_name() == "copy-evidence")
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    let copied = glib::MainContext::default()
        .block_on(clipboard.read_text_future())
        .unwrap()
        .unwrap();
    assert_eq!(copied, expected);
    assert_eq!(
        buffer.text(&buffer.start_iter(), &buffer.end_iter(), true),
        expected
    );
    scroll.vadjustment().set_value(scroll.vadjustment().upper());
    settle();
    screenshot(&window, "evidence-selection-copy-light.png");
    let texts = |root: &gtk::Box| {
        descendants(root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Label>().ok())
            .map(|l| l.text().to_string())
            .collect::<Vec<_>>()
    };
    let close = descendants(&window)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.label().is_some_and(|s| s == "Close details"))
        .unwrap();
    close.emit_clicked();
    settle();
    assert!(!detail.root.is_mapped());

    let draft_content = |preview| DetailContent::Setting {
        setting: Box::new(draft.clone()),
        preview,
    };
    detail_view::render(&detail.root, &draft_content(false));
    assert!(
        !descendants(&detail.root)
            .iter()
            .any(|w| w.widget_name() == "change-instruction")
    );
    window.set_default_size(620, 900);
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    detail.show(&draft_content(true), &window);
    settle();
    assert!(
        !descendants(&detail.root)
            .iter()
            .any(|w| w.has_css_class("gsa-recommended"))
    );
    assert_eq!(
        scroll.vadjustment().value(),
        0.0,
        "a different finding opens at the top"
    );
    let labels = texts(&detail.root);
    assert!(labels.iter().any(|s| s == "Proposed manual change"));
    assert!(
        labels
            .iter()
            .any(|s| s.contains("This change has not been approved"))
    );
    assert!(
        !labels
            .iter()
            .any(|s| s == "Low priority" || s == "Medium priority" || s == "High priority")
    );
    for child in descendants(&detail.root) {
        assert!(
            child.width() <= window.width(),
            "detail content must fit a narrow window"
        );
    }
    screenshot(&window, "change-details-narrow-draft.png");
    close.emit_clicked();
    settle();
    let mut interrupted = crate::workspace::priority_examples();
    interrupted.status = model::AnalysisStatus::Aborted;
    interrupted.guard.state = crate::guard::GuardState::Aborted;
    let interrupted = ReportView::project(interrupted, AttemptToken(11)).unwrap();
    let row = interrupted
        .settings
        .iter()
        .find(|s| s.state == FindingState::Withheld)
        .unwrap();
    detail_view::render(
        &detail.root,
        &DetailContent::Setting {
            setting: Box::new(row.clone()),
            preview: true,
        },
    );
    assert!(
        !descendants(&detail.root)
            .iter()
            .any(|w| w.widget_name() == "change-instruction" || w.widget_name() == "change-undo")
    );
    window.close();
    settle();
}

fn priorities_are_visible() {
    let report =
        ReportView::project(crate::workspace::priority_examples(), AttemptToken(9)).unwrap();
    let settings = SettingsView::new();
    settings.render_inventory(&report, |_| {});
    let page = crate::desktop::column();
    page.append(&label("Recommendation priorities", "display"));
    page.append(&label(
        "Synthetic examples · Colors indicate review order",
        "metadata",
    ));
    page.append(&settings.root);
    let window = adw::Window::builder()
        .title("GameSetupAdvisor")
        .default_width(1100)
        .default_height(1050)
        .content(&crate::desktop::scroll(&page))
        .build();
    window.add_css_class("gsa-workspace");
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
    window.present();
    settle();
    let cards = visible_cards(&settings.root);
    for (card, (tone, caption)) in cards.iter().zip([
        ("gsa-medium", "Check before changing"),
        ("gsa-low", "Check before changing"),
        ("gsa-good", "Matches recommendation"),
        ("gsa-neutral", "Advice is inconclusive"),
    ]) {
        assert!(card.has_css_class(tone));
        assert!(
            descendants(card).iter().any(|w| w
                .clone()
                .downcast::<gtk::Label>()
                .is_ok_and(|l| l.text() == caption)),
            "color must have a text equivalent: {caption}"
        );
    }
    assert!(
        cards.iter().skip(4).all(|c| c.has_css_class("gsa-neutral")),
        "drafts and unassessed values stay neutral"
    );
    assert!(descendants(&cards[1]).iter().any(|w| {
        w.clone()
            .downcast::<gtk::Label>()
            .is_ok_and(|l| l.text().contains("PROTON_ENABLE_WAYLAND"))
    }));
    assert_eq!(
        priority_count(&settings.root, "gsa-neutral"),
        cards.len().to_string()
    );
    assert_eq!(priority_count(&settings.root, "gsa-high"), "0");
    assert!(priority_filter(&settings.root, "gsa-high").has_css_class("gsa-empty"));
    for tone in ["gsa-medium", "gsa-low"] {
        assert_eq!(priority_count(&settings.root, tone), "1");
        assert!(!priority_filter(&settings.root, tone).has_css_class("gsa-empty"));
    }
    screenshot(&window, "priorities-light.png");
    priority_filter(&settings.root, "gsa-high").emit_clicked();
    let high = visible_cards(&settings.root);
    assert!(
        high.is_empty(),
        "conflicting advice is not an established setup problem"
    );
    assert_eq!(
        priority_count(&settings.root, "gsa-low"),
        "1",
        "other priority counts stay available"
    );
    settings.render_inventory(&report, |_| {});
    assert!(priority_filter(&settings.root, "gsa-high").is_active());
    assert_eq!(
        visible_cards(&settings.root).len(),
        0,
        "priority survives same-result navigation"
    );
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    priority_filter(&settings.root, "gsa-neutral").emit_clicked();
    settle();
    screenshot(&window, "priorities-dark.png");
    priority_filter(&settings.root, "gsa-low").emit_clicked();
    priority_filter(&settings.root, "gsa-low").emit_clicked();
    assert!(priority_filter(&settings.root, "gsa-low").is_active());
    let low = visible_cards(&settings.root);
    assert_eq!(
        low.len(),
        1,
        "Keep is green but is not a low-priority change"
    );
    assert_eq!(low[0].widget_name(), report.settings[1].detail.id);
    window.set_default_size(620, 900);
    settle();
    for card in visible_cards(&settings.root) {
        assert!(
            card.width() <= window.width(),
            "priority cards fit a narrow window"
        );
        for child in descendants(&card) {
            assert!(
                child.width() <= card.width(),
                "card content must wrap within the card"
            );
        }
    }
    for button in descendants(&settings.root)
        .into_iter()
        .filter(|w| w.has_css_class("gsa-priority-filter"))
    {
        for child in descendants(&button) {
            assert!(
                child.width() <= button.width(),
                "priority controls fit narrow windows"
            );
        }
    }
    screenshot(&window, "priorities-narrow.png");
    dropdown(&settings.root, "category-filter").set_selected(report.settings[0].area as u32 + 1);
    assert!(
        visible_cards(&settings.root).is_empty(),
        "priority intersects category"
    );
    assert_eq!(priority_count(&settings.root, "gsa-low"), "0");
    assert!(priority_filter(&settings.root, "gsa-low").has_css_class("gsa-empty"));
    assert_eq!(priority_count(&settings.root, "gsa-high"), "0");
    dropdown(&settings.root, "category-filter").set_selected(0);
    dropdown(&settings.root, "status-filter").set_selected(2);
    let preview = descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "draft-preview")
        .unwrap()
        .downcast::<gtk::CheckButton>()
        .unwrap();
    preview.set_active(true);
    assert!(visible_cards(&settings.root).is_empty());
    for tone in ["gsa-high", "gsa-medium", "gsa-low"] {
        assert_eq!(
            priority_count(&settings.root, tone),
            "0",
            "draft preview never ranks proposals"
        );
    }
    assert!(
        descendants(&settings.root)
            .into_iter()
            .any(|w| w.widget_name() == "settings-no-matches" && w.is_visible())
    );
    let reset = descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "reset-filters")
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap();
    reset.emit_clicked();
    assert!(priority_filter(&settings.root, "gsa-neutral").is_active());
    assert_eq!(dropdown(&settings.root, "status-filter").selected(), 0);
    assert_eq!(dropdown(&settings.root, "category-filter").selected(), 0);
    assert_eq!(visible_cards(&settings.root).len(), cards.len());
    assert!(
        preview.is_active(),
        "resetting filters keeps the explicit preview choice"
    );
    assert!(!reset.is_sensitive());
    priority_filter(&settings.root, "gsa-medium").emit_clicked();
    let next =
        ReportView::project(crate::workspace::priority_examples(), AttemptToken(10)).unwrap();
    settings.render_inventory(&next, |_| {});
    assert!(priority_filter(&settings.root, "gsa-neutral").is_active());
    assert_eq!(
        visible_cards(&settings.root).len(),
        cards.len(),
        "a fresh result starts with all findings"
    );
    settings.render_inventory(&report, |_| {});
    assert!(
        priority_filter(&settings.root, "gsa-medium").is_active(),
        "another result does not overwrite the earlier priority choice"
    );
    window.close();
    settle();
}

fn draft_preview_is_explicit() {
    let mut capture = crate::advice::tests::cs2();
    capture.game.key = "steam-native-730-0123456789ab".into();
    capture.game.title = "Counter-Strike 2".into();
    capture.configured_tools.insert(
        "goverlay.fgmod.export.PROTON_ENABLE_WAYLAND".into(),
        model::SettingValue::Integer(1),
    );
    capture.advice = Some(crate::advice::assess(&capture, false).unwrap());
    let view = ReportView::project(capture.clone(), AttemptToken(7)).unwrap();
    let settings = SettingsView::new();
    let selected = Rc::new(RefCell::new(Vec::new()));
    let received = selected.clone();
    settings.render_inventory(&view, move |detail| {
        received.replace(detail.evidence().facts.clone());
    });
    let toggle = |root: &gtk::Box| {
        descendants(root)
            .into_iter()
            .find(|w| w.widget_name() == "draft-preview")
            .unwrap()
            .downcast::<gtk::CheckButton>()
            .unwrap()
    };
    let preview = toggle(&settings.root);
    assert!(preview.is_visible() && !preview.is_active());
    let labels = |root: &gtk::Box| {
        descendants(root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Label>().ok())
            .map(|l| l.text().to_string())
            .collect::<Vec<_>>()
    };
    assert!(
        !labels(&settings.root)
            .iter()
            .any(|s| s == "Unreviewed idea")
    );
    let cleanup = view
        .settings
        .iter()
        .find(|s| s.title == "Native game · Proton declarations")
        .unwrap();
    assert_eq!(cleanup.state, FindingState::Conditional);
    assert!(
        labels(&settings.root)
            .iter()
            .any(|s| s.starts_with("Remove unused Proton options"))
    );
    descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == cleanup.detail.id)
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    assert!(
        selected
            .borrow()
            .iter()
            .any(|s| s.starts_with("Manual change:"))
    );
    assert!(selected.borrow().iter().any(|s| s.starts_with("Undo:")));
    preview.set_active(true);
    assert!(
        labels(&settings.root)
            .iter()
            .any(|s| s == "Unreviewed idea")
    );
    let row = view
        .settings
        .iter()
        .find(|s| s.title == "CS2 · Low latency")
        .unwrap();
    descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == row.detail.id)
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    assert!(
        selected
            .borrow()
            .iter()
            .any(|s| s.starts_with("Condition:"))
    );
    assert!(selected.borrow().iter().any(|s| s.starts_with("Undo:")));
    dropdown(&settings.root, "status-filter").set_selected(1);
    let approved = visible_cards(&settings.root);
    assert_eq!(
        approved.len(),
        1,
        "preview must not promote the latency draft into approved advice"
    );
    assert_eq!(approved[0].widget_name(), cleanup.detail.id);
    dropdown(&settings.root, "status-filter").set_selected(2);
    assert_eq!(visible_cards(&settings.root).len(), 1);
    dropdown(&settings.root, "status-filter").set_selected(0);
    settings.render_inventory(&view, |_| {});
    assert!(
        toggle(&settings.root).is_active(),
        "retain preview within the same result"
    );
    let page = crate::desktop::column();
    page.append(&label("Counter-Strike 2", "display"));
    page.append(&label(
        "Synthetic setup · Recommendation review",
        "metadata",
    ));
    page.append(&settings.root);
    let shell = adw::ToolbarView::new();
    shell.add_top_bar(&adw::HeaderBar::new());
    shell.set_content(Some(&crate::desktop::scroll(&page)));
    let window = adw::Window::builder()
        .title("GameSetupAdvisor")
        .default_width(980)
        .default_height(820)
        .content(&shell)
        .build();
    window.add_css_class("gsa-workspace");
    window.present();
    settle();
    screenshot(&window, "reviewed-cleanup.png");
    let fresh = ReportView::project(capture, AttemptToken(8)).unwrap();
    settings.render_inventory(&fresh, |_| {});
    assert!(
        !toggle(&settings.root).is_active(),
        "new results require an explicit preview choice"
    );
    window.close();
    settle();
}

fn library_separates_manual_profiles() {
    use collection::{InstallationKind, Launcher};
    let capture = capture();
    let mut games = vec![capture.game.clone()];
    let second_key = "steam-native-900000002-0123456789ac";
    games.push(collection::GameSummary {
        key: second_key.into(),
        title: "Écho Straße Ω".into(),
        instance: capture.game.instance.clone(),
        build: None,
    });
    for (key, profile) in [
        ("manual-0123456789ab", "default"),
        ("manual-0123456789ac", "low-latency"),
    ] {
        games.push(collection::GameSummary {
            key: key.into(),
            title: format!("synthetic-observatory ({profile})"),
            instance: "manual".into(),
            build: None,
        });
    }
    let mut instances = vec![capture.integration];
    let lutris_key = "lutris-native-0123456789ab";
    for (id, launcher, kind, key, title) in [
        (
            "lutris-native",
            Launcher::Lutris,
            InstallationKind::Native,
            lutris_key,
            capture.game.title.as_str(),
        ),
        (
            "steam-flatpak",
            Launcher::Steam,
            InstallationKind::Flatpak,
            "steam-flatpak-900000001-0123456789ac",
            capture.game.title.as_str(),
        ),
        (
            "heroic-flatpak",
            Launcher::Heroic,
            InstallationKind::Flatpak,
            "heroic-flatpak-0123456789ab",
            "Harbour Light",
        ),
        (
            "faugus-native",
            Launcher::Faugus,
            InstallationKind::Native,
            "faugus-native-0123456789ab",
            "Frostline",
        ),
    ] {
        instances.push(collection::Instance {
            id: id.into(),
            launcher,
            installation: kind,
            policy: collection::IntegrationPolicy::Auto,
            detected: true,
            format: "synthetic".into(),
        });
        games.push(collection::GameSummary {
            key: key.into(),
            title: title.into(),
            instance: id.into(),
            build: None,
        });
    }
    instances.push(collection::Instance {
        id: "manual".into(),
        launcher: collection::Launcher::Manual,
        installation: collection::InstallationKind::Manual,
        policy: collection::IntegrationPolicy::Enabled,
        detected: true,
        format: "registration-v1".into(),
    });
    let report = collection::DiscoveryReport {
        schema_version: model::SchemaVersion::V1,
        envelope: collection::DiscoveryEnvelope::Discovery,
        tool: model::Tool::Gamesetupadvisor,
        tool_version: "synthetic".into(),
        games,
        instances,
        support_tools: vec![],
        coverage: vec![],
    };
    let mut session = WorkspaceSession::default();
    session.intent(SessionIntent::Refresh);
    session.apply(JobEvent::Discovered {
        token: AttemptToken(1),
        result: Ok(DiscoveryView::project(&report)),
    });
    let library = crate::desktop::LibraryView::new();
    let selected = Rc::new(RefCell::new(None));
    let received = selected.clone();
    library.connect_intent(move |intent| {
        if let SessionIntent::Activate(key) = intent {
            received.replace(Some(key));
        }
    });
    library.render(&session);
    let window = adw::Window::builder()
        .title("Library regression")
        .default_width(800)
        .default_height(700)
        .content(&library.root)
        .build();
    window.add_css_class("gsa-workspace");
    window.present();
    settle();
    let widgets = descendants(&library.root);
    let list = widgets
        .iter()
        .find_map(|w| w.clone().downcast::<gtk::GridView>().ok())
        .unwrap();
    assert_eq!(
        list.model().unwrap().n_items(),
        6,
        "saved profiles must not appear as installed games"
    );
    assert_eq!(
        descendants(&list)
            .iter()
            .filter(|w| w.has_css_class("gsa-cover-monogram"))
            .count(),
        6,
        "games without art remain identifiable and selectable"
    );
    let check_covers = || {
        for cover in descendants(&list)
            .into_iter()
            .filter(|w| w.has_css_class("gsa-cover"))
        {
            assert!(
                (2 * cover.height() - 3 * cover.width()).abs() <= 2,
                "portrait art must fit its tile at {} × {}",
                cover.width(),
                cover.height()
            );
        }
    };
    check_covers();
    let manual = widgets
        .iter()
        .find_map(|w| {
            w.clone().downcast::<gtk::Expander>().ok().filter(|e| {
                e.label()
                    .is_some_and(|s| s.starts_with("Saved manual profiles"))
            })
        })
        .unwrap();
    assert!(!manual.is_expanded());
    manual.set_expanded(true);
    let buttons: Vec<_> = descendants(&manual)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .collect();
    assert_eq!(buttons.len(), 2);
    buttons[1].emit_clicked();
    assert_eq!(selected.borrow().as_deref(), Some("manual-0123456789ac"));
    selected.replace(None);
    manual.set_expanded(false);
    let search = widgets
        .iter()
        .find_map(|w| w.clone().downcast::<gtk::SearchEntry>().ok())
        .unwrap();
    let no_matches = widgets
        .iter()
        .find(|w| w.widget_name() == "library-no-matches")
        .unwrap();
    let launcher_button = |name: &str| {
        widgets
            .iter()
            .filter_map(|w| w.clone().downcast::<gtk::ToggleButton>().ok())
            .find(|button| {
                button.has_css_class("gsa-launcher-filter")
                    && descendants(button).iter().any(|w| {
                        w.downcast_ref::<gtk::Label>()
                            .is_some_and(|label| label.text() == name)
                    })
            })
            .unwrap()
    };
    let all = launcher_button("All launchers");
    let lutris = launcher_button("Lutris");
    let profiles = launcher_button("Manual profiles");
    let launcher_count = |name: &str| {
        descendants(&launcher_button(name))
            .into_iter()
            .find(|w| w.has_css_class("gsa-launcher-count"))
            .unwrap()
            .downcast::<gtk::Label>()
            .unwrap()
            .text()
            .parse::<usize>()
            .unwrap()
    };
    assert!(all.is_active());
    assert_eq!(launcher_count("Steam"), 3);
    assert_eq!(launcher_count("Lutris"), 1);
    assert_eq!(launcher_count("Manual profiles"), 2);
    for name in ["Steam", "Lutris", "Faugus", "Heroic"] {
        assert!(
            widgets.iter().any(|w| {
                w.has_css_class("gsa-launcher-tag")
                    && w.has_css_class(&format!("gsa-launcher-{}", name.to_ascii_lowercase()))
                    && w.downcast_ref::<gtk::Label>()
                        .is_some_and(|l| l.text() == name)
            }),
            "missing {name} tag"
        );
    }
    assert!(
        buttons.iter().all(|button| descendants(button)
            .iter()
            .any(|w| w.has_css_class("gsa-launcher-manual")
                && w.downcast_ref::<gtk::Label>()
                    .is_some_and(|l| l.text() == "Manual")))
    );
    search.set_text("  STRASSE e\u{301}CHO steam  ");
    settle();
    assert_eq!(
        list.model().unwrap().n_items(),
        1,
        "Unicode and launcher search intersect"
    );
    assert!(!manual.is_visible());
    assert!(!no_matches.is_visible());
    assert!(
        selected.borrow().is_none(),
        "Filtering must not activate a game"
    );
    let result = descendants(&list)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::Button>().ok())
        .unwrap();
    assert_eq!(
        result.action_target_value().unwrap().get::<u32>(),
        Some(0),
        "Action position follows the filtered model"
    );
    list.emit_by_name::<()>("activate", &[&0u32]);
    assert_eq!(
        selected.borrow().as_deref(),
        Some(second_key),
        "Filtered position zero must retain the second installation's full key"
    );
    library.render(&session);
    library.restore(&ViewAnchor {
        focused_key: Some(second_key.into()),
        scroll_y: 0.0,
    });
    settle();
    assert_eq!(
        list.model().unwrap().n_items(),
        1,
        "Navigation retains the query"
    );
    assert!(
        result.width() < 300,
        "a single search result keeps its cover size"
    );
    assert!(
        result.has_focus(),
        "Return focuses the filtered installation"
    );
    screenshot(&window, "library-search.png");
    let captured = crate::workspace::history::LibraryResult {
        advice: crate::workspace::history::LibraryAdvice::Changes(1),
        saved: true,
        captured_ms: 1_795_086_400_000,
    };
    library.set_saved(Ok([(second_key.into(), captured)].into()));
    library.render(&session);
    settle();
    assert!(
        result.has_focus(),
        "Publishing a badge must preserve the focused game button"
    );
    library.set_saved(Ok(Default::default()));
    library.render(&session);
    search.set_text("low-latency");
    settle();
    assert_eq!(list.model().unwrap().n_items(), 0);
    assert_eq!(launcher_count("Steam"), 0);
    assert_eq!(launcher_count("Manual profiles"), 1);
    assert!(manual.is_visible() && manual.is_expanded());
    assert_eq!(buttons.iter().filter(|b| b.is_visible()).count(), 1);
    assert!(!buttons[0].is_visible());
    assert!(buttons[1].is_visible());
    window.set_default_size(620, 780);
    settle();
    screenshot(&window, "library-profile-search.png");
    search.set_text("nothing matches");
    assert!(no_matches.is_visible());
    assert!(!manual.is_visible());
    settle();
    screenshot(&window, "library-no-matches.png");
    search.emit_by_name::<()>("stop-search", &[]);
    assert!(search.text().is_empty());
    assert_eq!(list.model().unwrap().n_items(), 6);
    assert!(
        !manual.is_expanded(),
        "Clearing search restores the manual section state"
    );
    assert!(buttons.iter().all(|b| b.property::<bool>("visible")));
    manual.set_expanded(true);
    assert!(buttons.iter().all(gtk::prelude::WidgetExt::is_visible));
    manual.set_expanded(false);
    assert!(!no_matches.is_visible());
    window.set_default_size(380, 740);
    settle();
    assert!(window.width() <= 400, "the gallery fits a narrow window");
    let tools_box = library
        .history
        .parent()
        .and_downcast::<gtk::Box>()
        .expect("library shortcut tools box");
    let masthead_box = tools_box
        .parent()
        .and_downcast::<gtk::Box>()
        .expect("library masthead box");
    assert_eq!(masthead_box.orientation(), gtk::Orientation::Vertical);
    assert_eq!(tools_box.orientation(), gtk::Orientation::Vertical);
    check_covers();
    for name in [
        "All launchers",
        "Steam",
        "Lutris",
        "Heroic",
        "Faugus",
        "Manual profiles",
    ] {
        let bounds = launcher_button(name).compute_bounds(&window).unwrap();
        assert!(
            bounds.x() >= 0.0 && bounds.x() + bounds.width() <= window.width() as f32,
            "{name} filter must fit the narrow window"
        );
    }
    screenshot(&window, "library-covers-narrow.png");
    window.set_default_size(360, 740);
    settle();
    assert!(
        window.width() <= 360,
        "library must fit 360px minimum width"
    );
    assert_eq!(masthead_box.orientation(), gtk::Orientation::Vertical);
    assert_eq!(tools_box.orientation(), gtk::Orientation::Vertical);
    for shortcut in [&library.history, &library.manage_profiles] {
        let bounds = shortcut.compute_bounds(&window).unwrap();
        assert!(
            bounds.x() >= 0.0 && bounds.x() + bounds.width() <= window.width() as f32,
            "shortcut button must fit 360px window: {bounds:?}"
        );
    }
    window.set_default_size(980, 760);
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
    settle();
    assert_eq!(masthead_box.orientation(), gtk::Orientation::Horizontal);
    assert_eq!(tools_box.orientation(), gtk::Orientation::Horizontal);
    screenshot(&window, "library-launchers-light.png");
    launcher_button("Steam").set_active(true);
    assert_eq!(
        list.model().unwrap().n_items(),
        3,
        "Steam includes both launcher packages"
    );
    search.set_text("flatpak");
    settle();
    assert_eq!(list.model().unwrap().n_items(), 1);
    assert_eq!(launcher_count("Steam"), 1);
    assert_eq!(
        launcher_count("Heroic"),
        1,
        "also count matches outside the active launcher"
    );
    assert_eq!(launcher_count("Lutris"), 0);
    assert!(descendants(&list).iter().any(|w| {
        w.downcast_ref::<gtk::Label>()
            .is_some_and(|l| l.text() == "Flatpak")
    }));
    search.set_text(&capture.game.title);
    lutris.set_active(true);
    assert_eq!(list.model().unwrap().n_items(), 1);
    assert!(!manual.is_visible());
    list.emit_by_name::<()>("activate", &[&0u32]);
    assert_eq!(
        selected.borrow().as_deref(),
        Some(lutris_key),
        "same title on another launcher must open the filtered installation"
    );
    library.render(&session);
    library.restore(&ViewAnchor {
        focused_key: Some(lutris_key.into()),
        scroll_y: 0.0,
    });
    settle();
    assert!(lutris.is_active());
    assert_eq!(search.text().as_str(), capture.game.title);
    search.set_text("strasse");
    assert_eq!(launcher_count("Steam"), 1);
    assert_eq!(launcher_count("Lutris"), 0);
    assert!(
        no_matches.is_visible(),
        "a title from Steam cannot match the Lutris filter"
    );
    search.emit_by_name::<()>("stop-search", &[]);
    assert!(lutris.is_active() && !no_matches.is_visible());
    profiles.set_active(true);
    assert_eq!(list.model().unwrap().n_items(), 0);
    assert!(manual.is_visible() && manual.is_expanded());
    assert_eq!(buttons.iter().filter(|b| b.is_visible()).count(), 2);
    search.set_text("low-latency");
    assert_eq!(buttons.iter().filter(|b| b.is_visible()).count(), 1);
    search.set_text("no such profile");
    assert!(no_matches.is_visible());
    descendants(no_matches)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::Button>().ok())
        .unwrap()
        .emit_clicked();
    assert!(all.is_active() && search.text().is_empty() && !no_matches.is_visible());
    assert!(!manual.is_expanded());
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);

    // A refreshed library keeps an available launcher and falls back when its last game disappears.
    {
        use crate::workspace::history::{LibraryAdvice, LibraryResult};
        let changes = widgets
            .iter()
            .find(|w| w.widget_name() == "library-changes-filter")
            .unwrap()
            .clone()
            .downcast::<gtk::CheckButton>()
            .unwrap();
        let saved = LibraryResult {
            saved: true,
            captured_ms: 1_795_086_400_000,
            advice: LibraryAdvice::Changes(2),
        };
        library.set_saved(Ok([
            (lutris_key.into(), saved),
            (
                second_key.into(),
                LibraryResult {
                    advice: LibraryAdvice::Changes(0),
                    ..saved
                },
            ),
        ]
        .into()));
        library.render(&session);
        changes.set_active(true);
        settle();
        assert_eq!(list.model().unwrap().n_items(), 1);
        assert_eq!(launcher_count("Lutris"), 1);
        assert_eq!(launcher_count("Steam"), 0);
        assert!(descendants(&list).iter().any(|w| {
            w.downcast_ref::<gtk::Label>()
                .is_some_and(|l| l.text() == "2 suggested changes")
        }));
        assert!(descendants(&list).iter().any(|w| {
            w.downcast_ref::<gtk::Label>()
                .is_some_and(|l| l.text().starts_with("Saved · ") && l.text().contains("2026"))
        }));
        screenshot(&window, "library-suggested-changes.png");
        launcher_button("Steam").set_active(true);
        assert!(no_matches.is_visible());
        all.set_active(true);
        search.set_text("missing title");
        assert!(no_matches.is_visible());
        descendants(no_matches)
            .into_iter()
            .find_map(|w| w.downcast::<gtk::Button>().ok())
            .unwrap()
            .emit_clicked();
        assert!(!changes.is_active() && search.text().is_empty());
        library.set_saved(Ok(Default::default()));
        library.render(&session);
        changes.set_active(true);
        assert!(
            no_matches.is_visible(),
            "removing the saved capture clears its badge and filter match"
        );
        changes.set_active(false);
    }
    lutris.set_active(true);
    let JobRequest::Discover { token } = session.intent(SessionIntent::Refresh).unwrap() else {
        panic!()
    };
    session.apply(JobEvent::Discovered {
        token,
        result: Ok(DiscoveryView::project(&report)),
    });
    library.render(&session);
    assert!(lutris.is_active() && list.model().unwrap().n_items() == 1);
    search.set_text("strasse");
    let JobRequest::Discover { token } = session.intent(SessionIntent::Refresh).unwrap() else {
        panic!()
    };
    let mut refreshed = report;
    refreshed
        .games
        .retain(|row| row.key != second_key && row.key != lutris_key);
    session.apply(JobEvent::Discovered {
        token,
        result: Ok(DiscoveryView::project(&refreshed)),
    });
    library.render(&session);
    assert!(all.is_active());
    assert_eq!(
        launcher_count("Steam"),
        0,
        "refresh recalculates the active search"
    );
    assert!(!lutris.parent().unwrap().is_visible());
    assert_eq!(search.text(), "strasse");
    assert!(no_matches.is_visible());
    window.close();
    settle();
}

fn reviewed_defaults_and_edits() {
    let settings = SettingsView::new();
    let mut report = crate::advice::defaults::tests::clean();
    let show = |r: &collection::AutomaticReport| {
        settings.render(
            &ReportView::project(r.clone(), AttemptToken(261)).unwrap(),
            |_| {},
        );
        assert!(!settings.is_inspect_mode());
        all_labels(&settings.advice_page)
    };
    let labels = show(&report);
    assert!(labels.iter().any(|s| s == "Already good · 3 settings"));
    assert!(labels.iter().any(|s| s == "Already good (3)"));
    assert!(!labels.iter().any(|s| s == "How to change"));
    let keep_exp = descendants(&settings.advice_page)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Expander>().ok())
        .find(|e| e.widget_name() == "already-good-expander")
        .expect("Already good expander");
    assert!(!keep_exp.is_expanded());
    keep_exp.set_expanded(true);
    let expanded_labels = all_labels(&keep_exp);
    assert!(
        expanded_labels
            .iter()
            .any(|s| s == "All games · PROTON_NO_FSYNC" || s.contains("PROTON_NO_FSYNC"))
    );
    let keep_row = descendants(&keep_exp)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::ListBoxRow>().ok())
        .find(|r| all_labels(r).iter().any(|l| l.contains("PROTON_NO_FSYNC")))
        .expect("PROTON_NO_FSYNC keep row");
    keep_row
        .ancestor(gtk::ListBox::static_type())
        .unwrap()
        .downcast::<gtk::ListBox>()
        .unwrap()
        .select_row(Some(&keep_row));
    let right_labels = all_labels(
        &descendants(&settings.advice_page)
            .into_iter()
            .find(|w| w.has_css_class("gsa-detail-pane"))
            .unwrap(),
    );
    assert!(right_labels.iter().any(|s| s == "Keep"));
    assert!(
        right_labels
            .iter()
            .any(|s| s == "PROTON_NO_FSYNC · Unset in launch settings")
    );
    assert!(
        right_labels
            .iter()
            .any(|s| s == "When this applies & setup")
    );

    let window = adw::Window::builder()
        .default_width(920)
        .default_height(830)
        .content(&settings.root)
        .build();
    window.add_css_class("gsa-workspace");
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    window.present();
    settle();
    screenshot(&window, "reviewed-proton-defaults.png");
    window.set_default_size(380, 740);
    settle();
    assert!(
        window.width() <= 400,
        "Default settings should fit a narrow window"
    );

    collection::proton_config::record(
        &mut report.proton_configuration,
        "PROTON_LOG",
        "1",
        "steam.launch_options",
        collection::pacing::Selection::Configured,
    );
    report.advice = Some(crate::advice::assess(&report, false).unwrap());
    let labels = show(&report);
    assert!(labels.iter().any(|s| s == "RECOMMENDED CHANGES (1)"));
    assert!(labels.iter().any(|s| s == "PROTON_LOG=1"));
    assert!(labels.iter().any(|s| s == "Already good (3)"));
    let live = ReportView::project(report.clone(), AttemptToken(262)).unwrap();
    let received = Rc::new(RefCell::new(None));
    let signal = received.clone();
    let assess = gtk::Button::new();
    settings.render_with_recheck(
        &live,
        |_| {},
        Some((
            Rc::new(move |token, card| {
                signal.replace(Some((token, card)));
            }),
            &assess,
        )),
    );
    let rechecks: Vec<_> = descendants(&settings.advice_page)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .filter(|b| b.label().as_deref() == Some("Recheck this change"))
        .collect();
    assert_eq!(rechecks.len(), 1);
    assess.set_sensitive(false);
    assert!(!rechecks[0].is_sensitive());
    assess.set_sensitive(true);
    rechecks[0].emit_clicked();
    let (token, card) = received.borrow_mut().take().unwrap();
    assert_eq!(token, live.token);
    assert!(live.can_recheck(&card));
    window.set_default_size(920, 850);
    settle();
    screenshot(&window, "recheck-change.png");
    report.execution.as_mut().unwrap().platform = collection::LaunchPlatform::NativeLinux;
    report.advice = Some(crate::advice::assess(&report, false).unwrap());
    let labels = show(&report);
    assert!(labels.iter().any(|s| s == "No matching recommendation"));
    assert!(labels.iter().any(|s| s.contains("native Linux version")));
    window.close();
    settle();
}

fn decisions_and_profile_management() {
    let settings = SettingsView::new();
    let capture = collection::low_latency::tests::space_marine_with_frame_generation();
    let view = ReportView::project(capture, AttemptToken(201)).unwrap();
    let opened = Rc::new(RefCell::new(None));
    let result = opened.clone();
    settings.render(&view, move |detail| {
        result.replace(Some(detail));
    });
    assert!(!settings.is_inspect_mode());
    let master_pane = descendants(&settings.advice_page)
        .into_iter()
        .find(|w| w.has_css_class("gsa-master-pane"))
        .expect("Left master pane");
    let detail_pane = descendants(&settings.advice_page)
        .into_iter()
        .find(|w| w.has_css_class("gsa-detail-pane"))
        .expect("Right detail pane");

    let row: gtk::ListBoxRow = descendants(&master_pane)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::ListBoxRow>().ok())
        .find(|r| r.has_css_class("gsa-check-row"))
        .unwrap();
    assert!(row.has_css_class("gsa-medium"));
    for (role, caption, assignment) in [
        ("gsa-current", "Current", "PROTON_VKD3D_LOWLATENCY=1"),
        (
            "gsa-recommended",
            "Recommended",
            "PROTON_VKD3D_LOWLATENCY=0",
        ),
    ] {
        let cell = descendants(&detail_pane)
            .into_iter()
            .find(|w| w.has_css_class(role))
            .unwrap();
        let labels = all_labels(&cell);
        assert_eq!(labels, [caption, assignment]);
    }
    let detail_labels = all_labels(&detail_pane).join("\n");
    for value in [
        "PROTON_VKD3D_LOWLATENCY=1",
        "PROTON_VKD3D_LOWLATENCY=0",
        "frame generation",
        "Steam",
        "Where to change",
        "Before you change & undo",
    ] {
        assert!(detail_labels.contains(value), "{detail_labels}");
    }
    let steps_exp = descendants(&detail_pane)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Expander>().ok())
        .find(|e| e.label().as_deref() == Some("Before you change & undo"))
        .expect("Before you change & undo expander");
    assert!(!steps_exp.is_expanded());
    assert!(
        steps_exp.child().is_some_and(|c| !c.is_visible()),
        "Collapsed expander child must be hidden to avoid inline Undo clutter and focus traps"
    );

    if let Some(launch) = &view.suggested_launch {
        let launch_card = descendants(&master_pane)
            .into_iter()
            .find(|w| w.widget_name() == "suggested-launch-options")
            .unwrap();
        assert!(launch_card.has_css_class("gsa-launch-card"));
        assert!(!launch_card.has_css_class("gsa-decision"));
        if let Some(cmd_exp) = descendants(&launch_card)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Expander>().ok())
            .find(|e| e.label().as_deref() == Some("View launch command"))
        {
            assert!(!cmd_exp.is_expanded());
            cmd_exp.set_expanded(true);
            let cmd_text = all_labels(&cmd_exp).join("\n");
            for change in &launch.changes {
                assert!(
                    cmd_text.contains(change),
                    "F7: Quick Apply command preview missing change bullet {change:?} in {cmd_text}"
                );
            }
            if let Some(cmd) = &launch.steam_command {
                assert!(cmd_text.contains(cmd));
            }
            cmd_exp.set_expanded(false);
        }
        if let Some(gov_exp) = descendants(&launch_card)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Expander>().ok())
            .find(|e| e.label().as_deref() == Some("Manual GOverlay checklist"))
        {
            assert!(!gov_exp.is_expanded());
            gov_exp.set_expanded(true);
            let gov_text = all_labels(&gov_exp).join("\n");
            for change in &launch.changes {
                assert!(
                    gov_text.contains(change),
                    "F7: GOverlay checklist missing change bullet {change:?} in {gov_text}"
                );
            }
            if let Some(env_block) = &launch.goverlay_env {
                assert!(gov_text.contains(env_block));
            }
            gov_exp.set_expanded(false);
        }
    }

    settings.show_inspect_tab("diagnostics");
    assert!(settings.is_inspect_mode());
    let stack = result_stack(&settings);
    assert_eq!(stack.visible_child_name().as_deref(), Some("diagnostics"));
    let diag_child = stack.visible_child().unwrap();
    let diag_text = all_labels(&diag_child).join("\n");
    for section in [
        "Game & Binaries",
        "Proton & Runner",
        "GPU & Vulkan",
        "Host Capabilities",
        "Settings Summary",
    ] {
        assert!(
            diag_text.contains(section),
            "F8: Diagnostics tab missing {section:?} in {diag_text}"
        );
    }
    descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "back-to-advice")
        .unwrap()
        .downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    assert!(!settings.is_inspect_mode());

    let overlay = adw::ToastOverlay::new();
    overlay.set_child(Some(&settings.root));
    let window = adw::Window::builder()
        .default_width(920)
        .default_height(640)
        .content(&overlay)
        .build();
    window.add_css_class("gsa-workspace");
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
    window.present();
    settle();
    if let Some(copy_steam) = descendants(&window)
        .into_iter()
        .find(|w| w.widget_name() == "copy-steam-launch-options")
        .and_then(|w| w.downcast::<gtk::Button>().ok())
    {
        copy_steam.emit_clicked();
        settle();
        let overlay_text = all_labels(&overlay).join("\n");
        assert!(
            overlay_text.contains("Copied Steam launch options"),
            "F7: expected ToastOverlay copy confirmation, got {overlay_text}"
        );
    }
    screenshot(&window, "recommendations-workbench-light.png");
    window.set_default_size(390, 800);
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    settle();
    assert!(
        window.width() <= 400,
        "narrow recommendations require {} px",
        window.width()
    );
    assert!(!detail_pane.is_visible());
    assert!(
        master_pane.width() <= window.width(),
        "master pane {} px exceeds compact window {} px",
        master_pane.width(),
        window.width()
    );
    row.emit_activate();
    settle();
    assert!(
        opened.borrow().is_some(),
        "Compact row activation must open DetailView"
    );
    screenshot(&window, "recommendations-workbench-narrow.png");
    let temp = tempfile::tempdir().unwrap();
    let registry = crate::storage::Registry::testing(temp.path());
    let changed = Rc::new(std::cell::Cell::new(false));
    let notified = changed.clone();
    let dialog =
        crate::desktop::profiles::open(&window, Ok(registry.clone()), move || notified.set(true));
    let click = |name: &str| {
        settle();
        descendants(&window)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|button| button.label().as_deref() == Some(name) && button.is_visible())
            .unwrap_or_else(|| panic!("Missing profile action {name}"))
            .emit_clicked();
    };
    let entry = |name: &str| {
        descendants(&dialog)
            .into_iter()
            .find(|w| w.widget_name() == name)
            .unwrap()
            .downcast::<gtk::Editable>()
            .unwrap()
    };
    click("Add profile");
    entry("Game ID").set_text("sample");
    entry("Game folder").set_text("/sample/game");
    click("Save profile");
    settle();
    let key = registry.list().unwrap().pop().unwrap();
    click("Edit");
    settle();
    assert_eq!(entry("Game folder").text(), "/sample/game");
    entry("Game folder").set_text("/sample/moved");
    click("Save profile");
    settle();
    assert_eq!(
        registry
            .load(&key.game_id, &key.profile_id)
            .unwrap()
            .installation
            .for_local_storage(),
        std::path::Path::new("/sample/moved")
    );
    screenshot(&window, "manual-profiles.png");
    click("Remove");
    click("Cancel");
    assert_eq!(registry.list().unwrap().len(), 1);
    click("Remove");
    click("Remove profile");
    settle();
    assert!(registry.list().unwrap().is_empty());
    dialog.close();
    settle();
    assert!(changed.get());
    window.close();
    settle();
}

#[test]
fn runner_summary_avoids_duplicate_unknown() {
    assert_eq!(
        overview::format_runner_summary("Unknown", "unknown"),
        "Unknown runner"
    );
    assert_eq!(
        overview::format_runner_summary("Proton", "unknown"),
        "Proton"
    );
    assert_eq!(
        overview::format_runner_summary("Proton", "10.0"),
        "Proton 10.0"
    );
}

fn non_steam_launch_card_and_polish_checks() {
    // 1. Pre-assessment SettingsView must not embed adw::StatusPage or ScrolledWindow traps.
    let pre_assess = SettingsView::new();
    assert!(!pre_assess.is_inspect_mode());
    assert!(
        descendants(&pre_assess.advice_page)
            .into_iter()
            .all(|w| !w.is::<adw::StatusPage>() && !w.is::<gtk::ScrolledWindow>()),
        "Pre-assessment Advice page must not embed adw::StatusPage or ScrolledWindow"
    );
    let stack = result_stack(&pre_assess);
    for tab in ["diagnostics", "settings", "evidence"] {
        stack.set_visible_child_name(tab);
        let child = stack.visible_child().unwrap();
        assert!(
            descendants(&child)
                .into_iter()
                .all(|w| !w.is::<adw::StatusPage>() && !w.is::<gtk::ScrolledWindow>()),
            "Pre-assessment tab {tab} must not embed adw::StatusPage or ScrolledWindow"
        );
    }

    // 2. Real Launcher::Faugus + Wrapper::Gamemode report must default Quick Apply to launcher
    //    mode (without %command%) and "Copy launch arguments", never "Copy Steam launch options".
    let mut faugus_capture = collection::low_latency::tests::space_marine_with_frame_generation();
    faugus_capture.integration.launcher = collection::Launcher::Faugus;
    faugus_capture.integration.id = "faugus-native".into();
    faugus_capture.game.instance = "faugus-native".into();
    faugus_capture.game.key = "faugus-native-0123456789ab".into();
    faugus_capture.launch_chain.status = collection::ChainStatus::Supported;
    faugus_capture.launch_chain.wrappers = vec![collection::Wrapper::Gamemode];
    faugus_capture.system.host_capabilities = Some(collection::HostCapabilities {
        ntsync_device: true,
        ..Default::default()
    });
    faugus_capture.runner_capabilities = Some(collection::RunnerCapabilities {
        script_scanned: true,
        supported_vars: vec!["PROTON_USE_NTSYNC".into()],
    });
    faugus_capture.launcher_configuration =
        Some(collection::launcher_config::LauncherConfiguration {
            wine: None,
            environment_order: collection::launcher_config::EnvironmentOrder::FaugusGlobalLast,
            complete: true,
            launch_unresolved: false,
            controls: Vec::new(),
        });
    if let Some(ctx) = faugus_capture.advice_context.as_mut() {
        ctx.steam_app_id = None;
    }
    faugus_capture.advice = Some(crate::advice::assess(&faugus_capture, false).unwrap());
    let faugus_view = ReportView::project(faugus_capture, AttemptToken(202)).unwrap();
    let faugus_launch = faugus_view
        .suggested_launch
        .as_ref()
        .expect("Faugus suggested launch");
    assert!(faugus_launch.steam_command.is_some());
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

    // 3. Lutris + wrapper must render GOverlay [Env] without %command% or Steam button.
    let lutris_launch = SuggestedLaunch {
        steam_command: Some("PROTON_USE_NTSYNC=1 gamemoderun %command%".into()),
        goverlay_env: Some("PROTON_USE_NTSYNC=1".into()),
        goverlay_items: Vec::new(),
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
    assert_eq!(lutris_buttons, ["copy-goverlay-env"]);
    assert!(
        descendants(&lutris_card)
            .into_iter()
            .all(|w| w.widget_name() != "quick-apply-primary-mode")
    );

    // 3a. Single-env-var Faugus (0 wrappers/trailing args => goverlay_env == launcher_command)
    //     must still show Faugus | GOverlay mode toggle and Copy launch arguments.
    let single_var_faugus = SuggestedLaunch {
        steam_command: None,
        goverlay_env: Some("PROTON_USE_NTSYNC=1".into()),
        goverlay_items: vec![GoverlayItem {
            name: "PROTON_USE_NTSYNC".into(),
            value: Some("1".into()),
            control: GoverlayControlKind::PremadeToggle {
                location: "Tweaks → Proton → NTSync",
            },
            scope: GoverlayScopeAdvice::GlobalDefault,
            action: GoverlayAction::Enable,
            scope_reason: "Host kernel supports NTSync",
        }],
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
    assert!(single_faugus_primary.is_active());
    let single_faugus_goverlay = descendants(&single_faugus_card)
        .into_iter()
        .find(|w| w.widget_name() == "quick-apply-goverlay-mode")
        .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
        .expect("Faugus single-var GOverlay mode toggle");
    assert!(!single_faugus_goverlay.is_active());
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
    assert!(single_faugus_copy.is_visible());
    single_faugus_goverlay.set_active(true);
    settle();
    assert!(!single_faugus_copy.is_visible());
    single_faugus_win.close();
    settle();

    // 3b. Non-Steam launcher with wrapper-only steam_command fallback must never say Steam Launch Options.
    let lutris_wrapper_only = SuggestedLaunch {
        steam_command: Some("gamemoderun %command%".into()),
        goverlay_env: None,
        goverlay_items: Vec::new(),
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
        goverlay_items: Vec::new(),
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

    // 5. Assessed Advice split workspace must traverse focus smoothly between Quick Apply, checklist, and Right Pane.
    let test_win = adw::Window::builder()
        .default_width(1100)
        .default_height(800)
        .content(&faugus_settings.root)
        .build();
    test_win.present();
    settle();
    let copy_args_btn = descendants(&faugus_settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "copy-launcher-command")
        .and_then(|w| w.downcast::<gtk::Button>().ok())
        .expect("Faugus copy-launcher-command button");
    assert!(copy_args_btn.grab_focus());
    settle();
    let mut visited_row = false;
    for _ in 0..16 {
        let _ = test_win.child_focus(gtk::DirectionType::TabForward);
        settle();
        let focused = gtk::prelude::GtkWindowExt::focus(&test_win).expect("focused widget");
        if focused.has_css_class("gsa-check-row")
            || focused
                .ancestor(gtk::ListBoxRow::static_type())
                .is_some_and(|r| r.has_css_class("gsa-check-row"))
        {
            visited_row = true;
            break;
        }
    }
    assert!(
        visited_row,
        "Forward Tab from Quick Apply must reach checklist rows"
    );
    test_win.close();
    settle();
}

fn assert_expander_focus_sweep(
    window: &adw::Window,
    root: &impl IsA<gtk::Widget>,
    expected_labels: &[&str],
) {
    let expanders: Vec<gtk::Expander> = descendants(root)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Expander>().ok())
        .filter(|e| e.is_visible())
        .collect();
    for expected in expected_labels {
        let exp = expanders
            .iter()
            .find(|e| e.label().as_deref() == Some(*expected))
            .unwrap_or_else(|| panic!("Missing visible collapsed expander {expected:?}"));
        assert!(
            !exp.is_expanded(),
            "Expected expander {expected:?} to start collapsed"
        );
        assert!(
            exp.child().is_some_and(|c| !c.is_visible()),
            "Collapsed expander {expected:?} child must be hidden to avoid GTK4 gtk_root_get_focus crash"
        );
    }

    for direction in [
        gtk::DirectionType::TabForward,
        gtk::DirectionType::TabBackward,
    ] {
        let first_exp = expanders
            .iter()
            .find(|e| e.label().as_deref() == Some(expected_labels[0]))
            .unwrap();
        assert!(first_exp.grab_focus());
        settle();
        let mut visited_labels = std::collections::BTreeSet::new();
        let mut non_expander_stops = 0usize;
        for step in 0..48 {
            if !window.child_focus(direction) {
                // GTK4 Window may return false at the end of a non-wrapping pass; re-enter cleanly.
                let _ = window.child_focus(direction);
            }
            while glib::MainContext::default().iteration(false) {}
            let focused = gtk::prelude::GtkWindowExt::focus(window).unwrap_or_else(|| {
                panic!(
                    "Focus dropped to None at {direction:?} step {step} across collapsed expanders"
                )
            });
            if let Some(exp) = focused
                .ancestor(gtk::Expander::static_type())
                .and_then(|w| w.downcast::<gtk::Expander>().ok())
                .or_else(|| focused.clone().downcast::<gtk::Expander>().ok())
            {
                if let Some(lbl) = exp.label() {
                    visited_labels.insert(lbl.to_string());
                }
            } else {
                non_expander_stops += 1;
            }
        }
        assert!(
            non_expander_stops > 0,
            "{direction:?} must advance past collapsed expanders onto other controls"
        );
        for expected in expected_labels {
            assert!(
                visited_labels.contains(*expected),
                "{direction:?} did not visit collapsed expander {expected:?}; visited={visited_labels:?}"
            );
        }
    }
}

fn collapsed_expanders_traverse_focus_without_criticals() {
    // 1. LibraryView: Discovery coverage + Saved manual profiles collapsed.
    let mut base_capture = capture();
    let mut games = vec![base_capture.game.clone()];
    games.push(collection::GameSummary {
        key: "manual-0123456789ab".into(),
        title: "synthetic-manual (default)".into(),
        instance: "manual".into(),
        build: None,
    });
    let mut instances = vec![base_capture.integration.clone()];
    instances.push(collection::Instance {
        id: "manual".into(),
        launcher: collection::Launcher::Manual,
        installation: collection::InstallationKind::Manual,
        policy: collection::IntegrationPolicy::Enabled,
        detected: true,
        format: "registration-v1".into(),
    });
    let discovery = collection::DiscoveryReport {
        schema_version: model::SchemaVersion::V1,
        envelope: collection::DiscoveryEnvelope::Discovery,
        tool: model::Tool::Gamesetupadvisor,
        tool_version: "synthetic".into(),
        games,
        instances,
        support_tools: vec![],
        coverage: vec![],
    };
    let mut session = WorkspaceSession::default();
    session.intent(SessionIntent::Refresh);
    session.apply(JobEvent::Discovered {
        token: AttemptToken(1),
        result: Ok(DiscoveryView::project(&discovery)),
    });
    let library = crate::desktop::LibraryView::new();
    library.render(&session);
    let lib_win = adw::Window::builder()
        .default_width(1100)
        .default_height(800)
        .content(&crate::desktop::scroll(&library.root))
        .build();
    lib_win.add_css_class("gsa-workspace");
    lib_win.present();
    settle();
    assert_expander_focus_sweep(
        &lib_win,
        &library.root,
        &["Saved manual profiles (1)", "Discovery coverage"],
    );
    // Toggling expand -> collapse must keep child visibility synced and focus safe.
    let cov_exp = descendants(&library.root)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Expander>().ok())
        .find(|e| e.label().as_deref() == Some("Discovery coverage"))
        .unwrap();
    cov_exp.set_expanded(true);
    settle();
    assert!(cov_exp.child().is_some_and(|c| c.is_visible()));
    cov_exp.set_expanded(false);
    settle();
    assert!(cov_exp.child().is_some_and(|c| !c.is_visible()));
    assert_expander_focus_sweep(&lib_win, &library.root, &["Discovery coverage"]);
    lib_win.close();
    settle();

    // 2. Evidence tab (SettingsView Inspect mode) with session_panel + all 6 evidence expanders collapsed.
    let mut report_input = crate::workspace::session_log_example();
    report_input.advice = Some(crate::advice::assess(&report_input, false).unwrap());
    let report = ReportView::project(report_input, AttemptToken(90)).unwrap();
    let settings = SettingsView::new();
    settings.render(&report, |_| {});
    settings.show_inspect_tab("evidence");
    let ev_win = adw::Window::builder()
        .default_width(1100)
        .default_height(850)
        .content(&settings.root)
        .build();
    ev_win.add_css_class("gsa-workspace");
    ev_win.present();
    settle();
    assert_expander_focus_sweep(
        &ev_win,
        &settings.root,
        &[
            "Imported log · Earlier session",
            "Game settings",
            "Launcher",
            "Runner / compatibility",
            "Graphics components",
            "System / display",
            "Report-wide limits",
        ],
    );
    // 2b. Advice mode collapsed expanders ("View launch command", "Already good",
    //     "Before you change & undo", "Technical evidence & sources", and "Manual GOverlay checklist").
    let rich_view =
        ReportView::project(crate::desktop::tests::rich_steam_report(), AttemptToken(91)).unwrap();
    settings.render(&rich_view, |_| {});
    settle();
    assert!(!settings.is_inspect_mode());
    let keep_label = descendants(&settings.advice_page)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Expander>().ok())
        .find(|e| e.widget_name() == "already-good-expander")
        .and_then(|e| e.label())
        .expect("Already good expander label")
        .to_string();
    assert_expander_focus_sweep(
        &ev_win,
        &settings.advice_page,
        &[
            "View launch command",
            &keep_label,
            "Before you change & undo",
            "Technical evidence & sources",
        ],
    );
    if let Some(gov_toggle) = descendants(&settings.advice_page)
        .into_iter()
        .find(|w| w.widget_name() == "quick-apply-goverlay-mode")
        .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
    {
        gov_toggle.set_active(true);
        settle();
        assert_expander_focus_sweep(
            &ev_win,
            &settings.advice_page,
            &["Manual GOverlay checklist"],
        );
    }
    ev_win.close();
    settle();

    // 3. DetailView with actionable steps (Full evidence & sources collapsed).
    let priority_report =
        ReportView::project(crate::workspace::priority_examples(), AttemptToken(92)).unwrap();
    let actionable = priority_report
        .settings
        .iter()
        .find(|s| s.change(false).and_then(|c| c.steps.as_ref()).is_some())
        .expect("actionable setting for DetailView expander test")
        .clone();
    let detail_box = crate::desktop::column();
    let close_btn = gtk::Button::with_label("Close details");
    detail_box.append(&close_btn);
    let detail_body = crate::desktop::column();
    crate::desktop::detail_view::render(
        &detail_body,
        &crate::desktop::detail_view::DetailContent::Setting {
            setting: Box::new(actionable),
            preview: false,
        },
    );
    detail_box.append(&detail_body);
    let detail_win = adw::Window::builder()
        .default_width(680)
        .default_height(760)
        .content(&crate::desktop::scroll(&detail_box))
        .build();
    detail_win.add_css_class("gsa-workspace");
    detail_win.present();
    settle();
    assert_expander_focus_sweep(&detail_win, &detail_box, &["Full evidence & sources"]);
    detail_win.close();
    settle();

    // 4. AttemptView (Collection details + Assessment details collapsed).
    base_capture.advice = Some(crate::advice::assess(&base_capture, false).unwrap());
    let mut attempt_session = WorkspaceSession::default();
    let Some(JobRequest::Discover {
        token: discover_token,
    }) = attempt_session.intent(SessionIntent::Refresh)
    else {
        panic!("expected Discover job request");
    };
    assert!(attempt_session.apply(JobEvent::Discovered {
        token: discover_token,
        result: Ok(DiscoveryView::project(&discovery)),
    }));
    let key = base_capture.game.key.clone();
    attempt_session.intent(SessionIntent::Activate(key.clone()));
    let Some(JobRequest::Assess { token, .. }) = attempt_session.intent(SessionIntent::Assess)
    else {
        panic!("expected Assess job request");
    };
    let attempt_report = ReportView::project(base_capture, token).unwrap();
    assert!(attempt_session.apply(JobEvent::Finished {
        token,
        key: key.clone(),
        result: Ok(Box::new(attempt_report)),
    }));
    let attempt_container = crate::desktop::column();
    attempt_container.append(&gtk::Button::with_label("Retry"));
    let attempt_view = crate::desktop::attempt_view::AttemptView::new();
    attempt_view.render(&attempt_session, false);
    let summary_box = crate::desktop::column();
    crate::desktop::attempt_view::render_summary(
        &summary_box,
        &crate::desktop::attempt_view::summary_text(attempt_session.installation(&key)),
    );
    attempt_container.append(&attempt_view.root);
    attempt_container.append(&summary_box);
    let attempt_win = adw::Window::builder()
        .default_width(820)
        .default_height(700)
        .content(&crate::desktop::scroll(&attempt_container))
        .build();
    attempt_win.add_css_class("gsa-workspace");
    attempt_win.present();
    settle();
    assert_expander_focus_sweep(
        &attempt_win,
        &attempt_container,
        &["Collection details", "Assessment details"],
    );
    attempt_win.close();
    settle();
}

#[test]
fn format_api_and_format_anticheat_expand_known_names() {
    assert_eq!(overview::format_api("Direct3D 12"), "Direct3D 12 (D3D12)");
    assert_eq!(overview::format_api("Direct3D 11"), "Direct3D 11 (D3D11)");
    assert_eq!(overview::format_api("Direct3D 10"), "Direct3D 10 (D3D10)");
    assert_eq!(overview::format_api("Direct3D 9"), "Direct3D 9 (D3D9)");
    assert_eq!(overview::format_api("Direct3D 8"), "Direct3D 8 (D3D8)");
    assert_eq!(overview::format_api("Vulkan"), "Vulkan");
    assert_eq!(overview::format_api("OpenGL"), "OpenGL");

    assert_eq!(
        overview::format_anticheat("Easy Anti-Cheat"),
        "Easy Anti-Cheat (EasyAntiCheat)"
    );
    assert_eq!(overview::format_anticheat("BattlEye"), "BattlEye");
}

#[test]
fn view_filters_match_area_state_search_and_preview() {
    let report =
        ReportView::project(crate::workspace::priority_examples(), AttemptToken(5)).unwrap();
    let actionable = report
        .settings
        .iter()
        .find(|s| s.state.actionable())
        .unwrap();
    let draft = report
        .settings
        .iter()
        .find(|s| s.state == FindingState::Draft)
        .unwrap();
    let conflict = report
        .settings
        .iter()
        .find(|s| s.state == FindingState::Conflict)
        .unwrap();

    // Area filter
    let runner_filter = ViewFilters {
        area: SetupArea::Runner as u32 + 1,
        ..Default::default()
    };
    assert!(
        report
            .settings
            .iter()
            .filter(|s| runner_filter.matches_context(s))
            .all(|s| s.area == SetupArea::Runner)
    );

    // State filter: 1 = actionable, 2 = Draft, 3 = attention/conflict, 4 = Observed/Historical
    let state_1 = ViewFilters {
        state: 1,
        ..Default::default()
    };
    assert!(state_1.matches_context(actionable));
    assert!(!state_1.matches_context(draft));
    assert!(!state_1.matches_context(conflict));

    let state_2 = ViewFilters {
        state: 2,
        ..Default::default()
    };
    assert!(state_2.matches_context(draft));
    assert!(!state_2.matches_context(actionable));

    let state_3 = ViewFilters {
        state: 3,
        ..Default::default()
    };
    assert!(state_3.matches_context(conflict));
    assert!(!state_3.matches_context(actionable));

    // Preview search flag
    let mut preview_draft = draft.clone();
    preview_draft.preview = Some(DraftPreview {
        detail: draft.detail.clone(),
        suggested: "1".into(),
        change: SuggestedChange {
            set_value: Some("1".into()),
            headline: "UniqueDraftHeadline".into(),
            reason: "DraftReason".into(),
            targets: vec![],
            steps: None,
        },
    });
    let search_preview = ViewFilters {
        preview: false,
        query: "UniqueDraftHeadline".into(),
        ..Default::default()
    };
    assert!(!search_preview.matches_context(&preview_draft));
    let search_preview_on = ViewFilters {
        preview: true,
        query: "UniqueDraftHeadline".into(),
        ..Default::default()
    };
    assert!(search_preview_on.matches_context(&preview_draft));
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn diagnostics_panel_and_multi_launcher_launch_cards_cover_all_paths() {
    on_gtk_thread(|| {
        // 1. Rich Steam report inside ToastOverlay: Full diagnostics switch, rich DiagnosticsOverview,
        //    High/Medium/Low/Keep + Conditions + Undo + combined Steam + GOverlay clipboard & toasts.
        let mut steam_capture = crate::desktop::tests::rich_steam_report();
        steam_capture
            .anti_cheat_hints
            .push(collection::AntiCheatHint::BattlEye);
        steam_capture.advice = Some(crate::advice::assess(&steam_capture, false).unwrap());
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

        // Check Advice split view has High + Medium + Low rows + collapsed Already good (Keep)
        // without inline Conditions/Undo clutter before expanding.
        let advice_page = &settings.advice_page;
        let master_pane = descendants(advice_page)
            .into_iter()
            .find(|w| w.has_css_class("gsa-master-pane"))
            .expect("master pane");
        let detail_pane = descendants(advice_page)
            .into_iter()
            .find(|w| w.has_css_class("gsa-detail-pane"))
            .expect("detail pane");
        let detail_labels = all_labels(&detail_pane).join("\n");
        assert!(!detail_labels.contains("Conditions: "), "{detail_labels}");
        assert!(!detail_labels.contains("Undo: "), "{detail_labels}");
        assert!(detail_labels.contains("Where to change"), "{detail_labels}");
        assert!(
            all_labels(&master_pane)
                .iter()
                .any(|l| l.starts_with("Already good (")),
            "Expected collapsed Already good disclosure in master pane"
        );
        assert!(
            descendants(&master_pane)
                .iter()
                .any(|w| w.has_css_class("gsa-check-row") && w.has_css_class("gsa-high")),
            "Expected High priority checklist row"
        );
        assert!(
            descendants(&master_pane)
                .iter()
                .any(|w| w.has_css_class("gsa-check-row") && w.has_css_class("gsa-medium")),
            "Expected Medium priority checklist row"
        );
        assert!(
            descendants(&master_pane)
                .iter()
                .any(|w| w.has_css_class("gsa-check-row") && w.has_css_class("gsa-low")),
            "Expected Low priority checklist row"
        );
        let keep_exp = descendants(&master_pane)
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

        // Verify Quick Apply Steam + GOverlay clipboard readback & ToastOverlay notifications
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

        let gov_toggle = descendants(&master_pane)
            .into_iter()
            .find(|w| w.widget_name() == "quick-apply-goverlay-mode")
            .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
            .expect("GOverlay mode toggle");
        gov_toggle.set_active(true);
        settle();
        let gov_exp = descendants(&master_pane)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Expander>().ok())
            .find(|e| e.label().as_deref() == Some("Manual GOverlay checklist"))
            .expect("Manual GOverlay checklist expander");
        gov_exp.set_expanded(true);
        settle();
        let copy_gov = descendants(&window)
            .into_iter()
            .find(|w| w.widget_name() == "copy-goverlay-env")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .expect("GOverlay copy button");
        copy_gov.emit_clicked();
        crate::desktop::tests::until(|| {
            all_labels(&overlay)
                .iter()
                .any(|t| t == "Copied GOverlay [Env]")
        });
        let clip_gov = read_clipboard_text(&copy_gov).unwrap_or_default();
        assert!(
            !clip_gov.contains("%command%") && clip_gov.contains('='),
            "{clip_gov}"
        );

        // Switch to Inspect -> Diagnostics -> verify 2x2 grid + all diagnostic fields + 1-col collapse
        settings.show_inspect_tab("diagnostics");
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
                "copy-goverlay-env",
                "Copied GOverlay [Env]",
                true,
            ),
            (
                collection::Launcher::Heroic,
                "heroic-native",
                "heroic-native",
                "heroic-json",
                "copy-goverlay-env",
                "Copied GOverlay [Env]",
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
            r.launcher_configuration = Some(collection::launcher_config::LauncherConfiguration {
                wine: None,
                environment_order: collection::launcher_config::EnvironmentOrder::FaugusGlobalLast,
                complete: true,
                launch_unresolved: false,
                controls: Vec::new(),
            });
            if let Some(ctx) = r.advice_context.as_mut() {
                ctx.steam_app_id = None;
            }
            r.advice = Some(crate::advice::assess(&r, false).unwrap());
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

            if let Some(gov_exp) = descendants(&l_win)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Expander>().ok())
                .find(|e| e.label().as_deref() == Some("Manual GOverlay checklist"))
            {
                assert!(!gov_exp.is_expanded());
                gov_exp.set_expanded(true);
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
                goverlay_items: Vec::new(),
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
            ReportView::project(crate::workspace::overlap_example(), AttemptToken(320)).unwrap();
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

        // Toggle off one global item and one per-game item; verify live preview and written files omit them.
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
            std::fs::read_to_string(gov_root.join("gameconfig/Space_Marine_2/bgmod.conf")).unwrap();
        assert!(game_written.contains("VKD3D_CONFIG=descriptor_heap"));
        assert!(!game_written.contains("PROTON_DXVK_D3D8"));
        assert!(!game_written.contains("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP"));
        assert!(game_written.contains("PROTON_USE_NTSYNC=1"));

        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
        window.close();
        settle();
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn workspace_master_detail_and_inspect_modes() {
    on_gtk_thread(|| {
        let display = gtk::gdk::Display::default().expect("display");
        let _theme = crate::desktop::theme::ThemeState::new(&display);
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);

        // 1. Steam with GOverlay bgmod wrapper active defaults Quick Apply to GOverlay mode.
        let mut bgmod_capture = crate::desktop::tests::rich_steam_report();
        bgmod_capture.launch_chain.wrappers = vec![collection::Wrapper::Goverlay];
        bgmod_capture.advice = Some(crate::advice::assess(&bgmod_capture, false).unwrap());
        let bgmod_view = ReportView::project(bgmod_capture, AttemptToken(401)).unwrap();
        assert!(bgmod_view.goverlay_wrapper_active());

        let settings = SettingsView::new();
        let mode_events = Rc::new(RefCell::new(Vec::new()));
        let mode_sink = mode_events.clone();
        settings.connect_mode_changed(move |inspect| {
            mode_sink.borrow_mut().push(inspect);
        });
        let opened = Rc::new(RefCell::new(None));
        let opened_sink = opened.clone();
        settings.render(&bgmod_view, move |d| {
            opened_sink.replace(Some(d));
        });

        let window = adw::Window::builder()
            .default_width(1280)
            .default_height(900)
            .content(&settings.root)
            .build();
        window.add_css_class("gsa-workspace");
        window.present();
        crate::desktop::tests::until(|| window.is_mapped());
        settle();

        let gov_btn = descendants(&settings.advice_page)
            .into_iter()
            .find(|w| w.widget_name() == "quick-apply-goverlay-mode")
            .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
            .expect("GOverlay mode button");
        assert!(
            gov_btn.is_active(),
            "Quick Apply must auto-default to GOverlay when goverlay_wrapper_active() is true"
        );
        let import_btn = descendants(&settings.advice_page)
            .into_iter()
            .find(|w| w.widget_name() == "import-to-goverlay")
            .expect("Import to GOverlay button");
        assert!(import_btn.is_visible());

        // 2. Auto-selection of row 0, live Up/Down / selection Right Pane updates, and mutual deselection across Already good.
        let master_pane = descendants(&settings.advice_page)
            .into_iter()
            .find(|w| w.has_css_class("gsa-master-pane"))
            .expect("Master pane");
        let detail_pane = descendants(&settings.advice_page)
            .into_iter()
            .find(|w| w.has_css_class("gsa-detail-pane"))
            .expect("Detail pane");
        assert!(detail_pane.is_visible());
        assert!(master_pane.width() >= 360 && master_pane.width() <= 400);

        let rec_ids: Vec<String> = bgmod_view
            .suggested_changes()
            .map(|s| s.detail.id.clone())
            .collect();
        assert!(rec_ids.len() >= 2, "Expected >= 2 recommended items");
        assert_eq!(
            settings.selected_advice_item().as_deref(),
            Some(rec_ids[0].as_str())
        );

        let rec_list = descendants(&master_pane)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ListBox>().ok())
            .next()
            .expect("Recommended changes ListBox");
        assert_eq!(rec_list.selection_mode(), gtk::SelectionMode::Single);
        let row0 = rec_list.row_at_index(0).expect("First recommended row");
        assert!(row0.grab_focus());
        settle();
        rec_list.emit_move_cursor(gtk::MovementStep::DisplayLines, 1, false, false);
        settle();
        assert_eq!(
            settings.selected_advice_item().as_deref(),
            Some(rec_ids[1].as_str())
        );
        let second_headline = bgmod_view
            .suggested_changes()
            .nth(1)
            .unwrap()
            .headline(false);
        assert!(
            all_labels(&detail_pane)
                .iter()
                .any(|l| l == second_headline),
            "Right Pane must update live on Down arrow navigation"
        );
        rec_list.emit_move_cursor(gtk::MovementStep::DisplayLines, -1, false, false);
        settle();
        assert_eq!(
            settings.selected_advice_item().as_deref(),
            Some(rec_ids[0].as_str())
        );
        let row1 = rec_list.row_at_index(1).expect("Second recommended row");
        assert!(row1.grab_focus());
        settle();
        rec_list.select_row(Some(&row1));
        settle();
        assert_eq!(
            settings.selected_advice_item().as_deref(),
            Some(rec_ids[1].as_str())
        );

        let keep_setting = bgmod_view
            .settings
            .iter()
            .find(|s| s.state == FindingState::Keep && s.reviewed_change().is_some())
            .expect("Keep setting");
        assert!(settings.select_advice_item(&keep_setting.detail.id));
        settle();
        assert_eq!(
            settings.selected_advice_item().as_deref(),
            Some(keep_setting.detail.id.as_str())
        );
        assert!(
            rec_list.selected_row().is_none(),
            "Selecting a Keep row must deselect Recommended Changes ListBox"
        );
        let keep_exp = descendants(&master_pane)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Expander>().ok())
            .find(|e| e.widget_name() == "already-good-expander")
            .expect("Already good expander");
        assert!(keep_exp.is_expanded());
        assert!(all_labels(&detail_pane).iter().any(|l| l == "Keep"));

        // Selecting back into rec_list deselects keep_list.
        assert!(settings.select_advice_item(&rec_ids[0]));
        settle();
        let keep_list = descendants(&keep_exp)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ListBox>().ok())
            .next()
            .expect("Keep ListBox");
        assert!(keep_list.selected_row().is_none());
        screenshot(&window, "workspace-split-wide-dark.png");

        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
        settle();
        screenshot(&window, "workspace-split-wide-light.png");

        // 3. Inspect mode, Diagnostics 2x2 grid, Back to Advice & connect_mode_changed sync.
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
        settings.show_inspect_tab("diagnostics");
        settle();
        assert!(settings.is_inspect_mode());
        screenshot(&window, "inspect-diagnostics-grid-dark.png");

        button_by_label(&settings.root, "Back to Advice").emit_clicked();
        settle();
        assert!(!settings.is_inspect_mode());
        assert_eq!(*mode_events.borrow(), vec![true, false]);

        // 4. Compact 390x800: Right Pane hidden, no Tab focus trap, row activation opens DetailView.
        window.set_default_size(390, 800);
        settle();
        assert!(!detail_pane.is_visible());
        let divider = descendants(&settings.advice_page)
            .into_iter()
            .find(|w| w.has_css_class("gsa-pane-divider"))
            .expect("Pane divider");
        assert!(!divider.is_visible());
        assert!(master_pane.width() <= window.width());

        let first_row = rec_list.row_at_index(0).expect("First row");
        assert!(first_row.grab_focus());
        settle();
        for _ in 0..24 {
            let _ = window.child_focus(gtk::DirectionType::TabForward);
            settle();
            let focused = gtk::prelude::GtkWindowExt::focus(&window).expect("focused widget");
            assert!(
                !focused.is_ancestor(&detail_pane) && focused != detail_pane,
                "Hidden Right Pane must never receive Tab focus on compact widths"
            );
        }

        first_row.emit_activate();
        settle();
        assert!(opened.borrow_mut().take().is_some());

        settings.show_inspect_tab("diagnostics");
        settle();
        screenshot(&window, "inspect-diagnostics-narrow-dark.png");

        // 5. Compact <= 820 sp empty state "Open Inspect" button is visible and fires connect_mode_changed(true).
        let clean_view =
            ReportView::project(crate::advice::defaults::tests::clean(), AttemptToken(402))
                .unwrap();
        assert_eq!(
            clean_view.suggested_changes().count(),
            0,
            "Clean view must have zero recommended changes"
        );
        settings.render(&clean_view, |_| {});
        settle();
        assert!(!settings.is_inspect_mode());
        assert!(window.width() <= 820);
        let clean_master_pane = descendants(&settings.advice_page)
            .into_iter()
            .find(|w| w.has_css_class("gsa-master-pane"))
            .expect("Clean master pane");
        let clean_detail_pane = descendants(&settings.advice_page)
            .into_iter()
            .find(|w| w.has_css_class("gsa-detail-pane"))
            .expect("Clean detail pane");
        assert!(
            !clean_detail_pane.is_visible(),
            "Detail pane must stay hidden on 390x800 compact empty state"
        );
        let open_inspect = descendants(&clean_master_pane)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.widget_name() == "open-inspect-button")
            .expect("Open Inspect button inside compact_empty");
        assert!(
            open_inspect.is_visible(),
            "compact_empty open-inspect-button must be visible at 390x800"
        );
        let before_events = mode_events.borrow().len();
        open_inspect.emit_clicked();
        settle();
        assert!(settings.is_inspect_mode());
        assert_eq!(
            mode_events.borrow().get(before_events).copied(),
            Some(true),
            "compact_empty Open Inspect must emit connect_mode_changed(true)"
        );

        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
        window.close();
        settle();
    });
}
