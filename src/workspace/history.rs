//! Explicit local history operations. No discovery, game reads or reassessment.
mod comparison;
use super::{AttemptRecord, AttemptToken, ReportView};
use crate::{
    model::GameId,
    snapshots::{self, Entry, Id, Snapshot, Store},
};
pub use comparison::{ComparisonView, Difference, DifferenceArea};
use std::{
    collections::BTreeMap,
    panic::AssertUnwindSafe,
    sync::{Arc, mpsc},
    thread,
    time::UNIX_EPOCH,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibraryAdvice {
    Changes(usize),
    Interrupted,
    Assessing,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LibraryResult {
    pub advice: LibraryAdvice,
    pub captured_ms: u64,
    pub saved: bool,
}
pub type LibraryResults = BTreeMap<String, LibraryResult>;

fn library_advice(report: &ReportView) -> LibraryAdvice {
    if report.finalizable() {
        LibraryAdvice::Changes(report.suggested_changes().count())
    } else {
        LibraryAdvice::Interrupted
    }
}
impl LibraryResult {
    pub fn has_changes(&self) -> bool {
        matches!(self.advice, LibraryAdvice::Changes(n) if n > 0)
    }
    pub fn for_installation(attempt: Option<&AttemptRecord>, saved: Option<Self>) -> Option<Self> {
        let Some(a) = attempt else { return saved };
        let captured_ms = a
            .started_wall
            .duration_since(UNIX_EPOCH)
            .ok()?
            .saturating_add(a.duration.unwrap_or_default())
            .as_millis()
            .try_into()
            .ok()?;
        let advice = if a.outcome.is_none() {
            LibraryAdvice::Assessing
        } else {
            a.report()
                .map_or(LibraryAdvice::Interrupted, |r| library_advice(r))
        };
        Some(Self {
            advice,
            captured_ms,
            saved: false,
        })
    }
}

/// Project only the newest capture per full installation key. Listing validates
/// captures and bounds total input. Reading history never starts an assessment.
pub fn library_results(store: &Store) -> Result<LibraryResults, &'static str> {
    let mut latest = BTreeMap::new();
    for entry in store.list(None)? {
        latest.insert(entry.key.game.to_string(), entry);
    }
    let mut results = LibraryResults::new();
    for (key, entry) in latest {
        let snapshot = store.load(&entry.id)?;
        let view = ReportView::project(snapshot.capture.report, AttemptToken(0))
            .map_err(|_| "A saved result cannot be displayed.")?;
        if view.installation.key != key {
            return Err("Saved installation identity changed.");
        }
        results.insert(
            key,
            LibraryResult {
                captured_ms: entry.finished_unix_ms,
                advice: library_advice(&view),
                saved: true,
            },
        );
    }
    Ok(results)
}

#[derive(Clone)]
pub enum Operation {
    Save {
        report: Arc<ReportView>,
        started_ms: u64,
        finished_ms: u64,
    },
    List,
    ListAll,
    Load(Id),
    Compare(Id, Id),
    Remove(Id),
}

pub fn save_operation(attempt: &AttemptRecord) -> Result<Operation, &'static str> {
    let report = attempt
        .report()
        .ok_or("This attempt has no collected result to save.")?;
    if report.installation.key != attempt.owner_key || report.token != attempt.token {
        return Err("The selected attempt and result do not match.");
    }
    let started = attempt
        .started_wall
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "The assessment time is unavailable.")?;
    let duration = attempt
        .duration
        .ok_or("Wait for this assessment to finish before saving.")?;
    let finished = started
        .checked_add(duration)
        .ok_or("The assessment time is out of range.")?;
    Ok(Operation::Save {
        report: report.clone(),
        started_ms: started
            .as_millis()
            .try_into()
            .map_err(|_| "The assessment time is out of range.")?,
        finished_ms: finished
            .as_millis()
            .try_into()
            .map_err(|_| "The assessment time is out of range.")?,
    })
}

pub struct SavedView {
    pub id: Id,
    pub started_ms: u64,
    pub finished_ms: u64,
    pub report: Box<ReportView>,
}
impl SavedView {
    fn project(snapshot: Snapshot, token: u64) -> Result<Self, &'static str> {
        snapshot.validate()?;
        Ok(Self {
            id: snapshot.id,
            started_ms: snapshot.capture.started_unix_ms,
            finished_ms: snapshot.capture.finished_unix_ms,
            report: Box::new(
                ReportView::project(snapshot.capture.report, AttemptToken(token))
                    .map_err(|_| "The saved assessment cannot be displayed.")?,
            ),
        })
    }
}

pub enum Reply {
    Saved {
        id: Id,
        finished_ms: u64,
    },
    Listed {
        entries: Vec<Entry>,
        titles: std::collections::BTreeMap<String, String>,
    },
    Loaded(SavedView),
    Compared(ComparisonView),
    Removed {
        id: Id,
        warning: Option<&'static str>,
    },
}
pub struct Request {
    pub token: u64,
    pub key: String,
    pub operation: Operation,
}
pub struct Event {
    pub token: u64,
    pub key: String,
    pub result: Result<Reply, &'static str>,
}

fn load(store: &Store, id: &Id, key: &GameId) -> Result<Snapshot, &'static str> {
    let snapshot = store.load(id)?;
    if &snapshot.capture.key.game != key {
        return Err("The saved assessment belongs to a different installation.");
    }
    Ok(snapshot)
}

fn perform(store: &Store, request: &Request) -> Result<Reply, &'static str> {
    if matches!(request.operation, Operation::List | Operation::ListAll) {
        let key = matches!(request.operation, Operation::List)
            .then(|| GameId::try_from(request.key.clone()))
            .transpose()?;
        let mut titles = std::collections::BTreeMap::new();
        let mut entries = store.list_visiting(key.as_ref(), |snapshot| {
            let report = &snapshot.capture.report;
            if let Some(game) =
                super::InstallationView::from_summary(&report.game, &report.integration)
            {
                titles.insert(game.key, game.title);
            }
        })?;
        entries.reverse();
        return Ok(Reply::Listed { entries, titles });
    }
    let key = GameId::try_from(request.key.clone())?;
    match &request.operation {
        Operation::Save {
            report,
            started_ms,
            finished_ms,
        } => {
            if report.installation.key != request.key {
                return Err("The selected result belongs to a different installation.");
            }
            let snapshot =
                store.save_captured(*report._captured.clone(), *started_ms, *finished_ms)?;
            Ok(Reply::Saved {
                id: snapshot.id,
                finished_ms: snapshot.capture.finished_unix_ms,
            })
        }
        Operation::List | Operation::ListAll => unreachable!(),
        Operation::Load(id) => Ok(Reply::Loaded(SavedView::project(
            load(store, id, &key)?,
            request.token,
        )?)),
        Operation::Remove(id) => Ok(Reply::Removed {
            id: id.clone(),
            warning: store.remove(id, &key)?,
        }),
        Operation::Compare(a, b) => {
            if a == b {
                return Err("Choose two different saved assessments.");
            }
            let (mut before, mut after) = (load(store, a, &key)?, load(store, b, &key)?);
            if (before.capture.finished_unix_ms, &before.id)
                > (after.capture.finished_unix_ms, &after.id)
            {
                std::mem::swap(&mut before, &mut after);
            }
            Ok(Reply::Compared(ComparisonView::project(&before, &after)?))
        }
    }
}

/// One bounded local operation at a time. All filesystem work stays off GTK.
pub struct Service {
    #[cfg(feature = "desktop")]
    pub(crate) store: Arc<Store>,
    requests: mpsc::SyncSender<Request>,
    events: mpsc::Receiver<Event>,
    worker: thread::JoinHandle<()>,
    busy: bool,
}
impl Service {
    pub fn spawn() -> Result<Self, &'static str> {
        Self::with_store(Store::from_environment()?)
    }
    pub(crate) fn with_store(store: Store) -> Result<Self, &'static str> {
        let store = Arc::new(store);
        let worker_store = store.clone();
        let (requests, receiver) = mpsc::sync_channel::<Request>(1);
        let (sender, events) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("assessment-history".into())
            .spawn(move || {
                while let Ok(request) = receiver.recv() {
                    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
                        perform(&worker_store, &request)
                    }))
                    .unwrap_or(Err("The local history operation could not finish."));
                    if sender
                        .send(Event {
                            token: request.token,
                            key: request.key,
                            result,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .map_err(|_| "Local assessment history is unavailable.")?;
        Ok(Self {
            #[cfg(feature = "desktop")]
            store,
            requests,
            events,
            worker,
            busy: false,
        })
    }
    pub fn busy(&self) -> bool {
        self.busy
    }
    pub fn submit(&mut self, request: Request) -> Result<(), &'static str> {
        if self.busy {
            return Err("Wait for the local history operation to finish.");
        }
        self.requests
            .try_send(request)
            .map_err(|_| "Local assessment history is unavailable.")?;
        self.busy = true;
        Ok(())
    }
    pub fn receive(&mut self) -> Option<Event> {
        match self.events.try_recv() {
            Ok(event) => {
                self.busy = false;
                Some(event)
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) if self.busy => {
                self.busy = false;
                Some(Event {
                    token: 0,
                    key: String::new(),
                    result: Err(
                        "Local assessment history is unavailable. Reopen the application and retry.",
                    ),
                })
            }
            Err(_) => None,
        }
    }
    /// Called after the native main loop. Let an explicit save finish atomically.
    pub fn finish(self) {
        drop(self.requests);
        drop(self.events);
        let _ = self.worker.join();
    }
}

#[cfg(test)]
pub(crate) mod tests;
