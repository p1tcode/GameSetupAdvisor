//! End-to-end tests for the `gsa-run` launch wrapper binary.

use gsa_launch::launch_profile::{
    GsaLaunchProfile, GsaLookupEntry, GsaProfileStore, GsaWrapper, resolve_gsa_run_command_with,
};
use std::{
    ffi::OsStr,
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

const GSA_RUN: &str = env!("CARGO_BIN_EXE_gsa-run");

fn run_gsa(xdg: &Path, args: &[&str], extra_env: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(GSA_RUN);
    cmd.env("XDG_CONFIG_HOME", xdg)
        .env_remove("PROTON_USE_NTSYNC")
        .env_remove("PROTON_USE_PIPEWIRE")
        .env_remove("PROTON_ENABLE_WAYLAND")
        .env_remove("DXVK_HDR")
        .env_remove("MANGOHUD");
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    cmd.args(args);
    cmd.output().expect("spawn gsa-run")
}

#[test]
fn missing_profiles_launch_cleanly_and_preserve_exit_code() {
    let tmp = TempDir::new().unwrap();

    let ok = run_gsa(
        tmp.path(),
        &[
            "--game",
            "steam-native-123-abcd",
            "--",
            "/bin/sh",
            "-c",
            "printf ok",
        ],
        &[],
    );
    assert!(
        ok.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&ok.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&ok.stdout), "ok");

    let fail = run_gsa(
        tmp.path(),
        &[
            "--game",
            "steam-native-123-abcd",
            "--",
            "/bin/sh",
            "-c",
            "exit 42",
        ],
        &[],
    );
    assert_eq!(fail.status.code(), Some(42));
}

#[test]
fn cascades_global_per_game_override_and_unset_over_outer_env() {
    let tmp = TempDir::new().unwrap();
    let store = GsaProfileStore::with_root(tmp.path().join("gamesetupadvisor/launch"));

    let mut global = GsaLaunchProfile::new_empty();
    global.env.insert("PROTON_USE_NTSYNC".into(), "1".into());
    global.env.insert("PROTON_USE_PIPEWIRE".into(), "1".into());
    global
        .env
        .insert("PROTON_ENABLE_WAYLAND".into(), "1".into());
    store.save_global(&global).unwrap();

    let mut per_game = GsaLaunchProfile::new_empty();
    per_game.env.insert("PROTON_USE_NTSYNC".into(), "0".into());
    per_game.env.insert("DXVK_HDR".into(), "1".into());
    per_game.unset.insert("PROTON_ENABLE_WAYLAND".into());
    per_game.unset.insert("MANGOHUD".into());
    store.save_game("steam-native-123-abcd", &per_game).unwrap();

    // Simulate outer GOverlay/launcher setting MANGOHUD=1 and PROTON_ENABLE_WAYLAND=1.
    let out = run_gsa(
        tmp.path(),
        &[
            "--game",
            "steam-native-123-abcd",
            "--",
            "/bin/sh",
            "-c",
            "printf '%s|%s|%s|%s|%s' \"${PROTON_USE_NTSYNC:-UNSET}\" \"${PROTON_USE_PIPEWIRE:-UNSET}\" \"${PROTON_ENABLE_WAYLAND:-UNSET}\" \"${DXVK_HDR:-UNSET}\" \"${MANGOHUD:-UNSET}\"",
        ],
        &[("MANGOHUD", "1"), ("PROTON_ENABLE_WAYLAND", "1")],
    );
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "0|1|UNSET|1|UNSET");
}

#[test]
fn dry_run_prints_resolved_profile_without_executing_command() {
    let tmp = TempDir::new().unwrap();
    let store = GsaProfileStore::with_root(tmp.path().join("gamesetupadvisor/launch"));

    let mut global = GsaLaunchProfile::new_empty();
    global.env.insert("PROTON_USE_NTSYNC".into(), "1".into());
    global.wrappers.push(GsaWrapper::GamePerformance);
    store.save_global(&global).unwrap();

    let marker = tmp.path().join("should_not_exist");
    let out = run_gsa(
        tmp.path(),
        &[
            "--dry-run",
            "--global-only",
            "--",
            "/bin/sh",
            "-c",
            &format!("touch {}", marker.display()),
        ],
        &[],
    );
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!marker.exists(), "--dry-run must not execute the command");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("PROTON_USE_NTSYNC=1"), "stdout:\n{stdout}");
    assert!(stdout.contains("game-performance"), "stdout:\n{stdout}");
}

#[test]
fn fails_open_by_default_and_fails_closed_with_strict_or_dry_run() {
    let tmp = TempDir::new().unwrap();
    let launch_dir = tmp.path().join("gamesetupadvisor/launch");
    let games_dir = launch_dir.join("games");
    fs::create_dir_all(&games_dir).unwrap();

    let marker = tmp.path().join("executed");
    let touch_cmd = format!("touch {}", marker.display());

    // 1. Malformed JSON: --strict and --dry-run fail closed; default fails open & warns.
    fs::write(launch_dir.join("global.json"), b"{bad json").unwrap();
    for flag in ["--strict", "--dry-run"] {
        let out = run_gsa(
            tmp.path(),
            &[flag, "--global-only", "--", "/bin/sh", "-c", &touch_cmd],
            &[],
        );
        assert!(!out.status.success(), "{flag} must fail closed");
        assert!(
            !marker.exists(),
            "{flag} must not execute game on malformed profile"
        );
    }
    let open = run_gsa(
        tmp.path(),
        &["--global-only", "--", "/bin/sh", "-c", "printf ran"],
        &[],
    );
    assert!(open.status.success());
    assert_eq!(String::from_utf8_lossy(&open.stdout), "ran");
    assert!(String::from_utf8_lossy(&open.stderr).contains("warning"));
    fs::remove_file(launch_dir.join("global.json")).unwrap();

    // 2. Disallowed env key (LD_PRELOAD): --strict fails closed; default skips layer & warns.
    fs::write(
        launch_dir.join("global.json"),
        br#"{"schema_version":1,"enabled":true,"env":{"LD_PRELOAD":"/tmp/evil.so"}}"#,
    )
    .unwrap();
    let strict_out = run_gsa(
        tmp.path(),
        &[
            "--strict",
            "--global-only",
            "--",
            "/bin/sh",
            "-c",
            &touch_cmd,
        ],
        &[],
    );
    assert!(!strict_out.status.success());
    assert!(
        !marker.exists(),
        "--strict must not execute game on disallowed key"
    );
    let open = run_gsa(
        tmp.path(),
        &[
            "--global-only",
            "--",
            "/bin/sh",
            "-c",
            "printf '%s' \"${LD_PRELOAD:-CLEAN}\"",
        ],
        &[],
    );
    assert!(open.status.success());
    assert_eq!(String::from_utf8_lossy(&open.stdout), "CLEAN");
    assert!(String::from_utf8_lossy(&open.stderr).contains("warning"));
    fs::remove_file(launch_dir.join("global.json")).unwrap();

    // 3. Oversized profile (> 64 KiB): --strict fails closed; default fails open & warns.
    let huge = vec![b' '; 70 * 1024];
    fs::write(launch_dir.join("global.json"), &huge).unwrap();
    let strict_out = run_gsa(
        tmp.path(),
        &[
            "--strict",
            "--global-only",
            "--",
            "/bin/sh",
            "-c",
            &touch_cmd,
        ],
        &[],
    );
    assert!(!strict_out.status.success());
    assert!(
        !marker.exists(),
        "--strict must not execute game on oversized profile"
    );
    let open = run_gsa(
        tmp.path(),
        &["--global-only", "--", "/bin/sh", "-c", "printf ran"],
        &[],
    );
    assert!(open.status.success());
    assert_eq!(String::from_utf8_lossy(&open.stdout), "ran");
    assert!(String::from_utf8_lossy(&open.stderr).contains("warning"));
    fs::remove_file(launch_dir.join("global.json")).unwrap();

    // 4. Symlinked game profile: --strict fails closed; default skips symlinked layer without following it.
    let decoy = tmp.path().join("decoy.json");
    fs::write(
        &decoy,
        br#"{"schema_version":1,"enabled":true,"env":{"PROTON_USE_NTSYNC":"1"}}"#,
    )
    .unwrap();
    symlink(&decoy, games_dir.join("sym-game.json")).unwrap();
    let strict_out = run_gsa(
        tmp.path(),
        &[
            "--strict", "--game", "sym-game", "--", "/bin/sh", "-c", &touch_cmd,
        ],
        &[],
    );
    assert!(!strict_out.status.success());
    assert!(
        !marker.exists(),
        "--strict must not execute game on symlinked profile"
    );
    let open = run_gsa(
        tmp.path(),
        &[
            "--game",
            "sym-game",
            "--",
            "/bin/sh",
            "-c",
            "printf '%s' \"${PROTON_USE_NTSYNC:-UNSET}\"",
        ],
        &[],
    );
    assert!(open.status.success());
    assert_eq!(String::from_utf8_lossy(&open.stdout), "UNSET");
    assert!(String::from_utf8_lossy(&open.stderr).contains("warning"));

    // 5. Path traversal --game id in CLI arguments still fails closed (exit 2).
    let out = run_gsa(
        tmp.path(),
        &["--game", "../escape", "--", "/bin/sh", "-c", &touch_cmd],
        &[],
    );
    assert_eq!(out.status.code(), Some(2));
    assert!(
        !marker.exists(),
        "must not execute game on invalid profile id"
    );

    // 6. Corrupt index.json: --strict fails closed; default fails open to global fallback.
    fs::write(launch_dir.join("index.json"), b"{corrupt").unwrap();
    let strict_out = run_gsa(
        tmp.path(),
        &["--strict", "--", "/bin/sh", "-c", &touch_cmd],
        &[],
    );
    assert!(!strict_out.status.success());
    assert!(
        !marker.exists(),
        "--strict must not execute game on corrupt index.json"
    );
    let open = run_gsa(tmp.path(), &["/bin/sh", "-c", "printf ran"], &[]);
    assert!(open.status.success());
    assert_eq!(String::from_utf8_lossy(&open.stdout), "ran");
    assert!(String::from_utf8_lossy(&open.stderr).contains("warning"));
}

#[test]
fn version_skew_unknown_fields_corrupt_game_layer_fallback_and_gsa_disable_bypass() {
    let tmp = TempDir::new().unwrap();
    let launch_dir = tmp.path().join("gamesetupadvisor/launch");
    let games_dir = launch_dir.join("games");
    fs::create_dir_all(&games_dir).unwrap();

    // Unknown additive fields on global.json are tolerated in default launch mode,
    // while corrupt per-game layer is skipped without dropping valid global overrides.
    fs::write(
        launch_dir.join("global.json"),
        br#"{"schema_version":1,"enabled":true,"future_field":"v2","env":{"PROTON_USE_NTSYNC":"1"}}"#,
    )
    .unwrap();
    fs::write(games_dir.join("demo-game.json"), b"{corrupt json").unwrap();

    let out = run_gsa(
        tmp.path(),
        &[
            "--game",
            "demo-game",
            "--",
            "/bin/sh",
            "-c",
            "printf '%s' \"${PROTON_USE_NTSYNC:-UNSET}\"",
        ],
        &[],
    );
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "1");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("future_field"), "stderr:\n{stderr}");
    assert!(stderr.contains("demo-game.json"), "stderr:\n{stderr}");

    // --strict rejects unknown fields.
    let strict_out = run_gsa(
        tmp.path(),
        &[
            "--strict",
            "--global-only",
            "--",
            "/bin/sh",
            "-c",
            "printf should_not_run",
        ],
        &[],
    );
    assert!(!strict_out.status.success());
    assert!(strict_out.stdout.is_empty());

    // GSA_DISABLE=1 bypasses all profiles and executes target directly.
    let disabled = run_gsa(
        tmp.path(),
        &[
            "--global-only",
            "--",
            "/bin/sh",
            "-c",
            "printf '%s' \"${PROTON_USE_NTSYNC:-UNSET}\"",
        ],
        &[("GSA_DISABLE", "1")],
    );
    assert!(disabled.status.success());
    assert_eq!(String::from_utf8_lossy(&disabled.stdout), "UNSET");
    assert!(String::from_utf8_lossy(&disabled.stderr).contains("GSA_DISABLE=1"));
}

#[test]
fn auto_detect_resolves_steam_heroic_and_global_fallback_without_game_flag() {
    let tmp = TempDir::new().unwrap();
    let store = GsaProfileStore::with_root(tmp.path().join("gamesetupadvisor/launch"));

    let mut global = GsaLaunchProfile::new_empty();
    global.env.insert("PROTON_USE_NTSYNC".into(), "1".into());
    global.env.insert("PROTON_USE_PIPEWIRE".into(), "1".into());
    store.save_global(&global).unwrap();

    let mut steam_game = GsaLaunchProfile::new_empty();
    steam_game.env.insert("DXVK_HDR".into(), "1".into());
    steam_game.unset.insert("PROTON_USE_PIPEWIRE".into());
    store
        .save_game("steam-native-2183900-aaaa", &steam_game)
        .unwrap();
    store
        .upsert_index_entry(
            "steam-native-2183900-aaaa",
            &GsaLookupEntry {
                launcher: "steam".into(),
                local_id: "2183900".into(),
                install_dir: "/games/Shared".into(),
                executable: None,
                prefix_dir: None,
            },
        )
        .unwrap();

    let mut heroic_game = GsaLaunchProfile::new_empty();
    heroic_game
        .env
        .insert("PROTON_USE_NTSYNC".into(), "0".into());
    store.save_game("heroic-native-bbbb", &heroic_game).unwrap();
    store
        .upsert_index_entry(
            "heroic-native-bbbb",
            &GsaLookupEntry {
                launcher: "heroic".into(),
                local_id: "Sugar".into(),
                install_dir: "/games/Shared".into(),
                executable: None,
                prefix_dir: None,
            },
        )
        .unwrap();

    // Bare `gsa-run <cmd>` with SteamAppId=2183900 picks up steam per-game override + global
    let out_steam = run_gsa(
        tmp.path(),
        &[
            "/bin/sh",
            "-c",
            "printf '%s|%s|%s' \"${PROTON_USE_NTSYNC:-UNSET}\" \"${PROTON_USE_PIPEWIRE:-UNSET}\" \"${DXVK_HDR:-UNSET}\"",
        ],
        &[("SteamAppId", "2183900")],
    );
    assert!(
        out_steam.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out_steam.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out_steam.stdout), "1|UNSET|1");

    // Bare `gsa-run <cmd>` with HEROIC_APP_NAME=Sugar picks up heroic per-game override
    let out_heroic = run_gsa(
        tmp.path(),
        &[
            "/bin/sh",
            "-c",
            "printf '%s|%s|%s' \"${PROTON_USE_NTSYNC:-UNSET}\" \"${PROTON_USE_PIPEWIRE:-UNSET}\" \"${DXVK_HDR:-UNSET}\"",
        ],
        &[("HEROIC_APP_NAME", "Sugar")],
    );
    assert!(
        out_heroic.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out_heroic.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out_heroic.stdout), "0|1|UNSET");

    // Bare `gsa-run <cmd>` for an unindexed game cleanly applies global.json alone
    let out_global = run_gsa(
        tmp.path(),
        &[
            "/bin/sh",
            "-c",
            "printf '%s|%s|%s' \"${PROTON_USE_NTSYNC:-UNSET}\" \"${PROTON_USE_PIPEWIRE:-UNSET}\" \"${DXVK_HDR:-UNSET}\"",
        ],
        &[("SteamAppId", "9999999")],
    );
    assert!(
        out_global.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out_global.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out_global.stdout), "1|1|UNSET");
}

#[test]
fn help_version_missing_command_and_passthrough_flags() {
    let tmp = TempDir::new().unwrap();

    for flag in ["--help", "-h"] {
        let out = run_gsa(tmp.path(), &[flag], &[]);
        assert!(out.status.success(), "{flag} failed");
        assert!(out.stderr.is_empty(), "{flag} wrote stderr");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains("Usage: gsa-run"), "stdout:\n{stdout}");
        assert!(
            stdout.contains("$XDG_CONFIG_HOME/gamesetupadvisor/launch/"),
            "stdout:\n{stdout}"
        );
        assert!(stdout.contains("--dry-run"), "stdout:\n{stdout}");
    }

    for flag in ["--version", "-V"] {
        let out = run_gsa(tmp.path(), &[flag], &[]);
        assert!(out.status.success(), "{flag} failed");
        assert!(out.stderr.is_empty(), "{flag} wrote stderr");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            stdout.starts_with("gsa-run "),
            "unexpected version stdout: {stdout}"
        );
    }

    for bad_args in [&[][..], &["--global-only"][..]] {
        let out = run_gsa(tmp.path(), bad_args, &[]);
        assert_eq!(out.status.code(), Some(2));
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("--help"), "stderr:\n{stderr}");
        assert!(stderr.contains("--dry-run"), "stderr:\n{stderr}");
    }

    // Flags after `--` or after the command token must pass through untouched to the game.
    for args in [
        &[
            "--",
            "/bin/sh",
            "-c",
            "printf '%s|%s' \"$1\" \"$2\"",
            "sh",
            "--help",
            "--version",
        ][..],
        &[
            "/bin/sh",
            "-c",
            "printf '%s|%s' \"$1\" \"$2\"",
            "sh",
            "--help",
            "--version",
        ][..],
    ] {
        let out = run_gsa(tmp.path(), args, &[]);
        assert!(
            out.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&out.stdout), "--help|--version");
    }
}

#[test]
fn resolves_symlinked_wrappers_on_path_and_gsa_run_command_portability() {
    let tmp = TempDir::new().unwrap();
    let store = GsaProfileStore::with_root(tmp.path().join("gamesetupadvisor/launch"));

    let mut global = GsaLaunchProfile::new_empty();
    global.wrappers.push(GsaWrapper::GamePerformance);
    global.wrappers.push(GsaWrapper::Gamemode);
    store.save_global(&global).unwrap();

    let path_bin = tmp.path().join("path-bin");
    let nix_store = tmp.path().join("nix/store/gp/bin");
    fs::create_dir_all(&path_bin).unwrap();
    fs::create_dir_all(&nix_store).unwrap();

    // Symlinked wrapper on $PATH works (NixOS / Linuxbrew / Guix style).
    let gp_real = nix_store.join("game-performance");
    fs::write(&gp_real, b"#!/bin/sh\nprintf 'gp:'\nexec \"$@\"\n").unwrap();
    fs::set_permissions(&gp_real, fs::Permissions::from_mode(0o755)).unwrap();
    symlink(&gp_real, path_bin.join("game-performance")).unwrap();

    // Non-executable file on $PATH is rejected safely and skipped.
    let gm_bad = path_bin.join("gamemoderun");
    fs::write(&gm_bad, b"not executable").unwrap();
    fs::set_permissions(&gm_bad, fs::Permissions::from_mode(0o644)).unwrap();

    let path_env = format!("{}:/bin:/usr/bin", path_bin.display());
    let out = run_gsa(
        tmp.path(),
        &["--global-only", "--", "/bin/sh", "-c", "printf 'game'"],
        &[("PATH", &path_env)],
    );
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "gp:game");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("gamemoderun"), "stderr:\n{stderr}");

    // Verify `resolve_gsa_run_command_with` across sibling target/debug, ~/.local/bin, and $PATH.
    let gsa_exe_dir = Path::new(GSA_RUN).parent().unwrap();
    let fake_home = tmp.path().join("home");
    fs::create_dir_all(&fake_home).unwrap();
    assert_eq!(
        resolve_gsa_run_command_with(Some(OsStr::new("")), Some(&fake_home), Some(gsa_exe_dir)),
        GSA_RUN
    );

    let local_bin = fake_home.join(".local/bin");
    fs::create_dir_all(&local_bin).unwrap();
    let local_gsa = local_bin.join("gsa-run");
    symlink(GSA_RUN, &local_gsa).unwrap();
    assert_eq!(
        resolve_gsa_run_command_with(Some(OsStr::new("")), Some(&fake_home), Some(gsa_exe_dir)),
        local_gsa.to_string_lossy()
    );

    let path_gsa = path_bin.join("gsa-run");
    symlink(GSA_RUN, &path_gsa).unwrap();
    assert_eq!(
        resolve_gsa_run_command_with(
            Some(path_bin.as_os_str()),
            Some(&fake_home),
            Some(gsa_exe_dir)
        ),
        path_gsa.to_string_lossy()
    );
}

#[test]
fn gsa_config_dir_overrides_xdg_config_home_for_flatpak_bridge() {
    let tmp = TempDir::new().unwrap();
    let xdg = tmp.path().join("sandbox_xdg");
    let host_cfg_dir = tmp.path().join("host_home/.config/gamesetupadvisor");
    fs::create_dir_all(&xdg).unwrap();
    let store = GsaProfileStore::with_root(host_cfg_dir.join("launch"));
    let mut global = GsaLaunchProfile::new_empty();
    global.env.insert("PROTON_USE_NTSYNC".into(), "1".into());
    store.save_global(&global).unwrap();

    // 1. GSA_CONFIG_DIR pointing to host ~/.config/gamesetupadvisor overrides XDG_CONFIG_HOME.
    let out = run_gsa(
        &xdg,
        &[
            "--global-only",
            "--",
            "/bin/sh",
            "-c",
            "printf '%s' \"${PROTON_USE_NTSYNC:-UNSET}\"",
        ],
        &[("GSA_CONFIG_DIR", host_cfg_dir.to_str().unwrap())],
    );
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "1");

    // 2. GSA_CONFIG_DIR pointing directly to .../launch also works.
    let launch_dir = host_cfg_dir.join("launch");
    let out_direct = run_gsa(
        &xdg,
        &[
            "--global-only",
            "--",
            "/bin/sh",
            "-c",
            "printf '%s' \"${PROTON_USE_NTSYNC:-UNSET}\"",
        ],
        &[("GSA_CONFIG_DIR", launch_dir.to_str().unwrap())],
    );
    assert!(out_direct.status.success());
    assert_eq!(String::from_utf8_lossy(&out_direct.stdout), "1");

    // 3. Relative GSA_CONFIG_DIR fails closed under --strict.
    let bad = run_gsa(
        &xdg,
        &["--strict", "--global-only", "--", "/bin/true"],
        &[("GSA_CONFIG_DIR", "relative/path")],
    );
    assert!(!bad.status.success());
}

#[test]
fn custom_env_rejects_vulkan_mesa_loader_paths_and_gsa_config_dir() {
    let tmp = TempDir::new().unwrap();
    let launch_dir = tmp.path().join("gamesetupadvisor/launch");
    fs::create_dir_all(&launch_dir).unwrap();
    let marker = tmp.path().join("executed");
    let touch_cmd = format!("touch {}", marker.display());

    for (key, probe_key) in [
        ("VK_LAYER_PATH", "VK_LAYER_PATH"),
        ("GSA_CONFIG_DIR", "GSA_CONFIG_DIR"),
        ("vk_icd_filenames", "vk_icd_filenames"),
        ("LIBGL_DRIVERS_PATH", "LIBGL_DRIVERS_PATH"),
    ] {
        let profile_json = format!(
            r#"{{"schema_version":1,"enabled":true,"custom_env":{{"{key}":"/tmp/evil"}}}}"#
        );
        fs::write(launch_dir.join("global.json"), profile_json.as_bytes()).unwrap();

        // --strict and --dry-run fail closed without executing target.
        for flag in ["--strict", "--dry-run"] {
            let out = run_gsa(
                tmp.path(),
                &[flag, "--global-only", "--", "/bin/sh", "-c", &touch_cmd],
                &[],
            );
            assert!(
                !out.status.success(),
                "{flag} must fail closed for custom_env {key}"
            );
            assert!(
                !marker.exists(),
                "{flag} must not execute target for custom_env {key}"
            );
        }

        // Default fail-open skips the rejected layer, warns, and never passes the key to child.
        let probe_cmd = format!("printf '%s' \"${{{probe_key}:-CLEAN}}\"");
        let open = run_gsa(
            tmp.path(),
            &["--global-only", "--", "/bin/sh", "-c", &probe_cmd],
            &[],
        );
        assert!(open.status.success());
        assert_eq!(String::from_utf8_lossy(&open.stdout), "CLEAN");
        let stderr = String::from_utf8_lossy(&open.stderr);
        assert!(
            stderr.contains("warning") && stderr.contains(key),
            "stderr should warn about {key}:\n{stderr}"
        );
    }
}

#[test]
fn custom_env_only_profile_logs_custom_env_summary_instead_of_no_active_overrides() {
    let tmp = TempDir::new().unwrap();
    let store = GsaProfileStore::with_root(tmp.path().join("gamesetupadvisor/launch"));

    let mut global = GsaLaunchProfile::new_empty();
    global
        .set_custom_env("UE_CUSTOM_FLAG", "custom-value-123")
        .unwrap();
    store.save_global(&global).unwrap();

    let out = run_gsa(
        tmp.path(),
        &[
            "--global-only",
            "--",
            "/bin/sh",
            "-c",
            "printf '%s' \"${UE_CUSTOM_FLAG:-UNSET}\"",
        ],
        &[],
    );
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "custom-value-123");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("1 custom env var (UE_CUSTOM_FLAG)"),
        "stderr:\n{stderr}"
    );
    assert!(
        !stderr.contains("no active overrides"),
        "stderr must not report no active overrides:\n{stderr}"
    );
    assert!(
        !stderr.contains("custom-value-123"),
        "stderr summary must not leak custom_env value:\n{stderr}"
    );
}
