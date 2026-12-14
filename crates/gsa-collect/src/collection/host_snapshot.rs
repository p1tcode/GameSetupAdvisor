use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::Value;

use super::adapters::{
    Collector, MAX_LOCALCONFIG, active_steam_account_from_loginusers_value,
    parse_localconfig_launch_options,
};
use super::appinfo;
use super::controllers::{self, CachedControllerIndices, Controllers};
use super::discovery::Paths;
use super::formats;
use super::io::{Host, Kind, MAX_CONFIG, ReadOnly};
use super::model::{Gap, Observation, System};
use super::selection::{CachedRunnerBinaries, runner_dir_mtime_key};
use super::system::{self, HostTelemetry};
use super::{CancelToken, Game, Launcher};

#[derive(Debug, Clone)]
pub(crate) struct CachedLocalConfig {
    pub sha256: String,
    pub launch_options: Option<BTreeMap<String, Option<String>>>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct SteamRootSnapshot {
    pub appinfo: Option<(BTreeMap<u32, Value>, String)>,
    pub config_vdf: Option<(Value, String)>,
    pub loginusers_vdf: Option<Value>,
    pub localconfig_accounts: BTreeMap<String, CachedLocalConfig>,
}

type RunnerBinaryKey = (PathBuf, Option<u128>, Option<String>);

#[derive(Debug)]
pub struct HostSnapshot {
    pub(crate) system_report: System,
    pub(crate) telemetry: HostTelemetry,
    pub(crate) system_observations: Vec<Observation>,
    pub(crate) system_gaps: Vec<Gap>,
    pub(crate) controllers_base: Controllers,
    pub(crate) controllers_observations: Vec<Observation>,
    pub(crate) controllers_gaps: Vec<Gap>,
    pub(crate) controllers_indices: Option<CachedControllerIndices>,
    pub(crate) steam_roots: BTreeMap<PathBuf, SteamRootSnapshot>,
    runner_binaries: Mutex<BTreeMap<RunnerBinaryKey, CachedRunnerBinaries>>,
}

impl HostSnapshot {
    pub fn collect_for_games(games: &[Game], cancel: &CancelToken) -> Option<Self> {
        let paths = Paths::environment().ok()?;
        let session_type = std::env::var("XDG_SESSION_TYPE").ok();
        let host = ReadOnly::new(None);
        let steam_roots_and_ids = steam_ids_by_root(games);
        Some(Self::collect_with_host(
            &host,
            &paths,
            session_type.as_deref(),
            &steam_roots_and_ids,
            cancel,
        ))
    }

    pub(crate) fn collect_with_host<H: Host>(
        host: &H,
        paths: &Paths,
        session_type: Option<&str>,
        steam_roots_and_ids: &BTreeMap<PathBuf, BTreeSet<u32>>,
        cancel: &CancelToken,
    ) -> Self {
        let mut sys_collector = Collector::with_paths(host, paths, "host_snapshot");
        let (system_report, telemetry) =
            system::collect_with_telemetry(&mut sys_collector, paths, session_type);
        let system_observations = sys_collector.observations;
        let system_gaps = sys_collector.gaps;

        let (controllers_base, controllers_observations, controllers_gaps, controllers_indices) =
            if cancel.is_cancelled() {
                (Controllers::default(), Vec::new(), Vec::new(), None)
            } else {
                let mut ctrl_collector = Collector::with_paths(host, paths, "host_snapshot");
                let base = controllers::collect(&mut ctrl_collector, paths);
                let indices = controllers::collect_host_indices(&mut ctrl_collector, paths, &base);
                (
                    base,
                    ctrl_collector.observations,
                    ctrl_collector.gaps,
                    Some(indices),
                )
            };

        let mut steam_roots = BTreeMap::new();
        for (steam_root, app_ids) in steam_roots_and_ids {
            if cancel.is_cancelled() {
                break;
            }
            let root_snap = collect_steam_root(host, steam_root, app_ids, cancel);
            steam_roots.insert(steam_root.clone(), root_snap);
        }

        Self {
            system_report,
            telemetry,
            system_observations,
            system_gaps,
            controllers_base,
            controllers_observations,
            controllers_gaps,
            controllers_indices,
            steam_roots,
            runner_binaries: Mutex::new(BTreeMap::new()),
        }
    }

    #[allow(dead_code)]
    pub(crate) fn telemetry(&self) -> &HostTelemetry {
        &self.telemetry
    }

    #[allow(dead_code)]
    pub(crate) fn extended_vulkan(&self) -> &[super::vulkan_probe::ExtendedVulkanDevice] {
        &self.telemetry.extended_vulkan
    }

    pub(crate) fn cached_runner(
        &self,
        resolved_root: &Path,
        script_revision: Option<&str>,
    ) -> Option<CachedRunnerBinaries> {
        let mtime = runner_dir_mtime_key(resolved_root);
        let key = (
            resolved_root.to_path_buf(),
            mtime,
            script_revision.map(str::to_owned),
        );
        self.runner_binaries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .cloned()
    }

    pub(crate) fn store_runner(
        &self,
        resolved_root: &Path,
        script_revision: Option<&str>,
        entry: CachedRunnerBinaries,
    ) {
        let mtime = runner_dir_mtime_key(resolved_root);
        let key = (
            resolved_root.to_path_buf(),
            mtime,
            script_revision.map(str::to_owned),
        );
        self.runner_binaries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, entry);
    }
}

pub(crate) fn steam_ids_by_root(games: &[Game]) -> BTreeMap<PathBuf, BTreeSet<u32>> {
    let mut map: BTreeMap<PathBuf, BTreeSet<u32>> = BTreeMap::new();
    for game in games {
        if game.instance.launcher != Launcher::Steam {
            continue;
        }
        let entry = map.entry(game.launcher_root.clone()).or_default();
        if let Ok(id) = game.local_id.parse::<u32>()
            && id > 0
        {
            entry.insert(id);
        }
    }
    map
}

fn collect_steam_root<H: Host>(
    host: &H,
    steam_root: &Path,
    app_ids: &BTreeSet<u32>,
    cancel: &CancelToken,
) -> SteamRootSnapshot {
    let mut snap = SteamRootSnapshot::default();
    if cancel.is_cancelled() {
        return snap;
    }
    if let Ok(data) = host.read(&steam_root.join("config/config.vdf"), MAX_CONFIG)
        && let Ok(val) = formats::vdf(&data.bytes)
    {
        snap.config_vdf = Some((val, data.hash));
    }
    if cancel.is_cancelled() {
        return snap;
    }
    if let Ok(data) = host.read(&steam_root.join("config/loginusers.vdf"), MAX_CONFIG)
        && let Ok(val) = formats::vdf(&data.bytes)
    {
        snap.loginusers_vdf = Some(val);
    }
    if cancel.is_cancelled() {
        return snap;
    }
    let mut wanted = app_ids.clone();
    wanted.insert(appinfo::PLAY_MANIFEST);
    if let Ok((map, data)) = appinfo::read(host, &steam_root.join("appcache/appinfo.vdf"), &wanted)
    {
        snap.appinfo = Some((map, data.hash));
    }
    if cancel.is_cancelled() {
        return snap;
    }
    if let Ok(accounts) = host.list(&steam_root.join("userdata")) {
        let mut valid_accounts = Vec::new();
        for account in accounts {
            if account.kind != Kind::Directory
                || account.name == "0"
                || !account
                    .name
                    .as_encoded_bytes()
                    .iter()
                    .all(u8::is_ascii_digit)
            {
                continue;
            }
            if let Some(name) = account.name.to_str() {
                valid_accounts.push(name.to_owned());
            }
        }
        let selected_accounts = if valid_accounts.len() > 1
            && let Some(loginusers) = snap.loginusers_vdf.as_ref()
            && let Some(active) =
                active_steam_account_from_loginusers_value(loginusers, &valid_accounts)
        {
            vec![active]
        } else {
            valid_accounts
        };
        for account_id in selected_accounts.into_iter().take(33) {
            if cancel.is_cancelled() {
                break;
            }
            let file = steam_root
                .join("userdata")
                .join(&account_id)
                .join("config/localconfig.vdf");
            if let Ok(data) = host.read(&file, MAX_LOCALCONFIG)
                && let Ok(opts) = parse_localconfig_launch_options(&data.bytes)
            {
                snap.localconfig_accounts.insert(
                    account_id,
                    CachedLocalConfig {
                        sha256: data.hash,
                        launch_options: opts,
                    },
                );
            }
        }
    }
    snap
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::discovery::Paths;
    use crate::collection::test_fixtures::Memory;

    #[test]
    fn host_snapshot_caches_system_steam_loginusers_and_runner_keyed_by_mtime() {
        let mut host = Memory::default();
        let steam_root = PathBuf::from("/fixture/home/.local/share/Steam");
        host.put(
            steam_root.join("config/config.vdf"),
            "\"InstallConfigStore\" {}",
        );
        host.put(
            steam_root.join("config/loginusers.vdf"),
            "\"users\" {\n  \"76561197960265828\" { \"MostRecent\" \"1\" \"Timestamp\" \"1700000100\" }\n  \"76561197960265928\" { \"MostRecent\" \"0\" \"Timestamp\" \"1700000000\" }\n}\n",
        );
        host.put(steam_root.join("userdata/100/config/localconfig.vdf"), "\"UserLocalConfigStore\" { \"Software\" { \"Valve\" { \"Steam\" { \"apps\" { \"123\" { \"LaunchOptions\" \"MANGOHUD=1 %command%\" } } } } } }");
        host.put(
            steam_root.join("userdata/200/config/localconfig.vdf"),
            "\"UserLocalConfigStore\" {}",
        );

        let paths = Paths {
            home: "/fixture/home".into(),
            config: "/fixture/config".into(),
            data: "/fixture/data".into(),
            sys: "/fixture/sys".into(),
            proc: "/fixture/proc".into(),
            share: "/fixture/share".into(),
            etc: "/fixture/etc".into(),
        };
        let mut steam_ids = BTreeMap::new();
        steam_ids.insert(steam_root.clone(), BTreeSet::from([123]));
        let cancel = CancelToken::new();
        let snap = HostSnapshot::collect_with_host(&host, &paths, None, &steam_ids, &cancel);
        let root_snap = snap.steam_roots.get(&steam_root).unwrap();
        assert!(root_snap.config_vdf.is_some());
        assert!(root_snap.localconfig_accounts.contains_key("100"));
        assert!(!root_snap.localconfig_accounts.contains_key("200"));
        assert_eq!(
            root_snap.localconfig_accounts["100"]
                .launch_options
                .as_ref()
                .unwrap()
                .get("123")
                .unwrap()
                .as_deref(),
            Some("MANGOHUD=1 %command%")
        );

        let runner_dir = tempfile::tempdir().unwrap();
        assert!(snap.cached_runner(runner_dir.path(), Some("abc")).is_none());
        snap.store_runner(
            runner_dir.path(),
            Some("abc"),
            CachedRunnerBinaries {
                binaries: Vec::new(),
                gaps: Vec::new(),
            },
        );
        assert!(snap.cached_runner(runner_dir.path(), Some("abc")).is_some());
        assert!(
            snap.cached_runner(runner_dir.path(), Some("other"))
                .is_none()
        );
        let _ = snap.telemetry();
        let _ = snap.extended_vulkan();
    }

    #[test]
    fn analyze_batch_respects_cancel_token_and_empty_input() {
        let cancel = CancelToken::new();
        cancel.cancel();
        let out = crate::collection::analyze_batch_with_engine(
            &[],
            None,
            &cancel,
            &crate::collection::NoopAssessmentEngine,
            |_, _, _| {},
        );
        assert!(out.is_empty());
    }
}
