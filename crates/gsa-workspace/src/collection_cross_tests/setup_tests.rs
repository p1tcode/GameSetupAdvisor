use super::*;
use gsa_collect::collection::test_fixtures::*;
use gsa_collect::inspection::{self, Architecture, FileIdentity, FileIssue, FileReport};
use serde_json::json;

fn binary(area: Area, role: &str, slot: u32) -> Binary {
    Binary {
        area,
        role: role.into(),
        result: FileReport {
            slot,
            identity: Some(FileIdentity {
                device: 1,
                inode: u64::from(slot),
                size: 2048,
                modified_seconds: 0,
                modified_nanoseconds: 0,
                changed_seconds: 0,
                changed_nanoseconds: 0,
            }),
            sha256: Some(serde_json::from_value(json!("a".repeat(64))).unwrap()),
            evidence: Some(
                inspection::pe::parse(include_bytes!("../../../../tests/fixtures/pe/pe64.bin"))
                    .unwrap(),
            ),
            issue: None,
        },
    }
}

#[test]
fn prefix_comparison_requires_complete_compatible_artifacts_and_never_proves_loading() {
    let prefix = binary(Area::Prefix, "d3d12_component", 1);
    let standard = binary(Area::Runner, "d3d12_component", 2);
    let low = binary(Area::Runner, "low_latency_d3d12", 3);
    let mut report = crate::tests::capture();
    report.inspection.binaries = vec![prefix.clone(), standard.clone(), low.clone()];
    let comparisons = binary_comparison::compare(&report.inspection.binaries);
    assert_eq!(comparisons[0].result, "Matches both runner bundles");
    for (copy, expected) in [
        (standard.clone(), "Matches standard runner file"),
        (low, "Matches low-latency runner file"),
    ] {
        let comparisons = binary_comparison::compare(&[prefix.clone(), copy]);
        assert_eq!(comparisons[0].result, expected);
        assert!(comparisons[0].facts[0].contains("does not identify the loaded bytes"));
    }
    for variant in 0..7 {
        let mut invalid = standard.clone();
        match variant {
            0 => invalid.result.sha256 = None,
            1 => invalid.result.identity.as_mut().unwrap().size += 1,
            2 => invalid.result.evidence.as_mut().unwrap().architecture = Architecture::X86,
            3 => invalid.result.evidence.as_mut().unwrap().architecture = Architecture::Unknown,
            4 => invalid.result.issue = Some(FileIssue::Changed),
            5 => invalid.role = "nvapi_component".into(),
            _ => invalid.area = Area::Game,
        }
        assert_eq!(
            binary_comparison::compare(&[prefix.clone(), invalid])[0].result,
            "No match among inspected runner files"
        );
    }
    let view = crate::ReportView::project(report.clone(), crate::AttemptToken(1)).unwrap();
    let setting = view
        .settings
        .iter()
        .find(|s| s.title.starts_with("Current prefix"))
        .unwrap();
    assert_eq!(setting.priority, crate::FindingPriority::None);
    assert_eq!(setting.suggested, "Loaded bytes unverified");
    report.guard.state = gsa_collect::guard::GuardState::Aborted;
    report.status = gsa_core::model::AnalysisStatus::Aborted;
    let view = crate::ReportView::project(report, crate::AttemptToken(2)).unwrap();
    assert!(
        view.settings
            .iter()
            .filter(|s| s.title.starts_with("Current prefix"))
            .all(|s| s.state == crate::FindingState::Withheld)
    );
}

#[test]
fn graphics_prefix_comparisons_keep_families_and_architectures_separate() {
    for (role, component) in [
        ("graphics_wrapper", "DXGI / Direct3D 9–11"),
        ("nvapi_component", "NVAPI"),
    ] {
        let prefix = binary(Area::Prefix, role, 1);
        let runner = binary(Area::Runner, role, 2);
        let rows = binary_comparison::compare(&[prefix.clone(), runner.clone()]);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].component, component);
        assert_eq!(rows[0].result, "Matches standard runner file");
        for other in ["d3d12_component", "low_latency_d3d12", "executable"] {
            assert_eq!(
                binary_comparison::compare(&[prefix.clone(), binary(Area::Runner, other, 3)])[0]
                    .result,
                "No match among inspected runner files"
            );
        }
        let mut x86 = runner.clone();
        x86.result.evidence.as_mut().unwrap().architecture = Architecture::X86;
        assert_eq!(
            binary_comparison::compare(&[prefix.clone(), x86])[0].result,
            "No match among inspected runner files"
        );
        let mut incomplete = prefix.clone();
        incomplete.result.issue = Some(FileIssue::Changed);
        assert_eq!(
            binary_comparison::compare(&[incomplete, runner.clone()])[0].result,
            "File comparison unavailable"
        );
        let mut report = crate::tests::capture();
        report.inspection.binaries = vec![prefix, runner];
        let text = presentation::text(&report);
        assert!(text.contains(&format!("Prefix {component} file 1")));
        let view = crate::ReportView::project(report, crate::AttemptToken(4)).unwrap();
        assert!(view.settings.iter().any(|s| s.title.contains(component)
            && s.priority == crate::FindingPriority::None
            && s.change(false).is_none()));
    }
}

#[test]
fn target_comparison_excludes_candidates_lists_background_divisors_and_unknowns() {
    let mut report = crate::pacing_example();
    report.launch.chain = crate::gamescope_example().launch.chain;
    let mut resolved: pacing::Layer = serde_json::from_value(json!({"source":"dxvk_environment","selection":"configured","issue":null,"declarations":[{"option":"dxgi_max_frame_rate","value":{"type":"rates","value":[59.94]},"section":0,"scope":"global"}]})).unwrap();
    report.configuration.pacing.push(resolved.clone());
    report.configuration.game_declarations.insert(
        "unreal.saved_windows.FrameRateLimit".into(),
        SettingValue::Integer(30),
    );
    let rows = frame_limits::limits(&report);
    let dxvk = rows
        .iter()
        .find(|l| l.title == "DXVK · DXGI frame limit")
        .unwrap();
    assert_eq!(
        dxvk.comparison(frame_limits::Goal::Target(60)),
        "Below your target"
    );
    assert_eq!(
        dxvk.comparison(frame_limits::Goal::Target(30)),
        "Above your target"
    );
    for row in &rows {
        if row.title.contains("choices")
            || row.title.starts_with("Game ·")
            || row.title.contains("Background")
            || row.title.contains("divisor")
        {
            assert!(row.fps.is_none(), "{row:?}");
        }
    }
    for value in [0.0, -1.0, -2.0] {
        resolved.declarations[0].value = pacing::Value::Rates(vec![value]);
        report.configuration.pacing = vec![resolved.clone()];
        assert!(frame_limits::limits(&report)[0].fps.is_none());
    }
    resolved.declarations[0].value = pacing::Value::Rates(vec![120.0]);
    report.configuration.pacing = vec![resolved.clone()];
    assert_eq!(
        frame_limits::limits(&report)[0].comparison(frame_limits::Goal::Target(120)),
        "Matches your target"
    );
    assert_eq!(
        frame_limits::limits(&report)[0].comparison(frame_limits::Goal::Target(0)),
        "Configured cap"
    );
    assert_eq!(
        frame_limits::limits(&report)[0].comparison(frame_limits::Goal::Target(1001)),
        "Configured cap"
    );
    resolved.source = pacing::Source::DxvkInstallationCandidate;
    resolved.selection = pacing::Selection::Candidate;
    report.configuration.pacing = vec![resolved];
    assert!(frame_limits::limits(&report)[0].fps.is_none());
    let before = serde_json::to_value(gsa_advice::advice::assess(&report, false).unwrap()).unwrap();
    report.inspection.goal.target_fps = Some(144);
    assert_eq!(
        serde_json::to_value(gsa_advice::advice::assess(&report, false).unwrap()).unwrap(),
        before
    );
    let view = crate::ReportView::project(report.clone(), crate::AttemptToken(1)).unwrap();
    assert_eq!(view.frame_goal, frame_limits::Goal::Target(144));
    report.guard.state = gsa_collect::guard::GuardState::Aborted;
    report.status = gsa_core::model::AnalysisStatus::Aborted;
    assert!(
        crate::ReportView::project(report, crate::AttemptToken(2))
            .unwrap()
            .frame_limits
            .is_empty()
    );
}

#[test]
fn candidate_cap_keeps_its_literal_without_claiming_that_the_game_uses_it() {
    let mut report = crate::pacing_example();
    report.configuration.pacing = serde_json::from_value(json!([
        {"source":"mango_global", "selection":"candidate", "issue":null, "declarations":[
            {"option":"mango_fps_limit","value":{"type":"rates","value":[0.0]},"section":0,"scope":"global"}
        ]}
    ])).unwrap();
    for rate in [0.0, 60.0] {
        report.configuration.pacing[0].declarations[0].value = pacing::Value::Rates(vec![rate]);
        let row = frame_limits::limits(&report).remove(0);
        assert_eq!(row.setting, format!("fps_limit={rate}"));
        assert_eq!(row.context, "Saved value · use unverified");
        assert!(row.fps.is_none());
        assert!(!row.attention(frame_limits::Goal::Maximum));
        assert!(!row.attention(frame_limits::Goal::Target(144)));
    }
    // A second candidate is not a basis for displaying one winner.
    let mut second = report.configuration.pacing[0].clone();
    second.source = pacing::Source::MangoSystem;
    second.declarations[0].value = pacing::Value::Rates(vec![120.0]);
    report.configuration.pacing.push(second);
    let row = frame_limits::limits(&report).remove(0);
    assert_eq!(row.setting, "fps_limit");
    assert!(row.fps.is_none());
}

#[test]
fn maximum_fps_goal_inspects_only_resolved_caps_without_publishing_advice() {
    use frame_limits::Goal;
    let mut report = crate::pacing_example();
    report.launch.chain = crate::gamescope_example().launch.chain;
    let advice = serde_json::to_value(gsa_advice::advice::assess(&report, false).unwrap()).unwrap();
    assert_eq!(Goal::from_report(&report), Goal::Inspect);
    report.inspection.goal.maximum_fps = true;
    assert_eq!(Goal::from_report(&report), Goal::Maximum);
    let rows = frame_limits::limits(&report);
    let compared: Vec<_> = rows.iter().filter(|l| l.attention(Goal::Maximum)).collect();
    assert_eq!(compared.len(), 2);
    assert!(
        compared
            .iter()
            .any(|l| l.setting == "VKD3D_FRAME_RATE=59.94")
    );
    assert!(compared.iter().any(|l| l.setting == "--nested-refresh=144"));
    for row in &rows {
        assert!(!row.facts.is_empty());
        if row.fps.is_some() {
            assert_eq!(row.comparison(Goal::Maximum), "Cap to inspect");
            assert!(row.guidance(Goal::Maximum).starts_with("If active"));
        } else {
            assert_eq!(row.comparison(Goal::Maximum), row.context);
            assert!(!row.attention(Goal::Maximum));
        }
    }
    let text = presentation::text(&report);
    assert!(text.contains("Your comparison goal: Maximum FPS"));
    assert!(text.contains("VKD3D_FRAME_RATE=59.94"));
    assert_eq!(
        serde_json::to_value(gsa_advice::advice::assess(&report, false).unwrap()).unwrap(),
        advice
    );
    let view = crate::ReportView::project(report.clone(), crate::AttemptToken(3)).unwrap();
    assert_eq!(view.frame_goal, Goal::Maximum);
    assert!(
        view.settings
            .iter()
            .all(|s| s.priority == crate::FindingPriority::None && s.change(false).is_none())
    );
    // Hand-edited/older reports cannot turn contradictory goals into a verdict.
    for target in [0, 120, 1001] {
        report.inspection.goal.target_fps = Some(target);
        assert_eq!(Goal::from_report(&report), Goal::Unresolved);
        assert!(
            rows.iter()
                .all(|l| !l.attention(Goal::from_report(&report)))
        );
        assert!(presentation::text(&report).contains("Goal unresolved"));
    }
    report.inspection.goal.maximum_fps = false;
    assert_eq!(Goal::from_report(&report), Goal::Unresolved);
}

#[test]
fn controller_collection_is_bounded_redacted_and_distinguishes_requests_from_processes() {
    use controllers::Controller;
    let mut host = Memory::default();
    host.put("/fixture/proc/10/comm", "ananicy-cpp\n");
    host.aliases.insert(
        "/fixture/proc/10/exe".into(),
        "/private/SECRET/ananicy-cpp".into(),
    );
    host.put("/fixture/proc/11/comm", "gamemoded\n");
    host.aliases.insert(
        "/fixture/proc/11/exe".into(),
        "/private/SECRET/unrelated".into(),
    );
    host.put(
        "/fixture/share/gamemode/gamemode.ini",
        "[general]\nrenice=0\n[custom]\nstart=NEVER_EXECUTE_SECRET\n",
    );
    host.put("/fixture/config/gamemode.ini", "[general]\nrenice=10\n");
    let mut c = Collector::new(&host);
    let controllers = controllers::collect(&mut c, &paths());
    assert_eq!(controllers.observed, vec![Controller::AnanicyCpp]);
    assert_eq!(controllers.scan_issue, Some(CollectionIssue::Ambiguous));
    assert_eq!(controllers.gamemode_configs[0].renice, Some(0));
    assert_eq!(controllers.gamemode_configs[1].renice, Some(10));
    struct Restricted<'a>(&'a Memory);
    impl Host for Restricted<'_> {
        fn read(&self, path: &Path, limit: u64) -> Result<Data, CollectionIssue> {
            self.0.read(path, limit)
        }
        fn list(&self, path: &Path) -> Result<Vec<Entry>, CollectionIssue> {
            self.0.list(path)
        }
        fn resolve_root(&self, _: &Path) -> Result<PathBuf, CollectionIssue> {
            Err(CollectionIssue::Unreadable)
        }
    }
    let restricted = Restricted(&host);
    let limited_identity = controllers::collect(&mut Collector::new(&restricted), &paths());
    assert!(limited_identity.observed.is_empty());
    assert_eq!(
        limited_identity.name_only,
        vec![Controller::GameMode, Controller::AnanicyCpp]
    );
    assert!(
        !serde_json::to_string(&controllers)
            .unwrap()
            .contains("SECRET")
    );
    let mut report = crate::tests::capture();
    report.inspection.controllers = Some(controllers);
    report.launch.chain.wrappers = vec![Wrapper::Gamemode, Wrapper::Gamemode];
    let summary = controllers::summarize(&report);
    assert_eq!(
        summary.check,
        "Possible priority overlap; the saved settings are incomplete"
    );
    assert!(summary.facts.iter().any(|f| f.contains("one daemon")));
    assert!(summary.facts.iter().any(|f| f.contains("renice=0")));
    let mut name_only_report = report.clone();
    name_only_report.inspection.controllers = Some(limited_identity);
    let named = controllers::summarize(&name_only_report);
    assert_eq!(
        named.check,
        "Possible priority overlap; the saved settings are incomplete"
    );
    assert!(
        named
            .facts
            .iter()
            .any(|f| f.contains("executable access denied"))
    );
    report
        .inspection
        .controllers
        .as_mut()
        .unwrap()
        .observed
        .clear();
    assert_eq!(
        controllers::summarize(&report).check,
        "No second supported priority controller was observed"
    );
    report.launch.chain.wrappers.push(Wrapper::GamePerformance);
    assert_eq!(
        controllers::summarize(&report).check,
        "Both power requests are saved; a shared-policy conflict is not established"
    );
    host.put("/fixture/config/gamemode.ini", "[general]\nrenice=50\n");
    for pid in 1000..9300 {
        host.put(format!("/fixture/proc/{pid}/comm"), "other\n");
    }
    host.opened.borrow_mut().clear();
    let mut c = Collector::new(&host);
    let limited = controllers::collect(&mut c, &paths());
    assert!(limited.scan_issue.is_some());
    assert!(limited.gamemode_configs[1].issue.is_some());
    assert!(
        host.opened
            .borrow()
            .iter()
            .filter(|p| p.file_name().is_some_and(|n| n == "comm"))
            .count()
            <= 8194
    );
    assert!(
        !host
            .opened
            .borrow()
            .iter()
            .any(|p| p.to_string_lossy().contains("SECRET"))
    );
}

#[test]
fn controller_priority_cards_keep_exact_values_provenance_and_no_unreviewed_action() {
    use crate::{AttemptToken, FindingPriority, FindingState, ReportView};
    let report = controllers::example();
    let view = ReportView::project(report.clone(), AttemptToken(91)).unwrap();
    let cpu = view
        .settings
        .iter()
        .find(|s| s.title == "CPU policy controllers")
        .unwrap();
    assert_eq!(cpu.card_summary(false).status, "Configuration check");
    assert!(
        cpu.card_summary(false)
            .description
            .contains("Both configurations enable priority changes")
    );
    let text = presentation::text(&report);
    assert!(text.contains(&cpu.suggested));
    for (option, expected, source) in [
        ("renice", "renice=10", "User GameMode config"),
        (
            "apply_nice",
            "apply_nice=true",
            "/etc/ananicy.d/ananicy.conf",
        ),
    ] {
        let row = view
            .settings
            .iter()
            .find(|s| s.control.as_ref().is_some_and(|c| c.name == option))
            .unwrap();
        let card = row.card_summary(false);
        assert_eq!(card.title, expected);
        assert_eq!(card.location, source);
        assert_eq!(row.state, FindingState::Observed);
        assert_eq!(row.priority, FindingPriority::None);
        assert!(card.action.is_none() && row.preview.is_none());
        assert!(text.contains(expected) && text.contains(source));
        assert!(
            row.details(false)
                .facts
                .iter()
                .any(|f| f.contains("https://"))
        );
    }
    let mut interrupted = report;
    interrupted.guard.state = GuardState::Aborted;
    interrupted.status = AnalysisStatus::Aborted;
    let view = ReportView::project(interrupted, AttemptToken(92)).unwrap();
    assert!(
        view.settings
            .iter()
            .filter(|s| s.detail.id.contains(":controller-setting:"))
            .all(|s| s.state == FindingState::Withheld
                && s.control.as_ref().unwrap().value.is_none()
                && s.change(false).is_none()
                && s.card_summary(false).action.as_deref()
                    == Some("Retry; if it repeats, copy Assessment details."))
    );
}

#[test]
fn idle_gamemode_and_disabled_priority_controls_do_not_imply_shared_control() {
    use controllers::Controller;
    let mut report = controllers::example();
    report
        .inspection
        .controllers
        .as_mut()
        .unwrap()
        .observed
        .push(Controller::GameMode);
    report.launch.chain.wrappers.clear();
    assert_eq!(
        controllers::summarize(&report).check,
        "GameMode is not requested by this launch configuration"
    );
    report.launch.chain.wrappers = vec![Wrapper::Gamemode, Wrapper::Gamemode];
    report
        .inspection
        .controllers
        .as_mut()
        .unwrap()
        .gamemode_configs[0]
        .renice = Some(0);
    assert_eq!(
        controllers::summarize(&report).check,
        "GameMode renice=0: no niceness change declared"
    );
    report
        .inspection
        .controllers
        .as_mut()
        .unwrap()
        .gamemode_configs[0]
        .renice = Some(10);
    report
        .inspection
        .controllers
        .as_mut()
        .unwrap()
        .ananicy_configs[0]
        .apply_nice = Some(false);
    assert!(
        controllers::summarize(&report)
            .check
            .contains("disabled in the collected files")
    );
    report
        .inspection
        .controllers
        .as_mut()
        .unwrap()
        .ananicy_configs[0]
        .apply_nice = Some(true);
    report
        .inspection
        .controllers
        .as_mut()
        .unwrap()
        .ananicy_configs[0]
        .rule_load = Some(false);
    assert!(
        controllers::summarize(&report)
            .check
            .contains("disabled in the collected files")
    );
    report
        .inspection
        .controllers
        .as_mut()
        .unwrap()
        .ananicy_configs[0]
        .issue = Some(CollectionIssue::Changed);
    assert!(controllers::summarize(&report).check.contains("incomplete"));
    report.launch.chain.wrappers.push(Wrapper::GamePerformance);
    assert!(
        controllers::summarize(&report)
            .facts
            .iter()
            .any(|f| f.contains("Power-policy ownership"))
    );
    report
        .inspection
        .controllers
        .as_mut()
        .unwrap()
        .observed
        .push(Controller::Falcond);
    assert_eq!(
        controllers::summarize(&report).check,
        "GameMode and falcond may control the same CPU policies"
    );
}

#[test]
fn ananicy_candidate_collection_is_bounded_redacted_and_does_not_choose_a_filename() {
    let mut host = Memory::default();
    host.put(
        "/fixture/etc/ananicy.d/ananicy.conf",
        "apply_nice=true\nrule_load=true\ncustom=/PRIVATE/SECRET\n",
    );
    host.put(
        "/fixture/etc/ananicy.d/ananicy-cpp.conf",
        "apply_nice=false\nrule_load=true\n",
    );
    host.put("/fixture/etc/ananicy.d/private.rules", "NEVER_READ_SECRET");
    let mut c = Collector::new(&host);
    let collected = controllers::collect(&mut c, &paths());
    assert_eq!(collected.ananicy_configs.len(), 2);
    assert_eq!(collected.ananicy_configs[0].apply_nice, Some(true));
    assert_eq!(collected.ananicy_configs[1].apply_nice, Some(false));
    assert!(
        c.observations
            .iter()
            .filter(|o| o.source.starts_with("controllers.ananicy"))
            .all(|o| o.sha256.is_some())
    );
    assert!(
        !serde_json::to_string(&collected)
            .unwrap()
            .contains("SECRET")
    );
    assert!(
        !host
            .opened
            .borrow()
            .iter()
            .any(|p| p.extension().is_some_and(|ext| ext == "rules"))
    );
    let mut report = controllers::example();
    report
        .inspection
        .controllers
        .as_mut()
        .unwrap()
        .ananicy_configs = collected.ananicy_configs;
    assert!(controllers::summarize(&report).check.contains("incomplete"));
    host.put(
        "/fixture/etc/ananicy.d/ananicy.conf",
        "apply_nice=PRIVATE_SECRET\n",
    );
    let mut c = Collector::new(&host);
    let collected = controllers::collect(&mut c, &paths());
    assert_eq!(
        collected.ananicy_configs[0].issue,
        Some(CollectionIssue::UnsupportedFormat)
    );
    assert_eq!(collected.ananicy_configs[0].apply_nice, None);
    assert!(
        c.gaps
            .iter()
            .any(|g| g.source == "controllers.ananicy_config")
    );
    assert!(
        !serde_json::to_string(&collected)
            .unwrap()
            .contains("SECRET")
    );
}

#[test]
fn steam_build_requires_successfully_revalidated_manifest_context() {
    let mut report = crate::tests::capture();
    report.integration.launcher = Launcher::Steam;
    report.game.build = Some("12345678".into());
    assert_eq!(current_build(&report), None);
    report.evidence.observations.push(Observation {
        source: "steam.manifest".into(),
        method: Method::Configuration,
        kind: gsa_core::model::FactKind::Configured,
        sha256: None,
    });
    assert_eq!(current_build(&report), Some("12345678"));
    report.evidence.coverage.push(Gap {
        area: Area::Launcher,
        source: "selected_configuration".into(),
        issue: CollectionIssue::Changed,
    });
    assert_eq!(current_build(&report), None);
    report.evidence.coverage.clear();
    report.game.build = Some("PRIVATE/path".into());
    assert_eq!(current_build(&report), None);
}

#[test]
fn named_cgroup_candidates_reach_late_pids_without_trusting_membership() {
    let mut host = Memory::default();
    for pid in 1..8300 {
        host.put(format!("/fixture/proc/{pid}/comm"), "other\n");
    }
    host.put("/fixture/proc/9000/comm", "ananicy-cpp\n");
    host.aliases.insert(
        "/fixture/proc/9000/exe".into(),
        "/private/ananicy-cpp".into(),
    );
    host.put(
        "/fixture/sys/fs/cgroup/system.slice/ananicy-cpp.service/cgroup.procs",
        "9000\n9000\n10\n",
    );
    let result = controllers::collect(&mut Collector::new(&host), &paths());
    assert_eq!(result.observed, vec![controllers::Controller::AnanicyCpp]);
    assert_eq!(result.scan_issue, Some(CollectionIssue::Limit));
    host.put("/fixture/proc/9000/comm", "other\n");
    let result = controllers::collect(&mut Collector::new(&host), &paths());
    assert!(result.observed.is_empty() && result.name_only.is_empty());
    // Arbitrary paths or overlong lists from a pseudo-file cannot become reads.
    host.put(
        "/fixture/sys/fs/cgroup/system.slice/ananicy-cpp.service/cgroup.procs",
        "../SECRET\n",
    );
    host.opened.borrow_mut().clear();
    let _ = controllers::collect(&mut Collector::new(&host), &paths());
    assert!(
        !host
            .opened
            .borrow()
            .iter()
            .any(|p| p.to_string_lossy().contains("SECRET"))
    );
}

#[test]
fn vanished_pid_during_proc_scan_does_not_mark_scan_incomplete() {
    let mut host = Memory::default();
    host.put("/fixture/proc/10/comm", "other\n");
    // Simulate a short-lived PID listed in `/proc` whose `comm` disappeared before read.
    host.put("/fixture/proc/20/status", "Name:\tshortlived\n");
    let mut c = Collector::new(&host);
    let result = controllers::collect(&mut c, &paths());
    assert_eq!(result.scan_issue, None);
    assert!(
        !c.gaps
            .iter()
            .any(|g| g.source == "controllers.process_scan"),
        "vanished PID should not create a process_scan gap"
    );

    // Missing `/proc` itself must still record a scan_issue.
    let empty_host = Memory::default();
    let mut c_missing = Collector::new(&empty_host);
    let missing = controllers::collect(&mut c_missing, &paths());
    assert_eq!(missing.scan_issue, Some(CollectionIssue::Missing));
    assert!(
        c_missing
            .gaps
            .iter()
            .any(|g| g.source == "controllers.process_scan")
    );
}
