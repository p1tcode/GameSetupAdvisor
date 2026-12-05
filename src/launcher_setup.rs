//! Opt-in, atomic, reversible `gsa-run` wrapper enablement for Lutris, Heroic, and Faugus.
//!
//! Steam remains strictly manual (`gsa-run %command%`) because Steam caches `localconfig.vdf`
//! in memory and overwrites external disk edits on exit.
//!
//! All writes are pinned with `O_NOFOLLOW`, directory-locked with `flock`, backed up to
//! `<file>.bak`, validated before publish, and strictly user-initiated from the Apply dialog.
use crate::{
    collection::formats,
    guard::physical_syntax,
    launch,
    launch_profile::{display_compact_path, resolve_gsa_run_command},
    storage::atomic,
};
use rustix::{
    fd::OwnedFd,
    fs::{
        AtFlags, CWD, FileType, FlockOperation, Mode, OFlags, flock, fstat, mkdirat, openat, statat,
    },
    io::Errno,
};
use serde_json::{Map, Value, json};
use std::{
    fs::File,
    io::Read,
    path::{Component, Path, PathBuf},
};

const MAX_LAUNCHER_CONFIG_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LauncherWriteScope {
    PerGame,
    Global,
}

/// Private local file target for enabling `gsa-run` in Lutris, Heroic, or Faugus.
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
}

impl LauncherTarget {
    pub const fn launcher_name(&self) -> &'static str {
        match self {
            Self::Lutris { .. } => "Lutris",
            Self::Heroic { .. } => "Heroic",
            Self::Faugus { .. } => "Faugus",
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
        }
    }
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
    }
}

/// Enable `gsa-run` in the target launcher config atomically with a `.bak` backup.
pub fn enable_gsa_run(
    target: &LauncherTarget,
    scope: LauncherWriteScope,
) -> Result<LauncherSetupOutcome, String> {
    let gsa_cmd = resolve_gsa_run_command();
    enable_gsa_run_with_command(target, scope, &gsa_cmd)
}

pub(crate) fn enable_gsa_run_with_command(
    target: &LauncherTarget,
    scope: LauncherWriteScope,
    gsa_cmd: &str,
) -> Result<LauncherSetupOutcome, String> {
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

fn patch_lutris_prefix_command(text: &str, gsa_cmd: &str) -> Result<(String, bool), String> {
    let had_trailing_newline = text.ends_with('\n') || text.is_empty();
    let mut lines: Vec<String> = if text.is_empty() {
        Vec::new()
    } else {
        text.lines().map(str::to_owned).collect()
    };

    let mut system_line: Option<usize> = None;
    let mut system_end: usize = lines.len();
    let mut prefix_line: Option<usize> = None;
    let mut child_indent: Option<usize> = None;

    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start_matches(' ').len();
        if let Some(sys_idx) = system_line {
            if indent == 0 {
                system_end = idx;
                break;
            }
            if idx > sys_idx && child_indent.is_none() && indent > 0 {
                child_indent = Some(indent);
            }
            if Some(indent) == child_indent
                && let Some((key, _)) = trimmed.split_once(':')
                && key.trim() == "prefix_command"
            {
                prefix_line = Some(idx);
                break;
            }
        } else if indent == 0 && (trimmed == "system:" || trimmed == "system: {}") {
            system_line = Some(idx);
        }
    }

    if let Some(p_idx) = prefix_line {
        let line = &lines[p_idx];
        let indent_len = line.len() - line.trim_start_matches(' ').len();
        let indent = &line[..indent_len];
        let raw_val = line.split_once(':').map(|(_, v)| v.trim()).unwrap_or("");
        let existing = if raw_val.is_empty() || matches!(raw_val, "null" | "~" | "''" | "\"\"") {
            String::new()
        } else {
            unquote_yaml_scalar(raw_val)
        };
        if has_gsa_run_in_command(&existing) {
            return Ok((text.to_owned(), false));
        }
        let combined = if existing.is_empty() {
            gsa_cmd.to_owned()
        } else {
            format!("{existing} {gsa_cmd}")
        };
        lines[p_idx] = format!("{indent}prefix_command: {}", quote_yaml_scalar(&combined));
    } else if let Some(sys_idx) = system_line {
        if lines[sys_idx].trim() == "system: {}" {
            lines[sys_idx] = "system:".into();
        }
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

    let mut out = lines.join("\n");
    if had_trailing_newline {
        out.push('\n');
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

fn insert_gsa_into_faugus_args(existing: &str, gsa_cmd: &str) -> Option<String> {
    let trimmed = existing.trim();
    if trimmed.is_empty() {
        return Some(gsa_cmd.to_owned());
    }
    if has_gsa_run_in_command(trimmed) {
        return None;
    }
    if let Some(pos) = trimmed.find("%command%") {
        let before = trimmed[..pos].trim_end();
        let after = &trimmed[pos..];
        return Some(if before.is_empty() {
            format!("{gsa_cmd} {after}")
        } else {
            format!("{before} {gsa_cmd} {after}")
        });
    }
    // Without %command%, place gsa-run after any leading KEY=VAL env assignments or known
    // wrappers, and before trailing game flags (e.g. `-dx11`).
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    let mut insert_at = 0usize;
    let mut assignments_allowed = true;
    while insert_at < parts.len() {
        let word = parts[insert_at];
        if assignments_allowed
            && word.split_once('=').is_some_and(|(k, _)| {
                !k.is_empty()
                    && !k.as_bytes()[0].is_ascii_digit()
                    && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            })
        {
            insert_at += 1;
            continue;
        }
        if matches!(
            word,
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
        ) || word.ends_with("/bgmod")
            || word.ends_with("/fgmod")
            || word == "bgmod"
            || word == "fgmod"
        {
            assignments_allowed = matches!(word, "env" | "/usr/bin/env");
            insert_at += 1;
            if parts.get(insert_at) == Some(&"--") || parts.get(insert_at) == Some(&"--dlsym") {
                insert_at += 1;
            }
            continue;
        }
        break;
    }
    let mut out = Vec::with_capacity(parts.len() + 1);
    out.extend_from_slice(&parts[..insert_at]);
    out.push(gsa_cmd);
    out.extend_from_slice(&parts[insert_at..]);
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

enum OpenDirErr {
    Missing,
    Error(String),
}

fn open_dir_pinned(path: &Path, create: bool) -> Result<OwnedFd, OpenDirErr> {
    if !physical_syntax(path) {
        return Err(OpenDirErr::Error(
            "Invalid launcher config directory path.".into(),
        ));
    }
    let mut dir_fd = openat(
        CWD,
        "/",
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|e| OpenDirErr::Error(format!("Could not open filesystem root: {e}")))?;

    for comp in path.components() {
        let Component::Normal(segment) = comp else {
            continue;
        };
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        match openat(&dir_fd, segment, flags, Mode::empty()) {
            Ok(next) => dir_fd = next,
            Err(Errno::NOENT) if !create => return Err(OpenDirErr::Missing),
            Err(Errno::NOENT) => {
                match mkdirat(&dir_fd, segment, Mode::RUSR | Mode::WUSR | Mode::XUSR) {
                    Ok(()) | Err(Errno::EXIST) => {}
                    Err(err) => {
                        return Err(OpenDirErr::Error(format!(
                            "Could not create launcher config folder: {err}"
                        )));
                    }
                }
                dir_fd = openat(&dir_fd, segment, flags, Mode::empty()).map_err(|err| {
                    if matches!(err, Errno::LOOP | Errno::NOTDIR) {
                        OpenDirErr::Error(
                            "Refusing to follow symlink in launcher config path.".into(),
                        )
                    } else {
                        OpenDirErr::Error(format!("Could not open launcher config folder: {err}"))
                    }
                })?;
            }
            Err(Errno::LOOP | Errno::NOTDIR) => {
                return Err(OpenDirErr::Error(
                    "Refusing to follow symlink in launcher config path.".into(),
                ));
            }
            Err(err) => {
                return Err(OpenDirErr::Error(format!(
                    "Could not open launcher config folder: {err}"
                )));
            }
        }
    }
    Ok(dir_fd)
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

/// Returns `(already_enabled, backup_file)`.
fn update_file_pinned(
    path: &Path,
    create_missing: bool,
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

    let existing_bytes = match openat(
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
            let mut buf = Vec::new();
            File::from(fd)
                .take(MAX_LAUNCHER_CONFIG_BYTES + 1)
                .read_to_end(&mut buf)
                .map_err(|e| format!("Could not read launcher config: {e}"))?;
            if buf.len() as u64 > MAX_LAUNCHER_CONFIG_BYTES {
                return Err("Launcher config exceeds safety size limit.".into());
            }
            Some(buf)
        }
        Err(Errno::NOENT) if create_missing => None,
        Err(Errno::NOENT) => return Err(format!("Launcher config file not found: {name}")),
        Err(Errno::LOOP) => return Err("Refusing to overwrite symlinked launcher config.".into()),
        Err(err) => return Err(format!("Could not inspect launcher config: {err}")),
    };

    let Some(new_bytes) = transform(existing_bytes.as_deref())? else {
        return Ok((true, None));
    };
    if new_bytes.len() as u64 > MAX_LAUNCHER_CONFIG_BYTES {
        return Err("Encoded launcher config exceeds safety size limit.".into());
    }

    let backup = if let Some(prev) = existing_bytes {
        let bak_name = format!("{name}.bak");
        match statat(&dir_fd, &bak_name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(st) if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile => {
                return Err("Refusing to write backup over symlink or non-regular file.".into());
            }
            Ok(_) | Err(Errno::NOENT) => {}
            Err(err) => return Err(format!("Could not inspect backup file: {err}")),
        }
        atomic::publish(&dir_fd, &bak_name, &prev, true).map_err(str::to_owned)?;
        Some(dir.join(bak_name))
    } else {
        None
    };

    atomic::publish(&dir_fd, name, &new_bytes, true).map_err(str::to_owned)?;
    Ok((false, backup))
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
}
