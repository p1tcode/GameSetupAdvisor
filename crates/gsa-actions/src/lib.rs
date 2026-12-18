//! Opt-in, guarded, user-triggered write-side actions for GameSetupAdvisor.
//!
//! Owns launcher `gsa-run` patching (`launcher_setup`), mod quarantine/disable/restore
//! (`remediation`), privileged OS drop-in plans & `pkexec` execution (`system_fix`), and
//! bounded `MangoHud.conf` / `bgmod.conf` `fps_limit` conflict cleanup (`pacing_cleanup`).

#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

pub mod launcher_setup;
pub mod pacing_cleanup;
pub mod remediation;
pub mod system_fix;
