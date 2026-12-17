//! Desktop preferences persistence, appearance popover, about dialog, preferences dialog, and keyboard shortcuts dialog.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{accessible::Property, glib};
use serde::{Deserialize, Serialize};

use super::theme::{ThemePalette, ThemeState};
use super::{
    action_row, clamp, column, launch_splash, library_view, preferences_group, save_state, scroll,
    tweaks_view,
};

const MAX_PREFERENCES_BYTES: u64 = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct DesktopPreferences {
    pub color_scheme: String,
    pub palette: String,
    pub library_sort: String,
    pub library_view_mode: String,
    pub default_tweaks_filter: String,
    pub onboarding_dismissed: bool,
}

impl Default for DesktopPreferences {
    fn default() -> Self {
        Self {
            color_scheme: "system".to_owned(),
            palette: palette_key(ThemePalette::MidnightTelemetry).to_owned(),
            library_sort: library_view::LibrarySort::TitleAsc.key().to_owned(),
            library_view_mode: library_view::LibraryViewMode::Grid.key().to_owned(),
            default_tweaks_filter: "recommended_active".to_owned(),
            onboarding_dismissed: false,
        }
    }
}

impl DesktopPreferences {
    pub fn load_from(path: &Path) -> Self {
        save_state::load_bounded_json(path, MAX_PREFERENCES_BYTES)
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        save_state::save_private_json(path, self, "preferences")
    }

    pub(super) fn resolved_color_scheme(&self) -> adw::ColorScheme {
        match self.color_scheme.as_str() {
            "light" => adw::ColorScheme::ForceLight,
            "dark" => adw::ColorScheme::ForceDark,
            _ => adw::ColorScheme::Default,
        }
    }

    pub(super) fn set_color_scheme(&mut self, scheme: adw::ColorScheme) {
        self.color_scheme = match scheme {
            adw::ColorScheme::ForceLight => "light",
            adw::ColorScheme::ForceDark => "dark",
            _ => "system",
        }
        .to_owned();
    }

    pub(super) fn resolved_palette(&self) -> ThemePalette {
        palette_from_key(&self.palette)
    }

    pub(super) fn resolved_sort(&self) -> library_view::LibrarySort {
        library_view::LibrarySort::from_key(&self.library_sort)
    }

    pub(super) fn resolved_view_mode(&self) -> library_view::LibraryViewMode {
        library_view::LibraryViewMode::from_key(&self.library_view_mode)
    }

    pub(super) fn resolved_tweaks_filter(&self) -> tweaks_view::CatalogFilter {
        match self.default_tweaks_filter.as_str() {
            "compatible" => tweaks_view::CatalogFilter::Compatible,
            "all" => tweaks_view::CatalogFilter::All,
            _ => tweaks_view::CatalogFilter::RecommendedAndActive,
        }
    }
}

pub(crate) fn default_preferences_path() -> Option<PathBuf> {
    gsa_storage::xdg_config_home()
        .ok()
        .map(|base| base.join(gsa_storage::TOOL_ID).join("desktop.json"))
}

pub(super) const fn palette_key(palette: ThemePalette) -> &'static str {
    match palette {
        ThemePalette::MidnightTelemetry => "midnight-telemetry",
        ThemePalette::ConsoleNavy => "console-navy",
        ThemePalette::CachyOsTeal => "cachyos-teal",
        ThemePalette::ObsidianCopper => "obsidian-copper",
        ThemePalette::AdwaitaNeutral => "adwaita-neutral",
    }
}

pub(super) fn palette_from_key(key: &str) -> ThemePalette {
    match key {
        "console-navy" => ThemePalette::ConsoleNavy,
        "cachyos-teal" => ThemePalette::CachyOsTeal,
        "obsidian-copper" => ThemePalette::ObsidianCopper,
        "adwaita-neutral" => ThemePalette::AdwaitaNeutral,
        _ => ThemePalette::MidnightTelemetry,
    }
}

pub(super) fn appearance(
    backend: &str,
    backend_fallback: bool,
    theme: &Rc<ThemeState>,
    on_scheme: impl Fn(adw::ColorScheme) + Clone + 'static,
    on_palette: impl Fn(ThemePalette) + Clone + 'static,
) -> gtk::MenuButton {
    let menu = gtk::MenuButton::builder()
        .icon_name("applications-graphics-symbolic")
        .tooltip_text("Appearance and display")
        .build();
    menu.update_property(&[Property::Label("Appearance")]);
    let popover = gtk::Popover::new();
    let content = column();
    content.set_spacing(10);
    content.append(&super::label(
        "Appearance preferences are saved automatically.",
        "metadata",
    ));
    let manager = adw::StyleManager::default();
    let scheme_heading = super::label("Appearance mode", "gsa-theme-section");
    content.append(&scheme_heading);
    let system = gtk::CheckButton::with_label("System");
    let light = gtk::CheckButton::with_label("Light");
    let dark = gtk::CheckButton::with_label("Dark");
    light.set_group(Some(&system));
    dark.set_group(Some(&system));
    match manager.color_scheme() {
        adw::ColorScheme::ForceLight | adw::ColorScheme::PreferLight => light.set_active(true),
        adw::ColorScheme::ForceDark | adw::ColorScheme::PreferDark => dark.set_active(true),
        _ => system.set_active(true),
    }
    for (choice, scheme) in [
        (&system, adw::ColorScheme::Default),
        (&light, adw::ColorScheme::ForceLight),
        (&dark, adw::ColorScheme::ForceDark),
    ] {
        content.append(choice);
        theme.register_scheme_button(scheme, choice);
        let theme = Rc::downgrade(theme);
        let on_scheme = on_scheme.clone();
        choice.connect_toggled(move |choice| {
            if choice.is_active()
                && let Some(theme) = theme.upgrade()
                && !theme.is_syncing()
            {
                theme.set_color_scheme(scheme);
                on_scheme(scheme);
            }
        });
    }
    let fallback = super::label(
        "System preference unavailable\nSystem is using the light fallback. Choose Light or Dark to override it.",
        "body",
    );
    fallback.set_visible(system.is_active() && !manager.system_supports_color_schemes());
    let weak = fallback.downgrade();
    let system_choice = system.downgrade();
    manager.connect_system_supports_color_schemes_notify(move |manager| {
        if let (Some(fallback), Some(system)) = (weak.upgrade(), system_choice.upgrade()) {
            fallback.set_visible(system.is_active() && !manager.system_supports_color_schemes());
        }
    });
    let weak = fallback.downgrade();
    system.connect_toggled(move |system| {
        if let Some(fallback) = weak.upgrade() {
            fallback.set_visible(
                system.is_active() && !adw::StyleManager::default().system_supports_color_schemes(),
            );
        }
    });
    content.append(&fallback);

    content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    content.append(&super::label("Color theme", "gsa-theme-section"));
    let mut palette_group: Option<gtk::CheckButton> = None;
    let active_palette = theme.palette();
    for palette in ThemePalette::ALL {
        let choice = gtk::CheckButton::new();
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.set_valign(gtk::Align::Center);
        let swatch = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        swatch.set_valign(gtk::Align::Center);
        swatch.add_css_class("gsa-theme-swatch");
        swatch.add_css_class(palette.swatch_class());
        row.append(&swatch);
        let caption = super::label(palette.label(), "body");
        caption.set_wrap(false);
        row.append(&caption);
        choice.set_child(Some(&row));
        choice.update_property(&[Property::Label(palette.label())]);
        if let Some(group) = &palette_group {
            choice.set_group(Some(group));
        } else {
            palette_group = Some(choice.clone());
        }
        if palette == active_palette {
            choice.set_active(true);
        }
        theme.register_palette_button(palette, &choice);
        let theme = Rc::downgrade(theme);
        let on_palette = on_palette.clone();
        choice.connect_toggled(move |choice| {
            if choice.is_active()
                && let Some(theme) = theme.upgrade()
                && !theme.is_syncing()
            {
                theme.set_palette(palette);
                on_palette(palette);
            }
        });
        content.append(&choice);
    }

    content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    content.append(&super::label(backend, "metadata"));
    if backend_fallback {
        content.append(&super::label(
            "Wayland could not be opened. Using X11.",
            "metadata",
        ));
    }
    popover.set_child(Some(&content));
    menu.set_popover(Some(&popover));
    menu
}

pub(super) fn about_dialog() -> adw::AboutDialog {
    let icon = gtk::gdk::Display::default()
        .filter(|display| {
            gtk::IconTheme::for_display(display).has_icon("io.github.p1tcode.GameSetupAdvisor")
        })
        .map_or(
            "input-gaming-symbolic",
            |_| "io.github.p1tcode.GameSetupAdvisor",
        );
    adw::AboutDialog::builder()
        .application_name("GameSetupAdvisor")
        .application_icon(icon)
        .developer_name("GameSetupAdvisor contributors")
        .version(env!("CARGO_PKG_VERSION"))
        .comments("Understand your Linux game's settings and review documented guidance.")
        .website(env!("CARGO_PKG_REPOSITORY"))
        .issue_url("https://github.com/p1tcode/GameSetupAdvisor/issues")
        .license_type(gtk::License::MitX11)
        .build()
}

pub(super) fn about_button(window: &adw::ApplicationWindow) -> gtk::Button {
    let about = gtk::Button::builder()
        .icon_name("help-about-symbolic")
        .tooltip_text("About GameSetupAdvisor")
        .build();
    about.update_property(&[Property::Label("About GameSetupAdvisor")]);
    let parent = window.downgrade();
    about.connect_clicked(move |_| {
        if let Some(parent) = parent.upgrade() {
            about_dialog().present(Some(&parent));
        }
    });
    about
}

impl super::DesktopController {
    pub(super) fn show_preferences(self: &Rc<Self>) {
        if self.prefs_dialog.borrow().is_some() || self.has_modal_dialog() {
            return;
        }
        let dialog = adw::PreferencesDialog::builder()
            .title("Preferences")
            .build();
        dialog.set_widget_name("desktop-preferences-dialog");

        let page = adw::PreferencesPage::builder()
            .title("General")
            .icon_name("preferences-system-symbolic")
            .build();

        // Appearance & Theme
        let appearance_group = adw::PreferencesGroup::builder()
            .title("Appearance")
            .description("Theme and color preferences saved to desktop.json.")
            .build();

        let scheme_model = gtk::StringList::new(&["System", "Light", "Dark"]);
        let scheme_row = adw::ComboRow::builder()
            .title("Color scheme")
            .model(&scheme_model)
            .build();
        let cur_scheme = match self.prefs.borrow().color_scheme.as_str() {
            "light" => 1u32,
            "dark" => 2u32,
            _ => 0u32,
        };
        scheme_row.set_selected(cur_scheme);
        {
            let weak = Rc::downgrade(self);
            scheme_row.connect_selected_notify(move |row| {
                let Some(c) = weak.upgrade() else {
                    return;
                };
                let scheme = match row.selected() {
                    1 => adw::ColorScheme::ForceLight,
                    2 => adw::ColorScheme::ForceDark,
                    _ => adw::ColorScheme::Default,
                };
                c.theme.set_color_scheme(scheme);
                c.prefs.borrow_mut().set_color_scheme(scheme);
                c.save_preferences();
            });
        }
        appearance_group.add(&scheme_row);

        let palette_labels: Vec<&str> = ThemePalette::ALL.iter().map(|p| p.label()).collect();
        let palette_model = gtk::StringList::new(&palette_labels);
        let palette_row = adw::ComboRow::builder()
            .title("Color palette")
            .model(&palette_model)
            .build();
        let cur_palette = self.prefs.borrow().resolved_palette();
        let pal_idx = ThemePalette::ALL
            .iter()
            .position(|p| *p == cur_palette)
            .unwrap_or(0) as u32;
        palette_row.set_selected(pal_idx);
        {
            let weak = Rc::downgrade(self);
            palette_row.connect_selected_notify(move |row| {
                let Some(c) = weak.upgrade() else {
                    return;
                };
                let palette = ThemePalette::ALL
                    .get(row.selected() as usize)
                    .copied()
                    .unwrap_or_default();
                c.theme.set_palette(palette);
                c.prefs.borrow_mut().palette = palette_key(palette).to_owned();
                c.save_preferences();
            });
        }
        appearance_group.add(&palette_row);
        page.add(&appearance_group);

        // Library & Tweaks defaults
        let defaults_group = preferences_group("Library & Defaults", None);

        let sort_labels: Vec<&str> = library_view::LibrarySort::ALL
            .iter()
            .map(|s| s.label())
            .collect();
        let sort_model = gtk::StringList::new(&sort_labels);
        let sort_row = adw::ComboRow::builder()
            .title("Library sort order")
            .model(&sort_model)
            .build();
        let cur_sort = self.prefs.borrow().resolved_sort();
        let sort_idx = library_view::LibrarySort::ALL
            .iter()
            .position(|s| *s == cur_sort)
            .unwrap_or(0) as u32;
        sort_row.set_selected(sort_idx);
        {
            let weak = Rc::downgrade(self);
            sort_row.connect_selected_notify(move |row| {
                let Some(c) = weak.upgrade() else {
                    return;
                };
                let sort = library_view::LibrarySort::ALL
                    .get(row.selected() as usize)
                    .copied()
                    .unwrap_or_default();
                c.library.set_sort(sort);
                c.prefs.borrow_mut().library_sort = sort.key().to_owned();
                c.save_preferences();
            });
        }
        defaults_group.add(&sort_row);

        let view_mode_labels: Vec<&str> = library_view::LibraryViewMode::ALL
            .iter()
            .map(|m| m.label())
            .collect();
        let view_mode_model = gtk::StringList::new(&view_mode_labels);
        let view_mode_row = adw::ComboRow::builder()
            .title("Library view mode")
            .model(&view_mode_model)
            .build();
        let cur_mode = self.prefs.borrow().resolved_view_mode();
        let mode_idx = library_view::LibraryViewMode::ALL
            .iter()
            .position(|m| *m == cur_mode)
            .unwrap_or(0) as u32;
        view_mode_row.set_selected(mode_idx);
        {
            let weak = Rc::downgrade(self);
            view_mode_row.connect_selected_notify(move |row| {
                let Some(c) = weak.upgrade() else {
                    return;
                };
                let mode = library_view::LibraryViewMode::ALL
                    .get(row.selected() as usize)
                    .copied()
                    .unwrap_or_default();
                c.library.set_view_mode(mode);
                c.prefs.borrow_mut().library_view_mode = mode.key().to_owned();
                c.save_preferences();
            });
        }
        defaults_group.add(&view_mode_row);

        let tweaks_filter_model = gtk::StringList::new(&["Active", "Compatible", "All"]);
        let tweaks_filter_row = adw::ComboRow::builder()
            .title("Default Tweaks filter")
            .model(&tweaks_filter_model)
            .build();
        let cur_tf = match self.prefs.borrow().default_tweaks_filter.as_str() {
            "compatible" => 1u32,
            "all" => 2u32,
            _ => 0u32,
        };
        tweaks_filter_row.set_selected(cur_tf);
        {
            let weak = Rc::downgrade(self);
            tweaks_filter_row.connect_selected_notify(move |row| {
                let Some(c) = weak.upgrade() else {
                    return;
                };
                let (key, filter) = match row.selected() {
                    1 => ("compatible", tweaks_view::CatalogFilter::Compatible),
                    2 => ("all", tweaks_view::CatalogFilter::All),
                    _ => (
                        "recommended_active",
                        tweaks_view::CatalogFilter::RecommendedAndActive,
                    ),
                };
                c.prefs.borrow_mut().default_tweaks_filter = key.to_owned();
                c.settings.set_default_tweaks_filter(filter);
                c.save_preferences();
            });
        }
        defaults_group.add(&tweaks_filter_row);

        let guide_row = adw::SwitchRow::builder()
            .title("Show getting-started guide")
            .subtitle("Displays the gsa-run onboarding banner in the Library until dismissed.")
            .use_markup(false)
            .active(!self.prefs.borrow().onboarding_dismissed)
            .build();
        {
            let weak = Rc::downgrade(self);
            guide_row.connect_active_notify(move |row| {
                let Some(c) = weak.upgrade() else {
                    return;
                };
                let dismissed = !row.is_active();
                c.prefs.borrow_mut().onboarding_dismissed = dismissed;
                c.library.set_onboarding_dismissed(dismissed);
                c.save_preferences();
            });
        }
        defaults_group.add(&guide_row);
        page.add(&defaults_group);

        // Online lookups (synced with NetworkPreferences via OnlineController)
        let network_group = preferences_group("Online Lookups", None);
        let online_row = adw::SwitchRow::builder()
            .title("Allow ProtonDB / Protonfixes checks")
            .subtitle("Only contacted when you click Check Online Sources inside a game.")
            .use_markup(false)
            .active(self.settings.online_opted_in())
            .build();
        {
            let weak = Rc::downgrade(self);
            online_row.connect_active_notify(move |row| {
                let Some(c) = weak.upgrade() else {
                    return;
                };
                let enabled = row.is_active();
                c.settings
                    .set_online_opted_in(enabled, Some(c.window.upcast_ref()));
            });
        }
        network_group.add(&online_row);
        page.add(&network_group);

        // Launch Wrapper (gsa-run) — Launch summary popup + Preview
        let launch_group = preferences_group("Launch Wrapper (gsa-run)", None);
        let splash_row = action_row(
            "Launch summary popup",
            Some(
                "Briefly show active gsa-run variables and wrappers as a game starts (~3s, auto-closes).",
            ),
        );
        splash_row.set_widget_name("global-splash-card");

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
                    gsa_launch::launch_profile::GsaProfileStore::from_environment()
                        .and_then(|s| s.load_effective(None))
                        .unwrap_or_default()
                })
                .await
                .unwrap_or_default();
                let Some(btn) = btn_w.upgrade() else {
                    return;
                };
                btn.set_sensitive(true);
                let preview_receipt = gsa_launch::launch_profile::GsaLaunchReceipt {
                    schema_version: gsa_launch::launch_profile::RECEIPT_SCHEMA_VERSION,
                    timestamp_ms: 0,
                    mode: "preview".into(),
                    profile_id: None,
                    env: eff.env,
                    custom_env: eff.custom_env,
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

        let splash_switch = gtk::Switch::new();
        splash_switch.set_valign(gtk::Align::Center);
        splash_switch.set_sensitive(false);
        splash_switch.set_widget_name("global-splash-switch");
        splash_switch.update_property(&[Property::Label("Launch summary popup")]);
        let suppress_splash = Rc::new(Cell::new(false));
        {
            let sw_w = splash_switch.downgrade();
            let sup_w = suppress_splash.clone();
            glib::MainContext::default().spawn_local(async move {
                let splash_initial = gtk::gio::spawn_blocking(|| {
                    gsa_launch::launch_profile::GsaProfileStore::from_environment()
                        .and_then(|s| s.load_global())
                        .ok()
                        .flatten()
                        .is_some_and(|g| g.show_launch_splash)
                })
                .await
                .unwrap_or(false);
                if let Some(sw) = sw_w.upgrade() {
                    sup_w.set(true);
                    sw.set_active(splash_initial);
                    sw.set_state(splash_initial);
                    sup_w.set(false);
                    sw.set_sensitive(true);
                }
            });
        }
        {
            let suppress_c = suppress_splash.clone();
            let weak_dlg = dialog.downgrade();
            let weak_ctrl = Rc::downgrade(self);
            splash_switch.connect_state_set(move |sw, active| {
                if suppress_c.get() {
                    return glib::Propagation::Proceed;
                }
                let sw_w = sw.downgrade();
                let suppress_done = suppress_c.clone();
                let dlg_done = weak_dlg.clone();
                let ctrl_done = weak_ctrl.clone();
                sw.set_sensitive(false);
                glib::MainContext::default().spawn_local(async move {
                    let res = gtk::gio::spawn_blocking(move || {
                        gsa_launch::launch_profile::GsaProfileStore::from_environment().and_then(
                            |store| {
                                let mut profile = store.load_global()?.unwrap_or_else(
                                    gsa_launch::launch_profile::GsaLaunchProfile::new_empty,
                                );
                                profile.show_launch_splash = active;
                                store.save_global(&profile)?;
                                Ok(())
                            },
                        )
                    })
                    .await
                    .unwrap_or_else(|_| Err("Background save failed.".to_owned()));
                    let Some(sw) = sw_w.upgrade() else {
                        return;
                    };
                    sw.set_sensitive(true);
                    match res {
                        Ok(()) => {
                            suppress_done.set(true);
                            sw.set_state(active);
                            suppress_done.set(false);
                            if let Some(c) = ctrl_done.upgrade() {
                                c.global_profile.tweaks.reload_from_store();
                                c.refresh_global_profile_badge();
                            }
                            if let Some(d) = dlg_done.upgrade() {
                                let toast = adw::Toast::builder()
                                    .title(if active {
                                        "Enabled gsa-run launch summary popup"
                                    } else {
                                        "Disabled gsa-run launch summary popup"
                                    })
                                    .timeout(2)
                                    .use_markup(false)
                                    .build();
                                d.add_toast(toast);
                            }
                        }
                        Err(err) => {
                            suppress_done.set(true);
                            sw.set_active(!active);
                            sw.set_state(!active);
                            suppress_done.set(false);
                            if let Some(d) = dlg_done.upgrade() {
                                let toast = adw::Toast::builder()
                                    .title(format!("Could not update setting: {err}"))
                                    .timeout(3)
                                    .use_markup(false)
                                    .build();
                                d.add_toast(toast);
                            }
                        }
                    }
                });
                glib::Propagation::Stop
            });
        }
        splash_row.add_suffix(&preview_btn);
        splash_row.add_suffix(&splash_switch);
        launch_group.add(&splash_row);
        page.add(&launch_group);

        dialog.add(&page);
        let weak = Rc::downgrade(self);
        dialog.connect_closed(move |_| {
            if let Some(c) = weak.upgrade() {
                c.prefs_dialog.take();
            }
        });
        self.prefs_dialog.replace(Some(dialog.clone()));
        dialog.present(Some(&self.window));
    }

    pub(super) fn show_shortcuts(self: &Rc<Self>) {
        if self.shortcuts_dialog.borrow().is_some() || self.has_modal_dialog() {
            return;
        }
        let dialog = adw::Dialog::builder()
            .title("Keyboard Shortcuts")
            .content_width(520)
            .content_height(520)
            .build();
        dialog.set_widget_name("keyboard-shortcuts-dialog");

        let header = adw::HeaderBar::new();
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);

        let nav_group = preferences_group("Navigation & Search", None);
        for (title, accel) in [
            ("Focus search", "<Control>f"),
            ("Refresh library or assess game", "<Control>r"),
            ("Back to previous page", "<Alt>Left"),
            ("Switch workspace tabs 1–4", "<Control>1"),
            ("Preferences", "<Control>comma"),
            ("Keyboard shortcuts", "<Control>question"),
            ("Quit", "<Control>q"),
        ] {
            let row = action_row(title, None);
            let lbl = gtk::ShortcutLabel::new(accel);
            lbl.set_valign(gtk::Align::Center);
            row.add_suffix(&lbl);
            nav_group.add(&row);
        }

        let edit_group = preferences_group("Profiles & Assessments", None);
        for (title, accel) in [
            ("Apply staged tweaks or save assessment", "<Control>s"),
            ("Close page / cancel", "Escape"),
        ] {
            let row = action_row(title, None);
            let lbl = gtk::ShortcutLabel::new(accel);
            lbl.set_valign(gtk::Align::Center);
            row.add_suffix(&lbl);
            edit_group.add(&row);
        }

        let body = column();
        body.append(&nav_group);
        body.append(&edit_group);
        toolbar.set_content(Some(&scroll(&clamp(&body))));
        dialog.set_child(Some(&toolbar));

        let weak = Rc::downgrade(self);
        dialog.connect_closed(move |_| {
            if let Some(c) = weak.upgrade() {
                c.shortcuts_dialog.take();
            }
        });
        self.shortcuts_dialog.replace(Some(dialog.clone()));
        dialog.present(Some(&self.window));
    }
}
