//! Dedicated Page 2 (**Global Launch Profile**) inside `adw::NavigationView`.
//!
//! Uses a clean Option A left navigation rail (`Tweaks Profile`, `Gamescope Config`)
//! and surfaces host-wide global recommendations aggregated from assessed games.
use super::{
    apply_profile_dialog::{self, ApplyDialogOutcome, ProfileChangeSet, StagedReviewContext},
    clear,
    detail_view::DetailContent,
    heading, label, show_toast, show_undo_toast,
    tweaks_view::{
        CatalogFilter, DiscoveredGpuOption, GlobalAdviceSummary, TweaksContext, TweaksView,
    },
};
use crate::{
    launch_profile::{
        ApplyOperation, GsaProfileStore, display_compact_command, resolve_gsa_run_command,
    },
    tweak_catalog::RelevanceContext,
    workspace::HostWrappersDiagnostic,
};
use adw::prelude::*;
use gtk::{accessible::Property, glib};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GlobalProfileTab {
    Tweaks,
    Gamescope,
}

#[derive(Clone)]
pub(super) struct GlobalProfilePage {
    pub page: adw::NavigationPage,
    pub tweaks: TweaksView,
    content_stack: adw::ViewStack,
    nav_tweaks_btn: gtk::Button,
    nav_gamescope_btn: gtk::Button,
    nav_tweaks_badge: gtk::Label,
    nav_gamescope_dot: gtk::Box,
    profile_active_switch: gtk::Switch,
    suppress_active: Rc<Cell<bool>>,
    active_in_flight: Rc<Cell<bool>>,
    unapplied_rec_count: Rc<Cell<usize>>,
    staged_count: Rc<Cell<usize>>,
    readiness_title: gtk::Label,
    readiness_detail: gtk::Label,
    recs_card: gtk::Box,
    last_summary: Rc<RefCell<GlobalAdviceSummary>>,
    on_assess_all: Rc<dyn Fn()>,
}

impl GlobalProfilePage {
    pub fn new(
        on_back: impl Fn() + 'static,
        on_detail: impl Fn(DetailContent) + 'static,
        on_saved: impl Fn(ApplyDialogOutcome) + 'static,
        discovered_titles: impl Fn() -> BTreeMap<String, String> + 'static,
        on_assess_all: impl Fn() + 'static,
    ) -> Self {
        let on_back_rc: Rc<dyn Fn()> = Rc::new(on_back);
        let on_assess_all_rc: Rc<dyn Fn()> = Rc::new(on_assess_all);
        let on_saved_cb: Rc<dyn Fn(ApplyDialogOutcome)> = Rc::new(on_saved);
        let last_summary = Rc::new(RefCell::new(GlobalAdviceSummary::default()));

        let toolbar = adw::ToolbarView::new();

        // Quiet minimal top window header (only shows window controls on wide screens;
        // shows compact back + title when the left rail collapses on narrow screens).
        let compact_header = adw::HeaderBar::new();
        compact_header.set_show_back_button(false);
        compact_header.add_css_class("gsa-quiet-header");
        let compact_back = gtk::Button::builder()
            .icon_name("go-previous-symbolic")
            .tooltip_text("Back to Game library")
            .visible(false)
            .build();
        compact_back.set_widget_name("global-profile-compact-back");
        compact_back.update_property(&[Property::Label("Back to Game library")]);
        {
            let cb = on_back_rc.clone();
            compact_back.connect_clicked(move |_| cb());
        }
        compact_header.pack_start(&compact_back);
        let compact_title = adw::WindowTitle::new("Global Launch Profile", "");
        compact_title.set_visible(false);
        compact_header.set_title_widget(Some(&compact_title));
        toolbar.add_top_bar(&compact_header);

        // More popover: Profile active (accessible on narrow screens too) + Saved per-game overrides… + Delete global profile
        let more_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
        more_box.set_margin_top(6);
        more_box.set_margin_bottom(6);
        more_box.set_margin_start(6);
        more_box.set_margin_end(6);
        let more_popover = gtk::Popover::builder().child(&more_box).build();

        let more_active_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        more_active_row.set_margin_start(6);
        more_active_row.set_margin_end(6);
        more_active_row.set_margin_top(2);
        more_active_row.set_margin_bottom(4);
        let more_active_lbl = label("Profile active", "body");
        more_active_lbl.set_hexpand(true);
        more_active_lbl.set_valign(gtk::Align::Center);
        let more_active_switch = gtk::Switch::new();
        more_active_switch.set_valign(gtk::Align::Center);
        more_active_switch.set_widget_name("global-more-profile-active-switch");
        more_active_switch.update_property(&[Property::Label(
            "Apply Global GSA launch profile to all games",
        )]);
        more_active_row.append(&more_active_lbl);
        more_active_row.append(&more_active_switch);
        more_box.append(&more_active_row);
        more_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        let overrides_btn = gtk::Button::with_label("Saved per-game overrides…");
        overrides_btn.add_css_class("flat");
        overrides_btn.set_widget_name("global-saved-overrides");
        overrides_btn.update_property(&[Property::Label("Saved per-game overrides")]);
        more_box.append(&overrides_btn);

        let delete_btn = gtk::Button::with_label("Delete global profile");
        delete_btn.add_css_class("flat");
        delete_btn.add_css_class("destructive-action");
        delete_btn.set_widget_name("global-delete-file");
        delete_btn.update_property(&[Property::Label("Delete global profile")]);
        more_box.append(&delete_btn);

        let more_menu = gtk::MenuButton::builder()
            .icon_name("view-more-horizontal-symbolic")
            .tooltip_text("Global profile actions")
            .popover(&more_popover)
            .build();
        more_menu.set_widget_name("global-profile-more");
        more_menu.update_property(&[Property::Label("Global profile actions")]);
        compact_header.pack_end(&more_menu);

        // Global Recommendations card (populated dynamically in refresh())
        let recs_card = gtk::Box::new(gtk::Orientation::Vertical, 10);
        recs_card.set_widget_name("global-recommendations-card");

        // Honest Readiness Banner
        let readiness_card = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        readiness_card.add_css_class("gsa-status-strip");
        readiness_card.set_widget_name("global-readiness-banner");
        let readiness_text = gtk::Box::new(gtk::Orientation::Vertical, 3);
        readiness_text.set_hexpand(true);
        let gsa_cmd = resolve_gsa_run_command();
        let gsa_cmd_display = display_compact_command(&gsa_cmd);
        let readiness_title = label(
            &format!("gsa-run wrapper command: {gsa_cmd_display}"),
            "heading",
        );
        let readiness_detail = label(
            "Run Assess all from the Game Library to populate host GPU & global tweak hints. Steam uses gsa-run %command%; Lutris, Heroic, and Faugus can enable gsa-run automatically.",
            "metadata",
        );
        readiness_text.append(&readiness_title);
        readiness_text.append(&readiness_detail);
        readiness_card.append(&readiness_text);

        let copy_steam_btn = gtk::Button::with_label("Copy Steam command");
        copy_steam_btn.set_valign(gtk::Align::Center);
        copy_steam_btn.set_widget_name("global-copy-steam-cmd");
        copy_steam_btn.update_property(&[Property::Label("Copy Steam command")]);
        let steam_cmd = format!("{gsa_cmd} %command%");
        copy_steam_btn.connect_clicked(move |btn| {
            btn.clipboard().set_text(&steam_cmd);
            show_toast(btn, "Copied gsa-run %command% for Steam");
        });
        readiness_card.append(&copy_steam_btn);

        let on_saved_tw = on_saved_cb.clone();
        let recs_card_on_save = recs_card.downgrade();
        let summary_on_save = last_summary.clone();
        let assess_on_save = on_assess_all_rc.clone();
        let tweaks_slot: Rc<RefCell<Option<TweaksView>>> = Rc::new(RefCell::new(None));
        let tweaks_slot_save = tweaks_slot.clone();
        type SyncRailSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
        let sync_rail_slot: SyncRailSlot = Rc::new(RefCell::new(None));
        let sync_rail_on_save = sync_rail_slot.clone();
        let tweaks = TweaksView::new(None, TweaksContext::default(), on_detail, move |out| {
            on_saved_tw(out);
            if let Some(sync_fn) = sync_rail_on_save.borrow().as_ref() {
                sync_fn();
            }
            if let (Some(card), Some(tw)) = (
                recs_card_on_save.upgrade(),
                tweaks_slot_save.borrow().as_ref(),
            ) {
                let sum = summary_on_save.borrow().clone();
                render_global_recs_card(&card, &sum, tw, &assess_on_save);
            }
        });
        tweaks_slot.replace(Some(tweaks.clone()));

        // Tab 1: Tweaks Profile body
        let tweaks_page_body = gtk::Box::new(gtk::Orientation::Vertical, 14);
        tweaks_page_body.set_margin_top(20);
        tweaks_page_body.set_margin_bottom(24);
        tweaks_page_body.set_margin_start(20);
        tweaks_page_body.set_margin_end(20);
        tweaks_page_body.append(&heading("Global Tweaks Profile", "title-2", 1));
        tweaks_page_body.append(&recs_card);
        tweaks_page_body.append(&readiness_card);
        tweaks_page_body.append(&tweaks.root);

        // Tab 2: Gamescope Config body
        let gamescope_page_body = gtk::Box::new(gtk::Orientation::Vertical, 14);
        gamescope_page_body.set_margin_top(20);
        gamescope_page_body.set_margin_bottom(24);
        gamescope_page_body.set_margin_start(20);
        gamescope_page_body.set_margin_end(20);
        gamescope_page_body.append(&heading("Global Gamescope Config", "title-2", 1));
        gamescope_page_body.append(&tweaks.gamescope_root);

        let tweaks_scroll = super::scroll(
            &adw::Clamp::builder()
                .maximum_size(1120)
                .tightening_threshold(880)
                .child(&tweaks_page_body)
                .build(),
        );
        let gamescope_scroll = super::scroll(
            &adw::Clamp::builder()
                .maximum_size(1120)
                .tightening_threshold(880)
                .child(&gamescope_page_body)
                .build(),
        );

        let content_stack = adw::ViewStack::new();
        content_stack.set_vhomogeneous(false);
        content_stack.set_hhomogeneous(false);
        content_stack.set_hexpand(true);
        content_stack.set_vexpand(true);
        content_stack.set_widget_name("global-profile-stack");
        content_stack.add_titled_with_icon(
            &tweaks_scroll,
            Some("tweaks"),
            "Tweaks Profile",
            "preferences-system-symbolic",
        );
        content_stack.add_titled_with_icon(
            &gamescope_scroll,
            Some("gamescope"),
            "Gamescope Config",
            "video-display-symbolic",
        );
        content_stack.set_visible_child_name("tweaks");

        // ── Left Navigation Rail (Option A) ───────────────────────────────────
        let rail = gtk::Box::new(gtk::Orientation::Vertical, 0);
        rail.add_css_class("gsa-nav-rail");
        rail.set_widget_name("global-profile-nav-rail");
        rail.set_width_request(240);
        rail.set_hexpand(false);
        rail.set_vexpand(true);

        let rail_top = gtk::Box::new(gtk::Orientation::Vertical, 10);
        rail_top.set_margin_top(12);
        rail_top.set_margin_bottom(12);
        rail_top.set_margin_start(12);
        rail_top.set_margin_end(12);

        let back = gtk::Button::new();
        back.add_css_class("flat");
        back.add_css_class("gsa-rail-back");
        back.set_halign(gtk::Align::Start);
        let back_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        back_row.append(&gtk::Image::from_icon_name("go-previous-symbolic"));
        let back_lbl = label("Library", "body");
        back_lbl.set_wrap(false);
        back_row.append(&back_lbl);
        back.set_child(Some(&back_row));
        back.set_widget_name("global-profile-back");
        back.set_tooltip_text(Some("Back to Game library (Esc / Alt+Left)"));
        back.update_property(&[Property::Label("Back to Game library")]);
        {
            let cb = on_back_rc;
            back.connect_clicked(move |_| cb());
        }
        rail_top.append(&back);

        let rail_id = gtk::Box::new(gtk::Orientation::Vertical, 2);
        rail_id.set_margin_start(4);
        rail_id.set_margin_end(4);
        rail_id.append(&heading("Global Profile", "title-4", 2));
        rail_id.append(&label(
            "Baseline settings inherited by all gsa-run games",
            "metadata",
        ));
        rail_top.append(&rail_id);
        rail.append(&rail_top);

        let rail_sep_top = gtk::Separator::new(gtk::Orientation::Horizontal);
        rail.append(&rail_sep_top);

        let rail_nav = gtk::Box::new(gtk::Orientation::Vertical, 4);
        rail_nav.set_margin_top(10);
        rail_nav.set_margin_bottom(10);
        rail_nav.set_margin_start(10);
        rail_nav.set_margin_end(10);
        rail_nav.set_vexpand(true);

        let (nav_tweaks_btn, nav_tweaks_badge) = build_rail_nav_item(
            "preferences-system-symbolic",
            "Tweaks Profile",
            "global-nav-tweaks",
        );
        let (nav_gamescope_btn, nav_gamescope_dot) = build_rail_nav_dot_item(
            "video-display-symbolic",
            "Gamescope Config",
            "global-nav-gamescope",
        );
        nav_tweaks_btn.add_css_class("gsa-rail-item-active");
        {
            let st = content_stack.clone();
            nav_tweaks_btn.connect_clicked(move |_| st.set_visible_child_name("tweaks"));
        }
        {
            let st = content_stack.clone();
            nav_gamescope_btn.connect_clicked(move |_| st.set_visible_child_name("gamescope"));
        }
        rail_nav.append(&nav_tweaks_btn);
        rail_nav.append(&nav_gamescope_btn);
        rail.append(&rail_nav);

        let rail_sep_bot = gtk::Separator::new(gtk::Orientation::Horizontal);
        rail.append(&rail_sep_bot);

        let rail_bottom = gtk::Box::new(gtk::Orientation::Vertical, 8);
        rail_bottom.set_margin_top(10);
        rail_bottom.set_margin_bottom(12);
        rail_bottom.set_margin_start(12);
        rail_bottom.set_margin_end(12);

        let active_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        active_row.set_widget_name("global-rail-profile-active-row");
        let active_lbl = label("Profile active", "body");
        active_lbl.set_wrap(false);
        active_lbl.set_hexpand(true);
        active_lbl.set_valign(gtk::Align::Center);
        active_row.append(&active_lbl);

        let profile_active_switch = gtk::Switch::new();
        profile_active_switch.set_active(true);
        profile_active_switch.set_valign(gtk::Align::Center);
        profile_active_switch.set_widget_name("global-rail-profile-active-switch");
        profile_active_switch.update_property(&[Property::Label(
            "Apply Global GSA launch profile to all games",
        )]);
        profile_active_switch.set_tooltip_text(Some(
            "Pause or resume the Global Launch Profile without deleting your saved defaults",
        ));
        active_row.append(&profile_active_switch);
        rail_bottom.append(&active_row);

        let rail_footer = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let footer_hint = label("Shared defaults for all gsa-run games", "metadata");
        footer_hint.set_hexpand(true);
        footer_hint.set_valign(gtk::Align::Center);
        rail_footer.append(&footer_hint);
        rail_bottom.append(&rail_footer);
        rail.append(&rail_bottom);

        let unapplied_rec_count = Rc::new(Cell::new(0usize));
        let staged_count = Rc::new(Cell::new(0usize));
        let suppress_active = Rc::new(Cell::new(false));
        let active_in_flight = Rc::new(Cell::new(false));

        // Keep rail & narrow More popover Profile active switches synced
        profile_active_switch
            .bind_property("active", &more_active_switch, "active")
            .bidirectional()
            .sync_create()
            .build();
        profile_active_switch
            .bind_property("sensitive", &more_active_switch, "sensitive")
            .sync_create()
            .build();

        let sync_rail_fn: Rc<dyn Fn()> = {
            let badge_w = nav_tweaks_badge.downgrade();
            let dot_w = nav_gamescope_dot.downgrade();
            let sw_w = profile_active_switch.downgrade();
            let sup = suppress_active.clone();
            let in_flight = active_in_flight.clone();
            let sum_rc = last_summary.clone();
            let rec_c = unapplied_rec_count.clone();
            let staged_c = staged_count.clone();
            Rc::new(move || {
                let saved_global = GsaProfileStore::from_environment()
                    .and_then(|s| s.load_global())
                    .ok()
                    .flatten();
                let unapplied = sum_rc.borrow().unapplied_items(saved_global.as_ref()).len();
                rec_c.set(unapplied);
                if let Some(badge) = badge_w.upgrade() {
                    sync_global_tweaks_badge(&badge, staged_c.get(), unapplied);
                }
                let gs_active = saved_global.as_ref().is_some_and(|p| {
                    p.enabled
                        && p.gamescope
                            .as_ref()
                            .is_some_and(|g| g.enabled == Some(true))
                });
                if let Some(dot) = dot_w.upgrade() {
                    dot.set_visible(gs_active);
                }
                if !in_flight.get()
                    && let Some(sw) = sw_w.upgrade()
                {
                    let enabled = saved_global.as_ref().is_none_or(|p| p.enabled);
                    sup.set(true);
                    sw.set_active(enabled);
                    sw.set_state(enabled);
                    sup.set(false);
                }
            })
        };
        sync_rail_slot.replace(Some(sync_rail_fn.clone()));

        {
            let sup = suppress_active.clone();
            let in_flight = active_in_flight.clone();
            let tw_act = tweaks.clone();
            let on_saved_act = on_saved_cb.clone();
            let sync_act = sync_rail_fn.clone();
            profile_active_switch.connect_state_set(move |switch, active| {
                if sup.get() || in_flight.get() {
                    return glib::Propagation::Proceed;
                }
                let review_ctx = StagedReviewContext {
                    launcher: "All launchers".into(),
                    game_title: None,
                    game_key: None,
                    lookup: None,
                    launcher_target: None,
                    gsa_wrapper_active: true,
                    setup_label: None,
                    setup_command: None,
                    setup_note: None,
                };
                let change_set = ProfileChangeSet::from_ops(
                    &review_ctx,
                    vec![ApplyOperation::SetProfileEnabled { enabled: active }],
                    vec![],
                );
                let summary = if active {
                    "Global Launch Profile resumed".to_owned()
                } else {
                    "Global Launch Profile paused".to_owned()
                };

                in_flight.set(true);
                switch.set_sensitive(false);
                let sw_w = switch.downgrade();
                let sup_done = sup.clone();
                let flight_done = in_flight.clone();
                let tw_done = tw_act.clone();
                let cb_done = on_saved_act.clone();
                let sync_done = sync_act.clone();

                apply_profile_dialog::apply_change_set_direct(
                    switch,
                    change_set,
                    summary,
                    move |res| {
                        flight_done.set(false);
                        if let Some(s) = sw_w.upgrade() {
                            s.set_sensitive(true);
                        }
                        let actual = GsaProfileStore::from_environment()
                            .and_then(|st| st.load_global())
                            .ok()
                            .flatten()
                            .is_none_or(|p| p.enabled);
                        if let Some(s) = sw_w.upgrade() {
                            sup_done.set(true);
                            s.set_active(actual);
                            s.set_state(actual);
                            sup_done.set(false);
                            if let Err(err) = res {
                                show_toast(
                                    &s,
                                    &format!("Could not update global profile state: {err}"),
                                );
                                return;
                            }
                        } else if res.is_err() {
                            return;
                        }
                        tw_done.reload_from_store();
                        sync_done();
                        cb_done(ApplyDialogOutcome::default());
                    },
                );
                glib::Propagation::Stop
            });
        }

        {
            let badge_w = nav_tweaks_badge.downgrade();
            let rec_c = unapplied_rec_count.clone();
            let staged_c = staged_count.clone();
            tweaks.set_on_pending_changed(move |staged| {
                staged_c.set(staged);
                if let Some(badge) = badge_w.upgrade() {
                    sync_global_tweaks_badge(&badge, staged, rec_c.get());
                }
            });
        }

        // Sync rail active pill whenever stack switches (click or Ctrl+1 / Ctrl+2)
        {
            let tw_btn = nav_tweaks_btn.clone();
            let gs_btn = nav_gamescope_btn.clone();
            content_stack.connect_visible_child_name_notify(move |stack| {
                let is_gs = stack.visible_child_name().as_deref() == Some("gamescope");
                if is_gs {
                    tw_btn.remove_css_class("gsa-rail-item-active");
                    gs_btn.add_css_class("gsa-rail-item-active");
                } else {
                    gs_btn.remove_css_class("gsa-rail-item-active");
                    tw_btn.add_css_class("gsa-rail-item-active");
                }
            });
        }

        // Bottom ViewSwitcherBar for narrow viewports only
        let compact_switcher_bar = adw::ViewSwitcherBar::builder()
            .stack(&content_stack)
            .reveal(false)
            .visible(false)
            .build();
        compact_switcher_bar.set_widget_name("global-profile-switcher-bar");

        let main_row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        main_row.set_hexpand(true);
        main_row.set_vexpand(true);
        main_row.append(&rail);
        main_row.append(&content_stack);

        // Responsive breakpoints: collapse rail on narrow screens (< 760sp) and enable 2-col catalog on wide (>= 1080sp)
        let bp_bin = adw::BreakpointBin::builder()
            .width_request(320)
            .height_request(200)
            .hexpand(true)
            .vexpand(true)
            .child(&main_row)
            .build();
        let narrow_bp = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            760.0,
            adw::LengthUnit::Sp,
        ));
        narrow_bp.add_setter(&rail, "visible", Some(&false.to_value()));
        narrow_bp.add_setter(&compact_back, "visible", Some(&true.to_value()));
        narrow_bp.add_setter(&compact_title, "visible", Some(&true.to_value()));
        narrow_bp.add_setter(&compact_switcher_bar, "visible", Some(&true.to_value()));
        narrow_bp.add_setter(&compact_switcher_bar, "reveal", Some(&true.to_value()));
        bp_bin.add_breakpoint(narrow_bp);

        let wide_bp = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MinWidth,
            1160.0,
            adw::LengthUnit::Sp,
        ));
        bp_bin.add_breakpoint(wide_bp.clone());
        {
            let tw = tweaks.clone();
            let bp_w = bp_bin.downgrade();
            bp_bin.connect_current_breakpoint_notify(move |bin| {
                let is_wide = bin.current_breakpoint().as_ref() == Some(&wide_bp);
                let tw_idle = tw.clone();
                let bp_check = bp_w.clone();
                gtk::glib::idle_add_local_once(move || {
                    if bp_check.upgrade().is_some_and(|w| w.is_mapped())
                        && (tw_idle.root.is_mapped() || tw_idle.gamescope_root.is_mapped())
                    {
                        tw_idle.set_two_columns(is_wide);
                    }
                });
            });
        }

        toolbar.set_content(Some(&bp_bin));
        toolbar.add_bottom_bar(&tweaks.pending_bar);
        toolbar.add_bottom_bar(&compact_switcher_bar);

        // Wire More actions
        {
            let tw = tweaks.clone();
            let pop_w = more_popover.downgrade();
            let on_saved_mgr = on_saved_cb.clone();
            let sync_mgr = sync_rail_fn.clone();
            let recs_mgr = recs_card.downgrade();
            let sum_mgr = last_summary.clone();
            let assess_mgr = on_assess_all_rc.clone();
            overrides_btn.connect_clicked(move |btn| {
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
                let tw_reload = tw.clone();
                let on_saved_r = on_saved_mgr.clone();
                let sync_r = sync_mgr.clone();
                let recs_r = recs_mgr.clone();
                let sum_r = sum_mgr.clone();
                let assess_r = assess_mgr.clone();
                let titles = discovered_titles();
                apply_profile_dialog::present_manager_with_titles(
                    btn,
                    None,
                    None,
                    titles,
                    move || {
                        tw_reload.reload_from_store();
                        sync_r();
                        on_saved_r(ApplyDialogOutcome::default());
                        if let Some(card) = recs_r.upgrade() {
                            let sum = sum_r.borrow().clone();
                            render_global_recs_card(&card, &sum, &tw_reload, &assess_r);
                        }
                    },
                );
            });
        }
        {
            let tw = tweaks.clone();
            let pop_w = more_popover.downgrade();
            let on_saved_del = on_saved_cb;
            let sync_del = sync_rail_fn.clone();
            let recs_del = recs_card.downgrade();
            let sum_del = last_summary.clone();
            let assess_del = on_assess_all_rc.clone();
            delete_btn.connect_clicked(move |_btn| {
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
                let dialog = adw::AlertDialog::builder()
                    .heading("Delete Global Launch Profile?")
                    .body("This removes your saved global Tweaks and Gamescope defaults.")
                    .default_response("cancel")
                    .close_response("cancel")
                    .build();
                dialog.add_response("cancel", "Cancel");
                dialog.add_response("delete", "Delete");
                dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);

                let anchor_w = tw.root.downgrade();
                let tw_c = tw.clone();
                let on_saved_c = on_saved_del.clone();
                let sync_c = sync_del.clone();
                let recs_c = recs_del.clone();
                let sum_c = sum_del.clone();
                let assess_c = assess_del.clone();
                let parent = tw.root.clone();
                dialog.choose(Some(&parent), gtk::gio::Cancellable::NONE, move |resp| {
                    if resp != "delete" {
                        return;
                    }
                    let anchor_c = anchor_w.clone();
                    let tw_d = tw_c.clone();
                    let on_saved_d = on_saved_c.clone();
                    let sync_d = sync_c.clone();
                    let recs_d = recs_c.clone();
                    let sum_d = sum_c.clone();
                    let assess_d = assess_c.clone();
                    glib::MainContext::default().spawn_local(async move {
                        let res = gtk::gio::spawn_blocking(|| {
                            let store = GsaProfileStore::from_environment()?;
                            let backup = store.load_global()?;
                            let deleted = store.delete_global()?;
                            Ok::<_, String>((deleted, backup))
                        })
                        .await
                        .unwrap_or_else(|_| Err("Background delete failed.".to_owned()));

                        let Some(anchor) = anchor_c.upgrade() else {
                            return;
                        };
                        match res {
                            Ok((true, backup)) => {
                                tw_d.reload_from_store();
                                sync_d();
                                on_saved_d(ApplyDialogOutcome::default());
                                if let Some(card) = recs_d.upgrade() {
                                    let sum = sum_d.borrow().clone();
                                    render_global_recs_card(&card, &sum, &tw_d, &assess_d);
                                }
                                if let Some(saved_backup) = backup {
                                    let anchor_u = anchor.downgrade();
                                    let tw_u = tw_d.clone();
                                    let on_saved_u = on_saved_d.clone();
                                    let sync_u = sync_d.clone();
                                    let recs_u = recs_d.clone();
                                    let sum_u = sum_d.clone();
                                    let assess_u = assess_d.clone();
                                    show_undo_toast(&anchor, "Deleted global profile", move || {
                                        let restored = saved_backup.clone();
                                        let anchor_r = anchor_u.clone();
                                        let tw_r = tw_u.clone();
                                        let on_saved_r = on_saved_u.clone();
                                        let sync_r = sync_u.clone();
                                        let recs_r = recs_u.clone();
                                        let sum_r = sum_u.clone();
                                        let assess_r = assess_u.clone();
                                        glib::MainContext::default().spawn_local(async move {
                                            let res = gtk::gio::spawn_blocking(move || {
                                                let store = GsaProfileStore::from_environment()?;
                                                store.save_global(&restored)?;
                                                Ok::<_, String>(())
                                            })
                                            .await
                                            .unwrap_or_else(|_| {
                                                Err("Background restore failed.".to_owned())
                                            });
                                            if let Some(a) = anchor_r.upgrade() {
                                                match res {
                                                    Ok(()) => {
                                                        tw_r.reload_from_store();
                                                        sync_r();
                                                        on_saved_r(ApplyDialogOutcome::default());
                                                        if let Some(card) = recs_r.upgrade() {
                                                            let sum = sum_r.borrow().clone();
                                                            render_global_recs_card(
                                                                &card, &sum, &tw_r, &assess_r,
                                                            );
                                                        }
                                                        show_toast(&a, "Restored global profile");
                                                    }
                                                    Err(err) => {
                                                        show_toast(
                                                            &a,
                                                            &format!("Could not restore: {err}"),
                                                        );
                                                    }
                                                }
                                            }
                                        });
                                    });
                                } else {
                                    show_toast(&anchor, "Deleted global profile");
                                }
                            }
                            Ok((false, _)) => {
                                show_toast(&anchor, "No global profile saved");
                            }
                            Err(err) => {
                                show_toast(
                                    &anchor,
                                    &format!("Could not delete global profile: {err}"),
                                );
                            }
                        }
                    });
                });
            });
        }

        let page = adw::NavigationPage::builder()
            .title("Global Launch Profile")
            .tag("global-profile")
            .child(&toolbar)
            .build();

        Self {
            page,
            tweaks,
            content_stack,
            nav_tweaks_btn,
            nav_gamescope_btn,
            nav_tweaks_badge,
            nav_gamescope_dot,
            profile_active_switch,
            suppress_active,
            active_in_flight,
            unapplied_rec_count,
            staged_count,
            readiness_title,
            readiness_detail,
            recs_card,
            last_summary,
            on_assess_all: on_assess_all_rc,
        }
    }

    pub fn select_tab(&self, tab: GlobalProfileTab) {
        match tab {
            GlobalProfileTab::Tweaks => {
                self.content_stack.set_visible_child_name("tweaks");
                self.nav_gamescope_btn
                    .remove_css_class("gsa-rail-item-active");
                self.nav_tweaks_btn.add_css_class("gsa-rail-item-active");
            }
            GlobalProfileTab::Gamescope => {
                self.content_stack.set_visible_child_name("gamescope");
                self.nav_tweaks_btn.remove_css_class("gsa-rail-item-active");
                self.nav_gamescope_btn.add_css_class("gsa-rail-item-active");
            }
        }
    }

    pub fn refresh(
        &self,
        host_relevance: RelevanceContext,
        host_summary: Option<String>,
        host_gpus: Vec<DiscoveredGpuOption>,
        host_wrappers: Option<HostWrappersDiagnostic>,
        global_advice: GlobalAdviceSummary,
        initial_filter: CatalogFilter,
    ) {
        let gsa_cmd_display = display_compact_command(&resolve_gsa_run_command());
        self.readiness_title
            .set_label(&format!("gsa-run wrapper command: {gsa_cmd_display}"));
        if let Some(summary) = host_summary {
            self.readiness_detail.set_label(&format!(
                "{summary} · Steam uses {gsa_cmd_display} %command%; Lutris, Heroic, and Faugus can enable gsa-run automatically."
            ));
        } else {
            self.readiness_detail.set_label(
                "Run Assess all from the Game Library to populate host GPU & global tweak hints. Steam uses gsa-run %command%; Lutris, Heroic, and Faugus can enable gsa-run automatically.",
            );
        }

        let saved_global = GsaProfileStore::from_environment()
            .and_then(|s| s.load_global())
            .ok()
            .flatten();
        let unapplied_count = global_advice.unapplied_items(saved_global.as_ref()).len();
        self.unapplied_rec_count.set(unapplied_count);
        sync_global_tweaks_badge(
            &self.nav_tweaks_badge,
            self.staged_count.get(),
            unapplied_count,
        );
        if !self.active_in_flight.get() {
            let enabled = saved_global.as_ref().is_none_or(|p| p.enabled);
            self.suppress_active.set(true);
            self.profile_active_switch.set_active(enabled);
            self.profile_active_switch.set_state(enabled);
            self.suppress_active.set(false);
        }
        let gs_active = saved_global.as_ref().is_some_and(|p| {
            p.enabled
                && p.gamescope
                    .as_ref()
                    .is_some_and(|g| g.enabled == Some(true))
        });
        self.nav_gamescope_dot.set_visible(gs_active);

        *self.last_summary.borrow_mut() = global_advice.clone();
        self.tweaks.set_context(TweaksContext {
            is_global_page: true,
            initial_filter,
            relevance: host_relevance,
            gpus: host_gpus,
            host_wrappers,
            advice_by_id: global_advice.advice_by_id.clone(),
            ..Default::default()
        });
        render_global_recs_card(
            &self.recs_card,
            &global_advice,
            &self.tweaks,
            &self.on_assess_all,
        );
    }
}

fn sync_global_tweaks_badge(badge: &gtk::Label, staged: usize, unapplied: usize) {
    if staged > 0 {
        badge.set_label(&staged.to_string());
        badge.add_css_class("gsa-rail-badge-staged");
        badge.set_tooltip_text(Some(&format!(
            "{staged} unsaved staged change{}",
            if staged == 1 { "" } else { "s" }
        )));
        badge.set_visible(true);
    } else if unapplied > 0 {
        badge.set_label(&unapplied.to_string());
        badge.remove_css_class("gsa-rail-badge-staged");
        badge.set_tooltip_text(Some(&format!(
            "{unapplied} recommended global tweak{}",
            if unapplied == 1 { "" } else { "s" }
        )));
        badge.set_visible(true);
    } else {
        badge.remove_css_class("gsa-rail-badge-staged");
        badge.set_tooltip_text(None);
        badge.set_visible(false);
    }
}

fn build_rail_nav_item(
    icon_name: &str,
    text: &str,
    widget_name: &str,
) -> (gtk::Button, gtk::Label) {
    let btn = gtk::Button::new();
    btn.add_css_class("flat");
    btn.add_css_class("gsa-rail-item");
    btn.set_widget_name(widget_name);
    btn.update_property(&[Property::Label(text)]);

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let icon = gtk::Image::from_icon_name(icon_name);
    icon.set_pixel_size(16);
    row.append(&icon);
    let lbl = label(text, "body");
    lbl.set_wrap(false);
    lbl.set_hexpand(true);
    row.append(&lbl);
    let badge = gtk::Label::new(None);
    badge.add_css_class("gsa-rail-badge");
    badge.set_valign(gtk::Align::Center);
    badge.set_visible(false);
    row.append(&badge);
    btn.set_child(Some(&row));
    (btn, badge)
}

fn build_rail_nav_dot_item(
    icon_name: &str,
    text: &str,
    widget_name: &str,
) -> (gtk::Button, gtk::Box) {
    let btn = gtk::Button::new();
    btn.add_css_class("flat");
    btn.add_css_class("gsa-rail-item");
    btn.set_widget_name(widget_name);
    btn.update_property(&[Property::Label(text)]);

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let icon = gtk::Image::from_icon_name(icon_name);
    icon.set_pixel_size(16);
    row.append(&icon);
    let lbl = label(text, "body");
    lbl.set_wrap(false);
    lbl.set_hexpand(true);
    row.append(&lbl);
    let dot_wrap = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    dot_wrap.set_valign(gtk::Align::Center);
    let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    dot.add_css_class("gsa-rail-green-dot");
    dot.set_size_request(7, 7);
    dot.set_valign(gtk::Align::Center);
    dot_wrap.append(&dot);
    dot_wrap.set_visible(false);
    row.append(&dot_wrap);
    btn.set_child(Some(&row));
    (btn, dot_wrap)
}

fn render_global_recs_card(
    container: &gtk::Box,
    summary: &GlobalAdviceSummary,
    tweaks: &TweaksView,
    on_assess_all: &Rc<dyn Fn()>,
) {
    clear(container);
    let saved_global = GsaProfileStore::from_environment()
        .and_then(|s| s.load_global())
        .ok()
        .flatten();

    if summary.assessed_games == 0 {
        let card = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        card.add_css_class("card");
        card.add_css_class("gsa-global-recs-card");
        card.set_widget_name("global-recs-needs-assess");
        let text = gtk::Box::new(gtk::Orientation::Vertical, 3);
        text.set_hexpand(true);
        text.append(&heading(
            "Global recommendations require an assessment",
            "heading",
            2,
        ));
        text.append(&label(
            "Run Assess all from the Game Library so GSA can inspect your hardware and games to suggest shared baseline tweaks here.",
            "metadata",
        ));
        card.append(&text);

        let assess_btn = gtk::Button::with_label("Assess all games");
        assess_btn.add_css_class("suggested-action");
        assess_btn.set_valign(gtk::Align::Center);
        assess_btn.set_widget_name("global-recs-run-assess-all");
        let cb = on_assess_all.clone();
        assess_btn.connect_clicked(move |_| cb());
        card.append(&assess_btn);
        container.append(&card);
        return;
    }

    let unapplied = summary.unapplied_items(saved_global.as_ref());
    if unapplied.is_empty() {
        let card = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        card.add_css_class("gsa-status-strip");
        card.add_css_class("gsa-active");
        card.set_widget_name("global-recs-up-to-date");
        let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        text.set_hexpand(true);
        let assessed = summary.assessed_games;
        let noun = if assessed == 1 { "game" } else { "games" };
        text.append(&label("Global profile up to date", "heading"));
        text.append(&label(
            &format!(
                "Matches all host-wide recommendations detected across {assessed} assessed {noun}."
            ),
            "metadata",
        ));
        card.append(&text);
        container.append(&card);
        return;
    }

    let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    card.add_css_class("card");
    card.add_css_class("gsa-global-recs-card");
    card.add_css_class("gsa-global-recs-ready");
    card.set_widget_name("global-recs-ready");

    let head = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let head_text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    head_text.set_hexpand(true);
    head_text.append(&heading(
        &format!("Recommended for Global Profile ({})", unapplied.len()),
        "heading",
        2,
    ));
    let assessed = summary.assessed_games;
    let total = summary.total_games.max(assessed);
    head_text.append(&label(
        &format!(
            "Host-wide settings detected across {assessed} of {total} assessed games. Stage them to apply once for every gsa-run game."
        ),
        "metadata",
    ));
    head.append(&head_text);

    let stage_all_btn = gtk::Button::with_label("Stage all recommended");
    stage_all_btn.add_css_class("suggested-action");
    stage_all_btn.set_valign(gtk::Align::Center);
    stage_all_btn.set_widget_name("global-recs-stage-all");
    let items_to_stage: Vec<_> = unapplied.iter().map(|agg| agg.item.clone()).collect();
    let tw_stage = tweaks.clone();
    stage_all_btn.connect_clicked(move |btn| {
        let count = tw_stage.stage_recommended(&items_to_stage);
        if count > 0 {
            show_toast(
                btn,
                &format!("Staged {count} global recommendations — click Apply Changes below"),
            );
        } else {
            show_toast(
                btn,
                "All global recommendations are already staged or active",
            );
        }
    });
    head.append(&stage_all_btn);
    card.append(&head);

    let list = gtk::Box::new(gtk::Orientation::Vertical, 6);
    for agg in &unapplied {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        row.add_css_class("gsa-global-rec-row");
        let left = gtk::Box::new(gtk::Orientation::Vertical, 2);
        left.set_hexpand(true);
        let top_line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        top_line.append(&label(&agg.headline, "gsa-setting-title"));
        let val_str = match &agg.item.value {
            Some(v) => format!("{}={v}", agg.item.name),
            None => agg.item.name.clone(),
        };
        let key_chip = label(&val_str, "gsa-tweak-micro-chip");
        key_chip.add_css_class("gsa-accent");
        key_chip.set_valign(gtk::Align::Center);
        top_line.append(&key_chip);
        let count_noun = if agg.game_count == 1 { "game" } else { "games" };
        let count_lbl = label(&format!("{} {count_noun}", agg.game_count), "metadata");
        count_lbl.set_valign(gtk::Align::Center);
        top_line.append(&count_lbl);
        left.append(&top_line);
        if !agg.reason.is_empty() {
            left.append(&label(&agg.reason, "metadata"));
        }
        row.append(&left);

        let stage_one = gtk::Button::with_label("Stage");
        stage_one.add_css_class("flat");
        stage_one.add_css_class("gsa-action-btn");
        stage_one.set_valign(gtk::Align::Center);
        let tw_one = tweaks.clone();
        let item_one = agg.item.clone();
        stage_one.connect_clicked(move |btn| {
            if tw_one.stage_single_item(&item_one) {
                show_toast(
                    btn,
                    &format!(
                        "Staged {} — click Apply Changes below to save",
                        item_one.name
                    ),
                );
            } else {
                show_toast(
                    btn,
                    &format!("{} is already staged or active", item_one.name),
                );
            }
        });
        row.append(&stage_one);
        list.append(&row);
    }
    card.append(&list);
    container.append(&card);
}
