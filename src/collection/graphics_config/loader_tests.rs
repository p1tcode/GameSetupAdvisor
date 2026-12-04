use super::*;
use crate::{
    collection::{AutomaticReport, ChainStatus, InstallationKind},
    guard::GuardState,
    workspace::{AttemptToken, FindingPriority, FindingState, ReportView},
};

pub(crate) fn example() -> AutomaticReport {
    let mut report = super::tests::example();
    report.graphics_configuration.clear();
    record(
        &mut report.graphics_configuration,
        "VK_LOADER_DRIVERS_DISABLE",
        "*",
        "steam.launch_options",
        Selection::Configured,
    );
    report.advice = Some(crate::advice::assess(&report, false).unwrap());
    report
}

#[test]
fn filters_have_bounded_private_literals_and_preserve_exact_known_values() {
    for key in [Key::VulkanDisable, Key::VulkanSelect] {
        for raw in [
            "",
            "*",
            "*nvidia*",
            "*NVIDIA*,*radeon*",
            "intel_icd.x86_64.json",
            "*.json",
        ] {
            assert_eq!(literal(key, raw).as_deref(), Some(raw));
        }
        for raw in [
            "/home/PRIVATE/icd.json",
            "PRIVATE.json",
            "\n*",
            "*,",
            "*nvidia*;*radeon*",
            "*\0",
            &"*,".repeat(200),
        ] {
            assert!(literal(key, raw).is_none());
        }
    }
    for key in [
        Key::VulkanFiles,
        Key::VulkanLegacyFiles,
        Key::VulkanAddFiles,
    ] {
        assert_eq!(
            literal(key, "/home/PRIVATE/first.json:/home/SECRET/second.json").as_deref(),
            Some("<private path list>")
        );
        assert!(literal(key, "").is_none());
        assert!(literal(key, &"x".repeat(4097)).is_none());
        assert!(literal(key, "a\nb").is_none());
    }
}

#[test]
fn all_driver_exclusion_has_a_precise_conditional_action_and_undo() {
    let report = example();
    let finding = report
        .advice
        .as_ref()
        .unwrap()
        .findings
        .iter()
        .find(|f| f.rule_id == "graphics.vulkan_driver_filter")
        .unwrap();
    assert_eq!(finding.status, crate::advice::Status::Conditional);
    let action = finding.action.as_ref().unwrap();
    assert_eq!(action.target, "VK_LOADER_DRIVERS_DISABLE");
    assert_eq!(
        action.operation,
        crate::advice::Operation::RemoveDeclaration
    );
    assert!(
        action
            .instruction
            .contains("if disabling every Vulkan driver was unintended")
    );
    assert!(action.conditions.join("\n").contains("1.3.234"));
    assert!(action.rollback.as_ref().unwrap().contains("value *"));
    let view = ReportView::project(report.clone(), AttemptToken(220)).unwrap();
    let rows: Vec<_> = view
        .settings
        .iter()
        .filter(|s| {
            s.control
                .as_ref()
                .is_some_and(|c| c.name == "VK_LOADER_DRIVERS_DISABLE")
        })
        .collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].state, FindingState::Conditional);
    assert_eq!(rows[0].priority, FindingPriority::Medium);
    let card = rows[0].card_summary(false);
    assert_eq!(card.title, "VK_LOADER_DRIVERS_DISABLE=*");
    assert!(
        card.action
            .unwrap()
            .contains("if disabling all drivers was unintended")
    );
    assert!(crate::collection::text(&report).contains("Remove only VK_LOADER_DRIVERS_DISABLE='*'"));
}

#[test]
fn select_exceptions_unknowns_and_unresolved_sources_withhold_removal() {
    for case in 0..15 {
        let mut report = example();
        match case {
            0..=3 => record(
                &mut report.graphics_configuration,
                "VK_LOADER_DRIVERS_SELECT",
                ["*nvidia*", "*", "PRIVATE.json", ""][case],
                "steam.launch_options",
                Selection::Configured,
            ),
            4 => report.graphics_configuration[0].value = Some("*nvidia*".into()),
            5 => {
                let duplicate = report.graphics_configuration[0].clone();
                report.graphics_configuration.push(duplicate);
            }
            6 => report.graphics_configuration[0].selection = Selection::Disabled,
            7 => report.graphics_configuration[0].selection = Selection::Candidate,
            8 => report.graphics_configuration[0].origin = None,
            9 => report.graphics_configuration[0].issue = Some(CollectionIssue::Limit),
            10 => report.guard.state = GuardState::Aborted,
            11 => report.integration.installation = InstallationKind::Flatpak,
            12 => report.system.gpus.clear(),
            13 => report.launch_chain.status = ChainStatus::Unsupported,
            14 => {
                report.graphics_configuration[0].origin = Some(Origin::GoverlayConfig);
                report.goverlay_profiles[0].scope =
                    crate::collection::environment::GoverlayScope::Global;
            }
            _ => unreachable!(),
        }
        let advice = crate::advice::assess(&report, false).unwrap();
        assert!(
            !advice
                .findings
                .iter()
                .any(|f| f.rule_id == "graphics.vulkan_driver_filter" && f.action.is_some()),
            "case {case}"
        );
    }
    let mut report = example();
    record(
        &mut report.graphics_configuration,
        "VK_LOADER_DRIVERS_SELECT",
        "*nvidia*",
        "goverlay.selected_config",
        Selection::Disabled,
    );
    assert!(
        crate::advice::assess(&report, false)
            .unwrap()
            .findings
            .iter()
            .any(|f| f.rule_id == "graphics.vulkan_driver_filter" && f.action.is_some())
    );
}

#[test]
fn driver_lists_explain_precedence_without_disclosing_or_equating_paths() {
    let mut report = example();
    report.graphics_configuration.clear();
    for key in ["VK_DRIVER_FILES", "VK_ICD_FILENAMES", "VK_ADD_DRIVER_FILES"] {
        record(
            &mut report.graphics_configuration,
            key,
            "/home/PRIVATE/driver.json",
            "steam.launch_options",
            Selection::Configured,
        );
    }
    let projected = settings(&report);
    assert_eq!(
        projected
            .iter()
            .find(|s| s.key == Key::VulkanLegacyFiles)
            .unwrap()
            .note,
        "Ignored when VK_DRIVER_FILES is set"
    );
    assert_eq!(
        projected
            .iter()
            .find(|s| s.key == Key::VulkanAddFiles)
            .unwrap()
            .note,
        "Ignored when a driver-file override is set"
    );
    assert!(!serde_json::to_string(&report).unwrap().contains("PRIVATE"));
    record(
        &mut report.graphics_configuration,
        "VK_DRIVER_FILES",
        "/home/SECRET/other.json",
        "goverlay.selected_config",
        Selection::Configured,
    );
    let projected = settings(&report);
    let repeated = projected
        .iter()
        .find(|s| s.key == Key::VulkanFiles)
        .unwrap();
    assert!(!repeated.resolved);
    assert!(repeated.note.contains("comparison unavailable"));
    assert!(!repeated.facts.join("\n").contains("same saved value"));
    report.advice = Some(crate::advice::assess(&report, false).unwrap());
    let view = ReportView::project(report, AttemptToken(221)).unwrap();
    let text = view
        .settings
        .iter()
        .map(|s| s.detail.facts.join("\n"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!text.contains("SECRET") && !text.contains("PRIVATE"));
    assert!(
        view.settings
            .iter()
            .filter(|s| s
                .control
                .as_ref()
                .is_some_and(|c| c.name == "VK_DRIVER_FILES"))
            .all(|s| s.change.is_none())
    );
}
