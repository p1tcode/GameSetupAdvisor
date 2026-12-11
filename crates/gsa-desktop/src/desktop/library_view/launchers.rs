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
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 5);
        let badge = gtk::Label::new(None);
        badge.add_css_class("gsa-launcher-tag");
        row.append(&badge);

        let detail = crate::desktop::label("", "metadata");
        detail.set_ellipsize(gtk::pango::EllipsizeMode::End);
        detail.set_lines(1);
        detail.set_visible(false);
        row.append(&detail);

        let gsa_chip = gtk::Label::new(Some("gsa-run"));
        gsa_chip.add_css_class("gsa-tweak-micro-chip");
        gsa_chip.add_css_class("gsa-accent");
        gsa_chip.set_visible(false);
        gsa_chip.set_tooltip_text(Some("Saved gsa-run launch profile overrides"));
        row.append(&gsa_chip);

        let gs_chip = gtk::Label::new(Some("Gamescope"));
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
    cell: gtk::FlowBoxChild,
    count: Option<gtk::Label>,
}

pub(super) struct LauncherFilters {
    pub row: gtk::FlowBox,
    all: gtk::ToggleButton,
    choices: Vec<Choice>,
}

impl LauncherFilters {
    pub fn new() -> Self {
        let row = gtk::FlowBox::builder()
            .halign(gtk::Align::Start)
            .selection_mode(gtk::SelectionMode::None)
            .min_children_per_line(1)
            .max_children_per_line(7)
            .column_spacing(6)
            .row_spacing(5)
            .visible(false)
            .build();
        row.update_property(&[Property::Label("Filter library by launcher")]);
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
                None => "All launchers",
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
            button.add_css_class("gsa-launcher-filter");
            button.update_property(&[Property::Label(caption)]);
            let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let inactive_icon = if source.is_none() {
                "view-grid-symbolic"
            } else {
                "media-record-symbolic"
            };
            let icon = gtk::Image::from_icon_name(inactive_icon);
            icon.set_pixel_size(12);
            content.append(&icon);
            content.append(&gtk::Label::new(Some(caption)));
            let count = source.map(|_| {
                let label = gtk::Label::new(None);
                label.add_css_class("gsa-launcher-count");
                content.append(&label);
                label
            });
            button.set_child(Some(&content));
            button.connect_toggled(move |button| {
                icon.set_icon_name(Some(if button.is_active() {
                    "object-select-symbolic"
                } else {
                    inactive_icon
                }));
            });
            let cell = gtk::FlowBoxChild::builder()
                .focusable(false)
                .child(&button)
                .build();
            row.insert(&cell, -1);
            choices.push(Choice {
                source,
                button,
                cell,
                count,
            });
        }
        all.set_active(true);
        Self { row, all, choices }
    }

    pub fn append_control(&self, widget: &impl IsA<gtk::Widget>) {
        let cell = gtk::FlowBoxChild::builder()
            .focusable(false)
            .child(widget)
            .build();
        self.row.insert(&cell, -1);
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
        for choice in &self.choices {
            let (Some(source), Some(label)) = (choice.source, &choice.count) else {
                continue;
            };
            let count = matches.get(launcher_label(source));
            let available = count.is_some();
            if !available && choice.button.is_active() {
                self.select_all();
            }
            choice.cell.set_visible(available);
            if let Some(count) = count {
                label.set_label(&count.to_string());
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
        self.row.set_visible(!matches.is_empty());
    }

    pub fn select_all(&self) {
        self.all.set_active(true);
    }
}
