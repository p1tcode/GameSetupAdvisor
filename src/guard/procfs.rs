use super::insight::ReadFailure;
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
// Linux sched.h flags, exposed through /proc/PID/stat (S019).
const PF_EXITING: u64 = 0x0000_0004;
const PF_KTHREAD: u64 = 0x0020_0000;

fn terminal_process(state: &Stat) -> bool {
    state.threads == 1 && matches!(state.state, b'Z' | b'X' | b'x')
}

fn exiting_task(state: &Stat) -> bool {
    matches!(state.state, b'Z' | b'X' | b'x') || state.flags & PF_EXITING != 0
}

// A zombie leader can retain siblings while kernel teardown finishes. Prove
// each task has stopped userspace execution; never infer that from the leader.
// Thread read failures stay local: a vanished sibling is not a vanished process.
fn exiting_thread_group(dir: &OwnedFd, pid: u32, leader: &Stat) -> bool {
    const MAX_THREADS: usize = 64;
    fn ids(root: &OwnedFd) -> Option<Vec<u32>> {
        let mut ids = Vec::new();
        for entry in Dir::read_from(root).ok()? {
            let entry = entry.ok()?;
            let name = entry.file_name().to_str().ok()?;
            if matches!(name, "." | "..") {
                continue;
            }
            if ids.len() == MAX_THREADS {
                return None;
            }
            ids.push(name.parse::<u32>().ok().filter(|n| *n > 0)?);
        }
        ids.sort_unstable();
        (!ids.windows(2).any(|w| w[0] == w[1])).then_some(ids)
    }
    let verify = || -> Option<()> {
        if !exiting_task(leader) || !(2..=MAX_THREADS as u32).contains(&leader.threads) {
            return None;
        }
        let started = Instant::now();
        let root = directory(dir, "task").ok()?;
        let first = ids(&root)?;
        if first.len() != leader.threads as usize || !first.contains(&pid) {
            return None;
        }
        let mut identities = Vec::new();
        for id in &first {
            if started.elapsed() > Duration::from_millis(5) {
                return None;
            }
            let task = directory(&root, &id.to_string()).ok()?;
            let state = read_state(&task, InsightStage::FinalState).ok()?;
            if !exiting_task(&state) || (*id == pid && state.start != leader.start) {
                return None;
            }
            identities.push((*id, state.start));
        }
        if ids(&root)? != first {
            return None;
        }
        for (id, start) in identities {
            if started.elapsed() > Duration::from_millis(5) {
                return None;
            }
            let task = directory(&root, &id.to_string()).ok()?;
            let state = read_state(&task, InsightStage::FinalState).ok()?;
            if state.start != start || !exiting_task(&state) {
                return None;
            }
        }
        let final_state = read_state(dir, InsightStage::FinalState).ok()?;
        (started.elapsed() <= Duration::from_millis(5)
            && final_state.start == leader.start
            && final_state.threads == leader.threads
            && exiting_task(&final_state))
        .then_some(())
    };
    verify().is_some()
}

pub(super) struct ProcFs {
    root: PathBuf,
    uid: u32,
    self_pid: u32,
    parent: u32,
    host_checks: bool,
    last_failure: Option<InsightDetail>,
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
            last_failure: None,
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

    fn process(&self, dir: &OwnedFd, pid: u32) -> Result<Option<Process>, ReadFailure> {
        let status = read_at(dir, "status", InsightStage::Identity)?;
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
            .ok_or_else(|| ReadFailure::new(InsightStage::Identity, InsightIssue::InvalidData))?;
        if uid != self.uid {
            return Ok(None);
        }
        let before = read_state(dir, InsightStage::InitialState)?;
        if terminal_process(&before) || before.flags & PF_KTHREAD != 0 {
            return Ok(None);
        }
        Self::process_after_stat(dir, pid, before)
    }

    fn process_after_stat(
        dir: &OwnedFd,
        pid: u32,
        before: Stat,
    ) -> Result<Option<Process>, ReadFailure> {
        let command = read_at(dir, "cmdline", InsightStage::CommandLine)?;
        let _ = read_at(dir, "cgroup", InsightStage::ControlGroup)?;
        if command.is_empty() {
            Self::confirm_empty_command_exit(
                before,
                || read_state(dir, InsightStage::FinalState),
                |after| exiting_thread_group(dir, pid, after),
            )?;
            return Ok(None);
        }
        if command.split(|b| *b == 0).count() > 1024 {
            return Err(ReadFailure::new(
                InsightStage::CommandLine,
                InsightIssue::LimitExceeded,
            ));
        }
        let mut partial = false;
        let mut link = |name, stage| -> Result<Option<PathBuf>, ReadFailure> {
            match readlinkat(dir, name, Vec::new()) {
                Ok(value) => Ok(Some(PathBuf::from(std::ffi::OsString::from_vec(
                    value.into_bytes(),
                )))),
                Err(rustix::io::Errno::ACCESS | rustix::io::Errno::PERM) => {
                    partial = true;
                    Ok(None)
                }
                Err(error) => Err(ReadFailure::io(stage, error.into())),
            }
        };
        let executable = link("exe", InsightStage::Executable)?;
        let cwd = link("cwd", InsightStage::WorkingDirectory)?;
        let after = read_state(dir, InsightStage::FinalState)?;
        if after.start != before.start || terminal_process(&after) {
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

    fn confirm_empty_command_exit(
        before: Stat,
        mut state: impl FnMut() -> Result<Stat, ReadFailure>,
        mut group_exited: impl FnMut(&Stat) -> bool,
    ) -> Result<(), ReadFailure> {
        // Command memory can disappear before the whole thread group finishes
        // exiting. Recheck through the same open proc directory at most twice,
        // only when positive exit evidence exists. Require one remaining thread
        // or positive exit proof for every sibling; unknown siblings fail closed.
        let mut rechecks = 0;
        loop {
            let after = state()?;
            if after.start != before.start
                || terminal_process(&after)
                || (after.threads == 1 && after.flags & PF_EXITING != 0)
                || group_exited(&after)
            {
                return Ok(());
            }
            if rechecks < 2
                && after.threads > 1
                && (after.flags & PF_EXITING != 0 || matches!(after.state, b'Z' | b'X' | b'x'))
            {
                rechecks += 1;
                thread::sleep(Duration::from_millis(1));
                continue;
            }
            let mut failure =
                ReadFailure::new(InsightStage::CommandLine, InsightIssue::EmptyCommandLine);
            let detail = failure.detail.as_mut().unwrap();
            detail.process_state = Some(after.state.into());
            detail.process_flags = Some(after.flags);
            detail.process_threads = Some(after.threads);
            return Err(failure);
        }
    }
}

impl Scanner for ProcFs {
    fn scan(&mut self) -> Result<Snapshot, GuardReason> {
        self.last_failure = None;
        self.read_scan().map_err(|failure| {
            self.last_failure = failure.detail;
            failure.reason
        })
    }
    fn failure_detail(&self) -> Option<InsightDetail> {
        self.last_failure
    }
}

impl ProcFs {
    fn read_scan(&mut self) -> Result<Snapshot, ReadFailure> {
        let started = Instant::now();
        let root = open(
            &self.root,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|e| ReadFailure::io(InsightStage::ProcessList, e.into()))?;
        self.visibility(&root)?;
        let mut processes = Vec::new();
        let mut argument_bytes = 0;
        for (index, entry) in Dir::read_from(&root)
            .map_err(|e| ReadFailure::io(InsightStage::ProcessList, e.into()))?
            .enumerate()
        {
            if index > 16384 {
                return Err(ReadFailure::new(
                    InsightStage::ScanBudget,
                    InsightIssue::LimitExceeded,
                ));
            }
            if started.elapsed() > Duration::from_millis(STALE_MS) {
                return Err(GuardReason::MonitorStale.into());
            }
            let entry = entry.map_err(|e| ReadFailure::io(InsightStage::ProcessList, e.into()))?;
            let Some(pid) = entry
                .file_name()
                .to_str()
                .ok()
                .and_then(|s| s.parse::<u32>().ok())
            else {
                continue;
            };
            let result = directory(&root, &pid.to_string())
                .map_err(|e| ReadFailure::io(InsightStage::ProcessDirectory, e))
                .and_then(|dir| self.process(&dir, pid));
            match result {
                Ok(Some(process)) => {
                    argument_bytes += process.arguments.iter().map(Vec::len).sum::<usize>();
                    if argument_bytes > 16 * 1024 * 1024 {
                        return Err(ReadFailure::new(
                            InsightStage::ScanBudget,
                            InsightIssue::LimitExceeded,
                        ));
                    }
                    processes.push(process);
                }
                Ok(None) => {}
                Err(error) if error.vanished() => {}
                Err(error) => return Err(error),
            }
        }
        Ok(Snapshot { processes })
    }
}

fn read_at(dir: &OwnedFd, name: &str, stage: InsightStage) -> Result<Vec<u8>, ReadFailure> {
    read(dir, name).map_err(|e| ReadFailure::io(stage, e))
}
fn read_state(dir: &OwnedFd, stage: InsightStage) -> Result<Stat, ReadFailure> {
    parse_stat(&read_at(dir, "stat", stage)?)
        .map_err(|_| ReadFailure::new(stage, InsightIssue::InvalidData))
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
        fields[17] = "1";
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
    fn process_exiting_between_stat_and_cmdline_is_not_lost_visibility() {
        let temp = tempfile::tempdir().unwrap();
        fixture(temp.path(), 20, 1000, "S");
        let root = open(
            temp.path(),
            OFlags::RDONLY | OFlags::DIRECTORY,
            Mode::empty(),
        )
        .unwrap();
        let dir = directory(&root, "20").unwrap();
        let before = parse_stat(&read(&dir, "stat").unwrap()).unwrap();
        // The first stat read saw a live process. It exits before cmdline is read.
        // Keep the synthetic links readable so only final state verification
        // distinguishes a normal exit from an unreadable live process.
        let path = temp.path().join("20/stat");
        let stat = fs::read_to_string(&path).unwrap();
        fs::write(path, stat.replacen(") S ", ") Z ", 1)).unwrap();
        fs::write(temp.path().join("20/cmdline"), b"").unwrap();
        assert!(
            ProcFs::process_after_stat(&dir, 20, before)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn empty_command_during_kernel_exit_requires_the_only_thread_to_be_exiting() {
        // Observed failure: running state, PF_EXITING set, command memory gone.
        // Keep live/unknown threads and other empty live commands fail-closed.
        for (state, flags, threads, ignored) in [
            ("R", 0x40000c, 1, true),
            ("S", 0x40000c, 1, true),
            ("R", 0x400008, 1, false),
            ("R", 0x40000c, 2, false),
            ("R", 0x40000c, 0, false),
            ("Z", 0x40000c, 2, false),
        ] {
            let temp = tempfile::tempdir().unwrap();
            fixture(temp.path(), 20, 1000, "S");
            let root = open(
                temp.path(),
                OFlags::RDONLY | OFlags::DIRECTORY,
                Mode::empty(),
            )
            .unwrap();
            let dir = directory(&root, "20").unwrap();
            let before = read_state(&dir, InsightStage::InitialState).unwrap();
            let mut fields = vec!["0".to_owned(); 22];
            fields[0] = state.into();
            fields[1] = "1".into();
            fields[6] = flags.to_string();
            fields[17] = threads.to_string();
            fields[19] = "100".into();
            fs::write(
                temp.path().join("20/stat"),
                format!("20 (synthetic) {}", fields.join(" ")),
            )
            .unwrap();
            fs::write(temp.path().join("20/cmdline"), b"").unwrap();
            // Cover both initial state filtering and a transition after that read.
            let scanner = ProcFs {
                root: temp.path().into(),
                uid: 1000,
                self_pid: 20,
                parent: 1,
                host_checks: false,
                last_failure: None,
            };
            let from_initial_state = scanner.process(&dir, 20);
            assert_eq!(from_initial_state.is_ok(), ignored);
            let result = ProcFs::process_after_stat(&dir, 20, before);
            if ignored {
                assert!(result.unwrap().is_none(), "{state}/{flags}/{threads}");
            } else {
                let detail = result
                    .err()
                    .expect("incomplete live-process evidence must stop collection")
                    .detail
                    .unwrap();
                assert_eq!(detail.issue, InsightIssue::EmptyCommandLine);
                assert_eq!(detail.process_threads, Some(threads));
            }
        }
    }

    #[test]
    fn thread_group_exit_is_rechecked_but_unknown_siblings_never_count_as_exited() {
        for (samples, accepted) in [
            (vec![(b'Z', PF_EXITING, 2), (b'Z', PF_EXITING, 1)], true),
            (vec![(b'R', PF_EXITING, 2), (b'R', PF_EXITING, 1)], true),
            (
                vec![
                    (b'Z', PF_EXITING, 3),
                    (b'Z', PF_EXITING, 2),
                    (b'Z', PF_EXITING, 1),
                ],
                true,
            ),
            (vec![(b'Z', PF_EXITING, 2); 3], false),
            (vec![(b'Z', PF_EXITING, 2), (b'S', 0, 2)], false),
            (vec![(b'R', 0, 1)], false),
            (vec![(b'R', 0, 2)], false),
        ] {
            let before = Stat {
                parent: 1,
                start: 100,
                state: b'S',
                flags: 0,
                threads: 2,
            };
            let mut reads = 0;
            let result = ProcFs::confirm_empty_command_exit(
                before,
                || {
                    let (state, flags, threads) = samples[reads];
                    reads += 1;
                    Ok(Stat {
                        parent: 1,
                        start: 100,
                        state,
                        flags,
                        threads,
                    })
                },
                |_| false,
            );
            assert_eq!(result.is_ok(), accepted, "{samples:?}");
            assert_eq!(reads, samples.len());
            if let Err(error) = result {
                let detail = error.detail.unwrap();
                assert_eq!(detail.issue, InsightIssue::EmptyCommandLine);
                assert_eq!(detail.process_threads, Some(samples.last().unwrap().2));
            }
        }
        let before = Stat {
            parent: 1,
            start: 100,
            state: b'S',
            flags: 0,
            threads: 2,
        };
        let mut reads = 0;
        let error = ProcFs::confirm_empty_command_exit(
            before,
            || {
                reads += 1;
                if reads == 1 {
                    Ok(Stat {
                        parent: 1,
                        start: 100,
                        state: b'Z',
                        flags: PF_EXITING,
                        threads: 2,
                    })
                } else {
                    Err(ReadFailure::new(
                        InsightStage::FinalState,
                        InsightIssue::InvalidData,
                    ))
                }
            },
            |_| false,
        )
        .unwrap_err();
        assert_eq!(reads, 2);
        assert_eq!(error.detail.unwrap().issue, InsightIssue::InvalidData);
    }

    #[test]
    fn empty_command_requires_every_remaining_task_to_be_verified_exiting() {
        fn state(path: &Path, task_state: &str, flags: u64, threads: u32, start: u64) {
            let mut fields = vec!["0".to_owned(); 22];
            fields[0] = task_state.into();
            fields[1] = "1".into();
            fields[6] = flags.to_string();
            fields[17] = threads.to_string();
            fields[19] = start.to_string();
            fs::write(path, format!("20 (synthetic) {}", fields.join(" "))).unwrap();
        }
        for case in 0..9 {
            let temp = tempfile::tempdir().unwrap();
            fixture(temp.path(), 20, 1000, "S");
            let root = open(
                temp.path(),
                OFlags::RDONLY | OFlags::DIRECTORY,
                Mode::empty(),
            )
            .unwrap();
            let dir = directory(&root, "20").unwrap();
            let before = read_state(&dir, InsightStage::InitialState).unwrap();
            let task = temp.path().join("20/task");
            fs::create_dir(&task).unwrap();
            fixture(&task, 20, 1000, "Z");
            fixture(&task, 21, 1000, "R");
            state(&temp.path().join("20/stat"), "Z", PF_EXITING, 2, 100);
            state(&task.join("20/stat"), "Z", PF_EXITING, 2, 100);
            state(&task.join("21/stat"), "R", PF_EXITING, 2, 101);
            fs::write(temp.path().join("20/cmdline"), b"").unwrap();
            match case {
                0 => {}
                1 => state(&task.join("21/stat"), "R", 0, 2, 101),
                2 => fs::remove_file(task.join("21/stat")).unwrap(),
                3 => state(&task.join("20/stat"), "Z", PF_EXITING, 2, 102),
                4 => state(&temp.path().join("20/stat"), "Z", PF_EXITING, 3, 100),
                5 => {
                    fs::remove_file(task.join("21/stat")).unwrap();
                    symlink(task.join("20/stat"), task.join("21/stat")).unwrap();
                }
                6 => fs::write(task.join("21/stat"), b"malformed").unwrap(),
                7 => state(&temp.path().join("20/stat"), "Z", PF_EXITING, 65, 100),
                _ => fixture(&task, 22, 1000, "S"),
            }
            let result = ProcFs::process_after_stat(&dir, 20, before);
            if case == 0 {
                assert!(result.unwrap().is_none());
            } else {
                let error = result
                    .err()
                    .expect("unknown or live siblings must stop collection");
                assert!(
                    !error.vanished(),
                    "a missing task must not hide the whole process"
                );
                assert_eq!(error.detail.unwrap().issue, InsightIssue::EmptyCommandLine);
            }
        }
    }

    #[test]
    fn empty_or_unreadable_live_metadata_still_blocks() {
        for case in 0..4 {
            let temp = tempfile::tempdir().unwrap();
            fixture(temp.path(), 20, 1000, "S");
            let root = open(
                temp.path(),
                OFlags::RDONLY | OFlags::DIRECTORY,
                Mode::empty(),
            )
            .unwrap();
            let dir = directory(&root, "20").unwrap();
            let before = parse_stat(&read(&dir, "stat").unwrap()).unwrap();
            match case {
                0 => fs::write(temp.path().join("20/cmdline"), b"").unwrap(),
                1 => fs::set_permissions(
                    temp.path().join("20/cmdline"),
                    fs::Permissions::from_mode(0o0),
                )
                .unwrap(),
                2 => fs::write(temp.path().join("20/stat"), b"malformed").unwrap(),
                _ => fs::write(temp.path().join("20/cmdline"), b"x\0".repeat(1025)).unwrap(),
            }
            assert!(
                ProcFs::process_after_stat(&dir, 20, before).is_err(),
                "case {case}"
            );
        }
    }

    #[test]
    fn owned_child_exit_is_rechecked_before_reporting_missing_insight() {
        // Read only this test's child, and reap it even if an assertion fails.
        struct Reap(std::process::Child);
        impl Drop for Reap {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let mut child = Reap(
            std::process::Command::new("sleep")
                .arg("30")
                .spawn()
                .unwrap(),
        );
        let root = open("/proc", OFlags::RDONLY | OFlags::DIRECTORY, Mode::empty()).unwrap();
        let pid = child.0.id();
        let dir = directory(&root, &pid.to_string()).unwrap();
        let before = parse_stat(&read(&dir, "stat").unwrap()).unwrap();
        assert_ne!(before.state, b'Z');
        child.0.kill().unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let after = parse_stat(&read(&dir, "stat").unwrap()).unwrap();
            if after.state == b'Z' {
                break;
            }
            assert!(Instant::now() < deadline, "owned child did not exit");
            thread::sleep(Duration::from_millis(1));
        }
        assert!(read(&dir, "cmdline").unwrap().is_empty());
        assert!(
            ProcFs::process_after_stat(&dir, pid, before)
                .unwrap()
                .is_none()
        );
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
            last_failure: None,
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
        let detail = scanner.failure_detail().unwrap();
        assert_eq!(detail.stage, InsightStage::CommandLine);
        assert_eq!(detail.issue, InsightIssue::PermissionDenied);
        assert_eq!(detail.os_error, Some(13));
        fs::set_permissions(
            temp.path().join("10/cmdline"),
            fs::Permissions::from_mode(0o600),
        )
        .unwrap();
        assert!(scanner.scan().is_ok());
        assert_eq!(scanner.failure_detail(), None);
        fs::write(
            temp.path().join("10/status"),
            format!("Uid:\t{uid}\nNSpid:\t10\t2\n"),
        )
        .unwrap();
        assert!(matches!(scanner.scan(), Err(GuardReason::HostVisibility)));
    }
}
