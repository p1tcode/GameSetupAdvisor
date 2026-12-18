#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

use clap::{Arg, ArgAction, ArgGroup, ArgMatches, Command};
mod format;
mod network;
mod profile;
mod remediate;
mod rules;
mod snapshots;
mod system_fix;
use format::{CellTone, TableCell, format_iso8601_utc, render_table, should_use_color};
use gsa_advice::rules as advice_rules;
use gsa_collect::collection;
use gsa_core::{DISPLAY_NAME, TOOL_ID, VERSION};
use gsa_core::{
    launch, logging,
    model::*,
    privacy::PrivatePath,
    registry::Registry,
    reports,
    versions::{Revision, VersionLabel},
};
use serde::Serialize;
use std::{
    fmt::Write as _,
    io::{self, Write},
    path::{Component, Path, PathBuf},
};

const LONG_VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    "\nLicense: MIT\n\n",
    "GameSetupAdvisor is an independent project. It is not affiliated with, ",
    "endorsed by or sponsored by Valve (Steam, Proton), the Wine project, ",
    "Lutris, Heroic Games Launcher, Faugus Launcher, GOverlay, Linus Torvalds ",
    "or the Linux Foundation. Product names are used only to describe what ",
    "the tool reads and supports and belong to their owners."
);

pub fn run() {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    if let Some(code) = gsa_collect::inspection::dispatch_worker(&arguments) {
        std::process::exit(code);
    }
    let _ = logging::init_global();
    let matches = match command().try_get_matches() {
        Ok(matches) => matches,
        Err(error) => {
            let _ = error.print();
            std::process::exit(error.exit_code());
        }
    };
    match execute(&matches) {
        Ok(code) => std::process::exit(code),
        Err((code, message)) => {
            eprintln!("{message}");
            std::process::exit(code);
        }
    }
}

fn json_flag() -> Arg {
    Arg::new("json")
        .long("json")
        .action(ArgAction::SetTrue)
        .help("Emit language-neutral JSON")
}

fn game_label_arg() -> Arg {
    Arg::new("id")
        .value_name("GAME")
        .required(true)
        .help("Your saved game label, as shown by list (not a Steam App ID or a path)")
}

fn manual_profile_arg() -> Arg {
    Arg::new("profile")
        .long("profile")
        .value_name("PROFILE")
        .default_value("default")
        .help("Saved manual-input set for register/check/inspect; default is used if omitted")
}

fn session_log_argument() -> Arg {
    Arg::new("session-log")
        .long("session-log")
        .value_name("ABSOLUTE_PATH")
        .help("Import one local Proton log (streamed with bounded memory) for this Steam game; historical evidence only")
}

fn target_fps_argument() -> Arg {
    Arg::new("target-fps")
        .long("target-fps")
        .value_name("1..1000")
        .value_parser(clap::value_parser!(u16).range(1..=1000))
        .conflicts_with("maximum-fps")
        .help(
            "Compare configured frame caps with your FPS goal; does not change advice or settings",
        )
}

fn maximum_fps_argument() -> Arg {
    Arg::new("maximum-fps")
        .long("maximum-fps")
        .action(ArgAction::SetTrue)
        .help(
            "Inspect configured caps against a maximum-FPS goal; does not recommend removing caps",
        )
}

fn discover_command() -> Command {
    Command::new("discover")
        .about("Discover games from enabled launcher indexes and manual registrations")
        .after_help("Reads identity/index metadata only, including while games run. Settings and binary contents require analyze and a stopped game. Private paths and account IDs are omitted. Native and Flatpak installations are separate integrations.")
        .arg(json_flag())
}

fn analyze_command() -> Command {
    Command::new("analyze")
        .about("Automatically collect and assess one discovered game, or all discovered games with --all")
        .arg(
            Arg::new("id")
                .value_name("GAME")
                .required_unless_present("all")
                .conflicts_with("all")
                .help("Exact game key printed by discover; not a path or Steam App ID"),
        )
        .arg(
            Arg::new("all")
                .long("all")
                .action(ArgAction::SetTrue)
                .conflicts_with_all(["id", "session-log"])
                .help("Assess every discovered game in parallel using one shared host snapshot"),
        )
        .arg(session_log_argument())
        .arg(target_fps_argument())
        .arg(maximum_fps_argument())
        .arg(json_flag())
        .arg(
            Arg::new("preview-advice")
                .long("preview-advice")
                .action(ArgAction::SetTrue)
                .help("Show unapproved advice candidates for source/applicability review; does not activate rules"),
        )
        .arg(
            Arg::new("include-ignored")
                .long("include-ignored")
                .action(ArgAction::SetTrue)
                .help("Show recommendations suppressed by ignored rules"),
        )
        .after_help(concat!(
            "Run discover first and copy a GAME key (or pass --all). No DLL/EXE selection or manual facts are required.\n",
            "Configuration, system details, runner/prefix evidence and bounded automatic binary selection share one process guard. Stop the game first; detected startup aborts collection.\n",
            "Included libraries, configured declarations and runtime use remain distinct. Missing facts stay unknown; draft rules produce no recommendations.\n",
            "Manual registrations supply paths only; use check for saved manual facts.\n",
            "Exit 0: completed; 3: partial coverage; 4: blocked; 5: aborted."
        ))
}

fn integrations_command() -> Command {
    Command::new("integrations")
        .about("Show or set per-instance collection policies")
        .arg(Arg::new("instance").value_parser(collection::INSTANCE_IDS))
        .arg(
            Arg::new("policy")
                .value_parser(["auto", "enabled", "disabled"])
                .ignore_case(true)
                .requires("instance"),
        )
        .arg(json_flag())
        .after_help("Without arguments, show saved policies (default: auto). To change one:\n  gsadvisor integrations steam-flatpak disabled\nDisabled instances are never opened. Enabled reports missing instances; auto quietly skips absent instances. Policies are stored privately under $XDG_CONFIG_HOME/gamesetupadvisor (default ~/.config/gamesetupadvisor).")
}

fn register_command() -> Command {
    let option = |name: &'static str, help: &'static str| Arg::new(name).long(name).help(help);
    Command::new("register")
        .about("Save a new manual game/profile record")
        .after_help(concat!(
            "GAME is a label you choose, e.g. space-marine-2. GAME and PROFILE accept 1..64 lowercase\n",
            "letters, digits, '-' or '_', starting with a letter or digit. The profile defaults to default.\n\n",
            "--path is the full game directory, not its executable. --launch-options and --env are\n",
            "values you supply manually; neither Steam nor your shell's gaming environment is read.\n",
            "Recognized launch-option assignments override matching --env values.\n",
            "Runner, GPU, API and feature options are your declarations, not detected information.\n",
            "Omitted details stay unknown. Manual input profiles do not inherit from each other.\n",
            "Existing game/profile records are never replaced; use a new --profile name for new inputs.\n\n",
            "Example (saves inputs only; does not apply them to the game):\n",
            "  gsadvisor register example --path /games/example --profile baseline \\\n",
            "    --launch-options 'PROTON_USE_WINED3D=0 %command%'\n",
            "  gsadvisor check example --profile baseline"
        ))
        .arg(game_label_arg())
        .arg(manual_profile_arg())
        .arg(
            option(
                "path",
                "Full game directory to save; inspect resolves --file paths inside it",
            )
            .value_name("GAME_DIRECTORY")
            .required(true),
        )
        .arg(option(
            "launch-options",
            "Manually supplied VAR=value prefixes followed by %command%; parsed, never executed",
        ))
        .arg(
            option(
                "env",
                "Manually supply inherited KEY=VALUE; repeatable; launch-option assignments take precedence",
            )
            .action(ArgAction::Append),
        )
        .arg(
            option(
                "runner-family",
                "Runner family (valve_proton, proton_experimental, cachyos_proton, ge_proton, or unknown)",
            )
            .value_parser([
                "unknown",
                "valve_proton",
                "proton_experimental",
                "cachyos_proton",
                "ge_proton",
            ]),
        )
        .arg(option(
            "runner-version",
            "Version label; unknown formats remain unknown",
        ))
        .arg(option(
            "runner-revision",
            "Exact 40-character lowercase Git commit, if known",
        ))
        .arg(option(
            "vkd3d-revision",
            "Exact low-latency fork commit, if known",
        ))
        .arg(
            option("graphics-api", "Declared graphics API")
                .value_parser(["unknown", "d3d11", "d3d12", "vulkan"]),
        )
        .arg(
            option(
                "gpu-vendor",
                "Declared GPU vendor (manual declaration only, not detected hardware)",
            )
            .value_parser(["unknown", "nvidia", "amd", "intel", "other"]),
        )
        .arg(
            option("frame-generation", "Declared frame generation mode")
                .value_parser(["unknown", "disabled", "dlss", "fsr", "external"]),
        )
        .arg(
            option(
                "low-latency-component",
                "Declares included files, not runtime use",
            )
            .value_parser(["unknown", "present", "absent"]),
        )
        .arg(
            option(
                "low-latency-integration",
                "Requires the fork's game-side API/marker contract",
            )
            .value_parser(["unknown", "present", "absent"]),
        )
}

fn list_command() -> Command {
    Command::new("list")
        .about("List saved manual game labels and profile names")
        .arg(json_flag())
}

fn check_command() -> Command {
    Command::new("check")
        .about("Assess the selected manual registration's saved settings")
        .after_help(concat!(
            "Reads this tool's saved manual registration and built-in rules only. It does not read current\n",
            "launcher settings, game files, hardware or process state. The game may be running.\n",
            "A configured value means it was saved from your input, not verified in the launcher.\n",
            "Missing inputs remain unknown. Earlier inspect results are not merged into this profile.\n\n",
            "Examples:\n",
            "  gsadvisor check example                    # uses the default profile\n",
            "  gsadvisor check example --profile baseline # selects a separate saved input set\n\n",
            "Exit 3 means a partial report (expected with unknown inputs or draft rules)."
        ))
        .arg(game_label_arg())
        .arg(manual_profile_arg())
        .arg(json_flag())
}

fn inspect_command() -> Command {
    Command::new("inspect")
        .about("Statically inspect explicit PE files while the game is stopped")
        .after_help(concat!(
            "PE means the Windows DLL/EXE file format. The selected profile supplies the saved\n",
            "game directory; its launch settings, runner/GPU declarations and feature choices\n",
            "are not assessed by inspect. Use check to assess those saved inputs.\n\n",
            "--file is relative to the game directory saved with register --path, NOT your current\n",
            "terminal directory. Remove the saved game-directory prefix from the full file path.\n",
            "Example:\n",
            "  Saved --path: /games/example\n",
            "  Full file:    /games/example/bin/Game Retail.exe\n",
            "  Command:      gsadvisor inspect example --file 'bin/Game Retail.exe'\n",
            "  Other profile: add --profile baseline (otherwise default is selected).\n\n",
            "Quote paths containing spaces. Repeat --file for each selection (maximum 32).\n",
            "Absolute paths, '.', '..', symlinks and files over 1 GiB are unsupported.\n",
            "Large files use streaming hashes and a bounded 64 MiB PE-data cache; complex layouts can hit parser/time limits.\n",
            "Only selected files are inspected; imported DLLs are not followed automatically.\n\n",
            "Collection reads selected file contents/metadata and same-user process metadata\n",
            "for startup detection. It reports file references, numeric versions and hashes.\n",
            "It does not establish actual in-game use, read launcher settings or update profiles.\n",
            "File labels such as $GAME/<file-1> hide paths; the number is the --file argument order.\n",
            "Exit 3: partial coverage; 4: guard blocked collection; 5: guard aborted collection."
        ))
        .arg(game_label_arg())
        .arg(manual_profile_arg())
        .arg(json_flag())
        .arg(
            Arg::new("file")
                .long("file")
                .help("DLL/EXE path inside the selected profile's saved --path; see the example below")
                .value_name("RELATIVE_FILE")
                .required(true)
                .action(ArgAction::Append),
        )
}

fn schema_command() -> Command {
    Command::new("schema")
        .about("Print a report JSON Schema")
        .arg(
            Arg::new("inspection")
                .long("inspection")
                .action(ArgAction::SetTrue),
        )
        .arg(
            Arg::new("automatic")
                .long("automatic")
                .action(ArgAction::SetTrue),
        )
        .arg(
            Arg::new("discovery")
                .long("discovery")
                .action(ArgAction::SetTrue),
        )
        .arg(
            Arg::new("snapshot")
                .long("snapshot")
                .action(ArgAction::SetTrue),
        )
        .arg(
            Arg::new("comparison")
                .long("comparison")
                .action(ArgAction::SetTrue),
        )
        .arg(
            Arg::new("reassessment")
                .long("reassessment")
                .action(ArgAction::SetTrue),
        )
        .group(
            ArgGroup::new("schema-kind")
                .args([
                    "inspection",
                    "automatic",
                    "discovery",
                    "snapshot",
                    "comparison",
                    "reassessment",
                ])
                .multiple(false),
        )
}

fn debug_bundle_command() -> Command {
    Command::new("debug-bundle")
        .about("Export a strictly path-redacted diagnostics JSON bundle for bug reports")
        .after_help(concat!(
            "User-initiated export only; zero telemetry is ever transmitted.\n",
            "All buffered log messages and notes scrub $HOME, $XDG_*, $USER, and filesystem paths.\n",
            "Defaults to $XDG_STATE_HOME/gamesetupadvisor/diagnostics/gsadvisor-debug-bundle-<ts>.json."
        ))
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .value_name("PATH")
                .help("Destination .json file path or existing directory"),
        )
        .arg(
            Arg::new("note")
                .long("note")
                .value_name("TEXT")
                .action(ArgAction::Append)
                .help("Optional user note to attach (path-redacted; repeatable)"),
        )
        .arg(json_flag())
}

fn completions_command() -> Command {
    Command::new("completions")
        .about("Generate deterministic shell completions from the CLI command tree")
        .arg(
            Arg::new("shell")
                .required(true)
                .value_name("SHELL")
                .value_parser(["bash", "zsh", "fish"])
                .help("Target shell"),
        )
}

fn manpage_command() -> Command {
    Command::new("manpage")
        .about("Generate a deterministic man(1) page in roff format from the CLI command tree")
}

pub fn command() -> Command {
    Command::new(TOOL_ID)
        .display_name(DISPLAY_NAME)
        .version(VERSION)
        .long_version(LONG_VERSION)
        .about("Read-only, per-game setup advice for Linux®")
        .after_help(concat!(
            "Normal workflow: discover, then analyze GAME (or analyze --all) for guarded automatic assessment.\n",
            "profile manages cascading opt-in gsa-run launch profiles (env vars, wrappers, Gamescope).\n",
            "register/check/inspect manage saved manual-input records without reading launchers.\n",
            "Use list to find saved manual GAME/PROFILE names; use <command> --help for details.\n",
            "Draft rules produce no recommendations. The short command alias is gsadvisor.\n\n",
            "Linux® is the registered trademark of Linus Torvalds ",
            "in the U.S. and other countries."
        ))
        .arg_required_else_help(true)
        .subcommand_required(true)
        .subcommand(snapshots::command())
        .subcommand(profile::command())
        .subcommand(remediate::command())
        .subcommand(system_fix::command())
        .subcommand(rules::command())
        .subcommand(network::command())
        .subcommand(discover_command())
        .subcommand(analyze_command())
        .subcommand(integrations_command())
        .subcommand(register_command())
        .subcommand(list_command())
        .subcommand(check_command())
        .subcommand(inspect_command())
        .subcommand(schema_command())
        .subcommand(debug_bundle_command())
        .subcommand(completions_command())
        .subcommand(manpage_command())
}

fn apply_analyze_args(
    report: &mut collection::AutomaticReport,
    args: &ArgMatches,
) -> Result<(), (i32, &'static str)> {
    report.inspection.goal.target_fps = args.get_one::<u16>("target-fps").copied();
    report.inspection.goal.maximum_fps = args.get_flag("maximum-fps");
    if matches!(args.try_get_one::<bool>("preview-advice"), Ok(Some(true))) {
        report.assessment.advice = Some(gsa_advice::advice::assess(report, true).map_err(usage)?);
    }
    Ok(())
}

fn analyze_game(
    game: &collection::Game,
    args: &ArgMatches,
) -> Result<collection::AutomaticReport, (i32, &'static str)> {
    let mut report = if let Some(path) = args.get_one::<String>("session-log") {
        let path = PrivatePath::new(PathBuf::from(path))
            .map_err(|_| usage("Session log path must be absolute and valid."))?;
        gsa_advice::analyze_with_log(game, &path, &mut |_| {})
    } else {
        gsa_advice::analyze(game)
    }
    .map_err(usage)?;
    apply_analyze_args(&mut report, args)?;
    Ok(report)
}

#[derive(Serialize)]
struct AnalyzeAllEntry {
    key: String,
    title: String,
    instance: String,
    status: AnalysisStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    report: Option<collection::AutomaticReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<&'static str>,
}

#[derive(Serialize)]
struct AnalyzeAllSummary {
    total: usize,
    completed: usize,
    partial: usize,
    blocked: usize,
    aborted: usize,
    failed: usize,
    results: Vec<AnalyzeAllEntry>,
}

fn analyze_all(args: &ArgMatches) -> Result<i32, (i32, String)> {
    let (games, _) = collection::discover().map_err(|e| (2, e.to_owned()))?;
    if games.is_empty() {
        if args.get_flag("json") {
            let empty = AnalyzeAllSummary {
                total: 0,
                completed: 0,
                partial: 0,
                blocked: 0,
                aborted: 0,
                failed: 0,
                results: Vec::new(),
            };
            let text = serde_json::to_string_pretty(&empty)
                .map_err(|_| (1, "Cannot render automatic assessment summary.".to_owned()))?;
            emit(&(text + "\n")).map_err(|(c, m)| (c, m.to_owned()))?;
        } else {
            emit("No discovered games to analyze.\n").map_err(|(c, m)| (c, m.to_owned()))?;
        }
        return Ok(0);
    }

    let cancel = collection::CancelToken::new();
    let batch = gsa_advice::analyze_batch(&games, None, &cancel, |_, _, _| {});
    let include_ignored = args.get_flag("include-ignored");
    let ignored = if include_ignored {
        gsa_workspace::ignored_rules::IgnoredRules::default()
    } else {
        rules::load_ignored_rules()
    };

    let mut summary = AnalyzeAllSummary {
        total: games.len(),
        completed: 0,
        partial: 0,
        blocked: 0,
        aborted: 0,
        failed: 0,
        results: Vec::with_capacity(games.len()),
    };

    let mut suppressed_counts = Vec::with_capacity(games.len());
    for (game, (_, res)) in games.iter().zip(batch) {
        match res {
            Ok(mut report) => {
                apply_analyze_args(&mut report, args).map_err(|(c, m)| (c, m.to_owned()))?;
                let suppressed = if include_ignored {
                    0
                } else {
                    rules::suppress_ignored_entries(&mut report, &ignored)
                };
                suppressed_counts.push(suppressed);
                let status = report.status;
                match status {
                    AnalysisStatus::Completed => summary.completed += 1,
                    AnalysisStatus::Partial => summary.partial += 1,
                    AnalysisStatus::Blocked => summary.blocked += 1,
                    AnalysisStatus::Aborted => summary.aborted += 1,
                    AnalysisStatus::Failed => summary.failed += 1,
                }
                summary.results.push(AnalyzeAllEntry {
                    key: game.key.clone(),
                    title: game.title.clone(),
                    instance: game.instance.id.clone(),
                    status,
                    report: Some(report),
                    error: None,
                });
            }
            Err(err) => {
                suppressed_counts.push(0);
                summary.failed += 1;
                summary.results.push(AnalyzeAllEntry {
                    key: game.key.clone(),
                    title: game.title.clone(),
                    instance: game.instance.id.clone(),
                    status: AnalysisStatus::Failed,
                    report: None,
                    error: Some(err),
                });
            }
        }
    }

    if args.get_flag("json") {
        let text = serde_json::to_string_pretty(&summary)
            .map_err(|_| (1, "Cannot render automatic assessment summary.".to_owned()))?;
        emit(&(text + "\n")).map_err(|(c, m)| (c, m.to_owned()))?;
    } else {
        let rows: Vec<Vec<TableCell>> = summary
            .results
            .iter()
            .zip(suppressed_counts.iter().copied())
            .map(|(entry, suppressed)| {
                let tone = match entry.status {
                    AnalysisStatus::Completed => CellTone::Positive,
                    AnalysisStatus::Partial => CellTone::Warning,
                    AnalysisStatus::Blocked | AnalysisStatus::Aborted | AnalysisStatus::Failed => {
                        CellTone::Negative
                    }
                };
                let advice_cell = if let Some(ref rep) = entry.report {
                    if let Some(ref adv) = rep.assessment.advice {
                        if suppressed > 0 {
                            format!("{} finding(s) ({suppressed} ignored)", adv.findings.len())
                        } else {
                            format!("{} finding(s)", adv.findings.len())
                        }
                    } else {
                        "none".to_owned()
                    }
                } else {
                    entry.error.unwrap_or("failed").to_owned()
                };
                vec![
                    TableCell::plain(entry.key.clone()),
                    TableCell::plain(entry.title.clone()),
                    TableCell::plain(entry.instance.clone()),
                    TableCell::styled(entry.status.as_str(), tone),
                    TableCell::plain(advice_cell),
                ]
            })
            .collect();
        let mut out = render_table(
            &["GAME KEY", "TITLE", "INSTANCE", "STATUS", "ADVICE"],
            &rows,
            should_use_color(),
        );
        let _ = writeln!(
            out,
            "\nAnalyzed {} game(s): {} completed, {} partial, {} blocked, {} aborted, {} failed.",
            summary.total,
            summary.completed,
            summary.partial,
            summary.blocked,
            summary.aborted,
            summary.failed
        );
        emit(&out).map_err(|(c, m)| (c, m.to_owned()))?;
    }

    Ok(if summary.failed > 0 {
        1
    } else if summary.aborted > 0 {
        5
    } else if summary.blocked > 0 {
        4
    } else if summary.partial > 0 {
        3
    } else {
        0
    })
}

fn default_diagnostics_dir() -> Result<PathBuf, (i32, String)> {
    let base = match std::env::var_os("XDG_STATE_HOME").filter(|v| !v.is_empty()) {
        Some(v) => PathBuf::from(v),
        None => PathBuf::from(
            std::env::var_os("HOME")
                .ok_or_else(|| (2, "HOME or XDG_STATE_HOME is required.".to_owned()))?,
        )
        .join(".local/state"),
    };
    if !base.is_absolute() {
        return Err((
            2,
            "XDG_STATE_HOME/HOME must be an absolute path.".to_owned(),
        ));
    }
    Ok(base.join(TOOL_ID).join("diagnostics"))
}

fn resolve_bundle_target(
    raw_output: Option<&str>,
    generated_unix_ms: u64,
) -> Result<(PathBuf, String), (i32, String)> {
    let default_name = format!("gsadvisor-debug-bundle-{generated_unix_ms}.json");
    let Some(raw) = raw_output else {
        return Ok((default_diagnostics_dir()?, default_name));
    };
    if raw.is_empty() || raw.contains('\0') {
        return Err((2, "Invalid diagnostics bundle output path.".to_owned()));
    }
    let path = Path::new(raw);
    if path
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Err((
            2,
            "Diagnostics bundle output path must not contain '.' or '..' components.".to_owned(),
        ));
    }
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|_| (2, "Cannot determine current working directory.".to_owned()))?
            .join(path)
    };
    if raw.ends_with('/') || abs.is_dir() {
        return Ok((abs, default_name));
    }
    let parent = abs.parent().ok_or_else(|| {
        (
            2,
            "Invalid diagnostics bundle destination directory.".to_owned(),
        )
    })?;
    let file_name = abs
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| (2, "Invalid diagnostics bundle filename.".to_owned()))?;
    if !file_name.ends_with(".json") {
        return Err((
            2,
            "Diagnostics bundle filename must end with '.json'.".to_owned(),
        ));
    }
    Ok((parent.to_path_buf(), file_name.to_owned()))
}

#[derive(Serialize)]
struct DebugBundleOutput {
    output_path: PathBuf,
    schema_version: u32,
    generated_unix_ms: u64,
    generated_iso8601: String,
    log_entries: usize,
    notes_count: usize,
}

fn exec_debug_bundle(args: &ArgMatches) -> Result<i32, (i32, String)> {
    let notes: Vec<String> = args
        .get_many::<String>("note")
        .map(|vals| vals.cloned().collect())
        .unwrap_or_default();
    let bundle = logging::build_diagnostics_bundle(&notes);
    let (dest_dir, filename) = resolve_bundle_target(
        args.get_one::<String>("output").map(String::as_str),
        bundle.generated_unix_ms,
    )?;
    let written_path = logging::export_diagnostics_bundle(&dest_dir, &filename, &bundle)
        .map_err(|e| (2, e.to_string()))?;

    let iso = format_iso8601_utc(bundle.generated_unix_ms);
    if args.get_flag("json") {
        let out = DebugBundleOutput {
            output_path: written_path,
            schema_version: bundle.schema_version,
            generated_unix_ms: bundle.generated_unix_ms,
            generated_iso8601: iso,
            log_entries: bundle.logs.len(),
            notes_count: bundle.notes.len(),
        };
        let text = serde_json::to_string_pretty(&out)
            .map_err(|_| (1, "Cannot render debug-bundle output.".to_owned()))?;
        emit(&(text + "\n")).map_err(|(c, m)| (c, m.to_owned()))?;
    } else {
        let text = format!(
            "Diagnostics bundle exported: {}\nGenerated: {iso} | log entries: {} | notes: {}\nZero telemetry was sent; review the redacted JSON before sharing.\n",
            written_path.display(),
            bundle.logs.len(),
            bundle.notes.len()
        );
        emit(&text).map_err(|(c, m)| (c, m.to_owned()))?;
    }
    Ok(0)
}

fn execute(matches: &ArgMatches) -> Result<i32, (i32, String)> {
    let (name, args) = matches
        .subcommand()
        .ok_or_else(|| (2, "Missing command.".to_owned()))?;
    match name {
        "profile" => return profile::execute(args),
        "remediate" => return remediate::execute(args),
        "system-fix" => return system_fix::execute(args),
        "rules" => return rules::execute(args),
        "network" => return network::execute(args),
        "snapshot" => return snapshots::execute(args).map_err(|(c, m)| (c, m.to_owned())),
        "debug-bundle" => return exec_debug_bundle(args),
        "completions" => {
            let shell_raw = get(args, "shell");
            let script = render_completions(shell_raw)?;
            emit(&script).map_err(|(c, m)| (c, m.to_owned()))?;
            return Ok(0);
        }
        "manpage" => {
            let page = render_manpage()?;
            emit(&page).map_err(|(c, m)| (c, m.to_owned()))?;
            return Ok(0);
        }
        "schema" => {
            #[cfg(feature = "schema")]
            {
                let schema = if args.get_flag("inspection") {
                    gsa_collect::inspection::schema()
                } else if args.get_flag("automatic") {
                    collection::schema()
                } else if args.get_flag("discovery") {
                    collection::discovery_schema()
                } else if args.get_flag("snapshot") {
                    gsa_snapshots::schema()
                } else if args.get_flag("comparison") {
                    gsa_snapshots::comparison_schema()
                } else if args.get_flag("reassessment") {
                    gsa_snapshots::reassessment_schema()
                } else {
                    reports::schema()
                };
                let text = serde_json::to_string_pretty(&schema)
                    .map_err(|_| (1, "Cannot render report schema.".to_owned()))?;
                emit(&(text + "\n")).map_err(|(c, m)| (c, m.to_owned()))?;
                return Ok(0);
            }
            #[cfg(not(feature = "schema"))]
            {
                let _ = args;
                return Err((
                    2,
                    "Schema generation requires the 'schema' feature.".to_owned(),
                ));
            }
        }
        "analyze" if args.get_flag("all") => return analyze_all(args),
        _ => {}
    }
    execute_legacy(name, args).map_err(|(c, m)| (c, m.to_owned()))
}

fn execute_legacy(name: &str, args: &ArgMatches) -> Result<i32, (i32, &'static str)> {
    let registry = Registry::from_environment().map_err(usage)?;
    match name {
        "discover" => {
            let (_, report) = collection::discover().map_err(usage)?;
            emit(&if args.get_flag("json") {
                serde_json::to_string_pretty(&report)
                    .map_err(|_| (1, "Cannot render discovery."))?
                    + "\n"
            } else {
                collection::discovery_text(&report)
            })?;
            Ok(0)
        }
        "analyze" => {
            let (games, _) = collection::discover().map_err(usage)?;
            let game = games
                .iter()
                .find(|game| game.key == get(args, "id"))
                .ok_or((
                    2,
                    "Game key not found. Run discover and copy an exact GAME key.",
                ))?;
            let mut report = analyze_game(game, args)?;
            let include_ignored = args.get_flag("include-ignored");
            let ignored = if include_ignored {
                gsa_workspace::ignored_rules::IgnoredRules::default()
            } else {
                rules::load_ignored_rules()
            };
            let suppressed = if include_ignored {
                0
            } else {
                rules::suppress_ignored_entries(&mut report, &ignored)
            };
            emit(&if args.get_flag("json") {
                serde_json::to_string_pretty(&report)
                    .map_err(|_| (1, "Cannot render automatic assessment."))?
                    + "\n"
            } else {
                let mut text = gsa_workspace::report_text(&report);
                if let Some(quick_apply) = quick_apply_text(&report, &ignored) {
                    text.push_str(&quick_apply);
                }
                if suppressed > 0 {
                    let _ = writeln!(
                        text,
                        "\nSuppressed {suppressed} ignored finding(s) via IgnoredRules (pass --include-ignored to show)."
                    );
                }
                text
            })?;
            Ok(match report.status {
                AnalysisStatus::Completed => 0,
                AnalysisStatus::Partial => 3,
                AnalysisStatus::Blocked => 4,
                AnalysisStatus::Aborted => 5,
                AnalysisStatus::Failed => 1,
            })
        }
        "integrations" => {
            if let Some(instance) = args.get_one::<String>("instance") {
                let policy = match get(args, "policy").to_ascii_lowercase().as_str() {
                    "auto" => collection::IntegrationPolicy::Auto,
                    "enabled" => collection::IntegrationPolicy::Enabled,
                    "disabled" => collection::IntegrationPolicy::Disabled,
                    _ => {
                        return Err(usage(
                            "Supply auto, enabled or disabled after the instance.",
                        ));
                    }
                };
                collection::policy::set(instance, policy).map_err(usage)?;
            }
            let mut policies = collection::policy::load().map_err(usage)?;
            for id in collection::INSTANCE_IDS {
                policies
                    .entry(id.into())
                    .or_insert(collection::IntegrationPolicy::Auto);
            }
            emit(&if args.get_flag("json") {
                serde_json::to_string_pretty(&policies)
                    .map_err(|_| (1, "Cannot render policies."))?
                    + "\n"
            } else {
                policies
                    .iter()
                    .map(|(id, policy)| format!("{id}: {}\n", integration_policy_label(*policy)))
                    .collect()
            })?;
            Ok(0)
        }
        "register" => {
            let registration = registration(args).map_err(usage)?;
            registry.register(&registration).map_err(usage)?;
            emit(&format!(
                "Registered {} (profile {}).\nSaved manual inputs only; launcher and game settings were not changed.\nReview them with: gsadvisor check {} --profile {}\n",
                registration.id, registration.profile_id, registration.id, registration.profile_id
            ))?;
            Ok(0)
        }
        "list" => {
            let ids = registry.list().map_err(usage)?;
            let text = if args.get_flag("json") {
                serde_json::to_string_pretty(&ids).map_err(|_| (1, "Cannot render game list."))?
                    + "\n"
            } else if ids.is_empty() {
                "No registered games. Use register --help.\n".to_owned()
            } else {
                ids.iter()
                    .map(|key| format!("{} (profile {})\n", key.game_id, key.profile_id))
                    .collect()
            };
            emit(&text)?;
            Ok(0)
        }
        "inspect" => {
            let id = GameId::try_from(get(args, "id").to_owned()).map_err(usage)?;
            let profile = GameId::try_from(get(args, "profile").to_owned()).map_err(usage)?;
            let registration = registry.load(&id, &profile).map_err(usage)?;
            let paths = args
                .get_many::<String>("file")
                .ok_or_else(|| usage("Supply at least one --file path."))?
                .map(PathBuf::from)
                .collect::<Vec<_>>();
            let report = gsa_collect::inspection::inspect(&registration, &paths).map_err(usage)?;
            let text = if args.get_flag("json") {
                serde_json::to_string_pretty(&report)
                    .map_err(|_| (1, "Cannot render inspection."))?
                    + "\n"
            } else {
                gsa_collect::inspection::text(&report)
            };
            emit(&text)?;
            Ok(match report.status {
                AnalysisStatus::Completed => 0,
                AnalysisStatus::Partial => 3,
                AnalysisStatus::Blocked => 4,
                AnalysisStatus::Aborted => 5,
                AnalysisStatus::Failed => 1,
            })
        }
        "check" => {
            let id = GameId::try_from(get(args, "id").to_owned()).map_err(usage)?;
            let profile_id = GameId::try_from(get(args, "profile").to_owned()).map_err(usage)?;
            let registration = registry.load(&id, &profile_id).map_err(usage)?;
            let report = advice_rules::assess(&registration).map_err(|e| (1, e))?;
            let text = if args.get_flag("json") {
                reports::json(&report).map_err(|_| (1, "Cannot render report."))?
            } else {
                gsa_advice::manual_report_text(&report)
            };
            emit(&text)?;
            Ok(match report.status {
                AnalysisStatus::Completed => 0,
                AnalysisStatus::Partial => 3,
                AnalysisStatus::Blocked => 4,
                AnalysisStatus::Aborted => 5,
                AnalysisStatus::Failed => 1,
            })
        }
        _ => Err(usage("Unknown command.")),
    }
}

fn registration(args: &ArgMatches) -> Result<Registration, &'static str> {
    let id = GameId::try_from(get(args, "id").to_owned())?;
    let profile_id = GameId::try_from(get(args, "profile").to_owned())?;
    let installation = PrivatePath::new(PathBuf::from(get(args, "path")))?;
    let environment: Vec<_> = args
        .get_many::<String>("env")
        .map(|v| v.cloned().collect())
        .unwrap_or_default();
    let mut profile = launch::parse(get(args, "launch-options"), &environment);
    let family = match get(args, "runner-family") {
        "" | "unknown" => ComponentFamily::Unknown,
        "valve_proton" => ComponentFamily::ValveProton,
        "proton_experimental" => ComponentFamily::ProtonExperimental,
        "cachyos_proton" => ComponentFamily::CachyosProton,
        "ge_proton" => ComponentFamily::GeProton,
        _ => {
            return Err(
                "runner family must be valve_proton, proton_experimental, cachyos_proton, ge_proton or unknown",
            );
        }
    };
    profile.runner = ComponentIdentity {
        family,
        version: VersionLabel::new(get(args, "runner-version"))?,
        revision: revision(get(args, "runner-revision"))?,
        origin: Origin::Manual,
    };
    if let Some(revision) = revision(get(args, "vkd3d-revision"))? {
        profile.vkd3d = ComponentIdentity {
            family: ComponentFamily::Vkd3dLowLatency,
            revision: Some(revision),
            origin: Origin::Manual,
            ..Default::default()
        };
    }
    profile.features.graphics_api = Fact::manual(
        match get(args, "graphics-api") {
            "" | "unknown" => None,
            "d3d11" => Some(GraphicsApi::D3d11),
            "d3d12" => Some(GraphicsApi::D3d12),
            "vulkan" => Some(GraphicsApi::Vulkan),
            _ => return Err("graphics API must be d3d11, d3d12, vulkan or unknown"),
        },
        FactKind::Configured,
    );
    profile.features.frame_generation = Fact::manual(
        match get(args, "frame-generation") {
            "" | "unknown" => None,
            "disabled" => Some(FrameGeneration::Disabled),
            "dlss" => Some(FrameGeneration::Dlss),
            "fsr" => Some(FrameGeneration::Fsr),
            "external" => Some(FrameGeneration::External),
            _ => return Err("frame generation must be disabled, dlss, fsr, external or unknown"),
        },
        FactKind::Configured,
    );
    profile.features.low_latency_component = Fact::manual(
        presence(get(args, "low-latency-component"))?,
        FactKind::Included,
    );
    profile.features.low_latency_integration = Fact::manual(
        presence(get(args, "low-latency-integration"))?,
        FactKind::Included,
    );
    profile.system.gpu_vendor = Fact::manual(
        match get(args, "gpu-vendor") {
            "" | "unknown" => None,
            "nvidia" => Some(GpuVendor::Nvidia),
            "amd" => Some(GpuVendor::Amd),
            "intel" => Some(GpuVendor::Intel),
            "other" => Some(GpuVendor::Other),
            _ => return Err("GPU vendor must be nvidia, amd, intel, other or unknown"),
        },
        FactKind::Included,
    );
    Ok(Registration {
        id,
        profile_id,
        installation,
        profile,
    })
}

fn presence(value: &str) -> Result<Option<bool>, &'static str> {
    match value {
        "" | "unknown" => Ok(None),
        "present" => Ok(Some(true)),
        "absent" => Ok(Some(false)),
        _ => Err("presence must be present, absent or unknown"),
    }
}

fn revision(value: &str) -> Result<Option<Revision>, &'static str> {
    if value.is_empty() {
        Ok(None)
    } else {
        Revision::try_from(value.to_owned()).map(Some)
    }
}

fn get<'a>(args: &'a ArgMatches, name: &str) -> &'a str {
    args.get_one::<String>(name)
        .map(String::as_str)
        .unwrap_or("")
}
fn usage(message: &'static str) -> (i32, &'static str) {
    (2, message)
}
const fn integration_policy_label(policy: collection::IntegrationPolicy) -> &'static str {
    match policy {
        collection::IntegrationPolicy::Auto => "Auto",
        collection::IntegrationPolicy::Enabled => "Enabled",
        collection::IntegrationPolicy::Disabled => "Disabled",
    }
}
fn emit(text: &str) -> Result<(), (i32, &'static str)> {
    io::stdout()
        .lock()
        .write_all(text.as_bytes())
        .map_err(|_| (1, "Cannot write output."))
}

fn shell_quote_assignment(key: &str, value: &str) -> String {
    let is_plain = !value.is_empty()
        && value.bytes().all(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'/' | b',' | b'-')
        });
    if is_plain {
        format!("{key}={value}")
    } else {
        format!("{key}='{}'", value.replace('\'', "'\\''"))
    }
}

fn render_completions(shell_raw: &str) -> Result<String, (i32, String)> {
    let shell = match shell_raw {
        "bash" => clap_complete::Shell::Bash,
        "zsh" => clap_complete::Shell::Zsh,
        "fish" => clap_complete::Shell::Fish,
        _ => return Err((2, format!("Unsupported shell '{shell_raw}'."))),
    };
    let mut buf = Vec::new();
    for bin in ["gsadvisor", "gamesetupadvisor"] {
        let mut cmd = command();
        clap_complete::generate(shell, &mut cmd, bin, &mut buf);
    }
    String::from_utf8(buf)
        .map_err(|_| (1, "Generated completions were not valid UTF-8.".to_owned()))
}

fn render_manpage() -> Result<String, (i32, String)> {
    let mut buf = Vec::new();
    let cmd = command().display_name("gsadvisor");
    clap_mangen::Man::new(cmd)
        .title("GSADVISOR")
        .render(&mut buf)
        .map_err(|_| (1, "Cannot render manpage.".to_owned()))?;
    let mut out = String::from_utf8(buf)
        .map_err(|_| (1, "Generated manpage was not valid UTF-8.".to_owned()))?;
    out.push_str(
        ".SH ENVIRONMENT\n\
         .TP\n.B XDG_CONFIG_HOME\nConfiguration root (registrations, integrations, launch profiles, ignored rules, network preferences).\n\
         .TP\n.B XDG_DATA_HOME\nSnapshot storage root.\n\
         .TP\n.B XDG_STATE_HOME\nSnapshot user marks and exported diagnostics bundles.\n\
         .TP\n.B NO_COLOR\nDisable ANSI color output in terminal tables when non\\-empty.\n\
         .TP\n.B GSA_LOG\nMinimum tracing level for the path\\-redacted diagnostics ring buffer (error, warn, info, debug, trace).\n\
         .SH EXIT STATUS\n\
         .TP\n.B 0\nSuccess.\n\
         .TP\n.B 1\nUnexpected execution or I/O failure.\n\
         .TP\n.B 2\nInvalid CLI usage, missing target, or safety validation rejection.\n\
         .TP\n.B 3\nPartial analysis report (expected when manual facts are incomplete or runtime use is unverified).\n\
         .TP\n.B 4\nBlocked by the running\\-game or running\\-launcher process guard.\n\
         .TP\n.B 5\nAborted mid\\-collection because a target game process started.\n",
    );
    Ok(out)
}

fn quick_apply_text(
    report: &collection::AutomaticReport,
    ignored: &gsa_workspace::ignored_rules::IgnoredRules,
) -> Option<String> {
    use gsa_launch::launch_profile::GsaWrapper;
    use gsa_workspace::{
        ProfileAction, ProfileScopeAdvice, ignored_rules::rule_key_for_profile_item_name,
        launch_builder,
    };
    let launch = launch_builder::build(report)?;
    let visible_items: Vec<_> = launch
        .profile_items
        .iter()
        .filter(|item| {
            item.action == ProfileAction::Keep
                || !ignored.is_ignored(
                    &report.game.key,
                    &rule_key_for_profile_item_name(&item.name),
                )
        })
        .collect();
    if visible_items.is_empty() && launch.gsa_setup_command.is_none() && !launch.gsa_wrapper_active
    {
        return None;
    }

    let mut out = String::from("\nSuggested Quick-Apply (gsa-run):\n");
    if launch.gsa_wrapper_active {
        out.push_str("  gsa-run status: active in launch chain\n");
    } else {
        out.push_str("  gsa-run status: not detected in launch chain\n");
        if (matches!(
            report.integration.launcher,
            collection::Launcher::Lutris
                | collection::Launcher::Heroic
                | collection::Launcher::Faugus
        ) && report.integration.installation == collection::InstallationKind::Native)
            || (report.integration.launcher == collection::Launcher::Steam
                && matches!(
                    report.integration.installation,
                    collection::InstallationKind::Native | collection::InstallationKind::Snap
                ))
        {
            let _ = writeln!(
                out,
                "  Enable launcher wrapper: gsadvisor profile enable-launcher {}",
                report.game.key
            );
        }
        if let Some(cmd) = &launch.gsa_setup_command {
            let label = launch
                .gsa_setup_label
                .as_deref()
                .unwrap_or("One-time launcher setup");
            let _ = writeln!(out, "  Setup ({label}): {cmd}");
        }
        if let Some(note) = &launch.gsa_setup_note {
            let _ = writeln!(out, "  Note: {note}");
        }
    }

    let mut global_flags = Vec::new();
    let mut game_flags = Vec::new();
    let mut baseline_items = Vec::new();
    for item in visible_items {
        if item.action == ProfileAction::Keep {
            let label = match &item.value {
                Some(val) => format!("{}={val}", item.name),
                None => item.name.clone(),
            };
            baseline_items.push(label);
            continue;
        }
        let target = match item.scope {
            ProfileScopeAdvice::GlobalDefault => &mut global_flags,
            ProfileScopeAdvice::PerGameOnly => &mut game_flags,
        };
        if GsaWrapper::from_name(&item.name).is_some() {
            match item.action {
                ProfileAction::Enable => target.push(format!("--wrapper {}", item.name)),
                ProfileAction::Disable => target.push(format!("--disable-wrapper {}", item.name)),
                ProfileAction::Keep => {}
            }
        } else {
            match (item.action, &item.value) {
                (ProfileAction::Enable | ProfileAction::Disable, Some(val)) => {
                    target.push(format!("--env {}", shell_quote_assignment(&item.name, val)));
                }
                (ProfileAction::Disable, None) => {
                    target.push(format!("--unset {}", item.name));
                }
                _ => {}
            }
        }
    }

    if !global_flags.is_empty() {
        let _ = writeln!(
            out,
            "  Global defaults: gsadvisor profile set --global {}",
            global_flags.join(" ")
        );
    }
    if !game_flags.is_empty() {
        let _ = writeln!(
            out,
            "  Per-game overrides: gsadvisor profile set {} {}",
            report.game.key,
            game_flags.join(" ")
        );
    }
    if global_flags.is_empty() && game_flags.is_empty() && !baseline_items.is_empty() {
        let _ = writeln!(
            out,
            "  Verified baseline (no changes needed): {}",
            baseline_items.join(", ")
        );
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamesetupadvisor::{
        advice,
        collection::{
            ChainStatus, HostCapabilities, InstallationKind, Instance, IntegrationPolicy, Launcher,
            Method, Observation, Wrapper, graphics_config, pacing::Selection,
        },
        guard::GuardState,
        model::{AnalysisStatus, FactKind, GpuVendor},
    };

    fn sample_actionable_report(
        launcher: Launcher,
        gsa_active: bool,
    ) -> collection::AutomaticReport {
        let key = match launcher {
            Launcher::Steam => "steam-native-999999-0123456789ab",
            Launcher::Lutris => "lutris-native-0123456789ab",
            Launcher::Heroic => "heroic-native-0123456789ab",
            Launcher::Faugus => "faugus-native-0123456789ab",
            Launcher::Bottles => "bottles-native-0123456789ab",
            Launcher::Itch => "itch-native-0123456789ab",
            Launcher::Manual => "manual-0123456789ab",
        };
        let instance_id = match launcher {
            Launcher::Steam => "steam-native",
            Launcher::Lutris => "lutris-native",
            Launcher::Heroic => "heroic-native",
            Launcher::Faugus => "faugus-native",
            Launcher::Bottles => "bottles-native",
            Launcher::Itch => "itch-native",
            Launcher::Manual => "manual",
        };
        let source_name = match launcher {
            Launcher::Lutris => "lutris.game",
            _ => "steam.launch_options",
        };
        let mut observations = vec![Observation {
            source: source_name.into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some("0".repeat(64)),
        }];
        if launcher == Launcher::Lutris {
            observations.push(Observation {
                source: "lutris.library_index".into(),
                method: Method::Index,
                kind: FactKind::Configured,
                sha256: Some("1".repeat(64)),
            });
        }
        let execution_source = match launcher {
            Launcher::Lutris => "lutris.library.runner",
            _ => "steam.compatibility",
        };
        let launcher_configuration = (launcher == Launcher::Lutris).then(|| {
            collection::launcher_config::LauncherConfiguration {
                environment_order: collection::launcher_config::EnvironmentOrder::LutrisCascade,
                wine: None,
                complete: true,
                launch_unresolved: false,
                controls: vec![],
            }
        });
        let mut r = collection::AutomaticReport {
            schema_version: collection::AutomaticSchemaVersion::V3,
            envelope: collection::AutomaticEnvelope::AutomaticAssessment,
            tool: Tool::Gamesetupadvisor,
            tool_version: VERSION.into(),
            status: AnalysisStatus::Partial,
            game: collection::GameSummary {
                key: key.into(),
                title: "Demo".into(),
                instance: instance_id.into(),
                build: None,
            },
            integration: Instance {
                id: instance_id.into(),
                launcher,
                installation: InstallationKind::Native,
                policy: IntegrationPolicy::Auto,
                detected: true,
                format: "fixture".into(),
            },
            level1_while_running: RunningPolicy::Block,
            guard: gsa_collect::guard::GuardSummary {
                state: GuardState::Completed,
                reason: None,
                transitions: vec![],
                partial_insight_processes: 0,
                poll_ms: 100,
                stale_ms: 250,
                maximum_scan_ms: 1,
                insight: None,
            },
            system: collection::System {
                gpus: vec![collection::Gpu {
                    vendor: GpuVendor::Amd,
                    pci_device: "744c".into(),
                    name: None,
                    driver: Some("amdgpu".into()),
                    driver_version: None,
                }],
                host_capabilities: Some(HostCapabilities {
                    ntsync_device: true,
                    ..Default::default()
                }),
                ..Default::default()
            },
            runner: collection::RunnerReport {
                selection: None,
                execution: Some(collection::Execution {
                    platform: collection::LaunchPlatform::Windows,
                    compatibility: collection::CompatibilityKind::WindowsCompatibility,
                    source: Some(execution_source.into()),
                    steam_runtime: None,
                }),
                components: vec![],
                app_defaults: None,
                local_protonfixes: vec![],
                capabilities: Some(collection::RunnerCapabilities {
                    script_scanned: true,
                    supported_vars: vec!["PROTON_USE_NTSYNC".into()],
                }),
            },
            launch: collection::LaunchReport {
                facts: LaunchProfile::default(),
                chain: collection::LaunchChain {
                    status: ChainStatus::Supported,
                    wrappers: if gsa_active {
                        vec![Wrapper::GsaRun]
                    } else {
                        vec![]
                    },
                    ..Default::default()
                },
                setting_sources: Default::default(),
                environment_layers: vec![],
                goverlay_profiles: vec![],
                launcher_configuration,
                wrapper_files: vec![],
            },
            configuration: collection::ConfigurationReport {
                graphics: vec![],
                proton: vec![],
                pacing: vec![],
                tools: Default::default(),
                game_declarations: Default::default(),
                nvapi: collection::NvapiReport {
                    catalog_version: "0.2.1".into(),
                    catalog_sha256: "0".repeat(64),
                    reference_release: "0.7.1".into(),
                    copies: vec![],
                    declarations: Default::default(),
                    features: vec![],
                    effective_copy: gsa_collect::inspection::Unknown::Unknown,
                    runtime_use: gsa_collect::inspection::Unknown::Unknown,
                    recommendation: Recommendation::InsufficientBasis,
                },
            },
            inspection: collection::InspectionReport {
                binaries: vec![],
                anti_cheat_hints: vec![],
                mod_hygiene: None,
                d3d12_crash_evidence: None,
                controllers: None,
                session_log: None,
                game_probes: Default::default(),
                goal: collection::ComparisonGoal {
                    target_fps: None,
                    maximum_fps: false,
                },
            },
            evidence: collection::EvidenceReport {
                observations,
                coverage: vec![],
            },
            knowledge: collection::KnowledgeReport {
                version: "0.4.0".into(),
                sha256: String::new(),
                sources: vec![],
            },
            assessment: collection::AssessmentReport {
                settings: vec![],
                advice_context: Some(advice::Context {
                    steam_app_id: Some(999_999),
                    environment: Default::default(),
                    proton_options_checked: true,
                }),
                advice: None,
            },
        };
        let origin = match launcher {
            Launcher::Lutris => gsa_collect::collection::pacing::Origin::LutrisGame,
            _ => gsa_collect::collection::pacing::Origin::SteamLaunchOptions,
        };
        r.configuration.graphics.push(graphics_config::Declaration {
            key: graphics_config::Key::from_name("MESA_SHADER_CACHE_DISABLE").unwrap(),
            value: Some("true".into()),
            origin: Some(origin),
            selection: Selection::Configured,
            issue: None,
        });
        r.assessment.advice = Some(advice::assess(&r, false).unwrap());
        r
    }

    #[test]
    fn quick_apply_text_emits_steam_and_lutris_commands() {
        let empty_ignored = gsa_workspace::ignored_rules::IgnoredRules::default();
        let steam_inactive = sample_actionable_report(Launcher::Steam, false);
        let text = quick_apply_text(&steam_inactive, &empty_ignored)
            .expect("expected quick-apply section");
        assert!(text.contains("Suggested Quick-Apply (gsa-run):"));
        assert!(text.contains("not detected in launch chain"));
        assert!(text.contains("%command%"));
        assert!(text.contains("gsadvisor profile set --global"));
        assert!(text.contains("PROTON_USE_NTSYNC=1"));
        assert!(text.contains("gsadvisor profile set steam-native-999999-0123456789ab"));
        assert!(text.contains("MESA_SHADER_CACHE_DISABLE=false"));

        let mut ignored_ntsync = gsa_workspace::ignored_rules::IgnoredRules::default();
        ignored_ntsync.ignore_global("env:PROTON_USE_NTSYNC");
        let filtered_text = quick_apply_text(&steam_inactive, &ignored_ntsync)
            .expect("expected quick-apply section");
        assert!(!filtered_text.contains("PROTON_USE_NTSYNC=1"));
        assert!(filtered_text.contains("MESA_SHADER_CACHE_DISABLE=false"));

        let lutris_inactive = sample_actionable_report(Launcher::Lutris, false);
        let ltext = quick_apply_text(&lutris_inactive, &empty_ignored)
            .expect("expected quick-apply section");
        assert!(ltext.contains("gsadvisor profile enable-launcher lutris-native-0123456789ab"));

        let steam_active = sample_actionable_report(Launcher::Steam, true);
        let atext =
            quick_apply_text(&steam_active, &empty_ignored).expect("expected quick-apply section");
        assert!(atext.contains("active in launch chain"));
        assert!(!atext.contains("Setup ("));
    }

    #[test]
    fn quick_apply_text_returns_none_without_advice() {
        let empty_ignored = gsa_workspace::ignored_rules::IgnoredRules::default();
        let mut r = sample_actionable_report(Launcher::Steam, false);
        r.assessment.advice = None;
        assert!(quick_apply_text(&r, &empty_ignored).is_none());
    }

    #[test]
    fn completions_and_manpage_are_deterministic_and_cover_new_subcommands() {
        let bash_a = render_completions("bash").unwrap();
        let bash_b = render_completions("bash").unwrap();
        assert_eq!(bash_a, bash_b);
        assert!(bash_a.contains("debug-bundle"));
        assert!(bash_a.contains("completions"));
        assert!(bash_a.contains("manpage"));
        assert!(bash_a.contains("system-fix"));
        assert!(bash_a.contains("rules"));
        assert!(bash_a.contains("enable-steam-all"));
        assert!(bash_a.contains("--gamescope-enable"));
        assert!(bash_a.contains("--prefer-output"));

        let zsh = render_completions("zsh").unwrap();
        assert!(zsh.contains("#compdef gsadvisor"));
        assert!(zsh.contains("#compdef gamesetupadvisor"));
        assert!(zsh.contains("debug-bundle"));

        let fish = render_completions("fish").unwrap();
        assert!(fish.contains("complete -c gsadvisor"));
        assert!(fish.contains("complete -c gamesetupadvisor"));

        let man_a = render_manpage().unwrap();
        let man_b = render_manpage().unwrap();
        assert_eq!(man_a, man_b);
        assert!(man_a.contains(".TH GSADVISOR 1"));
        assert!(man_a.contains(".SH SUBCOMMANDS"));
        assert!(man_a.contains(".SH ENVIRONMENT"));
        assert!(man_a.contains(".SH EXIT STATUS"));
        assert!(man_a.contains("NO_COLOR"));
        assert!(man_a.contains("debug\\-bundle"));
        assert!(man_a.contains("system\\-fix"));
        assert!(man_a.contains("rules"));
    }

    #[test]
    fn integration_policy_label_avoids_debug_and_preserves_display_names() {
        assert_eq!(integration_policy_label(IntegrationPolicy::Auto), "Auto");
        assert_eq!(
            integration_policy_label(IntegrationPolicy::Enabled),
            "Enabled"
        );
        assert_eq!(
            integration_policy_label(IntegrationPolicy::Disabled),
            "Disabled"
        );
    }
}
