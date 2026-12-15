//! Bulk offline Steam `localconfig.vdf` launcher-setup dialog & desktop actions.
use super::{label, preferences_group, safe_announce, show_toast};
use crate::{
    launcher_setup::{SteamBulkOutcome, is_steam_running},
    workspace::SteamLauncherCandidate,
};
use adw::prelude::*;
use gsa_launch::launch_profile::{display_compact_command, resolve_gsa_run_command};
use gtk::{accessible::Property, glib};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SteamBulkEntry {
    pub key: String,
    pub title: String,
    pub app_id: String,
    pub already_enabled: bool,
}

#[derive(Clone, Debug)]
pub(super) struct SteamBulkState {
    pub steam_running: Result<bool, String>,
    pub entries: Vec<SteamBulkEntry>,
}

pub(super) fn collect_steam_bulk_state(
    candidates: Vec<SteamLauncherCandidate>,
    titles: &BTreeMap<String, String>,
) -> SteamBulkState {
    let steam_running = is_steam_running();
    let mut entries: Vec<SteamBulkEntry> = candidates
        .into_iter()
        .map(|cand| {
            let title = titles
                .get(&cand.key)
                .cloned()
                .unwrap_or_else(|| format!("Steam App {}", cand.app_id));
            SteamBulkEntry {
                key: cand.key,
                title,
                app_id: cand.app_id,
                already_enabled: cand.gsa_run_enabled,
            }
        })
        .collect();
    entries.sort_by(|a, b| a.title.cmp(&b.title).then_with(|| a.app_id.cmp(&b.app_id)));
    SteamBulkState {
        steam_running,
        entries,
    }
}

pub(super) fn present_steam_bulk_dialog(
    parent: &adw::ApplicationWindow,
    toast_anchor: Option<&gtk::Widget>,
    trigger: Option<&gtk::Widget>,
    load_state: impl Fn() -> SteamBulkState + Send + Sync + 'static,
    apply_keys: impl Fn(Vec<String>) -> Result<SteamBulkOutcome, String> + Send + Sync + 'static,
    on_applied: impl Fn() + 'static,
) {
    if let Some(t) = trigger {
        if !t.is_sensitive() {
            return;
        }
        t.set_sensitive(false);
    }
    let load_arc = std::sync::Arc::new(load_state);
    let apply_arc = std::sync::Arc::new(apply_keys);
    let on_applied = Rc::new(on_applied);
    let parent_w = parent.downgrade();
    let anchor_w = toast_anchor.map(gtk::Widget::downgrade);
    let trigger_w = trigger.map(gtk::Widget::downgrade);

    let load_bg = load_arc.clone();
    glib::MainContext::default().spawn_local(async move {
        let (initial, gsa_run_cmd) =
            gtk::gio::spawn_blocking(move || (load_bg(), resolve_gsa_run_command()))
                .await
                .unwrap_or_else(|_| {
                    (
                        SteamBulkState {
                            steam_running: Err(
                                "Background Steam check did not complete cleanly.".into()
                            ),
                            entries: Vec::new(),
                        },
                        "gsa-run".to_owned(),
                    )
                });
        let Some(win) = parent_w.upgrade() else {
            if let Some(t) = trigger_w.as_ref().and_then(glib::WeakRef::upgrade) {
                t.set_sensitive(true);
            }
            return;
        };
        let anchor = anchor_w.as_ref().and_then(glib::WeakRef::upgrade);
        let dlg = build_steam_bulk_dialog_with_cmd(
            anchor.as_ref(),
            initial,
            gsa_run_cmd,
            load_arc,
            apply_arc,
            on_applied,
        );
        let trigger_done = trigger_w;
        dlg.connect_closed(move |_| {
            if let Some(t) = trigger_done.as_ref().and_then(glib::WeakRef::upgrade) {
                t.set_sensitive(true);
            }
        });
        dlg.present(Some(&win));
    });
}

#[cfg(test)]
pub(super) fn build_steam_bulk_dialog(
    toast_anchor: Option<&gtk::Widget>,
    initial: SteamBulkState,
    load_state: std::sync::Arc<dyn Fn() -> SteamBulkState + Send + Sync>,
    apply_keys: std::sync::Arc<
        dyn Fn(Vec<String>) -> Result<SteamBulkOutcome, String> + Send + Sync,
    >,
    on_applied: Rc<dyn Fn()>,
) -> adw::Dialog {
    build_steam_bulk_dialog_with_cmd(
        toast_anchor,
        initial,
        resolve_gsa_run_command(),
        load_state,
        apply_keys,
        on_applied,
    )
}

fn build_steam_bulk_dialog_with_cmd(
    toast_anchor: Option<&gtk::Widget>,
    initial: SteamBulkState,
    gsa_run_cmd: String,
    load_state: std::sync::Arc<dyn Fn() -> SteamBulkState + Send + Sync>,
    apply_keys: std::sync::Arc<
        dyn Fn(Vec<String>) -> Result<SteamBulkOutcome, String> + Send + Sync,
    >,
    on_applied: Rc<dyn Fn()>,
) -> adw::Dialog {
    let dialog = adw::Dialog::builder()
        .title("Enable gsa-run for Selected Steam Games")
        .content_width(580)
        .content_height(600)
        .build();
    dialog.set_widget_name("gsa-steam-bulk-dialog");

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::builder().show_title(true).build();
    toolbar.add_top_bar(&header);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
    content.set_margin_top(16);
    content.set_margin_bottom(20);
    content.set_margin_start(16);
    content.set_margin_end(16);

    let status_banner = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    status_banner.set_widget_name("steam-bulk-status-banner");
    status_banner.add_css_class("gsa-notice-banner");
    let status_text_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
    status_text_box.set_hexpand(true);
    let status_title = label("", "heading");
    let status_body = label("", "metadata");
    status_text_box.append(&status_title);
    status_text_box.append(&status_body);
    status_banner.append(&status_text_box);

    let recheck_btn = gtk::Button::with_label("Re-check");
    recheck_btn.set_widget_name("steam-bulk-recheck");
    recheck_btn.set_valign(gtk::Align::Center);
    recheck_btn.update_property(&[Property::Label("Re-check whether Steam is running")]);
    status_banner.append(&recheck_btn);
    content.append(&status_banner);

    let safety_note = label(
        "Steam edits run strictly offline while neither `steam` nor `steamwebhelper` is active. Your original `localconfig.vdf` is preserved once in `localconfig.vdf.gsa-orig.bak` plus rotating `.bak` backups.",
        "metadata",
    );
    content.append(&safety_note);

    let manual_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let manual_cap = label(
        "Or set up manually in Steam → Properties → General → Launch Options",
        "caption",
    );
    manual_cap.add_css_class("dim-label");
    manual_box.append(&manual_cap);
    let steam_cmd = format!("{gsa_run_cmd} %command%");
    let steam_cmd_display = display_compact_command(&steam_cmd);
    let copy_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    copy_row.add_css_class("gsa-code-block");
    copy_row.add_css_class("gsa-inline-copy");
    copy_row.set_hexpand(true);
    copy_row.set_widget_name("steam-bulk-copy-box");
    let cmd_lbl = label(&steam_cmd_display, "monospace");
    cmd_lbl.set_widget_name("steam-bulk-setup-command");
    cmd_lbl.set_selectable(true);
    cmd_lbl.set_can_focus(false);
    cmd_lbl.set_wrap(true);
    cmd_lbl.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    cmd_lbl.set_hexpand(true);
    cmd_lbl.set_valign(gtk::Align::Center);
    copy_row.append(&cmd_lbl);
    let copy_btn = gtk::Button::with_label("Copy");
    copy_btn.set_widget_name("steam-bulk-copy-setup");
    copy_btn.add_css_class("gsa-action-btn");
    copy_btn.set_valign(gtk::Align::Center);
    copy_btn.set_tooltip_text(Some(
        "Copy gsa-run command to paste manually into Steam Launch Options",
    ));
    let copy_payload = steam_cmd;
    copy_btn.connect_clicked(move |btn| {
        btn.clipboard().set_text(&copy_payload);
        show_toast(btn, "Copied gsa-run setup command");
        safe_announce(
            btn,
            "Copied gsa-run setup command",
            gtk::AccessibleAnnouncementPriority::Medium,
        );
    });
    copy_row.append(&copy_btn);
    manual_box.append(&copy_row);
    content.append(&manual_box);

    let list_container = gtk::Box::new(gtk::Orientation::Vertical, 8);
    list_container.set_widget_name("steam-bulk-games-list");
    content.append(&list_container);

    let error_label = label("", "caption");
    error_label.set_widget_name("steam-bulk-error");
    error_label.add_css_class("error");
    error_label.set_visible(false);
    content.append(&error_label);

    let scroller = gtk::ScrolledWindow::builder()
        .child(&content)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    toolbar.set_content(Some(&scroller));

    let action_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    action_bar.set_margin_top(10);
    action_bar.set_margin_bottom(12);
    action_bar.set_margin_start(16);
    action_bar.set_margin_end(16);
    let cancel_btn = gtk::Button::with_label("Cancel");
    cancel_btn.set_widget_name("steam-bulk-cancel");
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    let apply_btn = gtk::Button::with_label("Enable gsa-run offline");
    apply_btn.set_widget_name("steam-bulk-apply");
    apply_btn.add_css_class("suggested-action");
    action_bar.append(&cancel_btn);
    action_bar.append(&spacer);
    action_bar.append(&apply_btn);
    toolbar.add_bottom_bar(&action_bar);

    let toast_overlay = adw::ToastOverlay::new();
    toast_overlay.set_child(Some(&toolbar));
    dialog.set_child(Some(&toast_overlay));

    let dlg_cancel_w = dialog.downgrade();
    cancel_btn.connect_clicked(move |_| {
        if let Some(d) = dlg_cancel_w.upgrade() {
            d.close();
        }
    });

    type SwitchBinding = (String, gtk::CheckButton, bool);
    struct BulkDialogState {
        steam_running: Result<bool, String>,
        bindings: Vec<SwitchBinding>,
    }
    let state_slot: Rc<RefCell<BulkDialogState>> = Rc::new(RefCell::new(BulkDialogState {
        steam_running: Ok(false),
        bindings: Vec::new(),
    }));

    let applying = Rc::new(std::cell::Cell::new(false));

    let refresh_apply_sensitivity: Rc<dyn Fn()> = {
        let state_slot = state_slot.clone();
        let apply_w = apply_btn.downgrade();
        let applying_c = applying.clone();
        Rc::new(move || {
            let Some(btn) = apply_w.upgrade() else {
                return;
            };
            if applying_c.get() {
                btn.set_sensitive(false);
                return;
            }
            let guard = state_slot.borrow();
            let steam_closed = matches!(guard.steam_running, Ok(false));
            let any_checked = guard
                .bindings
                .iter()
                .any(|(_, cb, already)| !*already && cb.is_active());
            btn.set_sensitive(steam_closed && any_checked);
        })
    };

    let render_state: Rc<dyn Fn(SteamBulkState)> = {
        let state_slot = state_slot.clone();
        let list_w = list_container.downgrade();
        let banner_w = status_banner.downgrade();
        let title_w = status_title.downgrade();
        let body_w = status_body.downgrade();
        let refresh_btn = refresh_apply_sensitivity.clone();
        Rc::new(move |state: SteamBulkState| {
            if let (Some(banner), Some(st_lbl), Some(bd_lbl)) =
                (banner_w.upgrade(), title_w.upgrade(), body_w.upgrade())
            {
                banner.remove_css_class("warning");
                banner.remove_css_class("error");
                banner.remove_css_class("success");
                match &state.steam_running {
                    Ok(true) => {
                        banner.add_css_class("warning");
                        st_lbl.set_label("Steam is currently running");
                        bd_lbl.set_label(
                            "Close Steam (and steamwebhelper) before editing localconfig.vdf, then click Re-check.",
                        );
                    }
                    Ok(false) => {
                        banner.add_css_class("success");
                        st_lbl.set_label("Steam is closed · Ready for offline setup");
                        bd_lbl.set_label("Select which Steam games should launch through gsa-run.");
                    }
                    Err(err) => {
                        banner.add_css_class("error");
                        st_lbl.set_label("Could not verify Steam process state");
                        bd_lbl.set_label(err);
                    }
                }
            }

            let mut bindings = Vec::new();
            if let Some(container) = list_w.upgrade() {
                while let Some(child) = container.first_child() {
                    container.remove(&child);
                }
                if state.entries.is_empty() {
                    let empty_lbl = label(
                        "No Steam installations with an unambiguous localconfig.vdf were found. Close Steam or sign into one Steam account first.",
                        "body",
                    );
                    container.append(&empty_lbl);
                } else {
                    let group = preferences_group("Discovered Steam games", None);
                    for entry in &state.entries {
                        let subtitle = if entry.already_enabled {
                            format!("App ID {} · gsa-run already enabled", entry.app_id)
                        } else {
                            format!("App ID {} · ready to enable offline", entry.app_id)
                        };
                        let row = adw::ActionRow::builder()
                            .title(&entry.title)
                            .subtitle(&subtitle)
                            .use_markup(false)
                            .build();
                        let check = gtk::CheckButton::new();
                        check.set_widget_name(&format!("steam-bulk-check-{}", entry.app_id));
                        check.update_property(&[Property::Label(&format!(
                            "Enable gsa-run for {}",
                            entry.title
                        ))]);
                        if entry.already_enabled {
                            check.set_active(false);
                            check.set_sensitive(false);
                        } else {
                            check.set_active(true);
                            let refresh_c = refresh_btn.clone();
                            check.connect_toggled(move |_| refresh_c());
                        }
                        row.add_prefix(&check);
                        if !entry.already_enabled {
                            row.set_activatable_widget(Some(&check));
                        }
                        group.add(&row);
                        bindings.push((entry.key.clone(), check, entry.already_enabled));
                    }
                    container.append(&group);
                }
            }
            *state_slot.borrow_mut() = BulkDialogState {
                steam_running: state.steam_running,
                bindings,
            };
            refresh_btn();
        })
    };

    render_state(initial);

    {
        let load_bg = load_state.clone();
        let render_c = render_state.clone();
        let err_w = error_label.downgrade();
        let applying_c = applying.clone();
        recheck_btn.connect_clicked(move |btn| {
            if applying_c.get() {
                return;
            }
            btn.set_sensitive(false);
            if let Some(e) = err_w.upgrade() {
                e.set_visible(false);
            }
            let loader = load_bg.clone();
            let render_cb = render_c.clone();
            let btn_w = btn.downgrade();
            let applying_done = applying_c.clone();
            glib::MainContext::default().spawn_local(async move {
                let next = gtk::gio::spawn_blocking(move || loader())
                    .await
                    .unwrap_or_else(|_| SteamBulkState {
                        steam_running: Err("Background Steam check failed.".into()),
                        entries: Vec::new(),
                    });
                if applying_done.get() {
                    return;
                }
                render_cb(next);
                if let Some(b) = btn_w.upgrade() {
                    b.set_sensitive(true);
                }
            });
        });
    }

    {
        let state_slot = state_slot.clone();
        let apply_bg = apply_keys;
        let load_bg = load_state;
        let render_c = render_state;
        let err_w = error_label.downgrade();
        let dlg_w = dialog.downgrade();
        let list_w = list_container.downgrade();
        let cancel_w = cancel_btn.downgrade();
        let recheck_w = recheck_btn.downgrade();
        let anchor_w = toast_anchor.map(gtk::Widget::downgrade);
        let on_applied = on_applied.clone();
        let applying_c = applying;

        apply_btn.connect_clicked(move |btn| {
            if applying_c.get() {
                return;
            }
            let selected: Vec<String> = state_slot
                .borrow()
                .bindings
                .iter()
                .filter(|(_, cb, already)| !*already && cb.is_active())
                .map(|(k, _, _)| k.clone())
                .collect();
            if selected.is_empty() {
                return;
            }
            applying_c.set(true);
            btn.set_sensitive(false);
            if let Some(d) = dlg_w.upgrade() {
                d.set_can_close(false);
            }
            if let Some(list) = list_w.upgrade() {
                list.set_sensitive(false);
            }
            if let Some(c) = cancel_w.upgrade() {
                c.set_sensitive(false);
            }
            if let Some(r) = recheck_w.upgrade() {
                r.set_sensitive(false);
            }
            if let Some(e) = err_w.upgrade() {
                e.set_visible(false);
            }

            let apply_runner = apply_bg.clone();
            let loader = load_bg.clone();
            let render_cb = render_c.clone();
            let err_c = err_w.clone();
            let list_c = list_w.clone();
            let cancel_c = cancel_w.clone();
            let recheck_c = recheck_w.clone();
            let dlg_c = dlg_w.clone();
            let anchor_c = anchor_w.clone();
            let on_applied_c = on_applied.clone();
            let applying_done = applying_c.clone();

            glib::MainContext::default().spawn_local(async move {
                let result = gtk::gio::spawn_blocking(move || apply_runner(selected))
                    .await
                    .unwrap_or_else(|_| Err("Steam setup background task failed.".into()));

                match result {
                    Ok(outcome) => {
                        applying_done.set(false);
                        on_applied_c();
                        if let Some(anchor) = anchor_c.as_ref().and_then(glib::WeakRef::upgrade) {
                            let msg = if outcome.failed_files.is_empty() {
                                format!(
                                    "Enabled gsa-run for {} Steam game(s) (backup saved as localconfig.vdf.gsa-orig.bak)",
                                    outcome.updated_apps
                                )
                            } else {
                                format!(
                                    "Enabled gsa-run for {} Steam game(s); {} config file(s) failed",
                                    outcome.updated_apps,
                                    outcome.failed_files.len()
                                )
                            };
                            show_toast(&anchor, &msg);
                        }
                        if let Some(d) = dlg_c.upgrade() {
                            d.set_can_close(true);
                            d.close();
                        }
                    }
                    Err(err) => {
                        if let Some(e) = err_c.upgrade() {
                            e.set_label(&err);
                            e.set_visible(true);
                        }
                        let refreshed = gtk::gio::spawn_blocking(move || loader())
                            .await
                            .unwrap_or_else(|_| SteamBulkState {
                                steam_running: Err(err.clone()),
                                entries: Vec::new(),
                            });
                        applying_done.set(false);
                        if let Some(d) = dlg_c.upgrade() {
                            d.set_can_close(true);
                        }
                        if let Some(list) = list_c.upgrade() {
                            list.set_sensitive(true);
                        }
                        if let Some(c) = cancel_c.upgrade() {
                            c.set_sensitive(true);
                        }
                        if let Some(r) = recheck_c.upgrade() {
                            r.set_sensitive(true);
                        }
                        render_cb(refreshed);
                    }
                }
            });
        });
    }

    dialog
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::find_widget_by_name;
    use std::{
        path::PathBuf,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        time::{Duration, Instant},
    };

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn steam_bulk_dialog_blocks_running_steam_and_applies_selected_when_closed() {
        use crate::desktop::tests::{on_gtk_thread, settle, until};
        on_gtk_thread(|| {
            let window = adw::Window::builder()
                .default_width(700)
                .default_height(700)
                .build();
            let root_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
            window.set_content(Some(&root_box));
            window.present();
            until(|| window.is_mapped());
            settle();

            let running_flag = Arc::new(AtomicBool::new(true));
            let entries = vec![
                SteamBulkEntry {
                    key: "steam-native-730-a".into(),
                    title: "Counter-Strike 2".into(),
                    app_id: "730".into(),
                    already_enabled: false,
                },
                SteamBulkEntry {
                    key: "steam-native-1091500-b".into(),
                    title: "Cyberpunk 2077".into(),
                    app_id: "1091500".into(),
                    already_enabled: true,
                },
            ];

            let initial = SteamBulkState {
                steam_running: Ok(true),
                entries: entries.clone(),
            };
            let r_load = running_flag.clone();
            let e_load = entries.clone();
            let applied_keys: Arc<std::sync::Mutex<Vec<String>>> = Arc::default();
            let applied_clone = applied_keys.clone();

            let dlg = build_steam_bulk_dialog(
                Some(root_box.upcast_ref()),
                initial,
                Arc::new(move || SteamBulkState {
                    steam_running: Ok(r_load.load(Ordering::SeqCst)),
                    entries: e_load.clone(),
                }),
                Arc::new(move |keys| {
                    *applied_clone.lock().unwrap() = keys.clone();
                    Ok(SteamBulkOutcome {
                        modified_files: vec![PathBuf::from("/tmp/localconfig.vdf")],
                        backup_files: vec![PathBuf::from("/tmp/localconfig.vdf.bak")],
                        updated_apps: keys.len(),
                        skipped_already_enabled: 0,
                        failed_files: Vec::new(),
                    })
                }),
                Rc::new(|| {}),
            );
            dlg.present(Some(&window));
            settle();

            let apply_btn = find_widget_by_name(&dlg, "steam-bulk-apply")
                .and_downcast::<gtk::Button>()
                .unwrap();
            assert!(
                !apply_btn.is_sensitive(),
                "Must block apply while Steam runs"
            );
            let manual_cmd = find_widget_by_name(&dlg, "steam-bulk-setup-command")
                .and_downcast::<gtk::Label>()
                .expect("steam-bulk-setup-command label");
            assert!(manual_cmd.label().contains("%command%"));
            assert!(manual_cmd.is_selectable());
            let manual_copy = find_widget_by_name(&dlg, "steam-bulk-copy-setup")
                .and_downcast::<gtk::Button>()
                .expect("steam-bulk-copy-setup button");
            assert_eq!(manual_copy.label().as_deref(), Some("Copy"));

            // Close Steam and click Re-check
            running_flag.store(false, Ordering::SeqCst);
            let recheck_btn = find_widget_by_name(&dlg, "steam-bulk-recheck")
                .and_downcast::<gtk::Button>()
                .unwrap();
            recheck_btn.emit_clicked();
            let deadline = Instant::now() + Duration::from_secs(2);
            while !apply_btn.is_sensitive() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
                settle();
            }

            assert!(apply_btn.is_sensitive(), "Apply unlocks after Steam closes");
            apply_btn.emit_clicked();
            let deadline = Instant::now() + Duration::from_secs(2);
            while applied_keys.lock().unwrap().is_empty() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
                settle();
            }

            assert_eq!(
                *applied_keys.lock().unwrap(),
                vec!["steam-native-730-a".to_owned()]
            );
            window.close();
        });
    }
}
