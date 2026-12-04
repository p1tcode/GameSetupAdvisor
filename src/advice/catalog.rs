use super::model::*;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

const BUILTIN: &str = include_str!("../../data/knowledge/advice.toml");

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Evaluator {
    Cs2Latency,
    NativeProtonDeclarations,
    LegacyNvapi,
    Sm2UploadTrial,
    MesaShaderCache,
    Vkd3dShaderCache,
    Vkd3dDescriptorHeap,
    Wined3dLowLatency,
    Sm2FrameGenerationPacing,
    VulkanDriverFilter,
    MesaSoftwareRendering,
    CpuPriorityOverlap,
    CpuPowerOverlap,
    FalcondOverlap,
    StaleDriPrime,
    StaleMesaDevice,
    ProtonDefault,
    CyberpunkFrameGeneration,
    SteamWrapper,
    Proactive,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rule {
    pub id: String,
    pub version: u32,
    pub evaluator: Evaluator,
    pub title: String,
    pub rationale: String,
    pub limitations: Vec<String>,
    pub sources: Vec<String>,
    pub review: Option<Review>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Case {
    pub id: String,
    pub source: String,
    pub steam_app_id: u32,
    pub game_version: String,
    pub runner: String,
    pub runner_family: crate::model::ComponentFamily,
    pub gpu: String,
    pub gpu_vendor: crate::model::GpuVendor,
    pub driver: String,
    pub bottleneck: String,
    pub outcome: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Catalog {
    pub version: String,
    pub sources: Vec<Source>,
    pub rules: Vec<Rule>,
    pub cases: Vec<Case>,
}
impl Catalog {
    pub fn builtin() -> Result<Self, &'static str> {
        let c: Self = toml::from_str(BUILTIN).map_err(|_| "invalid advice catalog")?;
        c.validate()?;
        Ok(c)
    }
    pub fn hash() -> String {
        format!("{:x}", Sha256::digest(BUILTIN.as_bytes()))
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        let sources: BTreeSet<_> = self.sources.iter().map(|s| &s.id).collect();
        let mut ids = BTreeSet::new();
        if sources.len() != self.sources.len()
            || self.rules.len() > 64
            || self.sources.iter().any(|s| {
                !s.url.starts_with("https://") || s.revision.is_empty() || s.scope.is_empty()
            })
            || self.rules.iter().any(|r| {
                !ids.insert(&r.id)
                    || r.version == 0
                    || r.sources.is_empty()
                    || r.sources.iter().any(|s| !sources.contains(s))
                    || r.review.as_ref().is_some_and(|v| {
                        v.reviewer.is_empty()
                            || v.date.is_empty()
                            || v.source_revisions.len() != r.sources.len()
                            || r.sources.iter().any(|id| {
                                self.sources
                                    .iter()
                                    .find(|s| &s.id == id)
                                    .is_none_or(|s| v.source_revisions.get(id) != Some(&s.revision))
                            })
                    })
            })
        {
            return Err("inconsistent advice rules or review");
        }
        let mut cases = BTreeSet::new();
        if self
            .cases
            .iter()
            .any(|c| !cases.insert(&c.id) || !sources.contains(&c.source) || c.steam_app_id == 0)
        {
            return Err("inconsistent advice cases");
        }
        Ok(())
    }
}
