use super::*;
use crate::{
    collection::{
        DiscoveryEnvelope, DiscoveryReport, GameSummary, InstallationKind, Instance,
        IntegrationPolicy, Launcher,
    },
    guard::{GuardReason, GuardState, InsightDetail, InsightIssue, InsightStage},
    model::{AnalysisStatus, SchemaVersion, Tool},
};

const STEAM_KEY: &str = "steam-native-2183900-0123456789ab";
const LUTRIS_KEY: &str = "lutris-native-0123456789ab";

fn sample_discovery() -> DiscoveryReport {
    DiscoveryReport {
        schema_version: SchemaVersion::V1,
        envelope: DiscoveryEnvelope::Discovery,
        tool: Tool::Gamesetupadvisor,
        tool_version: "synthetic".into(),
        games: vec![
            GameSummary {
                key: STEAM_KEY.into(),
                title: "Space Marine 2".into(),
                instance: "steam-native".into(),
                build: Some("18004210".into()),
            },
            GameSummary {
                key: LUTRIS_KEY.into(),
                title: "Lutris Sample".into(),
                instance: "lutris-native".into(),
                build: None,
            },
        ],
        support_tools: Vec::new(),
        instances: vec![
            Instance {
                id: "steam-native".into(),
                launcher: Launcher::Steam,
                installation: InstallationKind::Native,
                policy: IntegrationPolicy::Enabled,
                detected: true,
                format: "steam-vdf".into(),
            },
            Instance {
                id: "lutris-native".into(),
                launcher: Launcher::Lutris,
                installation: InstallationKind::Native,
                policy: IntegrationPolicy::Enabled,
                detected: true,
                format: "lutris-json".into(),
            },
        ],
        coverage: Vec::new(),
    }
}

fn loaded_session() -> WorkspaceSession {
    let mut session = WorkspaceSession::default();
    let JobRequest::Discover { token } = session.intent(SessionIntent::Refresh).unwrap() else {
        panic!("expected Discover");
    };
    assert!(session.apply(JobEvent::Discovered {
        token,
        result: Ok(DiscoveryView::project(&sample_discovery())),
    }));
    session.intent(SessionIntent::Activate(STEAM_KEY.into()));
    session
}

fn run_report_attempt(
    session: &mut WorkspaceSession,
    mut report: gsa_collect::collection::AutomaticReport,
    status: AnalysisStatus,
    guard_state: GuardState,
    guard_reason: Option<GuardReason>,
) {
    let JobRequest::Assess { token, key, .. } = session.intent(SessionIntent::Assess).unwrap()
    else {
        panic!("expected Assess");
    };
    report.status = status;
    report.guard.state = guard_state;
    report.guard.reason = guard_reason;
    let view = ReportView::project(report, token).unwrap();
    assert!(session.apply(JobEvent::Finished {
        token,
        key,
        result: Ok(Box::new(view)),
    }));
}

fn steam_report_with_low_latency(
    val: &str,
    with_steam_obs: bool,
) -> gsa_collect::collection::AutomaticReport {
    let mut r = crate::desktop::tests::rich_steam_report();
    r.evidence
        .observations
        .retain(|o| o.source != "steam.launch_options");
    if with_steam_obs {
        r.evidence
            .observations
            .push(gsa_collect::collection::Observation {
                source: "steam.launch_options".into(),
                method: gsa_collect::collection::Method::Configuration,
                kind: gsa_core::model::FactKind::Configured,
                sha256: Some("c".repeat(64)),
            });
    }
    r.configuration.proton.clear();
    gsa_collect::collection::proton_config::record(
        &mut r.configuration.proton,
        "PROTON_VKD3D_LOWLATENCY",
        val,
        "steam.launch_options",
        gsa_collect::collection::pacing::Selection::Configured,
    );
    r
}

#[test]
fn collection_details_covers_ready_completed_interrupted_and_previous_states() {
    let mut session = loaded_session();

    // 1. Ready (no attempt yet) — no duplicate lines in formatted_text()
    let ready = collection_details(&session);
    assert_eq!(ready.status, "Ready to assess");
    assert!(ready.attempt_metadata.is_none());
    assert!(ready.guard.is_none());
    assert!(ready.installation_label.is_some());
    let ready_text = ready.formatted_text();
    assert_eq!(ready_text.matches("Ready to assess").count(), 1);
    assert_eq!(
        ready_text
            .matches("Read the available setup evidence")
            .count(),
        1
    );

    // 2. Finalized Completed attempt
    let report = steam_report_with_low_latency("1", true);
    run_report_attempt(
        &mut session,
        report,
        AnalysisStatus::Completed,
        GuardState::Completed,
        None,
    );
    let completed = collection_details(&session);
    assert!(completed.attempt_metadata.is_some());
    assert_eq!(completed.status, "Assessment finished");
    assert_eq!(
        completed.guard.as_deref(),
        Some("Guard: Monitoring completed")
    );
    assert_eq!(completed.consistent, Some(true));
    assert!(completed.summary_text.contains("Collected setup"));
    assert!(
        completed
            .formatted_text()
            .contains("Results are not saved automatically")
    );

    // 2b. Finalized Completed attempt with Recheck includes Recheck line before save notice
    let prev_token = session.report(STEAM_KEY).unwrap().token;
    let recheck_id = session
        .report(STEAM_KEY)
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
    let JobRequest::Assess { token: r_tok, .. } = session
        .intent(SessionIntent::Recheck {
            token: prev_token,
            card: recheck_id,
        })
        .unwrap()
    else {
        panic!("expected Recheck");
    };
    let mut rechecked_report = steam_report_with_low_latency("0", true);
    rechecked_report.status = AnalysisStatus::Completed;
    rechecked_report.guard.state = GuardState::Completed;
    rechecked_report.guard.reason = None;
    let r_view = ReportView::project(rechecked_report, r_tok).unwrap();
    assert!(session.apply(JobEvent::Finished {
        token: r_tok,
        key: STEAM_KEY.into(),
        result: Ok(Box::new(r_view)),
    }));
    let rechecked = collection_details(&session);
    assert_eq!(
        rechecked.recheck.as_ref().map(|(s, _)| *s),
        Some(RecheckStatus::Confirmed)
    );
    let rechecked_text = rechecked.formatted_text();
    let recheck_pos = rechecked_text.find("Recheck: ").unwrap();
    let footer_pos = rechecked_text
        .find("Results are not saved automatically")
        .unwrap();
    assert!(recheck_pos < footer_pos);

    // 3. Interrupted Aborted attempt with InsightDetail -> recovery & insight_detail surfaced without duplication
    let mut aborted = crate::desktop::tests::rich_steam_report();
    aborted.guard.insight = Some(InsightDetail {
        stage: InsightStage::CommandLine,
        issue: InsightIssue::PermissionDenied,
        os_error: Some(13),
        process_state: None,
        process_flags: None,
        process_threads: None,
    });
    run_report_attempt(
        &mut session,
        aborted,
        AnalysisStatus::Aborted,
        GuardState::Aborted,
        Some(GuardReason::MissingInsight),
    );
    let interrupted = collection_details(&session);
    let rec = interrupted.recovery.as_deref().unwrap();
    assert!(interrupted.insight_detail.is_some());
    assert_eq!(interrupted.formatted_text().matches(rec).count(), 1);

    // 4. Inconsistent attempt (Completed + GuardState::Aborted)
    run_report_attempt(
        &mut session,
        crate::desktop::tests::rich_steam_report(),
        AnalysisStatus::Completed,
        GuardState::Aborted,
        Some(GuardReason::MissingInsight),
    );
    let inconsistent = collection_details(&session);
    assert_eq!(inconsistent.consistent, Some(false));

    // 5. ServiceFailure after finalized Completed -> viewed_result remains Previous result
    run_report_attempt(
        &mut session,
        crate::desktop::tests::rich_steam_report(),
        AnalysisStatus::Completed,
        GuardState::Completed,
        None,
    );
    let JobRequest::Assess { token, key, .. } = session.intent(SessionIntent::Assess).unwrap()
    else {
        panic!("expected Assess");
    };
    assert!(session.apply(JobEvent::Finished {
        token,
        key,
        result: Err(ServiceError::Failed),
    }));
    session.intent(SessionIntent::ViewPreviousResult);
    let previous = collection_details(&session);
    assert!(previous.summary_text.contains("Previous result — Attempt"));
}

#[test]
#[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
fn quiet_on_clean_success_collapses_only_clean_completed_and_preserves_all_non_clean_states() {
    crate::desktop::tests::on_gtk_thread(|| {
        let mut attempt_view = AttemptView::new();
        let window = adw::Window::builder()
            .default_width(820)
            .default_height(600)
            .content(&attempt_view.root)
            .build();
        window.add_css_class("gsa-workspace");
        window.present();
        crate::desktop::tests::settle();

        let mut session = loaded_session();

        // 1. Default AttemptView::new() (quiet == false) keeps Completed visible
        run_report_attempt(
            &mut session,
            crate::desktop::tests::rich_steam_report(),
            AnalysisStatus::Completed,
            GuardState::Completed,
            None,
        );
        attempt_view.render(&session, false);
        assert!(attempt_view.root.is_visible());

        // 2. quiet == true collapses clean finalized Completed (library == false)
        attempt_view.set_quiet_on_clean_success(true);
        attempt_view.render(&session, false);
        assert!(!attempt_view.root.is_visible());
        let details = attempt_view.collection_details(&session);
        assert_eq!(details.status, "Assessment finished");

        // 3. Pending (in-progress Assess) keeps visible
        let JobRequest::Assess {
            token: pending_tok,
            key: pending_key,
            ..
        } = session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        attempt_view.render(&session, false);
        assert!(attempt_view.root.is_visible());

        // 4. library == true keeps visible while active
        attempt_view.render(&session, true);
        assert!(attempt_view.root.is_visible());

        // 5. Foreign assessment running while selected game has Completed attempt (busy non-empty)
        let mut foreign_report = crate::desktop::tests::rich_steam_report();
        foreign_report.status = AnalysisStatus::Completed;
        foreign_report.guard.state = GuardState::Completed;
        foreign_report.guard.reason = None;
        let foreign_view = ReportView::project(foreign_report, pending_tok).unwrap();
        assert!(session.apply(JobEvent::Finished {
            token: pending_tok,
            key: pending_key.clone(),
            result: Ok(Box::new(foreign_view)),
        }));
        session.intent(SessionIntent::Activate(LUTRIS_KEY.into()));
        let JobRequest::Assess {
            token: lutris_tok,
            key: lutris_key,
            ..
        } = session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess on Lutris");
        };
        session.intent(SessionIntent::Activate(STEAM_KEY.into()));
        attempt_view.render(&session, false);
        assert!(attempt_view.root.is_visible());
        assert!(attempt_view.busy.is_revealed());
        assert!(attempt_view.attempt.is_visible());
        assert!(session.apply(JobEvent::Finished {
            token: lutris_tok,
            key: lutris_key,
            result: Err(ServiceError::Failed),
        }));

        // 6. AnalysisStatus::Partial keeps visible even when quiet == true
        run_report_attempt(
            &mut session,
            crate::desktop::tests::rich_steam_report(),
            AnalysisStatus::Partial,
            GuardState::Completed,
            None,
        );
        attempt_view.render(&session, false);
        assert!(attempt_view.root.is_visible());

        // 6b. Workspace compact mode swaps the inline expander for a Details button,
        // and the separate summary card no longer repeats the finalized summary.
        assert!(attempt_view.details.is_visible());
        assert!(!attempt_view.details_button.is_visible());
        let opened = std::rc::Rc::new(std::cell::Cell::new(0));
        let opened_slot = opened.clone();
        attempt_view.use_details_button(move || opened_slot.set(opened_slot.get() + 1));
        attempt_view.render(&session, false);
        assert!(attempt_view.root.is_visible());
        assert!(attempt_view.root.has_css_class("gsa-attempt-compact"));
        assert!(!attempt_view.details.is_visible());
        assert!(attempt_view.details_button.is_visible());
        assert!(attempt_view.elapsed.is_visible());
        attempt_view.details_button.emit_clicked();
        assert_eq!(opened.get(), 1);
        let full = summary_text(session.installation(STEAM_KEY));
        assert!(full.contains("Guard:"));
        assert_eq!(workspace_summary_text(session.installation(STEAM_KEY)), "");
        // Compact mode never shows the Details button while work is running.
        let JobRequest::Assess {
            token: running_tok,
            key: running_key,
            ..
        } = session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        attempt_view.render(&session, false);
        assert!(!attempt_view.details_button.is_visible());
        let mut partial = crate::desktop::tests::rich_steam_report();
        partial.status = AnalysisStatus::Partial;
        partial.guard.state = GuardState::Completed;
        partial.guard.reason = None;
        assert!(session.apply(JobEvent::Finished {
            token: running_tok,
            key: running_key,
            result: Ok(Box::new(ReportView::project(partial, running_tok).unwrap())),
        }));
        attempt_view.render(&session, false);
        assert!(attempt_view.details_button.is_visible());

        // 7. Blocked, Aborted, Failed keep visible
        for (status, guard_state, guard_reason) in [
            (
                AnalysisStatus::Blocked,
                GuardState::Blocked,
                Some(GuardReason::TargetRunning),
            ),
            (
                AnalysisStatus::Aborted,
                GuardState::Aborted,
                Some(GuardReason::MissingInsight),
            ),
            (
                AnalysisStatus::Failed,
                GuardState::Failed,
                Some(GuardReason::HostVisibility),
            ),
        ] {
            run_report_attempt(
                &mut session,
                crate::desktop::tests::rich_steam_report(),
                status,
                guard_state,
                guard_reason,
            );
            attempt_view.render(&session, false);
            assert!(attempt_view.root.is_visible());
        }

        // 8. Inconsistent guard (Completed + GuardState::Aborted) keeps visible
        run_report_attempt(
            &mut session,
            crate::desktop::tests::rich_steam_report(),
            AnalysisStatus::Completed,
            GuardState::Aborted,
            Some(GuardReason::MissingInsight),
        );
        attempt_view.render(&session, false);
        assert!(attempt_view.root.is_visible());
        assert!(attempt_view.diagnostic.is_revealed());
        assert!(attempt_view.evidence.is_visible());

        // 9. All RecheckStatus variants (Different, Confirmed, Unverified) on finalized Completed keep visible
        for (recheck_val, with_obs, expected_status) in [
            ("1", true, RecheckStatus::Different),
            ("0", true, RecheckStatus::Confirmed),
            ("0", false, RecheckStatus::Unverified),
        ] {
            run_report_attempt(
                &mut session,
                steam_report_with_low_latency("1", true),
                AnalysisStatus::Completed,
                GuardState::Completed,
                None,
            );
            attempt_view.render(&session, false);
            assert!(!attempt_view.root.is_visible());

            let prev_token = session.report(&pending_key).unwrap().token;
            let recheck_id = session
                .report(&pending_key)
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
            let JobRequest::Assess { token: r_tok, .. } = session
                .intent(SessionIntent::Recheck {
                    token: prev_token,
                    card: recheck_id,
                })
                .unwrap()
            else {
                panic!("expected Recheck");
            };
            let mut recheck_report = steam_report_with_low_latency(recheck_val, with_obs);
            recheck_report.status = AnalysisStatus::Completed;
            recheck_report.guard.state = GuardState::Completed;
            recheck_report.guard.reason = None;
            let r_view = ReportView::project(recheck_report, r_tok).unwrap();
            assert!(session.apply(JobEvent::Finished {
                token: r_tok,
                key: pending_key.clone(),
                result: Ok(Box::new(r_view)),
            }));
            assert_eq!(
                session
                    .installation(&pending_key)
                    .unwrap()
                    .recheck_result()
                    .map(|(s, _)| s),
                Some(expected_status)
            );
            attempt_view.render(&session, false);
            assert!(attempt_view.root.is_visible());
            assert!(attempt_view.recheck.is_visible());
        }

        // 10. ServiceFailure + View previous result keeps visible
        let JobRequest::Assess {
            token: fail_tok, ..
        } = session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        assert!(session.apply(JobEvent::Finished {
            token: fail_tok,
            key: pending_key.clone(),
            result: Err(ServiceError::Failed),
        }));
        attempt_view.render(&session, false);
        assert!(attempt_view.root.is_visible());
        assert!(attempt_view.payload_notice.is_revealed());
        assert!(attempt_view.previous.is_visible());

        // 11. View new result switcher keeps visible
        let JobRequest::Assess { token: new_tok, .. } =
            session.intent(SessionIntent::Assess).unwrap()
        else {
            panic!("expected Assess");
        };
        session.intent(SessionIntent::ViewPreviousResult);
        let mut completed_new = crate::desktop::tests::rich_steam_report();
        completed_new.status = AnalysisStatus::Completed;
        let new_view = ReportView::project(completed_new, new_tok).unwrap();
        assert!(session.apply(JobEvent::Finished {
            token: new_tok,
            key: pending_key,
            result: Ok(Box::new(new_view)),
        }));
        attempt_view.render(&session, false);
        assert!(attempt_view.root.is_visible());
        assert!(attempt_view.new_result.is_visible());

        window.close();
        crate::desktop::tests::settle();
    });
}
