use super::dsl::RuleBranch;
use gsa_collect::collection::Launcher;
use gsa_core::advice_model::*;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, sync::OnceLock};

const BUILTIN: &str = include_str!("../../../../data/knowledge/advice.toml");
const RULES_SYSTEM: &str = include_str!("../../../../data/knowledge/rules/system.toml");
const RULES_PACING: &str = include_str!("../../../../data/knowledge/rules/pacing.toml");
const RULES_PROTON: &str = include_str!("../../../../data/knowledge/rules/proton.toml");
const RULES_GRAPHICS: &str = include_str!("../../../../data/knowledge/rules/graphics.toml");
const RULES_CPU: &str = include_str!("../../../../data/knowledge/rules/cpu.toml");
const RULES_GAMES: &str = include_str!("../../../../data/knowledge/rules/games.toml");

const FRAGMENTS: &[&str] = &[
    RULES_SYSTEM,
    RULES_PACING,
    RULES_PROTON,
    RULES_GRAPHICS,
    RULES_CPU,
    RULES_GAMES,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
#[doc(hidden)]
pub enum Evaluator {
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
    BodycamDlssFrameGeneration,
    SteamWrapper,
    Proactive,
    Dsl,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[doc(hidden)]
pub struct Rule {
    pub id: String,
    pub version: u32,
    #[serde(default = "default_dsl_evaluator")]
    pub evaluator: Evaluator,
    #[serde(default)]
    pub custom_evaluator: Option<String>,
    #[serde(default)]
    pub launchers: Vec<String>,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub conflict_group: Option<String>,
    #[serde(default)]
    pub priority: i32,
    pub title: String,
    pub rationale: String,
    pub limitations: Vec<String>,
    pub sources: Vec<String>,
    pub review: Option<Review>,
    #[serde(default)]
    pub branches: Vec<RuleBranch>,
}

fn default_dsl_evaluator() -> Evaluator {
    Evaluator::Dsl
}

impl Rule {
    pub(crate) fn supports_launcher(&self, launcher: Launcher) -> bool {
        if launcher == Launcher::Manual {
            return false;
        }
        if self.launchers.is_empty() {
            return match launcher {
                Launcher::Steam => true,
                Launcher::Lutris => {
                    matches!(
                        self.evaluator,
                        Evaluator::StaleDriPrime
                            | Evaluator::StaleMesaDevice
                            | Evaluator::MesaShaderCache
                            | Evaluator::MesaSoftwareRendering
                            | Evaluator::VulkanDriverFilter
                            | Evaluator::Vkd3dDescriptorHeap
                            | Evaluator::Proactive
                            | Evaluator::Dsl
                            | Evaluator::NativeProtonDeclarations
                            | Evaluator::CyberpunkFrameGeneration
                            | Evaluator::BodycamDlssFrameGeneration
                            | Evaluator::Sm2FrameGenerationPacing
                            | Evaluator::Sm2UploadTrial
                    ) || self.id == "proton.renderer_default"
                }
                Launcher::Heroic | Launcher::Faugus | Launcher::Bottles | Launcher::Itch => {
                    matches!(
                        self.evaluator,
                        Evaluator::StaleDriPrime
                            | Evaluator::StaleMesaDevice
                            | Evaluator::MesaShaderCache
                            | Evaluator::MesaSoftwareRendering
                            | Evaluator::VulkanDriverFilter
                            | Evaluator::Vkd3dDescriptorHeap
                            | Evaluator::Proactive
                            | Evaluator::Dsl
                            | Evaluator::NativeProtonDeclarations
                            | Evaluator::CyberpunkFrameGeneration
                            | Evaluator::BodycamDlssFrameGeneration
                            | Evaluator::Sm2FrameGenerationPacing
                            | Evaluator::Sm2UploadTrial
                    )
                }
                Launcher::Manual => false,
            };
        }
        let needle = match launcher {
            Launcher::Steam => "steam",
            Launcher::Lutris => "lutris",
            Launcher::Heroic => "heroic",
            Launcher::Faugus => "faugus",
            Launcher::Bottles => "bottles",
            Launcher::Itch => "itch",
            Launcher::Manual => return false,
        };
        self.launchers
            .iter()
            .any(|l| l.eq_ignore_ascii_case(needle))
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[doc(hidden)]
pub struct Case {
    pub id: String,
    pub source: String,
    pub steam_app_id: u32,
    pub game_version: String,
    pub runner: String,
    pub runner_family: gsa_core::model::ComponentFamily,
    pub gpu: String,
    pub gpu_vendor: gsa_core::model::GpuVendor,
    pub driver: String,
    pub bottleneck: String,
    pub outcome: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleFragment {
    #[serde(default)]
    sources: Vec<Source>,
    #[serde(default)]
    rules: Vec<Rule>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
#[doc(hidden)]
pub struct Catalog {
    pub version: String,
    pub sources: Vec<Source>,
    pub rules: Vec<Rule>,
    pub cases: Vec<Case>,
}

static BUILTIN_CATALOG: OnceLock<Result<Catalog, &'static str>> = OnceLock::new();
static BUILTIN_HASH: OnceLock<String> = OnceLock::new();

impl Catalog {
    pub fn builtin_cached() -> Result<&'static Self, &'static str> {
        BUILTIN_CATALOG
            .get_or_init(|| {
                let mut c: Self = toml::from_str(BUILTIN).map_err(|_| "invalid advice catalog")?;
                for frag in FRAGMENTS {
                    let parsed: RuleFragment =
                        toml::from_str(frag).map_err(|_| "invalid modular advice rules")?;
                    c.sources.extend(parsed.sources);
                    c.rules.extend(parsed.rules);
                }
                c.validate()?;
                Ok(c)
            })
            .as_ref()
            .map_err(|e| *e)
    }

    pub fn builtin() -> Result<Self, &'static str> {
        Self::builtin_cached().cloned()
    }

    pub fn hash() -> String {
        BUILTIN_HASH
            .get_or_init(|| {
                let mut hasher = Sha256::new();
                hasher.update(BUILTIN.as_bytes());
                for frag in FRAGMENTS {
                    hasher.update(b"\n--fragment--\n");
                    hasher.update(frag.as_bytes());
                }
                format!("{:x}", hasher.finalize())
            })
            .clone()
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        let sources: BTreeSet<_> = self.sources.iter().map(|s| &s.id).collect();
        let mut ids = BTreeSet::new();
        if sources.len() != self.sources.len()
            || self.sources.iter().any(|s| {
                !s.url.starts_with("https://") || s.revision.is_empty() || s.scope.is_empty()
            })
            || self.rules.iter().any(|r| {
                !ids.insert(&r.id)
                    || r.version == 0
                    || r.sources.is_empty()
                    || r.sources.iter().any(|s| !sources.contains(s))
                    || (r.evaluator == Evaluator::Dsl
                        && (r.branches.is_empty() || r.custom_evaluator.is_some()))
                    || (r.evaluator != Evaluator::Dsl && !r.branches.is_empty())
                    || (r.evaluator == Evaluator::Proactive
                        && !super::proactive::has_handler(&r.id))
                    || (r.evaluator == Evaluator::ProtonDefault
                        && super::defaults::Check::from_rule(&r.id).is_none())
                    || (r.evaluator == Evaluator::SteamWrapper
                        && !matches!(
                            r.id.as_str(),
                            super::steam_wrappers::PLACEMENT | super::steam_wrappers::OVERLAY
                        ))
                    || r.launchers.iter().any(|l| {
                        !matches!(
                            l.to_ascii_lowercase().as_str(),
                            "steam" | "lutris" | "heroic" | "faugus" | "bottles" | "itch"
                        )
                    })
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
