//! Unified monotonic request tokens and staleness guards for async UI refreshes.

use std::cell::Cell;
use std::rc::Rc;

use gtk::{gio, glib};

#[derive(Clone, Default)]
pub(super) struct RequestGate(Rc<Cell<u64>>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RequestToken(u64);

impl RequestGate {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn issue(&self) -> RequestToken {
        let next = self.0.get().wrapping_add(1);
        self.0.set(next);
        RequestToken(next)
    }

    pub(super) fn invalidate(&self) {
        let _ = self.issue();
    }

    pub(super) fn is_current(&self, token: RequestToken) -> bool {
        self.0.get() == token.0
    }
}

pub(super) fn spawn_gated<T, F, C>(gate: &RequestGate, work: F, on_current: C)
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
    C: FnOnce(T) + 'static,
{
    let token = gate.issue();
    let gate = gate.clone();
    glib::MainContext::default().spawn_local(async move {
        let Ok(val) = gio::spawn_blocking(work).await else {
            return;
        };
        if !gate.is_current(token) {
            return;
        }
        on_current(val);
    });
}

pub(super) fn spawn_gated_result<T, F, C>(gate: &RequestGate, work: F, on_current: C)
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
    C: FnOnce(Result<T, String>) + 'static,
{
    let token = gate.issue();
    let gate = gate.clone();
    glib::MainContext::default().spawn_local(async move {
        let res = gio::spawn_blocking(work)
            .await
            .unwrap_or_else(|_| Err("Background task failed unexpectedly.".to_owned()));
        if !gate.is_current(token) {
            return;
        }
        on_current(res);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_gate_issues_monotonic_tokens_and_invalidates_prior_tokens() {
        let gate = RequestGate::new();
        let t1 = gate.issue();
        assert!(gate.is_current(t1));

        let t2 = gate.issue();
        assert_ne!(t1, t2);
        assert!(!gate.is_current(t1));
        assert!(gate.is_current(t2));

        let t3 = gate.issue();
        assert!(!gate.is_current(t1));
        assert!(!gate.is_current(t2));
        assert!(gate.is_current(t3));
    }

    #[test]
    fn invalidate_rejects_all_outstanding_tokens() {
        let gate = RequestGate::new();
        let t1 = gate.issue();
        let t2 = gate.issue();
        assert!(gate.is_current(t2));

        gate.invalidate();
        assert!(!gate.is_current(t1));
        assert!(!gate.is_current(t2));

        let t3 = gate.issue();
        assert!(gate.is_current(t3));
    }
}
