//! Explicit local history operations. No discovery, game reads or reassessment.
mod comparison;
use super::{AttemptRecord, AttemptToken, ReportView};
use crate::{
    model::{AnalysisStatus, GameId},
    snapshots::{self, ComparisonKey, Entry, Id, Snapshot, SnapshotLookup, Store},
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
    file_sha256: [u8; 32],
    comparison_key: ComparisonKey,
    finished_unix_ms: u64,
    status: AnalysisStatus,
    title: Option<(String, String)>,
    advice: Option<LibraryAdvice>,
}

static META_CACHE: OnceLock<Mutex<BTreeMap<Id, CompactSnapshotMeta>>> = OnceLock::new();

fn meta_cache() -> &'static Mutex<BTreeMap<Id, CompactSnapshotMeta>> {
    META_CACHE.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn cached_meta(id: &Id, file_sha256: [u8; 32]) -> Option<CompactSnapshotMeta> {
    meta_cache()
        .lock()
        .ok()?
        .get(id)
        .filter(|meta| meta.file_sha256 == file_sha256)
        .cloned()
}

fn record_meta(id: Id, meta: CompactSnapshotMeta) {
    if let Ok(mut cache) = meta_cache().lock() {
        if cache.len() >= MAX_META_CACHE && !cache.contains_key(&id) {
            cache.pop_first();
        }
        cache.insert(id, meta);
    }
}

fn record_advice(
    id: Id,
    file_sha256: [u8; 32],
    comparison_key: ComparisonKey,
    finished_unix_ms: u64,
    status: AnalysisStatus,
    title: Option<(String, String)>,
    advice: LibraryAdvice,
) {
    if let Ok(mut cache) = meta_cache().lock() {
        if let Some(existing) = cache.get_mut(&id)
            && existing.file_sha256 == file_sha256
        {
            if existing.title.is_none() {
                existing.title = title;
            }
            existing.advice = Some(advice);
            return;
        }
        if cache.len() >= MAX_META_CACHE && !cache.contains_key(&id) {
            cache.pop_first();
        }
        cache.insert(
            id,
            CompactSnapshotMeta {
                file_sha256,
                comparison_key,
                finished_unix_ms,
                status,
                title,
                advice: Some(advice),
            },
        );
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
/// caching immutable snapshot metadata keyed by `(Id, file_sha256)` to skip redundant
/// JSON decoding, canonical re-hashing, mark reads, and `ReportView` projections while
/// still detecting any file modification on disk.
pub fn library_results(store: &Store) -> Result<LibraryResults, &'static str> {
    enum Latest {
        Cached(LibraryAdvice),
        Uncached(Id, [u8; 32], Box<Snapshot>),
        NeedsAdvice(Id, [u8; 32]),
    }
    let mut latest: BTreeMap<String, (u64, Id, Latest)> = BTreeMap::new();
    store.scan_cached(None, |event| match event {
        SnapshotLookup::Probe(id, file_sha256) => {
            let Some(meta) = cached_meta(id, file_sha256) else {
                return false;
            };
            let key = meta.comparison_key.game.to_string();
            let finished_ms = meta.finished_unix_ms;
            let is_newer = latest.get(&key).is_none_or(|(prev_ms, prev_id, _)| {
                finished_ms > *prev_ms || (finished_ms == *prev_ms && id > prev_id)
            });
            if is_newer {
                let entry = match meta.advice {
                    Some(advice) => Latest::Cached(advice),
                    None => Latest::NeedsAdvice(id.clone(), file_sha256),
                };
                latest.insert(key, (finished_ms, id.clone(), entry));
            }
            true
        }
        SnapshotLookup::Decoded(snapshot, file_sha256) => {
            let key = snapshot.capture.key.game.to_string();
            let finished_ms = snapshot.capture.finished_unix_ms;
            let report = &snapshot.capture.report;
            let title = super::InstallationView::from_summary(&report.game, &report.integration)
                .map(|game| (game.key, game.title));
            record_meta(
                snapshot.id.clone(),
                CompactSnapshotMeta {
                    file_sha256,
                    comparison_key: snapshot.capture.key.clone(),
                    finished_unix_ms: finished_ms,
                    status: report.status,
                    title,
                    advice: None,
                },
            );
            let is_newer = latest.get(&key).is_none_or(|(prev_ms, prev_id, _)| {
                finished_ms > *prev_ms || (finished_ms == *prev_ms && &snapshot.id > prev_id)
            });
            if is_newer {
                latest.insert(
                    key,
                    (
                        finished_ms,
                        snapshot.id.clone(),
                        Latest::Uncached(
                            snapshot.id.clone(),
                            file_sha256,
                            Box::new(snapshot.clone()),
                        ),
                    ),
                );
            }
            false
        }
    })?;
    let mut results = LibraryResults::new();
    for (key, (captured_ms, _, entry)) in latest {
        let advice = match entry {
            Latest::Cached(advice) => advice,
            Latest::Uncached(id, file_sha256, snapshot) => {
                let comparison_key = snapshot.capture.key;
                let finished_unix_ms = snapshot.capture.finished_unix_ms;
                let status = snapshot.capture.report.status;
                let view = ReportView::project(snapshot.capture.report, AttemptToken(0))
                    .map_err(|_| "A saved result cannot be displayed.")?;
                if view.installation.key != key {
                    return Err("Saved installation identity changed.");
                }
                let advice = library_advice(&view);
                record_advice(
                    id,
                    file_sha256,
                    comparison_key,
                    finished_unix_ms,
                    status,
                    Some((view.installation.key, view.installation.title)),
                    advice,
                );
                advice
            }
            Latest::NeedsAdvice(id, file_sha256) => {
                let snapshot = store.load(&id)?;
                if snapshot.capture.key.game.to_string() != key {
                    return Err("Saved installation identity changed.");
                }
                let comparison_key = snapshot.capture.key;
                let finished_unix_ms = snapshot.capture.finished_unix_ms;
                let status = snapshot.capture.report.status;
                let view = ReportView::project(snapshot.capture.report, AttemptToken(0))
                    .map_err(|_| "A saved result cannot be displayed.")?;
                if view.installation.key != key {
                    return Err("Saved installation identity changed.");
                }
                let advice = library_advice(&view);
                record_advice(
                    id,
                    file_sha256,
                    comparison_key,
                    finished_unix_ms,
                    status,
                    Some((view.installation.key, view.installation.title)),
                    advice,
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
        let mut entries = store.list_visiting_cached(key.as_ref(), |event| match event {
            SnapshotLookup::Probe(id, file_sha256) => {
                let meta = cached_meta(id, file_sha256)?;
                if key.as_ref().is_none_or(|g| g == &meta.comparison_key.game)
                    && let Some((game_key, title)) = &meta.title
                {
                    titles.insert(game_key.clone(), title.clone());
                }
                Some((meta.comparison_key, meta.finished_unix_ms, meta.status))
            }
            SnapshotLookup::Decoded(snapshot, file_sha256) => {
                let report = &snapshot.capture.report;
                let title =
                    super::InstallationView::from_summary(&report.game, &report.integration).map(
                        |game| {
                            titles.insert(game.key.clone(), game.title.clone());
                            (game.key, game.title)
                        },
                    );
                record_meta(
                    snapshot.id.clone(),
                    CompactSnapshotMeta {
                        file_sha256,
                        comparison_key: snapshot.capture.key.clone(),
                        finished_unix_ms: snapshot.capture.finished_unix_ms,
                        status: report.status,
                        title,
                        advice: None,
                    },
                );
                None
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
        Operation::Remove(id) => {
            let warning = store.remove(id, &key)?;
            if let Ok(mut cache) = meta_cache().lock() {
                cache.remove(id);
            }
            Ok(Reply::Removed {
                id: id.clone(),
                warning,
            })
        }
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

#[cfg(test)]
mod cache_tests {
    use super::*;

    #[test]
    fn meta_cache_skips_decode_on_verified_hits_and_detects_disk_tampering() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::testing(dir.path().join("data"), dir.path().join("state"));
        let report = gsa_advice::test_fixtures::steam_wrapper_report("mangohud %command%");
        let saved = store.save_captured(report, 1000, 2000).unwrap();
        let key = saved.capture.key.game.to_string();

        // Populate META_CACHE via Operation::ListAll (advice: None), then verify library_results
        // hydrates advice via NeedsAdvice and subsequent calls hit cache cleanly.
        let listed = perform(
            &store,
            &Request {
                token: 1,
                key: key.clone(),
                operation: Operation::ListAll,
            },
        )
        .unwrap();
        assert!(matches!(listed, Reply::Listed { entries, .. } if entries.len() == 1));
        assert!(
            meta_cache()
                .lock()
                .unwrap()
                .get(&saved.id)
                .is_some_and(|m| m.advice.is_none())
        );

        let first = library_results(&store).unwrap();
        assert_eq!(first[&key].captured_ms, 2000);
        assert!(
            meta_cache()
                .lock()
                .unwrap()
                .get(&saved.id)
                .is_some_and(|m| m.advice.is_some())
        );
        let second = library_results(&store).unwrap();
        assert_eq!(first, second);

        // Tamper the cached snapshot file on disk with an equal-length modification.
        let path = dir
            .path()
            .join("data/gamesetupadvisor/snapshots")
            .join(format!("{}.json", saved.id));
        let original = std::fs::read(&path).unwrap();
        let text = std::str::from_utf8(&original).unwrap();
        let tampered = text.replacen("mangohud", "mangohux", 1);
        assert_eq!(tampered.len(), original.len());
        std::fs::write(&path, tampered.as_bytes()).unwrap();

        // Both library_results and Operation::ListAll must detect the tampered bytes.
        assert!(library_results(&store).is_err());
        assert!(
            perform(
                &store,
                &Request {
                    token: 2,
                    key,
                    operation: Operation::ListAll,
                },
            )
            .is_err()
        );
    }
}
