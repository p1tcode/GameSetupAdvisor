#![forbid(unsafe_code)]
//! Launch wrapper for GameSetupAdvisor cascading profiles.
//!
//! Reads `$XDG_CONFIG_HOME/gamesetupadvisor/launch/global.json` and optionally
//! `$XDG_CONFIG_HOME/gamesetupadvisor/launch/games/<profile-id>.json`, applies
//! Global -> Per-Game inheritance with per-game `unset` / `disable_wrappers`,
//! prepends allowlisted system wrappers when present, and replaces itself with
//! the target command via `execvp`.
//!
//! By default, launches fail open on config/index/JSON/schema errors (warning to
//! stderr, skipping any invalid layer, and still executing the target command) so
//! broken config never bricks a game launch. Pass `--strict` or `--dry-run` for
//! fail-closed validation, or set `GSA_DISABLE=1` to bypass all profile logic.

use gsa_launch::launch_profile::{
    EffectiveGsaProfile, GsaLaunchContext, GsaLaunchReceipt, GsaProfileStore, GsaWrapper,
    LookupResolution, RECEIPT_SCHEMA_VERSION, ResolvedWrapper, resolve_game_id,
    validate_profile_id,
};
use rustix::fs::{Access, access};
use std::{
    ffi::{OsStr, OsString},
    io::ErrorKind,
    os::unix::process::CommandExt,
    path::{Component, Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

const USAGE: &str = "\
Usage: gsa-run [--dry-run] [--strict] [--game <profile-id> | --global-only] [--] <command> [args...]
       gsa-run --version
       gsa-run --help

Apply GameSetupAdvisor launch profiles from $GSA_CONFIG_DIR/launch/ or
$XDG_CONFIG_HOME/gamesetupadvisor/launch/ (default ~/.config/gamesetupadvisor/launch/) and exec <command>.
Without --game or --global-only, gsa-run automatically matches the launched game.
Use --dry-run to preview the resolved environment, wrappers, and command without launching.
Use --strict to abort on config/index/schema errors instead of failing open.
Set GSA_DISABLE=1 to bypass GSA profile loading and launch <command> directly.";

const HOST_BIN_FALLBACK_DIRS: &[&str] = &[
    "/usr/bin",
    "/usr/local/bin",
    "/run/current-system/sw/bin",
    "/home/linuxbrew/.linuxbrew/bin",
];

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
        strict: bool,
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
            strict,
            command,
        } => {
            if gsa_disabled() {
                if dry_run {
                    print_dry_run(
                        "disabled (GSA_DISABLE=1)",
                        &EffectiveGsaProfile::default(),
                        &command,
                    );
                    return Ok(ExitCode::SUCCESS);
                }
                eprintln!(
                    "gsa-run: GSA_DISABLE=1 is set; bypassing GSA launch profiles and launching target command directly"
                );
                return exec_target(&command, &EffectiveGsaProfile::default());
            }

            let fail_closed = dry_run || strict;
            let (store, game_id, mode_label, eff) = if fail_closed {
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
                        resolve_auto_mode(&index, &ctx)
                    }
                };
                let eff = store
                    .load_effective(game_id.as_deref())
                    .map_err(|e| (1, e))?;
                (Some(store), game_id, mode_label, eff)
            } else {
                match GsaProfileStore::from_environment() {
                    Ok(store) => {
                        let (game_id, mode_label) = match mode {
                            ProfileMode::Explicit(id) => {
                                let label = format!("explicit ({id})");
                                (Some(id), label)
                            }
                            ProfileMode::GlobalOnly => (None, "global-only".to_owned()),
                            ProfileMode::Auto => {
                                let (index, idx_warnings) = store.load_index_resilient();
                                for warning in idx_warnings {
                                    eprintln!("gsa-run: warning: {warning}");
                                }
                                let ctx = GsaLaunchContext::from_process(&command);
                                resolve_auto_mode(&index, &ctx)
                            }
                        };
                        let (eff, prof_warnings) =
                            store.load_effective_resilient(game_id.as_deref());
                        for warning in prof_warnings {
                            eprintln!("gsa-run: warning: {warning}");
                        }
                        (Some(store), game_id, mode_label, eff)
                    }
                    Err(err) => {
                        eprintln!(
                            "gsa-run: warning: {err}; launching target command without GSA overrides"
                        );
                        (
                            None,
                            None,
                            "fail-open (store unavailable)".to_owned(),
                            EffectiveGsaProfile::default(),
                        )
                    }
                }
            };

            let inside_flatpak = running_in_flatpak();
            let mut exec_argv: Vec<OsString> = Vec::new();
            let mut applied_wrappers: Vec<ResolvedWrapper> = Vec::new();
            let mut skipped_wrappers: Vec<GsaWrapper> = Vec::new();
            for resolved in &eff.wrappers {
                match resolve_system_wrapper(resolved.wrapper) {
                    Some(path) => {
                        exec_argv.push(path.into_os_string());
                        applied_wrappers.push(*resolved);
                    }
                    None => {
                        skipped_wrappers.push(resolved.wrapper);
                        eprintln!(
                            "{}",
                            unavailable_wrapper_message(
                                resolved.wrapper.binary_name(),
                                inside_flatpak,
                            )
                        );
                    }
                }
            }

            let mut applied_gamescope_args: Vec<String> = Vec::new();
            let mut applied_gamescope_scope = None;
            if let Some(gs) = &eff.gamescope {
                if already_inside_gamescope() {
                    eprintln!(
                        "gsa-run: warning: already running inside a gamescope session; skipping nested gamescope"
                    );
                } else if let Some(gs_bin) = resolve_gamescope_binary() {
                    let gs_args = gs.to_argv();
                    exec_argv.push(gs_bin.into_os_string());
                    for arg in &gs_args {
                        exec_argv.push(OsString::from(arg));
                    }
                    exec_argv.push(OsString::from("--"));
                    applied_gamescope_args = gs_args;
                    applied_gamescope_scope = Some(gs.scope);
                } else {
                    eprintln!(
                        "{}",
                        unavailable_wrapper_message("gamescope", inside_flatpak)
                    );
                }
            }
            exec_argv.extend(command);

            if dry_run {
                print_dry_run(&mode_label, &eff, &exec_argv);
                return Ok(ExitCode::SUCCESS);
            }

            let receipt_key = game_id.as_deref().unwrap_or("global");
            let receipt = GsaLaunchReceipt {
                schema_version: RECEIPT_SCHEMA_VERSION,
                timestamp_ms: now_unix_ms(),
                mode: mode_label.clone(),
                profile_id: game_id.clone(),
                env: eff.env.clone(),
                custom_env: eff.custom_env.clone(),
                unset: eff.unset.clone(),
                wrappers: applied_wrappers,
                skipped_wrappers,
                gamescope_args: applied_gamescope_args,
                gamescope_scope: applied_gamescope_scope,
            };
            log_applied_summary(&receipt);
            let receipt_saved = store
                .as_ref()
                .is_some_and(|s| s.save_receipt(receipt_key, &receipt).is_ok());
            for warning in &eff.custom_env_warnings {
                eprintln!("gsa-run: warning: {warning}");
            }
            if eff.show_launch_splash && receipt_saved && receipt.total_overrides() > 0 {
                spawn_launch_splash(receipt_key);
            }

            exec_target(&exec_argv, &eff)
        }
    }
}

fn parse_args(args: &[OsString]) -> Result<Action, (u8, String)> {
    if args.is_empty() {
        return Err((
            2,
            format!(
                "missing target command (pass --help for usage or --dry-run to preview).\n{USAGE}"
            ),
        ));
    }

    let mut game_id: Option<String> = None;
    let mut global_only = false;
    let mut dry_run = false;
    let mut strict = false;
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
            "--strict" => {
                strict = true;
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
        return Err((
            2,
            format!(
                "missing target command after options (pass --help for usage or --dry-run <command> to preview).\n{USAGE}"
            ),
        ));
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
        strict,
        command,
    })
}

fn gsa_disabled() -> bool {
    std::env::var("GSA_DISABLE").ok().is_some_and(|v| {
        let t = v.trim();
        t == "1" || t.eq_ignore_ascii_case("true") || t.eq_ignore_ascii_case("yes")
    })
}

fn resolve_auto_mode(
    index: &gsa_launch::launch_profile::GsaProfileIndex,
    ctx: &GsaLaunchContext,
) -> (Option<String>, String) {
    match resolve_game_id(index, ctx) {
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

fn exec_target(
    exec_argv: &[OsString],
    eff: &EffectiveGsaProfile,
) -> Result<ExitCode, (u8, String)> {
    let Some((program, rest)) = exec_argv.split_first() else {
        return Err((
            2,
            "missing target command (pass --help for usage or --dry-run to preview)".into(),
        ));
    };

    let mut cmd = Command::new(program);
    cmd.args(rest);
    for key in &eff.unset {
        cmd.env_remove(key);
    }
    for (key, entry) in &eff.custom_env {
        cmd.env(key, &entry.value);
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

fn running_in_flatpak() -> bool {
    is_flatpak_sandbox(Path::new("/.flatpak-info"))
}

fn is_flatpak_sandbox(marker: &Path) -> bool {
    marker.exists()
}

fn unavailable_wrapper_message(binary_name: &str, inside_flatpak: bool) -> String {
    if inside_flatpak {
        format!(
            "gsa-run: note: running inside Flatpak (/.flatpak-info); host-only wrapper '{binary_name}' is unavailable inside the sandbox and will be skipped (launch with a host gsa-run install to use host wrappers)"
        )
    } else {
        format!("gsa-run: warning: wrapper '{binary_name}' is not installed; skipping")
    }
}

fn resolve_system_wrapper(wrapper: GsaWrapper) -> Option<PathBuf> {
    resolve_host_binary(wrapper.binary_name())
}

fn resolve_gamescope_binary() -> Option<PathBuf> {
    resolve_host_binary("gamescope")
}

fn resolve_host_binary(name: &str) -> Option<PathBuf> {
    let path_env = std::env::var_os("PATH");
    resolve_host_binary_with(name, path_env.as_deref())
}

fn resolve_host_binary_with(name: &str, path_env: Option<&OsStr>) -> Option<PathBuf> {
    if name.is_empty() || name.contains('/') || name.contains('\0') {
        return None;
    }
    if let Some(path_env) = path_env {
        for dir in std::env::split_paths(path_env) {
            if dir.as_os_str().is_empty() {
                continue;
            }
            let candidate = dir.join(name);
            if is_safe_executable(&candidate) {
                return Some(candidate);
            }
        }
    }
    for dir in HOST_BIN_FALLBACK_DIRS {
        let candidate = Path::new(dir).join(name);
        if is_safe_executable(&candidate) {
            return Some(candidate);
        }
    }
    None
}

fn already_inside_gamescope() -> bool {
    std::env::var_os("GAMESCOPE_WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
        || std::env::var("WAYLAND_DISPLAY")
            .ok()
            .is_some_and(|v| v.starts_with("gamescope-"))
}

fn is_safe_path_syntax(path: &Path) -> bool {
    if !path.is_absolute()
        || !path
            .components()
            .all(|c| matches!(c, Component::RootDir | Component::Normal(_)))
    {
        return false;
    }
    let Some(s) = path.to_str() else {
        return false;
    };
    !s.is_empty()
        && s.len() <= 4096
        && !s.chars().any(|ch| {
            ch.is_control()
                || matches!(
                    ch,
                    '\'' | '"'
                        | '\\'
                        | '$'
                        | '`'
                        | ';'
                        | '|'
                        | '&'
                        | '<'
                        | '>'
                        | '('
                        | ')'
                        | '*'
                        | '?'
                        | '['
                        | ']'
                        | '{'
                        | '}'
                        | '~'
                        | '#'
                )
        })
}

fn is_safe_executable(path: &Path) -> bool {
    if !is_safe_path_syntax(path) {
        return false;
    }
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || access(path, Access::EXEC_OK).is_err() {
        return false;
    }
    let Ok(resolved) = std::fs::canonicalize(path) else {
        return false;
    };
    is_safe_path_syntax(&resolved)
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis().min(u128::from(u64::MAX)) as u64)
        .unwrap_or(0)
}

fn format_applied_summary(receipt: &GsaLaunchReceipt) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !receipt.env.is_empty() {
        let items: Vec<String> = receipt
            .env
            .iter()
            .map(|(k, e)| format!("{k}={}", e.value))
            .collect();
        parts.push(format!(
            "{} env var{} ({})",
            receipt.env.len(),
            if receipt.env.len() == 1 { "" } else { "s" },
            items.join(", ")
        ));
    }
    if !receipt.custom_env.is_empty() {
        let keys: Vec<&str> = receipt.custom_env.keys().map(String::as_str).collect();
        parts.push(format!(
            "{} custom env var{} ({})",
            receipt.custom_env.len(),
            if receipt.custom_env.len() == 1 {
                ""
            } else {
                "s"
            },
            keys.join(", ")
        ));
    }
    if !receipt.wrappers.is_empty() {
        let items: Vec<&str> = receipt
            .wrappers
            .iter()
            .map(|w| w.wrapper.binary_name())
            .collect();
        parts.push(format!(
            "{} wrapper{} ({})",
            receipt.wrappers.len(),
            if receipt.wrappers.len() == 1 { "" } else { "s" },
            items.join(", ")
        ));
    }
    if receipt.gamescope_scope.is_some() {
        let cmd = if receipt.gamescope_args.is_empty() {
            "gamescope".to_owned()
        } else {
            format!("gamescope {}", receipt.gamescope_args.join(" "))
        };
        parts.push(cmd);
    }
    if !receipt.unset.is_empty() {
        let items: Vec<&str> = receipt.unset.iter().map(String::as_str).collect();
        parts.push(format!("unset {}", items.join(", ")));
    }
    if parts.is_empty() {
        format!("gsa-run: applied {}: no active overrides", receipt.mode)
    } else {
        format!("gsa-run: applied {}: {}", receipt.mode, parts.join("; "))
    }
}

fn log_applied_summary(receipt: &GsaLaunchReceipt) {
    eprintln!("{}", format_applied_summary(receipt));
}

fn spawn_launch_splash(receipt_key: &str) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(dir) = exe.parent() else {
        return;
    };
    let desktop = dir.join("gsadvisor-desktop");
    let Ok(meta) = std::fs::symlink_metadata(&desktop) else {
        return;
    };
    if !meta.file_type().is_file() || access(&desktop, Access::EXEC_OK).is_err() {
        return;
    }
    // Strip Steam's LD_PRELOAD / LD_LIBRARY_PATH so host GTK4 never loads steam-runtime libs.
    let mut cmd = Command::new(&desktop);
    cmd.arg("--launch-splash")
        .arg(receipt_key)
        .env_remove("LD_PRELOAD")
        .env_remove("LD_LIBRARY_PATH")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let _ = cmd.spawn();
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
    if !eff.custom_env.is_empty() {
        println!("custom_env (opt-in escape hatch; bypasses Tier 1 catalog):");
        for (k, entry) in &eff.custom_env {
            println!("  {k}={} [{}]", entry.value, entry.scope.label());
        }
        for warning in &eff.custom_env_warnings {
            println!("  warning: {warning}");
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
    match &eff.gamescope {
        Some(gs) => println!("gamescope: {} [{}]", gs.display_command(), gs.scope.label()),
        None => println!("gamescope: (none)"),
    }
    let rendered_cmd: Vec<String> = exec_argv
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    println!("exec: {}", rendered_cmd.join(" "));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn resolve_host_binary_with_follows_path_symlinks_and_rejects_invalid_targets() {
        let tmp = tempfile::tempdir().unwrap();
        let path_bin = tmp.path().join("bin");
        let nix_store = tmp.path().join("nix/store/pkg/bin");
        let unsafe_dir = tmp.path().join("bad$dir");
        std::fs::create_dir_all(&path_bin).unwrap();
        std::fs::create_dir_all(&nix_store).unwrap();
        std::fs::create_dir_all(&unsafe_dir).unwrap();

        // Symlink to regular executable file in $PATH succeeds (NixOS / Linuxbrew / Guix).
        let target = nix_store.join("fake-wrapper");
        std::fs::write(&target, b"#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).unwrap();
        let link = path_bin.join("fake-wrapper");
        symlink(&target, &link).unwrap();
        assert_eq!(
            resolve_host_binary_with("fake-wrapper", Some(path_bin.as_os_str())),
            Some(link)
        );

        // Non-executable file, directory, and unsafe metacharacter path are rejected.
        let non_exec = path_bin.join("non-exec");
        std::fs::write(&non_exec, b"data").unwrap();
        std::fs::set_permissions(&non_exec, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            resolve_host_binary_with("non-exec", Some(path_bin.as_os_str())),
            None
        );

        std::fs::create_dir_all(path_bin.join("subdir-tool")).unwrap();
        assert_eq!(
            resolve_host_binary_with("subdir-tool", Some(path_bin.as_os_str())),
            None
        );

        let unsafe_exec = unsafe_dir.join("evil-tool");
        std::fs::write(&unsafe_exec, b"#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&unsafe_exec, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            resolve_host_binary_with("evil-tool", Some(unsafe_dir.as_os_str())),
            None
        );
    }

    #[test]
    fn parse_args_handles_help_version_and_passthrough_flags() {
        assert!(matches!(
            parse_args(&[OsString::from("--help")]),
            Ok(Action::Help)
        ));
        assert!(matches!(
            parse_args(&[OsString::from("-h")]),
            Ok(Action::Help)
        ));
        assert!(matches!(
            parse_args(&[OsString::from("--version")]),
            Ok(Action::Version)
        ));
        assert!(matches!(
            parse_args(&[OsString::from("-V")]),
            Ok(Action::Version)
        ));

        let pass = parse_args(&[
            OsString::from("--"),
            OsString::from("/bin/echo"),
            OsString::from("--help"),
            OsString::from("--version"),
        ])
        .unwrap();
        assert!(matches!(
            pass,
            Action::Run { command, .. }
                if command == vec![OsString::from("/bin/echo"), OsString::from("--help"), OsString::from("--version")]
        ));

        let err = parse_args(&[]).unwrap_err();
        assert_eq!(err.0, 2);
        assert!(err.1.contains("--help"));
        assert!(err.1.contains("--dry-run"));
        assert!(err.1.contains("$XDG_CONFIG_HOME/gamesetupadvisor/launch/"));
        assert!(err.1.contains("$GSA_CONFIG_DIR/launch/"));
    }

    #[test]
    fn flatpak_sandbox_detection_and_host_wrapper_note() {
        let tmp = tempfile::tempdir().unwrap();
        let marker = tmp.path().join(".flatpak-info");
        assert!(!is_flatpak_sandbox(&marker));
        std::fs::write(
            &marker,
            b"[Application]\nname=io.github.p1tcode.GameSetupAdvisor\n",
        )
        .unwrap();
        assert!(is_flatpak_sandbox(&marker));

        let note = unavailable_wrapper_message("gamemoderun", true);
        assert!(note.contains("/.flatpak-info"));
        assert!(note.contains("gamemoderun"));
        assert!(note.contains("skipped"));

        let normal = unavailable_wrapper_message("gamemoderun", false);
        assert!(normal.contains("not installed"));
    }

    #[test]
    fn applied_summary_reports_custom_env_keys_without_values_or_no_overrides() {
        use gsa_launch::launch_profile::{ProfileScope, ResolvedEnvEntry};
        use std::collections::{BTreeMap, BTreeSet};

        let mut custom_env = BTreeMap::new();
        custom_env.insert(
            "UE_CUSTOM_FLAG".to_owned(),
            ResolvedEnvEntry {
                value: "secret-custom-value".to_owned(),
                scope: ProfileScope::Global,
            },
        );
        let receipt = GsaLaunchReceipt {
            schema_version: RECEIPT_SCHEMA_VERSION,
            timestamp_ms: 1_700_000_000_000,
            mode: "global-only".to_owned(),
            profile_id: None,
            env: BTreeMap::new(),
            custom_env,
            unset: BTreeSet::new(),
            wrappers: Vec::new(),
            skipped_wrappers: Vec::new(),
            gamescope_args: Vec::new(),
            gamescope_scope: None,
        };
        let line = format_applied_summary(&receipt);
        assert!(line.contains("1 custom env var (UE_CUSTOM_FLAG)"), "{line}");
        assert!(!line.contains("no active overrides"), "{line}");
        assert!(!line.contains("secret-custom-value"), "{line}");
    }
}
