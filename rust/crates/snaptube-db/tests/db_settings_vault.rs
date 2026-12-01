//! Integration tests for the settings store and the private vault.
//!
//! Exercises the public `snaptube_db` API end to end against real
//! (in-memory and on-disk) databases opened through
//! [`snaptube_db::conn`], covering:
//!
//! - settings defaults on a fresh database (Kotlin defaults: Dark
//!   theme, 3 concurrent downloads, 192 kbps MP3),
//! - a full settings save/load roundtrip, including overwriting and
//!   persistence across closing and reopening the database file,
//! - vault PIN lifecycle: unset by default, set/verify, wrong-PIN
//!   rejection, short-PIN rejection, PIN replacement, and the stored
//!   credential never being the plain PIN (argon2 PHC hash only),
//! - vault item records roundtripping alongside the PIN.

use std::path::PathBuf;

use rusqlite::Connection;
use snaptube_db::conn::{open_db, open_in_memory};
use snaptube_db::settings::{load_settings, save_settings, AppSettings};
use snaptube_db::vault::{
    add_vault_item, is_pin_set, list_vault_items, remove_vault_item, set_pin, verify_pin,
    VaultItem, PIN_HASH_KEY,
};
use snaptube_db::DbError;

/// A unique scratch directory under the system temp dir for on-disk
/// database tests (parallel test runs must not share a file).
fn unique_temp_dir(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "snaptube-db-settings-vault-{tag}-{}",
        std::process::id()
    ))
}

/// Read the raw stored value of the vault PIN row, bypassing the
/// public API, so tests can assert what is actually persisted.
fn raw_pin_value(conn: &Connection) -> Option<String> {
    conn.query_row(
        "SELECT value FROM settings WHERE key = ?1",
        rusqlite::params![PIN_HASH_KEY],
        |row| row.get(0),
    )
    .ok()
}

// ---------------------------------------------------------------------------
// Settings: defaults
// ---------------------------------------------------------------------------

#[test]
fn fresh_database_loads_kotlin_defaults() {
    let conn = open_in_memory().expect("open in-memory db");
    let loaded = load_settings(&conn).expect("load settings from fresh db");

    assert_eq!(loaded, AppSettings::default());
    assert_eq!(loaded.theme, "Dark");
    assert_eq!(loaded.concurrent_limit, 3);
    assert_eq!(loaded.mp3_bitrate, 192);
    assert!(loaded.clipboard_monitor);
    assert_eq!(loaded.cookies_path, None);
    assert_eq!(loaded.language, "English (US)");
    assert!(
        loaded.download_dir.ends_with("Downloads/Snaptube"),
        "unexpected default download dir: {}",
        loaded.download_dir
    );
}

// ---------------------------------------------------------------------------
// Settings: roundtrip
// ---------------------------------------------------------------------------

#[test]
fn settings_roundtrip_preserves_every_field() {
    let conn = open_in_memory().expect("open in-memory db");
    let settings = AppSettings {
        theme: "Light".to_string(),
        download_dir: "/data/snaptube-downloads".to_string(),
        concurrent_limit: 5,
        mp3_bitrate: 320,
        clipboard_monitor: false,
        cookies_path: Some("/home/user/cookies.txt".to_string()),
        language: "Bangla".to_string(),
    };

    save_settings(&conn, &settings).expect("save settings");
    let loaded = load_settings(&conn).expect("load settings");
    assert_eq!(loaded, settings);
}

#[test]
fn saving_again_overwrites_the_previous_settings() {
    let conn = open_in_memory().expect("open in-memory db");

    save_settings(&conn, &AppSettings::default()).expect("save defaults");
    let updated = AppSettings {
        theme: "System".to_string(),
        download_dir: "/mnt/media".to_string(),
        concurrent_limit: 1,
        mp3_bitrate: 128,
        clipboard_monitor: false,
        cookies_path: None,
        language: "English (US)".to_string(),
    };
    save_settings(&conn, &updated).expect("save updated settings");

    assert_eq!(load_settings(&conn).expect("load settings"), updated);
}

#[test]
fn clearing_cookies_path_roundtrips_back_to_none() {
    let conn = open_in_memory().expect("open in-memory db");

    let with_cookies = AppSettings {
        cookies_path: Some("/tmp/cookies.txt".to_string()),
        ..AppSettings::default()
    };
    save_settings(&conn, &with_cookies).expect("save with cookies");
    assert_eq!(
        load_settings(&conn).expect("load").cookies_path,
        Some("/tmp/cookies.txt".to_string())
    );

    save_settings(&conn, &AppSettings::default()).expect("save without cookies");
    assert_eq!(load_settings(&conn).expect("load").cookies_path, None);
}

#[test]
fn settings_survive_reopening_the_database_file() {
    let dir = unique_temp_dir("settings-reopen");
    let _ = std::fs::remove_dir_all(&dir);
    let db_path = dir.join("nested").join("snaptube.db");

    let settings = AppSettings {
        theme: "Light".to_string(),
        download_dir: "/data/media".to_string(),
        concurrent_limit: 4,
        mp3_bitrate: 256,
        clipboard_monitor: false,
        cookies_path: Some("/data/cookies.txt".to_string()),
        language: "Bangla".to_string(),
    };
    {
        let conn = open_db(&db_path).expect("open file db");
        save_settings(&conn, &settings).expect("save settings");
    } // connection dropped: database closed

    let conn = open_db(&db_path).expect("reopen file db");
    assert_eq!(load_settings(&conn).expect("load settings"), settings);
    drop(conn);

    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// Vault PIN: lifecycle and wrong-PIN rejection
// ---------------------------------------------------------------------------

#[test]
fn no_pin_is_set_on_a_fresh_database() {
    let conn = open_in_memory().expect("open in-memory db");
    assert!(!is_pin_set(&conn).expect("is_pin_set"));
    // Verifying before any PIN exists is a plain rejection, not an error.
    assert!(!verify_pin(&conn, "1234").expect("verify with no PIN set"));
    assert!(!verify_pin(&conn, "").expect("verify empty with no PIN set"));
}

#[test]
fn set_pin_then_correct_pin_verifies() {
    let conn = open_in_memory().expect("open in-memory db");
    set_pin(&conn, "2468").expect("set PIN");
    assert!(is_pin_set(&conn).expect("is_pin_set after set"));
    assert!(verify_pin(&conn, "2468").expect("verify correct PIN"));
}

#[test]
fn wrong_pins_are_rejected() {
    let conn = open_in_memory().expect("open in-memory db");
    set_pin(&conn, "correct-horse-42").expect("set PIN");

    for wrong in [
        "correct-horse-43",  // one character off
        "correct-horse-4",   // prefix of the real PIN
        "correct-horse-420", // real PIN plus a character
        "Correct-Horse-42",  // case differs
        "correct horse 42",  // separators differ
        "",                  // empty
        "1234",              // unrelated
    ] {
        assert!(
            !verify_pin(&conn, wrong).expect("verify wrong PIN"),
            "wrong PIN {wrong:?} must be rejected"
        );
    }
    // Rejections must not lock out or corrupt the stored credential.
    assert!(verify_pin(&conn, "correct-horse-42").expect("verify correct PIN"));
}

#[test]
fn short_pins_are_rejected_and_nothing_is_stored() {
    let conn = open_in_memory().expect("open in-memory db");
    for pin in ["", "7", "77", "777"] {
        let err = set_pin(&conn, pin).expect_err("short PIN must be rejected");
        assert!(matches!(err, DbError::Invalid(_)), "got: {err}");
    }
    assert!(!is_pin_set(&conn).expect("is_pin_set"));
    assert_eq!(raw_pin_value(&conn), None);
}

#[test]
fn minimum_length_pin_of_four_is_accepted() {
    let conn = open_in_memory().expect("open in-memory db");
    set_pin(&conn, "1234").expect("4-character PIN is the Kotlin minimum");
    assert!(verify_pin(&conn, "1234").expect("verify PIN"));
}

#[test]
fn changing_the_pin_replaces_the_old_one() {
    let conn = open_in_memory().expect("open in-memory db");
    set_pin(&conn, "old-pin").expect("set old PIN");
    set_pin(&conn, "new-pin").expect("set new PIN");

    assert!(
        !verify_pin(&conn, "old-pin").expect("old PIN must stop working"),
        "old PIN must be rejected after a PIN change"
    );
    assert!(verify_pin(&conn, "new-pin").expect("new PIN verifies"));
}

#[test]
fn pin_is_stored_only_as_an_argon2_hash_never_plain() {
    let conn = open_in_memory().expect("open in-memory db");
    set_pin(&conn, "s3cret-pin").expect("set PIN");

    let stored = raw_pin_value(&conn).expect("PIN row must exist");
    assert_ne!(stored, "s3cret-pin");
    assert!(
        !stored.contains("s3cret-pin"),
        "stored credential must not contain the plain PIN"
    );
    assert!(
        stored.starts_with("$argon2"),
        "stored credential should be a PHC argon2 hash, got: {stored}"
    );

    // Re-setting the same PIN produces a different stored value
    // (fresh random salt), and the PIN still verifies.
    set_pin(&conn, "s3cret-pin").expect("set same PIN again");
    let stored_again = raw_pin_value(&conn).expect("PIN row must exist");
    assert_ne!(stored, stored_again);
    assert!(verify_pin(&conn, "s3cret-pin").expect("verify PIN"));
}

#[test]
fn pin_survives_reopening_the_database_file() {
    let dir = unique_temp_dir("pin-reopen");
    let _ = std::fs::remove_dir_all(&dir);
    let db_path = dir.join("snaptube.db");

    {
        let conn = open_db(&db_path).expect("open file db");
        set_pin(&conn, "open-sesame").expect("set PIN");
    }

    let conn = open_db(&db_path).expect("reopen file db");
    assert!(is_pin_set(&conn).expect("is_pin_set after reopen"));
    assert!(verify_pin(&conn, "open-sesame").expect("verify correct PIN"));
    assert!(!verify_pin(&conn, "open-sesam").expect("verify wrong PIN"));
    drop(conn);

    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// Vault items alongside the PIN
// ---------------------------------------------------------------------------

#[test]
fn vault_items_roundtrip_and_remove() {
    let conn = open_in_memory().expect("open in-memory db");
    set_pin(&conn, "1234").expect("set PIN");
    assert!(list_vault_items(&conn)
        .expect("list empty vault")
        .is_empty());

    let older = VaultItem {
        id: "item-1".to_string(),
        title: "First video".to_string(),
        path: "/vault/item-1.mp4".to_string(),
        moved_from: "/downloads/item-1.mp4".to_string(),
        added_at: 1_700_000_000,
    };
    let newer = VaultItem {
        id: "item-2".to_string(),
        title: "Second video".to_string(),
        path: "/vault/item-2.mp4".to_string(),
        moved_from: "/downloads/item-2.mp4".to_string(),
        added_at: 1_700_000_100,
    };
    add_vault_item(&conn, &older).expect("add older item");
    add_vault_item(&conn, &newer).expect("add newer item");

    // Most recently added first.
    assert_eq!(
        list_vault_items(&conn).expect("list vault"),
        vec![newer.clone(), older.clone()]
    );

    remove_vault_item(&conn, "item-2").expect("remove newer item");
    assert_eq!(list_vault_items(&conn).expect("list vault"), vec![older]);

    let err = remove_vault_item(&conn, "item-2").expect_err("removing twice must fail");
    assert!(
        matches!(err, DbError::NotFound(ref id) if id == "item-2"),
        "got: {err}"
    );

    // Vault bookkeeping must not disturb the PIN.
    assert!(verify_pin(&conn, "1234").expect("verify PIN after item churn"));
}
