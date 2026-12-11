//! Component, runner-artifact, and Vulkan driver capability evaluation from collected evidence.
//! Keeps artifact-verified DLL matches distinct from runner version-file metadata.
use super::{
    AutomaticReport,
    graphics::{Checkout, Component, artifacts},
    graphics_config::{self, Key},
    vulkan_probe::{VulkanDevice, VulkanExtension},
};
use gsa_core::model::{EvidenceStrength, GpuVendor, Source};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, sync::OnceLock};

const BUILTIN: &str = include_str!("../../../../data/knowledge/components.toml");

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunnerArtifacts {
    pub runner_revision: gsa_core::versions::Revision,
    pub component_revision: gsa_core::versions::Revision,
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
    pub component: Component,
    pub source: String,
    pub revision: gsa_core::versions::Revision,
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

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ComponentCatalog {
    version: String,
    sources: Vec<CatalogSource>,
    capabilities: Vec<CapabilityEntry>,
    #[serde(default)]
    runner_artifacts: Vec<RunnerArtifacts>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogSource {
    id: String,
    url: String,
    revision: String,
    checked: String,
    strength: EvidenceStrength,
    #[serde(default)]
    scope: String,
    #[serde(default)]
    location: String,
}

impl CatalogSource {
    fn to_source(&self) -> Source {
        Source {
            id: self.id.clone(),
            url: self.url.clone(),
            revision: self.revision.clone(),
            location: if self.location.is_empty() {
                self.scope.clone()
            } else {
                self.location.clone()
            },
            checked: self.checked.clone(),
            strength: self.strength,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CapabilityEntry {
    id: String,
    component: Component,
    min_major: u16,
    min_minor: u16,
    known_supporting_revisions: Vec<String>,
    required_vulkan_extension: VulkanExtension,
    sources: Vec<String>,
}

struct CachedComponents {
    catalog: ComponentCatalog,
    sources: Vec<Source>,
}

static BUILTIN_CACHE: OnceLock<Result<CachedComponents, &'static str>> = OnceLock::new();
static BUILTIN_HASH: OnceLock<String> = OnceLock::new();

impl ComponentCatalog {
    fn parse_builtin() -> Result<CachedComponents, &'static str> {
        let catalog: Self = toml::from_str(BUILTIN).map_err(|_| "invalid components catalog")?;
        let source_ids: BTreeSet<_> = catalog.sources.iter().map(|s| s.id.as_str()).collect();
        if source_ids.len() != catalog.sources.len()
            || catalog.sources.iter().any(|s| {
                !s.url.starts_with("https://")
                    || s.revision.is_empty()
                    || (s.scope.is_empty() && s.location.is_empty())
            })
            || catalog.capabilities.iter().any(|c| {
                c.id.is_empty()
                    || c.sources.is_empty()
                    || c.sources.iter().any(|id| !source_ids.contains(id.as_str()))
            })
        {
            return Err("invalid components catalog");
        }
        let sources: Vec<Source> = catalog
            .sources
            .iter()
            .map(CatalogSource::to_source)
            .collect();
        validate_runner_artifacts(&catalog.runner_artifacts, &sources)?;
        Ok(CachedComponents { catalog, sources })
    }

    fn cached() -> Result<&'static CachedComponents, &'static str> {
        BUILTIN_CACHE
            .get_or_init(Self::parse_builtin)
            .as_ref()
            .map_err(|e| *e)
    }

    fn capability(&self, id: &str) -> Option<&CapabilityEntry> {
        self.capabilities.iter().find(|c| c.id == id)
    }
}

pub fn validate_runner_artifacts(
    runner_artifacts: &[RunnerArtifacts],
    sources: &[Source],
) -> Result<(), &'static str> {
    if runner_artifacts.len() > 8 {
        return Err("too many runner references");
    }
    for reference in runner_artifacts {
        let mut members = BTreeSet::new();
        if !reference
            .archive_url
            .starts_with("https://github.com/CachyOS/proton-cachyos/releases/download/")
            || reference.archive_sha256.as_str().len() != 64
            || reference.script_size == 0
            || reference.script_size > 2 * 1024 * 1024
            || !sources
                .iter()
                .any(|s| s.id == "S002" && s.revision == reference.runner_revision.as_str())
            || !sources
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
        artifacts::validate(reference, sources)?;
    }
    Ok(())
}

pub fn runner_artifacts() -> Result<&'static [RunnerArtifacts], &'static str> {
    Ok(&ComponentCatalog::cached()?.catalog.runner_artifacts)
}

pub fn catalog_sources() -> Result<&'static [Source], &'static str> {
    Ok(&ComponentCatalog::cached()?.sources)
}

pub fn catalog_version() -> Result<&'static str, &'static str> {
    Ok(&ComponentCatalog::cached()?.catalog.version)
}

pub fn builtin_hash() -> &'static str {
    BUILTIN_HASH.get_or_init(|| format!("{:x}", Sha256::digest(BUILTIN.as_bytes())))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComponentSupport {
    /// Cryptographically matched all component DLLs against a known supporting revision.
    VerifiedSupported { revision: String },
    /// Runner's packaged component `version` file reports a supporting tag or revision.
    MetadataSupported { label: String },
    /// Runner's packaged component `version` file reports a release predating this capability.
    Unsupported { label: String },
    /// Component build could not be determined or falls in an ambiguous pre-release range.
    Unknown,
}

impl ComponentSupport {
    pub fn is_supported(&self) -> bool {
        matches!(
            self,
            Self::VerifiedSupported { .. } | Self::MetadataSupported { .. }
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DriverSupport {
    /// Selected GPU (or every detected hardware Vulkan GPU) exposes the required extension.
    Supported {
        devices_checked: usize,
        isolated_by_selector: bool,
    },
    /// Selected GPU (or every detected hardware Vulkan GPU) lacks the required extension.
    Unsupported {
        devices_checked: usize,
        isolated_by_selector: bool,
    },
    /// Multiple hardware Vulkan GPUs disagree and no resolved PCI selector isolates one.
    Ambiguous { supporting: usize, total: usize },
    /// No user-space Vulkan probe evidence was collected.
    Unknown,
}

/// Evaluate whether the selected runner's VKD3D-Proton component supports `descriptor_heap`.
pub fn vkd3d_descriptor_heap_support(report: &AutomaticReport) -> ComponentSupport {
    let Ok(cached) = ComponentCatalog::cached() else {
        return ComponentSupport::Unknown;
    };
    let Some(entry) = cached.catalog.capability("vkd3d.descriptor_heap") else {
        return ComponentSupport::Unknown;
    };
    let supports_rev = |rev: &str| entry.known_supporting_revisions.iter().any(|r| r == rev);

    // 1. Check artifact-verified low-latency alternate bundle when explicitly requested.
    let low_latency_requested = report
        .launch
        .facts
        .environment
        .get(&gsa_core::model::EnvironmentKey::Vkd3dLowLatency)
        .and_then(|f| f.value.as_ref())
        == Some(&gsa_core::model::SettingValue::Boolean(true));
    if low_latency_requested
        && let Some(bundled) = &report.launch.facts.bundled_low_latency
        && let Some(rev) = &bundled.revision
        && supports_rev(rev.as_str())
    {
        return ComponentSupport::VerifiedSupported {
            revision: rev.as_str().to_owned(),
        };
    }

    // 2. Check artifact-verified standard VKD3D-Proton DLLs.
    if let Some(rev) = artifacts::identify(report, entry.component).complete_revision
        && supports_rev(rev.as_str())
    {
        return ComponentSupport::VerifiedSupported {
            revision: rev.as_str().to_owned(),
        };
    }

    // 3. Fall back to runner's packaged `files/lib/wine/vkd3d-proton/version` metadata.
    let Some(meta) = report
        .runner
        .components
        .iter()
        .find(|m| m.component == entry.component)
    else {
        return ComponentSupport::Unknown;
    };
    if matches!(
        meta.checkout,
        Checkout::Uninitialized | Checkout::Conflicted
    ) {
        return ComponentSupport::Unknown;
    }
    if supports_rev(meta.revision.as_str()) {
        return ComponentSupport::MetadataSupported {
            label: meta.value(),
        };
    }
    if let Some(tag) = &meta.tag {
        if (tag.major, tag.minor) >= (entry.min_major, entry.min_minor) {
            return ComponentSupport::MetadataSupported {
                label: tag.to_string(),
            };
        }
        // Strictly older major version, or an exact release tag below the minimum
        // (with no post-tag commits that could include a backport/master merge).
        if tag.major < entry.min_major || tag.commits_after_tag.is_none() {
            return ComponentSupport::Unsupported {
                label: tag.to_string(),
            };
        }
    }
    ComponentSupport::Unknown
}

/// Returns `true` when the selected runner's VKD3D-Proton metadata reports v3.2+,
/// where `descriptor_heap` may be enabled by default and requires `no_descriptor_heap` to opt out.
pub fn vkd3d_descriptor_heap_default_on(report: &AutomaticReport) -> bool {
    report
        .runner
        .components
        .iter()
        .find(|m| m.component == Component::Vkd3dProton)
        .filter(|m| !matches!(m.checkout, Checkout::Uninitialized | Checkout::Conflicted))
        .and_then(|m| m.tag.as_ref())
        .is_some_and(|tag| (tag.major, tag.minor) >= (3, 2))
}

fn parse_pci_selector(report: &AutomaticReport) -> Option<(GpuVendor, String)> {
    let settings = graphics_config::settings(report);
    let mut targets = Vec::new();
    for key in [Key::MesaDevice, Key::DriPrime] {
        let Some(setting) = settings.iter().find(|s| s.key == key) else {
            continue;
        };
        if !setting.resolved || setting.disabled || setting.repeated {
            return None;
        }
        let value = setting.value.as_deref()?;
        let trimmed = value.trim_end_matches('!');
        let (vendor_hex, device_hex) = trimmed.split_once(':')?;
        let vendor = match u16::from_str_radix(vendor_hex, 16).ok()? {
            0x10de => GpuVendor::Nvidia,
            0x1002 => GpuVendor::Amd,
            0x8086 => GpuVendor::Intel,
            _ => return None,
        };
        let pci = device_hex.to_ascii_lowercase();
        targets.push((vendor, pci));
    }
    match targets.as_slice() {
        [(vendor, pci)] => Some((*vendor, pci.clone())),
        _ => None,
    }
}

fn selector_device<'a>(
    report: &AutomaticReport,
    devices: &'a [&VulkanDevice],
) -> Option<&'a VulkanDevice> {
    let (vendor, pci) = parse_pci_selector(report)?;
    let matches: Vec<_> = devices
        .iter()
        .copied()
        .filter(|d| d.vendor == vendor && d.pci_device == pci)
        .collect();
    match matches.as_slice() {
        [only] => Some(*only),
        _ => None,
    }
}

/// Return the GPU vendor explicitly isolated by a resolved PCI selector (`MESA_VK_DEVICE_SELECT` or `DRI_PRIME`).
pub fn selected_gpu_vendor(report: &AutomaticReport) -> Option<GpuVendor> {
    if !report.system.vulkan_devices.is_empty() {
        let hardware: Vec<_> = report
            .system
            .vulkan_devices
            .iter()
            .filter(|d| d.is_hardware())
            .collect();
        let pool: Vec<_> = if hardware.is_empty() {
            report.system.vulkan_devices.iter().collect()
        } else {
            hardware
        };
        return selector_device(report, &pool).map(|d| d.vendor);
    }
    let (vendor, pci) = parse_pci_selector(report)?;
    let matches: Vec<_> = report
        .system
        .gpus
        .iter()
        .filter(|g| g.vendor == vendor && g.pci_device.eq_ignore_ascii_case(&pci))
        .collect();
    match matches.as_slice() {
        [only] => Some(only.vendor),
        _ => None,
    }
}

/// Evaluate whether the host's user-space Vulkan driver exposes `extension`.
pub fn vulkan_extension_support(
    report: &AutomaticReport,
    extension: VulkanExtension,
) -> DriverSupport {
    if report.system.vulkan_devices.is_empty() {
        return DriverSupport::Unknown;
    }
    let hardware: Vec<_> = report
        .system
        .vulkan_devices
        .iter()
        .filter(|d| d.is_hardware())
        .collect();
    let pool: Vec<_> = if hardware.is_empty() {
        report.system.vulkan_devices.iter().collect()
    } else {
        hardware
    };

    if let Some(selected) = selector_device(report, &pool) {
        return if selected.has_extension(extension) {
            DriverSupport::Supported {
                devices_checked: 1,
                isolated_by_selector: true,
            }
        } else {
            DriverSupport::Unsupported {
                devices_checked: 1,
                isolated_by_selector: true,
            }
        };
    }

    let supporting = pool.iter().filter(|d| d.has_extension(extension)).count();
    let total = pool.len();
    if supporting == total {
        DriverSupport::Supported {
            devices_checked: total,
            isolated_by_selector: false,
        }
    } else if supporting == 0 {
        DriverSupport::Unsupported {
            devices_checked: total,
            isolated_by_selector: false,
        }
    } else {
        DriverSupport::Ambiguous { supporting, total }
    }
}

pub fn descriptor_heap_vulkan_support(report: &AutomaticReport) -> DriverSupport {
    let Ok(cached) = ComponentCatalog::cached() else {
        return DriverSupport::Unknown;
    };
    let Some(entry) = cached.catalog.capability("vkd3d.descriptor_heap") else {
        return DriverSupport::Unknown;
    };
    vulkan_extension_support(report, entry.required_vulkan_extension)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::{
        graphics::{Metadata, Tag},
        pacing::{Origin, Selection},
        vulkan_probe::VulkanDriverId,
    };
    use gsa_core::versions::Revision;

    fn dummy_report() -> AutomaticReport {
        let mut r = crate::collection::test_fixtures::capture();
        r.runner.components.clear();
        r.system.vulkan_devices.clear();
        r
    }

    fn rev(ch: char) -> Revision {
        Revision::try_from(ch.to_string().repeat(40)).unwrap()
    }

    fn device(
        vendor: GpuVendor,
        pci: &str,
        driver_id: VulkanDriverId,
        has_heap: bool,
    ) -> VulkanDevice {
        VulkanDevice {
            vendor,
            pci_device: pci.into(),
            api_version: "1.4.357".into(),
            driver_id,
            driver_version: Some("1.0.0".into()),
            extensions: if has_heap {
                vec![VulkanExtension::ExtDescriptorHeap]
            } else {
                Vec::new()
            },
        }
    }

    #[test]
    fn builtin_components_catalog_validates() {
        let cached = ComponentCatalog::cached().unwrap();
        let cap = cached.catalog.capability("vkd3d.descriptor_heap").unwrap();
        assert_eq!(cap.min_major, 3);
        assert_eq!(cap.min_minor, 1);
        assert_eq!(
            cap.required_vulkan_extension,
            VulkanExtension::ExtDescriptorHeap
        );
        assert!(!cached.catalog.runner_artifacts.is_empty());
    }

    #[test]
    fn vkd3d_support_distinguishes_supported_unsupported_and_ambiguous_tags() {
        let mut r = dummy_report();
        assert_eq!(vkd3d_descriptor_heap_support(&r), ComponentSupport::Unknown);

        // v3.1 release -> MetadataSupported
        r.runner.components = vec![Metadata {
            component: Component::Vkd3dProton,
            revision: rev('a'),
            tag: Some(Tag {
                major: 3,
                minor: 1,
                patch: None,
                commits_after_tag: None,
            }),
            checkout: Checkout::Recorded,
        }];
        assert!(matches!(
            vkd3d_descriptor_heap_support(&r),
            ComponentSupport::MetadataSupported { .. }
        ));

        // v3.0 exact release -> Unsupported
        r.runner.components[0].tag = Some(Tag {
            major: 3,
            minor: 0,
            patch: None,
            commits_after_tag: None,
        });
        assert!(matches!(
            vkd3d_descriptor_heap_support(&r),
            ComponentSupport::Unsupported { .. }
        ));

        // v3.0 + 40 commits (unknown commit hash) -> Unknown (could be post-merge master)
        r.runner.components[0].tag = Some(Tag {
            major: 3,
            minor: 0,
            patch: None,
            commits_after_tag: Some(40),
        });
        assert_eq!(vkd3d_descriptor_heap_support(&r), ComponentSupport::Unknown);

        // Known supporting commit hash -> MetadataSupported even without tag
        r.runner.components[0].revision =
            Revision::try_from("0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506".to_owned()).unwrap();
        r.runner.components[0].tag = None;
        assert!(matches!(
            vkd3d_descriptor_heap_support(&r),
            ComponentSupport::MetadataSupported { .. }
        ));

        // v2.14.1 + commits -> Unsupported
        r.runner.components[0].revision = rev('b');
        r.runner.components[0].tag = Some(Tag {
            major: 2,
            minor: 14,
            patch: Some(1),
            commits_after_tag: Some(5),
        });
        assert!(matches!(
            vkd3d_descriptor_heap_support(&r),
            ComponentSupport::Unsupported { .. }
        ));
    }

    #[test]
    fn vulkan_extension_handles_multi_gpu_agreement_ambiguity_and_selector() {
        let mut r = dummy_report();
        assert_eq!(descriptor_heap_vulkan_support(&r), DriverSupport::Unknown);

        // Both hardware GPUs support descriptor_heap (lavapipe without it is ignored).
        r.system.vulkan_devices = vec![
            device(
                GpuVendor::Nvidia,
                "2c02",
                VulkanDriverId::NvidiaProprietary,
                true,
            ),
            device(GpuVendor::Amd, "13c0", VulkanDriverId::MesaRadv, true),
            device(GpuVendor::Other, "0000", VulkanDriverId::MesaLvp, false),
        ];
        assert_eq!(
            descriptor_heap_vulkan_support(&r),
            DriverSupport::Supported {
                devices_checked: 2,
                isolated_by_selector: false
            }
        );

        // Disagreement without selector -> Ambiguous
        r.system.vulkan_devices[1].extensions.clear();
        assert_eq!(
            descriptor_heap_vulkan_support(&r),
            DriverSupport::Ambiguous {
                supporting: 1,
                total: 2
            }
        );

        // Explicit resolved PCI selector isolates the NVIDIA card -> Supported
        r.launch.chain.status = crate::collection::ChainStatus::Supported;
        r.configuration.graphics.push(graphics_config::Declaration {
            key: Key::MesaDevice,
            value: Some("10de:2c02!".into()),
            origin: Some(Origin::SteamLaunchOptions),
            selection: Selection::Configured,
            issue: None,
        });
        assert_eq!(
            descriptor_heap_vulkan_support(&r),
            DriverSupport::Supported {
                devices_checked: 1,
                isolated_by_selector: true
            }
        );
    }
}
