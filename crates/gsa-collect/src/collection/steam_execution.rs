//! Configured platform/runtime identity. Neither installed directories nor DLL
//! presence establishes the platform selected for a game or runtime execution.
use super::{
    adapters::{Collector, Configuration},
    formats,
    io::{Host, MAX_CONFIG},
    model::*,
};
use serde_json::Value;

pub(crate) fn native(config: &mut Configuration, source: &str) {
    config.execution = Execution {
        platform: LaunchPlatform::NativeLinux,
        compatibility: CompatibilityKind::None,
        source: Some(source.into()),
        steam_runtime: None,
    };
    config.prefix = None;
}
pub(super) fn platform(config: &mut Configuration, entry: &Value, source: &str) {
    apply_platform(config, declared_platform(entry), source);
}
pub(super) fn declared_platform(entry: &Value) -> LaunchPlatform {
    if formats::string(entry, &["to_oslist"]) != Some("linux") {
        return LaunchPlatform::Unknown;
    }
    match formats::string(entry, &["from_oslist"]) {
        Some("linux") => LaunchPlatform::NativeLinux,
        Some("windows") => LaunchPlatform::Windows,
        _ => LaunchPlatform::Unknown,
    }
}
pub(crate) fn apply_platform(config: &mut Configuration, platform: LaunchPlatform, source: &str) {
    config.execution = Execution {
        platform,
        compatibility: match platform {
            LaunchPlatform::NativeLinux => CompatibilityKind::LinuxCompatibility,
            LaunchPlatform::Windows => CompatibilityKind::WindowsCompatibility,
            LaunchPlatform::Unknown => CompatibilityKind::Unknown,
        },
        source: Some(source.into()),
        steam_runtime: None,
    };
    if platform == LaunchPlatform::NativeLinux {
        config.prefix = None;
    }
}
pub(super) fn dependency<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    config: &mut Configuration,
    game: &Game,
) {
    if config.execution.compatibility == CompatibilityKind::SteamLinuxRuntime {
        return;
    }
    let Some(root) = config.runner.as_ref() else {
        return;
    };
    let data = match c.host.read(&root.join("toolmanifest.vdf"), MAX_CONFIG) {
        Ok(data) => data,
        Err(CollectionIssue::Missing) => return,
        Err(issue) => {
            gap(
                &mut c.gaps,
                Area::Runner,
                "runner.runtime_dependency",
                issue,
            );
            return;
        }
    };
    let result = (|| {
        let value = formats::vdf(&data.bytes)?;
        let Some(manifest) = value.get("manifest").and_then(Value::as_object) else {
            return Err(CollectionIssue::UnsupportedFormat);
        };
        let Some(required) = manifest.get("require_tool_appid") else {
            return Ok(());
        };
        let id = required
            .as_str()
            .and_then(|s| s.parse::<u32>().ok())
            .ok_or(CollectionIssue::UnsupportedFormat)?;
        let runtime = SteamRuntime::from_app_id(id).ok_or(CollectionIssue::NotCollected)?;
        c.observations.push(Observation {
            source: "runner.toolmanifest".into(),
            method: Method::Configuration,
            kind: gsa_core::model::FactKind::Configured,
            sha256: Some(data.hash),
        });
        match super::steam::installed_app_root(c, game, id) {
            Ok(Some(_)) => {
                config.execution.steam_runtime = Some(RuntimeSelection {
                    runtime,
                    source: "runner.toolmanifest".into(),
                    installation_found: true,
                });
            }
            Err(CollectionIssue::Ambiguous) => {
                // Present in multiple Steam libraries: definitely installed, not missing.
                config.execution.steam_runtime = Some(RuntimeSelection {
                    runtime,
                    source: "runner.toolmanifest".into(),
                    installation_found: true,
                });
                return Err(CollectionIssue::Ambiguous);
            }
            Ok(None) => {
                config.execution.steam_runtime = Some(RuntimeSelection {
                    runtime,
                    source: "runner.toolmanifest".into(),
                    installation_found: false,
                });
                return Err(CollectionIssue::Missing);
            }
            Err(issue) => {
                // Transient/parse error reading library manifests: do not claim absence.
                return Err(issue);
            }
        }
        Ok(())
    })();
    if let Err(issue) = result {
        gap(
            &mut c.gaps,
            Area::Runner,
            "runner.runtime_dependency",
            issue,
        );
    }
}
