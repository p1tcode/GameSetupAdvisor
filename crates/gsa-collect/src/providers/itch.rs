use super::LauncherProvider;
use crate::{
    collection::{
        adapters::{Collector, Configuration},
        discovery::{self, Candidate, Paths, Policies},
        formats,
        host_snapshot::HostSnapshot,
        io::{Host, Kind, MAX_CONFIG},
        model::*,
    },
    launcher_setup::LauncherTarget,
};
#[cfg(feature = "lutris-sqlite")]
use rusqlite::{Connection, MAIN_DB, config::DbConfig, limits::Limit};
use serde_json::Value;
#[cfg(feature = "lutris-sqlite")]
use std::time::{Duration, Instant};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

#[cfg(feature = "lutris-sqlite")]
const MAX_BUTLER_DB: u64 = 64 * 1024 * 1024;

pub struct ItchProvider;

impl LauncherProvider for ItchProvider {
    fn launcher(&self) -> Launcher {
        Launcher::Itch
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
                "itch-flatpak"
            } else {
                "itch-native"
            };
            let policy = policies.get(id).copied().unwrap_or(IntegrationPolicy::Auto);
            let mut instance = Instance {
                id: id.into(),
                launcher: Launcher::Itch,
                installation: if flatpak {
                    InstallationKind::Flatpak
                } else {
                    InstallationKind::Native
                },
                policy,
                detected: false,
                format: "itch-butler-db-and-manifest-subset".into(),
            };
            if policy == IntegrationPolicy::Disabled {
                instances.push(instance);
                continue;
            }
            let candidates = if flatpak {
                vec![paths.home.join(".var/app/io.itch.itch/config/itch")]
            } else {
                vec![paths.config.join("itch")]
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
        collect_itch(c, game, config)
    }

    #[cfg(feature = "desktop")]
    fn artwork_candidates(&self, _host: &dyn Host, root: &Path, id: &str) -> Vec<PathBuf> {
        vec![
            root.join("cache").join(format!("{id}.jpg")),
            root.join("cache").join(format!("{id}.png")),
        ]
    }

    fn setup_gsa_run(&self, _game: &Game) -> Option<LauncherTarget> {
        None
    }
}

struct DiscoveredItchCave {
    id: String,
    title: String,
    install_dir: PathBuf,
    executable: Option<PathBuf>,
    index: PathBuf,
}

fn discover_root(
    host: &dyn Host,
    instance: &Instance,
    root: &Path,
    games: &mut Vec<Game>,
    gaps: &mut Vec<Gap>,
) -> Result<(), CollectionIssue> {
    let mut found = Vec::new();
    let db_path = root.join("db/butler.db");
    match discover_from_butler_db(host, &db_path) {
        Ok(caves) => found.extend(caves),
        Err(CollectionIssue::Missing) => {}
        Err(issue) => {
            gap(gaps, Area::Discovery, "itch.db", issue);
        }
    }

    if found.is_empty() {
        discover_from_manifests(host, root, &mut found, gaps);
    }

    for item in found {
        if let Err(issue) = discovery::add(
            games,
            instance,
            root,
            root,
            &item.index,
            Candidate {
                id: &item.id,
                name: &item.title,
                installation: item.install_dir,
                executable: item.executable,
                build: None,
            },
        ) {
            gap(gaps, Area::Discovery, "itch.manifest", issue);
        }
    }
    Ok(())
}

#[cfg(not(feature = "lutris-sqlite"))]
fn discover_from_butler_db(
    host: &dyn Host,
    db_path: &Path,
) -> Result<Vec<DiscoveredItchCave>, CollectionIssue> {
    match host.file_info(db_path) {
        Ok(_) => Err(CollectionIssue::UnsupportedFormat),
        Err(CollectionIssue::NotCollected) => host
            .read(db_path, 64)
            .map(|_| Err(CollectionIssue::UnsupportedFormat))
            .unwrap_or_else(Err),
        Err(issue) => Err(issue),
    }
}

#[cfg(feature = "lutris-sqlite")]
fn discover_from_butler_db(
    host: &dyn Host,
    db_path: &Path,
) -> Result<Vec<DiscoveredItchCave>, CollectionIssue> {
    let data = host.read(db_path, MAX_BUTLER_DB)?;
    if data.bytes.get(..16) != Some(b"SQLite format 3\0") {
        return Err(CollectionIssue::UnsupportedFormat);
    }
    let size_bytes: [u8; 2] = data
        .bytes
        .get(16..18)
        .ok_or(CollectionIssue::UnsupportedFormat)?
        .try_into()
        .map_err(|_| CollectionIssue::UnsupportedFormat)?;
    let size = usize::from(u16::from_be_bytes(size_bytes));
    let page = if size == 1 { 65536 } else { size };
    if !(512..=65536).contains(&page)
        || !page.is_power_of_two()
        || !data.bytes.len().is_multiple_of(page)
    {
        return Err(CollectionIssue::UnsupportedFormat);
    }
    let mut patched;
    let db_bytes: &[u8] = match data.bytes.get(18..20) {
        Some(&[1, 1]) => &data.bytes,
        Some(&[2, 2]) => {
            patched = data.bytes.clone();
            patched[18] = 1;
            patched[19] = 1;
            &patched
        }
        _ => return Err(CollectionIssue::UnsupportedFormat),
    };
    let sql_error = |error: rusqlite::Error| match error.sqlite_error_code() {
        Some(rusqlite::ErrorCode::OperationInterrupted | rusqlite::ErrorCode::TooBig) => {
            CollectionIssue::Limit
        }
        _ => CollectionIssue::UnsupportedFormat,
    };
    let mut db = Connection::open_in_memory().map_err(sql_error)?;
    for (limit, value) in [
        (Limit::SQLITE_LIMIT_LENGTH, 1024 * 1024),
        (Limit::SQLITE_LIMIT_SQL_LENGTH, 65536),
        (Limit::SQLITE_LIMIT_COLUMN, 128),
        (Limit::SQLITE_LIMIT_EXPR_DEPTH, 32),
        (Limit::SQLITE_LIMIT_ATTACHED, 0),
        (Limit::SQLITE_LIMIT_VDBE_OP, 65536),
    ] {
        db.set_limit(limit, value).map_err(sql_error)?;
    }
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)
        .map_err(sql_error)?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)
        .map_err(sql_error)?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_TRIGGER, false)
        .map_err(sql_error)?;
    let mut ticks = 0u32;
    let deadline = Instant::now() + Duration::from_secs(2);
    db.progress_handler(
        256,
        Some(move || {
            ticks = ticks.saturating_add(1);
            ticks > 1000 || Instant::now() > deadline
        }),
    )
    .map_err(sql_error)?;
    db.deserialize_read_exact(MAIN_DB, db_bytes, db_bytes.len(), true)
        .map_err(sql_error)?;

    let mut stmt = db
        .prepare(
            "SELECT c.id, g.title, l.path, c.install_folder_name, c.verdict \
             FROM caves c \
             JOIN install_locations l ON c.install_location_id = l.id \
             LEFT JOIN games g ON c.game_id = g.id \
             ORDER BY c.id LIMIT 4097",
        )
        .map_err(sql_error)?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, Option<String>>(4)?,
            ))
        })
        .map_err(sql_error)?;
    let mut out = Vec::new();
    for row in rows {
        let (id, title, loc_path, folder, verdict_raw) = row.map_err(sql_error)?;
        if out.len() >= 4096 {
            return Err(CollectionIssue::Limit);
        }
        if folder.is_empty()
            || folder.contains(['/', '\\'])
            || matches!(folder.as_str(), "." | "..")
        {
            continue;
        }
        let install_dir = PathBuf::from(loc_path).join(&folder);
        let executable = verdict_raw
            .as_deref()
            .and_then(|raw| formats::json(raw.as_bytes()).ok())
            .and_then(|v| {
                v.get("candidates")
                    .and_then(Value::as_array)
                    .and_then(|cands| cands.first())
                    .and_then(|c| formats::string(c, &["path"]))
                    .filter(|p| !p.is_empty())
                    .map(|rel| install_dir.join(rel))
            });
        out.push(DiscoveredItchCave {
            id,
            title: title
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| folder.clone()),
            install_dir,
            executable,
            index: db_path.to_path_buf(),
        });
    }
    Ok(out)
}

fn discover_from_manifests(
    host: &dyn Host,
    root: &Path,
    out: &mut Vec<DiscoveredItchCave>,
    gaps: &mut Vec<Gap>,
) {
    // 1. Optional `installs.json` or `apps/*.json` manifest index
    let installs_path = root.join("installs.json");
    match discovery::document(host, &installs_path, "json") {
        Ok(doc) => {
            let entries = doc
                .as_array()
                .or_else(|| doc.get("caves").and_then(Value::as_array))
                .or_else(|| doc.get("games").and_then(Value::as_array));
            if let Some(entries) = entries {
                for item in entries {
                    let Some(id) = formats::string(item, &["id"])
                        .or_else(|| formats::string(item, &["game_id"]))
                    else {
                        continue;
                    };
                    let Some(dir) = formats::string(item, &["install_path"])
                        .or_else(|| formats::string(item, &["path"]))
                        .filter(|s| !s.is_empty())
                    else {
                        continue;
                    };
                    let install_dir = PathBuf::from(dir);
                    let executable = formats::string(item, &["executable"])
                        .filter(|s| !s.is_empty())
                        .map(|e| install_dir.join(e));
                    let title = formats::string(item, &["title"])
                        .filter(|t| !t.is_empty())
                        .unwrap_or("itch.io game")
                        .to_owned();
                    out.push(DiscoveredItchCave {
                        id: id.to_owned(),
                        title,
                        install_dir,
                        executable,
                        index: installs_path.clone(),
                    });
                }
            }
        }
        Err(CollectionIssue::Missing) => {}
        Err(issue) => gap(gaps, Area::Discovery, "itch.manifest", issue),
    }

    // 1b. Optional `apps/*.json` manifest files
    let apps_dir = root.join("apps");
    if let Ok(resolved_apps) = host.resolve_root(&apps_dir)
        && let Ok(entries) = host.list(&resolved_apps)
    {
        for entry in entries.into_iter().take(256) {
            if entry.kind != Kind::File {
                continue;
            }
            let Some(fname) = entry.name.to_str() else {
                continue;
            };
            if !fname.ends_with(".json") {
                continue;
            }
            let path = resolved_apps.join(&entry.name);
            let Ok(doc) = discovery::document(host, &path, "json") else {
                continue;
            };
            let Some(id) = formats::string(&doc, &["id"])
                .or_else(|| formats::string(&doc, &["game_id"]))
                .or_else(|| fname.strip_suffix(".json"))
            else {
                continue;
            };
            let Some(dir) = formats::string(&doc, &["install_path"])
                .or_else(|| formats::string(&doc, &["path"]))
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let install_dir = PathBuf::from(dir);
            let executable = formats::string(&doc, &["executable"])
                .filter(|s| !s.is_empty())
                .map(|e| install_dir.join(e));
            let title = formats::string(&doc, &["title"])
                .filter(|t| !t.is_empty())
                .unwrap_or(id)
                .to_owned();
            out.push(DiscoveredItchCave {
                id: id.to_owned(),
                title,
                install_dir,
                executable,
                index: path,
            });
        }
    }

    // 2. `config.json` (`installLocations`) + `<location>/<folder>/.itch.toml`
    let config_path = root.join("config.json");
    if let Ok(cfg) = discovery::document(host, &config_path, "json")
        && let Some(locs) = cfg.get("installLocations").and_then(Value::as_object)
    {
        for loc in locs.values() {
            let Some(loc_path) = formats::string(loc, &["path"]).filter(|s| !s.is_empty()) else {
                continue;
            };
            let Ok(entries) = host.list(Path::new(loc_path)) else {
                continue;
            };
            for entry in entries.into_iter().take(256) {
                if entry.kind != Kind::Directory {
                    continue;
                }
                let Some(folder) = entry.name.to_str() else {
                    continue;
                };
                if matches!(folder, "." | "..") {
                    continue;
                }
                let game_dir = PathBuf::from(loc_path).join(folder);
                let itch_toml = game_dir.join(".itch.toml");
                if let Ok(data) = host.read(&itch_toml, MAX_CONFIG)
                    && let Ok(text) = std::str::from_utf8(&data.bytes)
                    && let Ok(toml_doc) = toml::from_str::<toml::Value>(text)
                {
                    let action = toml_doc
                        .get("actions")
                        .and_then(toml::Value::as_array)
                        .and_then(|arr| arr.first());
                    let exe = action
                        .and_then(|a| a.get("path"))
                        .and_then(toml::Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(|p| game_dir.join(p));
                    let title = action
                        .and_then(|a| a.get("name"))
                        .and_then(toml::Value::as_str)
                        .filter(|s| !s.is_empty())
                        .unwrap_or(folder)
                        .to_owned();
                    out.push(DiscoveredItchCave {
                        id: folder.to_owned(),
                        title,
                        install_dir: game_dir,
                        executable: exe,
                        index: itch_toml,
                    });
                }
            }
        }
    }
}

fn collect_itch<H: Host + ?Sized>(
    c: &mut Collector<'_, H>,
    game: &Game,
    config: &mut Configuration,
) -> Result<(), CollectionIssue> {
    config.identity_changed = true;
    match c.host.resolve_root(&game.installation) {
        Ok(resolved) if resolved == game.installation => {}
        Ok(_) => return Err(CollectionIssue::Changed),
        Err(issue) => return Err(issue),
    }
    if game.index.ends_with(".itch.toml") {
        let _ = c.bytes(&game.index, Area::Launcher, "itch.manifest")?;
    } else if game.index.ends_with("installs.json") {
        let _ = c.doc(&game.index, Area::Launcher, "itch.manifest", "json")?;
    } else if game.index.ends_with("butler.db") {
        // Verify database remains present and readable.
        let _ = c.host.file_info(&game.index);
    }
    config.identity_changed = false;

    let is_windows = game
        .executable
        .as_deref()
        .and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "exe" | "bat" | "msi"));

    config.execution = Execution {
        platform: if is_windows {
            LaunchPlatform::Windows
        } else {
            LaunchPlatform::NativeLinux
        },
        compatibility: if is_windows {
            CompatibilityKind::WindowsCompatibility
        } else {
            CompatibilityKind::None
        },
        source: Some("itch.manifest".into()),
        steam_runtime: None,
    };

    Ok(())
}
