use super::*;
use gsa_collect::collection::graphics::{self, Checkout, Component};
use gsa_collect::collection::test_fixtures::*;

const REV: &str = "0123456789abcdef0123456789abcdef01234567";

#[test]
fn runner_component_records_are_metadata_not_release_or_runtime_identity() {
    for (component, module) in [
        (Component::Dxvk, "dxvk"),
        (Component::Vkd3dProton, "vkd3d-proton"),
        (Component::DxvkNvapi, "dxvk-nvapi"),
    ] {
        for (prefix, status) in [
            (' ', Checkout::Recorded),
            ('+', Checkout::DifferentRevision),
            ('-', Checkout::Uninitialized),
            ('U', Checkout::Conflicted),
        ] {
            let metadata = graphics::parse(
                format!("{prefix}{REV} {module} (v3.1.1-42-g0123456789abcde)\n").as_bytes(),
                component,
            )
            .unwrap();
            assert_eq!(metadata.revision.as_str(), REV);
            assert_eq!(metadata.checkout, status);
            assert_eq!(metadata.tag.as_ref().unwrap().commits_after_tag, Some(42));
            assert_eq!(
                metadata.value(),
                if matches!(status, Checkout::Uninitialized | Checkout::Conflicted) {
                    "Build metadata unresolved"
                } else {
                    "3.1.1 + 42 commits"
                }
            );
            assert!(
                metadata
                    .facts()
                    .join("\n")
                    .contains("never enables version-dependent recommendations")
            );
        }
    }
    let release =
        graphics::parse(format!(" {REV} dxvk (v2.7)\n").as_bytes(), Component::Dxvk).unwrap();
    assert_eq!(release.value(), "2.7");
    assert!(release.tag.unwrap().commits_after_tag.is_none());
    for label in [
        "",
        "(heads/PRIVATE_BRANCH)",
        "(v3.1.1-42-gabcdef0)",
        "(v3.1.1-dirty)",
        "(v3.1.1.99)",
        "(v3.1.1-999999999999-g0123456)",
    ] {
        let metadata =
            graphics::parse(format!(" {REV} dxvk {label}\n").as_bytes(), Component::Dxvk).unwrap();
        assert!(metadata.tag.is_none());
        assert!(
            !serde_json::to_string(&metadata)
                .unwrap()
                .contains("PRIVATE")
        );
        assert_eq!(metadata.value(), "Revision 0123456789ab");
    }
}

#[test]
fn runner_component_parser_rejects_mixed_malformed_and_unbounded_records() {
    for data in [
        format!(" {REV} dxvk (v3.1.1)\n {REV} dxvk (v2.7.1)\n"),
        format!(" {REV} /private/SECRET (v3.1.1)\n"),
        format!(" {REV} vkd3d-proton (v3.1.1)\n"),
        format!(" {} dxvk (v3.1.1)\n", REV.to_ascii_uppercase()),
        format!(" {REV} dxvk (v3.1.1) PRIVATE EXTRA\n"),
        format!(" {REV} dxvk\0"),
        "no-git-repo-info\n".into(),
        " ".repeat(513),
        "".into(),
    ] {
        assert!(graphics::parse(data.as_bytes(), Component::Dxvk).is_err());
    }
    assert!(graphics::parse(&[0xff; 40], Component::Dxvk).is_err());
}

#[test]
fn runner_component_collection_is_selected_bounded_and_skips_native_games() {
    let mut host = Memory::default();
    let root = Path::new("/fixture/runner/PRIVATE_RUNNER");
    host.put(
        root.join("files/lib/wine/dxvk/version"),
        format!(" {REV} dxvk (v3.1.1)\n"),
    );
    host.put(root.join("files/lib/wine/nvapi/version"), "x".repeat(513));
    host.put(
        root.join("files/lib/wine/vkd3d-proton/version"),
        format!(" {REV} vkd3d-proton (heads/PRIVATE_BRANCH)\n"),
    );
    host.put(
        "/fixture/other/files/lib/wine/dxvk/version",
        format!(" {REV} dxvk (v2.7.1)\n"),
    );
    let mut c = Collector::new(&host);
    let mut config = adapters::Configuration::default();
    graphics::collect(&mut c, root, &mut config);
    assert_eq!(config.runner_components.len(), 2);
    assert_eq!(c.observations.len(), 2);
    assert!(
        c.observations
            .iter()
            .all(|o| o.kind == gsa_core::model::FactKind::Included && o.sha256.is_some())
    );
    assert!(
        c.gaps
            .iter()
            .any(|g| g.source == "runner.nvapi_version" && g.issue == CollectionIssue::TooLarge)
    );
    assert!(host.opened.borrow().iter().all(|p| p.starts_with(root)));
    let public = serde_json::to_string(&config.runner_components).unwrap()
        + &serde_json::to_string(&c.observations).unwrap();
    assert!(!public.contains("PRIVATE") && !public.contains("/fixture"));
    host.opened.borrow_mut().clear();
    config.execution.platform = LaunchPlatform::NativeLinux;
    graphics::collect(&mut c, root, &mut config);
    assert!(host.opened.borrow().is_empty());
    assert!(config.runner_components.is_empty());
}

#[test]
fn runner_component_context_does_not_activate_legacy_caps_or_change_advice() {
    use crate::{AttemptToken, FindingPriority, FindingState, ReportView};
    let mut report = crate::pacing_example();
    let before = serde_json::to_value(gsa_advice::advice::assess(&report, false).unwrap()).unwrap();
    report.runner.components.push(
        graphics::parse(
            format!(" {REV} dxvk (v2.7.1)\n").as_bytes(),
            Component::Dxvk,
        )
        .unwrap(),
    );
    assert_eq!(
        before,
        serde_json::to_value(gsa_advice::advice::assess(&report, false).unwrap()).unwrap()
    );
    assert!(
        frame_limits::limits(&report)
            .iter()
            .find(|l| l.title.starts_with("DXVK_FRAME_RATE"))
            .unwrap()
            .fps
            .is_none()
    );
    let json = serde_json::to_string(&report).unwrap();
    let roundtrip: AutomaticReport = serde_json::from_str(&json).unwrap();
    assert_eq!(serde_json::to_string(&roundtrip).unwrap(), json);
    let text = presentation::text(&report);
    assert!(
        text.contains("DXVK · Selected runner: 2.7.1 (runner metadata; loaded version unverified)")
    );
    let view = ReportView::project(report.clone(), AttemptToken(1)).unwrap();
    assert_eq!(view.components.len(), 3);
    assert_eq!(view.components[0].name, "DXVK");
    assert_eq!(view.components[0].value, "2.7.1");
    assert_eq!(view.components[1].value, "Not available");
    assert!(
        view.components[1]
            .detail
            .facts
            .join("\n")
            .contains("does not mean it is missing or broken")
    );
    let row = view
        .settings
        .iter()
        .find(|s| s.title == "DXVK · Selected runner: 2.7.1")
        .unwrap();
    assert_eq!(row.current, "2.7.1");
    assert!(row.is_diagnostic());
    assert_eq!(row.state, FindingState::Observed);
    assert_eq!(row.priority, FindingPriority::None);
    assert!(row.change(false).is_none() && row.preview.is_none());
    for source in [
        "runner.dxvk_version",
        "runner.vkd3d_version",
        "runner.nvapi_version",
    ] {
        report.evidence.coverage.push(Gap {
            area: Area::Runner,
            source: source.into(),
            issue: CollectionIssue::Missing,
        });
    }
    let missing = ReportView::project(report.clone(), AttemptToken(3)).unwrap();
    let graphics = missing
        .groups
        .iter()
        .find(|g| g.area == crate::SetupArea::Graphics)
        .unwrap();
    assert_eq!(
        graphics
            .gaps
            .iter()
            .filter(|g| g.source.starts_with("runner."))
            .count(),
        3
    );
    report.status = AnalysisStatus::Aborted;
    report.guard.state = gsa_collect::guard::GuardState::Aborted;
    let view = ReportView::project(report.clone(), AttemptToken(2)).unwrap();
    assert_eq!(
        view.settings
            .iter()
            .find(|s| s.title == "DXVK · Selected runner: 2.7.1")
            .unwrap()
            .state,
        FindingState::Withheld
    );
    report.runner.execution = Some(Execution {
        platform: LaunchPlatform::NativeLinux,
        ..Default::default()
    });
    let native = ReportView::project(report, AttemptToken(4)).unwrap();
    assert!(native.components.is_empty());
}

#[test]
fn session_component_comparisons_are_neutral_scoped_and_do_not_approve_advice() {
    use gsa_collect::collection::session_log::{Component as LogComponent, ComponentKind};
    let mut report = crate::pacing_example();
    report.inspection.session_log = Some(
        session_log::parse(
            include_bytes!("../../../../tests/fixtures/proton-session.txt"),
            730,
            "a".repeat(64),
            None,
        )
        .unwrap(),
    );
    report.assessment.advice_context = gsa_advice::test_fixtures::advice_report_fixture(730, false)
        .assessment
        .advice_context;
    report.runner.components = vec![
        graphics::parse(
            format!(" {REV} dxvk (v3.1.1)\n").as_bytes(),
            Component::Dxvk,
        )
        .unwrap(),
        graphics::parse(
            format!(" {REV} vkd3d-proton\n").as_bytes(),
            Component::Vkd3dProton,
        )
        .unwrap(),
        graphics::parse(
            format!(" {REV} dxvk-nvapi (v0.9.3)\n").as_bytes(),
            Component::DxvkNvapi,
        )
        .unwrap(),
    ];
    let before = serde_json::to_value(gsa_advice::advice::assess(&report, false).unwrap()).unwrap();
    for (kind, component, label, expected) in [
        (
            ComponentKind::Dxvk,
            Component::Dxvk,
            "v3.1.1",
            "Release label matches",
        ),
        (
            ComponentKind::Dxvk,
            Component::Dxvk,
            "v3.0.1",
            "Release label differs",
        ),
        (
            ComponentKind::Dxvk,
            Component::Dxvk,
            "v3.1.1-42-g0123456789abcde-pcos",
            "Revision prefix matches",
        ),
        (
            ComponentKind::Dxvk,
            Component::Dxvk,
            "v3.1.1-42-gabcdef012345678",
            "Revision prefix differs",
        ),
        (
            ComponentKind::Vkd3dProton,
            Component::Vkd3dProton,
            "0123456789abcde+",
            "Revision prefix matches",
        ),
        (
            ComponentKind::Vkd3dProton,
            Component::Vkd3dProton,
            "abcdef012345678",
            "Revision prefix differs",
        ),
        (
            ComponentKind::DxvkNvapi,
            Component::DxvkNvapi,
            "cachyos-11.0-20261015-slr+",
            "Runner label only",
        ),
    ] {
        report.inspection.session_log.as_mut().unwrap().components = vec![LogComponent {
            component: kind,
            label: label.into(),
        }];
        let context = graphics::session_component(&report, component).unwrap();
        assert_eq!(context.value, label);
        assert_eq!(context.comparison, expected);
        assert!(context.facts.join("\n").contains("not DLL hashes"));
        assert_eq!(
            before,
            serde_json::to_value(gsa_advice::advice::assess(&report, false).unwrap()).unwrap()
        );
        let text = presentation::text(&report);
        assert!(text.contains(label) && text.contains(expected));
        let view = crate::ReportView::project(report.clone(), crate::AttemptToken(8)).unwrap();
        let tile = view
            .components
            .iter()
            .find(|c| c.name == component.label())
            .unwrap();
        assert_eq!(tile.session.as_ref().unwrap().comparison, expected);
        assert!(tile.detail.facts.iter().any(|f| f.contains(label)));
    }
    report.inspection.session_log.as_mut().unwrap().components = vec![
        LogComponent {
            component: ComponentKind::Dxvk,
            label: "v3.1.1".into(),
        },
        LogComponent {
            component: ComponentKind::Dxvk,
            label: "v2.7.1".into(),
        },
    ];
    assert_eq!(
        graphics::session_component(&report, Component::Dxvk)
            .unwrap()
            .comparison,
        "Multiple session labels"
    );
    assert_eq!(
        graphics::session_component(&report, Component::Vkd3dProton)
            .unwrap()
            .comparison,
        "Not reported in this log"
    );
    report
        .inspection
        .session_log
        .as_mut()
        .unwrap()
        .components
        .truncate(1);
    report.runner.components[0].checkout = Checkout::Uninitialized;
    assert_eq!(
        graphics::session_component(&report, Component::Dxvk)
            .unwrap()
            .comparison,
        "Runner build unavailable"
    );
    report.runner.components[0].checkout = Checkout::Recorded;
    report.runner.components[0]
        .tag
        .as_mut()
        .unwrap()
        .commits_after_tag = Some(3);
    assert_eq!(
        graphics::session_component(&report, Component::Dxvk)
            .unwrap()
            .comparison,
        "Version labels not comparable"
    );
    report.inspection.session_log.as_mut().unwrap().app_id = 42;
    assert!(graphics::session_component(&report, Component::Dxvk).is_none());
    report.inspection.session_log.as_mut().unwrap().app_id = 730;
    report.guard.state = gsa_collect::guard::GuardState::Aborted;
    assert!(graphics::session_component(&report, Component::Dxvk).is_none());
    report.guard.state = gsa_collect::guard::GuardState::Completed;
    report.inspection.session_log.as_mut().unwrap().sha256 = "invalid".into();
    assert!(graphics::session_component(&report, Component::Dxvk).is_none());
}
