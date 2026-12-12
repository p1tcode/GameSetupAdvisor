//! Distro-aware manual system-setting commands and opt-in `pkexec` administrator apply flow.
//!
//! Only a closed, compile-time allowlist of reversible OS drop-in files is supported:
//! - `cpu.vm_max_map_count` (`/etc/sysctl.d/99-gamesetupadvisor-vm-max-map-count.conf`)
//! - `cpu.split_lock_mitigate` (`/etc/sysctl.d/99-gamesetupadvisor-split-lock.conf`)
//! - `cpu.rlimit_nofile` (`/etc/systemd/{system,user}.conf.d/99-gamesetupadvisor-nofile.conf` or
//!   `/etc/security/limits.d/99-gamesetupadvisor-nofile.conf`)
//!
//! Elevation is NEVER invoked automatically during discovery, assessment, or CLI flows; it only
//! runs after an explicit user click and confirmation warning dialog in the desktop UI.

use std::path::{Path, PathBuf};
use std::process::Command;

use adw::prelude::*;

use super::{label, show_toast};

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

/// Closed allowlist of OS-level recommendations that have a safe drop-in command/apply flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SystemFixKind {
    VmMaxMapCount,
    SplitLockMitigate,
    RlimitNofile,
}

impl SystemFixKind {
    pub(super) fn from_targets(targets: &[String]) -> Option<Self> {
        targets.iter().find_map(|t| match t.as_str() {
            "vm.max_map_count" => Some(Self::VmMaxMapCount),
            "kernel.split_lock_mitigate" => Some(Self::SplitLockMitigate),
            "RLIMIT_NOFILE" => Some(Self::RlimitNofile),
            _ => None,
        })
    }
}

/// Pure-data host environment snapshot used to pick exact distro commands and pre-flight admin apply.
#[derive(Clone, Debug)]
pub(super) struct HostSystemEnv {
    pub is_flatpak: bool,
    pub is_nixos: bool,
    pub is_steamos: bool,
    pub has_systemd: bool,
    pub has_limits_d: bool,
    pub pkexec_path: Option<PathBuf>,
    pub sysctl_path: Option<PathBuf>,
    pub has_vm_max_map_count_knob: bool,
    pub has_split_lock_knob: bool,
}

impl HostSystemEnv {
    pub(super) fn detect(distro_label: Option<&str>) -> Self {
        Self {
            is_flatpak: Path::new("/.flatpak-info").exists(),
            is_nixos: Path::new("/etc/NIXOS").exists(),
            is_steamos: distro_label == Some("SteamOS"),
            has_systemd: Path::new("/run/systemd/system").is_dir(),
            has_limits_d: Path::new("/etc/security/limits.d").is_dir(),
            pkexec_path: find_host_binary("pkexec", &["/usr/bin/pkexec", "/bin/pkexec"]),
            sysctl_path: find_host_binary(
                "sysctl",
                &["/usr/sbin/sysctl", "/sbin/sysctl", "/usr/bin/sysctl"],
            ),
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
pub(super) enum AdminApplyAvailability {
    Available,
    Unavailable(&'static str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum FixBackend {
    Sysctl,
    SystemdNofile,
    PamNofile,
    ManualOnly,
}

/// Complete, immutable plan for showing, copying, and optionally applying a single OS tweak.
#[derive(Clone, Debug)]
pub(super) struct SystemFixPlan {
    pub kind: SystemFixKind,
    pub backend: FixBackend,
    pub title: &'static str,
    pub why_manual: &'static str,
    pub copy_label: &'static str,
    pub copy_command: String,
    pub undo_command: String,
    pub files: Vec<DropInFile>,
    pub applies_immediately: bool,
    pub requires_relogin: bool,
    pub admin_apply: AdminApplyAvailability,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SystemFixOutcome {
    Applied {
        message: String,
        verified: bool,
        requires_relogin: bool,
    },
    Cancelled,
    AuthFailed {
        detail: String,
    },
    Failed {
        step: &'static str,
        detail: String,
        rolled_back: bool,
    },
}

pub(super) fn build_plan(kind: SystemFixKind, env: &HostSystemEnv) -> SystemFixPlan {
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
            applies_immediately: false,
            requires_relogin: false,
            admin_apply: AdminApplyAvailability::Unavailable(
                "NixOS uses declarative configuration.nix — paste the copied snippet into your system config instead.",
            ),
        };
    }

    let copy_command = format!(
        "printf '{}' | sudo tee {} >/dev/null && sudo sysctl -p {}",
        escape_for_printf(contents),
        dropin_path,
        dropin_path
    );
    let undo_command = format!("sudo rm -f {dropin_path} && sudo sysctl --system");

    let admin_apply = if env.is_flatpak {
        AdminApplyAvailability::Unavailable(
            "Flatpak sandboxes cannot elevate to host admin — use Copy command in a host terminal.",
        )
    } else if env.is_steamos {
        AdminApplyAvailability::Unavailable(
            "SteamOS uses an immutable root filesystem — apply manually only if needed.",
        )
    } else if !knob_exists {
        AdminApplyAvailability::Unavailable(missing_knob_reason)
    } else if env.pkexec_path.is_none() {
        AdminApplyAvailability::Unavailable(
            "pkexec was not found on this host — use Copy command in a terminal instead.",
        )
    } else if env.sysctl_path.is_none() {
        AdminApplyAvailability::Unavailable(
            "sysctl was not found on this host — use Copy command in a terminal instead.",
        )
    } else {
        AdminApplyAvailability::Available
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
        applies_immediately: true,
        requires_relogin: false,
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
            copy_command: "systemd.extraConfig = \"DefaultLimitNOFILE=1024:524288\";".to_owned(),
            undo_command:
                "Remove the line from configuration.nix and run sudo nixos-rebuild switch."
                    .to_owned(),
            files: Vec::new(),
            applies_immediately: false,
            requires_relogin: true,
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
        let admin_apply = if env.is_flatpak {
            AdminApplyAvailability::Unavailable(
                "Flatpak sandboxes cannot elevate to host admin — use Copy command in a host terminal.",
            )
        } else if env.is_steamos {
            AdminApplyAvailability::Unavailable(
                "SteamOS manages systemd limits across updates — apply manually only if needed.",
            )
        } else if env.pkexec_path.is_none() {
            AdminApplyAvailability::Unavailable(
                "pkexec was not found on this host — use Copy command in a terminal instead.",
            )
        } else {
            AdminApplyAvailability::Available
        };

        return SystemFixPlan {
            kind: SystemFixKind::RlimitNofile,
            backend: FixBackend::SystemdNofile,
            title,
            why_manual: "Hard file-descriptor ceilings are enforced by systemd/PAM for your login session — gsa-run cannot raise limits above the OS hard limit without administrator privileges.",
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
            applies_immediately: false,
            requires_relogin: true,
            admin_apply,
        };
    }

    if env.has_limits_d {
        let copy_command = format!(
            "printf '{}' | sudo tee {} >/dev/null",
            escape_for_printf(PAM_NOFILE_CONTENTS),
            DROPIN_PAM_NOFILE
        );
        let undo_command = format!("sudo rm -f {DROPIN_PAM_NOFILE}");
        let admin_apply = if env.is_flatpak {
            AdminApplyAvailability::Unavailable(
                "Flatpak sandboxes cannot elevate to host admin — use Copy command in a host terminal.",
            )
        } else if env.is_steamos {
            AdminApplyAvailability::Unavailable(
                "SteamOS uses an immutable root filesystem — apply manually only if needed.",
            )
        } else if env.pkexec_path.is_none() {
            AdminApplyAvailability::Unavailable(
                "pkexec was not found on this host — use Copy command in a terminal instead.",
            )
        } else {
            AdminApplyAvailability::Available
        };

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
            applies_immediately: false,
            requires_relogin: true,
            admin_apply,
        };
    }

    SystemFixPlan {
        kind: SystemFixKind::RlimitNofile,
        backend: FixBackend::ManualOnly,
        title,
        why_manual: "Hard file-descriptor limits are controlled by your OS init/PAM configuration and cannot be raised by gsa-run.",
        copy_label: "Copy command",
        copy_command: format!(
            "printf '{}' | sudo tee {} >/dev/null",
            escape_for_printf(PAM_NOFILE_CONTENTS),
            DROPIN_PAM_NOFILE
        ),
        undo_command: format!("sudo rm -f {DROPIN_PAM_NOFILE}"),
        files: Vec::new(),
        applies_immediately: false,
        requires_relogin: true,
        admin_apply: AdminApplyAvailability::Unavailable(
            "Neither systemd nor /etc/security/limits.d was detected — configure your OS session limit manually.",
        ),
    }
}

/// Execute an allowlisted system drop-in fix via `pkexec` with atomic sysctl rollback and live verification.
pub(super) fn execute_apply(plan: &SystemFixPlan, env: &HostSystemEnv) -> SystemFixOutcome {
    if let AdminApplyAvailability::Unavailable(reason) = plan.admin_apply {
        return SystemFixOutcome::Failed {
            step: "Pre-flight check",
            detail: reason.to_owned(),
            rolled_back: false,
        };
    }
    let Some(pkexec) = &env.pkexec_path else {
        return SystemFixOutcome::Failed {
            step: "Pre-flight check",
            detail: "pkexec binary is unavailable on this system.".to_owned(),
            rolled_back: false,
        };
    };

    let (script, extra_arg): (&'static str, Option<String>) = match (plan.kind, &plan.backend) {
        (SystemFixKind::VmMaxMapCount, FixBackend::Sysctl) => {
            let Some(sysctl) = &env.sysctl_path else {
                return SystemFixOutcome::Failed {
                    step: "Pre-flight check",
                    detail: "sysctl binary is unavailable on this system.".to_owned(),
                    rolled_back: false,
                };
            };
            (
                r#"set -eu
mkdir -p /etc/sysctl.d
tmp=/etc/sysctl.d/.99-gamesetupadvisor-vm-max-map-count.conf.tmp.$$
trap 'rm -f "$tmp"' EXIT
printf '# Managed by GameSetupAdvisor — safe to delete to restore distro defaults.\nvm.max_map_count = 2147483642\n' > "$tmp"
chmod 0644 "$tmp"
mv -f "$tmp" /etc/sysctl.d/99-gamesetupadvisor-vm-max-map-count.conf
if ! "$1" -p /etc/sysctl.d/99-gamesetupadvisor-vm-max-map-count.conf; then
    rm -f /etc/sysctl.d/99-gamesetupadvisor-vm-max-map-count.conf
    echo "GSA_ROLLED_BACK" >&2
    exit 42
fi"#,
                Some(sysctl.to_string_lossy().into_owned()),
            )
        }
        (SystemFixKind::SplitLockMitigate, FixBackend::Sysctl) => {
            let Some(sysctl) = &env.sysctl_path else {
                return SystemFixOutcome::Failed {
                    step: "Pre-flight check",
                    detail: "sysctl binary is unavailable on this system.".to_owned(),
                    rolled_back: false,
                };
            };
            (
                r#"set -eu
mkdir -p /etc/sysctl.d
tmp=/etc/sysctl.d/.99-gamesetupadvisor-split-lock.conf.tmp.$$
trap 'rm -f "$tmp"' EXIT
printf '# Managed by GameSetupAdvisor — safe to delete to restore distro defaults.\nkernel.split_lock_mitigate = 0\n' > "$tmp"
chmod 0644 "$tmp"
mv -f "$tmp" /etc/sysctl.d/99-gamesetupadvisor-split-lock.conf
if ! "$1" -p /etc/sysctl.d/99-gamesetupadvisor-split-lock.conf; then
    rm -f /etc/sysctl.d/99-gamesetupadvisor-split-lock.conf
    echo "GSA_ROLLED_BACK" >&2
    exit 42
fi"#,
                Some(sysctl.to_string_lossy().into_owned()),
            )
        }
        (SystemFixKind::RlimitNofile, FixBackend::SystemdNofile) => (
            r#"set -eu
mkdir -p /etc/systemd/system.conf.d /etc/systemd/user.conf.d
t1=/etc/systemd/system.conf.d/.99-gamesetupadvisor-nofile.conf.tmp.$$
t2=/etc/systemd/user.conf.d/.99-gamesetupadvisor-nofile.conf.tmp.$$
trap 'rm -f "$t1" "$t2"' EXIT
printf '# Managed by GameSetupAdvisor — safe to delete to restore distro defaults.\n[Manager]\nDefaultLimitNOFILE=1024:524288\n' > "$t1"
cp "$t1" "$t2"
chmod 0644 "$t1" "$t2"
mv -f "$t1" /etc/systemd/system.conf.d/99-gamesetupadvisor-nofile.conf
mv -f "$t2" /etc/systemd/user.conf.d/99-gamesetupadvisor-nofile.conf"#,
            None,
        ),
        (SystemFixKind::RlimitNofile, FixBackend::PamNofile) => (
            r#"set -eu
mkdir -p /etc/security/limits.d
tmp=/etc/security/limits.d/.99-gamesetupadvisor-nofile.conf.tmp.$$
trap 'rm -f "$tmp"' EXIT
printf '# Managed by GameSetupAdvisor — safe to delete to restore distro defaults.\n* hard nofile 524288\n' > "$tmp"
chmod 0644 "$tmp"
mv -f "$tmp" /etc/security/limits.d/99-gamesetupadvisor-nofile.conf"#,
            None,
        ),
        _ => {
            return SystemFixOutcome::Failed {
                step: "Pre-flight check",
                detail: "Automatic administrator apply is not supported for this system setting."
                    .to_owned(),
                rolled_back: false,
            };
        }
    };

    let mut cmd = Command::new(pkexec);
    cmd.args(["/bin/sh", "-c", script, "gsa-system-fix"]);
    if let Some(arg) = extra_arg {
        cmd.arg(arg);
    }

    let output = match cmd.output() {
        Ok(out) => out,
        Err(err) => {
            return SystemFixOutcome::Failed {
                step: "Launching pkexec",
                detail: sanitize_stderr(&err.to_string()),
                rolled_back: false,
            };
        }
    };

    classify_command_output(
        output.status.code(),
        &String::from_utf8_lossy(&output.stderr),
        plan,
        verify_live_applied,
    )
}

fn classify_command_output(
    exit_code: Option<i32>,
    raw_stderr: &str,
    plan: &SystemFixPlan,
    verify: impl Fn(&SystemFixPlan) -> Result<(), String>,
) -> SystemFixOutcome {
    match exit_code {
        Some(0) => match verify(plan) {
            Ok(()) => {
                let message = if plan.requires_relogin {
                    "Drop-in saved. Log out and back in (or reboot) for the new open-file limit to take effect.".to_owned()
                } else {
                    format!("{} applied and verified live.", plan.title)
                };
                SystemFixOutcome::Applied {
                    message,
                    verified: true,
                    requires_relogin: plan.requires_relogin,
                }
            }
            Err(verify_err) => SystemFixOutcome::Failed {
                step: "Live verification",
                detail: verify_err,
                rolled_back: false,
            },
        },
        Some(126) => SystemFixOutcome::Cancelled,
        Some(127) => SystemFixOutcome::AuthFailed {
            detail: "Polkit authentication failed or no Polkit authentication agent is running. You can copy the command and run it in a terminal instead.".to_owned(),
        },
        Some(42) => {
            let cleaned = sanitize_stderr(&raw_stderr.replace("GSA_ROLLED_BACK", ""));
            SystemFixOutcome::Failed {
                step: "Applying sysctl",
                detail: if cleaned.is_empty() {
                    "sysctl rejected the drop-in configuration.".to_owned()
                } else {
                    cleaned
                },
                rolled_back: true,
            }
        }
        other => {
            let rolled_back = raw_stderr.contains("GSA_ROLLED_BACK");
            let cleaned = sanitize_stderr(&raw_stderr.replace("GSA_ROLLED_BACK", ""));
            let detail = if cleaned.is_empty() {
                match other {
                    Some(code) => format!("Elevated command exited with status {code}."),
                    None => "Elevated command terminated by signal.".to_owned(),
                }
            } else {
                cleaned
            };
            SystemFixOutcome::Failed {
                step: "Writing system configuration",
                detail,
                rolled_back,
            }
        }
    }
}

fn verify_live_applied(plan: &SystemFixPlan) -> Result<(), String> {
    match plan.kind {
        SystemFixKind::VmMaxMapCount => {
            let text = std::fs::read_to_string("/proc/sys/vm/max_map_count")
                .map_err(|e| format!("Could not re-read /proc/sys/vm/max_map_count: {e}"))?;
            let val: u64 = text.trim().parse().map_err(|_| {
                "Kernel returned a non-numeric value for /proc/sys/vm/max_map_count.".to_owned()
            })?;
            if val >= 1_048_576 {
                Ok(())
            } else {
                Err(format!(
                    "Drop-in was written, but the live kernel still reports vm.max_map_count = {val} (expected at least 1048576)."
                ))
            }
        }
        SystemFixKind::SplitLockMitigate => {
            let text =
                std::fs::read_to_string("/proc/sys/kernel/split_lock_mitigate").map_err(|e| {
                    format!("Could not re-read /proc/sys/kernel/split_lock_mitigate: {e}")
                })?;
            let val: u32 = text.trim().parse().map_err(|_| {
                "Kernel returned a non-numeric value for /proc/sys/kernel/split_lock_mitigate."
                    .to_owned()
            })?;
            if val == 0 {
                Ok(())
            } else {
                Err(format!(
                    "Drop-in was written, but the live kernel still reports kernel.split_lock_mitigate = {val} (expected 0)."
                ))
            }
        }
        SystemFixKind::RlimitNofile => {
            for f in &plan.files {
                let text = std::fs::read_to_string(f.path)
                    .map_err(|e| format!("Could not verify written drop-in {}: {e}", f.path))?;
                if !text.contains("524288") {
                    return Err(format!(
                        "Drop-in {} did not contain the expected 524288 limit.",
                        f.path
                    ));
                }
            }
            Ok(())
        }
    }
}

/// Present the confirmation warning dialog before invoking `pkexec` for a system fix.
pub(super) fn present_apply_dialog(
    parent: &impl IsA<gtk::Widget>,
    plan: SystemFixPlan,
    env: HostSystemEnv,
    on_applied: Option<std::rc::Rc<dyn Fn(bool)>>,
) {
    let dialog = adw::Dialog::builder()
        .title("Apply system setting as administrator")
        .content_width(560)
        .width_request(320)
        .build();
    dialog.set_widget_name("system-fix-confirm-dialog");

    let header = adw::HeaderBar::new();
    header.set_show_end_title_buttons(true);

    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.set_margin_top(16);
    body.set_margin_bottom(16);
    body.set_margin_start(18);
    body.set_margin_end(18);

    body.append(&super::heading(plan.title, "title-3", 2));
    body.append(&label(plan.why_manual, "body"));

    let timing_note = if plan.requires_relogin {
        "Writes a dedicated drop-in file under /etc/. Existing system files are not modified. You will need to log out and back in (or reboot) for the new limit to take effect."
    } else {
        "Writes a dedicated drop-in file under /etc/sysctl.d/ and applies it live. Existing system files are not modified, and if sysctl rejects the value the drop-in is automatically deleted."
    };
    let warn_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
    warn_box.add_css_class("gsa-notice-banner");
    warn_box.add_css_class("warning");
    warn_box.append(&label(
        "Administrator password required (Polkit / pkexec)",
        "heading",
    ));
    warn_box.append(&label(timing_note, "body"));
    body.append(&warn_box);

    if !plan.files.is_empty() {
        let mut preview_text = String::new();
        for (idx, f) in plan.files.iter().enumerate() {
            if idx > 0 {
                preview_text.push('\n');
            }
            preview_text.push_str(f.path);
            preview_text.push('\n');
            for line in f.contents.lines() {
                preview_text.push_str("  ");
                preview_text.push_str(line);
                preview_text.push('\n');
            }
        }
        body.append(&preview_block(
            "Exact drop-in file(s) to write",
            preview_text.trim_end(),
        ));
    }

    body.append(&preview_block(
        "Undo / restore distro default",
        &plan.undo_command,
    ));

    let btn_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    btn_row.set_margin_top(6);

    let copy_btn = gtk::Button::with_label(plan.copy_label);
    copy_btn.set_widget_name("system-fix-dialog-copy");
    copy_btn.add_css_class("flat");
    copy_btn.set_tooltip_text(Some("Copy the terminal command to apply this manually"));
    {
        let cmd_text = plan.copy_command.clone();
        copy_btn.connect_clicked(move |btn| {
            btn.clipboard().set_text(&cmd_text);
            btn.set_label("Copied");
        });
    }
    btn_row.append(&copy_btn);

    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    btn_row.append(&spacer);

    let cancel_btn = gtk::Button::with_label("Cancel");
    cancel_btn.set_widget_name("system-fix-dialog-cancel");
    {
        let dlg = dialog.downgrade();
        cancel_btn.connect_clicked(move |_| {
            if let Some(d) = dlg.upgrade() {
                d.close();
            }
        });
    }
    btn_row.append(&cancel_btn);

    let confirm_btn = gtk::Button::with_label("Apply as admin…");
    confirm_btn.set_widget_name("system-fix-dialog-confirm");
    confirm_btn.add_css_class("suggested-action");
    let host_weak = parent.as_ref().downgrade();
    let dlg_weak = dialog.downgrade();
    let cancel_weak = cancel_btn.downgrade();
    confirm_btn.connect_clicked(move |btn| {
        btn.set_sensitive(false);
        btn.set_label("Applying…");
        if let Some(c) = cancel_weak.upgrade() {
            c.set_sensitive(false);
        }
        let plan_bg = plan.clone();
        let env_bg = env.clone();
        let plan_ui = plan.clone();
        let btn_weak = btn.downgrade();
        let dlg_w = dlg_weak.clone();
        let host_w = host_weak.clone();
        let cb = on_applied.clone();
        gtk::glib::MainContext::default().spawn_local(async move {
            let outcome = gtk::gio::spawn_blocking(move || execute_apply(&plan_bg, &env_bg))
                .await
                .unwrap_or_else(|_| SystemFixOutcome::Failed {
                    step: "Background worker",
                    detail: "Background administrator task failed unexpectedly.".to_owned(),
                    rolled_back: false,
                });
            if let Some(d) = dlg_w.upgrade() {
                d.close();
            }
            if let Some(b) = btn_weak.upgrade() {
                b.set_sensitive(true);
            }
            let Some(host) = host_w.upgrade() else {
                return;
            };
            match outcome {
                SystemFixOutcome::Applied { message, .. } => {
                    show_toast(&host, &message);
                    if let Some(on_ok) = &cb {
                        on_ok(plan_ui.applies_immediately);
                    }
                }
                SystemFixOutcome::Cancelled => {
                    show_toast(&host, "Cancelled — no system files were changed.");
                }
                SystemFixOutcome::AuthFailed { detail } => {
                    present_error_dialog(
                        &host,
                        "Administrator authentication failed",
                        "Polkit authentication",
                        &detail,
                        false,
                        &plan_ui,
                    );
                }
                SystemFixOutcome::Failed {
                    step,
                    detail,
                    rolled_back,
                } => {
                    present_error_dialog(
                        &host,
                        "Could not apply system setting",
                        step,
                        &detail,
                        rolled_back,
                        &plan_ui,
                    );
                }
            }
        });
    });
    btn_row.append(&confirm_btn);
    body.append(&btn_row);

    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .propagate_natural_height(true)
        .max_content_height(640)
        .child(&body)
        .build();

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&scroll));
    dialog.set_child(Some(&toolbar));
    dialog.set_focus(Some(&cancel_btn));
    dialog.present(Some(parent));
}

fn present_error_dialog(
    parent: &impl IsA<gtk::Widget>,
    heading_text: &str,
    step: &str,
    detail: &str,
    rolled_back: bool,
    plan: &SystemFixPlan,
) {
    let mut body = format!("Step: {step}\n\n{detail}");
    if rolled_back {
        body.push_str(
            "\n\nSafety rollback: the temporary drop-in file was automatically removed, so your system configuration is unchanged.",
        );
    }
    let alert = adw::AlertDialog::builder()
        .heading(heading_text)
        .body(&body)
        .build();
    alert.set_widget_name("system-fix-error-dialog");
    alert.add_responses(&[("copy", plan.copy_label), ("close", "Close")]);
    alert.set_default_response(Some("close"));
    alert.set_close_response("close");
    alert.set_response_appearance("copy", adw::ResponseAppearance::Suggested);
    let cmd = plan.copy_command.clone();
    let host = parent.as_ref().downgrade();
    alert.connect_response(Some("copy"), move |_, _| {
        if let Some(w) = host.upgrade() {
            w.clipboard().set_text(&cmd);
            show_toast(&w, "Copied terminal command");
        }
    });
    alert.present(Some(parent));
}

fn preview_block(title: &str, code: &str) -> gtk::Box {
    let wrap = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let cap = label(title, "caption-heading");
    cap.add_css_class("dim-label");
    wrap.append(&cap);
    let box_frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
    box_frame.add_css_class("card");
    box_frame.add_css_class("gsa-command-box");
    let text = label(code, "monospace");
    text.set_selectable(true);
    text.set_can_focus(false);
    text.set_wrap(true);
    text.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    text.set_margin_top(10);
    text.set_margin_bottom(10);
    text.set_margin_start(12);
    text.set_margin_end(12);
    box_frame.append(&text);
    wrap.append(&box_frame);
    wrap
}

fn find_host_binary(name: &str, fallbacks: &[&str]) -> Option<PathBuf> {
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join(name);
            if is_executable_file(&candidate) {
                return Some(candidate);
            }
        }
    }
    fallbacks
        .iter()
        .map(PathBuf::from)
        .find(|p| is_executable_file(p))
}

fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && (m.permissions().mode() & 0o111 != 0))
}

fn escape_for_printf(contents: &str) -> String {
    contents
        .replace('\\', "\\\\")
        .replace('\'', "'\\''")
        .replace('%', "%%")
        .replace('\n', "\\n")
}

fn sanitize_stderr(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c == '\n' || c == '\t' || (!c.is_control()) {
                c
            } else {
                ' '
            }
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.len() <= 600 {
        trimmed.to_owned()
    } else {
        let mut end = 600;
        while !trimmed.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}…", &trimmed[..end])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn systemd_host(is_steamos: bool) -> HostSystemEnv {
        HostSystemEnv {
            is_flatpak: false,
            is_nixos: false,
            is_steamos,
            has_systemd: true,
            has_limits_d: true,
            pkexec_path: Some(PathBuf::from("/usr/bin/pkexec")),
            sysctl_path: Some(PathBuf::from("/usr/sbin/sysctl")),
            has_vm_max_map_count_knob: true,
            has_split_lock_knob: true,
        }
    }

    #[test]
    fn sysctl_plans_use_dedicated_dropins_and_respect_distro_guards() {
        let env = systemd_host(false);
        let vm = build_plan(SystemFixKind::VmMaxMapCount, &env);
        assert_eq!(vm.admin_apply, AdminApplyAvailability::Available);
        assert_eq!(vm.backend, FixBackend::Sysctl);
        assert!(vm.applies_immediately && !vm.requires_relogin);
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
        let fp_sl = build_plan(SystemFixKind::SplitLockMitigate, &flatpak);
        assert!(matches!(
            fp_sl.admin_apply,
            AdminApplyAvailability::Unavailable(msg) if msg.contains("Flatpak")
        ));

        let steamos = systemd_host(true);
        let steam_vm = build_plan(SystemFixKind::VmMaxMapCount, &steamos);
        assert!(matches!(
            steam_vm.admin_apply,
            AdminApplyAvailability::Unavailable(msg) if msg.contains("SteamOS")
        ));

        let mut no_knob = env;
        no_knob.has_split_lock_knob = false;
        let sl_missing = build_plan(SystemFixKind::SplitLockMitigate, &no_knob);
        assert!(matches!(
            sl_missing.admin_apply,
            AdminApplyAvailability::Unavailable(msg) if msg.contains("split_lock_mitigate")
        ));
    }

    #[test]
    fn rlimit_plan_selects_systemd_or_pam_limits_safely() {
        let sd = systemd_host(false);
        let plan_sd = build_plan(SystemFixKind::RlimitNofile, &sd);
        assert_eq!(plan_sd.backend, FixBackend::SystemdNofile);
        assert!(plan_sd.requires_relogin && !plan_sd.applies_immediately);
        assert!(
            plan_sd
                .copy_command
                .contains("DefaultLimitNOFILE=1024:524288")
        );
        assert_eq!(plan_sd.files.len(), 2);

        let mut openrc = sd;
        openrc.has_systemd = false;
        let plan_pam = build_plan(SystemFixKind::RlimitNofile, &openrc);
        assert_eq!(plan_pam.backend, FixBackend::PamNofile);
        assert!(plan_pam.copy_command.contains("* hard nofile 524288"));
        assert_eq!(plan_pam.files.len(), 1);
    }

    #[test]
    fn classify_command_output_handles_cancel_auth_rollback_and_verification() {
        let env = systemd_host(false);
        let plan = build_plan(SystemFixKind::VmMaxMapCount, &env);

        assert_eq!(
            classify_command_output(Some(126), "", &plan, |_| Ok(())),
            SystemFixOutcome::Cancelled
        );
        assert!(matches!(
            classify_command_output(Some(127), "No polkit agent", &plan, |_| Ok(())),
            SystemFixOutcome::AuthFailed { .. }
        ));
        assert_eq!(
            classify_command_output(
                Some(42),
                "sysctl: permission denied\nGSA_ROLLED_BACK\n",
                &plan,
                |_| Ok(())
            ),
            SystemFixOutcome::Failed {
                step: "Applying sysctl",
                detail: "sysctl: permission denied".to_owned(),
                rolled_back: true,
            }
        );
        assert!(matches!(
            classify_command_output(Some(0), "", &plan, |_| Err("still 65530".to_owned())),
            SystemFixOutcome::Failed {
                step: "Live verification",
                rolled_back: false,
                ..
            }
        ));
        assert!(matches!(
            classify_command_output(Some(0), "", &plan, |_| Ok(())),
            SystemFixOutcome::Applied {
                verified: true,
                requires_relogin: false,
                ..
            }
        ));
    }

    #[test]
    fn execute_apply_with_fake_pkexec_classifies_cancel_auth_and_rollback_and_blocks_unavailable() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let make_fake_pkexec = |name: &str, body: &str| {
            let p = dir.path().join(name);
            std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700)).unwrap();
            p
        };

        let cancel_bin = make_fake_pkexec("pkexec-cancel", "exit 126");
        let auth_bin = make_fake_pkexec("pkexec-auth", "echo 'No polkit agent' >&2\nexit 127");
        let rollback_bin = make_fake_pkexec(
            "pkexec-rollback",
            "echo 'sysctl: read-only fs' >&2\necho 'GSA_ROLLED_BACK' >&2\nexit 42",
        );
        let trap_marker = dir.path().join("should-not-run");
        let trap_bin = make_fake_pkexec(
            "pkexec-trap",
            &format!("touch '{}' && exit 0", trap_marker.display()),
        );

        let mut env = systemd_host(false);
        env.pkexec_path = Some(cancel_bin);
        let plan = build_plan(SystemFixKind::VmMaxMapCount, &env);
        assert_eq!(execute_apply(&plan, &env), SystemFixOutcome::Cancelled);

        env.pkexec_path = Some(auth_bin);
        assert!(matches!(
            execute_apply(&plan, &env),
            SystemFixOutcome::AuthFailed { .. }
        ));

        env.pkexec_path = Some(rollback_bin);
        assert_eq!(
            execute_apply(&plan, &env),
            SystemFixOutcome::Failed {
                step: "Applying sysctl",
                detail: "sysctl: read-only fs".to_owned(),
                rolled_back: true,
            }
        );

        // Unavailable plan (e.g. Flatpak) must NEVER invoke pkexec.
        let mut flatpak_env = systemd_host(false);
        flatpak_env.is_flatpak = true;
        flatpak_env.pkexec_path = Some(trap_bin);
        let flatpak_plan = build_plan(SystemFixKind::VmMaxMapCount, &flatpak_env);
        assert!(matches!(
            execute_apply(&flatpak_plan, &flatpak_env),
            SystemFixOutcome::Failed {
                step: "Pre-flight check",
                rolled_back: false,
                ..
            }
        ));
        assert!(
            !trap_marker.exists(),
            "Unavailable plan must never invoke pkexec"
        );
    }

    #[test]
    #[ignore = "Requires an isolated GTK display; run explicitly under Xvfb"]
    fn system_fix_confirm_and_error_dialogs_render_copy_and_cancel_cleanly() {
        use crate::desktop::settings_view::SettingsView;
        use crate::desktop::tests::{
            all_labels, button_by_label, descendants, on_gtk_thread, read_clipboard_text,
            rich_steam_report, screenshot, settle, until,
        };
        use crate::desktop::theme::ThemePalette;

        on_gtk_thread(|| {
            let app = adw::Application::builder()
                .application_id("io.github.p1tcode.GameSetupAdvisor.SystemFixTest")
                .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
                .build();
            app.register(None::<&gtk::gio::Cancellable>).unwrap();
            let display = gtk::gdk::Display::default().expect("display");
            let css = gtk::CssProvider::new();
            css.load_from_string(include_str!("style.css"));
            gtk::style_context_add_provider_for_display(
                &display,
                &css,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
            let theme = crate::desktop::theme::ThemeState::new(&display);
            theme.set_color_scheme(adw::ColorScheme::ForceDark);
            theme.set_palette(ThemePalette::default());

            let mut report = rich_steam_report();
            report.system.telemetry = Some(gsa_collect::collection::system::HostTelemetry {
                vm_max_map_count: Some(65_530),
                split_lock_mitigate: Some(1),
                rlimit_nofile: Some(gsa_collect::collection::system::RlimitNofile {
                    soft: Some(1024),
                    hard: Some(4096),
                }),
                ..Default::default()
            });
            report.assessment.advice = Some(gsa_advice::advice::assess(&report, false).unwrap());
            let view = gsa_workspace::ReportView::project(report, gsa_workspace::AttemptToken(1))
                .expect("projected report view");

            let settings = SettingsView::new();
            let assess_btn = gtk::Button::with_label("Assess");
            settings.render_with_recheck(
                &view,
                |_| {},
                Some((std::rc::Rc::new(|_, _| {}), &assess_btn)),
                Some(std::rc::Rc::new(|| {})),
                None,
                None,
                None,
            );

            let overlay = adw::ToastOverlay::new();
            let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
            settings.root.set_vexpand(true);
            root.append(&settings.root);
            overlay.set_child(Some(&root));

            let win = adw::ApplicationWindow::builder()
                .application(&app)
                .default_width(960)
                .default_height(880)
                .content(&overlay)
                .build();
            win.add_css_class("gsa-workspace");
            win.present();
            until(|| win.is_mapped());
            settle();

            let card_labels = all_labels(&settings.root).join("\n");
            assert!(card_labels.contains("System setting · Admin required"));
            assert!(card_labels.contains("vm.max_map_count = 65530"));
            assert!(card_labels.contains("vm.max_map_count = 2147483642"));
            assert!(card_labels.contains("RLIMIT_NOFILE hard = 4096"));
            screenshot(&win, "system-fix-cards.png");

            let env = systemd_host(false);
            let plan = build_plan(SystemFixKind::VmMaxMapCount, &env);
            present_apply_dialog(&root, plan.clone(), env, None);
            until(|| {
                descendants(&win)
                    .into_iter()
                    .any(|w| w.widget_name() == "system-fix-confirm-dialog" && w.is_mapped())
            });
            settle();
            screenshot(&win, "system-fix-confirm-dialog.png");

            let dlg = descendants(&win)
                .into_iter()
                .find(|w| w.widget_name() == "system-fix-confirm-dialog")
                .and_then(|w| w.downcast::<adw::Dialog>().ok())
                .expect("system-fix-confirm-dialog");
            let text = all_labels(&dlg).join("\n");
            assert!(text.contains("Administrator password required"));
            assert!(text.contains(DROPIN_VM_MAX_MAP_COUNT));
            assert!(text.contains("Undo / restore distro default"));

            let copy_btn = descendants(&dlg)
                .into_iter()
                .find(|w| w.widget_name() == "system-fix-dialog-copy")
                .and_then(|w| w.downcast::<gtk::Button>().ok())
                .expect("copy command button");
            copy_btn.emit_clicked();
            settle();
            let clip = read_clipboard_text(&copy_btn).unwrap_or_default();
            assert!(clip.contains(DROPIN_VM_MAX_MAP_COUNT));
            assert!(clip.contains("sysctl -p"));

            button_by_label(&dlg, "Cancel").emit_clicked();
            until(|| !dlg.is_mapped());
            settle();

            // Verify persistent error dialog shows rollback notice
            present_error_dialog(
                &root,
                "Could not apply system setting",
                "Applying sysctl",
                "sysctl: permission denied",
                true,
                &plan,
            );
            until(|| {
                descendants(&win)
                    .into_iter()
                    .any(|w| w.widget_name() == "system-fix-error-dialog" && w.is_mapped())
            });
            settle();
            let err_dlg = descendants(&win)
                .into_iter()
                .find(|w| w.widget_name() == "system-fix-error-dialog")
                .and_then(|w| w.downcast::<adw::AlertDialog>().ok())
                .expect("system-fix-error-dialog");
            assert!(err_dlg.body().contains("Safety rollback"));
            assert!(err_dlg.body().contains("sysctl: permission denied"));
            err_dlg.close();
            until(|| !err_dlg.is_mapped());

            theme.set_color_scheme(adw::ColorScheme::Default);
            win.close();
            settle();
        });
    }
}
