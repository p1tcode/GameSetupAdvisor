//! Responsive split two-pane master-detail Advice workspace and Gamescope/Tweaks tab hosts.
use super::{
    OpenDetail, RecheckAction, RemediateAction, priority_badge, priority_style, value_comparison,
};
use crate::desktop::{
    apply_profile_dialog::{self, ProfileChangeSet, StagedReviewContext},
    clear,
    detail_view::DetailContent,
    expander, heading, label, show_toast,
    tweaks_view::{
        AdviceOverlay, TweaksContext, TweaksView, discovered_gpus_from_report,
        relevance_from_report,
    },
};
use adw::prelude::*;
use gsa_collect::launcher_setup::{
    LauncherWriteScope, disable_gsa_run, has_launcher_backup, restore_launcher_backup,
};
use gsa_launch::launch_profile::{
    ApplyOperation, display_compact_command, display_compact_path, resolve_gsa_run_command,
};
use gsa_launch::tweak_catalog::{self, StagedProfileDraft};
use gsa_workspace::*;
use gtk::accessible::Property;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};

#[derive(Clone)]
struct InspectorItem {
    setting: SettingView,
    scope: Option<ProfileScopeAdvice>,
    profile_item: Option<ProfileItem>,
    can_recheck: bool,
    token: AttemptToken,
}

#[derive(Clone)]
struct InspectorApplyCtx {
    launcher: String,
    game_title: String,
    game_key: String,
    lookup: Option<gsa_launch::launch_profile::GsaLookupEntry>,
    launcher_target: Option<gsa_collect::launcher_setup::LauncherTarget>,
    wrapper_active: bool,
    setup_label: Option<String>,
    setup_command: Option<String>,
    setup_note: Option<String>,
    editable_native: bool,
    tweaks: TweaksView,
    on_reassess: Option<Rc<dyn Fn()>>,
}

pub(super) struct WorkspaceAdvice {
    pub root: gtk::Box,
    pub tweaks_tab_body: gtk::Box,
    pub gamescope_tab_body: gtk::Box,
    pub pending_bar: gtk::Box,
    pub tweaks: TweaksView,
    selected: Rc<RefCell<Option<String>>>,
    lists: Vec<(gtk::ListBox, Vec<String>, Option<gtk::Expander>)>,
}

impl WorkspaceAdvice {
    pub(super) fn selected_id(&self) -> Option<String> {
        self.selected.borrow().clone()
    }

    pub(super) fn select_id(&self, id: &str) -> bool {
        for (list, ids, exp) in &self.lists {
            if let Some(index) = ids.iter().position(|item| item == id) {
                if let Some(exp) = exp {
                    exp.set_expanded(true);
                }
                if let Some(row) = list.row_at_index(index as i32) {
                    list.select_row(Some(&row));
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
    lookup: Option<gsa_launch::launch_profile::GsaLookupEntry>,
    launcher_target: Option<gsa_collect::launcher_setup::LauncherTarget>,
    quick_apply_modes: super::QuickApplyModes,
    discovered_titles: BTreeMap<String, String>,
    on_remediate: Option<RemediateAction>,
    remediation_inventory: Option<gsa_collect::remediation::RemediationInventory>,
    online: &Rc<crate::desktop::online_panel::OnlineController>,
) -> WorkspaceAdvice {
    let left_content = gtk::Box::new(gtk::Orientation::Vertical, 14);
    left_content.set_margin_top(16);
    left_content.set_margin_bottom(20);
    left_content.set_margin_start(16);
    left_content.set_margin_end(16);

    let left_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .hexpand(false)
        .width_request(380)
        .child(&left_content)
        .build();
    left_scroll.add_css_class("gsa-master-pane");

    let details_content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    details_content.set_margin_top(16);
    details_content.set_margin_bottom(24);
    details_content.set_margin_start(20);
    details_content.set_margin_end(20);

    let selected_advice_card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    selected_advice_card.add_css_class("gsa-selected-advice-card");
    selected_advice_card.set_widget_name("gsa-selected-advice-card");
    details_content.append(&selected_advice_card);

    let right_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .hexpand(true)
        .child(&details_content)
        .build();
    right_scroll.add_css_class("gsa-detail-pane");
    right_scroll.add_css_class("gsa-right-pane-shell");

    let paned = gtk::Paned::builder()
        .orientation(gtk::Orientation::Horizontal)
        .start_child(&left_scroll)
        .end_child(&right_scroll)
        .position(380)
        .resize_start_child(false)
        .shrink_start_child(false)
        .resize_end_child(true)
        .shrink_end_child(true)
        .hexpand(true)
        .vexpand(true)
        .build();
    paned.set_widget_name("gsa-advice-paned");

    let bin = adw::BreakpointBin::builder()
        .width_request(300)
        .height_request(120)
        .hexpand(true)
        .vexpand(true)
        .child(&paned)
        .build();
    let compact = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        820.0,
        adw::LengthUnit::Sp,
    ));
    compact.add_setter(&right_scroll, "visible", Some(&false.to_value()));
    compact.add_setter(&paned, "shrink-start-child", Some(&true.to_value()));
    compact.add_setter(&left_scroll, "hexpand", Some(&true.to_value()));
    compact.add_setter(&left_scroll, "width-request", Some(&(-1i32).to_value()));
    let wide_right = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MinWidth,
        1020.0,
        adw::LengthUnit::Sp,
    ));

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

    let setup_cmd_fallback = view
        .suggested_launch
        .as_ref()
        .and_then(|l| l.gsa_setup_command.clone())
        .unwrap_or_else(|| {
            let base = resolve_gsa_run_command();
            if view.installation.launcher == "Steam" {
                format!("{base} %command%")
            } else {
                base
            }
        });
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
        lookup.clone(),
        launcher_target.clone(),
        editable_native,
        wrapper_active,
        setup_label.clone(),
        setup_cmd_fallback.clone(),
        setup_note.clone(),
    );

    let open_for_tweaks = open.clone();
    let reassess_for_tweaks = on_reassess.clone();
    type QuickRefreshSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
    let refresh_quick_slot: QuickRefreshSlot = Rc::new(RefCell::new(None));
    let refresh_quick_on_save = refresh_quick_slot.clone();
    let tweaks = TweaksView::new(
        None,
        tweaks_ctx,
        move |content| open_for_tweaks(content),
        move |outcome| {
            if let Some(cb) = refresh_quick_on_save.borrow().as_ref() {
                cb();
            }
            if (wrapper_active || outcome.launcher.is_some())
                && let Some(cb) = &reassess_for_tweaks
            {
                cb();
            }
        },
    );

    // 1. Compact gsa-run Status Strip (always first when live)
    if is_live {
        left_content.append(&build_gsa_status_strip(
            view,
            wrapper_active,
            is_flatpak,
            is_manual,
            lookup.clone(),
            launcher_target.clone(),
            on_reassess.clone(),
        ));
    }

    // 2. Anti-Cheat alerts & mod remediation FIRST
    let restorable_inventory = remediation_inventory
        .filter(|inv| !inv.quarantined_files.is_empty() || !inv.disabled_files.is_empty());
    let has_restorable_mods = restorable_inventory.is_some();

    if let Some(hygiene) = view.mod_hygiene() {
        left_content.append(&build_mod_hygiene_card(
            hygiene,
            is_live,
            on_remediate.clone(),
            on_reassess.clone(),
        ));
    }

    if let Some(inv) = &restorable_inventory {
        left_content.append(&build_mod_restore_card(
            inv,
            is_live,
            on_remediate,
            on_reassess.clone(),
        ));
    }

    // 3. Recommended Changes & Findings FIRST (ahead of secondary utility cards)
    let finalizable = view.finalizable();
    let recommended: Vec<SettingView> = if finalizable {
        view.settings
            .iter()
            .filter(|s| s.state != FindingState::Keep && s.reviewed_change().is_some())
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    let overlaps: Vec<SettingView> = if finalizable {
        view.settings
            .iter()
            .filter(|s| s.state == FindingState::Overlap)
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    let keeps: Vec<SettingView> = if finalizable {
        view.settings
            .iter()
            .filter(|s| s.state == FindingState::Keep && s.reviewed_change().is_some())
            .cloned()
            .collect()
    } else {
        Vec::new()
    };

    let selected = Rc::new(RefCell::new(None));
    let updating = Rc::new(Cell::new(false));
    let mut lists: Vec<(gtk::ListBox, Vec<String>, Option<gtk::Expander>)> = Vec::new();
    let mut list_data: Vec<(gtk::ListBox, Vec<InspectorItem>)> = Vec::new();
    let to_item = |setting: &SettingView| InspectorItem {
        setting: setting.clone(),
        scope: matching_profile_scope(view, setting),
        profile_item: matching_profile_item(view, setting),
        can_recheck: setting.state != FindingState::Keep && view.can_recheck(&setting.detail.id),
        token: view.token,
    };

    if !recommended.is_empty() {
        let header_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let header = heading(
            &format!("RECOMMENDED CHANGES ({})", recommended.len()),
            "caption-heading",
            3,
        );
        header.add_css_class("gsa-section-accent");
        header.set_hexpand(true);
        header.set_valign(gtk::Align::Center);
        header_row.append(&header);

        if editable_native
            && let Some(launch) = &view.suggested_launch
            && !launch.profile_items.is_empty()
        {
            let stage_all_btn = gtk::Button::with_label("Stage all");
            stage_all_btn.set_widget_name("gsa-stage-all-recommended");
            stage_all_btn.add_css_class("flat");
            stage_all_btn.add_css_class("gsa-action-btn");
            stage_all_btn.set_tooltip_text(Some(
                "Stage all recommended GSA profile tweaks and switch to the Tweaks tab",
            ));
            let tw_stage = tweaks.clone();
            let items_stage = launch.profile_items.clone();
            let switch_tw = on_switch_tab.clone();
            stage_all_btn.connect_clicked(move |btn| {
                let count = tw_stage.stage_recommended(&items_stage);
                switch_tw("tweaks");
                if count > 0 {
                    show_toast(
                        btn,
                        &format!("Staged {count} recommended tweaks — click Apply below"),
                    );
                } else {
                    show_toast(
                        btn,
                        "All recommended tweaks are already active in your profile",
                    );
                }
            });
            header_row.append(&stage_all_btn);
        }
        left_content.append(&header_row);

        let rec_list = checklist_box();
        let mut items = Vec::with_capacity(recommended.len());
        for setting in &recommended {
            let item = to_item(setting);
            rec_list.append(&check_row(&item));
            items.push(item);
        }
        left_content.append(&rec_list);
        let ids = recommended.iter().map(|s| s.detail.id.clone()).collect();
        lists.push((rec_list.clone(), ids, None));
        list_data.push((rec_list, items));
    }

    if !overlaps.is_empty() {
        let header = heading("Overlapping settings", "title-4", 3);
        header.add_css_class("gsa-section-warning");
        left_content.append(&header);

        let overlap_list = checklist_box();
        let mut items = Vec::with_capacity(overlaps.len());
        for setting in &overlaps {
            let item = to_item(setting);
            overlap_list.append(&check_row(&item));
            items.push(item);
        }
        left_content.append(&overlap_list);
        let ids = overlaps.iter().map(|s| s.detail.id.clone()).collect();
        lists.push((overlap_list.clone(), ids, None));
        list_data.push((overlap_list, items));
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
        let keep_body = gtk::Box::new(gtk::Orientation::Vertical, 6);
        keep_body.set_margin_top(8);
        keep_body.append(&keep_list);
        keep_exp.set_child(Some(&keep_body));
        left_content.append(&keep_exp);
        let ids = keeps.iter().map(|s| s.detail.id.clone()).collect();
        lists.push((keep_list.clone(), ids, Some(keep_exp)));
        list_data.push((keep_list, items));
    }

    // 4. Secondary action & utility cards (Quick Apply, Gamescope Quick Card, Community/Online)
    let has_actionable = view.finalizable()
        && view.settings.iter().any(|s| {
            s.state == FindingState::Overlap
                || (s.state != FindingState::Keep && s.reviewed_change().is_some())
        });
    if let Some(launch) = &view.suggested_launch
        && (has_actionable || !wrapper_active)
    {
        left_content.append(&quick_apply_card(
            launch,
            view.installation.launcher,
            &view.installation.title,
            &view.installation.key,
            lookup.clone(),
            launcher_target.clone(),
            on_reassess.clone(),
            Some(quick_apply_modes),
            discovered_titles,
        ));
    }

    if editable_native {
        let (quick_card, refresh_quick) = build_gamescope_quick_card(
            view.installation.key.clone(),
            view.installation.title.clone(),
            view.installation.launcher.to_owned(),
            wrapper_active,
            lookup.clone(),
            launcher_target.clone(),
            tweaks.clone(),
            on_switch_tab.clone(),
            on_reassess.clone(),
        );
        left_content.append(&quick_card);
        refresh_quick_slot.replace(Some(refresh_quick));
    }

    left_content.append(&crate::desktop::online_panel::build_panel(
        online,
        &view.installation.key,
        view.installation.steam_app_id(),
        &view.links,
        &view.local_protonfixes,
        is_live,
    ));

    let empty_summary = if !finalizable {
        (
            "Recommendations unavailable".to_owned(),
            "Retry to check which changes apply. Diagnostics & Evidence holds the details of this attempt."
                .to_owned(),
        )
    } else if recommended.is_empty() && overlaps.is_empty() && !keeps.is_empty() {
        let title = if keeps.len() == 1 {
            "Already good · 1 setting".to_owned()
        } else {
            format!("Already good · {} settings", keeps.len())
        };
        (
            title,
            "These saved settings already match the guidance for this game. Select any item under Already good to inspect why it is kept.".to_owned(),
        )
    } else {
        let (title, detail) = view.unmatched_advice();
        (title.to_owned(), detail.to_owned())
    };

    // Build Tab 2 ("Tweaks") and Tab 3 ("Gamescope") bodies cleanly
    let tweaks_tab_body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    tweaks_tab_body.set_margin_top(16);
    tweaks_tab_body.set_margin_bottom(24);
    tweaks_tab_body.set_margin_start(20);
    tweaks_tab_body.set_margin_end(20);

    let gamescope_tab_body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    gamescope_tab_body.set_margin_top(16);
    gamescope_tab_body.set_margin_bottom(24);
    gamescope_tab_body.set_margin_start(20);
    gamescope_tab_body.set_margin_end(20);

    if editable_native {
        tweaks_tab_body.append(&tweaks.root);
        gamescope_tab_body.append(&tweaks.gamescope_root);

        // Narrow-viewport direct tab switch buttons (hidden on wide screens; switches real ViewStack tabs at <= 820sp)
        let compact_tweaks_btn = gtk::Button::with_label("Browse Tweaks…");
        compact_tweaks_btn.set_widget_name("gsa-narrow-open-tweaks");
        compact_tweaks_btn.set_visible(false);
        compact.add_setter(&compact_tweaks_btn, "visible", Some(&true.to_value()));
        let sw_t = on_switch_tab.clone();
        compact_tweaks_btn.connect_clicked(move |_| sw_t("tweaks"));
        left_content.append(&compact_tweaks_btn);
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

    {
        let tw = tweaks.clone();
        let wide_ref = wide_right.clone();
        let bin_w = bin.downgrade();
        bin.connect_current_breakpoint_notify(move |b| {
            let is_wide = b.current_breakpoint().as_ref() == Some(&wide_ref);
            let tw_idle = tw.clone();
            let b_check = bin_w.clone();
            gtk::glib::idle_add_local_once(move || {
                if b_check.upgrade().is_some_and(|w| w.is_mapped()) {
                    tw_idle.set_two_columns(is_wide);
                }
            });
        });
    }

    // Non-profile collected settings (game configs, redacted private paths, GPU inventory)
    let external_only: Vec<&SettingView> = view
        .settings
        .iter()
        .filter(|s| {
            s.control
                .as_ref()
                .is_none_or(|c| tweak_catalog::find_spec(c.name).is_none())
        })
        .collect();
    if !external_only.is_empty() {
        let ext_exp = expander(&format!(
            "Other collected settings ({})",
            external_only.len()
        ));
        ext_exp.set_widget_name("gsa-collected-external-settings");
        let ext_list = checklist_box();
        let mut ext_rows: Vec<SettingView> = Vec::with_capacity(external_only.len());
        for s in external_only {
            let row_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
            row_box.set_margin_top(6);
            row_box.set_margin_bottom(6);
            row_box.set_margin_start(10);
            row_box.set_margin_end(10);
            row_box.append(&label(s.headline(false), "body"));
            let sub = if s.current.is_empty() {
                s.state.label().to_owned()
            } else {
                format!("{} · {}", s.state.label(), s.current)
            };
            row_box.append(&label(&sub, "metadata"));
            let lrow = gtk::ListBoxRow::builder().child(&row_box).build();
            ext_list.append(&lrow);
            ext_rows.push(s.clone());
        }
        let open_ext = open.clone();
        ext_list.connect_row_activated(move |_, row| {
            let idx = row.index();
            if idx >= 0
                && let Some(s) = ext_rows.get(idx as usize)
            {
                open_ext(DetailContent::Setting {
                    setting: Box::new(s.clone()),
                    preview: false,
                });
            }
        });
        let ext_body = gtk::Box::new(gtk::Orientation::Vertical, 6);
        ext_body.set_margin_top(6);
        ext_body.append(&ext_list);
        ext_exp.set_child(Some(&ext_body));
        left_content.append(&ext_exp);
    }

    let left_is_empty = !is_live
        && view.mod_hygiene().is_none()
        && !has_restorable_mods
        && view.suggested_launch.is_none()
        && recommended.is_empty()
        && overlaps.is_empty()
        && keeps.is_empty();
    if left_is_empty {
        // Avoid leaving an empty sidebar column on wide historical views; in narrow
        // mode the breakpoint shows `left_scroll` with `compact_empty`.
        left_scroll.set_visible(false);
        compact.add_setter(&left_scroll, "visible", Some(&true.to_value()));
    }

    if recommended.is_empty() && overlaps.is_empty() {
        let compact_actions = if editable_native {
            let sw1 = on_switch_tab.clone();
            let sw2 = on_switch_tab.clone();
            Some((
                Rc::new(move |_: &gtk::Button| sw1("tweaks")) as Rc<dyn Fn(&gtk::Button)>,
                Rc::new(move |_: &gtk::Button| sw2("gamescope")) as Rc<dyn Fn(&gtk::Button)>,
            ))
        } else {
            None
        };
        let sw_diag = on_switch_tab.clone();
        let compact_empty = build_empty_card(
            &empty_summary.0,
            &empty_summary.1,
            Rc::new(move || sw_diag("diagnostics")),
            compact_actions,
        );
        compact_empty.set_visible(false);
        compact.add_setter(&compact_empty, "visible", Some(&true.to_value()));
        left_content.append(&compact_empty);
    }

    bin.add_breakpoint(compact);
    bin.add_breakpoint(wide_right);

    let inspector_ctx = Rc::new(InspectorApplyCtx {
        launcher: view.installation.launcher.to_owned(),
        game_title: view.installation.title.clone(),
        game_key: view.installation.key.clone(),
        lookup,
        launcher_target,
        wrapper_active,
        setup_label,
        setup_command: Some(setup_cmd_fallback),
        setup_note,
        editable_native,
        tweaks: tweaks.clone(),
        on_reassess,
    });

    let all_listboxes: Vec<gtk::ListBox> = list_data.iter().map(|(l, _)| l.clone()).collect();
    let recheck_action = recheck.as_ref().map(|(action, _)| action.clone());
    let weak_assess = recheck.as_ref().map(|(_, btn)| (*btn).downgrade());

    for (list, items) in &list_data {
        let siblings: Vec<gtk::glib::WeakRef<gtk::ListBox>> = all_listboxes
            .iter()
            .filter(|other| *other != list)
            .map(|other| other.downgrade())
            .collect();
        let items_sel = items.clone();
        let updating_sel = updating.clone();
        let selected_sel = selected.clone();
        let weak_advice_card = selected_advice_card.downgrade();
        let weak_right_scroll = right_scroll.downgrade();
        let recheck_sel = recheck_action.clone();
        let weak_assess_sel = weak_assess.clone();
        let apply_ctx_sel = inspector_ctx.clone();

        list.connect_selected_rows_changed(move |lb| {
            if updating_sel.get() {
                return;
            }
            let Some(row) = lb.selected_row() else {
                return;
            };
            let idx = row.index();
            if idx < 0 {
                return;
            }
            let Some(item) = items_sel.get(idx as usize) else {
                return;
            };
            updating_sel.set(true);
            for weak_other in &siblings {
                if let Some(other) = weak_other.upgrade() {
                    other.unselect_all();
                }
            }
            updating_sel.set(false);
            *selected_sel.borrow_mut() = Some(item.setting.detail.id.clone());
            if let Some(card_sel) = weak_advice_card.upgrade() {
                let assess_sel = weak_assess_sel
                    .as_ref()
                    .and_then(gtk::glib::WeakRef::upgrade);
                render_inspector(
                    &card_sel,
                    item,
                    recheck_sel.as_ref(),
                    assess_sel.as_ref(),
                    &apply_ctx_sel,
                );
            }
            if let Some(scroll) = weak_right_scroll.upgrade() {
                scroll.vadjustment().set_value(0.0);
            }
        });

        let items_act = items.clone();
        let weak_right_pane_act = right_scroll.downgrade();
        let open_act = open.clone();
        list.connect_row_activated(move |lb, row| {
            let idx = row.index();
            if idx < 0 {
                return;
            }
            let Some(item) = items_act.get(idx as usize) else {
                return;
            };
            lb.select_row(Some(row));
            if weak_right_pane_act
                .upgrade()
                .is_some_and(|pane| !pane.is_visible())
            {
                open_act(DetailContent::Setting {
                    setting: Box::new(item.setting.clone()),
                    preview: false,
                });
            }
        });
    }

    if !recommended.is_empty() || !overlaps.is_empty() {
        if let Some((first_list, _)) = list_data.first()
            && let Some(row) = first_list.row_at_index(0)
        {
            first_list.select_row(Some(&row));
        }
    } else {
        let wide_actions = if editable_native {
            let sw1 = on_switch_tab.clone();
            let sw2 = on_switch_tab.clone();
            Some((
                Rc::new(move || sw1("tweaks")) as Rc<dyn Fn()>,
                Rc::new(move || sw2("gamescope")) as Rc<dyn Fn()>,
            ))
        } else {
            None
        };
        let sw_diag = on_switch_tab;
        render_empty_right(
            &selected_advice_card,
            &empty_summary.0,
            &empty_summary.1,
            Rc::new(move || sw_diag("diagnostics")),
            wide_actions,
        );
    }

    let outer_root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    outer_root.set_hexpand(true);
    outer_root.set_vexpand(true);
    outer_root.append(&bin);

    let pending_bar = tweaks.pending_bar.clone();
    WorkspaceAdvice {
        root: outer_root,
        tweaks_tab_body,
        gamescope_tab_body,
        pending_bar,
        tweaks,
        selected,
        lists,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_tweaks_context(
    view: &ReportView,
    lookup: Option<gsa_launch::launch_profile::GsaLookupEntry>,
    launcher_target: Option<gsa_collect::launcher_setup::LauncherTarget>,
    editable_native: bool,
    wrapper_active: bool,
    setup_label: Option<String>,
    setup_command: String,
    setup_note: Option<String>,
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
    TweaksContext {
        is_global_page: false,
        initial_filter: crate::desktop::tweaks_view::CatalogFilter::RecommendedAndActive,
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

#[allow(clippy::too_many_arguments)]
fn build_gamescope_quick_card(
    game_key: String,
    game_title: String,
    launcher: String,
    wrapper_active: bool,
    lookup: Option<gsa_launch::launch_profile::GsaLookupEntry>,
    launcher_target: Option<gsa_collect::launcher_setup::LauncherTarget>,
    tweaks: TweaksView,
    on_switch_tab: Rc<dyn Fn(&'static str)>,
    on_reassess: Option<Rc<dyn Fn()>>,
) -> (gtk::Box, Rc<dyn Fn()>) {
    let card = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    card.add_css_class("gsa-status-strip");
    card.add_css_class("gsa-gamescope-quick-card");
    card.set_widget_name("gsa-gamescope-quick-card");

    let icon = gtk::Image::from_icon_name("video-display-symbolic");
    icon.set_pixel_size(18);
    icon.set_valign(gtk::Align::Center);
    icon.add_css_class("gsa-gamescope-quick-icon");
    card.append(&icon);

    let text_col = gtk::Box::new(gtk::Orientation::Vertical, 1);
    text_col.set_hexpand(true);
    text_col.set_valign(gtk::Align::Center);

    let title_lbl = gtk::Label::builder()
        .label("Gamescope")
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .width_chars(0)
        .build();
    title_lbl.add_css_class("heading");
    text_col.append(&title_lbl);

    let sub_lbl = gtk::Label::builder()
        .label("Off")
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .width_chars(0)
        .build();
    sub_lbl.add_css_class("metadata");
    text_col.append(&sub_lbl);
    card.append(&text_col);

    let config_btn = gtk::Button::with_label("Options");
    config_btn.add_css_class("flat");
    config_btn.add_css_class("gsa-action-btn");
    config_btn.set_valign(gtk::Align::Center);
    config_btn.set_widget_name("gsa-gamescope-quick-configure");
    config_btn.set_tooltip_text(Some("Open the Gamescope tab for this game"));
    config_btn.connect_clicked(move |_| {
        on_switch_tab("gamescope");
    });
    card.append(&config_btn);

    let sw = gtk::Switch::new();
    sw.set_valign(gtk::Align::Center);
    sw.set_widget_name("gsa-gamescope-quick-switch");
    sw.update_property(&[Property::Label("Enable Gamescope for this game")]);
    sw.set_tooltip_text(Some(
        "Quickly turn Gamescope ON or OFF for this game (inherits Global Gamescope defaults)",
    ));
    card.append(&sw);

    let suppress = Rc::new(Cell::new(false));
    let in_flight = Rc::new(Cell::new(false));
    let refresh: Rc<dyn Fn()> = {
        let game_key = game_key.clone();
        let card_w = card.downgrade();
        let sub_w = sub_lbl.downgrade();
        let sw_w = sw.downgrade();
        let sup = suppress.clone();
        Rc::new(move || {
            let (g_gs, p_gs) = gsa_launch::launch_profile::GsaProfileStore::from_environment()
                .ok()
                .map(|s| {
                    let g = s
                        .load_global()
                        .ok()
                        .flatten()
                        .and_then(|p| p.gamescope)
                        .unwrap_or_default();
                    let p = s
                        .load_game(&game_key)
                        .ok()
                        .flatten()
                        .and_then(|p| p.gamescope)
                        .unwrap_or_default();
                    (g, p)
                })
                .unwrap_or_default();
            let eff = g_gs.merge_with(&p_gs);
            let is_on = eff.enabled == Some(true);
            let has_global_defaults = !g_gs.is_empty();
            let has_custom = !p_gs.is_empty() && p_gs.enabled != Some(false);
            let sub_text = if is_on {
                if p_gs.enabled == Some(true) || has_custom {
                    "On · active for this game"
                } else {
                    "On · inherited from Global"
                }
            } else if p_gs.enabled == Some(false) && g_gs.enabled == Some(true) {
                "Off for this game (Global is on)"
            } else if has_global_defaults {
                "Off · turn on to use Global defaults"
            } else {
                "Off · click Options to configure"
            };
            if let Some(lbl) = sub_w.upgrade() {
                lbl.set_label(sub_text);
            }
            if let Some(c) = card_w.upgrade() {
                if is_on {
                    c.add_css_class("gsa-gamescope-quick-on");
                } else {
                    c.remove_css_class("gsa-gamescope-quick-on");
                }
            }
            if let Some(s) = sw_w.upgrade() {
                sup.set(true);
                s.set_active(is_on);
                s.set_state(is_on);
                sup.set(false);
            }
        })
    };

    refresh();

    {
        let sup = suppress;
        let in_flight_c = in_flight;
        let refresh_cb = refresh.clone();
        sw.connect_state_set(move |switch, active| {
            if sup.get() || in_flight_c.get() {
                return gtk::glib::Propagation::Proceed;
            }
            let Ok(store) = gsa_launch::launch_profile::GsaProfileStore::from_environment() else {
                show_toast(switch, "Could not open GSA profile directory");
                return gtk::glib::Propagation::Stop;
            };
            let g_enabled = store
                .load_global()
                .ok()
                .flatten()
                .and_then(|p| p.gamescope)
                .is_some_and(|g| g.enabled == Some(true));
            let mut next = store
                .load_game(&game_key)
                .ok()
                .flatten()
                .and_then(|p| p.gamescope)
                .unwrap_or_default();
            if active {
                next.enabled = if g_enabled { None } else { Some(true) };
            } else {
                next.enabled = if g_enabled { Some(false) } else { None };
            }
            let op = if next.is_empty() {
                ApplyOperation::ClearGamescope
            } else {
                ApplyOperation::SetGamescope(Box::new(next))
            };
            let review_ctx = StagedReviewContext {
                launcher: launcher.clone(),
                game_title: Some(game_title.clone()),
                game_key: Some(game_key.clone()),
                lookup: lookup.clone(),
                launcher_target: launcher_target.clone(),
                gsa_wrapper_active: wrapper_active,
                setup_label: None,
                setup_command: None,
                setup_note: None,
            };
            let change_set = ProfileChangeSet::from_ops(&review_ctx, vec![], vec![op]);
            let summary = if active {
                if !wrapper_active && launcher == "Steam" {
                    "Enabled Gamescope for this game — set `gsa-run %command%` in Steam to activate"
                        .to_owned()
                } else if !wrapper_active {
                    "Enabled Gamescope for this game — enable gsa-run above to activate".to_owned()
                } else {
                    "Enabled Gamescope for this game".to_owned()
                }
            } else {
                "Disabled Gamescope for this game".to_owned()
            };

            in_flight_c.set(true);
            switch.set_sensitive(false);
            let sw_w = switch.downgrade();
            let tweaks_c = tweaks.clone();
            let refresh_done = refresh_cb.clone();
            let reassess_done = on_reassess.clone();
            let flight_done = in_flight_c.clone();

            apply_profile_dialog::apply_change_set_direct(
                switch,
                change_set,
                summary,
                move |res| {
                    flight_done.set(false);
                    if let Some(s) = sw_w.upgrade() {
                        s.set_sensitive(true);
                    }
                    match res {
                        Ok(_) => {
                            tweaks_c.reload_from_store();
                            refresh_done();
                            if wrapper_active && let Some(cb) = &reassess_done {
                                cb();
                            }
                        }
                        Err(err) => {
                            refresh_done();
                            if let Some(s) = sw_w.upgrade() {
                                show_toast(&s, &format!("Could not update Gamescope: {err}"));
                            }
                        }
                    }
                },
            );
            gtk::glib::Propagation::Stop
        });
    }

    (card, refresh)
}

fn build_gsa_status_strip(
    view: &ReportView,
    wrapper_active: bool,
    is_flatpak: bool,
    is_manual: bool,
    lookup: Option<gsa_launch::launch_profile::GsaLookupEntry>,
    launcher_target: Option<gsa_collect::launcher_setup::LauncherTarget>,
    on_reassess: Option<Rc<dyn Fn()>>,
) -> gtk::Box {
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
        return strip;
    }

    if is_flatpak {
        text_col.append(&label("Flatpak launcher · gsa-run unavailable", "heading"));
        text_col.append(&label(
            "Flatpak sandboxes cannot invoke host gsa-run directly; use the copyable launcher options below.",
            "metadata",
        ));
        strip.append(&text_col);
        return strip;
    }

    if wrapper_active {
        strip.add_css_class("gsa-active");
        let store = gsa_launch::launch_profile::GsaProfileStore::from_environment().ok();
        let effective = store
            .as_ref()
            .and_then(|s| s.load_effective(Some(&view.installation.key)).ok())
            .unwrap_or_default();
        let receipt = store.as_ref().and_then(|s| {
            s.load_receipt(&view.installation.key)
                .ok()
                .flatten()
                .or_else(|| s.load_receipt("global").ok().flatten())
        });
        let total_active = effective.env.len()
            + effective.wrappers.len()
            + effective.unset.len()
            + usize::from(effective.gamescope.is_some());

        let head_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let head_lbl = label("gsa-run active", "heading");
        head_lbl.set_hexpand(true);
        head_row.append(&head_lbl);
        if total_active > 0 {
            let pill = gtk::Label::new(Some(&format!("{total_active} active")));
            pill.add_css_class("gsa-active-pill");
            pill.set_valign(gtk::Align::Center);
            head_row.append(&pill);
        }
        text_col.append(&head_row);

        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis().min(u128::from(u64::MAX)) as u64)
            .unwrap_or(0);
        let summary_text = if let Some(rcpt) = &receipt {
            let age = gsa_launch::launch_profile::format_relative_age(rcpt.timestamp_ms, now_ms);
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
        text_col.append(&label(&summary_text, "metadata"));
        strip.append(&text_col);

        if total_active > 0 {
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
            for (k, e) in &effective.env {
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
            let title_preview = view.installation.title.clone();
            let key_preview = view.installation.key.clone();
            let eff_preview = effective;
            preview_btn.connect_clicked(move |btn| {
                let rcpt = gsa_launch::launch_profile::GsaLaunchReceipt {
                    schema_version: gsa_launch::launch_profile::RECEIPT_SCHEMA_VERSION,
                    timestamp_ms: 0,
                    mode: "preview".into(),
                    profile_id: Some(key_preview.clone()),
                    env: eff_preview.env.clone(),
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
            strip.append(&exp);
        }

        if let Some(target) = launcher_target {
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

            if let Some(bak_path) = has_launcher_backup(&target, LauncherWriteScope::PerGame) {
                let restore_btn = gtk::Button::with_label("Restore launcher backup");
                restore_btn.add_css_class("flat");
                restore_btn.add_css_class("gsa-action-btn");
                restore_btn.set_widget_name("gsa-status-restore-backup");
                restore_btn.set_tooltip_text(Some(&format!(
                    "Restore {} from backup {}",
                    display_compact_path(target.target_path(LauncherWriteScope::PerGame)),
                    display_compact_path(&bak_path)
                )));
                let target_r = target.clone();
                let reassess_r = on_reassess;
                restore_btn.connect_clicked(move |btn| {
                    let host = btn.clone();
                    let target_path =
                        display_compact_path(target_r.target_path(LauncherWriteScope::PerGame));
                    let bak_display = display_compact_path(&bak_path);
                    let prompt = adw::AlertDialog::builder()
                        .heading(format!("Restore {launcher_name} backup?"))
                        .body(format!("Restore {target_path} from backup {bak_display}?"))
                        .build();
                    prompt.add_responses(&[("cancel", "Cancel"), ("restore", "Restore backup")]);
                    prompt.set_default_response(Some("cancel"));
                    prompt.set_close_response("cancel");
                    prompt.set_response_appearance("restore", adw::ResponseAppearance::Suggested);
                    let t_exec = target_r.clone();
                    let r_exec = reassess_r.clone();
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

            strip.append(&ctrl_row);
        }
        return strip;
    }

    strip.add_css_class("gsa-setup");
    let launcher = view.installation.launcher;
    let saved_game_overrides = gsa_launch::launch_profile::GsaProfileStore::from_environment()
        .ok()
        .and_then(|s| s.load_game(&view.installation.key).ok().flatten())
        .map_or(0, |p| {
            p.env.len()
                + p.unset.len()
                + p.wrappers.len()
                + p.disable_wrappers.len()
                + usize::from(p.gamescope.is_some())
        });
    let head_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let head_lbl = label(&format!("gsa-run not yet enabled in {launcher}"), "heading");
    head_lbl.set_hexpand(true);
    head_row.append(&head_lbl);
    if saved_game_overrides > 0 {
        let pill = gtk::Label::new(Some(&format!("{saved_game_overrides} saved waiting")));
        pill.add_css_class("gsa-tweak-micro-chip");
        pill.add_css_class("gsa-medium");
        pill.set_valign(gtk::Align::Center);
        head_row.append(&pill);
    }
    text_col.append(&head_row);
    let cmd = view
        .suggested_launch
        .as_ref()
        .and_then(|l| l.gsa_setup_command.clone())
        .unwrap_or_else(|| {
            let base = resolve_gsa_run_command();
            if launcher == "Steam" {
                format!("{base} %command%")
            } else {
                base
            }
        });

    if let Some(target) = launcher_target {
        let msg = if saved_game_overrides > 0 {
            format!(
                "You have {saved_game_overrides} saved GSA {} for this game. Enable gsa-run in {launcher} (with automatic backup) so recommendations update and tweaks take effect.",
                if saved_game_overrides == 1 {
                    "override"
                } else {
                    "overrides"
                }
            )
        } else {
            format!(
                "Enable gsa-run automatically in {launcher} (with automatic backup) so tweaks take effect."
            )
        };
        text_col.append(&label(&msg, "metadata"));
        strip.append(&text_col);
        let enable_btn = gtk::Button::with_label(&format!("Enable in {launcher}…"));
        enable_btn.set_halign(gtk::Align::Start);
        enable_btn.set_widget_name("gsa-status-enable-launcher");
        enable_btn.add_css_class("gsa-notice-btn");
        let review_ctx = StagedReviewContext {
            launcher: launcher.to_owned(),
            game_title: Some(view.installation.title.clone()),
            game_key: Some(view.installation.key.clone()),
            lookup,
            launcher_target: Some(target),
            gsa_wrapper_active: false,
            setup_label: view
                .suggested_launch
                .as_ref()
                .and_then(|l| l.gsa_setup_label.clone()),
            setup_command: Some(cmd),
            setup_note: view
                .suggested_launch
                .as_ref()
                .and_then(|l| l.gsa_setup_note.clone()),
        };
        enable_btn.connect_clicked(move |btn| {
            let host = btn.clone();
            let reassess_cb = on_reassess.clone();
            apply_profile_dialog::present_staged(
                btn,
                review_ctx.clone(),
                StagedProfileDraft::default(),
                move |outcome| {
                    if let Some(l_out) = &outcome.launcher {
                        show_toast(&host, &l_out.summary);
                    }
                    if outcome.launcher.is_some()
                        && let Some(cb) = &reassess_cb
                    {
                        cb();
                    }
                },
            );
        });
        strip.append(&enable_btn);
    } else {
        let display_cmd = display_compact_command(&cmd);
        let msg = if saved_game_overrides > 0 {
            format!(
                "You have {saved_game_overrides} saved GSA {} for this game, but {launcher} Launch Options doesn't include `{display_cmd}` yet — recommendations won't update until you add it and reassess.",
                if saved_game_overrides == 1 {
                    "override"
                } else {
                    "overrides"
                }
            )
        } else {
            format!(
                "Add `{display_cmd}` once in {launcher} Launch Options so GSA profiles apply automatically."
            )
        };
        text_col.append(&label(&msg, "metadata"));
        strip.append(&text_col);
        let copy_btn = gtk::Button::with_label("Copy setup");
        copy_btn.set_halign(gtk::Align::Start);
        copy_btn.set_widget_name("gsa-status-copy-setup");
        copy_btn.add_css_class("gsa-notice-btn");
        copy_btn.connect_clicked(move |btn| {
            btn.clipboard().set_text(&cmd);
            show_toast(btn, "Copied gsa-run setup command");
        });
        strip.append(&copy_btn);
    }
    strip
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
            control_name == Some(item.name.as_str())
                || targets
                    .iter()
                    .any(|t| t == &item.name || t.contains(&item.name))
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

fn render_inspector(
    right: &gtk::Box,
    item: &InspectorItem,
    recheck: Option<&RecheckAction>,
    assess: Option<&gtk::Button>,
    apply_ctx: &InspectorApplyCtx,
) {
    clear(right);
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

    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    bar.append(&priority_badge(badge_text, tone, icon));
    if let Some(scope) = item.scope {
        let scope_pill = label(scope.label(), "gsa-scope-pill");
        scope_pill.add_css_class(if scope == ProfileScopeAdvice::GlobalDefault {
            "gsa-accent"
        } else {
            "gsa-neutral"
        });
        scope_pill.set_valign(gtk::Align::Center);
        scope_pill.set_wrap(false);
        bar.append(&scope_pill);
    }
    let area = label(setting.area.title(), "caption");
    area.add_css_class("dim-label");
    area.set_hexpand(true);
    area.set_xalign(1.0);
    bar.append(&area);
    right.append(&bar);

    right.append(&heading(setting.headline(false), "title-3", 2));

    let change_opt = setting.change(false);
    if let Some(change) = change_opt {
        right.append(&label(&change.reason, "body"));
    } else {
        right.append(&label(&setting.card_summary(false).description, "body"));
    }

    right.append(&value_comparison(setting, false));

    // 1-Click Stage / Apply directly inside actionable recommendations
    if apply_ctx.editable_native
        && !keep
        && let Some(profile_item) = item.profile_item.clone()
    {
        let actions_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions_row.set_widget_name("inspector-actions-row");

        let stage_btn = gtk::Button::with_label("Stage in Tweaks");
        stage_btn.set_widget_name("inspector-stage-tweak");
        stage_btn.add_css_class("gsa-action-btn");
        stage_btn.set_tooltip_text(Some(
            "Add this recommendation to your staged Pending Changes bar",
        ));
        {
            let tw = apply_ctx.tweaks.clone();
            let p_item = profile_item.clone();
            stage_btn.connect_clicked(move |btn| {
                if tw.stage_single_item(&p_item) {
                    show_toast(
                        btn,
                        &format!("Staged {} — click Apply below to save", p_item.name),
                    );
                } else {
                    show_toast(
                        btn,
                        &format!("{} is already active in your profile", p_item.name),
                    );
                }
            });
        }
        actions_row.append(&stage_btn);

        let apply_btn = gtk::Button::with_label("Apply…");
        apply_btn.set_widget_name("inspector-apply-tweak");
        apply_btn.add_css_class("suggested-action");
        apply_btn.add_css_class("gsa-action-btn");
        apply_btn.set_tooltip_text(Some(
            "Review and save this recommendation through the GSA Launch Profile dialog",
        ));
        {
            let ctx_a = apply_ctx.clone();
            apply_btn.connect_clicked(move |btn| {
                let change_set = ProfileChangeSet::from_recommendations(
                    &ctx_a.launcher,
                    &ctx_a.game_title,
                    &ctx_a.game_key,
                    ctx_a.lookup.clone(),
                    ctx_a.launcher_target.clone(),
                    ctx_a.wrapper_active,
                    ctx_a.setup_label.as_deref(),
                    ctx_a.setup_command.as_deref(),
                    ctx_a.setup_note.as_deref(),
                    std::slice::from_ref(&profile_item),
                );
                let tw_reload = ctx_a.tweaks.clone();
                let reassess_cb = ctx_a.on_reassess.clone();
                let was_active = ctx_a.wrapper_active;
                apply_profile_dialog::present_change_set(btn, change_set, move |outcome| {
                    tw_reload.reload_from_store();
                    if (was_active || outcome.launcher.is_some())
                        && let Some(cb) = &reassess_cb
                    {
                        cb();
                    }
                });
            });
        }
        actions_row.append(&apply_btn);
        right.append(&actions_row);
    }

    let location = setting
        .control
        .as_ref()
        .and_then(|c| c.location)
        .or_else(|| {
            change_opt.and_then(|c| match c.targets.as_slice() {
                [loc] if loc.contains(" → ") => Some(loc.as_str()),
                _ => None,
            })
        })
        .unwrap_or(setting.area.title());

    let where_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let where_inner = gtk::Box::new(gtk::Orientation::Vertical, 2);
    where_inner.set_hexpand(true);
    where_inner.append(&label("Where to change", "gsa-value-caption"));
    where_inner.append(&label(location, "body"));
    where_row.append(&where_inner);

    if let (Some(run), Some(assess_btn)) = (recheck.filter(|_| item.can_recheck), assess) {
        let recheck_btn = gtk::Button::with_label("Recheck this change");
        recheck_btn.set_widget_name("recheck-this-change");
        recheck_btn.add_css_class("flat");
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
        recheck_btn.connect_clicked(move |_| run(token, id.clone()));
        where_row.append(&recheck_btn);
    }
    right.append(&where_row);

    let details_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    if let Some(steps) = change_opt.and_then(|c| c.steps.as_ref()) {
        let steps_exp = expander(if keep {
            "When this applies & setup"
        } else {
            "Before you change & undo"
        });
        let steps_body = gtk::Box::new(gtk::Orientation::Vertical, 8);
        steps_body.set_margin_top(6);

        if !steps.conditions.is_empty() {
            steps_body.append(&label(
                if keep {
                    "When this applies"
                } else {
                    "Before you change"
                },
                "gsa-value-caption",
            ));
            for cond in &steps.conditions {
                steps_body.append(&label(&format!("• {cond}"), "body"));
            }
        }

        steps_body.append(&label(
            if keep {
                "Recommended setup"
            } else {
                "Manual change"
            },
            "gsa-value-caption",
        ));
        steps_body.append(&label(&steps.instruction, "body"));

        if let Some(undo) = &steps.undo {
            steps_body.append(&label("Undo if needed", "gsa-value-caption"));
            steps_body.append(&label(undo, "body"));
        }

        steps_exp.set_child(Some(&steps_body));
        details_box.append(&steps_exp);
    }

    let ev_exp = expander("Technical evidence & sources");
    let ev_body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    ev_body.set_margin_top(6);
    crate::desktop::detail_view::append_text(
        &ev_body,
        &setting.details(false).facts.join("\n\n"),
        "evidence",
    );
    ev_exp.set_child(Some(&ev_body));
    details_box.append(&ev_exp);
    right.append(&details_box);
}

type CompactEmptyActions = Option<(Rc<dyn Fn(&gtk::Button)>, Rc<dyn Fn(&gtk::Button)>)>;

fn build_empty_card(
    title: &str,
    description: &str,
    on_open_inspect: Rc<dyn Fn()>,
    actions: CompactEmptyActions,
) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    card.add_css_class("card");
    card.add_css_class("gsa-notice-card");
    let inner = gtk::Box::new(gtk::Orientation::Vertical, 8);
    inner.set_margin_top(16);
    inner.set_margin_bottom(16);
    inner.set_margin_start(16);
    inner.set_margin_end(16);
    inner.append(&heading(title, "title-2", 2));
    inner.append(&label(description, "dim-label"));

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
        tweaks_btn.set_widget_name("compact-empty-browse-tweaks");
        tweaks_btn.add_css_class("suggested-action");
        tweaks_btn.set_halign(gtk::Align::Start);
        tweaks_btn.connect_clicked(move |b| on_tweaks(b));
        super::flow_item(&btn_flow, &tweaks_btn);

        let gs_btn = gtk::Button::with_label("Configure Gamescope");
        gs_btn.set_widget_name("compact-empty-configure-gamescope");
        gs_btn.set_halign(gtk::Align::Start);
        gs_btn.connect_clicked(move |b| on_gamescope(b));
        super::flow_item(&btn_flow, &gs_btn);
    }

    inner.append(&btn_flow);
    card.append(&inner);
    card
}

type WideEmptyActions = Option<(Rc<dyn Fn()>, Rc<dyn Fn()>)>;

fn render_empty_right(
    card: &gtk::Box,
    title: &str,
    description: &str,
    on_open_inspect: Rc<dyn Fn()>,
    actions: WideEmptyActions,
) {
    clear(card);
    card.append(&heading(title, "title-3", 2));
    card.append(&label(description, "dim-label"));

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
        BTreeMap::new(),
    )
}

#[allow(clippy::too_many_arguments)]
fn quick_apply_card(
    launch: &SuggestedLaunch,
    launcher: &str,
    game_title: &str,
    game_key: &str,
    lookup: Option<gsa_launch::launch_profile::GsaLookupEntry>,
    launcher_target: Option<gsa_collect::launcher_setup::LauncherTarget>,
    on_reassess: Option<Rc<dyn Fn()>>,
    saved_modes: Option<super::QuickApplyModes>,
    discovered_titles: BTreeMap<String, String>,
) -> gtk::Box {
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
    if has_gsa_profile {
        let gsa_box = gtk::Box::new(gtk::Orientation::Vertical, 8);

        let apply_btn = gtk::Button::with_label("Apply to GSA Profile…");
        apply_btn.set_widget_name("apply-to-gsa-profile");
        apply_btn.add_css_class("suggested-action");
        apply_btn.set_hexpand(true);
        apply_btn.set_tooltip_text(Some(
            "Review and save Global and Per-game settings into GSA's cascading launch profiles",
        ));
        let items_owned = launch.profile_items.clone();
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
        apply_btn.connect_clicked(move |btn| {
            let reassess_cb = reassess_apply.clone();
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
                items_owned.clone(),
                move |outcome| {
                    let launcher_enabled = outcome.launcher.is_some();
                    if (wrapper_active || launcher_enabled)
                        && let Some(cb) = &reassess_cb
                    {
                        cb();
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

        let manage_btn = gtk::Button::with_label("Manage…");
        manage_btn.set_widget_name("manage-gsa-profiles");
        manage_btn.add_css_class("flat");
        manage_btn.add_css_class("gsa-action-btn");
        manage_btn.set_tooltip_text(Some("Inspect, toggle, or delete saved GSA launch profiles"));
        let key_mgr = game_key.to_owned();
        let title_mgr = game_title.to_owned();
        let reassess_mgr = on_reassess;
        manage_btn.connect_clicked(move |btn| {
            let host = btn.clone();
            let reassess_cb = reassess_mgr.clone();
            let titles_cb = discovered_titles.clone();
            super::super::apply_profile_dialog::present_manager_with_titles(
                btn,
                Some(&key_mgr),
                Some(&title_mgr),
                titles_cb,
                move || {
                    show_toast(&host, "Updated GSA launch profiles");
                    if wrapper_active && let Some(cb) = &reassess_cb {
                        cb();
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

    card
}

fn code_preview_block(caption: &str, text: &str) -> gtk::Box {
    let section = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let heading = label(caption, "caption");
    heading.add_css_class("dim-label");
    section.append(&heading);

    let frame = gtk::Box::new(gtk::Orientation::Vertical, 4);
    frame.add_css_class("gsa-code-block");
    let preview = label(text, "monospace");
    preview.set_selectable(true);
    preview.set_wrap(true);
    preview.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    preview.set_hexpand(true);
    frame.append(&preview);
    section.append(&frame);
    section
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

fn build_mod_hygiene_card(
    hygiene: &gsa_collect::collection::ModHygieneReport,
    is_live: bool,
    on_remediate: Option<RemediateAction>,
    on_reassess: Option<Rc<dyn Fn()>>,
) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 6);
    card.add_css_class("gsa-status-strip");
    card.set_widget_name("gsa-mod-hygiene-card");

    let head_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = label("Anti-Cheat Mod Conflict", "heading");
    title.set_hexpand(true);
    head_row.append(&title);
    let badge = label("High priority", "gsa-scope-pill");
    badge.add_css_class("gsa-high");
    badge.set_wrap(false);
    badge.set_valign(gtk::Align::Center);
    head_row.append(&badge);
    card.append(&head_row);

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
        "metadata",
    ));

    let preview_files: Vec<String> = files.iter().take(6).cloned().collect();
    let mut file_summary = preview_files.join(", ");
    if files.len() > 6 {
        file_summary.push_str(&format!(" (+{} more)", files.len() - 6));
    }
    if !file_summary.is_empty() {
        let files_lbl = label(&file_summary, "gsa-tweak-key");
        files_lbl.set_selectable(true);
        card.append(&files_lbl);
    }

    if is_live && let Some(remediate_cb) = on_remediate {
        let actions_row = gtk::FlowBox::builder()
            .halign(gtk::Align::Start)
            .focusable(false)
            .selection_mode(gtk::SelectionMode::None)
            .min_children_per_line(1)
            .max_children_per_line(2)
            .column_spacing(8)
            .row_spacing(6)
            .build();
        actions_row.set_margin_top(2);

        let quarantine_btn = gtk::Button::with_label("Quarantine detected files…");
        quarantine_btn.add_css_class("destructive-action");
        quarantine_btn.set_halign(gtk::Align::Start);
        quarantine_btn.set_widget_name("gsa-mod-quarantine-btn");

        let disable_btn = gtk::Button::with_label("Disable detected files…");
        disable_btn.set_halign(gtk::Align::Start);
        disable_btn.set_widget_name("gsa-mod-disable-btn");
        disable_btn.set_sensitive(!regular_files.is_empty());

        let q_weak = quarantine_btn.downgrade();
        let d_weak = disable_btn.downgrade();
        for (btn, action, files_arg, verb, noun, desc) in [
            (
                &quarantine_btn,
                gsa_collect::remediation::RemediationAction::Quarantine,
                files.clone(),
                "Quarantine",
                "Quarantine detected mod/proxy files?",
                "Moves the detected files into .gsa-quarantine/ inside the game folder with a manifest so they can be restored later.",
            ),
            (
                &disable_btn,
                gsa_collect::remediation::RemediationAction::Disable,
                regular_files,
                "Disable",
                "Disable detected mod/proxy files?",
                "Renames the detected regular files in place with a .disabled suffix so the game no longer loads them.",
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
                prompt.set_response_appearance("confirm", adw::ResponseAppearance::Destructive);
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
        card.append(&actions_row);
    }

    card
}

fn build_mod_restore_card(
    inventory: &gsa_collect::remediation::RemediationInventory,
    is_live: bool,
    on_remediate: Option<RemediateAction>,
    on_reassess: Option<Rc<dyn Fn()>>,
) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 6);
    card.add_css_class("gsa-status-strip");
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
        "metadata",
    ));

    let mut preview_items = Vec::new();
    for rel in &inventory.quarantined_files {
        preview_items.push(format!("{rel} (quarantined)"));
    }
    for rel in &inventory.disabled_files {
        preview_items.push(rel.clone());
    }
    let shown: Vec<String> = preview_items.iter().take(6).cloned().collect();
    let mut summary = shown.join(", ");
    if preview_items.len() > 6 {
        summary.push_str(&format!(" (+{} more)", preview_items.len() - 6));
    }
    if !summary.is_empty() {
        let files_lbl = label(&summary, "gsa-tweak-key");
        files_lbl.set_selectable(true);
        card.append(&files_lbl);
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
                    gsa_collect::remediation::RemediationAction::Restore,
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
