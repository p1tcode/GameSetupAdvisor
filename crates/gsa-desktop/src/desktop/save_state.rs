//! Shared coalesced save-state machine and bounded private JSON helpers.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use gtk::glib;
use gtk::prelude::*;
use serde::{Serialize, de::DeserializeOwned};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SaveFlightState {
    Idle,
    InFlight { active_seq: u64, dirty: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SaveDispatch {
    Start { seq: u64 },
    CoalescedDirty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SaveCompletion {
    Idle,
    Retrigger,
    StaleIgnored,
}

pub(super) struct SaveCoordinator {
    state: Cell<SaveFlightState>,
    seq: Cell<u64>,
    write_lock: Arc<Mutex<u64>>,
}

impl SaveCoordinator {
    pub(super) fn new() -> Self {
        Self {
            state: Cell::new(SaveFlightState::Idle),
            seq: Cell::new(0),
            write_lock: Arc::new(Mutex::new(0)),
        }
    }

    pub(super) fn request_save(&self) -> SaveDispatch {
        match self.state.get() {
            SaveFlightState::Idle => {
                let seq = self.seq.get().wrapping_add(1);
                self.seq.set(seq);
                self.state.set(SaveFlightState::InFlight {
                    active_seq: seq,
                    dirty: false,
                });
                SaveDispatch::Start { seq }
            }
            SaveFlightState::InFlight { active_seq, .. } => {
                self.state.set(SaveFlightState::InFlight {
                    active_seq,
                    dirty: true,
                });
                SaveDispatch::CoalescedDirty
            }
        }
    }

    pub(super) fn complete_save(&self, seq: u64) -> SaveCompletion {
        match self.state.get() {
            SaveFlightState::Idle => SaveCompletion::StaleIgnored,
            SaveFlightState::InFlight { active_seq, .. } if seq != active_seq => {
                SaveCompletion::StaleIgnored
            }
            SaveFlightState::InFlight { dirty: true, .. } => {
                self.state.set(SaveFlightState::Idle);
                SaveCompletion::Retrigger
            }
            SaveFlightState::InFlight { dirty: false, .. } => {
                self.state.set(SaveFlightState::Idle);
                SaveCompletion::Idle
            }
        }
    }

    pub(super) fn try_write_sequenced<F: FnOnce() -> Result<(), String>>(
        write_lock: &Mutex<u64>,
        seq: u64,
        write_fn: F,
    ) -> Result<(), String> {
        let mut last = write_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if seq <= *last {
            return Ok(());
        }
        *last = seq;
        write_fn()
    }

    pub(super) fn begin_flush(&self) -> Option<u64> {
        if !matches!(self.state.get(), SaveFlightState::InFlight { .. }) {
            return None;
        }
        let seq = self.seq.get().wrapping_add(1);
        self.seq.set(seq);
        self.state.set(SaveFlightState::Idle);
        Some(seq)
    }

    #[cfg(test)]
    pub(super) fn state(&self) -> SaveFlightState {
        self.state.get()
    }

    #[cfg(test)]
    pub(super) fn is_in_flight(&self) -> bool {
        matches!(self.state.get(), SaveFlightState::InFlight { .. })
    }

    pub(super) fn write_lock(&self) -> &Arc<Mutex<u64>> {
        &self.write_lock
    }
}

pub(super) type SaveWriter<T> = fn(&T, &Path) -> Result<(), String>;

pub(super) struct CoalescedSaver<T: Clone + Send + 'static> {
    coord: SaveCoordinator,
    data: Rc<RefCell<T>>,
    path: Option<PathBuf>,
    write_fn: SaveWriter<T>,
    error_toast: &'static str,
    warn_context: &'static str,
}

impl<T: Clone + Send + 'static> CoalescedSaver<T> {
    pub(super) fn new(
        data: Rc<RefCell<T>>,
        path: Option<PathBuf>,
        write_fn: SaveWriter<T>,
        error_toast: &'static str,
        warn_context: &'static str,
    ) -> Rc<Self> {
        Rc::new(Self {
            coord: SaveCoordinator::new(),
            data,
            path,
            write_fn,
            error_toast,
            warn_context,
        })
    }

    pub(super) fn trigger(self: &Rc<Self>, anchor: &impl IsA<gtk::Widget>) {
        self.trigger_with_weak_anchor(anchor.upcast_ref::<gtk::Widget>().downgrade());
    }

    fn trigger_with_weak_anchor(self: &Rc<Self>, anchor_w: glib::WeakRef<gtk::Widget>) {
        let Some(path) = self.path.clone() else {
            return;
        };
        let SaveDispatch::Start { seq } = self.coord.request_save() else {
            return;
        };
        let write_lock = self.coord.write_lock.clone();
        let snapshot = self.data.borrow().clone();
        let write_fn = self.write_fn;
        let saver_w = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let save_res = gtk::gio::spawn_blocking(move || {
                SaveCoordinator::try_write_sequenced(&write_lock, seq, || {
                    (write_fn)(&snapshot, &path)
                })
            })
            .await;
            let failed = !matches!(save_res, Ok(Ok(())));
            let Some(saver) = saver_w.upgrade() else {
                return;
            };
            let completion = saver.coord.complete_save(seq);
            if completion == SaveCompletion::StaleIgnored {
                return;
            }
            if failed && let Some(anchor) = anchor_w.upgrade() {
                super::show_toast(&anchor, saver.error_toast);
            }
            if completion == SaveCompletion::Retrigger {
                saver.trigger_with_weak_anchor(anchor_w);
            }
        });
    }

    pub(super) fn flush(&self) {
        let Some(path) = self.path.as_ref() else {
            return;
        };
        let Some(seq) = self.coord.begin_flush() else {
            return;
        };
        let snapshot = self.data.borrow().clone();
        if let Err(err) = SaveCoordinator::try_write_sequenced(&self.coord.write_lock, seq, || {
            (self.write_fn)(&snapshot, path)
        }) {
            tracing::warn!(%err, "{}", self.warn_context);
        }
    }
}

pub(super) fn load_bounded_json<T: DeserializeOwned + Default>(path: &Path, max_bytes: u64) -> T {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return T::default();
    };
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > max_bytes {
        return T::default();
    }
    let Ok(raw) = std::fs::read_to_string(path) else {
        return T::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub(super) fn save_private_json<T: Serialize>(
    path: &Path,
    value: &T,
    label: &str,
) -> Result<(), String> {
    let body = serde_json::to_string_pretty(value)
        .map_err(|e| format!("Could not serialize {label}: {e}"))?;
    gsa_storage::atomic::write_private_file(path, body.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default)]
    struct SamplePayload {
        value: String,
    }

    #[test]
    fn coalesced_save_transitions_idle_inflight_dirty_and_retrigger() {
        let coord = SaveCoordinator::new();
        assert_eq!(coord.state(), SaveFlightState::Idle);

        assert_eq!(coord.request_save(), SaveDispatch::Start { seq: 1 });
        assert_eq!(
            coord.state(),
            SaveFlightState::InFlight {
                active_seq: 1,
                dirty: false
            }
        );

        assert_eq!(coord.request_save(), SaveDispatch::CoalescedDirty);
        assert_eq!(
            coord.state(),
            SaveFlightState::InFlight {
                active_seq: 1,
                dirty: true
            }
        );

        assert_eq!(coord.request_save(), SaveDispatch::CoalescedDirty);
        assert_eq!(
            coord.state(),
            SaveFlightState::InFlight {
                active_seq: 1,
                dirty: true
            }
        );

        assert_eq!(coord.complete_save(1), SaveCompletion::Retrigger);
        assert_eq!(coord.state(), SaveFlightState::Idle);

        assert_eq!(coord.request_save(), SaveDispatch::Start { seq: 2 });
        assert_eq!(
            coord.state(),
            SaveFlightState::InFlight {
                active_seq: 2,
                dirty: false
            }
        );

        assert_eq!(coord.complete_save(2), SaveCompletion::Idle);
        assert_eq!(coord.state(), SaveFlightState::Idle);
    }

    #[test]
    fn stale_completion_seq_is_ignored_after_flush_or_newer_save() {
        let coord = SaveCoordinator::new();
        assert_eq!(coord.request_save(), SaveDispatch::Start { seq: 1 });
        assert_eq!(coord.begin_flush(), Some(2));
        assert_eq!(coord.state(), SaveFlightState::Idle);

        assert_eq!(coord.complete_save(1), SaveCompletion::StaleIgnored);
        assert_eq!(coord.state(), SaveFlightState::Idle);

        assert_eq!(coord.request_save(), SaveDispatch::Start { seq: 3 });
        assert_eq!(
            coord.state(),
            SaveFlightState::InFlight {
                active_seq: 3,
                dirty: false
            }
        );

        assert_eq!(coord.complete_save(1), SaveCompletion::StaleIgnored);
        assert_eq!(coord.complete_save(2), SaveCompletion::StaleIgnored);
        assert_eq!(
            coord.state(),
            SaveFlightState::InFlight {
                active_seq: 3,
                dirty: false
            }
        );

        assert_eq!(coord.complete_save(3), SaveCompletion::Idle);
        assert_eq!(coord.state(), SaveFlightState::Idle);
    }

    #[test]
    fn sequenced_write_skips_stale_seq_and_flush_supersedes_inflight() {
        let coord = SaveCoordinator::new();
        assert_eq!(coord.begin_flush(), None);

        assert_eq!(coord.request_save(), SaveDispatch::Start { seq: 1 });
        assert_eq!(coord.request_save(), SaveDispatch::CoalescedDirty);
        let flush_seq = coord.begin_flush().expect("in-flight save must flush");
        assert_eq!(flush_seq, 2);
        assert_eq!(coord.state(), SaveFlightState::Idle);

        let mut writes = Vec::new();
        assert_eq!(
            SaveCoordinator::try_write_sequenced(coord.write_lock(), flush_seq, || {
                writes.push("flush-2");
                Ok(())
            }),
            Ok(())
        );
        assert_eq!(
            SaveCoordinator::try_write_sequenced(coord.write_lock(), 1, || {
                writes.push("stale-1");
                Ok(())
            }),
            Ok(())
        );
        assert_eq!(writes, vec!["flush-2"]);

        assert_eq!(coord.request_save(), SaveDispatch::Start { seq: 3 });
        assert_eq!(
            SaveCoordinator::try_write_sequenced(coord.write_lock(), 3, || {
                writes.push("newer-3");
                Ok(())
            }),
            Ok(())
        );
        assert_eq!(writes, vec!["flush-2", "newer-3"]);
    }

    #[test]
    fn failed_save_returns_to_idle_and_allows_subsequent_save() {
        let coord = SaveCoordinator::new();
        assert_eq!(coord.request_save(), SaveDispatch::Start { seq: 1 });

        let err = SaveCoordinator::try_write_sequenced(coord.write_lock(), 1, || {
            Err("disk full".to_owned())
        })
        .expect_err("write failure should propagate");
        assert_eq!(err, "disk full");

        assert_eq!(coord.complete_save(1), SaveCompletion::Idle);
        assert_eq!(coord.state(), SaveFlightState::Idle);

        assert_eq!(coord.request_save(), SaveDispatch::Start { seq: 2 });
        let mut ran_second = false;
        assert_eq!(
            SaveCoordinator::try_write_sequenced(coord.write_lock(), 2, || {
                ran_second = true;
                Ok(())
            }),
            Ok(())
        );
        assert!(ran_second);
        assert_eq!(coord.complete_save(2), SaveCompletion::Idle);
        assert_eq!(coord.state(), SaveFlightState::Idle);
    }

    #[test]
    fn load_bounded_json_rejects_symlinks_oversized_and_invalid_json() {
        let dir = tempfile::tempdir().unwrap();

        let missing = dir.path().join("missing.json");
        assert_eq!(
            load_bounded_json::<SamplePayload>(&missing, 1024),
            SamplePayload::default()
        );

        let valid = dir.path().join("valid.json");
        let expected = SamplePayload {
            value: "ok".to_owned(),
        };
        save_private_json(&valid, &expected, "sample").unwrap();
        assert_eq!(load_bounded_json::<SamplePayload>(&valid, 1024), expected);

        let link = dir.path().join("link.json");
        std::os::unix::fs::symlink(&valid, &link).unwrap();
        assert_eq!(
            load_bounded_json::<SamplePayload>(&link, 1024),
            SamplePayload::default()
        );
        assert!(save_private_json(&link, &expected, "sample").is_err());

        let subdir = dir.path().join("dir.json");
        std::fs::create_dir_all(&subdir).unwrap();
        assert_eq!(
            load_bounded_json::<SamplePayload>(&subdir, 1024),
            SamplePayload::default()
        );

        let oversized = dir.path().join("oversized.json");
        let large_payload = SamplePayload {
            value: "x".repeat(128),
        };
        save_private_json(&oversized, &large_payload, "sample").unwrap();
        assert_eq!(
            load_bounded_json::<SamplePayload>(&oversized, 64),
            SamplePayload::default()
        );

        let invalid = dir.path().join("invalid.json");
        std::fs::write(&invalid, "{not valid json").unwrap();
        assert_eq!(
            load_bounded_json::<SamplePayload>(&invalid, 1024),
            SamplePayload::default()
        );
    }
}
