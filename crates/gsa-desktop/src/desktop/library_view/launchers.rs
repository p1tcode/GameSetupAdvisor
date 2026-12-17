use crate::{
    collection::Launcher,
    workspace::{InstallationView, launcher_label},
};
use gtk::{accessible::Property, prelude::*};
use std::{collections::BTreeMap, rc::Rc};

fn css_slug(launcher: &str) -> String {
    if launcher.eq_ignore_ascii_case("itch.io") {
        "itch".to_owned()
    } else {
        launcher.to_ascii_lowercase()
    }
}

fn set_launcher_tint(widget: &impl IsA<gtk::Widget>, launcher: &str) {
    for cls in [
        "gsa-launcher-steam",
        "gsa-launcher-lutris",
        "gsa-launcher-heroic",
        "gsa-launcher-faugus",
        "gsa-launcher-bottles",
        "gsa-launcher-itch",
        "gsa-launcher-manual",
    ] {
        widget.remove_css_class(cls);
    }
    widget.add_css_class(&format!("gsa-launcher-{}", css_slug(launcher)));
}

fn tint(widget: &impl IsA<gtk::Widget>, launcher: &str) {
    widget.add_css_class(&format!("gsa-launcher-{}", css_slug(launcher)));
}

pub(super) struct CardTagsSlot {
    pub row: gtk::Box,
    badge: gtk::Label,
    detail: gtk::Label,
    gsa_chip: gtk::Label,
    gs_chip: gtk::Label,
}

impl CardTagsSlot {
    pub fn new() -> Self {
        Self::build(false)
    }

    pub fn new_compact() -> Self {
        Self::build(true)
    }

    fn build(compact: bool) -> Self {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, if compact { 3 } else { 5 });
        let badge = gtk::Label::new(None);
        badge.add_css_class("gsa-launcher-tag");
        row.append(&badge);

        let detail = crate::desktop::label("", "metadata");
        detail.set_ellipsize(gtk::pango::EllipsizeMode::End);
        detail.set_lines(1);
        detail.set_visible(false);
        row.append(&detail);

        let gsa_chip = gtk::Label::new(Some(if compact { "gsa" } else { "gsa-run" }));
        gsa_chip.add_css_class("gsa-tweak-micro-chip");
        gsa_chip.add_css_class("gsa-accent");
        gsa_chip.set_visible(false);
        gsa_chip.set_tooltip_text(Some("Saved gsa-run launch profile overrides"));
        row.append(&gsa_chip);

        let gs_chip = gtk::Label::new(Some(if compact { "GS" } else { "Gamescope" }));
        gs_chip.add_css_class("gsa-tweak-micro-chip");
        gs_chip.add_css_class("gsa-good");
        gs_chip.set_visible(false);
        gs_chip.set_tooltip_text(Some("Gamescope enabled in gsa-run profile"));
        row.append(&gs_chip);

        Self {
            row,
            badge,
            detail,
            gsa_chip,
            gs_chip,
        }
    }

    pub fn bind(&self, game: &InstallationView, has_profile: bool, has_gamescope: bool) {
        self.badge.set_label(game.launcher);
        set_launcher_tint(&self.badge, game.launcher);
        let detail = if game.is_manual() {
            game.manual_profile.as_deref()
        } else {
            matches!(game.kind, "Flatpak" | "Snap").then_some(game.kind)
        };
        if let Some(text) = detail {
            self.detail.set_label(text);
            self.detail.set_tooltip_text(Some(text));
            self.detail.set_visible(true);
        } else {
            self.detail.set_visible(false);
        }
        self.gsa_chip.set_visible(has_profile);
        self.gs_chip.set_visible(has_gamescope);
    }
}

struct Choice {
    source: Option<Launcher>,
    button: gtk::ToggleButton,
    count: gtk::Label,
}

pub(super) struct LauncherFilters {
    pub root: gtk::Box,
    primary_slot: gtk::Box,
    launchers_sep: gtk::Separator,
    all: gtk::ToggleButton,
    choices: Vec<Choice>,
}

impl LauncherFilters {
    pub fn new() -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 3);
        root.set_visible(false);
        root.update_property(&[Property::Label("Filter library by launcher")]);

        let primary_slot = gtk::Box::new(gtk::Orientation::Vertical, 3);
        let launchers_sep = gtk::Separator::new(gtk::Orientation::Horizontal);
        launchers_sep.set_margin_top(4);
        launchers_sep.set_margin_bottom(4);

        let mut choices = Vec::new();
        let all = gtk::ToggleButton::new();

        for source in [
            None,
            Some(Launcher::Steam),
            Some(Launcher::Lutris),
            Some(Launcher::Heroic),
            Some(Launcher::Faugus),
            Some(Launcher::Bottles),
            Some(Launcher::Itch),
        ] {
            let caption = match source {
                None => "All Games",
                Some(launcher) => launcher_label(launcher),
            };
            let button = if let Some(launcher) = source {
                let button = gtk::ToggleButton::new();
                button.set_group(Some(&all));
                tint(&button, launcher_label(launcher));
                button
            } else {
                all.clone()
            };
            button.add_css_class("flat");
            button.add_css_class("gsa-rail-item");
            button.add_css_class("gsa-rail-toggle");
            button.add_css_class("gsa-launcher-filter");
            button.update_property(&[Property::Label(caption)]);

            let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            if let Some(launcher) = source {
                let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                dot.set_size_request(8, 8);
                dot.set_valign(gtk::Align::Center);
                dot.add_css_class("gsa-rail-launcher-dot");
                tint(&dot, launcher_label(launcher));
                content.append(&dot);
            } else {
                let icon = gtk::Image::from_icon_name("view-grid-symbolic");
                icon.set_pixel_size(16);
                content.append(&icon);
            }

            let text_lbl = gtk::Label::new(Some(caption));
            text_lbl.set_xalign(0.0);
            text_lbl.set_hexpand(true);
            text_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
            content.append(&text_lbl);

            let count = gtk::Label::new(Some("0"));
            count.add_css_class("gsa-rail-badge");
            count.add_css_class("gsa-rail-count-muted");
            count.add_css_class("gsa-launcher-count");
            count.set_valign(gtk::Align::Center);
            content.append(&count);

            button.set_child(Some(&content));
            button.connect_toggled(|btn| {
                if btn.is_active() {
                    btn.add_css_class("gsa-rail-item-active");
                } else {
                    btn.remove_css_class("gsa-rail-item-active");
                }
            });

            if source.is_none() {
                root.append(&button);
                root.append(&primary_slot);
                root.append(&launchers_sep);
            } else {
                button.set_visible(false);
                root.append(&button);
            }
            choices.push(Choice {
                source,
                button,
                count,
            });
        }
        all.set_active(true);
        all.add_css_class("gsa-rail-item-active");

        Self {
            root,
            primary_slot,
            launchers_sep,
            all,
            choices,
        }
    }

    pub fn append_primary_filter(&self, widget: &impl IsA<gtk::Widget>) {
        self.primary_slot.append(widget);
    }

    pub fn connect_changed(&self, changed: impl Fn(Option<Launcher>) + 'static) {
        let changed = Rc::new(changed);
        for choice in &self.choices {
            let source = choice.source;
            let changed = changed.clone();
            choice.button.connect_toggled(move |button| {
                if button.is_active() {
                    changed(source);
                }
            });
        }
    }

    pub fn update_counts(&self, matches: &BTreeMap<&'static str, usize>) {
        let total: usize = matches.values().sum();
        let mut visible_launchers = 0usize;
        for choice in &self.choices {
            let Some(source) = choice.source else {
                choice.count.set_label(&total.to_string());
                continue;
            };
            let count = matches.get(launcher_label(source));
            let available = count.is_some();
            if !available && choice.button.is_active() {
                self.select_all();
            }
            choice.button.set_visible(available);
            if let Some(count) = count {
                visible_launchers += 1;
                choice.count.set_label(&count.to_string());
                let noun = match (source, count) {
                    (Launcher::Manual, 1) => "matching saved profile",
                    (Launcher::Manual, _) => "matching saved profiles",
                    (_, 1) => "matching installation",
                    _ => "matching installations",
                };
                choice
                    .button
                    .update_property(&[Property::Description(&format!("{count} {noun}"))]);
            }
        }
        self.launchers_sep.set_visible(visible_launchers > 0);
        self.root.set_visible(!matches.is_empty());
    }

    pub fn select_all(&self) {
        self.all.set_active(true);
    }
}
