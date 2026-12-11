use super::*;
use controllers::{Controller, power};
use gsa_collect::collection::test_fixtures::*;

const GAME_NAME: &str = "PRIVATE_SYNTHETIC_GAME.exe";
const PROFILES: &str = "/fixture/share/falcond/profiles";

fn fixture() -> (Memory, Game) {
    let mut host = Memory::default();
    steam(&mut host);
    let mut game = selected(&host, "steam-native");
    let executable = game.installation.join(GAME_NAME);
    host.put(&executable, b"synthetic, never executed");
    game.executable = Some(executable);
    host.put(
        "/fixture/config/gamemode.ini",
        "[general]\ndesiredgov=performance\ndefaultgov=powersave\nrenice=0\n",
    );
    host.put(
        "/fixture/sys/devices/system/cpu/cpufreq/policy0/scaling_driver",
        "intel_pstate\n",
    );
    host.put(
        "/fixture/sys/devices/system/cpu/cpufreq/policy0/scaling_governor",
        "powersave\n",
    );
    host.put(
        "/fixture/sys/devices/system/cpu/cpufreq/policy0/energy_performance_preference",
        "balance_performance\n",
    );
    host.put("/fixture/proc/111/comm", "power-profiles-\n");
    host.aliases.insert(
        "/fixture/proc/111/exe".into(),
        "/fixture/bin/power-profiles-daemon".into(),
    );
    host.put("/fixture/proc/112/comm", "falcond\n");
    host.aliases.insert(
        "/fixture/proc/112/exe".into(),
        "/fixture/bin/falcond".into(),
    );
    host.put(
        "/fixture/etc/falcond/config.conf",
        "enable_performance_mode=true\nprofile_mode=none\n",
    );
    host.put(format!("{PROFILES}/PRIVATE_PROFILE.conf"), format!("name=\"{GAME_NAME}\"\nperformance_mode=true\nstart_script=\"PRIVATE_SCRIPT --PRIVATE_TOKEN\"\n"));
    (host, game)
}
fn collect(host: &impl Host, game: &Game) -> AutomaticReport {
    let mut report = gsa_advice::test_fixtures::advice_report_fixture(900_000_001, false);
    report.game.key = crate::tests::capture().game.key;
    report.launch.chain.status = ChainStatus::Supported;
    report.launch.chain.wrappers = vec![Wrapper::Gamemode, Wrapper::GamePerformance];
    report.inspection.controllers = Some(controllers::collect_game(
        &mut Collector::new(host),
        &paths(),
        game,
    ));
    report
}
fn finding(report: &AutomaticReport, id: &str) -> Option<gsa_advice::advice::Finding> {
    gsa_advice::advice::assess(report, false)
        .unwrap()
        .findings
        .into_iter()
        .find(|f| f.rule_id == id)
}
fn reference_wrapper(report: &mut AutomaticReport) {
    // Synthetic capture of reviewed file identity; no upstream script is bundled/executed.
    report
        .inspection
        .controllers
        .as_mut()
        .unwrap()
        .power
        .as_mut()
        .unwrap()
        .game_performance = Some(power::WrapperFile {
        sha256: power::WRAPPER_HASH.into(),
        size: 878,
    });
}

#[test]
fn controller_advice_reconciles_only_the_selected_per_game_gamemode_switch() {
    use environment::{GoverlayGamemode as Switch, GoverlayScope};
    let with_profile = gsa_advice::test_fixtures::gamemode_example();
    let mut priority = gsa_advice::test_fixtures::controllers_overlap_example();
    priority.launch.chain.wrappers.push(Wrapper::Goverlay);
    priority.launch.goverlay_profiles = with_profile.launch.goverlay_profiles.clone();
    for (original, ids) in [
        (
            with_profile,
            vec!["cpu.gamemode_power_profile", "cpu.gamemode_falcond"],
        ),
        (priority, vec!["cpu.gamemode_ananicy_priority"]),
    ] {
        for scope in [
            GoverlayScope::PerGame,
            GoverlayScope::Global,
            GoverlayScope::BesideWrapper,
        ] {
            for switch in [
                Some(Switch::On),
                Some(Switch::Off),
                Some(Switch::OtherValue),
                None,
            ] {
                let mut report = original.clone();
                let profile = &mut report.launch.goverlay_profiles[0];
                profile.scope = scope;
                profile.selected.gamemode = switch;
                profile.selected.tweaks_enabled = false;
                let mut global = profile.selected.clone();
                global.gamemode = Some(Switch::On);
                profile.unselected_global = Some(global);
                let update_checkbox = scope == GoverlayScope::PerGame && switch == Some(Switch::On);
                for id in &ids {
                    let found = finding(&report, id).unwrap();
                    assert_eq!(found.status, gsa_advice::advice::Status::Conditional);
                    let action = found.action.unwrap();
                    assert_eq!(action.target, "gamemoderun");
                    assert_eq!(action.instruction.contains("gamemode=0"), update_checkbox);
                    assert_eq!(
                        action.rollback.as_ref().unwrap().contains("checkbox"),
                        update_checkbox
                    );
                    assert!(action.instruction.contains("%command%"));
                }
                report.assessment.advice =
                    Some(gsa_advice::advice::assess(&report, false).unwrap());
                let view = crate::ReportView::project(report, crate::AttemptToken(188)).unwrap();
                for row in view
                    .settings
                    .iter()
                    .filter(|s| s.change.is_some() && s.title.starts_with("GameMode ·"))
                {
                    let targets = &row.change.as_ref().unwrap().targets;
                    assert_eq!(
                        targets.iter().any(|s| s.starts_with("GOverlay")),
                        update_checkbox
                    );
                    assert_eq!(row.priority, crate::FindingPriority::Medium);
                }
            }
        }
        for case in 0..5 {
            let mut report = original.clone();
            match case {
                0 => report
                    .launch
                    .chain
                    .wrappers
                    .retain(|w| *w != Wrapper::Gamemode),
                1 => report.launch.chain.wrappers.push(Wrapper::Gamemode),
                2 => report.integration.installation = InstallationKind::Flatpak,
                3 => report.integration.launcher = Launcher::Heroic,
                _ => report.launch.chain.status = ChainStatus::Unsupported,
            }
            for id in &ids {
                assert!(finding(&report, id).is_none(), "{id}: {case}");
            }
        }
    }
}

#[test]
fn sysfs_page_sized_metadata_allows_short_values_but_rejects_oversized_content() {
    struct SysfsPages(Memory);
    impl Host for SysfsPages {
        fn read(&self, path: &Path, limit: u64) -> Result<Data, CollectionIssue> {
            // Linux sysfs attributes advertise a page as their size, independent
            // of the bytes returned. Exercise the same admission as ReadOnly.
            if path.starts_with("/fixture/sys/devices/system/cpu/cpufreq") && limit < 65_536 {
                return Err(CollectionIssue::TooLarge);
            }
            self.0.read(path, limit)
        }
        fn list(&self, path: &Path) -> Result<Vec<Entry>, CollectionIssue> {
            self.0.list(path)
        }
        fn resolve_root(&self, path: &Path) -> Result<PathBuf, CollectionIssue> {
            self.0.resolve_root(path)
        }
    }
    let (host, game) = fixture();
    let mut host = SysfsPages(host);
    let report = collect(&host, &game);
    let policy = report
        .inspection
        .controllers
        .as_ref()
        .unwrap()
        .power
        .as_ref()
        .unwrap();
    assert!(policy.policies_issue.is_none());
    assert_eq!(policy.policies.len(), 1);
    assert_eq!(policy.policies[0].driver, power::CpuDriver::IntelPstate);
    assert_eq!(
        policy.policies[0].governor,
        Some(power::Governor::Powersave)
    );
    assert!(policy.policies[0].epp_available);
    host.0.put(
        "/fixture/sys/devices/system/cpu/cpufreq/policy0/scaling_driver",
        "x".repeat(129),
    );
    let mut report = collect(&host, &game);
    reference_wrapper(&mut report);
    let policy = report
        .inspection
        .controllers
        .as_ref()
        .unwrap()
        .power
        .as_ref()
        .unwrap();
    assert_eq!(policy.policies_issue, Some(CollectionIssue::TooLarge));
    assert!(finding(&report, "cpu.gamemode_power_profile").is_none());
}

#[test]
fn controller_collection_retains_only_allowed_settings_and_never_exports_scripts_or_names() {
    let (mut host, game) = fixture();
    host.put(
        "/fixture/bin/game-performance",
        "unverified synthetic wrapper PRIVATE_TOKEN",
    );
    let report = collect(&host, &game);
    let collected = report.inspection.controllers.as_ref().unwrap();
    assert!(
        collected
            .observed
            .contains(&Controller::PowerProfilesDaemon)
    );
    let power = collected.power.as_ref().unwrap();
    assert_eq!(power.policies.len(), 1);
    assert!(!power::verified_wrapper(power));
    assert_eq!(
        controllers::power::governor(collected, power::PowerKey::DesiredGovernor),
        Some((
            power::Governor::Performance,
            controllers::ConfigSource::User
        ))
    );
    let config = collected.falcond.as_ref().unwrap();
    assert_eq!(config.matches.len(), 1);
    assert!(config.matches[0].selected_executable);
    assert_eq!(config.matches[0].performance_mode, Some(true));
    assert_eq!(config.matches[0].sources.len(), 1);
    assert!(finding(&report, "cpu.gamemode_power_profile").is_none());
    assert!(finding(&report, "cpu.gamemode_falcond").is_some());
    let mut report = report;
    report.assessment.advice = Some(gsa_advice::advice::assess(&report, false).unwrap());
    for output in [
        serde_json::to_string(&report).unwrap(),
        presentation::text(&report),
    ] {
        assert!(!output.contains("PRIVATE") && !output.contains("/fixture/"));
    }
    assert!(
        !host
            .opened
            .borrow()
            .iter()
            .any(|p| p.to_string_lossy().contains("PRIVATE_SCRIPT"))
    );
}

#[test]
fn intel_power_disagreement_needs_each_positive_clue_and_remains_conditional() {
    let (host, game) = fixture();
    let mut report = collect(&host, &game);
    reference_wrapper(&mut report);
    let finding = finding(&report, "cpu.gamemode_power_profile").unwrap();
    assert_eq!(finding.status, gsa_advice::advice::Status::Conditional);
    let action = finding.action.unwrap();
    assert_eq!(action.target, "gamemoderun");
    assert!(action.instruction.contains("Keep game-performance"));
    assert!(
        action
            .conditions
            .iter()
            .any(|c| c.contains("GAMEMODERUNEXEC"))
    );
    assert!(action.conditions.iter().any(|c| c.contains("Intel")));
    for case in 0..14 {
        let mut r = report.clone();
        match case {
            0 => r.launch.chain.wrappers.retain(|w| *w != Wrapper::Gamemode),
            1 => r
                .launch
                .chain
                .wrappers
                .retain(|w| *w != Wrapper::GamePerformance),
            2 => r.launch.chain.status = ChainStatus::Unsupported,
            3 => r.integration.installation = InstallationKind::Flatpak,
            4 => r
                .inspection
                .controllers
                .as_mut()
                .unwrap()
                .observed
                .retain(|v| *v != Controller::PowerProfilesDaemon),
            5 => {
                r.inspection
                    .controllers
                    .as_mut()
                    .unwrap()
                    .power
                    .as_mut()
                    .unwrap()
                    .game_performance
                    .as_mut()
                    .unwrap()
                    .sha256 = "0".repeat(64)
            }
            6 => {
                r.inspection
                    .controllers
                    .as_mut()
                    .unwrap()
                    .power
                    .as_mut()
                    .unwrap()
                    .game_performance
                    .as_mut()
                    .unwrap()
                    .size += 1
            }
            7 => {
                r.inspection
                    .controllers
                    .as_mut()
                    .unwrap()
                    .power
                    .as_mut()
                    .unwrap()
                    .policies[0]
                    .driver = power::CpuDriver::AmdPstateEpp
            }
            8 => {
                r.inspection
                    .controllers
                    .as_mut()
                    .unwrap()
                    .power
                    .as_mut()
                    .unwrap()
                    .policies[0]
                    .epp_available = false
            }
            9 => {
                r.inspection
                    .controllers
                    .as_mut()
                    .unwrap()
                    .power
                    .as_mut()
                    .unwrap()
                    .policies_issue = Some(CollectionIssue::Unreadable)
            }
            10 => r
                .inspection
                .controllers
                .as_mut()
                .unwrap()
                .power
                .as_mut()
                .unwrap()
                .gamemode[0]
                .values
                .insert(
                    power::PowerKey::DesiredGovernor,
                    Some(power::Governor::Powersave),
                )
                .map(|_| ())
                .unwrap(),
            11 => r
                .inspection
                .controllers
                .as_mut()
                .unwrap()
                .power
                .as_mut()
                .unwrap()
                .gamemode[0]
                .values
                .clear(),
            12 => r.launch.chain.wrappers.push(Wrapper::Gamemode),
            _ => r.integration.launcher = Launcher::Lutris,
        }
        assert!(
            self::finding(&r, "cpu.gamemode_power_profile").is_none(),
            "case {case}"
        );
    }
    report.guard.state = gsa_collect::guard::GuardState::Aborted;
    report.guard.reason = Some(gsa_collect::guard::GuardReason::MissingInsight);
    let stopped = self::finding(&report, "cpu.gamemode_power_profile").unwrap();
    assert_eq!(
        stopped.status,
        gsa_advice::advice::Status::CollectionIncomplete
    );
    assert!(stopped.action.is_none());
}

#[test]
fn power_config_precedence_never_guesses_empty_quoted_or_unsupported_values() {
    let (mut host, game) = fixture();
    host.put(
        "/fixture/share/gamemode/gamemode.ini",
        "[general]\ndesiredgov=performance\n",
    );
    for value in [
        "",
        "\"performance\"",
        "PRIVATE_GOV",
        "performance # inline",
        "powersave",
    ] {
        host.put(
            "/fixture/config/gamemode.ini",
            format!("[general]\ndesiredgov={value}\n"),
        );
        let mut r = collect(&host, &game);
        reference_wrapper(&mut r);
        assert!(
            finding(&r, "cpu.gamemode_power_profile").is_none(),
            "{value}"
        );
        assert!(!serde_json::to_string(&r).unwrap().contains("PRIVATE_GOV"));
    }
    host.put("/fixture/config/gamemode.ini", "[general]\nrenice=0\n");
    let mut r = collect(&host, &game);
    reference_wrapper(&mut r);
    assert!(finding(&r, "cpu.gamemode_power_profile").is_some());
    host.put(
        "/fixture/config/gamemode.ini",
        "[general]\ndesiredgov=performance\ndesiredgov=powersave\n",
    );
    let mut r = collect(&host, &game);
    reference_wrapper(&mut r);
    assert!(finding(&r, "cpu.gamemode_power_profile").is_none());
}

#[test]
fn falcond_user_fields_override_by_name_and_selected_mode_not_filename() {
    let (mut host, game) = fixture();
    host.put(
        format!("{PROFILES}/user/UNRELATED_FILENAME.conf"),
        format!(
            "name=\"{}\"\nperformance_mode=false\n",
            GAME_NAME.to_ascii_lowercase()
        ),
    );
    let r = collect(&host, &game);
    assert_eq!(
        r.inspection
            .controllers
            .as_ref()
            .unwrap()
            .falcond
            .as_ref()
            .unwrap()
            .matches[0]
            .performance_mode,
        Some(false)
    );
    assert!(finding(&r, "cpu.gamemode_falcond").is_none());
    host.put(
        format!("{PROFILES}/user/UNRELATED_FILENAME.conf"),
        format!("name=\"{GAME_NAME}\"\nstart_script=\"PRIVATE_SCRIPT\"\n"),
    );
    let r = collect(&host, &game);
    let profile = &r
        .inspection
        .controllers
        .as_ref()
        .unwrap()
        .falcond
        .as_ref()
        .unwrap()
        .matches[0];
    assert_eq!(profile.performance_mode, Some(true));
    assert_eq!(profile.sources.len(), 2);
    assert!(profile.sources[1].user_override);
    assert!(finding(&r, "cpu.gamemode_falcond").is_some());
    host.put(
        "/fixture/etc/falcond/config.conf",
        "enable_performance_mode=true\nprofile_mode=handheld\n",
    );
    host.put(
        format!("{PROFILES}/handheld/game.conf"),
        format!("name=\"{GAME_NAME}\"\nperformance_mode=false\n"),
    );
    assert!(finding(&collect(&host, &game), "cpu.gamemode_falcond").is_none());
}

#[test]
fn falcond_missing_conflicting_and_unrelated_profiles_do_not_enable_advice() {
    for case in 0..10 {
        let (mut host, game) = fixture();
        match case {
            0 => host.put(
                "/fixture/etc/falcond/config.conf",
                "enable_performance_mode=false\nprofile_mode=none\n",
            ),
            1 => host.put("/fixture/etc/falcond/config.conf", "profile_mode=none\n"),
            2 => host.put(
                "/fixture/etc/falcond/config.conf",
                "enable_performance_mode=true\n",
            ),
            3 => host.put(
                format!("{PROFILES}/PRIVATE_PROFILE.conf"),
                "name=unrelated.exe\nperformance_mode=true\n",
            ),
            4 => host.put(
                format!("{PROFILES}/PRIVATE_PROFILE.conf"),
                "name=proton\nperformance_mode=true\n",
            ),
            5 => host.put(
                format!("{PROFILES}/PRIVATE_PROFILE.conf"),
                format!("name=\"{GAME_NAME}\"\n"),
            ),
            6 => host.put(
                format!("{PROFILES}/duplicate.conf"),
                format!(
                    "name=\"{}\"\nperformance_mode=false\n",
                    GAME_NAME.to_ascii_lowercase()
                ),
            ),
            7 => host.put(
                format!("{PROFILES}/PRIVATE_PROFILE.conf"),
                format!("name=\"{GAME_NAME}\"\nperformance_mode=\"true\"\n"),
            ),
            8 => host.put(
                format!("{PROFILES}/PRIVATE_PROFILE.conf"),
                format!("name=\"{GAME_NAME}\"\nstart_script='''\nperformance_mode=true\n'''"),
            ),
            _ => {
                host.aliases.insert(
                    format!("{PROFILES}/symlink.conf").into(),
                    "/PRIVATE_OUTSIDE.conf".into(),
                );
            }
        }
        assert!(
            finding(&collect(&host, &game), "cpu.gamemode_falcond").is_none(),
            "case {case}"
        );
    }
    let (host, game) = fixture();
    for case in 0..3 {
        let mut r = collect(&host, &game);
        match case {
            0 => r
                .inspection
                .controllers
                .as_mut()
                .unwrap()
                .observed
                .retain(|c| *c != Controller::Falcond),
            1 => {
                r.inspection
                    .controllers
                    .as_mut()
                    .unwrap()
                    .falcond
                    .as_mut()
                    .unwrap()
                    .profile_mode = None
            }
            _ => r.integration.launcher = Launcher::Lutris,
        }
        assert!(
            finding(&r, "cpu.gamemode_falcond").is_none(),
            "captured condition {case}"
        );
    }
}

#[test]
fn controller_cards_show_exact_values_yellow_conditions_and_manual_undo() {
    let (host, game) = fixture();
    let mut r = collect(&host, &game);
    reference_wrapper(&mut r);
    r.assessment.advice = Some(gsa_advice::advice::assess(&r, false).unwrap());
    let view = crate::ReportView::project(r, crate::AttemptToken(183)).unwrap();
    for title in [
        "GameMode · Power-policy overlap",
        "GameMode · falcond overlap",
    ] {
        let card = view.settings.iter().find(|s| s.title == title).unwrap();
        assert_eq!(card.state, crate::FindingState::Conditional);
        assert_eq!(card.priority, crate::FindingPriority::Medium);
        let summary = card.card_summary(false);
        assert!(summary.action.unwrap().contains("gamemoderun"));
        assert!(!card.change(false).unwrap().headline.contains("ananicy"));
        assert!(
            card.details(false)
                .facts
                .iter()
                .any(|f| f.contains("original position"))
        );
        assert!(
            card.details(false)
                .facts
                .iter()
                .any(|f| f.contains("%command%"))
        );
    }
    for assignment in [
        "desiredgov=performance",
        "defaultgov=powersave",
        "scaling_governor=powersave",
        "enable_performance_mode=true",
        "performance_mode=true",
    ] {
        assert!(
            view.settings
                .iter()
                .any(|s| s.card_summary(false).title == assignment),
            "{assignment}"
        );
    }
    assert!(
        !view
            .settings
            .iter()
            .any(|s| s.priority == crate::FindingPriority::High)
    );
}

#[test]
fn power_request_respects_selected_goverlay_profile_and_tweaks_including_zero() {
    use environment::{GoverlayPerformance, GoverlayProfile, GoverlaySaved, GoverlayScope};
    let (host, game) = fixture();
    let mut r = collect(&host, &game);
    reference_wrapper(&mut r);
    r.launch.chain.wrappers = vec![Wrapper::Gamemode, Wrapper::Goverlay];
    let saved = |tweaks_enabled, game_performance| GoverlaySaved {
        tweaks_enabled,
        gamemode: None,
        game_performance: Some(game_performance),
        values: Default::default(),
    };
    r.launch.goverlay_profiles.push(GoverlayProfile {
        scope: GoverlayScope::PerGame,
        selected: saved(false, GoverlayPerformance::Zero),
        unselected_global: Some(saved(true, GoverlayPerformance::FlagOrOne)),
    });
    assert!(finding(&r, "cpu.gamemode_power_profile").is_none());
    r.launch.goverlay_profiles[0].selected.tweaks_enabled = true;
    assert!(finding(&r, "cpu.gamemode_power_profile").is_some());
    r.launch.goverlay_profiles[0].selected.game_performance = Some(GoverlayPerformance::NotSet);
    assert!(finding(&r, "cpu.gamemode_power_profile").is_none());
}

#[test]
fn incomplete_policy_and_profile_inventories_withhold_guidance() {
    struct Denied<'a> {
        base: &'a Memory,
        path: PathBuf,
    }
    impl Host for Denied<'_> {
        fn read(&self, path: &Path, limit: u64) -> Result<Data, CollectionIssue> {
            if path == self.path {
                Err(CollectionIssue::Unreadable)
            } else {
                self.base.read(path, limit)
            }
        }
        fn list(&self, path: &Path) -> Result<Vec<Entry>, CollectionIssue> {
            if path == self.path {
                Err(CollectionIssue::Unreadable)
            } else {
                self.base.list(path)
            }
        }
        fn resolve_root(&self, path: &Path) -> Result<PathBuf, CollectionIssue> {
            self.base.resolve_root(path)
        }
    }
    let (mut host, game) = fixture();
    for (path, rule) in [
        (
            "/fixture/sys/devices/system/cpu/cpufreq/policy0/energy_performance_preference".into(),
            "cpu.gamemode_power_profile",
        ),
        (format!("{PROFILES}/user").into(), "cpu.gamemode_falcond"),
        (game.installation.clone(), "cpu.gamemode_falcond"),
    ] {
        let mut r = collect(&Denied { base: &host, path }, &game);
        reference_wrapper(&mut r);
        assert!(finding(&r, rule).is_none(), "{rule}");
    }
    host.put(
        "/fixture/sys/devices/system/cpu/cpufreq/policy0/energy_performance_preference",
        "PRIVATE_UNSUPPORTED_EPP",
    );
    let mut r = collect(&host, &game);
    reference_wrapper(&mut r);
    assert!(finding(&r, "cpu.gamemode_power_profile").is_none());
    assert!(
        !serde_json::to_string(&r)
            .unwrap()
            .contains("PRIVATE_UNSUPPORTED_EPP")
    );
    for n in 0..65 {
        host.put(
            format!("{PROFILES}/extra-{n}.conf"),
            format!("name=other{n}.exe\nperformance_mode=true\n"),
        );
    }
    let r = collect(&host, &game);
    assert_eq!(
        r.inspection
            .controllers
            .as_ref()
            .unwrap()
            .falcond
            .as_ref()
            .unwrap()
            .profiles_issue,
        Some(CollectionIssue::SelectionLimit)
    );
    assert!(finding(&r, "cpu.gamemode_falcond").is_none());
}
