use serde::Serialize;
use std::process::Command;

use super::plan::{
    AdminApplyAvailability, ApplyTiming, FixBackend, HostSystemEnv, SystemFixKind, SystemFixPlan,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum SystemFixOutcome {
    Applied {
        message: String,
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

/// Hardened POSIX `/bin/sh` script for sysctl drop-ins.
/// Arguments: `$1` = drop-in path, `$2` = exact file contents.
const SYSCTL_APPLY_SCRIPT: &str = r#"set -eu
PATH=/usr/sbin:/sbin:/usr/bin:/bin
export PATH
echo "GSA_SCRIPT_STARTED" >&2
command -v mktemp >/dev/null 2>&1 || { echo "Required tool mktemp is missing." >&2; exit 44; }
command -v sysctl >/dev/null 2>&1 || { echo "Required tool sysctl is missing." >&2; exit 44; }
umask 022
mkdir -p /etc/sysctl.d
tmp=$(mktemp /etc/sysctl.d/.99-gamesetupadvisor.XXXXXX)
bak=""
keep_bak=0
trap 'rm -f "$tmp"; if [ "$keep_bak" -eq 0 ] && [ -n "$bak" ]; then rm -f "$bak"; fi' EXIT
if [ -f "$1" ]; then
    bak=$(mktemp /etc/sysctl.d/.99-gamesetupadvisor.bak.XXXXXX)
    cp -p "$1" "$bak"
fi
printf '%s' "$2" > "$tmp"
chmod 0644 "$tmp"
mv -f "$tmp" "$1"
if ! sysctl -p "$1"; then
    if [ -n "$bak" ] && [ -f "$bak" ]; then
        keep_bak=1
        if mv -f "$bak" "$1"; then
            keep_bak=0
            bak=""
            sysctl -p "$1" >/dev/null 2>&1 || true
            echo "GSA_ROLLED_BACK" >&2
        fi
    else
        rm -f "$1"
        echo "GSA_ROLLED_BACK" >&2
    fi
    exit 42
fi"#;

/// Hardened POSIX `/bin/sh` script for two systemd drop-in files.
/// Arguments: `$1` = system.conf.d path, `$2` = user.conf.d path, `$3` = exact file contents.
const SYSTEMD_NOFILE_SCRIPT: &str = r#"set -eu
PATH=/usr/sbin:/sbin:/usr/bin:/bin
export PATH
echo "GSA_SCRIPT_STARTED" >&2
command -v mktemp >/dev/null 2>&1 || { echo "Required tool mktemp is missing." >&2; exit 44; }
umask 022
mkdir -p /etc/systemd/system.conf.d /etc/systemd/user.conf.d
t1=$(mktemp /etc/systemd/system.conf.d/.99-gamesetupadvisor.XXXXXX)
t2=$(mktemp /etc/systemd/user.conf.d/.99-gamesetupadvisor.XXXXXX)
b1=""
keep_bak=0
trap 'rm -f "$t1" "$t2"; if [ "$keep_bak" -eq 0 ] && [ -n "$b1" ]; then rm -f "$b1"; fi' EXIT
if [ -f "$1" ]; then
    b1=$(mktemp /etc/systemd/system.conf.d/.99-gamesetupadvisor.bak.XXXXXX)
    cp -p "$1" "$b1"
fi
printf '%s' "$3" > "$t1"
printf '%s' "$3" > "$t2"
chmod 0644 "$t1" "$t2"
mv -f "$t1" "$1"
if ! mv -f "$t2" "$2"; then
    if [ -n "$b1" ] && [ -f "$b1" ]; then
        keep_bak=1
        if mv -f "$b1" "$1"; then
            keep_bak=0
            b1=""
            echo "GSA_ROLLED_BACK" >&2
        fi
    else
        rm -f "$1"
        echo "GSA_ROLLED_BACK" >&2
    fi
    exit 43
fi"#;

/// Hardened POSIX `/bin/sh` script for PAM limits.d drop-in.
/// Arguments: `$1` = drop-in path, `$2` = exact file contents.
const PAM_NOFILE_SCRIPT: &str = r#"set -eu
PATH=/usr/sbin:/sbin:/usr/bin:/bin
export PATH
echo "GSA_SCRIPT_STARTED" >&2
command -v mktemp >/dev/null 2>&1 || { echo "Required tool mktemp is missing." >&2; exit 44; }
umask 022
mkdir -p /etc/security/limits.d
tmp=$(mktemp /etc/security/limits.d/.99-gamesetupadvisor.XXXXXX)
trap 'rm -f "$tmp"' EXIT
printf '%s' "$2" > "$tmp"
chmod 0644 "$tmp"
mv -f "$tmp" "$1""#;

fn build_elevated_argv(plan: &SystemFixPlan) -> Option<Vec<&'static str>> {
    match plan.backend {
        FixBackend::Sysctl => {
            let file = plan.files.first()?;
            Some(vec![
                "/bin/sh",
                "-c",
                SYSCTL_APPLY_SCRIPT,
                "gsa-system-fix",
                file.path,
                file.contents,
            ])
        }
        FixBackend::SystemdNofile => {
            let [first, second] = plan.files.as_slice() else {
                return None;
            };
            Some(vec![
                "/bin/sh",
                "-c",
                SYSTEMD_NOFILE_SCRIPT,
                "gsa-system-fix",
                first.path,
                second.path,
                first.contents,
            ])
        }
        FixBackend::PamNofile => {
            let file = plan.files.first()?;
            Some(vec![
                "/bin/sh",
                "-c",
                PAM_NOFILE_SCRIPT,
                "gsa-system-fix",
                file.path,
                file.contents,
            ])
        }
        FixBackend::ManualOnly => None,
    }
}

/// Execute an allowlisted system drop-in fix via `pkexec` using live host detection.
pub fn execute_plan(plan: &SystemFixPlan) -> SystemFixOutcome {
    let env = HostSystemEnv::detect();
    execute_apply(plan, &env)
}

/// Execute an allowlisted system drop-in fix via `pkexec` with atomic rollback and live verification.
pub fn execute_apply(plan: &SystemFixPlan, env: &HostSystemEnv) -> SystemFixOutcome {
    tracing::info!(kind = ?plan.kind, backend = ?plan.backend, "system_fix execute_apply");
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
            detail: "pkexec binary is unavailable in trusted system directories.".to_owned(),
            rolled_back: false,
        };
    };
    let Some(argv) = build_elevated_argv(plan) else {
        return SystemFixOutcome::Failed {
            step: "Pre-flight check",
            detail: "Automatic administrator apply is not supported for this system setting."
                .to_owned(),
            rolled_back: false,
        };
    };

    let output = match Command::new(pkexec).args(&argv).output() {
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
                let message = match plan.timing {
                    ApplyTiming::Immediate => format!("{} applied and verified live.", plan.title),
                    ApplyTiming::RequiresReboot => {
                        "Drop-ins saved. Reboot (or run `sudo systemctl daemon-reexec` and log out/back in) for the new open-file limit to take effect.".to_owned()
                    }
                    ApplyTiming::RequiresRelogin => {
                        "Drop-in saved. Log out and back in for the new open-file limit to take effect.".to_owned()
                    }
                };
                SystemFixOutcome::Applied { message }
            }
            Err(verify_err) => SystemFixOutcome::Failed {
                step: "Live verification",
                detail: verify_err,
                rolled_back: false,
            },
        },
        Some(126) if !raw_stderr.contains("GSA_SCRIPT_STARTED") => SystemFixOutcome::Cancelled,
        Some(127) if !raw_stderr.contains("GSA_SCRIPT_STARTED") => {
            let cleaned = sanitize_stderr(raw_stderr);
            let mut detail = "Polkit authentication failed or no Polkit authentication agent is running. You can copy the command and run it in a terminal instead.".to_owned();
            if !cleaned.is_empty() {
                detail.push_str("\n\nDetails: ");
                detail.push_str(&cleaned);
            }
            SystemFixOutcome::AuthFailed { detail }
        }
        Some(44) => {
            let cleaned = sanitize_stderr(
                &raw_stderr
                    .replace("GSA_SCRIPT_STARTED", "")
                    .replace("GSA_ROLLED_BACK", ""),
            );
            SystemFixOutcome::Failed {
                step: "Running system fix",
                detail: if cleaned.is_empty() {
                    "A required system utility was not found.".to_owned()
                } else {
                    cleaned
                },
                rolled_back: false,
            }
        }
        Some(42) => {
            let rolled_back = raw_stderr.contains("GSA_ROLLED_BACK");
            let cleaned = sanitize_stderr(
                &raw_stderr
                    .replace("GSA_SCRIPT_STARTED", "")
                    .replace("GSA_ROLLED_BACK", ""),
            );
            SystemFixOutcome::Failed {
                step: "Applying sysctl",
                detail: if cleaned.is_empty() {
                    "sysctl rejected the drop-in configuration.".to_owned()
                } else {
                    cleaned
                },
                rolled_back,
            }
        }
        Some(43) => {
            let rolled_back = raw_stderr.contains("GSA_ROLLED_BACK");
            let cleaned = sanitize_stderr(
                &raw_stderr
                    .replace("GSA_SCRIPT_STARTED", "")
                    .replace("GSA_ROLLED_BACK", ""),
            );
            SystemFixOutcome::Failed {
                step: "Installing systemd drop-ins",
                detail: if cleaned.is_empty() {
                    "Could not write both systemd drop-in files.".to_owned()
                } else {
                    cleaned
                },
                rolled_back,
            }
        }
        other => {
            let rolled_back = raw_stderr.contains("GSA_ROLLED_BACK");
            let cleaned = sanitize_stderr(
                &raw_stderr
                    .replace("GSA_SCRIPT_STARTED", "")
                    .replace("GSA_ROLLED_BACK", ""),
            );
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

fn sanitize_stderr(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c == '\n' || c == '\t' || !c.is_control() {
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
    use super::super::plan::{
        DROPIN_PAM_NOFILE, DROPIN_SYSTEMD_SYSTEM_NOFILE, DROPIN_SYSTEMD_USER_NOFILE,
        DROPIN_VM_MAX_MAP_COUNT, build_plan, test_helpers::systemd_host,
    };
    use super::*;

    #[test]
    fn elevated_argv_drives_execution_from_plan_files_without_untrusted_paths() {
        let env = systemd_host(false);
        let vm = build_plan(SystemFixKind::VmMaxMapCount, &env);
        let argv = build_elevated_argv(&vm).expect("sysctl argv");
        assert_eq!(argv[0], "/bin/sh");
        assert_eq!(argv[1], "-c");
        assert!(argv[2].contains("PATH=/usr/sbin:/sbin:/usr/bin:/bin"));
        assert!(argv[2].contains("mktemp"));
        assert!(argv[2].contains("umask 022"));
        assert_eq!(argv[4], DROPIN_VM_MAX_MAP_COUNT);
        assert_eq!(argv[5], vm.files[0].contents);

        let sd = build_plan(SystemFixKind::RlimitNofile, &env);
        let sd_argv = build_elevated_argv(&sd).expect("systemd argv");
        assert_eq!(sd_argv[4], DROPIN_SYSTEMD_SYSTEM_NOFILE);
        assert_eq!(sd_argv[5], DROPIN_SYSTEMD_USER_NOFILE);
        assert_eq!(sd_argv[6], sd.files[0].contents);

        let mut pam_env = env;
        pam_env.has_systemd = false;
        let pam = build_plan(SystemFixKind::RlimitNofile, &pam_env);
        let pam_argv = build_elevated_argv(&pam).expect("pam argv");
        assert_eq!(pam_argv[4], DROPIN_PAM_NOFILE);
        assert_eq!(pam_argv[5], pam.files[0].contents);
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
            SystemFixOutcome::AuthFailed { ref detail } if detail.contains("No polkit agent")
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
        assert_eq!(
            classify_command_output(Some(43), "mv: read-only\nGSA_ROLLED_BACK\n", &plan, |_| Ok(
                ()
            )),
            SystemFixOutcome::Failed {
                step: "Installing systemd drop-ins",
                detail: "mv: read-only".to_owned(),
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
            SystemFixOutcome::Applied { ref message } if message.contains("verified live")
        ));

        let sd_plan = build_plan(SystemFixKind::RlimitNofile, &env);
        assert!(matches!(
            classify_command_output(Some(0), "", &sd_plan, |_| Ok(())),
            SystemFixOutcome::Applied { ref message } if message.contains("Reboot")
        ));
    }

    #[test]
    fn execute_apply_with_fake_pkexec_verifies_argv_outcomes_and_blocks_unavailable() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let argv_dump = dir.path().join("argv.txt");
        let make_fake_pkexec = |name: &str, body: &str| {
            let p = dir.path().join(name);
            std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700)).unwrap();
            p
        };

        let cancel_bin = make_fake_pkexec(
            "pkexec-cancel",
            &format!(
                "printf '%s\\n' \"$@\" > '{}'\nexit 126",
                argv_dump.display()
            ),
        );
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
        let dumped = std::fs::read_to_string(&argv_dump).unwrap();
        assert!(dumped.contains(DROPIN_VM_MAX_MAP_COUNT));
        assert!(dumped.contains("vm.max_map_count = 2147483642"));

        env.pkexec_path = Some(auth_bin);
        assert!(matches!(
            execute_apply(&plan, &env),
            SystemFixOutcome::AuthFailed { ref detail } if detail.contains("No polkit agent")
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

        let no_rollback_42 = make_fake_pkexec(
            "pkexec-no-rollback-42",
            "echo 'GSA_SCRIPT_STARTED' >&2\necho 'mv backup failed' >&2\nexit 42",
        );
        env.pkexec_path = Some(no_rollback_42);
        assert_eq!(
            execute_apply(&plan, &env),
            SystemFixOutcome::Failed {
                step: "Applying sysctl",
                detail: "mv backup failed".to_owned(),
                rolled_back: false,
            }
        );

        let no_rollback_43 = make_fake_pkexec(
            "pkexec-no-rollback-43",
            "echo 'GSA_SCRIPT_STARTED' >&2\necho 'systemd restore failed' >&2\nexit 43",
        );
        env.pkexec_path = Some(no_rollback_43);
        assert_eq!(
            execute_apply(&plan, &env),
            SystemFixOutcome::Failed {
                step: "Installing systemd drop-ins",
                detail: "systemd restore failed".to_owned(),
                rolled_back: false,
            }
        );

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
}
