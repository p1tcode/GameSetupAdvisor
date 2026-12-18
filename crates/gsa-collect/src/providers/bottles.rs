use super::LauncherProvider;
use crate::collection::{
    adapters::{self, Collector, Configuration},
    discovery::{self, Candidate, Paths, Policies},
    formats,
    host_snapshot::HostSnapshot,
    io::{Host, Kind},
    launcher_config::{
        self, ControlSource, EnvironmentOrder, LauncherConfiguration, LauncherControl,
    },
    model::*,
};
use gsa_core::model::SettingValue;
use serde_json::Value;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

pub struct BottlesProvider;

impl LauncherProvider for BottlesProvider {
    fn launcher(&self) -> Launcher {
        Launcher::Bottles
    }

    fn discover(
        &self,
        host: &dyn Host,
        paths: &Paths,
        policies: &Policies,
        games: &mut Vec<Game>,
        instances: &mut Vec<Instance>,
        gaps: &mut Vec<Gap>,
    ) {
        for flatpak in [false, true] {
            let id = if flatpak {
                "bottles-flatpak"
            } else {
                "bottles-native"
            };
            let policy = policies.get(id).copied().unwrap_or(IntegrationPolicy::Auto);
            let mut instance = Instance {
                id: id.into(),
                launcher: Launcher::Bottles,
                installation: if flatpak {
                    InstallationKind::Flatpak
                } else {
                    InstallationKind::Native
                },
                policy,
                detected: false,
                format: "bottles-bottle-yml-subset".into(),
            };
            if policy == IntegrationPolicy::Disabled {
                instances.push(instance);
                continue;
            }
            let candidates = if flatpak {
                vec![
                    paths
                        .home
                        .join(".var/app/com.usebottles.bottles/data/bottles/bottles"),
                ]
            } else {
                vec![
                    paths.data.join("bottles/bottles"),
                    paths.home.join(".local/share/bottles/bottles"),
                ]
            };
            let mut seen = BTreeSet::new();
            for candidate in candidates {
                let root = match host.resolve_root(&candidate) {
                    Ok(root) => root,
                    Err(CollectionIssue::Missing) => continue,
                    Err(issue) => {
                        gap(gaps, Area::Discovery, &instance.id, issue);
                        continue;
                    }
                };
                if !seen.insert(root.clone()) {
                    continue;
                }
                instance.detected = true;
                if let Err(issue) = discover_root(host, &instance, &root, games, gaps) {
                    gap(gaps, Area::Discovery, &instance.id, issue);
                }
            }
            if !instance.detected && policy == IntegrationPolicy::Enabled {
                gap(
                    gaps,
                    Area::Discovery,
                    &instance.id,
                    CollectionIssue::Missing,
                );
            }
            instances.push(instance);
        }
    }

    fn collect_config<'a>(
        &self,
        c: &mut Collector<'a, dyn Host + 'a>,
        _paths: &Paths,
        game: &Game,
        config: &mut Configuration,
        _snapshot: Option<&HostSnapshot>,
    ) -> Result<(), CollectionIssue> {
        collect_bottle_program(c, game, config)
    }

    #[cfg(feature = "desktop")]
    fn artwork_candidates(&self, _host: &dyn Host, root: &Path, id: &str) -> Vec<PathBuf> {
        let prog_id = id.split_once(':').map(|(_, p)| p).unwrap_or(id);
        vec![
            root.join("grid").join(format!("{prog_id}.jpg")),
            root.join("grid").join(format!("{prog_id}.png")),
            root.join("icons").join(format!("{prog_id}.png")),
        ]
    }
}

fn resolve_bottle_path(bottle_dir: &Path, raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed
        .strip_prefix("C:\\")
        .or_else(|| trimmed.strip_prefix("c:\\"))
        .or_else(|| trimmed.strip_prefix("C:/"))
        .or_else(|| trimmed.strip_prefix("c:/"))
    {
        let rel = rest.replace('\\', "/");
        if rel.is_empty() || rel.split('/').any(|seg| matches!(seg, "" | "." | "..")) {
            return None;
        }
        return Some(bottle_dir.join("drive_c").join(rel));
    }
    let path = PathBuf::from(trimmed);
    gsa_storage::physical_syntax(&path).then_some(path)
}

fn discover_root(
    host: &dyn Host,
    instance: &Instance,
    bottles_dir: &Path,
    games: &mut Vec<Game>,
    gaps: &mut Vec<Gap>,
) -> Result<(), CollectionIssue> {
    for entry in host.list(bottles_dir)? {
        if entry.kind != Kind::Directory {
            continue;
        }
        let Some(bottle_name) = entry.name.to_str() else {
            continue;
        };
        if bottle_name.is_empty() || matches!(bottle_name, "." | "..") {
            continue;
        }
        let bottle_dir = bottles_dir.join(bottle_name);
        let yml_path = bottle_dir.join("bottle.yml");
        let doc = match discovery::document(host, &yml_path, "yaml") {
            Ok(doc) => doc,
            Err(CollectionIssue::Missing) => continue,
            Err(issue) => {
                gap(gaps, Area::Discovery, "bottles.bottle", issue);
                continue;
            }
        };
        let Some(programs) = doc.get("External_Programs").and_then(Value::as_object) else {
            continue;
        };
        for (prog_id, prog) in programs {
            if prog.get("removed").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            let result = (|| {
                if prog_id.is_empty() || prog_id.contains(['/', '\\']) {
                    return Err(CollectionIssue::UnsafePath);
                }
                let raw_path = formats::string(prog, &["path"])
                    .filter(|s| !s.is_empty())
                    .ok_or(CollectionIssue::UnsupportedFormat)?;
                let exe = resolve_bottle_path(&bottle_dir, raw_path)
                    .ok_or(CollectionIssue::UnsafePath)?;
                let folder = formats::string(prog, &["folder"])
                    .and_then(|f| resolve_bottle_path(&bottle_dir, f))
                    .or_else(|| exe.parent().map(Path::to_owned))
                    .ok_or(CollectionIssue::UnsafePath)?;
                let executable = exe.starts_with(&folder).then_some(exe);
                let title = formats::string(prog, &["name"])
                    .filter(|t| !t.is_empty())
                    .unwrap_or("Bottles program");
                let local_id = format!("{bottle_name}:{prog_id}");
                discovery::add(
                    games,
                    instance,
                    bottles_dir,
                    &bottle_dir,
                    &yml_path,
                    Candidate {
                        id: &local_id,
                        name: title,
                        installation: folder,
                        executable,
                        build: None,
                    },
                )
            })();
            if let Err(issue) = result {
                gap(gaps, Area::Discovery, "bottles.bottle", issue);
            }
        }
    }
    Ok(())
}

fn collect_bottle_program<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    game: &Game,
    config: &mut Configuration,
) -> Result<(), CollectionIssue> {
    config.identity_changed = true;
    let doc = c.doc(&game.index, Area::Launcher, "bottles.bottle", "yaml")?;
    let (_, prog_id) = game
        .local_id
        .split_once(':')
        .ok_or(CollectionIssue::UnsupportedFormat)?;
    let prog = doc
        .get("External_Programs")
        .and_then(Value::as_object)
        .and_then(|m| m.get(prog_id))
        .ok_or(CollectionIssue::Changed)?;
    if prog.get("removed").and_then(Value::as_bool) == Some(true) {
        return Err(CollectionIssue::Changed);
    }
    let bottle_dir = game.config_root.clone();
    let raw_path = formats::string(prog, &["path"]).ok_or(CollectionIssue::UnsupportedFormat)?;
    let exe = resolve_bottle_path(&bottle_dir, raw_path).ok_or(CollectionIssue::UnsafePath)?;
    let folder = formats::string(prog, &["folder"])
        .and_then(|f| resolve_bottle_path(&bottle_dir, f))
        .or_else(|| exe.parent().map(Path::to_owned))
        .ok_or(CollectionIssue::UnsafePath)?;
    if folder != game.installation || exe.starts_with(&folder).then_some(exe) != game.executable {
        return Err(CollectionIssue::Changed);
    }
    config.identity_changed = false;
    config.launcher_configuration =
        Some(LauncherConfiguration::new(EnvironmentOrder::BottlesBottle));
    config.prefix = Some(bottle_dir.clone());
    config.execution = Execution {
        platform: LaunchPlatform::Windows,
        compatibility: CompatibilityKind::WindowsCompatibility,
        source: Some("bottles.bottle.runner".into()),
        steam_runtime: None,
    };

    if let Some(runner_name) = formats::string(&doc, &["Runner"])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let safe_segment = !matches!(runner_name, "." | "..")
            && !runner_name
                .chars()
                .any(|ch| ch.is_control() || matches!(ch, '/' | '\\' | '\0'));
        let runner_root = safe_segment
            .then(|| {
                game.launcher_root
                    .parent()
                    .map(|base| base.join("runners").join(runner_name))
            })
            .flatten()
            .filter(|p| gsa_storage::physical_syntax(p));
        let found = runner_root
            .as_deref()
            .and_then(|p| c.host.resolve_root(p).ok());
        let display_name = crate::collection::steam::sanitize_runner_display_name(runner_name)
            .unwrap_or_else(|| "Custom/other runner".into());
        config.runner_selection = Some(RunnerSelection {
            name: display_name,
            source: "bottles.bottle.runner".into(),
            installation_found: found.is_some(),
        });
        if let Some(root) = found {
            config.runner = Some(root);
        }
    }

    if let Some(arch) = formats::string(&doc, &["Arch"]).map(str::trim) {
        match arch.to_ascii_lowercase().as_str() {
            "win32" => {
                config
                    .game_declarations
                    .insert("bottles.arch".into(), SettingValue::Integer(32));
                config
                    .tools
                    .insert("bottles.arch_win32".into(), SettingValue::Boolean(true));
            }
            "win64" => {
                config
                    .game_declarations
                    .insert("bottles.arch".into(), SettingValue::Integer(64));
                config
                    .tools
                    .insert("bottles.arch_win32".into(), SettingValue::Boolean(false));
            }
            _ => {}
        }
    }

    if let Some(params) = doc.get("Parameters").and_then(Value::as_object) {
        if let Some(env_map) = params.get("environment_variables") {
            adapters::env(
                config,
                &adapters::map_env(Some(env_map))?,
                "bottles.environment",
            );
        }
        if let Some(sync) = params.get("sync").and_then(Value::as_str) {
            match sync.trim().to_ascii_lowercase().as_str() {
                "esync" => adapters::env(config, &["WINEESYNC=1".into()], "bottles.bottle"),
                "fsync" => adapters::env(config, &["WINEFSYNC=1".into()], "bottles.bottle"),
                "ntsync" => {
                    adapters::env(config, &["PROTON_USE_NTSYNC=1".into()], "bottles.bottle")
                }
                "wine" => adapters::env(
                    config,
                    &["PROTON_NO_ESYNC=1".into(), "PROTON_NO_FSYNC=1".into()],
                    "bottles.bottle",
                ),
                _ => {}
            }
        }
        if params.get("discrete_gpu").and_then(Value::as_bool) == Some(true) {
            adapters::env(config, &["DRI_PRIME=1".into()], "bottles.bottle");
        }
        for (param_key, tool_key) in [
            ("dxvk", "bottles.dxvk"),
            ("vkd3d", "bottles.vkd3d"),
            ("dxvk_nvapi", "bottles.nvapi"),
            ("fsr", "bottles.fsr"),
        ] {
            if let Some(b) = params.get(param_key).and_then(Value::as_bool) {
                config
                    .tools
                    .insert(tool_key.into(), SettingValue::Boolean(b));
            }
        }
        for key in [
            LauncherControl::GameMode,
            LauncherControl::MangoHud,
            LauncherControl::Gamescope,
        ] {
            launcher_config::control(
                config,
                key,
                params.get(key.field(Launcher::Bottles)),
                ControlSource::BottlesBottle,
            );
        }
    }

    if let Some(top_env) = doc.get("Environment_Variables") {
        adapters::env(
            config,
            &adapters::map_env(Some(top_env))?,
            "bottles.environment",
        );
    }

    if let Some(args) = formats::string(prog, &["arguments"])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        && let Some(arg_tokens) = gsa_core::launch::tokens_detail(args)
    {
        for tok in arg_tokens {
            if crate::collection::chain::safe_trailing_arg(&tok.text, tok.plain)
                && config.chain.trailing_args.len() < 32
                && !config.chain.trailing_args.contains(&tok.text)
            {
                config.chain.trailing_args.push(tok.text);
            } else {
                config.chain.omitted_trailing_args = true;
            }
        }
    }

    Ok(())
}
