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
    sync::{Arc, Mutex, OnceLock, mpsc},
    thread,
    time::UNIX_EPOCH,
};

const MAX_META_CACHE: usize = 2048;

#[derive(Clone)]
struct CompactSnapshotMeta {
    game_key: String,
    advice: LibraryAdvice,
}

static META_CACHE: OnceLock<Mutex<BTreeMap<String, CompactSnapshotMeta>>> = OnceLock::new();

fn meta_cache() -> &'static Mutex<BTreeMap<String, CompactSnapshotMeta>> {
    META_CACHE.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn cached_meta(id: &str) -> Option<CompactSnapshotMeta> {
    meta_cache().lock().ok()?.get(id).cloned()
}

fn record_meta(id: &str, meta: CompactSnapshotMeta) {
    if let Ok(mut cache) = meta_cache().lock() {
        if cache.len() >= MAX_META_CACHE && !cache.contains_key(id) {
            cache.pop_first();
        }
        cache.insert(id.to_owned(), meta);
    }
}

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

/// Project only the newest capture per full installation key in a single store pass,
/// caching immutable snapshot advice metadata by SHA-256 ID to avoid double reads,
/// double deserialization, and repeated `ReportView` projections.
pub fn library_results(store: &Store) -> Result<LibraryResults, &'static str> {
    enum Latest {
        Cached(CompactSnapshotMeta),
        Uncached(Id, Box<gsa_collect::collection::AutomaticReport>),
    }
    let mut latest: BTreeMap<String, (u64, String, Latest)> = BTreeMap::new();
    store.list_visiting(None, |snapshot| {
        let key = snapshot.capture.key.game.to_string();
        let finished_ms = snapshot.capture.finished_unix_ms;
        let id_str = snapshot.id.to_string();
        let is_newer = latest.get(&key).is_none_or(|(prev_ms, prev_id, _)| {
            finished_ms > *prev_ms || (finished_ms == *prev_ms && id_str > *prev_id)
        });
        if is_newer {
            let entry = if let Some(meta) = cached_meta(&id_str) {
                Latest::Cached(meta)
            } else {
                Latest::Uncached(
                    snapshot.id.clone(),
                    Box::new(snapshot.capture.report.clone()),
                )
            };
            latest.insert(key, (finished_ms, id_str, entry));
        }
    })?;
    let mut results = LibraryResults::new();
    for (key, (captured_ms, _, entry)) in latest {
        let advice = match entry {
            Latest::Cached(meta) => {
                if meta.game_key != key {
                    return Err("Saved installation identity changed.");
                }
                meta.advice
            }
            Latest::Uncached(id, report) => {
                let view = ReportView::project(*report, AttemptToken(0))
                    .map_err(|_| "A saved result cannot be displayed.")?;
                if view.installation.key != key {
                    return Err("Saved installation identity changed.");
                }
                let advice = library_advice(&view);
                record_meta(
                    &id.to_string(),
                    CompactSnapshotMeta {
                        game_key: view.installation.key,
                        advice,
                    },
                );
                advice
            }
        };
        results.insert(
            key,
            LibraryResult {
                captured_ms,
                advice,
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
    pub store: Arc<Store>,
    requests: mpsc::SyncSender<Request>,
    events: async_channel::Receiver<Event>,
    worker: thread::JoinHandle<()>,
    busy: bool,
}
impl Service {
    pub fn spawn() -> Result<Self, &'static str> {
        Self::with_store(Store::from_environment()?)
    }
    #[doc(hidden)]
    pub fn with_store(store: Store) -> Result<Self, &'static str> {
        let store = Arc::new(store);
        let worker_store = store.clone();
        let (requests, receiver) = mpsc::sync_channel::<Request>(1);
        let (sender, events) = async_channel::unbounded();
        let worker = thread::Builder::new()
            .name("assessment-history".into())
            .spawn(move || {
                while let Ok(request) = receiver.recv() {
                    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
                        perform(&worker_store, &request)
                    }))
                    .unwrap_or(Err("The local history operation could not finish."));
                    if sender
                        .try_send(Event {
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
    pub fn subscribe(&self) -> async_channel::Receiver<Event> {
        self.events.clone()
    }
    pub fn acknowledge_event(&mut self) {
        self.busy = false;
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
                self.acknowledge_event();
                Some(event)
            }
            Err(async_channel::TryRecvError::Empty) => None,
            Err(async_channel::TryRecvError::Closed) if self.busy => {
                self.acknowledge_event();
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
        let _ = self.events.close();
        let _ = self.worker.join();
    }
}

#[cfg(any(test, feature = "test-fixtures"))]
#[cfg_attr(
    not(test),
    allow(dead_code, unused_imports, clippy::unwrap_used, clippy::expect_used)
)]
#[doc(hidden)]
pub mod tests;
