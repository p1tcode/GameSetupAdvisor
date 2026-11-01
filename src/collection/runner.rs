//! Exact entry-script and bundled alternate-DLL identity, never whole-runner identity.
use super::{
    adapters::{Collector, Configuration},
    io::Host,
    model::*,
};
use crate::{catalog::Catalog, model::*, versions::VersionLabel};
use sha2::{Digest as _, Sha256};
use std::path::Path;

pub(super) fn metadata<H: Host>(c: &mut Collector<'_, H>, root: &Path, config: &mut Configuration) {
    if let Ok(bytes) = c.bytes(&root.join("version"), Area::Runner, "runner.version") {
        let tokens: Vec<_> = std::str::from_utf8(&bytes)
            .unwrap_or("")
            .split_whitespace()
            .collect();
        if let [stamp, token] = tokens.as_slice()
            && stamp.parse::<u64>().is_ok()
        {
            let (family, label) = if let Some(label) = token.strip_prefix("cachyos-") {
                // The installed label is major.minor-YYYYMMDD-channel; the
                // comparison model uses major.minor.YYYYMMDD-channel.
                (ComponentFamily::CachyosProton, label.replacen('-', ".", 1))
            } else if let Some(label) = token.strip_prefix("proton-") {
                (ComponentFamily::ValveProton, label.to_owned())
            } else {
                (ComponentFamily::Unknown, (*token).to_owned())
            };
            if let Ok(version) = VersionLabel::new(&label)
                && version.compare(family, &version, family).is_some()
            {
                config.profile.runner = ComponentIdentity {
                    family,
                    version,
                    revision: None,
                    origin: Origin::RunnerMetadata,
                };
            }
        }
    }
    let Ok(catalog) = Catalog::builtin() else {
        return;
    };
    if let Ok(Some(bytes)) =
        c.optional_bytes(&root.join("proton"), Area::Runner, "runner.entry_script")
    {
        if let Some(observation) = c.observations.last_mut() {
            observation.kind = FactKind::Included;
        }
        let hash = format!("{:x}", Sha256::digest(&bytes));
        let matches: Vec<_> = catalog
            .runner_artifacts
            .iter()
            .filter(|r| r.script_size == bytes.len() as u64 && r.script_sha256.as_str() == hash)
            .collect();
        if let [reference] = matches.as_slice() {
            config.profile.runner_script = Some(ComponentIdentity {
                family: ComponentFamily::CachyosProton,
                version: VersionLabel::default(),
                revision: Some(reference.runner_revision.clone()),
                origin: Origin::RunnerMetadata,
            });
        }
    }
}

pub(super) fn identify_bundled(config: &mut Configuration, binaries: &[Binary]) {
    let Ok(catalog) = Catalog::builtin() else {
        return;
    };
    let matches: Vec<_> = catalog
        .runner_artifacts
        .iter()
        .filter(|reference| {
            reference.files.iter().all(|expected| {
                // These roles are assigned only to the two known alternate-component directories.
                let role = if expected.relative.ends_with("/d3d12core.dll") {
                    "low_latency_d3d12core"
                } else {
                    "low_latency_d3d12"
                };
                let candidates: Vec<_> = binaries
                    .iter()
                    .filter(|b| {
                        b.area == Area::Runner
                            && b.role == role
                            && b.result
                                .evidence
                                .as_ref()
                                .is_some_and(|e| e.architecture == expected.architecture)
                    })
                    .collect();
                matches!(candidates.as_slice(), [b] if b.result.issue.is_none()
                && b.result.sha256.as_ref() == Some(&expected.sha256)
                && b.result.identity.as_ref().is_some_and(|i| i.size == expected.size))
            })
        })
        .collect();
    if let [reference] = matches.as_slice() {
        config.profile.bundled_low_latency = Some(ComponentIdentity {
            family: ComponentFamily::Vkd3dLowLatency,
            version: VersionLabel::default(),
            revision: Some(reference.component_revision.clone()),
            origin: Origin::BinaryInspection,
        });
        config.profile.features.low_latency_component = Fact {
            value: Some(true),
            origin: Origin::BinaryInspection,
            kind: FactKind::Included,
        };
    }
}
