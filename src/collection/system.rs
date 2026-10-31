use super::{
    adapters::Collector,
    discovery::Paths,
    formats,
    io::{Host, Kind},
    model::*,
};
use crate::model::{FactKind, GpuVendor};
use std::path::Path;

fn read<H: Host>(c: &mut Collector<'_, H>, path: &Path, source: &str) -> Option<String> {
    match c.host.read(path, 4096) {
        Ok(data) => {
            c.observations.push(Observation {
                source: source.into(),
                method: Method::Sysfs,
                kind: FactKind::Included,
                sha256: Some(data.hash),
            });
            std::str::from_utf8(&data.bytes)
                .ok()
                .map(|s| s.trim().to_owned())
        }
        Err(issue) => {
            gap(&mut c.gaps, Area::System, source, issue);
            None
        }
    }
}
fn number(text: &str) -> Option<u32> {
    u32::from_str_radix(text.strip_prefix("0x")?, 16).ok()
}
fn version(text: &str) -> Option<String> {
    (!text.is_empty() && text.len() <= 40 && text.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
        .then(|| text.into())
}

pub(crate) fn collect<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    session: Option<&str>,
) -> System {
    let mut result = System::default();
    match c.host.list(&paths.sys.join("bus/pci/devices")) {
        Ok(devices) => {
            for device in devices.into_iter().take(512) {
                let Ok(root) = c
                    .host
                    .resolve_root(&paths.sys.join("bus/pci/devices").join(device.name))
                else {
                    gap(
                        &mut c.gaps,
                        Area::System,
                        "gpu.device",
                        CollectionIssue::Unreadable,
                    );
                    continue;
                };
                if !root.starts_with(paths.sys.join("devices")) {
                    gap(
                        &mut c.gaps,
                        Area::System,
                        "gpu.device",
                        CollectionIssue::UnsafePath,
                    );
                    continue;
                }
                let Some(class) = read(c, &root.join("class"), "pci.class")
                    .as_deref()
                    .and_then(number)
                else {
                    continue;
                };
                if class >> 16 != 3 {
                    continue;
                }
                let Some(vendor) = read(c, &root.join("vendor"), "gpu.vendor")
                    .as_deref()
                    .and_then(number)
                else {
                    continue;
                };
                let Some(device) = read(c, &root.join("device"), "gpu.device_id")
                    .as_deref()
                    .and_then(number)
                else {
                    continue;
                };
                let driver = c
                    .host
                    .resolve_root(&root.join("driver"))
                    .ok()
                    .filter(|p| p.starts_with(paths.sys.join("bus/pci/drivers")))
                    .and_then(|p| p.file_name()?.to_str().map(str::to_owned))
                    .filter(|s| {
                        matches!(
                            s.as_str(),
                            "nvidia" | "nouveau" | "amdgpu" | "radeon" | "i915" | "xe"
                        )
                    });
                let driver_version = driver
                    .as_ref()
                    .and_then(|driver| {
                        read(
                            c,
                            &paths.sys.join("module").join(driver).join("version"),
                            "gpu.driver_version",
                        )
                    })
                    .and_then(|s| version(&s));
                result.gpus.push(Gpu {
                    vendor: match vendor {
                        0x10de => GpuVendor::Nvidia,
                        0x1002 => GpuVendor::Amd,
                        0x8086 => GpuVendor::Intel,
                        _ => GpuVendor::Other,
                    },
                    pci_device: format!("{device:04x}"),
                    driver,
                    driver_version,
                });
            }
        }
        Err(issue) => gap(&mut c.gaps, Area::System, "pci.devices", issue),
    }
    result.gpus.sort_by(|a, b| a.pci_device.cmp(&b.pci_device));
    result.kernel = read(
        c,
        &paths.proc.join("sys/kernel/osrelease"),
        "kernel.release",
    )
    .and_then(|s| version(s.split('-').next().unwrap_or("")));
    result.session = session
        .filter(|s| matches!(*s, "wayland" | "x11"))
        .map(str::to_owned);
    if result.session.is_some() {
        c.observations.push(Observation {
            source: "XDG_SESSION_TYPE".into(),
            method: Method::Environment,
            kind: FactKind::Configured,
            sha256: None,
        });
    }
    if let Ok(entries) = c.host.list(&paths.share.join("vulkan/icd.d")) {
        for entry in entries.into_iter().take(64) {
            if entry.kind != Kind::File || !entry.name.to_string_lossy().ends_with(".json") {
                continue;
            }
            let file = paths.share.join("vulkan/icd.d").join(entry.name);
            if let Ok(value) = c.doc(&file, Area::System, "vulkan.icd_manifest", "json")
                && let Some(version) =
                    formats::string(&value, &["ICD", "api_version"]).and_then(version)
            {
                result.vulkan_manifest_api_versions.push(version);
            }
        }
    }
    result.vulkan_manifest_api_versions.sort();
    result.vulkan_manifest_api_versions.dedup();
    if result.gpus.is_empty() {
        gap(
            &mut c.gaps,
            Area::System,
            "gpu",
            CollectionIssue::NotCollected,
        );
    }
    gap(
        &mut c.gaps,
        Area::System,
        "gpu_model_name_mesa_and_runtime_vulkan",
        CollectionIssue::NotCollected,
    );
    result
}
