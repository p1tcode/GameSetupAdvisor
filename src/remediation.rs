//! User-triggered, guarded, atomic remediation of conflicting mod/proxy files.
use crate::{
    collection::{
        mod_hygiene::{safe_relative_label, scan_for_remediation},
        selection::{is_disabled_name, is_gsa_internal_dir},
    },
    guard::{Guard, GuardReason, physical_syntax},
    storage::atomic,
};
use rustix::{
    fd::OwnedFd,
    fs::{
        AtFlags, CWD, Dir, FileType, FlockOperation, Mode, OFlags, RenameFlags, flock, fstat,
        mkdirat, openat, renameat, renameat_with, statat,
    },
    io::Errno,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeSet, VecDeque},
    fmt,
    fs::File,
    io::Read,
    path::{Component, Path},
    time::{SystemTime, UNIX_EPOCH},
};

const QUARANTINE_DIR: &str = ".gsa-quarantine";
const MANIFEST_FILE: &str = "manifest.json";
const MAX_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemediationAction {
    Disable,
    Quarantine,
    Restore,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemediatedFile {
    pub relative_path: String,
    pub destination_path: Option<String>,
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_directory: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemediationOutcome {
    pub action: RemediationAction,
    pub dry_run: bool,
    pub processed: Vec<RemediatedFile>,
    pub skipped: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemediationError {
    TargetRunning,
    InvalidTarget(String),
    GuardBlocked(String),
    InvalidPath(String),
    Io(String),
}

impl RemediationError {
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::TargetRunning | Self::GuardBlocked(_) => 4,
            Self::InvalidTarget(_) | Self::InvalidPath(_) => 2,
            Self::Io(_) => 1,
        }
    }
}

impl fmt::Display for RemediationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TargetRunning => write!(
                f,
                "Cannot remediate while the target game is running. Close the game first."
            ),
            Self::InvalidTarget(msg)
            | Self::GuardBlocked(msg)
            | Self::InvalidPath(msg)
            | Self::Io(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for RemediationError {}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct QuarantineManifest {
    schema_version: u32,
    entries: Vec<ManifestEntry>,
}

impl Default for QuarantineManifest {
    fn default() -> Self {
        Self {
            schema_version: 1,
            entries: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestEntry {
    original_relative_path: String,
    quarantined_relative_path: String,
    sha256: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    is_directory: bool,
    timestamp_unix_s: u64,
}

fn now_unix_s() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn validate_rel_path(
    rel: &str,
    allow_gsa_quarantine_prefix: bool,
) -> Result<Vec<String>, RemediationError> {
    if rel.is_empty() || rel.len() > 256 || rel.contains('\0') || safe_relative_label(rel).is_none()
    {
        return Err(RemediationError::InvalidPath(format!(
            "Invalid relative target path: `{rel}`"
        )));
    }
    let path = Path::new(rel);
    if !path.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(RemediationError::InvalidPath(format!(
            "Relative target path contains unsupported components: `{rel}`"
        )));
    }
    let segments: Vec<String> = rel.split('/').map(str::to_owned).collect();
    if segments.is_empty() {
        return Err(RemediationError::InvalidPath("Empty relative path.".into()));
    }
    if !allow_gsa_quarantine_prefix && is_gsa_internal_dir(&segments[0].to_ascii_lowercase()) {
        return Err(RemediationError::InvalidPath(format!(
            "Refusing to target internal GSA directory: `{rel}`"
        )));
    }
    Ok(segments)
}

fn open_dir_pinned(path: &Path) -> Result<OwnedFd, RemediationError> {
    if !physical_syntax(path) || path == Path::new("/") {
        return Err(RemediationError::InvalidTarget(
            "Invalid game installation directory.".into(),
        ));
    }
    let mut dir_fd = openat(
        CWD,
        "/",
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|e| RemediationError::Io(format!("Could not open filesystem root: {e}")))?;

    for comp in path.components() {
        let Component::Normal(segment) = comp else {
            continue;
        };
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        dir_fd = openat(&dir_fd, segment, flags, Mode::empty()).map_err(|err| match err {
            Errno::NOENT => {
                RemediationError::InvalidTarget("Game installation directory not found.".into())
            }
            Errno::LOOP | Errno::NOTDIR => RemediationError::InvalidPath(
                "Refusing to follow symlink in game directory path.".into(),
            ),
            other => RemediationError::Io(format!("Could not open game directory: {other}")),
        })?;
    }
    Ok(dir_fd)
}

fn open_rel_dir(
    root_fd: &OwnedFd,
    segments: &[String],
    create: bool,
) -> Result<Option<OwnedFd>, RemediationError> {
    let mut cur = root_fd
        .try_clone()
        .map_err(|e| RemediationError::Io(format!("Could not duplicate directory fd: {e}")))?;
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    for seg in segments {
        match openat(&cur, seg, flags, Mode::empty()) {
            Ok(next) => cur = next,
            Err(Errno::NOENT) if !create => return Ok(None),
            Err(Errno::NOENT) => {
                match mkdirat(&cur, seg, Mode::RUSR | Mode::WUSR | Mode::XUSR) {
                    Ok(()) | Err(Errno::EXIST) => {}
                    Err(err) => {
                        return Err(RemediationError::Io(format!(
                            "Could not create directory `{seg}`: {err}"
                        )));
                    }
                }
                cur = openat(&cur, seg, flags, Mode::empty()).map_err(|err| match err {
                    Errno::LOOP | Errno::NOTDIR => RemediationError::InvalidPath(format!(
                        "Refusing to follow symlink at `{seg}`."
                    )),
                    other => RemediationError::Io(format!("Could not open `{seg}`: {other}")),
                })?;
            }
            Err(Errno::LOOP | Errno::NOTDIR) => {
                return Err(RemediationError::InvalidPath(format!(
                    "Refusing to follow symlink or non-directory at `{seg}`."
                )));
            }
            Err(other) => {
                return Err(RemediationError::Io(format!(
                    "Could not open directory `{seg}`: {other}"
                )));
            }
        }
    }
    Ok(Some(cur))
}

fn hash_regular_file(parent_fd: &OwnedFd, name: &str) -> Result<String, RemediationError> {
    let fd = openat(
        parent_fd,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|err| match err {
        Errno::LOOP => {
            RemediationError::InvalidPath(format!("Refusing to follow symlink `{name}`."))
        }
        other => RemediationError::Io(format!("Could not open `{name}`: {other}")),
    })?;
    let st =
        fstat(&fd).map_err(|e| RemediationError::Io(format!("Could not stat `{name}`: {e}")))?;
    if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
        return Err(RemediationError::InvalidPath(format!(
            "Refusing to remediate non-regular file `{name}`."
        )));
    }
    let mut file = File::from(fd);
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65_536];
    loop {
        let count = file
            .read(&mut buf)
            .map_err(|e| RemediationError::Io(format!("Could not read `{name}`: {e}")))?;
        if count == 0 {
            break;
        }
        hasher.update(&buf[..count]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn unique_dest_name(
    dir_fd: &OwnedFd,
    base_name: &str,
    suffix: Option<&str>,
) -> Result<String, RemediationError> {
    let first = match suffix {
        Some(suf) => format!("{base_name}{suf}"),
        None => base_name.to_owned(),
    };
    match statat(dir_fd, &first, AtFlags::SYMLINK_NOFOLLOW) {
        Err(Errno::NOENT) => return Ok(first),
        Ok(_) => {}
        Err(e) => {
            return Err(RemediationError::Io(format!(
                "Could not inspect `{first}`: {e}"
            )));
        }
    }
    for n in 1..1000u32 {
        let cand = match suffix {
            Some(suf) => format!("{base_name}{suf}.{n}"),
            None => format!("{base_name}.{n}"),
        };
        match statat(dir_fd, &cand, AtFlags::SYMLINK_NOFOLLOW) {
            Err(Errno::NOENT) => return Ok(cand),
            Ok(_) => continue,
            Err(e) => {
                return Err(RemediationError::Io(format!(
                    "Could not inspect `{cand}`: {e}"
                )));
            }
        }
    }
    Err(RemediationError::Io(format!(
        "Too many name collisions for `{base_name}`."
    )))
}

fn read_manifest(quarantine_fd: &OwnedFd) -> Result<QuarantineManifest, RemediationError> {
    let fd = match openat(
        quarantine_fd,
        MANIFEST_FILE,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::NOENT) => return Ok(QuarantineManifest::default()),
        Err(Errno::LOOP) => {
            return Err(RemediationError::InvalidPath(
                "Refusing to read symlinked quarantine manifest.".into(),
            ));
        }
        Err(e) => {
            return Err(RemediationError::Io(format!(
                "Could not open quarantine manifest: {e}"
            )));
        }
    };
    let st = fstat(&fd)
        .map_err(|e| RemediationError::Io(format!("Could not stat quarantine manifest: {e}")))?;
    if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
        return Err(RemediationError::InvalidPath(
            "Quarantine manifest is not a regular file.".into(),
        ));
    }
    let mut bytes = Vec::new();
    File::from(fd)
        .take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| RemediationError::Io(format!("Could not read quarantine manifest: {e}")))?;
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(RemediationError::Io(
            "Quarantine manifest exceeds size limit.".into(),
        ));
    }
    serde_json::from_slice(&bytes)
        .map_err(|e| RemediationError::Io(format!("Invalid quarantine manifest JSON: {e}")))
}

fn write_manifest(
    quarantine_fd: &OwnedFd,
    manifest: &QuarantineManifest,
) -> Result<(), RemediationError> {
    let mut json = serde_json::to_vec_pretty(manifest)
        .map_err(|e| RemediationError::Io(format!("Could not encode quarantine manifest: {e}")))?;
    json.push(b'\n');
    atomic::publish(quarantine_fd, MANIFEST_FILE, &json, true)
        .map(|_| ())
        .map_err(|e| RemediationError::Io(e.to_owned()))
}

fn check_guard_preflight(game_root: &Path) -> Result<(), RemediationError> {
    let guard = Guard::start(game_root);
    let summary = guard.finish(false);
    match summary.reason {
        Some(GuardReason::TargetRunning) => Err(RemediationError::TargetRunning),
        Some(GuardReason::InvalidTarget) => Err(RemediationError::InvalidTarget(
            "Invalid or unavailable game installation directory.".into(),
        )),
        Some(GuardReason::HostVisibility) | None => Ok(()),
        Some(GuardReason::MissingInsight | GuardReason::MonitorStale) => {
            Err(RemediationError::GuardBlocked(
                "Process guard could not verify that the target game is stopped.".into(),
            ))
        }
    }
}

fn strip_disabled_suffix(name: &str) -> Option<&str> {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".disabled") {
        let base = &name[..name.len() - ".disabled".len()];
        return (!base.is_empty()).then_some(base);
    }
    if let Some((prefix, suffix)) = lower.rsplit_once(".disabled.")
        && !prefix.is_empty()
        && !suffix.is_empty()
        && suffix.bytes().all(|b| b.is_ascii_digit())
    {
        return Some(&name[..prefix.len()]);
    }
    None
}

fn find_disabled_files(root_fd: &OwnedFd) -> Result<Vec<String>, RemediationError> {
    let mut found = Vec::new();
    let mut queue = VecDeque::from([(String::new(), 0usize)]);
    let mut dirs_seen = 0usize;
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;

    while let Some((rel_dir, depth)) = queue.pop_front() {
        dirs_seen += 1;
        if dirs_seen > 256 {
            break;
        }
        let segments: Vec<String> = if rel_dir.is_empty() {
            Vec::new()
        } else {
            rel_dir.split('/').map(str::to_owned).collect()
        };
        let Some(dir_fd) = open_rel_dir(root_fd, &segments, false)? else {
            continue;
        };
        let dir_iter = Dir::read_from(&dir_fd)
            .map_err(|e| RemediationError::Io(format!("Could not list directory: {e}")))?;
        let mut children = Vec::new();
        for entry in dir_iter {
            let Ok(entry) = entry else { continue };
            let raw = entry.file_name().to_bytes();
            if raw == b"." || raw == b".." {
                continue;
            }
            let Ok(name) = std::str::from_utf8(raw) else {
                continue;
            };
            children.push((name.to_owned(), entry.file_type()));
        }
        children.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, ftype) in children {
            let lower = name.to_ascii_lowercase();
            if ftype == FileType::Directory {
                if is_gsa_internal_dir(&lower) || depth >= 4 {
                    continue;
                }
                let next_rel = if rel_dir.is_empty() {
                    name
                } else {
                    format!("{rel_dir}/{name}")
                };
                if safe_relative_label(&next_rel).is_some() {
                    queue.push_back((next_rel, depth + 1));
                }
            } else if ftype == FileType::RegularFile && is_disabled_name(&lower) {
                let rel = if rel_dir.is_empty() {
                    name
                } else {
                    format!("{rel_dir}/{name}")
                };
                if safe_relative_label(&rel).is_some() {
                    found.push(rel);
                }
            }
        }
        let _ = flags;
    }
    Ok(found)
}

/// Perform user-triggered remediation on `game_root`.
///
/// When `files` is `None`:
/// - For `Disable` / `Quarantine`, performs a fresh read-only `mod_hygiene` scan
///   (passing `launcher_mod_indicator` if known) and targets all detected conflicts.
/// - For `Restore`, restores all entries in `.gsa-quarantine/manifest.json` and any
///   `*.disabled` / `*.disabled.<N>` files in the installation tree.
pub fn remediate(
    game_root: &Path,
    executable: Option<&Path>,
    action: RemediationAction,
    files: Option<&[String]>,
    dry_run: bool,
) -> Result<RemediationOutcome, RemediationError> {
    remediate_with_indicator(game_root, executable, false, action, files, dry_run)
}

/// Perform user-triggered remediation for a discovered [`crate::collection::Game`].
pub fn remediate_game(
    game: &crate::collection::Game,
    action: RemediationAction,
    files: Option<&[String]>,
    dry_run: bool,
) -> Result<RemediationOutcome, RemediationError> {
    check_guard_preflight(&game.installation)?;
    let indicator = if files.is_none() && action != RemediationAction::Restore {
        crate::collection::launcher_mod_indicator_for_game(game)
    } else {
        false
    };
    remediate_with_indicator(
        &game.installation,
        game.executable.as_deref(),
        indicator,
        action,
        files,
        dry_run,
    )
}

pub(crate) fn remediate_with_indicator(
    game_root: &Path,
    executable: Option<&Path>,
    launcher_mod_indicator: bool,
    action: RemediationAction,
    files: Option<&[String]>,
    dry_run: bool,
) -> Result<RemediationOutcome, RemediationError> {
    check_guard_preflight(game_root)?;

    let root_fd = open_dir_pinned(game_root)?;
    flock(&root_fd, FlockOperation::LockExclusive)
        .map_err(|e| RemediationError::Io(format!("Could not lock game directory: {e}")))?;

    match action {
        RemediationAction::Disable => {
            let targets = match files {
                Some(list) => list.to_vec(),
                None => scan_for_remediation(game_root, executable, launcher_mod_indicator)
                    .map(|r| r.artifacts.into_iter().map(|a| a.relative_path).collect())
                    .unwrap_or_default(),
            };
            disable_targets(&root_fd, &targets, dry_run)
        }
        RemediationAction::Quarantine => {
            let targets = match files {
                Some(list) => list.to_vec(),
                None => scan_for_remediation(game_root, executable, launcher_mod_indicator)
                    .map(|r| r.artifacts.into_iter().map(|a| a.relative_path).collect())
                    .unwrap_or_default(),
            };
            quarantine_targets(&root_fd, &targets, dry_run)
        }
        RemediationAction::Restore => restore_targets(&root_fd, files, dry_run),
    }
}

struct PreparedDisableTarget {
    rel: String,
    parent_fd: OwnedFd,
    file_name: String,
    dest_name: String,
    dest_rel: String,
    sha256: String,
}

fn disable_targets(
    root_fd: &OwnedFd,
    targets: &[String],
    dry_run: bool,
) -> Result<RemediationOutcome, RemediationError> {
    let mut prepared = Vec::new();
    let mut skipped = Vec::new();
    let mut seen = BTreeSet::new();

    // Pre-validate all targets before renaming anything on disk.
    for rel in targets {
        if !seen.insert(rel.clone()) {
            continue;
        }
        let segments = validate_rel_path(rel, false)?;
        let (parent_segs, file_name_slice) = segments.split_at(segments.len() - 1);
        let file_name = &file_name_slice[0];
        if is_disabled_name(&file_name.to_ascii_lowercase()) {
            return Err(RemediationError::InvalidPath(format!(
                "Target is already disabled: `{rel}`"
            )));
        }
        let Some(parent_fd) = open_rel_dir(root_fd, parent_segs, false)? else {
            return Err(RemediationError::InvalidPath(format!(
                "Target parent directory not found: `{rel}`"
            )));
        };
        let st = match statat(&parent_fd, file_name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(st) => st,
            Err(Errno::NOENT) => {
                return Err(RemediationError::InvalidPath(format!(
                    "Target file not found: `{rel}`"
                )));
            }
            Err(e) => {
                return Err(RemediationError::Io(format!(
                    "Could not inspect `{rel}`: {e}"
                )));
            }
        };
        match FileType::from_raw_mode(st.st_mode) {
            FileType::RegularFile => {}
            FileType::Directory if file_name.eq_ignore_ascii_case("reshade-shaders") => {
                skipped.push(format!(
                    "{rel}: companion directory skipped by disable (use quarantine to move)"
                ));
                continue;
            }
            _ => {
                return Err(RemediationError::InvalidPath(format!(
                    "Refusing to disable symlink or non-regular file: `{rel}`"
                )));
            }
        }
        let sha256 = hash_regular_file(&parent_fd, file_name)?;
        let dest_name = unique_dest_name(&parent_fd, file_name, Some(".disabled"))?;
        let dest_rel = if parent_segs.is_empty() {
            dest_name.clone()
        } else {
            format!("{}/{dest_name}", parent_segs.join("/"))
        };
        prepared.push(PreparedDisableTarget {
            rel: rel.clone(),
            parent_fd,
            file_name: file_name.clone(),
            dest_name,
            dest_rel,
            sha256,
        });
    }

    let mut processed = Vec::with_capacity(prepared.len());
    for item in prepared {
        if !dry_run {
            renameat_with(
                &item.parent_fd,
                &item.file_name,
                &item.parent_fd,
                &item.dest_name,
                RenameFlags::NOREPLACE,
            )
            .map_err(|e| RemediationError::Io(format!("Could not rename `{}`: {e}", item.rel)))?;
            atomic::sync_directory(&item.parent_fd)
                .map_err(|e| RemediationError::Io(e.to_owned()))?;
        }
        processed.push(RemediatedFile {
            relative_path: item.rel,
            destination_path: Some(item.dest_rel),
            sha256: Some(item.sha256),
            is_directory: false,
        });
    }

    Ok(RemediationOutcome {
        action: RemediationAction::Disable,
        dry_run,
        processed,
        skipped,
    })
}

struct PreparedQuarantineTarget {
    rel: String,
    parent_segs: Vec<String>,
    src_parent_fd: OwnedFd,
    file_name: String,
    is_directory: bool,
    sha256: Option<String>,
}

fn quarantine_targets(
    root_fd: &OwnedFd,
    targets: &[String],
    dry_run: bool,
) -> Result<RemediationOutcome, RemediationError> {
    if targets.is_empty() {
        return Ok(RemediationOutcome {
            action: RemediationAction::Quarantine,
            dry_run,
            processed: Vec::new(),
            skipped: Vec::new(),
        });
    }

    // Pre-validate existing .gsa-quarantine (if any) and every target before mutating disk.
    let existing_quarantine_fd = open_rel_dir(root_fd, &[QUARANTINE_DIR.to_owned()], false)?;
    let mut manifest = match &existing_quarantine_fd {
        Some(qfd) => read_manifest(qfd)?,
        None => QuarantineManifest::default(),
    };

    let mut prepared = Vec::new();
    let mut seen = BTreeSet::new();
    for rel in targets {
        if !seen.insert(rel.clone()) {
            continue;
        }
        let segments = validate_rel_path(rel, false)?;
        let (parent_segs, file_name_slice) = segments.split_at(segments.len() - 1);
        let file_name = &file_name_slice[0];
        if is_disabled_name(&file_name.to_ascii_lowercase()) {
            return Err(RemediationError::InvalidPath(format!(
                "Target is already disabled: `{rel}`"
            )));
        }
        let Some(src_parent_fd) = open_rel_dir(root_fd, parent_segs, false)? else {
            return Err(RemediationError::InvalidPath(format!(
                "Target parent directory not found: `{rel}`"
            )));
        };
        let st = match statat(&src_parent_fd, file_name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(st) => st,
            Err(Errno::NOENT) => {
                return Err(RemediationError::InvalidPath(format!(
                    "Target file not found: `{rel}`"
                )));
            }
            Err(e) => {
                return Err(RemediationError::Io(format!(
                    "Could not inspect `{rel}`: {e}"
                )));
            }
        };
        let is_directory = match FileType::from_raw_mode(st.st_mode) {
            FileType::RegularFile => false,
            FileType::Directory if file_name.eq_ignore_ascii_case("reshade-shaders") => true,
            _ => {
                return Err(RemediationError::InvalidPath(format!(
                    "Refusing to quarantine symlink or non-regular file: `{rel}`"
                )));
            }
        };
        let sha256 = if is_directory {
            None
        } else {
            Some(hash_regular_file(&src_parent_fd, file_name)?)
        };
        prepared.push(PreparedQuarantineTarget {
            rel: rel.clone(),
            parent_segs: parent_segs.to_vec(),
            src_parent_fd,
            file_name: file_name.clone(),
            is_directory,
            sha256,
        });
    }

    let quarantine_fd = if dry_run {
        existing_quarantine_fd
    } else {
        match existing_quarantine_fd {
            Some(qfd) => Some(qfd),
            None => open_rel_dir(root_fd, &[QUARANTINE_DIR.to_owned()], true)?,
        }
    };

    let mut processed = Vec::new();
    let skipped = Vec::new();
    let timestamp = now_unix_s();
    let mut moved_any = false;

    for item in prepared {
        let step: Result<String, RemediationError> = (|| {
            let dst_rel_in_q = if let Some(qfd) = &quarantine_fd {
                let dst_parent = open_rel_dir(qfd, &item.parent_segs, !dry_run)?;
                let dest_name = match &dst_parent {
                    Some(dp) => unique_dest_name(dp, &item.file_name, None)?,
                    None => item.file_name.clone(),
                };
                let q_rel = if item.parent_segs.is_empty() {
                    dest_name.clone()
                } else {
                    format!("{}/{dest_name}", item.parent_segs.join("/"))
                };
                if !dry_run {
                    let dp = dst_parent.expect("created quarantine parent");
                    if item.is_directory {
                        renameat(&item.src_parent_fd, &item.file_name, &dp, &dest_name).map_err(
                            |e| {
                                RemediationError::Io(format!(
                                    "Could not quarantine directory `{}`: {e}",
                                    item.rel
                                ))
                            },
                        )?;
                    } else {
                        renameat_with(
                            &item.src_parent_fd,
                            &item.file_name,
                            &dp,
                            &dest_name,
                            RenameFlags::NOREPLACE,
                        )
                        .map_err(|e| {
                            RemediationError::Io(format!(
                                "Could not quarantine `{}`: {e}",
                                item.rel
                            ))
                        })?;
                    }
                    moved_any = true;
                    atomic::sync_directory(&dp).map_err(|e| RemediationError::Io(e.to_owned()))?;
                    atomic::sync_directory(&item.src_parent_fd)
                        .map_err(|e| RemediationError::Io(e.to_owned()))?;
                }
                q_rel
            } else {
                item.rel.clone()
            };
            Ok(dst_rel_in_q)
        })();

        let dst_rel_in_q = match step {
            Ok(v) => v,
            Err(err) => {
                if !dry_run
                    && moved_any
                    && let Some(qfd) = &quarantine_fd
                {
                    let _ = write_manifest(qfd, &manifest);
                }
                return Err(err);
            }
        };

        let full_quarantine_rel = format!("{QUARANTINE_DIR}/{dst_rel_in_q}");
        if !dry_run {
            manifest.entries.push(ManifestEntry {
                original_relative_path: item.rel.clone(),
                quarantined_relative_path: dst_rel_in_q,
                sha256: item.sha256.clone(),
                is_directory: item.is_directory,
                timestamp_unix_s: timestamp,
            });
        }
        processed.push(RemediatedFile {
            relative_path: item.rel,
            destination_path: Some(full_quarantine_rel),
            sha256: item.sha256,
            is_directory: item.is_directory,
        });
    }

    if !dry_run && !processed.is_empty() {
        let qfd = quarantine_fd.expect("quarantine dir exists");
        write_manifest(&qfd, &manifest)?;
    }

    Ok(RemediationOutcome {
        action: RemediationAction::Quarantine,
        dry_run,
        processed,
        skipped,
    })
}

fn restore_targets(
    root_fd: &OwnedFd,
    files: Option<&[String]>,
    dry_run: bool,
) -> Result<RemediationOutcome, RemediationError> {
    if let Some(list) = files {
        for rel in list {
            validate_rel_path(rel, true)?;
        }
    }

    let mut processed = Vec::new();
    let mut skipped = Vec::new();
    let mut handled_requested = BTreeSet::new();

    // 1. Restore from .gsa-quarantine/manifest.json if present.
    if let Some(qfd) = open_rel_dir(root_fd, &[QUARANTINE_DIR.to_owned()], false)? {
        let manifest = read_manifest(&qfd)?;
        let mut remaining_entries = Vec::with_capacity(manifest.entries.len());
        let mut manifest_changed = false;

        for entry in manifest.entries {
            let matches_filter = files.is_none_or(|list| {
                list.iter().any(|f| {
                    f == &entry.original_relative_path
                        || f == &entry.quarantined_relative_path
                        || f == &format!("{QUARANTINE_DIR}/{}", entry.quarantined_relative_path)
                })
            });
            if !matches_filter {
                remaining_entries.push(entry);
                continue;
            }
            if let Some(list) = files {
                for f in list {
                    if f == &entry.original_relative_path
                        || f == &entry.quarantined_relative_path
                        || f == &format!("{QUARANTINE_DIR}/{}", entry.quarantined_relative_path)
                    {
                        handled_requested.insert(f.clone());
                    }
                }
            }

            let orig_segs = validate_rel_path(&entry.original_relative_path, false)?;
            let q_segs = validate_rel_path(&entry.quarantined_relative_path, false)?;
            let (q_parent_segs, q_name) = q_segs.split_at(q_segs.len() - 1);
            let q_name = &q_name[0];
            let (orig_parent_segs, orig_name) = orig_segs.split_at(orig_segs.len() - 1);
            let orig_name = &orig_name[0];

            let Some(q_parent_fd) = open_rel_dir(&qfd, q_parent_segs, false)? else {
                skipped.push(format!(
                    "{}: quarantined source directory missing",
                    entry.original_relative_path
                ));
                remaining_entries.push(entry);
                continue;
            };
            let q_st = match statat(&q_parent_fd, q_name, AtFlags::SYMLINK_NOFOLLOW) {
                Ok(st) => st,
                Err(Errno::NOENT) => {
                    skipped.push(format!(
                        "{}: quarantined file missing",
                        entry.original_relative_path
                    ));
                    remaining_entries.push(entry);
                    continue;
                }
                Err(e) => {
                    skipped.push(format!(
                        "{}: could not stat quarantined file ({e})",
                        entry.original_relative_path
                    ));
                    remaining_entries.push(entry);
                    continue;
                }
            };
            let q_type = FileType::from_raw_mode(q_st.st_mode);
            let valid_type = if entry.is_directory {
                q_type == FileType::Directory
            } else {
                q_type == FileType::RegularFile
            };
            if !valid_type {
                skipped.push(format!(
                    "{}: quarantined entry has unexpected file type (refusing symlink/non-regular)",
                    entry.original_relative_path
                ));
                remaining_entries.push(entry);
                continue;
            }

            // Check destination collision with SYMLINK_NOFOLLOW before moving!
            let dst_parent_fd = open_rel_dir(root_fd, orig_parent_segs, !dry_run)?;
            let collision = if let Some(dp) = &dst_parent_fd {
                match statat(dp, orig_name, AtFlags::SYMLINK_NOFOLLOW) {
                    Ok(_) => Some(format!(
                        "{}: destination already exists (refusing to overwrite)",
                        entry.original_relative_path
                    )),
                    Err(Errno::NOENT) => None,
                    Err(e) => Some(format!(
                        "{}: could not inspect destination ({e})",
                        entry.original_relative_path
                    )),
                }
            } else {
                None
            };

            if let Some(reason) = collision {
                skipped.push(reason);
                remaining_entries.push(entry);
                continue;
            }

            if !dry_run {
                let dp = dst_parent_fd.expect("destination parent created");
                if entry.is_directory {
                    renameat(&q_parent_fd, q_name, &dp, orig_name).map_err(|e| {
                        RemediationError::Io(format!(
                            "Could not restore directory `{}`: {e}",
                            entry.original_relative_path
                        ))
                    })?;
                } else {
                    renameat_with(&q_parent_fd, q_name, &dp, orig_name, RenameFlags::NOREPLACE)
                        .map_err(|e| {
                            RemediationError::Io(format!(
                                "Could not restore `{}`: {e}",
                                entry.original_relative_path
                            ))
                        })?;
                }
                atomic::sync_directory(&dp).map_err(|e| RemediationError::Io(e.to_owned()))?;
                atomic::sync_directory(&q_parent_fd)
                    .map_err(|e| RemediationError::Io(e.to_owned()))?;
                manifest_changed = true;
            }

            processed.push(RemediatedFile {
                relative_path: format!("{QUARANTINE_DIR}/{}", entry.quarantined_relative_path),
                destination_path: Some(entry.original_relative_path),
                sha256: entry.sha256,
                is_directory: entry.is_directory,
            });
        }

        if !dry_run && manifest_changed {
            let updated = QuarantineManifest {
                schema_version: manifest.schema_version,
                entries: remaining_entries,
            };
            write_manifest(&qfd, &updated)?;
        }
    }

    // 2. Restore *.disabled / *.disabled.<N> files.
    let all_disabled = find_disabled_files(root_fd)?;
    for disabled_rel in all_disabled {
        let segs = validate_rel_path(&disabled_rel, false)?;
        let (parent_segs, disabled_name_slice) = segs.split_at(segs.len() - 1);
        let disabled_name = &disabled_name_slice[0];
        let Some(orig_name) = strip_disabled_suffix(disabled_name) else {
            continue;
        };
        let orig_rel = if parent_segs.is_empty() {
            orig_name.to_owned()
        } else {
            format!("{}/{orig_name}", parent_segs.join("/"))
        };

        let matches_filter =
            files.is_none_or(|list| list.iter().any(|f| f == &disabled_rel || f == &orig_rel));
        if !matches_filter {
            continue;
        }
        if let Some(list) = files {
            for f in list {
                if f == &disabled_rel || f == &orig_rel {
                    handled_requested.insert(f.clone());
                }
            }
        }

        let Some(parent_fd) = open_rel_dir(root_fd, parent_segs, false)? else {
            continue;
        };
        match statat(&parent_fd, orig_name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(_) => {
                skipped.push(format!(
                    "{orig_rel}: destination already exists (refusing to overwrite from `{disabled_rel}`)"
                ));
                continue;
            }
            Err(Errno::NOENT) => {}
            Err(e) => {
                skipped.push(format!("{orig_rel}: could not inspect destination ({e})"));
                continue;
            }
        }
        let sha256 = hash_regular_file(&parent_fd, disabled_name)?;
        if !dry_run {
            renameat_with(
                &parent_fd,
                disabled_name,
                &parent_fd,
                orig_name,
                RenameFlags::NOREPLACE,
            )
            .map_err(|e| {
                RemediationError::Io(format!("Could not restore `{disabled_rel}`: {e}"))
            })?;
            atomic::sync_directory(&parent_fd).map_err(|e| RemediationError::Io(e.to_owned()))?;
        }
        processed.push(RemediatedFile {
            relative_path: disabled_rel,
            destination_path: Some(orig_rel),
            sha256: Some(sha256),
            is_directory: false,
        });
    }

    if let Some(list) = files {
        for f in list {
            if !handled_requested.contains(f) {
                skipped.push(format!("{f}: no quarantined or disabled artifact found"));
            }
        }
    }

    Ok(RemediationOutcome {
        action: RemediationAction::Restore,
        dry_run,
        processed,
        skipped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn disable_quarantine_and_restore_roundtrip_and_refuses_collisions_and_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("EasyAntiCheat")).unwrap();
        std::fs::create_dir_all(root.join("Binaries/Win64/plugins")).unwrap();
        std::fs::create_dir_all(root.join("Binaries/Win64/reshade-shaders")).unwrap();
        std::fs::write(root.join("Binaries/Win64/Game.exe"), b"MZ").unwrap();
        std::fs::write(root.join("Binaries/Win64/dxgi.dll"), b"proxy").unwrap();
        std::fs::write(root.join("Binaries/Win64/ReShade.ini"), b"[GENERAL]").unwrap();
        std::fs::write(root.join("Binaries/Win64/plugins/mod.asi"), b"asi").unwrap();
        std::fs::write(root.join("Binaries/Win64/reshade-shaders/fx.fx"), b"shader").unwrap();

        // Dry-run quarantine leaves filesystem untouched (no .gsa-quarantine created).
        let dry = remediate(root, None, RemediationAction::Quarantine, None, true).unwrap();
        assert!(dry.dry_run);
        assert_eq!(dry.processed.len(), 4);
        assert!(!root.join(".gsa-quarantine").exists());
        assert!(root.join("Binaries/Win64/dxgi.dll").exists());

        // Real quarantine moves all 4 (including companion reshade-shaders dir) & writes manifest.json.
        let q = remediate(root, None, RemediationAction::Quarantine, None, false).unwrap();
        assert!(!q.dry_run);
        assert_eq!(q.processed.len(), 4);
        assert!(!root.join("Binaries/Win64/dxgi.dll").exists());
        assert!(!root.join("Binaries/Win64/ReShade.ini").exists());
        assert!(!root.join("Binaries/Win64/plugins/mod.asi").exists());
        assert!(!root.join("Binaries/Win64/reshade-shaders").exists());

        let q_mode = std::fs::metadata(root.join(".gsa-quarantine"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(q_mode, 0o700);
        assert!(root.join(".gsa-quarantine/manifest.json").is_file());
        assert!(
            root.join(".gsa-quarantine/Binaries/Win64/dxgi.dll")
                .is_file()
        );
        assert!(
            root.join(".gsa-quarantine/Binaries/Win64/reshade-shaders/fx.fx")
                .is_file()
        );

        // Subsequent scan sees clean installation.
        assert!(scan_for_remediation(root, None, false).is_none());

        // Create a collision at dxgi.dll before restore -> restore must refuse/skip dxgi.dll!
        std::fs::write(root.join("Binaries/Win64/dxgi.dll"), b"new-dxgi").unwrap();
        let restored = remediate(root, None, RemediationAction::Restore, None, false).unwrap();
        assert_eq!(restored.skipped.len(), 1);
        assert!(restored.skipped[0].contains("Binaries/Win64/dxgi.dll"));
        assert_eq!(
            std::fs::read(root.join("Binaries/Win64/dxgi.dll")).unwrap(),
            b"new-dxgi"
        );
        // The other 3 restored cleanly.
        assert_eq!(restored.processed.len(), 3);
        assert!(root.join("Binaries/Win64/plugins/mod.asi").is_file());
        assert!(root.join("Binaries/Win64/reshade-shaders/fx.fx").is_file());

        // Test Disable + Restore on plugins/mod.asi.
        let dis = remediate(
            root,
            None,
            RemediationAction::Disable,
            Some(&["Binaries/Win64/plugins/mod.asi".into()]),
            false,
        )
        .unwrap();
        assert_eq!(dis.processed.len(), 1);
        assert_eq!(
            dis.processed[0].destination_path.as_deref(),
            Some("Binaries/Win64/plugins/mod.asi.disabled")
        );
        assert!(
            root.join("Binaries/Win64/plugins/mod.asi.disabled")
                .is_file()
        );
        assert!(!root.join("Binaries/Win64/plugins/mod.asi").exists());

        // Reject symlink targets and traversal paths.
        symlink("/etc/passwd", root.join("Binaries/Win64/evil.dll")).unwrap();
        assert!(matches!(
            remediate(
                root,
                None,
                RemediationAction::Disable,
                Some(&["Binaries/Win64/evil.dll".into()]),
                false
            ),
            Err(RemediationError::InvalidPath(_))
        ));
        assert!(matches!(
            remediate(
                root,
                None,
                RemediationAction::Disable,
                Some(&["../outside.dll".into()]),
                false
            ),
            Err(RemediationError::InvalidPath(_))
        ));
    }
}
