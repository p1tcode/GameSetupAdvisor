use gamesetupadvisor::{collection::*, workspace::*};
#[path = "support/workspace.rs"]
mod fixtures;
use fixtures::*;
use std::time::{Duration, Instant};
fn loaded(keys: &[&str]) -> WorkspaceSession {
    let mut session = WorkspaceSession::default();
    let request = session.intent(SessionIntent::Refresh);
    assert_eq!(
        request,
        Some(JobRequest::Discover {
            token: AttemptToken(1)
        }),
        "startup must request discovery only"
    );
    assert!(session.apply(JobEvent::Discovered {
        token: AttemptToken(1),
        result: Ok(DiscoveryView::project(&discovery(keys)))
    }));
    session
}

#[test]
fn library_navigation_is_full_key_and_explicit() {
    for keys in [vec![], vec![A], vec![B, A]] {
        let mut session = loaded(&keys);
        assert_eq!(session.installations().len(), keys.len());
        assert!(
            session.selected().is_none(),
            "even one row must not activate"
        );
        assert!(session.library_visible());
        assert!(session.intent(SessionIntent::Assess).is_none());
        assert!(!session.can_assess());
        for key in &keys {
            assert!(
                session
                    .intent(SessionIntent::Focus((*key).into()))
                    .is_none()
            );
            assert!(session.selected().is_none());
        }
        for key in &keys {
            assert!(
                session
                    .intent(SessionIntent::Activate((*key).into()))
                    .is_none()
            );
            assert_eq!(session.selected().unwrap().key, *key);
            assert!(!session.library_visible());
            assert!(!session.busy(), "activation cannot collect");
            assert!(session.can_assess());
            let anchor = ViewAnchor {
                focused_key: Some((*key).into()),
                scroll_y: 216.5,
            };
            assert!(
                session
                    .intent(SessionIntent::RememberLibrary(anchor.clone()))
                    .is_none()
            );
            assert!(session.intent(SessionIntent::Library).is_none());
            assert!(session.library_visible());
            assert_eq!(session.library_anchor(), anchor);
        }
        if let Some(key) = keys.last() {
            let request = session.intent(SessionIntent::Assess);
            assert_eq!(
                request,
                Some(JobRequest::Assess {
                    token: AttemptToken(2),
                    key: (*key).into()
                })
            );
            assert!(session.busy());
            assert!(session.intent(SessionIntent::Assess).is_none());
            assert!(session.intent(SessionIntent::Refresh).is_none());
        }
    }
}

#[test]
fn library_projection_joins_instances_sorts_and_keeps_complete_safe_identity() {
    let mut report = discovery(&[B, A]);
    report.instances.push(Instance {
        id: "heroic-flatpak".into(),
        launcher: Launcher::Heroic,
        installation: InstallationKind::Flatpak,
        policy: IntegrationPolicy::Enabled,
        detected: true,
        format: "/PRIVATE/format".into(),
    });
    report.games.push(GameSummary {
        key: "heroic-flatpak-ffffffffffff".into(),
        title: "Synthetic Observatory Ω".into(),
        instance: "heroic-flatpak".into(),
        build: None,
    });
    let projected = DiscoveryView::project(&report);
    assert_eq!(
        projected
            .installations
            .iter()
            .map(|i| i.key.as_str())
            .collect::<Vec<_>>(),
        ["heroic-flatpak-ffffffffffff", A, B]
    );
    for row in &projected.installations {
        assert!(row.label().ends_with(&row.key));
        assert!(row.assess_description().ends_with(&row.key));
    }
    assert_eq!(projected.installations[0].launcher, "Heroic");
    assert_eq!(projected.installations[0].kind, "Flatpak");
    let long = "Observatory Ω ".repeat(10);
    report.games[0].title = long.clone();
    report.games[1].title = "/PRIVATE/account@example.invalid".into();
    let projected = DiscoveryView::project(&report);
    assert_eq!(
        projected
            .installations
            .iter()
            .find(|i| i.key == B)
            .unwrap()
            .title,
        long
    );
    assert_eq!(
        projected
            .installations
            .iter()
            .find(|i| i.key == A)
            .unwrap()
            .title,
        "Unnamed game"
    );
    for invalid in [
        "/PRIVATE/key",
        "steam-native-900000001-0123456789aΩ",
        "steam-native-900000001-0123456789ab-extra",
    ] {
        report.games[0].key = invalid.into();
        assert!(
            !DiscoveryView::project(&report)
                .installations
                .iter()
                .any(|i| i.key == invalid)
        );
    }
    report.games[0].key = B.into();
    report.games[0].instance = "heroic-flatpak".into();
    assert!(
        !DiscoveryView::project(&report)
            .installations
            .iter()
            .any(|i| i.key == B)
    );
}

#[test]
fn library_pending_empty_failure_and_invalid_selection_are_not_success() {
    let mut initial = WorkspaceSession::default();
    assert_eq!(initial.discovery_state(), DiscoveryState::Pending);
    assert_eq!(initial.heading(), "Discovering games…");
    assert!(initial.discovery().is_none());
    initial.intent(SessionIntent::Refresh);
    assert!(initial.apply(JobEvent::Discovered {
        token: AttemptToken(1),
        result: Err(ServiceError::Failed)
    }));
    assert_eq!(initial.discovery_state(), DiscoveryState::Failed);
    assert_eq!(initial.heading(), "Could not load the game library");
    assert!(initial.explanation().contains("Choose Refresh library"));
    for (keys, heading) in [
        (vec![], "No games discovered"),
        (vec![A], "1 installation"),
        (vec![B, A], "2 installations"),
    ] {
        let mut session = loaded(&keys);
        assert_eq!(session.heading(), heading);
        assert!(
            session
                .intent(SessionIntent::Activate("wrong-key".into()))
                .is_none()
        );
        assert!(session.selected().is_none());
        assert!(!session.can_assess());
    }
}

#[test]
fn refresh_preserves_prior_coverage_and_exact_key_report_until_rediscovery() {
    let mut session = loaded(&[A, B]);
    session.intent(SessionIntent::Activate(A.into()));
    session.intent(SessionIntent::Assess);
    assert!(session.apply(JobEvent::Finished {
        token: AttemptToken(2),
        key: A.into(),
        result: Ok(Box::new(
            ReportView::project(automatic_report(A), AttemptToken(2)).unwrap()
        ))
    }));
    assert!(
        session.report(A).is_some(),
        "completed report must survive library reconciliation"
    );
    let retained = session.report(A).unwrap();
    for error in [ServiceError::Failed, ServiceError::Unavailable] {
        let Some(JobRequest::Discover { token }) = session.intent(SessionIntent::Refresh) else {
            panic!("refresh request")
        };
        assert_eq!(session.discovery_state(), DiscoveryState::Refreshing);
        assert_eq!(session.discovery_generation(), Some(AttemptToken(1)));
        assert_eq!(session.installations().len(), 2);
        assert!(!session.can_assess());
        assert!(session.apply(JobEvent::Discovered {
            token,
            result: Err(error)
        }));
        assert_eq!(session.discovery_state(), DiscoveryState::RefreshFailed);
        assert_eq!(session.heading(), "Library refresh failed");
        assert_eq!(session.installations().len(), 2);
        assert!(session.can_assess());
    }
    let Some(JobRequest::Discover { token }) = session.intent(SessionIntent::Refresh) else {
        panic!("refresh")
    };
    assert!(session.apply(JobEvent::Discovered {
        token,
        result: Ok(DiscoveryView::project(&discovery(&[B])))
    }));
    assert_eq!(session.selected().unwrap().key, A);
    assert!(!session.available(A));
    assert!(session.intent(SessionIntent::Assess).is_none());
    assert!(std::sync::Arc::ptr_eq(
        &retained,
        &session.report(A).unwrap()
    ));
    session.intent(SessionIntent::Activate(B.into()));
    session.intent(SessionIntent::Activate(A.into()));
    assert_eq!(
        session.selected().unwrap().key,
        A,
        "vanished retained report remains navigable"
    );
    assert!(!session.can_assess());
    let Some(JobRequest::Discover { token }) = session.intent(SessionIntent::Refresh) else {
        panic!("refresh")
    };
    assert!(session.apply(JobEvent::Discovered {
        token,
        result: Ok(DiscoveryView::project(&discovery(&[A, B])))
    }));
    assert!(session.can_assess());
    assert_eq!(session.report(A).unwrap().token, AttemptToken(2));
    assert!(session.report(B).is_none());
}

#[test]
fn refresh_coverage_preserves_every_issue_policy_and_exclusion_even_without_games() {
    let issues = [
        CollectionIssue::Missing,
        CollectionIssue::Unreadable,
        CollectionIssue::UnsafePath,
        CollectionIssue::Changed,
        CollectionIssue::TooLarge,
        CollectionIssue::Limit,
        CollectionIssue::UnsupportedFormat,
        CollectionIssue::Cancelled,
        CollectionIssue::Ambiguous,
        CollectionIssue::UnknownVersion,
        CollectionIssue::UnsupportedChain,
        CollectionIssue::NotCollected,
        CollectionIssue::SelectionLimit,
        CollectionIssue::RuntimeUnknown,
        CollectionIssue::ComponentIdentityUnknown,
        CollectionIssue::LauncherChainsUnverified,
    ];
    for size in [0, 1, issues.len()] {
        let mut report = discovery(&[]);
        report.coverage = issues[..size]
            .iter()
            .enumerate()
            .map(|(n, issue)| Gap {
                area: Area::Discovery,
                source: if n % 2 == 0 {
                    "steam.libraries"
                } else {
                    "lutris.library_index_unavailable_config_fallback"
                }
                .into(),
                issue: *issue,
            })
            .collect();
        report.instances[0].policy = IntegrationPolicy::Disabled;
        report.instances[0].detected = false;
        report.support_tools = discovery(&[A, B]).games;
        let view = DiscoveryView::project(&report);
        assert_eq!(
            view.excluded_support_tools, 2,
            "support tools are accounted for, never selectable games"
        );
        assert!(view.installations.is_empty());
        assert_eq!(view.gaps.len(), size);
        for (gap, original) in view.gaps.iter().zip(&report.coverage) {
            assert_eq!(gap.source, original.source);
            assert_eq!(gap.issue, original.issue);
            assert_eq!(gap.area, original.area);
        }
        assert_eq!(view.integrations.len(), 1);
        assert_eq!(view.integrations[0].policy, IntegrationPolicy::Disabled);
        assert!(!view.integrations[0].detected);
        let mut session = WorkspaceSession::default();
        session.intent(SessionIntent::Refresh);
        session.apply(JobEvent::Discovered {
            token: AttemptToken(1),
            result: Ok(view),
        });
        session.intent(SessionIntent::Refresh);
        session.apply(JobEvent::Discovered {
            token: AttemptToken(2),
            result: Err(ServiceError::Failed),
        });
        assert_eq!(session.discovery().unwrap().gaps.len(), size);
        assert_eq!(session.discovery().unwrap().excluded_support_tools, 2);
        assert_eq!(session.discovery_generation(), Some(AttemptToken(1)));
    }
    let mut report = discovery(&[A]);
    report.games[0].key = "/PRIVATE/path".into();
    report.instances[0].id = "/PRIVATE/account".into();
    report.instances[0].format = "/PRIVATE/format".into();
    report.coverage.push(Gap {
        area: Area::Discovery,
        source: "/PRIVATE/source".repeat(40),
        issue: CollectionIssue::Unreadable,
    });
    let view = DiscoveryView::project(&report);
    assert_eq!(view.withheld_installations, 1);
    assert_eq!(view.gaps.len(), 1);
    assert!(view.gaps[0].source.contains("withheld"));
    assert!(!format!("{:?}{:?}", view.gaps, view.integrations).contains("PRIVATE"));
}

fn receive(service: &mut WorkspaceService) -> JobEvent {
    let started = Instant::now();
    loop {
        if let Some(event) = service.try_recv().unwrap() {
            return event;
        }
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "terminal deadline"
        );
        std::thread::yield_now();
    }
}

#[test]
fn refresh_service_injection_serializes_rejects_busy_and_revalidates_exact_keys() {
    let (backend, control) = FakeBackend::new();
    let created = WorkspaceService::with_backend(backend);
    assert!(
        created.is_ok(),
        "construction-time public DTO backend must be usable"
    );
    let mut service = created.ok().unwrap();
    assert_eq!(
        service.try_submit(JobRequest::Assess {
            token: AttemptToken(1),
            key: A.into()
        }),
        Err(ServiceError::Unavailable)
    );
    assert!(!control.has_call());
    service
        .try_submit(JobRequest::Discover {
            token: AttemptToken(2),
        })
        .unwrap();
    assert_eq!(control.next_call(), BackendCall::Discover);
    for token in 3..103 {
        assert_eq!(
            service.try_submit(JobRequest::Discover {
                token: AttemptToken(token)
            }),
            Err(ServiceError::Busy)
        );
        assert_eq!(
            service.try_submit(JobRequest::Assess {
                token: AttemptToken(token),
                key: A.into()
            }),
            Err(ServiceError::Busy)
        );
    }
    control.respond(BackendReply::Discovery(Ok(discovery(&[A, B]))));
    // Admission remains occupied even after backend completion until terminal drain.
    assert_eq!(
        service.try_submit(JobRequest::Discover {
            token: AttemptToken(103)
        }),
        Err(ServiceError::Busy)
    );
    assert!(matches!(
        receive(&mut service),
        JobEvent::Discovered { result: Ok(_), .. }
    ));
    assert!(!control.has_call());
    service
        .try_submit(JobRequest::Assess {
            token: AttemptToken(104),
            key: B.into(),
        })
        .unwrap();
    assert_eq!(control.next_call(), BackendCall::Assess(B.into()));
    control.respond(BackendReply::Assessment(Ok(Box::new(automatic_report(B)))));
    assert!(
        matches!(receive(&mut service), JobEvent::Finished { key, result: Ok(view), .. } if key == B && view.installation.key == B)
    );
    service
        .try_submit(JobRequest::Discover {
            token: AttemptToken(105),
        })
        .unwrap();
    assert_eq!(control.next_call(), BackendCall::Discover);
    control.respond(BackendReply::Discovery(Err(ServiceError::Failed)));
    assert!(matches!(
        receive(&mut service),
        JobEvent::Discovered {
            result: Err(ServiceError::Failed),
            ..
        }
    ));
    service
        .try_submit(JobRequest::Assess {
            token: AttemptToken(106),
            key: B.into(),
        })
        .unwrap();
    assert_eq!(control.next_call(), BackendCall::Assess(B.into()));
    // A backend cannot return an equal-title report belonging to another key.
    control.respond(BackendReply::Assessment(Ok(Box::new(automatic_report(A)))));
    assert!(matches!(
        receive(&mut service),
        JobEvent::Finished {
            result: Err(ServiceError::Failed),
            ..
        }
    ));
    service
        .try_submit(JobRequest::Discover {
            token: AttemptToken(107),
        })
        .unwrap();
    assert_eq!(control.next_call(), BackendCall::Discover);
    control.respond(BackendReply::Discovery(Ok(discovery(&[A]))));
    receive(&mut service);
    assert_eq!(
        service.try_submit(JobRequest::Assess {
            token: AttemptToken(108),
            key: B.into()
        }),
        Err(ServiceError::Unavailable)
    );
    assert!(
        !control.has_call(),
        "no queued duplicate or disappeared-key job"
    );
}

#[test]
fn controlled_clock_still_freezes_without_inventing_collection_stages() {
    let mut clock = ManualClock::default();
    let mut progress = AttemptProgress::new(AttemptToken(1), Some(A.into()), clock.now());
    clock.advance(Duration::from_secs(12));
    assert_eq!(progress.tick(clock.now()), Some("Elapsed 00:12".into()));
    assert_eq!(progress.stage_label(), "Starting assessment…");
    assert_eq!(progress.finish(clock.now()), "Elapsed 00:12");
    clock.advance(Duration::from_secs(5));
    assert!(progress.tick(clock.now()).is_none());
}

#[test]
fn refresh_disconnection_and_invalid_target_preserve_context_but_require_rediscovery() {
    use gamesetupadvisor::guard::{GuardReason, GuardState};
    for invalid_report in [false, true] {
        let mut session = loaded(&[A, B]);
        session.intent(SessionIntent::Activate(A.into()));
        session.intent(SessionIntent::Assess);
        if invalid_report {
            let mut report = automatic_report(A);
            report.guard.state = GuardState::Blocked;
            report.guard.reason = Some(GuardReason::InvalidTarget);
            report.status = gamesetupadvisor::model::AnalysisStatus::Blocked;
            session.apply(JobEvent::Finished {
                token: AttemptToken(2),
                key: A.into(),
                result: Ok(Box::new(
                    ReportView::project(report, AttemptToken(2)).unwrap(),
                )),
            });
        } else {
            assert!(session.fail_active(ServiceError::Unavailable));
        }
        assert!(!session.can_assess());
        assert!(session.intent(SessionIntent::Assess).is_none());
        assert_eq!(session.selected().unwrap().key, A);
        session.intent(SessionIntent::Refresh);
        assert!(session.fail_active(ServiceError::Failed));
        assert_eq!(session.discovery_state(), DiscoveryState::RefreshFailed);
        assert!(!session.can_assess());
        assert_eq!(session.installations().len(), 2);
        let Some(JobRequest::Discover { token }) = session.intent(SessionIntent::Refresh) else {
            panic!("refresh")
        };
        assert!(!session.apply(JobEvent::Discovered {
            token: AttemptToken(999),
            result: Ok(DiscoveryView::project(&discovery(&[])))
        }));
        assert!(session.busy());
        session.apply(JobEvent::Discovered {
            token,
            result: Ok(DiscoveryView::project(&discovery(&[A, B]))),
        });
        assert!(session.can_assess());
        assert!(!session.fail_active(ServiceError::Failed));
    }
}

#[test]
fn library_many_long_labels_and_all_integration_policies_remain_lossless() {
    let keys: Vec<_> = (0..96)
        .map(|n| format!("steam-native-999999999999-{n:012x}"))
        .collect();
    let mut report = discovery(&keys.iter().map(String::as_str).collect::<Vec<_>>());
    for row in &mut report.games {
        row.title = "Long synthetic observatory Ω ".repeat(5);
    }
    let view = DiscoveryView::project(&report);
    assert_eq!(view.installations.len(), 96);
    for (row, key) in view.installations.iter().zip(&keys) {
        assert_eq!(&row.key, key);
        assert_eq!(row.title, report.games[0].title);
        assert!(row.label().ends_with(key));
    }
    for (policy, label) in [
        (IntegrationPolicy::Auto, "Auto"),
        (IntegrationPolicy::Enabled, "Enabled"),
        (IntegrationPolicy::Disabled, "Disabled"),
    ] {
        for detected in [false, true] {
            report.instances[0].policy = policy;
            report.instances[0].detected = detected;
            let view = DiscoveryView::project(&report);
            let integration = &view.integrations[0];
            assert_eq!(integration.policy_label(), label);
            assert_eq!(integration.detected, detected);
            assert_eq!(
                integration.detection_label(),
                if policy == IntegrationPolicy::Disabled {
                    "Not checked (disabled)"
                } else if detected {
                    "Detected"
                } else {
                    "Not detected"
                }
            );
        }
    }
}

#[test]
fn production_backend_retains_handles_on_failure_and_drops_them_only_on_success() {
    // Only this test child gets synthetic HOME/XDG; no threaded environment mutation.
    if std::env::var_os("GSA_TEST_PRODUCTION_BACKEND").is_some() {
        let mut backend = ProductionBackend::default();
        let report = backend.discover(&mut |_| {}).unwrap();
        assert_eq!(report.games.len(), 1);
        let key = report.games[0].key.clone();
        assert!(key.starts_with("manual-"));
        assert_eq!(report.games[0].instance, "manual");
        let root = std::env::current_dir().unwrap();
        std::fs::remove_dir(root.join("game")).unwrap();
        let policy = root.join("config/gamesetupadvisor/integrations.json");
        std::fs::write(&policy, b"invalid synthetic policy").unwrap();
        assert!(matches!(
            backend.discover(&mut |_| {}),
            Err(ServiceError::Failed)
        ));
        let mut stages = Vec::new();
        assert!(matches!(
            backend.assess(&key, &mut |stage| stages.push(stage)),
            Err(ServiceError::Unavailable)
        ));
        assert_eq!(
            stages,
            [AnalysisStage::CheckingInstallation],
            "failed refresh retained handle; collector still revalidates root before content"
        );
        std::fs::remove_file(policy).unwrap();
        std::fs::remove_file(
            root.join("config/gamesetupadvisor/registrations/synthetic.default.json"),
        )
        .unwrap();
        assert!(backend.discover(&mut |_| {}).unwrap().games.is_empty());
        stages.clear();
        assert!(matches!(
            backend.assess(&key, &mut |stage| stages.push(stage)),
            Err(ServiceError::Unavailable)
        ));
        assert!(
            stages.is_empty(),
            "successful refresh removed the exact private handle"
        );
        return;
    }
    let sandbox = tempfile::TempDir::new().unwrap();
    let game = sandbox.path().join("game");
    std::fs::create_dir(&game).unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_gsadvisor"))
        .args(["register", "synthetic", "--path"])
        .arg(game)
        .args(["--env", "PROTON_USE_WINED3D=1"])
        .env_clear()
        .env("HOME", sandbox.path().join("home"))
        .env("XDG_CONFIG_HOME", sandbox.path().join("config"))
        .env("XDG_DATA_HOME", sandbox.path().join("data"))
        .env("PATH", "")
        .current_dir(sandbox.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "production_backend_retains_handles_on_failure_and_drops_them_only_on_success",
            "--nocapture",
        ])
        .env_clear()
        .env("GSA_TEST_PRODUCTION_BACKEND", "1")
        .env("HOME", sandbox.path().join("home"))
        .env("XDG_CONFIG_HOME", sandbox.path().join("config"))
        .env("XDG_DATA_HOME", sandbox.path().join("data"))
        .env("PATH", "")
        .current_dir(sandbox.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
}

#[test]
fn continuity_finalization_matrix_preserves_previous_report_identity() {
    use gamesetupadvisor::{
        guard::{GuardReason, GuardState},
        model::AnalysisStatus,
    };
    let mut mismatches = Vec::new();
    for status in [
        AnalysisStatus::Completed,
        AnalysisStatus::Partial,
        AnalysisStatus::Blocked,
        AnalysisStatus::Aborted,
        AnalysisStatus::Failed,
    ] {
        for guard in [
            GuardState::Ready,
            GuardState::Preflight,
            GuardState::Monitoring,
            GuardState::Inspecting,
            GuardState::Completed,
            GuardState::Blocked,
            GuardState::Aborted,
            GuardState::Failed,
        ] {
            for reason in [
                None,
                Some(GuardReason::TargetRunning),
                Some(GuardReason::MissingInsight),
                Some(GuardReason::HostVisibility),
                Some(GuardReason::MonitorStale),
                Some(GuardReason::InvalidTarget),
            ] {
                let mut session = loaded(&[A, B]);
                session.intent(SessionIntent::Activate(A.into()));
                session.intent(SessionIntent::Assess);
                session.apply(JobEvent::Finished {
                    token: AttemptToken(2),
                    key: A.into(),
                    result: Ok(Box::new(
                        ReportView::project(automatic_report(A), AttemptToken(2)).unwrap(),
                    )),
                });
                let prior = session.report(A).unwrap();
                let Some(JobRequest::Assess { token, key }) = session.intent(SessionIntent::Assess)
                else {
                    panic!("explicit retry")
                };
                let mut report = automatic_report(A);
                report.status = status;
                report.guard.state = guard;
                report.guard.reason = reason;
                session.intent(SessionIntent::Activate(B.into()));
                assert!(session.apply(JobEvent::Finished {
                    token,
                    key,
                    result: Ok(Box::new(ReportView::project(report, token).unwrap()))
                }));
                let finalizable =
                    matches!(status, AnalysisStatus::Partial | AnalysisStatus::Completed)
                        && guard == GuardState::Completed
                        && reason.is_none();
                if std::sync::Arc::ptr_eq(&prior, &session.report(A).unwrap()) == finalizable {
                    mismatches.push((status, guard, reason));
                }
                assert_eq!(session.selected().unwrap().key, B);
                assert!(
                    session.report(B).is_none(),
                    "equal title is not report ownership"
                );
            }
        }
    }
    assert!(
        mismatches.is_empty(),
        "nonfinalizable reports replaced the previous immutable payload: {mismatches:?}"
    );
}

#[test]
fn continuity_progress_rejects_repeated_and_regressive_delivery() {
    let mut progress = AttemptProgress::new(AttemptToken(12), Some(A.into()), Instant::now());
    let event = |stage| JobProgress {
        token: AttemptToken(12),
        key: Some(A.into()),
        stage,
    };
    assert!(progress.apply(event(AnalysisStage::CollectingEvidence)));
    assert!(!progress.apply(event(AnalysisStage::CollectingEvidence)));
    assert!(
        !progress.apply(event(AnalysisStage::CheckingGame)),
        "late progress must not move an attempt backwards"
    );
    assert_eq!(progress.stage_label(), "Collecting evidence…");
}
