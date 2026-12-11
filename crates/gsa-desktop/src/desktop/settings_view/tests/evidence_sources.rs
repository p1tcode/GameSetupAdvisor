use super::*;

pub(super) fn session_log_evidence_is_visually_separate() {
    let report =
        ReportView::project(gsa_workspace::session_log_example(), AttemptToken(30)).unwrap();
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
    let mut failed = gsa_workspace::session_log_example();
    failed.inspection.session_log = None;
    failed.evidence.coverage.push(collection::Gap {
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

pub(super) fn graphics_configuration_is_searchable_and_reviewable() {
    let report = ReportView::project(
        gsa_advice::test_fixtures::graphics_config_example(),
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
        gsa_advice::test_fixtures::graphics_config_example(),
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
        gsa_advice::test_fixtures::stale_selector_example(),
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

pub(super) fn overlapping_sources_are_visible() {
    let report = ReportView::project(gsa_workspace::overlap_example(), AttemptToken(15)).unwrap();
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

pub(super) fn unresolved_launch_syntax_stays_neutral_and_separate_from_drafts() {
    let report =
        ReportView::project(gsa_workspace::launch_assignment_example(), AttemptToken(14)).unwrap();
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
    super::super::super::detail_view::render(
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

pub(super) fn component_session_labels_are_visible() {
    let mut input = gsa_workspace::pacing_example();
    input.configuration.pacing.clear();
    input.assessment.advice_context = gsa_advice::test_fixtures::advice_report_fixture(730, false)
        .assessment
        .advice_context;
    input.runner.components = serde_json::from_value(serde_json::json!([{
        "component":"dxvk", "revision":"0123456789abcdef0123456789abcdef01234567",
        "tag":{"major":3,"minor":1,"patch":1,"commits_after_tag":97}, "checkout":"recorded"
    }]))
    .unwrap();
    let text = include_str!("../../../../../../tests/fixtures/proton-session.txt")
        .replace("DXVK: v3.1.1", "DXVK: v3.1.1-97-g0123456789abcde-pcos");
    input.inspection.session_log = Some(
        gsa_collect::collection::session_log::parse(text.as_bytes(), 730, "a".repeat(64), None)
            .unwrap(),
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
        gsa_advice::test_fixtures::artifacts_example(),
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
