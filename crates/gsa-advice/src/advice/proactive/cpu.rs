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
