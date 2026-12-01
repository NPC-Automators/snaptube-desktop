//! Bookmark persistence: CRUD for [`Bookmark`] rows in the `bookmarks`
//! table, keyed by URL.
//!
//! Port of the bookmark bookkeeping in the Kotlin `SnaptubeDatabase`
//! (`getBookmarks` / `upsertBookmark` / `deleteBookmark`). The Kotlin
//! table keyed rows by a synthetic id; the Rust contract keys them by
//! URL instead, which is also how the UI toggles a bookmark: a page is
//! either bookmarked under its URL or it is not. Adding an already
//! bookmarked URL updates its title and platform but keeps the original
//! `added_at`, exactly like the Kotlin upsert (which never overwrote
//! `created_at` on conflict).
//!
//! The `platform` column stores the plain serde string value of the
//! core [`Platform`] enum (`"youtube"`, `"soundcloud"`, …), matching
//! how it crosses the Tauri boundary.

use rusqlite::{params, Connection, Row};
use serde::{Deserialize, Serialize};

use snaptube_core::Platform;

use crate::error::{DbError, DbResult};

/// One saved bookmark. The URL is the identity: at most one bookmark
/// exists per URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bookmark {
    /// The bookmarked page URL (primary key).
    pub url: String,
    /// Display title captured when the bookmark was saved.
    pub title: String,
    /// Platform the URL was detected as belonging to.
    pub platform: Platform,
    /// Unix timestamp (seconds) when the bookmark was first added.
    pub added_at: i64,
}

/// All `bookmarks` columns, in table order, for explicit SELECT lists.
const COLUMNS: &str = "url, title, platform, added_at";

/// Encode a serde string enum as its bare string value (`"youtube"`).
fn enum_to_str<T: serde::Serialize>(value: &T) -> DbResult<String> {
    let json = serde_json::to_string(value).map_err(snaptube_core::CoreError::from)?;
    Ok(json.trim_matches('"').to_string())
}

/// Decode a bare string value back into a serde string enum.
fn enum_from_str<T: serde::de::DeserializeOwned>(raw: &str) -> DbResult<T> {
    let quoted = format!("\"{raw}\"");
    serde_json::from_str(&quoted)
        .map_err(snaptube_core::CoreError::from)
        .map_err(DbError::from)
}

/// Map one `bookmarks` row onto a [`Bookmark`].
fn bookmark_from_row(row: &Row<'_>) -> rusqlite::Result<DbResult<Bookmark>> {
    let platform_raw: String = row.get("platform")?;
    Ok((|| {
        Ok(Bookmark {
            url: row.get("url")?,
            title: row.get("title")?,
            platform: enum_from_str(&platform_raw)?,
            added_at: row.get("added_at")?,
        })
    })())
}

/// Flatten a row-mapping result, surfacing data errors as [`DbError`].
fn collect_bookmark(row: &Row<'_>) -> rusqlite::Result<Bookmark> {
    match bookmark_from_row(row) {
        Ok(Ok(bookmark)) => Ok(bookmark),
        Ok(Err(err)) => Err(rusqlite::Error::FromSqlConversionFailure(
            0,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                err.to_string(),
            )),
        )),
        Err(err) => Err(err),
    }
}

/// Add a bookmark, or refresh the title/platform of the existing
/// bookmark for the same URL. On conflict the original `added_at` is
/// preserved (the Kotlin upsert behaved the same way).
pub fn add_bookmark(conn: &Connection, bookmark: &Bookmark) -> DbResult<()> {
    conn.execute(
        &format!(
            "INSERT INTO bookmarks ({COLUMNS}) VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT(url) DO UPDATE SET \
             title = excluded.title, platform = excluded.platform"
        ),
        params![
            bookmark.url,
            bookmark.title,
            enum_to_str(&bookmark.platform)?,
            bookmark.added_at,
        ],
    )?;
    Ok(())
}

/// Fetch one bookmark by URL. Returns [`DbError::NotFound`] when the
/// URL is not bookmarked.
pub fn get_bookmark(conn: &Connection, url: &str) -> DbResult<Bookmark> {
    let mut stmt =
        conn.prepare(&format!("SELECT {COLUMNS} FROM bookmarks WHERE url = ?1"))?;
    let bookmark = stmt
        .query_row(params![url], collect_bookmark)
        .map_err(|err| match err {
            rusqlite::Error::QueryReturnedNoRows => {
                DbError::NotFound(url.to_string())
            }
            other => DbError::Sql(other),
        })?;
    Ok(bookmark)
}

/// List all bookmarks, most recently added first.
pub fn list_bookmarks(conn: &Connection) -> DbResult<Vec<Bookmark>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM bookmarks ORDER BY added_at DESC, url ASC"
    ))?;
    let rows = stmt.query_map([], collect_bookmark)?;
    let mut bookmarks = Vec::new();
    for row in rows {
        bookmarks.push(row?);
    }
    Ok(bookmarks)
}

/// Whether a bookmark exists for `url`.
pub fn is_bookmarked(conn: &Connection, url: &str) -> DbResult<bool> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM bookmarks WHERE url = ?1",
        params![url],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

/// Remove the bookmark for `url`. Returns [`DbError::NotFound`] when
/// the URL is not bookmarked.
pub fn remove_bookmark(conn: &Connection, url: &str) -> DbResult<()> {
    let affected = conn.execute("DELETE FROM bookmarks WHERE url = ?1", params![url])?;
    if affected == 0 {
        return Err(DbError::NotFound(url.to_string()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conn::open_in_memory;

    fn test_conn() -> Connection {
        open_in_memory().expect("open in-memory db")
    }

    fn sample_bookmark(url: &str, added_at: i64) -> Bookmark {
        Bookmark {
            url: url.to_string(),
            title: "Sample Page".to_string(),
            platform: Platform::YouTube,
            added_at,
        }
    }

    #[test]
    fn add_and_get_round_trips_all_fields() {
        let conn = test_conn();
        let bookmark = Bookmark {
            url: "https://vimeo.com/channels/staffpicks".to_string(),
            title: "Vimeo Staff Picks".to_string(),
            platform: Platform::Vimeo,
            added_at: 1_700_000_000,
        };
        add_bookmark(&conn, &bookmark).unwrap();
        let loaded = get_bookmark(&conn, &bookmark.url).unwrap();
        assert_eq!(loaded, bookmark);
    }

    #[test]
    fn get_missing_bookmark_is_not_found() {
        let conn = test_conn();
        let err = get_bookmark(&conn, "https://example.com/nope").unwrap_err();
        assert!(matches!(err, DbError::NotFound(ref url) if url == "https://example.com/nope"));
    }

    #[test]
    fn add_same_url_upserts_title_and_platform_but_keeps_added_at() {
        let conn = test_conn();
        let mut bookmark = sample_bookmark("https://soundcloud.com/charts/top", 100);
        add_bookmark(&conn, &bookmark).unwrap();

        bookmark.title = "SoundCloud Charts".to_string();
        bookmark.platform = Platform::SoundCloud;
        bookmark.added_at = 999;
        add_bookmark(&conn, &bookmark).unwrap();

        let loaded = get_bookmark(&conn, &bookmark.url).unwrap();
        assert_eq!(loaded.title, "SoundCloud Charts");
        assert_eq!(loaded.platform, Platform::SoundCloud);
        // First-add timestamp wins, like the Kotlin upsert.
        assert_eq!(loaded.added_at, 100);
        assert_eq!(list_bookmarks(&conn).unwrap().len(), 1);
    }

    #[test]
    fn list_bookmarks_newest_first() {
        let conn = test_conn();
        add_bookmark(&conn, &sample_bookmark("https://a.example/1", 10)).unwrap();
        add_bookmark(&conn, &sample_bookmark("https://b.example/2", 30)).unwrap();
        add_bookmark(&conn, &sample_bookmark("https://c.example/3", 20)).unwrap();

        let all = list_bookmarks(&conn).unwrap();
        let urls: Vec<&str> = all.iter().map(|b| b.url.as_str()).collect();
        assert_eq!(
            urls,
            vec![
                "https://b.example/2",
                "https://c.example/3",
                "https://a.example/1"
            ]
        );
    }

    #[test]
    fn list_bookmarks_empty_by_default() {
        let conn = test_conn();
        assert!(list_bookmarks(&conn).unwrap().is_empty());
    }

    #[test]
    fn is_bookmarked_tracks_add_and_remove() {
        let conn = test_conn();
        let url = "https://www.youtube.com/feed/trending";
        assert!(!is_bookmarked(&conn, url).unwrap());
        add_bookmark(&conn, &sample_bookmark(url, 1)).unwrap();
        assert!(is_bookmarked(&conn, url).unwrap());
        remove_bookmark(&conn, url).unwrap();
        assert!(!is_bookmarked(&conn, url).unwrap());
    }

    #[test]
    fn remove_bookmark_deletes_row() {
        let conn = test_conn();
        let url = "https://example.com/video";
        add_bookmark(&conn, &sample_bookmark(url, 5)).unwrap();
        remove_bookmark(&conn, url).unwrap();
        assert!(matches!(
            get_bookmark(&conn, url),
            Err(DbError::NotFound(_))
        ));
        // Removing again reports the missing bookmark.
        assert!(matches!(
            remove_bookmark(&conn, url),
            Err(DbError::NotFound(_))
        ));
    }

    #[test]
    fn bookmark_serializes_camel_case() {
        let bookmark = sample_bookmark("https://example.com/x", 42);
        let json = serde_json::to_value(&bookmark).unwrap();
        assert_eq!(json["url"], "https://example.com/x");
        assert_eq!(json["title"], "Sample Page");
        assert_eq!(json["platform"], "youtube");
        assert_eq!(json["addedAt"], 42);
    }
}
