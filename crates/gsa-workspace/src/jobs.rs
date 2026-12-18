//! Single-operation service. Only this module owns production private Game handles.
use super::{AttemptToken, DiscoveryView, JobProgress, ProgressSlot, ReportView};
use crate::{
    collection::{self, AnalysisObserver, AutomaticReport, DiscoveryReport, Game},
    launch_profile::GsaLookupEntry,
    launcher_setup::LauncherTarget,
};
pub use gsa_collect::collection::CancelToken;
use std::{
    collections::{BTreeMap, BTreeSet},
    panic::AssertUnwindSafe,
    sync::{Arc, Mutex, mpsc},
    thread,
};

#[derive(Clone, Debug)]
pub(super) struct ModRemediationTarget {
    install_root: std::path::PathBuf,
    executable: Option<std::path::PathBuf>,
}

/// Strictly local candidate entry for bulk offline Steam `localconfig.vdf` `gsa-run` enablement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SteamLauncherCandidate {
    pub key: String,
    pub app_id: String,
    pub localconfig_vdf: std::path::PathBuf,
    pub gsa_run_enabled: bool,
}

/// Thread-safe handle backed by the workspace's private lookup table for running offline
/// Steam `localconfig.vdf` queries and bulk edits off the UI thread.
#[derive(Clone)]
pub struct SteamBulkExecutor {
    lookup_slot: LookupSlot,
}

impl SteamBulkExecutor {
    pub fn candidates(&self) -> Vec<SteamLauncherCandidate> {
        let raw: Vec<(String, String, std::path::PathBuf)> = {
            let Ok(guard) = self.lookup_slot.lock() else {
                return Vec::new();
            };
            guard
                .iter()
                .filter_map(|(key, targets)| {
                    let Some(LauncherTarget::Steam {
                        app_id,
                        localconfig_vdf,
                    }) = &targets.launcher
                    else {
                        return None;
                    };
                    Some((key.clone(), app_id.clone(), localconfig_vdf.clone()))
                })
                .collect()
        };
        let mut app_ids_by_file: BTreeMap<std::path::PathBuf, Vec<String>> = BTreeMap::new();
        for (_, app_id, vdf_path) in &raw {
            app_ids_by_file
                .entry(vdf_path.clone())
                .or_default()
                .push(app_id.clone());
        }
        let mut enabled_by_file: BTreeMap<std::path::PathBuf, BTreeMap<String, bool>> =
            BTreeMap::new();
        for (vdf_path, app_ids) in &app_ids_by_file {
            let refs: Vec<&str> = app_ids.iter().map(String::as_str).collect();
            let map = gsa_actions::launcher_setup::gsa_run_enabled_for_steam_apps(vdf_path, &refs)
                .unwrap_or_default();
            enabled_by_file.insert(vdf_path.clone(), map);
        }
        raw.into_iter()
            .map(|(key, app_id, localconfig_vdf)| {
                let gsa_run_enabled = enabled_by_file
                    .get(&localconfig_vdf)
                    .and_then(|m| m.get(&app_id))
                    .copied()
                    .unwrap_or(false);
                SteamLauncherCandidate {
                    key,
                    app_id,
                    localconfig_vdf,
                    gsa_run_enabled,
                }
            })
            .collect()
    }

    pub fn enable_bulk(
        &self,
        selected_keys: &[String],
    ) -> Result<gsa_actions::launcher_setup::SteamBulkOutcome, String> {
        let targets: Vec<(String, std::path::PathBuf)> = {
            let guard = self
                .lookup_slot
                .lock()
                .map_err(|_| "Workspace service state unavailable.".to_owned())?;
            let mut list = Vec::with_capacity(selected_keys.len());
            for key in selected_keys {
                let Some(LauncherTarget::Steam {
                    app_id,
                    localconfig_vdf,
                }) = guard.get(key).and_then(|t| t.launcher.as_ref())
                else {
                    return Err(format!(
                        "Offline Steam launcher setup target unavailable for `{key}`. Refresh the library and try again."
                    ));
                };
                list.push((app_id.clone(), localconfig_vdf.clone()));
            }
            list
        };
        let borrowed: Vec<(&str, &std::path::Path)> = targets
            .iter()
            .map(|(id, path)| (id.as_str(), path.as_path()))
            .collect();
        gsa_actions::launcher_setup::enable_steam_bulk(&borrowed)
    }
}

/// Thread-safe handle backed by the workspace's private lookup table for running bounded
/// `MangoHud.conf` / GOverlay `bgmod.conf` `fps_limit` conflict cleanup off the UI thread.
#[derive(Clone)]
pub struct PacingCleanupExecutor {
    lookup_slot: LookupSlot,
}

impl PacingCleanupExecutor {
    fn game_for_key(&self, key: &str) -> Result<Game, String> {
        let guard = self
            .lookup_slot
            .lock()
            .map_err(|_| "Workspace service state unavailable.".to_owned())?;
        guard.get(key).and_then(|t| t.game.clone()).ok_or_else(|| {
            "Installation unavailable. Refresh the library and try again.".to_owned()
        })
    }

    pub fn targets_for_game(
        &self,
        key: &str,
    ) -> Result<Vec<gsa_actions::pacing_cleanup::PacingCleanupTarget>, String> {
        let game = self.game_for_key(key)?;
        Ok(gsa_actions::pacing_cleanup::discover_cleanup_targets_for_game(&game))
    }

    pub fn preview_for_game(
        &self,
        key: &str,
    ) -> Result<Vec<gsa_actions::pacing_cleanup::PacingCleanupPreview>, String> {
        let targets = self.targets_for_game(key)?;
        targets
            .iter()
            .map(gsa_actions::pacing_cleanup::preview_cleanup)
            .collect()
    }

    pub fn apply_for_game(
        &self,
        key: &str,
    ) -> Result<Vec<gsa_actions::pacing_cleanup::PacingCleanupOutcome>, String> {
        let targets = self.targets_for_game(key)?;
        if targets.is_empty() {
            return Err(
                "No active fps_limit entries found to clean in MangoHud.conf or bgmod.conf."
                    .to_owned(),
            );
        }
        let mut outcomes = Vec::with_capacity(targets.len());
        for target in &targets {
            outcomes.push(gsa_actions::pacing_cleanup::apply_cleanup(target)?);
        }
        Ok(outcomes)
    }
}

#[derive(Clone)]
pub(super) struct PrivateGameTargets {
    lookup: Option<GsaLookupEntry>,
    launcher: Option<LauncherTarget>,
    mod_remediation: Option<ModRemediationTarget>,
    game: Option<Game>,
}

type LookupSlot = Arc<Mutex<BTreeMap<String, PrivateGameTargets>>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobRequest {
    Discover {
        token: AttemptToken,
    },
    Assess {
        token: AttemptToken,
        key: String,
        log: Option<gsa_core::privacy::PrivatePath>,
    },
}
pub enum JobEvent {
    Discovered {
        token: AttemptToken,
        result: Result<DiscoveryView, ServiceError>,
    },
    Finished {
        token: AttemptToken,
        key: String,
        result: Result<Box<ReportView>, ServiceError>,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceError {
    Busy,
    Unavailable,
    Failed,
}
impl ServiceError {
    pub fn message(self) -> &'static str {
        match self {
            Self::Busy => "Wait for this operation to finish before starting another.",
            Self::Unavailable => {
                "Installation unavailable. Choose Refresh library and select the installation again. Your earlier result, if shown, is unchanged."
            }
            Self::Failed => {
                "The assessment could not finish. Choose Retry. If it fails again, restart the application."
            }
        }
    }
}

/// Trusted construction-time operation provider, not a runtime bypass or Host capability.
/// Only public DTOs cross this interface; production remains the default.
pub trait Backend: Send {
    fn discover(
        &mut self,
        observer: &mut AnalysisObserver<'_>,
    ) -> Result<DiscoveryReport, ServiceError>;
    fn discover_view(
        &mut self,
        observer: &mut AnalysisObserver<'_>,
    ) -> Result<DiscoveryView, ServiceError> {
        self.discover(observer)
            .map(|report| DiscoveryView::project(&report))
    }
    fn assess(
        &mut self,
        key: &str,
        observer: &mut AnalysisObserver<'_>,
    ) -> Result<AutomaticReport, ServiceError>;
    fn assess_with_log(
        &mut self,
        key: &str,
        log: Option<&gsa_core::privacy::PrivatePath>,
        observer: &mut AnalysisObserver<'_>,
    ) -> Result<AutomaticReport, ServiceError> {
        if log.is_some() {
            return Err(ServiceError::Failed);
        }
        self.assess(key, observer)
    }
}

#[derive(Default)]
pub struct ProductionBackend {
    games: Vec<Game>,
    lookup_slot: LookupSlot,
    cancel: CancelToken,
}
impl ProductionBackend {
    fn with_lookup_slot_and_cancel(lookup_slot: LookupSlot, cancel: CancelToken) -> Self {
        Self {
            games: Vec::new(),
            lookup_slot,
            cancel,
        }
    }
}
impl Backend for ProductionBackend {
    fn discover(
        &mut self,
        observer: &mut AnalysisObserver<'_>,
    ) -> Result<DiscoveryReport, ServiceError> {
        let (games, report) =
            collection::discover_with_observer(observer).map_err(|_| ServiceError::Failed)?;
        // A failed refresh never replaces the prior handles.
        if let Ok(mut map) = self.lookup_slot.lock() {
            map.clear();
            for game in &games {
                let lookup = game.lookup_entry();
                let launcher = gsa_actions::launcher_setup::launcher_target_for_game(game);
                let mod_remediation =
                    gsa_collect::guard::physical_syntax(&game.installation).then(|| {
                        ModRemediationTarget {
                            install_root: game.installation.clone(),
                            executable: game.executable.clone(),
                        }
                    });
                map.insert(
                    game.key.clone(),
                    PrivateGameTargets {
                        lookup,
                        launcher,
                        mod_remediation,
                        game: Some(game.clone()),
                    },
                );
            }
        }
        self.games = games;
        Ok(report)
    }
    #[cfg(feature = "desktop")]
    fn discover_view(
        &mut self,
        observer: &mut AnalysisObserver<'_>,
    ) -> Result<DiscoveryView, ServiceError> {
        let report = self.discover(observer)?;
        let mut view = DiscoveryView::project(&report);
        let games: std::collections::HashMap<_, _> = self
            .games
            .iter()
            .map(|game| (game.key.as_str(), game))
            .collect();
        for row in &mut view.installations {
            row.cover = games
                .get(row.key.as_str())
                .and_then(|game| collection::artwork::CoverSource::for_game(game));
        }
        Ok(view)
    }
    fn assess(
        &mut self,
        key: &str,
        observer: &mut AnalysisObserver<'_>,
    ) -> Result<AutomaticReport, ServiceError> {
        self.assess_with_log(key, None, observer)
    }
    fn assess_with_log(
        &mut self,
        key: &str,
        log: Option<&gsa_core::privacy::PrivatePath>,
        observer: &mut AnalysisObserver<'_>,
    ) -> Result<AutomaticReport, ServiceError> {
        let game = self
            .games
            .iter()
            .find(|game| game.key == key)
            .ok_or(ServiceError::Unavailable)?;
        // Collect fresh host/launcher/VDF state on each assessment so Steam edits,
        // bulk gsa-run updates, and controller changes are always visible to Recheck.
        let result = gsa_advice::analyze_with_snapshot_and_log(
            game,
            None,
            log,
            Some(&self.cancel),
            observer,
        );
        result.map_err(|error| match error {
            "selected installation is unavailable" | "invalid installation root" => {
                ServiceError::Unavailable
            }
            _ => ServiceError::Failed,
        })
    }
}

/// Admission stays occupied until terminal delivery, not just queue removal.
/// One worker, one bounded request, one reliable terminal; no deferred job queue.
pub struct WorkspaceService {
    pub(super) requests: mpsc::SyncSender<JobRequest>,
    pub(super) events: async_channel::Receiver<JobEvent>,
    pub(super) progress: ProgressSlot,
    pub(super) progress_events: async_channel::Receiver<JobProgress>,
    pub(super) cancel: CancelToken,
    pub(super) busy: bool,
    pub(super) available: BTreeSet<String>,
    pub(super) worker: Option<thread::JoinHandle<()>>,
    pub(super) lookup_slot: LookupSlot,
}
impl WorkspaceService {
    pub fn spawn() -> Result<Self, ServiceError> {
        let lookup_slot = LookupSlot::default();
        let cancel = CancelToken::new();
        let mut service = Self::with_backend_and_cancel(
            ProductionBackend::with_lookup_slot_and_cancel(lookup_slot.clone(), cancel.clone()),
            cancel,
        )?;
        service.lookup_slot = lookup_slot;
        Ok(service)
    }

    /// Return the strictly local, never-exported `gsa-run` lookup metadata for `key`.
    pub fn lookup_entry(&self, key: &str) -> Option<GsaLookupEntry> {
        self.lookup_slot.lock().ok()?.get(key)?.lookup.clone()
    }

    /// Return the strictly local, never-exported opt-in launcher config target for `key`
    /// (Lutris, Heroic, Faugus, or offline Steam).
    pub fn launcher_target(&self, key: &str) -> Option<LauncherTarget> {
        self.lookup_slot.lock().ok()?.get(key)?.launcher.clone()
    }

    /// Return a thread-safe `Send + Sync` handle for bounded `MangoHud.conf` / `bgmod.conf`
    /// `fps_limit` conflict cleanup executed off the UI thread.
    pub fn pacing_cleanup_executor(&self) -> PacingCleanupExecutor {
        PacingCleanupExecutor {
            lookup_slot: self.lookup_slot.clone(),
        }
    }

    /// Return a thread-safe `Send + Sync` handle for bulk offline Steam launcher operations
    /// executed on background worker threads.
    pub fn steam_bulk_executor(&self) -> SteamBulkExecutor {
        SteamBulkExecutor {
            lookup_slot: self.lookup_slot.clone(),
        }
    }

    /// Return strictly local offline-editable Steam app entries currently discovered in the library.
    pub fn steam_launcher_candidates(&self) -> Vec<SteamLauncherCandidate> {
        self.steam_bulk_executor().candidates()
    }

    /// Enable `gsa-run` offline in `localconfig.vdf` for selected discovered Steam keys.
    /// Verifies Steam is closed, locks `userdata/<uid>/config/`, preserves `.gsa-orig.bak`,
    /// and validates the VDF before atomic publish.
    pub fn enable_steam_gsa_run_bulk(
        &self,
        selected_keys: &[String],
    ) -> Result<gsa_actions::launcher_setup::SteamBulkOutcome, String> {
        self.steam_bulk_executor().enable_bulk(selected_keys)
    }

    fn mod_remediation_target(&self, key: &str) -> Result<ModRemediationTarget, String> {
        let guard = self
            .lookup_slot
            .lock()
            .map_err(|_| "Workspace service state unavailable.".to_owned())?;
        guard
            .get(key)
            .and_then(|targets| targets.mod_remediation.clone())
            .ok_or_else(|| {
                "Installation unavailable. Refresh the library and try again.".to_owned()
            })
    }

    /// Inspect quarantined and `.disabled` mod artifacts in `key`'s installation read-only.
    pub fn remediation_inventory(
        &self,
        key: &str,
    ) -> Result<gsa_actions::remediation::RemediationInventory, String> {
        let target = self.mod_remediation_target(key)?;
        gsa_actions::remediation::inspect_remediation_state(&target.install_root)
            .map_err(|e| e.to_string())
    }

    /// Perform user-triggered remediation on conflicting mod/proxy files in `key`'s installation.
    pub fn remediate_mods(
        &self,
        key: &str,
        action: gsa_actions::remediation::RemediationAction,
        files: Option<Vec<String>>,
    ) -> Result<gsa_actions::remediation::RemediationOutcome, String> {
        self.remediate_mods_with_preview(key, action, files, false)
    }

    /// Perform user-triggered remediation (or dry-run preview) on conflicting mod/proxy files.
    pub fn remediate_mods_with_preview(
        &self,
        key: &str,
        action: gsa_actions::remediation::RemediationAction,
        files: Option<Vec<String>>,
        dry_run: bool,
    ) -> Result<gsa_actions::remediation::RemediationOutcome, String> {
        let target = self.mod_remediation_target(key)?;
        gsa_actions::remediation::remediate(
            &target.install_root,
            target.executable.as_deref(),
            action,
            files.as_deref(),
            dry_run,
        )
        .map_err(|e| e.to_string())
    }

    pub fn with_backend(backend: impl Backend + 'static) -> Result<Self, ServiceError> {
        Self::with_backend_and_cancel(backend, CancelToken::new())
    }

    fn with_backend_and_cancel(
        mut backend: impl Backend + 'static,
        cancel: CancelToken,
    ) -> Result<Self, ServiceError> {
        let (requests, receiver) = mpsc::sync_channel(1);
        let (sender, events) = async_channel::unbounded();
        let (progress_tx, progress_events) = async_channel::bounded(16);
        let progress_drain = progress_events.clone();
        let progress = ProgressSlot::default();
        let publisher = progress.clone();
        let worker = thread::Builder::new()
            .name("workspace".into())
            .spawn(move || {
                let emit_progress = |p: JobProgress| {
                    publisher.publish(p.clone());
                    if progress_tx.is_full() {
                        let _ = progress_drain.try_recv();
                    }
                    let _ = progress_tx.try_send(p);
                };
                while let Ok(request) = receiver.recv() {
                    let event = match request {
                        JobRequest::Discover { token } => {
                            let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
                                backend.discover_view(&mut |stage| {
                                    emit_progress(JobProgress {
                                        token,
                                        key: None,
                                        stage,
                                    })
                                })
                            }))
                            .unwrap_or(Err(ServiceError::Failed));
                            JobEvent::Discovered { token, result }
                        }
                        JobRequest::Assess { token, key, log } => {
                            let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
                                let report =
                                    backend.assess_with_log(&key, log.as_ref(), &mut |stage| {
                                        emit_progress(JobProgress {
                                            token,
                                            key: Some(key.clone()),
                                            stage,
                                        })
                                    })?;
                                if report.game.key != key {
                                    return Err(ServiceError::Failed);
                                }
                                ReportView::project(report, token).map(Box::new)
                            }))
                            .unwrap_or(Err(ServiceError::Failed));
                            JobEvent::Finished { token, key, result }
                        }
                    };
                    // Independent of the coalesced progress slot, even when it is contended.
                    if sender.try_send(event).is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| ServiceError::Failed)?;
        Ok(Self {
            requests,
            events,
            progress,
            progress_events,
            cancel,
            busy: false,
            available: BTreeSet::new(),
            worker: Some(worker),
            lookup_slot: LookupSlot::default(),
        })
    }

    #[cfg(test)]
    pub(super) fn from_test_channels(
        requests: mpsc::SyncSender<JobRequest>,
        events: async_channel::Receiver<JobEvent>,
        progress: ProgressSlot,
        available: BTreeSet<String>,
    ) -> Self {
        let (_, progress_events) = async_channel::bounded(16);
        Self {
            requests,
            events,
            progress,
            progress_events,
            cancel: CancelToken::new(),
            busy: false,
            available,
            worker: None,
            lookup_slot: LookupSlot::default(),
        }
    }

    /// Subscribe to terminal job events for event-driven UI loops (0% idle polling).
    pub fn subscribe(&self) -> async_channel::Receiver<JobEvent> {
        self.events.clone()
    }

    /// Subscribe to live assessment/discovery stage progress updates.
    pub fn subscribe_progress(&self) -> async_channel::Receiver<JobProgress> {
        self.progress_events.clone()
    }

    /// Request cooperative cancellation of the currently active operation.
    pub fn cancel_active(&self) {
        self.cancel.cancel();
    }

    /// Synchronize service admission and installation availability after receiving `event`
    /// from [`Self::subscribe`].
    pub fn acknowledge_event(&mut self, event: &JobEvent) {
        self.busy = false;
        let _ = self.progress.take();
        match event {
            JobEvent::Discovered {
                result: Ok(view), ..
            } => {
                self.available = view
                    .installations
                    .iter()
                    .map(|row| row.key.clone())
                    .collect();
            }
            JobEvent::Finished {
                key,
                result: Err(ServiceError::Unavailable),
                ..
            } => {
                self.available.remove(key);
            }
            JobEvent::Finished {
                key,
                result: Ok(view),
                ..
            } if view.installation_unavailable() => {
                self.available.remove(key);
            }
            _ => {}
        }
    }

    /// Cooperatively cancel active work, close channels, and join the worker thread.
    pub fn shutdown(mut self) {
        self.cancel_active();
        drop(self.requests);
        let _ = self.events.close();
        let _ = self.progress_events.close();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }

    /// Release idle resources normally, ONLY after leaving the native main loop.
    /// Active ownership is returned unchanged: dropping a receiver is not cancellation.
    #[allow(clippy::result_large_err)]
    pub fn finish_idle(self) -> Result<(), Self> {
        if self.busy {
            return Err(self);
        }
        drop(self.requests);
        let _ = self.events.close();
        let _ = self.progress_events.close();
        if let Some(worker) = self.worker {
            // Idle means no queued/in-flight operation; closing the request channel
            // lets the worker release its backend and return without more work.
            let _ = worker.join();
        }
        Ok(())
    }
    pub fn try_submit(&mut self, request: JobRequest) -> Result<(), ServiceError> {
        if self.busy {
            return Err(ServiceError::Busy);
        }
        if let JobRequest::Assess { key, .. } = &request
            && !self.available.contains(key)
        {
            return Err(ServiceError::Unavailable);
        }
        self.cancel.reset();
        let _ = self.progress.take();
        self.requests
            .try_send(request)
            .map_err(|error| match error {
                mpsc::TrySendError::Full(_) => ServiceError::Busy,
                mpsc::TrySendError::Disconnected(_) => ServiceError::Failed,
            })?;
        self.busy = true;
        Ok(())
    }
    pub fn try_recv(&mut self) -> Result<Option<JobEvent>, ServiceError> {
        match self.events.try_recv() {
            Ok(event) => {
                self.acknowledge_event(&event);
                Ok(Some(event))
            }
            Err(async_channel::TryRecvError::Empty) => Ok(None),
            Err(async_channel::TryRecvError::Closed) => {
                self.busy = false;
                Err(ServiceError::Failed)
            }
        }
    }
    pub fn take_progress(&self) -> Option<JobProgress> {
        let progress = self.progress.take();
        if self.busy { progress } else { None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gsa_actions::remediation::{RemediationAction, remediate_with_test_guard};

    #[test]
    fn remediation_inventory_reads_quarantined_and_disabled_files() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("EasyAntiCheat")).unwrap();
        std::fs::create_dir_all(root.join("Binaries/Win64")).unwrap();
        std::fs::write(root.join("Binaries/Win64/Game.exe"), b"MZ").unwrap();
        std::fs::write(root.join("Binaries/Win64/dxgi.dll"), b"proxy").unwrap();
        std::fs::write(root.join("Binaries/Win64/ReShade.ini"), b"[GENERAL]").unwrap();

        remediate_with_test_guard(
            root,
            None,
            RemediationAction::Quarantine,
            Some(&["Binaries/Win64/dxgi.dll".into()]),
            false,
        )
        .unwrap();
        remediate_with_test_guard(
            root,
            None,
            RemediationAction::Disable,
            Some(&["Binaries/Win64/ReShade.ini".into()]),
            false,
        )
        .unwrap();

        let service = WorkspaceService::with_backend(ProductionBackend::default()).unwrap();
        let key = "steam-native-2183900-0123456789ab";
        service.lookup_slot.lock().unwrap().insert(
            key.into(),
            PrivateGameTargets {
                lookup: None,
                launcher: None,
                mod_remediation: Some(ModRemediationTarget {
                    install_root: root.to_path_buf(),
                    executable: None,
                }),
                game: None,
            },
        );

        let inv = service.remediation_inventory(key).unwrap();
        assert_eq!(inv.quarantined_files, vec!["Binaries/Win64/dxgi.dll"]);
        assert_eq!(
            inv.disabled_files,
            vec!["Binaries/Win64/ReShade.ini.disabled"]
        );

        let missing_err = service.remediation_inventory("missing-key").unwrap_err();
        assert!(missing_err.contains("Installation unavailable"));
        let preview_err = service
            .remediate_mods_with_preview("missing-key", RemediationAction::Restore, None, true)
            .unwrap_err();
        assert!(preview_err.contains("Installation unavailable"));
    }

    #[test]
    fn subscribe_progress_acknowledge_cancel_and_shutdown_work_cooperatively() {
        struct MockBackend {
            cancel: CancelToken,
            saw_cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
        }
        impl Backend for MockBackend {
            fn discover(
                &mut self,
                observer: &mut AnalysisObserver<'_>,
            ) -> Result<DiscoveryReport, ServiceError> {
                observer(collection::AnalysisStage::DiscoveringGames);
                Ok(DiscoveryReport {
                    schema_version: gsa_core::model::SchemaVersion::V1,
                    envelope: collection::DiscoveryEnvelope::Discovery,
                    tool: gsa_core::model::Tool::Gamesetupadvisor,
                    tool_version: gsa_core::VERSION.into(),
                    instances: vec![collection::Instance {
                        id: "steam-native".into(),
                        launcher: collection::Launcher::Steam,
                        installation: collection::InstallationKind::Native,
                        policy: collection::IntegrationPolicy::Enabled,
                        detected: true,
                        format: "vdf".into(),
                    }],
                    games: vec![collection::GameSummary {
                        key: gsa_advice::test_fixtures::steam_wrapper_report("mangohud %command%")
                            .game
                            .key,
                        title: "Mock Game".into(),
                        instance: "steam-native".into(),
                        build: None,
                    }],
                    support_tools: Vec::new(),
                    coverage: Vec::new(),
                })
            }
            fn assess(
                &mut self,
                _key: &str,
                observer: &mut AnalysisObserver<'_>,
            ) -> Result<AutomaticReport, ServiceError> {
                observer(collection::AnalysisStage::CollectingEvidence);
                self.saw_cancel.store(
                    self.cancel.is_cancelled(),
                    std::sync::atomic::Ordering::SeqCst,
                );
                Err(ServiceError::Unavailable)
            }
        }

        let cancel = CancelToken::new();
        let saw_cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut service = WorkspaceService::with_backend_and_cancel(
            MockBackend {
                cancel: cancel.clone(),
                saw_cancel: saw_cancel.clone(),
            },
            cancel,
        )
        .unwrap();

        let key = gsa_advice::test_fixtures::steam_wrapper_report("mangohud %command%")
            .game
            .key;
        let events_rx = service.subscribe();
        let progress_rx = service.subscribe_progress();

        service
            .try_submit(JobRequest::Discover {
                token: AttemptToken(1),
            })
            .unwrap();
        let event = events_rx.recv_blocking().unwrap();
        assert!(progress_rx.try_recv().is_ok());
        service.acknowledge_event(&event);
        assert!(service.available.contains(&key));

        service.cancel_active();
        assert!(service.cancel.is_cancelled());
        service
            .try_submit(JobRequest::Assess {
                token: AttemptToken(2),
                key: key.clone(),
                log: None,
            })
            .unwrap();
        // `try_submit` resets CancelToken for the new request.
        let event2 = events_rx.recv_blocking().unwrap();
        assert!(!saw_cancel.load(std::sync::atomic::Ordering::SeqCst));
        service.acknowledge_event(&event2);
        // `ServiceError::Unavailable` removes key from `available`.
        assert!(!service.available.contains(&key));

        service.shutdown();
    }
}
