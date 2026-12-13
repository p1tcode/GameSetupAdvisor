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

mod dialog;
mod exec;
mod plan;

pub(super) use dialog::present_apply_dialog;
pub(super) use plan::{AdminApplyAvailability, HostSystemEnv, SystemFixKind, build_plan};
