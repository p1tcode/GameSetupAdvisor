//! Clean single-column Advice workspace (Option A) and Gamescope/Tweaks tab hosts.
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
    display_compact_command, display_compact_path, resolve_gsa_run_command,
};
use gsa_launch::tweak_catalog::{self, StagedProfileDraft};
use gsa_workspace::*;
use gtk::accessible::Property;
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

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
    distro_label: Option<&'static str>,
    tweaks: TweaksView,
    on_reassess: Option<Rc<dyn Fn()>>,
    on_profile_saved: Option<Rc<dyn Fn(bool)>>,
}

pub(super) struct WorkspaceAdvice {
    pub root: gtk::Box,
    pub tweaks_tab_body: gtk::Box,
    pub gamescope_tab_body: gtk::Box,
    pub pending_bar: gtk::Box,
    pub tweaks: TweaksView,
    pub actionable_count: usize,
    pub wrapper_active: bool,
    selected: Rc<RefCell<Option<String>>>,
    card_ids: Vec<(String, gtk::glib::WeakRef<gtk::Widget>)>,
    lists: Vec<(gtk::ListBox, Vec<String>, Option<gtk::Expander>)>,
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
    on_profile_saved: Option<Rc<dyn Fn(bool)>>,
    default_tweaks_filter: crate::desktop::tweaks_view::CatalogFilter,
    lookup: Option<gsa_launch::launch_profile::GsaLookupEntry>,
    launcher_target: Option<gsa_collect::launcher_setup::LauncherTarget>,
    quick_apply_modes: super::QuickApplyModes,
    discovered_titles: BTreeMap<String, String>,
    on_remediate: Option<RemediateAction>,
    remediation_inventory: Option<gsa_collect::remediation::RemediationInventory>,
    online: &Rc<crate::desktop::online_panel::OnlineController>,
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
        default_tweaks_filter,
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
    let saved_for_tweaks = on_profile_saved.clone();
    let tweaks = TweaksView::new(
        None,
        tweaks_ctx,
        move |content| open_for_tweaks(content),
        move |outcome| {
            let launcher_enabled = outcome.launcher.is_some();
            if let Some(cb) = &saved_for_tweaks {
                cb(launcher_enabled);
            }
            if (wrapper_active || launcher_enabled)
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
    let restorable_inventory = remediation_inventory
        .filter(|inv| !inv.quarantined_files.is_empty() || !inv.disabled_files.is_empty());

    if let Some(hygiene) = view.mod_hygiene() {
        advice_col.append(&build_mod_hygiene_card(
            hygiene,
            is_live,
            on_remediate.clone(),
            on_reassess.clone(),
        ));
    }

    if let Some(inv) = &restorable_inventory {
        advice_col.append(&build_mod_restore_card(
            inv,
            is_live,
            on_remediate,
            on_reassess.clone(),
        ));
    }

    // 3. Compact gsa-run Status / Setup Strip (also exposes Disable / Restore backup for native launchers)
    if is_live {
        advice_col.append(&build_gsa_status_strip(
            view,
            wrapper_active,
            is_flatpak,
            is_manual,
            lookup.clone(),
            launcher_target.clone(),
            on_reassess.clone(),
        ));
    }

    // 4. Recommended Changes & Findings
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

    let actionable_count =
        recommended.len() + overlaps.len() + usize::from(view.mod_hygiene().is_some());

    let selected: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(
        recommended
            .first()
            .or_else(|| overlaps.first())
            .map(|s| s.detail.id.clone()),
    ));
    let mut card_ids: Vec<(String, gtk::glib::WeakRef<gtk::Widget>)> = Vec::new();
    let mut lists: Vec<(gtk::ListBox, Vec<String>, Option<gtk::Expander>)> = Vec::new();

    let to_item = |setting: &SettingView| InspectorItem {
        setting: setting.clone(),
        scope: matching_profile_scope(view, setting),
        profile_item: matching_profile_item(view, setting),
        can_recheck: setting.state != FindingState::Keep && view.can_recheck(&setting.detail.id),
        token: view.token,
    };

    let inspector_ctx = Rc::new(InspectorApplyCtx {
        launcher: view.installation.launcher.to_owned(),
        game_title: view.installation.title.clone(),
        game_key: view.installation.key.clone(),
        lookup: lookup.clone(),
        launcher_target: launcher_target.clone(),
        wrapper_active,
        setup_label,
        setup_command: Some(setup_cmd_fallback),
        setup_note,
        editable_native,
        distro_label: view.diagnostics.system.distro,
        tweaks: tweaks.clone(),
        on_reassess: on_reassess.clone(),
        on_profile_saved: on_profile_saved.clone(),
    });
    let recheck_action = recheck.as_ref().map(|(action, _)| action.clone());
    let assess_btn_ref = recheck.as_ref().map(|(_, btn)| *btn);

    if !recommended.is_empty() {
        let header_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let header = heading(
            &format!("RECOMMENDED CHANGES ({})", recommended.len()),
            "caption-heading",
            2,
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
            stage_all_btn.add_css_class("suggested-action");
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
                    let apply_cta = if wrapper_active {
                        "Apply Changes"
                    } else {
                        "Review & Apply…"
                    };
                    show_toast(
                        btn,
                        &format!(
                            "Staged {count} tweak{} (not saved yet) — review highlighted rows and click {apply_cta}",
                            if count == 1 { "" } else { "s" }
                        ),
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
        advice_col.append(&header_row);

        for setting in &recommended {
            let item = to_item(setting);
            let card = build_advice_card(
                &item,
                recheck_action.as_ref(),
                assess_btn_ref,
                &inspector_ctx,
                &open,
                &selected,
            );
            card_ids.push((
                setting.detail.id.clone(),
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
            let card = build_advice_card(
                &item,
                recheck_action.as_ref(),
                assess_btn_ref,
                &inspector_ctx,
                &open,
                &selected,
            );
            card_ids.push((
                setting.detail.id.clone(),
                card.upcast_ref::<gtk::Widget>().downgrade(),
            ));
            advice_col.append(&card);
        }
    }

    // Empty / all-good summary when there are no recommendations or overlaps
    if recommended.is_empty() && overlaps.is_empty() {
        let empty_summary = if !finalizable {
            (
                "Recommendations unavailable".to_owned(),
                "Retry to check which changes apply. Diagnostics & Evidence holds the details of this attempt."
                    .to_owned(),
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
        let sw_diag = on_switch_tab.clone();
        render_empty_right(
            &summary_card,
            &empty_summary.0,
            &empty_summary.1,
            Rc::new(move || sw_diag("diagnostics")),
            actions,
        );
        advice_col.append(&summary_card);
    }

    // Quick Apply command snippet card when gsa-run is not active yet (or read-only launcher)
    let has_actionable = view.finalizable()
        && view.settings.iter().any(|s| {
            s.state == FindingState::Overlap
                || (s.state != FindingState::Keep && s.reviewed_change().is_some())
        });
    if let Some(launch) = &view.suggested_launch
        && (!wrapper_active || !editable_native)
        && (has_actionable || !editable_native)
    {
        advice_col.append(&quick_apply_card(
            launch,
            view.installation.launcher,
            &view.installation.title,
            &view.installation.key,
            lookup,
            launcher_target,
            on_reassess,
            on_profile_saved,
            Some(quick_apply_modes),
            discovered_titles,
        ));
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
    outer_root.append(&advice_scroll);

    let pending_bar = tweaks.pending_bar.clone();
    WorkspaceAdvice {
        root: outer_root,
        tweaks_tab_body,
        gamescope_tab_body,
        pending_bar,
        tweaks,
        actionable_count,
        wrapper_active,
        selected,
        card_ids,
        lists,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_tweaks_context(
    view: &ReportView,
    initial_filter: crate::desktop::tweaks_view::CatalogFilter,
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
        let launcher_place = if launcher == "Steam" {
            "Steam Launch Options".to_owned()
        } else {
            format!("{launcher} launch settings")
        };
        let msg = if saved_game_overrides > 0 {
            format!(
                "You have {saved_game_overrides} saved GSA {} for this game, but {launcher_place} doesn't include {display_cmd} yet — recommendations won't update until you add it and reassess.",
                if saved_game_overrides == 1 {
                    "override"
                } else {
                    "overrides"
                }
            )
        } else {
            format!(
                "Add {display_cmd} once in {launcher_place} so GSA profiles apply automatically."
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

fn build_advice_card(
    item: &InspectorItem,
    recheck: Option<&RecheckAction>,
    assess: Option<&gtk::Button>,
    apply_ctx: &InspectorApplyCtx,
    open: &OpenDetail,
    selected: &Rc<RefCell<Option<String>>>,
) -> gtk::Box {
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

    // Top meta row: Severity badge + Scope pill + right-aligned area caption
    let meta = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let badge = priority_badge(badge_text, tone, icon);
    badge.set_valign(gtk::Align::Center);
    meta.append(&badge);

    let change_opt = setting.change(false);
    let system_fix_bundle = if !keep && item.profile_item.is_none() {
        change_opt
            .and_then(|c| super::super::system_fix::SystemFixKind::from_targets(&c.targets))
            .map(|kind| {
                let env = super::super::system_fix::HostSystemEnv::detect(apply_ctx.distro_label);
                let plan = super::super::system_fix::build_plan(kind, &env);
                (plan, env)
            })
    } else {
        None
    };

    if let Some(scope) = item.scope {
        let scope_pill = label(scope.label(), "gsa-scope-pill");
        scope_pill.add_css_class(if scope == ProfileScopeAdvice::GlobalDefault {
            "gsa-accent"
        } else {
            "gsa-neutral"
        });
        scope_pill.set_valign(gtk::Align::Center);
        scope_pill.set_wrap(false);
        meta.append(&scope_pill);
    } else if system_fix_bundle.is_some() {
        let sys_pill = label("System setting · Admin required", "gsa-scope-pill");
        sys_pill.add_css_class("gsa-neutral");
        sys_pill.set_valign(gtk::Align::Center);
        sys_pill.set_wrap(false);
        meta.append(&sys_pill);
    }

    let area = label(setting.area.title(), "caption");
    area.add_css_class("dim-label");
    area.set_hexpand(true);
    area.set_xalign(1.0);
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
    } else {
        card.append(&label(&setting.card_summary(false).description, "body"));
    }

    if let Some((plan, _)) = &system_fix_bundle {
        let why = label(plan.why_manual, "caption");
        why.add_css_class("dim-label");
        card.append(&why);
    }

    // Action row: Stage / Apply / Recheck (or System Copy / Apply as admin) on left, Details on right
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    actions.set_widget_name("inspector-actions-row");

    let mut has_left_action = false;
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
            let apply_cta = if apply_ctx.wrapper_active {
                "Apply Changes"
            } else {
                "Review & Apply…"
            };
            stage_btn.connect_clicked(move |btn| {
                *sel.borrow_mut() = Some(id.clone());
                if tw.stage_single_item(&p_item) {
                    show_toast(
                        btn,
                        &format!(
                            "Staged {} (not saved yet) — click {apply_cta} below",
                            p_item.name
                        ),
                    );
                } else {
                    show_toast(
                        btn,
                        &format!("{} is already active in your profile", p_item.name),
                    );
                }
            });
        }
        actions.append(&stage_btn);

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
            apply_btn.connect_clicked(move |btn| {
                *sel.borrow_mut() = Some(id.clone());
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
                let saved_cb = ctx_a.on_profile_saved.clone();
                let was_active = ctx_a.wrapper_active;
                apply_profile_dialog::present_change_set(btn, change_set, move |outcome| {
                    tw_reload.reload_from_store();
                    let launcher_enabled = outcome.launcher.is_some();
                    if let Some(cb) = &saved_cb {
                        cb(launcher_enabled);
                    }
                    if (was_active || launcher_enabled)
                        && let Some(cb) = &reassess_cb
                    {
                        cb();
                    }
                });
            });
        }
        actions.append(&apply_btn);
    } else if let Some((plan, host_env)) = system_fix_bundle {
        has_left_action = true;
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
        actions.append(&copy_btn);

        if apply_ctx.editable_native {
            let admin_btn = gtk::Button::with_label("Apply as admin…");
            admin_btn.set_widget_name("system-fix-apply-admin");
            admin_btn.add_css_class("gsa-action-btn");
            match plan.admin_apply {
                super::super::system_fix::AdminApplyAvailability::Available => {
                    admin_btn.set_tooltip_text(Some(
                        "Review exact drop-in file and apply with an administrator password prompt",
                    ));
                    let plan_c = plan.clone();
                    let env_c = host_env.clone();
                    let reassess_cb = apply_ctx.on_reassess.clone();
                    admin_btn.connect_clicked(move |btn| {
                        let on_ok: Option<Rc<dyn Fn(bool)>> = reassess_cb.clone().map(|r| {
                            Rc::new(move |immediate: bool| {
                                if immediate {
                                    r();
                                }
                            }) as Rc<dyn Fn(bool)>
                        });
                        super::super::system_fix::present_apply_dialog(
                            btn,
                            plan_c.clone(),
                            env_c.clone(),
                            on_ok,
                        );
                    });
                }
                super::super::system_fix::AdminApplyAvailability::Unavailable(reason) => {
                    admin_btn.set_sensitive(false);
                    admin_btn.set_tooltip_text(Some(reason));
                }
            }
            actions.append(&admin_btn);
        }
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
        actions.append(&recheck_btn);
    }

    if !has_left_action && !keep {
        let manual_note = label("Manual change — see Details", "caption");
        manual_note.add_css_class("dim-label");
        manual_note.set_wrap(false);
        manual_note.set_valign(gtk::Align::Center);
        actions.append(&manual_note);
    }

    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    actions.append(&spacer);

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
    actions.append(&details_btn);
    card.append(&actions);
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
    on_profile_saved: Option<Rc<dyn Fn(bool)>>,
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
        let saved_apply = on_profile_saved.clone();
        apply_btn.connect_clicked(move |btn| {
            let reassess_cb = reassess_apply.clone();
            let saved_cb = saved_apply.clone();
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
                    if let Some(cb) = &saved_cb {
                        cb(launcher_enabled);
                    }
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
        let saved_mgr = on_profile_saved;
        manage_btn.connect_clicked(move |btn| {
            let host = btn.clone();
            let reassess_cb = reassess_mgr.clone();
            let saved_cb = saved_mgr.clone();
            let titles_cb = discovered_titles.clone();
            super::super::apply_profile_dialog::present_manager_with_titles(
                btn,
                Some(&key_mgr),
                Some(&title_mgr),
                titles_cb,
                move || {
                    show_toast(&host, "Updated GSA launch profiles");
                    if let Some(cb) = &saved_cb {
                        cb(false);
                    }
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
