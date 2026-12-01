//! Database schema definition and migration.
//!
//! Ported from the DDL in the Kotlin `SnaptubeDatabase.kt` (which created
//! `download_tasks`, `subscriptions`, `bookmarks`, `web_history`,
//! `search_history` and `app_settings` on open) and extended with the tables
//! the Rust contract requires: `downloads`, `library`, `settings`,
//! `search_history`, `subscriptions`, `vault_items`, `trash_items`,
//! `bookmarks`, `playlists` and `playlist_items`.
//!
//! Column names are the snake_case field names of the corresponding
//! `snaptube-core` / `snaptube-db` structs so every other db module can use
//! plain `SELECT *`-style row mapping. Enum values (`platform`, `kind`,
//! `status`, `preset`) are stored as their serde text representation.
//!
//! The schema version is tracked with SQLite's built-in `user_version`
//! pragma. [`migrate`] is idempotent: every statement uses
//! `IF NOT EXISTS`, so it is safe to run on every open, exactly like the
//! Kotlin initialiser did.

use rusqlite::Connection;

use crate::error::{DbError, DbResult};

/// Current schema version. Stored in `PRAGMA user_version` by [`migrate`].
pub const SCHEMA_VERSION: i32 = 1;

/// Full DDL for schema version 1. Executed as a single batch inside a
/// transaction by [`migrate`].
const SCHEMA_V1: &str = "
CREATE TABLE IF NOT EXISTS downloads (
    id          TEXT PRIMARY KEY,
    url         TEXT NOT NULL,
    title       TEXT NOT NULL DEFAULT '',
    platform    TEXT NOT NULL DEFAULT 'generic',
    format_id   TEXT,
    preset      TEXT NOT NULL DEFAULT 'best',
    output_path TEXT NOT NULL DEFAULT '',
    status      TEXT NOT NULL DEFAULT 'queued',
    progress    REAL NOT NULL DEFAULT 0.0,
    speed_bps   INTEGER,
    eta_secs    INTEGER,
    filesize    INTEGER,
    downloaded  INTEGER NOT NULL DEFAULT 0,
    error       TEXT,
    created_at  INTEGER NOT NULL DEFAULT 0,
    updated_at  INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_downloads_status ON downloads (status);
CREATE INDEX IF NOT EXISTS idx_downloads_created_at ON downloads (created_at);

CREATE TABLE IF NOT EXISTS library (
    id             TEXT PRIMARY KEY,
    title          TEXT NOT NULL DEFAULT '',
    path           TEXT NOT NULL,
    platform       TEXT NOT NULL DEFAULT 'generic',
    kind           TEXT NOT NULL DEFAULT 'unknown',
    duration_secs  REAL,
    filesize       INTEGER,
    thumbnail      TEXT,
    added_at       INTEGER NOT NULL DEFAULT 0,
    last_played_at INTEGER,
    play_count     INTEGER NOT NULL DEFAULT 0,
    favorite       INTEGER NOT NULL DEFAULT 0 CHECK (favorite IN (0, 1))
);
CREATE INDEX IF NOT EXISTS idx_library_added_at ON library (added_at);
CREATE INDEX IF NOT EXISTS idx_library_favorite ON library (favorite);

CREATE TABLE IF NOT EXISTS settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS search_history (
    query       TEXT PRIMARY KEY,
    searched_at INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_search_history_searched_at
    ON search_history (searched_at);

CREATE TABLE IF NOT EXISTS subscriptions (
    id                 TEXT PRIMARY KEY,
    channel_url        TEXT NOT NULL,
    title              TEXT NOT NULL DEFAULT '',
    platform           TEXT NOT NULL DEFAULT 'generic',
    last_checked_at    INTEGER NOT NULL DEFAULT 0,
    last_seen_video_id TEXT
);
CREATE INDEX IF NOT EXISTS idx_subscriptions_last_checked_at
    ON subscriptions (last_checked_at);

CREATE TABLE IF NOT EXISTS vault_items (
    id         TEXT PRIMARY KEY,
    title      TEXT NOT NULL DEFAULT '',
    path       TEXT NOT NULL,
    moved_from TEXT NOT NULL DEFAULT '',
    added_at   INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS trash_items (
    id            TEXT PRIMARY KEY,
    title         TEXT NOT NULL DEFAULT '',
    original_path TEXT NOT NULL DEFAULT '',
    trash_path    TEXT NOT NULL,
    filesize      INTEGER NOT NULL DEFAULT 0,
    deleted_at    INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_trash_items_deleted_at
    ON trash_items (deleted_at);

CREATE TABLE IF NOT EXISTS bookmarks (
    url      TEXT PRIMARY KEY,
    title    TEXT NOT NULL DEFAULT '',
    platform TEXT NOT NULL DEFAULT 'generic',
    added_at INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS playlists (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS playlist_items (
    playlist_id TEXT NOT NULL REFERENCES playlists (id) ON DELETE CASCADE,
    item_id     TEXT NOT NULL,
    position    INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (playlist_id, item_id)
);
CREATE INDEX IF NOT EXISTS idx_playlist_items_playlist
    ON playlist_items (playlist_id, position);
";

/// Names of every table [`migrate`] creates, in creation order.
/// Used by the schema tests to verify `migrate` created all of them.
#[cfg(test)]
const TABLES: [&str; 10] = [
    "downloads",
    "library",
    "settings",
    "search_history",
    "subscriptions",
    "vault_items",
    "trash_items",
    "bookmarks",
    "playlists",
    "playlist_items",
];

/// Create (or upgrade) the database schema on `conn`.
///
/// Reads `PRAGMA user_version`; a database newer than [`SCHEMA_VERSION`] is
/// rejected instead of being silently downgraded. Otherwise all version-1
/// tables and indexes are created if missing and `user_version` is stamped
/// to [`SCHEMA_VERSION`], all inside one transaction so a failed migration
/// leaves the database untouched.
pub fn migrate(conn: &Connection) -> DbResult<()> {
    let tx = conn.unchecked_transaction()?;

    let current: i32 = tx.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if current > SCHEMA_VERSION {
        return Err(DbError::Invalid(format!(
            "database schema version {current} is newer than supported version {SCHEMA_VERSION}"
        )));
    }

    // The DDL is idempotent, so run it unconditionally: this also repairs a
    // partially-created database instead of trusting the version stamp
    // blindly.
    tx.execute_batch(SCHEMA_V1)?;

    tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> Connection {
        Connection::open_in_memory().expect("in-memory sqlite")
    }

    fn table_names(conn: &Connection) -> Vec<String> {
        let mut stmt = conn
            .prepare(
                "SELECT name FROM sqlite_master \
                 WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
            )
            .expect("prepare");
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .expect("query");
        rows.collect::<Result<Vec<_>, _>>().expect("rows")
    }

    fn user_version(conn: &Connection) -> i32 {
        conn.query_row("PRAGMA user_version", [], |row| row.get(0))
            .expect("user_version")
    }

    #[test]
    fn migrate_creates_all_contract_tables() {
        let conn = open();
        migrate(&conn).expect("migrate");
        let names = table_names(&conn);
        for table in TABLES {
            assert!(names.contains(&table.to_string()), "missing table {table}");
        }
        assert_eq!(names.len(), TABLES.len());
    }

    #[test]
    fn migrate_stamps_schema_version() {
        let conn = open();
        assert_eq!(user_version(&conn), 0);
        migrate(&conn).expect("migrate");
        assert_eq!(user_version(&conn), SCHEMA_VERSION);
    }

    #[test]
    fn migrate_is_idempotent_and_preserves_rows() {
        let conn = open();
        migrate(&conn).expect("first migrate");
        conn.execute(
            "INSERT INTO downloads (id, url, title, platform, status, created_at, updated_at) \
             VALUES ('job1', 'https://example.com/v', 'Title', 'youtube', 'queued', 10, 10)",
            [],
        )
        .expect("insert download");
        migrate(&conn).expect("second migrate");
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM downloads", [], |row| row.get(0))
            .expect("count");
        assert_eq!(count, 1);
        assert_eq!(user_version(&conn), SCHEMA_VERSION);
    }

    #[test]
    fn downloads_defaults_match_new_job() {
        let conn = open();
        migrate(&conn).expect("migrate");
        conn.execute(
            "INSERT INTO downloads (id, url, output_path) VALUES ('j', 'https://x', '/tmp/x')",
            [],
        )
        .expect("insert minimal download");
        let (status, progress, downloaded): (String, f64, i64) = conn
            .query_row(
                "SELECT status, progress, downloaded FROM downloads WHERE id = 'j'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .expect("read defaults");
        assert_eq!(status, "queued");
        assert_eq!(progress, 0.0);
        assert_eq!(downloaded, 0);
    }

    #[test]
    fn settings_is_key_value_like_kotlin_app_settings() {
        let conn = open();
        migrate(&conn).expect("migrate");
        conn.execute(
            "INSERT INTO settings (key, value) VALUES ('theme', 'Dark') \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [],
        )
        .expect("upsert setting");
        let value: String = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'theme'",
                [],
                |row| row.get(0),
            )
            .expect("read setting");
        assert_eq!(value, "Dark");
    }

    #[test]
    fn playlist_items_cascade_with_playlist() {
        let conn = open();
        conn.execute("PRAGMA foreign_keys = ON", []).expect("fk on");
        migrate(&conn).expect("migrate");
        conn.execute(
            "INSERT INTO playlists (id, name, created_at) VALUES ('p1', 'Mix', 1)",
            [],
        )
        .expect("insert playlist");
        conn.execute(
            "INSERT INTO playlist_items (playlist_id, item_id, position) VALUES ('p1', 'm1', 0)",
            [],
        )
        .expect("insert item");
        conn.execute("DELETE FROM playlists WHERE id = 'p1'", [])
            .expect("delete playlist");
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM playlist_items", [], |row| row.get(0))
            .expect("count items");
        assert_eq!(count, 0);
    }

    #[test]
    fn migrate_rejects_newer_database() {
        let conn = open();
        conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .expect("stamp newer version");
        let err = migrate(&conn).expect_err("newer db must be rejected");
        assert!(
            matches!(err, DbError::Invalid(_)),
            "unexpected error: {err}"
        );
    }
}
