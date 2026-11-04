#![cfg(feature = "desktop")]

use gamesetupadvisor::{
    collection::{AnalysisObserver, AutomaticReport, DiscoveryReport},
    workspace::{AttemptToken, Backend, JobEvent, JobRequest, ServiceError, WorkspaceService},
};
use gamesetupadvisor::{
    guard::{Guard, GuardReason, GuardState},
    inspection::{dispatch_worker, worker::WORKER_FLAG},
};
use serde_json::Value;
use sha2::{Digest, Sha256};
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

const BINARIES: [&str; 3] = [
    env!("CARGO_BIN_EXE_gamesetupadvisor"),
    env!("CARGO_BIN_EXE_gsadvisor"),
    env!("CARGO_BIN_EXE_gsadvisor-desktop"),
];
const PE: &[u8] = include_bytes!("fixtures/pe/pe64.bin");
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
fn all_three_binaries_accept_descriptor_fed_pe_without_any_environment() {
    let _serial = PROCESS_CASE.lock().unwrap();
    for binary in BINARIES {
        let output = run(binary, &parent_arguments(), false);
        assert_eq!(output.status.code(), Some(0), "{binary}");
        assert!(output.stdout.len() <= 65_536);
        let packet: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(packet["protocol"], "v1");
        assert!(packet["issue"].is_null());
        assert_eq!(packet["identity"]["size"], PE.len());
        assert_eq!(packet["sha256"], format!("{:x}", Sha256::digest(PE)));
        assert_eq!(packet["evidence"]["format"], "pe32_plus");
        assert_eq!(packet["evidence"]["runtime_use"], "unknown");
        assert_eq!(packet["evidence"]["configured_use"], "unknown");
        assert!(packet["evidence"]["import_count"].as_u64().unwrap() > 0);
    }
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
    for binary in BINARIES {
        for arguments in &cases {
            let output = run(binary, arguments, false);
            assert_eq!(output.status.code(), Some(1), "{binary}");
            assert!(output.stdout.is_empty());
        }
        let output = run(binary, &valid, true);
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
    assert!(before.elapsed() < Duration::from_millis(100));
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
fn real_desktop_worker_parent_death_terminates_a_hardened_suspended_child() {
    use std::io::{BufRead, BufReader};
    let _serial = PROCESS_CASE.lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("synthetic-never-executed.exe");
    fs::write(&path, PE).unwrap();
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(96 * 1024 * 1024)
        .unwrap();
    let before = fs::metadata(&path).unwrap();
    let script = r#"import os,sys,subprocess,time,signal
from pathlib import Path
def identity(pid):
    return Path(f'/proc/{pid}/stat').read_bytes().rsplit(b')',1)[1].split()
with open(sys.argv[2],'rb') as file:
    child = subprocess.Popen([sys.argv[1], '--__inspection-worker-v1', str(os.getpid()), identity(os.getpid())[19].decode()], stdin=file, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env={}, close_fds=True)
try:
    end=time.monotonic()+3
    while time.monotonic()<end and child.poll() is None:
        if b'NoNewPrivs:\t1' in Path(f'/proc/{child.pid}/status').read_bytes():
            os.kill(child.pid,signal.SIGSTOP)
            while identity(child.pid)[0] != b'T':
                assert time.monotonic()<end
            print(child.pid, identity(child.pid)[19].decode(), flush=True)
            sys.stdin.buffer.read(1)
            break
        time.sleep(.002)
finally:
    child.kill()
    child.wait()
"#;
    let mut parent = OwnedProcess(
        Command::new("/usr/bin/python3")
            .args([
                "-I",
                "-B",
                "-c",
                script,
                BINARIES[2],
                path.to_str().unwrap(),
            ])
            .env_clear()
            .current_dir(dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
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
    let line = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("real hardened worker readiness");
    let fields: Vec<_> = line.split_whitespace().collect();
    assert_eq!(fields.len(), 2, "required live worker was not observed");
    let pid: u32 = fields[0].parse().unwrap();
    let start = fields[1];
    parent.0.kill().unwrap();
    parent.0.wait().unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) {
        let values: Vec<_> = stat
            .rsplit_once(')')
            .unwrap()
            .1
            .split_whitespace()
            .collect();
        if values[19] != start || values[0] == "Z" {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "worker survived its actual parent's death"
        );
        thread::sleep(Duration::from_millis(5));
    }
    let after = fs::metadata(&path).unwrap();
    assert_eq!(
        (
            before.len(),
            before.mode(),
            before.mtime(),
            before.mtime_nsec(),
            before.ctime(),
            before.ctime_nsec()
        ),
        (
            after.len(),
            after.mode(),
            after.mtime(),
            after.mtime_nsec(),
            after.ctime(),
            after.ctime_nsec()
        )
    );
    // Dead/zombie is termination evidence, not a claim the killed parent ran Drop/reaped.
}
