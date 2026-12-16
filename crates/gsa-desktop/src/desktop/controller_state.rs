//! Explicit pure-Rust navigation and close-guard state machines for `DesktopController`.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum WorkspaceNavState {
    #[default]
    Idle,
    Popping {
        pending_push: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NavPushAction {
    AlreadyVisible,
    PushNow,
    Deferred,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NavPopOutcome {
    PushDeferred,
    ReturnToLibrary,
}

impl WorkspaceNavState {
    pub(super) fn begin_hiding(&mut self) {
        *self = match *self {
            Self::Idle => Self::Popping {
                pending_push: false,
            },
            Self::Popping { pending_push } => Self::Popping { pending_push },
        };
    }

    pub(super) fn finish_showing(&mut self) {
        *self = Self::Idle;
    }

    pub(super) fn request_push(
        &mut self,
        on_workspace: bool,
        page_in_stack: bool,
    ) -> NavPushAction {
        if matches!(*self, Self::Popping { .. }) || (!on_workspace && page_in_stack) {
            *self = Self::Popping { pending_push: true };
            return NavPushAction::Deferred;
        }
        *self = Self::Idle;
        if on_workspace {
            NavPushAction::AlreadyVisible
        } else {
            NavPushAction::PushNow
        }
    }

    pub(super) fn on_workspace_popped(&mut self) -> NavPopOutcome {
        let pending = match *self {
            Self::Idle => false,
            Self::Popping { pending_push } => pending_push,
        };
        *self = Self::Idle;
        if pending {
            NavPopOutcome::PushDeferred
        } else {
            NavPopOutcome::ReturnToLibrary
        }
    }

    pub(super) fn is_popping(&self) -> bool {
        matches!(self, Self::Popping { .. })
    }

    #[cfg(test)]
    pub(super) fn has_pending_push(&self) -> bool {
        matches!(self, Self::Popping { pending_push: true })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum CloseGuardState<D> {
    #[default]
    Open,
    ConfirmingDiscard(D),
    ConfirmingQuit(D),
    ForceClosing,
}

impl<D> CloseGuardState<D> {
    pub(super) fn is_force_closing(&self) -> bool {
        matches!(self, Self::ForceClosing)
    }

    pub(super) fn has_active_dialog(&self) -> bool {
        matches!(self, Self::ConfirmingDiscard(_) | Self::ConfirmingQuit(_))
    }

    pub(super) fn begin_discard(&mut self, dialog: D) -> bool {
        if !matches!(self, Self::Open) {
            return false;
        }
        *self = Self::ConfirmingDiscard(dialog);
        true
    }

    pub(super) fn begin_quit(&mut self, dialog: D) -> bool {
        if !matches!(self, Self::Open) {
            return false;
        }
        *self = Self::ConfirmingQuit(dialog);
        true
    }

    pub(super) fn confirm_force_close(&mut self) {
        *self = Self::ForceClosing;
    }

    pub(super) fn on_dialog_closed(&mut self) {
        match self {
            Self::ConfirmingDiscard(_) | Self::ConfirmingQuit(_) => {
                *self = Self::Open;
            }
            Self::Open | Self::ForceClosing => {}
        }
    }

    #[cfg(test)]
    pub(super) fn discard_dialog(&self) -> Option<&D> {
        match self {
            Self::ConfirmingDiscard(d) => Some(d),
            _ => None,
        }
    }

    #[cfg(test)]
    pub(super) fn quit_dialog(&self) -> Option<&D> {
        match self {
            Self::ConfirmingQuit(d) => Some(d),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_nav_state_handles_normal_pop_and_mid_pop_deferred_push() {
        let mut nav = WorkspaceNavState::default();
        assert!(!nav.is_popping());
        assert!(!nav.has_pending_push());

        assert_eq!(nav.request_push(false, false), NavPushAction::PushNow);
        assert_eq!(nav.request_push(true, false), NavPushAction::AlreadyVisible);

        nav.begin_hiding();
        assert!(nav.is_popping());
        assert!(!nav.has_pending_push());
        assert_eq!(nav.on_workspace_popped(), NavPopOutcome::ReturnToLibrary);
        assert!(!nav.is_popping());

        nav.begin_hiding();
        assert_eq!(nav.request_push(false, true), NavPushAction::Deferred);
        assert!(nav.is_popping());
        assert!(nav.has_pending_push());

        nav.begin_hiding();
        assert!(nav.has_pending_push());
        assert_eq!(nav.on_workspace_popped(), NavPopOutcome::PushDeferred);
        assert!(!nav.is_popping());
        assert!(!nav.has_pending_push());

        assert_eq!(nav.request_push(false, true), NavPushAction::Deferred);
        assert!(nav.is_popping());
        assert!(nav.has_pending_push());
        nav.finish_showing();
        assert!(!nav.is_popping());
        assert!(!nav.has_pending_push());
    }

    #[test]
    fn close_guard_state_prevents_stacking_and_preserves_force_closing_on_dialog_closed() {
        let mut guard = CloseGuardState::default();
        assert!(!guard.is_force_closing());
        assert!(!guard.has_active_dialog());

        assert!(guard.begin_quit("q1"));
        assert!(guard.has_active_dialog());
        assert_eq!(guard.quit_dialog(), Some(&"q1"));
        assert_eq!(guard.discard_dialog(), None);

        assert!(!guard.begin_quit("q2"));
        assert!(!guard.begin_discard("d1"));
        assert_eq!(guard.quit_dialog(), Some(&"q1"));

        guard.confirm_force_close();
        assert!(guard.is_force_closing());
        assert!(!guard.has_active_dialog());
        assert_eq!(guard.quit_dialog(), None);

        guard.on_dialog_closed();
        assert!(guard.is_force_closing());
        assert!(!guard.begin_quit("q3"));
        assert!(!guard.begin_discard("d2"));
    }

    #[test]
    fn close_guard_state_transitions_through_keep_and_discard_to_open() {
        let mut guard = CloseGuardState::default();
        guard.on_dialog_closed();
        assert_eq!(guard, CloseGuardState::Open);

        assert!(guard.begin_discard("d1"));
        assert!(guard.has_active_dialog());
        assert_eq!(guard.discard_dialog(), Some(&"d1"));
        assert!(!guard.begin_discard("d2"));
        assert!(!guard.begin_quit("q1"));

        guard.on_dialog_closed();
        assert_eq!(guard, CloseGuardState::Open);
        assert!(!guard.has_active_dialog());

        assert!(guard.begin_quit("q1"));
        assert_eq!(guard.quit_dialog(), Some(&"q1"));
        guard.on_dialog_closed();
        assert_eq!(guard, CloseGuardState::Open);

        assert!(guard.begin_discard("d3"));
        assert_eq!(guard.discard_dialog(), Some(&"d3"));
    }
}
