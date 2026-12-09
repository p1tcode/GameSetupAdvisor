//! Proactive, evidence-backed Proton, upscaler, driver, DXVK, and CPU-wrapper rules.
//! Every recommendation requires real collected proofs (game binaries, scanned Proton
//! script, host/kernel/distro capabilities) and provides exact reversible undo steps.
use super::{Action, Context, Finding, Operation, Value, action};
use crate::{
    collection::{
        AntiCheatHint, Area, AutomaticReport, DistroFamily, InstallationKind, LaunchPlatform,
        Launcher, Wrapper,
        graphics::Component,
        graphics_config::{self, Key as GKey},
        launcher_config,
        proton_config::{self, Key as PKey},
        vulkan_probe::VulkanDriverId,
    },
    inspection::{Library, PeFormat},
    model::GpuVendor,
};

mod cpu;
mod graphics;
mod proton;
mod upscalers;
use cpu::eval_power_wrapper;
use graphics::{
    eval_amd_vulkan_icd, eval_leftover_debug_flags, eval_nvidia_shader_cache,
    eval_nvidia_shader_cache_retention, eval_obsolete_dxvk, eval_shader_cache_size,
};
use proton::{
    eval_dxvk_d3d8, eval_hdr, eval_local_shader_cache, eval_ntsync, eval_nvapi_policy,
    eval_optiscaler_anticheat, eval_pipewire, eval_sdl_alias, eval_unsupported_flag, eval_wayland,
    eval_wow64_and_laa,
};
use upscalers::{eval_dlss_upgrade, eval_fsr4_upgrade, eval_xess_upgrade};

pub(crate) fn is_proactive_rule(rule_id: &str) -> bool {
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
            | "graphics.nvidia_shader_cache"
            | "graphics.nvidia_shader_cache_retention"
            | "graphics.shader_cache_size"
            | "graphics.obsolete_dxvk"
            | "graphics.leftover_debug_flags"
            | "graphics.amd_vulkan_icd"
            | "cpu.power_wrapper"
    )
}

pub(crate) fn rule_summary(
    rule_id: &str,
    operation: Operation,
    target: &str,
) -> Option<(&'static str, &'static str)> {
    Some(match (rule_id, operation, target) {
        ("proton.ntsync", Operation::Set, _) => (
            "Enable kernel NTSync synchronization",
            "Uses Linux's native NT synchronization driver (ntsync device) to cut Windows threading overhead and improve frame-time consistency.",
        ),
        ("proton.ntsync", Operation::Keep, _) => (
            "Keep kernel NTSync enabled",
            "Both your kernel and selected Proton build support NTSync for low-overhead thread synchronization.",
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
            "Enable Proton's native Wayland driver",
            "Bypasses XWayland for lower display latency, cleaner scaling, and native Wayland HDR support.",
        ),
        ("proton.wayland", Operation::Keep, _) => (
            "Keep Proton's native Wayland driver",
            "Your Wayland session and Proton build support running directly on Wayland without XWayland.",
        ),
        ("proton.wayland", Operation::RemoveDeclaration, _) => (
            "Remove conflicting Wayland flag",
            "Native Wine Wayland requires a Wayland session and commonly conflicts with Gamescope's nested display bridge.",
        ),
        ("proton.hdr_prerequisites", Operation::Set, _) => (
            "Enable Wayland driver for Proton HDR",
            "PROTON_ENABLE_HDR=1 needs PROTON_ENABLE_WAYLAND=1 (or Gamescope --hdr-enabled) to expose HDR output to the game.",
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
            "Unused on non-NVIDIA or non-DLSS games, or risky on titles with Easy Anti-Cheat or BattlEye.",
        ),
        ("proton.fsr4_upgrade", Operation::Set, _) => (
            "Upgrade AMD FSR to FSR 4",
            "Replaces compatible AMD FidelityFX FSR DLLs with FSR 4 for higher upscaling quality on supported AMD RDNA hardware.",
        ),
        ("proton.fsr4_upgrade", Operation::Keep, _) => (
            "Keep Proton FSR 4 upgrade enabled",
            "Your AMD GPU, game FSR files, and Proton build support FSR 4 upgrades.",
        ),
        ("proton.fsr4_upgrade", Operation::RemoveDeclaration, _) => (
            "Remove FSR 4 upgrade flag",
            "Applies only to supported AMD GPUs with FSR DLLs and should be avoided on anti-cheat titles.",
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
            "Remove unused PROTON_XESS_UPGRADE",
            "No Intel XeSS libraries were found in this game's installation.",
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
            "Keep NVIDIA compiled shader caches from being pruned",
            "Prevents NVIDIA's default shader cache size cap from deleting compiled shaders and causing repeat shader-compilation stutter.",
        ),
        ("graphics.nvidia_shader_cache", Operation::Keep, _) => (
            "Keep persistent NVIDIA shader caching",
            "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP=1 is already set so NVIDIA preserves compiled shaders across launches.",
        ),
        ("graphics.nvidia_shader_cache", Operation::RemoveDeclaration, _) => (
            "Remove unused GPU-vendor variable",
            "This variable targets a GPU vendor that is not installed on this host, so it has no effect.",
        ),
        ("graphics.nvidia_shader_cache_retention", Operation::Set, _) => (
            "Keep NVIDIA compiled shader caches from being pruned",
            "Prevents NVIDIA's default shader cache size cap from deleting compiled shaders and causing repeat shader-compilation stutter.",
        ),
        ("graphics.nvidia_shader_cache_retention", Operation::Keep, _) => (
            "Keep persistent NVIDIA shader caching",
            "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP=1 is already set so NVIDIA preserves compiled shaders across launches.",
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
            "Turn off GameMode on Bazzite",
            "Bazzite documents GameMode as unsupported and manages performance policies without it.",
        ),
        ("cpu.power_wrapper", Operation::RemoveDeclaration, _) => (
            "Remove gamemoderun on Bazzite",
            "Bazzite documents gamemoderun as unsupported and manages performance policies without it.",
        ),
        _ => return None,
    })
}

pub(crate) fn rule_target_name(rule_id: &str) -> Option<(&'static str, &'static str)> {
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
        "graphics.nvidia_shader_cache" => (
            "NVIDIA shader cache retention",
            "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP",
        ),
        "graphics.nvidia_shader_cache_retention" => (
            "NVIDIA shader cache retention",
            "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP",
        ),
        "graphics.shader_cache_size" => ("Shader cache size limit", "MESA_SHADER_CACHE_MAX_SIZE"),
        "graphics.obsolete_dxvk" => ("Obsolete or debug DXVK option", "DXVK_CONFIG"),
        "graphics.leftover_debug_flags" => ("Leftover graphics debug flags", "RADV_DEBUG"),
        "graphics.amd_vulkan_icd" => ("AMD Vulkan driver selection", "AMD_VULKAN_ICD"),
        "cpu.power_wrapper" => ("CPU power-profile wrapper", "game-performance"),
        _ => return None,
    })
}

fn is_windows(report: &AutomaticReport) -> bool {
    report
        .execution
        .as_ref()
        .is_some_and(|e| e.platform == LaunchPlatform::Windows)
}

fn runner_supports(report: &AutomaticReport, var: &str) -> Option<bool> {
    let caps = report.runner_capabilities.as_ref()?;
    if !caps.script_scanned {
        return None;
    }
    Some(caps.supported_vars.iter().any(|v| v == var))
}

fn proton_setting(report: &AutomaticReport, key: PKey) -> Option<proton_config::Setting> {
    proton_config::settings(report)
        .into_iter()
        .find(|s| s.key == key && !s.disabled)
}

fn proton_enabled(report: &AutomaticReport, key: PKey) -> bool {
    proton_setting(report, key)
        .and_then(|s| s.value)
        .is_some_and(|v| !v.is_empty() && v != "0")
}

fn graphics_setting(report: &AutomaticReport, key: GKey) -> Option<graphics_config::Setting> {
    graphics_config::settings(report)
        .into_iter()
        .find(|s| s.key == key && !s.disabled)
}

fn is_flatpak(report: &AutomaticReport) -> bool {
    report.integration.installation == InstallationKind::Flatpak
}

fn in_gamescope(report: &AutomaticReport) -> bool {
    report.launch_chain.wrappers.contains(&Wrapper::Gamescope)
        || report.configured_tools.get("gamescope.launcher_requested")
            == Some(&crate::model::SettingValue::Boolean(true))
        || report.launcher_configuration.as_ref().is_some_and(|c| {
            c.controls
                .iter()
                .rev()
                .find(|ctrl| ctrl.key == launcher_config::LauncherControl::Gamescope)
                .and_then(|ctrl| ctrl.value)
                == Some(true)
        })
}

fn declaration_origin(
    report: &AutomaticReport,
    var: &str,
) -> Option<crate::collection::pacing::Origin> {
    if let Some(key) = PKey::from_name(var)
        && let Some(origin) = proton_config::settings(report)
            .into_iter()
            .find(|s| s.key == key && !s.disabled)
            .and_then(|s| s.origin)
    {
        return Some(origin);
    }
    if let Some(key) = GKey::from_name(var)
        && let Some(origin) = graphics_config::settings(report)
            .into_iter()
            .find(|s| s.key == key && !s.disabled)
            .and_then(|s| s.origin)
    {
        return Some(origin);
    }
    report
        .advice_context
        .as_ref()
        .and_then(|ctx| ctx.environment.get(var))
        .and_then(|decl| crate::collection::pacing::Origin::parse(&decl.source))
}

fn shared_origin_location(
    report: &AutomaticReport,
    origin: crate::collection::pacing::Origin,
) -> Option<&'static str> {
    use crate::collection::{environment::GoverlayScope, pacing::Origin};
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
    use crate::collection::pacing::Origin;
    report.integration.launcher == Launcher::Faugus
        && (report
            .proton_configuration
            .iter()
            .any(|d| d.key.name() == var && d.origin == Some(Origin::FaugusEnvironment))
            || report
                .graphics_configuration
                .iter()
                .any(|d| d.key.name() == var && d.origin == Some(Origin::FaugusEnvironment))
            || report
                .advice_context
                .as_ref()
                .and_then(|ctx| ctx.environment.get(var))
                .is_some_and(|d| d.source == "faugus.environment"))
}

pub(crate) fn gamemode_toggle_location(launcher: Launcher) -> Option<&'static str> {
    match launcher {
        Launcher::Lutris => {
            Some("Lutris → Configure this game → System options → Enable Feral GameMode")
        }
        Launcher::Heroic => Some("Heroic → Game settings → Use GameMode"),
        Launcher::Faugus => Some("Faugus → Edit game → GameMode"),
        _ => None,
    }
}

fn uses_gsa_run(report: &AutomaticReport) -> bool {
    report.launch_chain.wrappers.contains(&Wrapper::GsaRun)
}

fn uses_goverlay_per_game(report: &AutomaticReport) -> bool {
    if !report.launch_chain.wrappers.contains(&Wrapper::Goverlay) {
        return false;
    }
    if report.goverlay_profiles.is_empty() {
        return true;
    }
    report.goverlay_profiles.len() == 1
        && report.goverlay_profiles[0].scope
            == crate::collection::environment::GoverlayScope::PerGame
        && report.goverlay_profiles[0].selected.tweaks_enabled
}

fn edit_location(report: &AutomaticReport) -> Option<&'static str> {
    if !matches!(
        report.integration.installation,
        InstallationKind::Native | InstallationKind::Flatpak
    ) {
        return None;
    }
    match report.integration.launcher {
        Launcher::Steam => {
            if crate::collection::environment::resolved(report)
                && crate::collection::environment::selected_steam_sources_read(report)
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
    let (instruction, rollback) = if uses_gsa_run(report) {
        (
            format!(
                "Set {var}={val} in {location} (Tweaks tab → Apply). Existing global and per-game gsa-run settings stay intact."
            ),
            format!("Unset or remove {var} from {location}."),
        )
    } else if report.integration.launcher == Launcher::Steam {
        let instr = if uses_goverlay_per_game(report) {
            format!(
                "Add {var}={val} under [Env] in {location}. Preserve existing settings and options."
            )
        } else {
            format!(
                "Add {var}={val} before %command% in {location} (or add {var}={val} under [Env] in your per-game GOverlay profile). Preserve existing wrappers and options."
            )
        };
        (
            instr,
            format!("Remove {var}={val} from {location} to undo this change."),
        )
    } else {
        (
            format!("Add {var}={val} in {location}. Preserve all other options."),
            format!("Remove {var}={val} from {location} to undo this change."),
        )
    };
    action(
        Operation::Set,
        var,
        Some(Value::Integer(val)),
        &instruction,
        conditions,
        Some(&rollback),
    )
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

fn has_vendor(report: &AutomaticReport, vendor: GpuVendor) -> bool {
    report.system.gpus.iter().any(|g| g.vendor == vendor)
        || report
            .system
            .vulkan_devices
            .iter()
            .any(|d| d.is_hardware() && d.vendor == vendor)
}

fn only_vendor(report: &AutomaticReport, vendor: GpuVendor) -> bool {
    !report.system.gpus.is_empty() && report.system.gpus.iter().all(|g| g.vendor == vendor)
}

fn has_game_role(report: &AutomaticReport, role: &str) -> bool {
    report
        .binaries
        .iter()
        .any(|b| b.area == Area::Game && b.result.issue.is_none() && b.role == role)
}

fn game_binary_scan_complete(report: &AutomaticReport) -> bool {
    report
        .binaries
        .iter()
        .any(|b| b.area == Area::Game && b.result.issue.is_none())
        && !report.coverage.iter().any(|g| {
            g.area == Area::Game
                && matches!(
                    g.source.as_str(),
                    "binary_search" | "binary_search_depth" | "binary_candidates"
                )
        })
}

fn anti_cheat_label(hints: &[AntiCheatHint]) -> String {
    hints
        .iter()
        .map(|h| match h {
            AntiCheatHint::EasyAntiCheat => "Easy Anti-Cheat",
            AntiCheatHint::BattlEye => "BattlEye",
        })
        .collect::<Vec<_>>()
        .join(" and ")
}

fn dxvk_major(report: &AutomaticReport) -> Option<u16> {
    report
        .runner_components
        .iter()
        .find(|m| m.component == Component::Dxvk)
        .and_then(|m| m.tag.as_ref())
        .map(|t| t.major)
}

pub(super) fn evaluate(
    rule_id: &str,
    report: &AutomaticReport,
    context: &Context,
    finding: &mut Finding,
) -> Option<Action> {
    let mut act = match rule_id {
        "proton.ntsync" => eval_ntsync(report, context, finding),
        "proton.wayland" => eval_wayland(report, finding),
        "proton.hdr_prerequisites" => eval_hdr(report, finding),
        "proton.dlss_upgrade" => eval_dlss_upgrade(report, finding),
        "proton.fsr4_upgrade" => eval_fsr4_upgrade(report, finding),
        "proton.xess_upgrade" => eval_xess_upgrade(report, finding),
        "proton.local_shader_cache" => eval_local_shader_cache(report, finding),
        "proton.wow64_and_laa" => eval_wow64_and_laa(report, finding),
        "proton.pipewire" => eval_pipewire(report, finding),
        "proton.dxvk_d3d8" => eval_dxvk_d3d8(report, finding),
        "proton.nvapi_policy" => eval_nvapi_policy(report, finding),
        "proton.optiscaler_anticheat" => eval_optiscaler_anticheat(report, finding),
        "proton.sdl_alias" => eval_sdl_alias(report, finding),
        "proton.unsupported_flag" => eval_unsupported_flag(report, finding),
        "graphics.nvidia_shader_cache" => eval_nvidia_shader_cache(report, finding),
        "graphics.nvidia_shader_cache_retention" => {
            eval_nvidia_shader_cache_retention(report, finding)
        }
        "graphics.shader_cache_size" => eval_shader_cache_size(report, finding),
        "graphics.obsolete_dxvk" => eval_obsolete_dxvk(report, context, finding),
        "graphics.leftover_debug_flags" => eval_leftover_debug_flags(report, finding),
        "graphics.amd_vulkan_icd" => eval_amd_vulkan_icd(report, finding),
        "cpu.power_wrapper" => eval_power_wrapper(report, finding),
        _ => None,
    }?;
    // In Faugus, global `envar.json` overrides per-game `launch_arguments`
    // (`FaugusGlobalLast`). Suppress per-game `Set` edits that would be clobbered.
    if act.operation == Operation::Set && faugus_envar_defines(report, &act.target) {
        finding.missing.push(format!(
            "{} is defined in Faugus global environment (envar.json), which overrides per-game Launch arguments; update or remove it in envar.json first.",
            act.target
        ));
        return None;
    }
    // When a RemoveDeclaration targets variable(s) saved in a shared/global layer,
    // point instructions at that actual layer instead of per-game settings.
    if act.operation == Operation::RemoveDeclaration
        && let Some(per_game_loc) = edit_location(report)
    {
        let vars: Vec<&str> = match &act.value {
            Some(Value::Tokens(tokens)) if !tokens.is_empty() => {
                tokens.iter().map(String::as_str).collect()
            }
            _ => vec![act.target.as_str()],
        };
        let mut shared_locs: Vec<&'static str> = vars
            .iter()
            .filter_map(|v| declaration_origin(report, v))
            .filter_map(|origin| shared_origin_location(report, origin))
            .collect();
        shared_locs.sort_unstable();
        shared_locs.dedup();
        if shared_locs.len() == 1
            && vars.iter().all(|v| {
                declaration_origin(report, v).and_then(|o| shared_origin_location(report, o))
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
            let note = "This setting is saved in a shared/global profile and affects other games that inherit it.";
            if !act.conditions.iter().any(|c| c == note) {
                act.conditions.push(note.into());
            }
        }
    }
    Some(act)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::{
        ChainStatus, HostCapabilities, Method, Observation, RunnerCapabilities,
        environment::{GoverlayProfile, GoverlaySaved, GoverlayScope},
        pacing::Selection,
        vulkan_probe::{VulkanDevice, VulkanDriverId},
    };
    use crate::model::FactKind;
    use std::collections::BTreeMap;

    #[test]
    fn uses_gsa_run_prose_uses_tweaks_tab_and_never_mentions_before_command_or_goverlay() {
        let mut r = crate::advice::tests::report(999_999, false);
        r.launch_chain.status = ChainStatus::Supported;
        r.launch_chain.wrappers = vec![Wrapper::GsaRun, Wrapper::Goverlay];
        r.goverlay_profiles = vec![GoverlayProfile {
            scope: GoverlayScope::PerGame,
            selected: GoverlaySaved {
                tweaks_enabled: true,
                values: BTreeMap::new(),
                game_performance: None,
                gamemode: None,
            },
            unselected_global: None,
        }];
        r.observations.push(Observation {
            source: "steam.launch_options".into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some("0".repeat(64)),
        });
        r.observations.push(Observation {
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
        r.system.gpus = vec![crate::collection::Gpu {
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
        r.runner_capabilities = Some(RunnerCapabilities {
            script_scanned: true,
            supported_vars: vec![
                "PROTON_USE_NTSYNC".into(),
                "PROTON_ENABLE_WAYLAND".into(),
                "PROTON_LOCAL_SHADER_CACHE".into(),
                "PROTON_USE_PIPEWIRE".into(),
            ],
        });
        graphics_config::record(
            &mut r.graphics_configuration,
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
            assert_eq!(act.operation, Operation::Set);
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
            assert_eq!(
                rb,
                format!("Unset or remove {} from GSA launch profile.", act.target)
            );
        }

        // Without gsa-run (and without GOverlay per-game), Steam still uses before %command%
        r.launch_chain.wrappers.clear();
        r.goverlay_profiles.clear();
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
}
