//! Dedicated Page 2 (**Global Launch Profile**) inside `adw::NavigationView`.
//!
//! Lets users browse and stage baseline allowlisted tweaks in `global.json` directly
//! from the Library masthead without opening a single game first.
use super::{
    apply_profile_dialog::{self, ApplyDialogOutcome},
    detail_view::DetailContent,
    label, show_toast,
    tweaks_view::{TweaksContext, TweaksView},
};
use crate::{
    launch_profile::{GsaProfileStore, display_compact_command, resolve_gsa_run_command},
    tweak_catalog::RelevanceContext,
};
use adw::prelude::*;
use std::collections::BTreeMap;

#[derive(Clone)]
pub(super) struct GlobalProfilePage {
    pub page: adw::NavigationPage,
    pub tweaks: TweaksView,
    readiness_title: gtk::Label,
    readiness_detail: gtk::Label,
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
        back.connect_clicked(move |_| on_back());
        header.pack_start(&back);

        let title_widget = adw::WindowTitle::new(
            "Global Launch Profile",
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
        more_box.append(&overrides_btn);

        let delete_btn = gtk::Button::with_label("Delete global.json");
        delete_btn.add_css_class("flat");
        delete_btn.add_css_class("destructive-action");
        delete_btn.set_widget_name("global-delete-file");
        more_box.append(&delete_btn);

        let more_menu = gtk::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .tooltip_text("Global profile actions")
            .popover(&more_popover)
            .build();
        more_menu.set_widget_name("global-profile-more");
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
            "Assess any game to populate host GPU & wrapper hints. Steam games use `gsa-run %command%`; Lutris, Heroic, and Faugus can enable `gsa-run` automatically inside Review & Apply.",
            "metadata",
        );
        readiness_text.append(&readiness_title);
        readiness_text.append(&readiness_detail);
        readiness_card.append(&readiness_text);

        let copy_steam_btn = gtk::Button::with_label("Copy Steam command");
        copy_steam_btn.set_valign(gtk::Align::Center);
        copy_steam_btn.set_widget_name("global-copy-steam-cmd");
        let steam_cmd = format!("{gsa_cmd} %command%");
        copy_steam_btn.connect_clicked(move |btn| {
            btn.clipboard().set_text(&steam_cmd);
            show_toast(btn, "Copied gsa-run %command% for Steam");
        });
        readiness_card.append(&copy_steam_btn);

        let tweaks = TweaksView::new(None, TweaksContext::default(), on_detail, on_saved);

        let body = gtk::Box::new(gtk::Orientation::Vertical, 14);
        body.set_margin_top(16);
        body.set_margin_bottom(24);
        body.set_margin_start(16);
        body.set_margin_end(16);
        body.append(&readiness_card);
        body.append(&tweaks.root);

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
                    if bp_check.upgrade().is_some_and(|w| w.is_mapped()) && tw_idle.root.is_mapped()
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
            delete_btn.connect_clicked(move |btn| {
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
                match GsaProfileStore::from_environment().and_then(|s| s.delete_global()) {
                    Ok(true) => {
                        tw.reload_from_store();
                        show_toast(btn, "Deleted global.json");
                    }
                    Ok(false) => {
                        show_toast(btn, "No global.json file saved");
                    }
                    Err(err) => {
                        show_toast(btn, &format!("Could not delete global.json: {err}"));
                    }
                }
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
            readiness_title,
            readiness_detail,
        }
    }

    pub fn refresh(&self, host_relevance: RelevanceContext, host_summary: Option<String>) {
        let gsa_cmd_display = display_compact_command(&resolve_gsa_run_command());
        self.readiness_title
            .set_label(&format!("gsa-run wrapper command: {gsa_cmd_display}"));
        if let Some(summary) = host_summary {
            self.readiness_detail.set_label(&format!(
                "{summary} · Steam games use `{gsa_cmd_display} %command%`; Lutris, Heroic, and Faugus can enable `gsa-run` automatically inside Review & Apply."
            ));
        } else {
            self.readiness_detail.set_label(
                "Assess any game to populate host GPU & wrapper hints. Steam games use `gsa-run %command%`; Lutris, Heroic, and Faugus can enable `gsa-run` automatically inside Review & Apply.",
            );
        }
        self.tweaks.set_context(TweaksContext {
            is_global_page: true,
            relevance: host_relevance,
            ..Default::default()
        });
    }
}
