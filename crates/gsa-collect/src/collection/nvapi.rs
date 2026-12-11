//! Offline release identity and informational requirements, never runtime claims.
use super::{adapters::Configuration, model::*};
use crate::inspection::{Architecture, Digest, Unknown};
use gsa_core::model::{FactKind, Recommendation, Source};
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const BUILTIN: &str = include_str!("../../../../data/components/dxvk-nvapi.toml");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    version: String,
    reference_release: String,
    sources: Vec<Source>,
    releases: Vec<Release>,
    features: Vec<Feature>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Release {
    version: String,
    source: String,
    archive_url: String,
    archive_sha256: Digest,
    artifacts: Vec<Artifact>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    member: String,
    architecture: Architecture,
    size: u64,
    sha256: Digest,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Feature {
    id: String,
    description: String,
    sources: Vec<String>,
    requirements: Vec<String>,
}
impl Catalog {
    fn builtin() -> Result<Self, &'static str> {
        let catalog: Self =
            toml::from_str(BUILTIN).map_err(|_| "invalid NVAPI reference catalog")?;
        let sources: BTreeSet<_> = catalog.sources.iter().map(|s| &s.id).collect();
        let mut versions = BTreeSet::new();
        let mut hashes = BTreeSet::new();
        let mut archives = BTreeSet::new();
        let mut features = BTreeSet::new();
        if sources.len() != catalog.sources.len()
            || catalog.releases.is_empty()
            || catalog.releases.iter().any(|r| {
                !versions.insert(&r.version)
                    || !sources.contains(&r.source)
                    || !r
                        .archive_url
                        .starts_with("https://github.com/jp7677/dxvk-nvapi/releases/download/")
                    || !archives.insert(r.archive_sha256.as_str())
                    || r.artifacts.is_empty()
                    || r.artifacts.iter().any(|a| {
                        a.size == 0
                            || a.size > crate::inspection::pe::MAX_FILE_BYTES
                            || !matches!(
                                (a.member.as_str(), a.architecture),
                                ("./x32/nvapi.dll", Architecture::X86)
                                    | ("./x64/nvapi64.dll", Architecture::X86_64)
                                    | ("./arm64x/nvapi64.dll", Architecture::Aarch64)
                            )
                            || !hashes.insert(a.sha256.as_str())
                    })
            })
            || !versions.contains(&catalog.reference_release)
            || catalog.features.iter().any(|f| {
                !features.insert(&f.id)
                    || f.requirements.is_empty()
                    || f.sources.is_empty()
                    || f.sources.iter().any(|s| !sources.contains(s))
            })
        {
            return Err("inconsistent NVAPI reference catalog");
        }
        Ok(catalog)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(
    rename_all = "snake_case",
    tag = "kind",
    content = "value",
    deny_unknown_fields
)]
pub enum NvapiValue {
    Integer(u32),
    Empty,
    Nonempty,
    Unknown,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NvapiDeclaration {
    pub value: NvapiValue,
    pub source: String,
    pub kind: FactKind,
    pub sources: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NvapiMatch {
    pub version: String,
    pub source: String,
    /// Upstream archive member, never an inspected private path.
    pub artifact: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NvapiCopy {
    pub area: Area,
    pub slot: u32,
    pub kind: FactKind,
    /// Some only for an exact SHA-256 + size + architecture match with usable evidence.
    pub exact_release_artifact: Option<NvapiMatch>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NvapiFeatureContext {
    pub id: String,
    pub description: String,
    pub sources: Vec<String>,
    pub requirements: Vec<String>,
    pub applicability: Unknown,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NvapiReport {
    pub catalog_version: String,
    pub catalog_sha256: String,
    pub reference_release: String,
    pub copies: Vec<NvapiCopy>,
    pub declarations: BTreeMap<String, NvapiDeclaration>,
    pub features: Vec<NvapiFeatureContext>,
    pub effective_copy: Unknown,
    pub runtime_use: Unknown,
    pub recommendation: Recommendation,
}

pub(crate) fn is_key(key: &str) -> bool {
    matches!(
        key,
        "PROTON_FORCE_NVAPI"
            | "PROTON_DISABLE_NVAPI"
            | "DXVK_ENABLE_NVAPI"
            | "DXVK_NVAPI_ALLOW_OTHER_DRIVERS"
            | "DXVK_NVAPI_D3D12_NV_SHADER_EXTN"
            | "DXVK_NVAPI_VKREFLEX"
            | "DXVK_NVAPI_FAKE_VKREFLEX"
            | "DISABLE_DXVK_NVAPI_VKREFLEX"
            | "DXVK_NVAPI_DRIVER_VERSION"
    )
}

pub(super) fn declaration(config: &mut Configuration, key: &str, value: &str, source: &str) {
    if !is_key(key) {
        return;
    }
    let value = if value.is_empty() {
        NvapiValue::Empty
    } else if key == "DISABLE_DXVK_NVAPI_VKREFLEX" {
        // Even "0" disables the layer. Never export an arbitrary nonempty value.
        NvapiValue::Nonempty
    } else if key == "DXVK_NVAPI_DRIVER_VERSION" {
        if (3..=5).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_digit()) {
            value
                .parse::<u32>()
                .ok()
                .filter(|v| (100..=99999).contains(v))
                .map(NvapiValue::Integer)
                .unwrap_or(NvapiValue::Unknown)
        } else {
            NvapiValue::Unknown
        }
    } else {
        match value {
            "0" => NvapiValue::Integer(0),
            "1" => NvapiValue::Integer(1),
            _ => NvapiValue::Unknown,
        }
    };
    config.nvapi_declarations.insert(
        key.into(),
        NvapiDeclaration {
            value,
            source: source.into(),
            kind: FactKind::Configured,
            sources: vec!["N002".into()],
        },
    );
}

#[doc(hidden)]
pub fn assess_scoped(
    binaries: &[Binary],
    declarations: BTreeMap<String, NvapiDeclaration>,
    native_linux: bool,
) -> Result<(NvapiReport, Vec<Source>), &'static str> {
    let (mut report, sources) = assess(binaries, declarations)?;
    if native_linux {
        report.features.clear();
    }
    Ok((report, sources))
}

#[doc(hidden)]
pub fn assess(
    binaries: &[Binary],
    declarations: BTreeMap<String, NvapiDeclaration>,
) -> Result<(NvapiReport, Vec<Source>), &'static str> {
    let catalog = Catalog::builtin()?;
    let copies = binaries
        .iter()
        .filter(|b| b.role == "nvapi_component")
        .map(|b| {
            let file = &b.result;
            let matched = if file.issue.is_none() {
                catalog.releases.iter().find_map(|r| {
                    r.artifacts
                        .iter()
                        .find(|a| {
                            file.sha256.as_ref() == Some(&a.sha256)
                                && file.identity.as_ref().is_some_and(|i| i.size == a.size)
                                && file
                                    .evidence
                                    .as_ref()
                                    .is_some_and(|e| e.architecture == a.architecture)
                        })
                        .map(|a| NvapiMatch {
                            version: r.version.clone(),
                            source: r.source.clone(),
                            artifact: a.member.clone(),
                        })
                })
            } else {
                None
            };
            NvapiCopy {
                area: b.area,
                slot: file.slot,
                kind: FactKind::Included,
                exact_release_artifact: matched,
            }
        })
        .collect();
    Ok((
        NvapiReport {
            catalog_version: catalog.version,
            catalog_sha256: format!("{:x}", Sha256::digest(BUILTIN)),
            reference_release: catalog.reference_release,
            copies,
            declarations,
            features: catalog
                .features
                .into_iter()
                .map(|f| NvapiFeatureContext {
                    id: f.id,
                    description: f.description,
                    sources: f.sources,
                    requirements: f.requirements,
                    applicability: Unknown::Unknown,
                })
                .collect(),
            effective_copy: Unknown::Unknown,
            runtime_use: Unknown::Unknown,
            recommendation: Recommendation::InsufficientBasis,
        },
        catalog.sources,
    ))
}

#[cfg(test)]
#[path = "nvapi_tests.rs"]
mod tests;
