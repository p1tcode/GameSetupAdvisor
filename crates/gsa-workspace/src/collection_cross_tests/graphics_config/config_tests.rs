use crate::{
    collection::{AutomaticReport, ChainStatus},
    guard::GuardState,
    workspace::{AttemptToken, FindingPriority, FindingState, ReportView},
};
use gsa_collect::collection::{
    graphics_config::*,
    pacing::{Origin, Selection},
};

pub fn example() -> AutomaticReport {
    let mut report = gsa_advice::test_fixtures::advice_report_fixture(2183900, false);
    report.game.key = "steam-native-2183900-0123456789ab".into();
    report.launch.chain.status = ChainStatus::Supported;
    record(
        &mut report.configuration.graphics,
        "VKD3D_CONFIG",
        "descriptor_heap",
        "steam.launch_options",
        Selection::Configured,
    );
    report
        .assessment
        .advice_context
        .as_mut()
        .unwrap()
        .environment
        .insert(
            "VKD3D_CONFIG".into(),
            gsa_advice::advice::parse("VKD3D_CONFIG", "descriptor_heap", "steam.launch_options")
                .unwrap(),
        );
    report.assessment.advice = Some(gsa_advice::advice::assess(&report, false).unwrap());
    report
}

#[test]
fn tokens_are_bounded_and_different_features_are_not_conflated() {
    for (raw, normalized) in [
        ("descriptor_heap", "descriptor_heap"),
        ("no_upload_hvv", "no_upload_hvv"),
        (
            "no_upload_hvv,descriptor_heap,descriptor_heap",
            "descriptor_heap,no_upload_hvv",
        ),
        ("", ""),
    ] {
        assert_eq!(literal(Key::Vkd3dConfig, raw).as_deref(), Some(normalized));
        let parsed =
            gsa_advice::advice::parse("VKD3D_CONFIG", raw, "steam.launch_options").unwrap();
        if raw.is_empty() {
            assert!(matches!(parsed.value, gsa_advice::advice::Value::Unknown));
            continue;
        }
        let gsa_advice::advice::Value::Tokens(tokens) = parsed.value else {
            panic!()
        };
        assert_eq!(tokens.join(","), normalized);
    }
    for raw in [
        "descriptor_heap,secret",
        "/home/private",
        "descriptor_heap,",
        " descriptor_heap",
        "descriptor_heap\n",
        "descriptor_heap\0",
        &"descriptor_heap,".repeat(17),
    ] {
        assert!(literal(Key::Vkd3dConfig, raw).is_none());
        assert!(matches!(
            gsa_advice::advice::parse("VKD3D_CONFIG", raw, "steam.launch_options")
                .unwrap()
                .value,
            gsa_advice::advice::Value::Unknown
        ));
    }
    let report = example();
    let view = ReportView::project(report.clone(), AttemptToken(225)).unwrap();
    let rows: Vec<_> = view
        .settings
        .iter()
        .filter(|r| r.control.as_ref().is_some_and(|c| c.name == "VKD3D_CONFIG"))
        .collect();
    assert_eq!(rows.len(), 1);
    let row = rows[0];
    assert_eq!(row.state, FindingState::Observed);
    assert_eq!(row.priority, FindingPriority::None);
    assert!(row.change.is_none() && row.preview.is_none());
    let control = row.control.as_ref().unwrap();
    assert_eq!(control.assignment(), "VKD3D_CONFIG=descriptor_heap");
    assert!(control.description.contains("alternative way to track"));
    let detail = row.detail.facts.join("\n");
    assert!(detail.contains("C038") && detail.contains("background reports"));
    assert!(detail.contains("no applicable workaround established"));
    assert!(!row.title.contains("Upload heaps"));
    assert!(crate::report_text(&report).contains("VKD3D_CONFIG=descriptor_heap"));
}

#[test]
fn general_configuration_sources_gates_and_interrupted_advice_remain_distinct() {
    let mut report = example();
    report
        .assessment
        .advice_context
        .as_mut()
        .unwrap()
        .steam_app_id = Some(900000001);
    report.assessment.advice = Some(gsa_advice::advice::assess(&report, false).unwrap());
    record(
        &mut report.configuration.graphics,
        "VKD3D_CONFIG",
        "no_upload_hvv",
        "goverlay.selected_config",
        Selection::Configured,
    );
    let setting = settings(&report)
        .into_iter()
        .find(|s| s.key == Key::Vkd3dConfig)
        .unwrap();
    assert!(setting.resolved && setting.repeated && setting.different);
    assert_eq!(setting.value.as_deref(), Some("no_upload_hvv"));
    assert_eq!(setting.origin, Some(Origin::GoverlayConfig));
    report.configuration.graphics[1].selection = Selection::Disabled;
    let setting = settings(&report)
        .into_iter()
        .find(|s| s.key == Key::Vkd3dConfig)
        .unwrap();
    assert_eq!(setting.value.as_deref(), Some("descriptor_heap"));
    assert!(!setting.repeated);
    report.configuration.graphics[0].value = None;
    assert!(!settings(&report)[0].resolved);
    report.status = gsa_core::model::AnalysisStatus::Aborted;
    report.guard.state = GuardState::Aborted;
    let view = ReportView::project(report, AttemptToken(226)).unwrap();
    let row = view
        .settings
        .iter()
        .find(|r| r.control.as_ref().is_some_and(|c| c.name == "VKD3D_CONFIG"))
        .unwrap();
    assert_eq!(row.state, FindingState::Withheld);
    assert_eq!(row.priority, FindingPriority::None);
    assert!(row.change.is_none());
}

#[test]
fn old_captures_with_only_advice_context_keep_exact_variable_display() {
    let mut report = example();
    report.configuration.graphics.clear();
    let view = ReportView::project(report, AttemptToken(227)).unwrap();
    let row = view
        .settings
        .iter()
        .find(|r| r.control.as_ref().is_some_and(|c| c.name == "VKD3D_CONFIG"))
        .unwrap();
    assert_eq!(
        row.control.as_ref().unwrap().assignment(),
        "VKD3D_CONFIG=descriptor_heap"
    );
    assert!(
        row.control
            .as_ref()
            .unwrap()
            .description
            .contains("alternative way to track")
    );
    assert!(row.change.is_none());
}
