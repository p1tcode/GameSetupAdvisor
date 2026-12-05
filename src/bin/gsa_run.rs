#![forbid(unsafe_code)]
//! Thin, fail-closed launch wrapper for GameSetupAdvisor cascading profiles.
//!
//! Reads `$XDG_CONFIG_HOME/gamesetupadvisor/launch/global.json` and optionally
//! `$XDG_CONFIG_HOME/gamesetupadvisor/launch/games/<profile-id>.json`, applies
//! Global -> Per-Game inheritance with per-game `unset` / `disable_wrappers`,
//! prepends allowlisted system wrappers when present, and replaces itself with
//! the target command via `execvp`.
//!
//! When invoked without `--game` or `--global-only` (e.g. `gsa-run %command%`),
//! automatically resolves the launched game via `index.json` using launcher
//! environment variables (`SteamAppId`, `HEROIC_APP_NAME`, `GAMEID`,
//! `LUTRIS_GAME_UUID`), executable path, prefix, or install directory, falling
//! back cleanly to `global.json` when no per-game override matches.

use gamesetupadvisor::launch_profile::{
    EffectiveGsaProfile, GsaLaunchContext, GsaProfileStore, GsaWrapper, LookupResolution,
    resolve_game_id, validate_profile_id,
};
use std::{
    ffi::OsString,
    io::ErrorKind,
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

const USAGE: &str = "\
Usage: gsa-run [--dry-run] [--game <profile-id> | --global-only] [--] <command> [args...]
       gsa-run --version
       gsa-run --help

Apply GameSetupAdvisor global and per-game launch profiles and exec <command>.
Without --game or --global-only, gsa-run automatically matches the launched game.";

#[derive(Debug, PartialEq, Eq)]
enum ProfileMode {
    Auto,
    GlobalOnly,
    Explicit(String),
}

#[derive(Debug)]
enum Action {
    Help,
    Version,
    Run {
        mode: ProfileMode,
        dry_run: bool,
        command: Vec<OsString>,
    },
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err((code, msg)) => {
            eprintln!("gsa-run: {msg}");
            ExitCode::from(code)
        }
    }
}

fn run() -> Result<ExitCode, (u8, String)> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match parse_args(&args)? {
        Action::Help => {
            println!("{USAGE}");
            Ok(ExitCode::SUCCESS)
        }
        Action::Version => {
            println!("gsa-run {}", env!("CARGO_PKG_VERSION"));
            Ok(ExitCode::SUCCESS)
        }
        Action::Run {
            mode,
            dry_run,
            command,
        } => {
            let store = GsaProfileStore::from_environment().map_err(|e| (1, e))?;
            let (game_id, mode_label) = match mode {
                ProfileMode::Explicit(id) => {
                    let label = format!("explicit ({id})");
                    (Some(id), label)
                }
                ProfileMode::GlobalOnly => (None, "global-only".to_owned()),
                ProfileMode::Auto => {
                    let index = store.load_index().map_err(|e| (1, e))?;
                    let ctx = GsaLaunchContext::from_process(&command);
                    match resolve_game_id(&index, &ctx) {
                        LookupResolution::Matched(id) => {
                            let label = format!("auto (matched {id})");
                            (Some(id), label)
                        }
                        LookupResolution::NotFound => (None, "auto (global fallback)".to_owned()),
                        LookupResolution::Ambiguous(keys) => {
                            eprintln!(
                                "gsa-run: warning: ambiguous game lookup ({}); falling back to global profile",
                                keys.join(", ")
                            );
                            (None, "auto (ambiguous; global fallback)".to_owned())
                        }
                    }
                }
            };

            let eff = store
                .load_effective(game_id.as_deref())
                .map_err(|e| (1, e))?;

            let mut exec_argv: Vec<OsString> = Vec::new();
            for resolved in &eff.wrappers {
                match resolve_system_wrapper(resolved.wrapper) {
                    Some(path) => exec_argv.push(path.into_os_string()),
                    None => {
                        eprintln!(
                            "gsa-run: warning: wrapper '{}' is not installed; skipping",
                            resolved.wrapper.binary_name()
                        );
                    }
                }
            }
            exec_argv.extend(command);

            if dry_run {
                print_dry_run(&mode_label, &eff, &exec_argv);
                return Ok(ExitCode::SUCCESS);
            }

            let Some((program, rest)) = exec_argv.split_first() else {
                return Err((2, "missing target command".into()));
            };

            let mut cmd = Command::new(program);
            cmd.args(rest);
            for key in &eff.unset {
                cmd.env_remove(key);
            }
            for (key, entry) in &eff.env {
                cmd.env(key, &entry.value);
            }

            let err = cmd.exec();
            let exit_code = if err.kind() == ErrorKind::NotFound {
                127
            } else {
                126
            };
            Err((
                exit_code,
                format!("failed to exec '{}': {err}", program.to_string_lossy()),
            ))
        }
    }
}

fn parse_args(args: &[OsString]) -> Result<Action, (u8, String)> {
    if args.is_empty() {
        return Err((2, format!("missing arguments.\n{USAGE}")));
    }

    let mut game_id: Option<String> = None;
    let mut global_only = false;
    let mut dry_run = false;
    let mut index = 0usize;

    while index < args.len() {
        let Some(token) = args[index].to_str() else {
            break;
        };
        match token {
            "--" => {
                index += 1;
                break;
            }
            "-h" | "--help" => return Ok(Action::Help),
            "-V" | "--version" => return Ok(Action::Version),
            "--dry-run" => {
                dry_run = true;
                index += 1;
            }
            "--global-only" => {
                global_only = true;
                index += 1;
            }
            "--game" => {
                let value = args
                    .get(index + 1)
                    .and_then(|s| s.to_str())
                    .ok_or_else(|| (2, "--game requires a UTF-8 profile id".to_owned()))?;
                validate_profile_id(value).map_err(|e| (2, e))?;
                game_id = Some(value.to_owned());
                index += 2;
            }
            other if other.starts_with("--game=") => {
                let value = &other["--game=".len()..];
                validate_profile_id(value).map_err(|e| (2, e))?;
                game_id = Some(value.to_owned());
                index += 1;
            }
            other if other.starts_with('-') => {
                return Err((2, format!("unknown option '{other}'.\n{USAGE}")));
            }
            _ => break,
        }
    }

    if game_id.is_some() && global_only {
        return Err((2, "cannot combine --game and --global-only".into()));
    }

    let command = args[index..].to_vec();
    if command.is_empty() {
        return Err((2, format!("missing target command after options.\n{USAGE}")));
    }

    let mode = match (game_id, global_only) {
        (Some(id), false) => ProfileMode::Explicit(id),
        (None, true) => ProfileMode::GlobalOnly,
        (None, false) => ProfileMode::Auto,
        (Some(_), true) => unreachable!(),
    };

    Ok(Action::Run {
        mode,
        dry_run,
        command,
    })
}

fn resolve_system_wrapper(wrapper: GsaWrapper) -> Option<PathBuf> {
    let candidates = [
        Path::new(wrapper.host_path()).to_path_buf(),
        PathBuf::from("/usr/local/bin").join(wrapper.binary_name()),
    ];
    candidates.into_iter().find(|path| is_executable(path))
}

fn is_executable(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|meta| meta.is_file() && (meta.permissions().mode() & 0o111 != 0))
        .unwrap_or(false)
}

fn print_dry_run(mode_label: &str, eff: &EffectiveGsaProfile, exec_argv: &[OsString]) {
    println!("profile: {mode_label}");
    if eff.env.is_empty() {
        println!("env: (none)");
    } else {
        println!("env:");
        for (k, entry) in &eff.env {
            println!("  {k}={} [{}]", entry.value, entry.scope.label());
        }
    }
    if eff.unset.is_empty() {
        println!("unset: (none)");
    } else {
        println!("unset:");
        for k in &eff.unset {
            println!("  {k}");
        }
    }
    if eff.wrappers.is_empty() {
        println!("wrappers: (none)");
    } else {
        println!("wrappers:");
        for w in &eff.wrappers {
            println!("  {} [{}]", w.wrapper.binary_name(), w.scope.label());
        }
    }
    let rendered_cmd: Vec<String> = exec_argv
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    println!("exec: {}", rendered_cmd.join(" "));
}
