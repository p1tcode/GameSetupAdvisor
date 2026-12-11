use crate::{
    collection::{AutomaticReport, ChainStatus, LaunchPlatform},
    guard::{GuardReason, GuardState},
    workspace::{AttemptToken, FindingPriority, ReportView},
};
use gsa_collect::collection::{pacing::Selection, proton_config::*, *};

pub(crate) fn example() -> AutomaticReport {
    let mut report = gsa_advice::test_fixtures::low_latency_example();
    for (key, value) in [
        ("PROTON_NO_FSYNC", "false"),
        ("PROTON_HEAP_DELAY_FREE", "1"),
        ("PROTON_ENABLE_WAYLAND", "1"),
        ("PROTON_USE_WAYLAND", "0"),
        ("PROTON_NO_NTSYNC", "0"),
    ] {
        record(
            &mut report.configuration.proton,
            key,
            value,
            "steam.launch_options",
            Selection::Configured,
        );
    }
    report
}

#[test]
fn literal_spelling_and_exact_script_interpretation_are_separate() {
    for (raw, expected) in [
        ("0", false),
        ("", false),
        ("1", true),
        ("false", true),
        ("FALSE", true),
        ("off", true),
        ("No", true),
        ("true", true),
    ] {
        let mut report = example();
        report.configuration.proton.clear();
        record(
            &mut report.configuration.proton,
            "PROTON_NO_FSYNC",
            raw,
            "steam.launch_options",
            Selection::Configured,
        );
        let setting = settings(&report).remove(0);
        assert_eq!(setting.value.as_deref(), Some(raw));
        assert_eq!(setting.request, Some(expected));
        assert!(setting.recognized);
        if matches!(raw, "false" | "FALSE" | "off" | "No") {
            assert_eq!(setting.note, "Text value still enables this runner request");
        }
    }
    for raw in [
        "2",
        "00",
        "0 ",
        "PRIVATE_TOKEN",
        "/home/private",
        "false\n",
        "🦀",
    ] {
        assert!(literal(raw).is_none());
    }
}

#[test]
fn runner_verification_and_coverage_gate_interpretation_without_red_errors() {
    for case in 0..8 {
        let mut report = example();
        match case {
            0 => report.launch.facts.runner_script = None,
            1 => {
                report
                    .evidence
                    .observations
                    .iter_mut()
                    .find(|o| o.source == "runner.entry_script")
                    .unwrap()
                    .sha256 = Some("0".repeat(64))
            }
            2 => report.launch.chain.status = ChainStatus::Unsupported,
            3 => report.runner.execution.as_mut().unwrap().platform = LaunchPlatform::NativeLinux,
            4 => {
                report.guard.state = GuardState::Aborted;
                report.guard.reason = Some(GuardReason::MissingInsight);
            }
            5 => report.configuration.proton[0].selection = Selection::Disabled,
            6 => report.configuration.proton[0].issue = Some(CollectionIssue::Limit),
            _ => report.configuration.proton[0].selection = Selection::Candidate,
        }
        let setting = settings(&report)
            .into_iter()
            .find(|s| s.key == Key::NoFsync)
            .unwrap();
        assert!(setting.request.is_none(), "case {case}");
        let view = ReportView::project(report, AttemptToken(19)).unwrap();
        let row = view
            .settings
            .iter()
            .find(|r| {
                r.control
                    .as_ref()
                    .is_some_and(|c| c.name == "PROTON_NO_FSYNC")
            })
            .unwrap();
        assert_eq!(row.priority, FindingPriority::None);
        assert!(row.change(false).is_none());
    }
}

#[test]
fn later_alias_wins_independently_of_environment_order() {
    for reverse in [false, true] {
        let mut report = example();
        if reverse {
            report.configuration.proton.reverse();
        }
        let values = settings(&report);
        let first = values.iter().find(|s| s.key == Key::EnableWayland).unwrap();
        let later = values.iter().find(|s| s.key == Key::UseWayland).unwrap();
        assert_eq!(first.value.as_deref(), Some("1"));
        assert_eq!(first.note, "PROTON_USE_WAYLAND takes precedence");
        assert_eq!(first.request, None);
        assert_eq!(later.request, Some(false));
        assert!(
            !values
                .iter()
                .find(|s| s.key == Key::NoNtsync)
                .unwrap()
                .recognized
        );
    }
}

#[test]
fn projection_merges_core_cards_and_never_exports_unrecognized_values() {
    let mut report = example();
    record(
        &mut report.configuration.proton,
        "PROTON_VKD3D_LOWLATENCY",
        "1",
        "steam.launch_options",
        Selection::Configured,
    );
    record(
        &mut report.configuration.proton,
        "PROTON_NO_ESYNC",
        "PRIVATE_TOKEN_DO_NOT_EXPORT",
        "steam.launch_options",
        Selection::Configured,
    );
    let collected = serde_json::to_string(&report).unwrap();
    assert!(!collected.contains("PRIVATE_TOKEN_DO_NOT_EXPORT"));
    // A hostile imported capture still cannot expose arbitrary values via cards or CLI.
    report.configuration.proton.last_mut().unwrap().value =
        Some("PRIVATE_TOKEN_DO_NOT_EXPORT".into());
    let view = ReportView::project(report.clone(), AttemptToken(20)).unwrap();
    assert_eq!(
        view.settings
            .iter()
            .filter(|r| r
                .control
                .as_ref()
                .is_some_and(|c| c.name == "PROTON_VKD3D_LOWLATENCY"))
            .count(),
        1
    );
    let texts = view
        .settings
        .iter()
        .map(|r| format!("{:?}\n{:?}", r.card_summary(false).title, r.detail.facts))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(texts.contains("PROTON_NO_FSYNC=false") && texts.contains("Text value still enables"));
    assert!(texts.contains("Request recognized · matching component installed"));
    assert!(!texts.contains("PRIVATE_TOKEN_DO_NOT_EXPORT"));
    assert!(!crate::report_text(&report).contains("PRIVATE_TOKEN_DO_NOT_EXPORT"));
}

#[test]
fn captures_keep_omission_compatibility_and_compare_literal_changes() {
    use crate::{
        snapshots::{ChangeArea, Snapshot},
        workspace::history::{ComparisonView, DifferenceArea, tests::snapshot},
    };
    let canonical =
        |snapshot: &Snapshot| serde_json::to_vec(&serde_json::to_value(snapshot).unwrap());
    let before = snapshot(example(), 2000);
    let bytes = canonical(&before).unwrap();
    let restored: Snapshot = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(canonical(&restored).unwrap(), bytes);
    let mut old_report = example();
    old_report.configuration.proton.clear();
    let old = snapshot(old_report, 1000);
    let bytes = canonical(&old).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("proton_configuration"));
    let restored: Snapshot = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(canonical(&restored).unwrap(), bytes);
    let mut after = example();
    after.configuration.proton[0].value = Some("0".into());
    let after = snapshot(after, 3000);
    assert!(
        gsa_snapshots::compare(&before, &after)
            .unwrap()
            .changes
            .iter()
            .any(|c| c.field == "proton_configuration" && c.area == ChangeArea::Configuration)
    );
    let differences = ComparisonView::project(&before, &after).unwrap();
    let row = differences
        .rows
        .iter()
        .find(|r| r.title == "PROTON_NO_FSYNC")
        .unwrap();
    assert_eq!(row.area, DifferenceArea::Settings);
    assert!(row.before.starts_with("false\n") && row.after.starts_with("0\n"));
    assert!(
        !differences
            .rows
            .iter()
            .any(|r| r.title == "Configuration sources")
    );
}

#[test]
fn declaration_budget_never_retains_a_plausible_winner_after_truncation() {
    let mut report = example();
    report.configuration.proton.clear();
    for _ in 0..130 {
        record(
            &mut report.configuration.proton,
            "PROTON_NO_FSYNC",
            "1",
            "steam.launch_options",
            Selection::Configured,
        );
    }
    assert_eq!(report.configuration.proton.len(), 128);
    assert!(
        report
            .configuration
            .proton
            .iter()
            .all(|d| d.issue == Some(CollectionIssue::Limit))
    );
    assert!(!settings(&report)[0].resolved);
}

#[test]
fn version_pinned_upscaler_values_are_retained_for_upscaler_keys_only() {
    let mut report = example();
    report.configuration.proton.clear();
    for (key, value, expected) in [
        ("PROTON_DLSS_UPGRADE", "310.2.1", Some("310.2.1")),
        ("PROTON_DLSS_UPGRADE", "latest", Some("latest")),
        ("PROTON_FSR4_UPGRADE", "4.0.1", Some("4.0.1")),
        ("PROTON_FSR4_RDNA3_UPGRADE", "latest", Some("latest")),
        ("PROTON_XESS_UPGRADE", "2.1.0", Some("2.1.0")),
        ("PROTON_NO_FSYNC", "310.2.1", None),
        ("PROTON_NO_FSYNC", "latest", None),
        ("PROTON_DLSS_UPGRADE", "/home/PRIVATE", None),
        ("PROTON_DLSS_UPGRADE", "00", None),
    ] {
        let k = Key::from_name(key).unwrap();
        assert_eq!(literal_for(k, value), expected, "{key}={value}");
        if expected.is_some() {
            record(
                &mut report.configuration.proton,
                key,
                value,
                "steam.launch_options",
                Selection::Configured,
            );
        }
    }
    let dlss = settings(&report)
        .into_iter()
        .find(|s| s.key == Key::DlssUpgrade)
        .unwrap();
    assert_eq!(dlss.value.as_deref(), Some("latest"));
    assert_eq!(dlss.request, Some(true));
}
