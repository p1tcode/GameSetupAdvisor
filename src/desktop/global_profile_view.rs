//! Dedicated Page 2 (**Global Launch Profile**) inside `adw::NavigationView`.
//!
//! Lets users browse and stage baseline allowlisted tweaks in `global.json` directly
//! from the Library masthead without opening a single game first.
use super::{
    apply_profile_dialog::{self, ApplyDialogOutcome},
    detail_view::DetailContent,
    label, launch_splash, show_toast, show_undo_toast,
    tweaks_view::{TweaksContext, TweaksView},
};
use crate::{
    launch_profile::{
        GsaLaunchProfile, GsaLaunchReceipt, GsaProfileStore, RECEIPT_SCHEMA_VERSION,
        display_compact_command, resolve_gsa_run_command,
    },
    tweak_catalog::RelevanceContext,
};
use adw::prelude::*;
use gtk::{accessible::Property, glib};
use std::{cell::Cell, collections::BTreeMap, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GlobalProfileTab {
    Tweaks,
    Gamescope,
}

#[derive(Clone)]
pub(super) struct GlobalProfilePage {
    pub page: adw::NavigationPage,
    pub tweaks: TweaksView,
    title_widget: adw::WindowTitle,
    tab_tweaks_btn: gtk::ToggleButton,
    tab_gamescope_btn: gtk::ToggleButton,
    content_stack: gtk::Stack,
    readiness_title: gtk::Label,
    readiness_detail: gtk::Label,
    splash_switch: gtk::Switch,
    suppress_splash: Rc<Cell<bool>>,
}

impl GlobalProfilePage {
    pub fn new(
        on_back: impl Fn() + 'static,
        on_detail: impl Fn(DetailContent) + 'static,
        on_saved: impl Fn(ApplyDialogOutcome) + 'static,
        discovered_titles: impl Fn() -> BTreeMap<String, String> + 'static,
    ) -> Self {
        let toolbar = adw::ToolbarView::new();
        let header = adw::HeaderBar::new();
        header.set_show_back_button(false);

        let back = gtk::Button::builder()
            .icon_name("go-previous-symbolic")
            .tooltip_text("Back to Game library")
            .build();
        back.set_widget_name("global-profile-back");
        back.update_property(&[Property::Label("Back to Game library")]);
        back.connect_clicked(move |_| on_back());
        header.pack_start(&back);

        let title_widget = adw::WindowTitle::new(
            "Global Tweaks Profile",
            "Baseline settings inherited by every game launched through gsa-run",
        );
        header.set_title_widget(Some(&title_widget));

        // More popover: Saved per-game overrides... + Delete global.json
        let more_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
        more_box.set_margin_top(6);
        more_box.set_margin_bottom(6);
        more_box.set_margin_start(6);
        more_box.set_margin_end(6);
        let more_popover = gtk::Popover::builder().child(&more_box).build();

        let overrides_btn = gtk::Button::with_label("Saved per-game overrides…");
        overrides_btn.add_css_class("flat");
        overrides_btn.set_widget_name("global-saved-overrides");
        overrides_btn.update_property(&[Property::Label("Saved per-game overrides")]);
        more_box.append(&overrides_btn);

        let delete_btn = gtk::Button::with_label("Delete global.json");
        delete_btn.add_css_class("flat");
        delete_btn.add_css_class("destructive-action");
        delete_btn.set_widget_name("global-delete-file");
        delete_btn.update_property(&[Property::Label("Delete global.json")]);
        more_box.append(&delete_btn);

        let more_menu = gtk::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .tooltip_text("Global profile actions")
            .popover(&more_popover)
            .build();
        more_menu.set_widget_name("global-profile-more");
        more_menu.update_property(&[Property::Label("Global profile actions")]);
        header.pack_end(&more_menu);
        toolbar.add_top_bar(&header);

        // Honest Readiness Banner (checks resolve_gsa_run_command locally; zero extra probing)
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
            "Assess any game to populate host GPU & wrapper hints. Steam games use `gsa-run %command%`; Lutris, Heroic, and Faugus can enable `gsa-run` automatically from each game's status card.",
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

        let on_saved_cb: Rc<dyn Fn(ApplyDialogOutcome)> = Rc::new(on_saved);
        let on_saved_tw = on_saved_cb.clone();
        let tweaks = TweaksView::new(None, TweaksContext::default(), on_detail, move |out| {
            on_saved_tw(out);
        });

        // Opt-in Launch Summary Popup card (persists `show_launch_splash` in global.json)
        let splash_card = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        splash_card.add_css_class("gsa-status-strip");
        splash_card.set_widget_name("global-splash-card");
        let splash_text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        splash_text.set_hexpand(true);
        splash_text.append(&label("Launch summary popup", "heading"));
        splash_text.append(&label(
            "Briefly show a small non-blocking window listing active gsa-run variables & wrappers as a game starts (~3s, auto-closes).",
            "metadata",
        ));
        splash_card.append(&splash_text);

        let preview_btn = gtk::Button::with_label("Preview");
        preview_btn.add_css_class("flat");
        preview_btn.set_valign(gtk::Align::Center);
        preview_btn.set_widget_name("global-splash-preview");
        preview_btn.update_property(&[Property::Description("Preview launch summary popup")]);
        preview_btn.set_tooltip_text(Some(
            "Preview the launch summary popup with your current Global Launch Profile",
        ));
        preview_btn.connect_clicked(move |btn| {
            let btn_w = btn.downgrade();
            btn.set_sensitive(false);
            glib::MainContext::default().spawn_local(async move {
                let eff = gtk::gio::spawn_blocking(|| {
                    GsaProfileStore::from_environment()
                        .and_then(|s| s.load_effective(None))
                        .unwrap_or_default()
                })
                .await
                .unwrap_or_default();
                let Some(btn) = btn_w.upgrade() else {
                    return;
                };
                btn.set_sensitive(true);
                let preview_receipt = GsaLaunchReceipt {
                    schema_version: RECEIPT_SCHEMA_VERSION,
                    timestamp_ms: 0,
                    mode: "preview".into(),
                    profile_id: None,
                    env: eff.env,
                    unset: eff.unset,
                    wrappers: eff.wrappers,
                    skipped_wrappers: Vec::new(),
                    gamescope_args: eff
                        .gamescope
                        .as_ref()
                        .map(|g| g.to_argv())
                        .unwrap_or_default(),
                    gamescope_scope: eff.gamescope.as_ref().map(|g| g.scope),
                };
                launch_splash::present_preview(
                    &btn,
                    "Preview · Global Launch Profile",
                    &preview_receipt,
                );
            });
        });
        splash_card.append(&preview_btn);

        let splash_switch = gtk::Switch::new();
        splash_switch.set_valign(gtk::Align::Center);
        splash_switch.set_widget_name("global-splash-switch");
        splash_switch.update_property(&[Property::Label("Launch summary popup")]);
        let suppress_splash = Rc::new(Cell::new(false));
        {
            let suppress_c = suppress_splash.clone();
            let tw_c = tweaks.clone();
            splash_switch.connect_state_set(move |sw, active| {
                if suppress_c.get() {
                    return glib::Propagation::Proceed;
                }
                let sw_w = sw.downgrade();
                let suppress_done = suppress_c.clone();
                let tw_done = tw_c.clone();
                sw.set_sensitive(false);
                glib::MainContext::default().spawn_local(async move {
                    let res = gtk::gio::spawn_blocking(move || {
                        GsaProfileStore::from_environment().and_then(|store| {
                            let mut profile = store
                                .load_global()?
                                .unwrap_or_else(GsaLaunchProfile::new_empty);
                            profile.show_launch_splash = active;
                            store.save_global(&profile)?;
                            Ok(())
                        })
                    })
                    .await
                    .unwrap_or_else(|e| Err(format!("background save failed: {e:?}")));
                    let Some(sw) = sw_w.upgrade() else {
                        return;
                    };
                    sw.set_sensitive(true);
                    match res {
                        Ok(()) => {
                            suppress_done.set(true);
                            sw.set_state(active);
                            suppress_done.set(false);
                            tw_done.reload_from_store();
                            show_toast(
                                &sw,
                                if active {
                                    "Enabled gsa-run launch summary popup"
                                } else {
                                    "Disabled gsa-run launch summary popup"
                                },
                            );
                        }
                        Err(err) => {
                            suppress_done.set(true);
                            sw.set_active(!active);
                            sw.set_state(!active);
                            suppress_done.set(false);
                            show_toast(&sw, &format!("Could not update setting: {err}"));
                        }
                    }
                });
                glib::Propagation::Stop
            });
        }
        splash_card.append(&splash_switch);

        // Dedicated 2-tab bar: Global Tweaks Profile | Global Gamescope Config
        let tab_bar = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        tab_bar.add_css_class("gsa-right-tabbar");
        tab_bar.add_css_class("gsa-global-tabbar");

        let tabs_group = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        tabs_group.add_css_class("linked");
        tabs_group.add_css_class("gsa-right-tabs");

        let make_tab = |icon_name: &str, text: &str| {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let ic = gtk::Image::from_icon_name(icon_name);
            ic.set_pixel_size(15);
            let lbl = gtk::Label::new(Some(text));
            lbl.add_css_class("gsa-right-tab-label");
            b.append(&ic);
            b.append(&lbl);
            b
        };

        let tab_tweaks_btn = gtk::ToggleButton::builder()
            .child(&make_tab("preferences-system-symbolic", "Tweaks Profile"))
            .active(true)
            .tooltip_text(
                "Configure baseline environment variables and wrappers inherited by all games",
            )
            .build();
        tab_tweaks_btn.add_css_class("gsa-tab-tweaks");
        tab_tweaks_btn.set_widget_name("global-tab-tweaks");
        tab_tweaks_btn.update_property(&[Property::Label("Tweaks Profile")]);

        let tab_gamescope_btn = gtk::ToggleButton::builder()
            .child(&make_tab("video-display-symbolic", "Gamescope Config"))
            .group(&tab_tweaks_btn)
            .tooltip_text("Configure global Gamescope display, upscaling, and compositor defaults")
            .build();
        tab_gamescope_btn.add_css_class("gsa-tab-gamescope");
        tab_gamescope_btn.set_widget_name("global-tab-gamescope");
        tab_gamescope_btn.update_property(&[Property::Label("Gamescope Config")]);

        tabs_group.append(&tab_tweaks_btn);
        tabs_group.append(&tab_gamescope_btn);
        tab_bar.append(&tabs_group);

        let content_stack = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::None)
            .hhomogeneous(false)
            .vhomogeneous(false)
            .hexpand(true)
            .build();
        content_stack.set_widget_name("global-profile-stack");
        content_stack.add_named(&tweaks.root, Some("tweaks"));
        content_stack.add_named(&tweaks.gamescope_root, Some("gamescope"));
        content_stack.set_visible_child_name("tweaks");

        {
            let stack_t = content_stack.clone();
            let title_t = title_widget.clone();
            tab_tweaks_btn.connect_toggled(move |btn| {
                if btn.is_active() {
                    stack_t.set_visible_child_name("tweaks");
                    title_t.set_title("Global Tweaks Profile");
                    title_t.set_subtitle(
                        "Baseline environment variables & wrappers inherited by every game",
                    );
                }
            });
            let stack_g = content_stack.clone();
            let title_g = title_widget.clone();
            tab_gamescope_btn.connect_toggled(move |btn| {
                if btn.is_active() {
                    stack_g.set_visible_child_name("gamescope");
                    title_g.set_title("Global Gamescope Config");
                    title_g
                        .set_subtitle("Baseline monitor & Gamescope defaults inherited by games");
                }
            });
        }

        let body = gtk::Box::new(gtk::Orientation::Vertical, 14);
        body.set_margin_top(16);
        body.set_margin_bottom(24);
        body.set_margin_start(16);
        body.set_margin_end(16);
        body.append(&tab_bar);
        body.append(&readiness_card);
        body.append(&splash_card);
        body.append(&content_stack);

        let clamp = adw::Clamp::builder()
            .maximum_size(1240)
            .tightening_threshold(960)
            .child(&body)
            .build();
        let scroll = super::scroll(&clamp);

        // Responsive 2-column switch at >= 980sp (strictly wide enough for 2-col catalog)
        let bp_bin = adw::BreakpointBin::builder()
            .width_request(320)
            .height_request(200)
            .hexpand(true)
            .vexpand(true)
            .child(&scroll)
            .build();
        let wide_bp = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MinWidth,
            980.0,
            adw::LengthUnit::Sp,
        ));
        bp_bin.add_breakpoint(wide_bp);
        {
            let tw = tweaks.clone();
            let bp_w = bp_bin.downgrade();
            bp_bin.connect_current_breakpoint_notify(move |bin| {
                let is_wide = bin.current_breakpoint().is_some();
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

        // Wire More actions
        {
            let tw = tweaks.clone();
            let pop_w = more_popover.downgrade();
            overrides_btn.connect_clicked(move |btn| {
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
                let tw_reload = tw.clone();
                let titles = discovered_titles();
                apply_profile_dialog::present_manager_with_titles(
                    btn,
                    None,
                    None,
                    titles,
                    move || {
                        tw_reload.reload_from_store();
                    },
                );
            });
        }
        {
            let tw = tweaks.clone();
            let pop_w = more_popover.downgrade();
            let sw_del = splash_switch.clone();
            let sup_del = suppress_splash.clone();
            let on_saved_del = on_saved_cb;
            delete_btn.connect_clicked(move |_btn| {
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
                let dialog = adw::AlertDialog::builder()
                    .heading("Delete Global Launch Profile?")
                    .body("This removes your saved global Tweaks, Gamescope defaults, and splash setting from global.json.")
                    .default_response("cancel")
                    .close_response("cancel")
                    .build();
                dialog.add_response("cancel", "Cancel");
                dialog.add_response("delete", "Delete");
                dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);

                let anchor_w = tw.root.downgrade();
                let tw_c = tw.clone();
                let sw_c = sw_del.clone();
                let sup_c = sup_del.clone();
                let on_saved_c = on_saved_del.clone();
                let parent = tw.root.clone();
                dialog.choose(Some(&parent), gtk::gio::Cancellable::NONE, move |resp| {
                    if resp != "delete" {
                        return;
                    }
                    let anchor_c = anchor_w.clone();
                    let tw_d = tw_c.clone();
                    let sw_d = sw_c.clone();
                    let sup_d = sup_c.clone();
                    let on_saved_d = on_saved_c.clone();
                    glib::MainContext::default().spawn_local(async move {
                        let res = gtk::gio::spawn_blocking(|| {
                            let store = GsaProfileStore::from_environment()?;
                            let backup = store.load_global()?;
                            let deleted = store.delete_global()?;
                            Ok::<_, String>((deleted, backup))
                        })
                        .await
                        .unwrap_or_else(|e| Err(format!("background delete failed: {e:?}")));

                        let Some(anchor) = anchor_c.upgrade() else {
                            return;
                        };
                        match res {
                            Ok((true, backup)) => {
                                sup_d.set(true);
                                sw_d.set_active(false);
                                sup_d.set(false);
                                tw_d.reload_from_store();
                                on_saved_d(ApplyDialogOutcome::default());
                                if let Some(saved_backup) = backup {
                                    let anchor_u = anchor.downgrade();
                                    let tw_u = tw_d.clone();
                                    let sw_u = sw_d.clone();
                                    let sup_u = sup_d.clone();
                                    let on_saved_u = on_saved_d.clone();
                                    show_undo_toast(&anchor, "Deleted global.json", move || {
                                        let restored = saved_backup.clone();
                                        let splash_was_on = restored.show_launch_splash;
                                        let anchor_r = anchor_u.clone();
                                        let tw_r = tw_u.clone();
                                        let sw_r = sw_u.clone();
                                        let sup_r = sup_u.clone();
                                        let on_saved_r = on_saved_u.clone();
                                        glib::MainContext::default().spawn_local(async move {
                                            let res = gtk::gio::spawn_blocking(move || {
                                                let store = GsaProfileStore::from_environment()?;
                                                store.save_global(&restored)?;
                                                Ok::<_, String>(())
                                            })
                                            .await
                                            .unwrap_or_else(|e| {
                                                Err(format!("background restore failed: {e:?}"))
                                            });
                                            if let Some(a) = anchor_r.upgrade() {
                                                match res {
                                                    Ok(()) => {
                                                        sup_r.set(true);
                                                        sw_r.set_active(splash_was_on);
                                                        sup_r.set(false);
                                                        tw_r.reload_from_store();
                                                        on_saved_r(ApplyDialogOutcome::default());
                                                        show_toast(&a, "Restored global.json");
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
                                    show_toast(&anchor, "Deleted global.json");
                                }
                            }
                            Ok((false, _)) => {
                                show_toast(&anchor, "No global.json file saved");
                            }
                            Err(err) => {
                                show_toast(&anchor, &format!("Could not delete global.json: {err}"));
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
            title_widget,
            tab_tweaks_btn,
            tab_gamescope_btn,
            content_stack,
            readiness_title,
            readiness_detail,
            splash_switch,
            suppress_splash,
        }
    }

    pub fn select_tab(&self, tab: GlobalProfileTab) {
        match tab {
            GlobalProfileTab::Tweaks => {
                self.tab_tweaks_btn.set_active(true);
                self.content_stack.set_visible_child_name("tweaks");
                self.title_widget.set_title("Global Tweaks Profile");
                self.title_widget.set_subtitle(
                    "Baseline environment variables & wrappers inherited by every game",
                );
            }
            GlobalProfileTab::Gamescope => {
                self.tab_gamescope_btn.set_active(true);
                self.content_stack.set_visible_child_name("gamescope");
                self.title_widget.set_title("Global Gamescope Config");
                self.title_widget
                    .set_subtitle("Baseline monitor & Gamescope defaults inherited by games");
            }
        }
    }

    pub fn refresh(&self, host_relevance: RelevanceContext, host_summary: Option<String>) {
        let gsa_cmd_display = display_compact_command(&resolve_gsa_run_command());
        self.readiness_title
            .set_label(&format!("gsa-run wrapper command: {gsa_cmd_display}"));
        if let Some(summary) = host_summary {
            self.readiness_detail.set_label(&format!(
                "{summary} · Steam games use `{gsa_cmd_display} %command%`; Lutris, Heroic, and Faugus can enable `gsa-run` automatically from each game's status card."
            ));
        } else {
            self.readiness_detail.set_label(
                "Assess any game to populate host GPU & wrapper hints. Steam games use `gsa-run %command%`; Lutris, Heroic, and Faugus can enable `gsa-run` automatically from each game's status card.",
            );
        }
        let splash_on = GsaProfileStore::from_environment()
            .and_then(|s| s.load_global())
            .ok()
            .flatten()
            .is_some_and(|g| g.show_launch_splash);
        self.suppress_splash.set(true);
        self.splash_switch.set_active(splash_on);
        self.suppress_splash.set(false);
        self.tweaks.set_context(TweaksContext {
            is_global_page: true,
            relevance: host_relevance,
            ..Default::default()
        });
    }
}
