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
fn second_scan_closes_the_startup_gap() {
    let running = Snapshot {
        processes: vec![process(99, 1, "/games/target/game.exe", &[])],
    };
    let guard = Guard::with_scanner(
        "/games/target".into(),
        Box::new(FakeScanner {
            scans: vec![Ok(Snapshot { processes: vec![] }), Ok(running)],
        }),
    );
    assert_eq!(guard.summary().reason, Some(GuardReason::TargetRunning));
    assert!(
        guard
            .permit::<()>(CollectionLevel::Files, || panic!("must not open"))
            .is_err()
    );
}

#[test]
fn pid_reuse_does_not_inherit_identity_and_stale_or_finished_guards_refuse_jobs() {
    let guard = test_guard(None);
    {
        let mut shared = guard.state.lock().unwrap();
        shared.tracked.insert((42, 10));
        record(
            &mut shared,
            Ok(Snapshot {
                processes: vec![process(42, 1, "/usr/bin/sleep", &["sleep"])],
            }),
            Path::new("/games/target"),
            Duration::ZERO,
        );
        assert!(shared.tracked.is_empty());
        assert!(shared.summary.reason.is_none());
        shared.heartbeat = Instant::now() - Duration::from_millis(STALE_MS + 1);
    }
    assert_eq!(guard.reason(), Some(GuardReason::MonitorStale));
    assert!(
        guard
            .permit::<()>(CollectionLevel::Configuration, || panic!("stale"))
            .is_err()
    );
    let guard = test_guard(None);
    assert_eq!(guard.finish(false).state, GuardState::Completed);
    assert!(
        guard
            .permit::<()>(CollectionLevel::Files, || panic!("completed"))
            .is_err()
    );
}

#[test]
fn target_on_later_poll_aborts_and_denies_both_levels() {
    let guard = test_guard(Some(Duration::from_millis(100)));
    let start = Instant::now();
    while guard.reason().is_none() && start.elapsed() < Duration::from_secs(1) {
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(guard.summary().state, GuardState::Aborted);
    assert_eq!(guard.reason(), Some(GuardReason::TargetRunning));
    for level in [CollectionLevel::Configuration, CollectionLevel::Files] {
        assert!(guard.permit::<()>(level, || panic!("aborted")).is_err());
    }
}
