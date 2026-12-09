use super::*;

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

pub(super) fn eval_nvidia_shader_cache(
    report: &AutomaticReport,
    finding: &mut Finding,
) -> Option<Action> {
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

pub(super) fn eval_nvidia_shader_cache_retention(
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

pub(super) fn eval_obsolete_dxvk(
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

pub(super) fn eval_shader_cache_size(
    report: &AutomaticReport,
    finding: &mut Finding,
) -> Option<Action> {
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
        let (instruction, rollback) = if uses_gsa_run(report) {
            (
                format!(
                    "Set MESA_SHADER_CACHE_MAX_SIZE=12G in {location} (Tweaks tab → Apply). Existing global and per-game gsa-run settings stay intact."
                ),
                format!("Unset or remove MESA_SHADER_CACHE_MAX_SIZE from {location}."),
            )
        } else if report.integration.launcher == Launcher::Steam {
            let instr = if uses_goverlay_per_game(report) {
                format!(
                    "Add MESA_SHADER_CACHE_MAX_SIZE=12G under [Env] in {location}. Preserve existing settings and options."
                )
            } else {
                format!(
                    "Add MESA_SHADER_CACHE_MAX_SIZE=12G before %command% in {location} (or add MESA_SHADER_CACHE_MAX_SIZE=12G under [Env] in your per-game GOverlay profile). Preserve existing wrappers and options."
                )
            };
            (
                instr,
                format!(
                    "Remove MESA_SHADER_CACHE_MAX_SIZE=12G from {location} to undo this change."
                ),
            )
        } else {
            (
                format!(
                    "Add MESA_SHADER_CACHE_MAX_SIZE=12G in {location}. Preserve all other options."
                ),
                format!(
                    "Remove MESA_SHADER_CACHE_MAX_SIZE=12G from {location} to undo this change."
                ),
            )
        };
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

pub(super) fn eval_leftover_debug_flags(
    report: &AutomaticReport,
    finding: &mut Finding,
) -> Option<Action> {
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
                .any(|g| g.mangoapp_requested)
            || report.configured_tools.get("goverlay.GOVERLAY_MANGOHUD")
                == Some(&crate::model::SettingValue::Boolean(true))
            || report.configured_tools.get("mangohud.launcher_requested")
                == Some(&crate::model::SettingValue::Boolean(true));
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

pub(super) fn eval_amd_vulkan_icd(
    report: &AutomaticReport,
    finding: &mut Finding,
) -> Option<Action> {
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
    let (instruction, rollback) = if uses_gsa_run(report) {
        (
            format!(
                "Set AMD_VULKAN_ICD=RADV in {location} (Tweaks tab → Apply). Existing global and per-game gsa-run settings stay intact."
            ),
            format!("Unset or remove AMD_VULKAN_ICD from {location}."),
        )
    } else if report.integration.launcher == Launcher::Steam {
        let instr = if uses_goverlay_per_game(report) {
            format!(
                "Switch AMD_VULKAN_ICD=RADV (or remove AMD_VULKAN_ICD=AMDVLK) under [Env] in {location} so games use Mesa RADV for DXVK and VKD3D-Proton compatibility."
            )
        } else {
            format!(
                "Switch AMD_VULKAN_ICD=RADV (or remove AMD_VULKAN_ICD=AMDVLK) before %command% in {location} so games use Mesa RADV for DXVK and VKD3D-Proton compatibility."
            )
        };
        (
            instr,
            format!("Restore AMD_VULKAN_ICD=AMDVLK in {location} to undo this change."),
        )
    } else {
        (
            format!(
                "Switch AMD_VULKAN_ICD=RADV (or remove AMD_VULKAN_ICD=AMDVLK) in {location} so games use Mesa RADV."
            ),
            format!("Restore AMD_VULKAN_ICD=AMDVLK in {location} to undo this change."),
        )
    };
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
