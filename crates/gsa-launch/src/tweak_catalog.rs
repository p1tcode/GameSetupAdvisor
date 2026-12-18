//! Closed, allowlisted catalog of `gsa-run` launch profile tweaks, value grammars,
//! hardware/API relevance folding rules, and in-memory staging drafts.
//!
//! Strictly mirrors `crate::launch_profile::is_allowed_env_key` (all Tier-1 env keys) and
//! `crate::launch_profile::GsaWrapper` (2 wrappers). Never permits arbitrary variables
//! or CLI arguments.
use crate::{
    env_registry::{self, VKD3D_CONFIG_TOKENS},
    gamescope_profile::GsaGamescopeConfig,
    launch_profile::{
        ApplyOperation, GsaLaunchProfile, GsaWrapper, MAX_ENV_ENTRIES, is_allowed_env_key,
    },
};
use std::collections::{BTreeMap, BTreeSet};

pub const RADV_PERFTEST_TOKENS: &[&str] = &[
    "emulate_rt",
    "hic",
    "rt",
    "transfer_queue",
    "video_decode",
    "video_encode",
];

pub const RADV_DEBUG_TOKENS: &[&str] = &[
    "forcecompress",
    "llvm",
    "nocache",
    "nodcc",
    "nodynamicbounds",
    "nohiz",
    "novrsflatshading",
    "syncshaders",
    "zerovram",
];

pub const DXVK_HUD_FLAGS: &[&str] = &[
    "fps",
    "frametimes",
    "submissions",
    "drawcalls",
    "pipelines",
    "descriptors",
    "memory",
    "allocations",
    "gpuload",
    "version",
    "api",
    "cs",
    "compiler",
    "samplers",
];

pub const DXVK_CONFIG_PRESETS: &[&str] = &[
    "dxgi.syncInterval=0",
    "dxgi.syncInterval=1",
    "dxgi.maxFrameLatency=1",
    "dxvk.tearFree=True",
    "dxvk.maxFrameRate=60",
    "dxvk.maxFrameRate=120",
    "dxgi.enableHDR=True",
    "dxvk.latencySleep=True",
    "dxvk.disableNvLowLatency2=True",
];

pub const MANGOHUD_CONFIG_PRESETS: &[&str] = &[
    "fps_only",
    "no_display",
    "horizontal",
    "preset=1",
    "preset=2",
    "preset=3",
    "vsync=0",
    "vsync=1",
    "gl_vsync=0",
    "fps_limit=60",
    "fps_limit=120",
    "frame_timing=1",
    "cpu_temp",
    "gpu_temp",
    "vram",
    "ram",
];

pub const SDL_VIDEODRIVER_OPTIONS: &[(&str, &str)] = &[
    ("wayland", "Wayland"),
    ("x11", "X11"),
    ("wayland,x11", "Wayland, fallback X11"),
];

pub const SDL_AUDIO_DRIVER_OPTIONS: &[(&str, &str)] = &[
    ("pipewire", "PipeWire"),
    ("pulseaudio", "PulseAudio"),
    ("alsa", "ALSA"),
    ("pipewire,pulseaudio", "PipeWire, fallback PulseAudio"),
];

pub const FSR4_MODEL_OPTIONS: &[(&str, &str)] = &[
    ("fp8", "FP8 (RDNA 4 native)"),
    ("int8", "INT8 (RDNA 3)"),
    ("int8_lite", "INT8 Lite"),
    ("int8_rdna2", "INT8 RDNA 2"),
];

pub const WINE_AUDIO_DRIVER_OPTIONS: &[(&str, &str)] = &[
    ("pipewire", "PipeWire"),
    ("pulse", "PulseAudio"),
    ("alsa", "ALSA"),
    ("pipewire,pulse,alsa", "PipeWire, Pulse, ALSA"),
];

pub const VKD3D_FEATURE_LEVEL_OPTIONS: &[(&str, &str)] = &[
    ("12_2", "12_2 (Direct3D 12.2)"),
    ("12_1", "12_1 (Direct3D 12.1)"),
    ("12_0", "12_0 (Direct3D 12.0)"),
    ("11_1", "11_1 (Direct3D 11.1)"),
    ("11_0", "11_0 (Direct3D 11.0)"),
];

pub const WINE_CPU_TOPOLOGY_PRESETS: &[(&str, &str)] = &[
    ("4:0,1,2,3", "4 threads (0–3)"),
    ("6:0,1,2,3,4,5", "6 threads (0–5)"),
    ("8:0,1,2,3,4,5,6,7", "8 threads (0–7)"),
    ("12:0,1,2,3,4,5,6,7,8,9,10,11", "12 threads (0–11)"),
    (
        "16:0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15",
        "16 threads (0–15)",
    ),
];

pub const VULKAN_DRIVER_FILTERS: &[&str] = &[
    "*",
    "*.json",
    "*nvidia*",
    "*radeon*",
    "*intel*",
    "*amd*",
    "*lvp*",
    "*nouveau*",
    "*virtio*",
    "nvidia_icd.json",
    "radeon_icd.x86_64.json",
    "radeon_icd.i686.json",
    "intel_icd.x86_64.json",
    "intel_icd.i686.json",
    "intel_hasvk_icd.x86_64.json",
    "intel_hasvk_icd.i686.json",
    "lvp_icd.x86_64.json",
    "lvp_icd.i686.json",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TweakCategory {
    WrappersOverlaysSystem,
    ProtonRuntimeSync,
    DirectXRendering,
    ShaderCachesGpu,
    UpscalersNvapiLatency,
    ControllersCompat,
}

impl TweakCategory {
    pub const ALL: &'static [Self] = &[
        Self::WrappersOverlaysSystem,
        Self::ProtonRuntimeSync,
        Self::DirectXRendering,
        Self::ShaderCachesGpu,
        Self::UpscalersNvapiLatency,
        Self::ControllersCompat,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            Self::WrappersOverlaysSystem => "Wrappers, Overlays & System",
            Self::ProtonRuntimeSync => "Proton Runtime, Sync & Session",
            Self::DirectXRendering => "DirectX & Rendering",
            Self::ShaderCachesGpu => "Shader Caches & GPU Selection",
            Self::UpscalersNvapiLatency => "Upscalers, NVAPI & Latency",
            Self::ControllersCompat => "Controllers & Compatibility",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::WrappersOverlaysSystem => {
                "Power-profile wrappers, HUD overlays, and Vulkan swapchain present mode."
            }
            Self::ProtonRuntimeSync => {
                "Kernel sync, Wayland/HDR, PipeWire audio, and Wine architecture controls."
            }
            Self::DirectXRendering => {
                "VKD3D-Proton DirectX 12 options, DXVK translation, and WineD3D fallbacks."
            }
            Self::ShaderCachesGpu => {
                "Shader cache retention/sizing and GPU or Vulkan ICD selection."
            }
            Self::UpscalersNvapiLatency => {
                "DLSS/FSR/XeSS upgrades, NVAPI toggles, Reflex, and frame pacing."
            }
            Self::ControllersCompat => {
                "SDL controller routing and Mesa RADV performance/debug flags."
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TweakTarget {
    Env(&'static str),
    Wrapper(GsaWrapper),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TweakControl {
    Bool01,
    BoolTrueFalse,
    BoolOrVersionPin,
    Enum(&'static [(&'static str, &'static str)]),
    MultiToken(&'static [&'static str]),
    DxvkHud,
    SizeWithUnit,
    IntRange {
        min: i64,
        max: i64,
        presets: &'static [&'static str],
    },
    GpuSelector {
        allow_pci: bool,
        allow_index: bool,
        allow_list: bool,
    },
    Text {
        presets: &'static [&'static str],
        grammar_hint: &'static str,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VendorRelevance {
    Any,
    Nvidia,
    Amd,
    Mesa,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiRelevance {
    Any,
    D3d8,
    D3d11,
    D3d12,
}

#[derive(Clone, Copy, Debug)]
pub struct TweakSpec {
    pub id: &'static str,
    pub target: TweakTarget,
    pub category: TweakCategory,
    pub title: &'static str,
    pub description: &'static str,
    pub control: TweakControl,
    pub default_on: &'static str,
    pub vendor: VendorRelevance,
    pub api: ApiRelevance,
    pub debug_or_caution: bool,
    pub anti_cheat_caution: bool,
    pub badges: &'static [&'static str],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RelevanceContext {
    pub has_nvidia: bool,
    pub has_amd: bool,
    pub has_intel: bool,
    pub known_gpus: bool,
    pub has_d3d8: bool,
    pub has_d3d11: bool,
    pub has_d3d12: bool,
    pub known_apis: bool,
    pub has_anti_cheat: bool,
}

impl RelevanceContext {
    /// Returns true if a tweak belongs in the primary visible list for a category
    /// (rather than auto-folding into `More & Hardware/Debug Options`).
    pub fn is_primary_visible(&self, spec: &TweakSpec) -> bool {
        if spec.debug_or_caution {
            return false;
        }
        if self.known_gpus {
            match spec.vendor {
                VendorRelevance::Any => {}
                VendorRelevance::Nvidia => {
                    if !self.has_nvidia {
                        return false;
                    }
                }
                VendorRelevance::Amd => {
                    if !self.has_amd {
                        return false;
                    }
                }
                VendorRelevance::Mesa => {
                    if !self.has_amd && !self.has_intel {
                        return false;
                    }
                }
            }
        }
        if self.known_apis {
            match spec.api {
                ApiRelevance::Any => {}
                ApiRelevance::D3d8 => {
                    if !self.has_d3d8 {
                        return false;
                    }
                }
                ApiRelevance::D3d11 => {
                    if !self.has_d3d11 {
                        return false;
                    }
                }
                ApiRelevance::D3d12 => {
                    if !self.has_d3d12 {
                        return false;
                    }
                }
            }
        }
        true
    }
}

const PRESENT_MODES: &[(&str, &str)] = &[
    ("fifo", "FIFO"),
    ("fifo_relaxed", "FIFO Relaxed"),
    ("mailbox", "Mailbox"),
    ("immediate", "Immediate"),
];

const AMD_ICD_OPTIONS: &[(&str, &str)] = &[("RADV", "RADV"), ("AMDVLK", "AMDVLK")];

const NV_OPTIMUS_OPTIONS: &[(&str, &str)] =
    &[("NVIDIA_only", "NVIDIA"), ("non_NVIDIA_only", "Non-NVIDIA")];

const GLX_VENDOR_OPTIONS: &[(&str, &str)] = &[("nvidia", "NVIDIA"), ("mesa", "Mesa")];

#[allow(clippy::too_many_arguments)]
const fn env_spec(
    id: &'static str,
    category: TweakCategory,
    title: &'static str,
    description: &'static str,
    control: TweakControl,
    default_on: &'static str,
    vendor: VendorRelevance,
    api: ApiRelevance,
    debug_or_caution: bool,
    anti_cheat_caution: bool,
    badges: &'static [&'static str],
) -> TweakSpec {
    TweakSpec {
        id,
        target: TweakTarget::Env(id),
        category,
        title,
        description,
        control,
        default_on,
        vendor,
        api,
        debug_or_caution,
        anti_cheat_caution,
        badges,
    }
}

const fn wrapper_spec(
    wrapper: GsaWrapper,
    title: &'static str,
    description: &'static str,
    badges: &'static [&'static str],
) -> TweakSpec {
    TweakSpec {
        id: wrapper.binary_name(),
        target: TweakTarget::Wrapper(wrapper),
        category: TweakCategory::WrappersOverlaysSystem,
        title,
        description,
        control: TweakControl::Bool01,
        default_on: "1",
        vendor: VendorRelevance::Any,
        api: ApiRelevance::Any,
        debug_or_caution: false,
        anti_cheat_caution: false,
        badges,
    }
}

/// Complete closed catalog: 2 `GsaWrapper`s + all Tier-1 env keys from `env_vars.toml`.
pub const CATALOG: &[TweakSpec] = &[
    // ── 1. Wrappers, Overlays & System ────────────────────────────────────
    wrapper_spec(
        GsaWrapper::GamePerformance,
        "Power profile wrapper (game-performance)",
        "Switches the host power profile to performance while the game runs (CachyOS / power-profiles-daemon).",
        &["Wrapper", "CachyOS"],
    ),
    wrapper_spec(
        GsaWrapper::Gamemode,
        "Feral GameMode wrapper (gamemoderun)",
        "Applies Feral GameMode CPU governor and scheduler optimizations while the game runs.",
        &["Wrapper"],
    ),
    env_spec(
        "MANGOHUD",
        TweakCategory::WrappersOverlaysSystem,
        "Enable MangoHud Vulkan/OpenGL overlay",
        "Activates the MangoHud performance overlay via environment variable without needing a CLI wrapper.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        false,
        false,
        &["Overlay"],
    ),
    env_spec(
        "MANGOHUD_DLSYM",
        TweakCategory::WrappersOverlaysSystem,
        "MangoHud OpenGL dlsym hook",
        "Enables MangoHud's dlsym OpenGL loader hook for OpenGL titles that do not show the overlay normally.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Overlay", "Caution"],
    ),
    env_spec(
        "ENABLE_VKBASALT",
        TweakCategory::WrappersOverlaysSystem,
        "Enable vkBasalt post-processing",
        "Activates the vkBasalt Vulkan post-processing layer (CAS sharpening, SMAA, LUTs).",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        false,
        false,
        &["Overlay"],
    ),
    env_spec(
        "MESA_VK_WSI_PRESENT_MODE",
        TweakCategory::WrappersOverlaysSystem,
        "Mesa Vulkan swapchain present mode",
        "Overrides the Vulkan WSI presentation mode on Mesa drivers (FIFO, Mailbox, Immediate).",
        TweakControl::Enum(PRESENT_MODES),
        "mailbox",
        VendorRelevance::Mesa,
        ApiRelevance::Any,
        false,
        false,
        &["Mesa"],
    ),
    // ── 2. Proton Runtime, Sync & Session ─────────────────────────────────
    env_spec(
        "PROTON_USE_NTSYNC",
        TweakCategory::ProtonRuntimeSync,
        "Enable kernel NTSync synchronization",
        "Requests Linux kernel NTSync primitives for lower Wine/Proton synchronization overhead.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        false,
        false,
        &["Sync"],
    ),
    env_spec(
        "PROTON_ENABLE_WAYLAND",
        TweakCategory::ProtonRuntimeSync,
        "Enable Proton native Wayland driver",
        "Runs Wine/Proton natively on Wayland instead of XWayland.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        false,
        false,
        &["Wayland"],
    ),
    env_spec(
        "PROTON_ENABLE_HDR",
        TweakCategory::ProtonRuntimeSync,
        "Enable HDR output in Proton",
        "Exposes HDR display capabilities to the game (requires Wayland/Gamescope HDR compositor).",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        false,
        false,
        &["HDR"],
    ),
    env_spec(
        "ENABLE_HDR_WSI",
        TweakCategory::ProtonRuntimeSync,
        "Enable Vulkan HDR WSI layer",
        "Legacy third-party vk-hdr-layer Vulkan WSI extension (superseded on Mesa 25.1+ / NVIDIA 595+ native Wayland HDR).",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["HDR", "Legacy"],
    ),
    env_spec(
        "PROTON_USE_PIPEWIRE",
        TweakCategory::ProtonRuntimeSync,
        "Use native PipeWire audio driver",
        "Routes Proton audio directly through PipeWire instead of PulseAudio compatibility.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        false,
        false,
        &["Audio"],
    ),
    env_spec(
        "PROTON_USE_WOW64",
        TweakCategory::ProtonRuntimeSync,
        "Enable Wine WoW64 mode",
        "Runs 32-bit Windows games through Wine's 64-bit WoW64 thunking path.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        false,
        false,
        &["32-bit"],
    ),
    env_spec(
        "PROTON_FORCE_LARGE_ADDRESS_AWARE",
        TweakCategory::ProtonRuntimeSync,
        "Force Large Address Aware (32-bit >2 GB RAM)",
        "Allows compatible 32-bit Windows games to address up to 4 GB of memory.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        false,
        false,
        &["32-bit"],
    ),
    env_spec(
        "PROTON_HEAP_DELAY_FREE",
        TweakCategory::ProtonRuntimeSync,
        "Delay Wine heap memory freeing",
        "Compatibility workaround for games that suffer use-after-free crashes in Wine.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        false,
        false,
        &["Compat"],
    ),
    env_spec(
        "PROTON_HEAP_ZERO_MEMORY",
        TweakCategory::ProtonRuntimeSync,
        "Zero Wine heap allocations",
        "Workaround for games that read uninitialized heap memory.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Compat", "Caution"],
    ),
    env_spec(
        "PROTON_USE_WAYLAND",
        TweakCategory::ProtonRuntimeSync,
        "Alternative Wayland switch (legacy)",
        "Secondary Wayland variable checked after PROTON_ENABLE_WAYLAND in reviewed runners.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Legacy"],
    ),
    env_spec(
        "PROTON_NO_NTSYNC",
        TweakCategory::ProtonRuntimeSync,
        "Disable NTSync synchronization",
        "Forces Proton not to use kernel NTSync.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Sync", "Caution"],
    ),
    env_spec(
        "PROTON_NO_FSYNC",
        TweakCategory::ProtonRuntimeSync,
        "Disable FSync synchronization",
        "Forces Proton not to use futex2/FSync synchronization.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Sync", "Caution"],
    ),
    env_spec(
        "PROTON_NO_ESYNC",
        TweakCategory::ProtonRuntimeSync,
        "Disable ESync synchronization",
        "Forces Proton not to use eventfd ESync synchronization.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Sync", "Caution"],
    ),
    env_spec(
        "WINEFSYNC",
        TweakCategory::ProtonRuntimeSync,
        "Wine FSync toggle",
        "Direct Wine variable controlling FSync (for non-Proton Wine runners).",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Wine", "Sync"],
    ),
    env_spec(
        "WINEESYNC",
        TweakCategory::ProtonRuntimeSync,
        "Wine ESync toggle",
        "Direct Wine variable controlling ESync (for non-Proton Wine runners).",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Wine", "Sync"],
    ),
    env_spec(
        "WINE_DISABLE_FAST_SYNC",
        TweakCategory::ProtonRuntimeSync,
        "Disable Wine fast sync (NTSync)",
        "Disables Wine fast-sync/NTSync in non-Proton Wine builds.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Wine", "Caution"],
    ),
    env_spec(
        "PROTON_LOG",
        TweakCategory::ProtonRuntimeSync,
        "Write Proton debug log",
        "Writes a verbose Proton session log to your home directory (causes I/O overhead).",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Debug"],
    ),
    // ── 3. DirectX & Rendering ────────────────────────────────────────────
    env_spec(
        "VKD3D_CONFIG",
        TweakCategory::DirectXRendering,
        "VKD3D-Proton DirectX 12 flags",
        "Configures VKD3D-Proton flags such as descriptor_heap (DX12 performance optimization), no_descriptor_heap (opt-out on crashes), dxr, or upload_hvv.",
        TweakControl::MultiToken(VKD3D_CONFIG_TOKENS),
        "descriptor_heap",
        VendorRelevance::Any,
        ApiRelevance::D3d12,
        false,
        false,
        &["DX12"],
    ),
    env_spec(
        "VKD3D_SWAPCHAIN_PRESENT_MODE",
        TweakCategory::DirectXRendering,
        "VKD3D-Proton Vulkan present mode",
        "Overrides the Vulkan swapchain present mode for DirectX 12 games (IMMEDIATE disables VSync; MAILBOX uses triple-buffering; FIFO enforces VSync).",
        TweakControl::Enum(env_registry::VKD3D_SWAPCHAIN_PRESENT_MODES),
        "IMMEDIATE",
        VendorRelevance::Any,
        ApiRelevance::D3d12,
        false,
        false,
        &["DX12", "VSync"],
    ),
    env_spec(
        "PROTON_DXVK_D3D8",
        TweakCategory::DirectXRendering,
        "Use DXVK for Direct3D 8",
        "Translates Direct3D 8 titles through DXVK instead of WineD3D OpenGL.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::D3d8,
        false,
        false,
        &["D3D8"],
    ),
    env_spec(
        "DXVK_HDR",
        TweakCategory::DirectXRendering,
        "Expose HDR in DXVK",
        "Enables HDR swapchain support in DXVK for Direct3D 9–11 games.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::D3d11,
        false,
        false,
        &["DXVK", "HDR"],
    ),
    env_spec(
        "DXVK_HUD",
        TweakCategory::DirectXRendering,
        "DXVK on-screen diagnostic HUD",
        "Displays FPS, frametimes, GPU load, or shader pipeline counters inside DXVK.",
        TweakControl::DxvkHud,
        "fps",
        VendorRelevance::Any,
        ApiRelevance::D3d11,
        true,
        false,
        &["DXVK", "HUD"],
    ),
    env_spec(
        "VKD3D_VULKAN_DEVICE",
        TweakCategory::DirectXRendering,
        "VKD3D Vulkan device index",
        "Pins VKD3D-Proton DirectX 12 rendering to a specific Vulkan device index (0..255).",
        TweakControl::IntRange {
            min: 0,
            max: 255,
            presets: &["0", "1"],
        },
        "0",
        VendorRelevance::Any,
        ApiRelevance::D3d12,
        true,
        false,
        &["DX12", "Multi-GPU"],
    ),
    env_spec(
        "PROTON_USE_WINED3D",
        TweakCategory::DirectXRendering,
        "Force WineD3D OpenGL renderer",
        "Replaces DXVK with WineD3D OpenGL for D3D9–11 games (usually much slower; troubleshooting only).",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::D3d11,
        true,
        false,
        &["Caution", "Fallback"],
    ),
    env_spec(
        "PROTON_USE_WINED3D11",
        TweakCategory::DirectXRendering,
        "Force legacy WineD3D11 switch",
        "Older fallback switch checked when PROTON_USE_WINED3D is unset.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::D3d11,
        true,
        false,
        &["Legacy", "Caution"],
    ),
    env_spec(
        "DXVK_ASYNC",
        TweakCategory::DirectXRendering,
        "DXVK asynchronous shader compilation",
        "Fork-only flag (dxvk-gplasync); ignored by upstream DXVK 2.x/3.x.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::D3d11,
        true,
        false,
        &["Fork-only"],
    ),
    env_spec(
        "PROTON_NO_D3D11",
        TweakCategory::DirectXRendering,
        "Disable Direct3D 11 in Proton",
        "Forces multi-API games to fall back away from D3D11.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::D3d11,
        true,
        false,
        &["Caution"],
    ),
    env_spec(
        "PROTON_NO_D3D10",
        TweakCategory::DirectXRendering,
        "Disable Direct3D 10 in Proton",
        "Forces games to avoid the D3D10 path.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::D3d11,
        true,
        false,
        &["Caution"],
    ),
    // ── 4. Shader Caches & GPU Selection ──────────────────────────────────
    env_spec(
        "PROTON_LOCAL_SHADER_CACHE",
        TweakCategory::ShaderCachesGpu,
        "Enable per-game local shader cache",
        "Stores compiled shaders per game in Proton's local cache layout.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        false,
        false,
        &["Shaders"],
    ),
    env_spec(
        "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP",
        TweakCategory::ShaderCachesGpu,
        "Keep NVIDIA shader caches from pruning",
        "Prevents the NVIDIA driver from evicting compiled shaders when its default cap fills.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Nvidia,
        ApiRelevance::Any,
        false,
        false,
        &["NVIDIA", "Shaders"],
    ),
    env_spec(
        "__GL_SHADER_DISK_CACHE_SIZE",
        TweakCategory::ShaderCachesGpu,
        "NVIDIA shader cache size limit (bytes)",
        "Overrides NVIDIA's maximum shader disk cache size in bytes (e.g. 12884901888 for 12 GiB).",
        TweakControl::IntRange {
            min: 1024,
            max: 107_374_182_400,
            presets: &["4294967296", "12884901888", "21474836480"],
        },
        "12884901888",
        VendorRelevance::Nvidia,
        ApiRelevance::Any,
        false,
        false,
        &["NVIDIA", "Shaders"],
    ),
    env_spec(
        "MESA_SHADER_CACHE_MAX_SIZE",
        TweakCategory::ShaderCachesGpu,
        "Mesa shader cache maximum size",
        "Sets the maximum disk space Mesa keeps for compiled shaders (e.g. 12G).",
        TweakControl::SizeWithUnit,
        "12G",
        VendorRelevance::Mesa,
        ApiRelevance::Any,
        false,
        false,
        &["Mesa", "Shaders"],
    ),
    env_spec(
        "AMD_VULKAN_ICD",
        TweakCategory::ShaderCachesGpu,
        "Select AMD Vulkan ICD",
        "Chooses between Mesa RADV and AMDVLK when multiple AMD Vulkan drivers are installed (only needed for legacy/troubleshooting).",
        TweakControl::Enum(AMD_ICD_OPTIONS),
        "RADV",
        VendorRelevance::Amd,
        ApiRelevance::Any,
        true,
        false,
        &["Radeon", "Caution"],
    ),
    env_spec(
        "DRI_PRIME",
        TweakCategory::ShaderCachesGpu,
        "Mesa GPU selection (DRI_PRIME)",
        "Selects a Mesa GPU by index, PCI ID (VVVV:DDDD), or pci- address; trailing ! hides other GPUs.",
        TweakControl::GpuSelector {
            allow_pci: true,
            allow_index: true,
            allow_list: false,
        },
        "1",
        VendorRelevance::Mesa,
        ApiRelevance::Any,
        true,
        false,
        &["Mesa", "Multi-GPU"],
    ),
    env_spec(
        "MESA_VK_DEVICE_SELECT",
        TweakCategory::ShaderCachesGpu,
        "Mesa Vulkan device selection",
        "Chooses the preferred Vulkan GPU by PCI ID (VVVV:DDDD, optional trailing !) or 'list'.",
        TweakControl::GpuSelector {
            allow_pci: true,
            allow_index: false,
            allow_list: true,
        },
        "",
        VendorRelevance::Mesa,
        ApiRelevance::Any,
        true,
        false,
        &["Mesa", "Multi-GPU"],
    ),
    env_spec(
        "MESA_VK_DEVICE_SELECT_FORCE_DEFAULT_DEVICE",
        TweakCategory::ShaderCachesGpu,
        "Expose only Mesa default Vulkan GPU",
        "Restricts Mesa's Vulkan device-selection layer to expose only its default GPU.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Mesa,
        ApiRelevance::Any,
        true,
        false,
        &["Mesa", "Multi-GPU"],
    ),
    env_spec(
        "__NV_PRIME_RENDER_OFFLOAD",
        TweakCategory::ShaderCachesGpu,
        "NVIDIA PRIME render offload",
        "Requests offloading OpenGL/Vulkan rendering to the discrete NVIDIA GPU on hybrid laptops.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Nvidia,
        ApiRelevance::Any,
        true,
        false,
        &["NVIDIA", "Multi-GPU"],
    ),
    env_spec(
        "__VK_LAYER_NV_optimus",
        TweakCategory::ShaderCachesGpu,
        "NVIDIA Optimus Vulkan layer preference",
        "Controls whether the NVIDIA Optimus Vulkan layer prioritizes NVIDIA or non-NVIDIA GPUs.",
        TweakControl::Enum(NV_OPTIMUS_OPTIONS),
        "NVIDIA_only",
        VendorRelevance::Nvidia,
        ApiRelevance::Any,
        true,
        false,
        &["NVIDIA", "Multi-GPU"],
    ),
    env_spec(
        "__GLX_VENDOR_LIBRARY_NAME",
        TweakCategory::ShaderCachesGpu,
        "OpenGL GLX vendor library",
        "Selects the OpenGL GLX vendor library (nvidia or mesa) for hybrid GPU setups.",
        TweakControl::Enum(GLX_VENDOR_OPTIONS),
        "nvidia",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["OpenGL", "Multi-GPU"],
    ),
    env_spec(
        "VK_LOADER_DRIVERS_SELECT",
        TweakCategory::ShaderCachesGpu,
        "Vulkan loader driver select filter",
        "Limits Vulkan loader discovery to matching ICD manifest filters.",
        TweakControl::MultiToken(VULKAN_DRIVER_FILTERS),
        "*nvidia*",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Vulkan", "Caution"],
    ),
    env_spec(
        "VK_LOADER_DRIVERS_DISABLE",
        TweakCategory::ShaderCachesGpu,
        "Vulkan loader driver disable filter",
        "Excludes matching Vulkan ICD manifests from Vulkan loader discovery.",
        TweakControl::MultiToken(VULKAN_DRIVER_FILTERS),
        "*lvp*",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Vulkan", "Caution"],
    ),
    env_spec(
        "MESA_SHADER_CACHE_DISABLE",
        TweakCategory::ShaderCachesGpu,
        "Disable Mesa on-disk shader cache",
        "Disables Mesa's compiled shader cache (diagnostic use only; causes heavy stutter).",
        TweakControl::BoolTrueFalse,
        "true",
        VendorRelevance::Mesa,
        ApiRelevance::Any,
        true,
        false,
        &["Debug", "Caution"],
    ),
    env_spec(
        "DXVK_STATE_CACHE",
        TweakCategory::ShaderCachesGpu,
        "DXVK pipeline state cache toggle",
        "Controls DXVK's on-disk pipeline state cache (set 0 only for debugging corrupted caches).",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::D3d11,
        true,
        false,
        &["DXVK", "Debug"],
    ),
    env_spec(
        "LIBGL_ALWAYS_SOFTWARE",
        TweakCategory::ShaderCachesGpu,
        "Force Mesa software OpenGL",
        "Forces CPU software rendering for OpenGL (strictly for debugging).",
        TweakControl::BoolTrueFalse,
        "true",
        VendorRelevance::Mesa,
        ApiRelevance::Any,
        true,
        false,
        &["Debug", "Caution"],
    ),
    // ── 5. Upscalers, NVAPI & Latency ─────────────────────────────────────
    env_spec(
        "PROTON_DLSS_UPGRADE",
        TweakCategory::UpscalersNvapiLatency,
        "Automatically upgrade DLSS library",
        "Uses the runner's newer DLSS library or pinned version (e.g. 1, latest, 310.2.1) on NVIDIA RTX GPUs (avoid on strict anti-cheat titles).",
        TweakControl::BoolOrVersionPin,
        "1",
        VendorRelevance::Nvidia,
        ApiRelevance::Any,
        false,
        true,
        &["NVIDIA", "Upscaler"],
    ),
    env_spec(
        "PROTON_FSR4_UPGRADE",
        TweakCategory::UpscalersNvapiLatency,
        "Automatically upgrade FSR to FSR 4",
        "Uses the runner's FSR 4 replacement library or pinned version (e.g. 1, latest, 4.0.2) on supported AMD GPUs.",
        TweakControl::BoolOrVersionPin,
        "1",
        VendorRelevance::Amd,
        ApiRelevance::Any,
        false,
        true,
        &["Radeon", "Upscaler"],
    ),
    env_spec(
        "PROTON_FSR4_RDNA3_UPGRADE",
        TweakCategory::UpscalersNvapiLatency,
        "Enable FSR 4 RDNA 3 upgrade path",
        "Requests CachyOS Proton's RDNA 3 FSR 4 upgrade path or pinned version (experimental/caution on RDNA 3).",
        TweakControl::BoolOrVersionPin,
        "1",
        VendorRelevance::Amd,
        ApiRelevance::Any,
        true,
        true,
        &["Radeon", "CachyOS", "Caution"],
    ),
    env_spec(
        "PROTON_XESS_UPGRADE",
        TweakCategory::UpscalersNvapiLatency,
        "Automatically upgrade XeSS library",
        "Uses the runner's newer Intel XeSS library or pinned version (e.g. 1, latest, 2.0.1) for games shipping XeSS.",
        TweakControl::BoolOrVersionPin,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        false,
        true,
        &["Upscaler"],
    ),
    env_spec(
        "PROTON_VKD3D_LOWLATENCY",
        TweakCategory::UpscalersNvapiLatency,
        "Low-latency VKD3D frame pacing (DX12)",
        "Selects the runner's low-latency VKD3D-Proton build for tighter DX12 pacing.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::D3d12,
        false,
        false,
        &["DX12", "Latency"],
    ),
    env_spec(
        "PROTON_DXVK_LOWLATENCY",
        TweakCategory::UpscalersNvapiLatency,
        "Low-latency DXVK frame pacing (DX8–11)",
        "Selects the runner's low-latency DXVK build for tighter DX8–11 frame pacing.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::D3d11,
        false,
        false,
        &["DXVK", "Latency"],
    ),
    env_spec(
        "LOW_LATENCY_LAYER",
        TweakCategory::UpscalersNvapiLatency,
        "Enable Vulkan low-latency layer",
        "Exposes the Vulkan low-latency frame-pacing layer.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        false,
        false,
        &["Latency"],
    ),
    env_spec(
        "LOW_LATENCY_LAYER_REFLEX",
        TweakCategory::UpscalersNvapiLatency,
        "Expose Reflex via low-latency layer",
        "Translates NVIDIA Reflex calls through the Vulkan low-latency layer.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        false,
        false,
        &["Latency"],
    ),
    env_spec(
        "VKD3D_FRAME_RATE",
        TweakCategory::UpscalersNvapiLatency,
        "VKD3D-Proton frame-rate limit (DX12)",
        "Caps DX12 frame rate inside VKD3D-Proton (0 disables the cap).",
        TweakControl::IntRange {
            min: 0,
            max: 1000,
            presets: &["60", "120", "144", "165", "240"],
        },
        "120",
        VendorRelevance::Any,
        ApiRelevance::D3d12,
        false,
        false,
        &["DX12", "Pacing"],
    ),
    env_spec(
        "VKD3D_LOW_LATENCY_OFFSET",
        TweakCategory::UpscalersNvapiLatency,
        "VKD3D low-latency offset (microseconds)",
        "Fine-tunes the frame-pacing offset when using a low-latency VKD3D build.",
        TweakControl::IntRange {
            min: 0,
            max: 500,
            presets: &["0", "50", "100", "250", "500"],
        },
        "100",
        VendorRelevance::Any,
        ApiRelevance::D3d12,
        true,
        false,
        &["DX12", "Latency"],
    ),
    env_spec(
        "PROTON_NVIDIA_LIBS",
        TweakCategory::UpscalersNvapiLatency,
        "Enable Proton NVIDIA PhysX/CUDA libraries",
        "Enables additional NVIDIA compatibility libraries shipped with CachyOS Proton.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Nvidia,
        ApiRelevance::Any,
        false,
        false,
        &["NVIDIA", "CachyOS"],
    ),
    env_spec(
        "PROTON_USE_OPTISCALER",
        TweakCategory::UpscalersNvapiLatency,
        "Enable OptiScaler upscaler injection",
        "Injects OptiScaler to swap upscalers (do not use with anti-cheat titles).",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        true,
        &["Caution", "Anti-cheat"],
    ),
    env_spec(
        "PROTON_DLSS_INDICATOR",
        TweakCategory::UpscalersNvapiLatency,
        "Show DLSS debug indicator overlay",
        "Displays NVIDIA's on-screen DLSS debug watermark/telemetry.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Nvidia,
        ApiRelevance::Any,
        true,
        false,
        &["NVIDIA", "Debug"],
    ),
    env_spec(
        "PROTON_HIDE_NVIDIA_GPU",
        TweakCategory::UpscalersNvapiLatency,
        "Hide NVIDIA GPU from game",
        "Masks NVIDIA vendor identification (workaround for games with NVIDIA-specific bugs).",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Nvidia,
        ApiRelevance::Any,
        true,
        false,
        &["NVIDIA", "Compat"],
    ),
    env_spec(
        "PROTON_ENABLE_NVAPI",
        TweakCategory::UpscalersNvapiLatency,
        "Legacy Proton NVAPI switch",
        "Older NVAPI toggle; ignored by modern Proton scripts where NVAPI is on by default.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Nvidia,
        ApiRelevance::Any,
        true,
        false,
        &["Legacy"],
    ),
    env_spec(
        "PROTON_FORCE_NVAPI",
        TweakCategory::UpscalersNvapiLatency,
        "Force Proton NVAPI integration",
        "Forces Proton's dxvk-nvapi integration beyond default device heuristics.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Nvidia,
        ApiRelevance::Any,
        true,
        true,
        &["NVIDIA", "Caution"],
    ),
    env_spec(
        "PROTON_DISABLE_NVAPI",
        TweakCategory::UpscalersNvapiLatency,
        "Disable Proton NVAPI integration",
        "Disables dxvk-nvapi (disables DLSS/Reflex; useful if a game crashes in NVAPI).",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Nvidia,
        ApiRelevance::Any,
        true,
        false,
        &["NVIDIA", "Caution"],
    ),
    env_spec(
        "DXVK_ENABLE_NVAPI",
        TweakCategory::UpscalersNvapiLatency,
        "Enable DXVK-NVAPI directly",
        "Low-level dxvk-nvapi enable toggle for non-Proton Wine setups.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Nvidia,
        ApiRelevance::Any,
        true,
        false,
        &["NVAPI"],
    ),
    env_spec(
        "DXVK_NVAPI_ALLOW_OTHER_DRIVERS",
        TweakCategory::UpscalersNvapiLatency,
        "Allow DXVK-NVAPI on non-NVIDIA drivers",
        "Allows dxvk-nvapi to run on non-NVIDIA GPUs (e.g. with translation/upscaler layers).",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        true,
        &["NVAPI", "Caution"],
    ),
    env_spec(
        "DXVK_NVAPI_D3D12_NV_SHADER_EXTN",
        TweakCategory::UpscalersNvapiLatency,
        "DXVK-NVAPI D3D12 shader extensions",
        "Controls NVIDIA D3D12 shader extension reporting in dxvk-nvapi.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Nvidia,
        ApiRelevance::D3d12,
        true,
        false,
        &["NVIDIA", "NVAPI"],
    ),
    env_spec(
        "DXVK_NVAPI_VKREFLEX",
        TweakCategory::UpscalersNvapiLatency,
        "Enable DXVK-NVAPI Vulkan Reflex",
        "Controls NVIDIA Reflex via VK_NV_low_latency2 inside dxvk-nvapi.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Nvidia,
        ApiRelevance::Any,
        true,
        false,
        &["NVIDIA", "Latency"],
    ),
    env_spec(
        "DXVK_NVAPI_FAKE_VKREFLEX",
        TweakCategory::UpscalersNvapiLatency,
        "Fake Reflex support in DXVK-NVAPI",
        "Reports Reflex availability without native VK_NV_low_latency2 (troubleshooting only).",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Latency", "Caution"],
    ),
    env_spec(
        "DISABLE_DXVK_NVAPI_VKREFLEX",
        TweakCategory::UpscalersNvapiLatency,
        "Disable DXVK-NVAPI Reflex layer",
        "Disables the Vulkan Reflex layer inside dxvk-nvapi.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Nvidia,
        ApiRelevance::Any,
        true,
        false,
        &["Latency", "Caution"],
    ),
    env_spec(
        "DXVK_NVAPI_DRIVER_VERSION",
        TweakCategory::UpscalersNvapiLatency,
        "Override reported NVIDIA driver version",
        "Reports a specific 3–5 digit NVIDIA driver version number (100..99999) to games that reject Linux versions.",
        TweakControl::IntRange {
            min: 100,
            max: 99999,
            presets: &["57000", "58000"],
        },
        "58000",
        VendorRelevance::Nvidia,
        ApiRelevance::Any,
        true,
        false,
        &["NVIDIA", "Compat"],
    ),
    // ── 6. Controllers & Compatibility ────────────────────────────────────
    env_spec(
        "PROTON_USE_SDL",
        TweakCategory::ControllersCompat,
        "Use SDL for controller input",
        "Routes controller input through SDL instead of hidraw/Steam Input fallbacks.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        false,
        false,
        &["Controllers"],
    ),
    env_spec(
        "PROTON_PREFER_SDL",
        TweakCategory::ControllersCompat,
        "Prefer SDL controller input",
        "Legacy soft preference for SDL controller input (deprecated in favor of PROTON_USE_SDL).",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Controllers", "Legacy"],
    ),
    env_spec(
        "RADV_PERFTEST",
        TweakCategory::ControllersCompat,
        "Mesa RADV performance flags",
        "Enables optional Mesa RADV opt-in flags (transfer_queue, video_decode, emulate_rt, hic, rt, video_encode).",
        TweakControl::MultiToken(RADV_PERFTEST_TOKENS),
        "transfer_queue",
        VendorRelevance::Amd,
        ApiRelevance::Any,
        true,
        false,
        &["Radeon", "Caution"],
    ),
    env_spec(
        "RADV_DEBUG",
        TweakCategory::ControllersCompat,
        "Mesa RADV diagnostic/workaround flags",
        "Enables RADV debugging or workaround flags (leftover debug flags can hurt performance).",
        TweakControl::MultiToken(RADV_DEBUG_TOKENS),
        "nodcc",
        VendorRelevance::Amd,
        ApiRelevance::Any,
        true,
        false,
        &["Radeon", "Debug", "Caution"],
    ),
    // ── 7. Additional Safe Registry Grammars ──────────────────────────────
    env_spec(
        "MANGOHUD_CONFIG",
        TweakCategory::WrappersOverlaysSystem,
        "MangoHud overlay configuration",
        "Comma-separated MangoHud options (for example, fps_only, preset=2, vsync=0, fps_limit=120).",
        TweakControl::MultiToken(MANGOHUD_CONFIG_PRESETS),
        "fps_only",
        VendorRelevance::Any,
        ApiRelevance::Any,
        false,
        false,
        &["Overlay"],
    ),
    env_spec(
        "MANGOHUD_FPS_LIMIT",
        TweakCategory::WrappersOverlaysSystem,
        "MangoHud frame-rate limit",
        "Caps frame rate via MangoHud (0 disables the cap).",
        TweakControl::IntRange {
            min: 0,
            max: 1000,
            presets: &["0", "60", "120", "144", "165", "240"],
        },
        "60",
        VendorRelevance::Any,
        ApiRelevance::Any,
        false,
        false,
        &["Overlay", "Pacing"],
    ),
    env_spec(
        "DXVK_CONFIG",
        TweakCategory::DirectXRendering,
        "DXVK inline configuration overrides",
        "Semicolon-separated DXVK key=value overrides (for example, dxgi.syncInterval=0;dxgi.maxFrameRate=120).",
        TweakControl::MultiToken(DXVK_CONFIG_PRESETS),
        "dxgi.syncInterval=0",
        VendorRelevance::Any,
        ApiRelevance::D3d11,
        true,
        false,
        &["DXVK"],
    ),
    env_spec(
        "SDL_VIDEODRIVER",
        TweakCategory::WrappersOverlaysSystem,
        "SDL video backend driver",
        "Selects the SDL display backend for native Linux SDL games (wayland or x11).",
        TweakControl::Enum(SDL_VIDEODRIVER_OPTIONS),
        "wayland",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Wayland", "Display"],
    ),
    env_spec(
        "WINE_CPU_TOPOLOGY",
        TweakCategory::ProtonRuntimeSync,
        "Wine CPU topology affinity mask",
        "Limits visible logical CPUs for older or hybrid-CPU Windows games (<count>:<cpu_list>).",
        TweakControl::Enum(WINE_CPU_TOPOLOGY_PRESETS),
        "8:0,1,2,3,4,5,6,7",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["CPU", "Compat"],
    ),
    env_spec(
        "OBS_VKCAPTURE",
        TweakCategory::WrappersOverlaysSystem,
        "Enable OBS Vulkan game capture",
        "Activates the obs-vkcapture Vulkan capture layer for recording or streaming.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        false,
        false,
        &["Capture"],
    ),
    env_spec(
        "ENABLE_GAMESCOPE_WSI",
        TweakCategory::WrappersOverlaysSystem,
        "Enable Gamescope WSI Vulkan layer",
        "Controls the Gamescope WSI HDR/VRR Vulkan layer inside Gamescope sessions.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Gamescope", "WSI"],
    ),
    // ── 8. Late-2026 Stack Additions (Track 1 + Track 4) ──────────────────
    env_spec(
        "DXVK_FILTER_DEVICE_NAME",
        TweakCategory::ShaderCachesGpu,
        "Filter DXVK GPU by device name substring",
        "Selects the DXVK Vulkan device whose deviceName contains this substring (useful on hybrid GPU systems).",
        TweakControl::Text {
            presets: &["NVIDIA", "AMD", "Intel"],
            grammar_hint: "1..=64 printable ASCII characters without control or shell metacharacters.",
        },
        "",
        VendorRelevance::Any,
        ApiRelevance::D3d11,
        true,
        false,
        &["DXVK", "Multi-GPU"],
    ),
    env_spec(
        "DXVK_SHADER_CACHE",
        TweakCategory::ShaderCachesGpu,
        "DXVK shader cache toggle",
        "Controls DXVK's compiled shader cache (set 0 only for debugging shader cache corruption).",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::D3d11,
        true,
        false,
        &["DXVK", "Debug"],
    ),
    env_spec(
        "VKD3D_FEATURE_LEVEL",
        TweakCategory::DirectXRendering,
        "Override VKD3D-Proton Direct3D feature level",
        "Overrides the maximum Direct3D 12 feature level reported by VKD3D-Proton (e.g. 12_2, 12_1, 12_0).",
        TweakControl::Enum(VKD3D_FEATURE_LEVEL_OPTIONS),
        "12_2",
        VendorRelevance::Any,
        ApiRelevance::D3d12,
        true,
        false,
        &["DX12", "Caution"],
    ),
    env_spec(
        "VKD3D_DISABLE_EXTENSIONS",
        TweakCategory::DirectXRendering,
        "Disable specific Vulkan extensions in VKD3D-Proton",
        "Comma-separated Vulkan extension names (VK_*) to disable in VKD3D-Proton for troubleshooting.",
        TweakControl::Text {
            presets: &["VK_KHR_ray_tracing_pipeline", "VK_EXT_descriptor_buffer"],
            grammar_hint: "Comma-separated Vulkan extension names starting with VK_.",
        },
        "",
        VendorRelevance::Any,
        ApiRelevance::D3d12,
        true,
        false,
        &["DX12", "Debug"],
    ),
    env_spec(
        "NVPRESENT_ENABLE_SMOOTH_MOTION",
        TweakCategory::UpscalersNvapiLatency,
        "Enable NVIDIA Smooth Motion frame generation",
        "Enables NVIDIA driver-level Smooth Motion frame generation on NVIDIA 580+ drivers (do not combine with in-game DLSS Frame Generation).",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Nvidia,
        ApiRelevance::Any,
        false,
        false,
        &["NVIDIA", "FrameGen"],
    ),
    env_spec(
        "NVPRESENT_QUEUE_FAMILY",
        TweakCategory::UpscalersNvapiLatency,
        "NVIDIA Smooth Motion Vulkan queue family",
        "Selects the Vulkan queue family used by NVIDIA Smooth Motion presentation (graphics, compute, transfer, or 0..15).",
        TweakControl::Text {
            presets: &["graphics", "compute", "0", "1"],
            grammar_hint: "Queue family (graphics, compute, transfer) or index 0..=15.",
        },
        "graphics",
        VendorRelevance::Nvidia,
        ApiRelevance::Any,
        true,
        false,
        &["NVIDIA", "Caution"],
    ),
    env_spec(
        "DXVK_NVAPI_DRS_SETTINGS",
        TweakCategory::UpscalersNvapiLatency,
        "DXVK-NVAPI driver profile (DRS) overrides",
        "Comma-separated key=value NVIDIA Driver Settings (DRS) overrides passed through dxvk-nvapi.",
        TweakControl::Text {
            presets: &["NGX_DLSS_SR_OVERRIDE=on", "NGX_DLSS_RR_OVERRIDE=on"],
            grammar_hint: "Comma-separated key=value DRS entries (alphanumeric, _, .).",
        },
        "",
        VendorRelevance::Nvidia,
        ApiRelevance::Any,
        true,
        false,
        &["NVIDIA", "NVAPI"],
    ),
    env_spec(
        "__GL_SHADER_DISK_CACHE",
        TweakCategory::ShaderCachesGpu,
        "NVIDIA OpenGL/Vulkan shader disk cache toggle",
        "Enables (1) or disables (0) the NVIDIA driver's on-disk shader cache.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Nvidia,
        ApiRelevance::Any,
        true,
        false,
        &["NVIDIA", "Debug"],
    ),
    env_spec(
        "PROTON_FSR4_MODEL",
        TweakCategory::UpscalersNvapiLatency,
        "Select Proton FSR 4 quantization model",
        "Chooses the FSR 4 model variant (fp8 for RDNA 4, int8 / int8_lite / int8_rdna2 for RDNA 2/3).",
        TweakControl::Enum(FSR4_MODEL_OPTIONS),
        "fp8",
        VendorRelevance::Amd,
        ApiRelevance::Any,
        false,
        true,
        &["Radeon", "Upscaler"],
    ),
    env_spec(
        "PROTON_FSR4_INDICATOR",
        TweakCategory::UpscalersNvapiLatency,
        "Show FSR 4 debug indicator overlay",
        "Displays an on-screen FSR 4 watermark/status indicator.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Amd,
        ApiRelevance::Any,
        true,
        false,
        &["Radeon", "Debug"],
    ),
    env_spec(
        "PROTON_MLFG_UPGRADE",
        TweakCategory::UpscalersNvapiLatency,
        "Upgrade AMD ML Frame Generation library",
        "Upgrades AMD ML Frame Generation DLLs via the runner (1, latest, or version pin).",
        TweakControl::BoolOrVersionPin,
        "1",
        VendorRelevance::Amd,
        ApiRelevance::Any,
        false,
        true,
        &["Radeon", "Upscaler"],
    ),
    env_spec(
        "PROTON_NVIDIA_LIBS_NO_32BIT",
        TweakCategory::UpscalersNvapiLatency,
        "Skip 32-bit Proton NVIDIA libraries",
        "Enables 64-bit Proton NVIDIA PhysX/CUDA libraries without 32-bit counterparts.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Nvidia,
        ApiRelevance::Any,
        false,
        false,
        &["NVIDIA", "CachyOS"],
    ),
    env_spec(
        "PROTON_NO_STEAMINPUT",
        TweakCategory::ControllersCompat,
        "Disable Steam Input inside Proton",
        "Prevents Steam Input controller remapping inside Proton (useful when a game's native controller support conflicts).",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Controllers", "Caution"],
    ),
    env_spec(
        "PROTON_NO_WM_DECORATION",
        TweakCategory::ProtonRuntimeSync,
        "Disable Wine window manager decorations",
        "Requests borderless/undecorated Wine windows without WM titlebars.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Wayland", "Compat"],
    ),
    env_spec(
        "PROTON_MEDIA_FORCE_GST",
        TweakCategory::ProtonRuntimeSync,
        "Force GStreamer media foundation in Proton",
        "Forces Proton to route Windows Media Foundation playback through GStreamer.",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Media", "Compat"],
    ),
    env_spec(
        "WAYLANDDRV_PRIMARY_MONITOR",
        TweakCategory::ProtonRuntimeSync,
        "Wine Wayland primary monitor output",
        "Pins Wine's Wayland driver primary monitor to a specific output connector (e.g. DP-1, HDMI-A-1).",
        TweakControl::Text {
            presets: &["DP-1", "HDMI-A-1", "eDP-1"],
            grammar_hint: "Display output/connector name (e.g. DP-1, HDMI-A-1).",
        },
        "",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Wayland", "Display"],
    ),
    env_spec(
        "PROTON_WAYLAND_MONITOR",
        TweakCategory::ProtonRuntimeSync,
        "Proton Wayland target monitor output",
        "Selects the target Wayland output connector for Proton's native Wayland driver.",
        TweakControl::Text {
            presets: &["DP-1", "HDMI-A-1", "eDP-1"],
            grammar_hint: "Display output/connector name (e.g. DP-1, HDMI-A-1).",
        },
        "",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Wayland", "Display"],
    ),
    env_spec(
        "WINE_AUDIO_DRIVER",
        TweakCategory::ProtonRuntimeSync,
        "Wine audio driver backend",
        "Selects the Wine audio backend priority list (pipewire, pulse, alsa).",
        TweakControl::Enum(WINE_AUDIO_DRIVER_OPTIONS),
        "pipewire",
        VendorRelevance::Any,
        ApiRelevance::Any,
        false,
        false,
        &["Audio"],
    ),
    env_spec(
        "SteamDeck",
        TweakCategory::ControllersCompat,
        "Spoof Steam Deck environment",
        "Signals to games that they are running on Steam Deck (enables Deck presets/UI in supported titles).",
        TweakControl::Bool01,
        "1",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Compat"],
    ),
    env_spec(
        "WINEDEBUG",
        TweakCategory::ProtonRuntimeSync,
        "Wine debug logging channels",
        "Controls Wine diagnostic debug channels (e.g. -all to silence noise, or err+all for troubleshooting).",
        TweakControl::Text {
            presets: &["-all", "err+all", "warn+all", "+loaddll"],
            grammar_hint: "Comma-separated Wine debug channels (e.g. -all, err+all).",
        },
        "-all",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Wine", "Debug"],
    ),
    env_spec(
        "PULSE_LATENCY_MSEC",
        TweakCategory::ProtonRuntimeSync,
        "PulseAudio/PipeWire buffer latency (ms)",
        "Sets PulseAudio/PipeWire-Pulse client buffer latency in milliseconds (helps fix crackling audio in Wine/Proton).",
        TweakControl::IntRange {
            min: 1,
            max: 500,
            presets: &["20", "30", "60", "90"],
        },
        "60",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["Audio", "Compat"],
    ),
    env_spec(
        "SDL_VIDEO_DRIVER",
        TweakCategory::WrappersOverlaysSystem,
        "SDL3 video backend driver",
        "Selects the SDL3 display backend for native Linux SDL3 games (wayland or x11).",
        TweakControl::Enum(SDL_VIDEODRIVER_OPTIONS),
        "wayland",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["SDL3", "Wayland"],
    ),
    env_spec(
        "SDL_AUDIO_DRIVER",
        TweakCategory::WrappersOverlaysSystem,
        "SDL3 audio backend driver",
        "Selects the SDL3 audio backend (pipewire, pulseaudio, alsa).",
        TweakControl::Enum(SDL_AUDIO_DRIVER_OPTIONS),
        "pipewire",
        VendorRelevance::Any,
        ApiRelevance::Any,
        true,
        false,
        &["SDL3", "Audio"],
    ),
];

pub fn find_spec(id: &str) -> Option<&'static TweakSpec> {
    CATALOG.iter().find(|s| s.id == id)
}

pub fn specs_in_category(category: TweakCategory) -> impl Iterator<Item = &'static TweakSpec> {
    CATALOG.iter().filter(move |s| s.category == category)
}

/// Returns `true` when MangoHud is active via env var (`MANGOHUD=1`/`MANGOHUD_CONFIG`) or `MANGOHUD_DLSYM`.
pub fn mangohud_active_in_env(env: &BTreeMap<String, String>) -> bool {
    env.get("MANGOHUD").is_some_and(|v| v == "1")
        || env.contains_key("MANGOHUD_CONFIG")
        || env.get("MANGOHUD_DLSYM").is_some_and(|v| v == "1")
}

/// Validate and normalize a value against a tweak's closed grammar.
pub fn validate_control_value(spec: &TweakSpec, raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if let TweakTarget::Env(key) = spec.target {
        if !is_allowed_env_key(key) {
            return Err(format!("Disallowed environment key: {key}"));
        }
        crate::launch_profile::validate_env_value_basics(key, trimmed)?;
    }
    match spec.id {
        "DXVK_CONFIG" => return env_registry::validate_dxvk_config(trimmed),
        "MANGOHUD_CONFIG" => return env_registry::validate_mangohud_config(trimmed),
        "WINE_CPU_TOPOLOGY" => return env_registry::validate_wine_cpu_topology(trimmed),
        "DXVK_FILTER_DEVICE_NAME" => return env_registry::validate_safe_device_name(trimmed),
        "WAYLANDDRV_PRIMARY_MONITOR" | "PROTON_WAYLAND_MONITOR" => {
            return env_registry::validate_connector_name(trimmed);
        }
        "WINEDEBUG" => return env_registry::validate_winedebug(trimmed),
        "VKD3D_DISABLE_EXTENSIONS" => return env_registry::validate_vk_extensions(trimmed),
        "DXVK_NVAPI_DRS_SETTINGS" => return env_registry::validate_drs_settings(trimmed),
        "NVPRESENT_QUEUE_FAMILY" => return env_registry::validate_nvpresent_queue_family(trimmed),
        _ => {}
    }
    match spec.control {
        TweakControl::Bool01 => match trimmed {
            "0" | "1" => Ok(trimmed.to_owned()),
            _ => Err(format!("{} only accepts 0 or 1.", spec.id)),
        },
        TweakControl::BoolTrueFalse => match trimmed {
            "true" | "false" => Ok(trimmed.to_owned()),
            _ => Err(format!("{} only accepts true or false.", spec.id)),
        },
        TweakControl::BoolOrVersionPin => env_registry::validate_bool_or_version_pin(trimmed)
            .map_err(|msg| format!("{} invalid: {msg}", spec.id)),
        TweakControl::Enum(options) => {
            if let Some((canonical, _)) = options.iter().find(|(val, _)| {
                *val == trimmed
                    || (matches!(
                        spec.id,
                        "AMD_VULKAN_ICD"
                            | "VKD3D_SWAPCHAIN_PRESENT_MODE"
                            | "MESA_VK_WSI_PRESENT_MODE"
                            | "PROTON_FSR4_MODEL"
                            | "WINE_AUDIO_DRIVER"
                            | "SDL_VIDEO_DRIVER"
                            | "SDL_AUDIO_DRIVER"
                            | "SDL_VIDEODRIVER"
                    ) && val.eq_ignore_ascii_case(trimmed))
            }) {
                Ok((*canonical).to_owned())
            } else {
                Err(format!("Unsupported value '{trimmed}' for {}.", spec.id))
            }
        }
        TweakControl::MultiToken(allowed) => {
            if trimmed.is_empty() {
                return Err(format!("Select at least one flag for {}.", spec.id));
            }
            let mut tokens: Vec<&str> = Vec::new();
            for part in trimmed.split(',') {
                let p = part.trim();
                if p.is_empty() || !allowed.contains(&p) {
                    return Err(format!("Unsupported flag '{p}' for {}.", spec.id));
                }
                if !tokens.contains(&p) {
                    tokens.push(p);
                }
            }
            Ok(tokens.join(","))
        }
        TweakControl::DxvkHud => {
            if matches!(trimmed, "0" | "1" | "full") {
                return Ok(trimmed.to_owned());
            }
            if trimmed.is_empty() {
                return Err("Select a DXVK_HUD mode or at least one flag.".into());
            }
            let mut tokens: Vec<&str> = Vec::new();
            for part in trimmed.split(',') {
                let p = part.trim();
                if p.is_empty() || !env_registry::is_dxvk_hud_token(p) {
                    return Err(format!("Unsupported DXVK_HUD flag '{p}'."));
                }
                if !tokens.contains(&p) {
                    tokens.push(p);
                }
            }
            Ok(tokens.join(","))
        }
        TweakControl::SizeWithUnit => {
            let upper = trimmed.to_ascii_uppercase();
            let Some(digits) = upper.strip_suffix(['K', 'M', 'G']) else {
                return Err(format!(
                    "{} must end with K, M, or G (for example, 12G).",
                    spec.id
                ));
            };
            if digits.is_empty()
                || digits.len() > 4
                || !digits.bytes().all(|b| b.is_ascii_digit())
                || !digits.parse::<u32>().is_ok_and(|n| n > 0)
            {
                return Err(format!(
                    "{} must be 1..9999 followed by K, M, or G (for example, 12G).",
                    spec.id
                ));
            }
            Ok(upper)
        }
        TweakControl::IntRange { min, max, .. } => {
            let parsed = trimmed
                .parse::<i64>()
                .map_err(|_| format!("{} must be a whole number ({min}..{max}).", spec.id))?;
            if !(min..=max).contains(&parsed) {
                return Err(format!("{} must be between {min} and {max}.", spec.id));
            }
            Ok(parsed.to_string())
        }
        TweakControl::GpuSelector {
            allow_pci,
            allow_index,
            allow_list,
        } => {
            let key = match spec.id {
                "DRI_PRIME" | "MESA_VK_DEVICE_SELECT" => spec.id,
                _ => {
                    return Err(format!("Unsupported GPU selector key {}", spec.id));
                }
            };
            if allow_list && trimmed == "list" {
                return Ok("list".into());
            }
            let base = trimmed.strip_suffix('!').unwrap_or(trimmed);
            let is_index = !base.is_empty() && base.bytes().all(|b| b.is_ascii_digit());
            if is_index && !allow_index {
                return Err(format!(
                    "Numeric device index '{trimmed}' is not supported for {}.",
                    spec.id
                ));
            }
            if !is_index && !allow_pci {
                return Err(format!(
                    "PCI selector '{trimmed}' is not enabled for {}.",
                    spec.id
                ));
            }
            env_registry::graphics_literal(key, trimmed)
                .ok_or_else(|| format!("Invalid GPU selector '{trimmed}' for {}.", spec.id))
        }
        TweakControl::Text { .. } => Err(format!("No text validator configured for {}.", spec.id)),
    }
}

/// Tri-state representation of an environment variable in a single profile layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StagedEnvAction {
    Set(String),
    /// Per-game explicit unset (or global removal when in global map).
    Unset,
    /// Clear override from this profile layer (inherit Global in Per-Game; remove in Global).
    Clear,
}

/// Tri-state representation of a `GsaWrapper` in a single profile layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StagedWrapperAction {
    Enable,
    Disable,
    Clear,
}

/// Staged action for the typed Gamescope configuration layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StagedGamescopeAction {
    Set(Box<GsaGamescopeConfig>),
    Clear,
}

/// Effective tri-state display status for a single catalog tweak row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectiveRowState {
    NotSet,
    GlobalOnly(String),
    PerGameOverride(String),
    PerGameUnset,
}

/// Pure, zero-side-effect in-memory staging buffer for Global and/or Per-Game edits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StagedProfileDraft {
    pub global_env: BTreeMap<String, StagedEnvAction>,
    pub global_wrappers: BTreeMap<GsaWrapper, StagedWrapperAction>,
    pub global_enabled: Option<bool>,
    pub global_gamescope: Option<StagedGamescopeAction>,
    pub game_env: BTreeMap<String, StagedEnvAction>,
    pub game_wrappers: BTreeMap<GsaWrapper, StagedWrapperAction>,
    pub game_enabled: Option<bool>,
    pub game_gamescope: Option<StagedGamescopeAction>,
}

impl StagedProfileDraft {
    pub fn is_empty(&self) -> bool {
        self.global_env.is_empty()
            && self.global_wrappers.is_empty()
            && self.global_enabled.is_none()
            && self.global_gamescope.is_none()
            && self.game_env.is_empty()
            && self.game_wrappers.is_empty()
            && self.game_enabled.is_none()
            && self.game_gamescope.is_none()
    }

    pub fn change_count(&self) -> usize {
        self.global_env.len()
            + self.global_wrappers.len()
            + usize::from(self.global_enabled.is_some())
            + usize::from(self.global_gamescope.is_some())
            + self.game_env.len()
            + self.game_wrappers.len()
            + usize::from(self.game_enabled.is_some())
            + usize::from(self.game_gamescope.is_some())
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Compute the simulated `global.json` after applying staged Global changes.
    pub fn preview_global(&self, saved: Option<&GsaLaunchProfile>) -> GsaLaunchProfile {
        let mut p = saved.cloned().unwrap_or_default();
        if let Some(enabled) = self.global_enabled {
            p.enabled = enabled;
        }
        for (k, act) in &self.global_env {
            match act {
                StagedEnvAction::Set(v) => {
                    p.unset.remove(k);
                    p.custom_env.remove(k);
                    p.env.insert(k.clone(), v.clone());
                }
                StagedEnvAction::Unset | StagedEnvAction::Clear => {
                    p.env.remove(k);
                    p.custom_env.remove(k);
                    p.unset.remove(k);
                }
            }
        }
        for (w, act) in &self.global_wrappers {
            match act {
                StagedWrapperAction::Enable => {
                    p.disable_wrappers.remove(w);
                    if !p.wrappers.contains(w) {
                        p.wrappers.push(*w);
                    }
                }
                StagedWrapperAction::Disable | StagedWrapperAction::Clear => {
                    p.wrappers.retain(|x| x != w);
                    p.disable_wrappers.remove(w);
                }
            }
        }
        if let Some(gs) = &self.global_gamescope {
            match gs {
                StagedGamescopeAction::Set(cfg) if !cfg.is_empty() => {
                    p.gamescope = Some((**cfg).clone());
                }
                StagedGamescopeAction::Set(_) | StagedGamescopeAction::Clear => {
                    p.gamescope = None;
                }
            }
        }
        p
    }

    /// Compute the simulated `games/<key>.json` after applying staged Per-Game changes.
    pub fn preview_game(&self, saved: Option<&GsaLaunchProfile>) -> GsaLaunchProfile {
        let mut p = saved.cloned().unwrap_or_default();
        if let Some(enabled) = self.game_enabled {
            p.enabled = enabled;
        }
        for (k, act) in &self.game_env {
            match act {
                StagedEnvAction::Set(v) => {
                    p.unset.remove(k);
                    p.custom_env.remove(k);
                    p.env.insert(k.clone(), v.clone());
                }
                StagedEnvAction::Unset => {
                    p.env.remove(k);
                    p.custom_env.remove(k);
                    p.unset.insert(k.clone());
                }
                StagedEnvAction::Clear => {
                    p.env.remove(k);
                    p.custom_env.remove(k);
                    p.unset.remove(k);
                }
            }
        }
        for (w, act) in &self.game_wrappers {
            match act {
                StagedWrapperAction::Enable => {
                    p.disable_wrappers.remove(w);
                    if !p.wrappers.contains(w) {
                        p.wrappers.push(*w);
                    }
                }
                StagedWrapperAction::Disable => {
                    p.wrappers.retain(|x| x != w);
                    p.disable_wrappers.insert(*w);
                }
                StagedWrapperAction::Clear => {
                    p.wrappers.retain(|x| x != w);
                    p.disable_wrappers.remove(w);
                }
            }
        }
        if let Some(gs) = &self.game_gamescope {
            match gs {
                StagedGamescopeAction::Set(cfg) if !cfg.is_empty() => {
                    p.gamescope = Some((**cfg).clone());
                }
                StagedGamescopeAction::Set(_) | StagedGamescopeAction::Clear => {
                    p.gamescope = None;
                }
            }
        }
        p
    }

    /// Stage a Global env edit, removing the entry from the draft if it matches the saved profile.
    pub fn stage_global_env(
        &mut self,
        saved: Option<&GsaLaunchProfile>,
        key: &str,
        action: StagedEnvAction,
    ) -> Result<(), String> {
        let saved_val = saved.and_then(|p| p.env.get(key));
        let saved_custom = saved.is_some_and(|p| p.custom_env.contains_key(key));
        let saved_unset = saved.is_some_and(|p| p.unset.contains(key));
        let matches_saved = match &action {
            StagedEnvAction::Set(v) => {
                !saved_unset && !saved_custom && saved_val.is_some_and(|sv| sv == v)
            }
            StagedEnvAction::Unset | StagedEnvAction::Clear => {
                !saved_unset && !saved_custom && saved_val.is_none()
            }
        };
        if matches_saved {
            self.global_env.remove(key);
            return Ok(());
        }
        if matches!(action, StagedEnvAction::Set(_)) {
            let mut next = self.preview_global(saved);
            next.custom_env.remove(key);
            next.env.insert(key.to_owned(), String::new());
            if next.env.len().saturating_add(next.custom_env.len()) > MAX_ENV_ENTRIES {
                return Err(format!(
                    "Global profile already has {MAX_ENV_ENTRIES} environment entries (the maximum supported by gsa-run)."
                ));
            }
        }
        self.global_env.insert(key.to_owned(), action);
        Ok(())
    }

    pub fn stage_global_wrapper(
        &mut self,
        saved: Option<&GsaLaunchProfile>,
        wrapper: GsaWrapper,
        action: StagedWrapperAction,
    ) {
        let saved_on = saved.is_some_and(|p| p.wrappers.contains(&wrapper));
        let saved_off = saved.is_some_and(|p| p.disable_wrappers.contains(&wrapper));
        let matches_saved = match action {
            StagedWrapperAction::Enable => saved_on && !saved_off,
            StagedWrapperAction::Disable | StagedWrapperAction::Clear => !saved_on && !saved_off,
        };
        if matches_saved {
            self.global_wrappers.remove(&wrapper);
        } else {
            self.global_wrappers.insert(wrapper, action);
        }
    }

    pub fn stage_global_enabled(&mut self, saved: Option<&GsaLaunchProfile>, enabled: bool) {
        let saved_enabled = saved.is_none_or(|p| p.enabled);
        if saved_enabled == enabled {
            self.global_enabled = None;
        } else {
            self.global_enabled = Some(enabled);
        }
    }

    /// Stage a Per-Game env edit, removing from the draft if it matches the saved game profile.
    pub fn stage_game_env(
        &mut self,
        saved: Option<&GsaLaunchProfile>,
        key: &str,
        action: StagedEnvAction,
    ) -> Result<(), String> {
        let saved_val = saved.and_then(|p| p.env.get(key));
        let saved_custom = saved.is_some_and(|p| p.custom_env.contains_key(key));
        let saved_unset = saved.is_some_and(|p| p.unset.contains(key));
        let matches_saved = match &action {
            StagedEnvAction::Set(v) => {
                !saved_unset && !saved_custom && saved_val.is_some_and(|sv| sv == v)
            }
            StagedEnvAction::Unset => saved_unset && !saved_custom && saved_val.is_none(),
            StagedEnvAction::Clear => !saved_unset && !saved_custom && saved_val.is_none(),
        };
        if matches_saved {
            self.game_env.remove(key);
            return Ok(());
        }
        if matches!(action, StagedEnvAction::Set(_)) {
            let mut next = self.preview_game(saved);
            next.custom_env.remove(key);
            next.env.insert(key.to_owned(), String::new());
            if next.env.len().saturating_add(next.custom_env.len()) > MAX_ENV_ENTRIES {
                return Err(format!(
                    "Per-game profile already has {MAX_ENV_ENTRIES} environment entries (the maximum supported by gsa-run)."
                ));
            }
        }
        self.game_env.insert(key.to_owned(), action);
        Ok(())
    }

    pub fn stage_game_wrapper(
        &mut self,
        saved: Option<&GsaLaunchProfile>,
        wrapper: GsaWrapper,
        action: StagedWrapperAction,
    ) {
        let saved_on = saved.is_some_and(|p| p.wrappers.contains(&wrapper));
        let saved_off = saved.is_some_and(|p| p.disable_wrappers.contains(&wrapper));
        let matches_saved = match action {
            StagedWrapperAction::Enable => saved_on && !saved_off,
            StagedWrapperAction::Disable => saved_off && !saved_on,
            StagedWrapperAction::Clear => !saved_on && !saved_off,
        };
        if matches_saved {
            self.game_wrappers.remove(&wrapper);
        } else {
            self.game_wrappers.insert(wrapper, action);
        }
    }

    pub fn stage_game_enabled(&mut self, saved: Option<&GsaLaunchProfile>, enabled: bool) {
        let saved_enabled = saved.is_none_or(|p| p.enabled);
        if saved_enabled == enabled {
            self.game_enabled = None;
        } else {
            self.game_enabled = Some(enabled);
        }
    }

    pub fn stage_global_gamescope(
        &mut self,
        saved: Option<&GsaLaunchProfile>,
        next: Option<GsaGamescopeConfig>,
    ) -> Result<(), String> {
        let normalized = next.filter(|c| !c.is_empty());
        if let Some(cfg) = &normalized {
            cfg.validate()?;
        }
        let saved_gs = saved
            .and_then(|p| p.gamescope.as_ref())
            .filter(|c| !c.is_empty());
        if normalized.as_ref() == saved_gs {
            self.global_gamescope = None;
        } else {
            self.global_gamescope = Some(match normalized {
                Some(cfg) => StagedGamescopeAction::Set(Box::new(cfg)),
                None => StagedGamescopeAction::Clear,
            });
        }
        Ok(())
    }

    pub fn stage_game_gamescope(
        &mut self,
        saved: Option<&GsaLaunchProfile>,
        next: Option<GsaGamescopeConfig>,
    ) -> Result<(), String> {
        let normalized = next.filter(|c| !c.is_empty());
        if let Some(cfg) = &normalized {
            cfg.validate()?;
        }
        let saved_gs = saved
            .and_then(|p| p.gamescope.as_ref())
            .filter(|c| !c.is_empty());
        if normalized.as_ref() == saved_gs {
            self.game_gamescope = None;
        } else {
            self.game_gamescope = Some(match normalized {
                Some(cfg) => StagedGamescopeAction::Set(Box::new(cfg)),
                None => StagedGamescopeAction::Clear,
            });
        }
        Ok(())
    }

    /// Convert staged edits into `(global_ops, per_game_ops)` for `launch_profile::build_apply_plan`.
    pub fn to_apply_operations(&self) -> (Vec<ApplyOperation>, Vec<ApplyOperation>) {
        let mut global_ops = Vec::new();
        if let Some(enabled) = self.global_enabled {
            global_ops.push(ApplyOperation::SetProfileEnabled { enabled });
        }
        for (key, act) in &self.global_env {
            match act {
                StagedEnvAction::Set(value) => global_ops.push(ApplyOperation::SetEnv {
                    key: key.clone(),
                    value: value.clone(),
                }),
                StagedEnvAction::Unset | StagedEnvAction::Clear => {
                    global_ops.push(ApplyOperation::ClearEnv { key: key.clone() });
                }
            }
        }
        for (wrapper, act) in &self.global_wrappers {
            match act {
                StagedWrapperAction::Enable => {
                    global_ops.push(ApplyOperation::EnableWrapper { wrapper: *wrapper });
                }
                StagedWrapperAction::Disable | StagedWrapperAction::Clear => {
                    global_ops.push(ApplyOperation::ClearWrapper { wrapper: *wrapper });
                }
            }
        }
        if let Some(gs) = &self.global_gamescope {
            match gs {
                StagedGamescopeAction::Set(cfg) => {
                    global_ops.push(ApplyOperation::SetGamescope(cfg.clone()));
                }
                StagedGamescopeAction::Clear => {
                    global_ops.push(ApplyOperation::ClearGamescope);
                }
            }
        }

        let mut game_ops = Vec::new();
        if let Some(enabled) = self.game_enabled {
            game_ops.push(ApplyOperation::SetProfileEnabled { enabled });
        }
        for (key, act) in &self.game_env {
            match act {
                StagedEnvAction::Set(value) => game_ops.push(ApplyOperation::SetEnv {
                    key: key.clone(),
                    value: value.clone(),
                }),
                StagedEnvAction::Unset => {
                    game_ops.push(ApplyOperation::RemoveEnv { key: key.clone() });
                }
                StagedEnvAction::Clear => {
                    game_ops.push(ApplyOperation::ClearEnv { key: key.clone() });
                }
            }
        }
        for (wrapper, act) in &self.game_wrappers {
            match act {
                StagedWrapperAction::Enable => {
                    game_ops.push(ApplyOperation::EnableWrapper { wrapper: *wrapper });
                }
                StagedWrapperAction::Disable => {
                    game_ops.push(ApplyOperation::DisableWrapper { wrapper: *wrapper });
                }
                StagedWrapperAction::Clear => {
                    game_ops.push(ApplyOperation::ClearWrapper { wrapper: *wrapper });
                }
            }
        }
        if let Some(gs) = &self.game_gamescope {
            match gs {
                StagedGamescopeAction::Set(cfg) => {
                    game_ops.push(ApplyOperation::SetGamescope(cfg.clone()));
                }
                StagedGamescopeAction::Clear => {
                    game_ops.push(ApplyOperation::ClearGamescope);
                }
            }
        }
        (global_ops, game_ops)
    }

    /// Compute effective tri-state status for a catalog target across Global and Per-Game layers.
    pub fn effective_row_state(
        &self,
        saved_global: Option<&GsaLaunchProfile>,
        saved_game: Option<&GsaLaunchProfile>,
        target: TweakTarget,
    ) -> EffectiveRowState {
        let g = self.preview_global(saved_global);
        let p = self.preview_game(saved_game);
        match target {
            TweakTarget::Env(key) => {
                if p.enabled && p.unset.contains(key) {
                    EffectiveRowState::PerGameUnset
                } else if p.enabled
                    && let Some(v) = p.env.get(key)
                {
                    EffectiveRowState::PerGameOverride(v.clone())
                } else if g.enabled
                    && let Some(v) = g.env.get(key)
                {
                    EffectiveRowState::GlobalOnly(v.clone())
                } else {
                    EffectiveRowState::NotSet
                }
            }
            TweakTarget::Wrapper(wrapper) => {
                if p.enabled && p.disable_wrappers.contains(&wrapper) {
                    EffectiveRowState::PerGameUnset
                } else if p.enabled && p.wrappers.contains(&wrapper) {
                    EffectiveRowState::PerGameOverride("on".into())
                } else if g.enabled && g.wrappers.contains(&wrapper) {
                    EffectiveRowState::GlobalOnly("on".into())
                } else {
                    EffectiveRowState::NotSet
                }
            }
        }
    }
}

/// Returns the set of all env key names present in `CATALOG`.
pub fn catalog_env_keys() -> BTreeSet<&'static str> {
    CATALOG
        .iter()
        .filter_map(|s| match s.target {
            TweakTarget::Env(k) => Some(k),
            TweakTarget::Wrapper(_) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launch_profile::{
        GsaProfileStore, apply_plan, build_apply_plan, build_global_apply_plan,
    };

    #[test]
    fn catalog_matches_allowlist_bijectively_with_valid_defaults_and_no_duplicates() {
        let mut seen_ids = BTreeSet::new();
        for spec in CATALOG {
            assert!(seen_ids.insert(spec.id), "duplicate tweak id {}", spec.id);
            if let TweakTarget::Env(key) = spec.target {
                assert!(
                    is_allowed_env_key(key),
                    "catalog key {key} is NOT in launch_profile::is_allowed_env_key"
                );
                if spec.default_on.is_empty() {
                    assert!(
                        matches!(
                            key,
                            "MESA_VK_DEVICE_SELECT"
                                | "DXVK_FILTER_DEVICE_NAME"
                                | "WAYLANDDRV_PRIMARY_MONITOR"
                                | "PROTON_WAYLAND_MONITOR"
                                | "VKD3D_DISABLE_EXTENSIONS"
                                | "DXVK_NVAPI_DRS_SETTINGS"
                        ),
                        "unexpected empty default_on for {key}"
                    );
                } else {
                    let normalized = validate_control_value(spec, spec.default_on)
                        .unwrap_or_else(|e| panic!("default_on failed for {key}: {e}"));
                    crate::launch_profile::validate_env_value(key, &normalized)
                        .unwrap_or_else(|e| panic!("validate_env_value failed for {key}: {e}"));
                }
            }
        }

        let env_keys = catalog_env_keys();
        let expected_tier1: BTreeSet<&'static str> = env_registry::tier1_keys().collect();
        assert_eq!(
            env_keys, expected_tier1,
            "tweak_catalog must match env_vars.toml tier1 keys bijectively"
        );
        for entry in env_registry::registry() {
            if entry.private_path {
                assert!(
                    !env_keys.contains(entry.key),
                    "private_path key {} must NOT be in tweak_catalog",
                    entry.key
                );
            }
        }
    }

    #[test]
    fn staged_draft_roundtrips_global_per_game_revert_and_empty_file_cleanup() {
        let tmp = tempfile::tempdir().unwrap();
        let store = GsaProfileStore::with_root(tmp.path().join("launch"));

        // 1. Global-only apply via build_global_apply_plan
        let mut draft = StagedProfileDraft::default();
        draft
            .stage_global_env(None, "PROTON_USE_NTSYNC", StagedEnvAction::Set("1".into()))
            .unwrap();
        draft.stage_global_wrapper(
            None,
            GsaWrapper::GamePerformance,
            StagedWrapperAction::Enable,
        );
        let (g_ops, p_ops) = draft.to_apply_operations();
        assert!(p_ops.is_empty());
        let g_plan = build_global_apply_plan(&store, &g_ops).unwrap();
        apply_plan(&store, &g_plan).unwrap();

        let saved_g = store.load_global().unwrap().unwrap();
        assert_eq!(
            saved_g.env.get("PROTON_USE_NTSYNC").map(String::as_str),
            Some("1")
        );
        assert!(saved_g.wrappers.contains(&GsaWrapper::GamePerformance));

        // 2. Per-game override + unset, then ClearEnv reverts to Global and deletes empty file
        let mut game_draft = StagedProfileDraft::default();
        game_draft
            .stage_game_env(
                None,
                "VKD3D_CONFIG",
                StagedEnvAction::Set("descriptor_heap".into()),
            )
            .unwrap();
        game_draft
            .stage_game_env(None, "PROTON_USE_NTSYNC", StagedEnvAction::Unset)
            .unwrap();
        assert_eq!(
            game_draft.effective_row_state(
                Some(&saved_g),
                None,
                TweakTarget::Env("PROTON_USE_NTSYNC")
            ),
            EffectiveRowState::PerGameUnset
        );
        let (g2, p2) = game_draft.to_apply_operations();
        let plan2 = build_apply_plan(&store, "steam-native-1234", &g2, &p2).unwrap();
        apply_plan(&store, &plan2).unwrap();
        let saved_p = store.load_game("steam-native-1234").unwrap().unwrap();
        assert!(saved_p.unset.contains("PROTON_USE_NTSYNC"));

        // Now clear both per-game entries -> file becomes empty + enabled => deleted cleanly!
        let mut clear_draft = StagedProfileDraft::default();
        clear_draft
            .stage_game_env(Some(&saved_p), "VKD3D_CONFIG", StagedEnvAction::Clear)
            .unwrap();
        clear_draft
            .stage_game_env(Some(&saved_p), "PROTON_USE_NTSYNC", StagedEnvAction::Clear)
            .unwrap();
        let (g3, p3) = clear_draft.to_apply_operations();
        let plan3 = build_apply_plan(&store, "steam-native-1234", &g3, &p3).unwrap();
        assert!(plan3.game_delete);
        apply_plan(&store, &plan3).unwrap();
        assert!(store.load_game("steam-native-1234").unwrap().is_none());
    }

    #[test]
    fn relevance_folding_hides_cross_vendor_wrong_api_and_debug_by_default() {
        let amd_d3d11 = RelevanceContext {
            has_amd: true,
            known_gpus: true,
            has_d3d11: true,
            known_apis: true,
            ..Default::default()
        };
        assert!(!amd_d3d11.is_primary_visible(find_spec("PROTON_DLSS_UPGRADE").unwrap()));
        assert!(amd_d3d11.is_primary_visible(find_spec("PROTON_FSR4_UPGRADE").unwrap()));
        assert!(!amd_d3d11.is_primary_visible(find_spec("VKD3D_CONFIG").unwrap()));
        assert!(!amd_d3d11.is_primary_visible(find_spec("DXVK_HUD").unwrap()));
        assert!(!amd_d3d11.is_primary_visible(find_spec("DXVK_STATE_CACHE").unwrap()));
        assert!(!amd_d3d11.is_primary_visible(find_spec("RADV_DEBUG").unwrap()));
        assert!(find_spec("DXVK_FRAME_RATE").is_none());
    }

    #[test]
    fn catalog_hardening_fixes_device_select_latency_offset_debug_and_radv_defaults() {
        let mesa_sel = find_spec("MESA_VK_DEVICE_SELECT").unwrap();
        assert_eq!(mesa_sel.default_on, "");
        assert_ne!(mesa_sel.default_on, "list");
        assert!(validate_control_value(mesa_sel, "").is_err());
        assert!(matches!(
            mesa_sel.control,
            TweakControl::GpuSelector {
                allow_pci: true,
                allow_index: false,
                allow_list: true,
            }
        ));
        assert!(validate_control_value(mesa_sel, "1002:744c!").is_ok());
        assert!(validate_control_value(mesa_sel, "0").is_err());

        let ll_offset = find_spec("VKD3D_LOW_LATENCY_OFFSET").unwrap();
        assert_eq!(ll_offset.default_on, "100");
        assert!(matches!(
            ll_offset.control,
            TweakControl::IntRange {
                min: 0,
                max: 500,
                ..
            }
        ));
        assert!(validate_control_value(ll_offset, "100").is_ok());
        assert!(validate_control_value(ll_offset, "-1").is_err());
        assert!(validate_control_value(ll_offset, "1000").is_err());

        assert!(find_spec("DXVK_FRAME_RATE").is_none());
        assert!(find_spec("PROTON_VKD3D_HEAP").is_none());
        assert!(find_spec("GAMEID").is_none());
        assert!(find_spec("STORE").is_none());
        assert!(find_spec("DXVK_HUD").unwrap().debug_or_caution);
        for demoted in [
            "DXVK_STATE_CACHE",
            "ENABLE_HDR_WSI",
            "AMD_VULKAN_ICD",
            "PROTON_FSR4_RDNA3_UPGRADE",
            "PROTON_PREFER_SDL",
        ] {
            assert!(
                find_spec(demoted).unwrap().debug_or_caution,
                "{demoted} must be marked debug_or_caution"
            );
        }

        for upscaler in [
            "PROTON_DLSS_UPGRADE",
            "PROTON_FSR4_UPGRADE",
            "PROTON_FSR4_RDNA3_UPGRADE",
            "PROTON_XESS_UPGRADE",
            "PROTON_MLFG_UPGRADE",
        ] {
            let spec = find_spec(upscaler).unwrap();
            assert_eq!(spec.control, TweakControl::BoolOrVersionPin, "{upscaler}");
            assert_eq!(validate_control_value(spec, "0").unwrap(), "0");
            assert_eq!(validate_control_value(spec, "1").unwrap(), "1");
            assert_eq!(validate_control_value(spec, "latest").unwrap(), "latest");
            assert_eq!(validate_control_value(spec, "310.2.1").unwrap(), "310.2.1");
            assert_eq!(validate_control_value(spec, "v4.0.2").unwrap(), "v4.0.2");
            assert!(validate_control_value(spec, "bad;pin").is_err());
        }

        let dxvk_cfg = find_spec("DXVK_CONFIG").unwrap();
        let all_presets = DXVK_CONFIG_PRESETS.join(";");
        assert!(validate_control_value(dxvk_cfg, &all_presets).is_ok());

        let vkd3d_cfg = find_spec("VKD3D_CONFIG").unwrap();
        assert!(
            validate_control_value(
                vkd3d_cfg,
                "dxr12,small_vram_rebar,no_gpu_upload_heap,descriptor_heap_robustness,force_raw_va_cbv,breadcrumbs"
            )
            .is_ok()
        );

        let radv = find_spec("RADV_PERFTEST").unwrap();
        assert_eq!(radv.default_on, "transfer_queue");
        for obsolete in ["aco", "gpl", "nggc", "sam"] {
            assert!(
                !RADV_PERFTEST_TOKENS.contains(&obsolete),
                "obsolete token {obsolete} should not be in RADV_PERFTEST_TOKENS"
            );
        }
        assert!(RADV_PERFTEST_TOKENS.contains(&"hic"));
        assert!(validate_control_value(radv, "transfer_queue,hic").is_ok());
    }

    #[test]
    fn staged_draft_counts_custom_env_toward_capacity_and_clears_custom_env_in_previews() {
        let mut saved = GsaLaunchProfile::new_empty();
        for i in 0..MAX_ENV_ENTRIES {
            saved
                .set_custom_env(format!("CUSTOM_KEY_{i:02}"), "1")
                .unwrap();
        }
        // Adding a new Tier 1 key beyond MAX_ENV_ENTRIES (counting env + custom_env) must fail.
        let mut global_draft = StagedProfileDraft::default();
        assert!(
            global_draft
                .stage_global_env(
                    Some(&saved),
                    "PROTON_USE_NTSYNC",
                    StagedEnvAction::Set("1".into()),
                )
                .is_err()
        );
        let mut game_draft = StagedProfileDraft::default();
        assert!(
            game_draft
                .stage_game_env(
                    Some(&saved),
                    "PROTON_USE_NTSYNC",
                    StagedEnvAction::Set("1".into()),
                )
                .is_err()
        );

        // Replacing an existing custom_env key with a Tier 1 env key keeps total at MAX_ENV_ENTRIES.
        let mut replace_saved = GsaLaunchProfile::new_empty();
        for i in 0..(MAX_ENV_ENTRIES - 1) {
            replace_saved
                .set_custom_env(format!("CUSTOM_KEY_{i:02}"), "1")
                .unwrap();
        }
        replace_saved
            .set_custom_env("PROTON_USE_NTSYNC", "0")
            .unwrap();
        let mut promote_draft = StagedProfileDraft::default();
        promote_draft
            .stage_global_env(
                Some(&replace_saved),
                "PROTON_USE_NTSYNC",
                StagedEnvAction::Set("1".into()),
            )
            .unwrap();
        let preview = promote_draft.preview_global(Some(&replace_saved));
        assert!(!preview.custom_env.contains_key("PROTON_USE_NTSYNC"));
        assert_eq!(
            preview.env.get("PROTON_USE_NTSYNC").map(String::as_str),
            Some("1")
        );
        assert!(preview.validate().is_ok());

        // Clear and Unset on a key present in saved.custom_env must actually stage and clear custom_env.
        let mut clear_global = StagedProfileDraft::default();
        clear_global
            .stage_global_env(
                Some(&replace_saved),
                "PROTON_USE_NTSYNC",
                StagedEnvAction::Clear,
            )
            .unwrap();
        assert_eq!(clear_global.change_count(), 1);
        let cleared_g = clear_global.preview_global(Some(&replace_saved));
        assert!(!cleared_g.custom_env.contains_key("PROTON_USE_NTSYNC"));
        assert!(cleared_g.validate().is_ok());

        let mut unset_game = StagedProfileDraft::default();
        unset_game
            .stage_game_env(
                Some(&replace_saved),
                "PROTON_USE_NTSYNC",
                StagedEnvAction::Unset,
            )
            .unwrap();
        assert_eq!(unset_game.change_count(), 1);
        let unset_p = unset_game.preview_game(Some(&replace_saved));
        assert!(!unset_p.custom_env.contains_key("PROTON_USE_NTSYNC"));
        assert!(unset_p.unset.contains("PROTON_USE_NTSYNC"));
        assert!(unset_p.validate().is_ok());

        let mut clear_game = StagedProfileDraft::default();
        clear_game
            .stage_game_env(
                Some(&replace_saved),
                "PROTON_USE_NTSYNC",
                StagedEnvAction::Clear,
            )
            .unwrap();
        assert_eq!(clear_game.change_count(), 1);
        let cleared_p = clear_game.preview_game(Some(&replace_saved));
        assert!(!cleared_p.custom_env.contains_key("PROTON_USE_NTSYNC"));
        assert!(!cleared_p.unset.contains("PROTON_USE_NTSYNC"));
        assert!(cleared_p.validate().is_ok());
    }

    #[test]
    fn effective_row_state_ignores_paused_global_profile() {
        let mut paused_global = GsaLaunchProfile::new_empty();
        paused_global.enabled = false;
        paused_global
            .env
            .insert("PROTON_USE_NTSYNC".into(), "1".into());
        paused_global.wrappers.push(GsaWrapper::GamePerformance);

        let draft = StagedProfileDraft::default();
        assert_eq!(
            draft.effective_row_state(
                Some(&paused_global),
                None,
                TweakTarget::Env("PROTON_USE_NTSYNC"),
            ),
            EffectiveRowState::NotSet
        );
        assert_eq!(
            draft.effective_row_state(
                Some(&paused_global),
                None,
                TweakTarget::Wrapper(GsaWrapper::GamePerformance),
            ),
            EffectiveRowState::NotSet
        );

        let mut active_global = paused_global.clone();
        active_global.enabled = true;
        assert_eq!(
            draft.effective_row_state(
                Some(&active_global),
                None,
                TweakTarget::Env("PROTON_USE_NTSYNC"),
            ),
            EffectiveRowState::GlobalOnly("1".into())
        );
        assert_eq!(
            draft.effective_row_state(
                Some(&active_global),
                None,
                TweakTarget::Wrapper(GsaWrapper::GamePerformance),
            ),
            EffectiveRowState::GlobalOnly("on".into())
        );

        // Per-game overrides still apply even when global is paused.
        let mut game = GsaLaunchProfile::new_empty();
        game.env.insert("PROTON_USE_NTSYNC".into(), "1".into());
        assert_eq!(
            draft.effective_row_state(
                Some(&paused_global),
                Some(&game),
                TweakTarget::Env("PROTON_USE_NTSYNC"),
            ),
            EffectiveRowState::PerGameOverride("1".into())
        );
    }
}
