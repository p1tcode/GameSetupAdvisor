use super::*;
use gsa_collect::collection::AutomaticReport;
use gsa_core::model::{AnalysisStatus, GameId};
use gsa_storage::{
    atomic::{publish, random_name, sync_directory},
    open_user_dir_pinned, physical_syntax,
};
use rustix::{
    fd::OwnedFd,
    fs::{AtFlags, Dir, FileType, Mode, OFlags, openat, statat, unlinkat},
    io::Errno,
};
use std::{
    collections::BTreeMap,
    fs::File,
    io::Read,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};
use tracing::warn;

const MAX_SNAPSHOT: u64 = 4 * 1024 * 1024;
const MAX_LIST_BYTES: usize = 64 * 1024 * 1024;
const MAX_LIST_SNAPSHOTS: usize = 1024;
const MAX_DIR_ENTRIES: usize = 4096;
const MAX_STAT_CACHE_ENTRIES: usize = 2048;
/// Only trust stat-fingerprint cache hits when the file's mtime is strictly older
/// than this window to avoid same-tick coarse-clock tampering ("racy stat").
const RACY_STAT_WINDOW_SECS: i64 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct StatStamp {
    dev: u64,
    ino: u64,
    size: u64,
    mtime_sec: i64,
    mtime_nsec: u64,
    ctime_sec: i64,
    ctime_nsec: u64,
}

impl StatStamp {
    fn from_stat(st: &rustix::fs::Stat) -> Self {
        Self {
            dev: st.st_dev,
            ino: st.st_ino,
            size: u64::try_from(st.st_size).unwrap_or(u64::MAX),
            mtime_sec: st.st_mtime,
            mtime_nsec: st.st_mtime_nsec,
            ctime_sec: st.st_ctime,
            ctime_nsec: st.st_ctime_nsec,
        }
    }

    fn from_metadata(m: &std::fs::Metadata) -> Self {
        Self {
            dev: m.dev(),
            ino: m.ino(),
            size: m.len(),
            mtime_sec: m.mtime(),
            mtime_nsec: u64::try_from(m.mtime_nsec()).unwrap_or(0),
            ctime_sec: m.ctime(),
            ctime_nsec: u64::try_from(m.ctime_nsec()).unwrap_or(0),
        }
    }

    fn is_racy_clean(self, now_sec: i64) -> bool {
        now_sec.saturating_sub(self.mtime_sec) >= RACY_STAT_WINDOW_SECS
            && now_sec.saturating_sub(self.ctime_sec) >= RACY_STAT_WINDOW_SECS
    }
}

#[derive(Clone)]
struct CachedStatMeta {
    stamp: StatStamp,
    sha256: [u8; 32],
    game_id: Option<String>,
    verified: bool,
}

type StatShaCache = BTreeMap<(PathBuf, Id), CachedStatMeta>;

fn stat_sha_cache() -> &'static Mutex<StatShaCache> {
    static CACHE: OnceLock<Mutex<StatShaCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn lookup_stat_meta(
    root: &Path,
    id: &Id,
    stamp: StatStamp,
    now_sec: i64,
) -> Option<([u8; 32], Option<String>, bool)> {
    if !stamp.is_racy_clean(now_sec) {
        return None;
    }
    let guard = stat_sha_cache()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard
        .get(&(root.to_path_buf(), id.clone()))
        .filter(|cached| cached.stamp == stamp)
        .map(|cached| (cached.sha256, cached.game_id.clone(), cached.verified))
}

fn record_stat_meta(
    root: &Path,
    id: &Id,
    stamp: StatStamp,
    sha256: [u8; 32],
    game_id: Option<String>,
    verified: bool,
) {
    let mut guard = stat_sha_cache()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let key = (root.to_path_buf(), id.clone());
    let preserved_game_id = if let Some(existing) = guard.get(&key)
        && existing.stamp == stamp
    {
        if !verified && existing.verified {
            return;
        }
        game_id.or_else(|| existing.game_id.clone())
    } else {
        game_id
    };
    if guard.len() >= MAX_STAT_CACHE_ENTRIES {
        guard.clear();
    }
    guard.insert(
        key,
        CachedStatMeta {
            stamp,
            sha256,
            game_id: preserved_game_id,
            verified,
        },
    );
}

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or(0)
}
/// Input to a cached snapshot scan callback in [`Store::list_visiting_cached`]
/// and [`Store::scan_cached`].
#[doc(hidden)]
pub enum SnapshotLookup<'a> {
    /// Check whether `(id, file_sha256)` is already verified in caller cache.
    Probe(&'a Id, [u8; 32]),
    /// Newly decoded and fully validated snapshot following a cache miss.
    Decoded(&'a Snapshot, [u8; 32]),
}

pub struct Store {
    data: PathBuf,
    state: PathBuf,
}
impl Store {
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn testing(data: PathBuf, state: PathBuf) -> Self {
        Self { data, state }
    }
    pub fn from_environment() -> Result<Self, &'static str> {
        fn base(key: &str, fallback: &str) -> Result<PathBuf, &'static str> {
            let path = match std::env::var_os(key).filter(|v| !v.is_empty()) {
                Some(v) => PathBuf::from(v),
                None => PathBuf::from(
                    std::env::var_os("HOME").ok_or("HOME or XDG directory is required")?,
                )
                .join(fallback),
            };
            if !physical_syntax(&path) {
                return Err("XDG history directories must be absolute");
            }
            Ok(path)
        }
        Ok(Self {
            data: base("XDG_DATA_HOME", ".local/share")?,
            state: base("XDG_STATE_HOME", ".local/state")?,
        })
    }
    fn directory(&self, marks: bool, create: bool) -> Result<OwnedFd, Errno> {
        directory(
            if marks { &self.state } else { &self.data },
            if marks { "snapshot-marks" } else { "snapshots" },
            create,
        )
    }
    pub fn save(
        &self,
        report: AutomaticReport,
        started_unix_ms: u64,
    ) -> Result<Snapshot, &'static str> {
        self.save_captured(report, started_unix_ms, now_ms()?)
    }
    /// Persist an already completed desktop attempt without changing its capture time.
    #[doc(hidden)]
    pub fn save_captured(
        &self,
        report: AutomaticReport,
        started_unix_ms: u64,
        finished_unix_ms: u64,
    ) -> Result<Snapshot, &'static str> {
        if finished_unix_ms < started_unix_ms {
            return Err("capture interval is invalid");
        }
        let directory = self
            .directory(false, true)
            .map_err(|_| "cannot open private snapshot storage")?;
        let local_instance = match read(&directory, "local-instance.json", 256)? {
            Some(bytes) => decode_instance(&bytes)?,
            None => {
                let token = random_id()?;
                let bytes = canonical(&token)?;
                publish(&directory, "local-instance.json", &bytes, false)?;
                decode_instance(
                    &read(&directory, "local-instance.json", 256)?
                        .ok_or("local instance ID unavailable")?,
                )?
            }
        };
        let snapshot = Snapshot::new(Capture {
            key: ComparisonKey {
                local_instance,
                game: GameId::try_from(report.game.key.clone())?,
                profile: GameId::try_from("automatic".to_owned())?,
            },
            started_unix_ms,
            finished_unix_ms,
            report,
        })?;
        let bytes = canonical(&snapshot)?;
        if bytes.len() as u64 > MAX_SNAPSHOT {
            return Err("snapshot exceeds the 4 MiB limit");
        }
        let name = format!("{}.json", snapshot.id);
        if !publish(&directory, &name, &bytes, false)?
            && read(&directory, &name, MAX_SNAPSHOT)?.as_deref() != Some(&bytes)
        {
            return Err("existing snapshot differs; immutable snapshots are never overwritten");
        }
        // Keep history automatically bounded to MAX_LIST_SNAPSHOTS so long-lived installs
        // never accumulate unbounded snapshot directories, while protecting the just-saved
        // snapshot (even if deduped), user-marked snapshots, and each game's latest capture.
        if let Err(err) =
            self.prune_keeping_newest_protected(MAX_LIST_SNAPSHOTS, Some(&snapshot.id), 1)
        {
            warn!(%err, "failed to prune old snapshots after save");
        }
        Ok(snapshot)
    }
    pub fn load(&self, id: &Id) -> Result<Snapshot, &'static str> {
        let directory = self
            .directory(false, false)
            .map_err(|_| "snapshot storage unavailable")?;
        decode(
            &read(&directory, &format!("{id}.json"), MAX_SNAPSHOT)?.ok_or("snapshot not found")?,
            id,
        )
    }
    /// Explicitly remove one validated capture for the selected installation.
    /// A warning means the capture was removed, but related cleanup/durability
    /// could not be confirmed. Never report an ordinary failure after unlinking it.
    pub fn remove(&self, id: &Id, game: &GameId) -> Result<Option<&'static str>, &'static str> {
        let directory = self
            .directory(false, false)
            .map_err(|_| "snapshot storage unavailable")?;
        let name = format!("{id}.json");
        let snapshot = decode(
            &read(&directory, &name, MAX_SNAPSHOT)?.ok_or("snapshot not found")?,
            id,
        )?;
        if &snapshot.capture.key.game != game {
            return Err("The saved assessment belongs to a different installation.");
        }
        // Validate both records before changing either. Unsafe/corrupt marks
        // are not silently deleted, and no directory is created by removal.
        let marks = if self.mark_for(id)?.is_some() {
            Some(
                self.directory(true, false)
                    .map_err(|_| "snapshot mark storage unavailable or unsafe")?,
            )
        } else {
            None
        };
        unlinkat(&directory, &name, AtFlags::empty())
            .map_err(|_| "The saved assessment could not be removed.")?;
        let mut durable = sync_directory(&directory).is_ok();
        if let Some(marks) = marks {
            match unlinkat(&marks, &name, AtFlags::empty()) {
                Ok(()) | Err(Errno::NOENT) => durable &= sync_directory(&marks).is_ok(),
                Err(_) => {
                    return Ok(Some(
                        "The assessment was removed, but its attached history mark could not be removed.",
                    ));
                }
            }
        }
        Ok((!durable).then_some(
            "The assessment was removed, but saving the removal to disk could not be confirmed.",
        ))
    }
    pub fn list(&self, game: Option<&GameId>) -> Result<Vec<Entry>, &'static str> {
        self.list_visiting(game, |_| {})
    }
    #[doc(hidden)]
    pub fn list_visiting(
        &self,
        game: Option<&GameId>,
        mut visit: impl FnMut(&Snapshot),
    ) -> Result<Vec<Entry>, &'static str> {
        self.scan_inner(game, true, false, |event| {
            if let SnapshotLookup::Decoded(snapshot, _) = event {
                visit(snapshot);
            }
            None
        })
    }
    /// List entries while letting the caller satisfy already-verified `(id, file_sha256)`
    /// snapshots from a cache, skipping redundant `decode()` work without weakening
    /// tamper detection.
    #[doc(hidden)]
    pub fn list_visiting_cached(
        &self,
        game: Option<&GameId>,
        mut visit: impl FnMut(SnapshotLookup<'_>) -> Option<(ComparisonKey, u64, AnalysisStatus)>,
    ) -> Result<Vec<Entry>, &'static str> {
        self.scan_inner(game, true, true, |event| visit(event).map(Some))
    }
    /// Scan snapshots without reading marks or building `Entry` values, skipping
    /// `decode()` whenever `Probe(id, file_sha256)` returns `true`.
    #[doc(hidden)]
    pub fn scan_cached(
        &self,
        game: Option<&GameId>,
        mut visit: impl FnMut(SnapshotLookup<'_>) -> bool,
    ) -> Result<(), &'static str> {
        let _ = self.scan_inner(game, false, true, |event| visit(event).then_some(None))?;
        Ok(())
    }
    #[allow(clippy::type_complexity)]
    fn scan_inner(
        &self,
        game: Option<&GameId>,
        collect_entries: bool,
        use_cache: bool,
        mut visit: impl FnMut(
            SnapshotLookup<'_>,
        ) -> Option<Option<(ComparisonKey, u64, AnalysisStatus)>>,
    ) -> Result<Vec<Entry>, &'static str> {
        let directory = match self.directory(false, false) {
            Ok(v) => v,
            Err(Errno::NOENT) => return Ok(Vec::new()),
            Err(_) => return Err("snapshot storage unavailable or unsafe"),
        };
        let mut candidates: Vec<(Id, Option<StatStamp>, bool)> = Vec::new();
        let mut dir_truncated = false;
        for (count, entry) in Dir::read_from(&directory)
            .map_err(|_| "cannot list snapshots")?
            .enumerate()
        {
            if count >= MAX_DIR_ENTRIES {
                dir_truncated = true;
                break;
            }
            let entry = entry.map_err(|_| "cannot list snapshots")?;
            let Some(name) = entry
                .file_name()
                .to_str()
                .ok()
                .filter(|n| !n.starts_with('.'))
            else {
                continue;
            };
            if name == "local-instance.json" {
                continue;
            }
            if let Some(id_str) = name.strip_suffix(".json") {
                let Ok(id) = Id::try_from(id_str.to_owned()) else {
                    warn!("ignoring non-snapshot json file in snapshot directory");
                    continue;
                };
                let (stamp, is_regular) = match statat(&directory, name, AtFlags::SYMLINK_NOFOLLOW)
                {
                    Ok(st) => (
                        Some(StatStamp::from_stat(&st)),
                        FileType::from_raw_mode(st.st_mode) == FileType::RegularFile
                            && (st.st_mode & 0o077) == 0
                            && st.st_nlink == 1,
                    ),
                    Err(_) => (None, false),
                };
                candidates.push((id, stamp, is_regular));
            }
        }
        if dir_truncated {
            warn!(
                limit = MAX_DIR_ENTRIES,
                "snapshot directory entry limit reached; listing newest scanned snapshots"
            );
        }
        // Sort newest-first by filesystem mtime (breaking ties by descending Id) so
        // graceful truncation always retains the user's most recent snapshots.
        candidates.sort_by(|(a_id, a_st, _), (b_id, b_st, _)| {
            let a_key = a_st.map_or((i64::MIN, 0u64), |s| (s.mtime_sec, s.mtime_nsec));
            let b_key = b_st.map_or((i64::MIN, 0u64), |s| (s.mtime_sec, s.mtime_nsec));
            b_key.cmp(&a_key).then_with(|| b_id.cmp(a_id))
        });
        // Only cap before scanning when listing across all games; when filtering for one
        // game, scan newest-first and cap matched entries so other games' newer snapshots
        // cannot hide the target game's history.
        if game.is_none() && candidates.len() > MAX_LIST_SNAPSHOTS {
            warn!(
                total = candidates.len(),
                kept = MAX_LIST_SNAPSHOTS,
                "snapshot listing limit reached; showing newest snapshots only"
            );
            candidates.truncate(MAX_LIST_SNAPSHOTS);
        }
        let marks_dir = if collect_entries {
            match self.directory(true, false) {
                Ok(v) => Some(v),
                Err(Errno::NOENT) => None,
                Err(_) => return Err("snapshot mark storage unavailable or unsafe"),
            }
        } else {
            None
        };
        let now_sec = now_unix_secs();
        let target_game_str = game.map(ToString::to_string);
        let mut bytes_read = 0usize;
        let mut scanned_bytes = 0usize;
        const MAX_SCANNED_BYTES: usize = MAX_LIST_BYTES * 4;
        let mut entries = Vec::new();
        for (idx, (id, stamp, is_regular)) in candidates.iter().enumerate() {
            // Fast path: if stat fingerprint is racy-clean and already verified in our
            // stat->sha256 memo, skip non-matching games or probe the caller cache without disk I/O.
            let mut cached_entry_meta = None;
            let mut cached_mismatch = false;
            if use_cache
                && *is_regular
                && let Some(st) = *stamp
                && st.size <= MAX_SNAPSHOT
                && let Some((cached_sha, cached_game, cached_verified)) =
                    lookup_stat_meta(&self.data, id, st, now_sec)
            {
                if let (Some(target), Some(gid)) =
                    (target_game_str.as_deref(), cached_game.as_deref())
                    && gid != target
                {
                    cached_mismatch = true;
                } else if cached_verified
                    && let Some(meta) = visit(SnapshotLookup::Probe(id, cached_sha))
                {
                    cached_entry_meta = Some(meta);
                }
            }
            if cached_mismatch {
                continue;
            }

            let entry_meta = if let Some(meta) = cached_entry_meta {
                meta
            } else {
                // If a snapshot was removed or pruned concurrently between readdir and open,
                // skip it cleanly; tampered, symlinked, or unreadable files still fail closed.
                let Some((bytes, fd_stamp)) =
                    read_with_stamp(&directory, &format!("{id}.json"), MAX_SNAPSHOT)?
                else {
                    continue;
                };
                scanned_bytes = scanned_bytes.saturating_add(bytes.len());
                if let Some(target_game) = game
                    && let Ok(header) = serde_json::from_slice::<SnapshotGameHeader>(&bytes)
                    && &header.capture.key.game != target_game
                {
                    if use_cache {
                        let file_sha256: [u8; 32] = Sha256::digest(&bytes).into();
                        record_stat_meta(
                            &self.data,
                            id,
                            fd_stamp,
                            file_sha256,
                            Some(header.capture.key.game.to_string()),
                            false,
                        );
                    }
                    if scanned_bytes > MAX_SCANNED_BYTES {
                        warn!(
                            scanned_bytes,
                            limit = MAX_SCANNED_BYTES,
                            skipped = candidates.len().saturating_sub(idx),
                            "snapshot scan byte limit reached; stopping per-game scan"
                        );
                        break;
                    }
                    continue;
                }
                bytes_read = bytes_read.saturating_add(bytes.len());
                if bytes_read > MAX_LIST_BYTES {
                    warn!(
                        bytes_read,
                        limit = MAX_LIST_BYTES,
                        skipped = candidates.len().saturating_sub(idx),
                        "snapshot listing byte limit reached; returning newest snapshots read so far"
                    );
                    break;
                }
                let file_sha256: [u8; 32] = if use_cache {
                    Sha256::digest(&bytes).into()
                } else {
                    [0; 32]
                };
                if use_cache
                    && let Some(cached_meta) = visit(SnapshotLookup::Probe(id, file_sha256))
                {
                    let gid = cached_meta.as_ref().map(|(k, _, _)| k.game.to_string());
                    record_stat_meta(&self.data, id, fd_stamp, file_sha256, gid, true);
                    cached_meta
                } else {
                    let snapshot = decode(&bytes, id)?;
                    if use_cache {
                        record_stat_meta(
                            &self.data,
                            id,
                            fd_stamp,
                            file_sha256,
                            Some(snapshot.capture.key.game.to_string()),
                            true,
                        );
                    }
                    if game.is_some_and(|g| g != &snapshot.capture.key.game) {
                        continue;
                    }
                    let _ = visit(SnapshotLookup::Decoded(&snapshot, file_sha256));
                    collect_entries.then_some((
                        snapshot.capture.key,
                        snapshot.capture.finished_unix_ms,
                        snapshot.capture.report.status,
                    ))
                }
            };
            if collect_entries && let Some((key, finished_unix_ms, status)) = entry_meta {
                if game.is_some_and(|g| g != &key.game) {
                    continue;
                }
                let mark = match &marks_dir {
                    Some(dir) => read_mark_in_dir(dir, id)?,
                    None => None,
                };
                entries.push(Entry {
                    mark,
                    id: id.clone(),
                    key,
                    finished_unix_ms,
                    status,
                });
                if entries.len() >= MAX_LIST_SNAPSHOTS {
                    warn!(
                        kept = MAX_LIST_SNAPSHOTS,
                        "per-game snapshot listing limit reached; showing newest snapshots only"
                    );
                    break;
                }
            }
        }
        if collect_entries {
            entries.sort_by(|a, b| (a.finished_unix_ms, &a.id).cmp(&(b.finished_unix_ms, &b.id)));
        }
        Ok(entries)
    }
    /// Remove the oldest unmarked snapshots beyond `max_keep` while preserving user-marked
    /// snapshots and at least one newest capture per game. Returns how many were pruned.
    pub fn prune_keeping_newest(&self, max_keep: usize) -> Result<usize, &'static str> {
        self.prune_keeping_newest_protected(max_keep, None, 1)
    }

    fn prune_keeping_newest_protected(
        &self,
        max_keep: usize,
        protect_id: Option<&Id>,
        min_per_game: usize,
    ) -> Result<usize, &'static str> {
        let directory = match self.directory(false, false) {
            Ok(v) => v,
            Err(Errno::NOENT) => return Ok(0),
            Err(_) => return Err("snapshot storage unavailable or unsafe"),
        };
        let marks_dir = match self.directory(true, false) {
            Ok(v) => Some(v),
            Err(Errno::NOENT) => None,
            Err(_) => return Err("snapshot mark storage unavailable or unsafe"),
        };
        let mut items: Vec<(Id, Option<StatStamp>, bool)> = Vec::new();
        for (count, entry) in Dir::read_from(&directory)
            .map_err(|_| "cannot list snapshots")?
            .enumerate()
        {
            if count >= MAX_DIR_ENTRIES {
                warn!(
                    limit = MAX_DIR_ENTRIES,
                    "snapshot prune reached directory entry cap"
                );
                break;
            }
            let entry = entry.map_err(|_| "cannot list snapshots")?;
            let Some(name) = entry
                .file_name()
                .to_str()
                .ok()
                .filter(|n| !n.starts_with('.'))
            else {
                continue;
            };
            if name == "local-instance.json" {
                continue;
            }
            if let Some(id_str) = name.strip_suffix(".json")
                && let Ok(id) = Id::try_from(id_str.to_owned())
            {
                let (stamp, is_safe_regular) =
                    match statat(&directory, name, AtFlags::SYMLINK_NOFOLLOW) {
                        Ok(st) => (
                            Some(StatStamp::from_stat(&st)),
                            FileType::from_raw_mode(st.st_mode) == FileType::RegularFile
                                && (st.st_mode & 0o077) == 0
                                && st.st_nlink == 1,
                        ),
                        Err(_) => (None, false),
                    };
                items.push((id, stamp, is_safe_regular));
            }
        }
        if items.len() <= max_keep {
            return Ok(0);
        }
        items.sort_by(|(a_id, a_st, _), (b_id, b_st, _)| {
            let a_k = a_st.map_or((i64::MIN, 0u64), |s| (s.mtime_sec, s.mtime_nsec));
            let b_k = b_st.map_or((i64::MIN, 0u64), |s| (s.mtime_sec, s.mtime_nsec));
            b_k.cmp(&a_k).then_with(|| b_id.cmp(a_id))
        });

        let now_sec = now_unix_secs();
        let mut per_game_kept: BTreeMap<String, usize> = BTreeMap::new();
        let mut total_kept = 0usize;
        let mut pruned = 0usize;
        for (id, stamp, is_safe_regular) in items {
            let file_name = format!("{id}.json");
            let is_protected = protect_id.is_some_and(|p| p == &id);
            // Only protect actively marked snapshots (`WorkedWell`), not `Unmarked` files;
            // if the mark file itself is unreadable/corrupt, fail closed and preserve it.
            let is_marked = match &marks_dir {
                Some(mdir) => match read_mark_in_dir(mdir, &id) {
                    Ok(Some(mark)) => mark.value != UserMark::Unmarked,
                    Ok(None) => false,
                    Err(err) => {
                        warn!(%err, "preserving snapshot with unreadable mark file during prune");
                        true
                    }
                },
                None => false,
            };
            // Never silently delete unsafe/unreadable/tampered snapshot files during auto-prune;
            // preserve them so fail-closed listing/integrity checks still surface tampering.
            if !is_safe_regular {
                warn!("preserving unsafe non-private or non-regular snapshot file during prune");
                continue;
            }
            // Only skip decode in prune if the file was previously fully verified (never trust
            // unverified header-only cache entries, and always verify even when min_per_game == 0;
            // when min_per_game > 0 we also require a cached game_id so per-game retention holds).
            let verified_cached = stamp
                .filter(|st| st.size <= MAX_SNAPSHOT)
                .and_then(|st| lookup_stat_meta(&self.data, &id, st, now_sec))
                .filter(|(_, gid, verified)| *verified && (min_per_game == 0 || gid.is_some()));
            let game_id = if let Some((_, gid, _)) = verified_cached {
                gid
            } else {
                match read_with_stamp(&directory, &file_name, MAX_SNAPSHOT) {
                    Ok(Some((bytes, fd_stamp))) => match decode(&bytes, &id) {
                        Ok(snap) => {
                            let gid = snap.capture.key.game.to_string();
                            let sha: [u8; 32] = Sha256::digest(&bytes).into();
                            record_stat_meta(
                                &self.data,
                                &id,
                                fd_stamp,
                                sha,
                                Some(gid.clone()),
                                true,
                            );
                            Some(gid)
                        }
                        Err(err) => {
                            warn!(%err, "preserving tampered or corrupt snapshot during prune");
                            continue;
                        }
                    },
                    Ok(None) => continue,
                    Err(err) => {
                        warn!(%err, "preserving unreadable or unsafe snapshot during prune");
                        continue;
                    }
                }
            };
            let needed_for_game = game_id
                .as_ref()
                .is_some_and(|g| per_game_kept.get(g).copied().unwrap_or(0) < min_per_game);
            if is_protected || is_marked || needed_for_game || total_kept < max_keep {
                total_kept += 1;
                if let Some(g) = game_id {
                    *per_game_kept.entry(g).or_default() += 1;
                }
                continue;
            }
            match unlinkat(&directory, &file_name, AtFlags::empty()) {
                Ok(()) => {
                    pruned += 1;
                    // Also remove stale `Unmarked` mark file if one existed.
                    if let Some(mdir) = &marks_dir {
                        let _ = unlinkat(mdir, &file_name, AtFlags::empty());
                    }
                }
                Err(Errno::NOENT) => {}
                Err(_) => return Err("cannot prune old snapshot"),
            }
        }
        if pruned > 0 {
            sync_directory(&directory)?;
            if let Some(mdir) = &marks_dir {
                let _ = sync_directory(mdir);
            }
        }
        Ok(pruned)
    }
    pub fn mark_for(&self, id: &Id) -> Result<Option<Mark>, &'static str> {
        let directory = match self.directory(true, false) {
            Ok(v) => v,
            Err(Errno::NOENT) => return Ok(None),
            Err(_) => return Err("snapshot mark storage unavailable or unsafe"),
        };
        read_mark_in_dir(&directory, id)
    }
    pub fn mark(&self, id: &Id, value: UserMark) -> Result<Mark, &'static str> {
        self.load(id)?;
        self.mark_for(id)?;
        let mark = Mark {
            schema_version: SchemaVersion::V1,
            snapshot: id.clone(),
            value,
            basis: MarkBasis::UserExperience,
            updated_unix_ms: now_ms()?,
        };
        let directory = self
            .directory(true, true)
            .map_err(|_| "cannot open private snapshot mark storage")?;
        publish(&directory, &format!("{id}.json"), &canonical(&mark)?, true)?;
        Ok(mark)
    }
}
#[derive(serde::Deserialize)]
struct SnapshotGameHeader {
    capture: CaptureKeyHeader,
}

#[derive(serde::Deserialize)]
struct CaptureKeyHeader {
    key: CaptureGameKeyHeader,
}

#[derive(serde::Deserialize)]
struct CaptureGameKeyHeader {
    game: GameId,
}

fn read_mark_in_dir(directory: &OwnedFd, id: &Id) -> Result<Option<Mark>, &'static str> {
    let Some(bytes) = read(directory, &format!("{id}.json"), 1024)? else {
        return Ok(None);
    };
    let mark: Mark = serde_json::from_slice(&bytes)
        .map_err(|_| "invalid snapshot mark or unsupported schema")?;
    if &mark.snapshot != id || canonical(&mark)? != bytes {
        return Err("snapshot mark identity or encoding mismatch");
    }
    Ok(Some(mark))
}

fn decode_instance(bytes: &[u8]) -> Result<Id, &'static str> {
    serde_json::from_slice(bytes).map_err(|_| "invalid local instance ID")
}
pub(super) fn decode(bytes: &[u8], expected: &Id) -> Result<Snapshot, &'static str> {
    let snapshot: Snapshot = serde_json::from_slice(bytes).map_err(
        |_| "invalid snapshot or unsupported schema (snapshot v1 with automatic v2 required)",
    )?;
    snapshot.validate_metadata()?;
    let value = canonical_sorted_value(&snapshot)?;
    let capture_value = value
        .get("capture")
        .ok_or("snapshot identity, capture interval or content hash mismatch")?;
    if snapshot.id != hash_sorted_value(capture_value)? {
        return Err("snapshot identity, capture interval or content hash mismatch");
    }
    if &snapshot.id != expected || encode_sorted_value(&value)? != bytes {
        return Err("snapshot filename, content or canonical encoding mismatch");
    }
    Ok(snapshot)
}
fn directory(base: &Path, child: &str, create: bool) -> Result<OwnedFd, Errno> {
    let dir_fd = open_user_dir_pinned(base, &[gsa_core::TOOL_ID, child], create)?;
    let metadata = File::from(dir_fd.try_clone().map_err(|_| Errno::IO)?)
        .metadata()
        .map_err(|_| Errno::IO)?;
    if metadata.mode() & 0o077 != 0 || metadata.uid() != rustix::process::getuid().as_raw() {
        return Err(Errno::ACCESS);
    }
    Ok(dir_fd)
}
fn read(directory: &OwnedFd, name: &str, limit: u64) -> Result<Option<Vec<u8>>, &'static str> {
    Ok(read_with_stamp(directory, name, limit)?.map(|(bytes, _)| bytes))
}

fn read_with_stamp(
    directory: &OwnedFd,
    name: &str,
    limit: u64,
) -> Result<Option<(Vec<u8>, StatStamp)>, &'static str> {
    let fd = match openat(
        directory,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::NOENT) => return Ok(None),
        Err(_) => return Err("history file unreadable or unsafe"),
    };
    let mut file = File::from(fd);
    let before = file.metadata().map_err(|_| "cannot inspect history file")?;
    if !before.is_file()
        || before.len() > limit
        || before.mode() & 0o077 != 0
        || before.nlink() != 1
        || before.uid() != rustix::process::getuid().as_raw()
    {
        return Err("history file must be private, bounded, regular and singly linked");
    }
    let mut bytes = Vec::new();
    Read::by_ref(&mut file)
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "cannot read history file")?;
    let after = file.metadata().map_err(|_| "cannot recheck history file")?;
    if bytes.len() as u64 > limit
        || before.len() != after.len()
        || before.mtime() != after.mtime()
        || before.mtime_nsec() != after.mtime_nsec()
        || before.ctime() != after.ctime()
        || before.ctime_nsec() != after.ctime_nsec()
    {
        return Err("history file changed during reading");
    }
    Ok(Some((bytes, StatStamp::from_metadata(&after))))
}
fn random_id() -> Result<Id, &'static str> {
    Id::try_from(random_name()?)
}
