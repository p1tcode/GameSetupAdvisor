use super::{Declaration, Value};
use crate::model::FactKind;

pub(crate) fn is_key(key: &str) -> bool {
    matches!(
        key,
        "PROTON_ENABLE_NVAPI"
            | "PROTON_DISABLE_NVAPI"
            | "PROTON_FORCE_NVAPI"
            | "PROTON_USE_WINED3D"
            | "PROTON_VKD3D_LOWLATENCY"
            | "PROTON_DXVK_LOWLATENCY"
            | "VKD3D_LOW_LATENCY_OFFSET"
            | "VKD3D_CONFIG"
            | "VKD3D_FRAME_RATE"
            | "DXVK_FRAME_RATE"
            | "PROTON_ENABLE_WAYLAND"
            | "PROTON_ENABLE_HDR"
            | "ENABLE_HDR_WSI"
            | "PROTON_NO_ESYNC"
            | "PROTON_NO_FSYNC"
            | "PROTON_USE_NTSYNC"
            | "PROTON_NO_NTSYNC"
            | "PROTON_HIDE_NVIDIA_GPU"
            | "PROTON_FSR4_UPGRADE"
            | "PROTON_FSR4_RDNA3_UPGRADE"
            | "PROTON_DLSS_UPGRADE"
            | "PROTON_XESS_UPGRADE"
            | "PROTON_USE_OPTISCALER"
            | "PROTON_DLSS_INDICATOR"
            | "PROTON_LOCAL_SHADER_CACHE"
            | "PROTON_USE_WOW64"
            | "PROTON_USE_PIPEWIRE"
            | "PROTON_DXVK_D3D8"
            | "PROTON_FORCE_LARGE_ADDRESS_AWARE"
            | "PROTON_USE_WAYLAND"
            | "PROTON_PREFER_SDL"
            | "PROTON_USE_SDL"
            | "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP"
            | "AMD_VULKAN_ICD"
            | "MESA_SHADER_CACHE_MAX_SIZE"
            | "__GL_SHADER_DISK_CACHE_SIZE"
            | "PROTON_NVIDIA_LIBS"
            | "RADV_PERFTEST"
            | "RADV_DEBUG"
            | "DXVK_ASYNC"
            | "DXVK_STATE_CACHE"
            | "DXVK_HDR"
            | "DXVK_HUD"
            | "DXVK_ENABLE_NVAPI"
            | "DXVK_NVAPI_VKREFLEX"
            | "DXVK_NVAPI_FAKE_VKREFLEX"
            | "DISABLE_DXVK_NVAPI_VKREFLEX"
            | "LOW_LATENCY_LAYER"
            | "LOW_LATENCY_LAYER_REFLEX"
            | "WINEDLLOVERRIDES"
            | "VKD3D_FILTER_DEVICE_NAME"
            | "PROTON_NO_D3D11"
            | "PROTON_NO_D3D10"
            | "WINEFSYNC"
            | "WINEESYNC"
            | "WINE_DISABLE_FAST_SYNC"
    )
}

/// Closed, bounded scalar/token allowlists. Never retain a raw value or command.
pub(crate) fn parse(key: &str, raw: &str, source: &str) -> Option<Declaration> {
    if !is_key(key) {
        return None;
    }
    let value = if matches!(key, "WINEDLLOVERRIDES" | "VKD3D_FILTER_DEVICE_NAME") {
        // Only its presence is relevant. DLL names and override text stay private.
        Value::Unknown
    } else if key == "VKD3D_CONFIG" {
        crate::collection::graphics_config::config_tokens(raw)
            // Preserve the existing advice trigger subset; the configuration
            // display can explain an empty assignment without broadening a rule.
            .filter(|tokens| !tokens.is_empty())
            .map(|tokens| Value::Tokens(tokens.into_iter().map(str::to_owned).collect()))
            .unwrap_or(Value::Unknown)
    } else if key == "MESA_SHADER_CACHE_MAX_SIZE" {
        crate::collection::graphics_config::literal(
            crate::collection::graphics_config::Key::MesaCacheMaxSize,
            raw,
        )
        .map(|v| Value::Tokens(vec![v]))
        .unwrap_or(Value::Unknown)
    } else if key == "__GL_SHADER_DISK_CACHE_SIZE" {
        crate::collection::graphics_config::literal(
            crate::collection::graphics_config::Key::NvidiaCacheSize,
            raw,
        )
        .map(|v| Value::Tokens(vec![v]))
        .unwrap_or(Value::Unknown)
    } else if key == "AMD_VULKAN_ICD" {
        crate::collection::graphics_config::literal(
            crate::collection::graphics_config::Key::AmdVulkanIcd,
            raw,
        )
        .map(|v| Value::Tokens(vec![v]))
        .unwrap_or(Value::Unknown)
    } else if key == "VKD3D_LOW_LATENCY_OFFSET" {
        crate::launch::decimal_integer(raw)
            .filter(|n| (-1..=65536).contains(n))
            .map(Value::Integer)
            .unwrap_or(Value::Unknown)
    } else {
        raw.parse::<i32>()
            .ok()
            .filter(|n| (-1..=65536).contains(n))
            .map(Value::Integer)
            .unwrap_or(Value::Unknown)
    };
    Some(Declaration {
        value,
        source: source.into(),
        kind: FactKind::Configured,
    })
}
