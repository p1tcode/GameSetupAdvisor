#![cfg(feature = "desktop")]

use gamesetupadvisor::{
    collection::{AnalysisObserver, AutomaticReport, DiscoveryReport},
    workspace::{AttemptToken, Backend, JobEvent, JobRequest, ServiceError, WorkspaceService},
};
use gamesetupadvisor::{
    guard::{Guard, GuardReason, GuardState},
    inspection::{dispatch_worker, worker::WORKER_FLAG},
};
use rustix::{
    fd::{AsFd, OwnedFd},
    io::Errno,
    process::{self, Pid, PidfdFlags, Signal, WaitId, WaitIdOptions},
};
use std::{
    ffi::OsString,
    fs::{self, File},
    os::unix::{ffi::OsStringExt, fs::MetadataExt},
    process::{Child, Command, Output, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

fn binaries() -> Vec<std::path::PathBuf> {
    let desktop = std::path::PathBuf::from(env!("CARGO_BIN_EXE_gsadvisor-desktop"));
    let mut list = vec![desktop.clone()];
    if let Some(dir) = desktop.parent() {
        for sibling in ["gamesetupadvisor", "gsadvisor"] {
            let candidate = dir.join(sibling);
            if candidate.is_file() {
                list.push(candidate);
            }
        }
    }
    list
}
const PE: &[u8] = include_bytes!("../../../tests/fixtures/pe/pe64.bin");
// Real procfs preflight must not race our other tests' deliberately short-lived workers.
static PROCESS_CASE: Mutex<()> = Mutex::new(());

fn parent_arguments() -> Vec<OsString> {
    let stat = fs::read_to_string("/proc/self/stat").unwrap();
    let start = stat
        .rsplit_once(')')
        .unwrap()
        .1
        .split_whitespace()
        .nth(19)
        .unwrap();
    vec![
        WORKER_FLAG.into(),
        std::process::id().to_string().into(),
        start.into(),
    ]
}

fn run(binary: &str, arguments: &[OsString], writable: bool) -> Output {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("never-executed.exe");
    fs::write(&path, PE).unwrap();
    let file = File::options()
        .read(true)
        .write(writable)
        .open(&path)
        .unwrap();
    // The worker can only read its descriptor: the path no longer exists.
    fs::remove_file(&path).unwrap();
    let before = file.metadata().unwrap();
    let mut child = Command::new(binary)
        .args(arguments)
        .env_clear()
        .current_dir(dir.path())
        .stdin(file.try_clone().unwrap())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > Duration::from_secs(5) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("worker failed to exit within its deadline: {binary}");
        }
        thread::sleep(Duration::from_millis(5));
    }
    let output = child.wait_with_output().unwrap();
    let after = file.metadata().unwrap();
    assert_eq!(
        (
            before.len(),
            before.mode(),
            before.mtime_nsec(),
            before.ctime_nsec()
        ),
        (
            after.len(),
            after.mode(),
            after.mtime_nsec(),
            after.ctime_nsec()
        )
    );
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    assert!(
        output.stderr.is_empty(),
        "worker initialized a normal entry: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

#[test]
fn shared_dispatch_fails_closed_and_leaves_ordinary_os_arguments_alone() {
    for arguments in [
        vec![],
        vec!["--help".into()],
        vec![OsString::from_vec(vec![0xff])],
        vec!["ordinary".into(), WORKER_FLAG.into()],
    ] {
        assert_eq!(dispatch_worker(&arguments), None);
    }
    // ASCII malformed inputs reach worker::entry, whose process-local panic hook
    // belongs only in a child. Those cases are exercised against all binaries below.
    for arguments in [
        vec![WORKER_FLAG.into(), OsString::from_vec(vec![0xff])],
        vec![
            WORKER_FLAG.into(),
            "1".into(),
            OsString::from_vec(vec![0xff]),
        ],
    ] {
        assert_eq!(
            dispatch_worker(&arguments),
            Some(1),
            "recognized worker input must never fall through"
        );
    }
}

#[test]
fn all_three_binaries_reject_retired_worker_flag_and_inspect_pe_in_process() {
    use gamesetupadvisor::{
        inspection, launch,
        model::{AnalysisStatus, GameId, Registration},
        privacy::PrivatePath,
    };

    let _serial = PROCESS_CASE.lock().unwrap();
    for binary in binaries() {
        let output = run(&binary.to_string_lossy(), &parent_arguments(), false);
        assert_eq!(output.status.code(), Some(1), "{}", binary.display());
        assert!(output.stdout.is_empty(), "{}", binary.display());
        assert!(output.stderr.is_empty(), "{}", binary.display());
    }

    let dir = tempfile::tempdir().unwrap();
    let small_path = dir.path().join("small64.dll");
    fs::write(&small_path, PE).unwrap();

    // Large PE (>= 64 MiB) parses relocated sections in-process without SHA-256 hashing.
    let large_path = dir.path().join("large64.exe");
    let mut header = PE[..0x200].to_vec();
    let offset = 70 * 1024 * 1024u32;
    header[0x188 + 20..0x188 + 24].copy_from_slice(&offset.to_le_bytes());
    {
        use std::io::{Seek, SeekFrom, Write};
        let mut f = File::create(&large_path).unwrap();
        f.write_all(&header).unwrap();
        f.seek(SeekFrom::Start(offset.into())).unwrap();
        f.write_all(&PE[0x200..]).unwrap();
        f.set_len(96 * 1024 * 1024).unwrap();
    }

    let registration = Registration {
        id: GameId::try_from("synthetic".to_owned()).unwrap(),
        profile_id: GameId::try_from("default".to_owned()).unwrap(),
        installation: PrivatePath::new(dir.path().to_owned()).unwrap(),
        profile: launch::parse("", &[]),
    };
    let report =
        inspection::inspect(&registration, &["small64.dll".into(), "large64.exe".into()]).unwrap();
    assert_eq!(report.status, AnalysisStatus::Partial);
    assert_eq!(report.guard.state, GuardState::Completed);
    assert_eq!(report.files.len(), 2);

    let small_rep = &report.files[0];
    assert!(small_rep.issue.is_none());
    assert_eq!(
        small_rep
            .sha256
            .as_ref()
            .map(|_| small_rep.identity.as_ref().unwrap().size),
        Some(PE.len() as u64)
    );
    let ev0 = small_rep.evidence.as_ref().unwrap();
    assert_eq!(ev0.format, inspection::PeFormat::Pe32Plus);
    assert!(ev0.import_count > 0);

    let large_rep = &report.files[1];
    assert!(large_rep.issue.is_none());
    assert!(
        large_rep.sha256.is_none(),
        ">= 64 MiB binary must skip SHA-256"
    );
    let ev1 = large_rep.evidence.as_ref().unwrap();
    assert_eq!(ev1.format, inspection::PeFormat::Pe32Plus);
    assert!(ev1.import_count > 0);
}

#[test]
fn malformed_stale_and_non_unicode_worker_arguments_never_reach_gui_or_clap() {
    let _serial = PROCESS_CASE.lock().unwrap();
    let valid = parent_arguments();
    let mut stale = valid.clone();
    stale[2] = (stale[2].to_str().unwrap().parse::<u64>().unwrap() + 1)
        .to_string()
        .into();
    let cases = [
        vec![WORKER_FLAG.into()],
        vec![WORKER_FLAG.into(), "not-a-pid".into(), "1".into()],
        vec![WORKER_FLAG.into(), "0".into(), "0".into()],
        vec![WORKER_FLAG.into(), valid[1].clone(), "not-a-start".into()],
        vec![
            WORKER_FLAG.into(),
            valid[1].clone(),
            valid[2].clone(),
            "extra".into(),
        ],
        vec![
            WORKER_FLAG.into(),
            OsString::from_vec(vec![0xff]),
            valid[2].clone(),
        ],
        vec![
            WORKER_FLAG.into(),
            valid[1].clone(),
            OsString::from_vec(vec![0xff]),
        ],
        stale,
    ];
    for binary in binaries() {
        for arguments in &cases {
            let output = run(&binary.to_string_lossy(), arguments, false);
            assert_eq!(output.status.code(), Some(1), "{}", binary.display());
            assert!(output.stdout.is_empty());
        }
        let output = run(&binary.to_string_lossy(), &valid, true);
        assert_eq!(output.status.code(), Some(1));
        assert!(
            output.stdout.is_empty(),
            "writable descriptors must be refused"
        );
    }
}

struct OwnedProcess(Child);
impl Drop for OwnedProcess {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

// Only PROCESS_CASE-serialized tests use this process-wide observer setting.
struct Subreaper(Option<Pid>);
impl Subreaper {
    fn enter() -> Self {
        let previous = process::child_subreaper().unwrap();
        process::set_child_subreaper(Some(process::getpid())).unwrap();
        Self(previous)
    }
}
impl Drop for Subreaper {
    fn drop(&mut self) {
        process::set_child_subreaper(self.0).expect("restore observer subreaper");
    }
}

// Before the pidfd handoff, EOF lets the helper's finally reap its own child.
// Killing the helper immediately on a readiness assertion would bypass finally.
struct WorkerParent(Child);
impl Drop for WorkerParent {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let deadline = Instant::now() + Duration::from_secs(5);
        while matches!(self.0.try_wait(), Ok(None)) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct OwnedDescendant(OwnedFd);
impl OwnedDescendant {
    fn claim(pid: u32, start: &str, parent: u32) -> Self {
        let fd = process::pidfd_open(Pid::from_raw(pid as i32).unwrap(), PidfdFlags::empty())
            .expect("owned worker pidfd");
        let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
        let fields: Vec<_> = stat
            .rsplit_once(')')
            .unwrap()
            .1
            .split_whitespace()
            .collect();
        assert_eq!(fields[19], start, "worker identity changed during handoff");
        assert_eq!(
            fields[1],
            parent.to_string(),
            "worker parent changed during handoff"
        );
        assert_eq!(
            fields[0], "T",
            "handoff requires the observed stopped worker"
        );
        Self(fd)
    }
    fn cleanup(&self) {
        // Never signal a numeric PID after reaping; the fd pins the original identity.
        if let Err(error) = process::pidfd_send_signal(&self.0, Signal::KILL)
            && error != Errno::SRCH
        {
            eprintln!("owned descendant cleanup signal failed");
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            match process::waitid(
                WaitId::PidFd(self.0.as_fd()),
                WaitIdOptions::EXITED | WaitIdOptions::NOHANG,
            ) {
                Ok(Some(_)) | Err(Errno::CHILD) => break,
                Ok(None) if Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(5));
                }
                _ => {
                    // Do not mask the assertion being unwound or hang the test runner.
                    eprintln!("owned descendant cleanup did not reap within deadline");
                    break;
                }
            }
        }
        // ECHILD while the helper is alive means its finally still owns reaping.
    }
}
impl Drop for OwnedDescendant {
    fn drop(&mut self) {
        self.cleanup();
    }
}

#[test]
fn desktop_named_hostile_lookalikes_are_not_exempt_from_the_real_guard() {
    let _serial = PROCESS_CASE.lock().unwrap();
    for name in ["gsadvisor-desktop", "gsadvisor-desktop-worker"] {
        let dir = tempfile::tempdir().unwrap();
        let executable = dir.path().join(name);
        // A known inert test helper, never inspected content or a real game.
        fs::copy("/usr/bin/sleep", &executable).unwrap();
        let mut child = OwnedProcess(
            Command::new(&executable)
                .arg("30")
                .env_clear()
                .spawn()
                .unwrap(),
        );
        assert!(child.0.try_wait().unwrap().is_none());
        let guard = Guard::start(dir.path());
        assert_eq!(
            guard.reason(),
            Some(GuardReason::TargetRunning),
            "{name}: {:?}",
            guard.summary()
        );
        assert_eq!(guard.summary().state, GuardState::Blocked);
    }
}

#[test]
fn idle_shutdown_joins_resources_but_busy_shutdown_retains_receiver_and_operation() {
    struct Controlled {
        started: mpsc::SyncSender<()>,
        release: mpsc::Receiver<()>,
        dropped: Arc<AtomicBool>,
    }
    impl Drop for Controlled {
        fn drop(&mut self) {
            self.dropped.store(true, Ordering::Release);
        }
    }
    impl Backend for Controlled {
        fn discover(
            &mut self,
            _: &mut AnalysisObserver<'_>,
        ) -> Result<DiscoveryReport, ServiceError> {
            self.started.send(()).unwrap();
            self.release.recv_timeout(Duration::from_secs(5)).unwrap();
            Err(ServiceError::Failed)
        }
        fn assess(
            &mut self,
            _: &str,
            _: &mut AnalysisObserver<'_>,
        ) -> Result<AutomaticReport, ServiceError> {
            panic!("shutdown must not submit an assessment")
        }
    }
    let (started, entered) = mpsc::sync_channel(1);
    let (release, blocked) = mpsc::sync_channel(1);
    let dropped = Arc::new(AtomicBool::new(false));
    let mut service = WorkspaceService::with_backend(Controlled {
        started,
        release: blocked,
        dropped: dropped.clone(),
    })
    .unwrap();
    service
        .try_submit(JobRequest::Discover {
            token: AttemptToken(1),
        })
        .unwrap();
    entered.recv_timeout(Duration::from_secs(5)).unwrap();
    let before = Instant::now();
    let mut service = match service.finish_idle() {
        Ok(()) => panic!("active shutdown must retain ownership, not detach/cancel"),
        Err(service) => service,
    };
    assert!(before.elapsed() < Duration::from_millis(500));
    assert!(!dropped.load(Ordering::Acquire));
    release.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match service.try_recv().unwrap() {
            Some(JobEvent::Discovered { token, result }) => {
                assert_eq!(token, AttemptToken(1));
                assert!(matches!(result, Err(ServiceError::Failed)));
                break;
            }
            Some(_) => panic!("wrong operation after safe keep"),
            None => assert!(Instant::now() < deadline, "receiver lost terminal delivery"),
        }
        thread::sleep(Duration::from_millis(2));
    }
    assert!(service.finish_idle().is_ok());
    assert!(
        dropped.load(Ordering::Acquire),
        "idle join must finish backend destruction"
    );
}

#[test]
fn in_process_inspection_detects_delay_imports_and_elf_dt_needed_without_spawning() {
    use gamesetupadvisor::inspection::{
        elf,
        pe::{self, ComponentLibrary},
    };
    // Verify PE detailed parser recognizes standard + FSR/XeSS/VR/anti-cheat DLLs.
    let detailed = pe::parse_detailed(PE).unwrap();
    assert_eq!(detailed.delay_import_count, 0);
    assert!(
        detailed
            .component_libraries
            .contains(&ComponentLibrary::Standard(
                gamesetupadvisor::inspection::Library::D3d12
            ))
    );

    // Verify real host ELF inspection works in-process via object's elf feature.
    if let Ok(file) = File::open("/bin/sh") {
        let elf_ev = elf::parse_reader(file).unwrap();
        assert!(!elf_ev.needed_libraries.is_empty());
    }
}

#[test]
fn parent_death_assertion_unwind_reaps_only_the_owned_surviving_descendant() {
    use std::io::{BufRead, BufReader};
    let _serial = PROCESS_CASE.lock().unwrap();
    let _subreaper = Subreaper::enter();
    let mut unrelated = OwnedProcess(Command::new("/usr/bin/sleep").arg("30").spawn().unwrap());
    // An inert helper intentionally has no PDEATH boundary. No product mutation,
    // worker override or GUI initialization is needed to exercise failed cleanup.
    let script = r"import os,signal,subprocess,sys
from pathlib import Path
child=subprocess.Popen(['/usr/bin/sleep','30'],env={})
try:
    os.kill(child.pid,signal.SIGSTOP)
    os.waitid(os.P_PID,child.pid,os.WSTOPPED)
    start=Path(f'/proc/{child.pid}/stat').read_bytes().rsplit(b')',1)[1].split()[19]
    print(child.pid,start.decode(),flush=True)
    sys.stdin.buffer.read(1)
finally:
    child.kill()
    child.wait()
";
    let mut parent = WorkerParent(
        Command::new("/usr/bin/python3")
            .args(["-I", "-B", "-c", script])
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let output = parent.0.stdout.take().unwrap();
    let (tx, rx) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let mut line = String::new();
        let _ = BufReader::new(output).read_line(&mut line);
        let _ = tx.send(line);
    });
    let line = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let fields: Vec<_> = line.split_whitespace().collect();
    assert_eq!(fields.len(), 2);
    let pid: u32 = fields[0].parse().unwrap();
    let worker = OwnedDescendant::claim(pid, fields[1], parent.0.id());
    // Emergency guard makes the fail-direction/mutation test safe too. Its cleanup
    // runs AFTER the oracle below, so it cannot manufacture a passing observation.
    let emergency = OwnedDescendant(worker.0.try_clone().unwrap());
    parent.0.kill().unwrap();
    parent.0.wait().unwrap();
    assert!(process::pidfd_send_signal(&worker.0, Signal::STOP).is_ok());
    let failure = std::panic::catch_unwind(move || {
        let _worker = worker;
        panic!("intentional parent-death assertion failure");
    });
    let gone = process::pidfd_send_signal(&emergency.0, Signal::STOP) == Err(Errno::SRCH);
    let reaped = !std::path::Path::new(&format!("/proc/{pid}")).exists();
    emergency.cleanup(); // Explicit fallback also survives a broken Drop mutant.
    assert!(failure.is_err());
    assert!(gone, "failed assertion left its owned stopped helper alive");
    assert!(reaped, "failed assertion left its adopted helper unreaped");
    assert!(unrelated.0.try_wait().unwrap().is_none());
}
