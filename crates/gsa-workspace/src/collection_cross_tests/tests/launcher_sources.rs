use super::*;
use gsa_collect::collection::test_fixtures::*;
use gsa_collect::collection::{graphics_config, proton_config};
use serde_json::json;
use std::time::Duration;

#[test]
fn cyberpunk_reads_only_the_selected_users_graphics_file_and_tracks_replacement_clues() {
    let mut host = Memory::default();
    steam(&mut host);
    let mut game = selected(&host, "steam-native");
    game.local_id = "1091500".into();
    let prefix = Path::new("/fixture/gameprefix");
    let mut config = adapters::Configuration {
        prefix: Some(prefix.into()),
        execution: Execution {
            platform: LaunchPlatform::Windows,
            ..Default::default()
        },
        ..Default::default()
    };
    let saved = br#"{"data":[{"group_name":"/graphics/presets","options":[{"name":"FrameGeneration","type":"string_list","value":"DLSS"},{"name":"DLSS_MultiFrameGeneration","type":"string_list","value":"x4"}]}]}"#;
    host.put(
        game.installation
            .join("r6/config/settings/platform/pc/options.json"),
        saved,
    );
    host.put(game.installation.join("bin/x64/nvngx_dlssg.dll"), "fixture");
    host.put(prefix.join("placeholder"), "fixture");
    let mut c = Collector::new(&host);
    cyberpunk::collect(&mut c, &game, &mut config);
    assert!(!config.game_probes.contains_key("cyberpunk"));
    assert!(
        c.gaps
            .iter()
            .any(|g| g.source == cyberpunk::SOURCE && g.issue == CollectionIssue::Missing)
    );
    let file = prefix.join(
        "drive_c/users/steamuser/AppData/Local/CD Projekt Red/Cyberpunk 2077/UserSettings.json",
    );
    host.put(&file, saved);
    for replacement in [false, true] {
        if replacement {
            host.put(game.installation.join("bin/x64/OptiScaler.ini"), "fixture");
        }
        let mut c = Collector::new(&host);
        cyberpunk::collect(&mut c, &game, &mut config);
        let Some(gsa_collect::collection::GameProbe::Cyberpunk(settings)) =
            config.game_probes.remove("cyberpunk")
        else {
            panic!("expected cyberpunk game probe");
        };
        assert_eq!(settings.display(), "DLSS · 4×");
        assert_eq!(settings.replacement_detected, Some(replacement));
        assert!(
            c.observations
                .iter()
                .any(|o| o.source == cyberpunk::SOURCE && o.sha256.is_some())
        );
    }
    host.opened.borrow_mut().clear();
    game.local_id = "730".into();
    cyberpunk::collect(&mut Collector::new(&host), &game, &mut config);
    assert!(host.opened.borrow().is_empty());
}

#[test]
fn session_log_import_is_explicit_guarded_and_never_promotes_current_facts() {
    let mut host = Memory::default();
    steam(&mut host);
    let game = selected(&host, "steam-native");
    let path = Path::new("/fixture/PRIVATE/session.txt");
    host.put(game.installation.join("sentinel"), "fixture");
    let sample = include_str!("../../../../../tests/fixtures/proton-session.txt").replace(
        "SteamGameId: 730",
        &format!("SteamGameId: {}", game.local_id),
    );
    host.put(path, sample);
    let baseline = analyze_guarded_observed(
        &game,
        &paths(),
        &game.installation,
        &gsa_collect::guard::test_guard(None),
        &host,
        &mut |_| {},
    )
    .unwrap();
    assert!(!host.opened.borrow().contains(&path.into()));
    let imported = analyze_guarded_with_log(
        &game,
        &paths(),
        &game.installation,
        &gsa_collect::guard::test_guard(None),
        &host,
        &mut |_| {},
        Some(path),
    )
    .unwrap();
    assert!(
        imported
            .inspection
            .session_log
            .as_ref()
            .unwrap()
            .reflex
            .enabled_call_seen
    );
    for (a, b) in [
        (
            serde_json::to_value(&baseline.launch.facts).unwrap(),
            serde_json::to_value(&imported.launch.facts).unwrap(),
        ),
        (
            serde_json::to_value(&baseline.assessment.settings).unwrap(),
            serde_json::to_value(&imported.assessment.settings).unwrap(),
        ),
        (
            serde_json::to_value(&baseline.assessment.advice).unwrap(),
            serde_json::to_value(&imported.assessment.advice).unwrap(),
        ),
    ] {
        assert_eq!(
            a, b,
            "historical evidence cannot silently change current conclusions"
        );
    }
    assert!(
        !serde_json::to_string(&imported)
            .unwrap()
            .contains("PRIVATE")
    );
    host.opened.borrow_mut().clear();
    let blocked = analyze_guarded_with_log(
        &game,
        &paths(),
        &game.installation,
        &gsa_collect::guard::test_guard(Some(Duration::ZERO)),
        &host,
        &mut |_| {},
        Some(path),
    )
    .unwrap();
    assert!(blocked.inspection.session_log.is_none() && host.opened.borrow().is_empty());
    let mut collector = Collector::new(&host);
    let mut wrong_game = game.clone();
    wrong_game.local_id = "731".into();
    assert!(session_log::collect(&mut collector, &wrong_game, path).is_none());
    assert_eq!(
        collector.gaps.last().unwrap().issue,
        CollectionIssue::GameMismatch
    );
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
    assert_eq!(formats::vdf(b"a b [$LINUX]").unwrap(), json!({"a": "b"}));
    assert_eq!(formats::vdf(b"a b [!$LINUX]").unwrap(), json!({}));
    assert_eq!(formats::vdf(b"a b A c").unwrap(), json!({"a": "c"}));
    assert!(formats::vdf_strict(b"a b A c").is_err());
    for text in ["a { b c", "a }"] {
        assert!(formats::vdf(text.as_bytes()).is_err());
    }
    assert_eq!(
        formats::yaml(b"x: [1, 2]").unwrap(),
        json!({"x": ["1", "2"]})
    );
    assert_eq!(formats::yaml(b"x:\n- one").unwrap(), json!({"x": ["one"]}));
    assert_eq!(formats::yaml(b"x: a: b").unwrap(), json!({"x": "a: b"}));
    for text in [
        "x: !include foo",
        "x: &anchor foo",
        "x: *anchor",
        "x: a\nx: b",
        "x: a\n---\ny: b",
        "x: 'unclosed",
        "x: 'a'b'",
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
    assert_eq!(report.instances.len(), INSTANCE_IDS.len());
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
        include_str!("../../../../../tests/fixtures/steam/localconfig.vdf")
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
                Some(SettingValue::Boolean(true))
            );
            assert_eq!(
                value(&config, EnvironmentKey::LowLatencyOffset),
                Some(SettingValue::Integer(3))
            );
            assert_eq!(
                config.sources[&EnvironmentKey::Vkd3dLowLatency],
                "faugus.environment"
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
        include_bytes!("../../../../../tests/fixtures/lutris/0.5.22/game.yml"),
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
        include_bytes!("../../../../../tests/fixtures/heroic/2.22.4/installed.json"),
    );
    host.put("/fixture/config/heroic/config.json",br#"{"version":"v0","defaultSettings":{"enviromentOptions":[{"key":"VKD3D_LOW_LATENCY_OFFSET","value":"2"}]}}"#);
    let game_path = "/fixture/config/heroic/GamesConfig/Synthetic.json";
    host.put(
        game_path,
        include_bytes!("../../../../../tests/fixtures/heroic/2.22.4/game.json"),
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
            "/fixture/share/hwdata/pci.ids",
            format!("{}  Synthetic vendor\n\t1234  Synthetic GPU\n", &pci[2..]),
        );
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
        assert_eq!(system.gpus[0].name.as_ref().unwrap().label, "Synthetic GPU");
        assert_eq!(system.gpus[0].driver_version.as_deref(), Some("123.4"));
        assert_eq!(system.kernel.as_deref(), Some("7.0.1"));
        assert_eq!(system.vulkan_manifest_api_versions, vec!["1.4.0"]);
        assert!(!serde_json::to_string(&system).unwrap().contains("private"));
    }
}

#[test]
fn gpu_names_use_a_bounded_installed_database_and_do_not_merge_ambiguous_sources() {
    let wanted = [(0x10de, 0x1234)];
    let mut host = Memory::default();
    host.put(
        "/fixture/share/misc/pci.ids",
        "10de  Synthetic vendor\n\t1234  Synthetic GPU\n",
    );
    let mut c = Collector::new(&host);
    let names = gpu_names::collect(&mut c, &paths(), &wanted);
    assert_eq!(names[&wanted[0]].source, GpuNameSource::Misc);
    assert!(
        c.observations
            .iter()
            .any(|o| o.source == "gpu.names.misc" && o.sha256.is_some())
    );
    assert!(c.gaps.is_empty());

    host.put(
        "/fixture/share/hwdata/pci.ids",
        "10de  Vendor\n\t1234  First\n\t1234  Second\n",
    );
    let mut c = Collector::new(&host);
    assert!(gpu_names::collect(&mut c, &paths(), &wanted).is_empty());
    assert!(c.gaps.iter().any(|g| g.issue == CollectionIssue::Ambiguous));
    assert!(!c.observations.iter().any(|o| o.source == "gpu.names.misc"));

    host.put(
        "/fixture/share/hwdata/pci.ids",
        vec![b'x'; 4 * 1024 * 1024 + 1],
    );
    let mut c = Collector::new(&host);
    assert!(gpu_names::collect(&mut c, &paths(), &wanted).is_empty());
    assert!(c.gaps.iter().any(|g| g.issue == CollectionIssue::TooLarge));
    host.opened.borrow_mut().clear();
    assert!(gpu_names::collect(&mut Collector::new(&host), &paths(), &[]).is_empty());
    assert!(host.opened.borrow().is_empty());
}

#[test]
fn read_boundary_refuses_symlinks_limits_and_cancelled_guards() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("config");
    std::fs::write(&file, b"safe").unwrap();
    std::os::unix::fs::symlink(&file, dir.path().join("link")).unwrap();
    let host = ReadOnly::new(None);
    assert_eq!(host.read(&file, 4).unwrap().bytes, b"safe");
    assert_eq!(host.file_info(&file).unwrap().bytes, 4);
    assert!(matches!(
        host.read(&file, 3),
        Err(CollectionIssue::TooLarge)
    ));
    assert!(matches!(
        host.read(&dir.path().join("link"), 4),
        Err(CollectionIssue::UnsafePath)
    ));
    assert!(matches!(
        host.file_info(&dir.path().join("link")),
        Err(CollectionIssue::UnsafePath)
    ));
    let guard = gsa_collect::guard::test_guard(Some(Duration::ZERO));
    assert!(guard.reason().is_some());
    assert!(matches!(
        ReadOnly::new(Some(&guard)).read(&file, 4),
        Err(CollectionIssue::Cancelled)
    ));
    assert!(matches!(
        ReadOnly::new(Some(&guard)).file_info(&file),
        Err(CollectionIssue::Cancelled)
    ));
    assert!(matches!(
        ReadOnly::new(Some(&guard)).stream(&file, &mut |_| panic!("blocked guard must not read")),
        Err(CollectionIssue::Cancelled)
    ));
}

#[test]
fn blocked_automatic_report_has_no_collected_evidence() {
    let mut host = Memory::default();
    steam(&mut host);
    let game = selected(&host, "steam-native");
    let guard = gsa_collect::guard::test_guard(Some(Duration::ZERO));
    let report = analyze_guarded(&game, &paths(), Path::new("/synthetic/game"), &guard).unwrap();
    assert_eq!(report.status, AnalysisStatus::Blocked);
    assert!(report.evidence.observations.is_empty());
    assert!(report.inspection.binaries.is_empty());
    assert!(report.configuration.nvapi.copies.is_empty());
    assert!(report.configuration.nvapi.declarations.is_empty());
    assert!(report.launch.facts.environment.is_empty());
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
    let mut config = adapters::Configuration {
        prefix: Some("/fixture/prefix".into()),
        runner: Some("/fixture/runner".into()),
        ..Default::default()
    };
    let guard = gsa_collect::guard::test_guard(None);
    let mut c = Collector::new(&UnreadableDirectories);
    assert!(
        gsa_collect::collection::selection::collect(&mut c, &game, &mut config, &guard).is_empty()
    );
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
            include_bytes!("../../../../../tests/fixtures/lutris/0.5.22/game.yml"),
        );
        host.put(
            "/fixture/config/heroic/legendaryConfig/legendary/installed.json",
            include_bytes!("../../../../../tests/fixtures/heroic/2.22.4/installed.json"),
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

#[test]
fn presentation_text_redacts_crafted_runner_selection_name_and_system_kernel() {
    let mut report = gsa_advice::test_fixtures::advice_report_fixture(999_999, false);
    report.runner.selection = Some(RunnerSelection {
        name: "/home/secretuser/Proton@account/$API_TOKEN/<script>".into(),
        source: "steam.global_mapping".into(),
        installation_found: true,
    });
    report.system.kernel = Some("6.14.0-/PRIVATE-INSTALL/$API_TOKEN".into());
    report.system.session = Some("/private/session".into());

    let rendered = gsa_collect::collection::text(&report);
    for secret in [
        "secretuser",
        "@account",
        "$API_TOKEN",
        "<script>",
        "PRIVATE-INSTALL",
        "/private/session",
    ] {
        assert!(
            !rendered.contains(secret),
            "leaked `{secret}` in:\n{rendered}"
        );
    }
    assert!(rendered.contains("Runner selection: This detail is unavailable."));
    assert!(rendered.contains("System: kernel unknown; session unknown"));

    // Valid values pass through unchanged.
    report.runner.selection.as_mut().unwrap().name = "cachyos-10.0-slr".into();
    report.system.kernel = Some("6.14.2".into());
    report.system.session = Some("wayland".into());
    let valid = gsa_collect::collection::text(&report);
    assert!(valid.contains("Runner selection: cachyos-10.0-slr"));
    assert!(valid.contains("System: kernel 6.14.2; session wayland"));
}

#[test]
fn cross_launcher_real_world_configs_goverlay_steam_lutris_heroic_faugus() {
    // 1. GOverlay 2.0 [Wrappers] + RADV_PERFTEST=rt,emulate_rt + MANGOHUD_CONFIG in [Env]
    let mut host = Memory::default();
    host.put(
        "/fixture/data/Steam/steamapps/appmanifest_730.acf",
        r#""AppState" { "appid" "730" "name" "Counter-Strike 2" "installdir" "CS2" }"#,
    );
    host.put("/fixture/data/Steam/steamapps/common/CS2/game.exe", "exe");
    // Anonymous userdata/0 alongside a single real user must NOT trigger Ambiguous.
    host.put(
        "/fixture/data/Steam/userdata/0/config/localconfig.vdf",
        r#""UserLocalConfigStore" { "Software" { "Valve" { "Steam" { "apps" {} } } } }"#,
    );
    host.put(
        "/fixture/data/Steam/userdata/12345/config/localconfig.vdf",
        r#""UserLocalConfigStore" { "Software" { "Valve" { "Steam" { "apps" { "730" { "LaunchOptions" "/fixture/config/goverlay/global/bgmod %command%" } } } } } }"#,
    );
    host.put("/fixture/config/goverlay/global/bgmod", "bgmod");
    host.put(
        "/fixture/config/goverlay/global/bgmod.conf",
        "[Config]\nGOVERLAY_TWEAKS=1\nGOVERLAY_MANGOHUD=1\nGOVERLAY_OPTISCALER=1\n[Env]\nRADV_PERFTEST=rt,emulate_rt\nMANGOHUD_CONFIG=fps_limit=120\n[Wrappers]\ngame-performance=1\n",
    );
    // Secondary unmounted Steam library in libraryfolders.vdf must record a gap without aborting.
    host.put(
        "/fixture/data/Steam/steamapps/libraryfolders.vdf",
        r#""libraryfolders" { "0" { "path" "/fixture/data/Steam" } "1" { "path" "/mnt/unmounted-drive/SteamLibrary" } }"#,
    );
    let steam_game = selected(&host, "steam-native");
    let mut c = Collector::new(&host);
    let steam_cfg = adapters::collect(&mut c, &paths(), &steam_game);
    assert!(
        !c.gaps.iter().any(|g| g.source == "steam.account_selection"),
        "userdata/0 must be skipped, gaps: {:?}",
        c.gaps
    );
    assert_eq!(
        steam_cfg
            .goverlay_profiles
            .first()
            .and_then(|p| p.selected.game_performance),
        Some(environment::GoverlayPerformance::FlagOrOne)
    );
    assert_eq!(
        steam_cfg.tools.get("goverlay.GOVERLAY_OPTISCALER"),
        Some(&SettingValue::Boolean(true))
    );
    assert!(steam_cfg.graphics_configuration.iter().any(|d| {
        d.key == graphics_config::Key::RadvPerftest
            && d.issue.is_none()
            && d.value.as_deref() == Some("rt,emulate_rt")
    }));
    assert_eq!(
        steam_cfg
            .tool_environment
            .get("MANGOHUD_CONFIG")
            .map(String::as_str),
        Some("fps_limit=120")
    );

    // 2. Lutris PyYAML: unquoted -flag, dotted/starred wine.overrides, null values, [] and prefix_command
    let mut lutris_host = Memory::default();
    lutris_host.put(
        "/fixture/config/lutris/games/cyber-game-1700000000.yml",
        "name: Cyber Game\nrunner: wine\ngame:\n  exe: /fixture/game/Game.exe\n  args: -dx12 -novid\nsystem:\n  gamescope: TRUE\n  gamescope_flags: -f --hdr-enabled\n  prefix_command: game-performance\n  prelaunch_command: null\n  env:\n    PROTON_USE_NTSYNC: '1'\n    CLEARED_VAR: null\nwine:\n  dxvk: false\n  overrides:\n    d3d11.dll: n,b\n    '*d3d10': n\n  extra_args: []\n",
    );
    let lutris_game = selected(&lutris_host, "lutris-native");
    let mut lc = Collector::new(&lutris_host);
    let lutris_cfg = adapters::collect(&mut lc, &paths(), &lutris_game);
    assert!(
        !lutris_cfg
            .profile
            .diagnostics
            .contains(&Diagnostic::UnsupportedLaunchSyntax),
        "allowlisted prefix_command and null prelaunch must not mark syntax unsupported"
    );
    assert!(
        lutris_cfg
            .chain
            .wrappers
            .contains(&Wrapper::GamePerformance)
    );
    assert_eq!(
        lutris_cfg.tools.get("gamescope.launcher_requested"),
        Some(&SettingValue::Boolean(true))
    );
    assert!(
        lutris_cfg
            .proton_configuration
            .iter()
            .any(|d| d.key == proton_config::Key::UseNtsync && d.value.as_deref() == Some("1"))
    );

    // Unknown prefix_command executable in Lutris must still mark UnsupportedLaunchSyntax.
    lutris_host.put(
        "/fixture/config/lutris/games/cyber-game-1700000000.yml",
        "name: Cyber Game\nrunner: wine\ngame:\n  exe: /fixture/game/Game.exe\nsystem:\n  prefix_command: /opt/custom-hook.sh --flag\n",
    );
    let lutris_unknown =
        adapters::collect(&mut Collector::new(&lutris_host), &paths(), &lutris_game);
    assert!(
        lutris_unknown
            .profile
            .diagnostics
            .contains(&Diagnostic::UnsupportedLaunchSyntax)
    );

    // 3. Heroic: DLC skipping, missing GamesConfig fallback, built-in toggles, wrapperOptions, gamescope object, Wine bin/wine root
    let mut heroic_host = Memory::default();
    heroic_host.put(
        "/fixture/config/heroic/legendaryConfig/legendary/installed.json",
        r#"{
            "MainGame": { "title": "Main Game", "install_path": "/fixture/heroic/Main", "executable": "bin/Main.exe", "platform": "Windows", "is_dlc": false },
            "BonusDlc": { "title": "Bonus DLC", "install_path": "/fixture/heroic/Main", "executable": "", "platform": "Windows", "is_dlc": true },
            "BrokenEntry": { "title": "Broken", "install_path": "" }
        }"#,
    );
    heroic_host.put(
        "/fixture/config/heroic/config.json",
        r#"{
            "version": "v0",
            "defaultSettings": {
                "wineVersion": { "name": "GE-Proton9-27", "type": "proton", "bin": "/fixture/runners/GE-Proton9-27/proton" },
                "enableWineWayland": true,
                "enableHDR": true,
                "enableWoW64": true,
                "enableFsync": false,
                "enableDXVKFpsLimit": true,
                "DXVKFpsCap": 90,
                "nvidiaPrime": true,
                "gamescope": { "enableHDR": true },
                "wrapperOptions": [ { "exe": "/usr/bin/game-performance", "args": "" } ],
                "enviromentOptions": [
                    { "key": "", "value": "" },
                    { "key": "PROTON_ENABLE_WAYLAND", "value": "0" }
                ]
            }
        }"#,
    );
    let (h_games, h_disc) = discovery::discover(
        &heroic_host,
        &paths(),
        &[("heroic-native".into(), IntegrationPolicy::Enabled)]
            .into_iter()
            .collect(),
    );
    assert_eq!(h_games.len(), 1, "DLC skipped and broken entry isolated");
    assert_eq!(h_games[0].local_id, "MainGame");
    assert!(h_disc.coverage.iter().any(|g| g.source == "heroic.game"));
    // No GamesConfig/MainGame.json exists: must fall back cleanly to defaultSettings.
    let mut hc = Collector::new(&heroic_host);
    let h_cfg = adapters::collect(&mut hc, &paths(), &h_games[0]);
    assert!(
        !h_cfg
            .profile
            .diagnostics
            .contains(&Diagnostic::UnsupportedLaunchSyntax)
    );
    assert!(h_cfg.chain.wrappers.contains(&Wrapper::GamePerformance));
    assert_eq!(
        h_cfg.tools.get("gamescope.launcher_requested"),
        Some(&SettingValue::Boolean(true))
    );
    assert_eq!(
        h_cfg.runner_selection.as_ref().map(|r| r.name.as_str()),
        Some("GE-Proton9-27")
    );
    // Explicit enviromentOptions PROTON_ENABLE_WAYLAND=0 overrides enableWineWayland=true.
    let wayland_decls: Vec<_> = h_cfg
        .proton_configuration
        .iter()
        .filter(|d| d.key == proton_config::Key::EnableWayland)
        .collect();
    assert_eq!(wayland_decls.len(), 2);
    assert_eq!(wayland_decls[0].value.as_deref(), Some("1"));
    assert_eq!(wayland_decls[1].value.as_deref(), Some("0"));
    assert!(
        h_cfg
            .proton_configuration
            .iter()
            .any(|d| d.key == proton_config::Key::EnableHdr && d.value.as_deref() == Some("1"))
    );
    assert!(
        h_cfg
            .proton_configuration
            .iter()
            .any(|d| d.key == proton_config::Key::UseWow64 && d.value.as_deref() == Some("1"))
    );
    assert!(
        h_cfg
            .proton_configuration
            .iter()
            .any(|d| d.key == proton_config::Key::NoFsync && d.value.as_deref() == Some("1"))
    );
    assert!(
        h_cfg
            .pacing_environment
            .iter()
            .any(|l| l.source == pacing::Source::DxvkFpsEnvironment)
    );

    // Wine runner bin path `<root>/bin/wine` resolves `<root>` (not `<root>/bin`).
    heroic_host.put(
        "/fixture/config/heroic/GamesConfig/MainGame.json",
        r#"{ "version": "v0.1", "MainGame": { "wineVersion": { "name": "Wine-GE-8-26", "type": "wine", "bin": "/fixture/runners/wine-ge/bin/wine" } } }"#,
    );
    heroic_host.put("/fixture/runners/wine-ge/bin/wine", "wine");
    let h_wine_cfg = adapters::collect(&mut Collector::new(&heroic_host), &paths(), &h_games[0]);
    assert_eq!(
        h_wine_cfg.runner.as_deref(),
        Some(Path::new("/fixture/runners/wine-ge"))
    );

    // 4. Faugus: JSON boolean flags in config.json and games.json
    let mut faugus_host = Memory::default();
    faugus_host.put(
        "/fixture/data/faugus-launcher/games.json",
        r#"[{"gameid":"fg1","title":"Faugus Test","path":"/fixture/fg/Game.exe","runner":"Proton-CachyOS","addapp_enabled":true}]"#,
    );
    faugus_host.put(
        "/fixture/config/faugus-launcher/config.json",
        r#"{"wayland-driver":true,"wow64-enabled":true}"#,
    );
    let fg_game = selected(&faugus_host, "faugus-native");
    let fg_cfg = adapters::collect(&mut Collector::new(&faugus_host), &paths(), &fg_game);
    assert!(
        fg_cfg
            .proton_configuration
            .iter()
            .any(|d| d.key == proton_config::Key::EnableWayland && d.value.as_deref() == Some("1"))
    );
    assert!(
        fg_cfg
            .proton_configuration
            .iter()
            .any(|d| d.key == proton_config::Key::UseWow64 && d.value.as_deref() == Some("1"))
    );
    assert!(
        fg_cfg
            .profile
            .diagnostics
            .contains(&Diagnostic::UnsupportedLaunchSyntax),
        "boolean addapp_enabled: true must trigger UnsupportedLaunchSyntax"
    );
}

#[test]
fn c11_parsers_discovery_telemetry_and_chain_degradation() {
    // 1. YAML 1.2 subset: UTF-8 BOM, comments, colons, flow objects/arrays, block scalars, PyYAML lists.
    let mut yaml_bytes = Vec::from("\u{FEFF}".as_bytes());
    yaml_bytes.extend_from_slice(
        b"# top comment\ntitle: Halo: Reach # inline\nitems:\n  - first\n  - nested: val\nflow: { a: one, b: [two, three] }\nliteral: |\n  line1\n  line2\nfolded: >\n  alpha\n  beta\n",
    );
    let parsed_yaml = formats::yaml(&yaml_bytes).unwrap();
    assert_eq!(parsed_yaml["title"], json!("Halo: Reach"));
    assert_eq!(parsed_yaml["items"], json!(["first", { "nested": "val" }]));
    assert_eq!(
        parsed_yaml["flow"],
        json!({ "a": "one", "b": ["two", "three"] })
    );
    assert_eq!(parsed_yaml["literal"], json!("line1\nline2\n"));
    assert_eq!(parsed_yaml["folded"], json!("alpha beta\n"));

    // 2. Hardened VDF: UTF-8 BOM, escapes, duplicate keys, >65_536 tokens.
    let vdf_escaped =
        "\u{FEFF}\"Root\" { \"Msg\" \"a\\nb\\tc\" \"Key\" \"first\" \"Key\" \"second\" }";
    let parsed_vdf = formats::vdf(vdf_escaped.as_bytes()).unwrap();
    assert_eq!(parsed_vdf["root"]["msg"], json!("a\nb\tc"));
    assert_eq!(parsed_vdf["root"]["key"], json!("second"));
    let mut big_vdf = String::from("\"root\" {\n");
    for i in 0..33_000 {
        big_vdf.push_str(&format!("  \"k{i}\" \"v\"\n"));
    }
    big_vdf.push_str("}\n");
    assert!(formats::vdf(big_vdf.as_bytes()).is_ok());

    // 3. Unreal Engine +ArrayKey ini and protonfixes multi-line / non-steam store lookup.
    let ini = b"[/Script/Engine.GameUserSettings]\n+Resolution=1920x1080\n+Resolution=2560x1440\nFrameRateLimit=144.0\n";
    let parsed_ue = gsa_collect::collection::tools::unreal_ini(ini).unwrap();
    assert_eq!(
        parsed_ue
            .get(&(
                "/Script/Engine.GameUserSettings".into(),
                "FrameRateLimit".into()
            ))
            .map(String::as_str),
        Some("144.0")
    );

    // 4. UnknownWrapper graceful degradation: retains env vars while marking Unsupported.
    let mut host = Memory::default();
    let mut c = Collector::new(&host);
    let mut config = adapters::Configuration::default();
    chain::collect(
        &mut c,
        &mut config,
        "MANGOHUD=1 my-custom-wrapper env PROTON_USE_WINED3D=1 %command%",
        Path::new("/fixture/game"),
        "steam.launch_options",
    );
    assert_eq!(config.chain.status, ChainStatus::Unsupported);
    assert!(
        config
            .profile
            .environment
            .get(&EnvironmentKey::UseWined3d)
            .and_then(|f| f.value.as_ref())
            .is_some()
    );

    // 5. Heroic extra fields & minor version warning vs major rejection.
    host.put(
        "/fixture/config/heroic/legendaryConfig/legendary/installed.json",
        include_bytes!("../../../../../tests/fixtures/heroic/2.22.4/installed.json"),
    );
    host.put(
        "/fixture/config/heroic/config.json",
        br#"{"version":"v0.2","defaultSettings":{}}"#,
    );
    host.put(
        "/fixture/config/heroic/GamesConfig/Synthetic.json",
        br#"{"version":"v0.2","Synthetic":{"autoInstallDxvk":true,"enableFSR":true,"launcherArgs":"--foo","gamescope":{"enableUpscaling":true,"fpsLimit":120}}}"#,
    );
    let game = selected(&host, "heroic-native");
    let mut c = Collector::new(&host);
    let heroic_cfg = adapters::collect(&mut c, &paths(), &game);
    assert!(heroic_cfg.tools.contains_key("heroic.autoInstallDxvk"));
    assert!(heroic_cfg.tools.contains_key("heroic.enableFSR"));
    assert!(heroic_cfg.chain.trailing_args.iter().any(|a| a == "--foo"));
    assert!(!heroic_cfg.chain.gamescope.is_empty());
    assert!(
        c.gaps
            .iter()
            .any(|g| g.issue == CollectionIssue::UnknownVersion)
    );

    // 6. Vulkan driverInfo version extraction & hex driverVersion fallback.
    assert_eq!(
        vulkan_probe::extract_driver_info_version("Mesa 25.0.1 (LLVM 19.1.7)").as_deref(),
        Some("25.0.1")
    );
    assert_eq!(
        vulkan_probe::hex_driver_version("0x06400001").as_deref(),
        Some("25.0.1")
    );

    // 7. Flock policy lock acquire/release does not wedge on dropped lock.
    let tmp = tempfile::tempdir().unwrap();
    let lock_path = tmp.path().join(".integrations.lock");
    let f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .unwrap();
    assert!(rustix::fs::flock(&f, rustix::fs::FlockOperation::LockExclusive).is_ok());
    drop(f);
    let f2 = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .unwrap();
    assert!(rustix::fs::flock(&f2, rustix::fs::FlockOperation::NonBlockingLockExclusive).is_ok());
}
