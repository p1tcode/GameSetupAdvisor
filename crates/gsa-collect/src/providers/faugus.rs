use super::LauncherProvider;
use crate::{
    collection::{
        adapters::{self, Collector, Configuration},
        discovery::{self, Candidate, Paths, Policies},
        formats,
        host_snapshot::HostSnapshot,
        io::{Host, Kind},
        launcher_config::{
            self, ControlSource, EnvironmentOrder, LauncherConfiguration, LauncherControl,
        },
        model::*,
        steam::sanitize_runner_display_name,
    },
    guard::physical_syntax,
    launcher_setup::LauncherTarget,
};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

pub struct FaugusProvider;

impl LauncherProvider for FaugusProvider {
    fn launcher(&self) -> Launcher {
        Launcher::Faugus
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
                "faugus-flatpak"
            } else {
                "faugus-native"
            };
            let policy = policies.get(id).copied().unwrap_or(IntegrationPolicy::Auto);
            let mut instance = Instance {
                id: id.into(),
                launcher: Launcher::Faugus,
                installation: if flatpak {
                    InstallationKind::Flatpak
                } else {
                    InstallationKind::Native
                },
                policy,
                detected: false,
                format: "faugus-2.5.4-2.5.5-subset".into(),
            };
            if policy == IntegrationPolicy::Disabled {
                instances.push(instance);
                continue;
            }
            let base = paths.home.join(".var/app/io.github.Faugus.faugus-launcher");
            let config = if flatpak {
                base.join("config")
            } else {
                paths.config.clone()
            };
            let data = if flatpak {
                base.join("data")
            } else {
                paths.data.clone()
            };
            let mut seen = BTreeSet::new();
            for candidate in [data.join("faugus-launcher")] {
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
                let config_root = host
                    .resolve_root(&config.join("faugus-launcher"))
                    .unwrap_or_else(|_| config.join("faugus-launcher"));
                if let Err(issue) = discover_root(host, &instance, &root, &config_root, games) {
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
        paths: &Paths,
        game: &Game,
        config: &mut Configuration,
        _snapshot: Option<&HostSnapshot>,
    ) -> Result<(), CollectionIssue> {
        collect_faugus(c, paths, game, config)
    }

    #[cfg(feature = "desktop")]
    fn artwork_candidates(&self, _host: &dyn Host, root: &Path, id: &str) -> Vec<PathBuf> {
        vec![root.join("covers").join(format!("{id}.png"))]
    }

    #[cfg(feature = "desktop")]
    fn banner_candidates(&self, _host: &dyn Host, root: &Path, id: &str) -> Vec<PathBuf> {
        vec![
            root.join("banners").join(format!("{id}.png")),
            root.join("banners").join(format!("{id}.jpg")),
            root.join("covers").join(format!("{id}.png")),
        ]
    }

    fn setup_gsa_run(&self, game: &Game) -> Option<LauncherTarget> {
        if game.instance.installation != InstallationKind::Native {
            return None;
        }
        if !game.local_id.is_empty() && physical_syntax(&game.index) {
            Some(LauncherTarget::Faugus {
                local_id: game.local_id.clone(),
                games_json: game.index.clone(),
            })
        } else {
            None
        }
    }
}

fn discover_root(
    host: &dyn Host,
    instance: &Instance,
    root: &Path,
    config: &Path,
    games: &mut Vec<Game>,
) -> Result<(), CollectionIssue> {
    let index = root.join("games.json");
    let value = discovery::document(host, &index, "json")?;
    for game in value.as_array().ok_or(CollectionIssue::UnsupportedFormat)? {
        let id = formats::string(game, &["gameid"]).ok_or(CollectionIssue::UnsupportedFormat)?;
        let exe = PathBuf::from(
            formats::string(game, &["path"]).ok_or(CollectionIssue::UnsupportedFormat)?,
        );
        let dir = exe.parent().ok_or(CollectionIssue::UnsafePath)?.to_owned();
        discovery::add(
            games,
            instance,
            root,
            config,
            &index,
            Candidate {
                id,
                name: formats::string(game, &["title"]).unwrap_or("Faugus game"),
                installation: dir,
                executable: Some(exe),
                build: None,
            },
        )?;
    }
    Ok(())
}

fn collect_faugus<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    game: &Game,
    config: &mut Configuration,
) -> Result<(), CollectionIssue> {
    config.launcher_configuration = Some(LauncherConfiguration::new(
        EnvironmentOrder::FaugusGlobalLast,
    ));
    config.identity_changed = true;
    let index = c.doc(&game.index, Area::Launcher, "faugus.game", "json")?;
    let selected: Vec<_> = index
        .as_array()
        .ok_or(CollectionIssue::UnsupportedFormat)?
        .iter()
        .filter(|v| formats::string(v, &["gameid"]) == Some(&game.local_id))
        .collect();
    if selected.len() != 1 {
        return Err(CollectionIssue::Ambiguous);
    }
    let selected = selected[0];
    if adapters::path(formats::string(selected, &["path"])) != game.executable {
        return Err(CollectionIssue::Changed);
    }
    config.identity_changed = false;
    let global = match c.doc(
        &game.config_root.join("config.json"),
        Area::Launcher,
        "faugus.global",
        "json",
    ) {
        Ok(value) => value,
        Err(CollectionIssue::Missing) => Value::Null,
        Err(issue) => return Err(issue),
    };
    let faugus_flag_on = |doc: &Value, field: &str| {
        doc.get(field).and_then(Value::as_bool) == Some(true)
            || matches!(
                formats::string(doc, &[field]),
                Some("True" | "true" | "TRUE")
            )
    };
    for (field, key) in [
        ("wayland-driver", "PROTON_ENABLE_WAYLAND"),
        ("wow64-enabled", "PROTON_USE_WOW64"),
    ] {
        if faugus_flag_on(&global, field) {
            adapters::env(config, &[format!("{key}=1")], "faugus.global_settings");
        }
    }
    if formats::string(selected, &["sdl_enabled"]) == Some("sdl_enabled")
        || selected.get("sdl_enabled").and_then(Value::as_bool) == Some(true)
    {
        adapters::env(
            config,
            &["PROTON_PREFER_SDL=1".into()],
            "faugus.game_settings",
        );
    }
    let launch = formats::string(selected, &["launch_arguments"])
        .unwrap_or("")
        .replace(['\n', '\r'], " ");
    crate::collection::chain::collect_faugus_arguments(
        c,
        config,
        &launch,
        &game.installation,
        "faugus.launch_arguments",
    );
    match c.doc(
        &game.config_root.join("envar.json"),
        Area::Launcher,
        "faugus.environment",
        "json",
    ) {
        Ok(value) => {
            let assignments = value
                .as_array()
                .ok_or(CollectionIssue::UnsupportedFormat)?
                .iter()
                .map(|v| {
                    v.as_str()
                        .map(|s| {
                            s.split_once('=')
                                .map(|(k, v)| format!("{}={}", k.trim(), v.trim()))
                                .unwrap_or_default()
                        })
                        .ok_or(CollectionIssue::UnsupportedFormat)
                })
                .collect::<Result<Vec<_>, _>>()?;
            adapters::env(
                config,
                &assignments
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>(),
                "faugus.environment",
            );
        }
        Err(CollectionIssue::Missing) => {}
        Err(issue) => return Err(issue),
    }
    for field in ["pre_launch", "post_launch", "addapp"] {
        if formats::string(selected, &[field]).is_some_and(|v| !v.is_empty()) {
            adapters::unclear(config);
        }
    }
    if faugus_flag_on(selected, "addapp_enabled")
        || formats::string(selected, &["addapp_enabled"])
            .is_some_and(|v| !v.is_empty() && !matches!(v, "False" | "false" | "FALSE" | "0"))
    {
        adapters::unclear(config);
    }
    config.prefix = adapters::path(formats::string(selected, &["prefix"]));
    for key in [LauncherControl::MangoHud, LauncherControl::GameMode] {
        let field = key.field(Launcher::Faugus);
        launcher_config::control(config, key, selected.get(field), ControlSource::FaugusGame);
    }
    let selected_runner = formats::string(selected, &["runner"]).unwrap_or("");
    let runner = if selected_runner == "Default" {
        formats::string(&global, &["default-runner"]).unwrap_or("")
    } else {
        selected_runner
    };
    if runner == "Linux-Native" && !config.tool_sources.contains_key("PROTONPATH") {
        config.execution = Execution {
            platform: LaunchPlatform::NativeLinux,
            compatibility: CompatibilityKind::Unknown,
            source: Some("faugus.game.runner".into()),
            steam_runtime: None,
        };
        config.prefix = None;
    } else if runner != "Steam" || config.tool_sources.contains_key("PROTONPATH") {
        config.execution = Execution {
            platform: LaunchPlatform::Windows,
            compatibility: CompatibilityKind::WindowsCompatibility,
            source: Some("faugus.game.runner".into()),
            steam_runtime: None,
        };
    }
    config.runner = if runner == "Linux-Native" || runner == "Steam" {
        None
    } else if runner == "Proton-CachyOS (System)" {
        c.host
            .resolve_root(
                &paths
                    .share
                    .join("steam/compatibilitytools.d/proton-cachyos-slr"),
            )
            .or_else(|_| {
                c.host.resolve_root(
                    &paths
                        .share
                        .join("steam/compatibilitytools.d/proton-cachyos"),
                )
            })
            .ok()
    } else if let Some(root) = adapters::path(Some(runner)) {
        c.host.resolve_root(&root).ok()
    } else if runner.is_empty() || runner == "Default" {
        None
    } else {
        resolve_faugus_named_runner(c, paths, runner)
    };
    if let Some(name) = sanitize_runner_display_name(runner)
        && !matches!(runner, "Default" | "Steam" | "Linux-Native")
    {
        config.runner_selection = Some(RunnerSelection {
            name,
            source: if selected_runner == "Default" {
                "faugus.global.default_runner".into()
            } else {
                "faugus.game.runner".into()
            },
            installation_found: config.runner.is_some(),
        });
    }
    Ok(())
}

fn resolve_faugus_named_runner<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    runner: &str,
) -> Option<PathBuf> {
    if runner.contains(['/', '\\', '\0']) || runner == "." || runner == ".." {
        return None;
    }
    let clean = runner.strip_suffix(" (System)").unwrap_or(runner).trim();
    let lower_clean = clean.to_ascii_lowercase();
    let mut search_dirs = Vec::new();
    for steam_root in discovery::steam_roots(paths, InstallationKind::Native)
        .into_iter()
        .chain(discovery::steam_roots(paths, InstallationKind::Flatpak))
        .chain(discovery::steam_roots(paths, InstallationKind::Snap))
        .chain([
            paths.share.join("steam"),
            PathBuf::from("/usr/local/share/steam"),
        ])
    {
        search_dirs.push(steam_root.join("compatibilitytools.d"));
    }
    search_dirs.push(paths.data.join("faugus-launcher/runners"));
    search_dirs.push(paths.data.join("umu"));
    search_dirs.push(
        paths
            .home
            .join(".var/app/io.github.Faugus.faugus-launcher/data/faugus-launcher/runners"),
    );
    search_dirs.push(
        paths
            .home
            .join(".var/app/io.github.Faugus.faugus-launcher/data/umu"),
    );

    for dir in &search_dirs {
        let Ok(resolved_dir) = c.host.resolve_root(dir) else {
            continue;
        };
        let Ok(entries) = c.host.list(&resolved_dir) else {
            continue;
        };
        let mut best_latest: Option<(String, PathBuf)> = None;
        for entry in entries.into_iter().take(128) {
            if !matches!(entry.kind, Kind::Directory | Kind::Symlink) {
                continue;
            }
            let Some(name_str) = entry.name.to_str() else {
                continue;
            };
            let Ok(root) = c.host.resolve_root(&resolved_dir.join(&entry.name)) else {
                continue;
            };
            let is_exact = name_str.eq_ignore_ascii_case(clean)
                || name_str.eq_ignore_ascii_case(runner)
                || (lower_clean == "proton-cachyos" && name_str == "proton-cachyos-slr");
            if is_exact {
                return Some(root);
            }
            if lower_clean.contains("latest")
                && let Some(prefix) = lower_clean.strip_suffix("latest").map(str::trim)
                && !prefix.is_empty()
                && name_str.to_ascii_lowercase().starts_with(prefix)
                && best_latest
                    .as_ref()
                    .is_none_or(|(prev, _)| name_str > prev.as_str())
            {
                best_latest = Some((name_str.to_owned(), root));
            }
        }
        if let Some((_, best)) = best_latest {
            return Some(best);
        }
    }
    gap(
        &mut c.gaps,
        Area::Runner,
        "faugus.named_runner_choice",
        CollectionIssue::NotCollected,
    );
    None
}
