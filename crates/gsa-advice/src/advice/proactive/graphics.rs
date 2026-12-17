use super::super::{catalog::Catalog, facts::FactView};
use super::*;

const NVIDIA_BOUNDED_CACHE_SIZE: &str = "12884901888"; // 12 GiB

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
        if !size_configured && !skip_cleanup_enabled && !local_cache_enabled {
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

    // 2. DXVK_ASYNC=1 is ignored by upstream DXVK 2.x/3.x (GPL).
    if major.is_some_and(|m| m >= 2)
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

    if has_mesa_gpu && !only_nvidia_proprietary {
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
