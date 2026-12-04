//! Built-in, versioned catalog. Human review is recorded in metadata, never inferred.

use std::collections::BTreeSet;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::model::*;

pub const BUILTIN: &str = include_str!("../data/settings/catalog.toml");

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub id: String,
    pub version: u32,
    pub setting: SettingId,
    pub description: String,
    pub sources: Vec<String>,
    pub prerequisites: Vec<Requirement>,
    pub domain: ValueDomain,
    pub review: Option<Review>,
    #[serde(default)]
    pub evaluator: Evaluator,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Evaluator {
    #[default]
    Setting,
    SavedFrameGenerationExclusion,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunnerArtifacts {
    pub runner_revision: crate::versions::Revision,
    pub component_revision: crate::versions::Revision,
    pub archive_url: String,
    pub archive_sha256: crate::inspection::Digest,
    pub script_size: u64,
    pub script_sha256: crate::inspection::Digest,
    pub files: Vec<RunnerArtifact>,
    #[serde(default)]
    pub components: Vec<RunnerComponentArtifacts>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunnerComponentArtifacts {
    pub component: crate::collection::graphics::Component,
    pub source: String,
    pub revision: crate::versions::Revision,
    pub files: Vec<RunnerArtifact>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunnerArtifact {
    pub relative: String,
    pub architecture: crate::inspection::Architecture,
    pub size: u64,
    pub sha256: crate::inspection::Digest,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub version: String,
    pub sources: Vec<Source>,
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub runner_artifacts: Vec<RunnerArtifacts>,
}

impl Catalog {
    pub fn builtin() -> Result<Self, &'static str> {
        let catalog: Self = toml::from_str(BUILTIN).map_err(|_| "invalid built-in catalog")?;
        catalog.validate()?;
        Ok(catalog)
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        let source_ids: BTreeSet<_> = self.sources.iter().map(|s| s.id.as_str()).collect();
        if source_ids.len() != self.sources.len() || self.rules.is_empty() || self.rules.len() > 64
        {
            return Err("invalid catalog identities");
        }
        let rule_ids: BTreeSet<_> = self.rules.iter().map(|r| &r.id).collect();
        if rule_ids.len() != self.rules.len() {
            return Err("duplicate catalog rules");
        }
        for source in &self.sources {
            if crate::versions::Revision::try_from(source.revision.clone()).is_err()
                || !source.url.contains(&source.revision)
                || source.location.is_empty()
                || source.checked.is_empty()
            {
                return Err("catalog source is not pinned");
            }
        }
        for rule in &self.rules {
            if rule.evaluator == Evaluator::SavedFrameGenerationExclusion
                && (rule.setting != SettingId::ProtonVkd3dLowLatency
                    || rule.domain != ValueDomain::Boolean)
            {
                return Err("invalid frame-generation exclusion rule");
            }
            if rule.id.is_empty()
                || rule.id.len() > 128
                || !rule.id.bytes().all(|b| {
                    b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
                })
                || rule.version == 0
                || rule.sources.is_empty()
                || rule.sources.iter().collect::<BTreeSet<_>>().len() != rule.sources.len()
                || rule
                    .sources
                    .iter()
                    .any(|id| !source_ids.contains(id.as_str()))
            {
                return Err("catalog rule has missing sources");
            }
            let required: &[&str] = match rule.setting {
                SettingId::ProtonUseWined3d => &["S001"],
                _ => &["S002", "S003"],
            };
            if required
                .iter()
                .any(|id| !rule.sources.iter().any(|s| s == *id))
            {
                return Err("catalog rule omits evaluator sources");
            }
            if let Some(review) = &rule.review
                && (review.reviewer.trim().is_empty()
                    || review.date.is_empty()
                    || review.source_revisions.len() != rule.sources.len()
                    || rule.sources.iter().any(|id| {
                        !self.sources.iter().any(|source| {
                            &source.id == id
                                && review
                                    .source_revisions
                                    .get(id)
                                    .is_some_and(|revision| revision.as_str() == source.revision)
                        })
                    })
                    || review.frame_generation_variants.iter().any(|variant| {
                        matches!(
                            variant,
                            FrameGeneration::External | FrameGeneration::Disabled
                        )
                    }))
            {
                return Err("incomplete, stale or unsupported review record");
            }
        }
        if self.runner_artifacts.len() > 8 {
            return Err("too many runner references");
        }
        for reference in &self.runner_artifacts {
            let mut members = BTreeSet::new();
            if !reference
                .archive_url
                .starts_with("https://github.com/CachyOS/proton-cachyos/releases/download/")
                || reference.archive_sha256.as_str().len() != 64
                || reference.script_size == 0
                || reference.script_size > 2 * 1024 * 1024
                || !self
                    .sources
                    .iter()
                    .any(|s| s.id == "S002" && s.revision == reference.runner_revision.as_str())
                || !self
                    .sources
                    .iter()
                    .any(|s| s.id == "S003" && s.revision == reference.component_revision.as_str())
                || reference.files.len() != 4
                || reference.files.iter().any(|file| {
                    let Some(relative) = file
                        .relative
                        .strip_prefix("files/lib/wine/vkd3d-low-latency/")
                    else {
                        return true;
                    };
                    !members.insert(relative)
                        || file.size == 0
                        || file.size > crate::inspection::pe::MAX_FILE_BYTES
                        || !matches!(
                            (relative, file.architecture),
                            (
                                "i386-windows/d3d12.dll" | "i386-windows/d3d12core.dll",
                                crate::inspection::Architecture::X86
                            ) | (
                                "x86_64-windows/d3d12.dll" | "x86_64-windows/d3d12core.dll",
                                crate::inspection::Architecture::X86_64
                            )
                        )
                })
            {
                return Err("invalid runner artifact reference");
            }
            crate::collection::graphics::artifacts::validate(reference, &self.sources)?;
        }
        Ok(())
    }

    pub fn builtin_hash() -> String {
        format!("{:x}", Sha256::digest(BUILTIN.as_bytes()))
    }

    pub(crate) fn matches(
        &self,
        component: &ComponentIdentity,
        family: ComponentFamily,
        source: &str,
    ) -> bool {
        component.family == family
            && self.sources.iter().any(|s| {
                s.id == source
                    && component
                        .revision
                        .as_ref()
                        .is_some_and(|revision| revision.as_str() == s.revision)
            })
    }
}
