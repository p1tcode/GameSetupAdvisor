//! Included DLL identity against a reviewed public archive, independent of version strings.
use super::Component;
use crate::{
    collection::{
        Area, AutomaticReport, Binary,
        capabilities::{
            RunnerArtifact, RunnerArtifacts, RunnerComponentArtifacts, catalog_sources,
            runner_artifacts,
        },
    },
    guard::GuardState,
    inspection::{Architecture, EvidenceKind, PeFormat},
};
use gsa_core::{
    model::{AnalysisStatus, Source},
    versions::Revision,
};
use std::collections::BTreeSet;

#[doc(hidden)]
pub fn role(component: Component) -> &'static str {
    match component {
        Component::Dxvk => "graphics_wrapper",
        Component::Vkd3dProton => "d3d12_component",
        Component::DxvkNvapi => "nvapi_component",
    }
}

pub(crate) fn validate(
    reference: &RunnerArtifacts,
    sources: &[Source],
) -> Result<(), &'static str> {
    let mut components = BTreeSet::new();
    let mut hashes = BTreeSet::new();
    for group in &reference.components {
        let mut members = BTreeSet::new();
        let expected = match group.component {
            Component::Dxvk => 8,
            Component::Vkd3dProton => 4,
            Component::DxvkNvapi => 2,
        };
        if !components.insert(group.component)
            || !sources.iter().any(|s| s.id == group.source && s.revision == group.revision.as_str())
            || group.files.len() != expected
            || group.files.iter().any(|file| {
                let parts: Vec<_> = file.relative.split('/').collect();
                let valid_member = matches!(parts.as_slice(), ["files", "lib", "wine", directory, arch, name]
                    if *directory == group.component.directory()
                    && matches!((*arch, file.architecture), ("i386-windows", Architecture::X86) | ("x86_64-windows", Architecture::X86_64))
                    && match group.component {
                        Component::Dxvk => matches!(*name, "d3d9.dll" | "d3d10core.dll" | "d3d11.dll" | "dxgi.dll"),
                        Component::Vkd3dProton => matches!(*name, "d3d12.dll" | "d3d12core.dll"),
                        Component::DxvkNvapi => matches!((*arch, *name), ("i386-windows", "nvapi.dll") | ("x86_64-windows", "nvapi64.dll")),
                    });
                !valid_member
                    || !members.insert(&file.relative)
                    || !hashes.insert(file.sha256.as_str())
                    || file.size == 0
                    || file.size > crate::inspection::pe::MAX_FILE_BYTES
            })
        {
            return Err("invalid standard component artifact reference");
        }
    }
    Ok(())
}

fn same(binary: &Binary, file: &RunnerArtifact) -> bool {
    binary.result.issue.is_none()
        && binary.result.sha256.as_ref() == Some(&file.sha256)
        && binary
            .result
            .identity
            .as_ref()
            .is_some_and(|i| i.size == file.size)
        && binary.result.evidence.as_ref().is_some_and(|e| {
            e.kind == EvidenceKind::Included
                && e.architecture == file.architecture
                && matches!(
                    (e.architecture, e.format),
                    (Architecture::X86, PeFormat::Pe32)
                        | (Architecture::X86_64, PeFormat::Pe32Plus)
                )
        })
}

#[derive(Clone, Debug)]
pub struct Identity {
    pub summary: String,
    pub facts: Vec<String>,
    /// All referenced standard DLLs, no duplicate or additional family candidates.
    /// This never establishes selected/loaded files or authenticates the whole runner.
    pub complete_revision: Option<Revision>,
}

fn matching<'a>(
    group: &'a RunnerComponentArtifacts,
    candidates: &[&Binary],
) -> Vec<(&'a RunnerArtifact, u32)> {
    group
        .files
        .iter()
        .filter_map(|file| {
            let matches: Vec<_> = candidates
                .iter()
                .filter(|binary| same(binary, file))
                .collect();
            match matches.as_slice() {
                [binary] => Some((file, binary.result.slot)),
                _ => None,
            }
        })
        .collect()
}

pub fn identify(report: &AutomaticReport, component: Component) -> Identity {
    let mut identity = Identity {
        summary: "File identity unverified".into(),
        facts: vec!["Installed-file check uses full SHA-256, file size and PE architecture/format against an official release archive. Version labels and PE fixed-version fields alone cannot establish this match. Included files are not proof of the selected renderer, loaded DLLs, compatibility or performance.".into()],
        complete_revision: None,
    };
    if report.guard.state != GuardState::Completed
        || report.guard.reason.is_some()
        || !matches!(
            report.status,
            AnalysisStatus::Completed | AnalysisStatus::Partial
        )
        || report.native_scope()
    {
        identity.summary = "File verification unavailable".into();
        identity.facts.push("A completed, guarded Windows-game assessment is required. Retained evidence from an interrupted attempt is not promoted into component verification.".into());
        return identity;
    }
    let Ok(artifacts_list) = runner_artifacts() else {
        return identity;
    };
    let Ok(sources_list) = catalog_sources() else {
        return identity;
    };
    let candidates: Vec<_> = report
        .inspection
        .binaries
        .iter()
        .filter(|b| b.area == Area::Runner && b.role == role(component))
        .collect();
    let unique_slots: BTreeSet<_> = report
        .inspection
        .binaries
        .iter()
        .map(|b| b.result.slot)
        .collect();
    if unique_slots.len() != report.inspection.binaries.len() {
        identity
            .facts
            .push("Duplicate file slots prevent unambiguous artifact matching.".into());
        return identity;
    }
    let mut matches = Vec::new();
    for archive in artifacts_list {
        for group in archive
            .components
            .iter()
            .filter(|g| g.component == component)
        {
            let files = matching(group, &candidates);
            if !files.is_empty() {
                matches.push((archive, group, files));
            }
        }
    }
    let [(archive, group, files)] = matches.as_slice() else {
        identity.facts.push(if matches.is_empty() {
            "No unique reference DLL match was established. A custom, newer, uninspected or otherwise unrecognized file is not evidence of corruption or a broken setting."
        } else {
            "The collected files match more than one archive reference. Component-wide identity is unresolved."
        }.into());
        return identity;
    };
    identity.summary = format!(
        "{} of {} reference DLLs matched",
        files.len(),
        group.files.len()
    );
    identity.facts.push(format!("{} · {}. {} selected-runner files were inspected for this component. Unmatched or uninspected members stay unverified.", component.label(), identity.summary, candidates.len()));
    identity.facts.push(format!("Reference source revision: {}. This is the revision recorded by the release tree; the file match identifies the packaged artifact, not a reproducible-build proof.", group.revision.as_str()));
    for (file, slot) in files {
        identity.facts.push(format!(
            "Runner file {slot}: {}\nSize: {} bytes · SHA-256: {}",
            file.relative,
            file.size,
            file.sha256.as_str()
        ));
    }
    if files.len() == group.files.len() && candidates.len() == files.len() {
        identity.complete_revision = Some(group.revision.clone());
    }
    if let Some(metadata) = report
        .runner
        .components
        .iter()
        .find(|m| m.component == component)
        && metadata.revision != group.revision
    {
        identity.facts.push("The runner's version-file revision differs from this artifact reference. Keep the reported version and exact file match separate; neither identifies other uninspected files.".into());
    }
    identity.facts.push(format!(
        "Official archive: {}\nArchive SHA-256: {}\nRunner release revision: {}",
        archive.archive_url,
        archive.archive_sha256.as_str(),
        archive.runner_revision.as_str()
    ));
    if let Some(source) = sources_list.iter().find(|s| s.id == group.source) {
        identity.facts.push(format!(
            "{} · {}\nRevision: {}",
            source.id, source.url, source.revision
        ));
    }
    identity
}
