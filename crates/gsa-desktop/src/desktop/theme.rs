//! Curated desktop color palettes layered cleanly on top of libadwaita semantic tokens.
use adw::prelude::*;
use gtk::glib;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemePalette {
    #[default]
    MidnightTelemetry,
    ConsoleNavy,
    CachyOsTeal,
    ObsidianCopper,
    AdwaitaNeutral,
}

impl ThemePalette {
    pub const ALL: [Self; 5] = [
        Self::MidnightTelemetry,
        Self::ConsoleNavy,
        Self::CachyOsTeal,
        Self::ObsidianCopper,
        Self::AdwaitaNeutral,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::MidnightTelemetry => "Midnight Telemetry",
            Self::ConsoleNavy => "Console Navy",
            Self::CachyOsTeal => "CachyOS Teal",
            Self::ObsidianCopper => "Obsidian & Copper",
            Self::AdwaitaNeutral => "Adwaita Neutral",
        }
    }

    pub const fn swatch_class(self) -> &'static str {
        match self {
            Self::MidnightTelemetry => "gsa-swatch-midnight",
            Self::ConsoleNavy => "gsa-swatch-navy",
            Self::CachyOsTeal => "gsa-swatch-teal",
            Self::ObsidianCopper => "gsa-swatch-copper",
            Self::AdwaitaNeutral => "gsa-swatch-neutral",
        }
    }

    pub const fn css(self, dark: bool) -> &'static str {
        match (self, dark) {
            (Self::MidnightTelemetry, true) => MIDNIGHT_DARK,
            (Self::MidnightTelemetry, false) => MIDNIGHT_LIGHT,
            (Self::ConsoleNavy, true) => NAVY_DARK,
            (Self::ConsoleNavy, false) => NAVY_LIGHT,
            (Self::CachyOsTeal, true) => TEAL_DARK,
            (Self::CachyOsTeal, false) => TEAL_LIGHT,
            (Self::ObsidianCopper, true) => COPPER_DARK,
            (Self::ObsidianCopper, false) => COPPER_LIGHT,
            (Self::AdwaitaNeutral, _) => "",
        }
    }
}

const MIDNIGHT_DARK: &str = r#"
@define-color window_bg_color #0E131D;
@define-color window_fg_color #E8EEF7;
@define-color view_bg_color #121926;
@define-color view_fg_color #E8EEF7;
@define-color headerbar_bg_color #131B2A;
@define-color headerbar_fg_color #E8EEF7;
@define-color headerbar_border_color alpha(#7DD3FC, 0.16);
@define-color headerbar_backdrop_color #0E131D;
@define-color headerbar_shade_color alpha(#04070D, 0.45);
@define-color card_bg_color #172133;
@define-color card_fg_color #E8EEF7;
@define-color card_shade_color alpha(#04070D, 0.36);
@define-color dialog_bg_color #151E2E;
@define-color dialog_fg_color #E8EEF7;
@define-color popover_bg_color #182336;
@define-color popover_fg_color #E8EEF7;
@define-color popover_shade_color alpha(#04070D, 0.42);
@define-color shade_color alpha(#04070D, 0.40);
@define-color accent_bg_color #0369A1;
@define-color accent_fg_color #FFFFFF;
@define-color accent_color #38BDF8;
@define-color warning_bg_color #B45309;
@define-color warning_fg_color #FFFFFF;
@define-color warning_color #F59E0B;
@define-color success_bg_color #047857;
@define-color success_fg_color #FFFFFF;
@define-color success_color #34D399;
@define-color error_bg_color #E11D48;
@define-color error_fg_color #FFFFFF;
@define-color error_color #FB7185;
@define-color destructive_bg_color #E11D48;
@define-color destructive_fg_color #FFFFFF;
@define-color destructive_color #FB7185;
"#;

const MIDNIGHT_LIGHT: &str = r#"
@define-color window_bg_color #EEF3FA;
@define-color window_fg_color #0F172A;
@define-color view_bg_color #F8FAFE;
@define-color view_fg_color #0F172A;
@define-color headerbar_bg_color #E3ECF7;
@define-color headerbar_fg_color #0F172A;
@define-color headerbar_border_color alpha(#0F172A, 0.12);
@define-color headerbar_backdrop_color #EDF2F9;
@define-color headerbar_shade_color alpha(#0F172A, 0.08);
@define-color card_bg_color #FFFFFF;
@define-color card_fg_color #0F172A;
@define-color card_shade_color alpha(#0F172A, 0.07);
@define-color dialog_bg_color #F4F7FC;
@define-color dialog_fg_color #0F172A;
@define-color popover_bg_color #FFFFFF;
@define-color popover_fg_color #0F172A;
@define-color popover_shade_color alpha(#0F172A, 0.10);
@define-color shade_color alpha(#0F172A, 0.08);
@define-color accent_bg_color #0369A1;
@define-color accent_fg_color #FFFFFF;
@define-color accent_color #0369A1;
@define-color warning_bg_color #B45309;
@define-color warning_fg_color #FFFFFF;
@define-color warning_color #B45309;
@define-color success_bg_color #047857;
@define-color success_fg_color #FFFFFF;
@define-color success_color #047857;
@define-color error_bg_color #E11D48;
@define-color error_fg_color #FFFFFF;
@define-color error_color #BE123C;
@define-color destructive_bg_color #E11D48;
@define-color destructive_fg_color #FFFFFF;
@define-color destructive_color #BE123C;
"#;

const NAVY_DARK: &str = r#"
@define-color window_bg_color #101722;
@define-color window_fg_color #EBF1FA;
@define-color view_bg_color #141D2B;
@define-color view_fg_color #EBF1FA;
@define-color headerbar_bg_color #162030;
@define-color headerbar_fg_color #EBF1FA;
@define-color headerbar_border_color alpha(#93C5FD, 0.16);
@define-color headerbar_backdrop_color #101722;
@define-color headerbar_shade_color alpha(#050810, 0.45);
@define-color card_bg_color #1B273A;
@define-color card_fg_color #EBF1FA;
@define-color card_shade_color alpha(#050810, 0.36);
@define-color dialog_bg_color #172233;
@define-color dialog_fg_color #EBF1FA;
@define-color popover_bg_color #1D2A3E;
@define-color popover_fg_color #EBF1FA;
@define-color popover_shade_color alpha(#050810, 0.42);
@define-color shade_color alpha(#050810, 0.40);
@define-color accent_bg_color #2563EB;
@define-color accent_fg_color #FFFFFF;
@define-color accent_color #60A5FA;
@define-color warning_bg_color #B45309;
@define-color warning_fg_color #FFFFFF;
@define-color warning_color #FBBF24;
@define-color success_bg_color #15803D;
@define-color success_fg_color #FFFFFF;
@define-color success_color #4ADE80;
@define-color error_bg_color #DC2626;
@define-color error_fg_color #FFFFFF;
@define-color error_color #F87171;
@define-color destructive_bg_color #DC2626;
@define-color destructive_fg_color #FFFFFF;
@define-color destructive_color #F87171;
"#;

const NAVY_LIGHT: &str = r#"
@define-color window_bg_color #EDF2FA;
@define-color window_fg_color #101B2D;
@define-color view_bg_color #F7FAFE;
@define-color view_fg_color #101B2D;
@define-color headerbar_bg_color #E1EAF6;
@define-color headerbar_fg_color #101B2D;
@define-color headerbar_border_color alpha(#101B2D, 0.12);
@define-color headerbar_backdrop_color #ECF1F9;
@define-color headerbar_shade_color alpha(#101B2D, 0.08);
@define-color card_bg_color #FFFFFF;
@define-color card_fg_color #101B2D;
@define-color card_shade_color alpha(#101B2D, 0.07);
@define-color dialog_bg_color #F3F6FC;
@define-color dialog_fg_color #101B2D;
@define-color popover_bg_color #FFFFFF;
@define-color popover_fg_color #101B2D;
@define-color popover_shade_color alpha(#101B2D, 0.10);
@define-color shade_color alpha(#101B2D, 0.08);
@define-color accent_bg_color #2563EB;
@define-color accent_fg_color #FFFFFF;
@define-color accent_color #1D4ED8;
@define-color warning_bg_color #B45309;
@define-color warning_fg_color #FFFFFF;
@define-color warning_color #B45309;
@define-color success_bg_color #15803D;
@define-color success_fg_color #FFFFFF;
@define-color success_color #15803D;
@define-color error_bg_color #DC2626;
@define-color error_fg_color #FFFFFF;
@define-color error_color #B91C1C;
@define-color destructive_bg_color #DC2626;
@define-color destructive_fg_color #FFFFFF;
@define-color destructive_color #B91C1C;
"#;

const TEAL_DARK: &str = r#"
@define-color window_bg_color #0D1619;
@define-color window_fg_color #E6F4F3;
@define-color view_bg_color #111D21;
@define-color view_fg_color #E6F4F3;
@define-color headerbar_bg_color #122026;
@define-color headerbar_fg_color #E6F4F3;
@define-color headerbar_border_color alpha(#5EEAD4, 0.16);
@define-color headerbar_backdrop_color #0D1619;
@define-color headerbar_shade_color alpha(#03090B, 0.45);
@define-color card_bg_color #17282F;
@define-color card_fg_color #E6F4F3;
@define-color card_shade_color alpha(#03090B, 0.36);
@define-color dialog_bg_color #142329;
@define-color dialog_fg_color #E6F4F3;
@define-color popover_bg_color #182B33;
@define-color popover_fg_color #E6F4F3;
@define-color popover_shade_color alpha(#03090B, 0.42);
@define-color shade_color alpha(#03090B, 0.40);
@define-color accent_bg_color #0F766E;
@define-color accent_fg_color #FFFFFF;
@define-color accent_color #2DD4BF;
@define-color warning_bg_color #B45309;
@define-color warning_fg_color #FFFFFF;
@define-color warning_color #F59E0B;
@define-color success_bg_color #15803D;
@define-color success_fg_color #FFFFFF;
@define-color success_color #4ADE80;
@define-color error_bg_color #E11D48;
@define-color error_fg_color #FFFFFF;
@define-color error_color #FB7185;
@define-color destructive_bg_color #E11D48;
@define-color destructive_fg_color #FFFFFF;
@define-color destructive_color #FB7185;
"#;

const TEAL_LIGHT: &str = r#"
@define-color window_bg_color #ECF6F5;
@define-color window_fg_color #0E2226;
@define-color view_bg_color #F6FBFA;
@define-color view_fg_color #0E2226;
@define-color headerbar_bg_color #DFEFED;
@define-color headerbar_fg_color #0E2226;
@define-color headerbar_border_color alpha(#0E2226, 0.12);
@define-color headerbar_backdrop_color #E9F4F3;
@define-color headerbar_shade_color alpha(#0E2226, 0.08);
@define-color card_bg_color #FFFFFF;
@define-color card_fg_color #0E2226;
@define-color card_shade_color alpha(#0E2226, 0.07);
@define-color dialog_bg_color #F2F9F8;
@define-color dialog_fg_color #0E2226;
@define-color popover_bg_color #FFFFFF;
@define-color popover_fg_color #0E2226;
@define-color popover_shade_color alpha(#0E2226, 0.10);
@define-color shade_color alpha(#0E2226, 0.08);
@define-color accent_bg_color #0F766E;
@define-color accent_fg_color #FFFFFF;
@define-color accent_color #0F766E;
@define-color warning_bg_color #B45309;
@define-color warning_fg_color #FFFFFF;
@define-color warning_color #B45309;
@define-color success_bg_color #15803D;
@define-color success_fg_color #FFFFFF;
@define-color success_color #15803D;
@define-color error_bg_color #E11D48;
@define-color error_fg_color #FFFFFF;
@define-color error_color #BE123C;
@define-color destructive_bg_color #E11D48;
@define-color destructive_fg_color #FFFFFF;
@define-color destructive_color #BE123C;
"#;

const COPPER_DARK: &str = r#"
@define-color window_bg_color #141210;
@define-color window_fg_color #F4EFEA;
@define-color view_bg_color #1A1714;
@define-color view_fg_color #F4EFEA;
@define-color headerbar_bg_color #1D1916;
@define-color headerbar_fg_color #F4EFEA;
@define-color headerbar_border_color alpha(#FDBA74, 0.16);
@define-color headerbar_backdrop_color #141210;
@define-color headerbar_shade_color alpha(#080605, 0.45);
@define-color card_bg_color #241F1B;
@define-color card_fg_color #F4EFEA;
@define-color card_shade_color alpha(#080605, 0.36);
@define-color dialog_bg_color #201B18;
@define-color dialog_fg_color #F4EFEA;
@define-color popover_bg_color #26211D;
@define-color popover_fg_color #F4EFEA;
@define-color popover_shade_color alpha(#080605, 0.42);
@define-color shade_color alpha(#080605, 0.40);
@define-color accent_bg_color #9A4E10;
@define-color accent_fg_color #FFFFFF;
@define-color accent_color #EC9A4C;
@define-color warning_bg_color #9A6304;
@define-color warning_fg_color #FFFFFF;
@define-color warning_color #F5B942;
@define-color success_bg_color #276749;
@define-color success_fg_color #FFFFFF;
@define-color success_color #6CC58A;
@define-color error_bg_color #C53030;
@define-color error_fg_color #FFFFFF;
@define-color error_color #F07167;
@define-color destructive_bg_color #C53030;
@define-color destructive_fg_color #FFFFFF;
@define-color destructive_color #F07167;
"#;

const COPPER_LIGHT: &str = r#"
@define-color window_bg_color #F5F1EC;
@define-color window_fg_color #1F1A16;
@define-color view_bg_color #FAF8F5;
@define-color view_fg_color #1F1A16;
@define-color headerbar_bg_color #EAE3DA;
@define-color headerbar_fg_color #1F1A16;
@define-color headerbar_border_color alpha(#1F1A16, 0.12);
@define-color headerbar_backdrop_color #F2EDE7;
@define-color headerbar_shade_color alpha(#1F1A16, 0.08);
@define-color card_bg_color #FFFFFF;
@define-color card_fg_color #1F1A16;
@define-color card_shade_color alpha(#1F1A16, 0.07);
@define-color dialog_bg_color #F7F4EF;
@define-color dialog_fg_color #1F1A16;
@define-color popover_bg_color #FFFFFF;
@define-color popover_fg_color #1F1A16;
@define-color popover_shade_color alpha(#1F1A16, 0.10);
@define-color shade_color alpha(#1F1A16, 0.08);
@define-color accent_bg_color #9A4E10;
@define-color accent_fg_color #FFFFFF;
@define-color accent_color #9A4E10;
@define-color warning_bg_color #9A6304;
@define-color warning_fg_color #FFFFFF;
@define-color warning_color #9A6304;
@define-color success_bg_color #276749;
@define-color success_fg_color #FFFFFF;
@define-color success_color #276749;
@define-color error_bg_color #C53030;
@define-color error_fg_color #FFFFFF;
@define-color error_color #B91C1C;
@define-color destructive_bg_color #C53030;
@define-color destructive_fg_color #FFFFFF;
@define-color destructive_color #B91C1C;
"#;

pub(super) struct ThemeState {
    display: Option<gtk::gdk::Display>,
    provider: gtk::CssProvider,
    palette: Cell<ThemePalette>,
    palette_buttons: RefCell<Vec<(ThemePalette, glib::WeakRef<gtk::CheckButton>)>>,
    scheme_buttons: RefCell<Vec<(adw::ColorScheme, glib::WeakRef<gtk::CheckButton>)>>,
    syncing: Cell<bool>,
}

impl Drop for ThemeState {
    fn drop(&mut self) {
        if let Some(display) = &self.display {
            gtk::style_context_remove_provider_for_display(display, &self.provider);
        }
    }
}

impl ThemeState {
    pub(super) fn new(display: &gtk::gdk::Display) -> Rc<Self> {
        Self::new_opt(Some(display))
    }

    pub(super) fn new_opt(display: Option<&gtk::gdk::Display>) -> Rc<Self> {
        let provider = gtk::CssProvider::new();
        if let Some(display) = display {
            gtk::style_context_add_provider_for_display(
                display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
            );
        }
        let state = Rc::new(Self {
            display: display.cloned(),
            provider,
            palette: Cell::new(ThemePalette::default()),
            palette_buttons: RefCell::new(Vec::new()),
            scheme_buttons: RefCell::new(Vec::new()),
            syncing: Cell::new(false),
        });
        let manager = adw::StyleManager::default();
        manager.set_color_scheme(adw::ColorScheme::Default);
        state.apply_css(manager.is_dark());
        let weak = Rc::downgrade(&state);
        manager.connect_dark_notify(move |manager| {
            if let Some(state) = weak.upgrade() {
                state.apply_css(manager.is_dark());
            }
        });
        state
    }

    pub(super) fn palette(&self) -> ThemePalette {
        self.palette.get()
    }

    pub(super) fn is_syncing(&self) -> bool {
        self.syncing.get()
    }

    pub(super) fn set_palette(&self, palette: ThemePalette) {
        if self.syncing.get() {
            return;
        }
        self.palette.set(palette);
        let dark = adw::StyleManager::default().is_dark();
        self.apply_css(dark);
        let mut to_activate = Vec::new();
        self.palette_buttons
            .borrow_mut()
            .retain(|(p, button)| match button.upgrade() {
                Some(btn) => {
                    if *p == palette && !btn.is_active() {
                        to_activate.push(btn);
                    }
                    true
                }
                None => false,
            });
        self.syncing.set(true);
        for btn in to_activate {
            btn.set_active(true);
        }
        self.syncing.set(false);
    }

    pub(super) fn set_color_scheme(&self, scheme: adw::ColorScheme) {
        if self.syncing.get() {
            return;
        }
        adw::StyleManager::default().set_color_scheme(scheme);
        let mut to_activate = Vec::new();
        self.scheme_buttons
            .borrow_mut()
            .retain(|(s, button)| match button.upgrade() {
                Some(btn) => {
                    if *s == scheme && !btn.is_active() {
                        to_activate.push(btn);
                    }
                    true
                }
                None => false,
            });
        self.syncing.set(true);
        for btn in to_activate {
            btn.set_active(true);
        }
        self.syncing.set(false);
    }

    pub(super) fn register_palette_button(&self, palette: ThemePalette, button: &gtk::CheckButton) {
        self.palette_buttons
            .borrow_mut()
            .push((palette, button.downgrade()));
    }

    pub(super) fn register_scheme_button(
        &self,
        scheme: adw::ColorScheme,
        button: &gtk::CheckButton,
    ) {
        self.scheme_buttons
            .borrow_mut()
            .push((scheme, button.downgrade()));
    }

    fn apply_css(&self, dark: bool) {
        self.provider.load_from_string(self.palette.get().css(dark));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_palettes_have_distinct_dark_and_light_css_tokens() {
        for palette in ThemePalette::ALL {
            assert!(!palette.label().is_empty());
            assert!(!palette.swatch_class().is_empty());
            let dark = palette.css(true);
            let light = palette.css(false);
            if palette == ThemePalette::AdwaitaNeutral {
                assert!(dark.is_empty());
                assert!(light.is_empty());
            } else {
                assert_ne!(
                    dark, light,
                    "{palette:?} must define distinct dark and light palettes"
                );
                for token in [
                    "@define-color window_bg_color",
                    "@define-color card_bg_color",
                    "@define-color headerbar_bg_color",
                    "@define-color accent_bg_color",
                    "@define-color accent_color",
                    "@define-color warning_color",
                    "@define-color success_color",
                    "@define-color error_color",
                ] {
                    assert!(dark.contains(token), "{palette:?} dark missing {token}");
                    assert!(light.contains(token), "{palette:?} light missing {token}");
                }
            }
        }
    }

    #[test]
    fn custom_palettes_meet_wcag_aa_contrast_for_semantic_bg_fg_pairs() {
        fn parse_hex(css: &str, name: &str) -> (f64, f64, f64) {
            let prefix = format!("@define-color {name} #");
            let line = css
                .lines()
                .find(|l| l.trim_start().starts_with(&prefix))
                .unwrap_or_else(|| panic!("missing {name}"));
            let hex = line
                .trim_start()
                .strip_prefix(&prefix)
                .unwrap()
                .trim_end_matches(';')
                .trim();
            let v = u32::from_str_radix(hex, 16).unwrap();
            let c = |shift: u32| {
                let s = f64::from((v >> shift) & 0xffu32) / 255.0;
                if s <= 0.03928 {
                    s / 12.92
                } else {
                    ((s + 0.055) / 1.055).powf(2.4)
                }
            };
            (c(16), c(8), c(0))
        }
        fn contrast(css: &str, bg: &str, fg: &str) -> f64 {
            let lum = |(r, g, b)| 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let (l1, l2) = (lum(parse_hex(css, bg)), lum(parse_hex(css, fg)));
            let (hi, lo) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
            (hi + 0.05) / (lo + 0.05)
        }
        for palette in ThemePalette::ALL
            .into_iter()
            .filter(|p| *p != ThemePalette::AdwaitaNeutral)
        {
            for dark in [true, false] {
                let css = palette.css(dark);
                for (bg, fg) in [
                    ("accent_bg_color", "accent_fg_color"),
                    ("warning_bg_color", "warning_fg_color"),
                    ("success_bg_color", "success_fg_color"),
                    ("error_bg_color", "error_fg_color"),
                ] {
                    let ratio = contrast(css, bg, fg);
                    assert!(
                        ratio >= 4.5,
                        "{palette:?} (dark={dark}) {bg}/{fg} contrast {ratio:.2}:1 < 4.5:1"
                    );
                }
            }
        }
    }
}
