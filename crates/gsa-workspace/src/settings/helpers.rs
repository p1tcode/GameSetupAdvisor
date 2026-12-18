use super::types::*;
use super::*;

pub(super) fn review_order(row: &SettingView) -> u8 {
    match row.priority {
        FindingPriority::High => 0,
        FindingPriority::Medium => 1,
        FindingPriority::Low => 2,
        FindingPriority::None => match row.state {
            FindingState::Keep => 3,
            FindingState::Unknown
            | FindingState::ImportFailed
            | FindingState::Withheld
            | FindingState::Conflict
            | FindingState::LaunchUnresolved => 4,
            FindingState::Draft => 5,
            _ => 6,
        },
    }
}

pub(super) fn priority(state: FindingState, action: Option<&advice::Action>) -> FindingPriority {
    match state {
        FindingState::Change | FindingState::Conditional => {
            match action.map(|action| action.operation) {
                Some(advice::Operation::Keep) => FindingPriority::None,
                Some(advice::Operation::RemoveDeclaration) => FindingPriority::Low,
                _ => FindingPriority::Medium,
            }
        }
        _ => FindingPriority::None,
    }
}

pub(super) fn change_summary(
    report: &AutomaticReport,
    action: &advice::Action,
    rule_id: &str,
    basis: &[String],
    display_text: &impl Fn(&str) -> String,
) -> SuggestedChange {
    use advice::Operation;
    let (headline, reason) = if let Some(edit) =
        advice::steam_wrappers::Edit::from_capture(report, rule_id)
    {
        edit.summary()
    } else if rule_id == "proton.renderer_default"
        && report.integration.launcher == gsa_collect::collection::Launcher::Lutris
    {
        (
            "Remove the WineD3D override if you want DXVK",
            "Enable DXVK is on in Lutris. This game also requests OpenGL with PROTON_USE_WINED3D=1. Keep it if the game needs that workaround.",
        )
    } else if let Some(check) = advice::defaults::Check::from_rule(rule_id) {
        check.summary(action.operation == Operation::Keep)
    } else if let Some(pair) = advice::proactive::rule_summary_with_basis(
        rule_id,
        action.operation,
        action.target.as_str(),
        basis,
    ) {
        pair
    } else if rule_id == "graphics.vkd3d_descriptor_heap" {
        match action.operation {
            Operation::Keep => (
                "Keep VKD3D descriptor heap setting",
                "Your current VKD3D_CONFIG setting already matches the supported descriptor-heap policy for this game, runner and GPU driver.",
            ),
            Operation::Set
                if matches!(
                    &action.value,
                    Some(advice::Value::Tokens(tokens))
                        if tokens.iter().any(|t| t == "no_descriptor_heap")
                ) =>
            {
                (
                    "Disable VKD3D descriptor heap after DirectX 12 crashes",
                    "Sets VKD3D_CONFIG=no_descriptor_heap to fall back to VKD3D-Proton's standard descriptor path after d3d12core crash dumps were observed in this prefix.",
                )
            }
            Operation::Set
                if matches!(
                    &action.value,
                    Some(advice::Value::Tokens(tokens))
                        if tokens.iter().any(|t| t == "descriptor_heap")
                ) =>
            {
                (
                    "Enable VKD3D descriptor heap for DirectX 12",
                    "Uses VK_EXT_descriptor_heap for DirectX 12 resource binding when your game, GPU driver, and VKD3D-Proton build all support it and no d3d12core crashes were detected.",
                )
            }
            _ => (
                "Remove VKD3D descriptor_heap override",
                "Removes descriptor_heap because recent d3d12core crashes were observed, it is unsupported by this driver or runner, unused by a non-D3D12 game, already applied by Proton, conflicting, or excluded by an exception.",
            ),
        }
    } else {
        match (action.operation, action.target.as_str()) {
            (Operation::Set, "FrameGeneration") => (
                "Turn off stock DLSS Frame Generation on this GPU",
                "The saved game mode requests NVIDIA frame generation. The identified GPU falls outside the game's supported hardware for that mode.",
            ),
            (Operation::Set, "AllowDLSSGSwapchain")
                if rule_id == "bodycam.dlss_frame_generation" =>
            {
                (
                    "Turn off DLSS Frame Generation in Bodycam to avoid Proton crashes",
                    "Bodycam's Streamline DLSS Frame Generation (AllowDLSSGSwapchain=1) triggers d3d12core and UE5 RHIThread access-violation crashes under Proton/VKD3D-Proton. Regular DLSS/DLAA stays usable.",
                )
            }
            (Operation::Set, "DLSS_MultiFrameGeneration") => (
                "Use 2× DLSS Frame Generation on this GPU",
                "This GeForce RTX 40-series GPU supports single-frame generation. The saved multiplier requests multi-frame generation.",
            ),
            (Operation::RemoveDeclaration, "VK_LOADER_DRIVERS_DISABLE") => (
                "Remove the all-driver exclusion if it was unintended",
                "A * disable filter excludes every discovered Vulkan driver unless a select filter provides exceptions.",
            ),
            (Operation::RemoveDeclaration, "DRI_PRIME" | "MESA_VK_DEVICE_SELECT") => (
                "Remove the GPU selector only if it is obsolete",
                "The saved PCI device ID does not match the completed hardware inventory. Preserve a deliberate external-GPU setup; this does not establish a rendering failure.",
            ),
            (Operation::RemoveDeclaration, "gamemoderun")
                if rule_id == "cpu.gamemode_power_profile" =>
            {
                (
                    "Remove gamemoderun if game-performance should manage power",
                    "GameMode requests performance while the reviewed Intel power-profile driver uses powersave with EPP. Choose the intended power manager; preserve GameMode when its other features are needed.",
                )
            }
            (Operation::RemoveDeclaration, "gamemoderun") if rule_id == "cpu.gamemode_falcond" => (
                "Remove gamemoderun if falcond should manage this game",
                "Upstream discourages combining these controllers. Keep the intended matching falcond profile, and preserve GameMode if its other features are required.",
            ),
            (Operation::RemoveDeclaration, "gamemoderun") => (
                "Remove gamemoderun if ananicy should manage this game",
                "Saved GameMode and ananicy rules request different CPU priorities. Remove gamemoderun only if ananicy should manage this game and GameMode's other changes are unnecessary.",
            ),
            (Operation::RemoveDeclaration, "cs2.per_game_proton_declarations") => (
                "Remove unused Proton options",
                "These Windows/Proton options do not apply to native Linux games. Check wrapper use first.",
            ),
            (Operation::RemoveDeclaration, "PROTON_ENABLE_NVAPI") => (
                "Remove the legacy NVAPI option",
                "This runner does not read it. Check wrapper use first.",
            ),
            (Operation::Keep, "VKD3D_SHADER_CACHE_PATH") => (
                "Keep shader caching available",
                "When this game uses VKD3D-Proton, its default cache lets it reuse compiled shaders on later launches. Leave the cache path unset.",
            ),
            (Operation::Keep, _) => ("Keep this setting", "The assessed value can stay as it is."),
            (Operation::Set, "cs2.r_low_latency") => (
                "Use Low Latency = Enabled (1)",
                "The baseline mode balances responsiveness and power use. Boost prioritizes lowest latency.",
            ),
            (Operation::Set, "MESA_SHADER_CACHE_DISABLE") => (
                "Allow Mesa's disk shader cache",
                "For a game using Mesa, allow the disk cache if disabling it was unintended. Keep deliberate debugging, storage policies and workarounds.",
            ),
            (Operation::Set, "LIBGL_ALWAYS_SOFTWARE") => (
                "Stop forcing Mesa OpenGL software rendering",
                "For a game using Mesa OpenGL, stop requesting software rendering if hardware rendering is intended. Keep deliberate remote-use or driver workarounds.",
            ),
            (Operation::Set, "PROTON_VKD3D_LOWLATENCY") => (
                "Turn off alternate D3D12 pacing to keep frame generation",
                "Frame generation is on in Space Marine 2. The installed alternate pacing component does not support it.",
            ),
            (Operation::Set, "PROTON_USE_WINED3D") => (
                "Set PROTON_USE_WINED3D=0 if the low-latency D3D12 path is intended",
                "The reviewed runner's WineD3D branch skips VKD3D selection. Keep a deliberate WineD3D workaround; changing this request does not establish low-latency compatibility or gains.",
            ),
            (Operation::RemoveDeclaration, _) => (
                "Remove the listed option",
                "Check its use before removing it.",
            ),
            (Operation::Trial, _) => (
                "Older trial proposal",
                "Reassess for current configuration guidance.",
            ),
            (Operation::Set, _) => (
                "Use the suggested value",
                "Check the conditions before changing this setting.",
            ),
        }
    };
    // Never turn an arbitrary captured target or token into visible UI text.
    let targets = if action.operation == Operation::RemoveDeclaration
        && let Some(advice::Value::Tokens(tokens)) = &action.value
    {
        tokens
            .iter()
            .filter(|s| {
                advice::is_key(s)
                    || collection::graphics_config::Key::from_name(s).is_some()
                    || collection::proton_config::Key::from_name(s).is_some()
            })
            .cloned()
            .collect()
    } else if matches!(
        action.target.as_str(),
        "steam.wrapper_position" | "gamescope.overlay"
    ) {
        vec![advice::steam_wrappers::LOCATION.into()]
    } else if action.target == "launcher.gamemode" {
        vec![
            advice::proactive::gamemode_toggle_location(report.integration.launcher)
                .unwrap_or("Launcher GameMode toggle")
                .into(),
        ]
    } else if action.target == "game-performance" {
        match report.integration.launcher {
            collection::Launcher::Lutris => {
                vec!["Lutris → Configure this game → System options → Command prefix → game-performance".into()]
            }
            collection::Launcher::Heroic => {
                vec!["Heroic → Game settings → Advanced → Wrapper → game-performance".into()]
            }
            collection::Launcher::Faugus => {
                vec!["Faugus → Edit game → Launch arguments → game-performance".into()]
            }
            collection::Launcher::Bottles => {
                vec!["Bottles → Bottle Preferences → Performance".into()]
            }
            _ if report
                .launch
                .chain
                .wrappers
                .contains(&collection::Wrapper::Goverlay) =>
            {
                vec!["GOverlay → Tweaks → Performance → game-performance".into()]
            }
            _ => vec!["Steam → Properties → Launch Options → game-performance".into()],
        }
    } else if action.target == "gamemoderun" {
        match report.integration.launcher {
            collection::Launcher::Lutris => {
                vec![
                    "Lutris → Configure this game → System options → Command prefix → gamemoderun"
                        .into(),
                ]
            }
            collection::Launcher::Heroic => {
                vec!["Heroic → Game settings → Advanced → Wrapper → gamemoderun".into()]
            }
            collection::Launcher::Faugus => {
                vec!["Faugus → Edit game → Launch arguments → gamemoderun".into()]
            }
            _ => {
                let mut targets = vec!["Steam → Properties → Launch Options → gamemoderun".into()];
                if collection::controllers::gamemode::per_game_switch_on(report) {
                    targets.insert(
                        0,
                        "GOverlay → Per-game profile → GameMode off (gamemode=0)".into(),
                    );
                }
                targets
            }
        }
    } else if matches!(
        action.target.as_str(),
        "FrameGeneration" | "DLSS_MultiFrameGeneration"
    ) {
        vec!["Cyberpunk 2077 → Settings → Graphics → Frame Generation".into()]
    } else if action.target == "cs2.r_low_latency" {
        vec!["Advanced Video → Low Latency".into()]
    } else if action.target == "goverlay.GOVERLAY_OPTISCALER" {
        vec!["GOverlay → OptiScaler (GOVERLAY_OPTISCALER=0)".into()]
    } else if action.target == "gamescope.upscaler_filter" {
        vec!["Gamescope → Upscaler filter (-F) or in-game VSync".into()]
    } else if action.target == "gamescope.resolution_scaling" {
        vec!["Gamescope → Game resolution (-w/-h) & Upscaler filter (-F)".into()]
    } else if matches!(
        action.target.as_str(),
        "PROTON_USE_WINED3D"
            | "PROTON_VKD3D_LOWLATENCY"
            | "DXVK_CONFIG"
            | "vm.max_map_count"
            | "kernel.split_lock_mitigate"
            | "RLIMIT_NOFILE"
    ) || advice::is_key(&action.target)
        || action.target == "PROTON_LOG"
        || collection::graphics_config::Key::from_name(&action.target).is_some()
        || collection::proton_config::Key::from_name(&action.target).is_some()
    {
        vec![action.target.clone()]
    } else {
        vec![]
    };
    SuggestedChange {
        set_value: action
            .value
            .as_ref()
            .filter(|_| action.operation == Operation::Set)
            .and_then(super::cards::advice_literal),
        headline: if action.operation == Operation::Set
            && collection::graphics_config::Key::from_name(&action.target).is_some()
            && let Some(advice::Value::Boolean(value)) = action.value
        {
            format!("Set {}={value}", action.target)
        } else {
            headline.into()
        },
        reason: reason.into(),
        targets,
        steps: Some(ManualSteps {
            instruction: display_text(&action.instruction),
            conditions: action
                .conditions
                .iter()
                .map(|value| display_text(value))
                .collect(),
            undo: action.rollback.as_deref().map(display_text),
        }),
    }
}

pub(super) fn suggested_value(action: &advice::Action) -> String {
    match (&action.operation, action.target.as_str(), &action.value) {
        (advice::Operation::Set, "game-performance", Some(advice::Value::Boolean(true))) => {
            "game-performance %command%".into()
        }
        (advice::Operation::Set, "gamemoderun", Some(advice::Value::Boolean(true))) => {
            "gamemoderun %command%".into()
        }
        (advice::Operation::Set, "launcher.gamemode", Some(advice::Value::Boolean(true))) => {
            "Enable GameMode".into()
        }
        (advice::Operation::RemoveDeclaration, "launcher.gamemode", _) => "Disable GameMode".into(),
        (advice::Operation::Set, "FrameGeneration", Some(advice::Value::Boolean(false))) => {
            "Off".into()
        }
        (advice::Operation::Set, "DLSS_MultiFrameGeneration", Some(advice::Value::Integer(2))) => {
            "2×".into()
        }
        (advice::Operation::RemoveDeclaration, _, Some(advice::Value::Tokens(tokens))) => {
            if tokens.len() == 1 {
                "Remove declaration".into()
            } else {
                format!("Remove {} declarations", tokens.len())
            }
        }
        (advice::Operation::RemoveDeclaration, _, _) => "Remove declaration".into(),
        (_, "vm.max_map_count", _) => "vm.max_map_count = 2147483642".into(),
        (_, "kernel.split_lock_mitigate", _) => "kernel.split_lock_mitigate = 0".into(),
        (_, "RLIMIT_NOFILE", _) => "RLIMIT_NOFILE hard ≥ 524288".into(),
        (_, "system.filesystem", _) => "Linux filesystem (ext4 / btrfs / xfs)".into(),
        (_, "cpu.sched_ext", _) => "Use sched_ext without extra priority wrappers".into(),
        (_, "lutris.umu_launcher", _) => "Install umu-launcher".into(),
        (_, "umu.runtime", _) => "Initialize umu steamrt3 runtime".into(),
        (_, "prefix.arch", _) => "Use a 64-bit Wine prefix".into(),
        (_, "prefix.user_reg", _) => "Remove leftover DLL overrides".into(),
        (_, "gpu.rebar", _) => "Enable Resizable BAR in BIOS/UEFI".into(),
        (_, "gpu.pcie_link_width", _) => "Check primary x16 PCIe slot".into(),
        (_, "nvidia_drm.modeset", _) => "nvidia_drm.modeset=1".into(),
        (_, "nvidia.preserve_vram", _) => "NVreg_PreserveVideoMemoryAllocations=1".into(),
        (_, "nvidia.open_kernel_module", _) => "Consider nvidia-open".into(),
        (_, "amdgpu.power_dpm_force_performance_level", _) => "Reset DPM level to auto".into(),
        (_, "display.vrr_capable", _) => "Check monitor VRR / Adaptive Sync".into(),
        (_, "cpu.scaling_governor", _) => "schedutil or performance".into(),
        (_, "cpu.scaling_driver", _) => "amd_pstate=active (amd-pstate-epp)".into(),
        (_, "amd_x3d_mode", _) => "amd_x3d_mode = cache".into(),
        (_, "WINE_CPU_TOPOLOGY", _) => "Pin P-core / V-Cache CPU IDs".into(),
        (_, "flatpak.device_all", _) => "Grant --device=all".into(),
        (_, "flatpak.filesystems", _) => "Grant required filesystem access".into(),
        (_, "flatpak.wayland_socket", _) => "Grant --socket=wayland".into(),
        (_, "system.disk_space", _) => "Free disk space (>= 5 GiB)".into(),
        (_, "system.memory_swap", _) => "Enable ZRAM or swap".into(),
        (_, "vm.swappiness", _) => "Lower vm.swappiness (10-20) or use ZRAM".into(),
        (_, "system.display", _) => "Connect display or virtual output".into(),
        (_, "pacing.fps_cap", _) => "Keep one active FPS limiter".into(),
        (
            advice::Operation::Set,
            "heroic.eacRuntime"
            | "heroic.battlEyeRuntime"
            | "lutris.wine.eac"
            | "lutris.wine.battleye"
            | "heroic.autoInstallDxvk"
            | "heroic.autoInstallVkd3d"
            | "heroic.autoInstallNvapi"
            | "bottles.dxvk"
            | "bottles.vkd3d"
            | "bottles.nvapi"
            | "lutris.wine.dxvk"
            | "lutris.wine.vkd3d"
            | "lutris.wine.nvapi",
            Some(advice::Value::Boolean(true)),
        ) => "Enable (true)".into(),
        (_, "gamescope.upscaler_filter", _) => {
            "Disable in-game VSync or set Upscaler filter to Off".into()
        }
        (_, "gamescope.resolution_scaling", _) => {
            "Match Gamescope game resolution to output & upscale in-game".into()
        }
        (_, "DXVK_CONFIG", Some(value)) => {
            super::super::cards::advice_literal(value).unwrap_or_else(|| advice_value(value))
        }
        (_, "cs2.r_low_latency", Some(advice::Value::Integer(mode))) => declaration_value(
            "cs2.saved.setting.r_low_latency",
            &SettingValue::Integer(*mode),
        ),
        _ => action
            .value
            .as_ref()
            .map_or_else(|| "See details".into(), advice_value),
    }
}

pub(super) fn advice_value(value: &advice::Value) -> String {
    match value {
        advice::Value::Boolean(value) => value.to_string(),
        advice::Value::Integer(n) => n.to_string(),
        advice::Value::Tokens(tokens)
            if tokens.is_empty()
                || super::super::cards::advice_literal(value).is_some()
                || tokens.iter().all(|s| {
                    collection::graphics_config::is_vkd3d_token(s)
                        || advice::is_key(s)
                        || collection::proton_config::Key::from_name(s).is_some()
                        || matches!(s.as_str(), "12G" | "RADV" | "12884901888")
                        || collection::graphics_config::literal(
                            collection::graphics_config::Key::RadvPerftest,
                            s,
                        )
                        .is_some()
                }) =>
        {
            if tokens.is_empty() {
                "No tokens".into()
            } else {
                tokens.join(", ")
            }
        }
        _ => "Unknown".into(),
    }
}

// Same conservative boundary as installation titles, with a larger prose budget.
// Unsupported text remains explicit; markup and captured paths are never rendered.
pub(crate) fn public_text(value: &str) -> String {
    if value.len() > 1024
        || value
            .chars()
            .any(|c| c.is_control() || "/\\@$<>".contains(c))
    {
        "This detail is unavailable.".into()
    } else {
        value.into()
    }
}

pub(crate) fn safe_relative_label(value: &str) -> String {
    collection::mod_hygiene::safe_relative_label(value)
        .unwrap_or("This detail is unavailable.")
        .to_owned()
}

pub(super) fn multi_target_current(
    report: &AutomaticReport,
    graphics: &[collection::graphics_config::Setting],
    keys: &[String],
) -> Option<String> {
    let mut parts = Vec::new();
    for key in keys {
        let formatted = if let Some(pkey) = collection::proton_config::Key::from_name(key) {
            let active = report.configuration.proton.iter().rev().find(|d| {
                d.key == pkey
                    && !matches!(
                        d.selection,
                        collection::pacing::Selection::Disabled
                            | collection::pacing::Selection::Bypassed
                    )
            });
            if let Some(decl) = active {
                decl.value
                    .as_deref()
                    .and_then(|v| collection::proton_config::literal_for(decl.key, v))
                    .map(|v| {
                        if v.is_empty() {
                            key.clone()
                        } else {
                            format!("{key}={v}")
                        }
                    })
                    .unwrap_or_else(|| format!("{key} (unrecognized)"))
            } else if let Some(v) = report
                .assessment
                .advice_context
                .as_ref()
                .and_then(|c| c.environment.get(key))
                .and_then(|d| super::cards::advice_literal(&d.value))
            {
                format!("{key}={v}")
            } else {
                key.clone()
            }
        } else if let Some(gkey) = collection::graphics_config::Key::from_name(key) {
            if let Some(setting) = graphics.iter().find(|s| s.key == gkey && !s.disabled) {
                match setting.value.as_deref() {
                    Some(v) if v.starts_with("<private") => format!("{key} (private path)"),
                    Some("") => key.clone(),
                    Some(v) => format!("{key}={v}"),
                    None => format!("{key} (unsupported)"),
                }
            } else if let Some(v) = report
                .assessment
                .advice_context
                .as_ref()
                .and_then(|c| c.environment.get(key))
                .and_then(|d| super::cards::advice_literal(&d.value))
            {
                format!("{key}={v}")
            } else {
                key.clone()
            }
        } else if advice::is_key(key) {
            if let Some(v) = report
                .assessment
                .advice_context
                .as_ref()
                .and_then(|c| c.environment.get(key))
                .and_then(|d| super::cards::advice_literal(&d.value))
            {
                format!("{key}={v}")
            } else if let Some(v) = report
                .configuration
                .tools
                .get(&format!("goverlay.fgmod.export.{key}"))
                .and_then(super::cards::scalar)
            {
                format!("{key}={v}")
            } else {
                key.clone()
            }
        } else {
            continue;
        };
        parts.push(public_text(&formatted));
    }
    (!parts.is_empty()).then(|| parts.join(", "))
}
