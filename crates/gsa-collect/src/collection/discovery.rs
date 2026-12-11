use super::{
    formats,
    io::{Host, Kind, MAX_CONFIG},
    model::*,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

pub struct Paths {
    pub home: PathBuf,
    pub config: PathBuf,
    pub data: PathBuf,
    pub sys: PathBuf,
    pub proc: PathBuf,
    pub share: PathBuf,
    pub etc: PathBuf,
}
impl Paths {
    pub fn environment() -> Result<Self, &'static str> {
        let home = PathBuf::from(std::env::var_os("HOME").ok_or("HOME is required")?);
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        let data = std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share"));
        if [&home, &config, &data].iter().any(|p| !p.is_absolute()) {
            return Err("HOME and XDG paths must be absolute");
        }
        Ok(Self {
            home,
            config,
            data,
            sys: "/sys".into(),
            proc: "/proc".into(),
            share: "/usr/share".into(),
            etc: "/etc".into(),
        })
    }
}
pub const INSTANCE_IDS: [&str; 8] = [
    "steam-native",
    "steam-flatpak",
    "faugus-native",
    "faugus-flatpak",
    "lutris-native",
    "lutris-flatpak",
    "heroic-native",
    "heroic-flatpak",
];
pub type Policies = BTreeMap<String, IntegrationPolicy>;

pub(crate) fn document(
    host: &impl Host,
    path: &Path,
    format: &str,
) -> Result<Value, CollectionIssue> {
    let data = host.read(path, MAX_CONFIG)?;
    match format {
        "vdf" => formats::vdf(&data.bytes),
        "yaml" => formats::yaml(&data.bytes),
        _ => formats::json(&data.bytes),
    }
}

pub(crate) fn steam_roots(paths: &Paths, flatpak: bool) -> Vec<PathBuf> {
    if flatpak {
        let base = paths.home.join(".var/app/com.valvesoftware.Steam");
        vec![
            base.join("data/Steam"),
            base.join("data/steam"),
            base.join(".local/share/Steam"),
            base.join(".local/share/steam"),
        ]
    } else {
        let mut roots = Vec::new();
        if let Some(steam_dir) = std::env::var_os("STEAM_DIR").filter(|v| !v.is_empty()) {
            let p = PathBuf::from(steam_dir);
            if gsa_storage::physical_syntax(&p) {
                roots.push(p);
            }
        }
        roots.extend([
            paths.data.join("Steam"),
            paths.home.join(".local/share/Steam"),
            paths.home.join(".local/share/steam"),
            paths.home.join(".steam/debian-installation"),
            paths.home.join(".steam/root"),
            paths.home.join(".steam/steam"),
            paths.home.join("snap/steam/common/.local/share/Steam"),
            paths.home.join("snap/steam/common/.steam/steam"),
        ]);
        roots
    }
}

#[doc(hidden)]
pub fn discover(
    host: &impl Host,
    paths: &Paths,
    policies: &Policies,
) -> (Vec<Game>, DiscoveryReport) {
    let mut games = Vec::new();
    let mut instances = Vec::new();
    let mut gaps = Vec::new();
    for (launcher, name, app) in [
        (Launcher::Steam, "steam", "com.valvesoftware.Steam"),
        (
            Launcher::Faugus,
            "faugus",
            "io.github.Faugus.faugus-launcher",
        ),
        (Launcher::Lutris, "lutris", "net.lutris.Lutris"),
        (Launcher::Heroic, "heroic", "com.heroicgameslauncher.hgl"),
    ] {
        for flatpak in [false, true] {
            let id = format!("{name}-{}", if flatpak { "flatpak" } else { "native" });
            let policy = policies
                .get(&id)
                .copied()
                .unwrap_or(IntegrationPolicy::Auto);
            let mut instance = Instance {
                id,
                launcher,
                installation: if flatpak {
                    InstallationKind::Flatpak
                } else {
                    InstallationKind::Native
                },
                policy,
                detected: false,
                format: match launcher {
                    Launcher::Steam => "steam-keyvalues1-subset",
                    Launcher::Faugus => "faugus-2.5.4-2.5.5-subset",
                    Launcher::Lutris => "lutris-0.5.22-library-and-yaml-subset",
                    _ => "heroic-2.22.4-multi-store-subset",
                }
                .into(),
            };
            if policy == IntegrationPolicy::Disabled {
                instances.push(instance);
                continue;
            }
            let base = paths.home.join(".var/app").join(app);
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
            let roots = match launcher {
                Launcher::Steam => steam_roots(paths, flatpak),
                Launcher::Faugus => vec![data.join("faugus-launcher")],
                // Lutris uses the legacy config root if it exists, otherwise data.
                Launcher::Lutris => vec![config.join("lutris"), data.join("lutris")],
                _ => vec![config.join("heroic")],
            };
            let mut seen = BTreeSet::new();
            for candidate in roots {
                let root = match host.resolve_root(&candidate) {
                    Ok(root) => root,
                    Err(CollectionIssue::Missing) => continue,
                    Err(issue) => {
                        gap(&mut gaps, Area::Discovery, &instance.id, issue);
                        if launcher == Launcher::Lutris {
                            break;
                        }
                        continue;
                    }
                };
                if !seen.insert(root.clone()) {
                    continue;
                }
                instance.detected = true;
                let config_root = if launcher == Launcher::Faugus {
                    host.resolve_root(&config.join("faugus-launcher"))
                        .unwrap_or_else(|_| config.join("faugus-launcher"))
                } else {
                    root.clone()
                };
                let result = match launcher {
                    Launcher::Steam => steam(host, &instance, &root, &mut games, &mut gaps),
                    Launcher::Faugus => faugus(host, &instance, &root, &config_root, &mut games),
                    Launcher::Lutris => lutris(
                        host,
                        &instance,
                        &root,
                        &data.join("lutris"),
                        &mut games,
                        &mut gaps,
                    ),
                    _ => heroic(host, &instance, &root, &mut games, &mut gaps),
                };
                if let Err(issue) = result {
                    gap(&mut gaps, Area::Discovery, &instance.id, issue);
                }
                if launcher == Launcher::Lutris {
                    break;
                }
            }
            if !instance.detected && policy == IntegrationPolicy::Enabled {
                gap(
                    &mut gaps,
                    Area::Discovery,
                    &instance.id,
                    CollectionIssue::Missing,
                );
            }
            instances.push(instance);
        }
    }
    games.sort_by(|a, b| a.key.cmp(&b.key));
    games.dedup_by(|a, b| a.key == b.key);
    if games.len() > 4096 {
        games.truncate(4096);
        gap(
            &mut gaps,
            Area::Discovery,
            "game_index",
            CollectionIssue::Limit,
        );
    }
    let support_tools = games
        .iter()
        .filter(|g| g.support_tool)
        .map(GameSummary::from)
        .collect();
    games.retain(|g| !g.support_tool);
    let report = DiscoveryReport {
        schema_version: gsa_core::model::SchemaVersion::V1,
        envelope: DiscoveryEnvelope::Discovery,
        tool: gsa_core::model::Tool::Gamesetupadvisor,
        tool_version: gsa_core::VERSION.into(),
        instances,
        games: games.iter().map(GameSummary::from).collect(),
        support_tools,
        coverage: gaps,
    };
    (games, report)
}

pub(crate) fn key(instance: &Instance, id: &str, path: &Path) -> String {
    let digest = format!(
        "{:x}",
        Sha256::digest([id.as_bytes(), path.as_os_str().as_encoded_bytes()].concat())
    );
    let public = if instance.launcher == Launcher::Steam
        && id.bytes().all(|b| b.is_ascii_digit())
        && id.len() <= 12
    {
        format!("{id}-")
    } else {
        String::new()
    };
    format!("{}-{public}{}", instance.id, &digest[..12])
}
struct Candidate<'a> {
    id: &'a str,
    name: &'a str,
    installation: PathBuf,
    executable: Option<PathBuf>,
    build: Option<String>,
}
fn add(
    games: &mut Vec<Game>,
    instance: &Instance,
    root: &Path,
    config: &Path,
    index: &Path,
    candidate: Candidate<'_>,
) -> Result<(), CollectionIssue> {
    let Candidate {
        id,
        name,
        installation,
        executable,
        build,
    } = candidate;
    if !gsa_storage::physical_syntax(&installation)
        || installation == Path::new("/")
        || id.is_empty()
        || id.len() > 256
        || games.len() >= 4096
        || executable
            .as_ref()
            .is_some_and(|p| !gsa_storage::physical_syntax(p) || !p.starts_with(&installation))
    {
        return Err(CollectionIssue::UnsafePath);
    }
    games.push(Game {
        key: key(instance, id, &installation),
        title: title(name),
        instance: instance.clone(),
        installation,
        launcher_root: root.into(),
        config_root: config.into(),
        index: index.into(),
        local_id: id.into(),
        executable,
        build,
        support_tool: false,
        library_index: None,
    });
    Ok(())
}

fn steam(
    host: &impl Host,
    instance: &Instance,
    root: &Path,
    games: &mut Vec<Game>,
    gaps: &mut Vec<Gap>,
) -> Result<(), CollectionIssue> {
    let mut libraries = BTreeSet::from([root.to_owned()]);
    match document(host, &root.join("steamapps/libraryfolders.vdf"), "vdf") {
        Ok(value) => {
            let entries = value
                .get("libraryfolders")
                .and_then(Value::as_object)
                .ok_or(CollectionIssue::UnsupportedFormat)?;
            for (id, value) in entries {
                if !id.bytes().all(|b| b.is_ascii_digit()) {
                    continue;
                }
                let path = value
                    .get("path")
                    .and_then(Value::as_str)
                    .or_else(|| value.as_str())
                    .ok_or(CollectionIssue::UnsupportedFormat)?;
                match host.resolve_root(Path::new(path)) {
                    Ok(path) => {
                        libraries.insert(path);
                    }
                    Err(issue) => gap(gaps, Area::Discovery, "steam.library", issue),
                }
                if libraries.len() > 64 {
                    return Err(CollectionIssue::Limit);
                }
            }
        }
        Err(issue) => gap(gaps, Area::Discovery, "steam.libraries", issue),
    }
    for library in libraries {
        let directory = library.join("steamapps");
        let entries = match host.list(&directory) {
            Ok(entries) => entries,
            Err(issue) => {
                gap(gaps, Area::Discovery, "steam.manifests", issue);
                continue;
            }
        };
        for entry in entries {
            let Some(name) = entry.name.to_str() else {
                continue;
            };
            let Some(id) = name
                .strip_prefix("appmanifest_")
                .and_then(|n| n.strip_suffix(".acf"))
            else {
                continue;
            };
            if entry.kind != Kind::File
                || id.is_empty()
                || id.len() > 12
                || !id.bytes().all(|b| b.is_ascii_digit())
            {
                continue;
            }
            let index = directory.join(name);
            let result = (|| {
                let value = document(host, &index, "vdf")?;
                let state = value
                    .get("appstate")
                    .ok_or(CollectionIssue::UnsupportedFormat)?;
                if formats::string(state, &["appid"]) != Some(id) {
                    return Err(CollectionIssue::UnsupportedFormat);
                }
                let install = formats::string(state, &["installdir"])
                    .ok_or(CollectionIssue::UnsupportedFormat)?;
                if Path::new(install).components().count() != 1
                    || install.contains(['/', '\\'])
                    || install == "."
                    || install == ".."
                {
                    return Err(CollectionIssue::UnsafePath);
                }
                let build = formats::string(state, &["buildid"])
                    .filter(|v| v.len() <= 20 && v.bytes().all(|b| b.is_ascii_digit()))
                    .map(str::to_owned);
                add(
                    games,
                    instance,
                    root,
                    root,
                    &index,
                    Candidate {
                        id,
                        name: formats::string(state, &["name"]).unwrap_or("Steam game"),
                        installation: directory.join("common").join(install),
                        executable: None,
                        build,
                    },
                )
            })();
            if let Err(issue) = result {
                gap(gaps, Area::Discovery, "steam.manifest", issue);
            }
        }
    }
    let ids = games
        .iter()
        .filter(|g| g.launcher_root == root && g.instance.id == instance.id)
        .filter_map(|g| g.local_id.parse().ok())
        .collect();
    let cache = match super::appinfo::read(host, &root.join("appcache/appinfo.vdf"), &ids) {
        Ok((cache, _)) => cache,
        Err(issue) => {
            gap(gaps, Area::Discovery, "steam.application_types", issue);
            BTreeMap::new()
        }
    };
    for game in games
        .iter_mut()
        .filter(|g| g.launcher_root == root && g.instance.id == instance.id)
    {
        let id = game.local_id.parse::<u32>().unwrap_or(0);
        // Exact known support IDs are a fallback when the local type index is absent.
        game.support_tool = cache
            .get(&id)
            .and_then(|v| formats::string(v, &["appinfo", "common", "type"]))
            .map(|kind| kind.eq_ignore_ascii_case("tool"))
            .unwrap_or(matches!(
                id,
                1070560 | 1391110 | 1628350 | 4183110 | 1493710 | 2180100 | 228980
            ));
    }
    Ok(())
}
fn faugus(
    host: &impl Host,
    instance: &Instance,
    root: &Path,
    config: &Path,
    games: &mut Vec<Game>,
) -> Result<(), CollectionIssue> {
    let index = root.join("games.json");
    let value = document(host, &index, "json")?;
    for game in value.as_array().ok_or(CollectionIssue::UnsupportedFormat)? {
        let id = formats::string(game, &["gameid"]).ok_or(CollectionIssue::UnsupportedFormat)?;
        let exe = PathBuf::from(
            formats::string(game, &["path"]).ok_or(CollectionIssue::UnsupportedFormat)?,
        );
        let dir = exe.parent().ok_or(CollectionIssue::UnsafePath)?.to_owned();
        add(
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
fn lutris(
    host: &impl Host,
    instance: &Instance,
    root: &Path,
    data: &Path,
    games: &mut Vec<Game>,
    gaps: &mut Vec<Gap>,
) -> Result<(), CollectionIssue> {
    let library_path = super::lutris_library::location(host, root, data);
    let library = match library_path.as_ref() {
        Ok(path) => super::lutris_library::read(host, path),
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
            let value = document(host, &index, "yaml")?;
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
            add(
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
                last.library_index =
                    library_path
                        .as_ref()
                        .ok()
                        .map(|path| super::lutris_library::Index {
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
fn heroic(
    host: &impl Host,
    instance: &Instance,
    root: &Path,
    games: &mut Vec<Game>,
    gaps: &mut Vec<Gap>,
) -> Result<(), CollectionIssue> {
    let mut any_store_present = false;

    // 1. Epic Games (Legendary)
    let legendary_index = root.join("legendaryConfig/legendary/installed.json");
    match document(host, &legendary_index, "json") {
        Ok(value) => {
            any_store_present = true;
            if let Some(entries) = value.as_object() {
                for (id, game) in entries {
                    if game.get("is_dlc").and_then(Value::as_bool) == Some(true) {
                        continue;
                    }
                    let result = (|| {
                        validate_heroic_id(id)?;
                        let directory = PathBuf::from(
                            formats::string(game, &["install_path"])
                                .filter(|p| !p.is_empty())
                                .ok_or(CollectionIssue::UnsupportedFormat)?,
                        );
                        let executable = formats::string(game, &["executable"])
                            .filter(|exe| !exe.is_empty())
                            .map(|exe| directory.join(exe));
                        add(
                            games,
                            instance,
                            root,
                            root,
                            &legendary_index,
                            Candidate {
                                id,
                                name: formats::string(game, &["title"]).unwrap_or("Heroic game"),
                                installation: directory,
                                executable,
                                build: None,
                            },
                        )
                    })();
                    if let Err(issue) = result {
                        gap(gaps, Area::Discovery, "heroic.game", issue);
                    }
                }
            } else {
                gap(
                    gaps,
                    Area::Discovery,
                    "heroic.legendary",
                    CollectionIssue::UnsupportedFormat,
                );
            }
        }
        Err(CollectionIssue::Missing) => {}
        Err(issue) => {
            any_store_present = true;
            gap(gaps, Area::Discovery, "heroic.legendary", issue);
        }
    }

    // 2. GOG (`gog_store/installed.json`, optional `gog_store/library.json` for titles)
    let gog_index = root.join("gog_store/installed.json");
    match document(host, &gog_index, "json") {
        Ok(value) => {
            any_store_present = true;
            match heroic_gog_entries(&value) {
                Ok(entries) => {
                    let mut titles: Option<BTreeMap<String, String>> = None;
                    for entry in entries {
                        if entry.get("is_dlc").and_then(Value::as_bool) == Some(true) {
                            continue;
                        }
                        let result = (|| {
                            let id = formats::string(entry, &["appName"])
                                .or_else(|| formats::string(entry, &["app_name"]))
                                .ok_or(CollectionIssue::UnsupportedFormat)?;
                            validate_heroic_id(id)?;
                            let directory = PathBuf::from(
                                formats::string(entry, &["install_path"])
                                    .filter(|p| !p.is_empty())
                                    .ok_or(CollectionIssue::UnsupportedFormat)?,
                            );
                            let executable = formats::string(entry, &["executable"])
                                .filter(|exe| !exe.is_empty())
                                .map(|exe| directory.join(exe));
                            let inline_title =
                                formats::string(entry, &["title"]).filter(|t| !t.is_empty());
                            let name = match inline_title {
                                Some(t) => t,
                                None => {
                                    let map = titles
                                        .get_or_insert_with(|| heroic_gog_titles(host, root, gaps));
                                    map.get(id).map(String::as_str).unwrap_or("Heroic GOG game")
                                }
                            };
                            add(
                                games,
                                instance,
                                root,
                                root,
                                &gog_index,
                                Candidate {
                                    id,
                                    name,
                                    installation: directory,
                                    executable,
                                    build: None,
                                },
                            )
                        })();
                        if let Err(issue) = result {
                            gap(gaps, Area::Discovery, "heroic.game", issue);
                        }
                    }
                }
                Err(issue) => gap(gaps, Area::Discovery, "heroic.gog", issue),
            }
        }
        Err(CollectionIssue::Missing) => {}
        Err(issue) => {
            any_store_present = true;
            gap(gaps, Area::Discovery, "heroic.gog", issue);
        }
    }

    // 3. Amazon Games via Nile (`nile_config/installed.json`, fallback `nile_config/nile/installed.json`)
    let nile_primary = root.join("nile_config/installed.json");
    let nile_fallback = root.join("nile_config/nile/installed.json");
    let (nile_index, nile_doc) = match document(host, &nile_primary, "json") {
        Err(CollectionIssue::Missing) => (
            nile_fallback.clone(),
            document(host, &nile_fallback, "json"),
        ),
        other => (nile_primary, other),
    };
    match nile_doc {
        Ok(value) => {
            any_store_present = true;
            match heroic_nile_entries(&value) {
                Ok(entries) => {
                    let mut titles: Option<BTreeMap<String, String>> = None;
                    for entry in entries {
                        if entry.get("is_dlc").and_then(Value::as_bool) == Some(true) {
                            continue;
                        }
                        let result = (|| {
                            let id = formats::string(entry, &["id"])
                                .or_else(|| formats::string(entry, &["appName"]))
                                .or_else(|| formats::string(entry, &["app_name"]))
                                .ok_or(CollectionIssue::UnsupportedFormat)?;
                            validate_heroic_id(id)?;
                            let directory = PathBuf::from(
                                formats::string(entry, &["path"])
                                    .or_else(|| formats::string(entry, &["install_path"]))
                                    .filter(|p| !p.is_empty())
                                    .ok_or(CollectionIssue::UnsupportedFormat)?,
                            );
                            let executable = formats::string(entry, &["executable"])
                                .filter(|exe| !exe.is_empty())
                                .map(|exe| directory.join(exe));
                            let inline_title =
                                formats::string(entry, &["title"]).filter(|t| !t.is_empty());
                            let name = match inline_title {
                                Some(t) => t,
                                None => {
                                    let map = titles.get_or_insert_with(|| {
                                        heroic_nile_titles(host, root, gaps)
                                    });
                                    map.get(id)
                                        .map(String::as_str)
                                        .unwrap_or("Heroic Amazon game")
                                }
                            };
                            add(
                                games,
                                instance,
                                root,
                                root,
                                &nile_index,
                                Candidate {
                                    id,
                                    name,
                                    installation: directory,
                                    executable,
                                    build: None,
                                },
                            )
                        })();
                        if let Err(issue) = result {
                            gap(gaps, Area::Discovery, "heroic.game", issue);
                        }
                    }
                }
                Err(issue) => gap(gaps, Area::Discovery, "heroic.nile", issue),
            }
        }
        Err(CollectionIssue::Missing) => {}
        Err(issue) => {
            any_store_present = true;
            gap(gaps, Area::Discovery, "heroic.nile", issue);
        }
    }

    // 4. Sideloaded apps (`sideload_apps/library.json`)
    let sideload_index = root.join("sideload_apps/library.json");
    match document(host, &sideload_index, "json") {
        Ok(value) => {
            any_store_present = true;
            match heroic_sideload_entries(&value) {
                Ok(entries) => {
                    for entry in entries {
                        if entry.get("is_installed").and_then(Value::as_bool) == Some(false) {
                            continue;
                        }
                        let install = entry.get("install").unwrap_or(entry);
                        if install.get("is_dlc").and_then(Value::as_bool) == Some(true)
                            || entry.get("is_dlc").and_then(Value::as_bool) == Some(true)
                        {
                            continue;
                        }
                        if formats::string(install, &["platform"])
                            .or_else(|| formats::string(entry, &["platform"]))
                            .is_some_and(|p| p.eq_ignore_ascii_case("browser"))
                        {
                            continue;
                        }
                        let result = (|| {
                            let id = formats::string(entry, &["app_name"])
                                .or_else(|| formats::string(entry, &["appName"]))
                                .ok_or(CollectionIssue::UnsupportedFormat)?;
                            validate_heroic_id(id)?;
                            let exe_raw = formats::string(install, &["executable"])
                                .or_else(|| formats::string(entry, &["executable"]))
                                .filter(|s| !s.is_empty());
                            let folder_raw = formats::string(entry, &["folder_name"])
                                .or_else(|| formats::string(install, &["install_path"]))
                                .or_else(|| formats::string(entry, &["install_path"]))
                                .filter(|s| !s.is_empty());
                            let (directory, executable) = if let Some(folder) = folder_raw {
                                let dir = PathBuf::from(folder);
                                let exe = exe_raw.map(|e| dir.join(e));
                                (dir, exe)
                            } else {
                                let exe = PathBuf::from(
                                    exe_raw.ok_or(CollectionIssue::UnsupportedFormat)?,
                                );
                                if !gsa_storage::physical_syntax(&exe) {
                                    return Err(CollectionIssue::UnsafePath);
                                }
                                let dir =
                                    exe.parent().ok_or(CollectionIssue::UnsafePath)?.to_owned();
                                (dir, Some(exe))
                            };
                            add(
                                games,
                                instance,
                                root,
                                root,
                                &sideload_index,
                                Candidate {
                                    id,
                                    name: formats::string(entry, &["title"])
                                        .filter(|t| !t.is_empty())
                                        .unwrap_or("Heroic sideloaded app"),
                                    installation: directory,
                                    executable,
                                    build: None,
                                },
                            )
                        })();
                        if let Err(issue) = result {
                            gap(gaps, Area::Discovery, "heroic.game", issue);
                        }
                    }
                }
                Err(issue) => gap(gaps, Area::Discovery, "heroic.sideload", issue),
            }
        }
        Err(CollectionIssue::Missing) => {}
        Err(issue) => {
            any_store_present = true;
            gap(gaps, Area::Discovery, "heroic.sideload", issue);
        }
    }

    if !any_store_present {
        return Err(CollectionIssue::Missing);
    }
    Ok(())
}

fn validate_heroic_id(id: &str) -> Result<(), CollectionIssue> {
    if id.is_empty() || id == "." || id == ".." || id.contains(['/', '\\']) {
        return Err(CollectionIssue::UnsafePath);
    }
    Ok(())
}

fn heroic_gog_entries(value: &Value) -> Result<&[Value], CollectionIssue> {
    if let Some(arr) = value.as_array() {
        return Ok(arr);
    }
    let obj = value
        .as_object()
        .ok_or(CollectionIssue::UnsupportedFormat)?;
    if let Some(installed) = obj.get("installed") {
        installed
            .as_array()
            .map(Vec::as_slice)
            .ok_or(CollectionIssue::UnsupportedFormat)
    } else if obj.is_empty() {
        Ok(&[])
    } else {
        Err(CollectionIssue::UnsupportedFormat)
    }
}

fn heroic_nile_entries(value: &Value) -> Result<&[Value], CollectionIssue> {
    if let Some(arr) = value.as_array() {
        return Ok(arr);
    }
    let obj = value
        .as_object()
        .ok_or(CollectionIssue::UnsupportedFormat)?;
    if let Some(installed) = obj.get("installed") {
        installed
            .as_array()
            .map(Vec::as_slice)
            .ok_or(CollectionIssue::UnsupportedFormat)
    } else if obj.is_empty() {
        Ok(&[])
    } else {
        Err(CollectionIssue::UnsupportedFormat)
    }
}

fn heroic_sideload_entries(value: &Value) -> Result<&[Value], CollectionIssue> {
    if let Some(arr) = value.as_array() {
        return Ok(arr);
    }
    let obj = value
        .as_object()
        .ok_or(CollectionIssue::UnsupportedFormat)?;
    if let Some(games) = obj.get("games") {
        games
            .as_array()
            .map(Vec::as_slice)
            .ok_or(CollectionIssue::UnsupportedFormat)
    } else if obj.is_empty() {
        Ok(&[])
    } else {
        Err(CollectionIssue::UnsupportedFormat)
    }
}

fn heroic_gog_titles(
    host: &impl Host,
    root: &Path,
    gaps: &mut Vec<Gap>,
) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let doc = match document(host, &root.join("gog_store/library.json"), "json") {
        Ok(doc) => doc,
        Err(CollectionIssue::Missing) => return map,
        Err(issue) => {
            gap(gaps, Area::Discovery, "heroic.gog_library", issue);
            return map;
        }
    };
    let entries = doc
        .get("games")
        .and_then(Value::as_array)
        .or_else(|| doc.as_array());
    let Some(entries) = entries else {
        return map;
    };
    for item in entries {
        if let Some(id) =
            formats::string(item, &["app_name"]).or_else(|| formats::string(item, &["appName"]))
            && let Some(title) = formats::string(item, &["title"]).filter(|t| !t.is_empty())
        {
            map.insert(id.to_owned(), title.to_owned());
        }
    }
    map
}

fn heroic_nile_titles(
    host: &impl Host,
    root: &Path,
    gaps: &mut Vec<Gap>,
) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let doc = match document(host, &root.join("nile_config/library.json"), "json") {
        Ok(doc) => doc,
        Err(CollectionIssue::Missing) => {
            match document(host, &root.join("nile_config/nile/library.json"), "json") {
                Ok(doc) => doc,
                Err(CollectionIssue::Missing) => return map,
                Err(issue) => {
                    gap(gaps, Area::Discovery, "heroic.nile_library", issue);
                    return map;
                }
            }
        }
        Err(issue) => {
            gap(gaps, Area::Discovery, "heroic.nile_library", issue);
            return map;
        }
    };
    let entries = doc
        .as_array()
        .or_else(|| doc.get("games").and_then(Value::as_array));
    let Some(entries) = entries else {
        return map;
    };
    for item in entries {
        let id = formats::string(item, &["id"])
            .or_else(|| formats::string(item, &["app_name"]))
            .or_else(|| formats::string(item, &["appName"]))
            .or_else(|| formats::string(item, &["product", "id"]));
        let title = formats::string(item, &["title"])
            .or_else(|| formats::string(item, &["product", "title"]))
            .filter(|t| !t.is_empty());
        if let (Some(id), Some(title)) = (id, title) {
            map.insert(id.to_owned(), title.to_owned());
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::io::ReadOnly;
    use std::fs;

    fn write_test_file(root: &Path, rel: &str, content: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn test_paths(home: &Path) -> Paths {
        Paths {
            home: home.to_path_buf(),
            config: home.join(".config"),
            data: home.join(".local/share"),
            sys: "/sys".into(),
            proc: "/proc".into(),
            share: "/usr/share".into(),
            etc: "/etc".into(),
        }
    }

    #[test]
    fn heroic_discovers_all_four_stores_across_native_and_flatpak() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let native_heroic = home.join(".config/heroic");
        let flatpak_heroic = home.join(".var/app/com.heroicgameslauncher.hgl/config/heroic");

        // Native: Legendary + GOG (title from library.json) + Nile (title from library.json) + Sideload
        write_test_file(
            &native_heroic,
            "legendaryConfig/legendary/installed.json",
            &format!(
                r#"{{"EpicOne":{{"title":"Epic One","install_path":"{}/games/epic","executable":"Game.exe","is_dlc":false}},"EpicDlc":{{"title":"Epic DLC","install_path":"{}/games/epic","is_dlc":true}}}}"#,
                home.display(),
                home.display()
            ),
        );
        write_test_file(
            &native_heroic,
            "gog_store/installed.json",
            &format!(
                r#"{{"installed":[{{"appName":"1234567890","install_path":"{}/games/gog","executable":"GogGame.exe","platform":"windows","is_dlc":false}},{{"appName":"1234567891","install_path":"{}/games/gog","is_dlc":true}}]}}"#,
                home.display(),
                home.display()
            ),
        );
        write_test_file(
            &native_heroic,
            "gog_store/library.json",
            r#"{"games":[{"app_name":"1234567890","title":"GOG Library Title"}]}"#,
        );
        write_test_file(
            &native_heroic,
            "nile_config/installed.json",
            &format!(
                r#"[{{"id":"amzn1.adg.product.demo-1","path":"{}/games/nile"}}]"#,
                home.display()
            ),
        );
        write_test_file(
            &native_heroic,
            "nile_config/library.json",
            r#"[{"product":{"id":"amzn1.adg.product.demo-1","title":"Amazon Nile Title"}}]"#,
        );
        let h = home.display();
        write_test_file(
            &native_heroic,
            "sideload_apps/library.json",
            &format!(
                r#"{{"games":[
                    {{"app_name":"sl-win","title":"Sideload Win","install":{{"executable":"{h}/games/sl/Win.exe","platform":"windows"}},"is_installed":true}},
                    {{"app_name":"sl-uninstalled","title":"Uninstalled","install":{{"executable":"{h}/games/sl2/Game.exe","platform":"windows"}},"is_installed":false}},
                    {{"app_name":"sl-browser","title":"Browser App","install":{{"platform":"Browser"}},"is_installed":true}},
                    {{"app_name":"../bad","title":"Traversal","install":{{"executable":"{h}/games/sl/Win.exe","platform":"windows"}},"is_installed":true}}
                ]}}"#,
            ),
        );

        // Flatpak: GOG + Sideload with folder_name
        write_test_file(
            &flatpak_heroic,
            "gog_store/installed.json",
            &format!(
                r#"{{"installed":[{{"appName":"99887766","title":"Flatpak GOG","install_path":"{}/games/fp-gog","platform":"linux"}}]}}"#,
                home.display()
            ),
        );
        write_test_file(
            &flatpak_heroic,
            "sideload_apps/library.json",
            &format!(
                r#"{{"games":[{{"app_name":"fp-sl","title":"Flatpak Sideload","folder_name":"{}/games/fp-sl","install":{{"executable":"bin/app","platform":"linux"}},"is_installed":true}}]}}"#,
                home.display()
            ),
        );

        let policies: Policies = [
            ("heroic-native".into(), IntegrationPolicy::Enabled),
            ("heroic-flatpak".into(), IntegrationPolicy::Enabled),
        ]
        .into_iter()
        .collect();
        let (games, report) = discover(&ReadOnly::new(None), &test_paths(home), &policies);

        let titles: Vec<&str> = games.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(games.len(), 6, "titles={titles:?}");
        assert!(titles.contains(&"Epic One"));
        assert!(titles.contains(&"GOG Library Title"));
        assert!(titles.contains(&"Amazon Nile Title"));
        assert!(titles.contains(&"Sideload Win"));
        assert!(titles.contains(&"Flatpak GOG"));
        assert!(titles.contains(&"Flatpak Sideload"));
        assert!(
            report
                .coverage
                .iter()
                .any(|g| g.source == "heroic.game" && g.issue == CollectionIssue::UnsafePath)
        );
        assert!(
            !report
                .coverage
                .iter()
                .any(|g| g.issue == CollectionIssue::Missing)
        );
    }

    #[test]
    fn heroic_corrupt_store_does_not_block_valid_sibling_stores() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let heroic_dir = home.join(".config/heroic");
        write_test_file(&heroic_dir, "gog_store/installed.json", "{not valid json");
        write_test_file(
            &heroic_dir,
            "nile_config/nile/installed.json",
            &format!(
                r#"[{{"id":"nile-fallback-1","title":"Nile Fallback","path":"{}/games/nile-fb"}}]"#,
                home.display()
            ),
        );
        let policies: Policies = [("heroic-native".into(), IntegrationPolicy::Enabled)]
            .into_iter()
            .collect();
        let (games, report) = discover(&ReadOnly::new(None), &test_paths(home), &policies);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].title, "Nile Fallback");
        assert!(
            report
                .coverage
                .iter()
                .any(|g| g.source == "heroic.gog" && g.issue == CollectionIssue::UnsupportedFormat)
        );
    }
}
