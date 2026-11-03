#![cfg(feature = "desktop")]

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
    sync::Mutex,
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
