use super::super::catalog::Catalog;
use super::*;

pub(super) fn eval_power_wrapper(
    report: &AutomaticReport,
    finding: &mut Finding,
) -> Option<Action> {
    let host_caps = report.system.host_capabilities.as_ref()?;
    let location = wrapper_edit_location(report)?;
    let launcher_gamemode = report.launch.launcher_configuration.as_ref().and_then(|c| {
        c.controls
            .iter()
            .rev()
            .find(|ctrl| ctrl.key == launcher_config::LauncherControl::GameMode)
            .and_then(|ctrl| ctrl.value)
    });
    let chain_gamemode = report.launch.chain.wrappers.contains(&Wrapper::Gamemode);
    let misplaced_gamemode = report
        .launch
        .chain
        .steam_wrapper_argument
        .is_some_and(|a| a.wrapper() == Wrapper::Gamemode);
    let tool_gamemode = matches!(
        report
            .configuration
            .tools
            .get("gamemode.launcher_requested"),
        Some(
            gsa_core::model::SettingValue::Boolean(true)
                | gsa_core::model::SettingValue::Integer(1)
        )
    );
    let has_gamemode =
        chain_gamemode || misplaced_gamemode || launcher_gamemode == Some(true) || tool_gamemode;
    let chain_game_perf = report
        .launch
        .chain
        .wrappers
        .contains(&Wrapper::GamePerformance);
    let goverlay_game_perf =
        gsa_collect::collection::environment::goverlay_game_performance_enabled(report);
    let has_game_perf = chain_game_perf || goverlay_game_perf;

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
        if report.integration.launcher != Launcher::Steam
            && launcher_gamemode == Some(true)
            && chain_gamemode
        {
            let toggle_loc =
                gamemode_toggle_location(report.integration.launcher).unwrap_or(location);
            return Some(action(
                Operation::RemoveDeclaration,
                "gamemoderun",
                None,
                &format!(
                    "Remove gamemoderun from {location} and turn off GameMode in {toggle_loc}. Bazzite manages performance policies without GameMode."
                ),
                &[
                    "Keep it only if you explicitly installed a custom GameMode setup on this image.",
                ],
                Some(&format!(
                    "Restore gamemoderun in {location} and re-enable GameMode in {toggle_loc} to undo this change."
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

    // 1b. GameMode + game-performance overlap on amd-pstate-epp: prefer game-performance
    //     and remove competing GameMode CPU policy requests.
    let amd_pstate_epp = report
        .inspection
        .controllers
        .as_ref()
        .and_then(|c| c.power.as_ref())
        .is_some_and(|p| {
            p.policies_issue.is_none()
                && !p.policies.is_empty()
                && p.policies.iter().all(|pol| {
                    pol.driver
                        == gsa_collect::collection::controllers::power::CpuDriver::AmdPstateEpp
                })
        });
    if has_gamemode && has_game_perf && amd_pstate_epp && !is_sandboxed(report) {
        finding.basis.push(
            "Both GameMode and game-performance are requested while CPU scaling uses amd-pstate-epp."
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
                    "Turn off GameMode in {toggle_loc} and keep game-performance so GameMode and power-profiles-daemon do not compete over amd-pstate-epp governor/EPP policies."
                ),
                &[
                    "Keep GameMode only if you need its screensaver inhibition or custom hooks instead of game-performance.",
                ],
                Some(&format!("Re-enable GameMode in {toggle_loc} to undo.")),
            ));
        }
        return Some(action(
            Operation::RemoveDeclaration,
            "gamemoderun",
            None,
            &format!(
                "Remove gamemoderun from {location} and keep game-performance so GameMode and power-profiles-daemon do not compete over amd-pstate-epp governor/EPP policies."
            ),
            &[
                "Keep GameMode only if you need its screensaver inhibition or GAMEMODERUNEXEC wrapper instead of game-performance.",
            ],
            Some(&format!("Restore gamemoderun in {location} to undo.")),
        ));
    }

    let falcond_observed = report.inspection.controllers.as_ref().is_some_and(|c| {
        c.falcond.is_some()
            || c.observed
                .contains(&gsa_collect::collection::controllers::Controller::Falcond)
            || c.name_only
                .contains(&gsa_collect::collection::controllers::Controller::Falcond)
    });
    let ananicy_observed = report.inspection.controllers.as_ref().is_some_and(|c| {
        c.observed
            .contains(&gsa_collect::collection::controllers::Controller::AnanicyCpp)
            || c.name_only
                .contains(&gsa_collect::collection::controllers::Controller::AnanicyCpp)
    });

    // 2. Prefer game-performance when installed (standard on CachyOS and compatible setups).
    if host_caps.game_performance_installed {
        if has_game_perf {
            finding.basis.push(
                if goverlay_game_perf && !chain_game_perf {
                    "game-performance wrapper is installed and already enabled in your selected GOverlay profile."
                } else {
                    "game-performance wrapper is installed and already requested for this game."
                }
                .into(),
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
        let gsa_run_supported_launcher = matches!(
            report.integration.launcher,
            Launcher::Steam | Launcher::Lutris | Launcher::Heroic | Launcher::Faugus
        );
        if !has_gamemode
            && !falcond_observed
            && (gsa_run_supported_launcher
                || uses_gsa_run(report)
                || !host_caps.gamemoderun_installed)
            && !is_sandboxed(report)
        {
            finding.basis.push(
                "The game-performance wrapper is installed on this host and no CPU power wrapper is currently configured for this game."
                    .into(),
            );
            let instruction = if report.integration.launcher == Launcher::Steam {
                if uses_gsa_run(report) || uses_goverlay_per_game(report) {
                    format!(
                        "Enable game-performance in {location} to switch power-profiles-daemon or tuned-ppd to performance during play."
                    )
                } else {
                    format!(
                        "Add game-performance before %command% in {location} (for example, game-performance %command%) to switch power-profiles-daemon or tuned-ppd to performance during play."
                    )
                }
            } else {
                format!(
                    "Enable or add the game-performance command wrapper in {location} to switch power-profiles-daemon or tuned-ppd to performance during play."
                )
            };
            return Some(action(
                Operation::Set,
                "game-performance",
                Some(Value::Boolean(true)),
                &instruction,
                &[
                    "Requires an active power-profiles-daemon or tuned-ppd service supporting the performance profile.",
                    "Avoid combining game-performance with gamemoderun.",
                ],
                Some(&format!("Remove game-performance from {location} to undo.")),
            ));
        }
    }

    // 3. Otherwise recommend gamemoderun when installed, not Bazzite/SteamOS, and neither competing
    //    controllers nor sched_ext are managing CPU policies.
    if host_caps.gamemoderun_installed
        && !matches!(
            host_caps.distro,
            Some(DistroFamily::Bazzite | DistroFamily::Steamos)
        )
        && !has_game_perf
        && !ananicy_observed
        && !falcond_observed
        && !host_caps.sched_ext_active
        && !is_sandboxed(report)
    {
        if report.integration.launcher == Launcher::Steam || uses_gsa_run(report) {
            if !has_gamemode {
                finding.basis.push(
                    "gamemoderun is installed on this host and neither ananicy-cpp nor falcond was observed managing CPU policies."
                        .into(),
                );
                let instruction = if uses_gsa_run(report) || uses_goverlay_per_game(report) {
                    format!(
                        "Enable GameMode in {location} to apply GameMode performance tuning during play."
                    )
                } else {
                    format!(
                        "Add gamemoderun before %command% in {location} (for example, gamemoderun %command%) to apply GameMode performance tuning during play."
                    )
                };
                return Some(action(
                    Operation::Set,
                    "gamemoderun",
                    Some(Value::Boolean(true)),
                    &instruction,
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

pub(super) fn eval_scaling_driver_policy_many(
    report: &AutomaticReport,
    context: &Context,
    rule: &super::super::catalog::Rule,
    catalog: &Catalog,
) -> Vec<(Finding, Option<Action>)> {
    use gsa_collect::collection::{
        controllers::power::{CpuDriver, Governor},
        system::CpuVendor,
    };

    let mut results = Vec::new();
    let Some(power) = report
        .inspection
        .controllers
        .as_ref()
        .and_then(|c| c.power.as_ref())
    else {
        return results;
    };
    if power.policies_issue.is_some() || power.policies.is_empty() {
        return results;
    }

    let acpi_powersave = power
        .policies
        .iter()
        .any(|p| p.driver == CpuDriver::AcpiCpufreq && p.governor == Some(Governor::Powersave));
    if acpi_powersave {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        finding.basis.push(
            "CPU scaling uses legacy `acpi-cpufreq` with the `powersave` governor, which pins CPU frequency to minimum."
                .into(),
        );
        results.push((
            finding,
            Some(action(
                Operation::Trial,
                "cpu.scaling_governor",
                None,
                "Switch the CPU scaling governor from `powersave` to `schedutil` (or `performance` during gaming) via cpupower, tuned, or GameMode.",
                &[
                    "Unlike intel_pstate or amd-pstate-epp, acpi-cpufreq `powersave` locks clocks at the lowest P-state rather than scaling dynamically.",
                ],
                Some("Restore `powersave` if battery life is prioritized over gaming performance."),
            )),
        ));
    }

    let is_amd_cpu = report
        .system
        .telemetry
        .as_ref()
        .and_then(|t| t.cpu_topology.as_ref())
        .and_then(|topo| topo.vendor)
        == Some(CpuVendor::Amd);
    let kernel_supports_amd_pstate_epp = report
        .system
        .kernel
        .as_deref()
        .and_then(|k| {
            let mut parts = k.split(['.', '-', ' ']);
            let major = parts.next()?.parse::<u32>().ok()?;
            let minor = parts.next()?.parse::<u32>().ok()?;
            Some((major, minor) >= (6, 3))
        })
        .unwrap_or(true);
    let uses_acpi_cpufreq = power
        .policies
        .iter()
        .any(|p| p.driver == CpuDriver::AcpiCpufreq);
    if is_amd_cpu && kernel_supports_amd_pstate_epp && uses_acpi_cpufreq {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        finding.basis.push(
            "An AMD CPU is running with the legacy `acpi-cpufreq` scaling driver instead of `amd-pstate-epp`."
                .into(),
        );
        results.push((
            finding,
            Some(action(
                Operation::Trial,
                "cpu.scaling_driver",
                None,
                "On AMD Zen 2 or newer CPUs, enable ACPI CPPC in BIOS/UEFI and pass `amd_pstate=active` on the kernel command line to use `amd-pstate-epp` for finer boost and EPP control.",
                &["Applies to modern AMD Ryzen CPUs (Zen 2+ with CPPC); older pre-Zen AMD CPUs lack CPPC and stay on acpi-cpufreq."],
                Some("Remove `amd_pstate=active` from your kernel command line to revert to acpi-cpufreq."),
            )),
        ));
    }

    results
}

pub(super) fn eval_amd_x3d_vcache_mode(
    report: &AutomaticReport,
    context: &Context,
    finding: &mut Finding,
) -> Option<Action> {
    use gsa_collect::collection::host_health::AmdX3dMode;
    let telemetry = report.system.telemetry.as_ref()?;
    if !telemetry
        .cpu_topology
        .as_ref()
        .is_some_and(|t| t.amd_x3d_dual_ccd)
    {
        return None;
    }
    match telemetry.amd_x3d_mode {
        Some(AmdX3dMode::Cache) => None,
        Some(AmdX3dMode::Frequency) => {
            finding.basis.push(
                "Dual-CCD AMD Ryzen X3D topology detected and `amd_x3d_mode` is set to `frequency` instead of `cache`."
                    .into(),
            );
            Some(action(
                Operation::Trial,
                "amd_x3d_mode",
                None,
                "Switch `/sys/bus/platform/drivers/amd_x3d_vcache/*/amd_x3d_mode` to `cache` while gaming (or configure `WINE_CPU_TOPOLOGY` to pin threads to the V-Cache CCD) so games prefer the 3D V-Cache cores.",
                &[
                    "In `frequency` mode, the scheduler prefers the higher-clock non-3D CCD rather than the larger L3 V-Cache CCD.",
                ],
                Some(
                    "Restore `amd_x3d_mode` to `frequency` after gaming if compute workloads need peak clock speeds.",
                ),
            ))
        }
        Some(AmdX3dMode::Other) | None => {
            if !is_windows(report) || context.environment.contains_key("WINE_CPU_TOPOLOGY") {
                return None;
            }
            finding.basis.push(
                "Dual-CCD AMD Ryzen X3D topology detected without `amd_x3d_vcache` `cache` mode or explicit `WINE_CPU_TOPOLOGY` pinning."
                    .into(),
            );
            Some(action(
                Operation::Trial,
                "WINE_CPU_TOPOLOGY",
                None,
                "If a game shows cross-CCD scheduling jitter on this dual-CCD X3D CPU, use Linux 6.13+ `amd_x3d_vcache` (`cache` mode) or pin Wine threads to one CCD with `WINE_CPU_TOPOLOGY`.",
                &[
                    "Modern kernels/Proton often schedule cleanly without manual pinning; apply only if a game spans both CCDs poorly.",
                ],
                Some("Remove `WINE_CPU_TOPOLOGY` to restore default CPU visibility."),
            ))
        }
    }
}

pub(super) fn eval_hybrid_pe_topology(
    report: &AutomaticReport,
    context: &Context,
    finding: &mut Finding,
) -> Option<Action> {
    if !is_windows(report)
        || context.environment.contains_key("WINE_CPU_TOPOLOGY")
        || !report
            .system
            .telemetry
            .as_ref()
            .and_then(|t| t.cpu_topology.as_ref())
            .is_some_and(|t| t.hybrid_pe)
    {
        return None;
    }
    finding.basis.push(
        "Hybrid Intel P-core + E-core CPU topology detected and `WINE_CPU_TOPOLOGY` is unset."
            .into(),
    );
    Some(action(
        Operation::Trial,
        "WINE_CPU_TOPOLOGY",
        None,
        "If this game stutters or schedules render threads onto Intel E-cores, test setting `WINE_CPU_TOPOLOGY` to your P-core logical CPU IDs.",
        &[
            "Modern Linux kernels with EEVDF and Intel Thread Director handle many games automatically; apply only if E-core scheduling hurts frame pacing.",
        ],
        Some("Remove `WINE_CPU_TOPOLOGY` to restore all logical CPUs."),
    ))
}

pub(super) fn eval_flatpak_sandbox_overrides_many(
    report: &AutomaticReport,
    context: &Context,
    facts: &super::super::facts::FactView<'_>,
    rule: &super::super::catalog::Rule,
    catalog: &Catalog,
) -> Vec<(Finding, Option<Action>)> {
    let mut results = Vec::new();
    if !is_flatpak(report) {
        return results;
    }
    let Some(ov) = report
        .system
        .telemetry
        .as_ref()
        .and_then(|t| t.flatpak_overrides.as_ref())
    else {
        return results;
    };

    let ntsync_needed = report
        .system
        .host_capabilities
        .as_ref()
        .is_some_and(|c| c.ntsync_device)
        || proton_enabled(facts, PKey::UseNtsync);
    if ov.has_device_all == Some(false) && ntsync_needed {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        finding.basis.push(
            "Flatpak sandbox overrides lack `devices=all`, blocking `/dev/ntsync` inside the sandbox."
                .into(),
        );
        results.push((
            finding,
            Some(action(
                Operation::Trial,
                "flatpak.device_all",
                None,
                "Grant `--device=all` in Flatseal (or `flatpak override --user --device=all <app-id>`) so the Flatpak launcher can access `/dev/ntsync`.",
                &["Without `--device=all`, Flatpak's default `--device=dri` hides `/dev/ntsync` even when the host kernel loads ntsync."],
                Some("Reset the device override in Flatseal (`--nodevice=all`) to undo."),
            )),
        ));
    }

    let mut missing_fs = Vec::new();
    if ov.game_dir_accessible == Some(false) {
        missing_fs.push("game installation directory");
    }
    if ov.mangohud_configfile_accessible == Some(false) {
        missing_fs.push("MANGOHUD_CONFIGFILE");
    }
    if ov.dxvk_config_file_accessible == Some(false) {
        missing_fs.push("DXVK_CONFIG_FILE");
    }
    if !missing_fs.is_empty() {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        let list = missing_fs.join(", ");
        finding.basis.push(format!(
            "Flatpak sandbox `filesystems=` overrides do not cover: {list}."
        ));
        results.push((
            finding,
            Some(action(
                Operation::Trial,
                "flatpak.filesystems",
                None,
                &format!(
                    "Add `filesystems=` access in Flatseal (or `flatpak override --user --filesystem=... <app-id>`) for {list} so the sandboxed launcher can read those paths."
                ),
                &["Grant only the specific external library or config directories needed rather than broad host permissions."],
                Some("Remove the added filesystem override in Flatseal to undo."),
            )),
        ));
    }

    let wayland_requested =
        proton_enabled(facts, PKey::EnableWayland) || proton_enabled(facts, PKey::UseWayland);
    if ov.has_wayland_socket == Some(false) && wayland_requested {
        let mut finding = super::super::finding_base(rule, report, context, catalog);
        finding.basis.push(
            "PROTON_ENABLE_WAYLAND/PROTON_USE_WAYLAND is enabled, but Flatpak sandbox overrides lack `sockets=wayland`."
                .into(),
        );
        results.push((
            finding,
            Some(action(
                Operation::Trial,
                "flatpak.wayland_socket",
                None,
                "Enable `--socket=wayland` in Flatseal (or `flatpak override --user --socket=wayland <app-id>`) so Wine's native Wayland driver can connect to your compositor.",
                &["Keep `--socket=wayland` off only if you intend to run under XWayland instead."],
                Some("Remove `--socket=wayland` in Flatseal to undo."),
            )),
        ));
    }

    results
}

pub(super) fn eval_low_disk_space(
    report: &AutomaticReport,
    finding: &mut Finding,
) -> Option<Action> {
    const GIB: u64 = 1024 * 1024 * 1024;
    const WARN_BYTES: u64 = 5 * GIB;
    const CRIT_BYTES: u64 = 2 * GIB;

    let disk = report
        .system
        .telemetry
        .as_ref()
        .and_then(|t| t.disk_free.as_ref())?;
    let mut tight = Vec::new();
    let mut any_critical = false;
    for (label, opt) in [
        ("game library drive", disk.game_free_bytes),
        ("Wine prefix drive", disk.prefix_free_bytes),
        (
            "shader cache drive ($XDG_CACHE_HOME)",
            disk.cache_free_bytes,
        ),
    ] {
        if let Some(bytes) = opt
            && bytes < WARN_BYTES
        {
            if bytes < CRIT_BYTES {
                any_critical = true;
            }
            let gib = (bytes as f64) / (GIB as f64);
            tight.push(format!("{label} ({gib:.1} GiB free)"));
        }
    }
    if tight.is_empty() {
        return None;
    }
    finding.basis.push(format!(
        "Low free disk space detected (< 5 GiB{}): {}.",
        if any_critical {
            ", critical < 2 GiB"
        } else {
            ""
        },
        tight.join(", ")
    ));
    Some(action(
        Operation::Trial,
        "system.disk_space",
        None,
        "Free up disk space on the affected filesystem(s) before launching so shader caches, Wine prefix writes, and game saves do not run out of space.",
        &[
            "Low free space on cache or prefix drives can cause shader compilation failures, corrupted saves, or sudden crashes.",
        ],
        None,
    ))
}

pub(super) fn eval_memory_swap_health(
    report: &AutomaticReport,
    finding: &mut Finding,
) -> Option<Action> {
    const SIXTEEN_GIB_KIB: u64 = 16_800_000;
    let mem = report
        .system
        .telemetry
        .as_ref()
        .and_then(|t| t.memory.as_ref())?;

    if mem.mem_total_kib.is_some_and(|m| m <= SIXTEEN_GIB_KIB)
        && mem.swap_total_kib == Some(0)
        && !mem.has_zram_swap
        && !mem.has_disk_swap
    {
        let gib = (mem.mem_total_kib.unwrap_or(0) as f64) / (1024.0 * 1024.0);
        finding.basis.push(format!(
            "Host has {gib:.1} GiB RAM (<= 16 GiB) with SwapTotal=0 and no ZRAM or disk swap configured."
        ));
        return Some(action(
            Operation::Trial,
            "system.memory_swap",
            None,
            "Enable ZRAM (for example via `zram-generator`) or configure a swapfile so memory spikes during shader compilation or modern games do not trigger abrupt OOM kills.",
            &[
                "Systems with 16 GiB RAM or less can exhaust physical memory when running Proton, DXVK/VKD3D, and background browsers simultaneously.",
            ],
            None,
        ));
    }

    // Exempt intentional high ZRAM swappiness (e.g. 150); flag only disk-only swap with high swappiness.
    if mem.has_disk_swap
        && !mem.has_zram_swap
        && let Some(swappiness) = mem.swappiness
        && swappiness > 60
    {
        finding.basis.push(format!(
            "Disk-only swap is active without ZRAM while vm.swappiness={swappiness} (> 60)."
        ));
        return Some(action(
            Operation::Trial,
            "vm.swappiness",
            None,
            &format!(
                "Lower `vm.swappiness` (currently {swappiness}) to `10`–`20` in `/etc/sysctl.d/` (or switch to ZRAM) to avoid aggressive disk swapping during gameplay."
            ),
            &[
                "High swappiness values (such as 100–150) are intended for ZRAM rather than disk-backed swapfiles or partitions.",
            ],
            Some("Remove the sysctl override to restore your distro's default vm.swappiness."),
        ));
    }

    None
}

pub(super) fn eval_headless_display(
    report: &AutomaticReport,
    finding: &mut Finding,
) -> Option<Action> {
    let disp = report
        .system
        .telemetry
        .as_ref()
        .and_then(|t| t.displays.as_ref())?;
    if disp.connected_count != 0 {
        return None;
    }
    finding.basis.push(
        "DRM sysfs connector inspection found 0 connected physical displays (`connected_count == 0`)."
            .into(),
    );
    Some(action(
        Operation::Trial,
        "system.display",
        None,
        "Connect a display (or configure a virtual display / Gamescope output mode) if fullscreen mode or resolution detection fails in this headless environment.",
        &[
            "Ignore if intentionally running on a headless streaming/cloud host with a virtual compositor output.",
        ],
        None,
    ))
}
