//! Bounded, user-triggered cleanup of conflicting `fps_limit` entries in
//! `MangoHud.conf` and GOverlay `bgmod.conf`.
//!
//! All reads/writes pin the target with `O_NOFOLLOW`, hold a non-blocking
//! exclusive `flock` on the parent directory, enforce a 512 KiB regular-file
//! limit, preserve immutable `.gsa-orig.bak` + `.bak` backups, re-validate the
//! modified configuration through `gsa-collect`'s pacing/goverlay parsers, and
//! atomically publish via `gsa_storage::atomic::publish`.

use gsa_collect::collection::{
    Game, InstallationKind, LaunchPlatform,
    adapters::{self, Collector},
    discovery::Paths,
    io::{Host, ReadOnly},
    pacing, tools,
};
use gsa_storage::{atomic, lock_dir, open_user_dir_pinned, physical_syntax};
use rustix::{
    fd::OwnedFd,
    fs::{FileType, Mode, OFlags, fstat, openat},
    io::Errno,
};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

/// Maximum regular-file size permitted for `MangoHud.conf` / `bgmod.conf` cleanup (512 KiB).
pub const MAX_PACING_CLEANUP_BYTES: u64 = 512 * 1024;

/// Target file kind eligible for bounded `fps_limit` conflict cleanup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PacingConfigKind {
    MangoHudConf,
    GoverlayBgmodConf,
}

/// Preview/target descriptor for a single `fps_limit` conflict cleanup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PacingCleanupTarget {
    pub kind: PacingConfigKind,
    pub path: PathBuf,
}

/// Dry-run preview for cleaning conflicting `fps_limit` entries from a target file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PacingCleanupPreview {
    pub target: PacingCleanupTarget,
    pub changed: bool,
    pub removed_entries: Vec<String>,
    pub updated_content: String,
}

/// Result of applying bounded `fps_limit` cleanup to disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PacingCleanupOutcome {
    pub written_file: PathBuf,
    pub backup_file: PathBuf,
    pub original_backup_file: Option<PathBuf>,
    pub removed_entries: Vec<String>,
}

fn open_pinned_parent_and_name(path: &Path) -> Result<(OwnedFd, String), String> {
    if !physical_syntax(path) {
        return Err("Target configuration path must be absolute without traversal.".into());
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| "Target configuration path has no parent directory.".to_owned())?;
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty() && !matches!(*n, "." | "..") && !n.contains(['/', '\0']))
        .ok_or_else(|| "Target configuration filename is invalid.".to_owned())?
        .to_owned();
    let dir_fd = open_user_dir_pinned(parent, &[], false)
        .map_err(|err| format!("Could not open parent directory safely: {err}"))?;
    Ok((dir_fd, file_name))
}

fn read_bounded_regular(dir_fd: &OwnedFd, file_name: &str) -> Result<Vec<u8>, String> {
    let fd = openat(
        dir_fd,
        file_name,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::empty(),
    )
    .map_err(|err| {
        if matches!(err, Errno::LOOP) {
            "Refusing to follow symlinked configuration file.".to_owned()
        } else {
            format!("Could not open configuration file: {err}")
        }
    })?;
    let st = fstat(&fd).map_err(|err| format!("Could not inspect configuration file: {err}"))?;
    if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
        return Err("Refusing to modify non-regular configuration file.".into());
    }
    if st.st_size < 0 || st.st_size as u64 > MAX_PACING_CLEANUP_BYTES {
        return Err("Configuration file exceeds 512 KiB safety bound.".into());
    }
    let mut file = File::from(fd);
    let mut bytes = Vec::with_capacity((st.st_size as usize).min(65_536));
    let mut limited = (&mut file).take(MAX_PACING_CLEANUP_BYTES + 1);
    limited
        .read_to_end(&mut bytes)
        .map_err(|err| format!("Could not read configuration file: {err}"))?;
    if bytes.len() as u64 > MAX_PACING_CLEANUP_BYTES {
        return Err("Configuration file exceeds 512 KiB safety bound.".into());
    }
    Ok(bytes)
}

fn split_lines_preserving_endings(raw: &str) -> Vec<(&str, &str)> {
    let mut lines = Vec::new();
    let bytes = raw.as_bytes();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            let line_end = if i > start && bytes[i - 1] == b'\r' {
                i - 1
            } else {
                i
            };
            lines.push((&raw[start..line_end], &raw[line_end..=i]));
            start = i + 1;
        }
        i += 1;
    }
    if start < raw.len() {
        lines.push((&raw[start..], ""));
    }
    lines
}

/// Comment out only `fps_limit=...` lines in `MangoHud.conf`, preserving all
/// unrelated lines, comments, and line endings, and re-validating via `pacing`.
pub fn clean_mangohud_conf(raw: &str) -> Result<(String, Vec<String>), String> {
    if raw.len() as u64 > MAX_PACING_CLEANUP_BYTES || raw.contains('\0') {
        return Err("MangoHud.conf exceeds bounds or contains NUL bytes.".into());
    }
    pacing::validate_mangohud_conf_bytes(raw.as_bytes())
        .map_err(|issue| format!("MangoHud.conf failed parser validation: {issue:?}"))?;

    let mut out = String::with_capacity(raw.len() + 64);
    let mut removed = Vec::new();

    for (line, ending) in split_lines_preserving_endings(raw) {
        let active = line.split('#').next().unwrap_or("").trim();
        let is_fps_limit = active
            .split_once('=')
            .is_some_and(|(k, _)| k.trim() == "fps_limit");
        if is_fps_limit {
            removed.push(active.to_owned());
            out.push_str("# Removed by GameSetupAdvisor: ");
            out.push_str(line.trim_start());
            out.push_str(ending);
        } else {
            out.push_str(line);
            out.push_str(ending);
        }
    }

    pacing::validate_mangohud_conf_bytes(out.as_bytes())
        .map_err(|issue| format!("Cleaned MangoHud.conf failed re-validation: {issue:?}"))?;
    Ok((out, removed))
}

fn split_mangohud_inline_tokens(raw: &str) -> Result<Vec<(String, char)>, String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut escaped = false;
    for ch in raw.chars() {
        if escaped {
            current.push('\\');
            current.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if matches!(ch, ',' | ':' | ';') {
            tokens.push((std::mem::take(&mut current), ch));
        } else {
            current.push(ch);
        }
    }
    if escaped {
        return Err("Dangling escape in MANGOHUD_CONFIG.".into());
    }
    if !current.is_empty() || !tokens.is_empty() {
        tokens.push((current, ','));
    }
    Ok(tokens)
}

fn strip_fps_limit_from_mangohud_config(
    raw_val: &str,
) -> Result<(Option<String>, Vec<String>), String> {
    let trimmed = raw_val.trim();
    let quoted = trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2;
    let inner = if quoted {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    };
    let tokens = split_mangohud_inline_tokens(inner)?;
    let mut kept: Vec<(String, char)> = Vec::new();
    let mut removed = Vec::new();
    for (tok, sep) in tokens {
        let tok_trimmed = tok.trim();
        if tok_trimmed.is_empty() {
            continue;
        }
        let is_fps = tok_trimmed
            .split_once('=')
            .is_some_and(|(k, _)| k.trim() == "fps_limit");
        if is_fps {
            removed.push(tok_trimmed.to_owned());
        } else {
            kept.push((tok_trimmed.to_owned(), sep));
        }
    }
    if removed.is_empty() {
        return Ok((Some(raw_val.to_owned()), Vec::new()));
    }
    if kept.is_empty() {
        return Ok((None, removed));
    }
    let mut rebuilt = String::new();
    for (idx, (tok, sep)) in kept.iter().enumerate() {
        if idx > 0 {
            rebuilt.push(kept[idx - 1].1);
        }
        rebuilt.push_str(tok);
        let _ = sep;
    }
    if quoted {
        Ok((Some(format!("\"{rebuilt}\"")), removed))
    } else {
        Ok((Some(rebuilt), removed))
    }
}

/// Remove/comment out only `MANGOHUD_FPS_LIMIT` or `fps_limit=...` inside
/// `MANGOHUD_CONFIG` in `[Env]` of GOverlay `bgmod.conf`, preserving all
/// unrelated sections/lines/comments and re-validating via `tools::goverlay_ini`.
pub fn clean_bgmod_conf(raw: &str) -> Result<(String, Vec<String>), String> {
    if raw.len() as u64 > MAX_PACING_CLEANUP_BYTES || raw.contains('\0') {
        return Err("bgmod.conf exceeds bounds or contains NUL bytes.".into());
    }
    tools::goverlay_ini(raw.as_bytes())
        .map_err(|issue| format!("bgmod.conf failed parser validation: {issue:?}"))?;

    let mut out = String::with_capacity(raw.len() + 64);
    let mut removed = Vec::new();
    let mut in_env = false;

    for (line, ending) in split_lines_preserving_endings(raw) {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with(['#', ';']) {
            out.push_str(line);
            out.push_str(ending);
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            let section = trimmed[1..trimmed.len() - 1].trim();
            in_env = section.eq_ignore_ascii_case("Env");
            out.push_str(line);
            out.push_str(ending);
            continue;
        }
        if in_env && let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim();
            if key == "MANGOHUD_FPS_LIMIT" {
                removed.push(trimmed.to_owned());
                out.push_str("# Removed by GameSetupAdvisor: ");
                out.push_str(trimmed);
                out.push_str(ending);
                continue;
            }
            if key == "MANGOHUD_CONFIG" {
                let (updated_val, mut removed_tokens) = strip_fps_limit_from_mangohud_config(v)?;
                if !removed_tokens.is_empty() {
                    removed.append(&mut removed_tokens);
                    match updated_val {
                        Some(new_v) => {
                            out.push_str("MANGOHUD_CONFIG=");
                            out.push_str(&new_v);
                            out.push_str(ending);
                        }
                        None => {
                            out.push_str("# Removed by GameSetupAdvisor: ");
                            out.push_str(trimmed);
                            out.push_str(ending);
                        }
                    }
                    continue;
                }
            }
        }
        out.push_str(line);
        out.push_str(ending);
    }

    tools::goverlay_ini(out.as_bytes())
        .map_err(|issue| format!("Cleaned bgmod.conf failed re-validation: {issue:?}"))?;
    Ok((out, removed))
}

fn transform_for_kind(kind: PacingConfigKind, raw: &str) -> Result<(String, Vec<String>), String> {
    match kind {
        PacingConfigKind::MangoHudConf => clean_mangohud_conf(raw),
        PacingConfigKind::GoverlayBgmodConf => clean_bgmod_conf(raw),
    }
}

/// Preview bounded `fps_limit` cleanup for `target` without modifying any files.
pub fn preview_cleanup(target: &PacingCleanupTarget) -> Result<PacingCleanupPreview, String> {
    let (dir_fd, file_name) = open_pinned_parent_and_name(&target.path)?;
    let bytes = read_bounded_regular(&dir_fd, &file_name)?;
    let raw = std::str::from_utf8(&bytes)
        .map_err(|_| "Configuration file is not valid UTF-8.".to_owned())?;
    let (updated_content, removed_entries) = transform_for_kind(target.kind, raw)?;
    let changed = !removed_entries.is_empty() && updated_content != raw;
    Ok(PacingCleanupPreview {
        target: target.clone(),
        changed,
        removed_entries,
        updated_content,
    })
}

/// Atomically apply bounded `fps_limit` cleanup to `target`, creating
/// `.gsa-orig.bak` (create-only) and `.bak` backups before publishing.
pub fn apply_cleanup(target: &PacingCleanupTarget) -> Result<PacingCleanupOutcome, String> {
    let (dir_fd, file_name) = open_pinned_parent_and_name(&target.path)?;
    lock_dir(&dir_fd)?;
    let bytes = read_bounded_regular(&dir_fd, &file_name)?;
    let raw = std::str::from_utf8(&bytes)
        .map_err(|_| "Configuration file is not valid UTF-8.".to_owned())?;
    let (updated_content, removed_entries) = transform_for_kind(target.kind, raw)?;
    if removed_entries.is_empty() || updated_content == raw {
        return Err("No active fps_limit entry found to clean in target file.".into());
    }

    let orig_name = format!("{file_name}.gsa-orig.bak");
    let bak_name = format!("{file_name}.bak");
    let created_orig = atomic::publish(&dir_fd, &orig_name, &bytes, false)
        .map_err(|err| format!("Could not write original backup: {err}"))?;
    atomic::publish(&dir_fd, &bak_name, &bytes, true)
        .map_err(|err| format!("Could not write backup: {err}"))?;
    atomic::publish(&dir_fd, &file_name, updated_content.as_bytes(), true)
        .map_err(|err| format!("Could not publish cleaned configuration: {err}"))?;

    let parent = target.path.parent().unwrap_or_else(|| Path::new("/"));
    tracing::info!(
        kind = ?target.kind,
        removed_count = removed_entries.len(),
        "Applied bounded fps_limit cleanup"
    );
    Ok(PacingCleanupOutcome {
        written_file: target.path.clone(),
        backup_file: parent.join(&bak_name),
        original_backup_file: created_orig.then(|| parent.join(&orig_name)),
        removed_entries,
    })
}

/// Discover cleanup-eligible `MangoHud.conf` / `bgmod.conf` files for `game` on the live host.
pub fn discover_cleanup_targets_for_game(game: &Game) -> Vec<PacingCleanupTarget> {
    let Ok(paths) = Paths::environment() else {
        return Vec::new();
    };
    let host = ReadOnly::new(None);
    discover_cleanup_targets_with_paths(&host, &paths, game)
}

#[doc(hidden)]
pub fn discover_cleanup_targets_with_paths<H: Host>(
    host: &H,
    paths: &Paths,
    game: &Game,
) -> Vec<PacingCleanupTarget> {
    let mut c = Collector::with_paths(host, paths, &game.key);
    let config = adapters::collect(&mut c, paths, game);
    let mut candidates = Vec::new();

    if let Some(bgmod_path) = config.tool_paths.get("GSA_BGMOD_CONFIG") {
        candidates.push(PacingCleanupTarget {
            kind: PacingConfigKind::GoverlayBgmodConf,
            path: bgmod_path.clone(),
        });
    } else if host
        .file_info(&game.installation.join("bgmod.conf"))
        .is_ok()
    {
        candidates.push(PacingCleanupTarget {
            kind: PacingConfigKind::GoverlayBgmodConf,
            path: game.installation.join("bgmod.conf"),
        });
    }

    if let Some(explicit_mango) = config.tool_paths.get("MANGOHUD_CONFIGFILE") {
        candidates.push(PacingCleanupTarget {
            kind: PacingConfigKind::MangoHudConf,
            path: explicit_mango.clone(),
        });
    } else if game.instance.installation == InstallationKind::Native {
        let config_root = host
            .resolve_root(&paths.config)
            .unwrap_or_else(|_| paths.config.clone());
        candidates.push(PacingCleanupTarget {
            kind: PacingConfigKind::MangoHudConf,
            path: config_root.join("MangoHud/MangoHud.conf"),
        });
        if let Some(executable) = game.executable.as_ref().filter(|p| physical_syntax(p)) {
            if let Some(parent) = executable.parent() {
                candidates.push(PacingCleanupTarget {
                    kind: PacingConfigKind::MangoHudConf,
                    path: parent.join("MangoHud.conf"),
                });
            }
            if let Some(name) = executable
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|n| n.len() <= 255 && !n.contains(['\\', ':']))
            {
                let app_name = if config.execution.platform == LaunchPlatform::NativeLinux {
                    Some(name.to_owned())
                } else if config.execution.platform == LaunchPlatform::Windows {
                    name.strip_suffix(".exe").map(|n| format!("wine-{n}"))
                } else {
                    None
                };
                if let Some(app_name) = app_name {
                    candidates.push(PacingCleanupTarget {
                        kind: PacingConfigKind::MangoHudConf,
                        path: config_root
                            .join("MangoHud")
                            .join(format!("{app_name}.conf")),
                    });
                }
            }
        }
    }

    let mut seen = Vec::new();
    let mut eligible = Vec::new();
    for target in candidates {
        if seen.contains(&target.path) {
            continue;
        }
        seen.push(target.path.clone());
        if let Ok(data) = host.read(&target.path, MAX_PACING_CLEANUP_BYTES)
            && let Ok(raw) = std::str::from_utf8(&data.bytes)
            && let Ok((updated, removed)) = transform_for_kind(target.kind, raw)
            && !removed.is_empty()
            && updated != raw
        {
            eligible.push(target);
        }
    }
    eligible
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn clean_mangohud_conf_comments_only_fps_limit_and_preserves_other_lines() {
        let input = "\
# User MangoHud header\n\
gpu_stats\n\
cpu_temp\n\
fps_limit=60,120 # inline comment\n\
fps_limit_method=early\n\
vsync=1\n\
# fps_limit=30\n";
        let (cleaned, removed) = clean_mangohud_conf(input).unwrap();
        assert_eq!(removed, vec!["fps_limit=60,120"]);
        assert!(cleaned.contains("# User MangoHud header\n"));
        assert!(cleaned.contains("gpu_stats\n"));
        assert!(cleaned.contains("cpu_temp\n"));
        assert!(
            cleaned.contains("# Removed by GameSetupAdvisor: fps_limit=60,120 # inline comment\n")
        );
        assert!(cleaned.contains("fps_limit_method=early\n"));
        assert!(cleaned.contains("vsync=1\n"));
        assert!(cleaned.contains("# fps_limit=30\n"));
        assert!(pacing::validate_mangohud_conf_bytes(cleaned.as_bytes()).is_ok());
    }

    #[test]
    fn clean_bgmod_conf_removes_fps_limit_from_env_and_preserves_other_tokens() {
        let input = "\
[Config]\n\
GOVERLAY_TWEAKS=1\n\
GOVERLAY_MANGOHUD=1\n\
[Env]\n\
MANGOHUD_CONFIG=fps_only,fps_limit=90,gpu_temp\n\
MANGOHUD_FPS_LIMIT=60\n\
PROTON_USE_NTSYNC=1\n\
[Wrappers]\n\
gamemoderun=1\n";
        let (cleaned, removed) = clean_bgmod_conf(input).unwrap();
        assert_eq!(removed, vec!["fps_limit=90", "MANGOHUD_FPS_LIMIT=60"]);
        assert!(cleaned.contains("[Config]\nGOVERLAY_TWEAKS=1\nGOVERLAY_MANGOHUD=1\n"));
        assert!(cleaned.contains("MANGOHUD_CONFIG=fps_only,gpu_temp\n"));
        assert!(cleaned.contains("# Removed by GameSetupAdvisor: MANGOHUD_FPS_LIMIT=60\n"));
        assert!(cleaned.contains("PROTON_USE_NTSYNC=1\n"));
        assert!(cleaned.contains("[Wrappers]\ngamemoderun=1\n"));
        assert!(tools::goverlay_ini(cleaned.as_bytes()).is_ok());

        // Single-token MANGOHUD_CONFIG=fps_limit=120 comments out whole line
        let single = "[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nMANGOHUD_CONFIG=fps_limit=120\n";
        let (cleaned2, removed2) = clean_bgmod_conf(single).unwrap();
        assert_eq!(removed2, vec!["fps_limit=120"]);
        assert!(
            cleaned2.contains("# Removed by GameSetupAdvisor: MANGOHUD_CONFIG=fps_limit=120\n")
        );
        assert!(tools::goverlay_ini(cleaned2.as_bytes()).is_ok());
    }

    #[test]
    fn preview_and_apply_create_backups_preserve_mode_and_reject_symlinks_and_oversized() {
        let tmp = tempfile::tempdir().unwrap();
        let conf_path = tmp.path().join("MangoHud.conf");
        let original = "gpu_stats\nfps_limit=60\nvsync=3\n";
        fs::write(&conf_path, original).unwrap();
        fs::set_permissions(&conf_path, fs::Permissions::from_mode(0o644)).unwrap();

        let target = PacingCleanupTarget {
            kind: PacingConfigKind::MangoHudConf,
            path: conf_path.clone(),
        };

        let preview = preview_cleanup(&target).unwrap();
        assert!(preview.changed);
        assert_eq!(preview.removed_entries, vec!["fps_limit=60"]);
        assert_eq!(fs::read_to_string(&conf_path).unwrap(), original);

        let outcome = apply_cleanup(&target).unwrap();
        assert_eq!(outcome.written_file, conf_path);
        assert_eq!(outcome.backup_file, tmp.path().join("MangoHud.conf.bak"));
        assert_eq!(
            outcome.original_backup_file,
            Some(tmp.path().join("MangoHud.conf.gsa-orig.bak"))
        );
        assert_eq!(fs::read_to_string(&outcome.backup_file).unwrap(), original);
        assert_eq!(
            fs::read_to_string(outcome.original_backup_file.as_ref().unwrap()).unwrap(),
            original
        );
        assert_eq!(
            fs::metadata(&conf_path).unwrap().permissions().mode() & 0o777,
            0o644
        );
        let updated = fs::read_to_string(&conf_path).unwrap();
        assert!(updated.contains("# Removed by GameSetupAdvisor: fps_limit=60\n"));
        assert!(updated.contains("gpu_stats\n"));
        assert!(updated.contains("vsync=3\n"));

        // Second apply fails because no active fps_limit remains (and .gsa-orig.bak is preserved)
        assert!(apply_cleanup(&target).is_err());

        // Symlinked target is refused with O_NOFOLLOW
        let real_outside = tmp.path().join("outside.conf");
        fs::write(&real_outside, "fps_limit=60\n").unwrap();
        let link_path = tmp.path().join("link.conf");
        symlink(&real_outside, &link_path).unwrap();
        let link_target = PacingCleanupTarget {
            kind: PacingConfigKind::MangoHudConf,
            path: link_path,
        };
        assert!(preview_cleanup(&link_target).is_err());
        assert!(apply_cleanup(&link_target).is_err());
        assert_eq!(fs::read_to_string(&real_outside).unwrap(), "fps_limit=60\n");

        // Oversized > 512 KiB file is refused
        let big_path = tmp.path().join("big.conf");
        let mut big = "fps_limit=60\n".to_owned();
        big.push_str(&"# pad\n".repeat(90_000));
        assert!(big.len() as u64 > MAX_PACING_CLEANUP_BYTES);
        fs::write(&big_path, &big).unwrap();
        let big_target = PacingCleanupTarget {
            kind: PacingConfigKind::MangoHudConf,
            path: big_path,
        };
        assert!(preview_cleanup(&big_target).is_err());
        assert!(apply_cleanup(&big_target).is_err());
    }
}
