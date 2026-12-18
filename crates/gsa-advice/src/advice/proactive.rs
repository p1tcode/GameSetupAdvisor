//! Proactive, evidence-backed Proton, upscaler, driver, DXVK, and CPU-wrapper rules.
//! Every recommendation requires real collected proofs (game binaries, scanned Proton
//! script, host/kernel/distro capabilities) and provides exact reversible undo steps.
use super::{Action, Context, Finding, Operation, Value, action};
use gsa_collect::{
    collection::{
        Area, AutomaticReport, DistroFamily, InstallationKind, LaunchPlatform, Launcher, Wrapper,
        graphics::Component,
        graphics_config::{self, Key as GKey},
        launcher_config,
        proton_config::{self, Key as PKey},
    },
    inspection::{Library, PeFormat},
};
use gsa_core::model::GpuVendor;

mod cpu;
mod graphics;
mod proton;
mod upscalers;
use cpu::{
    eval_amd_x3d_vcache_mode, eval_flatpak_sandbox_overrides_many, eval_headless_display,
    eval_hybrid_pe_topology, eval_low_disk_space, eval_memory_swap_health, eval_power_wrapper,
    eval_scaling_driver_policy_many,
};
use graphics::{
    eval_amd_dpm_low, eval_amd_vulkan_icd, eval_gamescope_double_upscaling,
    eval_gamescope_nvidia_upscale_fifo, eval_gpu_rebar_and_pcie_many,
    eval_launcher_dxvk_vkd3d_disabled_many, eval_launcher_nvapi_disabled,
    eval_leftover_debug_flags, eval_nvidia_module_health_many, eval_nvidia_shader_cache_many,
    eval_obsolete_dxvk_many, eval_proton_no_d3d11_on_d3d11_only, eval_shader_cache_size,
    eval_smooth_motion_dlss_fg_conflict, eval_vkd3d_dxr_unsupported, eval_vrr_not_capable,
};
#[doc(hidden)]
pub use graphics::{
    gamescope_double_upscaling_filter, gamescope_double_upscaling_summary,
    gamescope_nvidia_upscale_summary,
};
use proton::{
    eval_dxvk_d3d8, eval_hdr_many, eval_launcher_anticheat_runtime_many, eval_local_shader_cache,
    eval_lutris_missing_umu, eval_missing_umu_runtime, eval_ntsync, eval_nvapi_policy,
    eval_optiscaler_anticheat_many, eval_pipewire, eval_prefix_arch_mismatch,
    eval_prefix_dll_overrides, eval_retired_vkd3d_heap, eval_sdl_alias, eval_unsupported_flag,
    eval_wayland, eval_wow64_and_laa_many,
};
use upscalers::{eval_dlss_upgrade, eval_fsr4_upgrade, eval_xess_upgrade};

#[doc(hidden)]
pub fn is_proactive_rule(rule_id: &str) -> bool {
    matches!(
        rule_id,
        "proton.ntsync"
            | "proton.wayland"
            | "proton.hdr_prerequisites"
            | "proton.dlss_upgrade"
            | "proton.fsr4_upgrade"
            | "proton.xess_upgrade"
            | "proton.local_shader_cache"
            | "proton.wow64_and_laa"
            | "proton.pipewire"
            | "proton.dxvk_d3d8"
            | "proton.nvapi_policy"
            | "proton.optiscaler_anticheat"
            | "proton.sdl_alias"
            | "proton.unsupported_flag"
            | "proton.local_protonfix_overlap"
            | "proton.outdated_runner"
            | "proton.stale_prefix_version"
            | "proton.missing_wrapper"
            | "proton.missing_steam_runtime"
            | "proton.launcher_anticheat_runtime"
            | "proton.lutris_missing_umu"
            | "proton.missing_umu_runtime"
            | "proton.prefix_arch_mismatch"
            | "proton.prefix_dll_overrides"
            | "proton.retired_vkd3d_heap"
            | "pacing.conflicting_fps_caps"
            | "graphics.nvidia_shader_cache"
            | "graphics.shader_cache_size"
            | "graphics.obsolete_dxvk"
            | "graphics.leftover_debug_flags"
            | "graphics.amd_vulkan_icd"
            | "graphics.vulkan_icd_health"
            | "graphics.hybrid_prime_offload"
            | "graphics.obsolete_radv_perftest"
            | "graphics.nvapi_capability"
            | "graphics.gamescope_nvidia_upscale_fifo"
            | "graphics.gamescope_double_upscaling"
            | "graphics.launcher_dxvk_vkd3d_disabled"
            | "graphics.launcher_nvapi_disabled"
            | "graphics.vkd3d_dxr_unsupported"
            | "graphics.proton_no_d3d11_on_d3d11_only"
            | "graphics.gpu_rebar_and_pcie"
            | "graphics.nvidia_module_health"
            | "graphics.amd_dpm_low"
            | "graphics.vrr_not_capable"
            | "graphics.smooth_motion_dlss_fg_conflict"
            | "cpu.power_wrapper"
            | "cpu.windows_filesystem"
            | "cpu.vm_max_map_count"
            | "cpu.split_lock_mitigate"
            | "cpu.rlimit_nofile"
            | "cpu.sched_ext_conflict"
            | "cpu.scaling_driver_policy"
            | "cpu.amd_x3d_vcache_mode"
            | "cpu.hybrid_pe_topology"
            | "cpu.flatpak_sandbox_overrides"
            | "cpu.low_disk_space"
            | "cpu.memory_swap_health"
            | "cpu.headless_display"
    )
}

#[doc(hidden)]
pub fn rule_summary(
    rule_id: &str,
    operation: Operation,
    target: &str,
) -> Option<(&'static str, &'static str)> {
    rule_summary_with_basis(rule_id, operation, target, &[])
}

#[doc(hidden)]
pub fn rule_summary_with_basis(
    rule_id: &str,
    operation: Operation,
    target: &str,
    basis: &[String],
) -> Option<(&'static str, &'static str)> {
    let basis_has = |needle: &str| basis.iter().any(|b| b.contains(needle));
    if operation == Operation::RemoveDeclaration {
        match rule_id {
            "proton.dlss_upgrade" => {
                if basis_has("were detected in the game installation") {
                    return Some((
                        "Remove PROTON_DLSS_UPGRADE (anti-cheat detected)",
                        "Anti-cheat files were detected in this game — replacing signed DLSS DLLs can trigger integrity failures or kicks.",
                    ));
                }
                if basis_has("no NVIDIA GPU") {
                    return Some((
                        "Remove PROTON_DLSS_UPGRADE (no NVIDIA GPU)",
                        "No NVIDIA GPU was detected on this system, so PROTON_DLSS_UPGRADE has no effect.",
                    ));
                }
                if basis_has("GTX 10/16-series") {
                    return Some((
                        "Remove PROTON_DLSS_UPGRADE (non-RTX GPU)",
                        "Your detected NVIDIA GPU lacks DLSS Tensor Cores, so DLSS upgrades are not supported.",
                    ));
                }
                if basis_has("found only Streamline Reflex DLLs") {
                    return Some((
                        "Remove PROTON_DLSS_UPGRADE (Reflex only — no DLSS DLLs)",
                        "Completed binary inspection found only Streamline Reflex DLLs and no DLSS super-resolution or frame-generation libraries.",
                    ));
                }
                if basis_has("found no DLSS") {
                    return Some((
                        "Remove PROTON_DLSS_UPGRADE (no DLSS DLLs found)",
                        "Completed binary inspection found no DLSS libraries in this game, while leaving PROTON_DLSS_UPGRADE enabled still copies DLSS files into the prefix.",
                    ));
                }
            }
            "proton.xess_upgrade" => {
                if basis_has("were detected in the game installation") {
                    return Some((
                        "Remove PROTON_XESS_UPGRADE (anti-cheat detected)",
                        "Anti-cheat files were detected in this game — replacing signed XeSS DLLs can trigger integrity failures or kicks.",
                    ));
                }
                if basis_has("found no XeSS DLLs") {
                    return Some((
                        "Remove PROTON_XESS_UPGRADE (no XeSS DLLs found)",
                        "Completed binary inspection found no Intel XeSS libraries in this game, while leaving PROTON_XESS_UPGRADE enabled still copies XeSS files into the prefix.",
                    ));
                }
            }
            "proton.fsr4_upgrade" => {
                if basis_has("were detected in the game installation") {
                    return Some((
                        "Remove FSR 4 upgrade flag (anti-cheat detected)",
                        "Anti-cheat files were detected in this game — replacing upscaler DLLs can trigger integrity errors or kicks.",
                    ));
                }
                if basis_has("no AMD GPU") {
                    return Some((
                        "Remove FSR 4 upgrade flag (no AMD GPU)",
                        "No AMD GPU was detected on this system, so Proton FSR 4 upgrades have no effect.",
                    ));
                }
                if basis_has("RDNA 2, Steam Deck") {
                    return Some((
                        "Remove FSR 4 upgrade flag (unsupported AMD GPU)",
                        "FSR 4 requires an AMD RDNA 3 or RDNA 4 GPU and is not supported on RDNA 2 or older hardware.",
                    ));
                }
                if basis_has("requires PROTON_FSR4_RDNA3_UPGRADE=1") {
                    return Some((
                        "Remove PROTON_FSR4_UPGRADE (RDNA 3 requires PROTON_FSR4_RDNA3_UPGRADE=1)",
                        "AMD RDNA 3 GPUs lack native FP8 WMMA and require PROTON_FSR4_RDNA3_UPGRADE=1 instead of PROTON_FSR4_UPGRADE=1.",
                    ));
                }
                if basis_has("supports native FP8 WMMA") {
                    return Some((
                        "Remove PROTON_FSR4_RDNA3_UPGRADE (RDNA 4 supports PROTON_FSR4_UPGRADE=1)",
                        "AMD RDNA 4 GPUs support native FSR 4 via PROTON_FSR4_UPGRADE=1 instead of RDNA 3 emulation.",
                    ));
                }
                if basis_has("found only legacy FSR") {
                    return Some((
                        "Remove FSR 4 upgrade flag (legacy FSR only)",
                        "Completed binary inspection found only legacy FSR 2.x/3.0 DLLs; FSR 4 upgrades require FSR 3.1+ libraries.",
                    ));
                }
                if basis_has("found no upgradable AMD FidelityFX FSR 3.1+") {
                    return Some((
                        "Remove FSR 4 upgrade flag (no FSR 3.1+ DLLs found)",
                        "Completed binary inspection found no upgradable AMD FidelityFX FSR 3.1+ libraries in this game.",
                    ));
                }
            }
            _ => {}
        }
    }
    Some(match (rule_id, operation, target) {
        ("proton.ntsync", Operation::Set, _) => (
            "Enable kernel NTSync synchronization",
            "Uses Linux's native NT synchronization driver (ntsync device) to cut Windows threading overhead and improve frame-time consistency.",
        ),
        ("proton.ntsync", Operation::Keep, _) => (
            "Keep kernel NTSync enabled",
            "Both your kernel and selected Proton build support NTSync for low-overhead thread synchronization.",
        ),
        ("proton.ntsync", Operation::RemoveDeclaration, "WINE_DISABLE_FAST_SYNC") => (
            "Remove WINE_DISABLE_FAST_SYNC override",
            "WINE_DISABLE_FAST_SYNC=1 disables fast sync (NTSync/FSync) and directly conflicts with PROTON_USE_NTSYNC=1.",
        ),
        (
            "proton.ntsync",
            Operation::RemoveDeclaration,
            "PROTON_NO_FSYNC"
            | "PROTON_NO_ESYNC"
            | "WINEFSYNC"
            | "WINEESYNC"
            | "proton.ntsync_conflicts",
        ) => (
            "Remove conflicting FSync or ESync overrides",
            "PROTON_USE_NTSYNC=1 supersedes FSync and ESync switches, and WINEFSYNC or WINEESYNC conflicts with kernel NTSync.",
        ),
        ("proton.ntsync", Operation::RemoveDeclaration, _) => (
            "Remove ineffective or conflicting NTSync flag",
            "The host kernel lacks ntsync support or a conflicting PROTON_NO_NTSYNC override is also set.",
        ),
        ("proton.wayland", Operation::Set, _) => (
            "Opt in to Proton's native Wayland driver",
            "Bypasses XWayland for native Wayland display and HDR, but disables Steam Overlay.",
        ),
        ("proton.wayland", Operation::Keep, _) => (
            "Keep Proton's native Wayland driver",
            "Native Wine Wayland is enabled on your Wayland session. Note: Disables Steam Overlay.",
        ),
        ("proton.wayland", Operation::RemoveDeclaration, _) => (
            "Remove conflicting Wayland flag",
            "Native Wine Wayland requires a Wayland session and commonly conflicts with Gamescope's nested display bridge.",
        ),
        ("proton.hdr_prerequisites", Operation::Set, _) => (
            "Enable Wayland driver for Proton HDR",
            "PROTON_ENABLE_HDR=1 needs PROTON_ENABLE_WAYLAND=1 (or Gamescope --hdr-enabled) to expose HDR output to the game.",
        ),
        ("proton.hdr_prerequisites", Operation::RemoveDeclaration, "ENABLE_HDR_WSI") => (
            "Remove obsolete ENABLE_HDR_WSI",
            "Mesa 25.1+ and NVIDIA 595+ support native Wayland HDR color management without vk_hdr_layer.",
        ),
        ("proton.hdr_prerequisites", Operation::RemoveDeclaration, _) => (
            "Remove PROTON_ENABLE_HDR on X11",
            "Proton HDR output requires a Wayland session or Gamescope and has no effect on plain X11.",
        ),
        ("proton.dlss_upgrade", Operation::Set, _) => (
            "Upgrade the game's bundled DLSS library",
            "Lets Proton supply a newer NVIDIA DLSS DLL for sharper upscaling and newer presets on your RTX GPU.",
        ),
        ("proton.dlss_upgrade", Operation::Keep, _) => (
            "Keep Proton DLSS upgrade enabled",
            "Your NVIDIA GPU, game DLSS files, and Proton build support upgrading DLSS safely.",
        ),
        ("proton.dlss_upgrade", Operation::RemoveDeclaration, _) => (
            "Remove PROTON_DLSS_UPGRADE",
            "Unused on non-RTX or non-DLSS games, or risky on anti-cheat titles.",
        ),
        ("proton.fsr4_upgrade", Operation::Set, _) => (
            "Upgrade AMD FSR to FSR 4",
            "Replaces compatible AMD FidelityFX FSR 3.1+ DLLs with FSR 4 for higher upscaling quality on supported AMD RDNA 3/4 hardware.",
        ),
        ("proton.fsr4_upgrade", Operation::Keep, _) => (
            "Keep Proton FSR 4 upgrade enabled",
            "Your AMD RDNA 3/4 GPU, game FSR 3.1+ files, and Proton build support FSR 4 upgrades.",
        ),
        ("proton.fsr4_upgrade", Operation::RemoveDeclaration, _) => (
            "Remove FSR 4 upgrade flag",
            "Requires AMD RDNA 3/4 GPUs with FSR 3.1+ DLLs and should be avoided on anti-cheat titles.",
        ),
        ("proton.xess_upgrade", Operation::Set, _) => (
            "Upgrade the game's bundled Intel XeSS library",
            "Uses the newer libxess.dll shipped with your Proton build for improved XeSS upscaling quality.",
        ),
        ("proton.xess_upgrade", Operation::Keep, _) => (
            "Keep Proton XeSS upgrade enabled",
            "Your game ships XeSS and your Proton build supports upgrading it.",
        ),
        ("proton.xess_upgrade", Operation::RemoveDeclaration, _) => (
            "Remove PROTON_XESS_UPGRADE",
            "Unused when no Intel XeSS libraries are present, or risky on anti-cheat titles.",
        ),
        ("proton.local_shader_cache", Operation::Set, _) => (
            "Enable per-game local shader caching",
            "Stores compiled shaders in this game's own prefix so global cache limits do not evict them and re-trigger stutter.",
        ),
        ("proton.local_shader_cache", Operation::Keep, _) => (
            "Keep per-game local shader caching",
            "Compiled shaders stay isolated per game to prevent cross-game cache eviction.",
        ),
        ("proton.wow64_and_laa", Operation::Set, _) => (
            "Enable WoW64 mode for this 32-bit game",
            "Runs 32-bit Windows binaries through Wine's modern WoW64 layer without relying on legacy 32-bit host libraries.",
        ),
        ("proton.wow64_and_laa", Operation::Keep, _) => (
            "Keep WoW64 enabled for this 32-bit game",
            "Your Proton build supports WoW64 for this 32-bit Windows title.",
        ),
        ("proton.wow64_and_laa", Operation::RemoveDeclaration, "PROTON_USE_WOW64") => (
            "Remove PROTON_USE_WOW64 on anti-cheat game",
            "WoW64 mode can trigger compatibility or integrity issues with 32-bit anti-cheat modules.",
        ),
        ("proton.wow64_and_laa", Operation::RemoveDeclaration, _) => (
            "Remove unused 32-bit Large Address Aware flag",
            "Every inspected executable in this game is 64-bit, so PROTON_FORCE_LARGE_ADDRESS_AWARE has no effect.",
        ),
        ("proton.pipewire", Operation::Set, _) => (
            "Enable Proton's native PipeWire audio driver",
            "Routes game audio directly through PipeWire instead of PulseAudio compatibility bridging for lower audio latency.",
        ),
        ("proton.pipewire", Operation::Keep, _) => (
            "Keep native PipeWire audio enabled",
            "PipeWire is installed on this host and supported by your Proton runner.",
        ),
        ("proton.dxvk_d3d8", Operation::Set, _) => (
            "Enable DXVK for Direct3D 8",
            "Translates Direct3D 8 calls through DXVK (Vulkan) instead of WineD3D OpenGL for smoother performance.",
        ),
        ("proton.dxvk_d3d8", Operation::Keep, _) => (
            "Keep DXVK Direct3D 8 translation",
            "Your game imports d3d8.dll and your Proton build supports PROTON_DXVK_D3D8.",
        ),
        ("proton.dxvk_d3d8", Operation::RemoveDeclaration, _) => (
            "Remove unused PROTON_DXVK_D3D8",
            "Completed game binary inspection found no Direct3D 8 imports in this installation.",
        ),
        ("proton.nvapi_policy", Operation::RemoveDeclaration, "PROTON_DISABLE_NVAPI") => (
            "Re-enable NVAPI for NVIDIA features",
            "PROTON_DISABLE_NVAPI blocks NVIDIA DLSS, Reflex, and NVAPI features on your NVIDIA GPU.",
        ),
        ("proton.nvapi_policy", Operation::RemoveDeclaration, "PROTON_HIDE_NVIDIA_GPU") => (
            "Remove conflicting GPU-hiding flag",
            "PROTON_HIDE_NVIDIA_GPU hides NVIDIA hardware while DLSS upgrade or forced NVAPI requires it.",
        ),
        ("proton.nvapi_policy", Operation::RemoveDeclaration, _) => (
            "Remove incompatible or unused PROTON_NVIDIA_LIBS",
            "PROTON_NVIDIA_LIBS applies only to NVIDIA GPUs and conflicts with PROTON_USE_WOW64=1.",
        ),
        (
            "proton.optiscaler_anticheat",
            Operation::RemoveDeclaration,
            "goverlay.GOVERLAY_OPTISCALER",
        ) => (
            "Disable GOverlay OptiScaler on anti-cheat game",
            "GOverlay OptiScaler injects upscaler DLLs that can trigger anti-cheat integrity failures or kicks.",
        ),
        ("proton.optiscaler_anticheat", Operation::RemoveDeclaration, _) => (
            "Remove PROTON_USE_OPTISCALER on anti-cheat game",
            "OptiScaler injects upscaler DLLs that can trigger anti-cheat integrity failures or kicks.",
        ),
        ("proton.sdl_alias", Operation::RemoveDeclaration, _) => (
            "Remove shadowed PROTON_PREFER_SDL flag",
            "PROTON_USE_SDL takes precedence in Proton, making PROTON_PREFER_SDL redundant.",
        ),
        ("proton.unsupported_flag", Operation::RemoveDeclaration, _) => (
            "Remove Proton option ignored by this runner",
            "Your selected Proton build's entry script does not read this variable, so it currently does nothing.",
        ),
        ("graphics.nvidia_shader_cache", Operation::Set, _) => (
            "Set a 12 GiB NVIDIA shader cache limit",
            "Keeps up to 12 GiB of compiled shaders cached without growing unboundedly on disk.",
        ),
        ("graphics.nvidia_shader_cache", Operation::Keep, _) => (
            "Keep NVIDIA shader caching setting",
            "Your NVIDIA shader cache is already configured for persistent compiled shaders.",
        ),
        ("graphics.nvidia_shader_cache", Operation::RemoveDeclaration, _) => (
            "Remove unused GPU-vendor variable",
            "This variable targets a GPU vendor that is not installed on this host, so it has no effect.",
        ),
        ("cpu.windows_filesystem", _, _) => (
            "Move library off NTFS/exFAT/FAT32",
            "Windows filesystems lack Linux ownership and symlink semantics, often breaking Proton prefixes.",
        ),
        ("cpu.vm_max_map_count", _, _) => (
            "Raise vm.max_map_count to 1048576+",
            "Low virtual memory map limits can cause crashes in large DirectX 12 games.",
        ),
        ("cpu.split_lock_mitigate", _, _) => (
            "Disable kernel split-lock throttling",
            "split_lock_mitigate=1 can introduce severe CPU stalls in some Windows games on Intel CPUs.",
        ),
        ("cpu.rlimit_nofile", _, _) => (
            "Raise open-file limit for ESync",
            "Low open file descriptor limits (under 524288) can disable Proton ESync.",
        ),
        ("cpu.sched_ext_conflict", _, _) => (
            "Avoid stacking GameMode or ananicy with sched_ext",
            "sched_ext is already scheduling CPU threads; extra priority wrappers are unnecessary.",
        ),
        ("pacing.conflicting_fps_caps", _, _) => (
            "Keep one active FPS limiter",
            "Multiple stacked FPS caps across MangoHud, DXVK, Gamescope, or game settings can cause jitter.",
        ),
        ("proton.local_protonfix_overlap", _, _) => (
            "Clean up options duplicated by Protonfixes",
            "Built-in Protonfixes already manage these settings for this title.",
        ),
        ("proton.outdated_runner", _, _) => (
            "Try Proton 9 or newer",
            "Older Proton releases miss newer DXVK, VKD3D-Proton, Wayland, and NTSYNC fixes.",
        ),
        ("proton.stale_prefix_version", _, _) => (
            "Refresh older Wine prefix",
            "Your Wine prefix was created with an older Proton release than the one currently selected.",
        ),
        ("proton.missing_wrapper", _, _) => (
            "Install or remove missing launch wrapper",
            "A requested wrapper binary (GameMode, MangoHud, Gamescope, or game-performance) was not found on PATH.",
        ),
        ("proton.missing_steam_runtime", _, _) => (
            "Install required Steam Linux Runtime",
            "The selected compatibility tool depends on a Steam Linux Runtime that is not installed in your Steam library.",
        ),
        ("graphics.vulkan_icd_health", _, _) => (
            "Check hardware Vulkan driver installation",
            "No hardware Vulkan ICD (or missing 32-bit Vulkan ICD) was found for DXVK/VKD3D translation.",
        ),
        ("graphics.hybrid_prime_offload", _, _) => (
            "Clean up conflicting PRIME GPU offload flags",
            "Conflicting or unused PRIME offload flags can target the wrong adapter on hybrid laptops.",
        ),
        ("graphics.obsolete_radv_perftest", _, _) => (
            "Clean up outdated RADV_PERFTEST flags",
            "Modern Mesa RADV already defaults ACO and GPL on and retired legacy nggc/sam flags.",
        ),
        ("graphics.nvapi_capability", _, _) => (
            "Keep NVAPI enabled for NVIDIA DLSS & Reflex",
            "Disabling dxvk-nvapi prevents DLSS and NVIDIA Reflex on NVIDIA hardware.",
        ),
        ("graphics.shader_cache_size", Operation::Set, _) => (
            "Expand Mesa shader cache limit to 12G",
            "Increases Mesa's on-disk shader cache limit so compiled shaders stay cached across games without repeat stutter.",
        ),
        ("graphics.shader_cache_size", Operation::Keep, _) => (
            "Keep Mesa shader cache size setting",
            "MESA_SHADER_CACHE_MAX_SIZE is configured for your Mesa-backed GPU.",
        ),
        ("graphics.shader_cache_size", Operation::RemoveDeclaration, _) => (
            "Remove mismatched shader-cache size flag",
            "This shader-cache size variable targets a GPU vendor that is not installed on this host.",
        ),
        ("graphics.obsolete_dxvk", Operation::RemoveDeclaration, _) => (
            "Remove obsolete DXVK or leftover debug option",
            "Clears deprecated DXVK 3.0 flags (DXVK_FRAME_RATE, DXVK_ASYNC), re-enables shader state caching, or removes leftover debug overlays.",
        ),
        ("graphics.leftover_debug_flags", Operation::RemoveDeclaration, _) => (
            "Remove leftover graphics debug flags",
            "Clears diagnostic RADV_DEBUG or DXVK_HUD flags that add overlay clutter or reduce performance during normal play.",
        ),
        ("graphics.amd_vulkan_icd", Operation::Set, _) => (
            "Switch AMD Vulkan ICD to RADV",
            "Selects Mesa RADV instead of AMDVLK for stronger DXVK and VKD3D-Proton compatibility.",
        ),
        ("graphics.amd_vulkan_icd", Operation::RemoveDeclaration, _) => (
            "Remove AMDVLK ICD override",
            "Clears AMD_VULKAN_ICD=AMDVLK so Mesa RADV handles Vulkan translation.",
        ),
        (
            "graphics.gamescope_nvidia_upscale_fifo",
            Operation::Set,
            "VKD3D_SWAPCHAIN_PRESENT_MODE",
        ) => (
            "Disable VKD3D-Proton FIFO VSync for Gamescope upscaling on NVIDIA",
            "Prevents a gamescope-wl crash on NVIDIA when Gamescope scales with a non-default -F filter and a Direct3D 12 game presents with VSync (FIFO).",
        ),
        ("graphics.gamescope_nvidia_upscale_fifo", Operation::Set, "DXVK_CONFIG") => (
            "Disable DXVK VSync for Gamescope upscaling on NVIDIA",
            "Prevents a gamescope-wl crash on NVIDIA when resolution scaling uses a non-default -F filter while a game presents with VSync (FIFO).",
        ),
        ("graphics.gamescope_nvidia_upscale_fifo", _, _) => (
            "Disable in-game VSync or Gamescope upscaler filter on NVIDIA",
            "On NVIDIA, Gamescope scaling with a non-default -F filter crashes gamescope-wl only if the game presents with strict VSync (FIFO); turn off in-game VSync or leave -F unset.",
        ),
        ("graphics.gamescope_double_upscaling", _, _) => (
            "Avoid double-upscaling with Gamescope and in-game upscalers",
            "Gamescope is upscaling a lower nested resolution on a game that already ships a built-in temporal upscaler (DLSS/FSR/XeSS), adding extra scaling overhead and softening image/HUD clarity.",
        ),
        ("cpu.power_wrapper", Operation::Set, "game-performance") => (
            "Add the game-performance CPU wrapper",
            "Automatically switches your system power profile to performance while playing for higher boost clocks and steadier frame times.",
        ),
        ("cpu.power_wrapper", Operation::Set, "gamemoderun") => (
            "Add the GameMode (gamemoderun) wrapper",
            "Applies GameMode CPU governor and process optimizations during play when no competing CPU controller is active.",
        ),
        ("cpu.power_wrapper", Operation::Set, "launcher.gamemode") => (
            "Enable the launcher GameMode toggle",
            "Enables your launcher's built-in GameMode integration for CPU tuning when no competing controller is active.",
        ),
        ("cpu.power_wrapper", Operation::Keep, "launcher.gamemode") => (
            "Keep the launcher GameMode toggle enabled",
            "GameMode is enabled in your launcher settings and no competing CPU controller was observed.",
        ),
        ("cpu.power_wrapper", Operation::Keep, _) => (
            "Keep the game-performance CPU wrapper",
            "Your launch options already request game-performance to hold the performance power profile while playing.",
        ),
        ("cpu.power_wrapper", Operation::RemoveDeclaration, "launcher.gamemode") => (
            "Turn off GameMode",
            "Removes the conflicting GameMode toggle so your primary power-profile policy manages CPU clocks cleanly.",
        ),
        ("cpu.power_wrapper", Operation::RemoveDeclaration, _) => (
            "Remove gamemoderun",
            "Removes gamemoderun where unsupported or overlapping with game-performance.",
        ),
        ("proton.launcher_anticheat_runtime", _, _) => (
            "Enable launcher anti-cheat runtime",
            "Enables Easy Anti-Cheat or BattlEye runtime bridging in your launcher for this title.",
        ),
        ("proton.lutris_missing_umu", _, _) => (
            "Install umu-launcher for Lutris Proton",
            "Lutris relies on umu-run to launch Proton builds inside the Steam Linux Runtime container.",
        ),
        ("proton.missing_umu_runtime", _, _) => (
            "Initialize umu steamrt3 runtime",
            "Non-Steam Proton launches via umu-run require the umu steamrt3 runtime container.",
        ),
        ("proton.prefix_arch_mismatch", _, _) => (
            "Use a 64-bit Wine prefix for 64-bit games",
            "A 32-bit (#arch=win32) prefix or bottle cannot run 64-bit Windows executables.",
        ),
        ("proton.prefix_dll_overrides", _, _) => (
            "Clean up leftover user.reg DLL overrides",
            "Leftover native/disabled DLL overrides in user.reg can block DXVK, VKD3D-Proton, or NVAPI.",
        ),
        ("proton.retired_vkd3d_heap", _, _) => (
            "Remove retired PROTON_VKD3D_HEAP flag",
            "PROTON_VKD3D_HEAP is retired and superseded by VKD3D-Proton 3.2+ and VKD3D_CONFIG.",
        ),
        ("graphics.launcher_dxvk_vkd3d_disabled", _, _) => (
            "Re-enable launcher DXVK / VKD3D toggle",
            "Disabling DXVK or VKD3D-Proton in launcher settings forces WineD3D OpenGL or breaks Direct3D 12.",
        ),
        ("graphics.launcher_nvapi_disabled", _, _) => (
            "Re-enable launcher DXVK-NVAPI toggle",
            "Enabling DXVK-NVAPI restores DLSS and NVIDIA Reflex for supported NVIDIA RTX titles.",
        ),
        ("graphics.vkd3d_dxr_unsupported", _, _) => (
            "Remove unsupported VKD3D DXR flags",
            "Your probed Vulkan device lacks hardware ray-tracing extensions required by VKD3D_CONFIG=dxr.",
        ),
        ("graphics.proton_no_d3d11_on_d3d11_only", _, _) => (
            "Remove PROTON_NO_D3D11 on D3D11-only game",
            "PROTON_NO_D3D11=1 disables Direct3D 11 on a game that has no alternate graphics API.",
        ),
        ("graphics.gpu_rebar_and_pcie", _, "gpu.rebar") => (
            "Enable Resizable BAR in BIOS/UEFI",
            "GPU BAR1 is capped at <= 256 MiB; enabling Resizable BAR improves VRAM mapping for D3D12/VKD3D.",
        ),
        ("graphics.gpu_rebar_and_pcie", _, _) => (
            "Check GPU PCIe link width",
            "Your GPU is running at a narrower PCIe link width than its slot maximum.",
        ),
        ("graphics.nvidia_module_health", _, "nvidia_drm.modeset") => (
            "Enable nvidia_drm.modeset=1",
            "Wayland and Gamescope require DRM kernel modesetting (nvidia_drm.modeset=1).",
        ),
        ("graphics.nvidia_module_health", _, "nvidia.preserve_vram") => (
            "Enable NVIDIA PreserveVideoMemoryAllocations",
            "Preserving video memory allocations avoids VRAM corruption after system suspend/resume.",
        ),
        ("graphics.nvidia_module_health", _, _) => (
            "Consider NVIDIA open kernel modules",
            "NVIDIA 560+ recommends the open kernel module (nvidia-open) for RTX 20+ GPUs.",
        ),
        ("graphics.amd_dpm_low", _, _) => (
            "Reset AMD GPU DPM from low to auto",
            "power_dpm_force_performance_level=low locks AMD GPU clocks to minimum.",
        ),
        ("graphics.vrr_not_capable", _, _) => (
            "Verify display VRR / Adaptive Sync capability",
            "Connected AMD/Intel DRM outputs report vrr_capable=0 while Gamescope --adaptive-sync is enabled.",
        ),
        ("graphics.smooth_motion_dlss_fg_conflict", _, _) => (
            "Avoid stacking Smooth Motion with DLSS Frame Gen",
            "NVPRESENT_ENABLE_SMOOTH_MOTION=1 should not be combined with in-game DLSS Frame Generation.",
        ),
        ("cpu.scaling_driver_policy", _, "cpu.scaling_governor") => (
            "Switch acpi-cpufreq off powersave",
            "acpi-cpufreq with powersave locks CPU frequency to minimum instead of scaling dynamically.",
        ),
        ("cpu.scaling_driver_policy", _, _) => (
            "Prefer amd-pstate-epp over acpi-cpufreq",
            "Modern AMD Ryzen CPUs benefit from amd_pstate=active (amd-pstate-epp) on Linux 6.3+.",
        ),
        ("cpu.amd_x3d_vcache_mode", _, _) => (
            "Prefer 3D V-Cache CCD for dual-CCD X3D CPUs",
            "Switching amd_x3d_mode to cache (or pinning with WINE_CPU_TOPOLOGY) biases games to the V-Cache CCD.",
        ),
        ("cpu.hybrid_pe_topology", _, _) => (
            "Pin Intel P-cores if hybrid E-core scheduling stutters",
            "WINE_CPU_TOPOLOGY can restrict Wine threads to Performance cores on Intel Hybrid P+E CPUs.",
        ),
        ("cpu.flatpak_sandbox_overrides", _, _) => (
            "Fix missing Flatpak sandbox permissions",
            "Granting missing Flatpak device, filesystem, or Wayland socket overrides unblocks Proton features.",
        ),
        ("cpu.low_disk_space", _, _) => (
            "Free disk space on tight game/prefix/cache drive",
            "Less than 5 GiB free on game, prefix, or shader-cache storage can break launches and caching.",
        ),
        ("cpu.memory_swap_health", _, "vm.swappiness") => (
            "Tune vm.swappiness for disk-only swap",
            "High vm.swappiness on disk-only swap (without ZRAM) can cause gameplay stuttering.",
        ),
        ("cpu.memory_swap_health", _, _) => (
            "Configure ZRAM or swap on <= 16 GiB RAM",
            "Zero swap on <= 16 GiB RAM increases out-of-memory crash risk in modern games.",
        ),
        ("cpu.headless_display", _, _) => (
            "Check connected display output",
            "No connected DRM display was detected, which can break fullscreen or Gamescope output negotiation.",
        ),
        _ => return None,
    })
}

#[doc(hidden)]
pub fn rule_target_name(rule_id: &str) -> Option<(&'static str, &'static str)> {
    Some(match rule_id {
        "proton.ntsync" => ("Proton NTSync synchronization", "PROTON_USE_NTSYNC"),
        "proton.wayland" => ("Proton native Wayland driver", "PROTON_ENABLE_WAYLAND"),
        "proton.hdr_prerequisites" => ("Proton HDR prerequisites", "PROTON_ENABLE_HDR"),
        "proton.dlss_upgrade" => ("Proton DLSS version upgrade", "PROTON_DLSS_UPGRADE"),
        "proton.fsr4_upgrade" => ("Proton FSR 4 upgrade", "PROTON_FSR4_UPGRADE"),
        "proton.xess_upgrade" => ("Proton XeSS version upgrade", "PROTON_XESS_UPGRADE"),
        "proton.local_shader_cache" => {
            ("Proton per-game shader cache", "PROTON_LOCAL_SHADER_CACHE")
        }
        "proton.wow64_and_laa" => ("32-bit WoW64 and address space", "PROTON_USE_WOW64"),
        "proton.pipewire" => ("Proton PipeWire audio", "PROTON_USE_PIPEWIRE"),
        "proton.dxvk_d3d8" => ("Proton DXVK Direct3D 8", "PROTON_DXVK_D3D8"),
        "proton.nvapi_policy" => (
            "Proton NVAPI and NVIDIA libs policy",
            "PROTON_DISABLE_NVAPI",
        ),
        "proton.optiscaler_anticheat" => (
            "OptiScaler anti-cheat compatibility",
            "PROTON_USE_OPTISCALER",
        ),
        "proton.sdl_alias" => ("Proton SDL input flag precedence", "PROTON_PREFER_SDL"),
        "proton.unsupported_flag" => ("Unsupported Proton option", "PROTON_OPTION"),
        "proton.launcher_anticheat_runtime" => {
            ("Launcher anti-cheat runtime toggle", "heroic.eacRuntime")
        }
        "proton.lutris_missing_umu" => ("Lutris umu-launcher dependency", "lutris.umu_launcher"),
        "proton.missing_umu_runtime" => ("Standalone umu steamrt3 runtime", "umu.runtime"),
        "proton.prefix_arch_mismatch" => ("Wine prefix architecture check", "prefix.arch"),
        "proton.prefix_dll_overrides" => ("Wine prefix DLL overrides", "prefix.user_reg"),
        "proton.retired_vkd3d_heap" => ("Retired PROTON_VKD3D_HEAP option", "PROTON_VKD3D_HEAP"),
        "graphics.nvidia_shader_cache" => {
            ("NVIDIA shader cache limit", "__GL_SHADER_DISK_CACHE_SIZE")
        }
        "graphics.shader_cache_size" => ("Shader cache size limit", "MESA_SHADER_CACHE_MAX_SIZE"),
        "graphics.obsolete_dxvk" => ("Obsolete or debug DXVK option", "DXVK_CONFIG"),
        "graphics.leftover_debug_flags" => ("Leftover graphics debug flags", "RADV_DEBUG"),
        "graphics.amd_vulkan_icd" => ("AMD Vulkan driver selection", "AMD_VULKAN_ICD"),
        "graphics.vulkan_icd_health" => ("Hardware Vulkan driver check", "system.vulkan_icd"),
        "graphics.hybrid_prime_offload" => (
            "Hybrid GPU PRIME offload selection",
            "__NV_PRIME_RENDER_OFFLOAD",
        ),
        "graphics.obsolete_radv_perftest" => ("Outdated RADV_PERFTEST flags", "RADV_PERFTEST"),
        "graphics.nvapi_capability" => ("NVAPI and NVIDIA Reflex support", "DXVK_ENABLE_NVAPI"),
        "graphics.gamescope_nvidia_upscale_fifo" => {
            ("Gamescope upscaler with VSync on NVIDIA", "DXVK_CONFIG")
        }
        "graphics.gamescope_double_upscaling" => (
            "Gamescope + in-game double-upscaling",
            "gamescope.resolution_scaling",
        ),
        "graphics.launcher_dxvk_vkd3d_disabled" => {
            ("Launcher DXVK / VKD3D toggle", "heroic.autoInstallDxvk")
        }
        "graphics.launcher_nvapi_disabled" => {
            ("Launcher DXVK-NVAPI toggle", "heroic.autoInstallNvapi")
        }
        "graphics.vkd3d_dxr_unsupported" => ("VKD3D DXR capability check", "VKD3D_CONFIG"),
        "graphics.proton_no_d3d11_on_d3d11_only" => {
            ("PROTON_NO_D3D11 on D3D11-only game", "PROTON_NO_D3D11")
        }
        "graphics.gpu_rebar_and_pcie" => ("GPU Resizable BAR & PCIe link", "gpu.rebar"),
        "graphics.nvidia_module_health" => {
            ("NVIDIA kernel module parameters", "nvidia_drm.modeset")
        }
        "graphics.amd_dpm_low" => (
            "AMD GPU DPM performance level",
            "amdgpu.power_dpm_force_performance_level",
        ),
        "graphics.vrr_not_capable" => (
            "Display VRR / Adaptive Sync capability",
            "display.vrr_capable",
        ),
        "graphics.smooth_motion_dlss_fg_conflict" => (
            "Smooth Motion & DLSS Frame Gen overlap",
            "NVPRESENT_ENABLE_SMOOTH_MOTION",
        ),
        "cpu.power_wrapper" => ("CPU power-profile wrapper", "game-performance"),
        "cpu.windows_filesystem" => ("Game/prefix filesystem check", "system.filesystem"),
        "cpu.vm_max_map_count" => ("Virtual memory map limit", "vm.max_map_count"),
        "cpu.split_lock_mitigate" => ("Intel split-lock mitigation", "kernel.split_lock_mitigate"),
        "cpu.rlimit_nofile" => ("Open file descriptor limit (ESync)", "RLIMIT_NOFILE"),
        "cpu.sched_ext_conflict" => ("sched_ext CPU scheduler overlap", "cpu.sched_ext"),
        "cpu.scaling_driver_policy" => ("CPU scaling driver & governor", "cpu.scaling_governor"),
        "cpu.amd_x3d_vcache_mode" => ("AMD dual-CCD X3D V-Cache mode", "amd_x3d_mode"),
        "cpu.hybrid_pe_topology" => ("Intel hybrid P+E CPU topology", "WINE_CPU_TOPOLOGY"),
        "cpu.flatpak_sandbox_overrides" => ("Flatpak sandbox permissions", "flatpak.device_all"),
        "cpu.low_disk_space" => ("Disk free space check", "system.disk_space"),
        "cpu.memory_swap_health" => ("System memory, swap & ZRAM health", "system.memory_swap"),
        "cpu.headless_display" => ("Connected display check", "system.display"),
        "pacing.conflicting_fps_caps" => ("Conflicting FPS limiters", "pacing.fps_cap"),
        "proton.local_protonfix_overlap" => ("Protonfixes overlap", "proton.protonfixes"),
        "proton.outdated_runner" => ("Outdated Proton version", "proton.runner_version"),
        "proton.stale_prefix_version" => ("Stale Wine prefix version", "proton.prefix_version"),
        "proton.missing_wrapper" => ("Missing launch wrapper binary", "launch.wrapper"),
        "proton.missing_steam_runtime" => ("Steam Linux Runtime dependency", "steam.linux_runtime"),
        _ => return None,
    })
}

fn is_windows(report: &AutomaticReport) -> bool {
    report
        .runner
        .execution
        .as_ref()
        .is_some_and(|e| e.platform == LaunchPlatform::Windows)
}

fn runner_supports(report: &AutomaticReport, var: &str) -> Option<bool> {
    let caps = report.runner.capabilities.as_ref()?;
    if !caps.script_scanned {
        return None;
    }
    Some(caps.supported_vars.iter().any(|v| v == var))
}

fn proton_setting<'a>(
    facts: &'a super::facts::FactView<'_>,
    key: PKey,
) -> Option<&'a proton_config::Setting> {
    facts.proton_setting(key).filter(|s| !s.disabled)
}

fn proton_enabled(facts: &super::facts::FactView<'_>, key: PKey) -> bool {
    proton_setting(facts, key)
        .and_then(|s| s.value.as_deref())
        .is_some_and(|v| !v.is_empty() && v != "0")
}

fn proton_explicitly_disabled(facts: &super::facts::FactView<'_>, key: PKey) -> bool {
    proton_setting(facts, key)
        .and_then(|s| s.value.as_deref())
        .is_some_and(|v| v == "0")
}

fn graphics_setting<'a>(
    facts: &'a super::facts::FactView<'_>,
    key: GKey,
) -> Option<&'a graphics_config::Setting> {
    facts.graphics_setting(key).filter(|s| !s.disabled)
}

fn is_flatpak(report: &AutomaticReport) -> bool {
    report.integration.installation == InstallationKind::Flatpak
}

fn is_snap(report: &AutomaticReport) -> bool {
    report.integration.installation == InstallationKind::Snap
}

fn is_sandboxed(report: &AutomaticReport) -> bool {
    is_flatpak(report) || is_snap(report)
}

fn in_gamescope(report: &AutomaticReport) -> bool {
    report.launch.chain.wrappers.contains(&Wrapper::Gamescope)
        || report
            .launch
            .chain
            .steam_wrapper_argument
            .is_some_and(|a| a.wrapper() == Wrapper::Gamescope)
        || report
            .configuration
            .tools
            .get("gamescope.launcher_requested")
            == Some(&gsa_core::model::SettingValue::Boolean(true))
        || report
            .launch
            .launcher_configuration
            .as_ref()
            .is_some_and(|c| {
                c.controls
                    .iter()
                    .rev()
                    .find(|ctrl| ctrl.key == launcher_config::LauncherControl::Gamescope)
                    .and_then(|ctrl| ctrl.value)
                    == Some(true)
            })
}

fn in_gamescope_hdr(report: &AutomaticReport) -> bool {
    if !in_gamescope(report) {
        return false;
    }
    if report.launch.chain.gamescope.is_empty() {
        // Launcher checkbox or unparsed Gamescope toggle: flags were not collected,
        // so preserve conservative assumption that Gamescope may handle HDR.
        return true;
    }
    report.launch.chain.gamescope.iter().any(|g| {
        g.flags
            .iter()
            .any(|f| f == "--hdr-enabled" || f.starts_with("--hdr-enabled="))
    })
}

fn declaration_origin(
    facts: &super::facts::FactView<'_>,
    var: &str,
) -> Option<gsa_collect::collection::pacing::Origin> {
    if let Some(key) = PKey::from_name(var)
        && let Some(origin) = proton_setting(facts, key).and_then(|s| s.origin)
    {
        return Some(origin);
    }
    if let Some(key) = GKey::from_name(var)
        && let Some(origin) = graphics_setting(facts, key).and_then(|s| s.origin)
    {
        return Some(origin);
    }
    facts
        .report
        .assessment
        .advice_context
        .as_ref()
        .and_then(|ctx| ctx.environment.get(var))
        .and_then(|decl| gsa_collect::collection::pacing::Origin::parse(&decl.source))
}

fn shared_origin_location(
    report: &AutomaticReport,
    origin: gsa_collect::collection::pacing::Origin,
) -> Option<&'static str> {
    use gsa_collect::collection::{environment::GoverlayScope, pacing::Origin};
    match origin {
        Origin::FaugusEnvironment => Some("Faugus global environment (envar.json)"),
        Origin::FaugusGlobalSettings => Some("Faugus → Settings (global)"),
        Origin::LutrisSystem => {
            Some("Lutris → Preferences → System options → Environment variables")
        }
        Origin::LutrisRunner => {
            Some("Lutris → Runners → Wine → Configure → System options → Environment variables")
        }
        Origin::HeroicGlobal => Some("Heroic → Settings → Game Defaults"),
        Origin::GsaGlobal => Some("GSA global profile"),
        Origin::GoverlayConfig
            if report
                .launch
                .goverlay_profiles
                .first()
                .is_some_and(|p| p.scope == GoverlayScope::Global) =>
        {
            Some("GOverlay global profile")
        }
        _ => None,
    }
}

fn faugus_envar_defines(report: &AutomaticReport, var: &str) -> bool {
    use gsa_collect::collection::pacing::Origin;
    report.integration.launcher == Launcher::Faugus
        && (report
            .configuration
            .proton
            .iter()
            .any(|d| d.key.name() == var && d.origin == Some(Origin::FaugusEnvironment))
            || report
                .configuration
                .graphics
                .iter()
                .any(|d| d.key.name() == var && d.origin == Some(Origin::FaugusEnvironment))
            || report
                .assessment
                .advice_context
                .as_ref()
                .and_then(|ctx| ctx.environment.get(var))
                .is_some_and(|d| d.source == "faugus.environment"))
}

#[doc(hidden)]
pub fn gamemode_toggle_location(launcher: Launcher) -> Option<&'static str> {
    match launcher {
        Launcher::Lutris => Some(
            "Lutris → Right-click game → Configure → System options (toggle 'Show advanced options' at the bottom) → Enable Feral GameMode",
        ),
        Launcher::Heroic => Some("Heroic → Game settings → Use GameMode"),
        Launcher::Faugus => Some("Faugus → Edit game → GameMode"),
        Launcher::Bottles => Some("Bottles → Bottle Preferences → GameMode"),
        _ => None,
    }
}

fn uses_gsa_run(report: &AutomaticReport) -> bool {
    report.launch.chain.wrappers.contains(&Wrapper::GsaRun)
}

fn uses_goverlay_per_game(report: &AutomaticReport) -> bool {
    if !report.launch.chain.wrappers.contains(&Wrapper::Goverlay) {
        return false;
    }
    if report.launch.goverlay_profiles.is_empty() {
        return true;
    }
    report.launch.goverlay_profiles.len() == 1
        && report.launch.goverlay_profiles[0].scope
            == gsa_collect::collection::environment::GoverlayScope::PerGame
        && report.launch.goverlay_profiles[0].selected.tweaks_enabled
}

pub(super) fn wrapper_edit_location(report: &AutomaticReport) -> Option<&'static str> {
    edit_location(report)?;
    if uses_gsa_run(report) {
        return Some("GSA launch profile");
    }
    match report.integration.launcher {
        Launcher::Steam => edit_location(report),
        Launcher::Lutris => Some("Lutris → Configure this game → System options → Command prefix"),
        Launcher::Heroic => Some("Heroic → Game settings → Advanced → Wrapper"),
        Launcher::Faugus => Some("Faugus → Edit game → Launch arguments"),
        Launcher::Bottles => Some("Bottles → Bottle Preferences → Command arguments"),
        Launcher::Itch | Launcher::Manual => None,
    }
}

pub(super) fn edit_location(report: &AutomaticReport) -> Option<&'static str> {
    if !matches!(
        report.integration.installation,
        InstallationKind::Native | InstallationKind::Flatpak | InstallationKind::Snap
    ) {
        return None;
    }
    match report.integration.launcher {
        Launcher::Steam => {
            if gsa_collect::collection::environment::resolved(report)
                && gsa_collect::collection::environment::selected_steam_sources_read(report)
            {
                if uses_gsa_run(report) {
                    Some("GSA launch profile")
                } else if uses_goverlay_per_game(report) {
                    Some("GOverlay (selected profile)")
                } else {
                    Some("Steam Properties → General → Launch Options")
                }
            } else {
                None
            }
        }
        Launcher::Lutris => {
            if launcher_config::indexed_lutris_profile(report) {
                if uses_gsa_run(report) {
                    Some("GSA launch profile")
                } else {
                    Some("Lutris → Configure this game → System options → Environment variables")
                }
            } else {
                None
            }
        }
        Launcher::Heroic => {
            if launcher_config::saved_order_known(report) {
                if uses_gsa_run(report) {
                    Some("GSA launch profile")
                } else {
                    Some("Heroic → Game settings → Advanced → Environment variables")
                }
            } else {
                None
            }
        }
        Launcher::Faugus => {
            if launcher_config::saved_order_known(report) {
                if uses_gsa_run(report) {
                    Some("GSA launch profile")
                } else {
                    Some("Faugus → Edit game → Launch arguments")
                }
            } else {
                None
            }
        }
        Launcher::Bottles => {
            if launcher_config::saved_order_known(report) {
                if uses_gsa_run(report) {
                    Some("GSA launch profile")
                } else {
                    Some("Bottles → Bottle Preferences → Environment Variables")
                }
            } else {
                None
            }
        }
        Launcher::Itch => {
            if uses_gsa_run(report) {
                Some("GSA launch profile")
            } else {
                None
            }
        }
        Launcher::Manual => None,
    }
}

fn set_env_action(
    report: &AutomaticReport,
    var: &str,
    val: i32,
    location: &str,
    conditions: &[&str],
) -> Action {
    let val_str = val.to_string();
    let (instruction, rollback) = set_env_instruction(report, var, &val_str, location);
    action(
        Operation::Set,
        var,
        Some(Value::Integer(val)),
        &instruction,
        conditions,
        Some(&rollback),
    )
}

fn set_env_str_action(
    report: &AutomaticReport,
    var: &str,
    val: &str,
    location: &str,
    conditions: &[&str],
) -> Action {
    let (instruction, rollback) = set_env_instruction(report, var, val, location);
    action(
        Operation::Set,
        var,
        Some(Value::Tokens(vec![val.to_owned()])),
        &instruction,
        conditions,
        Some(&rollback),
    )
}

fn format_shell_env_assignment(var: &str, val: &str) -> String {
    let needs_quoting = val.is_empty()
        || val.chars().any(|c| {
            !(c.is_ascii_alphanumeric()
                || matches!(c, '_' | '-' | '.' | '/' | ':' | ',' | '+' | '=' | '@'))
        });
    if needs_quoting {
        let escaped = val.replace('\'', "'\\''");
        format!("{var}='{escaped}'")
    } else {
        format!("{var}={val}")
    }
}

fn set_env_instruction(
    report: &AutomaticReport,
    var: &str,
    val: &str,
    location: &str,
) -> (String, String) {
    if uses_gsa_run(report) {
        (
            format!(
                "Set {var}={val} in {location} (Tweaks tab → Apply). Existing global and per-game gsa-run settings stay intact."
            ),
            format!("Unset or remove {var} from {location}."),
        )
    } else if report.integration.launcher == Launcher::Steam {
        let shell_assign = format_shell_env_assignment(var, val);
        let (instr, rollback_assign) = if uses_goverlay_per_game(report) {
            (
                format!(
                    "Add {var}={val} under [Env] in {location}. Preserve existing settings and options."
                ),
                format!("{var}={val}"),
            )
        } else {
            (
                format!(
                    "Add {shell_assign} before %command% in {location} (or add {var}={val} under [Env] in your per-game GOverlay profile). Preserve existing wrappers and options."
                ),
                shell_assign,
            )
        };
        (
            instr,
            format!("Remove {rollback_assign} from {location} to undo this change."),
        )
    } else {
        let assign = if report.integration.launcher == Launcher::Faugus {
            format_shell_env_assignment(var, val)
        } else {
            format!("{var}={val}")
        };
        (
            format!("Add {assign} in {location}. Preserve all other options."),
            format!("Remove {assign} from {location} to undo this change."),
        )
    }
}

fn remove_env_action(var: &str, location: &str, why: &str, conditions: &[&str]) -> Action {
    let instruction = format!("{why} Remove {var} from {location}. Preserve all other options.");
    let rollback = format!("Restore {var} in {location} to undo this change.");
    action(
        Operation::RemoveDeclaration,
        var,
        None,
        &instruction,
        conditions,
        Some(&rollback),
    )
}

fn only_vendor(report: &AutomaticReport, vendor: GpuVendor) -> bool {
    !report.system.gpus.is_empty() && report.system.gpus.iter().all(|g| g.vendor == vendor)
}

fn has_game_role(report: &AutomaticReport, role: &str) -> bool {
    report
        .inspection
        .binaries
        .iter()
        .any(|b| b.area == Area::Game && b.result.issue.is_none() && b.role == role)
}

fn game_binary_scan_complete(report: &AutomaticReport) -> bool {
    report
        .inspection
        .binaries
        .iter()
        .any(|b| b.area == Area::Game && b.result.issue.is_none())
        && !report.evidence.coverage.iter().any(|g| {
            g.area == Area::Game
                && matches!(
                    g.source.as_str(),
                    "binary_search"
                        | "binary_search_depth"
                        | "binary_candidates"
                        | "binary_collection_deadline"
                )
        })
}

fn dxvk_major(report: &AutomaticReport) -> Option<u16> {
    report
        .runner
        .components
        .iter()
        .find(|m| m.component == Component::Dxvk)
        .and_then(|m| m.tag.as_ref())
        .map(|t| t.major)
}

pub(super) fn finalize_action(
    facts: &super::facts::FactView<'_>,
    finding: &mut Finding,
    mut act: Action,
) -> Option<Action> {
    let report = facts.report;
    // In Faugus, global `envar.json` overrides per-game `launch_arguments`
    // (`FaugusGlobalLast`). Suppress per-game `Set` edits that would be clobbered.
    if act.operation == Operation::Set && faugus_envar_defines(report, &act.target) {
        finding.missing.push(format!(
            "{} is defined in Faugus global environment (envar.json), which overrides per-game Launch arguments; update or remove it in envar.json first.",
            act.target
        ));
        return None;
    }
    // When a RemoveDeclaration (or an in-place Set editing an existing shared var, such as
    // removing obsolete tokens from a global RADV_PERFTEST) targets variable(s) saved in a
    // shared/global layer, point instructions at that actual layer instead of per-game settings.
    if matches!(act.operation, Operation::RemoveDeclaration | Operation::Set)
        && let Some(per_game_loc) = edit_location(report)
    {
        let vars: Vec<&str> = match &act.value {
            Some(Value::Tokens(tokens))
                if act.operation == Operation::RemoveDeclaration && !tokens.is_empty() =>
            {
                tokens.iter().map(String::as_str).collect()
            }
            _ => vec![act.target.as_str()],
        };
        let mut shared_locs: Vec<&'static str> = vars
            .iter()
            .filter_map(|v| declaration_origin(facts, v))
            .filter_map(|origin| shared_origin_location(report, origin))
            .collect();
        shared_locs.sort_unstable();
        shared_locs.dedup();
        if shared_locs.len() == 1
            && vars.iter().all(|v| {
                declaration_origin(facts, v).and_then(|o| shared_origin_location(report, o))
                    == Some(shared_locs[0])
            })
        {
            let shared = shared_locs[0];
            if act.instruction.contains(per_game_loc) {
                act.instruction = act.instruction.replace(per_game_loc, shared);
            }
            if let Some(rollback) = &mut act.rollback
                && rollback.contains(per_game_loc)
            {
                *rollback = rollback.replace(per_game_loc, shared);
            }
            let note = format!(
                "This setting is saved in {shared} (a shared/global profile) and affects other games that inherit it."
            );
            if !act.conditions.iter().any(|c| c == &note) {
                act.conditions.push(note);
            }
        }
    }
    Some(act)
}

pub(super) fn evaluate_many(
    rule_id: &str,
    report: &AutomaticReport,
    context: &Context,
    rule: &super::catalog::Rule,
    facts: &super::facts::FactView<'_>,
    catalog: &super::catalog::Catalog,
) -> Vec<(Finding, Option<Action>)> {
    let raw: Vec<(Finding, Option<Action>)> = match rule_id {
        "graphics.nvidia_shader_cache" => {
            eval_nvidia_shader_cache_many(report, context, facts, rule, catalog)
        }
        "graphics.obsolete_dxvk" => eval_obsolete_dxvk_many(report, context, facts, rule, catalog),
        "graphics.shader_cache_size" => {
            let mut finding = super::finding_base(rule, report, context, catalog);
            let act = eval_shader_cache_size(report, facts, &mut finding);
            if act.is_none() && finding.missing.is_empty() {
                Vec::new()
            } else {
                vec![(finding, act)]
            }
        }
        "graphics.amd_vulkan_icd" => {
            let mut finding = super::finding_base(rule, report, context, catalog);
            let act = eval_amd_vulkan_icd(report, facts, &mut finding);
            if act.is_none() && finding.missing.is_empty() {
                Vec::new()
            } else {
                vec![(finding, act)]
            }
        }
        "proton.hdr_prerequisites" => eval_hdr_many(report, context, facts, rule, catalog),
        "proton.launcher_anticheat_runtime" => {
            eval_launcher_anticheat_runtime_many(report, context, rule, catalog)
        }
        "graphics.launcher_dxvk_vkd3d_disabled" => {
            eval_launcher_dxvk_vkd3d_disabled_many(report, context, facts, rule, catalog)
        }
        "graphics.gpu_rebar_and_pcie" => {
            eval_gpu_rebar_and_pcie_many(report, context, rule, catalog)
        }
        "graphics.nvidia_module_health" => {
            eval_nvidia_module_health_many(report, context, facts, rule, catalog)
        }
        "cpu.scaling_driver_policy" => {
            eval_scaling_driver_policy_many(report, context, rule, catalog)
        }
        "cpu.flatpak_sandbox_overrides" => {
            eval_flatpak_sandbox_overrides_many(report, context, facts, rule, catalog)
        }
        "proton.wow64_and_laa" => eval_wow64_and_laa_many(report, context, facts, rule, catalog),
        "proton.optiscaler_anticheat" => {
            eval_optiscaler_anticheat_many(report, context, facts, rule, catalog)
        }
        "proton.pipewire" => {
            let mut finding = super::finding_base(rule, report, context, catalog);
            let act = eval_pipewire(report, context, facts, &mut finding);
            if act.is_none() && finding.missing.is_empty() {
                Vec::new()
            } else {
                vec![(finding, act)]
            }
        }
        _ => {
            let mut finding = super::finding_base(rule, report, context, catalog);
            let act = evaluate_single(rule_id, report, context, facts, &mut finding);
            if act.is_none() && finding.missing.is_empty() {
                Vec::new()
            } else {
                vec![(finding, act)]
            }
        }
    };
    raw.into_iter()
        .map(|(mut f, act)| {
            let finalized = act.and_then(|a| finalize_action(facts, &mut f, a));
            (f, finalized)
        })
        .collect()
}

fn evaluate_single(
    rule_id: &str,
    report: &AutomaticReport,
    context: &Context,
    facts: &super::facts::FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    match rule_id {
        "proton.ntsync" => eval_ntsync(report, context, facts, finding),
        "proton.wayland" => eval_wayland(report, facts, finding),
        "proton.dlss_upgrade" => eval_dlss_upgrade(report, facts, finding),
        "proton.fsr4_upgrade" => eval_fsr4_upgrade(report, facts, finding),
        "proton.xess_upgrade" => eval_xess_upgrade(report, facts, finding),
        "proton.local_shader_cache" => eval_local_shader_cache(report, facts, finding),
        "proton.dxvk_d3d8" => eval_dxvk_d3d8(report, facts, finding),
        "proton.nvapi_policy" => eval_nvapi_policy(report, facts, finding),
        "proton.sdl_alias" => eval_sdl_alias(report, facts, finding),
        "proton.unsupported_flag" => eval_unsupported_flag(report, facts, finding),
        "proton.lutris_missing_umu" => eval_lutris_missing_umu(report, finding),
        "proton.missing_umu_runtime" => eval_missing_umu_runtime(report, finding),
        "proton.prefix_arch_mismatch" => eval_prefix_arch_mismatch(report, facts, finding),
        "proton.prefix_dll_overrides" => eval_prefix_dll_overrides(report, facts, finding),
        "proton.retired_vkd3d_heap" => eval_retired_vkd3d_heap(report, context, finding),
        "graphics.leftover_debug_flags" => eval_leftover_debug_flags(report, facts, finding),
        "graphics.gamescope_nvidia_upscale_fifo" => {
            eval_gamescope_nvidia_upscale_fifo(report, context, facts, finding)
        }
        "graphics.gamescope_double_upscaling" => {
            eval_gamescope_double_upscaling(report, facts, finding)
        }
        "graphics.launcher_nvapi_disabled" => eval_launcher_nvapi_disabled(report, facts, finding),
        "graphics.vkd3d_dxr_unsupported" => {
            eval_vkd3d_dxr_unsupported(report, context, facts, finding)
        }
        "graphics.proton_no_d3d11_on_d3d11_only" => {
            eval_proton_no_d3d11_on_d3d11_only(report, context, facts, finding)
        }
        "graphics.amd_dpm_low" => eval_amd_dpm_low(report, facts, finding),
        "graphics.vrr_not_capable" => eval_vrr_not_capable(report, facts, finding),
        "graphics.smooth_motion_dlss_fg_conflict" => {
            eval_smooth_motion_dlss_fg_conflict(report, context, facts, finding)
        }
        "cpu.power_wrapper" => eval_power_wrapper(report, finding),
        "cpu.amd_x3d_vcache_mode" => eval_amd_x3d_vcache_mode(report, context, finding),
        "cpu.hybrid_pe_topology" => eval_hybrid_pe_topology(report, context, finding),
        "cpu.low_disk_space" => eval_low_disk_space(report, finding),
        "cpu.memory_swap_health" => eval_memory_swap_health(report, finding),
        "cpu.headless_display" => eval_headless_display(report, finding),
        _ => None,
    }
}

/// Returns true if `rule_id` is handled by a proactive evaluator in this module.
pub(super) fn has_handler(rule_id: &str) -> bool {
    matches!(
        rule_id,
        "graphics.nvidia_shader_cache"
            | "graphics.obsolete_dxvk"
            | "graphics.shader_cache_size"
            | "graphics.amd_vulkan_icd"
            | "graphics.launcher_dxvk_vkd3d_disabled"
            | "graphics.launcher_nvapi_disabled"
            | "graphics.vkd3d_dxr_unsupported"
            | "graphics.proton_no_d3d11_on_d3d11_only"
            | "graphics.gpu_rebar_and_pcie"
            | "graphics.nvidia_module_health"
            | "graphics.amd_dpm_low"
            | "graphics.vrr_not_capable"
            | "graphics.smooth_motion_dlss_fg_conflict"
            | "proton.wow64_and_laa"
            | "proton.optiscaler_anticheat"
            | "proton.pipewire"
            | "proton.ntsync"
            | "proton.wayland"
            | "proton.hdr_prerequisites"
            | "proton.dlss_upgrade"
            | "proton.fsr4_upgrade"
            | "proton.xess_upgrade"
            | "proton.local_shader_cache"
            | "proton.dxvk_d3d8"
            | "proton.nvapi_policy"
            | "proton.sdl_alias"
            | "proton.unsupported_flag"
            | "proton.launcher_anticheat_runtime"
            | "proton.lutris_missing_umu"
            | "proton.missing_umu_runtime"
            | "proton.prefix_arch_mismatch"
            | "proton.prefix_dll_overrides"
            | "proton.retired_vkd3d_heap"
            | "graphics.leftover_debug_flags"
            | "graphics.gamescope_nvidia_upscale_fifo"
            | "graphics.gamescope_double_upscaling"
            | "cpu.power_wrapper"
            | "cpu.scaling_driver_policy"
            | "cpu.amd_x3d_vcache_mode"
            | "cpu.hybrid_pe_topology"
            | "cpu.flatpak_sandbox_overrides"
            | "cpu.low_disk_space"
            | "cpu.memory_swap_health"
            | "cpu.headless_display"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use gsa_collect::collection::{
        ChainStatus, HostCapabilities, Method, Observation, RunnerCapabilities,
        environment::{GoverlayProfile, GoverlaySaved, GoverlayScope},
        pacing::Selection,
        vulkan_probe::{VulkanDevice, VulkanDriverId},
    };
    use gsa_core::model::FactKind;
    use std::collections::BTreeMap;

    #[test]
    fn uses_gsa_run_prose_uses_tweaks_tab_and_never_mentions_before_command_or_goverlay() {
        let mut r = crate::test_fixtures::advice_report_fixture(999_999, false);
        r.launch.chain.status = ChainStatus::Supported;
        r.launch.chain.wrappers = vec![Wrapper::GsaRun, Wrapper::Goverlay];
        r.launch.goverlay_profiles = vec![GoverlayProfile {
            scope: GoverlayScope::PerGame,
            selected: GoverlaySaved {
                tweaks_enabled: true,
                values: BTreeMap::new(),
                game_performance: None,
                gamemode: None,
            },
            unselected_global: None,
        }];
        r.evidence.observations.push(Observation {
            source: "steam.launch_options".into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some("0".repeat(64)),
        });
        r.evidence.observations.push(Observation {
            source: "goverlay.selected_config".into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some("0".repeat(64)),
        });
        r.system.session = Some("wayland".into());
        r.system.host_capabilities = Some(HostCapabilities {
            ntsync_device: true,
            pipewire_present: true,
            ..Default::default()
        });
        r.system.gpus = vec![gsa_collect::collection::Gpu {
            vendor: GpuVendor::Amd,
            pci_device: "744c".into(),
            name: None,
            driver: Some("amdgpu".into()),
            driver_version: None,
        }];
        r.system.vulkan_devices = vec![VulkanDevice {
            vendor: GpuVendor::Amd,
            pci_device: "744c".into(),
            api_version: "1.4.357".into(),
            driver_id: VulkanDriverId::MesaRadv,
            driver_version: Some("25.0.0".into()),
            extensions: Vec::new(),
        }];
        r.runner.capabilities = Some(RunnerCapabilities {
            script_scanned: true,
            supported_vars: vec![
                "PROTON_USE_NTSYNC".into(),
                "PROTON_ENABLE_WAYLAND".into(),
                "PROTON_LOCAL_SHADER_CACHE".into(),
                "PROTON_USE_PIPEWIRE".into(),
            ],
        });
        graphics_config::record(
            &mut r.configuration.graphics,
            "AMD_VULKAN_ICD",
            "AMDVLK",
            "gsa.game",
            Selection::Configured,
        );

        let assessed = crate::advice::assess(&r, false).unwrap();
        for rule_id in [
            "proton.ntsync",
            "graphics.shader_cache_size",
            "graphics.amd_vulkan_icd",
        ] {
            let f = assessed
                .findings
                .iter()
                .find(|f| f.rule_id == rule_id)
                .unwrap_or_else(|| panic!("expected finding {rule_id}"));
            let act = f.action.as_ref().unwrap();
            let expected_op = if rule_id == "graphics.amd_vulkan_icd" {
                Operation::RemoveDeclaration
            } else {
                Operation::Set
            };
            assert_eq!(act.operation, expected_op);
            assert!(
                act.instruction
                    .contains("in GSA launch profile (Tweaks tab → Apply). Existing global and per-game gsa-run settings stay intact."),
                "unexpected instruction for {rule_id}: {}",
                act.instruction
            );
            assert!(
                !act.instruction.contains("before %command%")
                    && !act.instruction.contains("per-game GOverlay profile"),
                "stale launcher prose leaked in {rule_id}: {}",
                act.instruction
            );
            let rb = act.rollback.as_deref().unwrap();
            if rule_id == "graphics.amd_vulkan_icd" {
                assert_eq!(
                    rb,
                    "Restore AMD_VULKAN_ICD=AMDVLK in GSA launch profile to undo this change."
                );
            } else {
                assert_eq!(
                    rb,
                    format!("Unset or remove {} from GSA launch profile.", act.target)
                );
            }
        }

        // Without gsa-run (and without GOverlay per-game), Steam still uses before %command%
        r.launch.chain.wrappers.clear();
        r.launch.goverlay_profiles.clear();
        let assessed_steam = crate::advice::assess(&r, false).unwrap();
        let f_ntsync = assessed_steam
            .findings
            .iter()
            .find(|f| f.rule_id == "proton.ntsync")
            .unwrap();
        assert!(
            f_ntsync
                .action
                .as_ref()
                .unwrap()
                .instruction
                .contains("before %command%")
        );
    }

    #[test]
    fn wrapper_edit_location_and_hybrid_and_hdr_and_pipewire_guards() {
        use gsa_collect::collection::{
            GamescopeInvocation, Gpu, HostCapabilities, InstallationKind, Launcher, Method,
            Observation, Wrapper, graphics_config, launcher_config, pacing::Selection,
            proton_config,
        };
        use gsa_core::model::{ComponentFamily, FactKind, GpuVendor};

        // 1. Non-Steam Lutris wrapper recommendation points to Command prefix, not Environment variables
        let mut r = crate::test_fixtures::defaults_clean();
        r.integration.launcher = Launcher::Lutris;
        if let Some(exec) = r.runner.execution.as_mut() {
            exec.source = Some("lutris.library.runner".into());
        }
        r.launch.launcher_configuration = Some(launcher_config::LauncherConfiguration {
            wine: None,
            complete: true,
            launch_unresolved: false,
            controls: Vec::new(),
            environment_order: launcher_config::EnvironmentOrder::LutrisCascade,
        });
        r.evidence.observations.push(Observation {
            source: "lutris.library_index".into(),
            method: Method::Index,
            kind: FactKind::Configured,
            sha256: Some("4".repeat(64)),
        });
        r.evidence.observations.push(Observation {
            source: "lutris.game".into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some("5".repeat(64)),
        });
        r.system.host_capabilities = Some(HostCapabilities {
            distro: Some(DistroFamily::Arch),
            game_performance_installed: true,
            ..Default::default()
        });
        let assessed = crate::advice::assess(&r, false).unwrap();
        let f_pwr = assessed
            .findings
            .iter()
            .find(|f| f.rule_id == "cpu.power_wrapper")
            .expect("cpu.power_wrapper on Lutris");
        let instr = &f_pwr.action.as_ref().unwrap().instruction;
        assert!(
            instr.contains("Command prefix"),
            "expected Lutris wrapper instruction to mention Command prefix; got: {instr}"
        );
        assert!(
            !instr.contains("Environment variables"),
            "Lutris wrapper must not instruct adding CLI wrappers in Environment variables: {instr}"
        );

        // 2. SteamOS and Snap Steam do not recommend host gamemoderun / game-performance
        r.integration.launcher = Launcher::Steam;
        r.integration.installation = InstallationKind::Snap;
        let assessed_snap = crate::advice::assess(&r, false).unwrap();
        assert!(
            !assessed_snap
                .findings
                .iter()
                .any(|f| f.rule_id == "cpu.power_wrapper"),
            "Snap Steam must not recommend host game-performance"
        );
        r.integration.installation = InstallationKind::Native;
        r.system.host_capabilities = Some(HostCapabilities {
            distro: Some(DistroFamily::Steamos),
            gamemoderun_installed: true,
            ..Default::default()
        });
        let assessed_steamos = crate::advice::assess(&r, false).unwrap();
        assert!(
            !assessed_steamos
                .findings
                .iter()
                .any(|f| f.rule_id == "cpu.power_wrapper"),
            "SteamOS must not recommend gamemoderun"
        );

        // 3. CachyOS host running GE-Proton (not Proton-CachyOS) still offers proton.pipewire
        let mut r_pw = crate::test_fixtures::defaults_clean();
        r_pw.system.host_capabilities = Some(HostCapabilities {
            distro: Some(DistroFamily::Cachyos),
            pipewire_present: true,
            ..Default::default()
        });
        r_pw.launch.facts.runner.family = ComponentFamily::GeProton;
        r_pw.runner.selection.as_mut().unwrap().name = "GE-Proton10-1".into();
        r_pw.runner.capabilities = Some(gsa_collect::collection::RunnerCapabilities {
            script_scanned: true,
            supported_vars: vec!["PROTON_USE_PIPEWIRE".into()],
        });
        let assessed_pw = crate::advice::assess(&r_pw, false).unwrap();
        assert!(
            assessed_pw
                .findings
                .iter()
                .any(|f| f.rule_id == "proton.pipewire"),
            "CachyOS host running GE-Proton should still offer proton.pipewire"
        );

        // 4. Hybrid laptop explicitly targeting AMD iGPU does not get NVIDIA cache warnings
        let mut r_hyb = crate::test_fixtures::defaults_clean();
        r_hyb.system.host_capabilities = Some(HostCapabilities::default());
        r_hyb.system.gpus = vec![
            Gpu {
                vendor: GpuVendor::Amd,
                pci_device: "15bf".into(),
                name: None,
                driver: Some("amdgpu".into()),
                driver_version: None,
            },
            Gpu {
                vendor: GpuVendor::Nvidia,
                pci_device: "28a0".into(),
                name: None,
                driver: Some("nvidia".into()),
                driver_version: Some("595.45".into()),
            },
        ];
        graphics_config::record(
            &mut r_hyb.configuration.graphics,
            "MESA_VK_DEVICE_SELECT",
            "1002:15bf",
            "steam.launch_options",
            Selection::Configured,
        );
        let assessed_hyb = crate::advice::assess(&r_hyb, false).unwrap();
        assert!(
            !assessed_hyb.findings.iter().any(|f| {
                f.rule_id == "graphics.nvidia_shader_cache"
                    && f.action
                        .as_ref()
                        .is_some_and(|a| a.target == "__GL_SHADER_DISK_CACHE_SIZE")
            }),
            "hybrid laptop explicitly targeting AMD iGPU should not nag for __GL_SHADER_DISK_CACHE_SIZE"
        );

        // 5. PROTON_ENABLE_HDR inside Gamescope WITHOUT --hdr-enabled is NOT treated as HDR-ready
        let mut r_hdr = crate::test_fixtures::defaults_clean();
        r_hdr.system.session = Some("wayland".into());
        r_hdr.launch.chain.wrappers = vec![Wrapper::Gamescope];
        r_hdr.launch.chain.gamescope = vec![GamescopeInvocation {
            wrapper_index: 0,
            source: "steam.launch_options".into(),
            limits: Vec::new(),
            mangoapp_requested: false,
            flags: vec!["-W".into(), "3840".into(), "-H".into(), "2160".into()],
        }];
        proton_config::record(
            &mut r_hdr.configuration.proton,
            "PROTON_ENABLE_HDR",
            "1",
            "steam.launch_options",
            Selection::Configured,
        );
        assert!(!in_gamescope_hdr(&r_hdr));
        r_hdr.launch.chain.gamescope[0]
            .flags
            .push("--hdr-enabled".into());
        assert!(in_gamescope_hdr(&r_hdr));

        // 6. Stale DRI_PRIME is not silenced by unrelated graphics vars like MESA_SHADER_CACHE_MAX_SIZE
        let mut r_stale = crate::test_fixtures::stale_selector_example();
        graphics_config::record(
            &mut r_stale.configuration.graphics,
            "MESA_SHADER_CACHE_MAX_SIZE",
            "12G",
            "steam.launch_options",
            Selection::Configured,
        );
        let assessed_stale = crate::advice::assess(&r_stale, false).unwrap();
        assert!(
            assessed_stale
                .findings
                .iter()
                .any(|f| f.rule_id == "graphics.stale_dri_prime" && f.action.is_some()),
            "unrelated MESA_SHADER_CACHE_MAX_SIZE must not silence graphics.stale_dri_prime"
        );
    }

    fn pe_binary(role: &str) -> gsa_collect::collection::Binary {
        use gsa_collect::collection::Binary;
        use gsa_collect::inspection::{EvidenceKind, FileReport, PeEvidence, Unknown};
        use std::collections::BTreeSet;
        Binary {
            area: Area::Game,
            role: role.into(),
            result: FileReport {
                slot: 1,
                identity: None,
                sha256: None,
                evidence: Some(PeEvidence {
                    format: PeFormat::Pe32Plus,
                    architecture: gsa_collect::inspection::Architecture::X86_64,
                    kind: EvidenceKind::Included,
                    import_count: 0,
                    export_count: 0,
                    imported_libraries: BTreeSet::new(),
                    imported_symbols: BTreeSet::new(),
                    exported_symbols: BTreeSet::new(),
                    fixed_version: None,
                    configured_use: Unknown::Unknown,
                    runtime_use: Unknown::Unknown,
                    component_identity: Unknown::Unknown,
                }),
                issue: None,
            },
        }
    }

    #[test]
    fn upscalers_and_optiscaler_gate_on_mod_hygiene_anticheat_engines() {
        use crate::test_fixtures::ReportBuilder;
        use gsa_collect::collection::{AntiCheatHint, ModHygieneReport};

        // Build a report with RTX 4080, AMD RDNA 4, DLSS/FSR3.1/XeSS binaries, and supported runner.
        let mut base = ReportBuilder::windows_steam(808)
            .with_gpu(GpuVendor::Nvidia, "2704", "nvidia")
            .with_gpu(GpuVendor::Amd, "7550", "amdgpu")
            .with_graphics_env("MESA_VK_DEVICE_SELECT", "1002:7550", "steam.launch_options")
            .build();
        base.runner.capabilities = Some(RunnerCapabilities {
            script_scanned: true,
            supported_vars: vec![
                "PROTON_DLSS_UPGRADE".into(),
                "PROTON_FSR4_UPGRADE".into(),
                "PROTON_XESS_UPGRADE".into(),
            ],
        });
        base.inspection.binaries = vec![
            pe_binary("executable"),
            pe_binary("dlss_component"),
            pe_binary("fsr31_component"),
            pe_binary("xess_component"),
        ];

        // 1. With anti_cheat_hints empty and mod_hygiene.anti_cheat_engines = [BattlEye]:
        //    When disabled, all 3 upscalers must be suppressed (no Set recommendation).
        let mut suppressed = base.clone();
        suppressed.inspection.mod_hygiene = Some(ModHygieneReport {
            conflict_detected: false,
            anti_cheat_engines: vec![AntiCheatHint::BattlEye],
            artifacts: Vec::new(),
        });
        let assessed_suppressed = crate::advice::assess(&suppressed, false).unwrap();
        for rule_id in [
            "proton.dlss_upgrade",
            "proton.fsr4_upgrade",
            "proton.xess_upgrade",
            "proton.optiscaler_anticheat",
        ] {
            assert!(
                !assessed_suppressed
                    .findings
                    .iter()
                    .any(|f| f.rule_id == rule_id),
                "expected {rule_id} to be suppressed/inactive when mod_hygiene detects BattlEye"
            );
        }

        // 2. When enabled, all 4 evaluators emit RemoveDeclaration mentioning "BattlEye".
        let mut enabled_hygiene = suppressed;
        for var in [
            "PROTON_DLSS_UPGRADE",
            "PROTON_FSR4_UPGRADE",
            "PROTON_XESS_UPGRADE",
            "PROTON_USE_OPTISCALER",
        ] {
            gsa_collect::collection::proton_config::record(
                &mut enabled_hygiene.configuration.proton,
                var,
                "1",
                "steam.launch_options",
                Selection::Configured,
            );
        }
        let assessed_hygiene = crate::advice::assess(&enabled_hygiene, false).unwrap();
        for rule_id in [
            "proton.dlss_upgrade",
            "proton.fsr4_upgrade",
            "proton.xess_upgrade",
            "proton.optiscaler_anticheat",
        ] {
            let f = assessed_hygiene
                .findings
                .iter()
                .find(|f| f.rule_id == rule_id)
                .unwrap_or_else(|| panic!("expected finding for {rule_id}"));
            let act = f.action.as_ref().unwrap();
            assert_eq!(act.operation, Operation::RemoveDeclaration);
            assert!(
                f.basis.iter().any(|b| b.contains("BattlEye")),
                "expected BattlEye in basis for {rule_id}: {:?}",
                f.basis
            );
        }

        // 3. When both anti_cheat_hints ([EasyAntiCheat]) and mod_hygiene ([EasyAntiCheat, BattlEye])
        //    are populated, all 4 evaluators use the deduplicated "Easy Anti-Cheat and BattlEye" label.
        let mut both = enabled_hygiene;
        both.inspection.anti_cheat_hints = vec![AntiCheatHint::EasyAntiCheat];
        both.inspection.mod_hygiene = Some(ModHygieneReport {
            conflict_detected: false,
            anti_cheat_engines: vec![AntiCheatHint::EasyAntiCheat, AntiCheatHint::BattlEye],
            artifacts: Vec::new(),
        });
        let assessed_both = crate::advice::assess(&both, false).unwrap();
        for rule_id in [
            "proton.dlss_upgrade",
            "proton.fsr4_upgrade",
            "proton.xess_upgrade",
            "proton.optiscaler_anticheat",
        ] {
            let f = assessed_both
                .findings
                .iter()
                .find(|f| f.rule_id == rule_id)
                .unwrap_or_else(|| panic!("expected finding for {rule_id}"));
            let act = f.action.as_ref().unwrap();
            assert_eq!(act.operation, Operation::RemoveDeclaration);
            assert!(
                f.basis
                    .iter()
                    .any(|b| b.contains("Easy Anti-Cheat and BattlEye")),
                "expected deduplicated anti-cheat label in basis for {rule_id}: {:?}",
                f.basis
            );
        }
    }

    #[test]
    fn gamescope_nvidia_upscale_fifo_fires_for_dxvk_and_merges_existing_tokens() {
        use gsa_collect::collection::pacing::{
            Declaration as PacingDecl, Layer as PacingLayer, OptionKey, Scope as PacingScope,
            Source as PacingSource, Value as PacingVal,
        };
        use gsa_launch::gamescope_types::GamescopeInvocation;

        let mut r = crate::test_fixtures::ReportBuilder::windows_steam(2272360)
            .with_gpu(GpuVendor::Nvidia, "2c02", "nvidia")
            .build();
        r.launch.chain.wrappers.push(Wrapper::Gamescope);
        r.launch.chain.gamescope.push(GamescopeInvocation {
            wrapper_index: 0,
            source: "gsa.game".into(),
            limits: Vec::new(),
            mangoapp_requested: false,
            flags: vec![
                "-W".into(),
                "3840".into(),
                "-H".into(),
                "2160".into(),
                "-w".into(),
                "2560".into(),
                "-h".into(),
                "1440".into(),
                "-F".into(),
                "fsr".into(),
            ],
        });

        // 1. Fresh Windows/DXVK game on NVIDIA with Gamescope -F fsr + scaling -> Set DXVK_CONFIG=dxgi.syncInterval=0.
        let assessed = crate::advice::assess(&r, false).expect("assess");
        let f = assessed
            .findings
            .iter()
            .find(|f| f.rule_id == "graphics.gamescope_nvidia_upscale_fifo")
            .expect("expected gamescope_nvidia_upscale_fifo finding");
        let act = f.action.as_ref().expect("action");
        assert_eq!(act.operation, Operation::Set);
        assert_eq!(act.target, "DXVK_CONFIG");
        assert_eq!(
            act.value,
            Some(Value::Tokens(vec!["dxgi.syncInterval=0".into()]))
        );

        // 2. Preserves existing DXVK_CONFIG tokens (e.g. dxgi.maxFrameRate=120).
        let mut with_existing = r.clone();
        with_existing.configuration.pacing.push(PacingLayer {
            source: PacingSource::DxvkEnvironment,
            origin: None,
            preset: None,
            selection: Selection::Configured,
            declarations: vec![PacingDecl {
                option: OptionKey::DxgiMaxFrameRate,
                value: PacingVal::Rates(vec![120.0]),
                section: 0,
                scope: PacingScope::Global,
            }],
            issue: None,
        });
        let assessed_merged = crate::advice::assess(&with_existing, false).expect("assess");
        let f_merged = assessed_merged
            .findings
            .iter()
            .find(|f| f.rule_id == "graphics.gamescope_nvidia_upscale_fifo")
            .expect("expected merged finding");
        assert_eq!(
            f_merged.action.as_ref().unwrap().value,
            Some(Value::Tokens(vec![
                "dxgi.maxFrameRate=120".into(),
                "dxgi.syncInterval=0".into()
            ]))
        );

        // 3. Also fires for -F pixel and -F nearest.
        for filter in ["pixel", "nearest", "nis", "sgsr"] {
            let mut variant = r.clone();
            variant.launch.chain.gamescope[0].flags[9] = filter.into();
            let a = crate::advice::assess(&variant, false).expect("assess");
            assert!(
                a.findings
                    .iter()
                    .any(|f| f.rule_id == "graphics.gamescope_nvidia_upscale_fifo"),
                "expected rule to fire for -F {filter}"
            );
        }

        // 4. Native Linux emits gamescope.upscaler_filter advisory; strictly D3D12 emits VKD3D_SWAPCHAIN_PRESENT_MODE=IMMEDIATE.
        let mut native = r.clone();
        native.runner.execution.as_mut().unwrap().platform = LaunchPlatform::NativeLinux;
        let a_native = crate::advice::assess(&native, false).expect("assess");
        let f_native = a_native
            .findings
            .iter()
            .find(|f| f.rule_id == "graphics.gamescope_nvidia_upscale_fifo")
            .expect("expected native advisory");
        assert_eq!(
            f_native.action.as_ref().unwrap().target,
            "gamescope.upscaler_filter"
        );
        assert!(f_native.action.as_ref().unwrap().value.is_none());

        let mut d3d12_only = r.clone();
        d3d12_only.launch.facts.features.graphics_api.value =
            Some(gsa_core::model::GraphicsApi::D3d12);
        let a_d3d12 = crate::advice::assess(&d3d12_only, false).expect("assess");
        let f_d3d12 = a_d3d12
            .findings
            .iter()
            .find(|f| f.rule_id == "graphics.gamescope_nvidia_upscale_fifo")
            .expect("expected d3d12 advisory");
        assert_eq!(
            f_d3d12.action.as_ref().unwrap().target,
            "VKD3D_SWAPCHAIN_PRESENT_MODE"
        );
        assert_eq!(
            f_d3d12.action.as_ref().unwrap().value,
            Some(Value::Tokens(vec!["IMMEDIATE".into()]))
        );

        // 4b. --immediate-flips does NOT disable commit->fifo in Gamescope, so the rule must still fire.
        let mut imm = r.clone();
        imm.launch.chain.gamescope[0]
            .flags
            .push("--immediate-flips".into());
        assert!(
            crate::advice::assess(&imm, false)
                .unwrap()
                .findings
                .iter()
                .any(|f| f.rule_id == "graphics.gamescope_nvidia_upscale_fifo"),
            "--immediate-flips only enables tearing on async commits and must not suppress the FIFO check"
        );

        // 4c. Confirmed VSync (FIFO) via Unreal bUseVSync=true, CS2 mat_vsync=1, MangoHud vsync=3, or VKD3D=FIFO marks confirmed basis.
        let mut unreal_on = r.clone();
        unreal_on.configuration.game_declarations.insert(
            "unreal.saved_windows.bUseVSync".into(),
            gsa_core::model::SettingValue::Boolean(true),
        );
        let f_unreal_on = crate::advice::assess(&unreal_on, false)
            .unwrap()
            .findings
            .into_iter()
            .find(|f| f.rule_id == "graphics.gamescope_nvidia_upscale_fifo")
            .expect("expected finding when Unreal bUseVSync=true");
        assert!(
            f_unreal_on
                .basis
                .iter()
                .any(|b| b.contains("Confirmed VSync (FIFO):"))
        );

        let mut mango_fifo = r.clone();
        mango_fifo.launch.chain.wrappers.push(Wrapper::Mangohud);
        mango_fifo.configuration.pacing.push(PacingLayer {
            source: PacingSource::MangoEnvironment,
            origin: None,
            preset: None,
            selection: Selection::Configured,
            declarations: vec![PacingDecl {
                option: OptionKey::MangoVsync,
                value: PacingVal::Integers(vec![3]),
                section: 0,
                scope: PacingScope::Global,
            }],
            issue: None,
        });
        let f_mango_fifo = crate::advice::assess(&mango_fifo, false)
            .unwrap()
            .findings
            .into_iter()
            .find(|f| f.rule_id == "graphics.gamescope_nvidia_upscale_fifo")
            .expect("expected finding when MangoHud forces vsync=3");
        assert!(
            f_mango_fifo
                .basis
                .iter()
                .any(|b| b.contains("Confirmed VSync (FIFO):"))
        );

        // 5. Negative cases: must NOT fire when mitigated or conditions do not hold.
        // 5a. DXVK_CONFIG already sets dxgi.syncInterval=0.
        let mut sync_off = r.clone();
        sync_off.configuration.pacing.push(PacingLayer {
            source: PacingSource::DxvkEnvironment,
            origin: None,
            preset: None,
            selection: Selection::Configured,
            declarations: vec![PacingDecl {
                option: OptionKey::DxgiSyncInterval,
                value: PacingVal::Integers(vec![0]),
                section: 0,
                scope: PacingScope::Global,
            }],
            issue: None,
        });
        assert!(
            !crate::advice::assess(&sync_off, false)
                .unwrap()
                .findings
                .iter()
                .any(|f| f.rule_id == "graphics.gamescope_nvidia_upscale_fifo")
        );

        // 5b. D3D12 game with VKD3D_SWAPCHAIN_PRESENT_MODE=MAILBOX or IMMEDIATE already set.
        for mode in ["IMMEDIATE", "MAILBOX", "FIFO_RELAXED"] {
            let mut d3d12_mitigated = d3d12_only.clone();
            d3d12_mitigated
                .assessment
                .advice_context
                .as_mut()
                .unwrap()
                .environment
                .insert(
                    "VKD3D_SWAPCHAIN_PRESENT_MODE".into(),
                    gsa_core::advice_model::Declaration {
                        value: Value::Tokens(vec![mode.into()]),
                        source: "gsa.game".into(),
                        kind: FactKind::Configured,
                    },
                );
            assert!(
                !crate::advice::assess(&d3d12_mitigated, false)
                    .unwrap()
                    .findings
                    .iter()
                    .any(|f| f.rule_id == "graphics.gamescope_nvidia_upscale_fifo"),
                "expected suppression for VKD3D_SWAPCHAIN_PRESENT_MODE={mode}"
            );
        }

        // 5c. Per-game saved VSync OFF (Unreal bUseVSync=false, CS2 mat_vsync=0).
        let mut unreal_off = r.clone();
        unreal_off.configuration.game_declarations.insert(
            "unreal.saved_windows.bUseVSync".into(),
            gsa_core::model::SettingValue::Boolean(false),
        );
        assert!(
            !crate::advice::assess(&unreal_off, false)
                .unwrap()
                .findings
                .iter()
                .any(|f| f.rule_id == "graphics.gamescope_nvidia_upscale_fifo")
        );

        let mut cs2_off = native.clone();
        cs2_off.configuration.game_declarations.insert(
            "cs2.saved.setting.mat_vsync".into(),
            gsa_core::model::SettingValue::Integer(0),
        );
        assert!(
            !crate::advice::assess(&cs2_off, false)
                .unwrap()
                .findings
                .iter()
                .any(|f| f.rule_id == "graphics.gamescope_nvidia_upscale_fifo")
        );

        // 5d. MangoHud non-FIFO override (vulkan_present_mode=mailbox or vsync=1).
        let mut mango_mailbox = r.clone();
        mango_mailbox.launch.chain.wrappers.push(Wrapper::Mangohud);
        mango_mailbox.configuration.pacing.push(PacingLayer {
            source: PacingSource::MangoEnvironment,
            origin: None,
            preset: None,
            selection: Selection::Configured,
            declarations: vec![PacingDecl {
                option: OptionKey::MangoPresentMode,
                value: PacingVal::Choice(gsa_collect::collection::pacing::Choice::Mailbox),
                section: 0,
                scope: PacingScope::Global,
            }],
            issue: None,
        });
        assert!(
            !crate::advice::assess(&mango_mailbox, false)
                .unwrap()
                .findings
                .iter()
                .any(|f| f.rule_id == "graphics.gamescope_nvidia_upscale_fifo")
        );

        // 5e. ENABLE_GAMESCOPE_WSI=0 or DISABLE_GAMESCOPE_WSI=1 disables Gamescope WSI.
        for (key, val) in [("ENABLE_GAMESCOPE_WSI", 0), ("DISABLE_GAMESCOPE_WSI", 1)] {
            let mut wsi_off = r.clone();
            wsi_off
                .assessment
                .advice_context
                .as_mut()
                .unwrap()
                .environment
                .insert(
                    key.into(),
                    gsa_core::advice_model::Declaration {
                        value: Value::Integer(val),
                        source: "gsa.game".into(),
                        kind: FactKind::Configured,
                    },
                );
            assert!(
                !crate::advice::assess(&wsi_off, false)
                    .unwrap()
                    .findings
                    .iter()
                    .any(|f| f.rule_id == "graphics.gamescope_nvidia_upscale_fifo"),
                "expected suppression when {key}={val}"
            );
        }

        // 5f. PROTON_USE_WINED3D=1 or confirmed OpenGL-only native game cannot hit Vulkan WSI FIFO.
        let mut wined3d = r.clone();
        gsa_collect::collection::proton_config::record(
            &mut wined3d.configuration.proton,
            "PROTON_USE_WINED3D",
            "1",
            "gsa.game",
            Selection::Configured,
        );
        assert!(
            !crate::advice::assess(&wined3d, false)
                .unwrap()
                .findings
                .iter()
                .any(|f| f.rule_id == "graphics.gamescope_nvidia_upscale_fifo")
        );

        let mut gl_only = native.clone();
        gl_only
            .inspection
            .binaries
            .push(gsa_collect::collection::Binary {
                area: gsa_collect::collection::Area::Game,
                role: "executable".into(),
                result: gsa_collect::inspection::FileReport {
                    slot: 1,
                    identity: None,
                    sha256: None,
                    issue: None,
                    evidence: Some(gsa_collect::inspection::PeEvidence {
                        format: gsa_collect::inspection::PeFormat::Pe32Plus,
                        architecture: gsa_collect::inspection::Architecture::X86_64,
                        kind: gsa_collect::inspection::EvidenceKind::Included,
                        import_count: 1,
                        export_count: 0,
                        imported_libraries: [gsa_collect::inspection::Library::OpenGl]
                            .into_iter()
                            .collect(),
                        imported_symbols: Default::default(),
                        exported_symbols: Default::default(),
                        fixed_version: None,
                        configured_use: gsa_collect::inspection::Unknown::Unknown,
                        runtime_use: gsa_collect::inspection::Unknown::Unknown,
                        component_identity: gsa_collect::inspection::Unknown::Unknown,
                    }),
                },
            });
        assert!(
            !crate::advice::assess(&gl_only, false)
                .unwrap()
                .findings
                .iter()
                .any(|f| f.rule_id == "graphics.gamescope_nvidia_upscale_fifo")
        );

        // 5g. Mesa NVK (open-source NVIDIA Vulkan driver) does not hit #1662.
        let mut nvk = r.clone();
        nvk.system.vulkan_devices.push(VulkanDevice {
            vendor: GpuVendor::Nvidia,
            pci_device: "2c02".into(),
            api_version: "1.4.300".into(),
            driver_id: VulkanDriverId::MesaNvk,
            driver_version: Some("25.0.0".into()),
            extensions: Vec::new(),
        });
        assert!(
            !crate::advice::assess(&nvk, false)
                .unwrap()
                .findings
                .iter()
                .any(|f| f.rule_id == "graphics.gamescope_nvidia_upscale_fifo")
        );

        // 5h. -F linear (default filter).
        let mut linear = r.clone();
        linear.launch.chain.gamescope[0].flags[9] = "linear".into();
        assert!(
            !crate::advice::assess(&linear, false)
                .unwrap()
                .findings
                .iter()
                .any(|f| f.rule_id == "graphics.gamescope_nvidia_upscale_fifo")
        );

        // 5i. nested == output (no scaling).
        let mut no_scale = r.clone();
        no_scale.launch.chain.gamescope[0].flags[5] = "3840".into();
        no_scale.launch.chain.gamescope[0].flags[7] = "2160".into();
        assert!(
            !crate::advice::assess(&no_scale, false)
                .unwrap()
                .findings
                .iter()
                .any(|f| f.rule_id == "graphics.gamescope_nvidia_upscale_fifo")
        );

        // 5j. AMD-only host.
        let mut amd = r;
        amd.system.gpus[0].vendor = GpuVendor::Amd;
        amd.system.gpus[0].driver = Some("amdgpu".into());
        assert!(
            !crate::advice::assess(&amd, false)
                .unwrap()
                .findings
                .iter()
                .any(|f| f.rule_id == "graphics.gamescope_nvidia_upscale_fifo")
        );
    }

    #[test]
    fn gamescope_double_upscaling_fires_only_when_upscaling_with_usable_ingame_upscaler() {
        use gsa_launch::gamescope_types::GamescopeInvocation;

        let mut r = crate::test_fixtures::ReportBuilder::windows_steam(2406770)
            .with_gpu(GpuVendor::Nvidia, "2c02", "nvidia")
            .build();
        r.launch.chain.wrappers = vec![Wrapper::GsaRun, Wrapper::Gamescope];
        r.launch.chain.gamescope = vec![GamescopeInvocation {
            wrapper_index: 1,
            source: "gsa.game".into(),
            limits: Vec::new(),
            mangoapp_requested: false,
            flags: vec![
                "-W".into(),
                "3840".into(),
                "-H".into(),
                "2160".into(),
                "-w".into(),
                "2560".into(),
                "-h".into(),
                "1440".into(),
                "-F".into(),
                "fsr".into(),
            ],
        }];
        r.inspection.binaries.push(pe_binary("dlss_component"));

        // 1. NVIDIA + DLSS + Gamescope 1440p -> 4K with -F fsr -> fires.
        let out = crate::advice::assess(&r, false).unwrap();
        let f = out
            .findings
            .iter()
            .find(|f| f.rule_id == "graphics.gamescope_double_upscaling")
            .expect("expected gamescope_double_upscaling finding");
        let act = f.action.as_ref().expect("expected action");
        assert_eq!(act.target, "gamescope.resolution_scaling");
        assert!(act.instruction.contains("DLSS"));
        assert!(act.instruction.contains("3840x2160"));
        assert!(
            f.basis
                .iter()
                .any(|b| b.contains("Explicit spatial filter (-F fsr)"))
        );

        // 2. Same setup without -F (bilinear 1440p -> 4K) -> still fires with bilinear note.
        let mut linear = r.clone();
        linear.launch.chain.gamescope[0].flags.truncate(8);
        let out_lin = crate::advice::assess(&linear, false).unwrap();
        let f_lin = out_lin
            .findings
            .iter()
            .find(|f| f.rule_id == "graphics.gamescope_double_upscaling")
            .expect("expected finding for lower nested res without -F");
        assert!(
            f_lin
                .basis
                .iter()
                .any(|b| b.contains("bilinear scaling pass"))
        );

        // 3. Matching native resolution (3840x2160 -> 3840x2160) -> suppressed.
        let mut native = r.clone();
        native.launch.chain.gamescope[0].flags[5] = "3840".into();
        native.launch.chain.gamescope[0].flags[7] = "2160".into();
        assert!(
            !crate::advice::assess(&native, false)
                .unwrap()
                .findings
                .iter()
                .any(|f| f.rule_id == "graphics.gamescope_double_upscaling")
        );

        // 4. Retro pixel filter (-F pixel) -> suppressed.
        let mut pixel = r.clone();
        pixel.launch.chain.gamescope[0].flags[9] = "pixel".into();
        assert!(
            !crate::advice::assess(&pixel, false)
                .unwrap()
                .findings
                .iter()
                .any(|f| f.rule_id == "graphics.gamescope_double_upscaling")
        );

        // 5. AMD-only host with DLSS-only game -> suppressed (DLSS unusable on AMD).
        let mut amd_dlss_only = r.clone();
        amd_dlss_only.system.gpus[0].vendor = GpuVendor::Amd;
        amd_dlss_only.system.gpus[0].driver = Some("amdgpu".into());
        assert!(
            !crate::advice::assess(&amd_dlss_only, false)
                .unwrap()
                .findings
                .iter()
                .any(|f| f.rule_id == "graphics.gamescope_double_upscaling")
        );

        // 6. AMD host with FSR/XeSS game -> fires mentioning FSR and XeSS (not DLSS).
        amd_dlss_only
            .inspection
            .binaries
            .push(pe_binary("fsr31_component"));
        amd_dlss_only
            .inspection
            .binaries
            .push(pe_binary("xess_component"));
        let out_amd = crate::advice::assess(&amd_dlss_only, false).unwrap();
        let f_amd = out_amd
            .findings
            .iter()
            .find(|f| f.rule_id == "graphics.gamescope_double_upscaling")
            .expect("expected finding on AMD with FSR/XeSS");
        let instr = &f_amd.action.as_ref().unwrap().instruction;
        assert!(instr.contains("FSR and XeSS"), "{instr}");
        assert!(!instr.contains("DLSS"), "{instr}");

        // 7. Game without any temporal upscaler DLLs -> suppressed.
        let mut no_upscaler = r;
        no_upscaler.inspection.binaries.clear();
        assert!(
            !crate::advice::assess(&no_upscaler, false)
                .unwrap()
                .findings
                .iter()
                .any(|f| f.rule_id == "graphics.gamescope_double_upscaling")
        );
    }
}
