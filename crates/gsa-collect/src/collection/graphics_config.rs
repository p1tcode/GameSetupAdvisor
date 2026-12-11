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
            Self::DxvkAsync | Self::DxvkStateCache | Self::DxvkHdr | Self::DxvkHud => {
                "G001 · DXVK · environment variables\nhttps://github.com/doitsujin/dxvk/blob/a78a467cadb22bee928904290cf8e7921b121851/README.md"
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
    if key == Key::Vkd3dConfig {
        return config_tokens(raw).map(|tokens| tokens.join(","));
    }
    if matches!(
        key,
        Key::VulkanFiles | Key::VulkanLegacyFiles | Key::VulkanAddFiles
    ) {
        return (!raw.is_empty() && raw.len() <= 4096 && !raw.chars().any(char::is_control))
            .then(|| "<private path list>".into());
    }
    if matches!(key, Key::VulkanDisable | Key::VulkanSelect) {
        return driver_filter(raw);
    }
    if key == Key::Vkd3dCache {
        return (!raw.is_empty() && raw.len() <= 4096 && !raw.chars().any(char::is_control))
            .then(|| if raw == "0" { "0" } else { "<private path>" }.into());
    }
    if key == Key::MesaCacheMaxSize {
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
    if key == Key::NvidiaCacheSize {
        return (!raw.is_empty()
            && raw.len() <= 15
            && raw.bytes().all(|b| b.is_ascii_digit())
            && raw.parse::<u64>().is_ok_and(|n| n >= 1024))
        .then(|| raw.to_owned());
    }
    if raw.len() > 32 {
        return None;
    }
    if matches!(key, Key::MesaCache | Key::Software) {
        return match raw.to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" => Some("true".into()),
            "0" | "false" | "no" => Some("false".into()),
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
        Key::Vkd3dCache | Key::Vkd3dConfig | Key::MesaCacheMaxSize | Key::NvidiaCacheSize => {
            unreachable!("handled before scalar validation")
        }
        Key::MesaCache | Key::Software => unreachable!("handled above"),
        Key::MesaOnly
        | Key::NvidiaOffload
        | Key::NvidiaCacheSkipCleanup
        | Key::DxvkAsync
        | Key::DxvkStateCache
        | Key::DxvkHdr => matches!(raw, "0" | "1"),
        Key::AmdVulkanIcd => matches!(raw, "RADV" | "AMDVLK"),
        Key::RadvPerftest => {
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
        Key::RadvDebug => {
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
        Key::DxvkHud => {
            !raw.is_empty()
                && raw.split(',').all(|t| {
                    matches!(
                        t,
                        "0" | "1"
                            | "full"
                            | "fps"
                            | "frametimes"
                            | "devinfo"
                            | "memory"
                            | "gpuload"
                            | "version"
                            | "api"
                            | "compiler"
                            | "pipelines"
                    )
                })
        }
        Key::NvidiaOrder => matches!(raw, "NVIDIA_only" | "non_NVIDIA_only"),
        Key::GlxVendor => matches!(raw, "nvidia" | "mesa"),
        Key::Vkd3dDevice => index(raw),
        Key::VulkanDisable
        | Key::VulkanSelect
        | Key::VulkanFiles
        | Key::VulkanLegacyFiles
        | Key::VulkanAddFiles => unreachable!("handled above"),
        Key::MesaDevice => raw == "list" || device(value),
        Key::DriPrime => {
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
    };
    valid.then(|| raw.to_owned())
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
pub(crate) fn config_tokens(raw: &str) -> Option<Vec<&str>> {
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

// A closed vocabulary preserves useful common filters without exporting arbitrary
// manifest filenames. Unknown filters still remain present and withhold advice.
fn driver_filter(raw: &str) -> Option<String> {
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
