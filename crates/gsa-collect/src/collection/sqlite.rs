//! Shared hardened read-only in-memory SQLite loader for launcher databases.
//! SQLite never receives a launcher path or opens a launcher database itself.
use super::{
    io::{Data, Host},
    model::CollectionIssue as Issue,
};
#[cfg(feature = "lutris-sqlite")]
use rusqlite::{Connection, MAIN_DB, config::DbConfig, limits::Limit};
use std::path::Path;
#[cfg(feature = "lutris-sqlite")]
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

pub(crate) fn wal_sidecar_active(host: &(impl Host + ?Sized), path: &Path) -> Result<bool, Issue> {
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

pub(crate) fn read_database_bytes(
    host: &(impl Host + ?Sized),
    path: &Path,
    max_bytes: u64,
) -> Result<Data, Issue> {
    if wal_sidecar_active(host, path)? {
        return Err(Issue::Ambiguous);
    }
    let mut streamed = Vec::new();
    let mut overflow = false;
    match host.stream(path, &mut |chunk| {
        if streamed.len() as u64 + chunk.len() as u64 > max_bytes {
            overflow = true;
            return Err(Issue::TooLarge);
        }
        streamed.extend_from_slice(chunk);
        Ok(())
    }) {
        Ok(meta) => {
            if wal_sidecar_active(host, path)? {
                return Err(Issue::Changed);
            }
            Ok(Data {
                bytes: streamed,
                hash: meta.hash,
            })
        }
        Err(Issue::TooLarge) if overflow => Err(Issue::TooLarge),
        // Fallback for Host mocks that only implement `read` and leave `stream` unimplemented.
        Err(Issue::UnsupportedFormat) => {
            let data = host.read(path, max_bytes)?;
            let after = host.read(path, max_bytes)?;
            if after.hash != data.hash || wal_sidecar_active(host, path)? {
                return Err(Issue::Changed);
            }
            Ok(data)
        }
        Err(issue) => Err(issue),
    }
}

#[cfg(feature = "lutris-sqlite")]
pub(crate) fn sql_error(error: rusqlite::Error) -> Issue {
    match error.sqlite_error_code() {
        Some(rusqlite::ErrorCode::OperationInterrupted | rusqlite::ErrorCode::TooBig) => {
            Issue::Limit
        }
        _ => Issue::UnsupportedFormat,
    }
}

#[cfg(feature = "lutris-sqlite")]
pub(crate) fn open_readonly_memory(
    bytes: &[u8],
    max_bytes: u64,
    timeout: Duration,
) -> Result<Connection, Issue> {
    if bytes.len() as u64 > max_bytes {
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
    let mut ticks = 0u32;
    db.progress_handler(
        256,
        Some(move || {
            ticks = ticks.saturating_add(1);
            ticks > 1000 || started.elapsed() > timeout
        }),
    )
    .map_err(sql_error)?;
    db.deserialize_read_exact(MAIN_DB, db_bytes, db_bytes.len(), true)
        .map_err(sql_error)?;
    Ok(db)
}

#[cfg(feature = "lutris-sqlite")]
pub(crate) fn validate_tables(
    db: &Connection,
    tables: &[&str],
) -> Result<BTreeMap<String, Vec<String>>, Issue> {
    let mut result = BTreeMap::new();
    for &table in tables {
        if table.is_empty()
            || !table
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(Issue::UnsupportedFormat);
        }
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
        let pragma = format!("PRAGMA main.table_xinfo('{table}')");
        let mut info = db.prepare(&pragma).map_err(sql_error)?;
        let mut columns = info.query([]).map_err(sql_error)?;
        let mut col_names = Vec::new();
        while let Some(row) = columns.next().map_err(sql_error)? {
            if row.get::<_, i64>(6).map_err(sql_error)? != 0 {
                return Err(Issue::UnsupportedFormat);
            }
            col_names.push(row.get::<_, String>(1).map_err(sql_error)?);
        }
        result.insert(table.to_owned(), col_names);
    }
    Ok(result)
}

#[cfg(all(test, feature = "lutris-sqlite"))]
mod tests {
    use super::*;

    #[test]
    fn open_readonly_memory_enforces_query_only_and_rejects_writes() {
        let mut src = Connection::open_in_memory().unwrap();
        src.execute_batch("CREATE TABLE items(id INTEGER PRIMARY KEY, name TEXT);")
            .unwrap();
        let bytes = src.serialize(MAIN_DB).unwrap().to_vec();

        let db = open_readonly_memory(&bytes, 1024 * 1024, Duration::from_secs(1)).unwrap();
        let query_only: i64 = db
            .query_row("PRAGMA query_only", [], |row| row.get(0))
            .unwrap();
        assert_eq!(query_only, 1);
        assert!(
            db.execute("INSERT INTO items(id, name) VALUES (1, 'x')", [])
                .is_err()
        );
        assert!(db.execute_batch("CREATE TABLE evil(x INT);").is_err());
    }

    #[test]
    fn read_database_bytes_uses_stream_independently_of_read_budget() {
        use crate::collection::io::ReadOnly;
        let tmp = tempfile::tempdir().unwrap();
        let dummy = tmp.path().join("big.bin");
        std::fs::write(&dummy, vec![b'a'; 2 * 1024 * 1024]).unwrap();

        let mut src = Connection::open_in_memory().unwrap();
        src.execute_batch("CREATE TABLE t(x INT);").unwrap();
        let db_bytes = src.serialize(MAIN_DB).unwrap().to_vec();
        let db_path = tmp.path().join("test.db");
        std::fs::write(&db_path, &db_bytes).unwrap();

        let host = ReadOnly::new(None);
        // Exhaust ReadOnly's 64 MiB `read()` session byte budget across 33 x 2 MiB reads.
        for _ in 0..32 {
            assert!(host.read(&dummy, 2 * 1024 * 1024).is_ok());
        }
        assert_eq!(host.read(&dummy, 2 * 1024 * 1024).err(), Some(Issue::Limit));
        // `read_database_bytes` uses `host.stream()` with its own budget, so it still succeeds!
        let loaded = read_database_bytes(&host, &db_path, 1024 * 1024).unwrap();
        assert_eq!(loaded.bytes, db_bytes);

        // And `max_bytes` overflow on stream returns `TooLarge`.
        assert_eq!(
            read_database_bytes(&host, &db_path, (db_bytes.len() - 1) as u64).err(),
            Some(Issue::TooLarge)
        );
    }
}
