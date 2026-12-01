//! Aggregate database statistics: [`DbStats`] + [`compute_stats`].
//!
//! There is no dedicated stats table or stats screen in the Kotlin app:
//! the numbers summarised here are the ones the Kotlin UI derives ad hoc
//! from the same underlying data — the download queue / history counts
//! (`DownloadManager` tasks), the Play tab's library size, the vault
//! item count (`VaultManager`) and the trash footprint shown by the
//! Settings cleaner/trash sections. The Rust port computes them in one
//! place, with one SQL statement, so the Tauri app can surface them as a
//! single `DbStats` snapshot.
//!
//! All counts and byte totals are `u64`: SQLite `COUNT(*)` / `SUM(...)`
//! come back as signed `i64`, so negative values (only possible with
//! corrupt hand-edited data — `library.filesize` is nullable and
//! `trash_items.filesize` defaults to 0) are clamped to 0 instead of
//! wrapping.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::error::DbResult;

/// Snapshot of aggregate counts and byte totals across the database.
///
/// Field set and names are fixed by `rust/CONTRACT.md`. Serialized with
/// camelCase keys (`downloadsTotal`, `downloadsCompleted`,
/// `libraryCount`, `totalLibraryBytes`, `vaultCount`, `trashBytes`)
/// for the Tauri/JS boundary.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DbStats {
    /// Total number of rows in `downloads`, in every status.
    pub downloads_total: u64,
    /// Number of `downloads` rows whose status is `'completed'`
    /// (the serde text of `DownloadStatus::Completed`).
    pub downloads_completed: u64,
    /// Number of rows in `library`.
    pub library_count: u64,
    /// Sum of `library.filesize` over all entries; entries with a
    /// `NULL` (unknown) filesize contribute 0.
    pub total_library_bytes: u64,
    /// Number of rows in `vault_items`.
    pub vault_count: u64,
    /// Sum of `trash_items.filesize` over all trashed items.
    pub trash_bytes: u64,
}

/// Convert a SQLite signed aggregate (`COUNT(*)` / `SUM(...)`) to `u64`,
/// clamping negative values to 0.
fn to_u64(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

/// Compute the current [`DbStats`] snapshot for `conn`.
///
/// Runs a single statement made of scalar subqueries, so all six
/// numbers come from one consistent read of the database and no
/// per-table round trips are needed. `COALESCE` keeps the byte sums at
/// 0 (rather than `NULL`) when the corresponding table is empty.
pub fn compute_stats(conn: &Connection) -> DbResult<DbStats> {
    let stats = conn.query_row(
        "SELECT \
            (SELECT COUNT(*) FROM downloads), \
            (SELECT COUNT(*) FROM downloads WHERE status = 'completed'), \
            (SELECT COUNT(*) FROM library), \
            (SELECT COALESCE(SUM(filesize), 0) FROM library), \
            (SELECT COUNT(*) FROM vault_items), \
            (SELECT COALESCE(SUM(filesize), 0) FROM trash_items)",
        [],
        |row| {
            Ok(DbStats {
                downloads_total: to_u64(row.get(0)?),
                downloads_completed: to_u64(row.get(1)?),
                library_count: to_u64(row.get(2)?),
                total_library_bytes: to_u64(row.get(3)?),
                vault_count: to_u64(row.get(4)?),
                trash_bytes: to_u64(row.get(5)?),
            })
        },
    )?;
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::conn::open_in_memory;

    fn test_conn() -> Connection {
        open_in_memory().expect("open in-memory db")
    }

    fn insert_download(conn: &Connection, id: &str, status: &str) {
        conn.execute(
            "INSERT INTO downloads (id, url, status) VALUES (?1, ?2, ?3)",
            rusqlite::params![id, "https://example.com/v", status],
        )
        .expect("insert download");
    }

    fn insert_library(conn: &Connection, id: &str, filesize: Option<i64>) {
        conn.execute(
            "INSERT INTO library (id, title, path, filesize) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![id, id, format!("/downloads/{id}"), filesize],
        )
        .expect("insert library entry");
    }

    fn insert_vault_item(conn: &Connection, id: &str) {
        conn.execute(
            "INSERT INTO vault_items (id, title, path) VALUES (?1, ?2, ?3)",
            rusqlite::params![id, id, format!("/vault/{id}")],
        )
        .expect("insert vault item");
    }

    fn insert_trash_item(conn: &Connection, id: &str, filesize: i64) {
        conn.execute(
            "INSERT INTO trash_items (id, title, trash_path, filesize) \
             VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![id, id, format!("/trash/{id}"), filesize],
        )
        .expect("insert trash item");
    }

    #[test]
    fn empty_database_is_all_zeroes() {
        let conn = test_conn();
        let stats = compute_stats(&conn).unwrap();
        assert_eq!(stats, DbStats::default());
        assert_eq!(stats.downloads_total, 0);
        assert_eq!(stats.downloads_completed, 0);
        assert_eq!(stats.library_count, 0);
        assert_eq!(stats.total_library_bytes, 0);
        assert_eq!(stats.vault_count, 0);
        assert_eq!(stats.trash_bytes, 0);
    }

    #[test]
    fn downloads_total_counts_every_status_completed_only_completed() {
        let conn = test_conn();
        insert_download(&conn, "d1", "completed");
        insert_download(&conn, "d2", "completed");
        insert_download(&conn, "d3", "queued");
        insert_download(&conn, "d4", "running");
        insert_download(&conn, "d5", "failed");
        insert_download(&conn, "d6", "cancelled");

        let stats = compute_stats(&conn).unwrap();
        assert_eq!(stats.downloads_total, 6);
        assert_eq!(stats.downloads_completed, 2);
    }

    #[test]
    fn library_count_and_bytes_sum_known_filesizes() {
        let conn = test_conn();
        insert_library(&conn, "l1", Some(1_000));
        insert_library(&conn, "l2", Some(2_500));
        // Unknown size: counts as an entry but contributes no bytes.
        insert_library(&conn, "l3", None);

        let stats = compute_stats(&conn).unwrap();
        assert_eq!(stats.library_count, 3);
        assert_eq!(stats.total_library_bytes, 3_500);
    }

    #[test]
    fn vault_count_counts_vault_items() {
        let conn = test_conn();
        insert_vault_item(&conn, "v1");
        insert_vault_item(&conn, "v2");
        insert_vault_item(&conn, "v3");

        let stats = compute_stats(&conn).unwrap();
        assert_eq!(stats.vault_count, 3);
    }

    #[test]
    fn trash_bytes_sum_trash_filesizes() {
        let conn = test_conn();
        insert_trash_item(&conn, "t1", 4096);
        insert_trash_item(&conn, "t2", 0);
        insert_trash_item(&conn, "t3", 1_048_576);

        let stats = compute_stats(&conn).unwrap();
        assert_eq!(stats.trash_bytes, 4096 + 1_048_576);
    }

    #[test]
    fn full_snapshot_combines_all_tables() {
        let conn = test_conn();
        insert_download(&conn, "d1", "completed");
        insert_download(&conn, "d2", "paused");
        insert_library(&conn, "l1", Some(10_000));
        insert_library(&conn, "l2", Some(20_000));
        insert_vault_item(&conn, "v1");
        insert_trash_item(&conn, "t1", 777);

        let stats = compute_stats(&conn).unwrap();
        assert_eq!(
            stats,
            DbStats {
                downloads_total: 2,
                downloads_completed: 1,
                library_count: 2,
                total_library_bytes: 30_000,
                vault_count: 1,
                trash_bytes: 777,
            }
        );
    }

    #[test]
    fn stats_reflect_deletes() {
        let conn = test_conn();
        insert_download(&conn, "d1", "completed");
        insert_library(&conn, "l1", Some(500));
        insert_trash_item(&conn, "t1", 500);

        conn.execute("DELETE FROM downloads WHERE id = 'd1'", [])
            .expect("delete download");
        conn.execute("DELETE FROM library WHERE id = 'l1'", [])
            .expect("delete library entry");
        conn.execute("DELETE FROM trash_items WHERE id = 't1'", [])
            .expect("delete trash item");

        assert_eq!(compute_stats(&conn).unwrap(), DbStats::default());
    }

    #[test]
    fn negative_aggregates_are_clamped_to_zero() {
        let conn = test_conn();
        // Only reachable with corrupt data, but must not wrap to a huge u64.
        insert_library(&conn, "l1", Some(-5));
        insert_trash_item(&conn, "t1", -5);

        let stats = compute_stats(&conn).unwrap();
        assert_eq!(stats.total_library_bytes, 0);
        assert_eq!(stats.trash_bytes, 0);
    }

    #[test]
    fn stats_serialize_camel_case_for_tauri() {
        let stats = DbStats {
            downloads_total: 6,
            downloads_completed: 2,
            library_count: 3,
            total_library_bytes: 3_500,
            vault_count: 1,
            trash_bytes: 777,
        };
        let value = serde_json::to_value(stats).unwrap();
        assert_eq!(value["downloadsTotal"], 6);
        assert_eq!(value["downloadsCompleted"], 2);
        assert_eq!(value["libraryCount"], 3);
        assert_eq!(value["totalLibraryBytes"], 3_500);
        assert_eq!(value["vaultCount"], 1);
        assert_eq!(value["trashBytes"], 777);
        assert!(value.get("downloads_total").is_none());

        let back: DbStats = serde_json::from_value(value).unwrap();
        assert_eq!(back, stats);
    }
}
