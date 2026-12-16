//! Concise context and evidence projections; no raw paths or launch strings reach widgets.
use super::*;
use gsa_core::model::{ComponentFamily, GpuVendor};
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
    pub mod_conflicts: Vec<String>,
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
    pub local_protonfixes: Vec<collection::LocalProtonfix>,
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

fn arch_label(arch: gsa_collect::inspection::Architecture) -> Option<&'static str> {
    use gsa_collect::inspection::Architecture;
    match arch {
        Architecture::X86_64 => Some("64-bit"),
        Architecture::X86 => Some("32-bit"),
        Architecture::Aarch64 => Some("ARM64"),
        Architecture::Arm => Some("ARM"),
        Architecture::Unknown => None,
    }
}

fn library_label(lib: gsa_collect::inspection::Library) -> &'static str {
    use gsa_collect::inspection::Library;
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
    let platform = match report.runner.execution.as_ref().map(|e| e.platform) {
        Some(collection::LaunchPlatform::Windows) => "Windows",
        Some(collection::LaunchPlatform::NativeLinux) => "Native Linux",
        _ => "Unknown",
    };

    let usable_game_binaries: Vec<_> = report
        .inspection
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
            "streamline_reflex_component" => "Streamline (Reflex)",
            "fsr31_component" => "FSR 3.1+",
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

    let mut anti_cheat_set = BTreeSet::new();
    for hint in &report.inspection.anti_cheat_hints {
        anti_cheat_set.insert(hint.label());
    }
    if let Some(hygiene) = &report.inspection.mod_hygiene {
        for engine in &hygiene.anti_cheat_engines {
            anti_cheat_set.insert(engine.label());
        }
    }
    let anti_cheat_hints: Vec<_> = anti_cheat_set.into_iter().collect();

    let binary_scan_complete = !usable_game_binaries.is_empty()
        && !report.evidence.coverage.iter().any(|g| {
            g.area == Area::Game
                && matches!(
                    g.source.as_str(),
                    "binary_search" | "binary_search_depth" | "binary_candidates"
                )
        });

    let mod_conflicts: Vec<String> = report
        .inspection
        .mod_hygiene
        .as_ref()
        .filter(|h| h.conflict_detected)
        .map(|h| {
            h.artifacts
                .iter()
                .filter_map(|a| collection::mod_hygiene::safe_relative_label(&a.relative_path))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();

    let game = GameDiagnostics {
        platform,
        architecture,
        graphics_apis,
        components,
        anti_cheat_hints,
        mod_conflicts,
        binary_scan_complete,
    };

    let runner = RunnerDiagnostics {
        selection_name: report
            .runner
            .selection
            .as_ref()
            .map(|s| settings::public_text(&s.name)),
        selection_found: report
            .runner
            .selection
            .as_ref()
            .is_some_and(|s| s.installation_found),
        family: family_label(report.launch.facts.runner.family),
        version: String::from(report.launch.facts.runner.version.clone()),
        steam_linux_runtime: report
            .runner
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
            .runner
            .capabilities
            .as_ref()
            .is_some_and(|rc| rc.script_scanned),
        supported_proton_vars: report
            .runner
            .capabilities
            .as_ref()
            .map(|rc| {
                rc.supported_vars
                    .iter()
                    .filter(|v| collection::proton_config::Key::from_name(v).is_some())
                    .cloned()
                    .collect()
            })
            .unwrap_or_default(),
        app_defaults_source: report.runner.app_defaults.as_ref().map(|ad| {
            match ad.source.as_str() {
                "runner.protonfixes" => "Protonfixes",
                "runner.entry_script" => "Proton entry script",
                _ => "Runner defaults",
            }
        }),
        app_defaults_vkd3d_tokens: report
            .runner
            .app_defaults
            .as_ref()
            .map(|ad| {
                ad.vkd3d_config_tokens
                    .iter()
                    .filter(|t| collection::graphics_config::is_vkd3d_token(t))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default(),
        local_protonfixes: report
            .runner
            .local_protonfixes
            .iter()
            .filter(|fix| {
                fix.app_id > 0 && collection::protonfixes::is_allowed_source_kind(&fix.source_kind)
            })
            .take(16)
            .map(|fix| collection::LocalProtonfix {
                source_kind: fix.source_kind.clone(),
                app_id: fix.app_id,
                workarounds: collection::protonfixes::sanitize_summary(&fix.workarounds),
            })
            .collect(),
        bundled_vkd3d_low_latency: report.launch.facts.bundled_low_latency.is_some(),
        bundled_vkd3d_low_latency_revision: report
            .launch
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
mod tests;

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
        || (report.runner.components.is_empty()
            && report.runner.selection.is_none()
            && !report
                .inspection
                .binaries
                .iter()
                .any(|b| b.area == Area::Runner)
            && kinds
                .iter()
                .all(|c| collection::graphics::session_component(report, *c).is_none())
            && !report
                .evidence
                .coverage
                .iter()
                .any(|g| kinds.iter().any(|c| c.source() == g.source)))
    {
        return Vec::new();
    }
    kinds.into_iter().map(|component| {
        let metadata = report.runner.components.iter().find(|m| m.component == component);
        let value = metadata.map_or_else(|| "Not available".into(), |m| m.value());
        let identity = collection::graphics::artifacts::identify(report, component);
        let mut facts = metadata.map_or_else(|| {
            let mut facts = vec![format!("{} · Selected runner: not available", component.label())];
            facts.extend(report.evidence.coverage.iter().filter(|g| g.source == component.source())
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
    let log = report.inspection.session_log.as_ref()?;
    if !finalizable(report)
        || !log.valid()
        || report
            .assessment
            .advice_context
            .as_ref()
            .and_then(|c| c.steam_app_id)
            != Some(log.app_id)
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
    let mut add = |kind: CardKind,
                   key: &str,
                   area,
                   title: String,
                   current: String,
                   suggested: &str,
                   facts| {
        rows.push(SettingView {
            kind,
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
        add(CardKind::SteamBuild, "steam-build", SetupArea::Game, "Steam · Installed build".into(), build.into(), "Earlier-session build unverified", vec![
            format!("Current Steam manifest build ID: {build}. The manifest identity is revalidated during collection."),
            "The Proton log identifies an App ID, not the game build used in that session. Matching App IDs and runner labels cannot establish that an older session used the current installation or settings.".into(),
        ]);
    }
    for comparison in collection::binary_comparison::compare(&report.inspection.binaries) {
        add(
            CardKind::PrefixMatch,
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
    for metadata in &report.runner.components {
        let identity = collection::graphics::artifacts::identify(report, metadata.component);
        let mut facts = identity.facts;
        facts.extend(metadata.facts());
        add(
            CardKind::RunnerComponent,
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
    if report.inspection.controllers.is_some()
        || report.launch.goverlay_profiles.iter().any(|profile| {
            profile
                .selected
                .game_performance
                .is_some_and(collection::environment::GoverlayPerformance::present)
        })
        || report.launch.chain.wrappers.iter().any(|w| {
            matches!(
                w,
                collection::Wrapper::Gamemode | collection::Wrapper::GamePerformance
            )
        })
    {
        let summary = collection::controllers::summarize(report);
        add(
            CardKind::CpuPolicyControllers,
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
            kind: CardKind::ControllerSetting,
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
                sources: Vec::new(),
                note: Some(if usable {
                    setting.note
                } else {
                    "Assessment incomplete"
                }),
                recommended: None,
            }),
        });
    }
    for (index, profile) in report.launch.goverlay_profiles.iter().enumerate() {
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
                kind: CardKind::GoverlayGamemode,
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
                    sources: Vec::new(),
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
            kind: CardKind::GoverlayGamePerformance,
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
                sources: Vec::new(),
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
