use crate::{
    advice::{Operation, Status},
    collection::{AutomaticReport, ChainStatus, LaunchPlatform},
    model::{EnvironmentKey, GraphicsApi, SettingValue},
    workspace::{AttemptToken, FindingPriority, ReportView},
};
use gsa_collect::collection::{
    graphics_config::*,
    pacing::{Origin, Selection},
};

pub fn example() -> AutomaticReport {
    let mut report = crate::collection_cross_tests::low_latency::tests::example();
    report.assessment.advice_context = Some(gsa_advice::advice::Context::default());
    record(
        &mut report.configuration.graphics,
        "VKD3D_SHADER_CACHE_PATH",
        "0",
        "steam.launch_options",
        Selection::Configured,
    );
    report.assessment.advice = Some(gsa_advice::advice::assess(&report, false).unwrap());
    report
}

#[test]
fn cache_restoration_has_exact_removal_conditions_and_undo() {
    let report = example();
    let finding = report
        .assessment
        .advice
        .as_ref()
        .unwrap()
        .findings
        .iter()
        .find(|f| f.rule_id == "graphics.vkd3d_shader_cache")
        .unwrap();
    assert_eq!(finding.status, Status::Conditional);
    assert!(finding.review.is_some());
    let action = finding.action.as_ref().unwrap();
    assert_eq!(action.operation, Operation::RemoveDeclaration);
    assert_eq!(action.target, "VKD3D_SHADER_CACHE_PATH");
    assert!(action.value.is_none());
    assert!(action.instruction.contains("do not replace it with 1"));
    assert!(
        action
            .conditions
            .iter()
            .any(|s| s.contains("pipeline-library"))
    );
    assert!(
        action
            .rollback
            .as_ref()
            .unwrap()
            .contains("VKD3D_SHADER_CACHE_PATH=0")
    );
    let cli = crate::report_text(&report);
    assert!(cli.contains("VKD3D_SHADER_CACHE_PATH=0"));
    let view = ReportView::project(report, AttemptToken(180)).unwrap();
    let rows: Vec<_> = view
        .settings
        .iter()
        .filter(|r| {
            r.control
                .as_ref()
                .is_some_and(|c| c.name == "VKD3D_SHADER_CACHE_PATH")
        })
        .collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].priority, FindingPriority::Medium);
    let summary = rows[0].card_summary(false);
    assert_eq!(summary.title, "VKD3D_SHADER_CACHE_PATH=0");
    assert!(
        summary
            .action
            .unwrap()
            .contains("if disabling this cache was unintended")
    );
    assert_eq!(summary.status, "Check before changing");
}

#[test]
fn unverified_components_and_intentional_or_unresolved_cache_setups_withhold_advice() {
    for case in 0..13 {
        let mut report = example();
        match case {
            0 => report.inspection.binaries.clear(),
            1 => report.launch.facts.runner_script = None,
            2 => {
                report
                    .launch
                    .facts
                    .environment
                    .get_mut(&EnvironmentKey::Vkd3dLowLatency)
                    .unwrap()
                    .value = Some(SettingValue::Boolean(false))
            }
            3 => report.configuration.graphics[0].origin = Some(Origin::HeroicGlobal),
            4 => report
                .configuration
                .graphics
                .push(report.configuration.graphics[0].clone()),
            5 => report.configuration.graphics[0].selection = Selection::Disabled,
            6 => report.configuration.graphics[0].value = Some("<private path>".into()),
            7 => report.runner.execution.as_mut().unwrap().platform = LaunchPlatform::NativeLinux,
            8 => report.launch.facts.features.graphics_api.value = Some(GraphicsApi::D3d11),
            9 => report.launch.chain.status = ChainStatus::Unsupported,
            10 => report.guard.state = gsa_collect::guard::GuardState::Aborted,
            11 => {
                report
                    .assessment
                    .advice_context
                    .as_mut()
                    .unwrap()
                    .environment
                    .insert(
                        "VKD3D_CONFIG".into(),
                        gsa_advice::advice::parse(
                            "VKD3D_CONFIG",
                            "pipeline_library_app_cache",
                            "steam.launch_options",
                        )
                        .unwrap(),
                    );
            }
            _ => report.launch.facts.bundled_low_latency = None,
        }
        let advice = gsa_advice::advice::assess(&report, false).unwrap();
        assert!(
            !advice
                .findings
                .iter()
                .any(|f| f.rule_id == "graphics.vkd3d_shader_cache" && f.action.is_some()),
            "case {case}"
        );
    }
}

#[test]
fn cache_paths_are_redacted_and_never_compared_as_identical() {
    let mut report = example();
    report.configuration.graphics.clear();
    for raw in ["/home/PRIVATE/cache", "relative-private", "$(PRIVATE)", "1"] {
        assert_eq!(
            literal(Key::Vkd3dCache, raw).as_deref(),
            Some("<private path>")
        );
    }
    for (raw, source) in [
        ("/home/PRIVATE_ONE/cache", "steam.launch_options"),
        ("/home/PRIVATE_TWO/cache", "goverlay.selected_config"),
    ] {
        record(
            &mut report.configuration.graphics,
            "VKD3D_SHADER_CACHE_PATH",
            raw,
            source,
            Selection::Configured,
        );
    }
    report.assessment.advice = Some(gsa_advice::advice::assess(&report, false).unwrap());
    assert!(!serde_json::to_string(&report).unwrap().contains("PRIVATE"));
    let values = settings(&report);
    assert_eq!(values.len(), 1);
    assert!(!values[0].resolved);
    assert!(values[0].note.contains("comparison unavailable"));
    let view = ReportView::project(report, AttemptToken(181)).unwrap();
    let row = view
        .settings
        .iter()
        .find(|r| {
            r.control
                .as_ref()
                .is_some_and(|c| c.name == "VKD3D_SHADER_CACHE_PATH")
        })
        .unwrap();
    let summary = row.card_summary(false);
    assert_eq!(summary.title, "VKD3D_SHADER_CACHE_PATH");
    assert_eq!(
        summary.value.as_deref(),
        Some("Custom cache path · private")
    );
    assert!(summary.action.is_none());
    assert_eq!(row.priority, FindingPriority::None);
}
