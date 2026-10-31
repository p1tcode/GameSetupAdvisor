//! Single read-only host boundary. No command, network or write capability.
use super::model::CollectionIssue as Issue;
use crate::guard::{CollectionLevel, Guard};
use rustix::{
    fd::OwnedFd,
    fs::{Dir, FileType, Mode, OFlags, open, openat},
};
use sha2::{Digest, Sha256};
use std::{
    cell::Cell,
    fs::File,
    io::{Read, Seek, SeekFrom},
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};

pub(crate) const MAX_CONFIG: u64 = 2 * 1024 * 1024;
pub(crate) struct Data {
    pub bytes: Vec<u8>,
    pub hash: String,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    File,
    Directory,
    Symlink,
    Other,
}
pub(crate) struct Entry {
    pub name: std::ffi::OsString,
    pub kind: Kind,
}

pub(crate) trait Host {
    fn read(&self, path: &Path, limit: u64) -> Result<Data, Issue>;
    fn list(&self, path: &Path) -> Result<Vec<Entry>, Issue>;
    fn resolve_root(&self, path: &Path) -> Result<PathBuf, Issue>;
}

pub(crate) struct ReadOnly<'a> {
    guard: Option<&'a Guard>,
    operations: Cell<usize>,
    bytes: Cell<u64>,
    started: Instant,
}
impl<'a> ReadOnly<'a> {
    pub fn new(guard: Option<&'a Guard>) -> Self {
        Self {
            guard,
            operations: Cell::new(0),
            bytes: Cell::new(0),
            started: Instant::now(),
        }
    }
    fn check(&self) -> Result<(), Issue> {
        if self.guard.is_some_and(|g| g.reason().is_some()) {
            return Err(Issue::Cancelled);
        }
        if self.operations.get() >= 8192 || self.started.elapsed() > Duration::from_secs(60) {
            return Err(Issue::Limit);
        }
        self.operations.set(self.operations.get() + 1);
        Ok(())
    }
    fn admitted<T>(&self, action: impl FnOnce() -> std::io::Result<T>) -> Result<T, Issue> {
        self.check()?;
        if let Some(guard) = self.guard {
            let mut error = None;
            guard
                .permit(CollectionLevel::Configuration, || {
                    action().inspect_err(|e| error = Some(classify(e)))
                })
                .map_err(|_| error.unwrap_or(Issue::Cancelled))
        } else {
            action().map_err(|e| classify(&e))
        }
    }
    fn open(&self, path: &Path, directory: bool) -> Result<File, Issue> {
        if !crate::guard::physical_syntax(path) || path.as_os_str().len() > 4096 {
            return Err(Issue::UnsafePath);
        }
        let flags = OFlags::RDONLY
            | OFlags::DIRECTORY
            | OFlags::CLOEXEC
            | OFlags::NOFOLLOW
            | OFlags::NONBLOCK;
        let mut fd: OwnedFd =
            self.admitted(|| open("/", flags, Mode::empty()).map_err(Into::into))?;
        let components: Vec<_> = path
            .components()
            .filter_map(|p| {
                if let Component::Normal(n) = p {
                    Some(n)
                } else {
                    None
                }
            })
            .collect();
        for (index, part) in components.iter().enumerate() {
            let flags = if index + 1 == components.len() && !directory {
                flags & !OFlags::DIRECTORY
            } else {
                flags
            };
            fd = self.admitted(|| openat(&fd, *part, flags, Mode::empty()).map_err(Into::into))?;
        }
        Ok(File::from(fd))
    }
    fn contents(&self, file: &mut File, limit: u64) -> Result<Vec<u8>, Issue> {
        file.seek(SeekFrom::Start(0))
            .map_err(|_| Issue::Unreadable)?;
        let mut bytes = Vec::new();
        loop {
            self.check()?;
            let mut buffer = [0; 16_384];
            let count = self.admitted(|| file.read(&mut buffer))?;
            if count == 0 {
                break;
            }
            self.bytes.set(self.bytes.get() + count as u64);
            if self.bytes.get() > 64 * 1024 * 1024 {
                return Err(Issue::Limit);
            }
            if bytes.len() as u64 + count as u64 > limit {
                return Err(Issue::TooLarge);
            }
            bytes.extend_from_slice(&buffer[..count]);
        }
        Ok(bytes)
    }
}
fn classify(error: &std::io::Error) -> Issue {
    if error.raw_os_error() == Some(rustix::io::Errno::LOOP.raw_os_error()) {
        return Issue::UnsafePath;
    }
    match error.kind() {
        std::io::ErrorKind::NotFound => Issue::Missing,
        std::io::ErrorKind::NotADirectory => Issue::UnsafePath,
        _ => Issue::Unreadable,
    }
}
fn identity(m: &std::fs::Metadata) -> (u64, u64, u64, i64, i64, i64, i64) {
    (
        m.dev(),
        m.ino(),
        m.len(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec(),
    )
}
impl Host for ReadOnly<'_> {
    fn read(&self, path: &Path, limit: u64) -> Result<Data, Issue> {
        let mut file = self.open(path, false)?;
        let before = file.metadata().map_err(|_| Issue::Unreadable)?;
        if !before.is_file() {
            return Err(Issue::UnsafePath);
        }
        if before.len() > limit {
            return Err(Issue::TooLarge);
        }
        let bytes = self.contents(&mut file, limit)?;
        let again = self.contents(&mut file, limit)?;
        let current = self
            .open(path, false)?
            .metadata()
            .map_err(|_| Issue::Changed)?;
        if bytes != again
            || identity(&before) != identity(&current)
            || identity(&before) != identity(&file.metadata().map_err(|_| Issue::Changed)?)
        {
            return Err(Issue::Changed);
        }
        Ok(Data {
            hash: format!("{:x}", Sha256::digest(&bytes)),
            bytes,
        })
    }
    fn list(&self, path: &Path) -> Result<Vec<Entry>, Issue> {
        let file = self.open(path, true)?;
        let before = file.metadata().map_err(|_| Issue::Unreadable)?;
        let entries = Dir::read_from(&file).map_err(|_| Issue::Unreadable)?;
        let mut result = Vec::new();
        for entry in entries {
            self.check()?;
            let entry = entry.map_err(|_| Issue::Unreadable)?;
            let name = entry.file_name().to_bytes();
            if name == b"." || name == b".." {
                continue;
            }
            if result.len() >= 4096 {
                return Err(Issue::Limit);
            }
            use std::os::unix::ffi::OsStrExt;
            result.push(Entry {
                name: std::ffi::OsStr::from_bytes(name).to_owned(),
                kind: match entry.file_type() {
                    FileType::RegularFile => Kind::File,
                    FileType::Directory => Kind::Directory,
                    FileType::Symlink => Kind::Symlink,
                    _ => Kind::Other,
                },
            });
        }
        result.sort_by(|a, b| a.name.cmp(&b.name));
        let after = self
            .open(path, true)?
            .metadata()
            .map_err(|_| Issue::Changed)?;
        if identity(&before) != identity(&after) {
            return Err(Issue::Changed);
        }
        Ok(result)
    }
    fn resolve_root(&self, path: &Path) -> Result<PathBuf, Issue> {
        if !path.is_absolute() || path.as_os_str().len() > 4096 {
            return Err(Issue::UnsafePath);
        }
        self.admitted(|| std::fs::canonicalize(path))
    }
}
