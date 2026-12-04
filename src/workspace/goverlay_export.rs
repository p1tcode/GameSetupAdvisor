//! Explicit, user-confirmed GOverlay `bgmod.conf` discovery and safe INI patching.
//! Never runs during assessment or discovery; only writes when explicitly invoked by the user.
use super::launch_builder::{GoverlayAction, GoverlayItem, GoverlayScopeAdvice};
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoverlayInstall {
    /// Human-readable installation source (e.g. "Native (~/.local/share/goverlay)", "Flatpak", "Custom folder").
    pub label: String,
    /// Resolved `gameconfig/` directory containing `global/` and per-game profile directories.
    pub gameconfig_dir: PathBuf,
    /// Existing per-game profile folder names found directly under `gameconfig_dir` (excluding `global`).
    pub profiles: Vec<String>,
    /// Whether `gameconfig/global/bgmod.conf` already exists.
    pub has_global_config: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoverlayImportPlan {
    pub global_path: Option<PathBuf>,
    pub global_items: Vec<GoverlayItem>,
    pub per_game_path: Option<PathBuf>,
    pub per_game_items: Vec<GoverlayItem>,
    pub enable_tweaks: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoverlayImportOutcome {
    pub written_files: Vec<PathBuf>,
    pub backup_files: Vec<PathBuf>,
}

/// Detect standard Native and Flatpak GOverlay `gameconfig/` locations on this host.
/// Never creates directories or writes files.
pub fn discover_goverlay_installs() -> Vec<GoverlayInstall> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let xdg_data = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|h| h.join(".local/share")));
    let xdg_config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|h| h.join(".config")));

    let mut candidates: Vec<(&'static str, PathBuf)> = Vec::new();
    if let Some(data) = &xdg_data {
        candidates.push(("Native (XDG data)", data.join("goverlay")));
    }
    if let Some(config) = &xdg_config {
        candidates.push(("Native (XDG config)", config.join("goverlay")));
    }
    if let Some(home) = &home {
        candidates.push((
            "Flatpak (data)",
            home.join(".var/app/io.github.benjamimgois.goverlay/data/goverlay"),
        ));
        candidates.push((
            "Flatpak (config)",
            home.join(".var/app/io.github.benjamimgois.goverlay/config/goverlay"),
        ));
    }

    discover_from_candidates(&candidates)
}

pub(crate) fn discover_from_candidates(candidates: &[(&str, PathBuf)]) -> Vec<GoverlayInstall> {
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    for (label, root) in candidates {
        let Some(install) = inspect_install_root(label, root, false) else {
            continue;
        };
        if seen.insert(install.gameconfig_dir.clone()) {
            found.push(install);
        }
    }
    found
}

/// Inspect a user-selected directory (which may be a `goverlay/` root, a `gameconfig/` folder,
/// or an existing profile folder containing `bgmod.conf`). Rejects symlinks.
pub fn inspect_custom_folder(path: &Path) -> Result<GoverlayInstall, String> {
    if !path.is_absolute() {
        return Err("Choose an absolute local folder path.".into());
    }
    reject_symlink_chain(path)?;
    if !path.is_dir() {
        return Err("The selected path is not a readable directory.".into());
    }
    let gameconfig_dir = normalize_gameconfig_dir(path)?;
    Ok(build_install("Custom folder", gameconfig_dir))
}

fn inspect_install_root(
    label: &str,
    root: &Path,
    allow_missing_gameconfig: bool,
) -> Option<GoverlayInstall> {
    if reject_symlink_chain(root).is_err() || !root.is_dir() {
        return None;
    }
    let gameconfig = root.join("gameconfig");
    if gameconfig.is_dir() && reject_symlink_chain(&gameconfig).is_ok() {
        return Some(build_install(label, gameconfig));
    }
    if root.join("bgmod.conf").is_file() || allow_missing_gameconfig {
        return Some(build_install(label, gameconfig));
    }
    None
}

fn normalize_gameconfig_dir(path: &Path) -> Result<PathBuf, String> {
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
    if name.eq_ignore_ascii_case("gameconfig") {
        return Ok(path.to_path_buf());
    }
    // If the user selected `.../gameconfig/global` or `.../gameconfig/<Game>`
    if path
        .parent()
        .and_then(Path::file_name)
        .and_then(|s| s.to_str())
        .is_some_and(|p| p.eq_ignore_ascii_case("gameconfig"))
    {
        return Ok(path.parent().unwrap().to_path_buf());
    }
    // Otherwise treat `path` as a GOverlay root (`.../goverlay`), using `path/gameconfig`.
    let candidate = path.join("gameconfig");
    if candidate.exists() {
        reject_symlink_chain(&candidate)?;
        if !candidate.is_dir() {
            return Err("Found a non-directory `gameconfig` entry in the selected folder.".into());
        }
    }
    Ok(candidate)
}

fn build_install(label: &str, gameconfig_dir: PathBuf) -> GoverlayInstall {
    let has_global_config = gameconfig_dir.join("global/bgmod.conf").is_file();
    let mut profiles = Vec::new();
    if let Ok(entries) = fs::read_dir(&gameconfig_dir) {
        for entry in entries.flatten() {
            let entry_path = entry.path();
            if fs::symlink_metadata(&entry_path)
                .map(|m| m.file_type().is_dir() && !m.file_type().is_symlink())
                .unwrap_or(false)
                && let Some(name) = entry_path.file_name().and_then(|n| n.to_str())
                && !name.eq_ignore_ascii_case("global")
                && !name.starts_with('.')
            {
                profiles.push(name.to_owned());
            }
        }
    }
    profiles.sort_by_key(|p| p.to_ascii_lowercase());
    GoverlayInstall {
        label: format!("{label} ({})", display_compact_path(&gameconfig_dir)),
        gameconfig_dir,
        profiles,
        has_global_config,
    }
}

fn display_compact_path(path: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from)
        && let Ok(rel) = path.strip_prefix(&home)
    {
        return format!("~/{}", rel.display());
    }
    path.display().to_string()
}

/// Sanitize a game title into a safe single directory component for a new GOverlay per-game profile.
pub fn sanitize_profile_name(title: &str) -> String {
    let mut out = String::new();
    let mut last_sep = false;
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            last_sep = false;
        } else if matches!(ch, ' ' | '_' | '-') && !out.is_empty() && !last_sep {
            out.push('_');
            last_sep = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() || out.eq_ignore_ascii_case("global") {
        "game_profile".into()
    } else {
        out.chars().take(64).collect()
    }
}

/// Validate a single safe profile folder name (no slashes, traversal, or reserved `global`).
pub fn validate_profile_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Enter a per-game profile folder name.".into());
    }
    if trimmed.eq_ignore_ascii_case("global") {
        return Err("Per-game profile name cannot be `global`.".into());
    }
    if trimmed.len() > 96
        || trimmed.starts_with('.')
        || trimmed.contains(['/', '\\', '\0'])
        || Path::new(trimmed)
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err("Profile folder name must be a single safe folder name.".into());
    }
    Ok(trimmed.to_owned())
}

/// Best-effort match of an existing GOverlay per-game profile folder for `game_title` / `game_key`.
pub fn match_existing_profile<'a>(
    profiles: &'a [String],
    game_title: &str,
    game_key: &str,
) -> Option<&'a str> {
    let norm = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_lowercase())
            .collect()
    };
    let target_title = norm(game_title);
    let steam_appid = game_key
        .strip_prefix("steam-native-")
        .or_else(|| game_key.strip_prefix("steam-flatpak-"))
        .and_then(|rest| rest.split('-').next())
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()));

    if let Some(appid) = steam_appid
        && let Some(found) = profiles
            .iter()
            .find(|p| p.as_str() == appid || p.ends_with(&format!("_{appid}")))
    {
        return Some(found.as_str());
    }
    if !target_title.is_empty()
        && let Some(found) = profiles.iter().find(|p| norm(p) == target_title)
    {
        return Some(found.as_str());
    }
    None
}

/// Build an explicit import plan given the user's selections in the Import to GOverlay dialog.
pub fn build_import_plan(
    install: &GoverlayInstall,
    items: &[GoverlayItem],
    apply_global: bool,
    apply_per_game: bool,
    include_global_in_per_game: bool,
    per_game_profile: Option<&str>,
    enable_tweaks: bool,
) -> Result<GoverlayImportPlan, String> {
    if items.is_empty() {
        return Err("Select at least one setting to import.".into());
    }

    let global_source: Vec<GoverlayItem> = items
        .iter()
        .filter(|it| it.scope == GoverlayScopeAdvice::GlobalDefault)
        .cloned()
        .collect();
    let per_game_source: Vec<GoverlayItem> = items
        .iter()
        .filter(|it| it.scope == GoverlayScopeAdvice::PerGameOnly)
        .cloned()
        .collect();

    let (global_path, global_items) = if apply_global && !global_source.is_empty() {
        (
            Some(install.gameconfig_dir.join("global/bgmod.conf")),
            global_source.clone(),
        )
    } else {
        (None, Vec::new())
    };

    let (per_game_path, per_game_items) = if apply_per_game {
        let mut combined = Vec::new();
        if include_global_in_per_game {
            for item in &global_source {
                if !per_game_source.iter().any(|p| p.name == item.name) {
                    combined.push(item.clone());
                }
            }
        }
        combined.extend(per_game_source);
        if combined.is_empty() {
            (None, Vec::new())
        } else {
            let folder = validate_profile_name(per_game_profile.unwrap_or(""))?;
            (
                Some(install.gameconfig_dir.join(folder).join("bgmod.conf")),
                combined,
            )
        }
    } else {
        (None, Vec::new())
    };

    if global_path.is_none() && per_game_path.is_none() {
        return Err("Select at least one Global or Per-game option to import.".into());
    }

    Ok(GoverlayImportPlan {
        global_path,
        global_items,
        per_game_path,
        per_game_items,
        enable_tweaks,
    })
}

/// Produce a clean human-readable preview of the exact lines that will be updated per file.
pub fn preview_plan(plan: &GoverlayImportPlan) -> String {
    let mut blocks = Vec::new();
    let render_file = |title: &str, path: &Path, items: &[GoverlayItem], enable_tweaks: bool| {
        let mut lines = vec![format!("{title}: {}", display_compact_path(path))];
        if enable_tweaks {
            lines.push("  [Config] GOVERLAY_TWEAKS=1".into());
        }
        for item in items {
            match (item.name.as_str(), item.action) {
                ("gamemoderun", GoverlayAction::Enable | GoverlayAction::Keep) => {
                    lines.push("  [Config] gamemode=1".into());
                }
                ("gamemoderun", GoverlayAction::Disable) => {
                    lines.push("  [Config] gamemode=0".into());
                }
                ("mangohud", GoverlayAction::Enable | GoverlayAction::Keep) => {
                    lines.push("  [Config] GOVERLAY_MANGOHUD=1".into());
                }
                ("mangohud", GoverlayAction::Disable) => {
                    lines.push("  [Config] GOVERLAY_MANGOHUD=0".into());
                }
                ("game-performance", GoverlayAction::Enable | GoverlayAction::Keep) => {
                    lines.push("  [Env] + game-performance".into());
                }
                ("game-performance", GoverlayAction::Disable) => {
                    lines.push("  [Env] - game-performance".into());
                }
                (name, GoverlayAction::Disable) => {
                    lines.push(format!("  [Env] - {name}"));
                }
                (name, GoverlayAction::Enable | GoverlayAction::Keep) => {
                    if let Some(val) = &item.value {
                        lines.push(format!("  [Env] + {name}={val}"));
                    }
                }
            }
        }
        lines.join("\n")
    };

    if let Some(path) = &plan.global_path {
        blocks.push(render_file(
            "Global profile",
            path,
            &plan.global_items,
            plan.enable_tweaks,
        ));
    }
    if let Some(path) = &plan.per_game_path {
        blocks.push(render_file(
            "Per-game profile",
            path,
            &plan.per_game_items,
            plan.enable_tweaks,
        ));
    }
    blocks.join("\n\n")
}

/// Apply the confirmed import plan to disk with symlink rejection, backup `.bak`, and atomic replace.
pub fn apply_import_plan(plan: &GoverlayImportPlan) -> Result<GoverlayImportOutcome, String> {
    let mut written_files = Vec::new();
    let mut backup_files = Vec::new();

    if let Some(path) = &plan.global_path {
        let backup = patch_bgmod_file(path, &plan.global_items, plan.enable_tweaks)?;
        written_files.push(path.clone());
        if let Some(bak) = backup {
            backup_files.push(bak);
        }
    }
    if let Some(path) = &plan.per_game_path {
        let backup = patch_bgmod_file(path, &plan.per_game_items, plan.enable_tweaks)?;
        written_files.push(path.clone());
        if let Some(bak) = backup {
            backup_files.push(bak);
        }
    }

    Ok(GoverlayImportOutcome {
        written_files,
        backup_files,
    })
}

fn patch_bgmod_file(
    path: &Path,
    items: &[GoverlayItem],
    enable_tweaks: bool,
) -> Result<Option<PathBuf>, String> {
    let parent = path
        .parent()
        .ok_or_else(|| "Invalid GOverlay config path.".to_owned())?;
    reject_symlink_chain(parent)?;
    fs::create_dir_all(parent)
        .map_err(|e| format!("Could not create GOverlay profile folder: {e}"))?;
    reject_symlink_chain(parent)?;

    let existing = if path.exists() {
        let meta = fs::symlink_metadata(path)
            .map_err(|e| format!("Could not inspect existing bgmod.conf: {e}"))?;
        if meta.file_type().is_symlink() || !meta.file_type().is_file() {
            return Err("Refusing to overwrite a symlink or non-regular bgmod.conf.".into());
        }
        if meta.len() > 256 * 1024 {
            return Err("Existing bgmod.conf exceeds 256 KiB safety limit.".into());
        }
        Some(
            fs::read_to_string(path)
                .map_err(|e| format!("Could not read existing bgmod.conf as UTF-8: {e}"))?,
        )
    } else {
        None
    };

    let updated = patch_bgmod_ini(existing.as_deref().unwrap_or(""), items, enable_tweaks);

    let backup = if let Some(original) = &existing {
        let bak_path = path.with_extension("conf.bak");
        if bak_path.exists()
            && fs::symlink_metadata(&bak_path)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(true)
        {
            return Err("Refusing to write backup over a symlink.".into());
        }
        atomic_write(&bak_path, original.as_bytes())?;
        Some(bak_path)
    } else {
        None
    };

    atomic_write(path, updated.as_bytes())?;
    Ok(backup)
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or("Invalid destination path")?;
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Invalid destination filename")?;
    let tmp_name = format!(".{file_name}.gsa-tmp-{}", std::process::id());
    let tmp_path = parent.join(tmp_name);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&tmp_path)
        .map_err(|e| format!("Could not open temporary file for writing: {e}"))?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|e| {
            let _ = fs::remove_file(&tmp_path);
            format!("Could not write GOverlay configuration: {e}")
        })?;
    drop(file);
    fs::rename(&tmp_path, path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("Could not replace bgmod.conf atomically: {e}")
    })
}

fn reject_symlink_chain(path: &Path) -> Result<(), String> {
    let mut cur = PathBuf::new();
    for comp in path.components() {
        cur.push(comp);
        if cur.exists()
            && let Ok(meta) = fs::symlink_metadata(&cur)
            && meta.file_type().is_symlink()
        {
            return Err(format!(
                "Refusing to follow symlink in path: {}",
                display_compact_path(&cur)
            ));
        }
    }
    Ok(())
}

/// Non-destructively patch a `bgmod.conf` INI document while preserving unrelated sections,
/// keys, and comments. Produces syntax compatible with GOverlay's `bgmod.lpr` and our own parser.
pub fn patch_bgmod_ini(existing: &str, items: &[GoverlayItem], enable_tweaks: bool) -> String {
    let mut config_updates: Vec<(String, String)> = Vec::new();
    let mut env_set: Vec<(String, Option<String>)> = Vec::new();
    let mut env_remove: Vec<String> = Vec::new();

    if enable_tweaks {
        config_updates.push(("GOVERLAY_TWEAKS".into(), "1".into()));
    }
    for item in items {
        match (item.name.as_str(), item.action) {
            ("gamemoderun", GoverlayAction::Enable | GoverlayAction::Keep) => {
                config_updates.push(("gamemode".into(), "1".into()));
            }
            ("gamemoderun", GoverlayAction::Disable) => {
                config_updates.push(("gamemode".into(), "0".into()));
            }
            ("mangohud", GoverlayAction::Enable | GoverlayAction::Keep) => {
                config_updates.push(("GOVERLAY_MANGOHUD".into(), "1".into()));
            }
            ("mangohud", GoverlayAction::Disable) => {
                config_updates.push(("GOVERLAY_MANGOHUD".into(), "0".into()));
            }
            ("game-performance", GoverlayAction::Enable | GoverlayAction::Keep) => {
                env_set.push(("game-performance".into(), None));
            }
            ("game-performance", GoverlayAction::Disable) => {
                env_remove.push("game-performance".into());
            }
            (name, GoverlayAction::Disable) => {
                env_remove.push(name.to_owned());
            }
            (name, GoverlayAction::Enable | GoverlayAction::Keep) => {
                if let Some(val) = &item.value {
                    env_set.push((name.to_owned(), Some(val.clone())));
                }
            }
        }
    }

    // Parse into ordered sections so existing unrelated entries and comments remain intact.
    let mut sections: Vec<(String, Vec<String>)> = Vec::new();
    let mut current_name = String::new();
    let mut current_lines: Vec<String> = Vec::new();
    for raw_line in existing.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if !current_name.is_empty() || !current_lines.is_empty() {
                sections.push((current_name, current_lines));
            }
            current_name = trimmed[1..trimmed.len() - 1].to_owned();
            current_lines = Vec::new();
        } else {
            current_lines.push(raw_line.to_owned());
        }
    }
    if !current_name.is_empty() || !current_lines.is_empty() {
        sections.push((current_name, current_lines));
    }

    let get_or_create = |sections: &mut Vec<(String, Vec<String>)>, name: &str| -> usize {
        if let Some(idx) = sections
            .iter()
            .position(|(s, _)| s.eq_ignore_ascii_case(name))
        {
            idx
        } else {
            sections.push((name.to_owned(), Vec::new()));
            sections.len() - 1
        }
    };

    if !config_updates.is_empty() {
        let idx = get_or_create(&mut sections, "Config");
        let lines = &mut sections[idx].1;
        for (key, val) in config_updates {
            let formatted = format!("{key}={val}");
            let mut replaced = false;
            lines.retain_mut(|line| {
                let t = line.trim();
                if t.is_empty() || t.starts_with(['#', ';']) {
                    return true;
                }
                if let Some((k, _)) = t.split_once('=')
                    && k.trim().eq_ignore_ascii_case(&key)
                {
                    if !replaced {
                        *line = formatted.clone();
                        replaced = true;
                        return true;
                    }
                    return false;
                }
                true
            });
            if !replaced {
                lines.push(formatted);
            }
        }
    }

    if !env_set.is_empty() || !env_remove.is_empty() {
        let idx = get_or_create(&mut sections, "Env");
        let lines = &mut sections[idx].1;
        for remove_key in &env_remove {
            lines.retain(|line| {
                let t = line.trim();
                if t.is_empty() || t.starts_with(['#', ';']) {
                    return true;
                }
                if remove_key.eq_ignore_ascii_case("game-performance")
                    && t.eq_ignore_ascii_case("game-performance")
                {
                    return false;
                }
                if let Some((k, _)) = t.split_once('=')
                    && k.trim().eq_ignore_ascii_case(remove_key)
                {
                    return false;
                }
                true
            });
        }
        for (key, val) in env_set {
            let formatted = match &val {
                Some(v) => format!("{key}={v}"),
                None => key.clone(),
            };
            let mut replaced = false;
            lines.retain_mut(|line| {
                let t = line.trim();
                if t.is_empty() || t.starts_with(['#', ';']) {
                    return true;
                }
                let matches_bare =
                    key.eq_ignore_ascii_case("game-performance") && t.eq_ignore_ascii_case(&key);
                let matches_kv = t
                    .split_once('=')
                    .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(&key));
                if matches_bare || matches_kv {
                    if !replaced {
                        *line = formatted.clone();
                        replaced = true;
                        return true;
                    }
                    return false;
                }
                true
            });
            if !replaced {
                lines.push(formatted);
            }
        }
    }

    let mut out = String::new();
    for (idx, (name, lines)) in sections.into_iter().enumerate() {
        if !name.is_empty() {
            if idx > 0 && !out.ends_with("\n\n") {
                if !out.ends_with('\n') && !out.is_empty() {
                    out.push('\n');
                }
                if !out.is_empty() {
                    out.push('\n');
                }
            }
            out.push('[');
            out.push_str(&name);
            out.push_str("]\n");
        }
        let mut trimmed_lines = lines;
        while trimmed_lines.last().is_some_and(|l| l.trim().is_empty()) {
            trimmed_lines.pop();
        }
        for line in trimmed_lines {
            out.push_str(&line);
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::launch_builder::GoverlayControlKind;

    fn sample_item(
        name: &str,
        value: Option<&str>,
        scope: GoverlayScopeAdvice,
        action: GoverlayAction,
    ) -> GoverlayItem {
        GoverlayItem {
            name: name.into(),
            value: value.map(str::to_owned),
            control: GoverlayControlKind::CustomVariable,
            scope,
            action,
            scope_reason: "test",
        }
    }

    #[test]
    fn patch_bgmod_ini_preserves_existing_sections_and_roundtrips_with_parser() {
        let initial = "\
[Config]
GOVERLAY_MANGOHUD=1
GOVERLAY_TWEAKS=0
# keep my comment

[Env]
CUSTOM_USER_VAR=hello
PROTON_USE_WINED3D=1
PROTON_USE_NTSYNC=0

[Launchers]
steam=1
";
        let items = vec![
            sample_item(
                "PROTON_USE_NTSYNC",
                Some("1"),
                GoverlayScopeAdvice::GlobalDefault,
                GoverlayAction::Enable,
            ),
            sample_item(
                "game-performance",
                None,
                GoverlayScopeAdvice::GlobalDefault,
                GoverlayAction::Enable,
            ),
            sample_item(
                "gamemoderun",
                None,
                GoverlayScopeAdvice::GlobalDefault,
                GoverlayAction::Enable,
            ),
            sample_item(
                "PROTON_USE_WINED3D",
                None,
                GoverlayScopeAdvice::PerGameOnly,
                GoverlayAction::Disable,
            ),
            sample_item(
                "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP",
                Some("1"),
                GoverlayScopeAdvice::GlobalDefault,
                GoverlayAction::Enable,
            ),
        ];

        let patched = patch_bgmod_ini(initial, &items, true);
        assert!(patched.contains("GOVERLAY_MANGOHUD=1"));
        assert!(patched.contains("GOVERLAY_TWEAKS=1"));
        assert!(patched.contains("gamemode=1"));
        assert!(patched.contains("# keep my comment"));
        assert!(patched.contains("CUSTOM_USER_VAR=hello"));
        assert!(patched.contains("PROTON_USE_NTSYNC=1"));
        assert!(patched.contains("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP=1"));
        assert!(patched.contains("\ngame-performance\n"));
        assert!(!patched.contains("PROTON_USE_WINED3D"));
        assert!(patched.contains("[Launchers]\nsteam=1"));

        // Verify the patched INI parses cleanly with our audited GOverlay parser!
        let parsed = crate::collection::tools::goverlay_ini(patched.as_bytes()).unwrap();
        assert_eq!(
            parsed
                .get(&("Config".into(), "GOVERLAY_TWEAKS".into()))
                .map(String::as_str),
            Some("1")
        );
        assert_eq!(
            parsed
                .get(&("Config".into(), "gamemode".into()))
                .map(String::as_str),
            Some("1")
        );
        assert_eq!(
            parsed
                .get(&("Env".into(), "PROTON_USE_NTSYNC".into()))
                .map(String::as_str),
            Some("1")
        );
        assert_eq!(
            parsed
                .get(&("Env".into(), "game-performance".into()))
                .map(String::as_str),
            Some("1")
        );
        assert!(!parsed.contains_key(&("Env".into(), "PROTON_USE_WINED3D".into())));
    }

    #[test]
    fn discover_and_apply_creates_backup_and_writes_global_and_per_game_profiles() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("goverlay");
        let global_dir = root.join("gameconfig/global");
        let existing_game_dir = root.join("gameconfig/Space_Marine_2");
        fs::create_dir_all(&global_dir).unwrap();
        fs::create_dir_all(&existing_game_dir).unwrap();
        fs::write(
            global_dir.join("bgmod.conf"),
            "[Config]\nGOVERLAY_MANGOHUD=1\n",
        )
        .unwrap();

        let installs = discover_from_candidates(&[("Synthetic", root.clone())]);
        assert_eq!(installs.len(), 1);
        assert!(installs[0].has_global_config);
        assert_eq!(installs[0].profiles, vec!["Space_Marine_2"]);
        assert_eq!(
            match_existing_profile(
                &installs[0].profiles,
                "Space Marine 2",
                "steam-native-2183900-0123456789ab"
            ),
            Some("Space_Marine_2")
        );

        let items = vec![
            sample_item(
                "PROTON_USE_NTSYNC",
                Some("1"),
                GoverlayScopeAdvice::GlobalDefault,
                GoverlayAction::Enable,
            ),
            sample_item(
                "VKD3D_CONFIG",
                Some("descriptor_heap"),
                GoverlayScopeAdvice::PerGameOnly,
                GoverlayAction::Enable,
            ),
        ];

        let plan = build_import_plan(
            &installs[0],
            &items,
            true,
            true,
            true,
            Some("Space_Marine_2"),
            true,
        )
        .unwrap();
        let outcome = apply_import_plan(&plan).unwrap();
        assert_eq!(outcome.written_files.len(), 2);
        assert_eq!(outcome.backup_files.len(), 1);

        let global_text = fs::read_to_string(global_dir.join("bgmod.conf")).unwrap();
        assert!(global_text.contains("GOVERLAY_MANGOHUD=1"));
        assert!(global_text.contains("GOVERLAY_TWEAKS=1"));
        assert!(global_text.contains("PROTON_USE_NTSYNC=1"));
        assert!(!global_text.contains("VKD3D_CONFIG"));

        let per_game_text = fs::read_to_string(existing_game_dir.join("bgmod.conf")).unwrap();
        assert!(per_game_text.contains("PROTON_USE_NTSYNC=1"));
        assert!(per_game_text.contains("VKD3D_CONFIG=descriptor_heap"));
    }

    #[test]
    fn profile_name_validation_rejects_traversal_and_global() {
        assert_eq!(
            sanitize_profile_name("Cyberpunk 2077: Phantom"),
            "Cyberpunk_2077_Phantom"
        );
        assert!(validate_profile_name("global").is_err());
        assert!(validate_profile_name("../escape").is_err());
        assert!(validate_profile_name("foo/bar").is_err());
        assert!(validate_profile_name("Space_Marine_2").is_ok());
    }

    #[test]
    fn build_import_plan_rejects_empty_selection_with_clear_message() {
        let tmp = tempfile::tempdir().unwrap();
        let install = GoverlayInstall {
            label: "Synthetic".into(),
            gameconfig_dir: tmp.path().join("gameconfig"),
            profiles: Vec::new(),
            has_global_config: false,
        };
        let err = build_import_plan(&install, &[], true, true, true, Some("Game"), true)
            .expect_err("empty item slice should fail");
        assert!(err.contains("Select at least one setting"));
    }
}
