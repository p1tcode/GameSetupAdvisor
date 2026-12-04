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
                if report.launch_chain.wrappers.contains(&Wrapper::Goverlay) {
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
                Some("Lutris → Configure this game → System options → Environment variables")
            } else {
                None
            }
        }
        Launcher::Heroic => {
            if launcher_config::saved_order_known(report) {
                Some("Heroic → Game settings → Advanced → Environment variables")
            } else {
                None
            }
        }
        Launcher::Faugus => {
            if launcher_config::saved_order_known(report) {
                Some("Faugus → Edit game → Launch arguments")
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
    let instruction = if report.integration.launcher == Launcher::Steam {
        format!(
            "Add {var}={val} before %command% in {location} (or add {var}={val} under [Env] in your per-game GOverlay profile). Preserve existing wrappers and options."
        )
    } else {
        format!("Add {var}={val} in {location}. Preserve all other options.")
    };
    let rollback = format!("Remove {var}={val} from {location} to undo this change.");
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
    match rule_id {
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
    }
}

fn eval_ntsync(
    report: &AutomaticReport,
    context: &Context,
    finding: &mut Finding,
) -> Option<Action> {
    if !is_windows(report) {
        return None;
    }
    let host_caps = report.system.host_capabilities.as_ref()?;
    let supported = runner_supports(report, "PROTON_USE_NTSYNC");
    let supported_no = runner_supports(report, "PROTON_NO_NTSYNC");
    let use_on = proton_enabled(report, PKey::UseNtsync);
    let no_on = proton_enabled(report, PKey::NoNtsync);
    let location = edit_location(report)?;

    if use_on && !host_caps.ntsync_device {
        if no_on {
            finding.basis.push(
                "Both PROTON_USE_NTSYNC and PROTON_NO_NTSYNC are set, and kernel ntsync support (sysfs misc ntsync) was not detected on this host."
                    .into(),
            );
            let rollback = format!(
                "Restore PROTON_USE_NTSYNC and PROTON_NO_NTSYNC in {location} to undo this change."
            );
            return Some(action(
                Operation::RemoveDeclaration,
                "proton.ntsync_ineffective",
                Some(Value::Tokens(vec![
                    "PROTON_USE_NTSYNC".to_owned(),
                    "PROTON_NO_NTSYNC".to_owned(),
                ])),
                &format!(
                    "This kernel does not expose the ntsync driver and conflicting NTSync flags are set. Remove PROTON_USE_NTSYNC and PROTON_NO_NTSYNC from {location}. Preserve all other options."
                ),
                &["Load the ntsync kernel module or upgrade to Linux 6.14+ if you want NTSync."],
                Some(&rollback),
            ));
        }
        finding.basis.push(
            "PROTON_USE_NTSYNC is set, but kernel ntsync support (sysfs misc ntsync) was not detected on this host."
                .into(),
        );
        return Some(remove_env_action(
            "PROTON_USE_NTSYNC",
            location,
            "This kernel does not expose the ntsync driver, so PROTON_USE_NTSYNC has no effect.",
            &["Load the ntsync kernel module or upgrade to Linux 6.14+ if you want NTSync."],
        ));
    }

    if use_on && no_on && supported != Some(false) {
        finding.basis.push(
            "Both PROTON_USE_NTSYNC and PROTON_NO_NTSYNC are enabled in saved launch settings."
                .into(),
        );
        return Some(remove_env_action(
            "PROTON_NO_NTSYNC",
            location,
            "Conflicting NTSync flags detected.",
            &["Remove PROTON_NO_NTSYNC if you intend to use kernel NTSync synchronization."],
        ));
    }

    if use_on && host_caps.ntsync_device && supported != Some(false) {
        let mut conflicts = Vec::new();
        let mut forced_wine_sync = false;
        if proton_enabled(report, PKey::NoFsync) {
            conflicts.push("PROTON_NO_FSYNC".to_owned());
        }
        if proton_enabled(report, PKey::NoEsync) {
            conflicts.push("PROTON_NO_ESYNC".to_owned());
        }
        for key in ["WINEFSYNC", "WINEESYNC"] {
            if let Some(decl) = context.environment.get(key)
                && let Value::Integer(n) = decl.value
            {
                if n != 0 {
                    forced_wine_sync = true;
                }
                conflicts.push(key.to_owned());
            }
        }
        if !conflicts.is_empty() {
            let list = conflicts.join(", ");
            finding.basis.push(format!(
                "PROTON_USE_NTSYNC=1 is active alongside conflicting or redundant sync overrides: {list}."
            ));
            let target = if conflicts.len() == 1 {
                conflicts[0].clone()
            } else {
                "proton.ntsync_conflicts".into()
            };
            let why = if forced_wine_sync {
                format!(
                    "WINEFSYNC=1 or WINEESYNC=1 forces legacy Wine sync backends against PROTON_USE_NTSYNC=1, and FSync or ESync disable switches are superseded by NTSync. Remove {list} from {location} while keeping PROTON_USE_NTSYNC=1."
                )
            } else {
                format!(
                    "PROTON_USE_NTSYNC=1 supersedes FSync and ESync switches ({list}). Remove {list} from {location} while keeping PROTON_USE_NTSYNC=1."
                )
            };
            let rollback = format!("Restore {list} in {location} to undo this change.");
            return Some(action(
                Operation::RemoveDeclaration,
                &target,
                Some(Value::Tokens(conflicts)),
                &why,
                &[
                    "Keep PROTON_USE_NTSYNC=1 active; remove the conflicting or redundant sync flags only if you intend to use NTSync.",
                ],
                Some(&rollback),
            ));
        }
    }

    if host_caps.ntsync_device && !no_on {
        if supported == Some(true) {
            finding.basis.push(
                "Kernel ntsync driver is present and the selected Proton script reads PROTON_USE_NTSYNC."
                    .into(),
            );
            if use_on {
                return Some(action(
                    Operation::Keep,
                    "PROTON_USE_NTSYNC",
                    None,
                    "Keep PROTON_USE_NTSYNC=1. Kernel ntsync and runner support are both present.",
                    &[],
                    None,
                ));
            }
            let mut conditions = vec![
                "NTSync reduces Windows thread-synchronization overhead on supported kernels and Proton builds.",
                "If a specific game exhibits stability issues under NTSync, revert using the undo step.",
            ];
            if is_flatpak(report) {
                conditions.push(
                    "Flatpak installation: requires ntsync device access in the sandbox permissions.",
                );
            }
            return Some(set_env_action(
                report,
                "PROTON_USE_NTSYNC",
                1,
                location,
                &conditions,
            ));
        }
        if !use_on && supported == Some(false) && supported_no == Some(true) {
            finding.basis.push(
                "Kernel ntsync driver is present and the selected Proton script exposes PROTON_NO_NTSYNC (NTSync enabled by default)."
                    .into(),
            );
            return Some(action(
                Operation::Keep,
                "PROTON_NO_NTSYNC",
                None,
                "Leave PROTON_NO_NTSYNC unset. Kernel ntsync is available and this Proton build enables NTSync by default.",
                &[],
                None,
            ));
        }
    }
    None
}

fn eval_wayland(report: &AutomaticReport, finding: &mut Finding) -> Option<Action> {
    if !is_windows(report) {
        return None;
    }
    let session = report.system.session.as_deref()?;
    let supported = runner_supports(report, "PROTON_ENABLE_WAYLAND");
    let enable_on = proton_enabled(report, PKey::EnableWayland);
    let use_on = proton_enabled(report, PKey::UseWayland);
    let any_wayland = enable_on || use_on;
    let in_gamescope = report.launch_chain.wrappers.contains(&Wrapper::Gamescope);
    let location = edit_location(report)?;

    if any_wayland && session == "x11" {
        let var = if enable_on {
            "PROTON_ENABLE_WAYLAND"
        } else {
            "PROTON_USE_WAYLAND"
        };
        finding.basis.push(format!(
            "{var} is enabled, but the collected session type is X11."
        ));
        return Some(remove_env_action(
            var,
            location,
            "Native Wine Wayland requires a Wayland session.",
            &["Keep this variable only if you normally launch this game from a Wayland session."],
        ));
    }

    if any_wayland && in_gamescope {
        let var = if enable_on {
            "PROTON_ENABLE_WAYLAND"
        } else {
            "PROTON_USE_WAYLAND"
        };
        finding.basis.push(format!(
            "{var} is combined with Gamescope in the launch command."
        ));
        return Some(remove_env_action(
            var,
            location,
            "Gamescope provides its own nested display bridge and commonly conflicts with PROTON_ENABLE_WAYLAND.",
            &["Keep it only if you have verified Gamescope with native Wine Wayland on this game."],
        ));
    }

    if session == "wayland" && supported == Some(true) && !in_gamescope {
        finding.basis.push(
            "Wayland desktop session detected and the selected Proton script supports PROTON_ENABLE_WAYLAND."
                .into(),
        );
        if any_wayland {
            return Some(action(
                Operation::Keep,
                "PROTON_ENABLE_WAYLAND",
                None,
                "Keep PROTON_ENABLE_WAYLAND=1 for native Wayland display and lower input latency.",
                &[],
                None,
            ));
        }
        // When PROTON_ENABLE_HDR=1 is configured without Wayland, `proton.hdr_prerequisites`
        // emits the single Set PROTON_ENABLE_WAYLAND=1 action with HDR prerequisite context.
        if proton_enabled(report, PKey::EnableHdr) {
            return None;
        }
        let mut conditions = vec![
            "Native Wine Wayland avoids XWayland overhead and is required for native Wayland HDR.",
            "Some older games, third-party launchers or Steam Overlay features may behave better under XWayland; revert if you notice cursor or overlay issues.",
        ];
        if is_flatpak(report) {
            conditions
                .push("Flatpak installation: requires Wayland socket permission in the sandbox.");
        }
        return Some(set_env_action(
            report,
            "PROTON_ENABLE_WAYLAND",
            1,
            location,
            &conditions,
        ));
    }
    None
}

fn eval_hdr(report: &AutomaticReport, finding: &mut Finding) -> Option<Action> {
    if !is_windows(report) || !proton_enabled(report, PKey::EnableHdr) {
        return None;
    }
    let session = report.system.session.as_deref()?;
    let wayland_on =
        proton_enabled(report, PKey::EnableWayland) || proton_enabled(report, PKey::UseWayland);
    let in_gamescope = report.launch_chain.wrappers.contains(&Wrapper::Gamescope);
    if in_gamescope || (session == "wayland" && wayland_on) {
        return None;
    }
    let location = edit_location(report)?;
    if session == "wayland" && runner_supports(report, "PROTON_ENABLE_WAYLAND") == Some(true) {
        finding.basis.push(
            "PROTON_ENABLE_HDR=1 is configured on Wayland without PROTON_ENABLE_WAYLAND=1 or Gamescope."
                .into(),
        );
        let mut conditions = vec![
            "Proton's native Wayland HDR path requires PROTON_ENABLE_WAYLAND=1 (or launching inside Gamescope with --hdr-enabled).",
        ];
        if is_flatpak(report) {
            conditions
                .push("Flatpak installation: requires Wayland socket permission in the sandbox.");
        }
        return Some(set_env_action(
            report,
            "PROTON_ENABLE_WAYLAND",
            1,
            location,
            &conditions,
        ));
    }
    if session == "x11" {
        finding.basis.push(
            "PROTON_ENABLE_HDR=1 is configured, but the collected session is X11 without Gamescope."
                .into(),
        );
        return Some(remove_env_action(
            "PROTON_ENABLE_HDR",
            location,
            "HDR in Proton requires a Wayland compositor or Gamescope.",
            &["Keep this variable only if you switch to a Wayland session when playing."],
        ));
    }
    None
}

fn eval_dlss_upgrade(report: &AutomaticReport, finding: &mut Finding) -> Option<Action> {
    if !is_windows(report) {
        return None;
    }
    let dlss_present =
        has_game_role(report, "dlss_component") || has_game_role(report, "streamline_component");
    let has_nvidia = has_vendor(report, GpuVendor::Nvidia);
    let enabled = proton_enabled(report, PKey::DlssUpgrade);
    let supported = runner_supports(report, "PROTON_DLSS_UPGRADE");
    let location = edit_location(report)?;

    if enabled && !has_nvidia && !report.system.gpus.is_empty() {
        finding.basis.push(
            "PROTON_DLSS_UPGRADE is enabled, but no NVIDIA GPU was detected in the host inventory."
                .into(),
        );
        return Some(remove_env_action(
            "PROTON_DLSS_UPGRADE",
            location,
            "DLSS upgrade applies only to NVIDIA RTX GPUs.",
            &["Keep this variable only if you use OptiScaler or an external NVIDIA GPU."],
        ));
    }

    if enabled && !dlss_present && game_binary_scan_complete(report) {
        finding.basis.push(
            "PROTON_DLSS_UPGRADE is enabled, but completed game binary inspection found no DLSS or Streamline DLLs."
                .into(),
        );
        return Some(remove_env_action(
            "PROTON_DLSS_UPGRADE",
            location,
            "This game does not appear to bundle DLSS libraries.",
            &["Keep this variable only if the game downloads DLSS DLLs into a separate directory."],
        ));
    }

    if !report.anti_cheat_hints.is_empty() {
        if enabled {
            let ac = anti_cheat_label(&report.anti_cheat_hints);
            finding.basis.push(format!(
                "PROTON_DLSS_UPGRADE is enabled, and {ac} files were detected in the game installation."
            ));
            return Some(remove_env_action(
                "PROTON_DLSS_UPGRADE",
                location,
                "Replacing signed upscaler DLLs on anti-cheat titles can trigger integrity failures or kicks.",
                &[
                    "Keep PROTON_DLSS_UPGRADE only if you have confirmed this anti-cheat title permits upgraded NGX DLLs.",
                ],
            ));
        }
        return None;
    }

    if dlss_present && has_nvidia && supported == Some(true) {
        finding.basis.push(
            "Game bundles DLSS or Streamline libraries, an NVIDIA GPU is present, no anti-cheat markers were found, and the selected Proton script supports PROTON_DLSS_UPGRADE."
                .into(),
        );
        if enabled {
            return Some(action(
                Operation::Keep,
                "PROTON_DLSS_UPGRADE",
                None,
                "Keep PROTON_DLSS_UPGRADE=1 to use the newer DLSS library supplied by your Proton runner.",
                &[],
                None,
            ));
        }
        return Some(set_env_action(
            report,
            "PROTON_DLSS_UPGRADE",
            1,
            location,
            &[
                "Upgrades the game's bundled DLSS library to the newer version provided by your Proton build.",
                "Revert using the undo step if the upgraded DLSS DLL causes visual artifacts or instability.",
            ],
        ));
    }
    None
}

fn eval_fsr4_upgrade(report: &AutomaticReport, finding: &mut Finding) -> Option<Action> {
    if !is_windows(report) {
        return None;
    }
    let fsr_present = has_game_role(report, "fsr_component");
    let has_amd = has_vendor(report, GpuVendor::Amd);
    let use_fsr4 = proton_enabled(report, PKey::Fsr4Upgrade);
    let use_rdna3 = proton_enabled(report, PKey::Fsr4Rdna3Upgrade);
    let enabled = use_fsr4 || use_rdna3;
    let mut active_vars = Vec::new();
    if use_fsr4 {
        active_vars.push("PROTON_FSR4_UPGRADE".to_owned());
    }
    if use_rdna3 {
        active_vars.push("PROTON_FSR4_RDNA3_UPGRADE".to_owned());
    }
    let active_list = active_vars.join(", ");
    let active_var = if use_rdna3 && !use_fsr4 {
        "PROTON_FSR4_RDNA3_UPGRADE"
    } else {
        "PROTON_FSR4_UPGRADE"
    };
    let supported = runner_supports(report, active_var);
    let location = edit_location(report)?;
    let remove_fsr4 = |why: &str, conditions: &[&str]| -> Action {
        if active_vars.len() == 1 {
            remove_env_action(&active_vars[0], location, why, conditions)
        } else {
            let instruction =
                format!("{why} Remove {active_list} from {location}. Preserve all other options.");
            let rollback = format!("Restore {active_list} in {location} to undo this change.");
            action(
                Operation::RemoveDeclaration,
                "proton.fsr4_conflicts",
                Some(Value::Tokens(active_vars.clone())),
                &instruction,
                conditions,
                Some(&rollback),
            )
        }
    };

    if enabled && !has_amd && !report.system.gpus.is_empty() {
        finding.basis.push(format!(
            "{active_list} is enabled, but no AMD GPU was detected in the host inventory."
        ));
        return Some(remove_fsr4(
            "FSR 4 upgrade targets AMD RDNA GPUs.",
            &["Keep this variable only if you connect an AMD eGPU."],
        ));
    }

    if enabled && !fsr_present && game_binary_scan_complete(report) {
        finding.basis.push(format!(
            "{active_list} is enabled, but completed game binary inspection found no AMD FidelityFX FSR DLLs."
        ));
        return Some(remove_fsr4(
            "This game does not appear to bundle AMD FidelityFX FSR libraries.",
            &[
                "Keep this variable only if the game downloads FSR DLLs outside its install directory.",
            ],
        ));
    }

    if !report.anti_cheat_hints.is_empty() {
        if enabled {
            let ac = anti_cheat_label(&report.anti_cheat_hints);
            finding.basis.push(format!(
                "{active_list} is enabled, and {ac} files were detected in the game installation."
            ));
            return Some(remove_fsr4(
                "Replacing upscaler DLLs on anti-cheat titles can trigger integrity errors.",
                &["Keep this variable only if you confirmed this title allows FSR DLL upgrades."],
            ));
        }
        return None;
    }

    if fsr_present && has_amd && supported == Some(true) {
        let amd_selected = only_vendor(report, GpuVendor::Amd)
            || crate::collection::capabilities::selected_gpu_vendor(report) == Some(GpuVendor::Amd);
        if amd_selected {
            finding.basis.push(format!(
                "Game bundles AMD FidelityFX FSR libraries, an AMD GPU is selected, no anti-cheat markers were found, and the selected Proton script supports {active_var}."
            ));
            if enabled {
                return Some(action(
                    Operation::Keep,
                    active_var,
                    None,
                    &format!("Keep {active_var}=1 for FSR 4 upscaling on compatible AMD hardware."),
                    &[],
                    None,
                ));
            }
            return Some(set_env_action(
                report,
                "PROTON_FSR4_UPGRADE",
                1,
                location,
                &[
                    "Requires an AMD RDNA 4 GPU (or use PROTON_FSR4_RDNA3_UPGRADE=1 on RDNA 3) and FSR 3.1+ support in the game.",
                    "Revert using the undo step if your GPU generation or game build does not support FSR 4.",
                ],
            ));
        }
        if enabled {
            finding.basis.push(format!(
                "Game bundles AMD FidelityFX FSR libraries and {active_var} is configured on a multi-GPU host with an AMD GPU installed."
            ));
            return Some(action(
                Operation::Keep,
                active_var,
                None,
                &format!("Keep {active_var}=1 if this game runs on your AMD GPU."),
                &["Confirm this game runs on your AMD GPU rather than another installed GPU."],
                None,
            ));
        }
        finding.basis.push(
            "Game bundles AMD FidelityFX FSR libraries and an AMD GPU is installed alongside another GPU."
                .into(),
        );
        finding.missing.push(
            "An explicit PCI GPU selector (MESA_VK_DEVICE_SELECT or DRI_PRIME) targeting your AMD GPU on this multi-GPU host."
                .into(),
        );
        return None;
    }
    None
}

fn eval_xess_upgrade(report: &AutomaticReport, finding: &mut Finding) -> Option<Action> {
    if !is_windows(report) {
        return None;
    }
    let xess_present = has_game_role(report, "xess_component");
    let enabled = proton_enabled(report, PKey::XessUpgrade);
    let supported = runner_supports(report, "PROTON_XESS_UPGRADE");
    let location = edit_location(report)?;

    if enabled && !xess_present && game_binary_scan_complete(report) {
        finding.basis.push(
            "PROTON_XESS_UPGRADE is enabled, but completed game binary inspection found no XeSS DLLs."
                .into(),
        );
        return Some(remove_env_action(
            "PROTON_XESS_UPGRADE",
            location,
            "This game does not appear to bundle Intel XeSS libraries.",
            &[
                "Keep this variable only if the game stores XeSS DLLs outside its install directory.",
            ],
        ));
    }

    if !report.anti_cheat_hints.is_empty() {
        return None;
    }

    if xess_present && supported == Some(true) {
        finding.basis.push(
            "Game bundles Intel XeSS libraries, no anti-cheat markers were found, and the selected Proton script supports PROTON_XESS_UPGRADE."
                .into(),
        );
        if enabled {
            return Some(action(
                Operation::Keep,
                "PROTON_XESS_UPGRADE",
                None,
                "Keep PROTON_XESS_UPGRADE=1 to use the updated XeSS library from your Proton build.",
                &[],
                None,
            ));
        }
        return Some(set_env_action(
            report,
            "PROTON_XESS_UPGRADE",
            1,
            location,
            &[
                "Upgrades the game's bundled XeSS DLL to the newer version shipped with your Proton runner.",
                "Revert using the undo step if XeSS exhibits artifacts in this title.",
            ],
        ));
    }
    None
}

fn eval_local_shader_cache(report: &AutomaticReport, finding: &mut Finding) -> Option<Action> {
    if !is_windows(report) || runner_supports(report, "PROTON_LOCAL_SHADER_CACHE") != Some(true) {
        return None;
    }
    let enabled = proton_enabled(report, PKey::LocalShaderCache);
    let location = edit_location(report)?;
    finding.basis.push(
        "The selected Proton script supports PROTON_LOCAL_SHADER_CACHE for per-game shader caching."
            .into(),
    );
    if enabled {
        return Some(action(
            Operation::Keep,
            "PROTON_LOCAL_SHADER_CACHE",
            None,
            "Keep PROTON_LOCAL_SHADER_CACHE=1 to isolate this game's compiled shaders in its prefix.",
            &[],
            None,
        ));
    }
    Some(set_env_action(
        report,
        "PROTON_LOCAL_SHADER_CACHE",
        1,
        location,
        &[
            "Keeps compiled shader caches scoped per game so global cache pruning does not trigger re-compilation stutter.",
            "Uses slightly more disk space inside the game's compatibility prefix; revert if you prefer a shared cache.",
        ],
    ))
}

fn eval_wow64_and_laa(report: &AutomaticReport, finding: &mut Finding) -> Option<Action> {
    if !is_windows(report) {
        return None;
    }
    let exes: Vec<_> = report
        .binaries
        .iter()
        .filter(|b| b.area == Area::Game && b.role == "executable" && b.result.issue.is_none())
        .filter_map(|b| b.result.evidence.as_ref())
        .collect();
    if exes.is_empty() {
        return None;
    }
    let has_32bit = exes.iter().any(|e| e.format == PeFormat::Pe32);
    let has_64bit = exes.iter().any(|e| e.format == PeFormat::Pe32Plus);
    let location = edit_location(report)?;

    // 1. Flag unused 32-bit LAA override on strictly 64-bit games.
    if !has_32bit
        && has_64bit
        && game_binary_scan_complete(report)
        && proton_enabled(report, PKey::LargeAddressAware)
    {
        finding.basis.push(
            "PROTON_FORCE_LARGE_ADDRESS_AWARE is set, but every inspected game executable is 64-bit (PE32+)."
                .into(),
        );
        return Some(remove_env_action(
            "PROTON_FORCE_LARGE_ADDRESS_AWARE",
            location,
            "Large Address Aware only affects 32-bit Windows binaries.",
            &["Keep this variable only if a separate 32-bit companion binary needs it."],
        ));
    }

    // 2. Recommend PROTON_USE_WOW64=1 for 32-bit games when the runner supports it.
    if has_32bit && !has_64bit && runner_supports(report, "PROTON_USE_WOW64") == Some(true) {
        finding.basis.push(
            "Static PE inspection identified 32-bit Windows executable(s) and the selected Proton script supports PROTON_USE_WOW64."
                .into(),
        );
        if proton_enabled(report, PKey::UseWow64) {
            return Some(action(
                Operation::Keep,
                "PROTON_USE_WOW64",
                None,
                "Keep PROTON_USE_WOW64=1 for modern 32-bit WoW64 execution.",
                &[],
                None,
            ));
        }
        return Some(set_env_action(
            report,
            "PROTON_USE_WOW64",
            1,
            location,
            &[
                "Runs 32-bit Windows binaries through Wine's modern WoW64 layer without relying on legacy 32-bit host libraries.",
                "Some older 32-bit DRM or mod loaders still prefer traditional multilib Wine; revert if the game fails to start.",
            ],
        ));
    }
    None
}

fn eval_pipewire(report: &AutomaticReport, finding: &mut Finding) -> Option<Action> {
    if !is_windows(report) {
        return None;
    }
    let host_caps = report.system.host_capabilities.as_ref()?;
    if !host_caps.pipewire_present || runner_supports(report, "PROTON_USE_PIPEWIRE") != Some(true) {
        return None;
    }
    let location = edit_location(report)?;
    finding.basis.push(
        "PipeWire is installed on the host and the selected Proton script supports PROTON_USE_PIPEWIRE."
            .into(),
    );
    if proton_enabled(report, PKey::UsePipewire) {
        return Some(action(
            Operation::Keep,
            "PROTON_USE_PIPEWIRE",
            None,
            "Keep PROTON_USE_PIPEWIRE=1 for native low-latency PipeWire audio.",
            &[],
            None,
        ));
    }
    let mut conditions = vec![
        "Uses PipeWire audio directly instead of PulseAudio compatibility bridging.",
        "Revert using the undo step if you hear crackling or missing audio channels in this game.",
    ];
    if is_flatpak(report) {
        conditions.push(
            "Flatpak installation: requires PipeWire or PulseAudio socket access in the sandbox.",
        );
    }
    Some(set_env_action(
        report,
        "PROTON_USE_PIPEWIRE",
        1,
        location,
        &conditions,
    ))
}

fn eval_unsupported_flag(report: &AutomaticReport, finding: &mut Finding) -> Option<Action> {
    if !is_windows(report) {
        return None;
    }
    let caps = report.runner_capabilities.as_ref()?;
    if !caps.script_scanned {
        return None;
    }
    let location = edit_location(report)?;
    // Find any active, resolved per-game PROTON_* setting not referenced by the selected script.
    // Skip PROTON_ENABLE_NVAPI when the dedicated cachyos.legacy_nvapi_toggle rule handles it.
    let cachyos_pinned = super::scoped_runner(report);
    let mut unsupported = Vec::new();
    for setting in proton_config::settings(report) {
        if setting.disabled || !setting.resolved {
            continue;
        }
        let name = setting.key.name();
        if name == "PROTON_LOG" || (cachyos_pinned && name == "PROTON_ENABLE_NVAPI") {
            continue;
        }
        if !caps.supported_vars.iter().any(|v| v == name) {
            unsupported.push(name.to_owned());
        }
    }
    if unsupported.is_empty() {
        return None;
    }
    let list = unsupported.join(", ");
    finding.basis.push(format!(
        "Static scan of the selected runner's proton script did not find references to: {list}."
    ));
    let target = if unsupported.len() == 1 {
        unsupported[0].clone()
    } else {
        "proton.unsupported_flags".into()
    };
    let instruction = format!(
        "Your selected Proton build does not appear to read {list}. Remove unused variables from {location} (or switch to a Proton build such as Proton-CachyOS or GE-Proton that implements them)."
    );
    let rollback = format!("Restore {list} in {location} if an external wrapper reads them.");
    Some(action(
        Operation::RemoveDeclaration,
        &target,
        Some(Value::Tokens(unsupported)),
        &instruction,
        &[
            "Confirm no external wrapper script independently consumes these variable names.",
            "Different Proton forks (Valve, Experimental, CachyOS, GE-Proton) support different PROTON_* flags.",
        ],
        Some(&rollback),
    ))
}

fn recommend_nvidia_cache_retention(
    report: &AutomaticReport,
    finding: &mut Finding,
    location: &str,
) -> Action {
    finding.basis.push(
        "An NVIDIA GPU was detected. NVIDIA's shader disk cache prunes compiled shaders by default once its size cap is reached."
            .into(),
    );
    if let Some(setting) = graphics_setting(report, GKey::NvidiaCacheSkipCleanup)
        && setting.value.as_deref() == Some("1")
    {
        return action(
            Operation::Keep,
            "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP",
            None,
            "Keep __GL_SHADER_DISK_CACHE_SKIP_CLEANUP=1 so compiled NVIDIA shaders are not prematurely evicted.",
            &[],
            None,
        );
    }
    let mut conditions = vec![
        "Prevents NVIDIA's driver from deleting cached shaders and causing repeat shader-compilation stutter.",
        "Shader cache disk usage can grow over time; revert if disk space is constrained.",
    ];
    if is_flatpak(report) {
        conditions.push(
            "Flatpak installation: applies to the Flatpak NVIDIA runtime extension inside the sandbox data directory.",
        );
    }
    set_env_action(
        report,
        "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP",
        1,
        location,
        &conditions,
    )
}

fn nvidia_only_unused_amd_vars(report: &AutomaticReport) -> Vec<&'static str> {
    if !only_vendor(report, GpuVendor::Nvidia) {
        return Vec::new();
    }
    [GKey::AmdVulkanIcd, GKey::RadvPerftest, GKey::RadvDebug]
        .into_iter()
        .filter(|key| graphics_setting(report, *key).is_some())
        .map(GKey::name)
        .collect()
}

fn eval_nvidia_shader_cache(report: &AutomaticReport, finding: &mut Finding) -> Option<Action> {
    // Gate on host_capabilities so legacy/minimal snapshots without host probing stay unaffected.
    let _host_caps = report.system.host_capabilities.as_ref()?;
    let has_nvidia = has_vendor(report, GpuVendor::Nvidia);
    let location = edit_location(report)?;

    // 1. Flag NVIDIA cache flag on non-NVIDIA host.
    if !has_nvidia
        && !report.system.gpus.is_empty()
        && graphics_setting(report, GKey::NvidiaCacheSkipCleanup).is_some()
    {
        finding.basis.push(
            "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP is set, but no NVIDIA GPU was detected on this host."
                .into(),
        );
        return Some(remove_env_action(
            "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP",
            location,
            "This shader-cache variable applies only to the NVIDIA proprietary driver.",
            &["Keep it only if you switch to an NVIDIA GPU."],
        ));
    }

    // 2. Flag AMD/RADV-only variables on an NVIDIA-only host.
    let unused_amd = nvidia_only_unused_amd_vars(report);
    if !unused_amd.is_empty() {
        let list = unused_amd.join(", ");
        finding.basis.push(format!(
            "{list} is configured, but every detected GPU on this host is NVIDIA."
        ));
        if unused_amd.len() == 1 {
            return Some(remove_env_action(
                unused_amd[0],
                location,
                "This AMD or Mesa RADV variable has no effect on an NVIDIA-only host.",
                &["Keep it only if you also run this game on an AMD GPU."],
            ));
        }
        let instruction = format!(
            "These AMD or Mesa RADV variables have no effect on an NVIDIA-only host. Remove {list} from {location}. Preserve all other options."
        );
        let rollback = format!("Restore {list} in {location} to undo this change.");
        return Some(action(
            Operation::RemoveDeclaration,
            "graphics.amd_unused_flags",
            Some(Value::Tokens(
                unused_amd.into_iter().map(str::to_owned).collect(),
            )),
            &instruction,
            &["Keep them only if you also run this game on an AMD GPU."],
            Some(&rollback),
        ));
    }

    // 3. Proactively recommend __GL_SHADER_DISK_CACHE_SKIP_CLEANUP=1 on NVIDIA GPUs.
    if has_nvidia {
        return Some(recommend_nvidia_cache_retention(report, finding, location));
    }
    None
}

fn eval_nvidia_shader_cache_retention(
    report: &AutomaticReport,
    finding: &mut Finding,
) -> Option<Action> {
    let _host_caps = report.system.host_capabilities.as_ref()?;
    if nvidia_only_unused_amd_vars(report).is_empty() {
        return None;
    }
    let location = edit_location(report)?;
    Some(recommend_nvidia_cache_retention(report, finding, location))
}

fn eval_obsolete_dxvk(
    report: &AutomaticReport,
    context: &Context,
    finding: &mut Finding,
) -> Option<Action> {
    if !is_windows(report) {
        return None;
    }
    let location = edit_location(report)?;
    let major = dxvk_major(report);

    // 1. DXVK_FRAME_RATE was removed in DXVK 3.0.
    if major.is_some_and(|m| m >= 3) && context.environment.contains_key("DXVK_FRAME_RATE") {
        finding.basis.push(
            "DXVK_FRAME_RATE is configured, but the selected runner reports DXVK 3.x where DXVK_FRAME_RATE was removed."
                .into(),
        );
        return Some(remove_env_action(
            "DXVK_FRAME_RATE",
            location,
            "DXVK 3.0+ removed DXVK_FRAME_RATE.",
            &[
                "If you still want a frame-rate cap, configure it via MangoHud, Gamescope (--fps-limit) or dxvk.conf (dxgi.maxFrameRate).",
            ],
        ));
    }

    // 2. DXVK_ASYNC=1 is ignored by upstream DXVK 2.x/3.x (GPL).
    if major.is_some_and(|m| m >= 2)
        && graphics_setting(report, GKey::DxvkAsync)
            .and_then(|s| s.value)
            .as_deref()
            == Some("1")
    {
        finding.basis.push(
            "DXVK_ASYNC=1 is set with DXVK 2.x or newer. Upstream DXVK uses Vulkan Graphics Pipeline Library and ignores DXVK_ASYNC."
                .into(),
        );
        return Some(remove_env_action(
            "DXVK_ASYNC",
            location,
            "DXVK_ASYNC has no effect on upstream DXVK 2.x+.",
            &["Keep DXVK_ASYNC only if you manually installed a dxvk-gplasync fork."],
        ));
    }

    // 3. DXVK_STATE_CACHE=0 disables DXVK's shader state cache.
    if graphics_setting(report, GKey::DxvkStateCache)
        .and_then(|s| s.value)
        .as_deref()
        == Some("0")
    {
        finding
            .basis
            .push("DXVK_STATE_CACHE=0 disables DXVK's on-disk shader state cache.".into());
        return Some(remove_env_action(
            "DXVK_STATE_CACHE",
            location,
            "Disabling DXVK's state cache increases shader compilation stutter.",
            &["Keep DXVK_STATE_CACHE=0 only for intentional debugging or cache troubleshooting."],
        ));
    }

    // 4. PROTON_DLSS_INDICATOR=1 leftover debug overlay.
    if proton_enabled(report, PKey::DlssIndicator) {
        finding.basis.push(
            "PROTON_DLSS_INDICATOR=1 enables NVIDIA's on-screen DLSS debug watermark.".into(),
        );
        return Some(remove_env_action(
            "PROTON_DLSS_INDICATOR",
            location,
            "Remove the DLSS debug overlay once verification is finished.",
            &["Keep it only while actively verifying DLSS preset or resolution behavior."],
        ));
    }
    None
}

fn eval_power_wrapper(report: &AutomaticReport, finding: &mut Finding) -> Option<Action> {
    let host_caps = report.system.host_capabilities.as_ref()?;
    let location = edit_location(report)?;
    let launcher_gamemode = report.launcher_configuration.as_ref().and_then(|c| {
        c.controls
            .iter()
            .rev()
            .find(|ctrl| ctrl.key == launcher_config::LauncherControl::GameMode)
            .and_then(|ctrl| ctrl.value)
    });
    let chain_gamemode = report.launch_chain.wrappers.contains(&Wrapper::Gamemode);
    let has_gamemode = chain_gamemode || launcher_gamemode == Some(true);
    let has_game_perf = report
        .launch_chain
        .wrappers
        .contains(&Wrapper::GamePerformance);

    // 1. Bazzite explicitly documents gamemoderun as unsupported.
    if host_caps.distro == Some(DistroFamily::Bazzite) && has_gamemode {
        finding.basis.push(
            "Host distro is Bazzite, where gamemoderun is unsupported, and this game requests GameMode."
                .into(),
        );
        if report.integration.launcher != Launcher::Steam && !chain_gamemode {
            let toggle_loc =
                gamemode_toggle_location(report.integration.launcher).unwrap_or(location);
            return Some(action(
                Operation::RemoveDeclaration,
                "launcher.gamemode",
                None,
                &format!(
                    "Turn off GameMode in {toggle_loc}. Bazzite manages performance policies without GameMode."
                ),
                &[
                    "Keep it only if you explicitly installed a custom GameMode setup on this image.",
                ],
                Some(&format!(
                    "Re-enable GameMode in {toggle_loc} to undo this change."
                )),
            ));
        }
        return Some(action(
            Operation::RemoveDeclaration,
            "gamemoderun",
            None,
            &format!(
                "Remove gamemoderun from {location}. Bazzite manages performance policies without GameMode."
            ),
            &["Keep it only if you explicitly installed a custom GameMode setup on this image."],
            Some(&format!(
                "Restore gamemoderun in {location} to undo this change."
            )),
        ));
    }

    let falcond_observed = report.controllers.as_ref().is_some_and(|c| {
        c.falcond.is_some()
            || c.observed
                .contains(&crate::collection::controllers::Controller::Falcond)
    });
    let ananicy_observed = report.controllers.as_ref().is_some_and(|c| {
        c.observed
            .contains(&crate::collection::controllers::Controller::AnanicyCpp)
    });

    // 2. Prefer game-performance when installed (standard on CachyOS and compatible setups).
    if host_caps.game_performance_installed {
        if has_game_perf {
            finding.basis.push(
                "game-performance wrapper is installed and already requested for this game.".into(),
            );
            return Some(action(
                Operation::Keep,
                "game-performance",
                None,
                "Keep the game-performance wrapper so your power profile switches to performance while playing.",
                &[],
                None,
            ));
        }
        if !has_gamemode
            && !falcond_observed
            && report.integration.launcher == Launcher::Steam
            && !is_flatpak(report)
        {
            finding.basis.push(
                "The game-performance wrapper is installed on this host and no CPU power wrapper is currently configured for this game."
                    .into(),
            );
            return Some(action(
                Operation::Set,
                "game-performance",
                Some(Value::Boolean(true)),
                &format!(
                    "Add game-performance before %command% in {location} (for example, game-performance %command%) to switch your CPU power profile to performance during play."
                ),
                &[
                    "Requires an active power-profiles-daemon or tuned-ppd service supporting the performance profile.",
                    "Avoid combining game-performance with gamemoderun on Intel P-state systems.",
                ],
                Some(&format!("Remove game-performance from {location} to undo.")),
            ));
        }
    }

    // 3. Otherwise recommend gamemoderun when installed, not Bazzite, and no competing controller is observed.
    if host_caps.gamemoderun_installed
        && host_caps.distro != Some(DistroFamily::Bazzite)
        && !has_game_perf
        && !ananicy_observed
        && !falcond_observed
        && !is_flatpak(report)
    {
        if report.integration.launcher == Launcher::Steam {
            if !has_gamemode {
                finding.basis.push(
                    "gamemoderun is installed on this host and neither ananicy-cpp nor falcond was observed managing CPU policies."
                        .into(),
                );
                return Some(action(
                    Operation::Set,
                    "gamemoderun",
                    Some(Value::Boolean(true)),
                    &format!(
                        "Add gamemoderun before %command% in {location} (for example, gamemoderun %command%) to apply GameMode performance tuning during play."
                    ),
                    &[
                        "Skip GameMode if you later enable ananicy-cpp or falcond to manage CPU policies.",
                    ],
                    Some(&format!("Remove gamemoderun from {location} to undo.")),
                ));
            }
        } else if let Some(toggle_loc) = gamemode_toggle_location(report.integration.launcher) {
            if launcher_gamemode == Some(true) {
                finding.basis.push(format!(
                    "gamemoderun is installed and GameMode is enabled in {toggle_loc}."
                ));
                return Some(action(
                    Operation::Keep,
                    "launcher.gamemode",
                    None,
                    &format!("Keep GameMode enabled in {toggle_loc}."),
                    &[],
                    None,
                ));
            }
            if !has_gamemode {
                finding.basis.push(
                    "gamemoderun is installed on this host and neither ananicy-cpp nor falcond was observed managing CPU policies."
                        .into(),
                );
                return Some(action(
                    Operation::Set,
                    "launcher.gamemode",
                    Some(Value::Boolean(true)),
                    &format!(
                        "Enable GameMode in {toggle_loc} to apply GameMode performance tuning during play."
                    ),
                    &[
                        "Skip GameMode if you later enable ananicy-cpp or falcond to manage CPU policies.",
                    ],
                    Some(&format!("Turn off GameMode in {toggle_loc} to undo.")),
                ));
            }
        }
    }

    None
}

fn eval_dxvk_d3d8(report: &AutomaticReport, finding: &mut Finding) -> Option<Action> {
    if !is_windows(report)
        || proton_enabled(report, PKey::UseWined3d)
        || proton_enabled(report, PKey::UseWined3d11)
        || matches!(
            crate::collection::renderer::wined3d(report),
            crate::collection::renderer::Wined3d::Requested(_)
        )
    {
        return None;
    }
    let location = edit_location(report)?;
    let d3d8_imported = report.binaries.iter().any(|b| {
        b.area == Area::Game
            && b.result.issue.is_none()
            && b.result
                .evidence
                .as_ref()
                .is_some_and(|e| e.imported_libraries.contains(&Library::D3d8))
    });
    let enabled = proton_enabled(report, PKey::DxvkD3d8);
    let supported = runner_supports(report, "PROTON_DXVK_D3D8");

    if d3d8_imported && supported == Some(true) {
        finding.basis.push(
            "Static PE inspection found d3d8.dll imports in this game and the selected Proton script supports PROTON_DXVK_D3D8."
                .into(),
        );
        if enabled {
            return Some(action(
                Operation::Keep,
                "PROTON_DXVK_D3D8",
                None,
                "Keep PROTON_DXVK_D3D8=1 to translate Direct3D 8 calls through DXVK.",
                &[],
                None,
            ));
        }
        return Some(set_env_action(
            report,
            "PROTON_DXVK_D3D8",
            1,
            location,
            &[
                "Translates Direct3D 8 through DXVK (Vulkan) instead of WineD3D OpenGL.",
                "Some older Direct3D 8 titles rely on WineD3D quirks; revert using the undo step if rendering issues appear.",
            ],
        ));
    }

    if enabled && !d3d8_imported && game_binary_scan_complete(report) {
        finding.basis.push(
            "PROTON_DXVK_D3D8 is enabled, but completed game binary inspection found no d3d8.dll imports."
                .into(),
        );
        return Some(remove_env_action(
            "PROTON_DXVK_D3D8",
            location,
            "This game does not appear to import Direct3D 8 directly.",
            &["Keep it only if a launcher or plugin loads d3d8.dll dynamically."],
        ));
    }
    None
}

fn eval_nvapi_policy(report: &AutomaticReport, finding: &mut Finding) -> Option<Action> {
    if !is_windows(report) {
        return None;
    }
    let location = edit_location(report)?;
    let has_nvidia = has_vendor(report, GpuVendor::Nvidia);
    let nvapi_needed = has_game_role(report, "dlss_component")
        || has_game_role(report, "streamline_component")
        || has_game_role(report, "nvapi_component")
        || report.binaries.iter().any(|b| {
            b.area == Area::Game
                && b.result.issue.is_none()
                && b.result.evidence.as_ref().is_some_and(|e| {
                    e.imported_libraries.contains(&Library::Nvapi)
                        || e.imported_libraries.contains(&Library::Nvngx)
                        || e.imported_libraries.contains(&Library::Streamline)
                })
        });

    if has_nvidia && nvapi_needed && proton_enabled(report, PKey::DisableNvapi) {
        finding.basis.push(
            "PROTON_DISABLE_NVAPI is enabled on an NVIDIA host for a game with DLSS, Streamline, or NVAPI support."
                .into(),
        );
        return Some(remove_env_action(
            "PROTON_DISABLE_NVAPI",
            location,
            "PROTON_DISABLE_NVAPI disables NVIDIA DLSS, Reflex, and NVAPI features for this game.",
            &[
                "Keep PROTON_DISABLE_NVAPI only if you intentionally disable NVAPI as a stability workaround.",
            ],
        ));
    }

    if proton_enabled(report, PKey::HideNvidia)
        && (proton_enabled(report, PKey::DlssUpgrade) || proton_enabled(report, PKey::ForceNvapi))
    {
        finding.basis.push(
            "PROTON_HIDE_NVIDIA_GPU is combined with PROTON_DLSS_UPGRADE or PROTON_FORCE_NVAPI."
                .into(),
        );
        return Some(remove_env_action(
            "PROTON_HIDE_NVIDIA_GPU",
            location,
            "PROTON_HIDE_NVIDIA_GPU hides NVIDIA hardware while DLSS upgrade or forced NVAPI requires NVIDIA GPU visibility.",
            &[
                "Remove PROTON_HIDE_NVIDIA_GPU to expose NVIDIA features, or remove the DLSS and NVAPI flags instead.",
            ],
        ));
    }

    if proton_enabled(report, PKey::NvidiaLibs) {
        if !has_nvidia && !report.system.gpus.is_empty() {
            finding.basis.push(
                "PROTON_NVIDIA_LIBS is enabled, but no NVIDIA GPU was detected in the host inventory."
                    .into(),
            );
            return Some(remove_env_action(
                "PROTON_NVIDIA_LIBS",
                location,
                "PROTON_NVIDIA_LIBS supplies NVIDIA PhysX and CUDA compatibility libraries that do not apply on non-NVIDIA hosts.",
                &["Keep this variable only if you switch to an NVIDIA GPU."],
            ));
        }
        if proton_enabled(report, PKey::UseWow64) {
            finding.basis.push(
                "PROTON_NVIDIA_LIBS is combined with PROTON_USE_WOW64=1, which is incompatible in Proton-CachyOS."
                    .into(),
            );
            return Some(remove_env_action(
                "PROTON_NVIDIA_LIBS",
                location,
                "PROTON_NVIDIA_LIBS is incompatible with PROTON_USE_WOW64=1.",
                &[
                    "Keep PROTON_NVIDIA_LIBS only if you disable PROTON_USE_WOW64 and need PhysX or CUDA compatibility libraries.",
                ],
            ));
        }
    }

    None
}

fn eval_optiscaler_anticheat(report: &AutomaticReport, finding: &mut Finding) -> Option<Action> {
    if !is_windows(report)
        || report.anti_cheat_hints.is_empty()
        || !proton_enabled(report, PKey::UseOptiscaler)
    {
        return None;
    }
    let location = edit_location(report)?;
    let ac = anti_cheat_label(&report.anti_cheat_hints);
    finding.basis.push(format!(
        "PROTON_USE_OPTISCALER is enabled, and {ac} files were detected in the game installation."
    ));
    Some(remove_env_action(
        "PROTON_USE_OPTISCALER",
        location,
        "OptiScaler injects modified upscaler DLLs that can trigger anti-cheat integrity failures or kicks.",
        &[
            "Keep PROTON_USE_OPTISCALER only if you confirmed this title runs offline without active anti-cheat enforcement.",
        ],
    ))
}

fn eval_sdl_alias(report: &AutomaticReport, finding: &mut Finding) -> Option<Action> {
    if !is_windows(report)
        || !proton_enabled(report, PKey::PreferSdl)
        || proton_setting(report, PKey::UseSdl).is_none()
    {
        return None;
    }
    let location = edit_location(report)?;
    finding.basis.push(
        "Both PROTON_USE_SDL and PROTON_PREFER_SDL are configured; PROTON_USE_SDL takes precedence in Proton."
            .into(),
    );
    Some(remove_env_action(
        "PROTON_PREFER_SDL",
        location,
        "PROTON_PREFER_SDL is shadowed by PROTON_USE_SDL.",
        &["Keep PROTON_PREFER_SDL only if an external wrapper reads that name independently."],
    ))
}

fn eval_shader_cache_size(report: &AutomaticReport, finding: &mut Finding) -> Option<Action> {
    let _host_caps = report.system.host_capabilities.as_ref()?;
    let location = edit_location(report)?;
    let has_nvidia = has_vendor(report, GpuVendor::Nvidia);
    let has_mesa_gpu = has_vendor(report, GpuVendor::Amd) || has_vendor(report, GpuVendor::Intel);

    if !has_nvidia
        && !report.system.gpus.is_empty()
        && graphics_setting(report, GKey::NvidiaCacheSize).is_some()
    {
        finding.basis.push(
            "__GL_SHADER_DISK_CACHE_SIZE is set, but no NVIDIA GPU was detected on this host."
                .into(),
        );
        return Some(remove_env_action(
            "__GL_SHADER_DISK_CACHE_SIZE",
            location,
            "This shader-cache size variable applies only to the NVIDIA proprietary driver.",
            &["Keep it only if you switch to an NVIDIA GPU."],
        ));
    }

    if let Some(setting) = graphics_setting(report, GKey::MesaCacheMaxSize) {
        if only_vendor(report, GpuVendor::Nvidia) {
            finding.basis.push(
                "MESA_SHADER_CACHE_MAX_SIZE is configured, but every detected GPU on this host is NVIDIA."
                    .into(),
            );
            return Some(remove_env_action(
                "MESA_SHADER_CACHE_MAX_SIZE",
                location,
                "This Mesa shader-cache variable has no effect on an NVIDIA-only host.",
                &["Keep it only if you also run this game on an AMD or Intel GPU."],
            ));
        }
        if has_mesa_gpu && setting.resolved {
            let val = setting.value.as_deref().unwrap_or("configured");
            finding.basis.push(format!(
                "Mesa GPU detected and MESA_SHADER_CACHE_MAX_SIZE={val} is configured."
            ));
            return Some(action(
                Operation::Keep,
                "MESA_SHADER_CACHE_MAX_SIZE",
                None,
                &format!("Keep MESA_SHADER_CACHE_MAX_SIZE={val} for expanded Mesa shader caching."),
                &[],
                None,
            ));
        }
        return None;
    }

    if has_mesa_gpu && !only_vendor(report, GpuVendor::Nvidia) {
        finding.basis.push(
            "An AMD or Intel Mesa GPU was detected and MESA_SHADER_CACHE_MAX_SIZE is unset.".into(),
        );
        let instruction = if report.integration.launcher == Launcher::Steam {
            format!(
                "Add MESA_SHADER_CACHE_MAX_SIZE=12G before %command% in {location} (or add MESA_SHADER_CACHE_MAX_SIZE=12G under [Env] in your per-game GOverlay profile). Preserve existing wrappers and options."
            )
        } else {
            format!("Add MESA_SHADER_CACHE_MAX_SIZE=12G in {location}. Preserve all other options.")
        };
        let rollback =
            format!("Remove MESA_SHADER_CACHE_MAX_SIZE=12G from {location} to undo this change.");
        return Some(action(
            Operation::Set,
            "MESA_SHADER_CACHE_MAX_SIZE",
            Some(Value::Tokens(vec!["12G".into()])),
            &instruction,
            &[
                "Skip this edit if MESA_SHADER_CACHE_MAX_SIZE is already set globally in environment.d.",
                "Allows Mesa's shader cache to grow up to 12 GiB to avoid shader eviction stutter; revert if disk space is limited.",
            ],
            Some(&rollback),
        ));
    }

    None
}

fn eval_leftover_debug_flags(report: &AutomaticReport, finding: &mut Finding) -> Option<Action> {
    let location = edit_location(report)?;
    let mut found: Vec<(&'static str, String)> = Vec::new();
    if !only_vendor(report, GpuVendor::Nvidia)
        && let Some(setting) = graphics_setting(report, GKey::RadvDebug)
        && setting.resolved
        && let Some(val) = setting.value.as_deref().filter(|v| !v.is_empty())
    {
        finding.basis.push(format!(
            "RADV_DEBUG={val} is active in saved launch configuration."
        ));
        found.push(("RADV_DEBUG", val.to_owned()));
    }
    if is_windows(report)
        && let Some(setting) = graphics_setting(report, GKey::DxvkHud)
        && setting.resolved
        && let Some(val) = setting
            .value
            .as_deref()
            .filter(|v| !v.is_empty() && *v != "0")
    {
        let mangohud_active = report.launch_chain.wrappers.contains(&Wrapper::Mangohud)
            || report
                .launch_chain
                .gamescope
                .iter()
                .any(|g| g.mangoapp_requested);
        if mangohud_active {
            finding.basis.push(format!(
                "DXVK_HUD={val} is active alongside MangoHud or Gamescope mangoapp, producing overlapping overlays."
            ));
        } else {
            finding.basis.push(format!(
                "DXVK_HUD={val} is active in saved launch configuration."
            ));
        }
        found.push(("DXVK_HUD", val.to_owned()));
    }
    if found.is_empty() {
        return None;
    }
    let names: Vec<String> = found.iter().map(|(k, _)| (*k).to_owned()).collect();
    let pairs: Vec<String> = found.iter().map(|(k, v)| format!("{k}={v}")).collect();
    let names_list = names.join(", ");
    let pairs_list = pairs.join(", ");
    let target = if names.len() == 1 {
        names[0].clone()
    } else {
        "graphics.leftover_debug_flags".into()
    };
    let instruction = format!(
        "Leftover diagnostic graphics flags ({pairs_list}) can reduce performance or clutter the screen during normal play. Remove {names_list} from {location}. Preserve all other options."
    );
    let rollback = format!("Restore {pairs_list} in {location} to undo this change.");
    let value = if names.len() == 1 {
        None
    } else {
        Some(Value::Tokens(names))
    };
    Some(action(
        Operation::RemoveDeclaration,
        &target,
        value,
        &instruction,
        &[
            "Keep RADV_DEBUG only if this specific game requires a Mesa RADV driver workaround or you are actively debugging.",
            "Keep DXVK_HUD only if you intentionally prefer DXVK's diagnostic HUD over MangoHud or no overlay.",
        ],
        Some(&rollback),
    ))
}

fn eval_amd_vulkan_icd(report: &AutomaticReport, finding: &mut Finding) -> Option<Action> {
    let location = edit_location(report)?;
    let setting = graphics_setting(report, GKey::AmdVulkanIcd)?;
    if !setting.resolved || setting.value.as_deref() != Some("AMDVLK") {
        return None;
    }
    let has_radv = report
        .system
        .vulkan_devices
        .iter()
        .any(|d| d.vendor == GpuVendor::Amd && d.driver_id == VulkanDriverId::MesaRadv);
    if !has_radv {
        return None;
    }
    finding.basis.push(
        "AMD_VULKAN_ICD=AMDVLK is configured while Mesa RADV is available for this AMD GPU.".into(),
    );
    let instruction = if report.integration.launcher == Launcher::Steam {
        format!(
            "Switch AMD_VULKAN_ICD=RADV (or remove AMD_VULKAN_ICD=AMDVLK) before %command% in {location} so games use Mesa RADV for DXVK and VKD3D-Proton compatibility."
        )
    } else {
        format!(
            "Switch AMD_VULKAN_ICD=RADV (or remove AMD_VULKAN_ICD=AMDVLK) in {location} so games use Mesa RADV."
        )
    };
    let rollback = format!("Restore AMD_VULKAN_ICD=AMDVLK in {location} to undo this change.");
    Some(action(
        Operation::Set,
        "AMD_VULKAN_ICD",
        Some(Value::Tokens(vec!["RADV".into()])),
        &instruction,
        &[
            "Keep AMDVLK only if you specifically tested this title and require AMDVLK over Mesa RADV.",
        ],
        Some(&rollback),
    ))
}
