use super::*;
use gsa_collect::collection::AutomaticReport;
use gsa_core::model::{AnalysisStatus, GameId};
use gsa_storage::atomic::{publish, random_name, sync_directory};
use rustix::{
    fd::OwnedFd,
    fs::{AtFlags, Dir, Mode, OFlags, mkdirat, open, openat, unlinkat},
    io::Errno,
};
use std::{
    fs::{DirBuilder, File},
    io::Read,
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
};

const MAX_SNAPSHOT: u64 = 4 * 1024 * 1024;
const MAX_LIST_BYTES: usize = 64 * 1024 * 1024;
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
            if !path.is_absolute() {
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
        let mut ids = Vec::new();
        for (count, entry) in Dir::read_from(&directory)
            .map_err(|_| "cannot list snapshots")?
            .enumerate()
        {
            if count >= 4096 {
                return Err("snapshot directory entry limit reached");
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
            if let Some(id) = name.strip_suffix(".json") {
                ids.push(Id::try_from(id.to_owned())?);
            }
            if ids.len() > 1024 {
                return Err("snapshot listing limit reached (1024 snapshots)");
            }
        }
        ids.sort();
        let marks_dir = if collect_entries {
            match self.directory(true, false) {
                Ok(v) => Some(v),
                Err(Errno::NOENT) => None,
                Err(_) => return Err("snapshot mark storage unavailable or unsafe"),
            }
        } else {
            None
        };
        let mut bytes_read = 0;
        let mut entries = Vec::new();
        for id in ids {
            let bytes = read(&directory, &format!("{id}.json"), MAX_SNAPSHOT)?
                .ok_or("snapshot changed during listing")?;
            bytes_read += bytes.len();
            if bytes_read > MAX_LIST_BYTES {
                return Err("snapshot listing byte limit reached");
            }
            if let Some(target_game) = game
                && let Ok(header) = serde_json::from_slice::<SnapshotGameHeader>(&bytes)
                && &header.capture.key.game != target_game
            {
                continue;
            }
            let file_sha256: [u8; 32] = if use_cache {
                Sha256::digest(&bytes).into()
            } else {
                [0; 32]
            };
            let entry_meta = if use_cache
                && let Some(cached_meta) = visit(SnapshotLookup::Probe(&id, file_sha256))
            {
                cached_meta
            } else {
                let snapshot = decode(&bytes, &id)?;
                if game.is_some_and(|g| g != &snapshot.capture.key.game) {
                    continue;
                }
                let _ = visit(SnapshotLookup::Decoded(&snapshot, file_sha256));
                collect_entries.then_some((
                    snapshot.capture.key,
                    snapshot.capture.finished_unix_ms,
                    snapshot.capture.report.status,
                ))
            };
            if collect_entries && let Some((key, finished_unix_ms, status)) = entry_meta {
                if game.is_some_and(|g| g != &key.game) {
                    continue;
                }
                let mark = match &marks_dir {
                    Some(dir) => read_mark_in_dir(dir, &id)?,
                    None => None,
                };
                entries.push(Entry {
                    mark,
                    id,
                    key,
                    finished_unix_ms,
                    status,
                });
            }
        }
        if collect_entries {
            entries.sort_by(|a, b| (a.finished_unix_ms, &a.id).cmp(&(b.finished_unix_ms, &b.id)));
        }
        Ok(entries)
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
    if create {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(base)
            .map_err(|_| Errno::IO)?;
    }
    let mut directory = open(
        base,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    for name in [gsa_core::TOOL_ID, child] {
        if create
            && let Err(e) = mkdirat(&directory, name, Mode::RWXU)
            && e != Errno::EXIST
        {
            return Err(e);
        }
        directory = openat(
            &directory,
            name,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::empty(),
        )?;
        let metadata = File::from(directory.try_clone().map_err(|_| Errno::IO)?)
            .metadata()
            .map_err(|_| Errno::IO)?;
        if metadata.mode() & 0o077 != 0 || metadata.uid() != rustix::process::getuid().as_raw() {
            return Err(Errno::ACCESS);
        }
    }
    Ok(directory)
}
fn read(directory: &OwnedFd, name: &str, limit: u64) -> Result<Option<Vec<u8>>, &'static str> {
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
    Ok(Some(bytes))
}
fn random_id() -> Result<Id, &'static str> {
    Id::try_from(random_name()?)
}
