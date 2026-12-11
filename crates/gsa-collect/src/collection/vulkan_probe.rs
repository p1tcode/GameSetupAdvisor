//! Bounded, unprivileged user-space Vulkan capability probe via `vulkaninfo --text`.
//! Never requests elevation, writes files, or uses unsafe code.
use super::model::CollectionIssue;
use crate::guard::{CollectionLevel, Guard, PermitError};
use gsa_core::model::GpuVendor;
use rustix::process::{Pid, Signal, kill_process_group};
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsStr,
    io::{BufRead, BufReader, Read},
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::{Component, Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const MAX_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
const MAX_DEVICES: usize = 16;
const WALL_LIMIT: Duration = Duration::from_secs(5);
const FALLBACK_BIN_DIRS: &[&str] = &[
    "/usr/bin",
    "/usr/local/bin",
    "/run/current-system/sw/bin",
    "/home/linuxbrew/.linuxbrew/bin",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum VulkanDriverId {
    NvidiaProprietary,
    MesaRadv,
    MesaAnv,
    MesaHasvk,
    MesaNvk,
    MesaLvp,
    AmdProprietary,
    Other,
}

impl VulkanDriverId {
    pub fn label(self) -> &'static str {
        match self {
            Self::NvidiaProprietary => "NVIDIA proprietary",
            Self::MesaRadv => "Mesa RADV",
            Self::MesaAnv => "Mesa ANV",
            Self::MesaHasvk => "Mesa Hasvk",
            Self::MesaNvk => "Mesa NVK",
            Self::MesaLvp => "Mesa Lavapipe (software)",
            Self::AmdProprietary => "AMD proprietary",
            Self::Other => "Other Vulkan driver",
        }
    }

    fn parse(raw: &str) -> Self {
        match raw.trim() {
            "DRIVER_ID_NVIDIA_PROPRIETARY" => Self::NvidiaProprietary,
            "DRIVER_ID_MESA_RADV" => Self::MesaRadv,
            "DRIVER_ID_INTEL_OPEN_SOURCE_MESA" => Self::MesaAnv,
            "DRIVER_ID_MESA_HASVK" => Self::MesaHasvk,
            "DRIVER_ID_MESA_NVK" => Self::MesaNvk,
            "DRIVER_ID_MESA_LLVMPIPE" => Self::MesaLvp,
            "DRIVER_ID_AMD_PROPRIETARY" | "DRIVER_ID_AMD_OPEN_SOURCE" => Self::AmdProprietary,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum VulkanExtension {
    ExtDescriptorHeap,
    ExtDescriptorBuffer,
    NvLowLatency2,
}

impl VulkanExtension {
    pub fn name(self) -> &'static str {
        match self {
            Self::ExtDescriptorHeap => "VK_EXT_descriptor_heap",
            Self::ExtDescriptorBuffer => "VK_EXT_descriptor_buffer",
            Self::NvLowLatency2 => "VK_NV_low_latency2",
        }
    }

    fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "VK_EXT_descriptor_heap" => Some(Self::ExtDescriptorHeap),
            "VK_EXT_descriptor_buffer" => Some(Self::ExtDescriptorBuffer),
            "VK_NV_low_latency2" => Some(Self::NvLowLatency2),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct VulkanDevice {
    pub vendor: GpuVendor,
    pub pci_device: String,
    pub api_version: String,
    pub driver_id: VulkanDriverId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driver_version: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extensions: Vec<VulkanExtension>,
}

impl VulkanDevice {
    pub fn is_hardware(&self) -> bool {
        self.driver_id != VulkanDriverId::MesaLvp
    }

    pub fn has_extension(&self, ext: VulkanExtension) -> bool {
        self.extensions.contains(&ext)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ExtendedVulkanExtension {
    ExtDescriptorHeap,
    ExtDescriptorBuffer,
    NvLowLatency2,
    ExtGraphicsPipelineLibrary,
    ExtHdrMetadata,
    KhrPresentWait,
    KhrRayTracingPipeline,
    KhrAccelerationStructure,
    NvOpticalFlow,
}

impl ExtendedVulkanExtension {
    pub fn name(self) -> &'static str {
        match self {
            Self::ExtDescriptorHeap => "VK_EXT_descriptor_heap",
            Self::ExtDescriptorBuffer => "VK_EXT_descriptor_buffer",
            Self::NvLowLatency2 => "VK_NV_low_latency2",
            Self::ExtGraphicsPipelineLibrary => "VK_EXT_graphics_pipeline_library",
            Self::ExtHdrMetadata => "VK_EXT_hdr_metadata",
            Self::KhrPresentWait => "VK_KHR_present_wait",
            Self::KhrRayTracingPipeline => "VK_KHR_ray_tracing_pipeline",
            Self::KhrAccelerationStructure => "VK_KHR_acceleration_structure",
            Self::NvOpticalFlow => "VK_NV_optical_flow",
        }
    }

    fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "VK_EXT_descriptor_heap" => Some(Self::ExtDescriptorHeap),
            "VK_EXT_descriptor_buffer" => Some(Self::ExtDescriptorBuffer),
            "VK_NV_low_latency2" => Some(Self::NvLowLatency2),
            "VK_EXT_graphics_pipeline_library" => Some(Self::ExtGraphicsPipelineLibrary),
            "VK_EXT_hdr_metadata" => Some(Self::ExtHdrMetadata),
            "VK_KHR_present_wait" => Some(Self::KhrPresentWait),
            "VK_KHR_ray_tracing_pipeline" => Some(Self::KhrRayTracingPipeline),
            "VK_KHR_acceleration_structure" => Some(Self::KhrAccelerationStructure),
            "VK_NV_optical_flow" => Some(Self::NvOpticalFlow),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ExtendedVulkanDevice {
    pub device: VulkanDevice,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driver_info_version: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extended_extensions: Vec<ExtendedVulkanExtension>,
}

#[derive(Default)]
struct DeviceBuilder {
    vendor: Option<GpuVendor>,
    pci_device: Option<String>,
    api_version: Option<String>,
    driver_id: Option<VulkanDriverId>,
    driver_version: Option<String>,
    driver_info_version: Option<String>,
    extensions: Vec<VulkanExtension>,
    extended_extensions: Vec<ExtendedVulkanExtension>,
}

impl DeviceBuilder {
    fn finish(mut self) -> Option<ExtendedVulkanDevice> {
        self.extensions.sort();
        self.extensions.dedup();
        self.extended_extensions.sort();
        self.extended_extensions.dedup();
        let driver_version = self
            .driver_version
            .or_else(|| self.driver_info_version.clone());
        let device = VulkanDevice {
            vendor: self.vendor?,
            pci_device: self.pci_device?,
            api_version: self.api_version?,
            driver_id: self.driver_id.unwrap_or(VulkanDriverId::Other),
            driver_version,
            extensions: self.extensions,
        };
        Some(ExtendedVulkanDevice {
            device,
            driver_info_version: self.driver_info_version,
            extended_extensions: self.extended_extensions,
        })
    }
}

fn dotted_version(text: &str) -> Option<String> {
    let token = text.split_whitespace().next()?;
    (!token.is_empty()
        && token.len() <= 40
        && token.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && token.contains('.'))
    .then(|| token.to_owned())
}

#[doc(hidden)]
pub fn hex_driver_version(text: &str) -> Option<String> {
    for token in text.split_whitespace() {
        let stripped = token.trim_matches(|c| matches!(c, '(' | ')' | ','));
        if let Some(hex) = stripped
            .strip_prefix("0x")
            .or_else(|| stripped.strip_prefix("0X"))
            && let Ok(raw) = u32::from_str_radix(hex, 16)
        {
            let major = raw >> 22;
            let minor = (raw >> 12) & 0x3ff;
            let patch = raw & 0xfff;
            return Some(format!("{major}.{minor}.{patch}"));
        }
    }
    None
}

#[doc(hidden)]
pub fn extract_driver_info_version(text: &str) -> Option<String> {
    for token in text.split_whitespace() {
        let clean = token.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.');
        // Extract leading dotted version like "25.0.1" from "25.0.1-cachyos1.2" or "Mesa 25.0.1"
        let numeric_prefix: String = clean
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        let trimmed = numeric_prefix.trim_matches('.');
        if !trimmed.is_empty()
            && trimmed.len() <= 40
            && trimmed.contains('.')
            && trimmed.split('.').all(|part| !part.is_empty())
        {
            return Some(trimmed.to_owned());
        }
    }
    None
}

fn hex_u16(text: &str) -> Option<u16> {
    let token = text.split_whitespace().next()?;
    u16::from_str_radix(token.strip_prefix("0x")?, 16).ok()
}

fn is_gpu_header(line: &str) -> bool {
    line.strip_prefix("GPU")
        .and_then(|rest| rest.strip_suffix(':'))
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// Pure streaming parser for `vulkaninfo --text` stdout.
/// Retains only allowlisted driver/extension facts; discards names and host paths.
pub fn parse_vulkaninfo_text<R: BufRead>(reader: R) -> Result<Vec<VulkanDevice>, CollectionIssue> {
    let extended = parse_vulkaninfo_extended(reader)?;
    let mut devices: Vec<VulkanDevice> = extended.into_iter().map(|d| d.device).collect();
    devices.sort();
    devices.dedup();
    Ok(devices)
}

/// Extended streaming parser retaining additional Vulkan extensions and Mesa/Intel `driverInfo`.
pub fn parse_vulkaninfo_extended<R: BufRead>(
    mut reader: R,
) -> Result<Vec<ExtendedVulkanDevice>, CollectionIssue> {
    let mut devices = Vec::new();
    let mut current: Option<DeviceBuilder> = None;
    let mut in_device_extensions = false;
    let mut bytes_read: usize = 0;
    let mut line = String::new();

    loop {
        line.clear();
        let count = reader
            .read_line(&mut line)
            .map_err(|_| CollectionIssue::Unreadable)?;
        if count == 0 {
            break;
        }
        bytes_read = bytes_read.saturating_add(count);
        if bytes_read > MAX_OUTPUT_BYTES {
            return Err(CollectionIssue::TooLarge);
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);

        if is_gpu_header(trimmed) {
            if let Some(builder) = current.take()
                && let Some(device) = builder.finish()
            {
                if devices.len() >= MAX_DEVICES {
                    return Err(CollectionIssue::Limit);
                }
                devices.push(device);
            }
            current = Some(DeviceBuilder::default());
            in_device_extensions = false;
            continue;
        }

        let Some(builder) = current.as_mut() else {
            continue;
        };

        if trimmed.starts_with("Device Extensions:") {
            in_device_extensions = true;
            continue;
        }

        if in_device_extensions {
            if trimmed.is_empty() || !trimmed.starts_with('\t') {
                in_device_extensions = false;
            } else if let Some((name, _rest)) = trimmed.split_once(':') {
                if let Some(ext) = VulkanExtension::parse(name) {
                    builder.extensions.push(ext);
                }
                if let Some(ext) = ExtendedVulkanExtension::parse(name) {
                    builder.extended_extensions.push(ext);
                }
                continue;
            } else {
                continue;
            }
        }

        let Some((key, value)) = trimmed.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "apiVersion" if builder.api_version.is_none() => {
                builder.api_version = dotted_version(value);
            }
            "driverVersion" if builder.driver_version.is_none() => {
                builder.driver_version =
                    dotted_version(value).or_else(|| hex_driver_version(value));
            }
            "driverInfo" if builder.driver_info_version.is_none() => {
                builder.driver_info_version = extract_driver_info_version(value);
            }
            "vendorID" if builder.vendor.is_none() => {
                if let Some(id) = hex_u16(value) {
                    builder.vendor = Some(match id {
                        0x10de => GpuVendor::Nvidia,
                        0x1002 => GpuVendor::Amd,
                        0x8086 => GpuVendor::Intel,
                        _ => GpuVendor::Other,
                    });
                }
            }
            "deviceID" if builder.pci_device.is_none() => {
                if let Some(id) = hex_u16(value) {
                    builder.pci_device = Some(format!("{id:04x}"));
                }
            }
            "driverID" if builder.driver_id.is_none() => {
                builder.driver_id = Some(VulkanDriverId::parse(value));
            }
            _ => (),
        }
    }

    if let Some(builder) = current
        && let Some(device) = builder.finish()
    {
        if devices.len() >= MAX_DEVICES {
            return Err(CollectionIssue::Limit);
        }
        devices.push(device);
    }

    if devices.is_empty() {
        return Err(CollectionIssue::UnsupportedFormat);
    }
    devices.sort_by(|a, b| a.device.cmp(&b.device));
    devices.dedup_by(|a, b| a.device == b.device);
    Ok(devices)
}

fn is_safe_path_syntax(path: &Path) -> bool {
    if !path.is_absolute()
        || !path
            .components()
            .all(|c| matches!(c, Component::RootDir | Component::Normal(_)))
    {
        return false;
    }
    let Some(s) = path.to_str() else {
        return false;
    };
    !s.is_empty()
        && s.len() <= 4096
        && !s.chars().any(|ch| {
            ch.is_control()
                || matches!(
                    ch,
                    '\'' | '"'
                        | '\\'
                        | '$'
                        | '`'
                        | ';'
                        | '|'
                        | '&'
                        | '<'
                        | '>'
                        | '('
                        | ')'
                        | '*'
                        | '?'
                        | '['
                        | ']'
                        | '{'
                        | '}'
                        | '~'
                        | '#'
                )
        })
}

fn is_safe_executable(path: &Path) -> bool {
    if !is_safe_path_syntax(path) {
        return false;
    }
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || (meta.permissions().mode() & 0o111 == 0) {
        return false;
    }
    let Ok(resolved) = std::fs::canonicalize(path) else {
        return false;
    };
    is_safe_path_syntax(&resolved)
}

fn find_vulkaninfo() -> Option<PathBuf> {
    let path_env = std::env::var_os("PATH");
    find_vulkaninfo_with(path_env.as_deref())
}

fn find_vulkaninfo_with(path_env: Option<&OsStr>) -> Option<PathBuf> {
    if let Some(path_env) = path_env {
        for dir in std::env::split_paths(path_env) {
            if dir.as_os_str().is_empty() {
                continue;
            }
            let candidate = dir.join("vulkaninfo");
            if is_safe_executable(&candidate) {
                return Some(candidate);
            }
        }
    }
    for dir in FALLBACK_BIN_DIRS {
        let candidate = Path::new(dir).join("vulkaninfo");
        if is_safe_executable(&candidate) {
            return Some(candidate);
        }
    }
    None
}

struct ChildGuard {
    child: Child,
    pid: Option<Pid>,
}
impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(pid) = self.pid {
            let _ = kill_process_group(pid, Signal::KILL);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Run `vulkaninfo --text` with stripped environment, layers disabled,
/// wall-clock timeout, and bounded streaming output. Never requires elevation.
pub(crate) fn probe_host(guard: Option<&Guard>) -> Result<Vec<VulkanDevice>, CollectionIssue> {
    probe_host_extended(guard).map(|devices| {
        let mut out: Vec<VulkanDevice> = devices.into_iter().map(|d| d.device).collect();
        out.sort();
        out.dedup();
        out
    })
}

/// Extended `vulkaninfo --text` probe returning both schema-compatible `VulkanDevice`s
/// and extra extensions / `driverInfo` metadata for `HostSnapshot`.
pub(crate) fn probe_host_extended(
    guard: Option<&Guard>,
) -> Result<Vec<ExtendedVulkanDevice>, CollectionIssue> {
    if guard.is_some_and(|g| g.reason().is_some()) {
        return Err(CollectionIssue::Cancelled);
    }
    let Some(binary) = find_vulkaninfo() else {
        return Err(CollectionIssue::Missing);
    };
    let mut command = Command::new(binary);
    command
        .arg("--text")
        .env_clear()
        // Disable implicit Vulkan layers and shader caches so probing stays fast,
        // read-only, and cannot write cache files into user or sandbox directories.
        .env("VK_LOADER_LAYERS_DISABLE", "*")
        .env("MESA_SHADER_CACHE_DISABLE", "true")
        .env("__GL_SHADER_DISK_CACHE", "0")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .process_group(0);

    let spawned = if let Some(guard) = guard {
        guard
            .permit(CollectionLevel::Configuration, || command.spawn())
            .map_err(|error| match error {
                PermitError::Guard(_) => CollectionIssue::Cancelled,
                PermitError::Io => CollectionIssue::Unreadable,
            })?
    } else {
        command.spawn().map_err(|_| CollectionIssue::Unreadable)?
    };
    let pid = Pid::from_raw(spawned.id() as i32);
    let mut child = ChildGuard {
        child: spawned,
        pid,
    };
    let stdout = child
        .child
        .stdout
        .take()
        .ok_or(CollectionIssue::Unreadable)?;

    let (tx, rx) = mpsc::channel();
    let reader_handle = thread::spawn(move || {
        let capped = stdout.take((MAX_OUTPUT_BYTES as u64) + 1);
        let result = parse_vulkaninfo_extended(BufReader::new(capped));
        let _ = tx.send(result);
    });

    let started = Instant::now();
    let parsed = loop {
        if guard.is_some_and(|g| g.reason().is_some()) {
            drop(child);
            let _ = reader_handle.join();
            return Err(CollectionIssue::Cancelled);
        }
        match rx.recv_timeout(Duration::from_millis(25)) {
            Ok(result) => break result,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if started.elapsed() > WALL_LIMIT {
                    drop(child);
                    let _ = reader_handle.join();
                    return Err(CollectionIssue::Limit);
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                drop(child);
                let _ = reader_handle.join();
                return Err(CollectionIssue::Unreadable);
            }
        }
    };

    let _ = reader_handle.join();
    let status = loop {
        if guard.is_some_and(|g| g.reason().is_some()) {
            drop(child);
            return Err(CollectionIssue::Cancelled);
        }
        match child.child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() <= WALL_LIMIT => thread::sleep(Duration::from_millis(10)),
            _ => break None,
        }
    };
    if guard.is_some_and(|g| g.reason().is_some()) {
        return Err(CollectionIssue::Cancelled);
    }
    if !status.is_some_and(|s| s.success()) {
        return Err(CollectionIssue::Unreadable);
    }
    parsed
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    const SAMPLE: &str = "\
==========
VULKANINFO
==========
Instance Layers: count = 1
\tLayer-Device Extensions: count = 1
\t\tVK_EXT_descriptor_heap : extension revision 1

GPU0:
VkPhysicalDeviceProperties:
\tapiVersion        = 1.4.357 (4211045)
\tdriverVersion     = 620.73.4.0 (2601664768)
\tvendorID          = 0x10de
\tdeviceID          = 0x2c02
\tdeviceName        = SECRET_GPU_NAME
VkPhysicalDeviceDriverProperties:
\tdriverID          = DRIVER_ID_NVIDIA_PROPRIETARY
\tdriverName        = NVIDIA
\tdriverInfo        = 620.73.04

Device Extensions: count = 3
\tVK_EXT_descriptor_buffer : extension revision 1
\tVK_EXT_descriptor_heap   : extension revision 1
\tVK_NV_low_latency2       : extension revision 3

VkQueueFamilyProperties:
\tqueueCount = 16

GPU1:
VkPhysicalDeviceProperties:
\tapiVersion        = 1.4.363 (4211051)
\tdriverVersion     = 26.3.1 (109064193)
\tvendorID          = 0x1002
\tdeviceID          = 0x13c0
VkPhysicalDeviceDriverProperties:
\tdriverID          = DRIVER_ID_MESA_RADV

Device Extensions: count = 1
\tVK_EXT_descriptor_buffer : extension revision 1

GPU2:
VkPhysicalDeviceProperties:
\tapiVersion        = 1.4.363 (4211051)
\tdriverVersion     = 0.0.1 (1)
\tvendorID          = 0x10005
\tdeviceID          = 0x0000
VkPhysicalDeviceDriverProperties:
\tdriverID          = DRIVER_ID_MESA_LLVMPIPE
";

    #[test]
    fn parses_multi_gpu_output_and_ignores_layer_extensions_and_names() {
        let devices = parse_vulkaninfo_text(Cursor::new(SAMPLE)).unwrap();
        assert_eq!(devices.len(), 2); // GPU2 has non-u16 vendorID 0x10005 and is ignored safely
        let nv = devices
            .iter()
            .find(|d| d.vendor == GpuVendor::Nvidia)
            .unwrap();
        assert_eq!(nv.pci_device, "2c02");
        assert_eq!(nv.api_version, "1.4.357");
        assert_eq!(nv.driver_id, VulkanDriverId::NvidiaProprietary);
        assert_eq!(nv.driver_version.as_deref(), Some("620.73.4.0"));
        assert_eq!(
            nv.extensions,
            vec![
                VulkanExtension::ExtDescriptorHeap,
                VulkanExtension::ExtDescriptorBuffer,
                VulkanExtension::NvLowLatency2,
            ]
        );
        let amd = devices.iter().find(|d| d.vendor == GpuVendor::Amd).unwrap();
        assert_eq!(amd.pci_device, "13c0");
        assert_eq!(amd.driver_id, VulkanDriverId::MesaRadv);
        assert_eq!(amd.driver_version.as_deref(), Some("26.3.1"));
        assert_eq!(amd.extensions, vec![VulkanExtension::ExtDescriptorBuffer]);
        assert!(!amd.has_extension(VulkanExtension::ExtDescriptorHeap));
        let json = serde_json::to_string(&devices).unwrap();
        assert!(!json.contains("SECRET_GPU_NAME"));
    }

    #[test]
    fn rejects_empty_or_oversized_output() {
        assert_eq!(
            parse_vulkaninfo_text(Cursor::new("no gpu blocks here\n")),
            Err(CollectionIssue::UnsupportedFormat)
        );
        let oversized = vec![b'a'; MAX_OUTPUT_BYTES + 16];
        assert_eq!(
            parse_vulkaninfo_text(Cursor::new(oversized)),
            Err(CollectionIssue::TooLarge)
        );
    }

    #[test]
    fn parses_lavapipe_as_non_hardware() {
        let input = "\
GPU0:
\tapiVersion = 1.4.300 (1)
\tdriverVersion = 0.0.1 (1)
\tvendorID = 0x1000
\tdeviceID = 0x0000
\tdriverID = DRIVER_ID_MESA_LLVMPIPE
";
        let devices = parse_vulkaninfo_text(Cursor::new(input)).unwrap();
        assert_eq!(devices.len(), 1);
        assert!(!devices[0].is_hardware());
    }

    #[test]
    fn find_vulkaninfo_with_resolves_path_symlinks_and_rejects_invalid_entries() {
        use std::os::unix::fs::symlink;

        let tmp = tempfile::tempdir().unwrap();
        let path_bin = tmp.path().join("bin");
        let nix_store = tmp.path().join("nix/store/vulkan-tools/bin");
        let bad_dir = tmp.path().join("bad;dir");
        std::fs::create_dir_all(&path_bin).unwrap();
        std::fs::create_dir_all(&nix_store).unwrap();
        std::fs::create_dir_all(&bad_dir).unwrap();

        let bad_bin = bad_dir.join("vulkaninfo");
        std::fs::write(&bad_bin, b"#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&bad_bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        // Unsafe $PATH entry is ignored (never selected).
        assert_ne!(
            find_vulkaninfo_with(Some(bad_dir.as_os_str())),
            Some(bad_bin)
        );

        let target = nix_store.join("vulkaninfo");
        std::fs::write(&target, b"#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).unwrap();
        let link = path_bin.join("vulkaninfo");
        symlink(&target, &link).unwrap();
        assert_eq!(find_vulkaninfo_with(Some(path_bin.as_os_str())), Some(link));
    }
}
