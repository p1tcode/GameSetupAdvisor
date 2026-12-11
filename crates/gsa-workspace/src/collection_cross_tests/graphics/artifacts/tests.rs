use crate::collection_cross_tests::*;
use crate::{
    collection::{
        graphics::{Checkout, Metadata},
        graphics_config, pacing,
    },
    inspection::{Digest, FileIssue},
    model::{EnvironmentKey, SettingValue},
    workspace::{AttemptToken, FindingPriority, FindingState, ReportView},
};
use gsa_collect::catalog::Catalog;
use gsa_collect::collection::{graphics::artifacts::*, graphics::*};
use gsa_collect::inspection::{Architecture, PeFormat};

pub(crate) fn example() -> AutomaticReport {
    let mut report = gsa_advice::test_fixtures::low_latency_example();
    let template = report.inspection.binaries[0].clone();
    let catalog = Catalog::builtin().unwrap();
    report.inspection.binaries.clear();
    report.runner.components.clear();
    for group in &catalog.runner_artifacts[0].components {
        report.runner.components.push(Metadata {
            component: group.component,
            revision: group.revision.clone(),
            tag: None,
            checkout: Checkout::Recorded,
        });
        for file in &group.files {
            let mut binary = template.clone();
            binary.role = role(group.component).into();
            binary.result.slot = report.inspection.binaries.len() as u32 + 1;
            binary.result.identity.as_mut().unwrap().size = file.size;
            binary.result.sha256 = Some(file.sha256.clone());
            let evidence = binary.result.evidence.as_mut().unwrap();
            evidence.architecture = file.architecture;
            evidence.format = if file.architecture == Architecture::X86 {
                PeFormat::Pe32
            } else {
                PeFormat::Pe32Plus
            };
            report.inspection.binaries.push(binary);
        }
    }
    report
        .launch
        .facts
        .environment
        .get_mut(&EnvironmentKey::Vkd3dLowLatency)
        .unwrap()
        .value = Some(SettingValue::Boolean(false));
    report
}

#[test]
fn exact_artifacts_are_distinct_from_reported_and_loaded_versions() {
    let mut report = example();
    let original = serde_json::to_vec(&report).unwrap();
    for component in [
        Component::Dxvk,
        Component::Vkd3dProton,
        Component::DxvkNvapi,
    ] {
        let identity = identify(&report, component);
        assert!(identity.complete_revision.is_some());
        assert!(identity.summary.ends_with("reference DLLs matched"));
        let facts = identity.facts.join("\n");
        assert!(facts.contains("Official archive:"));
        assert!(facts.contains("not proof of the selected renderer"));
        assert!(!facts.contains("PRIVATE"));
    }
    let view = ReportView::project(report.clone(), AttemptToken(216)).unwrap();
    assert_eq!(view.components.len(), 3);
    assert_eq!(
        view.components[0].file_identity,
        "8 of 8 reference DLLs matched"
    );
    assert_eq!(
        view.components[1].file_identity,
        "4 of 4 reference DLLs matched"
    );
    assert_eq!(
        view.components[2].file_identity,
        "2 of 2 reference DLLs matched"
    );
    assert!(crate::report_text(&report).contains("8 of 8 reference DLLs matched"));
    assert_eq!(serde_json::to_vec(&report).unwrap(), original);
    report.runner.components[0].revision = Revision::try_from("1".repeat(40)).unwrap();
    let identity = identify(&report, Component::Dxvk);
    assert!(identity.complete_revision.is_some());
    assert!(
        identity
            .facts
            .join("\n")
            .contains("version-file revision differs")
    );
    // Matching bytes stand independently from the runner's entry script/label.
    report.launch.facts.runner_script = None;
    report.runner.components.clear();
    assert!(
        identify(&report, Component::Vkd3dProton)
            .complete_revision
            .is_some()
    );
}

#[test]
fn partial_unknown_duplicate_and_interrupted_evidence_never_verifies_a_bundle() {
    for case in 0..13 {
        let mut report = example();
        let binary = report
            .inspection
            .binaries
            .iter_mut()
            .find(|b| b.role == role(Component::Vkd3dProton))
            .unwrap();
        match case {
            0 => {
                binary.result.sha256 = Some(
                    serde_json::from_value::<Digest>(serde_json::json!("f".repeat(64))).unwrap(),
                )
            }
            1 => binary.result.identity.as_mut().unwrap().size += 1,
            2 => binary.result.evidence.as_mut().unwrap().architecture = Architecture::Unknown,
            3 => binary.result.evidence.as_mut().unwrap().format = PeFormat::Pe32Plus,
            4 => binary.result.issue = Some(FileIssue::Changed),
            5 => binary.result.evidence = None,
            6 => binary.area = Area::Prefix,
            7 => binary.role = "low_latency_d3d12".into(),
            8 => {
                report.inspection.binaries.remove(8);
            }
            9 => {
                let mut duplicate = binary.clone();
                duplicate.result.slot = 999;
                report.inspection.binaries.push(duplicate);
            }
            10 => {
                let duplicate = binary.clone();
                report.inspection.binaries.push(duplicate);
            }
            11 => report.guard.state = GuardState::Aborted,
            12 => report.status = AnalysisStatus::Aborted,
            _ => unreachable!(),
        }
        assert!(
            identify(&report, Component::Vkd3dProton)
                .complete_revision
                .is_none(),
            "case {case}"
        );
        assert!(
            !gsa_collect::collection::renderer::verified_standard_vkd3d_request(&report),
            "case {case}"
        );
    }
    let mut report = example();
    report
        .inspection
        .binaries
        .retain(|b| b.role != role(Component::Dxvk) || b.result.slot % 2 == 0);
    let partial = identify(&report, Component::Dxvk);
    assert_eq!(partial.summary, "4 of 8 reference DLLs matched");
    assert!(partial.complete_revision.is_none());
    assert!(
        partial
            .facts
            .join("\n")
            .contains("Unmatched or uninspected members stay unverified")
    );
}

#[test]
fn catalog_rejects_incomplete_ambiguous_or_misattributed_reference_sets() {
    for case in 0..7 {
        let mut catalog = Catalog::builtin().unwrap();
        let group = &mut catalog.runner_artifacts[0].components[0];
        match case {
            0 => {
                group.files.pop();
            }
            1 => group.files[0].size = 0,
            2 => group.files[0].architecture = Architecture::X86_64,
            3 => group.files[0].relative = "files/lib/wine/dxvk/../PRIVATE.dll".into(),
            4 => group.source = "S001".into(),
            5 => group.files[0] = group.files[1].clone(),
            6 => {
                let duplicate = group.clone();
                catalog.runner_artifacts[0].components.push(duplicate);
            }
            _ => unreachable!(),
        }
        assert!(catalog.validate().is_err(), "case {case}");
    }
}

fn cache_report() -> AutomaticReport {
    let mut report = example();
    report.assessment.advice_context = Some(gsa_advice::advice::Context::default());
    graphics_config::record(
        &mut report.configuration.graphics,
        "VKD3D_SHADER_CACHE_PATH",
        "0",
        "steam.launch_options",
        pacing::Selection::Configured,
    );
    report
}

#[test]
fn reviewed_cache_guidance_accepts_only_the_explicit_verified_standard_path() {
    let mut report = cache_report();
    let assess = |report: &AutomaticReport| {
        gsa_advice::advice::assess(report, false)
            .unwrap()
            .findings
            .into_iter()
            .find(|f| f.rule_id == "graphics.vkd3d_shader_cache")
    };
    let finding = assess(&report).unwrap();
    assert!(finding.action.is_some());
    assert!(
        finding
            .basis
            .join("\n")
            .contains("PROTON_VKD3D_LOWLATENCY=0")
    );
    assert!(finding.sources.iter().any(|s| s == "K004"));
    report.assessment.advice = Some(gsa_advice::advice::assess(&report, false).unwrap());
    let view = ReportView::project(report, AttemptToken(217)).unwrap();
    let row = view
        .settings
        .iter()
        .find(|s| {
            s.control
                .as_ref()
                .is_some_and(|c| c.name == "VKD3D_SHADER_CACHE_PATH")
        })
        .unwrap();
    assert_eq!(row.state, FindingState::Conditional);
    assert_eq!(row.priority, FindingPriority::Medium);
    assert!(
        row.card_summary(false)
            .action
            .unwrap()
            .contains("if disabling this cache was unintended")
    );
    for case in 0..9 {
        let mut report = cache_report();
        match case {
            0 => {
                report
                    .launch
                    .facts
                    .environment
                    .remove(&EnvironmentKey::Vkd3dLowLatency);
            }
            1 => {
                report
                    .launch
                    .facts
                    .environment
                    .get_mut(&EnvironmentKey::Vkd3dLowLatency)
                    .unwrap()
                    .value = Some(SettingValue::Boolean(true))
            }
            2 => {
                report
                    .launch
                    .facts
                    .environment
                    .get_mut(&EnvironmentKey::Vkd3dLowLatency)
                    .unwrap()
                    .value = Some(SettingValue::Unknown)
            }
            3 => {
                report
                    .launch
                    .setting_sources
                    .remove(&EnvironmentKey::Vkd3dLowLatency);
            }
            4 => report.launch.facts.runner_script = None,
            5 => {
                report.inspection.binaries.remove(8);
            }
            6 | 7 => {
                report.launch.facts.environment.insert(
                    EnvironmentKey::UseWined3d,
                    gsa_core::model::Fact {
                        value: Some(if case == 6 {
                            SettingValue::Boolean(true)
                        } else {
                            SettingValue::Unknown
                        }),
                        origin: gsa_core::model::Origin::LauncherConfig,
                        kind: gsa_core::model::FactKind::Configured,
                    },
                );
                report
                    .launch
                    .setting_sources
                    .insert(EnvironmentKey::UseWined3d, "steam.launch_options".into());
            }
            8 => report.guard.state = GuardState::Aborted,
            _ => unreachable!(),
        }
        assert!(
            assess(&report).is_none_or(|f| f.action.is_none()),
            "case {case}"
        );
    }
}
