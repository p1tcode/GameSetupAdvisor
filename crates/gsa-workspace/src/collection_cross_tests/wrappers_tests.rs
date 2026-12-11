use super::*;
use gsa_collect::collection::test_fixtures::*;
use gsa_collect::collection::{
    adapters::Configuration,
    io::FileInfo,
    wrappers::{WrapperFile, WrapperLocation},
};

struct WithMetadata<'a> {
    memory: &'a Memory,
    metadata: BTreeMap<PathBuf, Result<FileInfo, CollectionIssue>>,
    inspected: RefCell<Vec<PathBuf>>,
}
impl Host for WithMetadata<'_> {
    fn read(&self, path: &Path, limit: u64) -> Result<Data, CollectionIssue> {
        self.memory.read(path, limit)
    }
    fn list(&self, path: &Path) -> Result<Vec<Entry>, CollectionIssue> {
        self.memory.list(path)
    }
    fn resolve_root(&self, path: &Path) -> Result<PathBuf, CollectionIssue> {
        self.memory.resolve_root(path)
    }
    fn file_info(&self, path: &Path) -> Result<FileInfo, CollectionIssue> {
        self.inspected.borrow_mut().push(path.into());
        self.metadata
            .get(path)
            .copied()
            .unwrap_or(Err(CollectionIssue::NotCollected))
    }
}

#[test]
fn explicit_wrapper_failures_withhold_setup_but_name_candidates_do_not_establish_selection() {
    for (command, location, blocks) in [
        ("/usr/bin/gamemoderun", WrapperLocation::ExplicitPath, true),
        ("gamemoderun", WrapperLocation::HostCandidate, false),
    ] {
        let memory = Memory::default();
        let host = WithMetadata {
            memory: &memory,
            metadata: [(
                PathBuf::from("/usr/bin/gamemoderun"),
                Err(CollectionIssue::Missing),
            )]
            .into(),
            inspected: RefCell::new(Vec::new()),
        };
        let mut config = Configuration::default();
        chain::collect(
            &mut Collector::new(&host),
            &mut config,
            &format!("PROTON_VKD3D_LOWLATENCY=1 {command} %command%"),
            Path::new("/fixture/game"),
            "steam.launch_options",
        );
        assert_eq!(config.wrapper_files.len(), 1);
        assert_eq!(config.wrapper_files[0].location, location);
        assert_eq!(config.wrapper_files[0].blocks_setup(), blocks);
        let mut report = gsa_advice::test_fixtures::low_latency_example();
        // The retained file observation is sufficient even when an older/imported
        // capture does not carry its matching diagnostic.
        report.launch.wrapper_files = config.wrapper_files;
        report.launch.chain = config.chain;
        assert_eq!(
            gsa_collect::collection::low_latency::setup(&report, EnvironmentKey::Vkd3dLowLatency)
                .is_none(),
            blocks
        );
        let view = crate::ReportView::project(report, crate::AttemptToken(410)).unwrap();
        let row = view
            .settings
            .iter()
            .find(|r| r.detail.id.contains(":wrapper-file:"))
            .unwrap();
        assert_eq!(row.priority, crate::FindingPriority::None);
        assert!(row.change(false).is_none());
        assert_eq!(row.card_summary(false).status, "Host file check");
    }
}

#[test]
fn relative_wrappers_remain_candidates_and_private_paths_never_enter_reports() {
    for (command, location, blocks) in [
        ("./bgmod", WrapperLocation::GameDirectoryCandidate, false),
        (
            "/fixture/PRIVATE/bgmod",
            WrapperLocation::ExplicitPath,
            true,
        ),
    ] {
        let mut memory = Memory::default();
        memory.put(
            "/fixture/PRIVATE/bgmod.conf",
            "[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nPROTON_VKD3D_LOWLATENCY=1\n",
        );
        let host = WithMetadata {
            memory: &memory,
            metadata: [(
                PathBuf::from("/fixture/PRIVATE/bgmod"),
                Err(CollectionIssue::Missing),
            )]
            .into(),
            inspected: RefCell::new(Vec::new()),
        };
        let mut config = Configuration::default();
        chain::collect(
            &mut Collector::new(&host),
            &mut config,
            &format!("{command} %command%"),
            Path::new("/fixture/PRIVATE"),
            "steam.launch_options",
        );
        assert_eq!(config.wrapper_files[0].location, location);
        assert_eq!(config.wrapper_files[0].blocks_setup(), blocks);
        let serialized = serde_json::to_string(&config.wrapper_files).unwrap();
        assert!(!serialized.contains("PRIVATE") && !serialized.contains("/fixture"));
        assert!(
            !config.wrapper_files[0]
                .facts()
                .join("\n")
                .contains("PRIVATE")
        );
    }
}

#[test]
fn malformed_or_argument_only_commands_never_probe_candidate_executables() {
    let memory = Memory::default();
    let host = WithMetadata {
        memory: &memory,
        metadata: BTreeMap::new(),
        inspected: RefCell::new(Vec::new()),
    };
    for text in [
        "/usr/bin/gamemoderun",
        "unknown %command%",
        "gamemoderun PROTON_NO_FSYNC=1 %command%",
        "$(PRIVATE) %command%",
    ] {
        chain::collect(
            &mut Collector::new(&host),
            &mut Configuration::default(),
            text,
            Path::new("/fixture/game"),
            "steam.launch_options",
        );
        assert!(host.inspected.borrow().is_empty(), "{text}");
    }
}

#[test]
fn metadata_checks_mode_without_reading_or_executing_file_contents() {
    use std::os::unix::fs::PermissionsExt;
    let temporary = tempfile::tempdir().unwrap();
    let path = temporary.path().join("unexecuted");
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(8 * 1024 * 1024 * 1024).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let host = ReadOnly::new(None);
    let info = host.file_info(&path).unwrap();
    assert_eq!(info.bytes, 8 * 1024 * 1024 * 1024);
    assert!(!info.executable_bits);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(host.file_info(&path).unwrap().executable_bits);
    let mut config = Configuration::default();
    wrappers::collect(
        &mut Collector::new(&host),
        &mut config,
        Wrapper::Goverlay,
        WrapperLocation::ExplicitPath,
        &path,
    );
    assert!(!config.wrapper_files[0].blocks_setup());
    assert!(
        config.wrapper_files[0]
            .facts()
            .iter()
            .any(|f| f.contains("do not prove"))
    );
}

#[test]
fn wrapper_capture_compatibility_and_history_keep_file_changes_separate_from_settings() {
    use crate::history::{ComparisonView, DifferenceArea, tests::snapshot};
    let mut report = crate::tests::capture();
    let old = snapshot(report.clone(), 1000);
    let json = serde_json::to_string(&old).unwrap();
    assert!(!json.contains("wrapper_files"));
    report.launch.wrapper_files.push(WrapperFile {
        wrapper: Wrapper::Goverlay,
        location: WrapperLocation::ExplicitPath,
        bytes: None,
        executable_bits: None,
        issue: Some(CollectionIssue::Missing),
    });
    let before = snapshot(report.clone(), 2000);
    report.launch.wrapper_files[0].bytes = Some(100);
    report.launch.wrapper_files[0].executable_bits = Some(true);
    report.launch.wrapper_files[0].issue = None;
    let after = snapshot(report, 3000);
    let json = serde_json::to_vec(&after).unwrap();
    let restored: gsa_snapshots::Snapshot = serde_json::from_slice(&json).unwrap();
    assert_eq!(serde_json::to_vec(&restored).unwrap(), json);
    let comparison = ComparisonView::project(&before, &after).unwrap();
    assert_eq!(comparison.rows.len(), 1);
    assert_eq!(comparison.rows[0].area, DifferenceArea::Components);
    assert!(comparison.rows[0].title.contains("bgmod"));
}

#[test]
fn gsa_run_collects_cascading_profiles_unsets_prior_env_and_fails_closed_on_corrupt_json() {
    use gsa_launch::launch_profile::{GsaLaunchProfile, GsaProfileStore, GsaWrapper};

    let tmp = tempfile::tempdir().unwrap();
    let xdg_config = tmp.path().join("config");
    let store = GsaProfileStore::with_root(xdg_config.join("gamesetupadvisor/launch"));

    let mut global = GsaLaunchProfile::new_empty();
    global.env.insert("PROTON_USE_NTSYNC".into(), "1".into());
    global.env.insert("PROTON_USE_PIPEWIRE".into(), "1".into());
    global.wrappers.push(GsaWrapper::GamePerformance);
    store.save_global(&global).unwrap();

    let mut per_game = GsaLaunchProfile::new_empty();
    per_game.env.insert("PROTON_USE_NTSYNC".into(), "0".into());
    per_game.unset.insert("PROTON_USE_WINED3D".into());
    store.save_game("steam-native-123-abcd", &per_game).unwrap();

    let host = ReadOnly::new(None);
    let mut c = Collector::new(&host);
    c.config_dir = Some(xdg_config.clone());
    c.home_dir = Some(tmp.path().to_path_buf());
    let mut config = Configuration::default();
    chain::collect(
        &mut c,
        &mut config,
        "PROTON_USE_WINED3D=1 gsa-run --game steam-native-123-abcd -- %command%",
        tmp.path(),
        "steam.launch_options",
    );
    assert_eq!(config.chain.status, ChainStatus::Supported);
    assert!(config.chain.wrappers.contains(&Wrapper::GsaRun));
    assert!(config.chain.wrappers.contains(&Wrapper::GamePerformance));
    assert_eq!(
        config.chain.gsa_profile_id.as_deref(),
        Some("steam-native-123-abcd")
    );
    // Unset cleared PROTON_USE_WINED3D from Steam launch options
    assert!(
        !config
            .profile
            .environment
            .contains_key(&gsa_core::model::EnvironmentKey::UseWined3d)
    );
    // Per-game override won for PROTON_USE_NTSYNC, global inherited for PROTON_USE_PIPEWIRE
    let ntsync = config
        .tuning_declarations
        .get("PROTON_USE_NTSYNC")
        .expect("PROTON_USE_NTSYNC collected");
    assert_eq!(ntsync.source, "gsa.game");
    assert_eq!(ntsync.value, gsa_advice::advice::Value::Integer(0));
    let pipewire = config
        .tuning_declarations
        .get("PROTON_USE_PIPEWIRE")
        .expect("PROTON_USE_PIPEWIRE collected");
    assert_eq!(pipewire.source, "gsa.global");
    assert_eq!(pipewire.value, gsa_advice::advice::Value::Integer(1));

    // Lutris/Heroic bare auto-detect prefix wrapper syntax parses cleanly using game_key
    let mut prefix_config = Configuration::default();
    let mut c2 = Collector::new(&host);
    c2.config_dir = Some(xdg_config.clone());
    c2.game_key = Some("steam-native-123-abcd".into());
    let tokens = gsa_core::launch::tokens_detail("gsa-run").unwrap();
    assert!(chain::collect_prefix_wrappers(
        &mut c2,
        &mut prefix_config,
        &tokens,
        tmp.path(),
        "lutris.game",
    ));
    assert!(prefix_config.chain.wrappers.contains(&Wrapper::GsaRun));
    assert!(
        prefix_config
            .chain
            .wrappers
            .contains(&Wrapper::GamePerformance)
    );
    assert_eq!(
        prefix_config.chain.gsa_profile_id.as_deref(),
        Some("steam-native-123-abcd")
    );

    // Steam bare `gsa-run %command%` auto-detects using game_key
    let mut steam_auto = Configuration::default();
    let mut c_auto = Collector::new(&host);
    c_auto.config_dir = Some(xdg_config.clone());
    c_auto.game_key = Some("steam-native-123-abcd".into());
    chain::collect(
        &mut c_auto,
        &mut steam_auto,
        "gsa-run %command%",
        tmp.path(),
        "steam.launch_options",
    );
    assert_eq!(steam_auto.chain.status, ChainStatus::Supported);
    assert!(steam_auto.chain.wrappers.contains(&Wrapper::GsaRun));
    assert_eq!(
        steam_auto.tuning_declarations["PROTON_USE_NTSYNC"].value,
        gsa_advice::advice::Value::Integer(0)
    );
    assert_eq!(
        steam_auto.tuning_declarations["PROTON_USE_PIPEWIRE"].value,
        gsa_advice::advice::Value::Integer(1)
    );

    // Corrupt profile fails closed during collection
    std::fs::write(store.global_path(), b"{corrupt").unwrap();
    let mut bad_config = Configuration::default();
    let mut c3 = Collector::new(&host);
    c3.config_dir = Some(xdg_config);
    chain::collect(
        &mut c3,
        &mut bad_config,
        "gsa-run --game steam-native-123-abcd -- %command%",
        tmp.path(),
        "steam.launch_options",
    );
    assert_eq!(bad_config.chain.status, ChainStatus::Unsupported);
    assert!(
        c3.gaps
            .iter()
            .any(|g| g.source == "gsa.launch_profile"
                && g.issue == CollectionIssue::UnsupportedFormat)
    );
}

#[test]
fn gamescope_standard_flags_and_gsa_run_chain_parse_and_fail_closed_on_paths() {
    let tmp = tempfile::tempdir().unwrap();
    let host = ReadOnly::new(None);
    let xdg_config = tmp.path().join("config");
    let launch_dir = xdg_config.join("gamesetupadvisor").join("launch");
    let store = gsa_launch::launch_profile::GsaProfileStore::with_root(launch_dir);
    let mut global = gsa_launch::launch_profile::GsaLaunchProfile::new_empty();
    global.env.insert("PROTON_USE_PIPEWIRE".into(), "1".into());
    store.save_global(&global).unwrap();

    let mut cfg = Configuration::default();
    let mut c = Collector::new(&host);
    c.config_dir = Some(xdg_config.clone());
    c.game_key = Some("steam-native-999-abcd".into());
    chain::collect(
        &mut c,
        &mut cfg,
        "gamescope -f -W 3840 -H 2160 -w 2560 -h 1440 -F fsr --fsr-sharpness 2 --force-grab-cursor --cursor-scale-height 1080 -- gsa-run %command%",
        tmp.path(),
        "steam.launch_options",
    );
    assert_eq!(cfg.chain.status, ChainStatus::Supported);
    assert!(cfg.chain.wrappers.contains(&Wrapper::Gamescope));
    assert!(cfg.chain.wrappers.contains(&Wrapper::GsaRun));
    assert_eq!(cfg.chain.gamescope.len(), 1);
    let (safe, omitted) =
        gsa_collect::collection::safe_gamescope_flags(&cfg.chain.gamescope[0].flags);
    assert!(!omitted, "standard gamescope flags must round-trip cleanly");
    assert_eq!(
        safe,
        vec![
            "-f",
            "-W",
            "3840",
            "-H",
            "2160",
            "-w",
            "2560",
            "-h",
            "1440",
            "-F",
            "fsr",
            "--fsr-sharpness",
            "2",
            "--force-grab-cursor",
            "--cursor-scale-height",
            "1080",
        ]
    );
    assert_eq!(
        cfg.tuning_declarations["PROTON_USE_PIPEWIRE"].value,
        gsa_advice::advice::Value::Integer(1)
    );

    // Path-bearing or unknown gamescope flags must still fail closed.
    for bad in [
        "gamescope --stats-path /tmp/secret.log -- gsa-run %command%",
        "gamescope --cursor /home/user/c.png -- gsa-run %command%",
        "gamescope -F unknown -- gsa-run %command%",
        "gamescope --fsr-sharpness 99 -- gsa-run %command%",
    ] {
        let mut bad_cfg = Configuration::default();
        let mut c_bad = Collector::new(&host);
        c_bad.config_dir = Some(xdg_config.clone());
        chain::collect(
            &mut c_bad,
            &mut bad_cfg,
            bad,
            tmp.path(),
            "steam.launch_options",
        );
        assert_eq!(
            bad_cfg.chain.status,
            ChainStatus::Unsupported,
            "expected fail-closed on {bad}"
        );
    }
}

#[test]
fn gsa_run_profile_synthesizes_gamescope_invocation_for_advisor() {
    use gsa_launch::gamescope_profile::{GamescopeFilter, GamescopeWindowMode, GsaGamescopeConfig};
    use gsa_launch::launch_profile::{GsaLaunchProfile, GsaProfileStore};

    let tmp = tempfile::tempdir().unwrap();
    let host = ReadOnly::new(None);
    let xdg_config = tmp.path().join("config");
    let store = GsaProfileStore::with_root(xdg_config.join("gamesetupadvisor/launch"));

    let mut global = GsaLaunchProfile::new_empty();
    global.gamescope = Some(GsaGamescopeConfig {
        output_width: Some(3840),
        output_height: Some(2160),
        window_mode: Some(GamescopeWindowMode::Fullscreen),
        ..Default::default()
    });
    store.save_global(&global).unwrap();

    let mut per_game = GsaLaunchProfile::new_empty();
    per_game.gamescope = Some(GsaGamescopeConfig {
        enabled: Some(true),
        nested_width: Some(2560),
        nested_height: Some(1440),
        upscaler_filter: Some(GamescopeFilter::Fsr),
        sharpness: Some(2),
        mangoapp: Some(true),
        ..Default::default()
    });
    store
        .save_game("steam-native-2272360-abcd", &per_game)
        .unwrap();

    let mut cfg = Configuration::default();
    let mut c = Collector::new(&host);
    c.config_dir = Some(xdg_config);
    c.game_key = Some("steam-native-2272360-abcd".into());
    chain::collect(
        &mut c,
        &mut cfg,
        "gsa-run %command%",
        tmp.path(),
        "steam.launch_options",
    );
    assert_eq!(cfg.chain.status, ChainStatus::Supported);
    assert!(cfg.chain.wrappers.contains(&Wrapper::GsaRun));
    assert!(cfg.chain.wrappers.contains(&Wrapper::Gamescope));
    assert_eq!(cfg.chain.gamescope.len(), 1);
    assert_eq!(
        cfg.chain.gamescope[0].source_label(),
        "GSA per-game launch profile"
    );
    assert!(cfg.chain.gamescope[0].mangoapp_requested);
}
