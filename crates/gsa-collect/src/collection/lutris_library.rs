//! Lutris library identity from a bounded, read-only in-memory SQLite copy.
//! SQLite never receives a launcher path or opens a launcher database itself.
use super::{
    io::{Host, MAX_CONFIG},
    model::CollectionIssue as Issue,
};
#[cfg(feature = "lutris-sqlite")]
use rusqlite::{Connection, MAIN_DB, config::DbConfig, limits::Limit};
#[cfg(feature = "lutris-sqlite")]
use std::time::{Duration, Instant};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

const MAX_DATABASE: u64 = 16 * 1024 * 1024;
#[derive(Clone)]
pub struct Index {
    pub path: PathBuf,
    pub data_root: PathBuf,
    pub runner: Option<Runner>,
    #[cfg(feature = "desktop")]
    pub cover_slug: Option<String>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct LibraryGame {
    pub name: String,
    pub slug: Option<String>,
    pub runner: Option<Runner>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runner {
    Wine,
    Linux,
    Other,
}
pub struct Library {
    pub games: BTreeMap<String, LibraryGame>,
    pub sha256: String,
}

/// Only the requested path is read from this mixed launcher file.
pub(super) fn configured_path(
    host: &(impl Host + ?Sized),
    config: &Path,
    field: &str,
    default: PathBuf,
) -> Result<PathBuf, Issue> {
    let bytes = match host.read(&config.join("lutris.conf"), MAX_CONFIG) {
        Ok(data) => Some(data.bytes),
        Err(Issue::Missing) => None,
        Err(issue) => return Err(issue),
    };
    let mut custom = None;
    if let Some(bytes) = bytes {
        // ConfigParser treats quote characters literally; the shared scalar INI
        // reader strips double quotes, so reject that unsupported path spelling.
        let text = std::str::from_utf8(&bytes).map_err(|_| Issue::UnsupportedFormat)?;
        if text
            .lines()
            .filter_map(|line| line.split_once('='))
            .any(|(key, value)| key.trim().eq_ignore_ascii_case(field) && value.contains('"'))
        {
            return Err(Issue::UnsupportedFormat);
        }
        for ((section, key), value) in super::tools::ini(&bytes)? {
            if key.eq_ignore_ascii_case(field) {
                if section == "DEFAULT" {
                    return Err(Issue::UnsupportedFormat);
                }
                if section == "lutris" && custom.replace(value).is_some() {
                    return Err(Issue::Ambiguous);
                }
            }
        }
    }
    Ok(match custom.filter(|s| !s.is_empty()) {
        Some(path) if !path.contains('%') && gsa_storage::physical_syntax(Path::new(&path)) => {
            PathBuf::from(path)
        }
        Some(_) => return Err(Issue::UnsafePath),
        None => default,
    })
}

pub fn location(host: &(impl Host + ?Sized), config: &Path, data: &Path) -> Result<PathBuf, Issue> {
    let path = configured_path(host, config, "pga_path", data.join("pga.db"))?;
    // Known index-directory aliases may be resolved; the database itself may not.
    let parent = host.resolve_root(path.parent().ok_or(Issue::UnsafePath)?)?;
    Ok(parent.join(path.file_name().ok_or(Issue::UnsafePath)?))
}

fn wal_sidecar_active(host: &(impl Host + ?Sized), path: &Path) -> Result<bool, Issue> {
    let name = path.file_name().ok_or(Issue::UnsafePath)?;
    let parent = path.parent().ok_or(Issue::UnsafePath)?;
    for entry in host.list(parent)? {
        for suffix in ["-wal", "-journal"] {
            let mut sidecar = name.to_os_string();
            sidecar.push(suffix);
            if entry.name == sidecar {
                let sidecar_path = parent.join(&sidecar);
                let non_empty = match host.file_info(&sidecar_path) {
                    Ok(info) => info.bytes > 0,
                    Err(Issue::NotCollected) => host
                        .read(&sidecar_path, 64)
                        .map_or(true, |d| !d.bytes.is_empty()),
                    Err(_) => true,
                };
                if non_empty {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

pub fn read(host: &(impl Host + ?Sized), path: &Path) -> Result<Library, Issue> {
    if wal_sidecar_active(host, path)? {
        return Err(Issue::Ambiguous);
    }
    let data = host.read(path, MAX_DATABASE)?;
    let is_wal_header = data.bytes.get(18..20) == Some(&[2, 2]);
    let games = decode(&data.bytes)?;
    let after = host.read(path, MAX_DATABASE)?;
    if after.hash != data.hash || wal_sidecar_active(host, path)? {
        return Err(Issue::Changed);
    }
    if is_wal_header && games.is_empty() {
        return Err(Issue::Ambiguous);
    }
    Ok(Library {
        games,
        sha256: data.hash,
    })
}

#[cfg(feature = "lutris-sqlite")]
fn sql_error(error: rusqlite::Error) -> Issue {
    match error.sqlite_error_code() {
        Some(rusqlite::ErrorCode::OperationInterrupted | rusqlite::ErrorCode::TooBig) => {
            Issue::Limit
        }
        _ => Issue::UnsupportedFormat,
    }
}
#[cfg(not(feature = "lutris-sqlite"))]
pub fn decode(_bytes: &[u8]) -> Result<BTreeMap<String, LibraryGame>, Issue> {
    Err(Issue::UnsupportedFormat)
}

#[cfg(feature = "lutris-sqlite")]
pub fn decode(bytes: &[u8]) -> Result<BTreeMap<String, LibraryGame>, Issue> {
    if bytes.len() as u64 > MAX_DATABASE {
        return Err(Issue::TooLarge);
    }
    if bytes.get(..16) != Some(b"SQLite format 3\0") {
        return Err(Issue::UnsupportedFormat);
    }
    let size = bytes.get(16..18).ok_or(Issue::UnsupportedFormat)?;
    let size_bytes: [u8; 2] = size.try_into().map_err(|_| Issue::UnsupportedFormat)?;
    let size = usize::from(u16::from_be_bytes(size_bytes));
    let page = if size == 1 { 65536 } else { size };
    if !(512..=65536).contains(&page)
        || !page.is_power_of_two()
        || !bytes.len().is_multiple_of(page)
    {
        return Err(Issue::UnsupportedFormat);
    }
    // Deserialization does not open a -wal sidecar; for clean WAL-mode databases
    // (empty/checkpointed -wal), normalize the in-memory copy's format bytes to
    // rollback mode [1, 1] for read-only in-memory querying.
    let mut patched;
    let db_bytes = match bytes.get(18..20) {
        Some(&[1, 1]) => bytes,
        Some(&[2, 2]) => {
            patched = bytes.to_vec();
            patched[18] = 1;
            patched[19] = 1;
            &patched
        }
        _ => return Err(Issue::UnsupportedFormat),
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
    db.execute_batch("PRAGMA temp_store=MEMORY; PRAGMA query_only=ON;")
        .map_err(sql_error)?;
    let started = Instant::now();
    let mut ticks = 0;
    db.progress_handler(
        1000,
        Some(move || {
            ticks += 1;
            ticks > 1000 || started.elapsed() > Duration::from_secs(1)
        }),
    )
    .map_err(sql_error)?;
    db.deserialize_read_exact(MAIN_DB, db_bytes, db_bytes.len(), true)
        .map_err(sql_error)?;
    let mut has_slug = false;
    let mut has_runner = false;
    for (table, pragma) in [
        ("games", "PRAGMA main.table_xinfo('games')"),
        ("categories", "PRAGMA main.table_xinfo('categories')"),
        (
            "games_categories",
            "PRAGMA main.table_xinfo('games_categories')",
        ),
    ] {
        let (kind, definition): (String, String) = db
            .query_row(
                "SELECT type, sql FROM main.sqlite_schema WHERE name=?1",
                [table],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(sql_error)?;
        if kind != "table" || !definition.to_ascii_lowercase().starts_with("create table ") {
            return Err(Issue::UnsupportedFormat);
        }
        // Reject generated/hidden columns; the projection must only read stored data.
        let mut info = db.prepare(pragma).map_err(sql_error)?;
        let mut columns = info.query([]).map_err(sql_error)?;
        while let Some(row) = columns.next().map_err(sql_error)? {
            if row.get::<_, i64>(6).map_err(sql_error)? != 0 {
                return Err(Issue::UnsupportedFormat);
            }
            if table == "games" {
                match row.get::<_, String>(1).map_err(sql_error)?.as_str() {
                    "slug" => has_slug = true,
                    "runner" => has_runner = true,
                    _ => {}
                }
            }
        }
    }
    let slug_column = if has_slug { "g.slug" } else { "NULL" };
    let runner_column = if has_runner { "g.runner" } else { "NULL" };
    let mut statement = db
        .prepare(&format!("SELECT g.name, g.configpath, {slug_column}, {runner_column} FROM main.games AS g WHERE g.installed=1 AND NOT EXISTS (SELECT 1 FROM main.games_categories AS gc JOIN main.categories AS c ON c.id=gc.category_id WHERE gc.game_id=g.id AND c.name='.hidden') LIMIT 4097"))
        .map_err(sql_error)?;
    let mut rows = statement.query([]).map_err(sql_error)?;
    let mut games = BTreeMap::new();
    while let Some(row) = rows.next().map_err(sql_error)? {
        if games.len() >= 4096 {
            return Err(Issue::Limit);
        }
        let name: String = row.get(0).map_err(sql_error)?;
        let config: String = row.get(1).map_err(sql_error)?;
        if config.is_empty()
            || config.len() > 200
            || config == "."
            || config == ".."
            || !config
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        {
            return Err(Issue::UnsafePath);
        }
        let slug = row
            .get::<_, String>(2)
            .ok()
            .filter(|s| !s.is_empty() && s.len() <= 200);
        let runner = has_runner.then(|| match row.get_ref(3).ok().and_then(|v| v.as_str().ok()) {
            Some("wine") => Runner::Wine,
            Some("linux") => Runner::Linux,
            _ => Runner::Other,
        });
        if games
            .insert(format!("{config}.yml"), LibraryGame { name, slug, runner })
            .is_some()
        {
            return Err(Issue::Ambiguous);
        }
    }
    Ok(games)
}
