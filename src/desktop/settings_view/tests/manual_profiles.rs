use super::*;

pub(super) fn library_separates_manual_profiles() {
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

pub(super) fn reviewed_defaults_and_edits() {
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

pub(super) fn decisions_and_profile_management() {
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
