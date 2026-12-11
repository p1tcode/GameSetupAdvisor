//! Read-only host/game discovery, process guard, PE/ELF inspection,
//! opt-in launcher setup, mod remediation, and opt-in network lookups.

#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

pub mod collection;
pub mod guard;
pub mod inspection;
pub mod launcher_setup;
pub mod network;
pub mod providers;
pub mod remediation;

pub use gsa_core::{DISPLAY_NAME, TOOL_ID, VERSION};

/// Compatibility shim preserving `Catalog` and manual `report-v1` check rules
/// after retiring `data/settings/catalog.toml` and `src/catalog.rs`.
/// `runner_artifacts` and `sources` are loaded from `data/knowledge/components.toml`.
#[doc(hidden)]
pub mod catalog {
    use std::collections::BTreeSet;

    pub use crate::collection::capabilities::{
        RunnerArtifact, RunnerArtifacts, RunnerComponentArtifacts,
    };
    use gsa_core::model::*;

    #[derive(Clone, Debug)]
    pub struct Rule {
        pub id: String,
        pub version: u32,
        pub setting: SettingId,
        pub description: String,
        pub sources: Vec<String>,
        pub prerequisites: Vec<Requirement>,
        pub domain: ValueDomain,
        pub review: Option<Review>,
        pub evaluator: Evaluator,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum Evaluator {
        #[default]
        Setting,
        SavedFrameGenerationExclusion,
    }

    #[derive(Clone, Debug)]
    pub struct Catalog {
        pub version: String,
        pub sources: Vec<Source>,
        pub rules: Vec<Rule>,
        pub runner_artifacts: Vec<RunnerArtifacts>,
    }

    fn manual_rules() -> Vec<Rule> {
        vec![
            Rule {
                id: "proton.use_wined3d".into(),
                version: 1,
                setting: SettingId::ProtonUseWined3d,
                description: "Request the WineD3D renderer for supported Direct3D APIs.".into(),
                sources: vec!["S001".into()],
                prerequisites: vec![Requirement::PinnedRunner, Requirement::GraphicsApi],
                domain: ValueDomain::Boolean,
                review: None,
                evaluator: Evaluator::Setting,
            },
            Rule {
                id: "proton.vkd3d_low_latency".into(),
                version: 1,
                setting: SettingId::ProtonVkd3dLowLatency,
                description:
                    "Request the low-latency VKD3D component in the pinned CachyOS runner.".into(),
                sources: vec!["S002".into(), "S003".into()],
                prerequisites: vec![
                    Requirement::PinnedRunner,
                    Requirement::PinnedComponent,
                    Requirement::GraphicsApi,
                    Requirement::ComponentPresence,
                    Requirement::GameIntegration,
                    Requirement::FrameGenerationVariant,
                    Requirement::GpuVendor,
                ],
                domain: ValueDomain::Boolean,
                review: None,
                evaluator: Evaluator::Setting,
            },
            Rule {
                id: "vkd3d.low_latency_offset".into(),
                version: 1,
                setting: SettingId::Vkd3dLowLatencyOffset,
                description:
                    "Adjust the low-latency fork's frame-pacing offset in microseconds.".into(),
                sources: vec!["S002".into(), "S003".into()],
                prerequisites: vec![
                    Requirement::PinnedRunner,
                    Requirement::PinnedComponent,
                    Requirement::GraphicsApi,
                    Requirement::ComponentPresence,
                    Requirement::GameIntegration,
                    Requirement::FrameGenerationVariant,
                    Requirement::GpuVendor,
                ],
                domain: ValueDomain::Integer {
                    minimum: 0,
                    maximum: 500,
                    unit: "microseconds".into(),
                },
                review: None,
                evaluator: Evaluator::Setting,
            },
            Rule {
                id: "proton.vkd3d_low_latency.saved_frame_generation".into(),
                version: 2,
                setting: SettingId::ProtonVkd3dLowLatency,
                description: "Suspended candidate: the pinned fork's frame-generation limitation requires game-specific applicability review, including D3D12 and game-side low-latency integration.".into(),
                sources: vec!["S002".into(), "S003".into()],
                prerequisites: vec![
                    Requirement::PinnedRunnerScript,
                    Requirement::PinnedComponent,
                    Requirement::GraphicsApi,
                    Requirement::GameIntegration,
                    Requirement::SavedFrameGeneration,
                ],
                domain: ValueDomain::Boolean,
                review: None,
                evaluator: Evaluator::SavedFrameGenerationExclusion,
            },
        ]
    }

    impl Catalog {
        pub fn builtin() -> Result<Self, &'static str> {
            let version = crate::collection::capabilities::catalog_version()?.to_owned();
            let sources: Vec<Source> = crate::collection::capabilities::catalog_sources()?
                .iter()
                .filter(|s| !s.id.starts_with("CAP"))
                .cloned()
                .collect();
            let runner_artifacts = crate::collection::capabilities::runner_artifacts()?.to_vec();
            let catalog = Self {
                version,
                sources,
                rules: manual_rules(),
                runner_artifacts,
            };
            catalog.validate()?;
            Ok(catalog)
        }

        pub fn validate(&self) -> Result<(), &'static str> {
            let source_ids: BTreeSet<_> = self.sources.iter().map(|s| s.id.as_str()).collect();
            if source_ids.len() != self.sources.len() || self.rules.is_empty() {
                return Err("invalid catalog identities");
            }
            let rule_ids: BTreeSet<_> = self.rules.iter().map(|r| &r.id).collect();
            if rule_ids.len() != self.rules.len() {
                return Err("duplicate catalog rules");
            }
            for source in &self.sources {
                if gsa_core::versions::Revision::try_from(source.revision.clone()).is_err()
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
                        b.is_ascii_lowercase()
                            || b.is_ascii_digit()
                            || matches!(b, b'.' | b'_' | b'-')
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
                                    && review.source_revisions.get(id).is_some_and(|revision| {
                                        revision.as_str() == source.revision
                                    })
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
            crate::collection::capabilities::validate_runner_artifacts(
                &self.runner_artifacts,
                &self.sources,
            )?;
            Ok(())
        }

        pub fn builtin_hash() -> String {
            crate::collection::capabilities::builtin_hash().to_owned()
        }

        pub fn matches(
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
}
