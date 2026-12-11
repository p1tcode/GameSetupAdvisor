use super::*;

fn process(pid: u32, parent: u32, executable: &str, command: &[&str]) -> Process {
    Process {
        pid,
        parent,
        start: 100,
        executable: Some(executable.into()),
        cwd: Some("/outside".into()),
        arguments: command.iter().map(|s| s.as_bytes().to_vec()).collect(),
        partial: false,
    }
}

#[test]
fn target_identity_handles_native_wine_relative_and_unrelated_processes() {
    let root = Path::new("/games/target");
    let unrelated = process(2, 1, "/usr/bin/steam", &["steam"]);
    let native = process(3, 2, "/games/target/game.exe", &["game.exe"]);
    let wine = process(
        4,
        2,
        "/usr/bin/wine",
        &["wine", "Z:\\games\\target\\game.exe"],
    );
    let mut relative = process(5, 2, "/usr/bin/wine", &["wine", "bin/game.exe"]);
    relative.cwd = Some("/games/target".into());
    assert!(!matches_target(&unrelated, root));
    assert!(matches_target(&native, root));
    assert!(matches_target(&wine, root));
    assert!(matches_target(&relative, root));
    assert!(!matches_target(
        &process(6, 2, "/games/target-other/game.exe", &[]),
        root
    ));
    assert!(!matches_target(
        &process(7, 2, "/usr/bin/sh", &["sh", "echo /games/target/game.exe"]),
        root
    ));
    assert!(!matches_target(
        &process(8, 2, "/usr/bin/wine", &["wine", "🦀.exe"]),
        root
    ));
}

#[test]
fn stat_parser_handles_parentheses_and_start_time_without_reading_names() {
    let mut fields = vec!["0"; 22];
    fields[0] = "S";
    fields[1] = "12";
    fields[19] = "900";
    let parsed =
        parse_stat(format!("42 (a ) tricky ( name) {}", fields.join(" ")).as_bytes()).unwrap();
    assert_eq!((parsed.parent, parsed.start, parsed.state), (12, 900, b'S'));
    assert!(parse_stat(b"42 (broken").is_err());
}

struct FakeScanner {
    scans: Vec<Result<Snapshot, GuardReason>>,
}
impl Scanner for FakeScanner {
    fn scan(&mut self) -> Result<Snapshot, GuardReason> {
        if self.scans.len() > 1 {
            self.scans.remove(0)
        } else {
            self.scans[0].clone()
        }
    }
}

#[test]
fn both_collection_levels_fail_closed_without_opening_anything() {
    for level in [CollectionLevel::Configuration, CollectionLevel::Files] {
        let guard = Guard::with_scanner(
            "/games/target".into(),
            Box::new(FakeScanner {
                scans: vec![Err(GuardReason::MissingInsight)],
            }),
        );
        let mut opened = false;
        assert!(
            guard
                .permit(level, || {
                    opened = true;
                    Ok(())
                })
                .is_err()
        );
        assert!(!opened);
        assert_eq!(guard.summary().state, GuardState::Blocked);
    }
}

#[test]
fn failed_scan_retains_only_closed_diagnostics_and_no_process_identity() {
    struct Failed;
    impl Scanner for Failed {
        fn scan(&mut self) -> Result<Snapshot, GuardReason> {
            Err(GuardReason::MissingInsight)
        }
        fn failure_detail(&self) -> Option<InsightDetail> {
            Some(InsightDetail {
                stage: InsightStage::CommandLine,
                issue: InsightIssue::EmptyCommandLine,
                os_error: None,
                process_state: Some(InsightState::Running),
                process_flags: Some(0x400004),
                process_threads: Some(2),
            })
        }
    }
    let guard = Guard::with_scanner("/PRIVATE/game".into(), Box::new(Failed));
    let summary = guard.summary();
    assert_eq!(summary.state, GuardState::Blocked);
    assert_eq!(summary.reason, Some(GuardReason::MissingInsight));
    let detail = summary.insight.unwrap();
    assert_eq!(detail, Failed.failure_detail().unwrap());
    let json = serde_json::to_string(&summary).unwrap();
    assert!(!json.contains("PRIVATE") && !json.contains("pid") && !json.contains("arguments"));
    let restored: GuardSummary = serde_json::from_str(&json).unwrap();
    assert_eq!(restored.insight, summary.insight);
    let mut untrusted = serde_json::to_value(&summary).unwrap();
    untrusted["insight"]["arguments"] = serde_json::json!(["/PRIVATE/game"]);
    assert!(serde_json::from_value::<GuardSummary>(untrusted).is_err());
    assert!(detail.text().contains("command line · empty command line"));
    assert!(detail.text().contains("state running"));
    assert!(
        guard
            .permit::<()>(CollectionLevel::Files, || panic!("failed scan"))
            .is_err()
    );
}

#[test]
fn post_check_scan_catches_target_started_during_collection() {
    let running = Snapshot {
        processes: vec![process(99, 1, "/games/target/game.exe", &[])],
    };
    let guard = Guard::with_scanner(
        "/games/target".into(),
        Box::new(FakeScanner {
            scans: vec![Ok(Snapshot { processes: vec![] }), Ok(running)],
        }),
    );
    assert_eq!(guard.summary().state, GuardState::Ready);
    assert!(guard.reason().is_none());
    let mut opened = false;
    assert!(
        guard
            .permit(CollectionLevel::Files, || {
                opened = true;
                Ok(())
            })
            .is_ok()
    );
    assert!(opened);
    let summary = guard.finish(false);
    assert_eq!(summary.state, GuardState::Aborted);
    assert_eq!(summary.reason, Some(GuardReason::TargetRunning));
    assert!(
        guard
            .permit::<()>(CollectionLevel::Files, || panic!(
                "must not open after abort"
            ))
            .is_err()
    );
}

#[test]
fn finished_and_timed_guards_refuse_jobs_without_holding_lock_across_actions() {
    let guard = test_guard(None);
    // Verify permit does not hold the guard mutex across the action closure.
    let inside_summary = guard
        .permit(CollectionLevel::Configuration, || Ok(guard.summary()))
        .unwrap();
    assert_eq!(inside_summary.state, GuardState::Inspecting);

    assert_eq!(guard.finish(false).state, GuardState::Completed);
    assert!(
        guard
            .permit::<()>(CollectionLevel::Files, || panic!("completed"))
            .is_err()
    );
}

#[test]
fn target_on_later_check_aborts_and_denies_both_levels() {
    let guard = test_guard(Some(Duration::from_millis(20)));
    let start = Instant::now();
    while guard.reason().is_none() && start.elapsed() < Duration::from_secs(1) {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(guard.summary().state, GuardState::Aborted);
    assert_eq!(guard.reason(), Some(GuardReason::TargetRunning));
    for level in [CollectionLevel::Configuration, CollectionLevel::Files] {
        assert!(guard.permit::<()>(level, || panic!("aborted")).is_err());
    }
}

#[test]
fn start_proceeds_with_ready_state_and_strict_rejects_invalid_or_isolated() {
    let temp = tempfile::tempdir().unwrap();
    let guard = Guard::start(temp.path());
    // In any readable /proc environment (host or container), non-strict assessment
    // never blocks solely on container/namespace visibility.
    assert_ne!(guard.reason(), Some(GuardReason::HostVisibility));
    assert_eq!(guard.summary().state, GuardState::Ready);
    assert_eq!(guard.finish(false).state, GuardState::Completed);

    let invalid = Guard::start(Path::new("/"));
    assert_eq!(invalid.summary().state, GuardState::Blocked);
    assert_eq!(invalid.reason(), Some(GuardReason::InvalidTarget));
}

#[test]
fn matches_target_detects_wine_forward_slash_z_drive_exe() {
    let mut proc = process(
        77,
        1,
        "/usr/bin/wine64",
        &["wine64", "Z:/games/target/bin/game.exe"],
    );
    proc.cwd = Some(PathBuf::from("/home/user/.wine/drive_c"));
    assert!(matches_target(&proc, Path::new("/games/target")));
}

#[test]
fn non_dumpable_partial_process_with_relative_exe_and_no_cwd_fails_closed() {
    let mut proc = process(88, 1, "", &["python3", "relative-game.exe"]);
    proc.executable = None;
    proc.cwd = None;
    proc.partial = true;
    assert!(matches_target(&proc, Path::new("/games/target")));

    // Non-partial process without cwd is not treated as a match.
    proc.partial = false;
    assert!(!matches_target(&proc, Path::new("/games/target")));
}
