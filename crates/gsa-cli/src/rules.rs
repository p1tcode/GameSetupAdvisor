use super::{
    emit,
    format::{CellTone, TableCell, render_table, should_use_color},
    get,
};
use clap::{Arg, ArgAction, ArgGroup, ArgMatches, Command};
use gsa_advice::advice;
use gsa_collect::collection::AutomaticReport;
use gsa_core::{
    advice_model::{Finding, Value as AdviceValue},
    model::SettingId,
};
use gsa_launch::launch_profile::is_allowed_env_key;
use gsa_workspace::ignored_rules::{IgnoredRules, default_ignored_rules_path};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn command() -> Command {
    let json = || {
        Arg::new("json")
            .long("json")
            .action(ArgAction::SetTrue)
            .help("Emit language-neutral JSON")
    };
    let game_opt = || {
        Arg::new("game")
            .long("game")
            .value_name("GAME_KEY")
            .help("Discovered game key to scope this ignore rule to")
    };
    let rule_arg = || {
        Arg::new("rule")
            .required(true)
            .value_name("RULE_KEY")
            .help("Rule or setting identifier (e.g. env:PROTON_USE_NTSYNC or proton.ntsync)")
    };

    Command::new("rules")
        .about("Manage persistent per-game and global ignored advice rules")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .after_help(concat!(
            "Ignored rules are stored under $XDG_CONFIG_HOME/gamesetupadvisor/ignored_rules.json\n",
            "and shared with the desktop application.\n",
            "Use `gsadvisor analyze <GAME> --include-ignored` to inspect suppressed entries."
        ))
        .subcommand(
            Command::new("ignore")
                .about("Ignore an advice rule globally or for one discovered game")
                .arg(rule_arg())
                .arg(game_opt())
                .arg(
                    Arg::new("global")
                        .long("global")
                        .action(ArgAction::SetTrue)
                        .help("Ignore this rule across all games"),
                )
                .group(
                    ArgGroup::new("scope")
                        .args(["game", "global"])
                        .required(true)
                        .multiple(false),
                )
                .arg(json()),
        )
        .subcommand(
            Command::new("restore")
                .about("Restore a previously ignored rule (from global and/or --game scope)")
                .arg(rule_arg())
                .arg(game_opt())
                .arg(json()),
        )
        .subcommand(
            Command::new("list")
                .about("List globally ignored rules and per-game ignored rules")
                .arg(game_opt())
                .arg(json()),
        )
}

fn validate_key(kind: &str, raw: &str) -> Result<(), (i32, String)> {
    if raw.is_empty() || raw.len() > 256 || raw.chars().any(char::is_control) {
        return Err((
            2,
            format!("Invalid {kind} '{raw}': must be 1..=256 non-control characters."),
        ));
    }
    Ok(())
}

#[derive(Serialize)]
struct IgnoreMutationOutput {
    action: &'static str,
    scope: &'static str,
    rule_key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    game_key: Option<String>,
    changed: bool,
    path: std::path::PathBuf,
}

#[derive(Serialize)]
struct RestoreMutationOutput {
    action: &'static str,
    rule_key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    game_key: Option<String>,
    removed_global: bool,
    removed_game: bool,
    path: std::path::PathBuf,
}

#[derive(Serialize)]
struct RulesListOutput {
    #[serde(skip_serializing_if = "Option::is_none")]
    game_filter: Option<String>,
    global: BTreeSet<String>,
    per_game: BTreeMap<String, BTreeSet<String>>,
}

fn emit_json(value: &impl Serialize) -> Result<(), (i32, String)> {
    let text = serde_json::to_string_pretty(value)
        .map(|s| s + "\n")
        .map_err(|_| (1, "Cannot render rules output.".to_owned()))?;
    emit(&text).map_err(|(c, m)| (c, m.to_owned()))
}

fn emit_owned(text: &str) -> Result<(), (i32, String)> {
    emit(text).map_err(|(c, m)| (c, m.to_owned()))
}

pub(super) fn execute(args: &ArgMatches) -> Result<i32, (i32, String)> {
    let path = default_ignored_rules_path().ok_or_else(|| {
        (
            2,
            "Cannot determine XDG config directory for ignored_rules.json.".to_owned(),
        )
    })?;
    let (subcmd, subargs) = args
        .subcommand()
        .ok_or_else(|| (2, "Missing rules subcommand.".to_owned()))?;

    match subcmd {
        "ignore" => {
            let rule_key = get(subargs, "rule");
            validate_key("RULE_KEY", rule_key)?;
            let is_global = subargs.get_flag("global");
            let game_key = subargs.get_one::<String>("game").map(String::as_str);
            if let Some(gk) = game_key {
                validate_key("GAME_KEY", gk)?;
            }

            let mut rules = IgnoredRules::load_from(&path);
            let changed = if is_global {
                rules.ignore_global(rule_key)
            } else if let Some(gk) = game_key {
                rules.ignore_game(gk, rule_key)
            } else {
                return Err((
                    2,
                    "Specify either --global or --game <GAME_KEY>.".to_owned(),
                ));
            };
            if changed {
                rules.save_to(&path).map_err(|e| (2, e))?;
                tracing::info!(global = is_global, "ignored rule via CLI");
            }
            let scope = if is_global { "global" } else { "game" };
            if subargs.get_flag("json") {
                emit_json(&IgnoreMutationOutput {
                    action: "ignore",
                    scope,
                    rule_key: rule_key.to_owned(),
                    game_key: game_key.map(str::to_owned),
                    changed,
                    path,
                })?;
            } else if changed {
                match game_key {
                    Some(gk) => emit_owned(&format!("Ignored '{rule_key}' for {gk}.\n"))?,
                    None => emit_owned(&format!("Ignored '{rule_key}' globally.\n"))?,
                }
            } else {
                emit_owned(&format!(
                    "'{rule_key}' is already ignored (or limit reached).\n"
                ))?;
            }
            Ok(0)
        }
        "restore" => {
            let rule_key = get(subargs, "rule");
            validate_key("RULE_KEY", rule_key)?;
            let game_key = subargs.get_one::<String>("game").map(String::as_str);
            if let Some(gk) = game_key {
                validate_key("GAME_KEY", gk)?;
            }

            let mut rules = IgnoredRules::load_from(&path);
            let (removed_global, removed_game) = rules.restore(game_key.unwrap_or(""), rule_key);
            if removed_global || removed_game {
                rules.save_to(&path).map_err(|e| (2, e))?;
                tracing::info!(removed_global, removed_game, "restored rule via CLI");
            }
            if subargs.get_flag("json") {
                emit_json(&RestoreMutationOutput {
                    action: "restore",
                    rule_key: rule_key.to_owned(),
                    game_key: game_key.map(str::to_owned),
                    removed_global,
                    removed_game,
                    path,
                })?;
            } else if removed_global || removed_game {
                emit_owned(&format!("Restored '{rule_key}'.\n"))?;
            } else {
                emit_owned(&format!("'{rule_key}' was not ignored.\n"))?;
            }
            Ok(0)
        }
        "list" => {
            let game_filter = subargs.get_one::<String>("game").map(String::as_str);
            if let Some(gk) = game_filter {
                validate_key("GAME_KEY", gk)?;
            }
            let rules = IgnoredRules::load_from(&path);
            let per_game = match game_filter {
                Some(gk) => {
                    let mut filtered = BTreeMap::new();
                    if let Some(set) = rules.per_game.get(gk) {
                        filtered.insert(gk.to_owned(), set.clone());
                    }
                    filtered
                }
                None => rules.per_game,
            };

            if subargs.get_flag("json") {
                emit_json(&RulesListOutput {
                    game_filter: game_filter.map(str::to_owned),
                    global: rules.global,
                    per_game,
                })?;
                return Ok(0);
            }

            let mut rows: Vec<Vec<TableCell>> = Vec::new();
            for key in &rules.global {
                rows.push(vec![
                    TableCell::styled("global", CellTone::Warning),
                    TableCell::plain("*"),
                    TableCell::plain(key),
                ]);
            }
            for (gk, keys) in &per_game {
                for key in keys {
                    rows.push(vec![
                        TableCell::styled("game", CellTone::Normal),
                        TableCell::plain(gk),
                        TableCell::plain(key),
                    ]);
                }
            }
            if rows.is_empty() {
                emit_owned("No ignored rules configured.\n")?;
            } else {
                let table = render_table(&["SCOPE", "GAME", "RULE KEY"], &rows, should_use_color());
                emit_owned(&table)?;
            }
            Ok(0)
        }
        _ => Err((2, format!("Unknown rules subcommand: {subcmd}"))),
    }
}

pub(super) fn load_ignored_rules() -> IgnoredRules {
    default_ignored_rules_path()
        .map(|p| IgnoredRules::load_from(&p))
        .unwrap_or_default()
}

fn target_rule_key(target: &str) -> Option<String> {
    if target.is_empty() {
        return None;
    }
    let key_part = target.split_once('=').map_or(target, |(k, _)| k);
    if is_allowed_env_key(key_part) || matches!(key_part, "gamemoderun" | "game-performance") {
        Some(format!("env:{key_part}"))
    } else {
        Some(format!("target:{target}"))
    }
}

fn fallback_target_for_rule_id(rule_id: &str) -> Option<&'static str> {
    if let Some(key) = advice::graphics::key_for_rule(rule_id) {
        return Some(key.name());
    }
    if let Some(check) = advice::defaults::Check::from_rule(rule_id) {
        return Some(check.key().name());
    }
    if let Some((_, default_target)) = advice::proactive::rule_target_name(rule_id)
        && !default_target.is_empty()
    {
        return Some(default_target);
    }
    match rule_id {
        "cpu.gamemode_ananicy_priority" | "cpu.gamemode_power_profile" | "cpu.gamemode_falcond" => {
            Some("gamemoderun")
        }
        "cachyos.legacy_nvapi_toggle" => Some("PROTON_ENABLE_NVAPI"),
        "sm2.upload_heap_trial" => Some("VKD3D_CONFIG"),
        "space_marine_2.frame_generation_pacing" => Some("PROTON_VKD3D_LOWLATENCY"),
        "graphics.wined3d_low_latency" => Some("PROTON_USE_WINED3D"),
        "cs2.in_game_low_latency" => Some("cs2.saved.setting.r_low_latency"),
        "bodycam.dlss_frame_generation" => Some("AllowDLSSGSwapchain"),
        "cpu.vm_max_map_count" => Some("vm.max_map_count"),
        "cpu.split_lock_mitigate" => Some("kernel.split_lock_mitigate"),
        "cpu.rlimit_nofile" => Some("RLIMIT_NOFILE"),
        "cpu.windows_filesystem" => Some("system.filesystem"),
        _ => None,
    }
}

pub(super) fn finding_is_ignored(
    ignored: &IgnoredRules,
    game_key: &str,
    finding: &Finding,
) -> bool {
    if ignored.is_ignored(game_key, &finding.rule_id) {
        return true;
    }
    let title_key = format!("title:{}", finding.title);
    if ignored.is_ignored(game_key, &title_key) {
        return true;
    }
    if let Some(fallback) = fallback_target_for_rule_id(&finding.rule_id)
        && let Some(tkey) = target_rule_key(fallback)
        && ignored.is_ignored(game_key, &tkey)
    {
        return true;
    }
    if let Some(action) = finding.action.as_ref().or(finding.proposed_action.as_ref()) {
        if let Some(tkey) = target_rule_key(&action.target)
            && ignored.is_ignored(game_key, &tkey)
        {
            return true;
        }
        if let Some(AdviceValue::Tokens(tokens)) = &action.value {
            for tok in tokens {
                if let Some(tkey) = target_rule_key(tok)
                    && ignored.is_ignored(game_key, &tkey)
                {
                    return true;
                }
            }
        }
    }
    false
}

const fn legacy_setting_rule_keys(id: SettingId) -> (&'static str, &'static str) {
    match id {
        SettingId::ProtonUseWined3d => ("env:PROTON_USE_WINED3D", "proton_use_wined3d"),
        SettingId::ProtonVkd3dLowLatency => {
            ("env:PROTON_VKD3D_LOWLATENCY", "proton_vkd3d_low_latency")
        }
        SettingId::Vkd3dLowLatencyOffset => {
            ("env:VKD3D_LOW_LATENCY_OFFSET", "vkd3d_low_latency_offset")
        }
    }
}

/// Suppress findings and settings matched by `IgnoredRules`, returning how many entries were hidden.
pub(super) fn suppress_ignored_entries(
    report: &mut AutomaticReport,
    ignored: &IgnoredRules,
) -> usize {
    if ignored.global.is_empty() && !ignored.per_game.contains_key(&report.game.key) {
        return 0;
    }
    let game_key = report.game.key.clone();
    let mut suppressed = 0usize;

    if let Some(advice) = report.assessment.advice.as_mut() {
        let before = advice.findings.len();
        advice
            .findings
            .retain(|f| !finding_is_ignored(ignored, &game_key, f));
        suppressed += before.saturating_sub(advice.findings.len());
    }

    let before_settings = report.assessment.settings.len();
    report.assessment.settings.retain(|s| {
        let (env_key, setting_key) = legacy_setting_rule_keys(s.setting);
        !ignored.is_ignored(&game_key, env_key)
            && !ignored.is_ignored(&game_key, setting_key)
            && !ignored.is_ignored(&game_key, &s.rule_id)
    });
    suppressed += before_settings.saturating_sub(report.assessment.settings.len());

    suppressed
}

#[cfg(test)]
mod tests {
    use super::*;
    use gsa_core::advice_model::{Action, Operation};
    use gsa_core::model::EvidenceStrength;

    fn sample_finding(rule_id: &str, title: &str, target: &str) -> Finding {
        Finding {
            rule_id: rule_id.to_owned(),
            rule_version: 1,
            title: title.to_owned(),
            status: gsa_core::advice_model::Status::Recommended,
            review: None,
            evidence_strength: EvidenceStrength::A,
            basis: vec![],
            rationale: "test".to_owned(),
            limitations: vec![],
            missing: vec![],
            sources: vec![],
            related_cases: vec![],
            action: Some(Action {
                operation: Operation::Set,
                target: target.to_owned(),
                value: Some(AdviceValue::Boolean(true)),
                instruction: "test".to_owned(),
                conditions: vec![],
                rollback: None,
            }),
            proposed_action: None,
        }
    }

    #[test]
    fn finding_is_ignored_matches_rule_id_env_target_and_title_keys() {
        let game_key = "steam-native-123-0123456789ab";
        let f_env = sample_finding("proton.ntsync", "Enable NTSYNC", "PROTON_USE_NTSYNC");
        let f_sys = sample_finding(
            "cpu.vm_max_map_count",
            "Raise map count",
            "vm.max_map_count",
        );

        let mut rules = IgnoredRules::default();
        rules.ignore_game(game_key, "env:PROTON_USE_NTSYNC");
        assert!(finding_is_ignored(&rules, game_key, &f_env));
        assert!(!finding_is_ignored(&rules, "other-game", &f_env));
        assert!(!finding_is_ignored(&rules, game_key, &f_sys));

        rules.ignore_global("cpu.vm_max_map_count");
        assert!(finding_is_ignored(&rules, game_key, &f_sys));

        let mut rules_target = IgnoredRules::default();
        rules_target.ignore_global("target:vm.max_map_count");
        assert!(finding_is_ignored(&rules_target, game_key, &f_sys));

        let mut rules_title = IgnoredRules::default();
        rules_title.ignore_global("title:Raise map count");
        assert!(finding_is_ignored(&rules_title, game_key, &f_sys));
    }

    #[test]
    fn validate_key_rejects_empty_oversized_and_control_characters() {
        assert!(validate_key("RULE_KEY", "").is_err());
        assert!(validate_key("RULE_KEY", "bad\nkey").is_err());
        assert!(validate_key("RULE_KEY", &"a".repeat(257)).is_err());
        assert!(validate_key("RULE_KEY", "env:PROTON_USE_NTSYNC").is_ok());
    }
}
