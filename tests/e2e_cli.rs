//! Opaque-box E2E tests for CLI surface, binary parity, JSON schemas,
//! integrations, manual registrations, inspection guard, and snapshot CLI lifecycle.
mod e2e_common;

use e2e_common::*;
use serde_json::json;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};

// ============================================================================
// Tier 1: Primary Behavior (CLI, F6, F12)
// ============================================================================

#[test]
fn tier1_f12_cli_binary_parity_help_and_version() {
    let sb = Sandbox::new();
    let help_main = sb.run(BIN_MAIN, &["--help"]);
    let help_alias = sb.run(BIN_ALIAS, &["--help"]);
    assert_eq!(help_main.status.code(), Some(0));
    assert_eq!(help_alias.status.code(), Some(0));
    let help_text = stdout_str(&help_main);
    let help_alias_text = stdout_str(&help_alias);
    assert_eq!(
        help_text.replace("Usage: gamesetupadvisor", "Usage: <BIN>"),
        help_alias_text.replace("Usage: gsadvisor", "Usage: <BIN>")
    );
    assert!(help_main.stderr.is_empty());
    for subcmd in [
        "discover",
        "analyze",
        "integrations",
        "register",
        "list",
        "check",
        "inspect",
        "schema",
        "snapshot",
    ] {
        assert!(help_text.contains(subcmd), "missing subcommand {subcmd}");
    }

    let ver_main = sb.run(BIN_MAIN, &["--version"]);
    let ver_alias = sb.run(BIN_ALIAS, &["--version"]);
    assert_eq!(ver_main.status.code(), Some(0));
    assert_eq!(ver_alias.status.code(), Some(0));
    assert_eq!(ver_main.stdout, ver_alias.stdout);
    assert!(ver_main.stderr.is_empty());
    let ver_text = stdout_str(&ver_main);
    assert!(ver_text.starts_with("GameSetupAdvisor "));
    assert!(ver_text.contains("License: MIT"));
    assert!(ver_text.contains("not affiliated with"));
}

#[test]
fn tier1_f12_schema_all_seven_flags_compile_and_match_repo() {
    let sb = Sandbox::new();
    let mapping = [
        (&[][..], "report-v1"),
        (&["--inspection"][..], "inspection-v1"),
        (&["--automatic"][..], "automatic-v2"),
        (&["--discovery"][..], "discovery-v1"),
        (&["--snapshot"][..], "snapshot-v1"),
        (&["--comparison"][..], "comparison-v1"),
        (&["--reassessment"][..], "reassessment-v1"),
    ];
    for (flags, file_stem) in mapping {
        let mut args = vec!["schema"];
        args.extend_from_slice(flags);
        let out = sb.run(BIN_MAIN, &args);
        assert_eq!(out.status.code(), Some(0), "schema {file_stem} failed");
        assert!(out.stderr.is_empty());
        let emitted = parse_json(&out);
        let checked = load_schema(file_stem);
        assert_eq!(emitted, checked, "schema mismatch for {file_stem}");
        jsonschema::validator_for(&emitted).expect("schema must compile as valid JSON Schema");
    }
}

#[test]
fn tier1_f12_integrations_read_and_write_all_eight_instances() {
    let sb = Sandbox::new();
    let expected_instances = [
        "steam-native",
        "steam-flatpak",
        "faugus-native",
        "faugus-flatpak",
        "lutris-native",
        "lutris-flatpak",
        "heroic-native",
        "heroic-flatpak",
    ];
    let initial = sb.run(BIN_ALIAS, &["integrations", "--json"]);
    assert_eq!(initial.status.code(), Some(0));
    assert!(initial.stderr.is_empty());
    let map = parse_json(&initial);
    for inst in expected_instances {
        assert_eq!(map[inst], "auto", "default policy for {inst} must be auto");
    }

    let set_disabled = sb.run(
        BIN_MAIN,
        &["integrations", "steam-flatpak", "disabled", "--json"],
    );
    assert_eq!(set_disabled.status.code(), Some(0));
    assert_eq!(parse_json(&set_disabled)["steam-flatpak"], "disabled");

    let set_enabled = sb.run(
        BIN_ALIAS,
        &["integrations", "lutris-native", "enabled", "--json"],
    );
    assert_eq!(set_enabled.status.code(), Some(0));
    let updated = parse_json(&set_enabled);
    assert_eq!(updated["steam-flatpak"], "disabled");
    assert_eq!(updated["lutris-native"], "enabled");

    let policy_file = sb.config_home().join("gamesetupadvisor/integrations.json");
    assert_eq!(
        fs::metadata(&policy_file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(policy_file.parent().unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );

    let text_out = sb.run(BIN_MAIN, &["integrations"]);
    assert_eq!(text_out.status.code(), Some(0));
    assert!(stdout_str(&text_out).contains("steam-flatpak: Disabled"));
}

#[test]
fn tier1_f6_register_list_check_roundtrip() {
    for bin in BINARIES {
        let sb = Sandbox::new();
        let game_dir = sb.games_dir().join("demo");
        fs::create_dir_all(&game_dir).unwrap();
        let game_path = game_dir.to_str().unwrap();

        let reg = sb.run(
            bin,
            &[
                "register",
                "demo-game",
                "--profile",
                "baseline",
                "--path",
                game_path,
                "--launch-options",
                "PROTON_USE_WINED3D=0 PROTON_VKD3D_LOWLATENCY=1 %command%",
                "--env",
                "VKD3D_LOW_LATENCY_OFFSET=1500",
                "--runner-family",
                "cachyos_proton",
                "--runner-version",
                "10.0",
                "--runner-revision",
                SAMPLE_REV_A,
                "--graphics-api",
                "d3d12",
                "--gpu-vendor",
                "nvidia",
                "--frame-generation",
                "disabled",
            ],
        );
        assert_eq!(reg.status.code(), Some(0), "{}", stderr_str(&reg));
        assert!(stdout_str(&reg).contains("Registered demo-game (profile baseline)."));

        let list = sb.run(bin, &["list", "--json"]);
        assert_eq!(list.status.code(), Some(0));
        assert_eq!(
            parse_json(&list),
            json!([{"game_id": "demo-game", "profile_id": "baseline"}])
        );

        let check_json = sb.run(
            bin,
            &["check", "demo-game", "--profile", "baseline", "--json"],
        );
        assert_eq!(check_json.status.code(), Some(3));
        assert!(check_json.stderr.is_empty());
        let report = parse_json(&check_json);
        assert_matches_schema("report-v1", &report);
        assert_eq!(report["game_id"], "demo-game");
        assert_eq!(report["profile_id"], "baseline");
        assert_eq!(report["installation"], "$GAME");
        assert_no_leaks(&stdout_str(&check_json), &[game_path]);

        let check_text = sb.run(bin, &["check", "demo-game", "--profile", "baseline"]);
        assert_eq!(check_text.status.code(), Some(3));
        assert_no_leaks(&stdout_str(&check_text), &[game_path]);
    }
}

#[test]
fn tier1_f6_register_file_permissions_and_non_modification() {
    let sb = Sandbox::new();
    let game_dir = sb.games_dir().join("untouched");
    write_file(&game_dir.join("sentinel.dat"), b"immutable-game-bytes");
    let before_game = fingerprint_tree(&game_dir);

    let reg = sb.run(
        BIN_MAIN,
        &[
            "register",
            "untouched",
            "--path",
            game_dir.to_str().unwrap(),
            "--env",
            "PROTON_USE_WINED3D=1",
        ],
    );
    assert_eq!(reg.status.code(), Some(0));

    let reg_file = sb
        .config_home()
        .join("gamesetupadvisor/registrations/untouched.default.json");
    assert_eq!(
        fs::metadata(&reg_file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(reg_file.parent().unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    let before_reg = fs::read(&reg_file).unwrap();

    assert_eq!(
        sb.run(BIN_ALIAS, &["check", "untouched", "--json"])
            .status
            .code(),
        Some(3)
    );
    assert_eq!(fs::read(&reg_file).unwrap(), before_reg);
    assert_eq!(fingerprint_tree(&game_dir), before_game);
}

#[test]
fn tier1_f12_snapshot_list_empty_and_populated() {
    let sb = Sandbox::new();
    let empty_text = sb.run(BIN_MAIN, &["snapshot", "list"]);
    assert_eq!(empty_text.status.code(), Some(0));
    assert!(stdout_str(&empty_text).contains("No snapshots."));

    let empty_json = sb.run(BIN_ALIAS, &["snapshot", "list", "--json"]);
    assert_eq!(empty_json.status.code(), Some(0));
    assert_eq!(parse_json(&empty_json), json!([]));

    let mut b1 = SnapshotBuilder::windows_steam("steam-native-900000001-aaaaaaaaaaaa", 900_000_001);
    b1.finished_unix_ms = 1_700_000_001_000;
    let id1 = b1.write_to_sandbox(&sb);

    let mut b2 = SnapshotBuilder::windows_steam("steam-native-900000002-bbbbbbbbbbbb", 900_000_002);
    b2.finished_unix_ms = 1_700_000_002_000;
    let id2 = b2.write_to_sandbox(&sb);

    let populated = sb.run(BIN_MAIN, &["snapshot", "list", "--json"]);
    assert_eq!(populated.status.code(), Some(0));
    let list = parse_json(&populated);
    let arr = list.as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0]["id"], id1);
    assert_eq!(arr[1]["id"], id2);

    let filtered = sb.run(
        BIN_ALIAS,
        &[
            "snapshot",
            "list",
            "steam-native-900000002-bbbbbbbbbbbb",
            "--json",
        ],
    );
    assert_eq!(filtered.status.code(), Some(0));
    assert_eq!(parse_json(&filtered).as_array().unwrap().len(), 1);
    assert_eq!(parse_json(&filtered)[0]["id"], id2);
}

#[test]
fn tier1_f12_snapshot_show_json_and_text_roundtrip() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-111111111111", 900_000_001);
    let (id, _) = b.write_with_binary_advice(&sb);

    let show_json = sb.run(BIN_MAIN, &["snapshot", "show", &id, "--json"]);
    assert_eq!(show_json.status.code(), Some(0));
    assert!(show_json.stderr.is_empty());
    let val = parse_json(&show_json);
    assert_matches_schema("snapshot-v1", &val);
    assert_eq!(val["id"], id);

    let show_text = sb.run(BIN_ALIAS, &["snapshot", "show", &id]);
    assert_eq!(show_text.status.code(), Some(0));
    let txt = stdout_str(&show_text);
    assert!(txt.contains(&format!("Snapshot: {id}")));
    assert!(txt.contains("Suggested launch options:"));
}

#[test]
fn tier1_f12_snapshot_mark_worked_well_and_unmarked() {
    let sb = Sandbox::new();
    let b = SnapshotBuilder::windows_steam("steam-native-900000001-222222222222", 900_000_001);
    let id = b.write_to_sandbox(&sb);
    let snap_path = sb
        .data_home()
        .join(format!("gamesetupadvisor/snapshots/{id}.json"));
    let original_bytes = fs::read(&snap_path).unwrap();

    let mark_well = sb.run(
        BIN_MAIN,
        &["snapshot", "mark", &id, "worked-well", "--json"],
    );
    assert_eq!(mark_well.status.code(), Some(0));
    let m1 = parse_json(&mark_well);
    assert_eq!(m1["snapshot"], id);
    assert_eq!(m1["value"], "worked_well");
    assert_eq!(m1["basis"], "user_experience");
    assert_eq!(fs::read(&snap_path).unwrap(), original_bytes);

    let listed = parse_json(&sb.run(BIN_ALIAS, &["snapshot", "list", "--json"]));
    assert_eq!(listed[0]["mark"]["value"], "worked_well");

    let unmark = sb.run(BIN_ALIAS, &["snapshot", "mark", &id, "unmarked", "--json"]);
    assert_eq!(unmark.status.code(), Some(0));
    assert_eq!(parse_json(&unmark)["value"], "unmarked");
    assert_eq!(fs::read(&snap_path).unwrap(), original_bytes);
}

#[test]
fn tier1_f12_snapshot_compare_and_reassess_roundtrip() {
    let sb = Sandbox::new();
    let key = "steam-native-900000001-333333333333";
    let b1 = SnapshotBuilder::windows_steam(key, 900_000_001).with_graphics_var(
        "DXVK_STATE_CACHE",
        "0",
        "steam.launch_options",
    );
    let id1 = b1.write_to_sandbox(&sb);

    let mut b2 = SnapshotBuilder::windows_steam(key, 900_000_001).with_proton_var(
        "PROTON_USE_NTSYNC",
        "1",
        "steam.launch_options",
    );
    b2.finished_unix_ms += 5000;
    let id2 = b2.write_to_sandbox(&sb);

    let cmp = sb.run(BIN_MAIN, &["snapshot", "compare", &id1, &id2, "--json"]);
    assert_eq!(cmp.status.code(), Some(0));
    let cmp_val = parse_json(&cmp);
    assert_matches_schema("comparison-v1", &cmp_val);
    assert_eq!(cmp_val["before"], id1);
    assert_eq!(cmp_val["after"], id2);

    let reassess = sb.run(BIN_ALIAS, &["snapshot", "reassess", &id1, "--json"]);
    assert_eq!(reassess.status.code(), Some(3));
    let r_val = parse_json(&reassess);
    assert_matches_schema("reassessment-v1", &r_val);
    assert_eq!(r_val["based_on"], id1);
    assert_eq!(r_val["captured_status"], "partial");
}

#[test]
fn tier1_f6_inspect_pe_or_host_visibility_fail_closed() {
    let sb = Sandbox::new();
    let game_dir = sb.games_dir().join("pe-game");
    write_file(
        &game_dir.join("bin/game64.exe"),
        build_pe_fixture(
            64,
            "d3d12.dll",
            "D3D12CreateDevice",
            "vkGetInstanceProcAddr",
        ),
    );
    write_file(
        &game_dir.join("bin/helper32.dll"),
        build_pe_fixture(32, "d3d9.dll", "Direct3DCreate9", "vkGetInstanceProcAddr"),
    );
    let reg = sb.run(
        BIN_MAIN,
        &["register", "pe-game", "--path", game_dir.to_str().unwrap()],
    );
    assert_eq!(reg.status.code(), Some(0));

    let out = sb.run(
        BIN_ALIAS,
        &[
            "inspect",
            "pe-game",
            "--file",
            "bin/game64.exe",
            "--file",
            "bin/helper32.dll",
            "--json",
        ],
    );
    let val = parse_json(&out);
    assert_matches_schema("inspection-v1", &val);
    assert_no_leaks(
        &stdout_str(&out),
        &[game_dir.to_str().unwrap(), "PRIVATE-FIXTURE-NAME"],
    );

    if is_host_visibility_blocked(&out, Some(&val)) {
        assert_eq!(val["status"], "blocked");
        assert!(val["files"].as_array().unwrap().is_empty());
        return;
    }

    assert_eq!(out.status.code(), Some(3));
    let files = val["files"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0]["evidence"]["format"], "pe32_plus");
    assert_eq!(files[0]["evidence"]["architecture"], "x86_64");
    assert_eq!(files[1]["evidence"]["format"], "pe32");
    assert_eq!(files[1]["evidence"]["architecture"], "x86");
}

#[test]
fn tier1_f6_multi_profile_check_isolation_and_deterministic_listing() {
    let sb = Sandbox::new();
    let game_dir = sb.games_dir().join("multi-prof");
    write_file(&game_dir.join("sentinel.bin"), b"readonly");
    let before = fingerprint_tree(&game_dir);

    assert_eq!(
        sb.run(
            BIN_MAIN,
            &[
                "register",
                "multi-prof",
                "--profile",
                "baseline",
                "--path",
                game_dir.to_str().unwrap(),
                "--env",
                "PROTON_USE_WINED3D=0",
            ],
        )
        .status
        .code(),
        Some(0)
    );
    assert_eq!(
        sb.run(
            BIN_ALIAS,
            &[
                "register",
                "multi-prof",
                "--profile",
                "alternate",
                "--path",
                game_dir.to_str().unwrap(),
                "--env",
                "PROTON_USE_WINED3D=1",
            ],
        )
        .status
        .code(),
        Some(0)
    );

    let list = parse_json(&sb.run(BIN_MAIN, &["list", "--json"]));
    assert_eq!(
        list,
        json!([
            {"game_id": "multi-prof", "profile_id": "alternate"},
            {"game_id": "multi-prof", "profile_id": "baseline"}
        ])
    );

    let c_alt = parse_json(&sb.run(
        BIN_MAIN,
        &["check", "multi-prof", "--profile", "alternate", "--json"],
    ));
    let c_base = parse_json(&sb.run(
        BIN_ALIAS,
        &["check", "multi-prof", "--profile", "baseline", "--json"],
    ));
    assert_eq!(c_alt["profile_id"], "alternate");
    assert_eq!(c_base["profile_id"], "baseline");
    assert_ne!(
        c_alt["settings"][0]["configured"]["value"],
        c_base["settings"][0]["configured"]["value"]
    );
    assert_eq!(fingerprint_tree(&game_dir), before);
}

// ============================================================================
// Tier 2: Boundary Value Analysis & Corner Cases (CLI, F6, F12)
// ============================================================================

#[test]
fn tier2_f12_no_args_and_unknown_subcommand_exit_2() {
    let sb = Sandbox::new();
    for args in [
        &[][..],
        &["nonexistent-subcommand"][..],
        &["--unknown-flag"][..],
        &["snapshot"][..],
        &["snapshot", "bogus"][..],
    ] {
        let out = sb.run(BIN_MAIN, args);
        assert_eq!(out.status.code(), Some(2), "args={args:?}");
        assert!(out.stdout.is_empty());
        assert!(!out.stderr.is_empty());
    }
}

#[test]
fn tier2_f12_schema_conflicting_flags_exit_2() {
    let sb = Sandbox::new();
    for args in [
        &["schema", "--inspection", "--automatic"][..],
        &["schema", "--snapshot", "--comparison"][..],
        &["schema", "--discovery", "--reassessment"][..],
    ] {
        let out = sb.run(BIN_ALIAS, args);
        assert_eq!(out.status.code(), Some(2), "args={args:?}");
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn tier2_f12_integrations_invalid_instance_and_policy_exit_2() {
    let sb = Sandbox::new();
    for args in [
        &["integrations", "unknown-launcher"][..],
        &["integrations", "steam-native", "bogus"][..],
        &["integrations", "disabled"][..],
    ] {
        let out = sb.run(BIN_MAIN, args);
        assert_eq!(out.status.code(), Some(2), "args={args:?}");
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn tier2_f6_register_invalid_game_id_and_profile_boundaries() {
    let sb = Sandbox::new();
    let game_dir = sb.games_dir().join("bounds");
    fs::create_dir_all(&game_dir).unwrap();
    let gpath = game_dir.to_str().unwrap();

    // Valid 1-char and 64-char boundaries
    let max_id = "a".repeat(64);
    for valid in ["a", &max_id] {
        let ok = sb.run(BIN_MAIN, &["register", valid, "--path", gpath]);
        assert_eq!(ok.status.code(), Some(0), "valid id len={}", valid.len());
    }

    // Invalid IDs & profiles
    let too_long = "a".repeat(65);
    for bad in [
        "",
        "UpperCase",
        "-starts-dash",
        "_starts_under",
        "bad/slash",
        "bad.dot",
        &too_long,
    ] {
        let out = sb.run(BIN_MAIN, &["register", bad, "--path", gpath]);
        assert_eq!(out.status.code(), Some(2), "expected exit 2 for id `{bad}`");

        let prof_out = sb.run(
            BIN_MAIN,
            &["register", "ok-id", "--profile", bad, "--path", gpath],
        );
        assert_eq!(
            prof_out.status.code(),
            Some(2),
            "expected exit 2 for profile `{bad}`"
        );
    }
}

#[test]
fn tier2_f6_register_invalid_path_and_enum_revisions_exit_2() {
    let sb = Sandbox::new();
    let game_dir = sb.games_dir().join("enums");
    fs::create_dir_all(&game_dir).unwrap();
    let gpath = game_dir.to_str().unwrap();

    let bad_rev_39 = "a".repeat(39);
    let bad_rev_41 = "a".repeat(41);
    let bad_rev_upper = "A".repeat(40);
    let cases: Vec<Vec<&str>> = vec![
        vec!["register", "g1", "--path", "relative/dir"],
        vec![
            "register",
            "g2",
            "--path",
            gpath,
            "--runner-revision",
            &bad_rev_39,
        ],
        vec![
            "register",
            "g3",
            "--path",
            gpath,
            "--runner-revision",
            &bad_rev_41,
        ],
        vec![
            "register",
            "g4",
            "--path",
            gpath,
            "--runner-revision",
            &bad_rev_upper,
        ],
        vec![
            "register",
            "g5",
            "--path",
            gpath,
            "--vkd3d-revision",
            "not-hex",
        ],
        vec![
            "register",
            "g6",
            "--path",
            gpath,
            "--runner-family",
            "lutris_proton",
        ],
        vec![
            "register",
            "g7",
            "--path",
            gpath,
            "--graphics-api",
            "opengl",
        ],
        vec!["register", "g8", "--path", gpath, "--gpu-vendor", "matrox"],
        vec![
            "register",
            "g9",
            "--path",
            gpath,
            "--frame-generation",
            "xess",
        ],
        vec![
            "register",
            "g10",
            "--path",
            gpath,
            "--low-latency-component",
            "maybe",
        ],
    ];
    for args in cases {
        let out = sb.run(BIN_ALIAS, &args);
        assert_eq!(out.status.code(), Some(2), "args={args:?}");
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn tier2_f6_register_duplicate_create_only_and_corrupt_json() {
    let sb = Sandbox::new();
    let game_dir = sb.games_dir().join("dup");
    fs::create_dir_all(&game_dir).unwrap();
    let gpath = game_dir.to_str().unwrap();

    assert_eq!(
        sb.run(BIN_MAIN, &["register", "dup-game", "--path", gpath])
            .status
            .code(),
        Some(0)
    );
    let reg_path = sb
        .config_home()
        .join("gamesetupadvisor/registrations/dup-game.default.json");
    let orig = fs::read(&reg_path).unwrap();

    // Duplicate registration must fail with exit 2 and not overwrite
    let dup = sb.run(BIN_MAIN, &["register", "dup-game", "--path", "/other/path"]);
    assert_eq!(dup.status.code(), Some(2));
    assert_eq!(fs::read(&reg_path).unwrap(), orig);

    // Future schema_version rejected
    let mut val: serde_json::Value = serde_json::from_slice(&orig).unwrap();
    val["schema_version"] = "v999".into();
    fs::write(&reg_path, serde_json::to_vec(&val).unwrap()).unwrap();
    let fut = sb.run(BIN_MAIN, &["check", "dup-game", "--json"]);
    assert_eq!(fut.status.code(), Some(2));
    assert!(fut.stdout.is_empty());

    // Corrupt JSON rejected without leaking raw file content
    fs::write(&reg_path, b"{\"SYNTHETIC_SECRET_DO_NOT_EXPORT\": broken").unwrap();
    let corrupt = sb.run(BIN_MAIN, &["check", "dup-game", "--json"]);
    assert_eq!(corrupt.status.code(), Some(2));
    assert_no_leaks(&stderr_str(&corrupt), &["SYNTHETIC_SECRET_DO_NOT_EXPORT"]);
}

#[test]
fn tier2_f6_symlinked_xdg_config_data_state_rejected_exit_2() {
    // 1. Symlinked XDG_CONFIG_HOME/gamesetupadvisor
    {
        let sb = Sandbox::new();
        let outside = sb.root().join("outside-cfg");
        fs::create_dir_all(&outside).unwrap();
        symlink(&outside, sb.config_home().join("gamesetupadvisor")).unwrap();

        let r1 = sb.run(BIN_MAIN, &["register", "sym", "--path", "/tmp/nonexistent"]);
        assert_eq!(r1.status.code(), Some(2));
        let r2 = sb.run(BIN_ALIAS, &["integrations", "steam-native", "disabled"]);
        assert_eq!(r2.status.code(), Some(2));
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
    }

    // 2. Symlinked XDG_DATA_HOME/gamesetupadvisor
    {
        let sb = Sandbox::new();
        let outside = sb.root().join("outside-data");
        fs::create_dir_all(&outside).unwrap();
        symlink(&outside, sb.data_home().join("gamesetupadvisor")).unwrap();

        let r = sb.run(BIN_MAIN, &["snapshot", "list", "--json"]);
        assert_eq!(r.status.code(), Some(2));
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
    }

    // 3. Symlinked XDG_STATE_HOME/gamesetupadvisor
    {
        let sb = Sandbox::new();
        let b = SnapshotBuilder::windows_steam("steam-native-900000001-444444444444", 900_000_001);
        let id = b.write_to_sandbox(&sb);
        let outside = sb.root().join("outside-state");
        fs::create_dir_all(&outside).unwrap();
        symlink(&outside, sb.state_home().join("gamesetupadvisor")).unwrap();

        let r = sb.run(BIN_MAIN, &["snapshot", "mark", &id, "worked-well"]);
        assert_eq!(r.status.code(), Some(2));
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
    }
}

#[test]
fn tier2_f6_inspect_path_traversal_and_invalid_args_exit_2() {
    let sb = Sandbox::new();
    let game_dir = sb.games_dir().join("trav");
    fs::create_dir_all(&game_dir).unwrap();
    assert_eq!(
        sb.run(
            BIN_MAIN,
            &["register", "trav", "--path", game_dir.to_str().unwrap()],
        )
        .status
        .code(),
        Some(0)
    );

    for bad_file in ["../outside.dll", "/etc/passwd", ".", "a/../b.dll"] {
        let out = sb.run(BIN_MAIN, &["inspect", "trav", "--file", bad_file, "--json"]);
        assert_eq!(out.status.code(), Some(2), "bad_file={bad_file}");
        assert!(out.stdout.is_empty());
    }

    // 33 --file arguments exceeds the 32-file selection limit
    let mut args = vec!["inspect", "trav"];
    for _ in 0..33 {
        args.extend(["--file", "a.exe"]);
    }
    let too_many = sb.run(BIN_ALIAS, &args);
    assert_eq!(too_many.status.code(), Some(2));
    assert!(too_many.stdout.is_empty());

    // Missing registration
    let missing = sb.run(BIN_MAIN, &["inspect", "no-such-game", "--file", "a.exe"]);
    assert_eq!(missing.status.code(), Some(2));
}

#[test]
fn tier2_f6_analyze_target_fps_bounds_and_conflict_exit_2() {
    let sb = Sandbox::new();
    let steam = sb.data_home().join("Steam");
    create_steam_game(&steam, 900_000_001, "FPS Bounds", "FPSBounds", "", None);
    let disc = parse_json(&sb.run(BIN_MAIN, &["discover", "--json"]));
    let key = disc["games"][0]["key"].as_str().unwrap().to_owned();

    for bad_args in [
        vec!["analyze", &key, "--target-fps", "0"],
        vec!["analyze", &key, "--target-fps", "1001"],
        vec!["analyze", &key, "--target-fps", "120", "--maximum-fps"],
        vec!["analyze", &key, "--session-log", "relative/proton.log"],
        vec!["analyze", "nonexistent-key-000000000000"],
        vec!["snapshot", "save", &key, "--target-fps", "0"],
        vec![
            "snapshot",
            "save",
            &key,
            "--target-fps",
            "60",
            "--maximum-fps",
        ],
    ] {
        let out = sb.run(BIN_ALIAS, &bad_args);
        assert_eq!(out.status.code(), Some(2), "bad_args={bad_args:?}");
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn tier2_f12_snapshot_invalid_ids_and_tampered_hash_rejected_exit_2() {
    let sb = Sandbox::new();
    let b = SnapshotBuilder::windows_steam("steam-native-900000001-555555555555", 900_000_001);
    let id = b.write_to_sandbox(&sb);

    let short = "a".repeat(63);
    let long = "a".repeat(65);
    let upper = "A".repeat(64);
    for bad_id in [
        short.as_str(),
        long.as_str(),
        upper.as_str(),
        "../etc/passwd",
        "not-a-hash",
    ] {
        for sub in ["show", "reassess"] {
            let out = sb.run(BIN_MAIN, &["snapshot", sub, bad_id]);
            assert_eq!(out.status.code(), Some(2), "sub={sub}, id={bad_id}");
            assert!(out.stdout.is_empty());
        }
    }

    // Tamper with snapshot content without updating its filename/hash
    let snap_path = sb
        .data_home()
        .join(format!("gamesetupadvisor/snapshots/{id}.json"));
    let mut snap_val: serde_json::Value =
        serde_json::from_slice(&fs::read(&snap_path).unwrap()).unwrap();
    snap_val["capture"]["report"]["game"]["title"] = "Tampered".into();
    fs::write(&snap_path, serde_json::to_vec(&snap_val).unwrap()).unwrap();

    for sub in ["show", "reassess"] {
        let out = sb.run(BIN_ALIAS, &["snapshot", sub, &id]);
        assert_eq!(out.status.code(), Some(2), "tampered {sub} must fail");
    }
}

#[test]
fn tier2_f12_snapshot_compare_different_games_or_instances_exit_2() {
    let sb = Sandbox::new();
    let b1 = SnapshotBuilder::windows_steam("steam-native-900000001-666666666666", 900_000_001);
    let b2 = SnapshotBuilder::windows_steam("steam-native-900000002-777777777777", 900_000_002);
    let id1 = b1.write_to_sandbox(&sb);
    let id2 = b2.write_to_sandbox(&sb);

    let diff_game = sb.run(BIN_MAIN, &["snapshot", "compare", &id1, &id2, "--json"]);
    assert_eq!(diff_game.status.code(), Some(2));
    assert!(diff_game.stdout.is_empty());

    // Tamper local_instance mismatch check via list/compare boundary:
    // create a snapshot with a different local_instance token
    let snap2_path = sb
        .data_home()
        .join(format!("gamesetupadvisor/snapshots/{id2}.json"));
    let mut s2_val: serde_json::Value =
        serde_json::from_slice(&fs::read(&snap2_path).unwrap()).unwrap();
    s2_val["capture"]["key"]["game"] = "steam-native-900000001-666666666666".into();
    s2_val["capture"]["key"]["local_instance"] = "f".repeat(64).into();
    s2_val["capture"]["report"]["game"]["key"] = "steam-native-900000001-666666666666".into();
    let new_id2 = sha256_hex(&canonical_json_bytes(&s2_val["capture"]));
    s2_val["id"] = new_id2.clone().into();
    let new_path = sb
        .data_home()
        .join(format!("gamesetupadvisor/snapshots/{new_id2}.json"));
    fs::write(&new_path, canonical_json_bytes(&s2_val)).unwrap();
    fs::set_permissions(&new_path, fs::Permissions::from_mode(0o600)).unwrap();

    let diff_instance = sb.run(BIN_ALIAS, &["snapshot", "compare", &id1, &new_id2]);
    assert_eq!(diff_instance.status.code(), Some(2));
}

#[test]
fn tier2_f6_relative_xdg_env_paths_rejected_exit_2() {
    let sb = Sandbox::new();
    let abs_home = sb.home();
    let abs_cfg = sb.config_home();
    let abs_data = sb.data_home();
    let abs_state = sb.state_home();
    let h = abs_home.to_str().unwrap();
    let c = abs_cfg.to_str().unwrap();
    let d = abs_data.to_str().unwrap();
    let s = abs_state.to_str().unwrap();

    // Relative HOME
    let r_home = sb.run_raw_env(
        BIN_MAIN,
        &["discover"],
        &[
            ("HOME", "rel/home"),
            ("XDG_CONFIG_HOME", c),
            ("XDG_DATA_HOME", d),
        ],
    );
    assert_eq!(r_home.status.code(), Some(2));

    // Relative XDG_CONFIG_HOME
    let r_cfg = sb.run_raw_env(
        BIN_MAIN,
        &["list"],
        &[
            ("HOME", h),
            ("XDG_CONFIG_HOME", "rel/cfg"),
            ("XDG_DATA_HOME", d),
        ],
    );
    assert_eq!(r_cfg.status.code(), Some(2));

    // Relative XDG_DATA_HOME
    let r_data = sb.run_raw_env(
        BIN_MAIN,
        &["snapshot", "list"],
        &[
            ("HOME", h),
            ("XDG_DATA_HOME", "rel/data"),
            ("XDG_STATE_HOME", s),
        ],
    );
    assert_eq!(r_data.status.code(), Some(2));

    // Relative XDG_STATE_HOME
    let r_state = sb.run_raw_env(
        BIN_MAIN,
        &["snapshot", "list"],
        &[
            ("HOME", h),
            ("XDG_DATA_HOME", d),
            ("XDG_STATE_HOME", "rel/state"),
        ],
    );
    assert_eq!(r_state.status.code(), Some(2));
}

#[test]
fn tier2_f6_shell_metacharacters_and_secrets_in_register_never_executed_or_leaked() {
    let sb = Sandbox::new();
    let game_dir = sb.games_dir().join("shell-trap");
    fs::create_dir_all(&game_dir).unwrap();
    let marker = sb.root().join("EXECUTED_TRAP");

    let reg = sb.run(
        BIN_MAIN,
        &[
            "register",
            "shell-trap",
            "--path",
            game_dir.to_str().unwrap(),
            "--launch-options",
            "$(touch EXECUTED_TRAP) `id` ; rm -rf / %command%",
            "--env",
            "API_KEY=SYNTHETIC_SECRET_DO_NOT_EXPORT",
            "--env",
            "PROTON_USE_WINED3D=1",
        ],
    );
    assert_eq!(reg.status.code(), Some(0));
    assert!(!marker.exists());

    let check = sb.run(BIN_ALIAS, &["check", "shell-trap", "--json"]);
    assert_eq!(check.status.code(), Some(3));
    assert!(!marker.exists());

    let out_str = stdout_str(&check);
    assert_no_leaks(
        &out_str,
        &[
            "SYNTHETIC_SECRET_DO_NOT_EXPORT",
            "API_KEY",
            "EXECUTED_TRAP",
            game_dir.to_str().unwrap(),
        ],
    );

    let stored = fs::read_to_string(
        sb.config_home()
            .join("gamesetupadvisor/registrations/shell-trap.default.json"),
    )
    .unwrap();
    assert_no_leaks(
        &stored,
        &["SYNTHETIC_SECRET_DO_NOT_EXPORT", "EXECUTED_TRAP"],
    );
}

#[test]
fn tier2_f6_unreadable_chmod_000_game_dir_check_and_discover_safe() {
    let sb = Sandbox::new();
    let game_dir = sb.games_dir().join("locked-dir");
    write_file(&game_dir.join("sentinel.txt"), b"locked");
    fs::set_permissions(&game_dir, fs::Permissions::from_mode(0o000)).unwrap();

    let reg = sb.run(
        BIN_MAIN,
        &[
            "register",
            "locked-game",
            "--path",
            game_dir.to_str().unwrap(),
            "--env",
            "PROTON_USE_WINED3D=1",
        ],
    );
    assert_eq!(reg.status.code(), Some(0));

    let check = sb.run(BIN_MAIN, &["check", "locked-game", "--json"]);
    assert_eq!(check.status.code(), Some(3));
    let disc = sb.run(BIN_ALIAS, &["discover", "--json"]);
    assert_eq!(disc.status.code(), Some(0));
    let disc_val = parse_json(&disc);
    assert_matches_schema("discovery-v1", &disc_val);
    assert_eq!(disc_val["games"][0]["title"], "locked-game (default)");

    // Restore permissions so TempDir cleanup succeeds cleanly
    fs::set_permissions(&game_dir, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(fs::read(game_dir.join("sentinel.txt")).unwrap(), b"locked");
}
