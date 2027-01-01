//! User-triggered, guarded, atomic remediation of conflicting mod/proxy files.
use gsa_collect::{
    collection::{
        Game,
        game_tree::{MAX_DEPTH as TREE_MAX_DEPTH, MAX_DIRS as TREE_MAX_DIRS, is_pruned_asset_dir},
        launcher_mod_indicator_for_game,
        mod_hygiene::{safe_relative_label, scan_for_remediation},
        selection::{is_disabled_name, is_gsa_internal_dir},
    },
    guard::{Guard, GuardReason},
};
use gsa_storage::{atomic, dir_entry_kind, open_user_dir_pinned, physical_syntax};
use rustix::{
    fd::OwnedFd,
    fs::{
        AtFlags, Dir, FileType, FlockOperation, Mode, OFlags, RenameFlags, flock, fstat, mkdirat,
        openat, renameat_with, statat,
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
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const QUARANTINE_DIR: &str = ".gsa-quarantine";
const MANIFEST_FILE: &str = "manifest.json";
const MANIFEST_SCHEMA_VERSION: u32 = 1;
const MAX_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;
// Modern upscaler DLLs (e.g. XeSS 2.x `libxess.dll`, DLSS Ray Reconstruction
// `nvngx_dlssd.dll`) routinely exceed 64 MiB; `hash_regular_file` streams in fixed 64 KiB chunks.
const MAX_HASH_FILE_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RemediationInventory {
    pub quarantined_files: Vec<String>,
    pub disabled_files: Vec<String>,
}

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
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pending: bool,
    timestamp_unix_s: u64,
}

fn quarantined_entry_exists(qfd: &OwnedFd, entry: &ManifestEntry) -> bool {
    let Ok(q_segs) = validate_rel_path(&entry.quarantined_relative_path, false) else {
        return false;
    };
    let (q_parent_segs, q_name) = q_segs.split_at(q_segs.len() - 1);
    let Ok(Some(q_parent_fd)) = open_rel_dir(qfd, q_parent_segs, false) else {
        return false;
    };
    match statat(&q_parent_fd, &q_name[0], AtFlags::SYMLINK_NOFOLLOW) {
        Ok(st) => {
            let ftype = FileType::from_raw_mode(st.st_mode);
            if entry.is_directory {
                ftype == FileType::Directory
            } else {
                ftype == FileType::RegularFile
            }
        }
        Err(_) => false,
    }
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
    open_user_dir_pinned(path, &[], false).map_err(|err| match err {
        Errno::NOENT | Errno::INVAL => {
            RemediationError::InvalidTarget("Game installation directory not found.".into())
        }
        Errno::LOOP | Errno::NOTDIR => RemediationError::InvalidPath(
            "Refusing to follow symlink in game directory path.".into(),
        ),
        other => RemediationError::Io(format!("Could not open game directory: {other}")),
    })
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
    if st.st_size < 0 || st.st_size as u64 > MAX_HASH_FILE_BYTES {
        return Err(RemediationError::Io(format!(
            "`{name}` exceeds the {} MiB hashing limit.",
            MAX_HASH_FILE_BYTES / (1024 * 1024)
        )));
    }
    let mut file = File::from(fd);
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65_536];
    let mut total: u64 = 0;
    loop {
        let count = file
            .read(&mut buf)
            .map_err(|e| RemediationError::Io(format!("Could not read `{name}`: {e}")))?;
        if count == 0 {
            break;
        }
        total = total.saturating_add(count as u64);
        if total > MAX_HASH_FILE_BYTES {
            return Err(RemediationError::Io(format!(
                "`{name}` exceeds the {} MiB hashing limit.",
                MAX_HASH_FILE_BYTES / (1024 * 1024)
            )));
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
    let manifest: QuarantineManifest = serde_json::from_slice(&bytes)
        .map_err(|e| RemediationError::Io(format!("Invalid quarantine manifest JSON: {e}")))?;
    if manifest.schema_version != MANIFEST_SCHEMA_VERSION {
        return Err(RemediationError::Io(format!(
            "Unsupported quarantine manifest schema_version {} (expected {MANIFEST_SCHEMA_VERSION}).",
            manifest.schema_version
        )));
    }
    Ok(manifest)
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum GuardPolicy {
    Strict,
    TestAllowHostVisibility,
}

struct ActiveGuard {
    guard: Guard,
    policy: GuardPolicy,
}

fn canonicalize_game_root(game_root: &Path) -> Result<PathBuf, RemediationError> {
    if !physical_syntax(game_root) || game_root == Path::new("/") {
        return Err(RemediationError::InvalidTarget(
            "Invalid game installation directory.".into(),
        ));
    }
    let canonical = std::fs::canonicalize(game_root).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            RemediationError::InvalidTarget("Game installation directory not found.".into())
        } else {
            RemediationError::Io(format!("Could not resolve game directory: {err}"))
        }
    })?;
    if canonical == Path::new("/") {
        return Err(RemediationError::InvalidTarget(
            "Invalid game installation directory.".into(),
        ));
    }
    Ok(canonical)
}

fn canonicalize_executable(
    raw_root: &Path,
    canonical_root: &Path,
    executable: Option<&Path>,
) -> Option<PathBuf> {
    let exe = executable?;
    if let Ok(rel) = exe.strip_prefix(raw_root) {
        Some(canonical_root.join(rel))
    } else {
        std::fs::canonicalize(exe)
            .ok()
            .or_else(|| Some(exe.to_path_buf()))
    }
}

impl ActiveGuard {
    fn start(game_root: &Path, policy: GuardPolicy) -> Result<Self, RemediationError> {
        let guard = match policy {
            GuardPolicy::Strict => Guard::start_strict(game_root),
            GuardPolicy::TestAllowHostVisibility => Guard::start(game_root),
        };
        let session = Self { guard, policy };
        session.check()?;
        Ok(session)
    }

    fn check(&self) -> Result<(), RemediationError> {
        if let Some(reason) = self.guard.recheck() {
            return map_guard_reason(reason, self.policy);
        }
        Ok(())
    }

    fn finish(self, failed: bool) -> Result<(), RemediationError> {
        let summary = self.guard.finish(failed);
        if let Some(reason) = summary.reason {
            return map_guard_reason(reason, self.policy);
        }
        Ok(())
    }
}

fn map_guard_reason(reason: GuardReason, policy: GuardPolicy) -> Result<(), RemediationError> {
    match reason {
        GuardReason::TargetRunning => Err(RemediationError::TargetRunning),
        GuardReason::InvalidTarget => Err(RemediationError::InvalidTarget(
            "Invalid or unavailable game installation directory.".into(),
        )),
        GuardReason::HostVisibility => {
            if policy == GuardPolicy::TestAllowHostVisibility {
                Ok(())
            } else {
                Err(RemediationError::GuardBlocked(
                    "Process guard cannot verify host processes inside a restricted namespace or container; refusing remediation.".into(),
                ))
            }
        }
        GuardReason::MissingInsight | GuardReason::MonitorStale => {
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

    while let Some((rel_dir, depth)) = queue.pop_front() {
        dirs_seen += 1;
        if dirs_seen > TREE_MAX_DIRS {
            tracing::warn!(
                dirs_seen,
                max_dirs = TREE_MAX_DIRS,
                "Disabled-file scan reached directory limit; some deeper disabled files may be omitted"
            );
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
            let Some(ftype) = dir_entry_kind(&dir_fd, &entry) else {
                continue;
            };
            children.push((name.to_owned(), ftype));
        }
        children.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, ftype) in children {
            let lower = name.to_ascii_lowercase();
            if ftype == FileType::Directory {
                let next_rel = if rel_dir.is_empty() {
                    name
                } else {
                    format!("{rel_dir}/{name}")
                };
                if is_gsa_internal_dir(&lower)
                    || depth >= TREE_MAX_DEPTH
                    || is_pruned_asset_dir(&next_rel.to_ascii_lowercase(), &lower)
                {
                    continue;
                }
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
    }
    Ok(found)
}

/// Inspect existing quarantined and disabled mod artifacts inside `game_root` read-only.
pub fn inspect_remediation_state(
    game_root: &Path,
) -> Result<RemediationInventory, RemediationError> {
    let root_fd = open_dir_pinned(game_root)?;
    let mut quarantined_files = Vec::new();
    if let Some(qfd) = open_rel_dir(&root_fd, &[QUARANTINE_DIR.to_owned()], false)? {
        let manifest = read_manifest(&qfd)?;
        for entry in manifest.entries {
            if !quarantined_entry_exists(&qfd, &entry)
                && (entry.pending || original_entry_matches(&root_fd, &entry))
            {
                continue;
            }
            if validate_rel_path(&entry.original_relative_path, false).is_ok() {
                quarantined_files.push(entry.original_relative_path);
            }
        }
    }
    quarantined_files.sort();
    quarantined_files.dedup();

    let mut disabled_files = find_disabled_files(&root_fd)?;
    disabled_files.sort();
    disabled_files.dedup();

    Ok(RemediationInventory {
        quarantined_files,
        disabled_files,
    })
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

/// Test-only seam allowing unit and integration tests inside restricted container
/// namespaces to verify quarantine/disable/restore/SHA-256 roundtrips without
/// disabling `HostVisibility` fail-closed enforcement in `remediate()`.
#[doc(hidden)]
pub fn remediate_with_test_guard(
    game_root: &Path,
    executable: Option<&Path>,
    action: RemediationAction,
    files: Option<&[String]>,
    dry_run: bool,
) -> Result<RemediationOutcome, RemediationError> {
    remediate_internal(
        game_root,
        executable,
        false,
        action,
        files,
        dry_run,
        GuardPolicy::TestAllowHostVisibility,
    )
}

/// Perform user-triggered remediation for a discovered [`gsa_collect::collection::Game`].
pub fn remediate_game(
    game: &Game,
    action: RemediationAction,
    files: Option<&[String]>,
    dry_run: bool,
) -> Result<RemediationOutcome, RemediationError> {
    let canonical_root = canonicalize_game_root(&game.installation)?;
    let canonical_exe = canonicalize_executable(
        &game.installation,
        &canonical_root,
        game.executable.as_deref(),
    );
    let guard = ActiveGuard::start(&canonical_root, GuardPolicy::Strict)?;
    let indicator = if files.is_none() && action != RemediationAction::Restore {
        launcher_mod_indicator_for_game(game)
    } else {
        false
    };
    remediate_with_active_guard(
        guard,
        &canonical_root,
        canonical_exe.as_deref(),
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
    remediate_internal(
        game_root,
        executable,
        launcher_mod_indicator,
        action,
        files,
        dry_run,
        GuardPolicy::Strict,
    )
}

fn remediate_internal(
    game_root: &Path,
    executable: Option<&Path>,
    launcher_mod_indicator: bool,
    action: RemediationAction,
    files: Option<&[String]>,
    dry_run: bool,
    policy: GuardPolicy,
) -> Result<RemediationOutcome, RemediationError> {
    let canonical_root = canonicalize_game_root(game_root)?;
    let canonical_exe = canonicalize_executable(game_root, &canonical_root, executable);
    let guard = ActiveGuard::start(&canonical_root, policy)?;
    remediate_with_active_guard(
        guard,
        &canonical_root,
        canonical_exe.as_deref(),
        launcher_mod_indicator,
        action,
        files,
        dry_run,
    )
}

fn remediate_with_active_guard(
    guard: ActiveGuard,
    game_root: &Path,
    executable: Option<&Path>,
    launcher_mod_indicator: bool,
    action: RemediationAction,
    files: Option<&[String]>,
    dry_run: bool,
) -> Result<RemediationOutcome, RemediationError> {
    let outcome = (|| {
        guard.check()?;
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
                disable_targets(&guard, &root_fd, &targets, dry_run)
            }
            RemediationAction::Quarantine => {
                let targets = match files {
                    Some(list) => list.to_vec(),
                    None => scan_for_remediation(game_root, executable, launcher_mod_indicator)
                        .map(|r| r.artifacts.into_iter().map(|a| a.relative_path).collect())
                        .unwrap_or_default(),
                };
                quarantine_targets(&guard, &root_fd, &targets, dry_run)
            }
            RemediationAction::Restore => restore_targets(&guard, &root_fd, files, dry_run),
        }
    })();

    let finish_res = guard.finish(outcome.is_err());
    match outcome {
        Ok(res) => {
            finish_res?;
            tracing::info!(
                ?action,
                dry_run,
                processed = res.processed.len(),
                skipped = res.skipped.len(),
                "remediation completed"
            );
            Ok(res)
        }
        Err(err) => {
            tracing::warn!(?action, dry_run, "remediation failed");
            Err(err)
        }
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
    guard: &ActiveGuard,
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
            guard.check()?;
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
    guard: &ActiveGuard,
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

    for item in prepared {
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
                guard.check()?;
                let dp = dst_parent.ok_or_else(|| {
                    RemediationError::Io("Missing created quarantine parent directory".into())
                })?;
                // Write-ahead: persist pending manifest entry BEFORE moving the file so a
                // crash or kill right after rename never strands a file without a manifest entry.
                manifest.entries.push(ManifestEntry {
                    original_relative_path: item.rel.clone(),
                    quarantined_relative_path: q_rel.clone(),
                    sha256: item.sha256.clone(),
                    is_directory: item.is_directory,
                    pending: true,
                    timestamp_unix_s: timestamp,
                });
                write_manifest(qfd, &manifest)?;

                let move_res = renameat_with(
                    &item.src_parent_fd,
                    &item.file_name,
                    &dp,
                    &dest_name,
                    RenameFlags::NOREPLACE,
                )
                .map_err(|e| {
                    if item.is_directory {
                        RemediationError::Io(format!(
                            "Could not quarantine directory `{}`: {e}",
                            item.rel
                        ))
                    } else {
                        RemediationError::Io(format!("Could not quarantine `{}`: {e}", item.rel))
                    }
                });
                if let Err(err) = move_res {
                    manifest.entries.pop();
                    let _ = write_manifest(qfd, &manifest);
                    return Err(err);
                }

                atomic::sync_directory(&dp).map_err(|e| RemediationError::Io(e.to_owned()))?;
                atomic::sync_directory(&item.src_parent_fd)
                    .map_err(|e| RemediationError::Io(e.to_owned()))?;

                if let Some(last) = manifest.entries.last_mut() {
                    last.pending = false;
                }
                write_manifest(qfd, &manifest)?;
            }
            q_rel
        } else {
            item.rel.clone()
        };

        let full_quarantine_rel = format!("{QUARANTINE_DIR}/{dst_rel_in_q}");
        processed.push(RemediatedFile {
            relative_path: item.rel,
            destination_path: Some(full_quarantine_rel),
            sha256: item.sha256,
            is_directory: item.is_directory,
        });
    }

    Ok(RemediationOutcome {
        action: RemediationAction::Quarantine,
        dry_run,
        processed,
        skipped,
    })
}

fn original_entry_matches(root_fd: &OwnedFd, entry: &ManifestEntry) -> bool {
    let Ok(orig_segs) = validate_rel_path(&entry.original_relative_path, false) else {
        return false;
    };
    let (orig_parent_segs, orig_name) = orig_segs.split_at(orig_segs.len() - 1);
    let Ok(Some(orig_parent_fd)) = open_rel_dir(root_fd, orig_parent_segs, false) else {
        return false;
    };
    let Ok(st) = statat(&orig_parent_fd, &orig_name[0], AtFlags::SYMLINK_NOFOLLOW) else {
        return false;
    };
    let ftype = FileType::from_raw_mode(st.st_mode);
    if entry.is_directory {
        return ftype == FileType::Directory;
    }
    if ftype != FileType::RegularFile {
        return false;
    }
    let Some(expected_sha) = entry.sha256.as_deref() else {
        return false;
    };
    hash_regular_file(&orig_parent_fd, &orig_name[0])
        .is_ok_and(|actual| actual.eq_ignore_ascii_case(expected_sha))
}

fn restore_targets(
    guard: &ActiveGuard,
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
        let schema_version = manifest.schema_version;
        let mut remaining_entries = Vec::with_capacity(manifest.entries.len());
        let mut manifest_changed = false;
        let entries_all = manifest.entries;

        for (idx, entry) in entries_all.iter().cloned().enumerate() {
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

            let mut moved_this_entry = false;
            let mut drop_stale_entry = false;
            let step: Result<Option<RemediatedFile>, RemediationError> = (|| {
                let orig_segs = validate_rel_path(&entry.original_relative_path, false)?;
                let q_segs = validate_rel_path(&entry.quarantined_relative_path, false)?;
                let (q_parent_segs, q_name) = q_segs.split_at(q_segs.len() - 1);
                let q_name = &q_name[0];
                let (orig_parent_segs, orig_name) = orig_segs.split_at(orig_segs.len() - 1);
                let orig_name = &orig_name[0];

                let Some(q_parent_fd) = open_rel_dir(&qfd, q_parent_segs, false)? else {
                    if entry.pending || original_entry_matches(root_fd, &entry) {
                        drop_stale_entry = true;
                        manifest_changed = true;
                        return Ok(None);
                    }
                    skipped.push(format!(
                        "{}: quarantined source directory missing",
                        entry.original_relative_path
                    ));
                    return Ok(None);
                };
                let q_st = match statat(&q_parent_fd, q_name, AtFlags::SYMLINK_NOFOLLOW) {
                    Ok(st) => st,
                    Err(Errno::NOENT) => {
                        if entry.pending || original_entry_matches(root_fd, &entry) {
                            drop_stale_entry = true;
                            manifest_changed = true;
                            return Ok(None);
                        }
                        skipped.push(format!(
                            "{}: quarantined file missing",
                            entry.original_relative_path
                        ));
                        return Ok(None);
                    }
                    Err(e) => {
                        skipped.push(format!(
                            "{}: could not stat quarantined file ({e})",
                            entry.original_relative_path
                        ));
                        return Ok(None);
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
                    return Ok(None);
                }

                if !entry.is_directory {
                    let Some(expected_sha) = entry.sha256.as_deref() else {
                        skipped.push(format!(
                            "{}: missing SHA-256 digest in quarantine manifest (refusing to restore)",
                            entry.original_relative_path
                        ));
                        return Ok(None);
                    };
                    let actual_sha = hash_regular_file(&q_parent_fd, q_name)?;
                    if !actual_sha.eq_ignore_ascii_case(expected_sha) {
                        skipped.push(format!(
                            "{}: SHA-256 mismatch (refusing to restore modified quarantine file)",
                            entry.original_relative_path
                        ));
                        return Ok(None);
                    }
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
                    return Ok(None);
                }

                if !dry_run {
                    guard.check()?;
                    let dp = dst_parent_fd.ok_or_else(|| {
                        RemediationError::Io("Missing created destination parent directory".into())
                    })?;
                    renameat_with(&q_parent_fd, q_name, &dp, orig_name, RenameFlags::NOREPLACE)
                        .map_err(|e| {
                            if entry.is_directory {
                                RemediationError::Io(format!(
                                    "Could not restore directory `{}`: {e}",
                                    entry.original_relative_path
                                ))
                            } else {
                                RemediationError::Io(format!(
                                    "Could not restore `{}`: {e}",
                                    entry.original_relative_path
                                ))
                            }
                        })?;
                    moved_this_entry = true;
                    manifest_changed = true;
                    atomic::sync_directory(&dp).map_err(|e| RemediationError::Io(e.to_owned()))?;
                    atomic::sync_directory(&q_parent_fd)
                        .map_err(|e| RemediationError::Io(e.to_owned()))?;
                }

                Ok(Some(RemediatedFile {
                    relative_path: format!("{QUARANTINE_DIR}/{}", entry.quarantined_relative_path),
                    destination_path: Some(entry.original_relative_path.clone()),
                    sha256: entry.sha256.clone(),
                    is_directory: entry.is_directory,
                }))
            })();

            match step {
                Ok(Some(remediated)) => {
                    processed.push(remediated);
                    // Persist updated manifest after each restored file so a crash mid-batch
                    // never leaves already-restored entries stranded in manifest.json.
                    if !dry_run && moved_this_entry {
                        let mut persisted = remaining_entries.clone();
                        persisted.extend(entries_all[idx + 1..].iter().cloned());
                        let updated = QuarantineManifest {
                            schema_version,
                            entries: persisted,
                        };
                        write_manifest(&qfd, &updated)?;
                        manifest_changed = false;
                    }
                }
                Ok(None) => {
                    if !drop_stale_entry {
                        remaining_entries.push(entry);
                    }
                }
                Err(err) => {
                    if !dry_run && manifest_changed {
                        if !moved_this_entry {
                            remaining_entries.push(entry);
                        }
                        remaining_entries.extend(entries_all[idx + 1..].iter().cloned());
                        let updated = QuarantineManifest {
                            schema_version,
                            entries: remaining_entries,
                        };
                        let _ = write_manifest(&qfd, &updated);
                    }
                    return Err(err);
                }
            }
        }

        if !dry_run && manifest_changed {
            let updated = QuarantineManifest {
                schema_version,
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
            guard.check()?;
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
        let dry = remediate_with_test_guard(root, None, RemediationAction::Quarantine, None, true)
            .unwrap();
        assert!(dry.dry_run);
        assert_eq!(dry.processed.len(), 4);
        assert!(!root.join(".gsa-quarantine").exists());
        assert!(root.join("Binaries/Win64/dxgi.dll").exists());

        // Real quarantine moves all 4 (including companion reshade-shaders dir) & writes manifest.json.
        let q = remediate_with_test_guard(root, None, RemediationAction::Quarantine, None, false)
            .unwrap();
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

        let inv = inspect_remediation_state(root).unwrap();
        assert_eq!(
            inv.quarantined_files,
            vec![
                "Binaries/Win64/ReShade.ini",
                "Binaries/Win64/dxgi.dll",
                "Binaries/Win64/plugins/mod.asi",
                "Binaries/Win64/reshade-shaders",
            ]
        );
        assert!(inv.disabled_files.is_empty());

        // Subsequent scan sees clean installation.
        assert!(scan_for_remediation(root, None, false).is_none());

        // Create a collision at dxgi.dll before restore -> restore must refuse/skip dxgi.dll!
        std::fs::write(root.join("Binaries/Win64/dxgi.dll"), b"new-dxgi").unwrap();
        let restored =
            remediate_with_test_guard(root, None, RemediationAction::Restore, None, false).unwrap();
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

        // Test Disable + inspect_remediation_state + Restore on plugins/mod.asi.
        let dis = remediate_with_test_guard(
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
        let inv2 = inspect_remediation_state(root).unwrap();
        assert_eq!(inv2.quarantined_files, vec!["Binaries/Win64/dxgi.dll"]);
        assert_eq!(
            inv2.disabled_files,
            vec!["Binaries/Win64/plugins/mod.asi.disabled"]
        );

        // Reject symlink targets and traversal paths.
        symlink("/etc/passwd", root.join("Binaries/Win64/evil.dll")).unwrap();
        assert!(matches!(
            remediate_with_test_guard(
                root,
                None,
                RemediationAction::Disable,
                Some(&["Binaries/Win64/evil.dll".into()]),
                false
            ),
            Err(RemediationError::InvalidPath(_))
        ));
        assert!(matches!(
            remediate_with_test_guard(
                root,
                None,
                RemediationAction::Disable,
                Some(&["../outside.dll".into()]),
                false
            ),
            Err(RemediationError::InvalidPath(_))
        ));
    }

    #[test]
    fn host_visibility_fails_closed_in_strict_mode_and_live_remediate_matches() {
        assert!(matches!(
            map_guard_reason(GuardReason::HostVisibility, GuardPolicy::Strict),
            Err(RemediationError::GuardBlocked(_))
        ));
        assert!(
            map_guard_reason(
                GuardReason::HostVisibility,
                GuardPolicy::TestAllowHostVisibility
            )
            .is_ok()
        );

        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::write(root.join("Game.exe"), b"MZ").unwrap();
        std::fs::write(root.join("dxgi.dll"), b"proxy").unwrap();
        let live_res = remediate(
            root,
            None,
            RemediationAction::Quarantine,
            Some(&["dxgi.dll".into()]),
            true,
        );
        let guard = Guard::start_strict(root);
        let summary = guard.finish(false);
        if summary.reason == Some(GuardReason::HostVisibility) {
            assert!(matches!(live_res, Err(RemediationError::GuardBlocked(_))));
        } else if summary.reason.is_none() {
            assert!(live_res.is_ok());
        }
    }

    #[test]
    fn restore_verifies_sha256_and_manifest_schema_version_and_flushes_on_partial_failure() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::write(root.join("Game.exe"), b"MZ").unwrap();
        std::fs::write(root.join("dxgi.dll"), b"original-dxgi").unwrap();
        std::fs::write(root.join("winmm.dll"), b"original-winmm").unwrap();

        remediate_with_test_guard(
            root,
            None,
            RemediationAction::Quarantine,
            Some(&["dxgi.dll".into(), "winmm.dll".into()]),
            false,
        )
        .unwrap();

        // Tamper with quarantined dxgi.dll -> restore must refuse dxgi.dll while restoring winmm.dll.
        std::fs::write(root.join(".gsa-quarantine/dxgi.dll"), b"tampered-dxgi").unwrap();
        let res =
            remediate_with_test_guard(root, None, RemediationAction::Restore, None, false).unwrap();
        assert!(!root.join("dxgi.dll").exists());
        assert_eq!(
            std::fs::read(root.join("winmm.dll")).unwrap(),
            b"original-winmm"
        );
        assert_eq!(res.processed.len(), 1);
        assert_eq!(res.skipped.len(), 1);
        assert!(res.skipped[0].contains("SHA-256"), "{:?}", res.skipped);

        // Manifest must retain only dxgi.dll.
        let inv = inspect_remediation_state(root).unwrap();
        assert_eq!(inv.quarantined_files, vec!["dxgi.dll"]);

        // Invalid manifest schema_version must be rejected.
        std::fs::write(
            root.join(".gsa-quarantine/manifest.json"),
            r#"{"schema_version":2,"entries":[]}"#,
        )
        .unwrap();
        assert!(matches!(
            remediate_with_test_guard(root, None, RemediationAction::Restore, None, false),
            Err(RemediationError::Io(msg)) if msg.contains("schema_version")
        ));
        assert!(matches!(
            inspect_remediation_state(root),
            Err(RemediationError::Io(msg)) if msg.contains("schema_version")
        ));
    }

    #[test]
    fn remediation_and_inspect_support_symlinked_game_drive_ancestors() {
        let tmp = tempfile::tempdir().unwrap();
        let real_drive = tmp.path().join("mnt/nvme/Games/MyGame");
        std::fs::create_dir_all(&real_drive).unwrap();
        let sym_drive = tmp.path().join("game_drive");
        symlink(tmp.path().join("mnt/nvme/Games"), &sym_drive).unwrap();

        let game_root = sym_drive.join("MyGame");
        std::fs::write(game_root.join("Game.exe"), b"MZ").unwrap();
        std::fs::write(game_root.join("dxgi.dll"), b"proxy").unwrap();

        remediate_with_test_guard(
            &game_root,
            None,
            RemediationAction::Quarantine,
            Some(&["dxgi.dll".into()]),
            false,
        )
        .unwrap();
        let inv = inspect_remediation_state(&game_root).unwrap();
        assert_eq!(inv.quarantined_files, vec!["dxgi.dll"]);

        remediate_with_test_guard(&game_root, None, RemediationAction::Restore, None, false)
            .unwrap();
        assert!(game_root.join("dxgi.dll").is_file());
    }

    #[test]
    fn write_ahead_pending_manifest_entries_recover_cleanly_after_crash() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let qdir = root.join(QUARANTINE_DIR);
        std::fs::create_dir_all(&qdir).unwrap();

        // Simulate two crash windows in .gsa-quarantine/manifest.json:
        // 1. `moved.dll`: crashed after rename, before clearing `pending: true` (file is in quarantine).
        // 2. `unmoved.dll`: crashed after write-ahead manifest write, before rename (file never moved).
        let payload = b"synthetic-moved-proxy-dll";
        std::fs::write(qdir.join("moved.dll"), payload).unwrap();
        let digest: String = Sha256::digest(payload)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let manifest = QuarantineManifest {
            schema_version: 1,
            entries: vec![
                ManifestEntry {
                    original_relative_path: "moved.dll".into(),
                    quarantined_relative_path: "moved.dll".into(),
                    sha256: Some(digest),
                    is_directory: false,
                    pending: true,
                    timestamp_unix_s: 1234,
                },
                ManifestEntry {
                    original_relative_path: "unmoved.dll".into(),
                    quarantined_relative_path: "unmoved.dll".into(),
                    sha256: Some("0".repeat(64)),
                    is_directory: false,
                    pending: true,
                    timestamp_unix_s: 1234,
                },
            ],
        };
        std::fs::write(
            qdir.join(MANIFEST_FILE),
            serde_json::to_string_pretty(&manifest).unwrap(),
        )
        .unwrap();

        // Inventory surfaces the moved pending file and ignores the unmoved intent.
        let inv = inspect_remediation_state(root).unwrap();
        assert_eq!(inv.quarantined_files, vec!["moved.dll"]);

        // Restore recovers `moved.dll` with SHA-256 verification and cleans up the stale `unmoved.dll` entry.
        let restored =
            remediate_with_test_guard(root, None, RemediationAction::Restore, None, false).unwrap();
        assert_eq!(restored.processed.len(), 1);
        assert_eq!(
            restored.processed[0].destination_path.as_deref(),
            Some("moved.dll")
        );
        assert!(restored.skipped.is_empty());
        assert_eq!(std::fs::read(root.join("moved.dll")).unwrap(), payload);

        let inv_after = inspect_remediation_state(root).unwrap();
        assert!(inv_after.quarantined_files.is_empty());
        let manifest_after: QuarantineManifest =
            serde_json::from_slice(&std::fs::read(qdir.join(MANIFEST_FILE)).unwrap()).unwrap();
        assert!(manifest_after.entries.is_empty());

        // 3. Simulate a crash mid-restore: file already moved back to original with matching SHA,
        //    missing from quarantine, still present in manifest.json -> Restore drops stale entry cleanly.
        let already_back_manifest = QuarantineManifest {
            schema_version: 1,
            entries: vec![ManifestEntry {
                original_relative_path: "moved.dll".into(),
                quarantined_relative_path: "moved.dll".into(),
                sha256: Some(
                    Sha256::digest(payload)
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect(),
                ),
                is_directory: false,
                pending: false,
                timestamp_unix_s: 1234,
            }],
        };
        std::fs::write(
            qdir.join(MANIFEST_FILE),
            serde_json::to_string_pretty(&already_back_manifest).unwrap(),
        )
        .unwrap();
        let cleanup =
            remediate_with_test_guard(root, None, RemediationAction::Restore, None, false).unwrap();
        assert!(cleanup.skipped.is_empty());
        let manifest_clean: QuarantineManifest =
            serde_json::from_slice(&std::fs::read(qdir.join(MANIFEST_FILE)).unwrap()).unwrap();
        assert!(manifest_clean.entries.is_empty());
    }

    #[test]
    fn remediation_handles_large_upscaler_dlls_above_64_mib_and_caps_at_limit() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::write(root.join("Game.exe"), b"MZ").unwrap();

        // Sparse 65 MiB libxess.dll exceeds the former 64 MiB hashing cap without allocating disk blocks.
        let large_size = 65 * 1024 * 1024u64;
        File::create(root.join("libxess.dll"))
            .unwrap()
            .set_len(large_size)
            .unwrap();

        let quarantined = remediate_with_test_guard(
            root,
            None,
            RemediationAction::Quarantine,
            Some(&["libxess.dll".into()]),
            false,
        )
        .unwrap();
        assert_eq!(quarantined.processed.len(), 1);
        assert_eq!(
            quarantined.processed[0].sha256.as_deref().map(str::len),
            Some(64)
        );
        assert!(!root.join("libxess.dll").exists());
        assert!(root.join(QUARANTINE_DIR).join("libxess.dll").is_file());

        let restored =
            remediate_with_test_guard(root, None, RemediationAction::Restore, None, false).unwrap();
        assert_eq!(restored.processed.len(), 1);
        assert!(restored.skipped.is_empty());
        assert_eq!(
            std::fs::metadata(root.join("libxess.dll")).unwrap().len(),
            large_size
        );

        // Files strictly above the new 512 MiB cap are still rejected clearly.
        File::create(root.join("huge.dll"))
            .unwrap()
            .set_len(MAX_HASH_FILE_BYTES + 1)
            .unwrap();
        assert!(matches!(
            remediate_with_test_guard(
                root,
                None,
                RemediationAction::Quarantine,
                Some(&["huge.dll".into()]),
                false,
            ),
            Err(RemediationError::Io(msg)) if msg.contains("512 MiB hashing limit")
        ));
    }
}
