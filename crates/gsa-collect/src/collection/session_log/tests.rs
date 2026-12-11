use super::*;
pub(crate) const SAMPLE: &str = include_str!("../../../../../tests/fixtures/proton-session.txt");
fn read(text: &str) -> Result<SessionLog, CollectionIssue> {
    parse(
        text.as_bytes(),
        730,
        "a".repeat(64),
        Some(1_800_000_000_000),
    )
}

#[test]
fn runner_labels_can_disagree_without_becoming_an_incompatibility() {
    use gsa_core::{
        model::{ComponentFamily, ComponentIdentity, Origin},
        versions::VersionLabel,
    };
    let log = read(SAMPLE).unwrap();
    let mut runner = ComponentIdentity {
        family: ComponentFamily::CachyosProton,
        version: VersionLabel::new("11.0.20261015-slr").unwrap(),
        revision: None,
        origin: Origin::RunnerMetadata,
    };
    assert_eq!(
        runner_comparison(&log, &runner),
        "Selected runner label matches"
    );
    runner.version = VersionLabel::new("11.0.20261016-slr").unwrap();
    assert_eq!(
        runner_comparison(&log, &runner),
        "Selected runner label differs"
    );
    runner.version = VersionLabel::default();
    assert_eq!(runner_comparison(&log, &runner), "Runner match unverified");
}

#[test]
fn extracts_only_allowlisted_history_and_keeps_labels_distinct_from_binary_identity() {
    let log = read(SAMPLE).unwrap();
    assert!(log.valid());
    assert_eq!(log.components.len(), 4);
    assert!(log.reflex.enabled_call_seen && log.reflex.sleep_call_seen);
    assert!(!log.reflex.disabled_call_seen && !log.reflex.unavailable_call_seen);
    assert_eq!(waitable_value(&log), "99.9% reported");
    assert_eq!(reflex_value(&log), "Enable, sleep + markers accepted");
    assert_eq!(module_value(&log), "3 graphics DLL names reported");
    assert_eq!(path_value(&log), "VKD3D mode on reported");
    let runtime = log.runtime.as_ref().unwrap();
    assert!(runtime.sleep_mode.accepted && runtime.sleep.accepted && runtime.markers.accepted);
    assert!(runtime.swapchain.waitable_handle_seen && runtime.swapchain.present_frame_id_seen);
    assert!(!runtime.pacer.observed());
    let exported = serde_json::to_string(&log).unwrap() + &facts(&log).join("\n");
    for secret in ["/PRIVATE", "SECRET_DO_NOT_EXPORT", "--token", "PATH:"] {
        assert!(!exported.contains(secret));
    }
}

#[test]
fn runner_supplied_nvapi_labels_are_preserved_without_becoming_release_matches() {
    let label = "cachyos-11.0-20261015-slr+";
    let log = read(&SAMPLE.replace("DXVK-NVAPI v0.9.3", &format!("DXVK-NVAPI {label}"))).unwrap();
    assert!(log.valid());
    assert!(
        log.components
            .iter()
            .any(|c| c.component == ComponentKind::DxvkNvapi && c.label == label)
    );
    assert!(
        facts(&log)
            .iter()
            .any(|f| f.contains(label) && f.contains("not exact binary identity"))
    );
    for invalid in [
        "cachyos-11.0-PRIVATE",
        "cachyos-/PRIVATE",
        "cachyos-11.0++",
        "cachyos-11.0-slr+SECRET",
    ] {
        let log =
            read(&SAMPLE.replace("DXVK-NVAPI v0.9.3", &format!("DXVK-NVAPI {invalid}"))).unwrap();
        assert!(
            !log.components
                .iter()
                .any(|c| c.component == ComponentKind::DxvkNvapi)
        );
    }
}

#[test]
fn git_described_component_labels_keep_known_suffixes_and_reject_private_labels() {
    for label in [
        "v3.1.1-97-g0123456789abcde-pcos",
        "v3.1.1-97-g0123456789abcde",
        "3.1-0-g0123456-dirty",
        "v3.1.1-97-g0123456789abcde-pcos-dirty",
        "v3.1.1-97-g0123456789abcde+",
    ] {
        let log = read(&SAMPLE.replace("DXVK: v3.1.1", &format!("DXVK: {label}"))).unwrap();
        assert!(log.valid());
        assert!(
            log.components
                .iter()
                .any(|c| c.component == ComponentKind::Dxvk && c.label == label)
        );
        let roundtrip: SessionLog =
            serde_json::from_str(&serde_json::to_string(&log).unwrap()).unwrap();
        assert_eq!(roundtrip, log);
    }
    for invalid in [
        "v3.1.1-97-g0123456789abcde-PRIVATE",
        "v3.1.1-97-g0123456789abcde-pcos-PRIVATE",
        "v3.1.1-97-g0123456789abcde-pcos-pcos",
        "v3.1.1-97-g0123456789ABCDE",
        "v3.1.1-97-g012345",
        "v3.1.1-999999999999-g0123456",
        "v3.1.1--g0123456",
        "v3.1.1-1-g0123456++",
        "v3.1.1-1-g0123456/PRIVATE",
    ] {
        let log = read(&SAMPLE.replace("DXVK: v3.1.1", &format!("DXVK: {invalid}"))).unwrap();
        assert!(
            !log.components
                .iter()
                .any(|c| c.component == ComponentKind::Dxvk)
        );
        assert!(!serde_json::to_string(&log).unwrap().contains("PRIVATE"));
    }
}

#[test]
fn runtime_results_keep_mixed_paths_and_failures_without_inferring_driver_success() {
    let extra = "1234.7:00bc:00c0:info:vkd3d-proton:dxgi_vk_swap_chain_low_latency_state_update: chain: 00001234, low latency mode: OFF (0 us).\n\
        1234.7:00bd:00c1:info:vkd3d-proton:FramePacer: Frame pace: low-latency \n\
        1234.7:00bd:00c1:info:nvapi64:Not supported NV_LATENCY_MARKER_TYPE: 12\n\
        1234.7:00bd:00c1:info:nvapi64:<-NvAPI_D3D_Sleep: Error\n\
        1234.7:00bd:00c1:info:nvapi64:<-NvAPI_D3D_SetLatencyMarker: No implementation\n";
    let log = read(&format!("{SAMPLE}{extra}")).unwrap();
    let runtime = log.runtime.as_ref().unwrap();
    assert!(runtime.sleep.accepted && runtime.sleep.error && runtime.markers.unavailable);
    assert!(runtime.swapchain.mode_on_seen && runtime.swapchain.mode_off_seen);
    assert!(runtime.ignored_marker_seen && runtime.pacer.low_latency_seen);
    assert_eq!(reflex_value(&log), "Mixed or unsuccessful calls");
    assert_eq!(path_value(&log), "Multiple pacing paths reported");
    assert!(
        facts(&log)
            .join("\n")
            .contains("absence cannot diagnose that fork as broken")
    );
    let header = SAMPLE.split("info:  DXVK:").next().unwrap();
    let fallback = read(&format!("{header}info:vkd3d-proton:FramePacer: Frame pace: max-frame-latency\nwarn:vkd3d-proton:FramePacer: cannot enable low-latency frame pacing due to missing VK_KHR_calibrated_timestamps \n")).unwrap();
    assert_eq!(path_value(&fallback), "Pacer timestamp support missing");
    assert!(fallback.runtime.unwrap().pacer.missing_timestamps_seen);
    let software = read(&format!(
        "{header}info:vkd3d-proton:FramePacer: Frame pace: low-latency\n"
    ))
    .unwrap();
    assert_eq!(path_value(&software), "Software pacing mode reported");
    assert!(!software.reflex.enabled_call_seen);
    let generic = read(&format!(
        "{header}info:nvapi64:<-NvAPI_D3D_SetSleepMode: OK\n"
    ))
    .unwrap();
    assert_eq!(reflex_value(&generic), "Mode call accepted; value unknown");
    assert!(!generic.reflex.enabled_call_seen && !generic.reflex.disabled_call_seen);
}

#[test]
fn runtime_parser_rejects_quoted_spoofed_malformed_and_private_values() {
    let header = SAMPLE.split("info:  DXVK:").next().unwrap();
    let lines = [
        "Command: trace:loaddll:build_module Loaded L\"C:\\PRIVATE\\nvapi64.dll\" at 1234: native",
        "trace:loaddll:free_modref Loaded L\"C:\\PRIVATE\\nvapi64.dll\" at 1234: native",
        "trace:loaddll:build_module Loaded L\"C:\\PRIVATE\\SECRET.dll\" at 1234: native",
        "trace:loaddll:build_module Loaded L\"C:\\PRIVATE\\nvapi64.dll\" at PRIVATE: native",
        "trace:loaddll:build_module Loaded L\"C:\\PRIVATE\\nvapi64.dll\" at 1234: native trailing text",
        "info:vkd3d-proton:FramePacer: Frame pace: low-latency PRIVATE",
        "info:vkd3d-proton:dxgi_vk_swap_chain_Present: Presenting with low latency frame ID: -1.",
        "info:vkd3d-proton:dxgi_vk_swap_chain_Present: Presenting with low latency frame ID: 18446744073709551616.",
        "info:vkd3d-proton:dxgi_vk_swap_chain_low_latency_state_update: chain: PRIVATE, low latency mode: ON (0 us).",
        "info:vkd3d-proton:dxgi_vk_swap_chain_low_latency_state_update: chain: 1234, low latency mode: ON (+1 us).",
        "info:nvapi64:<-NvAPI_D3D_SetSleepMode (Enabled/+1us): OK",
        "PRIVATE:info:nvapi64:<-NvAPI_D3D_SetLatencyMarker: OK",
        "info:nvapi64:<-NvAPI_D3D_SetLatencyMarker: OK extra",
        "info:nvapi64:Not supported NV_LATENCY_MARKER_TYPE: PRIVATE",
        "trace:nvapi64:<-NvAPI_D3D_SetLatencyMarker: OK",
    ];
    let log = read(&format!("{header}{}\n", lines.join("\n"))).unwrap();
    assert_eq!(log.runtime, Some(LogRuntime::default()));
    assert_eq!(log.reflex, Reflex::default());
    assert!(!serde_json::to_string(&log).unwrap().contains("PRIVATE"));
    assert_eq!(module_value(&log), "No graphics DLL load observed");
    assert_eq!(path_value(&log), "No path message observed");
}

#[test]
fn module_names_are_bounded_deduplicated_and_mixed_load_types_stay_distinct() {
    let header = SAMPLE.split("info:  DXVK:").next().unwrap();
    let row = "1.0:0010:0020:trace:loaddll:build_module Loaded L\"Z:\\PRIVATE\\NvApi64.DLL\" at 0x1234: native\n";
    let mixed = row.replace("native", "builtin");
    let log = read(&format!("{header}{}{mixed}", row.repeat(200))).unwrap();
    let runtime = log.runtime.as_ref().unwrap();
    assert_eq!(runtime.module_count(), 1);
    assert_eq!(runtime.modules.len(), 2);
    assert!(runtime.valid());
    let mut tampered = log;
    let runtime = tampered.runtime.as_mut().unwrap();
    runtime.modules.push(runtime.modules[0]);
    assert!(!tampered.valid());
    assert_eq!(module_value(&tampered), "Unverified");
    assert_eq!(path_value(&tampered), "Unverified");
}

#[test]
fn old_imports_remain_readable_without_inventing_runtime_coverage() {
    let mut old = serde_json::to_value(read(SAMPLE).unwrap()).unwrap();
    old.as_object_mut().unwrap().remove("runtime");
    let restored: SessionLog = serde_json::from_value(old.clone()).unwrap();
    assert!(restored.valid() && restored.runtime.is_none());
    assert_eq!(module_value(&restored), "Not collected by this import");
    assert_eq!(path_value(&restored), "Not collected by this import");
    assert_eq!(serde_json::to_value(restored).unwrap(), old);
}

#[test]
fn missing_messages_and_zero_samples_are_not_a_failure_verdict() {
    let header = SAMPLE.split("info:  DXVK:").next().unwrap();
    let log = read(header).unwrap();
    assert!(log.waitable.is_none());
    assert_eq!(reflex_value(&log), "No mode result observed");
    let zero = read(&SAMPLE.replace("99.9%", "0.0%")).unwrap();
    assert_eq!(waitable_value(&zero), "0.0% reported");
    assert!(
        zero.reflex.enabled_call_seen,
        "waitable inactivity cannot negate the Reflex path"
    );
}

#[test]
fn ordinary_proton_diagnostics_are_not_mistaken_for_a_second_session() {
    let with_diagnostics =
        format!("{SAMPLE}Proton: Diagnostic for /PRIVATE/SECRET_DO_NOT_EXPORT\n");
    let log = read(&with_diagnostics).unwrap();
    let original = read(SAMPLE).unwrap();
    assert_eq!(log.components, original.components);
    assert_eq!(log.waitable, original.waitable);
    assert_eq!(log.reflex, original.reflex);
    assert_eq!(log.runtime, original.runtime);
    assert!(!serde_json::to_string(&log).unwrap().contains("PRIVATE"));
    assert_eq!(
        read(&format!("{with_diagnostics}{SAMPLE}")),
        Err(CollectionIssue::UnexpectedLogHeader)
    );
}

#[test]
fn inherited_environment_is_header_metadata_not_a_second_session_or_runtime_evidence() {
    let (header, body) = SAMPLE.split_once("info:  DXVK: ").unwrap();
    let environment = "Inherited environment\nWINEPREFIX: /PRIVATE/SECRET_DO_NOT_EXPORT\nDXVK_TEST: info:nvapi64:<-NvAPI_D3D_SetSleepMode (Disabled): OK\nPROTON_TEST: info:  DXVK: v99.9\nVKD3D_TEST: info:vkd3d-proton:FramePacer: Frame pace: low-latency\nWINE_TEST: trace:loaddll:build_module Loaded L\"C:\\PRIVATE\\nvapi.dll\" at 1234: native\n======================\n";
    let text = format!("{header}{environment}info:  DXVK: {body}");
    let log = read(&text).unwrap();
    let original = read(SAMPLE).unwrap();
    assert_eq!(log.components, original.components);
    assert_eq!(log.waitable, original.waitable);
    assert_eq!(log.reflex, original.reflex);
    assert_eq!(log.runtime, original.runtime);
    assert!(log.valid());
    assert!(!serde_json::to_string(&log).unwrap().contains("PRIVATE"));
    let only_header = read(&format!("{header}{environment}")).unwrap();
    assert_eq!(only_header.components.len(), 1);
    assert_eq!(only_header.reflex, Reflex::default());
    assert_eq!(only_header.runtime, Some(LogRuntime::default()));
    for width in [1, 7, 31, 256] {
        let mut parser = Parser::new();
        for chunk in text.as_bytes().chunks(width) {
            parser.feed(chunk).unwrap();
        }
        assert_eq!(
            parser
                .finish(
                    730,
                    io::StreamData {
                        bytes: text.len() as u64,
                        hash: "a".repeat(64),
                        modified_unix_ms: Some(1_800_000_000_000),
                    }
                )
                .unwrap(),
            log
        );
    }
    for invalid in [
        format!("{text}{SAMPLE}"),
        format!("{text}{environment}"),
        format!("{header}Inherited environment\nWINEPREFIX: /PRIVATE\n"),
        format!("{header}Inherited environment\nSteamGameId: 730\n======================\n"),
        format!(
            "{header}Inherited environment\ninfo:nvapi64:<-NvAPI_D3D_Sleep: OK\n======================\n"
        ),
        format!(
            "{header}Inherited environment\n{}======================\n",
            "WINE_TEST: 1\n".repeat(257)
        ),
    ] {
        assert!(read(&invalid).is_err());
    }
}

#[test]
fn preserves_mixed_processes_and_modes_without_claiming_a_final_state() {
    let text = format!(
        "{SAMPLE}1234.700:00bd:00c1:info:nvapi64:<-NvAPI_D3D_SetSleepMode (Disabled): OK\n1234.701:00bd:00c1:info:nvapi64:<-NvAPI_D3D_SetSleepMode: No implementation\n1234.702:00bd:00c1:info:vkd3d-proton:sleep: waitable dxgi swapchain present percentage: 0.0%, total frames 2048\n"
    );
    let log = read(&text).unwrap();
    assert_eq!(reflex_value(&log), "Mixed call results");
    assert_eq!(waitable_value(&log), "0.0–99.9% reported");
    assert_eq!(log.waitable.as_ref().unwrap().samples, 2);
    assert_eq!(log.waitable.unwrap().largest_reported_frame_count, 4096);
}

#[test]
fn rejects_wrong_game_mixed_headers_bad_counters_and_incomplete_inputs() {
    assert_eq!(
        read(&SAMPLE.replace("SteamGameId: 730", "SteamGameId: 731")),
        Err(CollectionIssue::GameMismatch)
    );
    for text in [
        format!("{SAMPLE}{SAMPLE}"),
        SAMPLE.replace("SteamGameId: 730", "SteamGameId: 730\nSteamGameId: 730"),
    ] {
        assert_eq!(read(&text), Err(CollectionIssue::UnexpectedLogHeader));
    }
    for text in [
        SAMPLE.replace("SteamGameId: 730", "SteamGameId: 731"),
        SAMPLE.replace("SteamGameId: 730", "SteamGameId: 730\nSteamGameId: 730"),
        format!("{SAMPLE}{SAMPLE}"),
        SAMPLE.trim_end().to_string(),
        SAMPLE.replace("99.9%", "100.1%"),
        SAMPLE.replace("99.9%", "NaN%"),
        SAMPLE.replace("4096", "0"),
        SAMPLE.replace("Proton: 1800000000 cachyos-11.0-20261015-slr\n", ""),
        SAMPLE.replace("Command:", "\0Command:"),
        format!("{SAMPLE}{}\n", "x".repeat(MAX_LINE + 1)),
    ] {
        assert!(read(&text).is_err());
    }
    assert!(parse(&[0xff], 730, "a".repeat(64), None).is_err());
}

#[test]
fn unrecognized_banners_and_quoted_messages_do_not_become_evidence() {
    let header = SAMPLE.split("info:  DXVK:").next().unwrap();
    let log = read(&format!("{header}Command: info:nvapi64:<-NvAPI_D3D_SetSleepMode (Enabled/0us): OK\nPRIVATE:info:vkd3d-proton:sleep: waitable dxgi swapchain present percentage: 99.9%, total frames 4096\ninfo:  DXVK: /PRIVATE/VERSION\ninfo:nvapi64:DXVK-NVAPI 1.0-PRIVATE NVAPI /PRIVATE\n")).unwrap();
    assert!(!log.reflex.enabled_call_seen && log.waitable.is_none());
    assert_eq!(log.components.len(), 1);
    let mut tampered = log;
    tampered.components[0].label = "/PRIVATE/SECRET".into();
    assert!(!tampered.valid());
    assert!(!facts(&tampered).join("\n").contains("PRIVATE"));
}

#[test]
fn streaming_preserves_evidence_at_every_chunk_boundary_including_utf8_and_crlf() {
    let sample = SAMPLE
        .replace("Command:", "Private: æ雪\nCommand:")
        .replace('\n', "\r\n");
    let expected = read(&sample).unwrap();
    for width in 1..=sample.len() {
        let mut parser = Parser::new();
        for chunk in sample.as_bytes().chunks(width) {
            parser.feed(chunk).unwrap();
            assert!(parser.partial.len() <= MAX_LINE + 1);
        }
        let actual = parser
            .finish(
                730,
                io::StreamData {
                    bytes: sample.len() as u64,
                    hash: "a".repeat(64),
                    modified_unix_ms: Some(1_800_000_000_000),
                },
            )
            .unwrap();
        assert_eq!(actual, expected, "chunk size {width}");
    }
    let longest = format!("{SAMPLE}{}\r\n", "x".repeat(MAX_LINE));
    for width in [1, 31, MAX_LINE, MAX_LINE + 1] {
        let mut parser = Parser::new();
        for chunk in longest.as_bytes().chunks(width) {
            parser.feed(chunk).unwrap();
        }
        assert!(parser.partial.is_empty());
    }
}

#[test]
fn local_streams_reject_links_nonfiles_and_modification_without_publishing_evidence() {
    use std::{io::Write, os::unix::fs::symlink};
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("session.log");
    std::fs::write(&file, SAMPLE).unwrap();
    let host = io::ReadOnly::new(None);
    let mut parser = Parser::new();
    let data = host.stream(&file, &mut |chunk| parser.feed(chunk)).unwrap();
    assert!(data.modified_unix_ms.is_some());
    assert!(parser.finish(730, data).unwrap().valid());
    let link = temp.path().join("link.log");
    symlink(&file, &link).unwrap();
    for unsafe_path in [&link, &temp.path().to_owned()] {
        assert!(matches!(
            host.stream(unsafe_path, &mut |_| panic!("must not read")),
            Err(CollectionIssue::UnsafePath)
        ));
    }
    assert_eq!(std::fs::read(&file).unwrap(), SAMPLE.as_bytes());
    // Appending, in-place edits, truncation and path replacement invalidate the result.
    for mode in 0..4 {
        std::fs::write(&file, SAMPLE).unwrap();
        let mut changed = false;
        let result = host.stream(&file, &mut |_| {
            if !changed {
                match mode {
                    0 => std::fs::OpenOptions::new()
                        .append(true)
                        .open(&file)
                        .unwrap()
                        .write_all(b"extra\n")
                        .unwrap(),
                    1 => std::fs::write(&file, SAMPLE.replace("99.9%", "00.0%")).unwrap(),
                    2 => std::fs::write(&file, "").unwrap(),
                    _ => {
                        std::fs::rename(&file, temp.path().join("original.log")).unwrap();
                        std::fs::write(&file, SAMPLE).unwrap();
                    }
                }
                changed = true;
            }
            Ok(())
        });
        assert!(
            matches!(result, Err(CollectionIssue::Changed)),
            "mutation {mode}"
        );
    }
}
