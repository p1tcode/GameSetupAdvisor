//! Canonical environment-variable registry and literal validators shared by
//! `gsa-launch`, `gsa-run`, `gsa-collect`, `gsa-core`, and `gsa-advice`.
//!
//! Driven by `data/knowledge/env_vars.toml` via compile-time `build.rs` codegen.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvTier {
    Tier1,
    CollectOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvScope {
    Graphics,
    Proton,
    Nvapi,
    Pacing,
    Wine,
    Wsi,
    Overlay,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvVarEntry {
    pub key: &'static str,
    pub tier: EnvTier,
    pub scope: EnvScope,
    pub windows_only: bool,
    pub private_path: bool,
    pub advice_key: bool,
    pub nvapi: bool,
    pub conflict_group: Option<&'static str>,
    pub grammar: &'static str,
    pub default_value: Option<&'static str>,
}

include!(concat!(env!("OUT_DIR"), "/env_registry_gen.rs"));

pub fn registry() -> &'static [EnvVarEntry] {
    REGISTRY
}

pub fn find_var(key: &str) -> Option<&'static EnvVarEntry> {
    registry().iter().find(|entry| entry.key == key)
}

pub fn windows_only_keys() -> impl Iterator<Item = &'static str> {
    registry()
        .iter()
        .filter(|entry| entry.windows_only)
        .map(|entry| entry.key)
}

pub fn tier1_keys() -> impl Iterator<Item = &'static str> {
    registry()
        .iter()
        .filter(|entry| entry.tier == EnvTier::Tier1 && !entry.private_path)
        .map(|entry| entry.key)
}

pub fn conflict_group_for(key: &str) -> Option<&'static str> {
    find_var(key).and_then(|entry| entry.conflict_group)
}

pub fn is_windows_only_key(key: &str) -> bool {
    find_var(key).is_some_and(|entry| entry.windows_only)
}

/// Documented upstream VKD3D-Proton `VKD3D_CONFIG` token allowlist (including 3.2+ tokens).
pub const VKD3D_CONFIG_TOKENS: &[&str] = &[
    "breadcrumbs",
    "descriptor_heap",
    "descriptor_heap_robustness",
    "dxr",
    "dxr11",
    "dxr12",
    "force_host_cached",
    "force_raw_va_cbv",
    "force_static_cbv",
    "no_descriptor_heap",
    "no_gpu_upload_heap",
    "no_invariant_position",
    "no_staggered_submit",
    "no_upload_hvv",
    "nodxr",
    "pipeline_library_app_cache",
    "single_queue",
    "small_vram_rebar",
    "upload_hvv",
];

pub fn is_vkd3d_token(token: &str) -> bool {
    VKD3D_CONFIG_TOKENS.contains(&token)
}

/// Supported independent flags only; unknown tokens remain present without raw text.
pub fn vkd3d_config_tokens(raw: &str) -> Option<Vec<&str>> {
    if raw.len() > 256 || raw.split(',').count() > 16 {
        return None;
    }
    if raw.is_empty() {
        return Some(Vec::new());
    }
    let mut tokens: Vec<_> = raw.split(',').collect();
    if !tokens.iter().all(|v| is_vkd3d_token(v)) {
        return None;
    }
    tokens.sort_unstable();
    tokens.dedup();
    Some(tokens)
}

/// Documented upstream VKD3D-Proton `VKD3D_SWAPCHAIN_PRESENT_MODE` values.
pub const VKD3D_SWAPCHAIN_PRESENT_MODES: &[(&str, &str)] = &[
    ("IMMEDIATE", "Immediate (VSync off)"),
    ("MAILBOX", "Mailbox (triple-buffered)"),
    ("FIFO", "FIFO (VSync on)"),
    ("FIFO_RELAXED", "FIFO Relaxed (adaptive VSync)"),
    ("FIFO_LATEST_READY", "FIFO Latest Ready"),
];

pub fn vkd3d_swapchain_present_mode(raw: &str) -> Option<&'static str> {
    let trimmed = raw.trim();
    VKD3D_SWAPCHAIN_PRESENT_MODES
        .iter()
        .find(|(val, _)| val.eq_ignore_ascii_case(trimmed))
        .map(|(val, _)| *val)
}

pub fn graphics_key_private_path(name: &str) -> Option<bool> {
    find_var(name)
        .filter(|e| e.scope == EnvScope::Graphics)
        .map(|e| e.private_path)
}

pub fn is_proton_key(name: &str) -> bool {
    find_var(name).is_some_and(|e| e.scope == EnvScope::Proton)
}

pub fn is_nvapi_key(key: &str) -> bool {
    find_var(key).is_some_and(|e| e.nvapi)
}

pub fn is_advice_key(key: &str) -> bool {
    find_var(key).is_some_and(|e| e.advice_key)
}

fn hex(text: &str, digits: usize) -> bool {
    text.len() == digits && text.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_positive_float_bounded(raw: &str, min: f64, max: f64) -> bool {
    !raw.is_empty()
        && raw.len() <= 12
        && raw.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && raw
            .parse::<f64>()
            .is_ok_and(|n| n.is_finite() && n >= min && n <= max)
}

pub fn is_dxvk_hud_token(token: &str) -> bool {
    if matches!(
        token,
        "0" | "1"
            | "full"
            | "fps"
            | "frametimes"
            | "submissions"
            | "drawcalls"
            | "pipelines"
            | "descriptors"
            | "memory"
            | "allocations"
            | "gpuload"
            | "version"
            | "api"
            | "cs"
            | "compiler"
            | "samplers"
    ) {
        return true;
    }
    if let Some(scale) = token.strip_prefix("scale=") {
        return is_positive_float_bounded(scale, 0.1, 10.0);
    }
    if let Some(opacity) = token.strip_prefix("opacity=") {
        return is_positive_float_bounded(opacity, 0.0, 1.0);
    }
    false
}

/// Validate a safe `DXVK_CONFIG` value (`key=value` items separated by `;` or `,`).
pub fn validate_dxvk_config(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 512 {
        return Err("DXVK_CONFIG must be 1..=512 bytes.".into());
    }
    if trimmed.chars().any(|c| c.is_control() || c == '\0') {
        return Err("DXVK_CONFIG contains invalid control characters.".into());
    }
    let mut normalized = Vec::new();
    for part in trimmed.split([';', ',']) {
        let entry = part.trim();
        if entry.is_empty() {
            continue;
        }
        let Some((k, v)) = entry.split_once('=') else {
            return Err(format!("DXVK_CONFIG entry '{entry}' must use key=value."));
        };
        let key = k.trim();
        let val = v.trim();
        let valid_key = !key.is_empty()
            && key.len() <= 64
            && key.contains('.')
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_'));
        let valid_val = !val.is_empty()
            && val.len() <= 64
            && val
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'));
        if !valid_key || !valid_val {
            return Err(format!("Unsupported DXVK_CONFIG entry '{entry}'."));
        }
        let item = format!("{key}={val}");
        if !normalized.contains(&item) {
            normalized.push(item);
        }
        if normalized.len() > 32 {
            return Err("DXVK_CONFIG exceeds maximum of 32 entries.".into());
        }
    }
    if normalized.is_empty() {
        return Err("Select or enter at least one DXVK_CONFIG option.".into());
    }
    Ok(normalized.join(";"))
}

/// Validate a safe `MANGOHUD_CONFIG` value (comma-separated flags / `key=value`, excluding paths).
pub fn validate_mangohud_config(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 512 {
        return Err("MANGOHUD_CONFIG must be 1..=512 bytes.".into());
    }
    if trimmed.chars().any(|c| c.is_control() || c == '\0') {
        return Err("MANGOHUD_CONFIG contains invalid control characters.".into());
    }
    let mut normalized = Vec::new();
    for part in trimmed.split(',') {
        let entry = part.trim();
        if entry.is_empty() {
            continue;
        }
        let (key, val_opt) = match entry.split_once('=') {
            Some((k, v)) => (k.trim(), Some(v.trim())),
            None => (entry, None),
        };
        let lower_key = key.to_ascii_lowercase();
        if matches!(
            lower_key.as_str(),
            "output_folder" | "output_file" | "log_dir" | "exec" | "control"
        ) {
            return Err(format!(
                "MANGOHUD_CONFIG option '{key}' is not permitted for safety."
            ));
        }
        let valid_key = !key.is_empty()
            && key.len() <= 48
            && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        let valid_val = val_opt.is_none_or(|val| {
            !val.is_empty()
                && val.len() <= 48
                && val
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b':'))
        });
        if !valid_key || !valid_val {
            return Err(format!("Unsupported MANGOHUD_CONFIG entry '{entry}'."));
        }
        let item = match val_opt {
            Some(v) => format!("{key}={v}"),
            None => key.to_owned(),
        };
        if !normalized.contains(&item) {
            normalized.push(item);
        }
        if normalized.len() > 48 {
            return Err("MANGOHUD_CONFIG exceeds maximum of 48 entries.".into());
        }
    }
    if normalized.is_empty() {
        return Err("Select or enter at least one MANGOHUD_CONFIG option.".into());
    }
    Ok(normalized.join(","))
}

/// Validate `WINE_CPU_TOPOLOGY` (`<count>:<cpu_list>`, e.g. `8:0,1,2,3,4,5,6,7` or `8:0-7`).
pub fn validate_wine_cpu_topology(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 512 {
        return Err("WINE_CPU_TOPOLOGY must be 1..=512 bytes.".into());
    }
    let Some((count_str, cpus_str)) = trimmed.split_once(':') else {
        return Err(
            "WINE_CPU_TOPOLOGY must use <count>:<cpu_list> (e.g. 8:0,1,2,3,4,5,6,7).".into(),
        );
    };
    let count: u16 = count_str
        .trim()
        .parse()
        .ok()
        .filter(|&n| (1..=256).contains(&n))
        .ok_or_else(|| "WINE_CPU_TOPOLOGY CPU count must be 1..=256.".to_owned())?;
    let cpus = cpus_str.trim();
    if cpus.is_empty() {
        return Err("WINE_CPU_TOPOLOGY must list at least one logical CPU.".into());
    }
    let mut expanded = Vec::new();
    for part in cpus.split(',') {
        let part = part.trim();
        if let Some((start_s, end_s)) = part.split_once('-') {
            let start: u16 = start_s
                .parse()
                .ok()
                .filter(|&n| n < 1024)
                .ok_or_else(|| format!("Invalid CPU range start '{start_s}'."))?;
            let end: u16 = end_s
                .parse()
                .ok()
                .filter(|&n| n < 1024 && n >= start)
                .ok_or_else(|| format!("Invalid CPU range end '{end_s}'."))?;
            if end - start >= 256 {
                return Err("WINE_CPU_TOPOLOGY range exceeds 256 CPUs.".into());
            }
            for cpu in start..=end {
                expanded.push(cpu);
            }
        } else {
            let cpu: u16 = part
                .parse()
                .ok()
                .filter(|&n| n < 1024)
                .ok_or_else(|| format!("Invalid CPU index '{part}'."))?;
            expanded.push(cpu);
        }
    }
    if expanded.len() != usize::from(count) {
        return Err(format!(
            "WINE_CPU_TOPOLOGY count ({count}) must match the listed CPU count ({}).",
            expanded.len()
        ));
    }
    let list = expanded
        .into_iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let formatted = format!("{count}:{list}");
    if formatted.len() > 512 {
        return Err("WINE_CPU_TOPOLOGY expanded value exceeds 512 bytes.".into());
    }
    Ok(formatted)
}

// A closed vocabulary preserves useful common filters without exporting arbitrary
// manifest filenames. Unknown filters still remain present and withhold advice.
pub fn driver_filter(raw: &str) -> Option<String> {
    if raw.len() > 256 || raw.split(',').count() > 16 {
        return None;
    }
    let safe = raw.is_empty()
        || raw.split(',').all(|part| {
            matches!(
                part.to_ascii_lowercase().as_str(),
                "*" | "*.json"
                    | "*nvidia*"
                    | "*radeon*"
                    | "*intel*"
                    | "*amd*"
                    | "*lvp*"
                    | "*nouveau*"
                    | "*virtio*"
                    | "nvidia_icd.json"
                    | "radeon_icd.x86_64.json"
                    | "radeon_icd.i686.json"
                    | "intel_icd.x86_64.json"
                    | "intel_icd.i686.json"
                    | "intel_hasvk_icd.x86_64.json"
                    | "intel_hasvk_icd.i686.json"
                    | "lvp_icd.x86_64.json"
                    | "lvp_icd.i686.json"
            )
        });
    safe.then(|| raw.to_owned())
}

/// Validate `"0"`, `"1"`, `"latest"`, or `v?<digits>(.<digits>)*` upscaler version pin.
pub fn is_upscaler_version_pin(value: &str) -> bool {
    if value.eq_ignore_ascii_case("latest") {
        return true;
    }
    let trimmed = value.strip_prefix('v').unwrap_or(value);
    !trimmed.is_empty()
        && trimmed.len() <= 24
        && trimmed != "00"
        && trimmed
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// Validate and normalize an upscaler toggle or version pin (`0`, `1`, `latest`, or `v?<digits>(.<digits>)*`).
pub fn validate_bool_or_version_pin(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if matches!(trimmed, "0" | "1") {
        return Ok(trimmed.to_owned());
    }
    if trimmed.eq_ignore_ascii_case("latest") {
        return Ok("latest".to_owned());
    }
    if is_upscaler_version_pin(trimmed) {
        return Ok(trimmed.to_owned());
    }
    Err("Must be 0, 1, latest, or a numeric version pin (e.g. 310.2.1 or v4.0.2).".into())
}

/// Validate a bounded safe device-name substring for `DXVK_FILTER_DEVICE_NAME` (`1..=64` printable ASCII,
/// no control or shell metacharacters).
pub fn validate_safe_device_name(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err("DXVK_FILTER_DEVICE_NAME must be 1..=64 bytes.".into());
    }
    let valid = trimmed.bytes().all(|b| {
        b.is_ascii_alphanumeric() || matches!(b, b' ' | b'-' | b'_' | b'.' | b':' | b'(' | b')')
    });
    if !valid {
        return Err(
            "DXVK_FILTER_DEVICE_NAME must contain only printable ASCII device characters (letters, digits, spaces, - _ . : ( ))."
                .into(),
        );
    }
    Ok(trimmed.to_owned())
}

/// Validate a single display connector/output name (e.g. `DP-1`, `HDMI-A-1`, `eDP-1`).
pub fn validate_connector_name(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 32 {
        return Err("Display connector name must be 1..=32 bytes (e.g. DP-1, HDMI-A-1).".into());
    }
    let bytes = trimmed.as_bytes();
    if !bytes[0].is_ascii_alphanumeric()
        || !bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(
            "Display connector name must use only letters, digits, '-', '_', or '.'.".into(),
        );
    }
    Ok(trimmed.to_owned())
}

/// Validate a Gamescope `-O` / `--prefer-output` connector preference list (`DP-1` or `DP-1,HDMI-A-1`).
pub fn is_valid_gamescope_output_list(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return false;
    }
    let parts: Vec<_> = trimmed.split(',').collect();
    if parts.len() > 8 {
        return false;
    }
    parts
        .into_iter()
        .all(|part| !part.is_empty() && validate_connector_name(part).is_ok())
}

/// Validate `WINEDEBUG` channel specification (e.g. `-all`, `err+all`, `+fps,-d3d`).
pub fn validate_winedebug(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return Err("WINEDEBUG must be 1..=128 bytes (e.g. -all, err+all).".into());
    }
    let mut normalized = Vec::new();
    for part in trimmed.split(',') {
        let tok = part.trim();
        if tok.is_empty() {
            continue;
        }
        let valid = tok.len() <= 48
            && tok
                .as_bytes()
                .first()
                .is_some_and(|b| b.is_ascii_alphabetic() || matches!(b, b'+' | b'-'))
            && tok
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'_'));
        if !valid {
            return Err(format!("Unsupported WINEDEBUG token '{tok}'."));
        }
        if !normalized.contains(&tok) {
            normalized.push(tok);
        }
        if normalized.len() > 16 {
            return Err("WINEDEBUG exceeds maximum of 16 tokens.".into());
        }
    }
    if normalized.is_empty() {
        return Err("Enter at least one WINEDEBUG channel (e.g. -all).".into());
    }
    Ok(normalized.join(","))
}

/// Validate `VKD3D_DISABLE_EXTENSIONS` (comma-separated `VK_*` extension names).
pub fn validate_vk_extensions(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 256 {
        return Err("VKD3D_DISABLE_EXTENSIONS must be 1..=256 bytes.".into());
    }
    let mut normalized = Vec::new();
    for part in trimmed.split(',') {
        let tok = part.trim();
        if tok.is_empty() {
            continue;
        }
        let valid = tok.starts_with("VK_")
            && (4..=64).contains(&tok.len())
            && tok.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        if !valid {
            return Err(format!(
                "Unsupported Vulkan extension '{tok}' (expected VK_* identifier)."
            ));
        }
        if !normalized.contains(&tok) {
            normalized.push(tok);
        }
        if normalized.len() > 16 {
            return Err("VKD3D_DISABLE_EXTENSIONS exceeds maximum of 16 extensions.".into());
        }
    }
    if normalized.is_empty() {
        return Err(
            "Enter at least one Vulkan extension name (e.g. VK_KHR_ray_tracing_pipeline).".into(),
        );
    }
    Ok(normalized.join(","))
}

/// Validate `DXVK_NVAPI_DRS_SETTINGS` (comma-separated `key=value` NVIDIA DRS overrides).
pub fn validate_drs_settings(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 256 {
        return Err("DXVK_NVAPI_DRS_SETTINGS must be 1..=256 bytes.".into());
    }
    if trimmed.chars().any(|c| c.is_control() || c == '\0') {
        return Err("DXVK_NVAPI_DRS_SETTINGS contains invalid control characters.".into());
    }
    let mut normalized = Vec::new();
    for part in trimmed.split([',', ';']) {
        let entry = part.trim();
        if entry.is_empty() {
            continue;
        }
        let Some((k, v)) = entry.split_once('=') else {
            return Err(format!(
                "DXVK_NVAPI_DRS_SETTINGS entry '{entry}' must use key=value."
            ));
        };
        let key = k.trim();
        let val = v.trim();
        let valid_key = !key.is_empty()
            && key.len() <= 64
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.'));
        let valid_val = !val.is_empty()
            && val.len() <= 64
            && val
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b'+'));
        if !valid_key || !valid_val {
            return Err(format!(
                "Unsupported DXVK_NVAPI_DRS_SETTINGS entry '{entry}'."
            ));
        }
        let item = format!("{key}={val}");
        if !normalized.contains(&item) {
            normalized.push(item);
        }
        if normalized.len() > 16 {
            return Err("DXVK_NVAPI_DRS_SETTINGS exceeds maximum of 16 entries.".into());
        }
    }
    if normalized.is_empty() {
        return Err("Enter at least one DXVK_NVAPI_DRS_SETTINGS key=value pair.".into());
    }
    Ok(normalized.join(","))
}

/// Validate `NVPRESENT_QUEUE_FAMILY` (`graphics`, `compute`, `transfer`, or `0..=15`).
pub fn validate_nvpresent_queue_family(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if let Some(canon) = ["graphics", "compute", "transfer"]
        .into_iter()
        .find(|v| v.eq_ignore_ascii_case(trimmed))
    {
        return Ok(canon.to_owned());
    }
    if !trimmed.is_empty()
        && trimmed.len() <= 2
        && trimmed.bytes().all(|b| b.is_ascii_digit())
        && trimmed.parse::<u8>().is_ok_and(|n| n <= 15)
    {
        return Ok(trimmed.to_owned());
    }
    Err("NVPRESENT_QUEUE_FAMILY must be graphics, compute, transfer, or 0..=15.".into())
}

pub fn mesa_vk_wsi_present_mode(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "fifo" => Some("fifo"),
        "fifo_relaxed" => Some("fifo_relaxed"),
        "mailbox" => Some("mailbox"),
        "immediate" => Some("immediate"),
        _ => None,
    }
}

pub fn proton_fsr4_model(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "fp8" => Some("fp8"),
        "int8" => Some("int8"),
        "int8_lite" => Some("int8_lite"),
        "int8_rdna2" => Some("int8_rdna2"),
        _ => None,
    }
}

pub fn vkd3d_feature_level(raw: &str) -> Option<&'static str> {
    match raw.trim() {
        "12_2" => Some("12_2"),
        "12_1" => Some("12_1"),
        "12_0" => Some("12_0"),
        "11_1" => Some("11_1"),
        "11_0" => Some("11_0"),
        _ => None,
    }
}

pub fn wine_audio_driver(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "pipewire" => Some("pipewire"),
        "pulse" => Some("pulse"),
        "alsa" => Some("alsa"),
        "pipewire,pulse,alsa" => Some("pipewire,pulse,alsa"),
        _ => None,
    }
}

pub fn sdl_video_driver(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "wayland" => Some("wayland"),
        "x11" => Some("x11"),
        "wayland,x11" => Some("wayland,x11"),
        _ => None,
    }
}

pub fn sdl_audio_driver(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "pipewire" => Some("pipewire"),
        "pulseaudio" => Some("pulseaudio"),
        "alsa" => Some("alsa"),
        "pipewire,pulseaudio" => Some("pipewire,pulseaudio"),
        _ => None,
    }
}

/// Reused at the display/evaluation boundary so crafted inputs cannot expose arbitrary strings.
pub fn graphics_literal(key: &str, raw: &str) -> Option<String> {
    if key == "VKD3D_CONFIG" {
        return vkd3d_config_tokens(raw).map(|tokens| tokens.join(","));
    }
    if key == "DXVK_FILTER_DEVICE_NAME" {
        return validate_safe_device_name(raw).ok();
    }
    if key == "VKD3D_DISABLE_EXTENSIONS" {
        return validate_vk_extensions(raw).ok();
    }
    if key == "DXVK_NVAPI_DRS_SETTINGS" {
        return validate_drs_settings(raw).ok();
    }
    if key == "VKD3D_FEATURE_LEVEL" {
        return vkd3d_feature_level(raw).map(str::to_owned);
    }
    if key == "MESA_VK_WSI_PRESENT_MODE" {
        return mesa_vk_wsi_present_mode(raw).map(str::to_owned);
    }
    if key == "NVPRESENT_QUEUE_FAMILY" {
        return validate_nvpresent_queue_family(raw).ok();
    }
    if matches!(key, "SDL_VIDEO_DRIVER" | "SDL_VIDEODRIVER") {
        return sdl_video_driver(raw).map(str::to_owned);
    }
    if key == "SDL_AUDIO_DRIVER" {
        return sdl_audio_driver(raw).map(str::to_owned);
    }
    if matches!(
        key,
        "VK_DRIVER_FILES" | "VK_ICD_FILENAMES" | "VK_ADD_DRIVER_FILES"
    ) {
        return (!raw.is_empty() && raw.len() <= 4096 && !raw.chars().any(char::is_control))
            .then(|| "<private path list>".into());
    }
    if matches!(
        key,
        "VK_LOADER_DRIVERS_DISABLE" | "VK_LOADER_DRIVERS_SELECT"
    ) {
        return driver_filter(raw);
    }
    if key == "VKD3D_SHADER_CACHE_PATH" {
        return (!raw.is_empty() && raw.len() <= 4096 && !raw.chars().any(char::is_control))
            .then(|| if raw == "0" { "0" } else { "<private path>" }.into());
    }
    if key == "MESA_SHADER_CACHE_MAX_SIZE" {
        if raw.is_empty() || raw.len() > 8 {
            return None;
        }
        let upper = raw.to_ascii_uppercase();
        let digits = upper.strip_suffix(['K', 'M', 'G'])?;
        return (!digits.is_empty()
            && digits.len() <= 4
            && digits.bytes().all(|b| b.is_ascii_digit())
            && digits.parse::<u32>().is_ok_and(|n| n > 0))
        .then_some(upper);
    }
    if key == "__GL_SHADER_DISK_CACHE_SIZE" {
        return (!raw.is_empty()
            && raw.len() <= 15
            && raw.bytes().all(|b| b.is_ascii_digit())
            && raw.parse::<u64>().is_ok_and(|n| n >= 1024))
        .then(|| raw.to_owned());
    }
    if key == "DXVK_HUD" {
        if raw.len() > 128 || raw.is_empty() {
            return None;
        }
        let valid = raw.split(',').all(is_dxvk_hud_token);
        return valid.then(|| raw.to_owned());
    }
    if raw.len() > 32 {
        return None;
    }
    if matches!(key, "MESA_SHADER_CACHE_DISABLE" | "LIBGL_ALWAYS_SOFTWARE") {
        return match raw.to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" => Some("true".into()),
            "0" | "false" | "no" => Some("false".into()),
            _ => None,
        };
    }
    if key == "AMD_VULKAN_ICD" {
        return match raw.to_ascii_uppercase().as_str() {
            "RADV" => Some("RADV".into()),
            "AMDVLK" => Some("AMDVLK".into()),
            "PRO" => Some("PRO".into()),
            "VLK" => Some("VLK".into()),
            _ => None,
        };
    }
    let index = |text: &str| {
        !text.is_empty()
            && text.bytes().all(|b| b.is_ascii_digit())
            && text.parse::<u16>().is_ok_and(|n| n <= 255)
    };
    let device = |text: &str| {
        text.split_once(':')
            .is_some_and(|(v, d)| hex(v, 4) && hex(d, 4))
    };
    let value = raw.strip_suffix('!').unwrap_or(raw);
    let valid = match key {
        "MESA_VK_DEVICE_SELECT_FORCE_DEFAULT_DEVICE"
        | "__NV_PRIME_RENDER_OFFLOAD"
        | "__GL_SHADER_DISK_CACHE"
        | "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP"
        | "DXVK_ASYNC"
        | "DXVK_STATE_CACHE"
        | "DXVK_SHADER_CACHE"
        | "DXVK_HDR"
        | "MANGOHUD"
        | "MANGOHUD_DLSYM"
        | "ENABLE_VKBASALT"
        | "NVPRESENT_ENABLE_SMOOTH_MOTION" => matches!(raw, "0" | "1"),
        "RADV_PERFTEST" => {
            !raw.is_empty()
                && raw.split(',').all(|t| {
                    matches!(
                        t,
                        "gpl"
                            | "nggc"
                            | "sam"
                            | "rt"
                            | "emulate_rt"
                            | "video_decode"
                            | "video_encode"
                            | "transfer_queue"
                            | "hic"
                            | "aco"
                    )
                })
        }
        "RADV_DEBUG" => {
            !raw.is_empty()
                && raw.split(',').all(|t| {
                    matches!(
                        t,
                        "nocache"
                            | "nodcc"
                            | "nohiz"
                            | "nodynamicbounds"
                            | "novrsflatshading"
                            | "syncshaders"
                            | "zerovram"
                            | "llvm"
                            | "forcecompress"
                    )
                })
        }
        "__VK_LAYER_NV_optimus" => matches!(raw, "NVIDIA_only" | "non_NVIDIA_only"),
        "__GLX_VENDOR_LIBRARY_NAME" => matches!(raw, "nvidia" | "mesa"),
        "VKD3D_VULKAN_DEVICE" => index(raw),
        "MESA_VK_DEVICE_SELECT" => raw == "list" || device(value),
        "DRI_PRIME" => {
            index(value)
                || device(value)
                || value.strip_prefix("pci-").is_some_and(|s| {
                    let parts: Vec<_> = s.split('_').collect();
                    matches!(parts.as_slice(), [domain, bus, slot, function]
                        if hex(domain, 4) && hex(bus, 2) && hex(slot, 2)
                        && u8::from_str_radix(slot, 16).is_ok_and(|n| n <= 31)
                        && function.len() == 1 && function.as_bytes()[0].is_ascii_digit()
                        && function.as_bytes()[0] <= b'7')
                })
        }
        _ => return None,
    };
    valid.then(|| raw.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_dxvk_hud_extensions_amd_icd_and_new_grammars() {
        assert_eq!(
            graphics_literal("DXVK_HUD", "fps,drawcalls,scale=1.25,opacity=0.8").as_deref(),
            Some("fps,drawcalls,scale=1.25,opacity=0.8")
        );
        assert!(graphics_literal("DXVK_HUD", "scale=99.0").is_none());
        assert!(graphics_literal("DXVK_HUD", "opacity=1.5").is_none());
        assert_eq!(
            graphics_literal("AMD_VULKAN_ICD", "radv").as_deref(),
            Some("RADV")
        );
        assert_eq!(
            graphics_literal("AMD_VULKAN_ICD", "AMDVLK").as_deref(),
            Some("AMDVLK")
        );

        assert_eq!(
            validate_dxvk_config("dxgi.syncInterval = 0, dxgi.maxFrameRate = 120").unwrap(),
            "dxgi.syncInterval=0;dxgi.maxFrameRate=120"
        );
        assert!(validate_dxvk_config("bad_no_dot=1").is_err());

        assert_eq!(
            validate_mangohud_config("fps_only, preset=2, fps_limit=120").unwrap(),
            "fps_only,preset=2,fps_limit=120"
        );
        assert!(validate_mangohud_config("output_folder=/tmp").is_err());

        assert_eq!(validate_wine_cpu_topology("4:0-3").unwrap(), "4:0,1,2,3");
        assert!(validate_wine_cpu_topology("4:0,1").is_err());

        assert_eq!(
            validate_safe_device_name("  AMD Radeon RX 7900 XTX  ").unwrap(),
            "AMD Radeon RX 7900 XTX"
        );
        assert!(validate_safe_device_name("NVIDIA;rm -rf /").is_err());
        assert!(validate_safe_device_name("").is_err());
        assert!(validate_safe_device_name(&"A".repeat(65)).is_err());

        assert_eq!(validate_bool_or_version_pin("1").unwrap(), "1");
        assert_eq!(validate_bool_or_version_pin("LATEST").unwrap(), "latest");
        assert_eq!(validate_bool_or_version_pin("310.2.1").unwrap(), "310.2.1");
        assert_eq!(validate_bool_or_version_pin("v4.0.2").unwrap(), "v4.0.2");
        assert!(validate_bool_or_version_pin("00").is_err());
        assert!(validate_bool_or_version_pin("310..1").is_err());

        assert_eq!(validate_connector_name("HDMI-A-1").unwrap(), "HDMI-A-1");
        assert!(validate_connector_name("DP-1;x").is_err());
        assert!(is_valid_gamescope_output_list("DP-1,HDMI-A-1"));
        assert!(!is_valid_gamescope_output_list("DP-1,bad/out"));

        assert_eq!(validate_winedebug("-all, err+all").unwrap(), "-all,err+all");
        assert!(validate_winedebug("bad/channel").is_err());

        assert_eq!(
            validate_vk_extensions("VK_KHR_ray_tracing_pipeline, VK_EXT_descriptor_buffer")
                .unwrap(),
            "VK_KHR_ray_tracing_pipeline,VK_EXT_descriptor_buffer"
        );
        assert!(validate_vk_extensions("NOT_VK_EXT").is_err());

        assert_eq!(
            validate_drs_settings("0x10E41E01=1, NGX_DLSS_SR_OVERRIDE=on").unwrap(),
            "0x10E41E01=1,NGX_DLSS_SR_OVERRIDE=on"
        );
        assert!(validate_drs_settings("missing_eq").is_err());

        assert_eq!(
            validate_nvpresent_queue_family("COMPUTE").unwrap(),
            "compute"
        );
        assert_eq!(validate_nvpresent_queue_family("2").unwrap(), "2");
        assert!(validate_nvpresent_queue_family("99").is_err());

        assert_eq!(
            graphics_literal("DXVK_FILTER_DEVICE_NAME", "NVIDIA GeForce RTX 4090").as_deref(),
            Some("NVIDIA GeForce RTX 4090")
        );
        assert_eq!(
            graphics_literal("MESA_VK_WSI_PRESENT_MODE", "MAILBOX").as_deref(),
            Some("mailbox")
        );
        assert_eq!(graphics_literal("MANGOHUD", "1").as_deref(), Some("1"));
        assert_eq!(
            graphics_literal("NVPRESENT_ENABLE_SMOOTH_MOTION", "1").as_deref(),
            Some("1")
        );
        assert!(
            vkd3d_config_tokens(
                "dxr12,small_vram_rebar,no_gpu_upload_heap,descriptor_heap_robustness,force_raw_va_cbv,breadcrumbs"
            )
            .is_some()
        );
    }

    #[test]
    fn registry_matches_full_toml_deserialization_field_for_field() {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct TomlRegistry {
            #[allow(dead_code)]
            version: String,
            vars: Vec<TomlVarEntry>,
        }

        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct TomlVarEntry {
            key: String,
            tier: String,
            scope: String,
            #[serde(default)]
            windows_only: bool,
            #[serde(default)]
            private_path: bool,
            #[serde(default)]
            advice_key: bool,
            #[serde(default)]
            nvapi: bool,
            #[serde(default)]
            conflict_group: Option<String>,
            #[serde(default)]
            grammar: String,
            #[serde(default)]
            default_value: Option<String>,
        }

        let parsed_toml: TomlRegistry =
            toml::from_str(include_str!("../../../data/knowledge/env_vars.toml"))
                .expect("env_vars.toml must be valid TOML");
        let reg = registry();
        assert_eq!(
            reg.len(),
            parsed_toml.vars.len(),
            "registry entry count must match toml::from_str"
        );
        for (idx, (entry, expected)) in reg.iter().zip(parsed_toml.vars.iter()).enumerate() {
            let expected_tier = match expected.tier.as_str() {
                "tier1" => EnvTier::Tier1,
                "collect_only" => EnvTier::CollectOnly,
                other => panic!("unexpected tier {other}"),
            };
            let expected_scope = match expected.scope.as_str() {
                "graphics" => EnvScope::Graphics,
                "proton" => EnvScope::Proton,
                "nvapi" => EnvScope::Nvapi,
                "pacing" => EnvScope::Pacing,
                "wine" => EnvScope::Wine,
                "wsi" => EnvScope::Wsi,
                "overlay" => EnvScope::Overlay,
                other => panic!("unexpected scope {other}"),
            };
            assert_eq!(entry.key, expected.key, "entry {idx} key");
            assert_eq!(entry.tier, expected_tier, "entry {idx} tier");
            assert_eq!(entry.scope, expected_scope, "entry {idx} scope");
            assert_eq!(
                entry.windows_only, expected.windows_only,
                "entry {idx} windows_only"
            );
            assert_eq!(
                entry.private_path, expected.private_path,
                "entry {idx} private_path"
            );
            assert_eq!(
                entry.advice_key, expected.advice_key,
                "entry {idx} advice_key"
            );
            assert_eq!(entry.nvapi, expected.nvapi, "entry {idx} nvapi");
            assert_eq!(
                entry.conflict_group,
                expected.conflict_group.as_deref(),
                "entry {idx} conflict_group"
            );
            assert_eq!(entry.grammar, expected.grammar, "entry {idx} grammar");
            assert_eq!(
                entry.default_value,
                expected.default_value.as_deref(),
                "entry {idx} default_value"
            );
        }
    }
}
