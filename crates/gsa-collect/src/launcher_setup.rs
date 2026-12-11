//! Opt-in, atomic, reversible `gsa-run` wrapper enablement for Lutris, Heroic, Faugus,
//! and offline Steam (`userdata/<uid>/config/localconfig.vdf`).
//!
//! Steam edits verify via `/proc` that neither `steam` nor `steamwebhelper` is running
//! before locking and patching `localconfig.vdf` (preserving an immutable `.gsa-orig.bak`).
//!
//! All writes are pinned with `O_NOFOLLOW`, directory-locked with `flock`, backed up to
//! `<file>.bak`, validated before publish, and strictly user-initiated.
use crate::collection::{adapters, formats};
use gsa_core::launch;
use gsa_launch::launch_profile::{
    display_compact_path, ensure_persistent_gsa_run, resolve_gsa_run_command,
};
pub use gsa_launch::launch_profile::{flatpak_run_bridge_command, flatpak_run_bridge_command_for};
use gsa_storage::{atomic, open_user_dir_pinned, physical_syntax};
use rustix::{
    fd::OwnedFd,
    fs::{
        AtFlags, Dir, FileType, FlockOperation, Mode, OFlags, fchmod, flock, fstat, open, openat,
        readlinkat, renameat, statat,
    },
    io::Errno,
};
use serde_json::{Map, Value, json};
use std::{
    collections::BTreeMap,
    fs::File,
    io::Read,
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
};

const MAX_LAUNCHER_CONFIG_BYTES: u64 = 4 * 1024 * 1024;
const MAX_STEAM_LOCALCONFIG_BYTES: u64 = 32 * 1024 * 1024;
const MAX_PROC_BYTES: u64 = 65536;
const MAX_PROC_SCAN_PIDS: usize = 16384;
const BACKUP_RING_SLOTS: usize = 3;
const PF_KTHREAD: u64 = 0x0020_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LauncherWriteScope {
    PerGame,
    Global,
}

/// Private local file target for enabling `gsa-run` in Lutris, Heroic, Faugus, or Steam.
/// Never serialized into reports, snapshots, or public DTOs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LauncherTarget {
    Lutris {
        game_yaml: PathBuf,
        system_yaml: PathBuf,
    },
    Heroic {
        local_id: String,
        game_json: PathBuf,
        global_json: PathBuf,
    },
    Faugus {
        local_id: String,
        games_json: PathBuf,
    },
    Steam {
        app_id: String,
        localconfig_vdf: PathBuf,
    },
}

impl LauncherTarget {
    pub const fn launcher_name(&self) -> &'static str {
        match self {
            Self::Lutris { .. } => "Lutris",
            Self::Heroic { .. } => "Heroic",
            Self::Faugus { .. } => "Faugus",
            Self::Steam { .. } => "Steam",
        }
    }

    pub const fn supports_global(&self) -> bool {
        matches!(self, Self::Lutris { .. } | Self::Heroic { .. })
    }

    pub fn target_path(&self, scope: LauncherWriteScope) -> &Path {
        match (self, scope) {
            (Self::Lutris { game_yaml, .. }, LauncherWriteScope::PerGame) => game_yaml,
            (Self::Lutris { system_yaml, .. }, LauncherWriteScope::Global) => system_yaml,
            (Self::Heroic { game_json, .. }, LauncherWriteScope::PerGame) => game_json,
            (Self::Heroic { global_json, .. }, LauncherWriteScope::Global) => global_json,
            (Self::Faugus { games_json, .. }, _) => games_json,
            (
                Self::Steam {
                    localconfig_vdf, ..
                },
                _,
            ) => localconfig_vdf,
        }
    }

    const fn max_config_bytes(&self) -> u64 {
        match self {
            Self::Steam { .. } => MAX_STEAM_LOCALCONFIG_BYTES,
            Self::Lutris { .. } | Self::Heroic { .. } | Self::Faugus { .. } => {
                MAX_LAUNCHER_CONFIG_BYTES
            }
        }
    }
}

/// Recommended Steam Launch Options string routed through the Flatpak host-to-sandbox bridge.
pub fn steam_flatpak_launch_options_bridge() -> String {
    format!("{} %command%", flatpak_run_bridge_command())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LauncherSetupOutcome {
    pub written_file: PathBuf,
    pub backup_file: Option<PathBuf>,
    pub already_enabled: bool,
    pub summary: String,
}

/// Human-readable preview block describing the launcher edit before confirmation.
pub fn preview_enable_gsa_run(target: &LauncherTarget, scope: LauncherWriteScope) -> String {
    let gsa_cmd = resolve_gsa_run_command();
    let path = display_compact_path(target.target_path(scope));
    match (target, scope) {
        (LauncherTarget::Lutris { .. }, LauncherWriteScope::PerGame) => {
            format!(
                "Launcher setup (Lutris per-game): {path}\n  + add `{gsa_cmd}` to system.prefix_command"
            )
        }
        (LauncherTarget::Lutris { .. }, LauncherWriteScope::Global) => {
            format!(
                "Launcher setup (Lutris global · all games): {path}\n  + add `{gsa_cmd}` to system.prefix_command"
            )
        }
        (LauncherTarget::Heroic { .. }, LauncherWriteScope::PerGame) => {
            format!(
                "Launcher setup (Heroic per-game): {path}\n  + append `{gsa_cmd}` to wrapperOptions"
            )
        }
        (LauncherTarget::Heroic { .. }, LauncherWriteScope::Global) => {
            format!(
                "Launcher setup (Heroic global · all games): {path}\n  + append `{gsa_cmd}` to defaultSettings.wrapperOptions"
            )
        }
        (LauncherTarget::Faugus { .. }, _) => {
            format!(
                "Launcher setup (Faugus per-game): {path}\n  + insert `{gsa_cmd}` into launch_arguments"
            )
        }
        (LauncherTarget::Steam { app_id, .. }, _) => {
            format!(
                "Launcher setup (Steam offline · app {app_id}): {path}\n  + add `{gsa_cmd} %command%` to LaunchOptions (Steam must remain closed)"
            )
        }
    }
}

/// Enable `gsa-run` in the target launcher config atomically with a `.bak` backup.
pub fn enable_gsa_run(
    target: &LauncherTarget,
    scope: LauncherWriteScope,
) -> Result<LauncherSetupOutcome, String> {
    let _ = ensure_persistent_gsa_run()?;
    let gsa_cmd = resolve_gsa_run_command();
    enable_gsa_run_with_command(target, scope, &gsa_cmd)
}

/// Human-readable preview block describing the `gsa-run` removal before confirmation.
pub fn preview_disable_gsa_run(target: &LauncherTarget, scope: LauncherWriteScope) -> String {
    let path = display_compact_path(target.target_path(scope));
    match (target, scope) {
        (LauncherTarget::Lutris { .. }, LauncherWriteScope::PerGame) => {
            format!(
                "Launcher rollback (Lutris per-game): {path}\n  - remove `gsa-run` from system.prefix_command"
            )
        }
        (LauncherTarget::Lutris { .. }, LauncherWriteScope::Global) => {
            format!(
                "Launcher rollback (Lutris global · all games): {path}\n  - remove `gsa-run` from system.prefix_command"
            )
        }
        (LauncherTarget::Heroic { .. }, LauncherWriteScope::PerGame) => {
            format!(
                "Launcher rollback (Heroic per-game): {path}\n  - remove `gsa-run` from wrapperOptions"
            )
        }
        (LauncherTarget::Heroic { .. }, LauncherWriteScope::Global) => {
            format!(
                "Launcher rollback (Heroic global · all games): {path}\n  - remove `gsa-run` from defaultSettings.wrapperOptions"
            )
        }
        (LauncherTarget::Faugus { .. }, _) => {
            format!(
                "Launcher rollback (Faugus per-game): {path}\n  - remove `gsa-run` from launch_arguments"
            )
        }
        (LauncherTarget::Steam { app_id, .. }, _) => {
            format!(
                "Launcher rollback (Steam offline · app {app_id}): {path}\n  - remove `gsa-run` from LaunchOptions (Steam must remain closed)"
            )
        }
    }
}

/// Remove `gsa-run` from the target launcher config atomically with `.gsa-orig.bak` + `.bak` backups.
///
/// Idempotent: if `gsa-run` is not present (or the config file does not exist),
/// returns `Ok` with `backup_file: None` and `already_enabled: false` without rewriting files.
pub fn disable_gsa_run(
    target: &LauncherTarget,
    scope: LauncherWriteScope,
) -> Result<LauncherSetupOutcome, String> {
    ensure_launcher_not_running(target)?;
    match target {
        LauncherTarget::Lutris {
            game_yaml,
            system_yaml,
        } => {
            let path = match scope {
                LauncherWriteScope::PerGame => game_yaml,
                LauncherWriteScope::Global => system_yaml,
            };
            disable_lutris(path, scope)
        }
        LauncherTarget::Heroic {
            local_id,
            game_json,
            global_json,
        } => match scope {
            LauncherWriteScope::PerGame => disable_heroic_game(game_json, local_id),
            LauncherWriteScope::Global => disable_heroic_global(global_json),
        },
        LauncherTarget::Faugus {
            local_id,
            games_json,
        } => disable_faugus(games_json, local_id),
        LauncherTarget::Steam {
            app_id,
            localconfig_vdf,
        } => disable_steam(localconfig_vdf, app_id),
    }
}

fn check_backup_path(
    target: &LauncherTarget,
    scope: LauncherWriteScope,
    suffix: &str,
) -> Option<PathBuf> {
    let path = target.target_path(scope);
    if !physical_syntax(path) {
        return None;
    }
    let dir = path.parent()?;
    let name = path.file_name()?.to_str()?;
    let bak_name = format!("{name}{suffix}");
    let dir_fd = open_dir_pinned(dir, false).ok()?;
    let st = statat(&dir_fd, &bak_name, AtFlags::SYMLINK_NOFOLLOW).ok()?;
    if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile
        || st.st_size < 0
        || st.st_size as u64 > target.max_config_bytes()
    {
        return None;
    }
    Some(dir.join(bak_name))
}

/// Return the `.bak` backup path for `target` and `scope` if it exists as a regular non-symlink file.
pub fn has_launcher_backup(target: &LauncherTarget, scope: LauncherWriteScope) -> Option<PathBuf> {
    check_backup_path(target, scope, ".bak")
}

/// Return the immutable `.gsa-orig.bak` backup path for `target` and `scope` if it exists as a regular non-symlink file.
pub fn has_original_launcher_backup(
    target: &LauncherTarget,
    scope: LauncherWriteScope,
) -> Option<PathBuf> {
    check_backup_path(target, scope, ".gsa-orig.bak")
}

fn restore_launcher_backup_with_suffix(
    target: &LauncherTarget,
    scope: LauncherWriteScope,
    suffix: &str,
) -> Result<PathBuf, String> {
    ensure_launcher_not_running(target)?;
    let path = target.target_path(scope);
    if !physical_syntax(path) {
        return Err("Invalid launcher config file path.".into());
    }
    let dir = path.parent().ok_or("Launcher config path has no parent.")?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Invalid launcher config filename.")?;
    let bak_name = format!("{name}{suffix}");

    let dir_fd = open_dir_pinned(dir, false).map_err(|err| match err {
        OpenDirErr::Missing => format!("Launcher config directory not found for {name}."),
        OpenDirErr::Error(msg) => msg,
    })?;
    flock(&dir_fd, FlockOperation::LockExclusive)
        .map_err(|e| format!("Could not lock launcher config directory: {e}"))?;

    let bak_fd = match openat(
        &dir_fd,
        &bak_name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::NOENT) => return Err(format!("Backup file not found: {bak_name}")),
        Err(Errno::LOOP) => return Err("Refusing to restore symlinked backup file.".into()),
        Err(err) => return Err(format!("Could not open backup file: {err}")),
    };
    let st = fstat(&bak_fd).map_err(|e| format!("Could not stat backup file: {e}"))?;
    if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
        return Err("Refusing to restore non-regular backup file.".into());
    }
    let max_bytes = target.max_config_bytes();
    let mut bak_bytes = Vec::new();
    File::from(bak_fd)
        .take(max_bytes + 1)
        .read_to_end(&mut bak_bytes)
        .map_err(|e| format!("Could not read backup file: {e}"))?;
    if bak_bytes.len() as u64 > max_bytes {
        return Err("Backup file exceeds safety size limit.".into());
    }

    match target {
        LauncherTarget::Lutris { .. } => {
            std::str::from_utf8(&bak_bytes)
                .map_err(|_| "Refusing to restore Lutris backup: file is not valid UTF-8.")?;
            formats::yaml(&bak_bytes)
                .map_err(|_| "Refusing to restore Lutris backup: invalid YAML.")?;
        }
        LauncherTarget::Heroic { .. } => {
            let parsed: Value = serde_json::from_slice(&bak_bytes)
                .map_err(|e| format!("Refusing to restore Heroic backup: invalid JSON: {e}"))?;
            if !parsed.is_object() {
                return Err(
                    "Refusing to restore Heroic backup: root must be a JSON object.".into(),
                );
            }
        }
        LauncherTarget::Faugus { .. } => {
            let parsed: Value = serde_json::from_slice(&bak_bytes)
                .map_err(|e| format!("Refusing to restore Faugus backup: invalid JSON: {e}"))?;
            if !parsed.is_array() {
                return Err("Refusing to restore Faugus backup: root must be a JSON array.".into());
            }
        }
        LauncherTarget::Steam { .. } => {
            std::str::from_utf8(&bak_bytes)
                .map_err(|_| "Refusing to restore Steam backup: file is not valid UTF-8.")?;
            formats::vdf(&bak_bytes)
                .map_err(|_| "Refusing to restore Steam backup: invalid VDF.")?;
            let parsed = adapters::parse_localconfig_launch_options(&bak_bytes)
                .map_err(|_| "Refusing to restore Steam backup: could not parse VDF apps.")?;
            if parsed.is_none() {
                return Err(
                    "Refusing to restore Steam backup: apps section is not a VDF object.".into(),
                );
            }
        }
    }

    let existing_mode = match statat(&dir_fd, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(target_st) if FileType::from_raw_mode(target_st.st_mode) != FileType::RegularFile => {
            return Err("Refusing to overwrite symlink or non-regular launcher config.".into());
        }
        Ok(target_st) => Some(target_st.st_mode & 0o777),
        Err(Errno::NOENT) => Some(st.st_mode & 0o777),
        Err(err) => return Err(format!("Could not inspect launcher config: {err}")),
    };

    atomic::publish(&dir_fd, name, &bak_bytes, true).map_err(str::to_owned)?;
    if let Some(mode) = existing_mode {
        preserve_file_mode(&dir_fd, name, mode);
    }
    Ok(path.to_owned())
}

/// Validate `<config>.bak` as a regular non-symlink YAML/JSON file and atomically restore it under `flock`.
pub fn restore_launcher_backup(
    target: &LauncherTarget,
    scope: LauncherWriteScope,
) -> Result<PathBuf, String> {
    restore_launcher_backup_with_suffix(target, scope, ".bak")
}

/// Validate `<config>.gsa-orig.bak` as a regular non-symlink YAML/JSON file and atomically restore it under `flock`.
pub fn restore_original_launcher_backup(
    target: &LauncherTarget,
    scope: LauncherWriteScope,
) -> Result<PathBuf, String> {
    restore_launcher_backup_with_suffix(target, scope, ".gsa-orig.bak")
}

pub(crate) fn enable_gsa_run_with_command(
    target: &LauncherTarget,
    scope: LauncherWriteScope,
    gsa_cmd: &str,
) -> Result<LauncherSetupOutcome, String> {
    ensure_launcher_not_running(target)?;
    match target {
        LauncherTarget::Lutris {
            game_yaml,
            system_yaml,
        } => {
            let path = match scope {
                LauncherWriteScope::PerGame => game_yaml,
                LauncherWriteScope::Global => system_yaml,
            };
            enable_lutris(path, gsa_cmd, scope)
        }
        LauncherTarget::Heroic {
            local_id,
            game_json,
            global_json,
        } => match scope {
            LauncherWriteScope::PerGame => {
                enable_heroic_game(game_json, global_json, local_id, gsa_cmd)
            }
            LauncherWriteScope::Global => enable_heroic_global(global_json, gsa_cmd),
        },
        LauncherTarget::Faugus {
            local_id,
            games_json,
        } => enable_faugus(games_json, local_id, gsa_cmd),
        LauncherTarget::Steam {
            app_id,
            localconfig_vdf,
        } => enable_steam(localconfig_vdf, app_id, gsa_cmd),
    }
}

fn is_gsa_run_token(token: &str) -> bool {
    token == "gsa-run"
        || (token.starts_with('/')
            && Path::new(token).file_name().and_then(|n| n.to_str()) == Some("gsa-run"))
}

fn has_gsa_run_in_command(text: &str) -> bool {
    launch::tokens_detail(text)
        .map(|tokens| tokens.iter().any(|t| is_gsa_run_token(&t.text)))
        .unwrap_or_else(|| text.split_whitespace().any(is_gsa_run_token))
}

fn split_shell_token_spans(text: &str) -> Option<Vec<(&str, String)>> {
    let mut out = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some(&(start, ch)) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
            continue;
        }
        let mut unescaped = String::new();
        let mut quote: Option<char> = None;
        let mut end = text.len();
        while let Some(&(idx, c)) = chars.peek() {
            if c.is_control() && c != '\t' {
                return None;
            }
            match (quote, c) {
                (None, ch) if ch.is_whitespace() => {
                    end = idx;
                    break;
                }
                (None, '\'' | '"') => {
                    quote = Some(c);
                    chars.next();
                }
                (Some('\''), '\'') | (Some('"'), '"') => {
                    quote = None;
                    chars.next();
                }
                (Some('\''), _) => {
                    unescaped.push(c);
                    chars.next();
                }
                (_, '\\') => {
                    chars.next();
                    let (_, next) = chars.next()?;
                    if next.is_control() {
                        return None;
                    }
                    unescaped.push(next);
                }
                (_, _) => {
                    unescaped.push(c);
                    chars.next();
                }
            }
        }
        if quote.is_some() {
            return None;
        }
        out.push((&text[start..end], unescaped));
    }
    Some(out)
}

fn remove_gsa_from_spans(spans: &[(&str, String)]) -> Option<String> {
    let mut removed = false;
    let mut kept = Vec::with_capacity(spans.len());
    let mut i = 0usize;
    while i < spans.len() {
        let (raw, ref word) = spans[i];
        if is_gsa_run_token(word) {
            removed = true;
            i += 1;
            while i < spans.len() {
                let opt = spans[i].1.as_str();
                if matches!(
                    opt,
                    "--dry-run"
                        | "--strict"
                        | "--global-only"
                        | "-h"
                        | "--help"
                        | "-V"
                        | "--version"
                ) || opt.starts_with("--game=")
                {
                    i += 1;
                } else if opt == "--game" {
                    i += 1;
                    if i < spans.len() {
                        i += 1;
                    }
                } else if opt == "--" {
                    i += 1;
                    break;
                } else {
                    break;
                }
            }
        } else {
            kept.push(raw);
            i += 1;
        }
    }
    removed.then(|| kept.join(" "))
}

fn remove_gsa_from_command(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(spans) = split_shell_token_spans(trimmed) {
        return remove_gsa_from_spans(&spans);
    }
    let fallback: Vec<(&str, String)> = trimmed
        .split_whitespace()
        .map(|tok| (tok, tok.to_owned()))
        .collect();
    remove_gsa_from_spans(&fallback)
}

fn enable_lutris(
    path: &Path,
    gsa_cmd: &str,
    scope: LauncherWriteScope,
) -> Result<LauncherSetupOutcome, String> {
    let create_missing = scope == LauncherWriteScope::Global;
    update_file_pinned(path, create_missing, |existing| {
        let original = match existing {
            Some(bytes) => std::str::from_utf8(bytes)
                .map_err(|_| "Lutris YAML file is not valid UTF-8.".to_owned())?
                .to_owned(),
            None => String::new(),
        };
        let (updated, changed) = patch_lutris_prefix_command(&original, gsa_cmd)?;
        if !changed {
            return Ok(None);
        }
        // Validate edited YAML with GSA's own parser before publishing.
        formats::yaml(updated.as_bytes()).map_err(|_| {
            "Refusing to write Lutris YAML: edited output failed YAML validation.".to_owned()
        })?;
        Ok(Some(updated.into_bytes()))
    })
    .map(|(already_enabled, backup_file)| LauncherSetupOutcome {
        written_file: path.to_owned(),
        backup_file,
        already_enabled,
        summary: if already_enabled {
            "gsa-run is already enabled in Lutris.".into()
        } else if scope == LauncherWriteScope::Global {
            "Enabled gsa-run globally for all Lutris games.".into()
        } else {
            "Enabled gsa-run for this Lutris game.".into()
        },
    })
}

fn unquote_yaml_scalar(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('\'') && trimmed.ends_with('\'') {
        trimmed[1..trimmed.len() - 1].replace("''", "'")
    } else if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        trimmed[1..trimmed.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\\\", "\\")
    } else {
        trimmed.to_owned()
    }
}

fn quote_yaml_scalar(value: &str) -> String {
    if value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '-' | '_'))
        && !value.is_empty()
    {
        value.to_owned()
    } else {
        format!("'{}'", value.replace('\'', "''"))
    }
}

fn split_yaml_inline_comment(raw: &str) -> (&str, &str) {
    let bytes = raw.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if in_single {
            if b == b'\'' {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                    i += 2;
                    continue;
                }
                in_single = false;
            }
            i += 1;
            continue;
        }
        if in_double {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_double = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'\'' => in_single = true,
            b'"' => in_double = true,
            b'#' if i == 0 || matches!(bytes[i - 1], b' ' | b'\t') => {
                let mut ws_start = i;
                while ws_start > 0 && matches!(bytes[ws_start - 1], b' ' | b'\t') {
                    ws_start -= 1;
                }
                return (raw[..ws_start].trim_end(), &raw[ws_start..]);
            }
            _ => {}
        }
        i += 1;
    }
    (raw.trim(), "")
}

fn split_yaml_mapping_line(trimmed: &str) -> Option<(&str, &str)> {
    if trimmed.starts_with('-') {
        return None;
    }
    let bytes = trimmed.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if in_single {
            if b == b'\'' {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                    i += 2;
                    continue;
                }
                in_single = false;
            }
            i += 1;
            continue;
        }
        if in_double {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_double = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'\'' => in_single = true,
            b'"' => in_double = true,
            b':' if i + 1 == bytes.len() || matches!(bytes[i + 1], b' ' | b'\t') => {
                let key = trimmed[..i].trim();
                let rest = trimmed[i + 1..].trim_start();
                return Some((key, rest));
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn unquote_yaml_key(raw_key: &str) -> &str {
    let trimmed = raw_key.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('\'') && trimmed.ends_with('\''))
            || (trimmed.starts_with('"') && trimmed.ends_with('"')))
    {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    }
}

fn starts_block_scalar(val: &str) -> bool {
    let mut chars = val.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !matches!(first, '|' | '>') {
        return false;
    }
    chars.all(|c| matches!(c, '-' | '+' | '1'..='9'))
}

fn flow_braces_delta(s: &str) -> i32 {
    let bytes = s.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut delta = 0i32;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if in_single {
            if b == b'\'' {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                    i += 2;
                    continue;
                }
                in_single = false;
            }
            i += 1;
            continue;
        }
        if in_double {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_double = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'\'' => in_single = true,
            b'"' => in_double = true,
            b'{' => delta += 1,
            b'}' => delta -= 1,
            b'#' if i == 0 || matches!(bytes[i - 1], b' ' | b'\t') => break,
            _ => {}
        }
        i += 1;
    }
    delta
}

fn split_flow_entries(inner: &str) -> Result<Vec<String>, String> {
    let mut entries = Vec::new();
    let bytes = inner.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut brace_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if in_single {
            if b == b'\'' {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                    i += 2;
                    continue;
                }
                in_single = false;
            }
            i += 1;
            continue;
        }
        if in_double {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_double = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'\'' => in_single = true,
            b'"' => in_double = true,
            b'{' => brace_depth += 1,
            b'}' => {
                brace_depth = brace_depth
                    .checked_sub(1)
                    .ok_or("Invalid YAML flow mapping in Lutris config.")?;
            }
            b'[' => bracket_depth += 1,
            b']' => {
                bracket_depth = bracket_depth
                    .checked_sub(1)
                    .ok_or("Invalid YAML flow sequence in Lutris config.")?;
            }
            b',' if brace_depth == 0 && bracket_depth == 0 => {
                let piece = inner[start..i].trim();
                if !piece.is_empty() {
                    entries.push(piece.to_owned());
                }
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if in_single || in_double || brace_depth != 0 || bracket_depth != 0 {
        return Err("Unbalanced YAML flow mapping in Lutris config.".into());
    }
    let tail = inner[start..].trim();
    if !tail.is_empty() {
        entries.push(tail.to_owned());
    }
    Ok(entries)
}

fn expand_flow_mapping_lines(
    entries: &[(String, String)],
    indent: usize,
    out: &mut Vec<String>,
) -> Result<(), String> {
    let pad = " ".repeat(indent);
    for (key, val) in entries {
        let trimmed = val.trim();
        if trimmed == "{}" {
            out.push(format!("{pad}{key}: {{}}"));
        } else if trimmed.starts_with('{') && trimmed.ends_with('}') {
            let inner = &trimmed[1..trimmed.len() - 1];
            let sub_raw = split_flow_entries(inner)?;
            if sub_raw.is_empty() {
                out.push(format!("{pad}{key}: {{}}"));
            } else {
                out.push(format!("{pad}{key}:"));
                let mut sub_pairs = Vec::with_capacity(sub_raw.len());
                for item in sub_raw {
                    let (sk, sv) = split_yaml_mapping_line(&item)
                        .ok_or("Invalid entry inside Lutris YAML flow mapping.")?;
                    sub_pairs.push((sk.to_owned(), sv.to_owned()));
                }
                expand_flow_mapping_lines(&sub_pairs, indent + 2, out)?;
            }
        } else if trimmed.is_empty() {
            out.push(format!("{pad}{key}: null"));
        } else {
            out.push(format!("{pad}{key}: {trimmed}"));
        }
    }
    Ok(())
}

fn collect_flow_mapping_span(
    lines: &[String],
    start_idx: usize,
) -> Result<(usize, String, String), String> {
    let first_trimmed = lines[start_idx].trim();
    let (_, after_colon) =
        split_yaml_mapping_line(first_trimmed).ok_or("Invalid Lutris system flow mapping.")?;
    let mut combined = String::new();
    let mut depth = 0i32;
    let mut end_idx = start_idx;
    let mut trailing_comment = String::new();

    for (offset, line) in lines[start_idx..].iter().enumerate() {
        let piece = if offset == 0 {
            after_colon
        } else {
            line.trim()
        };
        let (val_part, comment_part) = split_yaml_inline_comment(piece);
        if !combined.is_empty() {
            combined.push(' ');
        }
        combined.push_str(val_part);
        depth += flow_braces_delta(val_part);
        if depth <= 0 {
            end_idx = start_idx + offset + 1;
            trailing_comment = comment_part.to_owned();
            break;
        }
    }
    if depth != 0 || !combined.starts_with('{') || !combined.ends_with('}') {
        return Err("Unclosed YAML flow mapping for Lutris system section.".into());
    }
    Ok((end_idx, combined, trailing_comment))
}

fn collect_block_scalar_range(
    lines: &[String],
    key_idx: usize,
    key_indent: usize,
) -> (usize, String) {
    let mut end_idx = key_idx + 1;
    let mut parts = Vec::new();
    while end_idx < lines.len() {
        let line = &lines[end_idx];
        let trimmed = line.trim();
        if trimmed.is_empty() {
            end_idx += 1;
            continue;
        }
        let indent = line.len() - line.trim_start_matches(' ').len();
        if indent <= key_indent {
            break;
        }
        parts.push(trimmed);
        end_idx += 1;
    }
    (end_idx, parts.join(" "))
}

fn patch_lutris_prefix_command(text: &str, gsa_cmd: &str) -> Result<(String, bool), String> {
    let has_bom = text.starts_with('\u{FEFF}');
    let body = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let line_ending = if body.contains("\r\n") { "\r\n" } else { "\n" };
    let had_trailing_newline = body.ends_with('\n') || body.is_empty();
    let mut lines: Vec<String> = if body.is_empty() {
        Vec::new()
    } else {
        body.lines()
            .map(|l| l.trim_end_matches('\r').to_owned())
            .collect()
    };

    let mut system_line: Option<usize> = None;
    let mut system_end: usize = lines.len();
    let mut prefix_line: Option<usize> = None;
    let mut child_indent: Option<usize> = None;
    let mut in_block_scalar: Option<usize> = None;

    let mut idx = 0usize;
    while idx < lines.len() {
        let line = &lines[idx];
        let trimmed = line.trim();
        if trimmed.is_empty() {
            idx += 1;
            continue;
        }
        let indent = line.len() - line.trim_start_matches(' ').len();
        if let Some(scalar_indent) = in_block_scalar {
            if indent > scalar_indent {
                idx += 1;
                continue;
            }
            in_block_scalar = None;
        }
        if trimmed.starts_with('#') {
            idx += 1;
            continue;
        }
        if let Some(sys_idx) = system_line {
            if indent == 0 {
                system_end = idx;
                break;
            }
            if idx > sys_idx && child_indent.is_none() && indent > 0 && !trimmed.starts_with('-') {
                child_indent = Some(indent);
            }
            if let Some((raw_key, raw_rest)) = split_yaml_mapping_line(trimmed) {
                let (val_part, _) = split_yaml_inline_comment(raw_rest);
                if Some(indent) == child_indent && unquote_yaml_key(raw_key) == "prefix_command" {
                    prefix_line = Some(idx);
                    break;
                }
                if starts_block_scalar(val_part) {
                    in_block_scalar = Some(indent);
                }
            }
        } else if indent == 0
            && let Some((raw_key, raw_rest)) = split_yaml_mapping_line(trimmed)
        {
            let (val_part, comment_part) = split_yaml_inline_comment(raw_rest);
            if unquote_yaml_key(raw_key) == "system" {
                if val_part.is_empty() {
                    system_line = Some(idx);
                } else if val_part.starts_with('{') {
                    let (flow_end, flow_text, flow_comment) =
                        collect_flow_mapping_span(&lines, idx)?;
                    let inner = &flow_text[1..flow_text.len() - 1];
                    let raw_entries = split_flow_entries(inner)?;
                    let mut pairs: Vec<(String, String)> = Vec::new();
                    let mut found_prefix = false;
                    for entry in raw_entries {
                        let (k, v) = split_yaml_mapping_line(&entry)
                            .ok_or("Invalid entry inside Lutris system flow mapping.")?;
                        if unquote_yaml_key(k) == "prefix_command" {
                            let existing =
                                if v.is_empty() || matches!(v, "null" | "~" | "''" | "\"\"") {
                                    String::new()
                                } else {
                                    unquote_yaml_scalar(v)
                                };
                            if has_gsa_run_in_command(&existing) {
                                return Ok((text.to_owned(), false));
                            }
                            let combined = if existing.is_empty() {
                                gsa_cmd.to_owned()
                            } else {
                                format!("{existing} {gsa_cmd}")
                            };
                            pairs.push((k.to_owned(), quote_yaml_scalar(&combined)));
                            found_prefix = true;
                        } else {
                            pairs.push((k.to_owned(), v.to_owned()));
                        }
                    }
                    if !found_prefix {
                        pairs.insert(0, ("prefix_command".into(), quote_yaml_scalar(gsa_cmd)));
                    }
                    let mut replacement = vec![format!("system:{flow_comment}")];
                    expand_flow_mapping_lines(&pairs, 2, &mut replacement)?;
                    lines.splice(idx..flow_end, replacement);
                    let mut out = lines.join(line_ending);
                    if had_trailing_newline {
                        out.push_str(line_ending);
                    }
                    if has_bom {
                        out.insert(0, '\u{FEFF}');
                    }
                    return Ok((out, true));
                } else if starts_block_scalar(val_part) {
                    in_block_scalar = Some(indent);
                }
                let _ = comment_part;
            } else if starts_block_scalar(val_part) {
                in_block_scalar = Some(indent);
            }
        }
        idx += 1;
    }

    if let Some(p_idx) = prefix_line {
        let line = &lines[p_idx];
        let indent_len = line.len() - line.trim_start_matches(' ').len();
        let indent = line[..indent_len].to_owned();
        let trimmed = line.trim();
        let (_, raw_rest) = split_yaml_mapping_line(trimmed).unwrap_or(("", ""));
        let (raw_val, inline_comment) = split_yaml_inline_comment(raw_rest);
        let inline_comment = inline_comment.to_owned();
        let (block_end, existing) = if starts_block_scalar(raw_val) {
            collect_block_scalar_range(&lines, p_idx, indent_len)
        } else {
            let val = if raw_val.is_empty() || matches!(raw_val, "null" | "~" | "''" | "\"\"") {
                String::new()
            } else {
                unquote_yaml_scalar(raw_val)
            };
            (p_idx + 1, val)
        };
        if has_gsa_run_in_command(&existing) {
            return Ok((text.to_owned(), false));
        }
        let combined = if existing.is_empty() {
            gsa_cmd.to_owned()
        } else {
            format!("{existing} {gsa_cmd}")
        };
        let replacement = format!(
            "{indent}prefix_command: {}{inline_comment}",
            quote_yaml_scalar(&combined)
        );
        lines.splice(p_idx..block_end, std::iter::once(replacement));
    } else if let Some(sys_idx) = system_line {
        let indent_str = " ".repeat(child_indent.unwrap_or(2));
        let insert_at = (sys_idx + 1).min(system_end);
        lines.insert(
            insert_at,
            format!("{indent_str}prefix_command: {}", quote_yaml_scalar(gsa_cmd)),
        );
    } else {
        lines.push("system:".into());
        lines.push(format!("  prefix_command: {}", quote_yaml_scalar(gsa_cmd)));
    }

    let mut out = lines.join(line_ending);
    if had_trailing_newline {
        out.push_str(line_ending);
    }
    if has_bom {
        out.insert(0, '\u{FEFF}');
    }
    Ok((out, true))
}

fn disable_lutris(path: &Path, scope: LauncherWriteScope) -> Result<LauncherSetupOutcome, String> {
    update_existing_file_pinned(path, |bytes| {
        let original = std::str::from_utf8(bytes)
            .map_err(|_| "Lutris YAML file is not valid UTF-8.".to_owned())?;
        let (updated, changed) = unpatch_lutris_prefix_command(original)?;
        if !changed {
            return Ok(None);
        }
        formats::yaml(updated.as_bytes()).map_err(|_| {
            "Refusing to write Lutris YAML: edited output failed YAML validation.".to_owned()
        })?;
        Ok(Some(updated.into_bytes()))
    })
    .map(|(modified, backup_file)| LauncherSetupOutcome {
        written_file: path.to_owned(),
        backup_file,
        already_enabled: false,
        summary: if !modified {
            "gsa-run is not enabled in Lutris.".into()
        } else if scope == LauncherWriteScope::Global {
            "Disabled gsa-run globally for all Lutris games.".into()
        } else {
            "Disabled gsa-run for this Lutris game.".into()
        },
    })
}

fn unpatch_lutris_prefix_command(text: &str) -> Result<(String, bool), String> {
    if text.is_empty() {
        return Ok((String::new(), false));
    }
    let has_bom = text.starts_with('\u{FEFF}');
    let body = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let line_ending = if body.contains("\r\n") { "\r\n" } else { "\n" };
    let had_trailing_newline = body.ends_with('\n');
    let mut lines: Vec<String> = body
        .lines()
        .map(|l| l.trim_end_matches('\r').to_owned())
        .collect();

    let mut system_line: Option<usize> = None;
    let mut system_end: usize = lines.len();
    let mut system_comment = String::new();
    let mut prefix_line: Option<usize> = None;
    let mut child_indent: Option<usize> = None;
    let mut in_block_scalar: Option<usize> = None;

    let mut idx = 0usize;
    while idx < lines.len() {
        let line = &lines[idx];
        let trimmed = line.trim();
        if trimmed.is_empty() {
            idx += 1;
            continue;
        }
        let indent = line.len() - line.trim_start_matches(' ').len();
        if let Some(scalar_indent) = in_block_scalar {
            if indent > scalar_indent {
                idx += 1;
                continue;
            }
            in_block_scalar = None;
        }
        if trimmed.starts_with('#') {
            idx += 1;
            continue;
        }
        if let Some(sys_idx) = system_line {
            if indent == 0 {
                system_end = idx;
                break;
            }
            if idx > sys_idx && child_indent.is_none() && indent > 0 && !trimmed.starts_with('-') {
                child_indent = Some(indent);
            }
            if let Some((raw_key, raw_rest)) = split_yaml_mapping_line(trimmed) {
                let (val_part, _) = split_yaml_inline_comment(raw_rest);
                if Some(indent) == child_indent && unquote_yaml_key(raw_key) == "prefix_command" {
                    prefix_line = Some(idx);
                    break;
                }
                if starts_block_scalar(val_part) {
                    in_block_scalar = Some(indent);
                }
            }
        } else if indent == 0
            && let Some((raw_key, raw_rest)) = split_yaml_mapping_line(trimmed)
        {
            let (val_part, comment_part) = split_yaml_inline_comment(raw_rest);
            if unquote_yaml_key(raw_key) == "system" {
                if val_part.is_empty() {
                    system_line = Some(idx);
                    system_comment = comment_part.to_owned();
                } else if val_part.starts_with('{') {
                    let (flow_end, flow_text, flow_comment) =
                        collect_flow_mapping_span(&lines, idx)?;
                    let inner = &flow_text[1..flow_text.len() - 1];
                    let raw_entries = split_flow_entries(inner)?;
                    let mut pairs: Vec<(String, String)> = Vec::new();
                    let mut changed = false;
                    for entry in raw_entries {
                        let (k, v) = split_yaml_mapping_line(&entry)
                            .ok_or("Invalid entry inside Lutris system flow mapping.")?;
                        if unquote_yaml_key(k) == "prefix_command" {
                            let existing =
                                if v.is_empty() || matches!(v, "null" | "~" | "''" | "\"\"") {
                                    String::new()
                                } else {
                                    unquote_yaml_scalar(v)
                                };
                            if let Some(remaining) = remove_gsa_from_command(&existing) {
                                changed = true;
                                if !remaining.is_empty() {
                                    pairs.push((k.to_owned(), quote_yaml_scalar(&remaining)));
                                }
                            } else {
                                pairs.push((k.to_owned(), v.to_owned()));
                            }
                        } else {
                            pairs.push((k.to_owned(), v.to_owned()));
                        }
                    }
                    if !changed {
                        return Ok((text.to_owned(), false));
                    }
                    let mut replacement = Vec::new();
                    if pairs.is_empty() {
                        replacement.push(format!("system: {{}}{flow_comment}"));
                    } else {
                        replacement.push(format!("system:{flow_comment}"));
                        expand_flow_mapping_lines(&pairs, 2, &mut replacement)?;
                    }
                    lines.splice(idx..flow_end, replacement);
                    let mut out = lines.join(line_ending);
                    if had_trailing_newline && !out.is_empty() {
                        out.push_str(line_ending);
                    }
                    if has_bom {
                        out.insert(0, '\u{FEFF}');
                    }
                    return Ok((out, true));
                } else if starts_block_scalar(val_part) {
                    in_block_scalar = Some(indent);
                }
            } else if starts_block_scalar(val_part) {
                in_block_scalar = Some(indent);
            }
        }
        idx += 1;
    }

    let Some(p_idx) = prefix_line else {
        return Ok((text.to_owned(), false));
    };
    let line = &lines[p_idx];
    let indent_len = line.len() - line.trim_start_matches(' ').len();
    let indent = line[..indent_len].to_owned();
    let trimmed = line.trim();
    let (_, raw_rest) = split_yaml_mapping_line(trimmed).unwrap_or(("", ""));
    let (raw_val, inline_comment) = split_yaml_inline_comment(raw_rest);
    let inline_comment = inline_comment.to_owned();
    let (block_end, existing) = if starts_block_scalar(raw_val) {
        collect_block_scalar_range(&lines, p_idx, indent_len)
    } else {
        let val = if raw_val.is_empty() || matches!(raw_val, "null" | "~" | "''" | "\"\"") {
            String::new()
        } else {
            unquote_yaml_scalar(raw_val)
        };
        (p_idx + 1, val)
    };
    let Some(remaining) = remove_gsa_from_command(&existing) else {
        return Ok((text.to_owned(), false));
    };

    if remaining.is_empty() {
        let removed_count = block_end - p_idx;
        lines.drain(p_idx..block_end);
        if let Some(sys_idx) = system_line {
            let new_end = system_end.saturating_sub(removed_count);
            let has_children = lines[sys_idx + 1..new_end]
                .iter()
                .any(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'));
            if !has_children {
                lines[sys_idx] = format!("system: {{}}{system_comment}");
            }
        }
    } else {
        let replacement = format!(
            "{indent}prefix_command: {}{inline_comment}",
            quote_yaml_scalar(&remaining)
        );
        lines.splice(p_idx..block_end, std::iter::once(replacement));
    }

    let mut out = lines.join(line_ending);
    if had_trailing_newline && !out.is_empty() {
        out.push_str(line_ending);
    }
    if has_bom {
        out.insert(0, '\u{FEFF}');
    }
    Ok((out, true))
}

fn heroic_wrapper_list_has_gsa(list: &[Value]) -> bool {
    list.iter().any(|item| {
        item.get("exe")
            .and_then(Value::as_str)
            .map(str::trim)
            .is_some_and(is_gsa_run_token)
    })
}

fn enable_heroic_game(
    game_json: &Path,
    global_json: &Path,
    local_id: &str,
    gsa_cmd: &str,
) -> Result<LauncherSetupOutcome, String> {
    // Seed existing global wrapperOptions if the per-game config does not declare its own yet,
    // because Heroic replaces defaultSettings.wrapperOptions when game-level wrapperOptions exists.
    let seeded_global_wrappers: Vec<Value> = read_optional_bytes_pinned(global_json)
        .ok()
        .flatten()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|doc| {
            doc.get("defaultSettings")?
                .get("wrapperOptions")?
                .as_array()
                .cloned()
        })
        .unwrap_or_default();

    update_file_pinned(game_json, true, |existing| {
        let mut root: Value = match existing {
            Some(bytes) => serde_json::from_slice(bytes)
                .map_err(|e| format!("Heroic game config JSON is invalid: {e}"))?,
            None => json!({
                local_id: {},
                "version": "v0"
            }),
        };
        let root_obj = root
            .as_object_mut()
            .ok_or("Heroic game config root must be a JSON object.")?;
        if !root_obj.contains_key("version") {
            root_obj.insert("version".into(), Value::String("v0".into()));
        }
        let game_obj = root_obj
            .entry(local_id.to_owned())
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or("Heroic game entry must be a JSON object.")?;

        let wrappers = game_obj
            .entry("wrapperOptions".to_owned())
            .or_insert_with(|| Value::Array(seeded_global_wrappers.clone()))
            .as_array_mut()
            .ok_or("Heroic wrapperOptions must be a JSON array.")?;

        if heroic_wrapper_list_has_gsa(wrappers) {
            return Ok(None);
        }
        wrappers.push(json!({ "exe": gsa_cmd, "args": "" }));
        let mut serialized = serde_json::to_string_pretty(&root)
            .map_err(|e| format!("Could not encode Heroic game config: {e}"))?;
        serialized.push('\n');
        Ok(Some(serialized.into_bytes()))
    })
    .map(|(already_enabled, backup_file)| LauncherSetupOutcome {
        written_file: game_json.to_owned(),
        backup_file,
        already_enabled,
        summary: if already_enabled {
            "gsa-run is already enabled for this Heroic game.".into()
        } else {
            "Enabled gsa-run for this Heroic game.".into()
        },
    })
}

fn enable_heroic_global(global_json: &Path, gsa_cmd: &str) -> Result<LauncherSetupOutcome, String> {
    update_file_pinned(global_json, false, |existing| {
        let bytes = existing.ok_or("Heroic config.json was not found.")?;
        let mut root: Value = serde_json::from_slice(bytes)
            .map_err(|e| format!("Heroic config.json is invalid: {e}"))?;
        let defaults = root
            .get_mut("defaultSettings")
            .and_then(Value::as_object_mut)
            .ok_or("Heroic config.json is missing defaultSettings.")?;
        let wrappers = defaults
            .entry("wrapperOptions".to_owned())
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .ok_or("Heroic defaultSettings.wrapperOptions must be a JSON array.")?;
        if heroic_wrapper_list_has_gsa(wrappers) {
            return Ok(None);
        }
        wrappers.push(json!({ "exe": gsa_cmd, "args": "" }));
        let mut serialized = serde_json::to_string_pretty(&root)
            .map_err(|e| format!("Could not encode Heroic config.json: {e}"))?;
        serialized.push('\n');
        Ok(Some(serialized.into_bytes()))
    })
    .map(|(already_enabled, backup_file)| LauncherSetupOutcome {
        written_file: global_json.to_owned(),
        backup_file,
        already_enabled,
        summary: if already_enabled {
            "gsa-run is already enabled globally in Heroic.".into()
        } else {
            "Enabled gsa-run globally for all Heroic games.".into()
        },
    })
}

fn strip_heroic_gsa_wrappers(wrappers: &mut Vec<Value>) -> bool {
    let before = wrappers.len();
    wrappers.retain(|item| {
        !item
            .get("exe")
            .and_then(Value::as_str)
            .map(str::trim)
            .is_some_and(is_gsa_run_token)
    });
    wrappers.len() != before
}

fn disable_heroic_game(game_json: &Path, local_id: &str) -> Result<LauncherSetupOutcome, String> {
    update_existing_file_pinned(game_json, |bytes| {
        let mut root: Value = serde_json::from_slice(bytes)
            .map_err(|e| format!("Heroic game config JSON is invalid: {e}"))?;
        let root_obj = root
            .as_object_mut()
            .ok_or("Heroic game config root must be a JSON object.")?;
        let Some(game_val) = root_obj.get_mut(local_id) else {
            return Ok(None);
        };
        let game_obj = game_val
            .as_object_mut()
            .ok_or("Heroic game entry must be a JSON object.")?;
        let Some(wrappers_val) = game_obj.get_mut("wrapperOptions") else {
            return Ok(None);
        };
        let wrappers = wrappers_val
            .as_array_mut()
            .ok_or("Heroic wrapperOptions must be a JSON array.")?;
        if !strip_heroic_gsa_wrappers(wrappers) {
            return Ok(None);
        }
        if wrappers.is_empty() {
            game_obj.remove("wrapperOptions");
        }
        let mut serialized = serde_json::to_string_pretty(&root)
            .map_err(|e| format!("Could not encode Heroic game config: {e}"))?;
        serialized.push('\n');
        Ok(Some(serialized.into_bytes()))
    })
    .map(|(modified, backup_file)| LauncherSetupOutcome {
        written_file: game_json.to_owned(),
        backup_file,
        already_enabled: false,
        summary: if modified {
            "Disabled gsa-run for this Heroic game.".into()
        } else {
            "gsa-run is not enabled for this Heroic game.".into()
        },
    })
}

fn disable_heroic_global(global_json: &Path) -> Result<LauncherSetupOutcome, String> {
    update_existing_file_pinned(global_json, |bytes| {
        let mut root: Value = serde_json::from_slice(bytes)
            .map_err(|e| format!("Heroic config.json is invalid: {e}"))?;
        let Some(defaults) = root
            .get_mut("defaultSettings")
            .and_then(Value::as_object_mut)
        else {
            return Ok(None);
        };
        let Some(wrappers_val) = defaults.get_mut("wrapperOptions") else {
            return Ok(None);
        };
        let wrappers = wrappers_val
            .as_array_mut()
            .ok_or("Heroic defaultSettings.wrapperOptions must be a JSON array.")?;
        if !strip_heroic_gsa_wrappers(wrappers) {
            return Ok(None);
        }
        if wrappers.is_empty() {
            defaults.remove("wrapperOptions");
        }
        let mut serialized = serde_json::to_string_pretty(&root)
            .map_err(|e| format!("Could not encode Heroic config.json: {e}"))?;
        serialized.push('\n');
        Ok(Some(serialized.into_bytes()))
    })
    .map(|(modified, backup_file)| LauncherSetupOutcome {
        written_file: global_json.to_owned(),
        backup_file,
        already_enabled: false,
        summary: if modified {
            "Disabled gsa-run globally for all Heroic games.".into()
        } else {
            "gsa-run is not enabled globally in Heroic.".into()
        },
    })
}

fn insert_gsa_into_faugus_args(existing: &str, gsa_cmd: &str) -> Option<String> {
    let trimmed = existing.trim();
    if trimmed.is_empty() {
        return Some(gsa_cmd.to_owned());
    }
    if has_gsa_run_in_command(trimmed) {
        return None;
    }
    let spans: Vec<(&str, String)> = split_shell_token_spans(trimmed).unwrap_or_else(|| {
        trimmed
            .split_whitespace()
            .map(|s| (s, s.to_owned()))
            .collect()
    });
    if let Some(cmd_idx) = spans
        .iter()
        .position(|(raw, word)| *raw == "%command%" && word == "%command%")
    {
        let mut out = Vec::with_capacity(spans.len() + 1);
        out.extend(spans[..cmd_idx].iter().map(|(raw, _)| *raw));
        out.push(gsa_cmd);
        out.extend(spans[cmd_idx..].iter().map(|(raw, _)| *raw));
        return Some(out.join(" "));
    }
    // Without %command%, place gsa-run after any leading KEY=VAL env assignments or known
    // wrappers, and before trailing game flags (e.g. `-dx11`).
    let mut insert_at = 0usize;
    let mut assignments_allowed = true;
    while insert_at < spans.len() {
        let (raw, ref word) = spans[insert_at];
        if assignments_allowed
            && raw.split_once('=').is_some_and(|(k, _)| {
                !k.is_empty()
                    && !k.as_bytes()[0].is_ascii_digit()
                    && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            })
        {
            insert_at += 1;
            continue;
        }
        let w = word.as_str();
        if matches!(
            w,
            "env"
                | "/usr/bin/env"
                | "gamemoderun"
                | "/usr/bin/gamemoderun"
                | "mangohud"
                | "/usr/bin/mangohud"
                | "game-performance"
                | "/usr/bin/game-performance"
                | "dlss-swapper"
                | "/usr/bin/dlss-swapper"
        ) || w.ends_with("/bgmod")
            || w.ends_with("/fgmod")
            || w == "bgmod"
            || w == "fgmod"
        {
            assignments_allowed = matches!(w, "env" | "/usr/bin/env");
            insert_at += 1;
            if spans
                .get(insert_at)
                .is_some_and(|(_, next)| next == "--" || next == "--dlsym")
            {
                insert_at += 1;
            }
            continue;
        }
        break;
    }
    let mut out = Vec::with_capacity(spans.len() + 1);
    out.extend(spans[..insert_at].iter().map(|(raw, _)| *raw));
    out.push(gsa_cmd);
    out.extend(spans[insert_at..].iter().map(|(raw, _)| *raw));
    Some(out.join(" "))
}

fn enable_faugus(
    games_json: &Path,
    local_id: &str,
    gsa_cmd: &str,
) -> Result<LauncherSetupOutcome, String> {
    update_file_pinned(games_json, false, |existing| {
        let bytes = existing.ok_or("Faugus games.json was not found.")?;
        let mut root: Value = serde_json::from_slice(bytes)
            .map_err(|e| format!("Faugus games.json is invalid: {e}"))?;
        let arr = root
            .as_array_mut()
            .ok_or("Faugus games.json must be a JSON array.")?;
        let mut matched: Vec<&mut Map<String, Value>> = arr
            .iter_mut()
            .filter_map(Value::as_object_mut)
            .filter(|obj| obj.get("gameid").and_then(Value::as_str) == Some(local_id))
            .collect();
        if matched.len() != 1 {
            return Err("Could not uniquely identify this game in Faugus games.json.".into());
        }
        let game_obj = &mut matched[0];
        let current = game_obj
            .get("launch_arguments")
            .and_then(Value::as_str)
            .unwrap_or("");
        let Some(updated) = insert_gsa_into_faugus_args(current, gsa_cmd) else {
            return Ok(None);
        };
        game_obj.insert("launch_arguments".into(), Value::String(updated));
        let mut serialized = serde_json::to_string_pretty(&root)
            .map_err(|e| format!("Could not encode Faugus games.json: {e}"))?;
        serialized.push('\n');
        Ok(Some(serialized.into_bytes()))
    })
    .map(|(already_enabled, backup_file)| LauncherSetupOutcome {
        written_file: games_json.to_owned(),
        backup_file,
        already_enabled,
        summary: if already_enabled {
            "gsa-run is already enabled for this Faugus game.".into()
        } else {
            "Enabled gsa-run for this Faugus game.".into()
        },
    })
}

fn disable_faugus(games_json: &Path, local_id: &str) -> Result<LauncherSetupOutcome, String> {
    update_existing_file_pinned(games_json, |bytes| {
        let mut root: Value = serde_json::from_slice(bytes)
            .map_err(|e| format!("Faugus games.json is invalid: {e}"))?;
        let arr = root
            .as_array_mut()
            .ok_or("Faugus games.json must be a JSON array.")?;
        let mut matched: Vec<&mut Map<String, Value>> = arr
            .iter_mut()
            .filter_map(Value::as_object_mut)
            .filter(|obj| obj.get("gameid").and_then(Value::as_str) == Some(local_id))
            .collect();
        if matched.len() != 1 {
            return Err("Could not uniquely identify this game in Faugus games.json.".into());
        }
        let game_obj = &mut matched[0];
        let current = game_obj
            .get("launch_arguments")
            .and_then(Value::as_str)
            .unwrap_or("");
        let Some(updated) = remove_gsa_from_command(current) else {
            return Ok(None);
        };
        game_obj.insert("launch_arguments".into(), Value::String(updated));
        let mut serialized = serde_json::to_string_pretty(&root)
            .map_err(|e| format!("Could not encode Faugus games.json: {e}"))?;
        serialized.push('\n');
        Ok(Some(serialized.into_bytes()))
    })
    .map(|(modified, backup_file)| LauncherSetupOutcome {
        written_file: games_json.to_owned(),
        backup_file,
        already_enabled: false,
        summary: if modified {
            "Disabled gsa-run for this Faugus game.".into()
        } else {
            "gsa-run is not enabled for this Faugus game.".into()
        },
    })
}

/// Outcome of a bulk offline Steam `localconfig.vdf` edit across selected Steam games.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SteamBulkOutcome {
    pub modified_files: Vec<PathBuf>,
    pub backup_files: Vec<PathBuf>,
    pub updated_apps: usize,
    pub skipped_already_enabled: usize,
}

fn valid_steam_app_id(app_id: &str) -> bool {
    !app_id.is_empty() && app_id.len() <= 32 && app_id.bytes().all(|b| b.is_ascii_digit())
}

fn insert_gsa_into_steam_launch_options(existing: &str, gsa_cmd: &str) -> Option<String> {
    let trimmed = existing.trim();
    if trimmed.is_empty() {
        return Some(format!("{gsa_cmd} %command%"));
    }
    if has_gsa_run_in_command(trimmed) {
        return None;
    }
    let spans: Vec<(&str, String)> = split_shell_token_spans(trimmed).unwrap_or_else(|| {
        trimmed
            .split_whitespace()
            .map(|s| (s, s.to_owned()))
            .collect()
    });
    if let Some(cmd_idx) = spans
        .iter()
        .position(|(raw, word)| *raw == "%command%" && word == "%command%")
    {
        let mut out = Vec::with_capacity(spans.len() + 1);
        out.extend(spans[..cmd_idx].iter().map(|(raw, _)| *raw));
        out.push(gsa_cmd);
        out.extend(spans[cmd_idx..].iter().map(|(raw, _)| *raw));
        return Some(out.join(" "));
    }
    let mut insert_at = 0usize;
    let mut assignments_allowed = true;
    while insert_at < spans.len() {
        let (raw, ref word) = spans[insert_at];
        if assignments_allowed
            && raw.split_once('=').is_some_and(|(k, _)| {
                !k.is_empty()
                    && !k.as_bytes()[0].is_ascii_digit()
                    && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            })
        {
            insert_at += 1;
            continue;
        }
        let w = word.as_str();
        if matches!(
            w,
            "env"
                | "/usr/bin/env"
                | "gamemoderun"
                | "/usr/bin/gamemoderun"
                | "mangohud"
                | "/usr/bin/mangohud"
                | "game-performance"
                | "/usr/bin/game-performance"
                | "dlss-swapper"
                | "/usr/bin/dlss-swapper"
        ) || w.ends_with("/bgmod")
            || w.ends_with("/fgmod")
            || w == "bgmod"
            || w == "fgmod"
        {
            assignments_allowed = matches!(w, "env" | "/usr/bin/env");
            insert_at += 1;
            if spans
                .get(insert_at)
                .is_some_and(|(_, next)| next == "--" || next == "--dlsym")
            {
                insert_at += 1;
            }
            continue;
        }
        break;
    }
    let mut out = Vec::with_capacity(spans.len() + 2);
    out.extend(spans[..insert_at].iter().map(|(raw, _)| *raw));
    out.push(gsa_cmd);
    out.push("%command%");
    out.extend(spans[insert_at..].iter().map(|(raw, _)| *raw));
    Some(out.join(" "))
}

fn remove_gsa_from_steam_launch_options(existing: &str) -> Option<String> {
    let rest = remove_gsa_from_command(existing)?;
    let trimmed = rest.trim();
    if trimmed == "%command%" {
        Some(String::new())
    } else {
        Some(rest)
    }
}

#[derive(Clone, Debug)]
enum VdfToken {
    Word {
        start: usize,
        end: usize,
        value: String,
    },
    OpenBrace(usize),
    CloseBrace(usize),
    Condition,
}

struct VdfCursor<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> VdfCursor<'a> {
    fn new(src: &'a str, pos: usize) -> Self {
        let pos = if pos == 0 && src.starts_with('\u{FEFF}') {
            '\u{FEFF}'.len_utf8()
        } else {
            pos
        };
        Self {
            src,
            bytes: src.as_bytes(),
            pos,
        }
    }

    fn skip_ws_and_comments(&mut self) {
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_whitespace() {
                self.pos += 1;
                continue;
            }
            if b == b'/' && self.bytes.get(self.pos + 1) == Some(&b'/') {
                self.pos += 2;
                while self.pos < self.bytes.len() && self.bytes[self.pos] != b'\n' {
                    self.pos += 1;
                }
                continue;
            }
            break;
        }
    }

    fn next_token(&mut self) -> Result<Option<VdfToken>, String> {
        self.skip_ws_and_comments();
        if self.pos >= self.bytes.len() {
            return Ok(None);
        }
        let start = self.pos;
        match self.bytes[self.pos] {
            b'{' => {
                self.pos += 1;
                Ok(Some(VdfToken::OpenBrace(start)))
            }
            b'}' => {
                self.pos += 1;
                Ok(Some(VdfToken::CloseBrace(start)))
            }
            b'"' => {
                self.pos += 1;
                let mut value = String::new();
                while self.pos < self.bytes.len() {
                    let b = self.bytes[self.pos];
                    if b == b'"' {
                        self.pos += 1;
                        return Ok(Some(VdfToken::Word {
                            start,
                            end: self.pos,
                            value,
                        }));
                    }
                    if b == b'\\' {
                        self.pos += 1;
                        let Some(&esc) = self.bytes.get(self.pos) else {
                            return Err("Unterminated escape sequence in VDF string.".into());
                        };
                        match esc {
                            b'n' => value.push('\n'),
                            b't' => value.push('\t'),
                            b'\\' => value.push('\\'),
                            b'"' => value.push('"'),
                            other => value.push(other as char),
                        }
                        self.pos += 1;
                        continue;
                    }
                    let ch = self.src[self.pos..]
                        .chars()
                        .next()
                        .ok_or("Invalid UTF-8 in VDF string.")?;
                    value.push(ch);
                    self.pos += ch.len_utf8();
                }
                Err("Unterminated quoted string in localconfig.vdf.".into())
            }
            b'[' => {
                self.pos += 1;
                while self.pos < self.bytes.len() && self.bytes[self.pos] != b']' {
                    self.pos += 1;
                }
                if self.pos >= self.bytes.len() {
                    return Err("Unterminated conditional tag in localconfig.vdf.".into());
                }
                self.pos += 1;
                Ok(Some(VdfToken::Condition))
            }
            _ => {
                while self.pos < self.bytes.len() {
                    let b = self.bytes[self.pos];
                    if b.is_ascii_whitespace()
                        || matches!(b, b'{' | b'}' | b'"' | b'[')
                        || (b == b'/' && self.bytes.get(self.pos + 1) == Some(&b'/'))
                    {
                        break;
                    }
                    self.pos += 1;
                }
                Ok(Some(VdfToken::Word {
                    start,
                    end: self.pos,
                    value: self.src[start..self.pos].to_owned(),
                }))
            }
        }
    }

    fn peek_skip_conditions(&mut self) -> Result<Option<VdfToken>, String> {
        loop {
            match self.next_token()? {
                Some(VdfToken::Condition) => continue,
                other => return Ok(other),
            }
        }
    }

    fn skip_block_after_open_brace(&mut self) -> Result<usize, String> {
        let mut depth = 1usize;
        while depth > 0 {
            match self.next_token()? {
                Some(VdfToken::OpenBrace(_)) => depth += 1,
                Some(VdfToken::CloseBrace(pos)) => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(pos);
                    }
                }
                Some(_) => {}
                None => return Err("Unbalanced '{' in localconfig.vdf.".into()),
            }
        }
        Err("Unbalanced '{' in localconfig.vdf.".into())
    }
}

fn find_vdf_child_block(
    src: &str,
    open_brace: usize,
    close_brace: usize,
    target_key: &str,
) -> Result<Option<(usize, usize)>, String> {
    let mut cursor = VdfCursor::new(src, open_brace + 1);
    while cursor.pos < close_brace {
        let key = match cursor.peek_skip_conditions()? {
            Some(VdfToken::Word { value, .. }) => value,
            Some(VdfToken::CloseBrace(pos)) => {
                if pos == close_brace {
                    break;
                }
                return Err("Unexpected '}' while reading localconfig.vdf block.".into());
            }
            Some(VdfToken::OpenBrace(_)) => {
                return Err("Unexpected '{' without key in localconfig.vdf.".into());
            }
            Some(VdfToken::Condition) => continue,
            None => break,
        };
        match cursor.peek_skip_conditions()? {
            Some(VdfToken::OpenBrace(child_open)) => {
                let child_close = cursor.skip_block_after_open_brace()?;
                if key.eq_ignore_ascii_case(target_key) {
                    return Ok(Some((child_open, child_close)));
                }
            }
            Some(VdfToken::Word { .. }) => {}
            _ => return Err("Malformed key-value entry in localconfig.vdf.".into()),
        }
    }
    Ok(None)
}

fn find_vdf_launch_options_in_block(
    src: &str,
    open_brace: usize,
    close_brace: usize,
) -> Result<Option<(usize, usize, String)>, String> {
    let mut cursor = VdfCursor::new(src, open_brace + 1);
    while cursor.pos < close_brace {
        let key = match cursor.peek_skip_conditions()? {
            Some(VdfToken::Word { value, .. }) => value,
            Some(VdfToken::CloseBrace(pos)) if pos == close_brace => break,
            Some(VdfToken::CloseBrace(_)) | Some(VdfToken::OpenBrace(_)) => {
                return Err("Malformed block inside Steam app config.".into());
            }
            Some(VdfToken::Condition) => continue,
            None => break,
        };
        match cursor.peek_skip_conditions()? {
            Some(VdfToken::OpenBrace(_)) => {
                cursor.skip_block_after_open_brace()?;
            }
            Some(VdfToken::Word { start, end, value }) => {
                if key.eq_ignore_ascii_case("launchoptions") {
                    return Ok(Some((start, end, value)));
                }
            }
            _ => return Err("Malformed entry inside Steam app config.".into()),
        }
    }
    Ok(None)
}

fn escape_vdf_quoted(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn line_start_and_indent(src: &str, byte_pos: usize) -> (usize, &str) {
    let line_start = src[..byte_pos].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let prefix = &src[line_start..byte_pos];
    let indent_len = prefix
        .bytes()
        .take_while(|b| *b == b' ' || *b == b'\t')
        .count();
    (line_start, &prefix[..indent_len])
}

fn detect_child_indent(src: &str, open_brace: usize, close_brace: usize) -> String {
    let mut cursor = VdfCursor::new(src, open_brace + 1);
    if let Ok(Some(VdfToken::Word { start, .. })) = cursor.peek_skip_conditions()
        && start < close_brace
    {
        let (_, indent) = line_start_and_indent(src, start);
        if !indent.is_empty() || src[open_brace..start].contains('\n') {
            return indent.to_owned();
        }
    }
    let (_, close_indent) = line_start_and_indent(src, close_brace);
    let step = if src.contains('\t') { "\t" } else { "    " };
    format!("{close_indent}{step}")
}

fn detect_eol(src: &str) -> &'static str {
    if src.contains("\r\n") { "\r\n" } else { "\n" }
}

struct VdfRootAndApps {
    steam_open: usize,
    steam_close: usize,
    apps_span: Option<(usize, usize)>,
}

fn find_vdf_root_store_and_steam(src: &str) -> Result<VdfRootAndApps, String> {
    let mut cursor = VdfCursor::new(src, 0);
    let mut root_span = None;
    while let Some(tok) = cursor.peek_skip_conditions()? {
        match tok {
            VdfToken::Word { value, .. } => match cursor.peek_skip_conditions()? {
                Some(VdfToken::OpenBrace(open)) => {
                    let close = cursor.skip_block_after_open_brace()?;
                    if value.eq_ignore_ascii_case("userlocalconfigstore") {
                        root_span = Some((open, close));
                        break;
                    }
                }
                Some(VdfToken::Word { .. }) => {}
                _ => return Err("Malformed root section in localconfig.vdf.".into()),
            },
            _ => return Err("Malformed root section in localconfig.vdf.".into()),
        }
    }
    let Some((root_open, root_close)) = root_span else {
        return Err("Missing UserLocalConfigStore section in localconfig.vdf.".into());
    };
    let Some((sw_open, sw_close)) = find_vdf_child_block(src, root_open, root_close, "Software")?
    else {
        return Err("Missing Software section in localconfig.vdf.".into());
    };
    let Some((valve_open, valve_close)) = find_vdf_child_block(src, sw_open, sw_close, "Valve")?
    else {
        return Err("Missing Valve section in localconfig.vdf.".into());
    };
    let Some((steam_open, steam_close)) =
        find_vdf_child_block(src, valve_open, valve_close, "Steam")?
    else {
        return Err("Missing Steam section in localconfig.vdf.".into());
    };
    let apps_span = find_vdf_child_block(src, steam_open, steam_close, "apps")?;
    Ok(VdfRootAndApps {
        steam_open,
        steam_close,
        apps_span,
    })
}

fn insert_lines_before_brace(
    src: &str,
    open_brace: usize,
    close_brace: usize,
    block_text: &str,
    eol: &str,
) -> String {
    let (close_line_start, close_indent) = line_start_and_indent(src, close_brace);
    if close_line_start <= open_brace && !src[open_brace..close_brace].contains('\n') {
        let mut out = String::with_capacity(src.len() + block_text.len() + 16);
        out.push_str(&src[..close_brace]);
        out.push_str(eol);
        out.push_str(block_text);
        out.push_str(close_indent);
        out.push_str(&src[close_brace..]);
        out
    } else {
        let mut out = String::with_capacity(src.len() + block_text.len());
        out.push_str(&src[..close_line_start]);
        out.push_str(block_text);
        out.push_str(&src[close_line_start..]);
        out
    }
}

fn patch_steam_localconfig_app_text(
    src: &str,
    app_id: &str,
    transform: impl FnOnce(Option<&str>) -> Option<String>,
) -> Result<Option<String>, String> {
    if !valid_steam_app_id(app_id) {
        return Err(format!("Invalid Steam app ID `{app_id}`."));
    }
    let has_bom = src.starts_with('\u{FEFF}');
    let body = src.strip_prefix('\u{FEFF}').unwrap_or(src);
    let VdfRootAndApps {
        steam_open,
        steam_close,
        apps_span,
    } = find_vdf_root_store_and_steam(body)?;
    let eol = detect_eol(body);

    let mut patched = match apps_span {
        None => {
            let Some(new_val) = transform(None) else {
                return Ok(None);
            };
            let apps_indent = detect_child_indent(body, steam_open, steam_close);
            let step = if body.contains('\t') { "\t" } else { "    " };
            let app_indent = format!("{apps_indent}{step}");
            let field_indent = format!("{app_indent}{step}");
            let quoted = escape_vdf_quoted(&new_val);
            let insertion = format!(
                "{apps_indent}\"apps\"{eol}{apps_indent}{{{eol}{app_indent}\"{app_id}\"{eol}{app_indent}{{{eol}{field_indent}\"LaunchOptions\"\t\t{quoted}{eol}{app_indent}}}{eol}{apps_indent}}}{eol}"
            );
            insert_lines_before_brace(body, steam_open, steam_close, &insertion, eol)
        }
        Some((apps_open, apps_close)) => {
            if let Some((app_open, app_close)) =
                find_vdf_child_block(body, apps_open, apps_close, app_id)?
            {
                if let Some((val_start, val_end, existing)) =
                    find_vdf_launch_options_in_block(body, app_open, app_close)?
                {
                    let Some(new_val) = transform(Some(&existing)) else {
                        return Ok(None);
                    };
                    let quoted = escape_vdf_quoted(&new_val);
                    let mut out = String::with_capacity(body.len() + quoted.len());
                    out.push_str(&body[..val_start]);
                    out.push_str(&quoted);
                    out.push_str(&body[val_end..]);
                    out
                } else {
                    let Some(new_val) = transform(None) else {
                        return Ok(None);
                    };
                    let field_indent = detect_child_indent(body, app_open, app_close);
                    let quoted = escape_vdf_quoted(&new_val);
                    let insertion = format!("{field_indent}\"LaunchOptions\"\t\t{quoted}{eol}");
                    insert_lines_before_brace(body, app_open, app_close, &insertion, eol)
                }
            } else {
                let Some(new_val) = transform(None) else {
                    return Ok(None);
                };
                let app_indent = detect_child_indent(body, apps_open, apps_close);
                let step = if body.contains('\t') { "\t" } else { "    " };
                let field_indent = format!("{app_indent}{step}");
                let quoted = escape_vdf_quoted(&new_val);
                let insertion = format!(
                    "{app_indent}\"{app_id}\"{eol}{app_indent}{{{eol}{field_indent}\"LaunchOptions\"\t\t{quoted}{eol}{app_indent}}}{eol}"
                );
                insert_lines_before_brace(body, apps_open, apps_close, &insertion, eol)
            }
        }
    };
    if has_bom {
        patched.insert(0, '\u{FEFF}');
    }

    formats::vdf(patched.as_bytes()).map_err(|_| {
        "Refusing to write localconfig.vdf: patched VDF failed validation.".to_owned()
    })?;
    let parsed_apps = adapters::parse_localconfig_launch_options(patched.as_bytes())
        .map_err(|_| "Refusing to write localconfig.vdf: failed to validate apps table.")?;
    if parsed_apps.is_none() {
        return Err("Refusing to write localconfig.vdf: apps section is invalid.".into());
    }
    Ok(Some(patched))
}

fn enable_steam(
    localconfig_vdf: &Path,
    app_id: &str,
    gsa_cmd: &str,
) -> Result<LauncherSetupOutcome, String> {
    if !valid_steam_app_id(app_id) {
        return Err(format!("Invalid Steam app ID `{app_id}`."));
    }
    update_file_pinned_with_limit(
        localconfig_vdf,
        false,
        MAX_STEAM_LOCALCONFIG_BYTES,
        |existing| {
            let bytes = existing.ok_or("Steam localconfig.vdf was not found.")?;
            let text = std::str::from_utf8(bytes)
                .map_err(|_| "Steam localconfig.vdf is not valid UTF-8.")?;
            let Some(updated) = patch_steam_localconfig_app_text(text, app_id, |cur| {
                insert_gsa_into_steam_launch_options(cur.unwrap_or(""), gsa_cmd)
            })?
            else {
                return Ok(None);
            };
            Ok(Some(updated.into_bytes()))
        },
    )
    .map(|(already_enabled, backup_file)| LauncherSetupOutcome {
        written_file: localconfig_vdf.to_owned(),
        backup_file,
        already_enabled,
        summary: if already_enabled {
            format!("gsa-run is already enabled for Steam app {app_id}.")
        } else {
            format!("Enabled gsa-run offline in localconfig.vdf for Steam app {app_id}.")
        },
    })
}

fn disable_steam(localconfig_vdf: &Path, app_id: &str) -> Result<LauncherSetupOutcome, String> {
    if !valid_steam_app_id(app_id) {
        return Err(format!("Invalid Steam app ID `{app_id}`."));
    }
    update_existing_file_pinned_with_limit(localconfig_vdf, MAX_STEAM_LOCALCONFIG_BYTES, |bytes| {
        let text =
            std::str::from_utf8(bytes).map_err(|_| "Steam localconfig.vdf is not valid UTF-8.")?;
        let Some(updated) = patch_steam_localconfig_app_text(text, app_id, |cur| {
            cur.and_then(remove_gsa_from_steam_launch_options)
        })?
        else {
            return Ok(None);
        };
        Ok(Some(updated.into_bytes()))
    })
    .map(|(modified, backup_file)| LauncherSetupOutcome {
        written_file: localconfig_vdf.to_owned(),
        backup_file,
        already_enabled: false,
        summary: if modified {
            format!("Disabled gsa-run offline in localconfig.vdf for Steam app {app_id}.")
        } else {
            format!("gsa-run is not enabled for Steam app {app_id}.")
        },
    })
}

/// Inspect whether `gsa-run` is currently configured in `LaunchOptions` for `app_id`.
pub fn is_gsa_run_enabled_for_steam_app(
    localconfig_vdf: &Path,
    app_id: &str,
) -> Result<bool, String> {
    if !valid_steam_app_id(app_id) || !physical_syntax(localconfig_vdf) {
        return Ok(false);
    }
    let Some(dir) = localconfig_vdf.parent() else {
        return Ok(false);
    };
    let Some(name) = localconfig_vdf.file_name().and_then(|n| n.to_str()) else {
        return Ok(false);
    };
    let dir_fd = match open_dir_pinned(dir, false) {
        Ok(fd) => fd,
        Err(OpenDirErr::Missing) => return Ok(false),
        Err(OpenDirErr::Error(msg)) => return Err(msg),
    };
    let fd = match openat(
        &dir_fd,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::NOENT) => return Ok(false),
        Err(Errno::LOOP) => return Err("Refusing to read symlinked localconfig.vdf.".into()),
        Err(err) => return Err(format!("Could not open localconfig.vdf: {err}")),
    };
    let st = fstat(&fd).map_err(|e| format!("Could not stat localconfig.vdf: {e}"))?;
    if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
        return Err("Refusing to read non-regular localconfig.vdf.".into());
    }
    let mut bytes = Vec::new();
    File::from(fd)
        .take(MAX_STEAM_LOCALCONFIG_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Could not read localconfig.vdf: {e}"))?;
    if bytes.len() as u64 > MAX_STEAM_LOCALCONFIG_BYTES {
        return Err("localconfig.vdf exceeds safety size limit.".into());
    }
    let apps = adapters::parse_localconfig_launch_options(&bytes)
        .map_err(|_| "Could not parse Steam localconfig.vdf.".to_owned())?
        .unwrap_or_default();
    Ok(apps
        .get(app_id)
        .and_then(|v| v.as_deref())
        .is_some_and(has_gsa_run_in_command))
}

/// Enable `gsa-run` offline across a batch of `(app_id, localconfig_vdf)` Steam targets.
/// Refuses safely if Steam is running, groups updates per `localconfig.vdf`, locks once,
/// and preserves `.gsa-orig.bak` + rotated `.bak` backups.
pub fn enable_steam_bulk(targets: &[(&str, &Path)]) -> Result<SteamBulkOutcome, String> {
    let _ = ensure_persistent_gsa_run()?;
    let gsa_cmd = resolve_gsa_run_command();
    enable_steam_bulk_with_command(targets, &gsa_cmd)
}

pub(crate) fn enable_steam_bulk_with_command(
    targets: &[(&str, &Path)],
    gsa_cmd: &str,
) -> Result<SteamBulkOutcome, String> {
    let dummy = LauncherTarget::Steam {
        app_id: String::new(),
        localconfig_vdf: PathBuf::new(),
    };
    ensure_launcher_not_running(&dummy)?;

    let mut by_file: BTreeMap<&Path, Vec<&str>> = BTreeMap::new();
    for &(app_id, path) in targets {
        if !valid_steam_app_id(app_id) {
            return Err(format!("Invalid Steam app ID `{app_id}`."));
        }
        let list = by_file.entry(path).or_default();
        if !list.contains(&app_id) {
            list.push(app_id);
        }
    }

    let mut outcome = SteamBulkOutcome {
        modified_files: Vec::new(),
        backup_files: Vec::new(),
        updated_apps: 0,
        skipped_already_enabled: 0,
    };
    for (path, app_ids) in by_file {
        let mut updated_here = 0usize;
        let mut skipped_here = 0usize;
        let (already, backup) =
            update_file_pinned_with_limit(path, false, MAX_STEAM_LOCALCONFIG_BYTES, |existing| {
                let bytes = existing.ok_or("Steam localconfig.vdf was not found.")?;
                let mut current = std::str::from_utf8(bytes)
                    .map_err(|_| "Steam localconfig.vdf is not valid UTF-8.")?
                    .to_owned();
                let mut changed = false;
                for app_id in &app_ids {
                    if let Some(next) = patch_steam_localconfig_app_text(&current, app_id, |cur| {
                        insert_gsa_into_steam_launch_options(cur.unwrap_or(""), gsa_cmd)
                    })? {
                        current = next;
                        changed = true;
                        updated_here += 1;
                    } else {
                        skipped_here += 1;
                    }
                }
                if changed {
                    Ok(Some(current.into_bytes()))
                } else {
                    Ok(None)
                }
            })?;
        outcome.updated_apps += updated_here;
        outcome.skipped_already_enabled += skipped_here;
        if !already {
            outcome.modified_files.push(path.to_owned());
        }
        if let Some(bak) = backup {
            outcome.backup_files.push(bak);
        }
    }
    Ok(outcome)
}

enum OpenDirErr {
    Missing,
    Error(String),
}

fn open_dir_pinned(path: &Path, create: bool) -> Result<OwnedFd, OpenDirErr> {
    open_user_dir_pinned(path, &[], create).map_err(|err| match err {
        Errno::NOENT if !create => OpenDirErr::Missing,
        Errno::INVAL => OpenDirErr::Error("Invalid launcher config directory path.".into()),
        Errno::LOOP | Errno::NOTDIR => {
            OpenDirErr::Error("Refusing to follow symlink in launcher config path.".into())
        }
        other => OpenDirErr::Error(format!("Could not open launcher config folder: {other}")),
    })
}

fn read_optional_bytes_pinned(path: &Path) -> Result<Option<Vec<u8>>, String> {
    if !physical_syntax(path) {
        return Err("Invalid launcher config file path.".into());
    }
    let dir = path.parent().ok_or("Launcher config path has no parent.")?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Invalid launcher config filename.")?;
    let dir_fd = match open_dir_pinned(dir, false) {
        Ok(fd) => fd,
        Err(OpenDirErr::Missing) => return Ok(None),
        Err(OpenDirErr::Error(msg)) => return Err(msg),
    };
    let fd = match openat(
        &dir_fd,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::NOENT) => return Ok(None),
        Err(Errno::LOOP) => return Err("Refusing to read symlinked launcher config.".into()),
        Err(err) => return Err(format!("Could not open launcher config: {err}")),
    };
    let st = fstat(&fd).map_err(|e| format!("Could not stat launcher config: {e}"))?;
    if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
        return Err("Refusing to read non-regular launcher config.".into());
    }
    let mut buf = Vec::new();
    File::from(fd)
        .take(MAX_LAUNCHER_CONFIG_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Could not read launcher config: {e}"))?;
    if buf.len() as u64 > MAX_LAUNCHER_CONFIG_BYTES {
        return Err("Launcher config exceeds safety size limit.".into());
    }
    Ok(Some(buf))
}

fn read_proc_bounded(dir: &OwnedFd, name: &str) -> Option<Vec<u8>> {
    let fd = openat(
        dir,
        name,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::empty(),
    )
    .ok()?;
    let mut bytes = Vec::new();
    File::from(fd)
        .take(MAX_PROC_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= MAX_PROC_BYTES).then_some(bytes)
}

fn parse_proc_uid(status: &[u8]) -> Option<u32> {
    status
        .split(|&b| b == b'\n')
        .find(|line| line.starts_with(b"Uid:"))
        .and_then(|line| {
            line.split(|b| b.is_ascii_whitespace())
                .filter(|s| !s.is_empty())
                .nth(1)
        })
        .and_then(|s| std::str::from_utf8(s).ok())
        .and_then(|s| s.parse::<u32>().ok())
}

fn proc_is_exiting_or_kthread(stat: &[u8]) -> bool {
    let Some(end_paren) = stat.iter().rposition(|&b| b == b')') else {
        return false;
    };
    let rest = stat[end_paren + 1..].trim_ascii_start();
    let mut fields = rest
        .split(|b| b.is_ascii_whitespace())
        .filter(|s| !s.is_empty());
    let state = fields.next().and_then(|s| s.first().copied());
    if matches!(state, Some(b'Z' | b'X' | b'x')) {
        return true;
    }
    // Field 9 after comm (1-based: state=1, ppid=2, ..., flags=7)
    let flags = fields
        .nth(5)
        .and_then(|s| std::str::from_utf8(s).ok())
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    flags & PF_KTHREAD != 0
}

fn token_file_name(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    Path::new(trimmed).file_name().and_then(|n| n.to_str())
}

fn is_interpreter_or_wrapper(name: &str) -> bool {
    name == "env"
        || name == "flatpak"
        || name == "bwrap"
        || name.starts_with("python")
        || name.starts_with("electron")
        || name.starts_with("node")
}

fn matches_running_launcher(
    target: &LauncherTarget,
    comm: Option<&str>,
    exe_name: Option<&str>,
    cmdline_args: &[String],
) -> bool {
    let matches_name = |name: &str| -> bool {
        match target {
            LauncherTarget::Lutris { .. } => {
                matches!(name, "lutris" | "net.lutris.Lutris")
            }
            LauncherTarget::Heroic { .. } => {
                matches!(
                    name,
                    "heroic" | "heroic-bin" | "com.heroicgameslauncher.hgl"
                )
            }
            LauncherTarget::Faugus { .. } => {
                matches!(
                    name,
                    "faugus-launcher" | "faugus_launcher.py" | "io.github.Faugus.faugus-launcher"
                )
            }
            LauncherTarget::Steam { .. } => {
                matches!(
                    name,
                    "steam" | "steamwebhelper" | "steam.sh" | "com.valvesoftware.Steam"
                )
            }
        }
    };

    if comm.is_some_and(matches_name) || exe_name.is_some_and(matches_name) {
        return true;
    }
    let Some(arg0) = cmdline_args.first() else {
        return false;
    };
    let Some(arg0_name) = token_file_name(arg0) else {
        return false;
    };
    if matches_name(arg0_name) {
        return true;
    }
    if is_interpreter_or_wrapper(arg0_name) {
        for arg in cmdline_args.iter().skip(1).take(16) {
            if arg.starts_with('-') {
                continue;
            }
            if token_file_name(arg).is_some_and(matches_name) {
                return true;
            }
            if matches!(target, LauncherTarget::Heroic { .. })
                && arg.contains("/heroic/resources/app.asar")
            {
                return true;
            }
        }
    }
    false
}

/// Returns `Ok(true)` if Steam (`steam` or `steamwebhelper`) appears to be running for the
/// current user, `Ok(false)` if Steam is closed, or `Err(...)` if `/proc` cannot be inspected.
pub fn is_steam_running() -> Result<bool, String> {
    let dummy = LauncherTarget::Steam {
        app_id: String::new(),
        localconfig_vdf: PathBuf::new(),
    };
    let uid = rustix::process::getuid().as_raw();
    match check_launcher_not_running_in_proc(&dummy, Path::new("/proc"), uid, true) {
        Ok(()) => Ok(false),
        Err(msg) if msg.contains("currently running") => Ok(true),
        Err(msg) => Err(msg),
    }
}

/// Fail safely if the target launcher (`lutris`, `heroic`, `faugus-launcher`, or `steam`)
/// is running for the current user, preventing external config overwrites and races.
pub fn ensure_launcher_not_running(target: &LauncherTarget) -> Result<(), String> {
    let uid = rustix::process::getuid().as_raw();
    check_launcher_not_running_in_proc(target, Path::new("/proc"), uid, true)
}

fn check_launcher_not_running_in_proc(
    target: &LauncherTarget,
    proc_root: &Path,
    uid: u32,
    skip_self: bool,
) -> Result<(), String> {
    let root = match open(
        proc_root,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::NOENT) => return Ok(()),
        Err(err) => {
            return Err(format!(
                "Could not verify whether {} is running via /proc: {err}",
                target.launcher_name()
            ));
        }
    };
    let entries = match Dir::read_from(&root) {
        Ok(d) => d,
        Err(err) => {
            return Err(format!(
                "Could not list processes while checking {}: {err}",
                target.launcher_name()
            ));
        }
    };
    let self_pid = std::process::id();
    for (scanned, entry) in entries.enumerate() {
        if scanned >= MAX_PROC_SCAN_PIDS {
            break;
        }
        let Ok(entry) = entry else {
            continue;
        };
        let Some(pid_str) = entry.file_name().to_str().ok() else {
            continue;
        };
        let Ok(pid) = pid_str.parse::<u32>() else {
            continue;
        };
        if pid == 0 || (skip_self && pid == self_pid) {
            continue;
        }
        let Ok(pid_dir) = openat(
            &root,
            pid_str,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::empty(),
        ) else {
            continue;
        };
        let Some(status) = read_proc_bounded(&pid_dir, "status") else {
            continue;
        };
        if parse_proc_uid(&status) != Some(uid) {
            continue;
        }
        if let Some(stat) = read_proc_bounded(&pid_dir, "stat")
            && proc_is_exiting_or_kthread(&stat)
        {
            continue;
        }
        let comm = read_proc_bounded(&pid_dir, "comm").map(|bytes| {
            String::from_utf8_lossy(&bytes)
                .trim_end_matches(['\n', '\r', '\0'])
                .to_owned()
        });
        let exe_path = readlinkat(&pid_dir, "exe", Vec::new())
            .ok()
            .map(|c| PathBuf::from(std::ffi::OsString::from_vec(c.into_bytes())));
        let exe_name = exe_path
            .as_deref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str());
        let cmdline_args: Vec<String> = read_proc_bounded(&pid_dir, "cmdline")
            .map(|bytes| {
                bytes
                    .split(|&b| b == 0)
                    .filter(|s| !s.is_empty())
                    .take(64)
                    .map(|s| String::from_utf8_lossy(s).into_owned())
                    .collect()
            })
            .unwrap_or_default();

        if matches_running_launcher(target, comm.as_deref(), exe_name, &cmdline_args) {
            let name = target.launcher_name();
            return Err(format!(
                "{name} is currently running (PID {pid}). Close {name} before modifying its configuration so changes are not overwritten."
            ));
        }
    }
    Ok(())
}

fn preserve_file_mode(dir_fd: &OwnedFd, name: &str, mode: u32) {
    if let Ok(fd) = openat(
        dir_fd,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        let _ = fchmod(&fd, Mode::from_raw_mode(mode & 0o777));
    }
}

fn rotate_backup_ring(dir_fd: &OwnedFd, bak_name: &str) -> Result<(), String> {
    match statat(dir_fd, bak_name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(st) if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile => {
            return Err("Refusing to write backup over symlink or non-regular file.".into());
        }
        Ok(_) => {}
        Err(Errno::NOENT) => return Ok(()),
        Err(err) => return Err(format!("Could not inspect backup file: {err}")),
    }
    for slot in (1..BACKUP_RING_SLOTS).rev() {
        let src = format!("{bak_name}.{slot}");
        let dst = format!("{bak_name}.{}", slot + 1);
        match statat(dir_fd, &src, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(st) if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile => {
                return Err("Refusing to rotate symlinked backup file.".into());
            }
            Ok(_) => {
                match statat(dir_fd, &dst, AtFlags::SYMLINK_NOFOLLOW) {
                    Ok(st) if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile => {
                        return Err("Refusing to overwrite symlinked backup slot.".into());
                    }
                    Ok(_) | Err(Errno::NOENT) => {}
                    Err(err) => return Err(format!("Could not inspect backup slot: {err}")),
                }
                renameat(dir_fd, &src, dir_fd, &dst)
                    .map_err(|e| format!("Could not rotate backup file: {e}"))?;
            }
            Err(Errno::NOENT) => {}
            Err(err) => return Err(format!("Could not inspect backup slot: {err}")),
        }
    }
    let first_slot = format!("{bak_name}.1");
    match statat(dir_fd, &first_slot, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(st) if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile => {
            return Err("Refusing to overwrite symlinked backup slot.".into());
        }
        Ok(_) | Err(Errno::NOENT) => {}
        Err(err) => return Err(format!("Could not inspect backup slot: {err}")),
    }
    renameat(dir_fd, bak_name, dir_fd, &first_slot)
        .map_err(|e| format!("Could not rotate backup file: {e}"))?;
    Ok(())
}

fn write_backups_and_publish(
    dir_fd: &OwnedFd,
    dir: &Path,
    name: &str,
    prev: Option<&[u8]>,
    prev_mode: Option<u32>,
    new_bytes: &[u8],
) -> Result<Option<PathBuf>, String> {
    let backup = if let Some(prev_bytes) = prev {
        let orig_name = format!("{name}.gsa-orig.bak");
        match statat(dir_fd, &orig_name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(st) if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile => {
                return Err(
                    "Refusing to write original backup over symlink or non-regular file.".into(),
                );
            }
            Ok(_) => {}
            Err(Errno::NOENT) => {
                atomic::publish(dir_fd, &orig_name, prev_bytes, false).map_err(str::to_owned)?;
            }
            Err(err) => return Err(format!("Could not inspect original backup file: {err}")),
        }

        let bak_name = format!("{name}.bak");
        rotate_backup_ring(dir_fd, &bak_name)?;
        atomic::publish(dir_fd, &bak_name, prev_bytes, true).map_err(str::to_owned)?;
        Some(dir.join(bak_name))
    } else {
        None
    };

    atomic::publish(dir_fd, name, new_bytes, true).map_err(str::to_owned)?;
    if let Some(mode) = prev_mode {
        preserve_file_mode(dir_fd, name, mode);
    }
    Ok(backup)
}

fn update_file_pinned(
    path: &Path,
    create_missing: bool,
    transform: impl FnOnce(Option<&[u8]>) -> Result<Option<Vec<u8>>, String>,
) -> Result<(bool, Option<PathBuf>), String> {
    update_file_pinned_with_limit(path, create_missing, MAX_LAUNCHER_CONFIG_BYTES, transform)
}

/// Returns `(already_enabled, backup_file)`.
fn update_file_pinned_with_limit(
    path: &Path,
    create_missing: bool,
    max_bytes: u64,
    transform: impl FnOnce(Option<&[u8]>) -> Result<Option<Vec<u8>>, String>,
) -> Result<(bool, Option<PathBuf>), String> {
    if !physical_syntax(path) {
        return Err("Invalid launcher config file path.".into());
    }
    let dir = path.parent().ok_or("Launcher config path has no parent.")?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Invalid launcher config filename.")?;
    let dir_fd = open_dir_pinned(dir, create_missing).map_err(|err| match err {
        OpenDirErr::Missing => format!("Launcher config directory not found for {name}."),
        OpenDirErr::Error(msg) => msg,
    })?;
    flock(&dir_fd, FlockOperation::LockExclusive)
        .map_err(|e| format!("Could not lock launcher config directory: {e}"))?;

    let (existing_bytes, existing_mode) = match openat(
        &dir_fd,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => {
            let st = fstat(&fd).map_err(|e| format!("Could not stat launcher config: {e}"))?;
            if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
                return Err("Refusing to overwrite symlink or non-regular launcher config.".into());
            }
            let mode = st.st_mode & 0o777;
            let mut buf = Vec::new();
            File::from(fd)
                .take(max_bytes + 1)
                .read_to_end(&mut buf)
                .map_err(|e| format!("Could not read launcher config: {e}"))?;
            if buf.len() as u64 > max_bytes {
                return Err("Launcher config exceeds safety size limit.".into());
            }
            (Some(buf), Some(mode))
        }
        Err(Errno::NOENT) if create_missing => (None, None),
        Err(Errno::NOENT) => return Err(format!("Launcher config file not found: {name}")),
        Err(Errno::LOOP) => return Err("Refusing to overwrite symlinked launcher config.".into()),
        Err(err) => return Err(format!("Could not inspect launcher config: {err}")),
    };

    let Some(new_bytes) = transform(existing_bytes.as_deref())? else {
        return Ok((true, None));
    };
    if new_bytes.len() as u64 > max_bytes {
        return Err("Encoded launcher config exceeds safety size limit.".into());
    }

    let backup = write_backups_and_publish(
        &dir_fd,
        dir,
        name,
        existing_bytes.as_deref(),
        existing_mode,
        &new_bytes,
    )?;
    Ok((false, backup))
}

fn update_existing_file_pinned(
    path: &Path,
    transform: impl FnOnce(&[u8]) -> Result<Option<Vec<u8>>, String>,
) -> Result<(bool, Option<PathBuf>), String> {
    update_existing_file_pinned_with_limit(path, MAX_LAUNCHER_CONFIG_BYTES, transform)
}

/// Returns `(modified, backup_file)`. Missing directory/file returns `Ok((false, None))` cleanly.
fn update_existing_file_pinned_with_limit(
    path: &Path,
    max_bytes: u64,
    transform: impl FnOnce(&[u8]) -> Result<Option<Vec<u8>>, String>,
) -> Result<(bool, Option<PathBuf>), String> {
    if !physical_syntax(path) {
        return Err("Invalid launcher config file path.".into());
    }
    let dir = path.parent().ok_or("Launcher config path has no parent.")?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Invalid launcher config filename.")?;
    let dir_fd = match open_dir_pinned(dir, false) {
        Ok(fd) => fd,
        Err(OpenDirErr::Missing) => return Ok((false, None)),
        Err(OpenDirErr::Error(msg)) => return Err(msg),
    };
    flock(&dir_fd, FlockOperation::LockExclusive)
        .map_err(|e| format!("Could not lock launcher config directory: {e}"))?;

    let (existing_bytes, existing_mode) = match openat(
        &dir_fd,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => {
            let st = fstat(&fd).map_err(|e| format!("Could not stat launcher config: {e}"))?;
            if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
                return Err("Refusing to overwrite symlink or non-regular launcher config.".into());
            }
            let mode = st.st_mode & 0o777;
            let mut buf = Vec::new();
            File::from(fd)
                .take(max_bytes + 1)
                .read_to_end(&mut buf)
                .map_err(|e| format!("Could not read launcher config: {e}"))?;
            if buf.len() as u64 > max_bytes {
                return Err("Launcher config exceeds safety size limit.".into());
            }
            (buf, mode)
        }
        Err(Errno::NOENT) => return Ok((false, None)),
        Err(Errno::LOOP) => return Err("Refusing to overwrite symlinked launcher config.".into()),
        Err(err) => return Err(format!("Could not inspect launcher config: {err}")),
    };

    let Some(new_bytes) = transform(&existing_bytes)? else {
        return Ok((false, None));
    };
    if new_bytes.len() as u64 > max_bytes {
        return Err("Encoded launcher config exceeds safety size limit.".into());
    }

    let backup = write_backups_and_publish(
        &dir_fd,
        dir,
        name,
        Some(&existing_bytes),
        Some(existing_mode),
        &new_bytes,
    )?;
    Ok((true, backup))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn lutris_enables_per_game_and_global_preserves_existing_prefix_and_is_idempotent() {
        let tmp = tempfile::tempdir().unwrap();
        let game_yaml = tmp.path().join("games/cyberpunk-1700000000.yml");
        let system_yaml = tmp.path().join("system.yml");
        std::fs::create_dir_all(game_yaml.parent().unwrap()).unwrap();
        std::fs::write(
            &game_yaml,
            "game:\n  exe: /games/Cyberpunk/bin/Cyberpunk.exe\nsystem:\n  env:\n    FOO: '1'\n  prefix_command: gamemoderun\n",
        )
        .unwrap();

        let target = LauncherTarget::Lutris {
            game_yaml: game_yaml.clone(),
            system_yaml: system_yaml.clone(),
        };
        let out =
            enable_gsa_run_with_command(&target, LauncherWriteScope::PerGame, "gsa-run").unwrap();
        assert!(!out.already_enabled);
        assert!(out.backup_file.unwrap().exists());
        let saved = std::fs::read_to_string(&game_yaml).unwrap();
        assert!(
            saved.contains("prefix_command: 'gamemoderun gsa-run'"),
            "{saved}"
        );
        assert!(saved.contains("FOO: '1'"), "{saved}");

        // Second call is idempotent
        let out2 =
            enable_gsa_run_with_command(&target, LauncherWriteScope::PerGame, "gsa-run").unwrap();
        assert!(out2.already_enabled);

        // Global system.yml creation works when absent
        let out_g =
            enable_gsa_run_with_command(&target, LauncherWriteScope::Global, "gsa-run").unwrap();
        assert!(!out_g.already_enabled);
        let saved_g = std::fs::read_to_string(&system_yaml).unwrap();
        assert!(
            saved_g.contains("system:\n  prefix_command: gsa-run"),
            "{saved_g}"
        );

        // Inserting into system: that only has nested env: preserves 2-space indent and valid YAML
        let nested_yaml = tmp.path().join("games/nested.yml");
        std::fs::write(
            &nested_yaml,
            "game:\n  exe: /games/N/n.exe\nsystem:\n  env:\n    FOO: '1'\n",
        )
        .unwrap();
        let nested_target = LauncherTarget::Lutris {
            game_yaml: nested_yaml.clone(),
            system_yaml: system_yaml.clone(),
        };
        let out_nested =
            enable_gsa_run_with_command(&nested_target, LauncherWriteScope::PerGame, "gsa-run")
                .unwrap();
        assert!(!out_nested.already_enabled);
        let saved_nested = std::fs::read_to_string(&nested_yaml).unwrap();
        assert!(
            saved_nested.contains("system:\n  prefix_command: gsa-run\n  env:\n    FOO: '1'"),
            "{saved_nested}"
        );

        // system: {} flow mapping expands cleanly into a block mapping
        let empty_sys_yaml = tmp.path().join("games/empty_sys.yml");
        std::fs::write(&empty_sys_yaml, "game:\n  exe: /g/a.exe\nsystem: {}\n").unwrap();
        let empty_target = LauncherTarget::Lutris {
            game_yaml: empty_sys_yaml.clone(),
            system_yaml: system_yaml.clone(),
        };
        enable_gsa_run_with_command(&empty_target, LauncherWriteScope::PerGame, "gsa-run").unwrap();
        let saved_empty = std::fs::read_to_string(&empty_sys_yaml).unwrap();
        assert!(
            saved_empty.contains("system:\n  prefix_command: gsa-run\n"),
            "{saved_empty}"
        );

        // Symlinked YAML is rejected
        let decoy = tmp.path().join("decoy.yml");
        std::fs::write(&decoy, "system:\n").unwrap();
        std::fs::remove_file(&system_yaml).unwrap();
        symlink(&decoy, &system_yaml).unwrap();
        assert!(
            enable_gsa_run_with_command(&target, LauncherWriteScope::Global, "gsa-run").is_err()
        );
    }

    #[test]
    fn heroic_enables_per_game_seeding_global_wrappers_and_supports_global_mode() {
        let tmp = tempfile::tempdir().unwrap();
        let global_json = tmp.path().join("config.json");
        let game_json = tmp.path().join("GamesConfig/Sugar.json");
        std::fs::write(
            &global_json,
            r#"{"defaultSettings":{"wrapperOptions":[{"exe":"gamemoderun","args":""}]},"version":"v0"}"#,
        )
        .unwrap();

        let target = LauncherTarget::Heroic {
            local_id: "Sugar".into(),
            game_json: game_json.clone(),
            global_json: global_json.clone(),
        };
        let out =
            enable_gsa_run_with_command(&target, LauncherWriteScope::PerGame, "gsa-run").unwrap();
        assert!(!out.already_enabled);
        let doc: Value =
            serde_json::from_str(&std::fs::read_to_string(&game_json).unwrap()).unwrap();
        let wrappers = doc["Sugar"]["wrapperOptions"].as_array().unwrap();
        assert_eq!(wrappers.len(), 2);
        assert_eq!(wrappers[0]["exe"], "gamemoderun");
        assert_eq!(wrappers[1]["exe"], "gsa-run");

        // Idempotent
        assert!(
            enable_gsa_run_with_command(&target, LauncherWriteScope::PerGame, "gsa-run")
                .unwrap()
                .already_enabled
        );

        // Global mode appends to defaultSettings.wrapperOptions
        let out_g =
            enable_gsa_run_with_command(&target, LauncherWriteScope::Global, "gsa-run").unwrap();
        assert!(!out_g.already_enabled);
        assert!(out_g.backup_file.unwrap().exists());
        let gdoc: Value =
            serde_json::from_str(&std::fs::read_to_string(&global_json).unwrap()).unwrap();
        let gwrappers = gdoc["defaultSettings"]["wrapperOptions"]
            .as_array()
            .unwrap();
        assert_eq!(gwrappers.len(), 2);
        assert_eq!(gwrappers[1]["exe"], "gsa-run");
    }

    #[test]
    fn faugus_inserts_gsa_run_cleanly_preserving_bgmod_env_and_flags() {
        assert_eq!(
            insert_gsa_into_faugus_args("", "gsa-run").as_deref(),
            Some("gsa-run")
        );
        assert_eq!(
            insert_gsa_into_faugus_args("-dx11 -fullscreen", "gsa-run").as_deref(),
            Some("gsa-run -dx11 -fullscreen")
        );
        assert_eq!(
            insert_gsa_into_faugus_args("FOO=1 gamemoderun -dx11", "gsa-run").as_deref(),
            Some("FOO=1 gamemoderun gsa-run -dx11")
        );
        assert_eq!(
            insert_gsa_into_faugus_args("\"/opt/bgmod\" %command% -dx11", "gsa-run").as_deref(),
            Some("\"/opt/bgmod\" gsa-run %command% -dx11")
        );
        assert_eq!(
            insert_gsa_into_faugus_args("gsa-run -dx11", "gsa-run"),
            None
        );

        let tmp = tempfile::tempdir().unwrap();
        let games_json = tmp.path().join("games.json");
        std::fs::write(
            &games_json,
            r#"[{"gameid":"umu-42","title":"Test","path":"/games/T/t.exe","launch_arguments":"-dx11"}]"#,
        )
        .unwrap();
        let target = LauncherTarget::Faugus {
            local_id: "umu-42".into(),
            games_json: games_json.clone(),
        };
        let out =
            enable_gsa_run_with_command(&target, LauncherWriteScope::PerGame, "gsa-run").unwrap();
        assert!(!out.already_enabled);
        assert!(out.backup_file.unwrap().exists());
        let saved: Value =
            serde_json::from_str(&std::fs::read_to_string(&games_json).unwrap()).unwrap();
        assert_eq!(saved[0]["launch_arguments"], "gsa-run -dx11");
        assert!(
            enable_gsa_run_with_command(&target, LauncherWriteScope::PerGame, "gsa-run")
                .unwrap()
                .already_enabled
        );
    }

    #[test]
    fn lutris_disable_removes_token_and_empty_key_and_restores_backup() {
        let tmp = tempfile::tempdir().unwrap();
        let game_yaml = tmp.path().join("games/cyberpunk-1700000000.yml");
        let system_yaml = tmp.path().join("system.yml");
        std::fs::create_dir_all(game_yaml.parent().unwrap()).unwrap();
        let original_game = "game:\n  exe: /games/Cyberpunk/bin/Cyberpunk.exe\nsystem:\n  env:\n    FOO: '1'\n  prefix_command: gamemoderun\n";
        std::fs::write(&game_yaml, original_game).unwrap();

        let target = LauncherTarget::Lutris {
            game_yaml: game_yaml.clone(),
            system_yaml: system_yaml.clone(),
        };
        assert!(has_launcher_backup(&target, LauncherWriteScope::PerGame).is_none());

        enable_gsa_run_with_command(
            &target,
            LauncherWriteScope::PerGame,
            "/home/user/.local/bin/gsa-run",
        )
        .unwrap();
        let bak_path = has_launcher_backup(&target, LauncherWriteScope::PerGame).unwrap();
        assert_eq!(std::fs::read_to_string(&bak_path).unwrap(), original_game);

        // Disable preserves gamemoderun and creates backup of enabled state
        let dis = disable_gsa_run(&target, LauncherWriteScope::PerGame).unwrap();
        assert!(!dis.already_enabled);
        assert!(dis.backup_file.is_some());
        let after_dis = std::fs::read_to_string(&game_yaml).unwrap();
        assert!(
            after_dis.contains("prefix_command: gamemoderun"),
            "{after_dis}"
        );
        assert!(!after_dis.contains("gsa-run"), "{after_dis}");

        // Second disable is idempotent
        let dis2 = disable_gsa_run(&target, LauncherWriteScope::PerGame).unwrap();
        assert!(!dis2.already_enabled);
        assert!(dis2.backup_file.is_none());

        // When prefix_command only contained gsa-run, disable removes prefix_command key cleanly
        let solo_yaml = tmp.path().join("games/solo.yml");
        std::fs::write(&solo_yaml, "game:\n  exe: /g/a.exe\n").unwrap();
        let solo_target = LauncherTarget::Lutris {
            game_yaml: solo_yaml.clone(),
            system_yaml: system_yaml.clone(),
        };
        enable_gsa_run_with_command(&solo_target, LauncherWriteScope::PerGame, "gsa-run").unwrap();
        // Restoring .bak right after enable reverts to original exact bytes
        restore_launcher_backup(&solo_target, LauncherWriteScope::PerGame).unwrap();
        assert_eq!(
            std::fs::read_to_string(&solo_yaml).unwrap(),
            "game:\n  exe: /g/a.exe\n"
        );

        // Re-enable, then disable removes prefix_command key cleanly
        enable_gsa_run_with_command(&solo_target, LauncherWriteScope::PerGame, "gsa-run").unwrap();
        disable_gsa_run(&solo_target, LauncherWriteScope::PerGame).unwrap();
        let solo_after = std::fs::read_to_string(&solo_yaml).unwrap();
        assert!(!solo_after.contains("prefix_command"), "{solo_after}");
        assert!(formats::yaml(solo_after.as_bytes()).is_ok());

        // Restoring .bak after disable restores the enabled state prior to disable
        restore_launcher_backup(&solo_target, LauncherWriteScope::PerGame).unwrap();
        assert!(
            std::fs::read_to_string(&solo_yaml)
                .unwrap()
                .contains("prefix_command: gsa-run")
        );

        // Global disable removes gsa-run from system.yml
        enable_gsa_run_with_command(&target, LauncherWriteScope::Global, "gsa-run").unwrap();
        let dis_g = disable_gsa_run(&target, LauncherWriteScope::Global).unwrap();
        assert!(dis_g.backup_file.is_some());
        assert!(
            !std::fs::read_to_string(&system_yaml)
                .unwrap()
                .contains("prefix_command")
        );
    }

    #[test]
    fn heroic_disable_and_restore_backup_work_for_game_and_global() {
        let tmp = tempfile::tempdir().unwrap();
        let global_json = tmp.path().join("config.json");
        let game_json = tmp.path().join("GamesConfig/Sugar.json");
        let original_global = r#"{"defaultSettings":{"wrapperOptions":[{"exe":"gamemoderun","args":""}]},"version":"v0"}"#;
        std::fs::write(&global_json, original_global).unwrap();

        let target = LauncherTarget::Heroic {
            local_id: "Sugar".into(),
            game_json: game_json.clone(),
            global_json: global_json.clone(),
        };

        // Missing game_json -> disable is an idempotent no-op
        let no_op = disable_gsa_run(&target, LauncherWriteScope::PerGame).unwrap();
        assert!(no_op.backup_file.is_none());
        assert!(!game_json.exists());

        enable_gsa_run_with_command(
            &target,
            LauncherWriteScope::PerGame,
            "/tmp/target/debug/gsa-run",
        )
        .unwrap();
        let dis = disable_gsa_run(&target, LauncherWriteScope::PerGame).unwrap();
        assert!(dis.backup_file.is_some());
        let doc: Value =
            serde_json::from_str(&std::fs::read_to_string(&game_json).unwrap()).unwrap();
        let wrappers = doc["Sugar"]["wrapperOptions"].as_array().unwrap();
        assert_eq!(wrappers.len(), 1);
        assert_eq!(wrappers[0]["exe"], "gamemoderun");

        // Idempotent second call
        assert!(
            disable_gsa_run(&target, LauncherWriteScope::PerGame)
                .unwrap()
                .backup_file
                .is_none()
        );

        // Global enable + disable + restore
        enable_gsa_run_with_command(&target, LauncherWriteScope::Global, "gsa-run").unwrap();
        let dis_g = disable_gsa_run(&target, LauncherWriteScope::Global).unwrap();
        assert!(dis_g.backup_file.is_some());
        let gdoc: Value =
            serde_json::from_str(&std::fs::read_to_string(&global_json).unwrap()).unwrap();
        assert_eq!(
            gdoc["defaultSettings"]["wrapperOptions"]
                .as_array()
                .unwrap()
                .len(),
            1
        );

        // Restore global backup (which was written by disable_gsa_run, i.e., had gsa-run)
        restore_launcher_backup(&target, LauncherWriteScope::Global).unwrap();
        let restored: Value =
            serde_json::from_str(&std::fs::read_to_string(&global_json).unwrap()).unwrap();
        assert_eq!(
            restored["defaultSettings"]["wrapperOptions"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn faugus_disable_preserves_env_wrappers_and_quoted_tokens_and_rejects_bad_backups() {
        let tmp = tempfile::tempdir().unwrap();
        let games_json = tmp.path().join("games.json");
        let original = r#"[{"gameid":"umu-42","title":"Test","path":"/games/T/t.exe","launch_arguments":"\"/opt/bgmod\" FOO=\"bar baz\" %command% -dx11"}]"#;
        std::fs::write(&games_json, original).unwrap();
        let target = LauncherTarget::Faugus {
            local_id: "umu-42".into(),
            games_json: games_json.clone(),
        };

        enable_gsa_run_with_command(&target, LauncherWriteScope::PerGame, "/opt/gsa/bin/gsa-run")
            .unwrap();
        let enabled: Value =
            serde_json::from_str(&std::fs::read_to_string(&games_json).unwrap()).unwrap();
        assert_eq!(
            enabled[0]["launch_arguments"],
            "\"/opt/bgmod\" FOO=\"bar baz\" /opt/gsa/bin/gsa-run %command% -dx11"
        );

        let dis = disable_gsa_run(&target, LauncherWriteScope::PerGame).unwrap();
        assert!(dis.backup_file.is_some());
        let disabled: Value =
            serde_json::from_str(&std::fs::read_to_string(&games_json).unwrap()).unwrap();
        assert_eq!(
            disabled[0]["launch_arguments"],
            "\"/opt/bgmod\" FOO=\"bar baz\" %command% -dx11"
        );
        // Idempotent
        assert!(
            disable_gsa_run(&target, LauncherWriteScope::PerGame)
                .unwrap()
                .backup_file
                .is_none()
        );

        // Corrupt .bak must fail validation before touching target
        let bak = has_launcher_backup(&target, LauncherWriteScope::PerGame).unwrap();
        std::fs::write(&bak, "{not valid json").unwrap();
        assert!(restore_launcher_backup(&target, LauncherWriteScope::PerGame).is_err());
        // Symlinked .bak must be rejected by both has_launcher_backup and restore_launcher_backup
        let decoy = tmp.path().join("decoy.json");
        std::fs::write(&decoy, "[]").unwrap();
        std::fs::remove_file(&bak).unwrap();
        symlink(&decoy, &bak).unwrap();
        assert!(has_launcher_backup(&target, LauncherWriteScope::PerGame).is_none());
        assert!(restore_launcher_backup(&target, LauncherWriteScope::PerGame).is_err());
    }

    #[test]
    fn faugus_round_trip_preserves_quoted_whitespace_env_vars_without_percent_command() {
        let tmp = tempfile::tempdir().unwrap();
        let games_json = tmp.path().join("games.json");
        std::fs::write(
            &games_json,
            r#"[
  {"gameid":"umu-1","title":"One","path":"/games/1/g.exe","launch_arguments":"FOO=\"a b\" gamemoderun -dx11"},
  {"gameid":"umu-2","title":"Two","path":"/games/2/g.exe","launch_arguments":"PROTON_LOG_DIR=\"/tmp/My Logs\" -dx11"}
]"#,
        )
        .unwrap();

        let target1 = LauncherTarget::Faugus {
            local_id: "umu-1".into(),
            games_json: games_json.clone(),
        };
        let target2 = LauncherTarget::Faugus {
            local_id: "umu-2".into(),
            games_json: games_json.clone(),
        };

        enable_gsa_run_with_command(
            &target1,
            LauncherWriteScope::PerGame,
            "/opt/gsa/bin/gsa-run",
        )
        .unwrap();
        enable_gsa_run_with_command(
            &target2,
            LauncherWriteScope::PerGame,
            "/opt/gsa/bin/gsa-run",
        )
        .unwrap();

        let enabled: Value =
            serde_json::from_str(&std::fs::read_to_string(&games_json).unwrap()).unwrap();
        assert_eq!(
            enabled[0]["launch_arguments"],
            "FOO=\"a b\" gamemoderun /opt/gsa/bin/gsa-run -dx11"
        );
        assert_eq!(
            enabled[1]["launch_arguments"],
            "PROTON_LOG_DIR=\"/tmp/My Logs\" /opt/gsa/bin/gsa-run -dx11"
        );

        let dis1 = disable_gsa_run(&target1, LauncherWriteScope::PerGame).unwrap();
        assert!(dis1.backup_file.is_some());
        let dis2 = disable_gsa_run(&target2, LauncherWriteScope::PerGame).unwrap();
        assert!(dis2.backup_file.is_some());

        let disabled: Value =
            serde_json::from_str(&std::fs::read_to_string(&games_json).unwrap()).unwrap();
        assert_eq!(
            disabled[0]["launch_arguments"],
            "FOO=\"a b\" gamemoderun -dx11"
        );
        assert_eq!(
            disabled[1]["launch_arguments"],
            "PROTON_LOG_DIR=\"/tmp/My Logs\" -dx11"
        );
    }

    #[test]
    fn launcher_setup_allows_symlinked_user_base_such_as_var_home() {
        let tmp = tempfile::tempdir().unwrap();
        let real_home = tmp.path().join("var_home/deck");
        std::fs::create_dir_all(real_home.join(".config/lutris/games")).unwrap();
        let sym_home = tmp.path().join("home");
        symlink(tmp.path().join("var_home"), &sym_home).unwrap();

        let game_yaml = sym_home.join("deck/.config/lutris/games/demo.yml");
        let system_yaml = sym_home.join("deck/.config/lutris/system.yml");
        std::fs::write(&game_yaml, "game:\n  exe: /games/demo/game.exe\n").unwrap();

        let target = LauncherTarget::Lutris {
            game_yaml: game_yaml.clone(),
            system_yaml,
        };
        let out =
            enable_gsa_run_with_command(&target, LauncherWriteScope::PerGame, "gsa-run").unwrap();
        assert!(!out.already_enabled);
        assert!(
            std::fs::read_to_string(&game_yaml)
                .unwrap()
                .contains("prefix_command: gsa-run")
        );
    }

    #[test]
    fn proc_running_check_detects_lutris_heroic_and_faugus_without_false_positives() {
        use std::os::unix::fs::symlink;

        let tmp = tempfile::tempdir().unwrap();
        let proc_root = tmp.path();
        let uid = rustix::process::getuid().as_raw();

        let write_proc = |pid: u32,
                          proc_uid: u32,
                          state: &str,
                          comm: &str,
                          cmdline: &[u8],
                          exe: Option<&str>| {
            let pdir = proc_root.join(pid.to_string());
            std::fs::create_dir_all(&pdir).unwrap();
            std::fs::write(
                pdir.join("status"),
                format!("Uid:\t{proc_uid}\t{proc_uid}\t{proc_uid}\t{proc_uid}\n"),
            )
            .unwrap();
            let mut fields = vec!["0"; 22];
            fields[0] = state;
            fields[1] = "1";
            fields[6] = "0";
            std::fs::write(
                pdir.join("stat"),
                format!("{pid} ({comm}) {}", fields.join(" ")),
            )
            .unwrap();
            std::fs::write(pdir.join("comm"), format!("{comm}\n")).unwrap();
            std::fs::write(pdir.join("cmdline"), cmdline).unwrap();
            if let Some(exe_path) = exe {
                symlink(exe_path, pdir.join("exe")).unwrap();
            }
        };

        // Unrelated test runner with "lutris" in test filter arg must NOT trigger false positive.
        write_proc(
            100,
            uid,
            "S",
            "e2e_launchers",
            b"/tmp/target/debug/e2e_launchers\0--exact\0lutris_test\0",
            Some("/tmp/target/debug/e2e_launchers"),
        );
        // Zombie lutris or different-UID heroic must be ignored.
        write_proc(
            101,
            uid,
            "Z",
            "lutris",
            b"/usr/bin/lutris\0",
            Some("/usr/bin/lutris"),
        );
        write_proc(
            102,
            uid + 1,
            "S",
            "heroic",
            b"/usr/bin/heroic\0",
            Some("/usr/bin/heroic"),
        );

        let lutris_target = LauncherTarget::Lutris {
            game_yaml: tmp.path().join("g.yml"),
            system_yaml: tmp.path().join("s.yml"),
        };
        let heroic_target = LauncherTarget::Heroic {
            local_id: "Sugar".into(),
            game_json: tmp.path().join("Sugar.json"),
            global_json: tmp.path().join("config.json"),
        };
        let faugus_target = LauncherTarget::Faugus {
            local_id: "umu-1".into(),
            games_json: tmp.path().join("games.json"),
        };

        assert!(check_launcher_not_running_in_proc(&lutris_target, proc_root, uid, false).is_ok());
        assert!(check_launcher_not_running_in_proc(&heroic_target, proc_root, uid, false).is_ok());
        assert!(check_launcher_not_running_in_proc(&faugus_target, proc_root, uid, false).is_ok());

        // Live Python Lutris -> blocked
        write_proc(
            201,
            uid,
            "S",
            "python3",
            b"/usr/bin/python3\0/usr/bin/lutris\0",
            Some("/usr/bin/python3.13"),
        );
        let err_l =
            check_launcher_not_running_in_proc(&lutris_target, proc_root, uid, false).unwrap_err();
        assert!(err_l.contains("Lutris") && err_l.contains("201"), "{err_l}");
        assert!(check_launcher_not_running_in_proc(&heroic_target, proc_root, uid, false).is_ok());

        // Live Electron Heroic -> blocked
        write_proc(
            202,
            uid,
            "S",
            "heroic",
            b"/opt/Heroic/heroic\0--no-sandbox\0",
            Some("/opt/Heroic/heroic"),
        );
        let err_h =
            check_launcher_not_running_in_proc(&heroic_target, proc_root, uid, false).unwrap_err();
        assert!(err_h.contains("Heroic") && err_h.contains("202"), "{err_h}");

        // Live Faugus -> blocked
        write_proc(
            203,
            uid,
            "S",
            "faugus-launcher",
            b"python3\0/usr/bin/faugus-launcher\0",
            Some("/usr/bin/python3"),
        );
        let err_f =
            check_launcher_not_running_in_proc(&faugus_target, proc_root, uid, false).unwrap_err();
        assert!(err_f.contains("Faugus") && err_f.contains("203"), "{err_f}");
    }

    #[test]
    fn immutable_gsa_orig_bak_ring_rotation_and_mode_preservation() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().unwrap();
        let games_json = tmp.path().join("games.json");
        let original = r#"[
  {
    "title": "Zebra",
    "gameid": "umu-1",
    "launch_arguments": "-dx11"
  },
  {
    "title": "Alpha",
    "gameid": "umu-2",
    "launch_arguments": "-vulkan"
  }
]
"#;
        std::fs::write(&games_json, original).unwrap();
        std::fs::set_permissions(&games_json, std::fs::Permissions::from_mode(0o644)).unwrap();

        let target1 = LauncherTarget::Faugus {
            local_id: "umu-1".into(),
            games_json: games_json.clone(),
        };
        let target2 = LauncherTarget::Faugus {
            local_id: "umu-2".into(),
            games_json: games_json.clone(),
        };

        // Edit 1 (enable game 1) creates .gsa-orig.bak and .bak, preserves 0o644 mode, and preserves JSON key order.
        enable_gsa_run_with_command(&target1, LauncherWriteScope::PerGame, "gsa-run").unwrap();
        let orig_bak = has_original_launcher_backup(&target1, LauncherWriteScope::PerGame).unwrap();
        assert_eq!(std::fs::read_to_string(&orig_bak).unwrap(), original);
        assert_eq!(
            std::fs::metadata(&games_json).unwrap().permissions().mode() & 0o777,
            0o644
        );
        let after_e1 = std::fs::read_to_string(&games_json).unwrap();
        let title_pos = after_e1.find("\"title\"").unwrap();
        let gameid_pos = after_e1.find("\"gameid\"").unwrap();
        let args_pos = after_e1.find("\"launch_arguments\"").unwrap();
        assert!(
            title_pos < gameid_pos && gameid_pos < args_pos,
            "JSON key order was not preserved:\n{after_e1}"
        );

        // Edit 2 (enable game 2) and Edit 3 (disable game 1) rotate .bak -> .bak.1 -> .bak.2
        // while keeping .gsa-orig.bak untouched!
        enable_gsa_run_with_command(&target2, LauncherWriteScope::PerGame, "gsa-run").unwrap();
        disable_gsa_run(&target1, LauncherWriteScope::PerGame).unwrap();
        disable_gsa_run(&target2, LauncherWriteScope::PerGame).unwrap();

        assert_eq!(std::fs::read_to_string(&orig_bak).unwrap(), original);
        assert!(tmp.path().join("games.json.bak").is_file());
        assert!(tmp.path().join("games.json.bak.1").is_file());
        assert!(tmp.path().join("games.json.bak.2").is_file());
        assert!(tmp.path().join("games.json.bak.3").is_file());

        // Restoring original backup restores the exact pre-GSA JSON and preserves mode.
        restore_original_launcher_backup(&target1, LauncherWriteScope::PerGame).unwrap();
        assert_eq!(std::fs::read_to_string(&games_json).unwrap(), original);
        assert_eq!(
            std::fs::metadata(&games_json).unwrap().permissions().mode() & 0o777,
            0o644
        );
    }

    #[test]
    fn disable_heroic_game_removes_empty_wrapper_options_and_preserves_key_order() {
        let tmp = tempfile::tempdir().unwrap();
        let global_json = tmp.path().join("config.json");
        let game_json = tmp.path().join("GamesConfig/OrderApp.json");
        std::fs::create_dir_all(game_json.parent().unwrap()).unwrap();

        std::fs::write(
            &global_json,
            r#"{
  "version": "v0",
  "defaultSettings": {}
}
"#,
        )
        .unwrap();
        std::fs::write(
            &game_json,
            r#"{
  "OrderApp": {
    "wineVersion": "proton",
    "autoInstallDxvk": true
  },
  "version": "v0"
}
"#,
        )
        .unwrap();

        let target = LauncherTarget::Heroic {
            local_id: "OrderApp".into(),
            game_json: game_json.clone(),
            global_json,
        };
        enable_gsa_run_with_command(&target, LauncherWriteScope::PerGame, "gsa-run").unwrap();
        let enabled_text = std::fs::read_to_string(&game_json).unwrap();
        assert!(enabled_text.contains("\"wrapperOptions\""));
        assert!(
            enabled_text.find("\"OrderApp\"").unwrap() < enabled_text.find("\"version\"").unwrap()
        );

        disable_gsa_run(&target, LauncherWriteScope::PerGame).unwrap();
        let disabled: Value =
            serde_json::from_str(&std::fs::read_to_string(&game_json).unwrap()).unwrap();
        assert!(
            disabled["OrderApp"].get("wrapperOptions").is_none(),
            "empty wrapperOptions must be removed so Heroic global wrappers are not silenced: {disabled}"
        );
    }

    #[test]
    fn lutris_yaml_patcher_handles_comments_flow_mappings_and_block_scalars() {
        // 1. Inline comments preserved on both enable and disable.
        let commented = concat!(
            "game:\n",
            "  exe: /games/Test/game.exe # main binary\n",
            "system: # system section comment\n",
            "  prefix_command: gamemoderun # keep gamemode\n",
        );
        let (patched, changed) = patch_lutris_prefix_command(commented, "gsa-run").unwrap();
        assert!(changed);
        assert!(
            patched.contains("prefix_command: 'gamemoderun gsa-run' # keep gamemode"),
            "{patched}"
        );
        assert!(
            patched.contains("system: # system section comment"),
            "{patched}"
        );
        assert!(formats::yaml(patched.as_bytes()).is_ok(), "{patched}");

        let (unpatched, changed2) = unpatch_lutris_prefix_command(&patched).unwrap();
        assert!(changed2);
        assert!(
            unpatched.contains("prefix_command: gamemoderun # keep gamemode"),
            "{unpatched}"
        );
        assert!(formats::yaml(unpatched.as_bytes()).is_ok(), "{unpatched}");

        // 2. Non-empty flow mapping system: {...} expands cleanly without duplicate `system:` key.
        let flow = "game:\n  exe: /games/T/t.exe\nsystem: {disable_runtime: true, env: {FOO: '1'}} # flow\n";
        let (flow_patched, changed3) = patch_lutris_prefix_command(flow, "gsa-run").unwrap();
        assert!(changed3);
        assert_eq!(
            flow_patched.matches("\nsystem:").count(),
            1,
            "{flow_patched}"
        );
        assert!(
            flow_patched.contains("prefix_command: gsa-run"),
            "{flow_patched}"
        );
        assert!(
            flow_patched.contains("disable_runtime: true"),
            "{flow_patched}"
        );
        assert!(
            formats::yaml(flow_patched.as_bytes()).is_ok(),
            "{flow_patched}"
        );

        let (flow_unpatched, changed4) = unpatch_lutris_prefix_command(&flow_patched).unwrap();
        assert!(changed4);
        assert!(
            !flow_unpatched.contains("prefix_command"),
            "{flow_unpatched}"
        );
        assert!(
            formats::yaml(flow_unpatched.as_bytes()).is_ok(),
            "{flow_unpatched}"
        );

        // 3. Block scalars inside game: and system: are not misparsed as keys.
        let with_scalar = concat!(
            "game:\n",
            "  notes: |\n",
            "    system:\n",
            "      prefix_command: fake\n",
            "  exe: /games/B/b.exe\n",
            "system:\n",
            "  notes: >-\n",
            "    prefix_command: fake2\n",
            "  prefix_command: gamemoderun\n",
        );
        let (scalar_patched, changed5) =
            patch_lutris_prefix_command(with_scalar, "gsa-run").unwrap();
        assert!(changed5);
        assert!(
            scalar_patched.contains("prefix_command: fake\n"),
            "{scalar_patched}"
        );
        assert!(
            scalar_patched.contains("prefix_command: fake2\n"),
            "{scalar_patched}"
        );
        assert!(
            scalar_patched.contains("  prefix_command: 'gamemoderun gsa-run'\n"),
            "{scalar_patched}"
        );
    }

    #[test]
    fn remove_gsa_strips_flags_and_faugus_uses_token_spans_for_percent_command() {
        assert_eq!(
            remove_gsa_from_command("gsa-run --game steam-native-730-abcd -- -dx11").as_deref(),
            Some("-dx11")
        );
        assert_eq!(
            remove_gsa_from_command(
                "gamemoderun /home/u/.local/bin/gsa-run --strict --game=id1 -- mangohud -novid"
            )
            .as_deref(),
            Some("gamemoderun mangohud -novid")
        );
        assert_eq!(
            remove_gsa_from_command("gsa-run --global-only --dry-run --").as_deref(),
            Some("")
        );

        // Quoted %command% inside an env var value must NOT be split!
        assert_eq!(
            insert_gsa_into_faugus_args("NOTE=\"contains %command% text\" -dx11", "gsa-run")
                .as_deref(),
            Some("NOTE=\"contains %command% text\" gsa-run -dx11")
        );
        assert_eq!(
            insert_gsa_into_faugus_args("NOTE=\"contains %command%\" %command% -dx11", "gsa-run")
                .as_deref(),
            Some("NOTE=\"contains %command%\" gsa-run %command% -dx11")
        );
    }

    #[test]
    fn steam_localconfig_preserves_formatting_comments_and_backups() {
        let dir = tempfile::tempdir().unwrap();
        let config_dir = dir.path().join("userdata/1001/config");
        std::fs::create_dir_all(&config_dir).unwrap();
        let vdf_path = config_dir.join("localconfig.vdf");
        let original = concat!(
            "\"UserLocalConfigStore\"\n",
            "{\n",
            "\t// User comment preserved verbatim\n",
            "\t\"Software\"\n",
            "\t{\n",
            "\t\t\"Valve\"\n",
            "\t\t{\n",
            "\t\t\t\"Steam\"\n",
            "\t\t\t{\n",
            "\t\t\t\t\"apps\"\n",
            "\t\t\t\t{\n",
            "\t\t\t\t\t\"730\"\n",
            "\t\t\t\t\t{\n",
            "\t\t\t\t\t\t\"LastPlayed\"\t\t\"1700000000\"\n",
            "\t\t\t\t\t\t\"LaunchOptions\"\t\t\"MANGOHUD=1 gamemoderun %command% -novid\"\n",
            "\t\t\t\t\t\t\"cloud\" [$LINUX]\n",
            "\t\t\t\t\t\t{\n",
            "\t\t\t\t\t\t\t\"enabled\"\t\t\"1\"\n",
            "\t\t\t\t\t\t}\n",
            "\t\t\t\t\t}\n",
            "\t\t\t\t\t\"1091500\"\n",
            "\t\t\t\t\t{\n",
            "\t\t\t\t\t\t\"LastPlayed\"\t\t\"1700000100\"\n",
            "\t\t\t\t\t}\n",
            "\t\t\t\t}\n",
            "\t\t\t}\n",
            "\t\t}\n",
            "\t}\n",
            "}\n",
        );
        std::fs::write(&vdf_path, original).unwrap();

        let target_730 = LauncherTarget::Steam {
            app_id: "730".into(),
            localconfig_vdf: vdf_path.clone(),
        };
        assert!(!is_gsa_run_enabled_for_steam_app(&vdf_path, "730").unwrap());
        assert!(!is_gsa_run_enabled_for_steam_app(&vdf_path, "2358720").unwrap());

        let bulk = enable_steam_bulk_with_command(
            &[
                ("730", vdf_path.as_path()),
                ("1091500", vdf_path.as_path()),
                ("2358720", vdf_path.as_path()),
            ],
            "/home/user/.local/bin/gsa-run",
        )
        .unwrap();
        assert_eq!(bulk.updated_apps, 3);
        assert_eq!(bulk.skipped_already_enabled, 0);
        assert_eq!(bulk.modified_files, vec![vdf_path.clone()]);

        let updated = std::fs::read_to_string(&vdf_path).unwrap();
        assert!(updated.contains("// User comment preserved verbatim"));
        assert!(updated.contains("\"cloud\" [$LINUX]"));
        assert!(updated.contains(
            "\"LaunchOptions\"\t\t\"MANGOHUD=1 gamemoderun /home/user/.local/bin/gsa-run %command% -novid\""
        ));
        assert!(
            updated.contains("\"LaunchOptions\"\t\t\"/home/user/.local/bin/gsa-run %command%\"")
        );
        assert!(is_gsa_run_enabled_for_steam_app(&vdf_path, "730").unwrap());
        assert!(is_gsa_run_enabled_for_steam_app(&vdf_path, "1091500").unwrap());
        assert!(is_gsa_run_enabled_for_steam_app(&vdf_path, "2358720").unwrap());

        // Parsed VDF structure stays valid
        let parsed = adapters::parse_localconfig_launch_options(updated.as_bytes())
            .unwrap()
            .unwrap();
        assert_eq!(
            parsed.get("730").and_then(|v| v.as_deref()),
            Some("MANGOHUD=1 gamemoderun /home/user/.local/bin/gsa-run %command% -novid")
        );
        assert_eq!(
            parsed.get("1091500").and_then(|v| v.as_deref()),
            Some("/home/user/.local/bin/gsa-run %command%")
        );
        assert_eq!(
            parsed.get("2358720").and_then(|v| v.as_deref()),
            Some("/home/user/.local/bin/gsa-run %command%")
        );

        // Idempotent second bulk call leaves immutable .gsa-orig.bak untouched and skips all 3
        let second = enable_steam_bulk_with_command(
            &[
                ("730", vdf_path.as_path()),
                ("1091500", vdf_path.as_path()),
                ("2358720", vdf_path.as_path()),
            ],
            "/home/user/.local/bin/gsa-run",
        )
        .unwrap();
        assert_eq!(second.updated_apps, 0);
        assert_eq!(second.skipped_already_enabled, 3);
        assert_eq!(
            std::fs::read_to_string(config_dir.join("localconfig.vdf.gsa-orig.bak")).unwrap(),
            original
        );

        // Disable removes gsa-run cleanly without disturbing sibling options
        let dis = disable_steam(&vdf_path, "730").unwrap();
        assert!(dis.backup_file.is_some());
        let after_dis = std::fs::read_to_string(&vdf_path).unwrap();
        assert!(
            after_dis.contains("\"LaunchOptions\"\t\t\"MANGOHUD=1 gamemoderun %command% -novid\"")
        );
        assert!(!is_gsa_run_enabled_for_steam_app(&vdf_path, "730").unwrap());

        // Restore original immutable backup recovers initial byte-for-byte contents
        restore_original_launcher_backup(&target_730, LauncherWriteScope::PerGame).unwrap();
        assert_eq!(std::fs::read_to_string(&vdf_path).unwrap(), original);
    }

    #[test]
    fn steam_running_check_blocks_steam_and_steamwebhelper_in_fake_proc() {
        let dir = tempfile::tempdir().unwrap();
        let proc_root = dir.path();
        let uid = rustix::process::getuid().as_raw();
        let pid_dir = proc_root.join("424242");
        std::fs::create_dir_all(&pid_dir).unwrap();
        std::fs::write(
            pid_dir.join("status"),
            format!("Name:\tsteamwebhelper\nUid:\t{uid}\t{uid}\t{uid}\t{uid}\n"),
        )
        .unwrap();
        std::fs::write(
            pid_dir.join("stat"),
            "424242 (steamwebhelper) S 1 1 1 0 -1 0\n",
        )
        .unwrap();
        std::fs::write(pid_dir.join("comm"), "steamwebhelper\n").unwrap();
        std::fs::write(
            pid_dir.join("cmdline"),
            b"/home/user/.local/share/Steam/ubuntu12_64/steamwebhelper\0",
        )
        .unwrap();

        let target = LauncherTarget::Steam {
            app_id: "730".into(),
            localconfig_vdf: dir.path().join("localconfig.vdf"),
        };
        let err = check_launcher_not_running_in_proc(&target, proc_root, uid, true).unwrap_err();
        assert!(err.contains("currently running"));
        assert!(err.contains("Steam"));
    }

    #[test]
    fn steam_localconfig_bom_prefixed_parses_patches_and_preserves_bom() {
        let dir = tempfile::tempdir().unwrap();
        let config_dir = dir.path().join("userdata/1001/config");
        std::fs::create_dir_all(&config_dir).unwrap();
        let vdf_path = config_dir.join("localconfig.vdf");
        let original = concat!(
            "\u{FEFF}",
            "\"UserLocalConfigStore\"\n",
            "{\n",
            "\t\"Software\"\n",
            "\t{\n",
            "\t\t\"Valve\"\n",
            "\t\t{\n",
            "\t\t\t\"Steam\"\n",
            "\t\t\t{\n",
            "\t\t\t\t\"apps\"\n",
            "\t\t\t\t{\n",
            "\t\t\t\t\t\"730\"\n",
            "\t\t\t\t\t{\n",
            "\t\t\t\t\t\t\"LastPlayed\"\t\t\"1700000000\"\n",
            "\t\t\t\t\t}\n",
            "\t\t\t\t}\n",
            "\t\t\t}\n",
            "\t\t}\n",
            "\t}\n",
            "}\n",
        );
        std::fs::write(&vdf_path, original.as_bytes()).unwrap();

        // VdfCursor & root finder parse past leading UTF-8 BOM cleanly.
        assert!(find_vdf_root_store_and_steam(original).is_ok());

        let bulk = enable_steam_bulk_with_command(&[("730", vdf_path.as_path())], "gsa-run")
            .expect("BOM-prefixed localconfig.vdf should patch without error");
        assert_eq!(bulk.updated_apps, 1);

        let enabled_bytes = std::fs::read(&vdf_path).unwrap();
        assert!(
            enabled_bytes.starts_with(&[0xEF, 0xBB, 0xBF]),
            "leading UTF-8 BOM must be preserved on output"
        );
        let enabled_str = std::str::from_utf8(&enabled_bytes).unwrap();
        assert!(enabled_str.contains("\"LaunchOptions\"\t\t\"gsa-run %command%\""));
        assert!(is_gsa_run_enabled_for_steam_app(&vdf_path, "730").unwrap());

        // Disable also works on BOM-prefixed file and preserves leading BOM.
        let dis = disable_steam(&vdf_path, "730").unwrap();
        assert!(dis.backup_file.is_some());
        let disabled_bytes = std::fs::read(&vdf_path).unwrap();
        assert!(
            disabled_bytes.starts_with(&[0xEF, 0xBB, 0xBF]),
            "leading UTF-8 BOM must remain preserved after disable"
        );
        assert!(!is_gsa_run_enabled_for_steam_app(&vdf_path, "730").unwrap());
    }
}
