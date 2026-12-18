//! Saved GPU/rendering controls. No Vulkan instance, renderer probe or driver command.
mod project;
use super::{
    CollectionIssue,
    pacing::{Origin, Selection},
};
pub use project::gpu_title;
pub use project::vendor_id as pci_vendor_id;
pub use project::{GpuView, PciTarget, Setting, inventory, pci_target, settings};
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

macro_rules! controls {
    ($($variant:ident => ($name:literal, $description:literal)),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        #[cfg_attr(feature = "schema", derive(JsonSchema))]
        #[serde(rename_all = "snake_case")]
        #[cfg_attr(feature = "schema", schemars(rename = "GraphicsOption"))]
        pub enum Key { $($variant),+ }
        impl Key {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            pub fn name(self) -> &'static str { match self { $(Self::$variant => $name),+ } }
            pub fn description(self) -> &'static str { match self { $(Self::$variant => $description),+ } }
            pub fn from_name(name: &str) -> Option<Self> { match name { $($name => Some(Self::$variant)),+, _ => None } }
        }
    };
}
controls! {
    Vkd3dConfig => ("VKD3D_CONFIG", "Advanced DirectX 12 options. Descriptor management and upload-memory placement are separate controls."),
    Vkd3dCache => ("VKD3D_SHADER_CACHE_PATH", "Sets the DirectX 12 shader-cache location. The special value 0 disables VKD3D's own cache."),
    DriPrime => ("DRI_PRIME", "Requests a GPU through Mesa. For Vulkan, a trailing ! limits visibility to the selected GPU."),
    MesaDevice => ("MESA_VK_DEVICE_SELECT", "Requests the first Vulkan device through Mesa's device-selection layer. A trailing ! hides other GPUs."),
    MesaOnly => ("MESA_VK_DEVICE_SELECT_FORCE_DEFAULT_DEVICE", "Asks Mesa's Vulkan selection layer to expose only its default device."),
    NvidiaOffload => ("__NV_PRIME_RENDER_OFFLOAD", "Requests NVIDIA render offload. The game's graphics API and driver determine how it applies."),
    NvidiaOrder => ("__VK_LAYER_NV_optimus", "Sets the NVIDIA Vulkan layer's device preference. Behavior depends on the installed driver version."),
    GlxVendor => ("__GLX_VENDOR_LIBRARY_NAME", "Selects an OpenGL GLX vendor library. This does not select a Vulkan or EGL GPU."),
    MesaCache => ("MESA_SHADER_CACHE_DISABLE", "Controls Mesa's on-disk compiled-shader cache. This is separate from Steam's shader downloads."),
    Software => ("LIBGL_ALWAYS_SOFTWARE", "Requests software rendering for Mesa OpenGL. This does not establish the game's Vulkan renderer."),
    Vkd3dDevice => ("VKD3D_VULKAN_DEVICE", "Selects a Vulkan device index for VKD3D-Proton's Direct3D 12 path. Index 0 is the first enumerated device."),
    VulkanDisable => ("VK_LOADER_DRIVERS_DISABLE", "Asks the Vulkan loader to exclude drivers whose manifest filenames match these filters."),
    VulkanSelect => ("VK_LOADER_DRIVERS_SELECT", "Limits the Vulkan loader to matching driver manifests. Matches can override the disable filter."),
    VulkanFiles => ("VK_DRIVER_FILES", "Replaces the Vulkan loader's normal driver search with a saved file/directory list."),
    VulkanLegacyFiles => ("VK_ICD_FILENAMES", "An older Vulkan driver-search override. VK_DRIVER_FILES takes precedence when both are set."),
    VulkanAddFiles => ("VK_ADD_DRIVER_FILES", "Adds Vulkan driver manifests to the normal search, unless a replacement driver list is set."),
    NvidiaCacheSkipCleanup => ("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP", "Prevents the NVIDIA OpenGL/Vulkan shader cache from pruning compiled shaders when its default size limit is reached."),
    NvidiaCacheSize => ("__GL_SHADER_DISK_CACHE_SIZE", "Sets NVIDIA's OpenGL and Vulkan shader disk cache maximum size in bytes."),
    MesaCacheMaxSize => ("MESA_SHADER_CACHE_MAX_SIZE", "Sets Mesa's maximum on-disk compiled-shader cache size (for example, 12G)."),
    AmdVulkanIcd => ("AMD_VULKAN_ICD", "Selects the AMD Vulkan ICD (such as RADV or AMDVLK) when multiple AMD drivers are installed."),
    RadvPerftest => ("RADV_PERFTEST", "Enables experimental Mesa RADV performance flags."),
    RadvDebug => ("RADV_DEBUG", "Enables Mesa RADV diagnostic or workaround flags; leftover debug options can reduce performance."),
    DxvkAsync => ("DXVK_ASYNC", "Requests asynchronous shader compilation. Ignored by upstream DXVK 2.x and 3.x (only supported by dxvk-gplasync forks)."),
    DxvkStateCache => ("DXVK_STATE_CACHE", "Controls DXVK's on-disk pipeline state cache. Disabling it can cause repeated shader stutter."),
    DxvkHdr => ("DXVK_HDR", "Exposes HDR display capabilities through DXVK's swapchain path."),
    DxvkHud => ("DXVK_HUD", "Displays DXVK's built-in on-screen diagnostic HUD."),
    DxvkFilterDeviceName => ("DXVK_FILTER_DEVICE_NAME", "Filters DXVK's enumerated GPUs to devices whose name contains this substring."),
    Mangohud => ("MANGOHUD", "Requests the MangoHud overlay via environment variable."),
    MangohudDlsym => ("MANGOHUD_DLSYM", "Requests MangoHud's dlsym hooking mode via environment variable."),
    EnableVkbasalt => ("ENABLE_VKBASALT", "Requests the vkBasalt Vulkan post-processing layer."),
    MesaVkWsiPresentMode => ("MESA_VK_WSI_PRESENT_MODE", "Overrides Mesa's Vulkan WSI swapchain presentation mode."),
}

impl Key {
    pub fn reference(self) -> &'static str {
        match self {
            Self::Vkd3dConfig => {
                "C038 · VKD3D configuration tokens\nhttps://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/include/private/config_flag_decl.h\nhttps://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/libs/vkd3d/device.c\nhttps://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/README.md#environment-variables\nStandard revision: 0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506\nThe same tokens are declared by the low-latency revision:\nhttps://github.com/netborg-afps/vkd3d-low-latency/blob/f4e0518cdd35fee0629e25367422bcbc17cbc122/include/private/config_flag_decl.h\nLow-latency revision: f4e0518cdd35fee0629e25367422bcbc17cbc122\nThese sources explain the request, not driver support, loaded component identity or a recommended tuning value."
            }
            Self::VulkanDisable
            | Self::VulkanSelect
            | Self::VulkanFiles
            | Self::VulkanLegacyFiles
            | Self::VulkanAddFiles => {
                "C037 · Khronos Vulkan-Loader · driver discovery and filters\nhttps://github.com/KhronosGroup/Vulkan-Loader/blob/71833aaa9d5c51329b898d82b2b0194f670c2ff6/docs/LoaderDriverInterface.md\nRevision: 71833aaa9d5c51329b898d82b2b0194f670c2ff6\nDriver filters require a loader built with Vulkan headers 1.3.234 or later. Select-filter matches override disable matches. Exclusive direct-driver loading bypasses these controls. The installed/active loader and inherited environment remain unverified."
            }
            Self::NvidiaOffload
            | Self::NvidiaOrder
            | Self::GlxVendor
            | Self::NvidiaCacheSkipCleanup
            | Self::NvidiaCacheSize => {
                "C030 · NVIDIA Linux Driver Documentation · PRIME render offload and shader disk cache\nhttps://download.nvidia.com/XFree86/Linux-x86_64/580.82.09/README/primerenderoffload.html\nNVIDIA's shader disk cache prunes entries by default unless __GL_SHADER_DISK_CACHE_SKIP_CLEANUP=1 is configured."
            }
            Self::Vkd3dDevice | Self::Vkd3dCache => {
                "VKD3D-Proton · revision 0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506\nhttps://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/README.md#environment-variables"
            }
            Self::DxvkAsync
            | Self::DxvkStateCache
            | Self::DxvkHdr
            | Self::DxvkHud
            | Self::DxvkFilterDeviceName => {
                "G001 · DXVK · environment variables\nhttps://github.com/doitsujin/dxvk/blob/a78a467cadb22bee928904290cf8e7921b121851/README.md"
            }
            Self::Mangohud | Self::MangohudDlsym => {
                "C016 · MangoHud 0.8.4 environment variables\nhttps://github.com/flightlessmango/MangoHud/tree/992103e4fb744897826de04ea00a2f71e7018214"
            }
            Self::EnableVkbasalt => {
                "vkBasalt · Vulkan post-processing layer\nhttps://github.com/DadSchoorse/vkBasalt"
            }
            _ => {
                "C029 · Mesa · environment-variable reference, checked 2026-11-16\nhttps://docs.mesa3d.org/envvars.html\nThe installed Mesa implementation and application use remain unverified."
            }
        }
    }

    pub fn private_path(self) -> bool {
        matches!(
            self,
            Self::Vkd3dCache | Self::VulkanFiles | Self::VulkanLegacyFiles | Self::VulkanAddFiles
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", schemars(rename = "GraphicsDeclaration"))]
pub struct Declaration {
    pub key: Key,
    /// Closed literal grammar only. None retains an unsupported declaration without its raw text.
    pub value: Option<String>,
    pub origin: Option<Origin>,
    pub selection: Selection,
    pub issue: Option<CollectionIssue>,
}

fn hex(text: &str, digits: usize) -> bool {
    text.len() == digits && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Reused at the display/evaluation boundary so crafted snapshots cannot expose strings.
pub fn literal(key: Key, raw: &str) -> Option<String> {
    gsa_launch::env_registry::graphics_literal(key.name(), raw)
}

/// Documented upstream VKD3D-Proton `VKD3D_CONFIG` token allowlist.
pub use gsa_launch::env_registry::{VKD3D_CONFIG_TOKENS, is_vkd3d_token};

pub fn config_description(value: Option<&str>) -> &'static str {
    match value {
        Some("descriptor_heap") => {
            "Requests an alternative way to track DirectX 12 graphics resources via VK_EXT_descriptor_heap. Driver and VKD3D-Proton support are required; opt-in only as this path can cause crashes in some DirectX 12 titles."
        }
        Some("no_descriptor_heap") => {
            "Disables VKD3D-Proton's VK_EXT_descriptor_heap path and falls back to the standard descriptor model. Use this to avoid descriptor-heap crashes on VKD3D-Proton builds where it is enabled by default."
        }
        Some("no_upload_hvv") => {
            "Keeps upload data out of CPU-accessible GPU memory. This workaround can reduce GPU performance."
        }
        Some("descriptor_heap,no_upload_hvv") => {
            "Requests descriptor-heap resource handling and keeps upload data out of CPU-accessible GPU memory. Each flag acts independently."
        }
        Some("") => {
            "No VKD3D flags are requested by this assignment. Built-in game workarounds and defaults may still apply."
        }
        Some(raw) if raw.split(',').any(|t| t == "no_descriptor_heap") => {
            "Disables VKD3D-Proton's descriptor-heap path alongside additional DirectX 12 configuration flags."
        }
        Some(raw) if raw.split(',').any(|t| t == "descriptor_heap") => {
            "Requests VKD3D-Proton's opt-in descriptor-heap path alongside additional DirectX 12 configuration flags."
        }
        _ => Key::Vkd3dConfig.description(),
    }
}

#[doc(hidden)]
pub fn record(
    layers: &mut Vec<Declaration>,
    key: &str,
    raw: &str,
    origin: &str,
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
        for d in layers {
            d.issue = Some(CollectionIssue::Limit);
        }
        return;
    }
    layers.push(Declaration {
        key,
        value: literal(key, raw),
        origin: Origin::parse(origin),
        selection,
        issue: None,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vkd3d_config_tokens_include_vkd3d_3_2_flags() {
        for token in [
            "breadcrumbs",
            "descriptor_heap_robustness",
            "dxr12",
            "force_raw_va_cbv",
            "no_gpu_upload_heap",
            "small_vram_rebar",
        ] {
            assert!(is_vkd3d_token(token), "missing VKD3D token {token}");
            assert!(VKD3D_CONFIG_TOKENS.contains(&token));
        }
    }
}
