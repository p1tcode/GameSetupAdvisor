use super::*;
use crate::{
    desktop::tests::{
        all_labels, button_by_label, capture_scene_variants, descendants, on_gtk_thread,
        read_clipboard_text, screenshot, settle, until,
    },
    snapshots::Store,
    workspace::history::tests::pair,
};
use std::time::{Instant, UNIX_EPOCH};

fn returned(view: &Rc<HistoryView>) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while view.busy() {
        view.poll();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    settle();
}
fn observe_library(view: &Rc<HistoryView>) -> Rc<RefCell<history::LibraryResults>> {
    let results = Rc::new(RefCell::new(history::LibraryResults::new()));
    let output = results.clone();
    view.connect_library(move |update| {
        output.replace(update.unwrap());
    });
    view.refresh_library();
    await_library(view);
    results
}
fn await_library(view: &HistoryView) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while view.library_reading.get() {
        glib::MainContext::default().iteration(false);
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
}
fn widgets(root: &impl IsA<gtk::Widget>) -> Vec<gtk::Widget> {
    descendants(root)
}
fn text(root: &impl IsA<gtk::Widget>) -> String {
    all_labels(root).join("\n")
}
fn button(root: &impl IsA<gtk::Widget>, name: &str) -> gtk::Button {
    widgets(root)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.label().as_deref() == Some(name))
        .unwrap()
}
fn attempt(snapshot: &crate::snapshots::Snapshot, token: u64) -> Arc<AttemptRecord> {
    let report = Arc::new(
        ReportView::project(snapshot.capture.report.clone(), AttemptToken(token)).unwrap(),
    );
    Arc::new(AttemptRecord {
        token: report.token,
        number: token,
        owner_key: report.installation.key.clone(),
        installation: report.installation.clone(),
        started_wall: UNIX_EPOCH + Duration::from_millis(snapshot.capture.started_unix_ms),
        started_monotonic: Instant::now(),
        stage: None,
        duration: Some(Duration::from_millis(
            snapshot.capture.finished_unix_ms - snapshot.capture.started_unix_ms,
        )),
        elapsed: "00:01".into(),
        outcome: Some(AttemptOutcome::Returned(report)),
    })
}

pub(in crate::desktop) fn save_reopen_compare_and_failure_stay_local() {
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    let state = temp.path().join("state");
    let window = adw::Window::builder()
        .default_width(1080)
        .default_height(850)
        .build();
    window.add_css_class("gsa-workspace");
    let view = HistoryView::with_service(
        &window,
        Some(history::Service::with_store(Store::testing(data.clone(), state.clone())).unwrap()),
    );
    let page = column();
    page.append(&view.root);
    window.set_content(Some(&page));
    let (before, after) = pair();
    let a = attempt(&before, 1);
    let b = attempt(&after, 2);
    let badges = observe_library(&view);
    assert!(badges.borrow().is_empty());
    view.set_context(a.installation.clone(), Some(a.clone()));
    window.present();
    settle();
    assert!(
        !data.exists(),
        "Opening a game never creates a saved assessment"
    );
    view.open.emit_clicked();
    returned(&view);
    assert!(text(&view.content).contains("No saved assessments yet"));
    assert!(!data.exists(), "Empty history is read-only");
    view.dialog.close();
    settle();
    view.set_collection_busy(true);
    assert!(!view.save.is_sensitive() && !view.open.is_sensitive());
    view.save_current();
    assert!(!view.busy());
    view.set_collection_busy(false);
    view.save.emit_clicked();
    assert!(view.busy());
    assert!(!view.save.is_sensitive() && !view.open.is_sensitive());
    returned(&view);
    assert_eq!(view.save.label().as_deref(), Some("Assessment saved"));
    await_library(&view);
    assert_eq!(
        badges.borrow()[&a.owner_key].captured_ms,
        before.capture.finished_unix_ms
    );
    assert!(!view.save.is_sensitive());
    assert!(
        view.status
            .text()
            .contains(&pages::date(before.capture.finished_unix_ms))
    );
    view.set_context(b.installation.clone(), Some(b.clone()));
    assert!(view.save.is_sensitive());
    view.save.emit_clicked();
    returned(&view);
    view.open.emit_clicked();
    returned(&view);
    assert_eq!(view.entries.borrow().len(), 2);
    assert_eq!(
        view.entries.borrow()[0].finished_unix_ms,
        after.capture.finished_unix_ms
    );
    for (_, check) in view.checks.borrow().clone() {
        check.set_active(true);
    }
    assert!(view.compare.is_sensitive());
    screenshot(&window, "history-list-light.png");
    view.compare.emit_clicked();
    returned(&view);
    let comparison = text(&view.content);
    assert!(comparison.contains("MESA_SHADER_CACHE_DISABLE"));
    assert!(
        comparison.contains("true\nSteam launch options")
            && comparison.contains("false\nSteam launch options"),
        "{comparison}"
    );
    assert!(comparison.contains("current setup"));
    screenshot(&window, "history-comparison-light.png");
    window.set_default_size(620, 780);
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    settle();
    assert!(view.content.width() <= window.width());
    screenshot(&window, "history-comparison-narrow-dark.png");
    let filter: gtk::DropDown = widgets(&view.content)
        .into_iter()
        .find(|w| w.widget_name() == "history-area-filter")
        .unwrap()
        .downcast()
        .unwrap();
    filter.set_selected(1);
    assert!(
        widgets(&view.content)
            .iter()
            .filter(|w| w.widget_name() == "history-difference" && w.is_visible())
            .count()
            >= 1
    );
    button(&view.content, "Comparison details").emit_clicked();
    settle();
    let evidence: gtk::TextView = widgets(&view.detail.root)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::TextView>().ok())
        .unwrap();
    let buffer = evidence.buffer();
    let (start, end) = buffer.bounds();
    buffer.select_range(&start, &end);
    assert!(buffer.has_selection());
    let contents = buffer.text(&start, &end, false);
    assert!(contents.contains("true") && contents.contains("false"));
    button(&window, "Close details").emit_clicked();
    settle();
    view.back.emit_clicked();
    returned(&view);
    let first_id = view.entries.borrow()[1].id.clone();
    view.request(Operation::Load(first_id.clone()), None);
    returned(&view);
    let reopened = text(&view.content);
    assert!(reopened.contains("Historical result"));
    assert!(reopened.contains("MESA_SHADER_CACHE_DISABLE=true"));
    assert_eq!(
        view.context
            .borrow()
            .as_ref()
            .unwrap()
            .1
            .as_ref()
            .unwrap()
            .token,
        b.token,
        "History does not replace the current result"
    );
    screenshot(&window, "history-saved-narrow-dark.png");
    view.dialog.close();
    settle();
    view.finish();
    window.close();
    settle();

    // A new desktop history service loads the same immutable captures after restart.
    let window = adw::Window::builder()
        .default_width(620)
        .default_height(780)
        .build();
    window.add_css_class("gsa-workspace");
    let restarted = HistoryView::with_service(
        &window,
        Some(history::Service::with_store(Store::testing(data.clone(), state)).unwrap()),
    );
    let badges = observe_library(&restarted);
    assert_eq!(
        badges.borrow()[&b.owner_key].captured_ms,
        after.capture.finished_unix_ms
    );
    let page = column();
    page.append(&restarted.root);
    window.set_content(Some(&page));
    restarted.set_context(b.installation.clone(), None);
    window.present();
    settle();
    assert!(!restarted.save.is_sensitive());
    restarted.open.emit_clicked();
    returned(&restarted);
    assert_eq!(restarted.entries.borrow().len(), 2);
    restarted.request(Operation::Load(first_id), None);
    returned(&restarted);
    assert!(text(&restarted.content).contains("MESA_SHADER_CACHE_DISABLE=true"));
    restarted.request(Operation::Load(Id::try_from("f".repeat(64)).unwrap()), None);
    returned(&restarted);
    assert!(text(&restarted.content).contains("Saved assessment unavailable"));
    restarted.back.emit_clicked();
    returned(&restarted);
    assert_eq!(restarted.entries.borrow().len(), 2);
    restarted.request(Operation::List, None);
    restarted.dialog.close();
    settle();
    returned(&restarted);
    assert!(
        !restarted.showing.get(),
        "Completion never reopens a dismissed dialog"
    );
    let mut stopped = before.capture.report.clone();
    stopped.status = crate::model::AnalysisStatus::Aborted;
    stopped.guard.state = crate::guard::GuardState::Aborted;
    stopped.guard.reason = Some(crate::guard::GuardReason::MissingInsight);
    stopped.graphics_configuration.clear();
    let stopped = history::tests::snapshot(stopped, after.capture.finished_unix_ms + 1000);
    let interrupted = attempt(&stopped, 3);
    restarted.set_context(interrupted.installation.clone(), Some(interrupted));
    restarted.save.emit_clicked();
    returned(&restarted);
    await_library(&restarted);
    assert_eq!(
        badges.borrow()[&b.owner_key].advice,
        history::LibraryAdvice::Interrupted
    );
    restarted.open.emit_clicked();
    returned(&restarted);
    assert_eq!(restarted.entries.borrow().len(), 3);
    let checks = restarted.checks.borrow().clone();
    checks[0].1.set_active(true);
    checks[2].1.set_active(true);
    assert!(
        !checks[1].1.is_sensitive(),
        "Only two captures can be selected"
    );
    restarted.compare.emit_clicked();
    returned(&restarted);
    assert!(text(&restarted.content).contains("An assessment did not finish"));
    screenshot(&window, "history-interrupted-comparison.png");
    restarted.back.emit_clicked();
    returned(&restarted);
    let stopped_id = restarted.entries.borrow()[0].id.clone();
    restarted.request(Operation::Load(stopped_id), None);
    returned(&restarted);
    assert!(text(&restarted.content).contains("Historical result"));
    assert!(text(&restarted.content).contains("Advice is withheld"));
    assert!(!text(&restarted.content).contains("Change this setting"));
    button(&restarted.content, "Saved assessment details").emit_clicked();
    settle();
    let details: gtk::TextView = widgets(&restarted.detail.root)
        .into_iter()
        .find_map(|w| w.downcast::<gtk::TextView>().ok())
        .unwrap();
    let (start, end) = details.buffer().bounds();
    assert!(
        details
            .buffer()
            .text(&start, &end, false)
            .contains("A process could not be read consistently")
    );
    button(&window, "Close details").emit_clicked();
    settle();
    // Removal has a safe default, never deletes on Escape, and preserves the
    // in-memory attempt even when its saved copy is removed.
    let retained_token = restarted
        .context
        .borrow()
        .as_ref()
        .unwrap()
        .1
        .as_ref()
        .unwrap()
        .token;
    for default_activation in [false, true] {
        button(&restarted.content, "Remove saved assessment").emit_clicked();
        settle();
        let dialog = restarted.remove_dialog.borrow().as_ref().unwrap().clone();
        assert_eq!(dialog.default_response().as_deref(), Some("keep"));
        assert_eq!(dialog.close_response(), "keep");
        assert_eq!(dialog.focus(), dialog.default_widget());
        assert!(!restarted.open.is_sensitive());
        if default_activation {
            dialog
                .default_widget()
                .unwrap()
                .downcast::<gtk::Button>()
                .unwrap()
                .emit_clicked();
        } else {
            dialog.close();
        }
        settle();
        assert!(!restarted.busy());
        assert_eq!(restarted.entries.borrow().len(), 3);
    }
    restarted.dialog.close();
    settle();
    restarted.open_all();
    returned(&restarted);
    assert!(restarted.all_games.get());
    button(&restarted.content, "Remove").emit_clicked();
    settle();
    screenshot(&window, "history-remove-confirmation.png");
    let dialog = restarted.remove_dialog.borrow().as_ref().unwrap().clone();
    button(&dialog, "Remove saved assessment").emit_clicked();
    returned(&restarted);
    assert!(text(&restarted.content).contains("Saved assessment removed."));
    assert_eq!(restarted.entries.borrow().len(), 2);
    assert!(
        restarted.save.is_sensitive(),
        "The current attempt can be saved again"
    );
    assert_eq!(
        restarted
            .context
            .borrow()
            .as_ref()
            .unwrap()
            .1
            .as_ref()
            .unwrap()
            .token,
        retained_token
    );
    restarted.dialog.close();
    settle();
    restarted.save_current();
    returned(&restarted);
    assert!(!restarted.save.is_sensitive());
    restarted.open.emit_clicked();
    returned(&restarted);
    assert_eq!(restarted.entries.borrow().len(), 3);
    restarted.dialog.close();
    settle();
    restarted.finish();
    window.close();
    settle();
    switching_games_with_unpresented_or_presented_dialog_does_not_crash();
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
}

fn switching_games_with_unpresented_or_presented_dialog_does_not_crash() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    let state = temp.path().join("state");
    let window = adw::Window::builder()
        .default_width(900)
        .default_height(700)
        .build();
    let view = HistoryView::with_service(
        &window,
        Some(history::Service::with_store(Store::testing(data, state)).unwrap()),
    );
    let page = column();
    page.append(&view.root);
    window.set_content(Some(&page));
    window.present();
    settle();

    let (before, after) = pair();
    let game_a = attempt(&before, 11);
    let game_b = attempt(&after, 12);
    let mut install_b = game_b.installation.clone();
    install_b.key = "lutris-native-other-game-1234".into();
    install_b.title = "Other Game".into();
    install_b.launcher = "Lutris";

    // Switching Game A -> Game B while dialog is NOT presented must not call AdwDialog::close().
    view.set_context(game_a.installation.clone(), Some(game_a.clone()));
    assert!(!view.showing.get());
    view.set_context(install_b.clone(), None);
    assert!(!view.showing.get());
    settle();

    // Switching Game B -> Game A while dialog IS presented must close cleanly once without criticals.
    view.open.emit_clicked();
    returned(&view);
    assert!(view.showing.get());
    view.set_context(game_a.installation.clone(), Some(game_a));
    settle();
    assert!(!view.showing.get());

    // Switching again while unpresented remains safe.
    view.set_context(install_b, None);
    settle();
    assert!(!view.showing.get());

    view.finish();
    window.close();
    settle();
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn history_lifecycle_comparison_removal_and_game_switch() {
    on_gtk_thread(|| {
        save_reopen_compare_and_failure_stay_local();
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn history_pagination_no_diff_toast_and_responsive_screenshots() {
    on_gtk_thread(|| {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        let state = temp.path().join("state");
        let store = Store::testing(data.clone(), state.clone());
        let report = crate::desktop::tests::rich_steam_report();
        let base_ms = 1_760_000_000_000u64;
        let mut last_snap = None;
        for i in 0..52u64 {
            let started = base_ms + i * 2_000;
            let finished = started + 1_000;
            last_snap = Some(
                store
                    .save_captured(report.clone(), started, finished)
                    .unwrap(),
            );
        }
        let latest = attempt(last_snap.as_ref().unwrap(), 52);

        let window = adw::Window::builder()
            .default_width(1280)
            .default_height(900)
            .build();
        window.add_css_class("gsa-workspace");
        let view =
            HistoryView::with_service(&window, Some(history::Service::with_store(store).unwrap()));
        let page = column();
        page.append(&view.root);
        window.set_content(Some(&page));
        view.set_context(latest.installation.clone(), Some(latest.clone()));
        window.present();
        until(|| window.is_mapped());
        settle();

        // 1. Open list -> initially 50 entries + "Show older assessments" button
        view.open.emit_clicked();
        returned(&view);
        assert_eq!(view.entries.borrow().len(), 52);
        assert_eq!(view.checks.borrow().len(), 50);
        let more_btn = button_by_label(&view.content, "Show older assessments");

        // Capture Bonus History List screenshots across 1280x900 & 390x800 Light/Dark
        capture_scene_variants(&window, "history-list", || {
            assert!(view.dialog.width() <= window.width());
        });

        // Click "Show older assessments" -> all 52 entries rendered
        more_btn.emit_clicked();
        settle();
        assert_eq!(view.checks.borrow().len(), 52);

        // 2. Compare two identical snapshots -> "No recorded differences"
        let checks = view.checks.borrow().clone();
        checks[0].1.set_active(true);
        checks[1].1.set_active(true);
        assert!(view.compare.is_sensitive());
        view.compare.emit_clicked();
        returned(&view);
        assert!(text(&view.content).contains("No recorded differences"));

        // Capture Bonus History Compare screenshots across 1280x900 & 390x800 Light/Dark
        capture_scene_variants(&window, "history-compare", || {
            assert!(view.dialog.width() <= window.width());
        });

        // 3. Load saved entry -> copy Steam launch options -> toast on HistoryView's ToastOverlay
        view.back.emit_clicked();
        returned(&view);
        let first_id = view.entries.borrow()[0].id.clone();
        view.request(Operation::Load(first_id), None);
        returned(&view);
        let copy_steam = descendants(&view.content)
            .into_iter()
            .find(|w| w.widget_name() == "copy-steam-launch-options")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .expect("copy-steam-launch-options in saved HistoryView");
        copy_steam.emit_clicked();
        settle();
        let clip = read_clipboard_text(&copy_steam).unwrap_or_default();
        assert!(clip.contains("%command%"), "{clip}");
        let history_overlay = view
            .content
            .ancestor(adw::ToastOverlay::static_type())
            .and_downcast::<adw::ToastOverlay>()
            .unwrap();
        assert!(
            all_labels(&history_overlay)
                .iter()
                .any(|t| t == "Copied Steam launch options")
        );

        // 4. Open DetailView inside HistoryView -> copy-evidence toast + ensure_dialog_focus check
        button_by_label(&view.content, "Saved assessment details").emit_clicked();
        until(|| view.detail.root.is_mapped());
        settle();
        let copy_ev = descendants(&view.detail.root)
            .into_iter()
            .find(|w| w.widget_name() == "copy-evidence")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .unwrap();
        copy_ev.emit_clicked();
        settle();
        assert!(all_labels(&view.detail.root).iter().any(|t| t == "Copied"));
        let detail_overlay = view
            .detail
            .root
            .ancestor(adw::ToastOverlay::static_type())
            .and_downcast::<adw::ToastOverlay>()
            .unwrap();
        assert!(
            all_labels(&detail_overlay)
                .iter()
                .any(|t| t == "Evidence copied")
        );
        button_by_label(&window, "Close details").emit_clicked();
        until(|| !view.detail.root.is_mapped());

        // Verify ensure_dialog_focus keeps focus valid on dialog header/content
        view.ensure_dialog_focus();
        let focused = gtk::prelude::GtkWindowExt::focus(&window);
        assert!(
            focused
                .is_some_and(|w| w == view.back || w == view.close || w.is_ancestor(&view.content)),
            "HistoryView dialog focus must stay inside dialog controls"
        );

        view.dialog.close();
        settle();
        view.finish();
        window.close();
        settle();
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn history_popover_controls_and_focus_sync() {
    on_gtk_thread(|| {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        let state = temp.path().join("state");
        let window = adw::Window::builder()
            .default_width(900)
            .default_height(700)
            .build();
        window.add_css_class("gsa-workspace");

        let view = HistoryView::with_service(
            &window,
            Some(history::Service::with_store(Store::testing(data, state)).unwrap()),
        );
        // Unmounted root: focus_open must return false cleanly.
        assert!(!view.focus_open());

        // Detach controls cleanly and host inside a MenuButton Popover (without mounting view.root).
        view.detach_controls();
        let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        pop_box.append(&view.save);
        pop_box.append(&view.open);
        pop_box.append(&view.status);
        let popover = gtk::Popover::builder().child(&pop_box).build();
        let menu_button = gtk::MenuButton::builder()
            .label("More")
            .popover(&popover)
            .build();
        let header = adw::HeaderBar::new();
        header.pack_end(&menu_button);
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.set_content(Some(&gtk::Box::new(gtk::Orientation::Vertical, 0)));
        window.set_content(Some(&toolbar));
        window.present();
        until(|| window.is_mapped());
        settle();

        let (before, after) = pair();
        let a = attempt(&before, 1);
        let mut other_snap = after;
        other_snap.capture.report.game.key = "lutris-native-0123456789ab".into();
        other_snap.capture.report.game.title = "Other Game".into();
        other_snap.capture.report.game.instance = "lutris-native".into();
        other_snap.capture.report.integration.id = "lutris-native".into();
        other_snap.capture.report.integration.launcher = crate::collection::Launcher::Lutris;
        let b = attempt(&other_snap, 2);

        let changed_count = Rc::new(Cell::new(0usize));
        let counter = changed_count.clone();
        view.connect_changed(move || {
            counter.set(counter.get() + 1);
        });

        // Verify save_current() error path fires changed() and updates status.
        let failed = Arc::new(AttemptRecord {
            token: AttemptToken(99),
            number: 99,
            owner_key: a.owner_key.clone(),
            installation: a.installation.clone(),
            started_wall: UNIX_EPOCH,
            started_monotonic: Instant::now(),
            stage: None,
            duration: Some(Duration::from_secs(1)),
            elapsed: "00:01".into(),
            outcome: Some(AttemptOutcome::ServiceFailure(ServiceError::Failed)),
        });
        view.set_context(a.installation.clone(), Some(failed));
        let before_err_changes = changed_count.get();
        view.save_current();
        assert!(changed_count.get() > before_err_changes);
        assert!(!view.status.text().is_empty());

        // Set finalized context: open is sensitive, but inside closed popover focus_open() MUST be false.
        view.set_context(a.installation.clone(), Some(a.clone()));
        assert!(view.open.is_sensitive());
        assert!(!popover.is_visible());
        assert!(!view.focus_open());

        // Save game A via detached popover button while view.root is unmounted.
        let before_save_changes = changed_count.get();
        view.save.emit_clicked();
        returned(&view);
        assert!(changed_count.get() > before_save_changes);
        assert_eq!(view.save.label().as_deref(), Some("Assessment saved"));
        assert!(view.status.property::<bool>("visible"));
        assert!(
            view.status
                .text()
                .contains(&pages::date(before.capture.finished_unix_ms))
        );

        // Also save game B so All games vs Current game differ.
        view.set_context(b.installation.clone(), Some(b.clone()));
        view.save.emit_clicked();
        returned(&view);

        // open_all() sets all_games = true and lists both games.
        view.open_all();
        returned(&view);
        assert!(view.all_games.get());
        assert_eq!(view.entries.borrow().len(), 2);

        // Calling open_current() while busy() or collecting must not clobber all_games.
        view.request(Operation::List, None);
        assert!(view.busy());
        view.open_current();
        assert!(view.all_games.get());
        returned(&view);
        assert_eq!(view.entries.borrow().len(), 2);
        view.set_collection_busy(true);
        view.open_current();
        assert!(view.all_games.get());
        view.set_collection_busy(false);

        view.dialog.close();
        settle();

        // open_current() resets all_games = false and lists only game B.
        view.open_current();
        returned(&view);
        assert!(!view.all_games.get());
        assert_eq!(view.entries.borrow().len(), 1);
        assert_eq!(view.entries.borrow()[0].key.game.to_string(), b.owner_key);
        view.dialog.close();
        settle();

        // Opening popover makes focus_open() and visible status work cleanly too.
        popover.popup();
        until(|| popover.is_visible());
        assert!(view.status.is_visible());
        assert!(view.focus_open());
        popover.popdown();
        settle();

        view.finish();
        window.close();
        settle();
    });
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn history_saved_inspect_toggle_bidirectional_sync_and_narrow_layout() {
    on_gtk_thread(|| {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::testing(temp.path().join("data"), temp.path().join("state"));
        let rich = crate::desktop::tests::rich_steam_report();
        let mut empty = rich.clone();
        if let Some(advice) = empty.advice.as_mut() {
            advice.findings.clear();
        }
        let rich_snap = store
            .save_captured(rich, 1_760_000_001_000, 1_760_000_002_000)
            .unwrap();
        let empty_snap = store
            .save_captured(empty, 1_760_000_003_000, 1_760_000_004_000)
            .unwrap();
        let latest = attempt(&empty_snap, 2);

        let window = adw::Window::builder()
            .default_width(1000)
            .default_height(800)
            .build();
        window.add_css_class("gsa-workspace");
        let view =
            HistoryView::with_service(&window, Some(history::Service::with_store(store).unwrap()));
        let page = column();
        page.append(&view.root);
        window.set_content(Some(&page));
        view.set_context(latest.installation.clone(), Some(latest));
        window.present();
        until(|| window.is_mapped());
        settle();

        view.open.emit_clicked();
        returned(&view);
        assert_eq!(view.entries.borrow().len(), 2);

        // 1. Load saved snapshot with recommended changes -> Advice initially, no "Open Inspect"
        view.request(Operation::Load(rich_snap.id.clone()), None);
        returned(&view);

        let find_inspect_toggle = || {
            descendants(&view.content)
                .into_iter()
                .find(|w| w.widget_name() == "history-inspect-toggle")
                .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
                .expect("history-inspect-toggle in HistoryView::render_saved")
        };
        let find_mode_stack = || {
            descendants(&view.content)
                .into_iter()
                .find(|w| w.widget_name() == "settings-mode-stack")
                .and_then(|w| w.downcast::<gtk::Stack>().ok())
                .expect("settings-mode-stack")
        };
        let find_result_stack = || {
            descendants(&view.content)
                .into_iter()
                .find(|w| w.widget_name() == "result-views")
                .and_then(|w| w.downcast::<adw::ViewStack>().ok())
                .expect("result-views ViewStack")
        };

        let inspect = find_inspect_toggle();
        assert_eq!(inspect.label().as_deref(), Some("Inspect"));
        assert!(!inspect.is_active());
        let flow = inspect
            .ancestor(gtk::FlowBox::static_type())
            .and_downcast::<gtk::FlowBox>()
            .expect("actions wrapped in gtk::FlowBox");
        assert!(!flow.is_focusable());
        for w in descendants(&flow) {
            if let Ok(child) = w.downcast::<gtk::FlowBoxChild>() {
                assert!(!child.is_focusable());
            }
        }
        let mode_stack = find_mode_stack();
        assert_eq!(mode_stack.visible_child_name().as_deref(), Some("advice"));
        assert!(all_labels(&view.content).iter().any(|l| l == "Quick apply"));

        // Toggle Inspect ON -> Diagnostics, Settings, Evidence reachable
        inspect.set_active(true);
        settle();
        assert_eq!(mode_stack.visible_child_name().as_deref(), Some("inspect"));
        let result_stack = find_result_stack();
        assert_eq!(
            result_stack.visible_child_name().as_deref(),
            Some("diagnostics")
        );
        let diag_text = text(&view.content);
        assert!(diag_text.contains("Game & Binaries"));
        assert!(diag_text.contains("Proton & Runner"));
        assert!(diag_text.contains("GPU & Vulkan"));
        assert!(diag_text.contains("Host Capabilities"));

        result_stack.set_visible_child_name("settings");
        settle();
        assert!(text(&view.content).contains("Collected settings"));
        result_stack.set_visible_child_name("evidence");
        settle();
        assert!(text(&view.content).contains("Evidence & coverage"));

        // "Back to Advice" unchecks Inspect toggle cleanly
        button_by_label(&view.content, "Back to Advice").emit_clicked();
        settle();
        assert_eq!(mode_stack.visible_child_name().as_deref(), Some("advice"));
        assert!(!inspect.is_active());

        // Verify narrow widths (620x780 and 390x800) fit without overflow in Advice & Inspect
        for (w, h) in [(620, 780), (390, 800)] {
            crate::desktop::tests::resize_and_settle(&window, w, h);
            assert!(
                view.dialog.width() <= window.width(),
                "dialog width {} > window width {} at {w}x{h}",
                view.dialog.width(),
                window.width()
            );
            assert!(
                view.content.width() <= window.width(),
                "content width {} > window width {} at {w}x{h}",
                view.content.width(),
                window.width()
            );
            assert!(
                flow.width() <= view.content.width(),
                "actions FlowBox width {} > content width {} at {w}x{h}",
                flow.width(),
                view.content.width()
            );
            inspect.set_active(true);
            settle();
            assert_eq!(mode_stack.visible_child_name().as_deref(), Some("inspect"));
            assert!(view.content.width() <= window.width());
            inspect.set_active(false);
            settle();
            assert_eq!(mode_stack.visible_child_name().as_deref(), Some("advice"));
        }

        // 2. Load empty-recommendations snapshot -> "Open Inspect" syncs Inspect toggle ON
        crate::desktop::tests::resize_and_settle(&window, 1000, 800);
        view.back.emit_clicked();
        returned(&view);
        view.request(Operation::Load(empty_snap.id), None);
        returned(&view);

        let inspect2 = find_inspect_toggle();
        let mode_stack2 = find_mode_stack();
        assert!(!inspect2.is_active());
        assert_eq!(mode_stack2.visible_child_name().as_deref(), Some("advice"));

        let open_inspect = descendants(&view.content)
            .into_iter()
            .find(|w| w.widget_name() == "open-inspect-button")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .expect("open-inspect-button on empty advice");
        open_inspect.emit_clicked();
        settle();
        assert_eq!(mode_stack2.visible_child_name().as_deref(), Some("inspect"));
        assert!(inspect2.is_active());

        inspect2.set_active(false);
        settle();
        assert_eq!(mode_stack2.visible_child_name().as_deref(), Some("advice"));

        view.dialog.close();
        settle();
        view.finish();
        window.close();
        settle();
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
    });
}
