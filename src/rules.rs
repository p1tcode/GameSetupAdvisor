//! Pure assessment. Draft catalog entries cannot produce recommendations.

use crate::{
    catalog::{Catalog, Evaluator, Rule},
    model::*,
};

mod resolution;

pub fn assess(registration: &Registration) -> Result<Report, &'static str> {
    let catalog = Catalog::builtin()?;
    Ok(evaluate(registration, &catalog))
}

fn evaluate(registration: &Registration, catalog: &Catalog) -> Report {
    let profile = &registration.profile;
    let settings = assess_settings(profile, catalog);
    let partial = !profile.diagnostics.is_empty()
        || settings.iter().any(|s| {
            s.assessment == Assessment::Unclear
                || s.resolution.as_ref().is_some_and(|r| {
                    matches!(
                        r.outcome,
                        ResolutionOutcome::Conflict | ResolutionOutcome::Unresolved
                    )
                })
        });
    Report {
        schema_version: SchemaVersion::V1,
        tool: Tool::Gamesetupadvisor,
        tool_version: crate::VERSION.to_owned(),
        knowledge_version: catalog.version.clone(),
        knowledge_sha256: Catalog::builtin_hash(),
        status: if partial {
            AnalysisStatus::Partial
        } else {
            AnalysisStatus::Completed
        },
        game_id: registration.id.clone(),
        profile_id: registration.profile_id.clone(),
        installation: registration.installation.clone(),
        policy: Policy {
            analysis_level: AnalysisLevel::StoredFacts,
            level1_while_running: RunningPolicy::Block,
            redacted: true,
        },
        facts: profile.clone(),
        coverage: [
            CoverageArea::ManualInput,
            CoverageArea::GameFiles,
            CoverageArea::LauncherFiles,
            CoverageArea::System,
            CoverageArea::RuntimeLogs,
        ]
        .into_iter()
        .map(|area| Coverage {
            area,
            state: if area == CoverageArea::ManualInput {
                CoverageState::Supplied
            } else {
                CoverageState::NotCollected
            },
        })
        .collect(),
        settings,
        sources: catalog.sources.clone(),
    }
}

pub(crate) fn assess_settings(profile: &LaunchProfile, catalog: &Catalog) -> Vec<SettingReport> {
    let mut settings: Vec<_> = catalog
        .rules
        .iter()
        .map(|rule| assess_rule(profile, catalog, rule))
        .collect();
    resolution::resolve(&mut settings, &catalog.sources);
    settings
}

pub(crate) fn withhold_interrupted(settings: &mut [SettingReport]) {
    for setting in settings {
        if setting.recommendation != Recommendation::InsufficientBasis {
            setting.recommendation = Recommendation::InsufficientBasis;
            setting.reasons.push(Reason::CollectionInterrupted);
            if let Some(resolution) = &mut setting.resolution {
                resolution.outcome = ResolutionOutcome::Unresolved;
            }
        }
    }
}

fn configured(profile: &LaunchProfile, setting: SettingId, reviewed: bool) -> Fact<SettingValue> {
    if profile
        .diagnostics
        .contains(&Diagnostic::UnsupportedLaunchSyntax)
        || profile.diagnostics.contains(&Diagnostic::InputTooLarge)
    {
        return Fact {
            value: Some(SettingValue::Unknown),
            origin: Origin::Unavailable,
            kind: FactKind::Configured,
        };
    }
    let (key, flag) = match setting {
        SettingId::ProtonUseWined3d => (EnvironmentKey::UseWined3d, Some(CompatFlag::Wined3d)),
        SettingId::ProtonVkd3dLowLatency => (
            EnvironmentKey::Vkd3dLowLatency,
            Some(CompatFlag::Vkd3dLowLatency),
        ),
        SettingId::Vkd3dLowLatencyOffset => (EnvironmentKey::LowLatencyOffset, None),
    };
    if let Some(fact) = profile.environment.get(&key) {
        return fact.clone();
    }
    if reviewed
        && let Some(flag) = flag
        && let Some(Fact {
            value: Some(SettingValue::CompatFlags(flags)),
            ..
        }) = profile.environment.get(&EnvironmentKey::CompatConfig)
        && flags.contains(&flag)
    {
        return Fact {
            value: Some(SettingValue::Boolean(true)),
            origin: Origin::CompatConfig,
            kind: FactKind::Configured,
        };
    }
    Fact::manual(None, FactKind::Configured)
}

pub(crate) fn assess_rule(
    profile: &LaunchProfile,
    catalog: &Catalog,
    rule: &Rule,
) -> SettingReport {
    let reviewed = rule.review.is_some();
    let scoped = reviewed
        && if rule.evaluator == Evaluator::SavedFrameGenerationExclusion {
            profile.runner_script.as_ref().is_some_and(|script| {
                catalog.matches(script, ComponentFamily::CachyosProton, "S002")
            })
        } else if rule.setting == SettingId::ProtonUseWined3d {
            catalog.matches(&profile.runner, ComponentFamily::ValveProton, "S001")
        } else {
            catalog.matches(&profile.runner, ComponentFamily::CachyosProton, "S002")
        };
    let mut result = SettingReport {
        setting: rule.setting,
        valid_values: rule.domain.clone(),
        prerequisites: rule.prerequisites.clone(),
        rule_id: rule.id.clone(),
        rule_version: rule.version,
        review_status: if reviewed {
            ReviewStatus::SourceVerified
        } else {
            ReviewStatus::Draft
        },
        review: rule.review.clone(),
        availability: Availability::Unknown,
        configured: configured(profile, rule.setting, scoped),
        documented_default: None,
        assessment: Assessment::Unclear,
        reasons: Vec::new(),
        recommendation: Recommendation::InsufficientBasis,
        sources: rule.sources.clone(),
        resolution: None,
    };
    let reason = if !reviewed {
        Some(Reason::RuleUnreviewed)
    } else if !profile.diagnostics.is_empty() {
        Some(Reason::LaunchUnclear)
    } else if rule.evaluator == Evaluator::SavedFrameGenerationExclusion {
        saved_frame_generation_exclusion(profile, catalog, &mut result)
    } else if rule.setting == SettingId::ProtonUseWined3d {
        wined3d(profile, catalog, &mut result)
    } else {
        low_latency(profile, catalog, rule, &mut result)
    };
    if let Some(reason) = reason {
        result.reasons.push(reason);
    }
    result
}

fn saved_frame_generation_exclusion(
    profile: &LaunchProfile,
    catalog: &Catalog,
    result: &mut SettingReport,
) -> Option<Reason> {
    if !profile
        .runner_script
        .as_ref()
        .is_some_and(|s| catalog.matches(s, ComponentFamily::CachyosProton, "S002"))
        || !profile
            .bundled_low_latency
            .as_ref()
            .is_some_and(|s| catalog.matches(s, ComponentFamily::Vkd3dLowLatency, "S003"))
    {
        return Some(Reason::VersionUnknown);
    }
    result.availability = Availability::Available;
    if let Some(reason) = api(profile, GraphicsApi::D3d12, result) {
        return Some(reason);
    }
    match profile.features.low_latency_integration.value {
        Some(true) => (),
        Some(false) => {
            result.assessment = Assessment::NotRelevant;
            return Some(Reason::IntegrationAbsent);
        }
        None => return Some(Reason::IntegrationUnknown),
    }
    match profile.features.saved_frame_generation_enabled.as_ref() {
        Some(Fact {
            value: Some(true),
            origin: Origin::GameConfig,
            kind: FactKind::Configured,
        }) => (),
        Some(Fact {
            value: Some(false),
            origin: Origin::GameConfig,
            kind: FactKind::Configured,
        }) => {
            result.assessment = Assessment::NotRelevant;
            return Some(Reason::SavedFrameGenerationDisabled);
        }
        _ => return Some(Reason::FrameGenerationUnknown),
    }
    // A malformed compat flag must not masquerade as an omitted selector.
    if result.configured.value.is_none()
        && profile
            .environment
            .get(&EnvironmentKey::CompatConfig)
            .is_some_and(|f| !matches!(f.value, Some(SettingValue::CompatFlags(_))))
    {
        return Some(Reason::ConfiguredValueUnknown);
    }
    result.documented_default = Some(SettingValue::Boolean(false));
    match result.configured.value {
        None => {
            result.assessment = Assessment::Suitable;
            result.recommendation = Recommendation::KeepDefault;
        }
        Some(SettingValue::Boolean(false)) => {
            result.assessment = Assessment::Suitable;
            result.recommendation = Recommendation::KeepConfigured;
        }
        Some(SettingValue::Boolean(true)) => {
            result.assessment = Assessment::PossibleConflict;
            result.recommendation = Recommendation::ReviewManualDisable;
        }
        _ => return Some(Reason::ConfiguredValueUnknown),
    }
    Some(Reason::SavedFrameGenerationExcludesLowLatency)
}

fn api(
    profile: &LaunchProfile,
    expected: GraphicsApi,
    result: &mut SettingReport,
) -> Option<Reason> {
    match profile.features.graphics_api.value {
        None => Some(Reason::ApiUnknown),
        Some(value) if value != expected => {
            result.assessment = Assessment::NotRelevant;
            Some(Reason::ApiNotApplicable)
        }
        Some(_) => None,
    }
}

fn wined3d(
    profile: &LaunchProfile,
    catalog: &Catalog,
    result: &mut SettingReport,
) -> Option<Reason> {
    if !catalog.matches(&profile.runner, ComponentFamily::ValveProton, "S001") {
        return Some(Reason::VersionUnknown);
    }
    result.availability = Availability::Available;
    if let Some(reason) = api(profile, GraphicsApi::D3d11, result) {
        return Some(reason);
    }
    match result.configured.value {
        Some(SettingValue::Boolean(_)) => {
            result.assessment = Assessment::Suitable;
            result.recommendation = Recommendation::KeepConfigured;
            Some(Reason::SelectionOnly)
        }
        None => Some(Reason::DefaultUnknown),
        _ => Some(Reason::ConfiguredValueUnknown),
    }
}

fn low_latency(
    profile: &LaunchProfile,
    catalog: &Catalog,
    rule: &Rule,
    result: &mut SettingReport,
) -> Option<Reason> {
    if !catalog.matches(&profile.runner, ComponentFamily::CachyosProton, "S002") {
        return Some(Reason::VersionUnknown);
    }
    if let Some(reason) = api(profile, GraphicsApi::D3d12, result) {
        return Some(reason);
    }
    match profile.features.low_latency_component.value {
        None => return Some(Reason::ComponentUnknown),
        Some(false) => {
            result.availability = Availability::Unavailable;
            return Some(Reason::ComponentAbsent);
        }
        Some(true) => result.availability = Availability::Available,
    }
    let selected = configured(profile, SettingId::ProtonVkd3dLowLatency, true);
    match selected.value {
        Some(SettingValue::Boolean(false)) => {
            if rule.setting == SettingId::Vkd3dLowLatencyOffset {
                result.assessment = Assessment::NotRelevant;
            } else {
                result.assessment = Assessment::Suitable;
                result.recommendation = Recommendation::KeepConfigured;
            }
            return Some(Reason::SelectionOnly);
        }
        Some(SettingValue::Boolean(true)) => {}
        _ => return Some(Reason::ConfiguredValueUnknown),
    }
    if !catalog.matches(&profile.vkd3d, ComponentFamily::Vkd3dLowLatency, "S003") {
        return Some(Reason::VersionUnknown);
    }
    match profile.system.gpu_vendor.value {
        None | Some(GpuVendor::Other) => return Some(Reason::HardwareUnknown),
        Some(GpuVendor::Intel) => return Some(Reason::HardwareUnsupported),
        Some(GpuVendor::Nvidia | GpuVendor::Amd) => {}
    }
    match profile.features.low_latency_integration.value {
        None => return Some(Reason::IntegrationUnknown),
        Some(false) => return Some(Reason::IntegrationAbsent),
        Some(true) => {}
    }
    match profile.features.frame_generation.value {
        None => return Some(Reason::FrameGenerationUnknown),
        Some(FrameGeneration::Disabled) => {}
        Some(variant) => {
            if !rule
                .review
                .as_ref()
                .is_some_and(|r| r.frame_generation_variants.contains(&variant))
            {
                return Some(Reason::VariantScopeUnknown);
            }
            result.assessment = Assessment::PossibleConflict;
            if rule.setting == SettingId::ProtonVkd3dLowLatency {
                result.recommendation = Recommendation::ReviewManualDisable;
            }
            return Some(Reason::DocumentedFrameGenerationLimitation);
        }
    }
    if rule.setting == SettingId::Vkd3dLowLatencyOffset {
        result.documented_default = Some(SettingValue::Integer(100));
        match result.configured.value {
            Some(SettingValue::Integer(value)) if !(0..=500).contains(&value) => {
                return Some(Reason::OffsetRange);
            }
            Some(SettingValue::Integer(_)) => {
                result.recommendation = Recommendation::KeepConfigured
            }
            None => result.recommendation = Recommendation::KeepDefault,
            _ => return Some(Reason::ConfiguredValueUnknown),
        }
        result.assessment = Assessment::Suitable;
        Some(Reason::OffsetTuning)
    } else {
        // Selection and integration do not establish runtime use or performance benefit.
        result.assessment = Assessment::Suitable;
        result.recommendation = Recommendation::KeepConfigured;
        Some(Reason::SelectionOnly)
    }
}

#[cfg(test)]
mod tests;
