//! Ported CLI verification suites (formerly scripts/check_{settings,unprivileged,inspection,collection}.py)
//! plus comprehensive tests for Sprint 3 S3-M4 CLI parity, debug-bundle, completions, manpage,
//! ISO-8601 timestamps, and NO_COLOR table rendering.
mod e2e_common;

use e2e_common::*;
use rusqlite::Connection;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Seek, SeekFrom, Write},
    os::unix::fs::{PermissionsExt, symlink},
    path::PathBuf,
    process::{Child, Command, Stdio},
};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn find_system_tool(candidates: &[&str]) -> Option<PathBuf> {
    candidates.iter().map(PathBuf::from).find(|p| p.is_file())
}

struct ChildGuard(Option<Child>);

impl ChildGuard {
    fn new(child: Child) -> Self {
        Self(Some(child))
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

// ============================================================================
// 1. Port of scripts/check_settings.py
// ============================================================================

#[test]
fn ported_check_settings_matrix_and_no_shell_execution() {
    let toggle = "proton_vkd3d_low_latency";
    let offset = "vkd3d_low_latency_offset";
    let boolean = |v: bool| json!({"kind": "boolean", "value": v});
    let integer = |v: i64| json!({"kind": "integer", "value": v});
    let unknown = json!({"kind": "unknown"});

    let mut cases: Vec<(&str, Vec<String>, &str, Value)> = vec![
        ("unspecified", vec![], toggle, Value::Null),
        (
            "disabled",
            vec!["--env".into(), "PROTON_VKD3D_LOWLATENCY=0".into()],
            toggle,
            boolean(false),
        ),
        (
            "enabled",
            vec![
                "--launch-options".into(),
                "PROTON_VKD3D_LOWLATENCY=1 %command%".into(),
            ],
            toggle,
            boolean(true),
        ),
        (
            "override",
            vec![
                "--env".into(),
                "PROTON_VKD3D_LOWLATENCY=1".into(),
                "--launch-options".into(),
                "PROTON_VKD3D_LOWLATENCY=0 %command%".into(),
            ],
            toggle,
            boolean(false),
        ),
        (
            "last-assignment",
            vec![
                "--launch-options".into(),
                "PROTON_VKD3D_LOWLATENCY=0 PROTON_VKD3D_LOWLATENCY=1 %command%".into(),
            ],
            toggle,
            boolean(true),
        ),
        (
            "quoted-value",
            vec![
                "--launch-options".into(),
                "PROTON_VKD3D_LOWLATENCY='1' %command%".into(),
            ],
            toggle,
            boolean(true),
        ),
        (
            "quoted-name",
            vec![
                "--launch-options".into(),
                "'PROTON_VKD3D_LOWLATENCY=1' %command%".into(),
            ],
            toggle,
            unknown.clone(),
        ),
        (
            "wrapper",
            vec![
                "--launch-options".into(),
                "gamemoderun PROTON_VKD3D_LOWLATENCY=1 %command%".into(),
            ],
            toggle,
            unknown.clone(),
        ),
        (
            "dynamic",
            vec![
                "--launch-options".into(),
                "PROTON_VKD3D_LOWLATENCY=$(touch SHOULD_NOT_EXIST) %command%".into(),
            ],
            toggle,
            unknown.clone(),
        ),
        (
            "invalid-toggle",
            vec!["--env".into(), "PROTON_VKD3D_LOWLATENCY=maybe".into()],
            toggle,
            unknown,
        ),
        (
            "compat-draft",
            vec!["--env".into(), "STEAM_COMPAT_CONFIG=vkd3dlowlatency".into()],
            toggle,
            Value::Null,
        ),
        (
            "fg-disabled",
            vec![
                "--env".into(),
                "PROTON_VKD3D_LOWLATENCY=1".into(),
                "--frame-generation".into(),
                "disabled".into(),
            ],
            toggle,
            boolean(true),
        ),
        (
            "fg-dlss",
            vec![
                "--env".into(),
                "PROTON_VKD3D_LOWLATENCY=1".into(),
                "--frame-generation".into(),
                "dlss".into(),
            ],
            toggle,
            boolean(true),
        ),
    ];
    for value in [-1, 0, 100, 500, 501] {
        cases.push((
            match value {
                -1 => "offset-neg1",
                0 => "offset-0",
                100 => "offset-100",
                500 => "offset-500",
                _ => "offset-501",
            },
            vec!["--env".into(), format!("VKD3D_LOW_LATENCY_OFFSET={value}")],
            offset,
            integer(value),
        ));
    }

    let sb = Sandbox::new();
    for (name, options, setting, expected) in cases {
        let mut reg_args = vec![
            "register".to_owned(),
            name.to_owned(),
            "--path".to_owned(),
            "/synthetic/games/settings-matrix".to_owned(),
        ];
        reg_args.extend(options);
        let reg_refs: Vec<&str> = reg_args.iter().map(String::as_str).collect();
        let reg = sb.run(BIN_ALIAS, &reg_refs);
        assert_eq!(reg.status.code(), Some(0), "{name}: {}", stderr_str(&reg));

        let checked = sb.run(BIN_ALIAS, &["check", name, "--json"]);
        assert_eq!(checked.status.code(), Some(3), "{name}");
        assert!(
            checked.stderr.is_empty(),
            "{name}: {}",
            stderr_str(&checked)
        );
        let report = parse_json(&checked);
        assert_eq!(report["status"], "partial", "{name}");

        let settings = report["settings"].as_array().expect("settings array");
        assert_eq!(settings.len(), 4, "{name}");
        let item = settings
            .iter()
            .find(|item| item["setting"] == setting)
            .unwrap_or_else(|| panic!("missing setting {setting} in {name}"));
        assert_eq!(item["configured"]["value"], expected, "{name}");
        for s in settings {
            assert_eq!(s["recommendation"], "insufficient_basis", "{name}");
            assert_eq!(s["review_status"], "draft", "{name}");
            assert_eq!(s["reasons"], json!(["rule_unreviewed"]), "{name}");
        }
        assert!(
            report["facts"]["features"]["observed_low_latency"]["value"].is_null(),
            "{name}"
        );
        assert!(!sb.root().join("SHOULD_NOT_EXIST").exists(), "{name}");
    }
}

// ============================================================================
// 2. Port of scripts/check_unprivileged.py
// ============================================================================

#[test]
fn ported_check_unprivileged_no_elevation_and_xdg_confinement() {
    let sb = Sandbox::new();
    let game = sb.games_dir().join("unpriv-game");
    fs::create_dir_all(&game).unwrap();

    let traps = sb.root().join("traps");
    fs::create_dir_all(&traps).unwrap();
    let marker = sb.root().join("elevation-attempted");
    for tool in ["sudo", "pkexec", "su"] {
        let trap = traps.join(tool);
        fs::write(
            &trap,
            "#!/bin/sh\nprintf 'attempted\\n' >> \"$ELEVATION_MARKER\"\nexit 99\n",
        )
        .unwrap();
        fs::set_permissions(&trap, fs::Permissions::from_mode(0o755)).unwrap();
    }

    let traps_str = traps.to_str().unwrap();
    let marker_str = marker.to_str().unwrap();
    let before = fingerprint_tree(sb.root());

    let schema_exit = if cfg!(feature = "schema") { 0 } else { 2 };
    for binary in BINARIES {
        let cases: &[(&[&str], i32)] = &[
            (&["--help"], 0),
            (&["--version"], 0),
            (&["-V"], 0),
            (&[], 2),
            (&["list", "--json"], 0),
            (&["schema"], schema_exit),
            (&["check", "missing", "--json"], 2),
            (&["snapshot", "list", "--json"], 0),
            (&["snapshot", "show", "invalid"], 2),
            (&["schema", "--snapshot"], schema_exit),
            (&["schema", "--comparison"], schema_exit),
            (&["schema", "--reassessment"], schema_exit),
            (&["profile", "list", "--json"], 0),
        ];
        for (args, expected) in cases {
            let out = sb.run_with_env(
                binary,
                args,
                &[("PATH", traps_str), ("ELEVATION_MARKER", marker_str)],
            );
            assert_eq!(
                out.status.code(),
                Some(*expected),
                "{binary} {args:?}: stderr={}",
                stderr_str(&out)
            );
            if *expected == 0 {
                assert!(out.stderr.is_empty(), "{binary} {args:?}");
            }
        }
    }
    assert!(
        !marker.exists(),
        "CLI attempted elevation via sudo/pkexec/su"
    );
    assert_eq!(
        fingerprint_tree(sb.root()),
        before,
        "read-only smoke commands wrote files"
    );

    for (idx, binary) in BINARIES.iter().enumerate() {
        let label = format!("unpriv-{idx}");
        let reg = sb.run_with_env(
            binary,
            &[
                "register",
                &label,
                "--path",
                "/synthetic/unread/game",
                "--env",
                "API_TOKEN=synthetic-secret",
                "--env",
                "PROTON_USE_WINED3D=0",
            ],
            &[("PATH", traps_str), ("ELEVATION_MARKER", marker_str)],
        );
        assert_eq!(reg.status.code(), Some(0), "{}", stderr_str(&reg));

        let reg_path = sb.config_home().join(format!(
            "gamesetupadvisor/registrations/{label}.default.json"
        ));
        let orig = fs::read(&reg_path).unwrap();
        assert!(!String::from_utf8_lossy(&orig).contains("synthetic-secret"));
        assert_eq!(
            fs::metadata(&reg_path).unwrap().permissions().mode() & 0o777,
            0o600
        );

        for fmt_args in [&[][..], &["--json"][..]] {
            let mut args = vec!["check", &label];
            args.extend_from_slice(fmt_args);
            let out = sb.run_with_env(binary, &args, &[("PATH", traps_str)]);
            assert_eq!(out.status.code(), Some(3));
            assert!(out.stderr.is_empty());
            assert_no_leaks(
                &stdout_str(&out),
                &["synthetic-secret", "/synthetic/unread/game"],
            );
            if !fmt_args.is_empty() {
                assert_eq!(parse_json(&out)["status"], "partial");
            }
        }
        assert_eq!(fs::read(&reg_path).unwrap(), orig);

        let hist_label = format!("history-{idx}");
        assert_eq!(
            sb.run(
                binary,
                &["register", &hist_label, "--path", game.to_str().unwrap()],
            )
            .status
            .code(),
            Some(0)
        );
        let disc = parse_json(&sb.run(binary, &["discover", "--json"]));
        let expected_title = format!("{hist_label} (default)");
        let key = disc["games"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["title"] == expected_title)
            .expect("discovered manual game")["key"]
            .as_str()
            .unwrap()
            .to_owned();

        let saved = sb.run(binary, &["snapshot", "save", &key, "--json"]);
        let code = saved.status.code().unwrap();
        assert!(code == 3 || code == 4, "unexpected code {code}");
        assert!(saved.stderr.is_empty());
        let snap = parse_json(&saved);
        let snap_id = snap["id"].as_str().unwrap().to_owned();
        assert_no_leaks(&stdout_str(&saved), &[game.to_str().unwrap()]);

        for (args, expected) in [
            (vec!["show", &snap_id, "--json"], 0),
            (vec!["compare", &snap_id, &snap_id, "--json"], 0),
            (vec!["mark", &snap_id, "worked-well", "--json"], 0),
            (vec!["reassess", &snap_id, "--json"], 3),
        ] {
            let mut full = vec!["snapshot"];
            full.extend(args);
            let res = sb.run(binary, &full);
            assert_eq!(res.status.code(), Some(expected));
            assert!(res.stderr.is_empty());
        }
    }

    assert!(!marker.exists());
    // Ensure nothing was written outside config/data/state or the pre-existing test directories.
    for entry in fs::read_dir(sb.root()).unwrap().flatten() {
        let name = entry.file_name();
        let name = name.to_str().unwrap();
        if name.ends_with(".profraw") {
            continue;
        }
        assert!(
            matches!(
                name,
                "home" | "config" | "data" | "state" | "games" | "traps"
            ),
            "CLI wrote unexpected top-level entry: {name}"
        );
    }
}

// ============================================================================
// 3. Port of scripts/check_inspection.py
// ============================================================================

#[test]
fn ported_check_inspection_pe_bounds_symlinks_and_live_guard() {
    let sb = Sandbox::new();
    let game = sb.games_dir().join("PRIVATE-GAME-PATH");
    fs::create_dir_all(&game).unwrap();

    let pe32_orig = fs::read(repo_root().join("tests/fixtures/pe/pe32.bin")).unwrap();
    let pe64_orig = fs::read(repo_root().join("tests/fixtures/pe/pe64.bin")).unwrap();
    write_file(&game.join("PRIVATE-32.dll"), &pe32_orig);
    write_file(&game.join("PRIVATE-64.dll"), &pe64_orig);

    assert_eq!(
        sb.run(
            BIN_ALIAS,
            &["register", "synthetic", "--path", game.to_str().unwrap()],
        )
        .status
        .code(),
        Some(0)
    );

    let before = fingerprint_tree_with_mtimes(sb.root());
    let initial = sb.run(
        BIN_ALIAS,
        &[
            "inspect",
            "synthetic",
            "--json",
            "--file",
            "PRIVATE-32.dll",
            "--file",
            "PRIVATE-64.dll",
        ],
    );
    let report = parse_json(&initial);
    assert_no_leaks(
        &stdout_str(&initial),
        &["PRIVATE", sb.root().to_str().unwrap()],
    );
    if is_host_visibility_blocked(&initial, Some(&report)) {
        assert!(report["files"].as_array().unwrap().is_empty());
        assert_eq!(fingerprint_tree_with_mtimes(sb.root()), before);
        return;
    }

    assert_eq!(initial.status.code(), Some(3));
    assert!(initial.stderr.is_empty());
    assert_eq!(report["guard"]["state"], "completed");
    let files = report["files"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    for item in files {
        assert!(item["issue"].is_null());
        assert_eq!(item["evidence"]["runtime_use"], "unknown");
        assert_eq!(item["evidence"]["imported_libraries"], json!(["d3d12"]));
    }
    assert_eq!(fingerprint_tree_with_mtimes(sb.root()), before);

    // 96 MiB PE32 with relocated .rdata section at 80 MiB: parsed in-process, SHA-256 skipped (>= 64 MiB).
    {
        let mut header = pe32_orig[..0x200].to_vec();
        let section = 0x178usize;
        let offset: u32 = 80 * 1024 * 1024;
        header[section + 20..section + 24].copy_from_slice(&offset.to_le_bytes());
        let big_size = 96 * 1024 * 1024u64;
        let big_path = game.join("big-32.dll");
        {
            let mut f = File::create(&big_path).unwrap();
            f.write_all(&header).unwrap();
            f.seek(SeekFrom::Start(u64::from(offset))).unwrap();
            f.write_all(&pe32_orig[0x200..]).unwrap();
            f.set_len(big_size).unwrap();
            f.seek(SeekFrom::Start(big_size - 1)).unwrap();
            f.write_all(b"!").unwrap();
        }
        let out = sb.run(
            BIN_ALIAS,
            &["inspect", "synthetic", "--json", "--file", "big-32.dll"],
        );
        assert_eq!(out.status.code(), Some(3), "{}", stderr_str(&out));
        let item = &parse_json(&out)["files"][0];
        assert!(item["issue"].is_null(), "{item}");
        assert_eq!(item["identity"]["size"], big_size);
        assert!(item["sha256"].is_null(), "{item}");
        assert_eq!(item["evidence"]["imported_libraries"], json!(["d3d12"]));
        assert_eq!(
            item["evidence"]["fixed_version"]["file"],
            json!([1, 2, 3, 4])
        );
    }

    // Retired re-exec worker flag must fail closed silently.
    let retired = sb.run(
        BIN_ALIAS,
        &[
            "--__inspection-worker-v1",
            &std::process::id().to_string(),
            "1",
        ],
    );
    assert_eq!(retired.status.code(), Some(1));
    assert!(retired.stdout.is_empty());
    assert!(retired.stderr.is_empty());

    // Symlink, FIFO, malformed, >1 GiB, and traversal inputs stay bounded.
    symlink("PRIVATE-32.dll", game.join("link.dll")).unwrap();
    let has_fifo = if let Some(mkfifo) = find_system_tool(&["/usr/bin/mkfifo", "/bin/mkfifo"]) {
        Command::new(mkfifo)
            .arg(game.join("pipe.dll"))
            .status()
            .is_ok_and(|s| s.success())
    } else {
        false
    };
    fs::write(game.join("bad.dll"), b"MZ truncated").unwrap();
    {
        let huge = File::create(game.join("large.dll")).unwrap();
        huge.set_len(1024 * 1024 * 1024 + 1).unwrap();
    }
    let mut inspect_args = vec!["inspect", "synthetic", "--json", "--file", "link.dll"];
    if has_fifo {
        inspect_args.extend(["--file", "pipe.dll"]);
    }
    inspect_args.extend(["--file", "bad.dll", "--file", "large.dll"]);
    let bounded = sb.run(BIN_ALIAS, &inspect_args);
    assert_eq!(bounded.status.code(), Some(3));
    let issues: Vec<String> = parse_json(&bounded)["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["issue"].as_str().unwrap().to_owned())
        .collect();
    let mut expected_issues = vec!["unreadable_or_unsafe_path"];
    if has_fifo {
        expected_issues.push("not_regular");
    }
    expected_issues.extend(["unsupported_format", "too_large"]);
    assert_eq!(issues, expected_issues);
    assert_eq!(
        sb.run(
            BIN_ALIAS,
            &["inspect", "synthetic", "--file", "../outside.dll"]
        )
        .status
        .code(),
        Some(2)
    );

    // Process guard: unrelated process allowed; native, Wine Z-drive, and relative targets blocked.
    if let Some(sleep_bin) = find_system_tool(&["/usr/bin/sleep", "/bin/sleep"]) {
        let target = game.join("native-game.exe");
        fs::copy(&sleep_bin, &target).unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).unwrap();

        {
            let _unrelated = ChildGuard::new(
                Command::new(&sleep_bin)
                    .arg("30")
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap(),
            );
            let ok = sb.run(
                BIN_ALIAS,
                &["inspect", "synthetic", "--json", "--file", "PRIVATE-32.dll"],
            );
            assert_eq!(ok.status.code(), Some(3));
        }

        for (exe, arg0, cwd) in [
            (
                target.as_path(),
                target.to_str().unwrap().to_owned(),
                sb.root(),
            ),
            (
                sleep_bin.as_path(),
                format!(
                    "Z:{}",
                    game.join("wine-game.exe")
                        .to_string_lossy()
                        .replace('/', "\\")
                ),
                sb.root(),
            ),
            (
                sleep_bin.as_path(),
                "relative-game.exe".to_owned(),
                game.as_path(),
            ),
        ] {
            use std::os::unix::process::CommandExt;
            let mut cmd = Command::new(exe);
            cmd.arg0(&arg0)
                .arg("30")
                .current_dir(cwd)
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            let _guard = ChildGuard::new(cmd.spawn().unwrap());
            let blocked = sb.run(
                BIN_ALIAS,
                &["inspect", "synthetic", "--json", "--file", "PRIVATE-32.dll"],
            );
            assert_eq!(blocked.status.code(), Some(4), "arg0={arg0}");
            let bjson = parse_json(&blocked);
            assert_eq!(bjson["guard"]["reason"], "target_running");
            assert!(bjson["files"].as_array().unwrap().is_empty());
        }
    }
}

// ============================================================================
// 4. Port of scripts/check_collection.py (updated for automatic-v3)
// ============================================================================

#[test]
fn ported_check_collection_v3_steam_lutris_log_snapshots_and_native_scope() {
    let sb = Sandbox::new();

    // Disable all 8 integrations initially, verify empty discovery.
    let policies = parse_json(&sb.run(BIN_ALIAS, &["integrations", "--json"]));
    for inst in policies.as_object().unwrap().keys() {
        assert_eq!(
            sb.run(BIN_ALIAS, &["integrations", inst, "disabled"])
                .status
                .code(),
            Some(0)
        );
    }
    assert_eq!(
        parse_json(&sb.run(BIN_ALIAS, &["discover", "--json"]))["games"],
        json!([])
    );
    assert_eq!(
        sb.run(BIN_ALIAS, &["integrations", "steam-native", "enabled"])
            .status
            .code(),
        Some(0)
    );
    assert_eq!(
        sb.run(BIN_ALIAS, &["integrations", "lutris-native", "enabled"])
            .status
            .code(),
        Some(0)
    );

    // Lutris SQLite + .hidden category + YAML configs.
    let lutris = sb.data_home().join("lutris");
    for cfg in ["wow-current", "wow-orphan", "wow-hidden", "battlenet"] {
        write_file(
            &lutris.join(format!("games/{cfg}.yml")),
            format!(
                "runner: wine\ngame:\n  exe: {}/lutris-games/{cfg}/Game.exe\n",
                sb.root().display()
            ),
        );
    }
    {
        let conn = Connection::open(lutris.join("pga.db")).unwrap();
        conn.execute_batch(
            "CREATE TABLE games(id INTEGER PRIMARY KEY, name TEXT, configpath TEXT, installed INTEGER);
             CREATE TABLE categories(id INTEGER PRIMARY KEY, name TEXT);
             CREATE TABLE games_categories(game_id INTEGER, category_id INTEGER);
             INSERT INTO categories VALUES(1, '.hidden');",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO games(name, configpath, installed) VALUES
             ('World of Warcraft', 'wow-current', 1),
             ('Battle.net', 'battlenet', 1),
             ('World of Warcraft', 'wow-hidden', 1)",
            (),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO games_categories SELECT id, 1 FROM games WHERE configpath='wow-hidden'",
            (),
        )
        .unwrap();
    }

    // Steam + GOverlay wrapper + compat tool + components + UE INI + dxvk.conf + 22 PEs.
    let steam = sb.data_home().join("Steam");
    let apps = steam.join("steamapps");
    let game = apps.join("common/Synthetic Game");
    let wrapper = sb.root().join("wrappers/Synthetic Game");
    write_file(
        &wrapper.join("bgmod.conf"),
        "[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nPROTON_VKD3D_LOWLATENCY=1\nDXVK_NVAPI_VKREFLEX=1\nDXVK_NVAPI_DRIVER_VERSION=61578\nDISABLE_DXVK_NVAPI_VKREFLEX=0\nDXVK_NVAPI_ALLOW_OTHER_DRIVERS=SYNTHETIC_SECRET\nTOKEN=SYNTHETIC_SECRET\n",
    );
    let options = format!(
        "env PROTON_VKD3D_LOWLATENCY=0 TOKEN=SYNTHETIC_SECRET gamemoderun \"{}\" %command%",
        wrapper.join("bgmod").display()
    );
    create_steam_game(
        &steam,
        900_000_001,
        "Synthetic Game",
        "Synthetic Game",
        &options,
        None,
    );
    write_file(
        &steam.join("config/config.vdf"),
        "\"InstallConfigStore\" { \"Software\" { \"Valve\" { \"Steam\" { \"CompatToolMapping\" { \"0\" { \"name\" \"synthetic\" } } } } } }",
    );
    write_file(
        &apps.join("appmanifest_228980.acf"),
        "\"AppState\" { \"appid\" \"228980\" \"name\" \"Synthetic Support Tool\" \"installdir\" \"Support Tool\" }",
    );
    write_file(
        &steam.join("appcache/appinfo.vdf"),
        encode_appinfo_v28(&[
            (
                900_000_001,
                json!({"common": {"oslist": "windows", "type": "Game"}}),
            ),
            (
                891390,
                json!({"extended": {"app_mappings": {}, "compat_tools": {}}}),
            ),
            (228980, json!({"common": {"type": "Tool"}})),
        ]),
    );
    let runner = steam.join("compatibilitytools.d/synthetic");
    write_file(
        &runner.join("compatibilitytool.vdf"),
        "\"compatibilitytools\" { \"compat_tools\" { \"synthetic\" { \"install_path\" \".\" } } }",
    );
    write_file(&runner.join("version"), "proton-10.0");
    let revision = "0123456789abcdef0123456789abcdef01234567";
    for (component, record) in [
        ("dxvk", format!(" {revision} dxvk (v3.1.1)\n")),
        (
            "vkd3d-proton",
            format!("+{revision} vkd3d-proton (v3.1-7-g0123456)\n"),
        ),
        (
            "nvapi",
            format!(" {revision} dxvk-nvapi (heads/SYNTHETIC_SECRET)\n"),
        ),
    ] {
        write_file(
            &runner.join(format!("files/lib/wine/{component}/version")),
            record,
        );
    }
    write_file(&game.join("dxvk.conf"), "dxgi.maxFrameLatency = 2\n");
    write_file(
        &game.join("Config/DefaultGameUserSettings.ini"),
        "[/Script/Engine.GameUserSettings]\nbUseVSync=True\nFrameRateLimit=60.000000\nAccount=SYNTHETIC_SECRET\n",
    );

    let pe64 = fs::read(repo_root().join("tests/fixtures/pe/pe64.bin")).unwrap();
    let prefix = apps.join("compatdata/900000001/pfx/drive_c/windows");
    let mut binaries = vec![
        game.join("a.exe"),
        game.join("client/retail.exe"),
        game.join("libxess.dll"),
        prefix.join("system32/d3d12.dll"),
        runner.join("files/lib64/wine/vkd3d-proton/d3d12.dll"),
    ];
    for (dir, nvapi_name) in [("system32", "nvapi64.dll"), ("syswow64", "nvapi.dll")] {
        for name in [
            "d3d9.dll",
            "d3d10core.dll",
            "d3d11.dll",
            "d3d12.dll",
            "dxgi.dll",
            nvapi_name,
        ] {
            binaries.push(prefix.join(dir).join(name));
        }
    }
    for (arch, nvapi_name) in [
        ("i386-windows", "nvapi.dll"),
        ("x86_64-windows", "nvapi64.dll"),
    ] {
        for (comp, names) in [
            ("nvapi", vec![nvapi_name]),
            ("dxvk", vec!["dxgi.dll", "d3d11.dll"]),
            ("vkd3d-proton", vec!["d3d12.dll"]),
        ] {
            for name in names {
                binaries.push(runner.join(format!("files/lib/wine/{comp}/{arch}/{name}")));
            }
        }
    }
    for bin_path in &binaries {
        write_file(bin_path, &pe64);
    }

    assert_eq!(
        sb.run(
            BIN_ALIAS,
            &[
                "register",
                "manual",
                "--path",
                game.to_str().unwrap(),
                "--env",
                "PROTON_USE_WINED3D=1",
            ],
        )
        .status
        .code(),
        Some(0)
    );
    let policy_file = sb.config_home().join("gamesetupadvisor/integrations.json");
    assert_eq!(
        fs::metadata(&policy_file).unwrap().permissions().mode() & 0o777,
        0o600
    );

    let before = fingerprint_tree_with_mtimes(sb.root());
    let disc_out = sb.run(BIN_ALIAS, &["discover", "--json"]);
    assert_eq!(disc_out.status.code(), Some(0));
    let discovered = parse_json(&disc_out);
    assert_no_leaks(
        &stdout_str(&disc_out),
        &[sb.root().to_str().unwrap(), "SYNTHETIC_SECRET"],
    );
    let disc_games = discovered["games"].as_array().unwrap();
    assert_eq!(disc_games.len(), 4);
    let mut lutris_titles: Vec<&str> = disc_games
        .iter()
        .filter(|g| g["instance"] == "lutris-native")
        .map(|g| g["title"].as_str().unwrap())
        .collect();
    lutris_titles.sort();
    assert_eq!(lutris_titles, vec!["Battle.net", "World of Warcraft"]);
    assert!(
        !lutris.join("pga.db-wal").exists() && !lutris.join("pga.db-shm").exists(),
        "discovery created SQLite sidecars"
    );
    assert_eq!(discovered["support_tools"].as_array().unwrap().len(), 1);

    let key = disc_games
        .iter()
        .find(|g| g["instance"] == "steam-native")
        .unwrap()["key"]
        .as_str()
        .unwrap()
        .to_owned();

    let out = sb.run(BIN_ALIAS, &["analyze", &key, "--json"]);
    let report = parse_json(&out);
    assert_no_leaks(
        &stdout_str(&out),
        &[sb.root().to_str().unwrap(), "SYNTHETIC_SECRET"],
    );
    if is_host_visibility_blocked(&out, Some(&report)) {
        assert!(
            report["inspection"]["binaries"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert_eq!(fingerprint_tree_with_mtimes(sb.root()), before);
        return;
    }

    assert_eq!(out.status.code(), Some(3), "{}", stdout_str(&out));
    assert_matches_schema("automatic-v3", &report);
    assert_eq!(report["schema_version"], "v3");
    assert_eq!(report["guard"]["state"], "completed");

    // Target FPS / maximum FPS / conflicts
    let goal = parse_json(&sb.run(
        BIN_ALIAS,
        &["analyze", &key, "--target-fps", "120", "--json"],
    ));
    assert_eq!(goal["inspection"]["goal"]["target_fps"], 120);
    assert_eq!(goal["assessment"]["advice"], report["assessment"]["advice"]);
    assert_eq!(goal["launch"]["facts"], report["launch"]["facts"]);

    let maximum = parse_json(&sb.run(BIN_ALIAS, &["analyze", &key, "--maximum-fps", "--json"]));
    assert_eq!(maximum["inspection"]["goal"]["maximum_fps"], true);
    assert!(maximum["inspection"]["goal"].get("target_fps").is_none());

    for prefix in [vec!["analyze", &key], vec!["snapshot", "save", &key]] {
        let mut args = prefix;
        args.extend(["--maximum-fps", "--target-fps", "120"]);
        assert_eq!(sb.run(BIN_ALIAS, &args).status.code(), Some(2));
    }
    assert_eq!(
        sb.run(BIN_ALIAS, &["analyze", &key, "--target-fps", "0"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        sb.run(BIN_ALIAS, &["analyze", &key, "--target-fps", "1001"])
            .status
            .code(),
        Some(2)
    );

    assert_eq!(
        report["launch"]["facts"]["environment"]["PROTON_VKD3D_LOWLATENCY"]["value"]["value"],
        true
    );
    assert_eq!(
        report["launch"]["setting_sources"]["PROTON_VKD3D_LOWLATENCY"],
        "goverlay.selected_config"
    );
    assert_eq!(
        report["launch"]["chain"],
        json!({"status": "supported", "wrappers": ["env", "gamemode", "goverlay"]})
    );
    assert_eq!(
        report["runner"]["selection"]["source"],
        "steam.global_mapping"
    );
    assert_eq!(report["runner"]["selection"]["installation_found"], true);
    assert_eq!(
        report["inspection"]["binaries"].as_array().unwrap().len(),
        22
    );

    let nvapi = &report["configuration"]["nvapi"];
    assert_eq!(nvapi["copies"].as_array().unwrap().len(), 4);
    assert_eq!(
        nvapi["declarations"]["DXVK_NVAPI_DRIVER_VERSION"]["value"],
        json!({"kind": "integer", "value": 61578})
    );
    assert_eq!(
        nvapi["declarations"]["DXVK_NVAPI_VKREFLEX"]["source"],
        "goverlay.selected_config"
    );
    assert_eq!(
        nvapi["declarations"]["DISABLE_DXVK_NVAPI_VKREFLEX"]["value"],
        json!({"kind": "nonempty"})
    );
    assert_eq!(
        nvapi["declarations"]["DXVK_NVAPI_ALLOW_OTHER_DRIVERS"]["value"],
        json!({"kind": "unknown"})
    );
    assert_eq!(
        report["configuration"]["game_declarations"]["unreal.default.FrameRateLimit"]["value"],
        60
    );
    assert!(
        report["evidence"]["coverage"]
            .as_array()
            .unwrap()
            .iter()
            .any(|g| g["source"] == "delayed_imports_and_dynamic_loading")
    );
    assert_eq!(fingerprint_tree_with_mtimes(sb.root()), before);

    // 75 MiB streamed session log import + mismatch rejection.
    let log_path = sb.root().join("proton-session.txt");
    let sample = fs::read_to_string(repo_root().join("tests/fixtures/proton-session.txt"))
        .unwrap()
        .replace("SteamGameId: 730", "SteamGameId: 900000001");
    let (header_part, body_part) = sample.split_once("info:  DXVK:").unwrap();
    let header = format!(
        "{header_part}Inherited environment\nWINEPREFIX: /PRIVATE/SECRET_DO_NOT_EXPORT\nDXVK_TEST: info:nvapi64:<-NvAPI_D3D_SetSleepMode (Disabled): OK\n======================\n"
    );
    let filler = format!("PRIVATE_LOG_PADDING_DO_NOT_EXPORT {}\n", "x".repeat(990)).repeat(256);
    let mut hasher = Sha256::new();
    let expected_log_bytes;
    {
        let mut lf = File::create(&log_path).unwrap();
        lf.write_all(header.as_bytes()).unwrap();
        hasher.update(header.as_bytes());
        while lf.stream_position().unwrap() < 75 * 1024 * 1024 {
            lf.write_all(filler.as_bytes()).unwrap();
            hasher.update(filler.as_bytes());
        }
        let tail = format!("info:  DXVK:{body_part}");
        lf.write_all(tail.as_bytes()).unwrap();
        hasher.update(tail.as_bytes());
        expected_log_bytes = lf.stream_position().unwrap();
    }
    let expected_sha = format!("{:x}", hasher.finalize());

    let imported_out = sb.run(
        BIN_ALIAS,
        &[
            "analyze",
            &key,
            "--session-log",
            log_path.to_str().unwrap(),
            "--json",
        ],
    );
    assert_eq!(imported_out.status.code(), Some(3));
    let imported = parse_json(&imported_out);
    assert_no_leaks(
        &stdout_str(&imported_out),
        &[
            "/PRIVATE",
            "SECRET_DO_NOT_EXPORT",
            "PRIVATE_LOG_PADDING_DO_NOT_EXPORT",
        ],
    );
    assert_eq!(
        imported["inspection"]["session_log"]["bytes"],
        expected_log_bytes
    );
    assert_eq!(
        imported["inspection"]["session_log"]["sha256"],
        expected_sha
    );
    assert_eq!(
        imported["inspection"]["session_log"]["reflex"]["enabled_call_seen"],
        true
    );
    assert_eq!(
        imported["inspection"]["session_log"]["waitable"]["maximum_tenths_percent"],
        999
    );

    // Game mismatch rejected cleanly.
    write_file(
        &log_path,
        sample.replace("SteamGameId: 900000001", "SteamGameId: 900000002"),
    );
    let rejected = parse_json(&sb.run(
        BIN_ALIAS,
        &[
            "analyze",
            &key,
            "--session-log",
            log_path.to_str().unwrap(),
            "--json",
        ],
    ));
    assert!(rejected["inspection"].get("session_log").is_none());
    assert!(
        rejected["evidence"]["coverage"]
            .as_array()
            .unwrap()
            .iter()
            .any(|g| g["source"] == "session_log.import" && g["issue"] == "game_mismatch")
    );

    // Snapshot save -> mark -> compare -> list -> show -> reassess
    let first = parse_json(&sb.run(BIN_ALIAS, &["snapshot", "save", &key, "--json"]));
    let first_id = first["id"].as_str().unwrap().to_owned();
    let snap_path = sb
        .data_home()
        .join(format!("gamesetupadvisor/snapshots/{first_id}.json"));
    assert_eq!(
        fs::metadata(&snap_path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let marked = parse_json(&sb.run(
        BIN_ALIAS,
        &["snapshot", "mark", &first_id, "worked-well", "--json"],
    ));
    assert_eq!(marked["value"], "worked_well");

    // Live running game blocks analyze & snapshot save, while discover & offline snapshots succeed.
    if let Some(sleep_bin) = find_system_tool(&["/usr/bin/sleep", "/bin/sleep"]) {
        let target = game.join("running-game.exe");
        fs::copy(&sleep_bin, &target).unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).unwrap();
        let _running = ChildGuard::new(
            Command::new(&target)
                .arg("30")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        );
        let disc_running = parse_json(&sb.run(BIN_ALIAS, &["discover", "--json"]));
        assert!(
            disc_running["games"]
                .as_array()
                .unwrap()
                .iter()
                .any(|g| g["key"] == key)
        );
        let blocked = sb.run(BIN_ALIAS, &["analyze", &key, "--json"]);
        assert_eq!(blocked.status.code(), Some(4));
        let bjson = parse_json(&blocked);
        assert_eq!(bjson["guard"]["reason"], "target_running");
        assert!(
            bjson["inspection"]["binaries"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert!(
            bjson["evidence"]["observations"]
                .as_array()
                .unwrap()
                .is_empty()
        );

        let saved_blocked = sb.run(BIN_ALIAS, &["snapshot", "save", &key, "--json"]);
        assert_eq!(saved_blocked.status.code(), Some(4));
        assert_eq!(
            parse_json(&sb.run(BIN_ALIAS, &["snapshot", "show", &first_id, "--json"]))["id"],
            first_id
        );
    }

    // Native Linux runtime scope: excludes Windows binaries & runner metadata.
    write_file(
        &apps.join("appmanifest_1628350.acf"),
        "\"AppState\" { \"appid\" \"1628350\" \"installdir\" \"Synthetic Runtime\" }",
    );
    write_file(
        &apps.join("common/Synthetic Runtime/toolmanifest.vdf"),
        "\"manifest\" { \"compatmanager_layer_name\" \"container-runtime\" }",
    );
    write_file(
        &steam.join("appcache/appinfo.vdf"),
        encode_appinfo_v28(&[
            (
                900_000_001,
                json!({"common": {"oslist": "windows,linux", "type": "Game"}}),
            ),
            (
                891390,
                json!({
                    "extended": {
                        "app_mappings": {"900000001": {"tool": "SteamLinuxRuntime_sniper"}},
                        "compat_tools": {"steamlinuxruntime_sniper": {"appid": 1628350}}
                    }
                }),
            ),
            (228980, json!({"common": {"type": "Tool"}})),
        ]),
    );
    create_steam_game(
        &steam,
        900_000_001,
        "Synthetic Game",
        "Synthetic Game",
        "-novid +fps_max 0 PROTON_USE_WINED3D=1",
        None,
    );
    let native_out = sb.run(BIN_ALIAS, &["analyze", &key, "--json"]);
    assert_eq!(native_out.status.code(), Some(3));
    let native = parse_json(&native_out);
    assert_eq!(native["runner"]["execution"]["platform"], "native_linux");
    assert_eq!(
        native["runner"]["execution"]["compatibility"],
        "steam_linux_runtime"
    );
    assert!(
        native["inspection"]["binaries"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        native["launch"]["facts"]["environment"]
            .as_object()
            .unwrap()
            .is_empty()
    );

    // Corrupt/duplicate and symlink policy files rejected without modifying target.
    let orig_policy = fs::read(&policy_file).unwrap();
    fs::write(
        &policy_file,
        br#"{"steam-native":"disabled","steam-native":"enabled"}"#,
    )
    .unwrap();
    assert_eq!(
        sb.run(BIN_ALIAS, &["discover", "--json"]).status.code(),
        Some(2)
    );
    fs::write(&policy_file, &orig_policy).unwrap();
    let outside = sb.root().join("outside-policy");
    fs::write(&outside, &orig_policy).unwrap();
    fs::remove_file(&policy_file).unwrap();
    symlink(&outside, &policy_file).unwrap();
    assert_eq!(
        sb.run(BIN_ALIAS, &["integrations", "steam-native", "disabled"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(fs::read(&outside).unwrap(), orig_policy);
}

// ============================================================================
// 5. Sprint 3 S3-M4 New CLI Parity Features
// ============================================================================

#[test]
fn cli_analyze_all_assesses_all_discovered_games_in_json_and_no_color_table() {
    let sb = Sandbox::new();

    // Empty discovery returns 0 cleanly
    let empty_txt = sb.run(BIN_ALIAS, &["analyze", "--all"]);
    assert_eq!(empty_txt.status.code(), Some(0));
    assert!(stdout_str(&empty_txt).contains("No discovered games"));
    let empty_json = parse_json(&sb.run(BIN_ALIAS, &["analyze", "--all", "--json"]));
    assert_eq!(empty_json["total"], 0);
    assert_eq!(empty_json["results"], json!([]));

    // Populate two games (Steam + Lutris)
    let steam = sb.data_home().join("Steam");
    create_steam_game(
        &steam,
        900_000_010,
        "Batch Alpha",
        "BatchAlpha",
        "PROTON_USE_NTSYNC=1 %command%",
        None,
    );
    let lutris_cfg = sb.config_home().join("lutris");
    let lutris_data = sb.data_home().join("lutris");
    let lutris_exe = sb.games_dir().join("lutris-batch/game.exe");
    create_lutris_game(
        &lutris_cfg,
        &lutris_data,
        "lutris-batch",
        "Batch Beta",
        &lutris_exe,
        "wine",
        false,
    );

    let all_json_out = sb.run(
        BIN_ALIAS,
        &["analyze", "--all", "--target-fps", "120", "--json"],
    );
    let code = all_json_out.status.code().unwrap();
    assert!(matches!(code, 0 | 3 | 4), "unexpected code {code}");
    let all_json = parse_json(&all_json_out);
    assert_eq!(all_json["total"], 2);
    let results = all_json["results"].as_array().unwrap();
    assert_eq!(results.len(), 2);
    for entry in results {
        assert_matches_schema("automatic-v3", &entry["report"]);
        assert_eq!(entry["report"]["inspection"]["goal"]["target_fps"], 120);
    }

    let all_txt_out = sb.run_with_env(BIN_MAIN, &["analyze", "--all"], &[("NO_COLOR", "1")]);
    let txt = stdout_str(&all_txt_out);
    assert!(
        !txt.contains('\x1b'),
        "NO_COLOR output contained ANSI escape"
    );
    assert!(txt.contains("GAME KEY"));
    assert!(txt.contains("Batch Alpha"));
    assert!(txt.contains("Batch Beta"));
    assert!(txt.contains("Analyzed 2 game(s):"));
}

#[test]
fn cli_snapshot_remove_deletes_snapshot_and_mark_and_formats_iso8601() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-1234567890ab", 900_000_001);
    b.finished_unix_ms = 1_700_000_000_000; // 2023-11-14T22:13:20Z
    let snap_id = b.write_to_sandbox(&sb);

    // Mark it so we verify mark cleanup too
    assert_eq!(
        sb.run(BIN_ALIAS, &["snapshot", "mark", &snap_id, "worked-well"])
            .status
            .code(),
        Some(0)
    );

    // snapshot list text emits ISO-8601 UTC and zero ANSI escapes
    let list_txt = sb.run_with_env(BIN_ALIAS, &["snapshot", "list"], &[("NO_COLOR", "1")]);
    assert_eq!(list_txt.status.code(), Some(0));
    let txt = stdout_str(&list_txt);
    assert!(
        txt.contains("2023-11-14T22:13:20Z"),
        "expected ISO-8601 timestamp in:\n{txt}"
    );
    assert!(!txt.contains("Unix ms"));
    assert!(!txt.contains('\x1b'));

    // Remove snapshot
    let rem_out = sb.run(BIN_ALIAS, &["snapshot", "remove", &snap_id, "--json"]);
    assert_eq!(rem_out.status.code(), Some(0), "{}", stderr_str(&rem_out));
    let rem_json = parse_json(&rem_out);
    assert_eq!(rem_json["removed"], true);
    assert_eq!(rem_json["id"], snap_id);

    assert!(
        !sb.data_home()
            .join(format!("gamesetupadvisor/snapshots/{snap_id}.json"))
            .exists()
    );
    assert!(
        !sb.state_home()
            .join(format!("gamesetupadvisor/snapshot-marks/{snap_id}.json"))
            .exists()
    );
    assert_eq!(
        sb.run(BIN_ALIAS, &["snapshot", "remove", &snap_id])
            .status
            .code(),
        Some(2)
    );
}

#[test]
fn cli_profile_list_gamescope_splash_enabled_and_launcher_dry_run() {
    let sb = Sandbox::new();

    // Empty profile list
    let empty_list = sb.run(BIN_ALIAS, &["profile", "list"]);
    assert_eq!(empty_list.status.code(), Some(0));
    assert!(stdout_str(&empty_list).contains("No launch profiles configured."));

    // Set global with Gamescope, splash, and env
    let set_global = sb.run(
        BIN_ALIAS,
        &[
            "profile",
            "set",
            "--global",
            "--launch-splash",
            "true",
            "--gamescope-enable",
            "true",
            "--gamescope-width",
            "2560",
            "--gamescope-height",
            "1440",
            "--gamescope-window-mode",
            "borderless",
            "--gamescope-filter",
            "fsr",
            "--gamescope-sharpness",
            "4",
            "--json",
        ],
    );
    assert_eq!(
        set_global.status.code(),
        Some(0),
        "{}",
        stderr_str(&set_global)
    );

    // Incremental update on per-game profile + --enabled false
    assert_eq!(
        sb.run(
            BIN_ALIAS,
            &[
                "profile",
                "set",
                "my-demo",
                "--gamescope-enable",
                "true",
                "--gamescope-width",
                "1920",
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
                "profile",
                "set",
                "my-demo",
                "--gamescope-hdr",
                "true",
                "--enabled",
                "false",
            ],
        )
        .status
        .code(),
        Some(0)
    );

    let show_game = parse_json(&sb.run(BIN_ALIAS, &["profile", "show", "my-demo", "--json"]));
    assert_eq!(show_game["profile"]["enabled"], false);
    assert_eq!(show_game["profile"]["gamescope"]["enabled"], true);
    assert_eq!(show_game["profile"]["gamescope"]["output_width"], 1920);
    assert_eq!(show_game["profile"]["gamescope"]["hdr_enabled"], true);

    // profile list JSON & table
    let list_json = parse_json(&sb.run(BIN_ALIAS, &["profile", "list", "--json"]));
    assert_eq!(list_json["global"]["show_launch_splash"], true);
    assert_eq!(list_json["global"]["gamescope_enabled"], true);
    assert_eq!(list_json["games"][0]["game_id"], "my-demo");
    assert_eq!(list_json["games"][0]["enabled"], false);

    let list_txt = sb.run_with_env(BIN_ALIAS, &["profile", "list"], &[("NO_COLOR", "1")]);
    assert_eq!(list_txt.status.code(), Some(0));
    let txt = stdout_str(&list_txt);
    assert!(!txt.contains('\x1b'));
    assert!(txt.contains("global"));
    assert!(txt.contains("my-demo"));
    assert!(txt.contains("paused"));

    // Clear gamescope & reset enabled
    assert_eq!(
        sb.run(
            BIN_ALIAS,
            &["profile", "clear", "my-demo", "--gamescope", "--enabled"],
        )
        .status
        .code(),
        Some(0)
    );
    // File should be deleted because profile is now empty & enabled
    assert!(
        !sb.config_home()
            .join("gamesetupadvisor/launch/games/my-demo.json")
            .exists()
    );

    // Launcher --dry-run on Lutris: must not modify config or create .bak
    let lutris_cfg = sb.config_home().join("lutris");
    let lutris_data = sb.data_home().join("lutris");
    let lutris_exe = sb.games_dir().join("lutris-dry/game.exe");
    create_lutris_game(
        &lutris_cfg,
        &lutris_data,
        "lutris-dry",
        "Lutris Dry",
        &lutris_exe,
        "wine",
        false,
    );
    let disc = parse_json(&sb.run(BIN_ALIAS, &["discover", "--json"]));
    let lutris_key = disc["games"][0]["key"].as_str().unwrap().to_owned();
    let yaml_path = lutris_cfg.join("games/lutris-dry.yml");
    let orig_yaml = fs::read(&yaml_path).unwrap();

    let dry_enable = sb.run(
        BIN_ALIAS,
        &[
            "profile",
            "enable-launcher",
            &lutris_key,
            "--dry-run",
            "--json",
        ],
    );
    assert_eq!(
        dry_enable.status.code(),
        Some(0),
        "{}",
        stderr_str(&dry_enable)
    );
    assert_eq!(parse_json(&dry_enable)["dry_run"], true);
    assert_eq!(fs::read(&yaml_path).unwrap(), orig_yaml);
    assert!(!lutris_cfg.join("games/lutris-dry.yml.bak").exists());

    let dry_disable = sb.run(
        BIN_ALIAS,
        &["profile", "disable-launcher", &lutris_key, "--dry-run"],
    );
    assert_eq!(dry_disable.status.code(), Some(0));
    assert!(stdout_str(&dry_disable).contains("dry-run"));
    assert_eq!(fs::read(&yaml_path).unwrap(), orig_yaml);

    // restore-launcher --dry-run fails when no .bak exists, succeeds without touching target when .bak exists
    assert_eq!(
        sb.run(
            BIN_ALIAS,
            &["profile", "restore-launcher", &lutris_key, "--dry-run"],
        )
        .status
        .code(),
        Some(2)
    );
    fs::write(lutris_cfg.join("games/lutris-dry.yml.bak"), &orig_yaml).unwrap();
    let dry_restore = sb.run(
        BIN_ALIAS,
        &[
            "profile",
            "restore-launcher",
            &lutris_key,
            "--dry-run",
            "--json",
        ],
    );
    assert_eq!(dry_restore.status.code(), Some(0));
    assert_eq!(parse_json(&dry_restore)["dry_run"], true);
    assert_eq!(fs::read(&yaml_path).unwrap(), orig_yaml);
}

#[test]
fn cli_debug_bundle_completions_manpage_and_help_drift_fixes() {
    let sb = Sandbox::new();

    // 1. debug-bundle default XDG state path & explicit --output with path redaction
    let def_out = sb.run(
        BIN_ALIAS,
        &[
            "debug-bundle",
            "--note",
            &format!(
                "home={} path=/private/secret-dir/game.exe",
                sb.home().display()
            ),
            "--json",
        ],
    );
    assert_eq!(def_out.status.code(), Some(0), "{}", stderr_str(&def_out));
    let meta = parse_json(&def_out);
    let default_path = PathBuf::from(meta["output_path"].as_str().unwrap());
    assert!(default_path.starts_with(sb.state_home().join("gamesetupadvisor/diagnostics")));
    assert_eq!(
        fs::metadata(&default_path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let bundle_raw = fs::read_to_string(&default_path).unwrap();
    assert_no_leaks(
        &bundle_raw,
        &[
            sb.home().to_str().unwrap(),
            "/private/secret-dir",
            "secret-dir",
        ],
    );
    let bundle_json: Value = serde_json::from_str(&bundle_raw).unwrap();
    assert_eq!(bundle_json["schema_version"], 1);
    assert_eq!(bundle_json["tool"], "gamesetupadvisor");

    let custom_path = sb.root().join("custom-bundle.json");
    let custom_out = sb.run(
        BIN_ALIAS,
        &["debug-bundle", "--output", custom_path.to_str().unwrap()],
    );
    assert_eq!(
        custom_out.status.code(),
        Some(0),
        "{}",
        stderr_str(&custom_out)
    );
    assert!(custom_path.is_file());
    assert!(stdout_str(&custom_out).contains("Zero telemetry"));

    // Reject non-.json filename and traversal
    assert_eq!(
        sb.run(BIN_ALIAS, &["debug-bundle", "--output", "bad.txt"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        sb.run(BIN_ALIAS, &["debug-bundle", "--output", "../escape.json"])
            .status
            .code(),
        Some(2)
    );

    // 2. completions (bash, zsh, fish) deterministic + valid bash syntax
    for shell in ["bash", "zsh", "fish"] {
        let a = sb.run(BIN_ALIAS, &["completions", shell]);
        let b = sb.run(BIN_MAIN, &["completions", shell]);
        assert_eq!(a.status.code(), Some(0));
        assert_eq!(a.stdout, b.stdout, "completions mismatch for {shell}");
        let text = stdout_str(&a);
        assert!(text.contains("debug-bundle"));
        assert!(text.contains("analyze"));
        assert!(text.contains("gamesetupadvisor"));
        assert!(text.contains("gsadvisor"));
        if shell == "bash"
            && let Some(bash_bin) = find_system_tool(&["/usr/bin/bash", "/bin/bash"])
        {
            let tmp_sh = sb.root().join("comp.bash");
            fs::write(&tmp_sh, &text).unwrap();
            let syntax = Command::new(bash_bin)
                .arg("-n")
                .arg(&tmp_sh)
                .status()
                .unwrap();
            assert!(syntax.success(), "bash -n rejected generated completions");
        }
    }
    assert_eq!(
        sb.run(BIN_ALIAS, &["completions", "powershell"])
            .status
            .code(),
        Some(2)
    );

    // 3. manpage deterministic roff output
    let m1 = sb.run(BIN_ALIAS, &["manpage"]);
    let m2 = sb.run(BIN_MAIN, &["manpage"]);
    assert_eq!(m1.status.code(), Some(0));
    assert_eq!(m1.stdout, m2.stdout);
    let man = stdout_str(&m1);
    assert!(man.contains(".TH GSADVISOR 1"));
    assert!(man.contains(".SH SUBCOMMANDS"));
    assert!(man.contains("NO_COLOR"));
    assert!(man.contains("debug\\-bundle"));

    // 4. Help/validation drift fixes
    let top_help = stdout_str(&sb.run(BIN_ALIAS, &["--help"]));
    assert!(
        !top_help.contains("A profile is a saved set of manual inputs, not a launcher preset.")
    );
    let reg_help = stdout_str(&sb.run(BIN_ALIAS, &["register", "--help"]));
    assert!(reg_help.contains("proton_experimental"));
    assert!(reg_help.contains("ge_proton"));

    // Documented runner-family values accepted cleanly
    for fam in ["proton_experimental", "ge_proton"] {
        assert_eq!(
            sb.run(
                BIN_ALIAS,
                &[
                    "register",
                    &format!("fam-{fam}"),
                    "--path",
                    "/synthetic/game",
                    "--runner-family",
                    fam,
                ],
            )
            .status
            .code(),
            Some(0)
        );
    }

    // integrations accepts case-insensitive Auto/auto
    assert_eq!(
        sb.run(BIN_ALIAS, &["integrations", "steam-native", "Auto"])
            .status
            .code(),
        Some(0)
    );
}

#[test]
fn cli_system_fix_list_preview_and_never_elevates_on_dry_run_or_discovery() {
    let sb = Sandbox::new();
    let traps = sb.root().join("traps");
    fs::create_dir_all(&traps).unwrap();
    let marker = sb.root().join("elevation-attempted");
    for tool in ["sudo", "pkexec", "su"] {
        let trap = traps.join(tool);
        fs::write(
            &trap,
            "#!/bin/sh\nprintf 'attempted\\n' >> \"$ELEVATION_MARKER\"\nexit 99\n",
        )
        .unwrap();
        fs::set_permissions(&trap, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let traps_str = traps.to_str().unwrap();
    let marker_str = marker.to_str().unwrap();

    // --list --json
    let list_json_out = sb.run_with_env(
        BIN_ALIAS,
        &["system-fix", "--list", "--json"],
        &[("PATH", traps_str), ("ELEVATION_MARKER", marker_str)],
    );
    assert_eq!(
        list_json_out.status.code(),
        Some(0),
        "{}",
        stderr_str(&list_json_out)
    );
    let list_json = parse_json(&list_json_out);
    let fixes = list_json["fixes"].as_array().unwrap();
    assert_eq!(fixes.len(), 3);
    assert!(fixes.iter().any(|f| f["id"] == "vm-max-map-count"));
    assert!(fixes.iter().any(|f| f["id"] == "split-lock-mitigate"));
    assert!(fixes.iter().any(|f| f["id"] == "rlimit-nofile"));

    // --list NO_COLOR table
    let list_txt_out = sb.run_with_env(
        BIN_ALIAS,
        &["system-fix", "--list"],
        &[("NO_COLOR", "1"), ("PATH", traps_str)],
    );
    assert_eq!(list_txt_out.status.code(), Some(0));
    let list_txt = stdout_str(&list_txt_out);
    assert!(!list_txt.contains('\x1b'));
    assert!(list_txt.contains("vm-max-map-count"));
    assert!(list_txt.contains("split-lock-mitigate"));
    assert!(list_txt.contains("rlimit-nofile"));

    // Preview without --apply and with --dry-run --json
    for fix in ["vm-max-map-count", "split-lock-mitigate", "rlimit-nofile"] {
        let dry_out = sb.run_with_env(
            BIN_ALIAS,
            &["system-fix", fix, "--dry-run", "--json"],
            &[("PATH", traps_str), ("ELEVATION_MARKER", marker_str)],
        );
        assert_eq!(dry_out.status.code(), Some(0), "{}", stderr_str(&dry_out));
        let plan = parse_json(&dry_out);
        assert_eq!(plan["id"], fix);
        assert_eq!(plan["dry_run"], true);
        assert!(plan["copy_command"].as_str().is_some_and(|s| !s.is_empty()));
        assert!(plan["undo_command"].as_str().is_some_and(|s| !s.is_empty()));
        assert!(plan.get("files").is_some());
        assert!(plan.get("admin_apply").is_some());

        let implicit_dry = sb.run_with_env(
            BIN_ALIAS,
            &["system-fix", fix],
            &[("PATH", traps_str), ("ELEVATION_MARKER", marker_str)],
        );
        assert_eq!(implicit_dry.status.code(), Some(0));
        assert!(stdout_str(&implicit_dry).contains("dry-run"));
    }

    // Invalid fix rejected with exit 2
    assert_eq!(
        sb.run(BIN_ALIAS, &["system-fix", "unknown-fix"])
            .status
            .code(),
        Some(2)
    );
    assert!(!marker.exists(), "system-fix preview attempted elevation");
}

#[test]
fn cli_rules_ignore_restore_list_and_analyze_suppression_parity() {
    let sb = Sandbox::new();
    let steam = sb.data_home().join("Steam");
    create_steam_game(
        &steam,
        900_000_021,
        "Rules Parity Demo",
        "RulesParityDemo",
        "MESA_SHADER_CACHE_DISABLE=1 PROTON_USE_NTSYNC=1 %command%",
        None,
    );

    let disc = parse_json(&sb.run(BIN_ALIAS, &["discover", "--json"]));
    let key = disc["games"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["instance"] == "steam-native")
        .unwrap()["key"]
        .as_str()
        .unwrap()
        .to_owned();

    // Baseline analyze has findings (e.g. graphics.mesa_shader_cache)
    let base_out = sb.run(BIN_ALIAS, &["analyze", &key, "--json"]);
    if is_host_visibility_blocked(&base_out, None) {
        return;
    }
    let base_json = parse_json(&base_out);
    let base_findings = base_json["assessment"]["advice"]["findings"]
        .as_array()
        .unwrap();
    assert!(!base_findings.is_empty(), "expected baseline findings");
    let target_finding = base_findings
        .iter()
        .find(|f| f["rule_id"] == "graphics.mesa_shader_cache")
        .unwrap_or(&base_findings[0]);
    let target_rule_id = target_finding["rule_id"].as_str().unwrap().to_owned();

    // Empty rules list
    let empty_rules = parse_json(&sb.run(BIN_ALIAS, &["rules", "list", "--json"]));
    assert_eq!(empty_rules["global"], json!([]));
    assert_eq!(empty_rules["per_game"], json!({}));

    // Ignore per-game by env key when available, or rule_id
    let ignore_key = if target_rule_id == "graphics.mesa_shader_cache" {
        "env:MESA_SHADER_CACHE_DISABLE".to_owned()
    } else {
        target_rule_id.clone()
    };
    let ign = sb.run(
        BIN_ALIAS,
        &["rules", "ignore", &ignore_key, "--game", &key, "--json"],
    );
    assert_eq!(ign.status.code(), Some(0), "{}", stderr_str(&ign));
    assert_eq!(parse_json(&ign)["changed"], true);

    let rules_path = sb.config_home().join("gamesetupadvisor/ignored_rules.json");
    assert_eq!(
        fs::metadata(&rules_path).unwrap().permissions().mode() & 0o777,
        0o600
    );

    let listed = parse_json(&sb.run(BIN_ALIAS, &["rules", "list", "--game", &key, "--json"]));
    assert_eq!(listed["per_game"][&key], json!([ignore_key]));

    // Default analyze suppresses the ignored finding in JSON and text
    let filtered_out = sb.run(BIN_ALIAS, &["analyze", &key, "--json"]);
    let filtered_json = parse_json(&filtered_out);
    let filtered_findings = filtered_json["assessment"]["advice"]["findings"]
        .as_array()
        .unwrap();
    assert!(
        !filtered_findings
            .iter()
            .any(|f| f["rule_id"] == target_rule_id),
        "ignored finding `{target_rule_id}` should be suppressed"
    );
    assert_eq!(filtered_findings.len() + 1, base_findings.len());

    let filtered_txt = stdout_str(&sb.run(BIN_ALIAS, &["analyze", &key]));
    assert!(filtered_txt.contains("--include-ignored"));

    // --include-ignored restores suppressed entry in output
    let included_json =
        parse_json(&sb.run(BIN_ALIAS, &["analyze", &key, "--include-ignored", "--json"]));
    assert_eq!(
        included_json["assessment"]["advice"]["findings"]
            .as_array()
            .unwrap()
            .len(),
        base_findings.len()
    );

    // Restore rule -> back to baseline
    let rest = sb.run(
        BIN_ALIAS,
        &["rules", "restore", &ignore_key, "--game", &key, "--json"],
    );
    assert_eq!(rest.status.code(), Some(0));
    assert_eq!(parse_json(&rest)["removed_game"], true);

    let after_restore = parse_json(&sb.run(BIN_ALIAS, &["analyze", &key, "--json"]));
    assert_eq!(
        after_restore["assessment"]["advice"]["findings"]
            .as_array()
            .unwrap()
            .len(),
        base_findings.len()
    );

    // Global ignore + global restore
    assert_eq!(
        sb.run(BIN_ALIAS, &["rules", "ignore", &target_rule_id, "--global"],)
            .status
            .code(),
        Some(0)
    );
    let global_filtered = parse_json(&sb.run(BIN_ALIAS, &["analyze", "--all", "--json"]));
    let all_findings = global_filtered["results"][0]["report"]["assessment"]["advice"]["findings"]
        .as_array()
        .unwrap();
    assert!(!all_findings.iter().any(|f| f["rule_id"] == target_rule_id));

    assert_eq!(
        sb.run(BIN_ALIAS, &["rules", "restore", &target_rule_id])
            .status
            .code(),
        Some(0)
    );

    // Validation errors -> exit 2
    assert_eq!(
        sb.run(BIN_ALIAS, &["rules", "ignore", "env:FOO"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        sb.run(BIN_ALIAS, &["rules", "ignore", "", "--global"])
            .status
            .code(),
        Some(2)
    );
}

#[test]
fn cli_profile_enable_steam_all_and_track4_profile_inputs() {
    let sb = Sandbox::new();
    let steam = sb.data_home().join("Steam");
    create_steam_game(&steam, 900_000_031, "Bulk One", "BulkOne", "-novid", None);
    create_steam_game(
        &steam,
        900_000_032,
        "Bulk Two",
        "BulkTwo",
        "gsa-run %command%",
        None,
    );
    let vdf_path = steam.join("userdata/123456/config/localconfig.vdf");
    write_file(
        &vdf_path,
        "\"UserLocalConfigStore\"\n{\n  \"Software\"\n  {\n    \"Valve\"\n    {\n      \"Steam\"\n      {\n        \"apps\"\n        {\n          \"900000031\" { \"LaunchOptions\" \"-novid\" }\n          \"900000032\" { \"LaunchOptions\" \"gsa-run %command%\" }\n        }\n      }\n    }\n  }\n}\n",
    );
    let orig_vdf = fs::read(&vdf_path).unwrap();

    // --dry-run previews without modifying localconfig.vdf
    let dry = sb.run(
        BIN_ALIAS,
        &["profile", "enable-steam-all", "--dry-run", "--json"],
    );
    assert_eq!(dry.status.code(), Some(0), "{}", stderr_str(&dry));
    let dry_json = parse_json(&dry);
    assert_eq!(dry_json["dry_run"], true);
    assert_eq!(dry_json["total_candidates"], 2);
    assert_eq!(dry_json["pending_count"], 1);
    assert_eq!(dry_json["already_enabled_count"], 1);
    assert_eq!(fs::read(&vdf_path).unwrap(), orig_vdf);

    // Running-Steam guard returns exit 4 without modifying VDF
    if let Some(sleep_bin) = find_system_tool(&["/usr/bin/sleep", "/bin/sleep"]) {
        use std::os::unix::process::CommandExt;
        let mut cmd = Command::new(&sleep_bin);
        cmd.arg0("steam")
            .arg("30")
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let _steam_guard = ChildGuard::new(cmd.spawn().unwrap());
        let blocked = sb.run(BIN_ALIAS, &["profile", "enable-steam-all", "--json"]);
        assert_eq!(blocked.status.code(), Some(4), "{}", stderr_str(&blocked));
        assert_eq!(fs::read(&vdf_path).unwrap(), orig_vdf);
    }

    // Live bulk enable updates only the pending app and creates .gsa-orig.bak
    let applied = sb.run(BIN_ALIAS, &["profile", "enable-steam-all", "--json"]);
    assert_eq!(applied.status.code(), Some(0), "{}", stderr_str(&applied));
    let applied_json = parse_json(&applied);
    assert_eq!(applied_json["total_candidates"], 2);
    assert_eq!(applied_json["updated_apps"], 1);
    assert_eq!(applied_json["skipped_already_enabled"], 1);
    let updated_vdf = fs::read_to_string(&vdf_path).unwrap();
    assert!(updated_vdf.contains("gsa-run"));
    assert!(
        steam
            .join("userdata/123456/config/localconfig.vdf.gsa-orig.bak")
            .is_file()
    );

    // Track 4 profile set inputs: BoolOrVersionPin, --prefer-output/-O, and --sharpness
    let set_t4 = sb.run(
        BIN_ALIAS,
        &[
            "profile",
            "set",
            "track4-demo",
            "--env",
            "PROTON_DLSS_UPGRADE=310.2.1",
            "--env",
            "PROTON_FSR4_UPGRADE=4.0.2",
            "--env",
            "PROTON_XESS_UPGRADE=latest",
            "--gamescope-enable",
            "true",
            "--gamescope-filter",
            "fsr",
            "--sharpness",
            "6",
            "--prefer-output",
            "DP-1,HDMI-A-1",
            "--json",
        ],
    );
    assert_eq!(set_t4.status.code(), Some(0), "{}", stderr_str(&set_t4));

    let set_short = sb.run(
        BIN_ALIAS,
        &["profile", "set", "track4-demo", "-O", "DP-2", "--json"],
    );
    assert_eq!(
        set_short.status.code(),
        Some(0),
        "{}",
        stderr_str(&set_short)
    );

    let shown = parse_json(&sb.run(BIN_ALIAS, &["profile", "show", "track4-demo", "--json"]));
    assert_eq!(shown["profile"]["env"]["PROTON_DLSS_UPGRADE"], "310.2.1");
    assert_eq!(shown["profile"]["env"]["PROTON_FSR4_UPGRADE"], "4.0.2");
    assert_eq!(shown["profile"]["env"]["PROTON_XESS_UPGRADE"], "latest");
    assert_eq!(shown["profile"]["gamescope"]["sharpness"], 6);
    assert_eq!(shown["profile"]["gamescope"]["prefer_output"], "DP-2");
}

#[test]
fn cli_profile_clean_fps_conflict_dry_run_and_apply_with_backups() {
    let sb = Sandbox::new();
    let steam = sb.data_home().join("Steam");
    let mango_conf = sb.config_home().join("MangoHud/MangoHud.conf");
    let mango_orig = "# User comment\ngpu_stats\nfps_limit=60\nvsync=3\n";
    write_file(&mango_conf, mango_orig);

    let bgmod_conf = sb.config_home().join("goverlay/bgmod.conf");
    let bgmod_orig = "[Config]\nGOVERLAY_MANGOHUD=1\n[Env]\nMANGOHUD_CONFIG=fps_only,fps_limit=144\nMANGOHUD_FPS_LIMIT=120\nPROTON_USE_NTSYNC=1\n";
    write_file(&bgmod_conf, bgmod_orig);

    let launch_opts = format!("MANGOHUD_CONFIGFILE={} %command%", mango_conf.display());
    create_steam_game(
        &steam,
        900_000_041,
        "Pacing Cleanup Demo",
        "PacingCleanupDemo",
        &launch_opts,
        None,
    );
    let game_dir = steam.join("steamapps/common/PacingCleanupDemo");
    write_file(&game_dir.join("bgmod.conf"), bgmod_orig);

    let disc = parse_json(&sb.run(BIN_ALIAS, &["discover", "--json"]));
    let game_key = disc["games"][0]["key"].as_str().unwrap().to_owned();

    // --dry-run leaves files untouched
    let dry = sb.run(
        BIN_ALIAS,
        &[
            "profile",
            "clean-fps-conflict",
            &game_key,
            "--dry-run",
            "--json",
        ],
    );
    assert_eq!(dry.status.code(), Some(0), "{}", stderr_str(&dry));
    let dry_json = parse_json(&dry);
    assert_eq!(dry_json["dry_run"], true);
    assert_eq!(dry_json["targets_found"], 2);
    assert_eq!(fs::read_to_string(&mango_conf).unwrap(), mango_orig);
    assert_eq!(
        fs::read_to_string(game_dir.join("bgmod.conf")).unwrap(),
        bgmod_orig
    );

    // Live apply cleans both MangoHud.conf and bgmod.conf with .gsa-orig.bak + .bak backups
    let applied = sb.run(
        BIN_ALIAS,
        &["profile", "clean-fps-conflict", &game_key, "--json"],
    );
    assert_eq!(applied.status.code(), Some(0), "{}", stderr_str(&applied));
    let applied_json = parse_json(&applied);
    assert_eq!(applied_json["dry_run"], false);
    assert_eq!(applied_json["targets_found"], 2);

    let mango_after = fs::read_to_string(&mango_conf).unwrap();
    assert!(mango_after.contains("# User comment\n"));
    assert!(mango_after.contains("# Removed by GameSetupAdvisor: fps_limit=60\n"));
    assert!(mango_after.contains("vsync=3\n"));
    assert_eq!(
        fs::read_to_string(sb.config_home().join("MangoHud/MangoHud.conf.gsa-orig.bak")).unwrap(),
        mango_orig
    );
    assert_eq!(
        fs::read_to_string(sb.config_home().join("MangoHud/MangoHud.conf.bak")).unwrap(),
        mango_orig
    );

    let bgmod_after = fs::read_to_string(game_dir.join("bgmod.conf")).unwrap();
    assert!(bgmod_after.contains("MANGOHUD_CONFIG=fps_only\n"));
    assert!(bgmod_after.contains("# Removed by GameSetupAdvisor: MANGOHUD_FPS_LIMIT=120\n"));
    assert!(bgmod_after.contains("PROTON_USE_NTSYNC=1\n"));
    assert_eq!(
        fs::read_to_string(game_dir.join("bgmod.conf.gsa-orig.bak")).unwrap(),
        bgmod_orig
    );
    assert_eq!(
        fs::read_to_string(game_dir.join("bgmod.conf.bak")).unwrap(),
        bgmod_orig
    );
}
