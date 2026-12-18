use super::*;
use std::os::unix::fs::symlink;

#[test]
fn lutris_enables_per_game_and_global_preserves_existing_prefix_and_is_idempotent() {
    let tmp = tempfile::tempdir().unwrap();
    let game_yaml = tmp.path().join("games/cyberpunk-1700000000.yml");
    let system_yaml = tmp.path().join("system.yml");
    std::fs::create_dir_all(game_yaml.parent().unwrap()).unwrap();
    std::fs::write(
        &game_yaml,
        "game:\n  exe: /games/Cyberpunk/bin/Cyberpunk.exe\nsystem:\n  env:\n    FOO: '1'\n  prefix_command: gamemoderun\n",
    )
    .unwrap();

    let target = LauncherTarget::Lutris {
        game_yaml: game_yaml.clone(),
        system_yaml: system_yaml.clone(),
    };
    let out = enable_gsa_run_with_command(&target, LauncherWriteScope::PerGame, "gsa-run").unwrap();
    assert!(!out.already_enabled);
    assert!(out.backup_file.unwrap().exists());
    let saved = std::fs::read_to_string(&game_yaml).unwrap();
    assert!(
        saved.contains("prefix_command: 'gamemoderun gsa-run'"),
        "{saved}"
    );
    assert!(saved.contains("FOO: '1'"), "{saved}");

    // Second call is idempotent
    let out2 =
        enable_gsa_run_with_command(&target, LauncherWriteScope::PerGame, "gsa-run").unwrap();
    assert!(out2.already_enabled);

    // Global system.yml creation works when absent
    let out_g =
        enable_gsa_run_with_command(&target, LauncherWriteScope::Global, "gsa-run").unwrap();
    assert!(!out_g.already_enabled);
    let saved_g = std::fs::read_to_string(&system_yaml).unwrap();
    assert!(
        saved_g.contains("system:\n  prefix_command: gsa-run"),
        "{saved_g}"
    );

    // Inserting into system: that only has nested env: preserves 2-space indent and valid YAML
    let nested_yaml = tmp.path().join("games/nested.yml");
    std::fs::write(
        &nested_yaml,
        "game:\n  exe: /games/N/n.exe\nsystem:\n  env:\n    FOO: '1'\n",
    )
    .unwrap();
    let nested_target = LauncherTarget::Lutris {
        game_yaml: nested_yaml.clone(),
        system_yaml: system_yaml.clone(),
    };
    let out_nested =
        enable_gsa_run_with_command(&nested_target, LauncherWriteScope::PerGame, "gsa-run")
            .unwrap();
    assert!(!out_nested.already_enabled);
    let saved_nested = std::fs::read_to_string(&nested_yaml).unwrap();
    assert!(
        saved_nested.contains("system:\n  prefix_command: gsa-run\n  env:\n    FOO: '1'"),
        "{saved_nested}"
    );

    // system: {} flow mapping expands cleanly into a block mapping
    let empty_sys_yaml = tmp.path().join("games/empty_sys.yml");
    std::fs::write(&empty_sys_yaml, "game:\n  exe: /g/a.exe\nsystem: {}\n").unwrap();
    let empty_target = LauncherTarget::Lutris {
        game_yaml: empty_sys_yaml.clone(),
        system_yaml: system_yaml.clone(),
    };
    enable_gsa_run_with_command(&empty_target, LauncherWriteScope::PerGame, "gsa-run").unwrap();
    let saved_empty = std::fs::read_to_string(&empty_sys_yaml).unwrap();
    assert!(
        saved_empty.contains("system:\n  prefix_command: gsa-run\n"),
        "{saved_empty}"
    );

    // Symlinked YAML is rejected
    let decoy = tmp.path().join("decoy.yml");
    std::fs::write(&decoy, "system:\n").unwrap();
    std::fs::remove_file(&system_yaml).unwrap();
    symlink(&decoy, &system_yaml).unwrap();
    assert!(enable_gsa_run_with_command(&target, LauncherWriteScope::Global, "gsa-run").is_err());
}

#[test]
fn lutris_patches_null_and_tilde_system_sections_without_duplicate_keys() {
    for input in [
        "game:\n  exe: /games/example.exe\nsystem: null\n",
        "game:\n  exe: /games/example.exe\nsystem: ~\n",
        "game:\n  exe: /games/example.exe\nsystem: Null # keep note\n",
        "game:\n  exe: /games/example.exe\nsystem: NULL\nwine:\n  dxvk: true\n",
    ] {
        let (updated, changed) = patch_lutris_prefix_command(input, "gsa-run").unwrap();
        assert!(changed, "{input}");
        let parsed = formats::yaml(updated.as_bytes())
            .unwrap_or_else(|e| panic!("invalid yaml ({e:?}):\n{updated}"));
        assert_eq!(
            formats::string(&parsed, &["system", "prefix_command"]),
            Some("gsa-run"),
            "{updated}"
        );
        assert_eq!(updated.matches("\nsystem:").count(), 1, "{updated}");
    }
}

#[test]
fn lutris_unpatch_collapses_emptied_system_before_following_top_level_block() {
    for input in [
        "system:\n  prefix_command: gsa-run\nwine:\n  version: wine-ge\n  dxvk: true\n",
        "game:\n  exe: /games/demo/game.exe\nsystem: # note\n  prefix_command: |\n    gsa-run\nwine:\n  version: wine-ge\n",
    ] {
        let (updated, changed) = unpatch_lutris_prefix_command(input).unwrap();
        assert!(changed, "{input}");
        assert!(
            updated.contains("system: {}"),
            "emptied system block before wine: must collapse to system: {{}}:\n{updated}"
        );
        assert!(
            updated.contains("wine:\n  version: wine-ge"),
            "following top-level wine block must stay intact:\n{updated}"
        );
        let parsed = formats::yaml(updated.as_bytes())
            .unwrap_or_else(|e| panic!("invalid yaml ({e:?}):\n{updated}"));
        assert_eq!(
            formats::string(&parsed, &["wine", "version"]),
            Some("wine-ge"),
            "{updated}"
        );
        assert_eq!(parsed.get("system"), Some(&serde_json::json!({})));
    }
}

#[test]
fn heroic_enables_per_game_seeding_global_wrappers_and_supports_global_mode() {
    let tmp = tempfile::tempdir().unwrap();
    let global_json = tmp.path().join("config.json");
    let game_json = tmp.path().join("GamesConfig/Sugar.json");
    std::fs::write(
        &global_json,
        r#"{"defaultSettings":{"wrapperOptions":[{"exe":"gamemoderun","args":""}]},"version":"v0"}"#,
    )
    .unwrap();

    let target = LauncherTarget::Heroic {
        local_id: "Sugar".into(),
        game_json: game_json.clone(),
        global_json: global_json.clone(),
    };
    let out = enable_gsa_run_with_command(&target, LauncherWriteScope::PerGame, "gsa-run").unwrap();
    assert!(!out.already_enabled);
    let doc: Value = serde_json::from_str(&std::fs::read_to_string(&game_json).unwrap()).unwrap();
    let wrappers = doc["Sugar"]["wrapperOptions"].as_array().unwrap();
    assert_eq!(wrappers.len(), 2);
    assert_eq!(wrappers[0]["exe"], "gamemoderun");
    assert_eq!(wrappers[1]["exe"], "gsa-run");

    // Idempotent
    assert!(
        enable_gsa_run_with_command(&target, LauncherWriteScope::PerGame, "gsa-run")
            .unwrap()
            .already_enabled
    );

    // Global mode appends to defaultSettings.wrapperOptions
    let out_g =
        enable_gsa_run_with_command(&target, LauncherWriteScope::Global, "gsa-run").unwrap();
    assert!(!out_g.already_enabled);
    assert!(out_g.backup_file.unwrap().exists());
    let gdoc: Value =
        serde_json::from_str(&std::fs::read_to_string(&global_json).unwrap()).unwrap();
    let gwrappers = gdoc["defaultSettings"]["wrapperOptions"]
        .as_array()
        .unwrap();
    assert_eq!(gwrappers.len(), 2);
    assert_eq!(gwrappers[1]["exe"], "gsa-run");
}

#[test]
fn faugus_inserts_gsa_run_cleanly_preserving_bgmod_env_and_flags() {
    assert_eq!(
        insert_gsa_into_faugus_args("", "gsa-run").as_deref(),
        Some("gsa-run")
    );
    assert_eq!(
        insert_gsa_into_faugus_args("-dx11 -fullscreen", "gsa-run").as_deref(),
        Some("gsa-run -dx11 -fullscreen")
    );
    assert_eq!(
        insert_gsa_into_faugus_args("FOO=1 gamemoderun -dx11", "gsa-run").as_deref(),
        Some("FOO=1 gamemoderun gsa-run -dx11")
    );
    assert_eq!(
        insert_gsa_into_faugus_args("\"/opt/bgmod\" %command% -dx11", "gsa-run").as_deref(),
        Some("\"/opt/bgmod\" gsa-run %command% -dx11")
    );
    assert_eq!(
        insert_gsa_into_faugus_args("gsa-run -dx11", "gsa-run"),
        None
    );

    let tmp = tempfile::tempdir().unwrap();
    let games_json = tmp.path().join("games.json");
    std::fs::write(
        &games_json,
        r#"[{"gameid":"umu-42","title":"Test","path":"/games/T/t.exe","launch_arguments":"-dx11"}]"#,
    )
    .unwrap();
    let target = LauncherTarget::Faugus {
        local_id: "umu-42".into(),
        games_json: games_json.clone(),
    };
    let out = enable_gsa_run_with_command(&target, LauncherWriteScope::PerGame, "gsa-run").unwrap();
    assert!(!out.already_enabled);
    assert!(out.backup_file.unwrap().exists());
    let saved: Value =
        serde_json::from_str(&std::fs::read_to_string(&games_json).unwrap()).unwrap();
    assert_eq!(saved[0]["launch_arguments"], "gsa-run -dx11");
    assert!(
        enable_gsa_run_with_command(&target, LauncherWriteScope::PerGame, "gsa-run")
            .unwrap()
            .already_enabled
    );
}

#[test]
fn lutris_disable_removes_token_and_empty_key_and_restores_backup() {
    let tmp = tempfile::tempdir().unwrap();
    let game_yaml = tmp.path().join("games/cyberpunk-1700000000.yml");
    let system_yaml = tmp.path().join("system.yml");
    std::fs::create_dir_all(game_yaml.parent().unwrap()).unwrap();
    let original_game = "game:\n  exe: /games/Cyberpunk/bin/Cyberpunk.exe\nsystem:\n  env:\n    FOO: '1'\n  prefix_command: gamemoderun\n";
    std::fs::write(&game_yaml, original_game).unwrap();

    let target = LauncherTarget::Lutris {
        game_yaml: game_yaml.clone(),
        system_yaml: system_yaml.clone(),
    };
    assert!(has_launcher_backup(&target, LauncherWriteScope::PerGame).is_none());

    enable_gsa_run_with_command(
        &target,
        LauncherWriteScope::PerGame,
        "/home/user/.local/bin/gsa-run",
    )
    .unwrap();
    let bak_path = has_launcher_backup(&target, LauncherWriteScope::PerGame).unwrap();
    assert_eq!(std::fs::read_to_string(&bak_path).unwrap(), original_game);

    // Disable preserves gamemoderun and creates backup of enabled state
    let dis = disable_gsa_run(&target, LauncherWriteScope::PerGame).unwrap();
    assert!(!dis.already_enabled);
    assert!(dis.backup_file.is_some());
    let after_dis = std::fs::read_to_string(&game_yaml).unwrap();
    assert!(
        after_dis.contains("prefix_command: gamemoderun"),
        "{after_dis}"
    );
    assert!(!after_dis.contains("gsa-run"), "{after_dis}");

    // Second disable is idempotent
    let dis2 = disable_gsa_run(&target, LauncherWriteScope::PerGame).unwrap();
    assert!(!dis2.already_enabled);
    assert!(dis2.backup_file.is_none());

    // When prefix_command only contained gsa-run, disable removes prefix_command key cleanly
    let solo_yaml = tmp.path().join("games/solo.yml");
    std::fs::write(&solo_yaml, "game:\n  exe: /g/a.exe\n").unwrap();
    let solo_target = LauncherTarget::Lutris {
        game_yaml: solo_yaml.clone(),
        system_yaml: system_yaml.clone(),
    };
    enable_gsa_run_with_command(&solo_target, LauncherWriteScope::PerGame, "gsa-run").unwrap();
    // Restoring .bak right after enable reverts to original exact bytes
    restore_launcher_backup(&solo_target, LauncherWriteScope::PerGame).unwrap();
    assert_eq!(
        std::fs::read_to_string(&solo_yaml).unwrap(),
        "game:\n  exe: /g/a.exe\n"
    );

    // Re-enable, then disable removes prefix_command key cleanly
    enable_gsa_run_with_command(&solo_target, LauncherWriteScope::PerGame, "gsa-run").unwrap();
    disable_gsa_run(&solo_target, LauncherWriteScope::PerGame).unwrap();
    let solo_after = std::fs::read_to_string(&solo_yaml).unwrap();
    assert!(!solo_after.contains("prefix_command"), "{solo_after}");
    assert!(formats::yaml(solo_after.as_bytes()).is_ok());

    // Restoring .bak after disable restores the enabled state prior to disable
    restore_launcher_backup(&solo_target, LauncherWriteScope::PerGame).unwrap();
    assert!(
        std::fs::read_to_string(&solo_yaml)
            .unwrap()
            .contains("prefix_command: gsa-run")
    );

    // Global disable removes gsa-run from system.yml
    enable_gsa_run_with_command(&target, LauncherWriteScope::Global, "gsa-run").unwrap();
    let dis_g = disable_gsa_run(&target, LauncherWriteScope::Global).unwrap();
    assert!(dis_g.backup_file.is_some());
    assert!(
        !std::fs::read_to_string(&system_yaml)
            .unwrap()
            .contains("prefix_command")
    );
}

#[test]
fn heroic_disable_and_restore_backup_work_for_game_and_global() {
    let tmp = tempfile::tempdir().unwrap();
    let global_json = tmp.path().join("config.json");
    let game_json = tmp.path().join("GamesConfig/Sugar.json");
    let original_global = r#"{"defaultSettings":{"wrapperOptions":[{"exe":"gamemoderun","args":""}]},"version":"v0"}"#;
    std::fs::write(&global_json, original_global).unwrap();

    let target = LauncherTarget::Heroic {
        local_id: "Sugar".into(),
        game_json: game_json.clone(),
        global_json: global_json.clone(),
    };

    // Missing game_json -> disable is an idempotent no-op
    let no_op = disable_gsa_run(&target, LauncherWriteScope::PerGame).unwrap();
    assert!(no_op.backup_file.is_none());
    assert!(!game_json.exists());

    enable_gsa_run_with_command(
        &target,
        LauncherWriteScope::PerGame,
        "/tmp/target/debug/gsa-run",
    )
    .unwrap();
    let dis = disable_gsa_run(&target, LauncherWriteScope::PerGame).unwrap();
    assert!(dis.backup_file.is_some());
    let doc: Value = serde_json::from_str(&std::fs::read_to_string(&game_json).unwrap()).unwrap();
    // Remaining wrappers matched global defaultSettings.wrapperOptions -> key dropped so
    // the game returns to inheriting Heroic's global wrapper list instead of a frozen copy.
    assert!(doc["Sugar"].get("wrapperOptions").is_none());

    // Idempotent second call
    assert!(
        disable_gsa_run(&target, LauncherWriteScope::PerGame)
            .unwrap()
            .backup_file
            .is_none()
    );

    // Global enable + disable + restore
    enable_gsa_run_with_command(&target, LauncherWriteScope::Global, "gsa-run").unwrap();
    let dis_g = disable_gsa_run(&target, LauncherWriteScope::Global).unwrap();
    assert!(dis_g.backup_file.is_some());
    let gdoc: Value =
        serde_json::from_str(&std::fs::read_to_string(&global_json).unwrap()).unwrap();
    assert_eq!(
        gdoc["defaultSettings"]["wrapperOptions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // Restore global backup (which was written by disable_gsa_run, i.e., had gsa-run)
    restore_launcher_backup(&target, LauncherWriteScope::Global).unwrap();
    let restored: Value =
        serde_json::from_str(&std::fs::read_to_string(&global_json).unwrap()).unwrap();
    assert_eq!(
        restored["defaultSettings"]["wrapperOptions"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn faugus_disable_preserves_env_wrappers_and_quoted_tokens_and_rejects_bad_backups() {
    let tmp = tempfile::tempdir().unwrap();
    let games_json = tmp.path().join("games.json");
    let original = r#"[{"gameid":"umu-42","title":"Test","path":"/games/T/t.exe","launch_arguments":"\"/opt/bgmod\" FOO=\"bar baz\" %command% -dx11"}]"#;
    std::fs::write(&games_json, original).unwrap();
    let target = LauncherTarget::Faugus {
        local_id: "umu-42".into(),
        games_json: games_json.clone(),
    };

    enable_gsa_run_with_command(&target, LauncherWriteScope::PerGame, "/opt/gsa/bin/gsa-run")
        .unwrap();
    let enabled: Value =
        serde_json::from_str(&std::fs::read_to_string(&games_json).unwrap()).unwrap();
    assert_eq!(
        enabled[0]["launch_arguments"],
        "\"/opt/bgmod\" FOO=\"bar baz\" /opt/gsa/bin/gsa-run %command% -dx11"
    );

    let dis = disable_gsa_run(&target, LauncherWriteScope::PerGame).unwrap();
    assert!(dis.backup_file.is_some());
    let disabled: Value =
        serde_json::from_str(&std::fs::read_to_string(&games_json).unwrap()).unwrap();
    assert_eq!(
        disabled[0]["launch_arguments"],
        "\"/opt/bgmod\" FOO=\"bar baz\" %command% -dx11"
    );
    // Idempotent
    assert!(
        disable_gsa_run(&target, LauncherWriteScope::PerGame)
            .unwrap()
            .backup_file
            .is_none()
    );

    // Corrupt .bak must fail validation before touching target
    let bak = has_launcher_backup(&target, LauncherWriteScope::PerGame).unwrap();
    std::fs::write(&bak, "{not valid json").unwrap();
    assert!(restore_launcher_backup(&target, LauncherWriteScope::PerGame).is_err());
    // Symlinked .bak must be rejected by both has_launcher_backup and restore_launcher_backup
    let decoy = tmp.path().join("decoy.json");
    std::fs::write(&decoy, "[]").unwrap();
    std::fs::remove_file(&bak).unwrap();
    symlink(&decoy, &bak).unwrap();
    assert!(has_launcher_backup(&target, LauncherWriteScope::PerGame).is_none());
    assert!(restore_launcher_backup(&target, LauncherWriteScope::PerGame).is_err());
}

#[test]
fn faugus_round_trip_preserves_quoted_whitespace_env_vars_without_percent_command() {
    let tmp = tempfile::tempdir().unwrap();
    let games_json = tmp.path().join("games.json");
    std::fs::write(
        &games_json,
        r#"[
  {"gameid":"umu-1","title":"One","path":"/games/1/g.exe","launch_arguments":"FOO=\"a b\" gamemoderun -dx11"},
  {"gameid":"umu-2","title":"Two","path":"/games/2/g.exe","launch_arguments":"PROTON_LOG_DIR=\"/tmp/My Logs\" -dx11"}
]"#,
    )
    .unwrap();

    let target1 = LauncherTarget::Faugus {
        local_id: "umu-1".into(),
        games_json: games_json.clone(),
    };
    let target2 = LauncherTarget::Faugus {
        local_id: "umu-2".into(),
        games_json: games_json.clone(),
    };

    enable_gsa_run_with_command(
        &target1,
        LauncherWriteScope::PerGame,
        "/opt/gsa/bin/gsa-run",
    )
    .unwrap();
    enable_gsa_run_with_command(
        &target2,
        LauncherWriteScope::PerGame,
        "/opt/gsa/bin/gsa-run",
    )
    .unwrap();

    let enabled: Value =
        serde_json::from_str(&std::fs::read_to_string(&games_json).unwrap()).unwrap();
    assert_eq!(
        enabled[0]["launch_arguments"],
        "FOO=\"a b\" gamemoderun /opt/gsa/bin/gsa-run -dx11"
    );
    assert_eq!(
        enabled[1]["launch_arguments"],
        "PROTON_LOG_DIR=\"/tmp/My Logs\" /opt/gsa/bin/gsa-run -dx11"
    );

    let dis1 = disable_gsa_run(&target1, LauncherWriteScope::PerGame).unwrap();
    assert!(dis1.backup_file.is_some());
    let dis2 = disable_gsa_run(&target2, LauncherWriteScope::PerGame).unwrap();
    assert!(dis2.backup_file.is_some());

    let disabled: Value =
        serde_json::from_str(&std::fs::read_to_string(&games_json).unwrap()).unwrap();
    assert_eq!(
        disabled[0]["launch_arguments"],
        "FOO=\"a b\" gamemoderun -dx11"
    );
    assert_eq!(
        disabled[1]["launch_arguments"],
        "PROTON_LOG_DIR=\"/tmp/My Logs\" -dx11"
    );
}

#[test]
fn launcher_setup_allows_symlinked_user_base_such_as_var_home() {
    let tmp = tempfile::tempdir().unwrap();
    let real_home = tmp.path().join("var_home/deck");
    std::fs::create_dir_all(real_home.join(".config/lutris/games")).unwrap();
    let sym_home = tmp.path().join("home");
    symlink(tmp.path().join("var_home"), &sym_home).unwrap();

    let game_yaml = sym_home.join("deck/.config/lutris/games/demo.yml");
    let system_yaml = sym_home.join("deck/.config/lutris/system.yml");
    std::fs::write(&game_yaml, "game:\n  exe: /games/demo/game.exe\n").unwrap();

    let target = LauncherTarget::Lutris {
        game_yaml: game_yaml.clone(),
        system_yaml,
    };
    let out = enable_gsa_run_with_command(&target, LauncherWriteScope::PerGame, "gsa-run").unwrap();
    assert!(!out.already_enabled);
    assert!(
        std::fs::read_to_string(&game_yaml)
            .unwrap()
            .contains("prefix_command: gsa-run")
    );
}

#[test]
fn proc_running_check_detects_lutris_heroic_and_faugus_without_false_positives() {
    use std::os::unix::fs::symlink;

    let tmp = tempfile::tempdir().unwrap();
    let proc_root = tmp.path();
    let uid = rustix::process::getuid().as_raw();

    let write_proc =
        |pid: u32, proc_uid: u32, state: &str, comm: &str, cmdline: &[u8], exe: Option<&str>| {
            let pdir = proc_root.join(pid.to_string());
            std::fs::create_dir_all(&pdir).unwrap();
            std::fs::write(
                pdir.join("status"),
                format!("Uid:\t{proc_uid}\t{proc_uid}\t{proc_uid}\t{proc_uid}\n"),
            )
            .unwrap();
            let mut fields = vec!["0"; 22];
            fields[0] = state;
            fields[1] = "1";
            fields[6] = "0";
            std::fs::write(
                pdir.join("stat"),
                format!("{pid} ({comm}) {}", fields.join(" ")),
            )
            .unwrap();
            std::fs::write(pdir.join("comm"), format!("{comm}\n")).unwrap();
            std::fs::write(pdir.join("cmdline"), cmdline).unwrap();
            if let Some(exe_path) = exe {
                symlink(exe_path, pdir.join("exe")).unwrap();
            }
        };

    // Unrelated test runner with "lutris" in test filter arg must NOT trigger false positive.
    write_proc(
        100,
        uid,
        "S",
        "e2e_launchers",
        b"/tmp/target/debug/e2e_launchers\0--exact\0lutris_test\0",
        Some("/tmp/target/debug/e2e_launchers"),
    );
    // Zombie lutris or different-UID heroic must be ignored.
    write_proc(
        101,
        uid,
        "Z",
        "lutris",
        b"/usr/bin/lutris\0",
        Some("/usr/bin/lutris"),
    );
    write_proc(
        102,
        uid + 1,
        "S",
        "heroic",
        b"/usr/bin/heroic\0",
        Some("/usr/bin/heroic"),
    );

    let lutris_target = LauncherTarget::Lutris {
        game_yaml: tmp.path().join("g.yml"),
        system_yaml: tmp.path().join("s.yml"),
    };
    let heroic_target = LauncherTarget::Heroic {
        local_id: "Sugar".into(),
        game_json: tmp.path().join("Sugar.json"),
        global_json: tmp.path().join("config.json"),
    };
    let faugus_target = LauncherTarget::Faugus {
        local_id: "umu-1".into(),
        games_json: tmp.path().join("games.json"),
    };

    assert!(check_launcher_not_running_in_proc(&lutris_target, proc_root, uid, false).is_ok());
    assert!(check_launcher_not_running_in_proc(&heroic_target, proc_root, uid, false).is_ok());
    assert!(check_launcher_not_running_in_proc(&faugus_target, proc_root, uid, false).is_ok());

    // Live Python Lutris -> blocked
    write_proc(
        201,
        uid,
        "S",
        "python3",
        b"/usr/bin/python3\0/usr/bin/lutris\0",
        Some("/usr/bin/python3.13"),
    );
    let err_l =
        check_launcher_not_running_in_proc(&lutris_target, proc_root, uid, false).unwrap_err();
    assert!(err_l.contains("Lutris") && err_l.contains("201"), "{err_l}");
    assert!(check_launcher_not_running_in_proc(&heroic_target, proc_root, uid, false).is_ok());

    // Live Electron Heroic -> blocked
    write_proc(
        202,
        uid,
        "S",
        "heroic",
        b"/opt/Heroic/heroic\0--no-sandbox\0",
        Some("/opt/Heroic/heroic"),
    );
    let err_h =
        check_launcher_not_running_in_proc(&heroic_target, proc_root, uid, false).unwrap_err();
    assert!(err_h.contains("Heroic") && err_h.contains("202"), "{err_h}");

    // Live Faugus -> blocked
    write_proc(
        203,
        uid,
        "S",
        "faugus-launcher",
        b"python3\0/usr/bin/faugus-launcher\0",
        Some("/usr/bin/python3"),
    );
    let err_f =
        check_launcher_not_running_in_proc(&faugus_target, proc_root, uid, false).unwrap_err();
    assert!(err_f.contains("Faugus") && err_f.contains("203"), "{err_f}");
}

#[test]
fn immutable_gsa_orig_bak_ring_rotation_and_mode_preservation() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = tempfile::tempdir().unwrap();
    let games_json = tmp.path().join("games.json");
    let original = r#"[
  {
"title": "Zebra",
"gameid": "umu-1",
"launch_arguments": "-dx11"
  },
  {
"title": "Alpha",
"gameid": "umu-2",
"launch_arguments": "-vulkan"
  }
]
"#;
    std::fs::write(&games_json, original).unwrap();
    std::fs::set_permissions(&games_json, std::fs::Permissions::from_mode(0o644)).unwrap();

    let target1 = LauncherTarget::Faugus {
        local_id: "umu-1".into(),
        games_json: games_json.clone(),
    };
    let target2 = LauncherTarget::Faugus {
        local_id: "umu-2".into(),
        games_json: games_json.clone(),
    };

    // Edit 1 (enable game 1) creates .gsa-orig.bak and .bak, preserves 0o644 mode, and preserves JSON key order.
    enable_gsa_run_with_command(&target1, LauncherWriteScope::PerGame, "gsa-run").unwrap();
    let orig_bak = has_original_launcher_backup(&target1, LauncherWriteScope::PerGame).unwrap();
    assert_eq!(std::fs::read_to_string(&orig_bak).unwrap(), original);
    assert_eq!(
        std::fs::metadata(&games_json).unwrap().permissions().mode() & 0o777,
        0o644
    );
    let after_e1 = std::fs::read_to_string(&games_json).unwrap();
    let title_pos = after_e1.find("\"title\"").unwrap();
    let gameid_pos = after_e1.find("\"gameid\"").unwrap();
    let args_pos = after_e1.find("\"launch_arguments\"").unwrap();
    assert!(
        title_pos < gameid_pos && gameid_pos < args_pos,
        "JSON key order was not preserved:\n{after_e1}"
    );

    // Edit 2 (enable game 2) and Edit 3 (disable game 1) rotate .bak -> .bak.1 -> .bak.2
    // while keeping .gsa-orig.bak untouched!
    enable_gsa_run_with_command(&target2, LauncherWriteScope::PerGame, "gsa-run").unwrap();
    disable_gsa_run(&target1, LauncherWriteScope::PerGame).unwrap();
    disable_gsa_run(&target2, LauncherWriteScope::PerGame).unwrap();

    assert_eq!(std::fs::read_to_string(&orig_bak).unwrap(), original);
    assert!(tmp.path().join("games.json.bak").is_file());
    assert!(tmp.path().join("games.json.bak.1").is_file());
    assert!(tmp.path().join("games.json.bak.2").is_file());
    assert!(tmp.path().join("games.json.bak.3").is_file());

    // Restoring original backup restores the exact pre-GSA JSON and preserves mode.
    restore_original_launcher_backup(&target1, LauncherWriteScope::PerGame).unwrap();
    assert_eq!(std::fs::read_to_string(&games_json).unwrap(), original);
    assert_eq!(
        std::fs::metadata(&games_json).unwrap().permissions().mode() & 0o777,
        0o644
    );
}

#[test]
fn disable_heroic_game_removes_empty_wrapper_options_and_preserves_key_order() {
    let tmp = tempfile::tempdir().unwrap();
    let global_json = tmp.path().join("config.json");
    let game_json = tmp.path().join("GamesConfig/OrderApp.json");
    std::fs::create_dir_all(game_json.parent().unwrap()).unwrap();

    std::fs::write(
        &global_json,
        r#"{
  "version": "v0",
  "defaultSettings": {}
}
"#,
    )
    .unwrap();
    std::fs::write(
        &game_json,
        r#"{
  "OrderApp": {
"wineVersion": "proton",
"autoInstallDxvk": true
  },
  "version": "v0"
}
"#,
    )
    .unwrap();

    let target = LauncherTarget::Heroic {
        local_id: "OrderApp".into(),
        game_json: game_json.clone(),
        global_json,
    };
    enable_gsa_run_with_command(&target, LauncherWriteScope::PerGame, "gsa-run").unwrap();
    let enabled_text = std::fs::read_to_string(&game_json).unwrap();
    assert!(enabled_text.contains("\"wrapperOptions\""));
    assert!(enabled_text.find("\"OrderApp\"").unwrap() < enabled_text.find("\"version\"").unwrap());

    disable_gsa_run(&target, LauncherWriteScope::PerGame).unwrap();
    let disabled: Value =
        serde_json::from_str(&std::fs::read_to_string(&game_json).unwrap()).unwrap();
    assert!(
        disabled["OrderApp"].get("wrapperOptions").is_none(),
        "empty wrapperOptions must be removed so Heroic global wrappers are not silenced: {disabled}"
    );
}

#[test]
fn lutris_yaml_patcher_handles_comments_flow_mappings_and_block_scalars() {
    // 1. Inline comments preserved on both enable and disable.
    let commented = concat!(
        "game:\n",
        "  exe: /games/Test/game.exe # main binary\n",
        "system: # system section comment\n",
        "  prefix_command: gamemoderun # keep gamemode\n",
    );
    let (patched, changed) = patch_lutris_prefix_command(commented, "gsa-run").unwrap();
    assert!(changed);
    assert!(
        patched.contains("prefix_command: 'gamemoderun gsa-run' # keep gamemode"),
        "{patched}"
    );
    assert!(
        patched.contains("system: # system section comment"),
        "{patched}"
    );
    assert!(formats::yaml(patched.as_bytes()).is_ok(), "{patched}");

    let (unpatched, changed2) = unpatch_lutris_prefix_command(&patched).unwrap();
    assert!(changed2);
    assert!(
        unpatched.contains("prefix_command: gamemoderun # keep gamemode"),
        "{unpatched}"
    );
    assert!(formats::yaml(unpatched.as_bytes()).is_ok(), "{unpatched}");

    // 2. Non-empty flow mapping system: {...} expands cleanly without duplicate `system:` key.
    let flow =
        "game:\n  exe: /games/T/t.exe\nsystem: {disable_runtime: true, env: {FOO: '1'}} # flow\n";
    let (flow_patched, changed3) = patch_lutris_prefix_command(flow, "gsa-run").unwrap();
    assert!(changed3);
    assert_eq!(
        flow_patched.matches("\nsystem:").count(),
        1,
        "{flow_patched}"
    );
    assert!(
        flow_patched.contains("prefix_command: gsa-run"),
        "{flow_patched}"
    );
    assert!(
        flow_patched.contains("disable_runtime: true"),
        "{flow_patched}"
    );
    assert!(
        formats::yaml(flow_patched.as_bytes()).is_ok(),
        "{flow_patched}"
    );

    let (flow_unpatched, changed4) = unpatch_lutris_prefix_command(&flow_patched).unwrap();
    assert!(changed4);
    assert!(
        !flow_unpatched.contains("prefix_command"),
        "{flow_unpatched}"
    );
    assert!(
        formats::yaml(flow_unpatched.as_bytes()).is_ok(),
        "{flow_unpatched}"
    );

    // 3. Block scalars inside game: and system: are not misparsed as keys.
    let with_scalar = concat!(
        "game:\n",
        "  notes: |\n",
        "    system:\n",
        "      prefix_command: fake\n",
        "  exe: /games/B/b.exe\n",
        "system:\n",
        "  notes: >-\n",
        "    prefix_command: fake2\n",
        "  prefix_command: gamemoderun\n",
    );
    let (scalar_patched, changed5) = patch_lutris_prefix_command(with_scalar, "gsa-run").unwrap();
    assert!(changed5);
    assert!(
        scalar_patched.contains("prefix_command: fake\n"),
        "{scalar_patched}"
    );
    assert!(
        scalar_patched.contains("prefix_command: fake2\n"),
        "{scalar_patched}"
    );
    assert!(
        scalar_patched.contains("  prefix_command: 'gamemoderun gsa-run'\n"),
        "{scalar_patched}"
    );
}

#[test]
fn remove_gsa_strips_flags_and_faugus_uses_token_spans_for_percent_command() {
    assert_eq!(
        remove_gsa_from_command("gsa-run --game steam-native-730-abcd -- -dx11").as_deref(),
        Some("-dx11")
    );
    assert_eq!(
        remove_gsa_from_command(
            "gamemoderun /home/u/.local/bin/gsa-run --strict --game=id1 -- mangohud -novid"
        )
        .as_deref(),
        Some("gamemoderun mangohud -novid")
    );
    assert_eq!(
        remove_gsa_from_command("gsa-run --global-only --dry-run --").as_deref(),
        Some("")
    );

    // Quoted %command% inside an env var value must NOT be split!
    assert_eq!(
        insert_gsa_into_faugus_args("NOTE=\"contains %command% text\" -dx11", "gsa-run").as_deref(),
        Some("NOTE=\"contains %command% text\" gsa-run -dx11")
    );
    assert_eq!(
        insert_gsa_into_faugus_args("NOTE=\"contains %command%\" %command% -dx11", "gsa-run")
            .as_deref(),
        Some("NOTE=\"contains %command%\" gsa-run %command% -dx11")
    );
}

#[test]
fn steam_localconfig_preserves_formatting_comments_and_backups() {
    let dir = tempfile::tempdir().unwrap();
    let config_dir = dir.path().join("userdata/1001/config");
    std::fs::create_dir_all(&config_dir).unwrap();
    let vdf_path = config_dir.join("localconfig.vdf");
    let original = concat!(
        "\"UserLocalConfigStore\"\n",
        "{\n",
        "\t// User comment preserved verbatim\n",
        "\t\"Software\"\n",
        "\t{\n",
        "\t\t\"Valve\"\n",
        "\t\t{\n",
        "\t\t\t\"Steam\"\n",
        "\t\t\t{\n",
        "\t\t\t\t\"apps\"\n",
        "\t\t\t\t{\n",
        "\t\t\t\t\t\"730\"\n",
        "\t\t\t\t\t{\n",
        "\t\t\t\t\t\t\"LastPlayed\"\t\t\"1700000000\"\n",
        "\t\t\t\t\t\t\"LaunchOptions\"\t\t\"MANGOHUD=1 gamemoderun %command% -novid\"\n",
        "\t\t\t\t\t\t\"cloud\" [$LINUX]\n",
        "\t\t\t\t\t\t{\n",
        "\t\t\t\t\t\t\t\"enabled\"\t\t\"1\"\n",
        "\t\t\t\t\t\t}\n",
        "\t\t\t\t\t}\n",
        "\t\t\t\t\t\"1091500\"\n",
        "\t\t\t\t\t{\n",
        "\t\t\t\t\t\t\"LastPlayed\"\t\t\"1700000100\"\n",
        "\t\t\t\t\t}\n",
        "\t\t\t\t}\n",
        "\t\t\t}\n",
        "\t\t}\n",
        "\t}\n",
        "}\n",
    );
    std::fs::write(&vdf_path, original).unwrap();

    let target_730 = LauncherTarget::Steam {
        app_id: "730".into(),
        localconfig_vdf: vdf_path.clone(),
    };
    assert!(!is_gsa_run_enabled_for_steam_app(&vdf_path, "730").unwrap());
    assert!(!is_gsa_run_enabled_for_steam_app(&vdf_path, "2358720").unwrap());

    let bulk = enable_steam_bulk_with_command(
        &[
            ("730", vdf_path.as_path()),
            ("1091500", vdf_path.as_path()),
            ("2358720", vdf_path.as_path()),
        ],
        "/home/user/.local/bin/gsa-run",
    )
    .unwrap();
    assert_eq!(bulk.updated_apps, 3);
    assert_eq!(bulk.skipped_already_enabled, 0);
    assert_eq!(bulk.modified_files, vec![vdf_path.clone()]);

    let updated = std::fs::read_to_string(&vdf_path).unwrap();
    assert!(updated.contains("// User comment preserved verbatim"));
    assert!(updated.contains("\"cloud\" [$LINUX]"));
    assert!(updated.contains(
        "\"LaunchOptions\"\t\t\"MANGOHUD=1 gamemoderun /home/user/.local/bin/gsa-run %command% -novid\""
    ));
    assert!(updated.contains("\"LaunchOptions\"\t\t\"/home/user/.local/bin/gsa-run %command%\""));
    assert!(is_gsa_run_enabled_for_steam_app(&vdf_path, "730").unwrap());
    assert!(is_gsa_run_enabled_for_steam_app(&vdf_path, "1091500").unwrap());
    assert!(is_gsa_run_enabled_for_steam_app(&vdf_path, "2358720").unwrap());

    // Parsed VDF structure stays valid
    let parsed = adapters::parse_localconfig_launch_options(updated.as_bytes())
        .unwrap()
        .unwrap();
    assert_eq!(
        parsed.get("730").and_then(|v| v.as_deref()),
        Some("MANGOHUD=1 gamemoderun /home/user/.local/bin/gsa-run %command% -novid")
    );
    assert_eq!(
        parsed.get("1091500").and_then(|v| v.as_deref()),
        Some("/home/user/.local/bin/gsa-run %command%")
    );
    assert_eq!(
        parsed.get("2358720").and_then(|v| v.as_deref()),
        Some("/home/user/.local/bin/gsa-run %command%")
    );

    // Idempotent second bulk call leaves immutable .gsa-orig.bak untouched and skips all 3
    let second = enable_steam_bulk_with_command(
        &[
            ("730", vdf_path.as_path()),
            ("1091500", vdf_path.as_path()),
            ("2358720", vdf_path.as_path()),
        ],
        "/home/user/.local/bin/gsa-run",
    )
    .unwrap();
    assert_eq!(second.updated_apps, 0);
    assert_eq!(second.skipped_already_enabled, 3);
    assert_eq!(
        std::fs::read_to_string(config_dir.join("localconfig.vdf.gsa-orig.bak")).unwrap(),
        original
    );

    // Disable removes gsa-run cleanly without disturbing sibling options
    let dis = disable_steam(
        &LauncherTarget::Steam {
            app_id: "730".into(),
            localconfig_vdf: vdf_path.clone(),
        },
        &vdf_path,
        "730",
    )
    .unwrap();
    assert!(dis.backup_file.is_some());
    let after_dis = std::fs::read_to_string(&vdf_path).unwrap();
    assert!(after_dis.contains("\"LaunchOptions\"\t\t\"MANGOHUD=1 gamemoderun %command% -novid\""));
    assert!(!is_gsa_run_enabled_for_steam_app(&vdf_path, "730").unwrap());

    // Restore original immutable backup recovers initial byte-for-byte contents
    restore_original_launcher_backup(&target_730, LauncherWriteScope::PerGame).unwrap();
    assert_eq!(std::fs::read_to_string(&vdf_path).unwrap(), original);
}

#[test]
fn steam_running_check_blocks_steam_and_steamwebhelper_in_fake_proc() {
    let dir = tempfile::tempdir().unwrap();
    let proc_root = dir.path();
    let uid = rustix::process::getuid().as_raw();
    let pid_dir = proc_root.join("424242");
    std::fs::create_dir_all(&pid_dir).unwrap();
    std::fs::write(
        pid_dir.join("status"),
        format!("Name:\tsteamwebhelper\nUid:\t{uid}\t{uid}\t{uid}\t{uid}\n"),
    )
    .unwrap();
    std::fs::write(
        pid_dir.join("stat"),
        "424242 (steamwebhelper) S 1 1 1 0 -1 0\n",
    )
    .unwrap();
    std::fs::write(pid_dir.join("comm"), "steamwebhelper\n").unwrap();
    std::fs::write(
        pid_dir.join("cmdline"),
        b"/home/user/.local/share/Steam/ubuntu12_64/steamwebhelper\0",
    )
    .unwrap();

    let target = LauncherTarget::Steam {
        app_id: "730".into(),
        localconfig_vdf: dir.path().join("localconfig.vdf"),
    };
    let err = check_launcher_not_running_in_proc(&target, proc_root, uid, true).unwrap_err();
    assert!(err.contains("currently running"));
    assert!(err.contains("Steam"));
}

#[test]
fn steam_localconfig_bom_prefixed_parses_patches_and_preserves_bom() {
    let dir = tempfile::tempdir().unwrap();
    let config_dir = dir.path().join("userdata/1001/config");
    std::fs::create_dir_all(&config_dir).unwrap();
    let vdf_path = config_dir.join("localconfig.vdf");
    let original = concat!(
        "\u{FEFF}",
        "\"UserLocalConfigStore\"\n",
        "{\n",
        "\t\"Software\"\n",
        "\t{\n",
        "\t\t\"Valve\"\n",
        "\t\t{\n",
        "\t\t\t\"Steam\"\n",
        "\t\t\t{\n",
        "\t\t\t\t\"apps\"\n",
        "\t\t\t\t{\n",
        "\t\t\t\t\t\"730\"\n",
        "\t\t\t\t\t{\n",
        "\t\t\t\t\t\t\"LastPlayed\"\t\t\"1700000000\"\n",
        "\t\t\t\t\t}\n",
        "\t\t\t\t}\n",
        "\t\t\t}\n",
        "\t\t}\n",
        "\t}\n",
        "}\n",
    );
    std::fs::write(&vdf_path, original.as_bytes()).unwrap();

    // VdfCursor & root finder parse past leading UTF-8 BOM cleanly.
    assert!(find_vdf_root_store_and_steam(original).is_ok());

    let bulk = enable_steam_bulk_with_command(&[("730", vdf_path.as_path())], "gsa-run")
        .expect("BOM-prefixed localconfig.vdf should patch without error");
    assert_eq!(bulk.updated_apps, 1);

    let enabled_bytes = std::fs::read(&vdf_path).unwrap();
    assert!(
        enabled_bytes.starts_with(&[0xEF, 0xBB, 0xBF]),
        "leading UTF-8 BOM must be preserved on output"
    );
    let enabled_str = std::str::from_utf8(&enabled_bytes).unwrap();
    assert!(enabled_str.contains("\"LaunchOptions\"\t\t\"gsa-run %command%\""));
    assert!(is_gsa_run_enabled_for_steam_app(&vdf_path, "730").unwrap());

    // Disable also works on BOM-prefixed file and preserves leading BOM.
    let target = LauncherTarget::Steam {
        app_id: "730".into(),
        localconfig_vdf: vdf_path.clone(),
    };
    let dis = disable_steam(&target, &vdf_path, "730").unwrap();
    assert!(dis.backup_file.is_some());
    let disabled_bytes = std::fs::read(&vdf_path).unwrap();
    assert!(
        disabled_bytes.starts_with(&[0xEF, 0xBB, 0xBF]),
        "leading UTF-8 BOM must remain preserved after disable"
    );
    assert!(!is_gsa_run_enabled_for_steam_app(&vdf_path, "730").unwrap());
}

#[test]
fn missing_proc_root_fails_closed_and_batch_steam_lookup_parses_multiple_apps() {
    let dir = tempfile::tempdir().unwrap();
    let target = LauncherTarget::Steam {
        app_id: "730".into(),
        localconfig_vdf: dir.path().join("localconfig.vdf"),
    };
    let missing_proc = dir.path().join("nonexistent-proc");
    assert!(
        check_launcher_not_running_in_proc(&target, &missing_proc, 1000, true).is_err(),
        "missing /proc must fail closed instead of returning Ok(())"
    );

    let vdf = r#""UserLocalConfigStore"
{
"Software"
{
    "Valve"
    {
        "Steam"
        {
            "apps"
            {
                "730"
                {
                    "LaunchOptions"		"gsa-run %command%"
                }
                "570"
                {
                    "LaunchOptions"		"%command%"
                }
            }
        }
    }
}
}
"#;
    let vdf_path = dir.path().join("localconfig.vdf");
    std::fs::write(&vdf_path, vdf).unwrap();
    let map = gsa_run_enabled_for_steam_apps(&vdf_path, &["730", "570", "999"]).unwrap();
    assert_eq!(map.get("730"), Some(&true));
    assert_eq!(map.get("570"), Some(&false));
    assert_eq!(map.get("999"), Some(&false));
}

#[test]
fn vdf_cursor_decodes_escaped_multibyte_utf8_and_windows_paths() {
    let mut cursor = VdfCursor::new(r#""\é" "foo\日本語bar" "C:\foo\bar" "\n\r\t\\\"ok""#, 0);
    assert_eq!(
        cursor.next_token().unwrap().map(|t| match t {
            VdfToken::Word { value, .. } => value,
            _ => unreachable!(),
        }),
        Some("\\é".to_owned())
    );
    assert_eq!(
        cursor.next_token().unwrap().map(|t| match t {
            VdfToken::Word { value, .. } => value,
            _ => unreachable!(),
        }),
        Some("foo\\日本語bar".to_owned())
    );
    assert_eq!(
        cursor.next_token().unwrap().map(|t| match t {
            VdfToken::Word { value, .. } => value,
            _ => unreachable!(),
        }),
        Some(r"C:\foo\bar".to_owned())
    );
    assert_eq!(
        cursor.next_token().unwrap().map(|t| match t {
            VdfToken::Word { value, .. } => value,
            _ => unreachable!(),
        }),
        Some("\n\r\t\\\"ok".to_owned())
    );
    assert!(cursor.next_token().unwrap().is_none());

    // Roundtrip via escape_vdf_quoted + VdfCursor preserves \r, \n, \t, \\, \", and UTF-8.
    let original = "line1\r\n\t\"C:\\Games\\Café\"\n日本語";
    let quoted = escape_vdf_quoted(original);
    let mut roundtrip = VdfCursor::new(&quoted, 0);
    assert_eq!(
        roundtrip.next_token().unwrap().map(|t| match t {
            VdfToken::Word { value, .. } => value,
            _ => unreachable!(),
        }),
        Some(original.to_owned())
    );

    let mut unterminated = VdfCursor::new(r#""abc\"#, 0);
    assert!(unterminated.next_token().is_err());
}

#[test]
fn steam_bulk_patch_handles_shared_line_closing_braces_and_verifies_reader() {
    // Shared-line closing braces (`"100" { "Cloud" "1" } }`) must keep app-level
    // LaunchOptions insertion and sibling app block insertion at strictly distinct offsets.
    let shared_line = "\"UserLocalConfigStore\"\n{\n\t\"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"apps\"\n\t\t\t\t{\n\t\t\t\t\t\"100\" { \"Cloud\" \"1\" } }\n\t\t\t}\n\t\t}\n\t}\n}\n";
    let (patched_opt, updated, skipped) =
        patch_steam_localconfig_apps_bulk(shared_line, &["100", "200"], "gsa-run").unwrap();
    assert_eq!(updated, 2);
    assert_eq!(skipped, 0);
    let patched = patched_opt.unwrap();
    let parsed = adapters::parse_localconfig_launch_options(patched.as_bytes())
        .unwrap()
        .unwrap();
    assert!(has_gsa_run_in_command(
        parsed.get("100").unwrap().as_deref().unwrap()
    ));
    assert!(has_gsa_run_in_command(
        parsed.get("200").unwrap().as_deref().unwrap()
    ));

    // Duplicate LaunchOptions where the second key wins in the reader must fail verification
    // rather than silently succeeding when only the first duplicate was patched.
    let duplicate_vdf = "\"UserLocalConfigStore\"\n{\n\t\"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"apps\"\n\t\t\t\t{\n\t\t\t\t\t\"100\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"LaunchOptions\"\t\t\"%command%\"\n\t\t\t\t\t\t\"LaunchOptions\"\t\t\"MANGOHUD=1 %command%\"\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n}\n";
    let err = patch_steam_localconfig_apps_bulk(duplicate_vdf, &["100"], "gsa-run").unwrap_err();
    assert!(err.contains("did not enable gsa-run"));
}

#[test]
fn lutris_global_enable_clears_empty_game_prefix_override_and_detects_shadowing() {
    let dir = tempfile::tempdir().unwrap();
    let games_dir = dir.path().join("games");
    std::fs::create_dir_all(&games_dir).unwrap();
    let system_yaml = dir.path().join("system.yml");
    let game_yaml = games_dir.join("wow-123.yml");

    // Game YAML has an explicit empty `prefix_command: ''` that shadows system.yml in Lutris.
    std::fs::write(
        &game_yaml,
        "game:\n  exe: /games/WoW/Wow.exe\nsystem:\n  gpu: card1\n  prefix_command: ''\n",
    )
    .unwrap();
    let target = LauncherTarget::Lutris {
        game_yaml: game_yaml.clone(),
        system_yaml: system_yaml.clone(),
    };

    // Preview mentions clearing the empty per-game override.
    let preview = preview_enable_gsa_run(&target, LauncherWriteScope::Global);
    assert!(
        preview.contains("clear empty system.prefix_command override"),
        "{preview}"
    );

    // Enabling Global writes system.yml AND removes the blank prefix_command from game_yaml.
    let out = enable_gsa_run_with_command(&target, LauncherWriteScope::Global, "gsa-run").unwrap();
    assert!(!out.already_enabled);
    assert!(
        out.summary.contains("cleared this game's empty"),
        "{}",
        out.summary
    );
    let sys_saved = std::fs::read_to_string(&system_yaml).unwrap();
    assert!(sys_saved.contains("prefix_command: gsa-run"), "{sys_saved}");
    let game_saved = std::fs::read_to_string(&game_yaml).unwrap();
    assert!(!game_saved.contains("prefix_command"), "{game_saved}");
    assert!(game_saved.contains("gpu: card1"), "{game_saved}");
    assert_eq!(lutris_global_shadow(&target), None);

    // If a game YAML later has an empty override while system.yml already has gsa-run,
    // lutris_global_shadow detects it and re-enabling Global clears it.
    std::fs::write(
        &game_yaml,
        "game:\n  exe: /games/WoW/Wow.exe\nsystem:\n  gpu: card1\n  prefix_command: ''\n",
    )
    .unwrap();
    assert_eq!(
        lutris_global_shadow(&target),
        Some(LutrisGlobalShadow::EmptyGameOverride)
    );
    let out2 = enable_gsa_run_with_command(&target, LauncherWriteScope::Global, "gsa-run").unwrap();
    assert!(!out2.already_enabled);
    assert_eq!(lutris_global_shadow(&target), None);

    // Custom non-empty per-game prefix_command is preserved (not deleted) and reported as shadow.
    std::fs::write(
        &game_yaml,
        "game:\n  exe: /games/WoW/Wow.exe\nsystem:\n  prefix_command: mangohud\n",
    )
    .unwrap();
    assert_eq!(
        lutris_global_shadow(&target),
        Some(LutrisGlobalShadow::CustomGameOverride)
    );
    let preview_custom = preview_enable_gsa_run(&target, LauncherWriteScope::Global);
    assert!(
        preview_custom.contains("custom per-game Command prefix"),
        "{preview_custom}"
    );
    let out3 = enable_gsa_run_with_command(&target, LauncherWriteScope::Global, "gsa-run").unwrap();
    assert!(
        out3.summary.contains("custom Command prefix"),
        "{}",
        out3.summary
    );
    assert!(
        std::fs::read_to_string(&game_yaml)
            .unwrap()
            .contains("prefix_command: mangohud")
    );
}

#[test]
fn flatpak_bridge_flags_and_snap_running_launcher_detection() {
    assert_eq!(
        flatpak_gsa_run_bridge_len(&[
            "flatpak",
            "run",
            "--branch=stable",
            "--filesystem=home",
            "--command=gsa-run",
            "io.github.p1tcode.GameSetupAdvisor",
            "%command%",
        ]),
        Some(6)
    );
    assert!(has_gsa_run_in_command(
        "flatpak run --branch=stable --command=gsa-run io.github.p1tcode.GameSetupAdvisor %command%"
    ));

    let steam = LauncherTarget::Steam {
        localconfig_vdf: PathBuf::from(
            "/home/u/snap/steam/common/.local/share/Steam/userdata/1/config/localconfig.vdf",
        ),
        app_id: "1091500".into(),
    };
    assert!(matches_running_launcher(
        &steam,
        Some("snap-confine"),
        Some("snap-confine"),
        &[
            "/usr/lib/snapd/snap-confine".into(),
            "snap.steam.steam".into(),
            "/snap/steam/current/bin/steam".into(),
        ],
    ));
}
