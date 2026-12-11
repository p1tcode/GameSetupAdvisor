//! Closed, ordered Proton launch controls. Requests are separate from runtime use.
mod project;
use super::{
    CollectionIssue,
    pacing::{Origin, Selection},
};
pub use project::{Setting, settings};
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

macro_rules! options {
    ($($variant:ident => ($name:literal, $description:literal, $reviewed:literal)),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        #[cfg_attr(feature = "schema", derive(JsonSchema))]
        #[serde(rename_all = "snake_case")]
        #[cfg_attr(feature = "schema", schemars(rename = "ProtonOption"))]
        pub enum Key { $($variant),+ }
        impl Key {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            pub fn name(self) -> &'static str { match self { $(Self::$variant => $name),+ } }
            pub fn description(self) -> &'static str { match self { $(Self::$variant => $description),+ } }
            pub fn reviewed_switch(self) -> bool { match self { $(Self::$variant => $reviewed),+ } }
            pub fn from_name(name: &str) -> Option<Self> { match name { $($name => Some(Self::$variant)),+, _ => None } }
        }
    };
}
options! {
    UseWined3d => ("PROTON_USE_WINED3D", "Requests WineD3D's OpenGL renderer for Direct3D 9–11 games.", true),
    UseWined3d11 => ("PROTON_USE_WINED3D11", "Older WineD3D renderer switch. The reviewed Proton scripts consult it when PROTON_USE_WINED3D is absent.", false),
    Log => ("PROTON_LOG", "Requests a Proton debug log for the game session.", false),
    Vkd3dLowLatency => ("PROTON_VKD3D_LOWLATENCY", "Requests the runner's alternate DirectX 12 component for low-latency frame pacing.", true),
    DxvkLowLatency => ("PROTON_DXVK_LOWLATENCY", "Requests the runner's alternate DXVK component. Support and usefulness depend on the game.", true),
    NoFsync => ("PROTON_NO_FSYNC", "Requests that FSync, a Wine synchronization mechanism, be disabled.", true),
    NoEsync => ("PROTON_NO_ESYNC", "An ESYNC synchronization override. Support depends on the runner and its Wine build.", false),
    NoNtsync => ("PROTON_NO_NTSYNC", "An NTSYNC synchronization override. Support depends on the runner and its Wine build.", false),
    UseNtsync => ("PROTON_USE_NTSYNC", "An NTSYNC synchronization request. The name alone does not establish support in this runner.", false),
    LargeAddressAware => ("PROTON_FORCE_LARGE_ADDRESS_AWARE", "Requests access to more address space for compatible 32-bit Windows programs.", true),
    HeapDelayFree => ("PROTON_HEAP_DELAY_FREE", "Delays freeing some program memory as a compatibility workaround.", true),
    HeapZeroMemory => ("PROTON_HEAP_ZERO_MEMORY", "Requests zeroed heap memory as a compatibility workaround.", true),
    HideNvidia => ("PROTON_HIDE_NVIDIA_GPU", "Requests that NVIDIA hardware be reported differently to the game.", true),
    DisableNvapi => ("PROTON_DISABLE_NVAPI", "Requests that Proton's NVIDIA API integration be disabled.", true),
    ForceNvapi => ("PROTON_FORCE_NVAPI", "Requests Proton's NVIDIA API integration beyond its normal device selection.", true),
    EnableNvapi => ("PROTON_ENABLE_NVAPI", "An older NVIDIA API switch. It is not read by the reviewed runner entry script; wrappers may still use it.", false),
    EnableWayland => ("PROTON_ENABLE_WAYLAND", "Requests Wine's Wayland display path. Game and desktop compatibility remain separate.", true),
    UseWayland => ("PROTON_USE_WAYLAND", "An alternative request for Wine's Wayland display path. In the reviewed runner it is checked after PROTON_ENABLE_WAYLAND.", true),
    EnableHdr => ("PROTON_ENABLE_HDR", "An HDR request. Runner, game, compositor and display support are separate requirements.", false),
    PreferSdl => ("PROTON_PREFER_SDL", "Requests SDL input handling. In the reviewed runner PROTON_USE_SDL can override it.", true),
    UseSdl => ("PROTON_USE_SDL", "Requests SDL input handling for controller compatibility.", true),
    UsePipewire => ("PROTON_USE_PIPEWIRE", "Requests the runner's PipeWire audio path.", true),
    UseWow64 => ("PROTON_USE_WOW64", "Requests the runner's WoW64 path for running Windows programs.", true),
    LocalShaderCache => ("PROTON_LOCAL_SHADER_CACHE", "Requests the runner's local shader-cache arrangement. This is separate from disabling a graphics component's cache.", true),
    Fsr4Upgrade => ("PROTON_FSR4_UPGRADE", "Requests replacement FSR 4 files supplied by this runner. Requires a supporting runner and compatible AMD GPU.", true),
    Fsr4Rdna3Upgrade => ("PROTON_FSR4_RDNA3_UPGRADE", "Requests the RDNA 3 FSR 4 upgrade path supplied by CachyOS Proton.", false),
    DlssUpgrade => ("PROTON_DLSS_UPGRADE", "Requests replacement DLSS files supplied by this runner. Requires an NVIDIA RTX GPU and a game with DLSS.", true),
    XessUpgrade => ("PROTON_XESS_UPGRADE", "Requests replacement XeSS files supplied by this runner for games shipping XeSS.", true),
    UseOptiscaler => ("PROTON_USE_OPTISCALER", "Requests OptiScaler upscaler injection supplied by this runner. Avoid with anti-cheat titles.", false),
    DlssIndicator => ("PROTON_DLSS_INDICATOR", "Displays an on-screen DLSS debug overlay indicator.", false),
    DxvkD3d8 => ("PROTON_DXVK_D3D8", "Requests DXVK's Direct3D 8 translation path instead of WineD3D.", false),
    NvidiaLibs => ("PROTON_NVIDIA_LIBS", "Requests additional NVIDIA PhysX/CUDA compatibility libraries supplied by CachyOS Proton.", false),
    NoD3d11 => ("PROTON_NO_D3D11", "Disables Direct3D 11 support so a multi-API game falls back to another renderer.", false),
    NoD3d10 => ("PROTON_NO_D3D10", "Disables Direct3D 10 support in Proton.", false),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", schemars(rename = "ProtonDeclaration"))]
pub struct Declaration {
    pub key: Key,
    /// Only a closed set of literal spellings; arbitrary values are omitted.
    pub value: Option<String>,
    pub origin: Option<Origin>,
    pub selection: Selection,
    pub issue: Option<CollectionIssue>,
}

/// Preserve spelling rather than converting text `false` into numeric `0`.
pub fn literal(value: &str) -> Option<&str> {
    (value.len() <= 5
        && matches!(
            value.to_ascii_lowercase().as_str(),
            "" | "0" | "1" | "true" | "false" | "on" | "off" | "yes" | "no"
        ))
    .then_some(value)
}

/// Closed set of literal spellings for one Proton option, including version pins
/// (such as `310.2.1` or `latest`) for upscaler-upgrade switches.
pub fn literal_for(key: Key, value: &str) -> Option<&str> {
    if let Some(simple) = literal(value) {
        return Some(simple);
    }
    if matches!(
        key,
        Key::DlssUpgrade | Key::Fsr4Upgrade | Key::Fsr4Rdna3Upgrade | Key::XessUpgrade
    ) && is_upscaler_version_pin(value)
    {
        return Some(value);
    }
    None
}

fn is_upscaler_version_pin(value: &str) -> bool {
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

#[doc(hidden)]
pub fn record(
    layers: &mut Vec<Declaration>,
    key: &str,
    value: &str,
    source: &str,
    selection: Selection,
) {
    let Some(key) = Key::from_name(key) else {
        return;
    };
    if layers
        .iter()
        .any(|d| d.issue == Some(CollectionIssue::Limit))
    {
        return;
    }
    if layers.len() >= 128 {
        for declaration in layers {
            declaration.issue = Some(CollectionIssue::Limit);
        }
        return;
    }
    layers.push(Declaration {
        key,
        value: literal_for(key, value).map(str::to_owned),
        origin: Origin::parse(source),
        selection,
        issue: None,
    });
}

pub fn reference() -> &'static str {
    "C039 · Proton switch interpretation and alias order\nhttps://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton\nRevision: 26827b131c93a1ef9e29f27e0260f1051fccbff5\nThe reviewed check_environment helper clears a request for 0 or an empty value. Other nonempty strings, including false/off/no, add the request. This applies only to the documented calls in this exact script. Later modules, wrappers, inherited values and game compatibility remain separate.\nGOverlay export scope: https://github.com/benjamimgois/goverlay/blob/1e7284a695bc3e6097b37f4d10edc52515f72d27/bgmod.lpr"
}
