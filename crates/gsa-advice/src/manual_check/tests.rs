use super::*;
use gsa_core::{launch, versions::Revision};

#[path = "resolution_tests.rs"]
mod resolution;
#[path = "saved_frame_generation_tests.rs"]
mod saved_frame_generation;

// Hypothetical review records exist only in tests. They do not approve actual source claims.
fn hypothetical_catalog() -> Catalog {
    let mut catalog = Catalog::builtin().unwrap();
    catalog.rules.retain(|r| r.evaluator == Evaluator::Setting);
    for rule in &mut catalog.rules {
        rule.review = Some(Review {
            reviewer: "synthetic-fixture-only".to_owned(),
            date: "2026-10-31".to_owned(),
            source_revisions: rule
                .sources
                .iter()
                .map(|id| {
                    let source = catalog.sources.iter().find(|s| &s.id == id).unwrap();
                    (
                        id.clone(),
                        Revision::try_from(source.revision.clone()).unwrap(),
                    )
                })
                .collect(),
            frame_generation_variants: vec![FrameGeneration::Dlss],
        });
    }
    catalog.validate().unwrap();
    catalog
}

fn combination() -> LaunchProfile {
    let catalog = Catalog::builtin().unwrap();
    let revision = |id| {
        Revision::try_from(
            catalog
                .sources
                .iter()
                .find(|s| s.id == id)
                .unwrap()
                .revision
                .clone(),
        )
        .unwrap()
    };
    let mut profile = launch::parse("PROTON_VKD3D_LOWLATENCY=1 %command%", &[]);
    profile.runner = ComponentIdentity {
        family: ComponentFamily::CachyosProton,
        revision: Some(revision("S002")),
        origin: Origin::Manual,
        ..Default::default()
    };
    profile.vkd3d = ComponentIdentity {
        family: ComponentFamily::Vkd3dLowLatency,
        revision: Some(revision("S003")),
        origin: Origin::Manual,
        ..Default::default()
    };
    profile.features.graphics_api = Fact::manual(Some(GraphicsApi::D3d12), FactKind::Configured);
    profile.features.frame_generation =
        Fact::manual(Some(FrameGeneration::Dlss), FactKind::Configured);
    profile.features.low_latency_component = Fact::manual(Some(true), FactKind::Included);
    profile.features.low_latency_integration = Fact::manual(Some(true), FactKind::Included);
    profile.system.gpu_vendor = Fact::manual(Some(GpuVendor::Nvidia), FactKind::Included);
    profile
}

fn selected(profile: &LaunchProfile, catalog: &Catalog) -> SettingReport {
    assess_rule(profile, catalog, &catalog.rules[1])
}

#[test]
fn space_marine_motivated_scenarios_keep_unknowns_unknown() {
    #[derive(serde::Deserialize)]
    struct Scenario {
        name: String,
        component_revision: Option<String>,
        frame_generation: Option<FrameGeneration>,
        expected: Assessment,
    }
    let scenarios: Vec<Scenario> = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/phase1/combinations.json"
    ))
    .unwrap();
    let catalog = hypothetical_catalog();
    for scenario in scenarios {
        let mut profile = combination();
        profile.vkd3d.revision = scenario
            .component_revision
            .map(|r| Revision::try_from(r).unwrap());
        profile.features.frame_generation =
            Fact::manual(scenario.frame_generation, FactKind::Configured);
        let result = selected(&profile, &catalog);
        assert_eq!(result.assessment, scenario.expected, "{}", scenario.name);
        if result.assessment == Assessment::PossibleConflict {
            assert_eq!(result.recommendation, Recommendation::ReviewManualDisable);
        } else {
            assert_eq!(result.recommendation, Recommendation::InsufficientBasis);
        }
    }
}

#[test]
fn production_drafts_never_recommend_even_with_complete_inputs() {
    let catalog = Catalog::builtin().unwrap();
    let profile = combination();
    for rule in catalog.rules.iter().filter(|r| r.review.is_none()) {
        let result = assess_rule(&profile, &catalog, rule);
        assert_eq!(result.review_status, ReviewStatus::Draft);
        assert_eq!(result.reasons, [Reason::RuleUnreviewed]);
        assert_eq!(result.recommendation, Recommendation::InsufficientBasis);
        assert_eq!(result.documented_default, None);
    }
    assert_eq!(profile.features.observed_low_latency.value, None);
    for result in assess_settings(&profile, &catalog)
        .into_iter()
        .filter(|r| r.review_status == ReviewStatus::Draft)
    {
        assert_eq!(result.recommendation, Recommendation::InsufficientBasis);
        let resolution = result.resolution.unwrap();
        assert_eq!(resolution.outcome, ResolutionOutcome::NotActionable);
        assert_eq!(resolution.candidate, Recommendation::InsufficientBasis);
        assert_eq!(resolution.evidence_rank, None);
    }
}

#[test]
fn component_presence_is_not_requested_selection_or_runtime_use() {
    let catalog = hypothetical_catalog();
    for presence in [None, Some(false)] {
        let mut profile = combination();
        profile.features.low_latency_component.value = presence;
        let result = selected(&profile, &catalog);
        assert_eq!(result.assessment, Assessment::Unclear);
        assert_eq!(result.recommendation, Recommendation::InsufficientBasis);
    }
}

#[test]
fn forks_revisions_integration_and_dynamic_launches_bound_rules() {
    let catalog = hypothetical_catalog();
    let mut variations = vec![combination(); 5];
    variations[0].runner.family = ComponentFamily::ValveProton;
    variations[1].vkd3d.revision = Some(Revision::try_from("a".repeat(40)).unwrap());
    variations[2].features.low_latency_integration.value = None;
    variations[3].features.low_latency_integration.value = Some(false);
    variations[4]
        .diagnostics
        .insert(Diagnostic::UnsupportedLaunchSyntax);
    for profile in variations {
        let result = selected(&profile, &catalog);
        assert_eq!(result.assessment, Assessment::Unclear);
        assert_eq!(result.recommendation, Recommendation::InsufficientBasis);
    }
}

#[test]
fn explicit_disabled_overrides_compat_flag_but_omission_is_not_disabled() {
    let explicit = launch::parse(
        "PROTON_USE_WINED3D=0 %command%",
        &["STEAM_COMPAT_CONFIG=wined3d".into()],
    );
    let value = configured(&explicit, SettingId::ProtonUseWined3d, true);
    assert_eq!(value.value, Some(SettingValue::Boolean(false)));
    assert_eq!(value.origin, Origin::LaunchOptions);
    let inherited = launch::parse("", &["STEAM_COMPAT_CONFIG=wined3d".into()]);
    assert_eq!(
        configured(&inherited, SettingId::ProtonUseWined3d, true).origin,
        Origin::CompatConfig
    );
    assert_eq!(
        configured(&LaunchProfile::default(), SettingId::ProtonUseWined3d, true).value,
        None
    );
}

#[test]
fn offsets_have_scoped_ranges_and_do_not_promise_an_optimum() {
    let catalog = hypothetical_catalog();
    for value in [-1, 0, 100, 500, 501] {
        let mut profile = combination();
        profile.features.frame_generation.value = Some(FrameGeneration::Disabled);
        profile.environment.insert(
            EnvironmentKey::LowLatencyOffset,
            Fact {
                value: Some(SettingValue::Integer(value)),
                origin: Origin::Environment,
                kind: FactKind::Configured,
            },
        );
        let result = assess_rule(&profile, &catalog, &catalog.rules[2]);
        assert_eq!(result.documented_default, Some(SettingValue::Integer(100)));
        if (0..=500).contains(&value) {
            assert_eq!(result.recommendation, Recommendation::KeepConfigured);
        } else {
            assert_eq!(result.recommendation, Recommendation::InsufficientBasis);
            assert_eq!(result.reasons, [Reason::OffsetRange]);
        }
    }
}

#[test]
fn review_records_must_cover_all_rule_sources() {
    let mut catalog = hypothetical_catalog();
    catalog.rules[1]
        .review
        .as_mut()
        .unwrap()
        .source_revisions
        .remove("S003");
    assert!(catalog.validate().is_err());
}

#[test]
fn source_revision_changes_invalidate_previous_reviews() {
    let mut catalog = hypothetical_catalog();
    let source = catalog.sources.iter_mut().find(|s| s.id == "S003").unwrap();
    source.url = source.url.replace(&source.revision, &"a".repeat(40));
    source.revision = "a".repeat(40);
    assert!(catalog.validate().is_err());
}

#[test]
fn gpu_prerequisites_do_not_assume_nvidia_or_extend_to_intel() {
    let catalog = hypothetical_catalog();
    for vendor in [GpuVendor::Nvidia, GpuVendor::Amd] {
        let mut profile = combination();
        profile.system.gpu_vendor.value = Some(vendor);
        assert_eq!(
            selected(&profile, &catalog).assessment,
            Assessment::PossibleConflict
        );
    }
    for vendor in [None, Some(GpuVendor::Intel), Some(GpuVendor::Other)] {
        let mut profile = combination();
        profile.system.gpu_vendor.value = vendor;
        let result = selected(&profile, &catalog);
        assert_eq!(result.assessment, Assessment::Unclear);
        assert_eq!(result.recommendation, Recommendation::InsufficientBasis);
    }
}
