use super::*;

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn desktop_controller_restores_result_anchor_across_games_and_history_switches() {
    on_gtk_thread(|| {
        struct AnchorBackend {
            steam_calls: usize,
            block_steam: Option<mpsc::Sender<()>>,
            release_steam: Option<mpsc::Receiver<()>>,
        }
        impl Backend for AnchorBackend {
            fn discover(
                &mut self,
                observer: &mut AnalysisObserver<'_>,
            ) -> Result<DiscoveryReport, ServiceError> {
                observer(AnalysisStage::DiscoveringGames);
                Ok(multi_launcher_discovery())
            }

            fn assess(
                &mut self,
                key: &str,
                observer: &mut AnalysisObserver<'_>,
            ) -> Result<AutomaticReport, ServiceError> {
                observer(AnalysisStage::CheckingGame);
                if key == "steam-native-2183900-0123456789ab" {
                    self.steam_calls += 1;
                    if self.steam_calls == 2 {
                        if let Some(tx) = self.block_steam.take() {
                            let _ = tx.send(());
                        }
                        if let Some(rx) = self.release_steam.take() {
                            let _ = rx.recv_timeout(Duration::from_secs(10));
                        }
                    }
                    let mut report = rich_steam_report();
                    report.status = AnalysisStatus::Completed;
                    report.guard.state = GuardState::Completed;
                    report.guard.reason = None;
                    return Ok(report);
                }
                assert_eq!(key, "lutris-native-0123456789ab");
                let mut report = rich_steam_report();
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
                report.status = AnalysisStatus::Completed;
                report.guard.state = GuardState::Completed;
                report.guard.reason = None;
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
        let service = WorkspaceService::with_backend(AnchorBackend {
            steam_calls: 0,
            block_steam: Some(entered_tx),
            release_steam: Some(release_rx),
        })
        .unwrap();

        let app = adw::Application::builder()
            .application_id("io.github.p1tcode.GameSetupAdvisor.AnchorTest")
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
        resize_and_settle(&controller.window, 1280, 900);

        let steam_key = "steam-native-2183900-0123456789ab";
        let lutris_key = "lutris-native-0123456789ab";

        // 1. Open and assess Game A (Steam), select the second recommended item.
        controller
            .session
            .borrow_mut()
            .intent(SessionIntent::Activate(steam_key.into()));
        let steam_row = controller.session.borrow().selected().cloned().unwrap();
        controller.prepare(steam_row.clone());
        controller.assess.emit_clicked();
        until(|| !controller.session.borrow().busy() && controller.rendered.borrow().is_some());
        settle();

        let steam_report = controller
            .session
            .borrow()
            .installation(steam_key)
            .and_then(|s| s.viewed_result.as_ref())
            .and_then(|v| v.attempt().report())
            .cloned()
            .unwrap();
        let rec_ids: Vec<String> = steam_report
            .suggested_changes()
            .map(|s| s.detail.id.clone())
            .collect();
        assert!(rec_ids.len() >= 2);
        let second_id = rec_ids[1].clone();
        let second_headline = steam_report
            .suggested_changes()
            .nth(1)
            .unwrap()
            .headline(false)
            .to_owned();
        let keep_setting = steam_report
            .settings
            .iter()
            .find(|s| s.state == FindingState::Keep && s.reviewed_change().is_some())
            .cloned()
            .expect("Keep setting");
        let keep_id = keep_setting.detail.id.clone();

        assert!(controller.settings.select_advice_item(&second_id));
        settle();
        assert_eq!(
            controller.settings.selected_advice_item().as_deref(),
            Some(second_id.as_str())
        );

        // 2. Return to Library, open & assess Game B (Lutris), then switch back to Game A.
        controller.back.emit_clicked();
        until(|| {
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref()
                == Some("library")
        });
        assert_eq!(
            controller
                .session
                .borrow()
                .installation(steam_key)
                .unwrap()
                .view_anchor
                .item
                .as_deref(),
            Some(second_id.as_str())
        );

        controller
            .session
            .borrow_mut()
            .intent(SessionIntent::Activate(lutris_key.into()));
        let lutris_row = controller.session.borrow().selected().cloned().unwrap();
        controller.prepare(lutris_row);
        controller.assess.emit_clicked();
        until(|| !controller.session.borrow().busy() && controller.rendered.borrow().is_some());
        settle();

        // Switch back to Game A -> DesktopController::render_workspace must restore rec_ids[1] in UI.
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
            .intent(SessionIntent::Activate(steam_key.into()));
        controller.prepare(steam_row);
        settle();
        assert_eq!(
            controller.settings.selected_advice_item().as_deref(),
            Some(second_id.as_str()),
            "Switching Game A -> Game B -> Game A must restore second recommended item"
        );
        let detail_pane = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.has_css_class("gsa-detail-pane"))
            .expect("Detail pane");
        assert!(
            all_labels(&detail_pane)
                .iter()
                .any(|l| l == &second_headline),
            "Right Pane must render restored recommended item headline"
        );

        // 3. Select an Already good item on Game A, start a 2nd assessment, view previous while
        //    pending, finish 2nd assessment, then switch ViewNewResult -> ViewPreviousResult.
        assert!(controller.settings.select_advice_item(&keep_id));
        settle();
        assert_eq!(
            controller.settings.selected_advice_item().as_deref(),
            Some(keep_id.as_str())
        );

        controller.assess.emit_clicked();
        entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        settle();
        button_by_label(&controller.attempt.root, "View previous result").emit_clicked();
        settle();
        assert_eq!(
            controller.settings.selected_advice_item().as_deref(),
            Some(keep_id.as_str()),
            "ViewPreviousResult must restore Already good item"
        );
        let keep_exp = descendants(&controller.settings.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Expander>().ok())
            .find(|e| e.widget_name() == "already-good-expander")
            .expect("already-good-expander");
        assert!(keep_exp.is_expanded());
        let detail_pane = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.has_css_class("gsa-detail-pane"))
            .expect("Detail pane");
        assert!(all_labels(&detail_pane).iter().any(|l| l == "Keep"));

        // Finish 2nd assessment while viewing Attempt 1 -> ViewNewResult becomes available.
        release_tx.send(()).unwrap();
        until(|| !controller.session.borrow().busy());
        settle();
        button_by_label(&controller.attempt.root, "View new result").emit_clicked();
        settle();
        let new_rec_id = controller
            .session
            .borrow()
            .installation(steam_key)
            .and_then(|s| s.viewed_result.as_ref())
            .and_then(|v| v.attempt().report())
            .and_then(|r| r.suggested_changes().next())
            .map(|s| s.detail.id.clone())
            .expect("New finalized result first recommended item");
        assert_ne!(new_rec_id, rec_ids[0]);
        assert_eq!(
            controller.settings.selected_advice_item().as_deref(),
            Some(new_rec_id.as_str()),
            "New finalized result starts at first recommended item"
        );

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
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn desktop_controller_back_pop_followed_immediately_by_prepare_settles_on_new_workspace() {
    on_gtk_thread(|| {
        struct PopRaceBackend;
        impl Backend for PopRaceBackend {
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

        let gtk_settings = gtk::Settings::default().expect("GTK settings");
        let prev_animations = gtk_settings.is_gtk_enable_animations();
        gtk_settings.set_gtk_enable_animations(true);

        let temp = tempfile::tempdir().unwrap();
        let history = history::Service::with_store(Store::testing(
            temp.path().join("data"),
            temp.path().join("state"),
        ))
        .unwrap();
        let service = WorkspaceService::with_backend(PopRaceBackend).unwrap();

        let app = adw::Application::builder()
            .application_id("io.github.p1tcode.GameSetupAdvisor.PopRaceTest")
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
        controller.nav.set_animate_transitions(true);

        until(|| {
            controller.window.is_mapped()
                && !controller.session.borrow().busy()
                && controller.session.borrow().discovery().is_some()
        });
        resize_and_settle(&controller.window, 1280, 900);

        let lutris_key = "lutris-native-0123456789ab";
        let steam_key = "steam-native-2183900-0123456789ab";

        let shown_count = Rc::new(Cell::new(0usize));
        {
            let shown_count = shown_count.clone();
            controller.workspace_page.connect_shown(move |_| {
                shown_count.set(shown_count.get() + 1);
            });
        }

        // 1. Open Lutris game workspace and wait for it to finish showing.
        let lutris_card = descendants(&controller.library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| {
                b.has_css_class("gsa-game-card")
                    && all_labels(b).iter().any(|t| t == "Cyberpunk 2077")
            })
            .expect("Lutris game card button");
        lutris_card.emit_clicked();
        until(|| {
            shown_count.get() >= 1
                && controller
                    .nav
                    .visible_page()
                    .and_then(|p| p.tag())
                    .as_deref()
                    == Some("workspace")
        });
        settle();
        assert_eq!(controller.workspace_title.title(), "Cyberpunk 2077");

        // 2. Trigger Back pop AND immediately activate Steam game without waiting for pop completion.
        let steam_card = descendants(&controller.library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| {
                b.has_css_class("gsa-game-card")
                    && all_labels(b).iter().any(|t| t == "Space Marine 2")
            })
            .expect("Steam game card button");
        let prev_shown = shown_count.get();
        controller.back.emit_clicked();
        steam_card.emit_clicked();

        // Allow any animated pop (~250ms) and workspace push to complete.
        until(|| {
            shown_count.get() > prev_shown
                && controller
                    .nav
                    .visible_page()
                    .and_then(|p| p.tag())
                    .as_deref()
                    == Some("workspace")
                && !controller.popping_workspace.get()
                && !controller.pending_workspace_push.get()
        });
        // Settle an extra 350ms so any late popped/animation callbacks would have fired.
        let extra = Instant::now() + Duration::from_millis(350);
        while Instant::now() < extra {
            while glib::MainContext::default().iteration(false) {}
            std::thread::sleep(Duration::from_millis(5));
        }

        assert_eq!(
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref(),
            Some("workspace"),
            "Window must settle on workspace_page rather than snapping back to Library"
        );
        assert!(
            !controller.session.borrow().library_visible(),
            "Session must not be reset to Library after deferred push"
        );
        assert_eq!(
            controller
                .session
                .borrow()
                .selected()
                .map(|s| s.key.as_str()),
            Some(steam_key)
        );
        assert_eq!(controller.workspace_title.title(), "Space Marine 2");
        assert_eq!(controller.workspace_page.title(), "Space Marine 2");
        assert!(!controller.popping_workspace.get());
        assert!(!controller.pending_workspace_push.get());

        // 3. Exercise the exact mid-pop window (after hiding / visible_page="library", before popped)
        //    by calling prepare(lutris_row) during visible_page_notify while workspace_page is popping.
        let lutris_row = controller
            .session
            .borrow()
            .installations()
            .iter()
            .find(|r| r.key == lutris_key)
            .cloned()
            .unwrap();
        let prev_shown = shown_count.get();
        let saw_deferred = Rc::new(Cell::new(false));
        let armed = Rc::new(Cell::new(true));
        {
            let weak = Rc::downgrade(&controller);
            let saw_deferred = saw_deferred.clone();
            let armed = armed.clone();
            let lutris_row = lutris_row.clone();
            controller.nav.connect_visible_page_notify(move |nav| {
                if armed.get()
                    && nav.visible_page().and_then(|p| p.tag()).as_deref() == Some("library")
                    && let Some(c) = weak.upgrade()
                {
                    armed.set(false);
                    assert!(
                        c.popping_workspace.get(),
                        "workspace_page must be marked mid-pop before popped fires"
                    );
                    c.session
                        .borrow_mut()
                        .intent(SessionIntent::Activate(lutris_key.into()));
                    c.prepare(lutris_row.clone());
                    assert!(
                        c.pending_workspace_push.get(),
                        "Mid-pop prepare() must defer workspace push until popped completes"
                    );
                    saw_deferred.set(true);
                }
            });
        }
        controller.nav.pop();
        assert!(
            saw_deferred.get(),
            "Expected mid-pop prepare() hook to execute during nav.pop()"
        );

        until(|| {
            shown_count.get() > prev_shown
                && controller
                    .nav
                    .visible_page()
                    .and_then(|p| p.tag())
                    .as_deref()
                    == Some("workspace")
                && !controller.popping_workspace.get()
                && !controller.pending_workspace_push.get()
        });
        let extra = Instant::now() + Duration::from_millis(350);
        while Instant::now() < extra {
            while glib::MainContext::default().iteration(false) {}
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref(),
            Some("workspace")
        );
        assert!(!controller.session.borrow().library_visible());
        assert_eq!(
            controller
                .session
                .borrow()
                .selected()
                .map(|s| s.key.as_str()),
            Some(lutris_key)
        );
        assert_eq!(controller.workspace_title.title(), "Cyberpunk 2077");
        assert_eq!(controller.workspace_page.title(), "Cyberpunk 2077");

        gtk_settings.set_gtk_enable_animations(prev_animations);
        controller.remove_source();
        controller.history.finish();
        controller.window.close();
        until(|| !controller.window.is_visible());
        controller.window.destroy();
        settle();
        assert!(controller.service.take().unwrap().finish_idle().is_ok());
    });
}
