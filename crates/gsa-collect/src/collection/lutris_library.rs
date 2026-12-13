//! Lutris library identity from a bounded, read-only in-memory SQLite copy.
//! SQLite never receives a launcher path or opens a launcher database itself.
#[cfg(feature = "lutris-sqlite")]
use super::sqlite::sql_error;
use super::{
    io::{Host, MAX_CONFIG},
    model::CollectionIssue as Issue,
    sqlite,
};
#[cfg(feature = "lutris-sqlite")]
use std::time::Duration;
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

pub fn read(host: &(impl Host + ?Sized), path: &Path) -> Result<Library, Issue> {
    let data = sqlite::read_database_bytes(host, path, MAX_DATABASE)?;
    let is_wal_header = data.bytes.get(18..20) == Some(&[2, 2]);
    let games = decode(&data.bytes)?;
    if is_wal_header && games.is_empty() {
        return Err(Issue::Ambiguous);
    }
    Ok(Library {
        games,
        sha256: data.hash,
    })
}

#[cfg(not(feature = "lutris-sqlite"))]
pub fn decode(_bytes: &[u8]) -> Result<BTreeMap<String, LibraryGame>, Issue> {
    Err(Issue::UnsupportedFormat)
}

#[cfg(feature = "lutris-sqlite")]
pub fn decode(bytes: &[u8]) -> Result<BTreeMap<String, LibraryGame>, Issue> {
    let db = sqlite::open_readonly_memory(bytes, MAX_DATABASE, Duration::from_secs(1))?;
    let schema = sqlite::validate_tables(&db, &["games", "categories", "games_categories"])?;
    let games_cols = schema.get("games").ok_or(Issue::UnsupportedFormat)?;
    let has_slug = games_cols.iter().any(|c| c == "slug");
    let has_runner = games_cols.iter().any(|c| c == "runner");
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
