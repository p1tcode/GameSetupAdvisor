use super::*;
use crate::{collection::AutomaticReport, model::GameId};
use rustix::{
    fd::OwnedFd,
    fs::{
        AtFlags, Dir, Mode, OFlags, RenameFlags, mkdirat, open, openat, renameat, renameat_with,
        unlinkat,
    },
    io::Errno,
};
use std::{
    fs::{DirBuilder, File},
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
};

const MAX_SNAPSHOT: u64 = 4 * 1024 * 1024;
const MAX_LIST_BYTES: usize = 64 * 1024 * 1024;
pub struct Store {
    data: PathBuf,
    state: PathBuf,
}
impl Store {
    #[cfg(test)]
    pub(super) fn testing(data: PathBuf, state: PathBuf) -> Self {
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
            finished_unix_ms: now_ms()?,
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
    pub fn list(&self, game: Option<&GameId>) -> Result<Vec<Entry>, &'static str> {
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
        let mut bytes_read = 0;
        let mut entries = Vec::new();
        for id in ids {
            let bytes = read(&directory, &format!("{id}.json"), MAX_SNAPSHOT)?
                .ok_or("snapshot changed during listing")?;
            bytes_read += bytes.len();
            if bytes_read > MAX_LIST_BYTES {
                return Err("snapshot listing byte limit reached");
            }
            let snapshot = decode(&bytes, &id)?;
            if game.is_some_and(|g| g != &snapshot.capture.key.game) {
                continue;
            }
            entries.push(Entry {
                mark: self.mark_for(&id)?,
                id,
                key: snapshot.capture.key,
                finished_unix_ms: snapshot.capture.finished_unix_ms,
                status: snapshot.capture.report.status,
            });
        }
        entries.sort_by(|a, b| (a.finished_unix_ms, &a.id).cmp(&(b.finished_unix_ms, &b.id)));
        Ok(entries)
    }
    pub fn mark_for(&self, id: &Id) -> Result<Option<Mark>, &'static str> {
        let directory = match self.directory(true, false) {
            Ok(v) => v,
            Err(Errno::NOENT) => return Ok(None),
            Err(_) => return Err("snapshot mark storage unavailable or unsafe"),
        };
        let Some(bytes) = read(&directory, &format!("{id}.json"), 1024)? else {
            return Ok(None);
        };
        let mark: Mark = serde_json::from_slice(&bytes)
            .map_err(|_| "invalid snapshot mark or unsupported schema")?;
        if &mark.snapshot != id || canonical(&mark)? != bytes {
            return Err("snapshot mark identity or encoding mismatch");
        }
        Ok(Some(mark))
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
fn decode_instance(bytes: &[u8]) -> Result<Id, &'static str> {
    serde_json::from_slice(bytes).map_err(|_| "invalid local instance ID")
}
fn decode(bytes: &[u8], expected: &Id) -> Result<Snapshot, &'static str> {
    let snapshot: Snapshot = serde_json::from_slice(bytes).map_err(
        |_| "invalid snapshot or unsupported schema (snapshot v1 with automatic v2 required)",
    )?;
    snapshot.validate()?;
    if &snapshot.id != expected || canonical(&snapshot)? != bytes {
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
    for name in [crate::TOOL_ID, child] {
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
    let mut bytes = [0; 32];
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|_| "cannot generate local history identifier")?;
    Id::try_from(bytes.iter().map(|b| format!("{b:02x}")).collect::<String>())
}
/// Complete write + fsync + atomic publication. Create-only publication uses
/// no-replace rename, so races never truncate an existing snapshot or instance ID.
fn publish(
    directory: &OwnedFd,
    name: &str,
    bytes: &[u8],
    replace: bool,
) -> Result<bool, &'static str> {
    let temporary = format!(".pending-{}.tmp", random_id()?);
    let fd = openat(
        directory,
        &temporary,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::RUSR | Mode::WUSR,
    )
    .map_err(|_| "cannot create history write")?;
    let result = (|| {
        let mut file = File::from(fd);
        file.write_all(bytes)
            .and_then(|()| file.sync_all())
            .map_err(|_| "cannot finish history write")?;
        let result = if replace {
            renameat(directory, &temporary, directory, name)
        } else {
            renameat_with(
                directory,
                &temporary,
                directory,
                name,
                RenameFlags::NOREPLACE,
            )
        };
        match result {
            Ok(()) => Ok(true),
            Err(Errno::EXIST) if !replace => Ok(false),
            Err(_) => Err("cannot publish history file"),
        }
    })();
    let _ = unlinkat(directory, &temporary, AtFlags::empty());
    if result.is_ok() {
        File::from(
            directory
                .try_clone()
                .map_err(|_| "cannot sync history directory")?,
        )
        .sync_all()
        .map_err(|_| "cannot sync history directory")?;
    }
    result
}
