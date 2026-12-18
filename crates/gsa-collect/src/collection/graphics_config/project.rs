use super::*;
use crate::collection::AutomaticReport;
use gsa_core::model::GpuVendor;

pub struct Setting {
    pub key: Key,
    pub value: Option<String>,
    pub origin: Option<Origin>,
    pub resolved: bool,
    pub disabled: bool,
    pub repeated: bool,
    pub different: bool,
    pub note: &'static str,
    pub facts: Vec<String>,
}

pub struct PciTarget {
    pub matches: usize,
    pub inventory_complete: bool,
    pub label: String,
}

pub fn gpu_title(gpu: &super::super::Gpu) -> String {
    let vendor = match gpu.vendor {
        GpuVendor::Nvidia => "NVIDIA",
        GpuVendor::Amd => "AMD",
        GpuVendor::Intel => "Intel",
        _ => "Other vendor",
    };
    let device = if hex(&gpu.pci_device, 4) {
        &gpu.pci_device
    } else {
        "unavailable"
    };
    let Some(name) = gpu
        .name
        .as_ref()
        .filter(|n| super::super::gpu_names::label(&n.label).is_some())
    else {
        return format!("{vendor} graphics device ({device})");
    };
    let model = name
        .label
        .split_once('[')
        .and_then(|(_, model)| model.strip_suffix(']'))
        .unwrap_or(&name.label);
    if model.starts_with(vendor) {
        model.into()
    } else {
        format!("{vendor} {model}")
    }
}

/// Only vendor/device IDs can be compared here. Numeric API indices and PCI
/// addresses are deliberately not converted to inventory ordinals.
pub fn pci_target(report: &AutomaticReport, key: Key, raw: &str) -> Option<PciTarget> {
    if !matches!(key, Key::DriPrime | Key::MesaDevice) {
        return None;
    }
    let value = literal(key, raw)?;
    let (vendor, device) = value.trim_end_matches('!').split_once(':')?;
    let vendor = u16::from_str_radix(vendor, 16).ok()?;
    let device = u16::from_str_radix(device, 16).ok()?;
    // Other vendor IDs are not retained in this schema, so absence cannot be established.
    if !matches!(vendor, 0x1002 | 0x10de | 0x8086) {
        return None;
    }
    let matches: Vec<_> = report
        .system
        .gpus
        .iter()
        .filter(|g| {
            vendor_id(g.vendor) == Some(vendor)
                && u16::from_str_radix(&g.pci_device, 16).ok() == Some(device)
        })
        .collect();
    let inventory_complete = report.system.pci_inventory.is_some_and(|i| {
        i.complete
            && (1..=512).contains(&i.devices_checked)
            && report.system.gpus.len() <= usize::from(i.devices_checked)
    }) && !report.system.gpus.is_empty()
        && report.system.gpus.iter().all(|g| hex(&g.pci_device, 4))
        && !report.evidence.coverage.iter().any(|g| {
            matches!(
                g.source.as_str(),
                "pci.devices" | "pci.class" | "gpu.device" | "gpu.vendor" | "gpu.device_id"
            )
        });
    let label = match matches.as_slice() {
        [gpu] => format!("Matches {} in the PCI inventory", gpu_title(gpu)),
        [] if inventory_complete => "No installed PCI GPU matches this ID".into(),
        [] => "No GPU match established · PCI inventory incomplete".into(),
        many => format!(
            "Matches {} collected GPUs · does not identify one card",
            many.len()
        ),
    };
    Some(PciTarget {
        matches: matches.len(),
        inventory_complete,
        label,
    })
}

pub fn settings(report: &AutomaticReport) -> Vec<Setting> {
    Key::ALL
        .iter()
        .filter_map(|key| setting(report, *key))
        .collect()
}

fn setting(report: &AutomaticReport, key: Key) -> Option<Setting> {
    let entries: Vec<_> = report
        .configuration
        .graphics
        .iter()
        .filter(|d| d.key == key)
        .collect();
    let active: Vec<_> = entries
        .iter()
        .copied()
        .filter(|d| !matches!(d.selection, Selection::Disabled | Selection::Bypassed))
        .collect();
    let shown = active.last().copied().or_else(|| entries.last().copied())?;
    let value = shown.value.as_deref().and_then(|s| literal(key, s));
    let private_overlap = key.private_path()
        && active.len() > 1
        && active.iter().any(|d| {
            matches!(
                d.value.as_deref().and_then(|v| literal(key, v)).as_deref(),
                Some("<private path>" | "<private path list>")
            )
        });
    let resolved = !private_overlap
        && super::super::launcher_config::saved_order_known(report)
        && !active.is_empty()
        && active.iter().all(|d| {
            d.selection == Selection::Configured
                && d.issue.is_none()
                && d.origin.is_some()
                && d.value.as_deref().and_then(|v| literal(key, v)).is_some()
        });
    let repeated = active.len() > 1;
    let different = repeated && active.iter().any(|d| d.value != shown.value);
    let disabled = active.is_empty();
    let note = if entries.iter().any(|d| d.issue.is_some()) {
        "Collection limit · no precedence established"
    } else if value.is_none() {
        "Value outside the supported parser subset"
    } else if private_overlap {
        if key == Key::Vkd3dCache {
            "Cache-path comparison unavailable · paths kept private"
        } else {
            "Path-list comparison unavailable · paths kept private"
        }
    } else if disabled {
        "Saved only · GOverlay Tweaks is off"
    } else if !resolved {
        "Saved value · launch selection unverified"
    } else if different {
        "Different saved values · last assignment shown"
    } else if repeated {
        "Repeated assignment · same saved value"
    } else {
        match (key, value.as_deref()) {
            (Key::Vkd3dConfig, Some("")) => "Empty assignment · no explicit flags requested",
            (Key::Vkd3dConfig, _) => "Saved VKD3D options · no tuning change assessed",
            (Key::MesaCache, Some("true")) => "Disk shader cache disabled by this override",
            (Key::MesaCache, Some("false")) => "Disk shader cache allowed by this override",
            (Key::Software, Some("true")) => "Software rendering requested for Mesa OpenGL",
            (Key::Software, Some("false")) => "Software rendering is not forced by this override",
            (Key::Vkd3dCache, Some("0")) => "VKD3D's own shader cache is disabled by this override",
            (Key::Vkd3dCache, Some("<private path>")) => {
                "Custom cache location · path kept private"
            }
            (Key::MesaDevice, Some("list")) => "Lists devices · does not select a GPU",
            (Key::GlxVendor, _) => "OpenGL GLX only · not a Vulkan selector",
            (Key::VulkanDisable | Key::VulkanSelect, Some("")) => {
                "Empty filter · no patterns requested"
            }
            (Key::VulkanDisable, Some("*")) if has_loader_override(report, Key::VulkanSelect) => {
                "All-driver filter · SELECT exceptions also set"
            }
            (Key::VulkanDisable, Some("*")) => "Requests disabling every discovered Vulkan driver",
            (Key::VulkanDisable, _) => "Excludes matching Vulkan driver manifests",
            (Key::VulkanSelect, _) => "Allows only matching Vulkan driver manifests",
            (Key::VulkanFiles, _) => "Replaces normal driver discovery · paths private",
            (Key::VulkanLegacyFiles, _) if has_loader_override(report, Key::VulkanFiles) => {
                "Ignored when VK_DRIVER_FILES is set"
            }
            (Key::VulkanLegacyFiles, _) => "Legacy driver-discovery override · paths private",
            (Key::VulkanAddFiles, _)
                if has_loader_override(report, Key::VulkanFiles)
                    || has_loader_override(report, Key::VulkanLegacyFiles) =>
            {
                "Ignored when a driver-file override is set"
            }
            (Key::VulkanAddFiles, _) => "Adds driver manifests · paths private",
            (Key::DxvkFilterDeviceName, _) => "DXVK GPU device-name filter",
            (Key::Mangohud, Some("1")) => "MangoHud overlay requested via environment",
            (Key::Mangohud, Some("0")) => "MangoHud environment override disabled",
            (Key::MangohudDlsym, Some("1")) => "MangoHud dlsym hooking requested",
            (Key::MangohudDlsym, Some("0")) => "MangoHud dlsym hooking disabled",
            (Key::EnableVkbasalt, Some("1")) => "vkBasalt post-processing requested",
            (Key::EnableVkbasalt, Some("0")) => "vkBasalt post-processing disabled",
            (Key::MesaVkWsiPresentMode, _) => "Mesa Vulkan WSI present-mode override",
            _ => "GPU request · active renderer unverified",
        }
    };
    let mut facts = vec![
        format!("Option: {}", key.name()),
        note.into(),
        key.description().into(),
    ];
    if key == Key::Vkd3dConfig {
        facts.push(config_description(value.as_deref()).into());
        facts.push("descriptor_heap and no_upload_hvv are different options. A report about upload-heap behavior does not establish a problem with the descriptor-heap path. Device feature support, selected renderer and loaded component are not verified here.".into());
    }
    for d in &entries {
        facts.push(format!(
            "{}: {}={} · {}{}",
            d.origin.map_or("source unverified", Origin::id),
            key.name(),
            d.value
                .as_deref()
                .and_then(|v| literal(key, v))
                .as_deref()
                .unwrap_or("unsupported value"),
            d.selection.label(),
            d.issue.map_or_else(String::new, |i| format!(" · {i:?}"))
        ));
    }
    if resolved && let Some(origin) = shown.origin {
        facts.push(format!("Edit location: {}. This is the last collected assignment to this variable. Earlier declarations are retained above.", origin.label()));
    }
    if repeated {
        facts.push(if resolved { "A later literal assignment replaces an earlier value of the same variable. Repetition does not create additional active graphics layers." }
            else { "Compare the saved declarations. Their execution order or applicability is unresolved; no winner is established." }.into());
    }
    facts.extend(target_context(report, key, value.as_deref()));
    facts.push("Saved launch configuration only. Inherited environment, uncollected wrappers, container device access and the application's renderer/device choice are not established. No graphics API or benchmark was run.".into());
    facts.push(key.reference().into());
    if let Some(profile) = &report.launch.launcher_configuration {
        facts.extend(profile.facts());
    }
    Some(Setting {
        key,
        value,
        origin: shown.origin,
        resolved,
        disabled,
        repeated,
        different,
        note,
        facts,
    })
}

fn has_loader_override(report: &AutomaticReport, key: Key) -> bool {
    report
        .configuration
        .graphics
        .iter()
        .any(|d| d.key == key && !matches!(d.selection, Selection::Disabled | Selection::Bypassed))
}

pub fn vendor_id(vendor: GpuVendor) -> Option<u16> {
    match vendor {
        GpuVendor::Nvidia => Some(0x10de),
        GpuVendor::Amd => Some(0x1002),
        GpuVendor::Intel => Some(0x8086),
        _ => None,
    }
}

fn target_context(report: &AutomaticReport, key: Key, value: Option<&str>) -> Vec<String> {
    let Some(value) = value else {
        return vec![];
    };
    if let Some(target) = pci_target(report, key, value) {
        return vec![target.label, "PCI matching describes the hardware visible during collection. It does not establish Vulkan visibility, renderer use, an external GPU that will be reconnected, or that the selector causes a failure.".into()];
    }
    if key == Key::DriPrime && value.starts_with("pci-") {
        return vec!["PCI-address selector retained. This capture's GPU inventory does not retain PCI addresses; no device or index mapping is inferred.".into()];
    }
    if matches!(key, Key::DriPrime | Key::Vkd3dDevice)
        && value
            .trim_end_matches('!')
            .bytes()
            .all(|b| b.is_ascii_digit())
    {
        return vec!["GPU indices and PCI order are not interchangeable. DRI_PRIME counts non-default GPUs; VKD3D_VULKAN_DEVICE counts enumerated Vulkan devices starting at zero. GSA does not map either index to a PCI device.".into()];
    }
    vec![]
}

pub struct GpuView {
    pub title: String,
    pub driver: String,
    pub selection: String,
    pub facts: Vec<String>,
}

/// Installed-hardware names and saved choices, without inferring the game's device.
pub fn inventory(report: &AutomaticReport) -> Vec<GpuView> {
    let selectors: Vec<_> = settings(report)
        .into_iter()
        .filter(|s| {
            !matches!(
                s.key,
                Key::MesaCache
                    | Key::Software
                    | Key::GlxVendor
                    | Key::Vkd3dCache
                    | Key::Mangohud
                    | Key::MangohudDlsym
                    | Key::EnableVkbasalt
                    | Key::MesaVkWsiPresentMode
            )
        })
        .collect();
    report
        .system
        .gpus
        .iter()
        .enumerate()
        .map(|(index, gpu)| {
            let device = if hex(&gpu.pci_device, 4) {
                gpu.pci_device.as_str()
            } else {
                "unavailable"
            };
            let driver = gpu
                .driver
                .as_deref()
                .filter(|v| {
                    matches!(
                        *v,
                        "nvidia" | "nouveau" | "amdgpu" | "radeon" | "i915" | "xe"
                    )
                })
                .unwrap_or("unverified");
            let name = gpu.name.as_ref().filter(|n| super::super::gpu_names::label(&n.label).is_some());
            let title = gpu_title(gpu);
            let version = gpu.driver_version.as_deref().filter(|s| !s.is_empty() && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_digit() || b == b'.'));
            let driver = format!("Kernel driver: {driver}{}", version.map_or_else(String::new, |v| format!(" · {v}")));
            let selection = if selectors.is_empty() {
                "GPU choice: no explicit selection found in the settings checked.".into()
            } else {
                format!("GPU choice: {} saved selection setting{}. See More info.", selectors.len(), if selectors.len() == 1 { "" } else { "s" })
            };
            let mut facts = vec![format!("Installed GPU {}: {title}", index + 1), driver.clone()];
            if let Some(id) = vendor_id(gpu.vendor) {
                facts.push(format!("PCI identifier: {id:04x}:{device}"));
            } else {
                facts.push(format!("PCI device: {device}"));
            }
            if let Some(name) = name {
                facts.push(format!("Name lookup: {}\nSource: /usr/share/{} (installed PCI ID database). A PCI ID may describe a model family rather than an exact board variant.", name.label, name.source.path()));
            } else {
                facts.push("Model name: unavailable in this assessment. The PCI identifier is retained above.".into());
            }
            facts.push(selection.clone());
            if let Some(scan) = report.system.pci_inventory { facts.push(format!("PCI inventory: {} devices checked · {}. Vulkan device enumeration and application selection are separate.", scan.devices_checked, if scan.complete { "completed" } else { "incomplete" })); }
            for vk in report
                .system
                .vulkan_devices
                .iter()
                .filter(|v| v.vendor == gpu.vendor && v.pci_device == gpu.pci_device)
            {
                let exts = if vk.extensions.is_empty() {
                    "none of the tracked extensions".to_owned()
                } else {
                    vk.extensions
                        .iter()
                        .map(|e| e.name())
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                let drv_ver = vk
                    .driver_version
                    .as_deref()
                    .map_or_else(String::new, |v| format!(" {v}"));
                facts.push(format!(
                    "Host Vulkan probe: {}{drv_ver} (API {}) · Tracked extensions: {exts}. Probed via unprivileged host vulkaninfo; container runtimes may differ.",
                    vk.driver_id.label(),
                    vk.api_version
                ));
            }
            for selector in &selectors {
                facts.push(format!("{}={} · {}\n{}", selector.key.name(), selector.value.as_deref().unwrap_or("unsupported value"), selector.origin.map_or("Source not established", Origin::label), selector.note));
                facts.extend(target_context(report, selector.key, selector.value.as_deref()));
            }
            facts.push("Game GPU: not established by this assessment. The game and driver can choose a GPU automatically; saved selection settings are not proof of use. The GPU number above is only this list's order.".into());
            facts.push("Driver version: collected from the loaded kernel module. Vulkan/OpenGL driver libraries and low-latency settings are separate checks.".into());
            GpuView { title, driver, selection, facts }
        })
        .collect()
}
