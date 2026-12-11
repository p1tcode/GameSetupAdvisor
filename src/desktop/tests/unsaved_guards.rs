use super::*;

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn unsaved_staged_tweaks_prompt_before_back_escape_and_window_close() {
    on_gtk_thread(|| {
        struct StaticBackend;
        impl Backend for StaticBackend {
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

        let temp = tempfile::tempdir().unwrap();
        let history = history::Service::with_store(Store::testing(
            temp.path().join("data"),
            temp.path().join("state"),
        ))
        .unwrap();
        let service = WorkspaceService::with_backend(StaticBackend).unwrap();
        let app = adw::Application::builder()
            .application_id("io.github.p1tcode.GameSetupAdvisor.UnsavedGuardTest")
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

        // Open Space Marine 2 workspace and run assessment so Tweaks catalog is live.
        let steam_card = descendants(&controller.library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| {
                b.has_css_class("gsa-game-card")
                    && all_labels(b).iter().any(|t| t == "Space Marine 2")
            })
            .expect("Steam game card");
        steam_card.emit_clicked();
        until(|| {
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref()
                == Some("workspace")
        });
        controller.assess.emit_clicked();
        until(|| !controller.session.borrow().busy() && controller.rendered.borrow().is_some());
        settle();

        // Stage a tweak edit in memory -> pending bar becomes visible & has_unsaved_edits() == true.
        assert!(!controller.settings.has_unsaved_edits());
        let tweaks_tab = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-tab-tweaks")
            .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
            .expect("Tweaks tab");
        tweaks_tab.set_active(true);
        settle();
        let active_sw = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-profile-active-switch")
            .and_then(|w| w.downcast::<gtk::Switch>().ok())
            .expect("Profile active switch");
        active_sw.set_active(!active_sw.is_active());
        settle();
        assert!(controller.settings.has_unsaved_edits());

        // 1. Clicking Back prompts before discarding; choosing Keep editing stays on workspace.
        controller.back.emit_clicked();
        let discard_dlg = controller
            .discard_dialog
            .borrow()
            .as_ref()
            .expect("Back must present discard confirmation")
            .clone();
        until(|| discard_dlg.is_mapped());
        assert_eq!(
            discard_dlg.heading().as_deref(),
            Some("Discard unsaved changes?")
        );
        button_by_label(&discard_dlg, "Keep editing").emit_clicked();
        until(|| controller.discard_dialog.borrow().is_none());
        settle();
        assert_eq!(
            controller
                .nav
                .visible_page()
                .and_then(|p| p.tag())
                .as_deref(),
            Some("workspace")
        );
        assert!(controller.settings.has_unsaved_edits());

        // 2. Escape / request_pop_page prompts; choosing Discard & Leave clears staged edits & pops.
        controller.request_pop_page();
        let discard_dlg2 = controller
            .discard_dialog
            .borrow()
            .as_ref()
            .expect("Escape/pop must present discard confirmation")
            .clone();
        until(|| discard_dlg2.is_mapped());
        button_by_label(&discard_dlg2, "Discard & Leave").emit_clicked();
        until(|| {
            controller.discard_dialog.borrow().is_none()
                && controller
                    .nav
                    .visible_page()
                    .and_then(|p| p.tag())
                    .as_deref()
                    == Some("library")
        });
        settle();
        assert!(!controller.settings.has_unsaved_edits());

        // 3. Re-enter workspace, stage an edit, and test Window Close guard.
        let steam_card = descendants(&controller.library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| {
                b.has_css_class("gsa-game-card")
                    && all_labels(b).iter().any(|t| t == "Space Marine 2")
            })
            .expect("Steam game card");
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

        let tweaks_tab = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-tab-tweaks")
            .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
            .expect("Tweaks tab");
        tweaks_tab.set_active(true);
        settle();
        let active_sw = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-profile-active-switch")
            .and_then(|w| w.downcast::<gtk::Switch>().ok())
            .expect("Profile active switch");
        active_sw.set_active(!active_sw.is_active());
        settle();
        assert!(controller.settings.has_unsaved_edits());

        assert_eq!(controller.request_close(), glib::Propagation::Stop);
        let quit_dlg = controller
            .quit_dialog
            .borrow()
            .as_ref()
            .expect("Window close must prompt when edits are unsaved")
            .clone();
        until(|| quit_dlg.is_mapped());
        button_by_label(&quit_dlg, "Keep editing").emit_clicked();
        until(|| controller.quit_dialog.borrow().is_none());
        settle();
        assert!(controller.window.is_visible());
        assert!(controller.settings.has_unsaved_edits());

        assert_eq!(controller.request_close(), glib::Propagation::Stop);
        let quit_dlg2 = controller
            .quit_dialog
            .borrow()
            .as_ref()
            .expect("Window close must prompt again")
            .clone();
        until(|| quit_dlg2.is_mapped());
        button_by_label(&quit_dlg2, "Discard & Quit").emit_clicked();
        until(|| !controller.window.is_visible());

        controller.remove_source();
        controller.history.finish();
        assert!(controller.service.take().unwrap().finish_idle().is_ok());
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn mod_restore_card_renders_when_conflicts_cleared_and_displays_all_anticheat_labels() {
    on_gtk_thread(|| {
        // 1. All AntiCheatHint variants render human-readable labels in gsa-mod-hygiene-card.
        let mut capture = rich_steam_report();
        capture.mod_hygiene = Some(crate::collection::ModHygieneReport {
            conflict_detected: true,
            anti_cheat_engines: vec![
                AntiCheatHint::EasyAntiCheat,
                AntiCheatHint::BattlEye,
                AntiCheatHint::GameGuard,
                AntiCheatHint::Ace,
                AntiCheatHint::Vac,
                AntiCheatHint::DenuvoAntiCheat,
            ],
            artifacts: vec![crate::collection::ModArtifact {
                kind: crate::collection::ModArtifactKind::ProxyDll,
                relative_path: "dxgi.dll".into(),
                is_directory: false,
            }],
        });
        let report_with_conflict = ReportView::project(capture.clone(), AttemptToken(901)).unwrap();

        let settings = crate::desktop::settings_view::SettingsView::new();
        settings.render_with_recheck_and_inventory(
            &report_with_conflict,
            |_| {},
            None,
            Some(Rc::new(|| {})),
            None,
            None,
            None,
            None,
        );
        let hygiene_card = descendants(&settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-mod-hygiene-card")
            .expect("gsa-mod-hygiene-card");
        let hygiene_text = all_labels(&hygiene_card).join("\n");
        for label in [
            "Easy Anti-Cheat",
            "BattlEye",
            "nProtect GameGuard",
            "Anti-Cheat Expert (ACE)",
            "Valve Anti-Cheat (VAC)",
            "Denuvo Anti-Cheat",
        ] {
            assert!(
                hygiene_text.contains(label),
                "Missing {label} in {hygiene_text}"
            );
        }

        // 2. After all conflicts are quarantined/disabled and mod_hygiene is None,
        //    the Restore card still renders with a guarded "Restore mods…" button.
        capture.mod_hygiene = None;
        let clean_report = ReportView::project(capture, AttemptToken(902)).unwrap();

        let overlay = adw::ToastOverlay::new();
        overlay.set_child(Some(&settings.root));
        let window = adw::Window::builder()
            .default_width(1100)
            .default_height(800)
            .content(&overlay)
            .build();
        window.add_css_class("gsa-workspace");
        window.present();
        until(|| window.is_mapped());
        settle();

        let calls = Rc::new(RefCell::new(Vec::new()));
        let calls_cb = calls.clone();
        let reassessed = Rc::new(Cell::new(false));
        let reassessed_cb = reassessed.clone();
        let inv = crate::remediation::RemediationInventory {
            quarantined_files: vec!["Binaries/Win64/dxgi.dll".into()],
            disabled_files: vec!["Binaries/Win64/ReShade.ini.disabled".into()],
        };
        settings.render_with_recheck_and_inventory(
            &clean_report,
            |_| {},
            None,
            Some(Rc::new(move || reassessed_cb.set(true))),
            None,
            None,
            Some(Rc::new(move |action, files| {
                calls_cb.borrow_mut().push((action, files));
                Ok(crate::remediation::RemediationOutcome {
                    action,
                    dry_run: false,
                    processed: vec![crate::remediation::RemediatedFile {
                        relative_path: ".gsa-quarantine/Binaries/Win64/dxgi.dll".into(),
                        destination_path: Some("Binaries/Win64/dxgi.dll".into()),
                        sha256: None,
                        is_directory: false,
                    }],
                    skipped: vec![],
                })
            })),
            Some(inv),
        );
        settle();

        let restore_card = descendants(&settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-mod-restore-card")
            .expect("gsa-mod-restore-card must render when quarantined/disabled mods exist");
        let card_text = all_labels(&restore_card).join("\n");
        assert!(card_text.contains("Binaries/Win64/dxgi.dll (quarantined)"));
        assert!(card_text.contains("Binaries/Win64/ReShade.ini.disabled"));

        let restore_btn = descendants(&restore_card)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-mod-restore-btn")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .expect("gsa-mod-restore-btn");
        restore_btn.emit_clicked();
        until(|| {
            gtk::Window::list_toplevels()
                .into_iter()
                .chain(std::iter::once(window.clone().upcast::<gtk::Widget>()))
                .any(|w| {
                    descendants(&w)
                        .into_iter()
                        .filter_map(|c| c.downcast::<adw::AlertDialog>().ok())
                        .any(|d| {
                            d.is_mapped()
                                && d.heading().as_deref()
                                    == Some("Restore quarantined or disabled mods?")
                        })
                })
        });
        let alert = descendants(&window)
            .into_iter()
            .filter_map(|w| w.downcast::<adw::AlertDialog>().ok())
            .find(|d| d.heading().as_deref() == Some("Restore quarantined or disabled mods?"))
            .expect("Restore confirmation AlertDialog");
        button_by_label(&alert, "Restore").emit_clicked();
        until(|| !calls.borrow().is_empty() && reassessed.get());
        settle();

        assert_eq!(
            calls.borrow().as_slice(),
            &[(crate::remediation::RemediationAction::Restore, Vec::new())]
        );
        assert!(
            all_labels(&overlay)
                .iter()
                .any(|t| t.contains("Restored 1 file(s)"))
        );

        window.close();
        settle();
    });
}
