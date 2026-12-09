use super::{
    adapters::Collector,
    discovery::Paths,
    formats,
    io::{Host, Kind},
    model::*,
};
use crate::model::{FactKind, GpuVendor};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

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

pub(crate) fn collect<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    session: Option<&str>,
) -> System {
    let mut result = System::default();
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
                result.gpus.push(Gpu {
                    vendor: match vendor {
                        0x10de => GpuVendor::Nvidia,
                        0x1002 => GpuVendor::Amd,
                        0x8086 => GpuVendor::Intel,
                        _ => GpuVendor::Other,
                    },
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
    match c.host.vulkan_devices() {
        Ok(devices) => {
            c.observations.push(Observation {
                source: "vulkan.devices".into(),
                method: Method::VulkanProbe,
                kind: FactKind::Included,
                sha256: None,
            });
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
    let host_caps = collect_host_capabilities(c, paths);
    if !host_caps.is_empty() {
        result.host_capabilities = Some(host_caps);
    }
    result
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
        if crate::guard::physical_syntax(&dir)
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

fn collect_host_capabilities<H: Host>(c: &mut Collector<'_, H>, paths: &Paths) -> HostCapabilities {
    let path_env = std::env::var_os("PATH");
    collect_host_capabilities_with(c, paths, path_env.as_deref())
}

fn collect_host_capabilities_with<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    path_env: Option<&OsStr>,
) -> HostCapabilities {
    let mut caps = HostCapabilities::default();

    // 1. Distro family from /etc/os-release (only allowlisted enum retained).
    let os_release = paths.etc.join("os-release");
    let os_release = c.host.resolve_root(&os_release).unwrap_or(os_release);
    if let Ok(data) = c.host.read(&os_release, 8192)
        && let Ok(text) = std::str::from_utf8(&data.bytes)
    {
        caps.distro = parse_os_release_distro(text);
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

    // 4. Executable host tools across FHS, NixOS, Linuxbrew, and safe $PATH directories.
    let tool_dirs = candidate_tool_dirs(paths, path_env);
    caps.pipewire_present = any_host_tool_executable(c, &tool_dirs, "pipewire");
    caps.game_performance_installed = any_host_tool_executable(c, &tool_dirs, "game-performance");
    caps.gamemoderun_installed = any_host_tool_executable(c, &tool_dirs, "gamemoderun");
    caps.mangohud_installed = any_host_tool_executable(c, &tool_dirs, "mangohud");
    caps.gamescope_installed = any_host_tool_executable(c, &tool_dirs, "gamescope");

    caps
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
        let caps = collect_host_capabilities_with(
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
}
