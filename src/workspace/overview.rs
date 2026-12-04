//! Concise context and evidence projections; no raw paths or launch strings reach widgets.
use super::*;
use crate::model::{ComponentFamily, GpuVendor};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagnosticsOverview {
    pub game: GameDiagnostics,
    pub runner: RunnerDiagnostics,
    pub system: SystemDiagnostics,
    pub settings_summary: SettingsSummaryDiagnostic,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameDiagnostics {
    pub platform: &'static str,
    pub architecture: Option<&'static str>,
    pub graphics_apis: Vec<&'static str>,
    pub components: Vec<BinaryComponentDiagnostic>,
    pub anti_cheat_hints: Vec<&'static str>,
    pub binary_scan_complete: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct BinaryComponentDiagnostic {
    pub kind: &'static str,
    pub architecture: Option<&'static str>,
    pub fixed_version: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunnerDiagnostics {
    pub selection_name: Option<String>,
    pub selection_found: bool,
    pub family: &'static str,
    pub version: String,
    pub steam_linux_runtime: Option<String>,
    pub script_scanned: bool,
    pub supported_proton_vars: Vec<String>,
    pub app_defaults_source: Option<&'static str>,
    pub app_defaults_vkd3d_tokens: Vec<String>,
    pub bundled_vkd3d_low_latency: bool,
    pub bundled_vkd3d_low_latency_revision: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemDiagnostics {
    pub distro: Option<&'static str>,
    pub kernel: Option<String>,
    pub session: Option<&'static str>,
    pub ntsync_available: Option<bool>,
    pub sched_ext_active: Option<bool>,
    pub pipewire_present: Option<bool>,
    pub wrappers: Option<HostWrappersDiagnostic>,
    pub gpus: Vec<GpuDiagnostic>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostWrappersDiagnostic {
    pub game_performance: bool,
    pub gamemoderun: bool,
    pub mangohud: bool,
    pub gamescope: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GpuDiagnostic {
    pub vendor: &'static str,
    pub pci_device: String,
    pub model_name: Option<String>,
    pub kernel_driver: Option<&'static str>,
    pub kernel_driver_version: Option<String>,
    pub vulkan_driver: Option<&'static str>,
    pub vulkan_driver_version: Option<String>,
    pub vulkan_api_version: Option<String>,
    pub is_hardware: bool,
    pub ext_descriptor_heap: bool,
    pub ext_descriptor_buffer: bool,
    pub ext_nv_low_latency2: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsSummaryDiagnostic {
    pub active_count: usize,
    pub conflict_count: usize,
    pub recommended_count: usize,
    pub keep_count: usize,
    pub withheld: bool,
    pub active_labels: Vec<String>,
    pub conflict_labels: Vec<String>,
}

fn arch_label(arch: crate::inspection::Architecture) -> Option<&'static str> {
    use crate::inspection::Architecture;
    match arch {
        Architecture::X86_64 => Some("64-bit"),
        Architecture::X86 => Some("32-bit"),
        Architecture::Aarch64 => Some("ARM64"),
        Architecture::Arm => Some("ARM"),
        Architecture::Unknown => None,
    }
}

fn library_label(lib: crate::inspection::Library) -> &'static str {
    use crate::inspection::Library;
    match lib {
        Library::D3d8 => "Direct3D 8",
        Library::D3d9 => "Direct3D 9",
        Library::D3d10 => "Direct3D 10",
        Library::D3d11 => "Direct3D 11",
        Library::D3d12 => "Direct3D 12",
        Library::Dxgi => "DXGI",
        Library::OpenGl => "OpenGL",
        Library::Vulkan => "Vulkan",
        Library::Nvapi => "NVAPI",
        Library::Nvngx => "NVNGX (DLSS)",
        Library::Streamline => "NVIDIA Streamline",
    }
}

fn vendor_label(vendor: GpuVendor) -> &'static str {
    match vendor {
        GpuVendor::Nvidia => "NVIDIA",
        GpuVendor::Amd => "AMD",
        GpuVendor::Intel => "Intel",
        GpuVendor::Other => "Other",
    }
}

fn distro_label(distro: collection::DistroFamily) -> &'static str {
    use collection::DistroFamily::*;
    match distro {
        Cachyos => "CachyOS",
        Bazzite => "Bazzite",
        Nobara => "Nobara",
        Steamos => "SteamOS",
        Arch => "Arch Linux",
        Fedora => "Fedora",
        Ubuntu => "Ubuntu",
        Debian => "Debian",
        Opensuse => "openSUSE",
        Other => "Linux",
    }
}

fn family_label(family: ComponentFamily) -> &'static str {
    match family {
        ComponentFamily::CachyosProton => "CachyOS Proton",
        ComponentFamily::GeProton => "GE-Proton",
        ComponentFamily::ProtonExperimental => "Proton Experimental",
        ComponentFamily::ValveProton => "Valve Proton",
        ComponentFamily::Vkd3dLowLatency => "VKD3D-Low-Latency",
        ComponentFamily::Unknown => "Unknown",
    }
}

fn kernel_driver_label(driver: &str) -> Option<&'static str> {
    match driver {
        "nvidia" => Some("nvidia"),
        "nvidia-drm" => Some("nvidia-drm"),
        "amdgpu" => Some("amdgpu"),
        "radeon" => Some("radeon"),
        "i915" => Some("i915"),
        "xe" => Some("xe"),
        "nouveau" => Some("nouveau"),
        "virtio_gpu" | "virtio-pci" => Some("virtio_gpu"),
        "vmwgfx" => Some("vmwgfx"),
        "simpledrm" => Some("simpledrm"),
        _ => None,
    }
}

fn valid_pci_hex(pci: &str) -> String {
    if pci.len() == 4 && pci.bytes().all(|b| b.is_ascii_hexdigit()) {
        pci.to_ascii_lowercase()
    } else {
        "unknown".into()
    }
}

pub(super) fn diagnostics(
    report: &AutomaticReport,
    projected_settings: &[SettingView],
) -> DiagnosticsOverview {
    let platform = match report.execution.as_ref().map(|e| e.platform) {
        Some(collection::LaunchPlatform::Windows) => "Windows",
        Some(collection::LaunchPlatform::NativeLinux) => "Native Linux",
        _ => "Unknown",
    };

    let usable_game_binaries: Vec<_> = report
        .binaries
        .iter()
        .filter(|b| b.area == Area::Game && b.result.issue.is_none())
        .collect();

    let exe_arches: BTreeSet<&'static str> = usable_game_binaries
        .iter()
        .filter(|b| b.role == "executable")
        .filter_map(|b| b.result.evidence.as_ref())
        .filter_map(|e| arch_label(e.architecture))
        .collect();
    let all_arches: BTreeSet<&'static str> = usable_game_binaries
        .iter()
        .filter_map(|b| b.result.evidence.as_ref())
        .filter_map(|e| arch_label(e.architecture))
        .collect();
    let arch_set = if exe_arches.is_empty() {
        all_arches
    } else {
        exe_arches
    };
    let architecture = if arch_set.contains("32-bit") && arch_set.contains("64-bit") {
        Some("32-bit & 64-bit")
    } else if arch_set.len() == 1 {
        arch_set.into_iter().next()
    } else {
        None
    };

    let mut api_set = BTreeSet::new();
    for b in &usable_game_binaries {
        if let Some(ev) = &b.result.evidence {
            api_set.extend(ev.imported_libraries.iter().copied());
        }
    }
    let graphics_apis: Vec<_> = api_set.into_iter().map(library_label).collect();

    let mut component_set = BTreeSet::new();
    for b in &usable_game_binaries {
        let kind = match b.role.as_str() {
            "dlss_component" => "DLSS",
            "streamline_component" => "Streamline",
            "fsr_component" => "FSR",
            "xess_component" => "XeSS",
            "d3d12_component" => "Direct3D 12",
            "nvapi_component" => "NVAPI",
            _ => continue,
        };
        let architecture = b
            .result
            .evidence
            .as_ref()
            .and_then(|e| arch_label(e.architecture));
        let fixed_version = b
            .result
            .evidence
            .as_ref()
            .and_then(|e| e.fixed_version.as_ref())
            .filter(|v| v.file != [0, 0, 0, 0])
            .map(|v| format!("{}.{}.{}.{}", v.file[0], v.file[1], v.file[2], v.file[3]));
        component_set.insert(BinaryComponentDiagnostic {
            kind,
            architecture,
            fixed_version,
        });
    }
    let components: Vec<_> = component_set.into_iter().collect();

    let anti_cheat_hints: Vec<_> = report
        .anti_cheat_hints
        .iter()
        .map(|h| match h {
            collection::AntiCheatHint::EasyAntiCheat => "Easy Anti-Cheat",
            collection::AntiCheatHint::BattlEye => "BattlEye",
        })
        .collect();

    let binary_scan_complete = !usable_game_binaries.is_empty()
        && !report.coverage.iter().any(|g| {
            g.area == Area::Game
                && matches!(
                    g.source.as_str(),
                    "binary_search" | "binary_search_depth" | "binary_candidates"
                )
        });

    let game = GameDiagnostics {
        platform,
        architecture,
        graphics_apis,
        components,
        anti_cheat_hints,
        binary_scan_complete,
    };

    let runner = RunnerDiagnostics {
        selection_name: report
            .runner_selection
            .as_ref()
            .map(|s| settings::public_text(&s.name)),
        selection_found: report
            .runner_selection
            .as_ref()
            .is_some_and(|s| s.installation_found),
        family: family_label(report.facts.runner.family),
        version: String::from(report.facts.runner.version.clone()),
        steam_linux_runtime: report
            .execution
            .as_ref()
            .and_then(|e| e.steam_runtime.as_ref())
            .map(|rt| {
                format!(
                    "{} ({})",
                    rt.runtime.name(),
                    if rt.installation_found {
                        "installed"
                    } else {
                        "not found"
                    }
                )
            }),
        script_scanned: report
            .runner_capabilities
            .as_ref()
            .is_some_and(|rc| rc.script_scanned),
        supported_proton_vars: report
            .runner_capabilities
            .as_ref()
            .map(|rc| {
                rc.supported_vars
                    .iter()
                    .filter(|v| collection::proton_config::Key::from_name(v).is_some())
                    .cloned()
                    .collect()
            })
            .unwrap_or_default(),
        app_defaults_source: report.runner_app_defaults.as_ref().map(|ad| {
            match ad.source.as_str() {
                "runner.protonfixes" => "Protonfixes",
                "runner.entry_script" => "Proton entry script",
                _ => "Runner defaults",
            }
        }),
        app_defaults_vkd3d_tokens: report
            .runner_app_defaults
            .as_ref()
            .map(|ad| {
                ad.vkd3d_config_tokens
                    .iter()
                    .filter(|t| collection::graphics_config::is_vkd3d_token(t))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default(),
        bundled_vkd3d_low_latency: report.facts.bundled_low_latency.is_some(),
        bundled_vkd3d_low_latency_revision: report
            .facts
            .bundled_low_latency
            .as_ref()
            .and_then(|b| b.revision.as_ref())
            .map(|r| r.as_str().to_owned()),
    };

    let mut matched_vk = vec![false; report.system.vulkan_devices.len()];
    let mut gpus = Vec::new();
    for gpu in &report.system.gpus {
        let pci = valid_pci_hex(&gpu.pci_device);
        let vk_idx = report
            .system
            .vulkan_devices
            .iter()
            .position(|vk| vk.vendor == gpu.vendor && valid_pci_hex(&vk.pci_device) == pci);
        let vk = vk_idx.map(|i| {
            matched_vk[i] = true;
            &report.system.vulkan_devices[i]
        });
        gpus.push(GpuDiagnostic {
            vendor: vendor_label(gpu.vendor),
            pci_device: pci,
            model_name: gpu
                .name
                .as_ref()
                .map(|n| settings::public_text(&n.label))
                .filter(|s| s != "This detail is unavailable."),
            kernel_driver: gpu.driver.as_deref().and_then(kernel_driver_label),
            kernel_driver_version: gpu
                .driver_version
                .as_deref()
                .map(numeric_version)
                .filter(|s| s != "Unknown"),
            vulkan_driver: vk.map(|d| d.driver_id.label()),
            vulkan_driver_version: vk
                .and_then(|d| d.driver_version.as_deref())
                .map(numeric_version)
                .filter(|s| s != "Unknown"),
            vulkan_api_version: vk
                .map(|d| numeric_version(&d.api_version))
                .filter(|s| s != "Unknown"),
            is_hardware: vk.is_none_or(|d| d.is_hardware()),
            ext_descriptor_heap: vk.is_some_and(|d| {
                d.has_extension(collection::vulkan_probe::VulkanExtension::ExtDescriptorHeap)
            }),
            ext_descriptor_buffer: vk.is_some_and(|d| {
                d.has_extension(collection::vulkan_probe::VulkanExtension::ExtDescriptorBuffer)
            }),
            ext_nv_low_latency2: vk.is_some_and(|d| {
                d.has_extension(collection::vulkan_probe::VulkanExtension::NvLowLatency2)
            }),
        });
    }
    for (idx, vk) in report.system.vulkan_devices.iter().enumerate() {
        if matched_vk[idx] {
            continue;
        }
        gpus.push(GpuDiagnostic {
            vendor: vendor_label(vk.vendor),
            pci_device: valid_pci_hex(&vk.pci_device),
            model_name: None,
            kernel_driver: None,
            kernel_driver_version: None,
            vulkan_driver: Some(vk.driver_id.label()),
            vulkan_driver_version: vk
                .driver_version
                .as_deref()
                .map(numeric_version)
                .filter(|s| s != "Unknown"),
            vulkan_api_version: Some(numeric_version(&vk.api_version)).filter(|s| s != "Unknown"),
            is_hardware: vk.is_hardware(),
            ext_descriptor_heap: vk
                .has_extension(collection::vulkan_probe::VulkanExtension::ExtDescriptorHeap),
            ext_descriptor_buffer: vk
                .has_extension(collection::vulkan_probe::VulkanExtension::ExtDescriptorBuffer),
            ext_nv_low_latency2: vk
                .has_extension(collection::vulkan_probe::VulkanExtension::NvLowLatency2),
        });
    }

    let caps = report.system.host_capabilities.as_ref();
    let system = SystemDiagnostics {
        distro: caps.and_then(|c| c.distro).map(distro_label),
        kernel: report
            .system
            .kernel
            .as_deref()
            .map(numeric_version)
            .filter(|s| s != "Unknown"),
        session: report.system.session.as_deref().and_then(|s| match s {
            "wayland" => Some("Wayland"),
            "x11" => Some("X11"),
            _ => None,
        }),
        ntsync_available: caps.map(|c| c.ntsync_device),
        sched_ext_active: caps.map(|c| c.sched_ext_active),
        pipewire_present: caps.map(|c| c.pipewire_present),
        wrappers: caps.map(|c| HostWrappersDiagnostic {
            game_performance: c.game_performance_installed,
            gamemoderun: c.gamemoderun_installed,
            mangohud: c.mangohud_installed,
            gamescope: c.gamescope_installed,
        }),
        gpus,
    };

    let withheld = !finalizable(report);
    let mut active_labels = Vec::new();
    let mut conflict_labels = Vec::new();
    let mut recommended_count = 0usize;
    let mut keep_count = 0usize;
    if !withheld {
        for row in projected_settings {
            if row.state == FindingState::Keep {
                keep_count += 1;
            } else if matches!(row.state, FindingState::Change | FindingState::Conditional)
                && row.reviewed_change().is_some()
            {
                recommended_count += 1;
            }
            if let Some(ctrl) = &row.control
                && ctrl.value.is_some()
            {
                let label = match ctrl.location {
                    Some(loc) => format!("{} ({loc})", ctrl.assignment()),
                    None => ctrl.assignment(),
                };
                if !active_labels.contains(&label) {
                    active_labels.push(label);
                }
            }
            let is_conflict = matches!(
                row.state,
                FindingState::Conflict | FindingState::Overlap | FindingState::LaunchUnresolved
            ) || (row.state.actionable()
                && row.priority != FindingPriority::None
                && row.reviewed_change().is_some_and(|c| {
                    c.headline.starts_with("Remove")
                        || c.headline.starts_with("Turn off")
                        || c.headline.starts_with("Resolve")
                        || c.headline.starts_with("Switch")
                }));
            if is_conflict {
                let label = row.change(false).map_or_else(
                    || settings::public_text(&row.title),
                    |c| settings::public_text(&c.headline),
                );
                if !conflict_labels.contains(&label) {
                    conflict_labels.push(label);
                }
            }
        }
    }
    let settings_summary = SettingsSummaryDiagnostic {
        active_count: active_labels.len(),
        conflict_count: conflict_labels.len(),
        recommended_count,
        keep_count,
        withheld,
        active_labels,
        conflict_labels,
    };

    DiagnosticsOverview {
        game,
        runner,
        system,
        settings_summary,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        collection::{
            AntiCheatHint, Area, Binary, ChainStatus, DistroFamily, Execution, Gpu, GpuName,
            GpuNameSource, HostCapabilities, LaunchPlatform, RunnerAppDefaults, RunnerCapabilities,
            RunnerSelection, RuntimeSelection, SteamRuntime,
            graphics_config::{self, Key},
            pacing::Selection,
            vulkan_probe::{VulkanDevice, VulkanDriverId, VulkanExtension},
        },
        guard::GuardState,
        inspection::{
            Architecture, EvidenceKind, FileReport, FixedVersion, Library, PeEvidence, PeFormat,
            Unknown,
        },
        versions::{Revision, VersionLabel},
    };

    #[test]
    fn diagnostics_projection_surfaces_game_runner_host_gpu_and_settings_and_redacts_secrets() {
        let mut report = crate::workspace::tests::capture();
        report.launch_chain.status = ChainStatus::Supported;
        report.execution = Some(Execution {
            platform: LaunchPlatform::Windows,
            steam_runtime: Some(RuntimeSelection {
                runtime: SteamRuntime::Sniper,
                source: "steam.compatibility_mapping".into(),
                installation_found: true,
            }),
            ..Default::default()
        });
        report.anti_cheat_hints = vec![AntiCheatHint::EasyAntiCheat];
        report.binaries = vec![
            Binary {
                area: Area::Game,
                role: "executable".into(),
                result: FileReport {
                    slot: 1,
                    identity: None,
                    sha256: None,
                    evidence: Some(PeEvidence {
                        format: PeFormat::Pe32Plus,
                        architecture: Architecture::X86_64,
                        kind: EvidenceKind::Included,
                        import_count: 2,
                        export_count: 0,
                        imported_libraries: [Library::D3d12, Library::Nvapi].into_iter().collect(),
                        imported_symbols: BTreeSet::new(),
                        exported_symbols: BTreeSet::new(),
                        fixed_version: None,
                        configured_use: Unknown::Unknown,
                        runtime_use: Unknown::Unknown,
                        component_identity: Unknown::Unknown,
                    }),
                    issue: None,
                },
            },
            Binary {
                area: Area::Game,
                role: "dlss_component".into(),
                result: FileReport {
                    slot: 2,
                    identity: None,
                    sha256: None,
                    evidence: Some(PeEvidence {
                        format: PeFormat::Pe32Plus,
                        architecture: Architecture::X86_64,
                        kind: EvidenceKind::Included,
                        import_count: 0,
                        export_count: 0,
                        imported_libraries: BTreeSet::new(),
                        imported_symbols: BTreeSet::new(),
                        exported_symbols: BTreeSet::new(),
                        fixed_version: Some(FixedVersion {
                            file: [3, 7, 10, 0],
                            product: [3, 7, 10, 0],
                        }),
                        configured_use: Unknown::Unknown,
                        runtime_use: Unknown::Unknown,
                        component_identity: Unknown::Unknown,
                    }),
                    issue: None,
                },
            },
        ];
        report.runner_selection = Some(RunnerSelection {
            name: "cachyos-10.0-slr".into(),
            source: "steam.global_mapping".into(),
            installation_found: true,
        });
        report.facts.runner.family = ComponentFamily::CachyosProton;
        report.facts.runner.version = VersionLabel::new("10.0.20260101-slr").unwrap();
        report.facts.bundled_low_latency = Some(crate::model::ComponentIdentity {
            family: ComponentFamily::Vkd3dLowLatency,
            version: VersionLabel::default(),
            revision: Some(Revision::try_from("a".repeat(40)).unwrap()),
            origin: crate::model::Origin::BinaryInspection,
        });
        report.runner_capabilities = Some(RunnerCapabilities {
            script_scanned: true,
            supported_vars: vec!["PROTON_USE_NTSYNC".into(), "SECRET_UNLISTED_VAR".into()],
        });
        report.runner_app_defaults = Some(RunnerAppDefaults {
            source: "runner.protonfixes".into(),
            vkd3d_config_tokens: vec!["descriptor_heap".into(), "/private/token".into()],
        });
        report.system.kernel = Some("6.14.2".into());
        report.system.session = Some("wayland".into());
        report.system.host_capabilities = Some(HostCapabilities {
            distro: Some(DistroFamily::Cachyos),
            ntsync_device: true,
            sched_ext_active: true,
            pipewire_present: true,
            game_performance_installed: true,
            gamemoderun_installed: false,
            mangohud_installed: true,
            gamescope_installed: true,
        });
        report.system.gpus = vec![Gpu {
            vendor: GpuVendor::Nvidia,
            pci_device: "2c02".into(),
            name: Some(GpuName {
                label: "NVIDIA GeForce RTX 5080".into(),
                source: GpuNameSource::Hwdata,
            }),
            driver: Some("nvidia".into()),
            driver_version: Some("580.82.09".into()),
        }];
        report.system.vulkan_devices = vec![VulkanDevice {
            vendor: GpuVendor::Nvidia,
            pci_device: "2c02".into(),
            api_version: "1.4.357".into(),
            driver_id: VulkanDriverId::NvidiaProprietary,
            driver_version: Some("580.82.09".into()),
            extensions: vec![
                VulkanExtension::ExtDescriptorHeap,
                VulkanExtension::NvLowLatency2,
            ],
        }];
        graphics_config::record(
            &mut report.graphics_configuration,
            Key::MesaCacheMaxSize.name(),
            "12G",
            "steam.launch_options",
            Selection::Configured,
        );

        let view = ReportView::project(report.clone(), AttemptToken(1)).unwrap();
        let d = &view.diagnostics;
        assert_eq!(d.game.platform, "Windows");
        assert_eq!(d.game.architecture, Some("64-bit"));
        assert_eq!(d.game.graphics_apis, vec!["Direct3D 12", "NVAPI"]);
        assert_eq!(d.game.components[0].kind, "DLSS");
        assert_eq!(
            d.game.components[0].fixed_version.as_deref(),
            Some("3.7.10.0")
        );
        assert_eq!(d.game.anti_cheat_hints, vec!["Easy Anti-Cheat"]);
        assert!(d.game.binary_scan_complete);

        assert_eq!(d.runner.selection_name.as_deref(), Some("cachyos-10.0-slr"));
        assert_eq!(d.runner.supported_proton_vars, vec!["PROTON_USE_NTSYNC"]);
        assert_eq!(d.runner.app_defaults_source, Some("Protonfixes"));
        assert_eq!(d.runner.app_defaults_vkd3d_tokens, vec!["descriptor_heap"]);
        assert!(d.runner.bundled_vkd3d_low_latency);
        assert!(
            d.runner
                .steam_linux_runtime
                .as_deref()
                .is_some_and(|s| s.contains("sniper") && s.contains("installed"))
        );

        assert_eq!(d.system.distro, Some("CachyOS"));
        assert_eq!(d.system.kernel.as_deref(), Some("6.14.2"));
        assert_eq!(d.system.session, Some("Wayland"));
        assert_eq!(d.system.ntsync_available, Some(true));
        assert_eq!(d.system.sched_ext_active, Some(true));
        assert!(d.system.wrappers.as_ref().unwrap().game_performance);
        assert_eq!(d.system.gpus[0].vulkan_driver, Some("NVIDIA proprietary"));
        assert!(d.system.gpus[0].ext_descriptor_heap);
        assert!(d.system.gpus[0].ext_nv_low_latency2);

        // Tamper report with private strings and incomplete guard -> strict redaction
        let mut tampered = report;
        tampered.guard.state = GuardState::Aborted;
        tampered.runner_selection.as_mut().unwrap().name =
            "/PRIVATE-INSTALL/user@host/$SECRET".into();
        tampered.facts.runner.version = VersionLabel::new("/PRIVATE/1.0").unwrap();
        tampered.system.kernel = Some("/PRIVATE/kernel".into());
        tampered.system.gpus[0].pci_device = "bad$id".into();
        tampered.system.gpus[0].name.as_mut().unwrap().label = "/home/user@host/GPU".into();
        tampered.system.gpus[0].driver = Some("/custom/driver".into());
        let tampered_view = ReportView::project(tampered, AttemptToken(2)).unwrap();
        let debug = format!(
            "{:?}{:?}",
            tampered_view.diagnostics, tampered_view.suggested_launch
        );
        assert!(!debug.contains("PRIVATE-INSTALL"));
        assert!(!debug.contains("$SECRET"));
        assert!(!debug.contains("user@host"));
        assert!(!debug.contains("/custom/driver"));
        assert!(tampered_view.diagnostics.settings_summary.withheld);
        assert_eq!(tampered_view.diagnostics.runner.version, "unknown");
        assert_eq!(
            tampered_view.diagnostics.system.gpus[0].pci_device,
            "unknown"
        );
    }

    #[test]
    fn redacts_tampered_proton_configuration_values_in_finalizable_settings_and_overview() {
        use crate::collection::{
            ChainStatus, HostCapabilities, Method, Observation, RunnerCapabilities,
            pacing::{Origin, Selection},
            proton_config::{Declaration, Key},
        };
        use crate::model::FactKind;

        let mut report = crate::advice::tests::report(999_999, false);
        report.game.key = "steam-native-999999-0123456789ab".into();
        report.launch_chain.status = ChainStatus::Supported;
        report.observations.push(Observation {
            source: "steam.launch_options".into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some("0".repeat(64)),
        });
        report.system.session = Some("wayland".into());
        report.system.host_capabilities = Some(HostCapabilities {
            ntsync_device: true,
            ..Default::default()
        });
        report.runner_capabilities = Some(RunnerCapabilities {
            script_scanned: true,
            supported_vars: vec!["PROTON_USE_NTSYNC".into(), "PROTON_ENABLE_WAYLAND".into()],
        });
        report.proton_configuration.push(Declaration {
            key: Key::UseNtsync,
            value: Some("/home/user@host/$SECRET/<script>\\path".into()),
            origin: Some(Origin::SteamLaunchOptions),
            selection: Selection::Configured,
            issue: None,
        });
        report.proton_configuration.push(Declaration {
            key: Key::EnableWayland,
            value: Some("1".into()),
            origin: Some(Origin::SteamLaunchOptions),
            selection: Selection::Configured,
            issue: None,
        });
        report.advice = Some(crate::advice::assess(&report, false).unwrap());
        // Simulate a tampered value injected into a persisted finalizable snapshot after assessment.
        report.proton_configuration[1].value = Some("/home/user@host/$WAYLAND_SECRET/<tag>".into());

        let view = ReportView::project(report, AttemptToken(3)).unwrap();
        let serialized_settings = format!("{:?}", view.settings);
        let serialized_summary = format!("{:?}", view.diagnostics.settings_summary);
        for secret in [
            "/home/user",
            "@host",
            "$SECRET",
            "$WAYLAND_SECRET",
            "<script>",
            "<tag>",
            "\\path",
        ] {
            assert!(
                !serialized_settings.contains(secret),
                "settings leaked `{secret}`: {serialized_settings}"
            );
            assert!(
                !serialized_summary.contains(secret),
                "settings_summary leaked `{secret}`: {serialized_summary}"
            );
        }
        for row in &view.settings {
            if let Some(ctrl) = &row.control {
                assert!(ctrl.value.is_none());
            }
        }
        assert!(view.diagnostics.settings_summary.active_labels.is_empty());
    }
}

#[derive(Clone, Debug)]
pub struct ComponentSummary {
    pub name: &'static str,
    pub value: String,
    pub file_identity: String,
    pub session: Option<collection::graphics::SessionComponent>,
    pub detail: EvidenceRow,
}

pub(super) fn components(
    report: &AutomaticReport,
    installation: &InstallationView,
    token: AttemptToken,
) -> Vec<ComponentSummary> {
    use collection::graphics::Component;
    let kinds = [
        Component::Dxvk,
        Component::Vkd3dProton,
        Component::DxvkNvapi,
    ];
    if report.native_scope()
        || (report.runner_components.is_empty()
            && report.runner_selection.is_none()
            && !report.binaries.iter().any(|b| b.area == Area::Runner)
            && kinds
                .iter()
                .all(|c| collection::graphics::session_component(report, *c).is_none())
            && !report
                .coverage
                .iter()
                .any(|g| kinds.iter().any(|c| c.source() == g.source)))
    {
        return Vec::new();
    }
    kinds.into_iter().map(|component| {
        let metadata = report.runner_components.iter().find(|m| m.component == component);
        let value = metadata.map_or_else(|| "Not available".into(), |m| m.value());
        let identity = collection::graphics::artifacts::identify(report, component);
        let mut facts = metadata.map_or_else(|| {
            let mut facts = vec![format!("{} · Selected runner: not available", component.label())];
            facts.extend(report.coverage.iter().filter(|g| g.source == component.source())
                .map(|g| issue_text(g.issue).to_owned()));
            facts.push("No supported build record was collected for this component. This does not mean it is missing or broken. Reassess to refresh the available build information.".into());
            facts
        }, |m| m.facts());
        facts.splice(0..0, identity.facts);
        let session = collection::graphics::session_component(report, component);
        if let Some(session) = &session {
            facts.extend(session.facts.clone());
        }
        ComponentSummary {
            name: component.label(),
            value: value.clone(),
            file_identity: identity.summary,
            session,
            detail: EvidenceRow {
                id: format!("{}:{}:runner-component:{component:?}", installation.key, token.0),
                title: format!("{} · Selected runner: {value}", component.label()),
                facts,
            },
        }
    }).collect()
}

#[derive(Clone, Debug)]
pub struct SessionCoverage {
    pub checks: Vec<(&'static str, String)>,
    pub detail: EvidenceRow,
}

pub(super) fn session(
    report: &AutomaticReport,
    installation: &InstallationView,
    token: AttemptToken,
) -> Option<SessionCoverage> {
    use collection::session_log as log_api;
    let log = report.session_log.as_ref()?;
    if !finalizable(report)
        || !log.valid()
        || report.advice_context.as_ref().and_then(|c| c.steam_app_id) != Some(log.app_id)
    {
        return None;
    }
    Some(SessionCoverage {
        checks: vec![
            ("Game identity", "App ID matches · build unverified".into()),
            ("Graphics DLLs", log_api::module_value(log)),
            ("Reflex calls", log_api::reflex_value(log).into()),
            ("Pacing path", log_api::path_value(log).into()),
        ],
        detail: EvidenceRow {
            id: format!("{}:{}:session-evidence", installation.key, token.0),
            title: "Imported log · Earlier session".into(),
            facts: log_api::facts(log),
        },
    })
}

pub(super) fn settings(
    report: &AutomaticReport,
    installation: &InstallationView,
    token: AttemptToken,
) -> Vec<SettingView> {
    let mut rows = Vec::new();
    let mut add = |key: &str, area, title: String, current: String, suggested: &str, facts| {
        rows.push(SettingView {
            control: None,
            area,
            title: title.clone(),
            current,
            suggested: if finalizable(report) {
                suggested
            } else {
                "Withheld"
            }
            .into(),
            state: if finalizable(report) {
                FindingState::Observed
            } else {
                FindingState::Withheld
            },
            priority: FindingPriority::None,
            change: None,
            preview: None,
            detail: EvidenceRow {
                id: format!("{}:{}:{key}", installation.key, token.0),
                title,
                facts,
            },
        });
    };
    if let Some(build) = collection::current_build(report) {
        add("steam-build", SetupArea::Game, "Steam · Installed build".into(), build.into(), "Earlier-session build unverified", vec![
            format!("Current Steam manifest build ID: {build}. The manifest identity is revalidated during collection."),
            "The Proton log identifies an App ID, not the game build used in that session. Matching App IDs and runner labels cannot establish that an older session used the current installation or settings.".into(),
        ]);
    }
    for comparison in collection::binary_comparison::compare(&report.binaries) {
        add(
            &format!("prefix-match:{}", comparison.slot),
            SetupArea::Graphics,
            format!(
                "Current prefix · {} · {} · file {}",
                comparison.component, comparison.architecture, comparison.slot
            ),
            comparison.result.into(),
            "Loaded bytes unverified",
            comparison.facts,
        );
    }
    for metadata in &report.runner_components {
        let identity = collection::graphics::artifacts::identify(report, metadata.component);
        let mut facts = identity.facts;
        facts.extend(metadata.facts());
        add(
            &format!("runner-component:{:?}", metadata.component),
            SetupArea::Graphics,
            format!(
                "{} · Selected runner: {}",
                metadata.component.label(),
                metadata.value()
            ),
            metadata.value(),
            &identity.summary,
            facts,
        );
    }
    if report.controllers.is_some()
        || report.goverlay_profiles.iter().any(|profile| {
            profile
                .selected
                .game_performance
                .is_some_and(collection::environment::GoverlayPerformance::present)
        })
        || report.launch_chain.wrappers.iter().any(|w| {
            matches!(
                w,
                collection::Wrapper::Gamemode | collection::Wrapper::GamePerformance
            )
        })
    {
        let summary = collection::controllers::summarize(report);
        add(
            "cpu-controllers",
            SetupArea::System,
            "CPU policy controllers".into(),
            summary.current,
            summary.check,
            summary.facts,
        );
    }
    for setting in collection::controllers::settings(report)
        .into_iter()
        .chain(collection::controllers::rule_settings(report))
        .chain(collection::controllers::power::settings(report))
        .chain(collection::controllers::falcond::settings(report))
    {
        let usable = finalizable(report);
        let mut facts = vec![
            format!(
                "{}={} · {}",
                setting.option,
                setting.value.as_deref().unwrap_or("not established"),
                setting.source
            ),
            setting.note.into(),
        ];
        facts.extend(setting.facts);
        rows.push(SettingView {
            area: SetupArea::System,
            title: setting.title.into(),
            current: if usable {
                setting
                    .value
                    .clone()
                    .unwrap_or_else(|| "Not collected".into())
            } else {
                "Withheld".into()
            },
            suggested: if usable {
                "Saved configuration"
            } else {
                "Withheld"
            }
            .into(),
            state: if usable {
                FindingState::Observed
            } else {
                FindingState::Withheld
            },
            priority: FindingPriority::None,
            change: None,
            preview: None,
            detail: EvidenceRow {
                id: format!(
                    "{}:{}:controller-setting:{}",
                    installation.key, token.0, setting.id
                ),
                title: setting.title.into(),
                facts,
            },
            control: Some(ControlView {
                name: setting.option,
                context: None,
                value: usable.then_some(setting.value).flatten(),
                description: setting.description,
                location: Some(setting.source),
                note: Some(if usable {
                    setting.note
                } else {
                    "Assessment incomplete"
                }),
                recommended: None,
            }),
        });
    }
    for (index, profile) in report.goverlay_profiles.iter().enumerate() {
        use collection::environment::{GoverlayGamemode, GoverlayPerformance, GoverlayScope};
        let usable = finalizable(report);
        let location = match profile.scope {
            GoverlayScope::PerGame => "GOverlay · Per-game profile",
            GoverlayScope::Global => "GOverlay · Global profile",
            GoverlayScope::BesideWrapper => "GOverlay · Config beside wrapper",
        };
        if let Some(control) = profile.selected.gamemode.filter(|control| {
            *control != GoverlayGamemode::NotSet
                || collection::controllers::gamemode::request_count(report) > 0
        }) {
            let note = if usable {
                collection::controllers::gamemode::comparison(report, control)
            } else {
                "Assessment incomplete"
            };
            rows.push(SettingView {
                area: SetupArea::System,
                title: "GOverlay · GameMode".into(),
                current: if usable { control.label() } else { "Withheld" }.into(),
                suggested: note.into(),
                state: if usable {
                    FindingState::Observed
                } else {
                    FindingState::Withheld
                },
                priority: FindingPriority::None,
                change: None,
                preview: None,
                detail: EvidenceRow {
                    id: format!(
                        "{}:{}:gamemode-switch:goverlay-{index}",
                        installation.key, token.0
                    ),
                    title: "GOverlay · GameMode".into(),
                    facts: collection::controllers::gamemode::facts(report, profile),
                },
                control: Some(ControlView {
                    name: "gamemode",
                    value: usable.then(|| control.value().map(str::to_owned)).flatten(),
                    context: Some("GOverlay [Config]".into()),
                    description: "Adds gamemoderun to GOverlay's generated Steam launch command.",
                    location: Some(location),
                    note: Some(note),
                    recommended: None,
                }),
            });
        }
        let Some(control) = profile
            .selected
            .game_performance
            .filter(|control| control.present())
        else {
            continue;
        };
        let requested = profile.selected.tweaks_enabled;
        rows.push(SettingView {
            area: SetupArea::System,
            title: "GOverlay · game-performance".into(),
            current: if !usable {
                "Withheld"
            } else if requested {
                "Requested by this profile"
            } else {
                "Saved entry · Tweaks off"
            }
            .into(),
            suggested: control.note(requested).into(),
            state: if usable {
                FindingState::Observed
            } else {
                FindingState::Withheld
            },
            priority: FindingPriority::None,
            change: None,
            preview: None,
            detail: EvidenceRow {
                id: format!(
                    "{}:{}:controller-request:goverlay-{index}",
                    installation.key, token.0
                ),
                title: "GOverlay · game-performance".into(),
                facts: profile.facts(None),
            },
            control: Some(ControlView {
                name: "game-performance",
                value: (usable && control == GoverlayPerformance::Zero).then(|| "0".into()),
                context: None,
                description: "Requests the performance power profile while this game runs.",
                location: Some(location),
                note: Some(if usable {
                    control.note(requested)
                } else {
                    "Assessment incomplete"
                }),
                recommended: None,
            }),
        });
    }
    rows
}
