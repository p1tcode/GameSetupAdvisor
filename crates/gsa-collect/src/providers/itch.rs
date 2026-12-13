use super::LauncherProvider;
use crate::{
    collection::{
        adapters::{Collector, Configuration},
        discovery::{self, Candidate, Paths, Policies},
        formats,
        host_snapshot::HostSnapshot,
        io::{Host, Kind, MAX_CONFIG},
        model::*,
        sqlite,
    },
    launcher_setup::LauncherTarget,
};
use serde_json::Value;
#[cfg(feature = "lutris-sqlite")]
use std::time::Duration;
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
        let install_dir = host
            .resolve_root(&item.install_dir)
            .unwrap_or_else(|_| item.install_dir.clone());
        let executable = item.executable.and_then(|exe| {
            if let Ok(rel) = exe.strip_prefix(&item.install_dir) {
                Some(install_dir.join(rel))
            } else if exe.starts_with(&install_dir) {
                Some(exe)
            } else {
                host.resolve_root(&exe)
                    .ok()
                    .filter(|resolved| resolved.starts_with(&install_dir))
            }
        });
        let index = item
            .index
            .strip_prefix(&item.install_dir)
            .map(|rel| install_dir.join(rel))
            .unwrap_or(item.index);
        if let Err(issue) = discovery::add(
            games,
            instance,
            root,
            root,
            &index,
            Candidate {
                id: &item.id,
                name: &item.title,
                installation: install_dir,
                executable,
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
    if sqlite::wal_sidecar_active(host, db_path)? {
        return Err(CollectionIssue::Ambiguous);
    }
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
    let data = sqlite::read_database_bytes(host, db_path, MAX_BUTLER_DB)?;
    let is_wal_header = data.bytes.get(18..20) == Some(&[2, 2]);
    let out = decode_butler_db(&data.bytes, db_path)?;
    if is_wal_header && out.is_empty() {
        return Err(CollectionIssue::Ambiguous);
    }
    Ok(out)
}

#[cfg(feature = "lutris-sqlite")]
fn decode_butler_db(
    bytes: &[u8],
    db_path: &Path,
) -> Result<Vec<DiscoveredItchCave>, CollectionIssue> {
    let db = sqlite::open_readonly_memory(bytes, MAX_BUTLER_DB, Duration::from_secs(2))?;
    let _ = sqlite::validate_tables(&db, &["caves", "install_locations", "games"])?;

    let mut stmt = db
        .prepare(
            "SELECT c.id, g.title, l.path, c.install_folder_name, c.verdict \
             FROM main.caves c \
             JOIN main.install_locations l ON c.install_location_id = l.id \
             LEFT JOIN main.games g ON c.game_id = g.id \
             ORDER BY c.id LIMIT 4097",
        )
        .map_err(sqlite::sql_error)?;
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
        .map_err(sqlite::sql_error)?;
    let mut out = Vec::new();
    for row in rows {
        let (id, title, loc_path, folder, verdict_raw) = row.map_err(sqlite::sql_error)?;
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
            let Ok(resolved_loc) = host.resolve_root(Path::new(loc_path)) else {
                continue;
            };
            let Ok(entries) = host.list(&resolved_loc) else {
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
                let game_dir = resolved_loc.join(folder);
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
    } else if game.index.ends_with("installs.json")
        || game.index.extension().is_some_and(|e| e == "json")
    {
        let _ = c.doc(&game.index, Area::Launcher, "itch.manifest", "json")?;
    } else if game.index.ends_with("butler.db") {
        // Verify database remains present and readable without symlink traversal.
        match c.host.file_info(&game.index) {
            Ok(_) => {}
            Err(CollectionIssue::NotCollected) => match c.host.read(&game.index, 64) {
                Ok(_) | Err(CollectionIssue::TooLarge) => {}
                Err(issue) => return Err(issue),
            },
            Err(issue) => return Err(issue),
        }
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

#[cfg(all(test, feature = "lutris-sqlite"))]
mod tests {
    use super::*;
    use crate::collection::io::ReadOnly;

    fn butler_database(rows: &[(&str, &str, &str, &str, &str)]) -> Vec<u8> {
        let mut db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE caves(id TEXT PRIMARY KEY, game_id INTEGER, install_location_id TEXT, install_folder_name TEXT, verdict TEXT); \
             CREATE TABLE install_locations(id TEXT PRIMARY KEY, path TEXT); \
             CREATE TABLE games(id INTEGER PRIMARY KEY, title TEXT);",
        )
        .unwrap();
        for (idx, (cave_id, title, loc_path, folder, verdict)) in rows.iter().enumerate() {
            let gid = (idx + 1) as i64;
            let lid = format!("loc-{idx}");
            db.execute(
                "INSERT INTO install_locations(id, path) VALUES (?1, ?2)",
                rusqlite::params![lid, loc_path],
            )
            .unwrap();
            db.execute(
                "INSERT INTO games(id, title) VALUES (?1, ?2)",
                rusqlite::params![gid, title],
            )
            .unwrap();
            db.execute(
                "INSERT INTO caves(id, game_id, install_location_id, install_folder_name, verdict) VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![cave_id, gid, lid, folder, verdict],
            )
            .unwrap();
        }
        db.serialize(rusqlite::MAIN_DB).unwrap().to_vec()
    }

    #[test]
    fn butler_db_rejects_dirty_sidecars_and_empty_wal_databases() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("butler.db");
        let loc_path = tmp.path().join("apps");
        std::fs::create_dir_all(loc_path.join("cave-dir")).unwrap();

        let bytes = butler_database(&[(
            "cave-1",
            "Test Cave",
            loc_path.to_str().unwrap(),
            "cave-dir",
            r#"{"candidates":[{"path":"game.x86_64"}]}"#,
        )]);
        std::fs::write(&db_path, &bytes).unwrap();

        let host = ReadOnly::new(None);
        // Clean read succeeds via streaming
        let caves = discover_from_butler_db(&host, &db_path).unwrap();
        assert_eq!(caves.len(), 1);
        assert_eq!(caves[0].title, "Test Cave");

        // Empty -wal / -journal sidecars are permitted; non-empty fail with Ambiguous
        for suffix in ["-wal", "-journal"] {
            let sidecar = PathBuf::from(format!("{}{suffix}", db_path.display()));
            std::fs::write(&sidecar, b"").unwrap();
            assert_eq!(discover_from_butler_db(&host, &db_path).unwrap().len(), 1);

            std::fs::write(&sidecar, b"dirty").unwrap();
            assert_eq!(
                discover_from_butler_db(&host, &db_path).err(),
                Some(CollectionIssue::Ambiguous)
            );
            std::fs::remove_file(&sidecar).unwrap();
        }

        // Empty WAL-mode [2, 2] database returns Ambiguous
        let mut empty_wal = butler_database(&[]);
        empty_wal[18..20].copy_from_slice(&[2, 2]);
        std::fs::write(&db_path, &empty_wal).unwrap();
        assert_eq!(
            discover_from_butler_db(&host, &db_path).err(),
            Some(CollectionIssue::Ambiguous)
        );
    }

    #[test]
    fn butler_db_rejects_view_and_generated_column_schema_tampering() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("butler.db");
        let host = ReadOnly::new(None);

        for ddl in [
            "CREATE VIEW caves AS SELECT '1' AS id, 1 AS game_id, 'l' AS install_location_id, 'f' AS install_folder_name, NULL AS verdict; \
             CREATE TABLE install_locations(id TEXT PRIMARY KEY, path TEXT); \
             CREATE TABLE games(id INTEGER PRIMARY KEY, title TEXT);",
            "CREATE TABLE caves(id TEXT PRIMARY KEY, game_id INTEGER, install_location_id TEXT, install_folder_name TEXT, verdict TEXT, gen TEXT GENERATED ALWAYS AS (id || 'x')); \
             CREATE TABLE install_locations(id TEXT PRIMARY KEY, path TEXT); \
             CREATE TABLE games(id INTEGER PRIMARY KEY, title TEXT);",
        ] {
            let mut db = rusqlite::Connection::open_in_memory().unwrap();
            db.execute_batch(ddl).unwrap();
            std::fs::write(&db_path, db.serialize(rusqlite::MAIN_DB).unwrap().to_vec()).unwrap();
            assert_eq!(
                discover_from_butler_db(&host, &db_path).err(),
                Some(CollectionIssue::UnsupportedFormat)
            );
        }
    }

    #[test]
    fn butler_db_uses_dedicated_stream_budget_independently_of_read_cap() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("butler.db");
        let loc_path = tmp.path().join("apps");
        std::fs::create_dir_all(loc_path.join("cave-dir")).unwrap();
        std::fs::write(
            &db_path,
            butler_database(&[(
                "cave-1",
                "Streamed Cave",
                loc_path.to_str().unwrap(),
                "cave-dir",
                "",
            )]),
        )
        .unwrap();

        let dummy = tmp.path().join("dummy.bin");
        std::fs::write(&dummy, vec![b'z'; 2 * 1024 * 1024]).unwrap();

        let host = ReadOnly::new(None);
        for _ in 0..32 {
            assert!(host.read(&dummy, 2 * 1024 * 1024).is_ok());
        }
        assert_eq!(
            host.read(&dummy, 2 * 1024 * 1024).err(),
            Some(CollectionIssue::Limit)
        );

        // Even with ReadOnly's 64 MiB read() cap exhausted, butler.db streams cleanly.
        let caves = discover_from_butler_db(&host, &db_path).unwrap();
        assert_eq!(caves.len(), 1);
        assert_eq!(caves[0].title, "Streamed Cave");
    }

    #[test]
    fn butler_db_symlinked_install_root_collects_and_detects_db_removal_or_symlink() {
        use std::os::unix::fs::symlink;

        let tmp = tempfile::tempdir().unwrap();
        let real_home = tmp.path().join("var_home/user");
        let real_game = real_home.join("itch-games/cave-dir");
        std::fs::create_dir_all(&real_game).unwrap();
        std::fs::write(real_game.join("game.exe"), b"MZ").unwrap();

        let sym_home = tmp.path().join("home");
        symlink(tmp.path().join("var_home"), &sym_home).unwrap();
        let sym_apps_loc = sym_home.join("user/itch-games");

        let config_itch = real_home.join(".config/itch");
        let db_path = config_itch.join("db/butler.db");
        std::fs::create_dir_all(db_path.parent().unwrap()).unwrap();
        std::fs::write(
            &db_path,
            butler_database(&[(
                "cave-1",
                "Symlinked Cave",
                sym_apps_loc.to_str().unwrap(),
                "cave-dir",
                r#"{"candidates":[{"path":"game.exe"}]}"#,
            )]),
        )
        .unwrap();

        let paths = Paths {
            home: sym_home.join("user"),
            config: sym_home.join("user/.config"),
            data: sym_home.join("user/.local/share"),
            sys: "/sys".into(),
            proc: "/proc".into(),
            share: "/usr/share".into(),
            etc: "/etc".into(),
        };
        let policies: Policies = [("itch-native".into(), IntegrationPolicy::Enabled)]
            .into_iter()
            .collect();
        let host = ReadOnly::new(None);
        let (games, _) = discovery::discover(&host, &paths, &policies);
        let game = games
            .into_iter()
            .find(|g| g.instance.id == "itch-native" && g.title == "Symlinked Cave")
            .expect("cave discovered");
        assert_eq!(game.installation, real_game);
        assert_eq!(
            game.executable.as_deref(),
            Some(real_game.join("game.exe").as_path())
        );

        let mut cfg = Configuration::default();
        collect_itch(&mut Collector::new(&host), &game, &mut cfg).unwrap();
        assert!(!cfg.identity_changed);
        assert_eq!(cfg.execution.platform, LaunchPlatform::Windows);

        // Replacing butler.db with a symlink must fail closed.
        let decoy = tmp.path().join("decoy.db");
        std::fs::write(&decoy, b"decoy").unwrap();
        std::fs::remove_file(&db_path).unwrap();
        symlink(&decoy, &db_path).unwrap();
        let mut cfg_sym = Configuration::default();
        assert_eq!(
            collect_itch(&mut Collector::new(&host), &game, &mut cfg_sym).err(),
            Some(CollectionIssue::UnsafePath)
        );
        assert!(cfg_sym.identity_changed);

        // Removing butler.db must fail with Missing.
        std::fs::remove_file(&db_path).unwrap();
        let mut cfg_missing = Configuration::default();
        assert_eq!(
            collect_itch(&mut Collector::new(&host), &game, &mut cfg_missing).err(),
            Some(CollectionIssue::Missing)
        );
        assert!(cfg_missing.identity_changed);
    }
}

#[cfg(test)]
mod manifest_tests {
    use super::*;
    use crate::collection::io::ReadOnly;
    use std::os::unix::fs::symlink;

    #[test]
    fn itch_manifests_canonicalize_symlinked_install_roots_and_reverify_apps_json() {
        let tmp = tempfile::tempdir().unwrap();
        let real_home = tmp.path().join("var_home/user");
        let real_game_a = real_home.join("games/alpha");
        let real_game_b = real_home.join("games/beta");
        std::fs::create_dir_all(&real_game_a).unwrap();
        std::fs::create_dir_all(&real_game_b).unwrap();
        std::fs::write(real_game_a.join("alpha.x86_64"), b"\x7fELF").unwrap();
        std::fs::write(real_game_b.join("beta.exe"), b"MZ").unwrap();
        std::fs::write(
            real_game_b.join(".itch.toml"),
            "[[actions]]\nname = \"Beta\"\npath = \"beta.exe\"\n",
        )
        .unwrap();

        let sym_home = tmp.path().join("home");
        symlink(tmp.path().join("var_home"), &sym_home).unwrap();

        let config_itch = real_home.join(".config/itch");
        let app_manifest = config_itch.join("apps/alpha.json");
        std::fs::create_dir_all(app_manifest.parent().unwrap()).unwrap();
        std::fs::write(
            &app_manifest,
            format!(
                r#"{{"id":"alpha","title":"Alpha","install_path":"{}","executable":"alpha.x86_64"}}"#,
                sym_home.join("user/games/alpha").display()
            ),
        )
        .unwrap();
        std::fs::write(
            config_itch.join("config.json"),
            format!(
                r#"{{"installLocations":{{"loc0":{{"path":"{}"}}}}}}"#,
                sym_home.join("user/games").display()
            ),
        )
        .unwrap();

        let paths = Paths {
            home: sym_home.join("user"),
            config: sym_home.join("user/.config"),
            data: sym_home.join("user/.local/share"),
            sys: "/sys".into(),
            proc: "/proc".into(),
            share: "/usr/share".into(),
            etc: "/etc".into(),
        };
        let policies: Policies = [("itch-native".into(), IntegrationPolicy::Enabled)]
            .into_iter()
            .collect();
        let host = ReadOnly::new(None);
        let (games, _) = discovery::discover(&host, &paths, &policies);

        let alpha = games
            .iter()
            .find(|g| g.title == "Alpha")
            .expect("apps/alpha.json discovered");
        assert_eq!(alpha.installation, real_game_a);
        let mut cfg_a = Configuration::default();
        collect_itch(&mut Collector::new(&host), alpha, &mut cfg_a).unwrap();
        assert!(!cfg_a.identity_changed);

        let beta = games
            .iter()
            .find(|g| g.title == "Beta")
            .expect(".itch.toml discovered");
        assert_eq!(beta.installation, real_game_b);
        assert_eq!(beta.index, real_game_b.join(".itch.toml"));
        let mut cfg_b = Configuration::default();
        collect_itch(&mut Collector::new(&host), beta, &mut cfg_b).unwrap();
        assert!(!cfg_b.identity_changed);

        // Removing apps/alpha.json must fail re-verification in collect_itch.
        std::fs::remove_file(&app_manifest).unwrap();
        let mut cfg_a_missing = Configuration::default();
        assert_eq!(
            collect_itch(&mut Collector::new(&host), alpha, &mut cfg_a_missing).err(),
            Some(CollectionIssue::Missing)
        );
        assert!(cfg_a_missing.identity_changed);
    }
}
