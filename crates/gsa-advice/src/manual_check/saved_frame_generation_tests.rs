use super::*;

fn collected_basis() -> LaunchProfile {
    let reference = &Catalog::builtin().unwrap().runner_artifacts[0];
    let mut profile = LaunchProfile {
        runner_script: Some(ComponentIdentity {
            family: ComponentFamily::CachyosProton,
            revision: Some(reference.runner_revision.clone()),
            origin: Origin::RunnerMetadata,
            ..Default::default()
        }),
        bundled_low_latency: Some(ComponentIdentity {
            family: ComponentFamily::Vkd3dLowLatency,
            revision: Some(reference.component_revision.clone()),
            origin: Origin::BinaryInspection,
            ..Default::default()
        }),
        ..Default::default()
    };
    profile.features.saved_frame_generation_enabled = Some(Fact {
        value: Some(true),
        origin: Origin::GameConfig,
        kind: FactKind::Configured,
    });
    profile
}

#[test]
fn disputed_production_rule_never_advises_even_with_the_original_collected_evidence() {
    let catalog = Catalog::builtin().unwrap();
    for setting in [None, Some(false), Some(true)] {
        for integration in [None, Some(false), Some(true)] {
            let mut profile = collected_basis();
            profile.features.low_latency_integration.value = integration;
            if let Some(setting) = setting {
                profile.environment.insert(
                    EnvironmentKey::Vkd3dLowLatency,
                    Fact::manual(Some(SettingValue::Boolean(setting)), FactKind::Configured),
                );
            }
            let results = assess_settings(&profile, &catalog);
            assert!(
                results
                    .iter()
                    .all(|s| s.recommendation == Recommendation::InsufficientBasis)
            );
            let result = results
                .iter()
                .find(|s| s.rule_id.ends_with(".saved_frame_generation"))
                .unwrap();
            assert_eq!(result.rule_version, 2);
            assert_eq!(result.review_status, ReviewStatus::Draft);
            assert_eq!(result.reasons, [Reason::RuleUnreviewed]);
            assert!(result.review.is_none() && result.documented_default.is_none());
            let mut text = String::new();
            gsa_core::reports::action_text(&mut text, result, "");
            assert!(text.is_empty());
            assert_eq!(
                profile
                    .features
                    .saved_frame_generation_enabled
                    .as_ref()
                    .unwrap()
                    .value,
                Some(true)
            );
        }
    }
}

#[test]
fn candidate_cannot_replace_game_applicability_with_included_components_and_a_saved_flag() {
    let mut catalog = Catalog::builtin().unwrap();
    let rule = catalog
        .rules
        .iter_mut()
        .find(|r| r.evaluator == Evaluator::SavedFrameGenerationExclusion)
        .unwrap();
    // Synthetic review ONLY to exercise the missing-prerequisite gates. It does
    // not approve the source claim or establish actual game support.
    rule.review = Some(Review {
        reviewer: "synthetic-fixture-only".into(),
        date: "2026-11-01".into(),
        source_revisions: catalog
            .sources
            .iter()
            .filter(|s| rule.sources.contains(&s.id))
            .map(|s| {
                (
                    s.id.clone(),
                    Revision::try_from(s.revision.clone()).unwrap(),
                )
            })
            .collect(),
        frame_generation_variants: vec![],
    });
    catalog.validate().unwrap();
    for (api_value, integration, reason) in [
        (None, None, Reason::ApiUnknown),
        (
            Some(GraphicsApi::Vulkan),
            Some(true),
            Reason::ApiNotApplicable,
        ),
        (Some(GraphicsApi::D3d12), None, Reason::IntegrationUnknown),
        (
            Some(GraphicsApi::D3d12),
            Some(false),
            Reason::IntegrationAbsent,
        ),
    ] {
        let mut profile = collected_basis();
        profile.features.graphics_api.value = api_value;
        profile.features.low_latency_integration.value = integration;
        let results = assess_settings(&profile, &catalog);
        let result = results
            .iter()
            .find(|s| s.rule_id.ends_with(".saved_frame_generation"))
            .unwrap();
        assert_eq!(result.recommendation, Recommendation::InsufficientBasis);
        assert_eq!(result.reasons, [reason]);
    }
}

#[test]
fn interrupted_collection_withholds_otherwise_actionable_synthetic_advice() {
    let catalog = hypothetical_catalog();
    let mut profile = combination();
    profile.features.frame_generation.value = Some(FrameGeneration::Disabled);
    let mut results = assess_settings(&profile, &catalog);
    assert!(
        results
            .iter()
            .any(|r| r.recommendation != Recommendation::InsufficientBasis)
    );
    withhold_interrupted(&mut results);
    assert!(
        results
            .iter()
            .all(|r| r.recommendation == Recommendation::InsufficientBasis)
    );
    assert!(
        results
            .iter()
            .any(|r| r.reasons.contains(&Reason::CollectionInterrupted))
    );
}
