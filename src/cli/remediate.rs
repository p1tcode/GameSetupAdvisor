use super::{emit, get, usage};
use clap::{Arg, ArgAction, ArgGroup, ArgMatches, Command};
use gamesetupadvisor::{
    collection,
    remediation::{RemediationAction, RemediationOutcome, remediate_game},
};
use std::fmt::Write;

pub(super) fn command() -> Command {
    Command::new("remediate")
        .about("Disable, quarantine, or restore conflicting mod/proxy DLL files for a stopped game")
        .after_help(concat!(
            "User-triggered remediation only; detection commands never modify game files.\n",
            "Targets all detected conflicting mod/proxy artifacts when --file is omitted.\n",
            "Quarantine moves files into <game_root>/.gsa-quarantine/ with a SHA-256 manifest.\n",
            "Disable renames files in-place to <name>.disabled.\n",
            "Restore returns quarantined or disabled files without overwriting existing files.\n",
            "Exit 0: success; 2: invalid arguments/path; 4: target game is running."
        ))
        .arg(
            Arg::new("id")
                .required(true)
                .value_name("GAME")
                .help("Exact game key printed by discover; not a path or Steam App ID"),
        )
        .arg(
            Arg::new("disable")
                .long("disable")
                .action(ArgAction::SetTrue)
                .help("Rename target file(s) in place to <name>.disabled"),
        )
        .arg(
            Arg::new("quarantine")
                .long("quarantine")
                .action(ArgAction::SetTrue)
                .help("Move target file(s) into <game_root>/.gsa-quarantine/ with a manifest"),
        )
        .arg(
            Arg::new("restore")
                .long("restore")
                .action(ArgAction::SetTrue)
                .help(
                    "Restore previously quarantined or disabled file(s) if destinations are free",
                ),
        )
        .group(
            ArgGroup::new("action")
                .args(["disable", "quarantine", "restore"])
                .required(true)
                .multiple(false),
        )
        .arg(
            Arg::new("file")
                .long("file")
                .value_name("REL_PATH")
                .action(ArgAction::Append)
                .help("Relative path inside the game installation directory (repeatable)"),
        )
        .arg(
            Arg::new("dry-run")
                .long("dry-run")
                .action(ArgAction::SetTrue)
                .help("Preview planned remediation actions without modifying files"),
        )
        .arg(
            Arg::new("json")
                .long("json")
                .action(ArgAction::SetTrue)
                .help("Emit JSON"),
        )
}

fn format_text(game_key: &str, outcome: &RemediationOutcome) -> String {
    let action_label = match outcome.action {
        RemediationAction::Disable => "Disable",
        RemediationAction::Quarantine => "Quarantine",
        RemediationAction::Restore => "Restore",
    };
    let mut out = format!(
        "Remediation ({action_label}{}) — {game_key}\n",
        if outcome.dry_run { " · dry-run" } else { "" }
    );
    if outcome.processed.is_empty() {
        out.push_str("  No matching files processed.\n");
    } else {
        for item in &outcome.processed {
            let dest = item.destination_path.as_deref().unwrap_or("(unchanged)");
            let _ = writeln!(
                out,
                "  {} -> {dest}{}",
                item.relative_path,
                if item.is_directory {
                    " (directory)"
                } else {
                    ""
                }
            );
        }
    }
    if !outcome.skipped.is_empty() {
        out.push_str("Skipped:\n");
        for note in &outcome.skipped {
            let _ = writeln!(out, "  {note}");
        }
    }
    out
}

pub(super) fn execute(args: &ArgMatches) -> Result<i32, (i32, String)> {
    let action = if args.get_flag("disable") {
        RemediationAction::Disable
    } else if args.get_flag("quarantine") {
        RemediationAction::Quarantine
    } else if args.get_flag("restore") {
        RemediationAction::Restore
    } else {
        return Err((
            2,
            "Specify one of --disable, --quarantine, or --restore.".to_owned(),
        ));
    };

    let dry_run = args.get_flag("dry-run");
    let json_flag = args.get_flag("json");
    let game_key = get(args, "id");
    let files: Option<Vec<String>> = args
        .get_many::<String>("file")
        .map(|vals| vals.cloned().collect());

    let (games, _) = collection::discover().map_err(|e| {
        let (c, m) = usage(e);
        (c, m.to_owned())
    })?;
    let game = games.iter().find(|g| g.key == game_key).ok_or((
        2,
        "Game key not found. Run discover and copy an exact GAME key.".to_owned(),
    ))?;

    let outcome = remediate_game(game, action, files.as_deref(), dry_run)
        .map_err(|err| (err.exit_code(), err.to_string()))?;

    let output = if json_flag {
        serde_json::to_string_pretty(&outcome)
            .map(|s| s + "\n")
            .map_err(|_| (1, "Cannot render remediation outcome.".to_owned()))?
    } else {
        format_text(&game.key, &outcome)
    };
    emit(&output).map_err(|(c, m)| (c, m.to_owned()))?;
    Ok(0)
}
