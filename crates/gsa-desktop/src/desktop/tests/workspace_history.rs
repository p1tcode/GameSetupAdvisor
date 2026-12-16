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
        let advice_col = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-advice-column")
            .expect("Advice column");
        assert!(
            all_labels(&advice_col)
                .iter()
                .any(|l| l == &second_headline),
            "Advice view must render restored recommended item headline"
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
                && !controller.is_popping_workspace()
                && !controller.has_pending_workspace_push()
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
        assert!(!controller.is_popping_workspace());
        assert!(!controller.has_pending_workspace_push());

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
                        c.is_popping_workspace(),
                        "workspace_page must be marked mid-pop before popped fires"
                    );
                    c.session
                        .borrow_mut()
                        .intent(SessionIntent::Activate(lutris_key.into()));
                    c.prepare(lutris_row.clone());
                    assert!(
                        c.has_pending_workspace_push(),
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
                && !controller.is_popping_workspace()
                && !controller.has_pending_workspace_push()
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

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn pending_changed_and_history_callbacks_allow_reentrant_teardown_without_borrow_panic() {
    on_gtk_thread(|| {
        use crate::desktop::{
            history_view::HistoryView,
            settings_view::{SettingsView, UnassessedContext},
            tweaks_view::{CatalogFilter, TweaksContext, TweaksView},
        };
        use crate::workspace::history;
        use std::time::UNIX_EPOCH;

        // 1. TweaksView::set_on_pending_changed re-entrantly mutates set_on_pending_changed
        //    and calls teardown() without RefCell BorrowMutError.
        let tweaks = TweaksView::new_with_profiles(
            None,
            TweaksContext {
                is_global_page: false,
                initial_filter: CatalogFilter::All,
                launcher: "Steam".into(),
                game_title: Some("Space Marine 2".into()),
                game_key: Some("steam-native-2183900-0123456789ab".into()),
                ..Default::default()
            },
            Some((None, None)),
            |_| {},
            |_| {},
        );
        let stage_one = |view: &TweaksView, name: &str| {
            view.stage_single_item(&crate::workspace::ProfileItem {
                name: name.into(),
                value: Some("1".into()),
                action: crate::workspace::ProfileAction::Enable,
                scope: crate::workspace::ProfileScopeAdvice::PerGameOnly,
                scope_reason: "",
            })
        };

        let first_tw_calls = Rc::new(Cell::new(0usize));
        let second_tw_calls = Rc::new(Cell::new(0usize));
        let tweaks_weak = tweaks.downgrade();
        let first_tw_calls_cb = first_tw_calls.clone();
        let second_tw_calls_cb = second_tw_calls.clone();
        let replaced_once = Rc::new(Cell::new(false));
        tweaks.set_on_pending_changed(move |_| {
            first_tw_calls_cb.set(first_tw_calls_cb.get() + 1);
            if !replaced_once.replace(true)
                && let Some(v) = tweaks_weak.upgrade()
            {
                let v_teardown = v.downgrade();
                let second_cb = second_tw_calls_cb.clone();
                v.set_on_pending_changed(move |count| {
                    second_cb.set(second_cb.get() + 1);
                    if count > 0
                        && let Some(inner) = v_teardown.upgrade()
                    {
                        inner.teardown();
                    }
                });
            }
        });
        assert!(stage_one(&tweaks, "PROTON_USE_NTSYNC"));
        assert_eq!(first_tw_calls.get(), 1);
        assert_eq!(second_tw_calls.get(), 2);
        // After teardown() cleared on_pending_changed, subsequent staging does not panic or invoke cleared cb.
        assert!(stage_one(&tweaks, "PROTON_ENABLE_WAYLAND"));
        assert_eq!(second_tw_calls.get(), 2);

        // 2. SettingsView::set_on_pending_changed re-entrantly calls set_on_pending_changed and
        //    clear_report() (which calls prev.teardown() and notify_pending_zero()) cleanly.
        let settings = SettingsView::new();
        settings.clear_report_with_context(UnassessedContext {
            installation: InstallationView {
                key: "steam-native-2183900-0123456789ab".into(),
                title: "Space Marine 2".into(),
                launcher: "Steam",
                kind: "Native Steam",
                manual_profile: None,
                cover: None,
            },
            lookup: None,
            launcher_target: None,
            on_assess: None,
            on_detail: None,
            on_saved: None,
        });
        settle();

        let settings_rc = Rc::new(settings);
        let settings_cb_ref = Rc::downgrade(&settings_rc);
        let settings_counts = Rc::new(RefCell::new(Vec::<usize>::new()));
        let settings_counts_cb = settings_counts.clone();
        let did_reentrant_clear = Rc::new(Cell::new(false));
        let did_clear_flag = did_reentrant_clear.clone();
        settings_rc.set_on_pending_changed(move |n| {
            settings_counts_cb.borrow_mut().push(n);
            if n > 0
                && !did_clear_flag.replace(true)
                && let Some(s) = settings_cb_ref.upgrade()
            {
                let inner_counts = settings_counts_cb.clone();
                s.set_on_pending_changed(move |m| {
                    inner_counts.borrow_mut().push(m);
                });
                s.clear_report();
            }
        });
        let ntsync_sw = descendants(&settings_rc.root)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-ctrl-PROTON_USE_NTSYNC")
            .and_then(|w| w.downcast::<gtk::Switch>().ok())
            .expect("PROTON_USE_NTSYNC switch");
        ntsync_sw.activate();
        settle();
        assert!(did_reentrant_clear.get());
        assert!(!settings_rc.has_unsaved_edits());
        assert_eq!(settings_counts.borrow().last().copied(), Some(0));

        // 3. HistoryView::connect_changed and HistoryView::connect_library allow re-entrant
        //    callback replacement without BorrowMutError.
        let temp = tempfile::tempdir().unwrap();
        let store = Store::testing(temp.path().join("data"), temp.path().join("state"));
        let window = adw::Window::builder()
            .default_width(800)
            .default_height(600)
            .build();
        let history_view =
            HistoryView::with_service(&window, Some(history::Service::with_store(store).unwrap()));

        let changed_first = Rc::new(Cell::new(0usize));
        let changed_second = Rc::new(Cell::new(0usize));
        let hv_w = Rc::downgrade(&history_view);
        let changed_first_cb = changed_first.clone();
        let changed_second_cb = changed_second.clone();
        history_view.connect_changed(move || {
            changed_first_cb.set(changed_first_cb.get() + 1);
            if let Some(hv) = hv_w.upgrade() {
                let second_cb = changed_second_cb.clone();
                hv.connect_changed(move || {
                    second_cb.set(second_cb.get() + 1);
                });
            }
        });

        let failed_attempt = std::sync::Arc::new(AttemptRecord {
            token: AttemptToken(901),
            number: 901,
            owner_key: "steam-native-2183900-0123456789ab".into(),
            installation: InstallationView {
                key: "steam-native-2183900-0123456789ab".into(),
                title: "Space Marine 2".into(),
                launcher: "Steam",
                kind: "Native Steam",
                manual_profile: None,
                cover: None,
            },
            started_wall: UNIX_EPOCH,
            started_monotonic: Instant::now(),
            stage: None,
            duration: Some(Duration::from_secs(1)),
            elapsed: "00:01".into(),
            outcome: Some(AttemptOutcome::ServiceFailure(ServiceError::Failed)),
        });
        history_view.set_context(failed_attempt.installation.clone(), Some(failed_attempt));
        history_view.save_current();
        assert_eq!(changed_first.get(), 1);
        assert_eq!(changed_second.get(), 0);

        history_view.save_current();
        assert_eq!(changed_first.get(), 1);
        assert_eq!(changed_second.get(), 1);

        let lib_first = Rc::new(Cell::new(0usize));
        let lib_second = Rc::new(Cell::new(0usize));
        let hv_lib_w = Rc::downgrade(&history_view);
        let lib_first_cb = lib_first.clone();
        let lib_second_cb = lib_second.clone();
        history_view.connect_library(move |_| {
            lib_first_cb.set(lib_first_cb.get() + 1);
            if let Some(hv) = hv_lib_w.upgrade() {
                let second_cb = lib_second_cb.clone();
                hv.connect_library(move |_| {
                    second_cb.set(second_cb.get() + 1);
                });
            }
        });
        history_view.refresh_library();
        until(|| lib_first.get() == 1);
        history_view.refresh_library();
        until(|| lib_second.get() == 1);
        assert_eq!(lib_first.get(), 1);
        assert_eq!(lib_second.get(), 1);

        history_view.finish();
        window.close();
        settle();
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn settings_view_reentrant_clear_report_from_pending_changed_and_wide_tweaks_does_not_panic() {
    on_gtk_thread(|| {
        use crate::desktop::settings_view::{SettingsView, UnassessedContext};

        let make_ctx = || UnassessedContext {
            installation: InstallationView {
                key: "steam-native-2183900-0123456789ab".into(),
                title: "Space Marine 2".into(),
                launcher: "Steam",
                kind: "Native Steam",
                manual_profile: None,
                cover: None,
            },
            lookup: None,
            launcher_target: None,
            on_assess: None,
            on_detail: None,
            on_saved: None,
        };

        // 1. Re-entrantly calling clear_report() inside set_on_pending_changed() while
        //    active_tweaks was just borrowed must not raise RefCell BorrowMutError.
        let settings = Rc::new(SettingsView::new());
        settings.clear_report_with_context(make_ctx());
        settle();

        let cleared_on_register = Rc::new(Cell::new(false));
        let cleared_on_register_cb = cleared_on_register.clone();
        let settings_w = Rc::downgrade(&settings);
        settings.set_on_pending_changed(move |_| {
            if !cleared_on_register_cb.replace(true)
                && let Some(s) = settings_w.upgrade()
            {
                s.clear_report();
            }
        });
        assert!(
            cleared_on_register.get(),
            "set_on_pending_changed must have triggered re-entrant clear_report()"
        );

        // 2. Re-populate active_tweaks, then toggle set_wide_tweaks(true) whose rebuild() ->
        //    refresh_chrome() invokes on_pending_changed -> clear_report() without BorrowMutError.
        settings.clear_report_with_context(make_ctx());
        settle();

        let arm_clear = Rc::new(Cell::new(false));
        let cleared_on_wide = Rc::new(Cell::new(false));
        let arm_clear_cb = arm_clear.clone();
        let cleared_on_wide_cb = cleared_on_wide.clone();
        let settings_w2 = Rc::downgrade(&settings);
        settings.set_on_pending_changed(move |_| {
            if arm_clear_cb.get()
                && !cleared_on_wide_cb.replace(true)
                && let Some(s) = settings_w2.upgrade()
            {
                s.clear_report();
            }
        });
        arm_clear.set(true);
        settings.set_wide_tweaks(true);
        assert!(
            cleared_on_wide.get(),
            "set_wide_tweaks(true) must safely allow re-entrant clear_report()"
        );
        assert!(!settings.has_unsaved_edits());
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn tweaks_view_refresh_chrome_allows_reentrant_apply_loaded_profiles_without_borrow_panic() {
    on_gtk_thread(|| {
        use crate::desktop::tweaks_view::{CatalogFilter, TweaksContext, TweaksView};

        let tweaks = TweaksView::new_with_profiles(
            None,
            TweaksContext {
                is_global_page: false,
                initial_filter: CatalogFilter::All,
                launcher: "Steam".into(),
                game_title: Some("Space Marine 2".into()),
                game_key: Some("steam-native-2183900-0123456789ab".into()),
                ..Default::default()
            },
            Some((None, None)),
            |_| {},
            |_| {},
        );

        let reentered = Rc::new(Cell::new(false));
        let reentered_cb = reentered.clone();
        let tweaks_w = tweaks.downgrade();
        tweaks.set_on_pending_changed(move |n| {
            if n > 0
                && !reentered_cb.replace(true)
                && let Some(v) = tweaks_w.upgrade()
            {
                v.apply_loaded_profiles(None, None);
            }
        });

        let staged = tweaks.stage_single_item(&crate::workspace::ProfileItem {
            name: "PROTON_USE_NTSYNC".into(),
            value: Some("1".into()),
            action: crate::workspace::ProfileAction::Enable,
            scope: crate::workspace::ProfileScopeAdvice::PerGameOnly,
            scope_reason: "",
        });
        assert!(staged);
        assert!(
            reentered.get(),
            "refresh_chrome() must allow re-entrant apply_loaded_profiles(None, None)"
        );
        assert!(!tweaks.draft_snapshot().is_empty());
    });
}
