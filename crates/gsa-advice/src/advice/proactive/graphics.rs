use super::super::{catalog::Catalog, facts::FactView};
use super::*;

const NVIDIA_BOUNDED_CACHE_SIZE: &str = "12884901888"; // 12 GiB
const SHADER_CACHE_MIN_FREE_BYTES: u64 = 16 * 1024 * 1024 * 1024; // 16 GiB

fn cache_disk_tight(report: &AutomaticReport) -> bool {
    report
        .system
        .telemetry
        .as_ref()
        .and_then(|t| t.disk_free.as_ref())
        .and_then(|d| d.cache_free_bytes)
        .is_some_and(|free| free < SHADER_CACHE_MIN_FREE_BYTES)
}

fn non_amd_unused_amd_vars(report: &AutomaticReport, facts: &FactView<'_>) -> Vec<&'static str> {
    if !only_vendor(report, GpuVendor::Nvidia) && !only_vendor(report, GpuVendor::Intel) {
        return Vec::new();
    }
    [GKey::AmdVulkanIcd, GKey::RadvPerftest, GKey::RadvDebug]
        .into_iter()
        .filter(|key| graphics_setting(facts, *key).is_some())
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
    let has_nvidia_proprietary = facts.has_nvidia_proprietary;

    // 1. Flag proprietary NVIDIA cache flag on non-NVIDIA or Nouveau/Mesa NVK hosts.
    if !has_nvidia_proprietary
        && !report.system.gpus.is_empty()
        && graphics_setting(facts, GKey::NvidiaCacheSkipCleanup).is_some()
    {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        if facts.has_nvidia_nvk {
            finding.basis.push(
                "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP is set, but this host uses the open-source Nouveau/Mesa NVK driver rather than the proprietary NVIDIA driver."
                    .into(),
            );
        } else {
            finding.basis.push(
                "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP is set, but no NVIDIA GPU was detected on this host."
                    .into(),
            );
        }
        let act = remove_env_action(
            "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP",
            location,
            "This shader-cache setting applies only to the proprietary NVIDIA driver.",
            &["Keep it only if you switch to the proprietary NVIDIA driver."],
        );
        results.push((finding, Some(act)));
    }

    // 2. Flag AMD/RADV-only variables on an NVIDIA-only or Intel-only host.
    let unused_amd = non_amd_unused_amd_vars(report, facts);
    if !unused_amd.is_empty() {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        let list = unused_amd.join(", ");
        let host_label = if only_vendor(report, GpuVendor::Intel) {
            "Intel"
        } else {
            "NVIDIA"
        };
        finding.basis.push(format!(
            "{list} is configured, but every detected GPU on this host is {host_label}."
        ));
        let act = if unused_amd.len() == 1 {
            remove_env_action(
                unused_amd[0],
                location,
                &format!(
                    "This AMD or Mesa RADV variable has no effect on an {host_label}-only host."
                ),
                &["Keep it only if you also run this game on an AMD GPU."],
            )
        } else {
            let instruction = format!(
                "These AMD or Mesa RADV variables have no effect on an {host_label}-only host. Remove {list} from {location}. Preserve all other options."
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
    //    unless __GL_SHADER_DISK_CACHE_SIZE, __GL_SHADER_DISK_CACHE_SKIP_CLEANUP=1, or
    //    PROTON_LOCAL_SHADER_CACHE=1 is already configured.
    if facts.nvidia_proprietary_dgpu_active {
        let size_configured = graphics_setting(facts, GKey::NvidiaCacheSize).is_some_and(|s| {
            s.value
                .as_deref()
                .is_some_and(|v| !v.is_empty() && v != "0")
        });
        let skip_cleanup_enabled = graphics_setting(facts, GKey::NvidiaCacheSkipCleanup)
            .is_some_and(|s| s.value.as_deref() == Some("1"));
        let local_cache_enabled = proton_enabled(facts, PKey::LocalShaderCache);
        if !size_configured
            && !skip_cleanup_enabled
            && !local_cache_enabled
            && !cache_disk_tight(report)
        {
            let mut finding = super::super::finding_base(rule, report, context, catalog);
            finding.basis.push(
                "A proprietary NVIDIA GPU was detected and neither __GL_SHADER_DISK_CACHE_SIZE nor PROTON_LOCAL_SHADER_CACHE=1 is configured."
                    .into(),
            );
            let mut conditions = vec![
                "Gives NVIDIA up to 12 GiB for compiled shaders without letting the cache grow indefinitely.",
                "Revert if disk space on your home or game drive is tight.",
            ];
            if is_flatpak(report) {
                conditions.push(
                    "Flatpak installation: applies inside the Flatpak sandbox NVIDIA runtime directory.",
                );
            } else if is_snap(report) {
                conditions
                    .push("Snap installation: applies inside the Snap sandbox cache directory.");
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
    facts: &FactView<'_>,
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
                    "To limit FPS with DXVK 3.x, use MangoHud, Gamescope (--framerate-limit), or DXVK_CONFIG=dxgi.maxFrameRate=....",
                ],
            )),
        ));
    }

    // 2. DXVK_ASYNC=1 is ignored by upstream DXVK 2.x/3.x (GPL), gated on ExtGraphicsPipelineLibrary
    //    when extended Vulkan capability telemetry is populated.
    let hw_ext: Vec<_> = report
        .system
        .telemetry
        .as_ref()
        .map(|t| {
            let all_hw: Vec<_> = t
                .extended_vulkan
                .iter()
                .filter(|d| d.device.is_hardware())
                .collect();
            if let Some(vendor) = gsa_collect::collection::capabilities::selected_gpu_vendor(report)
            {
                let matching: Vec<_> = all_hw
                    .iter()
                    .copied()
                    .filter(|d| d.device.vendor == vendor)
                    .collect();
                if !matching.is_empty() {
                    return matching;
                }
            }
            all_hw
        })
        .unwrap_or_default();
    let gpl_supported = hw_ext.is_empty()
        || hw_ext.iter().any(|d| {
            d.extended_extensions.contains(
                &gsa_collect::collection::vulkan_probe::ExtendedVulkanExtension::ExtGraphicsPipelineLibrary,
            )
        });
    if major.is_some_and(|m| m >= 2)
        && gpl_supported
        && graphics_setting(facts, GKey::DxvkAsync).and_then(|s| s.value.as_deref()) == Some("1")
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

    // 3. DXVK_STATE_CACHE=0 disables DXVK's shader state cache (or is obsolete on DXVK 3.x).
    if graphics_setting(facts, GKey::DxvkStateCache).and_then(|s| s.value.as_deref()) == Some("0") {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        let (basis_msg, summary_msg) = if major.is_some_and(|m| m >= 3) {
            (
                "DXVK_STATE_CACHE=0 is set with DXVK 3.x, where DXVK_STATE_CACHE was replaced by DXVK_SHADER_CACHE.",
                "DXVK_STATE_CACHE is obsolete on DXVK 3.x+.",
            )
        } else {
            (
                "DXVK_STATE_CACHE=0 disables DXVK's on-disk shader state cache.",
                "Disabling DXVK's state cache increases shader compilation stutter.",
            )
        };
        finding.basis.push(basis_msg.into());
        results.push((
            finding,
            Some(remove_env_action(
                "DXVK_STATE_CACHE",
                location,
                summary_msg,
                &["Keep DXVK_STATE_CACHE=0 only for intentional debugging or cache troubleshooting on DXVK 2.x or older."],
            )),
        ));
    }

    // 4. PROTON_DLSS_INDICATOR=1 leftover debug overlay (resolution.rs deduplicates any
    //    overlapping proton.unsupported_flag removal automatically).
    if proton_enabled(facts, PKey::DlssIndicator) {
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
    let has_nvidia_proprietary = facts.has_nvidia_proprietary;
    let has_mesa_gpu = facts.has_amd || facts.has_intel || facts.has_nvidia_nvk;
    let only_nvidia_proprietary = only_vendor(report, GpuVendor::Nvidia) && !facts.has_nvidia_nvk;

    if !has_nvidia_proprietary
        && !report.system.gpus.is_empty()
        && graphics_setting(facts, GKey::NvidiaCacheSize).is_some()
    {
        if facts.has_nvidia_nvk {
            finding.basis.push(
                "__GL_SHADER_DISK_CACHE_SIZE is set, but this host uses the open-source Nouveau/Mesa NVK driver rather than the proprietary NVIDIA driver."
                    .into(),
            );
        } else {
            finding.basis.push(
                "__GL_SHADER_DISK_CACHE_SIZE is set, but no NVIDIA GPU was detected on this host."
                    .into(),
            );
        }
        return Some(remove_env_action(
            "__GL_SHADER_DISK_CACHE_SIZE",
            location,
            "This shader-cache limit applies only to the NVIDIA proprietary driver.",
            &["Keep it only if you switch to the NVIDIA proprietary driver."],
        ));
    }

    if let Some(setting) = graphics_setting(facts, GKey::MesaCacheMaxSize) {
        if only_nvidia_proprietary {
            finding.basis.push(
                "MESA_SHADER_CACHE_MAX_SIZE is configured, but every detected GPU on this host uses the proprietary NVIDIA driver."
                    .into(),
            );
            return Some(remove_env_action(
                "MESA_SHADER_CACHE_MAX_SIZE",
                location,
                "This Mesa shader-cache variable has no effect on a proprietary NVIDIA-only host.",
                &["Keep it only if you also run this game on a Mesa GPU (AMD, Intel, or NVK)."],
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

    // Do not nag about Mesa cache size on hybrid laptops when targeting the NVIDIA proprietary dGPU,
    // or when PROTON_LOCAL_SHADER_CACHE=1 is already handling per-game shader caches on Windows games.
    if facts.is_hybrid_gpu && facts.nvidia_proprietary_dgpu_active {
        return None;
    }
    if is_windows(report) && proton_enabled(facts, PKey::LocalShaderCache) {
        return None;
    }

    if has_mesa_gpu && !only_nvidia_proprietary && !cache_disk_tight(report) {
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
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    let location = edit_location(report)?;
    let mut found: Vec<(&'static str, String)> = Vec::new();
    if (facts.has_amd || facts.radv_present || report.system.gpus.is_empty())
        && let Some(setting) = graphics_setting(facts, GKey::RadvDebug)
        && setting.resolved
        && let Some(val) = setting.value.as_deref().filter(|v| !v.is_empty())
    {
        finding.basis.push(format!(
            "RADV_DEBUG={val} is active in saved launch configuration."
        ));
        found.push(("RADV_DEBUG", val.to_owned()));
    }
    if is_windows(report)
        && let Some(setting) = graphics_setting(facts, GKey::DxvkHud)
        && setting.resolved
        && let Some(val) = setting
            .value
            .as_deref()
            .filter(|v| !v.is_empty() && *v != "0")
    {
        if facts.has_mangohud {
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
    let setting = graphics_setting(facts, GKey::AmdVulkanIcd)?;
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
                Some(&format!(
                    "Restore AMD_VULKAN_ICD={raw_val} in {location} to undo this change."
                )),
            ));
        }
        return Some(remove_env_action(
            "AMD_VULKAN_ICD",
            location,
            "Mesa RADV is the only AMD Vulkan driver installed here, so forcing AMD_VULKAN_ICD is unnecessary.",
            &[
                "Keep it only if you intentionally install another AMD Vulkan ICD alongside Mesa RADV (AMDVLK was discontinued upstream in 2025).",
            ],
        ));
    }

    let (instruction, rollback) = if uses_gsa_run(report) {
        (
            format!(
                "Set AMD_VULKAN_ICD=RADV in {location} (Tweaks tab → Apply). Existing global and per-game gsa-run settings stay intact."
            ),
            format!("Restore AMD_VULKAN_ICD={raw_val} in {location} to undo this change."),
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

/// Summary of a Gamescope invocation that enables a non-linear upscaling filter (`-F`) with
/// resolution scaling.
#[doc(hidden)]
pub fn gamescope_nvidia_upscale_summary(report: &AutomaticReport) -> Option<String> {
    use gsa_launch::gamescope_profile::{GamescopeFilter, GsaGamescopeConfig};
    for inv in &report.launch.chain.gamescope {
        let cfg = GsaGamescopeConfig::from_invocation(inv);
        let Some(filter) = cfg.upscaler_filter else {
            continue;
        };
        if !matches!(
            filter,
            GamescopeFilter::Fsr
                | GamescopeFilter::Nis
                | GamescopeFilter::Nearest
                | GamescopeFilter::Pixel
                | GamescopeFilter::Sgsr
        ) {
            continue;
        }
        let has_nested =
            cfg.nested_width.is_some_and(|w| w > 0) || cfg.nested_height.is_some_and(|h| h > 0);
        if !has_nested {
            continue;
        }
        let same_as_output = cfg.nested_width.is_some()
            && cfg.output_width.is_some()
            && cfg.nested_width == cfg.output_width
            && cfg.nested_height == cfg.output_height;
        // Note: Gamescope's `--immediate-flips` only enables tearing on async commits
        // (`cv_tearing_enabled`); it does not disable `commit->fifo` or pre-emptive upscaling
        // when a swapchain presents with `VK_PRESENT_MODE_FIFO_KHR`.
        if same_as_output {
            continue;
        }
        let filter_cli = filter.cli_value().unwrap_or("custom");
        return Some(
            match (
                cfg.nested_width,
                cfg.nested_height,
                cfg.output_width,
                cfg.output_height,
            ) {
                (Some(nw), Some(nh), Some(ow), Some(oh))
                    if nw > 0 && nh > 0 && ow > 0 && oh > 0 =>
                {
                    format!("Gamescope -F {filter_cli} ({nw}x{nh} to {ow}x{oh})")
                }
                (Some(nw), Some(nh), _, _) if nw > 0 && nh > 0 => {
                    format!("Gamescope -F {filter_cli} ({nw}x{nh} nested)")
                }
                _ => format!("Gamescope -F {filter_cli}"),
            },
        );
    }
    None
}

fn gamescope_wsi_disabled(context: &Context) -> bool {
    let env_int = |key: &str| {
        context.environment.get(key).and_then(|d| match d.value {
            Value::Integer(n) => Some(n),
            _ => None,
        })
    };
    env_int("ENABLE_GAMESCOPE_WSI") == Some(0) || env_int("DISABLE_GAMESCOPE_WSI") == Some(1)
}

fn vkd3d_present_mode(context: &Context) -> Option<&str> {
    context
        .environment
        .get("VKD3D_SWAPCHAIN_PRESENT_MODE")
        .and_then(|d| match &d.value {
            Value::Tokens(tokens) => tokens.first().map(String::as_str),
            _ => None,
        })
}

fn is_confirmed_opengl_only(report: &AutomaticReport) -> bool {
    use gsa_collect::{
        collection::Area,
        inspection::{Library, Symbol},
    };
    if report.launch.facts.features.graphics_api.value.is_some() {
        return false;
    }
    let search_truncated = report.evidence.coverage.iter().any(|g| {
        g.area == Area::Game
            && matches!(
                g.source.as_str(),
                "binary_search" | "binary_search_depth" | "binary_candidates"
            )
    });
    if search_truncated {
        return false;
    }
    let mut inspected = 0usize;
    let mut saw_opengl = false;
    let mut saw_vulkan_or_d3d = false;
    for binary in report
        .inspection
        .binaries
        .iter()
        .filter(|b| b.area == Area::Game && b.result.issue.is_none())
    {
        inspected += 1;
        if let Some(evidence) = &binary.result.evidence {
            if evidence.imported_libraries.contains(&Library::OpenGl) {
                saw_opengl = true;
            }
            if evidence.imported_libraries.iter().any(|lib| {
                matches!(
                    lib,
                    Library::Vulkan
                        | Library::D3d8
                        | Library::D3d9
                        | Library::D3d10
                        | Library::D3d11
                        | Library::D3d12
                        | Library::Dxgi
                )
            }) || evidence.imported_symbols.iter().any(|sym| {
                matches!(
                    sym,
                    Symbol::VkGetInstanceProcAddr
                        | Symbol::D3d11CreateDevice
                        | Symbol::D3d12CreateDevice
                        | Symbol::CreateDxgiFactory
                )
            }) {
                saw_vulkan_or_d3d = true;
            }
        }
    }
    inspected > 0 && saw_opengl && !saw_vulkan_or_d3d
}

fn saved_in_game_vsync(report: &AutomaticReport) -> Option<(bool, &'static str)> {
    use gsa_core::model::SettingValue;
    for key in [
        "unreal.saved_windows.bUseVSync",
        "unreal.saved_windows_no_editor.bUseVSync",
        "unreal.saved_linux.bUseVSync",
        "unreal.default.bUseVSync",
    ] {
        if let Some(SettingValue::Boolean(enabled)) =
            report.configuration.game_declarations.get(key)
        {
            return Some((
                *enabled,
                if *enabled {
                    "Unreal Engine GameUserSettings.ini enables VSync (bUseVSync=True)"
                } else {
                    "Unreal Engine GameUserSettings.ini disables VSync (bUseVSync=False)"
                },
            ));
        }
    }
    if let Some(SettingValue::Integer(v)) = report
        .configuration
        .game_declarations
        .get("cs2.saved.setting.mat_vsync")
    {
        return Some((
            *v > 0,
            if *v > 0 {
                "CS2 saved video config enables VSync (setting.mat_vsync=1)"
            } else {
                "CS2 saved video config disables VSync (setting.mat_vsync=0)"
            },
        ));
    }
    None
}

pub(super) fn eval_gamescope_nvidia_upscale_fifo(
    report: &AutomaticReport,
    context: &Context,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    use gsa_collect::collection::{
        pacing::{MangoFifoEffect, Selection, Source},
        vulkan_probe::VulkanDriverId,
    };

    if !facts.nvidia_dgpu_active {
        return None;
    }
    // Mesa NVK implements DRM syncobj OPAQUE_FD interop like RADV/ANV and does not hit #1662.
    let nvidia_vulkan_devices: Vec<_> = report
        .system
        .vulkan_devices
        .iter()
        .filter(|d| {
            d.vendor == GpuVendor::Nvidia
                || matches!(
                    d.driver_id,
                    VulkanDriverId::NvidiaProprietary | VulkanDriverId::MesaNvk
                )
        })
        .collect();
    if !nvidia_vulkan_devices.is_empty()
        && !nvidia_vulkan_devices
            .iter()
            .any(|d| d.driver_id == VulkanDriverId::NvidiaProprietary)
    {
        return None;
    }

    let location = edit_location(report)?;
    let gs_summary = gamescope_nvidia_upscale_summary(report)?;

    // Gamescope's `wlserver_surface_is_fifo()` is only ever set by `VK_LAYER_FROG_gamescope_wsi`
    // for Vulkan swapchains. Disabling Gamescope WSI, or rendering via OpenGL / WineD3D, cannot
    // enter the pre-emptive upscaling crash path.
    if gamescope_wsi_disabled(context) {
        return None;
    }
    let wined3d_active = proton_enabled(facts, PKey::UseWined3d);
    if wined3d_active || is_confirmed_opengl_only(report) {
        return None;
    }

    let mut confirmed_fifo: Option<&'static str> = None;

    let mango_active = facts.has_mangohud
        || report.configuration.pacing.iter().any(|layer| {
            layer.source == Source::MangoEnvironment
                && layer.selection == Selection::Configured
                && layer.issue.is_none()
        });
    if mango_active {
        match gsa_collect::collection::pacing::mango_vulkan_fifo_effect(
            &report.configuration.pacing,
        ) {
            Some(MangoFifoEffect::AvoidsFifo) => return None,
            Some(MangoFifoEffect::ForcesFifo) => {
                confirmed_fifo = Some("MangoHud is configured to force Vulkan FIFO (VSync)");
            }
            None => (),
        }
    }

    let native_vulkan = report.launch.facts.features.graphics_api.value
        == Some(gsa_core::model::GraphicsApi::Vulkan);
    let strictly_d3d12 = matches!(
        super::super::game_api::classify_d3d12(report, context),
        super::super::game_api::D3d12Evidence::Documented { .. }
            | super::super::game_api::D3d12Evidence::StaticPeD3d12 {
                multi_api: false,
                executable_imports: true,
                ..
            }
    );
    let dxvk_applicable = is_windows(report) && !native_vulkan && !strictly_d3d12;
    if dxvk_applicable
        && confirmed_fifo.is_none()
        && gsa_collect::collection::pacing::dxvk_sync_interval_disabled(
            &report.configuration.pacing,
        )
    {
        return None;
    }

    if let Some(mode) = vkd3d_present_mode(context) {
        if mode.eq_ignore_ascii_case("FIFO") {
            if is_windows(report) && !native_vulkan && confirmed_fifo.is_none() {
                confirmed_fifo = Some("VKD3D_SWAPCHAIN_PRESENT_MODE=FIFO forces Vulkan FIFO");
            }
        } else if strictly_d3d12 && confirmed_fifo.is_none() {
            // IMMEDIATE, MAILBOX, FIFO_RELAXED, and FIFO_LATEST_READY all avoid FIFO_KHR.
            return None;
        }
    }

    if confirmed_fifo.is_none()
        && let Some((vsync_on, detail)) = saved_in_game_vsync(report)
    {
        if !vsync_on {
            return None;
        }
        confirmed_fifo = Some(detail);
    }

    let existing_dxvk =
        gsa_collect::collection::pacing::active_dxvk_env_tokens(&report.configuration.pacing);
    let can_use_dxvk = dxvk_applicable && existing_dxvk.is_some();

    finding.basis.push(format!(
        "An NVIDIA proprietary Vulkan driver was detected with {gs_summary}."
    ));
    if let Some(fifo_detail) = confirmed_fifo {
        finding
            .basis
            .push(format!("Confirmed VSync (FIFO): {fifo_detail}."));
    } else {
        finding.basis.push(
            "In-game VSync state was not verified on disk; this crash only occurs if the game presents with VSync (FIFO) enabled."
                .into(),
        );
    }

    if strictly_d3d12 {
        let (instruction, rollback) = set_env_instruction(
            report,
            "VKD3D_SWAPCHAIN_PRESENT_MODE",
            "IMMEDIATE",
            location,
        );
        return Some(action(
            Operation::Set,
            "VKD3D_SWAPCHAIN_PRESENT_MODE",
            Some(Value::Tokens(vec!["IMMEDIATE".into()])),
            &instruction,
            &[
                "On NVIDIA, Gamescope pre-emptive upscaling with non-default -F filters crashes gamescope-wl only when a Vulkan swapchain presents with strict VSync (VK_PRESENT_MODE_FIFO_KHR).",
                "Alternatives: set VKD3D_SWAPCHAIN_PRESENT_MODE=MAILBOX, disable VSync inside the game's video settings, or set Gamescope Upscaler filter (-F) to Off (default).",
                "If this game already runs with in-game VSync off and launches cleanly under Gamescope, you can safely Ignore this recommendation.",
            ],
            Some(&rollback),
        ));
    }

    if can_use_dxvk {
        let mut tokens: Vec<String> = existing_dxvk
            .unwrap_or_default()
            .into_iter()
            .filter(|t| !t.starts_with("dxgi.syncInterval="))
            .collect();
        tokens.push("dxgi.syncInterval=0".into());
        let joined = tokens.join(";");
        let (instruction, rollback) = set_env_instruction(report, "DXVK_CONFIG", &joined, location);
        return Some(action(
            Operation::Set,
            "DXVK_CONFIG",
            Some(Value::Tokens(tokens)),
            &instruction,
            &[
                "On NVIDIA, Gamescope pre-emptive upscaling with non-default -F filters crashes gamescope-wl only when a Vulkan swapchain presents with strict VSync (VK_PRESENT_MODE_FIFO_KHR).",
                "Alternatives: disable VSync inside the game's video settings, or set Gamescope Upscaler filter (-F) to Off (default).",
                "If this game already runs with in-game VSync off and launches cleanly under Gamescope, you can safely Ignore this recommendation.",
            ],
            Some(&rollback),
        ));
    }

    let instruction = if uses_gsa_run(report) {
        "Disable VSync inside the game's video settings, or open the Gamescope tab and set Upscaler filter (-F) to Off (default) so Gamescope uses linear scaling without triggering the NVIDIA pre-emptive upscaling crash."
    } else {
        "Disable VSync inside the game's video settings, or remove the -F upscaler filter flag from your Gamescope launch options so Gamescope uses default linear scaling on NVIDIA."
    };
    Some(action(
        Operation::Set,
        "gamescope.upscaler_filter",
        None,
        instruction,
        &[
            "On NVIDIA, Gamescope pre-emptive upscaling with non-default -F filters crashes gamescope-wl only when a Vulkan swapchain presents with strict VSync (VK_PRESENT_MODE_FIFO_KHR).",
            "Native Vulkan games should disable in-game VSync (or use Mailbox/Immediate) or leave Gamescope Upscaler filter (-F) on Off (default).",
            "If this game already runs with in-game VSync off and launches cleanly under Gamescope, you can safely Ignore this recommendation.",
        ],
        Some(
            "Re-enable in-game VSync or restore your Gamescope -F filter setting to undo this change.",
        ),
    ))
}

pub(super) fn eval_launcher_dxvk_vkd3d_disabled_many(
    report: &AutomaticReport,
    context: &Context,
    facts: &FactView<'_>,
    rule: &super::super::catalog::Rule,
    catalog: &Catalog,
) -> Vec<(Finding, Option<Action>)> {
    use super::super::game_api::{D3d12Evidence, classify_d3d12};
    use gsa_collect::inspection::Symbol;
    use gsa_core::model::{GraphicsApi, SettingValue};

    let mut results = Vec::new();
    if !is_windows(report)
        || proton_enabled(facts, PKey::UseWined3d)
        || proton_enabled(facts, PKey::UseWined3d11)
        || matches!(
            gsa_collect::collection::renderer::wined3d(report),
            gsa_collect::collection::renderer::Wined3d::Requested(_)
        )
    {
        return results;
    }

    let trailing_dx11 = report.launch.chain.trailing_args.iter().any(|a| {
        matches!(
            a.to_ascii_lowercase().as_str(),
            "-dx11" | "-d3d11" | "-force-d3d11"
        )
    });
    let confirmed_d3d9_11 = trailing_dx11
        || report.launch.facts.features.graphics_api.value == Some(GraphicsApi::D3d11)
        || report.inspection.binaries.iter().any(|b| {
            b.area == Area::Game
                && b.result.issue.is_none()
                && b.result.evidence.as_ref().is_some_and(|e| {
                    e.imported_libraries
                        .iter()
                        .any(|l| matches!(l, Library::D3d9 | Library::D3d10 | Library::D3d11))
                        || e.imported_symbols.contains(&Symbol::D3d11CreateDevice)
                })
        });
    let confirmed_d3d12 = matches!(
        classify_d3d12(report, context),
        D3d12Evidence::Documented { .. } | D3d12Evidence::StaticPeD3d12 { .. }
    );

    let (dxvk_key, dxvk_loc, vkd3d_key, vkd3d_loc) = match report.integration.launcher {
        Launcher::Heroic => (
            "heroic.autoInstallDxvk",
            "Heroic → Game settings → Wine → Auto Install/Update DXVK",
            "heroic.autoInstallVkd3d",
            "Heroic → Game settings → Wine → Auto Install/Update VKD3D",
        ),
        Launcher::Bottles => (
            "bottles.dxvk",
            "Bottles → Bottle Preferences → DXVK",
            "bottles.vkd3d",
            "Bottles → Bottle Preferences → VKD3D",
        ),
        Launcher::Lutris => (
            "lutris.wine.dxvk",
            "Lutris → Configure game → Runner options → Enable DXVK",
            "lutris.wine.vkd3d",
            "Lutris → Configure game → Runner options → Enable VKD3D",
        ),
        _ => return results,
    };

    let dxvk_disabled = report.configuration.tools.get(dxvk_key)
        == Some(&SettingValue::Boolean(false))
        || (report.integration.launcher == Launcher::Lutris
            && report
                .launch
                .launcher_configuration
                .as_ref()
                .and_then(|lc| lc.wine.as_ref())
                .and_then(|w| w.dxvk.as_ref())
                .and_then(|s| s.value)
                == Some(false));
    if confirmed_d3d9_11 && dxvk_disabled {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        finding.basis.push(format!(
            "Confirmed Direct3D 9-11 Windows game, but {dxvk_key} is explicitly disabled (false)."
        ));
        let act = action(
            Operation::Set,
            dxvk_key,
            Some(Value::Boolean(true)),
            &format!(
                "Enable DXVK in {dxvk_loc} so Direct3D 9-11 rendering translates via Vulkan instead of falling back to slow WineD3D OpenGL."
            ),
            &[
                "Keep DXVK disabled only if this title specifically requires WineD3D OpenGL to avoid a rendering bug.",
            ],
            Some(&format!("Disable DXVK again in {dxvk_loc} to undo.")),
        );
        results.push((finding, Some(act)));
    }

    let vkd3d_disabled = report.configuration.tools.get(vkd3d_key)
        == Some(&SettingValue::Boolean(false))
        || (report.integration.launcher == Launcher::Lutris
            && report
                .launch
                .launcher_configuration
                .as_ref()
                .and_then(|lc| lc.wine.as_ref())
                .and_then(|w| w.vkd3d.as_ref())
                .and_then(|s| s.value)
                == Some(false));
    if confirmed_d3d12 && vkd3d_disabled {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        finding.basis.push(format!(
            "Confirmed Direct3D 12 Windows game, but {vkd3d_key} is explicitly disabled (false)."
        ));
        let act = action(
            Operation::Set,
            vkd3d_key,
            Some(Value::Boolean(true)),
            &format!(
                "Enable VKD3D-Proton in {vkd3d_loc} so Direct3D 12 translates to Vulkan instead of failing at launch."
            ),
            &[
                "Direct3D 12 titles require VKD3D-Proton unless launched with a different API flag such as -dx11.",
            ],
            Some(&format!("Disable VKD3D again in {vkd3d_loc} to undo.")),
        );
        results.push((finding, Some(act)));
    }

    results
}

pub(super) fn eval_launcher_nvapi_disabled(
    report: &AutomaticReport,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    use gsa_core::model::SettingValue;
    if !is_windows(report) || !facts.nvidia_proprietary_dgpu_active {
        return None;
    }
    let all_pre_rtx = !report.system.gpus.is_empty()
        && report
            .system
            .gpus
            .iter()
            .filter(|g| g.vendor == GpuVendor::Nvidia)
            .all(|g| {
                u16::from_str_radix(g.pci_device.trim_start_matches("0x"), 16).is_ok_and(
                    |id| matches!(id, 0x1f80..=0x1fff | 0x2180..=0x21ff | 0x0600..=0x1dff),
                )
            });
    if all_pre_rtx {
        return None;
    }
    let has_dlss_or_streamline = has_game_role(report, "dlss_component")
        || has_game_role(report, "streamline_component")
        || report.inspection.binaries.iter().any(|b| {
            b.area == Area::Game
                && b.result.issue.is_none()
                && b.result.evidence.as_ref().is_some_and(|e| {
                    e.imported_libraries
                        .iter()
                        .any(|l| matches!(l, Library::Nvngx | Library::Streamline | Library::Nvapi))
                })
        });
    if !has_dlss_or_streamline {
        return None;
    }
    let protonfix_disables_nvapi = report.runner.local_protonfixes.iter().any(|fix| {
        fix.source_kind == gsa_collect::collection::protonfixes::SOURCE_SELECTED_RUNNER
            && fix.workarounds.flags.iter().any(|f| f == "disable_nvapi")
    });
    if protonfix_disables_nvapi {
        return None;
    }

    let (tool_key, ui_loc) = match report.integration.launcher {
        Launcher::Heroic => (
            "heroic.autoInstallNvapi",
            "Heroic → Game settings → Wine → Auto Install/Update DXVK-NVAPI",
        ),
        Launcher::Bottles => (
            "bottles.nvapi",
            "Bottles → Bottle Preferences → DLSS / NVAPI",
        ),
        Launcher::Lutris => (
            "lutris.wine.nvapi",
            "Lutris → Configure game → Runner options → Enable DXVK-NVAPI",
        ),
        _ => return None,
    };
    if report.configuration.tools.get(tool_key) != Some(&SettingValue::Boolean(false)) {
        return None;
    }
    finding.basis.push(format!(
        "Proprietary NVIDIA RTX GPU and bundled DLSS/Streamline libraries were detected, while {tool_key} is disabled (false)."
    ));
    Some(action(
        Operation::Set,
        tool_key,
        Some(Value::Boolean(true)),
        &format!(
            "Enable DXVK-NVAPI in {ui_loc} so NVIDIA DLSS and Reflex are exposed to this game."
        ),
        &[
            "Keep NVAPI disabled only if you specifically disabled it to work around a crash in this title.",
        ],
        Some(&format!("Disable {tool_key} again in {ui_loc} to undo.")),
    ))
}

pub(super) fn eval_vkd3d_dxr_unsupported(
    report: &AutomaticReport,
    context: &Context,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    use gsa_collect::collection::{
        capabilities::selected_gpu_vendor, vulkan_probe::ExtendedVulkanExtension,
    };
    if !is_windows(report) {
        return None;
    }
    let tokens: Vec<String> = match context.environment.get("VKD3D_CONFIG") {
        Some(decl) => match &decl.value {
            Value::Tokens(t) => t.clone(),
            _ => Vec::new(),
        },
        None => graphics_setting(facts, GKey::Vkd3dConfig)
            .and_then(|s| s.value.as_deref())
            .map(|raw| {
                raw.split(',')
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
    };
    let dxr_tokens: Vec<&str> = tokens
        .iter()
        .map(String::as_str)
        .filter(|t| matches!(*t, "dxr" | "dxr11" | "dxr12"))
        .collect();
    if dxr_tokens.is_empty() {
        return None;
    }

    let hw_ext: Vec<_> = report
        .system
        .telemetry
        .as_ref()
        .map(|t| {
            let all_hw: Vec<_> = t
                .extended_vulkan
                .iter()
                .filter(|d| d.device.is_hardware())
                .collect();
            if let Some(vendor) = selected_gpu_vendor(report) {
                let matching: Vec<_> = all_hw
                    .iter()
                    .copied()
                    .filter(|d| d.device.vendor == vendor)
                    .collect();
                if !matching.is_empty() {
                    return matching;
                }
            }
            all_hw
        })
        .unwrap_or_default();
    if hw_ext.is_empty() {
        return None;
    }
    let supports_rt = hw_ext.iter().any(|d| {
        d.extended_extensions
            .contains(&ExtendedVulkanExtension::KhrRayTracingPipeline)
            && d.extended_extensions
                .contains(&ExtendedVulkanExtension::KhrAccelerationStructure)
    });
    if supports_rt {
        return None;
    }
    let dxr_list = dxr_tokens.join(", ");
    finding.basis.push(format!(
        "VKD3D_CONFIG enables DXR ({dxr_list}), but probed Vulkan hardware lacks VK_KHR_ray_tracing_pipeline / VK_KHR_acceleration_structure."
    ));
    let remaining: Vec<String> = tokens
        .iter()
        .filter(|t| !matches!(t.as_str(), "dxr" | "dxr11" | "dxr12"))
        .cloned()
        .collect();
    let Some(location) = edit_location(report) else {
        return Some(action(
            Operation::Trial,
            "VKD3D_CONFIG",
            None,
            &format!(
                "Remove {dxr_list} from VKD3D_CONFIG because your Vulkan driver does not expose hardware ray-tracing extensions."
            ),
            &[
                "Only enable DXR tokens on GPUs and drivers exposing VK_KHR_ray_tracing_pipeline and VK_KHR_acceleration_structure.",
            ],
            None,
        ));
    };
    if remaining.is_empty() {
        Some(remove_env_action(
            "VKD3D_CONFIG",
            location,
            &format!(
                "Your Vulkan driver does not advertise VK_KHR_ray_tracing_pipeline / VK_KHR_acceleration_structure required for VKD3D_CONFIG={dxr_list}."
            ),
            &[
                "Keep DXR tokens only if a different GPU/driver with hardware ray tracing is selected.",
            ],
        ))
    } else {
        let joined = remaining.join(",");
        let (instruction, rollback) =
            set_env_instruction(report, "VKD3D_CONFIG", &joined, location);
        Some(action(
            Operation::Set,
            "VKD3D_CONFIG",
            Some(Value::Tokens(remaining)),
            &instruction,
            &["Removes unsupported DXR tokens while preserving your other VKD3D_CONFIG options."],
            Some(&rollback),
        ))
    }
}

pub(super) fn eval_proton_no_d3d11_on_d3d11_only(
    report: &AutomaticReport,
    context: &Context,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    use gsa_collect::inspection::Symbol;
    if !is_windows(report)
        || !proton_enabled(facts, PKey::NoD3d11)
        || !game_binary_scan_complete(report)
    {
        return None;
    }
    if super::super::graphics::d3d12_requirement(report, context).is_some()
        || report.launch.chain.trailing_args.iter().any(|a| {
            matches!(
                a.to_ascii_lowercase().as_str(),
                "-dx12" | "-d3d12" | "-force-d3d12" | "-vulkan" | "-force-vulkan"
            )
        })
    {
        return None;
    }
    let mut saw_d3d11 = false;
    let mut saw_other_api = false;
    for b in report
        .inspection
        .binaries
        .iter()
        .filter(|b| b.area == Area::Game && b.result.issue.is_none())
    {
        if b.role == "d3d12_component" {
            saw_other_api = true;
        }
        if let Some(ev) = &b.result.evidence {
            if ev.imported_libraries.contains(&Library::D3d11)
                || ev.imported_symbols.contains(&Symbol::D3d11CreateDevice)
            {
                saw_d3d11 = true;
            }
            if ev.imported_libraries.iter().any(|l| {
                matches!(
                    l,
                    Library::D3d12
                        | Library::Vulkan
                        | Library::OpenGl
                        | Library::D3d9
                        | Library::D3d8
                )
            }) || ev
                .imported_symbols
                .iter()
                .any(|s| matches!(s, Symbol::D3d12CreateDevice | Symbol::VkGetInstanceProcAddr))
            {
                saw_other_api = true;
            }
        }
    }
    if !saw_d3d11 || saw_other_api {
        return None;
    }
    finding.basis.push(
        "PROTON_NO_D3D11=1 is set, while completed PE inspection found only Direct3D 11 imports and no Direct3D 12, Vulkan, or OpenGL fallback."
            .into(),
    );
    let Some(location) = edit_location(report) else {
        return Some(action(
            Operation::Trial,
            "PROTON_NO_D3D11",
            None,
            "Remove PROTON_NO_D3D11=1 because this title only imports Direct3D 11 and has no alternate renderer to fall back to.",
            &[
                "PROTON_NO_D3D11=1 is only useful for multi-API games that should fall back to Direct3D 12 or Vulkan.",
            ],
            None,
        ));
    };
    Some(remove_env_action(
        "PROTON_NO_D3D11",
        location,
        "PROTON_NO_D3D11=1 disables Direct3D 11 on a Direct3D 11-only binary and prevents rendering.",
        &[
            "Keep PROTON_NO_D3D11=1 only if an alternate launcher argument or plugin selects another graphics API.",
        ],
    ))
}

pub(super) fn eval_gpu_rebar_and_pcie_many(
    report: &AutomaticReport,
    context: &Context,
    rule: &super::super::catalog::Rule,
    catalog: &Catalog,
) -> Vec<(Finding, Option<Action>)> {
    let mut results = Vec::new();
    let Some(telemetry) = report.system.telemetry.as_ref() else {
        return results;
    };
    let rebar_disabled_gpus: Vec<_> = telemetry
        .gpu_pci_health
        .iter()
        .filter(|g| g.rebar_enabled == Some(false))
        .collect();
    if !rebar_disabled_gpus.is_empty() {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        let desc: Vec<String> = rebar_disabled_gpus
            .iter()
            .map(|g| {
                let mib = g.vram_bar_bytes.unwrap_or(0) / (1024 * 1024);
                format!("{:?} {} ({mib} MiB BAR1)", g.vendor, g.pci_device)
            })
            .collect();
        finding.basis.push(format!(
            "GPU PCI resource BAR1 is <= 256 MiB (Resizable BAR disabled): {}.",
            desc.join(", ")
        ));
        let act = action(
            Operation::Trial,
            "gpu.rebar",
            None,
            "Enable Above 4G Decoding and Resizable BAR (ReBAR) in your motherboard BIOS/UEFI so Direct3D 12 / VKD3D-Proton and modern titles can map full VRAM directly.",
            &[
                "Applies to discrete GPUs supporting Resizable BAR; integrated GPUs sharing system RAM may normally report a 256 MiB BAR.",
            ],
            Some(
                "Disable Resizable BAR in BIOS/UEFI if an older OS or motherboard firmware exhibits boot issues.",
            ),
        );
        results.push((finding, Some(act)));
    }

    let narrow_link_gpus: Vec<_> = telemetry
        .gpu_pci_health
        .iter()
        .filter(|g| {
            matches!(
                (g.current_link_width, g.max_link_width),
                (Some(cur), Some(max)) if cur > 0 && max > 0 && cur < max
            )
        })
        .collect();
    if !narrow_link_gpus.is_empty() {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        let desc: Vec<String> = narrow_link_gpus
            .iter()
            .filter_map(|g| {
                Some(format!(
                    "{:?} {} (x{} vs max x{})",
                    g.vendor, g.pci_device, g.current_link_width?, g.max_link_width?
                ))
            })
            .collect();
        finding.basis.push(format!(
            "GPU PCIe link width is running narrower than its maximum capability: {}.",
            desc.join(", ")
        ));
        let act = action(
            Operation::Trial,
            "gpu.pcie_link_width",
            None,
            "Check that your discrete GPU is seated in the primary motherboard x16 PCIe slot and not sharing PCIe lanes with an M.2/secondary slot or passive riser.",
            &[
                "Narrower PCIe lane widths (for example x4 or x8 instead of x16) can bottleneck texture streaming and ReBAR transfers.",
            ],
            None,
        );
        results.push((finding, Some(act)));
    }

    results
}

pub(super) fn eval_nvidia_module_health_many(
    report: &AutomaticReport,
    context: &Context,
    facts: &FactView<'_>,
    rule: &super::super::catalog::Rule,
    catalog: &Catalog,
) -> Vec<(Finding, Option<Action>)> {
    use gsa_collect::collection::host_health::NvidiaKernelModuleKind;
    let mut results = Vec::new();
    if !facts.has_nvidia_proprietary {
        return results;
    }
    let Some(nv) = report
        .system
        .telemetry
        .as_ref()
        .and_then(|t| t.nvidia_module_health.as_ref())
    else {
        return results;
    };

    if nv.modeset == Some(false)
        && (report.system.session.as_deref() == Some("wayland") || facts.has_gamescope)
    {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        finding
            .basis
            .push("nvidia_drm.modeset=N while running Wayland or Gamescope.".into());
        results.push((
            finding,
            Some(action(
                Operation::Trial,
                "nvidia_drm.modeset",
                None,
                "Enable DRM kernel modesetting by adding `nvidia_drm.modeset=1` to your kernel command line or modprobe.d configuration and rebooting.",
                &["Wayland compositors and Gamescope require nvidia_drm.modeset=1 for hardware presentation and explicit sync."],
                Some("Remove `nvidia_drm.modeset=1` from your bootloader/modprobe config to undo."),
            )),
        ));
    }

    if nv.preserve_video_memory_allocations == Some(0) {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        finding.basis.push(
            "NVIDIA kernel parameter PreserveVideoMemoryAllocations=0 was read from /proc/driver/nvidia/params."
                .into(),
        );
        results.push((
            finding,
            Some(action(
                Operation::Trial,
                "nvidia.preserve_vram",
                None,
                "Set `options nvidia NVreg_PreserveVideoMemoryAllocations=1` in `/etc/modprobe.d/` and enable `nvidia-suspend.service`, `nvidia-hibernate.service`, and `nvidia-resume.service`.",
                &["Prevents VRAM corruption, black screens, and Vulkan device losses after system suspend/resume."],
                Some("Remove the modprobe option to restore driver defaults."),
            )),
        ));
    }

    let driver_560_plus = report.system.gpus.iter().any(|g| {
        g.vendor == GpuVendor::Nvidia
            && g.driver_version
                .as_deref()
                .and_then(|v| v.split('.').next()?.parse::<u32>().ok())
                .is_some_and(|major| major >= 560)
    });
    let has_rtx20_plus = report.system.gpus.iter().any(|g| {
        g.vendor == GpuVendor::Nvidia
            && u16::from_str_radix(g.pci_device.trim_start_matches("0x"), 16)
                .is_ok_and(|id| matches!(id, 0x1e00..=0x1f7f | 0x2200..=0x28ff | 0x2b00..=0x2fff))
    });
    let has_pre_rtx = report.system.gpus.iter().any(|g| {
        g.vendor == GpuVendor::Nvidia
            && u16::from_str_radix(g.pci_device.trim_start_matches("0x"), 16)
                .is_ok_and(|id| matches!(id, 0x1f80..=0x1fff | 0x2180..=0x21ff | 0x0600..=0x1dff))
    });
    if nv.module_kind == Some(NvidiaKernelModuleKind::Proprietary)
        && driver_560_plus
        && has_rtx20_plus
        && !has_pre_rtx
    {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        finding.basis.push(
            "NVIDIA proprietary kernel module is loaded on a Turing/RTX 20+ GPU with driver 560+."
                .into(),
        );
        results.push((
            finding,
            Some(action(
                Operation::Trial,
                "nvidia.open_kernel_module",
                None,
                "Consider switching to NVIDIA's open GPU kernel modules (`nvidia-open`) if supported by your distribution; NVIDIA 560+ recommends the open module for Turing (RTX 20 / GTX 16) and newer GPUs.",
                &["Keep the proprietary module only if a specific hardware quirk on your system requires it."],
                None,
            )),
        ));
    }

    results
}

pub(super) fn eval_amd_dpm_low(
    report: &AutomaticReport,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    use gsa_collect::collection::host_health::AmdDpmPerformanceLevel;
    if !facts.has_amd && !report.system.gpus.is_empty() {
        return None;
    }
    let level = report
        .system
        .telemetry
        .as_ref()
        .and_then(|t| t.amd_dpm_performance_level)?;
    if level != AmdDpmPerformanceLevel::Low {
        return None;
    }
    finding
        .basis
        .push("AMD GPU sysfs power_dpm_force_performance_level is currently set to `low`.".into());
    Some(action(
        Operation::Trial,
        "amdgpu.power_dpm_force_performance_level",
        None,
        "Reset `/sys/class/drm/card*/device/power_dpm_force_performance_level` to `auto` (for example via CoreCtrl, LACT, or udev rules) so the GPU can boost above minimum clocks.",
        &["Forcing DPM `low` pins GPU shader and memory clocks to idle frequencies during gaming."],
        Some("Re-apply `low` only for deliberate battery-saving profiles."),
    ))
}

pub(super) fn eval_vrr_not_capable(
    report: &AutomaticReport,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    if facts.has_nvidia || (!facts.has_amd && !facts.has_intel) {
        return None;
    }
    let adaptive_sync_requested = report
        .launch
        .chain
        .gamescope
        .iter()
        .any(|g| g.flags.iter().any(|f| f == "--adaptive-sync" || f == "-A"));
    if !adaptive_sync_requested {
        return None;
    }
    let disp = report
        .system
        .telemetry
        .as_ref()
        .and_then(|t| t.displays.as_ref())?;
    if disp.connected_count == 0 || disp.vrr_capable != Some(false) {
        return None;
    }
    finding.basis.push(
        "Gamescope --adaptive-sync is requested, while connected AMD/Intel DRM outputs report vrr_capable=0."
            .into(),
    );
    Some(action(
        Operation::Trial,
        "display.vrr_capable",
        None,
        "Verify FreeSync / Adaptive Sync is enabled in your monitor OSD and desktop compositor, or remove `--adaptive-sync` from Gamescope if this display lacks VRR support.",
        &[
            "vrr_capable sysfs reporting is checked for AMD and Intel DRM connectors (NVIDIA does not reliably expose vrr_capable in sysfs).",
        ],
        None,
    ))
}

pub(super) fn eval_smooth_motion_dlss_fg_conflict(
    report: &AutomaticReport,
    context: &Context,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    if !is_windows(report) {
        return None;
    }
    let smooth_motion_on = context
        .environment
        .get("NVPRESENT_ENABLE_SMOOTH_MOTION")
        .is_some_and(|d| match &d.value {
            Value::Integer(n) => *n != 0,
            Value::Boolean(b) => *b,
            Value::Tokens(t) => t.iter().any(|v| !v.is_empty() && v != "0"),
            _ => false,
        });
    if !smooth_motion_on {
        return None;
    }
    let dlss_fg_enabled = gsa_collect::collection::cyberpunk::saved(report)
        .is_some_and(|s| s.mode == gsa_collect::collection::cyberpunk::Mode::Dlss)
        || report
            .configuration
            .game_declarations
            .get("bodycam.saved.allow_dlssg_swapchain")
            == Some(&gsa_core::model::SettingValue::Boolean(true))
        || ((facts.nvidia_proprietary_dgpu_active
            || has_game_role(report, "dlss_component")
            || has_game_role(report, "streamline_component"))
            && (report
                .configuration
                .game_declarations
                .get("space_marine_2.saved.frame_generation_enabled")
                == Some(&gsa_core::model::SettingValue::Boolean(true))
                || report
                    .launch
                    .facts
                    .features
                    .saved_frame_generation_enabled
                    .as_ref()
                    .is_some_and(|f| f.value == Some(true))));
    if !dlss_fg_enabled {
        return None;
    }
    finding.basis.push(
        "NVPRESENT_ENABLE_SMOOTH_MOTION=1 is enabled alongside saved in-game DLSS Frame Generation."
            .into(),
    );
    let Some(location) = edit_location(report) else {
        return Some(action(
            Operation::Trial,
            "NVPRESENT_ENABLE_SMOOTH_MOTION",
            None,
            "Remove NVPRESENT_ENABLE_SMOOTH_MOTION=1 (or turn off in-game DLSS Frame Generation) so driver-level Smooth Motion and in-game frame generation do not stack.",
            &[
                "Combining NVIDIA Smooth Motion with in-game DLSS Frame Generation doubles frame interpolation artifacts and latency.",
            ],
            None,
        ));
    };
    Some(remove_env_action(
        "NVPRESENT_ENABLE_SMOOTH_MOTION",
        location,
        "NVIDIA Smooth Motion (NVPRESENT_ENABLE_SMOOTH_MOTION=1) should not be combined with in-game DLSS Frame Generation.",
        &[
            "Keep NVPRESENT_ENABLE_SMOOTH_MOTION=1 only if you disable DLSS Frame Generation inside the game's graphics settings.",
        ],
    ))
}

struct GamescopeDoubleUpscaleInfo {
    summary: String,
    output_res: Option<(u32, u32)>,
    explicit_spatial_filter: Option<&'static str>,
}

fn inspect_gamescope_resolution_upscale(
    report: &AutomaticReport,
) -> Option<GamescopeDoubleUpscaleInfo> {
    use gsa_launch::gamescope_profile::{GamescopeFilter, GsaGamescopeConfig};

    for inv in &report.launch.chain.gamescope {
        let cfg = GsaGamescopeConfig::from_invocation(inv);
        // Respect explicit retro integer/pixel-art filters.
        if matches!(
            cfg.upscaler_filter,
            Some(GamescopeFilter::Nearest | GamescopeFilter::Pixel)
        ) {
            continue;
        }
        let explicit_spatial_filter = match cfg.upscaler_filter {
            Some(GamescopeFilter::Fsr) => Some("fsr"),
            Some(GamescopeFilter::Nis) => Some("nis"),
            Some(GamescopeFilter::Sgsr) => Some("sgsr"),
            _ => None,
        };
        let nested = match (cfg.nested_width, cfg.nested_height) {
            (Some(nw), Some(nh)) if nw > 0 && nh > 0 => Some((nw, nh)),
            _ => None,
        };
        let output = match (cfg.output_width, cfg.output_height) {
            (Some(ow), Some(oh)) if ow > 0 && oh > 0 => Some((ow, oh)),
            _ => None,
        };

        let upscaling = match (nested, output) {
            // Strictly lower nested resolution than output (ignore equal or supersampling).
            (Some((nw, nh)), Some((ow, oh))) => nw < ow || nh < oh,
            // Without explicit -W/-H, only flag when an explicit spatial upscaler (-F fsr/nis/sgsr)
            // is configured alongside a nested resolution.
            (Some(_), None) => explicit_spatial_filter.is_some(),
            _ => false,
        };
        if !upscaling {
            continue;
        }

        let summary = match (explicit_spatial_filter, nested, output) {
            (Some(f), Some((nw, nh)), Some((ow, oh))) => {
                format!("Gamescope -F {f} ({nw}x{nh} to {ow}x{oh})")
            }
            (Some(f), Some((nw, nh)), None) => {
                format!("Gamescope -F {f} ({nw}x{nh} nested)")
            }
            (None, Some((nw, nh)), Some((ow, oh))) => {
                format!("Gamescope {nw}x{nh} to {ow}x{oh}")
            }
            _ => "Gamescope resolution scaling".into(),
        };
        return Some(GamescopeDoubleUpscaleInfo {
            summary,
            output_res: output,
            explicit_spatial_filter,
        });
    }
    None
}

/// Summary of a Gamescope invocation that upscales a lower nested resolution to a higher output.
#[doc(hidden)]
pub fn gamescope_double_upscaling_summary(report: &AutomaticReport) -> Option<String> {
    inspect_gamescope_resolution_upscale(report).map(|info| info.summary)
}

/// Active explicit spatial upscaler filter (`fsr`, `nis`, `sgsr`) on a Gamescope double-upscaling
/// invocation, if any.
#[doc(hidden)]
pub fn gamescope_double_upscaling_filter(report: &AutomaticReport) -> Option<&'static str> {
    inspect_gamescope_resolution_upscale(report).and_then(|info| info.explicit_spatial_filter)
}

fn format_upscaler_list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [a] => (*a).to_owned(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
    }
}

pub(super) fn eval_gamescope_double_upscaling(
    report: &AutomaticReport,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    let gs = inspect_gamescope_resolution_upscale(report)?;

    let mut upscalers: Vec<&'static str> = Vec::new();
    let has_dlss = (has_game_role(report, "dlss_component")
        || has_game_role(report, "streamline_component"))
        && facts.nvidia_dgpu_active;
    if has_dlss {
        upscalers.push("DLSS");
    }
    if has_game_role(report, "fsr31_component") || has_game_role(report, "fsr_component") {
        upscalers.push("FSR");
    }
    if has_game_role(report, "xess_component") {
        upscalers.push("XeSS");
    }
    if upscalers.is_empty() {
        return None;
    }

    let upscaler_list = format_upscaler_list(&upscalers);
    finding
        .basis
        .push(format!("Gamescope scaling configured: {}.", gs.summary));
    finding.basis.push(format!(
        "Game installation includes built-in temporal upscaler support ({upscaler_list})."
    ));
    if let Some(filter) = gs.explicit_spatial_filter {
        finding.basis.push(format!(
            "Explicit spatial filter (-F {filter}) adds a second scaling shader pass after the game renders."
        ));
    } else {
        finding.basis.push(
            "Lower nested resolution adds a second bilinear scaling pass after the game renders, softening the image and HUD."
                .into(),
        );
    }

    let target_res = gs
        .output_res
        .map(|(ow, oh)| format!("{ow}x{oh}"))
        .unwrap_or_else(|| "your display resolution".into());

    let instruction = if uses_gsa_run(report) {
        format!(
            "Open the Gamescope tab, set Game resolution (-w x -h) to match Display resolution ({target_res}) or leave it blank, set Upscaler filter (-F) to Off, and select your preferred {upscaler_list} quality preset inside the game."
        )
    } else {
        format!(
            "Set Gamescope -w/-h to match -W/-H ({target_res}) (or remove -w/-h and -F) in your launch options, and let the game's built-in {upscaler_list} handle upscaling in a single pass."
        )
    };

    let caveat = if let Some(filter) = gs.explicit_spatial_filter {
        format!(
            "Stacking Gamescope -F {filter} on top of in-game {upscaler_list} double-upscales every frame, costing extra GPU frame time and degrading text/HUD clarity."
        )
    } else {
        format!(
            "Running a lower nested resolution in Gamescope alongside in-game {upscaler_list} double-upscales every frame with bilinear softness; single-pass temporal upscaling to {target_res} is sharper and avoids redundant scaling."
        )
    };

    Some(action(
        Operation::Trial,
        "gamescope.resolution_scaling",
        None,
        &instruction,
        &[
            &caveat,
            "Keep Gamescope resolution scaling only if this title's built-in upscaler is broken or does not scale HUD elements cleanly at native resolution.",
        ],
        Some(
            "Restore your lower nested resolution (-w/-h) or Gamescope -F filter if you prefer Gamescope scaling for this title.",
        ),
    ))
}
