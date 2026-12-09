use super::{emit, get};
use clap::{Arg, ArgAction, ArgGroup, ArgMatches, Command};
use gamesetupadvisor::{
    gamescope_profile::GsaGamescopeConfig,
    launch_profile::{
        ApplyOperation, EffectiveGsaProfile, GsaLaunchProfile, GsaLookupEntry, GsaProfileStore,
        GsaWrapper, ProfileScope, ResolvedEnvEntry, ResolvedWrapper, apply_plan_with_lookup,
        build_apply_plan, build_global_apply_plan, is_allowed_env_key, preview_apply_plan, resolve,
        resolve_gsa_run_command, validate_profile_id,
    },
    launcher_setup::{
        self, LauncherTarget, LauncherWriteScope, disable_gsa_run, enable_gsa_run,
        has_launcher_backup, restore_launcher_backup,
    },
    tweak_catalog::{TweakTarget, find_spec, validate_control_value},
    workspace::{AttemptToken, JobEvent, JobRequest, WorkspaceService},
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    path::PathBuf,
    time::Duration,
};

pub(super) fn command() -> Command {
    let json = || {
        Arg::new("json")
            .long("json")
            .action(ArgAction::SetTrue)
            .help("Emit JSON")
    };
    let global_target = || {
        Arg::new("global")
            .long("global")
            .action(ArgAction::SetTrue)
            .help("Target the global launch profile (global.json)")
    };
    let global_launcher = || {
        Arg::new("global")
            .long("global")
            .action(ArgAction::SetTrue)
            .help("Target global launcher defaults (Lutris and Heroic only)")
    };

    Command::new("profile")
        .about("Manage cascading gsa-run launch profiles and opt-in launcher wrappers")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .after_help(concat!(
            "Launch profiles live under $XDG_CONFIG_HOME/gamesetupadvisor/launch (default ~/.config).\n",
            "Global overrides (global.json) cascade into per-game overrides (games/<id>.json).\n",
            "Only allowlisted environment variables and wrappers (game-performance, gamemoderun) are accepted.\n\n",
            "Examples:\n",
            "  gsadvisor profile path\n",
            "  gsadvisor profile set --global --env PROTON_USE_NTSYNC=1 --wrapper gamemoderun\n",
            "  gsadvisor profile set <GAME_KEY> --env VKD3D_CONFIG=descriptor_heap\n",
            "  gsadvisor profile show <GAME_KEY> --resolved\n",
            "  gsadvisor profile enable-launcher <GAME_KEY>"
        ))
        .subcommand(
            Command::new("path")
                .about("Print the launch profile directory path")
                .arg(json()),
        )
        .subcommand(
            Command::new("show")
                .about("Inspect global.json, a per-game profile, or the resolved cascade")
                .arg(
                    Arg::new("target")
                        .value_name("GAME_KEY_OR_ID")
                        .conflicts_with("global")
                        .help("Per-game profile ID or discovered game key (omit for global.json)"),
                )
                .arg(global_target())
                .arg(
                    Arg::new("resolved")
                        .long("resolved")
                        .action(ArgAction::SetTrue)
                        .help("Include the effective cascade (global + per-game)"),
                )
                .arg(json()),
        )
        .subcommand(
            Command::new("set")
                .about("Set allowlisted environment variables or wrappers in a launch profile")
                .arg(
                    Arg::new("target")
                        .value_name("GAME_KEY_OR_ID")
                        .conflicts_with("global")
                        .required_unless_present("global")
                        .help("Per-game profile ID or discovered game key"),
                )
                .arg(global_target())
                .arg(
                    Arg::new("env")
                        .long("env")
                        .value_name("KEY=VAL")
                        .action(ArgAction::Append)
                        .help("Set an allowlisted environment variable (repeatable)"),
                )
                .arg(
                    Arg::new("unset")
                        .long("unset")
                        .value_name("KEY")
                        .action(ArgAction::Append)
                        .help("Unset an allowlisted variable (per-game override or global removal)"),
                )
                .arg(
                    Arg::new("wrapper")
                        .long("wrapper")
                        .value_name("NAME")
                        .action(ArgAction::Append)
                        .help("Enable wrapper (game-performance or gamemoderun)"),
                )
                .arg(
                    Arg::new("disable-wrapper")
                        .long("disable-wrapper")
                        .value_name("NAME")
                        .action(ArgAction::Append)
                        .help("Disable wrapper (per-game override or global removal)"),
                )
                .arg(json())
                .group(
                    ArgGroup::new("changes")
                        .args(["env", "unset", "wrapper", "disable-wrapper"])
                        .multiple(true)
                        .required(true),
                ),
        )
        .subcommand(
            Command::new("clear")
                .about("Clear keys, wrappers, or an entire launch profile")
                .arg(
                    Arg::new("target")
                        .value_name("GAME_KEY_OR_ID")
                        .conflicts_with("global")
                        .required_unless_present("global")
                        .help("Per-game profile ID or discovered game key"),
                )
                .arg(global_target())
                .arg(
                    Arg::new("env")
                        .long("env")
                        .value_name("KEY")
                        .action(ArgAction::Append)
                        .help("Remove an environment assignment from this profile"),
                )
                .arg(
                    Arg::new("unset")
                        .long("unset")
                        .value_name("KEY")
                        .action(ArgAction::Append)
                        .help("Remove an explicit per-game unset entry"),
                )
                .arg(
                    Arg::new("wrapper")
                        .long("wrapper")
                        .value_name("NAME")
                        .action(ArgAction::Append)
                        .help("Clear a wrapper enable/disable override from this profile"),
                )
                .arg(
                    Arg::new("all")
                        .long("all")
                        .action(ArgAction::SetTrue)
                        .conflicts_with_all(["env", "unset", "wrapper"])
                        .help("Delete the entire profile file (and per-game index entry)"),
                )
                .arg(json())
                .group(
                    ArgGroup::new("removals")
                        .args(["env", "unset", "wrapper", "all"])
                        .multiple(true)
                        .required(true),
                ),
        )
        .subcommand(
            Command::new("enable-launcher")
                .about("Add gsa-run to a native Lutris, Heroic, or Faugus config with .bak backup")
                .arg(
                    Arg::new("game")
                        .value_name("GAME_KEY")
                        .required(true)
                        .help("Exact game key printed by discover"),
                )
                .arg(global_launcher())
                .arg(json()),
        )
        .subcommand(
            Command::new("disable-launcher")
                .about("Remove gsa-run from a native Lutris, Heroic, or Faugus config with .bak backup")
                .arg(
                    Arg::new("game")
                        .value_name("GAME_KEY")
                        .required(true)
                        .help("Exact game key printed by discover"),
                )
                .arg(global_launcher())
                .arg(json()),
        )
        .subcommand(
            Command::new("restore-launcher")
                .about("Restore a launcher config from its .bak backup")
                .arg(
                    Arg::new("game")
                        .value_name("GAME_KEY")
                        .required(true)
                        .help("Exact game key printed by discover"),
                )
                .arg(global_launcher())
                .arg(json()),
        )
}

#[derive(Serialize)]
struct PathOutput {
    root: PathBuf,
    global: PathBuf,
    games_dir: PathBuf,
    index: PathBuf,
    gsa_run_command: String,
}

#[derive(Serialize)]
struct ResolvedGamescopeJson {
    scope: ProfileScope,
    config: GsaGamescopeConfig,
    argv: Vec<String>,
}

#[derive(Serialize)]
struct EffectiveProfileJson {
    show_launch_splash: bool,
    env: BTreeMap<String, ResolvedEnvEntry>,
    unset: BTreeSet<String>,
    wrappers: Vec<ResolvedWrapper>,
    disable_wrappers: BTreeSet<GsaWrapper>,
    gamescope: Option<ResolvedGamescopeJson>,
}

impl EffectiveProfileJson {
    fn from_effective(eff: &EffectiveGsaProfile) -> Self {
        Self {
            show_launch_splash: eff.show_launch_splash,
            env: eff.env.clone(),
            unset: eff.unset.clone(),
            wrappers: eff.wrappers.clone(),
            disable_wrappers: eff.disable_wrappers.clone(),
            gamescope: eff.gamescope.as_ref().map(|gs| ResolvedGamescopeJson {
                scope: gs.scope,
                config: gs.config.clone(),
                argv: gs.to_argv(),
            }),
        }
    }
}

#[derive(Serialize)]
struct ShowOutput {
    scope: &'static str,
    game_id: Option<String>,
    path: PathBuf,
    exists: bool,
    gsa_run_command: String,
    profile: Option<GsaLaunchProfile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    resolved: Option<EffectiveProfileJson>,
}

#[derive(Serialize)]
struct SetOutput {
    scope: &'static str,
    game_id: Option<String>,
    written_files: Vec<PathBuf>,
    backup_files: Vec<PathBuf>,
    index_updated: bool,
    changes: Vec<String>,
}

#[derive(Serialize)]
struct ClearOutput {
    scope: &'static str,
    game_id: Option<String>,
    modified: bool,
    deleted: bool,
    written_files: Vec<PathBuf>,
    backup_files: Vec<PathBuf>,
    changes: Vec<String>,
}

#[derive(Serialize)]
struct LauncherActionOutput {
    launcher: &'static str,
    scope: &'static str,
    written_file: PathBuf,
    backup_file: Option<PathBuf>,
    already_enabled: bool,
    summary: String,
}

#[derive(Serialize)]
struct LauncherRestoreOutput {
    launcher: &'static str,
    scope: &'static str,
    restored_file: PathBuf,
}

struct DiscoveredGameInfo {
    found: bool,
    launcher: Option<&'static str>,
    kind: Option<&'static str>,
    lookup: Option<GsaLookupEntry>,
    launcher_target: Option<LauncherTarget>,
}

pub(super) fn execute(args: &ArgMatches) -> Result<i32, (i32, String)> {
    let (subcmd, subargs) = args.subcommand().expect("required profile subcommand");
    let store = GsaProfileStore::from_environment().map_err(|e| (2, e))?;
    match subcmd {
        "path" => exec_path(&store, subargs),
        "show" => exec_show(&store, subargs),
        "set" => exec_set(&store, subargs),
        "clear" => exec_clear(&store, subargs),
        "enable-launcher" => exec_launcher(subargs, LauncherVerb::Enable),
        "disable-launcher" => exec_launcher(subargs, LauncherVerb::Disable),
        "restore-launcher" => exec_launcher(subargs, LauncherVerb::Restore),
        _ => unreachable!("clap profile subcommands"),
    }
}

fn to_json(value: &impl Serialize) -> Result<String, (i32, String)> {
    serde_json::to_string_pretty(value)
        .map(|s| s + "\n")
        .map_err(|_| (1, "Cannot render profile output.".into()))
}

fn emit_owned(text: &str) -> Result<(), (i32, String)> {
    emit(text).map_err(|(code, msg)| (code, msg.to_owned()))
}

fn exec_path(store: &GsaProfileStore, args: &ArgMatches) -> Result<i32, (i32, String)> {
    let root = store.root().to_path_buf();
    if args.get_flag("json") {
        let out = PathOutput {
            games_dir: root.join("games"),
            global: store.global_path(),
            index: store.index_path(),
            root,
            gsa_run_command: resolve_gsa_run_command(),
        };
        emit_owned(&to_json(&out)?)?;
    } else {
        emit_owned(&format!("{}\n", root.display()))?;
    }
    Ok(0)
}

fn exec_show(store: &GsaProfileStore, args: &ArgMatches) -> Result<i32, (i32, String)> {
    let target = if args.get_flag("global") {
        None
    } else {
        args.get_one::<String>("target").map(String::as_str)
    };
    if let Some(id) = target {
        validate_profile_id(id).map_err(|e| (2, e))?;
    }

    let global = store.load_global().map_err(|e| (2, e))?;
    let (scope, path, profile, resolved) = match target {
        None => {
            let resolved = if args.get_flag("resolved") {
                Some(resolve(global.as_ref(), None))
            } else {
                None
            };
            ("global", store.global_path(), global, resolved)
        }
        Some(id) => {
            let path = store.game_path(id).map_err(|e| (2, e))?;
            let game = store.load_game(id).map_err(|e| (2, e))?;
            let resolved = if args.get_flag("resolved") {
                Some(resolve(global.as_ref(), game.as_ref()))
            } else {
                None
            };
            ("game", path, game, resolved)
        }
    };

    let gsa_run_command = resolve_gsa_run_command();
    if args.get_flag("json") {
        let out = ShowOutput {
            scope,
            game_id: target.map(str::to_owned),
            path,
            exists: profile.is_some(),
            gsa_run_command,
            profile,
            resolved: resolved.as_ref().map(EffectiveProfileJson::from_effective),
        };
        emit_owned(&to_json(&out)?)?;
        return Ok(0);
    }

    let mut out = String::new();
    match target {
        None => {
            let _ = writeln!(out, "Profile: global ({})", path.display());
        }
        Some(id) => {
            let _ = writeln!(out, "Profile: {id} ({})", path.display());
        }
    }
    let _ = writeln!(out, "gsa-run command: {gsa_run_command}");
    match &profile {
        None => {
            out.push_str("Status: not configured (no file on disk)\n");
        }
        Some(p) => {
            let _ = writeln!(
                out,
                "Status: {}",
                if p.enabled {
                    "enabled"
                } else {
                    "paused (disabled)"
                }
            );
            if p.show_launch_splash {
                out.push_str("Launch splash: enabled\n");
            }
            if !p.env.is_empty() {
                out.push_str("Environment:\n");
                for (k, v) in &p.env {
                    let _ = writeln!(out, "  {k}={v}");
                }
            }
            if !p.unset.is_empty() {
                out.push_str("Unset:\n");
                for k in &p.unset {
                    let _ = writeln!(out, "  {k}");
                }
            }
            if !p.wrappers.is_empty() {
                out.push_str("Wrappers:\n");
                for w in &p.wrappers {
                    let _ = writeln!(out, "  {}", w.binary_name());
                }
            }
            if !p.disable_wrappers.is_empty() {
                out.push_str("Disabled wrappers:\n");
                for w in &p.disable_wrappers {
                    let _ = writeln!(out, "  {}", w.binary_name());
                }
            }
            if let Some(gs) = p.gamescope.as_ref().filter(|g| !g.is_empty()) {
                let _ = writeln!(out, "Gamescope: {}", gs.display_command());
            }
            if p.is_empty() {
                out.push_str("Overrides: (empty)\n");
            }
        }
    }

    if let Some(eff) = &resolved {
        out.push_str("\nResolved cascade:\n");
        if eff.env.is_empty()
            && eff.unset.is_empty()
            && eff.wrappers.is_empty()
            && eff.disable_wrappers.is_empty()
            && eff.gamescope.is_none()
        {
            out.push_str("  (no effective overrides)\n");
        } else {
            for (k, entry) in &eff.env {
                let _ = writeln!(out, "  {k}={} [{}]", entry.value, entry.scope.short_label());
            }
            for k in &eff.unset {
                let _ = writeln!(out, "  unset {k}");
            }
            for w in &eff.wrappers {
                let _ = writeln!(
                    out,
                    "  wrapper {} [{}]",
                    w.wrapper.binary_name(),
                    w.scope.short_label()
                );
            }
            for w in &eff.disable_wrappers {
                let _ = writeln!(out, "  disable wrapper {}", w.binary_name());
            }
            if let Some(gs) = &eff.gamescope {
                let _ = writeln!(
                    out,
                    "  gamescope {} [{}]",
                    gs.display_command(),
                    gs.scope.short_label()
                );
            }
        }
    }

    emit_owned(&out)?;
    Ok(0)
}

fn validate_allowed_env_key(
    key: &str,
) -> Result<&'static gamesetupadvisor::tweak_catalog::TweakSpec, (i32, String)> {
    if !is_allowed_env_key(key) {
        return Err((2, format!("Disallowed environment variable: {key}")));
    }
    let Some(spec) = find_spec(key) else {
        return Err((2, format!("Disallowed environment variable: {key}")));
    };
    if !matches!(spec.target, TweakTarget::Env(_)) {
        return Err((
            2,
            format!("'{key}' is a wrapper, not an environment variable."),
        ));
    }
    Ok(spec)
}

fn parse_wrapper(name: &str) -> Result<GsaWrapper, (i32, String)> {
    GsaWrapper::from_name(name).ok_or_else(|| {
        (
            2,
            format!("Unsupported wrapper '{name}'. Expected game-performance or gamemoderun."),
        )
    })
}

fn parse_set_operations(args: &ArgMatches) -> Result<Vec<ApplyOperation>, (i32, String)> {
    let mut ops = Vec::new();
    let mut set_env_keys = BTreeSet::new();
    let mut unset_keys = BTreeSet::new();
    let mut enabled_wrappers = BTreeSet::new();
    let mut disabled_wrappers = BTreeSet::new();

    if let Some(envs) = args.get_many::<String>("env") {
        for raw in envs {
            let Some((key, val)) = raw.split_once('=') else {
                return Err((2, format!("--env '{raw}' must be in KEY=VALUE form.")));
            };
            let spec = validate_allowed_env_key(key)?;
            let normalized = validate_control_value(spec, val).map_err(|e| (2, e))?;
            set_env_keys.insert(key.to_owned());
            ops.push(ApplyOperation::SetEnv {
                key: key.to_owned(),
                value: normalized,
            });
        }
    }

    if let Some(unsets) = args.get_many::<String>("unset") {
        for key in unsets {
            validate_allowed_env_key(key)?;
            if set_env_keys.contains(key) {
                return Err((
                    2,
                    format!("Cannot both --env and --unset '{key}' in the same command."),
                ));
            }
            unset_keys.insert(key.clone());
            ops.push(ApplyOperation::RemoveEnv { key: key.clone() });
        }
    }

    if let Some(wrappers) = args.get_many::<String>("wrapper") {
        for name in wrappers {
            let wrapper = parse_wrapper(name)?;
            enabled_wrappers.insert(wrapper);
            ops.push(ApplyOperation::EnableWrapper { wrapper });
        }
    }

    if let Some(disable_wrappers) = args.get_many::<String>("disable-wrapper") {
        for name in disable_wrappers {
            let wrapper = parse_wrapper(name)?;
            if enabled_wrappers.contains(&wrapper) {
                return Err((
                    2,
                    format!(
                        "Cannot both --wrapper and --disable-wrapper '{name}' in the same command."
                    ),
                ));
            }
            disabled_wrappers.insert(wrapper);
            ops.push(ApplyOperation::DisableWrapper { wrapper });
        }
    }

    let _ = (unset_keys, disabled_wrappers);
    Ok(ops)
}

fn exec_set(store: &GsaProfileStore, args: &ArgMatches) -> Result<i32, (i32, String)> {
    let is_global = args.get_flag("global");
    let ops = parse_set_operations(args)?;

    if is_global {
        let plan = build_global_apply_plan(store, &ops).map_err(|e| (2, e))?;
        let outcome = apply_plan_with_lookup(store, &plan, None).map_err(|e| (2, e))?;
        if args.get_flag("json") {
            let out = SetOutput {
                scope: "global",
                game_id: None,
                written_files: outcome.written_files,
                backup_files: outcome.backup_files,
                index_updated: false,
                changes: plan.global_changes,
            };
            emit_owned(&to_json(&out)?)?;
        } else {
            emit_owned(&format!("{}\n", preview_apply_plan(&plan)))?;
        }
        return Ok(0);
    }

    let id = get(args, "target");
    validate_profile_id(id).map_err(|e| (2, e))?;
    let plan = build_apply_plan(store, id, &[], &ops).map_err(|e| (2, e))?;
    let lookup = discover_game_info(id).ok().and_then(|d| d.lookup);
    let index_updated = lookup.is_some() && plan.game_profile.is_some();
    let outcome = apply_plan_with_lookup(store, &plan, lookup.as_ref()).map_err(|e| (2, e))?;

    if args.get_flag("json") {
        let out = SetOutput {
            scope: "game",
            game_id: Some(id.to_owned()),
            written_files: outcome.written_files,
            backup_files: outcome.backup_files,
            index_updated,
            changes: plan.game_changes,
        };
        emit_owned(&to_json(&out)?)?;
    } else {
        let mut msg = preview_apply_plan(&plan);
        if index_updated {
            msg.push_str("\nIndex updated for automatic gsa-run game detection.");
        }
        msg.push('\n');
        emit_owned(&msg)?;
    }
    Ok(0)
}

fn exec_clear(store: &GsaProfileStore, args: &ArgMatches) -> Result<i32, (i32, String)> {
    let is_global = args.get_flag("global");
    let target = if is_global {
        None
    } else {
        let id = get(args, "target");
        validate_profile_id(id).map_err(|e| (2, e))?;
        Some(id)
    };

    if args.get_flag("all") {
        let (deleted, path) = match target {
            None => (
                store.delete_global().map_err(|e| (2, e))?,
                store.global_path(),
            ),
            Some(id) => (
                store.delete_game(id).map_err(|e| (2, e))?,
                store.game_path(id).map_err(|e| (2, e))?,
            ),
        };
        if args.get_flag("json") {
            let out = ClearOutput {
                scope: if is_global { "global" } else { "game" },
                game_id: target.map(str::to_owned),
                modified: deleted,
                deleted,
                written_files: if deleted { vec![path] } else { Vec::new() },
                backup_files: Vec::new(),
                changes: if deleted {
                    vec!["  - deleted profile".into()]
                } else {
                    Vec::new()
                },
            };
            emit_owned(&to_json(&out)?)?;
        } else if deleted {
            emit_owned(&format!("Deleted profile: {}\n", path.display()))?;
        } else {
            emit_owned("No profile file to delete.\n")?;
        }
        return Ok(0);
    }

    let mut env_keys = Vec::new();
    if let Some(envs) = args.get_many::<String>("env") {
        for key in envs {
            validate_allowed_env_key(key)?;
            env_keys.push(key.clone());
        }
    }
    let mut unset_keys = Vec::new();
    if let Some(unsets) = args.get_many::<String>("unset") {
        for key in unsets {
            validate_allowed_env_key(key)?;
            unset_keys.push(key.clone());
        }
    }
    let mut wrappers = Vec::new();
    if let Some(ws) = args.get_many::<String>("wrapper") {
        for name in ws {
            wrappers.push(parse_wrapper(name)?);
        }
    }

    let existing: Option<GsaLaunchProfile> = match target {
        None => store.load_global().map_err(|e| (2, e))?,
        Some(id) => store.load_game(id).map_err(|e| (2, e))?,
    };
    let Some(profile) = existing else {
        if args.get_flag("json") {
            let out = ClearOutput {
                scope: if is_global { "global" } else { "game" },
                game_id: target.map(str::to_owned),
                modified: false,
                deleted: false,
                written_files: Vec::new(),
                backup_files: Vec::new(),
                changes: Vec::new(),
            };
            emit_owned(&to_json(&out)?)?;
        } else {
            emit_owned("Profile does not exist; nothing to clear.\n")?;
        }
        return Ok(0);
    };

    let mut ops = Vec::new();
    for key in env_keys {
        if profile.env.contains_key(&key) {
            ops.push(ApplyOperation::ClearEnv { key });
        }
    }
    for key in unset_keys {
        if profile.unset.contains(&key) {
            ops.push(ApplyOperation::ClearEnv { key });
        }
    }
    for wrapper in wrappers {
        if profile.wrappers.contains(&wrapper) || profile.disable_wrappers.contains(&wrapper) {
            ops.push(ApplyOperation::ClearWrapper { wrapper });
        }
    }

    if ops.is_empty() {
        if args.get_flag("json") {
            let out = ClearOutput {
                scope: if is_global { "global" } else { "game" },
                game_id: target.map(str::to_owned),
                modified: false,
                deleted: false,
                written_files: Vec::new(),
                backup_files: Vec::new(),
                changes: Vec::new(),
            };
            emit_owned(&to_json(&out)?)?;
        } else {
            emit_owned("No matching overrides in profile; nothing to clear.\n")?;
        }
        return Ok(0);
    }

    match target {
        None => {
            let plan = build_global_apply_plan(store, &ops).map_err(|e| (2, e))?;
            let outcome = apply_plan_with_lookup(store, &plan, None).map_err(|e| (2, e))?;
            if args.get_flag("json") {
                let out = ClearOutput {
                    scope: "global",
                    game_id: None,
                    modified: true,
                    deleted: false,
                    written_files: outcome.written_files,
                    backup_files: outcome.backup_files,
                    changes: plan.global_changes,
                };
                emit_owned(&to_json(&out)?)?;
            } else {
                emit_owned(&format!("{}\n", preview_apply_plan(&plan)))?;
            }
        }
        Some(id) => {
            let plan = build_apply_plan(store, id, &[], &ops).map_err(|e| (2, e))?;
            let deleted = plan.game_delete;
            let outcome = apply_plan_with_lookup(store, &plan, None).map_err(|e| (2, e))?;
            if args.get_flag("json") {
                let out = ClearOutput {
                    scope: "game",
                    game_id: Some(id.to_owned()),
                    modified: true,
                    deleted,
                    written_files: outcome.written_files,
                    backup_files: outcome.backup_files,
                    changes: plan.game_changes,
                };
                emit_owned(&to_json(&out)?)?;
            } else {
                emit_owned(&format!("{}\n", preview_apply_plan(&plan)))?;
            }
        }
    }
    Ok(0)
}

#[derive(Clone, Copy)]
enum LauncherVerb {
    Enable,
    Disable,
    Restore,
}

fn exec_launcher(args: &ArgMatches, verb: LauncherVerb) -> Result<i32, (i32, String)> {
    let key = get(args, "game");
    let scope = if args.get_flag("global") {
        LauncherWriteScope::Global
    } else {
        LauncherWriteScope::PerGame
    };
    let info = discover_game_info(key)?;
    if !info.found {
        return Err((
            2,
            "Game key not found. Run discover and copy an exact GAME key.".into(),
        ));
    }
    let Some(target) = info.launcher_target else {
        let msg = if info.launcher == Some("Steam") && info.kind == Some("Native") {
            let gsa_cmd = resolve_gsa_run_command();
            format!(
                "Steam launch options cannot be edited safely while Steam is running. Add `{gsa_cmd} %command%` manually in Steam -> Properties -> Launch Options."
            )
        } else {
            "Automated launcher setup is only supported for native Lutris, Heroic, and Faugus installations.".into()
        };
        return Err((2, msg));
    };

    if scope == LauncherWriteScope::Global && !target.supports_global() {
        return Err((
            2,
            format!(
                "--global launcher setup is not supported for {} (only Lutris and Heroic support global launcher defaults).",
                target.launcher_name()
            ),
        ));
    }

    let scope_label = match scope {
        LauncherWriteScope::PerGame => "per-game",
        LauncherWriteScope::Global => "global",
    };

    match verb {
        LauncherVerb::Enable => {
            let outcome = enable_gsa_run(&target, scope).map_err(|e| (2, e))?;
            if args.get_flag("json") {
                let out = LauncherActionOutput {
                    launcher: target.launcher_name(),
                    scope: scope_label,
                    written_file: outcome.written_file,
                    backup_file: outcome.backup_file,
                    already_enabled: outcome.already_enabled,
                    summary: outcome.summary,
                };
                emit_owned(&to_json(&out)?)?;
            } else {
                let mut msg = format!(
                    "{}\nFile: {}\n",
                    outcome.summary,
                    outcome.written_file.display()
                );
                if let Some(bak) = &outcome.backup_file {
                    let _ = writeln!(msg, "Backup: {}", bak.display());
                }
                emit_owned(&msg)?;
            }
        }
        LauncherVerb::Disable => {
            let outcome = disable_gsa_run(&target, scope).map_err(|e| (2, e))?;
            if args.get_flag("json") {
                let out = LauncherActionOutput {
                    launcher: target.launcher_name(),
                    scope: scope_label,
                    written_file: outcome.written_file,
                    backup_file: outcome.backup_file,
                    already_enabled: outcome.already_enabled,
                    summary: outcome.summary,
                };
                emit_owned(&to_json(&out)?)?;
            } else {
                let mut msg = format!(
                    "{}\nFile: {}\n",
                    outcome.summary,
                    outcome.written_file.display()
                );
                if let Some(bak) = &outcome.backup_file {
                    let _ = writeln!(msg, "Backup: {}", bak.display());
                }
                emit_owned(&msg)?;
            }
        }
        LauncherVerb::Restore => {
            if has_launcher_backup(&target, scope).is_none() {
                return Err((
                    2,
                    format!(
                        "No valid .bak backup found for {} ({scope_label}).",
                        target.launcher_name()
                    ),
                ));
            }
            let restored_file = restore_launcher_backup(&target, scope).map_err(|e| (2, e))?;
            if args.get_flag("json") {
                let out = LauncherRestoreOutput {
                    launcher: target.launcher_name(),
                    scope: scope_label,
                    restored_file,
                };
                emit_owned(&to_json(&out)?)?;
            } else {
                emit_owned(&format!(
                    "Restored {} ({scope_label}) config from backup: {}\n",
                    target.launcher_name(),
                    restored_file.display()
                ))?;
            }
        }
    }
    let _ = launcher_setup::preview_enable_gsa_run;
    Ok(0)
}

fn discover_game_info(key: &str) -> Result<DiscoveredGameInfo, (i32, String)> {
    let mut service = WorkspaceService::spawn().map_err(|e| (2, e.message().to_owned()))?;
    service
        .try_submit(JobRequest::Discover {
            token: AttemptToken(1),
        })
        .map_err(|e| (2, e.message().to_owned()))?;
    let event = loop {
        match service.try_recv() {
            Ok(Some(ev)) => break ev,
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Err(e) => {
                let _ = service.finish_idle();
                return Err((2, e.message().to_owned()));
            }
        }
    };
    let lookup = service.lookup_entry(key);
    let launcher_target = service.launcher_target(key);
    let _ = service.finish_idle();
    match event {
        JobEvent::Discovered {
            result: Ok(view), ..
        } => {
            if let Some(inst) = view.installations.iter().find(|i| i.key == key) {
                Ok(DiscoveredGameInfo {
                    found: true,
                    launcher: Some(inst.launcher),
                    kind: Some(inst.kind),
                    lookup,
                    launcher_target,
                })
            } else {
                Ok(DiscoveredGameInfo {
                    found: false,
                    launcher: None,
                    kind: None,
                    lookup: None,
                    launcher_target: None,
                })
            }
        }
        JobEvent::Discovered { result: Err(e), .. } => Err((2, e.message().to_owned())),
        _ => Err((2, "Unexpected discovery result.".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamesetupadvisor::launch_profile::ApplyOperation;

    #[test]
    fn profile_set_validates_allowlist_and_normalizes_catalog_values() {
        let matches = command()
            .try_get_matches_from([
                "profile",
                "set",
                "--global",
                "--env",
                "PROTON_USE_NTSYNC=1",
                "--env",
                "MESA_SHADER_CACHE_MAX_SIZE=12g",
                "--wrapper",
                "gamemoderun",
            ])
            .unwrap();
        let (_, sub) = matches.subcommand().unwrap();
        let ops = parse_set_operations(sub).unwrap();
        assert_eq!(
            ops,
            vec![
                ApplyOperation::SetEnv {
                    key: "PROTON_USE_NTSYNC".into(),
                    value: "1".into(),
                },
                ApplyOperation::SetEnv {
                    key: "MESA_SHADER_CACHE_MAX_SIZE".into(),
                    value: "12G".into(),
                },
                ApplyOperation::EnableWrapper {
                    wrapper: GsaWrapper::Gamemode,
                },
            ]
        );
    }

    #[test]
    fn profile_set_rejects_disallowed_keys_invalid_values_and_contradictions() {
        for bad_env in [
            "LD_PRELOAD=/tmp/evil.so",
            "PATH=/tmp",
            "WINEDLLOVERRIDES=dxgi=n,b",
            "WINEPREFIX=/tmp/pfx",
            "PROTONPATH=/tmp/proton",
            "API_KEY=secret",
            "PROTON_USE_NTSYNC=maybe",
            "PROTON_USE_NTSYNC",
            "gamemoderun=1",
        ] {
            let matches = command()
                .try_get_matches_from(["profile", "set", "--global", "--env", bad_env])
                .unwrap();
            let (_, sub) = matches.subcommand().unwrap();
            assert!(
                parse_set_operations(sub).is_err(),
                "expected rejection for `{bad_env}`"
            );
        }

        let conflict_env = command()
            .try_get_matches_from([
                "profile",
                "set",
                "demo-game",
                "--env",
                "PROTON_USE_NTSYNC=1",
                "--unset",
                "PROTON_USE_NTSYNC",
            ])
            .unwrap();
        let (_, sub) = conflict_env.subcommand().unwrap();
        assert!(parse_set_operations(sub).is_err());

        let conflict_wrapper = command()
            .try_get_matches_from([
                "profile",
                "set",
                "demo-game",
                "--wrapper",
                "gamemoderun",
                "--disable-wrapper",
                "gamemoderun",
            ])
            .unwrap();
        let (_, sub) = conflict_wrapper.subcommand().unwrap();
        assert!(parse_set_operations(sub).is_err());
    }

    #[test]
    fn profile_store_set_show_clear_roundtrip_and_cleanup() {
        let tmp = tempfile::tempdir().unwrap();
        let store = GsaProfileStore::with_root(tmp.path().join("launch"));

        let matches = command()
            .try_get_matches_from([
                "profile",
                "set",
                "--global",
                "--env",
                "PROTON_USE_NTSYNC=1",
                "--wrapper",
                "game-performance",
            ])
            .unwrap();
        let (_, sub) = matches.subcommand().unwrap();
        let g_ops = parse_set_operations(sub).unwrap();
        let g_plan = build_global_apply_plan(&store, &g_ops).unwrap();
        apply_plan_with_lookup(&store, &g_plan, None).unwrap();

        let game_matches = command()
            .try_get_matches_from([
                "profile",
                "set",
                "demo-game",
                "--env",
                "VKD3D_CONFIG=descriptor_heap",
                "--unset",
                "PROTON_USE_NTSYNC",
            ])
            .unwrap();
        let (_, gsub) = game_matches.subcommand().unwrap();
        let p_ops = parse_set_operations(gsub).unwrap();
        let p_plan = build_apply_plan(&store, "demo-game", &[], &p_ops).unwrap();
        apply_plan_with_lookup(&store, &p_plan, None).unwrap();

        let eff = store.load_effective(Some("demo-game")).unwrap();
        assert!(!eff.env.contains_key("PROTON_USE_NTSYNC"));
        assert!(eff.unset.contains("PROTON_USE_NTSYNC"));
        assert_eq!(
            eff.env.get("VKD3D_CONFIG").map(|e| e.value.as_str()),
            Some("descriptor_heap")
        );
        assert_eq!(eff.wrappers.len(), 1);
        assert_eq!(eff.wrappers[0].wrapper, GsaWrapper::GamePerformance);

        let clear_plan = build_apply_plan(
            &store,
            "demo-game",
            &[],
            &[
                ApplyOperation::ClearEnv {
                    key: "VKD3D_CONFIG".into(),
                },
                ApplyOperation::ClearEnv {
                    key: "PROTON_USE_NTSYNC".into(),
                },
            ],
        )
        .unwrap();
        assert!(clear_plan.game_delete);
        apply_plan_with_lookup(&store, &clear_plan, None).unwrap();
        assert!(store.load_game("demo-game").unwrap().is_none());
        assert!(!store.game_path("demo-game").unwrap().exists());
    }
}
