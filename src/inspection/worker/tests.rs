use super::*;

#[test]
fn supervisor_bounds_hangs_crashes_floods_and_cancels() {
    for (script, expected) in [
        ("import time; time.sleep(30)", FileIssue::WorkerTimeout),
        (
            "import os,signal; os.kill(os.getpid(), signal.SIGKILL)",
            FileIssue::WorkerFailed,
        ),
        (
            "import os; os.write(1,b'x'*131072)",
            FileIssue::WorkerOutputLimit,
        ),
    ] {
        let guard = crate::guard::test_guard(None);
        let start = Instant::now();
        let mut command = Command::new("python3");
        command.args(["-c", script]).stdin(Stdio::null());
        assert_eq!(
            supervise(&mut command, &guard, Duration::from_millis(300)).unwrap_err(),
            expected
        );
        assert!(start.elapsed() < Duration::from_secs(2));
    }
    let guard = crate::guard::test_guard(Some(Duration::from_millis(150)));
    let mut command = Command::new("python3");
    command.args(["-c", "import time; time.sleep(30)"]);
    let start = Instant::now();
    assert_eq!(
        supervise(&mut command, &guard, WALL_LIMIT).unwrap_err(),
        FileIssue::Cancelled
    );
    assert!(start.elapsed() < Duration::from_secs(1));
    assert!(
        guard
            .permit::<()>(crate::guard::CollectionLevel::Files, || panic!(
                "no later opens"
            ))
            .is_err()
    );
}

#[test]
fn worker_checks_regular_files_limits_and_hashes() {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(include_bytes!("../../../tests/fixtures/pe/pe64.bin"))
        .unwrap();
    let packet = collect(&mut file).unwrap();
    assert!(packet.sha256.is_some());
    assert_eq!(packet.evidence.unwrap().format, PeFormat::Pe32Plus);
    file.set_len(MAX_FILE_BYTES + 1).unwrap();
    assert!(matches!(collect(&mut file), Err(FileIssue::TooLarge)));
    let mut directory = File::open("/").unwrap();
    assert!(matches!(
        collect(&mut directory),
        Err(FileIssue::NotRegular)
    ));
}

#[test]
fn streaming_hash_includes_tail_and_rejects_length_changes() {
    let mut bytes = vec![0u8; 3 * 65_536 + 17];
    *bytes.last_mut().unwrap() = 91;
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(&bytes).unwrap();
    assert_eq!(
        hash_file(&mut file, bytes.len() as u64).unwrap(),
        Digest::finish(Sha256::new_with_prefix(&bytes))
    );
    assert_eq!(
        hash_file(&mut file, bytes.len() as u64 - 1),
        Err(FileIssue::Changed)
    );
    assert_eq!(
        hash_file(&mut file, bytes.len() as u64 + 1),
        Err(FileIssue::Changed)
    );
}

#[test]
fn untrusted_worker_packets_reject_unknown_protocol_strings_and_inconsistent_evidence() {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(include_bytes!("../../../tests/fixtures/pe/pe64.bin"))
        .unwrap();
    let packet = collect(&mut file).unwrap();
    let expected = packet.identity.as_ref().unwrap();
    let json = serde_json::to_value(&packet).unwrap();
    assert!(validate_packet(&serde_json::to_vec(&json).unwrap(), expected).is_ok());
    for (field, value) in [
        ("protocol", serde_json::json!("v2")),
        ("sha256", serde_json::json!("/home/private")),
        ("issue", serde_json::json!("worker_failed")),
        ("evidence", serde_json::Value::Null),
    ] {
        let mut bad = json.clone();
        bad[field] = value;
        assert!(matches!(
            validate_packet(&serde_json::to_vec(&bad).unwrap(), expected),
            Err(FileIssue::WorkerProtocol)
        ));
    }
    let mut bad = json.clone();
    bad["evidence"]["imported_libraries"] = serde_json::json!(["PRIVATE.dll"]);
    assert!(validate_packet(&serde_json::to_vec(&bad).unwrap(), expected).is_err());
    let mut bad = json.clone();
    bad["evidence"]["import_count"] = serde_json::json!(u32::MAX);
    assert!(validate_packet(&serde_json::to_vec(&bad).unwrap(), expected).is_err());
    let mut bad = json;
    bad["identity"]["inode"] = serde_json::json!(expected.inode + 1);
    assert!(matches!(
        validate_packet(&serde_json::to_vec(&bad).unwrap(), expected),
        Err(FileIssue::Changed)
    ));
}

#[test]
fn resource_limits_are_installed_in_an_isolated_child() {
    const MARKER: &str = "GSA_TEST_HARDENING_PARENT";
    if let Ok(parent) = std::env::var(MARKER) {
        let parent: u32 = parent.parse().unwrap();
        assert!(harden(parent, process_start(parent).unwrap() + 1).is_err());
        harden(parent, process_start(parent).unwrap()).unwrap();
        for (resource, limit) in [
            (Resource::Cpu, 2),
            (Resource::As, 512 * 1024 * 1024),
            (Resource::Core, 0),
            (Resource::Fsize, 0),
        ] {
            let actual = rustix::process::getrlimit(resource);
            assert_eq!((actual.current, actual.maximum), (Some(limit), Some(limit)));
        }
        // libtest runs this test on a thread; no_new_privs is a per-thread flag.
        let status = std::fs::read_to_string("/proc/thread-self/status").unwrap();
        assert!(status.lines().any(|line| line == "NoNewPrivs:\t1"));
        return;
    }
    let status = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "inspection::worker::tests::resource_limits_are_installed_in_an_isolated_child",
        ])
        .env(MARKER, std::process::id().to_string())
        .output()
        .unwrap();
    assert!(
        status.status.success(),
        "child failed: {:?}; stdout={}; stderr={}",
        status.status,
        String::from_utf8_lossy(&status.stdout),
        String::from_utf8_lossy(&status.stderr)
    );
}

#[test]
fn process_group_cleanup_terminates_descendants_after_leader_exit() {
    let guard = crate::guard::test_guard(None);
    let mut command = Command::new("python3");
    command.args([
        "-c",
        "import os,time\npid=os.fork()\nif pid==0: time.sleep(30)\nelse: print(pid,flush=True)",
    ]);
    let output = supervise(&mut command, &guard, WALL_LIMIT).unwrap();
    let child: u32 = std::str::from_utf8(&output)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let started = Instant::now();
    loop {
        match std::fs::read_to_string(format!("/proc/{child}/stat")) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
            Ok(stat)
                if stat
                    .rsplit_once(')')
                    .unwrap()
                    .1
                    .trim_start()
                    .starts_with('Z') =>
            {
                break;
            }
            _ => assert!(
                started.elapsed() < Duration::from_secs(1),
                "descendant survived"
            ),
        }
        thread::sleep(Duration::from_millis(5));
    }
}
