//! End-to-end tests for the `gsa-run` launch wrapper binary.

use gamesetupadvisor::launch_profile::{
    GsaLaunchProfile, GsaLookupEntry, GsaProfileStore, GsaWrapper,
};
use std::{
    fs,
    os::unix::fs::symlink,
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
fn fails_closed_on_corrupt_disallowed_oversized_symlink_and_invalid_game_id() {
    let tmp = TempDir::new().unwrap();
    let launch_dir = tmp.path().join("gamesetupadvisor/launch");
    let games_dir = launch_dir.join("games");
    fs::create_dir_all(&games_dir).unwrap();

    let marker = tmp.path().join("executed");
    let touch_cmd = format!("touch {}", marker.display());

    // 1. Malformed JSON
    fs::write(launch_dir.join("global.json"), b"{bad json").unwrap();
    let out = run_gsa(
        tmp.path(),
        &["--global-only", "--", "/bin/sh", "-c", &touch_cmd],
        &[],
    );
    assert!(!out.status.success());
    assert!(
        !marker.exists(),
        "must not execute game on malformed profile"
    );
    fs::remove_file(launch_dir.join("global.json")).unwrap();

    // 2. Disallowed env key (LD_PRELOAD)
    fs::write(
        launch_dir.join("global.json"),
        br#"{"schema_version":1,"enabled":true,"env":{"LD_PRELOAD":"/tmp/evil.so"}}"#,
    )
    .unwrap();
    let out = run_gsa(
        tmp.path(),
        &["--global-only", "--", "/bin/sh", "-c", &touch_cmd],
        &[],
    );
    assert!(!out.status.success());
    assert!(!marker.exists(), "must not execute game on disallowed key");
    fs::remove_file(launch_dir.join("global.json")).unwrap();

    // 3. Oversized profile (> 64 KiB)
    let huge = vec![b' '; 70 * 1024];
    fs::write(launch_dir.join("global.json"), &huge).unwrap();
    let out = run_gsa(
        tmp.path(),
        &["--global-only", "--", "/bin/sh", "-c", &touch_cmd],
        &[],
    );
    assert!(!out.status.success());
    assert!(
        !marker.exists(),
        "must not execute game on oversized profile"
    );
    fs::remove_file(launch_dir.join("global.json")).unwrap();

    // 4. Symlinked game profile
    let decoy = tmp.path().join("decoy.json");
    fs::write(&decoy, br#"{"schema_version":1,"enabled":true}"#).unwrap();
    symlink(&decoy, games_dir.join("sym-game.json")).unwrap();
    let out = run_gsa(
        tmp.path(),
        &["--game", "sym-game", "--", "/bin/sh", "-c", &touch_cmd],
        &[],
    );
    assert!(!out.status.success());
    assert!(
        !marker.exists(),
        "must not execute game on symlinked profile"
    );

    // 5. Path traversal --game id
    let out = run_gsa(
        tmp.path(),
        &["--game", "../escape", "--", "/bin/sh", "-c", &touch_cmd],
        &[],
    );
    assert!(!out.status.success());
    assert!(
        !marker.exists(),
        "must not execute game on invalid profile id"
    );

    // 6. Corrupt index.json fails closed in auto-detect mode
    fs::write(launch_dir.join("index.json"), b"{corrupt").unwrap();
    let out = run_gsa(tmp.path(), &["/bin/sh", "-c", &touch_cmd], &[]);
    assert!(!out.status.success());
    assert!(
        !marker.exists(),
        "must not execute game on corrupt index.json"
    );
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
