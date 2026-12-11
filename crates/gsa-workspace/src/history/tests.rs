use super::*;
use crate::{
    collection::{AutomaticReport, graphics_config, pacing},
    model::AnalysisStatus,
    snapshots::{Capture, ComparisonKey},
    workspace::{AttemptOutcome, InstallationView},
};
use std::time::{Duration, Instant};

pub fn snapshot(report: AutomaticReport, finished_ms: u64) -> Snapshot {
    Snapshot::new(Capture {
        key: ComparisonKey {
            local_instance: Id::try_from("1".repeat(64)).unwrap(),
            game: GameId::try_from(report.game.key.clone()).unwrap(),
            profile: GameId::try_from(String::from("automatic")).unwrap(),
        },
        started_unix_ms: finished_ms - 1000,
        finished_unix_ms: finished_ms,
        report,
    })
    .unwrap()
}

pub fn pair() -> (Snapshot, Snapshot) {
    let mut before = gsa_advice::test_fixtures::graphics_config_example();
    before.configuration.graphics.clear();
    graphics_config::record(
        &mut before.configuration.graphics,
        "MESA_SHADER_CACHE_DISABLE",
        "true",
        "steam.launch_options",
        pacing::Selection::Configured,
    );
    before.assessment.advice = Some(gsa_advice::advice::assess(&before, false).unwrap());
    let mut after = before.clone();
    after.configuration.graphics[0].value = Some("false".into());
    after.assessment.advice = Some(gsa_advice::advice::assess(&after, false).unwrap());
    (
        snapshot(before, 1_795_000_000_000),
        snapshot(after, 1_795_086_400_000),
    )
}

fn returned(service: &mut Service) -> Event {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(event) = service.receive() {
            return event;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn worker_removes_only_the_requested_installation_capture() {
    let temp = tempfile::tempdir().unwrap();
    let store = Store::testing(temp.path().join("data"), temp.path().join("state"));
    let (first, second) = pair();
    let first = store
        .save_captured(first.capture.report, 1000, 2000)
        .unwrap();
    let second = store
        .save_captured(second.capture.report, 3000, 4000)
        .unwrap();
    let key = first.capture.report.game.key.clone();
    let mut service = Service::with_store(store).unwrap();
    service
        .submit(Request {
            token: 1,
            key: "other-installation".into(),
            operation: Operation::Remove(first.id.clone()),
        })
        .unwrap();
    assert!(returned(&mut service).result.is_err());
    service
        .submit(Request {
            token: 2,
            key: key.clone(),
            operation: Operation::Remove(first.id.clone()),
        })
        .unwrap();
    let Reply::Removed { id, warning } = returned(&mut service).result.unwrap() else {
        panic!()
    };
    assert_eq!(id, first.id);
    assert!(warning.is_none());
    service
        .submit(Request {
            token: 3,
            key,
            operation: Operation::List,
        })
        .unwrap();
    let Reply::Listed { entries, .. } = returned(&mut service).result.unwrap() else {
        panic!()
    };
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].id, second.id);
    service.finish();
}

#[test]
fn explicit_save_keeps_capture_times_bytes_and_duplicate_identity() {
    let temp = tempfile::tempdir().unwrap();
    let store = Store::testing(temp.path().join("data"), temp.path().join("state"));
    let mut service = Service::with_store(store).unwrap();
    let report = Arc::new(ReportView::project(crate::tests::capture(), AttemptToken(42)).unwrap());
    let original = serde_json::to_vec(&report._captured).unwrap();
    let attempt = AttemptRecord {
        token: report.token,
        number: 1,
        owner_key: report.installation.key.clone(),
        installation: report.installation.clone(),
        started_wall: UNIX_EPOCH + Duration::from_millis(1000),
        started_monotonic: Instant::now(),
        stage: None,
        duration: Some(Duration::from_millis(250)),
        elapsed: "00:00".into(),
        outcome: Some(AttemptOutcome::Returned(report.clone())),
    };
    let key = report.installation.key.clone();
    let save = save_operation(&attempt).unwrap();
    assert!(
        !temp.path().join("data").exists(),
        "Preparing a save never writes implicitly"
    );
    service
        .submit(Request {
            token: 1,
            key: key.clone(),
            operation: save.clone(),
        })
        .unwrap();
    assert!(
        service
            .submit(Request {
                token: 2,
                key: key.clone(),
                operation: Operation::List
            })
            .is_err()
    );
    let first = returned(&mut service);
    assert_eq!(first.token, 1);
    let Reply::Saved { id, finished_ms } = first.result.unwrap() else {
        panic!()
    };
    assert_eq!(finished_ms, 1250);
    service
        .submit(Request {
            token: 3,
            key: key.clone(),
            operation: save,
        })
        .unwrap();
    let Reply::Saved { id: again, .. } = returned(&mut service).result.unwrap() else {
        panic!()
    };
    assert_eq!(again, id);
    service
        .submit(Request {
            token: 4,
            key: key.clone(),
            operation: Operation::Load(id),
        })
        .unwrap();
    let Reply::Loaded(loaded) = returned(&mut service).result.unwrap() else {
        panic!()
    };
    assert_eq!((loaded.started_ms, loaded.finished_ms), (1000, 1250));
    assert_eq!(
        serde_json::to_vec(&loaded.report._captured).unwrap(),
        original
    );
    service
        .submit(Request {
            token: 5,
            key,
            operation: Operation::List,
        })
        .unwrap();
    let Reply::Listed { entries, .. } = returned(&mut service).result.unwrap() else {
        panic!()
    };
    assert_eq!(entries.len(), 1);
    service.finish();
}

#[test]
fn compare_preserves_exact_values_and_separates_knowledge_and_coverage() {
    let (before, after) = pair();
    let view = ComparisonView::project(&before, &after).unwrap();
    let variable = view
        .rows
        .iter()
        .find(|r| r.title == "MESA_SHADER_CACHE_DISABLE")
        .unwrap();
    assert_eq!(variable.area, DifferenceArea::Settings);
    assert!(variable.before.starts_with("true\n"));
    assert!(variable.after.starts_with("false\n"));
    assert!(view.rows.iter().any(|r| r.area == DifferenceArea::Guidance));
    assert!(
        !view.rows.iter().any(|r| r.title == "Configuration sources"),
        "A value-only edit must not also claim its sources changed"
    );
    let mut changed_knowledge = before.capture.report.clone();
    changed_knowledge.knowledge.version = "999.0".into();
    let changed_knowledge = snapshot(changed_knowledge, after.capture.finished_unix_ms);
    let only_knowledge = ComparisonView::project(&before, &changed_knowledge).unwrap();
    assert!(
        only_knowledge
            .rows
            .iter()
            .all(|r| r.area == DifferenceArea::Guidance)
    );
    let same = snapshot(
        before.capture.report.clone(),
        after.capture.finished_unix_ms,
    );
    assert!(
        ComparisonView::project(&before, &same)
            .unwrap()
            .rows
            .is_empty()
    );
    let mut stopped = before.capture.report.clone();
    stopped.status = AnalysisStatus::Aborted;
    stopped.guard.state = gsa_collect::guard::GuardState::Aborted;
    stopped.guard.reason = Some(gsa_collect::guard::GuardReason::MissingInsight);
    stopped.configuration.graphics.clear();
    let stopped = snapshot(stopped, after.capture.finished_unix_ms);
    let interrupted = ComparisonView::project(&before, &stopped).unwrap();
    assert!(!interrupted.complete);
    assert!(
        interrupted
            .rows
            .iter()
            .any(|r| r.area == DifferenceArea::Coverage)
    );
    assert!(
        !interrupted
            .rows
            .iter()
            .any(|r| r.area == DifferenceArea::Settings && r.title == "MESA_SHADER_CACHE_DISABLE")
    );
    // A completed guard is not complete setting coverage. A new collector or an
    // absent declaration must not turn "not recorded" into proof of an edit.
    let mut missing = before.capture.report.clone();
    missing.configuration.graphics.clear();
    missing.assessment.advice = Some(gsa_advice::advice::assess(&missing, false).unwrap());
    let missing = snapshot(missing, after.capture.finished_unix_ms);
    let compared = ComparisonView::project(&before, &missing).unwrap();
    assert!(compared.complete);
    assert!(
        compared
            .rows
            .iter()
            .any(|r| r.area == DifferenceArea::Coverage && r.title == "MESA_SHADER_CACHE_DISABLE")
    );
    assert!(
        !compared
            .rows
            .iter()
            .any(|r| r.area == DifferenceArea::Settings)
    );
}

#[test]
fn compare_redacts_unsupported_values_and_retains_source_and_system_changes() {
    let (before, mut after) = pair();
    after.capture.report.configuration.graphics[0].value =
        Some("/home/private-user/private-settings".into());
    let after = snapshot(after.capture.report, after.capture.finished_unix_ms);
    let view = ComparisonView::project(&before, &after).unwrap();
    let text = view
        .rows
        .iter()
        .map(|row| {
            format!(
                "{}{}{}{}",
                row.title,
                row.before,
                row.after,
                row.detail.facts.join("\n")
            )
        })
        .collect::<String>();
    assert!(!text.contains("private-user") && !text.contains("private-settings"));
    assert!(!view.rows.is_empty());
    let mut changed = before.capture.report.clone();
    changed.configuration.graphics[0].selection = pacing::Selection::Bypassed;
    let changed = snapshot(changed, before.capture.finished_unix_ms + 1000);
    assert!(
        ComparisonView::project(&before, &changed)
            .unwrap()
            .rows
            .iter()
            .any(|r| r.title == "Configuration sources")
    );
    let mut changed = before.capture.report.clone();
    changed
        .system
        .vulkan_manifest_api_versions
        .push("1.4.0".into());
    let changed = snapshot(changed, before.capture.finished_unix_ms + 1000);
    assert!(
        ComparisonView::project(&before, &changed)
            .unwrap()
            .rows
            .iter()
            .any(|r| r.area == DifferenceArea::System)
    );
}

#[test]
fn foreign_or_changed_snapshots_never_replace_or_compare_another_installation() {
    let temp = tempfile::tempdir().unwrap();
    let store = Store::testing(temp.path().join("data"), temp.path().join("state"));
    let (before, after) = pair();
    let a = store
        .save_captured(before.capture.report.clone(), 1000, 2000)
        .unwrap();
    let b = store
        .save_captured(after.capture.report.clone(), 3000, 4000)
        .unwrap();
    let key = a.capture.report.game.key.clone();
    let request = Request {
        token: 1,
        key: key.clone(),
        operation: Operation::Compare(b.id.clone(), a.id.clone()),
    };
    let Reply::Compared(view) = perform(&store, &request).unwrap() else {
        panic!()
    };
    assert_eq!(view.before_id, a.id);
    assert_eq!(view.after_id, b.id);
    assert!(
        perform(
            &store,
            &Request {
                token: 2,
                key: "steam-native-900000002-other".into(),
                operation: Operation::Load(a.id.clone())
            }
        )
        .is_err()
    );
    assert!(
        perform(
            &store,
            &Request {
                token: 3,
                key: key.clone(),
                operation: Operation::Compare(a.id.clone(), a.id.clone())
            }
        )
        .is_err()
    );
    let path = temp
        .path()
        .join("data/gamesetupadvisor/snapshots")
        .join(format!("{}.json", a.id));
    std::fs::write(&path, b"PRIVATE corrupt snapshot").unwrap();
    assert!(
        perform(
            &store,
            &Request {
                token: 4,
                key,
                operation: Operation::Load(a.id)
            }
        )
        .is_err()
    );
    assert_eq!(std::fs::read(path).unwrap(), b"PRIVATE corrupt snapshot");
}

#[test]
fn unfinished_or_wrong_attempt_cannot_be_saved_but_interrupted_evidence_can() {
    let mut capture = crate::tests::capture();
    capture.status = AnalysisStatus::Aborted;
    capture.guard.state = gsa_collect::guard::GuardState::Aborted;
    let report = Arc::new(ReportView::project(capture, AttemptToken(11)).unwrap());
    let mut attempt = AttemptRecord {
        token: AttemptToken(11),
        number: 1,
        owner_key: report.installation.key.clone(),
        installation: InstallationView::from_summary(
            &report._captured.game,
            &report._captured.integration,
        )
        .unwrap(),
        started_wall: UNIX_EPOCH,
        started_monotonic: Instant::now(),
        stage: None,
        duration: None,
        elapsed: String::new(),
        outcome: Some(AttemptOutcome::Returned(report)),
    };
    assert!(save_operation(&attempt).is_err());
    attempt.duration = Some(Duration::ZERO);
    assert!(save_operation(&attempt).is_ok());
    attempt.token = AttemptToken(12);
    assert!(save_operation(&attempt).is_err());
}

#[test]
fn library_badges_follow_capture_time_scope_and_removal() {
    let dir = tempfile::tempdir().unwrap();
    let open = || Store::testing(dir.path().join("data"), dir.path().join("state"));
    let store = open();
    assert!(library_results(&store).unwrap().is_empty());
    let report = gsa_advice::test_fixtures::steam_wrapper_report("mangohud");
    let key = report.game.key.clone();
    let first = store.save_captured(report.clone(), 1000, 2000).unwrap();
    let count = ReportView::project(report.clone(), AttemptToken(1))
        .unwrap()
        .suggested_changes()
        .count();
    assert_eq!(count, 1);
    let view = Arc::new(ReportView::project(report.clone(), AttemptToken(7)).unwrap());
    let mut session = AttemptRecord {
        token: view.token,
        number: 1,
        owner_key: key.clone(),
        installation: view.installation.clone(),
        started_wall: UNIX_EPOCH + Duration::from_secs(10),
        started_monotonic: Instant::now(),
        stage: None,
        duration: None,
        elapsed: "00:00".into(),
        outcome: None,
    };
    let historical = Some(LibraryResult {
        saved: true,
        captured_ms: u64::MAX,
        advice: LibraryAdvice::Changes(9),
    });
    assert_eq!(
        LibraryResult::for_installation(Some(&session), historical)
            .unwrap()
            .advice,
        LibraryAdvice::Assessing
    );
    session.duration = Some(Duration::from_secs(1));
    session.outcome = Some(AttemptOutcome::Returned(view));
    assert_eq!(
        LibraryResult::for_installation(Some(&session), historical),
        Some(LibraryResult {
            saved: false,
            captured_ms: 11000,
            advice: LibraryAdvice::Changes(1)
        })
    );
    assert_eq!(
        library_results(&open()).unwrap()[&key],
        LibraryResult {
            advice: LibraryAdvice::Changes(1),
            captured_ms: 2000,
            saved: true
        }
    );
    let mut interrupted = report;
    interrupted.status = AnalysisStatus::Aborted;
    interrupted.guard.state = gsa_collect::guard::GuardState::Aborted;
    let stopped = store.save_captured(interrupted, 3000, 4000).unwrap();
    let key_id = &stopped.capture.key.game;
    let latest = library_results(&open()).unwrap()[&key];
    assert_eq!(latest.advice, LibraryAdvice::Interrupted);
    assert!(!latest.has_changes());
    store.remove(&stopped.id, key_id).unwrap();
    assert!(library_results(&open()).unwrap()[&key].has_changes());
    store.remove(&first.id, key_id).unwrap();
    assert!(library_results(&open()).unwrap().is_empty());
}

#[test]
fn subscribe_acknowledge_and_meta_cache_avoid_redundant_reads() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::testing(dir.path().join("data"), dir.path().join("state"));
    let report = gsa_advice::test_fixtures::steam_wrapper_report("mangohud %command%");
    let saved = store.save_captured(report, 1000, 2000).unwrap();
    let key = saved.capture.key.game.to_string();

    let first = library_results(&store).unwrap();
    assert_eq!(first[&key].captured_ms, 2000);
    // Second call uses META_CACHE without failing identity validation.
    let second = library_results(&store).unwrap();
    assert_eq!(first, second);

    let mut svc = Service::with_store(store).unwrap();
    let rx = svc.subscribe();
    svc.submit(Request {
        token: 99,
        key: key.clone(),
        operation: Operation::Remove(saved.id),
    })
    .unwrap();
    let ev = rx.recv_blocking().unwrap();
    assert_eq!(ev.token, 99);
    svc.acknowledge_event();
    assert!(!svc.busy());
    svc.finish();
}
