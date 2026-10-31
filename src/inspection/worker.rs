use super::{
    files::identity,
    model::*,
    pe::{self, MAX_FILE_BYTES},
};
use crate::{guard::Guard, model::SchemaVersion};
use rustix::{
    fs::{OFlags, fcntl_getfl, fcntl_setfl},
    process::{
        Pid, Resource, Rlimit, Signal, WaitId, WaitIdOptions, kill_process_group, setrlimit, waitid,
    },
};
use sha2::{Digest as _, Sha256};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    os::unix::process::CommandExt,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub const WORKER_FLAG: &str = "--__inspection-worker-v1";
const MAX_OUTPUT: usize = 65_536;
const WALL_LIMIT: Duration = Duration::from_secs(5);

/// Internal re-exec entry. stdin is an already-open read-only file, never a path.
pub fn entry(arguments: &[String]) -> i32 {
    std::panic::set_hook(Box::new(|_| {}));
    if arguments.len() != 2 {
        return 1;
    }
    let Some(parent) = arguments[0].parse::<u32>().ok() else {
        return 1;
    };
    let Some(start) = arguments[1].parse::<u64>().ok() else {
        return 1;
    };
    if harden(parent, start).is_err() {
        return 1;
    }
    let Ok(fd) = rustix::io::dup(std::io::stdin()) else {
        return 1;
    };
    if !fcntl_getfl(&fd).is_ok_and(|flags| !flags.intersects(OFlags::WRONLY | OFlags::RDWR)) {
        return 1;
    }
    let mut file = File::from(fd);
    let packet = match collect(&mut file) {
        Ok(packet) => packet,
        Err(issue) => Packet {
            protocol: SchemaVersion::V1,
            identity: None,
            sha256: None,
            evidence: None,
            issue: Some(issue),
        },
    };
    match serde_json::to_vec(&packet) {
        Ok(bytes)
            if bytes.len() <= MAX_OUTPUT && std::io::stdout().lock().write_all(&bytes).is_ok() =>
        {
            0
        }
        _ => 1,
    }
}

fn harden(parent: u32, start: u64) -> Result<(), ()> {
    rustix::process::set_parent_process_death_signal(Some(Signal::KILL)).map_err(|_| ())?;
    if rustix::process::getppid().map(|pid| pid.as_raw_pid() as u32) != Some(parent)
        || process_start(parent)? != start
    {
        return Err(());
    }
    rustix::thread::set_no_new_privs(true).map_err(|_| ())?;
    for (resource, limit) in [
        (Resource::Cpu, 2),
        (Resource::As, 512 * 1024 * 1024),
        (Resource::Core, 0),
        (Resource::Fsize, 0),
    ] {
        setrlimit(
            resource,
            Rlimit {
                current: Some(limit),
                maximum: Some(limit),
            },
        )
        .map_err(|_| ())?;
    }
    Ok(())
}
pub(super) fn process_start(pid: u32) -> Result<u64, ()> {
    let mut bytes = Vec::new();
    File::open(format!("/proc/{pid}/stat"))
        .map_err(|_| ())?
        .take(65_537)
        .read_to_end(&mut bytes)
        .map_err(|_| ())?;
    if bytes.len() > 65_536 {
        return Err(());
    }
    crate::guard::parse_stat(&bytes)
        .map(|stat| stat.start)
        .map_err(|_| ())
}
fn hash_file(file: &mut File, size: u64) -> Result<Digest, FileIssue> {
    if size > MAX_FILE_BYTES {
        return Err(FileIssue::TooLarge);
    }
    file.seek(SeekFrom::Start(0))
        .map_err(|_| FileIssue::Changed)?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65_536];
    let mut remaining = size;
    while remaining != 0 {
        let count = remaining.min(buffer.len() as u64) as usize;
        file.read_exact(&mut buffer[..count])
            .map_err(|_| FileIssue::Changed)?;
        hash.update(&buffer[..count]);
        remaining -= count as u64;
    }
    if file
        .read(&mut buffer[..1])
        .map_err(|_| FileIssue::Changed)?
        != 0
    {
        return Err(FileIssue::Changed);
    }
    Ok(Digest::finish(hash))
}
fn collect(file: &mut File) -> Result<Packet, FileIssue> {
    let before = identity(&file.metadata().map_err(|_| FileIssue::Changed)?)?;
    let digest = hash_file(file, before.size)?;
    let evidence = pe::parse_reader(&mut *file);
    // Check metadata even when parsing failed, so a concurrent truncation is
    // reported as a changed file rather than a malformed original.
    if identity(&file.metadata().map_err(|_| FileIssue::Changed)?)? != before {
        return Err(FileIssue::Changed);
    }
    let evidence = evidence?;
    let second = hash_file(file, before.size)?;
    let after = identity(&file.metadata().map_err(|_| FileIssue::Changed)?)?;
    if before != after || digest != second {
        return Err(FileIssue::Changed);
    }
    Ok(Packet {
        protocol: SchemaVersion::V1,
        identity: Some(before),
        sha256: Some(digest),
        evidence: Some(evidence),
        issue: None,
    })
}

pub(super) fn run(file: File, guard: &Guard, expected: &FileIdentity) -> Result<Packet, FileIssue> {
    let executable = std::env::current_exe().map_err(|_| FileIssue::WorkerFailed)?;
    let mut command = Command::new(executable);
    command
        .arg(WORKER_FLAG)
        .arg(std::process::id().to_string())
        .arg(
            process_start(std::process::id())
                .map_err(|_| FileIssue::WorkerFailed)?
                .to_string(),
        )
        .env_clear()
        .stdin(Stdio::from(file));
    let bytes = supervise(&mut command, guard, WALL_LIMIT)?;
    validate_packet(&bytes, expected)
}

fn validate_packet(bytes: &[u8], expected: &FileIdentity) -> Result<Packet, FileIssue> {
    let packet: Packet = serde_json::from_slice(bytes).map_err(|_| FileIssue::WorkerProtocol)?;
    if let Some(issue) = packet.issue {
        if packet.identity.is_some()
            || packet.sha256.is_some()
            || packet.evidence.is_some()
            || !matches!(
                issue,
                FileIssue::Changed
                    | FileIssue::NotRegular
                    | FileIssue::TooLarge
                    | FileIssue::MalformedPe
                    | FileIssue::UnsupportedFormat
                    | FileIssue::ParserLimit
            )
        {
            return Err(FileIssue::WorkerProtocol);
        }
        return Err(issue);
    }
    if packet.identity.is_none()
        || packet.sha256.is_none()
        || packet
            .evidence
            .as_ref()
            .is_none_or(|e| e.import_count > 16_384 || e.export_count > 16_384)
    {
        return Err(FileIssue::WorkerProtocol);
    }
    if packet.identity.as_ref() != Some(expected) {
        return Err(FileIssue::Changed);
    }
    Ok(packet)
}

struct ManagedChild {
    child: Child,
    pid: Pid,
}
impl Drop for ManagedChild {
    fn drop(&mut self) {
        // The leader has not been reaped, so this cannot target a reused PGID.
        let _ = kill_process_group(self.pid, Signal::KILL);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn supervise(
    command: &mut Command,
    guard: &Guard,
    timeout: Duration,
) -> Result<Vec<u8>, FileIssue> {
    command
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);
    let child = guard
        .permit(crate::guard::CollectionLevel::Files, || command.spawn())
        .map_err(|error| match error {
            crate::guard::PermitError::Guard(_) => FileIssue::Cancelled,
            crate::guard::PermitError::Io => FileIssue::WorkerFailed,
        })?;
    let pid = Pid::from_raw(child.id() as i32).ok_or(FileIssue::WorkerFailed)?;
    let mut managed = ManagedChild { child, pid };
    let mut stdout = managed.child.stdout.take().ok_or(FileIssue::WorkerFailed)?;
    fcntl_setfl(
        &stdout,
        fcntl_getfl(&stdout).map_err(|_| FileIssue::WorkerFailed)? | OFlags::NONBLOCK,
    )
    .map_err(|_| FileIssue::WorkerFailed)?;
    let started = Instant::now();
    let mut output = Vec::new();
    loop {
        if guard.reason().is_some() {
            return Err(FileIssue::Cancelled);
        }
        if started.elapsed() >= timeout {
            return Err(FileIssue::WorkerTimeout);
        }
        // One bounded read per iteration keeps cancellation responsive under flooding.
        let mut buffer = [0u8; 8192];
        match stdout.read(&mut buffer) {
            Ok(count) => {
                if output.len() + count > MAX_OUTPUT {
                    return Err(FileIssue::WorkerOutputLimit);
                }
                output.extend_from_slice(&buffer[..count]);
                if count != 0 {
                    continue;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(_) => return Err(FileIssue::WorkerFailed),
        }
        if let Some(status) = waitid(
            WaitId::Pid(pid),
            WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT,
        )
        .map_err(|_| FileIssue::WorkerFailed)?
        {
            if status.exit_status() != Some(0) {
                return Err(FileIssue::WorkerFailed);
            }
            // Drain bytes written between the previous read and observing exit.
            loop {
                match stdout.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(count) => {
                        if output.len() + count > MAX_OUTPUT {
                            return Err(FileIssue::WorkerOutputLimit);
                        }
                        output.extend_from_slice(&buffer[..count]);
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) => return Err(FileIssue::WorkerFailed),
                }
            }
            if guard.reason().is_some() {
                return Err(FileIssue::Cancelled);
            }
            return Ok(output);
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests;
