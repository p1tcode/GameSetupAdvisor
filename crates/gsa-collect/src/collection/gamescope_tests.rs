use super::*;

fn collect(options: &str) -> (adapters::Configuration, Vec<Gap>) {
    let host = Memory::default();
    let mut collector = Collector::new(&host);
    let mut config = adapters::Configuration::default();
    chain::collect(
        &mut collector,
        &mut config,
        options,
        Path::new("/fixture/game"),
        "steam.launch_options",
    );
    assert!(
        host.opened.borrow().is_empty(),
        "Literal parsing must not inspect or execute a wrapper"
    );
    (config, collector.gaps)
}

#[test]
fn ordered_caps_keep_foreground_background_and_nested_wrappers_separate() {
    let (config, gaps) = collect(
        "gamemoderun gamescope -r 120 --nested-refresh=144 -o30 --framerate-limit 59 --mangoapp -- gamescope -r60 -- %command% -r 999",
    );
    assert_eq!(config.chain.status, ChainStatus::Supported);
    assert_eq!(
        config.chain.wrappers,
        [Wrapper::Gamemode, Wrapper::Gamescope, Wrapper::Gamescope]
    );
    let outer = &config.chain.gamescope[0];
    assert_eq!(outer.wrapper_index, 1);
    assert_eq!(outer.source, "steam.launch_options");
    assert_eq!(
        outer
            .limits
            .iter()
            .map(|limit| limit.value)
            .collect::<Vec<_>>(),
        [120, 144, 30, 59]
    );
    assert_eq!(outer.last_limit(GamescopeLimitKind::Foreground), Some(144));
    assert_eq!(outer.last_limit(GamescopeLimitKind::Background), Some(30));
    assert_eq!(
        outer.last_limit(GamescopeLimitKind::RefreshDivisor),
        Some(59)
    );
    assert!(outer.mangoapp_requested);
    let inner = &config.chain.gamescope[1];
    assert_eq!(inner.wrapper_index, 2);
    assert_eq!(inner.last_limit(GamescopeLimitKind::Foreground), Some(60));
    assert_eq!(inner.last_limit(GamescopeLimitKind::Background), None);
    assert!(!inner.mangoapp_requested);
    assert!(
        gaps.iter()
            .all(|gap| gap.source == "gamescope.version_and_runtime_limits"
                && gap.issue == CollectionIssue::NotCollected)
    );
}

#[test]
fn zero_omitted_and_argument_only_values_remain_distinct() {
    for options in [
        "gamescope -r0 -o 0 --framerate-limit=0 -- %command%",
        "/usr/bin/gamescope --nested-refresh 0 --nested-unfocused-refresh=0 --framerate-limit 0 -- %command%",
    ] {
        let (config, _) = collect(options);
        assert_eq!(config.chain.status, ChainStatus::Supported);
        for kind in GamescopeLimitKind::ALL {
            assert_eq!(config.chain.gamescope[0].last_limit(kind), Some(0));
        }
    }
    let (config, _) = collect("gamescope -W1920 --output-height=1080 -f -- %command%");
    assert!(config.chain.gamescope[0].limits.is_empty());
    for options in ["gamescope -r 144", "%command% gamescope -r 144", ""] {
        let (config, _) = collect(options);
        assert!(config.chain.gamescope.is_empty());
    }
}

#[test]
fn unsupported_or_active_syntax_never_publishes_partial_caps() {
    for options in [
        "gamescope -r 60 --unknown -- %command%",
        "gamescope -r -1 -- %command%",
        "gamescope -r 59.94 -- %command%",
        "gamescope -r 65537 -- %command%",
        "gamescope --nested-refresh= -- %command%",
        "gamescope -r -- %command%",
        "gamescope --mangoapp=yes -- %command%",
        "gamescope -W 0 -- %command%",
        "gamescope -r 60 %command%",
        "gamescope -r 60 -- gamescope -o bad -- %command%",
        "gamescope -r $(cat /private/SECRET) -- %command%",
        "gamescope -r 60 -- %command%; touch /private/SECRET",
    ] {
        let (config, gaps) = collect(options);
        assert_eq!(config.chain.status, ChainStatus::Unsupported, "{options}");
        assert!(config.chain.gamescope.is_empty(), "{options}");
        assert!(config.chain.wrappers.is_empty(), "{options}");
        assert!(!gaps.is_empty());
    }
    let (config, _) = collect(&format!("gamescope {} -- %command%", "-r 60 ".repeat(65)));
    assert_eq!(config.chain.status, ChainStatus::Unsupported);
    assert!(config.chain.gamescope.is_empty());
}

#[test]
fn steam_adapter_retains_caps_and_configuration_fingerprint() {
    let mut host = Memory::default();
    steam(&mut host);
    host.put(
        "/fixture/data/Steam/userdata/123456/config/localconfig.vdf",
        include_str!("../../../../tests/fixtures/steam/localconfig.vdf").replace(
            "PROTON_VKD3D_LOWLATENCY=1 %command%",
            "gamescope -r 144 -o 30 --mangoapp -- %command%",
        ),
    );
    let game = selected(&host, "steam-native");
    let mut collector = Collector::new(&host);
    let config = adapters::collect(&mut collector, &paths(), &game);
    assert_eq!(
        config.chain.gamescope[0].last_limit(GamescopeLimitKind::Foreground),
        Some(144)
    );
    assert!(
        collector
            .observations
            .iter()
            .any(|observation| observation.source == "steam.launch_options"
                && observation.sha256.is_some())
    );
    let json = serde_json::to_string(&config.chain).unwrap();
    assert!(!json.contains("/fixture"));
    assert!(!json.contains("123456"));
}

#[test]
fn older_launch_chains_round_trip_without_new_fields() {
    let old = r#"{"status":"supported","wrappers":["gamescope"]}"#;
    let chain: LaunchChain = serde_json::from_str(old).unwrap();
    assert!(chain.gamescope.is_empty());
    assert!(chain.trailing_args.is_empty());
    assert!(!chain.omitted_trailing_args);
    assert!(chain.fgmod_invocation.is_none());
    assert_eq!(serde_json::to_string(&chain).unwrap(), old);
}

#[test]
fn gamescope_flags_and_trailing_args_are_preserved_and_redacted() {
    let (config, _) = collect(
        "gamescope -W1920 --output-height=1080 -f --hdr-enabled --adaptive-sync -r 144 --mangoapp -- %command% -novid -dx12",
    );
    assert_eq!(config.chain.status, ChainStatus::Supported);
    assert_eq!(
        config.chain.gamescope[0].flags,
        vec![
            "-W",
            "1920",
            "--output-height",
            "1080",
            "-f",
            "--hdr-enabled",
            "--adaptive-sync"
        ]
    );
    assert!(config.chain.fgmod_invocation.is_none());
    assert_eq!(config.chain.trailing_args, vec!["-novid", "-dx12"]);
    assert!(!config.chain.omitted_trailing_args);

    let (redacted, _) = collect("gamescope -f -- %command% -safe /home/private/secret user@host");
    assert_eq!(redacted.chain.trailing_args, vec!["-safe"]);
    assert!(redacted.chain.omitted_trailing_args);
    let json = serde_json::to_string(&redacted.chain).unwrap();
    assert!(!json.contains("private") && !json.contains("secret") && !json.contains("user@host"));

    let (quoted, _) =
        collect(r#"gamescope -f -- %command% foo="(bar)" x="hello world" foo="{a,b}" -valid"#);
    assert_eq!(quoted.chain.trailing_args, vec!["-valid"]);
    assert!(quoted.chain.omitted_trailing_args);
}
