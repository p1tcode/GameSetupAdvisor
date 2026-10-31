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

pub(crate) struct Paths {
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

pub(crate) fn discover(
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
                    Launcher::Lutris => "lutris-0.5.22-yaml-mapping-subset",
                    _ => "heroic-2.22.4-legendary-subset",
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
                Launcher::Steam => {
                    if flatpak {
                        vec![data.join("Steam"), base.join(".local/share/Steam")]
                    } else {
                        vec![
                            data.join("Steam"),
                            paths.home.join(".steam/root"),
                            paths.home.join(".steam/steam"),
                        ]
                    }
                }
                Launcher::Faugus => vec![data.join("faugus-launcher")],
                Launcher::Lutris => vec![data.join("lutris"), config.join("lutris")],
                _ => vec![config.join("heroic")],
            };
            let mut seen = BTreeSet::new();
            for candidate in roots {
                let root = match host.resolve_root(&candidate) {
                    Ok(root) => root,
                    Err(CollectionIssue::Missing) => continue,
                    Err(issue) => {
                        gap(&mut gaps, Area::Discovery, &instance.id, issue);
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
                    Launcher::Lutris => lutris(host, &instance, &root, &mut games, &mut gaps),
                    _ => heroic(host, &instance, &root, &mut games),
                };
                if let Err(issue) = result {
                    gap(&mut gaps, Area::Discovery, &instance.id, issue);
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
        schema_version: crate::model::SchemaVersion::V1,
        envelope: DiscoveryEnvelope::Discovery,
        tool: crate::model::Tool::Gamesetupadvisor,
        tool_version: crate::VERSION.into(),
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
    if !crate::guard::physical_syntax(&installation)
        || installation == Path::new("/")
        || id.is_empty()
        || id.len() > 256
        || games.len() >= 4096
        || executable
            .as_ref()
            .is_some_and(|p| !crate::guard::physical_syntax(p) || !p.starts_with(&installation))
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
    games: &mut Vec<Game>,
    gaps: &mut Vec<Gap>,
) -> Result<(), CollectionIssue> {
    for entry in host.list(&root.join("games"))? {
        let Some(filename) = entry.name.to_str() else {
            continue;
        };
        if entry.kind != Kind::File || !filename.ends_with(".yml") {
            continue;
        }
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
                    name: formats::string(&value, &["name"]).unwrap_or(&lutris_title(filename)),
                    installation: dir,
                    executable: Some(exe),
                    build: None,
                },
            )
        })();
        if let Err(issue) = result {
            gap(gaps, Area::Discovery, "lutris.game", issue);
        }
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
) -> Result<(), CollectionIssue> {
    let index = root.join("legendaryConfig/legendary/installed.json");
    let value = document(host, &index, "json")?;
    for (id, game) in value
        .as_object()
        .ok_or(CollectionIssue::UnsupportedFormat)?
    {
        let directory = PathBuf::from(
            formats::string(game, &["install_path"]).ok_or(CollectionIssue::UnsupportedFormat)?,
        );
        let executable = formats::string(game, &["executable"]).map(|exe| directory.join(exe));
        add(
            games,
            instance,
            root,
            root,
            &index,
            Candidate {
                id,
                name: formats::string(game, &["title"]).unwrap_or("Heroic game"),
                installation: directory,
                executable,
                build: None,
            },
        )?;
    }
    Ok(())
}
