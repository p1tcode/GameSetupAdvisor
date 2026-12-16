//! Native GTK4/Adwaita dialog and transactional pipeline for applying launch profile edits
//! (Global defaults -> per-game overrides) and managing saved profiles.
use super::{expander, label, preferences_group, show_toast, show_undo_toast};
use crate::{
    launch_profile::{
        ApplyOperation, GsaApplyOutcome, GsaApplyPlan, GsaLaunchProfile, GsaLookupEntry,
        GsaProfileStore, GsaWrapper, apply_plan_with_lookup, build_apply_plan,
        build_global_apply_plan, preview_apply_plan,
    },
    launcher_setup::{
        LauncherSetupOutcome, LauncherTarget, LauncherWriteScope, enable_gsa_run,
        ensure_launcher_not_running, preview_enable_gsa_run, restore_launcher_backup,
    },
    tweak_catalog::StagedProfileDraft,
    workspace::{ProfileAction, ProfileItem, ProfileScopeAdvice},
};
use adw::prelude::*;
use gtk::glib;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};

#[derive(Clone, Debug, Default)]
pub(super) struct ApplyDialogOutcome {
    pub profile: Option<GsaApplyOutcome>,
    pub launcher: Option<LauncherSetupOutcome>,
    pub launcher_reverted: bool,
    pub is_undo: bool,
}

/// Snapshot captured before any transactional profile/launcher write so `"Undo"` in the
/// post-apply toast can cleanly restore previous Global and per-game profiles (plus launcher backup).
#[derive(Clone, Debug)]
pub(super) struct UndoSnapshot {
    pub store: GsaProfileStore,
    pub game_key: Option<String>,
    pub had_global_ops: bool,
    pub prev_global: Option<GsaLaunchProfile>,
    pub had_game_ops: bool,
    pub prev_game: Option<GsaLaunchProfile>,
    pub launcher_undo: Option<(LauncherTarget, LauncherWriteScope)>,
}

impl UndoSnapshot {
    fn restore(self) -> Result<(), String> {
        if self.had_global_ops {
            match self.prev_global {
                Some(ref prev) => {
                    self.store.save_global(prev)?;
                }
                None => {
                    let _ = self.store.delete_global()?;
                }
            }
        }
        if self.had_game_ops
            && let Some(ref key) = self.game_key
        {
            match self.prev_game {
                Some(ref prev) => {
                    self.store.save_game(key, prev)?;
                }
                None => {
                    let _ = self.store.delete_game(key)?;
                }
            }
        }
        if let Some((ref target, scope)) = self.launcher_undo {
            let _ = restore_launcher_backup(target, scope)?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ChangeSetMode {
    Recommendations,
    Staged,
}

#[derive(Clone, Debug)]
pub(super) struct ChangeSetItem {
    pub op: ApplyOperation,
    pub title: String,
    pub subtitle: String,
    pub key_name: String,
    pub initial_global: bool,
    pub initial_included: bool,
    pub scope_movable: bool,
}

/// Unified transactional change set covering all apply flows:
/// recommendation quick-apply, staged Tweaks/Gamescope catalog, 1-click inspector apply,
/// and direct sidebar toggles.
#[derive(Clone, Debug)]
pub(super) struct ProfileChangeSet {
    pub mode: ChangeSetMode,
    pub launcher: String,
    pub game_title: Option<String>,
    pub game_key: Option<String>,
    pub lookup: Option<GsaLookupEntry>,
    pub launcher_target: Option<LauncherTarget>,
    pub gsa_wrapper_active: bool,
    pub setup_label: Option<String>,
    pub setup_command: Option<String>,
    pub setup_note: Option<String>,
    pub items: Vec<ChangeSetItem>,
}

impl ProfileChangeSet {
    #[allow(clippy::too_many_arguments)]
    pub fn from_recommendations(
        launcher: &str,
        game_title: &str,
        game_key: &str,
        lookup: Option<GsaLookupEntry>,
        launcher_target: Option<LauncherTarget>,
        gsa_wrapper_active: bool,
        setup_label: Option<&str>,
        setup_command: Option<&str>,
        setup_note: Option<&str>,
        items: &[ProfileItem],
    ) -> Self {
        let mapped = items
            .iter()
            .filter_map(|item| {
                let op = item.to_apply_operation()?;
                Some(ChangeSetItem {
                    op,
                    title: format_item_title(item),
                    subtitle: format_item_subtitle(item),
                    key_name: item.name.clone(),
                    initial_global: item.scope == ProfileScopeAdvice::GlobalDefault,
                    initial_included: true,
                    scope_movable: true,
                })
            })
            .collect();
        Self {
            mode: ChangeSetMode::Recommendations,
            launcher: launcher.to_owned(),
            game_title: Some(game_title.to_owned()),
            game_key: Some(game_key.to_owned()),
            lookup,
            launcher_target,
            gsa_wrapper_active,
            setup_label: setup_label.map(str::to_owned),
            setup_command: setup_command.map(str::to_owned),
            setup_note: setup_note.map(str::to_owned),
            items: mapped,
        }
    }

    pub fn from_staged_draft(ctx: &StagedReviewContext, draft: &StagedProfileDraft) -> Self {
        let has_game = ctx.game_key.is_some();
        let (global_ops, game_ops) = draft.to_apply_operations();
        let mut items = Vec::new();
        for (op, is_global) in global_ops
            .into_iter()
            .map(|op| (op, true))
            .chain(game_ops.into_iter().map(|op| (op, false)))
        {
            let movable = has_game
                && matches!(
                    op,
                    ApplyOperation::SetEnv { .. } | ApplyOperation::EnableWrapper { .. }
                );
            let (title, subtitle) = describe_op(&op);
            items.push(ChangeSetItem {
                op,
                title,
                subtitle: subtitle.to_owned(),
                key_name: String::new(),
                initial_global: is_global,
                initial_included: true,
                scope_movable: movable,
            });
        }
        Self {
            mode: ChangeSetMode::Staged,
            launcher: ctx.launcher.clone(),
            game_title: ctx.game_title.clone(),
            game_key: ctx.game_key.clone(),
            lookup: ctx.lookup.clone(),
            launcher_target: ctx.launcher_target.clone(),
            gsa_wrapper_active: ctx.gsa_wrapper_active,
            setup_label: ctx.setup_label.clone(),
            setup_command: ctx.setup_command.clone(),
            setup_note: ctx.setup_note.clone(),
            items,
        }
    }

    pub fn from_ops(
        ctx: &StagedReviewContext,
        global_ops: Vec<ApplyOperation>,
        per_game_ops: Vec<ApplyOperation>,
    ) -> Self {
        let items = global_ops
            .into_iter()
            .map(|op| (op, true))
            .chain(per_game_ops.into_iter().map(|op| (op, false)))
            .map(|(op, is_global)| {
                let (title, subtitle) = describe_op(&op);
                ChangeSetItem {
                    op,
                    title,
                    subtitle: subtitle.to_owned(),
                    key_name: String::new(),
                    initial_global: is_global,
                    initial_included: true,
                    scope_movable: false,
                }
            })
            .collect();
        Self {
            mode: ChangeSetMode::Staged,
            launcher: ctx.launcher.clone(),
            game_title: ctx.game_title.clone(),
            game_key: ctx.game_key.clone(),
            lookup: ctx.lookup.clone(),
            launcher_target: ctx.launcher_target.clone(),
            gsa_wrapper_active: ctx.gsa_wrapper_active,
            setup_label: ctx.setup_label.clone(),
            setup_command: ctx.setup_command.clone(),
            setup_note: ctx.setup_note.clone(),
            items,
        }
    }
}

enum ApplyStepResult {
    Done {
        outcome: ApplyDialogOutcome,
        undo: Box<UndoSnapshot>,
    },
    ProfileFailed(String),
    LauncherFailedAfterProfile {
        profile: Option<GsaApplyOutcome>,
        error: String,
    },
}

fn execute_transactional_apply(
    store: GsaProfileStore,
    game_key: Option<String>,
    plan: Option<GsaApplyPlan>,
    lookup: Option<GsaLookupEntry>,
    launcher_action: Option<(LauncherTarget, LauncherWriteScope)>,
) -> ApplyStepResult {
    let had_global_ops = plan
        .as_ref()
        .is_some_and(|p| !p.global_changes.is_empty() || p.global_profile.is_some());
    let had_game_ops = plan
        .as_ref()
        .is_some_and(|p| !p.game_changes.is_empty() || p.game_profile.is_some() || p.game_delete);

    let prev_global = if had_global_ops {
        store.load_global().ok().flatten()
    } else {
        None
    };
    let prev_game = if had_game_ops && let Some(ref k) = game_key {
        store.load_game(k).ok().flatten()
    } else {
        None
    };

    let profile_outcome = if let Some(ref plan) = plan {
        match apply_plan_with_lookup(&store, plan, lookup.as_ref()) {
            Ok(outcome) => Some(outcome),
            Err(err) => return ApplyStepResult::ProfileFailed(err),
        }
    } else {
        None
    };

    let launcher_outcome = if let Some((ref target, scope)) = launcher_action {
        match enable_gsa_run(target, scope) {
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

    let launcher_undo = if launcher_outcome
        .as_ref()
        .is_some_and(|o| !o.already_enabled && o.backup_file.is_some())
    {
        launcher_action
    } else {
        None
    };

    ApplyStepResult::Done {
        outcome: ApplyDialogOutcome {
            profile: profile_outcome,
            launcher: launcher_outcome,
            launcher_reverted: false,
            is_undo: false,
        },
        undo: Box::new(UndoSnapshot {
            store,
            game_key,
            had_global_ops,
            prev_global,
            had_game_ops,
            prev_game,
            launcher_undo,
        }),
    }
}

fn emit_apply_undo_toast(
    target: &gtk::Widget,
    message: String,
    undo: UndoSnapshot,
    on_restored: impl Fn(ApplyDialogOutcome) + 'static,
) {
    let overlay_w = super::toast_overlay_for(target).map(|o| o.downgrade());
    let target_w = target.downgrade();
    let on_restored_rc = Rc::new(on_restored);
    let launcher_reverted = undo.launcher_undo.is_some();
    show_undo_toast(target, &message, move || {
        let snap = undo.clone();
        let overlay_c = overlay_w.clone();
        let target_c = target_w.clone();
        let on_restored_c = on_restored_rc.clone();
        glib::MainContext::default().spawn_local(async move {
            let res = gtk::gio::spawn_blocking(move || snap.restore())
                .await
                .unwrap_or_else(|_| {
                    Err("Could not restore previous settings: background task failed.".to_owned())
                });
            let feedback_target = overlay_c
                .as_ref()
                .and_then(glib::WeakRef::upgrade)
                .map(Cast::upcast::<gtk::Widget>)
                .or_else(|| target_c.upgrade());
            match res {
                Ok(()) => {
                    on_restored_c(ApplyDialogOutcome {
                        profile: None,
                        launcher: None,
                        launcher_reverted,
                        is_undo: true,
                    });
                    if let Some(w) = feedback_target {
                        show_toast(&w, "Restored previous settings");
                    }
                }
                Err(err) => {
                    if let Some(w) = feedback_target {
                        show_toast(&w, &format!("Could not restore settings: {err}"));
                    }
                }
            }
        });
    });
}

/// Apply a `ProfileChangeSet` asynchronously without opening an intermediate modal (for
/// direct actions like the sidebar Gamescope quick switch or already-active profile writes),
/// always backing up prior state and offering an Undo toast.
pub(super) fn apply_change_set_direct(
    anchor: &impl IsA<gtk::Widget>,
    change_set: ProfileChangeSet,
    summary_label: String,
    on_done: impl Fn(Result<ApplyDialogOutcome, String>) + 'static,
) {
    let store = match GsaProfileStore::from_environment() {
        Ok(s) => s,
        Err(err) => {
            on_done(Err(err));
            return;
        }
    };
    apply_change_set_direct_with_store(store, anchor, change_set, summary_label, on_done);
}

/// Store-injectable variant of [`apply_change_set_direct`] for both production and isolated tests.
pub(super) fn apply_change_set_direct_with_store(
    store: GsaProfileStore,
    anchor: &impl IsA<gtk::Widget>,
    change_set: ProfileChangeSet,
    summary_label: String,
    on_done: impl Fn(Result<ApplyDialogOutcome, String>) + 'static,
) {
    let mut g_ops = Vec::new();
    let mut p_ops = Vec::new();
    for it in &change_set.items {
        if !it.initial_included {
            continue;
        }
        if it.initial_global {
            g_ops.push(it.op.clone());
        } else {
            p_ops.push(it.op.clone());
        }
    }
    let overlay_w = super::toast_overlay_for(anchor).map(|o| o.downgrade());
    let anchor_w = anchor.clone().upcast::<gtk::Widget>().downgrade();
    let game_key = change_set.game_key;
    let lookup = change_set.lookup;
    let on_done_rc = Rc::new(on_done);

    glib::MainContext::default().spawn_local(async move {
        let res = gtk::gio::spawn_blocking(move || {
            let plan_res = if let Some(ref key) = game_key {
                build_apply_plan(&store, key, &g_ops, &p_ops)
            } else {
                build_global_apply_plan(&store, &g_ops)
            };
            let plan = match plan_res {
                Ok(p) => p,
                Err(err) => return ApplyStepResult::ProfileFailed(err),
            };
            execute_transactional_apply(store, game_key, Some(plan), lookup, None)
        })
        .await
        .unwrap_or_else(|_| {
            ApplyStepResult::ProfileFailed("Apply failed in background task.".to_owned())
        });

        match res {
            ApplyStepResult::Done { outcome, undo } => {
                let target = overlay_w
                    .as_ref()
                    .and_then(glib::WeakRef::upgrade)
                    .map(Cast::upcast::<gtk::Widget>)
                    .or_else(|| anchor_w.upgrade());
                on_done_rc(Ok(outcome.clone()));
                if let Some(t) = target {
                    let on_undo = on_done_rc.clone();
                    emit_apply_undo_toast(&t, summary_label, *undo, move |restored| {
                        on_undo(Ok(restored));
                    });
                }
            }
            ApplyStepResult::ProfileFailed(err)
            | ApplyStepResult::LauncherFailedAfterProfile { error: err, .. } => {
                on_done_rc(Err(err));
            }
        }
    });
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
    let change_set = ProfileChangeSet::from_recommendations(
        launcher,
        game_title,
        game_key,
        lookup,
        launcher_target,
        gsa_wrapper_active,
        setup_label,
        setup_command,
        setup_note,
        &items,
    );
    present_change_set(parent, change_set, on_applied);
}

/// Present the unified Apply dialog for any `ProfileChangeSet` using the XDG store.
pub(super) fn present_change_set(
    parent: &impl IsA<gtk::Widget>,
    change_set: ProfileChangeSet,
    on_applied: impl Fn(ApplyDialogOutcome) + 'static,
) {
    let store = match GsaProfileStore::from_environment() {
        Ok(s) => s,
        Err(err) => {
            show_toast(parent, &format!("GSA profile directory unavailable: {err}"));
            return;
        }
    };
    let anchor = parent.clone().upcast::<gtk::Widget>();
    let dialog = open_change_set_with_store(store, change_set, Some(anchor), on_applied);
    dialog.present(Some(parent));
}

/// Build the Apply dialog bound to an explicit `GsaProfileStore` (used by tests).
#[cfg(test)]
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
    let change_set = ProfileChangeSet::from_recommendations(
        launcher,
        game_title,
        game_key,
        lookup,
        launcher_target,
        gsa_wrapper_active,
        setup_label,
        setup_command,
        setup_note,
        &items,
    );
    open_change_set_with_store(store, change_set, None, on_applied)
}

/// Unified transactional Apply dialog for both Recommendations and Staged `TweaksView` edits.
pub(super) fn open_change_set_with_store(
    store: GsaProfileStore,
    change_set: ProfileChangeSet,
    toast_anchor: Option<gtk::Widget>,
    on_applied: impl Fn(ApplyDialogOutcome) + 'static,
) -> adw::Dialog {
    let is_rec = change_set.mode == ChangeSetMode::Recommendations;
    let has_game = change_set.game_key.is_some();
    let game_title_display = change_set
        .game_title
        .clone()
        .unwrap_or_else(|| "Selected game".into());
    let dialog_title = match change_set.mode {
        ChangeSetMode::Recommendations => "Apply to GSA Launch Profile".to_owned(),
        ChangeSetMode::Staged => {
            if let Some(t) = &change_set.game_title {
                format!("Review & Apply · {t}")
            } else {
                "Review & Apply · Global Profile".into()
            }
        }
    };

    let dialog_width = if is_rec { 580 } else { 600 };
    let dialog = adw::Dialog::builder()
        .title(&dialog_title)
        .content_width(dialog_width)
        .build();
    dialog.set_widget_name(if is_rec {
        "gsa-apply-dialog"
    } else {
        "gsa-staged-apply-dialog"
    });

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
    let mut manual_exp_opt: Option<gtk::Expander> = None;

    if (!is_rec && has_game && !change_set.gsa_wrapper_active)
        || (is_rec && !change_set.gsa_wrapper_active)
    {
        if let Some(target) = &change_set.launcher_target {
            let l_name = target.launcher_name();
            let launcher_group = preferences_group(
                &format!("Enable gsa-run in {l_name}"),
                Some(&format!(
                    "GSA can add `gsa-run` to {l_name} automatically (saving a backup copy) so applied settings take effect immediately."
                )),
            );
            let is_steam_target = matches!(target, LauncherTarget::Steam { .. });
            let subtitle_text = if is_steam_target {
                format!(
                    "Updates Steam's localconfig.vdf offline for {game_title_display} when Steam is closed (saves an immutable .gsa-orig.bak backup)."
                )
            } else {
                format!(
                    "Updates {l_name}'s config for {game_title_display} so future launches load your GSA profiles automatically."
                )
            };
            let enable_row = adw::SwitchRow::builder()
                .title(format!("Also enable gsa-run in {l_name}"))
                .subtitle(subtitle_text)
                .use_markup(false)
                .active(!is_steam_target)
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

            if let Some(cmd) = &change_set.setup_command {
                let manual_exp = expander("Or set up manually");
                let manual_body = gtk::Box::new(gtk::Orientation::Vertical, 6);
                manual_body.set_margin_top(6);
                if let Some(note) = &change_set.setup_note {
                    manual_body.append(&label(note, "metadata"));
                }
                let copy_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                copy_row.add_css_class("gsa-code-block");
                copy_row.add_css_class("gsa-inline-copy");
                copy_row.set_hexpand(true);
                let cmd_lbl = label(
                    &gsa_launch::launch_profile::display_compact_command(cmd),
                    "monospace",
                );
                cmd_lbl.set_selectable(true);
                cmd_lbl.set_can_focus(false);
                cmd_lbl.set_wrap(true);
                cmd_lbl.set_wrap_mode(gtk::pango::WrapMode::WordChar);
                cmd_lbl.set_hexpand(true);
                cmd_lbl.set_valign(gtk::Align::Center);
                copy_row.append(&cmd_lbl);
                let copy_btn = gtk::Button::with_label("Copy");
                copy_btn.set_widget_name(if is_rec {
                    "gsa-copy-setup-command"
                } else {
                    "gsa-dialog-copy-setup"
                });
                copy_btn.add_css_class("gsa-action-btn");
                copy_btn.set_valign(gtk::Align::Center);
                let payload = cmd.clone();
                copy_btn.connect_clicked(move |btn| {
                    btn.clipboard().set_text(&payload);
                    show_toast(btn, "Copied gsa-run setup command");
                    super::safe_announce(
                        btn,
                        "Copied gsa-run setup command",
                        gtk::AccessibleAnnouncementPriority::Medium,
                    );
                });
                copy_row.append(&copy_btn);
                manual_body.append(&copy_row);
                manual_exp.set_child(Some(&manual_body));
                content.append(&manual_exp);
                manual_exp_opt = Some(manual_exp);
            }
        } else if let Some(cmd) = &change_set.setup_command {
            let banner = gtk::Box::new(gtk::Orientation::Vertical, 8);
            banner.set_widget_name("gsa-setup-banner");
            banner.add_css_class("gsa-notice-banner");

            let heading_text = change_set
                .setup_label
                .as_deref()
                .map(|l| format!("One-time setup needed · {l}"))
                .unwrap_or_else(|| format!("One-time setup needed in {}", change_set.launcher));
            let headline = label(&heading_text, "caption-heading");
            banner.append(&headline);

            if let Some(note) = &change_set.setup_note {
                banner.append(&label(note, "gsa-notice-text"));
            }

            let code_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
            code_box.add_css_class("gsa-code-block");
            let cmd_lbl = label(
                &gsa_launch::launch_profile::display_compact_command(cmd),
                "monospace",
            );
            cmd_lbl.set_selectable(true);
            code_box.append(&cmd_lbl);
            banner.append(&code_box);

            let copy_btn = gtk::Button::with_label("Copy setup command");
            copy_btn.set_widget_name(if is_rec {
                "gsa-copy-setup-command"
            } else {
                "gsa-dialog-copy-setup"
            });
            copy_btn.add_css_class("gsa-notice-btn");
            copy_btn.set_halign(gtk::Align::Start);
            let payload = cmd.clone();
            copy_btn.connect_clicked(move |btn| {
                btn.clipboard().set_text(&payload);
                show_toast(btn, "Copied gsa-run setup command");
                super::safe_announce(
                    btn,
                    "Copied gsa-run setup command",
                    gtk::AccessibleAnnouncementPriority::Medium,
                );
            });
            banner.append(&copy_btn);
            content.append(&banner);
        }
    }

    // 2. Settings selection list
    struct RowBinding {
        op: ApplyOperation,
        initial_global: bool,
        include_switch: Option<glib::WeakRef<adw::SwitchRow>>,
        global_toggle: Option<glib::WeakRef<gtk::ToggleButton>>,
    }
    let mut row_bindings: Vec<RowBinding> = Vec::with_capacity(change_set.items.len());
    let mut include_switches: Vec<adw::SwitchRow> = Vec::new();
    let mut scope_toggles: Vec<gtk::ToggleButton> = Vec::new();
    let mut select_all_btn_opt: Option<gtk::Button> = None;
    let mut select_none_btn_opt: Option<gtk::Button> = None;
    let mut bulk_global_row_opt: Option<adw::SwitchRow> = None;
    let mut bulk_game_row_opt: Option<adw::SwitchRow> = None;

    if is_rec {
        if !change_set.items.is_empty() {
            let settings_group = preferences_group(
                "Settings to apply",
                Some(&format!(
                    "Choose which recommendations to save for {game_title_display}."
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
            select_all_btn_opt = Some(select_all_btn);
            select_none_btn_opt = Some(select_none_btn);

            for item in &change_set.items {
                let row = adw::SwitchRow::builder()
                    .title(&item.title)
                    .subtitle(&item.subtitle)
                    .use_markup(false)
                    .active(item.initial_included)
                    .build();
                if !item.key_name.is_empty() {
                    row.set_widget_name(&format!("gsa-apply-item-{}", item.key_name));
                }
                settings_group.add(&row);
                row_bindings.push(RowBinding {
                    op: item.op.clone(),
                    initial_global: item.initial_global,
                    include_switch: Some(row.downgrade()),
                    global_toggle: None,
                });
                include_switches.push(row);
            }
            content.append(&settings_group);

            let has_global_items = change_set.items.iter().any(|it| it.initial_global);
            let has_game_items = change_set.items.iter().any(|it| !it.initial_global);

            let targets_group = preferences_group(
                "Target profiles",
                Some(
                    "Per-game profiles inherit your Global profile automatically — no copying required.",
                ),
            );
            let global_row = adw::SwitchRow::builder()
                .title("Global profile (all games)")
                .subtitle(
                    "Save \"All games (global)\" items to your Global profile. Turn off to keep all changes on this game only.",
                )
                .use_markup(false)
                .active(has_global_items)
                .build();
            global_row.set_widget_name("gsa-target-global");
            targets_group.add(&global_row);

            let game_row = adw::SwitchRow::builder()
                .title(format!("Per-game profile ({game_title_display})"))
                .subtitle("Save game-specific overrides or unsets to this game's profile.")
                .use_markup(false)
                .active(has_game_items || !has_global_items)
                .build();
            game_row.set_widget_name("gsa-target-game");
            targets_group.add(&game_row);
            content.append(&targets_group);
            bulk_global_row_opt = Some(global_row);
            bulk_game_row_opt = Some(game_row);
        } else {
            let info_group = preferences_group("Profile status", None);
            info_group.add(&super::action_row(
                "All recommended settings are already in your Global Profile",
                Some("Enable gsa-run above so this game inherits your saved Global Profile automatically."),
            ));
            content.append(&info_group);
        }
    } else {
        let changes_group = preferences_group(
            "Staged profile changes",
            Some(if has_game {
                "Review every change below. Use the Global / This game pill to move set values between profiles."
            } else {
                "Review every change to your Global Launch Profile before saving."
            }),
        );
        for item in &change_set.items {
            let row = super::action_row(&item.title, Some(&item.subtitle));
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
                row_bindings.push(RowBinding {
                    op: item.op.clone(),
                    initial_global: item.initial_global,
                    include_switch: None,
                    global_toggle: Some(global_btn.downgrade()),
                });
                scope_toggles.push(global_btn);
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
                row_bindings.push(RowBinding {
                    op: item.op.clone(),
                    initial_global: item.initial_global,
                    include_switch: None,
                    global_toggle: None,
                });
            }
            changes_group.add(&row);
        }
        if change_set.items.is_empty() {
            changes_group.add(&super::action_row(
                "No profile changes staged",
                Some("You can still enable gsa-run in your launcher above."),
            ));
        }
        content.append(&changes_group);
    }

    // 3. Live diff preview + inline error display.
    let preview_group = preferences_group("Preview of changes (automatic backup saved)", None);
    let preview_frame = gtk::Box::new(gtk::Orientation::Vertical, 4);
    preview_frame.add_css_class("gsa-code-block");
    let preview_label = label("", "monospace");
    preview_label.set_selectable(true);
    preview_label.set_widget_name(if is_rec {
        "gsa-apply-preview"
    } else {
        "gsa-staged-preview"
    });
    preview_frame.append(&preview_label);
    preview_group.add(&preview_frame);
    content.append(&preview_group);

    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(760)
        .vexpand(true)
        .child(&content)
        .build();
    toolbar.set_content(Some(&scroller));

    // Sticky bottom bar: inline error/warning banner (always visible without scrolling)
    // + Cancel / Apply buttons.
    let bottom_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    bottom_box.set_margin_top(8);
    bottom_box.set_margin_bottom(12);
    bottom_box.set_margin_start(16);
    bottom_box.set_margin_end(16);

    let error_label = label("", "error");
    error_label.set_visible(false);
    error_label.set_widget_name(if is_rec {
        "gsa-apply-error"
    } else {
        "gsa-staged-error"
    });
    bottom_box.append(&error_label);

    let action_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    action_bar.set_halign(gtk::Align::End);

    let cancel_btn = gtk::Button::with_label("Cancel");
    cancel_btn.set_widget_name("gsa-apply-cancel");
    let apply_btn = gtk::Button::with_label(if is_rec { "Apply" } else { "Confirm & Save" });
    apply_btn.set_widget_name(if is_rec {
        "gsa-apply-confirm"
    } else {
        "gsa-staged-confirm"
    });
    apply_btn.add_css_class("suggested-action");

    action_bar.append(&cancel_btn);
    action_bar.append(&apply_btn);
    bottom_box.append(&action_bar);
    toolbar.add_bottom_bar(&bottom_box);
    let toast_overlay = adw::ToastOverlay::new();
    toast_overlay.set_child(Some(&toolbar));
    dialog.set_child(Some(&toast_overlay));

    // Grow-only height fitter: expands the dialog to fit async preview/error content
    // without shrinking or bouncing when toggles swap equally-sized preview text.
    let grow_dialog_to_fit: Rc<dyn Fn()> = {
        let dlg_w = dialog.downgrade();
        let tb_w = toolbar.downgrade();
        let header_w = header.downgrade();
        let content_w = content.downgrade();
        let bottom_w = bottom_box.downgrade();
        Rc::new(move || {
            let (Some(dlg), Some(tb), Some(hdr), Some(body), Some(bot)) = (
                dlg_w.upgrade(),
                tb_w.upgrade(),
                header_w.upgrade(),
                content_w.upgrade(),
                bottom_w.upgrade(),
            ) else {
                return;
            };
            let w = tb.width().max(dialog_width);
            let (_, h_top, _, _) = hdr.measure(gtk::Orientation::Vertical, w);
            let (_, h_body, _, _) = body.measure(gtk::Orientation::Vertical, w);
            let (_, h_bot, _, _) = bot.measure(gtk::Orientation::Vertical, w);
            let target = (h_top + h_body + h_bot + 2).min(820);
            let current = dlg.content_height().max(tb.height());
            if target > current {
                dlg.set_content_height(target);
            }
        })
    };
    if let Some(exp) = manual_exp_opt {
        let grow = grow_dialog_to_fit.clone();
        exp.connect_expanded_notify(move |e| {
            if e.is_expanded() {
                grow();
            }
        });
    }

    // Shared state for live preview & transactional apply
    let store_rc = Rc::new(store);
    let game_key_rc = Rc::new(change_set.game_key.clone());
    let bindings_rc = Rc::new(row_bindings);
    let current_plan: Rc<RefCell<Option<GsaApplyPlan>>> = Rc::new(RefCell::new(None));
    let launcher_target_rc = Rc::new(change_set.launcher_target);
    let enable_launcher_w = enable_launcher_row.as_ref().map(adw::SwitchRow::downgrade);
    let launcher_global_w = launcher_global_row.as_ref().map(adw::SwitchRow::downgrade);
    let bulk_global_w = bulk_global_row_opt.as_ref().map(adw::SwitchRow::downgrade);
    let bulk_game_w = bulk_game_row_opt.as_ref().map(adw::SwitchRow::downgrade);

    let recompute_seq = Rc::new(Cell::new(0u64));
    let applying = Rc::new(Cell::new(false));

    let recompute: Rc<dyn Fn()> = {
        let store_rc = store_rc.clone();
        let game_key_rc = game_key_rc.clone();
        let bindings_rc = bindings_rc.clone();
        let bulk_global_w = bulk_global_w.clone();
        let bulk_game_w = bulk_game_w.clone();
        let preview_w = preview_label.downgrade();
        let error_w = error_label.downgrade();
        let apply_w = apply_btn.downgrade();
        let plan_slot = current_plan.clone();
        let l_target_rc = launcher_target_rc.clone();
        let l_enable_w = enable_launcher_w.clone();
        let l_global_w = launcher_global_w.clone();
        let seq_rc = recompute_seq.clone();
        let applying_rc = applying.clone();
        let grow_rc = grow_dialog_to_fit.clone();
        Rc::new(move || {
            if applying_rc.get() {
                return;
            }
            let (Some(preview_lbl), Some(err_lbl), Some(apply_b)) =
                (preview_w.upgrade(), error_w.upgrade(), apply_w.upgrade())
            else {
                return;
            };
            let write_global = bulk_global_w
                .as_ref()
                .and_then(glib::WeakRef::upgrade)
                .is_none_or(|r| r.is_active());
            let write_game = bulk_game_w
                .as_ref()
                .and_then(glib::WeakRef::upgrade)
                .is_none_or(|r| r.is_active());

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

            for row in bindings_rc.iter() {
                let included = row
                    .include_switch
                    .as_ref()
                    .and_then(glib::WeakRef::upgrade)
                    .is_none_or(|r| r.is_active());
                if !included {
                    continue;
                }
                let to_global = row
                    .global_toggle
                    .as_ref()
                    .and_then(glib::WeakRef::upgrade)
                    .map_or(row.initial_global, |b| b.is_active());
                if is_rec {
                    if to_global {
                        if write_global {
                            global_ops.push(row.op.clone());
                        } else if write_game {
                            game_ops.push(row.op.clone());
                        }
                    } else if write_game {
                        game_ops.push(row.op.clone());
                    }
                } else if to_global {
                    global_ops.push(row.op.clone());
                } else {
                    game_ops.push(row.op.clone());
                }
            }

            let launcher_wanted = enable_launcher && l_target_rc.is_some();
            let profile_wanted = (if is_rec {
                write_global || write_game
            } else {
                true
            }) && (!global_ops.is_empty() || !game_ops.is_empty());

            let seq = seq_rc.get().wrapping_add(1);
            seq_rc.set(seq);
            *plan_slot.borrow_mut() = None;

            if !profile_wanted && !launcher_wanted {
                preview_lbl.set_label(if is_rec && !write_global && !write_game {
                    "Select at least one target profile above."
                } else if is_rec {
                    "No settings selected for the enabled target profiles."
                } else {
                    "No changes to write."
                });
                err_lbl.set_visible(false);
                apply_b.set_sensitive(false);
                return;
            }

            // Keep any existing error banner visible while background preview recomputes
            // so flipping a toggle does not collapse and re-expand the dialog frame.
            apply_b.set_sensitive(false);

            let store_bg = (*store_rc).clone();
            let key_bg = (*game_key_rc).clone();
            let target_bg = (*l_target_rc).clone();
            let seq_done = seq_rc.clone();
            let applying_done = applying_rc.clone();
            let preview_done = preview_w.clone();
            let err_done = error_w.clone();
            let apply_done = apply_w.clone();
            let plan_done = plan_slot.clone();
            let grow_done = grow_rc.clone();

            glib::MainContext::default().spawn_local(async move {
                let res = gtk::gio::spawn_blocking(move || {
                    let (launcher_preview, launcher_warning) =
                        if enable_launcher && let Some(target) = target_bg.as_ref() {
                            (
                                Some(preview_enable_gsa_run(target, launcher_scope)),
                                ensure_launcher_not_running(target).err(),
                            )
                        } else {
                            (None, None)
                        };
                    let plan_res = if profile_wanted {
                        let r = if let Some(key) = key_bg.as_deref() {
                            build_apply_plan(&store_bg, key, &global_ops, &game_ops)
                        } else {
                            build_global_apply_plan(&store_bg, &global_ops)
                        };
                        r.map(Some)
                    } else {
                        Ok(None)
                    };
                    (launcher_preview, launcher_warning, plan_res)
                })
                .await
                .unwrap_or_else(|_| (None, None, Err("Background preview failed.".to_owned())));

                if seq_done.get() != seq || applying_done.get() {
                    return;
                }
                let (Some(preview_lbl), Some(err_lbl), Some(apply_b)) = (
                    preview_done.upgrade(),
                    err_done.upgrade(),
                    apply_done.upgrade(),
                ) else {
                    return;
                };
                let (launcher_preview, launcher_warning, plan_res) = res;
                let mut preview_parts = Vec::new();
                let mut has_profile_write = false;
                match plan_res {
                    Ok(Some(plan)) => {
                        has_profile_write = plan.global_path.is_some()
                            || plan.game_path.is_some()
                            || plan.game_delete;
                        if has_profile_write {
                            preview_parts.push(preview_apply_plan(&plan));
                            *plan_done.borrow_mut() = Some(plan);
                        } else {
                            *plan_done.borrow_mut() = None;
                        }
                    }
                    Ok(None) => {
                        *plan_done.borrow_mut() = None;
                    }
                    Err(err) => {
                        *plan_done.borrow_mut() = None;
                        preview_lbl.set_label("");
                        err_lbl.set_label(&err);
                        err_lbl.set_visible(true);
                        apply_b.set_sensitive(false);
                        grow_done();
                        return;
                    }
                }
                if let Some(lp) = launcher_preview {
                    preview_parts.push(lp);
                }
                if preview_parts.is_empty() {
                    preview_lbl.set_label(
                        "No profile file changes needed — selected settings are already saved.",
                    );
                    err_lbl.set_visible(false);
                    apply_b.set_sensitive(false);
                    grow_done();
                    return;
                }
                preview_lbl.set_label(&preview_parts.join("\n\n"));
                if let Some(warn) = launcher_warning {
                    err_lbl.set_label(&warn);
                    err_lbl.set_visible(true);
                } else {
                    err_lbl.set_visible(false);
                }
                apply_b.set_sensitive(has_profile_write || !preview_parts.is_empty());
                grow_done();
            });
        })
    };

    let suppress_recompute = Rc::new(Cell::new(false));
    if let Some(all_btn) = select_all_btn_opt {
        let rows = include_switches.clone();
        let rec = recompute.clone();
        let suppress = suppress_recompute.clone();
        all_btn.connect_clicked(move |_| {
            suppress.set(true);
            for r in &rows {
                r.set_active(true);
            }
            suppress.set(false);
            rec();
        });
    }
    if let Some(none_btn) = select_none_btn_opt {
        let rows = include_switches.clone();
        let rec = recompute.clone();
        let suppress = suppress_recompute.clone();
        none_btn.connect_clicked(move |_| {
            suppress.set(true);
            for r in &rows {
                r.set_active(false);
            }
            suppress.set(false);
            rec();
        });
    }

    for row in &include_switches {
        let rec = recompute.clone();
        let suppress = suppress_recompute.clone();
        row.connect_active_notify(move |_| {
            if !suppress.get() {
                rec();
            }
        });
    }
    for btn in &scope_toggles {
        let rec = recompute.clone();
        btn.connect_toggled(move |_| rec());
    }
    if let Some(row) = &bulk_global_row_opt {
        let rec = recompute.clone();
        row.connect_active_notify(move |_| rec());
    }
    if let Some(row) = &bulk_game_row_opt {
        let rec = recompute.clone();
        row.connect_active_notify(move |_| rec());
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
        let game_key_rc = game_key_rc.clone();
        let lookup_rc = Rc::new(change_set.lookup);
        let plan_slot = current_plan.clone();
        let l_target_rc = launcher_target_rc.clone();
        let l_enable_w = enable_launcher_w;
        let l_global_w = launcher_global_w;
        let err_w = error_label.downgrade();
        let cancel_w = cancel_btn.downgrade();
        let content_w = content.downgrade();
        let dlg_w = dialog.downgrade();
        let seq_rc = recompute_seq;
        let applying_rc = applying;
        let toast_overlay_w = toast_anchor
            .as_ref()
            .and_then(super::toast_overlay_for)
            .map(|o| o.downgrade());
        let toast_anchor_w = toast_anchor.as_ref().map(gtk::Widget::downgrade);
        let on_applied = Rc::new(on_applied);
        let title_for_toast = game_title_display;
        let grow_apply = grow_dialog_to_fit;

        apply_btn.connect_clicked(move |btn| {
            if applying_rc.get() {
                return;
            }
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

            applying_rc.set(true);
            seq_rc.set(seq_rc.get().wrapping_add(1));
            if let Some(d) = dlg_w.upgrade() {
                d.set_can_close(false);
            }
            btn.set_sensitive(false);
            if let Some(c) = cancel_w.upgrade() {
                c.set_sensitive(false);
            }
            if let Some(body) = content_w.upgrade() {
                body.set_sensitive(false);
            }

            let store_bg = (*store_rc).clone();
            let key_bg = (*game_key_rc).clone();
            let lookup_bg = (*lookup_rc).clone();
            let launcher_action = do_launcher
                .then(|| l_target_rc.as_ref().as_ref().cloned())
                .flatten()
                .map(|t| (t, launcher_scope));
            let plan_slot_c = plan_slot.clone();
            let err_c = err_w.clone();
            let apply_c = btn.downgrade();
            let cancel_c = cancel_w.clone();
            let content_c = content_w.clone();
            let applying_c = applying_rc.clone();
            let dlg_c = dlg_w.clone();
            let overlay_c = toast_overlay_w.clone();
            let anchor_c = toast_anchor_w.clone();
            let on_applied_c = on_applied.clone();
            let toast_title = title_for_toast.clone();
            let grow_c = grow_apply.clone();

            glib::MainContext::default().spawn_local(async move {
                let res = gtk::gio::spawn_blocking(move || {
                    execute_transactional_apply(
                        store_bg,
                        key_bg,
                        plan_opt,
                        lookup_bg,
                        launcher_action,
                    )
                })
                .await
                .unwrap_or_else(|_| {
                    ApplyStepResult::ProfileFailed("Apply failed in background task.".to_owned())
                });

                applying_c.set(false);
                if let Some(d) = dlg_c.upgrade() {
                    d.set_can_close(true);
                }
                if let Some(body) = content_c.upgrade() {
                    body.set_sensitive(true);
                }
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
                            grow_c();
                        }
                    }
                    ApplyStepResult::LauncherFailedAfterProfile { profile, error } => {
                        let saved_profile = profile.is_some();
                        if saved_profile {
                            *plan_slot_c.borrow_mut() = None;
                            on_applied_c(ApplyDialogOutcome {
                                profile,
                                launcher: None,
                                launcher_reverted: false,
                                is_undo: false,
                            });
                        }
                        let msg = if saved_profile {
                            format!("Profile saved, but launcher setup failed: {error}")
                        } else {
                            error
                        };
                        if let Some(err_lbl) = err_c.upgrade() {
                            err_lbl.set_label(&msg);
                            err_lbl.set_visible(true);
                            grow_c();
                        }
                    }
                    ApplyStepResult::Done { outcome, undo } => {
                        if outcome.profile.is_none() && outcome.launcher.is_none() {
                            return;
                        }
                        if let Some(dlg) = dlg_c.upgrade() {
                            dlg.close();
                        }
                        let target = overlay_c
                            .as_ref()
                            .and_then(glib::WeakRef::upgrade)
                            .map(Cast::upcast::<gtk::Widget>)
                            .or_else(|| anchor_c.as_ref().and_then(glib::WeakRef::upgrade));
                        on_applied_c(outcome);
                        if let Some(target) = target {
                            let on_undo = on_applied_c.clone();
                            emit_apply_undo_toast(
                                &target,
                                format!("Applied profile changes for {toast_title}"),
                                *undo,
                                move |restored| on_undo(restored),
                            );
                        }
                    }
                }
            });
        });
    }

    recompute();
    dialog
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
    generation: Rc<Cell<u64>>,
    mutating: Rc<Cell<bool>>,
    body_w: glib::WeakRef<gtk::Box>,
    dialog_w: glib::WeakRef<adw::Dialog>,
}

impl ManagerCtx {
    fn begin_mutation(&self) -> bool {
        if self.mutating.get() {
            return false;
        }
        self.mutating.set(true);
        if let Some(d) = self.dialog_w.upgrade() {
            d.set_can_close(false);
        }
        if let Some(b) = self.body_w.upgrade() {
            b.set_sensitive(false);
        }
        true
    }

    fn finish_mutation(&self) {
        self.mutating.set(false);
        if let Some(d) = self.dialog_w.upgrade() {
            d.set_can_close(true);
        }
        if let Some(b) = self.body_w.upgrade() {
            b.set_sensitive(true);
        }
    }
}

type GameProfileEntries = Vec<(String, Result<Option<GsaLaunchProfile>, String>)>;

struct ManagerSnapshot {
    global: Result<Option<GsaLaunchProfile>, String>,
    games: Result<GameProfileEntries, String>,
}

fn load_manager_snapshot(store: &GsaProfileStore) -> ManagerSnapshot {
    let global = store.load_global();
    let games = store.list_games().map(|ids| {
        ids.into_iter()
            .map(|id| {
                let loaded = store.load_game(&id);
                (id, loaded)
            })
            .collect()
    });
    ManagerSnapshot { global, games }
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
        generation: Rc::new(Cell::new(0)),
        mutating: Rc::new(Cell::new(false)),
        body_w: body.downgrade(),
        dialog_w: dialog.downgrade(),
    };

    spawn_rebuild_manager_body(&body, &ctx);

    dialog
}

fn spawn_rebuild_manager_body(body: &gtk::Box, ctx: &ManagerCtx) {
    spawn_rebuild_manager_body_then(body, ctx, None);
}

type ManagerRebuiltCallback = Box<dyn FnOnce(&gtk::Box)>;

fn spawn_rebuild_manager_body_then(
    body: &gtk::Box,
    ctx: &ManagerCtx,
    on_rebuilt: Option<ManagerRebuiltCallback>,
) {
    let next_gen = ctx.generation.get().wrapping_add(1);
    ctx.generation.set(next_gen);
    let store = (*ctx.store).clone();
    let ctx_c = ctx.clone();
    let body_w = body.downgrade();
    glib::MainContext::default().spawn_local(async move {
        let snapshot = gtk::gio::spawn_blocking(move || load_manager_snapshot(&store))
            .await
            .unwrap_or_else(|_| ManagerSnapshot {
                global: Err("Background profile load failed.".to_owned()),
                games: Err("Background profile load failed.".to_owned()),
            });
        if ctx_c.generation.get() != next_gen {
            return;
        }
        let body_opt = body_w.upgrade();
        if let Some(b) = &body_opt {
            render_manager_body(b, &ctx_c, snapshot);
        }
        ctx_c.finish_mutation();
        if let (Some(b), Some(cb)) = (body_opt.as_ref(), on_rebuilt) {
            cb(b);
        }
    });
}

fn spawn_mutate_and_rebuild(
    _btn: &gtk::Button,
    ctx: &ManagerCtx,
    body: &gtk::Box,
    game_id: Option<String>,
    mutate: impl FnOnce(&mut GsaLaunchProfile) + Send + 'static,
) {
    if !ctx.begin_mutation() {
        return;
    }
    let body_w = body.downgrade();
    let ctx_c = ctx.clone();
    let store = (*ctx.store).clone();
    super::run_bg_result(
        move || Ok(mutate_profile(&store, game_id.as_deref(), mutate)),
        move |res| {
            let ok = res.unwrap_or(false);
            if ok {
                (ctx_c.on_changed)();
                if let Some(b) = body_w.upgrade() {
                    spawn_rebuild_manager_body(&b, &ctx_c);
                } else {
                    ctx_c.finish_mutation();
                }
            } else {
                ctx_c.finish_mutation();
                if let Some(b) = body_w.upgrade() {
                    show_toast(&b, "Could not update profile.");
                }
            }
        },
    );
}

fn render_manager_body(body: &gtk::Box, ctx: &ManagerCtx, snapshot: ManagerSnapshot) {
    super::clear(body);

    // Global profile section
    let global_group = preferences_group(
        "Global profile (all games)",
        Some("Applies to every game launched through gsa-run unless overridden or unset per game."),
    );
    match snapshot.global {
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
            del.connect_clicked(move |btn| {
                if !ctx_c.begin_mutation() {
                    return;
                }
                let btn_w = btn.downgrade();
                let ctx_done = ctx_c.clone();
                let body_done = body_w.clone();
                let store = (*ctx_c.store).clone();
                super::run_bg_result(
                    move || store.delete_global(),
                    move |res| match res {
                        Ok(_) => {
                            (ctx_done.on_changed)();
                            if let Some(b) = body_done.upgrade() {
                                spawn_rebuild_manager_body(&b, &ctx_done);
                            } else {
                                ctx_done.finish_mutation();
                            }
                        }
                        Err(err) => {
                            ctx_done.finish_mutation();
                            if let Some(b) = btn_w.upgrade() {
                                show_toast(&b, &format!("Could not delete global profile: {err}"));
                            }
                        }
                    },
                );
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
    match snapshot.games {
        Ok(entries) if entries.is_empty() => {
            games_group.add(&super::action_row(
                "No per-game profiles saved",
                Some("Game-specific overrides appear here after you apply them."),
            ));
        }
        Ok(entries) => {
            for (id, loaded) in entries {
                let (title, key_hint) = ctx.resolve_game_label(&id);
                match loaded {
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
                        del.connect_clicked(move |btn| {
                            if !ctx_c.begin_mutation() {
                                return;
                            }
                            let btn_w = btn.downgrade();
                            let ctx_done = ctx_c.clone();
                            let body_done = body_w.clone();
                            let id_bg = id_c.clone();
                            let store = (*ctx_c.store).clone();
                            super::run_bg_result(
                                move || store.delete_game(&id_bg),
                                move |res| match res {
                                    Ok(_) => {
                                        (ctx_done.on_changed)();
                                        if let Some(b) = body_done.upgrade() {
                                            spawn_rebuild_manager_body(&b, &ctx_done);
                                        } else {
                                            ctx_done.finish_mutation();
                                        }
                                    }
                                    Err(err) => {
                                        ctx_done.finish_mutation();
                                        if let Some(b) = btn_w.upgrade() {
                                            show_toast(
                                                &b,
                                                &format!("Could not delete profile: {err}"),
                                            );
                                        }
                                    }
                                },
                            );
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
    if !profile.custom_env.is_empty() {
        parts.push(format!("{} custom env", profile.custom_env.len()));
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
        let suppress = Rc::new(Cell::new(false));
        enabled_row.connect_active_notify(move |row| {
            if suppress.get() {
                return;
            }
            let active = row.is_active();
            if !ctx_c.begin_mutation() {
                let row_w = row.downgrade();
                let sup_done = suppress.clone();
                glib::idle_add_local_once(move || {
                    if let Some(r) = row_w.upgrade() {
                        sup_done.set(true);
                        r.set_active(!active);
                        sup_done.set(false);
                    }
                });
                return;
            }
            let row_w = row.downgrade();
            let sup_done = suppress.clone();
            let ctx_done = ctx_c.clone();
            let store = (*ctx_c.store).clone();
            let id_bg = id_c.clone();
            glib::MainContext::default().spawn_local(async move {
                let ok = gtk::gio::spawn_blocking(move || {
                    mutate_profile(&store, id_bg.as_deref(), |p| p.enabled = active)
                })
                .await
                .unwrap_or(false);
                ctx_done.finish_mutation();
                if let Some(r) = row_w.upgrade()
                    && !ok
                {
                    sup_done.set(true);
                    r.set_active(!active);
                    sup_done.set(false);
                    show_toast(&r, "Could not update profile enabled state");
                }
                if ok {
                    (ctx_done.on_changed)();
                }
            });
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
        rm.connect_clicked(move |btn| {
            if let Some(b) = body_w.upgrade() {
                let key_rm = key_to_rm.clone();
                spawn_mutate_and_rebuild(btn, &ctx_c, &b, id_c.clone(), move |p| {
                    p.env.remove(&key_rm);
                });
            }
        });
        row.add_suffix(&rm);
        group.add(&row);
    }

    for (k, v) in &profile.custom_env {
        let row = super::action_row(&format!("{k}={v}"), Some("Custom environment variable"));
        let rm = delete_button("Remove custom entry");
        let ctx_c = ctx.clone();
        let key_to_rm = k.clone();
        let id_c = game_id.map(str::to_owned);
        let body_w = body.downgrade();
        rm.connect_clicked(move |btn| {
            if let Some(b) = body_w.upgrade() {
                let key_rm = key_to_rm.clone();
                spawn_mutate_and_rebuild(btn, &ctx_c, &b, id_c.clone(), move |p| {
                    p.custom_env.remove(&key_rm);
                });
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
        rm.connect_clicked(move |btn| {
            if let Some(b) = body_w.upgrade() {
                let key_rm = key_to_rm.clone();
                spawn_mutate_and_rebuild(btn, &ctx_c, &b, id_c.clone(), move |p| {
                    p.unset.remove(&key_rm);
                });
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
        rm.connect_clicked(move |btn| {
            if let Some(b) = body_w.upgrade() {
                spawn_mutate_and_rebuild(btn, &ctx_c, &b, id_c.clone(), move |p| {
                    p.wrappers.retain(|existing| *existing != w);
                });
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
        rm.connect_clicked(move |btn| {
            if let Some(b) = body_w.upgrade() {
                spawn_mutate_and_rebuild(btn, &ctx_c, &b, id_c.clone(), move |p| {
                    p.gamescope = None;
                });
            }
        });
        row.add_suffix(&rm);
        group.add(&row);
    }

    let del_row = super::action_row(
        "Delete global profile",
        Some("Removes your saved global defaults cleanly."),
    );
    let del_btn = gtk::Button::with_label("Delete");
    del_btn.add_css_class("destructive-action");
    del_btn.set_valign(gtk::Align::Center);
    del_btn.set_widget_name("gsa-delete-global-profile");
    let ctx_c = ctx.clone();
    let body_w = body.downgrade();
    del_btn.connect_clicked(move |btn| {
        if !ctx_c.begin_mutation() {
            return;
        }
        let btn_w = btn.downgrade();
        let ctx_done = ctx_c.clone();
        let body_done = body_w.clone();
        let store = (*ctx_c.store).clone();
        glib::MainContext::default().spawn_local(async move {
            let res = gtk::gio::spawn_blocking(move || {
                let backup = store.load_global().ok().flatten();
                store.delete_global().map(|_| backup)
            })
            .await
            .unwrap_or_else(|_| Err("Background delete failed.".to_owned()));
            match res {
                Ok(backup) => {
                    (ctx_done.on_changed)();
                    if let Some(b) = body_done.upgrade() {
                        let on_rebuilt =
                            backup.map(|saved| {
                                let ctx_u = ctx_done.clone();
                                Box::new(move |rebuilt_body: &gtk::Box| {
                                    let b_u = rebuilt_body.downgrade();
                                    show_undo_toast(
                                        rebuilt_body,
                                        "Deleted Global profile",
                                        move || {
                                            if !ctx_u.begin_mutation() {
                                                return;
                                            }
                                            let store_u = (*ctx_u.store).clone();
                                            let saved_u = saved.clone();
                                            let ctx_after = ctx_u.clone();
                                            let b_after = b_u.clone();
                                            glib::MainContext::default().spawn_local(async move {
                                        let res = gtk::gio::spawn_blocking(move || {
                                            store_u.save_global(&saved_u)
                                        })
                                        .await
                                        .unwrap_or_else(|_| {
                                            Err("Restore failed in background task.".to_owned())
                                        });
                                        match res {
                                            Ok(_) => {
                                                (ctx_after.on_changed)();
                                                if let Some(body) = b_after.upgrade() {
                                                    spawn_rebuild_manager_body(&body, &ctx_after);
                                                    show_toast(&body, "Restored Global profile");
                                                } else {
                                                    ctx_after.finish_mutation();
                                                }
                                            }
                                            Err(err) => {
                                                ctx_after.finish_mutation();
                                                if let Some(body) = b_after.upgrade() {
                                                    show_toast(
                                                        &body,
                                                        &format!(
                                                            "Could not restore profile: {err}"
                                                        ),
                                                    );
                                                }
                                            }
                                        }
                                    });
                                        },
                                    );
                                }) as Box<dyn FnOnce(&gtk::Box)>
                            });
                        spawn_rebuild_manager_body_then(&b, &ctx_done, on_rebuilt);
                    } else {
                        ctx_done.finish_mutation();
                    }
                }
                Err(err) => {
                    ctx_done.finish_mutation();
                    if let Some(b) = btn_w.upgrade() {
                        show_toast(&b, &format!("Could not delete global profile: {err}"));
                    }
                }
            }
        });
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
        let suppress = Rc::new(Cell::new(false));
        enabled_row.connect_active_notify(move |row| {
            if suppress.get() {
                return;
            }
            let active = row.is_active();
            if !ctx_c.begin_mutation() {
                let row_w = row.downgrade();
                let sup_done = suppress.clone();
                glib::idle_add_local_once(move || {
                    if let Some(r) = row_w.upgrade() {
                        sup_done.set(true);
                        r.set_active(!active);
                        sup_done.set(false);
                    }
                });
                return;
            }
            let row_w = row.downgrade();
            let sup_done = suppress.clone();
            let ctx_done = ctx_c.clone();
            let id_bg = id_c.clone();
            let store = (*ctx_c.store).clone();
            let exp_done = exp_w.clone();
            let body_done = body_w.clone();
            let hint_c = key_hint.clone();
            glib::MainContext::default().spawn_local(async move {
                let (ok, reloaded) = gtk::gio::spawn_blocking(move || {
                    let ok = mutate_profile(&store, Some(&id_bg), |p| p.enabled = active);
                    let reloaded = if ok {
                        Some(store.load_game(&id_bg))
                    } else {
                        None
                    };
                    (ok, reloaded)
                })
                .await
                .unwrap_or((false, None));
                if ok {
                    (ctx_done.on_changed)();
                    match reloaded {
                        Some(Ok(Some(updated))) => {
                            ctx_done.finish_mutation();
                            if let Some(exp_u) = exp_done.upgrade() {
                                let summary = match &hint_c {
                                    Some(k) => {
                                        format!("{} · {k}", format_profile_summary(&updated))
                                    }
                                    None => format_profile_summary(&updated),
                                };
                                exp_u.set_subtitle(&summary);
                            }
                        }
                        Some(Ok(None)) => {
                            if let Some(b) = body_done.upgrade() {
                                spawn_rebuild_manager_body(&b, &ctx_done);
                            } else {
                                ctx_done.finish_mutation();
                            }
                        }
                        _ => {
                            ctx_done.finish_mutation();
                        }
                    }
                } else {
                    ctx_done.finish_mutation();
                    if let Some(r) = row_w.upgrade() {
                        sup_done.set(true);
                        r.set_active(!active);
                        sup_done.set(false);
                        show_toast(&r, "Could not update profile enabled state");
                    }
                }
            });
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
        rm.connect_clicked(move |btn| {
            if let Some(b) = body_w.upgrade() {
                let key_rm = key_to_rm.clone();
                spawn_mutate_and_rebuild(btn, &ctx_c, &b, Some(id_c.clone()), move |p| {
                    p.env.remove(&key_rm);
                });
            }
        });
        row.add_suffix(&rm);
        exp.add_row(&row);
    }

    for (k, v) in &profile.custom_env {
        let row = super::action_row(&format!("{k}={v}"), Some("Custom environment override"));
        let rm = delete_button("Remove custom entry");
        let ctx_c = ctx.clone();
        let key_to_rm = k.clone();
        let id_c = game_id.to_owned();
        let body_w = body.downgrade();
        rm.connect_clicked(move |btn| {
            if let Some(b) = body_w.upgrade() {
                let key_rm = key_to_rm.clone();
                spawn_mutate_and_rebuild(btn, &ctx_c, &b, Some(id_c.clone()), move |p| {
                    p.custom_env.remove(&key_rm);
                });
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
        rm.connect_clicked(move |btn| {
            if let Some(b) = body_w.upgrade() {
                let key_rm = key_to_rm.clone();
                spawn_mutate_and_rebuild(btn, &ctx_c, &b, Some(id_c.clone()), move |p| {
                    p.unset.remove(&key_rm);
                });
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
        rm.connect_clicked(move |btn| {
            if let Some(b) = body_w.upgrade() {
                spawn_mutate_and_rebuild(btn, &ctx_c, &b, Some(id_c.clone()), move |p| {
                    p.wrappers.retain(|existing| *existing != w);
                });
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
        rm.connect_clicked(move |btn| {
            if let Some(b) = body_w.upgrade() {
                spawn_mutate_and_rebuild(btn, &ctx_c, &b, Some(id_c.clone()), move |p| {
                    p.disable_wrappers.remove(&w);
                });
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
        rm.connect_clicked(move |btn| {
            if let Some(b) = body_w.upgrade() {
                spawn_mutate_and_rebuild(btn, &ctx_c, &b, Some(id_c.clone()), move |p| {
                    p.gamescope = None;
                });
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
        if !ctx_c.begin_mutation() {
            return;
        }
        let btn_w = btn.downgrade();
        let ctx_done = ctx_c.clone();
        let id_bg = id_c.clone();
        let id_after = id_c.clone();
        let body_done = body_w.clone();
        let store = (*ctx_c.store).clone();
        glib::MainContext::default().spawn_local(async move {
            let res = gtk::gio::spawn_blocking(move || {
                let backup = store.load_game(&id_bg).ok().flatten();
                store.delete_game(&id_bg).map(|_| backup)
            })
            .await
            .unwrap_or_else(|_| Err("Background delete failed.".to_owned()));
            match res {
                Ok(backup) => {
                    (ctx_done.on_changed)();
                    if let Some(b) = body_done.upgrade() {
                        let on_rebuilt = backup.map(|saved| {
                            let ctx_u = ctx_done.clone();
                            let id_u = id_after.clone();
                            Box::new(move |rebuilt_body: &gtk::Box| {
                                let b_u = rebuilt_body.downgrade();
                                show_undo_toast(
                                    rebuilt_body,
                                    "Deleted per-game profile",
                                    move || {
                                        if !ctx_u.begin_mutation() {
                                            return;
                                        }
                                        let store_u = (*ctx_u.store).clone();
                                        let id_r = id_u.clone();
                                        let saved_u = saved.clone();
                                        let ctx_after = ctx_u.clone();
                                        let b_after = b_u.clone();
                                        glib::MainContext::default().spawn_local(async move {
                                            let res = gtk::gio::spawn_blocking(move || {
                                                store_u.save_game(&id_r, &saved_u)
                                            })
                                            .await
                                            .unwrap_or_else(|_| {
                                                Err("Restore failed in background task.".to_owned())
                                            });
                                            match res {
                                                Ok(_) => {
                                                    (ctx_after.on_changed)();
                                                    if let Some(body) = b_after.upgrade() {
                                                        spawn_rebuild_manager_body(
                                                            &body, &ctx_after,
                                                        );
                                                        show_toast(
                                                            &body,
                                                            "Restored per-game profile",
                                                        );
                                                    } else {
                                                        ctx_after.finish_mutation();
                                                    }
                                                }
                                                Err(err) => {
                                                    ctx_after.finish_mutation();
                                                    if let Some(body) = b_after.upgrade() {
                                                        show_toast(
                                                            &body,
                                                            &format!(
                                                                "Could not restore profile: {err}"
                                                            ),
                                                        );
                                                    }
                                                }
                                            }
                                        });
                                    },
                                );
                            }) as Box<dyn FnOnce(&gtk::Box)>
                        });
                        spawn_rebuild_manager_body_then(&b, &ctx_done, on_rebuilt);
                    } else {
                        ctx_done.finish_mutation();
                    }
                }
                Err(err) => {
                    ctx_done.finish_mutation();
                    if let Some(b) = btn_w.upgrade() {
                        show_toast(&b, &format!("Could not delete profile: {err}"));
                    }
                }
            }
        });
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
    let change_set = ProfileChangeSet::from_staged_draft(&ctx, &draft);
    present_change_set(parent, change_set, on_applied);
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

/// Build the unified **Review & Apply** dialog for staged catalog edits (used by tests).
#[cfg(test)]
pub(super) fn open_staged_with_store(
    store: GsaProfileStore,
    ctx: StagedReviewContext,
    draft: StagedProfileDraft,
    on_applied: impl Fn(ApplyDialogOutcome) + 'static,
) -> adw::Dialog {
    let change_set = ProfileChangeSet::from_staged_draft(&ctx, &draft);
    open_change_set_with_store(store, change_set, None, on_applied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gsa_launch::gamescope_profile::GsaGamescopeConfig;

    #[test]
    fn execute_transactional_apply_sets_launcher_undo_only_when_newly_enabled_with_backup() {
        let tmp = tempfile::tempdir().unwrap();
        let store = GsaProfileStore::with_root(tmp.path().join("launch"));
        let game_yaml = tmp.path().join("lutris/games/sample.yml");
        let system_yaml = tmp.path().join("lutris/system.yml");
        std::fs::create_dir_all(game_yaml.parent().unwrap()).unwrap();
        std::fs::write(&game_yaml, "game:\n  exe: /games/S/s.exe\n").unwrap();

        let target = LauncherTarget::Lutris {
            game_yaml: game_yaml.clone(),
            system_yaml,
        };

        // 1. Newly enabled -> already_enabled == false && backup_file.is_some() => launcher_undo is Some
        let res_new = execute_transactional_apply(
            store.clone(),
            None,
            None,
            None,
            Some((target.clone(), LauncherWriteScope::PerGame)),
        );
        match res_new {
            ApplyStepResult::Done { outcome, undo } => {
                let l_out = outcome.launcher.expect("launcher outcome");
                assert!(!l_out.already_enabled);
                assert!(l_out.backup_file.is_some());
                assert!(
                    undo.launcher_undo.is_some(),
                    "newly enabled launcher must populate launcher_undo"
                );
            }
            _ => panic!("expected Done"),
        }

        // 2. Already enabled -> already_enabled == true => launcher_undo must be None,
        //    and calling undo.restore() must leave the launcher config untouched.
        let res_existing = execute_transactional_apply(
            store,
            None,
            None,
            None,
            Some((target, LauncherWriteScope::PerGame)),
        );
        match res_existing {
            ApplyStepResult::Done { outcome, undo } => {
                let l_out = outcome.launcher.expect("launcher outcome");
                assert!(l_out.already_enabled);
                assert!(
                    undo.launcher_undo.is_none(),
                    "already-enabled launcher must NOT populate launcher_undo"
                );
                undo.restore().unwrap();
                assert!(
                    std::fs::read_to_string(&game_yaml)
                        .unwrap()
                        .contains("gsa-run"),
                    "undo when launcher was already enabled must not strip gsa-run"
                );
            }
            _ => panic!("expected Done"),
        }
    }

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
            until(|| {
                mgr.is_mapped()
                    && mgr.can_close()
                    && descendants(&mgr)
                        .into_iter()
                        .any(|w| w.widget_name() == format!("gsa-manage-game-{game_id}"))
            });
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
            until(|| {
                mgr.can_close()
                    && descendants(&mgr)
                        .into_iter()
                        .find(|w| w.widget_name() == format!("gsa-manage-game-{game_id}"))
                        .and_then(|w| w.downcast::<adw::ExpanderRow>().ok())
                        .is_some_and(|r| {
                            let s = r.subtitle();
                            s.contains("Disabled") && s.contains("Gamescope")
                        })
            });

            // Toggle back ON, then click trash button on Gamescope row -> profile file deleted cleanly
            let enabled_sw = descendants(&mgr)
                .into_iter()
                .filter_map(|w| w.downcast::<adw::SwitchRow>().ok())
                .find(|r| r.title() == "Profile enabled")
                .expect("Profile enabled SwitchRow after rebuild");
            enabled_sw.set_active(true);
            until(|| {
                mgr.can_close()
                    && descendants(&mgr)
                        .into_iter()
                        .find(|w| w.widget_name() == format!("gsa-manage-game-{game_id}"))
                        .and_then(|w| w.downcast::<adw::ExpanderRow>().ok())
                        .is_some_and(|r| {
                            let s = r.subtitle();
                            s.contains("Enabled") && s.contains("Gamescope")
                        })
            });
            let gs_rm = descendants(&mgr)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .find(|b| b.tooltip_text().as_deref() == Some("Remove Gamescope override"))
                .expect("Gamescope trash button");
            gs_rm.emit_clicked();
            until(|| mgr.can_close() && store.load_game(game_id).unwrap().is_none());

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
                gsa_launch::tweak_catalog::StagedEnvAction::Set("1".into()),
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
            until(|| {
                staged_dlg.is_mapped()
                    && descendants(&staged_dlg)
                        .into_iter()
                        .find(|w| w.widget_name() == "gsa-staged-confirm")
                        .is_some_and(|w| w.is_sensitive())
            });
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

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn manager_dialog_offloads_env_removal_and_delete_mutations() {
        use crate::desktop::tests::{descendants, on_gtk_thread, settle, until};

        on_gtk_thread(|| {
            let tmp = tempfile::tempdir().unwrap();
            let store = GsaProfileStore::with_root(tmp.path().join("launch"));
            let game_id = "steam-native-2183900-0123456789ab";

            let mut global = GsaLaunchProfile::new_empty();
            global.env.insert("PROTON_USE_NTSYNC".into(), "1".into());
            store.save_global(&global).unwrap();

            let mut game = GsaLaunchProfile::new_empty();
            game.env.insert("DXVK_FRAME_RATE".into(), "120".into());
            store.save_game(game_id, &game).unwrap();

            let window = adw::Window::builder()
                .default_width(800)
                .default_height(700)
                .build();
            window.add_css_class("gsa-workspace");
            window.present();
            until(|| window.is_mapped());
            settle();

            let changes = Rc::new(Cell::new(0usize));
            let changes_cb = changes.clone();
            let mgr =
                open_manager_with_store(store.clone(), Some(game_id), Some("SM2"), move || {
                    changes_cb.set(changes_cb.get() + 1);
                });
            mgr.present(Some(&window));
            until(|| {
                mgr.is_mapped()
                    && descendants(&mgr)
                        .into_iter()
                        .any(|w| w.widget_name() == "gsa-delete-global-profile")
            });
            settle();

            // Remove global env entry via offloaded spawn_blocking mutation.
            let rm_env = descendants(&mgr)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .find(|b| b.tooltip_text().as_deref() == Some("Remove entry"))
                .expect("Remove entry button");
            rm_env.emit_clicked();
            // Wait for write + body rebuild to complete before clicking sibling delete button.
            until(|| {
                changes.get() >= 1
                    && store
                        .load_global()
                        .unwrap()
                        .is_some_and(|g| g.env.is_empty())
                    && descendants(&mgr)
                        .into_iter()
                        .find(|w| w.widget_name() == format!("gsa-delete-game-{game_id}"))
                        .is_some_and(|w| w.is_sensitive())
            });

            // Delete per-game profile via offloaded spawn_blocking deletion.
            let del_game = descendants(&mgr)
                .into_iter()
                .find(|w| w.widget_name() == format!("gsa-delete-game-{game_id}"))
                .and_then(|w| w.downcast::<gtk::Button>().ok())
                .expect("delete game profile button");
            del_game.emit_clicked();
            until(|| {
                changes.get() >= 2 && mgr.can_close() && store.load_game(game_id).unwrap().is_none()
            });

            // Also verify ManagerCtx::begin_mutation serializes concurrent mutations and disables body.
            let mut extra = GsaLaunchProfile::new_empty();
            extra.env.insert("PROTON_LOG".into(), "1".into());
            store.save_game(game_id, &extra).unwrap();
            mgr.close();
            until(|| !mgr.is_mapped());

            let mgr2 = open_manager_with_store(store.clone(), Some(game_id), Some("SM2"), || {});
            mgr2.present(Some(&window));
            until(|| {
                mgr2.is_mapped()
                    && descendants(&mgr2)
                        .into_iter()
                        .any(|w| w.widget_name() == format!("gsa-delete-game-{game_id}"))
            });
            settle();
            let del2 = descendants(&mgr2)
                .into_iter()
                .find(|w| w.widget_name() == format!("gsa-delete-game-{game_id}"))
                .and_then(|w| w.downcast::<gtk::Button>().ok())
                .expect("del2");
            let sw2 = descendants(&mgr2)
                .into_iter()
                .filter_map(|w| w.downcast::<adw::SwitchRow>().ok())
                .find(|r| r.title() == "Profile enabled")
                .expect("sw2");
            del2.emit_clicked();
            // Immediately after clicking Delete, sibling Profile enabled switch must be insensitive
            // and a programmatic toggle must be ignored rather than racing disk state.
            assert!(!sw2.is_sensitive());
            sw2.set_active(false);
            until(|| {
                mgr2.can_close() && store.load_game(game_id).unwrap().is_none() && sw2.is_active()
            });
            assert!(store.load_global().unwrap().is_some_and(|g| g.enabled));

            mgr2.close();
            until(|| !mgr2.is_mapped());
            window.close();
            settle();
        });
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn undo_toast_fires_callback_and_propagates_launcher_reverted_after_trigger_dropped() {
        use crate::desktop::tests::{descendants, on_gtk_thread, settle, until};
        use gsa_collect::launcher_setup::LauncherTarget;

        on_gtk_thread(|| {
            let tmp = tempfile::tempdir().unwrap();
            let store = GsaProfileStore::with_root(tmp.path().join("launch"));
            let game_yaml = tmp.path().join("lutris_game.yml");
            std::fs::write(&game_yaml, "slug: undo-test\ngame:\n  exe: /bin/true\n").unwrap();
            let game_id = "lutris-native-undo";

            let overlay = adw::ToastOverlay::new();
            let container = gtk::Box::new(gtk::Orientation::Vertical, 6);
            let trigger = gtk::Button::with_label("Apply");
            container.append(&trigger);
            overlay.set_child(Some(&container));

            let window = adw::Window::builder()
                .default_width(720)
                .default_height(520)
                .content(&overlay)
                .build();
            window.add_css_class("gsa-workspace");
            window.present();
            until(|| window.is_mapped());
            settle();

            let outcomes: Rc<RefCell<Vec<ApplyDialogOutcome>>> = Rc::new(RefCell::new(Vec::new()));
            let outcomes_cb = outcomes.clone();

            let review_ctx = StagedReviewContext {
                launcher: "Lutris".into(),
                game_title: Some("Undo Test".into()),
                game_key: Some(game_id.into()),
                lookup: None,
                launcher_target: Some(LauncherTarget::Lutris {
                    game_yaml: game_yaml.clone(),
                    system_yaml: tmp.path().join("system.yml"),
                }),
                gsa_wrapper_active: false,
                setup_label: None,
                setup_command: None,
                setup_note: None,
            };
            let mut draft = StagedProfileDraft::default();
            draft.game_env.insert(
                "PROTON_USE_NTSYNC".into(),
                gsa_launch::tweak_catalog::StagedEnvAction::Set("1".into()),
            );
            let cs = ProfileChangeSet::from_staged_draft(&review_ctx, &draft);

            let dlg = open_change_set_with_store(
                store.clone(),
                cs,
                Some(trigger.clone().upcast::<gtk::Widget>()),
                move |out| {
                    outcomes_cb.borrow_mut().push(out);
                },
            );
            dlg.present(Some(&window));
            until(|| {
                dlg.is_mapped()
                    && descendants(&dlg)
                        .into_iter()
                        .find(|w| w.widget_name() == "gsa-staged-confirm")
                        .is_some_and(|w| w.is_sensitive())
            });
            settle();

            let confirm = descendants(&dlg)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-staged-confirm")
                .and_then(|w| w.downcast::<gtk::Button>().ok())
                .expect("staged confirm");
            confirm.emit_clicked();
            until(|| !dlg.is_mapped() && outcomes.borrow().len() == 1);
            settle();

            assert!(outcomes.borrow()[0].launcher.is_some());
            assert!(!outcomes.borrow()[0].launcher_reverted);

            // Simulate reassessment rebuilding SettingsView and dropping the original trigger button.
            container.remove(&trigger);
            drop(trigger);
            settle();

            let undo_btn = descendants(&overlay)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .find(|b| b.label().as_deref() == Some("Undo"))
                .expect("Undo button inside persistent ToastOverlay");
            undo_btn.emit_clicked();
            until(|| outcomes.borrow().len() == 2);
            settle();

            let restored = &outcomes.borrow()[1];
            assert!(restored.launcher_reverted);
            assert!(store.load_game(game_id).unwrap().is_none());
            let has_restored_toast = descendants(&overlay)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Label>().ok())
                .any(|l| l.text().contains("Restored previous settings"));
            assert!(has_restored_toast);

            window.close();
            settle();
        });
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn recompute_does_not_reenable_apply_or_overwrite_plan_while_applying() {
        use crate::desktop::tests::{descendants, on_gtk_thread, settle, until};

        on_gtk_thread(|| {
            let tmp = tempfile::tempdir().unwrap();
            let store = GsaProfileStore::with_root(tmp.path().join("launch"));
            let game_id = "steam-native-777-recompute-guard";

            let window = adw::Window::builder()
                .default_width(720)
                .default_height(520)
                .build();
            window.add_css_class("gsa-workspace");
            window.present();
            until(|| window.is_mapped());
            settle();

            let outcomes: Rc<RefCell<Vec<ApplyDialogOutcome>>> = Rc::new(RefCell::new(Vec::new()));
            let outcomes_cb = outcomes.clone();
            let review_ctx = StagedReviewContext {
                launcher: "Steam".into(),
                game_title: Some("Guard Test".into()),
                game_key: Some(game_id.into()),
                lookup: None,
                launcher_target: None,
                gsa_wrapper_active: true,
                setup_label: None,
                setup_command: None,
                setup_note: None,
            };
            let mut draft = StagedProfileDraft::default();
            draft.game_env.insert(
                "PROTON_USE_NTSYNC".into(),
                gsa_launch::tweak_catalog::StagedEnvAction::Set("1".into()),
            );
            let cs = ProfileChangeSet::from_staged_draft(&review_ctx, &draft);

            let dlg = open_change_set_with_store(store.clone(), cs, None, move |out| {
                outcomes_cb.borrow_mut().push(out);
            });
            dlg.present(Some(&window));
            until(|| {
                dlg.is_mapped()
                    && descendants(&dlg)
                        .into_iter()
                        .find(|w| w.widget_name() == "gsa-staged-confirm")
                        .is_some_and(|w| w.is_sensitive())
            });
            settle();

            let confirm = descendants(&dlg)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-staged-confirm")
                .and_then(|w| w.downcast::<gtk::Button>().ok())
                .expect("staged confirm");
            let cancel = descendants(&dlg)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-apply-cancel")
                .and_then(|w| w.downcast::<gtk::Button>().ok())
                .expect("apply cancel");
            let scope_toggle = descendants(&dlg)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::ToggleButton>().ok())
                .find(|t| t.label().as_deref() == Some("Global"))
                .expect("Global scope toggle inside content");

            confirm.emit_clicked();
            // Immediately while applying is in flight: confirm, cancel, and content controls
            // must be disabled, and triggering recompute via a toggle inside content must not
            // re-enable confirm or clear current_plan.
            assert!(!confirm.is_sensitive());
            assert!(!cancel.is_sensitive());
            assert!(!scope_toggle.is_sensitive());
            scope_toggle.set_active(true);
            assert!(!confirm.is_sensitive());

            until(|| !dlg.is_mapped() && outcomes.borrow().len() == 1);
            let saved = store
                .load_game(game_id)
                .unwrap()
                .expect("game profile saved");
            assert_eq!(
                saved.env.get("PROTON_USE_NTSYNC").map(String::as_str),
                Some("1")
            );
            assert!(store.load_global().unwrap().is_none());

            window.close();
            settle();
        });
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn apply_dialog_resizes_to_fit_error_banner_without_scrolling() {
        use crate::desktop::tests::{descendants, on_gtk_thread, settle, until};
        use gsa_collect::launcher_setup::LauncherTarget;

        on_gtk_thread(|| {
            let tmp = tempfile::tempdir().unwrap();
            let store = GsaProfileStore::with_root(tmp.path().join("launch"));
            // Point game_yaml at a directory so enabling Lutris fails on apply and populates
            // the sticky error banner through the real dialog error path.
            let bad_game_yaml = tmp.path().join("not_a_yaml_dir");
            std::fs::create_dir(&bad_game_yaml).unwrap();

            let window = adw::Window::builder()
                .default_width(1200)
                .default_height(840)
                .build();
            window.add_css_class("gsa-workspace");
            window.present();
            until(|| window.is_mapped());
            settle();

            let review_ctx = StagedReviewContext {
                launcher: "Lutris".into(),
                game_title: Some("World of Warcraft".into()),
                game_key: Some("lutris-native-wow".into()),
                lookup: None,
                launcher_target: Some(LauncherTarget::Lutris {
                    game_yaml: bad_game_yaml,
                    system_yaml: tmp.path().join("system.yml"),
                }),
                gsa_wrapper_active: false,
                setup_label: None,
                setup_command: Some("gsa-run".into()),
                setup_note: Some("Set Command prefix in Lutris.".into()),
            };
            let cs =
                ProfileChangeSet::from_staged_draft(&review_ctx, &StagedProfileDraft::default());
            let dlg = open_change_set_with_store(store, cs, None, |_| {});

            dlg.present(Some(&window));
            until(|| {
                dlg.is_mapped()
                    && descendants(&dlg)
                        .into_iter()
                        .find(|w| w.widget_name() == "gsa-staged-confirm")
                        .is_some_and(|w| w.is_sensitive())
            });
            settle();

            // Trigger a real launcher error via Confirm so the sticky error banner appears
            // and grow_dialog_to_fit expands the dialog.
            let confirm = descendants(&dlg)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-staged-confirm")
                .and_then(|w| w.downcast::<gtk::Button>().ok())
                .expect("confirm button");
            confirm.emit_clicked();
            until(|| {
                descendants(&dlg)
                    .into_iter()
                    .find(|w| w.widget_name() == "gsa-staged-error")
                    .is_some_and(|w| w.is_visible())
            });
            settle();

            let scroller = descendants(&dlg)
                .into_iter()
                .find_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
                .expect("dialog scroller");
            let vadj = scroller.vadjustment();
            if window.height() >= 800 {
                let overflow = vadj.upper() - vadj.page_size();
                assert!(
                    overflow <= 1.0,
                    "expected dialog to fit without vertical scrolling on {}x{} window, got page={} upper={} (overflow={overflow})",
                    window.width(),
                    window.height(),
                    vadj.page_size(),
                    vadj.upper(),
                );
            }

            // Toggling the global Lutris switch must not shrink/bounce the dialog height.
            let global_sw = descendants(&dlg)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-launcher-global")
                .and_then(|w| w.downcast::<adw::SwitchRow>().ok())
                .expect("global switch");
            let height_before = dlg.content_height();
            global_sw.set_active(true);
            until(|| confirm.is_sensitive());
            settle();
            let height_after_on = dlg.content_height();
            assert!(
                height_after_on >= height_before,
                "dialog must not shrink when toggling global switch on ({height_before} -> {height_after_on})"
            );

            global_sw.set_active(false);
            until(|| confirm.is_sensitive());
            settle();
            let height_after_off = dlg.content_height();
            assert_eq!(
                height_after_off, height_after_on,
                "dialog must stay steady when toggling global switch back off"
            );

            dlg.close();
            until(|| !dlg.is_mapped());
            window.close();
            settle();
        });
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn recommendation_dialog_previews_per_game_unshadow_when_global_already_has_items() {
        use crate::desktop::tests::{descendants, on_gtk_thread, settle, until};

        on_gtk_thread(|| {
            let tmp = tempfile::tempdir().unwrap();
            let store = GsaProfileStore::with_root(tmp.path().join("launch"));
            let game_key = "steam-native-2406770-9f2e07348c95";

            let mut global = GsaLaunchProfile::default();
            global
                .env
                .insert("PROTON_LOCAL_SHADER_CACHE".into(), "1".into());
            global.wrappers.push(GsaWrapper::GamePerformance);
            store.save_global(&global).unwrap();

            let mut game = GsaLaunchProfile::default();
            game.env
                .insert("DXVK_CONFIG".into(), "dxgi.syncInterval=0".into());
            game.unset.insert("PROTON_LOCAL_SHADER_CACHE".into());
            game.disable_wrappers.insert(GsaWrapper::GamePerformance);
            store.save_game(game_key, &game).unwrap();

            let window = adw::Window::builder()
                .default_width(900)
                .default_height(700)
                .build();
            window.present();
            until(|| window.is_mapped());
            settle();

            let items = vec![
                ProfileItem {
                    name: "PROTON_LOCAL_SHADER_CACHE".into(),
                    value: Some("1".into()),
                    action: ProfileAction::Enable,
                    scope: ProfileScopeAdvice::GlobalDefault,
                    scope_reason: "",
                },
                ProfileItem {
                    name: "game-performance".into(),
                    value: None,
                    action: ProfileAction::Enable,
                    scope: ProfileScopeAdvice::GlobalDefault,
                    scope_reason: "",
                },
            ];
            let change_set = ProfileChangeSet::from_recommendations(
                "Steam", "Bodycam", game_key, None, None, true, None, None, None, &items,
            );
            let dlg = open_change_set_with_store(store.clone(), change_set, None, |_| {});
            dlg.present(Some(&window));
            until(|| dlg.is_mapped());
            settle();

            let confirm = descendants(&dlg)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-apply-confirm")
                .and_then(|w| w.downcast::<gtk::Button>().ok())
                .expect("apply button");
            let preview = descendants(&dlg)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-apply-preview")
                .and_then(|w| w.downcast::<gtk::Label>().ok())
                .expect("preview label");

            until(|| !preview.label().is_empty() && confirm.is_sensitive());
            let txt = preview.label().to_string();
            assert!(
                txt.contains("clear per-game override for PROTON_LOCAL_SHADER_CACHE"),
                "expected preview to clear per-game unset, got: {txt}"
            );
            assert!(
                txt.contains("clear per-game override for wrapper game-performance"),
                "expected preview to clear per-game disabled wrapper, got: {txt}"
            );
            assert!(confirm.is_sensitive());

            confirm.emit_clicked();
            until(|| !dlg.is_mapped());
            settle();

            let eff = store.load_effective(Some(game_key)).unwrap();
            assert_eq!(eff.env["PROTON_LOCAL_SHADER_CACHE"].value, "1");
            assert!(
                eff.wrappers
                    .iter()
                    .any(|w| w.wrapper == GsaWrapper::GamePerformance)
            );
            assert_eq!(eff.env["DXVK_CONFIG"].value, "dxgi.syncInterval=0");

            window.close();
            settle();
        });
    }
}
