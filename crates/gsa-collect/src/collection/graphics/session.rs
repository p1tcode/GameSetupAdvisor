//! Compare reported labels only. No label comparison authenticates loaded bytes.
use super::{Checkout, Component, Metadata};
use crate::{
    collection::{AnalysisStatus, AutomaticReport, session_log::ComponentKind},
    guard::GuardState,
};

#[derive(Clone, Debug)]
pub struct SessionComponent {
    pub value: String,
    pub comparison: &'static str,
    pub facts: Vec<String>,
}

/// A bounded git-describe label, including the known CachyOS `pcos` suffix.
/// Arbitrary branch/build names are deliberately not accepted or exported.
pub(crate) fn described_revision(label: &str) -> Option<&str> {
    if label.len() > 96 {
        return None;
    }
    let label = label.strip_suffix('+').unwrap_or(label);
    let mut parts = label.strip_prefix('v').unwrap_or(label).split('-');
    let version = parts.next()?;
    let numbers: Vec<_> = version.split('.').collect();
    if !(2..=3).contains(&numbers.len())
        || numbers.iter().any(|n| {
            n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) || n.parse::<u16>().is_err()
        })
    {
        return None;
    }
    let distance = parts.next()?;
    if distance.is_empty()
        || !distance.bytes().all(|b| b.is_ascii_digit())
        || distance.parse::<u32>().is_err()
    {
        return None;
    }
    let revision = parts.next()?.strip_prefix('g')?;
    if !(7..=40).contains(&revision.len())
        || !revision
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    match (parts.next(), parts.next(), parts.next()) {
        (None, None, None)
        | (Some("pcos" | "dirty"), None, None)
        | (Some("pcos"), Some("dirty"), None) => Some(revision),
        _ => None,
    }
}

fn comparison(component: Component, labels: &[&str], metadata: Option<&Metadata>) -> &'static str {
    if labels.is_empty() {
        return "Not reported in this log";
    }
    if labels.len() > 1 {
        return "Multiple session labels";
    }
    let Some(metadata) =
        metadata.filter(|m| matches!(m.checkout, Checkout::Recorded | Checkout::DifferentRevision))
    else {
        return "Runner build unavailable";
    };
    let label = labels[0];
    let revision = if component == Component::Vkd3dProton {
        Some(label.strip_suffix('+').unwrap_or(label))
    } else {
        described_revision(label)
    };
    if let Some(revision) = revision {
        return if metadata.revision.as_str().starts_with(revision) {
            "Revision prefix matches"
        } else {
            "Revision prefix differs"
        };
    }
    if component == Component::DxvkNvapi
        && ["cachyos-", "proton-", "GE-Proton", "experimental-"]
            .iter()
            .any(|p| label.starts_with(p))
    {
        return "Runner label only";
    }
    // Only a plain numeric release label can be compared with an exact tag.
    // A tag with a commit distance or a custom/dirty suffix is not that release.
    let clean = label.strip_prefix('v').unwrap_or(label);
    if clean
        .split('.')
        .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        && let Some(tag) = metadata
            .tag
            .as_ref()
            .filter(|t| t.commits_after_tag.is_none())
    {
        return if clean == tag.to_string() {
            "Release label matches"
        } else {
            "Release label differs"
        };
    }
    "Version labels not comparable"
}

pub fn session_component(
    report: &AutomaticReport,
    component: Component,
) -> Option<SessionComponent> {
    let log = report.inspection.session_log.as_ref()?;
    if report.native_scope()
        || !matches!(
            report.status,
            AnalysisStatus::Completed | AnalysisStatus::Partial
        )
        || report.guard.state != GuardState::Completed
        || report.guard.reason.is_some()
        || !log.valid()
        || report
            .assessment
            .advice_context
            .as_ref()
            .and_then(|c| c.steam_app_id)
            != Some(log.app_id)
    {
        return None;
    }
    let kind = match component {
        Component::Dxvk => ComponentKind::Dxvk,
        Component::Vkd3dProton => ComponentKind::Vkd3dProton,
        Component::DxvkNvapi => ComponentKind::DxvkNvapi,
    };
    let mut labels: Vec<_> = log
        .components
        .iter()
        .filter(|c| c.component == kind)
        .map(|c| c.label.as_str())
        .collect();
    labels.sort_unstable();
    labels.dedup();
    let mut records = report
        .runner
        .components
        .iter()
        .filter(|m| m.component == component);
    let metadata = records.next().filter(|_| records.next().is_none());
    let comparison = comparison(component, &labels, metadata);
    let value = match labels.as_slice() {
        [] => "Not reported".into(),
        [label] => (*label).into(),
        _ => format!("{} different labels", labels.len()),
    };
    let mut facts = vec![format!(
        "{} · Imported session: {value} · {comparison}",
        component.label()
    )];
    facts.extend(labels.iter().map(|label| format!("Session label: {label}")));
    if let Some(metadata) = metadata {
        facts.push(format!(
            "Selected runner's recorded revision: {}",
            metadata.revision.as_str()
        ));
    }
    facts.push("This compares reported source revisions or release labels, not DLL hashes. A matching prefix does not establish identical binaries, an unmodified build, the game's active renderer or a match to today's settings. A difference is not evidence of a broken setup; an older session or a custom component can explain it. Missing labels do not prove a component was unused. Multiple processes can contribute labels.".into());
    if labels
        .iter()
        .any(|label| label.ends_with('+') || label.ends_with("-dirty") || label.contains("-pcos"))
    {
        facts.push("The session label includes a custom-build or modified-source marker. It is preserved; a matching source prefix must not be interpreted as an unmodified upstream release.".into());
    }
    facts.push("C027 · Component log labels\nDXVK: https://github.com/doitsujin/dxvk/blob/a78a467cadb22bee928904290cf8e7921b121851/src/dxvk/dxvk_instance.cpp\nVKD3D build ID: https://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/libs/vkd3d/device.c\nVKD3D revision format: https://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/meson.build".into());
    Some(SessionComponent {
        value,
        comparison,
        facts,
    })
}
