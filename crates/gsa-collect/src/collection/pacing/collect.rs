//! Bounded allowlist projection of format facts. No shell or upstream code execution.
use super::*;
use crate::collection::{
    adapters::{Collector, Configuration},
    discovery::Paths,
    io::{Host, MAX_CONFIG},
    model::*,
};
use std::path::Path;

pub(super) const MAX_DECLARATIONS: usize = 128;
pub(super) const MAX_LINES: usize = 4096;

fn option(key: &str, mango: bool) -> Option<OptionKey> {
    use OptionKey::*;
    Some(match (mango, key) {
        (true, "fps_limit") => MangoFpsLimit,
        (true, "fps_limit_method") => MangoMethod,
        (true, "vsync") => MangoVsync,
        (true, "gl_vsync") => MangoGlVsync,
        (true, "vulkan_present_mode") => MangoPresentMode,
        (true, "preset") => MangoPreset,
        (false, "dxgi.maxFrameRate") => DxgiMaxFrameRate,
        (false, "d3d9.maxFrameRate") => D3d9MaxFrameRate,
        (false, "dxvk.maxFrameRate") => DxvkMaxFrameRate,
        (false, "dxgi.maxFrameLatency") => DxgiMaxFrameLatency,
        (false, "d3d9.maxFrameLatency") => D3d9MaxFrameLatency,
        (false, "dxgi.syncInterval") => DxgiSyncInterval,
        (false, "d3d9.presentInterval") => D3d9PresentInterval,
        (false, "dxvk.latencySleep") => DxvkLatencySleep,
        (false, "dxvk.disableNvLowLatency2") => DxvkDisableNvLowLatency2,
        _ => return None,
    })
}
fn value(option: OptionKey, raw: &str) -> Value {
    use OptionKey::*;
    let rates = |minimum: f64, list: bool| -> Option<Value> {
        let parts: Vec<_> = raw.split([',', '+']).collect();
        if parts.len() > if list { 32 } else { 1 } {
            return None;
        }
        let values: Option<Vec<f64>> = parts
            .into_iter()
            .map(|part| {
                let part = part.trim();
                if part.is_empty()
                    || !part
                        .bytes()
                        .all(|c| c.is_ascii_digit() || matches!(c, b'-' | b'.'))
                {
                    return None;
                }
                part.parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite() && *n >= minimum && *n <= 65536.0)
            })
            .collect();
        values.map(Value::Rates)
    };
    let integers = |minimum: i32, maximum: i32, list: bool| -> Option<Value> {
        let parts: Vec<_> = raw.split([',', '+']).collect();
        if parts.len() > if list { 32 } else { 1 } {
            return None;
        }
        parts
            .into_iter()
            .map(|p| {
                p.trim()
                    .parse::<i32>()
                    .ok()
                    .filter(|n| (minimum..=maximum).contains(n))
            })
            .collect::<Option<Vec<_>>>()
            .map(Value::Integers)
    };
    match option {
        MangoFpsLimit => rates(0.0, true),
        MangoFpsEnvironment => raw
            .parse::<u32>()
            .ok()
            .filter(|n| *n <= 65536)
            .map(|n| Value::Rates(vec![n.into()])),
        DxgiMaxFrameRate | D3d9MaxFrameRate | DxvkMaxFrameRate => rates(-65536.0, false),
        DxvkFpsEnvironment | Vkd3dFpsEnvironment => None, // parsed by environment::record
        MangoPreset => integers(-1, 65536, true),
        MangoVsync => integers(-1, 3, false),
        MangoGlVsync => integers(-2, 65536, false),
        DxgiMaxFrameLatency | D3d9MaxFrameLatency => integers(0, 16, false),
        DxgiSyncInterval | D3d9PresentInterval => integers(-1, 4, false),
        MangoMethod => match raw {
            "early" => Some(Value::Choice(Choice::Early)),
            "late" => Some(Value::Choice(Choice::Late)),
            _ => None,
        },
        MangoPresentMode => match raw {
            "fifo" => Some(Value::Choice(Choice::Fifo)),
            "fifo_relaxed" => Some(Value::Choice(Choice::Relaxed)),
            "immediate" => Some(Value::Choice(Choice::Immediate)),
            "mailbox" => Some(Value::Choice(Choice::Mailbox)),
            "shared_demand_refresh" => Some(Value::Choice(Choice::SharedDemandRefresh)),
            "shared_continuous_refresh" => Some(Value::Choice(Choice::SharedContinuousRefresh)),
            "fifo_latest_ready" => Some(Value::Choice(Choice::FifoLatestReady)),
            _ => None,
        },
        DxvkLatencySleep | DxvkDisableNvLowLatency2 => match raw.to_ascii_lowercase().as_str() {
            "auto" => Some(Value::Choice(Choice::Auto)),
            "true" => Some(Value::Choice(Choice::Enabled)),
            "false" => Some(Value::Choice(Choice::Disabled)),
            _ => None,
        },
    }
    .unwrap_or(Value::Unknown)
}

// Delimiters are format syntax, never shell syntax. Escapes are accepted only for
// MangoHud's documented option delimiters. Unsupported input yields no partial layer.
fn mango_environment(raw: &str) -> Result<Vec<String>, CollectionIssue> {
    let mut parts = vec![String::new()];
    let mut escaped = false;
    for c in raw.chars() {
        if escaped {
            if !matches!(c, ',' | ':' | ';' | '=') {
                return Err(CollectionIssue::UnsupportedFormat);
            }
            let Some(last) = parts.last_mut() else {
                return Err(CollectionIssue::UnsupportedFormat);
            };
            last.push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if matches!(c, ',' | ':' | ';') {
            if parts.len() >= MAX_LINES {
                return Err(CollectionIssue::Limit);
            }
            parts.push(String::new());
        } else {
            let Some(last) = parts.last_mut() else {
                return Err(CollectionIssue::UnsupportedFormat);
            };
            last.push(c);
        }
    }
    if escaped {
        return Err(CollectionIssue::UnsupportedFormat);
    }
    Ok(parts)
}

pub(super) fn parse(
    raw: &str,
    source: Source,
    executable: Option<&str>,
) -> Result<(Vec<Declaration>, bool), CollectionIssue> {
    if raw.len() as u64 > MAX_CONFIG || raw.contains('\0') {
        return Err(CollectionIssue::TooLarge);
    }
    let mango = source.mango();
    let inline = matches!(source, Source::MangoEnvironment | Source::DxvkEnvironment);
    if inline && raw.contains(['\r', '\n']) {
        return Err(CollectionIssue::UnsupportedFormat);
    }
    let lines: Vec<String> = match source {
        Source::MangoEnvironment => mango_environment(raw)?,
        Source::DxvkEnvironment => raw.split(';').map(str::to_owned).collect(),
        _ => raw.lines().map(str::to_owned).collect(),
    };
    if lines.len() > MAX_LINES {
        return Err(CollectionIssue::Limit);
    }
    let mut result = Vec::new();
    let mut section = 0;
    let mut scope = Scope::Global;
    let mut read_cfg = false;
    for line in &lines {
        let line = if mango && !inline {
            line.split('#').next().unwrap_or("")
        } else {
            line.as_str()
        }
        .trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if !mango && line.starts_with('[') {
            let Some(name) = line.strip_prefix('[').and_then(|v| v.strip_suffix(']')) else {
                return Err(CollectionIssue::UnsupportedFormat);
            };
            section += 1;
            if section > 128 {
                return Err(CollectionIssue::Limit);
            }
            scope = match executable {
                Some(exe) if name == exe => Scope::MatchingExecutable,
                Some(_) => Scope::OtherExecutable,
                None => Scope::UnknownExecutable,
            };
            continue;
        }
        let (key, raw_value) = match line.split_once('=') {
            Some((key, value)) => (key.trim(), value.trim()),
            None if mango => (line, "1"),
            None => return Err(CollectionIssue::UnsupportedFormat),
        };
        if !key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.'))
            || key.is_empty()
        {
            return Err(CollectionIssue::UnsupportedFormat);
        }
        if source == Source::MangoEnvironment && key == "read_cfg" {
            read_cfg = match raw_value {
                "1" => true,
                "0" => false,
                _ => return Err(CollectionIssue::UnsupportedFormat),
            };
        }
        let Some(option) = option(key, mango) else {
            continue;
        };
        let raw_value = if mango {
            raw_value
        } else {
            // Numeric/tri-state subset only; trailing whitespace comments are allowed.
            let token = raw_value.split_whitespace().next().unwrap_or("");
            if token.starts_with('"') {
                token
                    .strip_prefix('"')
                    .and_then(|v| v.strip_suffix('"'))
                    .ok_or(CollectionIssue::UnsupportedFormat)?
            } else {
                token
            }
        };
        if result.len() >= MAX_DECLARATIONS {
            return Err(CollectionIssue::Limit);
        }
        result.push(Declaration {
            option,
            value: value(option, raw_value),
            section,
            scope,
        });
    }
    Ok((result, read_cfg))
}

fn layer(
    raw: &[u8],
    source: Source,
    selection: Selection,
    executable: Option<&str>,
) -> (Layer, bool) {
    let parsed = std::str::from_utf8(raw)
        .map_err(|_| CollectionIssue::UnsupportedFormat)
        .and_then(|text| parse(text, source, executable));
    let (declarations, read_cfg, issue) = match parsed {
        Ok((declarations, read_cfg)) => (declarations, read_cfg, None),
        Err(issue) => (vec![], false, Some(issue)),
    };
    (
        Layer {
            source,
            origin: None,
            preset: None,
            selection,
            declarations,
            issue,
        },
        read_cfg,
    )
}

fn file<H: Host>(
    c: &mut Collector<'_, H>,
    layers: &mut Vec<Layer>,
    path: &Path,
    source: Source,
    selection: Selection,
    executable: Option<&str>,
    required: bool,
) {
    let read = if required {
        c.bytes(path, Area::Tools, source.id()).map(Some)
    } else {
        c.optional_bytes(path, Area::Tools, source.id())
    };
    let result = match read {
        Ok(Some(bytes)) => layer(&bytes, source, selection, executable).0,
        Ok(None) => return,
        Err(issue) => {
            layers.push(Layer {
                source,
                origin: None,
                preset: None,
                selection,
                declarations: vec![],
                issue: Some(issue),
            });
            return;
        }
    };
    if let Some(issue) = result.issue {
        gap(&mut c.gaps, Area::Tools, source.id(), issue);
    }
    layers.push(result);
}
fn explicit<H: Host>(
    c: &mut Collector<'_, H>,
    config: &mut Configuration,
    game: &Game,
    key: &str,
    source: Source,
) -> bool {
    let selection = if game.instance.installation == InstallationKind::Flatpak {
        Selection::Candidate
    } else {
        Selection::Configured
    };
    if let Some(path) = config.tool_paths.get(key) {
        file(
            c,
            &mut config.pacing,
            path,
            source,
            selection,
            game.executable
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str()),
            true,
        );
        true
    } else if let Some(issue) = config.path_issues.get(key) {
        config.pacing.push(Layer {
            source,
            origin: None,
            preset: None,
            selection,
            declarations: vec![],
            issue: Some(*issue),
        });
        gap(&mut c.gaps, Area::Tools, source.id(), *issue);
        true
    } else {
        false
    }
}

#[doc(hidden)]
pub fn collect<H: Host>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    game: &Game,
    config: &mut Configuration,
) {
    config.pacing.clear();
    let launch_unresolved = game.instance.installation == InstallationKind::Flatpak
        || config.chain.status == ChainStatus::Unsupported
        || config.profile.diagnostics.iter().any(|d| {
            matches!(
                d,
                gsa_core::model::Diagnostic::InputTooLarge
                    | gsa_core::model::Diagnostic::UnsupportedLaunchSyntax
                    | gsa_core::model::Diagnostic::WrapperEffectsUnverified
            )
        });
    for mut layer in config.pacing_environment.iter().cloned() {
        if (config.native_scope() || launch_unresolved) && layer.selection == Selection::Configured
        {
            layer.selection = Selection::Candidate;
        }
        if let Some(issue) = layer.issue {
            gap(&mut c.gaps, Area::Tools, layer.source.id(), issue);
        }
        config.pacing.push(layer);
    }
    let mango_env = config.tool_environment.get("MANGOHUD_CONFIG").map(|raw| {
        let mut built = layer(
            raw.as_bytes(),
            Source::MangoEnvironment,
            Selection::Configured,
            None,
        );
        built.0.origin = config
            .tool_environment_sources
            .get("MANGOHUD_CONFIG")
            .and_then(|s| Origin::parse(s));
        built
    });
    let load_files = mango_env
        .as_ref()
        .is_none_or(|(l, read)| l.issue.is_none() && *read);
    if load_files {
        if !explicit(
            c,
            config,
            game,
            "MANGOHUD_CONFIGFILE",
            Source::MangoExplicit,
        ) && game.instance.installation == InstallationKind::Native
        {
            let config_root = c
                .host
                .resolve_root(&paths.config)
                .unwrap_or_else(|_| paths.config.clone());
            let etc_root = c
                .host
                .resolve_root(&paths.etc)
                .unwrap_or_else(|_| paths.etc.clone());
            for (path, source) in [
                (
                    config_root.join("MangoHud/MangoHud.conf"),
                    Source::MangoGlobal,
                ),
                (etc_root.join("MangoHud.conf"), Source::MangoSystem),
            ] {
                file(
                    c,
                    &mut config.pacing,
                    &path,
                    source,
                    Selection::Candidate,
                    None,
                    false,
                );
            }
            if let Some(executable) = game
                .executable
                .as_ref()
                .filter(|p| gsa_storage::physical_syntax(p))
            {
                if let Some(parent) = executable.parent() {
                    file(
                        c,
                        &mut config.pacing,
                        &parent.join("MangoHud.conf"),
                        Source::MangoExecutableDirectory,
                        Selection::Candidate,
                        None,
                        false,
                    );
                }
                if let Some(name) = executable
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|n| n.len() <= 255 && !n.contains(['\\', ':']))
                {
                    let name = if config.native_scope() {
                        Some(name.to_owned())
                    } else if config.execution.platform == LaunchPlatform::Windows {
                        name.strip_suffix(".exe").map(|n| format!("wine-{n}"))
                    } else {
                        None
                    };
                    if let Some(name) = name {
                        file(
                            c,
                            &mut config.pacing,
                            &config_root.join("MangoHud").join(format!("{name}.conf")),
                            Source::MangoApplication,
                            Selection::Candidate,
                            None,
                            false,
                        );
                    }
                }
            }
        }
    } else if config.tool_sources.contains_key("MANGOHUD_CONFIGFILE") {
        let issue = mango_env.as_ref().and_then(|(layer, _)| layer.issue);
        config.pacing.push(Layer {
            source: Source::MangoExplicit,
            origin: None,
            preset: None,
            selection: if issue.is_some() {
                Selection::Candidate
            } else {
                Selection::Bypassed
            },
            declarations: vec![],
            issue,
        });
    }
    if let Some((layer, _)) = mango_env {
        if let Some(issue) = layer.issue {
            gap(&mut c.gaps, Area::Tools, layer.source.id(), issue);
        }
        config.pacing.push(layer);
    }
    if let Some(raw) = config.tool_environment.get("MANGOHUD_FPS_LIMIT") {
        config.pacing.push(Layer {
            source: Source::MangoFpsEnvironment,
            origin: config
                .tool_environment_sources
                .get("MANGOHUD_FPS_LIMIT")
                .and_then(|s| Origin::parse(s)),
            preset: None,
            selection: Selection::Configured,
            declarations: vec![Declaration {
                option: OptionKey::MangoFpsEnvironment,
                value: value(OptionKey::MangoFpsEnvironment, raw),
                section: 0,
                scope: Scope::Global,
            }],
            issue: None,
        });
    }
    if !config.native_scope() {
        if !explicit(c, config, game, "DXVK_CONFIG_FILE", Source::DxvkExplicit) {
            file(
                c,
                &mut config.pacing,
                &game.installation.join("dxvk.conf"),
                Source::DxvkInstallationCandidate,
                Selection::Candidate,
                game.executable
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .and_then(|n| n.to_str()),
                false,
            );
        }
        if let Some(raw) = config.tool_environment.get("DXVK_CONFIG") {
            let mut layer = layer(
                raw.as_bytes(),
                Source::DxvkEnvironment,
                Selection::Configured,
                game.executable
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .and_then(|n| n.to_str()),
            )
            .0;
            layer.origin = config
                .tool_environment_sources
                .get("DXVK_CONFIG")
                .and_then(|s| Origin::parse(s));
            if let Some(issue) = layer.issue {
                gap(&mut c.gaps, Area::Tools, layer.source.id(), issue);
            }
            config.pacing.push(layer);
        }
    }
    super::presets::collect(c, paths, game, config);
    if launch_unresolved {
        for layer in &mut config.pacing {
            if layer.selection == Selection::Configured {
                layer.selection = Selection::Candidate;
            }
        }
    }
    gap(
        &mut c.gaps,
        Area::Tools,
        "pacing.versions_renderer_and_runtime",
        CollectionIssue::NotCollected,
    );
    if game.instance.installation == InstallationKind::Flatpak {
        gap(
            &mut c.gaps,
            Area::Tools,
            "pacing.container_file_visibility",
            CollectionIssue::NotCollected,
        );
    }
    if config.pacing.iter().any(super::is_cleanup_eligible_layer) {
        config.tools.insert(
            "pacing.fps_cleanup_eligible".into(),
            gsa_core::model::SettingValue::Boolean(true),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::{
        adapters::Configuration,
        chain,
        discovery::Paths,
        model::{Game, Instance, IntegrationPolicy, LaunchPlatform, Launcher},
        test_fixtures::Memory,
    };
    use gsa_core::model::SettingValue;
    use std::path::PathBuf;

    #[test]
    fn bgmod_conf_mango_env_preserves_goverlay_origin_and_cleanup_eligibility() {
        let mut host = Memory::default();
        let paths = Paths {
            home: PathBuf::from("/home/u"),
            config: PathBuf::from("/home/u/.config"),
            data: PathBuf::from("/home/u/.local/share"),
            sys: PathBuf::from("/sys"),
            proc: PathBuf::from("/proc"),
            share: PathBuf::from("/usr/share"),
            etc: PathBuf::from("/etc"),
        };
        host.put("/fixture/game/bgmod", "#!/bin/sh\n");
        host.executable_modes
            .insert(PathBuf::from("/fixture/game/bgmod"), true);
        host.put(
            "/fixture/game/bgmod.conf",
            "[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nMANGOHUD_CONFIG=fps_limit=60,no_display\nMANGOHUD_FPS_LIMIT=60\n",
        );

        let game = Game {
            key: "steam-12345".into(),
            title: "Bgmod Test".into(),
            instance: Instance {
                id: "steam-native".into(),
                launcher: Launcher::Steam,
                installation: InstallationKind::Native,
                policy: IntegrationPolicy::Enabled,
                detected: true,
                format: "steam-keyvalues1-subset".into(),
            },
            installation: PathBuf::from("/fixture/game"),
            launcher_root: PathBuf::from("/fixture/steam"),
            config_root: PathBuf::from("/fixture/steam"),
            index: PathBuf::from("/fixture/steam/steamapps/appmanifest_12345.acf"),
            local_id: "12345".into(),
            executable: Some(PathBuf::from("/fixture/game/game.exe")),
            build: None,
            support_tool: false,
            library_index: None,
        };

        let mut config = Configuration::default();
        config.execution.platform = LaunchPlatform::Windows;
        let mut c = Collector::with_paths(&host, &paths, &game.key);
        chain::collect(
            &mut c,
            &mut config,
            "./bgmod %command%",
            &game.installation,
            "steam.launch_options",
        );
        collect(&mut c, &paths, &game, &mut config);

        let mango_env = config
            .pacing
            .iter()
            .find(|l| l.source == Source::MangoEnvironment)
            .expect("MangoEnvironment layer");
        assert_eq!(mango_env.origin, Some(Origin::GoverlayConfig));

        let mango_fps = config
            .pacing
            .iter()
            .find(|l| l.source == Source::MangoFpsEnvironment)
            .expect("MangoFpsEnvironment layer");
        assert_eq!(mango_fps.origin, Some(Origin::GoverlayConfig));

        assert_eq!(
            config.tools.get("pacing.fps_cleanup_eligible"),
            Some(&SettingValue::Boolean(true))
        );
    }
}
