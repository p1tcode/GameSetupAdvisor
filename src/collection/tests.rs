use super::io::{Data, Entry, Kind};
use super::*;
use crate::model::{EnvironmentKey, SettingValue};
use serde_json::json;

#[path = "controller_policies_tests.rs"]
mod controller_policies;
#[path = "controllers_tests.rs"]
mod controller_rules;
#[path = "cs2_tests.rs"]
mod cs2_coverage;
#[path = "environment_tests.rs"]
mod environment_coverage;
#[path = "gamescope_tests.rs"]
mod gamescope_coverage;
#[path = "graphics_tests.rs"]
mod graphics_coverage;
#[path = "launcher_config_tests.rs"]
mod launcher_profiles;
pub(crate) use launcher_profiles::steam_wrapper_report;
#[path = "native_tests.rs"]
mod native;
#[path = "pacing_tests.rs"]
mod pacing_coverage;
#[path = "pci_tests.rs"]
mod pci_coverage;
#[path = "recommendation_tests.rs"]
mod recommendation;
#[path = "setup_tests.rs"]
mod setup;
#[path = "wrappers_tests.rs"]
mod wrapper_files;

use std::{
    cell::RefCell,
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Duration,
};

mod launcher_sources;
mod lutris_libraries;
mod non_steam_proton;
mod steam_runners_and_wrappers;

#[derive(Default)]
pub(super) struct Memory {
    pub(super) files: BTreeMap<PathBuf, Vec<u8>>,
    pub(super) executable_modes: BTreeMap<PathBuf, bool>,
    pub(super) aliases: BTreeMap<PathBuf, PathBuf>,
    pub(super) opened: RefCell<Vec<PathBuf>>,
}
impl Memory {
    pub(super) fn put(&mut self, path: impl Into<PathBuf>, text: impl AsRef<[u8]>) {
        self.files.insert(path.into(), text.as_ref().to_vec());
    }
}
impl Host for Memory {
    fn file_info(&self, path: &Path) -> Result<io::FileInfo, CollectionIssue> {
        let executable_bits = *self
            .executable_modes
            .get(path)
            .ok_or(CollectionIssue::NotCollected)?;
        self.opened.borrow_mut().push(path.into());
        Ok(io::FileInfo {
            bytes: self.files.get(path).ok_or(CollectionIssue::Missing)?.len() as u64,
            executable_bits,
        })
    }
    fn stream(
        &self,
        path: &Path,
        consume: &mut io::Consumer<'_>,
    ) -> Result<io::StreamData, CollectionIssue> {
        self.opened.borrow_mut().push(path.into());
        let bytes = self.files.get(path).ok_or(CollectionIssue::Missing)?;
        for chunk in bytes.chunks(31) {
            consume(chunk)?;
        }
        use sha2::{Digest, Sha256};
        Ok(io::StreamData {
            bytes: bytes.len() as u64,
            hash: format!("{:x}", Sha256::digest(bytes)),
            modified_unix_ms: Some(1_800_000_000_000),
        })
    }
    fn read(&self, path: &Path, limit: u64) -> Result<Data, CollectionIssue> {
        self.opened.borrow_mut().push(path.into());
        let bytes = self.files.get(path).ok_or(CollectionIssue::Missing)?;
        if bytes.len() as u64 > limit {
            return Err(CollectionIssue::TooLarge);
        }
        use sha2::{Digest, Sha256};
        Ok(Data {
            bytes: bytes.clone(),
            hash: format!("{:x}", Sha256::digest(bytes)),
        })
    }
    fn list(&self, path: &Path) -> Result<Vec<Entry>, CollectionIssue> {
        self.opened.borrow_mut().push(path.into());
        let mut entries = BTreeMap::new();
        for key in self.files.keys().chain(self.aliases.keys()) {
            if let Ok(relative) = key.strip_prefix(path)
                && let Some(name) = relative.components().next()
            {
                entries.insert(
                    name.as_os_str().to_owned(),
                    if relative.components().count() > 1 {
                        Kind::Directory
                    } else if self.aliases.contains_key(key) {
                        Kind::Symlink
                    } else {
                        Kind::File
                    },
                );
            }
        }
        if entries.is_empty() {
            return Err(CollectionIssue::Missing);
        }
        Ok(entries
            .into_iter()
            .map(|(name, kind)| Entry { name, kind })
            .collect())
    }
    fn resolve_root(&self, path: &Path) -> Result<PathBuf, CollectionIssue> {
        self.opened.borrow_mut().push(path.into());
        if let Some(root) = self.aliases.get(path) {
            return Ok(root.clone());
        }
        self.files
            .keys()
            .any(|p| p.starts_with(path))
            .then(|| path.into())
            .ok_or(CollectionIssue::Missing)
    }
}
fn paths() -> Paths {
    Paths {
        home: "/fixture/home".into(),
        config: "/fixture/config".into(),
        data: "/fixture/data".into(),
        sys: "/fixture/sys".into(),
        proc: "/fixture/proc".into(),
        share: "/fixture/share".into(),
        etc: "/fixture/etc".into(),
    }
}
fn enabled(id: &str) -> Policies {
    INSTANCE_IDS
        .into_iter()
        .map(|key| {
            (
                key.into(),
                if key == id {
                    IntegrationPolicy::Enabled
                } else {
                    IntegrationPolicy::Disabled
                },
            )
        })
        .collect()
}
fn selected(host: &Memory, id: &str) -> Game {
    let (mut games, report) = discovery::discover(host, &paths(), &enabled(id));
    assert_eq!(games.len(), 1, "{:?}", report.coverage);
    games.remove(0)
}
fn value(config: &adapters::Configuration, key: EnvironmentKey) -> Option<SettingValue> {
    config
        .profile
        .environment
        .get(&key)
        .and_then(|f| f.value.clone())
}
fn faugus(host: &mut Memory, root: &str, config: &str, version: &str) {
    host.put(
        format!("{root}/games.json"),
        include_str!("../../tests/fixtures/faugus/2.5.5/games.json")
            .replace("/fixtures/game", "/fixture/game"),
    );
    host.put(
        format!("{config}/config.json"),
        match version {
            "2.5.4" => include_str!("../../tests/fixtures/faugus/2.5.4/config.json"),
            _ => include_str!("../../tests/fixtures/faugus/2.5.5/config.json"),
        },
    );
    host.put(format!("{config}/envar.json"),br#"["PROTON_VKD3D_LOWLATENCY=1", "VKD3D_LOW_LATENCY_OFFSET=3", "TOKEN=SYNTHETIC_SECRET_DO_NOT_EXPORT"]"#);
}
fn steam(host: &mut Memory) {
    host.put(
        "/fixture/data/Steam/steamapps/appmanifest_900000001.acf",
        include_bytes!("../../tests/fixtures/steam/appmanifest_900000001.acf"),
    );
    host.put(
        "/fixture/data/Steam/userdata/123456/config/localconfig.vdf",
        include_bytes!("../../tests/fixtures/steam/localconfig.vdf"),
    );
    host.put("/fixture/data/Steam/config/config.vdf",br#""InstallConfigStore" { "Software" { "Valve" { "Steam" { "CompatToolMapping" { "0" { "name" "wrong-default" } } } } } }"#);
}

fn cache(host: &mut Memory, app: serde_json::Value, manifest: serde_json::Value) {
    host.put(
        "/fixture/data/Steam/appcache/appinfo.vdf",
        super::appinfo::fixture(
            0x29,
            &[
                (
                    900000001,
                    json!({"appinfo":{"appid":900000001,"common":app}}),
                ),
                (
                    super::appinfo::PLAY_MANIFEST,
                    json!({"appinfo":{"appid":super::appinfo::PLAY_MANIFEST,"extended":manifest}}),
                ),
            ],
        ),
    );
}
fn mapping(game: &str, global: &str) -> serde_json::Value {
    json!({"installconfigstore":{"software":{"valve":{"steam":{"compattoolmapping":{"900000001":{"name":game},"0":{"name":global}}}}}}})
}
fn custom(host: &mut Memory, directory: &str, name: &str) {
    host.put(
        format!("/fixture/data/Steam/compatibilitytools.d/{directory}/compatibilitytool.vdf"),
        format!(
            r#""compatibilitytools" {{ "compat_tools" {{ "{name}" {{ "install_path" "." }} }} }}"#
        ),
    );
    host.put(
        format!("/fixture/data/Steam/compatibilitytools.d/{directory}/version"),
        "proton-10.0-1",
    );
}

fn lutris_runner_database(runner: &str) -> Vec<u8> {
    let mut db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE games (id INTEGER PRIMARY KEY, name TEXT, configpath TEXT, installed INTEGER, runner TEXT);
            CREATE TABLE categories (id INTEGER PRIMARY KEY, name TEXT);
            CREATE TABLE games_categories (game_id INTEGER, category_id INTEGER);").unwrap();
    db.execute(
        "INSERT INTO games VALUES (1, 'Example', 'active', 1, ?1)",
        [runner],
    )
    .unwrap();
    db.serialize(rusqlite::MAIN_DB).unwrap().to_vec()
}

#[test]
fn observer_records_real_guarded_work_and_preserves_report() {
    let mut host = Memory::default();
    steam(&mut host);
    let game = selected(&host, "steam-native");
    host.put(game.installation.join("sentinel"), b"data only");
    host.opened.borrow_mut().clear();
    let guard = crate::guard::test_guard(None);
    let mut stages = Vec::new();
    let report = analyze_guarded_observed(
        &game,
        &paths(),
        &game.installation,
        &guard,
        &host,
        &mut |stage| {
            match stage {
                AnalysisStage::CollectingEvidence => {
                    assert!(guard.reason().is_none());
                    assert_eq!(*host.opened.borrow(), vec![game.installation.clone()]);
                }
                AnalysisStage::AssessingResults => {
                    assert_eq!(guard.summary().state, GuardState::Completed);
                    assert!(host.opened.borrow().contains(&game.index));
                    assert!(
                        guard
                            .permit(crate::guard::CollectionLevel::Files, || Ok(()))
                            .is_err()
                    );
                }
                _ => panic!("unexpected guarded stage"),
            }
            stages.push(stage);
        },
    )
    .unwrap();
    assert_eq!(
        stages,
        [
            AnalysisStage::CollectingEvidence,
            AnalysisStage::AssessingResults
        ]
    );
    assert_eq!(report.status, AnalysisStatus::Partial);
    assert!(!report.observations.is_empty());
    let quiet = analyze_guarded_observed(
        &game,
        &paths(),
        &game.installation,
        &crate::guard::test_guard(None),
        &host,
        &mut |_| {},
    )
    .unwrap();
    let normalize = |report| {
        let mut value = serde_json::to_value(report).unwrap();
        // Distinct live monotonic guard measurements, not semantic report fields.
        for transition in value["guard"]["transitions"].as_array_mut().unwrap() {
            transition["elapsed_ms"] = json!(0);
        }
        value["guard"]["maximum_scan_ms"] = json!(0);
        value
    };
    assert_eq!(normalize(report), normalize(quiet));
}

#[test]
fn blocked_observer_never_claims_evidence_work() {
    let mut host = Memory::default();
    steam(&mut host);
    let game = selected(&host, "steam-native");
    host.opened.borrow_mut().clear();
    let guard = crate::guard::test_guard(Some(Duration::ZERO));
    let mut stages = Vec::new();
    let observed = analyze_guarded_observed(
        &game,
        &paths(),
        &game.installation,
        &guard,
        &host,
        &mut |stage| {
            assert_eq!(guard.summary().state, GuardState::Blocked);
            stages.push(stage);
        },
    )
    .unwrap();
    assert_eq!(stages, [AnalysisStage::AssessingResults]);
    assert!(host.opened.borrow().is_empty());
    assert!(observed.binaries.is_empty() && observed.observations.is_empty());
    assert!(
        observed
            .settings
            .iter()
            .all(|s| s.recommendation == Recommendation::InsufficientBasis)
    );
    assert!(
        observed
            .advice
            .as_ref()
            .unwrap()
            .findings
            .iter()
            .all(|f| f.action.is_none() && f.proposed_action.is_none())
    );
    let quiet = analyze_guarded(
        &game,
        &paths(),
        &game.installation,
        &crate::guard::test_guard(Some(Duration::ZERO)),
    )
    .unwrap();
    let mut a = serde_json::to_value(observed).unwrap();
    let mut b = serde_json::to_value(quiet).unwrap();
    // Compare full serialized contracts apart from independently measured timing.
    a["guard"]["transitions"] = json!([]);
    b["guard"]["transitions"] = json!([]);
    a["guard"]["maximum_scan_ms"] = json!(0);
    b["guard"]["maximum_scan_ms"] = json!(0);
    assert_eq!(a, b);
}

#[test]
fn source_metadata_bytes_and_order_are_unchanged() {
    use sha2::{Digest, Sha256};
    let sources = collection_sources();
    assert_eq!(
        sources.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        [
            "C001", "C002", "C003", "C004", "C005", "C006", "C007", "C008", "C009", "C010", "C011",
            "C012", "C013", "C014", "C015", "C016", "C017", "C018", "C019", "C020", "C021", "C022",
            "C023", "C024", "C025", "C026"
        ]
    );
    // Keep the original fourteen sources byte-identical; C015 is an additive reference.
    // Computed from the pre-plan source metadata at d7ec203, not regenerated by tests.
    assert_eq!(
        format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&sources[..14]).unwrap())
        ),
        "17874ffaf572efcfdf220a56d8f3815a5b5824f1c89e7c7ea72053612d544da2"
    );
    assert_eq!(
        sources[14].revision,
        "309eee74f967d458cf71836619132010f88ee796"
    );
    assert_eq!(sources[14].checked, "2026-11-06");
    assert_eq!(
        sources[17].revision,
        "bc896217ffcd67f892f952b010f898fe7bd0f0a1"
    );
    assert_eq!(
        sources[18].revision,
        "9c0f214cb66b543ed6604ef04c29fde98832dc77"
    );
    assert_eq!(
        sources[19].revision,
        "26827b131c93a1ef9e29f27e0260f1051fccbff5"
    );
    assert!(sources[17..23].iter().all(|s| s.checked
        == if s.id == "C022" {
            "2026-11-09" // same-pin README frame-rate semantics checked separately
        } else {
            "2026-11-07"
        }));
    assert_eq!(sources[23].checked, "2026-11-08");
    assert_eq!(
        sources[23].revision,
        "c54d6d4243b0dd0afcb49f2c9836d432da171a2b"
    );
    assert_eq!(sources[24].checked, "2026-11-09");
    assert_eq!(
        sources[24].revision,
        "97fe0c66f89d3c8977578e1b500907306d4af536"
    );
}

#[test]
fn identity_change_does_not_claim_evidence_collection() {
    let mut host = Memory::default();
    steam(&mut host);
    let game = selected(&host, "steam-native");
    host.aliases
        .insert(game.installation.clone(), "/fixture/replaced".into());
    host.opened.borrow_mut().clear();
    let mut stages = Vec::new();
    let report = analyze_guarded_observed(
        &game,
        &paths(),
        &game.installation,
        &crate::guard::test_guard(None),
        &host,
        &mut |s| stages.push(s),
    )
    .unwrap();
    assert_eq!(stages, [AnalysisStage::AssessingResults]);
    assert_eq!(*host.opened.borrow(), vec![game.installation]);
    assert!(
        report
            .coverage
            .iter()
            .any(|g| g.source == "installation.identity" && g.issue == CollectionIssue::Changed)
    );
    assert!(report.observations.is_empty() && report.binaries.is_empty());
}

#[test]
fn observer_interruption_denies_later_reads_and_withholds_actions() {
    struct Admitted<'a> {
        host: &'a Memory,
        guard: &'a Guard,
    }
    impl Admitted<'_> {
        fn permit<T>(
            &self,
            action: impl FnOnce() -> Result<T, CollectionIssue>,
        ) -> Result<T, CollectionIssue> {
            self.guard
                .permit(
                    crate::guard::CollectionLevel::Configuration,
                    || Ok(action()),
                )
                .map_err(|_| CollectionIssue::Cancelled)?
        }
    }
    impl Host for Admitted<'_> {
        fn read(&self, path: &Path, limit: u64) -> Result<Data, CollectionIssue> {
            self.permit(|| self.host.read(path, limit))
        }
        fn list(&self, path: &Path) -> Result<Vec<Entry>, CollectionIssue> {
            self.permit(|| self.host.list(path))
        }
        fn resolve_root(&self, path: &Path) -> Result<PathBuf, CollectionIssue> {
            self.permit(|| self.host.resolve_root(path))
        }
    }
    let mut host = Memory::default();
    steam(&mut host);
    let game = selected(&host, "steam-native");
    host.put(game.installation.join("never-opened.exe"), b"data only");
    host.opened.borrow_mut().clear();
    let guard = crate::guard::test_guard(Some(Duration::from_millis(100)));
    let admitted = Admitted {
        host: &host,
        guard: &guard,
    };
    let mut stages = Vec::new();
    let report = analyze_guarded_observed(
        &game,
        &paths(),
        &game.installation,
        &guard,
        &admitted,
        &mut |stage| {
            stages.push(stage);
            if stage == AnalysisStage::CollectingEvidence {
                // Deliberately delay only this test observer until the real monitor trips.
                let start = std::time::Instant::now();
                while guard.reason().is_none() {
                    assert!(start.elapsed() < Duration::from_secs(1));
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        },
    )
    .unwrap();
    assert_eq!(
        stages,
        [
            AnalysisStage::CollectingEvidence,
            AnalysisStage::AssessingResults
        ]
    );
    assert_eq!(report.status, AnalysisStatus::Aborted);
    assert_eq!(*host.opened.borrow(), vec![game.installation]);
    assert!(report.observations.is_empty() && report.binaries.is_empty());
    assert!(
        report
            .settings
            .iter()
            .all(|s| s.recommendation == Recommendation::InsufficientBasis)
    );
    assert!(
        report
            .advice
            .unwrap()
            .findings
            .iter()
            .all(|f| f.action.is_none() && f.proposed_action.is_none())
    );
    assert!(
        guard
            .permit::<()>(crate::guard::CollectionLevel::Files, || panic!(
                "post-abort selection"
            ))
            .is_err()
    );
}

#[test]
fn public_observer_entry_boundaries_use_only_isolated_fixture_environment() {
    const MARKER: &str = "GSA_TEST_OBSERVER_ENTRY";
    if std::env::var_os(MARKER).is_none() {
        let dir = tempfile::tempdir().unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "collection::tests::public_observer_entry_boundaries_use_only_isolated_fixture_environment", "--nocapture"])
            .env_clear().env(MARKER, "1").env("HOME", dir.path())
            .env("XDG_CONFIG_HOME", dir.path().join("config"))
            .env("XDG_DATA_HOME", dir.path().join("data"))
            .current_dir(dir.path()).output().unwrap();
        assert!(
            output.status.success(),
            "observer-entry child {}\nstdout:\n{}\nstderr:\n{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    let mut stages = Vec::new();
    let (games, observed) = discover_with_observer(&mut |s| stages.push(s)).unwrap();
    assert!(games.is_empty());
    assert_eq!(stages, [AnalysisStage::DiscoveringGames]);
    assert_eq!(
        serde_json::to_vec(&observed).unwrap(),
        serde_json::to_vec(&discover().unwrap().1).unwrap()
    );
    let mut host = Memory::default();
    steam(&mut host);
    let mut game = selected(&host, "steam-native");
    game.installation = std::env::current_dir().unwrap().join("created-at-boundary");
    assert!(!game.installation.exists());
    // The public entry must reject an unavailable root before starting preflight.
    stages.clear();
    assert_eq!(
        analyze_with_observer(&game, &mut |stage| stages.push(stage)).err(),
        Some("selected installation is unavailable")
    );
    assert_eq!(stages, [AnalysisStage::CheckingInstallation]);

    // Exercise the same entry body with a deterministic guard. A live procfs scan
    // may correctly fail closed on unrelated processes before matching a target;
    // real target detection belongs to the guard and CLI lifecycle contracts.
    let checking_game = std::cell::Cell::new(false);
    let guard_started = std::cell::Cell::new(false);
    stages.clear();
    let report = analyze_observed_with_guard(
        &game,
        &mut |stage| {
            stages.push(stage);
            match stage {
                AnalysisStage::CheckingInstallation => {
                    std::fs::create_dir(&game.installation).unwrap();
                }
                AnalysisStage::CheckingGame => checking_game.set(true),
                AnalysisStage::AssessingResults => {}
                _ => panic!("blocked preflight must never enter evidence collection"),
            }
        },
        |root| {
            assert!(checking_game.get(), "observer must precede guard startup");
            assert_eq!(root, game.installation.canonicalize().unwrap());
            guard_started.set(true);
            crate::guard::test_guard(Some(Duration::ZERO))
        },
    )
    .unwrap();
    assert!(guard_started.get());
    assert_eq!(
        stages,
        [
            AnalysisStage::CheckingInstallation,
            AnalysisStage::CheckingGame,
            AnalysisStage::AssessingResults
        ]
    );
    assert_eq!(report.status, AnalysisStatus::Blocked);
    assert_eq!(
        report.guard.reason,
        Some(crate::guard::GuardReason::TargetRunning)
    );
    assert!(report.observations.is_empty() && report.binaries.is_empty());
}
