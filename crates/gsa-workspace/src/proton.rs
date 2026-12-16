//! Exact Proton assignments, merged with existing advice and verification cards.
use super::*;

pub(super) fn merge(
    report: &AutomaticReport,
    installation: &InstallationView,
    token: AttemptToken,
    rows: &mut Vec<SettingView>,
) {
    let usable = finalizable(report);
    for setting in collection::proton_config::settings(report) {
        let key = setting.key;
        let existing = rows.iter_mut().find(|row| {
            row.state != FindingState::Overlap
                && row
                    .control
                    .as_ref()
                    .is_some_and(|control| control.name == key.name())
        });
        if let Some(row) = existing
            && let Some(control) = row.control.as_mut()
        {
            if let Some(value) = &setting.value {
                control.value = Some(value.clone());
                row.current = if value.is_empty() {
                    "Empty assignment".into()
                } else {
                    value.clone()
                };
            }
            // Preserve a stronger existing setup check or published action.
            if control.context.is_none() && usable {
                control.context = Some(setting.note.into());
            }
            if usable {
                control.note = Some(setting.note);
            }
            if control.sources.is_empty() {
                control.sources = super::cards::declared_sources(report, key.name());
            }
            row.detail.facts.extend(setting.facts);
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
        let change = overlap.then(|| {
            let origin = setting
                .origin
                .map_or("Selected configuration", collection::pacing::Origin::label);
            SuggestedChange {
                set_value: None,
                headline: if report.launch.launcher_configuration.is_some() {
                    format!("{origin} supplies the last saved value. Preserve shared profiles when reviewing duplicates.")
                } else if setting.different {
                    format!(
                        "Edit {} to change this value; earlier assignments are overridden.",
                        setting
                            .origin
                            .map_or("selected configuration", collection::pacing::Origin::label)
                    )
                } else {
                    format!(
                        "Optional cleanup: keep {} in one configuration source.",
                        key.name()
                    )
                },
                reason: "This identifies repeated saved assignments, not a performance change.".into(),
                targets: vec![key.name().into()],
                steps: None,
            }
        });
        rows.push(SettingView {
            kind: CardKind::ProtonSetting,
            area: SetupArea::Runner,
            title: key.name().into(),
            current: setting
                .value
                .clone()
                .map(|v| {
                    if v.is_empty() {
                        "Empty assignment".into()
                    } else {
                        v
                    }
                })
                .unwrap_or_else(|| "Unrecognized value".into()),
            suggested: setting.note.into(),
            state,
            priority: if overlap {
                if setting.different {
                    FindingPriority::Medium
                } else {
                    FindingPriority::Low
                }
            } else {
                FindingPriority::None
            },
            change,
            preview: None,
            control: Some(ControlView {
                name: key.name(),
                value: setting.value,
                context: Some(setting.note.into()),
                description: key.description(),
                location: setting
                    .origin
                    .map(|origin| super::cards::origin_location_label(report, origin)),
                sources: super::cards::declared_sources(report, key.name()),
                note: None,
                recommended: None,
            }),
            detail: EvidenceRow {
                id: format!(
                    "{}:{}:proton-setting:{}",
                    installation.key,
                    token.0,
                    key.name()
                ),
                title: key.name().into(),
                facts: setting.facts,
            },
        });
    }
}
