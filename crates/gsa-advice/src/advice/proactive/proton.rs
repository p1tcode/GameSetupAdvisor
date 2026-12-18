use super::super::{catalog::Catalog, facts::FactView};
use super::*;

pub(super) fn eval_ntsync(
    report: &AutomaticReport,
    context: &Context,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    if !is_windows(report) {
        return None;
    }
    let host_caps = report.system.host_capabilities.as_ref()?;
    let supported = runner_supports(report, "PROTON_USE_NTSYNC");
    let supported_no = runner_supports(report, "PROTON_NO_NTSYNC");
    let use_on = proton_enabled(facts, PKey::UseNtsync);
    let no_on = proton_enabled(facts, PKey::NoNtsync);
    let location = edit_location(report)?;

    if use_on && !host_caps.ntsync_device {
        if no_on {
            finding.basis.push(
                "Both PROTON_USE_NTSYNC and PROTON_NO_NTSYNC are set, and the kernel NTSYNC driver was not detected on this host."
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
                    "This kernel does not expose the NTSYNC driver and conflicting NTSYNC flags are set. Remove PROTON_USE_NTSYNC and PROTON_NO_NTSYNC from {location}. Preserve all other options."
                ),
                &["Load the ntsync kernel module or upgrade to Linux 6.14+ if you want NTSYNC."],
                Some(&rollback),
            ));
        }
        finding.basis.push(
            "PROTON_USE_NTSYNC is set, but the kernel NTSYNC driver was not detected on this host."
                .into(),
        );
        return Some(remove_env_action(
            "PROTON_USE_NTSYNC",
            location,
            "This kernel does not expose the NTSYNC driver, so PROTON_USE_NTSYNC has no effect.",
            &["Load the ntsync kernel module or upgrade to Linux 6.14+ if you want NTSYNC."],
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
        if proton_enabled(facts, PKey::NoFsync) {
            conflicts.push("PROTON_NO_FSYNC".to_owned());
        }
        if proton_enabled(facts, PKey::NoEsync) {
            conflicts.push("PROTON_NO_ESYNC".to_owned());
        }
        let mut disable_fast_sync = false;
        for key in ["WINEFSYNC", "WINEESYNC", "WINE_DISABLE_FAST_SYNC"] {
            if let Some(decl) = context.environment.get(key)
                && let Value::Integer(n) = decl.value
            {
                if key == "WINE_DISABLE_FAST_SYNC" {
                    if n != 0 {
                        disable_fast_sync = true;
                        conflicts.push(key.to_owned());
                    }
                    continue;
                }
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
            let why = if disable_fast_sync && !forced_wine_sync && conflicts.len() == 1 {
                format!(
                    "WINE_DISABLE_FAST_SYNC=1 disables fast sync (NTSync/FSync) and directly conflicts with PROTON_USE_NTSYNC=1. Remove {list} from {location} while keeping PROTON_USE_NTSYNC=1."
                )
            } else if forced_wine_sync || disable_fast_sync {
                format!(
                    "Conflicting Wine sync overrides ({list}) disable or force legacy sync backends against PROTON_USE_NTSYNC=1. Remove {list} from {location} while keeping PROTON_USE_NTSYNC=1."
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
        let protonfix_disables_ntsync = report.runner.local_protonfixes.iter().any(|fix| {
            fix.source_kind == gsa_collect::collection::protonfixes::SOURCE_SELECTED_RUNNER
                && (fix.workarounds.flags.iter().any(|f| f == "disable_ntsync")
                    || fix.workarounds.env_vars.iter().any(|e| {
                        (e.key == "PROTON_NO_NTSYNC" || e.key == "WINE_DISABLE_FAST_SYNC")
                            && e.value != "0"
                    }))
        });
        if supported == Some(true) {
            finding.basis.push(
                "Kernel ntsync driver is present and the selected Proton script reads PROTON_USE_NTSYNC."
                    .into(),
            );
            if use_on {
                let mut conditions = Vec::new();
                if is_flatpak(report) {
                    conditions.push(
                        "Flatpak installation: requires /dev/ntsync device access in the sandbox permissions.",
                    );
                } else if is_snap(report) {
                    conditions.push(
                        "Snap installation: strict Snap confinement may block /dev/ntsync access.",
                    );
                }
                return Some(action(
                    Operation::Keep,
                    "PROTON_USE_NTSYNC",
                    None,
                    "Keep PROTON_USE_NTSYNC=1. Kernel ntsync and runner support are both present.",
                    &conditions,
                    None,
                ));
            }
            if proton_explicitly_disabled(facts, PKey::UseNtsync) || protonfix_disables_ntsync {
                return None;
            }
            let mut conditions = vec![
                "NTSync reduces Windows thread-synchronization overhead on supported kernels and Proton builds.",
                "If a specific game exhibits stability issues under NTSync, revert using the undo step.",
            ];
            if is_flatpak(report) {
                conditions.push(
                    "Flatpak installation: requires /dev/ntsync device access in the sandbox permissions.",
                );
            } else if is_snap(report) {
                conditions.push(
                    "Snap installation: strict Snap confinement may block /dev/ntsync access.",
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

pub(super) fn eval_wayland(
    report: &AutomaticReport,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    if !is_windows(report) {
        return None;
    }
    let session = report.system.session.as_deref()?;
    let supported = runner_supports(report, "PROTON_ENABLE_WAYLAND");
    let use_supported = runner_supports(report, "PROTON_USE_WAYLAND");
    let enable_on = proton_enabled(facts, PKey::EnableWayland);
    let use_on = proton_enabled(facts, PKey::UseWayland);
    let use_explicit_off =
        proton_explicitly_disabled(facts, PKey::UseWayland) && use_supported != Some(false);
    let use_active = use_on && use_supported != Some(false);
    let any_wayland = (enable_on && !use_explicit_off) || use_on;
    let effective_wayland = (enable_on && !use_explicit_off) || use_active;
    let in_gamescope = in_gamescope(report);
    let location = edit_location(report)?;

    if any_wayland && (session == "x11" || in_gamescope) {
        let mut vars = Vec::new();
        if enable_on {
            vars.push("PROTON_ENABLE_WAYLAND".to_owned());
        }
        if use_on {
            vars.push("PROTON_USE_WAYLAND".to_owned());
        }
        let joined = vars.join(" and ");
        let (basis, why, cond) = if session == "x11" {
            (
                format!("{joined} is enabled, but the collected session type is X11."),
                "Native Wine Wayland requires a Wayland session.",
                "Keep this variable only if you normally launch this game from a Wayland session.",
            )
        } else {
            (
                format!("{joined} is combined with Gamescope in the launch command."),
                "Gamescope provides its own nested display bridge and commonly conflicts with PROTON_ENABLE_WAYLAND.",
                "Keep it only if you have verified Gamescope with native Wine Wayland on this game.",
            )
        };
        finding.basis.push(basis);
        if vars.len() == 1 {
            return Some(remove_env_action(&vars[0], location, why, &[cond]));
        }
        let instruction =
            format!("{why} Remove {joined} from {location}. Preserve all other options.");
        let rollback = format!("Restore {joined} in {location} to undo this change.");
        return Some(action(
            Operation::RemoveDeclaration,
            "PROTON_ENABLE_WAYLAND",
            Some(Value::Tokens(vars)),
            &instruction,
            &[cond],
            Some(&rollback),
        ));
    }

    if session == "wayland"
        && (supported == Some(true) || use_supported == Some(true))
        && !in_gamescope
    {
        if effective_wayland {
            let keep_target = if enable_on && !use_explicit_off {
                "PROTON_ENABLE_WAYLAND"
            } else {
                "PROTON_USE_WAYLAND"
            };
            let is_steam = report.integration.launcher == Launcher::Steam;
            finding.basis.push(if is_steam {
                "Wayland desktop session detected and native Wine Wayland is enabled; note that native Wine Wayland can disable Steam Overlay."
                    .into()
            } else {
                "Wayland desktop session detected and native Wine Wayland is enabled.".into()
            });
            let mut conditions = if is_steam {
                vec![
                    "Disables Steam Overlay while Proton runs directly on Wayland.",
                    "Remove this flag if you need Steam Overlay or notice cursor/launcher compatibility issues.",
                ]
            } else {
                vec![
                    "Remove this flag if you notice cursor, focus, or launcher compatibility issues.",
                ]
            };
            if is_flatpak(report) {
                conditions.push(
                    "Flatpak installation: requires Wayland socket permission in the sandbox.",
                );
            } else if is_snap(report) {
                conditions.push(
                    "Snap installation: requires Wayland interface access in Snap confinement.",
                );
            }
            let keep_msg = if is_steam {
                format!("Keep {keep_target}=1 for native Wayland display. Disables Steam Overlay.")
            } else {
                format!("Keep {keep_target}=1 for native Wayland display.")
            };
            return Some(action(
                Operation::Keep,
                keep_target,
                None,
                &keep_msg,
                &conditions,
                None,
            ));
        }
        // Do not push PROTON_ENABLE_WAYLAND=1 onto non-HDR Wayland games by default:
        // it disables Steam Overlay and has per-game compatibility trade-offs.
        // HDR games are handled explicitly by `proton.hdr_prerequisites` (`eval_hdr`).
        return None;
    }
    None
}

fn parse_major_minor(raw: &str) -> Option<(u32, u32)> {
    let mut parts = raw.trim().split(['.', '-', ' ']).filter(|s| !s.is_empty());
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    Some((major, minor))
}

fn native_wayland_hdr_wsi_driver(
    report: &AutomaticReport,
    facts: &FactView<'_>,
) -> Option<&'static str> {
    use gsa_collect::collection::{
        capabilities::selected_gpu_vendor, vulkan_probe::VulkanDriverId,
    };
    let explicit_vendor = selected_gpu_vendor(report);
    let target_vendor = explicit_vendor
        .or((facts.is_hybrid_gpu && facts.nvidia_dgpu_active).then_some(GpuVendor::Nvidia));
    let mut matched_label: Option<&'static str> = None;
    let mut checked_any = false;
    for dev in &report.system.vulkan_devices {
        if !dev.is_hardware() {
            continue;
        }
        if let Some(vendor) = target_vendor
            && dev.vendor != vendor
        {
            continue;
        }
        checked_any = true;
        let ver = dev.driver_version.as_deref().and_then(parse_major_minor)?;
        let label = match dev.driver_id {
            VulkanDriverId::MesaRadv | VulkanDriverId::MesaAnv | VulkanDriverId::MesaNvk
                if ver >= (25, 1) =>
            {
                "Mesa 25.1+"
            }
            VulkanDriverId::NvidiaProprietary if ver.0 >= 595 => "NVIDIA 595+",
            _ => return None,
        };
        matched_label = Some(label);
    }
    checked_any.then_some(matched_label).flatten()
}

pub(super) fn eval_hdr_many(
    report: &AutomaticReport,
    context: &Context,
    facts: &FactView<'_>,
    rule: &super::super::catalog::Rule,
    catalog: &Catalog,
) -> Vec<(Finding, Option<Action>)> {
    use gsa_collect::collection::{
        capabilities::selected_gpu_vendor, vulkan_probe::ExtendedVulkanExtension,
    };

    let mut results = Vec::new();
    let Some(location) = edit_location(report) else {
        return results;
    };
    let session = report.system.session.as_deref();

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
    let missing_ext_hdr_metadata = !hw_ext.is_empty()
        && !hw_ext.iter().any(|d| {
            d.extended_extensions
                .contains(&ExtendedVulkanExtension::ExtHdrMetadata)
        });

    let dxvk_hdr_on = graphics_setting(facts, GKey::DxvkHdr)
        .and_then(|s| s.value.as_deref())
        .is_some_and(|v| !v.is_empty() && v != "0" && !v.eq_ignore_ascii_case("false"));
    let proton_hdr_on = is_windows(report) && proton_enabled(facts, PKey::EnableHdr);
    let in_gamescope_hdr_flag = in_gamescope_hdr(report);

    if proton_hdr_on {
        if missing_ext_hdr_metadata {
            let mut finding = super::super::finding_base(rule, report, context, catalog);
            finding.basis.push(
                "PROTON_ENABLE_HDR=1 is configured, but the probed Vulkan driver/display path does not expose VK_EXT_hdr_metadata."
                    .into(),
            );
            results.push((
                finding,
                Some(remove_env_action(
                    "PROTON_ENABLE_HDR",
                    location,
                    "HDR metadata signaling (VK_EXT_hdr_metadata) was not reported by your Vulkan driver or compositor.",
                    &["Keep PROTON_ENABLE_HDR=1 only if you run inside a compositor or Gamescope HDR session that exposes VK_EXT_hdr_metadata."],
                )),
            ));
        } else if let Some(session) = session {
            let use_wayland_supported =
                runner_supports(report, "PROTON_USE_WAYLAND") != Some(false);
            let use_wayland_off =
                proton_explicitly_disabled(facts, PKey::UseWayland) && use_wayland_supported;
            let wayland_on = (proton_enabled(facts, PKey::EnableWayland) && !use_wayland_off)
                || (proton_enabled(facts, PKey::UseWayland) && use_wayland_supported);
            if !in_gamescope_hdr_flag && !(session == "wayland" && wayland_on) {
                if session == "wayland"
                    && !in_gamescope(report)
                    && runner_supports(report, "PROTON_ENABLE_WAYLAND") == Some(true)
                {
                    let mut finding = super::super::finding_base(rule, report, context, catalog);
                    finding.basis.push(
                        "PROTON_ENABLE_HDR=1 is configured on Wayland without PROTON_ENABLE_WAYLAND=1 or Gamescope --hdr-enabled."
                            .into(),
                    );
                    let mut conditions = vec![
                        "Proton's native Wayland HDR path requires PROTON_ENABLE_WAYLAND=1 (or launching inside Gamescope with --hdr-enabled).",
                        "Disables Steam Overlay when running directly on Wine Wayland; use Gamescope if Steam Overlay is required with HDR.",
                    ];
                    if is_flatpak(report) {
                        conditions.push(
                            "Flatpak installation: requires Wayland socket permission in the sandbox.",
                        );
                    } else if is_snap(report) {
                        conditions.push(
                            "Snap installation: requires Wayland interface access in Snap confinement.",
                        );
                    }
                    results.push((
                        finding,
                        Some(set_env_action(
                            report,
                            "PROTON_ENABLE_WAYLAND",
                            1,
                            location,
                            &conditions,
                        )),
                    ));
                } else if session == "x11" && !in_gamescope(report) {
                    let mut finding = super::super::finding_base(rule, report, context, catalog);
                    finding.basis.push(
                        "PROTON_ENABLE_HDR=1 is configured, but the collected session is X11 without Gamescope."
                            .into(),
                    );
                    results.push((
                        finding,
                        Some(remove_env_action(
                            "PROTON_ENABLE_HDR",
                            location,
                            "HDR in Proton requires a Wayland compositor or Gamescope.",
                            &["Keep this variable only if you switch to a Wayland session when playing."],
                        )),
                    ));
                }
            }
        }
    }

    if is_windows(report) && dxvk_hdr_on {
        if session == Some("x11") && !in_gamescope_hdr_flag {
            let mut finding = super::super::finding_base(rule, report, context, catalog);
            finding.basis.push(
                "DXVK_HDR=1 is configured, but the collected session is X11 outside a Gamescope --hdr-enabled session."
                    .into(),
            );
            results.push((
                finding,
                Some(remove_env_action(
                    "DXVK_HDR",
                    location,
                    "DXVK HDR swapchain output requires Wayland or Gamescope --hdr-enabled and does not work on plain X11.",
                    &["Keep DXVK_HDR=1 only if you launch this game inside a Wayland or Gamescope HDR session."],
                )),
            ));
        } else if missing_ext_hdr_metadata {
            let mut finding = super::super::finding_base(rule, report, context, catalog);
            finding.basis.push(
                "DXVK_HDR=1 is configured, but the probed Vulkan driver/display path does not expose VK_EXT_hdr_metadata."
                    .into(),
            );
            results.push((
                finding,
                Some(remove_env_action(
                    "DXVK_HDR",
                    location,
                    "DXVK HDR requires VK_EXT_hdr_metadata support from your Vulkan driver and compositor.",
                    &["Keep DXVK_HDR=1 only if your runtime container or Gamescope HDR session provides VK_EXT_hdr_metadata."],
                )),
            ));
        }
    }

    // Legacy vk_hdr_layer (`ENABLE_HDR_WSI=1`) is superseded by native Wayland
    // wp_color_manager_v1 support in Mesa 25.1+ and NVIDIA 595+.
    let hdr_wsi_enabled = context
        .environment
        .get("ENABLE_HDR_WSI")
        .is_some_and(|decl| match &decl.value {
            Value::Boolean(b) => *b,
            Value::Integer(n) => *n != 0,
            Value::Tokens(tokens) => tokens
                .iter()
                .any(|t| !t.is_empty() && t != "0" && !t.eq_ignore_ascii_case("false")),
            _ => false,
        });
    if session == Some("wayland")
        && hdr_wsi_enabled
        && let Some(driver_label) = native_wayland_hdr_wsi_driver(report, facts)
    {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        finding.basis.push(format!(
            "ENABLE_HDR_WSI is set on Wayland, but {driver_label} already implements native Wayland color-management HDR."
        ));
        results.push((
            finding,
            Some(remove_env_action(
                "ENABLE_HDR_WSI",
                location,
                &format!(
                    "{driver_label} supports native Wayland HDR (wp_color_manager_v1), making the third-party vk_hdr_layer switch obsolete."
                ),
                &[
                    "Keep ENABLE_HDR_WSI=1 only if you run an older Wayland compositor that does not expose wp_color_manager_v1.",
                ],
            )),
        ));
    }

    results
}

pub(super) fn eval_local_shader_cache(
    report: &AutomaticReport,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    if !is_windows(report) || runner_supports(report, "PROTON_LOCAL_SHADER_CACHE") != Some(true) {
        return None;
    }
    let enabled = proton_enabled(facts, PKey::LocalShaderCache);
    if !enabled && proton_explicitly_disabled(facts, PKey::LocalShaderCache) {
        return None;
    }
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
    // Avoid contradicting an already-configured global shader-cache size policy.
    let explicit_driver_cache_configured = graphics_setting(facts, GKey::NvidiaCacheSize)
        .and_then(|s| s.value.as_deref())
        .is_some_and(|v| !v.is_empty() && v != "0")
        || graphics_setting(facts, GKey::NvidiaCacheSkipCleanup)
            .is_some_and(|s| s.value.as_deref() == Some("1"))
        || graphics_setting(facts, GKey::MesaCacheMaxSize)
            .and_then(|s| s.value.as_deref())
            .is_some_and(|v| !v.is_empty());
    if explicit_driver_cache_configured {
        return None;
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

pub(super) fn eval_wow64_and_laa_many(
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
    let exes: Vec<_> = report
        .inspection
        .binaries
        .iter()
        .filter(|b| b.area == Area::Game && b.role == "executable" && b.result.issue.is_none())
        .filter_map(|b| b.result.evidence.as_ref())
        .collect();
    if exes.is_empty() {
        return results;
    }
    let has_32bit = exes.iter().any(|e| e.format == PeFormat::Pe32);
    let has_64bit = exes.iter().any(|e| e.format == PeFormat::Pe32Plus);
    let Some(location) = edit_location(report) else {
        return results;
    };

    // 1. Flag unused 32-bit LAA override on strictly 64-bit games.
    if !has_32bit
        && has_64bit
        && game_binary_scan_complete(report)
        && proton_enabled(facts, PKey::LargeAddressAware)
    {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        finding.basis.push(
            "PROTON_FORCE_LARGE_ADDRESS_AWARE is set, but every inspected game executable is a 64-bit Windows executable."
                .into(),
        );
        let act = remove_env_action(
            "PROTON_FORCE_LARGE_ADDRESS_AWARE",
            location,
            "Large Address Aware only affects 32-bit Windows games.",
            &["Keep this variable only if a separate 32-bit companion binary needs it."],
        );
        results.push((finding, Some(act)));
    }

    // 2. Warn against PROTON_USE_WOW64=1 whenever anti-cheat is present (even in mixed
    //    32/64-bit games), or offer low-priority opt-in for 32-bit titles without anti-cheat.
    if facts.has_anti_cheat && proton_enabled(facts, PKey::UseWow64) {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        finding.basis.push(
            "PROTON_USE_WOW64=1 is enabled alongside detected anti-cheat files, which can cause anti-cheat compatibility issues."
                .into(),
        );
        let act = remove_env_action(
            "PROTON_USE_WOW64",
            location,
            "WoW64 mode can interfere with anti-cheat modules.",
            &["Keep PROTON_USE_WOW64=1 only if you verified online play works with it enabled."],
        );
        results.push((finding, Some(act)));
    } else if game_binary_scan_complete(report)
        && facts.has_32bit_exe
        && !facts.has_64bit_exe
        && !facts.has_anti_cheat
        && runner_supports(report, "PROTON_USE_WOW64") == Some(true)
        && (proton_enabled(facts, PKey::UseWow64)
            || (!proton_enabled(facts, PKey::NvidiaLibs)
                && !proton_explicitly_disabled(facts, PKey::UseWow64)))
    {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        finding.basis.push(
            "Game binary inspection found 32-bit Windows executable(s) with no anti-cheat markers, and your Proton build supports PROTON_USE_WOW64."
                .into(),
        );
        let act = if proton_enabled(facts, PKey::UseWow64) {
            action(
                Operation::Keep,
                "PROTON_USE_WOW64",
                None,
                "Keep PROTON_USE_WOW64=1 for modern 32-bit WoW64 execution.",
                &[],
                None,
            )
        } else {
            set_env_action(
                report,
                "PROTON_USE_WOW64",
                1,
                location,
                &[
                    "Optional opt-in: runs 32-bit games through Wine's modern WoW64 layer without relying on legacy 32-bit host libraries.",
                    "Some older 32-bit DRM or mod loaders prefer traditional multilib Wine; revert if the game fails to start.",
                ],
            )
        };
        results.push((finding, Some(act)));
    }

    results
}

pub(super) fn eval_pipewire(
    report: &AutomaticReport,
    context: &Context,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    use gsa_collect::collection::host_health::ActiveAudioDaemon;
    if !is_windows(report) {
        return None;
    }
    let active_daemon = report
        .system
        .telemetry
        .as_ref()
        .and_then(|t| t.active_audio_daemon);
    let pipewire_inactive = matches!(
        active_daemon,
        Some(ActiveAudioDaemon::PulseAudio | ActiveAudioDaemon::None)
    );
    if pipewire_inactive {
        let location = edit_location(report)?;
        let daemon_label = match active_daemon {
            Some(ActiveAudioDaemon::PulseAudio) => "PulseAudio (no active PipeWire daemon)",
            _ => "no active PipeWire daemon",
        };
        if proton_enabled(facts, PKey::UsePipewire) {
            finding.basis.push(format!(
                "PROTON_USE_PIPEWIRE=1 is configured, but active audio inspection found {daemon_label}."
            ));
            return Some(remove_env_action(
                "PROTON_USE_PIPEWIRE",
                location,
                "PipeWire is not the active audio daemon on this host, so forcing PROTON_USE_PIPEWIRE=1 can break game audio.",
                &[
                    "Keep PROTON_USE_PIPEWIRE=1 only if you run PipeWire inside a separate audio session.",
                ],
            ));
        }
        if context
            .environment
            .get("WINE_AUDIO_DRIVER")
            .is_some_and(|d| match &d.value {
                Value::Tokens(tokens) => {
                    tokens.len() == 1 && tokens[0].eq_ignore_ascii_case("pipewire")
                }
                _ => false,
            })
        {
            finding.basis.push(format!(
                "WINE_AUDIO_DRIVER=pipewire is configured, but active audio inspection found {daemon_label}."
            ));
            return Some(remove_env_action(
                "WINE_AUDIO_DRIVER",
                location,
                "PipeWire is not active on this host, so forcing WINE_AUDIO_DRIVER=pipewire can leave the game without sound.",
                &[
                    "Use WINE_AUDIO_DRIVER=pulse or remove WINE_AUDIO_DRIVER so Wine selects the active audio daemon.",
                ],
            ));
        }
        return None;
    }

    let pipewire_active = match active_daemon {
        Some(ActiveAudioDaemon::PipeWire | ActiveAudioDaemon::Both) => true,
        Some(ActiveAudioDaemon::PulseAudio | ActiveAudioDaemon::None) => false,
        None => report
            .system
            .host_capabilities
            .as_ref()
            .is_some_and(|c| c.pipewire_present),
    };
    if !pipewire_active || runner_supports(report, "PROTON_USE_PIPEWIRE") != Some(true) {
        return None;
    }
    let location = edit_location(report)?;
    if proton_enabled(facts, PKey::UsePipewire) {
        finding
            .basis
            .push("PipeWire is active on the host and PROTON_USE_PIPEWIRE=1 is enabled.".into());
        return Some(action(
            Operation::Keep,
            "PROTON_USE_PIPEWIRE",
            None,
            "Keep PROTON_USE_PIPEWIRE=1 for native PipeWire audio (or remove it if you hit microphone or voice-chat issues).",
            &[],
            None,
        ));
    }
    // Proton-CachyOS already enables PipeWire audio by default; do not nag when unset,
    // and respect an explicit PROTON_USE_PIPEWIRE=0 opt-out.
    if facts.is_cachyos_runner || proton_explicitly_disabled(facts, PKey::UsePipewire) {
        return None;
    }
    finding.basis.push(
        "PipeWire is active on the host and the selected Proton script supports PROTON_USE_PIPEWIRE."
            .into(),
    );
    let mut conditions = vec![
        "Optional opt-in: uses PipeWire audio directly instead of PulseAudio compatibility bridging.",
        "Warning: Wine's PipeWire backend can trigger microphone or voice-chat regressions or crackling in some games; revert if audio or mic breaks.",
    ];
    if is_flatpak(report) {
        conditions.push(
            "Flatpak installation: requires PipeWire or PulseAudio socket access in the sandbox.",
        );
    } else if is_snap(report) {
        conditions.push(
            "Snap installation: requires audio-playback/PipeWire interface access in Snap confinement.",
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

pub(super) fn eval_unsupported_flag(
    report: &AutomaticReport,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    if !is_windows(report) {
        return None;
    }
    let caps = report.runner.capabilities.as_ref()?;
    if !caps.script_scanned {
        return None;
    }
    let location = edit_location(report)?;
    // Find any active, resolved per-game PROTON_* setting not referenced by the selected script.
    // Skip PROTON_ENABLE_NVAPI when the dedicated cachyos.legacy_nvapi_toggle rule handles it.
    let cachyos_pinned = super::super::scoped_runner(report);
    let mut unsupported = Vec::new();
    for setting in facts.proton_settings() {
        if setting.disabled || !setting.resolved {
            continue;
        }
        // Respect explicit `KEY=0` opt-outs and avoid telling users to delete shared/global
        // profile defaults (e.g. PROTON_LOCAL_SHADER_CACHE=1 in GSA global profile) merely
        // because one game uses a Proton fork that ignores that variable.
        if setting.value.as_deref() == Some("0") {
            continue;
        }
        if setting
            .origin
            .and_then(|o| shared_origin_location(report, o))
            .is_some()
        {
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

pub(super) fn eval_dxvk_d3d8(
    report: &AutomaticReport,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    let lutris_dxvk_off = report
        .launch
        .launcher_configuration
        .as_ref()
        .and_then(|c| c.wine.as_ref())
        .and_then(|w| w.dxvk.as_ref())
        .and_then(|s| s.value)
        == Some(false);
    if !is_windows(report)
        || lutris_dxvk_off
        || proton_enabled(facts, PKey::UseWined3d)
        || proton_enabled(facts, PKey::UseWined3d11)
        || matches!(
            gsa_collect::collection::renderer::wined3d(report),
            gsa_collect::collection::renderer::Wined3d::Requested(_)
        )
    {
        return None;
    }
    let location = edit_location(report)?;
    let d3d8_imported = report.inspection.binaries.iter().any(|b| {
        b.area == Area::Game
            && b.result.issue.is_none()
            && b.result
                .evidence
                .as_ref()
                .is_some_and(|e| e.imported_libraries.contains(&Library::D3d8))
    });
    let enabled = proton_enabled(facts, PKey::DxvkD3d8);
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
        if proton_explicitly_disabled(facts, PKey::DxvkD3d8) {
            return None;
        }
        let protonfix_handles_d3d8 = report.runner.local_protonfixes.iter().any(|fix| {
            fix.source_kind == gsa_collect::collection::protonfixes::SOURCE_SELECTED_RUNNER
                && (fix
                    .workarounds
                    .flags
                    .iter()
                    .any(|f| f == "use_win32_opengl")
                    || fix
                        .workarounds
                        .env_vars
                        .iter()
                        .any(|e| e.key == "PROTON_DXVK_D3D8"))
        });
        if protonfix_handles_d3d8 {
            return None;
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

pub(super) fn eval_nvapi_policy(
    report: &AutomaticReport,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    if !is_windows(report) {
        return None;
    }
    let location = edit_location(report)?;
    let has_nvidia_proprietary = facts.has_nvidia_proprietary;
    let nvapi_needed = has_game_role(report, "dlss_component")
        || has_game_role(report, "streamline_component")
        || has_game_role(report, "streamline_reflex_component")
        || has_game_role(report, "nvapi_component")
        || report.inspection.binaries.iter().any(|b| {
            b.area == Area::Game
                && b.result.issue.is_none()
                && b.result.evidence.as_ref().is_some_and(|e| {
                    e.imported_libraries.contains(&Library::Nvapi)
                        || e.imported_libraries.contains(&Library::Nvngx)
                        || e.imported_libraries.contains(&Library::Streamline)
                })
        });
    let protonfix_disables_nvapi = report.runner.local_protonfixes.iter().any(|fix| {
        fix.source_kind == gsa_collect::collection::protonfixes::SOURCE_SELECTED_RUNNER
            && fix.workarounds.flags.iter().any(|f| f == "disable_nvapi")
    });

    if facts.nvidia_proprietary_dgpu_active
        && nvapi_needed
        && !protonfix_disables_nvapi
        && proton_enabled(facts, PKey::DisableNvapi)
    {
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

    let dlss_upgrade_conflict = proton_enabled(facts, PKey::DlssUpgrade) && !facts.has_anti_cheat;
    if has_nvidia_proprietary
        && proton_enabled(facts, PKey::HideNvidia)
        && (dlss_upgrade_conflict || proton_enabled(facts, PKey::ForceNvapi))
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

    if proton_enabled(facts, PKey::NvidiaLibs) {
        if !has_nvidia_proprietary && !report.system.gpus.is_empty() {
            finding.basis.push(if facts.has_nvidia_nvk {
                "PROTON_NVIDIA_LIBS is enabled, but this host uses the open-source Nouveau/Mesa NVK driver rather than the proprietary NVIDIA driver."
                    .into()
            } else {
                "PROTON_NVIDIA_LIBS is enabled, but no NVIDIA GPU was detected in the host inventory."
                    .into()
            });
            return Some(remove_env_action(
                "PROTON_NVIDIA_LIBS",
                location,
                "PROTON_NVIDIA_LIBS supplies NVIDIA PhysX and CUDA compatibility libraries that require the proprietary NVIDIA driver.",
                &["Keep this variable only if you switch to the proprietary NVIDIA driver."],
            ));
        }
        if proton_enabled(facts, PKey::UseWow64) {
            if facts.has_64bit_exe && !facts.has_32bit_exe && game_binary_scan_complete(report) {
                finding.basis.push(
                    "PROTON_NVIDIA_LIBS is combined with PROTON_USE_WOW64=1 on a 64-bit game; WoW64 disables PROTON_NVIDIA_LIBS."
                        .into(),
                );
                return Some(remove_env_action(
                    "PROTON_USE_WOW64",
                    location,
                    "PROTON_USE_WOW64=1 disables PROTON_NVIDIA_LIBS and is not needed for 64-bit games.",
                    &[
                        "Keep PROTON_USE_WOW64 only if a 32-bit companion binary requires WoW64 and you do not need PROTON_NVIDIA_LIBS.",
                    ],
                ));
            }
            finding.basis.push(
                "PROTON_NVIDIA_LIBS is combined with PROTON_USE_WOW64=1, which disables nvidia-libs in Proton."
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

pub(super) fn eval_optiscaler_anticheat_many(
    report: &AutomaticReport,
    context: &Context,
    facts: &FactView<'_>,
    rule: &super::super::catalog::Rule,
    catalog: &super::super::catalog::Catalog,
) -> Vec<(Finding, Option<Action>)> {
    if !is_windows(report) || !facts.has_anti_cheat {
        return Vec::new();
    }
    let proton_on = proton_enabled(facts, PKey::UseOptiscaler);
    let goverlay_on = report
        .configuration
        .tools
        .get("goverlay.GOVERLAY_OPTISCALER")
        == Some(&gsa_core::model::SettingValue::Boolean(true));
    if !proton_on && !goverlay_on {
        return Vec::new();
    }
    let ac = facts.anti_cheat_label();
    let mut results = Vec::new();
    if proton_on && let Some(location) = edit_location(report) {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        finding.basis.push(format!(
            "PROTON_USE_OPTISCALER is enabled, and {ac} files were detected in the game installation."
        ));
        let act = remove_env_action(
            "PROTON_USE_OPTISCALER",
            location,
            "OptiScaler injects modified upscaler DLLs that can trigger anti-cheat integrity failures or kicks.",
            &[
                "Keep PROTON_USE_OPTISCALER only if you confirmed this title runs offline without active anti-cheat enforcement.",
            ],
        );
        results.push((finding, Some(act)));
    }
    if goverlay_on {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        finding.basis.push(format!(
            "GOVERLAY_OPTISCALER=1 is enabled in GOverlay, and {ac} files were detected in the game installation."
        ));
        let act = action(
            Operation::RemoveDeclaration,
            "goverlay.GOVERLAY_OPTISCALER",
            None,
            "OptiScaler injects modified upscaler DLLs that can trigger anti-cheat integrity failures or kicks. Turn off OptiScaler (GOVERLAY_OPTISCALER=0) in your GOverlay profile.",
            &[
                "Keep OptiScaler only if you confirmed this title runs offline without active anti-cheat enforcement.",
            ],
            Some("Re-enable OptiScaler in GOverlay to undo this change."),
        );
        results.push((finding, Some(act)));
    }
    results
}

pub(super) fn eval_sdl_alias(
    report: &AutomaticReport,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    if !is_windows(report)
        || !proton_enabled(facts, PKey::PreferSdl)
        || !proton_setting(facts, PKey::UseSdl).is_some_and(|s| s.resolved)
        || (runner_supports(report, "PROTON_PREFER_SDL") == Some(true)
            && runner_supports(report, "PROTON_USE_SDL") == Some(false))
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

pub(super) fn eval_launcher_anticheat_runtime_many(
    report: &AutomaticReport,
    context: &Context,
    rule: &super::super::catalog::Rule,
    catalog: &Catalog,
) -> Vec<(Finding, Option<Action>)> {
    use gsa_collect::collection::AntiCheatHint;
    use gsa_core::model::SettingValue;

    let mut results = Vec::new();
    if !is_windows(report) {
        return results;
    }
    let hygiene_hints = report
        .inspection
        .mod_hygiene
        .as_ref()
        .map(|m| m.anti_cheat_engines.as_slice())
        .unwrap_or(&[]);
    let has_eac = report
        .inspection
        .anti_cheat_hints
        .contains(&AntiCheatHint::EasyAntiCheat)
        || hygiene_hints.contains(&AntiCheatHint::EasyAntiCheat);
    let has_battleye = report
        .inspection
        .anti_cheat_hints
        .contains(&AntiCheatHint::BattlEye)
        || hygiene_hints.contains(&AntiCheatHint::BattlEye);
    if !has_eac && !has_battleye {
        return results;
    }

    let checks: &[(&str, bool, &str, &str, &str)] = match report.integration.launcher {
        Launcher::Heroic => &[
            (
                "heroic.eacRuntime",
                has_eac,
                "Easy Anti-Cheat",
                "Heroic → Game settings → Wine / Other → Enable EasyAntiCheat Runtime",
                "heroic.eacRuntime",
            ),
            (
                "heroic.battlEyeRuntime",
                has_battleye,
                "BattlEye",
                "Heroic → Game settings → Wine / Other → Enable BattlEye Runtime",
                "heroic.battlEyeRuntime",
            ),
        ],
        Launcher::Lutris => &[
            (
                "lutris.wine.eac",
                has_eac,
                "Easy Anti-Cheat",
                "Lutris → Configure game → Runner options → Enable Easy Anti-Cheat",
                "lutris.wine.eac",
            ),
            (
                "lutris.wine.battleye",
                has_battleye,
                "BattlEye",
                "Lutris → Configure game → Runner options → Enable BattlEye Anti-Cheat",
                "lutris.wine.battleye",
            ),
        ],
        _ => return results,
    };

    for &(tool_key, ac_detected, ac_label, ui_path, target) in checks {
        if ac_detected
            && report.configuration.tools.get(tool_key) == Some(&SettingValue::Boolean(false))
        {
            let mut finding = super::super::finding_base(rule, report, context, catalog);
            finding.basis.push(format!(
                "{ac_label} files were detected in this game, but {tool_key} is disabled (false) in your launcher settings."
            ));
            let act = action(
                Operation::Set,
                target,
                Some(Value::Boolean(true)),
                &format!(
                    "Enable {ac_label} runtime support in {ui_path} so Proton loads the Linux {ac_label} bridge instead of failing multiplayer integrity checks."
                ),
                &[
                    "Requires the matching Proton anti-cheat runtime to be installed when playing online.",
                ],
                Some(&format!(
                    "Turn the {ac_label} toggle back off in {ui_path} to undo."
                )),
            );
            results.push((finding, Some(act)));
        }
    }
    results
}

pub(super) fn eval_lutris_missing_umu(
    report: &AutomaticReport,
    finding: &mut Finding,
) -> Option<Action> {
    use gsa_collect::collection::lutris_wine::Layout;
    if report.integration.launcher != Launcher::Lutris || !is_windows(report) {
        return None;
    }
    let wine = report
        .launch
        .launcher_configuration
        .as_ref()
        .and_then(|lc| lc.wine.as_ref())?;
    if wine.layout != Layout::Proton || wine.umu_found {
        return None;
    }
    finding.basis.push(
        "Lutris is configured with a Proton runner, but no executable umu-run / umu-launcher binary was found in Lutris's checked paths."
            .into(),
    );
    Some(action(
        Operation::Trial,
        "lutris.umu_launcher",
        None,
        "Install `umu-launcher` via your distribution package manager (or Lutris runtime updates) so Lutris can run Proton builds inside the Steam Linux Runtime container.",
        &[
            "Running Proton outside umu-launcher in Lutris often breaks Protonfixes, runtime libraries, and anti-cheat bridges.",
        ],
        Some(
            "Switch the Lutris runner back to a non-Proton Wine build if you prefer not to install umu-launcher.",
        ),
    ))
}

pub(super) fn eval_missing_umu_runtime(
    report: &AutomaticReport,
    finding: &mut Finding,
) -> Option<Action> {
    use gsa_collect::collection::lutris_wine::Layout;
    use gsa_core::model::SettingValue;
    if !is_windows(report) || report.integration.launcher == Launcher::Steam {
        return None;
    }
    let lutris_umu = report.integration.launcher == Launcher::Lutris
        && report
            .launch
            .launcher_configuration
            .as_ref()
            .and_then(|lc| lc.wine.as_ref())
            .is_some_and(|w| w.layout == Layout::Proton && w.umu_found);
    if !report.launch.chain.umu_requested && !lutris_umu {
        return None;
    }
    let has_probe = report.system.host_capabilities.is_some()
        || report
            .configuration
            .tools
            .contains_key("umu.runtime_present");
    if !has_probe {
        return None;
    }
    let runtime_missing = report
        .system
        .host_capabilities
        .as_ref()
        .is_some_and(|c| !c.umu_runtime_present)
        || report.configuration.tools.get("umu.runtime_present")
            == Some(&SettingValue::Boolean(false));
    if !runtime_missing {
        return None;
    }
    finding.basis.push(
        "This non-Steam game uses umu-run / Proton via umu-launcher, but the umu steamrt3 runtime directory (~/.local/share/umu/steamrt3) was not found."
            .into(),
    );
    Some(action(
        Operation::Trial,
        "umu.runtime",
        None,
        "Ensure `umu-launcher` (`umu-run`) is installed and initialize its Steam Linux Runtime container (run `umu-run --version` or launch once while online so `~/.local/share/umu/steamrt3` downloads).",
        &[
            "Without the steamrt3 runtime, standalone umu-run Proton launches cannot start offline or inside strict sandboxes.",
        ],
        None,
    ))
}

pub(super) fn eval_prefix_arch_mismatch(
    report: &AutomaticReport,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    use gsa_collect::collection::prefix_integrity::PrefixArch;
    use gsa_core::model::SettingValue;
    if !is_windows(report) || !facts.has_64bit_exe {
        return None;
    }
    let system_reg_win32 = report
        .system
        .telemetry
        .as_ref()
        .and_then(|t| t.prefix_integrity.as_ref())
        .and_then(|p| p.arch)
        == Some(PrefixArch::Win32);
    let bottles_win32 = report.configuration.game_declarations.get("bottles.arch")
        == Some(&SettingValue::Integer(32))
        || report.configuration.tools.get("bottles.arch_win32")
            == Some(&SettingValue::Boolean(true));
    if !system_reg_win32 && !bottles_win32 {
        return None;
    }
    let detail = if bottles_win32 && !system_reg_win32 {
        "Bottles bottle is configured as 32-bit (Arch: win32)"
    } else {
        "Wine prefix system.reg declares #arch=win32"
    };
    finding.basis.push(format!(
        "{detail}, while static PE inspection found a 64-bit Windows executable."
    ));
    Some(action(
        Operation::Trial,
        "prefix.arch",
        None,
        "Back up any local saves inside the prefix and recreate the Wine prefix / bottle as 64-bit (win64) so the 64-bit game executable can run.",
        &["A 32-bit Wine prefix cannot load 64-bit Windows binaries or 64-bit DXVK/VKD3D DLLs."],
        Some("Keep a backup of your original prefix folder before recreating it."),
    ))
}

pub(super) fn eval_prefix_dll_overrides(
    report: &AutomaticReport,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    use gsa_collect::collection::prefix_integrity::{PrefixDllKey, PrefixDllMode};
    if !is_windows(report) {
        return None;
    }
    let integrity = report
        .system
        .telemetry
        .as_ref()
        .and_then(|t| t.prefix_integrity.as_ref())?;
    let mut bad = Vec::new();
    for ov in &integrity.dll_overrides {
        let is_problematic = match ov.dll {
            PrefixDllKey::Dxgi | PrefixDllKey::D3d12 | PrefixDllKey::D3d12Core => {
                matches!(
                    ov.mode,
                    PrefixDllMode::NativeBuiltin | PrefixDllMode::Native
                )
            }
            PrefixDllKey::Nvapi64 | PrefixDllKey::Nvapi => {
                facts.has_nvidia && ov.mode == PrefixDllMode::Disabled
            }
        };
        if is_problematic {
            bad.push(format!("{}={}", ov.dll.name(), ov.mode.label()));
        }
    }
    if bad.is_empty() {
        return None;
    }
    let joined = bad.join(", ");
    finding.basis.push(format!(
        "Prefix user.reg [Software\\Wine\\DllOverrides] contains leftover overrides: {joined}."
    ));
    Some(action(
        Operation::Trial,
        "prefix.user_reg",
        None,
        &format!(
            "Review [Software\\Wine\\DllOverrides] in this prefix's user.reg and remove unintended entries ({joined}) so Proton's own DXVK, VKD3D-Proton, and NVAPI DLLs are not overridden or disabled."
        ),
        &[
            "Keep an override only if an intentional mod loader (such as OptiScaler, ReShade, or Special K) requires that exact DLL hook.",
        ],
        Some("Back up user.reg before editing so you can restore any removed override."),
    ))
}

pub(super) fn eval_retired_vkd3d_heap(
    report: &AutomaticReport,
    context: &Context,
    finding: &mut Finding,
) -> Option<Action> {
    if !is_windows(report) || !context.environment.contains_key("PROTON_VKD3D_HEAP") {
        return None;
    }
    finding.basis.push(
        "PROTON_VKD3D_HEAP is configured, but this experimental flag was retired and superseded by VKD3D-Proton 3.2+ and VKD3D_CONFIG."
            .into(),
    );
    if let Some(location) = edit_location(report) {
        Some(remove_env_action(
            "PROTON_VKD3D_HEAP",
            location,
            "PROTON_VKD3D_HEAP is retired and ignored by current Proton/VKD3D-Proton releases.",
            &[
                "VKD3D-Proton 3.2+ enables VK_EXT_descriptor_heap automatically when supported; use VKD3D_CONFIG=no_descriptor_heap only if you need to disable it.",
            ],
        ))
    } else {
        Some(action(
            Operation::Trial,
            "PROTON_VKD3D_HEAP",
            None,
            "Remove the retired PROTON_VKD3D_HEAP variable from your launch options.",
            &[
                "VKD3D-Proton 3.2+ handles VK_EXT_descriptor_heap via VKD3D_CONFIG rather than PROTON_VKD3D_HEAP.",
            ],
            None,
        ))
    }
}
