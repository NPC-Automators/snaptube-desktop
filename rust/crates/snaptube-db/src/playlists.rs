//! Playlist persistence: CRUD for [`Playlist`] rows in the `playlists`
//! table plus ordered membership in `playlist_items`.
//!
//! The Kotlin app kept playlists only as yt-dlp extract results
//! (`MediaKind::Playlist` in `MediaModels.kt`); this module is the Rust
//! side's durable equivalent — user-named, ordered collections of media
//! item ids that survive restarts. Item ids are stored as plain strings
//! (the `id` of a `snaptube_core::MediaItem`), so a playlist can hold
//! items from any platform without a foreign key into another table.
//!
//! Membership order is kept in the `position` column: [`add_item`]
//! appends at the next free position, and [`list_items`] returns ids in
//! position order. Deleting a playlist removes its items too (the
//! schema also declares `ON DELETE CASCADE`, but the delete is done
//! explicitly so it holds even on a connection without foreign keys).

use rusqlite::{params, Connection, Row};
use serde::{Deserialize, Serialize};

use crate::error::{DbError, DbResult};

/// A named, ordered collection of media items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    /// Unique playlist id.
    pub id: String,
    /// User-visible playlist name.
    pub name: String,
    /// Creation time, unix seconds.
    pub created_at: i64,
}

/// All `playlists` columns, in table order, for explicit SELECT lists.
const COLUMNS: &str = "id, name, created_at";

/// Map one `playlists` row onto a [`Playlist`].
fn playlist_from_row(row: &Row<'_>) -> rusqlite::Result<Playlist> {
    Ok(Playlist {
        id: row.get("id")?,
        name: row.get("name")?,
        created_at: row.get("created_at")?,
    })
}

/// Insert a new playlist. Fails with [`DbError::Sql`] if a playlist
/// with the same id already exists; use [`update_playlist`] to rename
/// an existing one.
pub fn create_playlist(conn: &Connection, playlist: &Playlist) -> DbResult<()> {
    conn.execute(
        &format!("INSERT INTO playlists ({COLUMNS}) VALUES (?1, ?2, ?3)"),
        params![playlist.id, playlist.name, playlist.created_at],
    )?;
    Ok(())
}

/// Fetch one playlist by id. Returns [`DbError::NotFound`] when absent.
pub fn get_playlist(conn: &Connection, id: &str) -> DbResult<Playlist> {
    let mut stmt =
        conn.prepare(&format!("SELECT {COLUMNS} FROM playlists WHERE id = ?1"))?;
    let playlist = stmt
        .query_row(params![id], playlist_from_row)
        .map_err(|err| match err {
            rusqlite::Error::QueryReturnedNoRows => {
                DbError::NotFound(id.to_string())
            }
            other => DbError::Sql(other),
        })?;
    Ok(playlist)
}

/// List every playlist, oldest first (creation order), with id as a
/// stable tie-break for playlists created in the same second.
pub fn list_playlists(conn: &Connection) -> DbResult<Vec<Playlist>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM playlists ORDER BY created_at ASC, id ASC"
    ))?;
    let rows = stmt.query_map([], playlist_from_row)?;
    let mut playlists = Vec::new();
    for row in rows {
        playlists.push(row?);
    }
    Ok(playlists)
}

/// Overwrite the name and creation time of an existing playlist
/// (matched by id). Returns [`DbError::NotFound`] when no playlist has
/// that id.
pub fn update_playlist(conn: &Connection, playlist: &Playlist) -> DbResult<()> {
    let affected = conn.execute(
        "UPDATE playlists SET name = ?2, created_at = ?3 WHERE id = ?1",
        params![playlist.id, playlist.name, playlist.created_at],
    )?;
    if affected == 0 {
        return Err(DbError::NotFound(playlist.id.clone()));
    }
    Ok(())
}

/// Delete one playlist and all of its items. Returns
/// [`DbError::NotFound`] when no playlist has that id.
pub fn delete_playlist(conn: &Connection, id: &str) -> DbResult<()> {
    // Remove membership rows first so no orphans remain even when the
    // connection has foreign-key enforcement off; the schema's
    // ON DELETE CASCADE covers the enforced case as well.
    conn.execute(
        "DELETE FROM playlist_items WHERE playlist_id = ?1",
        params![id],
    )?;
    let affected = conn.execute("DELETE FROM playlists WHERE id = ?1", params![id])?;
    if affected == 0 {
        return Err(DbError::NotFound(id.to_string()));
    }
    Ok(())
}

/// Append `item_id` to the end of a playlist.
///
/// Adding an item that is already in the playlist is a no-op (its
/// original position is kept), matching the table's
/// `(playlist_id, item_id)` primary key. Returns
/// [`DbError::NotFound`] when the playlist does not exist.
pub fn add_item(conn: &Connection, playlist_id: &str, item_id: &str) -> DbResult<()> {
    // Check existence first so a missing playlist reports NotFound
    // instead of a foreign-key or orphan-row surprise.
    get_playlist(conn, playlist_id)?;
    conn.execute(
        "INSERT INTO playlist_items (playlist_id, item_id, position) \
         VALUES (?1, ?2, \
                 (SELECT COALESCE(MAX(position), -1) + 1 \
                  FROM playlist_items WHERE playlist_id = ?1)) \
         ON CONFLICT (playlist_id, item_id) DO NOTHING",
        params![playlist_id, item_id],
    )?;
    Ok(())
}

/// Remove `item_id` from a playlist. Remaining items keep their
/// relative order. Returns [`DbError::NotFound`] when the playlist
/// does not exist or the item is not in it.
pub fn remove_item(conn: &Connection, playlist_id: &str, item_id: &str) -> DbResult<()> {
    get_playlist(conn, playlist_id)?;
    let affected = conn.execute(
        "DELETE FROM playlist_items WHERE playlist_id = ?1 AND item_id = ?2",
        params![playlist_id, item_id],
    )?;
    if affected == 0 {
        return Err(DbError::NotFound(item_id.to_string()));
    }
    Ok(())
}

/// List the item ids of a playlist in playlist order (position
/// ascending). Returns [`DbError::NotFound`] when the playlist does
/// not exist, so callers can tell "no such playlist" apart from an
/// existing-but-empty one.
pub fn list_items(conn: &Connection, playlist_id: &str) -> DbResult<Vec<String>> {
    get_playlist(conn, playlist_id)?;
    let mut stmt = conn.prepare(
        "SELECT item_id FROM playlist_items WHERE playlist_id = ?1 \
         ORDER BY position ASC, item_id ASC",
    )?;
    let rows = stmt.query_map(params![playlist_id], |row| row.get::<_, String>(0))?;
    let mut items = Vec::new();
    for row in rows {
        items.push(row?);
    }
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conn::open_in_memory;

    fn test_conn() -> Connection {
        open_in_memory().expect("open in-memory db")
    }

    fn sample_playlist(id: &str) -> Playlist {
        Playlist {
            id: id.to_string(),
            name: format!("Mix {id}"),
            created_at: 1_700_000_000,
        }
    }

    #[test]
    fn create_and_get_round_trips_all_fields() {
        let conn = test_conn();
        let playlist = sample_playlist("p1");
        create_playlist(&conn, &playlist).unwrap();
        let loaded = get_playlist(&conn, "p1").unwrap();
        assert_eq!(loaded, playlist);
    }

    #[test]
    fn get_missing_playlist_is_not_found() {
        let conn = test_conn();
        let err = get_playlist(&conn, "nope").unwrap_err();
        assert!(matches!(err, DbError::NotFound(ref id) if id == "nope"));
    }

    #[test]
    fn duplicate_create_fails() {
        let conn = test_conn();
        let playlist = sample_playlist("dup");
        create_playlist(&conn, &playlist).unwrap();
        assert!(create_playlist(&conn, &playlist).is_err());
    }

    #[test]
    fn list_playlists_oldest_first() {
        let conn = test_conn();
        let mut newer = sample_playlist("newer");
        newer.created_at = 200;
        let mut older = sample_playlist("older");
        older.created_at = 100;
        // Insert newest first to prove ordering comes from the query.
        create_playlist(&conn, &newer).unwrap();
        create_playlist(&conn, &older).unwrap();

        let all = list_playlists(&conn).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].id, "older");
        assert_eq!(all[1].id, "newer");
    }

    #[test]
    fn list_playlists_empty() {
        let conn = test_conn();
        assert!(list_playlists(&conn).unwrap().is_empty());
    }

    #[test]
    fn update_playlist_renames() {
        let conn = test_conn();
        let mut playlist = sample_playlist("p-upd");
        create_playlist(&conn, &playlist).unwrap();

        playlist.name = "Renamed".to_string();
        update_playlist(&conn, &playlist).unwrap();

        let loaded = get_playlist(&conn, "p-upd").unwrap();
        assert_eq!(loaded, playlist);
        assert_eq!(loaded.name, "Renamed");
    }

    #[test]
    fn update_missing_playlist_is_not_found() {
        let conn = test_conn();
        let err = update_playlist(&conn, &sample_playlist("ghost")).unwrap_err();
        assert!(matches!(err, DbError::NotFound(_)));
    }

    #[test]
    fn delete_playlist_removes_it_and_its_items() {
        let conn = test_conn();
        create_playlist(&conn, &sample_playlist("p-del")).unwrap();
        add_item(&conn, "p-del", "item-1").unwrap();
        add_item(&conn, "p-del", "item-2").unwrap();

        delete_playlist(&conn, "p-del").unwrap();

        assert!(matches!(
            get_playlist(&conn, "p-del"),
            Err(DbError::NotFound(_))
        ));
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM playlist_items", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 0);
        assert!(matches!(
            delete_playlist(&conn, "p-del"),
            Err(DbError::NotFound(_))
        ));
    }

    #[test]
    fn add_and_list_items_preserves_insertion_order() {
        let conn = test_conn();
        create_playlist(&conn, &sample_playlist("p-items")).unwrap();
        add_item(&conn, "p-items", "charlie").unwrap();
        add_item(&conn, "p-items", "alpha").unwrap();
        add_item(&conn, "p-items", "bravo").unwrap();

        let items = list_items(&conn, "p-items").unwrap();
        assert_eq!(items, vec!["charlie", "alpha", "bravo"]);
    }

    #[test]
    fn add_item_twice_is_a_no_op() {
        let conn = test_conn();
        create_playlist(&conn, &sample_playlist("p-dupe")).unwrap();
        add_item(&conn, "p-dupe", "item-1").unwrap();
        add_item(&conn, "p-dupe", "item-2").unwrap();
        add_item(&conn, "p-dupe", "item-1").unwrap();

        let items = list_items(&conn, "p-dupe").unwrap();
        assert_eq!(items, vec!["item-1", "item-2"]);
    }

    #[test]
    fn add_item_to_missing_playlist_is_not_found() {
        let conn = test_conn();
        let err = add_item(&conn, "ghost", "item-1").unwrap_err();
        assert!(matches!(err, DbError::NotFound(ref id) if id == "ghost"));
    }

    #[test]
    fn remove_item_keeps_remaining_order() {
        let conn = test_conn();
        create_playlist(&conn, &sample_playlist("p-rm")).unwrap();
        add_item(&conn, "p-rm", "one").unwrap();
        add_item(&conn, "p-rm", "two").unwrap();
        add_item(&conn, "p-rm", "three").unwrap();

        remove_item(&conn, "p-rm", "two").unwrap();
        assert_eq!(list_items(&conn, "p-rm").unwrap(), vec!["one", "three"]);

        // Appending after a removal still lands at the end.
        add_item(&conn, "p-rm", "four").unwrap();
        assert_eq!(
            list_items(&conn, "p-rm").unwrap(),
            vec!["one", "three", "four"]
        );
    }

    #[test]
    fn remove_missing_item_is_not_found() {
        let conn = test_conn();
        create_playlist(&conn, &sample_playlist("p-rm-miss")).unwrap();
        let err = remove_item(&conn, "p-rm-miss", "nope").unwrap_err();
        assert!(matches!(err, DbError::NotFound(ref id) if id == "nope"));
        let err = remove_item(&conn, "ghost", "nope").unwrap_err();
        assert!(matches!(err, DbError::NotFound(ref id) if id == "ghost"));
    }

    #[test]
    fn list_items_distinguishes_empty_from_missing() {
        let conn = test_conn();
        create_playlist(&conn, &sample_playlist("p-empty")).unwrap();
        assert!(list_items(&conn, "p-empty").unwrap().is_empty());
        assert!(matches!(
            list_items(&conn, "ghost"),
            Err(DbError::NotFound(_))
        ));
    }

    #[test]
    fn items_are_scoped_per_playlist() {
        let conn = test_conn();
        create_playlist(&conn, &sample_playlist("pa")).unwrap();
        create_playlist(&conn, &sample_playlist("pb")).unwrap();
        add_item(&conn, "pa", "shared").unwrap();
        add_item(&conn, "pb", "shared").unwrap();
        add_item(&conn, "pb", "only-b").unwrap();

        assert_eq!(list_items(&conn, "pa").unwrap(), vec!["shared"]);
        assert_eq!(list_items(&conn, "pb").unwrap(), vec!["shared", "only-b"]);

        remove_item(&conn, "pa", "shared").unwrap();
        assert!(list_items(&conn, "pa").unwrap().is_empty());
        assert_eq!(list_items(&conn, "pb").unwrap(), vec!["shared", "only-b"]);
    }

    #[test]
    fn playlist_serializes_camel_case() {
        let playlist = sample_playlist("p-serde");
        let json = serde_json::to_string(&playlist).unwrap();
        assert!(json.contains("\"createdAt\":1700000000"), "json: {json}");
        let back: Playlist = serde_json::from_str(&json).unwrap();
        assert_eq!(back, playlist);
    }
}
