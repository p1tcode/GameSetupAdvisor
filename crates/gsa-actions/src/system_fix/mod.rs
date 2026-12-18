//! Distro-aware manual system-setting commands and opt-in `pkexec` administrator drop-in flow.
//!
//! Only a closed, compile-time allowlist of reversible OS drop-in files is supported:
//! - `cpu.vm_max_map_count` (`/etc/sysctl.d/99-gamesetupadvisor-vm-max-map-count.conf`)
//! - `cpu.split_lock_mitigate` (`/etc/sysctl.d/99-gamesetupadvisor-split-lock.conf`)
//! - `cpu.rlimit_nofile` (`/etc/systemd/{system,user}.conf.d/99-gamesetupadvisor-nofile.conf` or
//!   `/etc/security/limits.d/99-gamesetupadvisor-nofile.conf`)
//!
//! Elevation is NEVER invoked automatically during discovery or assessment.

mod exec;
mod plan;

pub use exec::{SystemFixOutcome, execute_apply, execute_plan};
pub use plan::{
    AdminApplyAvailability, ApplyTiming, DROPIN_PAM_NOFILE, DROPIN_SPLIT_LOCK,
    DROPIN_SYSTEMD_SYSTEM_NOFILE, DROPIN_SYSTEMD_USER_NOFILE, DROPIN_VM_MAX_MAP_COUNT, DropInFile,
    FixBackend, HostSystemEnv, SystemFixKind, SystemFixPlan, build_plan,
};
