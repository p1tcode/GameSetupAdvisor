//! Shared, allowlisted cascading launch profiles (`global.json` -> `games/<key>.json`)
//! used by `gsa-run`, read-only collection, workspace apply plans, and the desktop UI.
use crate::{
    env_registry,
    gamescope_profile::{GsaGamescopeConfig, ResolvedGamescope},
};
use gsa_storage::{
    TOOL_ID, atomic, dir_entry_kind,
    exec::{is_safe_command_path, is_safe_executable},
    open_user_dir_pinned, physical_syntax,
};
use rustix::{
    fd::OwnedFd,
    fs::{
        Access, AtFlags, Dir, FileType, FlockOperation, Mode, OFlags, access, flock, fstat, openat,
        statat, unlinkat,
    },
    io::Errno,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    fs::File,
    io::Read,
    path::{Component, Path, PathBuf},
};

pub const SCHEMA_VERSION: u32 = 1;
pub const INDEX_SCHEMA_VERSION: u32 = 1;
pub const RECEIPT_SCHEMA_VERSION: u32 = 1;
pub const FLATPAK_APP_ID: &str = "io.github.p1tcode.GameSetupAdvisor";
pub const MAX_PROFILE_BYTES: u64 = 64 * 1024;
pub const MAX_INDEX_BYTES: u64 = 256 * 1024;
pub const MAX_RECEIPT_BYTES: u64 = 128 * 1024;
pub const MAX_ENV_ENTRIES: usize = 64;
const MAX_RECEIPT_ENV_ENTRIES: usize = MAX_ENV_ENTRIES * 2;
const MAX_UNSET_ENTRIES: usize = 64;
const MAX_RECEIPT_UNSET_ENTRIES: usize = MAX_UNSET_ENTRIES * 2;
const MAX_VALUE_BYTES: usize = 512;
const MAX_INDEX_ENTRIES: usize = 2048;

fn default_true() -> bool {
    true
}

fn is_false(v: &bool) -> bool {
    !*v
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GsaWrapper {
    GamePerformance,
    Gamemode,
}

impl GsaWrapper {
    pub const fn binary_name(self) -> &'static str {
        match self {
            Self::GamePerformance => "game-performance",
            Self::Gamemode => "gamemoderun",
        }
    }

    pub const fn host_path(self) -> &'static str {
        match self {
            Self::GamePerformance => "/usr/bin/game-performance",
            Self::Gamemode => "/usr/bin/gamemoderun",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "game-performance" => Some(Self::GamePerformance),
            "gamemoderun" => Some(Self::Gamemode),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProfileScope {
    Global,
    PerGame,
}

impl ProfileScope {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Global => "All games (global)",
            Self::PerGame => "This game only",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Global => "Global",
            Self::PerGame => "This game",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GsaLaunchProfile {
    pub schema_version: u32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub show_launch_splash: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// Tier 2 opt-in custom environment overrides (e.g. `WINEDLLOVERRIDES` or custom engine vars).
    /// Hard-denies dangerous dynamic-linker, PATH, and shell-injection variables; emits explicit warnings.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub custom_env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub unset: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wrappers: Vec<GsaWrapper>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub disable_wrappers: BTreeSet<GsaWrapper>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gamescope: Option<GsaGamescopeConfig>,
}

impl Default for GsaLaunchProfile {
    fn default() -> Self {
        Self::new_empty()
    }
}

impl GsaLaunchProfile {
    pub fn new_empty() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            enabled: true,
            show_launch_splash: false,
            env: BTreeMap::new(),
            custom_env: BTreeMap::new(),
            unset: BTreeSet::new(),
            wrappers: Vec::new(),
            disable_wrappers: BTreeSet::new(),
            gamescope: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.env.is_empty()
            && self.custom_env.is_empty()
            && self.unset.is_empty()
            && self.wrappers.is_empty()
            && self.disable_wrappers.is_empty()
            && self
                .gamescope
                .as_ref()
                .is_none_or(GsaGamescopeConfig::is_empty)
    }

    /// Set a Tier 2 opt-in `custom_env` entry after hard-deny and value validation.
    pub fn set_custom_env(
        &mut self,
        key: impl Into<String>,
        value: impl Into<String>,
    ) -> Result<(), String> {
        let key = key.into();
        let value = value.into();
        validate_custom_env_entry(&key, &value)?;
        self.env.remove(&key);
        self.unset.remove(&key);
        self.custom_env.insert(key, value);
        Ok(())
    }

    /// Remove a Tier 2 opt-in `custom_env` entry from this profile.
    pub fn remove_custom_env(&mut self, key: &str) -> bool {
        self.custom_env.remove(key).is_some()
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(format!(
                "Unsupported GSA launch profile schema_version {} (expected {SCHEMA_VERSION}).",
                self.schema_version
            ));
        }
        if self.env.len().saturating_add(self.custom_env.len()) > MAX_ENV_ENTRIES {
            return Err(format!(
                "GSA launch profile exceeds maximum of {MAX_ENV_ENTRIES} environment entries."
            ));
        }
        if self.unset.len() > MAX_UNSET_ENTRIES {
            return Err(format!(
                "GSA launch profile exceeds maximum of {MAX_UNSET_ENTRIES} unset entries."
            ));
        }
        if self.wrappers.len() > 8 {
            return Err("GSA launch profile exceeds maximum wrapper count.".into());
        }
        for (key, value) in &self.env {
            if !is_allowed_env_key(key) {
                return Err(format!(
                    "Disallowed environment variable in GSA launch profile: {key}"
                ));
            }
            validate_env_value(key, value)?;
        }
        for (key, value) in &self.custom_env {
            validate_custom_env_entry(key, value)?;
        }
        for key in &self.unset {
            if !is_allowed_env_key(key) && !is_allowed_custom_env_key(key) {
                return Err(format!(
                    "Disallowed unset variable in GSA launch profile: {key}"
                ));
            }
        }
        for key in self.env.keys() {
            if self.custom_env.contains_key(key) {
                return Err(format!(
                    "Environment variable '{key}' cannot appear in both env and custom_env."
                ));
            }
            if self.unset.contains(key) {
                return Err(format!(
                    "Environment variable '{key}' cannot appear in both env and unset."
                ));
            }
        }
        for key in self.custom_env.keys() {
            if self.unset.contains(key) {
                return Err(format!(
                    "Environment variable '{key}' cannot appear in both custom_env and unset."
                ));
            }
        }
        let mut seen_wrappers = BTreeSet::new();
        for w in &self.wrappers {
            if !seen_wrappers.insert(*w) {
                return Err(format!(
                    "Duplicate wrapper in GSA launch profile: {}",
                    w.binary_name()
                ));
            }
        }
        if let Some(gs) = &self.gamescope {
            gs.validate()?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolvedEnvEntry {
    pub value: String,
    pub scope: ProfileScope,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolvedWrapper {
    pub wrapper: GsaWrapper,
    pub scope: ProfileScope,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EffectiveGsaProfile {
    pub env: BTreeMap<String, ResolvedEnvEntry>,
    pub custom_env: BTreeMap<String, ResolvedEnvEntry>,
    pub custom_env_warnings: Vec<String>,
    pub unset: BTreeSet<String>,
    pub wrappers: Vec<ResolvedWrapper>,
    pub disable_wrappers: BTreeSet<GsaWrapper>,
    pub gamescope: Option<ResolvedGamescope>,
    pub show_launch_splash: bool,
}

/// Strictly local, never-exported record written by `gsa-run` on game launch so the
/// desktop UI and optional launch splash can display the exact applied overrides.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GsaLaunchReceipt {
    pub schema_version: u32,
    pub timestamp_ms: u64,
    pub mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_id: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, ResolvedEnvEntry>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub custom_env: BTreeMap<String, ResolvedEnvEntry>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub unset: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wrappers: Vec<ResolvedWrapper>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped_wrappers: Vec<GsaWrapper>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gamescope_args: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gamescope_scope: Option<ProfileScope>,
}

impl GsaLaunchReceipt {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != RECEIPT_SCHEMA_VERSION {
            return Err(format!(
                "Unsupported GSA launch receipt schema_version {}.",
                self.schema_version
            ));
        }
        if self.mode.is_empty()
            || self.mode.len() > 160
            || self.mode.chars().any(|c| c.is_control())
        {
            return Err("Invalid mode in GSA launch receipt.".into());
        }
        if let Some(id) = &self.profile_id {
            validate_profile_id(id)?;
        }
        if self.env.len().saturating_add(self.custom_env.len()) > MAX_RECEIPT_ENV_ENTRIES
            || self.unset.len() > MAX_RECEIPT_UNSET_ENTRIES
        {
            return Err("GSA launch receipt exceeds entry bounds.".into());
        }
        if self.wrappers.len() > 8 || self.skipped_wrappers.len() > 8 {
            return Err("GSA launch receipt exceeds wrapper bounds.".into());
        }
        if self.gamescope_args.len() > 96
            || self
                .gamescope_args
                .iter()
                .any(|a| a.len() > 64 || a.chars().any(|c| c.is_control()))
        {
            return Err("Invalid Gamescope args in GSA launch receipt.".into());
        }
        for (k, entry) in &self.env {
            if !is_allowed_env_key(k) {
                return Err(format!("Disallowed env key in receipt: {k}"));
            }
            validate_env_value(k, &entry.value)?;
        }
        for (k, entry) in &self.custom_env {
            validate_custom_env_entry(k, &entry.value)?;
        }
        for k in &self.unset {
            if !is_allowed_env_key(k) && !is_allowed_custom_env_key(k) {
                return Err(format!("Disallowed unset key in receipt: {k}"));
            }
        }
        Ok(())
    }

    pub fn total_overrides(&self) -> usize {
        self.env.len()
            + self.custom_env.len()
            + self.unset.len()
            + self.wrappers.len()
            + usize::from(self.gamescope_scope.is_some())
    }
}

/// Validate a receipt lookup key: either `"global"` or a valid single-component game profile ID.
pub fn validate_receipt_key(key: &str) -> Result<(), String> {
    if key == "global" {
        return Ok(());
    }
    validate_profile_id(key)
}

/// Format a human-readable relative age (`just now`, `4m ago`, `2h ago`, `3d ago`).
pub fn format_relative_age(timestamp_ms: u64, now_ms: u64) -> String {
    let elapsed_secs = now_ms.saturating_sub(timestamp_ms) / 1000;
    if elapsed_secs < 60 {
        "just now".into()
    } else if elapsed_secs < 3600 {
        format!("{}m ago", elapsed_secs / 60)
    } else if elapsed_secs < 86_400 {
        format!("{}h ago", elapsed_secs / 3600)
    } else {
        format!("{}d ago", elapsed_secs / 86_400)
    }
}

/// Closed allowlist of environment variables GSA launch profiles are permitted to set or unset.
/// Explicitly excludes dynamic-loader, PATH, shell, private-path, and arbitrary DLL override keys.
pub fn is_allowed_env_key(key: &str) -> bool {
    if key.is_empty()
        || key.len() > 128
        || key.as_bytes()[0].is_ascii_digit()
        || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return false;
    }
    if matches!(
        key,
        "WINEDLLOVERRIDES"
            | "VKD3D_FILTER_DEVICE_NAME"
            | "LD_PRELOAD"
            | "LD_LIBRARY_PATH"
            | "PATH"
            | "WINEPREFIX"
            | "PROTONPATH"
    ) {
        return false;
    }
    env_registry::find_var(key).is_some_and(|entry| {
        !entry.private_path
            && (entry.tier == env_registry::EnvTier::Tier1 || entry.key == "DXVK_FRAME_RATE")
    })
}

/// Hard-denied environment variables that must NEVER be set even in Tier 2 `custom_env`
/// (dynamic loader injection, shell startup/IFS/PATH hijacking, interpreter hooks,
/// plugin/driver search paths, and runtime roots).
pub fn is_hard_denied_env_key(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    if upper.starts_with("LD_")
        || upper.starts_with("BASH_FUNC_")
        || upper.starts_with("PYTHON")
        || upper.starts_with("GST_PLUGIN_")
        || upper.starts_with("GST_REGISTRY")
        || upper.starts_with("__EGL_")
        || upper.starts_with("PRESSURE_VESSEL_")
        || upper.starts_with("BWRAP_")
        || upper.ends_with("_PLUGIN_PATH")
        || upper.ends_with("_DRIVERS_PATH")
        || upper.ends_with("_MODULE_DIR")
    {
        return true;
    }
    matches!(
        upper.as_str(),
        "LD_PRELOAD"
            | "LD_LIBRARY_PATH"
            | "LD_AUDIT"
            | "PATH"
            | "IFS"
            | "BASH_ENV"
            | "ENV"
            | "CDPATH"
            | "GLOBIGNORE"
            | "SHELLOPTS"
            | "BASHOPTS"
            | "PROMPT_COMMAND"
            | "PS1"
            | "PS2"
            | "PS4"
            | "ZDOTDIR"
            | "FPATH"
            | "SHELL"
            | "HOME"
            | "USER"
            | "LOGNAME"
            | "TMPDIR"
            | "GCONV_PATH"
            | "GETCONF_DIR"
            | "HOSTALIASES"
            | "LOCALDOMAIN"
            | "LOCPATH"
            | "NLSPATH"
            | "RESOLV_HOST_CONF"
            | "RES_OPTIONS"
            | "MALLOC_CHECK_"
            | "PYTHONPATH"
            | "PYTHONHOME"
            | "PYTHONSTARTUP"
            | "PYTHONUSERBASE"
            | "PERL5LIB"
            | "PERLLIB"
            | "PERL5OPT"
            | "RUBYLIB"
            | "RUBYOPT"
            | "NODE_OPTIONS"
            | "NODE_PATH"
            | "JAVA_TOOL_OPTIONS"
            | "_JAVA_OPTIONS"
            | "GTK_MODULES"
            | "GTK_PATH"
            | "GTK3_MODULES"
            | "GIO_EXTRA_MODULES"
            | "GIO_MODULE_DIR"
            | "SPA_PLUGIN_DIR"
            | "GDK_PIXBUF_MODULE_FILE"
            | "QT_PLUGIN_PATH"
            | "QT_QPA_PLATFORM_PLUGIN_PATH"
            | "XDG_CONFIG_HOME"
            | "XDG_DATA_HOME"
            | "XDG_STATE_HOME"
            | "XDG_RUNTIME_DIR"
            | "XDG_DATA_DIRS"
            | "XDG_CONFIG_DIRS"
            | "WINEPREFIX"
            | "WINEDLLPATH"
            | "WINELOADER"
            | "WINESERVER"
            | "PROTONPATH"
            | "STEAM_COMPAT_DATA_PATH"
            | "STEAM_COMPAT_CLIENT_INSTALL_PATH"
            | "STEAM_COMPAT_MOUNTS"
            | "STEAM_COMPAT_TOOL_PATHS"
            | "FLATPAK_ID"
            | "VK_LAYER_PATH"
            | "VK_ADD_LAYER_PATH"
            | "VK_IMPLICIT_LAYER_PATH"
            | "VK_DRIVER_FILES"
            | "VK_ICD_FILENAMES"
            | "VK_ADD_DRIVER_FILES"
            | "LIBGL_DRIVERS_PATH"
            | "EGL_DRIVERS_PATH"
            | "LIBVA_DRIVERS_PATH"
            | "VDPAU_DRIVER_PATH"
            | "GBM_BACKENDS_PATH"
            | "MANGOHUD_CONFIGFILE"
            | "SDL_DYNAMIC_API"
            | "PROTON_REMOTE_DEBUG_CMD"
            | "VKBASALT_CONFIG_FILE"
            | "GSA_CONFIG_DIR"
            | "GSA_DISABLE"
    )
}

/// Tier 2 opt-in `custom_env` identifier check: valid POSIX env var name and not hard-denied.
pub fn is_allowed_custom_env_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 128
        && !key.as_bytes()[0].is_ascii_digit()
        && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !is_hard_denied_env_key(key)
}

/// Validate `WINEDLLOVERRIDES` entries (`dll=mode;...`, modes from `n,b` / `native` / `builtin` / `disabled`).
pub fn validate_winedlloverrides(value: &str) -> Result<(), String> {
    if value.is_empty() || value.len() > MAX_VALUE_BYTES {
        return Err("WINEDLLOVERRIDES must be 1..=512 bytes.".into());
    }
    if value.chars().any(|ch| ch.is_control() || ch == '\0') {
        return Err("WINEDLLOVERRIDES contains control characters.".into());
    }
    let mut entries = 0usize;
    for part in value.split(';').filter(|s| !s.is_empty()) {
        entries += 1;
        if entries > 32 {
            return Err("WINEDLLOVERRIDES exceeds maximum of 32 override entries.".into());
        }
        let Some((dlls, modes)) = part.split_once('=') else {
            return Err(format!(
                "Invalid WINEDLLOVERRIDES entry '{part}': expected dll=mode."
            ));
        };
        if dlls.is_empty()
            || !dlls.split(',').all(|d| {
                !d.is_empty()
                    && d.len() <= 64
                    && d.bytes().all(|b| {
                        b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'*')
                    })
            })
        {
            return Err(format!("Invalid DLL name in WINEDLLOVERRIDES: '{dlls}'."));
        }
        let valid_modes = modes.is_empty()
            || modes
                .split(',')
                .all(|m| matches!(m, "n" | "b" | "d" | "native" | "builtin" | "disabled" | ""));
        if !valid_modes {
            return Err(format!(
                "Invalid mode '{modes}' in WINEDLLOVERRIDES (expected native/builtin/disabled/n/b)."
            ));
        }
    }
    if entries == 0 {
        return Err("WINEDLLOVERRIDES must contain at least one override.".into());
    }
    Ok(())
}

/// Validate a Tier 2 `custom_env` entry (hard-denying dangerous loader/shell vars and validating `WINEDLLOVERRIDES`).
pub fn validate_custom_env_entry(key: &str, value: &str) -> Result<(), String> {
    if !is_allowed_custom_env_key(key) {
        return Err(format!(
            "Refusing hard-denied or invalid environment variable in custom_env: {key}"
        ));
    }
    validate_env_value(key, value)?;
    if key == "WINEDLLOVERRIDES" {
        validate_winedlloverrides(value)?;
    }
    Ok(())
}

pub(crate) fn validate_env_value_basics(key: &str, value: &str) -> Result<(), String> {
    if value.len() > MAX_VALUE_BYTES || value.chars().any(|ch| ch.is_control() || ch == '\0') {
        return Err(format!(
            "Invalid value for environment variable {key} in GSA launch profile."
        ));
    }
    Ok(())
}

/// Validate and canonicalize an environment variable value (e.g. expanding `WINE_CPU_TOPOLOGY`
/// ranges, normalizing `DXVK_CONFIG` separators, and trimming/normalizing catalog literals).
pub fn normalize_env_value(key: &str, value: &str) -> Result<String, String> {
    validate_env_value_basics(key, value)?;
    match key {
        "MANGOHUD_CONFIG" => crate::env_registry::validate_mangohud_config(value),
        "DXVK_CONFIG" => crate::env_registry::validate_dxvk_config(value),
        "WINE_CPU_TOPOLOGY" => crate::env_registry::validate_wine_cpu_topology(value),
        "DXVK_FRAME_RATE" => {
            let trimmed = value.trim();
            let parsed = trimmed
                .parse::<i64>()
                .map_err(|_| "DXVK_FRAME_RATE must be a whole number (0..1000).".to_owned())?;
            if !(0..=1000).contains(&parsed) {
                return Err("DXVK_FRAME_RATE must be between 0 and 1000.".into());
            }
            Ok(parsed.to_string())
        }
        _ => {
            if let Some(spec) = crate::tweak_catalog::find_spec(key)
                && matches!(spec.target, crate::tweak_catalog::TweakTarget::Env(_))
            {
                return crate::tweak_catalog::validate_control_value(spec, value);
            }
            Ok(value.to_owned())
        }
    }
}

pub fn validate_env_value(key: &str, value: &str) -> Result<(), String> {
    normalize_env_value(key, value).map(|_| ())
}

/// Validate a safe single-component game profile ID (matching GSA's `game.key` format).
pub fn validate_profile_id(id: &str) -> Result<(), String> {
    if id.is_empty()
        || id.len() > 128
        || id.eq_ignore_ascii_case("global")
        || id.starts_with('.')
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err("Invalid GSA game profile ID.".into());
    }
    Ok(())
}

/// Parse and strictly validate profile JSON bytes. Fails closed on any schema, size, or allowlist violation.
pub fn parse_profile_bytes(bytes: &[u8]) -> Result<GsaLaunchProfile, String> {
    if bytes.len() as u64 > MAX_PROFILE_BYTES {
        return Err(format!(
            "GSA launch profile exceeds {MAX_PROFILE_BYTES}-byte safety limit."
        ));
    }
    let profile: GsaLaunchProfile = serde_json::from_slice(bytes)
        .map_err(|err| format!("Malformed GSA launch profile JSON: {err}"))?;
    profile.validate()?;
    Ok(profile)
}

const KNOWN_PROFILE_FIELDS: &[&str] = &[
    "schema_version",
    "enabled",
    "show_launch_splash",
    "env",
    "custom_env",
    "unset",
    "wrappers",
    "disable_wrappers",
    "gamescope",
];

const KNOWN_GAMESCOPE_FIELDS: &[&str] = &[
    "enabled",
    "output_width",
    "output_height",
    "nested_width",
    "nested_height",
    "window_mode",
    "refresh_rate",
    "upscaler_filter",
    "sharpness",
    "hdr_enabled",
    "adaptive_sync",
    "mangoapp",
    "scaler",
    "max_scale",
    "force_orientation",
    "force_windows_fullscreen",
    "display_index",
    "prefer_vk_device",
    "prefer_output",
    "generate_drm_mode",
    "unfocused_refresh_rate",
    "framerate_limit",
    "immediate_flips",
    "rt_scheduling",
    "hdr_itm_enabled",
    "hdr_sdr_content_nits",
    "hdr_itm_sdr_nits",
    "hdr_itm_target_nits",
    "sdr_gamut_wideness",
    "hdr_debug_force_support",
    "hdr_debug_force_output",
    "disable_color_management",
    "force_grab_cursor",
    "cursor_scale_height",
    "grab_keyboard",
    "mouse_sensitivity",
    "hide_cursor_delay",
    "expose_wayland",
    "steam_integration",
    "backend",
    "xwayland_count",
    "force_composition",
    "disable_layers",
    "keep_alive",
];

const KNOWN_INDEX_FIELDS: &[&str] = &["schema_version", "entries"];
const KNOWN_LOOKUP_ENTRY_FIELDS: &[&str] = &[
    "launcher",
    "local_id",
    "install_dir",
    "executable",
    "prefix_dir",
];

fn retain_known_fields(
    obj: &mut serde_json::Map<String, serde_json::Value>,
    allowed: &[&str],
    context: &str,
    warnings: &mut Vec<String>,
) {
    let unknown: Vec<String> = obj
        .keys()
        .filter(|k| !allowed.contains(&k.as_str()))
        .cloned()
        .collect();
    for key in unknown {
        obj.remove(&key);
        warnings.push(format!("ignoring unknown {context} field '{key}'"));
    }
}

/// Parse profile JSON bytes while tolerating unknown additive fields (e.g. forward version skew),
/// still strictly enforcing `schema_version`, size limits, and the environment allowlist.
pub fn parse_profile_bytes_lenient(
    bytes: &[u8],
) -> Result<(GsaLaunchProfile, Vec<String>), String> {
    if bytes.len() as u64 > MAX_PROFILE_BYTES {
        return Err(format!(
            "GSA launch profile exceeds {MAX_PROFILE_BYTES}-byte safety limit."
        ));
    }
    if let Ok(profile) = parse_profile_bytes(bytes) {
        return Ok((profile, Vec::new()));
    }
    let mut val: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|err| format!("Malformed GSA launch profile JSON: {err}"))?;
    let Some(obj) = val.as_object_mut() else {
        return Err("GSA launch profile JSON root must be an object.".into());
    };
    let mut warnings = Vec::new();
    retain_known_fields(obj, KNOWN_PROFILE_FIELDS, "profile", &mut warnings);
    if let Some(serde_json::Value::Object(gs_obj)) = obj.get_mut("gamescope") {
        retain_known_fields(gs_obj, KNOWN_GAMESCOPE_FIELDS, "gamescope", &mut warnings);
    }
    // Strip newly hard-denied keys from Tier 2 `custom_env` / `unset` with warnings
    // so an upgrade that widens the deny list never drops an entire existing profile layer
    // (wrappers, gamescope, and valid env vars stay intact). Strict callers still fail closed.
    if let Some(serde_json::Value::Object(custom_obj)) = obj.get_mut("custom_env") {
        let denied: Vec<String> = custom_obj
            .keys()
            .filter(|k| is_hard_denied_env_key(k))
            .cloned()
            .collect();
        for key in denied {
            custom_obj.remove(&key);
            warnings.push(format!("ignoring denied custom_env key '{key}'"));
        }
    }
    if let Some(serde_json::Value::Array(unset_arr)) = obj.get_mut("unset") {
        unset_arr.retain(|v| {
            if let Some(k) = v.as_str()
                && is_hard_denied_env_key(k)
            {
                warnings.push(format!("ignoring denied unset key '{k}'"));
                return false;
            }
            true
        });
    }
    let profile: GsaLaunchProfile = serde_json::from_value(val)
        .map_err(|err| format!("Malformed GSA launch profile JSON: {err}"))?;
    profile.validate()?;
    Ok((profile, warnings))
}

/// Parse profile index JSON bytes while tolerating unknown additive fields.
pub fn parse_index_bytes_lenient(bytes: &[u8]) -> Result<(GsaProfileIndex, Vec<String>), String> {
    if bytes.len() as u64 > MAX_INDEX_BYTES {
        return Err(format!(
            "GSA profile index exceeds {MAX_INDEX_BYTES}-byte safety limit."
        ));
    }
    if let Ok(index) = serde_json::from_slice::<GsaProfileIndex>(bytes)
        && index.validate().is_ok()
    {
        return Ok((index, Vec::new()));
    }
    let mut val: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|err| format!("Malformed GSA profile index JSON: {err}"))?;
    let Some(obj) = val.as_object_mut() else {
        return Err("GSA profile index JSON root must be an object.".into());
    };
    let mut warnings = Vec::new();
    retain_known_fields(obj, KNOWN_INDEX_FIELDS, "index", &mut warnings);
    if let Some(serde_json::Value::Object(entries)) = obj.get_mut("entries") {
        for entry_val in entries.values_mut() {
            if let Some(entry_obj) = entry_val.as_object_mut() {
                retain_known_fields(
                    entry_obj,
                    KNOWN_LOOKUP_ENTRY_FIELDS,
                    "index entry",
                    &mut warnings,
                );
            }
        }
    }
    let index: GsaProfileIndex = serde_json::from_value(val)
        .map_err(|err| format!("Malformed GSA profile index JSON: {err}"))?;
    index.validate()?;
    Ok((index, warnings))
}

/// Merge an optional Global profile and an optional Per-Game override profile with deterministic
/// Global -> Per-Game inheritance and per-game `unset` / `disable_wrappers` opt-out.
pub fn resolve(
    global: Option<&GsaLaunchProfile>,
    per_game: Option<&GsaLaunchProfile>,
) -> EffectiveGsaProfile {
    let mut eff = EffectiveGsaProfile::default();

    if let Some(g) = global.filter(|p| p.enabled) {
        eff.show_launch_splash = g.show_launch_splash;
        for key in &g.unset {
            eff.env.remove(key);
            eff.custom_env.remove(key);
            eff.unset.insert(key.clone());
        }
        for (key, value) in &g.env {
            eff.unset.remove(key);
            eff.custom_env.remove(key);
            let normalized = normalize_env_value(key, value).unwrap_or_else(|_| value.clone());
            eff.env.insert(
                key.clone(),
                ResolvedEnvEntry {
                    value: normalized,
                    scope: ProfileScope::Global,
                },
            );
        }
        for (key, value) in &g.custom_env {
            eff.unset.remove(key);
            eff.env.remove(key);
            eff.custom_env.insert(
                key.clone(),
                ResolvedEnvEntry {
                    value: value.clone(),
                    scope: ProfileScope::Global,
                },
            );
        }
        for w in &g.disable_wrappers {
            eff.disable_wrappers.insert(*w);
        }
        for w in &g.wrappers {
            if !eff.disable_wrappers.contains(w)
                && !eff.wrappers.iter().any(|existing| existing.wrapper == *w)
            {
                eff.wrappers.push(ResolvedWrapper {
                    wrapper: *w,
                    scope: ProfileScope::Global,
                });
            }
        }
    }

    if let Some(pg) = per_game.filter(|p| p.enabled) {
        if pg.show_launch_splash {
            eff.show_launch_splash = true;
        }
        for key in &pg.unset {
            eff.env.remove(key);
            eff.custom_env.remove(key);
            eff.unset.insert(key.clone());
        }
        for (key, value) in &pg.env {
            eff.unset.remove(key);
            eff.custom_env.remove(key);
            let normalized = normalize_env_value(key, value).unwrap_or_else(|_| value.clone());
            eff.env.insert(
                key.clone(),
                ResolvedEnvEntry {
                    value: normalized,
                    scope: ProfileScope::PerGame,
                },
            );
        }
        for (key, value) in &pg.custom_env {
            eff.unset.remove(key);
            eff.env.remove(key);
            eff.custom_env.insert(
                key.clone(),
                ResolvedEnvEntry {
                    value: value.clone(),
                    scope: ProfileScope::PerGame,
                },
            );
        }
        for w in &pg.disable_wrappers {
            eff.wrappers.retain(|existing| existing.wrapper != *w);
            eff.disable_wrappers.insert(*w);
        }
        for w in &pg.wrappers {
            eff.disable_wrappers.remove(w);
            if let Some(existing) = eff.wrappers.iter_mut().find(|e| e.wrapper == *w) {
                existing.scope = ProfileScope::PerGame;
            } else {
                eff.wrappers.push(ResolvedWrapper {
                    wrapper: *w,
                    scope: ProfileScope::PerGame,
                });
            }
        }
    }

    // Resolve cascading Gamescope configuration (Global baseline -> Per-Game override/toggle).
    let g_gs = global
        .filter(|p| p.enabled)
        .and_then(|g| g.gamescope.as_ref());
    let pg_gs = per_game
        .filter(|p| p.enabled)
        .and_then(|pg| pg.gamescope.as_ref());
    let merged_gs = match (g_gs, pg_gs) {
        (Some(g), Some(pg)) => g.merge_with(pg),
        (Some(g), None) => g.clone(),
        (None, Some(pg)) => pg.clone(),
        (None, None) => GsaGamescopeConfig::default(),
    };
    if merged_gs.enabled == Some(true) {
        let scope = if pg_gs.is_some_and(|pg| !pg.is_empty()) {
            ProfileScope::PerGame
        } else {
            ProfileScope::Global
        };
        eff.gamescope = Some(ResolvedGamescope {
            scope,
            config: merged_gs,
        });
    }

    if !eff.custom_env.is_empty() {
        let keys: Vec<&str> = eff.custom_env.keys().map(String::as_str).collect();
        eff.custom_env_warnings.push(format!(
            "Opt-in custom_env active ({}): non-standard overrides bypass Tier 1 catalog safety checks",
            keys.join(", ")
        ));
    }

    eff
}

/// Resolve the best portable `gsa-run` invocation for launcher configs and copyable commands:
/// 1. `"gsa-run"` when a safe executable `gsa-run` is already reachable on `$PATH`
///    (excluding ephemeral AppImage, sandbox, and Cargo `target/` paths).
/// 2. Full `$HOME/.local/bin/gsa-run` path when that file exists as a regular executable.
/// 3. Full `exe_dir/gsa-run` sibling path (e.g. `<repo>/target/debug/gsa-run`) when executable.
/// 4. Fallback `"gsa-run"`.
///
/// Inside an AppImage (`APPIMAGE` set), never returns an ephemeral `/tmp/.mount_*` path;
/// instead resolves to `gsa-run` (if on a persistent `$PATH` entry) or `~/.local/bin/gsa-run`.
pub fn resolve_gsa_run_command() -> String {
    let path_env = std::env::var_os("PATH");
    let home = std::env::var_os("HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let appdir = running_in_appimage()
        .then(|| std::env::var_os("APPDIR"))
        .flatten()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let flatpak_id = running_in_flatpak().then(current_flatpak_id);
    let cargo_target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    resolve_gsa_run_command_for_env_with_options(
        path_env.as_deref(),
        home.as_deref(),
        exe_dir.as_deref(),
        appdir.as_deref(),
        flatpak_id.as_deref(),
        cargo_target_dir.as_deref(),
    )
}

pub fn flatpak_run_bridge_command() -> String {
    flatpak_run_bridge_command_for(FLATPAK_APP_ID)
}

pub fn flatpak_run_bridge_command_for(app_id: &str) -> String {
    let id = sanitize_flatpak_app_id(app_id).unwrap_or(FLATPAK_APP_ID);
    format!("flatpak run --command=gsa-run {id}")
}

fn sanitize_flatpak_app_id(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()
        && trimmed.len() <= 128
        && trimmed.contains('.')
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_')))
    .then_some(trimmed)
}

fn running_in_flatpak() -> bool {
    Path::new("/.flatpak-info").exists()
}

fn current_flatpak_id() -> String {
    std::env::var("FLATPAK_ID")
        .ok()
        .and_then(|v| sanitize_flatpak_app_id(&v).map(str::to_owned))
        .unwrap_or_else(|| FLATPAK_APP_ID.to_owned())
}

fn running_in_appimage() -> bool {
    std::env::var_os("APPIMAGE").is_some_and(|v| !v.is_empty())
}

fn is_ephemeral_appimage_path(path: &Path, appdir: Option<&Path>) -> bool {
    if let Some(appdir) = appdir
        && path.starts_with(appdir)
    {
        return true;
    }
    path.to_str()
        .is_some_and(|s| s.starts_with("/tmp/.mount_") || s.contains("/.mount_"))
}

fn is_cargo_target_dir(path: &Path, cargo_target_dir: Option<&Path>) -> bool {
    if let Some(target_dir) = cargo_target_dir.filter(|p| !p.as_os_str().is_empty())
        && path.starts_with(target_dir)
    {
        return true;
    }
    let components: Vec<&OsStr> = path
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(name) => Some(name),
            _ => None,
        })
        .collect();
    if let Some(last) = components.last().and_then(|s| s.to_str())
        && matches!(last, "debug" | "release")
    {
        // Match `.../target/debug`, `.../target/release`, or `.../target/<triple>/{debug,release}`.
        let start = components.len().saturating_sub(3);
        if components[start..components.len() - 1]
            .iter()
            .any(|c| c.to_str() == Some("target"))
        {
            return true;
        }
    }
    false
}

fn is_sandbox_only_path(path: &Path, appdir: Option<&Path>, in_flatpak: bool) -> bool {
    is_ephemeral_appimage_path(path, appdir)
        || (in_flatpak && (path.starts_with("/app") || path.starts_with("/usr/bin")))
}

/// Deterministic, testable implementation of [`resolve_gsa_run_command`].
pub fn resolve_gsa_run_command_with(
    path_env: Option<&OsStr>,
    home: Option<&Path>,
    exe_dir: Option<&Path>,
) -> String {
    resolve_gsa_run_command_for_env(path_env, home, exe_dir, None)
}

fn resolve_gsa_run_command_for_env(
    path_env: Option<&OsStr>,
    home: Option<&Path>,
    exe_dir: Option<&Path>,
    appdir: Option<&Path>,
) -> String {
    resolve_gsa_run_command_for_env_with_flatpak(path_env, home, exe_dir, appdir, None)
}

fn resolve_gsa_run_command_for_env_with_flatpak(
    path_env: Option<&OsStr>,
    home: Option<&Path>,
    exe_dir: Option<&Path>,
    appdir: Option<&Path>,
    flatpak_id: Option<&str>,
) -> String {
    resolve_gsa_run_command_for_env_with_options(path_env, home, exe_dir, appdir, flatpak_id, None)
}

fn resolve_gsa_run_command_for_env_with_options(
    path_env: Option<&OsStr>,
    home: Option<&Path>,
    exe_dir: Option<&Path>,
    appdir: Option<&Path>,
    flatpak_id: Option<&str>,
    cargo_target_dir: Option<&Path>,
) -> String {
    let in_flatpak = flatpak_id.is_some();
    if let Some(path_env) = path_env {
        for dir in std::env::split_paths(path_env) {
            if dir.as_os_str().is_empty()
                || is_sandbox_only_path(&dir, appdir, in_flatpak)
                || is_cargo_target_dir(&dir, cargo_target_dir)
            {
                continue;
            }
            let candidate = dir.join("gsa-run");
            if is_safe_command_path(&candidate) && is_executable_file(&candidate) {
                return "gsa-run".into();
            }
        }
    }
    if let Some(home) = home.filter(|p| !p.as_os_str().is_empty()) {
        let local_bin = home.join(".local/bin/gsa-run");
        if is_safe_command_path(&local_bin) && (is_executable_file(&local_bin) || appdir.is_some())
        {
            return local_bin.to_string_lossy().into_owned();
        }
    }
    if let Some(dir) = exe_dir.filter(|p| !p.as_os_str().is_empty())
        && !is_sandbox_only_path(dir, appdir, in_flatpak)
    {
        let sibling = dir.join("gsa-run");
        if is_safe_command_path(&sibling) && is_executable_file(&sibling) {
            return sibling.to_string_lossy().into_owned();
        }
    }
    if let Some(app_id) = flatpak_id {
        return flatpak_run_bridge_command_for(app_id);
    }
    "gsa-run".into()
}

/// When running from an AppImage (`APPIMAGE` + `APPDIR` set), atomically sync the bundled
/// standalone `gsa-run` executable into `~/.local/bin/gsa-run` so launcher configs remain
/// valid after the temporary AppImage mount exits. Returns `Ok(None)` outside an AppImage.
pub fn ensure_persistent_gsa_run() -> Result<Option<PathBuf>, String> {
    if !running_in_appimage() {
        return Ok(None);
    }
    let Some(appdir) = std::env::var_os("APPDIR")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
    else {
        return Ok(None);
    };
    let home = std::env::var_os("HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is not set; cannot install persistent gsa-run binary".to_owned())?;
    ensure_persistent_gsa_run_with(&appdir, &home)
}

fn ensure_persistent_gsa_run_with(appdir: &Path, home: &Path) -> Result<Option<PathBuf>, String> {
    use sha2::{Digest, Sha256};
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;

    const MAX_GSA_RUN_BYTES: u64 = 64 * 1024 * 1024;

    let candidates = [
        appdir.join("share/gamesetupadvisor/gsa-run"),
        appdir.join("usr/bin/gsa-run"),
    ];
    let Some(source) = candidates.into_iter().find(|p| {
        std::fs::symlink_metadata(p).is_ok_and(|m| {
            m.file_type().is_file()
                && m.len() <= MAX_GSA_RUN_BYTES
                && (m.permissions().mode() & 0o111 != 0)
        })
    }) else {
        return Ok(None);
    };

    if !physical_syntax(home) {
        return Err("Refusing unsafe HOME path for persistent gsa-run install".into());
    }
    let bin_dir = home.join(".local/bin");
    let dest = bin_dir.join("gsa-run");

    // Pin ~/.local/bin with O_NOFOLLOW on the app-managed tail and hold an exclusive flock
    // across inspection, probe, and atomic renameat to eliminate TOCTOU / startup races.
    let bin_dir_fd = open_user_dir_pinned(home, &[".local", "bin"], true).map_err(|err| {
        format!(
            "Refusing or unable to open persistent gsa-run directory {}: {err}",
            display_compact_path(&bin_dir)
        )
    })?;
    flock(&bin_dir_fd, FlockOperation::LockExclusive)
        .map_err(|e| format!("Could not lock persistent gsa-run directory: {e}"))?;

    let source_bytes = std::fs::read(&source)
        .map_err(|e| format!("Could not read bundled gsa-run binary: {e}"))?;
    if source_bytes.len() as u64 > MAX_GSA_RUN_BYTES {
        return Err("Bundled gsa-run binary exceeds maximum size".into());
    }
    let source_hash = Sha256::digest(&source_bytes);

    match statat(&bin_dir_fd, "gsa-run", AtFlags::SYMLINK_NOFOLLOW) {
        Ok(st) if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile => {
            return Err(format!(
                "Refusing to replace non-regular file: {}",
                display_compact_path(&dest)
            ));
        }
        Ok(st) if (st.st_mode & 0o111) != 0 => {
            if u64::try_from(st.st_size).ok() == Some(source_bytes.len() as u64)
                && let Ok(fd) = openat(
                    &bin_dir_fd,
                    "gsa-run",
                    OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                    Mode::empty(),
                )
            {
                let mut existing = Vec::new();
                if File::from(fd)
                    .take(MAX_GSA_RUN_BYTES + 1)
                    .read_to_end(&mut existing)
                    .is_ok()
                    && Sha256::digest(&existing) == source_hash
                {
                    return Ok(Some(dest));
                }
            }
            // Never downgrade a newer installed `gsa-run` binary when launching an older AppImage,
            // and fail safe ("keep existing") if the existing binary's `--version` probe fails or
            // times out so a slow probe or custom wrapper cannot be overwritten accidentally.
            match probe_gsa_run_semver(&dest) {
                Some(existing_ver) => {
                    let bundled_ver = probe_gsa_run_semver(&source)
                        .or_else(|| parse_gsa_run_semver(env!("CARGO_PKG_VERSION")));
                    if let Some(bundled_ver) = bundled_ver
                        && existing_ver > bundled_ver
                    {
                        return Ok(Some(dest));
                    }
                }
                None => {
                    return Ok(Some(dest));
                }
            }
        }
        Ok(_) | Err(Errno::NOENT) => {}
        Err(err) => {
            return Err(format!("Could not inspect existing gsa-run binary: {err}"));
        }
    }

    let rand = atomic::random_name().map_err(str::to_owned)?;
    let tmp_name = format!(".gsa-run.tmp.{rand}");
    let exec_mode = Mode::from_raw_mode(0o755);
    let tmp_fd = openat(
        &bin_dir_fd,
        &tmp_name,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        exec_mode,
    )
    .map_err(|e| format!("Could not stage persistent gsa-run binary: {e}"))?;
    let publish_res: Result<(), String> = (|| {
        rustix::fs::fchmod(&tmp_fd, exec_mode)
            .map_err(|e| format!("Could not set permissions on persistent gsa-run binary: {e}"))?;
        let mut file = File::from(tmp_fd);
        file.write_all(&source_bytes)
            .and_then(|()| file.sync_all())
            .map_err(|e| format!("Could not write persistent gsa-run binary: {e}"))?;
        drop(file);
        rustix::fs::renameat(&bin_dir_fd, &tmp_name, &bin_dir_fd, "gsa-run")
            .map_err(|e| format!("Could not install persistent gsa-run binary: {e}"))?;
        atomic::sync_directory(&bin_dir_fd).map_err(str::to_owned)?;
        Ok(())
    })();
    if publish_res.is_err() {
        let _ = rustix::fs::unlinkat(&bin_dir_fd, &tmp_name, AtFlags::empty());
    }
    publish_res?;
    Ok(Some(dest))
}

fn parse_gsa_run_semver(raw: &str) -> Option<(u64, u64, u64, bool)> {
    let trimmed = raw.trim();
    let ver = trimmed.strip_prefix("gsa-run ").unwrap_or(trimmed).trim();
    let core_and_pre = ver.split('+').next()?;
    let (core, is_stable) = match core_and_pre.split_once('-') {
        Some((c, _)) => (c, false),
        None => (core_and_pre, true),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch, is_stable))
}

fn probe_gsa_run_semver(binary: &Path) -> Option<(u64, u64, u64, bool)> {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    if !is_safe_executable(binary) {
        return None;
    }
    let mut child = Command::new(binary)
        .arg("--version")
        .env_clear()
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + Duration::from_millis(500);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let mut stdout = child.stdout.take()?;
                let mut buf = [0u8; 128];
                let n = stdout.read(&mut buf).ok()?;
                let text = std::str::from_utf8(&buf[..n]).ok()?.trim();
                if !text.starts_with("gsa-run ") {
                    return None;
                }
                return parse_gsa_run_semver(text);
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

fn is_executable_file(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file()) && access(path, Access::EXEC_OK).is_ok()
}

#[derive(Clone, Debug)]
pub struct GsaProfileStore {
    root: PathBuf,
    base: PathBuf,
    tail: Vec<String>,
}

impl GsaProfileStore {
    pub fn from_environment() -> Result<Self, String> {
        if let Some(override_dir) = std::env::var_os("GSA_CONFIG_DIR").filter(|s| !s.is_empty()) {
            let path = PathBuf::from(override_dir);
            if !physical_syntax(&path) {
                return Err("GSA_CONFIG_DIR must be an absolute path without traversal.".into());
            }
            let root = if path.file_name() == Some(OsStr::new("launch"))
                || path.join("global.json").is_file()
                || path.join("index.json").is_file()
                || path.join("games").is_dir()
            {
                path
            } else {
                path.join("launch")
            };
            return Ok(Self::with_root(root));
        }
        let base = match std::env::var_os("XDG_CONFIG_HOME").filter(|s| !s.is_empty()) {
            Some(path) => PathBuf::from(path),
            None => PathBuf::from(
                std::env::var_os("HOME").ok_or("HOME or XDG_CONFIG_HOME is required")?,
            )
            .join(".config"),
        };
        if !physical_syntax(&base) {
            return Err("XDG_CONFIG_HOME/HOME must be an absolute path without traversal.".into());
        }
        let tail = vec![TOOL_ID.to_owned(), "launch".to_owned()];
        Ok(Self {
            root: base.join(TOOL_ID).join("launch"),
            base,
            tail,
        })
    }

    pub fn with_root(root: PathBuf) -> Self {
        let (base, tail) = if root.file_name() == Some(OsStr::new("launch"))
            && root.parent().and_then(|p| p.file_name()) == Some(OsStr::new(TOOL_ID))
            && let Some(parent_base) = root.parent().and_then(|p| p.parent())
            && !parent_base.as_os_str().is_empty()
        {
            (
                parent_base.to_path_buf(),
                vec![TOOL_ID.to_owned(), "launch".to_owned()],
            )
        } else if let (Some(parent), Some(name)) =
            (root.parent(), root.file_name().and_then(|n| n.to_str()))
            && !parent.as_os_str().is_empty()
        {
            (parent.to_path_buf(), vec![name.to_owned()])
        } else {
            (root.clone(), Vec::new())
        };
        Self { root, base, tail }
    }

    fn tail_with<'a>(&'a self, extra: Option<&'a str>) -> Vec<&'a str> {
        let mut out: Vec<&str> = self.tail.iter().map(String::as_str).collect();
        if let Some(seg) = extra {
            out.push(seg);
        }
        out
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn global_path(&self) -> PathBuf {
        self.root.join("global.json")
    }

    pub fn index_path(&self) -> PathBuf {
        self.root.join("index.json")
    }

    pub fn game_path(&self, id: &str) -> Result<PathBuf, String> {
        validate_profile_id(id)?;
        Ok(self.root.join("games").join(format!("{id}.json")))
    }

    pub fn load_index(&self) -> Result<GsaProfileIndex, String> {
        read_index_file(&self.base, &self.tail_with(None))
    }

    /// Load `index.json` for `gsa-run` fail-open mode, tolerating unknown additive fields
    /// and returning an empty index plus warnings on corruption/schema errors.
    pub fn load_index_resilient(&self) -> (GsaProfileIndex, Vec<String>) {
        let mut warnings = Vec::new();
        match read_index_file_lenient(&self.base, &self.tail_with(None)) {
            Ok((index, w)) => {
                warnings.extend(w);
                (index, warnings)
            }
            Err(err) => {
                warnings.push(format!(
                    "ignoring invalid GSA profile index ({err}); falling back to global profile"
                ));
                (GsaProfileIndex::default(), warnings)
            }
        }
    }

    pub fn upsert_index_entry(&self, id: &str, entry: &GsaLookupEntry) -> Result<(), String> {
        validate_profile_id(id)?;
        entry.validate()?;
        update_index_file(&self.base, &self.tail_with(None), |index| {
            index.entries.insert(id.to_owned(), entry.clone());
        })
    }

    pub fn remove_index_entry(&self, id: &str) -> Result<(), String> {
        validate_profile_id(id)?;
        update_index_file_if_present(&self.base, &self.tail_with(None), |index| {
            index.entries.remove(id);
        })
    }

    pub fn load_global(&self) -> Result<Option<GsaLaunchProfile>, String> {
        read_profile_file(&self.base, &self.tail_with(None), "global.json")
    }

    pub fn load_game(&self, id: &str) -> Result<Option<GsaLaunchProfile>, String> {
        validate_profile_id(id)?;
        read_profile_file(
            &self.base,
            &self.tail_with(Some("games")),
            &format!("{id}.json"),
        )
    }

    pub fn load_effective(&self, game_id: Option<&str>) -> Result<EffectiveGsaProfile, String> {
        let global = self.load_global()?;
        let per_game = match game_id {
            Some(id) => self.load_game(id)?,
            None => None,
        };
        Ok(resolve(global.as_ref(), per_game.as_ref()))
    }

    /// Load global and optional per-game profiles for `gsa-run` fail-open mode:
    /// tolerates unknown additive fields and skips any invalid layer with a warning.
    pub fn load_effective_resilient(
        &self,
        game_id: Option<&str>,
    ) -> (EffectiveGsaProfile, Vec<String>) {
        let mut warnings = Vec::new();
        let global =
            match read_profile_file_lenient(&self.base, &self.tail_with(None), "global.json") {
                Ok((profile, w)) => {
                    for msg in w {
                        warnings.push(format!("global.json: {msg}"));
                    }
                    profile
                }
                Err(err) => {
                    warnings.push(format!("skipping invalid global.json ({err})"));
                    None
                }
            };
        let per_game = match game_id {
            Some(id) => match validate_profile_id(id) {
                Ok(()) => match read_profile_file_lenient(
                    &self.base,
                    &self.tail_with(Some("games")),
                    &format!("{id}.json"),
                ) {
                    Ok((profile, w)) => {
                        for msg in w {
                            warnings.push(format!("games/{id}.json: {msg}"));
                        }
                        profile
                    }
                    Err(err) => {
                        warnings.push(format!("skipping invalid games/{id}.json ({err})"));
                        None
                    }
                },
                Err(err) => {
                    warnings.push(format!("skipping invalid game profile ID '{id}' ({err})"));
                    None
                }
            },
            None => None,
        };
        (resolve(global.as_ref(), per_game.as_ref()), warnings)
    }

    pub fn save_global(&self, profile: &GsaLaunchProfile) -> Result<Option<PathBuf>, String> {
        profile.validate()?;
        write_profile_file(
            &self.root,
            &self.base,
            &self.tail_with(None),
            "global.json",
            profile,
        )
    }

    pub fn save_game(
        &self,
        id: &str,
        profile: &GsaLaunchProfile,
    ) -> Result<Option<PathBuf>, String> {
        validate_profile_id(id)?;
        profile.validate()?;
        write_profile_file(
            &self.root.join("games"),
            &self.base,
            &self.tail_with(Some("games")),
            &format!("{id}.json"),
            profile,
        )
    }

    pub fn delete_global(&self) -> Result<bool, String> {
        delete_profile_file(&self.base, &self.tail_with(None), "global.json")
    }

    pub fn delete_game(&self, id: &str) -> Result<bool, String> {
        validate_profile_id(id)?;
        let removed = delete_profile_file(
            &self.base,
            &self.tail_with(Some("games")),
            &format!("{id}.json"),
        )?;
        self.remove_index_entry(id)?;
        Ok(removed)
    }

    pub fn save_receipt(&self, key: &str, receipt: &GsaLaunchReceipt) -> Result<(), String> {
        validate_receipt_key(key)?;
        receipt.validate()?;
        write_receipt_file(
            &self.base,
            &self.tail_with(Some("receipts")),
            &format!("{key}.json"),
            receipt,
        )
    }

    pub fn load_receipt(&self, key: &str) -> Result<Option<GsaLaunchReceipt>, String> {
        validate_receipt_key(key)?;
        read_receipt_file(
            &self.base,
            &self.tail_with(Some("receipts")),
            &format!("{key}.json"),
        )
    }

    pub fn list_games(&self) -> Result<Vec<String>, String> {
        let dir_fd = match open_dir_pinned_at(&self.base, &self.tail_with(Some("games")), false) {
            Ok(fd) => fd,
            Err(OpenDirErr::Missing) => return Ok(Vec::new()),
            Err(OpenDirErr::Error(msg)) => return Err(msg),
        };
        let entries = Dir::read_from(&dir_fd)
            .map_err(|e| format!("Could not list GSA game profiles: {e}"))?;
        let mut ids = Vec::new();
        for entry in entries {
            let entry =
                entry.map_err(|e| format!("Could not read GSA game profile directory: {e}"))?;
            if dir_entry_kind(&dir_fd, &entry) != Some(FileType::RegularFile) {
                continue;
            }
            if let Some(stem) = entry
                .file_name()
                .to_str()
                .ok()
                .and_then(|name| name.strip_suffix(".json"))
                && validate_profile_id(stem).is_ok()
            {
                ids.push(stem.to_owned());
            }
        }
        ids.sort();
        Ok(ids)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApplyOperation {
    SetEnv { key: String, value: String },
    RemoveEnv { key: String },
    ClearEnv { key: String },
    EnableWrapper { wrapper: GsaWrapper },
    DisableWrapper { wrapper: GsaWrapper },
    ClearWrapper { wrapper: GsaWrapper },
    SetProfileEnabled { enabled: bool },
    SetGamescope(Box<GsaGamescopeConfig>),
    ClearGamescope,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GsaApplyPlan {
    pub global_path: Option<PathBuf>,
    pub global_profile: Option<GsaLaunchProfile>,
    pub global_changes: Vec<String>,
    pub game_id: Option<String>,
    pub game_path: Option<PathBuf>,
    pub game_profile: Option<GsaLaunchProfile>,
    pub game_delete: bool,
    pub game_changes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GsaApplyOutcome {
    pub written_files: Vec<PathBuf>,
    pub backup_files: Vec<PathBuf>,
}

/// Build an explicit Global-only apply plan (used by the Global Launch Profile page).
pub fn build_global_apply_plan(
    store: &GsaProfileStore,
    global_ops: &[ApplyOperation],
) -> Result<GsaApplyPlan, String> {
    if global_ops.is_empty() {
        return Err("Select at least one setting to apply.".into());
    }
    let mut global_changes = Vec::new();
    let existed_global = store.load_global()?;
    let had_global = existed_global.is_some();
    let mut profile = existed_global.unwrap_or_default();
    apply_ops_to_profile(
        &mut profile,
        global_ops,
        ProfileScope::Global,
        &mut global_changes,
    )?;
    profile.validate()?;
    let (global_path, global_profile) = if had_global && global_changes.is_empty() {
        (None, None)
    } else {
        (Some(store.global_path()), Some(profile))
    };
    Ok(GsaApplyPlan {
        global_path,
        global_profile,
        global_changes,
        game_id: None,
        game_path: None,
        game_profile: None,
        game_delete: false,
        game_changes: Vec::new(),
    })
}

/// Build an explicit apply plan by loading the current `global.json` and `games/<game_id>.json`
/// and applying the selected operations without duplicating global settings into per-game files.
pub fn build_apply_plan(
    store: &GsaProfileStore,
    game_id: &str,
    global_ops: &[ApplyOperation],
    per_game_ops: &[ApplyOperation],
) -> Result<GsaApplyPlan, String> {
    validate_profile_id(game_id)?;
    if global_ops.is_empty() && per_game_ops.is_empty() {
        return Err("Select at least one setting to apply.".into());
    }

    let mut global_changes = Vec::new();
    let mut resolved_global: Option<GsaLaunchProfile> = None;
    let (global_path, global_profile) = if !global_ops.is_empty() {
        let existed = store.load_global()?;
        let had_file = existed.is_some();
        let mut profile = existed.unwrap_or_default();
        apply_ops_to_profile(
            &mut profile,
            global_ops,
            ProfileScope::Global,
            &mut global_changes,
        )?;
        profile.validate()?;
        resolved_global = Some(profile.clone());
        if had_file && global_changes.is_empty() {
            (None, None)
        } else {
            (Some(store.global_path()), Some(profile))
        }
    } else {
        (None, None)
    };

    let existed_game = store.load_game(game_id)?;
    let mut game_changes = Vec::new();
    let mut game_delete = false;
    let (game_path, game_profile) = if !per_game_ops.is_empty()
        || (existed_game.is_some() && resolved_global.as_ref().is_some_and(|g| g.enabled))
    {
        let had_file = existed_game.is_some();
        let mut profile = existed_game.unwrap_or_default();
        apply_ops_to_profile(
            &mut profile,
            per_game_ops,
            ProfileScope::PerGame,
            &mut game_changes,
        )?;
        if profile.enabled
            && let Some(next_global) = resolved_global.as_ref().filter(|g| g.enabled)
        {
            let unshadow_ops =
                collect_per_game_unshadow_ops(global_ops, per_game_ops, next_global, &profile);
            if !unshadow_ops.is_empty() {
                apply_ops_to_profile(
                    &mut profile,
                    &unshadow_ops,
                    ProfileScope::PerGame,
                    &mut game_changes,
                )?;
            }
        }
        profile.validate()?;
        let path = store.game_path(game_id)?;
        if profile.is_empty() && profile.enabled && !profile.show_launch_splash {
            if had_file {
                game_delete = true;
                game_changes.push("  (remove empty per-game override file & index entry)".into());
                (Some(path), None)
            } else {
                (None, None)
            }
        } else if game_changes.is_empty() {
            (None, None)
        } else {
            (Some(path), Some(profile))
        }
    } else {
        (None, None)
    };

    Ok(GsaApplyPlan {
        global_path,
        global_profile,
        global_changes,
        game_id: (game_profile.is_some() || game_delete).then(|| game_id.to_owned()),
        game_path,
        game_profile,
        game_delete,
        game_changes,
    })
}

/// When Global operations are applied in the context of a specific game, clear any
/// per-game `unset`, `disable_wrappers`, or conflicting override for keys/wrappers
/// not explicitly edited by `per_game_ops`, so the Global settings take effect for
/// that game instead of silently producing an empty no-op plan.
fn collect_per_game_unshadow_ops(
    global_ops: &[ApplyOperation],
    per_game_ops: &[ApplyOperation],
    next_global: &GsaLaunchProfile,
    game_profile: &GsaLaunchProfile,
) -> Vec<ApplyOperation> {
    let mut explicit_env: BTreeSet<&str> = BTreeSet::new();
    let mut explicit_wrappers: BTreeSet<GsaWrapper> = BTreeSet::new();
    for op in per_game_ops {
        match op {
            ApplyOperation::SetEnv { key, .. }
            | ApplyOperation::RemoveEnv { key }
            | ApplyOperation::ClearEnv { key } => {
                explicit_env.insert(key.as_str());
            }
            ApplyOperation::EnableWrapper { wrapper }
            | ApplyOperation::DisableWrapper { wrapper }
            | ApplyOperation::ClearWrapper { wrapper } => {
                explicit_wrappers.insert(*wrapper);
            }
            ApplyOperation::SetProfileEnabled { .. }
            | ApplyOperation::SetGamescope(_)
            | ApplyOperation::ClearGamescope => {}
        }
    }

    let mut unshadow = Vec::new();
    let mut seen_env: BTreeSet<&str> = BTreeSet::new();
    let mut seen_wrappers: BTreeSet<GsaWrapper> = BTreeSet::new();
    for op in global_ops {
        match op {
            ApplyOperation::SetEnv { key, .. } => {
                if explicit_env.contains(key.as_str()) || !seen_env.insert(key.as_str()) {
                    continue;
                }
                let shadows = game_profile.unset.contains(key)
                    || game_profile.custom_env.contains_key(key)
                    || game_profile
                        .env
                        .get(key)
                        .is_some_and(|v| Some(v) != next_global.env.get(key));
                if shadows {
                    unshadow.push(ApplyOperation::ClearEnv { key: key.clone() });
                }
            }
            ApplyOperation::RemoveEnv { key } | ApplyOperation::ClearEnv { key } => {
                if explicit_env.contains(key.as_str()) || !seen_env.insert(key.as_str()) {
                    continue;
                }
                if game_profile.env.contains_key(key) || game_profile.custom_env.contains_key(key) {
                    unshadow.push(ApplyOperation::ClearEnv { key: key.clone() });
                }
            }
            ApplyOperation::EnableWrapper { wrapper } => {
                if explicit_wrappers.contains(wrapper) || !seen_wrappers.insert(*wrapper) {
                    continue;
                }
                if game_profile.disable_wrappers.contains(wrapper) {
                    unshadow.push(ApplyOperation::ClearWrapper { wrapper: *wrapper });
                }
            }
            ApplyOperation::DisableWrapper { wrapper }
            | ApplyOperation::ClearWrapper { wrapper } => {
                if explicit_wrappers.contains(wrapper) || !seen_wrappers.insert(*wrapper) {
                    continue;
                }
                if game_profile.wrappers.contains(wrapper) {
                    unshadow.push(ApplyOperation::ClearWrapper { wrapper: *wrapper });
                }
            }
            ApplyOperation::SetProfileEnabled { .. }
            | ApplyOperation::SetGamescope(_)
            | ApplyOperation::ClearGamescope => {}
        }
    }
    unshadow
}

fn apply_ops_to_profile(
    profile: &mut GsaLaunchProfile,
    ops: &[ApplyOperation],
    scope: ProfileScope,
    summary: &mut Vec<String>,
) -> Result<(), String> {
    for op in ops {
        match op {
            ApplyOperation::SetEnv { key, value } => {
                if !is_allowed_env_key(key) {
                    return Err(format!("Refusing disallowed variable: {key}"));
                }
                let normalized = normalize_env_value(key, value)?;
                if profile.env.get(key) == Some(&normalized)
                    && !profile.unset.contains(key)
                    && !profile.custom_env.contains_key(key)
                {
                    continue;
                }
                profile.unset.remove(key);
                profile.custom_env.remove(key);
                profile.env.insert(key.clone(), normalized.clone());
                summary.push(format!("  + {key}={normalized}"));
            }
            ApplyOperation::RemoveEnv { key } => {
                if !is_allowed_env_key(key) {
                    return Err(format!("Refusing disallowed variable: {key}"));
                }
                if profile.unset.contains(key)
                    && !profile.env.contains_key(key)
                    && !profile.custom_env.contains_key(key)
                {
                    continue;
                }
                profile.env.remove(key);
                profile.custom_env.remove(key);
                profile.unset.insert(key.clone());
                if scope == ProfileScope::PerGame {
                    summary.push(format!(
                        "  - unset {key} (overrides Global / outer wrappers)"
                    ));
                } else {
                    summary.push(format!("  - unset {key} (globally / outer wrappers)"));
                }
            }
            ApplyOperation::ClearEnv { key } => {
                if !is_allowed_env_key(key) {
                    return Err(format!("Refusing disallowed variable: {key}"));
                }
                if !profile.env.contains_key(key)
                    && !profile.custom_env.contains_key(key)
                    && !profile.unset.contains(key)
                {
                    continue;
                }
                profile.env.remove(key);
                profile.custom_env.remove(key);
                profile.unset.remove(key);
                if scope == ProfileScope::PerGame {
                    summary.push(format!(
                        "  ~ clear per-game override for {key} (inherit Global)"
                    ));
                } else {
                    summary.push(format!("  - remove {key}"));
                }
            }
            ApplyOperation::EnableWrapper { wrapper } => {
                if profile.wrappers.contains(wrapper) && !profile.disable_wrappers.contains(wrapper)
                {
                    continue;
                }
                profile.disable_wrappers.remove(wrapper);
                if !profile.wrappers.contains(wrapper) {
                    profile.wrappers.push(*wrapper);
                }
                summary.push(format!("  + wrapper {}", wrapper.binary_name()));
            }
            ApplyOperation::DisableWrapper { wrapper } => {
                if profile.disable_wrappers.contains(wrapper) && !profile.wrappers.contains(wrapper)
                {
                    continue;
                }
                profile.wrappers.retain(|w| w != wrapper);
                profile.disable_wrappers.insert(*wrapper);
                if scope == ProfileScope::PerGame {
                    summary.push(format!(
                        "  - disable wrapper {} (for this game)",
                        wrapper.binary_name()
                    ));
                } else {
                    summary.push(format!(
                        "  - disable wrapper {} (globally)",
                        wrapper.binary_name()
                    ));
                }
            }
            ApplyOperation::ClearWrapper { wrapper } => {
                if !profile.wrappers.contains(wrapper)
                    && !profile.disable_wrappers.contains(wrapper)
                {
                    continue;
                }
                profile.wrappers.retain(|w| w != wrapper);
                profile.disable_wrappers.remove(wrapper);
                if scope == ProfileScope::PerGame {
                    summary.push(format!(
                        "  ~ clear per-game override for wrapper {} (inherit Global)",
                        wrapper.binary_name()
                    ));
                } else {
                    summary.push(format!("  - remove wrapper {}", wrapper.binary_name()));
                }
            }
            ApplyOperation::SetProfileEnabled { enabled } => {
                if profile.enabled == *enabled {
                    continue;
                }
                profile.enabled = *enabled;
                summary.push(if *enabled {
                    "  * profile active (applied by gsa-run)".into()
                } else {
                    "  * profile paused (ignored by gsa-run)".into()
                });
            }
            ApplyOperation::SetGamescope(cfg) => {
                cfg.validate()?;
                let next = (!cfg.is_empty()).then(|| (**cfg).clone());
                if profile.gamescope == next {
                    continue;
                }
                if let Some(val) = next {
                    let status = match val.enabled {
                        Some(true) => format!("enabled ({})", val.display_command()),
                        Some(false) => "disabled".into(),
                        None => format!("defaults ({})", val.display_command()),
                    };
                    profile.gamescope = Some(val);
                    summary.push(format!("  + gamescope: {status}"));
                } else {
                    profile.gamescope = None;
                    summary.push("  - clear Gamescope configuration".into());
                }
            }
            ApplyOperation::ClearGamescope => {
                if profile.gamescope.is_none() {
                    continue;
                }
                profile.gamescope = None;
                summary.push(if scope == ProfileScope::PerGame {
                    "  ~ clear per-game Gamescope overrides (inherit Global)".into()
                } else {
                    "  - remove global Gamescope configuration".into()
                });
            }
        }
    }
    Ok(())
}

pub fn preview_apply_plan(plan: &GsaApplyPlan) -> String {
    let mut blocks = Vec::new();
    if let Some(path) = &plan.global_path {
        let mut lines = vec![format!("Global profile: {}", display_compact_path(path))];
        lines.extend(plan.global_changes.iter().cloned());
        blocks.push(lines.join("\n"));
    }
    if let Some(path) = &plan.game_path {
        let mut lines = vec![format!("Per-game profile: {}", display_compact_path(path))];
        lines.extend(plan.game_changes.iter().cloned());
        blocks.push(lines.join("\n"));
    }
    if blocks.is_empty() {
        return "No profile file changes needed — selected settings are already saved.".into();
    }
    blocks.join("\n\n")
}

pub fn apply_plan(store: &GsaProfileStore, plan: &GsaApplyPlan) -> Result<GsaApplyOutcome, String> {
    apply_plan_with_lookup(store, plan, None)
}

/// Apply a validated plan and, when writing a per-game profile with lookup metadata,
/// atomically register the game in the local private `index.json` so bare `gsa-run`
/// can resolve it automatically without `--game <key>`.
pub fn apply_plan_with_lookup(
    store: &GsaProfileStore,
    plan: &GsaApplyPlan,
    lookup: Option<&GsaLookupEntry>,
) -> Result<GsaApplyOutcome, String> {
    let mut written_files = Vec::new();
    let mut backup_files = Vec::new();
    if let (Some(path), Some(profile)) = (&plan.global_path, &plan.global_profile) {
        if let Some(bak) = store.save_global(profile)? {
            backup_files.push(bak);
        }
        written_files.push(path.clone());
    }
    if let (Some(id), Some(path)) = (&plan.game_id, &plan.game_path) {
        if plan.game_delete {
            store.delete_game(id)?;
            written_files.push(path.clone());
        } else if let Some(profile) = &plan.game_profile {
            if let Some(bak) = store.save_game(id, profile)? {
                backup_files.push(bak);
            }
            if let Some(entry) = lookup {
                store.upsert_index_entry(id, entry)?;
            }
            written_files.push(path.clone());
        }
    }
    if !written_files.is_empty() {
        // Sync AppImage-bundled gsa-run once per process after succeeding; retry on failure.
        static PERSISTENT_SYNCED: std::sync::atomic::AtomicBool =
            std::sync::atomic::AtomicBool::new(false);
        if !PERSISTENT_SYNCED.load(std::sync::atomic::Ordering::Acquire) {
            match ensure_persistent_gsa_run() {
                Ok(_) => PERSISTENT_SYNCED.store(true, std::sync::atomic::Ordering::Release),
                Err(err) => eprintln!("gsa: warning: could not sync persistent gsa-run: {err}"),
            }
        }
    }
    Ok(GsaApplyOutcome {
        written_files,
        backup_files,
    })
}

/// Strictly local, never-exported lookup record mapping a launched game to its `game_key`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GsaLookupEntry {
    pub launcher: String,
    pub local_id: String,
    pub install_dir: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executable: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix_dir: Option<String>,
}

impl GsaLookupEntry {
    pub fn validate(&self) -> Result<(), String> {
        if !matches!(
            self.launcher.as_str(),
            "steam" | "lutris" | "heroic" | "faugus" | "bottles" | "itch"
        ) {
            return Err("Invalid launcher in GSA profile index.".into());
        }
        if self.local_id.is_empty()
            || self.local_id.len() > 256
            || self.local_id.chars().any(char::is_control)
        {
            return Err("Invalid local_id in GSA profile index.".into());
        }
        for (label, path) in [
            ("install_dir", Some(self.install_dir.as_str())),
            ("executable", self.executable.as_deref()),
            ("prefix_dir", self.prefix_dir.as_deref()),
        ] {
            if let Some(p) = path
                && (p.len() > 4096
                    || p.chars().any(char::is_control)
                    || !physical_syntax(Path::new(p)))
            {
                return Err(format!("Invalid {label} path in GSA profile index."));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GsaProfileIndex {
    pub schema_version: u32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub entries: BTreeMap<String, GsaLookupEntry>,
}

impl Default for GsaProfileIndex {
    fn default() -> Self {
        Self {
            schema_version: INDEX_SCHEMA_VERSION,
            entries: BTreeMap::new(),
        }
    }
}

impl GsaProfileIndex {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != INDEX_SCHEMA_VERSION {
            return Err(format!(
                "Unsupported GSA profile index schema_version {} (expected {INDEX_SCHEMA_VERSION}).",
                self.schema_version
            ));
        }
        if self.entries.len() > MAX_INDEX_ENTRIES {
            return Err(format!(
                "GSA profile index exceeds maximum of {MAX_INDEX_ENTRIES} entries."
            ));
        }
        for (key, entry) in &self.entries {
            validate_profile_id(key)?;
            entry.validate()?;
        }
        Ok(())
    }
}

/// Runtime signals collected by `gsa-run` to automatically identify the launched game.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GsaLaunchContext {
    pub steam_app_id: Option<String>,
    pub heroic_app_name: Option<String>,
    pub faugus_game_id: Option<String>,
    pub lutris_active: bool,
    pub wine_prefix: Option<String>,
    pub compat_data_path: Option<String>,
    pub compat_install_path: Option<String>,
    pub cwd: Option<String>,
    pub command_args: Vec<String>,
}

impl GsaLaunchContext {
    pub fn from_process(command: &[std::ffi::OsString]) -> Self {
        let env_nonempty = |name: &str| {
            std::env::var(name)
                .ok()
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let command_args: Vec<String> = command
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let steam_from_env = env_nonempty("SteamAppId")
            .filter(|id| id != "0")
            .or_else(|| env_nonempty("SteamGameId").filter(|id| id != "0"));
        let steam_from_argv = command_args.iter().find_map(|arg| {
            arg.strip_prefix("AppId=")
                .filter(|id| !id.is_empty() && *id != "0" && id.bytes().all(|b| b.is_ascii_digit()))
                .map(str::to_owned)
        });
        Self {
            steam_app_id: steam_from_env.or(steam_from_argv),
            heroic_app_name: env_nonempty("HEROIC_APP_NAME"),
            faugus_game_id: env_nonempty("GAMEID"),
            lutris_active: env_nonempty("LUTRIS_GAME_UUID").is_some()
                || env_nonempty("LUTRIS_SKIP_INIT").is_some(),
            wine_prefix: env_nonempty("WINEPREFIX"),
            compat_data_path: env_nonempty("STEAM_COMPAT_DATA_PATH"),
            compat_install_path: env_nonempty("STEAM_COMPAT_INSTALL_PATH"),
            cwd: std::env::current_dir()
                .ok()
                .map(|p| p.to_string_lossy().into_owned()),
            command_args,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LookupResolution {
    Matched(String),
    NotFound,
    Ambiguous(Vec<String>),
}

fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn finish_tier<'a>(
    mut candidates: Vec<(&'a String, &'a GsaLookupEntry)>,
    launcher_hint: Option<&str>,
) -> Option<LookupResolution> {
    if candidates.is_empty() {
        return None;
    }
    if candidates.len() > 1
        && let Some(hint) = launcher_hint
    {
        let filtered: Vec<_> = candidates
            .iter()
            .copied()
            .filter(|(_, e)| e.launcher == hint)
            .collect();
        if !filtered.is_empty() {
            candidates = filtered;
        }
    }
    if candidates.len() == 1 {
        Some(LookupResolution::Matched(candidates[0].0.clone()))
    } else {
        let mut keys: Vec<String> = candidates.into_iter().map(|(k, _)| k.clone()).collect();
        keys.sort();
        Some(LookupResolution::Ambiguous(keys))
    }
}

/// Deterministically resolve the launched game's profile ID from `index.json` and runtime signals.
pub fn resolve_game_id(index: &GsaProfileIndex, ctx: &GsaLaunchContext) -> LookupResolution {
    if index.entries.is_empty() {
        return LookupResolution::NotFound;
    }

    // Prefer most-specific child launcher hints over Steam, since Heroic/Faugus/Lutris
    // launched via Steam non-Steam shortcuts inherit a parent SteamAppId.
    let launcher_hint = if ctx.heroic_app_name.is_some() {
        Some("heroic")
    } else if ctx.faugus_game_id.is_some() {
        Some("faugus")
    } else if ctx.lutris_active {
        Some("lutris")
    } else if ctx.steam_app_id.is_some() {
        Some("steam")
    } else {
        None
    };

    // Tier 1: Exact launcher-specific game ID. Try every present ID (most-specific first)
    // rather than short-circuiting on an inherited SteamAppId.
    if let Some(app_name) = &ctx.heroic_app_name {
        let matches: Vec<_> = index
            .entries
            .iter()
            .filter(|(_, e)| e.launcher == "heroic" && e.local_id == *app_name)
            .collect();
        if let Some(res) = finish_tier(matches, Some("heroic")) {
            return res;
        }
    }
    if let Some(gid) = &ctx.faugus_game_id {
        let matches: Vec<_> = index
            .entries
            .iter()
            .filter(|(_, e)| e.launcher == "faugus" && e.local_id == *gid)
            .collect();
        if let Some(res) = finish_tier(matches, Some("faugus")) {
            return res;
        }
    }
    if let Some(app_id) = &ctx.steam_app_id {
        let matches: Vec<_> = index
            .entries
            .iter()
            .filter(|(_, e)| e.launcher == "steam" && e.local_id == *app_id)
            .collect();
        if let Some(res) = finish_tier(matches, Some("steam")) {
            return res;
        }
    }

    let cwd_path = ctx
        .cwd
        .as_deref()
        .map(Path::new)
        .filter(|p| p.is_absolute())
        .map(normalize_lexical);
    let candidate_arg_paths: Vec<PathBuf> = ctx
        .command_args
        .iter()
        .filter_map(|arg| {
            let p = Path::new(arg);
            if p.is_absolute() {
                Some(normalize_lexical(p))
            } else if arg.contains('/') || arg.to_ascii_lowercase().ends_with(".exe") {
                cwd_path.as_ref().map(|cwd| normalize_lexical(&cwd.join(p)))
            } else {
                None
            }
        })
        .collect();

    let contradicts_runtime_id = |entry: &GsaLookupEntry| -> bool {
        match entry.launcher.as_str() {
            "heroic" => ctx
                .heroic_app_name
                .as_deref()
                .is_some_and(|id| entry.local_id != id),
            "faugus" => ctx
                .faugus_game_id
                .as_deref()
                .is_some_and(|id| entry.local_id != id),
            "steam" => ctx
                .steam_app_id
                .as_deref()
                .is_some_and(|id| entry.local_id != id),
            _ => false,
        }
    };

    // Tier 2: Exact executable path match in command arguments.
    if !candidate_arg_paths.is_empty() {
        let matches: Vec<_> = index
            .entries
            .iter()
            .filter(|(_, e)| {
                !contradicts_runtime_id(e)
                    && e.executable.as_deref().is_some_and(|exe| {
                        let norm = normalize_lexical(Path::new(exe));
                        candidate_arg_paths.contains(&norm)
                    })
            })
            .collect();
        if let Some(res) = finish_tier(matches, launcher_hint) {
            return res;
        }
    }

    // Tier 3: Exact WINEPREFIX / STEAM_COMPAT_DATA_PATH match.
    let runtime_prefixes: Vec<PathBuf> =
        [ctx.wine_prefix.as_deref(), ctx.compat_data_path.as_deref()]
            .into_iter()
            .flatten()
            .map(Path::new)
            .filter(|p| p.is_absolute())
            .map(normalize_lexical)
            .collect();
    if !runtime_prefixes.is_empty() {
        let matches: Vec<_> = index
            .entries
            .iter()
            .filter(|(_, e)| {
                !contradicts_runtime_id(e)
                    && e.prefix_dir.as_deref().is_some_and(|pfx| {
                        let norm = normalize_lexical(Path::new(pfx));
                        runtime_prefixes.contains(&norm)
                    })
            })
            .collect();
        if let Some(res) = finish_tier(matches, launcher_hint) {
            return res;
        }
    }

    // Tier 4: Install directory match (longest matching install_dir prefix wins).
    let mut dir_probes: Vec<PathBuf> = Vec::new();
    if let Some(ip) = ctx.compat_install_path.as_deref().map(Path::new)
        && ip.is_absolute()
    {
        dir_probes.push(normalize_lexical(ip));
    }
    dir_probes.extend(candidate_arg_paths.iter().cloned());
    if let Some(cwd) = cwd_path {
        dir_probes.push(cwd);
    }
    if !dir_probes.is_empty() {
        let mut matched: Vec<(&String, &GsaLookupEntry, usize)> = index
            .entries
            .iter()
            .filter(|(_, e)| !contradicts_runtime_id(e))
            .filter_map(|(k, e)| {
                let norm = normalize_lexical(Path::new(&e.install_dir));
                let len = norm.as_os_str().len();
                dir_probes
                    .iter()
                    .any(|probe| probe.starts_with(&norm))
                    .then_some((k, e, len))
            })
            .collect();
        if !matched.is_empty() {
            if let Some(hint) = launcher_hint {
                let by_launcher: Vec<_> = matched
                    .iter()
                    .copied()
                    .filter(|(_, e, _)| e.launcher == hint)
                    .collect();
                if !by_launcher.is_empty() {
                    matched = by_launcher;
                }
            }
            let max_len = matched.iter().map(|(_, _, len)| *len).max().unwrap_or(0);
            let deepest: Vec<_> = matched
                .into_iter()
                .filter(|(_, _, len)| *len == max_len)
                .map(|(k, e, _)| (k, e))
                .collect();
            if let Some(res) = finish_tier(deepest, launcher_hint) {
                return res;
            }
        }
    }

    LookupResolution::NotFound
}

pub fn display_compact_path(path: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from)
        && let Ok(rel) = path.strip_prefix(&home)
    {
        return format!("~/{}", rel.display());
    }
    path.display().to_string()
}

/// Compact any `$HOME` prefix on the leading command token for safe UI display.
pub fn display_compact_command(cmd: &str) -> String {
    match cmd.split_once(' ') {
        Some((head, rest)) if head.starts_with('/') => {
            format!("{} {rest}", display_compact_path(Path::new(head)))
        }
        None if cmd.starts_with('/') => display_compact_path(Path::new(cmd)),
        _ => cmd.to_owned(),
    }
}

enum OpenDirErr {
    Missing,
    Error(String),
}

fn open_dir_pinned_at(base: &Path, tail: &[&str], create: bool) -> Result<OwnedFd, OpenDirErr> {
    open_user_dir_pinned(base, tail, create).map_err(|err| match err {
        Errno::NOENT if !create => OpenDirErr::Missing,
        Errno::INVAL => OpenDirErr::Error("Invalid GSA launch profile directory path.".into()),
        Errno::LOOP | Errno::NOTDIR => OpenDirErr::Error(
            "Refusing to follow symlink or non-directory in GSA profile path.".into(),
        ),
        other => OpenDirErr::Error(format!("Could not open GSA launch profile folder: {other}")),
    })
}

fn read_raw_profile_bytes(
    base: &Path,
    tail: &[&str],
    filename: &str,
) -> Result<Option<Vec<u8>>, String> {
    let dir_fd = match open_dir_pinned_at(base, tail, false) {
        Ok(fd) => fd,
        Err(OpenDirErr::Missing) => return Ok(None),
        Err(OpenDirErr::Error(msg)) => return Err(msg),
    };
    let fd = match openat(
        &dir_fd,
        filename,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::NOENT) => return Ok(None),
        Err(Errno::LOOP) => {
            return Err(format!(
                "Refusing to read symlinked GSA launch profile: {filename}"
            ));
        }
        Err(err) => {
            return Err(format!(
                "Could not open GSA launch profile {filename}: {err}"
            ));
        }
    };
    let st =
        fstat(&fd).map_err(|e| format!("Could not stat GSA launch profile {filename}: {e}"))?;
    if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
        return Err(format!(
            "Refusing to read non-regular GSA launch profile: {filename}"
        ));
    }
    let mut buf = Vec::new();
    File::from(fd)
        .take(MAX_PROFILE_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Could not read GSA launch profile {filename}: {e}"))?;
    if buf.len() as u64 > MAX_PROFILE_BYTES {
        return Err(format!(
            "GSA launch profile {filename} exceeds {MAX_PROFILE_BYTES}-byte safety limit."
        ));
    }
    Ok(Some(buf))
}

fn read_profile_file(
    base: &Path,
    tail: &[&str],
    filename: &str,
) -> Result<Option<GsaLaunchProfile>, String> {
    let Some(buf) = read_raw_profile_bytes(base, tail, filename)? else {
        return Ok(None);
    };
    Ok(Some(parse_profile_bytes(&buf)?))
}

fn read_profile_file_lenient(
    base: &Path,
    tail: &[&str],
    filename: &str,
) -> Result<(Option<GsaLaunchProfile>, Vec<String>), String> {
    let Some(buf) = read_raw_profile_bytes(base, tail, filename)? else {
        return Ok((None, Vec::new()));
    };
    let (profile, warnings) = parse_profile_bytes_lenient(&buf)?;
    Ok((Some(profile), warnings))
}

fn write_profile_file(
    display_dir: &Path,
    base: &Path,
    tail: &[&str],
    filename: &str,
    profile: &GsaLaunchProfile,
) -> Result<Option<PathBuf>, String> {
    let dir_fd = open_dir_pinned_at(base, tail, true).map_err(|err| match err {
        OpenDirErr::Missing => "GSA profile directory missing.".into(),
        OpenDirErr::Error(msg) => msg,
    })?;
    flock(&dir_fd, FlockOperation::LockExclusive)
        .map_err(|e| format!("Could not lock GSA profile directory: {e}"))?;

    let existing_bytes = match openat(
        &dir_fd,
        filename,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => {
            let st = fstat(&fd).map_err(|e| format!("Could not stat existing profile: {e}"))?;
            if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
                return Err("Refusing to overwrite symlink or non-regular GSA profile.".into());
            }
            if st.st_size < 0 || st.st_size as u64 > MAX_PROFILE_BYTES {
                return Err(format!(
                    "Existing GSA launch profile {filename} exceeds {MAX_PROFILE_BYTES}-byte safety limit."
                ));
            }
            let mut buf = Vec::new();
            File::from(fd)
                .take(MAX_PROFILE_BYTES + 1)
                .read_to_end(&mut buf)
                .map_err(|e| format!("Could not read existing GSA profile: {e}"))?;
            if buf.len() as u64 > MAX_PROFILE_BYTES {
                return Err(format!(
                    "Existing GSA launch profile {filename} exceeds {MAX_PROFILE_BYTES}-byte safety limit."
                ));
            }
            Some(buf)
        }
        Err(Errno::NOENT) => None,
        Err(Errno::LOOP) => {
            return Err("Refusing to overwrite symlinked GSA launch profile.".into());
        }
        Err(err) => {
            return Err(format!("Could not inspect existing GSA profile: {err}"));
        }
    };

    let mut serialized = serde_json::to_string_pretty(profile)
        .map_err(|e| format!("Could not encode GSA launch profile: {e}"))?;
    serialized.push('\n');
    if serialized.len() as u64 > MAX_PROFILE_BYTES {
        return Err("Encoded GSA launch profile exceeds safety size limit.".into());
    }

    let backup = if let Some(prev) = existing_bytes {
        let bak_name = format!("{filename}.bak");
        match statat(&dir_fd, &bak_name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(st) if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile => {
                return Err("Refusing to write backup over symlink or non-regular file.".into());
            }
            Ok(_) | Err(Errno::NOENT) => {}
            Err(err) => {
                return Err(format!("Could not inspect existing backup file: {err}"));
            }
        }
        atomic::publish(&dir_fd, &bak_name, &prev, true).map_err(str::to_owned)?;
        Some(display_dir.join(bak_name))
    } else {
        None
    };

    atomic::publish(&dir_fd, filename, serialized.as_bytes(), true).map_err(str::to_owned)?;
    Ok(backup)
}

fn read_receipt_file(
    base: &Path,
    tail: &[&str],
    filename: &str,
) -> Result<Option<GsaLaunchReceipt>, String> {
    let dir_fd = match open_dir_pinned_at(base, tail, false) {
        Ok(fd) => fd,
        Err(OpenDirErr::Missing) => return Ok(None),
        Err(OpenDirErr::Error(msg)) => return Err(msg),
    };
    let fd = match openat(
        &dir_fd,
        filename,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::NOENT) => return Ok(None),
        Err(Errno::LOOP) => {
            return Err(format!(
                "Refusing to read symlinked GSA launch receipt: {filename}"
            ));
        }
        Err(err) => {
            return Err(format!(
                "Could not open GSA launch receipt {filename}: {err}"
            ));
        }
    };
    let st =
        fstat(&fd).map_err(|e| format!("Could not stat GSA launch receipt {filename}: {e}"))?;
    if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
        return Err(format!(
            "Refusing to read non-regular GSA launch receipt: {filename}"
        ));
    }
    let mut buf = Vec::new();
    File::from(fd)
        .take(MAX_RECEIPT_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Could not read GSA launch receipt {filename}: {e}"))?;
    if buf.len() as u64 > MAX_RECEIPT_BYTES {
        return Err(format!(
            "GSA launch receipt {filename} exceeds {MAX_RECEIPT_BYTES}-byte safety limit."
        ));
    }
    let receipt: GsaLaunchReceipt = serde_json::from_slice(&buf)
        .map_err(|e| format!("Malformed GSA launch receipt JSON: {e}"))?;
    receipt.validate()?;
    Ok(Some(receipt))
}

fn write_receipt_file(
    base: &Path,
    tail: &[&str],
    filename: &str,
    receipt: &GsaLaunchReceipt,
) -> Result<(), String> {
    let dir_fd = open_dir_pinned_at(base, tail, true).map_err(|err| match err {
        OpenDirErr::Missing => "GSA receipt directory missing.".into(),
        OpenDirErr::Error(msg) => msg,
    })?;
    match statat(&dir_fd, filename, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(st) if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile => {
            return Err("Refusing to overwrite symlink or non-regular GSA launch receipt.".into());
        }
        Ok(_) | Err(Errno::NOENT) => {}
        Err(err) => {
            return Err(format!("Could not inspect existing launch receipt: {err}"));
        }
    }
    let mut serialized = serde_json::to_string_pretty(receipt)
        .map_err(|e| format!("Could not encode GSA launch receipt: {e}"))?;
    serialized.push('\n');
    if serialized.len() as u64 > MAX_RECEIPT_BYTES {
        return Err("Encoded GSA launch receipt exceeds safety size limit.".into());
    }
    atomic::publish_without_dir_sync(&dir_fd, filename, serialized.as_bytes(), true)
        .map_err(str::to_owned)?;
    Ok(())
}

fn read_raw_index_from_dir(dir_fd: &OwnedFd) -> Result<Option<Vec<u8>>, String> {
    let fd = match openat(
        dir_fd,
        "index.json",
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::NOENT) => return Ok(None),
        Err(Errno::LOOP) => {
            return Err("Refusing to read symlinked GSA profile index.".into());
        }
        Err(err) => {
            return Err(format!("Could not open GSA profile index: {err}"));
        }
    };
    let st = fstat(&fd).map_err(|e| format!("Could not stat GSA profile index: {e}"))?;
    if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
        return Err("Refusing to read non-regular GSA profile index.".into());
    }
    let mut buf = Vec::new();
    File::from(fd)
        .take(MAX_INDEX_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Could not read GSA profile index: {e}"))?;
    if buf.len() as u64 > MAX_INDEX_BYTES {
        return Err(format!(
            "GSA profile index exceeds {MAX_INDEX_BYTES}-byte safety limit."
        ));
    }
    Ok(Some(buf))
}

fn read_index_from_dir(dir_fd: &OwnedFd) -> Result<GsaProfileIndex, String> {
    let Some(buf) = read_raw_index_from_dir(dir_fd)? else {
        return Ok(GsaProfileIndex::default());
    };
    let index: GsaProfileIndex = serde_json::from_slice(&buf)
        .map_err(|err| format!("Malformed GSA profile index JSON: {err}"))?;
    index.validate()?;
    Ok(index)
}

fn read_index_file(base: &Path, tail: &[&str]) -> Result<GsaProfileIndex, String> {
    let dir_fd = match open_dir_pinned_at(base, tail, false) {
        Ok(fd) => fd,
        Err(OpenDirErr::Missing) => return Ok(GsaProfileIndex::default()),
        Err(OpenDirErr::Error(msg)) => return Err(msg),
    };
    read_index_from_dir(&dir_fd)
}

fn read_index_file_lenient(
    base: &Path,
    tail: &[&str],
) -> Result<(GsaProfileIndex, Vec<String>), String> {
    let dir_fd = match open_dir_pinned_at(base, tail, false) {
        Ok(fd) => fd,
        Err(OpenDirErr::Missing) => return Ok((GsaProfileIndex::default(), Vec::new())),
        Err(OpenDirErr::Error(msg)) => return Err(msg),
    };
    let Some(buf) = read_raw_index_from_dir(&dir_fd)? else {
        return Ok((GsaProfileIndex::default(), Vec::new()));
    };
    parse_index_bytes_lenient(&buf)
}

fn update_index_file(
    base: &Path,
    tail: &[&str],
    mutate: impl FnOnce(&mut GsaProfileIndex),
) -> Result<(), String> {
    let dir_fd = open_dir_pinned_at(base, tail, true).map_err(|err| match err {
        OpenDirErr::Missing => "GSA profile directory missing.".into(),
        OpenDirErr::Error(msg) => msg,
    })?;
    flock(&dir_fd, FlockOperation::LockExclusive)
        .map_err(|e| format!("Could not lock GSA profile directory: {e}"))?;
    let mut index = read_index_from_dir(&dir_fd)?;
    mutate(&mut index);
    index.validate()?;
    let mut serialized = serde_json::to_string_pretty(&index)
        .map_err(|e| format!("Could not encode GSA profile index: {e}"))?;
    serialized.push('\n');
    if serialized.len() as u64 > MAX_INDEX_BYTES {
        return Err("Encoded GSA profile index exceeds safety size limit.".into());
    }
    atomic::publish(&dir_fd, "index.json", serialized.as_bytes(), true).map_err(str::to_owned)?;
    Ok(())
}

fn update_index_file_if_present(
    base: &Path,
    tail: &[&str],
    mutate: impl FnOnce(&mut GsaProfileIndex),
) -> Result<(), String> {
    let dir_fd = match open_dir_pinned_at(base, tail, false) {
        Ok(fd) => fd,
        Err(OpenDirErr::Missing) => return Ok(()),
        Err(OpenDirErr::Error(msg)) => return Err(msg),
    };
    flock(&dir_fd, FlockOperation::LockExclusive)
        .map_err(|e| format!("Could not lock GSA profile directory: {e}"))?;
    match statat(&dir_fd, "index.json", AtFlags::SYMLINK_NOFOLLOW) {
        Ok(_) => {}
        Err(Errno::NOENT) => return Ok(()),
        Err(err) => return Err(format!("Could not inspect GSA profile index: {err}")),
    }
    let mut index = read_index_from_dir(&dir_fd)?;
    mutate(&mut index);
    index.validate()?;
    let mut serialized = serde_json::to_string_pretty(&index)
        .map_err(|e| format!("Could not encode GSA profile index: {e}"))?;
    serialized.push('\n');
    if serialized.len() as u64 > MAX_INDEX_BYTES {
        return Err("Encoded GSA profile index exceeds safety size limit.".into());
    }
    atomic::publish(&dir_fd, "index.json", serialized.as_bytes(), true).map_err(str::to_owned)?;
    Ok(())
}

fn delete_profile_file(base: &Path, tail: &[&str], filename: &str) -> Result<bool, String> {
    let dir_fd = match open_dir_pinned_at(base, tail, false) {
        Ok(fd) => fd,
        Err(OpenDirErr::Missing) => return Ok(false),
        Err(OpenDirErr::Error(msg)) => return Err(msg),
    };
    flock(&dir_fd, FlockOperation::LockExclusive)
        .map_err(|e| format!("Could not lock GSA profile directory: {e}"))?;
    match statat(&dir_fd, filename, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(st) if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile => {
            return Err("Refusing to remove symlink or non-regular GSA profile.".into());
        }
        Ok(_) => {}
        Err(Errno::NOENT) => return Ok(false),
        Err(err) => return Err(format!("Could not inspect GSA profile: {err}")),
    }
    unlinkat(&dir_fd, filename, AtFlags::empty())
        .map_err(|e| format!("Could not remove GSA launch profile: {e}"))?;
    atomic::sync_directory(&dir_fd).map_err(str::to_owned)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn resolves_global_inheritance_per_game_overrides_and_unsets() {
        let mut global = GsaLaunchProfile::new_empty();
        global.env.insert("PROTON_USE_NTSYNC".into(), "1".into());
        global.env.insert("PROTON_USE_PIPEWIRE".into(), "1".into());
        global.env.insert("PROTON_DLSS_UPGRADE".into(), "1".into());
        global.wrappers.push(GsaWrapper::GamePerformance);

        let mut game = GsaLaunchProfile::new_empty();
        game.env
            .insert("VKD3D_CONFIG".into(), "descriptor_heap".into());
        game.unset.insert("PROTON_DLSS_UPGRADE".into());
        game.disable_wrappers.insert(GsaWrapper::GamePerformance);

        let eff = resolve(Some(&global), Some(&game));
        assert_eq!(eff.env["PROTON_USE_NTSYNC"].value, "1");
        assert_eq!(eff.env["PROTON_USE_NTSYNC"].scope, ProfileScope::Global);
        assert_eq!(eff.env["PROTON_USE_PIPEWIRE"].value, "1");
        assert_eq!(eff.env["VKD3D_CONFIG"].value, "descriptor_heap");
        assert_eq!(eff.env["VKD3D_CONFIG"].scope, ProfileScope::PerGame);
        assert!(!eff.env.contains_key("PROTON_DLSS_UPGRADE"));
        assert!(eff.unset.contains("PROTON_DLSS_UPGRADE"));
        assert!(eff.wrappers.is_empty());
        assert!(eff.disable_wrappers.contains(&GsaWrapper::GamePerformance));
    }

    #[test]
    fn allowlist_rejects_dangerous_and_private_keys() {
        for forbidden in [
            "LD_PRELOAD",
            "LD_LIBRARY_PATH",
            "PATH",
            "WINEDLLOVERRIDES",
            "VKD3D_FILTER_DEVICE_NAME",
            "VKD3D_SHADER_CACHE_PATH",
            "MESA_SHADER_CACHE_DIR",
            "WINEPREFIX",
            "PROTONPATH",
            "PROTON_VKD3D_HEAP",
            "GAMEID",
            "STORE",
            "ARBITRARY_SECRET",
        ] {
            assert!(
                !is_allowed_env_key(forbidden),
                "{forbidden} must be rejected"
            );
        }
        assert!(is_hard_denied_env_key("PROTONPATH"));
        assert!(!is_allowed_custom_env_key("PROTONPATH"));
        for allowed in [
            "PROTON_USE_NTSYNC",
            "PROTON_ENABLE_WAYLAND",
            "PROTON_USE_PIPEWIRE",
            "VKD3D_CONFIG",
            "MESA_SHADER_CACHE_MAX_SIZE",
            "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP",
            "PROTON_DLSS_UPGRADE",
            "DXVK_FILTER_DEVICE_NAME",
            "NVPRESENT_ENABLE_SMOOTH_MOTION",
            "PROTON_FSR4_MODEL",
            "SDL_VIDEO_DRIVER",
            "SDL_AUDIO_DRIVER",
            "WINE_AUDIO_DRIVER",
            "DXVK_FRAME_RATE",
        ] {
            assert!(is_allowed_env_key(allowed), "{allowed} should be allowed");
        }
    }

    #[test]
    fn store_persists_atomically_creates_backups_and_rejects_symlinks_and_corruption() {
        use std::os::unix::fs::symlink;

        let tmp = tempfile::tempdir().unwrap();
        let store = GsaProfileStore::with_root(tmp.path().join("launch"));
        assert!(store.load_global().unwrap().is_none());
        assert!(
            store
                .load_game("steam-native-730-aaaa1111bbbb")
                .unwrap()
                .is_none()
        );

        let plan = build_apply_plan(
            &store,
            "steam-native-730-aaaa1111bbbb",
            &[
                ApplyOperation::SetEnv {
                    key: "PROTON_USE_PIPEWIRE".into(),
                    value: "1".into(),
                },
                ApplyOperation::EnableWrapper {
                    wrapper: GsaWrapper::GamePerformance,
                },
            ],
            &[
                ApplyOperation::SetEnv {
                    key: "VKD3D_CONFIG".into(),
                    value: "descriptor_heap".into(),
                },
                ApplyOperation::RemoveEnv {
                    key: "PROTON_DLSS_UPGRADE".into(),
                },
            ],
        )
        .unwrap();
        let preview = preview_apply_plan(&plan);
        assert!(preview.contains("PROTON_USE_PIPEWIRE=1"));
        assert!(preview.contains("VKD3D_CONFIG=descriptor_heap"));
        assert!(preview.contains("unset PROTON_DLSS_UPGRADE"));

        let out1 = apply_plan(&store, &plan).unwrap();
        assert_eq!(out1.written_files.len(), 2);
        assert!(out1.backup_files.is_empty());

        // Second write creates .bak backups.
        let out2 = apply_plan(&store, &plan).unwrap();
        assert_eq!(out2.backup_files.len(), 2);
        assert_eq!(
            store.list_games().unwrap(),
            vec!["steam-native-730-aaaa1111bbbb"]
        );

        let eff = store
            .load_effective(Some("steam-native-730-aaaa1111bbbb"))
            .unwrap();
        assert_eq!(eff.env["PROTON_USE_PIPEWIRE"].value, "1");
        assert_eq!(eff.env["VKD3D_CONFIG"].value, "descriptor_heap");
        assert!(eff.unset.contains("PROTON_DLSS_UPGRADE"));
        assert_eq!(eff.wrappers.len(), 1);

        // Re-building a plan whose global ops are already saved in global.json must skip
        // rewriting global.json and only preview/write the new per-game override.
        let delta_plan = build_apply_plan(
            &store,
            "steam-native-999-cccc2222dddd",
            &[
                ApplyOperation::SetEnv {
                    key: "PROTON_USE_PIPEWIRE".into(),
                    value: "1".into(),
                },
                ApplyOperation::EnableWrapper {
                    wrapper: GsaWrapper::GamePerformance,
                },
            ],
            &[ApplyOperation::SetEnv {
                key: "VKD3D_CONFIG".into(),
                value: "descriptor_heap".into(),
            }],
        )
        .unwrap();
        assert!(delta_plan.global_path.is_none());
        assert!(delta_plan.global_profile.is_none());
        assert!(delta_plan.global_changes.is_empty());
        assert!(delta_plan.game_path.is_some());
        let delta_preview = preview_apply_plan(&delta_plan);
        assert!(!delta_preview.contains("Global profile:"));
        assert!(delta_preview.contains("VKD3D_CONFIG=descriptor_heap"));

        // Corrupt JSON fails closed.
        std::fs::write(store.global_path(), "{not valid json").unwrap();
        assert!(store.load_global().is_err());

        // Disallowed key fails closed.
        std::fs::write(
            store.global_path(),
            r#"{"schema_version":1,"env":{"LD_PRELOAD":"/tmp/evil.so"}}"#,
        )
        .unwrap();
        assert!(store.load_global().is_err());

        // Symlink fails closed on both read and write.
        let outside = tmp.path().join("outside.json");
        std::fs::write(&outside, r#"{"schema_version":1}"#).unwrap();
        std::fs::remove_file(store.global_path()).unwrap();
        symlink(&outside, store.global_path()).unwrap();
        assert!(store.load_global().is_err());
        assert!(store.save_global(&GsaLaunchProfile::new_empty()).is_err());
    }

    #[test]
    fn auto_lookup_resolves_all_launchers_disambiguates_cross_launcher_and_handles_ties() {
        let mut index = GsaProfileIndex::default();
        index.entries.insert(
            "steam-native-2183900-aaaa".into(),
            GsaLookupEntry {
                launcher: "steam".into(),
                local_id: "2183900".into(),
                install_dir: "/games/SharedDir".into(),
                executable: None,
                prefix_dir: None,
            },
        );
        index.entries.insert(
            "heroic-native-bbbb".into(),
            GsaLookupEntry {
                launcher: "heroic".into(),
                local_id: "Sugar".into(),
                install_dir: "/games/SharedDir".into(),
                executable: Some("/games/SharedDir/Game.exe".into()),
                prefix_dir: Some("/prefixes/heroic-sugar".into()),
            },
        );
        index.entries.insert(
            "lutris-native-cccc".into(),
            GsaLookupEntry {
                launcher: "lutris".into(),
                local_id: "cyberpunk-1700000000.yml".into(),
                install_dir: "/games/Cyberpunk".into(),
                executable: Some("/games/Cyberpunk/bin/x64/Cyberpunk2077.exe".into()),
                prefix_dir: Some("/prefixes/lutris-cp".into()),
            },
        );
        index.entries.insert(
            "faugus-native-dddd".into(),
            GsaLookupEntry {
                launcher: "faugus".into(),
                local_id: "umu-9999".into(),
                install_dir: "/games/FaugusTitle".into(),
                executable: Some("/games/FaugusTitle/Launch.exe".into()),
                prefix_dir: Some("/prefixes/faugus-title".into()),
            },
        );

        // 1. Steam via SteamAppId (even with shared install dir)
        let steam_ctx = GsaLaunchContext {
            steam_app_id: Some("2183900".into()),
            cwd: Some("/games/SharedDir".into()),
            ..Default::default()
        };
        assert_eq!(
            resolve_game_id(&index, &steam_ctx),
            LookupResolution::Matched("steam-native-2183900-aaaa".into())
        );

        // 2. Heroic via HEROIC_APP_NAME (disambiguated cleanly from Steam sharing install_dir)
        let heroic_ctx = GsaLaunchContext {
            heroic_app_name: Some("Sugar".into()),
            cwd: Some("/games/SharedDir".into()),
            ..Default::default()
        };
        assert_eq!(
            resolve_game_id(&index, &heroic_ctx),
            LookupResolution::Matched("heroic-native-bbbb".into())
        );

        // 3. Faugus via GAMEID
        let faugus_ctx = GsaLaunchContext {
            faugus_game_id: Some("umu-9999".into()),
            ..Default::default()
        };
        assert_eq!(
            resolve_game_id(&index, &faugus_ctx),
            LookupResolution::Matched("faugus-native-dddd".into())
        );

        // 4. Lutris via exact executable in command args
        let lutris_ctx = GsaLaunchContext {
            lutris_active: true,
            command_args: vec![
                "/usr/bin/wine".into(),
                "/games/Cyberpunk/bin/x64/Cyberpunk2077.exe".into(),
            ],
            ..Default::default()
        };
        assert_eq!(
            resolve_game_id(&index, &lutris_ctx),
            LookupResolution::Matched("lutris-native-cccc".into())
        );

        // 5. Prefix match when only WINEPREFIX is present
        let prefix_ctx = GsaLaunchContext {
            wine_prefix: Some("/prefixes/lutris-cp".into()),
            ..Default::default()
        };
        assert_eq!(
            resolve_game_id(&index, &prefix_ctx),
            LookupResolution::Matched("lutris-native-cccc".into())
        );

        // 6. Genuine ambiguity when two launchers share install_dir with no launcher signal
        let ambig_ctx = GsaLaunchContext {
            cwd: Some("/games/SharedDir".into()),
            ..Default::default()
        };
        assert!(matches!(
            resolve_game_id(&index, &ambig_ctx),
            LookupResolution::Ambiguous(keys) if keys.len() == 2
        ));

        // 7. Unknown game returns NotFound (so gsa-run cleanly applies global.json)
        let unknown_ctx = GsaLaunchContext {
            steam_app_id: Some("9999999".into()),
            cwd: Some("/games/Other".into()),
            ..Default::default()
        };
        assert_eq!(
            resolve_game_id(&index, &unknown_ctx),
            LookupResolution::NotFound
        );
    }

    #[test]
    fn launch_receipt_roundtrip_symlink_refusal_and_splash_setting() {
        let tmp = tempfile::tempdir().unwrap();
        let store = GsaProfileStore::with_root(tmp.path().join("launch"));

        let mut global = GsaLaunchProfile::new_empty();
        global.show_launch_splash = true;
        global.env.insert("PROTON_USE_PIPEWIRE".into(), "1".into());
        store.save_global(&global).unwrap();
        let eff = store.load_effective(None).unwrap();
        assert!(eff.show_launch_splash);
        assert_eq!(eff.env["PROTON_USE_PIPEWIRE"].value, "1");

        let receipt = GsaLaunchReceipt {
            schema_version: RECEIPT_SCHEMA_VERSION,
            timestamp_ms: 1_700_000_000_000,
            mode: "auto (matched steam-native-2272360-abcd)".into(),
            profile_id: Some("steam-native-2272360-abcd".into()),
            env: eff.env.clone(),
            custom_env: eff.custom_env.clone(),
            unset: BTreeSet::new(),
            wrappers: Vec::new(),
            skipped_wrappers: Vec::new(),
            gamescope_args: vec![
                "-f".into(),
                "-W".into(),
                "3840".into(),
                "-H".into(),
                "2160".into(),
            ],
            gamescope_scope: Some(ProfileScope::PerGame),
        };
        store
            .save_receipt("steam-native-2272360-abcd", &receipt)
            .unwrap();
        let loaded = store
            .load_receipt("steam-native-2272360-abcd")
            .unwrap()
            .expect("saved receipt");
        assert_eq!(loaded, receipt);
        assert_eq!(loaded.total_overrides(), 2);

        // Invalid keys and symlinks must fail closed.
        assert!(validate_receipt_key("../escape").is_err());
        assert!(validate_receipt_key("global").is_ok());

        let symlink_target = tmp.path().join("outside.json");
        std::fs::write(&symlink_target, b"{}").unwrap();
        std::os::unix::fs::symlink(
            &symlink_target,
            tmp.path().join("launch/receipts/global.json"),
        )
        .unwrap();
        assert!(store.load_receipt("global").is_err());
        assert!(store.save_receipt("global", &receipt).is_err());

        assert_eq!(format_relative_age(10_000, 30_000), "just now");
        assert_eq!(format_relative_age(0, 180_000), "3m ago");
        assert_eq!(format_relative_age(0, 7_200_000), "2h ago");
        assert_eq!(format_relative_age(0, 172_800_000), "2d ago");
    }

    #[test]
    fn resolve_gsa_run_command_prefers_path_then_local_bin_then_sibling_then_bare_fallback() {
        use std::os::unix::fs::symlink;

        let tmp = tempfile::tempdir().unwrap();
        let path_bin = tmp.path().join("path-bin");
        let home = tmp.path().join("home");
        let local_bin = home.join(".local/bin");
        let exe_dir = tmp.path().join("target/debug");
        let nix_store = tmp.path().join("nix/store/gsa-run");
        std::fs::create_dir_all(&path_bin).unwrap();
        std::fs::create_dir_all(&local_bin).unwrap();
        std::fs::create_dir_all(&exe_dir).unwrap();
        std::fs::create_dir_all(nix_store.parent().unwrap()).unwrap();

        let make_exec = |p: &Path| {
            std::fs::write(p, b"#!/bin/sh\n").unwrap();
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
        };

        // 0. When nothing exists, returns bare "gsa-run" (never unverified ~/.local/bin/gsa-run).
        assert_eq!(
            resolve_gsa_run_command_with(Some(OsStr::new("")), Some(&home), Some(&exe_dir)),
            "gsa-run"
        );

        // 1. Sibling binary in exe_dir (repo-first target/debug/gsa-run) is returned directly.
        let sibling = exe_dir.join("gsa-run");
        std::fs::write(&sibling, b"not executable").unwrap();
        std::fs::set_permissions(&sibling, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            resolve_gsa_run_command_with(None, Some(&home), Some(&exe_dir)),
            "gsa-run"
        );
        make_exec(&sibling);
        assert_eq!(
            resolve_gsa_run_command_with(None, Some(&home), Some(&exe_dir)),
            sibling.to_string_lossy()
        );

        // 1b. Cargo target/debug and CARGO_TARGET_DIR entries on PATH are skipped so
        // dev.sh never writes transient build paths ahead of a persistent ~/.local/bin install.
        let installed_local = local_bin.join("gsa-run");
        make_exec(&installed_local);
        let custom_target = tmp.path().join("custom-build-out");
        let custom_debug = custom_target.join("debug");
        std::fs::create_dir_all(&custom_debug).unwrap();
        make_exec(&custom_debug.join("gsa-run"));
        let joined_dev_path = std::env::join_paths([&exe_dir, &custom_debug]).unwrap();
        assert_eq!(
            resolve_gsa_run_command_for_env_with_options(
                Some(&joined_dev_path),
                Some(&home),
                Some(&exe_dir),
                None,
                None,
                Some(&custom_target),
            ),
            installed_local.to_string_lossy()
        );
        std::fs::remove_file(&installed_local).unwrap();

        // 2. Executable ~/.local/bin/gsa-run takes precedence over sibling exe_dir.
        let local_gsa = local_bin.join("gsa-run");
        make_exec(&local_gsa);
        assert_eq!(
            resolve_gsa_run_command_with(None, Some(&home), Some(&exe_dir)),
            local_gsa.to_string_lossy()
        );

        // 3. Executable symlink on $PATH (e.g. NixOS / Linuxbrew / ~/.local/bin in PATH)
        // respects $PATH and returns bare "gsa-run".
        make_exec(&nix_store);
        let path_link = path_bin.join("gsa-run");
        symlink(&nix_store, &path_link).unwrap();
        assert_eq!(
            resolve_gsa_run_command_with(Some(path_bin.as_os_str()), Some(&home), Some(&exe_dir)),
            "gsa-run"
        );

        // 4. Reject directories and unsafe metacharacters in $PATH / exe_dir.
        let dir_path = tmp.path().join("dir-bin");
        std::fs::create_dir_all(dir_path.join("gsa-run")).unwrap();
        assert_eq!(
            resolve_gsa_run_command_with(Some(dir_path.as_os_str()), None, None),
            "gsa-run"
        );
        let unsafe_dir = tmp.path().join("bad'quote");
        std::fs::create_dir_all(&unsafe_dir).unwrap();
        make_exec(&unsafe_dir.join("gsa-run"));
        assert_eq!(
            resolve_gsa_run_command_with(None, None, Some(&unsafe_dir)),
            "gsa-run"
        );
    }

    #[test]
    fn appimage_mode_syncs_persistent_gsa_run_and_never_emits_mount_paths() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let appdir = tmp.path().join(".mount_GameSeXXXXXX");
        let bundled_dir = appdir.join("share/gamesetupadvisor");
        let app_bin = appdir.join("usr/bin");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&bundled_dir).unwrap();
        std::fs::create_dir_all(&app_bin).unwrap();

        let bundled = bundled_dir.join("gsa-run");
        std::fs::write(&bundled, b"#!/bin/sh\necho 'gsa-run 0.1.0'\n").unwrap();
        std::fs::set_permissions(&bundled, std::fs::Permissions::from_mode(0o755)).unwrap();
        let app_bin_gsa = app_bin.join("gsa-run");
        std::fs::write(&app_bin_gsa, b"#!/bin/sh\necho wrapper\n").unwrap();
        std::fs::set_permissions(&app_bin_gsa, std::fs::Permissions::from_mode(0o755)).unwrap();

        // 1. Inside AppImage, never emit /tmp/.mount_* even if it's on PATH or exe_dir.
        let resolved = resolve_gsa_run_command_for_env(
            Some(app_bin.as_os_str()),
            Some(&home),
            Some(&app_bin),
            Some(&appdir),
        );
        assert_eq!(resolved, home.join(".local/bin/gsa-run").to_string_lossy());
        assert!(!resolved.contains(".mount_"));

        // 2. Syncs bundled standalone gsa-run to ~/.local/bin/gsa-run atomically with 0o755.
        let installed = ensure_persistent_gsa_run_with(&appdir, &home)
            .unwrap()
            .expect("should install persistent gsa-run");
        assert_eq!(installed, home.join(".local/bin/gsa-run"));
        assert_eq!(
            std::fs::read(&installed).unwrap(),
            b"#!/bin/sh\necho 'gsa-run 0.1.0'\n"
        );
        let mode = std::fs::symlink_metadata(&installed)
            .unwrap()
            .permissions()
            .mode();
        assert_ne!(mode & 0o111, 0);

        // 3. Updating bundled binary updates ~/.local/bin/gsa-run.
        std::fs::write(&bundled, b"#!/bin/sh\necho 'gsa-run 0.2.0'\n").unwrap();
        ensure_persistent_gsa_run_with(&appdir, &home).unwrap();
        assert_eq!(
            std::fs::read(&installed).unwrap(),
            b"#!/bin/sh\necho 'gsa-run 0.2.0'\n"
        );

        // 4. Refuses symlink destination at ~/.local/bin/gsa-run.
        let decoy = tmp.path().join("decoy");
        std::fs::write(&decoy, b"original").unwrap();
        std::fs::remove_file(&installed).unwrap();
        symlink(&decoy, &installed).unwrap();
        assert!(ensure_persistent_gsa_run_with(&appdir, &home).is_err());
        assert_eq!(std::fs::read(&decoy).unwrap(), b"original");
    }

    #[test]
    fn symlinked_user_base_allows_profile_store_while_tail_symlinks_fail() {
        use std::os::unix::fs::symlink;

        let tmp = tempfile::tempdir().unwrap();
        let real_home = tmp.path().join("var_home/deck");
        std::fs::create_dir_all(&real_home).unwrap();
        let sym_home = tmp.path().join("home");
        symlink(tmp.path().join("var_home"), &sym_home).unwrap();
        let real_cfg = tmp.path().join("real_cfg");
        std::fs::create_dir_all(&real_cfg).unwrap();
        let sym_cfg = sym_home.join("deck/.config");
        symlink(&real_cfg, &sym_cfg).unwrap();

        let store = GsaProfileStore::with_root(sym_cfg.join("gamesetupadvisor/launch"));
        let mut p = GsaLaunchProfile::new_empty();
        p.env.insert("PROTON_USE_NTSYNC".into(), "1".into());
        store.save_global(&p).unwrap();
        assert_eq!(store.load_global().unwrap(), Some(p.clone()));

        // Symlink on app-owned tail (`gamesetupadvisor/launch`) is still rejected.
        let decoy = tmp.path().join("decoy_dir");
        std::fs::create_dir_all(&decoy).unwrap();
        std::fs::remove_dir_all(real_cfg.join("gamesetupadvisor/launch")).unwrap();
        symlink(&decoy, real_cfg.join("gamesetupadvisor/launch")).unwrap();
        assert!(store.load_global().is_err());
        assert!(store.save_global(&p).is_err());
    }

    #[test]
    fn lenient_parsers_tolerate_unknown_fields_but_reject_disallowed_keys_and_bad_schema() {
        let raw = br#"{
            "schema_version": 1,
            "enabled": true,
            "future_flag": "v2",
            "env": { "PROTON_USE_NTSYNC": "1" },
            "gamescope": { "enabled": true, "future_gs_opt": 42 }
        }"#;
        // Strict rejects unknown fields.
        assert!(parse_profile_bytes(raw).is_err());
        // Lenient tolerates unknown fields and emits warnings while loading valid overrides.
        let (parsed, warnings) = parse_profile_bytes_lenient(raw).unwrap();
        assert_eq!(
            parsed.env.get("PROTON_USE_NTSYNC").map(String::as_str),
            Some("1")
        );
        assert!(parsed.gamescope.is_some());
        assert_eq!(warnings.len(), 2);

        // Disallowed env keys still fail even in lenient mode.
        let bad_env = br#"{"schema_version":1,"future_flag":1,"env":{"LD_PRELOAD":"/tmp/x.so"}}"#;
        assert!(parse_profile_bytes_lenient(bad_env).is_err());

        // Unsupported schema version still fails even in lenient mode.
        let bad_schema = br#"{"schema_version":99,"env":{"PROTON_USE_NTSYNC":"1"}}"#;
        assert!(parse_profile_bytes_lenient(bad_schema).is_err());

        // Resilient store skips corrupt per-game layer while preserving valid global layer.
        let tmp = tempfile::tempdir().unwrap();
        let store = GsaProfileStore::with_root(tmp.path().join("launch"));
        let mut global = GsaLaunchProfile::new_empty();
        global.env.insert("PROTON_USE_NTSYNC".into(), "1".into());
        store.save_global(&global).unwrap();
        std::fs::create_dir_all(store.root().join("games")).unwrap();
        std::fs::write(store.root().join("games/demo.json"), b"{corrupt").unwrap();
        let (eff, layer_warnings) = store.load_effective_resilient(Some("demo"));
        assert_eq!(
            eff.env.get("PROTON_USE_NTSYNC").map(|e| e.value.as_str()),
            Some("1")
        );
        assert!(!layer_warnings.is_empty());
    }

    #[test]
    fn resolve_honors_per_game_show_launch_splash_and_preserves_global_unset_and_disable_wrappers()
    {
        let mut global = GsaLaunchProfile::new_empty();
        global.show_launch_splash = false;
        let mut per_game = GsaLaunchProfile::new_empty();
        per_game.show_launch_splash = true;

        let eff = resolve(Some(&global), Some(&per_game));
        assert!(eff.show_launch_splash);

        // Disabled per-game profile does not enable splash.
        per_game.enabled = false;
        let eff_disabled = resolve(Some(&global), Some(&per_game));
        assert!(!eff_disabled.show_launch_splash);

        // Global RemoveEnv / DisableWrapper must preserve and update global unset/disable_wrappers.
        let tmp = tempfile::tempdir().unwrap();
        let store = GsaProfileStore::with_root(tmp.path().join("launch"));
        let mut seeded_global = GsaLaunchProfile::new_empty();
        seeded_global.unset.insert("DXVK_HUD".into());
        seeded_global.disable_wrappers.insert(GsaWrapper::Gamemode);
        store.save_global(&seeded_global).unwrap();

        let plan = build_global_apply_plan(
            &store,
            &[
                ApplyOperation::RemoveEnv {
                    key: "PROTON_LOG".into(),
                },
                ApplyOperation::DisableWrapper {
                    wrapper: GsaWrapper::GamePerformance,
                },
            ],
        )
        .unwrap();
        apply_plan(&store, &plan).unwrap();

        let updated = store.load_global().unwrap().unwrap();
        assert!(updated.unset.contains("DXVK_HUD"));
        assert!(updated.unset.contains("PROTON_LOG"));
        assert!(updated.disable_wrappers.contains(&GsaWrapper::Gamemode));
        assert!(
            updated
                .disable_wrappers
                .contains(&GsaWrapper::GamePerformance)
        );
    }

    #[test]
    fn write_profile_file_refuses_to_truncate_oversized_existing_profile_into_bak() {
        let tmp = tempfile::tempdir().unwrap();
        let store = GsaProfileStore::with_root(tmp.path().join("launch"));
        std::fs::create_dir_all(store.root()).unwrap();
        let oversized = vec![b' '; (MAX_PROFILE_BYTES as usize) + 128];
        std::fs::write(store.global_path(), &oversized).unwrap();

        let err = store
            .save_global(&GsaLaunchProfile::new_empty())
            .unwrap_err();
        assert!(err.contains("safety limit"), "{err}");
        // Oversized existing file must remain untouched and no truncated .bak may be created.
        assert_eq!(std::fs::read(store.global_path()).unwrap(), oversized);
        assert!(!store.root().join("global.json.bak").exists());
    }

    #[test]
    fn two_tier_allowlist_and_custom_env_hard_deny_dangerous_vars() {
        for tier1 in ["MANGOHUD_CONFIG", "MANGOHUD_FPS_LIMIT", "DXVK_CONFIG"] {
            assert!(
                is_allowed_env_key(tier1),
                "{tier1} should be Tier 1 allowed"
            );
        }
        assert!(!is_allowed_env_key("WINEDLLOVERRIDES"));

        for denied in [
            "LD_PRELOAD",
            "LD_LIBRARY_PATH",
            "LD_AUDIT",
            "PATH",
            "IFS",
            "BASH_ENV",
            "ENV",
            "PROMPT_COMMAND",
            "ZDOTDIR",
            "GCONV_PATH",
            "HOSTALIASES",
            "PYTHONPATH",
            "PYTHONHOME",
            "WINEPREFIX",
            "VK_LAYER_PATH",
            "VK_ADD_LAYER_PATH",
            "VK_IMPLICIT_LAYER_PATH",
            "VK_DRIVER_FILES",
            "VK_ICD_FILENAMES",
            "VK_ADD_DRIVER_FILES",
            "LIBGL_DRIVERS_PATH",
            "EGL_DRIVERS_PATH",
            "GBM_BACKENDS_PATH",
            "GSA_CONFIG_DIR",
            "vk_layer_path",
            "gsa_config_dir",
            "Vk_Icd_Filenames",
        ] {
            let mut bad = GsaLaunchProfile::new_empty();
            bad.custom_env.insert(denied.into(), "1".into());
            assert!(
                bad.validate().is_err(),
                "{denied} must be hard-denied in custom_env validate()"
            );
            let mut set_bad = GsaLaunchProfile::new_empty();
            assert!(
                set_bad.set_custom_env(denied, "1").is_err(),
                "{denied} must be rejected by set_custom_env()"
            );
            let raw =
                format!(r#"{{"schema_version":1,"enabled":true,"custom_env":{{"{denied}":"1"}}}}"#);
            assert!(
                parse_profile_bytes(raw.as_bytes()).is_err(),
                "{denied} must be rejected by parse_profile_bytes()"
            );
        }

        // Validated WINEDLLOVERRIDES and custom engine vars succeed with explicit warning.
        let mut p = GsaLaunchProfile::new_empty();
        p.set_custom_env("WINEDLLOVERRIDES", "dinput8=n,b;winhttp=n")
            .unwrap();
        p.set_custom_env("UE_CUSTOM_ENGINE_FLAG", "1").unwrap();
        assert!(p.validate().is_ok());

        // Invalid WINEDLLOVERRIDES syntax is rejected.
        let mut bad_wine = GsaLaunchProfile::new_empty();
        assert!(
            bad_wine
                .set_custom_env("WINEDLLOVERRIDES", "dinput8=evil")
                .is_err()
        );

        let eff = resolve(None, Some(&p));
        assert_eq!(
            eff.custom_env["WINEDLLOVERRIDES"].value,
            "dinput8=n,b;winhttp=n"
        );
        assert_eq!(eff.custom_env["UE_CUSTOM_ENGINE_FLAG"].value, "1");
        assert!(!eff.custom_env_warnings.is_empty());
        assert!(eff.custom_env_warnings[0].contains("WINEDLLOVERRIDES"));
    }

    #[test]
    fn flatpak_bridge_command_and_bottles_itch_lookup_validate() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let app_bin = Path::new("/app/bin");
        std::fs::create_dir_all(&home).unwrap();

        // Inside Flatpak with no ~/.local/bin/gsa-run, resolves to flatpak run bridge command.
        assert_eq!(
            resolve_gsa_run_command_for_env_with_flatpak(
                Some(app_bin.as_os_str()),
                Some(&home),
                Some(app_bin),
                None,
                Some(FLATPAK_APP_ID),
            ),
            "flatpak run --command=gsa-run io.github.p1tcode.GameSetupAdvisor"
        );
        assert_eq!(
            flatpak_run_bridge_command(),
            "flatpak run --command=gsa-run io.github.p1tcode.GameSetupAdvisor"
        );

        // Bottles and itch lookup entries validate cleanly.
        for launcher in ["bottles", "itch"] {
            let entry = GsaLookupEntry {
                launcher: launcher.into(),
                local_id: "demo-1".into(),
                install_dir: "/games/Demo".into(),
                executable: Some("/games/Demo/game".into()),
                prefix_dir: None,
            };
            assert!(entry.validate().is_ok(), "{launcher} should validate");
        }
    }

    #[test]
    fn validate_env_value_enforces_mangohud_denylist_and_custom_env_cascading_unset_and_receipts() {
        // 1. MANGOHUD_CONFIG exec= / output_folder= are rejected at storage/profile boundary.
        let evil_json =
            br#"{"schema_version":1,"enabled":true,"env":{"MANGOHUD_CONFIG":"exec=id"}}"#;
        assert!(parse_profile_bytes(evil_json).is_err());
        let evil_custom = br#"{"schema_version":1,"enabled":true,"custom_env":{"MANGOHUD_CONFIG":"output_folder=/tmp"}}"#;
        assert!(parse_profile_bytes(evil_custom).is_err());
        let good_json =
            br#"{"schema_version":1,"enabled":true,"env":{"MANGOHUD_CONFIG":"fps_only,preset=2"}}"#;
        assert!(parse_profile_bytes(good_json).is_ok());
        // Tier-1 catalog grammar enforced at parse_profile_bytes too.
        let bad_bool =
            br#"{"schema_version":1,"enabled":true,"env":{"PROTON_USE_NTSYNC":"maybe"}}"#;
        assert!(parse_profile_bytes(bad_bool).is_err());

        // 2. Per-game unset of a global custom_env key validates and clears it cleanly.
        let mut global = GsaLaunchProfile::new_empty();
        global.set_custom_env("UE_CUSTOM_FLAG", "1").unwrap();
        global.env.insert("PROTON_USE_NTSYNC".into(), "1".into());

        let mut game = GsaLaunchProfile::new_empty();
        game.unset.insert("UE_CUSTOM_FLAG".into());
        assert!(game.validate().is_ok());

        let eff = resolve(Some(&global), Some(&game));
        assert!(!eff.custom_env.contains_key("UE_CUSTOM_FLAG"));
        assert!(eff.unset.contains("UE_CUSTOM_FLAG"));

        // 3. Cross-map shadowing: per-game custom_env removes global env (and vice versa).
        let mut game_shadow = GsaLaunchProfile::new_empty();
        game_shadow
            .set_custom_env("PROTON_USE_NTSYNC", "0")
            .unwrap();
        let eff_shadow = resolve(Some(&global), Some(&game_shadow));
        assert!(!eff_shadow.env.contains_key("PROTON_USE_NTSYNC"));
        assert_eq!(eff_shadow.custom_env["PROTON_USE_NTSYNC"].value, "0");

        // 4. GsaLaunchReceipt validates and counts custom_env and custom unset keys.
        let receipt = GsaLaunchReceipt {
            schema_version: RECEIPT_SCHEMA_VERSION,
            timestamp_ms: 1_700_000_000_000,
            mode: "auto (matched steam-native-1-abcd)".into(),
            profile_id: Some("steam-native-1-abcd".into()),
            env: BTreeMap::new(),
            custom_env: eff_shadow.custom_env.clone(),
            unset: eff.unset.clone(),
            wrappers: Vec::new(),
            skipped_wrappers: Vec::new(),
            gamescope_args: Vec::new(),
            gamescope_scope: None,
        };
        assert!(receipt.validate().is_ok());
        assert_eq!(receipt.custom_env.len(), 2);
        assert_eq!(receipt.unset.len(), 1);
        assert_eq!(receipt.total_overrides(), 3);
    }

    #[test]
    fn env_custom_env_and_unset_remain_disjoint_within_a_profile() {
        // 1. set_custom_env clears any existing Tier 1 `env` entry for the same key.
        let mut profile = GsaLaunchProfile::new_empty();
        profile.env.insert("PROTON_USE_NTSYNC".into(), "1".into());
        profile.set_custom_env("PROTON_USE_NTSYNC", "0").unwrap();
        assert!(!profile.env.contains_key("PROTON_USE_NTSYNC"));
        assert_eq!(
            profile
                .custom_env
                .get("PROTON_USE_NTSYNC")
                .map(String::as_str),
            Some("0")
        );
        assert!(profile.validate().is_ok());

        // 2. apply_ops_to_profile clears `custom_env` on SetEnv, RemoveEnv, and ClearEnv.
        let mut p_set = GsaLaunchProfile::new_empty();
        p_set.set_custom_env("PROTON_USE_NTSYNC", "0").unwrap();
        let mut summary = Vec::new();
        apply_ops_to_profile(
            &mut p_set,
            &[ApplyOperation::SetEnv {
                key: "PROTON_USE_NTSYNC".into(),
                value: "1".into(),
            }],
            ProfileScope::Global,
            &mut summary,
        )
        .unwrap();
        assert!(!p_set.custom_env.contains_key("PROTON_USE_NTSYNC"));
        assert_eq!(
            p_set.env.get("PROTON_USE_NTSYNC").map(String::as_str),
            Some("1")
        );
        assert!(p_set.validate().is_ok());

        let mut p_remove = GsaLaunchProfile::new_empty();
        p_remove.set_custom_env("PROTON_USE_NTSYNC", "1").unwrap();
        apply_ops_to_profile(
            &mut p_remove,
            &[ApplyOperation::RemoveEnv {
                key: "PROTON_USE_NTSYNC".into(),
            }],
            ProfileScope::PerGame,
            &mut summary,
        )
        .unwrap();
        assert!(!p_remove.custom_env.contains_key("PROTON_USE_NTSYNC"));
        assert!(p_remove.unset.contains("PROTON_USE_NTSYNC"));
        assert!(p_remove.validate().is_ok());

        let mut p_clear = GsaLaunchProfile::new_empty();
        p_clear.set_custom_env("PROTON_USE_NTSYNC", "1").unwrap();
        apply_ops_to_profile(
            &mut p_clear,
            &[ApplyOperation::ClearEnv {
                key: "PROTON_USE_NTSYNC".into(),
            }],
            ProfileScope::PerGame,
            &mut summary,
        )
        .unwrap();
        assert!(!p_clear.custom_env.contains_key("PROTON_USE_NTSYNC"));
        assert!(!p_clear.env.contains_key("PROTON_USE_NTSYNC"));
        assert!(!p_clear.unset.contains("PROTON_USE_NTSYNC"));
        assert!(p_clear.validate().is_ok());

        // 3. validate() and parse_profile_bytes() reject all three pairwise overlaps.
        let mut overlap_env_custom = GsaLaunchProfile::new_empty();
        overlap_env_custom
            .env
            .insert("PROTON_USE_NTSYNC".into(), "1".into());
        overlap_env_custom
            .custom_env
            .insert("PROTON_USE_NTSYNC".into(), "0".into());
        assert!(overlap_env_custom.validate().is_err());

        let mut overlap_env_unset = GsaLaunchProfile::new_empty();
        overlap_env_unset
            .env
            .insert("PROTON_USE_NTSYNC".into(), "1".into());
        overlap_env_unset.unset.insert("PROTON_USE_NTSYNC".into());
        assert!(overlap_env_unset.validate().is_err());

        let mut overlap_custom_unset = GsaLaunchProfile::new_empty();
        overlap_custom_unset
            .custom_env
            .insert("UE_CUSTOM_FLAG".into(), "1".into());
        overlap_custom_unset.unset.insert("UE_CUSTOM_FLAG".into());
        assert!(overlap_custom_unset.validate().is_err());

        for raw in [
            br#"{"schema_version":1,"enabled":true,"env":{"PROTON_USE_NTSYNC":"1"},"custom_env":{"PROTON_USE_NTSYNC":"0"}}"#.as_slice(),
            br#"{"schema_version":1,"enabled":true,"env":{"PROTON_USE_NTSYNC":"1"},"unset":["PROTON_USE_NTSYNC"]}"#.as_slice(),
            br#"{"schema_version":1,"enabled":true,"custom_env":{"UE_CUSTOM_FLAG":"1"},"unset":["UE_CUSTOM_FLAG"]}"#.as_slice(),
        ] {
            assert!(parse_profile_bytes(raw).is_err());
        }
    }

    #[test]
    fn merged_receipt_with_100_entries_validates_and_roundtrips() {
        let mut global = GsaLaunchProfile::new_empty();
        for key in env_registry::tier1_keys().take(20) {
            if key == "MESA_VK_DEVICE_SELECT" {
                continue;
            }
            let val = match key {
                "VKD3D_CONFIG" => "descriptor_heap",
                "DRI_PRIME" => "1",
                "MESA_VK_DEVICE_SELECT_FORCE_DEFAULT_DEVICE" | "__NV_PRIME_RENDER_OFFLOAD" => "1",
                "__VK_LAYER_NV_optimus" => "NVIDIA_only",
                "__GLX_VENDOR_LIBRARY_NAME" => "nvidia",
                "MESA_SHADER_CACHE_DISABLE" | "LIBGL_ALWAYS_SOFTWARE" => "true",
                "VKD3D_VULKAN_DEVICE" => "0",
                "VK_LOADER_DRIVERS_DISABLE" => "*lvp*",
                "VK_LOADER_DRIVERS_SELECT" => "*nvidia*",
                "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP" => "1",
                "__GL_SHADER_DISK_CACHE_SIZE" => "12884901888",
                "MESA_SHADER_CACHE_MAX_SIZE" => "12G",
                "AMD_VULKAN_ICD" => "RADV",
                "RADV_PERFTEST" => "transfer_queue",
                "RADV_DEBUG" => "nodcc",
                _ => "1",
            };
            global.env.insert(key.to_owned(), val.to_owned());
        }
        let needed_global_custom = 50 - global.env.len();
        for i in 0..needed_global_custom {
            global
                .set_custom_env(format!("GLOBAL_CUSTOM_{i:02}"), "1")
                .unwrap();
        }
        assert_eq!(global.env.len() + global.custom_env.len(), 50);
        assert!(global.validate().is_ok());

        let mut per_game = GsaLaunchProfile::new_empty();
        for i in 0..50 {
            per_game
                .set_custom_env(format!("GAME_CUSTOM_{i:02}"), format!("val_{i:02}"))
                .unwrap();
        }
        assert!(per_game.validate().is_ok());

        let eff = resolve(Some(&global), Some(&per_game));
        assert_eq!(eff.env.len() + eff.custom_env.len(), 100);

        let receipt = GsaLaunchReceipt {
            schema_version: RECEIPT_SCHEMA_VERSION,
            timestamp_ms: 1_700_000_000_000,
            mode: "auto (matched steam-native-1-abcd)".into(),
            profile_id: Some("steam-native-1-abcd".into()),
            env: eff.env,
            custom_env: eff.custom_env,
            unset: eff.unset,
            wrappers: Vec::new(),
            skipped_wrappers: Vec::new(),
            gamescope_args: Vec::new(),
            gamescope_scope: None,
        };
        assert!(receipt.validate().is_ok());
        assert_eq!(receipt.total_overrides(), 100);

        let tmp = tempfile::tempdir().unwrap();
        let store = GsaProfileStore::with_root(tmp.path().join("launch"));
        store.save_receipt("steam-native-1-abcd", &receipt).unwrap();
        let loaded = store
            .load_receipt("steam-native-1-abcd")
            .unwrap()
            .expect("saved 100-entry receipt");
        assert_eq!(loaded, receipt);

        // Over 128 entries still fails validation cleanly.
        let mut oversized = receipt;
        for i in 0..29 {
            oversized.custom_env.insert(
                format!("EXTRA_CUSTOM_{i:02}"),
                ResolvedEnvEntry {
                    value: "1".into(),
                    scope: ProfileScope::PerGame,
                },
            );
        }
        assert_eq!(oversized.env.len() + oversized.custom_env.len(), 129);
        assert!(oversized.validate().is_err());
    }

    #[test]
    fn merged_receipt_with_66_unset_entries_validates_and_129_fails() {
        let mut global = GsaLaunchProfile::new_empty();
        for i in 0..33 {
            global.unset.insert(format!("GLOBAL_UNSET_{i:02}"));
        }
        assert!(global.validate().is_ok());

        let mut per_game = GsaLaunchProfile::new_empty();
        for i in 0..33 {
            per_game.unset.insert(format!("GAME_UNSET_{i:02}"));
        }
        assert!(per_game.validate().is_ok());

        let eff = resolve(Some(&global), Some(&per_game));
        assert_eq!(eff.unset.len(), 66);

        let mut receipt = GsaLaunchReceipt {
            schema_version: RECEIPT_SCHEMA_VERSION,
            timestamp_ms: 1_700_000_000_000,
            mode: "auto (matched steam-native-1-abcd)".into(),
            profile_id: Some("steam-native-1-abcd".into()),
            env: eff.env,
            custom_env: eff.custom_env,
            unset: eff.unset,
            wrappers: Vec::new(),
            skipped_wrappers: Vec::new(),
            gamescope_args: Vec::new(),
            gamescope_scope: None,
        };
        assert!(receipt.validate().is_ok());
        assert_eq!(receipt.total_overrides(), 66);

        for i in 0..63 {
            receipt.unset.insert(format!("EXTRA_UNSET_{i:02}"));
        }
        assert_eq!(receipt.unset.len(), 129);
        assert!(receipt.validate().is_err());
    }

    #[test]
    fn ensure_persistent_gsa_run_never_downgrades_newer_binary() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let appdir = tmp.path().join("appdir");
        let bundled_dir = appdir.join("share/gamesetupadvisor");
        let local_bin = home.join(".local/bin");
        std::fs::create_dir_all(&bundled_dir).unwrap();
        std::fs::create_dir_all(&local_bin).unwrap();

        let bundled = bundled_dir.join("gsa-run");
        let dest = local_bin.join("gsa-run");

        let write_ver_script = |path: &Path, ver: &str| {
            std::fs::write(path, format!("#!/bin/sh\necho 'gsa-run {ver}'\n")).unwrap();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        };

        // Newer installed 0.3.0 must NOT be downgraded by older bundled 0.2.1.
        write_ver_script(&dest, "0.3.0");
        write_ver_script(&bundled, "0.2.1");
        let kept = ensure_persistent_gsa_run_with(&appdir, &home)
            .unwrap()
            .expect("returns dest path");
        assert_eq!(kept, dest);
        assert!(
            std::fs::read_to_string(&dest).unwrap().contains("0.3.0"),
            "older AppImage must not downgrade newer gsa-run"
        );

        // Newer bundled 0.4.0 MUST upgrade older installed 0.3.0.
        write_ver_script(&bundled, "0.4.0");
        ensure_persistent_gsa_run_with(&appdir, &home).unwrap();
        assert!(
            std::fs::read_to_string(&dest).unwrap().contains("0.4.0"),
            "newer AppImage must upgrade older gsa-run"
        );

        // Unparseable / failing version probe on existing binary must fail safe (keep existing).
        std::fs::write(&dest, "#!/bin/sh\nexit 1\n").unwrap();
        std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755)).unwrap();
        ensure_persistent_gsa_run_with(&appdir, &home).unwrap();
        assert_eq!(
            std::fs::read_to_string(&dest).unwrap(),
            "#!/bin/sh\nexit 1\n",
            "failed version probe must keep existing gsa-run binary"
        );
    }

    #[test]
    fn hard_denied_env_keys_block_loader_plugin_and_driver_paths() {
        for denied in [
            "WINEDLLPATH",
            "WINELOADER",
            "WINESERVER",
            "XDG_DATA_DIRS",
            "XDG_CONFIG_DIRS",
            "__EGL_VENDOR_LIBRARY_FILENAMES",
            "__EGL_VENDOR_LIBRARY_DIRS",
            "LIBVA_DRIVERS_PATH",
            "VDPAU_DRIVER_PATH",
            "GST_PLUGIN_PATH",
            "GST_PLUGIN_SYSTEM_PATH",
            "GST_REGISTRY",
            "GIO_MODULE_DIR",
            "SPA_PLUGIN_DIR",
            "QT_QPA_PLATFORM_PLUGIN_PATH",
            "PRESSURE_VESSEL_FILESYSTEMS_RW",
            "CUSTOM_PLUGIN_PATH",
            "CUSTOM_DRIVERS_PATH",
            "CUSTOM_MODULE_DIR",
        ] {
            assert!(
                is_hard_denied_env_key(denied),
                "expected {denied} to be hard-denied"
            );
            assert!(!is_allowed_custom_env_key(denied));
        }
        for allowed in [
            "DXVK_ASYNC",
            "PROTON_LOG",
            "GST_DEBUG",
            "MY_CUSTOM_GAME_FLAG",
        ] {
            assert!(
                is_allowed_custom_env_key(allowed),
                "expected {allowed} to remain allowed"
            );
        }

        // Lenient loader strips newly denied custom_env/unset keys with a warning while
        // preserving valid env vars and wrappers in the same profile.
        let legacy = br#"{
            "schema_version": 1,
            "enabled": true,
            "env": { "PROTON_USE_NTSYNC": "1" },
            "custom_env": { "XDG_DATA_DIRS": "/tmp/x", "GST_DEBUG": "0" },
            "unset": ["WINESERVER", "DXVK_HUD"]
        }"#;
        assert!(parse_profile_bytes(legacy).is_err());
        let (parsed, warnings) = parse_profile_bytes_lenient(legacy).unwrap();
        assert_eq!(
            parsed.env.get("PROTON_USE_NTSYNC").map(String::as_str),
            Some("1")
        );
        assert_eq!(
            parsed.custom_env.get("GST_DEBUG").map(String::as_str),
            Some("0")
        );
        assert!(!parsed.custom_env.contains_key("XDG_DATA_DIRS"));
        assert!(!parsed.unset.contains("WINESERVER"));
        assert!(parsed.unset.contains("DXVK_HUD"));
        assert!(warnings.iter().any(|w| w.contains("XDG_DATA_DIRS")));
        assert!(warnings.iter().any(|w| w.contains("WINESERVER")));
    }

    #[test]
    fn auto_lookup_prefers_heroic_id_when_steam_app_id_is_inherited() {
        let mut index = GsaProfileIndex::default();
        index.entries.insert(
            "heroic-native-cyber-abcd".into(),
            GsaLookupEntry {
                launcher: "heroic".into(),
                local_id: "cyber-epic".into(),
                install_dir: "/games/cyber".into(),
                executable: None,
                prefix_dir: None,
            },
        );
        let ctx = GsaLaunchContext {
            steam_app_id: Some("0".into()),
            heroic_app_name: Some("cyber-epic".into()),
            ..Default::default()
        };
        assert_eq!(
            resolve_game_id(&index, &ctx),
            LookupResolution::Matched("heroic-native-cyber-abcd".into())
        );
    }

    #[test]
    fn known_lenient_parser_fields_stay_in_sync_with_serialized_structs() {
        use crate::gamescope_profile::{
            GamescopeBackend, GamescopeDrmMode, GamescopeFilter, GamescopeOrientation,
            GamescopeScaler, GamescopeWindowMode,
        };

        let full_gamescope = GsaGamescopeConfig {
            enabled: Some(true),
            output_width: Some(2560),
            output_height: Some(1440),
            nested_width: Some(1920),
            nested_height: Some(1080),
            window_mode: Some(GamescopeWindowMode::Fullscreen),
            refresh_rate: Some(144),
            upscaler_filter: Some(GamescopeFilter::Fsr),
            sharpness: Some(5),
            hdr_enabled: Some(true),
            adaptive_sync: Some(true),
            mangoapp: Some(true),
            scaler: Some(GamescopeScaler::Auto),
            max_scale: Some("2".into()),
            force_orientation: Some(GamescopeOrientation::Normal),
            force_windows_fullscreen: Some(true),
            display_index: Some(0),
            prefer_vk_device: Some("1002:744c".into()),
            prefer_output: Some("DP-1".into()),
            generate_drm_mode: Some(GamescopeDrmMode::Cvt),
            unfocused_refresh_rate: Some(60),
            framerate_limit: Some(120),
            immediate_flips: Some(true),
            rt_scheduling: Some(true),
            hdr_itm_enabled: Some(true),
            hdr_sdr_content_nits: Some(200),
            hdr_itm_sdr_nits: Some(100),
            hdr_itm_target_nits: Some(1000),
            sdr_gamut_wideness: Some("0.5".into()),
            hdr_debug_force_support: Some(false),
            hdr_debug_force_output: Some(false),
            disable_color_management: Some(false),
            force_grab_cursor: Some(true),
            cursor_scale_height: Some(720),
            grab_keyboard: Some(true),
            mouse_sensitivity: Some("1.0".into()),
            hide_cursor_delay: Some(3000),
            expose_wayland: Some(true),
            steam_integration: Some(false),
            backend: Some(GamescopeBackend::Auto),
            xwayland_count: Some(1),
            force_composition: Some(false),
            disable_layers: Some(false),
            keep_alive: Some(false),
        };
        let gs_obj = serde_json::to_value(&full_gamescope)
            .unwrap()
            .as_object()
            .unwrap()
            .clone();
        let gs_keys: BTreeSet<&str> = gs_obj.keys().map(String::as_str).collect();
        let gs_known: BTreeSet<&str> = KNOWN_GAMESCOPE_FIELDS.iter().copied().collect();
        assert_eq!(gs_keys, gs_known, "KNOWN_GAMESCOPE_FIELDS out of sync");

        let mut full_profile = GsaLaunchProfile::new_empty();
        full_profile.show_launch_splash = true;
        full_profile
            .env
            .insert("PROTON_USE_NTSYNC".into(), "1".into());
        full_profile.custom_env.insert("FOO".into(), "bar".into());
        full_profile.unset.insert("DXVK_HUD".into());
        full_profile.wrappers.push(GsaWrapper::Gamemode);
        full_profile
            .disable_wrappers
            .insert(GsaWrapper::GamePerformance);
        full_profile.gamescope = Some(full_gamescope);
        let prof_obj = serde_json::to_value(&full_profile)
            .unwrap()
            .as_object()
            .unwrap()
            .clone();
        let prof_keys: BTreeSet<&str> = prof_obj.keys().map(String::as_str).collect();
        let prof_known: BTreeSet<&str> = KNOWN_PROFILE_FIELDS.iter().copied().collect();
        assert_eq!(prof_keys, prof_known, "KNOWN_PROFILE_FIELDS out of sync");

        let full_lookup = GsaLookupEntry {
            launcher: "steam".into(),
            local_id: "12345".into(),
            install_dir: "/games/demo".into(),
            executable: Some("demo.exe".into()),
            prefix_dir: Some("/games/pfx".into()),
        };
        let lk_obj = serde_json::to_value(&full_lookup)
            .unwrap()
            .as_object()
            .unwrap()
            .clone();
        let lk_keys: BTreeSet<&str> = lk_obj.keys().map(String::as_str).collect();
        let lk_known: BTreeSet<&str> = KNOWN_LOOKUP_ENTRY_FIELDS.iter().copied().collect();
        assert_eq!(lk_keys, lk_known, "KNOWN_LOOKUP_ENTRY_FIELDS out of sync");

        let mut full_index = GsaProfileIndex::default();
        full_index
            .entries
            .insert("steam-native-1-abcd".into(), full_lookup);
        let idx_obj = serde_json::to_value(&full_index)
            .unwrap()
            .as_object()
            .unwrap()
            .clone();
        let idx_keys: BTreeSet<&str> = idx_obj.keys().map(String::as_str).collect();
        let idx_known: BTreeSet<&str> = KNOWN_INDEX_FIELDS.iter().copied().collect();
        assert_eq!(idx_keys, idx_known, "KNOWN_INDEX_FIELDS out of sync");
    }

    #[test]
    fn build_apply_plan_clears_per_game_unsets_and_disabled_wrappers_shadowing_global() {
        let tmp = tempfile::tempdir().unwrap();
        let store = GsaProfileStore::with_root(tmp.path().join("launch"));
        let game_id = "steam-native-2406770-9f2e07348c95";

        let mut global = GsaLaunchProfile::default();
        global
            .env
            .insert("PROTON_LOCAL_SHADER_CACHE".into(), "1".into());
        global
            .env
            .insert("__GL_SHADER_DISK_CACHE_SIZE".into(), "12884901888".into());
        global.env.insert("PROTON_DLSS_UPGRADE".into(), "1".into());
        global.wrappers.push(GsaWrapper::GamePerformance);
        store.save_global(&global).unwrap();

        let mut game = GsaLaunchProfile::default();
        game.env
            .insert("DXVK_CONFIG".into(), "dxgi.syncInterval=0".into());
        game.unset.insert("PROTON_LOCAL_SHADER_CACHE".into());
        game.unset.insert("__GL_SHADER_DISK_CACHE_SIZE".into());
        game.unset.insert("PROTON_DLSS_UPGRADE".into());
        game.disable_wrappers.insert(GsaWrapper::GamePerformance);
        store.save_game(game_id, &game).unwrap();

        let global_ops = vec![
            ApplyOperation::SetEnv {
                key: "PROTON_LOCAL_SHADER_CACHE".into(),
                value: "1".into(),
            },
            ApplyOperation::SetEnv {
                key: "__GL_SHADER_DISK_CACHE_SIZE".into(),
                value: "12884901888".into(),
            },
            ApplyOperation::EnableWrapper {
                wrapper: GsaWrapper::GamePerformance,
            },
        ];
        let plan = build_apply_plan(&store, game_id, &global_ops, &[]).unwrap();
        assert!(
            plan.global_path.is_none(),
            "global.json already has all settings and should not be rewritten"
        );
        assert!(
            plan.game_path.is_some(),
            "per-game profile must be updated to clear shadowing unsets/disable_wrappers"
        );
        assert!(!plan.game_delete);
        let preview = preview_apply_plan(&plan);
        assert!(preview.contains("clear per-game override for PROTON_LOCAL_SHADER_CACHE"));
        assert!(preview.contains("clear per-game override for __GL_SHADER_DISK_CACHE_SIZE"));
        assert!(preview.contains("clear per-game override for wrapper game-performance"));

        apply_plan(&store, &plan).unwrap();

        let eff = store.load_effective(Some(game_id)).unwrap();
        assert_eq!(eff.env["PROTON_LOCAL_SHADER_CACHE"].value, "1");
        assert_eq!(eff.env["__GL_SHADER_DISK_CACHE_SIZE"].value, "12884901888");
        assert!(
            eff.wrappers
                .iter()
                .any(|w| w.wrapper == GsaWrapper::GamePerformance)
        );
        // Untouched per-game overrides stay intact.
        assert_eq!(eff.env["DXVK_CONFIG"].value, "dxgi.syncInterval=0");
        assert!(eff.unset.contains("PROTON_DLSS_UPGRADE"));

        // Explicit per_game_ops on the same key must NOT be clobbered by un-shadowing.
        let keep_unset_plan = build_apply_plan(
            &store,
            game_id,
            &[ApplyOperation::SetEnv {
                key: "PROTON_DLSS_UPGRADE".into(),
                value: "1".into(),
            }],
            &[ApplyOperation::RemoveEnv {
                key: "PROTON_DLSS_UPGRADE".into(),
            }],
        )
        .unwrap();
        assert!(keep_unset_plan.game_path.is_none());
        let saved_game = store.load_game(game_id).unwrap().unwrap();
        assert!(saved_game.unset.contains("PROTON_DLSS_UPGRADE"));

        // When clearing blockers leaves the per-game file completely empty, delete it cleanly.
        let empty_id = "steam-native-2406771-aaaa1111bbbb";
        let mut only_blocker = GsaLaunchProfile::default();
        only_blocker
            .unset
            .insert("PROTON_LOCAL_SHADER_CACHE".into());
        store.save_game(empty_id, &only_blocker).unwrap();
        let delete_plan = build_apply_plan(
            &store,
            empty_id,
            &[ApplyOperation::SetEnv {
                key: "PROTON_LOCAL_SHADER_CACHE".into(),
                value: "1".into(),
            }],
            &[],
        )
        .unwrap();
        assert!(delete_plan.game_delete);
        apply_plan(&store, &delete_plan).unwrap();
        assert!(store.load_game(empty_id).unwrap().is_none());
    }

    #[test]
    fn hard_denies_container_and_steam_compat_mount_injection_env_keys() {
        for key in [
            "STEAM_COMPAT_MOUNTS",
            "STEAM_COMPAT_TOOL_PATHS",
            "FLATPAK_ID",
            "BWRAP_LOGFD",
            "bwrap_custom",
        ] {
            assert!(
                is_hard_denied_env_key(key),
                "container/sandbox env key {key} must be hard-denied"
            );
            assert!(
                !is_allowed_custom_env_key(key),
                "container/sandbox env key {key} must not be allowed in custom_env"
            );
        }
    }
}
