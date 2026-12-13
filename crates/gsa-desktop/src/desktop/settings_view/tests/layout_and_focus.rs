use super::*;
use crate::desktop::tests::until;

pub(super) fn about_dialog_is_readable_and_dismissible() {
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

pub(super) fn collapsed_expanders_traverse_focus_without_criticals() {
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
    until(|| lib_win.is_mapped());
    settle();
    // Clicking Coverage in the rail opens the Discovery coverage modal cleanly and closes without criticals.
    let cov_btn = descendants(&library.root)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.widget_name() == "rail-coverage-button")
        .expect("rail-coverage-button");
    cov_btn.emit_clicked();
    until(|| library.coverage_dialog.is_mapped());
    settle();
    assert!(
        all_labels(&library.coverage)
            .iter()
            .any(|t| t.contains("Discovery result "))
    );
    library.coverage_dialog.close();
    until(|| !library.coverage_dialog.is_mapped());
    settle();
    lib_win.close();
    settle();

    // 2. Diagnostics & Evidence tab with session_panel + all 6 evidence expanders collapsed.
    let mut report_input = gsa_workspace::session_log_example();
    report_input.assessment.advice =
        Some(gsa_advice::advice::assess(&report_input, false).unwrap());
    let report = ReportView::project(report_input, AttemptToken(90)).unwrap();
    let settings = SettingsView::new();
    settings.render(&report, |_| {});
    settings.switch_tab("diagnostics");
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
    assert_eq!(settings.visible_tab().as_deref(), Some("advice"));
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
            "One-time wrapper setup",
            "View profile settings",
            &keep_label,
        ],
    );
    if let Some(primary_toggle) = descendants(&settings.advice_page)
        .into_iter()
        .find(|w| w.widget_name() == "quick-apply-primary-mode")
        .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
    {
        primary_toggle.set_active(true);
        settle();
        assert_expander_focus_sweep(&ev_win, &settings.advice_page, &["View launch command"]);
    }
    ev_win.close();
    settle();

    // 3. DetailView with actionable steps (Full evidence & sources collapsed).
    let priority_report =
        ReportView::project(gsa_workspace::priority_examples(), AttemptToken(92)).unwrap();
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
    base_capture.assessment.advice =
        Some(gsa_advice::advice::assess(&base_capture, false).unwrap());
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
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn workspace_master_detail_and_inspect_modes() {
    on_gtk_thread(|| {
        let display = gtk::gdk::Display::default().expect("display");
        let _theme = crate::desktop::theme::ThemeState::new(&display);
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);

        // 1. Steam with GOverlay bgmod wrapper active defaults Quick Apply to GOverlay mode.
        let mut bgmod_capture = crate::desktop::tests::rich_steam_report();
        bgmod_capture.launch.chain.wrappers =
            vec![collection::Wrapper::Goverlay, collection::Wrapper::GsaRun];
        bgmod_capture.launch.chain.gsa_profile_id = Some(bgmod_capture.game.key.clone());
        bgmod_capture.assessment.advice =
            Some(gsa_advice::advice::assess(&bgmod_capture, false).unwrap());
        let bgmod_view = ReportView::project(bgmod_capture, AttemptToken(401)).unwrap();
        assert!(bgmod_view.goverlay_wrapper_active());

        let settings = SettingsView::new();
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

        // 1. Clean single-column Advice cards render severity-colored Current -> Recommended tiles
        //    and Stage / Apply / Details actions without a cluttered left sidebar.
        let advice_col = descendants(&settings.advice_page)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-advice-column")
            .expect("Single-column Advice container");

        let rec_ids: Vec<String> = bgmod_view
            .suggested_changes()
            .map(|s| s.detail.id.clone())
            .collect();
        assert!(rec_ids.len() >= 2, "Expected >= 2 recommended items");
        assert_eq!(
            settings.selected_advice_item().as_deref(),
            Some(rec_ids[0].as_str())
        );

        let cards: Vec<gtk::Widget> = descendants(&advice_col)
            .into_iter()
            .filter(|w| w.has_css_class("gsa-advice-card"))
            .collect();
        assert_eq!(cards.len(), rec_ids.len());
        let second_headline = bgmod_view
            .suggested_changes()
            .nth(1)
            .unwrap()
            .headline(false);
        assert!(
            all_labels(&advice_col).iter().any(|l| l == second_headline),
            "Single-column Advice view must render all recommended items cleanly"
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
        let keep_exp = descendants(&advice_col)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Expander>().ok())
            .find(|e| e.widget_name() == "already-good-expander")
            .expect("Already good expander");
        assert!(keep_exp.is_expanded());

        assert!(settings.select_advice_item(&rec_ids[0]));
        settle();
        screenshot(&window, "workspace-split-wide-dark.png");

        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
        settle();
        screenshot(&window, "workspace-split-wide-light.png");

        // 2. Diagnostics & Evidence tab 2x2 grid & return to Advice.
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
        settings.switch_tab("diagnostics");
        settle();
        assert_eq!(settings.visible_tab().as_deref(), Some("diagnostics"));
        screenshot(&window, "inspect-diagnostics-grid-dark.png");

        settings.switch_tab("advice");
        settle();
        assert_eq!(settings.visible_tab().as_deref(), Some("advice"));

        // 3. Compact 390x800: Advice column fits width cleanly and Details button opens DetailView.
        window.set_default_size(390, 800);
        settle();
        assert!(advice_col.width() <= window.width());

        let first_details = descendants(&cards[0])
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.widget_name() == "gsa-advice-card-details")
            .expect("Details & Source button");
        first_details.emit_clicked();
        settle();
        assert!(opened.borrow_mut().take().is_some());

        settings.switch_tab("diagnostics");
        settle();
        screenshot(&window, "inspect-diagnostics-narrow-dark.png");

        // 4. Clean empty state Diagnostics & Evidence button switches directly to diagnostics tab.
        let clean_view = ReportView::project(
            gsa_advice::test_fixtures::defaults_clean(),
            AttemptToken(402),
        )
        .unwrap();
        assert_eq!(
            clean_view.suggested_changes().count(),
            0,
            "Clean view must have zero recommended changes"
        );
        settings.render(&clean_view, |_| {});
        settle();
        assert_eq!(settings.visible_tab().as_deref(), Some("advice"));
        let open_inspect = descendants(&settings.advice_page)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.widget_name() == "open-inspect-button")
            .expect("Diagnostics & Evidence button inside empty summary card");
        assert!(
            open_inspect.is_visible(),
            "open-inspect-button must be visible at 390x800"
        );
        open_inspect.emit_clicked();
        settle();
        assert_eq!(settings.visible_tab().as_deref(), Some("diagnostics"));

        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
        window.close();
        settle();
    });
}
