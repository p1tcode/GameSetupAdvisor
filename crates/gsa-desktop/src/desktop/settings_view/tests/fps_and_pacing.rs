use super::*;

pub(super) fn fps_overview_is_paused_and_optional_context_remains_accessible() {
    let settings = SettingsView::new();
    for (maximum_fps, target_fps) in [(false, None), (true, None), (false, Some(120))] {
        let mut input = gsa_workspace::pacing_example();
        input.inspection.goal.maximum_fps = maximum_fps;
        input.inspection.goal.target_fps = target_fps;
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

    let mut input = gsa_workspace::session_log_example();
    input.inspection.session_log.as_mut().unwrap().runtime =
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
    input.inspection.controllers = Some(collection::controllers::Controllers {
        observed: vec![collection::controllers::Controller::GameMode],
        name_only: vec![collection::controllers::Controller::AnanicyCpp],
        scan_issue: Some(collection::CollectionIssue::Limit),
        gamemode_configs: vec![],
        ananicy_configs: vec![],
        game_rules: None,
        power: None,
        falcond: None,
        gamemode_active_clients: None,
    });
    input.launch.chain.wrappers = vec![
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
    let report = ReportView::project(
        gsa_advice::test_fixtures::controllers_overlap_example(),
        AttemptToken(76),
    )
    .unwrap();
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
    input.launch.goverlay_profiles = serde_json::from_value(serde_json::json!([{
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
    input.launch.goverlay_profiles[0].selected.tweaks_enabled = false;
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

pub(super) fn low_latency_setup_proof_is_visible_and_neutral() {
    let settings = SettingsView::new();
    let report = ReportView::project(
        gsa_advice::test_fixtures::low_latency_example(),
        AttemptToken(172),
    )
    .unwrap();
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
        crate::workspace::collection_cross_tests::graphics_config::cache_tests::example(),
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
    let renderer = ReportView::project(
        gsa_advice::test_fixtures::renderer_example(),
        AttemptToken(211),
    )
    .unwrap();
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
        crate::workspace::collection_cross_tests::graphics_config::loader_tests::example(),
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
    assert!(cards[0].has_css_class("gsa-high"));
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
    let mut stopped = gsa_advice::test_fixtures::low_latency_example();
    stopped.status = model::AnalysisStatus::Aborted;
    stopped.guard.state = gsa_collect::guard::GuardState::Aborted;
    stopped.guard.reason = Some(gsa_collect::guard::GuardReason::MonitorStale);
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

pub(super) fn pacing_sources_are_readable() {
    let mut input = gsa_workspace::pacing_example();
    input.runner.components = serde_json::from_value(serde_json::json!([{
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
    result_stack(&settings).set_visible_child_name("diagnostics");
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
    result_stack(&settings).set_visible_child_name("diagnostics");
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

pub(super) fn gamescope_limits_are_readable() {
    let report = ReportView::project(gsa_workspace::gamescope_example(), AttemptToken(11)).unwrap();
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

pub(super) fn pacing_cleanup_button_previews_and_applies_via_async_channel() {
    use crate::desktop::tests::until;
    use gsa_actions::pacing_cleanup::{
        PacingCleanupTarget, PacingConfigKind, apply_cleanup, preview_cleanup,
    };
    use gsa_collect::collection::pacing::{
        Declaration as PacingDecl, Layer as PacingLayer, OptionKey, Scope as PacingScope,
        Selection, Source as PacingSource, Value as PacingVal,
    };
    use gsa_launch::gamescope_types::{GamescopeInvocation, GamescopeLimit, GamescopeLimitKind};
    use std::cell::Cell;

    let tmp = tempfile::tempdir().unwrap();
    let mango_path = tmp.path().join("MangoHud.conf");
    let bgmod_path = tmp.path().join("bgmod.conf");
    let mango_orig = "# Header comment\ngpu_stats\nfps_limit=60\nvsync=3\n";
    let bgmod_orig = "[Config]\nGOVERLAY_MANGOHUD=1\n[Env]\nMANGOHUD_CONFIG=fps_only,fps_limit=120\nMANGOHUD_FPS_LIMIT=90\nPROTON_USE_NTSYNC=1\n";
    std::fs::write(&mango_path, mango_orig).unwrap();
    std::fs::write(&bgmod_path, bgmod_orig).unwrap();

    let targets = vec![
        PacingCleanupTarget {
            kind: PacingConfigKind::MangoHudConf,
            path: mango_path.clone(),
        },
        PacingCleanupTarget {
            kind: PacingConfigKind::GoverlayBgmodConf,
            path: bgmod_path.clone(),
        },
    ];

    let mut input = gsa_advice::test_fixtures::defaults_clean();
    input.launch.chain.gamescope.push(GamescopeInvocation {
        wrapper_index: 1,
        source: "steam.launch_options".into(),
        limits: vec![GamescopeLimit {
            kind: GamescopeLimitKind::RefreshDivisor,
            value: 120,
        }],
        mangoapp_requested: false,
        flags: Vec::new(),
    });
    input.configuration.pacing.push(PacingLayer {
        source: PacingSource::MangoExplicit,
        origin: None,
        preset: None,
        selection: Selection::Configured,
        declarations: vec![PacingDecl {
            option: OptionKey::MangoFpsLimit,
            value: PacingVal::Rates(vec![60.0]),
            section: 1,
            scope: PacingScope::MatchingExecutable,
        }],
        issue: None,
    });
    input.configuration.tools.insert(
        "pacing.fps_cleanup_eligible".into(),
        model::SettingValue::Boolean(true),
    );
    input.assessment.advice = Some(gsa_advice::advice::assess(&input, false).unwrap());
    let report = ReportView::project(input, AttemptToken(95)).unwrap();

    let settings = SettingsView::new();
    let reassess_count = Rc::new(Cell::new(0usize));
    let targets_for_cb = targets.clone();
    settings.set_on_clean_fps_conflict(move |_game_key, dry_run, on_done| {
        let targets_bg = targets_for_cb.clone();
        let (tx, rx) = async_channel::bounded::<Result<CleanFpsConflictResult, String>>(1);
        std::thread::spawn(move || {
            let res = if dry_run {
                targets_bg
                    .iter()
                    .map(preview_cleanup)
                    .collect::<Result<Vec<_>, _>>()
                    .map(CleanFpsConflictResult::Preview)
            } else {
                targets_bg
                    .iter()
                    .map(apply_cleanup)
                    .collect::<Result<Vec<_>, _>>()
                    .map(|outcomes| CleanFpsConflictResult::Applied {
                        modified_files: outcomes.len(),
                        removed_entries: outcomes
                            .into_iter()
                            .flat_map(|o| o.removed_entries)
                            .collect(),
                    })
            };
            let _ = tx.send_blocking(res);
        });
        glib::MainContext::default().spawn_local(async move {
            let res = rx.recv().await.unwrap();
            on_done(res);
        });
    });

    let reassess_cb_cnt = reassess_count.clone();
    settings.render_with_recheck(
        &report,
        |_| {},
        None,
        Some(Rc::new(move || {
            reassess_cb_cnt.set(reassess_cb_cnt.get() + 1);
        })),
        None,
        None,
        None,
    );

    let overlay = adw::ToastOverlay::new();
    overlay.set_child(Some(&settings.root));
    let window = adw::Window::builder()
        .title("Pacing cleanup")
        .default_width(760)
        .default_height(900)
        .content(&overlay)
        .build();
    window.add_css_class("gsa-workspace");
    window.present();
    settle();

    let clean_btn = descendants(&settings.root)
        .into_iter()
        .find(|w| w.widget_name() == "gsa-clean-fps-conflict")
        .and_then(|w| w.downcast::<gtk::Button>().ok())
        .expect("gsa-clean-fps-conflict button");
    clean_btn.emit_clicked();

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
    let body = alert.body();
    assert!(body.contains("MangoHud.conf"), "body: {body}");
    assert!(body.contains("bgmod.conf"), "body: {body}");
    assert!(body.contains("fps_limit=60"), "body: {body}");

    button_by_label(&alert, "Clean fps_limit").emit_clicked();
    until(|| reassess_count.get() == 1 && !alert.is_mapped());

    let mango_after = std::fs::read_to_string(&mango_path).unwrap();
    assert!(mango_after.contains("# Header comment\n"));
    assert!(mango_after.contains("# Removed by GameSetupAdvisor: fps_limit=60\n"));
    assert!(mango_after.contains("vsync=3\n"));
    assert!(tmp.path().join("MangoHud.conf.gsa-orig.bak").is_file());
    assert!(tmp.path().join("MangoHud.conf.bak").is_file());

    let bgmod_after = std::fs::read_to_string(&bgmod_path).unwrap();
    assert!(bgmod_after.contains("MANGOHUD_CONFIG=fps_only\n"));
    assert!(bgmod_after.contains("# Removed by GameSetupAdvisor: MANGOHUD_FPS_LIMIT=90\n"));
    assert!(bgmod_after.contains("PROTON_USE_NTSYNC=1\n"));
    assert!(tmp.path().join("bgmod.conf.gsa-orig.bak").is_file());
    assert!(tmp.path().join("bgmod.conf.bak").is_file());

    window.close();
    settle();
}
