//! Per-game Direct3D 12 evidence classification and optional documented exceptions.
//! Evaluates games from their own static PE imports and facts rather than a per-game database.
use super::Context;
use gsa_collect::{
    collection::{Area, AutomaticReport, vulkan_probe::VulkanDriverId},
    inspection::{Library, Symbol},
};
use gsa_core::model::GraphicsApi;
use serde::Deserialize;
use std::{collections::BTreeSet, sync::OnceLock};

const EXCEPTIONS_BUILTIN: &str = include_str!("../../../../data/knowledge/exceptions.toml");

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum D3d12Evidence {
    Documented {
        game: &'static str,
        source: &'static str,
    },
    StaticPeD3d12 {
        multi_api: bool,
        executable_imports: bool,
        bundled_dll: bool,
    },
    ConfirmedNonD3d12 {
        reason: &'static str,
    },
    Unknown,
}

/// Classify whether the assessed game uses Direct3D 12 from its own collected facts and PE imports.
pub(crate) fn classify_d3d12(report: &AutomaticReport, context: &Context) -> D3d12Evidence {
    if report.native_scope() {
        return D3d12Evidence::ConfirmedNonD3d12 {
            reason: "The launcher selects a native Linux build rather than Windows Direct3D 12.",
        };
    }
    let mut arg_api: Option<GraphicsApi> = None;
    let mut conflicting_args = false;
    for arg in &report.launch.chain.trailing_args {
        let lower = arg.to_ascii_lowercase();
        let next = if matches!(lower.as_str(), "-dx11" | "-d3d11" | "-force-d3d11") {
            Some(GraphicsApi::D3d11)
        } else if matches!(lower.as_str(), "-dx12" | "-d3d12" | "-force-d3d12") {
            Some(GraphicsApi::D3d12)
        } else if matches!(lower.as_str(), "-vulkan" | "-force-vulkan") {
            Some(GraphicsApi::Vulkan)
        } else {
            None
        };
        if let Some(api) = next {
            if let Some(prev) = arg_api
                && prev != api
            {
                conflicting_args = true;
            }
            arg_api = Some(api);
        }
    }
    if !conflicting_args && let Some(api) = arg_api {
        match api {
            GraphicsApi::D3d11 => {
                return D3d12Evidence::ConfirmedNonD3d12 {
                    reason: "Launch arguments explicitly request Direct3D 11 (-dx11/-d3d11) rather than Direct3D 12.",
                };
            }
            GraphicsApi::Vulkan => {
                return D3d12Evidence::ConfirmedNonD3d12 {
                    reason: "Launch arguments explicitly request Vulkan (-vulkan) rather than Direct3D 12.",
                };
            }
            GraphicsApi::D3d12 => {
                if let Some((game, source)) = super::graphics::d3d12_requirement(report, context) {
                    return D3d12Evidence::Documented { game, source };
                }
                return D3d12Evidence::StaticPeD3d12 {
                    multi_api: false,
                    executable_imports: true,
                    bundled_dll: false,
                };
            }
        }
    }
    match report.launch.facts.features.graphics_api.value {
        Some(GraphicsApi::D3d11) => {
            return D3d12Evidence::ConfirmedNonD3d12 {
                reason: "Collected game facts identify Direct3D 11 rather than Direct3D 12.",
            };
        }
        Some(GraphicsApi::Vulkan) => {
            return D3d12Evidence::ConfirmedNonD3d12 {
                reason: "Collected game facts identify native Vulkan rather than Direct3D 12.",
            };
        }
        Some(GraphicsApi::D3d12) => {
            if let Some((game, source)) = super::graphics::d3d12_requirement(report, context) {
                return D3d12Evidence::Documented { game, source };
            }
            return D3d12Evidence::StaticPeD3d12 {
                multi_api: false,
                executable_imports: true,
                bundled_dll: false,
            };
        }
        None => (),
    }

    if let Some((game, source)) = super::graphics::d3d12_requirement(report, context) {
        return D3d12Evidence::Documented { game, source };
    }

    let mut d3d12_imported = false;
    let mut d3d12_bundled = false;
    let mut other_api_imported = false;
    let mut game_binaries_inspected = 0usize;

    for binary in report
        .inspection
        .binaries
        .iter()
        .filter(|b| b.area == Area::Game && b.result.issue.is_none())
    {
        game_binaries_inspected += 1;
        if binary.role == "d3d12_component" {
            d3d12_bundled = true;
        }
        if let Some(evidence) = &binary.result.evidence {
            if evidence.imported_libraries.contains(&Library::D3d12)
                || evidence
                    .imported_symbols
                    .contains(&Symbol::D3d12CreateDevice)
            {
                d3d12_imported = true;
            }
            if evidence.imported_libraries.contains(&Library::D3d11)
                || evidence.imported_libraries.contains(&Library::D3d10)
                || evidence.imported_libraries.contains(&Library::D3d9)
                || evidence.imported_libraries.contains(&Library::D3d8)
                || evidence.imported_libraries.contains(&Library::OpenGl)
                || evidence
                    .imported_symbols
                    .contains(&Symbol::D3d11CreateDevice)
                || evidence.imported_libraries.contains(&Library::Vulkan)
                || evidence
                    .imported_symbols
                    .contains(&Symbol::VkGetInstanceProcAddr)
            {
                other_api_imported = true;
            }
        }
    }

    if d3d12_imported || d3d12_bundled {
        return D3d12Evidence::StaticPeD3d12 {
            multi_api: other_api_imported,
            executable_imports: d3d12_imported,
            bundled_dll: d3d12_bundled,
        };
    }

    let search_truncated = report.evidence.coverage.iter().any(|g| {
        g.area == Area::Game
            && matches!(
                g.source.as_str(),
                "binary_search"
                    | "binary_search_depth"
                    | "binary_candidates"
                    | "binary_collection_deadline"
            )
    });
    if game_binaries_inspected > 0 && other_api_imported && !search_truncated {
        return D3d12Evidence::ConfirmedNonD3d12 {
            reason: "Completed static PE inspection observed Direct3D 8-11, OpenGL, or Vulkan imports without Direct3D 12 imports or bundled Direct3D 12 libraries.",
        };
    }

    D3d12Evidence::Unknown
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExceptionCatalog {
    #[allow(dead_code)]
    version: String,
    sources: Vec<ExceptionSource>,
    entries: Vec<ExceptionEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExceptionSource {
    id: String,
    url: String,
    revision: String,
    #[allow(dead_code)]
    checked: String,
    scope: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExceptionEntry {
    pub id: String,
    pub feature: String,
    pub steam_app_id: u32,
    #[serde(default)]
    pub driver_ids: Vec<VulkanDriverId>,
    pub rationale: String,
    pub sources: Vec<String>,
    pub reviewed: bool,
}

static EXCEPTIONS_CACHE: OnceLock<Result<ExceptionCatalog, &'static str>> = OnceLock::new();

impl ExceptionCatalog {
    fn builtin() -> Result<&'static Self, &'static str> {
        EXCEPTIONS_CACHE
            .get_or_init(|| {
                let catalog: Self =
                    toml::from_str(EXCEPTIONS_BUILTIN).map_err(|_| "invalid exceptions catalog")?;
                let source_ids: BTreeSet<_> =
                    catalog.sources.iter().map(|s| s.id.as_str()).collect();
                if source_ids.len() != catalog.sources.len()
                    || catalog.sources.iter().any(|s| {
                        !s.url.starts_with("https://")
                            || s.revision.is_empty()
                            || s.scope.is_empty()
                    })
                    || catalog.entries.iter().any(|e| {
                        e.id.is_empty()
                            || e.feature.is_empty()
                            || e.rationale.is_empty()
                            || e.sources.is_empty()
                            || e.sources.iter().any(|s| !source_ids.contains(s.as_str()))
                    })
                {
                    return Err("invalid exceptions catalog");
                }
                Ok(catalog)
            })
            .as_ref()
            .map_err(|e| *e)
    }
}

/// Look up any reviewed exception for `(feature, steam_app_id)` matching the host drivers.
pub(crate) fn matching_exception(
    feature: &str,
    report: &AutomaticReport,
    context: &Context,
) -> Option<&'static ExceptionEntry> {
    let app_id = context.steam_app_id?;
    let catalog = ExceptionCatalog::builtin().ok()?;
    catalog.entries.iter().find(|entry| {
        entry.reviewed
            && entry.feature == feature
            && entry.steam_app_id == app_id
            && (entry.driver_ids.is_empty()
                || report
                    .system
                    .vulkan_devices
                    .iter()
                    .any(|d| entry.driver_ids.contains(&d.driver_id)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gsa_collect::{
        collection::{Binary, CollectionIssue, Gap},
        inspection::{Architecture, EvidenceKind, FileReport, PeEvidence, PeFormat, Unknown},
    };
    use std::collections::BTreeSet;

    fn pe_binary(role: &str, libs: &[Library], syms: &[Symbol]) -> Binary {
        Binary {
            area: Area::Game,
            role: role.into(),
            result: FileReport {
                slot: 1,
                identity: None,
                sha256: None,
                evidence: Some(PeEvidence {
                    format: PeFormat::Pe32Plus,
                    architecture: Architecture::X86_64,
                    kind: EvidenceKind::Included,
                    import_count: 1,
                    export_count: 0,
                    imported_libraries: libs.iter().copied().collect::<BTreeSet<_>>(),
                    imported_symbols: syms.iter().copied().collect::<BTreeSet<_>>(),
                    exported_symbols: BTreeSet::new(),
                    fixed_version: None,
                    configured_use: Unknown::Unknown,
                    runtime_use: Unknown::Unknown,
                    component_identity: Unknown::Unknown,
                }),
                issue: None,
            },
        }
    }

    #[test]
    fn exceptions_catalog_validates() {
        assert!(ExceptionCatalog::builtin().is_ok());
    }

    #[test]
    fn classifies_d3d12_multi_api_and_non_d3d12_from_pe_imports() {
        let mut r = gsa_collect::collection::test_fixtures::capture();
        r.inspection.binaries.clear();
        r.evidence.coverage.clear();
        let ctx = Context {
            steam_app_id: Some(999_999),
            ..Context::default()
        };
        assert_eq!(classify_d3d12(&r, &ctx), D3d12Evidence::Unknown);

        // D3D12-only executable
        r.inspection.binaries = vec![pe_binary(
            "executable",
            &[Library::D3d12],
            &[Symbol::D3d12CreateDevice],
        )];
        assert_eq!(
            classify_d3d12(&r, &ctx),
            D3d12Evidence::StaticPeD3d12 {
                multi_api: false,
                executable_imports: true,
                bundled_dll: false,
            }
        );

        // Multi-API executable (D3D11 + D3D12)
        r.inspection.binaries = vec![pe_binary(
            "executable",
            &[Library::D3d11, Library::D3d12],
            &[Symbol::D3d12CreateDevice],
        )];
        assert_eq!(
            classify_d3d12(&r, &ctx),
            D3d12Evidence::StaticPeD3d12 {
                multi_api: true,
                executable_imports: true,
                bundled_dll: false,
            }
        );

        // D3D11-only executable with complete search -> ConfirmedNonD3d12
        r.inspection.binaries = vec![pe_binary(
            "executable",
            &[Library::D3d11],
            &[Symbol::D3d11CreateDevice],
        )];
        assert!(matches!(
            classify_d3d12(&r, &ctx),
            D3d12Evidence::ConfirmedNonD3d12 { .. }
        ));

        // Same D3D11-only executable, but binary search was truncated -> Unknown (safe!)
        r.evidence.coverage.push(Gap {
            area: Area::Game,
            source: "binary_candidates".into(),
            issue: CollectionIssue::SelectionLimit,
        });
        assert_eq!(classify_d3d12(&r, &ctx), D3d12Evidence::Unknown);
    }
}
