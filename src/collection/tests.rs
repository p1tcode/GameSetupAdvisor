use super::io::{Data, Entry, Kind};
use super::*;
use crate::model::{EnvironmentKey, SettingValue};
use serde_json::json;

#[path = "cs2_tests.rs"]
mod cs2_coverage;
#[path = "native_tests.rs"]
mod native;
#[path = "recommendation_tests.rs"]
mod recommendation;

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
            .any(|g| g.source == "steam.compatibility_resolution")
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
    assert!(report.nvapi.copies.is_empty());
    assert!(report.nvapi.declarations.is_empty());
    assert!(report.facts.environment.is_empty());
    let validator = jsonschema::validator_for(&serde_json::to_value(schema()).unwrap()).unwrap();
    let mut json = serde_json::to_value(report).unwrap();
    validator.validate(&json).unwrap();
    json["schema_version"] = "v1".into();
    assert!(validator.validate(&json).is_err());
    assert!(serde_json::from_value::<AutomaticReport>(json).is_err());
}

#[test]
fn inaccessible_component_layouts_are_not_reported_as_missing() {
    struct UnreadableDirectories;
    impl Host for UnreadableDirectories {
        fn read(&self, _: &Path, _: u64) -> Result<Data, CollectionIssue> {
            Err(CollectionIssue::Unreadable)
        }
        fn list(&self, _: &Path) -> Result<Vec<Entry>, CollectionIssue> {
            Err(CollectionIssue::Unreadable)
        }
        fn resolve_root(&self, path: &Path) -> Result<PathBuf, CollectionIssue> {
            Ok(path.to_owned())
        }
    }
    let mut memory = Memory::default();
    steam(&mut memory);
    let game = selected(&memory, "steam-native");
    let config = adapters::Configuration {
        prefix: Some("/fixture/prefix".into()),
        runner: Some("/fixture/runner".into()),
        ..Default::default()
    };
    let guard = crate::guard::test_guard(None);
    let mut c = Collector::new(&UnreadableDirectories);
    assert!(super::selection::collect(&mut c, &game, &config, &guard).is_empty());
    let gaps: Vec<_> = c
        .gaps
        .iter()
        .filter(|g| g.source == "component_directory")
        .collect();
    assert_eq!(gaps.len(), 2);
    assert!(gaps.iter().all(|g| g.issue == CollectionIssue::Unreadable));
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

#[test]
fn optional_game_configs_distinguish_absence_from_unusable_configuration() {
    for platform in [LaunchPlatform::NativeLinux, LaunchPlatform::Windows] {
        let mut host = Memory::default();
        steam(&mut host);
        let game = selected(&host, "steam-native");
        let mut config = adapters::Configuration::default();
        config.execution.platform = platform;
        let mut c = Collector::new(&host);
        tools::collect(&mut c, &game, &mut config);
        assert!(config.game_declarations.is_empty());
        assert!(!c.gaps.iter().any(|g| g.source.starts_with("unreal.")));
        assert!(
            c.gaps
                .iter()
                .any(|g| g.source == "goverlay" && g.issue == CollectionIssue::Missing)
        );
        assert!(
            c.gaps
                .iter()
                .any(|g| g.source == "game_specific_renderer_and_frame_generation_settings")
        );

        for (bytes, issue) in [
            (
                b"malformed config".to_vec(),
                CollectionIssue::UnsupportedFormat,
            ),
            (
                vec![b'x'; io::MAX_CONFIG as usize + 1],
                CollectionIssue::TooLarge,
            ),
        ] {
            host.put(
                game.installation.join("Config/DefaultGameUserSettings.ini"),
                bytes,
            );
            let mut c = Collector::new(&host);
            tools::collect(&mut c, &game, &mut config);
            assert!(config.game_declarations.is_empty());
            assert!(
                c.gaps
                    .iter()
                    .any(|g| g.source == "unreal.default" && g.issue == issue)
            );
            assert!(!c.gaps.iter().any(|g| g.source.starts_with("unreal.") && g.issue == CollectionIssue::Missing));
        }
    }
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

#[test]
fn steam_precedence_preserves_declarations_and_native_games_avoid_proton_defaults() {
    let mut host = Memory::default();
    steam(&mut host);
    custom(&mut host, "global", "global");
    custom(&mut host, "app", "app");
    custom(&mut host, "explicit", "explicit");
    custom(&mut host, "deck", "deck");
    let game = selected(&host, "steam-native");
    for (os, deck, app, explicit, expected) in [
        ("windows", false, false, false, "steam.global_mapping"),
        ("windows", false, true, false, "steam.app_default"),
        ("windows", true, true, false, "steam.deck_recommendation"),
        ("linux,windows", true, true, true, "steam.per_game_mapping"),
        (
            "linux,windows",
            false,
            false,
            false,
            "steam.native_platform",
        ),
    ] {
        cache(
            &mut host,
            json!({"oslist":os,"steam_deck_compatibility":{"configuration":{"recommended_runtime":"deck"}}}),
            if app {
                json!({"app_mappings":{"900000001":{"tool":"app"}}})
            } else {
                json!({})
            },
        );
        host.put(
            "/fixture/etc/os-release",
            if deck {
                "ID=steamos\nVARIANT_ID=steamdeck\n"
            } else {
                "ID=testlinux\n"
            },
        );
        let mut c = Collector::new(&host);
        let mut config = adapters::Configuration {
            prefix: Some("/fixture/prefix".into()),
            ..Default::default()
        };
        super::steam::resolve(
            &mut c,
            &paths(),
            &game,
            &mut config,
            &mapping(if explicit { "explicit" } else { "" }, "global"),
        );
        let selection = config.runner_selection.unwrap();
        assert_eq!(selection.source, expected, "{:?}", c.gaps);
        assert_eq!(
            selection.installation_found,
            expected != "steam.native_platform"
        );
        if expected == "steam.native_platform" {
            assert!(config.prefix.is_none());
            assert!(config.runner.is_none());
        }
    }
}

#[test]
fn steam_unknown_higher_priority_sources_never_become_global_defaults() {
    let mut host = Memory::default();
    steam(&mut host);
    custom(&mut host, "global", "global");
    let game = selected(&host, "steam-native");
    for kind in [
        "missing_cache",
        "missing_deck_os",
        "missing_platform",
        "corrupt_cache",
    ] {
        cache(
            &mut host,
            match kind {
                "missing_deck_os" => {
                    json!({"oslist":"windows","steam_deck_compatibility":{"configuration":{"recommended_runtime":"deck"}}})
                }
                "missing_platform" => json!({}),
                _ => json!({"oslist":"windows"}),
            },
            json!({}),
        );
        if kind == "missing_cache" {
            host.files
                .remove(Path::new("/fixture/data/Steam/appcache/appinfo.vdf"));
        }
        if kind == "corrupt_cache" {
            host.put("/fixture/data/Steam/appcache/appinfo.vdf", b"bad");
        }
        let mut c = Collector::new(&host);
        let mut config = adapters::Configuration::default();
        super::steam::resolve(&mut c, &paths(), &game, &mut config, &mapping("", "global"));
        assert!(config.runner_selection.is_none(), "{kind}");
        assert!(config.runner.is_none());
        assert!(
            c.gaps
                .iter()
                .any(|g| g.source == "steam.compatibility_resolution")
        );
    }
}

#[test]
fn explicit_custom_runner_needs_no_cache_and_ambiguous_installations_fail_closed() {
    let mut host = Memory::default();
    steam(&mut host);
    custom(&mut host, "one", "custom");
    let game = selected(&host, "steam-native");
    let mut c = Collector::new(&host);
    let mut config = adapters::Configuration::default();
    host.opened.borrow_mut().clear();
    super::steam::resolve(&mut c, &paths(), &game, &mut config, &mapping("custom", ""));
    assert!(config.runner_selection.unwrap().installation_found);
    assert!(
        !host
            .opened
            .borrow()
            .iter()
            .any(|p| p.ends_with("appinfo.vdf"))
    );
    custom(&mut host, "two", "custom");
    let mut c = Collector::new(&host);
    let mut config = adapters::Configuration::default();
    super::steam::resolve(&mut c, &paths(), &game, &mut config, &mapping("custom", ""));
    assert!(config.runner.is_none());
    assert!(!config.runner_selection.unwrap().installation_found);
    assert!(c.gaps.iter().any(|g| g.issue == CollectionIssue::Ambiguous));
}

#[test]
fn built_in_alias_resolves_across_libraries_but_duplicates_and_corruption_do_not() {
    let mut host = Memory::default();
    steam(&mut host);
    let game = selected(&host, "steam-native");
    cache(
        &mut host,
        json!({"oslist":"windows"}),
        json!({"compat_tools":{"proton_test":{"appid":"100","aliases":"proton-stable,test-alias"}}}),
    );
    host.put(
        "/fixture/data/Steam/steamapps/libraryfolders.vdf",
        br#""libraryfolders" { "0" { "path" "/fixture/other" } }"#,
    );
    host.put(
        "/fixture/other/steamapps/appmanifest_100.acf",
        br#""appstate" { "appid" "100" "installdir" "Proton Test" }"#,
    );
    host.put(
        "/fixture/other/steamapps/common/Proton Test/version",
        "proton-10.0-1",
    );
    for settings in [mapping("test-alias", ""), mapping("", "")] {
        let mut c = Collector::new(&host);
        let mut config = adapters::Configuration::default();
        super::steam::resolve(&mut c, &paths(), &game, &mut config, &settings);
        assert_eq!(
            config.runner,
            Some("/fixture/other/steamapps/common/Proton Test".into()),
            "{:?}",
            c.gaps
        );
        assert!(config.runner_selection.unwrap().installation_found);
    }
    host.put(
        "/fixture/data/Steam/steamapps/appmanifest_100.acf",
        br#""appstate" { "appid" "100" "installdir" "Proton Test" }"#,
    );
    host.put(
        "/fixture/data/Steam/steamapps/common/Proton Test/version",
        "proton-10.0-1",
    );
    let mut c = Collector::new(&host);
    let mut config = adapters::Configuration::default();
    super::steam::resolve(
        &mut c,
        &paths(),
        &game,
        &mut config,
        &mapping("test-alias", ""),
    );
    assert!(config.runner.is_none());
    assert!(!config.runner_selection.unwrap().installation_found);
    assert!(c.gaps.iter().any(|g| g.issue == CollectionIssue::Ambiguous));
    host.put(
        "/fixture/data/Steam/steamapps/libraryfolders.vdf",
        b"broken {",
    );
    let mut c = Collector::new(&host);
    let mut config = adapters::Configuration::default();
    super::steam::resolve(
        &mut c,
        &paths(),
        &game,
        &mut config,
        &mapping("test-alias", ""),
    );
    assert!(config.runner.is_none());
    assert!(!config.runner_selection.unwrap().installation_found);
}

#[test]
fn quoted_wrapper_sidecars_and_environment_order_are_source_labelled() {
    for (wrapper, directory) in [
        ("/fixture/wrapper path/bgmod", "/fixture/wrapper path"),
        (
            "/fixture/goverlay/bgmod/bgmod",
            "/fixture/goverlay/gameconfig/global",
        ),
    ] {
        let mut host = Memory::default();
        host.put(format!("{directory}/bgmod.conf"),"[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nPROTON_VKD3D_LOWLATENCY=1\nMANGOHUD_CONFIGFILE=/fixture/hud.conf\nTOKEN=SECRET\ngame-performance=1\nother-wrapper-control=1\n");
        let mut c = Collector::new(&host);
        let mut config = adapters::Configuration::default();
        super::chain::collect(
            &mut c,
            &mut config,
            &format!(
                "PROTON_VKD3D_LOWLATENCY=0 gamemoderun \"{wrapper}\" env VKD3D_LOW_LATENCY_OFFSET=7 mangohud gamescope -W 1920 -f -- %command% --literal"
            ),
            Path::new("/fixture/game"),
            "steam.launch_options",
        );
        assert_eq!(config.chain.status, ChainStatus::Supported);
        assert!(
            !config
                .profile
                .diagnostics
                .contains(&Diagnostic::UnsupportedLaunchSyntax)
        );
        assert_eq!(
            config.chain.wrappers,
            vec![
                Wrapper::Gamemode,
                Wrapper::Goverlay,
                Wrapper::Env,
                Wrapper::Mangohud,
                Wrapper::Gamescope
            ]
        );
        assert_eq!(
            value(&config, EnvironmentKey::Vkd3dLowLatency),
            Some(SettingValue::Boolean(true))
        );
        assert_eq!(
            config.sources[&EnvironmentKey::Vkd3dLowLatency],
            "goverlay.selected_config"
        );
        assert_eq!(
            value(&config, EnvironmentKey::LowLatencyOffset),
            Some(SettingValue::Integer(7))
        );
        assert_eq!(
            config.sources[&EnvironmentKey::LowLatencyOffset],
            "steam.launch_options"
        );
        assert_eq!(
            config.tool_paths["MANGOHUD_CONFIGFILE"],
            Path::new("/fixture/hud.conf")
        );
        assert!(
            !serde_json::to_string(&config.profile)
                .unwrap()
                .contains("SECRET")
        );
        assert!(!host.opened.borrow().iter().any(|p| p == Path::new(wrapper)));
    }
}

#[test]
fn goverlay_tweaks_gate_exports_but_not_mangohud_path_and_inner_env_wins() {
    for (gate, inner, expected) in [
        ("0", "", None),
        ("1", "", Some(true)),
        ("1", "env PROTON_VKD3D_LOWLATENCY=0 ", Some(false)),
    ] {
        let mut host = Memory::default();
        host.put("/fixture/game/bgmod.conf",format!("[Config]\nGOVERLAY_TWEAKS={gate}\n[Env]\nPROTON_VKD3D_LOWLATENCY=1\nMANGOHUD_CONFIGFILE=/fixture/hud.conf\n"));
        let mut c = Collector::new(&host);
        let mut config = adapters::Configuration::default();
        super::chain::collect(
            &mut c,
            &mut config,
            &format!("./bgmod {inner}%command%"),
            Path::new("/fixture/game"),
            "steam.launch_options",
        );
        assert_eq!(config.chain.status, ChainStatus::Supported);
        assert_eq!(
            value(&config, EnvironmentKey::Vkd3dLowLatency),
            expected.map(SettingValue::Boolean)
        );
        assert!(config.tool_paths.contains_key("MANGOHUD_CONFIGFILE"));
    }
}

#[test]
fn nvapi_goverlay_exports_are_gated_and_inner_assignments_win() {
    for (gate, inner, expected, source) in [
        ("0", "", NvapiValue::Integer(0), "steam.launch_options"),
        ("1", "", NvapiValue::Integer(1), "goverlay.selected_config"),
        (
            "1",
            "env DXVK_NVAPI_VKREFLEX=0 ",
            NvapiValue::Integer(0),
            "steam.launch_options",
        ),
    ] {
        let mut host = Memory::default();
        host.put("/fixture/game/bgmod.conf", format!("[Config]\nGOVERLAY_TWEAKS={gate}\n[Env]\nDXVK_NVAPI_VKREFLEX=1\nDXVK_NVAPI_LOG_PATH=/private/SECRET\n"));
        let mut config = adapters::Configuration::default();
        super::chain::collect(
            &mut Collector::new(&host),
            &mut config,
            &format!("DXVK_NVAPI_VKREFLEX=0 ./bgmod {inner}%command% DXVK_NVAPI_VKREFLEX=1"),
            Path::new("/fixture/game"),
            "steam.launch_options",
        );
        let declaration = &config.nvapi_declarations["DXVK_NVAPI_VKREFLEX"];
        assert_eq!(declaration.value, expected);
        assert_eq!(declaration.source, source);
        assert_eq!(config.nvapi_declarations.len(), 1);
        assert!(
            !serde_json::to_string(&config.nvapi_declarations)
                .unwrap()
                .contains("SECRET")
        );
    }
}

#[test]
fn unsupported_chains_do_not_read_wrappers_or_erase_launcher_declarations() {
    let mut host = Memory::default();
    steam(&mut host);
    custom(&mut host, "one", "custom");
    host.put("/fixture/data/Steam/config/config.vdf",br#""InstallConfigStore" { "Software" { "Valve" { "Steam" { "CompatToolMapping" { "900000001" { "name" "custom" } } } } } }"#);
    for options in [
        "sh private.sh %command%",
        "bgmod %command%",
        "env -i %command%",
        "gamescope --unsupported -- %command%",
        "%command%; touch /secret",
        "' %command% '",
        "./bgmod unknown %command%",
    ] {
        let mut config = adapters::Configuration::default();
        let mut c = Collector::new(&host);
        host.opened.borrow_mut().clear();
        super::chain::collect(
            &mut c,
            &mut config,
            options,
            Path::new("/fixture/game"),
            "test",
        );
        assert_eq!(config.chain.status, ChainStatus::Unsupported, "{options}");
        assert!(host.opened.borrow().is_empty(), "{options}");
    }
    let options = include_str!("../../tests/fixtures/steam/localconfig.vdf").replace(
        "PROTON_VKD3D_LOWLATENCY=1 %command%",
        "sh private.sh %command%",
    );
    host.put(
        "/fixture/data/Steam/userdata/123456/config/localconfig.vdf",
        options,
    );
    let game = selected(&host, "steam-native");
    let mut c = Collector::new(&host);
    let config = adapters::collect(&mut c, &paths(), &game);
    assert!(config.runner.is_some());
    assert!(config.prefix.is_some());
    assert_eq!(config.chain.status, ChainStatus::Unsupported);
    assert!(config.runner_selection.unwrap().installation_found);
}

#[test]
fn missing_sidecar_is_explicit_and_protonpath_selection_tracks_resolution() {
    let mut host = Memory::default();
    steam(&mut host);
    let mut c = Collector::new(&host);
    let mut config = adapters::Configuration::default();
    super::chain::collect(
        &mut c,
        &mut config,
        "/fixture/absent/bgmod %command%",
        Path::new("/fixture/game"),
        "test",
    );
    assert_eq!(config.chain.status, ChainStatus::Unsupported);
    assert!(
        c.gaps
            .iter()
            .any(|g| g.source == "goverlay.selected_config" && g.issue == CollectionIssue::Missing)
    );
    host.put(
        "/fixture/data/Steam/userdata/123456/config/localconfig.vdf",
        include_str!("../../tests/fixtures/steam/localconfig.vdf")
            .replace("PROTON_VKD3D_LOWLATENCY=1", "PROTONPATH=/fixture/runner"),
    );
    let game = selected(&host, "steam-native");
    for installed in [false, true] {
        if installed {
            host.put("/fixture/runner/version", "proton-10.0-1");
        }
        let config = adapters::collect(&mut Collector::new(&host), &paths(), &game);
        let selection = config.runner_selection.unwrap();
        assert_eq!(selection.source, "steam.launch_options");
        assert_eq!(selection.name, "Explicit PROTONPATH");
        assert_eq!(selection.installation_found, installed);
        assert_eq!(config.runner.is_some(), installed);
    }
}

#[test]
fn discovery_separates_support_tools_and_labels_lutris_filename_fallbacks() {
    let mut host = Memory::default();
    steam(&mut host);
    host.put(
        "/fixture/data/Steam/steamapps/appmanifest_228980.acf",
        br#""appstate" { "appid" "228980" "name" "Steam support" "installdir" "support" }"#,
    );
    host.put(
        "/fixture/data/Steam/steamapps/appmanifest_123.acf",
        br#""appstate" { "appid" "123" "name" "New tool" "installdir" "new-tool" }"#,
    );
    host.put(
        "/fixture/data/Steam/appcache/appinfo.vdf",
        super::appinfo::fixture(
            0x28,
            &[(
                123,
                json!({"appinfo":{"appid":123,"common":{"type":"Tool"}}}),
            )],
        ),
    );
    let (games, report) = discovery::discover(&host, &paths(), &enabled("steam-native"));
    assert_eq!(games.len(), 1);
    assert_eq!(report.support_tools.len(), 2);
    assert!(discovery_text(&report).contains("support tools excluded from game selection: 2"));
    jsonschema::validator_for(&serde_json::to_value(discovery_schema()).unwrap())
        .unwrap()
        .validate(&serde_json::to_value(report).unwrap())
        .unwrap();
    host.put(
        "/fixture/config/lutris/games/my-example-game-1700000000.yml",
        "game:\n  exe: /fixture/game/Game.exe\n",
    );
    let game = selected(&host, "lutris-native");
    assert_eq!(game.title, "My Example Game (Lutris entry)");
}

#[test]
fn invalid_path_overrides_are_local_gaps_not_unknown_wrapper_syntax() {
    let mut host = Memory::default();
    steam(&mut host);
    custom(&mut host, "one", "custom");
    host.put("/fixture/data/Steam/config/config.vdf",br#""InstallConfigStore" { "Software" { "Valve" { "Steam" { "CompatToolMapping" { "900000001" { "name" "custom" } } } } } }"#);
    host.put("/fixture/data/Steam/userdata/123456/config/localconfig.vdf",include_str!("../../tests/fixtures/steam/localconfig.vdf").replace("PROTON_VKD3D_LOWLATENCY=1","PROTON_VKD3D_LOWLATENCY=1 MANGOHUD_CONFIGFILE= PROTONPATH=relative WINEPREFIX=relative"));
    let game = selected(&host, "steam-native");
    let mut c = Collector::new(&host);
    let config = adapters::collect(&mut c, &paths(), &game);
    assert_eq!(config.chain.status, ChainStatus::Supported);
    assert!(
        !config
            .profile
            .diagnostics
            .contains(&Diagnostic::UnsupportedLaunchSyntax)
    );
    assert!(config.runner.is_none());
    assert!(config.prefix.is_none());
    assert!(!config.runner_selection.unwrap().installation_found);
    assert_eq!(
        c.gaps
            .iter()
            .filter(|g| g.source.starts_with("steam.launch_options."))
            .count(),
        3
    );
}

#[test]
fn malformed_mapping_fields_block_fallback_and_legacy_is_source_labelled() {
    let mut host = Memory::default();
    steam(&mut host);
    custom(&mut host, "one", "global");
    let game = selected(&host, "steam-native");
    cache(&mut host, json!({"oslist":"windows"}), json!({}));
    let mut settings = mapping("", "global");
    settings["installconfigstore"]["software"]["valve"]["steam"]["compattoolmapping"]["900000001"]
        ["name"] = json!(4);
    let mut config = adapters::Configuration::default();
    let mut c = Collector::new(&host);
    super::steam::resolve(&mut c, &paths(), &game, &mut config, &settings);
    assert!(config.runner_selection.is_none());
    assert!(
        c.gaps
            .iter()
            .any(|g| g.issue == CollectionIssue::UnsupportedFormat)
    );
    let settings = json!({"installconfigstore":{"software":{"valve":{"steam":{"toolmapping":{"0":{"name":"global"}}}}}}});
    let mut config = adapters::Configuration::default();
    super::steam::resolve(
        &mut Collector::new(&host),
        &paths(),
        &game,
        &mut config,
        &settings,
    );
    assert_eq!(
        config.runner_selection.unwrap().source,
        "steam.legacy_mapping"
    );
    assert!(config.runner.is_some());
    cache(
        &mut host,
        json!({"oslist":"windows"}),
        json!({"app_mappings":{"900000001":{"tool":5}}}),
    );
    let mut config = adapters::Configuration::default();
    super::steam::resolve(
        &mut Collector::new(&host),
        &paths(),
        &game,
        &mut config,
        &mapping("", "global"),
    );
    assert!(config.runner_selection.is_none());
    assert!(config.runner.is_none());
}

fn lutris_database(rows: &[(&str, &str, i64)]) -> Vec<u8> {
    lutris_database_with_hidden(rows, &[])
}
fn lutris_database_with_hidden(rows: &[(&str, &str, i64)], hidden: &[&str]) -> Vec<u8> {
    let db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE games(id INTEGER PRIMARY KEY, name TEXT, configpath TEXT, installed INTEGER); CREATE TABLE categories(id INTEGER PRIMARY KEY, name TEXT); CREATE TABLE games_categories(game_id INTEGER, category_id INTEGER); INSERT INTO categories VALUES (1,'.hidden');").unwrap();
    for (name, config, installed) in rows {
        db.execute(
            "INSERT INTO games(name,configpath,installed) VALUES (?1,?2,?3)",
            rusqlite::params![name, config, installed],
        )
        .unwrap();
    }
    for config in hidden {
        db.execute(
            "INSERT INTO games_categories SELECT id,1 FROM games WHERE configpath=?1",
            [config],
        )
        .unwrap();
    }
    db.serialize(rusqlite::MAIN_DB).unwrap().to_vec()
}

#[test]
fn lutris_library_excludes_orphans_and_uninstalled_entries_without_title_deduplication() {
    let mut host = Memory::default();
    let root = "/fixture/data/lutris";
    host.put(
        format!("{root}/pga.db"),
        lutris_database(&[
            ("World of Warcraft", "wow-current", 1),
            ("Battle.net", "battlenet", 1),
            ("World of Warcraft", "wow-other-install", 1),
            ("Uninstalled", "old", 0),
        ]),
    );
    for name in [
        "wow-current",
        "wow-other-install",
        "wow-orphan",
        "battlenet",
        "old",
    ] {
        host.put(
            format!("{root}/games/{name}.yml"),
            format!("runner: wine\ngame:\n  exe: /fixture/{name}/Game.exe\n"),
        );
    }
    let (games, report) = discovery::discover(&host, &paths(), &enabled("lutris-native"));
    assert_eq!(games.len(), 3, "{:?}", report.coverage);
    assert_eq!(
        games
            .iter()
            .filter(|g| g.title == "World of Warcraft")
            .count(),
        2,
        "same title can legitimately describe distinct installed entries"
    );
    assert!(games.iter().any(|g| g.title == "Battle.net"));
    assert!(
        !host
            .opened
            .borrow()
            .iter()
            .any(|p| p.ends_with("wow-orphan.yml") || p.ends_with("old.yml"))
    );
    assert!(games.iter().all(|g| g.library_index.is_some()));
    host.put(
        format!("{root}/pga.db"),
        lutris_database(&[
            ("World of Warcraft", "wow-current", 1),
            ("Battle.net", "battlenet", 1),
        ]),
    );
    let (games, _) = discovery::discover(&host, &paths(), &enabled("lutris-native"));
    assert_eq!(games.len(), 2);
    assert_eq!(
        games
            .iter()
            .filter(|g| g.title == "World of Warcraft")
            .count(),
        1
    );
}

#[test]
fn lutris_uses_legacy_config_root_and_flatpak_library_locations() {
    for flatpak in [false, true] {
        let mut host = Memory::default();
        let (config, data, id) = if flatpak {
            (
                "/fixture/home/.var/app/net.lutris.Lutris/config/lutris",
                "/fixture/home/.var/app/net.lutris.Lutris/data/lutris",
                "lutris-flatpak",
            )
        } else {
            (
                "/fixture/config/lutris",
                "/fixture/data/lutris",
                "lutris-native",
            )
        };
        host.put(
            format!("{data}/pga.db"),
            lutris_database(&[("Current title", "active", 1)]),
        );
        host.put(
            format!("{config}/games/active.yml"),
            "runner: wine\ngame:\n  exe: /fixture/current/Game.exe\n",
        );
        host.put(
            format!("{data}/games/active.yml"),
            "runner: wine\ngame:\n  exe: /fixture/stale/Game.exe\n",
        );
        let game = selected(&host, id);
        assert_eq!(game.title, "Current title");
        assert_eq!(game.installation, Path::new("/fixture/current"));
        assert!(
            !host
                .opened
                .borrow()
                .iter()
                .any(|p| p == &PathBuf::from(format!("{data}/games/active.yml")))
        );
        assert_eq!(
            game.instance.installation,
            if flatpak {
                InstallationKind::Flatpak
            } else {
                InstallationKind::Native
            }
        );
    }
}

#[test]
fn lutris_library_membership_is_revalidated_before_game_configuration() {
    let mut host = Memory::default();
    host.put(
        "/fixture/data/lutris/pga.db",
        lutris_database(&[("Current", "active", 1)]),
    );
    host.put(
        "/fixture/data/lutris/games/active.yml",
        "runner: wine\ngame:\n  exe: /fixture/game/Game.exe\n",
    );
    let game = selected(&host, "lutris-native");
    let mut c = Collector::new(&host);
    let config = adapters::collect(&mut c, &paths(), &game);
    assert!(!config.identity_changed);
    assert!(
        c.observations
            .iter()
            .any(|s| s.source == "lutris.library_index")
    );
    host.put(
        "/fixture/data/lutris/pga.db",
        lutris_database(&[("Current", "active", 0)]),
    );
    host.opened.borrow_mut().clear();
    let config = adapters::collect(&mut Collector::new(&host), &paths(), &game);
    assert!(config.identity_changed);
    assert!(!host.opened.borrow().contains(&game.index));
}

#[test]
fn lutris_custom_index_and_missing_index_fallback_are_explicit() {
    let mut host = Memory::default();
    host.put(
        "/fixture/data/lutris/games/example-1700000000.yml",
        "runner: wine\ngame:\n  exe: /fixture/game/Game.exe\n",
    );
    let (_, report) = discovery::discover(&host, &paths(), &enabled("lutris-native"));
    assert!(
        report
            .coverage
            .iter()
            .any(|g| g.source == "lutris.library_index_unavailable_config_fallback")
    );
    host.put(
        "/fixture/data/lutris/lutris.conf",
        "[lutris]\npga_path = /fixture/custom/library.db\nsecret=DO_NOT_EXPORT\n",
    );
    host.put(
        "/fixture/custom/library.db",
        lutris_database(&[("Authoritative title", "example-1700000000", 1)]),
    );
    let game = selected(&host, "lutris-native");
    assert_eq!(game.title, "Authoritative title");
    host.put(
        "/fixture/data/lutris/lutris.conf",
        "[lutris]\npga_path = relative.db\n",
    );
    let (games, report) = discovery::discover(&host, &paths(), &enabled("lutris-native"));
    assert!(games.is_empty());
    assert!(
        report
            .coverage
            .iter()
            .any(|g| g.issue == CollectionIssue::UnsafePath)
    );
}

#[test]
fn lutris_ambiguous_or_unsupported_indexes_do_not_fall_back_to_orphan_files() {
    let mut host = Memory::default();
    let db = Path::new("/fixture/data/lutris/pga.db");
    host.put(
        "/fixture/data/lutris/games/active.yml",
        "runner: wine\ngame:\n  exe: /fixture/game/Game.exe\n",
    );
    host.put(db, lutris_database(&[("Current", "active", 1)]));
    for suffix in ["-wal", "-shm", "-journal"] {
        let sidecar = PathBuf::from(format!("{}{suffix}", db.display()));
        host.put(&sidecar, b"");
        let (games, report) = discovery::discover(&host, &paths(), &enabled("lutris-native"));
        assert!(games.is_empty());
        assert!(
            report.coverage.iter().any(
                |g| g.source == "lutris.library_index" && g.issue == CollectionIssue::Ambiguous
            )
        );
        host.files.remove(&sidecar);
    }
    host.put(db, b"not sqlite");
    let (games, report) = discovery::discover(&host, &paths(), &enabled("lutris-native"));
    assert!(games.is_empty());
    assert!(
        report
            .coverage
            .iter()
            .any(|g| g.issue == CollectionIssue::UnsupportedFormat)
    );
    assert_eq!(
        super::lutris_library::decode(&lutris_database(&[("A", "same", 1), ("B", "same", 1)])),
        Err(CollectionIssue::Ambiguous)
    );
    for config in ["../escape", "/absolute", "bad/name", "", ".", ".."] {
        assert_eq!(
            super::lutris_library::decode(&lutris_database(&[("A", config, 1)])),
            Err(CollectionIssue::UnsafePath)
        );
    }
    let mut wal = lutris_database(&[("A", "active", 1)]);
    wal[18..20].copy_from_slice(&[2, 2]);
    assert_eq!(
        super::lutris_library::decode(&wal),
        Err(CollectionIssue::UnsupportedFormat)
    );
    for ddl in [
        "CREATE VIEW games AS SELECT 'A' AS name,'active' AS configpath,1 AS installed",
        "CREATE TABLE games(name TEXT,configpath TEXT, installed INTEGER, bad TEXT GENERATED ALWAYS AS (name || 'x'))",
    ] {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch(ddl).unwrap();
        assert_eq!(
            super::lutris_library::decode(&db.serialize(rusqlite::MAIN_DB).unwrap()),
            Err(CollectionIssue::UnsupportedFormat)
        );
    }
}

#[test]
fn lutris_database_projection_is_bounded_and_rejects_truncation() {
    let bytes = lutris_database(&[("Current", "active", 1)]);
    for length in [0, 15, 100, 512, bytes.len() - 1] {
        assert!(super::lutris_library::decode(&bytes[..length]).is_err());
    }
    assert_eq!(
        super::lutris_library::decode(&vec![0; 16 * 1024 * 1024 + 1]),
        Err(CollectionIssue::TooLarge)
    );
    let names: Vec<_> = (0..4097).map(|i| format!("game-{i}")).collect();
    let rows: Vec<_> = names
        .iter()
        .map(|n| ("Same title", n.as_str(), 1))
        .collect();
    assert_eq!(
        super::lutris_library::decode(&lutris_database(&rows)),
        Err(CollectionIssue::Limit)
    );
}

#[test]
fn changing_lutris_library_snapshot_is_discarded() {
    struct Changing<'a> {
        first: &'a Memory,
        second: &'a Memory,
        reads: std::cell::Cell<usize>,
    }
    impl Host for Changing<'_> {
        fn read(&self, path: &Path, limit: u64) -> Result<Data, CollectionIssue> {
            let count = self.reads.get();
            self.reads.set(count + 1);
            if count == 0 {
                self.first.read(path, limit)
            } else {
                self.second.read(path, limit)
            }
        }
        fn list(&self, path: &Path) -> Result<Vec<Entry>, CollectionIssue> {
            self.first.list(path)
        }
        fn resolve_root(&self, path: &Path) -> Result<PathBuf, CollectionIssue> {
            self.first.resolve_root(path)
        }
    }
    let mut first = Memory::default();
    let mut second = Memory::default();
    let path = Path::new("/fixture/library/pga.db");
    first.put(path, lutris_database(&[("Old", "active", 1)]));
    second.put(path, lutris_database(&[("New", "active", 1)]));
    let host = Changing {
        first: &first,
        second: &second,
        reads: std::cell::Cell::new(0),
    };
    assert!(matches!(
        super::lutris_library::read(&host, path),
        Err(CollectionIssue::Changed)
    ));
}

#[test]
fn lutris_hidden_library_entries_are_excluded_and_visibility_is_revalidated() {
    let mut host = Memory::default();
    let rows = [
        ("World Of Warcraft", "wow-visible", 1),
        ("World Of Warcraft", "wow-hidden", 1),
        ("Battle.net", "battlenet", 1),
    ];
    host.put(
        "/fixture/data/lutris/pga.db",
        lutris_database_with_hidden(&rows, &["wow-hidden"]),
    );
    for config in ["wow-visible", "wow-hidden", "battlenet"] {
        host.put(
            format!("/fixture/data/lutris/games/{config}.yml"),
            format!("runner: wine\ngame:\n  exe: /fixture/{config}/Game.exe\n"),
        );
    }
    let (games, report) = discovery::discover(&host, &paths(), &enabled("lutris-native"));
    assert_eq!(games.len(), 2, "{:?}", report.coverage);
    assert_eq!(
        games
            .iter()
            .filter(|g| g.title == "World Of Warcraft")
            .count(),
        1
    );
    assert!(
        !host
            .opened
            .borrow()
            .iter()
            .any(|p| p.ends_with("wow-hidden.yml"))
    );
    let game = games
        .iter()
        .find(|g| g.local_id == "wow-visible.yml")
        .unwrap();
    host.put(
        "/fixture/data/lutris/pga.db",
        lutris_database_with_hidden(&rows, &["wow-hidden", "wow-visible"]),
    );
    host.opened.borrow_mut().clear();
    let config = adapters::collect(&mut Collector::new(&host), &paths(), game);
    assert!(config.identity_changed);
    assert!(!host.opened.borrow().contains(&game.index));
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
            "C012", "C013", "C014"
        ]
    );
    // Computed from the pre-plan source metadata at d7ec203, not regenerated by tests.
    assert_eq!(
        format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&sources).unwrap())
        ),
        "17874ffaf572efcfdf220a56d8f3815a5b5824f1c89e7c7ea72053612d544da2"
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
