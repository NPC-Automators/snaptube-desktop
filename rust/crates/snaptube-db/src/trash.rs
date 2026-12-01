//! Trash persistence: CRUD for [`TrashItem`] rows in the `trash_items`
//! table.
//!
//! Port of the trash behaviour in the Kotlin app: `DownloadManager`
//! (`moveToTrash` / `restoreFromTrash` / `emptyTrash` in
//! `engine/DownloadManager.kt`) flagged a task `isTrashed`, the Play tab
//! hid trashed tasks, and the Settings trash screen listed them with
//! restore and "Empty Trash" actions.
//!
//! In this rewrite the trash is its own table instead of a flag on the
//! download row: when a file is deleted, the app/engine layer moves the
//! file into the trash directory and records where it came from
//! (`original_path`) and where it now lives (`trash_path`) here, so it
//! can be restored or permanently removed later. File moving itself
//! lives in the engine/app layer; this module stores records only,
//! exactly like `vault.rs`.

use rusqlite::{params, Connection, Row};
use serde::{Deserialize, Serialize};

use crate::error::{DbError, DbResult};

/// One trashed file.
///
/// Mirrors the `trash_items` table in `schema.rs`. `filesize` is the
/// size of the trashed file in bytes (used for the trash total shown in
/// Settings and for `DbStats::trash_bytes`); `deleted_at` is a Unix
/// timestamp in seconds recording when the item was moved to trash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashItem {
    pub id: String,
    pub title: String,
    pub original_path: String,
    pub trash_path: String,
    pub filesize: u64,
    pub deleted_at: i64,
}

/// All `trash_items` columns, in table order, for explicit SELECT lists.
const COLUMNS: &str = "id, title, original_path, trash_path, filesize, deleted_at";

/// Map one `trash_items` row onto a [`TrashItem`].
fn item_from_row(row: &Row<'_>) -> rusqlite::Result<TrashItem> {
    // SQLite stores integers as i64; a filesize can never be negative in
    // practice, but clamp defensively instead of wrapping on conversion.
    let filesize: i64 = row.get("filesize")?;
    Ok(TrashItem {
        id: row.get("id")?,
        title: row.get("title")?,
        original_path: row.get("original_path")?,
        trash_path: row.get("trash_path")?,
        filesize: filesize.max(0) as u64,
        deleted_at: row.get("deleted_at")?,
    })
}

/// Record a newly trashed file. Fails with [`DbError::Sql`] if an item
/// with the same id already exists.
pub fn add_trash_item(conn: &Connection, item: &TrashItem) -> DbResult<()> {
    conn.execute(
        &format!(
            "INSERT INTO trash_items ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6)"
        ),
        params![
            item.id,
            item.title,
            item.original_path,
            item.trash_path,
            item.filesize as i64,
            item.deleted_at,
        ],
    )?;
    Ok(())
}

/// Alias for [`add_trash_item`], following the `insert_*` naming used by
/// `downloads.rs`.
pub fn insert_trash_item(conn: &Connection, item: &TrashItem) -> DbResult<()> {
    add_trash_item(conn, item)
}

/// Fetch one trash item by id. Returns [`DbError::NotFound`] when absent.
pub fn get_trash_item(conn: &Connection, id: &str) -> DbResult<TrashItem> {
    let mut stmt =
        conn.prepare(&format!("SELECT {COLUMNS} FROM trash_items WHERE id = ?1"))?;
    let item = stmt
        .query_row(params![id], item_from_row)
        .map_err(|err| match err {
            rusqlite::Error::QueryReturnedNoRows => DbError::NotFound(id.to_string()),
            other => DbError::Sql(other),
        })?;
    Ok(item)
}

/// List every trash item, most recently deleted first — the order the
/// Kotlin Settings trash screen presented trashed tasks in.
pub fn list_trash_items(conn: &Connection) -> DbResult<Vec<TrashItem>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM trash_items ORDER BY deleted_at DESC, id ASC"
    ))?;
    let rows = stmt.query_map([], item_from_row)?;
    let mut items = Vec::new();
    for row in rows {
        items.push(row?);
    }
    Ok(items)
}

/// Remove one trash item's record (used when the item is restored to its
/// `original_path` or permanently deleted). The caller is responsible
/// for moving/deleting the file at `trash_path` itself. Returns
/// [`DbError::NotFound`] when no item has that id.
pub fn remove_trash_item(conn: &Connection, id: &str) -> DbResult<()> {
    let affected = conn.execute("DELETE FROM trash_items WHERE id = ?1", params![id])?;
    if affected == 0 {
        return Err(DbError::NotFound(id.to_string()));
    }
    Ok(())
}

/// Alias for [`remove_trash_item`], following the `delete_*` naming used
/// by `downloads.rs`.
pub fn delete_trash_item(conn: &Connection, id: &str) -> DbResult<()> {
    remove_trash_item(conn, id)
}

/// Remove every trash item's record and return how many were removed —
/// the database half of the Kotlin `emptyTrash()`, which permanently
/// deleted every trashed task. The caller deletes the actual files
/// (e.g. from [`list_trash_items`] read before calling this).
pub fn empty_trash(conn: &Connection) -> DbResult<usize> {
    let removed = conn.execute("DELETE FROM trash_items", [])?;
    Ok(removed)
}

/// Total size in bytes of everything currently in the trash
/// (`SUM(filesize)` over `trash_items`, `0` when the trash is empty).
pub fn trash_total_bytes(conn: &Connection) -> DbResult<u64> {
    let total: Option<i64> = conn.query_row(
        "SELECT COALESCE(SUM(filesize), 0) FROM trash_items",
        [],
        |row| row.get(0),
    )?;
    Ok(total.unwrap_or(0).max(0) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conn::open_in_memory;
    use crate::schema::migrate;

    fn test_conn() -> Connection {
        let conn = open_in_memory().expect("open in-memory db");
        migrate(&conn).expect("migrate schema");
        conn
    }

    fn sample_item(id: &str) -> TrashItem {
        TrashItem {
            id: id.to_string(),
            title: "Sample Video.mp4".to_string(),
            original_path: "/downloads/Sample Video.mp4".to_string(),
            trash_path: format!("/trash/{id}.mp4"),
            filesize: 10_485_760,
            deleted_at: 1_700_000_000,
        }
    }

    #[test]
    fn add_and_get_round_trips_all_fields() {
        let conn = test_conn();
        let item = sample_item("trash-1");
        add_trash_item(&conn, &item).unwrap();
        let loaded = get_trash_item(&conn, "trash-1").unwrap();
        assert_eq!(loaded, item);
    }

    #[test]
    fn insert_alias_round_trips() {
        let conn = test_conn();
        let item = sample_item("trash-alias");
        insert_trash_item(&conn, &item).unwrap();
        assert_eq!(get_trash_item(&conn, "trash-alias").unwrap(), item);
    }

    #[test]
    fn get_missing_item_is_not_found() {
        let conn = test_conn();
        let err = get_trash_item(&conn, "nope").unwrap_err();
        assert!(matches!(err, DbError::NotFound(ref id) if id == "nope"));
    }

    #[test]
    fn duplicate_add_fails() {
        let conn = test_conn();
        let item = sample_item("dup");
        add_trash_item(&conn, &item).unwrap();
        assert!(add_trash_item(&conn, &item).is_err());
    }

    #[test]
    fn list_is_most_recently_deleted_first() {
        let conn = test_conn();
        let mut older = sample_item("older");
        older.deleted_at = 100;
        let mut newer = sample_item("newer");
        newer.deleted_at = 200;
        add_trash_item(&conn, &older).unwrap();
        add_trash_item(&conn, &newer).unwrap();

        let items = list_trash_items(&conn).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, "newer");
        assert_eq!(items[1].id, "older");
    }

    #[test]
    fn list_empty_trash_is_empty() {
        let conn = test_conn();
        assert!(list_trash_items(&conn).unwrap().is_empty());
    }

    #[test]
    fn remove_item_deletes_record() {
        let conn = test_conn();
        add_trash_item(&conn, &sample_item("trash-del")).unwrap();
        remove_trash_item(&conn, "trash-del").unwrap();
        assert!(matches!(
            get_trash_item(&conn, "trash-del"),
            Err(DbError::NotFound(_))
        ));
        // Removing again reports the missing id, and the delete alias
        // behaves the same way.
        assert!(matches!(
            remove_trash_item(&conn, "trash-del"),
            Err(DbError::NotFound(_))
        ));
        assert!(matches!(
            delete_trash_item(&conn, "trash-del"),
            Err(DbError::NotFound(_))
        ));
    }

    #[test]
    fn empty_trash_removes_all_and_reports_count() {
        let conn = test_conn();
        add_trash_item(&conn, &sample_item("a")).unwrap();
        add_trash_item(&conn, &sample_item("b")).unwrap();

        assert_eq!(empty_trash(&conn).unwrap(), 2);
        assert!(list_trash_items(&conn).unwrap().is_empty());
        // Emptying an already-empty trash is a no-op.
        assert_eq!(empty_trash(&conn).unwrap(), 0);
    }

    #[test]
    fn trash_total_bytes_sums_filesizes() {
        let conn = test_conn();
        assert_eq!(trash_total_bytes(&conn).unwrap(), 0);

        let mut a = sample_item("a");
        a.filesize = 1_000;
        let mut b = sample_item("b");
        b.filesize = 2_500;
        add_trash_item(&conn, &a).unwrap();
        add_trash_item(&conn, &b).unwrap();
        assert_eq!(trash_total_bytes(&conn).unwrap(), 3_500);

        remove_trash_item(&conn, "a").unwrap();
        assert_eq!(trash_total_bytes(&conn).unwrap(), 2_500);
    }

    #[test]
    fn trash_item_serializes_camel_case() {
        let item = sample_item("json");
        let json = serde_json::to_value(&item).unwrap();
        assert_eq!(json["originalPath"], "/downloads/Sample Video.mp4");
        assert_eq!(json["trashPath"], "/trash/json.mp4");
        assert_eq!(json["deletedAt"], 1_700_000_000_i64);
        let back: TrashItem = serde_json::from_value(json).unwrap();
        assert_eq!(back, item);
    }
}
