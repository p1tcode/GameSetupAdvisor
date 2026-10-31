use super::*;
use rustix::{
    fd::OwnedFd,
    fs::{Dir, Mode, OFlags, open, openat, readlinkat},
};
use std::{
    fs::File,
    io::{self, Read},
    os::unix::ffi::OsStringExt,
};

const MAX_PROC_BYTES: u64 = 65536;
pub(super) struct ProcFs {
    root: PathBuf,
    uid: u32,
    self_pid: u32,
    parent: u32,
    host_checks: bool,
}

impl ProcFs {
    pub(super) fn real() -> Self {
        Self {
            root: "/proc".into(),
            uid: rustix::process::getuid().as_raw(),
            self_pid: std::process::id(),
            parent: rustix::process::getppid()
                .map(|p| p.as_raw_pid() as u32)
                .unwrap_or(0),
            host_checks: true,
        }
    }

    fn visibility(&self, proc: &OwnedFd) -> Result<(), GuardReason> {
        if self.uid == 0 || rustix::process::geteuid().as_raw() == 0 || self.parent == 0 {
            return Err(GuardReason::HostVisibility);
        }
        if self.host_checks {
            for marker in ["/.flatpak-info", "/.dockerenv", "/run/.containerenv"] {
                if Path::new(marker)
                    .try_exists()
                    .map_err(|_| GuardReason::HostVisibility)?
                {
                    return Err(GuardReason::HostVisibility);
                }
            }
            let init = directory(proc, "1").map_err(|_| GuardReason::HostVisibility)?;
            let stat = read(&init, "stat").map_err(|_| GuardReason::HostVisibility)?;
            let start = stat
                .iter()
                .position(|b| *b == b'(')
                .ok_or(GuardReason::HostVisibility)?;
            let end = stat
                .iter()
                .rposition(|b| *b == b')')
                .ok_or(GuardReason::HostVisibility)?;
            if ![
                b"systemd".as_slice(),
                b"init",
                b"runit",
                b"s6-svscan",
                b"openrc-init",
            ]
            .contains(&&stat[start + 1..end])
            {
                return Err(GuardReason::HostVisibility);
            }
        }
        for pid in [self.self_pid, self.parent] {
            let dir = directory(proc, &pid.to_string()).map_err(|_| GuardReason::HostVisibility)?;
            let status = read(&dir, "status").map_err(|_| GuardReason::HostVisibility)?;
            if status
                .split(|b| *b == b'\n')
                .find(|s| s.starts_with(b"NSpid:"))
                .is_some_and(|line| {
                    line.split(|b| b.is_ascii_whitespace())
                        .filter(|s| !s.is_empty())
                        .count()
                        > 2
                })
            {
                return Err(GuardReason::HostVisibility);
            }
        }
        Ok(())
    }

    fn process(&self, dir: &OwnedFd, pid: u32) -> Result<Option<Process>, io::Error> {
        let status = read(dir, "status")?;
        let uid = status
            .split(|b| *b == b'\n')
            .find(|s| s.starts_with(b"Uid:"))
            .and_then(|s| {
                s.split(|b| b.is_ascii_whitespace())
                    .filter(|s| !s.is_empty())
                    .nth(1)
            })
            .and_then(|s| std::str::from_utf8(s).ok())
            .and_then(|s| s.parse::<u32>().ok())
            .ok_or_else(invalid)?;
        if uid != self.uid {
            return Ok(None);
        }
        let before = parse_stat(&read(dir, "stat")?).map_err(|_| invalid())?;
        if before.state == b'Z' || before.flags & 0x0020_0000 != 0 {
            return Ok(None);
        }
        let command = read(dir, "cmdline")?;
        let _ = read(dir, "cgroup")?;
        if command.is_empty() || command.split(|b| *b == 0).count() > 1024 {
            return Err(invalid());
        }
        let mut partial = false;
        let mut link = |name| -> Result<Option<PathBuf>, io::Error> {
            match readlinkat(dir, name, Vec::new()) {
                Ok(value) => Ok(Some(PathBuf::from(std::ffi::OsString::from_vec(
                    value.into_bytes(),
                )))),
                Err(rustix::io::Errno::ACCESS | rustix::io::Errno::PERM) => {
                    partial = true;
                    Ok(None)
                }
                Err(error) => Err(error.into()),
            }
        };
        let executable = link("exe")?;
        let cwd = link("cwd")?;
        let after = parse_stat(&read(dir, "stat")?).map_err(|_| invalid())?;
        if after.start != before.start || after.state == b'Z' {
            return Ok(None);
        }
        Ok(Some(Process {
            pid,
            parent: before.parent,
            start: before.start,
            executable,
            cwd,
            arguments: command
                .split(|b| *b == 0)
                .filter(|s| !s.is_empty())
                .map(<[u8]>::to_vec)
                .collect(),
            partial,
        }))
    }
}

impl Scanner for ProcFs {
    fn scan(&mut self) -> Result<Snapshot, GuardReason> {
        let started = Instant::now();
        let root = open(
            &self.root,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|_| GuardReason::MissingInsight)?;
        self.visibility(&root)?;
        let mut processes = Vec::new();
        let mut argument_bytes = 0;
        for (index, entry) in Dir::read_from(&root)
            .map_err(|_| GuardReason::MissingInsight)?
            .enumerate()
        {
            if index > 16384 {
                return Err(GuardReason::MissingInsight);
            }
            if started.elapsed() > Duration::from_millis(STALE_MS) {
                return Err(GuardReason::MonitorStale);
            }
            let entry = entry.map_err(|_| GuardReason::MissingInsight)?;
            let Some(pid) = entry
                .file_name()
                .to_str()
                .ok()
                .and_then(|s| s.parse::<u32>().ok())
            else {
                continue;
            };
            let result = directory(&root, &pid.to_string()).and_then(|dir| self.process(&dir, pid));
            match result {
                Ok(Some(process)) => {
                    argument_bytes += process.arguments.iter().map(Vec::len).sum::<usize>();
                    if argument_bytes > 16 * 1024 * 1024 {
                        return Err(GuardReason::MissingInsight);
                    }
                    processes.push(process);
                }
                Ok(None) => {}
                Err(error) if matches!(error.raw_os_error(), Some(2 | 3)) => {}
                Err(_) => return Err(GuardReason::MissingInsight),
            }
        }
        Ok(Snapshot { processes })
    }
}

fn invalid() -> io::Error {
    io::Error::from(io::ErrorKind::InvalidData)
}
fn directory(fd: &OwnedFd, name: &str) -> io::Result<OwnedFd> {
    openat(
        fd,
        name,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::empty(),
    )
    .map_err(Into::into)
}
fn read(fd: &OwnedFd, name: &str) -> io::Result<Vec<u8>> {
    let fd = openat(
        fd,
        name,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::empty(),
    )?;
    let mut bytes = Vec::new();
    File::from(fd)
        .take(MAX_PROC_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_PROC_BYTES {
        return Err(invalid());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
    };

    fn fixture(root: &Path, pid: u32, uid: u32, state: &str) {
        let dir = root.join(pid.to_string());
        fs::create_dir(&dir).unwrap();
        fs::write(
            dir.join("status"),
            format!("Uid:\t{uid}\t{uid}\t{uid}\t{uid}\nNSpid:\t{pid}\n"),
        )
        .unwrap();
        let mut fields = vec!["0"; 22];
        fields[0] = state;
        fields[1] = "1";
        fields[19] = "100";
        fs::write(
            dir.join("stat"),
            format!("{pid} (synthetic) {}", fields.join(" ")),
        )
        .unwrap();
        fs::write(dir.join("cmdline"), b"wine\0Z:\\games\\target\\game.exe\0").unwrap();
        fs::write(dir.join("cgroup"), "0::/synthetic\n").unwrap();
        symlink("/usr/bin/wine", dir.join("exe")).unwrap();
        symlink("/outside", dir.join("cwd")).unwrap();
    }

    #[test]
    fn real_uid_filter_zombie_vanished_and_unreadable_basic_fields() {
        assert_ne!(
            rustix::process::getuid().as_raw(),
            0,
            "run tests unprivileged"
        );
        let temp = tempfile::tempdir().unwrap();
        let uid = rustix::process::getuid().as_raw();
        let mut scanner = ProcFs {
            root: temp.path().into(),
            uid,
            self_pid: 10,
            parent: 11,
            host_checks: false,
        };
        fixture(temp.path(), 10, uid, "S");
        fixture(temp.path(), 11, uid, "S");
        fixture(temp.path(), 12, uid + 1, "S");
        fixture(temp.path(), 13, uid, "Z");
        // Different user's metadata beyond status must never be needed.
        fs::remove_file(temp.path().join("12/stat")).unwrap();
        fs::create_dir(temp.path().join("14")).unwrap(); // vanished status is ignored
        assert_eq!(scanner.scan().unwrap().processes.len(), 2);
        fs::set_permissions(
            temp.path().join("10/cmdline"),
            fs::Permissions::from_mode(0o0),
        )
        .unwrap();
        assert!(matches!(scanner.scan(), Err(GuardReason::MissingInsight)));
        fs::set_permissions(
            temp.path().join("10/cmdline"),
            fs::Permissions::from_mode(0o600),
        )
        .unwrap();
        fs::write(
            temp.path().join("10/status"),
            format!("Uid:\t{uid}\nNSpid:\t10\t2\n"),
        )
        .unwrap();
        assert!(matches!(scanner.scan(), Err(GuardReason::HostVisibility)));
    }
}
