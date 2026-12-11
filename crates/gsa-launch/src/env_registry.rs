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

fn unquote_toml_str(raw: &'static str) -> &'static str {
    // All slices come from `&'static str` `ENV_VARS_TOML`.
    let trimmed = raw.trim();
    if let Some(inner) = trimmed.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        inner
    } else {
        trimmed
    }
}

fn parse_registry() -> Vec<EnvVarEntry> {
    #[derive(Default)]
    struct Draft {
        key: Option<&'static str>,
        tier: Option<EnvTier>,
        scope: Option<EnvScope>,
        windows_only: bool,
        private_path: bool,
        advice_key: bool,
        nvapi: bool,
        conflict_group: Option<&'static str>,
        grammar: &'static str,
        default_value: Option<&'static str>,
    }

    fn flush(draft: &mut Option<Draft>, out: &mut Vec<EnvVarEntry>) {
        let Some(d) = draft.take() else {
            return;
        };
        let (Some(key), Some(tier), Some(scope)) = (d.key, d.tier, d.scope) else {
            return;
        };
        out.push(EnvVarEntry {
            key,
            tier,
            scope,
            windows_only: d.windows_only,
            private_path: d.private_path,
            advice_key: d.advice_key,
            nvapi: d.nvapi,
            conflict_group: d.conflict_group,
            grammar: d.grammar,
            default_value: d.default_value,
        });
    }

    let mut entries = Vec::new();
    let mut current: Option<Draft> = None;

    for raw_line in ENV_VARS_TOML.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[[vars]]" {
            flush(&mut current, &mut entries);
            current = Some(Draft::default());
            continue;
        }
        let Some(draft) = current.as_mut() else {
            continue;
        };
        let Some((lhs, rhs)) = line.split_once('=') else {
            continue;
        };
        let field = lhs.trim();
        let val = rhs.trim();
        match field {
            "key" => draft.key = Some(unquote_toml_str(val)),
            "tier" => {
                draft.tier = match unquote_toml_str(val) {
                    "tier1" => Some(EnvTier::Tier1),
                    "collect_only" => Some(EnvTier::CollectOnly),
                    _ => None,
                };
            }
            "scope" => {
                draft.scope = match unquote_toml_str(val) {
                    "graphics" => Some(EnvScope::Graphics),
                    "proton" => Some(EnvScope::Proton),
                    "nvapi" => Some(EnvScope::Nvapi),
                    "pacing" => Some(EnvScope::Pacing),
                    "wine" => Some(EnvScope::Wine),
                    "wsi" => Some(EnvScope::Wsi),
                    "overlay" => Some(EnvScope::Overlay),
                    _ => None,
                };
            }
            "windows_only" => draft.windows_only = val == "true",
            "private_path" => draft.private_path = val == "true",
            "advice_key" => draft.advice_key = val == "true",
            "nvapi" => draft.nvapi = val == "true",
            "conflict_group" => draft.conflict_group = Some(unquote_toml_str(val)),
            "grammar" => draft.grammar = unquote_toml_str(val),
            "default_value" => draft.default_value = Some(unquote_toml_str(val)),
            _ => {}
        }
    }
    flush(&mut current, &mut entries);
    entries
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
    if trimmed.is_empty() || trimmed.len() > 128 {
        return Err("WINE_CPU_TOPOLOGY must be 1..=128 bytes.".into());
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
    Ok(format!("{count}:{list}"))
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
}
