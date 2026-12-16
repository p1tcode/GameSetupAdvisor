//! GPU configuration cards share the collector's source and precedence projection.
use super::*;

pub(super) fn settings(
    report: &AutomaticReport,
    installation: &InstallationView,
    token: AttemptToken,
) -> Vec<SettingView> {
    let usable = finalizable(report);
    let mut rows = Vec::new();
    for (index, gpu) in collection::graphics_config::inventory(report)
        .into_iter()
        .enumerate()
    {
        let title = gpu.title;
        rows.push(SettingView {
            kind: CardKind::GpuInventory,
            area: SetupArea::Graphics,
            title: title.clone(),
            current: if usable {
                gpu.driver
            } else {
                "Assessment incomplete".into()
            },
            suggested: if usable {
                gpu.selection
            } else {
                "Retry the assessment to collect usable GPU information.".into()
            },
            state: if usable {
                FindingState::Observed
            } else {
                FindingState::Withheld
            },
            priority: FindingPriority::None,
            change: None,
            preview: None,
            control: None,
            detail: EvidenceRow {
                id: format!("{}:{}:gpu-inventory:{index}", installation.key, token.0),
                title,
                facts: gpu.facts,
            },
        });
    }
    for setting in collection::graphics_config::settings(report) {
        // One card per variable: the advice projection adds conditions/preview to this value.
        if report.assessment.advice.as_ref().is_some_and(|a| {
            a.findings.iter().any(|f| {
                gsa_advice::advice::graphics_key(&f.rule_id) == Some(setting.key)
                    || f.action.as_ref().is_some_and(|act| {
                        act.target == setting.key.name()
                            || matches!(
                                &act.value,
                                Some(gsa_advice::advice::Value::Tokens(tokens))
                                    if tokens.iter().any(|t| t == setting.key.name())
                            )
                    })
            })
        }) {
            continue;
        }
        let overlap = usable && setting.resolved && setting.repeated;
        let state = if !usable {
            FindingState::Withheld
        } else if overlap {
            FindingState::Overlap
        } else if setting.resolved || setting.disabled {
            FindingState::Observed
        } else {
            FindingState::Unknown
        };
        let guidance = overlap.then(|| {
            let origin = setting
                .origin
                .map_or("Selected configuration", collection::pacing::Origin::label);
            if report.launch.launcher_configuration.is_some() {
                format!("{origin} supplies the last saved value. Preserve shared profiles when reviewing duplicates.")
            } else if setting.different {
                format!(
                    "Edit {} to change this value; earlier assignments are overridden.",
                    setting
                        .origin
                        .map_or("selected configuration", collection::pacing::Origin::label)
                )
            } else if let Some(val) = setting.value.as_deref() {
                format!(
                    "Optional cleanup: keep {}={val} in one source.",
                    setting.key.name(),
                )
            } else {
                format!("Optional cleanup: keep {} in one source.", setting.key.name())
            }
        });
        let description = if setting.key == collection::graphics_config::Key::Vkd3dConfig {
            collection::graphics_config::config_description(setting.value.as_deref())
        } else {
            setting.key.description()
        };
        rows.push(SettingView {
            kind: CardKind::GraphicsSetting,
            area: SetupArea::Graphics, title: setting.key.name().into(),
            current: if usable { setting.value.clone().map(|v| match v.as_str() { "<private path>" => "Custom cache path · private".into(), "<private path list>" => "Driver file list · private".into(), _ => v }).unwrap_or_else(|| "Unsupported value".into()) } else { "Withheld".into() },
            suggested: setting.note.into(), state,
            priority: if overlap { if setting.different { FindingPriority::Medium } else { FindingPriority::Low } } else { FindingPriority::None },
            change: guidance.map(|headline| SuggestedChange { set_value: None, headline, reason: "Manage the saved configuration sources; this is not a graphics performance recommendation.".into(), targets: vec![setting.key.name().into()], steps: None }),
            preview: None,
            control: Some(ControlView { name: setting.key.name(), context: usable.then(|| setting.value.as_deref().and_then(|value| collection::graphics_config::pci_target(report, setting.key, value)).map(|target| target.label)).flatten(), value: usable.then_some(setting.value).flatten().filter(|v| v != "<private path>"),
                description, location: setting.origin.map(|origin| super::cards::origin_location_label(report, origin)),
                sources: super::cards::declared_sources(report, setting.key.name()),
                note: Some(if usable { setting.note } else { "Assessment incomplete" }), recommended: None }),
            detail: EvidenceRow { id: format!("{}:{}:graphics-setting:{}", installation.key, token.0, setting.key.name()), title: setting.key.name().into(), facts: setting.facts },
        });
    }
    rows
}
