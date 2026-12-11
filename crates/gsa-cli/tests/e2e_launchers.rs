//! Opaque-box E2E tests for F3 (Multi-Launcher, Flatpak, Power Wrappers),
//! F6 (Offline discovery & zero-write guarantees), and F12 (Discovery schemas).
mod e2e_common;

use e2e_common::*;
use serde_json::{Value, json};
use std::fs;

fn find_finding<'a>(reassessment: &'a serde_json::Value, rule_id: &str) -> &'a serde_json::Value {
    reassessment["advice"]["findings"]
        .as_array()
        .expect("advice.findings array")
        .iter()
        .find(|f| f["rule_id"] == rule_id)
        .unwrap_or_else(|| {
            panic!(
                "expected finding `{rule_id}` in reassessment:\n{}",
                serde_json::to_string_pretty(&reassessment["advice"]["findings"]).unwrap()
            )
        })
}

// ============================================================================
// Tier 1: Multi-Launcher Discovery, Flatpak & Power Wrappers (F3, F6, F12)
// ============================================================================

#[test]
fn tier1_f3_discover_steam_native_with_libraryfolders_and_support_tool_exclusion() {
    let sb = Sandbox::new();
    let steam = sb.data_home().join("Steam");
    let extra_lib = sb.root().join("ExtraSteamLib");
    fs::create_dir_all(extra_lib.join("steamapps/common")).unwrap();

    create_steam_game(&steam, 900_000_001, "Alpha Game", "AlphaGame", "", None);
    create_steam_game(&extra_lib, 900_000_002, "Beta Game", "BetaGame", "", None);
    // Support tools (explicit type=Tool in appinfo.vdf AND known fallback ID 1628350)
    create_steam_game(
        &steam,
        228_980,
        "Steamworks Common Redist",
        "Redist",
        "",
        None,
    );
    create_steam_game(
        &steam,
        1_628_350,
        "Steam Linux Runtime 3.0 (sniper)",
        "Sniper",
        "",
        None,
    );

    write_file(
        &steam.join("steamapps/libraryfolders.vdf"),
        format!(
            "\"libraryfolders\"\n{{\n  \"0\" {{ \"path\" \"{}\" }}\n  \"1\" {{ \"path\" \"{}\" }}\n}}\n",
            steam.display(),
            extra_lib.display()
        ),
    );
    write_file(
        &steam.join("appcache/appinfo.vdf"),
        encode_appinfo_v28(&[
            (
                900_000_001,
                json!({"common": {"type": "Game", "oslist": "windows"}}),
            ),
            (
                900_000_002,
                json!({"common": {"type": "Game", "oslist": "windows"}}),
            ),
            (228_980, json!({"common": {"type": "Tool"}})),
        ]),
    );

    let out = sb.run(BIN_MAIN, &["discover", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    let report = parse_json(&out);
    assert_matches_schema("discovery-v1", &report);

    let games = report["games"].as_array().unwrap();
    assert_eq!(games.len(), 2);
    let titles: Vec<&str> = games.iter().map(|g| g["title"].as_str().unwrap()).collect();
    assert!(titles.contains(&"Alpha Game"));
    assert!(titles.contains(&"Beta Game"));
    for g in games {
        assert_eq!(g["instance"], "steam-native");
        let k = g["key"].as_str().unwrap();
        assert!(k.starts_with("steam-native-90000000"), "key={k}");
    }
    assert_eq!(report["support_tools"].as_array().unwrap().len(), 2);
    assert_no_leaks(
        &stdout_str(&out),
        &[steam.to_str().unwrap(), extra_lib.to_str().unwrap()],
    );
}

#[test]
fn tier1_f3_discover_faugus_native_2_5_4_and_2_5_5() {
    let sb = Sandbox::new();
    let data_root = sb.data_home().join("faugus-launcher");
    let cfg_root = sb.config_home().join("faugus-launcher");
    let exe = sb.games_dir().join("FaugusTitle/Game.exe");
    create_faugus_game(
        &data_root,
        &cfg_root,
        "faugus-demo",
        "Faugus Demo",
        &exe,
        "PROTON_USE_NTSYNC=1",
        "Proton-CachyOS (System)",
    );

    let out = sb.run(BIN_ALIAS, &["discover", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let report = parse_json(&out);
    assert_matches_schema("discovery-v1", &report);
    let games = report["games"].as_array().unwrap();
    assert_eq!(games.len(), 1);
    assert_eq!(games[0]["title"], "Faugus Demo");
    assert_eq!(games[0]["instance"], "faugus-native");
    assert!(
        games[0]["key"]
            .as_str()
            .unwrap()
            .starts_with("faugus-native-")
    );
    assert_no_leaks(&stdout_str(&out), &[sb.root().to_str().unwrap()]);
}

#[test]
fn tier1_f3_discover_lutris_native_sqlite_pga_and_yaml_without_sidecars() {
    let sb = Sandbox::new();
    let lutris_data = sb.data_home().join("lutris");
    let exe = sb.games_dir().join("LutrisTitle/WinApp.exe");
    create_lutris_game(
        &lutris_data,
        &lutris_data,
        "lutris-demo-1700000000",
        "Lutris Demo",
        &exe,
        "wine",
        false,
    );

    let out = sb.run(BIN_MAIN, &["discover", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let report = parse_json(&out);
    assert_matches_schema("discovery-v1", &report);
    let games = report["games"].as_array().unwrap();
    assert_eq!(games.len(), 1);
    assert_eq!(games[0]["title"], "Lutris Demo");
    assert_eq!(games[0]["instance"], "lutris-native");

    // Verify read-only SQLite access created no WAL/SHM/journal sidecar files
    let sidecars: Vec<_> = fs::read_dir(&lutris_data)
        .unwrap()
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.starts_with("pga.db-"))
        })
        .collect();
    assert!(sidecars.is_empty(), "SQLite sidecars must not be created");
}

#[test]
fn tier1_f3_discover_heroic_native_legendary_installed_json() {
    let sb = Sandbox::new();
    let heroic_cfg = sb.config_home().join("heroic");
    let install_dir = sb.games_dir().join("HeroicTitle");
    create_heroic_game(
        &heroic_cfg,
        "HeroicApp01",
        "Heroic Adventure",
        &install_dir,
        "Game/Heroic.exe",
    );

    let out = sb.run(BIN_ALIAS, &["discover", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let report = parse_json(&out);
    assert_matches_schema("discovery-v1", &report);
    let games = report["games"].as_array().unwrap();
    assert_eq!(games.len(), 1);
    assert_eq!(games[0]["title"], "Heroic Adventure");
    assert_eq!(games[0]["instance"], "heroic-native");
    assert!(
        games[0]["key"]
            .as_str()
            .unwrap()
            .starts_with("heroic-native-")
    );
}

#[test]
fn tier1_f3_discover_all_four_flatpak_variants_and_manual() {
    let sb = Sandbox::new();

    // 1. Steam Flatpak
    let steam_fp = sb
        .home()
        .join(".var/app/com.valvesoftware.Steam/data/Steam");
    create_steam_game(&steam_fp, 900_000_010, "FP Steam", "FPSteam", "", None);

    // 2. Faugus Flatpak
    let faugus_fp_data = sb
        .home()
        .join(".var/app/io.github.Faugus.faugus-launcher/data/faugus-launcher");
    let faugus_fp_cfg = sb
        .home()
        .join(".var/app/io.github.Faugus.faugus-launcher/config/faugus-launcher");
    create_faugus_game(
        &faugus_fp_data,
        &faugus_fp_cfg,
        "fp-faugus",
        "FP Faugus",
        &sb.games_dir().join("FPFaugus/app.exe"),
        "",
        "Default",
    );

    // 3. Lutris Flatpak
    let lutris_fp_cfg = sb.home().join(".var/app/net.lutris.Lutris/config/lutris");
    let lutris_fp_data = sb.home().join(".var/app/net.lutris.Lutris/data/lutris");
    create_lutris_game(
        &lutris_fp_cfg,
        &lutris_fp_data,
        "fp-lutris",
        "FP Lutris",
        &sb.games_dir().join("FPLutris/app.exe"),
        "wine",
        false,
    );

    // 4. Heroic Flatpak
    let heroic_fp_cfg = sb
        .home()
        .join(".var/app/com.heroicgameslauncher.hgl/config/heroic");
    create_heroic_game(
        &heroic_fp_cfg,
        "FPHeroic01",
        "FP Heroic",
        &sb.games_dir().join("FPHeroic"),
        "app.exe",
    );

    // 5. Manual registration
    let manual_dir = sb.games_dir().join("ManualFP");
    fs::create_dir_all(&manual_dir).unwrap();
    assert_eq!(
        sb.run(
            BIN_MAIN,
            &[
                "register",
                "manual-fp",
                "--path",
                manual_dir.to_str().unwrap()
            ],
        )
        .status
        .code(),
        Some(0)
    );

    let out = sb.run(BIN_MAIN, &["discover", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let report = parse_json(&out);
    assert_matches_schema("discovery-v1", &report);

    let games = report["games"].as_array().unwrap();
    assert_eq!(games.len(), 5);
    let instances: Vec<&str> = games
        .iter()
        .map(|g| g["instance"].as_str().unwrap())
        .collect();
    for expected in [
        "steam-flatpak",
        "faugus-flatpak",
        "lutris-flatpak",
        "heroic-flatpak",
        "manual",
    ] {
        assert!(
            instances.contains(&expected),
            "missing {expected} in {instances:?}"
        );
    }
    assert_eq!(report["instances"].as_array().unwrap().len(), 14);
}

#[test]
fn tier1_f3_power_wrapper_steam_game_performance_and_gamemode_via_reassess() {
    let sb = Sandbox::new();

    // Case A: game-performance installed on host -> Set game-performance
    let b_gp = SnapshotBuilder::windows_steam("steam-native-900000001-aaaa1111aaaa", 900_000_001);
    let id_gp = b_gp.write_to_sandbox(&sb);
    let out_gp = sb.run(BIN_MAIN, &["snapshot", "reassess", &id_gp, "--json"]);
    assert_eq!(out_gp.status.code(), Some(3));
    let r_gp = parse_json(&out_gp);
    let f_gp = find_finding(&r_gp, "cpu.power_wrapper");
    assert_eq!(f_gp["action"]["operation"], "set");
    assert_eq!(f_gp["action"]["target"], "game-performance");
    assert!(f_gp["action"]["rollback"].as_str().is_some());

    // Case B: only gamemoderun installed on Arch (without sched_ext) -> Set gamemoderun
    let mut b_gm =
        SnapshotBuilder::windows_steam("steam-native-900000002-bbbb2222bbbb", 900_000_002);
    b_gm.report["system"]["host_capabilities"]["distro"] = json!("arch");
    b_gm.report["system"]["host_capabilities"]["game_performance_installed"] = json!(false);
    b_gm.report["system"]["host_capabilities"]["gamemoderun_installed"] = json!(true);
    b_gm.report["system"]["host_capabilities"]["sched_ext_active"] = json!(false);
    let id_gm = b_gm.write_to_sandbox(&sb);
    let out_gm = sb.run(BIN_ALIAS, &["snapshot", "reassess", &id_gm, "--json"]);
    assert_eq!(out_gm.status.code(), Some(3));
    let r_gm = parse_json(&out_gm);
    let f_gm = find_finding(&r_gm, "cpu.power_wrapper");
    assert_eq!(f_gm["action"]["operation"], "set");
    assert_eq!(f_gm["action"]["target"], "gamemoderun");
}

#[test]
fn tier1_f3_power_wrapper_lutris_heroic_faugus_set_m1() {
    let sb = Sandbox::new();
    for (launcher, instance, key) in [
        ("lutris", "lutris-native", "lutris-native-111122223333"),
        ("heroic", "heroic-native", "heroic-native-444455556666"),
        ("faugus", "faugus-native", "faugus-native-777788889999"),
    ] {
        let mut b = SnapshotBuilder::windows_steam(key, 900_000_001)
            .set_launcher(launcher, "native", instance, key);
        b.report["system"]["host_capabilities"]["distro"] = json!("arch");
        b.report["system"]["host_capabilities"]["game_performance_installed"] = json!(false);
        b.report["system"]["host_capabilities"]["gamemoderun_installed"] = json!(true);
        b.report["system"]["host_capabilities"]["sched_ext_active"] = json!(false);
        let id = b.write_to_sandbox(&sb);
        let out = sb.run(BIN_MAIN, &["snapshot", "reassess", &id, "--json"]);
        assert_eq!(out.status.code(), Some(3));
        let r = parse_json(&out);
        let f = find_finding(&r, "cpu.power_wrapper");
        assert_eq!(
            f["action"]["operation"], "set",
            "expected cpu.power_wrapper Set for {launcher}"
        );
        assert_eq!(f["action"]["target"], "launcher.gamemode");

        // When sched_ext is active, gamemoderun/launcher.gamemode must be withheld.
        let mut b_sched = SnapshotBuilder::windows_steam(key, 900_000_001)
            .set_launcher(launcher, "native", instance, key);
        b_sched.report["system"]["host_capabilities"]["distro"] = json!("arch");
        b_sched.report["system"]["host_capabilities"]["game_performance_installed"] = json!(false);
        b_sched.report["system"]["host_capabilities"]["gamemoderun_installed"] = json!(true);
        b_sched.report["system"]["host_capabilities"]["sched_ext_active"] = json!(true);
        let id_sched = b_sched.write_to_sandbox(&sb);
        let r_sched = parse_json(&sb.run(BIN_MAIN, &["snapshot", "reassess", &id_sched, "--json"]));
        assert!(
            !r_sched["advice"]["findings"]
                .as_array()
                .expect("advice.findings array")
                .iter()
                .any(|f| f["rule_id"] == "cpu.power_wrapper"),
            "expected cpu.power_wrapper withheld under sched_ext for {launcher}"
        );
    }
}

#[test]
fn tier2_f3_power_wrapper_lutris_heroic_faugus_with_game_performance_installed() {
    let sb = Sandbox::new();
    for (launcher, instance, key) in [
        ("lutris", "lutris-native", "lutris-native-111122224444"),
        ("heroic", "heroic-native", "heroic-native-444455557777"),
        ("faugus", "faugus-native", "faugus-native-777788880000"),
    ] {
        let mut b = SnapshotBuilder::windows_steam(key, 900_000_001)
            .set_launcher(launcher, "native", instance, key);
        b.report["system"]["host_capabilities"]["distro"] = json!("cachyos");
        b.report["system"]["host_capabilities"]["game_performance_installed"] = json!(true);
        b.report["system"]["host_capabilities"]["gamemoderun_installed"] = json!(true);
        b.report["system"]["host_capabilities"]["sched_ext_active"] = json!(false);
        let id = b.write_to_sandbox(&sb);
        let out = sb.run(BIN_MAIN, &["snapshot", "reassess", &id, "--json"]);
        assert_eq!(out.status.code(), Some(3));
        let r = parse_json(&out);
        let f = find_finding(&r, "cpu.power_wrapper");
        assert_eq!(
            f["action"]["operation"], "set",
            "expected cpu.power_wrapper Set for {launcher} with game_performance_installed=true"
        );
        assert_eq!(f["action"]["target"], "launcher.gamemode");
    }
}

#[test]
fn tier2_f3_faugus_launch_arguments_flags_wrappers_and_unsafe_syntax() {
    // 1. Live discover + analyze (gated on HostVisibility in container sandboxes)
    for (launch_args, expect_unsupported) in [
        ("PROTON_USE_NTSYNC=1 -novid -dx12", false),
        ("gamemoderun mangohud %command% -novid", false),
        ("PROTON_USE_NTSYNC=1 -novid; touch /tmp/evil", true),
    ] {
        let sb = Sandbox::new();
        let data_root = sb.data_home().join("faugus-launcher");
        let cfg_root = sb.config_home().join("faugus-launcher");
        let exe = sb.games_dir().join("FaugusArgs/Game.exe");
        create_faugus_game(
            &data_root,
            &cfg_root,
            "faugus-args",
            "Faugus Args",
            &exe,
            launch_args,
            "Proton-CachyOS (System)",
        );
        let disc = parse_json(&sb.run(BIN_MAIN, &["discover", "--json"]));
        let key = disc["games"][0]["key"].as_str().unwrap().to_owned();
        let out = sb.run(BIN_MAIN, &["analyze", &key, "--json"]);
        let val = parse_json(&out);
        assert_matches_schema("automatic-v3", &val);
        if !is_host_visibility_blocked(&out, Some(&val)) {
            assert_eq!(val["runner"]["execution"]["platform"], "windows");
            let diags = val["launch"]["facts"]["diagnostics"].as_array().unwrap();
            assert_eq!(
                diags.iter().any(|d| d == "unsupported_launch_syntax"),
                expect_unsupported,
                "launch_args={launch_args} diags={diags:?}"
            );
            if !expect_unsupported {
                assert!(
                    val["launch"]["chain"]["trailing_args"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|a| a == "-novid")
                );
            }
        }
    }

    // 2. Opaque-box snapshot show + reassess preserving wrappers & trailing args in Faugus Launch Arguments
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("faugus-native-888899990000", 900_000_001)
        .set_launcher(
            "faugus",
            "native",
            "faugus-native",
            "faugus-native-888899990000",
        )
        .with_proton_var("PROTON_USE_NTSYNC", "1", "faugus.launch_arguments");
    b.report["launch"]["chain"] = json!({
        "status": "not_collected",
        "wrappers": ["gamemode", "mangohud"],
        "trailing_args": ["-novid", "-dx12"]
    });
    let (id, r) = b.write_with_binary_advice(&sb);
    assert!(
        !r["facts"]["diagnostics"]
            .as_array()
            .is_some_and(|diags| diags.iter().any(|d| d == "unsupported_launch_syntax"))
    );
    let txt = stdout_str(&sb.run(BIN_MAIN, &["snapshot", "show", &id]));
    assert!(txt.contains("Faugus Launch Arguments:"));
    assert!(txt.contains("PROTON_USE_NTSYNC=1"));
    assert!(txt.contains("gamemoderun mangohud -novid -dx12"));
}

#[test]
fn tier1_f3_flatpak_safe_edit_location_m1() {
    let sb = Sandbox::new();
    for (launcher, instance, key, expected_loc) in [
        (
            "steam",
            "steam-flatpak",
            "steam-flatpak-900000001-111122223333",
            "Steam Properties → General → Launch Options",
        ),
        (
            "lutris",
            "lutris-flatpak",
            "lutris-flatpak-111122223333",
            "Lutris → Configure this game → System options → Environment variables",
        ),
        (
            "heroic",
            "heroic-flatpak",
            "heroic-flatpak-444455556666",
            "Heroic → Game settings → Advanced → Environment variables",
        ),
        (
            "faugus",
            "faugus-flatpak",
            "faugus-flatpak-777788889999",
            "Faugus → Edit game → Launch arguments",
        ),
    ] {
        let b = SnapshotBuilder::windows_steam(key, 900_000_001)
            .set_launcher(launcher, "flatpak", instance, key);
        let id = b.write_to_sandbox(&sb);
        let out = sb.run(BIN_ALIAS, &["snapshot", "reassess", &id, "--json"]);
        assert_eq!(out.status.code(), Some(3));
        let r = parse_json(&out);
        let f = find_finding(&r, "proton.ntsync");
        assert_eq!(
            f["action"]["operation"], "set",
            "expected safe Flatpak edit_location for {launcher} Flatpak"
        );
        assert_eq!(f["action"]["target"], "PROTON_USE_NTSYNC");
        let instruction = f["action"]["instruction"]
            .as_str()
            .expect("action.instruction must be string");
        assert!(
            instruction.contains(expected_loc),
            "expected instruction to mention `{expected_loc}` for {launcher}: {instruction}"
        );
        let conditions = f["action"]["conditions"]
            .as_array()
            .expect("action.conditions must be array");
        assert!(
            conditions.iter().any(|c| c
                .as_str()
                .is_some_and(|s| s.contains("Flatpak installation:"))),
            "expected Flatpak container caveat in conditions for {launcher}: {conditions:?}"
        );
        let rollback = f["action"]["rollback"]
            .as_str()
            .expect("action.rollback must be string");
        assert!(
            rollback.contains(expected_loc),
            "expected rollback to mention `{expected_loc}` for {launcher}: {rollback}"
        );
    }
}

#[test]
fn tier1_f6_discover_and_offline_ops_zero_writes_to_launchers() {
    let sb = Sandbox::new();
    let steam = sb.data_home().join("Steam");
    let game_dir = create_steam_game(&steam, 900_000_001, "Read Only", "ReadOnly", "", None);
    write_file(
        &game_dir.join("game.exe"),
        build_pe_fixture(
            64,
            "d3d12.dll",
            "D3D12CreateDevice",
            "vkGetInstanceProcAddr",
        ),
    );

    let b = SnapshotBuilder::windows_steam("steam-native-900000001-aaaa1111bbbb", 900_000_001);
    let snap_id = b.write_to_sandbox(&sb);

    let before_steam = fingerprint_tree(&steam);
    let before_games = fingerprint_tree(&sb.games_dir());

    assert_eq!(
        sb.run(BIN_MAIN, &["discover", "--json"]).status.code(),
        Some(0)
    );
    assert_eq!(
        sb.run(BIN_MAIN, &["integrations", "--json"]).status.code(),
        Some(0)
    );
    assert_eq!(sb.run(BIN_MAIN, &["list", "--json"]).status.code(), Some(0));
    assert_eq!(
        sb.run(BIN_MAIN, &["snapshot", "list", "--json"])
            .status
            .code(),
        Some(0)
    );
    assert_eq!(
        sb.run(BIN_MAIN, &["snapshot", "show", &snap_id, "--json"])
            .status
            .code(),
        Some(0)
    );
    assert_eq!(
        sb.run(BIN_MAIN, &["snapshot", "reassess", &snap_id, "--json"])
            .status
            .code(),
        Some(3)
    );

    assert_eq!(fingerprint_tree(&steam), before_steam);
    assert_eq!(fingerprint_tree(&sb.games_dir()), before_games);
}

// ============================================================================
// Tier 2: Boundary & Corner Cases (F3, F6, F12)
// ============================================================================

#[test]
fn tier2_f3_empty_launcher_directories_and_disabled_integrations() {
    let sb = Sandbox::new();
    for dir in [
        sb.data_home().join("Steam"),
        sb.data_home().join("faugus-launcher"),
        sb.config_home().join("lutris"),
        sb.config_home().join("heroic"),
    ] {
        fs::create_dir_all(dir).unwrap();
    }

    let out = sb.run(BIN_MAIN, &["discover", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let report = parse_json(&out);
    assert_matches_schema("discovery-v1", &report);
    assert!(report["games"].as_array().unwrap().is_empty());

    // Disable steam-native even when populated -> never scanned or detected
    create_steam_game(
        &sb.data_home().join("Steam"),
        900_000_001,
        "Hidden By Policy",
        "Hidden",
        "",
        None,
    );
    assert_eq!(
        sb.run(BIN_ALIAS, &["integrations", "steam-native", "disabled"])
            .status
            .code(),
        Some(0)
    );
    let after = parse_json(&sb.run(BIN_MAIN, &["discover", "--json"]));
    assert!(after["games"].as_array().unwrap().is_empty());
    let inst = after["instances"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == "steam-native")
        .unwrap();
    assert_eq!(inst["policy"], "disabled");
    assert_eq!(inst["detected"], false);
}

#[test]
fn tier2_f3_enabled_missing_integration_reports_coverage_gap() {
    let sb = Sandbox::new();
    assert_eq!(
        sb.run(BIN_MAIN, &["integrations", "heroic-flatpak", "enabled"])
            .status
            .code(),
        Some(0)
    );
    let out = sb.run(BIN_ALIAS, &["discover", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let report = parse_json(&out);
    assert_matches_schema("discovery-v1", &report);
    let gaps = report["coverage"].as_array().unwrap();
    assert!(gaps.iter().any(|g| {
        g["area"] == "discovery" && g["source"] == "heroic-flatpak" && g["issue"] == "missing"
    }));
}

#[test]
fn tier2_f3_corrupt_launcher_indexes_graceful_gaps() {
    let sb = Sandbox::new();
    write_file(
        &sb.data_home().join("Steam/steamapps/libraryfolders.vdf"),
        "not valid vdf {{{",
    );
    write_file(
        &sb.data_home().join("faugus-launcher/games.json"),
        "{corrupt",
    );
    write_file(
        &sb.config_home().join("lutris/pga.db"),
        b"not-sqlite-header",
    );
    write_file(
        &sb.config_home()
            .join("heroic/legendaryConfig/legendary/installed.json"),
        "[]",
    );

    let out = sb.run(BIN_MAIN, &["discover", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let report = parse_json(&out);
    assert_matches_schema("discovery-v1", &report);
    assert!(report["games"].as_array().unwrap().is_empty());
    assert!(!report["coverage"].as_array().unwrap().is_empty());
}

#[test]
fn tier2_f3_steam_manifest_path_traversal_and_appid_mismatch_rejected() {
    let sb = Sandbox::new();
    let steam = sb.data_home().join("Steam");
    let apps = steam.join("steamapps");
    write_file(&apps.join("libraryfolders.vdf"), "\"libraryfolders\" {}");
    write_file(
        &apps.join("appmanifest_1001.acf"),
        "\"AppState\" { \"appid\" \"1001\" \"name\" \"Bad Path\" \"installdir\" \"../../etc\" }",
    );
    write_file(
        &apps.join("appmanifest_1002.acf"),
        "\"AppState\" { \"appid\" \"9999\" \"name\" \"Mismatch\" \"installdir\" \"ValidDir\" }",
    );

    let out = sb.run(BIN_ALIAS, &["discover", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let report = parse_json(&out);
    assert!(report["games"].as_array().unwrap().is_empty());
    let gaps = report["coverage"].as_array().unwrap();
    assert!(
        gaps.iter()
            .any(|g| g["source"] == "steam.manifest" && g["issue"] == "unsafe_path")
    );
    assert!(
        gaps.iter()
            .any(|g| g["source"] == "steam.manifest" && g["issue"] == "unsupported_format")
    );
}

#[test]
fn tier2_f3_lutris_hidden_category_and_unlinked_yaml_excluded() {
    let sb = Sandbox::new();
    let lutris = sb.data_home().join("lutris");
    create_lutris_game(
        &lutris,
        &lutris,
        "visible-game",
        "Visible Game",
        &sb.games_dir().join("Vis/v.exe"),
        "wine",
        false,
    );
    create_lutris_game(
        &lutris,
        &lutris,
        "hidden-game",
        "Hidden Game",
        &sb.games_dir().join("Hid/h.exe"),
        "wine",
        true,
    );
    // Unlinked orphan YAML (not in pga.db)
    let orphan_exe = sb.games_dir().join("Orphan/o.exe");
    write_file(&orphan_exe, b"MZ");
    write_file(
        &lutris.join("games/orphan-game.yml"),
        format!(
            "runner: wine\ngame:\n  exe: {}\n  working_dir: {}\n",
            orphan_exe.display(),
            orphan_exe.parent().unwrap().display()
        ),
    );

    let out = sb.run(BIN_MAIN, &["discover", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let report = parse_json(&out);
    let games = report["games"].as_array().unwrap();
    assert_eq!(games.len(), 1);
    assert_eq!(games[0]["title"], "Visible Game");
}

#[test]
fn tier2_f3_bazzite_and_competing_controller_power_wrapper_boundaries() {
    let sb = Sandbox::new();

    // 1. Bazzite removes gamemoderun
    let mut b_bazz =
        SnapshotBuilder::windows_steam("steam-native-900000001-cccc1111cccc", 900_000_001);
    b_bazz.report["system"]["host_capabilities"]["distro"] = json!("bazzite");
    b_bazz.report["system"]["host_capabilities"]["game_performance_installed"] = json!(false);
    b_bazz.report["system"]["host_capabilities"]["gamemoderun_installed"] = json!(true);
    b_bazz.report["launch"]["chain"]["wrappers"] = json!(["gamemode"]);
    let id_bazz = b_bazz.write_to_sandbox(&sb);
    let r_bazz = parse_json(&sb.run(BIN_MAIN, &["snapshot", "reassess", &id_bazz, "--json"]));
    let f_bazz = find_finding(&r_bazz, "cpu.power_wrapper");
    assert_eq!(f_bazz["action"]["operation"], "remove_declaration");
    assert_eq!(f_bazz["action"]["target"], "gamemoderun");

    // 2. Observed ananicy-cpp suppresses gamemoderun recommendation
    let mut b_an =
        SnapshotBuilder::windows_steam("steam-native-900000002-dddd2222dddd", 900_000_002);
    b_an.report["system"]["host_capabilities"]["distro"] = json!("arch");
    b_an.report["system"]["host_capabilities"]["game_performance_installed"] = json!(false);
    b_an.report["system"]["host_capabilities"]["gamemoderun_installed"] = json!(true);
    b_an.report["inspection"]["controllers"] = json!({
        "observed": ["ananicy_cpp"],
        "scan_issue": null,
        "gamemode_configs": []
    });
    let id_an = b_an.write_to_sandbox(&sb);
    let r_an = parse_json(&sb.run(BIN_ALIAS, &["snapshot", "reassess", &id_an, "--json"]));
    assert!(
        r_an["advice"]["findings"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["rule_id"] != "cpu.power_wrapper"),
        "competing ananicy-cpp must suppress gamemoderun Set"
    );
}

#[test]
fn tier2_f6_analyze_blocks_fail_closed_in_sandbox_or_runs_on_live_host() {
    let sb = Sandbox::new();
    let steam = sb.data_home().join("Steam");
    let game_dir = create_steam_game(
        &steam,
        900_000_001,
        "Guarded Game",
        "GuardedGame",
        "PROTON_USE_NTSYNC=1 %command%",
        None,
    );
    write_file(
        &game_dir.join("game.exe"),
        build_pe_fixture(
            64,
            "d3d12.dll",
            "D3D12CreateDevice",
            "vkGetInstanceProcAddr",
        ),
    );

    let disc = parse_json(&sb.run(BIN_MAIN, &["discover", "--json"]));
    let key = disc["games"][0]["key"].as_str().unwrap().to_owned();
    let before_game = fingerprint_tree(&game_dir);

    let out = sb.run(BIN_MAIN, &["analyze", &key, "--json"]);
    let val = parse_json(&out);
    assert_matches_schema("automatic-v3", &val);
    assert_eq!(fingerprint_tree(&game_dir), before_game);
    assert_no_leaks(&stdout_str(&out), &[sb.root().to_str().unwrap()]);

    if is_host_visibility_blocked(&out, Some(&val)) {
        assert_eq!(val["status"], "blocked");
        assert_eq!(val["guard"]["state"], "blocked");
        assert!(val["inspection"]["binaries"].as_array().unwrap().is_empty());
        assert!(
            val["evidence"]["observations"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        return;
    }

    assert_eq!(out.status.code(), Some(3));
    assert_eq!(val["guard"]["state"], "completed");
    assert!(!val["inspection"]["binaries"].as_array().unwrap().is_empty());
}

#[test]
fn tier2_f3_discovery_redacts_private_paths_and_control_char_titles() {
    let sb = Sandbox::new();
    let steam = sb.data_home().join("Steam");
    create_steam_game(
        &steam,
        900_000_099,
        "/home/secret/SYNTHETIC_SECRET_DO_NOT_EXPORT=1",
        "SecretGameDir",
        "",
        None,
    );

    let out = sb.run(BIN_MAIN, &["discover", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let val = parse_json(&out);
    assert_eq!(val["games"][0]["title"], "Unnamed game");
    assert_no_leaks(
        &stdout_str(&out),
        &[
            "SYNTHETIC_SECRET_DO_NOT_EXPORT",
            "/home/secret",
            "SecretGameDir",
        ],
    );

    let text = sb.run(BIN_ALIAS, &["discover"]);
    assert_eq!(text.status.code(), Some(0));
    assert_no_leaks(
        &stdout_str(&text),
        &[
            "SYNTHETIC_SECRET_DO_NOT_EXPORT",
            "/home/secret",
            "SecretGameDir",
        ],
    );
}

#[test]
fn tier1_f3_discover_heroic_multi_store_native_and_flatpak() {
    let sb = Sandbox::new();
    let native_cfg = sb.config_home().join("heroic");
    let flatpak_cfg = sb
        .home()
        .join(".var/app/com.heroicgameslauncher.hgl/config/heroic");

    // Native Heroic: Epic + GOG + Nile + Sideload
    create_heroic_game(
        &native_cfg,
        "EpicMain",
        "Heroic Epic Title",
        &sb.games_dir().join("HeroicEpic"),
        "Epic.exe",
    );

    let gog_dir = sb.games_dir().join("HeroicGog");
    fs::create_dir_all(&gog_dir).unwrap();
    write_file(
        &native_cfg.join("gog_store/installed.json"),
        serde_json::to_string_pretty(&json!({
            "installed": [
                {
                    "appName": "1207658924",
                    "install_path": gog_dir,
                    "executable": "GogGame.exe",
                    "platform": "windows",
                    "is_dlc": false
                },
                {
                    "appName": "1207658925",
                    "install_path": gog_dir,
                    "is_dlc": true
                }
            ]
        }))
        .unwrap(),
    );
    write_file(
        &native_cfg.join("gog_store/library.json"),
        serde_json::to_string_pretty(&json!({
            "games": [
                {
                    "app_name": "1207658924",
                    "title": "Heroic GOG Title"
                }
            ]
        }))
        .unwrap(),
    );

    let nile_dir = sb.games_dir().join("HeroicNile");
    fs::create_dir_all(&nile_dir).unwrap();
    write_file(
        &native_cfg.join("nile_config/installed.json"),
        serde_json::to_string_pretty(&json!([
            {
                "id": "amzn1.adg.product.demo-native",
                "path": nile_dir
            }
        ]))
        .unwrap(),
    );
    write_file(
        &native_cfg.join("nile_config/library.json"),
        serde_json::to_string_pretty(&json!([
            {
                "product": {
                    "id": "amzn1.adg.product.demo-native",
                    "title": "Heroic Nile Title"
                }
            }
        ]))
        .unwrap(),
    );

    let sideload_exe = sb.games_dir().join("HeroicSideload/Sideload.exe");
    fs::create_dir_all(sideload_exe.parent().unwrap()).unwrap();
    write_file(
        &native_cfg.join("sideload_apps/library.json"),
        serde_json::to_string_pretty(&json!({
            "games": [
                {
                    "app_name": "sl-native-01",
                    "title": "Heroic Sideload Title",
                    "install": {
                        "executable": sideload_exe,
                        "platform": "windows"
                    },
                    "is_installed": true
                },
                {
                    "app_name": "sl-uninstalled",
                    "title": "Hidden Uninstalled",
                    "install": {
                        "executable": sb.games_dir().join("Unused/Unused.exe"),
                        "platform": "windows"
                    },
                    "is_installed": false
                },
                {
                    "app_name": "sl-browser",
                    "title": "Hidden Browser",
                    "install": {
                        "platform": "Browser"
                    },
                    "is_installed": true
                }
            ]
        }))
        .unwrap(),
    );

    // Flatpak Heroic: GOG + Nile + Sideload
    let fp_gog_dir = sb.games_dir().join("FPHeroicGog");
    fs::create_dir_all(&fp_gog_dir).unwrap();
    write_file(
        &flatpak_cfg.join("gog_store/installed.json"),
        serde_json::to_string_pretty(&json!({
            "installed": [{
                "appName": "99001122",
                "title": "FP Heroic GOG",
                "install_path": fp_gog_dir,
                "platform": "windows"
            }]
        }))
        .unwrap(),
    );
    let fp_nile_dir = sb.games_dir().join("FPHeroicNile");
    fs::create_dir_all(&fp_nile_dir).unwrap();
    write_file(
        &flatpak_cfg.join("nile_config/installed.json"),
        serde_json::to_string_pretty(&json!([{
            "id": "amzn1.adg.product.demo-fp",
            "title": "FP Heroic Nile",
            "path": fp_nile_dir
        }]))
        .unwrap(),
    );
    let fp_sl_dir = sb.games_dir().join("FPHeroicSideload");
    fs::create_dir_all(&fp_sl_dir).unwrap();
    write_file(
        &flatpak_cfg.join("sideload_apps/library.json"),
        serde_json::to_string_pretty(&json!({
            "games": [{
                "app_name": "fp-sl-01",
                "title": "FP Heroic Sideload",
                "folder_name": fp_sl_dir,
                "install": {
                    "executable": "app.exe",
                    "platform": "windows"
                },
                "is_installed": true
            }]
        }))
        .unwrap(),
    );

    let out = sb.run(BIN_MAIN, &["discover", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    let report = parse_json(&out);
    assert_matches_schema("discovery-v1", &report);

    let games = report["games"].as_array().unwrap();
    let titles: Vec<&str> = games.iter().map(|g| g["title"].as_str().unwrap()).collect();
    assert_eq!(games.len(), 7, "titles={titles:?}");
    for expected in [
        "Heroic Epic Title",
        "Heroic GOG Title",
        "Heroic Nile Title",
        "Heroic Sideload Title",
        "FP Heroic GOG",
        "FP Heroic Nile",
        "FP Heroic Sideload",
    ] {
        assert!(
            titles.contains(&expected),
            "missing {expected} in {titles:?}"
        );
    }
    assert_no_leaks(&stdout_str(&out), &[sb.root().to_str().unwrap()]);
}

#[test]
fn tier2_f3_analyze_heroic_gog_nile_and_sideload() {
    let sb = Sandbox::new();
    let heroic_cfg = sb.config_home().join("heroic");
    write_file(
        &heroic_cfg.join("config.json"),
        serde_json::to_string_pretty(&json!({
            "version": "v0",
            "defaultSettings": {
                "enviromentOptions": [],
                "useGameMode": false,
                "showMangohud": false
            }
        }))
        .unwrap(),
    );

    // 1. GOG entry
    let gog_dir = sb.games_dir().join("AnalyzeGog");
    write_file(
        &gog_dir.join("bin/GogApp.exe"),
        build_pe_fixture(
            64,
            "d3d12.dll",
            "D3D12CreateDevice",
            "vkGetInstanceProcAddr",
        ),
    );
    write_file(
        &heroic_cfg.join("gog_store/installed.json"),
        serde_json::to_string_pretty(&json!({
            "installed": [{
                "appName": "1441974651",
                "title": "Analyze GOG",
                "install_path": gog_dir,
                "executable": "bin/GogApp.exe",
                "platform": "windows"
            }]
        }))
        .unwrap(),
    );
    write_file(
        &heroic_cfg.join("GamesConfig/1441974651.json"),
        serde_json::to_string_pretty(&json!({
            "version": "v0",
            "1441974651": {
                "useGameMode": true,
                "enviromentOptions": [
                    { "key": "PROTON_USE_NTSYNC", "value": "1" }
                ]
            }
        }))
        .unwrap(),
    );

    // 2. Nile entry
    let nile_dir = sb.games_dir().join("AnalyzeNile");
    write_file(
        &nile_dir.join("AmazonApp.exe"),
        build_pe_fixture(
            64,
            "d3d11.dll",
            "D3D11CreateDevice",
            "vkGetInstanceProcAddr",
        ),
    );
    write_file(
        &heroic_cfg.join("nile_config/installed.json"),
        serde_json::to_string_pretty(&json!([{
            "id": "amzn1.adg.product.analyze-1",
            "title": "Analyze Nile",
            "path": nile_dir
        }]))
        .unwrap(),
    );
    write_file(
        &heroic_cfg.join("GamesConfig/amzn1.adg.product.analyze-1.json"),
        serde_json::to_string_pretty(&json!({
            "version": "v0",
            "amzn1.adg.product.analyze-1": {
                "enviromentOptions": [
                    { "key": "PROTON_ENABLE_WAYLAND", "value": "1" }
                ]
            }
        }))
        .unwrap(),
    );

    // 3. Sideload entry
    let sl_exe = sb.games_dir().join("AnalyzeSideload/SideloadApp.exe");
    write_file(
        &sl_exe,
        build_pe_fixture(
            64,
            "d3d12.dll",
            "D3D12CreateDevice",
            "vkGetInstanceProcAddr",
        ),
    );
    write_file(
        &heroic_cfg.join("sideload_apps/library.json"),
        serde_json::to_string_pretty(&json!({
            "games": [{
                "app_name": "sideload-analyze-1",
                "title": "Analyze Sideload",
                "install": {
                    "executable": sl_exe,
                    "platform": "windows"
                },
                "is_installed": true
            }]
        }))
        .unwrap(),
    );
    write_file(
        &heroic_cfg.join("GamesConfig/sideload-analyze-1.json"),
        serde_json::to_string_pretty(&json!({
            "version": "v0",
            "sideload-analyze-1": {
                "showMangohud": true,
                "enviromentOptions": [
                    { "key": "PROTON_USE_NTSYNC", "value": "1" }
                ]
            }
        }))
        .unwrap(),
    );

    let before_heroic = fingerprint_tree(&heroic_cfg);
    let before_games = fingerprint_tree(&sb.games_dir());

    let disc = parse_json(&sb.run(BIN_ALIAS, &["discover", "--json"]));
    let games = disc["games"].as_array().unwrap();
    assert_eq!(games.len(), 3);

    for (title, expected_env, expected_proton_key, expected_tool) in [
        (
            "Analyze GOG",
            "PROTON_USE_NTSYNC",
            "use_ntsync",
            Some("gamemode.launcher_requested"),
        ),
        (
            "Analyze Nile",
            "PROTON_ENABLE_WAYLAND",
            "enable_wayland",
            None,
        ),
        (
            "Analyze Sideload",
            "PROTON_USE_NTSYNC",
            "use_ntsync",
            Some("mangohud.launcher_requested"),
        ),
    ] {
        let key = games
            .iter()
            .find(|g| g["title"] == title)
            .unwrap_or_else(|| panic!("missing {title}"))["key"]
            .as_str()
            .unwrap()
            .to_owned();
        let out = sb.run(BIN_MAIN, &["analyze", &key, "--json"]);
        let val = parse_json(&out);
        assert_matches_schema("automatic-v3", &val);
        assert_no_leaks(&stdout_str(&out), &[sb.root().to_str().unwrap()]);
        if !is_host_visibility_blocked(&out, Some(&val)) {
            assert_eq!(out.status.code(), Some(3), "title={title}");
            assert_eq!(val["guard"]["state"], "completed");
            assert_eq!(val["runner"]["execution"]["platform"], "windows");
            assert_eq!(
                val["assessment"]["advice_context"]["environment"][expected_env]["value"],
                json!({"kind": "integer", "value": 1}),
                "expected {expected_env}=1 in advice_context.environment for {title}: {}",
                val["assessment"]["advice_context"]["environment"]
            );
            assert!(
                val["configuration"]["proton"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|d| d["key"] == expected_proton_key && d["value"] == "1"),
                "expected {expected_proton_key}=1 in proton_configuration for {title}: {}",
                val["configuration"]["proton"]
            );
            if let Some(tool) = expected_tool {
                assert_eq!(
                    val["configuration"]["tools"][tool],
                    json!({"kind": "boolean", "value": true}),
                    "expected configured tool {tool} for {title}: {}",
                    val["configuration"]["tools"]
                );
            }
            assert!(
                !val["inspection"]["binaries"].as_array().unwrap().is_empty(),
                "expected PE binaries for {title}"
            );
        }
    }

    assert_eq!(fingerprint_tree(&heroic_cfg), before_heroic);
    assert_eq!(fingerprint_tree(&sb.games_dir()), before_games);
}

#[test]
fn tier2_f3_launcher_setup_preserves_orig_bak_heroic_global_wrappers_and_lutris_comments() {
    use gamesetupadvisor::launcher_setup::{
        LauncherTarget, LauncherWriteScope, disable_gsa_run, enable_gsa_run,
        has_original_launcher_backup, restore_original_launcher_backup,
    };
    use std::os::unix::fs::PermissionsExt;

    let sb = Sandbox::new();
    let cfg = sb.config_home();

    // 1. Lutris: inline comments + flow system: {...} + mode preservation
    let lutris_dir = cfg.join("lutris");
    let game_yaml = lutris_dir.join("games/flow-game.yml");
    let system_yaml = lutris_dir.join("system.yml");
    let orig_yaml = "game:\n  exe: /games/Flow/game.exe # exe comment\nsystem: {disable_runtime: true} # sys comment\n";
    write_file(&game_yaml, orig_yaml);
    fs::set_permissions(&game_yaml, fs::Permissions::from_mode(0o644)).unwrap();

    let lutris_target = LauncherTarget::Lutris {
        game_yaml: game_yaml.clone(),
        system_yaml,
    };
    let out = enable_gsa_run(&lutris_target, LauncherWriteScope::PerGame).unwrap();
    assert!(!out.already_enabled);
    assert_eq!(
        fs::metadata(&game_yaml).unwrap().permissions().mode() & 0o777,
        0o644
    );
    let enabled_yaml = fs::read_to_string(&game_yaml).unwrap();
    assert!(enabled_yaml.contains("# exe comment"));
    assert!(enabled_yaml.contains("# sys comment"));
    assert!(enabled_yaml.contains("disable_runtime: true"));

    disable_gsa_run(&lutris_target, LauncherWriteScope::PerGame).unwrap();
    let orig_lutris_bak =
        has_original_launcher_backup(&lutris_target, LauncherWriteScope::PerGame).unwrap();
    assert_eq!(fs::read_to_string(&orig_lutris_bak).unwrap(), orig_yaml);
    restore_original_launcher_backup(&lutris_target, LauncherWriteScope::PerGame).unwrap();
    assert_eq!(fs::read_to_string(&game_yaml).unwrap(), orig_yaml);

    // 2. Heroic: disabling per-game gsa-run must remove empty wrapperOptions so global wrappers remain active
    let heroic_dir = cfg.join("heroic");
    let heroic_global = heroic_dir.join("config.json");
    let heroic_game = heroic_dir.join("GamesConfig/Sugar.json");
    write_file(
        &heroic_global,
        serde_json::to_string_pretty(&json!({
            "version": "v0",
            "defaultSettings": {}
        }))
        .unwrap(),
    );
    write_file(
        &heroic_game,
        serde_json::to_string_pretty(&json!({
            "Sugar": { "autoInstallDxvk": true },
            "version": "v0"
        }))
        .unwrap(),
    );
    let heroic_target = LauncherTarget::Heroic {
        local_id: "Sugar".into(),
        game_json: heroic_game.clone(),
        global_json: heroic_global,
    };
    enable_gsa_run(&heroic_target, LauncherWriteScope::PerGame).unwrap();
    disable_gsa_run(&heroic_target, LauncherWriteScope::PerGame).unwrap();
    let hdoc: Value = serde_json::from_str(&fs::read_to_string(&heroic_game).unwrap()).unwrap();
    assert!(hdoc["Sugar"].get("wrapperOptions").is_none());

    // 3. Faugus: multi-game edits preserve .gsa-orig.bak and JSON key order
    let faugus_json = cfg.join("faugus-launcher/games.json");
    let orig_faugus = r#"[
  {
    "title": "First",
    "gameid": "umu-10",
    "launch_arguments": "NOTE=\"keep %command%\" -dx11"
  },
  {
    "title": "Second",
    "gameid": "umu-20",
    "launch_arguments": "-vulkan"
  }
]
"#;
    write_file(&faugus_json, orig_faugus);
    let f1 = LauncherTarget::Faugus {
        local_id: "umu-10".into(),
        games_json: faugus_json.clone(),
    };
    let f2 = LauncherTarget::Faugus {
        local_id: "umu-20".into(),
        games_json: faugus_json.clone(),
    };
    enable_gsa_run(&f1, LauncherWriteScope::PerGame).unwrap();
    enable_gsa_run(&f2, LauncherWriteScope::PerGame).unwrap();
    disable_gsa_run(&f1, LauncherWriteScope::PerGame).unwrap();
    let orig_faugus_bak = has_original_launcher_backup(&f1, LauncherWriteScope::PerGame).unwrap();
    assert_eq!(fs::read_to_string(&orig_faugus_bak).unwrap(), orig_faugus);
    restore_original_launcher_backup(&f1, LauncherWriteScope::PerGame).unwrap();
    assert_eq!(fs::read_to_string(&faugus_json).unwrap(), orig_faugus);
}

#[test]
fn s4_m1_bottles_snap_steam_shortcuts_itch_and_offline_localconfig() {
    let sb = Sandbox::new();

    // 1. Snap Steam + shortcuts.vdf
    let snap_steam = sb.home().join("snap/steam/common/.local/share/Steam");
    create_steam_game(
        &snap_steam,
        900_000_010,
        "Snap Steam Demo",
        "SnapSteamDemo",
        "-novid",
        None,
    );
    let sc_exe = sb.games_dir().join("ShortcutDemo/game.exe");
    write_file(&sc_exe, b"MZ");
    let mut sc_vdf = Vec::new();
    sc_vdf.push(0x00);
    sc_vdf.extend_from_slice(b"shortcuts\0");
    sc_vdf.push(0x00);
    sc_vdf.extend_from_slice(b"0\0");
    sc_vdf.push(0x02);
    sc_vdf.extend_from_slice(b"appid\0");
    sc_vdf.extend_from_slice(&0x8877_6655u32.to_le_bytes());
    for (k, v) in [
        ("AppName", "Shortcut Demo"),
        ("Exe", sc_exe.to_str().unwrap()),
        ("StartDir", sc_exe.parent().unwrap().to_str().unwrap()),
        ("LaunchOptions", "gamemoderun %command%"),
    ] {
        sc_vdf.push(0x01);
        sc_vdf.extend_from_slice(k.as_bytes());
        sc_vdf.push(0);
        sc_vdf.extend_from_slice(v.as_bytes());
        sc_vdf.push(0);
    }
    sc_vdf.extend_from_slice(&[0x08, 0x08, 0x08]);
    let sc_path = snap_steam.join("userdata/123456/config/shortcuts.vdf");
    fs::create_dir_all(sc_path.parent().unwrap()).unwrap();
    fs::write(&sc_path, sc_vdf).unwrap();

    // 2. Native Bottles
    let bottle_exe = sb.games_dir().join("BottleDemo/app.exe");
    write_file(&bottle_exe, b"MZ");
    write_file(
        &sb.data_home().join("bottles/bottles/Gaming/bottle.yml"),
        format!(
            "Name: Gaming\nRunner: soda-9.0-1\nParameters:\n  dxvk: true\n  gamemode: true\nExternal_Programs:\n  b1:\n    id: b1\n    name: Bottle Demo\n    path: {}\n",
            bottle_exe.display()
        ),
    );

    // 3. itch.io manifest fallback
    let itch_dir = sb.games_dir().join("ItchDemo");
    write_file(&itch_dir.join("itch.x86_64"), b"\x7fELF");
    write_file(
        &sb.config_home().join("itch/installs.json"),
        format!(
            r#"[{{"id":"itch-1","title":"Itch Demo","install_path":"{}","executable":"itch.x86_64"}}]"#,
            itch_dir.display()
        ),
    );

    let disc_out = sb.run(BIN_MAIN, &["discover", "--json"]);
    assert_eq!(disc_out.status.code(), Some(0));
    let disc = parse_json(&disc_out);
    assert_matches_schema("discovery-v1", &disc);
    let games = disc["games"].as_array().unwrap();

    let snap_steam_key = games
        .iter()
        .find(|g| g["instance"] == "steam-snap" && g["title"] == "Snap Steam Demo")
        .expect("Snap Steam discovered")["key"]
        .as_str()
        .unwrap()
        .to_owned();
    let bottle_key = games
        .iter()
        .find(|g| g["instance"] == "bottles-native" && g["title"] == "Bottle Demo")
        .expect("Bottles discovered")["key"]
        .as_str()
        .unwrap()
        .to_owned();
    let itch_key = games
        .iter()
        .find(|g| g["instance"] == "itch-native" && g["title"] == "Itch Demo")
        .expect("itch.io discovered")["key"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(games.iter().any(|g| g["title"] == "Shortcut Demo"));

    for key in [&snap_steam_key, &bottle_key, &itch_key] {
        let analyze_out = sb.run(BIN_MAIN, &["analyze", key, "--json"]);
        let report = parse_json(&analyze_out);
        assert_matches_schema("automatic-v3", &report);
    }

    // Dry-run & offline Steam enable-launcher against Snap Steam localconfig.vdf
    let dry = sb.run(
        BIN_MAIN,
        &[
            "profile",
            "enable-launcher",
            &snap_steam_key,
            "--dry-run",
            "--json",
        ],
    );
    assert_eq!(dry.status.code(), Some(0));
    let snap_vdf = snap_steam.join("userdata/123456/config/localconfig.vdf");
    assert!(!fs::read_to_string(&snap_vdf).unwrap().contains("gsa-run"));

    let en = sb.run(BIN_MAIN, &["profile", "enable-launcher", &snap_steam_key]);
    assert_eq!(en.status.code(), Some(0));
    assert!(
        fs::read_to_string(&snap_vdf)
            .unwrap()
            .contains("gsa-run %command% -novid")
    );
}
