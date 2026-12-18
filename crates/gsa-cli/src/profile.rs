use super::{
    emit,
    format::{CellTone, TableCell, render_table, should_use_color},
    get,
};
use clap::{Arg, ArgAction, ArgGroup, ArgMatches, Command};
use gsa_actions::launcher_setup::{
    LauncherTarget, LauncherWriteScope, disable_gsa_run, enable_gsa_run, has_launcher_backup,
    is_steam_running, launcher_target_for_game, preview_disable_gsa_run, preview_enable_gsa_run,
    restore_launcher_backup,
};
use gsa_actions::pacing_cleanup::{
    PacingCleanupTarget, PacingConfigKind, apply_cleanup, discover_cleanup_targets_for_game,
    preview_cleanup,
};
use gsa_collect::collection::{self, InstallationKind, Launcher};
use gsa_launch::{
    gamescope_profile::{
        GamescopeBackend, GamescopeDrmMode, GamescopeFilter, GamescopeOrientation, GamescopeScaler,
        GamescopeWindowMode, GsaGamescopeConfig,
    },
    launch_profile::{
        ApplyOperation, EffectiveGsaProfile, GsaApplyPlan, GsaLaunchProfile, GsaLookupEntry,
        GsaProfileStore, GsaWrapper, ProfileScope, ResolvedEnvEntry, ResolvedWrapper,
        apply_plan_with_lookup, build_apply_plan, build_global_apply_plan, is_allowed_env_key,
        preview_apply_plan, resolve, resolve_gsa_run_command, validate_profile_id,
    },
    tweak_catalog::{TweakTarget, find_spec, validate_control_value},
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    path::{Path, PathBuf},
};

const GAMESCOPE_SET_ARGS: [&str; 26] = [
    "gamescope-enable",
    "gamescope-width",
    "gamescope-height",
    "gamescope-nested-width",
    "gamescope-nested-height",
    "gamescope-window-mode",
    "gamescope-refresh-rate",
    "gamescope-unfocused-refresh",
    "gamescope-framerate-limit",
    "gamescope-filter",
    "gamescope-sharpness",
    "gamescope-scaler",
    "gamescope-hdr",
    "gamescope-adaptive-sync",
    "gamescope-mangoapp",
    "gamescope-backend",
    "gamescope-grab-cursor",
    "gamescope-grab-keyboard",
    "gamescope-expose-wayland",
    "gamescope-steam",
    "gamescope-rt",
    "gamescope-immediate-flips",
    "gamescope-prefer-vk-device",
    "gamescope-prefer-output",
    "gamescope-orientation",
    "gamescope-drm-mode",
];

fn bool_arg(name: &'static str, help: &'static str) -> Arg {
    Arg::new(name)
        .long(name)
        .value_name("true|false")
        .value_parser(["true", "false", "on", "off", "1", "0"])
        .ignore_case(true)
        .help(help)
}

fn parse_bool_str(raw: &str) -> Result<bool, (i32, String)> {
    match raw.to_ascii_lowercase().as_str() {
        "true" | "on" | "1" | "yes" => Ok(true),
        "false" | "off" | "0" | "no" => Ok(false),
        _ => Err((2, format!("Expected true/false (or on/off), got '{raw}'."))),
    }
}

pub(super) fn command() -> Command {
    let json = || {
        Arg::new("json")
            .long("json")
            .action(ArgAction::SetTrue)
            .help("Emit JSON")
    };
    let dry_run = || {
        Arg::new("dry-run")
            .long("dry-run")
            .action(ArgAction::SetTrue)
            .help("Preview planned launcher changes without modifying files")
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

    let mut set_cmd = Command::new("set")
        .about(
            "Set allowlisted environment variables, wrappers, Gamescope options, or splash state",
        )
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
        .arg(bool_arg(
            "enabled",
            "Enable or pause this launch profile in gsa-run",
        ))
        .arg(bool_arg(
            "launch-splash",
            "Enable or disable the gsa-run launch summary splash popup",
        ))
        .arg(bool_arg(
            "gamescope-enable",
            "Enable or disable wrapping the launch in Gamescope",
        ))
        .arg(
            Arg::new("gamescope-width")
                .long("gamescope-width")
                .value_name("PX")
                .value_parser(clap::value_parser!(u32).range(0..=65536))
                .help("Gamescope output width (-W)"),
        )
        .arg(
            Arg::new("gamescope-height")
                .long("gamescope-height")
                .value_name("PX")
                .value_parser(clap::value_parser!(u32).range(0..=65536))
                .help("Gamescope output height (-H)"),
        )
        .arg(
            Arg::new("gamescope-nested-width")
                .long("gamescope-nested-width")
                .value_name("PX")
                .value_parser(clap::value_parser!(u32).range(0..=65536))
                .help("Gamescope game/nested render width (-w)"),
        )
        .arg(
            Arg::new("gamescope-nested-height")
                .long("gamescope-nested-height")
                .value_name("PX")
                .value_parser(clap::value_parser!(u32).range(0..=65536))
                .help("Gamescope game/nested render height (-h)"),
        )
        .arg(
            Arg::new("gamescope-window-mode")
                .long("gamescope-window-mode")
                .value_name("MODE")
                .value_parser(["fullscreen", "borderless", "windowed"])
                .help("Gamescope window mode"),
        )
        .arg(
            Arg::new("gamescope-refresh-rate")
                .long("gamescope-refresh-rate")
                .value_name("HZ")
                .value_parser(clap::value_parser!(u32).range(0..=65536))
                .help("Gamescope foreground refresh rate (-r)"),
        )
        .arg(
            Arg::new("gamescope-unfocused-refresh")
                .long("gamescope-unfocused-refresh")
                .value_name("HZ")
                .value_parser(clap::value_parser!(u32).range(0..=65536))
                .help("Gamescope unfocused refresh rate (-o)"),
        )
        .arg(
            Arg::new("gamescope-framerate-limit")
                .long("gamescope-framerate-limit")
                .value_name("FPS")
                .value_parser(clap::value_parser!(u32).range(0..=65536))
                .help("Gamescope framerate limit (--framerate-limit)"),
        )
        .arg(
            Arg::new("gamescope-filter")
                .long("gamescope-filter")
                .value_name("FILTER")
                .value_parser(["off", "fsr", "nis", "linear", "nearest", "pixel", "sgsr"])
                .help("Gamescope upscaler filter (-F)"),
        )
        .arg(
            Arg::new("gamescope-sharpness")
                .long("gamescope-sharpness")
                .visible_alias("sharpness")
                .value_name("-1..20")
                .value_parser(clap::value_parser!(i32).range(-1..=20))
                .help("Gamescope upscaler sharpness (0..20, or -1 to clear)"),
        )
        .arg(
            Arg::new("gamescope-scaler")
                .long("gamescope-scaler")
                .value_name("SCALER")
                .value_parser(["auto", "integer", "fit", "fill", "stretch"])
                .help("Gamescope scaler (-S)"),
        )
        .arg(bool_arg(
            "gamescope-hdr",
            "Enable Gamescope HDR output (--hdr-enabled)",
        ))
        .arg(bool_arg(
            "gamescope-adaptive-sync",
            "Enable Gamescope VRR/adaptive sync (--adaptive-sync)",
        ))
        .arg(bool_arg(
            "gamescope-mangoapp",
            "Enable Gamescope MangoApp overlay (--mangoapp)",
        ))
        .arg(
            Arg::new("gamescope-backend")
                .long("gamescope-backend")
                .value_name("BACKEND")
                .value_parser(["auto", "wayland", "sdl", "drm", "headless", "openvr"])
                .help("Gamescope display backend (--backend)"),
        )
        .arg(bool_arg(
            "gamescope-grab-cursor",
            "Force Gamescope cursor grab (--force-grab-cursor)",
        ))
        .arg(bool_arg(
            "gamescope-grab-keyboard",
            "Grab keyboard in Gamescope (-g)",
        ))
        .arg(bool_arg(
            "gamescope-expose-wayland",
            "Expose Wayland clients inside Gamescope (--expose-wayland)",
        ))
        .arg(bool_arg(
            "gamescope-steam",
            "Enable Gamescope Steam integration (-e)",
        ))
        .arg(bool_arg(
            "gamescope-rt",
            "Enable Gamescope realtime scheduling (--rt)",
        ))
        .arg(bool_arg(
            "gamescope-immediate-flips",
            "Allow Gamescope immediate flips / tearing (--immediate-flips)",
        ))
        .arg(
            Arg::new("gamescope-prefer-vk-device")
                .long("gamescope-prefer-vk-device")
                .value_name("VENDOR:DEVICE")
                .help("Preferred Vulkan device PCI ID in hex (e.g. 1002:744c, or empty to clear)"),
        )
        .arg(
            Arg::new("gamescope-prefer-output")
                .long("gamescope-prefer-output")
                .visible_alias("prefer-output")
                .short('O')
                .value_name("OUTPUTS")
                .help("Preferred Gamescope output connector(s) (e.g. DP-1 or DP-1,HDMI-A-1, or empty to clear)"),
        )
        .arg(
            Arg::new("gamescope-orientation")
                .long("gamescope-orientation")
                .value_name("ORIENTATION")
                .value_parser(["normal", "left", "right", "upsidedown"])
                .help("Force Gamescope display orientation"),
        )
        .arg(
            Arg::new("gamescope-drm-mode")
                .long("gamescope-drm-mode")
                .value_name("DRM_MODE")
                .value_parser(["auto", "cvt", "fixed"])
                .help("Gamescope DRM mode generation"),
        )
        .arg(json());

    let mut change_args = vec![
        "env",
        "unset",
        "wrapper",
        "disable-wrapper",
        "enabled",
        "launch-splash",
    ];
    change_args.extend_from_slice(&GAMESCOPE_SET_ARGS);
    set_cmd = set_cmd.group(
        ArgGroup::new("changes")
            .args(change_args)
            .multiple(true)
            .required(true),
    );

    Command::new("profile")
        .about("Manage cascading gsa-run launch profiles and opt-in launcher wrappers")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .after_help(concat!(
            "Launch profiles live under $XDG_CONFIG_HOME/gamesetupadvisor/launch (default ~/.config).\n",
            "Global overrides (global.json) cascade into per-game overrides (games/<id>.json).\n",
            "Only allowlisted environment variables, wrappers (game-performance, gamemoderun), and typed Gamescope options are accepted.\n\n",
            "Examples:\n",
            "  gsadvisor profile path\n",
            "  gsadvisor profile list\n",
            "  gsadvisor profile set --global --env PROTON_USE_NTSYNC=1 --wrapper gamemoderun\n",
            "  gsadvisor profile set <GAME_KEY> --env VKD3D_CONFIG=descriptor_heap --gamescope-enable true --gamescope-width 2560 --gamescope-height 1440\n",
            "  gsadvisor profile show <GAME_KEY> --resolved\n",
            "  gsadvisor profile enable-launcher <GAME_KEY> --dry-run"
        ))
        .subcommand(
            Command::new("path")
                .about("Print the launch profile directory path")
                .arg(json()),
        )
        .subcommand(
            Command::new("list")
                .about("List configured global and per-game launch profiles")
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
        .subcommand(set_cmd)
        .subcommand(
            Command::new("clear")
                .about("Clear keys, wrappers, Gamescope, splash, or an entire launch profile")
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
                    Arg::new("gamescope")
                        .long("gamescope")
                        .action(ArgAction::SetTrue)
                        .help("Clear all Gamescope overrides from this profile"),
                )
                .arg(
                    Arg::new("launch-splash")
                        .long("launch-splash")
                        .action(ArgAction::SetTrue)
                        .help("Reset launch splash popup preference to off"),
                )
                .arg(
                    Arg::new("enabled")
                        .long("enabled")
                        .action(ArgAction::SetTrue)
                        .help("Reset profile paused state back to enabled"),
                )
                .arg(
                    Arg::new("all")
                        .long("all")
                        .action(ArgAction::SetTrue)
                        .conflicts_with_all([
                            "env",
                            "unset",
                            "wrapper",
                            "gamescope",
                            "launch-splash",
                            "enabled",
                        ])
                        .help("Delete the entire profile file (and per-game index entry)"),
                )
                .arg(json())
                .group(
                    ArgGroup::new("removals")
                        .args([
                            "env",
                            "unset",
                            "wrapper",
                            "gamescope",
                            "launch-splash",
                            "enabled",
                            "all",
                        ])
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
                .arg(dry_run())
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
                .arg(dry_run())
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
                .arg(dry_run())
                .arg(json()),
        )
        .subcommand(
            Command::new("enable-steam-all")
                .about("Enable gsa-run offline across all discovered native/Snap Steam games")
                .arg(dry_run())
                .arg(json()),
        )
        .subcommand(
            Command::new("clean-fps-conflict")
                .about("Remove conflicting fps_limit entries from MangoHud.conf or GOverlay bgmod.conf with backups")
                .arg(
                    Arg::new("game")
                        .value_name("GAME_KEY")
                        .required(true)
                        .help("Exact game key printed by discover"),
                )
                .arg(dry_run())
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
struct ProfileSummaryJson {
    scope: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    game_id: Option<String>,
    path: PathBuf,
    enabled: bool,
    show_launch_splash: bool,
    env_count: usize,
    custom_env_count: usize,
    unset_count: usize,
    wrappers: Vec<GsaWrapper>,
    disable_wrappers: BTreeSet<GsaWrapper>,
    gamescope_enabled: Option<bool>,
    gamescope_configured: bool,
}

impl ProfileSummaryJson {
    fn from_profile(
        scope: &'static str,
        game_id: Option<String>,
        path: PathBuf,
        profile: &GsaLaunchProfile,
    ) -> Self {
        Self {
            scope,
            game_id,
            path,
            enabled: profile.enabled,
            show_launch_splash: profile.show_launch_splash,
            env_count: profile.env.len(),
            custom_env_count: profile.custom_env.len(),
            unset_count: profile.unset.len(),
            wrappers: profile.wrappers.clone(),
            disable_wrappers: profile.disable_wrappers.clone(),
            gamescope_enabled: profile.gamescope.as_ref().and_then(|g| g.enabled),
            gamescope_configured: profile.gamescope.as_ref().is_some_and(|g| !g.is_empty()),
        }
    }
}

#[derive(Serialize)]
struct ProfileListOutput {
    root: PathBuf,
    global: Option<ProfileSummaryJson>,
    games: Vec<ProfileSummaryJson>,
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
    custom_env: BTreeMap<String, ResolvedEnvEntry>,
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
            custom_env: eff.custom_env.clone(),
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
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    dry_run: bool,
    summary: String,
}

#[derive(Serialize)]
struct LauncherRestoreOutput {
    launcher: &'static str,
    scope: &'static str,
    restored_file: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    backup_file: Option<PathBuf>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    dry_run: bool,
}

struct DiscoveredGameInfo {
    found: bool,
    is_native_steam: bool,
    lookup: Option<GsaLookupEntry>,
    launcher_target: Option<LauncherTarget>,
}

pub(super) fn execute(args: &ArgMatches) -> Result<i32, (i32, String)> {
    let (subcmd, subargs) = args
        .subcommand()
        .ok_or_else(|| (2, "Missing profile subcommand.".to_owned()))?;
    let store = GsaProfileStore::from_environment().map_err(|e| (2, e))?;
    match subcmd {
        "path" => exec_path(&store, subargs),
        "list" => exec_list(&store, subargs),
        "show" => exec_show(&store, subargs),
        "set" => exec_set(&store, subargs),
        "clear" => exec_clear(&store, subargs),
        "enable-launcher" => exec_launcher(subargs, LauncherVerb::Enable),
        "disable-launcher" => exec_launcher(subargs, LauncherVerb::Disable),
        "restore-launcher" => exec_launcher(subargs, LauncherVerb::Restore),
        "enable-steam-all" => exec_enable_steam_all(subargs),
        "clean-fps-conflict" => exec_clean_fps_conflict(subargs),
        _ => Err((2, format!("Unknown profile subcommand: {subcmd}"))),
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

fn exec_list(store: &GsaProfileStore, args: &ArgMatches) -> Result<i32, (i32, String)> {
    let global = store.load_global().map_err(|e| (2, e))?;
    let game_ids = store.list_games().map_err(|e| (2, e))?;
    let mut game_entries = Vec::with_capacity(game_ids.len());
    for id in game_ids {
        if let Some(profile) = store.load_game(&id).map_err(|e| (2, e))? {
            let path = store.game_path(&id).map_err(|e| (2, e))?;
            game_entries.push(ProfileSummaryJson::from_profile(
                "game",
                Some(id),
                path,
                &profile,
            ));
        }
    }
    let global_summary = global
        .as_ref()
        .map(|p| ProfileSummaryJson::from_profile("global", None, store.global_path(), p));

    if args.get_flag("json") {
        let out = ProfileListOutput {
            root: store.root().to_path_buf(),
            global: global_summary,
            games: game_entries,
        };
        emit_owned(&to_json(&out)?)?;
        return Ok(0);
    }

    let mut rows: Vec<Vec<TableCell>> = Vec::new();
    let push_summary = |rows: &mut Vec<Vec<TableCell>>, label: String, s: &ProfileSummaryJson| {
        let (status_text, status_tone) = if s.enabled {
            ("enabled", CellTone::Positive)
        } else {
            ("paused", CellTone::Warning)
        };
        let splash = if s.show_launch_splash { "on" } else { "off" };
        let env_str = if s.custom_env_count > 0 {
            format!("{} (+{} custom)", s.env_count, s.custom_env_count)
        } else {
            s.env_count.to_string()
        };
        let wrappers_str = if s.wrappers.is_empty() {
            "-".to_owned()
        } else {
            s.wrappers
                .iter()
                .map(|w| w.binary_name())
                .collect::<Vec<_>>()
                .join(",")
        };
        let gs_str = match (s.gamescope_enabled, s.gamescope_configured) {
            (Some(true), _) => "on",
            (Some(false), _) => "off",
            (None, true) => "defaults",
            (None, false) => "-",
        };
        rows.push(vec![
            TableCell::plain(label),
            TableCell::styled(status_text, status_tone),
            TableCell::plain(splash),
            TableCell::plain(env_str),
            TableCell::plain(wrappers_str),
            TableCell::plain(gs_str),
        ]);
    };

    if let Some(ref g) = global_summary {
        push_summary(&mut rows, "global".to_owned(), g);
    }
    for g in &game_entries {
        let label = g.game_id.clone().unwrap_or_else(|| "game".to_owned());
        push_summary(&mut rows, label, g);
    }

    if rows.is_empty() {
        emit_owned("No launch profiles configured. Use 'gsadvisor profile set --help'.\n")?;
    } else {
        let table = render_table(
            &[
                "PROFILE",
                "STATUS",
                "SPLASH",
                "ENV",
                "WRAPPERS",
                "GAMESCOPE",
            ],
            &rows,
            should_use_color(),
        );
        emit_owned(&table)?;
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

    let out = render_show_text(
        target,
        &path,
        profile.as_ref(),
        resolved.as_ref(),
        &gsa_run_command,
    );
    emit_owned(&out)?;
    Ok(0)
}

fn render_show_text(
    target: Option<&str>,
    path: &Path,
    profile: Option<&GsaLaunchProfile>,
    resolved: Option<&EffectiveGsaProfile>,
    gsa_run_command: &str,
) -> String {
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
    match profile {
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
            if !p.custom_env.is_empty() {
                out.push_str("Custom environment:\n");
                for (k, v) in &p.custom_env {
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

    if let Some(eff) = resolved {
        out.push_str("\nResolved cascade:\n");
        if eff.env.is_empty()
            && eff.custom_env.is_empty()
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
            for (k, entry) in &eff.custom_env {
                let _ = writeln!(
                    out,
                    "  {k}={} [{} custom]",
                    entry.value,
                    entry.scope.short_label()
                );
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

    out
}

fn validate_allowed_env_key(
    key: &str,
) -> Result<&'static gsa_launch::tweak_catalog::TweakSpec, (i32, String)> {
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

fn has_gamescope_args(args: &ArgMatches) -> bool {
    GAMESCOPE_SET_ARGS
        .iter()
        .any(|id| args.contains_id(id) && args.value_source(id).is_some())
}

fn merge_gamescope_args(
    args: &ArgMatches,
    base: Option<GsaGamescopeConfig>,
) -> Result<GsaGamescopeConfig, (i32, String)> {
    let mut gs = base.unwrap_or_default();
    if let Some(raw) = args.get_one::<String>("gamescope-enable") {
        gs.enabled = Some(parse_bool_str(raw)?);
    }
    if let Some(&w) = args.get_one::<u32>("gamescope-width") {
        gs.output_width = Some(w);
    }
    if let Some(&h) = args.get_one::<u32>("gamescope-height") {
        gs.output_height = Some(h);
    }
    if let Some(&w) = args.get_one::<u32>("gamescope-nested-width") {
        gs.nested_width = Some(w);
    }
    if let Some(&h) = args.get_one::<u32>("gamescope-nested-height") {
        gs.nested_height = Some(h);
    }
    if let Some(mode) = args.get_one::<String>("gamescope-window-mode") {
        gs.window_mode = Some(match mode.as_str() {
            "fullscreen" => GamescopeWindowMode::Fullscreen,
            "borderless" => GamescopeWindowMode::Borderless,
            "windowed" => GamescopeWindowMode::Windowed,
            _ => return Err((2, format!("Invalid Gamescope window mode: {mode}"))),
        });
    }
    if let Some(&r) = args.get_one::<u32>("gamescope-refresh-rate") {
        gs.refresh_rate = Some(r);
    }
    if let Some(&o) = args.get_one::<u32>("gamescope-unfocused-refresh") {
        gs.unfocused_refresh_rate = Some(o);
    }
    if let Some(&lim) = args.get_one::<u32>("gamescope-framerate-limit") {
        gs.framerate_limit = Some(lim);
    }
    if let Some(filter) = args.get_one::<String>("gamescope-filter") {
        gs.upscaler_filter = Some(if filter == "off" {
            GamescopeFilter::Off
        } else {
            GamescopeFilter::from_cli(filter)
                .ok_or_else(|| (2, format!("Invalid Gamescope filter: {filter}")))?
        });
    }
    if let Some(&sharp) = args.get_one::<i32>("gamescope-sharpness") {
        gs.sharpness = Some(sharp);
    }
    if let Some(scaler) = args.get_one::<String>("gamescope-scaler") {
        gs.scaler = Some(
            GamescopeScaler::from_cli(scaler)
                .ok_or_else(|| (2, format!("Invalid Gamescope scaler: {scaler}")))?,
        );
    }
    if let Some(raw) = args.get_one::<String>("gamescope-hdr") {
        gs.hdr_enabled = Some(parse_bool_str(raw)?);
    }
    if let Some(raw) = args.get_one::<String>("gamescope-adaptive-sync") {
        gs.adaptive_sync = Some(parse_bool_str(raw)?);
    }
    if let Some(raw) = args.get_one::<String>("gamescope-mangoapp") {
        gs.mangoapp = Some(parse_bool_str(raw)?);
    }
    if let Some(backend) = args.get_one::<String>("gamescope-backend") {
        gs.backend = Some(
            GamescopeBackend::from_cli(backend)
                .ok_or_else(|| (2, format!("Invalid Gamescope backend: {backend}")))?,
        );
    }
    if let Some(raw) = args.get_one::<String>("gamescope-grab-cursor") {
        gs.force_grab_cursor = Some(parse_bool_str(raw)?);
    }
    if let Some(raw) = args.get_one::<String>("gamescope-grab-keyboard") {
        gs.grab_keyboard = Some(parse_bool_str(raw)?);
    }
    if let Some(raw) = args.get_one::<String>("gamescope-expose-wayland") {
        gs.expose_wayland = Some(parse_bool_str(raw)?);
    }
    if let Some(raw) = args.get_one::<String>("gamescope-steam") {
        gs.steam_integration = Some(parse_bool_str(raw)?);
    }
    if let Some(raw) = args.get_one::<String>("gamescope-rt") {
        gs.rt_scheduling = Some(parse_bool_str(raw)?);
    }
    if let Some(raw) = args.get_one::<String>("gamescope-immediate-flips") {
        gs.immediate_flips = Some(parse_bool_str(raw)?);
    }
    if let Some(dev) = args.get_one::<String>("gamescope-prefer-vk-device") {
        gs.prefer_vk_device = Some(dev.clone());
    }
    if let Some(out) = args.get_one::<String>("gamescope-prefer-output") {
        gs.prefer_output = Some(out.clone());
    }
    if let Some(ori) = args.get_one::<String>("gamescope-orientation") {
        gs.force_orientation = Some(
            GamescopeOrientation::from_cli(ori)
                .ok_or_else(|| (2, format!("Invalid Gamescope orientation: {ori}")))?,
        );
    }
    if let Some(drm) = args.get_one::<String>("gamescope-drm-mode") {
        gs.generate_drm_mode = Some(match drm.as_str() {
            "auto" => GamescopeDrmMode::Auto,
            _ => GamescopeDrmMode::from_cli(drm)
                .ok_or_else(|| (2, format!("Invalid Gamescope DRM mode: {drm}")))?,
        });
    }
    gs.validate().map_err(|e| (2, e))?;
    Ok(gs)
}

fn parse_set_operations_with_existing(
    args: &ArgMatches,
    existing_gamescope: Option<GsaGamescopeConfig>,
) -> Result<(Vec<ApplyOperation>, Option<bool>), (i32, String)> {
    let mut ops = Vec::new();
    let mut set_env_keys = BTreeSet::new();
    let mut enabled_wrappers = BTreeSet::new();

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
            ops.push(ApplyOperation::DisableWrapper { wrapper });
        }
    }

    if let Some(raw) = args.get_one::<String>("enabled") {
        ops.push(ApplyOperation::SetProfileEnabled {
            enabled: parse_bool_str(raw)?,
        });
    }

    if has_gamescope_args(args) {
        let gs = merge_gamescope_args(args, existing_gamescope)?;
        ops.push(ApplyOperation::SetGamescope(Box::new(gs)));
    }

    let launch_splash = args
        .get_one::<String>("launch-splash")
        .map(|raw| parse_bool_str(raw))
        .transpose()?;

    Ok((ops, launch_splash))
}

#[cfg(test)]
fn parse_set_operations(args: &ArgMatches) -> Result<Vec<ApplyOperation>, (i32, String)> {
    let (ops, _) = parse_set_operations_with_existing(args, None)?;
    Ok(ops)
}

fn apply_launch_splash_to_plan(
    store: &GsaProfileStore,
    is_global: bool,
    game_id: Option<&str>,
    plan: &mut GsaApplyPlan,
    splash: bool,
) -> Result<(), (i32, String)> {
    let change_line = if splash {
        "  * launch splash: enabled".to_owned()
    } else {
        "  * launch splash: disabled".to_owned()
    };
    if is_global {
        if plan.global_profile.is_none() {
            plan.global_path = Some(store.global_path());
            plan.global_profile =
                Some(store.load_global().map_err(|e| (2, e))?.unwrap_or_default());
        }
        if let Some(ref mut profile) = plan.global_profile {
            profile.show_launch_splash = splash;
            profile.validate().map_err(|e| (2, e))?;
        }
        plan.global_changes.push(change_line);
        return Ok(());
    }

    let id = game_id.ok_or_else(|| (2, "Missing target game ID.".to_owned()))?;
    let path = store.game_path(id).map_err(|e| (2, e))?;
    let existing = store.load_game(id).map_err(|e| (2, e))?;
    let had_file = existing.is_some();
    let mut profile = if let Some(p) = plan.game_profile.take() {
        p
    } else if plan.game_delete {
        gsa_launch::launch_profile::GsaLaunchProfile::default()
    } else {
        existing.unwrap_or_default()
    };
    profile.show_launch_splash = splash;
    profile.validate().map_err(|e| (2, e))?;
    plan.game_id = Some(id.to_owned());
    plan.game_path = Some(path);
    if profile.is_empty() && profile.enabled && !profile.show_launch_splash {
        if had_file {
            plan.game_delete = true;
            plan.game_profile = None;
        } else {
            plan.game_id = None;
            plan.game_path = None;
            plan.game_profile = None;
        }
    } else {
        plan.game_delete = false;
        plan.game_profile = Some(profile);
    }
    plan.game_changes.push(change_line);
    Ok(())
}

fn exec_set(store: &GsaProfileStore, args: &ArgMatches) -> Result<i32, (i32, String)> {
    let is_global = args.get_flag("global");
    let existing = if is_global {
        store.load_global().map_err(|e| (2, e))?
    } else {
        let id = get(args, "target");
        validate_profile_id(id).map_err(|e| (2, e))?;
        store.load_game(id).map_err(|e| (2, e))?
    };
    let existing_gamescope = existing.and_then(|p| p.gamescope);
    let (ops, launch_splash) = parse_set_operations_with_existing(args, existing_gamescope)?;

    if is_global {
        let mut plan = if ops.is_empty() {
            GsaApplyPlan {
                global_path: None,
                global_profile: None,
                global_changes: Vec::new(),
                game_id: None,
                game_path: None,
                game_profile: None,
                game_delete: false,
                game_changes: Vec::new(),
            }
        } else {
            build_global_apply_plan(store, &ops).map_err(|e| (2, e))?
        };
        if let Some(splash) = launch_splash {
            apply_launch_splash_to_plan(store, true, None, &mut plan, splash)?;
        }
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
    let mut plan = if ops.is_empty() {
        GsaApplyPlan {
            global_path: None,
            global_profile: None,
            global_changes: Vec::new(),
            game_id: None,
            game_path: None,
            game_profile: None,
            game_delete: false,
            game_changes: Vec::new(),
        }
    } else {
        build_apply_plan(store, id, &[], &ops).map_err(|e| (2, e))?
    };
    if let Some(splash) = launch_splash {
        apply_launch_splash_to_plan(store, false, Some(id), &mut plan, splash)?;
    }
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
    if args.get_flag("gamescope") && profile.gamescope.is_some() {
        ops.push(ApplyOperation::ClearGamescope);
    }
    if args.get_flag("enabled") && !profile.enabled {
        ops.push(ApplyOperation::SetProfileEnabled { enabled: true });
    }
    let clear_splash = args.get_flag("launch-splash") && profile.show_launch_splash;

    if ops.is_empty() && !clear_splash {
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
            let mut plan = if ops.is_empty() {
                GsaApplyPlan {
                    global_path: None,
                    global_profile: None,
                    global_changes: Vec::new(),
                    game_id: None,
                    game_path: None,
                    game_profile: None,
                    game_delete: false,
                    game_changes: Vec::new(),
                }
            } else {
                build_global_apply_plan(store, &ops).map_err(|e| (2, e))?
            };
            if clear_splash {
                apply_launch_splash_to_plan(store, true, None, &mut plan, false)?;
            }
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
            let mut plan = if ops.is_empty() {
                GsaApplyPlan {
                    global_path: None,
                    global_profile: None,
                    global_changes: Vec::new(),
                    game_id: None,
                    game_path: None,
                    game_profile: None,
                    game_delete: false,
                    game_changes: Vec::new(),
                }
            } else {
                build_apply_plan(store, id, &[], &ops).map_err(|e| (2, e))?
            };
            if clear_splash {
                apply_launch_splash_to_plan(store, false, Some(id), &mut plan, false)?;
            }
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
    let dry_run = args.get_flag("dry-run");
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
        let msg = if info.is_native_steam {
            let gsa_cmd = resolve_gsa_run_command();
            format!(
                "Steam launch options could not be matched to a unique userdata/<uid>/config/localconfig.vdf (or this is a non-Steam shortcut). Close Steam or add `{gsa_cmd} %command%` manually in Steam -> Properties -> Launch Options."
            )
        } else {
            "Automated launcher setup is only supported for native Lutris, Heroic, Faugus, and offline Steam installations.".into()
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
            if dry_run {
                let summary = preview_enable_gsa_run(&target, scope);
                let target_file = target.target_path(scope).to_path_buf();
                if args.get_flag("json") {
                    let out = LauncherActionOutput {
                        launcher: target.launcher_name(),
                        scope: scope_label,
                        written_file: target_file,
                        backup_file: None,
                        already_enabled: false,
                        dry_run: true,
                        summary,
                    };
                    emit_owned(&to_json(&out)?)?;
                } else {
                    emit_owned(&format!(
                        "{summary}\n(dry-run: no launcher files modified)\n"
                    ))?;
                }
                return Ok(0);
            }
            let outcome = enable_gsa_run(&target, scope).map_err(|e| (2, e))?;
            if args.get_flag("json") {
                let out = LauncherActionOutput {
                    launcher: target.launcher_name(),
                    scope: scope_label,
                    written_file: outcome.written_file,
                    backup_file: outcome.backup_file,
                    already_enabled: outcome.already_enabled,
                    dry_run: false,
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
            if dry_run {
                let summary = preview_disable_gsa_run(&target, scope);
                let target_file = target.target_path(scope).to_path_buf();
                if args.get_flag("json") {
                    let out = LauncherActionOutput {
                        launcher: target.launcher_name(),
                        scope: scope_label,
                        written_file: target_file,
                        backup_file: None,
                        already_enabled: false,
                        dry_run: true,
                        summary,
                    };
                    emit_owned(&to_json(&out)?)?;
                } else {
                    emit_owned(&format!(
                        "{summary}\n(dry-run: no launcher files modified)\n"
                    ))?;
                }
                return Ok(0);
            }
            let outcome = disable_gsa_run(&target, scope).map_err(|e| (2, e))?;
            if args.get_flag("json") {
                let out = LauncherActionOutput {
                    launcher: target.launcher_name(),
                    scope: scope_label,
                    written_file: outcome.written_file,
                    backup_file: outcome.backup_file,
                    already_enabled: outcome.already_enabled,
                    dry_run: false,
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
            let Some(backup_path) = has_launcher_backup(&target, scope) else {
                return Err((
                    2,
                    format!(
                        "No valid .bak backup found for {} ({scope_label}).",
                        target.launcher_name()
                    ),
                ));
            };
            if dry_run {
                let target_file = target.target_path(scope).to_path_buf();
                if args.get_flag("json") {
                    let out = LauncherRestoreOutput {
                        launcher: target.launcher_name(),
                        scope: scope_label,
                        restored_file: target_file,
                        backup_file: Some(backup_path),
                        dry_run: true,
                    };
                    emit_owned(&to_json(&out)?)?;
                } else {
                    emit_owned(&format!(
                        "Would restore {} ({scope_label}) config {} from backup: {}\n(dry-run: no launcher files modified)\n",
                        target.launcher_name(),
                        target_file.display(),
                        backup_path.display()
                    ))?;
                }
                return Ok(0);
            }
            let restored_file = restore_launcher_backup(&target, scope).map_err(|e| (2, e))?;
            if args.get_flag("json") {
                let out = LauncherRestoreOutput {
                    launcher: target.launcher_name(),
                    scope: scope_label,
                    restored_file,
                    backup_file: None,
                    dry_run: false,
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
    Ok(0)
}

fn discover_game_info(key: &str) -> Result<DiscoveredGameInfo, (i32, String)> {
    let (games, _) = collection::discover().map_err(|e| (2, e.to_owned()))?;
    if let Some(game) = games.into_iter().find(|g| g.key == key) {
        let is_native_steam = game.instance.launcher == Launcher::Steam
            && matches!(
                game.instance.installation,
                InstallationKind::Native | InstallationKind::Snap
            );
        let lookup = game.lookup_entry();
        let launcher_target = launcher_target_for_game(&game);
        Ok(DiscoveredGameInfo {
            found: true,
            is_native_steam,
            lookup,
            launcher_target,
        })
    } else {
        Ok(DiscoveredGameInfo {
            found: false,
            is_native_steam: false,
            lookup: None,
            launcher_target: None,
        })
    }
}

#[derive(Serialize)]
struct SteamBulkCandidateJson {
    key: String,
    app_id: String,
    localconfig_vdf: PathBuf,
    gsa_run_enabled: bool,
}

#[derive(Serialize)]
struct SteamBulkDryRunOutput {
    dry_run: bool,
    total_candidates: usize,
    pending_count: usize,
    already_enabled_count: usize,
    candidates: Vec<SteamBulkCandidateJson>,
}

#[derive(Serialize)]
struct SteamBulkFailedFileJson {
    path: PathBuf,
    error: String,
}

#[derive(Serialize)]
struct SteamBulkApplyOutput {
    dry_run: bool,
    total_candidates: usize,
    updated_apps: usize,
    skipped_already_enabled: usize,
    modified_files: Vec<PathBuf>,
    backup_files: Vec<PathBuf>,
    failed_files: Vec<SteamBulkFailedFileJson>,
}

fn exec_enable_steam_all(args: &ArgMatches) -> Result<i32, (i32, String)> {
    let dry_run = args.get_flag("dry-run");
    let json = args.get_flag("json");

    let mut service =
        gsa_workspace::WorkspaceService::spawn().map_err(|e| (2, e.message().to_owned()))?;
    let events = service.subscribe();
    if let Err(err) = service.try_submit(gsa_workspace::JobRequest::Discover {
        token: gsa_workspace::AttemptToken(1),
    }) {
        service.shutdown();
        return Err((2, err.message().to_owned()));
    }
    let event = match events.recv_blocking() {
        Ok(ev) => ev,
        Err(_) => {
            service.shutdown();
            return Err((
                1,
                "Workspace discovery channel closed unexpectedly.".to_owned(),
            ));
        }
    };
    service.acknowledge_event(&event);
    if let gsa_workspace::JobEvent::Discovered {
        result: Err(err), ..
    } = event
    {
        service.shutdown();
        return Err((2, err.message().to_owned()));
    }

    let executor = service.steam_bulk_executor();
    let candidates = executor.candidates();
    let total_candidates = candidates.len();

    if dry_run {
        service.shutdown();
        let already_enabled_count = candidates.iter().filter(|c| c.gsa_run_enabled).count();
        let pending_count = total_candidates.saturating_sub(already_enabled_count);
        if json {
            let out = SteamBulkDryRunOutput {
                dry_run: true,
                total_candidates,
                pending_count,
                already_enabled_count,
                candidates: candidates
                    .into_iter()
                    .map(|c| SteamBulkCandidateJson {
                        key: c.key,
                        app_id: c.app_id,
                        localconfig_vdf: c.localconfig_vdf,
                        gsa_run_enabled: c.gsa_run_enabled,
                    })
                    .collect(),
            };
            emit_owned(&to_json(&out)?)?;
        } else if candidates.is_empty() {
            emit_owned(
                "No offline-editable Steam games discovered.\n(dry-run: no launcher files modified)\n",
            )?;
        } else {
            let rows: Vec<Vec<TableCell>> = candidates
                .iter()
                .map(|c| {
                    let (status, tone) = if c.gsa_run_enabled {
                        ("already enabled", CellTone::Positive)
                    } else {
                        ("pending", CellTone::Warning)
                    };
                    vec![
                        TableCell::plain(&c.key),
                        TableCell::plain(&c.app_id),
                        TableCell::styled(status, tone),
                    ]
                })
                .collect();
            let mut out =
                render_table(&["GAME KEY", "APP ID", "STATUS"], &rows, should_use_color());
            let _ = writeln!(
                out,
                "\nWould enable gsa-run for {pending_count} Steam game(s) ({already_enabled_count} already enabled).\n(dry-run: no launcher files modified)"
            );
            emit_owned(&out)?;
        }
        return Ok(0);
    }

    match is_steam_running() {
        Ok(true) => {
            service.shutdown();
            return Err((
                4,
                "Steam is currently running. Close Steam before modifying localconfig.vdf so changes are not overwritten."
                    .to_owned(),
            ));
        }
        Ok(false) => {}
        Err(err) => {
            service.shutdown();
            return Err((2, err));
        }
    }

    if candidates.is_empty() {
        service.shutdown();
        if json {
            let out = SteamBulkApplyOutput {
                dry_run: false,
                total_candidates: 0,
                updated_apps: 0,
                skipped_already_enabled: 0,
                modified_files: Vec::new(),
                backup_files: Vec::new(),
                failed_files: Vec::new(),
            };
            emit_owned(&to_json(&out)?)?;
        } else {
            emit_owned("No offline-editable Steam games discovered.\n")?;
        }
        return Ok(0);
    }

    let keys: Vec<String> = candidates.iter().map(|c| c.key.clone()).collect();
    let outcome = match executor.enable_bulk(&keys) {
        Ok(outcome) => {
            service.shutdown();
            outcome
        }
        Err(err) => {
            service.shutdown();
            let code = if err.contains("currently running") {
                4
            } else {
                2
            };
            return Err((code, err));
        }
    };

    let has_failures = !outcome.failed_files.is_empty();
    if json {
        let out = SteamBulkApplyOutput {
            dry_run: false,
            total_candidates,
            updated_apps: outcome.updated_apps,
            skipped_already_enabled: outcome.skipped_already_enabled,
            modified_files: outcome.modified_files,
            backup_files: outcome.backup_files,
            failed_files: outcome
                .failed_files
                .into_iter()
                .map(|(path, error)| SteamBulkFailedFileJson { path, error })
                .collect(),
        };
        emit_owned(&to_json(&out)?)?;
    } else {
        let mut msg = format!(
            "Steam bulk enable complete: {} updated, {} already enabled ({} candidate(s)).\n",
            outcome.updated_apps, outcome.skipped_already_enabled, total_candidates
        );
        for path in &outcome.modified_files {
            let _ = writeln!(msg, "Modified: {}", path.display());
        }
        for bak in &outcome.backup_files {
            let _ = writeln!(msg, "Backup: {}", bak.display());
        }
        for (path, err) in &outcome.failed_files {
            let _ = writeln!(msg, "Failed {}: {err}", path.display());
        }
        emit_owned(&msg)?;
    }
    Ok(if has_failures { 1 } else { 0 })
}

#[derive(Serialize)]
struct CleanFpsTargetJson {
    kind: &'static str,
    file: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    backup_file: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    original_backup_file: Option<PathBuf>,
    removed_entries: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    preview_content: Option<String>,
}

#[derive(Serialize)]
struct CleanFpsConflictOutput {
    game_key: String,
    dry_run: bool,
    targets_found: usize,
    results: Vec<CleanFpsTargetJson>,
}

fn pacing_kind_slug(kind: PacingConfigKind) -> &'static str {
    match kind {
        PacingConfigKind::MangoHudConf => "mangohud_conf",
        PacingConfigKind::GoverlayBgmodConf => "goverlay_bgmod_conf",
    }
}

fn run_clean_fps_conflict(
    game_key: &str,
    targets: &[PacingCleanupTarget],
    dry_run: bool,
) -> Result<CleanFpsConflictOutput, (i32, String)> {
    let mut results = Vec::with_capacity(targets.len());
    for target in targets {
        if dry_run {
            let preview = preview_cleanup(target).map_err(|e| (2, e))?;
            if preview.changed {
                results.push(CleanFpsTargetJson {
                    kind: pacing_kind_slug(preview.target.kind),
                    file: preview.target.path,
                    backup_file: None,
                    original_backup_file: None,
                    removed_entries: preview.removed_entries,
                    preview_content: Some(preview.updated_content),
                });
            }
        } else {
            let outcome = apply_cleanup(target).map_err(|e| (2, e))?;
            results.push(CleanFpsTargetJson {
                kind: pacing_kind_slug(target.kind),
                file: outcome.written_file,
                backup_file: Some(outcome.backup_file),
                original_backup_file: outcome.original_backup_file,
                removed_entries: outcome.removed_entries,
                preview_content: None,
            });
        }
    }
    Ok(CleanFpsConflictOutput {
        game_key: game_key.to_owned(),
        dry_run,
        targets_found: results.len(),
        results,
    })
}

fn exec_clean_fps_conflict(args: &ArgMatches) -> Result<i32, (i32, String)> {
    let game_key = args
        .get_one::<String>("game")
        .ok_or_else(|| (2, "Missing GAME_KEY.".to_owned()))?;
    let dry_run = args.get_flag("dry-run");
    let json = args.get_flag("json");

    let (games, _) = collection::discover().map_err(|e| (2, e.to_owned()))?;
    let game = games
        .into_iter()
        .find(|g| g.key == *game_key)
        .ok_or_else(|| {
            (
                2,
                format!(
                    "No discovered game matching key '{game_key}'. Run `gsadvisor discover` first."
                ),
            )
        })?;

    let targets = discover_cleanup_targets_for_game(&game);
    let out = run_clean_fps_conflict(game_key, &targets, dry_run)?;
    if json {
        emit_owned(&to_json(&out)?)?;
    } else if out.results.is_empty() {
        emit_owned(&format!(
            "No cleanup-eligible fps_limit conflicts found in MangoHud.conf or bgmod.conf for {game_key}.\n"
        ))?;
    } else {
        let mut msg = String::new();
        for item in &out.results {
            let _ = writeln!(
                msg,
                "{} ({}): removed {}",
                item.file.display(),
                item.kind,
                item.removed_entries.join(", ")
            );
            if let Some(bak) = &item.backup_file {
                let _ = writeln!(msg, "  Backup: {}", bak.display());
            }
            if let Some(orig) = &item.original_backup_file {
                let _ = writeln!(msg, "  Original backup: {}", orig.display());
            }
        }
        if dry_run {
            let _ = writeln!(msg, "(dry-run: no configuration files modified)");
        }
        emit_owned(&msg)?;
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gsa_launch::launch_profile::ApplyOperation;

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
    fn profile_set_parses_gamescope_and_splash_and_enabled_flags() {
        let matches = command()
            .try_get_matches_from([
                "profile",
                "set",
                "demo-game",
                "--enabled",
                "false",
                "--launch-splash",
                "true",
                "--gamescope-enable",
                "on",
                "--gamescope-width",
                "2560",
                "--gamescope-height",
                "1440",
                "--gamescope-window-mode",
                "borderless",
                "--gamescope-filter",
                "fsr",
                "--gamescope-sharpness",
                "5",
                "--gamescope-hdr",
                "true",
                "--gamescope-prefer-vk-device",
                "1002:744c",
            ])
            .unwrap();
        let (_, sub) = matches.subcommand().unwrap();
        let (ops, splash) = parse_set_operations_with_existing(sub, None).unwrap();
        assert_eq!(splash, Some(true));
        assert!(ops.contains(&ApplyOperation::SetProfileEnabled { enabled: false }));
        let gs = ops
            .iter()
            .find_map(|op| match op {
                ApplyOperation::SetGamescope(cfg) => Some(cfg),
                _ => None,
            })
            .expect("expected SetGamescope operation");
        assert_eq!(gs.enabled, Some(true));
        assert_eq!(gs.output_width, Some(2560));
        assert_eq!(gs.output_height, Some(1440));
        assert_eq!(gs.window_mode, Some(GamescopeWindowMode::Borderless));
        assert_eq!(gs.upscaler_filter, Some(GamescopeFilter::Fsr));
        assert_eq!(gs.sharpness, Some(5));
        assert_eq!(gs.hdr_enabled, Some(true));
        assert_eq!(gs.prefer_vk_device.as_deref(), Some("1002:744c"));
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

        // Clearing an env var together with --launch-splash must delete the emptied game file.
        let mut splash_plan = build_apply_plan(
            &store,
            "splash-game",
            &[],
            &[ApplyOperation::SetEnv {
                key: "PROTON_USE_NTSYNC".into(),
                value: "1".into(),
            }],
        )
        .unwrap();
        apply_launch_splash_to_plan(&store, false, Some("splash-game"), &mut splash_plan, true)
            .unwrap();
        apply_plan_with_lookup(&store, &splash_plan, None).unwrap();
        assert!(store.game_path("splash-game").unwrap().exists());

        let mut combined_clear = build_apply_plan(
            &store,
            "splash-game",
            &[],
            &[ApplyOperation::ClearEnv {
                key: "PROTON_USE_NTSYNC".into(),
            }],
        )
        .unwrap();
        apply_launch_splash_to_plan(
            &store,
            false,
            Some("splash-game"),
            &mut combined_clear,
            false,
        )
        .unwrap();
        assert!(
            combined_clear.game_delete,
            "clearing last env var alongside --launch-splash must mark game_delete=true"
        );
        assert!(combined_clear.game_profile.is_none());
        apply_plan_with_lookup(&store, &combined_clear, None).unwrap();
        assert!(!store.game_path("splash-game").unwrap().exists());
    }

    #[test]
    fn profile_show_includes_custom_env_in_json_and_human_output() {
        let mut global = GsaLaunchProfile::new_empty();
        global.set_custom_env("MY_CUSTOM_FLAG", "alpha").unwrap();
        let mut game = GsaLaunchProfile::new_empty();
        game.set_custom_env("GAME_CUSTOM_FLAG", "beta").unwrap();

        let eff = resolve(Some(&global), Some(&game));
        let json_out = serde_json::to_value(EffectiveProfileJson::from_effective(&eff)).unwrap();
        assert_eq!(json_out["custom_env"]["MY_CUSTOM_FLAG"]["value"], "alpha");
        assert_eq!(json_out["custom_env"]["MY_CUSTOM_FLAG"]["scope"], "global");
        assert_eq!(json_out["custom_env"]["GAME_CUSTOM_FLAG"]["value"], "beta");
        assert_eq!(
            json_out["custom_env"]["GAME_CUSTOM_FLAG"]["scope"],
            "per-game"
        );

        let text = render_show_text(
            Some("demo-game"),
            Path::new("/tmp/demo-game.json"),
            Some(&game),
            Some(&eff),
            "gsa-run",
        );
        assert!(text.contains("Custom environment:\n  GAME_CUSTOM_FLAG=beta\n"));
        assert!(!text.contains("(no effective overrides)"));
        assert!(text.contains("  MY_CUSTOM_FLAG=alpha [Global custom]\n"));
        assert!(text.contains("  GAME_CUSTOM_FLAG=beta [This game custom]\n"));
    }

    #[test]
    fn profile_set_accepts_upscaler_version_pins_and_gamescope_prefer_output_and_sharpness() {
        let matches = command()
            .try_get_matches_from([
                "profile",
                "set",
                "demo-game",
                "--env",
                "PROTON_DLSS_UPGRADE=310.2.1",
                "--env",
                "PROTON_FSR4_UPGRADE=4.0.2",
                "--env",
                "PROTON_XESS_UPGRADE=latest",
                "--env",
                "PROTON_FSR4_RDNA3_UPGRADE=1",
                "--prefer-output",
                "DP-1,HDMI-A-1",
                "--sharpness",
                "6",
            ])
            .unwrap();
        let (_, sub) = matches.subcommand().unwrap();
        let (ops, _) = parse_set_operations_with_existing(sub, None).unwrap();
        assert!(ops.contains(&ApplyOperation::SetEnv {
            key: "PROTON_DLSS_UPGRADE".into(),
            value: "310.2.1".into(),
        }));
        assert!(ops.contains(&ApplyOperation::SetEnv {
            key: "PROTON_FSR4_UPGRADE".into(),
            value: "4.0.2".into(),
        }));
        assert!(ops.contains(&ApplyOperation::SetEnv {
            key: "PROTON_XESS_UPGRADE".into(),
            value: "latest".into(),
        }));
        assert!(ops.contains(&ApplyOperation::SetEnv {
            key: "PROTON_FSR4_RDNA3_UPGRADE".into(),
            value: "1".into(),
        }));
        let gs = ops
            .iter()
            .find_map(|op| match op {
                ApplyOperation::SetGamescope(cfg) => Some(cfg),
                _ => None,
            })
            .expect("SetGamescope");
        assert_eq!(gs.prefer_output.as_deref(), Some("DP-1,HDMI-A-1"));
        assert_eq!(gs.sharpness, Some(6));

        let short_matches = command()
            .try_get_matches_from(["profile", "set", "demo-game", "-O", "DP-2"])
            .unwrap();
        let (_, ssub) = short_matches.subcommand().unwrap();
        let (sops, _) = parse_set_operations_with_existing(ssub, None).unwrap();
        let sgs = sops
            .iter()
            .find_map(|op| match op {
                ApplyOperation::SetGamescope(cfg) => Some(cfg),
                _ => None,
            })
            .expect("SetGamescope -O");
        assert_eq!(sgs.prefer_output.as_deref(), Some("DP-2"));

        let bad_out = command()
            .try_get_matches_from(["profile", "set", "demo-game", "-O", "DP-1;rm -rf"])
            .unwrap();
        let (_, bsub) = bad_out.subcommand().unwrap();
        assert!(parse_set_operations_with_existing(bsub, None).is_err());

        let bad_pin = command()
            .try_get_matches_from([
                "profile",
                "set",
                "demo-game",
                "--env",
                "PROTON_DLSS_UPGRADE=bad;pin",
            ])
            .unwrap();
        let (_, psub) = bad_pin.subcommand().unwrap();
        assert!(parse_set_operations_with_existing(psub, None).is_err());
    }

    #[test]
    fn clean_fps_conflict_dry_run_and_apply_preserve_comments_and_create_backups() {
        let tmp = tempfile::tempdir().unwrap();
        let mango_path = tmp.path().join("MangoHud.conf");
        let bgmod_path = tmp.path().join("bgmod.conf");
        let mango_orig = "# Personal header\ngpu_stats\nfps_limit=60\nvsync=1\n";
        let bgmod_orig = "[Config]\nGOVERLAY_MANGOHUD=1\n[Env]\nMANGOHUD_CONFIG=fps_only,fps_limit=120,cpu_temp\nMANGOHUD_FPS_LIMIT=90\nPROTON_USE_NTSYNC=1\n";
        std::fs::write(&mango_path, mango_orig).unwrap();
        std::fs::write(&bgmod_path, bgmod_orig).unwrap();

        let targets = vec![
            PacingCleanupTarget {
                kind: PacingConfigKind::MangoHudConf,
                path: mango_path.clone(),
            },
            PacingCleanupTarget {
                kind: PacingConfigKind::GoverlayBgmodConf,
                path: bgmod_path.clone(),
            },
        ];

        let dry = run_clean_fps_conflict("demo-game", &targets, true).unwrap();
        assert!(dry.dry_run);
        assert_eq!(dry.targets_found, 2);
        assert_eq!(std::fs::read_to_string(&mango_path).unwrap(), mango_orig);
        assert_eq!(std::fs::read_to_string(&bgmod_path).unwrap(), bgmod_orig);
        assert!(dry.results[0].backup_file.is_none());
        assert!(dry.results[0].preview_content.is_some());

        let applied = run_clean_fps_conflict("demo-game", &targets, false).unwrap();
        assert!(!applied.dry_run);
        assert_eq!(applied.targets_found, 2);
        let mango_after = std::fs::read_to_string(&mango_path).unwrap();
        assert!(mango_after.contains("# Personal header\n"));
        assert!(mango_after.contains("# Removed by GameSetupAdvisor: fps_limit=60\n"));
        assert!(mango_after.contains("gpu_stats\n"));
        assert!(mango_after.contains("vsync=1\n"));
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("MangoHud.conf.gsa-orig.bak")).unwrap(),
            mango_orig
        );
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("MangoHud.conf.bak")).unwrap(),
            mango_orig
        );

        let bgmod_after = std::fs::read_to_string(&bgmod_path).unwrap();
        assert!(bgmod_after.contains("MANGOHUD_CONFIG=fps_only,cpu_temp\n"));
        assert!(bgmod_after.contains("# Removed by GameSetupAdvisor: MANGOHUD_FPS_LIMIT=90\n"));
        assert!(bgmod_after.contains("PROTON_USE_NTSYNC=1\n"));
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("bgmod.conf.gsa-orig.bak")).unwrap(),
            bgmod_orig
        );
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("bgmod.conf.bak")).unwrap(),
            bgmod_orig
        );
    }
}
