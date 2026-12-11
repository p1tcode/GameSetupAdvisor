use super::*;
use gsa_collect::collection::test_fixtures::*;

fn setup_ntsync_host(host: &mut Memory) {
    host.put("/fixture/sys/class/misc/ntsync/dev", "10:260\n");
    host.put(
        "/fixture/share/steam/compatibilitytools.d/proton-cachyos-slr/version",
        "1700000000 cachyos-10.0-20261101-slr\n",
    );
    host.put(
        "/fixture/share/steam/compatibilitytools.d/proton-cachyos-slr/proton",
        "if 'PROTON_USE_NTSYNC' in os.environ and 'PROTON_ENABLE_WAYLAND' in os.environ and 'PROTON_LOCAL_SHADER_CACHE' in os.environ:\n    pass\n",
    );
}

#[test]
fn heroic_and_faugus_and_protonpath_set_windows_platform_and_fire_proton_advice() {
    let setup_proton_dir = |host: &mut Memory, dir: &str| {
        host.put(
            format!("{dir}/version"),
            "1700000000 cachyos-10.0-20261101-slr\n",
        );
        host.put(
            format!("{dir}/proton"),
            "if 'PROTON_USE_NTSYNC' in os.environ and 'PROTON_ENABLE_WAYLAND' in os.environ and 'PROTON_LOCAL_SHADER_CACHE' in os.environ:\n    pass\n",
        );
    };

    // 1. Heroic Windows game (explicit platform="Windows" + wineVersion) -> Windows + proton.* rules fire
    {
        let mut host = Memory::default();
        setup_ntsync_host(&mut host);
        setup_proton_dir(&mut host, "/fixture/proton");
        host.put("/fixture/game/game.exe", "MZ");
        host.put(
            "/fixture/config/heroic/legendaryConfig/legendary/installed.json",
            r#"{"Synthetic":{"title":"Synthetic Game","install_path":"/fixture/game","executable":"game.exe","platform":"Windows"}}"#,
        );
        host.put(
            "/fixture/config/heroic/config.json",
            r#"{"version":"v0","defaultSettings":{"enviromentOptions":[]}}"#,
        );
        host.put(
            "/fixture/config/heroic/GamesConfig/Synthetic.json",
            r#"{"version":"v0.1","Synthetic":{"enviromentOptions":[],"wineVersion":{"bin":"/fixture/proton/proton","type":"proton"},"winePrefix":"/fixture/prefix"}}"#,
        );
        let game = selected(&host, "heroic-native");
        let report = analyze_guarded_observed(
            &game,
            &paths(),
            &game.installation,
            &gsa_collect::guard::test_guard(None),
            &host,
            &mut |_| {},
        )
        .unwrap();
        let exec = report.runner.execution.as_ref().unwrap();
        assert_eq!(exec.platform, LaunchPlatform::Windows);
        assert_eq!(exec.compatibility, CompatibilityKind::WindowsCompatibility);
        let advice = report.assessment.advice.as_ref().unwrap();
        assert!(
            advice
                .findings
                .iter()
                .any(|f| f.rule_id == "proton.ntsync" && f.action.is_some()),
            "expected proton.ntsync on live Heroic Windows report: {:?}",
            advice.findings
        );
        assert!(
            advice
                .findings
                .iter()
                .any(|f| f.rule_id == "proton.local_shader_cache" && f.action.is_some())
        );
    }

    // 2. Heroic without installed platform field but with winePrefix/wineVersion -> Windows;
    //    Heroic with platform="Linux" and no per-game wineVersion -> NativeLinux
    {
        let mut host = Memory::default();
        host.put("/fixture/game/game.exe", "MZ");
        host.put(
            "/fixture/config/heroic/legendaryConfig/legendary/installed.json",
            r#"{"Synthetic":{"title":"Synthetic Game","install_path":"/fixture/game","executable":"game.exe"}}"#,
        );
        host.put(
            "/fixture/config/heroic/config.json",
            r#"{"version":"v0","defaultSettings":{"enviromentOptions":[],"winePrefix":"/fixture/global_pfx"}}"#,
        );
        host.put(
            "/fixture/config/heroic/GamesConfig/Synthetic.json",
            r#"{"version":"v0.1","Synthetic":{"enviromentOptions":[]}}"#,
        );
        let game = selected(&host, "heroic-native");
        let config = adapters::collect(&mut Collector::new(&host), &paths(), &game);
        assert_eq!(config.execution.platform, LaunchPlatform::Windows);

        host.put(
            "/fixture/config/heroic/legendaryConfig/legendary/installed.json",
            r#"{"Synthetic":{"title":"Synthetic Linux","install_path":"/fixture/game","executable":"game.exe","platform":"Linux"}}"#,
        );
        let game = selected(&host, "heroic-native");
        let config = adapters::collect(&mut Collector::new(&host), &paths(), &game);
        assert_eq!(config.execution.platform, LaunchPlatform::NativeLinux);
        assert!(config.prefix.is_none());
    }

    // 3. Faugus Proton runner -> Windows + proton.* rules fire; Linux-Native -> NativeLinux
    {
        let mut host = Memory::default();
        setup_ntsync_host(&mut host);
        host.put("/fixture/game/game.exe", "MZ");
        host.put(
            "/fixture/data/faugus-launcher/games.json",
            r#"[{"gameid":"synthetic-id","title":"Faugus Proton","path":"/fixture/game/game.exe","prefix":"/fixture/prefix","runner":"Proton-CachyOS (System)","launch_arguments":"PROTON_ENABLE_WAYLAND=1"}]"#,
        );
        host.put(
            "/fixture/config/faugus-launcher/config.json",
            r#"{"default-runner":"Default"}"#,
        );
        let game = selected(&host, "faugus-native");
        let report = analyze_guarded_observed(
            &game,
            &paths(),
            &game.installation,
            &gsa_collect::guard::test_guard(None),
            &host,
            &mut |_| {},
        )
        .unwrap();
        let exec = report.runner.execution.as_ref().unwrap();
        assert_eq!(exec.platform, LaunchPlatform::Windows);
        assert_eq!(exec.compatibility, CompatibilityKind::WindowsCompatibility);
        let advice = report.assessment.advice.as_ref().unwrap();
        assert!(
            advice
                .findings
                .iter()
                .any(|f| f.rule_id == "proton.ntsync" && f.action.is_some()),
            "expected proton.ntsync on live Faugus Proton report: {:?}",
            advice.findings
        );

        // Default runner without resolved path also reports LaunchPlatform::Windows
        host.put(
            "/fixture/data/faugus-launcher/games.json",
            r#"[{"gameid":"synthetic-id","title":"Faugus Default","path":"/fixture/game/game.exe","prefix":"/fixture/prefix","runner":"Default","launch_arguments":""}]"#,
        );
        let game_def = selected(&host, "faugus-native");
        let cfg_def = adapters::collect(&mut Collector::new(&host), &paths(), &game_def);
        assert_eq!(cfg_def.execution.platform, LaunchPlatform::Windows);
    }

    // 4. PROTONPATH override on Steam and on Faugus Linux-Native preserves LaunchPlatform::Windows
    {
        let mut host = Memory::default();
        setup_ntsync_host(&mut host);
        setup_proton_dir(&mut host, "/fixture/custom_proton");
        steam(&mut host);
        host.put("/fixture/game/game.exe", "MZ");
        host.put(
            "/fixture/data/Steam/userdata/123456/config/localconfig.vdf",
            include_str!("../../../../../tests/fixtures/steam/localconfig.vdf").replace(
                "PROTON_VKD3D_LOWLATENCY=1",
                "PROTONPATH=/fixture/custom_proton",
            ),
        );
        let game = selected(&host, "steam-native");
        host.put(game.installation.join("sentinel"), "fixture");
        let report = analyze_guarded_observed(
            &game,
            &paths(),
            &game.installation,
            &gsa_collect::guard::test_guard(None),
            &host,
            &mut |_| {},
        )
        .unwrap();
        let exec = report.runner.execution.as_ref().unwrap();
        assert_eq!(exec.platform, LaunchPlatform::Windows);
        assert_eq!(exec.compatibility, CompatibilityKind::WindowsCompatibility);
        assert!(
            report
                .assessment
                .advice
                .as_ref()
                .unwrap()
                .findings
                .iter()
                .any(|f| f.rule_id == "proton.ntsync" && f.action.is_some())
        );

        host.put(
            "/fixture/data/faugus-launcher/games.json",
            r#"[{"gameid":"synthetic-id","title":"Faugus Overridden","path":"/fixture/game/game.exe","runner":"Linux-Native","launch_arguments":"PROTONPATH=/fixture/custom_proton -novid"}]"#,
        );
        host.put("/fixture/config/faugus-launcher/config.json", "{}");
        let f_game = selected(&host, "faugus-native");
        let f_report = analyze_guarded_observed(
            &f_game,
            &paths(),
            &f_game.installation,
            &gsa_collect::guard::test_guard(None),
            &host,
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(
            f_report.runner.execution.as_ref().unwrap().platform,
            LaunchPlatform::Windows
        );
        assert!(
            f_report
                .assessment
                .advice
                .as_ref()
                .unwrap()
                .findings
                .iter()
                .any(|f| f.rule_id == "proton.ntsync" && f.action.is_some())
        );
    }
}

#[test]
fn faugus_launch_arguments_parses_flags_wrappers_and_rejects_unsafe_syntax() {
    let make_faugus_report = |launch_arguments: &str| {
        let mut host = Memory::default();
        setup_ntsync_host(&mut host);
        host.put("/fixture/game/game.exe", "MZ");
        host.put(
            "/fixture/data/faugus-launcher/games.json",
            serde_json::to_string(&serde_json::json!([{
                "gameid": "synthetic-id",
                "title": "Faugus Args",
                "path": "/fixture/game/game.exe",
                "prefix": "/fixture/prefix",
                "runner": "Proton-CachyOS (System)",
                "launch_arguments": launch_arguments,
                "gamemode": false,
                "mangohud": false
            }]))
            .unwrap(),
        );
        host.put(
            "/fixture/config/faugus-launcher/config.json",
            r#"{"default-runner":"Proton-CachyOS (System)"}"#,
        );
        let game = selected(&host, "faugus-native");
        analyze_guarded_observed(
            &game,
            &paths(),
            &game.installation,
            &gsa_collect::guard::test_guard(None),
            &host,
            &mut |_| {},
        )
        .unwrap()
    };

    // Case 1: env vars + trailing game flags without %command%
    let r_flags = make_faugus_report("PROTON_USE_NTSYNC=1 -novid -dx12");
    assert!(
        !r_flags
            .launch
            .facts
            .diagnostics
            .contains(&Diagnostic::UnsupportedLaunchSyntax)
    );
    assert_eq!(r_flags.launch.chain.status, ChainStatus::NotCollected);
    assert_eq!(r_flags.launch.chain.trailing_args, vec!["-novid", "-dx12"]);
    assert!(gsa_collect::collection::launcher_config::saved_order_known(
        &r_flags
    ));
    assert!(
        gsa_collect::collection::proton_config::settings(&r_flags)
            .iter()
            .any(
                |s| s.key == gsa_collect::collection::proton_config::Key::UseNtsync
                    && s.resolved
                    && s.value.as_deref() == Some("1")
            )
    );
    let built_flags = crate::launch_builder::build(&r_flags).unwrap();
    assert_eq!(
        built_flags.launcher_label.as_deref(),
        Some("Faugus Launch Arguments")
    );
    let faugus_cmd = built_flags.launcher_command.as_deref().unwrap();
    assert!(faugus_cmd.contains("PROTON_USE_NTSYNC=1"));
    assert!(faugus_cmd.contains("-novid -dx12"));

    // Case 2: wrappers + %command% + trailing game flags
    let r_wrappers = make_faugus_report("gamemoderun mangohud %command% -novid");
    assert!(
        !r_wrappers
            .launch
            .facts
            .diagnostics
            .contains(&Diagnostic::UnsupportedLaunchSyntax)
    );
    assert_eq!(
        r_wrappers.launch.chain.wrappers,
        vec![Wrapper::Gamemode, Wrapper::Mangohud]
    );
    assert_eq!(r_wrappers.launch.chain.trailing_args, vec!["-novid"]);
    assert!(gsa_collect::collection::launcher_config::saved_order_known(
        &r_wrappers
    ));
    let built_wrappers = crate::launch_builder::build(&r_wrappers).unwrap();
    let faugus_wrap_cmd = built_wrappers.launcher_command.as_deref().unwrap();
    assert!(faugus_wrap_cmd.contains("gamemoderun mangohud -novid"));

    // Case 3: shell metacharacters / unbalanced quotes -> UnsupportedLaunchSyntax
    for unsafe_args in [
        "PROTON_USE_NTSYNC=1 -novid; touch /tmp/evil",
        "$(whoami) -novid",
        "\"unclosed quote -novid",
        "gamemoderun PROTON_USE_NTSYNC=1 -novid",
    ] {
        let r_bad = make_faugus_report(unsafe_args);
        assert!(
            r_bad
                .launch
                .facts
                .diagnostics
                .contains(&Diagnostic::UnsupportedLaunchSyntax),
            "expected UnsupportedLaunchSyntax for `{unsafe_args}`"
        );
        assert_eq!(r_bad.launch.chain.status, ChainStatus::Unsupported);
        assert!(!gsa_collect::collection::launcher_config::saved_order_known(&r_bad));
    }
}
