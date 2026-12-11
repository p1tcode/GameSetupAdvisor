//! Native GTK4/Adwaita dialogs for applying recommendations to GSA cascading launch profiles
//! (`global.json` -> `games/<key>.json`) and managing saved profiles.
use super::{expander, label, preferences_group, show_toast, show_undo_toast};
use crate::{
    launch_profile::{
        ApplyOperation, GsaApplyOutcome, GsaApplyPlan, GsaLaunchProfile, GsaLookupEntry,
        GsaProfileStore, GsaWrapper, apply_plan_with_lookup, build_apply_plan,
        build_global_apply_plan, preview_apply_plan,
    },
    launcher_setup::{
        LauncherSetupOutcome, LauncherTarget, LauncherWriteScope, enable_gsa_run,
        preview_enable_gsa_run,
    },
    tweak_catalog::StagedProfileDraft,
    workspace::{ProfileAction, ProfileItem, ProfileScopeAdvice},
};
use adw::prelude::*;
use gtk::glib;
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

#[derive(Clone, Debug, Default)]
pub(super) struct ApplyDialogOutcome {
    pub profile: Option<GsaApplyOutcome>,
    pub launcher: Option<LauncherSetupOutcome>,
}

fn format_item_title(item: &ProfileItem) -> String {
    if GsaWrapper::from_name(&item.name).is_some() {
        return match item.action {
            ProfileAction::Disable => format!("Disable {} wrapper", item.name),
            ProfileAction::Enable => format!("Enable {} wrapper", item.name),
            ProfileAction::Keep => format!("Keep {} wrapper", item.name),
        };
    }
    match item.action {
        ProfileAction::Disable => match &item.value {
            Some(val) => format!("{}={val}", item.name),
            None => format!("Unset {}", item.name),
        },
        ProfileAction::Enable | ProfileAction::Keep => match &item.value {
            Some(val) => format!("{}={val}", item.name),
            None => item.name.clone(),
        },
    }
}

fn format_item_subtitle(item: &ProfileItem) -> String {
    if item.scope_reason.is_empty() {
        item.scope.label().to_owned()
    } else {
        format!("{} · {}", item.scope.label(), item.scope_reason)
    }
}

/// Present the **Apply to GSA Launch Profile** dialog using the standard XDG profile store.
#[allow(clippy::too_many_arguments)]
pub(super) fn present(
    parent: &impl IsA<gtk::Widget>,
    launcher: &str,
    game_title: &str,
    game_key: &str,
    lookup: Option<GsaLookupEntry>,
    launcher_target: Option<LauncherTarget>,
    gsa_wrapper_active: bool,
    setup_label: Option<&str>,
    setup_command: Option<&str>,
    setup_note: Option<&str>,
    items: Vec<ProfileItem>,
    on_applied: impl Fn(ApplyDialogOutcome) + 'static,
) {
    let store = match GsaProfileStore::from_environment() {
        Ok(s) => s,
        Err(err) => {
            show_toast(parent, &format!("GSA profile directory unavailable: {err}"));
            return;
        }
    };
    let dialog = open_with_store(
        store,
        launcher,
        game_title,
        game_key,
        lookup,
        launcher_target,
        gsa_wrapper_active,
        setup_label,
        setup_command,
        setup_note,
        items,
        on_applied,
    );
    dialog.present(Some(parent));
}

/// Build the Apply dialog bound to an explicit `GsaProfileStore` (used by production and tests).
#[allow(clippy::too_many_arguments)]
pub(super) fn open_with_store(
    store: GsaProfileStore,
    launcher: &str,
    game_title: &str,
    game_key: &str,
    lookup: Option<GsaLookupEntry>,
    launcher_target: Option<LauncherTarget>,
    gsa_wrapper_active: bool,
    setup_label: Option<&str>,
    setup_command: Option<&str>,
    setup_note: Option<&str>,
    items: Vec<ProfileItem>,
    on_applied: impl Fn(ApplyDialogOutcome) + 'static,
) -> adw::Dialog {
    let dialog = adw::Dialog::builder()
        .title("Apply to GSA Launch Profile")
        .content_width(580)
        .content_height(640)
        .build();
    dialog.set_widget_name("gsa-apply-dialog");

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::builder().show_title(true).build();
    toolbar.add_top_bar(&header);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 16);
    content.set_margin_top(16);
    content.set_margin_bottom(20);
    content.set_margin_start(16);
    content.set_margin_end(16);

    // 1. Launcher wrapper setup: automated opt-in switches for Lutris/Heroic/Faugus,
    //    or manual one-time copy banner for Steam.
    let mut enable_launcher_row: Option<adw::SwitchRow> = None;
    let mut launcher_global_row: Option<adw::SwitchRow> = None;

    if !gsa_wrapper_active {
        if let Some(target) = &launcher_target {
            let l_name = target.launcher_name();
            let launcher_group = preferences_group(
                &format!("Enable gsa-run in {l_name}"),
                Some(&format!(
                    "GSA can add `gsa-run` to {l_name} automatically (saving a .bak backup) so applied settings take effect immediately."
                )),
            );
            let enable_row = adw::SwitchRow::builder()
                .title(format!("Also enable gsa-run in {l_name}"))
                .subtitle(format!(
                    "Updates {l_name}'s config for {game_title} so future launches load your GSA profiles automatically."
                ))
                .use_markup(false)
                .active(true)
                .build();
            enable_row.set_widget_name("gsa-enable-launcher");
            launcher_group.add(&enable_row);

            if target.supports_global() {
                let global_l_row = adw::SwitchRow::builder()
                    .title(format!("Apply to all {l_name} games (global)"))
                    .subtitle(format!(
                        "Set gsa-run once in {l_name}'s global defaults instead of only this game."
                    ))
                    .use_markup(false)
                    .active(false)
                    .build();
                global_l_row.set_widget_name("gsa-launcher-global");
                let global_w = global_l_row.downgrade();
                enable_row.connect_active_notify(move |r| {
                    if let Some(g) = global_w.upgrade() {
                        g.set_sensitive(r.is_active());
                    }
                });
                launcher_group.add(&global_l_row);
                launcher_global_row = Some(global_l_row);
            }
            enable_launcher_row = Some(enable_row);
            content.append(&launcher_group);

            if let Some(cmd) = setup_command {
                let manual_exp = expander("Or set up manually");
                let manual_body = gtk::Box::new(gtk::Orientation::Vertical, 6);
                manual_body.set_margin_top(6);
                if let Some(note) = setup_note {
                    manual_body.append(&label(note, "metadata"));
                }
                let copy_btn = gtk::Button::with_label(&format!("Copy `{cmd}`"));
                copy_btn.set_widget_name("gsa-copy-setup-command");
                copy_btn.set_halign(gtk::Align::Start);
                let payload = cmd.to_owned();
                copy_btn.connect_clicked(move |btn| {
                    btn.clipboard().set_text(&payload);
                    show_toast(btn, "Copied gsa-run setup command");
                    btn.announce(
                        "Copied gsa-run setup command",
                        gtk::AccessibleAnnouncementPriority::Medium,
                    );
                });
                manual_body.append(&copy_btn);
                manual_exp.set_child(Some(&manual_body));
                content.append(&manual_exp);
            }
        } else if let Some(cmd) = setup_command {
            let banner = gtk::Box::new(gtk::Orientation::Vertical, 8);
            banner.set_widget_name("gsa-setup-banner");
            banner.add_css_class("gsa-goverlay-notice");

            let heading_text = setup_label
                .map(|l| format!("One-time setup needed · {l}"))
                .unwrap_or_else(|| format!("One-time setup needed in {launcher}"));
            let headline = label(&heading_text, "caption-heading");
            banner.append(&headline);

            if let Some(note) = setup_note {
                banner.append(&label(note, "gsa-notice-body"));
            }

            let code_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
            code_box.add_css_class("gsa-code-block");
            let cmd_lbl = label(cmd, "monospace");
            cmd_lbl.set_selectable(true);
            code_box.append(&cmd_lbl);
            banner.append(&code_box);

            let copy_btn = gtk::Button::with_label("Copy setup command");
            copy_btn.set_widget_name("gsa-copy-setup-command");
            copy_btn.set_halign(gtk::Align::Start);
            let payload = cmd.to_owned();
            copy_btn.connect_clicked(move |btn| {
                btn.clipboard().set_text(&payload);
                show_toast(btn, "Copied gsa-run setup command");
                btn.announce(
                    "Copied gsa-run setup command",
                    gtk::AccessibleAnnouncementPriority::Medium,
                );
            });
            banner.append(&copy_btn);
            content.append(&banner);
        }
    }

    // 2. Settings selection list (each setting individually toggleable + All / None).
    let settings_group = preferences_group(
        "Settings to apply",
        Some(&format!(
            "Choose which recommendations to save for {game_title}."
        )),
    );
    let bulk_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let select_all_btn = gtk::Button::with_label("All");
    select_all_btn.add_css_class("flat");
    select_all_btn.set_widget_name("gsa-apply-select-all");
    let select_none_btn = gtk::Button::with_label("None");
    select_none_btn.add_css_class("flat");
    select_none_btn.set_widget_name("gsa-apply-select-none");
    bulk_box.append(&select_all_btn);
    bulk_box.append(&select_none_btn);
    settings_group.set_header_suffix(Some(&bulk_box));

    let mut item_toggles: Vec<(ProfileItem, adw::SwitchRow)> = Vec::with_capacity(items.len());
    for item in &items {
        let row = adw::SwitchRow::builder()
            .title(format_item_title(item))
            .subtitle(format_item_subtitle(item))
            .use_markup(false)
            .active(true)
            .build();
        row.set_widget_name(&format!("gsa-apply-item-{}", item.name));
        settings_group.add(&row);
        item_toggles.push((item.clone(), row));
    }
    content.append(&settings_group);

    // 3. Target profile scope controls (Global -> Per-Game inheritance; no copying needed!).
    let has_global_items = items
        .iter()
        .any(|it| it.scope == ProfileScopeAdvice::GlobalDefault);
    let has_game_items = items
        .iter()
        .any(|it| it.scope == ProfileScopeAdvice::PerGameOnly);

    let targets_group = preferences_group(
        "Target profiles",
        Some("Per-game profiles inherit your Global profile automatically — no copying required."),
    );
    let global_row = adw::SwitchRow::builder()
        .title("Global profile (all games)")
        .subtitle(
            "Save \"All games (global)\" items to global.json. Turn off to keep all changes on this game only.",
        )
        .use_markup(false)
        .active(has_global_items)
        .build();
    global_row.set_widget_name("gsa-target-global");
    targets_group.add(&global_row);

    let game_row = adw::SwitchRow::builder()
        .title(format!("Per-game profile ({game_title})"))
        .subtitle("Save game-specific overrides or unsets to this game's profile file.")
        .use_markup(false)
        .active(has_game_items || !has_global_items)
        .build();
    game_row.set_widget_name("gsa-target-game");
    targets_group.add(&game_row);
    content.append(&targets_group);

    // 4. Live diff preview + inline error display.
    let preview_group = preferences_group("Preview of changes", None);
    let preview_frame = gtk::Box::new(gtk::Orientation::Vertical, 4);
    preview_frame.add_css_class("gsa-code-block");
    let preview_label = label("", "monospace");
    preview_label.set_selectable(true);
    preview_label.set_widget_name("gsa-apply-preview");
    preview_frame.append(&preview_label);
    preview_group.add(&preview_frame);
    content.append(&preview_group);

    let error_label = label("", "error");
    error_label.set_visible(false);
    error_label.set_widget_name("gsa-apply-error");
    content.append(&error_label);

    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&content)
        .build();
    toolbar.set_content(Some(&scroller));

    // Bottom bar: Cancel + Apply
    let action_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    action_bar.set_margin_top(10);
    action_bar.set_margin_bottom(12);
    action_bar.set_margin_start(16);
    action_bar.set_margin_end(16);
    action_bar.set_halign(gtk::Align::End);

    let cancel_btn = gtk::Button::with_label("Cancel");
    cancel_btn.set_widget_name("gsa-apply-cancel");
    let apply_btn = gtk::Button::with_label("Apply");
    apply_btn.set_widget_name("gsa-apply-confirm");
    apply_btn.add_css_class("suggested-action");

    action_bar.append(&cancel_btn);
    action_bar.append(&apply_btn);
    toolbar.add_bottom_bar(&action_bar);
    let toast_overlay = adw::ToastOverlay::new();
    toast_overlay.set_child(Some(&toolbar));
    dialog.set_child(Some(&toast_overlay));

    // Shared state for live preview & apply button
    let store_rc = Rc::new(store);
    let game_key_rc = Rc::new(game_key.to_owned());
    let toggles_weak: Rc<Vec<(ProfileItem, glib::WeakRef<adw::SwitchRow>)>> = Rc::new(
        item_toggles
            .iter()
            .map(|(it, row)| (it.clone(), row.downgrade()))
            .collect(),
    );
    let current_plan: Rc<RefCell<Option<crate::launch_profile::GsaApplyPlan>>> =
        Rc::new(RefCell::new(None));
    let launcher_target_rc = Rc::new(launcher_target);
    let enable_launcher_w = enable_launcher_row.as_ref().map(adw::SwitchRow::downgrade);
    let launcher_global_w = launcher_global_row.as_ref().map(adw::SwitchRow::downgrade);

    let recompute: Rc<dyn Fn()> = {
        let store_rc = store_rc.clone();
        let game_key_rc = game_key_rc.clone();
        let toggles_weak = toggles_weak.clone();
        let global_w = global_row.downgrade();
        let game_w = game_row.downgrade();
        let preview_w = preview_label.downgrade();
        let error_w = error_label.downgrade();
        let apply_w = apply_btn.downgrade();
        let plan_slot = current_plan.clone();
        let l_target_rc = launcher_target_rc.clone();
        let l_enable_w = enable_launcher_w.clone();
        let l_global_w = launcher_global_w.clone();
        Rc::new(move || {
            let (Some(g_row), Some(p_row), Some(preview_lbl), Some(err_lbl), Some(apply_b)) = (
                global_w.upgrade(),
                game_w.upgrade(),
                preview_w.upgrade(),
                error_w.upgrade(),
                apply_w.upgrade(),
            ) else {
                return;
            };
            let write_global = g_row.is_active();
            let write_game = p_row.is_active();
            let enable_launcher = l_enable_w
                .as_ref()
                .and_then(glib::WeakRef::upgrade)
                .is_some_and(|r| r.is_active());
            let launcher_scope = if l_global_w
                .as_ref()
                .and_then(glib::WeakRef::upgrade)
                .is_some_and(|r| r.is_active())
            {
                LauncherWriteScope::Global
            } else {
                LauncherWriteScope::PerGame
            };

            let mut global_ops: Vec<ApplyOperation> = Vec::new();
            let mut game_ops: Vec<ApplyOperation> = Vec::new();

            for (item, row_w) in toggles_weak.iter() {
                if !row_w.upgrade().is_some_and(|r| r.is_active()) {
                    continue;
                }
                let Some(op) = item.to_apply_operation() else {
                    continue;
                };
                match item.scope {
                    ProfileScopeAdvice::GlobalDefault => {
                        if write_global {
                            global_ops.push(op);
                        } else if write_game {
                            // User turned off Global: route selected items cleanly to this game only.
                            game_ops.push(op);
                        }
                    }
                    ProfileScopeAdvice::PerGameOnly => {
                        if write_game {
                            game_ops.push(op);
                        }
                    }
                }
            }

            let launcher_preview = if enable_launcher && let Some(target) = l_target_rc.as_ref() {
                Some(preview_enable_gsa_run(target, launcher_scope))
            } else {
                None
            };

            let profile_wanted =
                (write_global || write_game) && (!global_ops.is_empty() || !game_ops.is_empty());

            if !profile_wanted && launcher_preview.is_none() {
                *plan_slot.borrow_mut() = None;
                preview_lbl.set_label(if !write_global && !write_game {
                    "Select at least one target profile above."
                } else {
                    "No settings selected for the enabled target profiles."
                });
                err_lbl.set_visible(false);
                apply_b.set_sensitive(false);
                return;
            }

            let mut preview_parts = Vec::new();
            if profile_wanted {
                match build_apply_plan(&store_rc, &game_key_rc, &global_ops, &game_ops) {
                    Ok(plan) => {
                        preview_parts.push(preview_apply_plan(&plan));
                        *plan_slot.borrow_mut() = Some(plan);
                    }
                    Err(err) => {
                        *plan_slot.borrow_mut() = None;
                        preview_lbl.set_label("");
                        err_lbl.set_label(&err);
                        err_lbl.set_visible(true);
                        apply_b.set_sensitive(false);
                        return;
                    }
                }
            } else {
                *plan_slot.borrow_mut() = None;
            }
            if let Some(lp) = launcher_preview {
                preview_parts.push(lp);
            }
            preview_lbl.set_label(&preview_parts.join("\n\n"));
            err_lbl.set_visible(false);
            apply_b.set_sensitive(true);
        })
    };

    // Wire All / None buttons
    {
        let toggles_all = toggles_weak.clone();
        let rec = recompute.clone();
        select_all_btn.connect_clicked(move |_| {
            for (_, w) in toggles_all.iter() {
                if let Some(row) = w.upgrade() {
                    row.set_active(true);
                }
            }
            rec();
        });
    }
    {
        let toggles_none = toggles_weak.clone();
        let rec = recompute.clone();
        select_none_btn.connect_clicked(move |_| {
            for (_, w) in toggles_none.iter() {
                if let Some(row) = w.upgrade() {
                    row.set_active(false);
                }
            }
            rec();
        });
    }

    for (_, row) in &item_toggles {
        let rec = recompute.clone();
        row.connect_active_notify(move |_| rec());
    }
    {
        let rec = recompute.clone();
        global_row.connect_active_notify(move |_| rec());
    }
    {
        let rec = recompute.clone();
        game_row.connect_active_notify(move |_| rec());
    }
    if let Some(row) = &enable_launcher_row {
        let rec = recompute.clone();
        row.connect_active_notify(move |_| rec());
    }
    if let Some(row) = &launcher_global_row {
        let rec = recompute.clone();
        row.connect_active_notify(move |_| rec());
    }

    {
        let dlg_w = dialog.downgrade();
        cancel_btn.connect_clicked(move |_| {
            if let Some(dlg) = dlg_w.upgrade() {
                dlg.close();
            }
        });
    }

    {
        let store_rc = store_rc.clone();
        let lookup_rc = Rc::new(lookup);
        let plan_slot = current_plan.clone();
        let l_target_rc = launcher_target_rc.clone();
        let l_enable_w = enable_launcher_w;
        let l_global_w = launcher_global_w;
        let err_w = error_label.downgrade();
        let cancel_w = cancel_btn.downgrade();
        let dlg_w = dialog.downgrade();
        let on_applied = Rc::new(on_applied);
        apply_btn.connect_clicked(move |btn| {
            let plan_opt = plan_slot.borrow().clone();
            let do_launcher = l_enable_w
                .as_ref()
                .and_then(glib::WeakRef::upgrade)
                .is_some_and(|r| r.is_active());
            let launcher_scope = if l_global_w
                .as_ref()
                .and_then(glib::WeakRef::upgrade)
                .is_some_and(|r| r.is_active())
            {
                LauncherWriteScope::Global
            } else {
                LauncherWriteScope::PerGame
            };

            if plan_opt.is_none() && !(do_launcher && l_target_rc.is_some()) {
                return;
            }

            btn.set_sensitive(false);
            if let Some(c) = cancel_w.upgrade() {
                c.set_sensitive(false);
            }

            let store_bg = (*store_rc).clone();
            let lookup_bg = (*lookup_rc).clone();
            let target_bg = do_launcher
                .then(|| l_target_rc.as_ref().as_ref().cloned())
                .flatten();
            let plan_slot_c = plan_slot.clone();
            let err_c = err_w.clone();
            let apply_c = btn.downgrade();
            let cancel_c = cancel_w.clone();
            let dlg_c = dlg_w.clone();
            let on_applied_c = on_applied.clone();

            glib::MainContext::default().spawn_local(async move {
                enum ApplyStepResult {
                    Done {
                        profile: Option<GsaApplyOutcome>,
                        launcher: Option<LauncherSetupOutcome>,
                    },
                    ProfileFailed(String),
                    LauncherFailedAfterProfile {
                        profile: Option<GsaApplyOutcome>,
                        error: String,
                    },
                }

                let res = gtk::gio::spawn_blocking(move || {
                    let profile_outcome = if let Some(plan) = plan_opt {
                        match apply_plan_with_lookup(&store_bg, &plan, lookup_bg.as_ref()) {
                            Ok(outcome) => Some(outcome),
                            Err(err) => return ApplyStepResult::ProfileFailed(err),
                        }
                    } else {
                        None
                    };

                    let launcher_outcome = if let Some(target) = target_bg {
                        match enable_gsa_run(&target, launcher_scope) {
                            Ok(outcome) => Some(outcome),
                            Err(error) => {
                                return ApplyStepResult::LauncherFailedAfterProfile {
                                    profile: profile_outcome,
                                    error,
                                };
                            }
                        }
                    } else {
                        None
                    };

                    ApplyStepResult::Done {
                        profile: profile_outcome,
                        launcher: launcher_outcome,
                    }
                })
                .await
                .unwrap_or_else(|e| ApplyStepResult::ProfileFailed(format!("Apply failed: {e:?}")));

                if let Some(a) = apply_c.upgrade() {
                    a.set_sensitive(true);
                }
                if let Some(c) = cancel_c.upgrade() {
                    c.set_sensitive(true);
                }

                match res {
                    ApplyStepResult::ProfileFailed(err) => {
                        if let Some(err_lbl) = err_c.upgrade() {
                            err_lbl.set_label(&err);
                            err_lbl.set_visible(true);
                        }
                    }
                    ApplyStepResult::LauncherFailedAfterProfile { profile, error } => {
                        let saved_profile = profile.is_some();
                        if saved_profile {
                            *plan_slot_c.borrow_mut() = None;
                            on_applied_c(ApplyDialogOutcome {
                                profile,
                                launcher: None,
                            });
                        }
                        if let Some(err_lbl) = err_c.upgrade() {
                            let msg = if saved_profile {
                                format!("Profile saved, but launcher setup failed: {error}")
                            } else {
                                error
                            };
                            err_lbl.set_label(&msg);
                            err_lbl.set_visible(true);
                        }
                        if let Some(a) = apply_c.upgrade()
                            && saved_profile
                        {
                            show_toast(&a, "Profile saved; launcher setup failed");
                        }
                    }
                    ApplyStepResult::Done { profile, launcher } => {
                        if profile.is_none() && launcher.is_none() {
                            return;
                        }
                        if let Some(dlg) = dlg_c.upgrade() {
                            dlg.close();
                        }
                        on_applied_c(ApplyDialogOutcome { profile, launcher });
                    }
                }
            });
        });
    }

    recompute();
    dialog
}

/// Present the **Manage GSA Launch Profiles** dialog using the standard XDG profile store.
pub(super) fn present_manager(
    parent: &impl IsA<gtk::Widget>,
    current_game_key: Option<&str>,
    current_game_title: Option<&str>,
    on_changed: impl Fn() + 'static,
) {
    present_manager_with_titles(
        parent,
        current_game_key,
        current_game_title,
        BTreeMap::new(),
        on_changed,
    );
}

/// Present the **Saved Per-Game Overrides & Global Profile** dialog with safe discovered game titles.
pub(super) fn present_manager_with_titles(
    parent: &impl IsA<gtk::Widget>,
    current_game_key: Option<&str>,
    current_game_title: Option<&str>,
    discovered_titles: BTreeMap<String, String>,
    on_changed: impl Fn() + 'static,
) {
    let store = match GsaProfileStore::from_environment() {
        Ok(s) => s,
        Err(err) => {
            show_toast(parent, &format!("GSA profile directory unavailable: {err}"));
            return;
        }
    };
    let dialog = open_manager_with_store_and_titles(
        store,
        current_game_key,
        current_game_title,
        discovered_titles,
        on_changed,
    );
    dialog.present(Some(parent));
}

/// Build the Manage GSA Launch Profiles dialog bound to an explicit store.
#[cfg(test)]
pub(super) fn open_manager_with_store(
    store: GsaProfileStore,
    current_game_key: Option<&str>,
    current_game_title: Option<&str>,
    on_changed: impl Fn() + 'static,
) -> adw::Dialog {
    open_manager_with_store_and_titles(
        store,
        current_game_key,
        current_game_title,
        BTreeMap::new(),
        on_changed,
    )
}

#[derive(Clone)]
struct ManagerCtx {
    store: Rc<GsaProfileStore>,
    current_game_key: Option<String>,
    current_game_title: Option<String>,
    discovered_titles: Rc<BTreeMap<String, String>>,
    on_changed: Rc<dyn Fn()>,
}

impl ManagerCtx {
    fn resolve_game_label(&self, id: &str) -> (String, Option<String>) {
        if self.current_game_key.as_deref() == Some(id) {
            let t = self
                .current_game_title
                .as_deref()
                .or_else(|| self.discovered_titles.get(id).map(String::as_str));
            if let Some(title) = t {
                return (format!("{title} (current game)"), Some(id.to_owned()));
            }
        }
        if let Some(title) = self.discovered_titles.get(id) {
            return (title.clone(), Some(id.to_owned()));
        }
        (id.to_owned(), None)
    }
}

pub(super) fn open_manager_with_store_and_titles(
    store: GsaProfileStore,
    current_game_key: Option<&str>,
    current_game_title: Option<&str>,
    discovered_titles: BTreeMap<String, String>,
    on_changed: impl Fn() + 'static,
) -> adw::Dialog {
    let dialog = adw::Dialog::builder()
        .title("Saved GSA Launch Profiles")
        .content_width(560)
        .content_height(600)
        .build();
    dialog.set_widget_name("gsa-manage-profiles-dialog");

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::builder().show_title(true).build();
    toolbar.add_top_bar(&header);

    let body = gtk::Box::new(gtk::Orientation::Vertical, 16);
    body.set_margin_top(16);
    body.set_margin_bottom(20);
    body.set_margin_start(16);
    body.set_margin_end(16);

    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&body)
        .build();
    toolbar.set_content(Some(&scroller));
    let toast_overlay = adw::ToastOverlay::new();
    toast_overlay.set_child(Some(&toolbar));
    dialog.set_child(Some(&toast_overlay));

    let ctx = ManagerCtx {
        store: Rc::new(store),
        current_game_key: current_game_key.map(str::to_owned),
        current_game_title: current_game_title.map(str::to_owned),
        discovered_titles: Rc::new(discovered_titles),
        on_changed: Rc::new(on_changed),
    };

    rebuild_manager_body(&body, &ctx);

    dialog
}

fn rebuild_manager_body(body: &gtk::Box, ctx: &ManagerCtx) {
    super::clear(body);

    // Global profile section
    let global_group = preferences_group(
        "Global profile (all games)",
        Some("Applies to every game launched through gsa-run unless overridden or unset per game."),
    );
    match ctx.store.load_global() {
        Ok(Some(profile)) => {
            populate_profile_group(&global_group, None, profile, body, ctx);
        }
        Ok(None) => {
            global_group.add(&super::action_row(
                "No global profile saved",
                Some("Open Global Profile from the Library or apply tweaks on any game to create one."),
            ));
        }
        Err(err) => {
            let row = super::action_row("Global profile is invalid", Some(&err));
            let del = delete_button("Delete corrupt global profile");
            let ctx_c = ctx.clone();
            let body_w = body.downgrade();
            del.connect_clicked(move |btn| match ctx_c.store.delete_global() {
                Ok(_) => {
                    (ctx_c.on_changed)();
                    if let Some(b) = body_w.upgrade() {
                        rebuild_manager_body(&b, &ctx_c);
                    }
                }
                Err(err) => {
                    show_toast(btn, &format!("Could not delete global profile: {err}"));
                }
            });
            row.add_suffix(&del);
            global_group.add(&row);
        }
    }
    body.append(&global_group);

    // Per-game profiles section
    let games_group = preferences_group(
        "Per-game profiles",
        Some("Overrides and unsets for individual games (inherits Global automatically)."),
    );
    match ctx.store.list_games() {
        Ok(ids) if ids.is_empty() => {
            games_group.add(&super::action_row(
                "No per-game profiles saved",
                Some("Game-specific overrides appear here after you apply them."),
            ));
        }
        Ok(ids) => {
            for id in ids {
                let (title, key_hint) = ctx.resolve_game_label(&id);
                match ctx.store.load_game(&id) {
                    Ok(Some(profile)) => {
                        let summary = match &key_hint {
                            Some(k) => format!("{} · {k}", format_profile_summary(&profile)),
                            None => format_profile_summary(&profile),
                        };
                        let exp = super::expander_row(&title, Some(&summary));
                        exp.set_widget_name(&format!("gsa-manage-game-{id}"));
                        populate_profile_expander(&exp, &id, key_hint, profile, body, ctx);
                        games_group.add(&exp);
                    }
                    Ok(None) => {}
                    Err(err) => {
                        let row =
                            super::action_row(&title, Some(&format!("Invalid profile: {err}")));
                        let del = delete_button("Delete corrupt profile");
                        let ctx_c = ctx.clone();
                        let body_w = body.downgrade();
                        let id_c = id.clone();
                        del.connect_clicked(move |btn| match ctx_c.store.delete_game(&id_c) {
                            Ok(_) => {
                                (ctx_c.on_changed)();
                                if let Some(b) = body_w.upgrade() {
                                    rebuild_manager_body(&b, &ctx_c);
                                }
                            }
                            Err(err) => {
                                show_toast(btn, &format!("Could not delete profile: {err}"));
                            }
                        });
                        row.add_suffix(&del);
                        games_group.add(&row);
                    }
                }
            }
        }
        Err(err) => {
            games_group.add(&super::action_row(
                "Could not list per-game profiles",
                Some(&err),
            ));
        }
    }
    body.append(&games_group);
}

fn format_profile_summary(profile: &GsaLaunchProfile) -> String {
    let state = if profile.enabled {
        "Enabled"
    } else {
        "Disabled"
    };
    let mut parts = Vec::new();
    if !profile.env.is_empty() {
        parts.push(format!("{} env", profile.env.len()));
    }
    if !profile.unset.is_empty() {
        parts.push(format!("{} unset", profile.unset.len()));
    }
    if !profile.wrappers.is_empty() {
        parts.push(format!("{} wrapper", profile.wrappers.len()));
    }
    if !profile.disable_wrappers.is_empty() {
        parts.push(format!(
            "{} disabled wrapper",
            profile.disable_wrappers.len()
        ));
    }
    if let Some(gs) = profile.gamescope.as_ref().filter(|g| !g.is_empty()) {
        parts.push(if gs.enabled == Some(false) {
            "Gamescope Off".to_owned()
        } else {
            "Gamescope".to_owned()
        });
    }
    if parts.is_empty() {
        format!("{state} · empty")
    } else {
        format!("{state} · {}", parts.join(" · "))
    }
}

fn delete_button(tooltip: &str) -> gtk::Button {
    let btn = gtk::Button::builder()
        .icon_name("user-trash-symbolic")
        .tooltip_text(tooltip)
        .valign(gtk::Align::Center)
        .build();
    btn.add_css_class("flat");
    btn
}

fn mutate_profile(
    store: &GsaProfileStore,
    game_id: Option<&str>,
    mutate: impl FnOnce(&mut GsaLaunchProfile),
) -> bool {
    let loaded = match game_id {
        Some(id) => store.load_game(id),
        None => store.load_global(),
    };
    let Ok(Some(mut profile)) = loaded else {
        return false;
    };
    mutate(&mut profile);
    match game_id {
        Some(id) => {
            if profile.is_empty() && profile.enabled {
                store.delete_game(id).is_ok()
            } else {
                store.save_game(id, &profile).is_ok()
            }
        }
        None => store.save_global(&profile).is_ok(),
    }
}

fn populate_profile_group(
    group: &adw::PreferencesGroup,
    game_id: Option<&str>,
    profile: GsaLaunchProfile,
    body: &gtk::Box,
    ctx: &ManagerCtx,
) {
    let enabled_row = adw::SwitchRow::builder()
        .title("Profile enabled")
        .use_markup(false)
        .active(profile.enabled)
        .build();
    {
        let ctx_c = ctx.clone();
        let id_c = game_id.map(str::to_owned);
        enabled_row.connect_active_notify(move |row| {
            let active = row.is_active();
            if mutate_profile(&ctx_c.store, id_c.as_deref(), |p| p.enabled = active) {
                (ctx_c.on_changed)();
            }
        });
    }
    group.add(&enabled_row);

    for (k, v) in &profile.env {
        let row = super::action_row(&format!("{k}={v}"), Some("Environment variable"));
        let rm = delete_button("Remove entry");
        let ctx_c = ctx.clone();
        let key_to_rm = k.clone();
        let id_c = game_id.map(str::to_owned);
        let body_w = body.downgrade();
        rm.connect_clicked(move |_| {
            if mutate_profile(&ctx_c.store, id_c.as_deref(), |p| {
                p.env.remove(&key_to_rm);
            }) {
                (ctx_c.on_changed)();
                if let Some(b) = body_w.upgrade() {
                    rebuild_manager_body(&b, &ctx_c);
                }
            }
        });
        row.add_suffix(&rm);
        group.add(&row);
    }

    for k in &profile.unset {
        let row = super::action_row(&format!("unset {k}"), Some("Unsets inherited variable"));
        let rm = delete_button("Remove unset");
        let ctx_c = ctx.clone();
        let key_to_rm = k.clone();
        let id_c = game_id.map(str::to_owned);
        let body_w = body.downgrade();
        rm.connect_clicked(move |_| {
            if mutate_profile(&ctx_c.store, id_c.as_deref(), |p| {
                p.unset.remove(&key_to_rm);
            }) {
                (ctx_c.on_changed)();
                if let Some(b) = body_w.upgrade() {
                    rebuild_manager_body(&b, &ctx_c);
                }
            }
        });
        row.add_suffix(&rm);
        group.add(&row);
    }

    for &w in &profile.wrappers {
        let row = super::action_row(w.binary_name(), Some("Wrapper"));
        let rm = delete_button("Remove wrapper");
        let ctx_c = ctx.clone();
        let id_c = game_id.map(str::to_owned);
        let body_w = body.downgrade();
        rm.connect_clicked(move |_| {
            if mutate_profile(&ctx_c.store, id_c.as_deref(), |p| {
                p.wrappers.retain(|existing| *existing != w);
            }) {
                (ctx_c.on_changed)();
                if let Some(b) = body_w.upgrade() {
                    rebuild_manager_body(&b, &ctx_c);
                }
            }
        });
        row.add_suffix(&rm);
        group.add(&row);
    }

    if let Some(gs) = profile.gamescope.as_ref().filter(|g| !g.is_empty()) {
        let title = if gs.enabled == Some(false) {
            "Gamescope disabled (override)".to_owned()
        } else {
            gs.display_command()
        };
        let sub = if gs.enabled == Some(true) {
            "Gamescope compositor (enabled globally)"
        } else {
            "Gamescope defaults (off until enabled per game)"
        };
        let row = super::action_row(&title, Some(sub));
        let rm = delete_button("Clear Gamescope configuration");
        let ctx_c = ctx.clone();
        let id_c = game_id.map(str::to_owned);
        let body_w = body.downgrade();
        rm.connect_clicked(move |_| {
            if mutate_profile(&ctx_c.store, id_c.as_deref(), |p| {
                p.gamescope = None;
            }) {
                (ctx_c.on_changed)();
                if let Some(b) = body_w.upgrade() {
                    rebuild_manager_body(&b, &ctx_c);
                }
            }
        });
        row.add_suffix(&rm);
        group.add(&row);
    }

    let del_row = super::action_row(
        "Delete global profile",
        Some("Removes global.json cleanly."),
    );
    let del_btn = gtk::Button::with_label("Delete");
    del_btn.add_css_class("destructive-action");
    del_btn.set_valign(gtk::Align::Center);
    del_btn.set_widget_name("gsa-delete-global-profile");
    let ctx_c = ctx.clone();
    let body_w = body.downgrade();
    del_btn.connect_clicked(move |btn| {
        let backup = ctx_c.store.load_global().ok().flatten();
        match ctx_c.store.delete_global() {
            Ok(_) => {
                (ctx_c.on_changed)();
                if let Some(b) = body_w.upgrade() {
                    rebuild_manager_body(&b, &ctx_c);
                    if let Some(saved) = backup {
                        let ctx_u = ctx_c.clone();
                        let b_u = b.downgrade();
                        show_undo_toast(&b, "Deleted Global profile", move || {
                            let store_u = (*ctx_u.store).clone();
                            let saved_u = saved.clone();
                            let ctx_done = ctx_u.clone();
                            let b_done = b_u.clone();
                            glib::MainContext::default().spawn_local(async move {
                                let res =
                                    gtk::gio::spawn_blocking(move || store_u.save_global(&saved_u))
                                        .await
                                        .unwrap_or_else(|e| Err(format!("Restore failed: {e:?}")));
                                if res.is_ok() {
                                    (ctx_done.on_changed)();
                                    if let Some(body) = b_done.upgrade() {
                                        rebuild_manager_body(&body, &ctx_done);
                                        show_toast(&body, "Restored Global profile");
                                    }
                                }
                            });
                        });
                    }
                }
            }
            Err(err) => {
                show_toast(btn, &format!("Could not delete global profile: {err}"));
            }
        }
    });
    del_row.add_suffix(&del_btn);
    group.add(&del_row);
}

fn populate_profile_expander(
    exp: &adw::ExpanderRow,
    game_id: &str,
    key_hint: Option<String>,
    profile: GsaLaunchProfile,
    body: &gtk::Box,
    ctx: &ManagerCtx,
) {
    let enabled_row = adw::SwitchRow::builder()
        .title("Profile enabled")
        .use_markup(false)
        .active(profile.enabled)
        .build();
    {
        let ctx_c = ctx.clone();
        let id_c = game_id.to_owned();
        let exp_w = exp.downgrade();
        let body_w = body.downgrade();
        enabled_row.connect_active_notify(move |row| {
            let active = row.is_active();
            if mutate_profile(&ctx_c.store, Some(&id_c), |p| p.enabled = active) {
                (ctx_c.on_changed)();
                match ctx_c.store.load_game(&id_c) {
                    Ok(Some(updated)) => {
                        if let Some(exp_u) = exp_w.upgrade() {
                            let summary = match &key_hint {
                                Some(k) => format!("{} · {k}", format_profile_summary(&updated)),
                                None => format_profile_summary(&updated),
                            };
                            exp_u.set_subtitle(&summary);
                        }
                    }
                    Ok(None) => {
                        if let Some(b) = body_w.upgrade() {
                            rebuild_manager_body(&b, &ctx_c);
                        }
                    }
                    Err(_) => {}
                }
            }
        });
    }
    exp.add_row(&enabled_row);

    for (k, v) in &profile.env {
        let row = super::action_row(&format!("{k}={v}"), Some("Environment override"));
        let rm = delete_button("Remove entry");
        let ctx_c = ctx.clone();
        let key_to_rm = k.clone();
        let id_c = game_id.to_owned();
        let body_w = body.downgrade();
        rm.connect_clicked(move |_| {
            if mutate_profile(&ctx_c.store, Some(&id_c), |p| {
                p.env.remove(&key_to_rm);
            }) {
                (ctx_c.on_changed)();
                if let Some(b) = body_w.upgrade() {
                    rebuild_manager_body(&b, &ctx_c);
                }
            }
        });
        row.add_suffix(&rm);
        exp.add_row(&row);
    }

    for k in &profile.unset {
        let row = super::action_row(&format!("unset {k}"), Some("Unsets inherited variable"));
        let rm = delete_button("Remove unset");
        let ctx_c = ctx.clone();
        let key_to_rm = k.clone();
        let id_c = game_id.to_owned();
        let body_w = body.downgrade();
        rm.connect_clicked(move |_| {
            if mutate_profile(&ctx_c.store, Some(&id_c), |p| {
                p.unset.remove(&key_to_rm);
            }) {
                (ctx_c.on_changed)();
                if let Some(b) = body_w.upgrade() {
                    rebuild_manager_body(&b, &ctx_c);
                }
            }
        });
        row.add_suffix(&rm);
        exp.add_row(&row);
    }

    for &w in &profile.wrappers {
        let row = super::action_row(w.binary_name(), Some("Wrapper"));
        let rm = delete_button("Remove wrapper");
        let ctx_c = ctx.clone();
        let id_c = game_id.to_owned();
        let body_w = body.downgrade();
        rm.connect_clicked(move |_| {
            if mutate_profile(&ctx_c.store, Some(&id_c), |p| {
                p.wrappers.retain(|existing| *existing != w);
            }) {
                (ctx_c.on_changed)();
                if let Some(b) = body_w.upgrade() {
                    rebuild_manager_body(&b, &ctx_c);
                }
            }
        });
        row.add_suffix(&rm);
        exp.add_row(&row);
    }

    for &w in &profile.disable_wrappers {
        let row = super::action_row(
            &format!("disable {}", w.binary_name()),
            Some("Disables inherited wrapper"),
        );
        let rm = delete_button("Remove override");
        let ctx_c = ctx.clone();
        let id_c = game_id.to_owned();
        let body_w = body.downgrade();
        rm.connect_clicked(move |_| {
            if mutate_profile(&ctx_c.store, Some(&id_c), |p| {
                p.disable_wrappers.remove(&w);
            }) {
                (ctx_c.on_changed)();
                if let Some(b) = body_w.upgrade() {
                    rebuild_manager_body(&b, &ctx_c);
                }
            }
        });
        row.add_suffix(&rm);
        exp.add_row(&row);
    }

    if let Some(gs) = profile.gamescope.as_ref().filter(|g| !g.is_empty()) {
        let title = if gs.enabled == Some(false) {
            "Gamescope disabled (override)".to_owned()
        } else {
            gs.display_command()
        };
        let sub = if gs.enabled == Some(false) {
            "Disables inherited Global Gamescope"
        } else {
            "Gamescope compositor override"
        };
        let row = super::action_row(&title, Some(sub));
        let rm = delete_button("Remove Gamescope override");
        let ctx_c = ctx.clone();
        let id_c = game_id.to_owned();
        let body_w = body.downgrade();
        rm.connect_clicked(move |_| {
            if mutate_profile(&ctx_c.store, Some(&id_c), |p| {
                p.gamescope = None;
            }) {
                (ctx_c.on_changed)();
                if let Some(b) = body_w.upgrade() {
                    rebuild_manager_body(&b, &ctx_c);
                }
            }
        });
        row.add_suffix(&rm);
        exp.add_row(&row);
    }

    let del_row = super::action_row(
        "Delete per-game profile",
        Some("Removes this game's JSON override file."),
    );
    let del_btn = gtk::Button::with_label("Delete");
    del_btn.add_css_class("destructive-action");
    del_btn.set_valign(gtk::Align::Center);
    del_btn.set_widget_name(&format!("gsa-delete-game-{game_id}"));
    let ctx_c = ctx.clone();
    let id_c = game_id.to_owned();
    let body_w = body.downgrade();
    del_btn.connect_clicked(move |btn| {
        let backup = ctx_c.store.load_game(&id_c).ok().flatten();
        match ctx_c.store.delete_game(&id_c) {
            Ok(_) => {
                (ctx_c.on_changed)();
                if let Some(b) = body_w.upgrade() {
                    rebuild_manager_body(&b, &ctx_c);
                    if let Some(saved) = backup {
                        let ctx_u = ctx_c.clone();
                        let id_u = id_c.clone();
                        let b_u = b.downgrade();
                        show_undo_toast(&b, "Deleted per-game profile", move || {
                            let store_u = (*ctx_u.store).clone();
                            let id_r = id_u.clone();
                            let saved_u = saved.clone();
                            let ctx_done = ctx_u.clone();
                            let b_done = b_u.clone();
                            glib::MainContext::default().spawn_local(async move {
                                let res = gtk::gio::spawn_blocking(move || {
                                    store_u.save_game(&id_r, &saved_u)
                                })
                                .await
                                .unwrap_or_else(|e| Err(format!("Restore failed: {e:?}")));
                                if res.is_ok() {
                                    (ctx_done.on_changed)();
                                    if let Some(body) = b_done.upgrade() {
                                        rebuild_manager_body(&body, &ctx_done);
                                        show_toast(&body, "Restored per-game profile");
                                    }
                                }
                            });
                        });
                    }
                }
            }
            Err(err) => {
                show_toast(btn, &format!("Could not delete profile: {err}"));
            }
        }
    });
    del_row.add_suffix(&del_btn);
    exp.add_row(&del_row);
}

/// Context for the unified **Review & Apply** sheet driven by `StagedProfileDraft`.
#[derive(Clone, Debug)]
pub(super) struct StagedReviewContext {
    pub launcher: String,
    pub game_title: Option<String>,
    pub game_key: Option<String>,
    pub lookup: Option<GsaLookupEntry>,
    pub launcher_target: Option<LauncherTarget>,
    pub gsa_wrapper_active: bool,
    pub setup_label: Option<String>,
    pub setup_command: Option<String>,
    pub setup_note: Option<String>,
}

/// Present the unified **Review & Apply** sheet for staged `TweaksView` edits using the XDG store.
pub(super) fn present_staged(
    parent: &impl IsA<gtk::Widget>,
    ctx: StagedReviewContext,
    draft: StagedProfileDraft,
    on_applied: impl Fn(ApplyDialogOutcome) + 'static,
) {
    let store = match GsaProfileStore::from_environment() {
        Ok(s) => s,
        Err(err) => {
            show_toast(parent, &format!("GSA profile directory unavailable: {err}"));
            return;
        }
    };
    let dialog = open_staged_with_store(store, ctx, draft, on_applied);
    dialog.present(Some(parent));
}

#[derive(Clone)]
struct StagedRowItem {
    op: ApplyOperation,
    initial_global: bool,
    scope_movable: bool,
}

fn describe_op(op: &ApplyOperation) -> (String, &'static str) {
    match op {
        ApplyOperation::SetEnv { key, value } => {
            (format!("{key}={value}"), "Set environment variable")
        }
        ApplyOperation::RemoveEnv { key } => (
            format!("unset {key}"),
            "Explicitly unset (overrides Global / outer)",
        ),
        ApplyOperation::ClearEnv { key } => {
            (format!("clear {key}"), "Remove override (inherit Global)")
        }
        ApplyOperation::EnableWrapper { wrapper } => (
            format!("enable {}", wrapper.binary_name()),
            "Enable wrapper",
        ),
        ApplyOperation::DisableWrapper { wrapper } => (
            format!("disable {}", wrapper.binary_name()),
            "Disable inherited wrapper",
        ),
        ApplyOperation::ClearWrapper { wrapper } => (
            format!("clear {}", wrapper.binary_name()),
            "Remove wrapper override (inherit Global)",
        ),
        ApplyOperation::SetProfileEnabled { enabled } => (
            if *enabled {
                "Resume profile (enabled)".into()
            } else {
                "Pause profile (disabled)".into()
            },
            "Profile active switch",
        ),
        ApplyOperation::SetGamescope(cfg) => (
            match cfg.enabled {
                Some(true) => cfg.display_command(),
                Some(false) => "Disable Gamescope".into(),
                None => format!("Gamescope defaults ({})", cfg.display_command()),
            },
            "Update Gamescope configuration",
        ),
        ApplyOperation::ClearGamescope => (
            "Clear Gamescope overrides".into(),
            "Remove Gamescope settings (inherit Global)",
        ),
    }
}

/// Build the unified **Review & Apply** dialog for staged catalog edits (Global-only or Per-Game).
pub(super) fn open_staged_with_store(
    store: GsaProfileStore,
    ctx: StagedReviewContext,
    draft: StagedProfileDraft,
    on_applied: impl Fn(ApplyDialogOutcome) + 'static,
) -> adw::Dialog {
    let has_game = ctx.game_key.is_some();
    let dialog_title = if let Some(t) = &ctx.game_title {
        format!("Review & Apply · {t}")
    } else {
        "Review & Apply · Global Profile".into()
    };
    let dialog = adw::Dialog::builder()
        .title(&dialog_title)
        .content_width(600)
        .content_height(660)
        .build();
    dialog.set_widget_name("gsa-staged-apply-dialog");

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::builder().show_title(true).build();
    toolbar.add_top_bar(&header);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
    content.set_margin_top(16);
    content.set_margin_bottom(20);
    content.set_margin_start(16);
    content.set_margin_end(16);

    // 1. Launcher readiness section (when in game mode and gsa-run is not yet active)
    let mut enable_launcher_row: Option<adw::SwitchRow> = None;
    let mut launcher_global_row: Option<adw::SwitchRow> = None;
    if has_game && !ctx.gsa_wrapper_active {
        if let Some(target) = &ctx.launcher_target {
            let l_name = target.launcher_name();
            let setup_group = preferences_group(
                "Launcher setup (gsa-run)",
                Some(
                    "Automatically wire gsa-run into your launcher config (atomic edit with .bak backup).",
                ),
            );
            let enable_row = adw::SwitchRow::builder()
                .title(format!("Also enable gsa-run in {l_name}"))
                .subtitle(format!(
                    "Adds gsa-run to {l_name} so your GSA profiles take effect automatically on launch."
                ))
                .use_markup(false)
                .active(true)
                .build();
            enable_row.set_widget_name("gsa-enable-launcher");
            setup_group.add(&enable_row);

            if target.supports_global() {
                let global_l_row = adw::SwitchRow::builder()
                    .title(format!("Apply to all {l_name} games (global)"))
                    .subtitle(format!(
                        "Writes to {l_name}'s global default instead of only this game."
                    ))
                    .use_markup(false)
                    .active(false)
                    .build();
                global_l_row.set_widget_name("gsa-launcher-global");
                setup_group.add(&global_l_row);
                let g_weak = global_l_row.downgrade();
                enable_row.connect_active_notify(move |r| {
                    if let Some(g) = g_weak.upgrade() {
                        g.set_sensitive(r.is_active());
                    }
                });
                launcher_global_row = Some(global_l_row);
            }
            enable_launcher_row = Some(enable_row);
            content.append(&setup_group);
        } else if let Some(cmd) = &ctx.setup_command {
            let banner = gtk::Box::new(gtk::Orientation::Vertical, 6);
            banner.set_widget_name("gsa-setup-banner");
            banner.add_css_class("gsa-goverlay-notice");
            let head = label(
                &format!(
                    "One-time {} setup required for gsa-run to take effect",
                    ctx.launcher
                ),
                "gsa-goverlay-notice-text",
            );
            head.add_css_class("heading");
            banner.append(&head);
            if let Some(lbl) = &ctx.setup_label {
                banner.append(&label(lbl, "caption"));
            }
            if let Some(note) = &ctx.setup_note {
                banner.append(&label(note, "gsa-goverlay-notice-text"));
            }
            let cmd_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let cmd_display = crate::launch_profile::display_compact_command(cmd);
            let cmd_lbl = label(&cmd_display, "monospace");
            cmd_lbl.set_selectable(true);
            cmd_lbl.set_hexpand(true);
            let copy_btn = gtk::Button::with_label("Copy setup command");
            copy_btn.set_widget_name("gsa-dialog-copy-setup");
            copy_btn.add_css_class("gsa-goverlay-notice-btn");
            let cmd_copy = cmd.clone();
            copy_btn.connect_clicked(move |btn| {
                btn.clipboard().set_text(&cmd_copy);
                show_toast(btn, "Copied gsa-run setup command");
            });
            cmd_row.append(&cmd_lbl);
            cmd_row.append(&copy_btn);
            banner.append(&cmd_row);
            content.append(&banner);
        }
    }

    // 2. Staged changes with optional per-item Global <-> This game scope toggle pills
    let (global_ops_in, game_ops_in) = draft.to_apply_operations();
    let mut staged_items: Vec<StagedRowItem> = Vec::new();
    for op in global_ops_in {
        let movable = has_game
            && matches!(
                op,
                ApplyOperation::SetEnv { .. } | ApplyOperation::EnableWrapper { .. }
            );
        staged_items.push(StagedRowItem {
            op,
            initial_global: true,
            scope_movable: movable,
        });
    }
    for op in game_ops_in {
        let movable = has_game
            && matches!(
                op,
                ApplyOperation::SetEnv { .. } | ApplyOperation::EnableWrapper { .. }
            );
        staged_items.push(StagedRowItem {
            op,
            initial_global: false,
            scope_movable: movable,
        });
    }

    let changes_group = preferences_group(
        "Staged profile changes",
        Some(if has_game {
            "Review every change below. Use the Global / This game pill to move set values between profiles."
        } else {
            "Review every change to your Global Launch Profile before saving."
        }),
    );

    let mut scope_controls: Vec<(
        ApplyOperation,
        bool,
        Option<glib::WeakRef<gtk::ToggleButton>>,
    )> = Vec::new();
    for item in &staged_items {
        let (title, subtitle) = describe_op(&item.op);
        let row = super::action_row(&title, Some(subtitle));
        if item.scope_movable {
            let toggle_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            toggle_box.add_css_class("linked");
            toggle_box.add_css_class("gsa-mode-toggle");
            toggle_box.set_valign(gtk::Align::Center);
            let global_btn = gtk::ToggleButton::with_label("Global");
            let game_btn = gtk::ToggleButton::with_label("This game");
            game_btn.set_group(Some(&global_btn));
            global_btn.set_active(item.initial_global);
            game_btn.set_active(!item.initial_global);
            toggle_box.append(&global_btn);
            toggle_box.append(&game_btn);
            row.add_suffix(&toggle_box);
            scope_controls.push((
                item.op.clone(),
                item.initial_global,
                Some(global_btn.downgrade()),
            ));
        } else {
            let scope_badge = label(
                if item.initial_global {
                    "Global"
                } else {
                    "This game"
                },
                "gsa-scope-pill",
            );
            scope_badge.add_css_class(if item.initial_global {
                "gsa-accent"
            } else {
                "gsa-neutral"
            });
            scope_badge.set_valign(gtk::Align::Center);
            scope_badge.set_wrap(false);
            row.add_suffix(&scope_badge);
            scope_controls.push((item.op.clone(), item.initial_global, None));
        }
        changes_group.add(&row);
    }
    if staged_items.is_empty() {
        changes_group.add(&super::action_row(
            "No profile changes staged",
            Some("You can still enable gsa-run in your launcher above."),
        ));
    }
    content.append(&changes_group);

    // 3. Exact file diff preview + .bak guarantee
    let preview_group = preferences_group(
        "Exact files to update (.bak backup saved automatically)",
        None,
    );
    let preview_frame = gtk::Box::new(gtk::Orientation::Vertical, 4);
    preview_frame.add_css_class("gsa-code-block");
    let preview_label = label("", "monospace");
    preview_label.set_selectable(true);
    preview_label.set_widget_name("gsa-staged-preview");
    preview_frame.append(&preview_label);
    preview_group.add(&preview_frame);
    content.append(&preview_group);

    let error_label = label("", "error");
    error_label.set_visible(false);
    error_label.set_widget_name("gsa-staged-error");
    content.append(&error_label);

    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&content)
        .build();
    toolbar.set_content(Some(&scroller));

    let action_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    action_bar.set_margin_top(10);
    action_bar.set_margin_bottom(12);
    action_bar.set_margin_start(16);
    action_bar.set_margin_end(16);
    action_bar.set_halign(gtk::Align::End);

    let cancel_btn = gtk::Button::with_label("Cancel");
    let confirm_btn = gtk::Button::with_label("Confirm & Save");
    confirm_btn.set_widget_name("gsa-staged-confirm");
    confirm_btn.add_css_class("suggested-action");
    action_bar.append(&cancel_btn);
    action_bar.append(&confirm_btn);
    toolbar.add_bottom_bar(&action_bar);
    let toast_overlay = adw::ToastOverlay::new();
    toast_overlay.set_child(Some(&toolbar));
    dialog.set_child(Some(&toast_overlay));

    let store_rc = Rc::new(store);
    let ctx_rc = Rc::new(ctx);
    let controls_rc = Rc::new(scope_controls);
    let current_plan: Rc<RefCell<Option<GsaApplyPlan>>> = Rc::new(RefCell::new(None));
    let enable_launcher_w = enable_launcher_row.as_ref().map(adw::SwitchRow::downgrade);
    let launcher_global_w = launcher_global_row.as_ref().map(adw::SwitchRow::downgrade);

    let recompute: Rc<dyn Fn()> = {
        let store_rc = store_rc.clone();
        let ctx_rc = ctx_rc.clone();
        let controls_rc = controls_rc.clone();
        let plan_slot = current_plan.clone();
        let preview_w = preview_label.downgrade();
        let error_w = error_label.downgrade();
        let confirm_w = confirm_btn.downgrade();
        let l_enable_w = enable_launcher_w.clone();
        let l_global_w = launcher_global_w.clone();
        Rc::new(move || {
            let (Some(preview_lbl), Some(err_lbl), Some(confirm_b)) =
                (preview_w.upgrade(), error_w.upgrade(), confirm_w.upgrade())
            else {
                return;
            };
            let mut g_ops = Vec::new();
            let mut p_ops = Vec::new();
            for (op, default_global, toggle_w) in controls_rc.iter() {
                let to_global = toggle_w
                    .as_ref()
                    .and_then(glib::WeakRef::upgrade)
                    .map_or(*default_global, |b| b.is_active());
                if to_global {
                    g_ops.push(op.clone());
                } else {
                    p_ops.push(op.clone());
                }
            }
            let do_launcher = l_enable_w
                .as_ref()
                .and_then(glib::WeakRef::upgrade)
                .is_some_and(|r| r.is_active());
            let l_scope = if l_global_w
                .as_ref()
                .and_then(glib::WeakRef::upgrade)
                .is_some_and(|r| r.is_active())
            {
                LauncherWriteScope::Global
            } else {
                LauncherWriteScope::PerGame
            };
            let launcher_preview = if do_launcher && let Some(target) = &ctx_rc.launcher_target {
                Some(preview_enable_gsa_run(target, l_scope))
            } else {
                None
            };

            let mut parts = Vec::new();
            if !g_ops.is_empty() || !p_ops.is_empty() {
                let plan_res = if let Some(key) = &ctx_rc.game_key {
                    build_apply_plan(&store_rc, key, &g_ops, &p_ops)
                } else {
                    build_global_apply_plan(&store_rc, &g_ops)
                };
                match plan_res {
                    Ok(plan) => {
                        parts.push(preview_apply_plan(&plan));
                        *plan_slot.borrow_mut() = Some(plan);
                    }
                    Err(err) => {
                        *plan_slot.borrow_mut() = None;
                        preview_lbl.set_label("");
                        err_lbl.set_label(&err);
                        err_lbl.set_visible(true);
                        confirm_b.set_sensitive(false);
                        return;
                    }
                }
            } else {
                *plan_slot.borrow_mut() = None;
            }
            if let Some(lp) = launcher_preview {
                parts.push(lp);
            }
            if parts.is_empty() {
                preview_lbl.set_label("No changes to write.");
                err_lbl.set_visible(false);
                confirm_b.set_sensitive(false);
            } else {
                preview_lbl.set_label(&parts.join("\n\n"));
                err_lbl.set_visible(false);
                confirm_b.set_sensitive(true);
            }
        })
    };

    for (_, _, toggle_w) in controls_rc.iter() {
        if let Some(btn) = toggle_w.as_ref().and_then(glib::WeakRef::upgrade) {
            let rec = recompute.clone();
            btn.connect_toggled(move |_| rec());
        }
    }
    if let Some(row) = &enable_launcher_row {
        let rec = recompute.clone();
        row.connect_active_notify(move |_| rec());
    }
    if let Some(row) = &launcher_global_row {
        let rec = recompute.clone();
        row.connect_active_notify(move |_| rec());
    }
    {
        let dlg_w = dialog.downgrade();
        cancel_btn.connect_clicked(move |_| {
            if let Some(dlg) = dlg_w.upgrade() {
                dlg.close();
            }
        });
    }
    {
        let store_rc = store_rc.clone();
        let ctx_rc = ctx_rc.clone();
        let plan_slot = current_plan.clone();
        let l_enable_w = enable_launcher_w;
        let l_global_w = launcher_global_w;
        let err_w = error_label.downgrade();
        let cancel_w = cancel_btn.downgrade();
        let dlg_w = dialog.downgrade();
        let on_applied = Rc::new(on_applied);
        confirm_btn.connect_clicked(move |btn| {
            let plan_opt = plan_slot.borrow().clone();
            let do_launcher = l_enable_w
                .as_ref()
                .and_then(glib::WeakRef::upgrade)
                .is_some_and(|r| r.is_active());
            let l_scope = if l_global_w
                .as_ref()
                .and_then(glib::WeakRef::upgrade)
                .is_some_and(|r| r.is_active())
            {
                LauncherWriteScope::Global
            } else {
                LauncherWriteScope::PerGame
            };

            if plan_opt.is_none() && !(do_launcher && ctx_rc.launcher_target.is_some()) {
                return;
            }

            btn.set_sensitive(false);
            if let Some(c) = cancel_w.upgrade() {
                c.set_sensitive(false);
            }

            let store_bg = (*store_rc).clone();
            let lookup_bg = ctx_rc.lookup.clone();
            let target_bg = do_launcher
                .then(|| ctx_rc.launcher_target.clone())
                .flatten();
            let plan_slot_c = plan_slot.clone();
            let err_c = err_w.clone();
            let confirm_c = btn.downgrade();
            let cancel_c = cancel_w.clone();
            let dlg_c = dlg_w.clone();
            let on_applied_c = on_applied.clone();

            glib::MainContext::default().spawn_local(async move {
                enum StagedApplyStepResult {
                    Done {
                        profile: Option<GsaApplyOutcome>,
                        launcher: Option<LauncherSetupOutcome>,
                    },
                    ProfileFailed(String),
                    LauncherFailedAfterProfile {
                        profile: Option<GsaApplyOutcome>,
                        error: String,
                    },
                }

                let res = gtk::gio::spawn_blocking(move || {
                    let profile_outcome = if let Some(plan) = plan_opt {
                        match apply_plan_with_lookup(&store_bg, &plan, lookup_bg.as_ref()) {
                            Ok(out) => Some(out),
                            Err(err) => return StagedApplyStepResult::ProfileFailed(err),
                        }
                    } else {
                        None
                    };

                    let launcher_outcome = if let Some(target) = target_bg {
                        match enable_gsa_run(&target, l_scope) {
                            Ok(out) => Some(out),
                            Err(error) => {
                                return StagedApplyStepResult::LauncherFailedAfterProfile {
                                    profile: profile_outcome,
                                    error,
                                };
                            }
                        }
                    } else {
                        None
                    };

                    StagedApplyStepResult::Done {
                        profile: profile_outcome,
                        launcher: launcher_outcome,
                    }
                })
                .await
                .unwrap_or_else(|e| {
                    StagedApplyStepResult::ProfileFailed(format!("Apply failed: {e:?}"))
                });

                if let Some(c) = confirm_c.upgrade() {
                    c.set_sensitive(true);
                }
                if let Some(c) = cancel_c.upgrade() {
                    c.set_sensitive(true);
                }

                match res {
                    StagedApplyStepResult::ProfileFailed(err) => {
                        if let Some(lbl) = err_c.upgrade() {
                            lbl.set_label(&err);
                            lbl.set_visible(true);
                        }
                    }
                    StagedApplyStepResult::LauncherFailedAfterProfile { profile, error } => {
                        let saved_profile = profile.is_some();
                        if saved_profile {
                            *plan_slot_c.borrow_mut() = None;
                            on_applied_c(ApplyDialogOutcome {
                                profile,
                                launcher: None,
                            });
                        }
                        if let Some(lbl) = err_c.upgrade() {
                            let msg = if saved_profile {
                                format!("Profile saved, but launcher setup failed: {error}")
                            } else {
                                error
                            };
                            lbl.set_label(&msg);
                            lbl.set_visible(true);
                        }
                        if let Some(c) = confirm_c.upgrade()
                            && saved_profile
                        {
                            show_toast(&c, "Profile saved; launcher setup failed");
                        }
                    }
                    StagedApplyStepResult::Done { profile, launcher } => {
                        if profile.is_none() && launcher.is_none() {
                            return;
                        }
                        if let Some(dlg) = dlg_c.upgrade() {
                            dlg.close();
                        }
                        on_applied_c(ApplyDialogOutcome { profile, launcher });
                    }
                }
            });
        });
    }

    recompute();
    dialog
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamescope_profile::GsaGamescopeConfig;

    #[test]
    fn format_profile_summary_includes_gamescope_and_mutate_deletes_empty_enabled_game() {
        let mut profile = GsaLaunchProfile::new_empty();
        profile.gamescope = Some(GsaGamescopeConfig {
            enabled: Some(true),
            output_width: Some(3840),
            output_height: Some(2160),
            ..Default::default()
        });
        assert_eq!(format_profile_summary(&profile), "Enabled · Gamescope");

        let mut off = GsaLaunchProfile::new_empty();
        off.gamescope = Some(GsaGamescopeConfig {
            enabled: Some(false),
            ..Default::default()
        });
        assert_eq!(format_profile_summary(&off), "Enabled · Gamescope Off");

        // Clearing the last item on an enabled per-game profile deletes its JSON file.
        let tmp = tempfile::tempdir().unwrap();
        let store = GsaProfileStore::with_root(tmp.path().join("launch"));
        let game_id = "steam-native-100-0123456789ab";
        store.save_game(game_id, &profile).unwrap();
        assert!(store.load_game(game_id).unwrap().is_some());
        assert!(mutate_profile(&store, Some(game_id), |p| {
            p.gamescope = None;
        }));
        assert!(store.load_game(game_id).unwrap().is_none());

        // Disabled empty profile is kept so the paused state isn't silently lost.
        let mut paused = GsaLaunchProfile::new_empty();
        paused.enabled = false;
        paused.env.insert("PROTON_USE_NTSYNC".into(), "1".into());
        store.save_game(game_id, &paused).unwrap();
        assert!(mutate_profile(&store, Some(game_id), |p| {
            p.env.remove("PROTON_USE_NTSYNC");
        }));
        let remaining = store.load_game(game_id).unwrap().unwrap();
        assert!(!remaining.enabled);
        assert!(remaining.is_empty());

        // Toggling enabled=true on an empty profile deletes it cleanly.
        assert!(mutate_profile(&store, Some(game_id), |p| {
            p.enabled = true;
        }));
        assert!(store.load_game(game_id).unwrap().is_none());
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn manager_dialog_shows_gamescope_syncs_expander_subtitle_and_deletes_emptied_profile() {
        use crate::desktop::tests::{all_labels, descendants, on_gtk_thread, settle, until};

        on_gtk_thread(|| {
            let tmp = tempfile::tempdir().unwrap();
            let store = GsaProfileStore::with_root(tmp.path().join("launch"));
            let game_id = "steam-native-2183900-0123456789ab";

            let mut profile = GsaLaunchProfile::new_empty();
            profile.gamescope = Some(GsaGamescopeConfig {
                enabled: Some(true),
                output_width: Some(2560),
                output_height: Some(1440),
                ..Default::default()
            });
            store.save_game(game_id, &profile).unwrap();

            let window = adw::Window::builder()
                .default_width(800)
                .default_height(700)
                .build();
            window.add_css_class("gsa-workspace");
            window.present();
            until(|| window.is_mapped());
            settle();

            let mgr = open_manager_with_store(store.clone(), Some(game_id), Some("SM2"), || {});
            mgr.present(Some(&window));
            until(|| mgr.is_mapped());
            settle();

            let exp = descendants(&mgr)
                .into_iter()
                .find(|w| w.widget_name() == format!("gsa-manage-game-{game_id}"))
                .and_then(|w| w.downcast::<adw::ExpanderRow>().ok())
                .expect("per-game expander");
            let sub1 = exp.subtitle().to_string();
            assert!(
                sub1.contains("Enabled") && sub1.contains("Gamescope"),
                "subtitle={sub1:?}"
            );
            assert!(
                all_labels(&exp)
                    .iter()
                    .any(|l| l.contains("2560") && l.contains("1440")),
                "Expected Gamescope command row in {:?}",
                all_labels(&exp)
            );

            // Toggle "Profile enabled" switch -> subtitle immediately refreshes to "Disabled · Gamescope"
            let enabled_sw = descendants(&exp)
                .into_iter()
                .filter_map(|w| w.downcast::<adw::SwitchRow>().ok())
                .find(|r| r.title() == "Profile enabled")
                .expect("Profile enabled SwitchRow");
            enabled_sw.set_active(false);
            settle();
            let sub2 = exp.subtitle().to_string();
            assert!(
                sub2.contains("Disabled") && sub2.contains("Gamescope"),
                "subtitle after toggle={sub2:?}"
            );

            // Toggle back ON, then click trash button on Gamescope row -> profile file deleted cleanly
            enabled_sw.set_active(true);
            settle();
            let gs_rm = descendants(&exp)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .find(|b| b.tooltip_text().as_deref() == Some("Remove Gamescope override"))
                .expect("Gamescope trash button");
            gs_rm.emit_clicked();
            settle();
            assert!(store.load_game(game_id).unwrap().is_none());

            mgr.close();
            until(|| !mgr.is_mapped());
            window.close();
            settle();
        });
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn apply_and_manager_dialogs_wrap_in_toast_overlay_and_display_copy_toasts() {
        use crate::desktop::tests::{all_labels, descendants, on_gtk_thread, settle, until};

        on_gtk_thread(|| {
            let tmp = tempfile::tempdir().unwrap();
            let store = GsaProfileStore::with_root(tmp.path().join("launch"));

            let window = adw::Window::builder()
                .default_width(800)
                .default_height(700)
                .build();
            window.add_css_class("gsa-workspace");
            window.present();
            until(|| window.is_mapped());
            settle();

            // 1. open_with_store wraps in ToastOverlay & shows toast on copy
            let apply_dlg = open_with_store(
                store.clone(),
                "Steam",
                "Demo Game",
                "steam-native-100-0123456789ab",
                None,
                None,
                false,
                Some("Steam Launch Options"),
                Some("gsa-run %command%"),
                Some("Paste once."),
                vec![],
                |_| {},
            );
            apply_dlg.present(Some(&window));
            until(|| apply_dlg.is_mapped());
            settle();
            let overlay1 = descendants(&apply_dlg)
                .into_iter()
                .find_map(|w| w.downcast::<adw::ToastOverlay>().ok())
                .expect("apply_profile_dialog must have ToastOverlay");
            let copy1 = descendants(&apply_dlg)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-copy-setup-command")
                .and_then(|w| w.downcast::<gtk::Button>().ok())
                .expect("copy setup command button");
            copy1.emit_clicked();
            until(|| {
                all_labels(&overlay1)
                    .iter()
                    .any(|t| t == "Copied gsa-run setup command")
            });
            apply_dlg.close();
            until(|| !apply_dlg.is_mapped());

            // 2. open_manager_with_store_and_titles wraps in ToastOverlay
            let mgr = open_manager_with_store_and_titles(
                store.clone(),
                None,
                None,
                BTreeMap::new(),
                || {},
            );
            mgr.present(Some(&window));
            until(|| mgr.is_mapped());
            settle();
            assert!(
                descendants(&mgr)
                    .into_iter()
                    .any(|w| w.is::<adw::ToastOverlay>()),
                "manage_profiles_dialog must have ToastOverlay"
            );
            mgr.close();
            until(|| !mgr.is_mapped());

            // 3. open_staged_with_store wraps in ToastOverlay & shows toast on copy
            let staged_dlg = open_staged_with_store(
                store,
                StagedReviewContext {
                    launcher: "Steam".into(),
                    game_title: Some("Demo Game".into()),
                    game_key: Some("steam-native-100-0123456789ab".into()),
                    lookup: None,
                    launcher_target: None,
                    gsa_wrapper_active: false,
                    setup_label: Some("Steam".into()),
                    setup_command: Some("gsa-run %command%".into()),
                    setup_note: None,
                },
                StagedProfileDraft::default(),
                |_| {},
            );
            staged_dlg.present(Some(&window));
            until(|| staged_dlg.is_mapped());
            settle();
            let overlay3 = descendants(&staged_dlg)
                .into_iter()
                .find_map(|w| w.downcast::<adw::ToastOverlay>().ok())
                .expect("staged_apply_dialog must have ToastOverlay");
            let copy3 = descendants(&staged_dlg)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-dialog-copy-setup")
                .and_then(|w| w.downcast::<gtk::Button>().ok())
                .expect("staged copy setup command button");
            copy3.emit_clicked();
            until(|| {
                all_labels(&overlay3)
                    .iter()
                    .any(|t| t == "Copied gsa-run setup command")
            });
            staged_dlg.close();
            until(|| !staged_dlg.is_mapped());

            window.close();
            settle();
        });
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn open_staged_partial_apply_failure_invokes_on_applied_for_saved_profile() {
        use crate::desktop::tests::{descendants, on_gtk_thread, settle, until};

        on_gtk_thread(|| {
            let tmp = tempfile::tempdir().unwrap();
            let store = GsaProfileStore::with_root(tmp.path().join("launch"));
            let game_key = "lutris-native-abcd1234";

            // Non-existent Lutris YAML target so enable_gsa_run fails AFTER profile saves cleanly.
            let missing_yaml = tmp.path().join("missing/lutris/game.yml");
            let window = adw::Window::builder()
                .default_width(800)
                .default_height(700)
                .build();
            window.add_css_class("gsa-workspace");
            window.present();
            until(|| window.is_mapped());
            settle();

            let mut draft = StagedProfileDraft::default();
            draft.game_env.insert(
                "PROTON_USE_NTSYNC".into(),
                crate::tweak_catalog::StagedEnvAction::Set("1".into()),
            );

            let outcomes: Rc<RefCell<Vec<ApplyDialogOutcome>>> = Rc::new(RefCell::new(Vec::new()));
            let outcomes_c = outcomes.clone();
            let staged_dlg = open_staged_with_store(
                store.clone(),
                StagedReviewContext {
                    launcher: "Lutris".into(),
                    game_title: Some("Demo Game".into()),
                    game_key: Some(game_key.into()),
                    lookup: None,
                    launcher_target: Some(LauncherTarget::Lutris {
                        game_yaml: missing_yaml,
                        system_yaml: tmp.path().join("missing/system.yml"),
                    }),
                    gsa_wrapper_active: false,
                    setup_label: None,
                    setup_command: None,
                    setup_note: None,
                },
                draft,
                move |out| outcomes_c.borrow_mut().push(out),
            );
            staged_dlg.present(Some(&window));
            until(|| staged_dlg.is_mapped());
            settle();

            let confirm = descendants(&staged_dlg)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-staged-confirm")
                .and_then(|w| w.downcast::<gtk::Button>().ok())
                .expect("staged confirm");
            let err_lbl = descendants(&staged_dlg)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-staged-error")
                .and_then(|w| w.downcast::<gtk::Label>().ok())
                .expect("staged error label");
            confirm.emit_clicked();
            until(|| err_lbl.is_visible() && !outcomes.borrow().is_empty());

            let recorded = outcomes.borrow();
            assert_eq!(recorded.len(), 1);
            assert!(recorded[0].profile.is_some());
            assert!(recorded[0].launcher.is_none());
            assert!(
                err_lbl
                    .text()
                    .contains("Profile saved, but launcher setup failed")
            );
            assert!(store.load_game(game_key).unwrap().is_some());
            assert!(staged_dlg.is_mapped());

            staged_dlg.close();
            until(|| !staged_dlg.is_mapped());
            window.close();
            settle();
        });
    }
}
