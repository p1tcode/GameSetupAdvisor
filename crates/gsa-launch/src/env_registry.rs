//! Canonical environment-variable registry and literal validators shared by
//! `gsa-launch`, `gsa-run`, `gsa-collect`, `gsa-core`, and `gsa-advice`.
//!
//! Driven by `data/knowledge/env_vars.toml` as the single source of truth.

use std::sync::OnceLock;

const ENV_VARS_TOML: &str = include_str!("../../../data/knowledge/env_vars.toml");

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

static REGISTRY: OnceLock<Vec<EnvVarEntry>> = OnceLock::new();

fn parse_toml_string(
    raw: &'static str,
    field: &str,
    line_num: usize,
) -> Result<&'static str, String> {
    let trimmed = raw.trim();
    let Some(inner) = trimmed.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else {
        return Err(format!(
            "Line {line_num}: expected double-quoted string for '{field}', got '{trimmed}'"
        ));
    };
    if inner.contains('"') || inner.contains('\\') {
        return Err(format!(
            "Line {line_num}: unsupported quote or escape in '{field}'"
        ));
    }
    Ok(inner)
}

fn parse_toml_bool(raw: &str, field: &str, line_num: usize) -> Result<bool, String> {
    match raw.trim() {
        "true" => Ok(true),
        "false" => Ok(false),
        other => Err(format!(
            "Line {line_num}: invalid boolean '{other}' for '{field}' (expected true or false)"
        )),
    }
}

fn strip_toml_comment(raw: &'static str, line_num: usize) -> Result<&'static str, String> {
    let bytes = raw.as_bytes();
    let mut in_quotes = false;
    let mut escaped = false;
    for (idx, &b) in bytes.iter().enumerate() {
        if in_quotes {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_quotes = false;
            }
        } else if b == b'#' {
            return Ok(raw[..idx].trim());
        } else if b == b'"' {
            in_quotes = true;
        }
    }
    if in_quotes {
        return Err(format!("Line {line_num}: unclosed double-quoted string"));
    }
    Ok(raw.trim())
}

pub fn parse_registry_from(src: &'static str) -> Result<Vec<EnvVarEntry>, String> {
    #[derive(Default)]
    struct Draft {
        key: Option<&'static str>,
        tier: Option<EnvTier>,
        scope: Option<EnvScope>,
        windows_only: Option<bool>,
        private_path: Option<bool>,
        advice_key: Option<bool>,
        nvapi: Option<bool>,
        conflict_group: Option<&'static str>,
        grammar: Option<&'static str>,
        default_value: Option<&'static str>,
    }

    fn flush(draft: &mut Option<Draft>, out: &mut Vec<EnvVarEntry>) -> Result<(), String> {
        let Some(d) = draft.take() else {
            return Ok(());
        };
        let key = d
            .key
            .ok_or_else(|| "[[vars]] entry missing required field 'key'".to_owned())?;
        let tier = d
            .tier
            .ok_or_else(|| format!("[[vars]] entry '{key}' missing required field 'tier'"))?;
        let scope = d
            .scope
            .ok_or_else(|| format!("[[vars]] entry '{key}' missing required field 'scope'"))?;
        out.push(EnvVarEntry {
            key,
            tier,
            scope,
            windows_only: d.windows_only.unwrap_or(false),
            private_path: d.private_path.unwrap_or(false),
            advice_key: d.advice_key.unwrap_or(false),
            nvapi: d.nvapi.unwrap_or(false),
            conflict_group: d.conflict_group,
            grammar: d.grammar.unwrap_or(""),
            default_value: d.default_value,
        });
        Ok(())
    }

    let mut entries = Vec::new();
    let mut current: Option<Draft> = None;
    let mut seen_version = false;

    for (idx, raw_line) in src.lines().enumerate() {
        let line_num = idx + 1;
        let line = strip_toml_comment(raw_line, line_num)?;
        if line.is_empty() {
            continue;
        }
        if line == "[[vars]]" {
            flush(&mut current, &mut entries)?;
            current = Some(Draft::default());
            continue;
        }
        if line.starts_with('[') {
            return Err(format!(
                "Line {line_num}: unexpected table header '{line}' (expected [[vars]])"
            ));
        }
        let Some((lhs, rhs)) = line.split_once('=') else {
            return Err(format!("Line {line_num}: malformed TOML line '{line}'"));
        };
        let field = lhs.trim();
        let val = rhs.trim();
        let Some(draft) = current.as_mut() else {
            if field == "version" {
                if seen_version {
                    return Err(format!(
                        "Line {line_num}: duplicate top-level key 'version'"
                    ));
                }
                let version = parse_toml_string(val, "version", line_num)?;
                if version.is_empty() {
                    return Err(format!(
                        "Line {line_num}: top-level 'version' must not be empty"
                    ));
                }
                seen_version = true;
                continue;
            }
            return Err(format!(
                "Line {line_num}: unexpected top-level key '{field}' outside [[vars]]"
            ));
        };
        match field {
            "key" => {
                if draft.key.is_some() {
                    return Err(format!(
                        "Line {line_num}: duplicate field 'key' in [[vars]]"
                    ));
                }
                let k = parse_toml_string(val, "key", line_num)?;
                if k.is_empty() {
                    return Err(format!("Line {line_num}: 'key' must not be empty"));
                }
                draft.key = Some(k);
            }
            "tier" => {
                if draft.tier.is_some() {
                    return Err(format!(
                        "Line {line_num}: duplicate field 'tier' in [[vars]]"
                    ));
                }
                draft.tier = Some(match parse_toml_string(val, "tier", line_num)? {
                    "tier1" => EnvTier::Tier1,
                    "collect_only" => EnvTier::CollectOnly,
                    other => {
                        return Err(format!("Line {line_num}: unknown tier '{other}'"));
                    }
                });
            }
            "scope" => {
                if draft.scope.is_some() {
                    return Err(format!(
                        "Line {line_num}: duplicate field 'scope' in [[vars]]"
                    ));
                }
                draft.scope = Some(match parse_toml_string(val, "scope", line_num)? {
                    "graphics" => EnvScope::Graphics,
                    "proton" => EnvScope::Proton,
                    "nvapi" => EnvScope::Nvapi,
                    "pacing" => EnvScope::Pacing,
                    "wine" => EnvScope::Wine,
                    "wsi" => EnvScope::Wsi,
                    "overlay" => EnvScope::Overlay,
                    other => {
                        return Err(format!("Line {line_num}: unknown scope '{other}'"));
                    }
                });
            }
            "windows_only" => {
                if draft.windows_only.is_some() {
                    return Err(format!(
                        "Line {line_num}: duplicate field 'windows_only' in [[vars]]"
                    ));
                }
                draft.windows_only = Some(parse_toml_bool(val, "windows_only", line_num)?);
            }
            "private_path" => {
                if draft.private_path.is_some() {
                    return Err(format!(
                        "Line {line_num}: duplicate field 'private_path' in [[vars]]"
                    ));
                }
                draft.private_path = Some(parse_toml_bool(val, "private_path", line_num)?);
            }
            "advice_key" => {
                if draft.advice_key.is_some() {
                    return Err(format!(
                        "Line {line_num}: duplicate field 'advice_key' in [[vars]]"
                    ));
                }
                draft.advice_key = Some(parse_toml_bool(val, "advice_key", line_num)?);
            }
            "nvapi" => {
                if draft.nvapi.is_some() {
                    return Err(format!(
                        "Line {line_num}: duplicate field 'nvapi' in [[vars]]"
                    ));
                }
                draft.nvapi = Some(parse_toml_bool(val, "nvapi", line_num)?);
            }
            "conflict_group" => {
                if draft.conflict_group.is_some() {
                    return Err(format!(
                        "Line {line_num}: duplicate field 'conflict_group' in [[vars]]"
                    ));
                }
                draft.conflict_group = Some(parse_toml_string(val, "conflict_group", line_num)?);
            }
            "grammar" => {
                if draft.grammar.is_some() {
                    return Err(format!(
                        "Line {line_num}: duplicate field 'grammar' in [[vars]]"
                    ));
                }
                draft.grammar = Some(parse_toml_string(val, "grammar", line_num)?);
            }
            "default_value" => {
                if draft.default_value.is_some() {
                    return Err(format!(
                        "Line {line_num}: duplicate field 'default_value' in [[vars]]"
                    ));
                }
                draft.default_value = Some(parse_toml_string(val, "default_value", line_num)?);
            }
            other => {
                return Err(format!("Line {line_num}: unknown [[vars]] field '{other}'"));
            }
        }
    }
    flush(&mut current, &mut entries)?;
    Ok(entries)
}

fn parse_registry() -> Vec<EnvVarEntry> {
    parse_registry_from(ENV_VARS_TOML)
        .unwrap_or_else(|err| panic!("Invalid embedded env_vars.toml: {err}"))
}

pub fn registry() -> &'static [EnvVarEntry] {
    REGISTRY.get_or_init(parse_registry)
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

/// Documented upstream VKD3D-Proton `VKD3D_CONFIG` token allowlist.
pub const VKD3D_CONFIG_TOKENS: &[&str] = &[
    "descriptor_heap",
    "dxr",
    "dxr11",
    "force_host_cached",
    "force_static_cbv",
    "no_descriptor_heap",
    "no_invariant_position",
    "no_staggered_submit",
    "no_upload_hvv",
    "nodxr",
    "pipeline_library_app_cache",
    "single_queue",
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

/// Reused at the display/evaluation boundary so crafted inputs cannot expose arbitrary strings.
pub fn graphics_literal(key: &str, raw: &str) -> Option<String> {
    if key == "VKD3D_CONFIG" {
        return vkd3d_config_tokens(raw).map(|tokens| tokens.join(","));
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
        | "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP"
        | "DXVK_ASYNC"
        | "DXVK_STATE_CACHE"
        | "DXVK_HDR" => matches!(raw, "0" | "1"),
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
            toml::from_str(ENV_VARS_TOML).expect("ENV_VARS_TOML must be valid TOML");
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

    #[test]
    fn parse_registry_from_strips_inline_comments_and_rejects_malformed_entries() {
        let valid_with_comments = r#"
version = "1.0.0" # schema version

[[vars]] # first entry
key = "PROTON_USE_NTSYNC" # inline comment
tier = "tier1" # tier comment
scope = "proton"
windows_only = true # bool comment
private_path = false
advice_key = true
nvapi = false
grammar = "bool01"
default_value = "1"

[[vars]]
key = "HASH_IN_VALUE"
tier = "collect_only"
scope = "graphics"
default_value = "foo#bar" # comment after quoted #
"#;
        let parsed = parse_registry_from(valid_with_comments).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].key, "PROTON_USE_NTSYNC");
        assert_eq!(parsed[0].tier, EnvTier::Tier1);
        assert_eq!(parsed[0].scope, EnvScope::Proton);
        assert!(parsed[0].windows_only);
        assert!(parsed[0].advice_key);
        assert_eq!(parsed[0].grammar, "bool01");
        assert_eq!(parsed[0].default_value, Some("1"));
        assert_eq!(parsed[1].key, "HASH_IN_VALUE");
        assert_eq!(parsed[1].default_value, Some("foo#bar"));

        // Unknown field inside [[vars]].
        assert!(
            parse_registry_from(
                "[[vars]]\nkey = \"FOO\"\ntier = \"tier1\"\nscope = \"proton\"\nunknown_field = true\n"
            )
            .is_err()
        );
        // Unexpected top-level key outside [[vars]].
        assert!(
            parse_registry_from(
                "unexpected_top = \"x\"\n[[vars]]\nkey = \"FOO\"\ntier = \"tier1\"\nscope = \"proton\"\n"
            )
            .is_err()
        );
        // Unexpected table header.
        assert!(parse_registry_from("[other]\nkey = \"FOO\"\n").is_err());
        // Missing required key / tier / scope.
        assert!(parse_registry_from("[[vars]]\ntier = \"tier1\"\nscope = \"proton\"\n").is_err());
        assert!(parse_registry_from("[[vars]]\nkey = \"FOO\"\nscope = \"proton\"\n").is_err());
        assert!(parse_registry_from("[[vars]]\nkey = \"FOO\"\ntier = \"tier1\"\n").is_err());
        // Invalid tier / scope / boolean / unclosed quotes / unquoted string.
        assert!(
            parse_registry_from("[[vars]]\nkey = \"FOO\"\ntier = \"tier99\"\nscope = \"proton\"\n")
                .is_err()
        );
        assert!(
            parse_registry_from("[[vars]]\nkey = \"FOO\"\ntier = \"tier1\"\nscope = \"audio\"\n")
                .is_err()
        );
        for (label, src) in [
            (
                "yes",
                "[[vars]]\nkey = \"FOO\"\ntier = \"tier1\"\nscope = \"proton\"\nwindows_only = yes\n",
            ),
            (
                "1",
                "[[vars]]\nkey = \"FOO\"\ntier = \"tier1\"\nscope = \"proton\"\nwindows_only = 1\n",
            ),
            (
                "\"true\"",
                "[[vars]]\nkey = \"FOO\"\ntier = \"tier1\"\nscope = \"proton\"\nwindows_only = \"true\"\n",
            ),
        ] {
            assert!(
                parse_registry_from(src).is_err(),
                "windows_only={label} must fail"
            );
        }
        assert!(
            parse_registry_from(
                "[[vars]]\nkey = \"UNCLOSED\ntier = \"tier1\"\nscope = \"proton\"\n"
            )
            .is_err()
        );
        assert!(
            parse_registry_from("[[vars]]\nkey = UNQUOTED\ntier = \"tier1\"\nscope = \"proton\"\n")
                .is_err()
        );
    }
}
