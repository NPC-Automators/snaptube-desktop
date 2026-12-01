//! Search history persistence.
//!
//! Port of the search-history portion of the Kotlin `SnaptubeDatabase`
//! (`addSearchHistory` / `getSearchHistory` / `clearSearchHistory`) and the
//! `DownloadManager.recordSearch` / `clearSearchHistory` wrappers around it.
//!
//! Behaviour ported faithfully:
//! - Queries are trimmed; blank queries are ignored.
//! - The `search_history` table uses `query` as its primary key, so
//!   recording a query that is already present dedupes it: the existing
//!   row's `searched_at` timestamp is refreshed instead of inserting a
//!   second row (`INSERT ... ON CONFLICT(query) DO UPDATE` in Kotlin).
//! - [`recent_searches`] returns queries most-recent first
//!   (`ORDER BY searched_at DESC`), capped at the caller's limit
//!   (the Kotlin default was 15).
//! - [`clear_history`] deletes every row.

use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection};

use crate::error::DbResult;

/// Current wall-clock time in milliseconds since the Unix epoch.
///
/// Mirrors Kotlin's `System.currentTimeMillis()`, which is what the
/// original code stored in `search_history.searched_at`.
fn now_millis() -> i64 {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    i64::try_from(millis).unwrap_or(i64::MAX)
}

/// Timestamp to store for a newly recorded search.
///
/// Normally [`now_millis`], but never less than or equal to the newest
/// timestamp already in the table. Millisecond resolution alone can give
/// two searches recorded back-to-back the same `searched_at`, which would
/// leave their relative order to chance; bumping past the current maximum
/// keeps "most-recent first" ordering deterministic and equal to the order
/// in which searches were recorded.
fn next_timestamp(conn: &Connection) -> DbResult<i64> {
    let max: Option<i64> = conn.query_row(
        "SELECT MAX(searched_at) FROM search_history",
        [],
        |row| row.get(0),
    )?;
    let now = now_millis();
    Ok(match max {
        Some(max) if now <= max => max.saturating_add(1),
        _ => now,
    })
}

/// Record a search query in the history.
///
/// The query is trimmed; if nothing remains after trimming this is a
/// no-op (matching the Kotlin early return). Recording a query that is
/// already in the history refreshes its timestamp, moving it to the front
/// of [`recent_searches`] without creating a duplicate.
pub fn record_search(conn: &Connection, query: &str) -> DbResult<()> {
    let cleaned = query.trim();
    if cleaned.is_empty() {
        return Ok(());
    }
    let searched_at = next_timestamp(conn)?;
    conn.execute(
        "INSERT INTO search_history (query, searched_at) VALUES (?1, ?2)
         ON CONFLICT(query) DO UPDATE SET searched_at = excluded.searched_at",
        params![cleaned, searched_at],
    )?;
    Ok(())
}

/// Return up to `limit` recorded search queries, most-recent first.
///
/// A `limit` of 0 returns an empty list.
pub fn recent_searches(conn: &Connection, limit: u32) -> DbResult<Vec<String>> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let mut stmt = conn.prepare(
        "SELECT query FROM search_history ORDER BY searched_at DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![i64::from(limit)], |row| row.get::<_, String>(0))?;
    let mut searches = Vec::new();
    for row in rows {
        searches.push(row?);
    }
    Ok(searches)
}

/// Delete all recorded search history.
pub fn clear_history(conn: &Connection) -> DbResult<()> {
    conn.execute("DELETE FROM search_history", [])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In-memory database with only the `search_history` table, created
    /// with the same DDL as the Kotlin schema (and `schema.rs`).
    fn test_conn() -> Connection {
        let conn = Connection::open_in_memory().expect("open in-memory db");
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS search_history (
                query TEXT PRIMARY KEY,
                searched_at INTEGER NOT NULL
            );",
        )
        .expect("create search_history table");
        conn
    }

    fn row_count(conn: &Connection) -> i64 {
        conn.query_row("SELECT COUNT(*) FROM search_history", [], |row| row.get(0))
            .expect("count rows")
    }

    #[test]
    fn record_and_recent_round_trip() {
        let conn = test_conn();
        record_search(&conn, "kotlin compose").unwrap();
        record_search(&conn, "rust tauri").unwrap();

        let recent = recent_searches(&conn, 15).unwrap();
        assert_eq!(recent, vec!["rust tauri", "kotlin compose"]);
    }

    #[test]
    fn recent_is_most_recent_first() {
        let conn = test_conn();
        record_search(&conn, "first").unwrap();
        record_search(&conn, "second").unwrap();
        record_search(&conn, "third").unwrap();

        assert_eq!(
            recent_searches(&conn, 15).unwrap(),
            vec!["third", "second", "first"]
        );
    }

    #[test]
    fn recording_existing_query_dedupes_and_moves_it_to_front() {
        let conn = test_conn();
        record_search(&conn, "alpha").unwrap();
        record_search(&conn, "beta").unwrap();
        record_search(&conn, "gamma").unwrap();
        record_search(&conn, "alpha").unwrap();

        assert_eq!(row_count(&conn), 3);
        assert_eq!(
            recent_searches(&conn, 15).unwrap(),
            vec!["alpha", "gamma", "beta"]
        );
    }

    #[test]
    fn queries_are_trimmed() {
        let conn = test_conn();
        record_search(&conn, "  lo-fi beats  ").unwrap();

        assert_eq!(recent_searches(&conn, 15).unwrap(), vec!["lo-fi beats"]);
    }

    #[test]
    fn trimmed_duplicates_dedupe() {
        let conn = test_conn();
        record_search(&conn, "music").unwrap();
        record_search(&conn, "  music ").unwrap();

        assert_eq!(row_count(&conn), 1);
        assert_eq!(recent_searches(&conn, 15).unwrap(), vec!["music"]);
    }

    #[test]
    fn blank_queries_are_ignored() {
        let conn = test_conn();
        record_search(&conn, "").unwrap();
        record_search(&conn, "   ").unwrap();
        record_search(&conn, "\t\n").unwrap();

        assert_eq!(row_count(&conn), 0);
        assert!(recent_searches(&conn, 15).unwrap().is_empty());
    }

    #[test]
    fn recent_respects_limit() {
        let conn = test_conn();
        for q in ["one", "two", "three", "four"] {
            record_search(&conn, q).unwrap();
        }

        assert_eq!(recent_searches(&conn, 2).unwrap(), vec!["four", "three"]);
        assert_eq!(recent_searches(&conn, 100).unwrap().len(), 4);
    }

    #[test]
    fn recent_with_zero_limit_is_empty() {
        let conn = test_conn();
        record_search(&conn, "something").unwrap();

        assert!(recent_searches(&conn, 0).unwrap().is_empty());
    }

    #[test]
    fn clear_history_removes_everything() {
        let conn = test_conn();
        record_search(&conn, "kotlin compose").unwrap();
        record_search(&conn, "rust tauri").unwrap();

        clear_history(&conn).unwrap();

        assert_eq!(row_count(&conn), 0);
        assert!(recent_searches(&conn, 15).unwrap().is_empty());
    }

    #[test]
    fn clear_empty_history_is_ok() {
        let conn = test_conn();
        clear_history(&conn).unwrap();
        assert!(recent_searches(&conn, 15).unwrap().is_empty());
    }

    #[test]
    fn history_can_be_recorded_again_after_clear() {
        let conn = test_conn();
        record_search(&conn, "before").unwrap();
        clear_history(&conn).unwrap();
        record_search(&conn, "after").unwrap();

        assert_eq!(recent_searches(&conn, 15).unwrap(), vec!["after"]);
    }
}
