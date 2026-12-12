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
    suppress_active: Rc<Cell<bool>>,
    active_in_flight: Rc<Cell<bool>>,
    gamescope_row: gtk::Box,
    gamescope_switch: gtk::Switch,
    suppress_gs: Rc<Cell<bool>>,
    gs_in_flight: Rc<Cell<bool>>,
    game_ctx: Rc<RefCell<Option<ActiveGameCtx>>>,
}

impl WorkspaceRail {
    pub fn new(
        stack: &adw::ViewStack,
        on_back: impl Fn() + 'static,
        on_assess: impl Fn() + 'static,
        on_gamescope_saved: impl Fn(bool) + 'static,
        on_profile_active_saved: impl Fn() + 'static,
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

        let suppress_active = Rc::new(Cell::new(false));
        let active_in_flight = Rc::new(Cell::new(false));
        let suppress_gs = Rc::new(Cell::new(false));
        let gs_in_flight = Rc::new(Cell::new(false));
        let game_ctx: Rc<RefCell<Option<ActiveGameCtx>>> = Rc::new(RefCell::new(None));

        // Wire always-live Profile active toggle
        {
            let sup = suppress_active.clone();
            let in_flight = active_in_flight.clone();
            let ctx_rc = game_ctx.clone();
            let on_saved_cb = Rc::new(on_profile_active_saved);
            profile_active_switch.connect_state_set(move |switch, active| {
                if sup.get() || in_flight.get() {
                    return glib::Propagation::Proceed;
                }
                let Some(ctx) = ctx_rc.borrow().clone() else {
                    return glib::Propagation::Stop;
                };
                if !ctx.editable_native {
                    return glib::Propagation::Stop;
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

                in_flight.set(true);
                switch.set_sensitive(false);
                let sw_w = switch.downgrade();
                let sup_done = sup.clone();
                let flight_done = in_flight.clone();
                let cb_done = on_saved_cb.clone();
                let ctx_done = ctx_rc.clone();
                let saved_key = ctx.game_key.clone();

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
                                let actual = read_game_profile_enabled(&saved_key);
                                if ctx_done
                                    .borrow()
                                    .as_ref()
                                    .is_some_and(|cur| cur.game_key == saved_key)
                                    && let Some(s) = sw_w.upgrade()
                                {
                                    sup_done.set(true);
                                    s.set_active(actual);
                                    s.set_state(actual);
                                    sup_done.set(false);
                                }
                                cb_done();
                            }
                            Err(err) => {
                                let actual = read_game_profile_enabled(&saved_key);
                                if let Some(s) = sw_w.upgrade() {
                                    sup_done.set(true);
                                    s.set_active(actual);
                                    s.set_state(actual);
                                    sup_done.set(false);
                                    show_toast(
                                        &s,
                                        &format!("Could not update profile state: {err}"),
                                    );
                                }
                            }
                        }
                    },
                );
                glib::Propagation::Stop
            });
        }

        // Wire always-live Gamescope toggle
        {
            let sup = suppress_gs.clone();
            let in_flight = gs_in_flight.clone();
            let ctx_rc = game_ctx.clone();
            let on_wrap_w = gamescope_on_wrap.downgrade();
            let on_saved_cb = Rc::new(on_gamescope_saved);
            gamescope_switch.connect_state_set(move |switch, active| {
                if sup.get() || in_flight.get() {
                    return glib::Propagation::Proceed;
                }
                let Some(ctx) = ctx_rc.borrow().clone() else {
                    return glib::Propagation::Stop;
                };
                if !ctx.editable_native {
                    return glib::Propagation::Stop;
                }
                let Ok(store) = GsaProfileStore::from_environment() else {
                    show_toast(switch, "Could not open GSA profile directory");
                    return glib::Propagation::Stop;
                };
                let g_enabled = store
                    .load_global()
                    .ok()
                    .flatten()
                    .and_then(|p| p.gamescope)
                    .is_some_and(|g| g.enabled == Some(true));
                let mut next = store
                    .load_game(&ctx.game_key)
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
                    "Enabled Gamescope for this game".to_owned()
                } else {
                    "Disabled Gamescope for this game".to_owned()
                };

                in_flight.set(true);
                switch.set_sensitive(false);
                let sw_w = switch.downgrade();
                let sup_done = sup.clone();
                let flight_done = in_flight.clone();
                let wrap_done = on_wrap_w.clone();
                let cb_done = on_saved_cb.clone();
                let ctx_done = ctx_rc.clone();
                let saved_key = ctx.game_key.clone();
                let was_wrapper_active = ctx.wrapper_active;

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
                                let actual = read_effective_gamescope_enabled(&saved_key);
                                if ctx_done
                                    .borrow()
                                    .as_ref()
                                    .is_some_and(|cur| cur.game_key == saved_key)
                                {
                                    if let Some(s) = sw_w.upgrade() {
                                        sup_done.set(true);
                                        s.set_active(actual);
                                        s.set_state(actual);
                                        sup_done.set(false);
                                    }
                                    if let Some(w) = wrap_done.upgrade() {
                                        w.set_visible(actual);
                                    }
                                }
                                cb_done(was_wrapper_active);
                            }
                            Err(err) => {
                                let actual = read_effective_gamescope_enabled(&saved_key);
                                if let Some(s) = sw_w.upgrade() {
                                    sup_done.set(true);
                                    s.set_active(actual);
                                    s.set_state(actual);
                                    sup_done.set(false);
                                    show_toast(&s, &format!("Could not update Gamescope: {err}"));
                                }
                            }
                        }
                    },
                );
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
            suppress_active,
            active_in_flight,
            gamescope_row,
            gamescope_switch,
            suppress_gs,
            gs_in_flight,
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

    pub fn profile_active_switch(&self) -> &gtk::Switch {
        &self.profile_active_switch
    }

    pub fn refresh_profile_state(&self, game_key: &str) {
        if self.active_in_flight.get() {
            return;
        }
        let is_enabled = read_game_profile_enabled(game_key);
        self.suppress_active.set(true);
        self.profile_active_switch.set_active(is_enabled);
        self.profile_active_switch.set_state(is_enabled);
        self.suppress_active.set(false);
    }

    pub fn refresh_gamescope_state(&self, game_key: &str) {
        if self.gs_in_flight.get() {
            return;
        }
        let is_on = read_effective_gamescope_enabled(game_key);

        self.suppress_gs.set(true);
        self.gamescope_switch.set_active(is_on);
        self.gamescope_switch.set_state(is_on);
        self.suppress_gs.set(false);
        self.gamescope_on_wrap.set_visible(is_on);
    }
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
