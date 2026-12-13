//! Gate 2 empirical challenger probes & regression tests for R1 and R2.
mod e2e_common;

use e2e_common::*;
use gamesetupadvisor::{
    collection::{AutomaticReport, ModArtifactKind, protonfixes::parse_protonfix_script},
    network::{
        CurlTransport, HttpTransport, MAX_REMOTE_BYTES, MockTransport, NetworkError,
        NetworkPreferences, ProtonDbResult, UpstreamProtonfixResult,
        load_preferences_from_config_dir, lookup_online, protondb_summary_url,
        save_preferences_to_config_dir, upstream_protonfix_fallback_url,
        upstream_protonfix_steam_url,
    },
    remediation::{
        RemediationAction, RemediationError, inspect_remediation_state, remediate,
        remediate_with_test_guard,
    },
    workspace::build_links,
};
use serde_json::Value;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    process::Command,
    sync::mpsc,
    time::Duration,
};

fn discover_key_for_prefix(sb: &Sandbox, prefix: &str) -> String {
    let out = sb.run(BIN_ALIAS, &["discover", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr_str(&out));
    let val = parse_json(&out);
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
    assert_eq!(out.status.code(), Some(3), "{}", stderr_str(&out));
    Some(val)
}

#[test]
fn r1_mixed_case_filenames_nested_unreal_subdir_and_case_preserving_remediation() {
    let sb = Sandbox::new();
    let steam_root = sb.data_home().join("Steam");
    let game_dir = create_steam_game(
        &steam_root,
        900_300_001,
        "MixedCase Unreal AC",
        "MixedCaseUnrealAc",
        "%command%",
        None,
    );
    let bin_dir = game_dir.join("Game/Binaries/Win64");
    write_file(
        &bin_dir.join("Game-Win64-Shipping.exe"),
        build_pe_fixture(
            64,
            "d3d12.dll",
            "D3D12CreateDevice",
            "vkGetInstanceProcAddr",
        ),
    );
    write_file(&game_dir.join("EasyAntiCheat/EasyAntiCheat_x64.dll"), b"MZ");
    write_file(&bin_dir.join("DXGI.DLL"), b"mixed-dxgi");
    write_file(&bin_dir.join("OptiScaler.INI"), b"[OptiScaler]");
    write_file(&bin_dir.join("Plugins/MyMod.ASI"), b"mixed-asi");
    write_file(&bin_dir.join("ReShade64.DLL"), b"mixed-reshade");

    let key = discover_key_for_prefix(&sb, "steam-native-900300001-");
    let Some(report_val) = run_analyze_json(&sb, &key) else {
        return;
    };
    let report: AutomaticReport = serde_json::from_value(report_val).unwrap();
    let hygiene = report
        .inspection
        .mod_hygiene
        .expect("expected mixed-case mod_hygiene");
    assert!(hygiene.conflict_detected);
    let paths: Vec<(&str, ModArtifactKind)> = hygiene
        .artifacts
        .iter()
        .map(|a| (a.relative_path.as_str(), a.kind))
        .collect();
    assert!(paths.contains(&("Game/Binaries/Win64/DXGI.DLL", ModArtifactKind::ProxyDll)));
    assert!(paths.contains(&(
        "Game/Binaries/Win64/OptiScaler.INI",
        ModArtifactKind::OptiScaler
    )));
    assert!(paths.contains(&(
        "Game/Binaries/Win64/Plugins/MyMod.ASI",
        ModArtifactKind::AsiInjector
    )));
    assert!(paths.contains(&(
        "Game/Binaries/Win64/ReShade64.DLL",
        ModArtifactKind::ReShade
    )));

    // Live remediate fails closed on HostVisibility in containers, or succeeds on live hosts.
    let live_probe = remediate(
        &game_dir,
        None,
        RemediationAction::Disable,
        Some(&["Game/Binaries/Win64/DXGI.DLL".into()]),
        true,
    );
    if matches!(live_probe, Err(RemediationError::GuardBlocked(_))) {
        assert!(!require_live_host());
    } else {
        live_probe.unwrap();
    }

    // Multiple disables on DXGI.DLL -> .disabled, then .disabled.1; restore restores only DXGI.DLL
    let dis1 = remediate_with_test_guard(
        &game_dir,
        None,
        RemediationAction::Disable,
        Some(&["Game/Binaries/Win64/DXGI.DLL".into()]),
        false,
    )
    .unwrap();
    assert_eq!(
        dis1.processed[0].destination_path.as_deref(),
        Some("Game/Binaries/Win64/DXGI.DLL.disabled")
    );
    write_file(&bin_dir.join("DXGI.DLL"), b"second-dxgi");
    let dis2 = remediate_with_test_guard(
        &game_dir,
        None,
        RemediationAction::Disable,
        Some(&["Game/Binaries/Win64/DXGI.DLL".into()]),
        false,
    )
    .unwrap();
    assert_eq!(
        dis2.processed[0].destination_path.as_deref(),
        Some("Game/Binaries/Win64/DXGI.DLL.disabled.1")
    );

    // Quarantine remaining items, verify clean re-assessment, then restore.
    let q = remediate_with_test_guard(&game_dir, None, RemediationAction::Quarantine, None, false)
        .unwrap();
    assert_eq!(q.processed.len(), 3);
    if let Some(clean) = run_analyze_json(&sb, &key) {
        assert!(clean.get("mod_hygiene").is_none());
    }

    let restored =
        remediate_with_test_guard(&game_dir, None, RemediationAction::Restore, None, false)
            .unwrap();
    // DXGI.DLL restored from .disabled; .disabled.1 skipped due to collision; 3 quarantined restored.
    assert_eq!(restored.processed.len(), 4);
    assert_eq!(restored.skipped.len(), 1);
    assert_eq!(fs::read(bin_dir.join("DXGI.DLL")).unwrap(), b"mixed-dxgi");
    assert!(bin_dir.join("DXGI.DLL.disabled.1").is_file());
    assert!(bin_dir.join("OptiScaler.INI").is_file());
    assert!(bin_dir.join("Plugins/MyMod.ASI").is_file());
    assert!(bin_dir.join("ReShade64.DLL").is_file());
}

#[test]
fn r1_symlink_traversal_nul_and_dangling_restore_collision_hazards() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("secret.txt"), b"secret").unwrap();

    fs::create_dir_all(root.join("EasyAntiCheat")).unwrap();
    fs::write(root.join("Game.exe"), b"MZ").unwrap();
    fs::write(root.join("dxgi.dll"), b"proxy").unwrap();

    // Symlinked file & symlinked plugins dir
    symlink("/etc/passwd", root.join("d3d12.dll")).unwrap();
    symlink(outside.path(), root.join("plugins")).unwrap();
    fs::write(outside.path().join("evil.asi"), b"asi").unwrap();

    // Traversal, absolute, NUL, and symlink targets must all be rejected.
    for bad in [
        "../outside.dll",
        "a/../../outside.dll",
        "/etc/passwd",
        "dxgi\0.dll",
        "./dxgi.dll",
        ".gsa-quarantine/dxgi.dll",
        "d3d12.dll",
        "plugins/evil.asi",
    ] {
        assert!(
            matches!(
                remediate_with_test_guard(
                    root,
                    None,
                    RemediationAction::Disable,
                    Some(&[bad.into()]),
                    false
                ),
                Err(RemediationError::InvalidPath(_))
            ),
            "expected InvalidPath for disable `{bad}`"
        );
        assert!(
            matches!(
                remediate_with_test_guard(
                    root,
                    None,
                    RemediationAction::Quarantine,
                    Some(&[bad.into()]),
                    false
                ),
                Err(RemediationError::InvalidPath(_))
            ),
            "expected InvalidPath for quarantine `{bad}`"
        );
    }

    // Quarantine dxgi.dll legitimately, then test symlink collision at restore destination
    // (including a dangling symlink).
    let q = remediate_with_test_guard(
        root,
        None,
        RemediationAction::Quarantine,
        Some(&["dxgi.dll".into()]),
        false,
    )
    .unwrap();
    assert_eq!(q.processed.len(), 1);
    symlink(outside.path().join("nonexistent"), root.join("dxgi.dll")).unwrap();
    let res =
        remediate_with_test_guard(root, None, RemediationAction::Restore, None, false).unwrap();
    assert!(res.processed.is_empty());
    assert_eq!(res.skipped.len(), 1);
    assert!(
        fs::symlink_metadata(root.join("dxgi.dll"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(!outside.path().join("nonexistent").exists());

    // Symlinked .gsa-quarantine directory must be rejected.
    let tmp2 = tempfile::tempdir().unwrap();
    let root2 = tmp2.path();
    fs::write(root2.join("Game.exe"), b"MZ").unwrap();
    fs::write(root2.join("dxgi.dll"), b"proxy").unwrap();
    symlink(outside.path(), root2.join(".gsa-quarantine")).unwrap();
    assert!(matches!(
        remediate_with_test_guard(
            root2,
            None,
            RemediationAction::Quarantine,
            Some(&["dxgi.dll".into()]),
            false
        ),
        Err(RemediationError::InvalidPath(_))
    ));
    assert!(matches!(
        remediate_with_test_guard(root2, None, RemediationAction::Restore, None, false),
        Err(RemediationError::InvalidPath(_))
    ));
}

#[test]
fn r1_bug_disable_with_reshade_shaders_in_target_list_fails_and_partially_mutates() {
    let sb = Sandbox::new();
    let steam_root = sb.data_home().join("Steam");
    let game_dir = create_steam_game(
        &steam_root,
        900_300_002,
        "ReShade Disable Bug",
        "ReshadeDisableBug",
        "%command%",
        None,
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
    write_file(&game_dir.join("EasyAntiCheat/Settings.json"), b"{}");
    write_file(&game_dir.join("ReShade.ini"), b"[GENERAL]");
    write_file(&game_dir.join("reshade-shaders/fx.fx"), b"fx");
    write_file(&game_dir.join("winmm.dll"), b"proxy");

    let key = discover_key_for_prefix(&sb, "steam-native-900300002-");
    let files: Vec<String> = if let Some(report_val) = run_analyze_json(&sb, &key) {
        let report: AutomaticReport = serde_json::from_value(report_val).unwrap();
        report
            .inspection
            .mod_hygiene
            .expect("expected mod_hygiene")
            .artifacts
            .into_iter()
            .map(|a| a.relative_path)
            .collect()
    } else {
        vec![
            "ReShade.ini".into(),
            "reshade-shaders".into(),
            "winmm.dll".into(),
        ]
    };

    // Exact call made by Desktop UI (`build_mod_hygiene_card` in workspace_view.rs:2633-2709 ->
    // WorkspaceService::remediate_mods(..., RemediationAction::Disable, Some(files))).
    let outcome = remediate_with_test_guard(
        &game_dir,
        None,
        RemediationAction::Disable,
        Some(&files),
        false,
    )
    .expect(
        "Disable with detected artifacts list must skip reshade-shaders instead of failing partway",
    );
    assert!(
        outcome
            .processed
            .iter()
            .any(|p| p.relative_path == "winmm.dll"),
        "all regular files including winmm.dll (after reshade-shaders alphabetically) must be disabled: {outcome:?}"
    );
    assert!(
        outcome
            .skipped
            .iter()
            .any(|s| s.contains("reshade-shaders")),
        "reshade-shaders should be reported in skipped: {outcome:?}"
    );

    // Pre-validation must ensure neither ReShade.ini nor winmm.dll is renamed if a later target is invalid.
    let tmp_pre = tempfile::tempdir().unwrap();
    let root_pre = tmp_pre.path();
    fs::write(root_pre.join("Game.exe"), b"MZ").unwrap();
    fs::write(root_pre.join("ReShade.ini"), b"[GENERAL]").unwrap();
    fs::create_dir_all(root_pre.join("reshade-shaders")).unwrap();
    symlink("/etc/passwd", root_pre.join("evil.dll")).unwrap();
    assert!(matches!(
        remediate_with_test_guard(
            root_pre,
            None,
            RemediationAction::Disable,
            Some(&[
                "ReShade.ini".into(),
                "reshade-shaders".into(),
                "evil.dll".into()
            ]),
            false
        ),
        Err(RemediationError::InvalidPath(_))
    ));
    assert!(root_pre.join("ReShade.ini").is_file());
    assert!(!root_pre.join("ReShade.ini.disabled").exists());
}

#[test]
fn r1_bug_quarantine_error_on_second_target_orphans_first_without_manifest() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::write(root.join("Game.exe"), b"MZ").unwrap();
    fs::write(root.join("dxgi.dll"), b"proxy").unwrap();
    symlink("/etc/passwd", root.join("evil.dll")).unwrap();

    let err = remediate_with_test_guard(
        root,
        None,
        RemediationAction::Quarantine,
        Some(&["dxgi.dll".into(), "evil.dll".into()]),
        false,
    )
    .unwrap_err();
    assert!(matches!(err, RemediationError::InvalidPath(_)));

    // Pre-validation must ensure either dxgi.dll was NOT moved on error, OR manifest.json records it.
    assert!(
        root.join("dxgi.dll").exists(),
        "dxgi.dll was moved into .gsa-quarantine without being recorded in manifest.json!"
    );
}

#[test]
fn r1_bug_restore_crashes_on_dot_disabled_filename() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::write(root.join("Game.exe"), b"MZ").unwrap();
    fs::write(root.join(".disabled"), b"marker").unwrap();
    fs::write(root.join("dxgi.dll.disabled"), b"proxy").unwrap();

    let res = remediate_with_test_guard(root, None, RemediationAction::Restore, None, false)
        .expect("restore should ignore literal `.disabled` dotfile with empty base name");
    assert_eq!(res.processed.len(), 1);
    assert!(root.join("dxgi.dll").is_file());
    assert!(root.join(".disabled").is_file());
}

#[test]
fn r1_remediation_verifies_sha256_and_inspect_inventory_and_checks_live_guard() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::write(root.join("Game.exe"), b"MZ").unwrap();
    fs::write(root.join("dxgi.dll"), b"proxy-payload").unwrap();
    fs::write(root.join("winmm.dll"), b"winmm-payload").unwrap();

    remediate_with_test_guard(
        root,
        None,
        RemediationAction::Quarantine,
        Some(&["dxgi.dll".into()]),
        false,
    )
    .unwrap();
    remediate_with_test_guard(
        root,
        None,
        RemediationAction::Disable,
        Some(&["winmm.dll".into()]),
        false,
    )
    .unwrap();

    let inv = inspect_remediation_state(root).unwrap();
    assert_eq!(inv.quarantined_files, vec!["dxgi.dll"]);
    assert_eq!(inv.disabled_files, vec!["winmm.dll.disabled"]);

    // Tampered quarantined file must be refused on restore.
    fs::write(root.join(".gsa-quarantine/dxgi.dll"), b"tampered").unwrap();
    let restored =
        remediate_with_test_guard(root, None, RemediationAction::Restore, None, false).unwrap();
    assert!(!root.join("dxgi.dll").exists());
    assert_eq!(fs::read(root.join("winmm.dll")).unwrap(), b"winmm-payload");
    assert_eq!(restored.skipped.len(), 1);
    assert!(restored.skipped[0].contains("SHA-256"));
}

#[test]
fn r2_protonfixes_edge_cases_comments_huge_files_compat_cap_and_precedence() {
    // 1. Comments and inline comments with `#` inside string literal
    let script = format!(
        "# util.set_environment('COMMENTED', '1')\n\
         def main():\n\
             x = 1 # util.set_environment('INLINE_COMMENT', '1')\n\
             util.set_environment('GOOD_HASH', 'a#b')\n\
             util.set_environment('BAD_PATH', '/home/user/foo')\n\
             util.set_environment('BAD_BACKSLASH', 'C:\\\\foo')\n\
             util.set_environment('BAD_CTRL', \"abc\x07def\")\n\
             util.set_environment('BAD_DOLLAR', '$HOME')\n\
             util.set_environment('BAD_NON_ASCII', 'café')\n\
             util.set_environment('BAD_LEN', '{}')\n",
        "a".repeat(129)
    );
    let summary = parse_protonfix_script(&script);
    assert!(summary.has_fix);
    assert_eq!(summary.env_vars.len(), 1);
    assert_eq!(summary.env_vars[0].key, "GOOD_HASH");
    assert_eq!(summary.env_vars[0].value, "a#b");

    // 2. Huge file (>64 KiB and >2048 lines) must remain bounded without panic
    let mut huge = String::from("def main():\n");
    for i in 0..3000 {
        huge.push_str(&format!("    # padding line {i} {}\n", "x".repeat(32)));
    }
    huge.push_str("    util.disable_nvapi()\n");
    assert!(huge.len() > 64 * 1024);
    let huge_summary = parse_protonfix_script(&huge);
    assert!(huge_summary.has_fix);
    assert!(
        !huge_summary.flags.contains(&"disable_nvapi".to_owned()),
        "lines past 64 KiB / 2048 lines must not be parsed"
    );

    // 3. compatibilitytools.d >32 entries and gamefixes-steam vs gamefixes precedence
    let sb = Sandbox::new();
    let steam_root = sb.data_home().join("Steam");
    let app_id = 900_300_003u32;
    let game_dir = create_steam_game(
        &steam_root,
        app_id,
        "Compat Cap Precedence",
        "CompatCapPrecedence",
        "%command%",
        None,
    );
    write_file(&game_dir.join("Game.exe"), b"MZ");

    let compat_dir = steam_root.join("compatibilitytools.d");
    for i in 0..40 {
        let name = format!("Tool-{i:02}");
        fs::create_dir_all(compat_dir.join(&name)).unwrap();
        if i == 35 {
            write_file(
                &compat_dir
                    .join(&name)
                    .join(format!("protonfixes/gamefixes-steam/{app_id}.py")),
                "def main():\n    util.disable_ntsync()\n",
            );
        }
    }
    // Tool-00 has both gamefixes-steam and gamefixes -> gamefixes-steam must take precedence.
    write_file(
        &compat_dir.join(format!("Tool-00/protonfixes/gamefixes-steam/{app_id}.py")),
        "def main():\n    util.disable_nvapi()\n",
    );
    write_file(
        &compat_dir.join(format!("Tool-00/protonfixes/gamefixes/{app_id}.py")),
        "def main():\n    util.disable_fsync()\n",
    );

    let key = discover_key_for_prefix(&sb, &format!("steam-native-{app_id}-"));
    if let Some(report_val) = run_analyze_json(&sb, &key) {
        let report: AutomaticReport = serde_json::from_value(report_val).unwrap();
        // Tool-00 is within first 32; Tool-35 is past the 32-entry cap.
        assert_eq!(report.runner.local_protonfixes.len(), 1);
        assert_eq!(
            report.runner.local_protonfixes[0].workarounds.flags,
            vec!["disable_nvapi"]
        );
    }
}

#[test]
fn r2_bug_protonfixes_parses_multiline_docstrings_and_identifier_suffix_env() {
    let script = r#"
"""
Historical note - do not apply:
escaped \"\"\" still inside triple quotes
util.set_environment('PROTON_NO_ESYNC', '1')
util.disable_nvapi()
util.protontricks('vcrun2022')
"""
'''
Single-quoted docstring with nested """double triple"""
os.environ['DOC_ENV'] = '1'
'''
def main():
    header = "literal ''' inside double quotes"
    my_env = {}
    my_env['NOT_GLOBAL_ENV'] = '1'
    os.environ['PROTON_LOG'] = os.environ.get('OTHER_VAR', '1')
    util.disable_fsync()
"#;
    let summary = parse_protonfix_script(script);
    assert_eq!(
        summary.flags,
        vec!["disable_fsync".to_owned()],
        "docstring contents must not be parsed as active flags: {summary:?}"
    );
    assert!(
        summary.env_vars.is_empty(),
        "docstring, `my_env[...]`, and non-literal RHS must not be parsed as env vars: {summary:?}"
    );
    assert!(
        summary.protontricks.is_empty(),
        "docstring protontricks must not be parsed: {summary:?}"
    );
}

#[test]
fn r2_links_network_corruption_symlink_url_validation_and_http_responses() {
    // 1. build_links boundary cases
    let special = build_links(None, " Café? & #1 / 100% 日本 ");
    assert_eq!(
        special.protondb_url,
        "https://www.protondb.com/search?q=Caf%C3%A9%3F%20%26%20%231%20%2F%20100%25%20%E6%97%A5%E6%9C%AC"
    );
    assert_eq!(
        special.pcgamingwiki_url,
        "https://www.pcgamingwiki.com/w/index.php?search=Caf%C3%A9%3F%20%26%20%231%20%2F%20100%25%20%E6%97%A5%E6%9C%AC"
    );
    assert!(special.upstream_protonfixes_url.is_none());

    assert_eq!(
        build_links(None, "").protondb_url,
        "https://www.protondb.com/search?q=Unnamed%20game"
    );
    assert_eq!(
        build_links(Some(0), "Title\nBad").protondb_url,
        "https://www.protondb.com/search?q=Unnamed%20game"
    );
    assert!(
        build_links(Some(0), "Title")
            .upstream_protonfixes_url
            .is_none()
    );
    assert_eq!(
        build_links(Some(730), "CS2").protondb_url,
        "https://www.protondb.com/app/730"
    );

    // 2. NetworkPreferences corruption, symlink, schema_version, unknown fields, and size limits
    let dir = tempfile::tempdir().unwrap();
    let app_dir = dir.path().join("gamesetupadvisor");
    fs::create_dir_all(&app_dir).unwrap();
    fs::set_permissions(&app_dir, fs::Permissions::from_mode(0o700)).unwrap();

    fs::write(app_dir.join("network.json"), b"{bad json").unwrap();
    assert!(matches!(
        load_preferences_from_config_dir(dir.path()),
        Err(NetworkError::Config(_))
    ));

    fs::write(
        app_dir.join("network.json"),
        br#"{"schema_version":1,"enabled":true,"extra":1}"#,
    )
    .unwrap();
    assert!(matches!(
        load_preferences_from_config_dir(dir.path()),
        Err(NetworkError::Config(_))
    ));

    fs::write(
        app_dir.join("network.json"),
        br#"{"schema_version":2,"enabled":true}"#,
    )
    .unwrap();
    assert!(matches!(
        load_preferences_from_config_dir(dir.path()),
        Err(NetworkError::Config(_))
    ));

    fs::remove_file(app_dir.join("network.json")).unwrap();
    let outside = dir.path().join("outside-network.json");
    fs::write(&outside, b"untouched").unwrap();
    symlink(&outside, app_dir.join("network.json")).unwrap();
    assert!(matches!(
        load_preferences_from_config_dir(dir.path()),
        Err(NetworkError::Config(_))
    ));
    // Saving preferences fails closed on symlinked network.json without touching the target.
    assert!(matches!(
        save_preferences_to_config_dir(
            dir.path(),
            &NetworkPreferences {
                schema_version: 1,
                enabled: false,
            },
        ),
        Err(NetworkError::Config(_))
    ));
    assert!(
        fs::symlink_metadata(app_dir.join("network.json"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read(&outside).unwrap(), b"untouched");

    fs::remove_file(app_dir.join("network.json")).unwrap();
    save_preferences_to_config_dir(
        dir.path(),
        &NetworkPreferences {
            schema_version: 1,
            enabled: false,
        },
    )
    .unwrap();
    assert!(
        !load_preferences_from_config_dir(dir.path())
            .unwrap()
            .enabled
    );

    // 3. CurlTransport URL validation
    let curl = CurlTransport::new();
    for bad_url in [
        "",
        "http://www.protondb.com/api/v1/reports/summaries/730.json",
        "file:///etc/passwd",
        "https://example.com/with space",
        "https://example.com/\nnewline",
        "https://example.com/\0nul",
    ] {
        assert!(
            matches!(
                curl.get(bad_url, 1024, Duration::from_secs(1)),
                Err(NetworkError::InvalidUrl(_))
            ),
            "expected InvalidUrl for `{bad_url}`"
        );
    }

    // 4. MockTransport HttpResponse edge cases: oversized body, 404, 500, malformed ProtonDB JSON
    let transport = MockTransport::new();
    transport.insert_ok(
        &protondb_summary_url(1),
        200,
        vec![b'a'; MAX_REMOTE_BYTES + 1],
    );
    transport.insert_ok(&upstream_protonfix_steam_url(1), 500, b"server error");
    transport.insert_err(&upstream_protonfix_fallback_url(1), NetworkError::NotFound);
    let r1 = lookup_online(&transport, true, Some(1)).unwrap();
    assert!(matches!(r1.protondb, Some(ProtonDbResult::Error(_))));
    assert!(matches!(
        r1.upstream_protonfix,
        Some(UpstreamProtonfixResult::Error(_))
    ));

    // Malformed ProtonDB JSON cases
    for bad_json in [
        b"{}".as_slice(),
        b"{not json",
        br#"{"tier":""}"#,
        br#"{"tier":"<script>"}"#,
        br#"{"tier":"g\u00f6ld"}"#,
    ] {
        let t = MockTransport::new();
        t.insert_ok(&protondb_summary_url(2), 200, bad_json);
        let r = lookup_online(&t, true, Some(2)).unwrap();
        assert!(
            matches!(r.protondb, Some(ProtonDbResult::Error(_))),
            "expected parse error for {:?}",
            String::from_utf8_lossy(bad_json)
        );
    }

    // Out-of-range score & dirty optional fields are sanitized safely while valid tier is kept
    let t_dirty = MockTransport::new();
    t_dirty.insert_ok(
        &protondb_summary_url(3),
        200,
        br#"{"tier":"gold","score":2.5,"confidence":"bad/slash","trendingTier":"ok"}"#,
    );
    let r3 = lookup_online(&t_dirty, true, Some(3)).unwrap();
    let Some(ProtonDbResult::Found(pdb)) = r3.protondb else {
        panic!("expected Found");
    };
    assert_eq!(pdb.tier, "gold");
    assert_eq!(pdb.score, None);
    assert_eq!(pdb.confidence, None);
    assert_eq!(pdb.trending_tier.as_deref(), Some("ok"));
}

#[test]
fn r2_bug_network_json_fifo_does_not_block_load() {
    let dir = tempfile::tempdir().unwrap();
    let app_dir = dir.path().join("gamesetupadvisor");
    fs::create_dir_all(&app_dir).unwrap();
    fs::set_permissions(&app_dir, fs::Permissions::from_mode(0o700)).unwrap();
    let fifo = app_dir.join("network.json");
    let status = Command::new("mkfifo").arg(&fifo).status().unwrap();
    assert!(status.success());

    let dir_path = dir.path().to_path_buf();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let res = load_preferences_from_config_dir(&dir_path);
        let _ = tx.send(res);
    });

    match rx.recv_timeout(Duration::from_millis(500)) {
        Ok(res) => assert!(
            matches!(res, Err(NetworkError::Config(_))),
            "FIFO must fail with Config error, got {res:?}"
        ),
        Err(mpsc::RecvTimeoutError::Timeout) => {
            // Unblock thread by opening FIFO write end briefly before failing
            let _ = std::fs::OpenOptions::new().write(true).open(&fifo);
            panic!("load_preferences_from_config_dir blocked on FIFO (missing O_NONBLOCK)");
        }
        Err(e) => panic!("channel error: {e}"),
    }
}

#[test]
fn r2_protonfixes_backslash_before_multibyte_utf8_never_panics() {
    let script = concat!(
        "\"\"\"\\é\"\"\"\n",
        "'''\\🦀'''\n",
        "\"\"\"\n",
        "\\é multi-line docstring\n",
        "util.disable_nvapi()\n",
        "\"\"\"\n",
        "def main():\n",
        "    note = \"\\é\"\n",
        "    util.set_environment('PROTON_NO_ESYNC', '1')\n",
        "    util.disable_fsync()\n",
    );
    let summary = parse_protonfix_script(script);
    assert!(summary.has_fix);
    assert_eq!(summary.flags, vec!["disable_fsync".to_owned()]);
    assert_eq!(summary.env_vars.len(), 1);
    assert_eq!(summary.env_vars[0].key, "PROTON_NO_ESYNC");
    assert_eq!(summary.env_vars[0].value, "1");
}
