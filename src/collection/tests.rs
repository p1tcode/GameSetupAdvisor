use super::io::{Data, Entry, Kind};
use super::*;
use crate::model::{EnvironmentKey, SettingValue};
use serde_json::json;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Default)]
struct Memory {
    files: BTreeMap<PathBuf, Vec<u8>>,
    aliases: BTreeMap<PathBuf, PathBuf>,
    opened: RefCell<Vec<PathBuf>>,
}
impl Memory {
    fn put(&mut self, path: impl Into<PathBuf>, text: impl AsRef<[u8]>) {
        self.files.insert(path.into(), text.as_ref().to_vec());
    }
}
impl Host for Memory {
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

#[test]
fn grammars_reject_ambiguous_or_active_constructs() {
    for bytes in [
        br#"{"x":1,"x":2}"#.as_slice(),
        br#"{"x":{"k":1,"k":2}}"#,
        b"{} trailing",
    ] {
        assert!(formats::json(bytes).is_err());
    }
    let deep = format!("{}0{}", "[".repeat(40), "]".repeat(40));
    assert!(formats::json(deep.as_bytes()).is_err());
    assert_eq!(
        formats::vdf(br#""a" "{" "b" "}""#).unwrap(),
        json!({"a":"{","b":"}"})
    );
    for text in ["a { b c", "a b A c", "a b [$LINUX]", "a }"] {
        assert!(formats::vdf(text.as_bytes()).is_err());
    }
    for text in [
        "x: !include foo",
        "x: &anchor foo",
        "x: *anchor",
        "x: [1, 2]",
        "x:\n- one",
        "x: a\nx: b",
        "x: a\n---\ny: b",
        "x: 'unclosed",
        "x: 'a'b'",
        "x: a: b",
    ] {
        assert!(formats::yaml(text.as_bytes()).is_err(), "{text}");
    }
    assert_eq!(
        formats::yaml(b"a:\n  b: 'it''s fine'\n").unwrap(),
        json!({"a":{"b":"it's fine"}})
    );
}

#[test]
fn disabled_instances_are_never_touched() {
    let host = Memory::default();
    let policies = INSTANCE_IDS
        .into_iter()
        .map(|s| (s.into(), IntegrationPolicy::Disabled))
        .collect();
    let (games, report) = discovery::discover(&host, &paths(), &policies);
    assert!(games.is_empty());
    assert_eq!(report.instances.len(), 8);
    assert!(host.opened.borrow().is_empty());
}

#[test]
fn steam_consensus_does_not_guess_accounts_or_global_compatibility() {
    let mut host = Memory::default();
    steam(&mut host);
    let game = selected(&host, "steam-native");
    host.opened.borrow_mut().clear();
    let mut c = Collector::new(&host);
    let config = adapters::collect(&mut c, &paths(), &game);
    assert_eq!(
        value(&config, EnvironmentKey::Vkd3dLowLatency),
        Some(SettingValue::Boolean(true))
    );
    assert!(config.runner.is_none());
    assert!(
        c.gaps
            .iter()
            .any(|g| g.source == "steam.automatic_compatibility_choice")
    );
    host.put(
        "/fixture/data/Steam/userdata/234567/config/localconfig.vdf",
        include_str!("../../tests/fixtures/steam/localconfig.vdf")
            .replace("LOWLATENCY=1", "LOWLATENCY=0"),
    );
    let mut c = Collector::new(&host);
    let config = adapters::collect(&mut c, &paths(), &game);
    assert!(config.profile.environment.is_empty());
    assert!(c.gaps.iter().any(|g| g.issue == CollectionIssue::Ambiguous));
    let exported = serde_json::to_string(&c.observations).unwrap();
    assert!(!exported.contains("123456"));
    assert!(!exported.contains("/fixture"));
}

#[test]
fn faugus_versions_and_flatpak_preserve_override_provenance() {
    for version in ["2.5.4", "2.5.5"] {
        for flatpak in [false, true] {
            let mut host = Memory::default();
            let root = if flatpak {
                "/fixture/home/.var/app/io.github.Faugus.faugus-launcher/data/faugus-launcher"
            } else {
                "/fixture/data/faugus-launcher"
            };
            let config_root = if flatpak {
                "/fixture/home/.var/app/io.github.Faugus.faugus-launcher/config/faugus-launcher"
            } else {
                "/fixture/config/faugus-launcher"
            };
            faugus(&mut host, root, config_root, version);
            let game = selected(
                &host,
                if flatpak {
                    "faugus-flatpak"
                } else {
                    "faugus-native"
                },
            );
            let mut c = Collector::new(&host);
            let config = adapters::collect(&mut c, &paths(), &game);
            assert_eq!(
                value(&config, EnvironmentKey::Vkd3dLowLatency),
                Some(SettingValue::Boolean(false))
            );
            assert_eq!(
                value(&config, EnvironmentKey::LowLatencyOffset),
                Some(SettingValue::Integer(3))
            );
            assert_eq!(
                config.sources[&EnvironmentKey::Vkd3dLowLatency],
                "faugus.launch_arguments"
            );
            let public = serde_json::to_string(&config.profile).unwrap()
                + &serde_json::to_string(&c.observations).unwrap();
            assert!(!public.contains("SYNTHETIC_SECRET"));
            assert!(!public.contains("/fixture"));
        }
    }
}

#[test]
fn mixed_index_settings_are_reread_and_identity_changes_discarded() {
    let mut host = Memory::default();
    faugus(
        &mut host,
        "/fixture/data/faugus-launcher",
        "/fixture/config/faugus-launcher",
        "2.5.5",
    );
    let game = selected(&host, "faugus-native");
    assert!(
        !host
            .opened
            .borrow()
            .iter()
            .any(|p| p.ends_with("envar.json"))
    );
    let index = host.files[&game.index].clone();
    host.put(
        &game.index,
        String::from_utf8(index.clone())
            .unwrap()
            .replace("LOWLATENCY=0", "LOWLATENCY=1"),
    );
    assert_eq!(
        value(
            &adapters::collect(&mut Collector::new(&host), &paths(), &game),
            EnvironmentKey::Vkd3dLowLatency
        ),
        Some(SettingValue::Boolean(true))
    );
    host.put(
        &game.index,
        String::from_utf8(index)
            .unwrap()
            .replace("/fixture/game", "/fixture/other"),
    );
    let config = adapters::collect(&mut Collector::new(&host), &paths(), &game);
    assert!(config.identity_changed);
    assert!(config.profile.environment.is_empty());
}

#[test]
fn lutris_merges_environment_per_key() {
    let mut host = Memory::default();
    host.put(
        "/fixture/config/lutris/games/synthetic.yml",
        include_bytes!("../../tests/fixtures/lutris/0.5.22/game.yml"),
    );
    host.put(
        "/fixture/config/lutris/system.yml",
        b"system:\n  env:\n    PROTON_VKD3D_LOWLATENCY: '1'\n    VKD3D_LOW_LATENCY_OFFSET: '2'\n",
    );
    host.put(
        "/fixture/config/lutris/runners/wine.yml",
        b"system:\n  env:\n    VKD3D_LOW_LATENCY_OFFSET: '4'\n",
    );
    let game = selected(&host, "lutris-native");
    let config = adapters::collect(&mut Collector::new(&host), &paths(), &game);
    assert_eq!(
        value(&config, EnvironmentKey::Vkd3dLowLatency),
        Some(SettingValue::Boolean(false))
    );
    assert_eq!(
        value(&config, EnvironmentKey::LowLatencyOffset),
        Some(SettingValue::Integer(4))
    );
}

#[test]
fn heroic_replaces_environment_array_and_rejects_unknown_versions() {
    let mut host = Memory::default();
    host.put(
        "/fixture/config/heroic/legendaryConfig/legendary/installed.json",
        include_bytes!("../../tests/fixtures/heroic/2.22.4/installed.json"),
    );
    host.put("/fixture/config/heroic/config.json",br#"{"version":"v0","defaultSettings":{"enviromentOptions":[{"key":"VKD3D_LOW_LATENCY_OFFSET","value":"2"}]}}"#);
    let game_path = "/fixture/config/heroic/GamesConfig/Synthetic.json";
    host.put(
        game_path,
        include_bytes!("../../tests/fixtures/heroic/2.22.4/game.json"),
    );
    let game = selected(&host, "heroic-native");
    let config = adapters::collect(&mut Collector::new(&host), &paths(), &game);
    assert_eq!(
        value(&config, EnvironmentKey::UseWined3d),
        Some(SettingValue::Boolean(false))
    );
    assert_eq!(value(&config, EnvironmentKey::LowLatencyOffset), None);
    host.put(game_path,br#"{"version":"v999","Synthetic":{"enviromentOptions":[{"key":"PROTON_USE_WINED3D","value":"1"}]}}"#);
    let mut c = Collector::new(&host);
    assert!(
        adapters::collect(&mut c, &paths(), &game)
            .profile
            .environment
            .is_empty()
    );
    assert!(
        c.gaps
            .iter()
            .any(|g| g.issue == CollectionIssue::UnknownVersion)
    );
}

#[test]
fn system_fixtures_cover_three_vendors_without_runtime_probes() {
    for (pci, vendor, driver) in [
        ("0x10de", GpuVendor::Nvidia, "nvidia"),
        ("0x1002", GpuVendor::Amd, "amdgpu"),
        ("0x8086", GpuVendor::Intel, "i915"),
    ] {
        let mut host = Memory::default();
        host.aliases.insert(
            "/fixture/sys/bus/pci/devices/0000:01:00.0".into(),
            "/fixture/sys/devices/gpu".into(),
        );
        host.aliases.insert(
            "/fixture/sys/devices/gpu/driver".into(),
            format!("/fixture/sys/bus/pci/drivers/{driver}").into(),
        );
        for (file, value) in [("class", "0x030000"), ("vendor", pci), ("device", "0x1234")] {
            host.put(format!("/fixture/sys/devices/gpu/{file}"), value);
        }
        host.put(format!("/fixture/sys/module/{driver}/version"), "123.4");
        host.put(
            "/fixture/proc/sys/kernel/osrelease",
            "7.0.1-private-host-suffix",
        );
        host.put(
            "/fixture/share/vulkan/icd.d/synthetic.json",
            br#"{"ICD":{"api_version":"1.4.0","library_path":"/private/ignored"}}"#,
        );
        let system = system::collect(&mut Collector::new(&host), &paths(), Some("wayland"));
        assert_eq!(system.gpus.len(), 1);
        assert_eq!(system.gpus[0].vendor, vendor);
        assert_eq!(system.kernel.as_deref(), Some("7.0.1"));
        assert_eq!(system.vulkan_manifest_api_versions, vec!["1.4.0"]);
        assert!(!serde_json::to_string(&system).unwrap().contains("private"));
    }
}

#[test]
fn read_boundary_refuses_symlinks_limits_and_cancelled_guards() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("config");
    std::fs::write(&file, b"safe").unwrap();
    std::os::unix::fs::symlink(&file, dir.path().join("link")).unwrap();
    let host = ReadOnly::new(None);
    assert_eq!(host.read(&file, 4).unwrap().bytes, b"safe");
    assert!(matches!(
        host.read(&file, 3),
        Err(CollectionIssue::TooLarge)
    ));
    assert!(matches!(
        host.read(&dir.path().join("link"), 4),
        Err(CollectionIssue::UnsafePath)
    ));
    let guard = crate::guard::test_guard(Some(Duration::ZERO));
    assert!(guard.reason().is_some());
    assert!(matches!(
        ReadOnly::new(Some(&guard)).read(&file, 4),
        Err(CollectionIssue::Cancelled)
    ));
}

#[test]
fn blocked_automatic_report_has_no_collected_evidence() {
    let mut host = Memory::default();
    steam(&mut host);
    let game = selected(&host, "steam-native");
    let guard = crate::guard::test_guard(Some(Duration::ZERO));
    let report = analyze_guarded(&game, &paths(), Path::new("/synthetic/game"), &guard).unwrap();
    assert_eq!(report.status, AnalysisStatus::Blocked);
    assert!(report.observations.is_empty());
    assert!(report.binaries.is_empty());
    assert!(report.facts.environment.is_empty());
    jsonschema::validator_for(&serde_json::to_value(schema()).unwrap())
        .unwrap()
        .validate(&serde_json::to_value(report).unwrap())
        .unwrap();
}

#[test]
fn missing_runner_source_does_not_invalidate_collected_launch_options() {
    let mut host = Memory::default();
    steam(&mut host);
    host.files
        .remove(Path::new("/fixture/data/Steam/config/config.vdf"));
    let game = selected(&host, "steam-native");
    let config = adapters::collect(&mut Collector::new(&host), &paths(), &game);
    assert_eq!(
        value(&config, EnvironmentKey::Vkd3dLowLatency),
        Some(SettingValue::Boolean(true))
    );
    assert!(
        !config
            .profile
            .diagnostics
            .contains(&Diagnostic::UnsupportedLaunchSyntax)
    );
    assert!(config.prefix.is_some());
    host.files.remove(&game.index);
    let config = adapters::collect(&mut Collector::new(&host), &paths(), &game);
    assert!(
        config.identity_changed,
        "missing primary identity must stop dependent collection"
    );
    assert!(config.profile.environment.is_empty());
}

#[test]
fn all_flatpak_locations_and_native_steam_aliases_use_the_same_formats() {
    for (id, app, old, new) in [
        (
            "steam-flatpak",
            "com.valvesoftware.Steam",
            "/fixture/data/Steam",
            "data/Steam",
        ),
        (
            "lutris-flatpak",
            "net.lutris.Lutris",
            "/fixture/config/lutris",
            "config/lutris",
        ),
        (
            "heroic-flatpak",
            "com.heroicgameslauncher.hgl",
            "/fixture/config/heroic",
            "config/heroic",
        ),
    ] {
        let mut host = Memory::default();
        steam(&mut host);
        host.put(
            "/fixture/config/lutris/games/synthetic.yml",
            include_bytes!("../../tests/fixtures/lutris/0.5.22/game.yml"),
        );
        host.put(
            "/fixture/config/heroic/legendaryConfig/legendary/installed.json",
            include_bytes!("../../tests/fixtures/heroic/2.22.4/installed.json"),
        );
        let root = PathBuf::from(format!("/fixture/home/.var/app/{app}/{new}"));
        let moved: Vec<_> = host
            .files
            .iter()
            .filter_map(|(p, b)| {
                p.strip_prefix(old)
                    .ok()
                    .map(|r| (p.clone(), root.join(r), b.clone()))
            })
            .collect();
        for (old, new, bytes) in moved {
            host.files.remove(&old);
            host.files.insert(new, bytes);
        }
        assert_eq!(
            selected(&host, id).instance.installation,
            InstallationKind::Flatpak
        );
        assert!(!host.opened.borrow().iter().any(|p| p.starts_with(old)));
    }
    let mut host = Memory::default();
    steam(&mut host);
    host.aliases.insert(
        "/fixture/home/.steam/root".into(),
        "/fixture/data/Steam".into(),
    );
    host.aliases.insert(
        "/fixture/home/.steam/steam".into(),
        "/fixture/data/Steam".into(),
    );
    let game = selected(&host, "steam-native");
    assert_eq!(game.instance.launcher, Launcher::Steam);
}

#[test]
fn tool_and_game_declarations_do_not_become_effective_feature_facts() {
    let mut host = Memory::default();
    steam(&mut host);
    let game = selected(&host, "steam-native");
    host.put(
        game.installation.join("bgmod.conf"),
        b"[Env]\nPROTON_VKD3D_LOWLATENCY=1\nTOKEN=SYNTHETIC_SECRET\n",
    );
    host.put(game.installation.join("Config/DefaultGameUserSettings.ini"),b"[/Script/Engine.GameUserSettings]\nbUseVSync=True\nFrameRateLimit=60.0000\nPrivateAccount=SYNTHETIC_SECRET\n");
    let mut config = adapters::Configuration::default();
    tools::collect(&mut Collector::new(&host), &game, &mut config);
    assert_eq!(
        config.tools["goverlay.PROTON_VKD3D_LOWLATENCY"],
        SettingValue::Integer(1)
    );
    assert_eq!(
        config.game_declarations["unreal.default.FrameRateLimit"],
        SettingValue::Integer(60)
    );
    assert_eq!(config.profile, LaunchProfile::default());
    assert!(
        !serde_json::to_string(&config.game_declarations)
            .unwrap()
            .contains("SECRET")
    );
}
