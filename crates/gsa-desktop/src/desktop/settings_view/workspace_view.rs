//! Clean single-column Advice workspace (Option A) and Gamescope/Tweaks tab hosts.
use super::{
    CleanFpsConflictAction, CleanFpsConflictResult, OpenDetail, RecheckAction, RemediateAction,
    priority_badge, priority_style, value_comparison,
};
use crate::desktop::{
    apply_profile_dialog::{self, ProfileChangeSet, StagedReviewContext},
    async_guard::RequestGate,
    clear, code_preview_block,
    detail_view::DetailContent,
    expander, heading, label, show_toast, show_undo_toast,
    system_fix::{
        AdminApplyAvailability, HostSystemEnv, SystemFixKind, build_plan, present_apply_dialog,
    },
    tweaks_view::{
        AdviceOverlay, TweaksContext, TweaksView, WeakTweaksView, discovered_gpus_from_report,
        relevance_from_report,
    },
};
use adw::prelude::*;
use gsa_actions::launcher_setup::{
    LauncherTarget, LauncherWriteScope, LutrisGlobalShadow, disable_gsa_run, has_launcher_backup,
    lutris_global_shadow, restore_launcher_backup,
};
use gsa_actions::remediation::{
    RemediationAction, RemediationInventory, inspect_remediation_state,
};
use gsa_launch::launch_profile::{
    display_compact_command, display_compact_path, resolve_gsa_run_command,
};
use gsa_launch::tweak_catalog::{self, StagedProfileDraft};
use gsa_workspace::ignored_rules::{
    IgnoredRules, rule_key_for_profile_item_name, rule_key_for_setting,
};
use gsa_workspace::*;
use gtk::{accessible::Property, glib};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    path::PathBuf,
    rc::Rc,
};

type HostEnvWaiter = Box<dyn FnOnce(&HostSystemEnv)>;

#[derive(Clone, Default)]
pub(super) struct HostEnvCache {
    env: Rc<RefCell<Option<HostSystemEnv>>>,
    loading: Rc<Cell<bool>>,
    waiters: Rc<RefCell<Vec<HostEnvWaiter>>>,
}

impl HostEnvCache {
    fn with_env(&self, cb: impl FnOnce(&HostSystemEnv) + 'static) {
        if let Some(env) = self.env.borrow().clone() {
            cb(&env);
            return;
        }
        self.waiters.borrow_mut().push(Box::new(cb));
        if self.loading.replace(true) {
            return;
        }
        let cache = self.clone();
        glib::MainContext::default().spawn_local(async move {
            let detected = gtk::gio::spawn_blocking(HostSystemEnv::detect)
                .await
                .unwrap_or_default();
            *cache.env.borrow_mut() = Some(detected);
            cache.loading.set(false);
            let pending = std::mem::take(&mut *cache.waiters.borrow_mut());
            let env = cache.env.borrow().clone();
            if let Some(env) = env {
                for waiter in pending {
                    waiter(&env);
                }
            }
        });
    }
}

#[derive(Clone)]
struct InspectorItem {
    setting: SettingView,
    scope: Option<ProfileScopeAdvice>,
    profile_item: Option<ProfileItem>,
    gamescope_fix: Option<gsa_launch::gamescope_profile::GamescopeAdviceFix>,
    can_recheck: bool,
    token: AttemptToken,
}

fn launcher_state_for_outcome(
    outcome: &crate::desktop::apply_profile_dialog::ApplyDialogOutcome,
) -> Option<bool> {
    if outcome.launcher.is_some() {
        Some(true)
    } else if outcome.launcher_reverted {
        Some(false)
    } else {
        None
    }
}

type ProfileSavedCallback = Rc<dyn Fn(Option<String>, Option<bool>)>;

type RehydrateSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

type SharedSetupCommand = Rc<RefCell<String>>;

#[derive(Clone)]
struct InspectorApplyCtx {
    launcher: String,
    game_title: String,
    game_key: String,
    lookup: Option<gsa_launch::launch_profile::GsaLookupEntry>,
    launcher_target: Option<LauncherTarget>,
    wrapper_active: bool,
    setup_label: Option<String>,
    setup_command: SharedSetupCommand,
    setup_note: Option<String>,
    is_live: bool,
    editable_native: bool,
    host_env: HostEnvCache,
    tweaks: TweaksView,
    ignored_rules: Rc<RefCell<IgnoredRules>>,
    on_ignored_changed: Option<Rc<dyn Fn()>>,
    on_reassess: Option<Rc<dyn Fn()>>,
    on_profile_saved: Option<ProfileSavedCallback>,
    on_clean_fps_conflict: Option<CleanFpsConflictAction>,
    rehydrate_inactive: RehydrateSlot,
    on_switch_tab: Rc<dyn Fn(&'static str)>,
}

pub(super) struct WorkspaceAdvice {
    pub root: gtk::Box,
    pub tweaks_tab_body: gtk::Box,
    pub gamescope_tab_body: gtk::Box,
    pub pending_bar: gtk::Box,
    pub tweaks: TweaksView,
    pub actionable_count: usize,
    pub wrapper_active: Option<bool>,
    selected: Rc<RefCell<Option<String>>>,
    card_ids: Vec<(String, gtk::glib::WeakRef<gtk::Widget>)>,
    lists: Vec<(gtk::ListBox, Vec<String>, Option<gtk::Expander>)>,
    #[cfg(test)]
    pub on_reassess: Option<Rc<dyn Fn()>>,
}

impl WorkspaceAdvice {
    pub(super) fn selected_id(&self) -> Option<String> {
        self.selected.borrow().clone()
    }

    pub(super) fn select_id(&self, id: &str) -> bool {
        if let Some((_, weak_w)) = self.card_ids.iter().find(|(cid, _)| cid == id) {
            *self.selected.borrow_mut() = Some(id.to_owned());
            if let Some(w) = weak_w.upgrade() {
                w.grab_focus();
            }
            return true;
        }
        for (list, ids, exp) in &self.lists {
            if let Some(index) = ids.iter().position(|item| item == id) {
                if let Some(exp) = exp {
                    exp.set_expanded(true);
                }
                if let Some(row) = list.row_at_index(index as i32) {
                    list.select_row(Some(&row));
                    *self.selected.borrow_mut() = Some(id.to_owned());
                    return true;
                }
            }
        }
        false
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build(
    view: &ReportView,
    open: OpenDetail,
    recheck: Option<(RecheckAction, &gtk::Button)>,
    on_switch_tab: Rc<dyn Fn(&'static str)>,
    on_reassess: Option<Rc<dyn Fn()>>,
    on_profile_saved: Option<ProfileSavedCallback>,
    on_clean_fps_conflict: Option<CleanFpsConflictAction>,
    default_tweaks_filter: crate::desktop::tweaks_view::CatalogFilter,
    lookup: Option<gsa_launch::launch_profile::GsaLookupEntry>,
    launcher_target: Option<LauncherTarget>,
    quick_apply_modes: super::QuickApplyModes,
    discovered_titles: BTreeMap<String, String>,
    on_remediate: Option<RemediateAction>,
    remediation_inventory: Option<RemediationInventory>,
    online: &Rc<crate::desktop::online_panel::OnlineController>,
    ignored_rules: Rc<RefCell<IgnoredRules>>,
    on_ignored_changed: Option<Rc<dyn Fn()>>,
    host_env_cache: HostEnvCache,
) -> WorkspaceAdvice {
    let advice_col = gtk::Box::new(gtk::Orientation::Vertical, 14);
    advice_col.set_margin_top(16);
    advice_col.set_margin_bottom(24);
    advice_col.set_margin_start(12);
    advice_col.set_margin_end(12);
    advice_col.set_widget_name("gsa-advice-column");

    let advice_clamp = adw::Clamp::builder()
        .maximum_size(980)
        .tightening_threshold(780)
        .child(&advice_col)
        .build();
    let advice_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .hexpand(true)
        .min_content_height(80)
        .child(&advice_clamp)
        .build();
    advice_scroll.set_widget_name("gsa-advice-scroll");

    let advice_bin = adw::BreakpointBin::builder()
        .width_request(280)
        .height_request(80)
        .hexpand(true)
        .vexpand(true)
        .child(&advice_scroll)
        .build();
    let narrow_advice = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        480.0,
        adw::LengthUnit::Sp,
    ));
    advice_bin.add_breakpoint(narrow_advice.clone());

    let is_live = on_reassess.is_some();
    let is_flatpak = view
        .installation
        .kind
        .to_ascii_lowercase()
        .contains("flatpak");
    let is_manual = view.installation.launcher == "Manual"
        || view
            .installation
            .kind
            .to_ascii_lowercase()
            .contains("manual");
    let editable_native = is_live && !is_flatpak && !is_manual;
    let wrapper_active = view
        .suggested_launch
        .as_ref()
        .is_some_and(|l| l.gsa_wrapper_active);

    let setup_cmd_from_report = view
        .suggested_launch
        .as_ref()
        .and_then(|l| l.gsa_setup_command.clone());
    let setup_cmd_fallback = setup_cmd_from_report.clone().unwrap_or_else(|| {
        if view.installation.launcher == "Steam" {
            "gsa-run %command%".to_owned()
        } else {
            "gsa-run".to_owned()
        }
    });
    let setup_cmd_shared: SharedSetupCommand = Rc::new(RefCell::new(setup_cmd_fallback.clone()));
    let setup_label = view
        .suggested_launch
        .as_ref()
        .and_then(|l| l.gsa_setup_label.clone())
        .or_else(|| {
            (view.installation.launcher == "Steam")
                .then(|| "Steam → Properties → General → Launch Options".to_owned())
        });
    let setup_note = view
        .suggested_launch
        .as_ref()
        .and_then(|l| l.gsa_setup_note.clone())
        .or_else(|| {
            (view.installation.launcher == "Steam").then(|| {
                "Paste this once into Steam Launch Options so GSA profiles apply automatically."
                    .to_owned()
            })
        });

    let tweaks_ctx = build_tweaks_context(
        view,
        default_tweaks_filter,
        lookup.clone(),
        launcher_target.clone(),
        editable_native,
        wrapper_active,
        setup_label.clone(),
        setup_cmd_fallback.clone(),
        setup_note.clone(),
        &ignored_rules.borrow(),
    );

    let open_for_tweaks = open.clone();
    let reassess_for_tweaks = on_reassess.clone();
    let saved_for_tweaks = on_profile_saved.clone();
    let tweaks_game_key = view.installation.key.clone();
    let tweaks = TweaksView::new_with_profiles(
        None,
        tweaks_ctx,
        Some((None, None)),
        move |content| open_for_tweaks(content),
        move |outcome| {
            let launcher_state = launcher_state_for_outcome(&outcome);
            if let Some(cb) = &saved_for_tweaks {
                cb(Some(tweaks_game_key.clone()), launcher_state);
            }
            if (wrapper_active || outcome.launcher.is_some() || outcome.launcher_reverted)
                && let Some(cb) = &reassess_for_tweaks
            {
                cb();
            }
        },
    );

    // 1. Option A Header Row: "Advice" title + compact Community & ProtonDB bar
    let page_header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    page_header.add_css_class("gsa-advice-header-row");
    let page_title = heading("Advice", "title-2", 1);
    page_title.set_hexpand(true);
    page_title.set_valign(gtk::Align::Center);
    page_header.append(&page_title);
    let compact_comm = crate::desktop::online_panel::build_compact_bar(
        online,
        &view.installation.key,
        view.installation.steam_app_id(),
        &view.links,
        &view.local_protonfixes,
        is_live,
    );
    compact_comm.set_halign(gtk::Align::End);
    page_header.append(&compact_comm);
    advice_col.append(&page_header);

    // 2. Anti-Cheat alerts & mod remediation FIRST
    let finalizable = view.finalizable();
    let game_key = &view.installation.key;
    let mod_hygiene_setting = view
        .settings
        .iter()
        .find(|s| s.kind == gsa_workspace::CardKind::AntiCheatModHygiene)
        .cloned();
    let mod_hygiene_ignored = mod_hygiene_setting.as_ref().is_some_and(|s| {
        ignored_rules
            .borrow()
            .is_ignored(game_key, &rule_key_for_setting(s))
    });
    let mod_hygiene_shown = view.mod_hygiene().is_some() && !mod_hygiene_ignored;

    let mut card_ids: Vec<(String, gtk::glib::WeakRef<gtk::Widget>)> = Vec::new();
    let restorable_inventory = remediation_inventory
        .filter(|inv| !inv.quarantined_files.is_empty() || !inv.disabled_files.is_empty());

    if let Some(inv) = &restorable_inventory {
        advice_col.append(&build_mod_restore_card(
            inv,
            is_live,
            on_remediate.clone(),
            on_reassess.clone(),
        ));
    } else if is_live
        && let Some(install_dir) = lookup
            .as_ref()
            .map(|entry| PathBuf::from(&entry.install_dir))
    {
        let restore_slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
        restore_slot.set_visible(false);
        advice_col.append(&restore_slot);
        let slot_w = restore_slot.downgrade();
        let on_remediate_bg = on_remediate.clone();
        let on_reassess_bg = on_reassess.clone();
        glib::MainContext::default().spawn_local(async move {
            let inv_opt =
                gtk::gio::spawn_blocking(move || inspect_remediation_state(&install_dir).ok())
                    .await
                    .ok()
                    .flatten()
                    .filter(|inv| {
                        !inv.quarantined_files.is_empty() || !inv.disabled_files.is_empty()
                    });
            if let (Some(slot), Some(inv)) = (slot_w.upgrade(), inv_opt) {
                slot.append(&build_mod_restore_card(
                    &inv,
                    is_live,
                    on_remediate_bg,
                    on_reassess_bg,
                ));
                slot.set_visible(true);
            }
        });
    }

    // 3. Compact gsa-run Status / Setup Strip (also exposes Disable / Restore backup for native launchers)
    let (strip_hydration, strip_cmd_lbl) = if is_live {
        let (strip, hydration, cmd_lbl) = build_gsa_status_strip(
            view,
            wrapper_active,
            is_flatpak,
            is_manual,
            lookup.clone(),
            launcher_target.clone(),
            setup_cmd_shared.clone(),
            on_reassess.clone(),
            &narrow_advice,
        );
        advice_col.append(&strip);
        (hydration, cmd_lbl)
    } else {
        (None, None)
    };
    if setup_cmd_from_report.is_none() {
        let is_steam = view.installation.launcher == "Steam";
        let shared = setup_cmd_shared.clone();
        let tw_w = tweaks.downgrade();
        let lbl_w = strip_cmd_lbl.map(|l| l.downgrade());
        crate::desktop::run_bg_result(
            move || Ok(resolve_gsa_run_command()),
            move |res| {
                let Ok(base) = res else { return };
                let full_cmd = if is_steam {
                    format!("{base} %command%")
                } else {
                    base
                };
                *shared.borrow_mut() = full_cmd.clone();
                if let Some(tw) = tw_w.upgrade() {
                    tw.set_setup_command(full_cmd.clone());
                }
                if let Some(lbl) = lbl_w.as_ref().and_then(glib::WeakRef::upgrade) {
                    lbl.set_label(&display_compact_command(&full_cmd));
                }
            },
        );
    }

    // 4. Recommended Changes & Findings (partitioned by IgnoredRules)
    // Skip CardKind::AntiCheatModHygiene from Recommended Changes when the dedicated
    // top Anti-Cheat Mod Conflict card is already showing it (avoids a duplicate card).
    let mut recommended: Vec<SettingView> = Vec::new();
    let mut overlaps: Vec<SettingView> = Vec::new();
    let mut ignored_items: Vec<SettingView> = Vec::new();
    if finalizable {
        let ignored_ref = ignored_rules.borrow();
        for s in &view.settings {
            if s.state != FindingState::Keep && s.reviewed_change().is_some() {
                if ignored_ref.is_ignored(game_key, &rule_key_for_setting(s)) {
                    ignored_items.push(s.clone());
                } else if !(mod_hygiene_shown
                    && s.kind == gsa_workspace::CardKind::AntiCheatModHygiene)
                {
                    recommended.push(s.clone());
                }
            } else if s.state == FindingState::Overlap {
                if ignored_ref.is_ignored(game_key, &rule_key_for_setting(s)) {
                    ignored_items.push(s.clone());
                } else {
                    overlaps.push(s.clone());
                }
            }
        }
    }
    let keeps: Vec<SettingView> = if finalizable {
        view.settings
            .iter()
            .filter(|s| s.state == FindingState::Keep && s.reviewed_change().is_some())
            .cloned()
            .collect()
    } else {
        Vec::new()
    };

    let actionable_count = recommended.len() + overlaps.len() + usize::from(mod_hygiene_shown);

    let gsa_managed_gs = editable_native && view.gsa_managed_gamescope();
    let to_item = |setting: &SettingView| InspectorItem {
        setting: setting.clone(),
        scope: matching_profile_scope(view, setting),
        profile_item: matching_profile_item(view, setting),
        gamescope_fix: gsa_managed_gs.then(|| setting.gamescope_fix()).flatten(),
        can_recheck: setting.state != FindingState::Keep && view.can_recheck(&setting.detail.id),
        token: view.token,
    };

    let mut auto_recommended: Vec<InspectorItem> = Vec::new();
    let mut manual_recommended: Vec<InspectorItem> = Vec::new();
    for setting in &recommended {
        let item = to_item(setting);
        let is_system_fix = item
            .setting
            .change(false)
            .and_then(|c| SystemFixKind::from_targets(&c.targets))
            .is_some();
        let is_automated = item.profile_item.is_some()
            || item.gamescope_fix.is_some()
            || is_system_fix
            || (item.setting.is_pacing_cleanup_eligible() && on_clean_fps_conflict.is_some());
        if is_automated {
            auto_recommended.push(item);
        } else {
            manual_recommended.push(item);
        }
    }
    let active_gamescope_fixes: Vec<gsa_launch::gamescope_profile::GamescopeAdviceFix> =
        auto_recommended
            .iter()
            .filter_map(|item| item.gamescope_fix)
            .collect();

    let selected: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(
        mod_hygiene_shown
            .then_some(mod_hygiene_setting.as_ref())
            .flatten()
            .or_else(|| auto_recommended.first().map(|i| &i.setting))
            .or_else(|| manual_recommended.first().map(|i| &i.setting))
            .or_else(|| overlaps.first())
            .map(|s| s.detail.id.clone()),
    ));
    let mut lists: Vec<(gtk::ListBox, Vec<String>, Option<gtk::Expander>)> = Vec::new();
    let mut global_card_hydrations: Vec<GlobalCardHydration> = Vec::new();

    let rehydrate_inactive: RehydrateSlot = Rc::new(RefCell::new(None));
    let inspector_ctx = Rc::new(InspectorApplyCtx {
        launcher: view.installation.launcher.to_owned(),
        game_title: view.installation.title.clone(),
        game_key: view.installation.key.clone(),
        lookup: lookup.clone(),
        launcher_target: launcher_target.clone(),
        wrapper_active,
        setup_label,
        setup_command: setup_cmd_shared,
        setup_note,
        is_live,
        editable_native,
        host_env: host_env_cache,
        tweaks: tweaks.clone(),
        ignored_rules: ignored_rules.clone(),
        on_ignored_changed: on_ignored_changed.clone(),
        on_reassess: on_reassess.clone(),
        on_profile_saved: on_profile_saved.clone(),
        on_clean_fps_conflict: on_clean_fps_conflict.clone(),
        rehydrate_inactive: rehydrate_inactive.clone(),
        on_switch_tab: on_switch_tab.clone(),
    });
    let recheck_action = recheck.as_ref().map(|(action, _)| action.clone());
    let assess_btn_ref = recheck.as_ref().map(|(_, btn)| *btn);

    // Compute non-ignored actionable profile items once so Quick Apply and "Stage all" both
    // honor ignored rules and never offer verified "Already good" (Keep) baselines as changes.
    let active_profile_items: Vec<ProfileItem> = view
        .suggested_launch
        .as_ref()
        .map(|launch| {
            let ignored_ref = ignored_rules.borrow();
            launch
                .profile_items
                .iter()
                .filter(|item| {
                    item.action != ProfileAction::Keep
                        && !ignored_ref.is_ignored(
                            &view.installation.key,
                            &rule_key_for_profile_item_name(&item.name),
                        )
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();

    // Quick Apply card at the top of the advice list (below alerts & gsa-run status strip)
    // so one-click apply / copy-ready launch options are immediately reachable without scrolling.
    let has_actionable = !recommended.is_empty() || !overlaps.is_empty();
    let quick_apply_hydration = if let Some(launch) = &view.suggested_launch
        && (!wrapper_active || !editable_native)
        && (has_actionable || !editable_native)
        && (!active_profile_items.is_empty()
            || (!editable_native
                && (launch.launcher_command.is_some() || launch.steam_command.is_some())))
    {
        let mut filtered_launch = launch.clone();
        filtered_launch.profile_items = active_profile_items.clone();
        let (qa_card, qa_hydration) = quick_apply_card(
            &filtered_launch,
            view.installation.launcher,
            &view.installation.title,
            &view.installation.key,
            lookup,
            launcher_target.clone(),
            on_reassess.clone(),
            on_profile_saved,
            Some(quick_apply_modes),
            discovered_titles,
            Some(tweaks.downgrade()),
            rehydrate_inactive.clone(),
        );
        advice_col.append(&qa_card);
        qa_hydration
    } else {
        None
    };

    if !auto_recommended.is_empty() || mod_hygiene_shown {
        let rec_total = auto_recommended.len() + usize::from(mod_hygiene_shown);
        let auto_header_box = gtk::Box::new(gtk::Orientation::Vertical, 3);
        let header_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        narrow_advice.add_setter(
            &header_row,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        let header = heading(&format!("RECOMMENDED CHANGES ({rec_total})"), "heading", 2);
        header.add_css_class("gsa-section-accent");
        header.add_css_class("gsa-advice-section-title");
        header.set_hexpand(true);
        header.set_valign(gtk::Align::Center);
        header_row.append(&header);

        let header_btns = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        header_btns.set_valign(gtk::Align::Center);
        if editable_native
            && (!active_profile_items.is_empty() || !active_gamescope_fixes.is_empty())
        {
            let stage_all_btn = gtk::Button::with_label("Stage all");
            stage_all_btn.set_widget_name("gsa-stage-all-recommended");
            if !wrapper_active {
                stage_all_btn.add_css_class("suggested-action");
            }
            stage_all_btn.add_css_class("gsa-action-btn");
            stage_all_btn.set_tooltip_text(Some(
                "Stage all recommended GSA profile tweaks and Gamescope fixes",
            ));
            let tw_stage = tweaks.clone();
            let items_stage = active_profile_items.clone();
            let gs_fixes_stage = active_gamescope_fixes.clone();
            let switch_tw = on_switch_tab.clone();
            stage_all_btn.connect_clicked(move |btn| {
                let mut count = tw_stage.stage_recommended(&items_stage);
                let mut gs_count = 0usize;
                for fix in &gs_fixes_stage {
                    if tw_stage.stage_gamescope_fix(*fix) {
                        gs_count += 1;
                    }
                }
                count += gs_count;
                if items_stage.is_empty() && gs_count > 0 {
                    switch_tw("gamescope");
                } else {
                    switch_tw("tweaks");
                }
                if count == 0 {
                    show_toast(
                        btn,
                        "All recommended tweaks are already active in your profile",
                    );
                }
            });
            header_btns.append(&stage_all_btn);

            if wrapper_active && !active_profile_items.is_empty() {
                let quick_apply_btn = gtk::Button::with_label("Quick apply…");
                quick_apply_btn.set_widget_name("gsa-compact-quick-apply");
                quick_apply_btn.add_css_class("suggested-action");
                quick_apply_btn.add_css_class("gsa-action-btn");
                quick_apply_btn.set_tooltip_text(Some(
                    "Review and save all recommended settings directly to your GSA launch profile",
                ));
                let ctx_qa = inspector_ctx.clone();
                let items_qa = active_profile_items;
                quick_apply_btn.connect_clicked(move |btn| {
                    let setup_command = ctx_qa.setup_command.borrow().clone();
                    let change_set = ProfileChangeSet::from_recommendations(
                        &ctx_qa.launcher,
                        &ctx_qa.game_title,
                        &ctx_qa.game_key,
                        ctx_qa.lookup.clone(),
                        ctx_qa.launcher_target.clone(),
                        ctx_qa.wrapper_active,
                        ctx_qa.setup_label.as_deref(),
                        Some(setup_command.as_str()),
                        ctx_qa.setup_note.as_deref(),
                        &items_qa,
                    );
                    let tw_reload = ctx_qa.tweaks.downgrade();
                    let reassess_cb = ctx_qa.on_reassess.clone();
                    let saved_cb = ctx_qa.on_profile_saved.clone();
                    let saved_key = ctx_qa.game_key.clone();
                    apply_profile_dialog::present_change_set(btn, change_set, move |outcome| {
                        if let Some(tw) = tw_reload.upgrade() {
                            tw.reload_from_store();
                        }
                        let launcher_state = launcher_state_for_outcome(&outcome);
                        if let Some(cb) = &saved_cb {
                            cb(Some(saved_key.clone()), launcher_state);
                        }
                        if let Some(cb) = &reassess_cb {
                            cb();
                        }
                    });
                });
                header_btns.append(&quick_apply_btn);
            }
            header_row.append(&header_btns);
        }
        auto_header_box.append(&header_row);
        let auto_sub = label(
            "Apply or stage these directly through GameSetupAdvisor.",
            "body",
        );
        auto_sub.add_css_class("dim-label");
        auto_header_box.append(&auto_sub);
        advice_col.append(&auto_header_box);

        if mod_hygiene_shown && let Some(hygiene) = view.mod_hygiene() {
            let hygiene_card = build_mod_hygiene_card(
                hygiene,
                mod_hygiene_setting.as_ref(),
                game_key,
                is_live,
                on_remediate.clone(),
                on_reassess.clone(),
                &open,
                &ignored_rules,
                on_ignored_changed.clone(),
                &narrow_advice,
            );
            if let Some(setting) = &mod_hygiene_setting {
                card_ids.push((
                    setting.detail.id.clone(),
                    hygiene_card.upcast_ref::<gtk::Widget>().downgrade(),
                ));
            }
            advice_col.append(&hygiene_card);
        }

        for item in &auto_recommended {
            let (card, global_hydration) = build_advice_card(
                item,
                recheck_action.as_ref(),
                assess_btn_ref,
                &inspector_ctx,
                &open,
                &selected,
                &narrow_advice,
            );
            if let Some(h) = global_hydration {
                global_card_hydrations.push(h);
            }
            card_ids.push((
                item.setting.detail.id.clone(),
                card.upcast_ref::<gtk::Widget>().downgrade(),
            ));
            advice_col.append(&card);
        }
    }

    if !manual_recommended.is_empty() {
        let manual_header_box = gtk::Box::new(gtk::Orientation::Vertical, 3);
        if !auto_recommended.is_empty() || mod_hygiene_shown {
            manual_header_box.set_margin_top(8);
        }
        let header = heading(
            &format!("RECOMMENDED MANUAL CHANGES ({})", manual_recommended.len()),
            "heading",
            2,
        );
        header.add_css_class("gsa-section-manual");
        header.add_css_class("gsa-advice-section-title");
        manual_header_box.append(&header);

        let sub = label(
            "Apply these in-game or in launcher settings — GSA does not edit game files automatically.",
            "body",
        );
        sub.add_css_class("dim-label");
        manual_header_box.append(&sub);
        advice_col.append(&manual_header_box);

        for item in &manual_recommended {
            let (card, global_hydration) = build_advice_card(
                item,
                recheck_action.as_ref(),
                assess_btn_ref,
                &inspector_ctx,
                &open,
                &selected,
                &narrow_advice,
            );
            if let Some(h) = global_hydration {
                global_card_hydrations.push(h);
            }
            card_ids.push((
                item.setting.detail.id.clone(),
                card.upcast_ref::<gtk::Widget>().downgrade(),
            ));
            advice_col.append(&card);
        }
    }

    if !overlaps.is_empty() {
        let header = heading("Overlapping settings", "title-4", 2);
        header.add_css_class("gsa-section-warning");
        advice_col.append(&header);

        for setting in &overlaps {
            let item = to_item(setting);
            let (card, global_hydration) = build_advice_card(
                &item,
                recheck_action.as_ref(),
                assess_btn_ref,
                &inspector_ctx,
                &open,
                &selected,
                &narrow_advice,
            );
            if let Some(h) = global_hydration {
                global_card_hydrations.push(h);
            }
            card_ids.push((
                setting.detail.id.clone(),
                card.upcast_ref::<gtk::Widget>().downgrade(),
            ));
            advice_col.append(&card);
        }
    }

    {
        let tw_w = tweaks.downgrade();
        let game_key_bg = view.installation.key.clone();
        let load_active_details =
            is_live && finalizable && !is_flatpak && !is_manual && wrapper_active;
        let load_inactive_shadow =
            is_live && finalizable && !is_flatpak && !is_manual && !wrapper_active;
        let active_target_bg = if load_active_details {
            launcher_target.clone()
        } else {
            None
        };
        let shadow_target_bg = if load_inactive_shadow {
            launcher_target.clone()
        } else {
            None
        };
        let card_hydrations_rc = Rc::new(global_card_hydrations);
        let qa_hydration_rc = Rc::new(quick_apply_hydration);
        let strip_hydration_rc = Rc::new(RefCell::new(strip_hydration));
        let hydration_gate = RequestGate::new();

        let run_hydration: Rc<dyn Fn(bool)> = {
            let tw_w = tw_w.clone();
            let game_key_bg = game_key_bg.clone();
            let active_target_bg = active_target_bg.clone();
            let shadow_target_bg = shadow_target_bg.clone();
            let card_hydrations_rc = card_hydrations_rc.clone();
            let qa_hydration_rc = qa_hydration_rc.clone();
            let strip_hydration_rc = strip_hydration_rc.clone();
            let gate_rc = hydration_gate.clone();
            Rc::new(move |initial: bool| {
                let token = gate_rc.issue();
                let tw_token = if initial {
                    tw_w.upgrade().map(|tw| tw.begin_external_load())
                } else {
                    None
                };
                let tw_w = tw_w.clone();
                let game_key_bg = game_key_bg.clone();
                let active_target_bg = active_target_bg.clone();
                let shadow_target_bg = shadow_target_bg.clone();
                let card_hydrations_rc = card_hydrations_rc.clone();
                let qa_hydration_rc = qa_hydration_rc.clone();
                let strip_hydration_rc = strip_hydration_rc.clone();
                let gate_done = gate_rc.clone();
                glib::MainContext::default().spawn_local(async move {
                    let loaded = gtk::gio::spawn_blocking(move || {
                        let store =
                            gsa_launch::launch_profile::GsaProfileStore::from_environment().ok();
                        let saved_global =
                            store.as_ref().and_then(|s| s.load_global().ok().flatten());
                        let saved_game = store
                            .as_ref()
                            .and_then(|s| s.load_game(&game_key_bg).ok().flatten());
                        let effective = if load_active_details && initial {
                            store
                                .as_ref()
                                .and_then(|s| s.load_effective(Some(&game_key_bg)).ok())
                        } else {
                            None
                        };
                        let receipt = if load_active_details && initial {
                            store.as_ref().and_then(|s| {
                                s.load_receipt(&game_key_bg)
                                    .ok()
                                    .flatten()
                                    .or_else(|| s.load_receipt("global").ok().flatten())
                            })
                        } else {
                            None
                        };
                        let backup_path = if initial {
                            active_target_bg
                                .as_ref()
                                .and_then(|t| has_launcher_backup(t, LauncherWriteScope::PerGame))
                        } else {
                            None
                        };
                        let lutris_shadow = shadow_target_bg
                            .as_ref()
                            .and_then(lutris_global_shadow);
                        (
                            saved_global,
                            saved_game,
                            effective,
                            receipt,
                            backup_path,
                            lutris_shadow,
                        )
                    })
                    .await;
                    if !gate_done.is_current(token) {
                        return;
                    }
                    let Ok((
                        saved_global,
                        saved_game,
                        effective,
                        receipt,
                        backup_path,
                        lutris_shadow,
                    )) = loaded
                    else {
                        return;
                    };
                    let mut covered_by_global = 0usize;
                    if !wrapper_active {
                        let global_enabled = saved_global.as_ref().is_some_and(|p| p.enabled);
                        for h in card_hydrations_rc.iter() {
                            let satisfied = global_enabled
                                && crate::desktop::tweaks_view::is_global_item_effective_for_game(
                                    &h.item,
                                    saved_global.as_ref(),
                                    saved_game.as_ref(),
                                );
                            if satisfied {
                                covered_by_global += 1;
                                if let Some(pill) = h.scope_pill.upgrade() {
                                    pill.set_label("In Global Profile");
                                    pill.remove_css_class("gsa-accent");
                                    pill.add_css_class("gsa-good");
                                }
                                if let Some(note) = h.already_saved_note.upgrade() {
                                    note.set_visible(true);
                                }
                                if let Some(btn) =
                                    h.stage_btn.as_ref().and_then(glib::WeakRef::upgrade)
                                {
                                    btn.set_visible(false);
                                }
                                if let Some(btn) =
                                    h.apply_btn.as_ref().and_then(glib::WeakRef::upgrade)
                                {
                                    h.already_in_global.set(true);
                                    btn.set_label("Enable gsa-run…");
                                    btn.set_tooltip_text(Some(
                                        "Already saved in your Global Profile — enable gsa-run for this game to apply it",
                                    ));
                                }
                            } else {
                                if let Some(pill) = h.scope_pill.upgrade() {
                                    pill.set_label(h.item.scope.label());
                                    pill.remove_css_class("gsa-good");
                                    pill.add_css_class("gsa-accent");
                                }
                                if let Some(note) = h.already_saved_note.upgrade() {
                                    note.set_visible(false);
                                }
                                if let Some(btn) =
                                    h.stage_btn.as_ref().and_then(glib::WeakRef::upgrade)
                                {
                                    btn.set_visible(true);
                                }
                                if let Some(btn) =
                                    h.apply_btn.as_ref().and_then(glib::WeakRef::upgrade)
                                {
                                    h.already_in_global.set(false);
                                    btn.set_label("Apply…");
                                    btn.set_tooltip_text(Some(
                                        "Review and save this recommendation through the GSA Launch Profile dialog",
                                    ));
                                }
                            }
                        }
                        if let Some(qa) = qa_hydration_rc.as_ref() {
                            let mut pending = Vec::new();
                            let mut saved_global_hits = 0usize;
                            for it in &qa.all_items {
                                if global_enabled
                                    && it.scope == ProfileScopeAdvice::GlobalDefault
                                    && crate::desktop::tweaks_view::is_global_item_effective_for_game(
                                        it,
                                        saved_global.as_ref(),
                                        saved_game.as_ref(),
                                    )
                                {
                                    saved_global_hits += 1;
                                } else {
                                    pending.push(it.clone());
                                }
                            }
                            let pending_global = pending
                                .iter()
                                .filter(|it| it.scope == ProfileScopeAdvice::GlobalDefault)
                                .count();
                            let pending_game = pending.len() - pending_global;
                            *qa.items_slot.borrow_mut() = pending;
                            if let Some(pill) = qa.pill.upgrade() {
                                let summary = if saved_global_hits > 0 {
                                    match (pending_global, pending_game) {
                                        (g, p) if g > 0 && p > 0 => format!(
                                            "{g} global · {p} this game ({saved_global_hits} already global)"
                                        ),
                                        (g, 0) if g > 0 => format!(
                                            "{g} global ({saved_global_hits} already global)"
                                        ),
                                        (0, p) if p > 0 => format!(
                                            "{p} this game · {saved_global_hits} in Global Profile"
                                        ),
                                        _ => format!("{saved_global_hits} in Global Profile"),
                                    }
                                } else {
                                    match (pending_global, pending_game) {
                                        (g, p) if g > 0 && p > 0 => {
                                            format!("{g} global · {p} this game")
                                        }
                                        (g, 0) if g > 0 => format!("{g} global"),
                                        (_, p) => format!("{p} this game"),
                                    }
                                };
                                pill.set_label(&summary);
                            }
                            if let Some(btn) = qa.apply_btn.upgrade() {
                                if saved_global_hits > 0
                                    && pending_global == 0
                                    && pending_game == 0
                                {
                                    btn.set_label("Enable gsa-run…");
                                    btn.set_tooltip_text(Some(
                                        "All recommended settings are already in your Global Profile — enable gsa-run for this game",
                                    ));
                                } else {
                                    btn.set_label("Apply to GSA Profile…");
                                    btn.set_tooltip_text(Some(
                                        "Review and save Global and Per-game settings into GSA's cascading launch profiles",
                                    ));
                                }
                            }
                        }
                    }
                    if let (Some(tw_tok), Some(tw)) = (tw_token, tw_w.upgrade()) {
                        tw.apply_loaded_profiles_if_current(tw_tok, saved_global, saved_game.clone());
                    }
                    if initial {
                        let strip_opt = strip_hydration_rc.borrow().as_ref().cloned();
                        if let Some(hydration) = strip_opt {
                            hydrate_gsa_status_strip(
                                hydration,
                                saved_game,
                                covered_by_global,
                                effective,
                                receipt,
                                backup_path,
                                lutris_shadow,
                            );
                        }
                    } else if let Some(hydration @ StatusStripHydration::Inactive { .. }) =
                        strip_hydration_rc.borrow().as_ref().cloned()
                    {
                        hydrate_gsa_status_strip(
                            hydration,
                            saved_game,
                            covered_by_global,
                            None,
                            None,
                            None,
                            lutris_shadow,
                        );
                    }
                });
            })
        };
        if !wrapper_active {
            let run_again = run_hydration.clone();
            *rehydrate_inactive.borrow_mut() = Some(Rc::new(move || run_again(false)));
        }
        run_hydration(true);
    }

    // Empty / all-good summary when there are no active recommendations, overlaps, or mod conflicts
    if recommended.is_empty() && overlaps.is_empty() && !mod_hygiene_shown {
        let empty_summary = if !finalizable {
            (
                "Recommendations unavailable".to_owned(),
                "Retry to check which changes apply. Diagnostics & Evidence holds the details of this attempt."
                    .to_owned(),
            )
        } else if !ignored_items.is_empty() {
            let n_ign = ignored_items.len();
            let title = if keeps.is_empty() {
                format!("All recommendations ignored · {n_ign} ignored")
            } else {
                format!(
                    "No active recommendations · {} good · {n_ign} ignored",
                    keeps.len()
                )
            };
            (
                title,
                "Ignored recommendations stay hidden from counts and Stage all. Expand Ignored below to restore any setting.".to_owned(),
            )
        } else if !keeps.is_empty() {
            let title = if keeps.len() == 1 {
                "Already good · 1 setting".to_owned()
            } else {
                format!("Already good · {} settings", keeps.len())
            };
            (
                title,
                "Your saved settings match the guidance for this game. Expand Already good below to inspect any kept setting.".to_owned(),
            )
        } else {
            let (title, detail) = view.unmatched_advice();
            (title.to_owned(), detail.to_owned())
        };
        let summary_card = gtk::Box::new(gtk::Orientation::Vertical, 10);
        summary_card.add_css_class("card");
        summary_card.add_css_class("gsa-selected-advice-card");
        summary_card.set_widget_name("gsa-selected-advice-card");
        let actions = if editable_native {
            let sw1 = on_switch_tab.clone();
            let sw2 = on_switch_tab.clone();
            Some((
                Rc::new(move || sw1("tweaks")) as Rc<dyn Fn()>,
                Rc::new(move || sw2("gamescope")) as Rc<dyn Fn()>,
            ))
        } else {
            None
        };
        let ext_sources = view.active_external_config_sources();
        let active_sources_note = if ext_sources.is_empty() {
            None
        } else {
            let joined = ext_sources.join(" and ");
            Some(if wrapper_active {
                format!(
                    "Multiple active sources: This game is affected by both GameSetupAdvisor (gsa-run) and {joined}. Settings from both sources apply at launch."
                )
            } else {
                format!("External source active: This game is currently configured by {joined}.")
            })
        };
        let sw_diag = on_switch_tab.clone();
        render_empty_right(
            &summary_card,
            &empty_summary.0,
            &empty_summary.1,
            active_sources_note.as_deref(),
            Rc::new(move || sw_diag("diagnostics")),
            actions,
        );
        advice_col.append(&summary_card);
    }

    if !keeps.is_empty() {
        let keep_exp = expander(&format!("Already good ({})", keeps.len()));
        keep_exp.add_css_class("gsa-section-good");
        keep_exp.set_widget_name("already-good-expander");
        let keep_list = checklist_box();
        let mut items = Vec::with_capacity(keeps.len());
        for setting in &keeps {
            let item = to_item(setting);
            keep_list.append(&check_row(&item));
            items.push(item);
        }
        let open_keep = open.clone();
        let sel_keep = selected.clone();
        keep_list.connect_row_activated(move |_, row| {
            let idx = row.index();
            if idx >= 0
                && let Some(item) = items.get(idx as usize)
            {
                *sel_keep.borrow_mut() = Some(item.setting.detail.id.clone());
                open_keep(DetailContent::Setting {
                    setting: Box::new(item.setting.clone()),
                    preview: false,
                });
            }
        });
        let keep_body = gtk::Box::new(gtk::Orientation::Vertical, 6);
        keep_body.set_margin_top(8);
        keep_body.append(&keep_list);
        keep_exp.set_child(Some(&keep_body));
        advice_col.append(&keep_exp);
        let ids = keeps.iter().map(|s| s.detail.id.clone()).collect();
        lists.push((keep_list, ids, Some(keep_exp)));
    }

    if !ignored_items.is_empty() {
        let ignored_exp = expander(&format!("Ignored ({})", ignored_items.len()));
        ignored_exp.set_widget_name("ignored-advice-expander");
        let ignored_list = gtk::ListBox::new();
        ignored_list.add_css_class("boxed-list");
        ignored_list.set_selection_mode(gtk::SelectionMode::None);
        for setting in &ignored_items {
            ignored_list.append(&build_ignored_row(
                setting,
                &view.installation.key,
                &ignored_rules,
                &on_ignored_changed,
                &open,
                is_live,
            ));
        }
        let ignored_body = gtk::Box::new(gtk::Orientation::Vertical, 6);
        ignored_body.set_margin_top(8);
        ignored_body.append(&ignored_list);
        ignored_exp.set_child(Some(&ignored_body));
        advice_col.append(&ignored_exp);
    }

    // Build Tab 2 ("Tweaks") and Tab 3 ("Gamescope") bodies cleanly
    let tweaks_tab_body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    tweaks_tab_body.set_margin_top(16);
    tweaks_tab_body.set_margin_bottom(24);
    tweaks_tab_body.set_margin_start(20);
    tweaks_tab_body.set_margin_end(20);
    tweaks_tab_body.append(&heading("Tweaks", "title-2", 1));

    let gamescope_tab_body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    gamescope_tab_body.set_margin_top(16);
    gamescope_tab_body.set_margin_bottom(24);
    gamescope_tab_body.set_margin_start(20);
    gamescope_tab_body.set_margin_end(20);
    gamescope_tab_body.append(&heading("Gamescope", "title-2", 1));

    if editable_native {
        tweaks_tab_body.append(&tweaks.root);
        gamescope_tab_body.append(&tweaks.gamescope_root);
    } else {
        let cat_exp = expander("Allowlisted tweaks (read-only)");
        cat_exp.set_widget_name("gsa-readonly-tweaks-expander");
        cat_exp.set_expanded(true);
        let wrap = gtk::Box::new(gtk::Orientation::Vertical, 6);
        wrap.set_margin_top(6);
        wrap.append(&tweaks.root);
        cat_exp.set_child(Some(&wrap));
        tweaks_tab_body.append(&cat_exp);
        gamescope_tab_body.append(&tweaks.gamescope_root);
    }

    let outer_root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    outer_root.set_hexpand(true);
    outer_root.set_vexpand(true);
    outer_root.append(&advice_bin);

    let pending_bar = tweaks.pending_bar.clone();
    WorkspaceAdvice {
        root: outer_root,
        tweaks_tab_body,
        gamescope_tab_body,
        pending_bar,
        tweaks,
        actionable_count,
        wrapper_active: finalizable.then_some(wrapper_active),
        selected,
        card_ids,
        lists,
        #[cfg(test)]
        on_reassess,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_tweaks_context(
    view: &ReportView,
    initial_filter: crate::desktop::tweaks_view::CatalogFilter,
    lookup: Option<gsa_launch::launch_profile::GsaLookupEntry>,
    launcher_target: Option<LauncherTarget>,
    editable_native: bool,
    wrapper_active: bool,
    setup_label: Option<String>,
    setup_command: String,
    setup_note: Option<String>,
    ignored: &IgnoredRules,
) -> TweaksContext {
    let mut advice_by_id: BTreeMap<String, AdviceOverlay> = BTreeMap::new();
    let mut external_by_id: BTreeMap<String, String> = BTreeMap::new();
    for s in &view.settings {
        if let Some(ctrl) = &s.control
            && tweak_catalog::find_spec(ctrl.name).is_some()
        {
            let cur_low = s.current.to_ascii_lowercase();
            let cur_opt = (!s.current.is_empty()
                && !cur_low.contains("unset")
                && !cur_low.contains("not set")
                && !cur_low.contains("not collected")
                && !cur_low.contains("unknown")
                && !cur_low.contains("unavailable"))
            .then(|| s.current.clone());
            if let Some(val) = &cur_opt {
                external_by_id.insert(ctrl.name.to_owned(), val.clone());
            }
            if !ignored.is_ignored(&view.installation.key, &rule_key_for_setting(s)) {
                advice_by_id.insert(
                    ctrl.name.to_owned(),
                    AdviceOverlay {
                        priority: s.priority,
                        state: s.state,
                        recommended_value: s.reviewed_change().and_then(|c| c.set_value.clone()),
                        setting: Some(Box::new(s.clone())),
                    },
                );
            }
        }
    }
    TweaksContext {
        is_global_page: false,
        initial_filter,
        launcher: view.installation.launcher.to_owned(),
        game_title: Some(view.installation.title.clone()),
        game_key: Some(view.installation.key.clone()),
        lookup,
        launcher_target,
        gsa_wrapper_active: wrapper_active,
        setup_label,
        setup_command: Some(setup_command),
        setup_note,
        host_wrappers: view.diagnostics.system.wrappers.clone(),
        relevance: relevance_from_report(view),
        gpus: discovered_gpus_from_report(view),
        advice_by_id,
        external_by_id,
        external_gamescope: view.external_steam_gamescope(),
        read_only_mode: !editable_native,
    }
}

struct GlobalCardHydration {
    item: ProfileItem,
    already_in_global: Rc<std::cell::Cell<bool>>,
    scope_pill: glib::WeakRef<gtk::Label>,
    already_saved_note: glib::WeakRef<gtk::Label>,
    stage_btn: Option<glib::WeakRef<gtk::Button>>,
    apply_btn: Option<glib::WeakRef<gtk::Button>>,
}

struct QuickApplyHydration {
    all_items: Vec<ProfileItem>,
    items_slot: Rc<RefCell<Vec<ProfileItem>>>,
    pill: glib::WeakRef<gtk::Label>,
    apply_btn: glib::WeakRef<gtk::Button>,
}

#[derive(Clone)]
enum StatusStripHydration {
    Active {
        strip: glib::WeakRef<gtk::Box>,
        active_pill: glib::WeakRef<gtk::Label>,
        summary_lbl: glib::WeakRef<gtk::Label>,
        details_slot: glib::WeakRef<gtk::Box>,
        ctrl_row: Option<glib::WeakRef<gtk::Box>>,
        game_title: String,
        game_key: String,
        launcher_target: Option<LauncherTarget>,
        on_reassess: Option<Rc<dyn Fn()>>,
    },
    Inactive {
        strip: glib::WeakRef<gtk::Box>,
        head_lbl: glib::WeakRef<gtk::Label>,
        saved_pill: glib::WeakRef<gtk::Label>,
        msg_lbl: glib::WeakRef<gtk::Label>,
        default_head: String,
        default_msg: String,
        launcher: String,
        launcher_target_present: bool,
        display_cmd: String,
    },
}

#[allow(clippy::too_many_arguments)]
fn build_gsa_status_strip(
    view: &ReportView,
    wrapper_active: bool,
    is_flatpak: bool,
    is_manual: bool,
    lookup: Option<gsa_launch::launch_profile::GsaLookupEntry>,
    launcher_target: Option<LauncherTarget>,
    setup_cmd_shared: SharedSetupCommand,
    on_reassess: Option<Rc<dyn Fn()>>,
    narrow_bp: &adw::Breakpoint,
) -> (gtk::Box, Option<StatusStripHydration>, Option<gtk::Label>) {
    let strip = gtk::Box::new(gtk::Orientation::Vertical, 6);
    strip.add_css_class("gsa-status-strip");
    strip.set_widget_name("gsa-run-status-strip");

    let text_col = gtk::Box::new(gtk::Orientation::Vertical, 2);
    text_col.set_hexpand(true);

    if is_manual {
        text_col.append(&label(
            "Manual game folder · read-only inspection",
            "heading",
        ));
        text_col.append(&label(
            "Launch options and gsa-run profiles are unavailable for standalone folder scans.",
            "metadata",
        ));
        strip.append(&text_col);
        return (strip, None, None);
    }

    if is_flatpak {
        text_col.append(&label("Flatpak launcher · gsa-run unavailable", "heading"));
        text_col.append(&label(
            "Flatpak sandboxes cannot invoke host gsa-run directly; use the copyable launcher options below.",
            "metadata",
        ));
        strip.append(&text_col);
        return (strip, None, None);
    }

    if !view.finalizable() {
        let launcher = view.installation.launcher;
        let (heading_text, detail_text) = match view.guard_reason() {
            Some(gsa_collect::guard::GuardReason::TargetRunning) => (
                "gsa-run status unavailable while game is running",
                format!(
                    "Close the game and reassess to check whether gsa-run is enabled in {launcher}."
                ),
            ),
            _ => (
                "gsa-run status unavailable",
                format!(
                    "Collection did not finish reading {launcher}'s launch options. Reassess to verify whether gsa-run is enabled."
                ),
            ),
        };
        text_col.append(&label(heading_text, "heading"));
        text_col.append(&label(&detail_text, "metadata"));
        strip.append(&text_col);
        return (strip, None, None);
    }

    if wrapper_active {
        strip.add_css_class("gsa-active");
        let head_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let head_lbl = label("gsa-run active", "heading");
        head_lbl.set_hexpand(true);
        head_row.append(&head_lbl);

        let active_pill = gtk::Label::new(None);
        active_pill.add_css_class("gsa-active-pill");
        active_pill.set_valign(gtk::Align::Center);
        active_pill.set_visible(false);
        head_row.append(&active_pill);
        text_col.append(&head_row);

        let summary_lbl = label(
            "Your Global & per-game GSA launch profiles apply automatically when you launch this game.",
            "metadata",
        );
        text_col.append(&summary_lbl);
        strip.append(&text_col);

        let details_slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
        details_slot.set_visible(false);
        strip.append(&details_slot);

        let mut ctrl_row_w = None;
        if let Some(target) = launcher_target.as_ref() {
            let ctrl_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let launcher_name = target.launcher_name();

            let disable_btn = gtk::Button::with_label("Disable gsa-run…");
            disable_btn.add_css_class("flat");
            disable_btn.add_css_class("gsa-action-btn");
            disable_btn.set_widget_name("gsa-status-disable-launcher");
            disable_btn.set_tooltip_text(Some(&format!(
                "Remove gsa-run from {launcher_name} (saves an automatic backup; keeps your GSA profiles)"
            )));
            {
                let target_d = target.clone();
                let reassess_d = on_reassess.clone();
                disable_btn.connect_clicked(move |btn| {
                    let host = btn.clone();
                    let target_path =
                        display_compact_path(target_d.target_path(LauncherWriteScope::PerGame));
                    let prompt = adw::AlertDialog::builder()
                        .heading(format!("Disable gsa-run in {launcher_name}?"))
                        .body(format!(
                            "Remove `gsa-run` from {target_path} (a backup copy is saved automatically). Your GSA launch profile files stay intact so you can re-enable later."
                        ))
                        .build();
                    prompt.add_responses(&[("cancel", "Cancel"), ("disable", "Disable gsa-run")]);
                    prompt.set_default_response(Some("cancel"));
                    prompt.set_close_response("cancel");
                    prompt.set_response_appearance("disable", adw::ResponseAppearance::Destructive);
                    let t_exec = target_d.clone();
                    let r_exec = reassess_d.clone();
                    prompt.connect_response(Some("disable"), move |_, _| {
                        let host_w = host.downgrade();
                        let t_exec = t_exec.clone();
                        let r_exec = r_exec.clone();
                        host.set_sensitive(false);
                        gtk::glib::MainContext::default().spawn_local(async move {
                            let target_bg = t_exec.clone();
                            let res = gtk::gio::spawn_blocking(move || {
                                disable_gsa_run(&target_bg, LauncherWriteScope::PerGame)
                            })
                            .await
                            .unwrap_or_else(|_| {
                                Err("Background launcher update failed.".to_owned())
                            });
                            let Some(host) = host_w.upgrade() else {
                                return;
                            };
                            host.set_sensitive(true);
                            match res {
                                Ok(out) if out.backup_file.is_some() => {
                                    show_toast(&host, &out.summary);
                                    if let Some(cb) = &r_exec {
                                        cb();
                                    }
                                }
                                Ok(_) if t_exec.supports_global() => {
                                    let g_path = display_compact_path(
                                        t_exec.target_path(LauncherWriteScope::Global),
                                    );
                                    let global_prompt = adw::AlertDialog::builder()
                                        .heading(format!(
                                            "Disable global gsa-run in {launcher_name}?"
                                        ))
                                        .body(format!(
                                            "`gsa-run` was not in the per-game config; it is enabled globally in {g_path}. Remove `gsa-run` from {launcher_name}'s global defaults?"
                                        ))
                                        .build();
                                    global_prompt.add_responses(&[
                                        ("cancel", "Cancel"),
                                        ("disable-global", "Disable globally"),
                                    ]);
                                    global_prompt.set_default_response(Some("cancel"));
                                    global_prompt.set_close_response("cancel");
                                    global_prompt.set_response_appearance(
                                        "disable-global",
                                        adw::ResponseAppearance::Destructive,
                                    );
                                    let t_g = t_exec.clone();
                                    let r_g = r_exec.clone();
                                    let h_g = host.clone();
                                    global_prompt.connect_response(
                                        Some("disable-global"),
                                        move |_, _| {
                                            let h_w = h_g.downgrade();
                                            let t_bg = t_g.clone();
                                            let r_bg = r_g.clone();
                                            h_g.set_sensitive(false);
                                            gtk::glib::MainContext::default().spawn_local(
                                                async move {
                                                    let res = gtk::gio::spawn_blocking(move || {
                                                        disable_gsa_run(
                                                            &t_bg,
                                                            LauncherWriteScope::Global,
                                                        )
                                                    })
                                                    .await
                                                    .unwrap_or_else(|_| {
                                                        Err("Background launcher update failed."
                                                            .to_owned())
                                                    });
                                                    let Some(h) = h_w.upgrade() else {
                                                        return;
                                                    };
                                                    h.set_sensitive(true);
                                                    match res {
                                                        Ok(out_g) => {
                                                            show_toast(&h, &out_g.summary);
                                                            if out_g.backup_file.is_some()
                                                                && let Some(cb) = &r_bg
                                                            {
                                                                cb();
                                                            }
                                                        }
                                                        Err(err) => {
                                                            show_toast(
                                                                &h,
                                                                &format!(
                                                                    "Could not disable gsa-run: {err}"
                                                                ),
                                                            );
                                                        }
                                                    }
                                                },
                                            );
                                        },
                                    );
                                    global_prompt.present(Some(&host));
                                }
                                Ok(out) => {
                                    show_toast(&host, &out.summary);
                                }
                                Err(err) => {
                                    show_toast(&host, &format!("Could not disable gsa-run: {err}"));
                                }
                            }
                        });
                    });
                    prompt.present(Some(btn));
                });
            }
            ctrl_row.append(&disable_btn);
            ctrl_row_w = Some(ctrl_row.downgrade());
            strip.append(&ctrl_row);
        }

        let hydration = StatusStripHydration::Active {
            strip: strip.downgrade(),
            active_pill: active_pill.downgrade(),
            summary_lbl: summary_lbl.downgrade(),
            details_slot: details_slot.downgrade(),
            ctrl_row: ctrl_row_w,
            game_title: view.installation.title.clone(),
            game_key: view.installation.key.clone(),
            launcher_target,
            on_reassess,
        };
        return (strip, Some(hydration), None);
    }

    strip.add_css_class("gsa-setup");
    let launcher = view.installation.launcher;
    let head_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let default_head = format!("gsa-run not yet enabled in {launcher}");
    let head_lbl = label(&default_head, "heading");
    head_lbl.set_hexpand(true);
    head_row.append(&head_lbl);
    let saved_pill = gtk::Label::new(None);
    saved_pill.add_css_class("gsa-tweak-micro-chip");
    saved_pill.add_css_class("gsa-medium");
    saved_pill.set_valign(gtk::Align::Center);
    saved_pill.set_visible(false);
    head_row.append(&saved_pill);
    text_col.append(&head_row);
    let cmd = setup_cmd_shared.borrow().clone();

    let display_cmd = display_compact_command(&cmd);
    let launcher_place = view
        .suggested_launch
        .as_ref()
        .and_then(|l| l.gsa_setup_label.clone())
        .unwrap_or_else(|| {
            if launcher == "Steam" {
                "Steam Launch Options".to_owned()
            } else {
                format!("{launcher} launch settings")
            }
        });
    let (copy_box, cmd_lbl) =
        build_inline_gsa_copy_box_shared(&display_cmd, setup_cmd_shared.clone(), &launcher_place);
    let launcher_target_present = launcher_target.is_some();
    let (msg_lbl, default_msg) = if let Some(target) = launcher_target {
        let default_msg = format!(
            "Enable gsa-run automatically in {launcher} (with automatic backup), or paste the command below into {launcher_place}."
        );
        let msg_lbl = label(&default_msg, "metadata");
        text_col.append(&msg_lbl);
        strip.append(&text_col);
        let actions_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        actions_row.set_hexpand(true);
        narrow_bp.add_setter(
            &actions_row,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        let enable_btn = gtk::Button::with_label(&format!("Enable in {launcher}…"));
        enable_btn.set_halign(gtk::Align::Start);
        enable_btn.set_valign(gtk::Align::Center);
        enable_btn.set_widget_name("gsa-status-enable-launcher");
        enable_btn.add_css_class("gsa-notice-btn");
        let setup_label_opt = view
            .suggested_launch
            .as_ref()
            .and_then(|l| l.gsa_setup_label.clone());
        let setup_note_opt = view
            .suggested_launch
            .as_ref()
            .and_then(|l| l.gsa_setup_note.clone());
        let title_owned = view.installation.title.clone();
        let key_owned = view.installation.key.clone();
        let launcher_owned = launcher.to_owned();
        let setup_cmd_btn = setup_cmd_shared;
        enable_btn.connect_clicked(move |btn| {
            let review_ctx = StagedReviewContext {
                launcher: launcher_owned.clone(),
                game_title: Some(title_owned.clone()),
                game_key: Some(key_owned.clone()),
                lookup: lookup.clone(),
                launcher_target: Some(target.clone()),
                gsa_wrapper_active: false,
                setup_label: setup_label_opt.clone(),
                setup_command: Some(setup_cmd_btn.borrow().clone()),
                setup_note: setup_note_opt.clone(),
            };
            let overlay_w = super::super::toast_overlay_for(btn).map(|o| o.downgrade());
            let host_w = btn.downgrade();
            let reassess_cb = on_reassess.clone();
            apply_profile_dialog::present_staged(
                btn,
                review_ctx,
                StagedProfileDraft::default(),
                move |outcome| {
                    let target = overlay_w
                        .as_ref()
                        .and_then(gtk::glib::WeakRef::upgrade)
                        .map(Cast::upcast::<gtk::Widget>)
                        .or_else(|| host_w.upgrade().map(Cast::upcast::<gtk::Widget>));
                    if let (Some(l_out), Some(toast_target)) = (&outcome.launcher, target) {
                        show_toast(&toast_target, &l_out.summary);
                    }
                    if (outcome.launcher.is_some() || outcome.launcher_reverted)
                        && let Some(cb) = &reassess_cb
                    {
                        cb();
                    }
                },
            );
        });
        actions_row.append(&enable_btn);
        actions_row.append(&copy_box);
        strip.append(&actions_row);
        (msg_lbl, default_msg)
    } else {
        let default_msg = format!(
            "Add {display_cmd} once in {launcher_place} so GSA profiles apply automatically."
        );
        let msg_lbl = label(&default_msg, "metadata");
        text_col.append(&msg_lbl);
        strip.append(&text_col);
        strip.append(&copy_box);
        (msg_lbl, default_msg)
    };
    let hydration = StatusStripHydration::Inactive {
        strip: strip.downgrade(),
        head_lbl: head_lbl.downgrade(),
        saved_pill: saved_pill.downgrade(),
        msg_lbl: msg_lbl.downgrade(),
        default_head,
        default_msg,
        launcher: launcher.to_owned(),
        launcher_target_present,
        display_cmd,
    };
    (strip, Some(hydration), Some(cmd_lbl))
}

#[cfg(test)]
fn build_inline_gsa_copy_box(display_cmd: &str, payload: String, launcher_place: &str) -> gtk::Box {
    build_inline_gsa_copy_box_shared(display_cmd, Rc::new(RefCell::new(payload)), launcher_place).0
}

fn build_inline_gsa_copy_box_shared(
    display_cmd: &str,
    payload: SharedSetupCommand,
    launcher_place: &str,
) -> (gtk::Box, gtk::Label) {
    let copy_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    copy_box.add_css_class("gsa-code-block");
    copy_box.add_css_class("gsa-inline-copy");
    copy_box.set_hexpand(true);
    copy_box.set_valign(gtk::Align::Center);
    copy_box.set_widget_name("gsa-status-copy-box");

    let cmd_lbl = label(display_cmd, "monospace");
    cmd_lbl.set_widget_name("gsa-status-setup-command");
    cmd_lbl.set_selectable(true);
    cmd_lbl.set_can_focus(false);
    cmd_lbl.set_wrap(true);
    cmd_lbl.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    cmd_lbl.set_hexpand(true);
    cmd_lbl.set_valign(gtk::Align::Center);
    cmd_lbl.set_tooltip_text(Some(&format!(
        "Manual gsa-run command for {launcher_place}"
    )));
    copy_box.append(&cmd_lbl);

    let copy_btn = gtk::Button::with_label("Copy");
    copy_btn.set_widget_name("gsa-status-copy-setup");
    copy_btn.add_css_class("gsa-action-btn");
    copy_btn.set_valign(gtk::Align::Center);
    copy_btn.set_tooltip_text(Some(&format!(
        "Copy gsa-run command to paste manually into {launcher_place}"
    )));
    copy_btn.connect_clicked(move |btn| {
        let text = payload.borrow().clone();
        btn.clipboard().set_text(&text);
        show_toast(btn, "Copied gsa-run setup command");
        crate::desktop::safe_announce(
            btn,
            "Copied gsa-run setup command",
            gtk::AccessibleAnnouncementPriority::Medium,
        );
    });
    copy_box.append(&copy_btn);
    (copy_box, cmd_lbl)
}

fn hydrate_gsa_status_strip(
    hydration: StatusStripHydration,
    saved_game: Option<gsa_launch::launch_profile::GsaLaunchProfile>,
    covered_by_global: usize,
    effective: Option<gsa_launch::launch_profile::EffectiveGsaProfile>,
    receipt: Option<gsa_launch::launch_profile::GsaLaunchReceipt>,
    backup_path: Option<PathBuf>,
    lutris_shadow: Option<LutrisGlobalShadow>,
) {
    match hydration {
        StatusStripHydration::Active {
            strip,
            active_pill,
            summary_lbl,
            details_slot,
            ctrl_row,
            game_title,
            game_key,
            launcher_target,
            on_reassess,
        } => {
            if strip.upgrade().is_none() {
                return;
            }
            let effective = effective.unwrap_or_default();
            let total_active = effective.env.len()
                + effective.custom_env.len()
                + effective.wrappers.len()
                + effective.unset.len()
                + usize::from(effective.gamescope.is_some());
            if total_active > 0
                && let Some(pill) = active_pill.upgrade()
            {
                pill.set_label(&format!("{total_active} active"));
                pill.set_visible(true);
            }
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis().min(u128::from(u64::MAX)) as u64)
                .unwrap_or(0);
            let summary_text = if let Some(rcpt) = &receipt {
                let age =
                    gsa_launch::launch_profile::format_relative_age(rcpt.timestamp_ms, now_ms);
                let n = rcpt.total_overrides();
                format!(
                    "Last launch: {age} · {n} {} applied automatically.",
                    if n == 1 { "override" } else { "overrides" }
                )
            } else if total_active > 0 {
                format!(
                    "{total_active} {} configured — will apply automatically next time you launch this game.",
                    if total_active == 1 {
                        "override"
                    } else {
                        "overrides"
                    }
                )
            } else {
                "Your Global & per-game GSA launch profiles apply automatically when you launch this game."
                    .to_owned()
            };
            if let Some(lbl) = summary_lbl.upgrade() {
                lbl.set_label(&summary_text);
            }
            if total_active > 0
                && let Some(slot) = details_slot.upgrade()
            {
                clear(&slot);
                let exp = expander(&format!("Applied launch options ({total_active})"));
                exp.set_widget_name("gsa-active-overrides-expander");
                let body = gtk::Box::new(gtk::Orientation::Vertical, 4);
                body.set_margin_top(6);
                if let Some(gs) = &effective.gamescope {
                    let r = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                    let tok = gtk::Label::builder()
                        .label(gs.display_command())
                        .xalign(0.0)
                        .ellipsize(gtk::pango::EllipsizeMode::End)
                        .width_chars(0)
                        .hexpand(true)
                        .build();
                    tok.add_css_class("gsa-tweak-key");
                    r.append(&tok);
                    let chip = gtk::Label::new(Some(gs.scope.short_label()));
                    chip.add_css_class("gsa-tweak-micro-chip");
                    chip.add_css_class("gsa-good");
                    r.append(&chip);
                    body.append(&r);
                }
                for w in &effective.wrappers {
                    let r = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                    let tok = gtk::Label::builder()
                        .label(w.wrapper.binary_name())
                        .xalign(0.0)
                        .ellipsize(gtk::pango::EllipsizeMode::End)
                        .width_chars(0)
                        .hexpand(true)
                        .build();
                    tok.add_css_class("gsa-tweak-key");
                    r.append(&tok);
                    let chip = gtk::Label::new(Some(w.scope.short_label()));
                    chip.add_css_class("gsa-tweak-micro-chip");
                    chip.add_css_class("gsa-good");
                    r.append(&chip);
                    body.append(&r);
                }
                for (k, e) in effective.env.iter().chain(effective.custom_env.iter()) {
                    let r = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                    let tok = gtk::Label::builder()
                        .label(format!("{k}={}", e.value))
                        .xalign(0.0)
                        .ellipsize(gtk::pango::EllipsizeMode::End)
                        .width_chars(0)
                        .hexpand(true)
                        .build();
                    tok.add_css_class("gsa-tweak-key");
                    r.append(&tok);
                    let chip = gtk::Label::new(Some(e.scope.short_label()));
                    chip.add_css_class("gsa-tweak-micro-chip");
                    chip.add_css_class(match e.scope {
                        gsa_launch::launch_profile::ProfileScope::Global => "gsa-accent",
                        gsa_launch::launch_profile::ProfileScope::PerGame => "gsa-good",
                    });
                    r.append(&chip);
                    body.append(&r);
                }
                for k in &effective.unset {
                    let r = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                    let tok = gtk::Label::builder()
                        .label(format!("unset {k}"))
                        .xalign(0.0)
                        .ellipsize(gtk::pango::EllipsizeMode::End)
                        .width_chars(0)
                        .hexpand(true)
                        .build();
                    tok.add_css_class("gsa-tweak-key");
                    r.append(&tok);
                    let chip = gtk::Label::new(Some("Unset"));
                    chip.add_css_class("gsa-tweak-micro-chip");
                    chip.add_css_class("gsa-medium");
                    r.append(&chip);
                    body.append(&r);
                }
                let preview_btn = gtk::Button::with_label("Preview launch popup");
                preview_btn.add_css_class("flat");
                preview_btn.add_css_class("gsa-action-btn");
                preview_btn.set_halign(gtk::Align::Start);
                preview_btn.set_margin_top(4);
                let title_preview = game_title;
                let key_preview = game_key;
                let eff_preview = effective;
                preview_btn.connect_clicked(move |btn| {
                    let rcpt = gsa_launch::launch_profile::GsaLaunchReceipt {
                        schema_version: gsa_launch::launch_profile::RECEIPT_SCHEMA_VERSION,
                        timestamp_ms: 0,
                        mode: "preview".into(),
                        profile_id: Some(key_preview.clone()),
                        env: eff_preview.env.clone(),
                        custom_env: eff_preview.custom_env.clone(),
                        unset: eff_preview.unset.clone(),
                        wrappers: eff_preview.wrappers.clone(),
                        skipped_wrappers: Vec::new(),
                        gamescope_args: eff_preview
                            .gamescope
                            .as_ref()
                            .map(|g| g.to_argv())
                            .unwrap_or_default(),
                        gamescope_scope: eff_preview.gamescope.as_ref().map(|g| g.scope),
                    };
                    super::super::launch_splash::present_preview(btn, &title_preview, &rcpt);
                });
                body.append(&preview_btn);
                exp.set_child(Some(&body));
                slot.append(&exp);
                slot.set_visible(true);
            }
            if let (Some(bak_path), Some(ctrl_row), Some(target)) = (
                backup_path,
                ctrl_row.and_then(|r| r.upgrade()),
                launcher_target,
            ) {
                let launcher_name = target.launcher_name();
                let restore_btn = gtk::Button::with_label("Restore launcher backup");
                restore_btn.add_css_class("flat");
                restore_btn.add_css_class("gsa-action-btn");
                restore_btn.set_widget_name("gsa-status-restore-backup");
                restore_btn.set_tooltip_text(Some(&format!(
                    "Restore {} from backup {}",
                    display_compact_path(target.target_path(LauncherWriteScope::PerGame)),
                    display_compact_path(&bak_path)
                )));
                restore_btn.connect_clicked(move |btn| {
                    let host = btn.clone();
                    let target_path =
                        display_compact_path(target.target_path(LauncherWriteScope::PerGame));
                    let bak_display = display_compact_path(&bak_path);
                    let prompt = adw::AlertDialog::builder()
                        .heading(format!("Restore {launcher_name} backup?"))
                        .body(format!("Restore {target_path} from backup {bak_display}?"))
                        .build();
                    prompt.add_responses(&[("cancel", "Cancel"), ("restore", "Restore backup")]);
                    prompt.set_default_response(Some("cancel"));
                    prompt.set_close_response("cancel");
                    prompt.set_response_appearance("restore", adw::ResponseAppearance::Suggested);
                    let t_exec = target.clone();
                    let r_exec = on_reassess.clone();
                    prompt.connect_response(Some("restore"), move |_, _| {
                        let host_w = host.downgrade();
                        let t_bg = t_exec.clone();
                        let r_bg = r_exec.clone();
                        host.set_sensitive(false);
                        gtk::glib::MainContext::default().spawn_local(async move {
                            let res = gtk::gio::spawn_blocking(move || {
                                restore_launcher_backup(&t_bg, LauncherWriteScope::PerGame)
                            })
                            .await
                            .unwrap_or_else(|_| {
                                Err("Background backup restore failed.".to_owned())
                            });
                            let Some(host) = host_w.upgrade() else {
                                return;
                            };
                            host.set_sensitive(true);
                            match res {
                                Ok(restored) => {
                                    show_toast(
                                        &host,
                                        &format!("Restored {}", display_compact_path(&restored)),
                                    );
                                    if let Some(cb) = &r_bg {
                                        cb();
                                    }
                                }
                                Err(err) => {
                                    show_toast(&host, &format!("Could not restore backup: {err}"));
                                }
                            }
                        });
                    });
                    prompt.present(Some(btn));
                });
                ctrl_row.append(&restore_btn);
            }
        }
        StatusStripHydration::Inactive {
            strip,
            head_lbl,
            saved_pill,
            msg_lbl,
            default_head,
            default_msg,
            launcher,
            launcher_target_present,
            display_cmd,
        } => {
            if strip.upgrade().is_none() {
                return;
            }
            let saved_game_overrides = saved_game.filter(|p| p.enabled).map_or(0, |p| {
                p.env.len()
                    + p.custom_env.len()
                    + p.unset.len()
                    + p.wrappers.len()
                    + p.disable_wrappers.len()
                    + usize::from(p.gamescope.is_some())
            });
            if let Some(shadow) = lutris_shadow {
                if let Some(head) = head_lbl.upgrade() {
                    head.set_label(match shadow {
                        LutrisGlobalShadow::EmptyGameOverride => {
                            "gsa-run overridden by blank Lutris game config"
                        }
                        LutrisGlobalShadow::CustomGameOverride => {
                            "gsa-run overridden by custom Lutris game prefix"
                        }
                    });
                }
                if let Some(pill) = saved_pill.upgrade() {
                    pill.set_label(match shadow {
                        LutrisGlobalShadow::EmptyGameOverride => "Global shadowed",
                        LutrisGlobalShadow::CustomGameOverride => "Custom prefix",
                    });
                    pill.set_visible(true);
                }
                if let Some(lbl) = msg_lbl.upgrade() {
                    lbl.set_label(match shadow {
                        LutrisGlobalShadow::EmptyGameOverride => {
                            "Lutris global system.yml already has gsa-run, but this game's Lutris YAML saves an empty Command prefix ('') that overrides it. Click Enable in Lutris… (Global) to clear this blank override, or click ↩ next to Command prefix in Lutris."
                        }
                        LutrisGlobalShadow::CustomGameOverride => {
                            "Lutris global system.yml already has gsa-run, but this game defines a custom per-game Command prefix that overrides global settings. Click Enable in Lutris… (Per-game) to add gsa-run alongside it."
                        }
                    });
                }
                return;
            }
            if let Some(head) = head_lbl.upgrade() {
                head.set_label(&default_head);
            }
            if saved_game_overrides == 0 && covered_by_global == 0 {
                if let Some(pill) = saved_pill.upgrade() {
                    pill.set_visible(false);
                }
                if let Some(lbl) = msg_lbl.upgrade() {
                    lbl.set_label(&default_msg);
                }
                return;
            }
            if let Some(pill) = saved_pill.upgrade() {
                let pill_text = match (covered_by_global, saved_game_overrides) {
                    (g, o) if g > 0 && o > 0 => format!("{g} global + {o} game ready"),
                    (g, 0) => format!("{g} global default{} ready", if g == 1 { "" } else { "s" }),
                    (_, o) => format!("{o} saved waiting"),
                };
                pill.set_label(&pill_text);
                pill.set_visible(true);
            }
            if let Some(lbl) = msg_lbl.upgrade() {
                let launcher_place = if launcher == "Steam" {
                    "Steam Launch Options".to_owned()
                } else {
                    format!("{launcher} launch settings")
                };
                let msg = if covered_by_global > 0 && saved_game_overrides == 0 {
                    let rec_noun = if covered_by_global == 1 {
                        "recommendation is"
                    } else {
                        "recommendations are"
                    };
                    if launcher_target_present {
                        format!(
                            "{covered_by_global} {rec_noun} already saved in your Global Profile. Enable gsa-run in {launcher} (with automatic backup) or paste the command below manually so they apply automatically."
                        )
                    } else {
                        format!(
                            "{covered_by_global} {rec_noun} already saved in your Global Profile, but {launcher_place} doesn't include {display_cmd} yet — add it and reassess so they apply automatically."
                        )
                    }
                } else {
                    let noun = if saved_game_overrides == 1 {
                        "override"
                    } else {
                        "overrides"
                    };
                    if launcher_target_present {
                        format!(
                            "You have {saved_game_overrides} saved GSA {noun} for this game. Enable gsa-run in {launcher} (with automatic backup) or paste the command below manually so tweaks take effect."
                        )
                    } else {
                        format!(
                            "You have {saved_game_overrides} saved GSA {noun} for this game, but {launcher_place} doesn't include {display_cmd} yet — recommendations won't update until you add it and reassess."
                        )
                    }
                };
                lbl.set_label(&msg);
            }
        }
    }
}

fn checklist_box() -> gtk::ListBox {
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Single);
    list.set_activate_on_single_click(true);
    list.add_css_class("boxed-list");
    list
}

fn matching_profile_item(view: &ReportView, setting: &SettingView) -> Option<ProfileItem> {
    let launch = view.suggested_launch.as_ref()?;
    let control_name = setting.control.as_ref().map(|c| c.name);
    let targets = setting
        .change(false)
        .map(|c| c.targets.as_slice())
        .unwrap_or(&[]);
    launch
        .profile_items
        .iter()
        .find(|item| {
            item.action != ProfileAction::Keep
                && (control_name == Some(item.name.as_str())
                    || targets
                        .iter()
                        .any(|t| t == &item.name || t.contains(&item.name)))
        })
        .cloned()
}

fn matching_profile_scope(view: &ReportView, setting: &SettingView) -> Option<ProfileScopeAdvice> {
    matching_profile_item(view, setting).map(|item| item.scope)
}

fn check_row(item: &InspectorItem) -> gtk::ListBoxRow {
    let setting = &item.setting;
    let row = gtk::ListBoxRow::new();
    row.set_widget_name(&format!("decision-{}", setting.detail.id));
    let (tone, _) = priority_style(setting);
    row.add_css_class("gsa-check-row");
    row.add_css_class(tone);

    let outer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    outer.set_valign(gtk::Align::Center);

    let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    dot.add_css_class("gsa-priority-dot");
    dot.add_css_class(tone);
    dot.set_valign(gtk::Align::Center);
    outer.append(&dot);

    let text_col = gtk::Box::new(gtk::Orientation::Vertical, 2);
    text_col.set_hexpand(true);

    let headline_text = setting.headline(false);
    let headline = gtk::Label::builder()
        .label(headline_text)
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .lines(2)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .hexpand(true)
        .build();
    headline.add_css_class("gsa-check-title");
    text_col.append(&headline);

    let scope_short = match item.scope {
        Some(ProfileScopeAdvice::GlobalDefault) => "All games",
        Some(ProfileScopeAdvice::PerGameOnly) => "This game",
        None if setting.is_game_specific_advice() => "Game-specific advice",
        None => setting.area.title(),
    };
    let target_text = setting
        .control
        .as_ref()
        .map(ControlView::assignment)
        .or_else(|| {
            setting
                .change(false)
                .and_then(|c| c.targets.first().cloned())
        })
        .unwrap_or_else(|| setting.current.clone());
    let sub_text = format!("{scope_short} · {target_text}");
    let subtitle = gtk::Label::builder()
        .label(&sub_text)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .single_line_mode(true)
        .hexpand(true)
        .build();
    subtitle.add_css_class("gsa-check-subtitle");
    text_col.append(&subtitle);

    outer.append(&text_col);

    let chevron = gtk::Image::from_icon_name("go-next-symbolic");
    chevron.add_css_class("dim-label");
    chevron.set_valign(gtk::Align::Center);
    outer.append(&chevron);

    row.set_child(Some(&outer));
    row.update_property(&[
        Property::Label(headline_text),
        Property::Description(&sub_text),
    ]);
    row
}

#[allow(clippy::too_many_arguments)]
fn build_advice_card(
    item: &InspectorItem,
    recheck: Option<&RecheckAction>,
    assess: Option<&gtk::Button>,
    apply_ctx: &InspectorApplyCtx,
    open: &OpenDetail,
    selected: &Rc<RefCell<Option<String>>>,
    narrow_bp: &adw::Breakpoint,
) -> (gtk::Box, Option<GlobalCardHydration>) {
    let setting = &item.setting;
    let keep = setting.state == FindingState::Keep;
    let (tone, icon) = priority_style(setting);
    let badge_text = if keep {
        "Keep"
    } else if setting.priority != FindingPriority::None {
        setting.priority.label()
    } else {
        setting.state.label()
    };

    let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    card.set_widget_name(&format!("decision-{}", setting.detail.id));
    card.add_css_class("gsa-setting");
    card.add_css_class("gsa-advice-card");
    card.add_css_class(tone);

    // Top meta row: Severity badge + Scope/advisory pills + right-aligned area caption.
    // Stacks vertically on compact widths (<= 480sp) so multi-pill cards (e.g. scope +
    // "Game-specific advice") never exceed narrow window widths.
    let meta = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    narrow_bp.add_setter(
        &meta,
        "orientation",
        Some(&gtk::Orientation::Vertical.to_value()),
    );
    let badge = priority_badge(badge_text, tone, icon);
    badge.set_halign(gtk::Align::Start);
    badge.set_valign(gtk::Align::Center);
    meta.append(&badge);

    let change_opt = setting.change(false);
    let system_fix_kind = if apply_ctx.is_live && !keep && item.profile_item.is_none() {
        change_opt.and_then(|c| SystemFixKind::from_targets(&c.targets))
    } else {
        None
    };

    let is_system_fix = system_fix_kind.is_some();
    let is_pacing_cleanup =
        !keep && setting.is_pacing_cleanup_eligible() && apply_ctx.on_clean_fps_conflict.is_some();
    let is_launcher_toggle =
        change_opt.is_some_and(|c| c.targets.iter().any(|t| t == "launcher.gamemode"));
    let pills_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    pills_row.set_halign(gtk::Align::Start);
    pills_row.set_valign(gtk::Align::Center);
    narrow_bp.add_setter(
        &pills_row,
        "orientation",
        Some(&gtk::Orientation::Vertical.to_value()),
    );
    let mut has_pill = false;
    let mut scope_pill_ref: Option<gtk::Label> = None;
    if let Some(scope) = item.scope {
        let scope_pill = label(scope.label(), "gsa-scope-pill");
        scope_pill.add_css_class(if scope == ProfileScopeAdvice::GlobalDefault {
            "gsa-accent"
        } else {
            "gsa-neutral"
        });
        scope_pill.set_halign(gtk::Align::Start);
        scope_pill.set_valign(gtk::Align::Center);
        scope_pill.set_wrap(false);
        pills_row.append(&scope_pill);
        has_pill = true;
        scope_pill_ref = Some(scope_pill);
    } else if is_system_fix {
        let sys_pill = label("System setting · Admin required", "gsa-scope-pill");
        sys_pill.add_css_class("gsa-neutral");
        sys_pill.set_halign(gtk::Align::Start);
        sys_pill.set_valign(gtk::Align::Center);
        sys_pill.set_wrap(false);
        pills_row.append(&sys_pill);
        has_pill = true;
    } else if is_pacing_cleanup {
        let clean_pill = label("MangoHud / GOverlay cleanup", "gsa-scope-pill");
        clean_pill.add_css_class("gsa-neutral");
        clean_pill.set_halign(gtk::Align::Start);
        clean_pill.set_valign(gtk::Align::Center);
        clean_pill.set_wrap(false);
        clean_pill.set_tooltip_text(Some(
            "An active fps_limit entry in MangoHud.conf or GOverlay bgmod.conf can be commented out safely with automatic backups.",
        ));
        pills_row.append(&clean_pill);
        has_pill = true;
    } else if is_launcher_toggle {
        let toggle_pill = label("Launcher toggle", "gsa-scope-pill");
        toggle_pill.add_css_class("gsa-neutral");
        toggle_pill.set_halign(gtk::Align::Start);
        toggle_pill.set_valign(gtk::Align::Center);
        toggle_pill.set_wrap(false);
        toggle_pill.set_tooltip_text(Some(
            "Controlled by your launcher's built-in GameMode checkbox rather than a GSA launch profile.",
        ));
        pills_row.append(&toggle_pill);
        has_pill = true;
    }

    if setting.is_game_specific_advice() {
        let game_pill = label("Game-specific advice", "gsa-scope-pill");
        game_pill.add_css_class("gsa-game-advice");
        game_pill.set_halign(gtk::Align::Start);
        game_pill.set_valign(gtk::Align::Center);
        game_pill.set_wrap(false);
        game_pill.set_tooltip_text(Some(
            "Title-specific guidance based on known behavior under Proton/Linux. Hardware, drivers, and game patches vary — keep your current setting if it runs stably on your PC.",
        ));
        pills_row.append(&game_pill);
        has_pill = true;
    }
    if let Some(ctrl) = setting.control.as_ref().filter(|c| c.has_source_overlap()) {
        let locs = ctrl.unique_source_locations();
        let conflict = ctrl.has_source_conflict();
        let pill_text = if conflict {
            if locs.len() > 1 {
                format!("Conflict: {}", locs.join(" vs "))
            } else {
                format!("Conflict in: {}", locs[0])
            }
        } else if locs.len() > 1 {
            format!("Overlap: {}", locs.join(" + "))
        } else {
            format!("Duplicate in: {}", locs[0])
        };
        let src_pill = label(&pill_text, "gsa-scope-pill");
        src_pill.add_css_class(if conflict {
            "gsa-source-conflict"
        } else {
            "gsa-source-external"
        });
        src_pill.set_widget_name("gsa-source-pill");
        src_pill.set_halign(gtk::Align::Start);
        src_pill.set_valign(gtk::Align::Center);
        src_pill.set_ellipsize(gtk::pango::EllipsizeMode::End);
        src_pill.set_single_line_mode(true);
        src_pill.set_tooltip_text(Some(if conflict {
            "Multiple configuration sources define different values for this setting. Only the last source in launch order takes effect."
        } else {
            "This setting is defined in multiple configuration sources with the same value."
        }));
        pills_row.append(&src_pill);
        has_pill = true;
    } else if !keep
        && let Some(loc) = setting
            .control
            .as_ref()
            .and_then(|c| c.location)
            .filter(|l| !l.starts_with("GSA "))
    {
        let src_pill = label(&format!("From: {loc}"), "gsa-scope-pill");
        src_pill.add_css_class("gsa-source-external");
        src_pill.set_widget_name("gsa-source-pill");
        src_pill.set_halign(gtk::Align::Start);
        src_pill.set_valign(gtk::Align::Center);
        src_pill.set_ellipsize(gtk::pango::EllipsizeMode::End);
        src_pill.set_single_line_mode(true);
        src_pill.set_tooltip_text(Some(if loc.starts_with("GOverlay") {
            "Currently set externally by GOverlay, not by GameSetupAdvisor."
        } else {
            "Currently set outside GameSetupAdvisor's launch profiles."
        }));
        pills_row.append(&src_pill);
        has_pill = true;
    }
    if has_pill {
        meta.append(&pills_row);
    }

    let area = label(setting.area.title(), "caption");
    area.add_css_class("dim-label");
    area.set_hexpand(true);
    area.set_xalign(1.0);
    narrow_bp.add_setter(&area, "xalign", Some(&0.0f32.to_value()));
    area.set_valign(gtk::Align::Center);
    area.set_ellipsize(gtk::pango::EllipsizeMode::End);
    area.set_single_line_mode(true);
    meta.append(&area);
    card.append(&meta);

    // Card title (wraps cleanly on narrow widths)
    card.append(&heading(setting.headline(false), "title-4", 3));

    // Two-tile Current -> Recommended comparison (preserves yellow/red/green severity coloring)
    card.append(&value_comparison(setting, false));

    // Plain-English rationale
    if let Some(change) = change_opt {
        card.append(&label(&change.reason, "body"));
        // For manual / non-stageable recommendations (launcher checkboxes, in-game
        // settings), show the exact click path inline so users don't have to open
        // Details just to find where the setting lives.
        if !keep
            && !is_system_fix
            && item.profile_item.is_none()
            && let Some(steps) = &change.steps
            && !steps.instruction.is_empty()
        {
            let how = label(&steps.instruction, "caption");
            how.add_css_class("dim-label");
            card.append(&how);
        }
    } else {
        card.append(&label(&setting.card_summary(false).description, "body"));
    }

    if let Some(ctrl) = setting.control.as_ref().filter(|c| c.has_source_overlap()) {
        let conflict = ctrl.has_source_conflict();
        let chain: Vec<String> = ctrl
            .sources
            .iter()
            .enumerate()
            .map(|(idx, s)| {
                let is_last = idx + 1 == ctrl.sources.len();
                let val = s
                    .value
                    .as_deref()
                    .map(|v| format!(" (={v})"))
                    .unwrap_or_default();
                if is_last {
                    format!("{}{val} [active]", s.location)
                } else {
                    format!("{}{val}", s.location)
                }
            })
            .collect();
        let hint_text = if conflict {
            format!(
                "Conflicting values across {} sources: {}. Changing or removing it in only one source leaves the other active.",
                ctrl.sources.len(),
                chain.join(" → ")
            )
        } else if setting.state == FindingState::Overlap {
            format!(
                "Set in {} sources: {}. Keep it in one source to avoid confusion.",
                ctrl.sources.len(),
                chain.join(" → ")
            )
        } else {
            format!(
                "Set in {} sources: {}. Updating or removing it in only one source leaves the other active.",
                ctrl.sources.len(),
                chain.join(" → ")
            )
        };
        let ext_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        ext_box.add_css_class("gsa-external-source-note");
        if conflict {
            ext_box.add_css_class("gsa-source-conflict");
        }
        ext_box.set_valign(gtk::Align::Center);
        let ext_icon = gtk::Image::from_icon_name(if conflict {
            "dialog-warning-symbolic"
        } else {
            "dialog-information-symbolic"
        });
        ext_icon.set_valign(gtk::Align::Start);
        ext_icon.set_margin_top(2);
        ext_box.append(&ext_icon);
        let ext_note = label(&hint_text, "body");
        ext_note.set_hexpand(true);
        ext_box.append(&ext_note);
        card.append(&ext_box);
    } else if !keep
        && let Some(pi) = item.profile_item.as_ref()
        && pi.action == ProfileAction::Disable
        && let Some(loc) = setting
            .control
            .as_ref()
            .and_then(|c| c.location)
            .filter(|l| l.starts_with("GOverlay"))
    {
        let hint_text = if loc == "GOverlay · Global profile" {
            if apply_ctx.wrapper_active {
                "Set in GOverlay global profile — remove it in GOverlay to fix all games; Stage/Apply unsets it via gsa-run for this game only."
            } else {
                "Set in GOverlay global profile — remove it in GOverlay to fix all games, or enable gsa-run to override for this game only."
            }
        } else {
            "Set in GOverlay — remove it in GOverlay directly, or use Stage/Apply to override it via gsa-run."
        };
        let ext_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        ext_box.add_css_class("gsa-external-source-note");
        ext_box.set_valign(gtk::Align::Center);
        let ext_icon = gtk::Image::from_icon_name("dialog-information-symbolic");
        ext_icon.set_valign(gtk::Align::Start);
        ext_icon.set_margin_top(2);
        ext_box.append(&ext_icon);
        let ext_note = label(hint_text, "body");
        ext_note.set_hexpand(true);
        ext_box.append(&ext_note);
        card.append(&ext_box);
    }

    let already_saved_note = if !apply_ctx.wrapper_active
        && !keep
        && item.scope == Some(ProfileScopeAdvice::GlobalDefault)
        && item.profile_item.is_some()
    {
        let note = label(
            "Already saved in your Global Profile — enable gsa-run for this game to apply it.",
            "caption",
        );
        note.add_css_class("dim-label");
        note.set_visible(false);
        card.append(&note);
        Some(note)
    } else {
        None
    };

    let sys_why_lbl = if is_system_fix {
        let why = label("", "caption");
        why.add_css_class("dim-label");
        why.set_visible(false);
        card.append(&why);
        Some(why)
    } else {
        None
    };

    // Action row: Stage / Apply / Recheck (or System Copy / Apply as admin) on left,
    // Ignore / Details on right; stacks vertically on narrow widths (<= 480sp).
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    actions.set_widget_name("inspector-actions-row");
    narrow_bp.add_setter(
        &actions,
        "orientation",
        Some(&gtk::Orientation::Vertical.to_value()),
    );
    let left_actions = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    left_actions.set_hexpand(true);
    left_actions.set_halign(gtk::Align::Start);
    left_actions.set_valign(gtk::Align::Center);

    let mut has_left_action = false;
    let mut stage_btn_ref: Option<gtk::Button> = None;
    let mut apply_btn_ref: Option<gtk::Button> = None;
    let already_in_global = Rc::new(std::cell::Cell::new(false));
    if apply_ctx.editable_native
        && !keep
        && let Some(profile_item) = item.profile_item.clone()
    {
        has_left_action = true;
        let stage_btn = gtk::Button::with_label("Stage");
        stage_btn.set_widget_name("inspector-stage-tweak");
        stage_btn.add_css_class("suggested-action");
        stage_btn.add_css_class("gsa-action-btn");
        stage_btn.set_tooltip_text(Some(
            "Stage this recommendation in your Pending Changes bar",
        ));
        {
            let tw = apply_ctx.tweaks.clone();
            let p_item = profile_item.clone();
            let sel = selected.clone();
            let id = setting.detail.id.clone();
            stage_btn.connect_clicked(move |btn| {
                *sel.borrow_mut() = Some(id.clone());
                if !tw.stage_single_item(&p_item) {
                    show_toast(
                        btn,
                        &format!("{} is already active in your profile", p_item.name),
                    );
                }
            });
        }
        left_actions.append(&stage_btn);
        stage_btn_ref = Some(stage_btn);

        let apply_btn = gtk::Button::with_label("Apply…");
        apply_btn.set_widget_name("inspector-apply-tweak");
        apply_btn.add_css_class("gsa-action-btn");
        apply_btn.set_tooltip_text(Some(
            "Review and save this recommendation through the GSA Launch Profile dialog",
        ));
        {
            let ctx_a = apply_ctx.clone();
            let sel = selected.clone();
            let id = setting.detail.id.clone();
            let already_saved_flag = already_in_global.clone();
            apply_btn.connect_clicked(move |btn| {
                *sel.borrow_mut() = Some(id.clone());
                let items_slice: &[ProfileItem] = if already_saved_flag.get() {
                    &[]
                } else {
                    std::slice::from_ref(&profile_item)
                };
                let setup_command = ctx_a.setup_command.borrow().clone();
                let change_set = ProfileChangeSet::from_recommendations(
                    &ctx_a.launcher,
                    &ctx_a.game_title,
                    &ctx_a.game_key,
                    ctx_a.lookup.clone(),
                    ctx_a.launcher_target.clone(),
                    ctx_a.wrapper_active,
                    ctx_a.setup_label.as_deref(),
                    Some(setup_command.as_str()),
                    ctx_a.setup_note.as_deref(),
                    items_slice,
                );
                let tw_reload = ctx_a.tweaks.downgrade();
                let reassess_cb = ctx_a.on_reassess.clone();
                let saved_cb = ctx_a.on_profile_saved.clone();
                let saved_key = ctx_a.game_key.clone();
                let was_active = ctx_a.wrapper_active;
                let rehydrate_slot = ctx_a.rehydrate_inactive.clone();
                apply_profile_dialog::present_change_set(btn, change_set, move |outcome| {
                    if let Some(tw) = tw_reload.upgrade() {
                        tw.reload_from_store();
                    }
                    let launcher_state = launcher_state_for_outcome(&outcome);
                    if let Some(cb) = &saved_cb {
                        cb(Some(saved_key.clone()), launcher_state);
                    }
                    if was_active || outcome.launcher.is_some() || outcome.launcher_reverted {
                        if let Some(cb) = &reassess_cb {
                            cb();
                        }
                    } else if let Some(rehydrate) = rehydrate_slot.borrow().as_ref() {
                        rehydrate();
                    }
                });
            });
        }
        left_actions.append(&apply_btn);
        apply_btn_ref = Some(apply_btn);
    } else if let Some(kind) = system_fix_kind {
        has_left_action = true;
        let sys_actions = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        sys_actions.set_visible(false);
        left_actions.append(&sys_actions);

        let card_w = card.downgrade();
        let why_w = sys_why_lbl.as_ref().map(glib::object::ObjectExt::downgrade);
        let sys_actions_w = sys_actions.downgrade();
        let is_live = apply_ctx.is_live;
        let reassess_cb = apply_ctx.on_reassess.clone();
        apply_ctx.host_env.with_env(move |env| {
            let Some(_card) = card_w.upgrade() else {
                return;
            };
            let Some(sys_box) = sys_actions_w.upgrade() else {
                return;
            };
            let plan = build_plan(kind, env);
            if let Some(why) = why_w.as_ref().and_then(glib::WeakRef::upgrade) {
                why.set_label(plan.why_manual);
                why.set_visible(true);
            }
            clear(&sys_box);

            let copy_btn = gtk::Button::with_label(plan.copy_label);
            copy_btn.set_widget_name("system-fix-copy-command");
            copy_btn.add_css_class("gsa-action-btn");
            copy_btn.set_tooltip_text(Some(
                "Copy the terminal command to apply this change manually",
            ));
            {
                let cmd = plan.copy_command.clone();
                let toast_msg = if plan.copy_label.contains("NixOS") {
                    "Copied NixOS configuration snippet"
                } else {
                    "Copied terminal command"
                };
                copy_btn.connect_clicked(move |btn| {
                    btn.clipboard().set_text(&cmd);
                    show_toast(btn, toast_msg);
                });
            }
            sys_box.append(&copy_btn);

            if is_live {
                let admin_btn = gtk::Button::with_label("Apply as admin…");
                admin_btn.set_widget_name("system-fix-apply-admin");
                admin_btn.add_css_class("gsa-action-btn");
                match plan.admin_apply {
                    AdminApplyAvailability::Available => {
                        admin_btn.set_tooltip_text(Some(
                            "Review exact drop-in file and apply with an administrator password prompt",
                        ));
                        let plan_c = plan.clone();
                        let env_c = env.clone();
                        let r_cb = reassess_cb.clone();
                        admin_btn.connect_clicked(move |btn| {
                            let on_ok: Option<Rc<dyn Fn(bool)>> = r_cb.clone().map(|r| {
                                Rc::new(move |immediate: bool| {
                                    if immediate {
                                        r();
                                    }
                                }) as Rc<dyn Fn(bool)>
                            });
                            present_apply_dialog(btn, plan_c.clone(), env_c.clone(), on_ok);
                        });
                    }
                    AdminApplyAvailability::Unavailable(reason) => {
                        admin_btn.set_sensitive(false);
                        admin_btn.set_tooltip_text(Some(reason));
                    }
                }
                sys_box.append(&admin_btn);
            }
            sys_box.set_visible(true);
        });
    } else if apply_ctx.editable_native
        && !keep
        && let Some(gs_fix) = item.gamescope_fix
    {
        has_left_action = true;
        let stage_btn = gtk::Button::with_label("Stage");
        stage_btn.set_widget_name("inspector-stage-gamescope-fix");
        stage_btn.add_css_class("suggested-action");
        stage_btn.add_css_class("gsa-action-btn");
        stage_btn.set_tooltip_text(Some(
            "Stage this per-game Gamescope adjustment in your Pending Changes bar",
        ));
        {
            let tw = apply_ctx.tweaks.clone();
            let sel = selected.clone();
            let id = setting.detail.id.clone();
            stage_btn.connect_clicked(move |btn| {
                *sel.borrow_mut() = Some(id.clone());
                if !tw.stage_gamescope_fix(gs_fix) {
                    show_toast(
                        btn,
                        "This Gamescope adjustment is already active in your profile",
                    );
                }
            });
        }
        left_actions.append(&stage_btn);

        let apply_btn = gtk::Button::with_label("Apply…");
        apply_btn.set_widget_name("inspector-apply-gamescope-fix");
        apply_btn.add_css_class("gsa-action-btn");
        apply_btn.set_tooltip_text(Some(
            "Review and save this per-game Gamescope adjustment through the GSA Launch Profile dialog",
        ));
        {
            let ctx_a = apply_ctx.clone();
            let sel = selected.clone();
            let id = setting.detail.id.clone();
            apply_btn.connect_clicked(move |btn| {
                *sel.borrow_mut() = Some(id.clone());
                let Some(draft) = ctx_a.tweaks.build_gamescope_fix_draft(gs_fix) else {
                    show_toast(
                        btn,
                        "This Gamescope adjustment is already active in your profile",
                    );
                    return;
                };
                let review_ctx = StagedReviewContext {
                    launcher: ctx_a.launcher.clone(),
                    game_title: Some(ctx_a.game_title.clone()),
                    game_key: Some(ctx_a.game_key.clone()),
                    lookup: ctx_a.lookup.clone(),
                    launcher_target: ctx_a.launcher_target.clone(),
                    gsa_wrapper_active: ctx_a.wrapper_active,
                    setup_label: ctx_a.setup_label.clone(),
                    setup_command: Some(ctx_a.setup_command.borrow().clone()),
                    setup_note: ctx_a.setup_note.clone(),
                };
                let tw_reload = ctx_a.tweaks.downgrade();
                let reassess_cb = ctx_a.on_reassess.clone();
                let saved_cb = ctx_a.on_profile_saved.clone();
                let saved_key = ctx_a.game_key.clone();
                let was_active = ctx_a.wrapper_active;
                let rehydrate_slot = ctx_a.rehydrate_inactive.clone();
                apply_profile_dialog::present_staged(btn, review_ctx, draft, move |outcome| {
                    if let Some(tw) = tw_reload.upgrade() {
                        tw.reload_from_store();
                    }
                    if let Some(cb) = &saved_cb {
                        cb(
                            Some(saved_key.clone()),
                            launcher_state_for_outcome(&outcome),
                        );
                    }
                    if (was_active || outcome.launcher.is_some() || outcome.launcher_reverted)
                        && let Some(cb) = &reassess_cb
                    {
                        cb();
                    } else if let Some(rehydrate) = rehydrate_slot.borrow().as_ref() {
                        rehydrate();
                    }
                });
            });
        }
        left_actions.append(&apply_btn);

        let open_gs_btn = gtk::Button::with_label("Open Gamescope");
        open_gs_btn.set_widget_name("inspector-open-gamescope");
        open_gs_btn.add_css_class("flat");
        open_gs_btn.add_css_class("gsa-action-btn");
        open_gs_btn.set_tooltip_text(Some(
            "Jump to the Gamescope tab to review or tweak manually",
        ));
        let switch_tab = apply_ctx.on_switch_tab.clone();
        open_gs_btn.connect_clicked(move |_| {
            switch_tab("gamescope");
        });
        left_actions.append(&open_gs_btn);
    } else if !keep
        && apply_ctx.wrapper_active
        && change_opt.is_some_and(|c| {
            c.targets.iter().any(|t| {
                t.starts_with("Gamescope → ")
                    || t == "gamescope.upscaler_filter"
                    || t == "gamescope.resolution_scaling"
            })
        })
    {
        has_left_action = true;
        let open_gs_btn = gtk::Button::with_label("Open Gamescope");
        open_gs_btn.set_widget_name("inspector-open-gamescope");
        open_gs_btn.add_css_class("gsa-action-btn");
        open_gs_btn.set_tooltip_text(Some(
            "Jump to the Gamescope tab to adjust resolution scaling (-w/-h) or upscaler filter (-F)",
        ));
        let switch_tab = apply_ctx.on_switch_tab.clone();
        open_gs_btn.connect_clicked(move |_| {
            switch_tab("gamescope");
        });
        left_actions.append(&open_gs_btn);
    } else if is_pacing_cleanup && let Some(clean_cb) = apply_ctx.on_clean_fps_conflict.clone() {
        has_left_action = true;
        let clean_btn = gtk::Button::with_label("Clean fps_limit conflict…");
        clean_btn.set_widget_name("gsa-clean-fps-conflict");
        clean_btn.add_css_class("suggested-action");
        clean_btn.add_css_class("gsa-action-btn");
        clean_btn.set_tooltip_text(Some(
            "Preview and comment out conflicting fps_limit entries in MangoHud.conf or bgmod.conf (with automatic .bak backups)",
        ));
        let reassess_cb = apply_ctx.on_reassess.clone();
        clean_btn.connect_clicked(move |btn| {
            let host = btn.clone();
            let btn_w = btn.downgrade();
            btn.set_sensitive(false);
            let clean_exec = clean_cb.clone();
            let reassess_exec = reassess_cb.clone();
            clean_cb(
                true,
                Box::new(move |res| {
                    if let Some(b) = btn_w.upgrade() {
                        b.set_sensitive(true);
                    }
                    match res {
                        Ok(CleanFpsConflictResult::Preview(previews)) => {
                            let changed: Vec<_> =
                                previews.into_iter().filter(|p| p.changed).collect();
                            if changed.is_empty() {
                                show_toast(
                                    &host,
                                    "No active fps_limit entries remain to clean.",
                                );
                                return;
                            }
                            let mut summary_lines = Vec::new();
                            for p in &changed {
                                summary_lines.push(format!(
                                    "• {} ({})",
                                    display_compact_path(&p.target.path),
                                    p.removed_entries.join(", ")
                                ));
                            }
                            let prompt = adw::AlertDialog::builder()
                                .heading("Clean conflicting fps_limit entries?")
                                .body(format!(
                                    "Comment out only conflicting fps_limit entries while preserving all unrelated lines and comments (automatic .gsa-orig.bak and .bak backups are created first):\n\n{}",
                                    summary_lines.join("\n")
                                ))
                                .build();
                            prompt.add_responses(&[
                                ("cancel", "Cancel"),
                                ("clean", "Clean fps_limit"),
                            ]);
                            prompt.set_default_response(Some("cancel"));
                            prompt.set_close_response("cancel");
                            prompt.set_response_appearance(
                                "clean",
                                adw::ResponseAppearance::Suggested,
                            );
                            let host_apply = host.clone();
                            let btn_apply_w = btn_w.clone();
                            let clean_apply = clean_exec.clone();
                            let reassess_apply = reassess_exec.clone();
                            prompt.connect_response(Some("clean"), move |_, _| {
                                if let Some(b) = btn_apply_w.upgrade() {
                                    b.set_sensitive(false);
                                }
                                let host_done = host_apply.downgrade();
                                let btn_done = btn_apply_w.clone();
                                let reassess_done = reassess_apply.clone();
                                clean_apply(
                                    false,
                                    Box::new(move |apply_res| {
                                        if let Some(b) = btn_done.upgrade() {
                                            b.set_sensitive(true);
                                        }
                                        let Some(h) = host_done.upgrade() else {
                                            return;
                                        };
                                        match apply_res {
                                            Ok(CleanFpsConflictResult::Applied {
                                                modified_files,
                                                removed_entries,
                                            }) => {
                                                let count = removed_entries.len();
                                                show_toast(
                                                    &h,
                                                    &format!(
                                                        "Cleaned {count} fps_limit entry/entries across {modified_files} file(s)"
                                                    ),
                                                );
                                                if let Some(cb) = &reassess_done {
                                                    cb();
                                                }
                                            }
                                            Ok(CleanFpsConflictResult::Preview(_)) => {}
                                            Err(err) => {
                                                show_toast(
                                                    &h,
                                                    &format!(
                                                        "Could not clean fps_limit conflict: {err}"
                                                    ),
                                                );
                                            }
                                        }
                                    }),
                                );
                            });
                            prompt.present(Some(&host));
                        }
                        Ok(CleanFpsConflictResult::Applied { .. }) => {}
                        Err(err) => {
                            show_toast(
                                &host,
                                &format!("Could not preview fps_limit cleanup: {err}"),
                            );
                        }
                    }
                }),
            );
        });
        left_actions.append(&clean_btn);
    }

    if let (Some(run), Some(assess_btn)) = (recheck.filter(|_| item.can_recheck), assess) {
        has_left_action = true;
        let recheck_btn = gtk::Button::with_label("Recheck");
        recheck_btn.set_widget_name("recheck-this-change");
        recheck_btn.add_css_class("gsa-action-btn");
        recheck_btn.set_valign(gtk::Align::Center);
        assess_btn
            .bind_property("sensitive", &recheck_btn, "sensitive")
            .sync_create()
            .build();
        recheck_btn.set_tooltip_text(Some(
            "Read this game's current settings and verify the suggested edit",
        ));
        if let Some(change) = change_opt {
            recheck_btn.update_property(&[Property::Description(&change.headline)]);
        }
        let (token, id, run) = (item.token, setting.detail.id.clone(), run.clone());
        let sel = selected.clone();
        recheck_btn.connect_clicked(move |_| {
            *sel.borrow_mut() = Some(id.clone());
            run(token, id.clone());
        });
        left_actions.append(&recheck_btn);
    }

    // Place explanatory manual/launcher-toggle hints on their own wrapping line above
    // the horizontal action bar so compact widths (<= 380px) never overflow horizontally.
    if is_launcher_toggle && !keep && !apply_ctx.wrapper_active {
        let hint = label(
            "Enable gsa-run to stage via GSA, or toggle in launcher",
            "caption",
        );
        hint.add_css_class("dim-label");
        card.append(&hint);
    } else if !has_left_action && !keep {
        let manual_note = label("Manual change — see Details", "caption");
        manual_note.add_css_class("dim-label");
        card.append(&manual_note);
    }

    actions.append(&left_actions);

    let right_actions = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    right_actions.set_valign(gtk::Align::Start);
    right_actions.set_halign(gtk::Align::End);

    if apply_ctx.is_live && !keep {
        let rule_key = rule_key_for_setting(setting);
        let is_global_scope =
            item.scope == Some(ProfileScopeAdvice::GlobalDefault) || is_system_fix;
        let is_high = setting.priority == FindingPriority::High;
        let ignore_btn = gtk::Button::with_label("Ignore");
        ignore_btn.set_widget_name("gsa-advice-card-ignore");
        ignore_btn.add_css_class("flat");
        ignore_btn.add_css_class("gsa-action-btn");
        ignore_btn.add_css_class("dim-label");
        ignore_btn.set_tooltip_text(Some(if is_global_scope {
            "Hide this recommendation across all games (restorable from Ignored below)"
        } else {
            "Hide this recommendation for this game (restorable from Ignored below)"
        }));
        {
            let rules_rc = apply_ctx.ignored_rules.clone();
            let on_changed = apply_ctx.on_ignored_changed.clone();
            let game_key = apply_ctx.game_key.clone();
            let headline = setting.headline(false).to_owned();
            let r_key = rule_key;
            let perform_ignore: Rc<dyn Fn(&gtk::Widget)> = Rc::new(move |anchor: &gtk::Widget| {
                let changed = if is_global_scope {
                    rules_rc.borrow_mut().ignore_global(&r_key)
                } else {
                    rules_rc.borrow_mut().ignore_game(&game_key, &r_key)
                };
                if !changed {
                    return;
                }
                let toast_msg = if is_global_scope {
                    "Ignored for all games"
                } else {
                    "Ignored for this game"
                };
                let rules_undo = rules_rc.clone();
                let on_changed_undo = on_changed.clone();
                let game_key_undo = game_key.clone();
                let r_key_undo = r_key.clone();
                show_undo_toast(anchor, toast_msg, move || {
                    {
                        let mut rules = rules_undo.borrow_mut();
                        if is_global_scope {
                            rules.global.remove(&r_key_undo);
                        } else if let Some(set) = rules.per_game.get_mut(&game_key_undo) {
                            set.remove(&r_key_undo);
                            if set.is_empty() {
                                rules.per_game.remove(&game_key_undo);
                            }
                        }
                    }
                    if let Some(cb) = &on_changed_undo {
                        cb();
                    }
                });
                if let Some(cb) = &on_changed {
                    cb();
                }
            });

            ignore_btn.connect_clicked(move |btn| {
                if !is_high {
                    perform_ignore(btn.upcast_ref());
                    return;
                }
                let scope_phrase = if is_global_scope {
                    "across all games"
                } else {
                    "for this game"
                };
                let dialog = adw::AlertDialog::builder()
                    .heading("Ignore high-priority warning?")
                    .body(format!(
                        "\"{headline}\" is flagged as high priority. Ignoring it hides this warning {scope_phrase} from advice counts and Stage all. You can restore it anytime from Ignored below."
                    ))
                    .build();
                dialog.add_responses(&[("cancel", "Cancel"), ("ignore", "Ignore anyway")]);
                dialog.set_default_response(Some("cancel"));
                dialog.set_close_response("cancel");
                dialog.set_response_appearance("ignore", adw::ResponseAppearance::Destructive);
                let run_ignore = perform_ignore.clone();
                let host = btn.clone();
                dialog.connect_response(Some("ignore"), move |_, _| {
                    run_ignore(host.upcast_ref());
                });
                dialog.present(Some(btn));
            });
        }
        right_actions.append(&ignore_btn);
    }

    let details_btn = gtk::Button::with_label("Details");
    details_btn.set_widget_name("gsa-advice-card-details");
    details_btn.add_css_class("flat");
    details_btn.add_css_class("gsa-action-btn");
    details_btn.set_tooltip_text(Some(&format!(
        "Inspect setup steps, undo notes, and evidence for {}",
        setting.headline(false)
    )));
    {
        let open_c = open.clone();
        let setting_c = setting.clone();
        let sel = selected.clone();
        details_btn.connect_clicked(move |_| {
            *sel.borrow_mut() = Some(setting_c.detail.id.clone());
            open_c(DetailContent::Setting {
                setting: Box::new(setting_c.clone()),
                preview: false,
            });
        });
    }
    right_actions.append(&details_btn);
    actions.append(&right_actions);
    card.append(&actions);
    let global_hydration = match (
        scope_pill_ref,
        already_saved_note,
        item.profile_item.clone(),
    ) {
        (Some(pill), Some(note), Some(p_item)) => Some(GlobalCardHydration {
            item: p_item,
            already_in_global,
            scope_pill: pill.downgrade(),
            already_saved_note: note.downgrade(),
            stage_btn: stage_btn_ref
                .as_ref()
                .map(glib::object::ObjectExt::downgrade),
            apply_btn: apply_btn_ref
                .as_ref()
                .map(glib::object::ObjectExt::downgrade),
        }),
        _ => None,
    };
    (card, global_hydration)
}

fn build_ignored_row(
    setting: &SettingView,
    game_key: &str,
    ignored_rules: &Rc<RefCell<IgnoredRules>>,
    on_ignored_changed: &Option<Rc<dyn Fn()>>,
    open: &OpenDetail,
    is_live: bool,
) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::builder()
        .activatable(false)
        .selectable(false)
        .build();
    let rule_key = rule_key_for_setting(setting);
    let is_global = ignored_rules.borrow().is_ignored_globally(&rule_key);

    let outer = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    outer.set_margin_top(10);
    outer.set_margin_bottom(10);
    outer.set_margin_start(12);
    outer.set_margin_end(12);

    let info = gtk::Box::new(gtk::Orientation::Vertical, 4);
    info.set_hexpand(true);
    info.set_valign(gtk::Align::Center);

    let title_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let title_lbl = label(setting.headline(false), "heading");
    title_lbl.set_valign(gtk::Align::Center);
    title_row.append(&title_lbl);

    let scope_chip = gtk::Label::new(Some(if is_global { "All games" } else { "This game" }));
    scope_chip.add_css_class("gsa-tweak-micro-chip");
    scope_chip.add_css_class(if is_global {
        "gsa-accent"
    } else {
        "gsa-neutral"
    });
    scope_chip.set_valign(gtk::Align::Center);
    title_row.append(&scope_chip);
    info.append(&title_row);

    let sub_text = if !setting.current.is_empty() {
        format!("Current: {}", setting.current)
    } else {
        setting.card_summary(false).description
    };
    let sub_lbl = label(&sub_text, "caption");
    sub_lbl.add_css_class("dim-label");
    info.append(&sub_lbl);
    outer.append(&info);

    let btns = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    btns.set_valign(gtk::Align::Center);

    let details_btn = gtk::Button::with_label("Details");
    details_btn.set_widget_name("gsa-ignored-details");
    details_btn.add_css_class("flat");
    details_btn.add_css_class("gsa-action-btn");
    {
        let open_c = open.clone();
        let setting_c = setting.clone();
        details_btn.connect_clicked(move |_| {
            open_c(DetailContent::Setting {
                setting: Box::new(setting_c.clone()),
                preview: false,
            });
        });
    }
    btns.append(&details_btn);

    if is_live {
        let restore_btn = gtk::Button::with_label("Restore");
        restore_btn.set_widget_name("gsa-ignored-restore");
        restore_btn.add_css_class("gsa-action-btn");
        restore_btn.set_tooltip_text(Some("Show this recommendation in Advice again"));
        let rules_rc = ignored_rules.clone();
        let on_changed = on_ignored_changed.clone();
        let gk = game_key.to_owned();
        let rk = rule_key;
        restore_btn.connect_clicked(move |btn| {
            let (removed_global, removed_game) = rules_rc.borrow_mut().restore(&gk, &rk);
            if removed_global || removed_game {
                show_toast(btn, "Restored recommendation");
                if let Some(cb) = &on_changed {
                    cb();
                }
            }
        });
        btns.append(&restore_btn);
    }

    outer.append(&btns);
    row.set_child(Some(&outer));
    row
}

type WideEmptyActions = Option<(Rc<dyn Fn()>, Rc<dyn Fn()>)>;

fn render_empty_right(
    card: &gtk::Box,
    title: &str,
    description: &str,
    active_sources_note: Option<&str>,
    on_open_inspect: Rc<dyn Fn()>,
    actions: WideEmptyActions,
) {
    clear(card);
    card.append(&heading(title, "title-3", 2));
    card.append(&label(description, "dim-label"));

    if let Some(note_text) = active_sources_note {
        let note_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        note_box.add_css_class("gsa-external-source-note");
        note_box.set_widget_name("gsa-active-sources-note");
        note_box.set_valign(gtk::Align::Center);
        let note_icon = gtk::Image::from_icon_name("dialog-information-symbolic");
        note_icon.set_valign(gtk::Align::Start);
        note_icon.set_margin_top(2);
        note_box.append(&note_icon);
        let note_lbl = label(note_text, "body");
        note_lbl.set_hexpand(true);
        note_box.append(&note_lbl);
        card.append(&note_box);
    }

    let btn_flow = gtk::FlowBox::builder()
        .halign(gtk::Align::Start)
        .focusable(false)
        .selection_mode(gtk::SelectionMode::None)
        .column_spacing(8)
        .row_spacing(6)
        .min_children_per_line(1)
        .max_children_per_line(3)
        .build();

    let inspect_btn = gtk::Button::with_label("Diagnostics & Evidence");
    inspect_btn.set_widget_name("open-inspect-button");
    inspect_btn.set_halign(gtk::Align::Start);
    inspect_btn.connect_clicked(move |_| on_open_inspect());
    super::flow_item(&btn_flow, &inspect_btn);

    if let Some((on_tweaks, on_gamescope)) = actions {
        let tweaks_btn = gtk::Button::with_label("Browse Tweaks");
        tweaks_btn.set_widget_name("empty-browse-tweaks");
        tweaks_btn.add_css_class("suggested-action");
        tweaks_btn.set_halign(gtk::Align::Start);
        tweaks_btn.connect_clicked(move |_| on_tweaks());
        super::flow_item(&btn_flow, &tweaks_btn);

        let gs_btn = gtk::Button::with_label("Configure Gamescope");
        gs_btn.set_widget_name("empty-configure-gamescope");
        gs_btn.set_halign(gtk::Align::Start);
        gs_btn.connect_clicked(move |_| on_gamescope());
        super::flow_item(&btn_flow, &gs_btn);
    }

    card.append(&btn_flow);
}

#[cfg(test)]
pub(super) fn suggested_launch_card(launch: &SuggestedLaunch, launcher: &str) -> gtk::Box {
    quick_apply_card(
        launch,
        launcher,
        "Game",
        "steam-native-1-abcd",
        None,
        None,
        None,
        None,
        None,
        BTreeMap::new(),
        None,
        Rc::new(RefCell::new(None)),
    )
    .0
}

#[allow(clippy::too_many_arguments)]
fn quick_apply_card(
    launch: &SuggestedLaunch,
    launcher: &str,
    game_title: &str,
    game_key: &str,
    lookup: Option<gsa_launch::launch_profile::GsaLookupEntry>,
    launcher_target: Option<LauncherTarget>,
    on_reassess: Option<Rc<dyn Fn()>>,
    on_profile_saved: Option<ProfileSavedCallback>,
    saved_modes: Option<super::QuickApplyModes>,
    discovered_titles: BTreeMap<String, String>,
    tweaks: Option<WeakTweaksView>,
    rehydrate_inactive: RehydrateSlot,
) -> (gtk::Box, Option<QuickApplyHydration>) {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    card.set_widget_name("suggested-launch-options");
    card.add_css_class("card");
    card.add_css_class("gsa-launch-card");

    let is_env_only_launcher = matches!(launcher, "Lutris" | "Heroic")
        || matches!(
            launch.launcher_label.as_deref(),
            Some("Lutris Environment Variables" | "Heroic Environment Variables")
        );
    let show_launcher_env = is_env_only_launcher && launch.launcher_command.is_some();
    let show_launcher_args = launch.launcher_command.is_some()
        && launch.launcher_label.as_deref() != Some("Steam Launch Options")
        && !is_env_only_launcher;
    let is_steam_or_manual = matches!(launcher, "Steam" | "Manual");
    let show_steam = launch.steam_command.is_some()
        && (launch.launcher_label.as_deref() == Some("Steam Launch Options")
            || (launch.launcher_command.is_none() && is_steam_or_manual));
    let show_wrapper_fallback = !show_steam
        && !show_launcher_args
        && !show_launcher_env
        && launch.goverlay_env.is_none()
        && launch.steam_command.is_some();

    let has_primary =
        show_steam || show_launcher_args || show_launcher_env || show_wrapper_fallback;
    let has_gsa_profile = !launch.profile_items.is_empty() && launch.gsa_setup_command.is_some();
    let default_gsa_profile = if has_primary && has_gsa_profile {
        saved_modes
            .as_ref()
            .and_then(|modes| modes.borrow().get(game_key).copied())
            .unwrap_or(true)
    } else {
        has_gsa_profile
    };

    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = heading("Quick apply", "title-4", 3);
    title.set_hexpand(true);
    title.set_valign(gtk::Align::Center);
    header.append(&title);

    let mut mode_buttons = None;
    if has_primary && has_gsa_profile {
        let toggle_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        toggle_box.add_css_class("linked");
        toggle_box.add_css_class("gsa-mode-toggle");
        toggle_box.set_valign(gtk::Align::Center);

        let primary_label = if show_steam {
            "Steam"
        } else if show_launcher_args || show_launcher_env {
            launcher
        } else {
            "Manual"
        };
        let gsa_btn = gtk::ToggleButton::with_label("GSA Profile");
        gsa_btn.set_widget_name("quick-apply-gsa-mode");
        let primary_btn = gtk::ToggleButton::with_label(primary_label);
        primary_btn.set_widget_name("quick-apply-primary-mode");
        primary_btn.set_group(Some(&gsa_btn));

        toggle_box.append(&gsa_btn);
        toggle_box.append(&primary_btn);
        header.append(&toggle_box);
        mode_buttons = Some((primary_btn, gsa_btn));
    }
    card.append(&header);

    let mut primary_box_opt = None;
    if has_primary {
        let primary_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let mut preview_block = None;
        let mut preview_expander_label = "View launch command";

        if show_steam && let Some(cmd) = &launch.steam_command {
            let section_title = launch
                .launcher_label
                .as_deref()
                .unwrap_or("Steam Launch Options");
            let btn = copy_button_with_feedback(
                "Copy Steam launch options",
                "copy-steam-launch-options",
                cmd.clone(),
                "Copied Steam launch options",
                true,
            );
            btn.set_hexpand(true);
            primary_box.append(&btn);
            preview_block = Some(code_preview_block(section_title, cmd));
        } else if show_launcher_env && let Some(env_text) = &launch.launcher_command {
            let section_title = launch
                .launcher_label
                .as_deref()
                .unwrap_or("Launcher Environment Variables");
            let (btn_label, toast_text) = match launcher {
                "Lutris" => (
                    "Copy Lutris environment variables",
                    "Copied Lutris environment variables",
                ),
                "Heroic" => (
                    "Copy Heroic environment variables",
                    "Copied Heroic environment variables",
                ),
                _ => ("Copy environment variables", "Copied environment variables"),
            };
            let btn = copy_button_with_feedback(
                btn_label,
                "copy-launcher-env",
                env_text.clone(),
                toast_text,
                true,
            );
            btn.set_hexpand(true);
            primary_box.append(&btn);
            preview_expander_label = "View environment variables";
            preview_block = Some(code_preview_block(section_title, env_text));
        } else if show_launcher_args && let Some(cmd) = &launch.launcher_command {
            let section_title = launch
                .launcher_label
                .as_deref()
                .unwrap_or("Launcher Launch Arguments");
            let btn = copy_button_with_feedback(
                "Copy launch arguments",
                "copy-launcher-command",
                cmd.clone(),
                "Copied launch arguments",
                true,
            );
            btn.set_hexpand(true);
            primary_box.append(&btn);
            preview_block = Some(code_preview_block(section_title, cmd));
        } else if show_wrapper_fallback && let Some(cmd) = &launch.steam_command {
            let section_title = launch
                .launcher_label
                .as_deref()
                .unwrap_or("Steam-style Launch Options");
            let btn = copy_button_with_feedback(
                "Copy launch options",
                "copy-wrapper-launch-options",
                cmd.clone(),
                "Copied launch options",
                true,
            );
            btn.set_hexpand(true);
            primary_box.append(&btn);
            preview_block = Some(code_preview_block(section_title, cmd));
        }

        if let Some(block) = preview_block {
            let cmd_exp = expander(preview_expander_label);
            let cmd_body = gtk::Box::new(gtk::Orientation::Vertical, 6);
            cmd_body.set_margin_top(6);
            cmd_body.append(&block);
            if !launch.changes.is_empty() {
                cmd_body.append(&label(
                    &format!("Included: {}", launch.changes.join(" · ")),
                    "metadata",
                ));
            }
            cmd_exp.set_child(Some(&cmd_body));
            primary_box.append(&cmd_exp);
        }

        primary_box.set_visible(!default_gsa_profile);
        card.append(&primary_box);
        primary_box_opt = Some(primary_box);
    }

    let mut gsa_box_opt = None;
    let mut qa_hydration = None;
    if has_gsa_profile {
        let gsa_box = gtk::Box::new(gtk::Orientation::Vertical, 8);

        let apply_btn = gtk::Button::with_label("Apply to GSA Profile…");
        apply_btn.set_widget_name("apply-to-gsa-profile");
        apply_btn.add_css_class("suggested-action");
        apply_btn.set_hexpand(true);
        apply_btn.set_tooltip_text(Some(
            "Review and save Global and Per-game settings into GSA's cascading launch profiles",
        ));
        let all_items = launch.profile_items.clone();
        let items_slot = Rc::new(RefCell::new(all_items.clone()));
        let items_for_click = items_slot.clone();
        let launcher_owned = launcher.to_owned();
        let title_owned = game_title.to_owned();
        let key_owned = game_key.to_owned();
        let wrapper_active = launch.gsa_wrapper_active;
        let setup_label_owned = launch.gsa_setup_label.clone();
        let setup_cmd_owned = launch.gsa_setup_command.clone();
        let setup_note_owned = launch.gsa_setup_note.clone();
        let reassess_apply = on_reassess.clone();
        let lookup_apply = lookup;
        let launcher_target_apply = launcher_target;
        let saved_apply = on_profile_saved.clone();
        let tweaks_apply = tweaks.clone();
        let rehydrate_apply = rehydrate_inactive.clone();
        apply_btn.connect_clicked(move |btn| {
            let reassess_cb = reassess_apply.clone();
            let saved_cb = saved_apply.clone();
            let tweaks_cb = tweaks_apply.clone();
            let rehydrate_slot = rehydrate_apply.clone();
            let saved_key = key_owned.clone();
            super::super::apply_profile_dialog::present(
                btn,
                &launcher_owned,
                &title_owned,
                &key_owned,
                lookup_apply.clone(),
                launcher_target_apply.clone(),
                wrapper_active,
                setup_label_owned.as_deref(),
                setup_cmd_owned.as_deref(),
                setup_note_owned.as_deref(),
                items_for_click.borrow().clone(),
                move |outcome| {
                    let launcher_state = launcher_state_for_outcome(&outcome);
                    if let Some(tw) = tweaks_cb.as_ref().and_then(WeakTweaksView::upgrade) {
                        tw.reload_from_store();
                    }
                    if let Some(cb) = &saved_cb {
                        cb(Some(saved_key.clone()), launcher_state);
                    }
                    if wrapper_active || outcome.launcher.is_some() || outcome.launcher_reverted {
                        if let Some(cb) = &reassess_cb {
                            cb();
                        }
                    } else if let Some(rehydrate) = rehydrate_slot.borrow().as_ref() {
                        rehydrate();
                    }
                },
            );
        });
        gsa_box.append(&apply_btn);

        let meta_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        meta_row.set_halign(gtk::Align::Center);
        let global_count = launch
            .profile_items
            .iter()
            .filter(|it| it.scope == ProfileScopeAdvice::GlobalDefault)
            .count();
        let game_count = launch.profile_items.len() - global_count;
        let scope_summary = match (global_count, game_count) {
            (g, p) if g > 0 && p > 0 => format!("{g} global · {p} this game"),
            (g, 0) if g > 0 => format!("{g} global"),
            (_, p) => format!("{p} this game"),
        };
        let pill = label(&scope_summary, "gsa-scope-pill");
        pill.add_css_class(if launch.gsa_wrapper_active {
            "gsa-good"
        } else {
            "gsa-neutral"
        });
        meta_row.append(&pill);
        qa_hydration = Some(QuickApplyHydration {
            all_items,
            items_slot,
            pill: pill.downgrade(),
            apply_btn: apply_btn.downgrade(),
        });

        let manage_btn = gtk::Button::with_label("Manage…");
        manage_btn.set_widget_name("manage-gsa-profiles");
        manage_btn.add_css_class("flat");
        manage_btn.add_css_class("gsa-action-btn");
        manage_btn.set_tooltip_text(Some("Inspect, toggle, or delete saved GSA launch profiles"));
        let key_mgr = game_key.to_owned();
        let title_mgr = game_title.to_owned();
        let reassess_mgr = on_reassess;
        let saved_mgr = on_profile_saved;
        let tweaks_mgr = tweaks;
        let rehydrate_mgr = rehydrate_inactive;
        manage_btn.connect_clicked(move |btn| {
            let host = btn.clone();
            let reassess_cb = reassess_mgr.clone();
            let saved_cb = saved_mgr.clone();
            let tweaks_cb = tweaks_mgr.clone();
            let rehydrate_slot = rehydrate_mgr.clone();
            let titles_cb = discovered_titles.clone();
            super::super::apply_profile_dialog::present_manager_with_titles(
                btn,
                Some(&key_mgr),
                Some(&title_mgr),
                titles_cb,
                move || {
                    show_toast(&host, "Updated GSA launch profiles");
                    if let Some(tw) = tweaks_cb.as_ref().and_then(WeakTweaksView::upgrade) {
                        tw.reload_from_store();
                    }
                    if let Some(cb) = &saved_cb {
                        cb(None, None);
                    }
                    if wrapper_active {
                        if let Some(cb) = &reassess_cb {
                            cb();
                        }
                    } else if let Some(rehydrate) = rehydrate_slot.borrow().as_ref() {
                        rehydrate();
                    }
                },
            );
        });
        meta_row.append(&manage_btn);
        gsa_box.append(&meta_row);

        if !launch.gsa_wrapper_active
            && let Some(cmd) = &launch.gsa_setup_command
        {
            let setup_exp = expander("One-time wrapper setup");
            let setup_body = gtk::Box::new(gtk::Orientation::Vertical, 6);
            setup_body.set_margin_top(6);
            let caption = launch
                .gsa_setup_label
                .as_deref()
                .unwrap_or("Launcher wrapper command");
            setup_body.append(&code_preview_block(caption, cmd));
            if let Some(note) = &launch.gsa_setup_note {
                setup_body.append(&label(note, "metadata"));
            }
            let copy_setup = copy_button_with_feedback(
                "Copy setup command",
                "copy-gsa-setup-command",
                cmd.clone(),
                "Copied gsa-run setup command",
                false,
            );
            copy_setup.set_halign(gtk::Align::Start);
            setup_body.append(&copy_setup);
            setup_exp.set_child(Some(&setup_body));
            gsa_box.append(&setup_exp);
        }

        let details_exp = expander("View profile settings");
        let details_body = gtk::Box::new(gtk::Orientation::Vertical, 8);
        details_body.set_margin_top(6);
        details_body.append(&profile_items_preview(&launch.profile_items));
        if !launch.changes.is_empty() {
            details_body.append(&label(
                &format!("Included: {}", launch.changes.join(" · ")),
                "metadata",
            ));
        }
        details_exp.set_child(Some(&details_body));
        gsa_box.append(&details_exp);

        gsa_box.set_visible(default_gsa_profile);
        card.append(&gsa_box);
        gsa_box_opt = Some(gsa_box);
    }

    if let (Some((primary_btn, gsa_btn)), Some(p_box), Some(g_box)) =
        (mode_buttons, primary_box_opt, gsa_box_opt)
    {
        if default_gsa_profile {
            gsa_btn.set_active(true);
        } else {
            primary_btn.set_active(true);
        }
        let mode_key = game_key.to_owned();
        gsa_btn.connect_toggled(move |btn| {
            let active = btn.is_active();
            p_box.set_visible(!active);
            g_box.set_visible(active);
            if let Some(modes) = &saved_modes {
                modes.borrow_mut().insert(mode_key.clone(), active);
            }
        });
    } else if !has_primary && !has_gsa_profile && !launch.changes.is_empty() {
        card.append(&label(
            &format!("Included: {}", launch.changes.join(" · ")),
            "metadata",
        ));
    }

    (card, qa_hydration)
}

fn copy_button_with_feedback(
    caption: &str,
    widget_name: &str,
    payload: String,
    toast_text: &'static str,
    primary: bool,
) -> gtk::Button {
    let button = gtk::Button::with_label(caption);
    button.set_widget_name(widget_name);
    if primary {
        button.add_css_class("suggested-action");
    }
    button.connect_clicked(move |btn| {
        btn.clipboard().set_text(&payload);
        show_toast(btn, toast_text);
        crate::desktop::safe_announce(btn, toast_text, gtk::AccessibleAnnouncementPriority::Medium);
    });
    button
}

fn profile_item_row(item: &ProfileItem) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Vertical, 4);
    row.add_css_class("gsa-kv-row");

    let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let assignment = match (&item.value, item.action) {
        (Some(val), _) => format!("{}={val}", item.name),
        (None, ProfileAction::Disable) => format!("unset / disable {}", item.name),
        (None, _) => item.name.clone(),
    };
    let headline = label(&assignment, "gsa-assignment");
    headline.set_hexpand(true);
    top.append(&headline);

    let chip = label(item.action.label(), "gsa-diag-chip");
    chip.add_css_class(match item.action {
        ProfileAction::Enable => "gsa-good",
        ProfileAction::Disable => "gsa-medium",
        ProfileAction::Keep => "gsa-neutral",
    });
    chip.set_valign(gtk::Align::Start);
    chip.set_wrap(false);
    top.append(&chip);
    row.append(&top);

    if !item.scope_reason.is_empty() {
        row.append(&label(item.scope_reason, "metadata"));
    }
    row
}

fn profile_scope_section(
    heading_text: &str,
    chip_class: &str,
    note: &str,
    items: &[&ProfileItem],
) -> gtk::Box {
    let section = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let pill = label(heading_text, "gsa-diag-chip");
    if !chip_class.is_empty() {
        pill.add_css_class(chip_class);
    }
    pill.set_valign(gtk::Align::Center);
    pill.set_wrap(false);
    header.append(&pill);
    if !note.is_empty() {
        let hint = label(note, "metadata");
        hint.set_hexpand(true);
        hint.set_valign(gtk::Align::Center);
        header.append(&hint);
    }
    section.append(&header);

    for item in items {
        section.append(&profile_item_row(item));
    }
    section
}

fn profile_items_preview(items: &[ProfileItem]) -> gtk::Box {
    let guide = gtk::Box::new(gtk::Orientation::Vertical, 10);
    guide.set_widget_name("gsa-profile-preview-guide");
    guide.add_css_class("gsa-guide-card");

    let global: Vec<&ProfileItem> = items
        .iter()
        .filter(|it| it.scope == ProfileScopeAdvice::GlobalDefault)
        .collect();
    let per_game: Vec<&ProfileItem> = items
        .iter()
        .filter(|it| it.scope == ProfileScopeAdvice::PerGameOnly)
        .collect();

    if !global.is_empty() {
        guide.append(&profile_scope_section(
            "Global profile (all games)",
            "gsa-accent",
            "Inherited automatically by all games using gsa-run.",
            &global,
        ));
    }
    if !per_game.is_empty() {
        guide.append(&profile_scope_section(
            "This game only",
            "",
            "Overrides or unsets settings for this game alone.",
            &per_game,
        ));
    }

    guide
}

fn build_mod_file_chips(items: &[String]) -> Option<gtk::FlowBox> {
    if items.is_empty() {
        return None;
    }
    let chips = gtk::FlowBox::builder()
        .halign(gtk::Align::Fill)
        .focusable(false)
        .selection_mode(gtk::SelectionMode::None)
        .min_children_per_line(1)
        .max_children_per_line(4)
        .column_spacing(6)
        .row_spacing(6)
        .build();
    for item in items.iter().take(6) {
        let chip = label(item, "gsa-mod-file-chip");
        chip.set_wrap(false);
        chip.set_selectable(true);
        super::flow_item(&chips, &chip);
    }
    if items.len() > 6 {
        let more = label(&format!("+{} more", items.len() - 6), "gsa-mod-file-more");
        more.set_wrap(false);
        super::flow_item(&chips, &more);
    }
    Some(chips)
}

fn build_mod_option_box(title: &str, recommended: bool, body: &str) -> gtk::Box {
    let opt = gtk::Box::new(gtk::Orientation::Vertical, 4);
    opt.add_css_class("gsa-mod-option");
    if recommended {
        opt.add_css_class("gsa-mod-option-recommended");
    }

    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title_lbl = label(title, "gsa-mod-option-title");
    title_lbl.set_wrap(false);
    head.append(&title_lbl);
    if recommended {
        let rec_pill = label("Recommended", "gsa-scope-pill");
        rec_pill.add_css_class("gsa-accent");
        rec_pill.set_wrap(false);
        rec_pill.set_valign(gtk::Align::Center);
        head.append(&rec_pill);
    }
    opt.append(&head);

    let body_lbl = label(body, "gsa-mod-option-body");
    opt.append(&body_lbl);
    opt
}

#[allow(clippy::too_many_arguments)]
fn build_mod_hygiene_card(
    hygiene: &gsa_collect::collection::ModHygieneReport,
    setting: Option<&SettingView>,
    game_key: &str,
    is_live: bool,
    on_remediate: Option<RemediateAction>,
    on_reassess: Option<Rc<dyn Fn()>>,
    open: &OpenDetail,
    ignored_rules: &Rc<RefCell<IgnoredRules>>,
    on_ignored_changed: Option<Rc<dyn Fn()>>,
    narrow_bp: &adw::Breakpoint,
) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    card.add_css_class("gsa-status-strip");
    card.add_css_class("gsa-mod-card");
    card.add_css_class("gsa-mod-conflict");
    card.set_widget_name("gsa-mod-hygiene-card");

    let meta = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let badge = priority_badge("High priority", "gsa-high", "dialog-warning-symbolic");
    badge.set_halign(gtk::Align::Start);
    badge.set_valign(gtk::Align::Center);
    meta.append(&badge);
    let area = label("Game settings", "caption");
    area.add_css_class("dim-label");
    area.set_hexpand(true);
    area.set_xalign(1.0);
    area.set_valign(gtk::Align::Center);
    area.set_single_line_mode(true);
    meta.append(&area);
    card.append(&meta);

    card.append(&heading("Anti-Cheat Mod Conflict", "title-4", 2));

    let engines: Vec<&'static str> = hygiene
        .anti_cheat_engines
        .iter()
        .map(gsa_collect::collection::AntiCheatHint::label)
        .collect();
    let engine_text = if engines.is_empty() {
        "Anti-Cheat".to_owned()
    } else {
        engines.join(" / ")
    };

    let files: Vec<String> = hygiene
        .artifacts
        .iter()
        .filter_map(|a| gsa_collect::collection::mod_hygiene::safe_relative_label(&a.relative_path))
        .map(str::to_owned)
        .collect();
    let regular_files: Vec<String> = hygiene
        .artifacts
        .iter()
        .filter(|a| !a.is_directory)
        .filter_map(|a| gsa_collect::collection::mod_hygiene::safe_relative_label(&a.relative_path))
        .map(str::to_owned)
        .collect();

    card.append(&label(
        &format!(
            "{engine_text} detected alongside leftover mod, proxy DLL, or injector files next to the game executable. These files can trigger launch failures or integrity kicks."
        ),
        "gsa-mod-lead",
    ));

    if let Some(chips) = build_mod_file_chips(&files) {
        card.append(&chips);
    }

    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    footer.set_margin_top(4);
    narrow_bp.add_setter(
        &footer,
        "orientation",
        Some(&gtk::Orientation::Vertical.to_value()),
    );
    let mut has_footer = false;

    if is_live && let Some(remediate_cb) = on_remediate {
        has_footer = true;
        let guide_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
        guide_box.set_margin_top(2);

        guide_box.append(&build_mod_option_box(
            "Quarantine",
            true,
            "Moves detected files and mod folders out of the game directory into .gsa-quarantine/ with SHA-256 verification. Best for anti-cheat because nothing stays in scanned folders.",
        ));
        guide_box.append(&build_mod_option_box(
            "Disable in place",
            false,
            "Renames regular files to *.disabled in the same folder so Wine/Proton will not load them. Leaves mod folders untouched, and some anti-cheat scanners still inspect extra files.",
        ));
        guide_box.append(&label(
            "Neither option deletes files — restore them anytime with Restore mods.",
            "gsa-mod-footnote",
        ));
        card.append(&guide_box);

        let actions_row = gtk::FlowBox::builder()
            .halign(gtk::Align::Start)
            .hexpand(true)
            .focusable(false)
            .selection_mode(gtk::SelectionMode::None)
            .min_children_per_line(1)
            .max_children_per_line(2)
            .column_spacing(8)
            .row_spacing(6)
            .build();

        let quarantine_btn = gtk::Button::with_label("Quarantine (Recommended)…");
        quarantine_btn.add_css_class("suggested-action");
        quarantine_btn.set_halign(gtk::Align::Start);
        quarantine_btn.set_widget_name("gsa-mod-quarantine-btn");
        quarantine_btn.set_tooltip_text(Some(
            "Recommended for anti-cheat: moves detected files and folders into .gsa-quarantine/ with SHA-256 verification. Fully reversible.",
        ));

        let disable_btn = gtk::Button::with_label("Disable in place…");
        disable_btn.set_halign(gtk::Align::Start);
        disable_btn.set_widget_name("gsa-mod-disable-btn");
        disable_btn.set_sensitive(!regular_files.is_empty());
        disable_btn.set_tooltip_text(Some(if regular_files.is_empty() {
            "Only mod folders were detected; Disable only renames individual files. Use Quarantine instead."
        } else {
            "Renames detected regular files in place with a .disabled suffix so the game will not load them. Leaves files in the game folder and skips mod folders. Reversible."
        }));

        let q_weak = quarantine_btn.downgrade();
        let d_weak = disable_btn.downgrade();
        for (btn, action, files_arg, verb, noun, desc, appearance) in [
            (
                &quarantine_btn,
                RemediationAction::Quarantine,
                files.clone(),
                "Quarantine",
                "Quarantine detected mod/proxy files?",
                "Recommended for anti-cheat. Moves the detected files and folders out of the game directory into .gsa-quarantine/ with a SHA-256 manifest so they can be verified and restored later. Nothing is deleted.",
                adw::ResponseAppearance::Suggested,
            ),
            (
                &disable_btn,
                RemediationAction::Disable,
                regular_files,
                "Disable",
                "Disable detected mod/proxy files in place?",
                "Renames the detected regular files in place with a .disabled suffix so the game no longer loads them. Files stay in the game folder and mod folders are skipped — use Quarantine if anti-cheat still flags leftover files. Nothing is deleted.",
                adw::ResponseAppearance::Default,
            ),
        ] {
            let cb = remediate_cb.clone();
            let reassess_cb = on_reassess.clone();
            let q_loop = q_weak.clone();
            let d_loop = d_weak.clone();
            btn.connect_clicked(move |button| {
                let host = button.clone();
                let list_preview = if files_arg.is_empty() {
                    "Detected artifacts".to_owned()
                } else {
                    files_arg.join("\n")
                };
                let prompt = adw::AlertDialog::builder()
                    .heading(noun)
                    .body(format!("{desc}\n\n{list_preview}"))
                    .build();
                prompt.add_responses(&[("cancel", "Cancel"), ("confirm", verb)]);
                prompt.set_default_response(Some("cancel"));
                prompt.set_close_response("cancel");
                prompt.set_response_appearance("confirm", appearance);
                let cb_exec = cb.clone();
                let files_exec = files_arg.clone();
                let reassess_exec = reassess_cb.clone();
                let q_w = q_loop.clone();
                let d_w = d_loop.clone();
                prompt.connect_response(Some("confirm"), move |_, _| {
                    let d_was_sensitive = d_w.upgrade().is_some_and(|d| d.is_sensitive());
                    if let Some(q) = q_w.upgrade() {
                        q.set_sensitive(false);
                    }
                    if let Some(d) = d_w.upgrade() {
                        d.set_sensitive(false);
                    }
                    let host_w = host.downgrade();
                    let q_done = q_w.clone();
                    let d_done = d_w.clone();
                    let reassess_done = reassess_exec.clone();
                    cb_exec(
                        action,
                        files_exec.clone(),
                        Box::new(move |res| {
                            if let Some(q) = q_done.upgrade() {
                                q.set_sensitive(true);
                            }
                            if let Some(d) = d_done.upgrade() {
                                d.set_sensitive(d_was_sensitive);
                            }
                            let Some(host) = host_w.upgrade() else {
                                return;
                            };
                            match res {
                                Ok(outcome) => {
                                    let count = outcome.processed.len();
                                    let skipped = outcome.skipped.len();
                                    let msg = if skipped > 0 {
                                        format!("{verb}d {count} file(s); {skipped} skipped.")
                                    } else {
                                        format!("{verb}d {count} file(s).")
                                    };
                                    show_toast(&host, &msg);
                                    if let Some(reassess) = &reassess_done {
                                        reassess();
                                    }
                                }
                                Err(err) => {
                                    show_toast(&host, &format!("Remediation failed: {err}"));
                                }
                            }
                        }),
                    );
                });
                prompt.present(Some(button));
            });
        }

        super::flow_item(&actions_row, &quarantine_btn);
        super::flow_item(&actions_row, &disable_btn);
        footer.append(&actions_row);
    }

    if let Some(setting) = setting {
        has_footer = true;
        let right_actions = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        right_actions.set_halign(gtk::Align::End);
        right_actions.set_valign(gtk::Align::Center);
        if is_live {
            let rule_key = rule_key_for_setting(setting);
            let ignore_btn = gtk::Button::with_label("Ignore");
            ignore_btn.set_widget_name("gsa-mod-hygiene-ignore");
            ignore_btn.add_css_class("flat");
            ignore_btn.add_css_class("gsa-action-btn");
            ignore_btn.add_css_class("dim-label");
            ignore_btn.set_tooltip_text(Some(
                "Hide this anti-cheat warning for this game (restorable from Ignored below)",
            ));
            let rules_rc = ignored_rules.clone();
            let on_changed = on_ignored_changed;
            let game_key_owned = game_key.to_owned();
            let headline = "Anti-Cheat Mod Conflict".to_owned();
            let perform_ignore: Rc<dyn Fn(&gtk::Widget)> = Rc::new(move |anchor: &gtk::Widget| {
                let changed = rules_rc
                    .borrow_mut()
                    .ignore_game(&game_key_owned, &rule_key);
                if changed {
                    let overlay_w = super::super::toast_overlay_for(anchor).map(|o| o.downgrade());
                    if let Some(cb) = &on_changed {
                        cb();
                    }
                    if let Some(overlay) = overlay_w.and_then(|w| w.upgrade()) {
                        let rules_undo = rules_rc.clone();
                        let on_undo = on_changed.clone();
                        let key_undo = game_key_owned.clone();
                        let r_undo = rule_key.clone();
                        show_undo_toast(
                            overlay.upcast_ref::<gtk::Widget>(),
                            &format!("Ignored {headline}"),
                            move || {
                                {
                                    let mut rules = rules_undo.borrow_mut();
                                    if let Some(set) = rules.per_game.get_mut(&key_undo) {
                                        set.remove(&r_undo);
                                        if set.is_empty() {
                                            rules.per_game.remove(&key_undo);
                                        }
                                    }
                                }
                                if let Some(cb) = &on_undo {
                                    cb();
                                }
                            },
                        );
                    }
                }
            });
            ignore_btn.connect_clicked(move |btn| {
                let prompt = adw::AlertDialog::builder()
                    .heading("Ignore high-priority warning?")
                    .body("Anti-Cheat Mod Conflict is flagged as high priority because leftover mod or proxy DLLs can cause launch failures or anti-cheat integrity kicks. You can restore it anytime under Ignored.")
                    .build();
                prompt.add_responses(&[("cancel", "Keep visible"), ("ignore", "Ignore anyway")]);
                prompt.set_default_response(Some("cancel"));
                prompt.set_close_response("cancel");
                prompt.set_response_appearance("ignore", adw::ResponseAppearance::Destructive);
                let do_ignore = perform_ignore.clone();
                let btn_w = btn.downgrade();
                prompt.connect_response(Some("ignore"), move |_, _| {
                    if let Some(b) = btn_w.upgrade() {
                        do_ignore(b.upcast_ref::<gtk::Widget>());
                    }
                });
                prompt.present(Some(btn));
            });
            right_actions.append(&ignore_btn);
        }

        let details_btn = gtk::Button::with_label("Details");
        details_btn.set_widget_name("gsa-mod-hygiene-details");
        details_btn.add_css_class("flat");
        details_btn.add_css_class("gsa-action-btn");
        details_btn.set_tooltip_text(Some(
            "Inspect all detected files, evidence, and CLI remediation commands",
        ));
        let open_cb = open.clone();
        let setting_c = setting.clone();
        details_btn.connect_clicked(move |_| {
            open_cb(DetailContent::Setting {
                setting: Box::new(setting_c.clone()),
                preview: false,
            });
        });
        right_actions.append(&details_btn);
        footer.append(&right_actions);
    }

    if has_footer {
        card.append(&footer);
    }

    card
}

fn build_mod_restore_card(
    inventory: &RemediationInventory,
    is_live: bool,
    on_remediate: Option<RemediateAction>,
    on_reassess: Option<Rc<dyn Fn()>>,
) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    card.add_css_class("gsa-status-strip");
    card.add_css_class("gsa-mod-card");
    card.set_widget_name("gsa-mod-restore-card");

    let total = inventory.quarantined_files.len() + inventory.disabled_files.len();
    let head_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = label("Quarantined & Disabled Mods", "heading");
    title.set_hexpand(true);
    head_row.append(&title);
    let badge = label(&format!("{total} restorable"), "gsa-scope-pill");
    badge.add_css_class("gsa-neutral");
    badge.set_wrap(false);
    badge.set_valign(gtk::Align::Center);
    head_row.append(&badge);
    card.append(&head_row);

    card.append(&label(
        "Previously quarantined (.gsa-quarantine/) or disabled (.disabled) mod files exist in this game folder. Restore them to return them to their original locations.",
        "gsa-mod-lead",
    ));

    let mut preview_items = Vec::new();
    for rel in &inventory.quarantined_files {
        preview_items.push(format!("{rel} (quarantined)"));
    }
    for rel in &inventory.disabled_files {
        preview_items.push(rel.clone());
    }
    if let Some(chips) = build_mod_file_chips(&preview_items) {
        card.append(&chips);
    }

    if is_live && let Some(remediate_cb) = on_remediate {
        let restore_btn = gtk::Button::with_label("Restore mods…");
        restore_btn.set_halign(gtk::Align::Start);
        restore_btn.set_widget_name("gsa-mod-restore-btn");
        restore_btn.set_margin_top(2);

        let all_files = preview_items;
        let btn_weak = restore_btn.downgrade();
        restore_btn.connect_clicked(move |button| {
            let host = button.clone();
            let list_preview = all_files.join("\n");
            let prompt = adw::AlertDialog::builder()
                .heading("Restore quarantined or disabled mods?")
                .body(format!(
                    "Moves quarantined files back from .gsa-quarantine/ (after SHA-256 verification) and renames .disabled files back to their original names. Existing destination files are never overwritten.\n\n{list_preview}"
                ))
                .build();
            prompt.add_responses(&[("cancel", "Cancel"), ("confirm", "Restore")]);
            prompt.set_default_response(Some("cancel"));
            prompt.set_close_response("cancel");
            let cb_exec = remediate_cb.clone();
            let reassess_exec = on_reassess.clone();
            let btn_w = btn_weak.clone();
            prompt.connect_response(Some("confirm"), move |_, _| {
                if let Some(b) = btn_w.upgrade() {
                    b.set_sensitive(false);
                }
                let host_w = host.downgrade();
                let btn_done = btn_w.clone();
                let reassess_done = reassess_exec.clone();
                cb_exec(
                    RemediationAction::Restore,
                    Vec::new(),
                    Box::new(move |res| {
                        if let Some(b) = btn_done.upgrade() {
                            b.set_sensitive(true);
                        }
                        let Some(host) = host_w.upgrade() else {
                            return;
                        };
                        match res {
                            Ok(outcome) => {
                                let count = outcome.processed.len();
                                let skipped = outcome.skipped.len();
                                let msg = if skipped > 0 {
                                    format!("Restored {count} file(s); {skipped} skipped.")
                                } else {
                                    format!("Restored {count} file(s).")
                                };
                                show_toast(&host, &msg);
                                if let Some(reassess) = &reassess_done {
                                    reassess();
                                }
                            }
                            Err(err) => {
                                show_toast(&host, &format!("Restore failed: {err}"));
                            }
                        }
                    }),
                );
            });
            prompt.present(Some(button));
        });
        card.append(&restore_btn);
    }

    card
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::tests::{all_labels, descendants, on_gtk_thread};

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn status_strip_hydration_counts_and_renders_custom_env() {
        on_gtk_thread(|| {
            let tmp = tempfile::tempdir().unwrap();
            let store =
                gsa_launch::launch_profile::GsaProfileStore::with_root(tmp.path().join("launch"));
            let game_key = "steam-native-888-custom-strip";
            let mut profile = gsa_launch::launch_profile::GsaLaunchProfile::new_empty();
            profile
                .set_custom_env("WINEDLLOVERRIDES", "dxgi=n,b")
                .unwrap();
            store.save_game(game_key, &profile).unwrap();
            let effective = store.load_effective(Some(game_key)).unwrap();

            let active_pill = gtk::Label::new(None);
            active_pill.set_visible(false);
            let summary_lbl = gtk::Label::new(None);
            let details_slot = gtk::Box::new(gtk::Orientation::Vertical, 4);
            let ctrl_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let strip = gtk::Box::new(gtk::Orientation::Vertical, 6);
            strip.append(&active_pill);
            strip.append(&summary_lbl);
            strip.append(&details_slot);
            strip.append(&ctrl_row);

            hydrate_gsa_status_strip(
                StatusStripHydration::Active {
                    strip: strip.downgrade(),
                    active_pill: active_pill.downgrade(),
                    summary_lbl: summary_lbl.downgrade(),
                    details_slot: details_slot.downgrade(),
                    ctrl_row: Some(ctrl_row.downgrade()),
                    game_title: "Custom Env Game".into(),
                    game_key: game_key.into(),
                    launcher_target: None,
                    on_reassess: None,
                },
                Some(profile.clone()),
                0,
                Some(effective),
                None,
                None,
                None,
            );

            assert_eq!(active_pill.label().as_str(), "1 active");
            assert!(active_pill.is_visible());
            let exp = descendants(&details_slot)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-active-overrides-expander")
                .and_then(|w| w.downcast::<gtk::Expander>().ok())
                .expect("Applied launch options expander");
            assert_eq!(exp.label().as_deref(), Some("Applied launch options (1)"));
            let labels = all_labels(&exp.child().expect("expander child"));
            assert!(
                labels.iter().any(|l| l == "WINEDLLOVERRIDES=dxgi=n,b"),
                "{labels:?}"
            );

            let inactive_strip = gtk::Box::new(gtk::Orientation::Vertical, 6);
            let inactive_head = gtk::Label::new(Some("gsa-run not yet enabled in Steam"));
            let saved_pill = gtk::Label::new(None);
            saved_pill.set_visible(false);
            let inactive_msg = gtk::Label::new(None);
            inactive_strip.append(&inactive_head);
            inactive_strip.append(&saved_pill);
            inactive_strip.append(&inactive_msg);

            hydrate_gsa_status_strip(
                StatusStripHydration::Inactive {
                    strip: inactive_strip.downgrade(),
                    head_lbl: inactive_head.downgrade(),
                    saved_pill: saved_pill.downgrade(),
                    msg_lbl: inactive_msg.downgrade(),
                    default_head: "gsa-run not yet enabled in Steam".into(),
                    default_msg: "Enable gsa-run automatically in Steam.".into(),
                    launcher: "Steam".into(),
                    launcher_target_present: true,
                    display_cmd: "gsa-run %command%".into(),
                },
                Some(profile),
                0,
                None,
                None,
                None,
                None,
            );

            assert_eq!(saved_pill.label().as_str(), "1 saved waiting");
            assert!(saved_pill.is_visible());
            assert!(
                inactive_msg
                    .label()
                    .contains("1 saved GSA override for this game")
            );

            // Global defaults already saved in Global Profile while gsa-run is inactive.
            saved_pill.set_visible(false);
            hydrate_gsa_status_strip(
                StatusStripHydration::Inactive {
                    strip: inactive_strip.downgrade(),
                    head_lbl: inactive_head.downgrade(),
                    saved_pill: saved_pill.downgrade(),
                    msg_lbl: inactive_msg.downgrade(),
                    default_head: "gsa-run not yet enabled in Steam".into(),
                    default_msg: "Enable gsa-run automatically in Steam.".into(),
                    launcher: "Steam".into(),
                    launcher_target_present: true,
                    display_cmd: "gsa-run %command%".into(),
                },
                None,
                3,
                None,
                None,
                None,
                None,
            );
            assert_eq!(saved_pill.label().as_str(), "3 global defaults ready");
            assert!(saved_pill.is_visible());
            assert!(
                inactive_msg
                    .label()
                    .contains("3 recommendations are already saved in your Global Profile")
            );

            // Lutris global gsa-run shadowed by empty per-game prefix_command: ''
            saved_pill.set_visible(false);
            hydrate_gsa_status_strip(
                StatusStripHydration::Inactive {
                    strip: inactive_strip.downgrade(),
                    head_lbl: inactive_head.downgrade(),
                    saved_pill: saved_pill.downgrade(),
                    msg_lbl: inactive_msg.downgrade(),
                    default_head: "gsa-run not yet enabled in Lutris".into(),
                    default_msg: "Enable gsa-run automatically in Lutris.".into(),
                    launcher: "Lutris".into(),
                    launcher_target_present: true,
                    display_cmd: "gsa-run".into(),
                },
                None,
                0,
                None,
                None,
                None,
                Some(LutrisGlobalShadow::EmptyGameOverride),
            );
            assert_eq!(
                inactive_head.label().as_str(),
                "gsa-run overridden by blank Lutris game config"
            );
            assert_eq!(saved_pill.label().as_str(), "Global shadowed");
            assert!(inactive_msg.label().contains("empty Command prefix"));

            // Re-hydrating back to clean inactive state resets head, pill, and default message.
            hydrate_gsa_status_strip(
                StatusStripHydration::Inactive {
                    strip: inactive_strip.downgrade(),
                    head_lbl: inactive_head.downgrade(),
                    saved_pill: saved_pill.downgrade(),
                    msg_lbl: inactive_msg.downgrade(),
                    default_head: "gsa-run not yet enabled in Lutris".into(),
                    default_msg: "Enable gsa-run automatically in Lutris.".into(),
                    launcher: "Lutris".into(),
                    launcher_target_present: true,
                    display_cmd: "gsa-run".into(),
                },
                None,
                0,
                None,
                None,
                None,
                None,
            );
            assert_eq!(
                inactive_head.label().as_str(),
                "gsa-run not yet enabled in Lutris"
            );
            assert!(!saved_pill.is_visible());
            assert_eq!(
                inactive_msg.label().as_str(),
                "Enable gsa-run automatically in Lutris."
            );

            // Inline manual copy box renders selectable command and Copy button.
            let copy_box = build_inline_gsa_copy_box(
                "~/.local/bin/gsa-run %command%",
                "/home/test/.local/bin/gsa-run %command%".into(),
                "Steam Launch Options",
            );
            assert_eq!(copy_box.widget_name(), "gsa-status-copy-box");
            let cmd_lbl = descendants(&copy_box)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-status-setup-command")
                .and_then(|w| w.downcast::<gtk::Label>().ok())
                .expect("gsa-status-setup-command label");
            assert_eq!(cmd_lbl.label().as_str(), "~/.local/bin/gsa-run %command%");
            assert!(cmd_lbl.is_selectable());
            let copy_btn = descendants(&copy_box)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-status-copy-setup")
                .and_then(|w| w.downcast::<gtk::Button>().ok())
                .expect("gsa-status-copy-setup button");
            assert_eq!(copy_btn.label().as_deref(), Some("Copy"));

            // Blocked report while target game is running must not claim gsa-run is not enabled.
            let mut blocked_report =
                gsa_advice::test_fixtures::advice_report_fixture(2406770, false);
            blocked_report.game.key = "steam-native-2406770-0123456789ab".into();
            blocked_report.game.instance = "steam-native".into();
            blocked_report.game.title = "Bodycam".into();
            blocked_report.integration.id = "steam-native".into();
            blocked_report.status = gsa_core::model::AnalysisStatus::Blocked;
            blocked_report.guard.state = gsa_collect::guard::GuardState::Blocked;
            blocked_report.guard.reason = Some(gsa_collect::guard::GuardReason::TargetRunning);
            let blocked_view = ReportView::project(blocked_report, gsa_workspace::AttemptToken(99))
                .expect("project blocked report");
            let bp = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
                adw::BreakpointConditionLengthType::MaxWidth,
                600.0,
                adw::LengthUnit::Px,
            ));
            let (blocked_strip, blocked_hydration, blocked_cmd_lbl) = build_gsa_status_strip(
                &blocked_view,
                false,
                false,
                false,
                None,
                None,
                Rc::new(RefCell::new("gsa-run %command%".into())),
                None,
                &bp,
            );
            assert!(blocked_hydration.is_none());
            assert!(blocked_cmd_lbl.is_none());
            assert!(!blocked_strip.has_css_class("gsa-setup"));
            let blocked_labels = all_labels(&blocked_strip);
            assert!(
                blocked_labels
                    .iter()
                    .any(|l| l == "gsa-run status unavailable while game is running"),
                "{blocked_labels:?}"
            );
            assert!(
                !blocked_labels.iter().any(|l| l.contains("not yet enabled")),
                "{blocked_labels:?}"
            );
        });
    }
}
