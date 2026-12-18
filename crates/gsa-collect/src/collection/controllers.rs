//! Bounded policy-controller evidence. Requests and daemon names are not active policy ownership.
use super::{
    adapters::Collector,
    discovery::Paths,
    io::{Host, Kind},
    model::*,
};
use gsa_core::model::SettingValue;
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, ffi::OsString, path::Path};
mod config;
pub mod falcond;
pub mod gamemode;
pub mod power;
mod rules;
pub use config::{AnanicyConfig, AnanicySource, SavedSetting, settings};
pub use rules::{GameRules, RuleMatch, RuleScheduler, RuleSource, rule_settings};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Controller {
    GameMode,
    AnanicyCpp,
    Falcond,
    PowerProfilesDaemon,
}
impl Controller {
    pub fn label(self) -> &'static str {
        match self {
            Self::GameMode => "GameMode",
            Self::AnanicyCpp => "ananicy-cpp",
            Self::Falcond => "falcond",
            Self::PowerProfilesDaemon => "power-profiles-daemon",
        }
    }
    fn executable(self) -> &'static str {
        match self {
            Self::GameMode => "gamemoded",
            Self::AnanicyCpp => "ananicy-cpp",
            Self::Falcond => "falcond",
            Self::PowerProfilesDaemon => "power-profiles-daemon",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ConfigSource {
    Distribution,
    System,
    User,
}
impl ConfigSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Distribution => "Distribution GameMode config",
            Self::System => "System GameMode config",
            Self::User => "User GameMode config",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PolicyDeclaration {
    pub source: ConfigSource,
    /// GameMode's non-negative renice amount (0 disables this action), not OS niceness.
    pub renice: Option<u8>,
    pub issue: Option<CollectionIssue>,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Controllers {
    /// Allowlisted comm and executable basenames agreed during collection. No PID retained.
    pub observed: Vec<Controller>,
    /// Matching comm remained readable, but executable access was denied (often a root daemon).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub name_only: Vec<Controller>,
    pub scan_issue: Option<CollectionIssue>,
    pub gamemode_configs: Vec<PolicyDeclaration>,
    /// Standard-path candidates only; daemon environment/alternate paths are unknown.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ananicy_configs: Vec<AnanicyConfig>,
    /// Exact rule-name matches against files in this game's installation. No paths retained.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_rules: Option<GameRules>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power: Option<power::PowerSetup>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub falcond: Option<falcond::FalcondSetup>,
    /// Live read-only D-Bus ClientCount from com.feralinteractive.GameMode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gamemode_active_clients: Option<u32>,
}

#[cfg(feature = "dbus")]
fn probe_gamemode_active_clients() -> Option<u32> {
    use zbus::zvariant::Value as ZValue;
    let conn = zbus::blocking::connection::Builder::session()
        .ok()?
        .method_timeout(std::time::Duration::from_millis(250))
        .build()
        .ok()?;
    let dbus = zbus::blocking::fdo::DBusProxy::new(&conn).ok()?;
    let bus_name = "com.feralinteractive.GameMode".try_into().ok()?;
    if !dbus.name_has_owner(bus_name).unwrap_or(false) {
        return None;
    }
    let proxy = zbus::blocking::Proxy::new(
        &conn,
        "com.feralinteractive.GameMode",
        "/com/feralinteractive/GameMode",
        "com.feralinteractive.GameMode",
    )
    .ok()?;
    let val: zbus::zvariant::OwnedValue = proxy.get_property("ClientCount").ok()?;
    match &*val {
        ZValue::I32(n) => u32::try_from(*n).ok(),
        ZValue::U32(n) => Some(*n),
        ZValue::I64(n) => u32::try_from(*n).ok(),
        ZValue::U64(n) => u32::try_from(*n).ok(),
        _ => None,
    }
}

#[cfg(not(feature = "dbus"))]
fn probe_gamemode_active_clients() -> Option<u32> {
    None
}

#[doc(hidden)]
pub fn collect_game<H: Host>(c: &mut Collector<'_, H>, paths: &Paths, game: &Game) -> Controllers {
    let mut result = collect(c, paths);
    result.game_rules = rules::collect(c, paths, game, &result);
    result.falcond = falcond::collect(c, paths, game);
    result
}

pub(super) fn collect_game_with_index<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    game: &Game,
    game_tree: &super::game_tree::GameTreeIndex,
) -> Controllers {
    let mut result = collect(c, paths);
    result.game_rules = rules::collect_with_index(c, paths, game, &result, Some(game_tree));
    result.falcond = falcond::collect_with_index(c, paths, game, Some(game_tree));
    result
}

#[derive(Clone, Debug)]
pub(crate) struct CachedControllerIndices {
    ananicy: rules::CachedAnanicyIndex,
    falcond: Option<falcond::CachedFalcondIndex>,
}

pub(super) fn collect_host_indices<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    base: &Controllers,
) -> CachedControllerIndices {
    let ananicy = rules::collect_host_index(c.host, paths, base);
    let falcond = falcond::collect_host_index(c, paths);
    CachedControllerIndices { ananicy, falcond }
}

pub(super) fn collect_game_from_base_with_index<H: Host>(
    c: &mut Collector<'_, H>,
    game: &Game,
    base: &Controllers,
    base_observations: &[Observation],
    base_gaps: &[Gap],
    indices: &CachedControllerIndices,
    game_tree: &super::game_tree::GameTreeIndex,
) -> Controllers {
    c.observations.extend(base_observations.iter().cloned());
    c.gaps.extend(base_gaps.iter().cloned());
    let mut result = base.clone();
    result.game_rules = rules::match_from_host_index(c, game, &result, &indices.ananicy, game_tree);
    result.falcond = falcond::match_from_host_index(game, indices.falcond.as_ref(), game_tree);
    result
}

#[doc(hidden)]
pub fn collect<H: Host>(c: &mut Collector<'_, H>, paths: &Paths) -> Controllers {
    let mut result = Controllers::default();
    let resolved_user_config = c
        .host
        .resolve_root(&paths.config)
        .unwrap_or_else(|_| paths.config.clone());
    let mut power = power::PowerSetup::default();
    for (source, path, id) in [
        (
            ConfigSource::Distribution,
            paths.share.join("gamemode/gamemode.ini"),
            "controllers.gamemode_distribution",
        ),
        (
            ConfigSource::System,
            paths.etc.join("gamemode.ini"),
            "controllers.gamemode_system",
        ),
        (
            ConfigSource::User,
            resolved_user_config.join("gamemode.ini"),
            "controllers.gamemode_user",
        ),
    ] {
        let parsed = match c.optional_bytes(&path, Area::System, id) {
            Ok(None) => continue,
            Ok(Some(bytes)) => {
                power.gamemode.push(power::parse_config(&bytes, source));
                renice(&bytes)
            }
            Err(issue) => {
                power.gamemode.push(power::PowerConfig {
                    source,
                    values: Default::default(),
                    issue: Some(issue),
                });
                Err(issue)
            }
        };
        if let Err(issue) = &parsed
            && !c.gaps.iter().any(|g| g.source == id)
        {
            gap(&mut c.gaps, Area::System, id, *issue);
        }
        result.gamemode_configs.push(PolicyDeclaration {
            source,
            renice: parsed.as_ref().ok().copied().flatten(),
            issue: parsed.err(),
        });
    }
    result.ananicy_configs = config::collect(c, paths);
    power::collect(c, paths, &mut power);
    result.power = Some(power);
    // Prioritize named system-service cgroups before the general process scan.
    // These are candidate PIDs only: membership never proves executable identity or activation.
    let mut sampled = BTreeSet::new();
    for service in [
        "ananicy-cpp",
        "falcond",
        "gamemoded",
        "power-profiles-daemon",
        "tuned-ppd",
    ] {
        let path = paths.sys.join(format!(
            "fs/cgroup/system.slice/{service}.service/cgroup.procs"
        ));
        if let Ok(data) = c.host.read(&path, 1024) {
            let pids = std::str::from_utf8(&data.bytes).ok().and_then(|s| {
                s.split_whitespace()
                    .take(33)
                    .map(|s| s.parse::<u32>().ok().filter(|n| *n > 0))
                    .collect::<Option<Vec<_>>>()
            });
            if let Some(pids) = pids.filter(|pids| pids.len() <= 32) {
                for pid in pids {
                    let name = OsString::from(pid.to_string());
                    if sampled.insert(name.clone())
                        && let Err(issue) = observe(c.host, &paths.proc.join(name), &mut result)
                    {
                        result.scan_issue = Some(issue);
                    }
                }
            }
        }
    }
    match c.host.list(&paths.proc) {
        Err(issue) => result.scan_issue = Some(issue),
        Ok(entries) => {
            let mut pids: Vec<_> = entries
                .iter()
                .filter(|e| {
                    e.kind == Kind::Directory
                        && !e.name.is_empty()
                        && e.name.as_encoded_bytes().iter().all(u8::is_ascii_digit)
                })
                .collect();
            pids.sort_by_key(|e| {
                e.name
                    .to_str()
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(u32::MAX)
            });
            if pids.len() > 8192 {
                result.scan_issue = Some(CollectionIssue::Limit);
            }
            for entry in pids {
                if sampled.contains(&entry.name) {
                    continue;
                }
                if sampled.len() >= 8192 {
                    result.scan_issue = Some(CollectionIssue::Limit);
                    break;
                }
                sampled.insert(entry.name.clone());
                if let Err(issue) = observe(c.host, &paths.proc.join(&entry.name), &mut result) {
                    result.scan_issue = Some(issue);
                    if matches!(issue, CollectionIssue::Cancelled | CollectionIssue::Limit) {
                        break;
                    }
                }
            }
        }
    }
    result.observed.sort();
    result.name_only.sort();
    if let Some(issue) = result.scan_issue {
        gap(&mut c.gaps, Area::System, "controllers.process_scan", issue);
    }
    if c.host.is_live_host()
        && paths.sys == Path::new("/sys")
        && paths.proc == Path::new("/proc")
        && paths.etc == Path::new("/etc")
    {
        result.gamemode_active_clients = probe_gamemode_active_clients();
    }
    result
}

fn observe(
    host: &impl Host,
    process: &Path,
    result: &mut Controllers,
) -> Result<(), CollectionIssue> {
    let data = match host.read(&process.join("comm"), 64) {
        Ok(data) => data,
        // A PID vanishing between `/proc` readdir and opening `comm` is normal
        // for short-lived processes and does not mean the scan was incomplete.
        Err(CollectionIssue::Missing) => return Ok(()),
        Err(issue) => return Err(issue),
    };
    let name = std::str::from_utf8(&data.bytes).ok().map(str::trim);
    let is_tuned_ppd = name == Some("tuned-ppd");
    let Some(controller) = (if is_tuned_ppd {
        Some(Controller::PowerProfilesDaemon)
    } else {
        [
            Controller::GameMode,
            Controller::AnanicyCpp,
            Controller::Falcond,
            Controller::PowerProfilesDaemon,
        ]
        .into_iter()
        .find(|v| Some(&v.executable()[..v.executable().len().min(15)]) == name)
    }) else {
        return Ok(());
    };
    let executable = host.resolve_root(&process.join("exe"));
    if host.read(&process.join("comm"), 64)?.bytes != data.bytes {
        return Err(CollectionIssue::Changed);
    }
    match executable {
        Ok(executable)
            if executable.file_name().is_some_and(|n| {
                n == controller.executable()
                    || (is_tuned_ppd
                        && (n == "tuned-ppd"
                            || n.to_str().is_some_and(|s| s.starts_with("python"))))
            }) =>
        {
            if !result.observed.contains(&controller) {
                result.observed.push(controller);
            }
            Ok(())
        }
        Err(CollectionIssue::Unreadable) => {
            if !result.name_only.contains(&controller) {
                result.name_only.push(controller);
            }
            Err(CollectionIssue::Unreadable)
        }
        Err(issue) => Err(issue),
        _ => Err(CollectionIssue::Ambiguous),
    }
}

fn renice(bytes: &[u8]) -> Result<Option<u8>, CollectionIssue> {
    let values = super::tools::ini(bytes)?;
    values
        .get(&("general".into(), "renice".into()))
        .map(|v| {
            v.parse::<u8>()
                .ok()
                .filter(|n| *n <= 20)
                .ok_or(CollectionIssue::UnsupportedFormat)
        })
        .transpose()
}

#[derive(Clone, Debug)]
pub struct Summary {
    pub current: String,
    pub check: &'static str,
    pub facts: Vec<String>,
}

/// Comparable saved targets, not a claim that either daemon applied them.
pub fn priority_comparison(report: &AutomaticReport) -> Option<(u8, Vec<i8>)> {
    let controllers = report.inspection.controllers.as_ref()?;
    let requested = report.launch.chain.wrappers.contains(&Wrapper::Gamemode)
        || matches!(
            report
                .configuration
                .tools
                .get("gamemode.launcher_requested"),
            Some(SettingValue::Boolean(true) | SettingValue::Integer(1))
        );
    let seen = controllers.observed.contains(&Controller::AnanicyCpp)
        || controllers.name_only.contains(&Controller::AnanicyCpp);
    if !requested || !seen || config::ananicy_priority(controllers) != Some(true) {
        return None;
    }
    let (renice, _) = config::renice(controllers)?;
    if renice == 0 {
        return None;
    }
    let rules = controllers.game_rules.as_ref()?;
    if rules.rules_issue.is_some()
        || rules.game_scan_issue.is_some()
        || rules.matches.iter().any(|m| m.issue.is_some())
    {
        return None;
    }
    let values: BTreeSet<_> = rules
        .matches
        .iter()
        .filter(|m| rules::associated(report, m))
        .filter(|m| m.type_rule.is_none() || config::type_load(controllers) == Some(true))
        .filter(|m| {
            matches!(
                m.scheduler,
                Some(RuleScheduler::Normal | RuleScheduler::Batch)
            )
        })
        .filter_map(|m| m.nice.filter(|n| (-20..=19).contains(n)))
        .collect();
    (!values.is_empty()).then(|| (renice, values.into_iter().collect()))
}

pub fn summarize(report: &AutomaticReport) -> Summary {
    let requested = |key: &str| {
        matches!(
            report.configuration.tools.get(key),
            Some(SettingValue::Boolean(true) | SettingValue::Integer(1))
        )
    };
    let gm = requested("gamemode.launcher_requested")
        || report.launch.chain.wrappers.contains(&Wrapper::Gamemode);
    let performance = requested("game_performance.launcher_requested")
        || report
            .launch
            .chain
            .wrappers
            .contains(&Wrapper::GamePerformance)
        || super::environment::goverlay_game_performance_enabled(report);
    let mut facts = vec![format!("GameMode requested: {gm}. game-performance requested: {performance}. These are saved launch requests, not evidence of successful activation."),
        "Repeated GameMode requests target one daemon; they are not independent CPU controllers. game-performance delegates to a power-profile backend; the wrapper and its backend must not be counted twice.".into()];
    for profile in &report.launch.goverlay_profiles {
        if profile.selected.gamemode.is_some() {
            facts.extend(gamemode::facts(report, profile));
        }
        if let Some(control) = profile.selected.game_performance {
            facts.push(format!("GOverlay {}: {} · {}. The global comparison profile never supplies this game's request.", profile.scope.label(), control.label(), control.note(profile.selected.tweaks_enabled)));
        }
    }
    let mut names = Vec::new();
    if gm {
        names.push("GameMode requested");
    }
    if performance {
        names.push("game-performance requested");
    }
    if gm && performance {
        facts.push("GameMode and game-performance are both requested. Power-policy ownership remains unverified and is separate from the niceness settings below.".into());
    }
    if gm || performance {
        facts.extend(power::facts(report));
    }
    facts.extend(falcond::facts(report));
    let mut check = if gm && performance {
        if power::overlap(report).is_some() {
            "Different Intel CPU governor policies requested; review the power-policy guidance"
        } else {
            "Both power requests are saved; a shared-policy conflict is not established"
        }
    } else if gm {
        "Priority settings were not collected"
    } else if performance {
        "Requests the performance power profile for this game"
    } else {
        "GameMode is not requested by this launch configuration"
    };
    if let Some(controllers) = &report.inspection.controllers {
        for controller in &controllers.observed {
            names.push(match controller {
                Controller::GameMode => "GameMode process observed",
                Controller::AnanicyCpp => "ananicy-cpp process observed",
                Controller::Falcond => "falcond process observed",
                Controller::PowerProfilesDaemon => "power-profiles-daemon process observed",
            });
        }
        for controller in &controllers.name_only {
            if !controllers.observed.contains(controller) {
                names.push(match controller {
                    Controller::GameMode => "gamemoded name observed",
                    Controller::AnanicyCpp => "ananicy-cpp name observed",
                    Controller::Falcond => "falcond name observed",
                    Controller::PowerProfilesDaemon => "power-profile daemon name observed",
                });
                facts.push(format!("{}: process name observed; executable access denied. Implementation identity and policy activity remain unverified.", controller.label()));
            }
        }
        let seen = |controller| {
            controllers.observed.contains(&controller)
                || controllers.name_only.contains(&controller)
        };
        if gm && seen(Controller::Falcond) {
            check = "GameMode and falcond may control the same CPU policies";
        } else if gm && seen(Controller::AnanicyCpp) {
            check = match (
                config::renice(controllers),
                config::ananicy_priority(controllers),
            ) {
                (Some((0, _)), _) => "GameMode renice=0: no niceness change declared",
                (_, Some(false)) => {
                    "ananicy-cpp niceness changes are disabled in the collected files"
                }
                (Some((_, _)), Some(true)) => {
                    "Both configurations enable priority changes; matching game rules are unverified"
                }
                _ => "Possible priority overlap; the saved settings are incomplete",
            };
        } else if gm && !performance {
            check = "No second supported priority controller was observed";
        }
        facts.extend(config::gamemode_facts(controllers));
        for setting in settings(report)
            .into_iter()
            .filter(|s| s.option == "apply_nice")
        {
            facts.push(format!(
                "{}: apply_nice={} · {}",
                setting.source,
                setting.value.as_deref().unwrap_or("not established"),
                setting.note
            ));
            facts.extend(setting.facts);
        }
        if let Some((renice, values)) = priority_comparison(report) {
            check = if values.iter().any(|n| i16::from(*n) != -i16::from(renice)) {
                "GameMode and ananicy rules request different CPU priorities; check per-game use"
            } else {
                "GameMode and the matching ananicy rules request the same CPU priority"
            };
            facts.push(format!("GameMode renice={renice} requests nice=-{renice}. Matching installed-file rules request nice={}. Saved targets alone do not establish active contention.", values.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")));
        }
        if let Some(rules) = &controllers.game_rules {
            facts.push(format!(
                "ananicy-cpp: {} exact installed-filename rule matches; {} files read. {}",
                rules.matches.len(),
                rules.files_read,
                if rules.rules_issue.is_some() || rules.game_scan_issue.is_some() {
                    "Coverage incomplete; absence of another match is inconclusive."
                } else {
                    "Regex-only rules and runtime process selection are outside this check."
                }
            ));
        }
        facts.push(if controllers.scan_issue.is_some() { "Process-name scan incomplete; named service cgroups were prioritized. Unseen controllers may still be running." } else { "Bounded process-name scan completed; names are not authenticated implementations or service activation state." }.into());
    } else {
        facts.push(
            "Controller processes and GameMode configuration were not collected in this capture."
                .into(),
        );
    }
    facts.extend([
        "Potential overlap needs applicable settings and the same policy target: GameMode niceness changes versus matching ananicy-cpp rules, or GameMode/falcond policies. Installed tools and process names alone do not establish contention. No service should be disabled based on this check alone.".into(),
        "GameMode config layers are shown from distribution to user. A running GameMode daemon does not establish a request from this game. Games can also request it internally, outside the collected launch configuration. Daemon working-directory/environment overrides, installed versions, client registrations, permissions, active ananicy rule selection and falcond profiles remain unverified. No commands or profile scripts were executed.".into(),
        "R007 · GameMode 1.8.2 configuration\nhttps://github.com/FeralInteractive/gamemode/tree/c54d6d4243b0dd0afcb49f2c9836d432da171a2b\nR014 · CachyOS controller overlap\nhttps://wiki.cachyos.org/configuration/gaming/#do-not-combine-gamemode-and-ananicy-cpp\nR015 · game-performance delegation\nhttps://github.com/CachyOS/CachyOS-Settings/blob/f79b237defab24c45c1d49ad570abd9d3dc03609/usr/bin/game-performance\nR021 · falcond guidance\nhttps://wiki.nobaraproject.org/general-usage/additional-software/falcond".into(),
    ]);
    Summary {
        current: if names.is_empty() {
            "No supported controller observed or requested".into()
        } else {
            names.join(" · ")
        },
        check,
        facts,
    }
}

#[cfg(any(test, feature = "test-fixtures"))]
pub fn example() -> AutomaticReport {
    let mut report = crate::collection::test_fixtures::capture();
    report.launch.chain.wrappers = vec![Wrapper::Gamemode];
    report.inspection.controllers = Some(Controllers {
        observed: vec![Controller::AnanicyCpp],
        gamemode_configs: vec![PolicyDeclaration {
            source: ConfigSource::User,
            renice: Some(10),
            issue: None,
        }],
        ananicy_configs: vec![AnanicyConfig {
            source: AnanicySource::Standard,
            apply_nice: Some(true),
            rule_load: Some(true),
            type_load: Some(true),
            issue: None,
        }],
        ..Default::default()
    });
    report
}

#[cfg(any(test, feature = "test-fixtures"))]
#[cfg_attr(feature = "test-fixtures", allow(clippy::unwrap_used))]
pub fn overlap_example_unassessed() -> AutomaticReport {
    let mut report = example();
    report.launch.chain.status = ChainStatus::Supported;
    report.inspection.controllers.as_mut().unwrap().game_rules = Some(GameRules {
        matches: vec![RuleMatch {
            slot: 1,
            selected_executable: false,
            steam_app_id: Some(900_000_001),
            nice: Some(-5),
            scheduler: Some(RuleScheduler::Normal),
            inherited_nice: true,
            rule: RuleSource {
                file: 1,
                line: 2,
                sha256: "1".repeat(64),
            },
            type_rule: Some(RuleSource {
                file: 2,
                line: 1,
                sha256: "2".repeat(64),
            }),
            issue: None,
        }],
        files_read: 2,
        ..Default::default()
    });
    report.assessment.advice_context = Some(gsa_core::advice_model::Context {
        steam_app_id: Some(900_000_001),
        ..Default::default()
    });
    report
}

#[cfg(any(test, feature = "test-fixtures"))]
pub fn policy_example_unassessed() -> AutomaticReport {
    let mut report = crate::collection::test_fixtures::capture();
    report.launch.chain.status = ChainStatus::Supported;
    report.launch.chain.wrappers = vec![Wrapper::Gamemode, Wrapper::GamePerformance];
    report.assessment.advice_context = Some(gsa_core::advice_model::Context::default());
    report.inspection.controllers = Some(Controllers {
        observed: vec![Controller::PowerProfilesDaemon, Controller::Falcond],
        power: Some(power::PowerSetup {
            gamemode: vec![power::parse_config(
                b"[general]\ndesiredgov=performance\ndefaultgov=powersave\n",
                ConfigSource::User,
            )],
            game_performance: Some(power::WrapperFile {
                sha256: power::WRAPPER_HASH.into(),
                size: 878,
            }),
            policies: vec![power::CpuPolicy {
                driver: power::CpuDriver::IntelPstate,
                governor: Some(power::Governor::Powersave),
                epp_available: true,
            }],
            ..Default::default()
        }),
        falcond: Some(falcond::FalcondSetup {
            enable_performance_mode: Some(true),
            profile_mode: Some(falcond::ProfileMode::None),
            files_read: 1,
            matches: vec![falcond::ProfileMatch {
                slot: 1,
                selected_executable: true,
                performance_mode: Some(true),
                sources: vec![falcond::ProfileSource {
                    file: 1,
                    user_override: false,
                    sha256: "1".repeat(64),
                }],
            }],
            ..Default::default()
        }),
        ..Default::default()
    });
    report
}

#[cfg(test)]
mod dbus_probe_tests {
    use super::*;
    use crate::collection::test_fixtures::{Memory, paths};

    #[test]
    fn mock_host_leaves_dbus_fields_none_and_serde_backward_compat_works() {
        let host = Memory::default();
        let p = paths();
        let mut c = Collector::new(&host);
        let ctrls = collect(&mut c, &p);
        assert!(ctrls.gamemode_active_clients.is_none());
        assert!(
            ctrls
                .power
                .as_ref()
                .is_some_and(|pw| pw.ppd_active_profile.is_none())
        );

        let json = serde_json::to_string(&ctrls).unwrap();
        assert!(!json.contains("gamemode_active_clients"));
        assert!(!json.contains("ppd_active_profile"));
        let roundtrip: Controllers = serde_json::from_str(&json).unwrap();
        assert!(roundtrip.gamemode_active_clients.is_none());
    }
}
