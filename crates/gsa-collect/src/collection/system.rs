use super::{
    adapters::Collector,
    discovery::Paths,
    formats,
    io::{Host, Kind},
    model::*,
};
use gsa_core::model::{FactKind, GpuVendor};
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    ffi::OsStr,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum MountFilesystem {
    Ext4,
    Btrfs,
    Xfs,
    Tmpfs,
    Ntfs,
    Exfat,
    Vfat,
    Fuse,
    Other,
}

impl MountFilesystem {
    pub fn is_windows_fs(self) -> bool {
        matches!(self, Self::Ntfs | Self::Exfat | Self::Vfat)
    }
}

pub(crate) fn probe_filesystem_type(path: &Path) -> Option<MountFilesystem> {
    let stat = rustix::fs::statfs(path).ok()?;
    let fs = match stat.f_type as u64 {
        0xEF53 => MountFilesystem::Ext4,
        0x9123_683E => MountFilesystem::Btrfs,
        0x5846_5342 => MountFilesystem::Xfs,
        0x0102_1994 => MountFilesystem::Tmpfs,
        0x5346_544E | 0x7366_746E => MountFilesystem::Ntfs, // NTFS_SB_MAGIC / ntfs3
        0x2011_BAB0 => MountFilesystem::Exfat,
        0x4D44 => MountFilesystem::Vfat,
        0x6573_5546 => classify_fuse_filesystem(path).unwrap_or(MountFilesystem::Fuse),
        _ => MountFilesystem::Other,
    };
    Some(fs)
}

fn unescape_mountinfo_field(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\'
            && i + 3 < bytes.len()
            && bytes[i + 1..i + 4]
                .iter()
                .all(|b| (b'0'..=b'7').contains(b))
            && let Ok(oct) = std::str::from_utf8(&bytes[i + 1..i + 4])
            && let Ok(val) = u8::from_str_radix(oct, 8)
        {
            out.push(val);
            i += 4;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(crate) fn classify_fuse_from_mountinfo(
    path: &Path,
    mountinfo: &str,
) -> Option<MountFilesystem> {
    let mut best_len = 0usize;
    let mut best_match: Option<(&str, &str, &str)> = None;
    for line in mountinfo.lines().take(2048) {
        let Some((left, right)) = line.split_once(" - ") else {
            continue;
        };
        let mut left_fields = left.split(' ');
        let _mount_id = left_fields.next();
        let _parent_id = left_fields.next();
        let Some(maj_min) = left_fields.next() else {
            continue;
        };
        let _root = left_fields.next();
        let Some(raw_mp) = left_fields.next() else {
            continue;
        };
        let mp = unescape_mountinfo_field(raw_mp);
        let mp_path = Path::new(&mp);
        if path.starts_with(mp_path) && mp.len() >= best_len {
            let mut right_fields = right.split(' ');
            let Some(fs_type) = right_fields.next() else {
                continue;
            };
            let _source = right_fields.next();
            let super_opts = right_fields.next().unwrap_or("");
            best_len = mp.len();
            best_match = Some((fs_type, super_opts, maj_min));
        }
    }
    let (fs_type, super_opts, maj_min) = best_match?;
    let ft = fs_type.to_ascii_lowercase();
    if ft.contains("ntfs") {
        return Some(MountFilesystem::Ntfs);
    }
    if ft.contains("exfat") {
        return Some(MountFilesystem::Exfat);
    }
    if ft.contains("vfat") || ft == "fuse.fat" {
        return Some(MountFilesystem::Vfat);
    }
    if ft == "fuseblk" {
        let opts = super_opts.to_ascii_lowercase();
        if opts.contains("ntfs") {
            return Some(MountFilesystem::Ntfs);
        }
        if opts.contains("exfat") {
            return Some(MountFilesystem::Exfat);
        }
        if let Ok(udev) = std::fs::read_to_string(format!("/run/udev/data/b{maj_min}")) {
            for uline in udev.lines().take(128) {
                if let Some(id_fs) = uline.strip_prefix("E:ID_FS_TYPE=") {
                    let id_fs = id_fs.trim().to_ascii_lowercase();
                    if id_fs.contains("ntfs") {
                        return Some(MountFilesystem::Ntfs);
                    }
                    if id_fs == "exfat" {
                        return Some(MountFilesystem::Exfat);
                    }
                    if id_fs == "vfat" || id_fs == "fat32" || id_fs == "fat16" {
                        return Some(MountFilesystem::Vfat);
                    }
                }
            }
        }
    }
    None
}

fn classify_fuse_filesystem(path: &Path) -> Option<MountFilesystem> {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mountinfo = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
    classify_fuse_from_mountinfo(&canonical, &mountinfo)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum CpuVendor {
    Amd,
    Intel,
    Arm,
    Other,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CpuTopology {
    pub logical_cpus: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub physical_cores: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vendor: Option<CpuVendor>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hybrid_pe: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub amd_x3d_dual_ccd: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RlimitNofile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub soft: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hard: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct HostTelemetry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vm_max_map_count: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split_lock_mitigate: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rlimit_nofile: Option<RlimitNofile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_fs_type: Option<MountFilesystem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix_fs_type: Option<MountFilesystem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vulkan_icd_count: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vulkan_icd_has_32bit: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_topology: Option<CpuTopology>,
    #[serde(skip)]
    pub full_kernel_release: Option<String>,
    #[serde(skip)]
    pub cpu_has_split_or_bus_lock_detect: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schema", schemars(length(max = 16)))]
    pub extended_vulkan: Vec<super::vulkan_probe::ExtendedVulkanDevice>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schema", schemars(length(max = 16)))]
    pub gpu_pci_health: Vec<super::host_health::GpuPciHealth>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nvidia_module_health: Option<super::host_health::NvidiaModuleHealth>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk_free: Option<super::host_health::DiskFreeSpace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<super::host_health::MemoryTelemetry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_audio_daemon: Option<super::host_health::ActiveAudioDaemon>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amd_dpm_performance_level: Option<super::host_health::AmdDpmPerformanceLevel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amd_x3d_mode: Option<super::host_health::AmdX3dMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub displays: Option<super::host_health::DisplayTelemetry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flatpak_overrides: Option<super::flatpak_overrides::FlatpakOverrides>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix_integrity: Option<super::prefix_integrity::PrefixIntegrity>,
}

impl HostTelemetry {
    pub fn is_empty(&self) -> bool {
        self.vm_max_map_count.is_none()
            && self.split_lock_mitigate.is_none()
            && self.rlimit_nofile.is_none()
            && self.game_fs_type.is_none()
            && self.prefix_fs_type.is_none()
            && self.vulkan_icd_count.is_none()
            && self.vulkan_icd_has_32bit.is_none()
            && self.cpu_topology.is_none()
            && self.extended_vulkan.is_empty()
            && self.gpu_pci_health.is_empty()
            && self.nvidia_module_health.is_none()
            && self.disk_free.is_none()
            && self.memory.is_none()
            && self.active_audio_daemon.is_none()
            && self.amd_dpm_performance_level.is_none()
            && self.amd_x3d_mode.is_none()
            && self.displays.is_none()
            && self.flatpak_overrides.is_none()
            && self.prefix_integrity.is_none()
    }
}

fn read<H: Host>(c: &mut Collector<'_, H>, path: &Path, source: &str) -> Option<String> {
    match c.host.read(path, 4096) {
        Ok(data) => {
            c.observations.push(Observation {
                source: source.into(),
                method: Method::Sysfs,
                kind: FactKind::Included,
                sha256: Some(data.hash),
            });
            match std::str::from_utf8(&data.bytes) {
                Ok(text) => Some(text.trim().to_owned()),
                Err(_) => {
                    gap(
                        &mut c.gaps,
                        Area::System,
                        source,
                        CollectionIssue::UnsupportedFormat,
                    );
                    None
                }
            }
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
fn read_number<H: Host>(
    c: &mut Collector<'_, H>,
    path: &Path,
    source: &str,
    max: u32,
) -> Option<u32> {
    let text = read(c, path, source)?;
    let value = number(&text).filter(|n| *n <= max);
    if value.is_none() {
        gap(
            &mut c.gaps,
            Area::System,
            source,
            CollectionIssue::UnsupportedFormat,
        );
    }
    value
}
fn version(text: &str) -> Option<String> {
    (!text.is_empty() && text.len() <= 40 && text.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
        .then(|| text.into())
}

fn sanitize_kernel_release(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > 96 {
        return None;
    }
    let mut parts = raw.split('-');
    let base = version(parts.next()?)?;
    let rest: Vec<&str> = parts.collect();
    if rest.is_empty() {
        return Some(base);
    }
    const ALLOWED_FLAVORS: &[&str] = &[
        "cachyos", "zen", "valve", "neptune", "steamos", "lts", "tkg", "bore", "eevdf", "rt",
        "hardened", "liquorix", "xanmod", "arch", "fedora", "generic", "default",
    ];
    let has_known_flavor = rest.iter().any(|seg| {
        let lower = seg.to_ascii_lowercase();
        ALLOWED_FLAVORS
            .iter()
            .any(|flavor| lower == *flavor || lower.starts_with(flavor))
    });
    let all_safe_segments = rest.iter().all(|seg| {
        !seg.is_empty()
            && seg.len() <= 24
            && seg
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_')
    });
    if has_known_flavor && all_safe_segments {
        Some(format!("{base}-{}", rest.join("-")))
    } else {
        Some(base)
    }
}

fn sanitize_full_kernel_string(raw: &str) -> Option<String> {
    let raw = raw.trim();
    (!raw.is_empty()
        && raw.len() <= 96
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'+')))
    .then(|| raw.to_owned())
}

fn read_proc_u64<H: Host>(c: &Collector<'_, H>, path: &Path) -> Option<u64> {
    let data = c.host.read(path, 128).ok()?;
    std::str::from_utf8(&data.bytes)
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()
}

#[doc(hidden)]
pub fn collect<H: Host>(c: &mut Collector<'_, H>, paths: &Paths, session: Option<&str>) -> System {
    collect_with_telemetry(c, paths, session).0
}

pub(crate) fn collect_with_telemetry<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    session: Option<&str>,
) -> (System, HostTelemetry) {
    let mut result = System::default();
    let mut telemetry = HostTelemetry::default();
    let mut pci_inventory = PciInventory {
        devices_checked: 0,
        complete: false,
    };
    let mut gpu_ids = Vec::new();
    match c.host.list(&paths.sys.join("bus/pci/devices")) {
        Ok(devices) => {
            let names: Vec<_> = devices.iter().map(|entry| entry.name.clone()).collect();
            pci_inventory.complete = devices.len() <= 512;
            if !pci_inventory.complete {
                gap(
                    &mut c.gaps,
                    Area::System,
                    "pci.devices",
                    CollectionIssue::Limit,
                );
            }
            for device in devices.into_iter().take(512) {
                pci_inventory.devices_checked += 1;
                let Ok(root) = c
                    .host
                    .resolve_root(&paths.sys.join("bus/pci/devices").join(device.name))
                else {
                    pci_inventory.complete = false;
                    gap(
                        &mut c.gaps,
                        Area::System,
                        "gpu.device",
                        CollectionIssue::Unreadable,
                    );
                    continue;
                };
                if !root.starts_with(paths.sys.join("devices")) {
                    pci_inventory.complete = false;
                    gap(
                        &mut c.gaps,
                        Area::System,
                        "gpu.device",
                        CollectionIssue::UnsafePath,
                    );
                    continue;
                }
                let Some(class) = read_number(c, &root.join("class"), "pci.class", 0xff_ffff)
                else {
                    pci_inventory.complete = false;
                    continue;
                };
                if class >> 16 != 3 {
                    continue;
                }
                let Some(vendor) = read_number(c, &root.join("vendor"), "gpu.vendor", 0xffff)
                else {
                    pci_inventory.complete = false;
                    continue;
                };
                let Some(device) = read_number(c, &root.join("device"), "gpu.device_id", 0xffff)
                else {
                    pci_inventory.complete = false;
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
                let (vendor_id, device_id) = (vendor as u16, device as u16);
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
                let gpu_vendor = match vendor {
                    0x10de => GpuVendor::Nvidia,
                    0x1002 => GpuVendor::Amd,
                    0x8086 => GpuVendor::Intel,
                    _ => GpuVendor::Other,
                };
                if let Some(pci_health) =
                    super::host_health::collect_gpu_pci_health(c.host, &root, gpu_vendor, device_id)
                {
                    telemetry.gpu_pci_health.push(pci_health);
                }
                result.gpus.push(Gpu {
                    vendor: gpu_vendor,
                    pci_device: format!("{device:04x}"),
                    name: None,
                    driver,
                    driver_version,
                });
                gpu_ids.push((vendor_id, device_id));
            }
            let issue = match c.host.list(&paths.sys.join("bus/pci/devices")) {
                Ok(after) if after.iter().map(|entry| &entry.name).eq(names.iter()) => None,
                Ok(_) => Some(CollectionIssue::Changed),
                Err(issue) => Some(issue),
            };
            if let Some(issue) = issue {
                pci_inventory.complete = false;
                gap(&mut c.gaps, Area::System, "pci.devices", issue);
            }
        }
        Err(issue) => gap(&mut c.gaps, Area::System, "pci.devices", issue),
    }
    result.pci_inventory = Some(pci_inventory);
    let names = super::gpu_names::collect(c, paths, &gpu_ids);
    for (gpu, id) in result.gpus.iter_mut().zip(gpu_ids) {
        gpu.name = names.get(&id).cloned();
    }
    if result.gpus.iter().any(|gpu| gpu.name.is_none()) {
        gap(
            &mut c.gaps,
            Area::System,
            "gpu.model_name",
            CollectionIssue::NotCollected,
        );
    }
    result.gpus.sort_by(|a, b| a.pci_device.cmp(&b.pci_device));
    let raw_kernel = read(
        c,
        &paths.proc.join("sys/kernel/osrelease"),
        "kernel.release",
    );
    telemetry.full_kernel_release = raw_kernel.as_deref().and_then(sanitize_full_kernel_string);
    result.kernel = raw_kernel.as_deref().and_then(sanitize_kernel_release);
    telemetry.vm_max_map_count = read_proc_u64(c, &paths.proc.join("sys/vm/max_map_count"));
    telemetry.split_lock_mitigate =
        read_proc_u64(c, &paths.proc.join("sys/kernel/split_lock_mitigate"))
            .and_then(|v| u32::try_from(v).ok());
    let nofile = rustix::process::getrlimit(rustix::process::Resource::Nofile);
    if nofile.current.is_some() || nofile.maximum.is_some() {
        telemetry.rlimit_nofile = Some(RlimitNofile {
            soft: nofile.current,
            hard: nofile.maximum,
        });
    }
    let (cpu_topology, split_or_bus_lock_detect) = collect_cpu_topology(c, paths);
    telemetry.cpu_topology = cpu_topology;
    telemetry.cpu_has_split_or_bus_lock_detect = split_or_bus_lock_detect;
    telemetry.nvidia_module_health =
        super::host_health::collect_nvidia_module_health(c.host, paths);
    let cache_dir = super::host_health::resolve_cache_dir(paths);
    if let Some(cache_free) = super::host_health::probe_free_bytes(c.host, &cache_dir) {
        telemetry.disk_free = Some(super::host_health::DiskFreeSpace {
            cache_free_bytes: Some(cache_free),
            ..Default::default()
        });
    }
    telemetry.memory = super::host_health::collect_memory_telemetry(c.host, paths);
    telemetry.amd_dpm_performance_level = super::host_health::collect_amd_dpm_level(c.host, paths);
    telemetry.amd_x3d_mode = super::host_health::collect_amd_x3d_mode(c.host, paths);
    telemetry.displays = super::host_health::collect_display_telemetry(c.host, paths);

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

    let mut icd_files = BTreeSet::new();
    let icd_dirs = [
        paths.share.join("vulkan/icd.d"),
        paths.etc.join("vulkan/icd.d"),
        PathBuf::from("/usr/local/share/vulkan/icd.d"),
        PathBuf::from("/run/opengl-driver/share/vulkan/icd.d"),
        PathBuf::from("/run/opengl-driver-32/share/vulkan/icd.d"),
        PathBuf::from("/usr/lib/x86_64-linux-gnu/GL/vulkan/icd.d"),
        PathBuf::from("/usr/lib/i386-linux-gnu/GL/vulkan/icd.d"),
        PathBuf::from("/usr/lib/x86_64-linux-gnu/GL/default/vulkan/icd.d"),
        PathBuf::from("/usr/lib/i386-linux-gnu/GL/default/vulkan/icd.d"),
    ];
    for dir in &icd_dirs {
        // Resolve symlinked distro base directories (e.g. NixOS `/run/opengl-driver`,
        // Fedora Silverblue/Bazzite `/usr/local -> /var/usrlocal`) before NO_SYMLINKS listing.
        let resolved_dir = c.host.resolve_root(dir).unwrap_or_else(|_| dir.clone());
        if let Ok(entries) = c.host.list(&resolved_dir) {
            for entry in entries.into_iter().take(64) {
                if !entry.name.to_string_lossy().ends_with(".json") {
                    continue;
                }
                let candidate = resolved_dir.join(entry.name);
                if entry.kind == Kind::File {
                    icd_files.insert(candidate);
                } else if entry.kind == Kind::Symlink
                    && let Ok(real) = c.host.resolve_root(&candidate)
                {
                    icd_files.insert(real);
                }
            }
        }
    }
    for env_key in ["VK_DRIVER_FILES", "VK_ICD_FILENAMES"] {
        if let Some(raw) = std::env::var_os(env_key) {
            for path in std::env::split_paths(&raw).take(32) {
                if !gsa_storage::physical_syntax(&path) {
                    continue;
                }
                let resolved = c.host.resolve_root(&path).unwrap_or(path);
                if resolved.extension().and_then(|e| e.to_str()) == Some("json") {
                    icd_files.insert(resolved);
                } else if let Ok(entries) = c.host.list(&resolved) {
                    for entry in entries.into_iter().take(64) {
                        if !entry.name.to_string_lossy().ends_with(".json") {
                            continue;
                        }
                        let candidate = resolved.join(entry.name);
                        if entry.kind == Kind::File {
                            icd_files.insert(candidate);
                        } else if entry.kind == Kind::Symlink
                            && let Ok(real) = c.host.resolve_root(&candidate)
                        {
                            icd_files.insert(real);
                        }
                    }
                }
            }
        }
    }
    let mut icd_count = 0u32;
    let mut has_hw_32 = false;
    let mut has_hw_64 = false;
    let mut bare_sonames = Vec::new();
    for file in icd_files.into_iter().take(64) {
        if let Ok(value) = c.doc(&file, Area::System, "vulkan.icd_manifest", "json") {
            icd_count = icd_count.saturating_add(1);
            if let Some(version) =
                formats::string(&value, &["ICD", "api_version"]).and_then(version)
            {
                result.vulkan_manifest_api_versions.push(version);
            }
            match classify_vulkan_icd_manifest(&file, &value) {
                VulkanIcdArch::Hardware32 => has_hw_32 = true,
                VulkanIcdArch::Hardware64 => has_hw_64 = true,
                VulkanIcdArch::BareSoname(soname) => bare_sonames.push(soname),
                VulkanIcdArch::Software | VulkanIcdArch::Unknown => {}
            }
        }
    }
    telemetry.vulkan_icd_count = Some(icd_count);
    telemetry.vulkan_icd_has_32bit = if has_hw_32 {
        Some(true)
    } else if !bare_sonames.is_empty() {
        probe_bare_sonames_32bit(c.host, &bare_sonames)
    } else if has_hw_64 {
        Some(false)
    } else {
        None
    };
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
    let vk_result = match c.host.vulkan_devices_extended() {
        Ok(extended) => {
            let mut devices: Vec<super::vulkan_probe::VulkanDevice> =
                extended.iter().map(|d| d.device.clone()).collect();
            devices.sort();
            devices.dedup();
            telemetry.extended_vulkan = extended;
            Ok(devices)
        }
        Err(CollectionIssue::NotCollected) => c.host.vulkan_devices(),
        Err(err) => Err(err),
    };
    match vk_result {
        Ok(devices) => {
            c.observations.push(Observation {
                source: "vulkan.devices".into(),
                method: Method::VulkanProbe,
                kind: FactKind::Included,
                sha256: None,
            });
            for gpu in &mut result.gpus {
                if gpu.driver_version.is_none()
                    && let Some(vk) = devices
                        .iter()
                        .find(|d| d.vendor == gpu.vendor && d.pci_device == gpu.pci_device)
                        .or_else(|| {
                            devices
                                .iter()
                                .find(|d| d.vendor == gpu.vendor && d.is_hardware())
                        })
                {
                    gpu.driver_version = vk.driver_version.clone();
                }
            }
            result.vulkan_devices = devices;
            gap(
                &mut c.gaps,
                Area::System,
                "gpu_runtime_selection",
                CollectionIssue::NotCollected,
            );
        }
        Err(issue) => {
            gap(&mut c.gaps, Area::System, "vulkan.devices", issue);
            gap(
                &mut c.gaps,
                Area::System,
                "gpu_user_space_driver_and_runtime_selection",
                CollectionIssue::NotCollected,
            );
        }
    }
    let (host_caps, active_audio_daemon) = collect_host_capabilities_with_audio(c, paths);
    if active_audio_daemon.is_some() {
        telemetry.active_audio_daemon = active_audio_daemon;
    }
    if !host_caps.is_empty() {
        result.host_capabilities = Some(host_caps);
    }
    if !telemetry.is_empty() {
        result.telemetry = Some(telemetry.clone());
    }
    (result, telemetry)
}

fn collect_cpu_topology<H: Host>(
    c: &Collector<'_, H>,
    paths: &Paths,
) -> (Option<CpuTopology>, Option<bool>) {
    let Ok(data) = c.host.read(&paths.proc.join("cpuinfo"), 512 * 1024) else {
        return (None, None);
    };
    let Ok(text) = std::str::from_utf8(&data.bytes) else {
        return (None, None);
    };
    let mut logical = 0u16;
    let mut vendor: Option<CpuVendor> = None;
    let mut is_x3d = false;
    let mut current_phys: Option<u32> = None;
    let mut current_core: Option<u32> = None;
    let mut core_pairs = BTreeSet::new();
    let mut cpu_cores_fallback: Option<u16> = None;
    let mut saw_flags_line = false;
    let mut has_split_or_bus_lock_detect = false;

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if let (Some(p), Some(core)) = (current_phys.take(), current_core.take()) {
                core_pairs.insert((p, core));
            }
            continue;
        }
        let Some((k, v)) = trimmed.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match key {
            "processor" => {
                logical = logical.saturating_add(1);
            }
            "vendor_id" if vendor.is_none() => {
                vendor = Some(match val {
                    "AuthenticAMD" => CpuVendor::Amd,
                    "GenuineIntel" => CpuVendor::Intel,
                    s if s.contains("ARM") || s.contains("arm") => CpuVendor::Arm,
                    _ => CpuVendor::Other,
                });
            }
            "model name" => {
                if val.to_ascii_uppercase().contains("X3D") {
                    is_x3d = true;
                }
            }
            "flags" => {
                saw_flags_line = true;
                if !has_split_or_bus_lock_detect
                    && val
                        .split_whitespace()
                        .any(|f| f == "split_lock_detect" || f == "bus_lock_detect")
                {
                    has_split_or_bus_lock_detect = true;
                }
            }
            "physical id" => {
                current_phys = val.parse().ok();
            }
            "core id" => {
                current_core = val.parse().ok();
            }
            "cpu cores" if cpu_cores_fallback.is_none() => {
                cpu_cores_fallback = val.parse().ok();
            }
            _ => (),
        }
    }
    if let (Some(p), Some(core)) = (current_phys, current_core) {
        core_pairs.insert((p, core));
    }
    if logical == 0 {
        return (None, saw_flags_line.then_some(has_split_or_bus_lock_detect));
    }
    let physical_cores = if !core_pairs.is_empty() {
        u16::try_from(core_pairs.len()).ok()
    } else {
        cpu_cores_fallback
    };
    let hybrid_pe = vendor == Some(CpuVendor::Intel)
        && c.host.list(&paths.sys.join("devices/cpu_core")).is_ok()
        && c.host.list(&paths.sys.join("devices/cpu_atom")).is_ok();
    let amd_x3d_dual_ccd = if vendor == Some(CpuVendor::Amd) && is_x3d {
        let mut l3_domains = BTreeSet::new();
        for cpu in 0..logical.min(256) {
            let path = paths.sys.join(format!(
                "devices/system/cpu/cpu{cpu}/cache/index3/shared_cpu_list"
            ));
            if let Ok(d) = c.host.read(&path, 256)
                && let Ok(s) = std::str::from_utf8(&d.bytes)
            {
                l3_domains.insert(s.trim().to_owned());
            }
        }
        l3_domains.len() > 1
    } else {
        false
    };

    (
        Some(CpuTopology {
            logical_cpus: logical,
            physical_cores,
            vendor,
            hybrid_pe,
            amd_x3d_dual_ccd,
        }),
        saw_flags_line.then_some(has_split_or_bus_lock_detect),
    )
}

pub(crate) fn parse_os_release_distro(text: &str) -> Option<DistroFamily> {
    let mut id = None;
    let mut variant_id = None;
    let mut name_lower = None;
    for line in text.lines().take(128) {
        let Some((k, v)) = line.trim().split_once('=') else {
            continue;
        };
        let v = v
            .trim()
            .trim_matches('"')
            .trim_matches('\'')
            .to_ascii_lowercase();
        match k.trim() {
            "ID" => id = Some(v),
            "VARIANT_ID" => variant_id = Some(v),
            "NAME" => name_lower = Some(v),
            _ => (),
        }
    }
    let check = |s: &str| match s {
        "cachyos" => Some(DistroFamily::Cachyos),
        "bazzite" => Some(DistroFamily::Bazzite),
        "nobara" => Some(DistroFamily::Nobara),
        "steamos" => Some(DistroFamily::Steamos),
        "arch" | "endeavouros" | "manjaro" | "garuda" => Some(DistroFamily::Arch),
        "fedora" => Some(DistroFamily::Fedora),
        "ubuntu" | "pop" | "linuxmint" => Some(DistroFamily::Ubuntu),
        "debian" => Some(DistroFamily::Debian),
        "opensuse-tumbleweed" | "opensuse-leap" | "opensuse" => Some(DistroFamily::Opensuse),
        _ => None,
    };
    if let Some(v) = variant_id.as_deref()
        && let Some(d) = check(v)
    {
        return Some(d);
    }
    if let Some(v) = id.as_deref()
        && let Some(d) = check(v)
    {
        return Some(d);
    }
    if let Some(n) = name_lower.as_deref() {
        if n.contains("bazzite") {
            return Some(DistroFamily::Bazzite);
        }
        if n.contains("cachyos") {
            return Some(DistroFamily::Cachyos);
        }
        if n.contains("nobara") {
            return Some(DistroFamily::Nobara);
        }
        if n.contains("steamos") {
            return Some(DistroFamily::Steamos);
        }
    }
    id.map(|_| DistroFamily::Other)
}

const HOST_TOOL_BIN_DIRS: &[&str] = &[
    "/usr/bin",
    "/usr/local/bin",
    "/var/usrlocal/bin",
    "/app/bin",
    "/var/lib/flatpak/exports/bin",
    "/snap/bin",
    "/run/current-system/sw/bin",
    "/home/linuxbrew/.linuxbrew/bin",
];

fn host_tool_executable<H: Host>(c: &Collector<'_, H>, bin_dir: &Path, name: &str) -> bool {
    let candidate = bin_dir.join(name);
    let Ok(resolved) = c.host.resolve_root(&candidate) else {
        return false;
    };
    c.host
        .file_info(&resolved)
        .is_ok_and(|info| info.executable_bits)
}

fn candidate_tool_dirs(paths: &Paths, path_env: Option<&OsStr>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut push_unique = |dir: PathBuf| {
        if gsa_storage::physical_syntax(&dir)
            && dir.as_os_str().len() <= 4096
            && !dirs.contains(&dir)
        {
            dirs.push(dir);
        }
    };
    if let Some(usr) = paths.share.parent() {
        push_unique(usr.join("bin"));
    }
    for dir in HOST_TOOL_BIN_DIRS {
        push_unique(PathBuf::from(dir));
    }
    if let Some(path_env) = path_env {
        for dir in std::env::split_paths(path_env).take(32) {
            if !dir.as_os_str().is_empty() {
                push_unique(dir);
            }
        }
    }
    dirs
}

fn any_host_tool_executable<H: Host>(c: &Collector<'_, H>, dirs: &[PathBuf], name: &str) -> bool {
    dirs.iter().any(|dir| host_tool_executable(c, dir, name))
}

fn collect_host_capabilities_with_audio<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
) -> (
    HostCapabilities,
    Option<super::host_health::ActiveAudioDaemon>,
) {
    let path_env = std::env::var_os("PATH");
    collect_host_capabilities_with(c, paths, path_env.as_deref())
}

fn collect_host_capabilities_with<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    path_env: Option<&OsStr>,
) -> (
    HostCapabilities,
    Option<super::host_health::ActiveAudioDaemon>,
) {
    let mut caps = HostCapabilities::default();

    // 1. Distro family from os-release (prefer Flatpak's host os-release mount when sandboxed).
    let flatpak_sandbox =
        paths.etc == Path::new("/etc") && c.host.resolve_root(Path::new("/.flatpak-info")).is_ok();
    caps.host_flatpak_sandbox = flatpak_sandbox;
    let os_release_candidates: Vec<PathBuf> = if flatpak_sandbox {
        vec![
            PathBuf::from("/run/host/etc/os-release"),
            PathBuf::from("/run/host/os-release"),
            paths.etc.join("os-release"),
        ]
    } else {
        vec![paths.etc.join("os-release")]
    };
    for candidate in os_release_candidates {
        let resolved = c.host.resolve_root(&candidate).unwrap_or(candidate);
        if let Ok(data) = c.host.read(&resolved, 8192)
            && let Ok(text) = std::str::from_utf8(&data.bytes)
        {
            caps.distro = parse_os_release_distro(text);
            break;
        }
    }

    // 2. Kernel ntsync driver (/sys/class/misc/ntsync/dev).
    let ntsync_sysfs = paths.sys.join("class/misc/ntsync/dev");
    let ntsync_sysfs = c.host.resolve_root(&ntsync_sysfs).unwrap_or(ntsync_sysfs);
    if c.host.read(&ntsync_sysfs, 64).is_ok() {
        caps.ntsync_device = true;
    }

    // 3. sched_ext scheduler state (/sys/kernel/sched_ext/state).
    if let Ok(data) = c.host.read(&paths.sys.join("kernel/sched_ext/state"), 64)
        && std::str::from_utf8(&data.bytes).is_ok_and(|s| s.trim().eq_ignore_ascii_case("enabled"))
    {
        caps.sched_ext_active = true;
    }

    // 4. Executable host tools across FHS, NixOS, Linuxbrew, and safe $PATH directories,
    //    active audio daemon ($XDG_RUNTIME_DIR/pipewire-0 + /proc), and umu runtime/launcher.
    let tool_dirs = candidate_tool_dirs(paths, path_env);
    let runtime_dir = (paths.etc == Path::new("/etc"))
        .then(|| std::env::var_os("XDG_RUNTIME_DIR"))
        .flatten()
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| gsa_storage::physical_syntax(p));
    let (active_audio_daemon, pipewire_active) =
        super::host_health::collect_audio_daemon(c.host, paths, runtime_dir.as_deref());
    caps.pipewire_present = pipewire_active;
    caps.game_performance_installed = any_host_tool_executable(c, &tool_dirs, "game-performance");
    caps.gamemoderun_installed = any_host_tool_executable(c, &tool_dirs, "gamemoderun");
    caps.mangohud_installed = any_host_tool_executable(c, &tool_dirs, "mangohud");
    caps.gamescope_installed = any_host_tool_executable(c, &tool_dirs, "gamescope");
    let (umu_runtime_present, umu_launcher_installed) =
        super::host_health::collect_umu_presence(c.host, paths, &tool_dirs);
    caps.umu_runtime_present = umu_runtime_present;
    caps.umu_launcher_installed = umu_launcher_installed;
    caps.mangoapp_installed = Some(any_host_tool_executable(c, &tool_dirs, "mangoapp"));

    (caps, active_audio_daemon)
}

#[derive(Debug, PartialEq, Eq)]
enum VulkanIcdArch {
    Hardware32,
    Hardware64,
    BareSoname(String),
    Software,
    Unknown,
}

fn classify_vulkan_icd_manifest(file: &Path, value: &serde_json::Value) -> VulkanIcdArch {
    let fname = file
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let lib_path_raw = formats::string(value, &["ICD", "library_path"]).unwrap_or("");
    let lib_path = lib_path_raw.to_ascii_lowercase();
    let is_software = fname.contains("lvp_icd")
        || fname.contains("lavapipe")
        || fname.contains("swiftshader")
        || lib_path.contains("libvulkan_lvp")
        || lib_path.contains("lavapipe")
        || lib_path.contains("swiftshader");
    if is_software {
        return VulkanIcdArch::Software;
    }

    if let Some(arch) = formats::string(value, &["ICD", "library_arch"]) {
        match arch.trim() {
            "32" => return VulkanIcdArch::Hardware32,
            "64" => return VulkanIcdArch::Hardware64,
            _ => {}
        }
    }

    let is_32_hint = |s: &str| {
        s.contains("i686")
            || s.contains("i386")
            || s.contains("lib32")
            || s.contains("opengl-driver-32")
            || s.contains("_32.")
            || s.contains("-32.")
    };
    let is_64_hint = |s: &str| {
        s.contains("x86_64")
            || s.contains("amd64")
            || s.contains("lib64")
            || s.contains("x64")
            || s.contains("_64.")
            || s.contains("-64.")
    };
    if is_32_hint(&lib_path) || is_32_hint(&fname) {
        return VulkanIcdArch::Hardware32;
    }
    if is_64_hint(&lib_path) || is_64_hint(&fname) {
        return VulkanIcdArch::Hardware64;
    }
    // Unqualified SONAME (e.g. NVIDIA's standard `nvidia_icd.json` with
    // `"library_path": "libGLX_nvidia.so.0"`) is resolved per-architecture by the
    // dynamic linker for both 32-bit and 64-bit processes.
    if !lib_path_raw.is_empty() && !lib_path_raw.contains('/') && lib_path_raw.ends_with(".so")
        || (!lib_path_raw.is_empty()
            && !lib_path_raw.contains('/')
            && lib_path_raw.contains(".so."))
    {
        return VulkanIcdArch::BareSoname(lib_path_raw.to_owned());
    }
    VulkanIcdArch::Unknown
}

fn probe_bare_sonames_32bit<H: Host>(host: &H, sonames: &[String]) -> Option<bool> {
    let mut dirs_32: Vec<PathBuf> = [
        "/usr/lib32",
        "/usr/lib/i386-linux-gnu",
        "/run/opengl-driver-32/lib",
        "/usr/lib/i386-linux-gnu/GL/lib",
        "/usr/lib/i386-linux-gnu/GL/default/lib",
    ]
    .into_iter()
    .map(PathBuf::from)
    .collect();
    // On Fedora / RHEL / openSUSE, /usr/lib holds 32-bit libraries and /usr/lib64 holds 64-bit.
    // On Arch / Debian / Ubuntu, /usr/lib64 either symlinks to /usr/lib or does not exist.
    if let (Ok(lib64), Ok(lib)) = (
        host.resolve_root(Path::new("/usr/lib64")),
        host.resolve_root(Path::new("/usr/lib")),
    ) && lib64 != lib
    {
        dirs_32.push(lib);
    }

    let mut any_32_dir_present = false;
    for dir in &dirs_32 {
        let Ok(resolved_dir) = host.resolve_root(dir) else {
            continue;
        };
        any_32_dir_present = true;
        for soname in sonames {
            if host.resolve_root(&resolved_dir.join(soname)).is_ok() {
                return Some(true);
            }
        }
    }
    if any_32_dir_present {
        Some(false)
    } else {
        None
    }
}

#[cfg(test)]
mod host_caps_tests {
    use super::*;

    #[test]
    fn parses_allowlisted_distro_families() {
        assert_eq!(
            parse_os_release_distro("NAME=\"CachyOS Linux\"\nID=cachyos\n"),
            Some(DistroFamily::Cachyos)
        );
        assert_eq!(
            parse_os_release_distro("ID=fedora\nVARIANT_ID=bazzite\nNAME=\"Bazzite\"\n"),
            Some(DistroFamily::Bazzite)
        );
        assert_eq!(
            parse_os_release_distro("ID=nobara\nNAME=\"Nobara Linux\"\n"),
            Some(DistroFamily::Nobara)
        );
        assert_eq!(
            parse_os_release_distro("ID=steamos\n"),
            Some(DistroFamily::Steamos)
        );
        assert_eq!(
            parse_os_release_distro("ID=customdistro\n"),
            Some(DistroFamily::Other)
        );
    }

    #[test]
    fn probes_non_fhs_and_path_tool_directories_with_symlink_resolution() {
        use std::collections::BTreeMap;
        use std::path::PathBuf;

        struct MockHost {
            files: BTreeMap<PathBuf, bool>,
            aliases: BTreeMap<PathBuf, PathBuf>,
        }
        impl Host for MockHost {
            fn file_info(
                &self,
                path: &Path,
            ) -> Result<super::super::io::FileInfo, CollectionIssue> {
                let exec = *self.files.get(path).ok_or(CollectionIssue::Missing)?;
                Ok(super::super::io::FileInfo {
                    bytes: 128,
                    executable_bits: exec,
                })
            }
            fn read(
                &self,
                _path: &Path,
                _limit: u64,
            ) -> Result<super::super::io::Data, CollectionIssue> {
                Err(CollectionIssue::Missing)
            }
            fn list(&self, _path: &Path) -> Result<Vec<super::super::io::Entry>, CollectionIssue> {
                Err(CollectionIssue::Missing)
            }
            fn resolve_root(&self, path: &Path) -> Result<PathBuf, CollectionIssue> {
                if let Some(target) = self.aliases.get(path) {
                    return Ok(target.clone());
                }
                self.files
                    .contains_key(path)
                    .then(|| path.to_path_buf())
                    .ok_or(CollectionIssue::Missing)
            }
        }

        let mut files = BTreeMap::new();
        let mut aliases = BTreeMap::new();
        // NixOS symlink in /run/current-system/sw/bin/gamescope -> /nix/store/.../gamescope
        let nix_target = PathBuf::from("/nix/store/abc-gamescope/bin/gamescope");
        files.insert(nix_target.clone(), true);
        aliases.insert(
            PathBuf::from("/run/current-system/sw/bin/gamescope"),
            nix_target,
        );
        // Linuxbrew binary
        files.insert(
            PathBuf::from("/home/linuxbrew/.linuxbrew/bin/mangohud"),
            true,
        );
        // /usr/local/bin binary
        files.insert(PathBuf::from("/usr/local/bin/gamemoderun"), true);
        // Custom $PATH directory (e.g. Guix profile)
        files.insert(
            PathBuf::from("/fixture/guix-profile/bin/game-performance"),
            true,
        );
        // Non-executable file must not count as installed
        files.insert(PathBuf::from("/usr/bin/pipewire"), false);

        let host = MockHost { files, aliases };
        let paths = Paths {
            home: "/fixture/home".into(),
            config: "/fixture/config".into(),
            data: "/fixture/data".into(),
            sys: "/fixture/sys".into(),
            proc: "/fixture/proc".into(),
            share: "/fixture/share".into(),
            etc: "/fixture/etc".into(),
        };
        let mut collector = Collector::new(&host);
        let (caps, _) = collect_host_capabilities_with(
            &mut collector,
            &paths,
            Some(OsStr::new("relative/ignored:/fixture/guix-profile/bin")),
        );
        assert!(caps.gamescope_installed);
        assert!(caps.mangohud_installed);
        assert!(caps.gamemoderun_installed);
        assert!(caps.game_performance_installed);
        assert!(!caps.pipewire_present);
    }

    #[test]
    fn vulkan_extended_only_falls_back_on_not_collected() {
        use super::super::vulkan_probe::{ExtendedVulkanDevice, VulkanDevice, VulkanDriverId};
        use std::cell::Cell;

        struct VkMockHost {
            extended: Result<Vec<ExtendedVulkanDevice>, CollectionIssue>,
            legacy: Result<Vec<VulkanDevice>, CollectionIssue>,
            legacy_calls: Cell<usize>,
        }
        impl Host for VkMockHost {
            fn read(
                &self,
                _path: &Path,
                _limit: u64,
            ) -> Result<super::super::io::Data, CollectionIssue> {
                Err(CollectionIssue::Missing)
            }
            fn list(&self, _path: &Path) -> Result<Vec<super::super::io::Entry>, CollectionIssue> {
                Err(CollectionIssue::Missing)
            }
            fn resolve_root(&self, _path: &Path) -> Result<PathBuf, CollectionIssue> {
                Err(CollectionIssue::Missing)
            }
            fn vulkan_devices(&self) -> Result<Vec<VulkanDevice>, CollectionIssue> {
                self.legacy_calls.set(self.legacy_calls.get() + 1);
                self.legacy.clone()
            }
            fn vulkan_devices_extended(
                &self,
            ) -> Result<Vec<ExtendedVulkanDevice>, CollectionIssue> {
                self.extended.clone()
            }
        }

        let paths = Paths {
            home: "/fixture/home".into(),
            config: "/fixture/config".into(),
            data: "/fixture/data".into(),
            sys: "/fixture/sys".into(),
            proc: "/fixture/proc".into(),
            share: "/fixture/share".into(),
            etc: "/fixture/etc".into(),
        };
        let legacy_dev = VulkanDevice {
            vendor: GpuVendor::Amd,
            pci_device: "744c".into(),
            api_version: "1.3.0".into(),
            driver_id: VulkanDriverId::MesaRadv,
            driver_version: Some("25.0.0".into()),
            extensions: Vec::new(),
        };

        // (a) Err(NotCollected) falls back to vulkan_devices()
        let host_fallback = VkMockHost {
            extended: Err(CollectionIssue::NotCollected),
            legacy: Ok(vec![legacy_dev.clone()]),
            legacy_calls: Cell::new(0),
        };
        let mut c = Collector::new(&host_fallback);
        let sys = collect(&mut c, &paths, None);
        assert_eq!(host_fallback.legacy_calls.get(), 1);
        assert_eq!(sys.vulkan_devices, vec![legacy_dev.clone()]);

        // (b) Err(Cancelled) and Err(Limit) do NOT fall back and record the error gap
        for err in [CollectionIssue::Cancelled, CollectionIssue::Limit] {
            let host_err = VkMockHost {
                extended: Err(err),
                legacy: Ok(vec![legacy_dev.clone()]),
                legacy_calls: Cell::new(0),
            };
            let mut c = Collector::new(&host_err);
            let sys = collect(&mut c, &paths, None);
            assert_eq!(host_err.legacy_calls.get(), 0);
            assert!(sys.vulkan_devices.is_empty());
            assert!(
                c.gaps
                    .iter()
                    .any(|g| g.source == "vulkan.devices" && g.issue == err),
                "expected vulkan.devices gap with {err:?}"
            );
        }

        // (c) Ok(vec![]) returns empty without calling vulkan_devices()
        let host_empty = VkMockHost {
            extended: Ok(Vec::new()),
            legacy: Ok(vec![legacy_dev]),
            legacy_calls: Cell::new(0),
        };
        let mut c = Collector::new(&host_empty);
        let sys = collect(&mut c, &paths, None);
        assert_eq!(host_empty.legacy_calls.get(), 0);
        assert!(sys.vulkan_devices.is_empty());
        assert!(
            !c.gaps.iter().any(|g| g.source == "vulkan.devices"),
            "empty Ok(vec![]) must not record an error gap"
        );
    }

    #[test]
    fn classifies_vulkan_icd_manifests_across_32bit_64bit_nvidia_and_software() {
        assert_eq!(
            classify_vulkan_icd_manifest(
                Path::new("/usr/share/vulkan/icd.d/radeon_icd.i686.json"),
                &serde_json::json!({
                    "ICD": { "library_path": "/usr/lib32/libvulkan_radeon.so", "library_arch": "32" }
                })
            ),
            VulkanIcdArch::Hardware32
        );
        assert_eq!(
            classify_vulkan_icd_manifest(
                Path::new("/usr/share/vulkan/icd.d/radeon_icd.x86_64.json"),
                &serde_json::json!({
                    "ICD": { "library_path": "/usr/lib/libvulkan_radeon.so", "library_arch": "64" }
                })
            ),
            VulkanIcdArch::Hardware64
        );
        assert_eq!(
            classify_vulkan_icd_manifest(
                Path::new("/usr/share/vulkan/icd.d/intel_icd.i686.json"),
                &serde_json::json!({
                    "ICD": { "library_path": "/usr/lib/i386-linux-gnu/libvulkan_intel.so" }
                })
            ),
            VulkanIcdArch::Hardware32
        );
        assert_eq!(
            classify_vulkan_icd_manifest(
                Path::new("/usr/share/vulkan/icd.d/nvidia_icd.json"),
                &serde_json::json!({
                    "ICD": { "library_path": "libGLX_nvidia.so.0" }
                })
            ),
            VulkanIcdArch::BareSoname("libGLX_nvidia.so.0".into())
        );
        assert_eq!(
            classify_vulkan_icd_manifest(
                Path::new("/usr/share/vulkan/icd.d/lvp_icd.x86_64.json"),
                &serde_json::json!({
                    "ICD": { "library_path": "/usr/lib/libvulkan_lvp.so", "library_arch": "64" }
                })
            ),
            VulkanIcdArch::Software
        );
    }

    #[test]
    fn probes_nvidia_bare_soname_32bit_library_presence_accurately() {
        use std::collections::BTreeSet;
        struct PathMockHost {
            existing: BTreeSet<PathBuf>,
        }
        impl Host for PathMockHost {
            fn read(&self, _: &Path, _: u64) -> Result<super::super::io::Data, CollectionIssue> {
                Err(CollectionIssue::Missing)
            }
            fn list(&self, _: &Path) -> Result<Vec<super::super::io::Entry>, CollectionIssue> {
                Err(CollectionIssue::Missing)
            }
            fn resolve_root(&self, path: &Path) -> Result<PathBuf, CollectionIssue> {
                if self.existing.contains(path) {
                    Ok(path.to_path_buf())
                } else {
                    Err(CollectionIssue::Missing)
                }
            }
        }

        let sonames = vec!["libGLX_nvidia.so.0".to_owned()];

        // 1. Arch/CachyOS with lib32-nvidia-utils present -> Some(true)
        let host_with_32 = PathMockHost {
            existing: [
                PathBuf::from("/usr/lib32"),
                PathBuf::from("/usr/lib32/libGLX_nvidia.so.0"),
            ]
            .into_iter()
            .collect(),
        };
        assert_eq!(
            probe_bare_sonames_32bit(&host_with_32, &sonames),
            Some(true)
        );

        // 2. Arch/CachyOS with /usr/lib32 present but lib32-nvidia-utils missing -> Some(false)
        let host_missing_32 = PathMockHost {
            existing: [PathBuf::from("/usr/lib32")].into_iter().collect(),
        };
        assert_eq!(
            probe_bare_sonames_32bit(&host_missing_32, &sonames),
            Some(false)
        );

        // 3. Unknown distro layout (no standard 32-bit lib dir) -> None (never false-positive)
        let host_unknown = PathMockHost {
            existing: BTreeSet::new(),
        };
        assert_eq!(probe_bare_sonames_32bit(&host_unknown, &sonames), None);
    }

    #[test]
    fn host_telemetry_and_capabilities_is_empty_covers_every_new_field() {
        let mut t = HostTelemetry::default();
        assert!(t.is_empty());

        t.gpu_pci_health
            .push(super::super::host_health::GpuPciHealth {
                vendor: GpuVendor::Amd,
                pci_device: "744c".into(),
                vram_bar_bytes: Some(256 * 1024 * 1024),
                rebar_enabled: Some(false),
                current_link_width: Some(16),
                max_link_width: Some(16),
            });
        assert!(!t.is_empty());
        t.gpu_pci_health.clear();

        t.nvidia_module_health = Some(super::super::host_health::NvidiaModuleHealth {
            modeset: Some(false),
            ..Default::default()
        });
        assert!(!t.is_empty());
        t.nvidia_module_health = None;

        t.disk_free = Some(super::super::host_health::DiskFreeSpace {
            cache_free_bytes: Some(1024),
            ..Default::default()
        });
        assert!(!t.is_empty());
        t.disk_free = None;

        t.memory = Some(super::super::host_health::MemoryTelemetry {
            mem_total_kib: Some(16_000_000),
            ..Default::default()
        });
        assert!(!t.is_empty());
        t.memory = None;

        t.active_audio_daemon = Some(super::super::host_health::ActiveAudioDaemon::PipeWire);
        assert!(!t.is_empty());
        t.active_audio_daemon = None;

        t.amd_dpm_performance_level = Some(super::super::host_health::AmdDpmPerformanceLevel::Low);
        assert!(!t.is_empty());
        t.amd_dpm_performance_level = None;

        t.amd_x3d_mode = Some(super::super::host_health::AmdX3dMode::Frequency);
        assert!(!t.is_empty());
        t.amd_x3d_mode = None;

        t.displays = Some(super::super::host_health::DisplayTelemetry {
            connected_count: 0,
            ..Default::default()
        });
        assert!(!t.is_empty());
        t.displays = None;

        t.flatpak_overrides = Some(super::super::flatpak_overrides::FlatpakOverrides {
            has_device_all: Some(false),
            ..Default::default()
        });
        assert!(!t.is_empty());
        t.flatpak_overrides = None;

        t.prefix_integrity = Some(super::super::prefix_integrity::PrefixIntegrity {
            arch: Some(super::super::prefix_integrity::PrefixArch::Win32),
            ..Default::default()
        });
        assert!(!t.is_empty());
        t.prefix_integrity = None;
        assert!(t.is_empty());

        let mut caps = HostCapabilities::default();
        assert!(caps.is_empty());
        caps.umu_runtime_present = true;
        assert!(!caps.is_empty());
        caps.umu_runtime_present = false;
        caps.umu_launcher_installed = true;
        assert!(!caps.is_empty());
    }
}
