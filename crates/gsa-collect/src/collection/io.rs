//! Single read-only host boundary. No command, network or write capability.
use super::model::CollectionIssue as Issue;
use crate::guard::{CollectionLevel, Guard};
use rustix::{
    fd::OwnedFd,
    fs::{AtFlags, CWD, Dir, FileType, Mode, OFlags, ResolveFlags, open, openat, openat2, statat},
    io::Errno,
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

pub const MAX_CONFIG: u64 = 2 * 1024 * 1024;
pub struct Data {
    pub bytes: Vec<u8>,
    pub hash: String,
}
pub struct StreamData {
    pub bytes: u64,
    pub hash: String,
    pub modified_unix_ms: Option<u64>,
}
pub type Consumer<'a> = dyn FnMut(&[u8]) -> Result<(), Issue> + 'a;
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,
    Directory,
    Symlink,
    Other,
}
pub struct Entry {
    pub name: std::ffi::OsString,
    pub kind: Kind,
}
#[derive(Clone, Copy, Debug)]
pub struct FileInfo {
    pub bytes: u64,
    pub executable_bits: bool,
}

pub trait Host {
    fn file_info(&self, _path: &Path) -> Result<FileInfo, Issue> {
        Err(Issue::NotCollected)
    }
    fn read(&self, path: &Path, limit: u64) -> Result<Data, Issue>;
    fn stream(&self, _path: &Path, _consume: &mut Consumer<'_>) -> Result<StreamData, Issue> {
        Err(Issue::UnsupportedFormat)
    }
    fn list(&self, path: &Path) -> Result<Vec<Entry>, Issue>;
    fn resolve_root(&self, path: &Path) -> Result<PathBuf, Issue>;
    fn vulkan_devices(&self) -> Result<Vec<super::vulkan_probe::VulkanDevice>, Issue> {
        Err(Issue::NotCollected)
    }
    fn vulkan_devices_extended(
        &self,
    ) -> Result<Vec<super::vulkan_probe::ExtendedVulkanDevice>, Issue> {
        Err(Issue::NotCollected)
    }
    fn statvfs(&self, _path: &Path) -> Result<u64, Issue> {
        Err(Issue::NotCollected)
    }
    fn is_live_host(&self) -> bool {
        false
    }
}

#[doc(hidden)]
pub struct ReadOnly<'a> {
    guard: Option<&'a Guard>,
    operations: Cell<usize>,
    bytes: Cell<u64>,
    started: Instant,
    operation_limit: usize,
    time_limit: Duration,
}
impl<'a> ReadOnly<'a> {
    pub fn new(guard: Option<&'a Guard>) -> Self {
        Self {
            guard,
            operations: Cell::new(0),
            bytes: Cell::new(0),
            started: Instant::now(),
            // Includes bounded per-game ananicy rule inventory as well as /proc.
            operation_limit: 32_768,
            time_limit: Duration::from_secs(60),
        }
    }
    fn check(&self) -> Result<(), Issue> {
        if self.guard.is_some_and(|g| g.reason().is_some()) {
            return Err(Issue::Cancelled);
        }
        if self.operations.get() >= self.operation_limit || self.started.elapsed() > self.time_limit
        {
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
        if !gsa_storage::physical_syntax(path) || path.as_os_str().len() > 4096 {
            return Err(Issue::UnsafePath);
        }
        let dir_flags = OFlags::RDONLY
            | OFlags::DIRECTORY
            | OFlags::CLOEXEC
            | OFlags::NOFOLLOW
            | OFlags::NONBLOCK;
        let target_flags = if directory {
            dir_flags
        } else {
            dir_flags & !OFlags::DIRECTORY
        };
        if path == Path::new("/") {
            let fd: OwnedFd =
                self.admitted(|| open("/", target_flags, Mode::empty()).map_err(Into::into))?;
            return Ok(File::from(fd));
        }
        let mut fallback = false;
        match self.admitted(|| {
            openat2(
                CWD,
                path,
                target_flags,
                Mode::empty(),
                ResolveFlags::NO_SYMLINKS,
            )
            .map_err(|err| {
                if matches!(err, Errno::NOSYS | Errno::PERM | Errno::OPNOTSUPP) {
                    fallback = true;
                }
                std::io::Error::from(err)
            })
        }) {
            Ok(fd) => Ok(File::from(fd)),
            Err(_) if fallback => self.open_walk(path, dir_flags, directory),
            Err(issue) => Err(issue),
        }
    }

    fn open_walk(&self, path: &Path, flags: OFlags, directory: bool) -> Result<File, Issue> {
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
            let step_flags = if index + 1 == components.len() && !directory {
                flags & !OFlags::DIRECTORY
            } else {
                flags
            };
            fd = self
                .admitted(|| openat(&fd, *part, step_flags, Mode::empty()).map_err(Into::into))?;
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
    // Logs have a separate time budget: normal configuration budgets must not limit
    // their size. Each read remains guarded, and memory does not grow with the file.
    fn stream_with_budget(
        &self,
        path: &Path,
        consume: &mut Consumer<'_>,
        time_limit: Duration,
    ) -> Result<StreamData, Issue> {
        let reader = Self {
            operation_limit: usize::MAX,
            time_limit,
            ..Self::new(self.guard)
        };
        let mut file = reader.open(path, false)?;
        let before = reader.admitted(|| file.metadata())?;
        if !before.is_file() {
            return Err(Issue::UnsafePath);
        }
        let hash = reader.stream_pass(&mut file, before.len(), consume)?;
        let after = reader.admitted(|| file.metadata())?;
        if identity(&before) != identity(&after) {
            return Err(Issue::Changed);
        }
        reader.check()?;
        Ok(StreamData {
            bytes: before.len(),
            hash,
            modified_unix_ms: before
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .and_then(|d| d.as_millis().try_into().ok()),
        })
    }
    fn stream_pass(
        &self,
        file: &mut File,
        mut remaining: u64,
        consume: &mut Consumer<'_>,
    ) -> Result<String, Issue> {
        let mut buffer = vec![0; 256 * 1024];
        let mut hash = Sha256::new();
        while remaining > 0 {
            let take = remaining.min(buffer.len() as u64) as usize;
            let count = self.admitted(|| file.read(&mut buffer[..take]))?;
            if count == 0 {
                return Err(Issue::Changed);
            }
            let chunk = &buffer[..count];
            hash.update(chunk);
            consume(chunk)?;
            self.check()?;
            remaining -= count as u64;
        }
        // Never accept a growing file as a complete session.
        if self.admitted(|| file.read(&mut buffer[..1]))? != 0 {
            return Err(Issue::Changed);
        }
        Ok(format!("{:x}", hash.finalize()))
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
    fn file_info(&self, path: &Path) -> Result<FileInfo, Issue> {
        let file = self.open(path, false)?;
        let meta = self.admitted(|| file.metadata())?;
        if !meta.is_file() {
            return Err(Issue::UnsafePath);
        }
        Ok(FileInfo {
            bytes: meta.len(),
            executable_bits: meta.mode() & 0o111 != 0,
        })
    }
    fn stream(&self, path: &Path, consume: &mut Consumer<'_>) -> Result<StreamData, Issue> {
        self.stream_with_budget(path, consume, Duration::from_secs(120))
    }
    fn read(&self, path: &Path, limit: u64) -> Result<Data, Issue> {
        let mut file = self.open(path, false)?;
        let before = self.admitted(|| file.metadata())?;
        if !before.is_file() {
            return Err(Issue::UnsafePath);
        }
        if before.len() > limit {
            return Err(Issue::TooLarge);
        }
        let bytes = self.contents(&mut file, limit)?;
        let after = self.admitted(|| file.metadata())?;
        if identity(&before) != identity(&after) {
            return Err(Issue::Changed);
        }
        Ok(Data {
            hash: format!("{:x}", Sha256::digest(&bytes)),
            bytes,
        })
    }
    fn list(&self, path: &Path) -> Result<Vec<Entry>, Issue> {
        let file = self.open(path, true)?;
        let before = self.admitted(|| file.metadata())?;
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
            let ftype = match entry.file_type() {
                FileType::Unknown => statat(&file, entry.file_name(), AtFlags::SYMLINK_NOFOLLOW)
                    .map(|st| FileType::from_raw_mode(st.st_mode))
                    .unwrap_or(FileType::Unknown),
                other => other,
            };
            use std::os::unix::ffi::OsStrExt;
            result.push(Entry {
                name: std::ffi::OsStr::from_bytes(name).to_owned(),
                kind: match ftype {
                    FileType::RegularFile => Kind::File,
                    FileType::Directory => Kind::Directory,
                    FileType::Symlink => Kind::Symlink,
                    _ => Kind::Other,
                },
            });
        }
        result.sort_by(|a, b| a.name.cmp(&b.name));
        let after = self.admitted(|| file.metadata())?;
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
    fn vulkan_devices(&self) -> Result<Vec<super::vulkan_probe::VulkanDevice>, Issue> {
        self.check()?;
        super::vulkan_probe::probe_host(self.guard)
    }
    fn vulkan_devices_extended(
        &self,
    ) -> Result<Vec<super::vulkan_probe::ExtendedVulkanDevice>, Issue> {
        self.check()?;
        super::vulkan_probe::probe_host_extended(self.guard)
    }
    fn statvfs(&self, path: &Path) -> Result<u64, Issue> {
        if !gsa_storage::physical_syntax(path) || path.as_os_str().len() > 4096 {
            return Err(Issue::UnsafePath);
        }
        let stat = self.admitted(|| rustix::fs::statvfs(path).map_err(std::io::Error::from))?;
        Ok(stat.f_bavail.saturating_mul(stat.f_frsize))
    }
    fn is_live_host(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guard_interruption_stops_the_stream_before_another_chunk() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("log");
        std::fs::write(&path, vec![b'\n'; 1024 * 1024]).unwrap();
        let guard = crate::guard::test_guard(Some(Duration::from_millis(100)));
        let host = ReadOnly::new(Some(&guard));
        let mut chunks = 0;
        let result = host.stream(&path, &mut |_| {
            chunks += 1;
            let start = Instant::now();
            while guard.reason().is_none() {
                assert!(start.elapsed() < Duration::from_secs(2));
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(())
        });
        assert_eq!(chunks, 1);
        assert!(matches!(result, Err(Issue::Cancelled)));
    }

    #[test]
    fn streams_have_a_separate_budget_and_discard_expired_or_cancelled_work() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("log");
        std::fs::write(&path, b"test\n").unwrap();
        let host = ReadOnly::new(None);
        host.bytes.set(64 * 1024 * 1024);
        host.operations.set(host.operation_limit);
        assert!(host.stream(&path, &mut |_| Ok(())).is_ok());
        assert!(matches!(
            host.stream_with_budget(
                &path,
                &mut |_| panic!("expired budget must not read"),
                Duration::ZERO
            ),
            Err(Issue::Limit)
        ));
        assert!(matches!(
            host.stream(&path, &mut |_| Err(Issue::Cancelled)),
            Err(Issue::Cancelled)
        ));
        assert!(matches!(
            host.stream(&path, &mut |_| Err(Issue::UnsupportedFormat)),
            Err(Issue::UnsupportedFormat)
        ));
    }

    #[test]
    fn readonly_statvfs_measures_available_bytes_and_rejects_unsafe_paths() {
        let temp = tempfile::tempdir().unwrap();
        let host = ReadOnly::new(None);
        let free = host.statvfs(temp.path()).unwrap();
        assert!(free > 0);
        assert!(matches!(
            host.statvfs(&temp.path().join("nonexistent-subdir")),
            Err(Issue::Missing)
        ));
        assert!(matches!(
            host.statvfs(Path::new("relative/path")),
            Err(Issue::UnsafePath)
        ));
    }
}
