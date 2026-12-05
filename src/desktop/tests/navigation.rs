use super::*;

#[derive(Clone, Copy)]
struct TabExpectations {
    compact_bar: bool,
    inspect_toggle: bool,
    inspect_ui: bool,
    settings_controls: bool,
    attempt_controls: bool,
    min_distinct: usize,
}

fn assert_tab_traversal(controller: &DesktopController, context: &str, expect: TabExpectations) {
    let banners_scroll = descendants(&controller.workspace_page)
        .into_iter()
        .find(|w| w.widget_name() == "workspace-banners-scroll")
        .expect("workspace-banners-scroll");
    assert!(
        !banners_scroll.is_focusable(),
        "{context}: banners_scroll must remain non-focusable"
    );
    let compact_bar = controller
        .compact_assess
        .parent()
        .expect("compact_bar parent");
    let detail_pane = descendants(&controller.settings.root)
        .into_iter()
        .find(|w| w.has_css_class("gsa-detail-pane"));

    for direction in [
        gtk::DirectionType::TabForward,
        gtk::DirectionType::TabBackward,
    ] {
        assert!(
            controller.back.grab_focus(),
            "{context} ({direction:?}): failed to grab initial focus on back button"
        );
        settle();

        let mut distinct: Vec<gtk::Widget> = Vec::new();
        let mut visited_back = false;
        let mut visited_more = false;
        let mut visited_inspect_btn = false;
        let mut visited_compact_bar = false;
        let mut visited_attempt = false;
        let mut visited_attempt_details = false;
        let mut visited_settings = false;
        let mut visited_back_to_advice = false;

        for step in 0..96 {
            controller
                .window
                .emit_by_name::<()>("move-focus", &[&direction]);
            while glib::MainContext::default().iteration(false) {}

            let focused =
                gtk::prelude::GtkWindowExt::focus(&controller.window).unwrap_or_else(|| {
                    panic!("{context} ({direction:?}) step {step}: window.focus() dropped to None")
                });

            assert!(
                focused.is_visible() && focused.is_sensitive(),
                "{context} ({direction:?}) step {step}: focused hidden/insensitive widget {:?}",
                focused.widget_name()
            );
            assert_ne!(
                focused, banners_scroll,
                "{context} ({direction:?}) step {step}: trapped on banners_scroll"
            );
            if !banners_scroll.is_visible() {
                assert!(
                    !focused.is_ancestor(&banners_scroll),
                    "{context} ({direction:?}) step {step}: hidden banners_scroll descendant received focus"
                );
            }
            if !expect.compact_bar {
                assert!(
                    !focused.is_ancestor(&compact_bar) && focused != compact_bar,
                    "{context} ({direction:?}) step {step}: hidden compact_bar received focus"
                );
            }
            if let Some(dp) = &detail_pane
                && !dp.is_visible()
            {
                assert!(
                    !focused.is_ancestor(dp) && focused != *dp,
                    "{context} ({direction:?}) step {step}: hidden detail_pane received focus"
                );
            }

            if !distinct.contains(&focused) {
                distinct.push(focused.clone());
            }
            if focused == *controller.back.upcast_ref::<gtk::Widget>() {
                visited_back = true;
            }
            if focused == *controller.more_menu.upcast_ref::<gtk::Widget>()
                || focused.is_ancestor(&controller.more_menu)
            {
                visited_more = true;
            }
            if (!expect.compact_bar && focused == *controller.inspect.upcast_ref::<gtk::Widget>())
                || (expect.compact_bar
                    && focused.is_ancestor(&compact_bar)
                    && focused.downcast_ref::<gtk::ToggleButton>().is_some())
            {
                visited_inspect_btn = true;
            }
            if focused.is_ancestor(&compact_bar) {
                visited_compact_bar = true;
            }
            if focused.is_ancestor(&controller.attempt.root) {
                visited_attempt = true;
            }
            if focused.widget_name() == "attempt-details" {
                visited_attempt_details = true;
            }
            if focused.is_ancestor(&controller.settings.root) {
                visited_settings = true;
            }
            if focused.widget_name() == "back-to-advice" {
                visited_back_to_advice = true;
            }
        }

        assert!(
            visited_back && visited_more,
            "{context} ({direction:?}): focus did not wrap through workspace_header (visited_back={visited_back}, visited_more={visited_more}, distinct={})",
            distinct.len()
        );
        assert_eq!(
            visited_inspect_btn, expect.inspect_toggle,
            "{context} ({direction:?}): Inspect toggle reachability mismatch"
        );
        assert_eq!(
            visited_compact_bar, expect.compact_bar,
            "{context} ({direction:?}): compact_bar reachability mismatch"
        );
        assert_eq!(
            visited_attempt, expect.attempt_controls,
            "{context} ({direction:?}): attempt.root controls reachability mismatch"
        );
        let details_shown = descendants(&controller.attempt.root)
            .into_iter()
            .any(|w| w.widget_name() == "attempt-details" && w.is_visible());
        if expect.attempt_controls && details_shown {
            assert!(
                visited_attempt_details,
                "{context} ({direction:?}): status strip Details button never reached"
            );
        }
        if expect.inspect_ui {
            assert!(
                visited_back_to_advice,
                "{context} ({direction:?}): Back to Advice never reached in Inspect"
            );
        }
        if expect.settings_controls {
            assert!(
                visited_settings,
                "{context} ({direction:?}): settings.root controls never reached"
            );
        }
        assert!(
            distinct.len() >= expect.min_distinct,
            "{context} ({direction:?}): expected >= {} distinct focus stops, got {}",
            expect.min_distinct,
            distinct.len()
        );
    }
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn desktop_controller_navigation_breakpoints_and_screenshots() {
    on_gtk_thread(|| {
        struct ScriptedBackend {
            discovery_calls: usize,
            assess_calls: usize,
            block_assess: Option<mpsc::Sender<()>>,
            release_assess: Option<mpsc::Receiver<()>>,
        }
        impl Backend for ScriptedBackend {
            fn discover(
                &mut self,
                observer: &mut AnalysisObserver<'_>,
            ) -> Result<DiscoveryReport, ServiceError> {
                observer(AnalysisStage::DiscoveringGames);
                self.discovery_calls += 1;
                let mut report = multi_launcher_discovery();
                if self.discovery_calls >= 2 {
                    // Omit Steam game on second refresh to trigger availability banner.
                    report
                        .games
                        .retain(|g| g.key != "steam-native-2183900-0123456789ab");
                }
                Ok(report)
            }

            fn assess(
                &mut self,
                key: &str,
                observer: &mut AnalysisObserver<'_>,
            ) -> Result<AutomaticReport, ServiceError> {
                observer(AnalysisStage::CheckingGame);
                self.assess_calls += 1;
                if self.assess_calls == 3 {
                    if let Some(tx) = self.block_assess.take() {
                        let _ = tx.send(());
                    }
                    if let Some(rx) = self.release_assess.take() {
                        let _ = rx.recv_timeout(Duration::from_secs(10));
                    }
                    return Err(ServiceError::Failed);
                }
                let mut report = rich_steam_report();
                if self.assess_calls >= 4 {
                    assert_eq!(key, "lutris-native-0123456789ab");
                    report.game = GameSummary {
                        key: "lutris-native-0123456789ab".into(),
                        title: "Cyberpunk 2077".into(),
                        instance: "lutris-native".into(),
                        build: None,
                    };
                    report.integration = Instance {
                        id: "lutris-native".into(),
                        launcher: Launcher::Lutris,
                        installation: InstallationKind::Native,
                        policy: IntegrationPolicy::Enabled,
                        detected: true,
                        format: "lutris-sqlite".into(),
                    };
                    report.status = AnalysisStatus::Aborted;
                    report.guard.state = GuardState::Aborted;
                    report.guard.reason = Some(GuardReason::HostVisibility);
                    return Ok(report);
                }
                report.status = AnalysisStatus::Completed;
                report.guard.state = GuardState::Completed;
                report.guard.reason = None;
                if self.assess_calls == 2 {
                    // Simulate recheck verification changing PROTON_VKD3D_LOWLATENCY=0
                    if let Some(entry) = report
                        .facts
                        .environment
                        .get_mut(&crate::model::EnvironmentKey::Vkd3dLowLatency)
                    {
                        entry.value = Some(SettingValue::Boolean(false));
                    }
                    report.configured_tools.insert(
                        "goverlay.fgmod.export.PROTON_ENABLE_NVAPI".into(),
                        SettingValue::Integer(1),
                    );
                    report.advice = Some(crate::advice::assess(&report, false).unwrap());
                }
                assert_eq!(key, "steam-native-2183900-0123456789ab");
                Ok(report)
            }
        }

        let temp = tempfile::tempdir().unwrap();
        let history = history::Service::with_store(Store::testing(
            temp.path().join("data"),
            temp.path().join("state"),
        ))
        .unwrap();
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let service = WorkspaceService::with_backend(ScriptedBackend {
            discovery_calls: 0,
            assess_calls: 0,
            block_assess: Some(entered_tx),
            release_assess: Some(release_rx),
        })
        .unwrap();

        let app = adw::Application::builder()
            .application_id("io.github.p1tcode.GameSetupAdvisor.ShellTest")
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
                && controller.session.borrow().discovery().is_some()
        });
        settle();

        // 1. Library view & Scene 1 screenshots (1280x900 & 390x800, Light & Dark)
        assert_eq!(
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref(),
            Some("library")
        );
        let lib_labels = all_labels(&controller.library.root);
        assert!(lib_labels.iter().any(|l| l == "Space Marine 2"));
        assert!(lib_labels.iter().any(|l| l == "Cyberpunk 2077"));
        assert!(lib_labels.iter().any(|l| l == "Alan Wake 2"));
        assert!(lib_labels.iter().any(|l| l == "Expedition 33"));

        capture_scene_variants(&controller.window, "library", || {
            assert!(controller.library.root.width() <= controller.window.width());
            let tools = controller
                .library
                .history
                .parent()
                .and_downcast::<gtk::Box>()
                .unwrap();
            assert_eq!(tools.orientation(), gtk::Orientation::Horizontal);
            let scroller = descendants(&controller.library.root)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
                .find(|s| s.min_content_height() == 80)
                .expect("library scroller with min_content_height == 80");
            assert!(scroller.is_visible());
            let changes_filter = descendants(&controller.library.root)
                .into_iter()
                .find(|w| w.widget_name() == "library-changes-filter")
                .expect("library-changes-filter");
            assert!(
                changes_filter
                    .ancestor(gtk::FlowBox::static_type())
                    .is_some()
            );
        });
        resize_and_settle(&controller.window, 360, 640);
        assert!(controller.library.root.width() <= controller.window.width());
        let assert_workspace_fits = |width: i32, height: i32| {
            resize_and_settle(&controller.window, width, height);
            let inner_w = controller.nav.width();
            let inner_h = controller.nav.height();
            assert!(
                controller.settings.root.width() <= controller.window.width(),
                "settings.root width {} > window width {} at {width}x{height}",
                controller.settings.root.width(),
                controller.window.width()
            );
            assert!(
                controller.settings.root.height() <= controller.window.height(),
                "settings.root height {} > window height {} at {width}x{height}",
                controller.settings.root.height(),
                controller.window.height()
            );
            assert!(
                controller
                    .settings
                    .root
                    .parent()
                    .and_then(|p| p.ancestor(gtk::ScrolledWindow::static_type()))
                    .is_none(),
                "Outer ScrolledWindow must never wrap settings.root at {width}x{height}"
            );
            let header = descendants(&controller.workspace_page)
                .into_iter()
                .filter_map(|w| w.downcast::<adw::HeaderBar>().ok())
                .next()
                .expect("workspace AdwHeaderBar");
            let (header_min, _) = header.preferred_size();
            assert!(
                header_min.width() <= inner_w,
                "workspace_header min width {} > inner width {inner_w} at {width}x{height}",
                header_min.width()
            );
            let toolbar = controller.workspace_page.child().unwrap();
            let (toolbar_min, _) = toolbar.preferred_size();
            assert!(
                toolbar_min.width() <= inner_w && toolbar_min.height() <= inner_h,
                "workspace toolbar min {}x{} > inner {inner_w}x{inner_h} at {width}x{height}",
                toolbar_min.width(),
                toolbar_min.height()
            );
            let (toolbar_min_for_w, _, _, _) = toolbar.measure(gtk::Orientation::Vertical, inner_w);
            assert!(
                toolbar_min_for_w <= inner_h,
                "workspace toolbar height-for-width min {toolbar_min_for_w} > inner_h {inner_h} at {width}x{height}"
            );
            let visible_about = descendants(&controller.window)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .filter(|b| {
                    b.tooltip_text().as_deref() == Some("About GameSetupAdvisor") && b.is_visible()
                })
                .count();
            assert_eq!(
                visible_about, 1,
                "Expected 1 visible About button at {width}x{height}"
            );
            if width <= 560 {
                assert!(controller.compact_assess.is_visible());
                assert!(!controller.assess.is_visible());
                assert_eq!(controller.compact_assess.label(), controller.assess.label());
                assert_eq!(
                    controller.compact_assess.is_sensitive(),
                    controller.assess.is_sensitive()
                );
            } else {
                assert!(!controller.compact_assess.is_visible());
                assert!(controller.assess.is_visible());
            }
        };

        // 2. Non-Steam Lutris selection disables Steam-only import_log while keeping Collection details available
        controller
            .library
            .render(&controller.session.borrow().clone());
        controller
            .session
            .borrow_mut()
            .intent(SessionIntent::Activate("lutris-native-0123456789ab".into()));
        let lutris_row = controller.session.borrow().selected().cloned().unwrap();
        controller.prepare(lutris_row);
        until(|| {
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref()
                == Some("workspace")
        });
        settle();
        assert_eq!(controller.workspace_title.title(), "Cyberpunk 2077");
        assert!(controller.workspace_title.subtitle().contains("Lutris"));
        assert!(controller.outcome.is_visible());
        assert!(
            all_labels(&controller.outcome)
                .join("\n")
                .contains("Ready to assess")
        );
        assert!(!controller.attempt.root.is_visible());
        assert!(!controller.import_log.is_sensitive());
        assert!(controller.history.open.is_sensitive());
        assert!(!controller.history.save.is_sensitive());
        assert!(controller.collection_details.is_sensitive());

        // Regression: 390x640 and 360x640 pre-assess ("Ready to assess" outcome visible) in Advice & Inspect
        assert_workspace_fits(390, 640);
        assert_workspace_fits(360, 640);
        let pre_banners_scroll = descendants(&controller.workspace_page)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
            .find(|s| s.widget_name() == "workspace-banners-scroll")
            .expect("workspace-banners-scroll");
        assert!(pre_banners_scroll.is_visible());
        assert!(!pre_banners_scroll.can_focus());
        for (w, h) in [(390, 800), (1280, 900)] {
            resize_and_settle(&controller.window, w, h);
            assert_tab_traversal(
                &controller,
                &format!("PreAssess-Advice@{w}x{h}"),
                TabExpectations {
                    compact_bar: w <= 560,
                    inspect_toggle: true,
                    inspect_ui: false,
                    settings_controls: false,
                    attempt_controls: false,
                    min_distinct: 6,
                },
            );
        }
        controller.inspect.set_active(true);
        settle();
        assert!(controller.settings.is_inspect_mode());
        assert_workspace_fits(390, 640);
        assert_workspace_fits(360, 640);
        assert!(pre_banners_scroll.is_visible());
        assert!(!pre_banners_scroll.can_focus());
        for (w, h) in [(390, 800), (1280, 900)] {
            resize_and_settle(&controller.window, w, h);
            assert_tab_traversal(
                &controller,
                &format!("PreAssess-Inspect@{w}x{h}"),
                TabExpectations {
                    compact_bar: w <= 560,
                    inspect_toggle: true,
                    inspect_ui: true,
                    settings_controls: true,
                    attempt_controls: false,
                    min_distinct: 9,
                },
            );
        }
        button_by_label(&controller.settings.root, "Back to Advice").emit_clicked();
        settle();
        assert!(!controller.settings.is_inspect_mode());
        assert!(!controller.inspect.is_active());
        resize_and_settle(&controller.window, 390, 800);

        // Open More -> check import_log hidden for non-Steam & open Collection details before assessing
        controller.more_menu.popup();
        settle();
        assert!(!controller.import_log.is_visible());
        controller.collection_details.emit_clicked();
        until(|| {
            descendants(&controller.window)
                .into_iter()
                .any(|w| w.widget_name() == "collection-details-dialog" && w.is_mapped())
        });
        settle();
        assert!(!controller.more_popover.is_visible());
        let details_dialog = descendants(&controller.window)
            .into_iter()
            .find(|w| w.widget_name() == "collection-details-dialog")
            .and_then(|w| w.downcast::<adw::Dialog>().ok())
            .expect("collection-details-dialog");
        assert!(
            all_labels(&details_dialog)
                .join("\n")
                .contains("Ready to assess")
        );
        button_by_label(&details_dialog, "Close").emit_clicked();
        until(|| !details_dialog.is_mapped());
        settle();

        // Back button restores library page
        controller.back.emit_clicked();
        until(|| {
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref()
                == Some("library")
        });
        settle();

        // 3. Activate Steam game -> slim headerbar + More popover -> Assess -> quiet banner + split Advice
        let steam_card = descendants(&controller.library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| {
                b.has_css_class("gsa-game-card")
                    && all_labels(b).iter().any(|t| t == "Space Marine 2")
            })
            .expect("Steam game card button");
        steam_card.emit_clicked();
        until(|| {
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref()
                == Some("workspace")
        });
        settle();
        assert_eq!(controller.workspace_page.title(), "Space Marine 2");
        assert_eq!(controller.workspace_title.title(), "Space Marine 2");
        assert!(!controller.workspace_title.subtitle().is_empty());
        assert!(controller.assess.is_sensitive());
        assert!(controller.inspect.is_sensitive());
        assert!(!controller.inspect.is_active());
        assert!(controller.more_menu.is_sensitive());
        assert!(controller.import_log.is_sensitive());
        controller.more_menu.popup();
        settle();
        assert!(controller.import_log.is_visible());
        controller.more_popover.popdown();
        settle();
        assert!(controller.import_log.is_ancestor(&controller.more_popover));
        assert!(
            controller
                .history
                .save
                .is_ancestor(&controller.more_popover)
        );
        assert!(
            controller
                .history
                .open
                .is_ancestor(&controller.more_popover)
        );
        assert!(
            controller
                .collection_details
                .is_ancestor(&controller.more_popover)
        );
        assert!(
            !descendants(&controller.workspace_page)
                .iter()
                .any(|w| w.has_css_class("gsa-workspace-header")),
            "Old gsa-workspace-header card must be removed"
        );
        assert!(
            controller
                .settings
                .root
                .parent()
                .and_then(|p| p.ancestor(gtk::ScrolledWindow::static_type()))
                .is_none(),
            "Outer workspace_scroll must not wrap settings.root"
        );

        let menu_buttons: Vec<gtk::MenuButton> = descendants(&controller.window)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::MenuButton>().ok())
            .filter(|b| b.tooltip_text().as_deref() == Some("Appearance and display"))
            .collect();
        assert_eq!(menu_buttons.len(), 2);
        assert_eq!(
            menu_buttons.iter().filter(|b| b.is_visible()).count(),
            1,
            "Only workspace appearance button should be visible"
        );

        // Trigger Assess -> wait for finalized Advice report & quiet clean success
        controller.assess.emit_clicked();
        until(|| {
            !controller.session.borrow().busy()
                && controller.rendered.borrow().is_some()
                && !controller.settings.is_inspect_mode()
        });
        settle();
        assert!(
            !controller.attempt.root.is_visible(),
            "quiet_on_clean_success must collapse attempt.root on clean Completed result"
        );
        assert!(
            !controller.outcome.is_visible(),
            "outcome must stay hidden on clean finalized report"
        );
        let banners_scroll = descendants(&controller.workspace_page)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
            .find(|s| s.widget_name() == "workspace-banners-scroll")
            .expect("workspace-banners-scroll");
        assert!(!banners_scroll.is_focusable());
        assert_eq!(
            banners_scroll.height(),
            0,
            "Empty banner scroll area must occupy 0 px on clean success"
        );
        assert!(controller.history.save.is_sensitive());
        assert_eq!(
            controller.history.save.label().as_deref(),
            Some("Save assessment")
        );

        // 4. Split Two-Pane Advice View at 1280x900: independent panes, row 0 auto-selected, Up/Down nav, Already good
        resize_and_settle(&controller.window, 1280, 900);
        let master_pane = descendants(&controller.settings.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
            .find(|w| w.has_css_class("gsa-master-pane"))
            .expect("gsa-master-pane ScrolledWindow");
        let detail_pane = descendants(&controller.settings.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
            .find(|w| w.has_css_class("gsa-detail-pane"))
            .expect("gsa-detail-pane ScrolledWindow");
        assert!(master_pane.is_visible());
        assert!(detail_pane.is_visible());
        assert_ne!(master_pane, detail_pane);
        assert_ne!(master_pane.vadjustment(), detail_pane.vadjustment());
        assert!(
            (360..=400).contains(&master_pane.width()),
            "Expected master pane width in 360..=400, got {}",
            master_pane.width()
        );
        assert!(detail_pane.width() > master_pane.width());

        let report = controller
            .session
            .borrow()
            .report("steam-native-2183900-0123456789ab")
            .expect("Steam report")
            .clone();
        let rec_ids: Vec<String> = report
            .suggested_changes()
            .map(|s| s.detail.id.clone())
            .collect();
        assert!(rec_ids.len() >= 2, "Expected >= 2 recommended items");
        assert_eq!(
            controller.settings.selected_advice_item().as_deref(),
            Some(rec_ids[0].as_str())
        );

        let rec_list = descendants(&master_pane)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ListBox>().ok())
            .next()
            .expect("Recommended changes ListBox");
        let row0 = rec_list.row_at_index(0).expect("row 0");
        assert!(row0.grab_focus());
        settle();
        rec_list.emit_move_cursor(gtk::MovementStep::DisplayLines, 1, false, false);
        settle();
        assert_eq!(
            controller.settings.selected_advice_item().as_deref(),
            Some(rec_ids[1].as_str())
        );
        let second_headline = report.suggested_changes().nth(1).unwrap().headline(false);
        assert!(
            all_labels(&detail_pane)
                .iter()
                .any(|l| l == second_headline),
            "Right Pane must update live on Down arrow navigation"
        );
        rec_list.emit_move_cursor(gtk::MovementStep::DisplayLines, -1, false, false);
        settle();
        assert_eq!(
            controller.settings.selected_advice_item().as_deref(),
            Some(rec_ids[0].as_str())
        );

        // Already good collapsed by default, expanding & selecting updates Right Pane cleanly
        let keep_exp = descendants(&master_pane)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Expander>().ok())
            .find(|e| e.widget_name() == "already-good-expander")
            .expect("already-good-expander");
        assert!(!keep_exp.is_expanded());
        keep_exp.set_expanded(true);
        settle();
        let keep_list = descendants(&keep_exp)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ListBox>().ok())
            .next()
            .expect("Keep ListBox");
        let keep_row = keep_list.row_at_index(0).expect("First Keep row");
        keep_list.select_row(Some(&keep_row));
        settle();
        assert!(all_labels(&detail_pane).iter().any(|l| l == "Keep"));
        assert!(rec_list.selected_row().is_none());

        // Restore row 0 & collapse Already good before capturing Advice scene variants
        rec_list.select_row(Some(&row0));
        keep_exp.set_expanded(false);
        settle();
        capture_scene_variants(&controller.window, "advice", || {
            assert!(controller.settings.root.width() <= controller.window.width());
        });

        // Quick Apply Steam | GOverlay mode switching, clipboard & ToastOverlay
        resize_and_settle(&controller.window, 1280, 900);
        let overlay = descendants(&controller.window)
            .into_iter()
            .find_map(|w| w.downcast::<adw::ToastOverlay>().ok())
            .expect("DesktopController ToastOverlay");
        let primary_mode = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "quick-apply-primary-mode")
            .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
            .expect("quick-apply-primary-mode");
        let gsa_mode = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "quick-apply-gsa-mode")
            .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
            .expect("quick-apply-gsa-mode");
        assert!(gsa_mode.is_active());
        assert!(!primary_mode.is_active());

        let apply_gsa = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "apply-to-gsa-profile")
            .expect("apply-to-gsa-profile button");
        assert!(apply_gsa.is_visible());
        let setup_exp = descendants(&controller.settings.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Expander>().ok())
            .find(|e| e.label().as_deref() == Some("One-time wrapper setup"))
            .expect("One-time wrapper setup expander");
        assert!(!setup_exp.is_expanded());
        setup_exp.set_expanded(true);
        settle();
        let copy_setup = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "copy-gsa-setup-command")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .expect("copy-gsa-setup-command button");
        copy_setup.emit_clicked();
        until(|| {
            all_labels(&overlay)
                .iter()
                .any(|t| t == "Copied gsa-run setup command")
        });
        let setup_clip = read_clipboard_text(&copy_setup).unwrap_or_default();
        assert!(
            setup_clip.contains("gsa-run") && !setup_clip.contains("--game"),
            "{setup_clip}"
        );
        until(|| {
            !all_labels(&overlay)
                .iter()
                .any(|t| t == "Copied gsa-run setup command")
        });

        primary_mode.set_active(true);
        settle();
        let copy_steam = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "copy-steam-launch-options")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .expect("copy-steam-launch-options button");
        copy_steam.emit_clicked();
        until(|| {
            all_labels(&overlay)
                .iter()
                .any(|t| t == "Copied Steam launch options")
        });
        let steam_clip = read_clipboard_text(&copy_steam).unwrap_or_default();
        assert!(steam_clip.contains("%command%"), "{steam_clip}");
        gsa_mode.set_active(true);
        settle();

        // Regression: Collapsed banners (Advice) & AvailOnly (availability revealed alone) Tab traversal
        assert!(!banners_scroll.is_visible());
        assert!(!banners_scroll.can_focus());
        for (w, h) in [(390, 800), (1280, 900)] {
            resize_and_settle(&controller.window, w, h);
            assert_tab_traversal(
                &controller,
                &format!("Collapsed-Advice@{w}x{h}"),
                TabExpectations {
                    compact_bar: w <= 560,
                    inspect_toggle: true,
                    inspect_ui: false,
                    settings_controls: true,
                    attempt_controls: false,
                    min_distinct: if w <= 560 { 10 } else { 12 },
                },
            );
        }

        assert!(!controller.attempt.root.is_visible());
        assert!(!controller.outcome.is_visible());
        controller.availability.set_revealed(true);
        settle();
        assert!(banners_scroll.is_visible());
        assert!(!banners_scroll.can_focus());
        for (w, h) in [(390, 800), (1280, 900)] {
            resize_and_settle(&controller.window, w, h);
            assert_tab_traversal(
                &controller,
                &format!("AvailOnly-Advice@{w}x{h}"),
                TabExpectations {
                    compact_bar: w <= 560,
                    inspect_toggle: true,
                    inspect_ui: false,
                    settings_controls: true,
                    attempt_controls: false,
                    min_distinct: if w <= 560 { 10 } else { 12 },
                },
            );
        }
        controller.inspect.set_active(true);
        settle();
        assert!(banners_scroll.is_visible());
        assert!(!banners_scroll.can_focus());
        for (w, h) in [(390, 800), (1280, 900)] {
            resize_and_settle(&controller.window, w, h);
            assert_tab_traversal(
                &controller,
                &format!("AvailOnly-Inspect@{w}x{h}"),
                TabExpectations {
                    compact_bar: w <= 560,
                    inspect_toggle: true,
                    inspect_ui: true,
                    settings_controls: true,
                    attempt_controls: false,
                    min_distinct: 9,
                },
            );
        }
        controller.inspect.set_active(false);
        controller.availability.set_revealed(false);
        resize_and_settle(&controller.window, 1280, 900);
        assert!(!banners_scroll.is_visible());
        assert!(!banners_scroll.can_focus());
        assert_eq!(banners_scroll.height(), 0);

        // 5. More (...) popover flows: Collection details (while attempt.root collapsed), Save assessment, Saved assessments, Import Proton log
        controller.more_menu.popup();
        settle();
        controller.collection_details.emit_clicked();
        until(|| {
            descendants(&controller.window)
                .into_iter()
                .any(|w| w.widget_name() == "collection-details-dialog" && w.is_mapped())
        });
        settle();
        assert!(!controller.more_popover.is_visible());
        let details_dialog = descendants(&controller.window)
            .into_iter()
            .find(|w| w.widget_name() == "collection-details-dialog")
            .and_then(|w| w.downcast::<adw::Dialog>().ok())
            .expect("collection-details-dialog");
        let details_text = all_labels(&details_dialog).join("\n");
        let details_body_tv = descendants(&details_dialog)
            .into_iter()
            .find(|w| w.widget_name() == "assessment-text")
            .and_then(|w| w.downcast::<gtk::TextView>().ok())
            .expect("assessment-text TextView");
        let details_buf = details_body_tv.buffer();
        let details_body = details_buf
            .text(&details_buf.start_iter(), &details_buf.end_iter(), false)
            .to_string();
        for expected in [
            "Attempt 1",
            "Assessment finished",
            "Guard: Monitoring completed",
        ] {
            assert!(
                details_text.contains(expected),
                "Missing {expected} in {details_text}"
            );
        }
        assert!(
            details_body.contains("Collected setup"),
            "Missing Collected setup in {details_body}"
        );
        button_by_label(&details_dialog, "Close").emit_clicked();
        until(|| !details_dialog.is_mapped());
        settle();

        controller.more_menu.popup();
        until(|| controller.more_popover.is_visible());
        settle();
        assert!(controller.history.save.grab_focus());
        settle();
        assert!(controller.history.save.has_focus());
        controller.history.save.emit_clicked();
        until(|| {
            !controller.history.busy()
                && controller.history.save.label().as_deref() == Some("Assessment saved")
        });
        settle();
        assert!(controller.more_popover.is_visible());
        assert!(!controller.history.save.is_sensitive());
        assert!(!controller.history.status.text().is_empty());
        assert!(controller.history.status.is_visible());
        let after_save_focus = gtk::prelude::GtkWindowExt::focus(&controller.window).expect(
            "Focus must remain inside open More popover after Save assessment becomes insensitive",
        );
        assert!(
            after_save_focus.is_ancestor(&controller.more_popover),
            "Expected focus inside More popover after Save assessment, got {:?}",
            after_save_focus.widget_name()
        );
        assert!(after_save_focus.is_sensitive() && after_save_focus.is_visible());
        // Dismissing More popover (Escape/popdown path) returns focus cleanly to More MenuButton.
        controller.more_popover.popdown();
        until(|| !controller.more_popover.is_visible());
        settle();
        let after_more_close_focus = gtk::prelude::GtkWindowExt::focus(&controller.window)
            .expect("Focus must return to More MenuButton after popover dismissal");
        assert!(
            after_more_close_focus == *controller.more_menu.upcast_ref::<gtk::Widget>()
                || after_more_close_focus.is_ancestor(&controller.more_menu),
            "Expected focus on More MenuButton after popover popdown, got {:?}",
            after_more_close_focus.widget_name()
        );
        controller.more_menu.popup();
        until(|| controller.more_popover.is_visible());
        settle();

        // Focus `Saved assessments` inside the open `More` popover, then open & close via button
        assert!(controller.history.focus_open());
        settle();
        controller.history.open.emit_clicked();
        until(|| {
            descendants(&controller.window)
                .into_iter()
                .filter_map(|w| w.downcast::<adw::Dialog>().ok())
                .any(|d| d.title() == "Saved assessments" && d.is_mapped())
        });
        settle();
        assert!(!controller.more_popover.is_visible());
        let history_dialog = descendants(&controller.window)
            .into_iter()
            .filter_map(|w| w.downcast::<adw::Dialog>().ok())
            .find(|d| d.title() == "Saved assessments")
            .expect("Saved assessments dialog");
        button_by_label(&history_dialog, "Close history").emit_clicked();
        until(|| !history_dialog.is_mapped());
        settle();
        let after_btn_close_focus = gtk::prelude::GtkWindowExt::focus(&controller.window)
            .expect("Window focus must not be lost after closing Saved assessments");
        assert!(
            after_btn_close_focus == *controller.more_menu.upcast_ref::<gtk::Widget>()
                || after_btn_close_focus.is_ancestor(&controller.more_menu),
            "Expected focus on More MenuButton after Close history, got {:?}",
            after_btn_close_focus.widget_name()
        );

        // Re-open from More popover, dismiss via dialog.close() (Escape path), verify focus & Tab
        controller.more_menu.popup();
        until(|| controller.more_popover.is_visible());
        settle();
        assert!(controller.history.focus_open());
        settle();
        controller.history.open.emit_clicked();
        until(|| {
            descendants(&controller.window)
                .into_iter()
                .filter_map(|w| w.downcast::<adw::Dialog>().ok())
                .any(|d| d.title() == "Saved assessments" && d.is_mapped())
        });
        settle();
        assert!(!controller.more_popover.is_visible());
        let history_dialog = descendants(&controller.window)
            .into_iter()
            .filter_map(|w| w.downcast::<adw::Dialog>().ok())
            .find(|d| d.title() == "Saved assessments")
            .expect("Saved assessments dialog");
        history_dialog.close();
        until(|| !history_dialog.is_mapped());
        settle();
        let after_esc_close_focus = gtk::prelude::GtkWindowExt::focus(&controller.window)
            .expect("Window focus must not be lost after dismissing Saved assessments");
        assert!(
            after_esc_close_focus == *controller.more_menu.upcast_ref::<gtk::Widget>()
                || after_esc_close_focus.is_ancestor(&controller.more_menu),
            "Expected focus on More MenuButton after dialog dismissal, got {:?}",
            after_esc_close_focus.widget_name()
        );
        for direction in [
            gtk::DirectionType::TabForward,
            gtk::DirectionType::TabBackward,
        ] {
            let before_step = gtk::prelude::GtkWindowExt::focus(&controller.window)
                .expect("Focus must stay valid before Tab traversal step");
            controller
                .window
                .emit_by_name::<()>("move-focus", &[&direction]);
            while glib::MainContext::default().iteration(false) {}
            let next_focus = gtk::prelude::GtkWindowExt::focus(&controller.window)
                .expect("Tab traversal must keep working after closing Saved assessments");
            assert_ne!(next_focus, before_step);
        }

        controller.more_menu.popup();
        settle();
        controller.import_log.emit_clicked();
        until(|| {
            descendants(&controller.window)
                .into_iter()
                .any(|w| w.widget_name() == "session-log-dialog" && w.is_mapped())
        });
        settle();
        assert!(!controller.more_popover.is_visible());
        let log_dialog = descendants(&controller.window)
            .into_iter()
            .find(|w| w.widget_name() == "session-log-dialog")
            .and_then(|w| w.downcast::<adw::Dialog>().ok())
            .expect("session-log-dialog");
        assert!(
            all_labels(&log_dialog)
                .join("\n")
                .contains("steam-2183900.log")
        );
        button_by_label(&log_dialog, "Close").emit_clicked();
        until(|| !log_dialog.is_mapped());
        settle();

        // 6. Inspect toggle, 2x2 Diagnostics grid, ViewSwitcher breakpoints, Settings, Evidence & Back to Advice sync
        controller.inspect.emit_clicked();
        settle();
        assert!(controller.settings.is_inspect_mode());
        assert!(controller.inspect.is_active());
        assert_eq!(
            controller.settings.stack.visible_child_name().as_deref(),
            Some("diagnostics")
        );
        let diag_labels = all_labels(&controller.settings.root).join("\n");
        for expected in [
            "Game & Binaries",
            "Proton & Runner",
            "GPU & Vulkan",
            "Host Capabilities",
            "Settings Summary",
            "NVIDIA GeForce RTX 5080",
            "VK_EXT_descriptor_heap",
            "VK_NV_low_latency2",
            "PROTON_USE_NTSYNC",
        ] {
            assert!(
                diag_labels.contains(expected),
                "Missing {expected} in {diag_labels}"
            );
        }

        let view_switcher = descendants(&controller.settings.root)
            .into_iter()
            .find_map(|w| w.downcast::<adw::ViewSwitcher>().ok())
            .expect("Inspect ViewSwitcher");
        let view_switcher_bar = descendants(&controller.settings.root)
            .into_iter()
            .find_map(|w| w.downcast::<adw::ViewSwitcherBar>().ok())
            .expect("Inspect ViewSwitcherBar");
        let diag_rows: Vec<gtk::Box> = descendants(&controller.settings.root)
            .into_iter()
            .filter(|w| w.has_css_class("gsa-diag-row"))
            .filter_map(|w| w.downcast::<gtk::Box>().ok())
            .collect();
        assert_eq!(diag_rows.len(), 2);

        resize_and_settle(&controller.window, 1280, 900);
        assert!(view_switcher.is_visible());
        assert!(!view_switcher_bar.is_visible());
        for row in &diag_rows {
            assert_eq!(row.orientation(), gtk::Orientation::Horizontal);
        }
        assert!(!banners_scroll.is_visible());
        assert!(!banners_scroll.can_focus());
        assert_tab_traversal(
            &controller,
            "Collapsed-Inspect@1280x900",
            TabExpectations {
                compact_bar: false,
                inspect_toggle: true,
                inspect_ui: true,
                settings_controls: true,
                attempt_controls: false,
                min_distinct: 9,
            },
        );

        resize_and_settle(&controller.window, 390, 800);
        assert!(!view_switcher.is_visible());
        assert!(view_switcher_bar.is_visible() && view_switcher_bar.reveals());
        for row in &diag_rows {
            assert_eq!(row.orientation(), gtk::Orientation::Vertical);
        }
        assert!(!banners_scroll.is_visible());
        assert!(!banners_scroll.can_focus());
        assert_tab_traversal(
            &controller,
            "Collapsed-Inspect@390x800",
            TabExpectations {
                compact_bar: true,
                inspect_toggle: true,
                inspect_ui: true,
                settings_controls: true,
                attempt_controls: false,
                min_distinct: 9,
            },
        );

        let inspect_scroll = descendants(&controller.settings.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
            .find(|s| s.min_content_height() == 80)
            .expect("inspect ScrolledWindow");
        assert_workspace_fits(390, 640);
        assert_workspace_fits(360, 640);
        let diag_overview = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "diagnostics-overview")
            .expect("diagnostics-overview");
        capture_scene_variants_at(
            &controller.window,
            "diagnostics",
            || scroll_to_widget(&inspect_scroll, &diag_overview, 8.0),
            || assert!(controller.settings.root.width() <= controller.window.width()),
        );

        controller.settings.show_inspect_tab("settings");
        settle();
        capture_scene_variants(&controller.window, "settings", || {
            assert!(controller.settings.root.width() <= controller.window.width());
        });

        controller.settings.show_inspect_tab("evidence");
        settle();
        capture_scene_variants(&controller.window, "evidence", || {
            assert!(controller.settings.root.width() <= controller.window.width());
        });

        button_by_label(&controller.settings.root, "Back to Advice").emit_clicked();
        settle();
        assert!(!controller.settings.is_inspect_mode());
        assert!(!controller.inspect.is_active());

        // 7. ResultAnchor persistence + Compact 390x800 DetailView fallback + Recheck banner visibility
        resize_and_settle(&controller.window, 1280, 900);
        let master_pane = descendants(&controller.settings.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
            .find(|w| w.has_css_class("gsa-master-pane"))
            .expect("gsa-master-pane");
        let rec_list = descendants(&master_pane)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ListBox>().ok())
            .next()
            .expect("Recommended changes ListBox");
        let row1 = rec_list.row_at_index(1).expect("row 1");
        rec_list.select_row(Some(&row1));
        settle();
        assert_eq!(
            controller.settings.selected_advice_item().as_deref(),
            Some(rec_ids[1].as_str())
        );
        controller.remember_reading();
        assert_eq!(
            controller
                .session
                .borrow()
                .installation("steam-native-2183900-0123456789ab")
                .unwrap()
                .view_anchor
                .item
                .as_deref(),
            Some(rec_ids[1].as_str())
        );

        // Compact 390x640, 360x640 & 390x800 post-assess Advice; activating a checklist row opens DetailView
        assert_workspace_fits(390, 640);
        assert_workspace_fits(360, 640);
        resize_and_settle(&controller.window, 390, 800);
        let detail_pane = descendants(&controller.settings.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
            .find(|w| w.has_css_class("gsa-detail-pane"))
            .expect("gsa-detail-pane");
        let divider = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.has_css_class("gsa-pane-divider"))
            .expect("gsa-pane-divider");
        assert!(!detail_pane.is_visible());
        assert!(!divider.is_visible());
        row1.emit_activate();
        until(|| controller.detail.root.is_mapped());
        settle();

        capture_scene_variants(&controller.window, "detail", || {
            assert!(controller.detail.root.width() <= controller.window.width());
        });

        // Copy evidence inside DetailView -> verifies "Copied" label and clipboard
        let supporting = descendants(&controller.detail.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Expander>().ok())
            .find(|e| e.widget_name() == "supporting-evidence")
            .expect("supporting-evidence expander");
        supporting.set_expanded(true);
        settle();
        let copy_ev = descendants(&controller.detail.root)
            .into_iter()
            .find(|w| w.widget_name() == "copy-evidence")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .expect("copy-evidence button");
        copy_ev.emit_clicked();
        settle();
        assert!(
            all_labels(&controller.detail.root)
                .iter()
                .any(|t| t == "Copied")
        );
        let ev_clip = read_clipboard_text(&copy_ev).unwrap_or_default();
        assert!(!ev_clip.is_empty());

        // Trigger offer_recheck inside DetailView ("Recheck this change")
        if let Some(recheck_btn) = descendants(&controller.detail.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.label().as_deref() == Some("Recheck this change"))
        {
            recheck_btn.emit_clicked();
            until(|| !controller.detail.root.is_mapped() && !controller.session.borrow().busy());
            settle();
            assert!(
                controller.attempt.root.is_visible(),
                "quiet_on_clean_success must keep attempt.root visible when recheck banner is shown"
            );
            let recheck_label = descendants(&controller.attempt.root)
                .into_iter()
                .find(|w| w.has_css_class("gsa-recheck"))
                .expect("recheck label");
            assert!(recheck_label.is_visible());
        } else {
            button_by_label(&controller.window, "Close details").emit_clicked();
            until(|| !controller.detail.root.is_mapped());
        }

        // Pop back to library & refresh to trigger availability banner when Steam game disappears
        controller.back.emit_clicked();
        until(|| {
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref()
                == Some("library")
        });
        controller.refresh.emit_clicked();
        until(|| !controller.session.borrow().busy());
        settle();
        assert!(
            !controller
                .session
                .borrow()
                .available("steam-native-2183900-0123456789ab")
        );

        // Click retained unavailable button in Coverage to open unavailable installation -> banner revealed
        let cov_exp = descendants(&controller.library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Expander>().ok())
            .find(|e| e.label().as_deref() == Some("Discovery coverage"))
            .unwrap();
        cov_exp.set_expanded(true);
        settle();
        let retained_btn = descendants(&controller.library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| {
                all_labels(b).iter().any(|t| t.contains("Space Marine 2"))
                    && !b.has_css_class("gsa-game-card")
            })
            .expect("retained unavailable button");
        retained_btn.emit_clicked();
        until(|| {
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref()
                == Some("workspace")
        });
        assert!(controller.availability.is_revealed());
        settle();
        let retained_attempt_controls = controller.attempt.root.is_visible();
        assert_eq!(banners_scroll.can_focus(), retained_attempt_controls);
        for (w, h) in [(390, 800), (1280, 900)] {
            resize_and_settle(&controller.window, w, h);
            assert_tab_traversal(
                &controller,
                &format!("RetainedMissing-Advice@{w}x{h}"),
                TabExpectations {
                    compact_bar: w <= 560,
                    inspect_toggle: true,
                    inspect_ui: false,
                    settings_controls: true,
                    attempt_controls: retained_attempt_controls,
                    min_distinct: 10,
                },
            );
        }
        controller.inspect.set_active(true);
        settle();
        for (w, h) in [(390, 800), (1280, 900)] {
            resize_and_settle(&controller.window, w, h);
            assert_tab_traversal(
                &controller,
                &format!("RetainedMissing-Inspect@{w}x{h}"),
                TabExpectations {
                    compact_bar: w <= 560,
                    inspect_toggle: true,
                    inspect_ui: true,
                    settings_controls: true,
                    attempt_controls: retained_attempt_controls,
                    min_distinct: 9,
                },
            );
        }
        controller.inspect.set_active(false);
        resize_and_settle(&controller.window, 390, 800);

        // Test quit_confirmation(false) during active assessment + error visibility
        controller.back.emit_clicked();
        until(|| {
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref()
                == Some("library")
        });
        controller
            .session
            .borrow_mut()
            .intent(SessionIntent::Activate("lutris-native-0123456789ab".into()));
        let lutris_row = controller.session.borrow().selected().cloned().unwrap();
        controller.prepare(lutris_row);
        assert!(controller.assess.is_sensitive());
        controller.assess.emit_clicked();
        entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        settle();
        assert!(controller.attempt.root.is_visible());
        assert!(banners_scroll.is_visible());
        assert!(!banners_scroll.can_focus());
        for (w, h) in [(390, 800), (1280, 900)] {
            resize_and_settle(&controller.window, w, h);
            assert_tab_traversal(
                &controller,
                &format!("Pending-Advice@{w}x{h}"),
                TabExpectations {
                    compact_bar: w <= 560,
                    inspect_toggle: false,
                    inspect_ui: false,
                    settings_controls: false,
                    attempt_controls: false,
                    min_distinct: 4,
                },
            );
        }
        controller.settings.set_inspect_mode(true);
        settle();
        assert!(controller.settings.is_inspect_mode());
        assert!(!banners_scroll.can_focus());
        for (w, h) in [(390, 800), (1280, 900)] {
            resize_and_settle(&controller.window, w, h);
            assert_tab_traversal(
                &controller,
                &format!("Pending-Inspect@{w}x{h}"),
                TabExpectations {
                    compact_bar: w <= 560,
                    inspect_toggle: false,
                    inspect_ui: true,
                    settings_controls: true,
                    attempt_controls: false,
                    min_distinct: 7,
                },
            );
        }
        controller.settings.set_inspect_mode(false);
        resize_and_settle(&controller.window, 390, 800);
        assert!(!controller.assess.is_sensitive());
        assert!(!controller.inspect.is_sensitive());
        assert!(!controller.import_log.is_sensitive());
        assert!(!controller.history.open.is_sensitive());
        assert_eq!(controller.request_close(), glib::Propagation::Stop);
        let qdialog = controller.quit_dialog.borrow().as_ref().unwrap().clone();
        until(|| qdialog.is_mapped());
        assert_eq!(
            qdialog.heading().as_deref(),
            Some("Quit during assessment?")
        );
        assert_eq!(
            qdialog
                .default_widget()
                .and_downcast::<gtk::Button>()
                .unwrap()
                .label()
                .as_deref(),
            Some("Keep assessing")
        );
        assert!(qdialog.close());
        until(|| controller.quit_dialog.borrow().is_none());
        release_tx.send(()).unwrap();
        until(|| !controller.session.borrow().busy());
        settle();
        assert!(controller.attempt.root.is_visible());
        assert!(controller.outcome.is_visible());
        assert_eq!(controller.assess.label().as_deref(), Some("Retry"));
        assert!(
            all_labels(&controller.outcome)
                .join("\n")
                .contains("No report available for this attempt")
        );

        // Regression: post-assess failure ("Retry" with attempt.root + outcome visible) fits at 390x640, 360x640, 360x480 in Advice & Inspect
        assert!(!controller.settings.is_inspect_mode());
        for (w, h) in [(390, 640), (360, 640), (360, 480)] {
            assert_workspace_fits(w, h);
        }
        assert!(banners_scroll.is_visible());
        assert!(banners_scroll.can_focus());
        for (w, h) in [(390, 800), (1280, 900)] {
            resize_and_settle(&controller.window, w, h);
            assert_tab_traversal(
                &controller,
                &format!("PostAssessFailed-Advice@{w}x{h}"),
                TabExpectations {
                    compact_bar: w <= 560,
                    inspect_toggle: true,
                    inspect_ui: false,
                    settings_controls: false,
                    attempt_controls: true,
                    min_distinct: 7,
                },
            );
        }
        controller.inspect.set_active(true);
        settle();
        assert!(controller.settings.is_inspect_mode());
        for (w, h) in [(390, 640), (360, 640), (360, 480)] {
            assert_workspace_fits(w, h);
        }
        assert!(banners_scroll.is_visible());
        assert!(banners_scroll.can_focus());
        for (w, h) in [(390, 800), (1280, 900)] {
            resize_and_settle(&controller.window, w, h);
            assert_tab_traversal(
                &controller,
                &format!("PostAssessFailed-Inspect@{w}x{h}"),
                TabExpectations {
                    compact_bar: w <= 560,
                    inspect_toggle: true,
                    inspect_ui: true,
                    settings_controls: true,
                    attempt_controls: true,
                    min_distinct: 10,
                },
            );
        }
        controller.inspect.set_active(false);
        settle();
        assert!(!controller.settings.is_inspect_mode());

        // Regression: post-assess Aborted/Retry with WorkspaceAdvice mounted alongside attempt.root + outcome
        controller.assess.emit_clicked();
        until(|| !controller.session.borrow().busy() && controller.rendered.borrow().is_some());
        settle();
        assert!(controller.attempt.root.is_visible());
        assert!(controller.outcome.is_visible());
        assert_eq!(controller.assess.label().as_deref(), Some("Retry"));
        assert!(banners_scroll.is_visible());
        assert!(banners_scroll.can_focus());
        for (w, h) in [(390, 640), (360, 640), (360, 480), (390, 800), (1280, 900)] {
            assert_workspace_fits(w, h);
            if (w, h) == (1280, 900) || (w, h) == (390, 800) {
                screenshot(
                    &controller.window,
                    &format!("workspace-status-strip-{w}x{h}.png"),
                );
            }
            if h >= 800 {
                let adj = banners_scroll.vadjustment();
                assert!(
                    adj.upper() <= adj.page_size() + 1.0,
                    "banners_scroll must not need scrolling at {w}x{h} (upper={}, page={})",
                    adj.upper(),
                    adj.page_size()
                );
                assert_tab_traversal(
                    &controller,
                    &format!("PostAssessAborted-Advice@{w}x{h}"),
                    TabExpectations {
                        compact_bar: w <= 560,
                        inspect_toggle: true,
                        inspect_ui: false,
                        settings_controls: true,
                        attempt_controls: true,
                        min_distinct: 9,
                    },
                );
            }
        }
        controller.inspect.set_active(true);
        settle();
        assert!(controller.settings.is_inspect_mode());
        assert!(banners_scroll.is_visible());
        assert!(banners_scroll.can_focus());
        for (w, h) in [(390, 640), (360, 640), (360, 480), (390, 800), (1280, 900)] {
            assert_workspace_fits(w, h);
            if h >= 800 {
                let adj = banners_scroll.vadjustment();
                assert!(
                    adj.upper() <= adj.page_size() + 1.0,
                    "banners_scroll must not need scrolling in Inspect at {w}x{h} (upper={}, page={})",
                    adj.upper(),
                    adj.page_size()
                );
                assert_tab_traversal(
                    &controller,
                    &format!("PostAssessAborted-Inspect@{w}x{h}"),
                    TabExpectations {
                        compact_bar: w <= 560,
                        inspect_toggle: true,
                        inspect_ui: true,
                        settings_controls: true,
                        attempt_controls: true,
                        min_distinct: 10,
                    },
                );
            }
        }
        controller.inspect.set_active(false);
        settle();

        // Clean shutdown
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
        controller.remove_source();
        controller.history.finish();
        controller.window.close();
        until(|| !controller.window.is_visible());
        assert!(controller.service.take().unwrap().finish_idle().is_ok());
    });
}
