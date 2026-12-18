//! Bounded, read-only offline host health collectors (GPU PCI/ReBAR, NVIDIA module,
//! disk free space, memory/swap/ZRAM, active audio daemon, AMD DPM/X3D mode, DRM displays).
//! Never exports raw private paths, usernames, or arbitrary system strings.
use super::{
    discovery::Paths,
    io::{Host, Kind},
};
use gsa_core::model::GpuVendor;
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const REBAR_MIN_BYTES: u64 = 256 * 1024 * 1024;
const SYSFS_READ_LIMIT: u64 = 65_536;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct GpuPciHealth {
    pub vendor: GpuVendor,
    pub pci_device: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vram_bar_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rebar_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_link_width: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_link_width: Option<u16>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum NvidiaKernelModuleKind {
    Open,
    Proprietary,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NvidiaModuleHealth {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modeset: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fbdev: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preserve_video_memory_allocations: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module_kind: Option<NvidiaKernelModuleKind>,
}

impl NvidiaModuleHealth {
    pub fn is_empty(&self) -> bool {
        self.modeset.is_none()
            && self.fbdev.is_none()
            && self.preserve_video_memory_allocations.is_none()
            && self.module_kind.is_none()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DiskFreeSpace {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_free_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix_free_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_free_bytes: Option<u64>,
}

impl DiskFreeSpace {
    pub fn is_empty(&self) -> bool {
        self.game_free_bytes.is_none()
            && self.prefix_free_bytes.is_none()
            && self.cache_free_bytes.is_none()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct MemoryTelemetry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mem_total_kib: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swap_total_kib: Option<u64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_zram_swap: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_disk_swap: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swappiness: Option<u32>,
}

impl MemoryTelemetry {
    pub fn is_empty(&self) -> bool {
        self.mem_total_kib.is_none()
            && self.swap_total_kib.is_none()
            && !self.has_zram_swap
            && !self.has_disk_swap
            && self.swappiness.is_none()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ActiveAudioDaemon {
    PipeWire,
    PulseAudio,
    Both,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AmdDpmPerformanceLevel {
    Auto,
    Low,
    High,
    Manual,
    ProfileStandard,
    ProfileMinSclk,
    ProfileMinMclk,
    ProfilePeak,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AmdX3dMode {
    Frequency,
    Cache,
    Other,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DisplayTelemetry {
    pub connected_count: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vrr_capable: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preferred_width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preferred_height: Option<u32>,
}

fn read_small_text<H: Host + ?Sized>(host: &H, path: &Path) -> Option<String> {
    let data = host.read(path, SYSFS_READ_LIMIT).ok()?;
    std::str::from_utf8(&data.bytes)
        .ok()
        .map(|s| s.trim().to_owned())
}

fn parse_hex_u64(raw: &str) -> Option<u64> {
    let hex = raw.trim().strip_prefix("0x")?;
    u64::from_str_radix(hex, 16).ok()
}

pub(crate) fn parse_pci_vram_bar_bytes(resource_text: &str) -> Option<u64> {
    const IORESOURCE_MEM: u64 = 0x0200;
    const IORESOURCE_PREFETCH: u64 = 0x2000;
    let mut best_prefetch_mem: Option<u64> = None;
    let mut bar1_fallback: Option<u64> = None;

    for (idx, line) in resource_text.lines().take(6).enumerate() {
        let mut parts = line.split_whitespace();
        let (Some(s_raw), Some(e_raw), Some(f_raw)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let (Some(start), Some(end), Some(flags)) = (
            parse_hex_u64(s_raw),
            parse_hex_u64(e_raw),
            parse_hex_u64(f_raw),
        ) else {
            continue;
        };
        if start == 0 || end < start {
            continue;
        }
        let size = end.saturating_sub(start).saturating_add(1);
        if idx == 1 {
            bar1_fallback = Some(size);
        }
        let mem_prefetch = IORESOURCE_MEM | IORESOURCE_PREFETCH;
        if flags & mem_prefetch == mem_prefetch {
            best_prefetch_mem = Some(best_prefetch_mem.map_or(size, |prev| prev.max(size)));
        }
    }
    best_prefetch_mem.or(bar1_fallback)
}

fn resolve_or_self<H: Host + ?Sized>(host: &H, path: &Path) -> PathBuf {
    host.resolve_root(path)
        .unwrap_or_else(|_| path.to_path_buf())
}

pub(crate) fn collect_gpu_pci_health<H: Host + ?Sized>(
    host: &H,
    sys_gpu_root: &Path,
    vendor: GpuVendor,
    device_id: u16,
) -> Option<GpuPciHealth> {
    let gpu_root = resolve_or_self(host, sys_gpu_root);
    let vram_bar_bytes = read_small_text(host, &gpu_root.join("resource"))
        .and_then(|t| parse_pci_vram_bar_bytes(&t));
    let rebar_enabled = vram_bar_bytes.map(|bytes| bytes > REBAR_MIN_BYTES);
    let current_link_width = read_small_text(host, &gpu_root.join("current_link_width"))
        .and_then(|t| t.parse::<u16>().ok());
    let max_link_width =
        read_small_text(host, &gpu_root.join("max_link_width")).and_then(|t| t.parse::<u16>().ok());

    if vram_bar_bytes.is_none() && current_link_width.is_none() && max_link_width.is_none() {
        return None;
    }
    Some(GpuPciHealth {
        vendor,
        pci_device: format!("{device_id:04x}"),
        vram_bar_bytes,
        rebar_enabled,
        current_link_width,
        max_link_width,
    })
}

fn parse_sysfs_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "y" | "1" | "true" => Some(true),
        "n" | "0" | "false" => Some(false),
        _ => None,
    }
}

pub(crate) fn collect_nvidia_module_health<H: Host + ?Sized>(
    host: &H,
    paths: &Paths,
) -> Option<NvidiaModuleHealth> {
    let params_dir = resolve_or_self(host, &paths.sys.join("module/nvidia_drm/parameters"));
    let modeset =
        read_small_text(host, &params_dir.join("modeset")).and_then(|s| parse_sysfs_bool(&s));
    let fbdev = read_small_text(host, &params_dir.join("fbdev")).and_then(|s| parse_sysfs_bool(&s));

    let preserve_video_memory_allocations =
        read_small_text(host, &paths.proc.join("driver/nvidia/params")).and_then(|text| {
            text.lines().take(256).find_map(|line| {
                let (k, v) = line.split_once(':')?;
                (k.trim() == "PreserveVideoMemoryAllocations")
                    .then(|| v.trim().parse::<u32>().ok())
                    .flatten()
            })
        });

    let module_kind =
        read_small_text(host, &paths.proc.join("driver/nvidia/version")).and_then(|text| {
            let lower = text.to_ascii_lowercase();
            if lower.contains("open kernel module") {
                Some(NvidiaKernelModuleKind::Open)
            } else if lower.contains("nvidia unix") {
                Some(NvidiaKernelModuleKind::Proprietary)
            } else {
                None
            }
        });

    let health = NvidiaModuleHealth {
        modeset,
        fbdev,
        preserve_video_memory_allocations,
        module_kind,
    };
    (!health.is_empty()).then_some(health)
}

pub(crate) fn probe_free_bytes<H: Host + ?Sized>(host: &H, path: &Path) -> Option<u64> {
    let mut current = Some(path);
    for _ in 0..6 {
        let candidate = current?;
        match host.statvfs(candidate) {
            Ok(bytes) => return Some(bytes),
            Err(super::model::CollectionIssue::Missing) => {
                current = candidate.parent();
            }
            Err(_) => return None,
        }
    }
    None
}

pub(crate) fn resolve_cache_dir(paths: &Paths) -> PathBuf {
    if paths.etc == Path::new("/etc")
        && let Some(raw) = std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty())
    {
        let p = PathBuf::from(raw);
        if gsa_storage::physical_syntax(&p) {
            return p;
        }
    }
    paths.home.join(".cache")
}

fn parse_kib_field(line: &str, key: &str) -> Option<u64> {
    let rest = line.strip_prefix(key)?.trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    rest.split_whitespace().next()?.parse::<u64>().ok()
}

pub(crate) fn collect_memory_telemetry<H: Host + ?Sized>(
    host: &H,
    paths: &Paths,
) -> Option<MemoryTelemetry> {
    let mut mem_total_kib = None;
    let mut swap_total_kib = None;
    if let Some(meminfo) = read_small_text(host, &paths.proc.join("meminfo")) {
        for line in meminfo.lines().take(128) {
            if mem_total_kib.is_none()
                && let Some(v) = parse_kib_field(line, "MemTotal")
            {
                mem_total_kib = Some(v);
            } else if swap_total_kib.is_none()
                && let Some(v) = parse_kib_field(line, "SwapTotal")
            {
                swap_total_kib = Some(v);
            }
            if mem_total_kib.is_some() && swap_total_kib.is_some() {
                break;
            }
        }
    }

    let mut has_zram_swap = false;
    let mut has_disk_swap = false;
    let mut saw_swaps = false;
    if let Some(swaps) = read_small_text(host, &paths.proc.join("swaps")) {
        saw_swaps = true;
        for (idx, line) in swaps.lines().take(64).enumerate() {
            let trimmed = line.trim();
            if idx == 0 && trimmed.starts_with("Filename") {
                continue;
            }
            let Some(dev) = trimmed.split_whitespace().next() else {
                continue;
            };
            if dev.starts_with("/dev/zram") {
                has_zram_swap = true;
            } else if !dev.is_empty() {
                has_disk_swap = true;
            }
        }
    }
    let block_dir = resolve_or_self(host, &paths.sys.join("block"));
    if !saw_swaps
        && swap_total_kib.is_some_and(|v| v > 0)
        && let Ok(entries) = host.list(&block_dir)
    {
        for entry in entries.into_iter().take(64) {
            if entry.name.to_str().is_some_and(|n| n.starts_with("zram")) {
                let zram_dir = resolve_or_self(host, &block_dir.join(&entry.name));
                if read_small_text(host, &zram_dir.join("disksize"))
                    .and_then(|s| s.parse::<u64>().ok())
                    .is_some_and(|bytes| bytes > 0)
                {
                    has_zram_swap = true;
                    break;
                }
            }
        }
    }

    let swappiness = read_small_text(host, &paths.proc.join("sys/vm/swappiness"))
        .and_then(|s| s.parse::<u32>().ok());

    let tel = MemoryTelemetry {
        mem_total_kib,
        swap_total_kib,
        has_zram_swap,
        has_disk_swap,
        swappiness,
    };
    (!tel.is_empty()).then_some(tel)
}

pub(crate) fn collect_audio_daemon<H: Host + ?Sized>(
    host: &H,
    paths: &Paths,
    runtime_dir: Option<&Path>,
) -> (Option<ActiveAudioDaemon>, bool) {
    let socket_present = runtime_dir.is_some_and(|dir| {
        let sock = dir.join("pipewire-0");
        host.resolve_root(&sock).is_ok()
            || host
                .list(dir)
                .is_ok_and(|entries| entries.iter().any(|e| e.name == "pipewire-0"))
    });

    let mut pipewire_proc = false;
    let mut pulseaudio_proc = false;
    let mut proc_readable = false;
    if let Ok(entries) = host.list(&paths.proc) {
        proc_readable = true;
        for entry in entries
            .into_iter()
            .filter(|e| {
                e.kind == Kind::Directory
                    && !e.name.is_empty()
                    && e.name.as_encoded_bytes().iter().all(u8::is_ascii_digit)
            })
            .take(8192)
        {
            let Ok(data) = host.read(&paths.proc.join(&entry.name).join("comm"), 64) else {
                continue;
            };
            let Ok(name) = std::str::from_utf8(&data.bytes) else {
                continue;
            };
            match name.trim() {
                "pipewire" | "pipewire-pulse" => pipewire_proc = true,
                "pulseaudio" => pulseaudio_proc = true,
                _ => {}
            }
            if pipewire_proc && pulseaudio_proc {
                break;
            }
        }
    }

    let pipewire_active = socket_present || pipewire_proc;
    if !proc_readable && !socket_present {
        return (None, false);
    }
    let daemon = match (pipewire_active, pulseaudio_proc) {
        (true, true) => ActiveAudioDaemon::Both,
        (true, false) => ActiveAudioDaemon::PipeWire,
        (false, true) => ActiveAudioDaemon::PulseAudio,
        (false, false) => ActiveAudioDaemon::None,
    };
    (Some(daemon), pipewire_active)
}

pub(crate) fn collect_amd_dpm_level<H: Host + ?Sized>(
    host: &H,
    paths: &Paths,
) -> Option<AmdDpmPerformanceLevel> {
    let drm_dir = resolve_or_self(host, &paths.sys.join("class/drm"));
    let entries = host.list(&drm_dir).ok()?;
    for entry in entries.into_iter().take(64) {
        let Some(name) = entry.name.to_str() else {
            continue;
        };
        if !name.starts_with("card") || name.contains('-') {
            continue;
        }
        let card_dir = resolve_or_self(host, &drm_dir.join(name));
        let dev_dir = resolve_or_self(host, &card_dir.join("device"));
        let dpm_path = dev_dir.join("power_dpm_force_performance_level");
        if let Some(level) = read_small_text(host, &dpm_path) {
            return Some(match level.to_ascii_lowercase().as_str() {
                "auto" => AmdDpmPerformanceLevel::Auto,
                "low" => AmdDpmPerformanceLevel::Low,
                "high" => AmdDpmPerformanceLevel::High,
                "manual" => AmdDpmPerformanceLevel::Manual,
                "profile_standard" => AmdDpmPerformanceLevel::ProfileStandard,
                "profile_min_sclk" => AmdDpmPerformanceLevel::ProfileMinSclk,
                "profile_min_mclk" => AmdDpmPerformanceLevel::ProfileMinMclk,
                "profile_peak" => AmdDpmPerformanceLevel::ProfilePeak,
                _ => AmdDpmPerformanceLevel::Other,
            });
        }
    }
    None
}

pub(crate) fn collect_amd_x3d_mode<H: Host + ?Sized>(
    host: &H,
    paths: &Paths,
) -> Option<AmdX3dMode> {
    let driver_dir = resolve_or_self(host, &paths.sys.join("bus/platform/drivers/amd_x3d_vcache"));
    let entries = host.list(&driver_dir).ok()?;
    for entry in entries.into_iter().take(16) {
        let Some(name) = entry.name.to_str() else {
            continue;
        };
        if matches!(name, "bind" | "unbind" | "uevent" | "module")
            || !matches!(entry.kind, Kind::Directory | Kind::Symlink)
        {
            continue;
        }
        let dev_dir = resolve_or_self(host, &driver_dir.join(name));
        let mode_path = dev_dir.join("amd_x3d_mode");
        if let Some(mode) = read_small_text(host, &mode_path) {
            return Some(match mode.to_ascii_lowercase().as_str() {
                "frequency" => AmdX3dMode::Frequency,
                "cache" => AmdX3dMode::Cache,
                _ => AmdX3dMode::Other,
            });
        }
    }
    None
}

fn parse_mode_dimensions(modes_text: &str) -> Option<(u32, u32)> {
    let first = modes_text.lines().find(|l| !l.trim().is_empty())?.trim();
    let (w_raw, h_raw) = first.split_once('x')?;
    let w = w_raw
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|&n| n > 0 && n <= 65536)?;
    let h_digits: String = h_raw.chars().take_while(|c| c.is_ascii_digit()).collect();
    let h = h_digits
        .parse::<u32>()
        .ok()
        .filter(|&n| n > 0 && n <= 65536)?;
    Some((w, h))
}

pub(crate) fn collect_display_telemetry<H: Host + ?Sized>(
    host: &H,
    paths: &Paths,
) -> Option<DisplayTelemetry> {
    let drm_dir = resolve_or_self(host, &paths.sys.join("class/drm"));
    let entries = host.list(&drm_dir).ok()?;
    let mut saw_connector = false;
    let mut connected_count = 0u16;
    let mut any_vrr_true = false;
    let mut any_vrr_false = false;
    let mut best_res: Option<(u32, u32)> = None;

    for entry in entries.into_iter().take(64) {
        let Some(name) = entry.name.to_str() else {
            continue;
        };
        if !name.starts_with("card") || !name.contains('-') {
            continue;
        }
        saw_connector = true;
        let conn_dir = resolve_or_self(host, &drm_dir.join(name));
        let Some(status) = read_small_text(host, &conn_dir.join("status")) else {
            continue;
        };
        if !status.eq_ignore_ascii_case("connected") {
            continue;
        }
        connected_count = connected_count.saturating_add(1);
        if let Some(modes) = read_small_text(host, &conn_dir.join("modes"))
            && let Some((w, h)) = parse_mode_dimensions(&modes)
            && best_res
                .is_none_or(|(bw, bh)| u64::from(w) * u64::from(h) > u64::from(bw) * u64::from(bh))
        {
            best_res = Some((w, h));
        }
        if let Some(vrr) = read_small_text(host, &conn_dir.join("vrr_capable")) {
            match vrr.trim() {
                "1" => any_vrr_true = true,
                "0" => any_vrr_false = true,
                _ => {}
            }
        }
    }

    if !saw_connector {
        return None;
    }
    let vrr_capable = if any_vrr_true {
        Some(true)
    } else if any_vrr_false {
        Some(false)
    } else {
        None
    };
    Some(DisplayTelemetry {
        connected_count,
        vrr_capable,
        preferred_width: best_res.map(|(w, _)| w),
        preferred_height: best_res.map(|(_, h)| h),
    })
}

pub(crate) fn collect_umu_presence<H: Host + ?Sized>(
    host: &H,
    paths: &Paths,
    tool_dirs: &[PathBuf],
) -> (bool, bool) {
    let steamrt3 = paths.data.join("umu/steamrt3");
    let runtime_present = host.resolve_root(&steamrt3).is_ok()
        || host.list(&steamrt3).is_ok()
        || host.file_info(&steamrt3.join("run")).is_ok();

    let is_exec = |p: &Path| {
        host.resolve_root(p)
            .and_then(|resolved| host.file_info(&resolved))
            .is_ok_and(|info| info.executable_bits)
    };
    let launcher_installed = tool_dirs.iter().any(|dir| is_exec(&dir.join("umu-run")))
        || is_exec(&paths.home.join(".local/bin/umu-run"))
        || [
            paths.share.join("umu"),
            PathBuf::from("/usr/share/umu"),
            PathBuf::from("/usr/local/share/umu"),
            PathBuf::from("/opt/umu"),
        ]
        .iter()
        .any(|dir| is_exec(&dir.join("umu-run")) || is_exec(&dir.join("umu_run.py")));

    (runtime_present, launcher_installed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::test_fixtures::{Memory, paths};

    #[test]
    fn collects_rebar_pcie_link_nvidia_health_memory_audio_dpm_x3d_display_and_umu() {
        let mut host = Memory::default();
        let p = paths();

        // GPU PCI resource (256 MiB BAR1 -> ReBAR disabled, downgraded PCIe link 8/16)
        let gpu_dir = p.sys.join("devices/pci0000:00/0000:01:00.0");
        host.put(
            gpu_dir.join("resource"),
            "0x00000000d8000000 0x00000000dbffffff 0x0000000000040200\n\
             0x000000f800000000 0x000000f80fffffff 0x000000000014220c\n\
             0x0000000000000000 0x0000000000000000 0x0000000000000000\n",
        );
        host.put(gpu_dir.join("current_link_width"), "8\n");
        host.put(gpu_dir.join("max_link_width"), "16\n");
        let pci_health =
            collect_gpu_pci_health(&host, &gpu_dir, GpuVendor::Nvidia, 0x2684).unwrap();
        assert_eq!(pci_health.vram_bar_bytes, Some(256 * 1024 * 1024));
        assert_eq!(pci_health.rebar_enabled, Some(false));
        assert_eq!(pci_health.current_link_width, Some(8));
        assert_eq!(pci_health.max_link_width, Some(16));

        // NVIDIA kernel module health
        host.put(p.sys.join("module/nvidia_drm/parameters/modeset"), "N\n");
        host.put(p.sys.join("module/nvidia_drm/parameters/fbdev"), "Y\n");
        host.put(
            p.proc.join("driver/nvidia/params"),
            "ResmanDebugLevel: 4294967295\nPreserveVideoMemoryAllocations: 0\n",
        );
        host.put(
            p.proc.join("driver/nvidia/version"),
            "NVRM version: NVIDIA UNIX Open Kernel Module for x86_64  580.82.09\n",
        );
        let nv = collect_nvidia_module_health(&host, &p).unwrap();
        assert_eq!(nv.modeset, Some(false));
        assert_eq!(nv.fbdev, Some(true));
        assert_eq!(nv.preserve_video_memory_allocations, Some(0));
        assert_eq!(nv.module_kind, Some(NvidiaKernelModuleKind::Open));

        // Memory / Swap / ZRAM
        host.put(
            p.proc.join("meminfo"),
            "MemTotal:       16384000 kB\nSwapTotal:       8388608 kB\n",
        );
        host.put(
            p.proc.join("swaps"),
            "Filename\t\t\t\tType\t\tSize\t\tUsed\t\tPriority\n/dev/zram0\t\t\t\tpartition\t8388604\t0\t100\n",
        );
        host.put(p.proc.join("sys/vm/swappiness"), "150\n");
        let mem = collect_memory_telemetry(&host, &p).unwrap();
        assert_eq!(mem.mem_total_kib, Some(16_384_000));
        assert_eq!(mem.swap_total_kib, Some(8_388_608));
        assert!(mem.has_zram_swap);
        assert!(!mem.has_disk_swap);
        assert_eq!(mem.swappiness, Some(150));

        // Active audio daemon via pipewire-0 socket & /proc
        let rt_dir = PathBuf::from("/fixture/runtime");
        host.put(rt_dir.join("pipewire-0"), "");
        host.put(p.proc.join("101/comm"), "pipewire\n");
        let (audio, pw) = collect_audio_daemon(&host, &p, Some(&rt_dir));
        assert_eq!(audio, Some(ActiveAudioDaemon::PipeWire));
        assert!(pw);

        // AMD DPM & X3D mode
        host.put(
            p.sys
                .join("class/drm/card0/device/power_dpm_force_performance_level"),
            "low\n",
        );
        assert_eq!(
            collect_amd_dpm_level(&host, &p),
            Some(AmdDpmPerformanceLevel::Low)
        );
        host.put(
            p.sys
                .join("bus/platform/drivers/amd_x3d_vcache/AMDI0101:00/amd_x3d_mode"),
            "frequency\n",
        );
        assert_eq!(collect_amd_x3d_mode(&host, &p), Some(AmdX3dMode::Frequency));

        // DRM displays (headless vs connected + VRR)
        host.put(p.sys.join("class/drm/card0-DP-1/status"), "connected\n");
        host.put(
            p.sys.join("class/drm/card0-DP-1/modes"),
            "2560x1440\n1920x1080\n",
        );
        host.put(p.sys.join("class/drm/card0-DP-1/vrr_capable"), "1\n");
        host.put(
            p.sys.join("class/drm/card0-HDMI-A-1/status"),
            "disconnected\n",
        );
        let disp = collect_display_telemetry(&host, &p).unwrap();
        assert_eq!(disp.connected_count, 1);
        assert_eq!(disp.vrr_capable, Some(true));
        assert_eq!(disp.preferred_width, Some(2560));
        assert_eq!(disp.preferred_height, Some(1440));

        // umu runtime & launcher
        host.put(p.data.join("umu/steamrt3/run"), "#!/bin/sh\n");
        host.put("/usr/bin/umu-run", "#!/bin/sh\n");
        host.executable_modes
            .insert("/usr/bin/umu-run".into(), true);
        let (umu_rt, umu_bin) = collect_umu_presence(&host, &p, &[PathBuf::from("/usr/bin")]);
        assert!(umu_rt);
        assert!(umu_bin);

        // Disk free space via Memory::statvfs
        host.fs_free_bytes
            .insert(PathBuf::from("/fixture/game"), 3 * 1024 * 1024 * 1024);
        assert_eq!(
            probe_free_bytes(&host, Path::new("/fixture/game/sub/dir")),
            Some(3 * 1024 * 1024 * 1024)
        );
    }

    #[test]
    fn readonly_host_resolves_sysfs_symlinks() {
        use super::super::io::ReadOnly;
        use std::os::unix::fs::symlink;

        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let sys = root.join("sys");
        let proc_dir = root.join("proc");
        std::fs::create_dir_all(&proc_dir).unwrap();

        // Real sysfs target layout under /sys/devices/...
        let pci_dev = sys.join("devices/pci0000:00/0000:03:00.0");
        let connector_target = pci_dev.join("drm/card0/card0-DP-1");
        let card_target = pci_dev.join("drm/card0");
        let x3d_target = sys.join("devices/platform/AMDI0101:00");
        let zram_target = sys.join("devices/virtual/block/zram0");
        for dir in [
            &pci_dev,
            &connector_target,
            &card_target,
            &x3d_target,
            &zram_target,
        ] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(pci_dev.join("power_dpm_force_performance_level"), "low\n").unwrap();
        std::fs::write(
            pci_dev.join("resource"),
            "0x00000000e0000000 0x00000000efffffff 0x0014220c\n",
        )
        .unwrap();
        std::fs::write(pci_dev.join("current_link_width"), "16\n").unwrap();
        std::fs::write(pci_dev.join("max_link_width"), "16\n").unwrap();
        std::fs::write(connector_target.join("status"), "connected\n").unwrap();
        std::fs::write(connector_target.join("modes"), "3840x2160\n").unwrap();
        std::fs::write(connector_target.join("vrr_capable"), "1\n").unwrap();
        std::fs::write(x3d_target.join("amd_x3d_mode"), "cache\n").unwrap();
        std::fs::write(zram_target.join("disksize"), "8589934592\n").unwrap();
        std::fs::write(
            proc_dir.join("meminfo"),
            "MemTotal:       32768000 kB\nSwapTotal:       8388608 kB\n",
        )
        .unwrap();

        // Symlinked sysfs views: /sys/class/drm/card0, card0-DP-1, card0/device,
        // /sys/bus/platform/drivers/amd_x3d_vcache/AMDI0101:00, /sys/block/zram0,
        // /sys/bus/pci/devices/0000:03:00.0
        std::fs::create_dir_all(sys.join("class/drm")).unwrap();
        symlink(&card_target, sys.join("class/drm/card0")).unwrap();
        symlink(&pci_dev, card_target.join("device")).unwrap();
        symlink(&connector_target, sys.join("class/drm/card0-DP-1")).unwrap();

        std::fs::create_dir_all(sys.join("bus/platform/drivers/amd_x3d_vcache")).unwrap();
        symlink(
            &x3d_target,
            sys.join("bus/platform/drivers/amd_x3d_vcache/AMDI0101:00"),
        )
        .unwrap();

        std::fs::create_dir_all(sys.join("block")).unwrap();
        symlink(&zram_target, sys.join("block/zram0")).unwrap();

        std::fs::create_dir_all(sys.join("bus/pci/devices")).unwrap();
        symlink(&pci_dev, sys.join("bus/pci/devices/0000:03:00.0")).unwrap();

        let paths = Paths {
            home: root.join("home"),
            config: root.join("config"),
            data: root.join("data"),
            sys: sys.clone(),
            proc: proc_dir,
            share: root.join("share"),
            etc: root.join("etc"),
        };
        let host = ReadOnly::new(None);

        let disp = collect_display_telemetry(&host, &paths).expect("display telemetry");
        assert_eq!(disp.connected_count, 1);
        assert_eq!(disp.vrr_capable, Some(true));
        assert_eq!(disp.preferred_width, Some(3840));
        assert_eq!(disp.preferred_height, Some(2160));

        assert_eq!(collect_amd_x3d_mode(&host, &paths), Some(AmdX3dMode::Cache));
        assert_eq!(
            collect_amd_dpm_level(&host, &paths),
            Some(AmdDpmPerformanceLevel::Low)
        );

        let mem = collect_memory_telemetry(&host, &paths).expect("memory telemetry");
        assert!(mem.has_zram_swap);
        assert_eq!(mem.swap_total_kib, Some(8_388_608));

        let gpu = collect_gpu_pci_health(
            &host,
            &sys.join("bus/pci/devices/0000:03:00.0"),
            GpuVendor::Amd,
            0x744c,
        )
        .expect("gpu pci health");
        assert_eq!(gpu.current_link_width, Some(16));
        assert_eq!(gpu.max_link_width, Some(16));
    }
}
