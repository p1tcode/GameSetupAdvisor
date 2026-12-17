use super::super::{catalog::Catalog, facts::FactView};
use super::*;

const NVIDIA_BOUNDED_CACHE_SIZE: &str = "12884901888"; // 12 GiB

fn nvidia_only_unused_amd_vars(
    report: &AutomaticReport,
    facts: &FactView<'_>,
) -> Vec<&'static str> {
    if !only_vendor(report, GpuVendor::Nvidia) {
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
    let has_nvidia = facts.has_nvidia;

    // 1. Flag NVIDIA cache flag on non-NVIDIA host.
    if !has_nvidia
        && !report.system.gpus.is_empty()
        && graphics_setting(facts, GKey::NvidiaCacheSkipCleanup).is_some()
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
    let unused_amd = nvidia_only_unused_amd_vars(report, facts);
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
    if facts.nvidia_dgpu_active {
        let size_configured = graphics_setting(facts, GKey::NvidiaCacheSize).is_some_and(|s| {
            s.value
                .as_deref()
                .is_some_and(|v| !v.is_empty() && v != "0")
        });
        let local_cache_enabled = proton_enabled(facts, PKey::LocalShaderCache);
        if !size_configured && !local_cache_enabled {
            let mut finding = super::super::finding_base(rule, report, context, catalog);
            finding.basis.push(
                "An NVIDIA GPU was detected and neither __GL_SHADER_DISK_CACHE_SIZE nor PROTON_LOCAL_SHADER_CACHE=1 is configured."
                    .into(),
            );
            if graphics_setting(facts, GKey::NvidiaCacheSkipCleanup)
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
                    "To limit FPS with DXVK 3.x, use MangoHud, Gamescope (--fps-limit), or DXVK_CONFIG=dxgi.maxFrameRate=....",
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

    // 3. DXVK_STATE_CACHE=0 disables DXVK's shader state cache.
    if graphics_setting(facts, GKey::DxvkStateCache).and_then(|s| s.value.as_deref()) == Some("0") {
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
    let has_nvidia = facts.has_nvidia;
    let has_mesa_gpu = facts.has_amd || facts.has_intel;

    if !has_nvidia
        && !report.system.gpus.is_empty()
        && graphics_setting(facts, GKey::NvidiaCacheSize).is_some()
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

    if let Some(setting) = graphics_setting(facts, GKey::MesaCacheMaxSize) {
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
    if facts.is_hybrid_gpu && facts.nvidia_dgpu_active {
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
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    let location = edit_location(report)?;
    let mut found: Vec<(&'static str, String)> = Vec::new();
    if !only_vendor(report, GpuVendor::Nvidia)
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
            &["Keep it only if you install another AMD Vulkan ICD (such as AMDVLK) later."],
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
/// resolution scaling and without `--immediate-flips`.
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
        if same_as_output || cfg.immediate_flips == Some(true) {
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

pub(super) fn eval_gamescope_nvidia_upscale_fifo(
    report: &AutomaticReport,
    context: &Context,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    if !facts.nvidia_dgpu_active {
        return None;
    }
    let location = edit_location(report)?;
    let gs_summary = gamescope_nvidia_upscale_summary(report)?;

    let wined3d_active = proton_enabled(facts, PKey::UseWined3d);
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
    let dxvk_applicable =
        is_windows(report) && !wined3d_active && !native_vulkan && !strictly_d3d12;
    if dxvk_applicable
        && gsa_collect::collection::pacing::dxvk_sync_interval_disabled(
            &report.configuration.pacing,
        )
    {
        return None;
    }

    let existing_dxvk =
        gsa_collect::collection::pacing::active_dxvk_env_tokens(&report.configuration.pacing);
    let can_use_dxvk = dxvk_applicable && existing_dxvk.is_some();

    if dxvk_applicable {
        finding.basis.push(format!(
            "An NVIDIA GPU was detected with {gs_summary}, and neither --immediate-flips nor DXVK dxgi.syncInterval=0 is configured."
        ));
    } else {
        finding.basis.push(format!(
            "An NVIDIA GPU was detected with {gs_summary}, and --immediate-flips is not configured (DXVK dxgi.syncInterval=0 does not apply to this renderer)."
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
                "On NVIDIA, Gamescope pre-emptive upscaling with non-default -F filters crashes gamescope-wl when a game presents with VSync (FIFO) enabled.",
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
            "On NVIDIA, Gamescope pre-emptive upscaling with non-default -F filters crashes gamescope-wl when a game presents with VSync (FIFO) enabled.",
            "DXVK_CONFIG=dxgi.syncInterval=0 does not apply to native Linux or Direct3D 12 (VKD3D-Proton) swapchains.",
            "If this game already runs with in-game VSync off and launches cleanly under Gamescope, you can safely Ignore this recommendation.",
        ],
        Some(
            "Re-enable in-game VSync or restore your Gamescope -F filter setting to undo this change.",
        ),
    ))
}
