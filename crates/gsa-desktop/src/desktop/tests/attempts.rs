use super::*;

#[test]
fn announcements_follow_the_attempt_owner_and_include_recovery() {
    let capture = gsa_collect::collection::test_fixtures::capture();
    let installation = InstallationView::from_summary(&capture.game, &capture.integration).unwrap();
    let key = installation.key.clone();
    let mut session = WorkspaceSession::default();
    session.intent(SessionIntent::Refresh).unwrap();
    assert!(session.apply(JobEvent::Discovered {
        token: AttemptToken(1),
        result: Ok(DiscoveryView {
            installations: vec![installation],
            gaps: vec![],
            integrations: vec![],
            excluded_support_tools: 0,
            withheld_installations: 0,
        }),
    }));
    session.intent(SessionIntent::Activate(key));
    let request = session.intent(SessionIntent::Assess).unwrap();
    session.intent(SessionIntent::Library);
    assert_eq!(
        attempt_view::operation_announcement(&session, &request).as_deref(),
        Some("Starting assessment for Synthetic Observatory Ω."),
    );
    session.tick(Instant::now() + Duration::from_secs(2));
    session.fail_active(ServiceError::Failed);
    let failed = attempt_view::operation_announcement(&session, &request).unwrap();
    assert!(failed.starts_with("Synthetic Observatory Ω. Assessment failed. "));
    assert!(failed.contains("Retry"));
    assert!(!failed.contains("Elapsed"));
    let retry = session.intent(SessionIntent::Retry).unwrap();
    assert!(attempt_view::operation_announcement(&session, &request).is_none());
    assert!(attempt_view::operation_announcement(&session, &retry).is_some());
}

#[test]
fn interrupted_assessment_copy_keeps_the_failure_detail_and_recovery() {
    use crate::{guard::*, model::AnalysisStatus};
    use std::{sync::Arc, time::SystemTime};

    let detail = InsightDetail {
        stage: InsightStage::CommandLine,
        issue: InsightIssue::EmptyCommandLine,
        os_error: None,
        process_state: Some(InsightState::Running),
        process_flags: Some(0x40000c),
        process_threads: Some(2),
    };
    let schema =
        serde_json::from_str(include_str!("../../../../../schemas/automatic-v3.json")).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    // Older captures lack a diagnostic; other stop reasons must not inherit it.
    for (reason, diagnostic) in [
        (GuardReason::MissingInsight, Some(detail)),
        (GuardReason::MissingInsight, None),
        (GuardReason::MonitorStale, Some(detail)),
    ] {
        let mut capture = gsa_advice::test_fixtures::low_latency_example();
        capture.status = AnalysisStatus::Aborted;
        capture.guard.state = GuardState::Aborted;
        capture.guard.reason = Some(reason);
        capture.guard.insight = diagnostic;
        let json = serde_json::to_value(&capture).unwrap();
        validator.validate(&json).unwrap();
        let report = ReportView::project(capture, AttemptToken(17)).unwrap();
        assert!(!report.finalizable());
        let recovery = report.recovery.unwrap();
        let expected_detail = reason == GuardReason::MissingInsight && diagnostic.is_some();
        let setting = report
            .settings
            .iter()
            .find(|setting| {
                setting
                    .control
                    .as_ref()
                    .is_some_and(|control| control.name == "PROTON_VKD3D_LOWLATENCY")
            })
            .expect("retained low-latency setting");
        let text = setting.details(false).facts.join("\n\n");
        assert!(text.contains(recovery));
        assert_eq!(text.contains(&detail.text()), expected_detail);
        assert!(!text.contains("Request recognized"));
        let attempt = Arc::new(AttemptRecord {
            token: report.token,
            number: 17,
            owner_key: report.installation.key.clone(),
            installation: report.installation.clone(),
            started_wall: SystemTime::UNIX_EPOCH,
            started_monotonic: Instant::now(),
            stage: None,
            duration: Some(Duration::ZERO),
            elapsed: "Elapsed 00:00".into(),
            outcome: Some(AttemptOutcome::Returned(Arc::new(report))),
        });
        let mut session = InstallationSession::default();
        session.viewed_result = Some(ViewedResult::AttemptEvidence(attempt));
        let text = attempt_view::summary_text(Some(&session));
        assert!(text.starts_with("Evidence from interrupted attempt — Attempt 17"));
        assert!(text.contains(recovery));
        assert_eq!(text.contains(&detail.text()), expected_detail);
        assert!(text.contains("Advice from this attempt is withheld"));
        assert!(!text.contains("Check that the application can inspect"));
    }
}

#[test]
fn attempt_summary_text_covers_ready_new_evidence_failure_and_previous_result() {
    use std::{sync::Arc, time::SystemTime};

    // 1. None -> Ready to assess
    let ready = attempt_view::summary_text(None);
    assert!(ready.starts_with("Ready to assess\n"));
    assert!(ready.contains("Choose Assess to begin."));

    let finalized_report =
        Arc::new(ReportView::project(rich_steam_report(), AttemptToken(1)).unwrap());
    let attempt_1 = Arc::new(AttemptRecord {
        token: AttemptToken(1),
        number: 1,
        owner_key: finalized_report.installation.key.clone(),
        installation: finalized_report.installation.clone(),
        started_wall: SystemTime::UNIX_EPOCH,
        started_monotonic: Instant::now(),
        stage: None,
        duration: Some(Duration::from_secs(1)),
        elapsed: "Elapsed 00:01".into(),
        outcome: Some(AttemptOutcome::Returned(finalized_report)),
    });

    // 2. can_view_new()
    let mut session_new = InstallationSession::default();
    session_new.latest_attempt = Some((*attempt_1).clone());
    session_new.last_finalized = Some(attempt_1.clone());
    assert_eq!(
        attempt_view::summary_text(Some(&session_new)),
        "A new result is available. Choose View new result to read its evidence and limits."
    );

    // 3. can_view_evidence()
    let mut aborted = rich_steam_report();
    aborted.status = AnalysisStatus::Aborted;
    aborted.guard.state = GuardState::Aborted;
    aborted.guard.reason = Some(GuardReason::MonitorStale);
    let aborted_report = Arc::new(ReportView::project(aborted, AttemptToken(2)).unwrap());
    let attempt_2_ev = AttemptRecord {
        token: AttemptToken(2),
        number: 2,
        owner_key: aborted_report.installation.key.clone(),
        installation: aborted_report.installation.clone(),
        started_wall: SystemTime::UNIX_EPOCH,
        started_monotonic: Instant::now(),
        stage: None,
        duration: Some(Duration::from_secs(1)),
        elapsed: "Elapsed 00:01".into(),
        outcome: Some(AttemptOutcome::Returned(aborted_report)),
    };
    let mut session_ev = InstallationSession::default();
    session_ev.latest_attempt = Some(attempt_2_ev);
    assert_eq!(
        attempt_view::summary_text(Some(&session_ev)),
        "Choose View attempt evidence to read the safely retained evidence from this attempt. Advice from this attempt is withheld."
    );

    // 4. ServiceFailure without can_view_previous()
    let failed_attempt = AttemptRecord {
        token: AttemptToken(3),
        number: 3,
        owner_key: attempt_1.owner_key.clone(),
        installation: attempt_1.installation.clone(),
        started_wall: SystemTime::UNIX_EPOCH,
        started_monotonic: Instant::now(),
        stage: None,
        duration: Some(Duration::from_secs(1)),
        elapsed: "Elapsed 00:01".into(),
        outcome: Some(AttemptOutcome::ServiceFailure(ServiceError::Failed)),
    };
    let mut session_fail_no_prev = InstallationSession::default();
    session_fail_no_prev.latest_attempt = Some(failed_attempt.clone());
    assert_eq!(
        attempt_view::summary_text(Some(&session_fail_no_prev)),
        "No report available for this attempt"
    );

    // 5. ServiceFailure with can_view_previous()
    let mut session_fail_with_prev = InstallationSession::default();
    session_fail_with_prev.latest_attempt = Some(failed_attempt.clone());
    session_fail_with_prev.last_finalized = Some(attempt_1.clone());
    assert_eq!(
        attempt_view::summary_text(Some(&session_fail_with_prev)),
        "No report available for this attempt\nYour previous result is still available."
    );

    // 6. Previous result — Attempt N
    let mut session_prev = InstallationSession::default();
    session_prev.latest_attempt = Some(failed_attempt);
    session_prev.last_finalized = Some(attempt_1.clone());
    session_prev.viewed_result = Some(ViewedResult::Finalized(attempt_1));
    let prev_text = attempt_view::summary_text(Some(&session_prev));
    assert!(prev_text.starts_with("Previous result — Attempt 1\n"));
    assert!(prev_text.contains("not the result of the latest attempt"));
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn attempt_view_states_actions_and_recheck_badges() {
    on_gtk_thread(|| {
        let attempt_view = AttemptView::new();
        let emitted: Rc<RefCell<Vec<&'static str>>> = Rc::new(RefCell::new(Vec::new()));
        let log = emitted.clone();
        attempt_view.connect_intent(move |intent| {
            let name = match intent {
                SessionIntent::ViewAttempt => "ViewAttempt",
                SessionIntent::ViewPreviousResult => "ViewPreviousResult",
                SessionIntent::ViewAttemptEvidence => "ViewAttemptEvidence",
                SessionIntent::ViewNewResult => "ViewNewResult",
                _ => "Other",
            };
            log.borrow_mut().push(name);
        });
        let window = adw::Window::builder()
            .default_width(820)
            .default_height(600)
            .content(&attempt_view.root)
            .build();
        window.add_css_class("gsa-workspace");
        window.present();
        settle();

        // 1. Active discovery -> busy banner + spinner
        let mut session = WorkspaceSession::default();
        let JobRequest::Discover { token } = session.intent(SessionIntent::Refresh).unwrap() else {
            panic!("expected Discover");
        };
        attempt_view.render(&session, true);
        let banners: Vec<adw::Banner> = descendants(&attempt_view.root)
            .into_iter()
            .filter_map(|w| w.downcast::<adw::Banner>().ok())
            .collect();
        assert!(banners[0].is_revealed());
        assert!(
            banners[0]
                .title()
                .contains("Library discovery is in progress")
        );
        let spinner = descendants(&attempt_view.root)
            .into_iter()
            .find_map(|w| w.downcast::<gtk::Spinner>().ok())
            .unwrap();
        assert!(spinner.is_visible() && spinner.is_spinning());

        assert!(session.apply(JobEvent::Discovered {
            token,
            result: Ok(DiscoveryView::project(&multi_launcher_discovery())),
        }));

        // 2. Finalized Steam result -> recheck Confirmed / Different / Unverified
        session.intent(SessionIntent::Activate(
            "steam-native-2183900-0123456789ab".into(),
        ));
        let JobRequest::Assess { token, key, .. } = session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        let report_1 = ReportView::project(rich_steam_report(), token).unwrap();
        assert!(session.apply(JobEvent::Finished {
            token,
            key: key.clone(),
            result: Ok(Box::new(report_1)),
        }));
        let recheck_id = session
            .report(&key)
            .unwrap()
            .settings
            .iter()
            .find(|s| {
                s.control
                    .as_ref()
                    .is_some_and(|c| c.name == "PROTON_VKD3D_LOWLATENCY")
            })
            .unwrap()
            .detail
            .id
            .clone();

        // Trigger Recheck -> Confirmed (same state)
        let JobRequest::Assess { token: r_tok, .. } = session
            .intent(SessionIntent::Recheck {
                token,
                card: recheck_id.clone(),
            })
            .unwrap()
        else {
            panic!("expected Recheck");
        };
        // While active, switch selection to Lutris -> foreign assessment busy banner + ViewAttempt button
        session.intent(SessionIntent::Activate("lutris-native-0123456789ab".into()));
        attempt_view.render(&session, false);
        assert!(banners[0].is_revealed());
        assert!(
            banners[0]
                .title()
                .contains("Assessment in progress for Space Marine 2")
        );
        let view_attempt_btn = button_by_label(&attempt_view.root, "View attempt");
        view_attempt_btn.emit_clicked();
        assert_eq!(emitted.borrow().last().copied(), Some("ViewAttempt"));

        // Finish recheck -> Different (changed value)
        session.intent(SessionIntent::Activate(key.clone()));
        let mut changed_report = rich_steam_report();
        changed_report
            .launch
            .facts
            .environment
            .get_mut(&gsa_core::model::EnvironmentKey::Vkd3dLowLatency)
            .unwrap()
            .value = Some(SettingValue::Boolean(false));
        changed_report.assessment.advice =
            Some(gsa_advice::advice::assess(&changed_report, false).unwrap());
        let report_2 = ReportView::project(changed_report, r_tok).unwrap();
        assert!(session.apply(JobEvent::Finished {
            token: r_tok,
            key: key.clone(),
            result: Ok(Box::new(report_2)),
        }));
        attempt_view.render(&session, false);
        let recheck_label = descendants(&attempt_view.root)
            .into_iter()
            .find(|w| w.has_css_class("gsa-recheck"))
            .and_then(|w| w.downcast::<gtk::Label>().ok())
            .unwrap();
        assert!(recheck_label.is_visible());
        assert!(
            recheck_label.has_css_class("gsa-good") || recheck_label.has_css_class("gsa-medium")
        );

        // Unverified recheck (ServiceFailure) -> payload_notice + View previous result button
        let JobRequest::Assess {
            token: fail_tok, ..
        } = session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        let _ = session.apply(JobEvent::Finished {
            token: fail_tok,
            key: key.clone(),
            result: Err(ServiceError::Failed),
        });
        attempt_view.render(&session, false);
        assert!(banners[2].is_revealed());
        assert!(
            banners[2]
                .title()
                .contains("No report available for this attempt")
        );
        button_by_label(&attempt_view.root, "View previous result").emit_clicked();
        assert_eq!(emitted.borrow().last().copied(), Some("ViewPreviousResult"));

        // Inconsistent report -> diagnostic banner + View attempt evidence button
        let mut bad = rich_steam_report();
        bad.status = AnalysisStatus::Completed;
        bad.guard.state = GuardState::Aborted;
        bad.guard.reason = Some(GuardReason::MissingInsight);
        let bad_report = ReportView::project(bad, AttemptToken(99)).unwrap();
        assert!(!bad_report.consistent());
        let JobRequest::Assess { token: bad_tok, .. } =
            session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        let bad_report = ReportView::project(
            {
                let mut r = rich_steam_report();
                r.status = AnalysisStatus::Completed;
                r.guard.state = GuardState::Aborted;
                r.guard.reason = Some(GuardReason::MissingInsight);
                r
            },
            bad_tok,
        )
        .unwrap();
        assert!(session.apply(JobEvent::Finished {
            token: bad_tok,
            key: key.clone(),
            result: Ok(Box::new(bad_report)),
        }));
        attempt_view.render(&session, false);
        assert!(banners[1].is_revealed());
        assert!(banners[1].title().contains("inconsistent"));
        button_by_label(&attempt_view.root, "View attempt evidence").emit_clicked();
        assert_eq!(
            emitted.borrow().last().copied(),
            Some("ViewAttemptEvidence")
        );

        // View new result button when viewing an older attempt while newer finalized exists
        let JobRequest::Assess { token: tok_a, .. } =
            session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        let rep_a = ReportView::project(rich_steam_report(), tok_a).unwrap();
        assert!(session.apply(JobEvent::Finished {
            token: tok_a,
            key: key.clone(),
            result: Ok(Box::new(rep_a)),
        }));
        // Fail tok_b so can_view_previous becomes true, start tok_c, view previous while tok_c is in flight, then finish tok_c!
        let JobRequest::Assess { token: tok_b, .. } =
            session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        session.apply(JobEvent::Finished {
            token: tok_b,
            key: key.clone(),
            result: Err(ServiceError::Failed),
        });
        let JobRequest::Assess { token: tok_c, .. } =
            session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        session.intent(SessionIntent::ViewPreviousResult);
        let rep_c = ReportView::project(rich_steam_report(), tok_c).unwrap();
        session.apply(JobEvent::Finished {
            token: tok_c,
            key,
            result: Ok(Box::new(rep_c)),
        });
        attempt_view.render(&session, false);
        button_by_label(&attempt_view.root, "View new result").emit_clicked();
        assert_eq!(emitted.borrow().last().copied(), Some("ViewNewResult"));

        window.close();
        settle();

        // Verify quiet_on_clean_success mode collapses only clean Completed reports with no banners/switchers
        let mut quiet_view = AttemptView::new();
        quiet_view.set_quiet_on_clean_success(true);
        let q_win = adw::Window::builder()
            .default_width(820)
            .default_height(400)
            .content(&quiet_view.root)
            .build();
        q_win.add_css_class("gsa-workspace");
        q_win.present();
        settle();

        let mut q_session = WorkspaceSession::default();
        let JobRequest::Discover { token: q_disc } =
            q_session.intent(SessionIntent::Refresh).unwrap()
        else {
            panic!("expected Discover");
        };
        assert!(q_session.apply(JobEvent::Discovered {
            token: q_disc,
            result: Ok(DiscoveryView::project(&multi_launcher_discovery())),
        }));
        q_session.intent(SessionIntent::Activate(
            "steam-native-2183900-0123456789ab".into(),
        ));
        // Clean Completed -> collapsed
        let JobRequest::Assess {
            token: q_tok1,
            key: q_key,
            ..
        } = q_session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        let mut completed_cap = rich_steam_report();
        completed_cap.status = AnalysisStatus::Completed;
        completed_cap.guard.state = GuardState::Completed;
        completed_cap.guard.reason = None;
        let q_rep1 = ReportView::project(completed_cap.clone(), q_tok1).unwrap();
        assert!(q_session.apply(JobEvent::Finished {
            token: q_tok1,
            key: q_key.clone(),
            result: Ok(Box::new(q_rep1)),
        }));
        quiet_view.render(&q_session, false);
        assert!(!quiet_view.root.is_visible());

        // Partial + Completed guard -> stays visible
        let JobRequest::Assess { token: q_tok2, .. } =
            q_session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        let mut partial_cap = rich_steam_report();
        partial_cap.status = AnalysisStatus::Partial;
        let q_rep2 = ReportView::project(partial_cap, q_tok2).unwrap();
        assert!(q_session.apply(JobEvent::Finished {
            token: q_tok2,
            key: q_key.clone(),
            result: Ok(Box::new(q_rep2)),
        }));
        quiet_view.render(&q_session, false);
        assert!(quiet_view.root.is_visible());

        // Inconsistent Completed + Aborted guard -> stays visible
        let JobRequest::Assess { token: q_tok3, .. } =
            q_session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        let mut inc_cap = rich_steam_report();
        inc_cap.status = AnalysisStatus::Completed;
        inc_cap.guard.state = GuardState::Aborted;
        inc_cap.guard.reason = Some(GuardReason::MissingInsight);
        let q_rep3 = ReportView::project(inc_cap, q_tok3).unwrap();
        assert!(q_session.apply(JobEvent::Finished {
            token: q_tok3,
            key: q_key.clone(),
            result: Ok(Box::new(q_rep3)),
        }));
        quiet_view.render(&q_session, false);
        assert!(quiet_view.root.is_visible());

        // Aborted -> stays visible
        let JobRequest::Assess { token: q_tok4, .. } =
            q_session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        let mut aborted_cap = rich_steam_report();
        aborted_cap.status = AnalysisStatus::Aborted;
        aborted_cap.guard.state = GuardState::Aborted;
        aborted_cap.guard.reason = Some(GuardReason::MonitorStale);
        let q_rep4 = ReportView::project(aborted_cap, q_tok4).unwrap();
        assert!(q_session.apply(JobEvent::Finished {
            token: q_tok4,
            key: q_key.clone(),
            result: Ok(Box::new(q_rep4)),
        }));
        quiet_view.render(&q_session, false);
        assert!(quiet_view.root.is_visible());

        // Completed with recheck_result.is_some() -> stays visible
        let JobRequest::Assess { token: q_tok5, .. } =
            q_session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        let q_rep5 = ReportView::project(completed_cap.clone(), q_tok5).unwrap();
        assert!(q_session.apply(JobEvent::Finished {
            token: q_tok5,
            key: q_key.clone(),
            result: Ok(Box::new(q_rep5)),
        }));
        q_session.intent(SessionIntent::ViewNewResult);
        let prev_tok = q_session.report(&q_key).unwrap().token;
        let q_recheck_id = q_session
            .report(&q_key)
            .unwrap()
            .settings
            .iter()
            .find(|s| {
                s.control
                    .as_ref()
                    .is_some_and(|c| c.name == "PROTON_VKD3D_LOWLATENCY")
            })
            .unwrap()
            .detail
            .id
            .clone();
        let JobRequest::Assess { token: q_tok6, .. } = q_session
            .intent(SessionIntent::Recheck {
                token: prev_tok,
                card: q_recheck_id,
            })
            .unwrap()
        else {
            panic!("expected Recheck");
        };
        let q_rep6 = ReportView::project(completed_cap, q_tok6).unwrap();
        assert!(q_session.apply(JobEvent::Finished {
            token: q_tok6,
            key: q_key,
            result: Ok(Box::new(q_rep6)),
        }));
        quiet_view.render(&q_session, false);
        assert!(quiet_view.root.is_visible());

        q_win.close();
        settle();
    });
}
