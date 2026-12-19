use super::*;

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn library_view_empty_error_coverage_and_retained_states() {
    on_gtk_thread(|| {
        let library = LibraryView::new();
        let window = adw::Window::builder()
            .default_width(1000)
            .default_height(800)
            .content(&crate::desktop::scroll(&library.root))
            .build();
        window.add_css_class("gsa-workspace");
        window.present();
        settle();

        // 1. Pending state
        let mut session = WorkspaceSession::default();
        let discover_1 = session.intent(SessionIntent::Refresh).unwrap();
        library.render(&session);
        let cov_child = library.coverage.clone();
        let labels = all_labels(&cov_child).join("\n");
        assert!(
            labels.contains("Discovery coverage is pending."),
            "Pending labels were:\n{labels}"
        );

        // 2. Failed discovery state
        let JobRequest::Discover { token } = discover_1 else {
            panic!("expected Discover");
        };
        assert!(session.apply(JobEvent::Discovered {
            token,
            result: Err(ServiceError::Failed),
        }));
        library.render(&session);
        let labels = all_labels(&cov_child).join("\n");
        assert!(labels.contains("Discovery coverage is unavailable."));

        // 3. Ready(empty) state
        let JobRequest::Discover { token } = session.intent(SessionIntent::Refresh).unwrap() else {
            panic!("expected Discover");
        };
        assert!(session.apply(JobEvent::Discovered {
            token,
            result: Ok(DiscoveryView {
                installations: vec![],
                gaps: vec![],
                integrations: vec![],
                excluded_support_tools: 0,
                withheld_installations: 0,
            }),
        }));
        library.render(&session);
        let empty_box = descendants(&library.root)
            .into_iter()
            .find(|w| all_labels(w).iter().any(|t| t == "No games found"))
            .unwrap();
        assert!(empty_box.is_visible());
        let search_entry = descendants(&library.root)
            .into_iter()
            .find(|w| w.widget_name() == "library-search")
            .unwrap();
        assert!(search_entry.is_sensitive());

        // 4. set_saved(Err) notice
        library.set_saved(Err("history unavailable"));
        let labels = all_labels(&library.root).join("\n");
        assert!(
            labels
                .contains("Saved assessment badges are unavailable. Refresh the library to retry.")
        );

        // 5. Coverage rows (gaps, excluded_support_tools, withheld_installations, integrations) + RefreshFailed + retained_unavailable
        let mut discovery = multi_launcher_discovery();
        discovery.games.push(GameSummary {
            key: "invalid-withheld-key".into(),
            title: "Withheld Game".into(),
            instance: "unknown-instance".into(),
            build: None,
        });
        let JobRequest::Discover { token } = session.intent(SessionIntent::Refresh).unwrap() else {
            panic!("expected Discover");
        };
        assert!(session.apply(JobEvent::Discovered {
            token,
            result: Ok(DiscoveryView::project(&discovery)),
        }));
        // Assess Steam game so it becomes retained when later omitted on refresh
        session.intent(SessionIntent::Activate(
            "steam-native-2183900-0123456789ab".into(),
        ));
        let JobRequest::Assess { token, key, .. } = session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        let report = ReportView::project(rich_steam_report(), token).unwrap();
        assert!(session.apply(JobEvent::Finished {
            token,
            key,
            result: Ok(Box::new(report)),
        }));
        session.intent(SessionIntent::Library);

        // Refresh omitting steam game -> retained_unavailable() populated
        let mut discovery_reduced = multi_launcher_discovery();
        discovery_reduced
            .games
            .retain(|g| g.key != "steam-native-2183900-0123456789ab");
        discovery_reduced.games.push(GameSummary {
            key: "invalid-withheld-key".into(),
            title: "Withheld Game".into(),
            instance: "unknown-instance".into(),
            build: None,
        });
        let JobRequest::Discover { token } = session.intent(SessionIntent::Refresh).unwrap() else {
            panic!("expected Discover");
        };
        assert!(session.apply(JobEvent::Discovered {
            token,
            result: Ok(DiscoveryView::project(&discovery_reduced)),
        }));
        // Trigger RefreshFailed
        let JobRequest::Discover { token } = session.intent(SessionIntent::Refresh).unwrap() else {
            panic!("expected Discover");
        };
        assert!(session.apply(JobEvent::Discovered {
            token,
            result: Err(ServiceError::Failed),
        }));

        library.render(&session);
        let cov_labels = all_labels(&cov_child).join("\n");
        for expected in [
            " · Previous discovery",
            "1 recorded discovery gaps",
            "1 support tools excluded from the game library",
            "1 installation identities could not be safely displayed or selected.",
            "Launcher integrations",
            "Retained session results",
        ] {
            assert!(
                cov_labels.contains(expected),
                "Missing {expected} in {cov_labels}"
            );
        }

        // Verify clicking retained unavailable button emits SessionIntent::Activate
        let emitted = Rc::new(RefCell::new(None));
        let out = emitted.clone();
        library.connect_intent(move |intent| {
            if let SessionIntent::Activate(k) = intent {
                out.replace(Some(k));
            }
        });
        library.coverage_dialog.present(Some(&window));
        until(|| library.coverage_dialog.is_mapped());
        settle();
        let retained_btn = descendants(&library.coverage)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| {
                all_labels(b).iter().any(|t| t.contains("Space Marine 2"))
                    && !b.has_css_class("gsa-game-card")
            })
            .expect("retained button");
        retained_btn.emit_clicked();
        until(|| !library.coverage_dialog.is_mapped());
        settle();
        assert_eq!(
            emitted.borrow().as_deref(),
            Some("steam-native-2183900-0123456789ab")
        );

        window.close();
        settle();
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn library_assess_all_updates_badges_filters_and_supports_stop() {
    on_gtk_thread(|| {
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };

        struct BatchBackend {
            gate: Option<(mpsc::Sender<String>, mpsc::Receiver<()>)>,
            omit_expedition: Arc<AtomicBool>,
        }
        impl Backend for BatchBackend {
            fn discover(
                &mut self,
                observer: &mut AnalysisObserver<'_>,
            ) -> Result<DiscoveryReport, ServiceError> {
                observer(AnalysisStage::DiscoveringGames);
                let mut report = multi_launcher_discovery();
                if self.omit_expedition.load(Ordering::SeqCst) {
                    report
                        .games
                        .retain(|g| g.key != "faugus-native-0123456789ab");
                }
                Ok(report)
            }

            fn assess(
                &mut self,
                key: &str,
                observer: &mut AnalysisObserver<'_>,
            ) -> Result<AutomaticReport, ServiceError> {
                assert!(
                    !(self.omit_expedition.load(Ordering::SeqCst)
                        && key == "faugus-native-0123456789ab"),
                    "removed game must not be assessed after Assess all refreshes discovery"
                );
                observer(AnalysisStage::CheckingGame);
                observer(AnalysisStage::CollectingEvidence);
                if let Some((entered, release)) = &self.gate {
                    let _ = entered.send(key.to_owned());
                    let _ = release.recv_timeout(Duration::from_secs(10));
                }
                let discovery = multi_launcher_discovery();
                let game = discovery
                    .games
                    .into_iter()
                    .find(|g| g.key == key)
                    .expect("discovered game");
                let instance = discovery
                    .instances
                    .into_iter()
                    .find(|i| i.id == game.instance)
                    .expect("discovered instance");
                let mut report = rich_steam_report();
                report.game = game;
                report.integration = instance;
                match key {
                    // Game with suggested changes
                    "steam-native-2183900-0123456789ab" => Ok(report),
                    // Simulated running game (guard blocked -> skipped without aborting batch)
                    "lutris-native-0123456789ab" => {
                        report.status = AnalysisStatus::Blocked;
                        report.guard.state = GuardState::Blocked;
                        report.guard.reason = Some(GuardReason::TargetRunning);
                        report.assessment.advice = None;
                        Ok(report)
                    }
                    // Remaining games: finalized with no suggested changes
                    _ => {
                        if let Some(advice) = report.assessment.advice.as_mut() {
                            advice.findings.clear();
                        }
                        Ok(report)
                    }
                }
            }
        }

        let temp = tempfile::tempdir().unwrap();
        let history = history::Service::with_store(Store::testing(
            temp.path().join("data"),
            temp.path().join("state"),
        ))
        .unwrap();
        let omit_expedition = Arc::new(AtomicBool::new(false));
        let service = WorkspaceService::with_backend(BatchBackend {
            gate: None,
            omit_expedition: omit_expedition.clone(),
        })
        .unwrap();
        let app = adw::Application::builder()
            .application_id("io.github.p1tcode.GameSetupAdvisor.BatchTest")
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
                && controller.library.assess_all.is_sensitive()
        });
        settle();

        // Full sequential batch run across all 4 discovered installations.
        controller.library.assess_all.emit_clicked();
        until(|| {
            controller.batch.borrow().is_none()
                && !controller.session.borrow().busy()
                && controller.library.assess_all.is_sensitive()
        });
        settle();

        // Verify library stayed visible and all 4 installations recorded attempts.
        assert_eq!(
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref(),
            Some("library")
        );
        {
            let session = controller.session.borrow();
            assert!(
                session
                    .report("steam-native-2183900-0123456789ab")
                    .is_some_and(|r| r.suggested_changes().next().is_some())
            );
            assert!(session.report("lutris-native-0123456789ab").is_none());
            assert!(
                session
                    .installation("lutris-native-0123456789ab")
                    .and_then(|s| s.latest_attempt.as_ref())
                    .is_some()
            );
            assert!(
                session
                    .report("heroic-native-0123456789ab")
                    .is_some_and(|r| r.suggested_changes().next().is_none())
            );
            assert!(
                session
                    .report("faugus-native-0123456789ab")
                    .is_some_and(|r| r.suggested_changes().next().is_none())
            );
            assert!(
                session
                    .report("manual-0123456789ab")
                    .is_some_and(|r| r.suggested_changes().next().is_none())
            );
        }

        // Toggling "Has suggested changes" filters directly to Space Marine 2.
        let changes_count = descendants(&controller.library.root)
            .into_iter()
            .find(|w| w.widget_name() == "library-changes-count")
            .unwrap()
            .downcast::<gtk::Label>()
            .unwrap();
        assert_eq!(changes_count.text(), "1");
        let changes_filter = descendants(&controller.library.root)
            .into_iter()
            .find(|w| w.widget_name() == "library-changes-filter")
            .unwrap()
            .downcast::<gtk::CheckButton>()
            .unwrap();
        changes_filter.set_active(true);
        settle();
        let labels = all_labels(&controller.library.root);
        assert!(labels.iter().any(|l| l == "Space Marine 2"));
        assert!(labels.iter().any(|l| l.contains("suggested change")));
        assert!(!labels.iter().any(|l| l == "Alan Wake 2"));
        changes_filter.set_active(false);
        settle();

        // All visible game cards in the grid must share the exact same pixel height regardless of badges/title lines.
        let card_heights: Vec<i32> = descendants(&controller.library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .filter(|b| b.has_css_class("gsa-game-card") && b.is_visible() && b.height() > 0)
            .map(|b| b.height())
            .collect();
        assert!(card_heights.len() >= 4, "expected >= 4 visible cards");
        assert!(
            card_heights.windows(2).all(|w| w[0] == w[1]),
            "game cards must have uniform heights across mixed badges/titles, got {card_heights:?}"
        );

        // Clicking an assessed game opens its cached report immediately without re-assessing.
        controller
            .session
            .borrow_mut()
            .intent(SessionIntent::Activate(
                "steam-native-2183900-0123456789ab".into(),
            ));
        let steam_row = controller.session.borrow().selected().cloned().unwrap();
        controller.prepare(steam_row);
        until(|| {
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref()
                == Some("workspace")
        });
        assert!(controller.rendered.borrow().is_some());
        let initial_actionable = controller.settings.actionable_count();
        assert!(
            initial_actionable >= 1,
            "expected Space Marine 2 to have actionable recommendations"
        );

        // Ignoring a non-High recommendation ignores immediately, moves it into Ignored (1),
        // and decrements actionable_count.
        let ignore_btn = descendants(&controller.settings.root)
            .into_iter()
            .filter(|w| w.has_css_class("gsa-advice-card") && !w.has_css_class("gsa-high"))
            .find_map(|card| {
                descendants(&card)
                    .into_iter()
                    .find(|w| w.widget_name() == "gsa-advice-card-ignore")
                    .and_then(|w| w.downcast::<gtk::Button>().ok())
            })
            .expect("non-high advice card Ignore button");
        ignore_btn.emit_clicked();
        settle();
        assert_eq!(
            controller.settings.actionable_count(),
            initial_actionable - 1
        );
        let ignored_exp = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "ignored-advice-expander")
            .and_then(|w| w.downcast::<gtk::Expander>().ok())
            .expect("Ignored (1) expander");
        assert_eq!(ignored_exp.label().as_deref(), Some("Ignored (1)"));
        assert!(!ignored_exp.is_expanded());

        // Restoring brings the recommendation back and removes the Ignored expander.
        ignored_exp.set_expanded(true);
        settle();
        let restore_btn = descendants(&ignored_exp)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-ignored-restore")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .expect("Restore button inside Ignored expander");
        restore_btn.emit_clicked();
        settle();
        assert_eq!(controller.settings.actionable_count(), initial_actionable);
        assert!(
            descendants(&controller.settings.root)
                .into_iter()
                .all(|w| w.widget_name() != "ignored-advice-expander"),
            "Ignored expander should disappear once empty"
        );

        // Ignoring all active suggestions on this game drops Library "Needs Changes" count from 1 to 0.
        {
            let session = controller.session.borrow();
            let report = session
                .report("steam-native-2183900-0123456789ab")
                .expect("Space Marine 2 report");
            let mut rules = controller.ignored_rules.borrow_mut();
            for setting in report.suggested_changes() {
                let key = gsa_workspace::ignored_rules::rule_key_for_setting(setting);
                rules.ignore_game("steam-native-2183900-0123456789ab", &key);
            }
        }
        controller.on_ignored_rules_changed();
        settle();
        assert_eq!(controller.settings.actionable_count(), 0);
        assert_eq!(changes_count.text(), "0");

        // Clearing ignored rules restores Library count back to 1.
        controller.ignored_rules.borrow_mut().per_game.clear();
        controller.on_ignored_rules_changed();
        settle();
        assert_eq!(controller.settings.actionable_count(), initial_actionable);
        assert_eq!(changes_count.text(), "1");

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

        // Simulate a game removal while GSA is open: Assess all must refresh discovery first,
        // drop Expedition 33 from the library list, and preserve surviving items & bound cards in place.
        assert!(
            controller
                .session
                .borrow()
                .available("faugus-native-0123456789ab")
        );
        let surviving_keys = [
            "steam-native-2183900-0123456789ab",
            "lutris-native-0123456789ab",
            "heroic-native-0123456789ab",
        ];
        let (before_model_ptrs, before_button_ptrs) =
            controller.library.snapshot_identity_ptrs(&surviving_keys);
        assert_eq!(before_model_ptrs.len(), surviving_keys.len());
        assert_eq!(before_button_ptrs.len(), surviving_keys.len());

        omit_expedition.store(true, Ordering::SeqCst);
        controller.library.assess_all.emit_clicked();
        until(|| {
            controller.batch.borrow().is_none()
                && !controller.session.borrow().busy()
                && controller.library.assess_all.is_sensitive()
        });
        settle();
        assert!(
            !controller
                .session
                .borrow()
                .available("faugus-native-0123456789ab"),
            "removed game must be cleared from session after Assess all discovery refresh"
        );
        assert!(
            !all_labels(&controller.library.root)
                .iter()
                .any(|l| l == "Expedition 33"),
            "removed game must disappear from the library UI after Assess all"
        );
        let (after_model_ptrs, after_button_ptrs) =
            controller.library.snapshot_identity_ptrs(&surviving_keys);
        assert_eq!(
            after_model_ptrs, before_model_ptrs,
            "surviving games must retain identical ListStore object pointers across Assess all"
        );
        assert_eq!(
            after_button_ptrs, before_button_ptrs,
            "surviving game cards must remain bound without flicker/recreation across Assess all"
        );

        controller.remove_source();
        controller.history.finish();
        controller.window.close();
        until(|| !controller.window.is_visible());
        controller.window.destroy();
        settle();
        assert!(controller.service.take().unwrap().finish_idle().is_ok());

        // Second controller with a gated backend to verify mid-batch progress card, compact layout & Stop.
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let gated_service = WorkspaceService::with_backend(BatchBackend {
            gate: Some((entered_tx, release_rx)),
            omit_expedition: Arc::new(AtomicBool::new(false)),
        })
        .unwrap();
        let history2 = history::Service::with_store(Store::testing(
            temp.path().join("data2"),
            temp.path().join("state2"),
        ))
        .unwrap();
        let controller2 = DesktopController::with_test_services(
            &app,
            "Display backend: X11",
            false,
            Some(gated_service),
            Some(history2),
        );
        until(|| {
            controller2.window.is_mapped()
                && !controller2.session.borrow().busy()
                && controller2.library.assess_all.is_sensitive()
        });
        settle();

        controller2.library.assess_all.emit_clicked();
        let mut first_key = None;
        until(|| {
            if let Ok(k) = entered_rx.try_recv() {
                first_key = Some(k);
                true
            } else {
                false
            }
        });
        assert_eq!(first_key.as_deref(), Some("heroic-native-0123456789ab"));
        settle();

        let batch_card = descendants(&controller2.library.root)
            .into_iter()
            .find(|w| w.widget_name() == "library-batch-status")
            .unwrap();
        assert!(batch_card.is_visible());
        assert!(!controller2.library.assess_all.is_sensitive());
        assert!(controller2.library.assess_stop.is_sensitive());

        // Verify compact 390x800 layout fits while batch progress card is visible & narrow LibraryView invariants hold.
        resize_and_settle(&controller2.window, 390, 800);
        assert!(controller2.library.root.width() <= controller2.window.width());
        assert!(controller2.library.split.is_collapsed());
        assert!(
            descendants(&controller2.library.root)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
                .any(|s| s.min_content_height() == 80)
        );

        // Click Stop while first game is in flight: finishes cleanly without queuing game 2.
        controller2.library.assess_stop.emit_clicked();
        settle();
        assert!(!controller2.library.assess_stop.is_sensitive());
        release_tx.send(()).unwrap();
        until(|| controller2.batch.borrow().is_none() && !controller2.session.borrow().busy());
        settle();

        assert!(!batch_card.is_visible());
        assert!(controller2.library.assess_all.is_sensitive());
        assert!(
            controller2
                .session
                .borrow()
                .report("heroic-native-0123456789ab")
                .is_some()
        );
        assert!(
            controller2
                .session
                .borrow()
                .installation("lutris-native-0123456789ab")
                .is_none(),
            "Stopping mid-batch must not start subsequent games"
        );

        controller2.remove_source();
        controller2.history.finish();
        controller2.window.close();
        until(|| !controller2.window.is_visible());
        controller2.window.destroy();
        settle();
        assert!(controller2.service.take().unwrap().finish_idle().is_ok());
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn clicking_scrolled_library_card_preserves_scroll_position() {
    on_gtk_thread(|| {
        let library = LibraryView::new();
        let window = adw::Window::builder()
            .default_width(960)
            .default_height(640)
            .content(&library.root)
            .build();
        window.add_css_class("gsa-workspace");
        window.present();
        settle();

        let mut session = WorkspaceSession::default();
        let token = match session.intent(SessionIntent::Refresh).unwrap() {
            JobRequest::Discover { token } => token,
            _ => unreachable!(),
        };
        let rows: Vec<InstallationView> = (0..40)
            .map(|i| InstallationView {
                key: format!("steam-native-{:07}-{:012x}", 1000 + i, i),
                title: format!("Test Game {:02}", i),
                launcher: "Steam",
                kind: "Native",
                manual_profile: None,
                cover: None,
            })
            .collect();
        session.apply(JobEvent::Discovered {
            token,
            result: Ok(DiscoveryView {
                installations: rows,
                integrations: Vec::new(),
                gaps: Vec::new(),
                excluded_support_tools: 0,
                withheld_installations: 0,
            }),
        });
        library.render(&session);
        settle();

        let grid = descendants(&library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::GridView>().ok())
            .next()
            .expect("library GridView");
        assert!(!grid.property::<bool>("focus-on-click"));
        assert!(!grid.is_single_click_activate());

        let scroller = grid
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_downcast::<gtk::ScrolledWindow>()
            .expect("library ScrolledWindow");
        let vadj = scroller.vadjustment();
        let target_scroll = (vadj.upper() - vadj.page_size()).min(450.0);
        assert!(
            target_scroll > 100.0,
            "expected scrollable library grid, got upper={} page={}",
            vadj.upper(),
            vadj.page_size()
        );
        vadj.set_value(target_scroll);
        settle();

        let remembered_scroll = Rc::new(Cell::new(None::<f64>));
        let activated_key = Rc::new(RefCell::new(None::<String>));
        let rem_c = remembered_scroll.clone();
        let act_c = activated_key.clone();
        library.connect_intent(move |intent| match intent {
            SessionIntent::RememberLibrary(anchor) => rem_c.set(Some(anchor.scroll_y)),
            SessionIntent::Activate(key) => {
                act_c.replace(Some(key));
            }
            _ => {}
        });

        let card_btn = descendants(&grid)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .filter(|b| b.has_css_class("gsa-game-card") && b.is_visible())
            .last()
            .expect("visible scrolled-down card button");
        assert!(!card_btn.property::<bool>("focus-on-click"));

        card_btn.emit_clicked();
        settle();

        assert!(activated_key.borrow().is_some());
        assert!(
            remembered_scroll.get().unwrap_or(0.0) > 100.0,
            "scroll position must not reset to top before activation (got {:?})",
            remembered_scroll.get()
        );
        assert!(
            vadj.value() > 100.0,
            "vadjustment must stay scrolled after clicking card (got {})",
            vadj.value()
        );

        window.close();
        settle();
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn cover_slot_rapid_rebind_to_same_key_drops_stale_decode() {
    on_gtk_thread(|| {
        use crate::desktop::library_view::covers::{CoverCache, CoverSlot};
        use gtk::gdk_pixbuf::{Colorspace, Pixbuf};

        let tmp = tempfile::tempdir().unwrap();
        let cover_dir = tmp.path().join("appcache/librarycache/730");
        std::fs::create_dir_all(&cover_dir).unwrap();
        let portrait = Pixbuf::new(Colorspace::Rgb, false, 8, 600, 900).unwrap();
        portrait.fill(0x224466ff);
        let jpg_bytes = portrait.save_to_bufferv("jpeg", &[]).unwrap();
        std::fs::write(cover_dir.join("library_600x900.jpg"), &jpg_bytes).unwrap();

        let game_record = crate::collection::Game {
            key: "steam-native-730-0123456789ab".into(),
            title: "Counter-Strike 2".into(),
            instance: Instance {
                id: "steam-native".into(),
                launcher: Launcher::Steam,
                installation: InstallationKind::Native,
                policy: IntegrationPolicy::Enabled,
                detected: true,
                format: "steam-vdf".into(),
            },
            installation: tmp.path().to_path_buf(),
            launcher_root: tmp.path().to_path_buf(),
            config_root: tmp.path().to_path_buf(),
            index: tmp.path().to_path_buf(),
            local_id: "730".into(),
            executable: None,
            build: None,
            support_tool: false,
            library_index: None,
        };
        let cover_src = crate::collection::artwork::CoverSource::for_game(&game_record)
            .expect("valid Steam cover source");

        let game_with_cover = InstallationView {
            key: "steam-native-730-0123456789ab".into(),
            title: "Counter-Strike 2".into(),
            launcher: "Steam",
            kind: "Native",
            manual_profile: None,
            cover: Some(cover_src),
        };
        let game_without_cover = InstallationView {
            key: "steam-native-730-0123456789ab".into(),
            title: "Counter-Strike 2".into(),
            launcher: "Steam",
            kind: "Native",
            manual_profile: None,
            cover: None,
        };

        let slot = CoverSlot::new();
        let window = adw::Window::builder()
            .default_width(240)
            .default_height(340)
            .content(&slot.box_)
            .build();
        window.present();
        until(|| window.is_mapped());
        settle();

        let picture = descendants(&slot.box_)
            .into_iter()
            .find_map(|w| w.downcast::<gtk::Picture>().ok())
            .expect("CoverSlot gtk::Picture");
        let monogram = descendants(&slot.box_)
            .into_iter()
            .find_map(|w| w.downcast::<gtk::Label>().ok())
            .filter(|l| l.has_css_class("gsa-cover-monogram"))
            .expect("CoverSlot monogram gtk::Label");

        // 1. Bind to key A (async decode), unbind() (invalidates RequestGate), and rebind to
        //    same key A with no cover before the first async decode applies -> stale token
        //    update must be dropped cleanly even though bound_key is still key A.
        let cache = Rc::new(RefCell::new(CoverCache::default()));
        slot.bind(&game_with_cover, &cache);
        slot.unbind();
        slot.bind(&game_without_cover, &cache);
        settle();
        assert!(
            picture.paintable().is_none(),
            "stale decode must not apply texture after unbind + rebind to key A"
        );
        assert!(!picture.is_visible());
        assert!(monogram.is_visible());

        // 2. Bind to key A (uncached), unbind(), and rebind to key A (with cover) before the
        //    first decode applies -> second token applies cleanly once decoded.
        let fresh_cache = Rc::new(RefCell::new(CoverCache::default()));
        slot.bind(&game_with_cover, &fresh_cache);
        slot.unbind();
        slot.bind(&game_with_cover, &fresh_cache);
        until(|| picture.is_visible() && picture.paintable().is_some());
        settle();
        assert!(picture.is_visible());
        assert!(picture.paintable().is_some());
        assert!(!monogram.is_visible());
        assert_eq!(fresh_cache.borrow().len(), 1);

        window.close();
        settle();
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn library_view_modes_switch_cleanly_between_grid_compact_and_list_with_banners() {
    use crate::desktop::library_view::LibraryViewMode;

    on_gtk_thread(|| {
        let library = LibraryView::new();
        let window = adw::Window::builder()
            .default_width(1280)
            .default_height(800)
            .content(&library.root)
            .build();
        window.add_css_class("gsa-workspace");

        let mut session = WorkspaceSession::default();
        let JobRequest::Discover { token } = session.intent(SessionIntent::Refresh).unwrap() else {
            panic!("expected Discover");
        };
        let installations: Vec<InstallationView> = (0..10)
            .map(|i| InstallationView {
                key: format!("steam-native-218390{i}-0123456789ab"),
                title: format!("Warhammer 40,000: Game {i}"),
                launcher: if i % 2 == 0 { "Steam" } else { "Lutris" },
                kind: "Native",
                manual_profile: None,
                cover: None,
            })
            .collect();
        let mut badges = std::collections::BTreeMap::new();
        for inst in &installations {
            badges.insert(
                inst.key.clone(),
                crate::desktop::library_view::GameProfileBadges {
                    has_profile: true,
                    has_gamescope: true,
                },
            );
        }
        assert!(session.apply(JobEvent::Discovered {
            token,
            result: Ok(DiscoveryView {
                installations,
                gaps: vec![],
                integrations: vec![],
                excluded_support_tools: 0,
                withheld_installations: 0,
            }),
        }));
        library.set_profile_badges(badges);
        library.render(&session);

        let activated: Rc<RefCell<Vec<String>>> = Rc::default();
        let activated_cb = activated.clone();
        library.connect_intent(move |intent| {
            if let SessionIntent::Activate(key) = intent {
                activated_cb.borrow_mut().push(key);
            }
        });
        let mode_events: Rc<RefCell<Vec<LibraryViewMode>>> = Rc::default();
        let mode_cb = mode_events.clone();
        library.connect_view_mode_changed(move |mode| {
            mode_cb.borrow_mut().push(mode);
        });

        window.present();
        until(|| window.is_mapped());
        settle();

        assert_eq!(library.view_mode(), LibraryViewMode::Grid);
        let grid_card = descendants(&library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.has_css_class("gsa-game-card") && !b.has_css_class("gsa-game-card-compact"))
            .expect("Grid card button");
        let grid_w = grid_card.width();
        let grid_h = grid_card.height();

        // Click Compact button
        let compact_btn = descendants(&library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ToggleButton>().ok())
            .find(|b| b.widget_name() == "library-view-compact")
            .expect("Compact view button");
        compact_btn.set_active(true);
        settle();
        assert_eq!(library.view_mode(), LibraryViewMode::Compact);
        assert_eq!(*mode_events.borrow(), vec![LibraryViewMode::Compact]);
        let compact_card = descendants(&library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.has_css_class("gsa-game-card-compact"))
            .expect("Compact mode should render compact game cards");
        let compact_w = compact_card.width();
        let compact_h = compact_card.height();
        assert!(
            compact_w > 0 && grid_w > 0 && compact_w * 4 <= grid_w * 3,
            "Compact cards ({compact_w}x{compact_h}) must be noticeably narrower than Grid cards ({grid_w}x{grid_h}) even with gsa-run + Gamescope tags"
        );
        assert!(
            compact_h > 0 && grid_h > 0 && compact_h * 4 <= grid_h * 3,
            "Compact cards ({compact_w}x{compact_h}) must be noticeably shorter than Grid cards ({grid_w}x{grid_h})"
        );

        // Click List button
        let list_btn = descendants(&library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ToggleButton>().ok())
            .find(|b| b.widget_name() == "library-view-list")
            .expect("List view button");
        list_btn.set_active(true);
        settle();
        assert_eq!(library.view_mode(), LibraryViewMode::List);
        assert_eq!(
            *mode_events.borrow(),
            vec![LibraryViewMode::Compact, LibraryViewMode::List]
        );
        assert!(
            descendants(&library.root)
                .into_iter()
                .any(|w| w.has_css_class("gsa-list-banner")),
            "List mode should render mini landscape banner slots"
        );
        // Click a List row to verify activation still passes the exact game key
        let row_btn = descendants(&library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.has_css_class("gsa-game-row"))
            .expect("List view row button");
        row_btn.emit_clicked();
        settle();
        assert_eq!(
            activated.borrow().len(),
            1,
            "clicking a List view row must emit SessionIntent::Activate"
        );

        // Switch back to Grid programmatically (no duplicate callback fired)
        library.set_view_mode(LibraryViewMode::Grid);
        settle();
        assert_eq!(library.view_mode(), LibraryViewMode::Grid);
        assert_eq!(mode_events.borrow().len(), 2);

        window.close();
        settle();
    });
}
