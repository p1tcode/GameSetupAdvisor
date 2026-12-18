//! Compact, typed Gamescope Compositor configuration UI mounted inside `TweaksView`
//! for both **Global Launch Profile** (baseline defaults) and per-game **Tweaks Catalog**
//! (per-game ON/OFF switch + field-level override/clear of inherited Global values).
//!
//! All controls update **in place** across edits and search queries so keyboard focus,
//! scroll position, and open sections/popovers are preserved.
use super::{label, show_toast};
use adw::prelude::*;
use gsa_launch::gamescope_profile::{
    GamescopeBackend, GamescopeDrmMode, GamescopeFilter, GamescopeOrientation, GamescopeScaler,
    GamescopeWindowMode, GsaGamescopeConfig, is_valid_decimal, is_valid_pci_device_id,
};
use gtk::{accessible::Property, gdk, glib};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub(super) struct GamescopeSectionArgs {
    pub is_global_page: bool,
    pub read_only: bool,
    pub two_cols: bool,
    pub query: String,
    pub global_cfg: GsaGamescopeConfig,
    pub game_cfg: GsaGamescopeConfig,
    pub external_steam_cfg: Option<GsaGamescopeConfig>,
    pub host_gamescope_installed: Option<bool>,
    pub profile_paused: bool,
    pub adv_expanded: Rc<Cell<Option<bool>>>,
    pub on_update: Rc<dyn Fn(Option<GsaGamescopeConfig>) -> bool>,
}

pub(super) struct GamescopeUpdateArgs {
    pub query: String,
    pub global_cfg: GsaGamescopeConfig,
    pub game_cfg: GsaGamescopeConfig,
    pub external_steam_cfg: Option<GsaGamescopeConfig>,
    pub host_gamescope_installed: Option<bool>,
    pub profile_paused: bool,
}

type FieldUpdater = Rc<dyn Fn(&GamescopeState)>;

struct GamescopeState {
    is_global_page: bool,
    read_only: bool,
    global_cfg: GsaGamescopeConfig,
    game_cfg: GsaGamescopeConfig,
}

impl GamescopeState {
    fn layer(&self) -> &GsaGamescopeConfig {
        if self.is_global_page {
            &self.global_cfg
        } else {
            &self.game_cfg
        }
    }
}

struct RowHandle {
    row: gtk::Box,
    search_text: String,
    sync: FieldUpdater,
}

struct SubgroupHandle {
    container: gtk::Box,
    rows: Vec<RowHandle>,
}

impl SubgroupHandle {
    fn apply(&self, state: &GamescopeState, query: &str) -> usize {
        let mut visible = 0usize;
        for handle in &self.rows {
            (handle.sync)(state);
            let matches = matches_query(&handle.search_text, query);
            handle.row.set_visible(matches);
            if matches {
                visible += 1;
            }
        }
        self.container.set_visible(visible > 0);
        visible
    }
}

struct SharedCtx {
    state: Rc<RefCell<GamescopeState>>,
    suppress: Rc<Cell<bool>>,
    on_update: Rc<dyn Fn(Option<GsaGamescopeConfig>) -> bool>,
}

pub(super) struct GamescopeSection {
    pub root: gtk::Box,
    section: gtk::Box,
    empty_search: gtk::Box,
    body: gtk::Box,
    status_pill: gtk::Label,
    missing_pill: gtk::Label,
    reset_btn: Option<gtk::Button>,
    master_row: Option<gtk::Box>,
    master_sub: Option<gtk::Label>,
    master_sw: Option<gtk::Switch>,
    import_banner: Option<gtk::Box>,
    import_btn: Option<gtk::Button>,
    essentials_box: gtk::Box,
    ess_rows: Vec<RowHandle>,
    adv_card: gtk::Box,
    adv_box: gtk::Box,
    adv_badge: gtk::Label,
    adv_chevron_lbl: gtk::Label,
    adv_chevron_icon: gtk::Image,
    adv_subgroups: Vec<SubgroupHandle>,
    preview_lbl: gtk::Label,
    adv_expanded: Rc<Cell<Option<bool>>>,
    ctx: SharedCtx,
    ext_cfg_slot: Rc<RefCell<Option<GsaGamescopeConfig>>>,
}

impl GamescopeSection {
    pub fn new(args: GamescopeSectionArgs) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 10);
        root.set_hexpand(true);

        let empty_search = gtk::Box::new(gtk::Orientation::Vertical, 4);
        empty_search.add_css_class("gsa-tweak-section");
        empty_search.append(&label("No Gamescope options match your search", "heading"));
        empty_search.append(&label(
            "Clear the search box to browse Essentials and Advanced Gamescope options.",
            "metadata",
        ));
        empty_search.set_visible(false);
        root.append(&empty_search);

        let section = gtk::Box::new(gtk::Orientation::Vertical, 8);
        section.add_css_class("gsa-tweak-section");
        section.add_css_class("gsa-gamescope-section");
        section.set_widget_name("gsa-category-gamescope");
        root.append(&section);

        let initial_state = GamescopeState {
            is_global_page: args.is_global_page,
            read_only: args.read_only,
            global_cfg: args.global_cfg.clone(),
            game_cfg: args.game_cfg.clone(),
        };
        let state = Rc::new(RefCell::new(initial_state));
        let suppress = Rc::new(Cell::new(false));
        let ext_cfg_slot = Rc::new(RefCell::new(args.external_steam_cfg.clone()));

        let ctx = SharedCtx {
            state,
            suppress,
            on_update: args.on_update.clone(),
        };

        // ── Header row ────────────────────────────────────────────────────────
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        head.add_css_class("gsa-tweak-section-head");

        let title_lbl = super::heading("Gamescope Compositor", "heading", 2);
        title_lbl.set_wrap(false);
        title_lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
        title_lbl.set_width_chars(0);
        head.append(&title_lbl);

        let help_markup = if args.is_global_page {
            "<b>Global Gamescope Defaults</b>\n\nConfigure your monitor's baseline Gamescope settings here (e.g. 4K output, Fullscreen, VRR).\n\nLeave the master switch OFF globally if you prefer enabling Gamescope per game while inheriting these defaults."
        } else {
            "<b>Per-Game Gamescope</b>\n\nRun this game inside Gamescope via <tt>gsa-run</tt> (keeping Steam Launch Options clean as <tt>gsa-run %command%</tt>).\n\nTurning Gamescope ON inherits your Global defaults; any individual option can be overridden or cleared for this game only."
        };
        let help = gtk::Image::from_icon_name("dialog-question-symbolic");
        help.set_pixel_size(15);
        help.set_opacity(0.65);
        help.set_valign(gtk::Align::Center);
        help.set_tooltip_markup(Some(help_markup));
        head.append(&help);

        let status_pill = gtk::Label::builder()
            .label("Off")
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .width_chars(0)
            .valign(gtk::Align::Center)
            .build();
        status_pill.add_css_class("gsa-tweak-micro-chip");
        status_pill.add_css_class("gsa-neutral");
        head.append(&status_pill);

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
        missing_pill.set_visible(false);
        head.append(&missing_pill);

        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        head.append(&spacer);

        let reset_btn = if !args.is_global_page && !args.read_only {
            let btn = gtk::Button::builder()
                .icon_name("edit-undo-symbolic")
                .tooltip_text("Clear all per-game Gamescope overrides (revert to Global)")
                .valign(gtk::Align::Center)
                .build();
            btn.add_css_class("flat");
            btn.add_css_class("gsa-tweak-help-btn");
            btn.set_widget_name("gsa-gamescope-reset");
            btn.update_property(&[Property::Label("Clear all per-game Gamescope overrides")]);
            let on_upd = args.on_update.clone();
            btn.connect_clicked(move |_| {
                on_upd(None);
            });
            head.append(&btn);
            Some(btn)
        } else {
            None
        };
        section.append(&head);

        // ── Master Enable row ─────────────────────────────────────────────────
        let (master_row, master_sub, master_sw) = build_master_row(&ctx, &args, &section);

        // ── Import Steam Gamescope flags banner ───────────────────────────────
        let (import_banner, import_btn) = build_import_banner(&ctx, &args, &ext_cfg_slot, &section);

        let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
        body.set_margin_top(4);

        // ── 1. Essentials ─────────────────────────────────────────────────────
        let essentials_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        essentials_box.add_css_class("gsa-gamescope-essentials");
        let ess_head = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let ess_lbl = label("ESSENTIALS — GET IT WORKING", "caption-heading");
        ess_lbl.add_css_class("gsa-section-accent");
        ess_head.append(&ess_lbl);
        let ess_note = gtk::Label::builder()
            .label(if args.is_global_page {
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
        essentials_box.append(&ess_head);

        let mut ess_rows = Vec::new();
        ess_rows.push(build_resolution_row(
            &ctx,
            "Output resolution",
            "-W / -H",
            "Monitor / display output resolution (e.g. 3840×2160 for 4K, 1280×800 for Steam Deck).",
            "essentials resolution output width height display monitor steam deck",
            &[
                ("1280×800 (Steam Deck)", 1280, 800),
                ("1920×1080", 1920, 1080),
                ("2560×1440", 2560, 1440),
                ("3440×1440", 3440, 1440),
                ("3840×2160", 3840, 2160),
            ],
            true,
            |s| (s.output_width, s.output_height),
            |c, w, h, hz| {
                c.output_width = w;
                c.output_height = h;
                if let Some(r) = hz {
                    c.refresh_rate = Some(r);
                }
            },
        ));
        ess_rows.push(build_resolution_row(
            &ctx,
            "Game render resolution",
            "-w / -h",
            "Internal resolution rendered by the game (upscaled to Output resolution when smaller).",
            "essentials resolution nested game render internal width height steam deck",
            &[
                ("1280×720", 1280, 720),
                ("1280×800 (Steam Deck)", 1280, 800),
                ("1920×1080", 1920, 1080),
                ("2560×1440", 2560, 1440),
                ("3440×1440", 3440, 1440),
                ("3840×2160", 3840, 2160),
            ],
            false,
            |s| (s.nested_width, s.nested_height),
            |c, w, h, _| {
                c.nested_width = w;
                c.nested_height = h;
            },
        ));
        ess_rows.push(build_enum_row(
            &ctx,
            "Window mode",
            "-f / -b",
            "Fullscreen (-f), Borderless (-b), or Windowed.",
            "essentials window mode fullscreen borderless windowed",
            &GamescopeWindowMode::ALL,
            GamescopeWindowMode::label,
            Some(GamescopeWindowMode::Windowed),
            |s| s.window_mode,
            |c, v| c.window_mode = v,
        ));
        ess_rows.push(build_u32_row(
            &ctx,
            "Refresh rate (Hz)",
            "-r",
            "Target foreground game refresh rate in Hz (e.g. 60, 90, 120, 144, 240).",
            "essentials refresh rate hz foreground fps",
            &["60", "90", "120", "144", "165", "240"],
            1,
            65536,
            true,
            |s| s.refresh_rate,
            |c, v| c.refresh_rate = v,
        ));
        ess_rows.push(build_enum_row(
            &ctx,
            "Upscaler filter",
            "-F",
            "Gamescope spatial upscaling filter (FSR 1.0, NVIDIA NIS, Linear, Nearest, Pixel, SGSR).",
            "essentials upscaler filter fsr nis linear nearest pixel sgsr",
            &GamescopeFilter::ALL,
            GamescopeFilter::label,
            Some(GamescopeFilter::Off),
            |s| s.upscaler_filter,
            |c, v| c.upscaler_filter = v,
        ));
        ess_rows.push(build_sharpness_scale_row(&ctx));
        ess_rows.push(build_bool_row(
            &ctx,
            "Enable HDR output",
            "--hdr-enabled",
            "Enable HDR10 output through Gamescope (pair with PROTON_ENABLE_HDR=1 when needed).",
            "essentials hdr high dynamic range output",
            |s| s.hdr_enabled,
            |c, v| c.hdr_enabled = v,
        ));
        ess_rows.push(build_bool_row(
            &ctx,
            "Adaptive Sync (VRR)",
            "--adaptive-sync",
            "Enable Variable Refresh Rate / FreeSync / G-Sync if supported by your monitor.",
            "essentials adaptive sync vrr freesync gsync",
            |s| s.adaptive_sync,
            |c, v| c.adaptive_sync = v,
        ));
        ess_rows.push(build_bool_row(
            &ctx,
            "MangoApp overlay",
            "--mangoapp",
            "Use Gamescope's native MangoApp performance HUD instead of wrapping mangohud.",
            "essentials mangoapp mangohud overlay hud fps",
            |s| s.mangoapp,
            |c, v| c.mangoapp = v,
        ));
        essentials_box.append(&layout_rows(&ess_rows, args.two_cols));
        body.append(&essentials_box);

        // ── 2. Advanced Gamescope Options card ────────────────────────────────
        let adv_card = gtk::Box::new(gtk::Orientation::Vertical, 0);
        adv_card.add_css_class("gsa-gamescope-advanced-card");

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

        let adv_badge = gtk::Label::new(Some("32 options"));
        adv_badge.add_css_class("gsa-tweak-micro-chip");
        adv_badge.add_css_class("gsa-accent");
        adv_badge.set_valign(gtk::Align::Center);
        adv_head_row.append(&adv_badge);

        let adv_chevron_box = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        adv_chevron_box.add_css_class("gsa-gamescope-adv-pill");
        adv_chevron_box.set_valign(gtk::Align::Center);
        let adv_chevron_lbl = gtk::Label::new(Some("Show"));
        let adv_chevron_icon = gtk::Image::from_icon_name("pan-down-symbolic");
        adv_chevron_icon.set_pixel_size(14);
        adv_chevron_box.append(&adv_chevron_lbl);
        adv_chevron_box.append(&adv_chevron_icon);
        adv_head_row.append(&adv_chevron_box);

        let adv_toggle_btn = gtk::Button::builder()
            .child(&adv_head_row)
            .tooltip_text("Expand or collapse all 32 advanced Gamescope flags")
            .build();
        adv_toggle_btn.add_css_class("flat");
        adv_toggle_btn.add_css_class("gsa-gamescope-advanced-btn");
        adv_toggle_btn.set_widget_name("gsa-gamescope-advanced-expander");
        adv_toggle_btn.update_property(&[Property::Label("Advanced Gamescope Options")]);
        adv_card.append(&adv_toggle_btn);

        let adv_box = gtk::Box::new(gtk::Orientation::Vertical, 10);
        adv_box.add_css_class("gsa-gamescope-advanced-body");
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

        let mut adv_subgroups = Vec::new();

        // 2a. Input & Cursor
        let input_rows = vec![
            build_bool_row(
                &ctx,
                "Force grab cursor",
                "--force-grab-cursor",
                "Always keep cursor locked in relative mouse mode (helpful for RTS and FPS games).",
                "input cursor grab mouse lock rts fps",
                |s| s.force_grab_cursor,
                |c, v| c.force_grab_cursor = v,
            ),
            build_u32_row(
                &ctx,
                "Cursor scale height",
                "--cursor-scale-height",
                "Base output height to linearly scale the mouse cursor against (e.g. 1080 on a 4K display).",
                "input cursor scale height mouse",
                &["720", "1080", "1440"],
                1,
                65536,
                false,
                |s| s.cursor_scale_height,
                |c, v| c.cursor_scale_height = v,
            ),
            build_bool_row(
                &ctx,
                "Grab keyboard",
                "-g",
                "Grab keyboard input while the nested Gamescope window is focused.",
                "input keyboard grab focus",
                |s| s.grab_keyboard,
                |c, v| c.grab_keyboard = v,
            ),
            build_validated_text_row(
                &ctx,
                "Mouse sensitivity",
                "-s",
                "Multiply mouse movement by a positive decimal factor (e.g. 1.0, 1.5, 0.75).",
                "input mouse sensitivity decimal",
                &["0.5", "0.75", "1.0", "1.5", "2.0"],
                "1.0",
                is_valid_positive_decimal,
                "Enter a positive decimal between 0.01 and 100.0 (e.g. 1.5).",
                |s| s.mouse_sensitivity.clone(),
                |c, v| c.mouse_sensitivity = v,
            ),
            build_i32_row(
                &ctx,
                "Hide cursor delay (ms)",
                "-C",
                "Hide idle mouse cursor after N milliseconds.",
                "input hide cursor delay ms timeout",
                &["0", "1000", "3000", "5000"],
                0,
                600_000,
                |s| s.hide_cursor_delay,
                |c, v| c.hide_cursor_delay = v,
            ),
        ];
        adv_subgroups.push(adv_subgroup(
            &adv_box,
            "Input & Cursor",
            input_rows,
            args.two_cols,
        ));

        // 2b. Display & Scaling
        let disp_rows = vec![
            build_enum_row(
                &ctx,
                "Scaler mode",
                "-S",
                "How Gamescope scales nested output into the display (auto, integer, fit, fill, stretch).",
                "display scaling scaler auto integer fit fill stretch",
                &GamescopeScaler::ALL,
                GamescopeScaler::label,
                Some(GamescopeScaler::Auto),
                |s| s.scaler,
                |c, v| c.scaler = v,
            ),
            build_validated_text_row(
                &ctx,
                "Maximum scale factor",
                "-m",
                "Cap Gamescope's maximum scale multiplier (e.g. 2.0).",
                "display scaling maximum scale factor",
                &["1.0", "1.5", "2.0", "3.0"],
                "2.0",
                is_valid_positive_decimal,
                "Enter a positive decimal between 0.01 and 100.0 (e.g. 2.0).",
                |s| s.max_scale.clone(),
                |c, v| c.max_scale = v,
            ),
            build_enum_row(
                &ctx,
                "Force orientation",
                "--force-orientation",
                "Rotate internal display orientation (normal, left, right, upsidedown).",
                "display orientation rotate normal left right upsidedown",
                &GamescopeOrientation::ALL,
                GamescopeOrientation::label,
                Some(GamescopeOrientation::Normal),
                |s| s.force_orientation,
                |c, v| c.force_orientation = v,
            ),
            build_bool_row(
                &ctx,
                "Force windows fullscreen",
                "--force-windows-fullscreen",
                "Force game windows inside Gamescope to fill the nested display size.",
                "display force windows fullscreen",
                |s| s.force_windows_fullscreen,
                |c, v| c.force_windows_fullscreen = v,
            ),
            build_i32_row(
                &ctx,
                "Display index",
                "--display-index",
                "Force Gamescope onto a specific display index in nested mode.",
                "display index monitor output",
                &["0", "1", "2"],
                0,
                32,
                |s| s.display_index,
                |c, v| c.display_index = v,
            ),
            build_validated_text_row(
                &ctx,
                "Prefer Vulkan device",
                "--prefer-vk-device",
                "Select Vulkan GPU for Gamescope compositing by PCI ID (VENDOR:DEVICE hex, e.g. 1002:7300).",
                "display vulkan gpu device pci prefer",
                &[],
                "10de:2c02",
                is_valid_pci_device_id,
                "Format must be 4-hex:4-hex (e.g. 1002:7300).",
                |s| s.prefer_vk_device.clone(),
                |c, v| c.prefer_vk_device = v,
            ),
            build_validated_text_row(
                &ctx,
                "Prefer output",
                "-O",
                "Comma-separated preferred display connector(s) in priority order (e.g. DP-1 or DP-1,HDMI-A-1).",
                "display output monitor connector prefer dp hdmi edp",
                &["DP-1", "HDMI-A-1", "eDP-1"],
                "DP-1,HDMI-A-1",
                gsa_launch::env_registry::is_valid_gamescope_output_list,
                "Enter connector name(s) such as DP-1 or DP-1,HDMI-A-1.",
                |s| s.prefer_output.clone(),
                |c, v| c.prefer_output = v,
            ),
            build_enum_row(
                &ctx,
                "DRM mode generation",
                "--generate-drm-mode",
                "DRM mode generation algorithm for embedded/DRM sessions (cvt or fixed).",
                "display drm mode cvt fixed",
                &GamescopeDrmMode::ALL,
                GamescopeDrmMode::label,
                Some(GamescopeDrmMode::Auto),
                |s| s.generate_drm_mode,
                |c, v| c.generate_drm_mode = v,
            ),
        ];
        adv_subgroups.push(adv_subgroup(
            &adv_box,
            "Display & Scaling",
            disp_rows,
            args.two_cols,
        ));

        // 2c. Refresh & Frame Pacing
        let pacing_rows = vec![
            build_u32_row(
                &ctx,
                "Unfocused refresh (Hz)",
                "-o",
                "Lower refresh rate when the game window is unfocused.",
                "refresh pacing unfocused background hz",
                &["30", "60"],
                1,
                65536,
                false,
                |s| s.unfocused_refresh_rate,
                |c, v| c.unfocused_refresh_rate = v,
            ),
            build_u32_row(
                &ctx,
                "Framerate limit divisor",
                "--framerate-limit",
                "Simple refresh-divisor FPS limiter inside Gamescope.",
                "refresh pacing framerate limit divisor fps",
                &["30", "60", "90", "120"],
                1,
                65536,
                false,
                |s| s.framerate_limit,
                |c, v| c.framerate_limit = v,
            ),
            build_bool_row(
                &ctx,
                "Immediate flips (allow tearing)",
                "--immediate-flips",
                "Enable immediate page flips to reduce latency (may introduce tearing).",
                "refresh pacing immediate flips tearing latency",
                |s| s.immediate_flips,
                |c, v| c.immediate_flips = v,
            ),
            build_bool_row(
                &ctx,
                "Realtime scheduling",
                "--rt",
                "Request realtime scheduling priority for the Gamescope compositor (requires CAP_SYS_NICE).",
                "refresh pacing realtime rt scheduling priority",
                |s| s.rt_scheduling,
                |c, v| c.rt_scheduling = v,
            ),
        ];
        adv_subgroups.push(adv_subgroup(
            &adv_box,
            "Refresh & Frame Pacing",
            pacing_rows,
            args.two_cols,
        ));

        // 2d. HDR & Color Tuning
        let hdr_rows = vec![
            build_bool_row(
                &ctx,
                "HDR inverse tone mapping",
                "--hdr-itm-enabled",
                "Convert SDR game output to HDR via inverse tone mapping.",
                "hdr color inverse tone mapping itm",
                |s| s.hdr_itm_enabled,
                |c, v| c.hdr_itm_enabled = v,
            ),
            build_u32_row(
                &ctx,
                "HDR SDR content nits",
                "--hdr-sdr-content-nits",
                "Luminance of SDR content inside an HDR session (default 400 nits).",
                "hdr color sdr content nits luminance",
                &["200", "300", "400", "500"],
                1,
                10000,
                false,
                |s| s.hdr_sdr_content_nits,
                |c, v| c.hdr_sdr_content_nits = v,
            ),
            build_u32_row(
                &ctx,
                "HDR ITM SDR nits",
                "--hdr-itm-sdr-nits",
                "SDR input luminance for inverse tone mapping (default 100, max 1000).",
                "hdr color itm sdr nits",
                &["100", "200", "300"],
                1,
                1000,
                false,
                |s| s.hdr_itm_sdr_nits,
                |c, v| c.hdr_itm_sdr_nits = v,
            ),
            build_u32_row(
                &ctx,
                "HDR ITM target nits",
                "--hdr-itm-target-nits",
                "Target peak HDR luminance for inverse tone mapping (default 1000, max 10000).",
                "hdr color itm target peak nits",
                &["400", "600", "1000", "1500"],
                1,
                10000,
                false,
                |s| s.hdr_itm_target_nits,
                |c, v| c.hdr_itm_target_nits = v,
            ),
            build_sdr_gamut_scale_row(&ctx),
            build_bool_row(
                &ctx,
                "HDR debug force support",
                "--hdr-debug-force-support",
                "Expose HDR capability to games even if display HDR is unavailable (tonemapped to SDR).",
                "hdr color debug force support",
                |s| s.hdr_debug_force_support,
                |c, v| c.hdr_debug_force_support = v,
            ),
            build_bool_row(
                &ctx,
                "HDR debug force output",
                "--hdr-debug-force-output",
                "Force HDR10 PQ output even when the display does not advertise HDR (debug only).",
                "hdr color debug force output",
                |s| s.hdr_debug_force_output,
                |c, v| c.hdr_debug_force_output = v,
            ),
            build_bool_row(
                &ctx,
                "Disable color management",
                "--disable-color-management",
                "Disable Gamescope's built-in color management pipeline.",
                "hdr color management disable",
                |s| s.disable_color_management,
                |c, v| c.disable_color_management = v,
            ),
        ];
        adv_subgroups.push(adv_subgroup(
            &adv_box,
            "HDR & Color Tuning",
            hdr_rows,
            args.two_cols,
        ));

        // 2e. Session & Compositor
        let sess_rows = vec![
            build_bool_row(
                &ctx,
                "Expose Wayland",
                "--expose-wayland",
                "Allow native Wayland clients (including Proton Wayland mode) inside Gamescope.",
                "session compositor expose wayland",
                |s| s.expose_wayland,
                |c, v| c.expose_wayland = v,
            ),
            build_bool_row(
                &ctx,
                "Steam integration",
                "-e",
                "Enable Steam overlay / Steam Deck Big Picture integration flags in Gamescope.",
                "session compositor steam integration overlay",
                |s| s.steam_integration,
                |c, v| c.steam_integration = v,
            ),
            build_enum_row(
                &ctx,
                "Rendering backend",
                "--backend",
                "Gamescope rendering backend (auto, wayland, sdl, drm, headless, openvr).",
                "session compositor rendering backend wayland sdl drm headless openvr",
                &GamescopeBackend::ALL,
                GamescopeBackend::label,
                Some(GamescopeBackend::Auto),
                |s| s.backend,
                |c, v| c.backend = v,
            ),
            build_u32_row(
                &ctx,
                "XWayland server count",
                "--xwayland-count",
                "Number of XWayland servers Gamescope creates (default 1).",
                "session compositor xwayland count",
                &["1", "2"],
                1,
                16,
                false,
                |s| s.xwayland_count,
                |c, v| c.xwayland_count = v,
            ),
            build_bool_row(
                &ctx,
                "Force composition",
                "--force-composition",
                "Disable direct scan-out and always composite frames.",
                "session compositor force composition",
                |s| s.force_composition,
                |c, v| c.force_composition = v,
            ),
            build_bool_row(
                &ctx,
                "Disable hardware layers",
                "--disable-layers",
                "Disable libliftoff hardware plane offloading.",
                "session compositor disable hardware layers",
                |s| s.disable_layers,
                |c, v| c.disable_layers = v,
            ),
            build_bool_row(
                &ctx,
                "Keep alive",
                "--keep-alive",
                "Keep Gamescope running even if the primary child process exits.",
                "session compositor keep alive",
                |s| s.keep_alive,
                |c, v| c.keep_alive = v,
            ),
        ];
        adv_subgroups.push(adv_subgroup(
            &adv_box,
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
            .label("gamescope --")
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

        let handle = Self {
            root,
            section,
            empty_search,
            body,
            status_pill,
            missing_pill,
            reset_btn,
            master_row,
            master_sub,
            master_sw,
            import_banner,
            import_btn,
            essentials_box,
            ess_rows,
            adv_card,
            adv_box,
            adv_badge,
            adv_chevron_lbl,
            adv_chevron_icon,
            adv_subgroups,
            preview_lbl,
            adv_expanded: args.adv_expanded,
            ctx,
            ext_cfg_slot,
        };
        handle.update(GamescopeUpdateArgs {
            query: args.query,
            global_cfg: args.global_cfg,
            game_cfg: args.game_cfg,
            external_steam_cfg: args.external_steam_cfg,
            host_gamescope_installed: args.host_gamescope_installed,
            profile_paused: args.profile_paused,
        });
        handle
    }
}

fn build_master_row(
    ctx: &SharedCtx,
    args: &GamescopeSectionArgs,
    section: &gtk::Box,
) -> (Option<gtk::Box>, Option<gtk::Label>, Option<gtk::Switch>) {
    if args.read_only {
        return (None, None, None);
    }
    let m_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    m_row.add_css_class("gsa-gamescope-master-row");
    m_row.set_widget_name("gsa-gamescope-master-row");

    let master_text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    master_text.set_hexpand(true);
    let master_title = if args.is_global_page {
        "Enable Gamescope for all games by default"
    } else {
        "Enable Gamescope for this game"
    };
    let m_title_lbl = label(master_title, "heading");
    m_title_lbl.set_xalign(0.0);
    let m_sub_lbl = label("", "metadata");
    m_sub_lbl.set_xalign(0.0);
    master_text.append(&m_title_lbl);
    master_text.append(&m_sub_lbl);
    m_row.append(&master_text);

    let sw = gtk::Switch::new();
    sw.set_valign(gtk::Align::Center);
    sw.set_widget_name("gsa-gamescope-enabled-switch");
    sw.update_property(&[Property::Label(master_title)]);
    {
        let state_c = ctx.state.clone();
        let sup_c = ctx.suppress.clone();
        let on_upd = ctx.on_update.clone();
        sw.connect_state_set(move |_, active| {
            if sup_c.get() {
                return glib::Propagation::Proceed;
            }
            let st = state_c.borrow();
            let mut next = st.layer().clone();
            if st.is_global_page {
                next.enabled = if active { Some(true) } else { None };
            } else {
                let g_enabled = st.global_cfg.enabled == Some(true);
                if active {
                    next.enabled = if g_enabled { None } else { Some(true) };
                } else {
                    next.enabled = if g_enabled { Some(false) } else { None };
                }
            }
            drop(st);
            on_upd(if next.is_empty() { None } else { Some(next) });
            glib::Propagation::Stop
        });
    }
    m_row.append(&sw);
    section.append(&m_row);
    (Some(m_row), Some(m_sub_lbl), Some(sw))
}

fn build_import_banner(
    ctx: &SharedCtx,
    args: &GamescopeSectionArgs,
    ext_cfg_slot: &Rc<RefCell<Option<GsaGamescopeConfig>>>,
    section: &gtk::Box,
) -> (Option<gtk::Box>, Option<gtk::Button>) {
    if args.is_global_page || args.read_only {
        return (None, None);
    }
    let banner = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    banner.add_css_class("gsa-gamescope-import-banner");
    banner.set_widget_name("gsa-gamescope-import-banner");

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
    banner.append(&imp_text);

    let btn = gtk::Button::with_label("Import Steam flags");
    btn.add_css_class("gsa-action-btn");
    btn.set_valign(gtk::Align::Center);
    btn.set_widget_name("gsa-gamescope-import");
    btn.update_property(&[Property::Label("Import Steam Gamescope flags")]);
    btn.set_tooltip_text(Some(
        "Copy your current Steam Gamescope flags into this game's GSA profile so you can shorten Steam Launch Options to gsa-run %command%",
    ));
    {
        let slot = ext_cfg_slot.clone();
        let on_upd = ctx.on_update.clone();
        btn.connect_clicked(move |b| {
            let ext_cfg = slot.borrow().clone();
            if let Some(ext_cfg) = ext_cfg
                && on_upd(Some(ext_cfg))
            {
                show_toast(
                    b,
                    "Imported Steam Gamescope flags — review & apply below, then simplify Steam to gsa-run %command%",
                );
            }
        });
    }
    banner.append(&btn);
    section.append(&banner);
    (Some(banner), Some(btn))
}

impl GamescopeSection {
    pub fn update(&self, args: GamescopeUpdateArgs) {
        {
            let mut st = self.ctx.state.borrow_mut();
            st.global_cfg = args.global_cfg;
            st.game_cfg = args.game_cfg;
        }
        *self.ext_cfg_slot.borrow_mut() = args.external_steam_cfg.clone();

        let st = self.ctx.state.borrow();
        let effective = if st.is_global_page {
            st.global_cfg.clone()
        } else {
            st.global_cfg.merge_with(&st.game_cfg)
        };
        let is_enabled = effective.enabled == Some(true);
        let runtime_active = if args.profile_paused {
            !st.is_global_page && st.global_cfg.enabled == Some(true)
        } else {
            is_enabled
        };
        let has_per_game = !st.is_global_page && !st.game_cfg.is_empty();
        let has_global_defaults = !st.global_cfg.is_empty();

        if runtime_active {
            self.section.add_css_class("gsa-gamescope-active");
        } else {
            self.section.remove_css_class("gsa-gamescope-active");
        }

        let (status_text, status_cls) = if args.profile_paused {
            if st.is_global_page {
                ("Paused · Global profile off", "gsa-medium")
            } else if st.global_cfg.enabled == Some(true) {
                ("Paused · Inheriting Global", "gsa-medium")
            } else {
                ("Paused · Profile off", "gsa-medium")
            }
        } else if st.is_global_page {
            if is_enabled {
                ("Enabled globally", "gsa-good")
            } else if has_global_defaults {
                ("Defaults saved · off globally", "gsa-accent")
            } else {
                ("Off", "gsa-neutral")
            }
        } else if is_enabled {
            if st.game_cfg.enabled == Some(true) || has_per_game {
                ("Active · This game", "gsa-good")
            } else {
                ("Inherited · Global", "gsa-accent")
            }
        } else if st.game_cfg.enabled == Some(false) && st.global_cfg.enabled == Some(true) {
            ("Disabled for this game", "gsa-medium")
        } else if has_global_defaults {
            ("Off · Global defaults ready", "gsa-neutral")
        } else {
            ("Off", "gsa-neutral")
        };
        self.status_pill.set_label(status_text);
        set_tone_class(&self.status_pill, status_cls);

        self.missing_pill
            .set_visible(args.host_gamescope_installed == Some(false));
        if let Some(btn) = &self.reset_btn {
            btn.set_visible(has_per_game);
        }

        if let (Some(m_row), Some(m_sub), Some(sw)) =
            (&self.master_row, &self.master_sub, &self.master_sw)
        {
            if runtime_active {
                m_row.add_css_class("gsa-gamescope-master-on");
            } else {
                m_row.remove_css_class("gsa-gamescope-master-on");
            }
            let master_subtitle = if args.profile_paused {
                if st.is_global_page {
                    "Global Profile is paused — gsa-run will ignore these Gamescope settings until Profile active is turned back on."
                } else if st.global_cfg.enabled == Some(true) {
                    "This game's profile is paused — Global Gamescope still applies until you resume Profile active."
                } else {
                    "This game's profile is paused — gsa-run will ignore these Gamescope settings until Profile active is turned back on."
                }
            } else if st.is_global_page {
                if is_enabled {
                    "Every game launched through gsa-run will start inside Gamescope unless turned off per game."
                } else {
                    "Leave OFF to store your monitor defaults below and turn Gamescope ON only for individual games."
                }
            } else if is_enabled {
                if st.game_cfg.enabled == Some(true) || has_per_game {
                    "Active for this game via gsa-run. Steam Launch Options can stay `gsa-run %command%`."
                } else {
                    "Inherited ON from Global Gamescope Config — turn OFF to disable for this game only."
                }
            } else if st.game_cfg.enabled == Some(false) && st.global_cfg.enabled == Some(true) {
                "Disabled for this game only (overrides Global Gamescope Config)."
            } else if has_global_defaults {
                "Turn ON to wrap this game in Gamescope using your Global defaults and any overrides below."
            } else {
                "Turn ON to launch this game inside Gamescope via gsa-run."
            };
            m_sub.set_label(master_subtitle);
            sw.set_tooltip_text(Some(master_subtitle));
            self.ctx.suppress.set(true);
            sw.set_active(is_enabled);
            sw.set_state(is_enabled);
            self.ctx.suppress.set(false);
        }

        if let (Some(banner), Some(_btn)) = (&self.import_banner, &self.import_btn) {
            banner.set_visible(args.external_steam_cfg.is_some());
        }

        let q = args.query.trim().to_ascii_lowercase();
        let mut ess_visible = 0usize;
        for row in &self.ess_rows {
            (row.sync)(&st);
            let vis = matches_query(&row.search_text, &q);
            row.row.set_visible(vis);
            if vis {
                ess_visible += 1;
            }
        }
        self.essentials_box.set_visible(ess_visible > 0);

        let mut adv_visible = 0usize;
        for sg in &self.adv_subgroups {
            adv_visible += sg.apply(&st, &q);
        }
        let adv_active = effective.advanced_active_count();
        if adv_active > 0 {
            self.adv_card
                .add_css_class("gsa-gamescope-advanced-has-active");
            self.adv_badge.set_label(&format!("{adv_active} active"));
            set_tone_class(&self.adv_badge, "gsa-good");
        } else {
            self.adv_card
                .remove_css_class("gsa-gamescope-advanced-has-active");
            self.adv_badge.set_label("32 options");
            set_tone_class(&self.adv_badge, "gsa-accent");
        }
        self.adv_card.set_visible(adv_visible > 0);

        let adv_open = if !q.is_empty() {
            adv_visible > 0
        } else {
            self.adv_expanded.get().unwrap_or(adv_active > 0)
        };
        self.adv_box.set_visible(adv_open);
        self.adv_chevron_lbl
            .set_label(if adv_open { "Hide" } else { "Show" });
        self.adv_chevron_icon.set_icon_name(Some(if adv_open {
            "pan-up-symbolic"
        } else {
            "pan-down-symbolic"
        }));

        self.preview_lbl.set_label(&effective.display_command());

        let any_match = ess_visible + adv_visible > 0;
        self.section.set_visible(q.is_empty() || any_match);
        self.body.set_visible(any_match);
        self.empty_search.set_visible(!q.is_empty() && !any_match);
    }
}

pub(super) fn is_valid_positive_decimal(value: &str) -> bool {
    is_valid_decimal(value)
        && value
            .parse::<f64>()
            .is_ok_and(|v| v.is_finite() && v > 0.0 && v <= 100.0)
}

#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn is_valid_gamut_decimal(value: &str) -> bool {
    is_valid_decimal(value)
        && value
            .parse::<f64>()
            .is_ok_and(|v| v.is_finite() && (0.0..=1.0).contains(&v))
}

fn matches_query(haystack: &str, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    query.split_whitespace().all(|term| haystack.contains(term))
}

fn set_tone_class(widget: &impl IsA<gtk::Widget>, cls: &str) {
    for old in [
        "gsa-neutral",
        "gsa-accent",
        "gsa-good",
        "gsa-medium",
        "gsa-high",
    ] {
        if old != cls {
            widget.remove_css_class(old);
        }
    }
    widget.add_css_class(cls);
}

fn detect_monitors() -> Vec<(String, u32, u32, Option<u32>)> {
    let Some(display) = gdk::Display::default() else {
        return Vec::new();
    };
    let monitors = display.monitors();
    let mut out = Vec::new();
    for idx in 0..monitors.n_items() {
        let Some(mon) = monitors.item(idx).and_downcast::<gdk::Monitor>() else {
            continue;
        };
        let geom = mon.geometry();
        let scale = mon.scale_factor().max(1);
        let w = u32::try_from(geom.width().saturating_mul(scale)).unwrap_or(0);
        let h = u32::try_from(geom.height().saturating_mul(scale)).unwrap_or(0);
        if w == 0 || h == 0 {
            continue;
        }
        let mhz = mon.refresh_rate().max(0) as u32;
        let hz = (mhz >= 1000).then_some((mhz + 500) / 1000);
        let name = mon
            .connector()
            .map(|c| c.to_string())
            .unwrap_or_else(|| format!("Monitor {}", idx + 1));
        let label = match hz {
            Some(r) => format!("Use {name} ({w}×{h} @ {r}Hz)"),
            None => format!("Use {name} ({w}×{h})"),
        };
        out.push((label, w, h, hz));
    }
    out
}

fn adv_subgroup(
    parent: &gtk::Box,
    title: &str,
    rows: Vec<RowHandle>,
    two_cols: bool,
) -> SubgroupHandle {
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let hdr = label(title, "caption-heading");
    hdr.add_css_class("dim-label");
    box_.append(&hdr);
    box_.append(&layout_rows(&rows, two_cols));
    parent.append(&box_);
    SubgroupHandle {
        container: box_,
        rows,
    }
}

fn layout_rows(rows: &[RowHandle], two_cols: bool) -> gtk::Widget {
    if two_cols {
        let grid = gtk::Grid::builder()
            .column_spacing(14)
            .row_spacing(3)
            .column_homogeneous(true)
            .hexpand(true)
            .build();
        for (idx, r) in rows.iter().enumerate() {
            grid.attach(&r.row, (idx % 2) as i32, (idx / 2) as i32, 1, 1);
        }
        if rows.len() == 1 {
            let ph = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            ph.set_hexpand(true);
            grid.attach(&ph, 1, 0, 1, 1);
        }
        grid.upcast()
    } else {
        let col = gtk::Box::new(gtk::Orientation::Vertical, 3);
        col.set_hexpand(true);
        for r in rows {
            col.append(&r.row);
        }
        col.upcast()
    }
}

struct ShellRefs {
    row: gtk::Box,
    chip: gtk::Label,
    ctrl_box: gtk::Box,
}

fn field_shell(title: &str, flag_hint: &str, tooltip: &str) -> ShellRefs {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.set_valign(gtk::Align::Center);
    row.add_css_class("gsa-tweak-row");

    let tooltip_markup = format!(
        "<b>{}</b>  <tt><span alpha=\"65%\">{}</span></tt>\n\n{}",
        glib::markup_escape_text(title),
        glib::markup_escape_text(flag_hint),
        glib::markup_escape_text(tooltip),
    );

    let info = gtk::Box::new(gtk::Orientation::Vertical, 1);
    info.set_hexpand(true);
    info.set_valign(gtk::Align::Center);
    info.set_tooltip_markup(Some(&tooltip_markup));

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

    let chip = gtk::Label::builder()
        .label("")
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .width_chars(0)
        .build();
    chip.add_css_class("gsa-tweak-micro-chip");
    chip.set_visible(false);
    sub.append(&chip);

    info.append(&sub);
    row.append(&info);

    let ctrl_box = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    ctrl_box.set_valign(gtk::Align::Center);
    row.append(&ctrl_box);

    let q = gtk::Image::from_icon_name("dialog-question-symbolic");
    q.set_pixel_size(14);
    q.set_opacity(0.60);
    q.set_valign(gtk::Align::Center);
    q.set_tooltip_markup(Some(&tooltip_markup));
    ctrl_box.append(&q);

    ShellRefs {
        row,
        chip,
        ctrl_box,
    }
}

fn update_shell_state(
    shell: &ShellRefs,
    chip: Option<(&str, &str)>,
    is_active: bool,
    is_unset_override: bool,
) {
    if is_active {
        shell.row.add_css_class("gsa-tweak-active");
        shell.row.remove_css_class("gsa-tweak-unset");
    } else if is_unset_override {
        shell.row.remove_css_class("gsa-tweak-active");
        shell.row.add_css_class("gsa-tweak-unset");
    } else {
        shell.row.remove_css_class("gsa-tweak-active");
        shell.row.remove_css_class("gsa-tweak-unset");
    }
    if let Some((txt, cls)) = chip {
        shell.chip.set_label(txt);
        set_tone_class(&shell.chip, cls);
        shell.chip.set_visible(true);
    } else {
        shell.chip.set_visible(false);
    }
}

fn build_bool_row(
    ctx: &SharedCtx,
    title: &str,
    flag_hint: &str,
    tooltip: &str,
    keywords: &str,
    getter: fn(&GsaGamescopeConfig) -> Option<bool>,
    setter: fn(&mut GsaGamescopeConfig, Option<bool>),
) -> RowHandle {
    let shell = Rc::new(field_shell(title, flag_hint, tooltip));
    let read_only = ctx.state.borrow().read_only;

    let (sw_opt, undo_opt) = if !read_only {
        let sw = gtk::Switch::new();
        sw.set_valign(gtk::Align::Center);
        sw.update_property(&[Property::Label(title), Property::Description(tooltip)]);
        {
            let state_c = ctx.state.clone();
            let sup_c = ctx.suppress.clone();
            let on_upd = ctx.on_update.clone();
            sw.connect_state_set(move |_, active| {
                if sup_c.get() {
                    return glib::Propagation::Proceed;
                }
                let st = state_c.borrow();
                let global_val = getter(&st.global_cfg);
                let next_val = if st.is_global_page {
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
                let mut next = st.layer().clone();
                drop(st);
                setter(&mut next, next_val);
                on_upd(if next.is_empty() { None } else { Some(next) });
                glib::Propagation::Stop
            });
        }
        let undo = gtk::Button::builder()
            .icon_name("edit-undo-symbolic")
            .tooltip_text("Revert to Global")
            .valign(gtk::Align::Center)
            .build();
        undo.add_css_class("flat");
        undo.add_css_class("gsa-tweak-help-btn");
        undo.update_property(&[Property::Label(&format!("Revert {title} to Global"))]);
        undo.set_visible(false);
        {
            let state_c = ctx.state.clone();
            let on_upd = ctx.on_update.clone();
            undo.connect_clicked(move |_| {
                let mut next = state_c.borrow().layer().clone();
                setter(&mut next, None);
                on_upd(if next.is_empty() { None } else { Some(next) });
            });
        }
        let help_w = shell.ctrl_box.last_child();
        shell.ctrl_box.prepend(&undo);
        shell.ctrl_box.prepend(&sw);
        let _ = help_w;
        (Some(sw), Some(undo))
    } else {
        (None, None)
    };

    let sup = ctx.suppress.clone();
    let shell_c = shell.clone();
    let sync: FieldUpdater = Rc::new(move |st| {
        let global_val = getter(&st.global_cfg);
        let layer_val = getter(st.layer());
        let eff = if st.is_global_page {
            layer_val.unwrap_or(false)
        } else {
            layer_val.or(global_val).unwrap_or(false)
        };
        let is_unset_override =
            !st.is_global_page && layer_val == Some(false) && global_val == Some(true);
        let chip = if st.is_global_page {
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
        update_shell_state(&shell_c, chip, eff, is_unset_override);
        if let Some(sw) = &sw_opt {
            sup.set(true);
            sw.set_active(eff);
            sw.set_state(eff);
            sup.set(false);
        }
        if let Some(undo) = &undo_opt {
            undo.set_visible(!st.is_global_page && layer_val.is_some());
        }
    });

    RowHandle {
        row: shell.row.clone(),
        search_text: format!("{title} {flag_hint} {tooltip} {keywords}").to_ascii_lowercase(),
        sync,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_enum_row<T: Copy + Eq + 'static>(
    ctx: &SharedCtx,
    title: &str,
    flag_hint: &str,
    tooltip: &str,
    keywords: &str,
    variants: &'static [T],
    label_fn: fn(T) -> &'static str,
    clear_variant: Option<T>,
    getter: fn(&GsaGamescopeConfig) -> Option<T>,
    setter: fn(&mut GsaGamescopeConfig, Option<T>),
) -> RowHandle {
    let shell = Rc::new(field_shell(title, flag_hint, tooltip));
    let read_only = ctx.state.borrow().read_only;

    let dd_opt = if !read_only {
        let mut labels: Vec<String> = vec!["Unset".into()];
        labels.extend(variants.iter().map(|v| label_fn(*v).to_owned()));
        let str_refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        let model = gtk::StringList::new(&str_refs);
        let dd = gtk::DropDown::new(Some(model), gtk::Expression::NONE);
        dd.add_css_class("gsa-tweak-ctrl");
        dd.set_valign(gtk::Align::Center);
        dd.update_property(&[Property::Label(title), Property::Description(tooltip)]);
        {
            let state_c = ctx.state.clone();
            let sup_c = ctx.suppress.clone();
            let on_upd = ctx.on_update.clone();
            dd.connect_selected_notify(move |d| {
                if sup_c.get() {
                    return;
                }
                let idx = d.selected();
                let next_val = if idx == 0 {
                    None
                } else {
                    variants.get((idx - 1) as usize).copied()
                };
                let mut next = state_c.borrow().layer().clone();
                setter(&mut next, next_val);
                on_upd(if next.is_empty() { None } else { Some(next) });
            });
        }
        shell.ctrl_box.prepend(&dd);
        Some(dd)
    } else {
        None
    };

    let sup = ctx.suppress.clone();
    let shell_c = shell.clone();
    let last_labels: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let sync: FieldUpdater = Rc::new(move |st| {
        let global_val = getter(&st.global_cfg);
        let layer_val = getter(st.layer());
        let eff = if st.is_global_page {
            layer_val
        } else {
            layer_val.or(global_val)
        };
        let is_clear_override = !st.is_global_page
            && global_val.is_some()
            && clear_variant.is_some_and(|cv| layer_val == Some(cv) && global_val != Some(cv));
        let is_active = eff.is_some() && !is_clear_override;
        let chip = if st.is_global_page {
            layer_val.map(|_| ("Global", "gsa-accent"))
        } else if is_clear_override {
            Some(("Cleared", "gsa-medium"))
        } else if layer_val.is_some() {
            Some(("This game", "gsa-good"))
        } else if global_val.is_some() {
            Some(("Inherited", "gsa-accent"))
        } else {
            None
        };
        update_shell_state(&shell_c, chip, is_active, is_clear_override);
        if let Some(dd) = &dd_opt {
            sup.set(true);
            let first = if st.is_global_page {
                "Unset".to_owned()
            } else if let Some(g) = global_val {
                format!("Inherit ({})", label_fn(g))
            } else {
                "Unset".to_owned()
            };
            let mut labels: Vec<String> = vec![first];
            for &v in variants {
                if !st.is_global_page
                    && global_val.is_some()
                    && clear_variant.is_some_and(|cv| cv == v)
                    && global_val != Some(v)
                {
                    labels.push(format!("Clear / Off ({})", label_fn(v)));
                } else {
                    labels.push(label_fn(v).to_owned());
                }
            }
            if *last_labels.borrow() != labels {
                let str_refs: Vec<&str> = labels.iter().map(String::as_str).collect();
                dd.set_model(Some(&gtk::StringList::new(&str_refs)));
                *last_labels.borrow_mut() = labels;
            }
            let selected_idx = layer_val
                .and_then(|lv| variants.iter().position(|v| *v == lv))
                .map_or(0, |i| (i + 1) as u32);
            dd.set_selected(selected_idx);
            sup.set(false);
        }
    });

    RowHandle {
        row: shell.row.clone(),
        search_text: format!("{title} {flag_hint} {tooltip} {keywords}").to_ascii_lowercase(),
        sync,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_resolution_row(
    ctx: &SharedCtx,
    title: &str,
    flag_hint: &str,
    tooltip: &str,
    keywords: &str,
    presets: &'static [(&'static str, u32, u32)],
    include_monitor_detect: bool,
    getter: fn(&GsaGamescopeConfig) -> (Option<u32>, Option<u32>),
    setter: fn(&mut GsaGamescopeConfig, Option<u32>, Option<u32>, Option<u32>),
) -> RowHandle {
    let shell = Rc::new(field_shell(title, flag_hint, tooltip));
    let read_only = ctx.state.borrow().read_only;

    struct PopRefs {
        menu_btn: gtk::MenuButton,
        w_entry: gtk::Entry,
        h_entry: gtk::Entry,
        err_lbl: gtk::Label,
        clear_btn: gtk::Button,
        inh_btn: gtk::Button,
    }

    let pop_opt = if !read_only {
        let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        pop_box.set_margin_top(8);
        pop_box.set_margin_bottom(8);
        pop_box.set_margin_start(10);
        pop_box.set_margin_end(10);
        pop_box.append(&label(title, "heading"));

        let popover = gtk::Popover::builder().child(&pop_box).build();

        if include_monitor_detect {
            let monitors = detect_monitors();
            if !monitors.is_empty() {
                let mon_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
                for (mlabel, mw, mh, mhz) in monitors {
                    let mb = gtk::Button::with_label(&mlabel);
                    mb.add_css_class("suggested-action");
                    mb.update_property(&[Property::Label(&mlabel)]);
                    let state_c = ctx.state.clone();
                    let on_upd = ctx.on_update.clone();
                    let pop_w = popover.downgrade();
                    mb.connect_clicked(move |_| {
                        let mut next = state_c.borrow().layer().clone();
                        setter(&mut next, Some(mw), Some(mh), mhz);
                        on_upd(if next.is_empty() { None } else { Some(next) });
                        if let Some(p) = pop_w.upgrade() {
                            p.popdown();
                        }
                    });
                    mon_box.append(&mb);
                }
                pop_box.append(&mon_box);
            }
        }

        let presets_flow = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .max_children_per_line(2)
            .column_spacing(4)
            .row_spacing(4)
            .build();
        for &(lbl, pw, ph) in presets {
            let b = gtk::Button::with_label(lbl);
            let state_c = ctx.state.clone();
            let on_upd = ctx.on_update.clone();
            let pop_w = popover.downgrade();
            b.connect_clicked(move |_| {
                let mut next = state_c.borrow().layer().clone();
                setter(&mut next, Some(pw), Some(ph), None);
                on_upd(if next.is_empty() { None } else { Some(next) });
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
            .build();
        w_entry.update_property(&[Property::Label(&format!("{title} width"))]);
        let h_entry = gtk::Entry::builder()
            .placeholder_text("Height")
            .width_chars(6)
            .build();
        h_entry.update_property(&[Property::Label(&format!("{title} height"))]);
        custom_row.append(&w_entry);
        custom_row.append(&gtk::Label::new(Some("×")));
        custom_row.append(&h_entry);
        pop_box.append(&custom_row);

        let err_lbl = label("", "error");
        err_lbl.set_visible(false);
        pop_box.append(&err_lbl);

        let btn_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let clear_btn = gtk::Button::with_label("Clear");
        let inh_btn = gtk::Button::with_label("Inherit");
        inh_btn.set_visible(false);
        let stage_btn = gtk::Button::with_label("Stage");
        stage_btn.add_css_class("suggested-action");
        btn_row.append(&clear_btn);
        btn_row.append(&inh_btn);
        btn_row.append(&stage_btn);
        pop_box.append(&btn_row);

        {
            let state_c = ctx.state.clone();
            let on_upd = ctx.on_update.clone();
            let pop_w = popover.downgrade();
            inh_btn.connect_clicked(move |_| {
                let mut next = state_c.borrow().layer().clone();
                setter(&mut next, None, None, None);
                on_upd(if next.is_empty() { None } else { Some(next) });
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
            });
        }
        {
            let state_c = ctx.state.clone();
            let on_upd = ctx.on_update.clone();
            let pop_w = popover.downgrade();
            clear_btn.connect_clicked(move |_| {
                let st = state_c.borrow();
                let global_wh = getter(&st.global_cfg);
                let global_has =
                    global_wh.0.is_some_and(|v| v > 0) && global_wh.1.is_some_and(|v| v > 0);
                let mut next = st.layer().clone();
                drop(st);
                if !state_c.borrow().is_global_page && global_has {
                    setter(&mut next, Some(0), Some(0), None);
                } else {
                    setter(&mut next, None, None, None);
                }
                on_upd(if next.is_empty() { None } else { Some(next) });
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
            });
        }
        {
            let state_c = ctx.state.clone();
            let on_upd = ctx.on_update.clone();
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
                        let mut next = state_c.borrow().layer().clone();
                        setter(&mut next, Some(w), Some(h), None);
                        on_upd(if next.is_empty() { None } else { Some(next) });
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
        {
            let stage_w = stage_btn.downgrade();
            w_entry.connect_activate(move |_| {
                if let Some(b) = stage_w.upgrade() {
                    b.emit_clicked();
                }
            });
            let stage_w2 = stage_btn.downgrade();
            h_entry.connect_activate(move |_| {
                if let Some(b) = stage_w2.upgrade() {
                    b.emit_clicked();
                }
            });
        }

        let menu_btn = gtk::MenuButton::builder()
            .label("Set…")
            .popover(&popover)
            .valign(gtk::Align::Center)
            .build();
        menu_btn.add_css_class("gsa-tweak-ctrl");
        let slug: String = flag_hint
            .trim_start_matches('-')
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect();
        menu_btn.set_widget_name(&format!("gsa-gamescope-ctrl-{slug}"));
        menu_btn.update_property(&[Property::Description(&format!("{title}: {tooltip}"))]);
        shell.ctrl_box.prepend(&menu_btn);
        Some(PopRefs {
            menu_btn,
            w_entry,
            h_entry,
            err_lbl,
            clear_btn,
            inh_btn,
        })
    } else {
        None
    };

    let shell_c = shell.clone();
    let sync: FieldUpdater = Rc::new(move |st| {
        let global_wh = getter(&st.global_cfg);
        let layer_wh = getter(st.layer());
        let eff_w = if st.is_global_page {
            layer_wh.0
        } else {
            layer_wh.0.or(global_wh.0)
        }
        .filter(|&v| v > 0);
        let eff_h = if st.is_global_page {
            layer_wh.1
        } else {
            layer_wh.1.or(global_wh.1)
        }
        .filter(|&v| v > 0);
        let is_active = eff_w.is_some() && eff_h.is_some();
        let global_has = global_wh.0.is_some_and(|v| v > 0) && global_wh.1.is_some_and(|v| v > 0);
        let is_unset_override = !st.is_global_page && layer_wh.0 == Some(0) && global_has;
        let has_layer_override =
            !st.is_global_page && (layer_wh.0.is_some() || layer_wh.1.is_some());

        let chip = if st.is_global_page {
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
        update_shell_state(&shell_c, chip, is_active, is_unset_override);
        if let Some(p) = &pop_opt {
            let caption = match (eff_w, eff_h) {
                (Some(w), Some(h)) => format!("{w}×{h}"),
                _ => "Set…".to_owned(),
            };
            p.menu_btn.set_label(&caption);
            p.w_entry
                .set_text(&eff_w.map(|v| v.to_string()).unwrap_or_default());
            p.h_entry
                .set_text(&eff_h.map(|v| v.to_string()).unwrap_or_default());
            p.err_lbl.set_visible(false);
            p.clear_btn.set_label(if !st.is_global_page && global_has {
                "Clear for game"
            } else {
                "Clear"
            });
            p.inh_btn
                .set_visible(!st.is_global_page && has_layer_override);
        }
    });

    RowHandle {
        row: shell.row.clone(),
        search_text: format!("{title} {flag_hint} {tooltip} {keywords}").to_ascii_lowercase(),
        sync,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_u32_row(
    ctx: &SharedCtx,
    title: &str,
    flag_hint: &str,
    tooltip: &str,
    keywords: &str,
    presets: &'static [&'static str],
    min_v: u32,
    max_v: u32,
    include_monitor_hz: bool,
    getter: fn(&GsaGamescopeConfig) -> Option<u32>,
    setter: fn(&mut GsaGamescopeConfig, Option<u32>),
) -> RowHandle {
    let shell = Rc::new(field_shell(title, flag_hint, tooltip));
    let read_only = ctx.state.borrow().read_only;

    struct PopRefs {
        menu_btn: gtk::MenuButton,
        entry: gtk::Entry,
        err_lbl: gtk::Label,
        clear_btn: gtk::Button,
        inh_btn: gtk::Button,
    }

    let pop_opt = if !read_only {
        let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        pop_box.set_margin_top(8);
        pop_box.set_margin_bottom(8);
        pop_box.set_margin_start(10);
        pop_box.set_margin_end(10);
        pop_box.append(&label(title, "heading"));

        let entry = gtk::Entry::builder()
            .placeholder_text(format!("{min_v}–{max_v}"))
            .build();
        entry.update_property(&[Property::Label(title)]);
        pop_box.append(&entry);

        let mut all_presets: Vec<String> = presets.iter().map(|s| (*s).to_owned()).collect();
        if include_monitor_hz {
            for (_, _, _, hz_opt) in detect_monitors() {
                if let Some(hz) = hz_opt {
                    let s = hz.to_string();
                    if !all_presets.contains(&s) {
                        all_presets.push(s);
                    }
                }
            }
        }
        if !all_presets.is_empty() {
            let p_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            for p in all_presets {
                let pb = gtk::Button::with_label(&p);
                let e_w = entry.downgrade();
                let p_c = p.clone();
                pb.connect_clicked(move |_| {
                    if let Some(e) = e_w.upgrade() {
                        e.set_text(&p_c);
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
        let clear_btn = gtk::Button::with_label("Clear");
        let inh_btn = gtk::Button::with_label("Inherit");
        inh_btn.set_visible(false);
        let stage_btn = gtk::Button::with_label("Stage");
        stage_btn.add_css_class("suggested-action");
        btn_row.append(&clear_btn);
        btn_row.append(&inh_btn);
        btn_row.append(&stage_btn);
        pop_box.append(&btn_row);

        {
            let state_c = ctx.state.clone();
            let on_upd = ctx.on_update.clone();
            let pop_w = popover.downgrade();
            inh_btn.connect_clicked(move |_| {
                let mut next = state_c.borrow().layer().clone();
                setter(&mut next, None);
                on_upd(if next.is_empty() { None } else { Some(next) });
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
            });
        }
        {
            let state_c = ctx.state.clone();
            let on_upd = ctx.on_update.clone();
            let pop_w = popover.downgrade();
            clear_btn.connect_clicked(move |_| {
                let st = state_c.borrow();
                let global_has = getter(&st.global_cfg).is_some_and(|v| v > 0);
                let is_global = st.is_global_page;
                let mut next = st.layer().clone();
                drop(st);
                setter(
                    &mut next,
                    if !is_global && global_has {
                        Some(0)
                    } else {
                        None
                    },
                );
                on_upd(if next.is_empty() { None } else { Some(next) });
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
            });
        }
        {
            let state_c = ctx.state.clone();
            let on_upd = ctx.on_update.clone();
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
                        let mut next = state_c.borrow().layer().clone();
                        setter(&mut next, Some(v));
                        on_upd(if next.is_empty() { None } else { Some(next) });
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
        {
            let stage_w = stage_btn.downgrade();
            entry.connect_activate(move |_| {
                if let Some(b) = stage_w.upgrade() {
                    b.emit_clicked();
                }
            });
        }

        let menu_btn = gtk::MenuButton::builder()
            .label("Set…")
            .popover(&popover)
            .valign(gtk::Align::Center)
            .build();
        menu_btn.add_css_class("gsa-tweak-ctrl");
        let slug: String = flag_hint
            .trim_start_matches('-')
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect();
        menu_btn.set_widget_name(&format!("gsa-gamescope-ctrl-{slug}"));
        menu_btn.update_property(&[Property::Description(&format!("{title}: {tooltip}"))]);
        shell.ctrl_box.prepend(&menu_btn);
        Some(PopRefs {
            menu_btn,
            entry,
            err_lbl,
            clear_btn,
            inh_btn,
        })
    } else {
        None
    };

    let shell_c = shell.clone();
    let sync: FieldUpdater = Rc::new(move |st| {
        let global_val = getter(&st.global_cfg);
        let layer_val = getter(st.layer());
        let eff = if st.is_global_page {
            layer_val
        } else {
            layer_val.or(global_val)
        }
        .filter(|&v| v > 0);
        let global_has = global_val.is_some_and(|v| v > 0);
        let is_unset_override = !st.is_global_page && layer_val == Some(0) && global_has;
        let chip = if st.is_global_page {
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
        update_shell_state(&shell_c, chip, eff.is_some(), is_unset_override);
        if let Some(p) = &pop_opt {
            p.menu_btn
                .set_label(&eff.map_or_else(|| "Set…".to_owned(), |v| v.to_string()));
            p.entry
                .set_text(&eff.map(|v| v.to_string()).unwrap_or_default());
            p.err_lbl.set_visible(false);
            p.clear_btn.set_label(if !st.is_global_page && global_has {
                "Clear for game"
            } else {
                "Clear"
            });
            p.inh_btn
                .set_visible(!st.is_global_page && layer_val.is_some());
        }
    });

    RowHandle {
        row: shell.row.clone(),
        search_text: format!("{title} {flag_hint} {tooltip} {keywords}").to_ascii_lowercase(),
        sync,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_i32_row(
    ctx: &SharedCtx,
    title: &str,
    flag_hint: &str,
    tooltip: &str,
    keywords: &str,
    presets: &'static [&'static str],
    min_v: i32,
    max_v: i32,
    getter: fn(&GsaGamescopeConfig) -> Option<i32>,
    setter: fn(&mut GsaGamescopeConfig, Option<i32>),
) -> RowHandle {
    let shell = Rc::new(field_shell(title, flag_hint, tooltip));
    let read_only = ctx.state.borrow().read_only;

    struct PopRefs {
        menu_btn: gtk::MenuButton,
        entry: gtk::Entry,
        err_lbl: gtk::Label,
        clear_btn: gtk::Button,
        inh_btn: gtk::Button,
    }

    let pop_opt = if !read_only {
        let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        pop_box.set_margin_top(8);
        pop_box.set_margin_bottom(8);
        pop_box.set_margin_start(10);
        pop_box.set_margin_end(10);
        pop_box.append(&label(title, "heading"));

        let entry = gtk::Entry::builder()
            .placeholder_text(format!("{min_v}–{max_v}"))
            .build();
        entry.update_property(&[Property::Label(title)]);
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
        let clear_btn = gtk::Button::with_label("Clear");
        let inh_btn = gtk::Button::with_label("Inherit");
        inh_btn.set_visible(false);
        let stage_btn = gtk::Button::with_label("Stage");
        stage_btn.add_css_class("suggested-action");
        btn_row.append(&clear_btn);
        btn_row.append(&inh_btn);
        btn_row.append(&stage_btn);
        pop_box.append(&btn_row);

        {
            let state_c = ctx.state.clone();
            let on_upd = ctx.on_update.clone();
            let pop_w = popover.downgrade();
            inh_btn.connect_clicked(move |_| {
                let mut next = state_c.borrow().layer().clone();
                setter(&mut next, None);
                on_upd(if next.is_empty() { None } else { Some(next) });
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
            });
        }
        {
            let state_c = ctx.state.clone();
            let on_upd = ctx.on_update.clone();
            let pop_w = popover.downgrade();
            clear_btn.connect_clicked(move |_| {
                let st = state_c.borrow();
                let global_has = getter(&st.global_cfg).is_some_and(|v| v >= 0);
                let is_global = st.is_global_page;
                let mut next = st.layer().clone();
                drop(st);
                setter(
                    &mut next,
                    if !is_global && global_has {
                        Some(-1)
                    } else {
                        None
                    },
                );
                on_upd(if next.is_empty() { None } else { Some(next) });
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
            });
        }
        {
            let state_c = ctx.state.clone();
            let on_upd = ctx.on_update.clone();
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
                        let mut next = state_c.borrow().layer().clone();
                        setter(&mut next, Some(v));
                        on_upd(if next.is_empty() { None } else { Some(next) });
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
        {
            let stage_w = stage_btn.downgrade();
            entry.connect_activate(move |_| {
                if let Some(b) = stage_w.upgrade() {
                    b.emit_clicked();
                }
            });
        }

        let menu_btn = gtk::MenuButton::builder()
            .label("Set…")
            .popover(&popover)
            .valign(gtk::Align::Center)
            .build();
        menu_btn.add_css_class("gsa-tweak-ctrl");
        let slug: String = flag_hint
            .trim_start_matches('-')
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect();
        menu_btn.set_widget_name(&format!("gsa-gamescope-ctrl-{slug}"));
        menu_btn.update_property(&[Property::Description(&format!("{title}: {tooltip}"))]);
        shell.ctrl_box.prepend(&menu_btn);
        Some(PopRefs {
            menu_btn,
            entry,
            err_lbl,
            clear_btn,
            inh_btn,
        })
    } else {
        None
    };

    let shell_c = shell.clone();
    let sync: FieldUpdater = Rc::new(move |st| {
        let global_val = getter(&st.global_cfg);
        let layer_val = getter(st.layer());
        let eff = if st.is_global_page {
            layer_val
        } else {
            layer_val.or(global_val)
        }
        .filter(|&v| v >= 0);
        let global_has = global_val.is_some_and(|v| v >= 0);
        let is_unset_override = !st.is_global_page && layer_val == Some(-1) && global_has;
        let chip = if st.is_global_page {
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
        update_shell_state(&shell_c, chip, eff.is_some(), is_unset_override);
        if let Some(p) = &pop_opt {
            p.menu_btn
                .set_label(&eff.map_or_else(|| "Set…".to_owned(), |v| v.to_string()));
            p.entry
                .set_text(&eff.map(|v| v.to_string()).unwrap_or_default());
            p.err_lbl.set_visible(false);
            p.clear_btn.set_label(if !st.is_global_page && global_has {
                "Clear for game"
            } else {
                "Clear"
            });
            p.inh_btn
                .set_visible(!st.is_global_page && layer_val.is_some());
        }
    });

    RowHandle {
        row: shell.row.clone(),
        search_text: format!("{title} {flag_hint} {tooltip} {keywords}").to_ascii_lowercase(),
        sync,
    }
}

fn build_sharpness_scale_row(ctx: &SharedCtx) -> RowHandle {
    let title = "Upscaler sharpness";
    let flag_hint = "--sharpness";
    let tooltip = "Sharpness for FSR/NIS from 0 (maximum sharpness) to 20 (minimum sharpness).";
    let keywords = "essentials fsr nis sharpness upscaler";
    let shell = Rc::new(field_shell(title, flag_hint, tooltip));
    let read_only = ctx.state.borrow().read_only;

    struct ScaleRefs {
        scale: gtk::Scale,
        val_lbl: gtk::Label,
        clear_btn: gtk::Button,
        inh_btn: gtk::Button,
    }

    let refs_opt = if !read_only {
        let adj = gtk::Adjustment::new(0.0, 0.0, 20.0, 1.0, 5.0, 0.0);
        let scale = gtk::Scale::new(gtk::Orientation::Horizontal, Some(&adj));
        scale.set_digits(0);
        scale.set_draw_value(false);
        scale.set_width_request(112);
        scale.set_valign(gtk::Align::Center);
        scale.set_widget_name("gsa-gamescope-sharpness-scale");
        scale.update_property(&[Property::Label(title), Property::Description(tooltip)]);

        let val_lbl = label("Unset", "gsa-tweak-key");
        val_lbl.set_width_chars(5);
        val_lbl.set_xalign(1.0);
        val_lbl.set_valign(gtk::Align::Center);

        {
            let state_c = ctx.state.clone();
            let sup_c = ctx.suppress.clone();
            let on_upd = ctx.on_update.clone();
            scale.connect_value_changed(move |s| {
                if sup_c.get() {
                    return;
                }
                let val = s.value().round().clamp(0.0, 20.0) as i32;
                let mut next = state_c.borrow().layer().clone();
                next.sharpness = Some(val);
                on_upd(if next.is_empty() { None } else { Some(next) });
            });
            // Allow staging `0` (maximum sharpness) directly from Unset without dragging away first.
            let click = gtk::GestureClick::new();
            let state_click = ctx.state.clone();
            let sup_click = ctx.suppress.clone();
            let on_upd_click = ctx.on_update.clone();
            let scale_w = scale.downgrade();
            click.connect_released(move |_, _, _, _| {
                if sup_click.get() {
                    return;
                }
                let Some(s) = scale_w.upgrade() else { return };
                let (is_unset, mut next) = {
                    let st = state_click.borrow();
                    let layer = st.layer();
                    (layer.sharpness.is_none(), layer.clone())
                };
                if is_unset {
                    let val = s.value().round().clamp(0.0, 20.0) as i32;
                    next.sharpness = Some(val);
                    on_upd_click(if next.is_empty() { None } else { Some(next) });
                }
            });
            scale.add_controller(click);
        }

        let clear_btn = gtk::Button::builder()
            .icon_name("edit-clear-symbolic")
            .tooltip_text("Clear sharpness")
            .valign(gtk::Align::Center)
            .build();
        clear_btn.add_css_class("flat");
        clear_btn.add_css_class("gsa-tweak-help-btn");
        clear_btn.update_property(&[Property::Label("Clear upscaler sharpness")]);
        {
            let state_c = ctx.state.clone();
            let on_upd = ctx.on_update.clone();
            clear_btn.connect_clicked(move |_| {
                let st = state_c.borrow();
                let global_has = st.global_cfg.sharpness.is_some_and(|v| v >= 0);
                let is_global = st.is_global_page;
                let mut next = st.layer().clone();
                drop(st);
                next.sharpness = if !is_global && global_has {
                    Some(-1)
                } else {
                    None
                };
                on_upd(if next.is_empty() { None } else { Some(next) });
            });
        }

        let inh_btn = gtk::Button::builder()
            .icon_name("edit-undo-symbolic")
            .tooltip_text("Revert to Global")
            .valign(gtk::Align::Center)
            .build();
        inh_btn.add_css_class("flat");
        inh_btn.add_css_class("gsa-tweak-help-btn");
        inh_btn.update_property(&[Property::Label("Revert upscaler sharpness to Global")]);
        {
            let state_c = ctx.state.clone();
            let on_upd = ctx.on_update.clone();
            inh_btn.connect_clicked(move |_| {
                let mut next = state_c.borrow().layer().clone();
                next.sharpness = None;
                on_upd(if next.is_empty() { None } else { Some(next) });
            });
        }

        shell.ctrl_box.prepend(&inh_btn);
        shell.ctrl_box.prepend(&clear_btn);
        shell.ctrl_box.prepend(&val_lbl);
        shell.ctrl_box.prepend(&scale);
        Some(ScaleRefs {
            scale,
            val_lbl,
            clear_btn,
            inh_btn,
        })
    } else {
        None
    };

    let sup = ctx.suppress.clone();
    let shell_c = shell.clone();
    let sync: FieldUpdater = Rc::new(move |st| {
        let global_val = st.global_cfg.sharpness;
        let layer_val = st.layer().sharpness;
        let eff = if st.is_global_page {
            layer_val
        } else {
            layer_val.or(global_val)
        }
        .filter(|&v| v >= 0);
        let global_has = global_val.is_some_and(|v| v >= 0);
        let is_unset_override = !st.is_global_page && layer_val == Some(-1) && global_has;
        let chip = if st.is_global_page {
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
        update_shell_state(&shell_c, chip, eff.is_some(), is_unset_override);
        if let Some(r) = &refs_opt {
            sup.set(true);
            r.scale.set_value(f64::from(eff.unwrap_or(0)));
            sup.set(false);
            r.val_lbl
                .set_label(&eff.map_or_else(|| "Unset".to_owned(), |v| v.to_string()));
            r.clear_btn.set_visible(eff.is_some());
            r.inh_btn
                .set_visible(!st.is_global_page && layer_val.is_some());
        }
    });

    RowHandle {
        row: shell.row.clone(),
        search_text: format!("{title} {flag_hint} {tooltip} {keywords}").to_ascii_lowercase(),
        sync,
    }
}

fn build_sdr_gamut_scale_row(ctx: &SharedCtx) -> RowHandle {
    let title = "SDR gamut wideness";
    let flag_hint = "--sdr-gamut-wideness";
    let tooltip = "Gamut wideness for SDR content (0.0 to 1.0).";
    let keywords = "hdr color sdr gamut wideness";
    let shell = Rc::new(field_shell(title, flag_hint, tooltip));
    let read_only = ctx.state.borrow().read_only;

    struct ScaleRefs {
        scale: gtk::Scale,
        val_lbl: gtk::Label,
        clear_btn: gtk::Button,
        inh_btn: gtk::Button,
    }

    let refs_opt = if !read_only {
        let adj = gtk::Adjustment::new(0.5, 0.0, 1.0, 0.05, 0.1, 0.0);
        let scale = gtk::Scale::new(gtk::Orientation::Horizontal, Some(&adj));
        scale.set_digits(2);
        scale.set_draw_value(false);
        scale.set_width_request(112);
        scale.set_valign(gtk::Align::Center);
        scale.set_widget_name("gsa-gamescope-gamut-scale");
        scale.update_property(&[Property::Label(title), Property::Description(tooltip)]);

        let val_lbl = label("Unset", "gsa-tweak-key");
        val_lbl.set_width_chars(5);
        val_lbl.set_xalign(1.0);
        val_lbl.set_valign(gtk::Align::Center);

        {
            let state_c = ctx.state.clone();
            let sup_c = ctx.suppress.clone();
            let on_upd = ctx.on_update.clone();
            scale.connect_value_changed(move |s| {
                if sup_c.get() {
                    return;
                }
                let val = (s.value().clamp(0.0, 1.0) * 100.0).round() / 100.0;
                let mut next = state_c.borrow().layer().clone();
                next.sdr_gamut_wideness = Some(format!("{val:.2}"));
                on_upd(if next.is_empty() { None } else { Some(next) });
            });
            // Allow staging `0.50` directly from Unset without dragging away first.
            let click = gtk::GestureClick::new();
            let state_click = ctx.state.clone();
            let sup_click = ctx.suppress.clone();
            let on_upd_click = ctx.on_update.clone();
            let scale_w = scale.downgrade();
            click.connect_released(move |_, _, _, _| {
                if sup_click.get() {
                    return;
                }
                let Some(s) = scale_w.upgrade() else { return };
                let (is_unset, mut next) = {
                    let st = state_click.borrow();
                    let layer = st.layer();
                    (layer.sdr_gamut_wideness.is_none(), layer.clone())
                };
                if is_unset {
                    let val = (s.value().clamp(0.0, 1.0) * 100.0).round() / 100.0;
                    next.sdr_gamut_wideness = Some(format!("{val:.2}"));
                    on_upd_click(if next.is_empty() { None } else { Some(next) });
                }
            });
            scale.add_controller(click);
        }

        let clear_btn = gtk::Button::builder()
            .icon_name("edit-clear-symbolic")
            .tooltip_text("Clear SDR gamut wideness")
            .valign(gtk::Align::Center)
            .build();
        clear_btn.add_css_class("flat");
        clear_btn.add_css_class("gsa-tweak-help-btn");
        clear_btn.update_property(&[Property::Label("Clear SDR gamut wideness")]);
        {
            let state_c = ctx.state.clone();
            let on_upd = ctx.on_update.clone();
            clear_btn.connect_clicked(move |_| {
                let st = state_c.borrow();
                let global_has = st
                    .global_cfg
                    .sdr_gamut_wideness
                    .as_deref()
                    .is_some_and(|s| !s.is_empty());
                let is_global = st.is_global_page;
                let mut next = st.layer().clone();
                drop(st);
                next.sdr_gamut_wideness = if !is_global && global_has {
                    Some(String::new())
                } else {
                    None
                };
                on_upd(if next.is_empty() { None } else { Some(next) });
            });
        }

        let inh_btn = gtk::Button::builder()
            .icon_name("edit-undo-symbolic")
            .tooltip_text("Revert to Global")
            .valign(gtk::Align::Center)
            .build();
        inh_btn.add_css_class("flat");
        inh_btn.add_css_class("gsa-tweak-help-btn");
        inh_btn.update_property(&[Property::Label("Revert SDR gamut wideness to Global")]);
        {
            let state_c = ctx.state.clone();
            let on_upd = ctx.on_update.clone();
            inh_btn.connect_clicked(move |_| {
                let mut next = state_c.borrow().layer().clone();
                next.sdr_gamut_wideness = None;
                on_upd(if next.is_empty() { None } else { Some(next) });
            });
        }

        shell.ctrl_box.prepend(&inh_btn);
        shell.ctrl_box.prepend(&clear_btn);
        shell.ctrl_box.prepend(&val_lbl);
        shell.ctrl_box.prepend(&scale);
        Some(ScaleRefs {
            scale,
            val_lbl,
            clear_btn,
            inh_btn,
        })
    } else {
        None
    };

    let sup = ctx.suppress.clone();
    let shell_c = shell.clone();
    let sync: FieldUpdater = Rc::new(move |st| {
        let global_val = st.global_cfg.sdr_gamut_wideness.as_deref();
        let layer_val = st.layer().sdr_gamut_wideness.as_deref();
        let eff = if st.is_global_page {
            layer_val
        } else {
            layer_val.or(global_val)
        }
        .filter(|s| !s.is_empty());
        let global_has = global_val.is_some_and(|s| !s.is_empty());
        let is_unset_override = !st.is_global_page && layer_val == Some("") && global_has;
        let chip = if st.is_global_page {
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
        update_shell_state(&shell_c, chip, eff.is_some(), is_unset_override);
        if let Some(r) = &refs_opt {
            sup.set(true);
            let num = eff
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|v| v.is_finite())
                .unwrap_or(0.5)
                .clamp(0.0, 1.0);
            r.scale.set_value(num);
            sup.set(false);
            r.val_lbl.set_label(eff.unwrap_or("Unset"));
            r.clear_btn.set_visible(eff.is_some());
            r.inh_btn
                .set_visible(!st.is_global_page && layer_val.is_some());
        }
    });

    RowHandle {
        row: shell.row.clone(),
        search_text: format!("{title} {flag_hint} {tooltip} {keywords}").to_ascii_lowercase(),
        sync,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_validated_text_row(
    ctx: &SharedCtx,
    title: &str,
    flag_hint: &str,
    tooltip: &str,
    keywords: &str,
    presets: &'static [&'static str],
    placeholder: &'static str,
    validator: fn(&str) -> bool,
    error_msg: &'static str,
    getter: fn(&GsaGamescopeConfig) -> Option<String>,
    setter: fn(&mut GsaGamescopeConfig, Option<String>),
) -> RowHandle {
    let shell = Rc::new(field_shell(title, flag_hint, tooltip));
    let read_only = ctx.state.borrow().read_only;

    struct PopRefs {
        menu_btn: gtk::MenuButton,
        entry: gtk::Entry,
        err_lbl: gtk::Label,
        clear_btn: gtk::Button,
        inh_btn: gtk::Button,
    }

    let pop_opt = if !read_only {
        let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        pop_box.set_margin_top(8);
        pop_box.set_margin_bottom(8);
        pop_box.set_margin_start(10);
        pop_box.set_margin_end(10);
        pop_box.append(&label(title, "heading"));

        let entry = gtk::Entry::builder().placeholder_text(placeholder).build();
        entry.update_property(&[Property::Label(title)]);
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
        let clear_btn = gtk::Button::with_label("Clear");
        let inh_btn = gtk::Button::with_label("Inherit");
        inh_btn.set_visible(false);
        let stage_btn = gtk::Button::with_label("Stage");
        stage_btn.add_css_class("suggested-action");
        btn_row.append(&clear_btn);
        btn_row.append(&inh_btn);
        btn_row.append(&stage_btn);
        pop_box.append(&btn_row);

        {
            let state_c = ctx.state.clone();
            let on_upd = ctx.on_update.clone();
            let pop_w = popover.downgrade();
            inh_btn.connect_clicked(move |_| {
                let mut next = state_c.borrow().layer().clone();
                setter(&mut next, None);
                on_upd(if next.is_empty() { None } else { Some(next) });
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
            });
        }
        {
            let state_c = ctx.state.clone();
            let on_upd = ctx.on_update.clone();
            let pop_w = popover.downgrade();
            clear_btn.connect_clicked(move |_| {
                let st = state_c.borrow();
                let global_has = getter(&st.global_cfg).is_some_and(|s| !s.is_empty());
                let is_global = st.is_global_page;
                let mut next = st.layer().clone();
                drop(st);
                setter(
                    &mut next,
                    if !is_global && global_has {
                        Some(String::new())
                    } else {
                        None
                    },
                );
                on_upd(if next.is_empty() { None } else { Some(next) });
                if let Some(p) = pop_w.upgrade() {
                    p.popdown();
                }
            });
        }
        {
            let state_c = ctx.state.clone();
            let on_upd = ctx.on_update.clone();
            let pop_w = popover.downgrade();
            let e_w = entry.downgrade();
            let err_w = err_lbl.downgrade();
            stage_btn.connect_clicked(move |_| {
                let raw = e_w
                    .upgrade()
                    .map(|e| e.text().trim().to_owned())
                    .unwrap_or_default();
                if validator(&raw) {
                    let mut next = state_c.borrow().layer().clone();
                    setter(&mut next, Some(raw));
                    on_upd(if next.is_empty() { None } else { Some(next) });
                    if let Some(p) = pop_w.upgrade() {
                        p.popdown();
                    }
                } else if let Some(l) = err_w.upgrade() {
                    l.set_label(error_msg);
                    l.set_visible(true);
                }
            });
        }
        {
            let stage_w = stage_btn.downgrade();
            entry.connect_activate(move |_| {
                if let Some(b) = stage_w.upgrade() {
                    b.emit_clicked();
                }
            });
        }

        let menu_btn = gtk::MenuButton::builder()
            .label("Set…")
            .popover(&popover)
            .valign(gtk::Align::Center)
            .build();
        menu_btn.add_css_class("gsa-tweak-ctrl");
        let slug: String = flag_hint
            .trim_start_matches('-')
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect();
        menu_btn.set_widget_name(&format!("gsa-gamescope-ctrl-{slug}"));
        menu_btn.update_property(&[Property::Description(&format!("{title}: {tooltip}"))]);
        shell.ctrl_box.prepend(&menu_btn);
        Some(PopRefs {
            menu_btn,
            entry,
            err_lbl,
            clear_btn,
            inh_btn,
        })
    } else {
        None
    };

    let shell_c = shell.clone();
    let sync: FieldUpdater = Rc::new(move |st| {
        let global_val = getter(&st.global_cfg);
        let layer_val = getter(st.layer());
        let eff = if st.is_global_page {
            layer_val.as_deref()
        } else {
            layer_val.as_deref().or(global_val.as_deref())
        }
        .filter(|s| !s.is_empty());
        let global_has = global_val.as_deref().is_some_and(|s| !s.is_empty());
        let is_unset_override =
            !st.is_global_page && layer_val.as_deref() == Some("") && global_has;
        let chip = if st.is_global_page {
            eff.map(|_| ("Global", "gsa-accent"))
        } else if is_unset_override {
            Some(("Cleared", "gsa-medium"))
        } else if layer_val.as_deref().is_some_and(|s| !s.is_empty()) {
            Some(("This game", "gsa-good"))
        } else if eff.is_some() {
            Some(("Inherited", "gsa-accent"))
        } else {
            None
        };
        update_shell_state(&shell_c, chip, eff.is_some(), is_unset_override);
        if let Some(p) = &pop_opt {
            p.menu_btn.set_label(eff.unwrap_or("Set…"));
            p.entry.set_text(eff.unwrap_or_default());
            p.err_lbl.set_visible(false);
            p.clear_btn.set_label(if !st.is_global_page && global_has {
                "Clear for game"
            } else {
                "Clear"
            });
            p.inh_btn
                .set_visible(!st.is_global_page && layer_val.is_some());
        }
    });

    RowHandle {
        row: shell.row.clone(),
        search_text: format!("{title} {flag_hint} {tooltip} {keywords}").to_ascii_lowercase(),
        sync,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_decimal_validation_rejects_zero_and_huge_values() {
        assert!(is_valid_positive_decimal("1.0"));
        assert!(is_valid_positive_decimal("0.75"));
        assert!(is_valid_positive_decimal("100"));
        assert!(!is_valid_positive_decimal("0"));
        assert!(!is_valid_positive_decimal("0.0"));
        assert!(!is_valid_positive_decimal("99999999"));
        assert!(!is_valid_positive_decimal("-1.0"));
        assert!(!is_valid_positive_decimal("abc"));

        assert!(is_valid_gamut_decimal("0.0"));
        assert!(is_valid_gamut_decimal("0.5"));
        assert!(is_valid_gamut_decimal("1.0"));
        assert!(!is_valid_gamut_decimal("1.5"));
        assert!(!is_valid_gamut_decimal("99999999"));
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn gamescope_section_in_place_updates_preserve_focus_and_filter_rows() {
        use crate::desktop::tests::{descendants, on_gtk_thread, settle, until};

        on_gtk_thread(|| {
            let window = adw::Window::builder()
                .default_width(900)
                .default_height(700)
                .build();
            window.add_css_class("gsa-workspace");
            let adv_expanded = Rc::new(Cell::new(None));
            let gs = GamescopeSection::new(GamescopeSectionArgs {
                is_global_page: false,
                read_only: false,
                two_cols: false,
                query: String::new(),
                global_cfg: GsaGamescopeConfig::default(),
                game_cfg: GsaGamescopeConfig::default(),
                external_steam_cfg: None,
                host_gamescope_installed: Some(true),
                profile_paused: false,
                adv_expanded: adv_expanded.clone(),
                on_update: Rc::new(|_| true),
            });
            window.set_content(Some(&gs.root));
            window.present();
            until(|| window.is_mapped());
            settle();

            // Expand Advanced options via the toggle button, focus sharpness scale, then trigger in-place update.
            let adv_btn = descendants(&gs.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-gamescope-advanced-expander")
                .and_then(|w| w.downcast::<gtk::Button>().ok())
                .expect("advanced expander button");
            adv_btn.emit_clicked();
            settle();
            assert!(gs.adv_box.is_visible());

            let sharpness_scale = descendants(&gs.root)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Scale>().ok())
                .find(|s| s.widget_name() == "gsa-gamescope-sharpness-scale")
                .expect("FSR sharpness scale");
            assert!(sharpness_scale.grab_focus());
            settle();

            gs.update(GamescopeUpdateArgs {
                query: String::new(),
                global_cfg: GsaGamescopeConfig {
                    enabled: Some(true),
                    output_width: Some(2560),
                    output_height: Some(1440),
                    ..Default::default()
                },
                game_cfg: GsaGamescopeConfig {
                    enabled: Some(true),
                    sharpness: Some(7),
                    ..Default::default()
                },
                external_steam_cfg: None,
                host_gamescope_installed: Some(true),
                profile_paused: false,
            });
            settle();
            assert!(
                gs.adv_box.is_visible(),
                "open advanced expander must stay open"
            );
            assert!(
                sharpness_scale.has_focus(),
                "in-place update must preserve focus on scale"
            );
            assert!((sharpness_scale.value() - 7.0).abs() < 0.01);

            // Row-level search filtering hides non-matching rows and reveals matching rows.
            gs.update(GamescopeUpdateArgs {
                query: "sharpness".into(),
                global_cfg: GsaGamescopeConfig::default(),
                game_cfg: GsaGamescopeConfig::default(),
                external_steam_cfg: None,
                host_gamescope_installed: Some(true),
                profile_paused: false,
            });
            settle();
            assert!(sharpness_scale.is_visible());
            assert!(gs.body.is_visible());

            window.close();
            settle();
        });
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn gamescope_section_shows_sharpness_flag_and_validates_prefer_output() {
        use crate::desktop::tests::{all_labels, descendants, on_gtk_thread, settle, until};

        on_gtk_thread(|| {
            let window = adw::Window::builder()
                .default_width(900)
                .default_height(700)
                .build();
            window.add_css_class("gsa-workspace");
            let adv_expanded = Rc::new(Cell::new(Some(true)));
            let staged_cfg: Rc<RefCell<Option<GsaGamescopeConfig>>> = Rc::new(RefCell::new(None));
            let staged_slot = staged_cfg.clone();
            let gs = GamescopeSection::new(GamescopeSectionArgs {
                is_global_page: false,
                read_only: false,
                two_cols: false,
                query: String::new(),
                global_cfg: GsaGamescopeConfig::default(),
                game_cfg: GsaGamescopeConfig::default(),
                external_steam_cfg: None,
                host_gamescope_installed: Some(true),
                profile_paused: false,
                adv_expanded,
                on_update: Rc::new(move |cfg| {
                    staged_slot.replace(cfg);
                    true
                }),
            });
            window.set_content(Some(&crate::desktop::scroll(&gs.root)));
            window.present();
            until(|| window.is_mapped());
            settle();

            let labels = all_labels(&gs.root);
            assert!(
                labels.iter().any(|l| l == "--sharpness"),
                "GamescopeSection must display --sharpness instead of --fsr-sharpness"
            );
            assert!(
                !labels.iter().any(|l| l == "--fsr-sharpness"),
                "GamescopeSection must not display deprecated --fsr-sharpness"
            );

            let out_btn = descendants(&gs.root)
                .into_iter()
                .find(|w| w.widget_name() == "gsa-gamescope-ctrl-o")
                .and_then(|w| w.downcast::<gtk::MenuButton>().ok())
                .expect("Gamescope -O / prefer_output MenuButton");
            let pop = out_btn.popover().expect("prefer_output popover");
            let entry = descendants(&pop)
                .into_iter()
                .find_map(|w| w.downcast::<gtk::Entry>().ok())
                .expect("prefer_output entry");
            let stage_btn = descendants(&pop)
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .find(|b| b.label().as_deref() == Some("Stage"))
                .expect("Stage button");

            // Invalid connector list displays inline error and does not stage.
            out_btn.popup();
            settle();
            entry.set_text("-bad connector!");
            stage_btn.emit_clicked();
            settle();
            assert!(
                staged_cfg.borrow().is_none(),
                "invalid connector list must not stage"
            );
            assert!(
                all_labels(&pop)
                    .iter()
                    .any(|l| l.contains("DP-1") && l.contains("HDMI-A-1")),
                "expected inline validation error for prefer_output"
            );

            // Valid connector list stages prefer_output and updates command preview.
            entry.set_text("DP-1,HDMI-A-1");
            stage_btn.emit_clicked();
            settle();
            let cfg = staged_cfg
                .borrow()
                .clone()
                .expect("valid prefer_output must stage");
            assert_eq!(cfg.prefer_output.as_deref(), Some("DP-1,HDMI-A-1"));
            assert!(
                cfg.to_argv()
                    .windows(2)
                    .any(|w| w == ["-O", "DP-1,HDMI-A-1"])
            );

            gs.update(GamescopeUpdateArgs {
                query: String::new(),
                global_cfg: GsaGamescopeConfig::default(),
                game_cfg: cfg,
                external_steam_cfg: None,
                host_gamescope_installed: Some(true),
                profile_paused: false,
            });
            settle();
            assert!(gs.preview_lbl.label().contains("-O DP-1,HDMI-A-1"));

            window.close();
            settle();
        });
    }
}
