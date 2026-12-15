//! Narrow saved-setting probe for Bodycam (Steam App ID 2406770).
//!
//! Reads `[SystemSettings]` → `AllowDLSSGSwapchain` from the game's Unreal Engine
//! `Engine.ini` inside its resolved Wine/Proton prefix (never follows symlinks,
//! never reads outside the prefix, never exports raw paths or crash text).
use super::{
    adapters::{Collector, Configuration},
    io::{Host, Kind},
    model::*,
    tools,
};
use gsa_core::model::*;
use std::path::{Path, PathBuf};

const SOURCE: &str = "bodycam.engine_ini";
const DEFAULT_ENGINE_INI_REL: &str = "Bodycam/Saved/Config/Windows/Engine.ini";
const CRASHES_REL: &str = "Bodycam/Saved/Crashes";
const MAX_CRASH_DIRS: usize = 16;
const MAX_CRASH_XML_BYTES: u64 = 256 * 1024;

/// Parse Bodycam's `Engine.ini` and report whether `[SystemSettings]` enables
/// `AllowDLSSGSwapchain`.
pub(super) fn parse_allow_dlssg_swapchain(bytes: &[u8]) -> Result<bool, CollectionIssue> {
    let entries = tools::unreal_ini(bytes)?;
    for ((section, key), value) in entries {
        if section.eq_ignore_ascii_case("SystemSettings")
            && key.eq_ignore_ascii_case("AllowDLSSGSwapchain")
        {
            let trimmed = value.trim();
            return Ok(trimmed == "1"
                || trimmed.eq_ignore_ascii_case("true")
                || trimmed.eq_ignore_ascii_case("yes")
                || trimmed.eq_ignore_ascii_case("on"));
        }
    }
    Ok(false)
}

pub(super) fn collect<H: Host>(c: &mut Collector<'_, H>, game: &Game, config: &mut Configuration) {
    let Some(spec) = tools::match_game_probe("bodycam", game) else {
        return;
    };
    if config.native_scope() {
        return;
    }
    let ini_rel = spec
        .probes
        .prefix_appdata_user_cfg
        .as_deref()
        .unwrap_or(DEFAULT_ENGINE_INI_REL);

    let Some(prefix) = config.prefix.as_ref() else {
        return;
    };
    let Ok(resolved_prefix) = c.host.resolve_root(prefix) else {
        return;
    };
    let Some(local_appdata) =
        resolve_local_appdata(c.host, &resolved_prefix, game.instance.launcher)
    else {
        return;
    };

    let ini_path = local_appdata.join(ini_rel);
    match c.bytes(&ini_path, Area::Game, SOURCE) {
        Ok(bytes) => match parse_allow_dlssg_swapchain(&bytes) {
            Ok(enabled) => {
                config.game_declarations.insert(
                    "bodycam.saved.allow_dlssg_swapchain".into(),
                    SettingValue::Boolean(enabled),
                );
                if enabled {
                    config.profile.features.saved_frame_generation_enabled = Some(Fact {
                        value: Some(true),
                        origin: Origin::GameConfig,
                        kind: FactKind::Configured,
                    });
                }
            }
            Err(issue) => gap(&mut c.gaps, Area::Game, SOURCE, issue),
        },
        Err(CollectionIssue::Missing) => {
            // Game has not written Engine.ini yet; do not record a spurious gap.
            return;
        }
        Err(issue) => {
            gap(&mut c.gaps, Area::Game, SOURCE, issue);
            return;
        }
    }

    // Check Bodycam's own Saved/Crashes directory for UE5 RHIThread crashes
    // (which occur even after VKD3D_CONFIG=no_descriptor_heap removes d3d12core from the stack).
    if has_bodycam_rhi_thread_crash(c.host, &local_appdata.join(CRASHES_REL)) {
        config.game_declarations.insert(
            "bodycam.saved.rhi_thread_crashes".into(),
            SettingValue::Boolean(true),
        );
    }
}

fn resolve_local_appdata<H: Host>(
    host: &H,
    resolved_prefix: &Path,
    launcher: Launcher,
) -> Option<PathBuf> {
    let direct_users = resolved_prefix.join("drive_c/users");
    let users_dir = if host.list(&direct_users).is_ok() {
        direct_users
    } else {
        let nested_users = resolved_prefix.join("pfx/drive_c/users");
        if host.list(&nested_users).is_ok() {
            nested_users
        } else {
            return None;
        }
    };

    let steam_local = users_dir.join("steamuser/AppData/Local");
    if launcher == Launcher::Steam || host.list(&steam_local).is_ok() {
        return Some(steam_local);
    }

    let profiles = host.list(&users_dir).ok()?;
    let mut matched = None;
    for user in profiles
        .into_iter()
        .filter(|e| {
            e.kind == Kind::Directory
                && e.name.to_str().is_some_and(|n| {
                    !n.starts_with('.')
                        && !matches!(
                            n.to_ascii_lowercase().as_str(),
                            "public" | "default" | "default user" | "all users"
                        )
                })
        })
        .take(8)
    {
        let candidate = users_dir.join(&user.name).join("AppData/Local");
        if host.list(&candidate.join("Bodycam")).is_ok() {
            if matched.is_some() {
                return None;
            }
            matched = Some(candidate);
        }
    }
    matched
}

fn has_bodycam_rhi_thread_crash<H: Host>(host: &H, crashes_dir: &Path) -> bool {
    let Ok(mut entries) = host.list(crashes_dir) else {
        return false;
    };
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    for dir in entries
        .into_iter()
        .filter(|e| e.kind == Kind::Directory)
        .take(MAX_CRASH_DIRS)
    {
        let xml_path = crashes_dir.join(&dir.name).join("CrashContext.runtime-xml");
        let Ok(data) = host.read(&xml_path, MAX_CRASH_XML_BYTES) else {
            continue;
        };
        let Ok(text) = std::str::from_utf8(&data.bytes) else {
            continue;
        };
        if crash_xml_is_rhi_thread_access_violation(text) {
            return true;
        }
    }
    false
}

fn crash_xml_is_rhi_thread_access_violation(xml: &str) -> bool {
    let has_av = xml.contains("EXCEPTION_ACCESS_VIOLATION");
    if !has_av {
        return false;
    }
    // Check whether a <Thread> block marks both <IsCrashed>true</IsCrashed> and
    // <ThreadName>RHIThread</ThreadName>.
    for block in xml.split("<Thread>").skip(1) {
        let Some(end) = block.find("</Thread>") else {
            continue;
        };
        let body = &block[..end];
        if body.contains("<IsCrashed>true</IsCrashed>")
            && body.contains("<ThreadName>RHIThread</ThreadName>")
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::io::ReadOnly;
    use std::fs;
    use tempfile::TempDir;

    fn make_game(install: &Path, title: &str, app_id: &str, exe: Option<PathBuf>) -> Game {
        Game {
            key: format!("steam-native-{app_id}-test"),
            title: title.into(),
            instance: Instance {
                id: format!("steam:native:{app_id}"),
                launcher: Launcher::Steam,
                installation: InstallationKind::Native,
                policy: IntegrationPolicy::Auto,
                detected: true,
                format: "steam".into(),
            },
            installation: install.to_path_buf(),
            launcher_root: install.to_path_buf(),
            config_root: install.to_path_buf(),
            index: install.to_path_buf(),
            local_id: app_id.into(),
            executable: exe,
            build: None,
            support_tool: false,
            library_index: None,
        }
    }

    fn bodycam_game(install: &Path) -> Game {
        make_game(
            install,
            "Bodycam",
            "2406770",
            Some(install.join("Bodycam/Binaries/Win64/Bodycam-Win64-Shipping.exe")),
        )
    }

    #[test]
    fn parses_allow_dlssg_swapchain_on_and_off() {
        let on = b";METADATA=(Diff=true, UseCommands=true)\r\n\
[SystemSettings]\r\n\
AllowDLSSGSwapchain=1\r\n\
r.FidelityFX.FI.OverrideSwapChainDX12=0\r\n";
        assert_eq!(parse_allow_dlssg_swapchain(on), Ok(true));

        let off = b";METADATA=(Diff=true, UseCommands=true)\r\n\
[SystemSettings]\r\n\
r.FidelityFX.FI.OverrideSwapChainDX12=0\r\n";
        assert_eq!(parse_allow_dlssg_swapchain(off), Ok(false));

        let explicit_zero = b"[SystemSettings]\nAllowDLSSGSwapchain=0\n";
        assert_eq!(parse_allow_dlssg_swapchain(explicit_zero), Ok(false));
    }

    #[test]
    fn collects_bodycam_engine_ini_and_rhi_crash() {
        let tmp = TempDir::new().unwrap();
        let install = tmp.path().join("game");
        let prefix = tmp.path().join("pfx");
        let ini_dir =
            prefix.join("drive_c/users/steamuser/AppData/Local/Bodycam/Saved/Config/Windows");
        let crash_dir =
            prefix.join("drive_c/users/steamuser/AppData/Local/Bodycam/Saved/Crashes/UECC-1");
        fs::create_dir_all(&install).unwrap();
        fs::create_dir_all(&ini_dir).unwrap();
        fs::create_dir_all(&crash_dir).unwrap();
        fs::write(
            ini_dir.join("Engine.ini"),
            "[SystemSettings]\nAllowDLSSGSwapchain=1\n",
        )
        .unwrap();
        fs::write(
            crash_dir.join("CrashContext.runtime-xml"),
            "<FGenericCrashContext><RuntimeProperties>\
             <ErrorMessage>Unhandled Exception: EXCEPTION_ACCESS_VIOLATION reading address 0xffffffffffffffff</ErrorMessage>\
             <Threads><Thread><IsCrashed>true</IsCrashed><ThreadName>RHIThread</ThreadName></Thread></Threads>\
             </RuntimeProperties></FGenericCrashContext>",
        )
        .unwrap();

        let host = ReadOnly::new(None);
        let mut collector = Collector::new(&host);
        let mut config = Configuration {
            prefix: Some(prefix),
            ..Default::default()
        };
        collect(&mut collector, &bodycam_game(&install), &mut config);

        assert_eq!(
            config
                .game_declarations
                .get("bodycam.saved.allow_dlssg_swapchain"),
            Some(&SettingValue::Boolean(true))
        );
        assert_eq!(
            config
                .game_declarations
                .get("bodycam.saved.rhi_thread_crashes"),
            Some(&SettingValue::Boolean(true))
        );
        assert_eq!(
            config
                .profile
                .features
                .saved_frame_generation_enabled
                .as_ref()
                .and_then(|f| f.value),
            Some(true)
        );
        assert!(collector.gaps.is_empty());
    }

    #[test]
    fn ignores_non_bodycam_games() {
        let tmp = TempDir::new().unwrap();
        let install = tmp.path().join("other");
        let prefix = tmp.path().join("pfx");
        let ini_dir =
            prefix.join("drive_c/users/steamuser/AppData/Local/Bodycam/Saved/Config/Windows");
        fs::create_dir_all(&install).unwrap();
        fs::create_dir_all(&ini_dir).unwrap();
        fs::write(
            ini_dir.join("Engine.ini"),
            "[SystemSettings]\nAllowDLSSGSwapchain=1\n",
        )
        .unwrap();

        let other = make_game(&install, "Cyberpunk 2077", "1091500", None);
        let host = ReadOnly::new(None);
        let mut collector = Collector::new(&host);
        let mut config = Configuration {
            prefix: Some(prefix),
            ..Default::default()
        };
        collect(&mut collector, &other, &mut config);

        assert!(
            !config
                .game_declarations
                .contains_key("bodycam.saved.allow_dlssg_swapchain")
        );
    }
}
