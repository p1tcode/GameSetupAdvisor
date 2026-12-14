//! Option A Left Navigation Rail for the Game Workspace.
//!
//! Keeps navigation out of the top window title bar, puts the 4 workspace tabs
//! (`Advice`, `Tweaks`, `Gamescope`, `Diagnostics`) in a calm dedicated rail, and
//! pins `gsa-run` status, an always-live per-game **Gamescope** toggle (available
//! before or after Assess), and the primary **Assess Setup** button at the bottom.
use super::{
    apply_profile_dialog::{self, ProfileChangeSet, StagedReviewContext},
    label,
    library_view::covers::{CoverCache, CoverSlot},
    profile_switch::ProfileSwitchGuard,
    show_toast,
};
use adw::prelude::*;
use gsa_collect::launcher_setup::LauncherTarget;
use gsa_launch::launch_profile::{ApplyOperation, GsaLookupEntry, GsaProfileStore};
use gsa_workspace::InstallationView;
use gtk::{accessible::Property, glib};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Clone, Default)]
struct ActiveGameCtx {
    game_key: String,
    game_title: String,
    launcher: String,
    wrapper_active: bool,
    editable_native: bool,
    lookup: Option<GsaLookupEntry>,
    launcher_target: Option<LauncherTarget>,
}

pub(super) struct WorkspaceRail {
    pub root: gtk::Box,
    pub back_btn: gtk::Button,
    pub assess_btn: gtk::Button,
    cover: CoverSlot,
    cover_cache: Rc<RefCell<CoverCache>>,
    title_lbl: gtk::Label,
    subtitle_lbl: gtk::Label,
    advice_badge: gtk::Label,
    tweaks_badge: gtk::Label,
    gamescope_on_wrap: gtk::Box,
    gsa_dot: gtk::Box,
    gsa_status_lbl: gtk::Label,
    profile_active_row: gtk::Box,
    profile_active_switch: gtk::Switch,
    active_guard: ProfileSwitchGuard,
    gamescope_row: gtk::Box,
    gamescope_switch: gtk::Switch,
    gs_guard: ProfileSwitchGuard,
    profile_refresh_seq: Rc<Cell<u64>>,
    gs_refresh_seq: Rc<Cell<u64>>,
    game_ctx: Rc<RefCell<Option<ActiveGameCtx>>>,
}

impl WorkspaceRail {
    pub fn new(
        stack: &adw::ViewStack,
        on_back: impl Fn() + 'static,
        on_assess: impl Fn() + 'static,
        on_gamescope_saved: impl Fn(Option<(&str, bool)>) + 'static,
        on_profile_active_saved: impl Fn(Option<&str>) + 'static,
    ) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.add_css_class("gsa-nav-rail");
        root.set_widget_name("workspace-nav-rail");
        root.set_width_request(240);
        root.set_hexpand(false);
        root.set_vexpand(true);

        // ── Top: Back to Library + Game cover & title ─────────────────────────
        let top = gtk::Box::new(gtk::Orientation::Vertical, 12);
        top.set_margin_top(12);
        top.set_margin_bottom(14);
        top.set_margin_start(12);
        top.set_margin_end(12);

        let back_btn = gtk::Button::new();
        back_btn.add_css_class("flat");
        back_btn.add_css_class("gsa-rail-back");
        back_btn.set_halign(gtk::Align::Start);
        back_btn.set_widget_name("rail-back-button");
        back_btn.set_tooltip_text(Some("Back to Game library (Esc / Alt+Left)"));
        back_btn.update_property(&[Property::Label("Library")]);
        let back_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        back_row.append(&gtk::Image::from_icon_name("go-previous-symbolic"));
        let back_lbl = label("Library", "body");
        back_lbl.set_wrap(false);
        back_row.append(&back_lbl);
        back_btn.set_child(Some(&back_row));
        back_btn.connect_clicked(move |_| on_back());
        top.append(&back_btn);

        let identity = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        identity.set_margin_start(2);
        identity.set_margin_end(2);

        let cover = CoverSlot::new_compact(46, 62);
        let cover_cache = Rc::new(RefCell::new(CoverCache::default()));
        identity.append(&cover.box_);

        let id_text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        id_text.set_hexpand(true);
        id_text.set_valign(gtk::Align::Center);
        let title_lbl = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .lines(2)
            .max_width_chars(18)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        title_lbl.add_css_class("gsa-rail-game-title");
        id_text.append(&title_lbl);

        let subtitle_lbl = gtk::Label::builder()
            .xalign(0.0)
            .single_line_mode(true)
            .max_width_chars(20)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        subtitle_lbl.add_css_class("metadata");
        id_text.append(&subtitle_lbl);
        identity.append(&id_text);
        top.append(&identity);
        root.append(&top);

        root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        // ── Middle: ONLY the 4 clean workspace tabs ───────────────────────────
        let nav_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
        nav_box.set_margin_top(12);
        nav_box.set_margin_bottom(12);
        nav_box.set_margin_start(10);
        nav_box.set_margin_end(10);
        nav_box.set_vexpand(true);

        let (advice_btn, advice_badge) = build_nav_badge_item(
            "dialog-information-symbolic",
            "Advice",
            "workspace-nav-advice",
        );
        let (tweaks_btn, tweaks_badge) = build_nav_badge_item(
            "preferences-system-symbolic",
            "Tweaks",
            "workspace-nav-tweaks",
        );
        tweaks_badge.add_css_class("gsa-rail-badge-staged");
        tweaks_badge.set_widget_name("workspace-nav-tweaks-badge");
        let (gamescope_btn, gamescope_on_wrap) = build_nav_gamescope_item(
            "video-display-symbolic",
            "Gamescope",
            "workspace-nav-gamescope",
        );
        let (diag_btn, _) = build_nav_badge_item(
            "document-properties-symbolic",
            "Diagnostics",
            "workspace-nav-diagnostics",
        );

        let nav_buttons: [(&'static str, gtk::Button); 4] = [
            ("advice", advice_btn),
            ("tweaks", tweaks_btn),
            ("gamescope", gamescope_btn),
            ("diagnostics", diag_btn),
        ];
        nav_buttons[0].1.add_css_class("gsa-rail-item-active");

        for (tab_name, btn) in &nav_buttons {
            let st = stack.clone();
            let name = *tab_name;
            btn.connect_clicked(move |_| st.set_visible_child_name(name));
            nav_box.append(btn);
        }

        // Keep active rail highlight synced whenever the stack changes (clicks or Ctrl+1..4)
        {
            let btns: Vec<(&'static str, glib::WeakRef<gtk::Button>)> = nav_buttons
                .iter()
                .map(|(n, b)| (*n, b.downgrade()))
                .collect();
            stack.connect_visible_child_name_notify(move |st| {
                let current = st.visible_child_name();
                let current = current.as_deref().unwrap_or("advice");
                for (name, weak_btn) in &btns {
                    if let Some(b) = weak_btn.upgrade() {
                        if *name == current {
                            b.add_css_class("gsa-rail-item-active");
                        } else {
                            b.remove_css_class("gsa-rail-item-active");
                        }
                    }
                }
            });
        }
        root.append(&nav_box);

        root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        // ── Bottom: Pinned quick controls (always live before or after Assess) ─
        let bottom = gtk::Box::new(gtk::Orientation::Vertical, 10);
        bottom.set_margin_top(12);
        bottom.set_margin_bottom(14);
        bottom.set_margin_start(12);
        bottom.set_margin_end(12);

        // Row 1: gsa-run status
        let gsa_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        gsa_row.set_widget_name("rail-gsa-status");
        gsa_row.set_margin_start(2);
        gsa_row.set_margin_end(2);
        let gsa_dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        gsa_dot.set_size_request(8, 8);
        gsa_dot.set_valign(gtk::Align::Center);
        gsa_dot.add_css_class("gsa-rail-muted-dot");
        gsa_row.append(&gsa_dot);
        let gsa_status_lbl = label("gsa-run status", "caption");
        gsa_status_lbl.set_wrap(false);
        gsa_status_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
        gsa_status_lbl.set_hexpand(true);
        gsa_row.append(&gsa_status_lbl);
        bottom.append(&gsa_row);

        // Row 2: Always-live per-game Profile active toggle
        let profile_active_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        profile_active_row.set_widget_name("rail-profile-active-row");
        profile_active_row.set_margin_start(2);
        profile_active_row.set_margin_end(2);
        let pa_lbl = label("Profile active", "body");
        pa_lbl.set_wrap(false);
        pa_lbl.set_hexpand(true);
        pa_lbl.set_valign(gtk::Align::Center);
        profile_active_row.append(&pa_lbl);

        let profile_active_switch = gtk::Switch::new();
        profile_active_switch.set_active(true);
        profile_active_switch.set_valign(gtk::Align::Center);
        profile_active_switch.set_widget_name("rail-profile-active-switch");
        profile_active_switch
            .update_property(&[Property::Label("Apply GSA launch profile for this game")]);
        profile_active_switch.set_tooltip_text(Some(
            "Pause or resume this game's GSA launch profile without deleting its saved tweaks",
        ));
        profile_active_row.append(&profile_active_switch);
        bottom.append(&profile_active_row);

        // Row 3: Always-live per-game Gamescope switch (no Assess required!)
        let gamescope_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        gamescope_row.set_widget_name("gsa-gamescope-quick-card");
        gamescope_row.set_margin_start(2);
        gamescope_row.set_margin_end(2);
        let gs_lbl = label("Gamescope", "body");
        gs_lbl.set_wrap(false);
        gs_lbl.set_hexpand(true);
        gs_lbl.set_valign(gtk::Align::Center);
        gamescope_row.append(&gs_lbl);

        let gamescope_switch = gtk::Switch::new();
        gamescope_switch.set_valign(gtk::Align::Center);
        gamescope_switch.set_widget_name("gsa-gamescope-quick-switch");
        gamescope_switch.update_property(&[Property::Label("Enable Gamescope for this game")]);
        gamescope_switch.set_tooltip_text(Some(
            "Turn Gamescope ON or OFF for this game (inherits Global Gamescope defaults — no Assess needed)",
        ));
        gamescope_row.append(&gamescope_switch);
        bottom.append(&gamescope_row);

        // Row 3: Assess primary action button
        let assess_btn = gtk::Button::with_label("Assess");
        assess_btn.set_widget_name("rail-assess-button");
        assess_btn.add_css_class("suggested-action");
        assess_btn.set_hexpand(true);
        assess_btn.connect_clicked(move |_| on_assess());
        bottom.append(&assess_btn);

        root.append(&bottom);

        let active_guard = ProfileSwitchGuard::new();
        let gs_guard = ProfileSwitchGuard::new();
        let profile_refresh_seq: Rc<Cell<u64>> = Rc::new(Cell::new(0));
        let gs_refresh_seq: Rc<Cell<u64>> = Rc::new(Cell::new(0));
        let game_ctx: Rc<RefCell<Option<ActiveGameCtx>>> = Rc::new(RefCell::new(None));

        // Wire always-live Profile active toggle
        {
            let guard = active_guard.clone();
            let seq_rc = profile_refresh_seq.clone();
            let ctx_rc = game_ctx.clone();
            let on_saved_cb = Rc::new(on_profile_active_saved);
            profile_active_switch.connect_state_set(move |switch, active| {
                if guard.is_suppressed() {
                    return glib::Propagation::Proceed;
                }
                let Some(ctx) = ctx_rc.borrow().clone() else {
                    return glib::Propagation::Stop;
                };
                if !ctx.editable_native {
                    return glib::Propagation::Stop;
                }
                if guard.is_in_flight_for(&ctx.game_key) {
                    return glib::Propagation::Proceed;
                }
                let op = ApplyOperation::SetProfileEnabled { enabled: active };
                let review_ctx = StagedReviewContext {
                    launcher: ctx.launcher.clone(),
                    game_title: Some(ctx.game_title.clone()),
                    game_key: Some(ctx.game_key.clone()),
                    lookup: ctx.lookup.clone(),
                    launcher_target: ctx.launcher_target.clone(),
                    gsa_wrapper_active: ctx.wrapper_active,
                    setup_label: None,
                    setup_command: None,
                    setup_note: None,
                };
                let change_set = ProfileChangeSet::from_ops(&review_ctx, vec![], vec![op]);
                let summary = if active {
                    "Resumed GSA profile for this game".to_owned()
                } else {
                    "Paused GSA profile for this game".to_owned()
                };

                let flight_id = guard.begin_flight_for(switch, Some(&ctx.game_key));
                let sw_w = switch.downgrade();
                let guard_done = guard.clone();
                let seq_done = seq_rc.clone();
                let cb_done = on_saved_cb.clone();
                let ctx_done = ctx_rc.clone();
                let saved_key = ctx.game_key.clone();

                apply_profile_dialog::apply_change_set_direct(
                    switch,
                    change_set,
                    summary,
                    move |res| {
                        let guard_cb = guard_done.clone();
                        let seq_cb = seq_done.clone();
                        let cb_done2 = cb_done.clone();
                        let ctx_done2 = ctx_done.clone();
                        let ctx_active = ctx_done.clone();
                        let key_bg = saved_key.clone();
                        let key_check = saved_key.clone();
                        if res.as_ref().is_ok_and(|o| o.is_undo) {
                            let cur_key =
                                ctx_done2.borrow().as_ref().map(|cur| cur.game_key.clone());
                            if let (Some(cur), Some(s)) = (cur_key.as_deref(), sw_w.upgrade()) {
                                spawn_refresh_profile_state(
                                    s.downgrade(),
                                    guard_cb,
                                    seq_cb,
                                    ctx_done2,
                                    cur,
                                );
                            }
                            let still_same = cur_key.as_deref() == Some(key_check.as_str());
                            cb_done2(still_same.then_some(key_check.as_str()));
                            return;
                        }
                        guard_done.finish_with_blocking_read_for(
                            flight_id,
                            sw_w.clone(),
                            res.map(|_| ()),
                            move || ctx_active.borrow().as_ref().map(|cur| cur.game_key.clone()),
                            move || read_game_profile_enabled(&key_bg),
                            move |sw_opt, res, actual| {
                                let cur_key =
                                    ctx_done2.borrow().as_ref().map(|cur| cur.game_key.clone());
                                let still_same = cur_key.as_deref() == Some(key_check.as_str());
                                match res {
                                    Ok(()) => {
                                        if still_same {
                                            if let Some(s) = sw_opt.as_ref() {
                                                guard_cb.set_synced(s, actual);
                                            }
                                        } else if let (Some(cur), Some(s)) =
                                            (cur_key, sw_opt.as_ref())
                                        {
                                            spawn_refresh_profile_state(
                                                s.downgrade(),
                                                guard_cb.clone(),
                                                seq_cb.clone(),
                                                ctx_done2.clone(),
                                                &cur,
                                            );
                                        }
                                        cb_done2(still_same.then_some(key_check.as_str()));
                                    }
                                    Err(err) => {
                                        if let Some(s) = sw_opt.as_ref() {
                                            if still_same {
                                                guard_cb.set_synced(s, actual);
                                            } else if let Some(cur) = cur_key {
                                                spawn_refresh_profile_state(
                                                    s.downgrade(),
                                                    guard_cb.clone(),
                                                    seq_cb.clone(),
                                                    ctx_done2.clone(),
                                                    &cur,
                                                );
                                            }
                                            show_toast(
                                                s,
                                                &format!("Could not update profile state: {err}"),
                                            );
                                        }
                                    }
                                }
                            },
                        );
                    },
                );
                glib::Propagation::Stop
            });
        }

        // Wire always-live Gamescope toggle
        {
            let guard = gs_guard.clone();
            let seq_rc = gs_refresh_seq.clone();
            let ctx_rc = game_ctx.clone();
            let on_wrap_w = gamescope_on_wrap.downgrade();
            let on_saved_cb = Rc::new(on_gamescope_saved);
            gamescope_switch.connect_state_set(move |switch, active| {
                if guard.is_suppressed() {
                    return glib::Propagation::Proceed;
                }
                let Some(ctx) = ctx_rc.borrow().clone() else {
                    return glib::Propagation::Stop;
                };
                if !ctx.editable_native {
                    return glib::Propagation::Stop;
                }
                if guard.is_in_flight_for(&ctx.game_key) {
                    return glib::Propagation::Proceed;
                }

                let flight_id = guard.begin_flight_for(switch, Some(&ctx.game_key));
                let sw_w = switch.downgrade();
                let guard_done = guard.clone();
                let seq_done = seq_rc.clone();
                let wrap_done = on_wrap_w.clone();
                let cb_done = on_saved_cb.clone();
                let ctx_done = ctx_rc.clone();
                let saved_key = ctx.game_key.clone();
                let was_wrapper_active = ctx.wrapper_active;
                let summary = if active {
                    "Enabled Gamescope for this game".to_owned()
                } else {
                    "Disabled Gamescope for this game".to_owned()
                };

                glib::MainContext::default().spawn_local(async move {
                    let key_bg = saved_key.clone();
                    let loaded = gtk::gio::spawn_blocking(move || {
                        let store = GsaProfileStore::from_environment()?;
                        let g_enabled = store
                            .load_global()
                            .ok()
                            .flatten()
                            .filter(|p| p.enabled)
                            .and_then(|p| p.gamescope)
                            .is_some_and(|g| g.enabled == Some(true));
                        let game_profile = store.load_game(&key_bg).ok().flatten();
                        let game_paused = game_profile.as_ref().is_some_and(|p| !p.enabled);
                        let next = game_profile.and_then(|p| p.gamescope).unwrap_or_default();
                        Ok::<_, String>((store, g_enabled, game_paused, next))
                    })
                    .await
                    .unwrap_or_else(|_| Err("Background profile read failed.".to_owned()));

                    let sw_opt = sw_w.upgrade();
                    let cur_key = ctx_done.borrow().as_ref().map(|cur| cur.game_key.clone());
                    if sw_opt.is_none() || cur_key.as_deref() != Some(saved_key.as_str()) {
                        guard_done.end_flight_id(flight_id, cur_key.as_deref(), sw_opt.as_ref());
                        if let (Some(cur), Some(sw)) = (cur_key, sw_opt) {
                            spawn_refresh_gamescope_state(
                                sw.downgrade(),
                                wrap_done.clone(),
                                guard_done.clone(),
                                seq_done.clone(),
                                ctx_done.clone(),
                                &cur,
                            );
                        }
                        return;
                    }
                    let sw = sw_opt.expect("checked above");
                    let (store, g_enabled, game_paused, mut next) = match loaded {
                        Ok(v) => v,
                        Err(_) => {
                            guard_done.end_flight_id(
                                flight_id,
                                Some(saved_key.as_str()),
                                Some(&sw),
                            );
                            guard_done.set_synced(&sw, !active);
                            show_toast(&sw, "Could not open GSA profile directory");
                            return;
                        }
                    };
                    if game_paused {
                        guard_done.end_flight_id(flight_id, Some(saved_key.as_str()), Some(&sw));
                        guard_done.set_synced(&sw, g_enabled);
                        show_toast(
                            &sw,
                            "Resume Profile active for this game before changing Gamescope",
                        );
                        return;
                    }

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
                        launcher: ctx.launcher.clone(),
                        game_title: Some(ctx.game_title.clone()),
                        game_key: Some(ctx.game_key.clone()),
                        lookup: ctx.lookup.clone(),
                        launcher_target: ctx.launcher_target.clone(),
                        gsa_wrapper_active: ctx.wrapper_active,
                        setup_label: None,
                        setup_command: None,
                        setup_note: None,
                    };
                    let change_set = ProfileChangeSet::from_ops(&review_ctx, vec![], vec![op]);

                    apply_profile_dialog::apply_change_set_direct_with_store(
                        store,
                        &sw,
                        change_set,
                        summary,
                        move |res| {
                            let guard_cb = guard_done.clone();
                            let seq_cb = seq_done.clone();
                            let wrap_done2 = wrap_done.clone();
                            let cb_done2 = cb_done.clone();
                            let ctx_done2 = ctx_done.clone();
                            let ctx_active = ctx_done.clone();
                            let key_bg = saved_key.clone();
                            let key_check = saved_key.clone();
                            if res.as_ref().is_ok_and(|o| o.is_undo) {
                                let cur_key =
                                    ctx_done2.borrow().as_ref().map(|cur| cur.game_key.clone());
                                if let (Some(cur), Some(s)) = (cur_key.as_deref(), sw_w.upgrade()) {
                                    spawn_refresh_gamescope_state(
                                        s.downgrade(),
                                        wrap_done2,
                                        guard_cb,
                                        seq_cb,
                                        ctx_done2,
                                        cur,
                                    );
                                }
                                let still_same = cur_key.as_deref() == Some(key_check.as_str());
                                cb_done2(
                                    still_same.then_some((key_check.as_str(), was_wrapper_active)),
                                );
                                return;
                            }
                            guard_done.finish_with_blocking_read_for(
                                flight_id,
                                sw_w.clone(),
                                res.map(|_| ()),
                                move || {
                                    ctx_active.borrow().as_ref().map(|cur| cur.game_key.clone())
                                },
                                move || read_effective_gamescope_enabled(&key_bg),
                                move |sw_opt, res, actual| {
                                    let cur_key =
                                        ctx_done2.borrow().as_ref().map(|cur| cur.game_key.clone());
                                    let still_same = cur_key.as_deref() == Some(key_check.as_str());
                                    match res {
                                        Ok(()) => {
                                            if still_same {
                                                if let Some(s) = sw_opt.as_ref() {
                                                    guard_cb.set_synced(s, actual);
                                                }
                                                if let Some(w) = wrap_done2.upgrade() {
                                                    w.set_visible(actual);
                                                }
                                            } else if let (Some(cur), Some(s)) =
                                                (cur_key, sw_opt.as_ref())
                                            {
                                                spawn_refresh_gamescope_state(
                                                    s.downgrade(),
                                                    wrap_done2.clone(),
                                                    guard_cb.clone(),
                                                    seq_cb.clone(),
                                                    ctx_done2.clone(),
                                                    &cur,
                                                );
                                            }
                                            cb_done2(still_same.then_some((
                                                key_check.as_str(),
                                                was_wrapper_active,
                                            )));
                                        }
                                        Err(err) => {
                                            if let Some(s) = sw_opt.as_ref() {
                                                if still_same {
                                                    guard_cb.set_synced(s, actual);
                                                } else if let Some(cur) = cur_key {
                                                    spawn_refresh_gamescope_state(
                                                        s.downgrade(),
                                                        wrap_done2.clone(),
                                                        guard_cb.clone(),
                                                        seq_cb.clone(),
                                                        ctx_done2.clone(),
                                                        &cur,
                                                    );
                                                }
                                                show_toast(
                                                    s,
                                                    &format!("Could not update Gamescope: {err}"),
                                                );
                                            }
                                        }
                                    }
                                },
                            );
                        },
                    );
                });
                glib::Propagation::Stop
            });
        }

        Self {
            root,
            back_btn,
            assess_btn,
            cover,
            cover_cache,
            title_lbl,
            subtitle_lbl,
            advice_badge,
            tweaks_badge,
            gamescope_on_wrap,
            gsa_dot,
            gsa_status_lbl,
            profile_active_row,
            profile_active_switch,
            active_guard,
            gamescope_row,
            gamescope_switch,
            gs_guard,
            profile_refresh_seq,
            gs_refresh_seq,
            game_ctx,
        }
    }

    pub fn set_tweaks_staged_count(&self, count: usize) {
        if count > 0 {
            self.tweaks_badge.set_label(&count.to_string());
            self.tweaks_badge.set_tooltip_text(Some(&format!(
                "{count} unsaved staged tweak change{}",
                if count == 1 { "" } else { "s" }
            )));
            self.tweaks_badge.set_visible(true);
        } else {
            self.tweaks_badge.set_visible(false);
            self.tweaks_badge.set_tooltip_text(None);
        }
    }

    pub fn bind_game(
        &self,
        installation: &InstallationView,
        subtitle: &str,
        wrapper_active: Option<bool>,
        actionable_count: usize,
        lookup: Option<GsaLookupEntry>,
        launcher_target: Option<LauncherTarget>,
    ) {
        self.title_lbl.set_label(&installation.title);
        self.title_lbl.set_tooltip_text(Some(&installation.title));
        self.subtitle_lbl.set_label(subtitle);
        self.cover.bind(installation, &self.cover_cache);

        if actionable_count > 0 {
            self.advice_badge.set_label(&actionable_count.to_string());
            self.advice_badge.set_visible(true);
        } else {
            self.advice_badge.set_visible(false);
        }

        let is_flatpak = installation.kind.to_ascii_lowercase().contains("flatpak");
        let is_manual = installation.launcher == "Manual"
            || installation.kind.to_ascii_lowercase().contains("manual");
        let editable_native = !is_flatpak && !is_manual;

        // Update gsa-run status indicator
        self.gsa_dot.remove_css_class("gsa-rail-green-dot");
        self.gsa_dot.remove_css_class("gsa-rail-muted-dot");
        self.gsa_status_lbl
            .remove_css_class("gsa-rail-status-active");
        if is_manual || is_flatpak {
            self.gsa_dot.add_css_class("gsa-rail-muted-dot");
            self.gsa_status_lbl.set_label(if is_flatpak {
                "Flatpak · read-only"
            } else {
                "Manual folder"
            });
        } else if wrapper_active == Some(true) {
            self.gsa_dot.add_css_class("gsa-rail-green-dot");
            self.gsa_status_lbl.add_css_class("gsa-rail-status-active");
            self.gsa_status_lbl.set_label("gsa-run active");
        } else if wrapper_active == Some(false) {
            self.gsa_dot.add_css_class("gsa-rail-muted-dot");
            self.gsa_status_lbl.set_label("gsa-run not active");
        } else {
            self.gsa_dot.add_css_class("gsa-rail-muted-dot");
            self.gsa_status_lbl.set_label("gsa-run · unassessed");
        }

        *self.game_ctx.borrow_mut() = Some(ActiveGameCtx {
            game_key: installation.key.clone(),
            game_title: installation.title.clone(),
            launcher: installation.launcher.to_owned(),
            wrapper_active: wrapper_active == Some(true),
            editable_native,
            lookup,
            launcher_target,
        });

        self.profile_active_row.set_visible(editable_native);
        self.gamescope_row.set_visible(editable_native);
        self.profile_active_switch.set_sensitive(
            editable_native && !self.active_guard.is_in_flight_for(&installation.key),
        );
        self.gamescope_switch
            .set_sensitive(editable_native && !self.gs_guard.is_in_flight_for(&installation.key));
        self.refresh_profile_state(&installation.key);
        self.refresh_gamescope_state(&installation.key);
    }

    pub fn set_wrapper_active(&self, active: bool) {
        if let Some(ctx) = self.game_ctx.borrow_mut().as_mut() {
            if !ctx.editable_native {
                return;
            }
            ctx.wrapper_active = active;
        } else {
            return;
        }
        self.gsa_dot.remove_css_class("gsa-rail-green-dot");
        self.gsa_dot.remove_css_class("gsa-rail-muted-dot");
        self.gsa_status_lbl
            .remove_css_class("gsa-rail-status-active");
        if active {
            self.gsa_dot.add_css_class("gsa-rail-green-dot");
            self.gsa_status_lbl.add_css_class("gsa-rail-status-active");
            self.gsa_status_lbl.set_label("gsa-run active");
        } else {
            self.gsa_dot.add_css_class("gsa-rail-muted-dot");
            self.gsa_status_lbl.set_label("gsa-run not active");
        }
    }

    pub fn profile_active_row(&self) -> &gtk::Box {
        &self.profile_active_row
    }

    pub fn profile_active_switch(&self) -> &gtk::Switch {
        &self.profile_active_switch
    }

    pub fn refresh_profile_state(&self, game_key: &str) {
        spawn_refresh_profile_state(
            self.profile_active_switch.downgrade(),
            self.active_guard.clone(),
            self.profile_refresh_seq.clone(),
            self.game_ctx.clone(),
            game_key,
        );
    }

    pub fn refresh_gamescope_state(&self, game_key: &str) {
        spawn_refresh_gamescope_state(
            self.gamescope_switch.downgrade(),
            self.gamescope_on_wrap.downgrade(),
            self.gs_guard.clone(),
            self.gs_refresh_seq.clone(),
            self.game_ctx.clone(),
            game_key,
        );
    }
}

fn spawn_refresh_profile_state(
    sw_w: glib::WeakRef<gtk::Switch>,
    guard: ProfileSwitchGuard,
    seq_cell: Rc<Cell<u64>>,
    ctx_slot: Rc<RefCell<Option<ActiveGameCtx>>>,
    game_key: &str,
) {
    let seq = seq_cell.get().wrapping_add(1);
    seq_cell.set(seq);
    if guard.is_in_flight_for(game_key) {
        return;
    }
    let key = game_key.to_owned();
    glib::MainContext::default().spawn_local(async move {
        let key_bg = key.clone();
        let is_enabled = gtk::gio::spawn_blocking(move || read_game_profile_enabled(&key_bg))
            .await
            .unwrap_or(true);
        if seq_cell.get() != seq {
            return;
        }
        if guard.is_in_flight_for(&key) {
            return;
        }
        if ctx_slot.borrow().as_ref().is_none_or(|c| c.game_key != key) {
            return;
        }
        let Some(sw) = sw_w.upgrade() else {
            return;
        };
        guard.set_synced(&sw, is_enabled);
    });
}

fn spawn_refresh_gamescope_state(
    sw_w: glib::WeakRef<gtk::Switch>,
    on_w: glib::WeakRef<gtk::Box>,
    guard: ProfileSwitchGuard,
    seq_cell: Rc<Cell<u64>>,
    ctx_slot: Rc<RefCell<Option<ActiveGameCtx>>>,
    game_key: &str,
) {
    let seq = seq_cell.get().wrapping_add(1);
    seq_cell.set(seq);
    if guard.is_in_flight_for(game_key) {
        return;
    }
    let key = game_key.to_owned();
    glib::MainContext::default().spawn_local(async move {
        let key_bg = key.clone();
        let is_on = gtk::gio::spawn_blocking(move || read_effective_gamescope_enabled(&key_bg))
            .await
            .unwrap_or(false);
        if seq_cell.get() != seq {
            return;
        }
        if guard.is_in_flight_for(&key) {
            return;
        }
        if ctx_slot.borrow().as_ref().is_none_or(|c| c.game_key != key) {
            return;
        }
        let Some(sw) = sw_w.upgrade() else {
            return;
        };
        guard.set_synced(&sw, is_on);
        if let Some(on_wrap) = on_w.upgrade() {
            on_wrap.set_visible(is_on);
        }
    });
}

fn read_game_profile_enabled(game_key: &str) -> bool {
    GsaProfileStore::from_environment()
        .ok()
        .and_then(|s| s.load_game(game_key).ok().flatten())
        .is_none_or(|p| p.enabled)
}

fn read_effective_gamescope_enabled(game_key: &str) -> bool {
    GsaProfileStore::from_environment()
        .ok()
        .and_then(|s| s.load_effective(Some(game_key)).ok())
        .is_some_and(|eff| eff.gamescope.is_some())
}

fn build_nav_badge_item(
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

fn build_nav_gamescope_item(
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

    let on_wrap = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    on_wrap.set_valign(gtk::Align::Center);
    let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    dot.add_css_class("gsa-rail-green-dot");
    dot.set_size_request(7, 7);
    dot.set_valign(gtk::Align::Center);
    on_wrap.append(&dot);
    let pill = gtk::Label::new(Some("On"));
    pill.add_css_class("gsa-rail-on-pill");
    on_wrap.append(&pill);
    on_wrap.set_visible(false);
    row.append(&on_wrap);

    btn.set_child(Some(&row));
    (btn, on_wrap)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn rapid_game_switch_while_profile_write_in_flight_refreshes_game_b_and_tracks_sensitivity() {
        crate::desktop::tests::on_gtk_thread(|| {
            let tmp = tempfile::tempdir().unwrap();
            let store = GsaProfileStore::with_root(tmp.path().join("launch"));
            let key_a = "steam-native-101-rail-test";
            let key_b = "steam-native-202-rail-test";

            // Game B has a paused profile; write it to an isolated store and verify
            // per-key flight guard isolation directly on the rail switches.
            let mut prof_b = gsa_launch::launch_profile::GsaLaunchProfile::new_empty();
            prof_b.enabled = false;
            store.save_game(key_b, &prof_b).unwrap();

            let rail = WorkspaceRail::new(&adw::ViewStack::new(), || {}, || {}, |_| {}, |_| {});

            let inst_a = InstallationView {
                key: key_a.into(),
                launcher: "Steam",
                kind: "Native",
                title: "Game A".into(),
                manual_profile: None,
                cover: None,
            };
            let inst_b = InstallationView {
                key: key_b.into(),
                launcher: "Steam",
                kind: "Native",
                title: "Game B".into(),
                manual_profile: None,
                cover: None,
            };

            rail.bind_game(&inst_a, "Steam", Some(true), 0, None, None);
            let id_a = rail
                .active_guard
                .begin_flight_for(rail.profile_active_switch(), Some(key_a));
            assert!(rail.active_guard.is_in_flight_for(key_a));
            assert!(!rail.profile_active_switch().is_sensitive());

            // Switching to Game B while Game A's write is pending must re-enable the switch
            // for Game B and allow Game B's guard to accept reads/toggles.
            rail.bind_game(&inst_b, "Steam", Some(true), 0, None, None);
            assert!(!rail.active_guard.is_in_flight_for(key_b));
            assert!(rail.profile_active_switch().is_sensitive());

            // Switching back to Game A re-locks the switch while Game A is still in flight.
            rail.bind_game(&inst_a, "Steam", Some(true), 0, None, None);
            assert!(!rail.profile_active_switch().is_sensitive());

            // Switching to Game B and completing Game A's stale flight keeps Game B sensitive.
            rail.bind_game(&inst_b, "Steam", Some(true), 0, None, None);
            rail.active_guard
                .end_flight_id(id_a, Some(key_b), Some(rail.profile_active_switch()));
            assert!(!rail.active_guard.is_in_flight());
            assert!(rail.profile_active_switch().is_sensitive());

            // Simulate Gamescope/Profile finish_with_blocking_read_for completing after Game A -> B switch:
            // callback must receive `None` (never `Some(key_a)`) so Game B isn't reloaded or assessed.
            type GsCbArgs = Rc<RefCell<Vec<Option<(String, bool)>>>>;
            type GsCbFn = Rc<dyn Fn(Option<(&str, bool)>)>;
            let gs_cb_args: GsCbArgs = Rc::new(RefCell::new(Vec::new()));
            let gs_cb_ref = gs_cb_args.clone();
            let on_gs: GsCbFn = Rc::new(move |arg| {
                gs_cb_ref
                    .borrow_mut()
                    .push(arg.map(|(k, w)| (k.to_owned(), w)))
            });

            let id_gs_a = rail
                .gs_guard
                .begin_flight_for(&rail.gamescope_switch, Some(key_a));
            rail.bind_game(&inst_b, "Steam", Some(true), 0, None, None);
            let ctx_slot = rail.game_ctx.clone();
            let ctx_done = rail.game_ctx.clone();
            let guard_cb = rail.gs_guard.clone();
            let on_gs_cb = on_gs.clone();
            let done_flag = Rc::new(Cell::new(false));
            let done_c = done_flag.clone();
            rail.gs_guard.finish_with_blocking_read_for(
                id_gs_a,
                rail.gamescope_switch.downgrade(),
                Ok(()),
                move || ctx_slot.borrow().as_ref().map(|c| c.game_key.clone()),
                || true,
                move |sw_opt, res, actual| {
                    let cur_key = ctx_done.borrow().as_ref().map(|cur| cur.game_key.clone());
                    let still_same = cur_key.as_deref() == Some(key_a);
                    if let Ok(()) = res {
                        if still_same && let Some(s) = sw_opt.as_ref() {
                            guard_cb.set_synced(s, actual);
                        }
                        on_gs_cb(still_same.then_some((key_a, true)));
                    }
                    done_c.set(true);
                },
            );
            crate::desktop::tests::until(|| done_flag.get());
            assert_eq!(*gs_cb_args.borrow(), vec![None]);
        });
    }
}
