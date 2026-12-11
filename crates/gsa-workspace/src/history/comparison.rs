//! Visual differences reuse safe report projections and the canonical history comparison.
use super::*;
use crate::{
    EvidenceRow,
    collection::{Area, AutomaticReport},
    snapshots::ChangeArea,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DifferenceArea {
    Settings,
    Components,
    System,
    Coverage,
    Guidance,
}
impl DifferenceArea {
    pub const ALL: [Self; 5] = [
        Self::Settings,
        Self::Components,
        Self::System,
        Self::Coverage,
        Self::Guidance,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Settings => "Saved settings",
            Self::Components => "Installed files",
            Self::System => "System",
            Self::Coverage => "Collection coverage",
            Self::Guidance => "Advice & knowledge",
        }
    }
}
pub struct Difference {
    pub area: DifferenceArea,
    pub title: String,
    pub before: String,
    pub after: String,
    pub detail: EvidenceRow,
}
pub struct ComparisonView {
    pub title: String,
    pub before_id: Id,
    pub after_id: Id,
    pub before_ms: u64,
    pub after_ms: u64,
    pub before_status: &'static str,
    pub after_status: &'static str,
    pub complete: bool,
    pub rows: Vec<Difference>,
}

fn variables(view: &ReportView) -> BTreeMap<String, String> {
    let mut values: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for setting in view.settings.iter().filter(|s| !s.is_diagnostic()) {
        if let Some(control) = &setting.control {
            let value = control.value.as_deref().unwrap_or("No collected value");
            values
                .entry(control.name.into())
                .or_default()
                .insert(format!(
                    "{value}\n{}",
                    control.location.unwrap_or("Source not established")
                ));
        }
    }
    values
        .into_iter()
        .map(|(key, values)| (key, values.into_iter().collect::<Vec<_>>().join("\n\n")))
        .collect()
}

fn binaries(report: &AutomaticReport) -> BTreeMap<String, String> {
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for binary in &report.inspection.binaries {
        let role = match binary.role.as_str() {
            "graphics_wrapper" => "DXGI / DirectX 9–11",
            "d3d12_component" => "DirectX 12",
            "low_latency_d3d12" | "low_latency_d3d12core" => "Low-latency DirectX 12",
            "nvapi_component" => "NVAPI",
            "dlss_component" => "DLSS",
            "fsr31_component" => "FSR 3.1+",
            "fsr_component" => "FSR",
            "xess_component" => "XeSS",
            "streamline_component" => "Streamline",
            "streamline_reflex_component" => "Streamline (Reflex)",
            "executable" => "Game executable",
            _ => continue,
        };
        let area = match binary.area {
            Area::Runner => "Runner",
            Area::Prefix => "Prefix",
            Area::Game => "Game",
            _ => continue,
        };
        let Some(evidence) = binary
            .result
            .evidence
            .as_ref()
            .filter(|_| binary.result.issue.is_none())
        else {
            continue;
        };
        let Some(hash) = &binary.result.sha256 else {
            continue;
        };
        let architecture = match evidence.architecture {
            gsa_collect::inspection::Architecture::X86 => "x86",
            gsa_collect::inspection::Architecture::X86_64 => "x86-64",
            gsa_collect::inspection::Architecture::Arm => "ARM",
            gsa_collect::inspection::Architecture::Aarch64 => "ARM64",
            gsa_collect::inspection::Architecture::Unknown => "architecture unverified",
        };
        groups
            .entry(format!("{area} · {role} · {architecture}"))
            .or_default()
            .push(format!("SHA-256 {}", hash.as_str()));
    }
    groups
        .into_iter()
        .map(|(group, mut hashes)| {
            hashes.sort();
            (group, hashes.join("\n"))
        })
        .collect()
}

fn row(
    area: DifferenceArea,
    title: String,
    before: String,
    after: String,
    note: &str,
) -> Difference {
    Difference {
        area,
        title: title.clone(),
        before: before.clone(),
        after: after.clone(),
        detail: EvidenceRow {
            id: format!("history-comparison:{}:{title}", area.label()),
            title,
            facts: vec![
                format!("Earlier assessment\n{before}"),
                format!("Later assessment\n{after}"),
                note.into(),
            ],
        },
    }
}

fn compare_values(
    rows: &mut Vec<Difference>,
    area: DifferenceArea,
    before: BTreeMap<String, String>,
    after: BTreeMap<String, String>,
    note: &str,
) {
    for key in before.keys().chain(after.keys()).collect::<BTreeSet<_>>() {
        if before.get(key) != after.get(key) {
            rows.push(row(
                area,
                key.clone(),
                before
                    .get(key)
                    .cloned()
                    .unwrap_or_else(|| "Not recorded".into()),
                after
                    .get(key)
                    .cloned()
                    .unwrap_or_else(|| "Not recorded".into()),
                note,
            ));
        }
    }
}

fn coverage(view: &ReportView) -> String {
    format!(
        "{}\n{}\n{} recorded gaps",
        view.status,
        view.guard,
        view.groups.iter().map(|g| g.gaps.len()).sum::<usize>() + view.report_wide.len()
    )
}

fn knowledge(report: &AutomaticReport) -> String {
    let safe = |value: &str| {
        if !value.is_empty()
            && value.len() <= 40
            && value
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'-'))
        {
            value.to_owned()
        } else {
            "Version not displayed".into()
        }
    };
    format!(
        "Settings catalog {}\nAdvice catalog {}",
        safe(&report.knowledge.version),
        report
            .assessment
            .advice
            .as_ref()
            .map_or_else(|| "Not recorded".into(), |a| safe(&a.catalog_version))
    )
}

// Value-only edits already have an exact variable row. Retain a separate source
// row when order, ownership, gates or collection status changed as well.
fn source_layout(report: &AutomaticReport, field: &str) -> serde_json::Value {
    match field {
        "launcher_configuration" => {
            serde_json::json!(report.launch.launcher_configuration.as_ref().map(|c| {
                (
                    c.environment_order,
                    c.complete,
                    c.launch_unresolved,
                    c.controls
                        .iter()
                        .map(|v| (v.key, v.source))
                        .collect::<Vec<_>>(),
                )
            }))
        }
        "proton_configuration" => serde_json::json!(
            report
                .configuration
                .proton
                .iter()
                .map(|d| (d.key, d.origin, d.selection, d.issue))
                .collect::<Vec<_>>()
        ),
        "graphics_configuration" => serde_json::json!(
            report
                .configuration
                .graphics
                .iter()
                .map(|d| (d.key, d.origin, d.selection, d.issue))
                .collect::<Vec<_>>()
        ),
        "environment_layers" => serde_json::json!(
            report
                .launch
                .environment_layers
                .iter()
                .map(|l| (l.source, l.values.keys().collect::<Vec<_>>()))
                .collect::<Vec<_>>()
        ),
        "pacing" => serde_json::json!(
            report
                .configuration
                .pacing
                .iter()
                .map(|l| (
                    l.source,
                    l.origin,
                    &l.preset,
                    l.selection,
                    l.issue,
                    l.declarations
                        .iter()
                        .map(|d| (d.option, d.section, d.scope))
                        .collect::<Vec<_>>()
                ))
                .collect::<Vec<_>>()
        ),
        _ => serde_json::Value::Null,
    }
}

impl ComparisonView {
    pub fn project(before: &Snapshot, after: &Snapshot) -> Result<Self, &'static str> {
        let comparison = snapshots::compare(before, after)?;
        let old = &before.capture.report;
        let new = &after.capture.report;
        let old_view = ReportView::project(old.clone(), AttemptToken(0))
            .map_err(|_| "The earlier assessment cannot be displayed.")?;
        let new_view = ReportView::project(new.clone(), AttemptToken(1))
            .map_err(|_| "The later assessment cannot be displayed.")?;
        let complete = old_view.finalizable() && new_view.finalizable();
        let mut rows = Vec::new();
        let has = |area| comparison.changes.iter().any(|c| c.area == area);
        if has(ChangeArea::Configuration) {
            let known = |view: &ReportView| {
                let mut values = BTreeMap::new();
                for control in view
                    .settings
                    .iter()
                    .filter(|s| !s.is_diagnostic())
                    .filter_map(|s| s.control.as_ref())
                {
                    values
                        .entry(control.name)
                        .and_modify(|known| *known &= control.value.is_some())
                        .or_insert(control.value.is_some());
                }
                values
            };
            let (old_known, new_known) = (known(&old_view), known(&new_view));
            compare_values(
                &mut rows,
                if complete {
                    DifferenceArea::Settings
                } else {
                    DifferenceArea::Coverage
                },
                variables(&old_view),
                variables(&new_view),
                "These are collected values and their selected sources. A missing value can reflect changed collection coverage; it does not prove removal. This comparison neither changes settings nor assesses performance.",
            );
            for row in &mut rows {
                if old_known.get(row.title.as_str()) != Some(&true)
                    || new_known.get(row.title.as_str()) != Some(&true)
                {
                    row.area = DifferenceArea::Coverage;
                }
            }
            let has_scalar_difference = !rows.is_empty();
            // A source-order/profile change can leave the final displayed value unchanged.
            let source_changes: Vec<_> = comparison
                .changes
                .iter()
                .filter_map(|change| {
                    if change.area != ChangeArea::Configuration {
                        return None;
                    }
                    if has_scalar_difference
                        && matches!(
                            change.field.as_str(),
                            "graphics_configuration"
                                | "proton_configuration"
                                | "launcher_configuration"
                                | "environment_layers"
                                | "pacing"
                        )
                        && source_layout(old, &change.field) == source_layout(new, &change.field)
                    {
                        return None;
                    }
                    let label = match change.field.as_str() {
                        "environment_layers" => "Ordered launcher assignments",
                        "graphics_configuration" => "Graphics assignment sources",
                        "proton_configuration" => "Proton assignment sources",
                        "launcher_configuration" => "Launcher profiles and saved controls",
                        "goverlay_profiles" => "Selected/global GOverlay profiles",
                        "pacing" => "Saved pacing sources",
                        "launch_chain" => "Launcher wrappers and arguments",
                        "runner_selection" => "Runner selection",
                        "runner_components" => "Runner build records",
                        "execution" => "Native/Windows launch selection",
                        "game.build" => "Installed game build",
                        "cyberpunk.frame_generation" => "Cyberpunk frame generation",
                        "features" => "Collected feature context",
                        "controllers.gamemode_configs" => "GameMode configuration",
                        "controllers.game_rules.matches" => "Matching ananicy rules",
                        "controllers.power.gamemode" => "GameMode power configuration",
                        "controllers.falcond.matches" => "Matching falcond profiles",
                        _ => return None,
                    };
                    Some((
                        label,
                        change
                            .before
                            .as_ref()
                            .is_none_or(serde_json::Value::is_null)
                            || change.after.as_ref().is_none_or(serde_json::Value::is_null),
                    ))
                })
                .collect();
            if !source_changes.is_empty() {
                let mut difference = row(
                    if complete && !source_changes.iter().any(|(_, missing)| *missing) {
                        DifferenceArea::Settings
                    } else {
                        DifferenceArea::Coverage
                    },
                    "Configuration sources".into(),
                    "Earlier saved records".into(),
                    format!("{} source groups differ", source_changes.len()),
                    "Source order, profile selection and record availability can change while a displayed value stays the same. Open each saved assessment for its full source evidence. This is not a claim that every effective game setting changed.",
                );
                difference.detail.facts.push(
                    source_changes
                        .iter()
                        .map(|(label, _)| *label)
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
                rows.push(difference);
            } else if rows.is_empty() {
                rows.push(row(if complete { DifferenceArea::Settings } else { DifferenceArea::Coverage }, "Other configuration evidence".into(), "Earlier captured configuration".into(), "Recorded configuration differs".into(),
                    "The shared comparison found configuration differences outside the scalar settings shown here. Open each saved assessment to inspect its collected setup. Missing evidence is not a confirmed setting change."));
            }
        }
        if has(ChangeArea::Components) {
            let count = rows.len();
            let wrappers = |report: &AutomaticReport| {
                report
                    .launch
                    .wrapper_files
                    .iter()
                    .enumerate()
                    .map(|(index, file)| {
                        (
                            format!(
                                "Launch wrapper {} · {}",
                                index + 1,
                                gsa_collect::collection::wrappers::name(file.wrapper)
                            ),
                            format!(
                                "{}\n{}\nSize: {}",
                                file.summary(),
                                file.location.label(),
                                file.bytes
                                    .map_or("Not recorded".into(), |n| format!("{n} bytes"))
                            ),
                        )
                    })
                    .collect::<BTreeMap<_, _>>()
            };
            compare_values(
                &mut rows,
                DifferenceArea::Components,
                wrappers(old),
                wrappers(new),
                "Host metadata only. Wrapper positions are local to each saved launch chain, and may refer to different private paths. Missing observations are not proof of file removal; executable mode bits do not establish launcher/container access or runtime use.",
            );
            compare_values(
                &mut rows,
                DifferenceArea::Components,
                binaries(old),
                binaries(new),
                "Full content hashes identify differences among inspected files. Anonymous scan slots are not persistent file identities. A missing file can be an inspection/selection gap; a different file is not automatically better, broken or loaded by the game.",
            );
            if rows.len() == count {
                rows.push(row(DifferenceArea::Components, "Other inspected file records".into(), "Earlier file evidence".into(), "Recorded file evidence differs".into(), "Inspected wrapper or component metadata differs outside the content hashes shown here. Open each saved assessment to inspect its recorded files. No loaded version or performance effect is inferred."));
            }
        }
        if has(ChangeArea::System) {
            let system = |report: &AutomaticReport| {
                let mut fields = BTreeMap::new();
                fields.insert(
                    "Kernel".into(),
                    report
                        .system
                        .kernel
                        .as_deref()
                        .map_or_else(|| "Not recorded".into(), crate::numeric_version),
                );
                fields.insert(
                    "Desktop session".into(),
                    match report.system.session.as_deref() {
                        Some("wayland") => "Wayland",
                        Some("x11") => "X11",
                        _ => "Not recorded",
                    }
                    .into(),
                );
                if comparison
                    .changes
                    .iter()
                    .any(|c| c.area == ChangeArea::System && c.field == "gpus")
                {
                    let mut gpus: Vec<_> =
                        gsa_collect::collection::graphics_config::inventory(report)
                            .iter()
                            .map(|g| format!("{} · {}", g.title, g.driver))
                            .collect();
                    gpus.sort();
                    fields.insert(
                        "Installed GPUs and kernel drivers".into(),
                        if gpus.is_empty() {
                            "Not recorded".into()
                        } else {
                            gpus.join("\n")
                        },
                    );
                }
                fields
            };
            let count = rows.len();
            compare_values(
                &mut rows,
                DifferenceArea::System,
                system(old),
                system(new),
                "Recorded system context only. Kernel drivers and Vulkan manifest declarations do not identify the game's active user-space driver or capabilities.",
            );
            if rows.len() == count {
                rows.push(row(DifferenceArea::System, "System policy records".into(), "Earlier collected context".into(), "System context differs".into(), "CPU-policy or Vulkan manifest records differ. Inspect each saved assessment for the available context; no performance effect is inferred."));
            }
        }
        if has(ChangeArea::Coverage) {
            rows.push(row(DifferenceArea::Coverage, "Assessment coverage".into(), coverage(&old_view), coverage(&new_view),
                "Collection status, available sources, imported historical evidence or recorded gaps differ. The same gap count can contain different gaps. Availability differences must not be treated as proof of a changed setting."));
        }
        if has(ChangeArea::Knowledge) {
            rows.push(row(DifferenceArea::Guidance, "Knowledge used for advice".into(), knowledge(old), knowledge(new),
                "The application/catalog versions, source revisions or catalog hashes differ. Advice can change after a knowledge update even when the saved setup stays the same. Historical results retain their original recommendation records."));
        }
        if has(ChangeArea::Assessment) {
            let advice = |report: &AutomaticReport| {
                format!(
                    "{} published actions",
                    report.assessment.advice.as_ref().map_or(0, |a| a
                        .findings
                        .iter()
                        .filter(|f| f.action.is_some())
                        .count())
                )
            };
            rows.push(row(DifferenceArea::Guidance, "Recorded advice".into(), advice(old), advice(new),
                "Assessment records differ, possibly because evidence or knowledge changed. Matching action counts do not imply identical advice. Open the saved results to inspect the recorded conditions and sources. This is not a measurement of improvement."));
        }
        rows.sort_by_key(|r| r.area);
        Ok(Self {
            title: new_view.installation.title,
            before_id: before.id.clone(),
            after_id: after.id.clone(),
            before_ms: before.capture.finished_unix_ms,
            after_ms: after.capture.finished_unix_ms,
            before_status: old_view.status,
            after_status: new_view.status,
            complete,
            rows,
        })
    }
}
