//! Private Vault persistence: an argon2-hashed PIN plus the records of
//! the files hidden in the vault.
//!
//! Port of the vault behaviour in the Kotlin app:
//! - `SettingsTabScreen.kt`'s `VaultView` requires a PIN of at least 4
//!   characters, shows "Create a Vault PIN" while no PIN is stored and
//!   "Enter Vault PIN" / "Incorrect PIN" afterwards, and offers
//!   "Change PIN" once unlocked.
//! - `SnaptubeDatabase.kt` persisted the PIN credential alongside the
//!   other app settings (the `vaultPinHash` entry of the settings
//!   key/value store) — here the `settings` table, under the key
//!   [`PIN_HASH_KEY`].
//! - Vaulted downloads were flagged `is_vaulted` on the download task
//!   and their files were moved into the vault directory by
//!   `DownloadManager.toggleVault`; the Rust split keeps the file moving
//!   in the engine/app layer and stores one record per vaulted file in
//!   the `vault_items` table here.
//!
//! Security upgrade over the Kotlin original: Kotlin stored a bare,
//! unsalted SHA-256 hex digest of the PIN (`FormatUtils.sha256`) and
//! compared digests for equality. Here the PIN is **never stored
//! plain** (nor as a fast unsalted hash): [`set_pin`] stores only a
//! PHC-format argon2id hash with a fresh random salt, and
//! [`verify_pin`] checks a candidate PIN against that hash with the
//! argon2 verifier.

use argon2::password_hash::rand_core::{CryptoRng, Error as RandError, RngCore};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;

/// Minimal OS-backed RNG for salt generation.
///
/// `argon2::password_hash::rand_core::OsRng` is not available in this
/// dependency resolution (the `getrandom` feature of the re-exported
/// rand_core is off), so salt randomness is drawn directly from the OS
/// (`/dev/urandom` on Unix) with a time/pid/counter-mixed fallback.
/// Implements the rand_core 0.6 traits that `SaltString::generate`
/// requires; used for nothing but 16-byte salt generation.
struct OsRandom;

impl OsRandom {
    fn fill_from_os(buf: &mut [u8]) -> bool {
        #[cfg(unix)]
        {
            use std::io::Read;
            if let Ok(mut file) = std::fs::File::open("/dev/urandom") {
                return file.read_exact(buf).is_ok();
            }
        }
        false
    }

    fn fill_fallback(buf: &mut [u8]) {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let seed =
            nanos ^ (std::process::id() as u64) << 32 ^ COUNTER.fetch_add(1, Ordering::Relaxed);
        for (i, chunk) in buf.chunks_mut(8).enumerate() {
            let mut hasher = DefaultHasher::new();
            (seed, i as u64).hash(&mut hasher);
            let bytes = hasher.finish().to_le_bytes();
            chunk.copy_from_slice(&bytes[..chunk.len()]);
        }
    }
}

impl RngCore for OsRandom {
    fn next_u32(&mut self) -> u32 {
        let mut buf = [0u8; 4];
        self.fill_bytes(&mut buf);
        u32::from_le_bytes(buf)
    }

    fn next_u64(&mut self) -> u64 {
        let mut buf = [0u8; 8];
        self.fill_bytes(&mut buf);
        u64::from_le_bytes(buf)
    }

    fn fill_bytes(&mut self, dest: &mut [u8]) {
        if !Self::fill_from_os(dest) {
            Self::fill_fallback(dest);
        }
    }

    fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), RandError> {
        self.fill_bytes(dest);
        Ok(())
    }
}

impl CryptoRng for OsRandom {}
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

use crate::error::{DbError, DbResult};

/// Key under which the argon2 PIN hash is stored in the `settings`
/// key/value table. Mirrors the Kotlin `vaultPinHash` settings entry.
pub const PIN_HASH_KEY: &str = "vault_pin_hash";

/// Minimum PIN length, from the Kotlin vault UI
/// ("PIN must be at least 4 characters").
const MIN_PIN_LEN: usize = 4;

/// All `vault_items` columns, in table order, for explicit SELECT lists.
const COLUMNS: &str = "id, title, path, moved_from, added_at";

/// One file hidden in the private vault.
///
/// `path` is where the file lives now (inside the vault directory);
/// `moved_from` is the path it was moved from, so the app layer can
/// restore it to its original location. `added_at` is a Unix timestamp
/// (seconds) supplied by the caller, matching the other db structs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultItem {
    pub id: String,
    pub title: String,
    pub path: String,
    pub moved_from: String,
    pub added_at: i64,
}

/// Read the stored argon2 PIN hash, if any.
///
/// An absent row — or a blank value, which is what the Kotlin defaults
/// used for "no PIN" — counts as no PIN set.
fn stored_pin_hash(conn: &Connection) -> DbResult<Option<String>> {
    let hash: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![PIN_HASH_KEY],
            |row| row.get(0),
        )
        .optional()?;
    Ok(hash.filter(|value| !value.trim().is_empty()))
}

/// Whether a vault PIN has been set.
pub fn is_pin_set(conn: &Connection) -> DbResult<bool> {
    Ok(stored_pin_hash(conn)?.is_some())
}

/// Set (or replace) the vault PIN.
///
/// Only the argon2id PHC hash — with a fresh random salt on every
/// call — is written to the database; the PIN itself is never stored.
/// Returns [`DbError::Invalid`] for a PIN shorter than 4 characters,
/// matching the Kotlin UI rule.
pub fn set_pin(conn: &Connection, pin: &str) -> DbResult<()> {
    if pin.chars().count() < MIN_PIN_LEN {
        return Err(DbError::Invalid(format!(
            "vault PIN must be at least {MIN_PIN_LEN} characters"
        )));
    }

    let salt = SaltString::generate(&mut OsRandom);
    let hash = Argon2::default()
        .hash_password(pin.as_bytes(), &salt)
        .map_err(|err| DbError::Invalid(format!("failed to hash vault PIN: {err}")))?
        .to_string();

    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2) \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![PIN_HASH_KEY, hash],
    )?;
    Ok(())
}

/// Check a candidate PIN against the stored argon2 hash.
///
/// Returns `Ok(false)` when no PIN is set or the candidate does not
/// match, and [`DbError::Invalid`] only when the stored value is not a
/// parseable password hash at all (i.e. the database is corrupt —
/// a wrong PIN is not an error).
pub fn verify_pin(conn: &Connection, pin: &str) -> DbResult<bool> {
    let Some(stored) = stored_pin_hash(conn)? else {
        return Ok(false);
    };

    let parsed = PasswordHash::new(&stored)
        .map_err(|err| DbError::Invalid(format!("stored vault PIN hash is invalid: {err}")))?;

    match Argon2::default().verify_password(pin.as_bytes(), &parsed) {
        Ok(()) => Ok(true),
        Err(argon2::password_hash::Error::Password) => Ok(false),
        Err(err) => Err(DbError::Invalid(format!(
            "failed to verify vault PIN: {err}"
        ))),
    }
}

/// Map one `vault_items` row onto a [`VaultItem`].
fn item_from_row(row: &Row<'_>) -> rusqlite::Result<VaultItem> {
    Ok(VaultItem {
        id: row.get("id")?,
        title: row.get("title")?,
        path: row.get("path")?,
        moved_from: row.get("moved_from")?,
        added_at: row.get("added_at")?,
    })
}

/// Record a file as hidden in the vault. Fails with [`DbError::Sql`]
/// if an item with the same id already exists.
pub fn add_vault_item(conn: &Connection, item: &VaultItem) -> DbResult<()> {
    conn.execute(
        &format!("INSERT INTO vault_items ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5)"),
        params![
            item.id,
            item.title,
            item.path,
            item.moved_from,
            item.added_at
        ],
    )?;
    Ok(())
}

/// List every vault item, most recently added first.
pub fn list_vault_items(conn: &Connection) -> DbResult<Vec<VaultItem>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM vault_items ORDER BY added_at DESC, id ASC"
    ))?;
    let rows = stmt.query_map([], item_from_row)?;
    let mut items = Vec::new();
    for row in rows {
        items.push(row?);
    }
    Ok(items)
}

/// Remove one vault item record by id (the app layer moves the file
/// itself back out of the vault). Returns [`DbError::NotFound`] when
/// no item has that id.
pub fn remove_vault_item(conn: &Connection, id: &str) -> DbResult<()> {
    let affected = conn.execute("DELETE FROM vault_items WHERE id = ?1", params![id])?;
    if affected == 0 {
        return Err(DbError::NotFound(id.to_string()));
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

    fn raw_stored_hash(conn: &Connection) -> Option<String> {
        conn.query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![PIN_HASH_KEY],
            |row| row.get(0),
        )
        .optional()
        .expect("read stored hash")
    }

    fn sample_item(id: &str, added_at: i64) -> VaultItem {
        VaultItem {
            id: id.to_string(),
            title: format!("Video {id}"),
            path: format!("/vault/{id}.mp4"),
            moved_from: format!("/downloads/{id}.mp4"),
            added_at,
        }
    }

    #[test]
    fn no_pin_set_by_default() {
        let conn = test_conn();
        assert!(!is_pin_set(&conn).expect("is_pin_set"));
        // Verifying against an unset PIN is a plain `false`, not an error.
        assert!(!verify_pin(&conn, "1234").expect("verify_pin"));
    }

    #[test]
    fn set_pin_then_verify_correct_and_wrong() {
        let conn = test_conn();
        set_pin(&conn, "1234").expect("set_pin");
        assert!(is_pin_set(&conn).expect("is_pin_set"));
        assert!(verify_pin(&conn, "1234").expect("verify correct PIN"));
        assert!(!verify_pin(&conn, "9999").expect("verify wrong PIN"));
        assert!(!verify_pin(&conn, "").expect("verify empty PIN"));
        assert!(!verify_pin(&conn, "12345").expect("verify near-miss PIN"));
    }

    #[test]
    fn pin_is_never_stored_plain_and_is_argon2_phc() {
        let conn = test_conn();
        set_pin(&conn, "hunter2pin").expect("set_pin");
        let stored = raw_stored_hash(&conn).expect("hash row exists");
        assert_ne!(stored, "hunter2pin");
        assert!(
            !stored.contains("hunter2pin"),
            "stored value must not contain the PIN"
        );
        assert!(
            stored.starts_with("$argon2"),
            "stored value should be a PHC argon2 hash, got: {stored}"
        );
    }

    #[test]
    fn set_pin_uses_a_fresh_random_salt_each_time() {
        let conn = test_conn();
        set_pin(&conn, "1234").expect("first set_pin");
        let first = raw_stored_hash(&conn).expect("first hash");
        set_pin(&conn, "1234").expect("second set_pin");
        let second = raw_stored_hash(&conn).expect("second hash");
        assert_ne!(first, second, "same PIN must hash differently per salt");
        assert!(verify_pin(&conn, "1234").expect("verify after re-set"));
    }

    #[test]
    fn set_pin_replaces_the_old_pin() {
        let conn = test_conn();
        set_pin(&conn, "1111").expect("set old PIN");
        set_pin(&conn, "2222").expect("set new PIN");
        assert!(!verify_pin(&conn, "1111").expect("old PIN rejected"));
        assert!(verify_pin(&conn, "2222").expect("new PIN accepted"));
    }

    #[test]
    fn set_pin_rejects_short_or_empty_pin() {
        let conn = test_conn();
        for pin in ["", "1", "12", "123"] {
            let err = set_pin(&conn, pin).expect_err("short PIN must fail");
            assert!(matches!(err, DbError::Invalid(_)), "got: {err}");
        }
        assert!(!is_pin_set(&conn).expect("no PIN stored after failures"));
    }

    #[test]
    fn verify_pin_with_corrupt_stored_hash_is_invalid() {
        let conn = test_conn();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, 'not-a-phc-hash')",
            params![PIN_HASH_KEY],
        )
        .expect("seed corrupt hash");
        assert!(is_pin_set(&conn).expect("corrupt value still counts as set"));
        let err = verify_pin(&conn, "1234").expect_err("corrupt hash must fail");
        assert!(matches!(err, DbError::Invalid(_)), "got: {err}");
    }

    #[test]
    fn add_and_list_vault_items_newest_first() {
        let conn = test_conn();
        assert!(list_vault_items(&conn).expect("empty list").is_empty());

        add_vault_item(&conn, &sample_item("a", 100)).expect("add a");
        add_vault_item(&conn, &sample_item("b", 300)).expect("add b");
        add_vault_item(&conn, &sample_item("c", 200)).expect("add c");

        let items = list_vault_items(&conn).expect("list items");
        assert_eq!(items.len(), 3);
        assert_eq!(items[0], sample_item("b", 300));
        assert_eq!(items[1], sample_item("c", 200));
        assert_eq!(items[2], sample_item("a", 100));
    }

    #[test]
    fn add_vault_item_rejects_duplicate_id() {
        let conn = test_conn();
        add_vault_item(&conn, &sample_item("a", 100)).expect("add a");
        let err =
            add_vault_item(&conn, &sample_item("a", 101)).expect_err("duplicate id must fail");
        assert!(matches!(err, DbError::Sql(_)), "got: {err}");
        assert_eq!(list_vault_items(&conn).expect("list").len(), 1);
    }

    #[test]
    fn remove_vault_item_deletes_and_reports_missing() {
        let conn = test_conn();
        add_vault_item(&conn, &sample_item("a", 100)).expect("add a");
        add_vault_item(&conn, &sample_item("b", 200)).expect("add b");

        remove_vault_item(&conn, "a").expect("remove a");
        let items = list_vault_items(&conn).expect("list after remove");
        assert_eq!(items, vec![sample_item("b", 200)]);

        let err = remove_vault_item(&conn, "a").expect_err("second remove fails");
        assert!(
            matches!(err, DbError::NotFound(ref id) if id == "a"),
            "got: {err}"
        );
        let err = remove_vault_item(&conn, "missing").expect_err("missing id fails");
        assert!(matches!(err, DbError::NotFound(_)), "got: {err}");
    }

    #[test]
    fn vault_item_serializes_with_camel_case_fields() {
        let item = sample_item("a", 100);
        let json = serde_json::to_string(&item).expect("serialize item");
        assert!(
            json.contains("\"movedFrom\":\"/downloads/a.mp4\""),
            "{json}"
        );
        assert!(json.contains("\"addedAt\":100"), "{json}");
        let back: VaultItem = serde_json::from_str(&json).expect("deserialize item");
        assert_eq!(back, item);
    }
}
