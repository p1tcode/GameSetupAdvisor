use super::helpers::{
    advice_value, change_summary, multi_target_current, priority, public_text, safe_relative_label,
    suggested_value,
};
use super::types::*;
use super::*;

pub(super) fn project(
    report: &AutomaticReport,
    installation: &InstallationView,
    token: AttemptToken,
    rows: &mut Vec<SettingView>,
) {
    let graphics = collection::graphics_config::settings(report);
    if let Some(advice) = &report.assessment.advice {
        let (preview, sources, public_prose) =
            advice::projection_metadata(report, finalizable(report));
        let display_text = |value: &str| {
            if public_prose.contains(value) {
                value.to_owned()
            } else {
                public_text(value)
            }
        };
        for (index, finding) in advice.findings.iter().enumerate() {
            let wrapper_edit = advice::steam_wrappers::Edit::from_capture(report, &finding.rule_id);
            let default_check = advice::defaults::Check::from_rule(&finding.rule_id);
            let saved_option = default_check.and_then(|check| {
                report
                    .configuration
                    .proton
                    .iter()
                    .find(|d| d.key == check.key())
            });
            let (area, title, target) = match finding.rule_id.as_str() {
                advice::steam_wrappers::PLACEMENT => (
                    SetupArea::Launcher,
                    "Steam wrapper placement",
                    "steam.wrapper_position",
                ),
                advice::steam_wrappers::OVERLAY => (
                    SetupArea::Launcher,
                    "MangoHud with Gamescope",
                    "gamescope.overlay",
                ),
                "cyberpunk.frame_generation_gpu" => (
                    SetupArea::Game,
                    "Cyberpunk 2077 · Frame generation",
                    finding
                        .action
                        .as_ref()
                        .map_or("FrameGeneration", |a| a.target.as_str()),
                ),
                "bodycam.dlss_frame_generation" => (
                    SetupArea::Game,
                    "Bodycam · DLSS Frame Generation",
                    "AllowDLSSGSwapchain",
                ),
                "graphics.stale_dri_prime" => {
                    (SetupArea::Graphics, "Mesa GPU selection", "DRI_PRIME")
                }
                "graphics.stale_mesa_device" => (
                    SetupArea::Graphics,
                    "Mesa Vulkan GPU selection",
                    "MESA_VK_DEVICE_SELECT",
                ),
                "cpu.gamemode_ananicy_priority" => (
                    SetupArea::System,
                    "GameMode · Priority overlap",
                    "gamemoderun",
                ),
                "cpu.gamemode_power_profile" => (
                    SetupArea::System,
                    "GameMode · Power-policy overlap",
                    "gamemoderun",
                ),
                "cpu.gamemode_falcond" => (
                    SetupArea::System,
                    "GameMode · falcond overlap",
                    "gamemoderun",
                ),
                "cs2.in_game_low_latency" => (
                    SetupArea::Game,
                    "CS2 · Low latency",
                    "cs2.saved.setting.r_low_latency",
                ),
                "cs2.native_proton_declarations" => {
                    (SetupArea::Launcher, "Native game · Proton declarations", "")
                }
                "cachyos.legacy_nvapi_toggle" => (
                    SetupArea::Runner,
                    "Legacy NVAPI toggle",
                    "PROTON_ENABLE_NVAPI",
                ),
                "sm2.upload_heap_trial" => (
                    SetupArea::Graphics,
                    "Space Marine 2 · VKD3D context",
                    "VKD3D_CONFIG",
                ),
                "graphics.mesa_shader_cache" => (
                    SetupArea::Graphics,
                    "Mesa disk shader cache",
                    "MESA_SHADER_CACHE_DISABLE",
                ),
                "graphics.vkd3d_shader_cache" => (
                    SetupArea::Graphics,
                    "VKD3D shader cache",
                    "VKD3D_SHADER_CACHE_PATH",
                ),
                "graphics.vkd3d_descriptor_heap" => {
                    (SetupArea::Graphics, "VKD3D descriptor heap", "VKD3D_CONFIG")
                }
                "graphics.mesa_software_rendering" => (
                    SetupArea::Graphics,
                    "Mesa OpenGL software rendering",
                    "LIBGL_ALWAYS_SOFTWARE",
                ),
                "space_marine_2.frame_generation_pacing" => (
                    SetupArea::Graphics,
                    "Frame generation and D3D12 pacing",
                    "PROTON_VKD3D_LOWLATENCY",
                ),
                "graphics.wined3d_low_latency" => (
                    SetupArea::Graphics,
                    "WineD3D · Low-latency selection",
                    "PROTON_USE_WINED3D",
                ),
                "graphics.vulkan_driver_filter" => (
                    SetupArea::Graphics,
                    "Vulkan driver filter",
                    "VK_LOADER_DRIVERS_DISABLE",
                ),
                other if advice::proactive::is_proactive_rule(other) => {
                    let (title, default_target) = advice::proactive::rule_target_name(other)
                        .unwrap_or((
                            "Proactive rule guidance",
                            finding.action.as_ref().map_or("", |a| a.target.as_str()),
                        ));
                    let area = if other.starts_with("graphics.") || other.starts_with("pacing.") {
                        SetupArea::Graphics
                    } else if other.starts_with("cpu.") {
                        SetupArea::System
                    } else {
                        SetupArea::Runner
                    };
                    let target = finding
                        .action
                        .as_ref()
                        .map(|a| a.target.as_str())
                        .unwrap_or(default_target);
                    (area, title, target)
                }
                _ => default_check.map_or(
                    (SetupArea::Game, "Unmapped advice finding", ""),
                    |check| {
                        (
                            if check == advice::defaults::Check::Renderer {
                                SetupArea::Graphics
                            } else {
                                SetupArea::Runner
                            },
                            check.title(),
                            check.key().name(),
                        )
                    },
                ),
            };
            let graphics_setting = graphics.iter().find(|s| s.key.name() == target);
            let cache_default = finding.rule_id == "graphics.vkd3d_shader_cache"
                && finding
                    .action
                    .as_ref()
                    .is_some_and(|a| a.operation == advice::Operation::Keep);
            let core_key = match finding.rule_id.as_str() {
                "graphics.wined3d_low_latency" => Some(EnvironmentKey::UseWined3d),
                "space_marine_2.frame_generation_pacing" => Some(EnvironmentKey::Vkd3dLowLatency),
                _ => None,
            };
            let core_value = core_key
                .and_then(|k| report.launch.facts.environment.get(&k))
                .and_then(|f| f.value.as_ref());
            let proton_active_decl =
                collection::proton_config::Key::from_name(target).and_then(|pkey| {
                    report.configuration.proton.iter().rev().find(|d| {
                        d.key == pkey
                            && !matches!(
                                d.selection,
                                collection::pacing::Selection::Disabled
                                    | collection::pacing::Selection::Bypassed
                            )
                    })
                });
            let proton_active_value = proton_active_decl
                .and_then(|d| {
                    d.value
                        .as_deref()
                        .and_then(|v| collection::proton_config::literal_for(d.key, v))
                })
                .map(str::to_owned);
            let dxvk_active_value = (target == "DXVK_CONFIG")
                .then(|| {
                    collection::pacing::active_dxvk_env_tokens(&report.configuration.pacing)
                        .filter(|tokens| !tokens.is_empty())
                        .map(|tokens| tokens.join(";"))
                })
                .flatten();
            let is_env_or_wrapper_target = collection::proton_config::Key::from_name(target)
                .is_some()
                || collection::graphics_config::Key::from_name(target).is_some()
                || advice::is_key(target)
                || matches!(target, "game-performance" | "gamemoderun" | "DXVK_CONFIG");
            let current = if let Some(edit) = wrapper_edit {
                edit.current()
            } else if finding.rule_id == "cyberpunk.frame_generation_gpu" {
                collection::cyberpunk::saved(report)
                    .and_then(|s| s.value_for(target))
                    .unwrap_or("Not collected")
                    .into()
            } else if finding.rule_id == "bodycam.dlss_frame_generation" {
                "AllowDLSSGSwapchain=1 (DLSS Frame Gen ON)".into()
            } else if default_check.is_some() {
                match saved_option {
                    Some(d) => d
                        .value
                        .as_deref()
                        .and_then(|v| collection::proton_config::literal_for(d.key, v))
                        .unwrap_or("Unrecognized value")
                        .into(),
                    None => "Unset in launch settings".into(),
                }
            } else if let Some(keys) = finding
                .action
                .as_ref()
                .filter(|a| {
                    a.operation == advice::Operation::RemoveDeclaration
                        && finding.rule_id != "cs2.native_proton_declarations"
                })
                .and_then(|a| a.value.as_ref())
                .and_then(|v| match v {
                    advice::Value::Tokens(tokens) if !tokens.is_empty() => Some(tokens.as_slice()),
                    _ => None,
                })
            {
                multi_target_current(report, &graphics, keys)
                    .unwrap_or_else(|| "Unset in launch settings".into())
            } else if finding.rule_id == "cpu.power_wrapper" {
                match target {
                    "game-performance"
                        if report
                            .launch
                            .chain
                            .wrappers
                            .contains(&collection::Wrapper::GamePerformance) =>
                    {
                        "game-performance".into()
                    }
                    "game-performance"
                        if collection::environment::goverlay_game_performance_enabled(report) =>
                    {
                        "game-performance (GOverlay)".into()
                    }
                    "gamemoderun"
                        if report
                            .launch
                            .chain
                            .wrappers
                            .contains(&collection::Wrapper::Gamemode) =>
                    {
                        "gamemoderun".into()
                    }
                    "launcher.gamemode"
                        if report
                            .launch
                            .launcher_configuration
                            .as_ref()
                            .is_some_and(|c| {
                                c.controls
                                    .iter()
                                    .rev()
                                    .find(|ctrl| {
                                        ctrl.key
                                        == collection::launcher_config::LauncherControl::GameMode
                                    })
                                    .and_then(|ctrl| ctrl.value)
                                    == Some(true)
                            }) =>
                    {
                        "On".into()
                    }
                    _ => "Unset in launch settings".into(),
                }
            } else if finding.rule_id == "cpu.vm_max_map_count" {
                report
                    .system
                    .telemetry
                    .as_ref()
                    .and_then(|t| t.vm_max_map_count)
                    .map_or_else(
                        || "vm.max_map_count below 1048576".into(),
                        |v| format!("vm.max_map_count = {v}"),
                    )
            } else if finding.rule_id == "cpu.split_lock_mitigate" {
                report
                    .system
                    .telemetry
                    .as_ref()
                    .and_then(|t| t.split_lock_mitigate)
                    .map_or_else(
                        || "kernel.split_lock_mitigate = 1".into(),
                        |v| format!("kernel.split_lock_mitigate = {v}"),
                    )
            } else if finding.rule_id == "cpu.rlimit_nofile" {
                report
                    .system
                    .telemetry
                    .as_ref()
                    .and_then(|t| t.rlimit_nofile.as_ref())
                    .and_then(|r| r.hard)
                    .map_or_else(
                        || "RLIMIT_NOFILE below 524288".into(),
                        |v| format!("RLIMIT_NOFILE hard = {v}"),
                    )
            } else if finding.rule_id == "cpu.windows_filesystem" {
                let fs_name = |fs: collection::system::MountFilesystem| match fs {
                    collection::system::MountFilesystem::Ntfs => Some("NTFS"),
                    collection::system::MountFilesystem::Exfat => Some("exFAT"),
                    collection::system::MountFilesystem::Vfat => Some("FAT32"),
                    _ => None,
                };
                report
                    .system
                    .telemetry
                    .as_ref()
                    .and_then(|t| {
                        t.prefix_fs_type
                            .and_then(fs_name)
                            .or_else(|| t.game_fs_type.and_then(fs_name))
                    })
                    .map_or_else(
                        || "Windows filesystem".into(),
                        |fs| format!("{fs} partition"),
                    )
            } else if target == "goverlay.GOVERLAY_OPTISCALER"
                && report
                    .configuration
                    .tools
                    .get("goverlay.GOVERLAY_OPTISCALER")
                    == Some(&SettingValue::Boolean(true))
            {
                "GOVERLAY_OPTISCALER=1 (GOverlay)".into()
            } else if finding.rule_id == "cpu.sched_ext_conflict" {
                "sched_ext active with GameMode / ananicy".into()
            } else if finding.rule_id == "pacing.conflicting_fps_caps" {
                finding
                    .basis
                    .first()
                    .and_then(|b| b.split_once(": "))
                    .map(|(_, detail)| detail.trim_end_matches('.').to_owned())
                    .unwrap_or_else(|| "Multiple FPS limiters active".into())
            } else if finding.rule_id == "proton.local_protonfix_overlap" {
                finding
                    .basis
                    .iter()
                    .find_map(|b| b.strip_prefix("Built-in local Protonfixes already touch: "))
                    .map(|vars| format!("Overlaps Protonfix: {}", vars.trim_end_matches('.')))
                    .unwrap_or_else(|| "Overlaps local Protonfix".into())
            } else if finding.rule_id == "proton.missing_steam_runtime" {
                report
                    .runner
                    .execution
                    .as_ref()
                    .and_then(|e| e.steam_runtime.as_ref())
                    .map(|rt| format!("{} not installed", rt.runtime.name()))
                    .unwrap_or_else(|| "Required Steam Linux Runtime not installed".into())
            } else if finding.rule_id == "proton.lutris_missing_umu" {
                "umu-run not found".into()
            } else if finding.rule_id == "proton.missing_umu_runtime" {
                "umu steamrt3 runtime missing".into()
            } else if finding.rule_id == "proton.prefix_arch_mismatch" {
                "32-bit prefix with 64-bit game".into()
            } else if finding.rule_id == "proton.prefix_dll_overrides" {
                finding
                    .basis
                    .iter()
                    .find_map(|b| {
                        b.strip_prefix(
                            "Prefix user.reg [Software\\Wine\\DllOverrides] contains leftover overrides: ",
                        )
                    })
                    .map(|s| s.trim_end_matches('.').to_owned())
                    .unwrap_or_else(|| "Leftover user.reg DLL overrides".into())
            } else if finding.rule_id == "graphics.gpu_rebar_and_pcie" {
                if target == "gpu.rebar" {
                    "BAR1 <= 256 MiB (ReBAR off)".into()
                } else {
                    "Narrow PCIe link width".into()
                }
            } else if finding.rule_id == "graphics.nvidia_module_health" {
                match target {
                    "nvidia_drm.modeset" => "nvidia_drm.modeset=N".into(),
                    "nvidia.preserve_vram" => "PreserveVideoMemoryAllocations=0".into(),
                    _ => "Proprietary NVIDIA kernel module".into(),
                }
            } else if finding.rule_id == "graphics.amd_dpm_low" {
                "DPM performance level = low".into()
            } else if finding.rule_id == "graphics.vrr_not_capable" {
                "vrr_capable=0".into()
            } else if finding.rule_id == "cpu.scaling_driver_policy" {
                if target == "cpu.scaling_governor" {
                    "acpi-cpufreq · powersave".into()
                } else {
                    "acpi-cpufreq".into()
                }
            } else if finding.rule_id == "cpu.amd_x3d_vcache_mode" && target == "amd_x3d_mode" {
                "amd_x3d_mode = frequency".into()
            } else if finding.rule_id == "cpu.flatpak_sandbox_overrides" {
                match target {
                    "flatpak.device_all" => "Missing devices=all".into(),
                    "flatpak.filesystems" => "Missing filesystems=".into(),
                    "flatpak.wayland_socket" => "Missing sockets=wayland".into(),
                    _ => "Missing Flatpak override".into(),
                }
            } else if finding.rule_id == "cpu.low_disk_space" {
                if finding.basis.iter().any(|b| b.contains("critical < 2 GiB")) {
                    "< 2 GiB free (critical)".into()
                } else {
                    "< 5 GiB free".into()
                }
            } else if finding.rule_id == "cpu.memory_swap_health" {
                if target == "vm.swappiness" {
                    report
                        .system
                        .telemetry
                        .as_ref()
                        .and_then(|t| t.memory.as_ref())
                        .and_then(|m| m.swappiness)
                        .map_or_else(
                            || "High swappiness on disk swap".into(),
                            |v| format!("vm.swappiness = {v}"),
                        )
                } else {
                    "SwapTotal=0 (<= 16 GiB RAM)".into()
                }
            } else if finding.rule_id == "cpu.headless_display" {
                "0 connected displays".into()
            } else if finding.rule_id == "proton.outdated_runner" {
                match &report.launch.facts.runner.version {
                    gsa_core::versions::VersionLabel::Parsed(v) => {
                        if v.raw.to_ascii_lowercase().contains("proton") {
                            v.raw.clone()
                        } else {
                            format!("Proton {}", v.raw)
                        }
                    }
                    gsa_core::versions::VersionLabel::Unparsed => "Older Proton release".into(),
                }
            } else if finding.rule_id == "proton.stale_prefix_version" {
                if finding.basis.iter().any(|b| b.contains("downgraded")) {
                    "Newer Wine prefix version".into()
                } else {
                    "Older Wine prefix version".into()
                }
            } else if finding.rule_id == "proton.missing_wrapper" {
                finding
                    .basis
                    .iter()
                    .find_map(|b| b.strip_prefix("Requested wrapper(s) not found on host PATH: "))
                    .map(|list| format!("Missing: {}", list.trim_end_matches('.')))
                    .unwrap_or_else(|| "Wrapper missing on host".into())
            } else if finding.rule_id == "graphics.vulkan_icd_health" {
                if target == "system.vulkan_icd_32bit" {
                    "32-bit Vulkan ICD missing".into()
                } else {
                    "No hardware Vulkan ICD (software/missing)".into()
                }
            } else if finding.rule_id == "graphics.nvapi_capability" {
                "Conflicting NVAPI settings".into()
            } else if finding.rule_id == "graphics.gamescope_nvidia_upscale_fifo"
                && target == "gamescope.upscaler_filter"
            {
                advice::proactive::gamescope_nvidia_upscale_summary(report)
                    .unwrap_or_else(|| "Gamescope upscaler filter enabled".into())
            } else if finding.rule_id == "graphics.gamescope_double_upscaling"
                && target == "gamescope.resolution_scaling"
            {
                advice::proactive::gamescope_double_upscaling_summary(report)
                    .unwrap_or_else(|| "Gamescope resolution scaling active".into())
            } else if let Some(val) = &dxvk_active_value {
                val.clone()
            } else if cache_default
                || (finding.rule_id == "graphics.vkd3d_descriptor_heap"
                    && graphics_setting.is_none())
                || (advice::proactive::is_proactive_rule(&finding.rule_id)
                    && is_env_or_wrapper_target
                    && graphics_setting.is_none()
                    && proton_active_value.is_none()
                    && !report
                        .assessment
                        .advice_context
                        .as_ref()
                        .is_some_and(|c| c.environment.contains_key(target))
                    && !report.configuration.proton.iter().any(|d| {
                        d.key.name() == target
                            && !matches!(
                                d.selection,
                                collection::pacing::Selection::Disabled
                                    | collection::pacing::Selection::Bypassed
                            )
                    }))
            {
                "Unset in launch settings".into()
            } else if core_key.is_some() {
                compact_value(core_value)
            } else if finding.rule_id == "cpu.gamemode_ananicy_priority" {
                collection::controllers::priority_comparison(report).map_or_else(
                    || "Not established".into(),
                    |(renice, values)| {
                        format!(
                            "GameMode nice=-{renice} · ananicy nice={}",
                            values
                                .iter()
                                .map(ToString::to_string)
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                    },
                )
            } else if finding.rule_id == "cpu.gamemode_power_profile" {
                "desiredgov=performance · game-performance requested".into()
            } else if finding.rule_id == "cpu.gamemode_falcond" {
                "gamemoderun · falcond performance_mode=true".into()
            } else if let Some(setting) = graphics_setting {
                setting
                    .value
                    .clone()
                    .unwrap_or_else(|| "Unsupported value".into())
            } else if finding.rule_id == "cs2.native_proton_declarations" {
                let keys = advice::native_keys(
                    report,
                    report
                        .assessment
                        .advice_context
                        .as_ref()
                        .unwrap_or(&advice::Context::default()),
                );
                match keys.len() {
                    0 => "Not collected".into(),
                    1 => "1 declaration".into(),
                    n => format!("{n} declarations"),
                }
            } else if let Some(value) = report.configuration.game_declarations.get(target) {
                declaration_value(target, value)
            } else if let Some(value) = report.configuration.tools.get(target) {
                declaration_value(target, value)
            } else if matches!(target, "lutris.wine.dxvk" | "lutris.wine.vkd3d")
                && let Some(wine) = report
                    .launch
                    .launcher_configuration
                    .as_ref()
                    .and_then(|lc| lc.wine.as_ref())
            {
                let sw = if target == "lutris.wine.dxvk" {
                    &wine.dxvk
                } else {
                    &wine.vkd3d
                };
                sw.as_ref().and_then(|s| s.value).map_or_else(
                    || "Not collected".into(),
                    |b| if b { "On" } else { "Off" }.into(),
                )
            } else if let Some(val) = &proton_active_value {
                val.clone()
            } else {
                report
                    .assessment
                    .advice_context
                    .as_ref()
                    .and_then(|c| c.environment.get(target))
                    .map(|d| advice_value(&d.value))
                    .or_else(|| {
                        report
                            .configuration
                            .tools
                            .get(&format!("goverlay.fgmod.export.{target}"))
                            .map(|v| compact_value(Some(v)))
                    })
                    .unwrap_or_else(|| "Not collected".into())
            };
            let state =
                if !finalizable(report) || finding.status == advice::Status::CollectionIncomplete {
                    FindingState::Withheld
                } else {
                    match finding.status {
                        advice::Status::Draft => FindingState::Draft,
                        advice::Status::NeedsEvidence => FindingState::Unknown,
                        advice::Status::Recommended | advice::Status::Conditional
                            if finding.review.is_some() && finding.action.is_some() =>
                        {
                            if finding.action.as_ref().is_some_and(|a| {
                                a.operation == advice::Operation::Keep
                                    && a.conditions.iter().any(|c| c.starts_with("Superseded by "))
                            }) {
                                FindingState::Conflict
                            } else if finding
                                .action
                                .as_ref()
                                .is_some_and(|a| a.operation == advice::Operation::Keep)
                            {
                                FindingState::Keep
                            } else if finding.status == advice::Status::Conditional {
                                FindingState::Conditional
                            } else {
                                FindingState::Change
                            }
                        }
                        _ => FindingState::Draft,
                    }
                };
            let action = finding.action.as_ref().filter(|_| state.actionable());
            let suggested = action.map_or_else(
                || {
                    match state {
                        FindingState::Draft => "Pending review",
                        FindingState::Withheld => "Withheld",
                        _ => "Not established",
                    }
                    .into()
                },
                |a| {
                    if let Some(edit) = wrapper_edit {
                        edit.suggested().into()
                    } else if finding.rule_id == "bodycam.dlss_frame_generation" {
                        "Frame Generation Off".into()
                    } else if finding.rule_id == "graphics.gamescope_double_upscaling" {
                        if let Some(filter) =
                            advice::proactive::gamescope_double_upscaling_filter(report)
                        {
                            format!(
                                "Turn off Gamescope -F {filter}, match game resolution to output & upscale in-game"
                            )
                        } else {
                            "Match Gamescope game resolution to output & upscale in-game".into()
                        }
                    } else if (default_check.is_some() || cache_default)
                        && matches!(
                            a.operation,
                            advice::Operation::Keep | advice::Operation::RemoveDeclaration
                        )
                    {
                        "Leave unset".into()
                    } else {
                        suggested_value(a)
                    }
                },
            );
            let mut facts = vec![
                format!("Status: {}", state.label()),
                format!("Current: {current}"),
                format!("Recommended: {suggested}"),
                format!("Rule version: {}", finding.rule_version),
            ];
            if let Some(setting) = graphics_setting {
                facts.extend(setting.facts.clone());
            }
            if finding.review.is_none() {
                facts.push("Draft rule. Source and applicability review is still required.".into());
            }
            if state == FindingState::Withheld {
                facts.push("Advice from this attempt is withheld. Retry after collection can finish safely.".into());
            } else {
                facts.push(format!("Why: {}", display_text(&finding.rationale)));
                for (prefix, values) in [
                    ("Evidence", &finding.basis),
                    ("Missing", &finding.missing),
                    ("Limit", &finding.limitations),
                ] {
                    for value in values {
                        facts.push(format!("{prefix}: {}", display_text(value)));
                    }
                }
                if let Some(action) = action {
                    let label = if action.operation == advice::Operation::Keep {
                        "Recommended setup"
                    } else {
                        "Manual change"
                    };
                    facts.push(format!("{label}: {}", display_text(&action.instruction)));
                    for condition in &action.conditions {
                        facts.push(format!("Condition: {}", display_text(condition)));
                    }
                    if let Some(undo) = &action.rollback {
                        facts.push(format!("Undo: {}", display_text(undo)));
                    }
                }
            }
            let pacing_cleanup_eligible = finding.rule_id == "pacing.conflicting_fps_caps"
                && report
                    .configuration
                    .tools
                    .get("pacing.fps_cleanup_eligible")
                    == Some(&SettingValue::Boolean(true));
            if pacing_cleanup_eligible {
                facts.push("Cleanup eligible: MangoHud.conf or GOverlay bgmod.conf contains an active fps_limit entry that can be cleaned safely.".into());
            }
            // Only known public source records can become UI text. No captured URLs.
            for source in sources.iter().filter(|s| finding.sources.contains(&s.id)) {
                facts.push(format!(
                    "Source: {}\n{}\nRevision: {}\nScope: {}",
                    source.id, source.url, source.revision, source.scope
                ));
            }
            // Recreate background reports from the catalog, never captured text.
            if finalizable(report)
                && let Some(current) = preview.as_ref().and_then(|p| {
                    p.findings.iter().find(|f| {
                        f.rule_id == finding.rule_id && f.rule_version == finding.rule_version
                    })
                })
            {
                for case in &current.related_cases {
                    facts.push(format!(
                        "Related report ({}): {}",
                        case.source,
                        public_text(&case.outcome)
                    ));
                }
            }
            let detail = EvidenceRow {
                id: format!("{}:{}:advice:{index}", installation.key, token.0),
                title: title.into(),
                facts,
            };
            let draft = preview.as_ref()
                .and_then(|p| p.findings.iter().find(|f| f.rule_id == finding.rule_id
                    && f.rule_version == finding.rule_version && f.status == advice::Status::Draft))
                .filter(|_| state == FindingState::Draft)
                .and_then(|f| f.proposed_action.as_ref().map(|action| (f, action)))
                .map(|(_, action)| {
                    let suggested = suggested_value(action);
                    let mut detail = detail.clone();
                    detail.facts.insert(0, "Draft preview only. This proposal has not been approved and changes nothing automatically.".into());
                    detail.facts.push(format!("Proposed value: {suggested}"));
                    // These strings come from the embedded evaluator above,
                    // not the untrusted captured proposed_action field.
                    detail.facts.push(format!("Proposed manual change: {}", action.instruction));
                    for condition in &action.conditions {
                        detail.facts.push(format!("Condition: {condition}"));
                    }
                    if let Some(undo) = &action.rollback {
                        detail.facts.push(format!("Undo: {undo}"));
                    }
                    if let Some(value) = &action.value {
                        detail.facts.push(format!("Target: {} · {}", action.target, advice_value(value)));
                    }
                    DraftPreview { suggested, detail, change: change_summary(report, action, &finding.rule_id, &finding.basis, &str::to_owned) }
                });
            let declaration = report
                .assessment
                .advice_context
                .as_ref()
                .and_then(|c| c.environment.get(target));
            let mut control = super::cards::environment_with(
                report,
                &graphics,
                target,
                declaration
                    .and_then(|d| super::cards::advice_literal(&d.value))
                    .or_else(|| proton_active_value.clone())
                    .or_else(|| dxvk_active_value.clone())
                    .or_else(|| core_value.and_then(super::cards::scalar))
                    .or_else(|| {
                        report
                            .configuration
                            .tools
                            .get(&format!("goverlay.fgmod.export.{target}"))
                            .and_then(super::cards::scalar)
                    }),
                declaration
                    .map(|d| d.source.as_str())
                    .or_else(|| proton_active_decl.and_then(|d| d.origin).map(|o| o.id()))
                    .or_else(|| {
                        core_key
                            .and_then(|k| report.launch.setting_sources.get(&k))
                            .map(String::as_str)
                    }),
            );
            if let Some(control) = &mut control {
                if core_key == Some(EnvironmentKey::UseWined3d) && finalizable(report) {
                    control.context = Some("WineD3D request skips VKD3D selection".into());
                    control.description = "This runner's WineD3D option also skips installation of the requested DirectX 12 component.";
                }
                if declaration.is_none()
                    && graphics_setting.is_none()
                    && core_key.is_none()
                    && dxvk_active_value.is_none()
                    && control.value.is_some()
                {
                    control.note = Some("Saved script declaration · runtime effect unverified");
                }
                control.recommended = action.map(|action| match action.operation {
                    advice::Operation::RemoveDeclaration => {
                        if matches!(control.name, "DRI_PRIME" | "MESA_VK_DEVICE_SELECT") {
                            format!(
                                "Remove {} · only if this GPU is no longer used",
                                control.name
                            )
                        } else if control.name == "VKD3D_SHADER_CACHE_PATH" {
                            "Remove VKD3D_SHADER_CACHE_PATH=0 · if disabling this cache was unintended".into()
                        } else if control.name == "VKD3D_CONFIG" {
                            "Remove VKD3D_CONFIG=descriptor_heap".into()
                        } else if control.name == "VK_LOADER_DRIVERS_DISABLE" {
                            "Remove VK_LOADER_DRIVERS_DISABLE='*' · if disabling all drivers was unintended".into()
                        } else {
                            match control.location {
                                Some("GOverlay · Global profile") => format!(
                                    "Remove {} from GOverlay global profile",
                                    control.name
                                ),
                                Some("GOverlay · Per-game profile") => format!(
                                    "Remove {} from GOverlay per-game profile",
                                    control.name
                                ),
                                Some("GOverlay · Selected config") => format!(
                                    "Remove {} from GOverlay config",
                                    control.name
                                ),
                                Some("GSA · Global profile") => format!(
                                    "Remove {} from GSA Global profile",
                                    control.name
                                ),
                                Some("GSA · Per-game profile") => format!(
                                    "Remove {} from GSA per-game profile",
                                    control.name
                                ),
                                Some("Steam launch options") => format!(
                                    "Remove {} from Steam launch options",
                                    control.name
                                ),
                                _ => format!("Remove {} · check wrapper use first", control.name),
                            }
                        }
                    }
                    advice::Operation::Keep => {
                        if control.value.is_some() {
                            format!("Keep {}", control.assignment())
                        } else {
                            format!("Keep {} unset", control.name)
                        }
                    }
                    advice::Operation::Set => action
                        .value
                        .as_ref()
                        .and_then(super::cards::advice_literal)
                        .map(|v| {
                            let condition = match control.name {
                                "PROTON_VKD3D_LOWLATENCY" => " · to keep frame generation",
                                "MESA_SHADER_CACHE_DISABLE" => {
                                    " · for Mesa games, if disabling the cache was unintended"
                                }
                                "LIBGL_ALWAYS_SOFTWARE" => {
                                    " · for Mesa OpenGL, if hardware rendering is intended"
                                }
                                "PROTON_USE_WINED3D" => " · if the low-latency D3D12 path is intended",
                                "VKD3D_CONFIG" => " · for DirectX 12 via VKD3D-Proton",
                                _ => "",
                            };
                            format!("Set {}={v}{condition}", control.name)
                        })
                        .unwrap_or_else(|| "Check the change steps".into()),
                    advice::Operation::Trial => {
                        if finding.rule_id == "sm2.upload_heap_trial" {
                            "Older trial proposal · reassess for current guidance".into()
                        } else {
                            suggested.clone()
                        }
                    }
                });
            }
            if let Some(check) = default_check {
                control = Some(ControlView {
                    name: check.key().name(),
                    value: saved_option
                        .and_then(|d| d.value.as_deref())
                        .and_then(collection::proton_config::literal)
                        .map(str::to_owned),
                    location: Some(
                        saved_option
                            .and_then(|d| d.origin)
                            .map_or("Selected launch settings", |o| {
                                super::cards::origin_location_label(report, o)
                            }),
                    ),
                    sources: super::cards::declared_sources(report, check.key().name()),
                    description: check.key().description(),
                    context: None,
                    note: (state == FindingState::Keep)
                        .then_some("Unset in the selected launch settings"),
                    recommended: action.map(|_| suggested.clone()),
                });
            } else if cache_default {
                let key = collection::graphics_config::Key::Vkd3dCache;
                control = Some(ControlView {
                    name: key.name(),
                    value: None,
                    description: key.description(),
                    context: None,
                    location: Some("Selected launch settings"),
                    sources: super::cards::declared_sources(report, key.name()),
                    note: Some("Unset in the selected launch settings"),
                    recommended: action.map(|_| suggested.clone()),
                });
            } else if finding.rule_id == "graphics.vkd3d_descriptor_heap" && control.is_none() {
                let key = collection::graphics_config::Key::Vkd3dConfig;
                let recommended = action.map(|action| match action.operation {
                    advice::Operation::Set => action
                        .value
                        .as_ref()
                        .and_then(super::cards::advice_literal)
                        .map(|v| format!("Set VKD3D_CONFIG={v} · for DirectX 12 via VKD3D-Proton"))
                        .unwrap_or_else(|| suggested.clone()),
                    advice::Operation::Keep => "Leave VKD3D_CONFIG unset".into(),
                    _ => suggested.clone(),
                });
                control = Some(ControlView {
                    name: key.name(),
                    value: None,
                    description: key.description(),
                    context: None,
                    location: Some("Selected launch settings"),
                    sources: super::cards::declared_sources(report, key.name()),
                    note: Some("Unset in the selected launch settings"),
                    recommended,
                });
            } else if advice::proactive::is_proactive_rule(&finding.rule_id) && control.is_none() {
                if let Some(pkey) = collection::proton_config::Key::from_name(target) {
                    let saved_val = report
                        .configuration
                        .proton
                        .iter()
                        .rev()
                        .find(|d| {
                            d.key == pkey
                                && !matches!(
                                    d.selection,
                                    collection::pacing::Selection::Disabled
                                        | collection::pacing::Selection::Bypassed
                                )
                        })
                        .and_then(|d| d.value.as_deref())
                        .and_then(|v| collection::proton_config::literal_for(pkey, v))
                        .map(str::to_owned);
                    let recommended = action.map(|act| match act.operation {
                        advice::Operation::Set => act
                            .value
                            .as_ref()
                            .and_then(super::cards::advice_literal)
                            .map(|v| format!("Set {}={v}", pkey.name()))
                            .unwrap_or_else(|| suggested.clone()),
                        advice::Operation::RemoveDeclaration => {
                            format!("Remove {}", pkey.name())
                        }
                        advice::Operation::Keep => {
                            if let Some(v) = &saved_val {
                                format!("Keep {}={v}", pkey.name())
                            } else {
                                format!("Keep {} unset", pkey.name())
                            }
                        }
                        advice::Operation::Trial => suggested.clone(),
                    });
                    control = Some(ControlView {
                        name: pkey.name(),
                        value: saved_val.clone(),
                        description: pkey.description(),
                        context: None,
                        location: Some("Selected launch settings"),
                        sources: super::cards::declared_sources(report, pkey.name()),
                        note: saved_val
                            .is_none()
                            .then_some("Unset in the selected launch settings"),
                        recommended,
                    });
                } else if let Some(gkey) = collection::graphics_config::Key::from_name(target) {
                    let recommended = action.map(|act| match act.operation {
                        advice::Operation::Set => act
                            .value
                            .as_ref()
                            .and_then(super::cards::advice_literal)
                            .map(|v| format!("Set {}={v}", gkey.name()))
                            .unwrap_or_else(|| suggested.clone()),
                        advice::Operation::RemoveDeclaration => {
                            format!("Remove {}", gkey.name())
                        }
                        advice::Operation::Keep => format!("Keep {}", gkey.name()),
                        advice::Operation::Trial => suggested.clone(),
                    });
                    control = Some(ControlView {
                        name: gkey.name(),
                        value: None,
                        description: gkey.description(),
                        context: None,
                        location: Some("Selected launch settings"),
                        sources: super::cards::declared_sources(report, gkey.name()),
                        note: Some("Unset in the selected launch settings"),
                        recommended,
                    });
                }
            }
            let advice_kind = match finding.rule_id.as_str() {
                "cpu.gamemode_ananicy_priority" => AdviceCardKind::GameModePriorityOverlap,
                "cpu.gamemode_power_profile" => AdviceCardKind::GameModePowerOverlap,
                "cpu.gamemode_falcond" => AdviceCardKind::GameModeFalcondOverlap,
                "cs2.in_game_low_latency" => AdviceCardKind::Cs2LowLatency,
                "cs2.native_proton_declarations" => AdviceCardKind::NativeProtonDeclarations,
                "sm2.upload_heap_trial" => AdviceCardKind::Sm2Vkd3dContext,
                "pacing.conflicting_fps_caps" if pacing_cleanup_eligible => {
                    AdviceCardKind::PacingCleanup
                }
                "pacing.conflicting_fps_caps" => AdviceCardKind::FrameLimit,
                "bodycam.dlss_frame_generation"
                | "cyberpunk.frame_generation_gpu"
                | "space_marine_2.frame_generation_pacing" => AdviceCardKind::GameSpecific,
                "graphics.gamescope_double_upscaling" => AdviceCardKind::GamescopeFix(
                    gsa_launch::gamescope_profile::GamescopeAdviceFix::DisableDoubleUpscaling,
                ),
                "graphics.vrr_not_capable" => AdviceCardKind::GamescopeFix(
                    gsa_launch::gamescope_profile::GamescopeAdviceFix::DisableAdaptiveSync,
                ),
                "graphics.gamescope_nvidia_upscale_fifo"
                    if finding
                        .action
                        .as_ref()
                        .is_some_and(|a| a.target == "gamescope.upscaler_filter") =>
                {
                    AdviceCardKind::GamescopeFix(
                        gsa_launch::gamescope_profile::GamescopeAdviceFix::DisableUpscalerFilter,
                    )
                }
                _ => AdviceCardKind::Standard,
            };
            rows.push(SettingView {
                kind: CardKind::Advice {
                    index,
                    kind: advice_kind,
                },
                control,
                area,
                title: title.into(),
                current,
                suggested,
                state,
                priority: classify_finding_priority(report, finding, state, action),
                change: action.map(|action| {
                    change_summary(
                        report,
                        action,
                        &finding.rule_id,
                        &finding.basis,
                        &display_text,
                    )
                }),
                detail,
                preview: draft,
            });
        }
    }
    // Rank supported changes and cleanup. Unresolved advice, unsupported syntax,
    // drafts and evidence gaps do not establish a problem with the user's setup.
    // Keep one WineD3D card when the reviewed interaction supplies an action;
    // retain the original setting's source/review details in the same dialog.
    let renderer_advice = |row: &SettingView| {
        row.reviewed_change().is_some()
            && row
                .control
                .as_ref()
                .is_some_and(|c| c.name == "PROTON_USE_WINED3D")
    };
    if rows.iter().any(renderer_advice)
        && let Some(index) = rows.iter().position(|row| {
            row.kind == CardKind::AssessedSetting
                && row
                    .control
                    .as_ref()
                    .is_some_and(|c| c.name == "PROTON_USE_WINED3D")
        })
    {
        let previous = rows.remove(index);
        if let Some(row) = rows.iter_mut().find(|row| renderer_advice(row)) {
            row.detail
                .facts
                .push("Related renderer setting evidence:".into());
            row.detail.facts.extend(previous.detail.facts);
        }
    }
    // The collected variable leads. Older game reports remain background in its
    // dialog and must not rename descriptor management as an upload-heap issue.
    let vkd3d_row = |row: &SettingView| {
        !matches!(
            row.kind,
            CardKind::Advice {
                kind: AdviceCardKind::Sm2Vkd3dContext,
                ..
            }
        ) && row
            .control
            .as_ref()
            .is_some_and(|c| c.name == "VKD3D_CONFIG")
    };
    if rows.iter().any(vkd3d_row)
        && let Some(index) = rows.iter().position(|row| {
            matches!(
                row.kind,
                CardKind::Advice {
                    kind: AdviceCardKind::Sm2Vkd3dContext,
                    ..
                }
            ) && row.change.is_none()
                && row.preview.is_none()
        })
    {
        let background = rows.remove(index);
        if let Some(row) = rows.iter_mut().find(|row| vkd3d_row(row)) {
            row.detail.facts.push(
                "Space Marine 2 background reports · no applicable workaround established:".into(),
            );
            row.detail.facts.extend(background.detail.facts);
        }
    }
    crate::cards::combine_identical_checks(rows);
    for key in [
        EnvironmentKey::Vkd3dLowLatency,
        EnvironmentKey::LowLatencyOffset,
    ] {
        let Some(setup) = collection::low_latency::setup(report, key) else {
            continue;
        };
        let reviewed = |row: &SettingView| {
            key == EnvironmentKey::Vkd3dLowLatency
                && row.change.is_some()
                && row
                    .control
                    .as_ref()
                    .is_some_and(|control| control.name == collection::environment::name(key))
        };
        let background = |row: &SettingView| {
            row.kind == CardKind::AssessedSetting
                && row
                    .control
                    .as_ref()
                    .is_some_and(|control| control.name == collection::environment::name(key))
        };
        if rows.iter().any(&reviewed) {
            rows.retain(|row| !background(row) || reviewed(row));
        }
        for row in rows.iter_mut() {
            let decision = reviewed(row);
            if decision || background(row) {
                if let Some(control) = row.control.as_mut() {
                    control.context = Some(setup.summary.into());
                }
                if decision {
                    row.detail.facts.extend(setup.facts.clone());
                    for profile in &report.launch.goverlay_profiles {
                        row.detail.facts.extend(profile.facts(Some(key)));
                    }
                } else {
                    row.detail.facts.splice(0..0, setup.facts.clone());
                }
            }
        }
    }
    crate::proton::merge(report, installation, token, rows);
    let has_cyberpunk_advice = report.assessment.advice.as_ref().is_some_and(|adv| {
        adv.findings
            .iter()
            .any(|f| f.rule_id == "cyberpunk.frame_generation_gpu" && f.action.is_some())
    });
    if !has_cyberpunk_advice
        && !rows
            .iter()
            .any(|r| r.kind == CardKind::CyberpunkFrameGeneration)
        && report
            .assessment
            .advice_context
            .as_ref()
            .and_then(|c| c.steam_app_id)
            == Some(1091500)
        && (report.inspection.game_probes.contains_key("cyberpunk")
            || report
                .evidence
                .coverage
                .iter()
                .any(|g| g.source == collection::cyberpunk::SOURCE))
    {
        let saved = collection::cyberpunk::saved(report);
        let current = saved.map_or_else(|| "Not collected".into(), |s| s.display());
        let verdict = advice::cyberpunk::coverage(report);
        let mut facts = vec![
            format!("In-game setting: {current}"),
            verdict.into(),
            "Open Cyberpunk 2077 → Settings → Graphics → Frame Generation. GSA reads UserSettings.json from the selected Proton prefix.".into(),
        ];
        if let Some(gap) = report
            .evidence
            .coverage
            .iter()
            .find(|g| g.source == collection::cyberpunk::SOURCE)
        {
            facts.push(format!(
                "Saved graphics settings: {}",
                super::issue_text(gap.issue)
            ));
        }
        rows.push(SettingView {
            kind: CardKind::CyberpunkFrameGeneration,
            area: SetupArea::Game,
            title: "Cyberpunk 2077 · Frame generation".into(),
            current,
            suggested: verdict.into(),
            state: if !finalizable(report) {
                FindingState::Withheld
            } else if saved.is_some() {
                FindingState::Observed
            } else {
                FindingState::Unknown
            },
            priority: FindingPriority::None,
            change: None,
            preview: None,
            control: None,
            detail: EvidenceRow {
                id: format!(
                    "{}:{}:cyberpunk-frame-generation",
                    installation.key, token.0
                ),
                title: "Cyberpunk 2077 · Frame generation".into(),
                facts,
            },
        });
    }
    rows.extend(super::launcher::settings(report, installation, token));
    rows.extend(super::launcher::wrapper_files(report, installation, token));
    if let Some(hygiene) = &report.inspection.mod_hygiene
        && hygiene.conflict_detected
    {
        let usable = finalizable(report);
        let engines: Vec<&'static str> = hygiene
            .anti_cheat_engines
            .iter()
            .map(collection::AntiCheatHint::label)
            .collect();
        let engine_label = if engines.is_empty() {
            "Anti-Cheat".to_owned()
        } else {
            engines.join(" / ")
        };
        let targets: Vec<String> = hygiene
            .artifacts
            .iter()
            .map(|a| safe_relative_label(&a.relative_path))
            .collect();
        let current = if targets.is_empty() {
            "Detected artifacts".to_owned()
        } else {
            targets.join(", ")
        };
        let mut facts = vec![
            format!("Detected anti-cheat: {engine_label}"),
            format!("Conflicting files ({}): {}", targets.len(), current),
        ];
        for artifact in &hygiene.artifacts {
            let label = safe_relative_label(&artifact.relative_path);
            let kind_label = match artifact.kind {
                collection::ModArtifactKind::ProxyDll => "Proxy DLL",
                collection::ModArtifactKind::OptiScaler => "OptiScaler",
                collection::ModArtifactKind::AsiInjector => "ASI injector",
                collection::ModArtifactKind::ReShade => "ReShade",
                collection::ModArtifactKind::Fgmod => "fgmod",
                collection::ModArtifactKind::InjectedUpscaler => "Injected upscaler DLL",
            };
            facts.push(format!(
                "Artifact: {label} ({kind_label}{})",
                if artifact.is_directory {
                    ", directory"
                } else {
                    ""
                }
            ));
        }
        facts.push("Foreign proxy DLLs, ASI injectors, ReShade, fgmod, or OptiScaler next to the game executable alongside anti-cheat can trigger integrity errors or kicks.".into());
        let title = "Anti-cheat · Mod/proxy DLL conflict".to_owned();
        rows.push(SettingView {
            kind: CardKind::AntiCheatModHygiene,
            control: None,
            area: SetupArea::Game,
            title: title.clone(),
            current,
            suggested: if usable {
                "Quarantine or disable conflicting files"
            } else {
                "Withheld"
            }
            .into(),
            state: if usable {
                FindingState::Change
            } else {
                FindingState::Withheld
            },
            priority: if usable {
                FindingPriority::High
            } else {
                FindingPriority::None
            },
            change: usable.then(|| SuggestedChange {
                set_value: None,
                headline: "Remove or quarantine conflicting mod/proxy files".into(),
                reason: format!(
                    "{engine_label} was detected alongside leftover mod, proxy DLL, or injector files next to the game executable. These files can cause launch failures or anti-cheat integrity kicks."
                ),
                targets: targets.clone(),
                steps: Some(ManualSteps {
                    instruction: format!(
                        "Use Quarantine or Disable in the workspace, or run `gsadvisor remediate {} --quarantine` (or `--disable`).",
                        installation.key
                    ),
                    conditions: vec![
                        "Close the game before quarantining or disabling files.".into(),
                        "Keep these files only if you intentionally run this title offline without active anti-cheat enforcement.".into(),
                    ],
                    undo: Some(format!(
                        "Run `gsadvisor remediate {} --restore` to restore quarantined or disabled files.",
                        installation.key
                    )),
                }),
            }),
            detail: EvidenceRow {
                id: format!("{}:{}:mod-hygiene", installation.key, token.0),
                title,
                facts,
            },
            preview: None,
        });
    }
}

fn classify_finding_priority(
    report: &AutomaticReport,
    finding: &advice::Finding,
    state: FindingState,
    action: Option<&advice::Action>,
) -> FindingPriority {
    if state != FindingState::Conditional {
        return priority(state, action);
    }
    let Some(act) = action else {
        return priority(state, action);
    };
    let rule_id = finding.rule_id.as_str();
    let basis_anticheat = finding
        .basis
        .iter()
        .any(|b| b.contains("were detected in the game installation") || b.contains("anti-cheat"));
    let has_d3d12_crash = report
        .inspection
        .d3d12_crash_evidence
        .as_ref()
        .is_some_and(|c| c.d3d12core_crash_count > 0);
    let prefix_on_windows_fs = report
        .system
        .telemetry
        .as_ref()
        .and_then(|t| t.prefix_fs_type)
        .is_some_and(|fs| fs.is_windows_fs());

    // High: launch-breaking errors, active crash mitigations, anti-cheat ban/kick risks,
    // software-only rendering, or broken Vulkan/prefix setups.
    let is_high = (act.operation == advice::Operation::RemoveDeclaration
        && ((rule_id == "proton.optiscaler_anticheat"
            && crate::launch_builder::has_any_anti_cheat(report))
            || (matches!(
                rule_id,
                "proton.dlss_upgrade"
                    | "proton.fsr4_upgrade"
                    | "proton.xess_upgrade"
                    | "proton.wow64_and_laa"
            ) && basis_anticheat)))
        || (rule_id == "bodycam.dlss_frame_generation"
            && (has_d3d12_crash
                || report
                    .configuration
                    .game_declarations
                    .get("bodycam.saved.rhi_thread_crashes")
                    == Some(&SettingValue::Boolean(true))))
        || matches!(
            rule_id,
            "proton.missing_steam_runtime"
                | "proton.missing_wrapper"
                | "proton.launcher_anticheat_runtime"
                | "proton.missing_umu_runtime"
                | "proton.prefix_arch_mismatch"
                | "graphics.vulkan_driver_filter"
                | "graphics.mesa_software_rendering"
                | "graphics.proton_no_d3d11_on_d3d11_only"
                | "graphics.amd_dpm_low"
        )
        || (rule_id == "graphics.launcher_dxvk_vkd3d_disabled"
            && (act.target.ends_with("vkd3d") || act.target.ends_with("Vkd3d")))
        || (rule_id == "graphics.nvidia_module_health" && act.target == "nvidia_drm.modeset")
        || (rule_id == "cpu.scaling_driver_policy" && act.target == "cpu.scaling_governor")
        || (rule_id == "cpu.low_disk_space"
            && finding.basis.iter().any(|b| b.contains("critical < 2 GiB")))
        || (rule_id == "cpu.flatpak_sandbox_overrides"
            && matches!(
                act.target.as_str(),
                "flatpak.wayland_socket" | "flatpak.filesystems"
            ))
        || (rule_id == "graphics.vulkan_icd_health" && act.target == "system.vulkan_icd")
        || (rule_id == "graphics.vkd3d_descriptor_heap"
            && has_d3d12_crash
            && matches!(
                act.operation,
                advice::Operation::Set | advice::Operation::RemoveDeclaration
            ))
        || (rule_id == "cpu.windows_filesystem" && prefix_on_windows_fs)
        || (rule_id == "proton.ntsync"
            && act.operation == advice::Operation::RemoveDeclaration
            && act.target == "PROTON_NO_NTSYNC");
    if is_high {
        return FindingPriority::High;
    }

    // Low: harmless no-op cleanups, unverified heuristics, and speculative/optional opt-ins.
    let is_low = match rule_id {
        "proton.ntsync" => {
            act.operation == advice::Operation::RemoveDeclaration
                && report
                    .system
                    .host_capabilities
                    .as_ref()
                    .is_some_and(|c| !c.ntsync_device)
        }
        "proton.unsupported_flag"
        | "proton.sdl_alias"
        | "proton.local_protonfix_overlap"
        | "proton.outdated_runner"
        | "proton.stale_prefix_version"
        | "proton.pipewire"
        | "proton.wow64_and_laa"
        | "proton.local_shader_cache"
        | "graphics.obsolete_dxvk"
        | "graphics.obsolete_radv_perftest"
        | "cpu.split_lock_mitigate"
        | "cpu.rlimit_nofile"
        | "cs2.native_proton_declarations"
        | "cachyos.legacy_nvapi_toggle"
        | "proton.retired_vkd3d_heap"
        | "graphics.vrr_not_capable"
        | "cpu.hybrid_pe_topology"
        | "cpu.headless_display" => true,
        "graphics.nvidia_module_health" => act.target == "nvidia.open_kernel_module",
        "graphics.gpu_rebar_and_pcie" => act.target == "gpu.pcie_link_width",
        "cpu.amd_x3d_vcache_mode" => act.target == "WINE_CPU_TOPOLOGY",
        "proton.hdr_prerequisites" => act.target == "ENABLE_HDR_WSI",
        "proton.dlss_upgrade" | "proton.dxvk_d3d8" => {
            act.operation == advice::Operation::RemoveDeclaration
        }
        "proton.fsr4_upgrade" => {
            act.operation == advice::Operation::RemoveDeclaration
                || act.target == "PROTON_FSR4_RDNA3_UPGRADE"
        }
        "proton.xess_upgrade" => true,
        "graphics.vkd3d_descriptor_heap" => true,
        "graphics.leftover_debug_flags" => !finding
            .basis
            .iter()
            .any(|b| b.contains("overlapping overlays")),
        "graphics.nvidia_shader_cache"
        | "graphics.shader_cache_size"
        | "graphics.amd_vulkan_icd" => act.operation == advice::Operation::RemoveDeclaration,
        "graphics.gamescope_nvidia_upscale_fifo" => !finding
            .basis
            .iter()
            .any(|b| b.contains("Confirmed VSync (FIFO):")),
        "graphics.gamescope_double_upscaling" => !finding
            .basis
            .iter()
            .any(|b| b.contains("Explicit spatial filter")),
        _ => false,
    };
    if is_low {
        return FindingPriority::Low;
    }

    if matches!(
        rule_id,
        "cpu.gamemode_ananicy_priority"
            | "cpu.gamemode_power_profile"
            | "cpu.gamemode_falcond"
            | "graphics.vkd3d_shader_cache"
            | "graphics.stale_dri_prime"
            | "graphics.stale_mesa_device"
            | "proton.renderer_default"
            | "proton.fsync_default"
            | "proton.session_logging"
    ) || advice::proactive::is_proactive_rule(rule_id)
    {
        FindingPriority::Medium
    } else {
        priority(state, action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::pacing::{
        Declaration as PacingDecl, Layer as PacingLayer, OptionKey, Scope as PacingScope,
        Selection, Source as PacingSource, Value as PacingVal,
    };
    use gsa_launch::gamescope_types::{GamescopeInvocation, GamescopeLimit, GamescopeLimitKind};

    #[test]
    fn pacing_conflicting_fps_caps_maps_to_graphics_setup_area() {
        let mut r = gsa_advice::test_fixtures::defaults_clean();
        r.launch.chain.gamescope.push(GamescopeInvocation {
            wrapper_index: 1,
            source: "steam.launch_options".into(),
            limits: vec![GamescopeLimit {
                kind: GamescopeLimitKind::RefreshDivisor,
                value: 120,
            }],
            mangoapp_requested: false,
            flags: Vec::new(),
        });
        r.configuration.pacing.push(PacingLayer {
            source: PacingSource::MangoExplicit,
            origin: None,
            preset: None,
            selection: Selection::Configured,
            declarations: vec![PacingDecl {
                option: OptionKey::MangoFpsLimit,
                value: PacingVal::Rates(vec![60.0]),
                section: 1,
                scope: PacingScope::MatchingExecutable,
            }],
            issue: None,
        });
        r.assessment.advice = Some(advice::assess(&r, false).expect("assess"));
        let view = ReportView::project(r, AttemptToken(1)).expect("project");
        let row = view
            .settings
            .iter()
            .find(|s| s.title == "Conflicting FPS limiters")
            .expect("pacing.conflicting_fps_caps card");
        assert_eq!(row.area, SetupArea::Graphics);
    }

    #[test]
    fn gamescope_nvidia_upscale_fifo_projects_medium_card_profile_item_and_recheck() {
        let mut r = gsa_advice::test_fixtures::defaults_clean();
        // Use a non-D3D12-only App ID so DXVK_CONFIG applies (defaults_clean uses Space Marine 2).
        r.assessment.advice_context.as_mut().unwrap().steam_app_id = Some(2272360);
        r.system.gpus = vec![collection::Gpu {
            vendor: gsa_core::model::GpuVendor::Nvidia,
            pci_device: "2c02".into(),
            name: None,
            driver: Some("nvidia".into()),
            driver_version: Some("620.85.02".into()),
        }];
        r.launch.chain.wrappers.push(collection::Wrapper::Gamescope);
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
        r.assessment.advice = Some(advice::assess(&r, false).expect("assess"));
        let view = ReportView::project(r.clone(), AttemptToken(1)).expect("project");
        let row = view
            .settings
            .iter()
            .find(|s| s.title == "Gamescope upscaler with VSync on NVIDIA")
            .expect("gamescope nvidia upscale card");
        assert_eq!(row.area, SetupArea::Graphics);
        // Unverified in-game VSync state projects Low priority.
        assert_eq!(row.priority, FindingPriority::Low);
        assert_eq!(row.current, "Unset in launch settings");
        assert_eq!(row.suggested, "dxgi.syncInterval=0");
        assert_eq!(row.control.as_ref().map(|c| c.name), Some("DXVK_CONFIG"));
        let change = row.change(false).expect("change");
        assert_eq!(change.set_value.as_deref(), Some("dxgi.syncInterval=0"));
        assert_eq!(change.targets, vec!["DXVK_CONFIG"]);
        assert!(view.can_recheck(&row.detail.id));

        // Evidenced in-game VSync (bUseVSync=true) escalates priority to Medium.
        let mut confirmed_vsync = r.clone();
        confirmed_vsync.configuration.game_declarations.insert(
            "unreal.saved_windows.bUseVSync".into(),
            SettingValue::Boolean(true),
        );
        confirmed_vsync.assessment.advice =
            Some(advice::assess(&confirmed_vsync, false).expect("assess"));
        let confirmed_view =
            ReportView::project(confirmed_vsync, AttemptToken(2)).expect("project");
        let confirmed_row = confirmed_view
            .settings
            .iter()
            .find(|s| s.title == "Gamescope upscaler with VSync on NVIDIA")
            .expect("confirmed gamescope nvidia upscale card");
        assert_eq!(confirmed_row.priority, FindingPriority::Medium);

        // Confirmed D3D12 game projects stageable VKD3D_SWAPCHAIN_PRESENT_MODE=IMMEDIATE.
        let mut d3d12 = r.clone();
        d3d12.launch.facts.features.graphics_api.value = Some(gsa_core::model::GraphicsApi::D3d12);
        d3d12.assessment.advice = Some(advice::assess(&d3d12, false).expect("assess"));
        let d3d12_view = ReportView::project(d3d12, AttemptToken(3)).expect("project");
        let d3d12_row = d3d12_view
            .settings
            .iter()
            .find(|s| s.title == "Gamescope upscaler with VSync on NVIDIA")
            .expect("d3d12 gamescope nvidia upscale card");
        assert_eq!(d3d12_row.suggested, "IMMEDIATE");
        let d3d12_launch = d3d12_view
            .suggested_launch
            .as_ref()
            .expect("d3d12 suggested launch");
        let d3d12_item = d3d12_launch
            .profile_items
            .iter()
            .find(|it| it.name == "VKD3D_SWAPCHAIN_PRESENT_MODE")
            .expect("VKD3D_SWAPCHAIN_PRESENT_MODE profile item");
        assert_eq!(d3d12_item.value.as_deref(), Some("IMMEDIATE"));
        assert_eq!(d3d12_item.scope, crate::ProfileScopeAdvice::PerGameOnly);

        let launch = view.suggested_launch.as_ref().expect("suggested launch");
        let item = launch
            .profile_items
            .iter()
            .find(|it| it.name == "DXVK_CONFIG")
            .expect("DXVK_CONFIG profile item");
        assert_eq!(item.value.as_deref(), Some("dxgi.syncInterval=0"));
        assert_eq!(item.scope, crate::ProfileScopeAdvice::PerGameOnly);

        // Recheck confirms once DXVK_CONFIG=dxgi.syncInterval=0 is present.
        let recheck = view.recheck_for(&row.detail.id).expect("recheck");
        let mut after = r;
        after.configuration.pacing.push(PacingLayer {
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
        after.assessment.advice = Some(advice::assess(&after, false).expect("assess after"));
        let after_view = ReportView::project(after, AttemptToken(2)).expect("project after");
        let (status, _msg) = recheck.verify(Some(&after_view));
        assert_eq!(status, crate::RecheckStatus::Confirmed);
    }

    #[test]
    fn upscaler_removal_cards_distinguish_anticheat_from_missing_dlls() {
        use crate::inspection::FileReport;
        use gsa_collect::collection::{
            AntiCheatHint, Area, Binary, ChainStatus, Gpu, Method, Observation, Wrapper,
            pacing::Selection, proton_config,
        };
        use gsa_core::model::{FactKind, GpuVendor};

        let mut r = gsa_advice::test_fixtures::defaults_clean();
        r.inspection.anti_cheat_hints.clear();
        r.launch.chain.status = ChainStatus::Supported;
        r.launch.chain.wrappers = vec![Wrapper::GsaRun];
        r.evidence.observations.push(Observation {
            source: "gsa.global".into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some("0".repeat(64)),
        });
        r.system.gpus = vec![Gpu {
            vendor: GpuVendor::Nvidia,
            pci_device: "2c02".into(),
            name: None,
            driver: Some("nvidia".into()),
            driver_version: Some("620.85.02".into()),
        }];
        r.inspection.binaries.push(Binary {
            area: Area::Game,
            role: "dlss_component".into(),
            result: FileReport {
                slot: 1,
                identity: None,
                sha256: None,
                evidence: None,
                issue: None,
            },
        });
        r.inspection
            .anti_cheat_hints
            .push(AntiCheatHint::EasyAntiCheat);
        proton_config::record(
            &mut r.configuration.proton,
            "PROTON_DLSS_UPGRADE",
            "1",
            "gsa.global",
            Selection::Configured,
        );
        proton_config::record(
            &mut r.configuration.proton,
            "PROTON_XESS_UPGRADE",
            "1",
            "gsa.global",
            Selection::Configured,
        );
        r.assessment.advice = Some(advice::assess(&r, false).expect("assess"));

        let view = ReportView::project(r, AttemptToken(3)).expect("project");

        // DLSS DLLs ARE present + EAC -> High priority anti-cheat reason.
        let dlss = view
            .settings
            .iter()
            .find(|s| s.control.as_ref().map(|c| c.name) == Some("PROTON_DLSS_UPGRADE"))
            .expect("dlss card");
        assert_eq!(dlss.priority, FindingPriority::High);
        let dlss_change = dlss.change(false).expect("dlss change");
        assert_eq!(
            dlss_change.headline,
            "Remove PROTON_DLSS_UPGRADE (anti-cheat detected)"
        );
        assert!(dlss_change.reason.contains("Anti-cheat"));

        // XeSS DLLs are NOT present (even though EAC is present) -> Low priority missing DLL cleanup (not High anti-cheat).
        let xess = view
            .settings
            .iter()
            .find(|s| s.control.as_ref().map(|c| c.name) == Some("PROTON_XESS_UPGRADE"))
            .expect("xess card");
        assert_eq!(xess.priority, FindingPriority::Low);
        let xess_change = xess.change(false).expect("xess change");
        assert_eq!(
            xess_change.headline,
            "Remove PROTON_XESS_UPGRADE (no XeSS DLLs found)"
        );
        assert!(xess_change.reason.contains("no Intel XeSS libraries"));
    }

    #[test]
    fn goverlay_global_mesa_cache_removal_surfaces_goverlay_source_and_recommended_target() {
        use gsa_collect::collection::{
            Gpu, HostCapabilities, Method, Observation, environment::GoverlayScope,
            graphics_config, pacing::Selection,
        };
        use gsa_core::model::{FactKind, GpuVendor};

        let mut r = gsa_advice::test_fixtures::defaults_clean();
        r.system.host_capabilities = Some(HostCapabilities::default());
        r.launch.goverlay_profiles = crate::settings::tests::goverlay_profile_example()
            .launch
            .goverlay_profiles;
        r.launch.goverlay_profiles[0].scope = GoverlayScope::Global;
        r.evidence.observations.push(Observation {
            source: "goverlay.selected_config".into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some("0".repeat(64)),
        });
        r.system.gpus = vec![Gpu {
            vendor: GpuVendor::Nvidia,
            pci_device: "2c02".into(),
            name: None,
            driver: Some("nvidia".into()),
            driver_version: Some("620.85.02".into()),
        }];
        graphics_config::record(
            &mut r.configuration.graphics,
            "MESA_SHADER_CACHE_MAX_SIZE",
            "12G",
            "goverlay.selected_config",
            Selection::Configured,
        );
        r.assessment.advice = Some(advice::assess(&r, false).expect("assess"));

        let view = ReportView::project(r, AttemptToken(4)).expect("project");
        let row = view
            .settings
            .iter()
            .find(|s| {
                matches!(s.kind, CardKind::Advice { .. })
                    && s.control.as_ref().map(|c| c.name) == Some("MESA_SHADER_CACHE_MAX_SIZE")
            })
            .expect("MESA_SHADER_CACHE_MAX_SIZE advice card");
        let ctrl = row.control.as_ref().expect("control");
        assert_eq!(ctrl.location, Some("GOverlay · Global profile"));
        assert_eq!(
            ctrl.recommended.as_deref(),
            Some("Remove MESA_SHADER_CACHE_MAX_SIZE from GOverlay global profile")
        );
        let conditions = &row
            .change(false)
            .expect("change")
            .steps
            .as_ref()
            .expect("steps")
            .conditions;
        assert!(
            conditions
                .iter()
                .any(|c| c.contains("GOverlay global profile")
                    && c.contains("shared/global profile")),
            "expected shared-profile condition to name GOverlay global profile, got {conditions:?}"
        );
    }

    #[test]
    fn overlapping_goverlay_and_gsa_sources_surface_on_both_advice_and_overlap_cards() {
        use gsa_collect::collection::{
            Gpu, HostCapabilities, Method, Observation, environment::GoverlayScope,
            graphics_config, pacing::Selection, proton_config,
        };
        use gsa_core::model::{FactKind, GpuVendor};

        let mut r = gsa_advice::test_fixtures::defaults_clean();
        r.system.host_capabilities = Some(HostCapabilities::default());
        r.launch.goverlay_profiles = crate::settings::tests::goverlay_profile_example()
            .launch
            .goverlay_profiles;
        r.launch.goverlay_profiles[0].scope = GoverlayScope::Global;
        r.evidence.observations.push(Observation {
            source: "goverlay.selected_config".into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some("0".repeat(64)),
        });
        r.system.gpus = vec![Gpu {
            vendor: GpuVendor::Nvidia,
            pci_device: "2c02".into(),
            name: None,
            driver: Some("nvidia".into()),
            driver_version: Some("620.85.02".into()),
        }];
        // Conflicting MESA_SHADER_CACHE_MAX_SIZE values across GOverlay and GSA Global
        graphics_config::record(
            &mut r.configuration.graphics,
            "MESA_SHADER_CACHE_MAX_SIZE",
            "12G",
            "goverlay.selected_config",
            Selection::Configured,
        );
        graphics_config::record(
            &mut r.configuration.graphics,
            "MESA_SHADER_CACHE_MAX_SIZE",
            "4G",
            "gsa.global",
            Selection::Configured,
        );
        // Repeated identical PROTON_LOCAL_SHADER_CACHE across GOverlay and GSA Global
        proton_config::record(
            &mut r.configuration.proton,
            "PROTON_LOCAL_SHADER_CACHE",
            "1",
            "goverlay.selected_config",
            Selection::Configured,
        );
        proton_config::record(
            &mut r.configuration.proton,
            "PROTON_LOCAL_SHADER_CACHE",
            "1",
            "gsa.global",
            Selection::Configured,
        );
        r.assessment.advice = Some(advice::assess(&r, false).expect("assess"));

        let view = ReportView::project(r, AttemptToken(5)).expect("project");

        let mesa = view
            .settings
            .iter()
            .find(|s| {
                matches!(s.kind, CardKind::Advice { .. })
                    && s.control.as_ref().map(|c| c.name) == Some("MESA_SHADER_CACHE_MAX_SIZE")
            })
            .expect("MESA_SHADER_CACHE_MAX_SIZE advice card");
        let mesa_ctrl = mesa.control.as_ref().expect("mesa control");
        assert!(mesa_ctrl.has_source_overlap());
        assert!(mesa_ctrl.has_source_conflict());
        assert_eq!(
            mesa_ctrl.sources,
            vec![
                ControlSource {
                    location: "GOverlay · Global profile",
                    value: Some("12G".into()),
                },
                ControlSource {
                    location: "GSA · Global profile",
                    value: Some("4G".into()),
                },
            ]
        );

        let local_cache = view
            .settings
            .iter()
            .find(|s| {
                s.state == FindingState::Overlap
                    && s.control.as_ref().map(|c| c.name) == Some("PROTON_LOCAL_SHADER_CACHE")
            })
            .expect("PROTON_LOCAL_SHADER_CACHE overlap card");
        let cache_ctrl = local_cache.control.as_ref().expect("cache control");
        assert!(cache_ctrl.has_source_overlap());
        assert!(!cache_ctrl.has_source_conflict());
        assert_eq!(
            cache_ctrl.sources,
            vec![
                ControlSource {
                    location: "GOverlay · Global profile",
                    value: Some("1".into()),
                },
                ControlSource {
                    location: "GSA · Global profile",
                    value: Some("1".into()),
                },
            ]
        );
    }

    #[test]
    fn missing_steam_runtime_is_high_priority_and_protonfix_overlap_lists_vars() {
        let mut r = gsa_advice::test_fixtures::defaults_clean();
        r.runner.execution.as_mut().unwrap().steam_runtime = Some(collection::RuntimeSelection {
            runtime: collection::SteamRuntime::Sniper,
            source: "runner.toolmanifest".into(),
            installation_found: false,
        });
        r.runner.local_protonfixes.push(collection::LocalProtonfix {
            source_kind: collection::protonfixes::SOURCE_SELECTED_RUNNER.into(),
            app_id: 1091500,
            workarounds: collection::ProtonfixSummary {
                has_fix: true,
                vkd3d_config_tokens: vec!["no_upload_hvv".into()],
                env_vars: vec![collection::ProtonfixEnvVar {
                    key: "VKD3D_CONFIG".into(),
                    value: "no_upload_hvv".into(),
                }],
                ..Default::default()
            },
        });
        collection::graphics_config::record(
            &mut r.configuration.graphics,
            "VKD3D_CONFIG",
            "no_upload_hvv",
            "steam.launch_options",
            collection::pacing::Selection::Configured,
        );
        r.assessment
            .advice_context
            .as_mut()
            .unwrap()
            .environment
            .insert(
                "VKD3D_CONFIG".into(),
                advice::Declaration {
                    value: advice::Value::Tokens(vec!["no_upload_hvv".into()]),
                    source: "steam.launch_options".into(),
                    kind: FactKind::Configured,
                },
            );
        r.assessment.advice = Some(advice::assess(&r, false).expect("assess"));
        let view = ReportView::project(r, AttemptToken(6)).expect("project");

        let rt = view
            .settings
            .iter()
            .find(|s| s.title == "Steam Linux Runtime dependency")
            .expect("missing steam runtime card");
        assert_eq!(rt.priority, FindingPriority::High);
        assert!(
            rt.current.contains("Steam Linux Runtime 3.0 (sniper)"),
            "expected runtime name in current, got: {}",
            rt.current
        );

        let pfix = view
            .settings
            .iter()
            .find(|s| s.title == "Protonfixes overlap")
            .expect("protonfix overlap card");
        assert!(
            pfix.current.contains("VKD3D_CONFIG"),
            "expected overlapping variable name in current, got: {}",
            pfix.current
        );
    }

    #[test]
    fn pacing_cleanup_eligibility_bottles_order_and_m4_cards_project_cleanly() {
        use gsa_collect::collection::{
            AntiCheatHint, Launcher,
            launcher_config::{
                ControlSource, EnvironmentOrder, LauncherConfiguration, LauncherControl,
                SavedControl,
            },
        };

        let mut r = gsa_advice::test_fixtures::defaults_clean();
        r.launch.chain.gamescope.push(GamescopeInvocation {
            wrapper_index: 1,
            source: "steam.launch_options".into(),
            limits: vec![GamescopeLimit {
                kind: GamescopeLimitKind::RefreshDivisor,
                value: 120,
            }],
            mangoapp_requested: false,
            flags: Vec::new(),
        });
        r.configuration.pacing.push(PacingLayer {
            source: PacingSource::MangoExplicit,
            origin: None,
            preset: None,
            selection: Selection::Configured,
            declarations: vec![PacingDecl {
                option: OptionKey::MangoFpsLimit,
                value: PacingVal::Rates(vec![60.0]),
                section: 1,
                scope: PacingScope::MatchingExecutable,
            }],
            issue: None,
        });
        r.configuration.tools.insert(
            "pacing.fps_cleanup_eligible".into(),
            SettingValue::Boolean(true),
        );
        r.assessment.advice = Some(advice::assess(&r, false).expect("assess"));
        let view = ReportView::project(r, AttemptToken(99)).expect("project");
        let row = view
            .settings
            .iter()
            .find(|s| s.title == "Conflicting FPS limiters")
            .expect("pacing.conflicting_fps_caps card");
        assert!(row.is_pacing_cleanup_eligible());
        assert!(
            row.detail
                .facts
                .iter()
                .any(|f| f.contains("Cleanup eligible:")),
            "expected cleanup eligible fact"
        );
        assert!(
            !view
                .settings
                .iter()
                .any(|s| s.kind == CardKind::UnmappedDeclaration),
            "pacing.fps_cleanup_eligible must not become an UnmappedDeclaration card"
        );

        // Bottles launcher configuration + saved_order_known + Heroic anti-cheat runtime High priority
        let mut bottles = gsa_advice::test_fixtures::defaults_clean();
        bottles.integration.launcher = Launcher::Bottles;
        bottles.integration.id = "bottles-native".into();
        bottles.game.instance = "bottles-native".into();
        bottles.game.key = "bottles-native-0123456789ab".into();
        bottles.launch.launcher_configuration = Some(LauncherConfiguration {
            environment_order: EnvironmentOrder::BottlesBottle,
            wine: None,
            complete: true,
            launch_unresolved: false,
            controls: vec![SavedControl {
                key: LauncherControl::GameMode,
                value: Some(true),
                source: ControlSource::BottlesBottle,
            }],
        });
        assert!(collection::launcher_config::saved_order_known(&bottles));
        let b_view = ReportView::project(bottles, AttemptToken(101)).expect("bottles view");
        assert!(b_view.settings.iter().any(|s| {
            s.kind == CardKind::LauncherControl
                && s.control.as_ref().and_then(|c| c.location) == Some("Bottles bottle settings")
        }));

        // M4 rules: Heroic EAC disabled -> High priority with current = "Off"
        let mut heroic = gsa_advice::test_fixtures::defaults_clean();
        heroic.integration.launcher = Launcher::Heroic;
        heroic.integration.id = "heroic-native".into();
        heroic.game.instance = "heroic-native".into();
        heroic.game.key = "heroic-native-0123456789ab".into();
        heroic
            .inspection
            .anti_cheat_hints
            .push(AntiCheatHint::EasyAntiCheat);
        heroic
            .configuration
            .tools
            .insert("heroic.eacRuntime".into(), SettingValue::Boolean(false));
        heroic.assessment.advice = Some(advice::assess(&heroic, false).expect("assess heroic"));
        let h_view = ReportView::project(heroic, AttemptToken(102)).expect("heroic view");
        let ac = h_view
            .settings
            .iter()
            .find(|s| s.title == "Launcher anti-cheat runtime toggle")
            .expect("heroic anti-cheat card");
        assert_eq!(ac.priority, FindingPriority::High);
        assert_eq!(ac.current, "Off");
    }

    #[test]
    fn gate2_known_declarations_and_prefix_downgrade_label() {
        // 1. All six config.tools keys from Lutris/Bottles/Heroic/umu-run map without UnmappedDeclaration.
        let mut tools_report = gsa_advice::test_fixtures::defaults_clean();
        for key in [
            "lutris.wine.dxvk",
            "lutris.wine.vkd3d",
            "bottles.fsr",
            "heroic.enableFSR",
            "umu.gameid_declared",
            "umu.store_declared",
        ] {
            tools_report
                .configuration
                .tools
                .insert(key.into(), SettingValue::Boolean(true));
        }
        let tools_view =
            ReportView::project(tools_report, AttemptToken(103)).expect("project tools");
        assert!(
            !tools_view
                .settings
                .iter()
                .any(|s| s.kind == CardKind::UnmappedDeclaration),
            "known config.tools keys must not project as UnmappedDeclaration"
        );

        // 2. proton.stale_prefix_version distinguishes downgrade (prefix > runner) from older prefix.
        let mut downgrade = gsa_advice::test_fixtures::defaults_clean();
        downgrade.launch.facts.runner.family = gsa_core::model::ComponentFamily::ValveProton;
        downgrade.launch.facts.runner.version =
            gsa_core::versions::VersionLabel::new("9.0-4").expect("runner version");
        downgrade
            .configuration
            .game_declarations
            .insert("prefix.proton_major".into(), SettingValue::Integer(10));
        downgrade.assessment.advice =
            Some(advice::assess(&downgrade, false).expect("assess downgrade"));
        let downgrade_view =
            ReportView::project(downgrade, AttemptToken(104)).expect("project downgrade");
        let downgrade_card = downgrade_view
            .settings
            .iter()
            .find(|s| s.title == "Stale Wine prefix version")
            .expect("stale_prefix_version card on downgrade");
        assert_eq!(downgrade_card.current, "Newer Wine prefix version");

        let mut older = gsa_advice::test_fixtures::defaults_clean();
        older.launch.facts.runner.family = gsa_core::model::ComponentFamily::ValveProton;
        older.launch.facts.runner.version =
            gsa_core::versions::VersionLabel::new("9.0-4").expect("runner version");
        older
            .configuration
            .game_declarations
            .insert("prefix.proton_major".into(), SettingValue::Integer(7));
        older.assessment.advice = Some(advice::assess(&older, false).expect("assess older"));
        let older_view = ReportView::project(older, AttemptToken(105)).expect("project older");
        let older_card = older_view
            .settings
            .iter()
            .find(|s| s.title == "Stale Wine prefix version")
            .expect("stale_prefix_version card on older prefix");
        assert_eq!(older_card.current, "Older Wine prefix version");
    }

    #[test]
    fn gamescope_double_upscaling_projects_typed_gamescope_fix_for_gsa_managed_gamescope() {
        use crate::inspection::FileReport;
        use gsa_collect::collection::{Area, Binary, ChainStatus, GamescopeInvocation};
        use gsa_launch::gamescope_profile::GamescopeAdviceFix;

        let mut r = gsa_advice::test_fixtures::defaults_clean();
        r.launch.chain.status = ChainStatus::Supported;
        r.launch.chain.wrappers = vec![collection::Wrapper::GsaRun, collection::Wrapper::Gamescope];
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
        r.system.gpus = vec![collection::Gpu {
            vendor: gsa_core::model::GpuVendor::Nvidia,
            pci_device: "2c02".into(),
            name: None,
            driver: Some("nvidia".into()),
            driver_version: Some("620.85.02".into()),
        }];
        r.inspection.binaries.push(Binary {
            area: Area::Game,
            role: "dlss_component".into(),
            result: FileReport {
                slot: 1,
                identity: None,
                sha256: None,
                evidence: None,
                issue: None,
            },
        });
        r.assessment.advice = Some(advice::assess(&r, false).expect("assess"));

        let view = ReportView::project(r, AttemptToken(106)).expect("project");
        assert!(view.gsa_managed_gamescope());
        let card = view
            .settings
            .iter()
            .find(|s| s.gamescope_fix() == Some(GamescopeAdviceFix::DisableDoubleUpscaling))
            .expect("expected GamescopeFix(DisableDoubleUpscaling) card");
        assert_eq!(card.current, "Gamescope -F fsr (2560x1440 to 3840x2160)");
        assert_eq!(
            card.suggested,
            "Turn off Gamescope -F fsr, match game resolution to output & upscale in-game"
        );
        assert_eq!(card.priority, FindingPriority::Medium);
    }
}
