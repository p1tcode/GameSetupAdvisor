//! Black-box acceptance and regression tests for R2:
//! Read-only local `umu-protonfixes` inspection, opt-in network lookups (`MockTransport` + CLI),
//! and deterministic 1-click ProtonDB / PCGamingWiki / upstream protonfixes workspace links.
mod e2e_common;

use e2e_common::*;
use gamesetupadvisor::{
    collection::AutomaticReport,
    network::{
        MockTransport, NetworkError, NetworkPreferences, ProtonDbResult, ProtonfixStore,
        TITLE_ONLY_NOTE, UpstreamProtonfixResult, load_preferences_from_config_dir, lookup_online,
        lookup_online_for_store, lookup_online_with_cache_dir, protondb_summary_url,
        save_preferences_to_config_dir, upstream_protonfix_fallback_url,
        upstream_protonfix_steam_url, upstream_protonfix_url,
    },
    workspace::{
        AttemptToken, DiscoveryView, JobEvent, JobRequest, ReportView, WorkspaceService,
        build_links,
    },
};
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command, time::Duration};

fn discover_key_for_prefix(sb: &Sandbox, prefix: &str) -> String {
    let out = sb.run(BIN_ALIAS, &["discover", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr_str(&out));
    let val = parse_json(&out);
    assert_matches_schema("discovery-v1", &val);
    val["games"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|g| {
            let k = g["key"].as_str()?;
            k.starts_with(prefix).then(|| k.to_owned())
        })
        .unwrap_or_else(|| panic!("no discovered game matching prefix `{prefix}` in {val}"))
}

fn run_analyze_json(sb: &Sandbox, key: &str) -> Option<Value> {
    let out = sb.run(BIN_ALIAS, &["analyze", key, "--json"]);
    let val = parse_json(&out);
    assert_matches_schema("automatic-v3", &val);
    if is_host_visibility_blocked(&out, Some(&val)) {
        return None;
    }
    assert_eq!(
        out.status.code(),
        Some(3),
        "analyze failed for {key}: {}",
        stderr_str(&out)
    );
    assert!(out.stderr.is_empty());
    Some(val)
}

fn recv_event(service: &mut WorkspaceService) -> JobEvent {
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    while std::time::Instant::now() < deadline {
        if let Some(ev) = service.try_recv().expect("workspace service channel") {
            return ev;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("timed out waiting for WorkspaceService event");
}

#[test]
fn local_protonfixes_are_inspected_readonly_never_executed_and_surfaced_without_selected_runner() {
    let sb = Sandbox::new();
    let steam_root = sb.data_home().join("Steam");
    let app_id = 900_200_001u32;
    let game_dir = create_steam_game(
        &steam_root,
        app_id,
        "Protonfix Observatory",
        "ProtonfixObservatory",
        "%command%",
        None, // Explicitly verify local_protonfixes works even when config.runner is None!
    );
    write_file(
        &game_dir.join("Game.exe"),
        build_pe_fixture(
            64,
            "d3d12.dll",
            "D3D12CreateDevice",
            "vkGetInstanceProcAddr",
        ),
    );

    let sentinel = sb.root().join("python_was_executed.txt");
    let sentinel_str = sentinel.to_string_lossy();

    // 1. Local umu/protonfixes (gamefixes-steam/<appid>.py) with side-effect Python payload.
    write_file(
        &sb.data_home()
            .join(format!("umu/protonfixes/gamefixes-steam/{app_id}.py")),
        format!(
            "import os\n\
             open('{sentinel_str}', 'w').write('executed')\n\
             os.system('touch {sentinel_str}.cmd')\n\
             def main():\n\
                 util.set_environment('VKD3D_CONFIG', 'descriptor_heap,no_upload_hvv')\n\
                 util.protontricks('vcrun2022')\n"
        ),
    );

    // 2. Installed GE-Proton compatibility tool (gamefixes-steam/<appid>.py)
    let ge_dir = steam_root.join("compatibilitytools.d/GE-Proton9-20");
    write_file(
        &ge_dir.join(format!("protonfixes/gamefixes-steam/{app_id}.py")),
        "def main():\n    os.environ['PROTON_NO_ESYNC'] = '1'\n    util.winedll_override('d3d12', 'n,b')\n    util.disable_nvapi()\n",
    );

    // 3. Installed CachyOS Proton compatibility tool (files/share/protonfixes/gamefixes/<appid>.py fallback)
    let cachy_dir = steam_root.join("compatibilitytools.d/proton-cachyos-10.0");
    write_file(
        &cachy_dir.join(format!("files/share/protonfixes/gamefixes/{app_id}.py")),
        "def main():\n    util.disable_fsync()\n    util.set_environment('DXVK_ASYNC', '1')\n",
    );

    let key = discover_key_for_prefix(&sb, &format!("steam-native-{app_id}-"));
    let Some(report_val) = run_analyze_json(&sb, &key) else {
        return;
    };

    // Python side-effect sentinel must NEVER exist.
    assert!(!sentinel.exists(), "protonfix Python script was executed!");
    assert!(!sb.root().join("python_was_executed.txt.cmd").exists());

    // Redaction check: zero raw paths in JSON or text.
    let json_text = serde_json::to_string(&report_val).unwrap();
    let home = sb.home().to_string_lossy().into_owned();
    let root = sb.root().to_string_lossy().into_owned();
    assert_no_leaks(
        &json_text,
        &[&home, &root, "GE-Proton9-20", "proton-cachyos-10.0"],
    );

    let parsed: AutomaticReport = serde_json::from_value(report_val.clone()).unwrap();
    assert!(parsed.runner.selection.is_none());
    assert_eq!(parsed.runner.local_protonfixes.len(), 3);

    let sources: Vec<&str> = parsed
        .runner
        .local_protonfixes
        .iter()
        .map(|f| f.source_kind.as_str())
        .collect();
    assert!(sources.contains(&"Installed umu-protonfixes"));
    assert!(sources.contains(&"Installed GE-Proton"));
    assert!(sources.contains(&"Installed CachyOS Proton"));

    let umu_fix = parsed
        .runner
        .local_protonfixes
        .iter()
        .find(|f| f.source_kind == "Installed umu-protonfixes")
        .unwrap();
    assert_eq!(umu_fix.app_id, app_id);
    assert!(umu_fix.workarounds.has_fix);
    assert_eq!(
        umu_fix.workarounds.vkd3d_config_tokens,
        vec!["descriptor_heap", "no_upload_hvv"]
    );
    assert_eq!(umu_fix.workarounds.protontricks, vec!["vcrun2022"]);

    let ge_fix = parsed
        .runner
        .local_protonfixes
        .iter()
        .find(|f| f.source_kind == "Installed GE-Proton")
        .unwrap();
    assert!(
        ge_fix
            .workarounds
            .env_vars
            .iter()
            .any(|e| e.key == "PROTON_NO_ESYNC" && e.value == "1")
    );
    assert_eq!(ge_fix.workarounds.winedll_overrides, vec!["d3d12=n,b"]);
    assert_eq!(ge_fix.workarounds.flags, vec!["disable_nvapi"]);

    let cachy_fix = parsed
        .runner
        .local_protonfixes
        .iter()
        .find(|f| f.source_kind == "Installed CachyOS Proton")
        .unwrap();
    assert_eq!(cachy_fix.workarounds.flags, vec!["disable_fsync"]);
    assert!(
        cachy_fix
            .workarounds
            .env_vars
            .iter()
            .any(|e| e.key == "DXVK_ASYNC" && e.value == "1")
    );

    // Verify ReportView & DiagnosticsOverview surfacing.
    let view = ReportView::project(parsed, AttemptToken(1)).unwrap();
    assert_eq!(view.local_protonfixes.len(), 3);
    assert_eq!(view.diagnostics.runner.local_protonfixes.len(), 3);
    assert_eq!(
        view.links.protondb_url,
        format!("https://www.protondb.com/app/{app_id}")
    );
    assert_eq!(
        view.links.pcgamingwiki_url,
        format!("https://www.pcgamingwiki.com/api/appid.php?appid={app_id}")
    );
    assert_eq!(
        view.links.upstream_protonfixes_url.as_deref(),
        Some(
            format!(
                "https://github.com/Open-Wine-Components/umu-protonfixes/blob/master/gamefixes-steam/{app_id}.py"
            )
            .as_str()
        )
    );

    // Verify CLI analyze text output surfaces local protonfixes and workspace links.
    let txt_out = sb.run(BIN_MAIN, &["analyze", &key]);
    assert_eq!(txt_out.status.code(), Some(3));
    let text = stdout_str(&txt_out);
    assert_no_leaks(
        &text,
        &[&home, &root, "GE-Proton9-20", "proton-cachyos-10.0"],
    );
    assert!(text.contains("Local umu-protonfixes workarounds (read-only):"));
    assert!(text.contains("Installed umu-protonfixes (AppID 900200001):"));
    assert!(text.contains("VKD3D_CONFIG=[descriptor_heap,no_upload_hvv]"));
    assert!(text.contains("protontricks: vcrun2022"));
    assert!(text.contains("Installed GE-Proton (AppID 900200001):"));
    assert!(text.contains("winedll: d3d12=n,b"));
    assert!(text.contains("Workspace links:"));
    assert!(text.contains(&format!("https://www.protondb.com/app/{app_id}")));
    assert!(text.contains(&format!(
        "https://www.pcgamingwiki.com/api/appid.php?appid={app_id}"
    )));
    assert!(text.contains(&format!(
        "https://github.com/Open-Wine-Components/umu-protonfixes/blob/master/gamefixes-steam/{app_id}.py"
    )));
}

#[test]
fn selected_runner_protonfixes_are_surfaced_without_duplicating_compat_entry() {
    let sb = Sandbox::new();
    let steam_root = sb.data_home().join("Steam");
    let app_id = 900_200_002u32;
    let tool_name = "GE-Proton9-Selected";
    let runner_dir = create_steam_compat_tool(
        &steam_root,
        tool_name,
        "GE-Proton9-Selected",
        "#!/bin/sh\n# PROTON_USE_NTSYNC\n",
        Some("dxvk 2.4"),
        Some("vkd3d-proton 2.13"),
    );
    write_file(
        &runner_dir.join(format!("protonfixes/gamefixes-steam/{app_id}.py")),
        "def main():\n    util.set_environment('VKD3D_CONFIG', 'no_upload_hvv')\n    util.disable_esync()\n",
    );
    let game_dir = create_steam_game(
        &steam_root,
        app_id,
        "Selected Runner Protonfix",
        "SelectedRunnerProtonfix",
        "%command%",
        Some(tool_name),
    );
    write_file(
        &game_dir.join("Game.exe"),
        build_pe_fixture(
            64,
            "d3d12.dll",
            "D3D12CreateDevice",
            "vkGetInstanceProcAddr",
        ),
    );

    let key = discover_key_for_prefix(&sb, &format!("steam-native-{app_id}-"));
    let Some(report_val) = run_analyze_json(&sb, &key) else {
        return;
    };
    let parsed: AutomaticReport = serde_json::from_value(report_val).unwrap();
    assert_eq!(parsed.runner.local_protonfixes.len(), 1);
    assert_eq!(
        parsed.runner.local_protonfixes[0].source_kind,
        "Selected runner"
    );
    assert_eq!(
        parsed.runner.local_protonfixes[0]
            .workarounds
            .vkd3d_config_tokens,
        vec!["no_upload_hvv"]
    );
    assert_eq!(
        parsed.runner.local_protonfixes[0].workarounds.flags,
        vec!["disable_esync"]
    );
    // Preserve existing runner_app_defaults compatibility too.
    assert_eq!(
        parsed
            .runner
            .app_defaults
            .as_ref()
            .unwrap()
            .vkd3d_config_tokens,
        vec!["no_upload_hvv"]
    );
}

#[test]
fn workspace_links_for_steam_appid_and_non_steam_title_fallback() {
    let steam_links = build_links(Some(1091500), "Cyberpunk 2077");
    assert_eq!(
        steam_links.protondb_url,
        "https://www.protondb.com/app/1091500"
    );
    assert_eq!(
        steam_links.pcgamingwiki_url,
        "https://www.pcgamingwiki.com/api/appid.php?appid=1091500"
    );
    assert_eq!(
        steam_links.upstream_protonfixes_url.as_deref(),
        Some(
            "https://github.com/Open-Wine-Components/umu-protonfixes/blob/master/gamefixes-steam/1091500.py"
        )
    );

    let title_links = build_links(None, "Baldur's Gate 3 & Friends");
    assert_eq!(
        title_links.protondb_url,
        "https://www.protondb.com/search?q=Baldur%27s%20Gate%203%20%26%20Friends"
    );
    assert_eq!(
        title_links.pcgamingwiki_url,
        "https://www.pcgamingwiki.com/w/index.php?search=Baldur%27s%20Gate%203%20%26%20Friends"
    );
    assert!(title_links.upstream_protonfixes_url.is_none());

    // End-to-end discovery & CLI analyze text output for non-Steam Heroic title-only game.
    let sb = Sandbox::new();
    let heroic_dir = sb.games_dir().join("TitleFallbackGame");
    create_heroic_game(
        &sb.config_home().join("heroic"),
        "title-only-app",
        "Baldur's Gate 3 & Friends",
        &heroic_dir,
        "Game.exe",
    );

    let disc_out = sb.run(BIN_ALIAS, &["discover", "--json"]);
    assert_eq!(disc_out.status.code(), Some(0));
    let disc_report = serde_json::from_slice(&disc_out.stdout).unwrap();
    let disc_view = DiscoveryView::project(&disc_report);
    assert_eq!(disc_view.installations.len(), 1);
    let inst = &disc_view.installations[0];
    assert_eq!(inst.steam_app_id(), None);
    assert_eq!(inst.links(), title_links);

    let txt = sb.run(BIN_MAIN, &["analyze", &inst.key]);
    if txt.status.code() == Some(3) {
        let out = stdout_str(&txt);
        assert!(out.contains("Workspace links:"));
        assert!(out.contains(&title_links.protondb_url));
        assert!(out.contains(&title_links.pcgamingwiki_url));
        assert!(!out.contains("Upstream umu-protonfixes: https://github.com/"));
    }
}

#[test]
fn network_preferences_default_off_and_mock_transport_enforces_opt_in() {
    let dir = tempfile::tempdir().unwrap();
    let default_prefs = load_preferences_from_config_dir(dir.path()).unwrap();
    assert_eq!(
        default_prefs,
        NetworkPreferences {
            schema_version: 1,
            enabled: false,
        }
    );

    // 1. Strictly zero transport calls when opted_in == false.
    let transport = MockTransport::new();
    transport.insert_ok(
        &protondb_summary_url(2183900),
        200,
        br#"{"tier":"platinum","score":0.91,"confidence":"strong","trendingTier":"platinum","bestReportedTier":"platinum","total":412}"#,
    );
    transport.insert_ok(
        &upstream_protonfix_steam_url(2183900),
        200,
        b"def main():\n    util.set_environment('VKD3D_CONFIG', 'descriptor_heap')\n",
    );
    let err = lookup_online(&transport, false, Some(2183900)).unwrap_err();
    assert_eq!(err, NetworkError::Disabled);
    assert!(
        transport.calls().is_empty(),
        "must make zero network calls without opt-in"
    );

    // 2. Persisting opt-in writes network.json with 0600 permissions.
    save_preferences_to_config_dir(
        dir.path(),
        &NetworkPreferences {
            schema_version: 1,
            enabled: true,
        },
    )
    .unwrap();
    let net_json = dir.path().join("gamesetupadvisor/network.json");
    assert_eq!(
        fs::metadata(&net_json).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(
        load_preferences_from_config_dir(dir.path())
            .unwrap()
            .enabled
    );

    // 3. Opted-in lookup fetches ProtonDB summary and falls back from gamefixes-steam to gamefixes on 404.
    let transport2 = MockTransport::new();
    transport2.insert_ok(
        &protondb_summary_url(2183900),
        200,
        br#"{"tier":"gold","score":0.82,"confidence":"good","trendingTier":"platinum","bestReportedTier":"platinum","total":210}"#,
    );
    transport2.insert_err(
        &upstream_protonfix_steam_url(2183900),
        NetworkError::NotFound,
    );
    transport2.insert_ok(
        &upstream_protonfix_fallback_url(2183900),
        200,
        b"def main():\n    util.set_environment('VKD3D_CONFIG', 'descriptor_heap')\n    util.protontricks('d3dcompiler_47')\n    util.disable_nvapi()\n",
    );

    let res = lookup_online(&transport2, true, Some(2183900)).unwrap();
    assert_eq!(res.app_id, Some(2183900));
    assert!(res.note.is_none());
    let calls = transport2.calls();
    assert_eq!(calls.len(), 3);
    assert!(calls.contains(&protondb_summary_url(2183900)));
    let steam_idx = calls
        .iter()
        .position(|u| u == &upstream_protonfix_steam_url(2183900))
        .unwrap();
    let fallback_idx = calls
        .iter()
        .position(|u| u == &upstream_protonfix_fallback_url(2183900))
        .unwrap();
    assert!(steam_idx < fallback_idx);
    let Some(ProtonDbResult::Found(pdb)) = res.protondb else {
        panic!("expected ProtonDbResult::Found");
    };
    assert_eq!(pdb.tier, "gold");
    assert_eq!(pdb.score, Some(0.82));
    assert_eq!(pdb.confidence.as_deref(), Some("good"));
    assert_eq!(pdb.trending_tier.as_deref(), Some("platinum"));
    assert_eq!(pdb.best_reported_tier.as_deref(), Some("platinum"));
    assert_eq!(pdb.total, Some(210));

    let Some(UpstreamProtonfixResult::Found(fix)) = res.upstream_protonfix else {
        panic!("expected UpstreamProtonfixResult::Found");
    };
    assert!(fix.has_fix);
    assert_eq!(fix.vkd3d_config_tokens, vec!["descriptor_heap"]);
    assert_eq!(fix.protontricks, vec!["d3dcompiler_47"]);
    assert_eq!(fix.flags, vec!["disable_nvapi"]);

    // 4. Title-only fallback note when AppID is None -> 0 transport calls even when opted in.
    let transport3 = MockTransport::new();
    let title_res = lookup_online(&transport3, true, None).unwrap();
    assert!(title_res.app_id.is_none());
    assert_eq!(title_res.note.as_deref(), Some(TITLE_ONLY_NOTE));
    assert!(title_res.protondb.is_none());
    assert!(title_res.upstream_protonfix.is_none());
    assert!(transport3.calls().is_empty());
}

#[test]
fn cli_network_subcommands_enforce_opt_in_and_title_fallback() {
    let sb = Sandbox::new();
    let heroic_dir = sb.games_dir().join("NetTitleGame");
    create_heroic_game(
        &sb.config_home().join("heroic"),
        "net-title-app",
        "Title Only Network Game",
        &heroic_dir,
        "Game.exe",
    );
    let key = discover_key_for_prefix(&sb, "heroic-native-");

    // 1. Default status is disabled.
    let status = sb.run(BIN_ALIAS, &["network", "status", "--json"]);
    assert_eq!(status.status.code(), Some(0));
    assert_eq!(parse_json(&status)["enabled"], false);

    // 2. Lookup without opt-in fails with exit 2.
    let refused = sb.run(BIN_ALIAS, &["network", "lookup", &key, "--json"]);
    assert_eq!(refused.status.code(), Some(2));

    // 3. One-shot --online on title-only game succeeds without network calls and returns TITLE_ONLY_NOTE + search links.
    let oneshot = sb.run(
        BIN_ALIAS,
        &["network", "lookup", &key, "--online", "--json"],
    );
    assert_eq!(oneshot.status.code(), Some(0), "{}", stderr_str(&oneshot));
    let val = parse_json(&oneshot);
    assert_eq!(val["game_key"], key);
    assert_eq!(val["opted_in"], true);
    assert_eq!(val["note"], TITLE_ONLY_NOTE);
    assert_eq!(
        val["links"]["protondb_url"],
        "https://www.protondb.com/search?q=Title%20Only%20Network%20Game"
    );
    assert_eq!(
        val["links"]["pcgamingwiki_url"],
        "https://www.pcgamingwiki.com/w/index.php?search=Title%20Only%20Network%20Game"
    );
    assert!(val["links"].get("upstream_protonfixes_url").is_none());

    // 4. Enable / disable persistence.
    let enable = sb.run(BIN_MAIN, &["network", "enable", "--json"]);
    assert_eq!(enable.status.code(), Some(0));
    assert_eq!(parse_json(&enable)["enabled"], true);
    let net_path = sb.config_home().join("gamesetupadvisor/network.json");
    assert_eq!(
        fs::metadata(&net_path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let disable = sb.run(BIN_ALIAS, &["network", "disable", "--json"]);
    assert_eq!(disable.status.code(), Some(0));
    assert_eq!(parse_json(&disable)["enabled"], false);
}

#[test]
fn workspace_service_and_snapshot_builder_expose_local_protonfixes_and_links() {
    if std::env::var_os("GSA_TEST_WORKSPACE_PROTONFIXES").is_some() {
        let mut service = WorkspaceService::spawn().expect("spawn WorkspaceService");
        service
            .try_submit(JobRequest::Discover {
                token: AttemptToken(1),
            })
            .expect("submit discover");
        let disc = match recv_event(&mut service) {
            JobEvent::Discovered { result, .. } => result.expect("discovery ok"),
            _ => panic!("expected Discovered"),
        };
        assert_eq!(disc.installations.len(), 1);
        let inst = &disc.installations[0];
        // Direct 1-click links available immediately from InstallationView before Assess!
        assert_eq!(inst.steam_app_id(), Some(900_200_003));
        assert_eq!(
            inst.links().protondb_url,
            "https://www.protondb.com/app/900200003"
        );
        assert_eq!(
            inst.links().pcgamingwiki_url,
            "https://www.pcgamingwiki.com/api/appid.php?appid=900200003"
        );

        let key = inst.key.clone();
        service
            .try_submit(JobRequest::Assess {
                token: AttemptToken(2),
                key,
                log: None,
            })
            .expect("submit assess");
        let report = match recv_event(&mut service) {
            JobEvent::Finished { result, .. } => result.expect("assess ok"),
            _ => panic!("expected Finished"),
        };
        if !report.finalizable() {
            let _ = service.finish_idle();
            return;
        }
        assert_eq!(report.local_protonfixes.len(), 1);
        assert_eq!(
            report.diagnostics.runner.local_protonfixes[0].source_kind,
            "Installed umu-protonfixes"
        );
        assert_eq!(
            report.diagnostics.runner.local_protonfixes[0]
                .workarounds
                .protontricks,
            vec!["xact"]
        );
        let _ = service.finish_idle();
        return;
    }

    let sb = Sandbox::new();
    let steam_root = sb.data_home().join("Steam");
    let app_id = 900_200_003u32;
    let game_dir = create_steam_game(
        &steam_root,
        app_id,
        "Workspace Protonfix Game",
        "WorkspaceProtonfixGame",
        "%command%",
        None,
    );
    write_file(&game_dir.join("Game.exe"), b"MZ");
    write_file(
        &sb.data_home()
            .join(format!("umu/protonfixes/gamefixes-steam/{app_id}.py")),
        "def main():\n    util.protontricks('xact')\n",
    );

    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "workspace_service_and_snapshot_builder_expose_local_protonfixes_and_links",
            "--nocapture",
        ])
        .env_clear()
        .env("GSA_TEST_WORKSPACE_PROTONFIXES", "1")
        .env("HOME", sb.home())
        .env("XDG_CONFIG_HOME", sb.config_home())
        .env("XDG_DATA_HOME", sb.data_home())
        .env("XDG_STATE_HOME", sb.state_home())
        .env("PATH", "")
        .current_dir(sb.root())
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "child failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&child.stdout),
        String::from_utf8_lossy(&child.stderr)
    );

    // Also verify SnapshotBuilder roundtrip with local_protonfixes and mod_hygiene fields.
    let key = "steam-native-900200003-112233445566";
    let mut builder = SnapshotBuilder::windows_steam(key, 900_200_003)
        .with_local_protonfix(
            "Installed umu-protonfixes",
            900_200_003,
            json!({
                "has_fix": true,
                "vkd3d_config_tokens": ["descriptor_heap"],
                "protontricks": ["vcrun2022"],
                "flags": ["disable_nvapi"]
            }),
        )
        .with_mod_hygiene(&["easy_anti_cheat"], &[("proxy_dll", "dxgi.dll", false)]);
    let (snap_id, _) = builder.write_with_binary_advice(&sb);
    let show_json = sb.run(BIN_ALIAS, &["snapshot", "show", &snap_id, "--json"]);
    assert_eq!(show_json.status.code(), Some(0));
    let snap_val = parse_json(&show_json);
    assert_matches_schema("snapshot-v1", &snap_val);
    let show_txt = stdout_str(&sb.run(BIN_MAIN, &["snapshot", "show", &snap_id]));
    assert!(show_txt.contains("Anti-cheat mod conflict detected (Easy Anti-Cheat):"));
    assert!(show_txt.contains("Local umu-protonfixes workarounds (read-only):"));
    assert!(show_txt.contains("Workspace links:"));
    let _ = Path::new(&snap_id);
}

#[test]
fn network_xdg_0755_config_dir_disk_ttl_negative_cache_and_non_steam_protonfix_stores() {
    // 1. Standard 0o755 ~/.config/gamesetupadvisor directory must be accepted while 0o777 is rejected.
    let cfg_dir = tempfile::tempdir().unwrap();
    let app_cfg = cfg_dir.path().join("gamesetupadvisor");
    fs::create_dir_all(&app_cfg).unwrap();
    fs::set_permissions(&app_cfg, fs::Permissions::from_mode(0o755)).unwrap();
    save_preferences_to_config_dir(
        cfg_dir.path(),
        &NetworkPreferences {
            schema_version: 1,
            enabled: true,
        },
    )
    .unwrap();
    assert!(
        load_preferences_from_config_dir(cfg_dir.path())
            .unwrap()
            .enabled
    );
    fs::set_permissions(&app_cfg, fs::Permissions::from_mode(0o777)).unwrap();
    assert!(matches!(
        load_preferences_from_config_dir(cfg_dir.path()),
        Err(NetworkError::Config(_))
    ));
    fs::set_permissions(&app_cfg, fs::Permissions::from_mode(0o755)).unwrap();

    // 2. Bounded XDG disk cache stores both hits and 404 negative results across invocations.
    let cache_dir = tempfile::tempdir().unwrap();
    let transport = MockTransport::new();
    transport.insert_ok(
        &protondb_summary_url(730),
        200,
        br#"{"tier":"native","total":500}"#,
    );
    transport.insert_err(&upstream_protonfix_steam_url(730), NetworkError::NotFound);
    transport.insert_err(
        &upstream_protonfix_fallback_url(730),
        NetworkError::NotFound,
    );

    let first =
        lookup_online_with_cache_dir(&transport, Some(cache_dir.path()), true, Some(730), None)
            .unwrap();
    assert!(matches!(first.protondb, Some(ProtonDbResult::Found(_))));
    assert!(matches!(
        first.upstream_protonfix,
        Some(UpstreamProtonfixResult::NotFound)
    ));
    assert_eq!(transport.calls().len(), 3);

    // Subsequent lookup hits XDG disk cache with zero transport requests.
    let second =
        lookup_online_with_cache_dir(&transport, Some(cache_dir.path()), true, Some(730), None)
            .unwrap();
    assert_eq!(second, first);
    assert_eq!(transport.calls().len(), 3);

    // 3. Non-Steam umu-protonfixes stores (EGS, GOG, Amazon, UMU) resolve cleanly.
    for (store, id) in [
        (ProtonfixStore::Egs, "Sugar"),
        (ProtonfixStore::Gog, "1207658924"),
        (ProtonfixStore::Amazon, "amzn1.adg.product.demo"),
        (ProtonfixStore::Umu, "umu-42"),
    ] {
        let url = upstream_protonfix_url(store, id).unwrap();
        transport.insert_ok(&url, 200, b"def main():\n    util.disable_nvapi()\n");
        let res = lookup_online_for_store(&transport, true, None, Some((store, id))).unwrap();
        assert!(matches!(
            res.upstream_protonfix,
            Some(UpstreamProtonfixResult::Found(ref f)) if f.flags == vec!["disable_nvapi"]
        ));
    }
}
