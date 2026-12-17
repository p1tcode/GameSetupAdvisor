use std::path::{Path, PathBuf};

pub(super) const DROPIN_VM_MAX_MAP_COUNT: &str =
    "/etc/sysctl.d/99-gamesetupadvisor-vm-max-map-count.conf";
pub(super) const DROPIN_SPLIT_LOCK: &str = "/etc/sysctl.d/99-gamesetupadvisor-split-lock.conf";
pub(super) const DROPIN_SYSTEMD_SYSTEM_NOFILE: &str =
    "/etc/systemd/system.conf.d/99-gamesetupadvisor-nofile.conf";
pub(super) const DROPIN_SYSTEMD_USER_NOFILE: &str =
    "/etc/systemd/user.conf.d/99-gamesetupadvisor-nofile.conf";
pub(super) const DROPIN_PAM_NOFILE: &str = "/etc/security/limits.d/99-gamesetupadvisor-nofile.conf";

const VM_MAX_MAP_COUNT_CONTENTS: &str = "# Managed by GameSetupAdvisor — safe to delete to restore distro defaults.\nvm.max_map_count = 2147483642\n";
const SPLIT_LOCK_CONTENTS: &str = "# Managed by GameSetupAdvisor — safe to delete to restore distro defaults.\nkernel.split_lock_mitigate = 0\n";
const SYSTEMD_NOFILE_CONTENTS: &str = "# Managed by GameSetupAdvisor — safe to delete to restore distro defaults.\n[Manager]\nDefaultLimitNOFILE=1024:524288\n";
const PAM_NOFILE_CONTENTS: &str = "# Managed by GameSetupAdvisor — safe to delete to restore distro defaults.\n* hard nofile 524288\n";

const TRUSTED_PKEXEC_PATHS: &[&str] = &["/usr/bin/pkexec", "/bin/pkexec"];
const TRUSTED_SYSCTL_PATHS: &[&str] = &[
    "/usr/sbin/sysctl",
    "/sbin/sysctl",
    "/usr/bin/sysctl",
    "/bin/sysctl",
];

/// Closed allowlist of OS-level recommendations that have a safe drop-in command/apply flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::desktop) enum SystemFixKind {
    VmMaxMapCount,
    SplitLockMitigate,
    RlimitNofile,
}

impl SystemFixKind {
    pub(in crate::desktop) fn from_targets(targets: &[String]) -> Option<Self> {
        targets.iter().find_map(|t| match t.as_str() {
            "vm.max_map_count" => Some(Self::VmMaxMapCount),
            "kernel.split_lock_mitigate" => Some(Self::SplitLockMitigate),
            "RLIMIT_NOFILE" => Some(Self::RlimitNofile),
            _ => None,
        })
    }
}

/// Pure-data host environment snapshot used to pick exact distro commands and pre-flight admin apply.
#[derive(Clone, Debug, Default)]
pub(in crate::desktop) struct HostSystemEnv {
    pub is_flatpak: bool,
    pub is_nixos: bool,
    pub is_steamos: bool,
    pub is_ostree: bool,
    pub has_systemd: bool,
    pub has_limits_d: bool,
    pub pkexec_path: Option<PathBuf>,
    pub has_sysctl: bool,
    pub has_vm_max_map_count_knob: bool,
    pub has_split_lock_knob: bool,
}

impl HostSystemEnv {
    /// Detect live host capabilities without scanning untrusted user `$PATH` directories.
    pub(in crate::desktop) fn detect() -> Self {
        let is_flatpak = Path::new("/.flatpak-info").exists();
        let os_release = if is_flatpak {
            std::fs::read_to_string("/run/host/etc/os-release")
                .or_else(|_| std::fs::read_to_string("/run/host/os-release"))
                .or_else(|_| std::fs::read_to_string("/etc/os-release"))
                .unwrap_or_default()
        } else {
            std::fs::read_to_string("/etc/os-release").unwrap_or_default()
        };
        Self {
            is_flatpak,
            is_nixos: Path::new("/etc/NIXOS").exists(),
            is_steamos: detect_steamos_from_os_release(&os_release),
            is_ostree: Path::new("/run/ostree-booted").exists(),
            has_systemd: Path::new("/run/systemd/system").is_dir(),
            has_limits_d: Path::new("/etc/security/limits.d").is_dir(),
            pkexec_path: find_trusted_system_binary(TRUSTED_PKEXEC_PATHS),
            has_sysctl: find_trusted_system_binary(TRUSTED_SYSCTL_PATHS).is_some(),
            has_vm_max_map_count_knob: Path::new("/proc/sys/vm/max_map_count").exists(),
            has_split_lock_knob: Path::new("/proc/sys/kernel/split_lock_mitigate").exists(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DropInFile {
    pub path: &'static str,
    pub contents: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::desktop) enum AdminApplyAvailability {
    Available,
    Unavailable(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FixBackend {
    Sysctl,
    SystemdNofile,
    PamNofile,
    ManualOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ApplyTiming {
    Immediate,
    RequiresReboot,
    RequiresRelogin,
}

/// Complete, immutable plan driving both the preview dialog and privileged execution from one source.
#[derive(Clone, Debug)]
pub(in crate::desktop) struct SystemFixPlan {
    pub kind: SystemFixKind,
    pub(super) backend: FixBackend,
    pub title: &'static str,
    pub why_manual: &'static str,
    pub copy_label: &'static str,
    pub copy_command: String,
    pub undo_command: String,
    pub(super) files: Vec<DropInFile>,
    pub(super) timing: ApplyTiming,
    pub admin_apply: AdminApplyAvailability,
}

pub(in crate::desktop) fn build_plan(kind: SystemFixKind, env: &HostSystemEnv) -> SystemFixPlan {
    match kind {
        SystemFixKind::VmMaxMapCount => build_sysctl_plan(
            kind,
            env,
            "Raise vm.max_map_count to 2147483642",
            "This is a Linux kernel sysctl setting under /etc/sysctl.d/ — gsa-run cannot change kernel parameters without administrator privileges.",
            DROPIN_VM_MAX_MAP_COUNT,
            VM_MAX_MAP_COUNT_CONTENTS,
            "boot.kernel.sysctl.\"vm.max_map_count\" = 2147483642;",
            env.has_vm_max_map_count_knob,
            "This kernel does not expose /proc/sys/vm/max_map_count.",
        ),
        SystemFixKind::SplitLockMitigate => build_sysctl_plan(
            kind,
            env,
            "Disable kernel split-lock mitigation",
            "This is a Linux kernel sysctl setting under /etc/sysctl.d/ — gsa-run cannot change kernel parameters without administrator privileges.",
            DROPIN_SPLIT_LOCK,
            SPLIT_LOCK_CONTENTS,
            "boot.kernel.sysctl.\"kernel.split_lock_mitigate\" = 0;",
            env.has_split_lock_knob,
            "This kernel does not expose /proc/sys/kernel/split_lock_mitigate.",
        ),
        SystemFixKind::RlimitNofile => build_rlimit_plan(env),
    }
}

fn check_admin_apply(
    env: &HostSystemEnv,
    needs_sysctl: bool,
    extra_block: Option<&'static str>,
) -> AdminApplyAvailability {
    if env.is_flatpak {
        AdminApplyAvailability::Unavailable(
            "Flatpak sandboxes cannot elevate to host admin — use Copy command in a host terminal.",
        )
    } else if env.is_steamos {
        AdminApplyAvailability::Unavailable(
            "SteamOS uses an immutable root filesystem — apply manually only if needed.",
        )
    } else if let Some(reason) = extra_block {
        AdminApplyAvailability::Unavailable(reason)
    } else if env.pkexec_path.is_none() {
        AdminApplyAvailability::Unavailable(
            "pkexec was not found in trusted system directories — use Copy command in a terminal instead.",
        )
    } else if needs_sysctl && !env.has_sysctl {
        AdminApplyAvailability::Unavailable(
            "sysctl was not found in trusted system directories — use Copy command in a terminal instead.",
        )
    } else {
        AdminApplyAvailability::Available
    }
}

#[allow(clippy::too_many_arguments)]
fn build_sysctl_plan(
    kind: SystemFixKind,
    env: &HostSystemEnv,
    title: &'static str,
    why_manual: &'static str,
    dropin_path: &'static str,
    contents: &'static str,
    nixos_snippet: &'static str,
    knob_exists: bool,
    missing_knob_reason: &'static str,
) -> SystemFixPlan {
    if env.is_nixos {
        return SystemFixPlan {
            kind,
            backend: FixBackend::ManualOnly,
            title,
            why_manual: "NixOS manages kernel sysctl settings declaratively in configuration.nix rather than mutable /etc/sysctl.d/ files.",
            copy_label: "Copy NixOS snippet",
            copy_command: nixos_snippet.to_owned(),
            undo_command:
                "Remove the line from configuration.nix and run sudo nixos-rebuild switch."
                    .to_owned(),
            files: Vec::new(),
            timing: ApplyTiming::Immediate,
            admin_apply: AdminApplyAvailability::Unavailable(
                "NixOS uses declarative configuration.nix — paste the copied snippet into your system config instead.",
            ),
        };
    }

    let copy_command = format!(
        "sudo mkdir -p /etc/sysctl.d && printf '{}' | sudo tee {} >/dev/null && sudo sysctl -p {}",
        escape_for_printf(contents),
        dropin_path,
        dropin_path
    );
    let undo_command = format!("sudo rm -f {dropin_path} && sudo sysctl --system");
    let admin_apply = check_admin_apply(env, true, (!knob_exists).then_some(missing_knob_reason));
    let why_manual = if env.is_ostree {
        "Atomic/ostree system detected: /etc/sysctl.d drop-ins persist cleanly across image updates, but still require administrator privileges."
    } else {
        why_manual
    };

    SystemFixPlan {
        kind,
        backend: FixBackend::Sysctl,
        title,
        why_manual,
        copy_label: "Copy command",
        copy_command,
        undo_command,
        files: vec![DropInFile {
            path: dropin_path,
            contents,
        }],
        timing: ApplyTiming::Immediate,
        admin_apply,
    }
}

fn build_rlimit_plan(env: &HostSystemEnv) -> SystemFixPlan {
    let title = "Raise open-file hard limit (RLIMIT_NOFILE) to 524288";

    if env.is_nixos {
        return SystemFixPlan {
            kind: SystemFixKind::RlimitNofile,
            backend: FixBackend::ManualOnly,
            title,
            why_manual: "NixOS manages systemd/PAM resource limits declaratively in configuration.nix rather than mutable /etc drop-ins.",
            copy_label: "Copy NixOS snippet",
            copy_command: "systemd.settings.Manager.DefaultLimitNOFILE = \"1024:524288\";\nsystemd.user.extraConfig = \"DefaultLimitNOFILE=1024:524288\";".to_owned(),
            undo_command: "Remove those lines from configuration.nix and run sudo nixos-rebuild switch.".to_owned(),
            files: Vec::new(),
            timing: ApplyTiming::RequiresReboot,
            admin_apply: AdminApplyAvailability::Unavailable(
                "NixOS uses declarative configuration.nix — paste the copied snippet into your system config instead.",
            ),
        };
    }

    if env.has_systemd {
        let copy_command = format!(
            "sudo mkdir -p /etc/systemd/system.conf.d /etc/systemd/user.conf.d && printf '{}' | sudo tee {} {} >/dev/null",
            escape_for_printf(SYSTEMD_NOFILE_CONTENTS),
            DROPIN_SYSTEMD_SYSTEM_NOFILE,
            DROPIN_SYSTEMD_USER_NOFILE
        );
        let undo_command =
            format!("sudo rm -f {DROPIN_SYSTEMD_SYSTEM_NOFILE} {DROPIN_SYSTEMD_USER_NOFILE}");
        return SystemFixPlan {
            kind: SystemFixKind::RlimitNofile,
            backend: FixBackend::SystemdNofile,
            title,
            why_manual: "Hard file-descriptor ceilings are enforced by systemd for your login session — gsa-run cannot raise limits above the OS hard limit without administrator privileges.",
            copy_label: "Copy command",
            copy_command,
            undo_command,
            files: vec![
                DropInFile {
                    path: DROPIN_SYSTEMD_SYSTEM_NOFILE,
                    contents: SYSTEMD_NOFILE_CONTENTS,
                },
                DropInFile {
                    path: DROPIN_SYSTEMD_USER_NOFILE,
                    contents: SYSTEMD_NOFILE_CONTENTS,
                },
            ],
            timing: ApplyTiming::RequiresReboot,
            admin_apply: check_admin_apply(env, false, None),
        };
    }

    if env.has_limits_d {
        let copy_command = format!(
            "printf '{}' | sudo tee {} >/dev/null",
            escape_for_printf(PAM_NOFILE_CONTENTS),
            DROPIN_PAM_NOFILE
        );
        let undo_command = format!("sudo rm -f {DROPIN_PAM_NOFILE}");
        return SystemFixPlan {
            kind: SystemFixKind::RlimitNofile,
            backend: FixBackend::PamNofile,
            title,
            why_manual: "Hard file-descriptor ceilings are enforced by PAM for your login session — gsa-run cannot raise limits above the OS hard limit without administrator privileges.",
            copy_label: "Copy command",
            copy_command,
            undo_command,
            files: vec![DropInFile {
                path: DROPIN_PAM_NOFILE,
                contents: PAM_NOFILE_CONTENTS,
            }],
            timing: ApplyTiming::RequiresRelogin,
            admin_apply: check_admin_apply(env, false, None),
        };
    }

    SystemFixPlan {
        kind: SystemFixKind::RlimitNofile,
        backend: FixBackend::ManualOnly,
        title,
        why_manual: "Hard file-descriptor limits are controlled by your OS init/PAM configuration and cannot be raised by gsa-run.",
        copy_label: "Copy command",
        copy_command: format!(
            "sudo mkdir -p /etc/security/limits.d && printf '{}' | sudo tee {} >/dev/null",
            escape_for_printf(PAM_NOFILE_CONTENTS),
            DROPIN_PAM_NOFILE
        ),
        undo_command: format!("sudo rm -f {DROPIN_PAM_NOFILE}"),
        files: Vec::new(),
        timing: ApplyTiming::RequiresRelogin,
        admin_apply: AdminApplyAvailability::Unavailable(
            "Neither systemd nor /etc/security/limits.d was detected — configure your OS session limit manually.",
        ),
    }
}

/// Probe only hardcoded absolute system paths, verifying regular file, root ownership, and non-writable mode.
pub(super) fn find_trusted_system_binary(candidates: &[&str]) -> Option<PathBuf> {
    candidates
        .iter()
        .map(PathBuf::from)
        .find(|p| is_trusted_root_executable(p))
}

fn is_trusted_root_executable(path: &Path) -> bool {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    if !path.is_absolute() {
        return false;
    }
    let Ok(canonical) = std::fs::canonicalize(path) else {
        return false;
    };
    let in_trusted_root = canonical.starts_with("/usr/bin/")
        || canonical.starts_with("/usr/sbin/")
        || canonical.starts_with("/bin/")
        || canonical.starts_with("/sbin/");
    if !in_trusted_root {
        return false;
    }
    std::fs::metadata(&canonical).is_ok_and(|m| {
        let mode = m.permissions().mode();
        m.is_file() && m.uid() == 0 && (mode & 0o111 != 0) && (mode & 0o022 == 0)
    })
}

pub(super) fn detect_steamos_from_os_release(text: &str) -> bool {
    text.lines().any(|line| {
        let trimmed = line.trim();
        let Some(val) = trimmed.strip_prefix("ID=") else {
            return false;
        };
        val.trim_matches('"').eq_ignore_ascii_case("steamos")
    })
}

fn escape_for_printf(contents: &str) -> String {
    contents
        .replace('\\', "\\\\")
        .replace('\'', "'\\''")
        .replace('%', "%%")
        .replace('\n', "\\n")
}

#[cfg(test)]
pub(super) mod test_helpers {
    use super::*;

    pub(in super::super) fn systemd_host(is_steamos: bool) -> HostSystemEnv {
        HostSystemEnv {
            is_flatpak: false,
            is_nixos: false,
            is_steamos,
            is_ostree: false,
            has_systemd: true,
            has_limits_d: true,
            pkexec_path: Some(PathBuf::from("/usr/bin/pkexec")),
            has_sysctl: true,
            has_vm_max_map_count_knob: true,
            has_split_lock_knob: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_helpers::systemd_host;
    use super::*;

    #[test]
    fn sysctl_plans_cover_all_distro_and_preflight_guards() {
        let env = systemd_host(false);
        let vm = build_plan(SystemFixKind::VmMaxMapCount, &env);
        assert_eq!(vm.admin_apply, AdminApplyAvailability::Available);
        assert_eq!(vm.backend, FixBackend::Sysctl);
        assert_eq!(vm.timing, ApplyTiming::Immediate);
        assert!(vm.copy_command.contains(DROPIN_VM_MAX_MAP_COUNT));
        assert!(vm.copy_command.contains("sysctl -p"));
        assert!(vm.undo_command.contains(DROPIN_VM_MAX_MAP_COUNT));

        let mut nix = env.clone();
        nix.is_nixos = true;
        let nix_vm = build_plan(SystemFixKind::VmMaxMapCount, &nix);
        assert_eq!(nix_vm.copy_label, "Copy NixOS snippet");
        assert!(nix_vm.copy_command.contains("boot.kernel.sysctl"));
        assert!(matches!(
            nix_vm.admin_apply,
            AdminApplyAvailability::Unavailable(_)
        ));

        let mut flatpak = env.clone();
        flatpak.is_flatpak = true;
        assert!(matches!(
            build_plan(SystemFixKind::SplitLockMitigate, &flatpak).admin_apply,
            AdminApplyAvailability::Unavailable(msg) if msg.contains("Flatpak")
        ));

        assert!(matches!(
            build_plan(SystemFixKind::VmMaxMapCount, &systemd_host(true)).admin_apply,
            AdminApplyAvailability::Unavailable(msg) if msg.contains("SteamOS")
        ));

        let mut ostree = env.clone();
        ostree.is_ostree = true;
        let ostree_vm = build_plan(SystemFixKind::VmMaxMapCount, &ostree);
        assert!(ostree_vm.why_manual.contains("ostree"));
        assert_eq!(ostree_vm.admin_apply, AdminApplyAvailability::Available);

        let mut no_knob = env.clone();
        no_knob.has_split_lock_knob = false;
        assert!(matches!(
            build_plan(SystemFixKind::SplitLockMitigate, &no_knob).admin_apply,
            AdminApplyAvailability::Unavailable(msg) if msg.contains("split_lock_mitigate")
        ));

        let mut no_pkexec = env.clone();
        no_pkexec.pkexec_path = None;
        assert!(matches!(
            build_plan(SystemFixKind::VmMaxMapCount, &no_pkexec).admin_apply,
            AdminApplyAvailability::Unavailable(msg) if msg.contains("pkexec")
        ));

        let mut no_sysctl = env;
        no_sysctl.has_sysctl = false;
        assert!(matches!(
            build_plan(SystemFixKind::VmMaxMapCount, &no_sysctl).admin_apply,
            AdminApplyAvailability::Unavailable(msg) if msg.contains("sysctl")
        ));
    }

    #[test]
    fn rlimit_plan_covers_systemd_pam_nixos_flatpak_steamos_and_manual_only() {
        let sd = systemd_host(false);
        let plan_sd = build_plan(SystemFixKind::RlimitNofile, &sd);
        assert_eq!(plan_sd.backend, FixBackend::SystemdNofile);
        assert_eq!(plan_sd.timing, ApplyTiming::RequiresReboot);
        assert!(
            plan_sd
                .copy_command
                .contains("DefaultLimitNOFILE=1024:524288")
        );
        assert_eq!(plan_sd.files.len(), 2);

        let mut openrc = sd.clone();
        openrc.has_systemd = false;
        let plan_pam = build_plan(SystemFixKind::RlimitNofile, &openrc);
        assert_eq!(plan_pam.backend, FixBackend::PamNofile);
        assert_eq!(plan_pam.timing, ApplyTiming::RequiresRelogin);
        assert!(plan_pam.copy_command.contains("* hard nofile 524288"));
        assert_eq!(plan_pam.files.len(), 1);

        let mut manual = openrc;
        manual.has_limits_d = false;
        let plan_manual = build_plan(SystemFixKind::RlimitNofile, &manual);
        assert_eq!(plan_manual.backend, FixBackend::ManualOnly);
        assert!(
            plan_manual
                .copy_command
                .contains("mkdir -p /etc/security/limits.d")
        );
        assert!(matches!(
            plan_manual.admin_apply,
            AdminApplyAvailability::Unavailable(_)
        ));

        let mut nix = sd.clone();
        nix.is_nixos = true;
        let plan_nix = build_plan(SystemFixKind::RlimitNofile, &nix);
        assert_eq!(plan_nix.copy_label, "Copy NixOS snippet");
        assert!(
            plan_nix
                .copy_command
                .contains("systemd.settings.Manager.DefaultLimitNOFILE")
        );
        assert!(matches!(
            plan_nix.admin_apply,
            AdminApplyAvailability::Unavailable(_)
        ));

        let mut fp = sd;
        fp.is_flatpak = true;
        assert!(matches!(
            build_plan(SystemFixKind::RlimitNofile, &fp).admin_apply,
            AdminApplyAvailability::Unavailable(msg) if msg.contains("Flatpak")
        ));

        assert!(matches!(
            build_plan(SystemFixKind::RlimitNofile, &systemd_host(true)).admin_apply,
            AdminApplyAvailability::Unavailable(msg) if msg.contains("SteamOS")
        ));
    }

    #[test]
    fn steamos_os_release_and_trusted_binary_checks_reject_untrusted_paths() {
        assert!(detect_steamos_from_os_release(
            "NAME=\"SteamOS\"\nID=steamos\n"
        ));
        assert!(detect_steamos_from_os_release("ID=\"SteamOS\"\n"));
        assert!(!detect_steamos_from_os_release(
            "ID=cachyos\nID_LIKE=arch\n"
        ));

        // Non-root user binary in tempdir must never pass trusted system binary check.
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("pkexec");
        std::fs::write(&fake, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!is_trusted_root_executable(&fake));
        assert!(find_trusted_system_binary(&[fake.to_str().unwrap()]).is_none());
    }
}
