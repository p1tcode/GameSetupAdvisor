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
            | "PROTON_HIDE_NVIDIA_GPU"
            | "PROTON_FSR4_UPGRADE"
            | "PROTON_DLSS_UPGRADE"
            | "DXVK_ENABLE_NVAPI"
            | "DXVK_NVAPI_VKREFLEX"
            | "DXVK_NVAPI_FAKE_VKREFLEX"
            | "DISABLE_DXVK_NVAPI_VKREFLEX"
            | "LOW_LATENCY_LAYER"
            | "LOW_LATENCY_LAYER_REFLEX"
    )
}

/// Closed, bounded scalar/token allowlists. Never retain a raw value or command.
pub(crate) fn parse(key: &str, raw: &str, source: &str) -> Option<Declaration> {
    if !is_key(key) {
        return None;
    }
    let value = if key == "VKD3D_CONFIG" {
        let tokens: Vec<_> = raw.split(',').collect();
        if tokens.len() <= 16
            && tokens
                .iter()
                .all(|v| matches!(*v, "no_upload_hvv" | "descriptor_heap"))
        {
            let mut tokens: Vec<_> = tokens.into_iter().map(str::to_owned).collect();
            tokens.sort();
            tokens.dedup();
            Value::Tokens(tokens)
        } else {
            Value::Unknown
        }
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
