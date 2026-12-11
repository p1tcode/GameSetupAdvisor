use super::*;

const SETTINGS: &[u8] = br#"{"PlatformUserSettings":{"Video":{"json_version":2,"frameGenerationRef":{"json_version":1,"flag":true},"private":"SECRET_DO_NOT_EXPORT"},"account":"PRIVATE_ACCOUNT"}}"#;
const USERS: &str =
    "/fixture/pfx/drive_c/users/steamuser/AppData/Local/Saber/Space Marine 2/storage/user";

fn game_and_config(host: &mut Memory) -> (Game, adapters::Configuration) {
    steam(host);
    let mut game = selected(host, "steam-native");
    game.local_id = "2183900".into();
    let config = adapters::Configuration {
        prefix: Some("/fixture/pfx".into()),
        ..Default::default()
    };
    (game, config)
}

#[test]
fn saved_setting_projection_rejects_future_formats_ambiguous_json_and_nonboolean_flags() {
    assert_eq!(space_marine_2::parse(SETTINGS), Ok(Some(true)));
    for replacement in ["false", "null"] {
        let input = String::from_utf8_lossy(SETTINGS).replace("true", replacement);
        assert_eq!(
            space_marine_2::parse(input.as_bytes()).is_ok(),
            replacement == "false"
        );
    }
    for input in [
        String::from_utf8_lossy(SETTINGS).replace("\"json_version\":2", "\"json_version\":3"),
        String::from_utf8_lossy(SETTINGS).replace("\"json_version\":1", "\"json_version\":2"),
        String::from_utf8_lossy(SETTINGS).replace("\"flag\":true", "\"flag\":true,\"flag\":false"),
        String::from_utf8_lossy(SETTINGS).replace("true", "\"true\""),
    ] {
        assert!(space_marine_2::parse(input.as_bytes()).is_err());
    }
    assert_eq!(
        space_marine_2::parse(
            br#"{"PlatformUserSettings":{"Video":{"json_version":2,"frameGenerationRef":null}}}"#
        ),
        Ok(None)
    );
}

#[test]
fn single_account_saved_settings_are_guard_boundary_reads_without_private_exports_or_account_guessing()
 {
    let mut host = Memory::default();
    let (game, mut config) = game_and_config(&mut host);
    host.put(
        format!("{USERS}/12345678901234567/MainLocal/config/platform_usr_settings.cfg"),
        SETTINGS,
    );
    let mut collector = Collector::new(&host);
    space_marine_2::collect(&mut collector, &game, &mut config);
    assert_eq!(
        config
            .profile
            .features
            .saved_frame_generation_enabled
            .as_ref()
            .unwrap()
            .value,
        Some(true)
    );
    assert_eq!(config.profile.features.frame_generation.value, None);
    let exported = serde_json::to_string(&json!({"facts":config.profile,"declarations":config.game_declarations,"observations":collector.observations,"gaps":collector.gaps})).unwrap();
    for private in [
        "12345678901234567",
        "/fixture",
        "SECRET_DO_NOT_EXPORT",
        "PRIVATE_ACCOUNT",
    ] {
        assert!(!exported.contains(private));
    }
    drop(collector);
    host.put(
        format!("{USERS}/76543210987654321/MainLocal/config/platform_usr_settings.cfg"),
        SETTINGS,
    );
    host.opened.borrow_mut().clear();
    let mut config = adapters::Configuration {
        prefix: Some("/fixture/pfx".into()),
        ..Default::default()
    };
    let mut collector = Collector::new(&host);
    space_marine_2::collect(&mut collector, &game, &mut config);
    assert!(
        config
            .profile
            .features
            .saved_frame_generation_enabled
            .is_none()
    );
    assert!(
        collector
            .gaps
            .iter()
            .any(|g| g.issue == CollectionIssue::Ambiguous)
    );
    assert!(
        !host
            .opened
            .borrow()
            .iter()
            .any(|p| p.ends_with("platform_usr_settings.cfg"))
    );
    host.opened.borrow_mut().clear();
    config.execution.platform = LaunchPlatform::NativeLinux;
    space_marine_2::collect(&mut collector, &game, &mut config);
    assert!(host.opened.borrow().is_empty());
}

#[test]
fn version_labels_never_establish_runner_source_identity() {
    let mut host = Memory::default();
    host.put(
        "/fixture/runner/version",
        "1792530497 cachyos-11.0-20261015-slr\n",
    );
    host.put(
        "/fixture/runner/proton",
        "# Different script, never execute\n",
    );
    let mut collector = Collector::new(&host);
    let mut config = adapters::Configuration::default();
    runner::metadata(&mut collector, Path::new("/fixture/runner"), &mut config);
    assert_eq!(config.profile.runner.family, ComponentFamily::CachyosProton);
    assert_eq!(
        String::from(config.profile.runner.version),
        "11.0.20261015-slr"
    );
    assert!(config.profile.runner.revision.is_none() && config.profile.runner_script.is_none());
}

#[test]
fn changing_account_membership_discards_the_saved_fact() {
    struct Changing {
        memory: Memory,
        lists: std::cell::Cell<usize>,
    }
    impl Host for Changing {
        fn read(&self, path: &Path, limit: u64) -> Result<Data, CollectionIssue> {
            self.memory.read(path, limit)
        }
        fn resolve_root(&self, path: &Path) -> Result<PathBuf, CollectionIssue> {
            self.memory.resolve_root(path)
        }
        fn list(&self, path: &Path) -> Result<Vec<Entry>, CollectionIssue> {
            let mut entries = self.memory.list(path)?;
            let count = self.lists.get();
            self.lists.set(count + 1);
            if count > 0 {
                entries.push(Entry {
                    name: "98765432109876543".into(),
                    kind: Kind::Directory,
                });
            }
            Ok(entries)
        }
    }
    let mut memory = Memory::default();
    let (game, mut config) = game_and_config(&mut memory);
    memory.put(
        format!("{USERS}/12345678901234567/MainLocal/config/platform_usr_settings.cfg"),
        SETTINGS,
    );
    let host = Changing {
        memory,
        lists: std::cell::Cell::new(0),
    };
    let mut collector = Collector::new(&host);
    space_marine_2::collect(&mut collector, &game, &mut config);
    assert!(
        config
            .profile
            .features
            .saved_frame_generation_enabled
            .is_none()
    );
    assert!(config.game_declarations.is_empty());
    assert!(
        collector
            .gaps
            .iter()
            .any(|g| g.issue == CollectionIssue::Changed)
    );
}

#[test]
fn alternate_component_identity_requires_all_four_exact_hashes_sizes_and_architectures() {
    use crate::inspection::*;
    let catalog = crate::catalog::Catalog::builtin().unwrap();
    let reference = &catalog.runner_artifacts[0];
    let files: Vec<_> = reference
        .files
        .iter()
        .enumerate()
        .map(|(i, f)| Binary {
            area: Area::Runner,
            role: if f.relative.ends_with("/d3d12core.dll") {
                "low_latency_d3d12core"
            } else {
                "low_latency_d3d12"
            }
            .into(),
            result: FileReport {
                slot: i as u32 + 1,
                identity: Some(FileIdentity {
                    device: 0,
                    inode: 0,
                    size: f.size,
                    modified_seconds: 0,
                    modified_nanoseconds: 0,
                    changed_seconds: 0,
                    changed_nanoseconds: 0,
                }),
                sha256: Some(f.sha256.clone()),
                evidence: Some(PeEvidence {
                    format: if f.architecture == Architecture::X86 {
                        PeFormat::Pe32
                    } else {
                        PeFormat::Pe32Plus
                    },
                    architecture: f.architecture,
                    kind: EvidenceKind::Included,
                    import_count: 0,
                    export_count: 0,
                    imported_libraries: Default::default(),
                    imported_symbols: Default::default(),
                    exported_symbols: Default::default(),
                    fixed_version: None,
                    configured_use: Unknown::Unknown,
                    runtime_use: Unknown::Unknown,
                    component_identity: Unknown::Unknown,
                }),
                issue: None,
            },
        })
        .collect();
    let mut config = adapters::Configuration::default();
    runner::identify_bundled(&mut config, &files);
    assert_eq!(
        config.profile.bundled_low_latency.unwrap().revision,
        Some(reference.component_revision.clone())
    );
    assert!(config.profile.vkd3d.revision.is_none());
    for case in 0..7 {
        let mut files = files.clone();
        match case {
            0 => {
                files.pop();
            }
            1 => files[0].result.sha256 = files[1].result.sha256.clone(),
            2 => files[0].result.identity.as_mut().unwrap().size += 1,
            3 => files[0].result.evidence.as_mut().unwrap().architecture = Architecture::Aarch64,
            4 => files[0].result.issue = Some(FileIssue::Changed),
            5 => files[0].area = Area::Prefix,
            _ => files.push(files[0].clone()),
        }
        let mut config = adapters::Configuration::default();
        runner::identify_bundled(&mut config, &files);
        assert!(config.profile.bundled_low_latency.is_none(), "case {case}");
    }
}
