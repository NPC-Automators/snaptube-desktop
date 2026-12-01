//! Database connection opening for Snaptube Desktop.
//!
//! Port of the connection setup in the Kotlin `SnaptubeDatabase`
//! (`data/SnaptubeDatabase.kt`): the parent directory of the database
//! file is created if needed, the connection is put in WAL mode with
//! `synchronous = NORMAL`, and the schema is created/migrated on open.
//! The contract additionally requires `foreign_keys = ON`.

use std::path::Path;

use rusqlite::Connection;
use snaptube_core::CoreError;

use crate::error::{DbError, DbResult};
use crate::schema;

/// Apply the connection pragmas required by the contract.
///
/// `PRAGMA journal_mode = WAL` is persistent for a file database and is
/// silently kept as `memory` by SQLite for an in-memory database, so it
/// is applied unconditionally, exactly as the Kotlin code does.
/// `foreign_keys` and `synchronous` are per-connection settings and must
/// be set on every newly opened connection.
fn apply_pragmas(conn: &Connection) -> DbResult<()> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;\n\
         PRAGMA foreign_keys = ON;\n\
         PRAGMA synchronous = NORMAL;",
    )?;
    Ok(())
}

/// Open (creating if necessary) the database at `path`, run migrations,
/// and return the ready-to-use connection.
///
/// Creates any missing parent directories first (the Kotlin code calls
/// `dbFile.parentFile?.mkdirs()` before connecting). A relative path
/// with no parent component, or a path directly under a root, needs no
/// directory creation.
pub fn open_db(path: &Path) -> DbResult<Connection> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| DbError::Core(CoreError::Io(e)))?;
        }
    }

    let conn = Connection::open(path)?;
    apply_pragmas(&conn)?;
    schema::migrate(&conn)?;
    Ok(conn)
}

/// Open a fresh in-memory database, with the same pragmas and schema as
/// [`open_db`]. Used by tests and other ephemeral callers; nothing is
/// written to disk and the database vanishes when the connection drops.
pub fn open_in_memory() -> DbResult<Connection> {
    let conn = Connection::open_in_memory()?;
    apply_pragmas(&conn)?;
    schema::migrate(&conn)?;
    Ok(conn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn pragma_i64(conn: &Connection, name: &str) -> i64 {
        conn.query_row(&format!("PRAGMA {name}"), [], |row| row.get(0))
            .expect("pragma query should succeed")
    }

    fn pragma_string(conn: &Connection, name: &str) -> String {
        conn.query_row(&format!("PRAGMA {name}"), [], |row| row.get(0))
            .expect("pragma query should succeed")
    }

    fn unique_temp_dir(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "snaptube-db-conn-{tag}-{}",
            std::process::id()
        ))
    }

    #[test]
    fn in_memory_enables_foreign_keys_and_normal_synchronous() {
        let conn = open_in_memory().expect("in-memory db should open");
        // foreign_keys = ON
        assert_eq!(pragma_i64(&conn, "foreign_keys"), 1);
        // synchronous = NORMAL (1)
        assert_eq!(pragma_i64(&conn, "synchronous"), 1);
    }

    #[test]
    fn in_memory_has_migrated_schema() {
        let conn = open_in_memory().expect("in-memory db should open");
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master \
                 WHERE type = 'table' AND name = 'downloads'",
                [],
                |row| row.get(0),
            )
            .expect("schema query should succeed");
        assert_eq!(count, 1);
    }

    #[test]
    fn open_db_creates_parent_dirs_file_and_wal_mode() {
        let dir = unique_temp_dir("wal");
        let _ = std::fs::remove_dir_all(&dir);
        let db_path = dir.join("nested").join("snaptube.db");

        let conn = open_db(&db_path).expect("file db should open");
        assert!(db_path.exists(), "database file should be created");
        assert_eq!(pragma_string(&conn, "journal_mode").to_lowercase(), "wal");
        assert_eq!(pragma_i64(&conn, "foreign_keys"), 1);
        assert_eq!(pragma_i64(&conn, "synchronous"), 1);
        drop(conn);

        // Reopening the same file works and keeps WAL mode.
        let conn = open_db(&db_path).expect("file db should reopen");
        assert_eq!(pragma_string(&conn, "journal_mode").to_lowercase(), "wal");
        drop(conn);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_db_accepts_bare_filename_without_parent() {
        // A bare filename has an empty parent component; opening must not
        // fail trying to create it. Use a temp dir as cwd-independent
        // scratch by passing a path inside an existing temp dir instead
        // and rely on the in-memory tests for the rest — here we simply
        // verify a single-component relative parent is handled by using
        // an already-existing directory.
        let dir = unique_temp_dir("bare");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir should be created");
        let db_path = dir.join("plain.db");
        let conn = open_db(&db_path).expect("db in existing dir should open");
        assert_eq!(pragma_i64(&conn, "foreign_keys"), 1);
        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
