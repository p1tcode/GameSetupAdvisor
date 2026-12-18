//! Typed, fail-closed Gamescope configuration for GSA cascading launch profiles.
//!
//! Every field is `Option<T>` so Global Launch Profile can store monitor/compositor baseline
//! defaults while individual games toggle Gamescope on/off and override or explicitly clear
//! any inherited option without raw CLI string injection.
use crate::{
    gamescope_types::{GamescopeInvocation, GamescopeLimit, GamescopeLimitKind},
    launch_profile::ProfileScope,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GamescopeWindowMode {
    Fullscreen,
    Borderless,
    Windowed,
}

impl GamescopeWindowMode {
    pub const ALL: [Self; 3] = [Self::Fullscreen, Self::Borderless, Self::Windowed];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Fullscreen => "Fullscreen (-f)",
            Self::Borderless => "Borderless (-b)",
            Self::Windowed => "Windowed",
        }
    }

    pub const fn flag(self) -> Option<&'static str> {
        match self {
            Self::Fullscreen => Some("-f"),
            Self::Borderless => Some("-b"),
            Self::Windowed => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GamescopeFilter {
    Off,
    Fsr,
    Nis,
    Linear,
    Nearest,
    Pixel,
    Sgsr,
}

impl GamescopeFilter {
    pub const ALL: [Self; 7] = [
        Self::Off,
        Self::Fsr,
        Self::Nis,
        Self::Linear,
        Self::Nearest,
        Self::Pixel,
        Self::Sgsr,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Default (Off)",
            Self::Fsr => "FSR 1.0 (fsr)",
            Self::Nis => "NVIDIA NIS (nis)",
            Self::Linear => "Linear",
            Self::Nearest => "Nearest",
            Self::Pixel => "Pixel",
            Self::Sgsr => "SGSR",
        }
    }

    pub const fn cli_value(self) -> Option<&'static str> {
        match self {
            Self::Off => None,
            Self::Fsr => Some("fsr"),
            Self::Nis => Some("nis"),
            Self::Linear => Some("linear"),
            Self::Nearest => Some("nearest"),
            Self::Pixel => Some("pixel"),
            Self::Sgsr => Some("sgsr"),
        }
    }

    pub fn from_cli(value: &str) -> Option<Self> {
        match value {
            "fsr" => Some(Self::Fsr),
            "nis" => Some(Self::Nis),
            "linear" => Some(Self::Linear),
            "nearest" => Some(Self::Nearest),
            "pixel" => Some("pixel").map(|_| Self::Pixel),
            "sgsr" => Some(Self::Sgsr),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GamescopeScaler {
    Auto,
    Integer,
    Fit,
    Fill,
    Stretch,
}

impl GamescopeScaler {
    pub const ALL: [Self; 5] = [
        Self::Auto,
        Self::Integer,
        Self::Fit,
        Self::Fill,
        Self::Stretch,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Integer => "Integer",
            Self::Fit => "Fit",
            Self::Fill => "Fill",
            Self::Stretch => "Stretch",
        }
    }

    pub const fn cli_value(self) -> Option<&'static str> {
        match self {
            Self::Auto => None,
            Self::Integer => Some("integer"),
            Self::Fit => Some("fit"),
            Self::Fill => Some("fill"),
            Self::Stretch => Some("stretch"),
        }
    }

    pub fn from_cli(value: &str) -> Option<Self> {
        match value {
            "auto" => Some(Self::Auto),
            "integer" => Some(Self::Integer),
            "fit" => Some(Self::Fit),
            "fill" => Some(Self::Fill),
            "stretch" => Some(Self::Stretch),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GamescopeBackend {
    Auto,
    Wayland,
    Sdl,
    Drm,
    Headless,
    Openvr,
}

impl GamescopeBackend {
    pub const ALL: [Self; 6] = [
        Self::Auto,
        Self::Wayland,
        Self::Sdl,
        Self::Drm,
        Self::Headless,
        Self::Openvr,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Wayland => "Wayland",
            Self::Sdl => "SDL",
            Self::Drm => "DRM",
            Self::Headless => "Headless",
            Self::Openvr => "OpenVR",
        }
    }

    pub const fn cli_value(self) -> Option<&'static str> {
        match self {
            Self::Auto => None,
            Self::Wayland => Some("wayland"),
            Self::Sdl => Some("sdl"),
            Self::Drm => Some("drm"),
            Self::Headless => Some("headless"),
            Self::Openvr => Some("openvr"),
        }
    }

    pub fn from_cli(value: &str) -> Option<Self> {
        match value {
            "auto" => Some(Self::Auto),
            "wayland" => Some(Self::Wayland),
            "sdl" => Some(Self::Sdl),
            "drm" => Some(Self::Drm),
            "headless" => Some(Self::Headless),
            "openvr" => Some(Self::Openvr),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GamescopeOrientation {
    Normal,
    Left,
    Right,
    Upsidedown,
}

impl GamescopeOrientation {
    pub const ALL: [Self; 4] = [Self::Normal, Self::Left, Self::Right, Self::Upsidedown];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Upsidedown => "Upside down",
        }
    }

    pub const fn cli_value(self) -> Option<&'static str> {
        match self {
            Self::Normal => None,
            Self::Left => Some("left"),
            Self::Right => Some("right"),
            Self::Upsidedown => Some("upsidedown"),
        }
    }

    pub fn from_cli(value: &str) -> Option<Self> {
        match value {
            "normal" => Some(Self::Normal),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "upsidedown" => Some(Self::Upsidedown),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GamescopeDrmMode {
    Auto,
    Cvt,
    Fixed,
}

impl GamescopeDrmMode {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Cvt, Self::Fixed];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Cvt => "CVT",
            Self::Fixed => "Fixed",
        }
    }

    pub const fn cli_value(self) -> Option<&'static str> {
        match self {
            Self::Auto => None,
            Self::Cvt => Some("cvt"),
            Self::Fixed => Some("fixed"),
        }
    }

    pub fn from_cli(value: &str) -> Option<Self> {
        match value {
            "cvt" => Some(Self::Cvt),
            "fixed" => Some(Self::Fixed),
            _ => None,
        }
    }
}

/// Strictly typed Gamescope configuration layer (`global.json` or `games/<id>.json`).
///
/// `None` means "inherit from Global" (or unset in Global). Explicit zero / `-1` / empty
/// string / `Off` / `false` overrides an inherited Global value so per-game profiles can
/// cleanly turn off or clear any inherited setting.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GsaGamescopeConfig {
    // ── Essentials ("get it working" baseline) ────────────────────────────
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nested_width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nested_height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_mode: Option<GamescopeWindowMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_rate: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upscaler_filter: Option<GamescopeFilter>,
    /// `-1` explicitly clears an inherited Global value; `0..=20` sets `--sharpness`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sharpness: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hdr_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adaptive_sync: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mangoapp: Option<bool>,

    // ── Advanced: Display & Scaling ───────────────────────────────────────
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scaler: Option<GamescopeScaler>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_scale: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub force_orientation: Option<GamescopeOrientation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub force_windows_fullscreen: Option<bool>,
    /// `-1` explicitly clears an inherited Global value; `0..=32` sets `--display-index`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_index: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefer_vk_device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefer_output: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generate_drm_mode: Option<GamescopeDrmMode>,

    // ── Advanced: Refresh & Frame Pacing ──────────────────────────────────
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unfocused_refresh_rate: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub framerate_limit: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub immediate_flips: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rt_scheduling: Option<bool>,

    // ── Advanced: HDR & Color Tuning ──────────────────────────────────────
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hdr_itm_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hdr_sdr_content_nits: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hdr_itm_sdr_nits: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hdr_itm_target_nits: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sdr_gamut_wideness: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hdr_debug_force_support: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hdr_debug_force_output: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disable_color_management: Option<bool>,

    // ── Advanced: Input & Cursor ──────────────────────────────────────────
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub force_grab_cursor: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor_scale_height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grab_keyboard: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mouse_sensitivity: Option<String>,
    /// `-1` explicitly clears an inherited Global value; `0..=600000` sets `-C`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hide_cursor_delay: Option<i32>,

    // ── Advanced: Session & Compositor ────────────────────────────────────
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expose_wayland: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam_integration: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<GamescopeBackend>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xwayland_count: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub force_composition: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disable_layers: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_alive: Option<bool>,
}

impl GsaGamescopeConfig {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Count how many Advanced Gamescope options are actively configured (excluding clear sentinels).
    pub fn advanced_active_count(&self) -> usize {
        let mut n = 0usize;
        n += usize::from(self.scaler.is_some_and(|v| v != GamescopeScaler::Auto));
        n += usize::from(self.max_scale.as_deref().is_some_and(|s| !s.is_empty()));
        n += usize::from(
            self.force_orientation
                .is_some_and(|v| v != GamescopeOrientation::Normal),
        );
        n += usize::from(self.force_windows_fullscreen == Some(true));
        n += usize::from(self.display_index.is_some_and(|v| v >= 0));
        n += usize::from(
            self.prefer_vk_device
                .as_deref()
                .is_some_and(|s| !s.is_empty()),
        );
        n += usize::from(self.prefer_output.as_deref().is_some_and(|s| !s.is_empty()));
        n += usize::from(self.generate_drm_mode.is_some());
        n += usize::from(self.unfocused_refresh_rate.is_some_and(|v| v > 0));
        n += usize::from(self.framerate_limit.is_some_and(|v| v > 0));
        n += usize::from(self.immediate_flips == Some(true));
        n += usize::from(self.rt_scheduling == Some(true));
        n += usize::from(self.hdr_itm_enabled == Some(true));
        n += usize::from(self.hdr_sdr_content_nits.is_some_and(|v| v > 0));
        n += usize::from(self.hdr_itm_sdr_nits.is_some_and(|v| v > 0));
        n += usize::from(self.hdr_itm_target_nits.is_some_and(|v| v > 0));
        n += usize::from(
            self.sdr_gamut_wideness
                .as_deref()
                .is_some_and(|s| !s.is_empty()),
        );
        n += usize::from(self.hdr_debug_force_support == Some(true));
        n += usize::from(self.hdr_debug_force_output == Some(true));
        n += usize::from(self.disable_color_management == Some(true));
        n += usize::from(self.force_grab_cursor == Some(true));
        n += usize::from(self.cursor_scale_height.is_some_and(|v| v > 0));
        n += usize::from(self.grab_keyboard == Some(true));
        n += usize::from(
            self.mouse_sensitivity
                .as_deref()
                .is_some_and(|s| !s.is_empty()),
        );
        n += usize::from(self.hide_cursor_delay.is_some_and(|v| v >= 0));
        n += usize::from(self.expose_wayland == Some(true));
        n += usize::from(self.steam_integration == Some(true));
        n += usize::from(self.backend.is_some_and(|v| v != GamescopeBackend::Auto));
        n += usize::from(self.xwayland_count.is_some_and(|v| v > 0));
        n += usize::from(self.force_composition == Some(true));
        n += usize::from(self.disable_layers == Some(true));
        n += usize::from(self.keep_alive == Some(true));
        n
    }

    pub fn validate(&self) -> Result<(), String> {
        let check_u32 = |name: &str, v: Option<u32>, max: u32| -> Result<(), String> {
            if let Some(n) = v
                && n > max
            {
                return Err(format!("Gamescope {name} must be between 0 and {max}."));
            }
            Ok(())
        };
        check_u32("output_width", self.output_width, 65536)?;
        check_u32("output_height", self.output_height, 65536)?;
        check_u32("nested_width", self.nested_width, 65536)?;
        check_u32("nested_height", self.nested_height, 65536)?;
        check_u32("refresh_rate", self.refresh_rate, 65536)?;
        check_u32("unfocused_refresh_rate", self.unfocused_refresh_rate, 65536)?;
        check_u32("framerate_limit", self.framerate_limit, 65536)?;
        check_u32("hdr_sdr_content_nits", self.hdr_sdr_content_nits, 10000)?;
        check_u32("hdr_itm_sdr_nits", self.hdr_itm_sdr_nits, 1000)?;
        check_u32("hdr_itm_target_nits", self.hdr_itm_target_nits, 10000)?;
        check_u32("cursor_scale_height", self.cursor_scale_height, 65536)?;
        check_u32("xwayland_count", self.xwayland_count, 16)?;

        if let Some(s) = self.sharpness
            && !(-1..=20).contains(&s)
        {
            return Err("Gamescope sharpness must be between 0 and 20 (or -1 to clear).".into());
        }
        if let Some(d) = self.display_index
            && !(-1..=32).contains(&d)
        {
            return Err(
                "Gamescope display_index must be between 0 and 32 (or -1 to clear).".into(),
            );
        }
        if let Some(c) = self.hide_cursor_delay
            && !(-1..=600_000).contains(&c)
        {
            return Err(
                "Gamescope hide_cursor_delay must be between 0 and 600000 ms (or -1 to clear)."
                    .into(),
            );
        }

        for (name, val) in [
            ("max_scale", &self.max_scale),
            ("sdr_gamut_wideness", &self.sdr_gamut_wideness),
            ("mouse_sensitivity", &self.mouse_sensitivity),
        ] {
            if let Some(s) = val
                && !s.is_empty()
                && !is_valid_decimal(s)
            {
                return Err(format!(
                    "Gamescope {name} must be a positive decimal number (e.g. 1.5)."
                ));
            }
        }
        if let Some(dev) = &self.prefer_vk_device
            && !dev.is_empty()
            && !is_valid_pci_device_id(dev)
        {
            return Err("Gamescope prefer_vk_device must be formatted as VENDOR:DEVICE hex (e.g. 1002:7300).".into());
        }
        if let Some(out) = &self.prefer_output
            && !out.is_empty()
            && !crate::env_registry::is_valid_gamescope_output_list(out)
        {
            return Err(
                "Gamescope prefer_output must be connector name(s) such as DP-1 or DP-1,HDMI-A-1."
                    .into(),
            );
        }
        Ok(())
    }

    /// Merge `self` (base / Global) with `override_cfg` (Per-Game), returning effective config.
    pub fn merge_with(&self, override_cfg: &Self) -> Self {
        macro_rules! pick {
            ($field:ident) => {
                override_cfg.$field.clone().or_else(|| self.$field.clone())
            };
        }
        Self {
            enabled: pick!(enabled),
            output_width: pick!(output_width),
            output_height: pick!(output_height),
            nested_width: pick!(nested_width),
            nested_height: pick!(nested_height),
            window_mode: pick!(window_mode),
            refresh_rate: pick!(refresh_rate),
            upscaler_filter: pick!(upscaler_filter),
            sharpness: pick!(sharpness),
            hdr_enabled: pick!(hdr_enabled),
            adaptive_sync: pick!(adaptive_sync),
            mangoapp: pick!(mangoapp),
            scaler: pick!(scaler),
            max_scale: pick!(max_scale),
            force_orientation: pick!(force_orientation),
            force_windows_fullscreen: pick!(force_windows_fullscreen),
            display_index: pick!(display_index),
            prefer_vk_device: pick!(prefer_vk_device),
            prefer_output: pick!(prefer_output),
            generate_drm_mode: pick!(generate_drm_mode),
            unfocused_refresh_rate: pick!(unfocused_refresh_rate),
            framerate_limit: pick!(framerate_limit),
            immediate_flips: pick!(immediate_flips),
            rt_scheduling: pick!(rt_scheduling),
            hdr_itm_enabled: pick!(hdr_itm_enabled),
            hdr_sdr_content_nits: pick!(hdr_sdr_content_nits),
            hdr_itm_sdr_nits: pick!(hdr_itm_sdr_nits),
            hdr_itm_target_nits: pick!(hdr_itm_target_nits),
            sdr_gamut_wideness: pick!(sdr_gamut_wideness),
            hdr_debug_force_support: pick!(hdr_debug_force_support),
            hdr_debug_force_output: pick!(hdr_debug_force_output),
            disable_color_management: pick!(disable_color_management),
            force_grab_cursor: pick!(force_grab_cursor),
            cursor_scale_height: pick!(cursor_scale_height),
            grab_keyboard: pick!(grab_keyboard),
            mouse_sensitivity: pick!(mouse_sensitivity),
            hide_cursor_delay: pick!(hide_cursor_delay),
            expose_wayland: pick!(expose_wayland),
            steam_integration: pick!(steam_integration),
            backend: pick!(backend),
            xwayland_count: pick!(xwayland_count),
            force_composition: pick!(force_composition),
            disable_layers: pick!(disable_layers),
            keep_alive: pick!(keep_alive),
        }
    }

    /// Build canonical validated Gamescope CLI arguments (excluding binary name and trailing `--`).
    pub fn to_argv(&self) -> Vec<String> {
        let mut args = Vec::new();

        if let Some(mode) = self.window_mode
            && let Some(flag) = mode.flag()
        {
            args.push(flag.to_owned());
        }
        if let Some(w) = self.output_width.filter(|&v| v > 0) {
            args.push("-W".into());
            args.push(w.to_string());
        }
        if let Some(h) = self.output_height.filter(|&v| v > 0) {
            args.push("-H".into());
            args.push(h.to_string());
        }
        if let Some(w) = self.nested_width.filter(|&v| v > 0) {
            args.push("-w".into());
            args.push(w.to_string());
        }
        if let Some(h) = self.nested_height.filter(|&v| v > 0) {
            args.push("-h".into());
            args.push(h.to_string());
        }
        if let Some(r) = self.refresh_rate.filter(|&v| v > 0) {
            args.push("-r".into());
            args.push(r.to_string());
        }
        if let Some(o) = self.unfocused_refresh_rate.filter(|&v| v > 0) {
            args.push("-o".into());
            args.push(o.to_string());
        }
        if let Some(lim) = self.framerate_limit.filter(|&v| v > 0) {
            args.push("--framerate-limit".into());
            args.push(lim.to_string());
        }
        if let Some(filter) = self.upscaler_filter
            && let Some(v) = filter.cli_value()
        {
            args.push("-F".into());
            args.push(v.to_owned());
        }
        if let Some(scaler) = self.scaler
            && let Some(v) = scaler.cli_value()
        {
            args.push("-S".into());
            args.push(v.to_owned());
        }
        if matches!(
            self.upscaler_filter,
            Some(GamescopeFilter::Fsr | GamescopeFilter::Nis)
        ) && let Some(s) = self.sharpness.filter(|&v| (0..=20).contains(&v))
        {
            args.push("--sharpness".into());
            args.push(s.to_string());
        }
        if let Some(m) = self.max_scale.as_deref().filter(|s| !s.is_empty()) {
            args.push("-m".into());
            args.push(m.to_owned());
        }
        if let Some(ori) = self.force_orientation
            && let Some(v) = ori.cli_value()
        {
            args.push("--force-orientation".into());
            args.push(v.to_owned());
        }
        if let Some(idx) = self.display_index.filter(|&v| v >= 0) {
            args.push("--display-index".into());
            args.push(idx.to_string());
        }
        if let Some(dev) = self.prefer_vk_device.as_deref().filter(|s| !s.is_empty()) {
            args.push("--prefer-vk-device".into());
            args.push(dev.to_owned());
        }
        if let Some(out) = self.prefer_output.as_deref().filter(|s| !s.is_empty()) {
            args.push("-O".into());
            args.push(out.to_owned());
        }
        if let Some(drm) = self.generate_drm_mode
            && let Some(v) = drm.cli_value()
        {
            args.push("--generate-drm-mode".into());
            args.push(v.to_owned());
        }
        if let Some(b) = self.backend
            && let Some(v) = b.cli_value()
        {
            args.push("--backend".into());
            args.push(v.to_owned());
        }
        if let Some(n) = self.xwayland_count.filter(|&v| v > 0) {
            args.push("--xwayland-count".into());
            args.push(n.to_string());
        }
        if let Some(n) = self.hdr_sdr_content_nits.filter(|&v| v > 0) {
            args.push("--hdr-sdr-content-nits".into());
            args.push(n.to_string());
        }
        if let Some(n) = self.hdr_itm_sdr_nits.filter(|&v| v > 0) {
            args.push("--hdr-itm-sdr-nits".into());
            args.push(n.to_string());
        }
        if let Some(n) = self.hdr_itm_target_nits.filter(|&v| v > 0) {
            args.push("--hdr-itm-target-nits".into());
            args.push(n.to_string());
        }
        if let Some(g) = self.sdr_gamut_wideness.as_deref().filter(|s| !s.is_empty()) {
            args.push("--sdr-gamut-wideness".into());
            args.push(g.to_owned());
        }
        if let Some(s) = self.mouse_sensitivity.as_deref().filter(|s| !s.is_empty()) {
            args.push("-s".into());
            args.push(s.to_owned());
        }
        if let Some(c) = self.hide_cursor_delay.filter(|&v| v >= 0) {
            args.push("-C".into());
            args.push(c.to_string());
        }
        if let Some(h) = self.cursor_scale_height.filter(|&v| v > 0) {
            args.push("--cursor-scale-height".into());
            args.push(h.to_string());
        }

        for (flag, val) in [
            ("--hdr-enabled", self.hdr_enabled),
            ("--hdr-itm-enabled", self.hdr_itm_enabled),
            ("--hdr-debug-force-support", self.hdr_debug_force_support),
            ("--hdr-debug-force-output", self.hdr_debug_force_output),
            ("--disable-color-management", self.disable_color_management),
            ("--adaptive-sync", self.adaptive_sync),
            ("--mangoapp", self.mangoapp),
            ("--force-grab-cursor", self.force_grab_cursor),
            ("-g", self.grab_keyboard),
            ("--force-windows-fullscreen", self.force_windows_fullscreen),
            ("--expose-wayland", self.expose_wayland),
            ("-e", self.steam_integration),
            ("--immediate-flips", self.immediate_flips),
            ("--rt", self.rt_scheduling),
            ("--force-composition", self.force_composition),
            ("--disable-layers", self.disable_layers),
            ("--keep-alive", self.keep_alive),
        ] {
            if val == Some(true) {
                args.push(flag.to_owned());
            }
        }

        args
    }

    pub fn display_command(&self) -> String {
        let args = self.to_argv();
        if args.is_empty() {
            "gamescope --".to_owned()
        } else {
            format!("gamescope {} --", args.join(" "))
        }
    }

    /// Import an existing parsed `GamescopeInvocation` (e.g. from Steam Launch Options)
    /// into a typed `GsaGamescopeConfig` with `enabled: Some(true)`.
    pub fn from_invocation(inv: &GamescopeInvocation) -> Self {
        let mut cfg = Self {
            enabled: Some(true),
            ..Self::default()
        };
        if inv.mangoapp_requested {
            cfg.mangoapp = Some(true);
        }
        for limit in &inv.limits {
            match limit.kind {
                GamescopeLimitKind::Foreground => cfg.refresh_rate = Some(limit.value),
                GamescopeLimitKind::Background => cfg.unfocused_refresh_rate = Some(limit.value),
                GamescopeLimitKind::RefreshDivisor => cfg.framerate_limit = Some(limit.value),
            }
        }
        let mut i = 0;
        while i < inv.flags.len() {
            let tok = inv.flags[i].as_str();
            let (flag, inline_val) = match tok.split_once('=') {
                Some((f, v)) if f.starts_with("--") => (f, Some(v)),
                _ => (tok, None),
            };
            let next = inv.flags.get(i + 1).map(String::as_str);
            let (val, value_step) = match inline_val {
                Some(v) => (Some(v), 1),
                None => (next, 2),
            };
            match flag {
                "-f" | "--fullscreen" if inline_val.is_none() => {
                    cfg.window_mode = Some(GamescopeWindowMode::Fullscreen);
                    i += 1;
                }
                "-b" | "--borderless" if inline_val.is_none() => {
                    cfg.window_mode = Some(GamescopeWindowMode::Borderless);
                    i += 1;
                }
                "-g" | "--grab" if inline_val.is_none() => {
                    cfg.grab_keyboard = Some(true);
                    i += 1;
                }
                "-e" | "--steam" if inline_val.is_none() => {
                    cfg.steam_integration = Some(true);
                    i += 1;
                }
                "--force-grab-cursor" if inline_val.is_none() => {
                    cfg.force_grab_cursor = Some(true);
                    i += 1;
                }
                "--force-windows-fullscreen" if inline_val.is_none() => {
                    cfg.force_windows_fullscreen = Some(true);
                    i += 1;
                }
                "--hdr-enabled" if inline_val.is_none() => {
                    cfg.hdr_enabled = Some(true);
                    i += 1;
                }
                "--hdr-itm-enabled" | "--hdr-itm-enable" if inline_val.is_none() => {
                    cfg.hdr_itm_enabled = Some(true);
                    i += 1;
                }
                "--hdr-debug-force-support" if inline_val.is_none() => {
                    cfg.hdr_debug_force_support = Some(true);
                    i += 1;
                }
                "--hdr-debug-force-output" if inline_val.is_none() => {
                    cfg.hdr_debug_force_output = Some(true);
                    i += 1;
                }
                "--adaptive-sync" if inline_val.is_none() => {
                    cfg.adaptive_sync = Some(true);
                    i += 1;
                }
                "--expose-wayland" if inline_val.is_none() => {
                    cfg.expose_wayland = Some(true);
                    i += 1;
                }
                "--immediate-flips" if inline_val.is_none() => {
                    cfg.immediate_flips = Some(true);
                    i += 1;
                }
                "--rt" if inline_val.is_none() => {
                    cfg.rt_scheduling = Some(true);
                    i += 1;
                }
                "--force-composition" if inline_val.is_none() => {
                    cfg.force_composition = Some(true);
                    i += 1;
                }
                "--disable-layers" if inline_val.is_none() => {
                    cfg.disable_layers = Some(true);
                    i += 1;
                }
                "--disable-color-management" if inline_val.is_none() => {
                    cfg.disable_color_management = Some(true);
                    i += 1;
                }
                "--keep-alive" if inline_val.is_none() => {
                    cfg.keep_alive = Some(true);
                    i += 1;
                }
                "-W" | "--output-width" => {
                    cfg.output_width = val.and_then(|v| v.parse().ok());
                    i += value_step;
                }
                "-H" | "--output-height" => {
                    cfg.output_height = val.and_then(|v| v.parse().ok());
                    i += value_step;
                }
                "-w" | "--nested-width" => {
                    cfg.nested_width = val.and_then(|v| v.parse().ok());
                    i += value_step;
                }
                "-h" | "--nested-height" => {
                    cfg.nested_height = val.and_then(|v| v.parse().ok());
                    i += value_step;
                }
                "-r" | "--nested-refresh" => {
                    cfg.refresh_rate = val.and_then(|v| v.parse().ok());
                    i += value_step;
                }
                "-o" | "--nested-unfocused-refresh" => {
                    cfg.unfocused_refresh_rate = val.and_then(|v| v.parse().ok());
                    i += value_step;
                }
                "--framerate-limit" => {
                    cfg.framerate_limit = val.and_then(|v| v.parse().ok());
                    i += value_step;
                }
                "-F" | "--filter" => {
                    cfg.upscaler_filter = val.and_then(GamescopeFilter::from_cli);
                    i += value_step;
                }
                "-S" | "--scaler" => {
                    cfg.scaler = val.and_then(GamescopeScaler::from_cli);
                    i += value_step;
                }
                "--sharpness" | "--fsr-sharpness" => {
                    cfg.sharpness = val.and_then(|v| v.parse().ok());
                    i += value_step;
                }
                "--cursor-scale-height" => {
                    cfg.cursor_scale_height = val.and_then(|v| v.parse().ok());
                    i += value_step;
                }
                "--hdr-sdr-content-nits" => {
                    cfg.hdr_sdr_content_nits = val.and_then(|v| v.parse().ok());
                    i += value_step;
                }
                "--hdr-itm-sdr-nits" => {
                    cfg.hdr_itm_sdr_nits = val.and_then(|v| v.parse().ok());
                    i += value_step;
                }
                "--hdr-itm-target-nits" => {
                    cfg.hdr_itm_target_nits = val.and_then(|v| v.parse().ok());
                    i += value_step;
                }
                "-C" | "--hide-cursor-delay" => {
                    cfg.hide_cursor_delay = val.and_then(|v| v.parse().ok());
                    i += value_step;
                }
                "--xwayland-count" => {
                    cfg.xwayland_count = val.and_then(|v| v.parse().ok());
                    i += value_step;
                }
                "--display-index" => {
                    cfg.display_index = val.and_then(|v| v.parse().ok());
                    i += value_step;
                }
                "-s" | "--mouse-sensitivity" => {
                    cfg.mouse_sensitivity = val.map(str::to_owned);
                    i += value_step;
                }
                "-m" | "--max-scale" => {
                    cfg.max_scale = val.map(str::to_owned);
                    i += value_step;
                }
                "--sdr-gamut-wideness" => {
                    cfg.sdr_gamut_wideness = val.map(str::to_owned);
                    i += value_step;
                }
                "--prefer-vk-device" => {
                    cfg.prefer_vk_device = val.map(str::to_owned);
                    i += value_step;
                }
                "-O" | "--prefer-output" => {
                    cfg.prefer_output = val.map(str::to_owned);
                    i += value_step;
                }
                "--backend" => {
                    cfg.backend = val.and_then(GamescopeBackend::from_cli);
                    i += value_step;
                }
                "--force-orientation" => {
                    cfg.force_orientation = val.and_then(GamescopeOrientation::from_cli);
                    i += value_step;
                }
                "--generate-drm-mode" => {
                    cfg.generate_drm_mode = val.and_then(GamescopeDrmMode::from_cli);
                    i += value_step;
                }
                _ => i += 1,
            }
        }
        cfg
    }
}

/// Effective, resolved Gamescope state after merging `global.json` and `games/<id>.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedGamescope {
    pub scope: ProfileScope,
    pub config: GsaGamescopeConfig,
}

impl ResolvedGamescope {
    pub fn to_argv(&self) -> Vec<String> {
        self.config.to_argv()
    }

    pub fn display_command(&self) -> String {
        self.config.display_command()
    }

    /// Synthesize a `GamescopeInvocation` for read-only collection & advisor rules.
    pub fn to_invocation(&self, wrapper_index: usize) -> GamescopeInvocation {
        let mut limits = Vec::new();
        if let Some(r) = self.config.refresh_rate.filter(|&v| v > 0) {
            limits.push(GamescopeLimit {
                kind: GamescopeLimitKind::Foreground,
                value: r,
            });
        }
        if let Some(o) = self.config.unfocused_refresh_rate.filter(|&v| v > 0) {
            limits.push(GamescopeLimit {
                kind: GamescopeLimitKind::Background,
                value: o,
            });
        }
        if let Some(f) = self.config.framerate_limit.filter(|&v| v > 0) {
            limits.push(GamescopeLimit {
                kind: GamescopeLimitKind::RefreshDivisor,
                value: f,
            });
        }
        // Build flags excluding limits and --mangoapp (which are stored separately in GamescopeInvocation).
        let mut flags = Vec::new();
        let argv = self.config.to_argv();
        let mut i = 0;
        while i < argv.len() {
            match argv[i].as_str() {
                "-r" | "-o" | "--framerate-limit" => i += 2,
                "--mangoapp" => i += 1,
                _ => {
                    flags.push(argv[i].clone());
                    i += 1;
                }
            }
        }
        GamescopeInvocation {
            wrapper_index,
            source: match self.scope {
                ProfileScope::Global => "gsa.global".into(),
                ProfileScope::PerGame => "gsa.game".into(),
            },
            limits,
            mangoapp_requested: self.config.mangoapp == Some(true),
            flags,
        }
    }
}

pub fn is_valid_decimal(value: &str) -> bool {
    if value.is_empty() || value.len() > 8 {
        return false;
    }
    let mut parts = value.split('.');
    let Some(whole) = parts.next() else {
        return false;
    };
    if whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    match parts.next() {
        None => true,
        Some(frac) => {
            parts.next().is_none() && !frac.is_empty() && frac.bytes().all(|b| b.is_ascii_digit())
        }
    }
}

pub fn is_valid_pci_device_id(value: &str) -> bool {
    let Some((vendor, device)) = value.split_once(':') else {
        return false;
    };
    vendor.len() == 4
        && device.len() == 4
        && vendor.bytes().all(|b| b.is_ascii_hexdigit())
        && device.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launch_profile::{GsaLaunchProfile, resolve};

    #[test]
    fn gamescope_global_defaults_cascade_override_and_clear_per_game() {
        let mut global = GsaLaunchProfile::new_empty();
        global.gamescope = Some(GsaGamescopeConfig {
            enabled: None, // Off globally, baseline defaults ready for per-game opt-in
            output_width: Some(3840),
            output_height: Some(2160),
            window_mode: Some(GamescopeWindowMode::Fullscreen),
            adaptive_sync: Some(true),
            force_grab_cursor: Some(true),
            cursor_scale_height: Some(1080),
            ..Default::default()
        });

        // Without per-game opt-in, Gamescope stays off.
        let eff_global_only = resolve(Some(&global), None);
        assert!(eff_global_only.gamescope.is_none());

        // Dawn of War IV turns Gamescope ON, adds nested 1440p + FSR sharpness 2,
        // and inherits 4K output, fullscreen, VRR, force grab cursor, cursor scale height.
        let mut dow4 = GsaLaunchProfile::new_empty();
        dow4.gamescope = Some(GsaGamescopeConfig {
            enabled: Some(true),
            nested_width: Some(2560),
            nested_height: Some(1440),
            upscaler_filter: Some(GamescopeFilter::Fsr),
            sharpness: Some(2),
            ..Default::default()
        });
        let eff_dow4 = resolve(Some(&global), Some(&dow4));
        let gs = eff_dow4.gamescope.expect("Gamescope enabled for DoW4");
        assert_eq!(gs.scope, ProfileScope::PerGame);
        assert_eq!(
            gs.to_argv(),
            vec![
                "-f",
                "-W",
                "3840",
                "-H",
                "2160",
                "-w",
                "2560",
                "-h",
                "1440",
                "-F",
                "fsr",
                "--sharpness",
                "2",
                "--cursor-scale-height",
                "1080",
                "--adaptive-sync",
                "--force-grab-cursor",
            ]
        );

        // Another game turns Gamescope ON but explicitly clears cursor settings inherited from Global.
        let mut other = GsaLaunchProfile::new_empty();
        other.gamescope = Some(GsaGamescopeConfig {
            enabled: Some(true),
            force_grab_cursor: Some(false),
            cursor_scale_height: Some(0),
            ..Default::default()
        });
        let eff_other = resolve(Some(&global), Some(&other));
        let gs_other = eff_other.gamescope.expect("Gamescope enabled for other");
        let argv = gs_other.to_argv();
        assert!(!argv.contains(&"--force-grab-cursor".to_owned()));
        assert!(!argv.contains(&"--cursor-scale-height".to_owned()));
        assert!(argv.contains(&"--adaptive-sync".to_owned()));

        // Round-trip via GamescopeInvocation matches losslessly.
        let inv = gs.to_invocation(0);
        assert_eq!(inv.source, "gsa.game");
        let reimported = GsaGamescopeConfig::from_invocation(&inv);
        assert_eq!(reimported.output_width, Some(3840));
        assert_eq!(reimported.nested_width, Some(2560));
        assert_eq!(reimported.upscaler_filter, Some(GamescopeFilter::Fsr));
        assert_eq!(reimported.sharpness, Some(2));
        assert_eq!(reimported.cursor_scale_height, Some(1080));
        assert_eq!(reimported.force_grab_cursor, Some(true));
    }

    #[test]
    fn gamescope_validation_rejects_out_of_bounds_values() {
        let bad_sharp = GsaGamescopeConfig {
            sharpness: Some(25),
            ..Default::default()
        };
        assert!(bad_sharp.validate().is_err());

        let bad_pci = GsaGamescopeConfig {
            prefer_vk_device: Some("not-hex".into()),
            ..Default::default()
        };
        assert!(bad_pci.validate().is_err());

        let bad_dec = GsaGamescopeConfig {
            mouse_sensitivity: Some("1.2.3".into()),
            ..Default::default()
        };
        assert!(bad_dec.validate().is_err());
    }

    #[test]
    fn from_invocation_parses_equals_flag_syntax() {
        let inv = GamescopeInvocation {
            wrapper_index: 0,
            source: "steam.launch_options".into(),
            limits: Vec::new(),
            mangoapp_requested: false,
            flags: vec![
                "--fullscreen".into(),
                "--output-width=3840".into(),
                "--output-height=2160".into(),
                "--nested-width=2560".into(),
                "--nested-height=1440".into(),
                "--filter=fsr".into(),
                "--scaler=integer".into(),
                "--fsr-sharpness=4".into(),
                "--prefer-vk-device=1002:744c".into(),
                "--backend=wayland".into(),
                "--framerate-limit=120".into(),
            ],
        };
        let cfg = GsaGamescopeConfig::from_invocation(&inv);
        assert_eq!(cfg.window_mode, Some(GamescopeWindowMode::Fullscreen));
        assert_eq!(cfg.output_width, Some(3840));
        assert_eq!(cfg.output_height, Some(2160));
        assert_eq!(cfg.nested_width, Some(2560));
        assert_eq!(cfg.nested_height, Some(1440));
        assert_eq!(cfg.upscaler_filter, Some(GamescopeFilter::Fsr));
        assert_eq!(cfg.scaler, Some(GamescopeScaler::Integer));
        assert_eq!(cfg.sharpness, Some(4));
        assert_eq!(cfg.prefer_vk_device.as_deref(), Some("1002:744c"));
        assert_eq!(cfg.backend, Some(GamescopeBackend::Wayland));
        assert_eq!(cfg.framerate_limit, Some(120));
    }

    #[test]
    fn gamescope_sharpness_emitted_only_for_fsr_or_nis() {
        for filter in [
            None,
            Some(GamescopeFilter::Off),
            Some(GamescopeFilter::Linear),
            Some(GamescopeFilter::Nearest),
            Some(GamescopeFilter::Pixel),
            Some(GamescopeFilter::Sgsr),
        ] {
            let cfg = GsaGamescopeConfig {
                upscaler_filter: filter,
                sharpness: Some(2),
                ..Default::default()
            };
            let argv = cfg.to_argv();
            assert!(
                !argv
                    .iter()
                    .any(|a| a == "--sharpness" || a == "--fsr-sharpness"),
                "filter {filter:?} should not emit --sharpness: {argv:?}"
            );
        }
        for filter in [GamescopeFilter::Fsr, GamescopeFilter::Nis] {
            let cfg = GsaGamescopeConfig {
                upscaler_filter: Some(filter),
                sharpness: Some(2),
                ..Default::default()
            };
            let argv = cfg.to_argv();
            assert!(
                argv.windows(2)
                    .any(|w| w[0] == "--sharpness" && w[1] == "2"),
                "filter {filter:?} should emit --sharpness 2: {argv:?}"
            );
        }

        // Verify -O / --prefer-output round-trip and validation.
        let cfg = GsaGamescopeConfig {
            enabled: Some(true),
            prefer_output: Some("DP-1,HDMI-A-1".into()),
            ..Default::default()
        };
        assert!(cfg.validate().is_ok());
        assert_eq!(cfg.to_argv(), vec!["-O", "DP-1,HDMI-A-1"]);
        let inv = GamescopeInvocation {
            wrapper_index: 0,
            source: "steam.launch_options".into(),
            limits: Vec::new(),
            mangoapp_requested: false,
            flags: vec!["--prefer-output=DP-2".into(), "--sharpness=5".into()],
        };
        let parsed = GsaGamescopeConfig::from_invocation(&inv);
        assert_eq!(parsed.prefer_output.as_deref(), Some("DP-2"));
        assert_eq!(parsed.sharpness, Some(5));

        let bad_out = GsaGamescopeConfig {
            prefer_output: Some("DP-1;rm -rf".into()),
            ..Default::default()
        };
        assert!(bad_out.validate().is_err());
    }

    #[test]
    fn apply_gamescope_advice_fix_handles_per_game_and_global_inheritance() {
        let global = GsaGamescopeConfig {
            enabled: Some(true),
            output_width: Some(3840),
            output_height: Some(2160),
            nested_width: Some(2560),
            nested_height: Some(1440),
            upscaler_filter: Some(GamescopeFilter::Fsr),
            sharpness: Some(4),
            adaptive_sync: Some(true),
            ..Default::default()
        };

        // 1. Inherited from Global: materializes per-game override matching output res and Off filter.
        let pg_fix = apply_gamescope_advice_fix(
            Some(&global),
            None,
            GamescopeAdviceFix::DisableDoubleUpscaling,
        )
        .expect("should produce per-game override");
        assert_eq!(pg_fix.nested_width, Some(3840));
        assert_eq!(pg_fix.nested_height, Some(2160));
        assert_eq!(pg_fix.upscaler_filter, Some(GamescopeFilter::Off));
        let eff = global.merge_with(&pg_fix);
        assert_eq!(eff.nested_width, Some(3840));
        assert_eq!(eff.nested_height, Some(2160));
        assert_eq!(eff.upscaler_filter, Some(GamescopeFilter::Off));
        assert!(!eff.to_argv().iter().any(|a| a == "-F"));

        // Calling again on already-fixed config is a no-op.
        assert!(
            apply_gamescope_advice_fix(
                Some(&global),
                Some(&pg_fix),
                GamescopeAdviceFix::DisableDoubleUpscaling,
            )
            .is_none()
        );

        // 2. Per-game only: clears nested res and filter cleanly.
        let pg_only = apply_gamescope_advice_fix(
            None,
            Some(&global),
            GamescopeAdviceFix::DisableDoubleUpscaling,
        )
        .expect("should update per-game config");
        assert_eq!(pg_only.nested_width, None);
        assert_eq!(pg_only.nested_height, None);
        assert_eq!(pg_only.upscaler_filter, None);
        assert_eq!(pg_only.sharpness, None);
        assert_eq!(pg_only.output_width, Some(3840));

        // 3. DisableAdaptiveSync overrides Global true with Some(false) and clears per-game-only.
        let vrr_global = apply_gamescope_advice_fix(
            Some(&global),
            None,
            GamescopeAdviceFix::DisableAdaptiveSync,
        )
        .expect("should override global adaptive_sync");
        assert_eq!(vrr_global.adaptive_sync, Some(false));
        assert_eq!(global.merge_with(&vrr_global).adaptive_sync, Some(false));

        let vrr_pg = apply_gamescope_advice_fix(
            None,
            Some(&global),
            GamescopeAdviceFix::DisableAdaptiveSync,
        )
        .expect("should clear per-game adaptive_sync");
        assert_eq!(vrr_pg.adaptive_sync, None);

        // 4. DisableUpscalerFilter overrides Global FSR with Off.
        let filter_fix = apply_gamescope_advice_fix(
            Some(&global),
            None,
            GamescopeAdviceFix::DisableUpscalerFilter,
        )
        .expect("should override global filter");
        assert_eq!(filter_fix.upscaler_filter, Some(GamescopeFilter::Off));
        assert_eq!(filter_fix.nested_width, None);
    }
}

/// Deterministic Gamescope profile mutation suggested by an advice rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GamescopeAdviceFix {
    /// Match nested game resolution to output (or clear nested) and disable spatial `-F` filter.
    DisableDoubleUpscaling,
    /// Disable a non-default `-F` upscaler filter (and clear sharpness).
    DisableUpscalerFilter,
    /// Disable `--adaptive-sync` (VRR).
    DisableAdaptiveSync,
}

/// Compute the updated per-game `GsaGamescopeConfig` needed to apply `fix`,
/// respecting field-level Global Gamescope inheritance (`merge_with`).
/// Returns `None` when the effective Gamescope configuration already satisfies `fix`.
pub fn apply_gamescope_advice_fix(
    global_cfg: Option<&GsaGamescopeConfig>,
    game_cfg: Option<&GsaGamescopeConfig>,
    fix: GamescopeAdviceFix,
) -> Option<GsaGamescopeConfig> {
    let eff = match (global_cfg, game_cfg) {
        (Some(g), Some(pg)) => g.merge_with(pg),
        (Some(g), None) => g.clone(),
        (None, Some(pg)) => pg.clone(),
        (None, None) => return None,
    };
    let mut next = game_cfg.cloned().unwrap_or_default();

    let global_has_nested =
        global_cfg.is_some_and(|g| g.nested_width.is_some() || g.nested_height.is_some());
    let global_has_filter = global_cfg
        .is_some_and(|g| matches!(g.upscaler_filter, Some(f) if f != GamescopeFilter::Off));
    let global_has_vrr = global_cfg.is_some_and(|g| g.adaptive_sync == Some(true));

    match fix {
        GamescopeAdviceFix::DisableDoubleUpscaling => {
            let downscaled = match (
                eff.nested_width,
                eff.nested_height,
                eff.output_width,
                eff.output_height,
            ) {
                (Some(nw), Some(nh), Some(ow), Some(oh))
                    if nw > 0 && nh > 0 && ow > 0 && oh > 0 =>
                {
                    nw < ow || nh < oh
                }
                _ => false,
            };
            if downscaled {
                if global_has_nested {
                    next.nested_width = eff.output_width;
                    next.nested_height = eff.output_height;
                } else {
                    next.nested_width = None;
                    next.nested_height = None;
                }
            }
            if matches!(
                eff.upscaler_filter,
                Some(GamescopeFilter::Fsr | GamescopeFilter::Nis | GamescopeFilter::Sgsr)
            ) {
                next.upscaler_filter = if global_has_filter {
                    Some(GamescopeFilter::Off)
                } else {
                    None
                };
                next.sharpness = None;
            }
        }
        GamescopeAdviceFix::DisableUpscalerFilter => {
            if matches!(
                eff.upscaler_filter,
                Some(f) if f != GamescopeFilter::Off && f != GamescopeFilter::Linear
            ) {
                next.upscaler_filter = if global_has_filter {
                    Some(GamescopeFilter::Off)
                } else {
                    None
                };
                next.sharpness = None;
            }
        }
        GamescopeAdviceFix::DisableAdaptiveSync => {
            if eff.adaptive_sync == Some(true) {
                next.adaptive_sync = if global_has_vrr { Some(false) } else { None };
            }
        }
    }

    if Some(&next) == game_cfg || (game_cfg.is_none() && next.is_empty()) {
        return None;
    }
    Some(next)
}
