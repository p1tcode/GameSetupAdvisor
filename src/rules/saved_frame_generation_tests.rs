use super::*;

fn basis() -> LaunchProfile {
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

fn result(profile: &LaunchProfile) -> SettingReport {
    assess_settings(profile, &Catalog::builtin().unwrap())
        .into_iter()
        .find(|s| s.rule_id.ends_with(".saved_frame_generation"))
        .unwrap()
}

#[test]
fn approved_exclusion_produces_concrete_advice_from_saved_facts_without_gpu_or_variant_guessing() {
    for (setting, expected) in [
        (None, Recommendation::KeepDefault),
        (Some(false), Recommendation::KeepConfigured),
        (Some(true), Recommendation::ReviewManualDisable),
    ] {
        let mut profile = basis();
        if let Some(setting) = setting {
            profile.environment.insert(
                EnvironmentKey::Vkd3dLowLatency,
                Fact::manual(Some(SettingValue::Boolean(setting)), FactKind::Configured),
            );
        }
        let report = result(&profile);
        assert_eq!(report.recommendation, expected);
        assert_eq!(report.review_status, ReviewStatus::SourceVerified);
        assert_eq!(
            report.documented_default,
            Some(SettingValue::Boolean(false))
        );
        assert_eq!(
            report.resolution.as_ref().unwrap().outcome,
            ResolutionOutcome::Supported
        );
        assert!(
            report
                .reasons
                .contains(&Reason::SavedFrameGenerationExcludesLowLatency)
        );
        let mut text = String::new();
        crate::reports::action_text(&mut text, &report, "");
        assert!(
            text.contains("PROTON_VKD3D_LOWLATENCY")
                && text.contains("saved frame generation")
                && text.contains("0")
        );
        assert_eq!(profile.features.frame_generation.value, None);
        assert_eq!(profile.features.observed_low_latency.value, None);
        assert_eq!(profile.system.gpu_vendor.value, None);
    }
    let mut profile = basis();
    profile.environment =
        launch::parse("", &["STEAM_COMPAT_CONFIG=vkd3dlowlatency".into()]).environment;
    assert_eq!(
        result(&profile).recommendation,
        Recommendation::ReviewManualDisable
    );
    profile.environment.insert(
        EnvironmentKey::Vkd3dLowLatency,
        Fact::manual(Some(SettingValue::Boolean(false)), FactKind::Configured),
    );
    assert_eq!(
        result(&profile).recommendation,
        Recommendation::KeepConfigured
    );
}

#[test]
fn exclusions_require_exact_evidence_and_do_not_turn_fg_off_into_an_enable_recommendation() {
    for case in 0..11 {
        let mut profile = basis();
        match case {
            0 => profile.runner_script = None,
            1 => profile.bundled_low_latency = None,
            2 => {
                profile.bundled_low_latency.as_mut().unwrap().revision =
                    Some(Revision::try_from("a".repeat(40)).unwrap())
            }
            3 => profile.features.saved_frame_generation_enabled = None,
            4 => {
                profile
                    .features
                    .saved_frame_generation_enabled
                    .as_mut()
                    .unwrap()
                    .value = Some(false)
            }
            5 => {
                profile
                    .features
                    .saved_frame_generation_enabled
                    .as_mut()
                    .unwrap()
                    .kind = FactKind::HistoricallyObserved
            }
            6 => {
                profile
                    .diagnostics
                    .insert(Diagnostic::UnsupportedLaunchSyntax);
            }
            7 => {
                profile.environment.insert(
                    EnvironmentKey::Vkd3dLowLatency,
                    Fact::manual(Some(SettingValue::Unknown), FactKind::Configured),
                );
            }
            8 => {
                profile.environment.insert(
                    EnvironmentKey::CompatConfig,
                    Fact::manual(Some(SettingValue::Unknown), FactKind::Configured),
                );
            }
            9 => profile.runner_script.as_mut().unwrap().family = ComponentFamily::ValveProton,
            _ => {
                profile
                    .diagnostics
                    .insert(Diagnostic::WrapperEffectsUnverified);
            }
        }
        assert_eq!(
            result(&profile).recommendation,
            Recommendation::InsufficientBasis,
            "case {case}"
        );
    }
    let mut reports = assess_settings(&basis(), &Catalog::builtin().unwrap());
    withhold_interrupted(&mut reports);
    assert!(
        reports
            .iter()
            .all(|r| r.recommendation == Recommendation::InsufficientBasis)
    );
    let selected = reports
        .iter()
        .find(|r| r.rule_id.ends_with(".saved_frame_generation"))
        .unwrap();
    assert!(selected.reasons.contains(&Reason::CollectionInterrupted));
    assert_eq!(
        selected.resolution.as_ref().unwrap().outcome,
        ResolutionOutcome::Unresolved
    );
}
