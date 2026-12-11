use super::super::{catalog::Catalog, facts::FactView};
use super::*;

const NVIDIA_BOUNDED_CACHE_SIZE: &str = "12884901888"; // 12 GiB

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

pub(super) fn eval_nvidia_shader_cache_many(
    report: &AutomaticReport,
    context: &Context,
    facts: &FactView<'_>,
    rule: &super::super::catalog::Rule,
    catalog: &Catalog,
) -> Vec<(Finding, Option<Action>)> {
    let mut results = Vec::new();
    // Gate on host_capabilities so legacy/minimal snapshots without host probing stay unaffected.
    if report.system.host_capabilities.is_none() {
        return results;
    }
    let Some(location) = edit_location(report) else {
        return results;
    };
    let has_nvidia = facts.has_nvidia;

    // 1. Flag NVIDIA cache flag on non-NVIDIA host.
    if !has_nvidia
        && !report.system.gpus.is_empty()
        && graphics_setting(report, GKey::NvidiaCacheSkipCleanup).is_some()
    {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        finding.basis.push(
            "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP is set, but no NVIDIA GPU was detected on this host."
                .into(),
        );
        let act = remove_env_action(
            "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP",
            location,
            "This NVIDIA shader-cache setting applies only to NVIDIA GPUs.",
            &["Keep it only if you switch to an NVIDIA GPU."],
        );
        results.push((finding, Some(act)));
    }

    // 2. Flag AMD/RADV-only variables on an NVIDIA-only host.
    let unused_amd = nvidia_only_unused_amd_vars(report);
    if !unused_amd.is_empty() {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        let list = unused_amd.join(", ");
        finding.basis.push(format!(
            "{list} is configured, but every detected GPU on this host is NVIDIA."
        ));
        let act = if unused_amd.len() == 1 {
            remove_env_action(
                unused_amd[0],
                location,
                "This AMD or Mesa RADV variable has no effect on an NVIDIA-only host.",
                &["Keep it only if you also run this game on an AMD GPU."],
            )
        } else {
            let instruction = format!(
                "These AMD or Mesa RADV variables have no effect on an NVIDIA-only host. Remove {list} from {location}. Preserve all other options."
            );
            let rollback = format!("Restore {list} in {location} to undo this change.");
            action(
                Operation::RemoveDeclaration,
                "graphics.amd_unused_flags",
                Some(Value::Tokens(
                    unused_amd.into_iter().map(str::to_owned).collect(),
                )),
                &instruction,
                &["Keep them only if you also run this game on an AMD GPU."],
                Some(&rollback),
            )
        };
        results.push((finding, Some(act)));
    }

    // 3. Recommend bounded 12 GiB NVIDIA cache (__GL_SHADER_DISK_CACHE_SIZE=12884901888)
    //    unless __GL_SHADER_DISK_CACHE_SIZE or PROTON_LOCAL_SHADER_CACHE=1 is already configured.
    if has_nvidia {
        let size_configured = graphics_setting(report, GKey::NvidiaCacheSize).is_some_and(|s| {
            s.value
                .as_deref()
                .is_some_and(|v| !v.is_empty() && v != "0")
        });
        let local_cache_enabled = proton_enabled(report, PKey::LocalShaderCache);
        if !size_configured && !local_cache_enabled {
            let mut finding = super::super::finding_base(rule, report, context, catalog);
            finding.basis.push(
                "An NVIDIA GPU was detected and neither __GL_SHADER_DISK_CACHE_SIZE nor PROTON_LOCAL_SHADER_CACHE=1 is configured."
                    .into(),
            );
            if graphics_setting(report, GKey::NvidiaCacheSkipCleanup)
                .is_some_and(|s| s.value.as_deref() == Some("1"))
            {
                finding.basis.push(
                    "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP=1 leaves cache growth unbounded; setting a 12 GiB limit (__GL_SHADER_DISK_CACHE_SIZE=12884901888) avoids premature eviction safely."
                        .into(),
                );
            }
            let mut conditions = vec![
                "Gives NVIDIA up to 12 GiB for compiled shaders without letting the cache grow indefinitely.",
                "Revert if disk space on your home or game drive is tight.",
            ];
            if is_flatpak(report) {
                conditions.push(
                    "Flatpak installation: applies inside the Flatpak sandbox NVIDIA runtime directory.",
                );
            }
            let act = set_env_str_action(
                report,
                "__GL_SHADER_DISK_CACHE_SIZE",
                NVIDIA_BOUNDED_CACHE_SIZE,
                location,
                &conditions,
            );
            results.push((finding, Some(act)));
        }
    }

    results
}

pub(super) fn eval_obsolete_dxvk_many(
    report: &AutomaticReport,
    context: &Context,
    rule: &super::super::catalog::Rule,
    catalog: &Catalog,
) -> Vec<(Finding, Option<Action>)> {
    let mut results = Vec::new();
    if !is_windows(report) {
        return results;
    }
    let Some(location) = edit_location(report) else {
        return results;
    };
    let major = dxvk_major(report);

    // 1. DXVK_FRAME_RATE was removed in DXVK 3.0.
    if major.is_some_and(|m| m >= 3) && context.environment.contains_key("DXVK_FRAME_RATE") {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        finding.basis.push(
            "DXVK_FRAME_RATE is configured, but the selected runner ships DXVK 3.x where DXVK_FRAME_RATE was removed."
                .into(),
        );
        results.push((
            finding,
            Some(remove_env_action(
                "DXVK_FRAME_RATE",
                location,
                "DXVK 3.0+ removed DXVK_FRAME_RATE.",
                &[
                    "To limit FPS with DXVK 3.x, use MangoHud, Gamescope (--fps-limit), or DXVK_CONFIG=dxgi.maxFrameRate=....",
                ],
            )),
        ));
    }

    // 2. DXVK_ASYNC=1 is ignored by upstream DXVK 2.x/3.x (GPL).
    if major.is_some_and(|m| m >= 2)
        && graphics_setting(report, GKey::DxvkAsync)
            .and_then(|s| s.value)
            .as_deref()
            == Some("1")
    {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        finding.basis.push(
            "DXVK_ASYNC=1 is set with DXVK 2.x or newer, which already compiles shaders smoothly via Vulkan Graphics Pipeline Library and ignores DXVK_ASYNC."
                .into(),
        );
        results.push((
            finding,
            Some(remove_env_action(
                "DXVK_ASYNC",
                location,
                "DXVK_ASYNC has no effect on upstream DXVK 2.x+.",
                &["Keep DXVK_ASYNC only if you manually installed a custom dxvk-gplasync build."],
            )),
        ));
    }

    // 3. DXVK_STATE_CACHE=0 disables DXVK's shader state cache.
    if graphics_setting(report, GKey::DxvkStateCache)
        .and_then(|s| s.value)
        .as_deref()
        == Some("0")
    {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        finding
            .basis
            .push("DXVK_STATE_CACHE=0 disables DXVK's on-disk shader state cache.".into());
        results.push((
            finding,
            Some(remove_env_action(
                "DXVK_STATE_CACHE",
                location,
                "Disabling DXVK's state cache increases shader compilation stutter.",
                &["Keep DXVK_STATE_CACHE=0 only for intentional debugging or cache troubleshooting."],
            )),
        ));
    }

    // 4. PROTON_DLSS_INDICATOR=1 leftover debug overlay.
    if proton_enabled(report, PKey::DlssIndicator) {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        finding.basis.push(
            "PROTON_DLSS_INDICATOR=1 enables NVIDIA's on-screen DLSS debug watermark.".into(),
        );
        results.push((
            finding,
            Some(remove_env_action(
                "PROTON_DLSS_INDICATOR",
                location,
                "Remove the DLSS debug watermark once you finish checking DLSS presets.",
                &["Keep it only while actively verifying DLSS preset or resolution behavior."],
            )),
        ));
    }

    results
}

pub(super) fn eval_shader_cache_size(
    report: &AutomaticReport,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    let _host_caps = report.system.host_capabilities.as_ref()?;
    let location = edit_location(report)?;
    let has_nvidia = facts.has_nvidia;
    let has_mesa_gpu = facts.has_amd || facts.has_intel;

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
            "This shader-cache limit applies only to the NVIDIA proprietary driver.",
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

    // Do not nag about Mesa cache size on hybrid laptops when targeting the NVIDIA dGPU.
    if facts.is_hybrid_gpu && facts.nvidia_dgpu_targeted {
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
        let mangohud_active = report.launch.chain.wrappers.contains(&Wrapper::Mangohud)
            || report
                .launch
                .chain
                .gamescope
                .iter()
                .any(|g| g.mangoapp_requested)
            || report.configuration.tools.get("goverlay.GOVERLAY_MANGOHUD")
                == Some(&gsa_core::model::SettingValue::Boolean(true))
            || report
                .configuration
                .tools
                .get("mangohud.launcher_requested")
                == Some(&gsa_core::model::SettingValue::Boolean(true))
            || report
                .assessment
                .advice_context
                .as_ref()
                .is_some_and(|ctx| {
                    let mut env_map = std::collections::BTreeMap::new();
                    for (k, d) in &ctx.environment {
                        match &d.value {
                            Value::Boolean(true) => {
                                env_map.insert(k.clone(), "1".into());
                            }
                            Value::Integer(n) if *n != 0 => {
                                env_map.insert(k.clone(), "1".into());
                            }
                            Value::Tokens(tokens) if !tokens.is_empty() => {
                                env_map.insert(k.clone(), tokens.join(","));
                            }
                            _ => {}
                        }
                    }
                    gsa_launch::tweak_catalog::mangohud_active_in_env(&env_map)
                });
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
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    let location = edit_location(report)?;
    let setting = graphics_setting(report, GKey::AmdVulkanIcd)?;
    let raw_val = setting.value.as_deref()?;
    if !setting.resolved || raw_val.eq_ignore_ascii_case("RADV") {
        return None;
    }
    if !facts.radv_present {
        return None;
    }
    finding.basis.push(format!(
        "AMD_VULKAN_ICD={raw_val} overrides Mesa RADV on this AMD GPU."
    ));

    // When only Mesa RADV is installed, removing AMD_VULKAN_ICD avoids distro-specific paths/vars.
    if facts.only_radv_installed {
        if uses_gsa_run(report) {
            return Some(action(
                Operation::RemoveDeclaration,
                "AMD_VULKAN_ICD",
                None,
                &format!(
                    "Remove AMD_VULKAN_ICD in {location} (Tweaks tab → Apply). Existing global and per-game gsa-run settings stay intact."
                ),
                &[
                    "Mesa RADV is the only AMD Vulkan driver installed here, so forcing AMD_VULKAN_ICD is unnecessary.",
                ],
                Some(&format!("Unset or remove AMD_VULKAN_ICD from {location}.")),
            ));
        }
        return Some(remove_env_action(
            "AMD_VULKAN_ICD",
            location,
            "Mesa RADV is the only AMD Vulkan driver installed here, so forcing AMD_VULKAN_ICD is unnecessary.",
            &["Keep it only if you install another AMD Vulkan ICD (such as AMDVLK) later."],
        ));
    }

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
                "Switch AMD_VULKAN_ICD=RADV (or remove AMD_VULKAN_ICD={raw_val}) under [Env] in {location} so games use Mesa RADV for DXVK and VKD3D-Proton compatibility."
            )
        } else {
            format!(
                "Switch AMD_VULKAN_ICD=RADV (or remove AMD_VULKAN_ICD={raw_val}) before %command% in {location} so games use Mesa RADV for DXVK and VKD3D-Proton compatibility."
            )
        };
        (
            instr,
            format!("Restore AMD_VULKAN_ICD={raw_val} in {location} to undo this change."),
        )
    } else {
        (
            format!(
                "Switch AMD_VULKAN_ICD=RADV (or remove AMD_VULKAN_ICD={raw_val}) in {location} so games use Mesa RADV."
            ),
            format!("Restore AMD_VULKAN_ICD={raw_val} in {location} to undo this change."),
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
