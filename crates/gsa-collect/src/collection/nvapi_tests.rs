use super::*;
use crate::inspection::{FileIdentity, FileIssue, FileReport, FixedVersion, pe};

fn reference_binary(release: usize, artifact: usize, slot: u32) -> Binary {
    let catalog = Catalog::builtin().unwrap();
    let artifact = &catalog.releases[release].artifacts[artifact];
    let mut evidence = pe::parse(include_bytes!("../../../../tests/fixtures/pe/pe64.bin")).unwrap();
    evidence.architecture = artifact.architecture;
    evidence.fixed_version = None;
    Binary {
        area: Area::Runner,
        role: "nvapi_component".into(),
        result: FileReport {
            slot,
            identity: Some(FileIdentity {
                device: 1,
                inode: 2,
                size: artifact.size,
                modified_seconds: 0,
                modified_nanoseconds: 0,
                changed_seconds: 0,
                changed_nanoseconds: 0,
            }),
            sha256: Some(artifact.sha256.clone()),
            evidence: Some(evidence),
            issue: None,
        },
    }
}

#[test]
fn exact_artifacts_identify_both_releases_without_assuming_effective_copy() {
    let mut binaries = Vec::new();
    for (r, release) in Catalog::builtin().unwrap().releases.iter().enumerate() {
        for a in 0..release.artifacts.len() {
            binaries.push(reference_binary(r, a, binaries.len() as u32 + 1));
        }
    }
    binaries[3].area = Area::Prefix;
    let (report, sources) = assess(&binaries, BTreeMap::new()).unwrap();
    assert_eq!(report.copies.len(), 5);
    assert_eq!(
        report.copies[0]
            .exact_release_artifact
            .as_ref()
            .unwrap()
            .version,
        "0.9.3"
    );
    assert_eq!(
        report.copies[3]
            .exact_release_artifact
            .as_ref()
            .unwrap()
            .version,
        "0.9.2"
    );
    assert_eq!(report.copies[3].area, Area::Prefix);
    assert_eq!(report.effective_copy, Unknown::Unknown);
    assert_eq!(report.runtime_use, Unknown::Unknown);
    assert_eq!(report.recommendation, Recommendation::InsufficientBasis);
    assert!(
        report
            .features
            .iter()
            .all(|f| f.applicability == Unknown::Unknown)
    );
    assert!(report.copies.iter().all(|c| {
        sources
            .iter()
            .any(|s| s.id == c.exact_release_artifact.as_ref().unwrap().source)
    }));
}

#[test]
fn custom_hash_numeric_versions_and_incomplete_evidence_never_identify_a_release() {
    let original = reference_binary(0, 2, 1);
    for variant in 0..7 {
        let mut binary = original.clone();
        binary.result.evidence.as_mut().unwrap().fixed_version = Some(FixedVersion {
            file: [0, 9, 3, 0],
            product: [0, 9, 3, 0],
        });
        match variant {
            0 => {
                binary.result.sha256 =
                    Some(serde_json::from_str(&format!("\"{}\"", "0".repeat(64))).unwrap())
            }
            1 => binary.result.identity.as_mut().unwrap().size += 1,
            2 => binary.result.evidence.as_mut().unwrap().architecture = Architecture::X86,
            3 => binary.result.issue = Some(FileIssue::Changed),
            4 => binary.result.issue = Some(FileIssue::Cancelled),
            5 => binary.result.evidence = None,
            _ => binary.result.sha256 = None,
        }
        let (report, _) = assess(&[binary], BTreeMap::new()).unwrap();
        assert!(
            report.copies[0].exact_release_artifact.is_none(),
            "variant {variant}"
        );
    }
    let mut unrelated = original;
    unrelated.role = "graphics_wrapper".into();
    assert!(
        assess(&[unrelated], BTreeMap::new())
            .unwrap()
            .0
            .copies
            .is_empty()
    );
}

#[test]
fn declarations_preserve_literals_precedence_and_privacy_without_driver_inference() {
    use crate::collection::adapters;
    let mut config = Configuration::default();
    adapters::env(
        &mut config,
        &[
            "PROTON_FORCE_NVAPI=1".into(),
            "DXVK_NVAPI_DRIVER_VERSION=61578".into(),
            "DISABLE_DXVK_NVAPI_VKREFLEX=/private/SECRET".into(),
            "DXVK_NVAPI_LOG_PATH=/private/SECRET".into(),
            "DXVK_NVAPI_DRS_SETTINGS=SECRET".into(),
        ],
        "lutris.system",
    );
    adapters::options(
        &mut config,
        "PROTON_FORCE_NVAPI='0' DXVK_NVAPI_VKREFLEX=1 %command%",
        "lutris.game",
    );
    assert_eq!(
        config.nvapi_declarations["PROTON_FORCE_NVAPI"].value,
        NvapiValue::Integer(0)
    );
    assert_eq!(
        config.nvapi_declarations["PROTON_FORCE_NVAPI"].source,
        "lutris.game"
    );
    assert_eq!(
        config.nvapi_declarations["DXVK_NVAPI_DRIVER_VERSION"].value,
        NvapiValue::Integer(61578)
    );
    assert_eq!(
        config.nvapi_declarations["DISABLE_DXVK_NVAPI_VKREFLEX"].value,
        NvapiValue::Nonempty
    );
    let output = serde_json::to_string(&config.nvapi_declarations).unwrap();
    assert!(
        !output.contains("SECRET") && !output.contains("/private") && !output.contains("LOG_PATH")
    );
    for (value, expected) in [("0", NvapiValue::Nonempty), ("", NvapiValue::Empty)] {
        declaration(&mut config, "DISABLE_DXVK_NVAPI_VKREFLEX", value, "test");
        assert_eq!(
            config.nvapi_declarations["DISABLE_DXVK_NVAPI_VKREFLEX"].value,
            expected
        );
    }
    for value in [
        "99",
        "100000",
        "615.78.08",
        "SECRET",
        "-1",
        "12345678901234567890",
    ] {
        declaration(&mut config, "DXVK_NVAPI_DRIVER_VERSION", value, "test");
        assert_eq!(
            config.nvapi_declarations["DXVK_NVAPI_DRIVER_VERSION"].value,
            NvapiValue::Unknown
        );
    }
    for key in [
        "PROTON_DISABLE_NVAPI",
        "DXVK_ENABLE_NVAPI",
        "DXVK_NVAPI_ALLOW_OTHER_DRIVERS",
        "DXVK_NVAPI_D3D12_NV_SHADER_EXTN",
        "DXVK_NVAPI_FAKE_VKREFLEX",
    ] {
        declaration(&mut config, key, "SECRET", "test");
        assert_eq!(config.nvapi_declarations[key].value, NvapiValue::Unknown);
    }
    adapters::options(
        &mut config,
        "PROTON_FORCE_NVAPI=1 sh /private/SECRET %command%",
        "opaque",
    );
    assert_eq!(
        config.nvapi_declarations["PROTON_FORCE_NVAPI"].source,
        "lutris.game"
    );
    adapters::env(
        &mut config,
        &[format!("PROTON_FORCE_NVAPI={}", "1".repeat(8193))],
        "oversize",
    );
    assert_eq!(
        config.nvapi_declarations["PROTON_FORCE_NVAPI"].source,
        "lutris.game"
    );
}

#[test]
fn release_context_keeps_omm_and_both_reflex_paths_distinct() {
    let (report, _) = assess(&[], BTreeMap::new()).unwrap();
    let features = &report.features;
    assert!(features[0].requirements.iter().any(|s| s.contains("3.1")));
    assert!(
        features[0]
            .requirements
            .iter()
            .any(|s| s.contains("VK_KHR_opacity_micromap"))
    );
    assert!(
        features[1]
            .requirements
            .iter()
            .any(|s| s.contains("revision 2 of VK_NV_low_latency"))
    );
    assert!(
        features[1]
            .requirements
            .iter()
            .any(|s| s.contains("1.4.357"))
    );
    assert!(
        features[1]
            .requirements
            .iter()
            .any(|s| s.contains("Red Dead Redemption 2"))
    );
    assert!(
        features[2]
            .requirements
            .iter()
            .any(|s| s.contains("VK_NV_low_latency2"))
    );
    assert!(
        features[2]
            .description
            .contains("does not justify removing")
    );
}
