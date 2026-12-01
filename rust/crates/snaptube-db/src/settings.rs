//! Application settings persistence.
//!
//! Port of the settings handling in the Kotlin app:
//! `AppSettings` (model/MediaModels.kt), `SnaptubeDatabase.loadSettings` /
//! `saveSettings` (data/SnaptubeDatabase.kt) and the defaults surfaced by
//! `ui/settings/SettingsTabScreen.kt`.
//!
//! Settings live as key/value rows in the `settings` table (created by
//! [`crate::schema::migrate`]). Loading is forgiving, exactly like the Kotlin
//! implementation: a missing, unparsable, or out-of-range value falls back to
//! the field's default instead of failing.

use std::collections::HashMap;
use std::path::PathBuf;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::error::DbResult;

/// Persisted application settings.
///
/// Field set and names are fixed by `rust/CONTRACT.md`. Serialized with
/// camelCase keys (`downloadDir`, `concurrentLimit`, `mp3Bitrate`,
/// `clipboardMonitor`, `cookiesPath`) for the Tauri/JS boundary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    /// Theme label, matching the Kotlin `ThemeMode` labels:
    /// `"Dark"` (default), `"Light"`, or `"System"`.
    pub theme: String,
    /// Directory downloads are written to.
    pub download_dir: String,
    /// Maximum simultaneous downloads (Kotlin clamps this to `1..=5`).
    pub concurrent_limit: u32,
    /// Default Classic MP3 bitrate in kbps.
    pub mp3_bitrate: u32,
    /// Whether the clipboard video-URL monitor is enabled.
    pub clipboard_monitor: bool,
    /// Optional path to a Netscape `cookies.txt` file; `None` when unset
    /// (the Kotlin app stores this as an empty string).
    pub cookies_path: Option<String>,
    /// App language label, e.g. `"English (US)"`.
    pub language: String,
}

impl Default for AppSettings {
    /// Kotlin defaults: Dark theme, 3 concurrent downloads, 192 kbps MP3,
    /// clipboard monitor on, no cookies file, English (US), and the default
    /// download directory (`$SNAPTUBE_DOWNLOAD_DIR` if set, otherwise
    /// `~/Downloads/Snaptube` — see Kotlin `AppPaths.defaultDownloadDir`).
    fn default() -> Self {
        Self {
            theme: "Dark".to_string(),
            download_dir: default_download_dir(),
            concurrent_limit: 3,
            mp3_bitrate: 192,
            clipboard_monitor: true,
            cookies_path: None,
            language: "English (US)".to_string(),
        }
    }
}

/// The default download directory, mirroring Kotlin `AppPaths`:
/// the `SNAPTUBE_DOWNLOAD_DIR` environment override when non-blank, else
/// `Downloads/Snaptube` under the user's home directory.
fn default_download_dir() -> String {
    if let Ok(override_dir) = std::env::var("SNAPTUBE_DOWNLOAD_DIR") {
        if !override_dir.trim().is_empty() {
            return override_dir;
        }
    }
    let mut dir = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("~"));
    dir.push("Downloads");
    dir.push("Snaptube");
    dir.to_string_lossy().into_owned()
}

/// Storage keys for the `settings` table, one per `AppSettings` field.
mod keys {
    pub const THEME: &str = "theme";
    pub const DOWNLOAD_DIR: &str = "downloadDir";
    pub const CONCURRENT_LIMIT: &str = "concurrentLimit";
    pub const MP3_BITRATE: &str = "mp3Bitrate";
    pub const CLIPBOARD_MONITOR: &str = "clipboardMonitor";
    pub const COOKIES_PATH: &str = "cookiesPath";
    pub const LANGUAGE: &str = "language";
}

/// Parse a stored boolean the way Kotlin's `toBooleanStrictOrNull` does:
/// only the exact strings `"true"` / `"false"` are accepted.
fn parse_bool(value: &str) -> Option<bool> {
    match value {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// Load the settings from the `settings` key/value table.
///
/// Any key that is absent, unparsable, or out of range falls back to the
/// corresponding [`AppSettings::default`] value, mirroring Kotlin
/// `loadSettings`. `concurrent_limit` is clamped to `1..=5` (the range of
/// the Kotlin settings slider). An empty cookies path becomes `None`.
pub fn load_settings(conn: &Connection) -> DbResult<AppSettings> {
    let mut stmt = conn.prepare("SELECT key, value FROM settings")?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;

    let mut map: HashMap<String, String> = HashMap::new();
    for row in rows {
        let (key, value) = row?;
        map.insert(key, value);
    }

    let defaults = AppSettings::default();

    let concurrent_limit = map
        .get(keys::CONCURRENT_LIMIT)
        .and_then(|v| v.parse::<u32>().ok())
        .map(|v| v.clamp(1, 5))
        .unwrap_or(defaults.concurrent_limit);

    let mp3_bitrate = map
        .get(keys::MP3_BITRATE)
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(defaults.mp3_bitrate);

    let clipboard_monitor = map
        .get(keys::CLIPBOARD_MONITOR)
        .and_then(|v| parse_bool(v))
        .unwrap_or(defaults.clipboard_monitor);

    let cookies_path = map
        .get(keys::COOKIES_PATH)
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());

    Ok(AppSettings {
        theme: map.get(keys::THEME).cloned().unwrap_or(defaults.theme),
        download_dir: map
            .get(keys::DOWNLOAD_DIR)
            .cloned()
            .unwrap_or(defaults.download_dir),
        concurrent_limit,
        mp3_bitrate,
        clipboard_monitor,
        cookies_path,
        language: map
            .get(keys::LANGUAGE)
            .cloned()
            .unwrap_or(defaults.language),
    })
}

/// Save all settings fields as key/value rows in the `settings` table,
/// upserting on the key (mirrors Kotlin `saveSettings`). A `None` cookies
/// path is stored as an empty string, as in the Kotlin app.
pub fn save_settings(conn: &Connection, settings: &AppSettings) -> DbResult<()> {
    let entries: [(&str, String); 7] = [
        (keys::THEME, settings.theme.clone()),
        (keys::DOWNLOAD_DIR, settings.download_dir.clone()),
        (
            keys::CONCURRENT_LIMIT,
            settings.concurrent_limit.to_string(),
        ),
        (keys::MP3_BITRATE, settings.mp3_bitrate.to_string()),
        (
            keys::CLIPBOARD_MONITOR,
            settings.clipboard_monitor.to_string(),
        ),
        (
            keys::COOKIES_PATH,
            settings.cookies_path.clone().unwrap_or_default(),
        ),
        (keys::LANGUAGE, settings.language.clone()),
    ];

    let mut stmt = conn.prepare(
        "INSERT INTO settings (key, value) VALUES (?1, ?2) \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )?;
    for (key, value) in &entries {
        stmt.execute(rusqlite::params![key, value])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_conn() -> Connection {
        let conn = Connection::open_in_memory().expect("in-memory db");
        conn.execute_batch(
            "CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )
        .expect("create settings table");
        conn
    }

    fn insert_raw(conn: &Connection, key: &str, value: &str) {
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)",
            rusqlite::params![key, value],
        )
        .expect("insert raw setting");
    }

    #[test]
    fn defaults_match_kotlin() {
        let settings = AppSettings::default();
        assert_eq!(settings.theme, "Dark");
        assert_eq!(settings.concurrent_limit, 3);
        assert_eq!(settings.mp3_bitrate, 192);
        assert!(settings.clipboard_monitor);
        assert_eq!(settings.cookies_path, None);
        assert_eq!(settings.language, "English (US)");
        assert!(settings.download_dir.ends_with("Downloads/Snaptube"));
    }

    #[test]
    fn load_from_empty_table_returns_defaults() {
        let conn = test_conn();
        let loaded = load_settings(&conn).expect("load defaults");
        assert_eq!(loaded, AppSettings::default());
    }

    #[test]
    fn save_then_load_round_trips() {
        let conn = test_conn();
        let settings = AppSettings {
            theme: "Light".to_string(),
            download_dir: "/data/media".to_string(),
            concurrent_limit: 5,
            mp3_bitrate: 320,
            clipboard_monitor: false,
            cookies_path: Some("/home/user/cookies.txt".to_string()),
            language: "Bangla".to_string(),
        };
        save_settings(&conn, &settings).expect("save");
        let loaded = load_settings(&conn).expect("load");
        assert_eq!(loaded, settings);
    }

    #[test]
    fn save_overwrites_previous_values() {
        let conn = test_conn();
        save_settings(&conn, &AppSettings::default()).expect("save defaults");
        let updated = AppSettings {
            theme: "System".to_string(),
            mp3_bitrate: 128,
            ..AppSettings::default()
        };
        save_settings(&conn, &updated).expect("save updated");
        assert_eq!(load_settings(&conn).expect("load"), updated);
    }

    #[test]
    fn partial_rows_fall_back_to_defaults_per_field() {
        let conn = test_conn();
        insert_raw(&conn, "theme", "Light");
        insert_raw(&conn, "mp3Bitrate", "320");
        let loaded = load_settings(&conn).expect("load");
        assert_eq!(loaded.theme, "Light");
        assert_eq!(loaded.mp3_bitrate, 320);
        assert_eq!(loaded.concurrent_limit, 3);
        assert_eq!(loaded.language, "English (US)");
    }

    #[test]
    fn unparsable_values_fall_back_to_defaults() {
        let conn = test_conn();
        insert_raw(&conn, "concurrentLimit", "many");
        insert_raw(&conn, "mp3Bitrate", "loud");
        insert_raw(&conn, "clipboardMonitor", "yes");
        let loaded = load_settings(&conn).expect("load");
        assert_eq!(loaded.concurrent_limit, 3);
        assert_eq!(loaded.mp3_bitrate, 192);
        assert!(loaded.clipboard_monitor);
    }

    #[test]
    fn concurrent_limit_is_clamped_to_kotlin_range() {
        let conn = test_conn();
        insert_raw(&conn, "concurrentLimit", "99");
        assert_eq!(load_settings(&conn).expect("load").concurrent_limit, 5);

        let conn = test_conn();
        insert_raw(&conn, "concurrentLimit", "0");
        assert_eq!(load_settings(&conn).expect("load").concurrent_limit, 1);
    }

    #[test]
    fn empty_cookies_path_loads_as_none() {
        let conn = test_conn();
        insert_raw(&conn, "cookiesPath", "");
        assert_eq!(load_settings(&conn).expect("load").cookies_path, None);

        let conn = test_conn();
        insert_raw(&conn, "cookiesPath", "/tmp/cookies.txt");
        assert_eq!(
            load_settings(&conn).expect("load").cookies_path,
            Some("/tmp/cookies.txt".to_string())
        );
    }

    #[test]
    fn serializes_with_camel_case_keys() {
        let json = serde_json::to_value(AppSettings::default()).expect("serialize");
        assert_eq!(json["theme"], "Dark");
        assert_eq!(json["concurrentLimit"], 3);
        assert_eq!(json["mp3Bitrate"], 192);
        assert_eq!(json["clipboardMonitor"], true);
        assert!(json.get("downloadDir").is_some());
        assert!(json.get("cookiesPath").is_some());
        assert!(json.get("download_dir").is_none());
    }
}
