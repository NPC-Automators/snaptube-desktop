//! Library entries: media files the user has downloaded and kept.
//!
//! Ports the Play tab's library behaviour from the Kotlin app
//! (`PlayTabScreen.kt` / `PlayLibraryFilter`): entries are listed newest
//! first, can be filtered by kind (all / video / music) or favourites, and
//! searched by title or path. Playback bookkeeping (`play_count`,
//! `last_played_at`) and the favourite flag live here; the files themselves
//! are managed by the engine/app layers.

use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use snaptube_core::{MediaKind, Platform};

use crate::error::{DbError, DbResult};

/// One downloaded file tracked by the library.
///
/// Column names in the `library` table match these field names
/// (see `schema.rs`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryEntry {
    pub id: String,
    pub title: String,
    pub path: String,
    pub platform: Platform,
    pub kind: MediaKind,
    pub duration_secs: Option<f64>,
    pub filesize: Option<u64>,
    pub thumbnail: Option<String>,
    pub added_at: i64,
    pub last_played_at: Option<i64>,
    pub play_count: u32,
    pub favorite: bool,
}

const COLUMNS: &str = "id, title, path, platform, kind, duration_secs, filesize, \
                       thumbnail, added_at, last_played_at, play_count, favorite";

/// Store an enum as its serde (lowercase) name, e.g. `Platform::YouTube` ->
/// `"youtube"`, matching how the core types cross the Tauri boundary.
fn enum_to_text<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn enum_from_text<T: for<'de> Deserialize<'de>>(text: &str, what: &str) -> DbResult<T> {
    serde_json::from_value(serde_json::Value::String(text.to_owned()))
        .map_err(|e| DbError::Invalid(format!("invalid {what} '{text}': {e}")))
}

fn entry_from_row(row: &Row<'_>) -> rusqlite::Result<LibraryEntry> {
    let platform_text: String = row.get("platform")?;
    let kind_text: String = row.get("kind")?;
    let filesize: Option<i64> = row.get("filesize")?;
    let play_count: i64 = row.get("play_count")?;
    let favorite: i64 = row.get("favorite")?;
    Ok(LibraryEntry {
        id: row.get("id")?,
        title: row.get("title")?,
        path: row.get("path")?,
        platform: enum_from_text(&platform_text, "platform")
            .map_err(|e| rusqlite::Error::InvalidColumnName(e.to_string()))?,
        kind: enum_from_text(&kind_text, "kind")
            .map_err(|e| rusqlite::Error::InvalidColumnName(e.to_string()))?,
        duration_secs: row.get("duration_secs")?,
        filesize: filesize.map(|v| u64::try_from(v).unwrap_or(0)),
        thumbnail: row.get("thumbnail")?,
        added_at: row.get("added_at")?,
        last_played_at: row.get("last_played_at")?,
        play_count: u32::try_from(play_count).unwrap_or(0),
        favorite: favorite != 0,
    })
}

/// Insert an entry, or refresh the metadata of an existing one with the
/// same id. Play statistics and the favourite flag are preserved on
/// conflict (e.g. when a download completes a second time).
pub fn add_entry(conn: &Connection, entry: &LibraryEntry) -> DbResult<()> {
    conn.execute(
        "INSERT INTO library (id, title, path, platform, kind, duration_secs, filesize, \
                              thumbnail, added_at, last_played_at, play_count, favorite) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12) \
         ON CONFLICT(id) DO UPDATE SET \
            title = excluded.title, \
            path = excluded.path, \
            platform = excluded.platform, \
            kind = excluded.kind, \
            duration_secs = excluded.duration_secs, \
            filesize = excluded.filesize, \
            thumbnail = excluded.thumbnail",
        params![
            entry.id,
            entry.title,
            entry.path,
            enum_to_text(&entry.platform),
            enum_to_text(&entry.kind),
            entry.duration_secs,
            entry.filesize.map(|v| v as i64),
            entry.thumbnail,
            entry.added_at,
            entry.last_played_at,
            i64::from(entry.play_count),
            i64::from(entry.favorite),
        ],
    )?;
    Ok(())
}

/// List entries, newest first.
///
/// `filter` mirrors the Kotlin `PlayLibraryFilter` plus favourites:
/// `"all"` (default for anything unrecognised), `"video"`, `"audio"` /
/// `"music"`, `"playlist"`, `"channel"`, `"favorites"` / `"favorite"`.
/// `search` is a case-insensitive substring match on title and path;
/// an empty search matches everything.
pub fn list_entries(conn: &Connection, filter: &str, search: &str) -> DbResult<Vec<LibraryEntry>> {
    let mut sql = format!("SELECT {COLUMNS} FROM library WHERE 1 = 1");
    let mut args: Vec<rusqlite::types::Value> = Vec::new();

    match filter.trim().to_ascii_lowercase().as_str() {
        "video" => sql.push_str(" AND kind = 'video'"),
        "audio" | "music" => sql.push_str(" AND kind = 'audio'"),
        "playlist" => sql.push_str(" AND kind = 'playlist'"),
        "channel" => sql.push_str(" AND kind = 'channel'"),
        "favorites" | "favourites" | "favorite" | "favourite" => sql.push_str(" AND favorite != 0"),
        _ => {}
    }

    let term = search.trim();
    if !term.is_empty() {
        // Escape LIKE wildcards so user input is matched literally.
        let escaped = term
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        sql.push_str(" AND (title LIKE ? ESCAPE '\\' OR path LIKE ? ESCAPE '\\')");
        let pattern = format!("%{escaped}%");
        args.push(pattern.clone().into());
        args.push(pattern.into());
    }

    sql.push_str(" ORDER BY added_at DESC, title COLLATE NOCASE ASC");

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(args), entry_from_row)?;
    let mut entries = Vec::new();
    for row in rows {
        entries.push(row?);
    }
    Ok(entries)
}

/// Fetch one entry by id, or `None` when it is not in the library.
pub fn get_entry(conn: &Connection, id: &str) -> DbResult<Option<LibraryEntry>> {
    let sql = format!("SELECT {COLUMNS} FROM library WHERE id = ?1");
    let entry = conn
        .query_row(&sql, params![id], entry_from_row)
        .optional()?;
    Ok(entry)
}

/// Remove an entry by id. Returns `true` when a row was deleted.
/// (The file on disk is not touched; that is the app layer's job.)
pub fn remove_entry(conn: &Connection, id: &str) -> DbResult<bool> {
    let changed = conn.execute("DELETE FROM library WHERE id = ?1", params![id])?;
    Ok(changed > 0)
}

/// Record a play: bumps `play_count` and stamps `last_played_at` with the
/// current time. Errors with `NotFound` when the id is unknown.
pub fn mark_played(conn: &Connection, id: &str) -> DbResult<()> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let changed = conn.execute(
        "UPDATE library SET play_count = play_count + 1, last_played_at = ?2 WHERE id = ?1",
        params![id, now],
    )?;
    if changed == 0 {
        return Err(DbError::NotFound(format!("library entry {id}")));
    }
    Ok(())
}

/// Flip the favourite flag and return its new value.
/// Errors with `NotFound` when the id is unknown.
pub fn toggle_favorite(conn: &Connection, id: &str) -> DbResult<bool> {
    let changed = conn.execute(
        "UPDATE library SET favorite = CASE WHEN favorite != 0 THEN 0 ELSE 1 END WHERE id = ?1",
        params![id],
    )?;
    if changed == 0 {
        return Err(DbError::NotFound(format!("library entry {id}")));
    }
    let entry =
        get_entry(conn, id)?.ok_or_else(|| DbError::NotFound(format!("library entry {id}")))?;
    Ok(entry.favorite)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE library (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                path TEXT NOT NULL,
                platform TEXT NOT NULL,
                kind TEXT NOT NULL,
                duration_secs REAL,
                filesize INTEGER,
                thumbnail TEXT,
                added_at INTEGER NOT NULL,
                last_played_at INTEGER,
                play_count INTEGER NOT NULL DEFAULT 0,
                favorite INTEGER NOT NULL DEFAULT 0
            );",
        )
        .unwrap();
        conn
    }

    fn sample(id: &str, title: &str, kind: MediaKind, added_at: i64) -> LibraryEntry {
        LibraryEntry {
            id: id.to_string(),
            title: title.to_string(),
            path: format!("/downloads/{title}.mp4"),
            platform: Platform::YouTube,
            kind,
            duration_secs: Some(212.5),
            filesize: Some(1_048_576),
            thumbnail: Some("https://i.ytimg.com/vi/x/hq.jpg".to_string()),
            added_at,
            last_played_at: None,
            play_count: 0,
            favorite: false,
        }
    }

    #[test]
    fn add_and_get_round_trip() {
        let conn = test_conn();
        let entry = sample("a", "First Song", MediaKind::Audio, 100);
        add_entry(&conn, &entry).unwrap();
        let got = get_entry(&conn, "a").unwrap().expect("entry exists");
        assert_eq!(got, entry);
        assert!(get_entry(&conn, "missing").unwrap().is_none());
    }

    #[test]
    fn add_existing_id_refreshes_metadata_but_keeps_stats() {
        let conn = test_conn();
        let mut entry = sample("a", "Old Title", MediaKind::Video, 100);
        add_entry(&conn, &entry).unwrap();
        toggle_favorite(&conn, "a").unwrap();
        mark_played(&conn, "a").unwrap();

        entry.title = "New Title".to_string();
        entry.filesize = Some(2_048);
        add_entry(&conn, &entry).unwrap();

        let got = get_entry(&conn, "a").unwrap().unwrap();
        assert_eq!(got.title, "New Title");
        assert_eq!(got.filesize, Some(2_048));
        assert!(got.favorite);
        assert_eq!(got.play_count, 1);
        assert_eq!(got.added_at, 100);
    }

    #[test]
    fn list_is_newest_first_and_filters_by_kind() {
        let conn = test_conn();
        add_entry(&conn, &sample("v1", "Clip One", MediaKind::Video, 10)).unwrap();
        add_entry(&conn, &sample("a1", "Track One", MediaKind::Audio, 30)).unwrap();
        add_entry(&conn, &sample("v2", "Clip Two", MediaKind::Video, 20)).unwrap();

        let all = list_entries(&conn, "all", "").unwrap();
        let ids: Vec<&str> = all.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["a1", "v2", "v1"]);

        let videos = list_entries(&conn, "video", "").unwrap();
        assert_eq!(videos.len(), 2);
        assert!(videos.iter().all(|e| e.kind == MediaKind::Video));

        let music = list_entries(&conn, "music", "").unwrap();
        assert_eq!(music.len(), 1);
        assert_eq!(music[0].id, "a1");

        // Unknown filters fall back to "all", like the Kotlin default.
        assert_eq!(list_entries(&conn, "bogus", "").unwrap().len(), 3);
    }

    #[test]
    fn list_search_matches_title_and_path_case_insensitively() {
        let conn = test_conn();
        add_entry(&conn, &sample("a", "Lo-Fi Beats", MediaKind::Audio, 1)).unwrap();
        add_entry(&conn, &sample("b", "Cooking Show", MediaKind::Video, 2)).unwrap();

        let hits = list_entries(&conn, "all", "lo-fi").unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "a");

        let by_path = list_entries(&conn, "all", "COOKING SHOW.MP4").unwrap();
        assert_eq!(by_path.len(), 1);
        assert_eq!(by_path[0].id, "b");

        assert!(list_entries(&conn, "all", "no such thing")
            .unwrap()
            .is_empty());
        // LIKE wildcards in the search text are literal, not patterns.
        assert!(list_entries(&conn, "all", "%").unwrap().is_empty());
    }

    #[test]
    fn favorites_filter_and_toggle() {
        let conn = test_conn();
        add_entry(&conn, &sample("a", "One", MediaKind::Video, 1)).unwrap();
        add_entry(&conn, &sample("b", "Two", MediaKind::Video, 2)).unwrap();

        assert!(list_entries(&conn, "favorites", "").unwrap().is_empty());
        assert!(toggle_favorite(&conn, "a").unwrap());
        let favs = list_entries(&conn, "favorites", "").unwrap();
        assert_eq!(favs.len(), 1);
        assert_eq!(favs[0].id, "a");

        assert!(!toggle_favorite(&conn, "a").unwrap());
        assert!(list_entries(&conn, "favorites", "").unwrap().is_empty());
        assert!(matches!(
            toggle_favorite(&conn, "nope"),
            Err(DbError::NotFound(_))
        ));
    }

    #[test]
    fn mark_played_increments_and_stamps() {
        let conn = test_conn();
        add_entry(&conn, &sample("a", "One", MediaKind::Video, 1)).unwrap();
        mark_played(&conn, "a").unwrap();
        mark_played(&conn, "a").unwrap();
        let got = get_entry(&conn, "a").unwrap().unwrap();
        assert_eq!(got.play_count, 2);
        assert!(got.last_played_at.is_some_and(|t| t > 0));
        assert!(matches!(
            mark_played(&conn, "nope"),
            Err(DbError::NotFound(_))
        ));
    }

    #[test]
    fn remove_entry_reports_whether_a_row_was_deleted() {
        let conn = test_conn();
        add_entry(&conn, &sample("a", "One", MediaKind::Video, 1)).unwrap();
        assert!(remove_entry(&conn, "a").unwrap());
        assert!(!remove_entry(&conn, "a").unwrap());
        assert!(get_entry(&conn, "a").unwrap().is_none());
    }

    #[test]
    fn entry_serializes_camel_case_for_tauri() {
        let entry = sample("a", "One", MediaKind::Video, 42);
        let value = serde_json::to_value(&entry).unwrap();
        assert_eq!(value["durationSecs"], 212.5);
        assert_eq!(value["addedAt"], 42);
        assert_eq!(value["playCount"], 0);
        assert_eq!(value["platform"], "youtube");
        assert_eq!(value["kind"], "video");
        let back: LibraryEntry = serde_json::from_value(value).unwrap();
        assert_eq!(back, entry);
    }
}
