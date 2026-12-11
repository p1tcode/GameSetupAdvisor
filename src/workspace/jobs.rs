//! Single-operation service. Only this module owns production private Game handles.
use super::{AttemptToken, DiscoveryView, JobProgress, ProgressSlot, ReportView};
use crate::{
    collection::{self, AnalysisObserver, AutomaticReport, DiscoveryReport, Game},
    launch_profile::GsaLookupEntry,
    launcher_setup::LauncherTarget,
};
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

#[derive(Clone, Debug)]
pub(super) struct PrivateGameTargets {
    lookup: Option<GsaLookupEntry>,
    launcher: Option<LauncherTarget>,
    mod_remediation: Option<ModRemediationTarget>,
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
        log: Option<crate::privacy::PrivatePath>,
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
        log: Option<&crate::privacy::PrivatePath>,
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
}
impl ProductionBackend {
    fn with_lookup_slot(lookup_slot: LookupSlot) -> Self {
        Self {
            games: Vec::new(),
            lookup_slot,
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
                let launcher = game.launcher_target();
                let mod_remediation =
                    crate::guard::physical_syntax(&game.installation).then(|| {
                        ModRemediationTarget {
                            install_root: game.installation.clone(),
                            executable: game.executable.clone(),
                        }
                    });
                if lookup.is_some() || launcher.is_some() || mod_remediation.is_some() {
                    map.insert(
                        game.key.clone(),
                        PrivateGameTargets {
                            lookup,
                            launcher,
                            mod_remediation,
                        },
                    );
                }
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
        log: Option<&crate::privacy::PrivatePath>,
        observer: &mut AnalysisObserver<'_>,
    ) -> Result<AutomaticReport, ServiceError> {
        let game = self
            .games
            .iter()
            .find(|game| game.key == key)
            .ok_or(ServiceError::Unavailable)?;
        // Existing collection still revalidates root and launcher membership under its guard.
        let result = if let Some(log) = log {
            collection::analyze_with_log(game, log, observer)
        } else {
            collection::analyze_with_observer(game, observer)
        };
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
    pub(super) events: mpsc::Receiver<JobEvent>,
    pub(super) progress: ProgressSlot,
    pub(super) busy: bool,
    pub(super) available: BTreeSet<String>,
    pub(super) worker: Option<thread::JoinHandle<()>>,
    pub(super) lookup_slot: LookupSlot,
}
impl WorkspaceService {
    pub fn spawn() -> Result<Self, ServiceError> {
        let lookup_slot = LookupSlot::default();
        let mut service =
            Self::with_backend(ProductionBackend::with_lookup_slot(lookup_slot.clone()))?;
        service.lookup_slot = lookup_slot;
        Ok(service)
    }

    /// Return the strictly local, never-exported `gsa-run` lookup metadata for `key`.
    pub fn lookup_entry(&self, key: &str) -> Option<GsaLookupEntry> {
        self.lookup_slot.lock().ok()?.get(key)?.lookup.clone()
    }

    /// Return the strictly local, never-exported opt-in launcher config target for `key`
    /// (Lutris, Heroic, or Faugus only; `None` for Steam and Flatpak).
    pub fn launcher_target(&self, key: &str) -> Option<LauncherTarget> {
        self.lookup_slot.lock().ok()?.get(key)?.launcher.clone()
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
    ) -> Result<crate::remediation::RemediationInventory, String> {
        let target = self.mod_remediation_target(key)?;
        crate::remediation::inspect_remediation_state(&target.install_root)
            .map_err(|e| e.to_string())
    }

    /// Perform user-triggered remediation on conflicting mod/proxy files in `key`'s installation.
    pub fn remediate_mods(
        &self,
        key: &str,
        action: crate::remediation::RemediationAction,
        files: Option<Vec<String>>,
    ) -> Result<crate::remediation::RemediationOutcome, String> {
        self.remediate_mods_with_preview(key, action, files, false)
    }

    /// Perform user-triggered remediation (or dry-run preview) on conflicting mod/proxy files.
    pub fn remediate_mods_with_preview(
        &self,
        key: &str,
        action: crate::remediation::RemediationAction,
        files: Option<Vec<String>>,
        dry_run: bool,
    ) -> Result<crate::remediation::RemediationOutcome, String> {
        let target = self.mod_remediation_target(key)?;
        crate::remediation::remediate(
            &target.install_root,
            target.executable.as_deref(),
            action,
            files.as_deref(),
            dry_run,
        )
        .map_err(|e| e.to_string())
    }

    pub fn with_backend(mut backend: impl Backend + 'static) -> Result<Self, ServiceError> {
        let (requests, receiver) = mpsc::sync_channel(1);
        let (sender, events) = mpsc::sync_channel(1);
        let progress = ProgressSlot::default();
        let publisher = progress.clone();
        let worker = thread::Builder::new()
            .name("workspace".into())
            .spawn(move || {
                while let Ok(request) = receiver.recv() {
                    let event = match request {
                        JobRequest::Discover { token } => {
                            let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
                                backend.discover_view(&mut |stage| {
                                    publisher.publish(JobProgress {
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
                                        publisher.publish(JobProgress {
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
                    if sender.send(event).is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| ServiceError::Failed)?;
        Ok(Self {
            requests,
            events,
            progress,
            busy: false,
            available: BTreeSet::new(),
            worker: Some(worker),
            lookup_slot: LookupSlot::default(),
        })
    }
    /// Release idle resources normally, ONLY after leaving the native main loop.
    /// Active ownership is returned unchanged: dropping a receiver is not cancellation.
    pub fn finish_idle(self) -> Result<(), Self> {
        if self.busy {
            return Err(self);
        }
        drop(self.requests);
        drop(self.events);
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
                self.busy = false;
                let _ = self.progress.take();
                match &event {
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
                Ok(Some(event))
            }
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            Err(mpsc::TryRecvError::Disconnected) => {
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
    use crate::remediation::{RemediationAction, remediate_with_test_guard};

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
}
