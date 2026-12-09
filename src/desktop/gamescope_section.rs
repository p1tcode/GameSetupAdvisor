//! Compact, typed Gamescope Compositor configuration UI mounted inside `TweaksView`
//! for both **Global Launch Profile** (baseline defaults) and per-game **Tweaks Catalog**
//! (per-game ON/OFF switch + field-level override/clear of inherited Global values).
use super::{label, show_toast};
use crate::gamescope_profile::{
    GamescopeBackend, GamescopeDrmMode, GamescopeFilter, GamescopeOrientation, GamescopeScaler,
    GamescopeWindowMode, GsaGamescopeConfig, is_valid_decimal, is_valid_pci_device_id,
};
use adw::prelude::*;
use gtk::glib;
use std::{cell::Cell, rc::Rc};

pub(super) struct GamescopeSectionArgs {
    pub is_global_page: bool,
    pub read_only: bool,
    pub two_cols: bool,
    pub query: String,
    pub global_cfg: GsaGamescopeConfig,
    pub game_cfg: GsaGamescopeConfig,
    pub external_steam_cfg: Option<GsaGamescopeConfig>,
    pub host_gamescope_installed: Option<bool>,
    pub adv_expanded: Rc<Cell<Option<bool>>>,
    pub on_update: Rc<dyn Fn(Option<GsaGamescopeConfig>)>,
}

/// Build the Gamescope section widget (returns `None` when filtered out by an unrelated search).
pub(super) fn build(args: GamescopeSectionArgs) -> Option<gtk::Box> {
    let effective = if args.is_global_page {
        args.global_cfg.clone()
    } else {
        args.global_cfg.merge_with(&args.game_cfg)
    };
    let is_enabled = effective.enabled == Some(true);
    let has_per_game = !args.is_global_page && !args.game_cfg.is_empty();
    let has_global_defaults = !args.global_cfg.is_empty();

    let q = args.query.trim().to_ascii_lowercase();
    let adv_keywords = [
        "cursor",
        "grab",
        "scaler",
        "scale",
        "orient",
        "display",
        "vulkan",
        "device",
        "drm",
        "unfocused",
        "framerate",
        "flip",
        "realtime",
        "rt",
        "itm",
        "nits",
        "gamut",
        "color",
        "sensitivity",
        "mouse",
        "wayland",
        "steam",
        "backend",
        "xwayland",
        "composition",
        "layer",
        "keep",
    ];
    let basic_keywords = [
        "gamescope",
        "resolution",
        "width",
        "height",
        "fullscreen",
        "borderless",
        "window",
        "refresh",
        "fsr",
        "nis",
        "upscal",
        "filter",
        "sharp",
        "hdr",
        "vrr",
        "adaptive",
        "mangoapp",
        "compositor",
    ];
    if !q.is_empty()
        && !basic_keywords
            .iter()
            .any(|k| q.contains(k) || k.contains(&q))
        && !adv_keywords.iter().any(|k| q.contains(k) || k.contains(&q))
    {
        return None;
    }
    let query_matches_adv =
        !q.is_empty() && adv_keywords.iter().any(|k| q.contains(k) || k.contains(&q));

    let section = gtk::Box::new(gtk::Orientation::Vertical, 8);
    section.add_css_class("gsa-tweak-section");
    section.add_css_class("gsa-gamescope-section");
    if is_enabled {
        section.add_css_class("gsa-gamescope-active");
    }
    section.set_widget_name("gsa-category-gamescope");

    // ── Header row ────────────────────────────────────────────────────────
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    head.add_css_class("gsa-tweak-section-head");

    let title_lbl = super::heading("Gamescope Compositor", "heading", 2);
    title_lbl.set_wrap(false);
    title_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title_lbl.set_width_chars(0);
    head.append(&title_lbl);

    let help_tip = if args.is_global_page {
        "Configure your monitor's baseline Gamescope defaults here (e.g. 4K output, Fullscreen, VRR). Leave the master switch OFF globally if you prefer to enable Gamescope per game while inheriting these defaults."
    } else {
        "Run this game inside Gamescope via gsa-run (allowing Steam Launch Options to stay just `gsa-run %command%`). Turning Gamescope ON here inherits your Global defaults, and any individual option can be overridden or cleared for this game only."
    };
    let help = gtk::Image::from_icon_name("dialog-question-symbolic");
    help.set_pixel_size(15);
    help.set_opacity(0.65);
    help.set_valign(gtk::Align::Center);
    help.set_tooltip_text(Some(help_tip));
    head.append(&help);

    let (status_text, status_cls) = if args.is_global_page {
        if is_enabled {
            ("Enabled globally", "gsa-good")
        } else if has_global_defaults {
            ("Defaults saved · off globally", "gsa-accent")
        } else {
            ("Off", "gsa-neutral")
        }
    } else if is_enabled {
        if args.game_cfg.enabled == Some(true) || has_per_game {
            ("Active · This game", "gsa-good")
        } else {
            ("Inherited · Global", "gsa-accent")
        }
    } else if args.game_cfg.enabled == Some(false) && args.global_cfg.enabled == Some(true) {
        ("Disabled for this game", "gsa-medium")
    } else if has_global_defaults {
        ("Off · Global defaults ready", "gsa-neutral")
    } else {
        ("Off", "gsa-neutral")
    };
    let status_pill = gtk::Label::builder()
        .label(status_text)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .width_chars(0)
        .valign(gtk::Align::Center)
        .build();
    status_pill.add_css_class("gsa-tweak-micro-chip");
    status_pill.add_css_class(status_cls);
    head.append(&status_pill);

    if args.host_gamescope_installed == Some(false) {
        let missing_pill = gtk::Label::builder()
            .label("gamescope not installed")
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .width_chars(0)
            .valign(gtk::Align::Center)
            .build();
        missing_pill.add_css_class("gsa-tweak-micro-chip");
        missing_pill.add_css_class("gsa-medium");
        missing_pill.set_widget_name("gsa-gamescope-missing-badge");
        missing_pill.set_tooltip_text(Some(
            "The `gamescope` binary was not found on this system's PATH. Install gamescope for Gamescope launch options to run.",
        ));
        head.append(&missing_pill);
    }

    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    head.append(&spacer);

    // Reset per-game overrides to Global
    if !args.is_global_page && !args.read_only && has_per_game {
        let reset_btn = gtk::Button::builder()
            .icon_name("edit-undo-symbolic")
            .tooltip_text("Clear all per-game Gamescope overrides (revert to Global)")
            .valign(gtk::Align::Center)
            .build();
        reset_btn.add_css_class("flat");
        reset_btn.add_css_class("gsa-tweak-help-btn");
        reset_btn.set_widget_name("gsa-gamescope-reset");
        let on_upd = args.on_update.clone();
        reset_btn.connect_clicked(move |_| {
            on_upd(None);
        });
        head.append(&reset_btn);
    }

    section.append(&head);

    // ── Dedicated, clearly labeled Master Enable row ──────────────────────
    if !args.read_only {
        let master_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        master_row.add_css_class("gsa-gamescope-master-row");
        if is_enabled {
            master_row.add_css_class("gsa-gamescope-master-on");
        }
        master_row.set_widget_name("gsa-gamescope-master-row");

        let master_text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        master_text.set_hexpand(true);
        let master_title = if args.is_global_page {
            "Enable Gamescope for all games by default"
        } else {
            "Enable Gamescope for this game"
        };
        let master_subtitle = if args.is_global_page {
            if is_enabled {
                "Every game launched through gsa-run will start inside Gamescope unless turned off per game."
            } else {
                "Leave OFF to store your monitor defaults below and turn Gamescope ON only for individual games."
            }
        } else if is_enabled {
            if args.game_cfg.enabled == Some(true) || has_per_game {
                "Active for this game via gsa-run. Steam Launch Options can stay `gsa-run %command%`."
            } else {
                "Inherited ON from Global Gamescope Config — turn OFF to disable for this game only."
            }
        } else if args.game_cfg.enabled == Some(false) && args.global_cfg.enabled == Some(true) {
            "Disabled for this game only (overrides Global Gamescope Config)."
        } else if has_global_defaults {
            "Turn ON to wrap this game in Gamescope using your Global defaults and any overrides below."
        } else {
            "Turn ON to launch this game inside Gamescope via gsa-run."
        };
        let m_title_lbl = label(master_title, "heading");
        m_title_lbl.set_xalign(0.0);
        let m_sub_lbl = label(master_subtitle, "metadata");
        m_sub_lbl.set_xalign(0.0);
        master_text.append(&m_title_lbl);
        master_text.append(&m_sub_lbl);
        master_row.append(&master_text);

        let master_sw = gtk::Switch::new();
        master_sw.set_valign(gtk::Align::Center);
        master_sw.set_active(is_enabled);
        master_sw.set_widget_name("gsa-gamescope-enabled-switch");
        master_sw.update_property(&[gtk::accessible::Property::Label(master_title)]);
        master_sw.set_tooltip_text(Some(master_subtitle));
        let is_global = args.is_global_page;
        let g_enabled = args.global_cfg.enabled == Some(true);
        let cur_layer = if is_global {
            args.global_cfg.clone()
        } else {
            args.game_cfg.clone()
        };
        let on_upd = args.on_update.clone();
        master_sw.connect_state_set(move |_, active| {
            let mut next = cur_layer.clone();
            if is_global {
                next.enabled = if active { Some(true) } else { None };
            } else if active {
                next.enabled = if g_enabled { None } else { Some(true) };
            } else {
                next.enabled = if g_enabled { Some(false) } else { None };
            }
            on_upd(if next.is_empty() { None } else { Some(next) });
            glib::Propagation::Stop
        });
        master_row.append(&master_sw);
        section.append(&master_row);
    }

    // ── Separate 1-click import banner when outer Steam Gamescope flags exist ─
    if !args.is_global_page
        && !args.read_only
        && let Some(ext_cfg) = args.external_steam_cfg.clone()
    {
        let import_banner = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        import_banner.add_css_class("gsa-gamescope-import-banner");
        import_banner.set_widget_name("gsa-gamescope-import-banner");

        let imp_text = gtk::Box::new(gtk::Orientation::Vertical, 1);
        imp_text.set_hexpand(true);
        let imp_title = label("Steam Gamescope flags detected", "caption-heading");
        imp_title.set_xalign(0.0);
        let imp_sub = label(
            "Copy your current Steam Launch Options flags into this game's GSA config so Steam can use just `gsa-run %command%`.",
            "metadata",
        );
        imp_sub.set_xalign(0.0);
        imp_text.append(&imp_title);
        imp_text.append(&imp_sub);
        import_banner.append(&imp_text);

        let import_btn = gtk::Button::with_label("Import Steam flags");
        import_btn.add_css_class("gsa-goverlay-copy");
        import_btn.set_valign(gtk::Align::Center);
        import_btn.set_widget_name("gsa-gamescope-import");
        import_btn.set_tooltip_text(Some(
            "Copy your current Steam Gamescope flags into this game's GSA profile so you can shorten Steam Launch Options to `gsa-run %command%`",
        ));
        let on_upd = args.on_update.clone();
        import_btn.connect_clicked(move |btn| {
            on_upd(Some(ext_cfg.clone()));
            show_toast(
                btn,
                "Imported Steam Gamescope flags — click Apply below, then simplify Steam to `gsa-run %command%`",
            );
        });
        import_banner.append(&import_btn);
        section.append(&import_banner);
    }

    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_top(4);

    // Shared closure helper to mutate current layer (`global_cfg` on Global page, `game_cfg` on game page)
    let layer_base = Rc::new(if args.is_global_page {
        args.global_cfg.clone()
    } else {
        args.game_cfg.clone()
    });
    let global_base = Rc::new(args.global_cfg.clone());
    let is_global = args.is_global_page;
    let read_only = args.read_only;
    let on_update = args.on_update.clone();

    let mutate = {
        let layer_base = layer_base.clone();
        let on_update = on_update.clone();
        Rc::new(move |f: Box<dyn FnOnce(&mut GsaGamescopeConfig)>| {
            let mut next = (*layer_base).clone();
            f(&mut next);
            on_update(if next.is_empty() { None } else { Some(next) });
        })
    };

    // ── 1. Highlighted "Essentials — Get it working" block ────────────────
    let essentials = gtk::Box::new(gtk::Orientation::Vertical, 6);
    essentials.add_css_class("gsa-gamescope-essentials");
    let ess_head = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let ess_lbl = label("ESSENTIALS — GET IT WORKING", "caption-heading");
    ess_lbl.add_css_class("gsa-section-accent");
    ess_head.append(&ess_lbl);
    let ess_note = gtk::Label::builder()
        .label(if is_global {
            "Baseline defaults inherited by games"
        } else {
            "Blank / Inherit uses Global; override or clear any field below"
        })
        .xalign(1.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .width_chars(0)
        .hexpand(true)
        .build();
    ess_note.add_css_class("gsa-tweak-key");
    ess_head.append(&ess_note);
    essentials.append(&ess_head);

    let mut ess_rows: Vec<gtk::Box> = Vec::new();

    // Output Resolution (-W x -H)
    ess_rows.push(build_resolution_row(
        "Output resolution",
        "-W / -H",
        "Monitor / display output resolution (e.g. 3840×2160 for 4K).",
        &[
            ("1920×1080", 1920, 1080),
            ("2560×1440", 2560, 1440),
            ("3440×1440", 3440, 1440),
            ("3840×2160", 3840, 2160),
        ],
        (global_base.output_width, global_base.output_height),
        (layer_base.output_width, layer_base.output_height),
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |w, h| {
                m(Box::new(move |c| {
                    c.output_width = w;
                    c.output_height = h;
                }));
            })
        },
    ));

    // Nested / Game Resolution (-w x -h)
    ess_rows.push(build_resolution_row(
        "Game render resolution",
        "-w / -h",
        "Internal resolution rendered by the game (upscaled to Output resolution when smaller).",
        &[
            ("1280×720", 1280, 720),
            ("1920×1080", 1920, 1080),
            ("2560×1440", 2560, 1440),
            ("3440×1440", 3440, 1440),
            ("3840×2160", 3840, 2160),
        ],
        (global_base.nested_width, global_base.nested_height),
        (layer_base.nested_width, layer_base.nested_height),
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |w, h| {
                m(Box::new(move |c| {
                    c.nested_width = w;
                    c.nested_height = h;
                }));
            })
        },
    ));

    // Window mode (-f / -b / Windowed)
    ess_rows.push(build_enum_row(
        "Window mode",
        "-f / -b",
        "Fullscreen (-f), Borderless (-b), or Windowed.",
        &GamescopeWindowMode::ALL,
        GamescopeWindowMode::label,
        global_base.window_mode,
        layer_base.window_mode,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| {
                m(Box::new(move |c| c.window_mode = val));
            })
        },
    ));

    // Refresh rate (-r)
    ess_rows.push(build_u32_row(
        "Refresh rate (Hz)",
        "-r",
        "Target foreground game refresh rate in Hz (e.g. 120, 144, 240).",
        &["60", "120", "144", "165", "240"],
        1,
        65536,
        global_base.refresh_rate,
        layer_base.refresh_rate,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| {
                m(Box::new(move |c| c.refresh_rate = val));
            })
        },
    ));

    // Upscaler filter (-F)
    ess_rows.push(build_enum_row(
        "Upscaler filter",
        "-F",
        "Gamescope spatial upscaling filter (FSR 1.0, NVIDIA NIS, Linear, Nearest, Pixel, SGSR).",
        &GamescopeFilter::ALL,
        GamescopeFilter::label,
        global_base.upscaler_filter,
        layer_base.upscaler_filter,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| {
                m(Box::new(move |c| c.upscaler_filter = val));
            })
        },
    ));

    // Sharpness (--fsr-sharpness)
    ess_rows.push(build_i32_row(
        "Upscaler sharpness",
        "--fsr-sharpness",
        "Sharpness for FSR/NIS from 0 (maximum sharpness) to 20 (minimum sharpness).",
        &["0", "2", "5", "10", "15"],
        0,
        20,
        global_base.sharpness,
        layer_base.sharpness,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| {
                m(Box::new(move |c| c.sharpness = val));
            })
        },
    ));

    // Essentials switches: HDR, Adaptive Sync, MangoApp
    ess_rows.push(build_bool_row(
        "Enable HDR output",
        "--hdr-enabled",
        "Enable HDR10 output through Gamescope (pair with PROTON_ENABLE_HDR=1 when needed).",
        global_base.hdr_enabled,
        layer_base.hdr_enabled,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.hdr_enabled = val)))
        },
    ));
    ess_rows.push(build_bool_row(
        "Adaptive Sync (VRR)",
        "--adaptive-sync",
        "Enable Variable Refresh Rate / FreeSync / G-Sync if supported by your monitor.",
        global_base.adaptive_sync,
        layer_base.adaptive_sync,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.adaptive_sync = val)))
        },
    ));
    ess_rows.push(build_bool_row(
        "MangoApp overlay",
        "--mangoapp",
        "Use Gamescope's native MangoApp performance HUD instead of wrapping mangohud.",
        global_base.mangoapp,
        layer_base.mangoapp,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.mangoapp = val)))
        },
    ));

    essentials.append(&layout_rows(ess_rows, args.two_cols));
    body.append(&essentials);

    // ── 2. Prominent collapsible "Advanced Gamescope Options" card ────────
    let adv_active = effective.advanced_active_count();
    let adv_open = query_matches_adv || args.adv_expanded.get().unwrap_or(adv_active > 0);

    let adv_card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    adv_card.add_css_class("gsa-gamescope-advanced-card");
    if adv_active > 0 {
        adv_card.add_css_class("gsa-gamescope-advanced-has-active");
    }

    let adv_head_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let adv_icon = gtk::Image::from_icon_name("preferences-other-symbolic");
    adv_icon.set_pixel_size(18);
    adv_icon.set_valign(gtk::Align::Center);
    adv_icon.add_css_class("gsa-gamescope-adv-icon");
    adv_head_row.append(&adv_icon);

    let adv_titles = gtk::Box::new(gtk::Orientation::Vertical, 2);
    adv_titles.set_hexpand(true);
    let adv_title_lbl = gtk::Label::builder()
        .label("Advanced Gamescope Options")
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .width_chars(0)
        .build();
    adv_title_lbl.add_css_class("heading");
    adv_title_lbl.add_css_class("gsa-gamescope-adv-title");
    let adv_sub_lbl = gtk::Label::builder()
        .label("Input & Cursor · Display & Scaling · Refresh & Pacing · HDR & Color · Session")
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .width_chars(0)
        .build();
    adv_sub_lbl.add_css_class("metadata");
    adv_titles.append(&adv_title_lbl);
    adv_titles.append(&adv_sub_lbl);
    adv_head_row.append(&adv_titles);

    let adv_badge_text = if adv_active > 0 {
        format!("{adv_active} active")
    } else {
        "31 options".to_owned()
    };
    let adv_badge = gtk::Label::new(Some(&adv_badge_text));
    adv_badge.add_css_class("gsa-tweak-micro-chip");
    adv_badge.add_css_class(if adv_active > 0 {
        "gsa-good"
    } else {
        "gsa-accent"
    });
    adv_badge.set_valign(gtk::Align::Center);
    adv_head_row.append(&adv_badge);

    let adv_chevron_box = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    adv_chevron_box.add_css_class("gsa-gamescope-adv-pill");
    adv_chevron_box.set_valign(gtk::Align::Center);
    let adv_chevron_lbl = gtk::Label::new(Some(if adv_open { "Hide" } else { "Show" }));
    let adv_chevron_icon = gtk::Image::from_icon_name(if adv_open {
        "pan-up-symbolic"
    } else {
        "pan-down-symbolic"
    });
    adv_chevron_icon.set_pixel_size(14);
    adv_chevron_box.append(&adv_chevron_lbl);
    adv_chevron_box.append(&adv_chevron_icon);
    adv_head_row.append(&adv_chevron_box);

    let adv_toggle_btn = gtk::Button::builder()
        .child(&adv_head_row)
        .tooltip_text("Expand or collapse all 31 advanced Gamescope flags")
        .build();
    adv_toggle_btn.add_css_class("flat");
    adv_toggle_btn.add_css_class("gsa-gamescope-advanced-btn");
    adv_toggle_btn.set_widget_name("gsa-gamescope-advanced-expander");
    adv_card.append(&adv_toggle_btn);

    let adv_box = gtk::Box::new(gtk::Orientation::Vertical, 10);
    adv_box.add_css_class("gsa-gamescope-advanced-body");
    adv_box.set_visible(adv_open);
    {
        let adv_cell = args.adv_expanded.clone();
        let box_w = adv_box.downgrade();
        let lbl_w = adv_chevron_lbl.downgrade();
        let ic_w = adv_chevron_icon.downgrade();
        adv_toggle_btn.connect_clicked(move |_| {
            let Some(b) = box_w.upgrade() else {
                return;
            };
            let next = !b.is_visible();
            b.set_visible(next);
            adv_cell.set(Some(next));
            if let Some(l) = lbl_w.upgrade() {
                l.set_label(if next { "Hide" } else { "Show" });
            }
            if let Some(ic) = ic_w.upgrade() {
                ic.set_icon_name(Some(if next {
                    "pan-up-symbolic"
                } else {
                    "pan-down-symbolic"
                }));
            }
        });
    }

    // 2a. Input & Cursor (put first in Advanced since users often tweak cursor grab/scale per game!)
    let mut input_rows = Vec::new();
    input_rows.push(build_bool_row(
        "Force grab cursor",
        "--force-grab-cursor",
        "Always keep cursor locked in relative mouse mode (helpful for RTS/FPS games like Dawn of War IV).",
        global_base.force_grab_cursor,
        layer_base.force_grab_cursor,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.force_grab_cursor = val)))
        },
    ));
    input_rows.push(build_u32_row(
        "Cursor scale height",
        "--cursor-scale-height",
        "Base output height to linearly scale the mouse cursor against (e.g. 1080 on a 4K display).",
        &["720", "1080", "1440"],
        1,
        65536,
        global_base.cursor_scale_height,
        layer_base.cursor_scale_height,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.cursor_scale_height = val)))
        },
    ));
    input_rows.push(build_bool_row(
        "Grab keyboard",
        "-g",
        "Grab keyboard input while the nested Gamescope window is focused.",
        global_base.grab_keyboard,
        layer_base.grab_keyboard,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.grab_keyboard = val)))
        },
    ));
    input_rows.push(build_validated_text_row(
        "Mouse sensitivity",
        "-s",
        "Multiply mouse movement by a positive decimal factor (e.g. 1.0, 1.5, 0.75).",
        &["0.5", "0.75", "1.0", "1.5", "2.0"],
        "1.0",
        is_valid_decimal,
        "Enter a positive decimal like 1.5.",
        global_base.mouse_sensitivity.as_deref(),
        layer_base.mouse_sensitivity.as_deref(),
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.mouse_sensitivity = val)))
        },
    ));
    input_rows.push(build_i32_row(
        "Hide cursor delay (ms)",
        "-C",
        "Hide idle mouse cursor after N milliseconds.",
        &["0", "1000", "3000", "5000"],
        0,
        600_000,
        global_base.hide_cursor_delay,
        layer_base.hide_cursor_delay,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.hide_cursor_delay = val)))
        },
    ));
    adv_box.append(&adv_subgroup("Input & Cursor", input_rows, args.two_cols));

    // 2b. Display & Scaling
    let mut disp_rows = Vec::new();
    disp_rows.push(build_enum_row(
        "Scaler mode",
        "-S",
        "How Gamescope scales nested output into the display (auto, integer, fit, fill, stretch).",
        &GamescopeScaler::ALL,
        GamescopeScaler::label,
        global_base.scaler,
        layer_base.scaler,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.scaler = val)))
        },
    ));
    disp_rows.push(build_validated_text_row(
        "Maximum scale factor",
        "-m",
        "Cap Gamescope's maximum scale multiplier (e.g. 2.0).",
        &["1.0", "1.5", "2.0", "3.0"],
        "2.0",
        is_valid_decimal,
        "Enter a positive decimal like 2.0.",
        global_base.max_scale.as_deref(),
        layer_base.max_scale.as_deref(),
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.max_scale = val)))
        },
    ));
    disp_rows.push(build_enum_row(
        "Force orientation",
        "--force-orientation",
        "Rotate internal display orientation (normal, left, right, upsidedown).",
        &GamescopeOrientation::ALL,
        GamescopeOrientation::label,
        global_base.force_orientation,
        layer_base.force_orientation,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.force_orientation = val)))
        },
    ));
    disp_rows.push(build_bool_row(
        "Force windows fullscreen",
        "--force-windows-fullscreen",
        "Force game windows inside Gamescope to fill the nested display size.",
        global_base.force_windows_fullscreen,
        layer_base.force_windows_fullscreen,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.force_windows_fullscreen = val)))
        },
    ));
    disp_rows.push(build_i32_row(
        "Display index",
        "--display-index",
        "Force Gamescope onto a specific display index in nested mode.",
        &["0", "1", "2"],
        0,
        32,
        global_base.display_index,
        layer_base.display_index,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.display_index = val)))
        },
    ));
    disp_rows.push(build_validated_text_row(
        "Prefer Vulkan device",
        "--prefer-vk-device",
        "Select Vulkan GPU for Gamescope compositing by PCI ID (VENDOR:DEVICE hex, e.g. 1002:7300).",
        &[],
        "10de:2c02",
        is_valid_pci_device_id,
        "Format must be 4-hex:4-hex (e.g. 1002:7300).",
        global_base.prefer_vk_device.as_deref(),
        layer_base.prefer_vk_device.as_deref(),
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.prefer_vk_device = val)))
        },
    ));
    disp_rows.push(build_enum_row(
        "DRM mode generation",
        "--generate-drm-mode",
        "DRM mode generation algorithm for embedded/DRM sessions (cvt or fixed).",
        &GamescopeDrmMode::ALL,
        GamescopeDrmMode::label,
        global_base.generate_drm_mode,
        layer_base.generate_drm_mode,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.generate_drm_mode = val)))
        },
    ));
    adv_box.append(&adv_subgroup("Display & Scaling", disp_rows, args.two_cols));

    // 2c. Refresh & Frame Pacing
    let mut pacing_rows = Vec::new();
    pacing_rows.push(build_u32_row(
        "Unfocused refresh (Hz)",
        "-o",
        "Lower refresh rate when the game window is unfocused.",
        &["30", "60"],
        1,
        65536,
        global_base.unfocused_refresh_rate,
        layer_base.unfocused_refresh_rate,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.unfocused_refresh_rate = val)))
        },
    ));
    pacing_rows.push(build_u32_row(
        "Framerate limit divisor",
        "--framerate-limit",
        "Simple refresh-divisor FPS limiter inside Gamescope.",
        &["30", "60", "90", "120"],
        1,
        65536,
        global_base.framerate_limit,
        layer_base.framerate_limit,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.framerate_limit = val)))
        },
    ));
    pacing_rows.push(build_bool_row(
        "Immediate flips (allow tearing)",
        "--immediate-flips",
        "Enable immediate page flips to reduce latency (may introduce tearing).",
        global_base.immediate_flips,
        layer_base.immediate_flips,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.immediate_flips = val)))
        },
    ));
    pacing_rows.push(build_bool_row(
        "Realtime scheduling",
        "--rt",
        "Request realtime scheduling priority for the Gamescope compositor (requires CAP_SYS_NICE).",
        global_base.rt_scheduling,
        layer_base.rt_scheduling,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.rt_scheduling = val)))
        },
    ));
    adv_box.append(&adv_subgroup(
        "Refresh & Frame Pacing",
        pacing_rows,
        args.two_cols,
    ));

    // 2d. HDR & Color Tuning
    let mut hdr_rows = Vec::new();
    hdr_rows.push(build_bool_row(
        "HDR inverse tone mapping",
        "--hdr-itm-enabled",
        "Convert SDR game output to HDR via inverse tone mapping.",
        global_base.hdr_itm_enabled,
        layer_base.hdr_itm_enabled,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.hdr_itm_enabled = val)))
        },
    ));
    hdr_rows.push(build_u32_row(
        "HDR SDR content nits",
        "--hdr-sdr-content-nits",
        "Luminance of SDR content inside an HDR session (default 400 nits).",
        &["200", "300", "400", "500"],
        1,
        10000,
        global_base.hdr_sdr_content_nits,
        layer_base.hdr_sdr_content_nits,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.hdr_sdr_content_nits = val)))
        },
    ));
    hdr_rows.push(build_u32_row(
        "HDR ITM SDR nits",
        "--hdr-itm-sdr-nits",
        "SDR input luminance for inverse tone mapping (default 100, max 1000).",
        &["100", "200", "300"],
        1,
        1000,
        global_base.hdr_itm_sdr_nits,
        layer_base.hdr_itm_sdr_nits,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.hdr_itm_sdr_nits = val)))
        },
    ));
    hdr_rows.push(build_u32_row(
        "HDR ITM target nits",
        "--hdr-itm-target-nits",
        "Target peak HDR luminance for inverse tone mapping (default 1000, max 10000).",
        &["400", "600", "1000", "1500"],
        1,
        10000,
        global_base.hdr_itm_target_nits,
        layer_base.hdr_itm_target_nits,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.hdr_itm_target_nits = val)))
        },
    ));
    hdr_rows.push(build_validated_text_row(
        "SDR gamut wideness",
        "--sdr-gamut-wideness",
        "Gamut wideness for SDR content (0.0 to 1.0).",
        &["0.0", "0.5", "1.0"],
        "0.5",
        is_valid_decimal,
        "Enter a decimal between 0.0 and 1.0.",
        global_base.sdr_gamut_wideness.as_deref(),
        layer_base.sdr_gamut_wideness.as_deref(),
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.sdr_gamut_wideness = val)))
        },
    ));
    hdr_rows.push(build_bool_row(
        "HDR debug force support",
        "--hdr-debug-force-support",
        "Expose HDR capability to games even if display HDR is unavailable (tonemapped to SDR).",
        global_base.hdr_debug_force_support,
        layer_base.hdr_debug_force_support,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.hdr_debug_force_support = val)))
        },
    ));
    hdr_rows.push(build_bool_row(
        "HDR debug force output",
        "--hdr-debug-force-output",
        "Force HDR10 PQ output even when the display does not advertise HDR (debug only).",
        global_base.hdr_debug_force_output,
        layer_base.hdr_debug_force_output,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.hdr_debug_force_output = val)))
        },
    ));
    hdr_rows.push(build_bool_row(
        "Disable color management",
        "--disable-color-management",
        "Disable Gamescope's built-in color management pipeline.",
        global_base.disable_color_management,
        layer_base.disable_color_management,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.disable_color_management = val)))
        },
    ));
    adv_box.append(&adv_subgroup("HDR & Color Tuning", hdr_rows, args.two_cols));

    // 2e. Session & Compositor
    let mut sess_rows = Vec::new();
    sess_rows.push(build_bool_row(
        "Expose Wayland",
        "--expose-wayland",
        "Allow native Wayland clients (including Proton Wayland mode) inside Gamescope.",
        global_base.expose_wayland,
        layer_base.expose_wayland,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.expose_wayland = val)))
        },
    ));
    sess_rows.push(build_bool_row(
        "Steam integration",
        "-e",
        "Enable Steam overlay / Steam Deck Big Picture integration flags in Gamescope.",
        global_base.steam_integration,
        layer_base.steam_integration,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.steam_integration = val)))
        },
    ));
    sess_rows.push(build_enum_row(
        "Rendering backend",
        "--backend",
        "Gamescope rendering backend (auto, wayland, sdl, drm, headless, openvr).",
        &GamescopeBackend::ALL,
        GamescopeBackend::label,
        global_base.backend,
        layer_base.backend,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.backend = val)))
        },
    ));
    sess_rows.push(build_u32_row(
        "XWayland server count",
        "--xwayland-count",
        "Number of XWayland servers Gamescope creates (default 1).",
        &["1", "2"],
        1,
        16,
        global_base.xwayland_count,
        layer_base.xwayland_count,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.xwayland_count = val)))
        },
    ));
    sess_rows.push(build_bool_row(
        "Force composition",
        "--force-composition",
        "Disable direct scan-out and always composite frames.",
        global_base.force_composition,
        layer_base.force_composition,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.force_composition = val)))
        },
    ));
    sess_rows.push(build_bool_row(
        "Disable hardware layers",
        "--disable-layers",
        "Disable libliftoff hardware plane offloading.",
        global_base.disable_layers,
        layer_base.disable_layers,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.disable_layers = val)))
        },
    ));
    sess_rows.push(build_bool_row(
        "Keep alive",
        "--keep-alive",
        "Keep Gamescope running even if the primary child process exits.",
        global_base.keep_alive,
        layer_base.keep_alive,
        is_global,
        read_only,
        {
            let m = mutate.clone();
            Rc::new(move |val| m(Box::new(move |c| c.keep_alive = val)))
        },
    ));
    adv_box.append(&adv_subgroup(
        "Session & Compositor",
        sess_rows,
        args.two_cols,
    ));

    adv_card.append(&adv_box);
    body.append(&adv_card);

    // ── 3. Live Command Preview ───────────────────────────────────────────
    let preview_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    preview_box.add_css_class("gsa-gamescope-preview");
    let preview_lbl = gtk::Label::builder()
        .label(effective.display_command())
        .xalign(0.0)
        .selectable(true)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .hexpand(true)
        .build();
    preview_lbl.add_css_class("gsa-tweak-key");
    preview_lbl.set_widget_name("gsa-gamescope-preview-cmd");
    preview_box.append(&preview_lbl);
    body.append(&preview_box);

    section.append(&body);

    Some(section)
}

fn adv_subgroup(title: &str, rows: Vec<gtk::Box>, two_cols: bool) -> gtk::Box {
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let hdr = label(title, "caption-heading");
    hdr.add_css_class("dim-label");
    box_.append(&hdr);
    box_.append(&layout_rows(rows, two_cols));
    box_
}

fn layout_rows(rows: Vec<gtk::Box>, two_cols: bool) -> gtk::Widget {
    if two_cols {
        let grid = gtk::Grid::builder()
            .column_spacing(14)
            .row_spacing(3)
            .column_homogeneous(true)
            .hexpand(true)
            .build();
        let count = rows.len();
        for (idx, r) in rows.into_iter().enumerate() {
            grid.attach(&r, (idx % 2) as i32, (idx / 2) as i32, 1, 1);
        }
        if count == 1 {
            let ph = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            ph.set_hexpand(true);
            grid.attach(&ph, 1, 0, 1, 1);
        }
        grid.upcast()
    } else {
        let col = gtk::Box::new(gtk::Orientation::Vertical, 3);
        col.set_hexpand(true);
        for r in rows {
            col.append(&r);
        }
        col.upcast()
    }
}

fn field_shell(
    title: &str,
    flag_hint: &str,
    tooltip: &str,
    state_chip: Option<(&str, &str)>,
    is_active: bool,
    is_unset_override: bool,
) -> (gtk::Box, gtk::Box) {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.set_valign(gtk::Align::Center);
    row.add_css_class("gsa-tweak-row");
    if is_active {
        row.add_css_class("gsa-tweak-active");
    } else if is_unset_override {
        row.add_css_class("gsa-tweak-unset");
    }

    let info = gtk::Box::new(gtk::Orientation::Vertical, 1);
    info.set_hexpand(true);
    info.set_valign(gtk::Align::Center);
    info.set_tooltip_text(Some(tooltip));

    let title_lbl = gtk::Label::builder()
        .label(title)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .width_chars(0)
        .build();
    title_lbl.add_css_class("gsa-tweak-title");
    info.append(&title_lbl);

    let sub = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let key_lbl = gtk::Label::builder()
        .label(flag_hint)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .width_chars(0)
        .build();
    key_lbl.add_css_class("gsa-tweak-key");
    sub.append(&key_lbl);

    if let Some((txt, cls)) = state_chip {
        let chip = gtk::Label::builder()
            .label(txt)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .width_chars(0)
            .build();
        chip.add_css_class("gsa-tweak-micro-chip");
        chip.add_css_class(cls);
        sub.append(&chip);
    }
    info.append(&sub);
    row.append(&info);

    let ctrl_box = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    ctrl_box.set_valign(gtk::Align::Center);
    row.append(&ctrl_box);
    (row, ctrl_box)
}

fn append_help_icon(ctrl_box: &gtk::Box, tooltip: &str) {
    let q = gtk::Image::from_icon_name("dialog-question-symbolic");
    q.set_pixel_size(14);
    q.set_opacity(0.60);
    q.set_valign(gtk::Align::Center);
    q.set_tooltip_text(Some(tooltip));
    ctrl_box.append(&q);
}

#[allow(clippy::too_many_arguments)]
fn build_bool_row(
    title: &str,
    flag_hint: &str,
    tooltip: &str,
    global_val: Option<bool>,
    layer_val: Option<bool>,
    is_global: bool,
    read_only: bool,
    on_set: Rc<dyn Fn(Option<bool>)>,
) -> gtk::Box {
    let eff = if is_global {
        layer_val.unwrap_or(false)
    } else {
        layer_val.or(global_val).unwrap_or(false)
    };
    let is_unset_override = !is_global && layer_val == Some(false) && global_val == Some(true);
    let chip = if is_global {
        eff.then_some(("Global", "gsa-accent"))
    } else if layer_val == Some(true) {
        Some(("This game", "gsa-good"))
    } else if is_unset_override {
        Some(("Off (override)", "gsa-medium"))
    } else if global_val == Some(true) {
        Some(("Inherited", "gsa-accent"))
    } else {
        None
    };

    let (row, ctrl_box) = field_shell(title, flag_hint, tooltip, chip, eff, is_unset_override);
    if !read_only {
        let sw = gtk::Switch::new();
        sw.set_valign(gtk::Align::Center);
        sw.set_active(eff);
        let on_s = on_set.clone();
        sw.connect_state_set(move |_, active| {
            let next = if is_global {
                if active { Some(true) } else { None }
            } else if active {
                if global_val == Some(true) {
                    None
                } else {
                    Some(true)
                }
            } else if global_val == Some(true) {
                Some(false)
            } else {
                None
            };
            on_s(next);
            glib::Propagation::Stop
        });
        ctrl_box.append(&sw);

        if !is_global && layer_val.is_some() {
            let undo = gtk::Button::builder()
                .icon_name("edit-undo-symbolic")
                .tooltip_text("Revert to Global")
                .valign(gtk::Align::Center)
                .build();
            undo.add_css_class("flat");
            undo.add_css_class("gsa-tweak-help-btn");
            let on_u = on_set;
            undo.connect_clicked(move |_| on_u(None));
            ctrl_box.append(&undo);
        }
    }
    append_help_icon(&ctrl_box, tooltip);
    row
}

#[allow(clippy::too_many_arguments)]
fn build_enum_row<T: Copy + Eq + 'static>(
    title: &str,
    flag_hint: &str,
    tooltip: &str,
    variants: &'static [T],
    label_fn: fn(T) -> &'static str,
    global_val: Option<T>,
    layer_val: Option<T>,
    is_global: bool,
    read_only: bool,
    on_set: Rc<dyn Fn(Option<T>)>,
) -> gtk::Box {
    let eff = if is_global {
        layer_val
    } else {
        layer_val.or(global_val)
    };
    let is_active = eff.is_some();
    let chip = if is_global {
        layer_val.map(|_| ("Global", "gsa-accent"))
    } else if layer_val.is_some() {
        Some(("This game", "gsa-good"))
    } else if global_val.is_some() {
        Some(("Inherited", "gsa-accent"))
    } else {
        None
    };

    let (row, ctrl_box) = field_shell(title, flag_hint, tooltip, chip, is_active, false);
    if !read_only {
        let first = if is_global {
            "Unset"
        } else if let Some(g) = global_val {
            // Keep first dropdown entry concise so width stays small
            let _ = g;
            "Inherit"
        } else {
            "Unset"
        };
        let mut labels = vec![first];
        labels.extend(variants.iter().map(|v| label_fn(*v)));
        let model = gtk::StringList::new(&labels);
        let dd = gtk::DropDown::new(Some(model), gtk::Expression::NONE);
        dd.add_css_class("gsa-tweak-ctrl");
        dd.set_valign(gtk::Align::Center);
        let selected_idx = layer_val
            .and_then(|lv| variants.iter().position(|v| *v == lv))
            .map_or(0, |i| (i + 1) as u32);
        dd.set_selected(selected_idx);
        dd.connect_selected_notify(move |d| {
            let idx = d.selected();
            if idx == 0 {
                on_set(None);
            } else if let Some(&v) = variants.get((idx - 1) as usize) {
                on_set(Some(v));
            }
        });
        ctrl_box.append(&dd);
    }
    append_help_icon(&ctrl_box, tooltip);
    row
}

#[allow(clippy::too_many_arguments)]
fn build_resolution_row(
    title: &str,
    flag_hint: &str,
    tooltip: &str,
    presets: &[(&str, u32, u32)],
    global_wh: (Option<u32>, Option<u32>),
    layer_wh: (Option<u32>, Option<u32>),
    is_global: bool,
    read_only: bool,
    on_set: Rc<dyn Fn(Option<u32>, Option<u32>)>,
) -> gtk::Box {
    let eff_w = if is_global {
        layer_wh.0
    } else {
        layer_wh.0.or(global_wh.0)
    }
    .filter(|&v| v > 0);
    let eff_h = if is_global {
        layer_wh.1
    } else {
        layer_wh.1.or(global_wh.1)
    }
    .filter(|&v| v > 0);
    let is_active = eff_w.is_some() && eff_h.is_some();
    let global_has = global_wh.0.is_some_and(|v| v > 0) && global_wh.1.is_some_and(|v| v > 0);
    let is_unset_override = !is_global && layer_wh.0 == Some(0) && global_has;
    let has_layer_override = !is_global && (layer_wh.0.is_some() || layer_wh.1.is_some());

    let chip = if is_global {
        is_active.then_some(("Global", "gsa-accent"))
    } else if is_unset_override {
        Some(("Cleared", "gsa-medium"))
    } else if has_layer_override && is_active {
        Some(("This game", "gsa-good"))
    } else if is_active {
        Some(("Inherited", "gsa-accent"))
    } else {
        None
    };

    let (row, ctrl_box) = field_shell(
        title,
        flag_hint,
        tooltip,
        chip,
        is_active,
        is_unset_override,
    );
    if !read_only {
        let caption = match (eff_w, eff_h) {
            (Some(w), Some(h)) => format!("{w}×{h}"),
            _ => "Set…".to_owned(),
        };
        let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        pop_box.set_margin_top(8);
        pop_box.set_margin_bottom(8);
        pop_box.set_margin_start(10);
        pop_box.set_margin_end(10);
        pop_box.append(&label(title, "heading"));

        let popover = gtk::Popover::builder().child(&pop_box).build();
        let presets_flow = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .max_children_per_line(2)
            .column_spacing(4)
            .row_spacing(4)
            .build();
        for &(lbl, pw, ph) in presets {
            let b = gtk::Button::with_label(lbl);
            let on_s = on_set.clone();
            let pop_w = popover.downgrade();
            b.connect_clicked(move |_| {
                on_s(Some(pw), Some(ph));
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
            });
            presets_flow.insert(&b, -1);
        }
        pop_box.append(&presets_flow);

        let custom_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let w_entry = gtk::Entry::builder()
            .placeholder_text("Width")
            .width_chars(6)
            .text(eff_w.map(|v| v.to_string()).unwrap_or_default())
            .build();
        let h_entry = gtk::Entry::builder()
            .placeholder_text("Height")
            .width_chars(6)
            .text(eff_h.map(|v| v.to_string()).unwrap_or_default())
            .build();
        custom_row.append(&w_entry);
        custom_row.append(&gtk::Label::new(Some("×")));
        custom_row.append(&h_entry);
        pop_box.append(&custom_row);

        let err_lbl = label("", "error");
        err_lbl.set_visible(false);
        pop_box.append(&err_lbl);

        let btn_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let clear_btn = gtk::Button::with_label(if !is_global && global_has {
            "Clear for game"
        } else {
            "Clear"
        });
        let stage_btn = gtk::Button::with_label("Stage");
        stage_btn.add_css_class("suggested-action");
        btn_row.append(&clear_btn);
        if !is_global && has_layer_override {
            let inh_btn = gtk::Button::with_label("Inherit");
            let on_i = on_set.clone();
            let pop_w = popover.downgrade();
            inh_btn.connect_clicked(move |_| {
                on_i(None, None);
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
            });
            btn_row.append(&inh_btn);
        }
        btn_row.append(&stage_btn);
        pop_box.append(&btn_row);

        {
            let on_s = on_set.clone();
            let pop_w = popover.downgrade();
            clear_btn.connect_clicked(move |_| {
                if !is_global && global_has {
                    on_s(Some(0), Some(0));
                } else {
                    on_s(None, None);
                }
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
            });
        }
        {
            let on_s = on_set;
            let pop_w = popover.downgrade();
            let w_e = w_entry.downgrade();
            let h_e = h_entry.downgrade();
            let e_l = err_lbl.downgrade();
            stage_btn.connect_clicked(move |_| {
                let ws = w_e
                    .upgrade()
                    .map(|e| e.text().to_string())
                    .unwrap_or_default();
                let hs = h_e
                    .upgrade()
                    .map(|e| e.text().to_string())
                    .unwrap_or_default();
                match (ws.trim().parse::<u32>(), hs.trim().parse::<u32>()) {
                    (Ok(w), Ok(h)) if (1..=65536).contains(&w) && (1..=65536).contains(&h) => {
                        on_s(Some(w), Some(h));
                        if let Some(p) = pop_w.upgrade() {
                            p.popdown();
                        }
                    }
                    _ => {
                        if let Some(l) = e_l.upgrade() {
                            l.set_label("Enter valid width and height (1–65536).");
                            l.set_visible(true);
                        }
                    }
                }
            });
        }

        let menu_btn = gtk::MenuButton::builder()
            .label(&caption)
            .popover(&popover)
            .valign(gtk::Align::Center)
            .build();
        menu_btn.add_css_class("gsa-tweak-ctrl");
        ctrl_box.append(&menu_btn);
    }
    append_help_icon(&ctrl_box, tooltip);
    row
}

#[allow(clippy::too_many_arguments)]
fn build_u32_row(
    title: &str,
    flag_hint: &str,
    tooltip: &str,
    presets: &[&'static str],
    min_v: u32,
    max_v: u32,
    global_val: Option<u32>,
    layer_val: Option<u32>,
    is_global: bool,
    read_only: bool,
    on_set: Rc<dyn Fn(Option<u32>)>,
) -> gtk::Box {
    let eff = if is_global {
        layer_val
    } else {
        layer_val.or(global_val)
    }
    .filter(|&v| v > 0);
    let global_has = global_val.is_some_and(|v| v > 0);
    let is_unset_override = !is_global && layer_val == Some(0) && global_has;
    let chip = if is_global {
        eff.map(|_| ("Global", "gsa-accent"))
    } else if is_unset_override {
        Some(("Cleared", "gsa-medium"))
    } else if layer_val.is_some_and(|v| v > 0) {
        Some(("This game", "gsa-good"))
    } else if eff.is_some() {
        Some(("Inherited", "gsa-accent"))
    } else {
        None
    };

    let (row, ctrl_box) = field_shell(
        title,
        flag_hint,
        tooltip,
        chip,
        eff.is_some(),
        is_unset_override,
    );
    if !read_only {
        let caption = eff.map_or_else(|| "Set…".to_owned(), |v| v.to_string());
        let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        pop_box.set_margin_top(8);
        pop_box.set_margin_bottom(8);
        pop_box.set_margin_start(10);
        pop_box.set_margin_end(10);
        pop_box.append(&label(title, "heading"));

        let entry = gtk::Entry::builder()
            .text(eff.map(|v| v.to_string()).unwrap_or_default())
            .placeholder_text(format!("{min_v}–{max_v}"))
            .build();
        pop_box.append(&entry);

        if !presets.is_empty() {
            let p_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            for &p in presets {
                let pb = gtk::Button::with_label(p);
                let e_w = entry.downgrade();
                pb.connect_clicked(move |_| {
                    if let Some(e) = e_w.upgrade() {
                        e.set_text(p);
                    }
                });
                p_row.append(&pb);
            }
            pop_box.append(&p_row);
        }

        let err_lbl = label("", "error");
        err_lbl.set_visible(false);
        pop_box.append(&err_lbl);

        let popover = gtk::Popover::builder().child(&pop_box).build();
        let btn_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let clear_btn = gtk::Button::with_label(if !is_global && global_has {
            "Clear for game"
        } else {
            "Clear"
        });
        let stage_btn = gtk::Button::with_label("Stage");
        stage_btn.add_css_class("suggested-action");
        btn_row.append(&clear_btn);
        if !is_global && layer_val.is_some() {
            let inh_btn = gtk::Button::with_label("Inherit");
            let on_i = on_set.clone();
            let pop_w = popover.downgrade();
            inh_btn.connect_clicked(move |_| {
                on_i(None);
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
            });
            btn_row.append(&inh_btn);
        }
        btn_row.append(&stage_btn);
        pop_box.append(&btn_row);

        {
            let on_s = on_set.clone();
            let pop_w = popover.downgrade();
            clear_btn.connect_clicked(move |_| {
                on_s(if !is_global && global_has {
                    Some(0)
                } else {
                    None
                });
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
            });
        }
        {
            let on_s = on_set;
            let pop_w = popover.downgrade();
            let e_w = entry.downgrade();
            let err_w = err_lbl.downgrade();
            stage_btn.connect_clicked(move |_| {
                let raw = e_w
                    .upgrade()
                    .map(|e| e.text().to_string())
                    .unwrap_or_default();
                match raw.trim().parse::<u32>() {
                    Ok(v) if (min_v..=max_v).contains(&v) => {
                        on_s(Some(v));
                        if let Some(p) = pop_w.upgrade() {
                            p.popdown();
                        }
                    }
                    _ => {
                        if let Some(l) = err_w.upgrade() {
                            l.set_label(&format!("Enter an integer between {min_v} and {max_v}."));
                            l.set_visible(true);
                        }
                    }
                }
            });
        }

        let menu_btn = gtk::MenuButton::builder()
            .label(&caption)
            .popover(&popover)
            .valign(gtk::Align::Center)
            .build();
        menu_btn.add_css_class("gsa-tweak-ctrl");
        ctrl_box.append(&menu_btn);
    }
    append_help_icon(&ctrl_box, tooltip);
    row
}

#[allow(clippy::too_many_arguments)]
fn build_i32_row(
    title: &str,
    flag_hint: &str,
    tooltip: &str,
    presets: &[&'static str],
    min_v: i32,
    max_v: i32,
    global_val: Option<i32>,
    layer_val: Option<i32>,
    is_global: bool,
    read_only: bool,
    on_set: Rc<dyn Fn(Option<i32>)>,
) -> gtk::Box {
    let eff = if is_global {
        layer_val
    } else {
        layer_val.or(global_val)
    }
    .filter(|&v| v >= 0);
    let global_has = global_val.is_some_and(|v| v >= 0);
    let is_unset_override = !is_global && layer_val == Some(-1) && global_has;
    let chip = if is_global {
        eff.map(|_| ("Global", "gsa-accent"))
    } else if is_unset_override {
        Some(("Cleared", "gsa-medium"))
    } else if layer_val.is_some_and(|v| v >= 0) {
        Some(("This game", "gsa-good"))
    } else if eff.is_some() {
        Some(("Inherited", "gsa-accent"))
    } else {
        None
    };

    let (row, ctrl_box) = field_shell(
        title,
        flag_hint,
        tooltip,
        chip,
        eff.is_some(),
        is_unset_override,
    );
    if !read_only {
        let caption = eff.map_or_else(|| "Set…".to_owned(), |v| v.to_string());
        let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        pop_box.set_margin_top(8);
        pop_box.set_margin_bottom(8);
        pop_box.set_margin_start(10);
        pop_box.set_margin_end(10);
        pop_box.append(&label(title, "heading"));

        let entry = gtk::Entry::builder()
            .text(eff.map(|v| v.to_string()).unwrap_or_default())
            .placeholder_text(format!("{min_v}–{max_v}"))
            .build();
        pop_box.append(&entry);

        if !presets.is_empty() {
            let p_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            for &p in presets {
                let pb = gtk::Button::with_label(p);
                let e_w = entry.downgrade();
                pb.connect_clicked(move |_| {
                    if let Some(e) = e_w.upgrade() {
                        e.set_text(p);
                    }
                });
                p_row.append(&pb);
            }
            pop_box.append(&p_row);
        }

        let err_lbl = label("", "error");
        err_lbl.set_visible(false);
        pop_box.append(&err_lbl);

        let popover = gtk::Popover::builder().child(&pop_box).build();
        let btn_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let clear_btn = gtk::Button::with_label(if !is_global && global_has {
            "Clear for game"
        } else {
            "Clear"
        });
        let stage_btn = gtk::Button::with_label("Stage");
        stage_btn.add_css_class("suggested-action");
        btn_row.append(&clear_btn);
        if !is_global && layer_val.is_some() {
            let inh_btn = gtk::Button::with_label("Inherit");
            let on_i = on_set.clone();
            let pop_w = popover.downgrade();
            inh_btn.connect_clicked(move |_| {
                on_i(None);
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
            });
            btn_row.append(&inh_btn);
        }
        btn_row.append(&stage_btn);
        pop_box.append(&btn_row);

        {
            let on_s = on_set.clone();
            let pop_w = popover.downgrade();
            clear_btn.connect_clicked(move |_| {
                on_s(if !is_global && global_has {
                    Some(-1)
                } else {
                    None
                });
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
            });
        }
        {
            let on_s = on_set;
            let pop_w = popover.downgrade();
            let e_w = entry.downgrade();
            let err_w = err_lbl.downgrade();
            stage_btn.connect_clicked(move |_| {
                let raw = e_w
                    .upgrade()
                    .map(|e| e.text().to_string())
                    .unwrap_or_default();
                match raw.trim().parse::<i32>() {
                    Ok(v) if (min_v..=max_v).contains(&v) => {
                        on_s(Some(v));
                        if let Some(p) = pop_w.upgrade() {
                            p.popdown();
                        }
                    }
                    _ => {
                        if let Some(l) = err_w.upgrade() {
                            l.set_label(&format!("Enter an integer between {min_v} and {max_v}."));
                            l.set_visible(true);
                        }
                    }
                }
            });
        }

        let menu_btn = gtk::MenuButton::builder()
            .label(&caption)
            .popover(&popover)
            .valign(gtk::Align::Center)
            .build();
        menu_btn.add_css_class("gsa-tweak-ctrl");
        ctrl_box.append(&menu_btn);
    }
    append_help_icon(&ctrl_box, tooltip);
    row
}

#[allow(clippy::too_many_arguments)]
fn build_validated_text_row(
    title: &str,
    flag_hint: &str,
    tooltip: &str,
    presets: &[&'static str],
    placeholder: &str,
    validator: fn(&str) -> bool,
    error_msg: &'static str,
    global_val: Option<&str>,
    layer_val: Option<&str>,
    is_global: bool,
    read_only: bool,
    on_set: Rc<dyn Fn(Option<String>)>,
) -> gtk::Box {
    let eff = if is_global {
        layer_val
    } else {
        layer_val.or(global_val)
    }
    .filter(|s| !s.is_empty());
    let global_has = global_val.is_some_and(|s| !s.is_empty());
    let is_unset_override = !is_global && layer_val == Some("") && global_has;
    let chip = if is_global {
        eff.map(|_| ("Global", "gsa-accent"))
    } else if is_unset_override {
        Some(("Cleared", "gsa-medium"))
    } else if layer_val.is_some_and(|s| !s.is_empty()) {
        Some(("This game", "gsa-good"))
    } else if eff.is_some() {
        Some(("Inherited", "gsa-accent"))
    } else {
        None
    };

    let (row, ctrl_box) = field_shell(
        title,
        flag_hint,
        tooltip,
        chip,
        eff.is_some(),
        is_unset_override,
    );
    if !read_only {
        let caption = eff.unwrap_or("Set…");
        let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        pop_box.set_margin_top(8);
        pop_box.set_margin_bottom(8);
        pop_box.set_margin_start(10);
        pop_box.set_margin_end(10);
        pop_box.append(&label(title, "heading"));

        let entry = gtk::Entry::builder()
            .text(eff.unwrap_or_default())
            .placeholder_text(placeholder)
            .build();
        pop_box.append(&entry);

        if !presets.is_empty() {
            let p_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            for &p in presets {
                let pb = gtk::Button::with_label(p);
                let e_w = entry.downgrade();
                pb.connect_clicked(move |_| {
                    if let Some(e) = e_w.upgrade() {
                        e.set_text(p);
                    }
                });
                p_row.append(&pb);
            }
            pop_box.append(&p_row);
        }

        let err_lbl = label("", "error");
        err_lbl.set_visible(false);
        pop_box.append(&err_lbl);

        let popover = gtk::Popover::builder().child(&pop_box).build();
        let btn_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let clear_btn = gtk::Button::with_label(if !is_global && global_has {
            "Clear for game"
        } else {
            "Clear"
        });
        let stage_btn = gtk::Button::with_label("Stage");
        stage_btn.add_css_class("suggested-action");
        btn_row.append(&clear_btn);
        if !is_global && layer_val.is_some() {
            let inh_btn = gtk::Button::with_label("Inherit");
            let on_i = on_set.clone();
            let pop_w = popover.downgrade();
            inh_btn.connect_clicked(move |_| {
                on_i(None);
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
            });
            btn_row.append(&inh_btn);
        }
        btn_row.append(&stage_btn);
        pop_box.append(&btn_row);

        {
            let on_s = on_set.clone();
            let pop_w = popover.downgrade();
            clear_btn.connect_clicked(move |_| {
                on_s(if !is_global && global_has {
                    Some(String::new())
                } else {
                    None
                });
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
            });
        }
        {
            let on_s = on_set;
            let pop_w = popover.downgrade();
            let e_w = entry.downgrade();
            let err_w = err_lbl.downgrade();
            stage_btn.connect_clicked(move |_| {
                let raw = e_w
                    .upgrade()
                    .map(|e| e.text().trim().to_owned())
                    .unwrap_or_default();
                if validator(&raw) {
                    on_s(Some(raw));
                    if let Some(p) = pop_w.upgrade() {
                        p.popdown();
                    }
                } else if let Some(l) = err_w.upgrade() {
                    l.set_label(error_msg);
                    l.set_visible(true);
                }
            });
        }

        let menu_btn = gtk::MenuButton::builder()
            .label(caption)
            .popover(&popover)
            .valign(gtk::Align::Center)
            .build();
        menu_btn.add_css_class("gsa-tweak-ctrl");
        ctrl_box.append(&menu_btn);
    }
    append_help_icon(&ctrl_box, tooltip);
    row
}
