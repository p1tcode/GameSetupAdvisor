use super::{emit, get, usage};
use clap::{Arg, ArgAction, ArgMatches, Command};
use gamesetupadvisor::{
    collection,
    model::{AnalysisStatus, GameId},
    snapshots as history,
};
use serde::Serialize;
use std::fmt::Write;

pub(super) fn command() -> Command {
    let json = || {
        Arg::new("json")
            .long("json")
            .action(ArgAction::SetTrue)
            .help("Emit JSON")
    };
    let id = || {
        Arg::new("id")
            .required(true)
            .value_name("SNAPSHOT")
            .help("Full snapshot ID printed by snapshot list/save")
    };
    Command::new("snapshot").about("Save guarded assessments and compare history offline")
        .subcommand_required(true).arg_required_else_help(true)
        .after_help("save GAME uses a discovered key and the normal process guard. Stop the game first.\nSnapshots are immutable, redacted, content-addressed files under $XDG_DATA_HOME/gamesetupadvisor/snapshots (default ~/.local/share).\nUser marks are separate under $XDG_STATE_HOME/gamesetupadvisor/snapshot-marks (default ~/.local/state).\nlist/show/compare/mark/reassess use stored history only and can run while games run.\nA worked-well mark records your experience, not a tool recommendation.\nCompare requires the same game/profile/local instance. Use full 64-character IDs; paths are not accepted.\nsave retains analyze exit codes (3 partial, 4 blocked, 5 aborted); successful history reads/marks return 0; reassess returns 3 for its limited stored-evidence assessment.")
        .subcommand(Command::new("save").about("Collect one discovered game and save its report")
            .arg(super::session_log_argument())
            .arg(super::target_fps_argument())
            .arg(super::maximum_fps_argument())
            .arg(Arg::new("game").required(true).value_name("GAME").help("Exact key from discover" )).arg(json()))
        .subcommand(Command::new("list").about("List snapshots, oldest first, optionally for a game key")
            .arg(Arg::new("game").value_name("GAME")).arg(json()))
        .subcommand(Command::new("show").about("Read a saved report; marks are listed separately by list")
            .arg(id()).arg(json()))
        .subcommand(Command::new("compare").about("Compare recorded settings, components, system, coverage and knowledge")
            .arg(Arg::new("before").required(true).value_name("BEFORE"))
            .arg(Arg::new("after").required(true).value_name("AFTER")).arg(json()))
        .subcommand(Command::new("mark").about("Record or clear your worked-well mark")
            .arg(id()).arg(Arg::new("mark").required(true).value_parser(["worked-well","unmarked"])).arg(json()))
        .subcommand(Command::new("reassess").about("Reassess captured facts with the current catalogs offline")
            .arg(id()).arg(json()))
}
fn json(value: &impl Serialize) -> Result<String, (i32, &'static str)> {
    serde_json::to_string_pretty(value)
        .map(|s| s + "\n")
        .map_err(|_| (1, "Cannot render history."))
}
fn word(value: &impl Serialize) -> String {
    serde_json::to_value(value)
        .unwrap()
        .as_str()
        .unwrap()
        .into()
}
fn id(args: &ArgMatches, key: &str) -> Result<history::Id, (i32, &'static str)> {
    history::Id::try_from(get(args, key).to_owned()).map_err(usage)
}
pub(super) fn execute(args: &ArgMatches) -> Result<i32, (i32, &'static str)> {
    let (command, args) = args.subcommand().expect("required snapshot command");
    let store = history::Store::from_environment().map_err(usage)?;
    match command {
        "save" => {
            let started = history::now_ms().map_err(usage)?;
            let (games, _) = collection::discover().map_err(usage)?;
            let game = games
                .iter()
                .find(|g| g.key == get(args, "game"))
                .ok_or(usage(
                    "Game key not found. Run discover and copy an exact GAME key.",
                ))?;
            let report = super::analyze_game(game, args)?;
            let status = report.status;
            let snapshot = store.save(report, started).map_err(usage)?;
            emit(&if args.get_flag("json") {
                json(&snapshot)?
            } else {
                history::text(&snapshot)
            })?;
            Ok(match status {
                AnalysisStatus::Completed => 0,
                AnalysisStatus::Partial => 3,
                AnalysisStatus::Blocked => 4,
                AnalysisStatus::Aborted => 5,
                AnalysisStatus::Failed => 1,
            })
        }
        "list" => {
            let game = args
                .get_one::<String>("game")
                .map(|g| GameId::try_from(g.clone()))
                .transpose()
                .map_err(usage)?;
            let entries = store.list(game.as_ref()).map_err(usage)?;
            let text = if args.get_flag("json") {
                json(&entries)?
            } else if entries.is_empty() {
                "No snapshots. Use snapshot save GAME.\n".into()
            } else {
                entries
                    .iter()
                    .map(|e| {
                        format!(
                            "{}  {} | {} | {} Unix ms | mark: {}\n",
                            e.id,
                            e.key.game,
                            word(&e.status),
                            e.finished_unix_ms,
                            e.mark
                                .as_ref()
                                .map(|m| word(&m.value))
                                .unwrap_or_else(|| "unmarked".into())
                        )
                    })
                    .collect()
            };
            emit(&text)?;
            Ok(0)
        }
        "show" => {
            let snapshot = store.load(&id(args, "id")?).map_err(usage)?;
            emit(&if args.get_flag("json") {
                json(&snapshot)?
            } else {
                history::text(&snapshot)
            })?;
            Ok(0)
        }
        "compare" => {
            let before = store.load(&id(args, "before")?).map_err(usage)?;
            let after = store.load(&id(args, "after")?).map_err(usage)?;
            let comparison = history::compare(&before, &after).map_err(usage)?;
            emit(&if args.get_flag("json") {
                json(&comparison)?
            } else {
                history::comparison_text(&comparison)
            })?;
            Ok(0)
        }
        "mark" => {
            let value = match get(args, "mark") {
                "worked-well" => history::UserMark::WorkedWell,
                _ => history::UserMark::Unmarked,
            };
            let mark = store.mark(&id(args, "id")?, value).map_err(usage)?;
            emit(&if args.get_flag("json") {
                json(&mark)?
            } else {
                format!(
                    "Snapshot {}: {} (your experience).\n",
                    mark.snapshot,
                    word(&mark.value)
                )
            })?;
            Ok(0)
        }
        "reassess" => {
            let snapshot = store.load(&id(args, "id")?).map_err(usage)?;
            let report = history::reassess(&snapshot).map_err(usage)?;
            let text = if args.get_flag("json") {
                json(&report)?
            } else {
                let mut text = format!(
                    "Stored-evidence reassessment of {}\nCaptured status: {}\nCurrent settings catalog: {} ({})\n",
                    report.based_on,
                    word(&report.captured_status),
                    report.knowledge_version,
                    report.knowledge_sha256
                );
                if let Some(advice) = &report.advice {
                    text.push_str(&gamesetupadvisor::advice::text(advice));
                }
                if !report
                    .execution
                    .as_ref()
                    .is_some_and(|e| e.platform == collection::LaunchPlatform::NativeLinux)
                {
                    let _ = writeln!(
                        text,
                        "Current NVAPI reference: {}",
                        report.nvapi.reference_release
                    );
                }
                for setting in &report.settings {
                    let _ = writeln!(
                        text,
                        "  {} v{}: {} | recommendation: {} | review: {} | sources: {}",
                        setting.rule_id,
                        setting.rule_version,
                        word(&setting.assessment),
                        word(&setting.recommendation),
                        word(&setting.review_status),
                        setting.sources.join(", ")
                    );
                    gamesetupadvisor::reports::resolution_text(&mut text, setting, "    ");
                    gamesetupadvisor::reports::action_text(&mut text, setting, "    ");
                }
                if report
                    .execution
                    .as_ref()
                    .is_some_and(|e| e.platform == collection::LaunchPlatform::NativeLinux)
                {
                    text.push_str("Launcher-selected platform: native Linux. Windows compatibility rules and DXVK-NVAPI release advice are outside this assessment scope.\n");
                }
                text.push_str(
                    "Uses captured facts only; current setup and runtime use remain unknown.\n",
                );
                text
            };
            emit(&text)?;
            Ok(3)
        }
        _ => unreachable!("snapshot command set"),
    }
}
