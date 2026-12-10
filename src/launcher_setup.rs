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
    launch_profile::{display_compact_path, ensure_persistent_gsa_run, resolve_gsa_run_command},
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
    }
}

/// Remove `gsa-run` from the target launcher config atomically with a `.bak` backup.
///
/// Idempotent: if `gsa-run` is not present (or the config file does not exist),
/// returns `Ok` with `backup_file: None` and `already_enabled: false` without rewriting files.
pub fn disable_gsa_run(
    target: &LauncherTarget,
    scope: LauncherWriteScope,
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
    }
}

/// Return the `.bak` backup path for `target` and `scope` if it exists as a regular non-symlink file.
pub fn has_launcher_backup(target: &LauncherTarget, scope: LauncherWriteScope) -> Option<PathBuf> {
    let path = target.target_path(scope);
    if !physical_syntax(path) {
        return None;
    }
    let dir = path.parent()?;
    let name = path.file_name()?.to_str()?;
    let bak_name = format!("{name}.bak");
    let dir_fd = open_dir_pinned(dir, false).ok()?;
    let st = statat(&dir_fd, &bak_name, AtFlags::SYMLINK_NOFOLLOW).ok()?;
    if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile
        || st.st_size < 0
        || st.st_size as u64 > MAX_LAUNCHER_CONFIG_BYTES
    {
        return None;
    }
    Some(dir.join(bak_name))
}

/// Validate `<config>.bak` as a regular non-symlink YAML/JSON file and atomically restore it under `flock`.
pub fn restore_launcher_backup(
    target: &LauncherTarget,
    scope: LauncherWriteScope,
) -> Result<PathBuf, String> {
    let path = target.target_path(scope);
    if !physical_syntax(path) {
        return Err("Invalid launcher config file path.".into());
    }
    let dir = path.parent().ok_or("Launcher config path has no parent.")?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Invalid launcher config filename.")?;
    let bak_name = format!("{name}.bak");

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
    let mut bak_bytes = Vec::new();
    File::from(bak_fd)
        .take(MAX_LAUNCHER_CONFIG_BYTES + 1)
        .read_to_end(&mut bak_bytes)
        .map_err(|e| format!("Could not read backup file: {e}"))?;
    if bak_bytes.len() as u64 > MAX_LAUNCHER_CONFIG_BYTES {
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
    }

    match statat(&dir_fd, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(st) if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile => {
            return Err("Refusing to overwrite symlink or non-regular launcher config.".into());
        }
        Ok(_) | Err(Errno::NOENT) => {}
        Err(err) => return Err(format!("Could not inspect launcher config: {err}")),
    }

    atomic::publish(&dir_fd, name, &bak_bytes, true).map_err(str::to_owned)?;
    Ok(path.to_owned())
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

fn remove_gsa_from_command(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(spans) = split_shell_token_spans(trimmed) {
        let mut removed = false;
        let kept: Vec<&str> = spans
            .into_iter()
            .filter_map(|(raw, unescaped)| {
                if is_gsa_run_token(&unescaped) {
                    removed = true;
                    None
                } else {
                    Some(raw)
                }
            })
            .collect();
        return removed.then(|| kept.join(" "));
    }
    let mut removed = false;
    let kept: Vec<&str> = trimmed
        .split_whitespace()
        .filter(|tok| {
            if is_gsa_run_token(tok) {
                removed = true;
                false
            } else {
                true
            }
        })
        .collect();
    removed.then(|| kept.join(" "))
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
    let had_trailing_newline = text.ends_with('\n');
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();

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
            }
        } else if indent == 0 && (trimmed == "system:" || trimmed == "system: {}") {
            system_line = Some(idx);
        }
    }

    let Some(p_idx) = prefix_line else {
        return Ok((text.to_owned(), false));
    };
    let line = &lines[p_idx];
    let indent_len = line.len() - line.trim_start_matches(' ').len();
    let indent = &line[..indent_len];
    let raw_val = line.split_once(':').map(|(_, v)| v.trim()).unwrap_or("");
    let existing = if raw_val.is_empty() || matches!(raw_val, "null" | "~" | "''" | "\"\"") {
        String::new()
    } else {
        unquote_yaml_scalar(raw_val)
    };
    let Some(remaining) = remove_gsa_from_command(&existing) else {
        return Ok((text.to_owned(), false));
    };

    if remaining.is_empty() {
        lines.remove(p_idx);
        if let Some(sys_idx) = system_line {
            let new_end = system_end.saturating_sub(1);
            let has_children = lines[sys_idx + 1..new_end]
                .iter()
                .any(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'));
            if !has_children && lines[sys_idx].trim() == "system:" {
                lines[sys_idx] = "system: {}".into();
            }
        }
    } else {
        lines[p_idx] = format!("{indent}prefix_command: {}", quote_yaml_scalar(&remaining));
    }

    let mut out = lines.join("\n");
    if had_trailing_newline && !out.is_empty() {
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
    let spans: Vec<(&str, String)> = split_shell_token_spans(trimmed).unwrap_or_else(|| {
        trimmed
            .split_whitespace()
            .map(|s| (s, s.to_owned()))
            .collect()
    });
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

/// Returns `(modified, backup_file)`. Missing directory/file returns `Ok((false, None))` cleanly.
fn update_existing_file_pinned(
    path: &Path,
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
            buf
        }
        Err(Errno::NOENT) => return Ok((false, None)),
        Err(Errno::LOOP) => return Err("Refusing to overwrite symlinked launcher config.".into()),
        Err(err) => return Err(format!("Could not inspect launcher config: {err}")),
    };

    let Some(new_bytes) = transform(&existing_bytes)? else {
        return Ok((false, None));
    };
    if new_bytes.len() as u64 > MAX_LAUNCHER_CONFIG_BYTES {
        return Err("Encoded launcher config exceeds safety size limit.".into());
    }

    let bak_name = format!("{name}.bak");
    match statat(&dir_fd, &bak_name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(st) if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile => {
            return Err("Refusing to write backup over symlink or non-regular file.".into());
        }
        Ok(_) | Err(Errno::NOENT) => {}
        Err(err) => return Err(format!("Could not inspect backup file: {err}")),
    }
    atomic::publish(&dir_fd, &bak_name, &existing_bytes, true).map_err(str::to_owned)?;
    atomic::publish(&dir_fd, name, &new_bytes, true).map_err(str::to_owned)?;
    Ok((true, Some(dir.join(bak_name))))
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
}
