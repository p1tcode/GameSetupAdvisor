//! GTK4/Adwaita confirmation and error dialogs for [`gsa_actions::system_fix`].
//!
//! Elevation is NEVER invoked automatically during discovery, assessment, or CLI flows; it only
//! runs after an explicit user click and confirmation warning dialog in the desktop UI.

mod dialog;

pub(super) use dialog::present_apply_dialog;
pub(super) use gsa_actions::system_fix::{
    AdminApplyAvailability, HostSystemEnv, SystemFixKind, build_plan,
};
