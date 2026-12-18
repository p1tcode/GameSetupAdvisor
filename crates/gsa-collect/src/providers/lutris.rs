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
    lutris_library::{self, Runner},
    lutris_wine,
    model::*,
};
use gsa_core::model::FactKind;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

pub struct LutrisProvider;

impl LauncherProvider for LutrisProvider {
    fn launcher(&self) -> Launcher {
        Launcher::Lutris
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
                "lutris-flatpak"
            } else {
                "lutris-native"
            };
            let policy = policies.get(id).copied().unwrap_or(IntegrationPolicy::Auto);
            let mut instance = Instance {
                id: id.into(),
                launcher: Launcher::Lutris,
                installation: if flatpak {
                    InstallationKind::Flatpak
                } else {
                    InstallationKind::Native
                },
                policy,
                detected: false,
                format: "lutris-0.5.22-library-and-yaml-subset".into(),
            };
            if policy == IntegrationPolicy::Disabled {
                instances.push(instance);
                continue;
            }
            let base = paths.home.join(".var/app/net.lutris.Lutris");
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
            for candidate in [config.join("lutris"), data.join("lutris")] {
                let root = match host.resolve_root(&candidate) {
                    Ok(root) => root,
                    Err(CollectionIssue::Missing) => continue,
                    Err(issue) => {
                        gap(gaps, Area::Discovery, &instance.id, issue);
                        break;
                    }
                };
                if !seen.insert(root.clone()) {
                    continue;
                }
                instance.detected = true;
                let data_root = host
                    .resolve_root(&data.join("lutris"))
                    .unwrap_or_else(|_| data.join("lutris"));
                if let Err(issue) = discover_root(host, &instance, &root, &data_root, games, gaps) {
                    gap(gaps, Area::Discovery, &instance.id, issue);
                }
                break;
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
        collect_lutris(c, paths, game, config)
    }

    #[cfg(feature = "desktop")]
    fn artwork_candidates(&self, _host: &dyn Host, root: &Path, id: &str) -> Vec<PathBuf> {
        vec![root.join("coverart").join(format!("{id}.jpg"))]
    }

    #[cfg(feature = "desktop")]
    fn banner_candidates(&self, _host: &dyn Host, root: &Path, id: &str) -> Vec<PathBuf> {
        vec![
            root.join("banners").join(format!("{id}.jpg")),
            root.join("banners").join(format!("{id}.png")),
            root.join("coverart").join(format!("{id}.jpg")),
        ]
    }
}

fn discover_root(
    host: &dyn Host,
    instance: &Instance,
    root: &Path,
    data: &Path,
    games: &mut Vec<Game>,
    gaps: &mut Vec<Gap>,
) -> Result<(), CollectionIssue> {
    let library_path = lutris_library::location(host, root, data);
    let library = match library_path.as_ref() {
        Ok(path) => lutris_library::read(host, path),
        Err(issue) => Err(*issue),
    };
    let library = match library {
        Ok(library) if !library.games.is_empty() => Some(library),
        Ok(_) => {
            gap(
                gaps,
                Area::Discovery,
                "lutris.library_index_unavailable_config_fallback",
                CollectionIssue::Missing,
            );
            None
        }
        Err(CollectionIssue::Missing) => {
            gap(
                gaps,
                Area::Discovery,
                "lutris.library_index_unavailable_config_fallback",
                CollectionIssue::Missing,
            );
            None
        }
        Err(issue) => {
            gap(gaps, Area::Discovery, "lutris.library_index", issue);
            if matches!(
                issue,
                CollectionIssue::UnsafePath
                    | CollectionIssue::Changed
                    | CollectionIssue::Cancelled
                    | CollectionIssue::Limit
            ) {
                return Err(issue);
            }
            None
        }
    };
    let mut linked = BTreeSet::new();
    for entry in host.list(&root.join("games"))? {
        let Some(filename) = entry.name.to_str() else {
            continue;
        };
        if entry.kind != Kind::File || !filename.ends_with(".yml") {
            continue;
        }
        let library_name = library
            .as_ref()
            .and_then(|library| library.games.get(filename));
        if library.is_some() && library_name.is_none() {
            continue;
        }
        linked.insert(filename.to_owned());
        let index = root.join("games").join(filename);
        let result = (|| {
            let value = discovery::document(host, &index, "yaml")?;
            let exe = PathBuf::from(
                formats::string(&value, &["game", "exe"])
                    .ok_or(CollectionIssue::UnsupportedFormat)?,
            );
            let dir = formats::string(&value, &["game", "working_dir"])
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .or_else(|| exe.parent().map(Path::to_owned))
                .ok_or(CollectionIssue::UnsafePath)?;
            let exe = if exe.is_absolute() {
                exe
            } else {
                dir.join(exe)
            };
            discovery::add(
                games,
                instance,
                root,
                root,
                &index,
                Candidate {
                    id: filename,
                    name: library_name
                        .map(|entry| entry.name.as_str())
                        .or_else(|| formats::string(&value, &["name"]))
                        .unwrap_or(&lutris_title(filename)),
                    installation: dir,
                    executable: Some(exe),
                    build: None,
                },
            )?;
            if library.is_some()
                && let Some(last) = games.last_mut()
            {
                last.library_index = library_path
                    .as_ref()
                    .ok()
                    .map(|path| lutris_library::Index {
                        path: path.clone(),
                        data_root: data.to_owned(),
                        runner: library_name.and_then(|entry| entry.runner),
                        #[cfg(feature = "desktop")]
                        cover_slug: library_name.and_then(|entry| entry.slug.clone()),
                    });
            }
            Ok(())
        })();
        if let Err(issue) = result {
            gap(gaps, Area::Discovery, "lutris.game", issue);
        }
    }
    if library
        .as_ref()
        .is_some_and(|library| library.games.keys().any(|name| !linked.contains(name)))
    {
        gap(
            gaps,
            Area::Discovery,
            "lutris.library_game_configuration",
            CollectionIssue::Missing,
        );
    }
    Ok(())
}

fn lutris_title(filename: &str) -> String {
    let stem = filename.strip_suffix(".yml").unwrap_or("");
    let Some((slug, time)) = stem.rsplit_once('-') else {
        return "Lutris game (title unavailable)".into();
    };
    if time.len() != 10
        || !time.bytes().all(|b| b.is_ascii_digit())
        || slug.is_empty()
        || slug.len() > 100
        || !slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_".contains(&b))
    {
        return "Lutris game (title unavailable)".into();
    }
    let words = slug
        .split(['-', '_'])
        .filter(|s| !s.is_empty())
        .map(|s| format!("{}{}", s[..1].to_ascii_uppercase(), &s[1..]))
        .collect::<Vec<_>>()
        .join(" ");
    format!("{words} (Lutris entry)")
}

fn collect_lutris<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    paths: &Paths,
    game: &Game,
    config: &mut Configuration,
) -> Result<(), CollectionIssue> {
    config.launcher_configuration =
        Some(LauncherConfiguration::new(EnvironmentOrder::LutrisCascade));
    config.identity_changed = true;
    let indexed_runner = if let Some(index) = &game.library_index {
        let path = lutris_library::location(c.host, &game.config_root, &index.data_root)?;
        if path != index.path {
            return Err(CollectionIssue::Changed);
        }
        let library = lutris_library::read(c.host, &path)?;
        let entry = library
            .games
            .get(&game.local_id)
            .ok_or(CollectionIssue::Changed)?;
        if entry.runner != index.runner {
            return Err(CollectionIssue::Changed);
        }
        c.observations.push(Observation {
            source: "lutris.library_index".into(),
            method: Method::Index,
            kind: FactKind::Included,
            sha256: Some(library.sha256),
        });
        entry.runner
    } else {
        gap(
            &mut c.gaps,
            Area::Launcher,
            "lutris.library_membership",
            CollectionIssue::NotCollected,
        );
        None
    };
    let selected = c.doc(&game.index, Area::Launcher, "lutris.game", "yaml")?;
    let (runner, source) = match indexed_runner {
        Some(Runner::Wine) => ("wine", "lutris.library.runner"),
        Some(Runner::Linux) => ("linux", "lutris.library.runner"),
        Some(Runner::Other) => return Err(CollectionIssue::UnsupportedFormat),
        None => (
            formats::string(&selected, &["runner"]).ok_or(CollectionIssue::UnsupportedFormat)?,
            "lutris.game.runner",
        ),
    };
    if !matches!(runner, "wine" | "linux") {
        return Err(CollectionIssue::UnsupportedFormat);
    }
    let raw_exe =
        formats::string(&selected, &["game", "exe"]).ok_or(CollectionIssue::UnsupportedFormat)?;
    let dir = adapters::path(formats::string(&selected, &["game", "working_dir"]))
        .or_else(|| Path::new(raw_exe).parent().map(Path::to_owned));
    if dir.as_ref() != Some(&game.installation) {
        return Err(CollectionIssue::Changed);
    }
    let exe = dir.map(|dir| dir.join(raw_exe));
    if exe != game.executable {
        return Err(CollectionIssue::Changed);
    }
    config.identity_changed = false;
    config.execution = Execution {
        platform: if runner == "linux" {
            LaunchPlatform::NativeLinux
        } else {
            LaunchPlatform::Windows
        },
        compatibility: if runner == "linux" {
            CompatibilityKind::None
        } else {
            CompatibilityKind::WindowsCompatibility
        },
        source: Some(source.into()),
        steam_runtime: None,
    };
    let mut selected_hooks = BTreeMap::new();
    let mut runner_wine = None;
    let mut system_gamescope: BTreeMap<&'static str, (serde_json::Value, &'static str)> =
        BTreeMap::new();
    for (file, source) in [
        (game.launcher_root.join("system.yml"), "lutris.system"),
        (
            game.launcher_root
                .join("runners")
                .join(format!("{runner}.yml")),
            "lutris.runner",
        ),
    ] {
        match c.doc(&file, Area::Launcher, source, "yaml") {
            Ok(value) => {
                if source == "lutris.runner" {
                    runner_wine = value.get("wine").cloned();
                }
                adapters::env(
                    config,
                    &adapters::map_env(formats::at(&value, &["system", "env"]))?,
                    source,
                );
                for key in [
                    LauncherControl::GameMode,
                    LauncherControl::MangoHud,
                    LauncherControl::Gamescope,
                ] {
                    launcher_config::control(
                        config,
                        key,
                        formats::at(&value, &["system", key.field(Launcher::Lutris)]),
                        if source == "lutris.system" {
                            ControlSource::LutrisSystem
                        } else {
                            ControlSource::LutrisRunner
                        },
                    );
                }
                for gs_field in [
                    "gamescope_output_res",
                    "gamescope_game_res",
                    "gamescope_fps_limiter",
                    "gamescope_hdr",
                ] {
                    if let Some(val) = formats::at(&value, &["system", gs_field])
                        && !val.is_null()
                    {
                        system_gamescope.insert(gs_field, (val.clone(), source));
                    }
                }
                for field in ["prefix_command", "prelaunch_command", "postexit_command"] {
                    if let Some(value) = formats::at(&value, &["system", field]) {
                        selected_hooks.insert(field, (value.clone(), source));
                    }
                }
            }
            Err(CollectionIssue::Missing) => {}
            Err(issue) => return Err(issue),
        }
    }
    adapters::env(
        config,
        &adapters::map_env(formats::at(&selected, &["system", "env"]))?,
        "lutris.game",
    );
    for field in ["prefix_command", "prelaunch_command", "postexit_command"] {
        if let Some(value) = formats::at(&selected, &["system", field]) {
            selected_hooks.insert(field, (value.clone(), "lutris.game"));
        }
    }
    for (field, (value, hook_source)) in &selected_hooks {
        if value.is_null() {
            continue;
        }
        let Some(text) = value.as_str() else {
            adapters::unclear(config);
            continue;
        };
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if *field == "prefix_command" {
            let parsed_ok = gsa_core::launch::tokens_detail(trimmed).is_some_and(|words| {
                crate::collection::chain::collect_prefix_wrappers(
                    c,
                    config,
                    &words,
                    &game.installation,
                    hook_source,
                )
            });
            if !parsed_ok {
                adapters::unclear(config);
            }
        } else {
            adapters::unclear(config);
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
            formats::at(&selected, &["system", key.field(Launcher::Lutris)]),
            ControlSource::LutrisGame,
        );
    }
    for gs_field in [
        "gamescope_output_res",
        "gamescope_game_res",
        "gamescope_fps_limiter",
        "gamescope_hdr",
    ] {
        if let Some(val) = formats::at(&selected, &["system", gs_field])
            && !val.is_null()
        {
            system_gamescope.insert(gs_field, (val.clone(), "lutris.game"));
        }
    }
    let gamescope_enabled = config
        .launcher_configuration
        .as_ref()
        .and_then(|lc| {
            lc.controls
                .iter()
                .rev()
                .find(|ctrl| ctrl.key == LauncherControl::Gamescope)
                .and_then(|ctrl| ctrl.value)
        })
        .unwrap_or(false);
    if gamescope_enabled && !config.chain.wrappers.contains(&Wrapper::Gamescope) {
        collect_lutris_gamescope(config, &system_gamescope);
    }
    if runner == "wine" {
        config.prefix = adapters::path(formats::string(&selected, &["game", "prefix"]));
        lutris_wine::collect(
            c,
            paths,
            game,
            config,
            selected.get("wine"),
            runner_wine.as_ref(),
        );
    }
    gap(
        &mut c.gaps,
        Area::Launcher,
        "lutris.runner_defaults",
        CollectionIssue::NotCollected,
    );
    Ok(())
}

fn parse_res_pair(val: &serde_json::Value) -> Option<(String, String)> {
    let raw = val.as_str()?.trim();
    let (w_raw, h_raw) = raw.split_once(['x', 'X'])?;
    let w = w_raw.trim();
    let h = h_raw.trim();
    if w.is_empty()
        || h.is_empty()
        || !w.bytes().all(|b| b.is_ascii_digit())
        || !h.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let wn = w.parse::<u32>().ok()?;
    let hn = h.parse::<u32>().ok()?;
    ((1..=65536).contains(&wn) && (1..=65536).contains(&hn))
        .then(|| (wn.to_string(), hn.to_string()))
}

fn collect_lutris_gamescope(
    config: &mut Configuration,
    system_gamescope: &BTreeMap<&'static str, (serde_json::Value, &'static str)>,
) {
    let mut tokens = Vec::new();
    let push_plain = |tokens: &mut Vec<gsa_core::launch::Token>, text: String| {
        tokens.push(gsa_core::launch::Token {
            text,
            unquoted_name: true,
            plain: true,
        });
    };

    if let Some((val, _)) = system_gamescope.get("gamescope_output_res")
        && let Some((w, h)) = parse_res_pair(val)
    {
        push_plain(&mut tokens, "-W".into());
        push_plain(&mut tokens, w);
        push_plain(&mut tokens, "-H".into());
        push_plain(&mut tokens, h);
    }
    if let Some((val, _)) = system_gamescope.get("gamescope_game_res")
        && let Some((w, h)) = parse_res_pair(val)
    {
        push_plain(&mut tokens, "-w".into());
        push_plain(&mut tokens, w);
        push_plain(&mut tokens, "-h".into());
        push_plain(&mut tokens, h);
    }
    if let Some((val, _)) = system_gamescope.get("gamescope_fps_limiter") {
        let cap = val
            .as_u64()
            .or_else(|| val.as_str().and_then(|s| s.trim().parse::<u64>().ok()));
        if let Some(fps) = cap.filter(|&n| (1..=65536).contains(&n)) {
            push_plain(&mut tokens, "--framerate-limit".into());
            push_plain(&mut tokens, fps.to_string());
        }
    }
    if system_gamescope.get("gamescope_hdr").is_some_and(|(v, _)| {
        v.as_bool() == Some(true)
            || v.as_str()
                .is_some_and(|s| matches!(s.trim().to_ascii_lowercase().as_str(), "true" | "1"))
    }) {
        push_plain(&mut tokens, "--hdr-enabled".into());
    }

    let source = system_gamescope
        .get("gamescope_fps_limiter")
        .or_else(|| system_gamescope.get("gamescope_output_res"))
        .or_else(|| system_gamescope.get("gamescope_game_res"))
        .or_else(|| system_gamescope.get("gamescope_hdr"))
        .map(|(_, s)| *s)
        .unwrap_or("lutris.game");

    push_plain(&mut tokens, "--".into());
    let mut at = 0usize;
    if let Some(mut inv) = crate::collection::gamescope::parse(&tokens, &mut at) {
        inv.wrapper_index = config.chain.wrappers.len();
        inv.source = source.into();
        config.chain.wrappers.push(Wrapper::Gamescope);
        config.chain.gamescope.push(inv);
    }
}
