//! English presentation over structured IDs; JSON never depends on this prose.

use crate::model::*;
use std::fmt::Write;

pub fn json(report: &Report) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(report).map(|s| s + "\n")
}

pub fn text(report: &Report) -> String {
    let mut out = format!(
        "GameSetupAdvisor — {} (profile {})\nStatus: {} | analysis: stored facts | path: $GAME\n\n",
        report.game_id,
        report.profile_id,
        code(&report.status)
    );
    out.push_str("Basis: this profile's saved manual inputs; current launcher, game and system settings were not read.\nSetting origins: launch_options = saved --launch-options; environment = saved --env.\nConfigured values describe saved inputs, not verified current settings. Missing details stay unknown.\nFile inspection results are not merged into this profile. Runtime use is unknown.\n\n");
    for (name, component) in [
        ("Declared runner", &report.facts.runner),
        ("Declared VKD3D component", &report.facts.vkd3d),
    ] {
        let _ = writeln!(
            out,
            "{name}: {} | version: {:?} | revision: {} ({})",
            code(&component.family),
            component.version,
            component
                .revision
                .as_ref()
                .map(|r| r.as_str())
                .unwrap_or("unknown"),
            code(&component.origin)
        );
    }
    let _ = writeln!(
        out,
        "Declared GPU vendor: {} (not detected)",
        report
            .facts
            .system
            .gpu_vendor
            .value
            .as_ref()
            .map(code)
            .unwrap_or("unknown".into())
    );
    let features = &report.facts.features;
    let _ = writeln!(
        out,
        "Declared graphics API: {} | declared frame generation: {}",
        features
            .graphics_api
            .value
            .as_ref()
            .map(code)
            .unwrap_or("unknown".into()),
        features
            .frame_generation
            .value
            .as_ref()
            .map(code)
            .unwrap_or("unknown".into())
    );
    let _ = writeln!(
        out,
        "Declared low-latency component presence: {} | declared game integration: {}\n",
        features
            .low_latency_component
            .value
            .map(|v| v.to_string())
            .unwrap_or("unknown".into()),
        features
            .low_latency_integration
            .value
            .map(|v| v.to_string())
            .unwrap_or("unknown".into())
    );
    let catalog = crate::catalog::Catalog::builtin().expect("validated built-in catalog");
    for setting in &report.settings {
        let _ = writeln!(
            out,
            "{} [{}]",
            setting.rule_id,
            code(&setting.review_status)
        );
        if let Some(rule) = catalog.rules.iter().find(|r| r.id == setting.rule_id) {
            let _ = writeln!(out, "  {}", rule.description);
        }
        let _ = writeln!(
            out,
            "  Values: {}",
            match &setting.valid_values {
                ValueDomain::Boolean => "0 (disabled), 1 (enabled)".to_owned(),
                ValueDomain::Integer {
                    minimum,
                    maximum,
                    unit,
                } => format!("{minimum}..{maximum} {unit}"),
            }
        );
        let _ = writeln!(
            out,
            "  Saved configured value: {} ({})",
            value(&setting.configured.value),
            code(&setting.configured.origin)
        );
        let _ = writeln!(
            out,
            "  Default: {} | availability: {}",
            value(&setting.documented_default),
            code(&setting.availability)
        );
        let _ = writeln!(out, "  Assessment: {}", code(&setting.assessment));
        let _ = writeln!(
            out,
            "  Prerequisites: {}",
            setting
                .prerequisites
                .iter()
                .map(code)
                .collect::<Vec<_>>()
                .join(", ")
        );
        for reason in &setting.reasons {
            let _ = writeln!(out, "  Reason: {}", reason_text(*reason));
        }
        let recommendation = match setting.recommendation {
            Recommendation::InsufficientBasis => "Insufficient basis for a change.",
            Recommendation::KeepConfigured => {
                "Keep the requested value; this does not establish optimal performance."
            }
            Recommendation::KeepDefault => "Keep the documented default.",
            Recommendation::ReviewManualDisable => {
                "Consider manually disabling this selector for the documented combination."
            }
        };
        let _ = writeln!(out, "  Recommendation: {recommendation}");
        resolution_text(&mut out, setting, "  ");
        let _ = writeln!(
            out,
            "  Sources: {} | rule version: {}\n",
            setting.sources.join(", "),
            setting.rule_version
        );
    }
    if !report.facts.diagnostics.is_empty() {
        out.push_str("Input coverage:\n");
        for diagnostic in &report.facts.diagnostics {
            let _ = writeln!(out, "  {}", code(diagnostic));
        }
        out.push('\n');
    }
    out.push_str("Sources (human review status is shown per rule):\n");
    for source in &report.sources {
        let _ = writeln!(
            out,
            "  {} [{}]: {}\n    {}; checked {}",
            source.id,
            code(&source.strength),
            source.url,
            source.location,
            source.checked
        );
    }
    let _ = writeln!(
        out,
        "\nKnowledge: {} | sha256: {}\nSchema: v1 | tool: {}",
        report.knowledge_version, report.knowledge_sha256, report.tool_version
    );
    out
}

pub(crate) fn code(value: &impl serde::Serialize) -> String {
    serde_json::to_value(value)
        .expect("enum serialization")
        .as_str()
        .expect("string enum")
        .to_owned()
}

pub(crate) fn value(value: &Option<SettingValue>) -> String {
    match value {
        Some(SettingValue::Boolean(v)) => if *v { "1" } else { "0" }.to_owned(),
        Some(SettingValue::Integer(v)) => v.to_string(),
        _ => "unknown / unspecified".to_owned(),
    }
}

/// Append captured resolution details without re-evaluating or collecting evidence.
pub fn resolution_text(out: &mut String, setting: &SettingReport, indent: &str) {
    let Some(resolution) = &setting.resolution else {
        return;
    };
    let _ = writeln!(
        out,
        "{indent}Resolution: {} | source strength: {} | evidence rank: {}",
        code(&resolution.outcome).replace('_', " "),
        resolution
            .evidence_strength
            .as_ref()
            .map(code)
            .unwrap_or_else(|| "unknown".into()),
        resolution
            .evidence_rank
            .map(|rank| rank.to_string())
            .unwrap_or_else(|| "unranked".into())
    );
    match resolution.outcome {
        ResolutionOutcome::Conflict | ResolutionOutcome::Unresolved => {
            let proposed_value = match resolution.candidate {
                Recommendation::KeepConfigured => value(&setting.configured.value),
                Recommendation::KeepDefault => value(&setting.documented_default),
                Recommendation::ReviewManualDisable => "0".into(),
                Recommendation::InsufficientBasis => "unknown / unspecified".into(),
            };
            let _ = writeln!(
                out,
                "{indent}  Rule candidate (withheld): {} | proposed value: {proposed_value}",
                code(&resolution.candidate).replace('_', " "),
            );
            let explanation = if resolution.outcome == ResolutionOutcome::Conflict {
                "Reviewed rules propose different values. Evidence rank does not resolve the disagreement."
            } else {
                "A reviewed rule has an unresolved basis. Advice for this setting is withheld."
            };
            let _ = writeln!(out, "{indent}  {explanation}");
        }
        ResolutionOutcome::NotActionable => {
            let _ = writeln!(
                out,
                "{indent}  Draft or out-of-scope rules do not supply advice; source strength is not rule approval."
            );
        }
        ResolutionOutcome::Supported => {}
    }
    if !resolution.related_rules.is_empty() {
        let _ = writeln!(
            out,
            "{indent}  Related rules: {}",
            resolution.related_rules.join(", ")
        );
    }
}

/// Action rendering also retained for immutable reports from the withdrawn v1 rule.
/// Current production metadata leaves its replacement draft and non-actionable.
pub fn action_text(out: &mut String, setting: &SettingReport, indent: &str) {
    if !setting
        .reasons
        .contains(&Reason::SavedFrameGenerationExcludesLowLatency)
    {
        return;
    }
    let action = match setting.recommendation {
        Recommendation::KeepDefault => {
            "Keep the standard VKD3D path: leave PROTON_VKD3D_LOWLATENCY unset, or explicitly set it to 0. No selector override was found in the collected launch settings; this does not rule out inherited or script-supplied overrides."
        }
        Recommendation::KeepConfigured => {
            "Keep PROTON_VKD3D_LOWLATENCY=0 while using the saved frame-generation configuration."
        }
        Recommendation::ReviewManualDisable => {
            "Change PROTON_VKD3D_LOWLATENCY to 0 in this game's launch settings while using the saved frame-generation configuration."
        }
        Recommendation::InsufficientBasis => return,
    };
    let _ = writeln!(out, "{indent}{action}");
    let _ = writeln!(
        out,
        "{indent}Why: saved frame generation is enabled, and the exact bundled low-latency fork documents no frame-generation support. Rule: {} v{}; sources: {}.",
        setting.rule_id,
        setting.rule_version,
        setting.sources.join(", ")
    );
}

pub(crate) fn reason_text(reason: Reason) -> &'static str {
    match reason {
        Reason::RuleUnreviewed => "Draft rule: human source/applicability review is pending.",
        Reason::VersionUnknown => {
            "The exact component family and pinned revision have not been established."
        }
        Reason::LaunchUnclear => {
            "Unsupported launch syntax or unverified wrapper effects prevent reconstructing the effective configuration."
        }
        Reason::ApiUnknown => "The game's graphics API is unknown.",
        Reason::ApiNotApplicable => "The supplied graphics API is outside this setting's scope.",
        Reason::ComponentUnknown => "Presence of the required component is unknown.",
        Reason::ComponentAbsent => "The required component was declared absent.",
        Reason::FrameGenerationUnknown => "The configured frame-generation variant is unknown.",
        Reason::VariantScopeUnknown => {
            "The reviewed evidence does not cover this frame-generation variant."
        }
        Reason::IntegrationUnknown => "Required game-side low-latency integration is unknown.",
        Reason::IntegrationAbsent => {
            "Required game-side low-latency integration was declared absent."
        }
        Reason::DocumentedFrameGenerationLimitation => {
            "The exact component revision documents a limitation for this reviewed combination."
        }
        Reason::SelectionOnly => {
            "This describes a requested component selection, not observed runtime use."
        }
        Reason::OffsetRange => "The offset is outside the documented 0..500 microsecond range.",
        Reason::DefaultUnknown => {
            "An omitted override does not establish Steam's automatic/default choice."
        }
        Reason::ConfiguredValueUnknown => "The expected launch value is unknown or unsupported.",
        Reason::OffsetTuning => {
            "The documented offset is a tuning parameter; no optimal value is inferred."
        }
        Reason::HardwareUnknown => "The GPU prerequisite for this pinned fork is unknown.",
        Reason::HardwareUnsupported => "The pinned fork documents Intel GPUs as unsupported.",
        Reason::SavedFrameGenerationExcludesLowLatency => {
            "Saved frame generation is enabled. The exact bundled low-latency fork explicitly does not support frame generation; keep the standard VKD3D path. This assesses saved configuration, not runtime use or an FPS gain."
        }
        Reason::SavedFrameGenerationDisabled => {
            "Saved frame generation is disabled; this exclusion rule does not advise enabling the low-latency fork."
        }
        Reason::CollectionInterrupted => {
            "Collection did not complete under the process guard; advice is withheld."
        }
    }
}

pub fn schema() -> schemars::Schema {
    schemars::schema_for!(Report)
}
