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
        controller.settings.switch_tab("tweaks");
        settle();
        let ntsync_sw = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-ctrl-PROTON_USE_NTSYNC")
            .and_then(|w| w.downcast::<gtk::Switch>().ok())
            .expect("PROTON_USE_NTSYNC switch");
        ntsync_sw.activate();
        settle();
        assert!(controller.settings.has_unsaved_edits());

        // 1. Clicking Back prompts before discarding; choosing Keep editing stays on workspace.
        controller.back.emit_clicked();
        let discard_dlg = controller
            .discard_dialog()
            .expect("Back must present discard confirmation");
        until(|| discard_dlg.is_mapped());
        settle();
        assert_eq!(
            discard_dlg.heading().as_deref(),
            Some("Discard unsaved changes?")
        );
        button_by_label(&discard_dlg, "Keep editing").emit_clicked();
        until(|| controller.discard_dialog().is_none());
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
            .discard_dialog()
            .expect("Escape/pop must present discard confirmation");
        until(|| discard_dlg2.is_mapped());
        settle();
        button_by_label(&discard_dlg2, "Discard & Leave").emit_clicked();
        until(|| {
            controller.discard_dialog().is_none()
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

        controller.settings.switch_tab("tweaks");
        settle();
        let ntsync_sw = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-ctrl-PROTON_USE_NTSYNC")
            .and_then(|w| w.downcast::<gtk::Switch>().ok())
            .expect("PROTON_USE_NTSYNC switch");
        ntsync_sw.activate();
        settle();
        assert!(controller.settings.has_unsaved_edits());

        assert_eq!(controller.request_close(), glib::Propagation::Stop);
        let quit_dlg = controller
            .quit_dialog()
            .expect("Window close must prompt when edits are unsaved");
        until(|| quit_dlg.is_mapped());
        settle();
        button_by_label(&quit_dlg, "Keep editing").emit_clicked();
        until(|| controller.quit_dialog().is_none());
        settle();
        assert!(controller.window.is_visible());
        assert!(controller.settings.has_unsaved_edits());

        assert_eq!(controller.request_close(), glib::Propagation::Stop);
        let quit_dlg2 = controller
            .quit_dialog()
            .expect("Window close must prompt again");
        until(|| quit_dlg2.is_mapped());
        settle();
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
        capture.inspection.mod_hygiene = Some(gsa_collect::collection::ModHygieneReport {
            conflict_detected: true,
            anti_cheat_engines: vec![
                AntiCheatHint::EasyAntiCheat,
                AntiCheatHint::BattlEye,
                AntiCheatHint::GameGuard,
                AntiCheatHint::Ace,
                AntiCheatHint::Vac,
                AntiCheatHint::DenuvoAntiCheat,
            ],
            artifacts: vec![gsa_collect::collection::ModArtifact {
                kind: gsa_collect::collection::ModArtifactKind::ProxyDll,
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
            Some(Rc::new(|_action, _files, _on_done| {})),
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
            "Quarantine",
            "Recommended",
            "Disable in place",
            "Neither option deletes files",
        ] {
            assert!(
                hygiene_text.contains(label),
                "Missing {label} in {hygiene_text}"
            );
        }
        let quarantine_btn = descendants(&hygiene_card)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-mod-quarantine-btn")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .expect("gsa-mod-quarantine-btn");
        assert_eq!(
            quarantine_btn.label().as_deref(),
            Some("Quarantine (Recommended)…")
        );
        assert!(quarantine_btn.has_css_class("suggested-action"));
        assert!(!quarantine_btn.has_css_class("destructive-action"));
        let disable_btn = descendants(&hygiene_card)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-mod-disable-btn")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .expect("gsa-mod-disable-btn");
        assert_eq!(disable_btn.label().as_deref(), Some("Disable in place…"));
        assert!(hygiene_card.has_css_class("gsa-mod-conflict"));
        assert!(
            descendants(&hygiene_card)
                .into_iter()
                .any(|w| w.widget_name() == "gsa-mod-hygiene-details"),
            "Anti-Cheat Mod Conflict card should expose Details button directly"
        );
        assert!(
            descendants(&hygiene_card)
                .into_iter()
                .any(|w| w.widget_name() == "gsa-mod-hygiene-ignore"),
            "Anti-Cheat Mod Conflict card should expose Ignore button directly"
        );
        // Must NOT render a duplicate generic advice card for the same mod_hygiene conflict.
        assert!(
            !all_labels(&settings.root)
                .iter()
                .any(|l| l == "Remove or quarantine conflicting mod/proxy files"),
            "Anti-Cheat Mod Conflict must not be duplicated in Recommended Changes"
        );

        // 2. After all conflicts are quarantined/disabled and mod_hygiene is None,
        //    the Restore card still renders with a guarded "Restore mods…" button.
        capture.inspection.mod_hygiene = None;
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
        let inv = gsa_actions::remediation::RemediationInventory {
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
            Some(Rc::new(move |action, files, on_done| {
                calls_cb.borrow_mut().push((action, files));
                on_done(Ok(gsa_actions::remediation::RemediationOutcome {
                    action,
                    dry_run: false,
                    processed: vec![gsa_actions::remediation::RemediatedFile {
                        relative_path: ".gsa-quarantine/Binaries/Win64/dxgi.dll".into(),
                        destination_path: Some("Binaries/Win64/dxgi.dll".into()),
                        sha256: None,
                        is_directory: false,
                    }],
                    skipped: vec![],
                }));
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
        settle();
        button_by_label(&alert, "Restore").emit_clicked();
        until(|| !calls.borrow().is_empty() && reassessed.get());
        settle();

        assert_eq!(
            calls.borrow().as_slice(),
            &[(
                gsa_actions::remediation::RemediationAction::Restore,
                Vec::new()
            )]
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

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn ignored_rules_preserve_staged_tweaks_on_workspace_and_global_profile() {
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
            .application_id("io.github.p1tcode.GameSetupAdvisor.IgnorePreservesDraftTest")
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

        // Enter Space Marine 2 workspace and run assessment.
        let steam_card = descendants(&controller.library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| {
                b.has_css_class("gsa-game-card")
                    && all_labels(b).iter().any(|t| t == "Space Marine 2")
            })
            .expect("Steam game card");
        steam_card.emit_clicked();
        until(|| controller.visible_page_tag().as_deref() == Some("workspace"));
        controller.assess.emit_clicked();
        until(|| !controller.session.borrow().busy() && controller.rendered.borrow().is_some());
        settle();

        // Stage a tweak in Tweaks tab.
        controller.settings.switch_tab("tweaks");
        settle();
        let ntsync_sw = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-ctrl-PROTON_USE_NTSYNC")
            .and_then(|w| w.downcast::<gtk::Switch>().ok())
            .expect("PROTON_USE_NTSYNC switch");
        ntsync_sw.activate();
        settle();
        let initial_draft = controller
            .settings
            .staged_draft_snapshot()
            .expect("staged draft after toggling NTSYNC");
        assert!(controller.settings.has_unsaved_edits());

        // Switch to Advice and ignore a recommendation.
        controller.settings.switch_tab("advice");
        settle();
        let ignore_btn = descendants(&controller.settings.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.widget_name() == "gsa-advice-card-ignore")
            .expect("gsa-advice-card-ignore button");
        ignore_btn.emit_clicked();
        settle();
        if let Some(alert) = descendants(&controller.window)
            .into_iter()
            .filter_map(|w| w.downcast::<adw::AlertDialog>().ok())
            .find(|d| d.is_mapped())
        {
            button_by_label(&alert, "Ignore anyway").emit_clicked();
            until(|| !alert.is_mapped());
            settle();
        }

        // Staged draft must survive ignoring a rule!
        assert!(controller.settings.has_unsaved_edits());
        assert_eq!(
            controller.settings.staged_draft_snapshot().as_ref(),
            Some(&initial_draft)
        );

        // Restore the ignored rule -> staged draft must STILL survive!
        let ignored_exp = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "ignored-advice-expander")
            .and_then(|w| w.downcast::<gtk::Expander>().ok())
            .expect("ignored-advice-expander");
        ignored_exp.set_expanded(true);
        settle();
        let restore_btn = descendants(&ignored_exp)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.widget_name() == "gsa-ignored-restore")
            .expect("gsa-ignored-restore button");
        restore_btn.emit_clicked();
        settle();
        assert!(controller.settings.has_unsaved_edits());
        assert_eq!(
            controller.settings.staged_draft_snapshot().as_ref(),
            Some(&initial_draft)
        );

        // Re-assessing the same game via Ctrl+R / F5 must preserve staged edits.
        let before_token = controller.rendered.borrow().as_ref().and_then(|(_, t)| *t);
        controller.shortcut_refresh_or_assess();
        until(|| {
            controller.session.borrow().active().is_none()
                && controller.rendered.borrow().as_ref().and_then(|(_, t)| *t) != before_token
        });
        settle();
        assert!(controller.settings.has_unsaved_edits());
        assert_eq!(
            controller.settings.staged_draft_snapshot().as_ref(),
            Some(&initial_draft)
        );

        // Modal dialogs block application-level shortcuts (e.g. Preferences / Shortcuts stacking).
        controller.show_shortcuts();
        until(|| {
            controller.has_modal_dialog()
                && controller
                    .shortcuts_dialog
                    .borrow()
                    .as_ref()
                    .is_some_and(|d| d.is_mapped())
        });
        settle();
        controller.show_preferences();
        settle();
        assert!(controller.prefs_dialog.borrow().is_none());
        let dlg = controller.shortcuts_dialog.borrow().clone();
        if let Some(dlg) = dlg {
            dlg.close();
        }
        until(|| !controller.has_modal_dialog() && controller.shortcuts_dialog.borrow().is_none());

        // Discard workspace edits, open Global Profile, stage a tweak, ignore a global rec -> draft survives!
        controller.settings.discard_unsaved_edits();
        settle();
        controller
            .open_global_profile(crate::desktop::global_profile_view::GlobalProfileTab::Tweaks);
        until(|| controller.visible_page_tag().as_deref() == Some("global-profile"));
        settle();
        let gp_ntsync = descendants(&controller.global_profile.tweaks.root)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-ctrl-PROTON_USE_NTSYNC")
            .and_then(|w| w.downcast::<gtk::Switch>().ok())
            .expect("global PROTON_USE_NTSYNC switch");
        gp_ntsync.activate();
        settle();
        let gp_draft = controller.global_profile.tweaks.draft_snapshot();
        assert!(!gp_draft.is_empty());

        if let Some(gp_ignore) = descendants(&controller.global_profile.page)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| b.widget_name() == "global-rec-ignore")
        {
            gp_ignore.emit_clicked();
            settle();
            assert_eq!(controller.global_profile.tweaks.draft_snapshot(), gp_draft);
        }

        // Ctrl+R / F5 on Global Profile refreshes from disk without discarding staged edits.
        controller.shortcut_refresh_or_assess();
        settle();
        assert_eq!(controller.global_profile.tweaks.draft_snapshot(), gp_draft);

        crate::desktop::settings_view::discard_pending_bar(
            &controller.global_profile.tweaks.pending_bar,
        );
        settle();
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
fn close_and_discard_guards_do_not_stack_and_preserve_state_across_cancel() {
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
            .application_id("io.github.p1tcode.GameSetupAdvisor.CloseDiscardGuardStackTest")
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

        let steam_card = descendants(&controller.library.root)
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .find(|b| {
                b.has_css_class("gsa-game-card")
                    && all_labels(b).iter().any(|t| t == "Space Marine 2")
            })
            .expect("Steam game card");
        steam_card.emit_clicked();
        until(|| controller.visible_page_tag().as_deref() == Some("workspace"));
        controller.assess.emit_clicked();
        until(|| !controller.session.borrow().busy() && controller.rendered.borrow().is_some());
        settle();

        controller.settings.switch_tab("tweaks");
        settle();
        let ntsync_sw = descendants(&controller.settings.root)
            .into_iter()
            .find(|w| w.widget_name() == "gsa-ctrl-PROTON_USE_NTSYNC")
            .and_then(|w| w.downcast::<gtk::Switch>().ok())
            .expect("PROTON_USE_NTSYNC switch");
        ntsync_sw.activate();
        settle();
        assert!(controller.settings.has_unsaved_edits());
        let staged_before = controller
            .settings
            .staged_draft_snapshot()
            .expect("staged draft");

        // 1. Open discard_dialog via Back -> wait mapped + settle per libadwaita 1.5 rules.
        controller.back.emit_clicked();
        let discard_dlg = controller
            .discard_dialog()
            .expect("Back must open discard_dialog");
        until(|| discard_dlg.is_mapped());
        settle();

        // While discard_dialog is mapped, trigger request_close() and another request_pop_page():
        // CloseGuardState must block stacking (quit_dialog stays None, discard_dialog unchanged).
        assert_eq!(controller.request_close(), glib::Propagation::Stop);
        assert!(controller.quit_dialog().is_none());
        assert_eq!(controller.discard_dialog().as_ref(), Some(&discard_dlg));
        controller.request_pop_page();
        assert!(controller.quit_dialog().is_none());
        assert_eq!(controller.discard_dialog().as_ref(), Some(&discard_dlg));

        // Dismiss discard_dialog via "Keep editing" and wait for full unmap before next dialog.
        button_by_label(&discard_dlg, "Keep editing").emit_clicked();
        until(|| !discard_dlg.is_mapped() && controller.discard_dialog().is_none());
        settle();
        assert!(controller.window.is_visible());
        assert_eq!(controller.visible_page_tag().as_deref(), Some("workspace"));
        assert!(controller.settings.has_unsaved_edits());
        assert_eq!(
            controller.settings.staged_draft_snapshot().as_ref(),
            Some(&staged_before)
        );

        // 2. Subsequent request_close() opens quit_dialog; while quit_dialog is mapped,
        //    Back/request_pop_page() cannot stack discard_dialog on top.
        assert_eq!(controller.request_close(), glib::Propagation::Stop);
        let quit_dlg = controller
            .quit_dialog()
            .expect("request_close must open quit_dialog after discard_dialog closed");
        until(|| quit_dlg.is_mapped());
        settle();
        controller.back.emit_clicked();
        assert!(controller.discard_dialog().is_none());
        assert_eq!(controller.quit_dialog().as_ref(), Some(&quit_dlg));

        // Dismiss quit_dialog via "Keep editing" -> state and staged edits remain intact.
        button_by_label(&quit_dlg, "Keep editing").emit_clicked();
        until(|| !quit_dlg.is_mapped() && controller.quit_dialog().is_none());
        settle();
        assert!(controller.window.is_visible());
        assert!(controller.settings.has_unsaved_edits());
        assert_eq!(
            controller.settings.staged_draft_snapshot().as_ref(),
            Some(&staged_before)
        );

        // 3. Second request_close() -> "Discard & Quit" closes cleanly.
        assert_eq!(controller.request_close(), glib::Propagation::Stop);
        let quit_dlg2 = controller
            .quit_dialog()
            .expect("second request_close must open quit_dialog");
        until(|| quit_dlg2.is_mapped());
        settle();
        button_by_label(&quit_dlg2, "Discard & Quit").emit_clicked();
        until(|| !controller.window.is_visible());

        controller.remove_source();
        controller.history.finish();
        assert!(controller.service.take().unwrap().finish_idle().is_ok());
    });
}
