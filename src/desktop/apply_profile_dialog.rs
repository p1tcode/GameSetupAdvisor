//! Native GTK4/Adwaita dialogs for applying recommendations to GSA cascading launch profiles
//! (`global.json` -> `games/<key>.json`) and managing saved profiles.
use super::{expander, label, preferences_group, show_toast};
use crate::{
    launch_profile::{
        ApplyOperation, GsaApplyOutcome, GsaLaunchProfile, GsaLookupEntry, GsaProfileStore,
        GsaWrapper, apply_plan_with_lookup, build_apply_plan, preview_apply_plan,
    },
    launcher_setup::{
        LauncherSetupOutcome, LauncherTarget, LauncherWriteScope, enable_gsa_run,
        preview_enable_gsa_run,
    },
    workspace::{ProfileAction, ProfileItem, ProfileScopeAdvice},
};
use adw::prelude::*;
use gtk::glib;
use std::{cell::RefCell, rc::Rc};

#[derive(Clone, Debug)]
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
    dialog.set_child(Some(&toolbar));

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
        let dlg_w = dialog.downgrade();
        let on_applied = Rc::new(on_applied);
        apply_btn.connect_clicked(move |_| {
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

            let profile_outcome = if let Some(plan) = plan_opt {
                match apply_plan_with_lookup(&store_rc, &plan, lookup_rc.as_ref().as_ref()) {
                    Ok(outcome) => Some(outcome),
                    Err(err) => {
                        if let Some(err_lbl) = err_w.upgrade() {
                            err_lbl.set_label(&err);
                            err_lbl.set_visible(true);
                        }
                        return;
                    }
                }
            } else {
                None
            };

            let launcher_outcome = if do_launcher && let Some(target) = l_target_rc.as_ref() {
                match enable_gsa_run(target, launcher_scope) {
                    Ok(outcome) => Some(outcome),
                    Err(err) => {
                        if let Some(err_lbl) = err_w.upgrade() {
                            err_lbl.set_label(&err);
                            err_lbl.set_visible(true);
                        }
                        return;
                    }
                }
            } else {
                None
            };

            if profile_outcome.is_none() && launcher_outcome.is_none() {
                return;
            }
            if let Some(dlg) = dlg_w.upgrade() {
                dlg.close();
            }
            on_applied(ApplyDialogOutcome {
                profile: profile_outcome,
                launcher: launcher_outcome,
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
    let store = match GsaProfileStore::from_environment() {
        Ok(s) => s,
        Err(err) => {
            show_toast(parent, &format!("GSA profile directory unavailable: {err}"));
            return;
        }
    };
    let dialog = open_manager_with_store(store, current_game_key, current_game_title, on_changed);
    dialog.present(Some(parent));
}

/// Build the Manage GSA Launch Profiles dialog bound to an explicit store.
pub(super) fn open_manager_with_store(
    store: GsaProfileStore,
    current_game_key: Option<&str>,
    current_game_title: Option<&str>,
    on_changed: impl Fn() + 'static,
) -> adw::Dialog {
    let dialog = adw::Dialog::builder()
        .title("GSA Launch Profiles")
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
    dialog.set_child(Some(&toolbar));

    let store_rc = Rc::new(store);
    let game_key_owned = current_game_key.map(str::to_owned);
    let game_title_owned = current_game_title.map(str::to_owned);
    let on_changed: Rc<dyn Fn()> = Rc::new(on_changed);

    rebuild_manager_body(
        &body,
        &store_rc,
        game_key_owned.as_deref(),
        game_title_owned.as_deref(),
        &on_changed,
    );

    dialog
}

fn rebuild_manager_body(
    body: &gtk::Box,
    store: &Rc<GsaProfileStore>,
    current_game_key: Option<&str>,
    current_game_title: Option<&str>,
    on_changed: &Rc<dyn Fn()>,
) {
    super::clear(body);

    // Global profile section
    let global_group = preferences_group(
        "Global profile (all games)",
        Some("Applies to every game launched through gsa-run unless overridden or unset per game."),
    );
    match store.load_global() {
        Ok(Some(profile)) => {
            populate_profile_group(
                &global_group,
                None,
                profile,
                body,
                store,
                current_game_key,
                current_game_title,
                on_changed,
            );
        }
        Ok(None) => {
            global_group.add(&super::action_row(
                "No global profile saved",
                Some("Use Apply to GSA Profile on any game to create one."),
            ));
        }
        Err(err) => {
            global_group.add(&super::action_row("Global profile is invalid", Some(&err)));
        }
    }
    body.append(&global_group);

    // Per-game profiles section
    let games_group = preferences_group(
        "Per-game profiles",
        Some("Overrides and unsets for individual games (inherits Global automatically)."),
    );
    match store.list_games() {
        Ok(ids) if ids.is_empty() => {
            games_group.add(&super::action_row(
                "No per-game profiles saved",
                Some("Game-specific overrides appear here after you apply them."),
            ));
        }
        Ok(ids) => {
            for id in ids {
                let title = if current_game_key == Some(id.as_str()) {
                    current_game_title
                        .map(|t| format!("{t} (current game)"))
                        .unwrap_or_else(|| id.clone())
                } else {
                    id.clone()
                };
                match store.load_game(&id) {
                    Ok(Some(profile)) => {
                        let summary = format_profile_summary(&profile);
                        let exp = super::expander_row(&title, Some(&summary));
                        exp.set_widget_name(&format!("gsa-manage-game-{id}"));
                        populate_profile_expander(
                            &exp,
                            &id,
                            profile,
                            body,
                            store,
                            current_game_key,
                            current_game_title,
                            on_changed,
                        );
                        games_group.add(&exp);
                    }
                    Ok(None) => {}
                    Err(err) => {
                        let row =
                            super::action_row(&title, Some(&format!("Invalid profile: {err}")));
                        let del = delete_button("Delete corrupt profile");
                        let store_c = store.clone();
                        let body_w = body.downgrade();
                        let id_c = id.clone();
                        let key_c = current_game_key.map(str::to_owned);
                        let title_c = current_game_title.map(str::to_owned);
                        let changed_c = on_changed.clone();
                        del.connect_clicked(move |_| {
                            if store_c.delete_game(&id_c).is_ok() {
                                changed_c();
                                if let Some(b) = body_w.upgrade() {
                                    rebuild_manager_body(
                                        &b,
                                        &store_c,
                                        key_c.as_deref(),
                                        title_c.as_deref(),
                                        &changed_c,
                                    );
                                }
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
        Some(id) => store.save_game(id, &profile).is_ok(),
        None => store.save_global(&profile).is_ok(),
    }
}

#[allow(clippy::too_many_arguments)]
fn populate_profile_group(
    group: &adw::PreferencesGroup,
    game_id: Option<&str>,
    profile: GsaLaunchProfile,
    body: &gtk::Box,
    store: &Rc<GsaProfileStore>,
    current_game_key: Option<&str>,
    current_game_title: Option<&str>,
    on_changed: &Rc<dyn Fn()>,
) {
    let enabled_row = adw::SwitchRow::builder()
        .title("Profile enabled")
        .use_markup(false)
        .active(profile.enabled)
        .build();
    {
        let store_c = store.clone();
        let id_c = game_id.map(str::to_owned);
        let changed_c = on_changed.clone();
        enabled_row.connect_active_notify(move |row| {
            let active = row.is_active();
            if mutate_profile(&store_c, id_c.as_deref(), |p| p.enabled = active) {
                changed_c();
            }
        });
    }
    group.add(&enabled_row);

    for (k, v) in &profile.env {
        let row = super::action_row(&format!("{k}={v}"), Some("Environment variable"));
        let rm = delete_button("Remove entry");
        let store_c = store.clone();
        let key_to_rm = k.clone();
        let id_c = game_id.map(str::to_owned);
        let body_w = body.downgrade();
        let cur_k = current_game_key.map(str::to_owned);
        let cur_t = current_game_title.map(str::to_owned);
        let changed_c = on_changed.clone();
        rm.connect_clicked(move |_| {
            if mutate_profile(&store_c, id_c.as_deref(), |p| {
                p.env.remove(&key_to_rm);
            }) {
                changed_c();
                if let Some(b) = body_w.upgrade() {
                    rebuild_manager_body(
                        &b,
                        &store_c,
                        cur_k.as_deref(),
                        cur_t.as_deref(),
                        &changed_c,
                    );
                }
            }
        });
        row.add_suffix(&rm);
        group.add(&row);
    }

    for k in &profile.unset {
        let row = super::action_row(&format!("unset {k}"), Some("Unsets inherited variable"));
        let rm = delete_button("Remove unset");
        let store_c = store.clone();
        let key_to_rm = k.clone();
        let id_c = game_id.map(str::to_owned);
        let body_w = body.downgrade();
        let cur_k = current_game_key.map(str::to_owned);
        let cur_t = current_game_title.map(str::to_owned);
        let changed_c = on_changed.clone();
        rm.connect_clicked(move |_| {
            if mutate_profile(&store_c, id_c.as_deref(), |p| {
                p.unset.remove(&key_to_rm);
            }) {
                changed_c();
                if let Some(b) = body_w.upgrade() {
                    rebuild_manager_body(
                        &b,
                        &store_c,
                        cur_k.as_deref(),
                        cur_t.as_deref(),
                        &changed_c,
                    );
                }
            }
        });
        row.add_suffix(&rm);
        group.add(&row);
    }

    for &w in &profile.wrappers {
        let row = super::action_row(w.binary_name(), Some("Wrapper"));
        let rm = delete_button("Remove wrapper");
        let store_c = store.clone();
        let id_c = game_id.map(str::to_owned);
        let body_w = body.downgrade();
        let cur_k = current_game_key.map(str::to_owned);
        let cur_t = current_game_title.map(str::to_owned);
        let changed_c = on_changed.clone();
        rm.connect_clicked(move |_| {
            if mutate_profile(&store_c, id_c.as_deref(), |p| {
                p.wrappers.retain(|existing| *existing != w);
            }) {
                changed_c();
                if let Some(b) = body_w.upgrade() {
                    rebuild_manager_body(
                        &b,
                        &store_c,
                        cur_k.as_deref(),
                        cur_t.as_deref(),
                        &changed_c,
                    );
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
    let store_c = store.clone();
    let body_w = body.downgrade();
    let cur_k = current_game_key.map(str::to_owned);
    let cur_t = current_game_title.map(str::to_owned);
    let changed_c = on_changed.clone();
    del_btn.connect_clicked(move |_| {
        if store_c.delete_global().is_ok() {
            changed_c();
            if let Some(b) = body_w.upgrade() {
                rebuild_manager_body(&b, &store_c, cur_k.as_deref(), cur_t.as_deref(), &changed_c);
            }
        }
    });
    del_row.add_suffix(&del_btn);
    group.add(&del_row);
}

#[allow(clippy::too_many_arguments)]
fn populate_profile_expander(
    exp: &adw::ExpanderRow,
    game_id: &str,
    profile: GsaLaunchProfile,
    body: &gtk::Box,
    store: &Rc<GsaProfileStore>,
    current_game_key: Option<&str>,
    current_game_title: Option<&str>,
    on_changed: &Rc<dyn Fn()>,
) {
    let enabled_row = adw::SwitchRow::builder()
        .title("Profile enabled")
        .use_markup(false)
        .active(profile.enabled)
        .build();
    {
        let store_c = store.clone();
        let id_c = game_id.to_owned();
        let changed_c = on_changed.clone();
        enabled_row.connect_active_notify(move |row| {
            let active = row.is_active();
            if mutate_profile(&store_c, Some(&id_c), |p| p.enabled = active) {
                changed_c();
            }
        });
    }
    exp.add_row(&enabled_row);

    for (k, v) in &profile.env {
        let row = super::action_row(&format!("{k}={v}"), Some("Environment override"));
        let rm = delete_button("Remove entry");
        let store_c = store.clone();
        let key_to_rm = k.clone();
        let id_c = game_id.to_owned();
        let body_w = body.downgrade();
        let cur_k = current_game_key.map(str::to_owned);
        let cur_t = current_game_title.map(str::to_owned);
        let changed_c = on_changed.clone();
        rm.connect_clicked(move |_| {
            if mutate_profile(&store_c, Some(&id_c), |p| {
                p.env.remove(&key_to_rm);
            }) {
                changed_c();
                if let Some(b) = body_w.upgrade() {
                    rebuild_manager_body(
                        &b,
                        &store_c,
                        cur_k.as_deref(),
                        cur_t.as_deref(),
                        &changed_c,
                    );
                }
            }
        });
        row.add_suffix(&rm);
        exp.add_row(&row);
    }

    for k in &profile.unset {
        let row = super::action_row(&format!("unset {k}"), Some("Unsets inherited variable"));
        let rm = delete_button("Remove unset");
        let store_c = store.clone();
        let key_to_rm = k.clone();
        let id_c = game_id.to_owned();
        let body_w = body.downgrade();
        let cur_k = current_game_key.map(str::to_owned);
        let cur_t = current_game_title.map(str::to_owned);
        let changed_c = on_changed.clone();
        rm.connect_clicked(move |_| {
            if mutate_profile(&store_c, Some(&id_c), |p| {
                p.unset.remove(&key_to_rm);
            }) {
                changed_c();
                if let Some(b) = body_w.upgrade() {
                    rebuild_manager_body(
                        &b,
                        &store_c,
                        cur_k.as_deref(),
                        cur_t.as_deref(),
                        &changed_c,
                    );
                }
            }
        });
        row.add_suffix(&rm);
        exp.add_row(&row);
    }

    for &w in &profile.wrappers {
        let row = super::action_row(w.binary_name(), Some("Wrapper"));
        let rm = delete_button("Remove wrapper");
        let store_c = store.clone();
        let id_c = game_id.to_owned();
        let body_w = body.downgrade();
        let cur_k = current_game_key.map(str::to_owned);
        let cur_t = current_game_title.map(str::to_owned);
        let changed_c = on_changed.clone();
        rm.connect_clicked(move |_| {
            if mutate_profile(&store_c, Some(&id_c), |p| {
                p.wrappers.retain(|existing| *existing != w);
            }) {
                changed_c();
                if let Some(b) = body_w.upgrade() {
                    rebuild_manager_body(
                        &b,
                        &store_c,
                        cur_k.as_deref(),
                        cur_t.as_deref(),
                        &changed_c,
                    );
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
        let store_c = store.clone();
        let id_c = game_id.to_owned();
        let body_w = body.downgrade();
        let cur_k = current_game_key.map(str::to_owned);
        let cur_t = current_game_title.map(str::to_owned);
        let changed_c = on_changed.clone();
        rm.connect_clicked(move |_| {
            if mutate_profile(&store_c, Some(&id_c), |p| {
                p.disable_wrappers.remove(&w);
            }) {
                changed_c();
                if let Some(b) = body_w.upgrade() {
                    rebuild_manager_body(
                        &b,
                        &store_c,
                        cur_k.as_deref(),
                        cur_t.as_deref(),
                        &changed_c,
                    );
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
    let store_c = store.clone();
    let id_c = game_id.to_owned();
    let body_w = body.downgrade();
    let cur_k = current_game_key.map(str::to_owned);
    let cur_t = current_game_title.map(str::to_owned);
    let changed_c = on_changed.clone();
    del_btn.connect_clicked(move |_| {
        if store_c.delete_game(&id_c).is_ok() {
            changed_c();
            if let Some(b) = body_w.upgrade() {
                rebuild_manager_body(&b, &store_c, cur_k.as_deref(), cur_t.as_deref(), &changed_c);
            }
        }
    });
    del_row.add_suffix(&del_btn);
    exp.add_row(&del_row);
}
