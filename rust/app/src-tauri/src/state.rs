//! Shared application state for the Tauri app, plus the small error
//! helper the command modules all use.
//!
//! Port of the wiring the Kotlin app kept in `Main.kt` /
//! `ui/MainViewModel.kt`: one SQLite connection (there, a single
//! `SnaptubeDatabase`), the located external tools, the download
//! manager, and the current [`AppSettings`] — all shared between the
//! command handlers instead of being rebuilt per call.
//!
//! Locking discipline (per `rust/CONTRACT.md`): the database lives
//! behind a plain [`std::sync::Mutex`]; command handlers take the lock
//! only for short, blocking sqlite calls (ideally inside
//! `tauri::async_runtime::spawn_blocking`) and never hold it across an
//! `.await`. A poisoned lock is reported as a command error string
//! rather than panicking, so one failed command cannot wedge the app.

use std::sync::{Arc, Mutex, MutexGuard};

use rusqlite::Connection;
use snaptube_db::settings::AppSettings;
use snaptube_engine::manager::DownloadManager;
use snaptube_engine::toolchain::ToolPaths;

/// Everything the Tauri commands need, registered once with
/// `tauri::Builder::manage` at startup and reached from commands as
/// `tauri::State<'_, AppState>`.
///
/// Field set is fixed by `rust/CONTRACT.md`:
/// `AppState { db, tools, manager, settings }`.
pub struct AppState {
    /// The app's single SQLite connection (WAL mode, opened and
    /// migrated by `snaptube_db::conn::open_db`). All persistence in
    /// the command modules goes through this lock.
    pub db: Mutex<Connection>,
    /// Locations of yt-dlp / ffmpeg / uv, resolved once at startup
    /// by `snaptube_engine::toolchain::locate`.
    pub tools: ToolPaths,
    /// The download queue. `Arc` so the bridge server and the
    /// event-forwarding task can hold their own handles alongside
    /// the Tauri state.
    pub manager: Arc<DownloadManager>,
    /// The current settings snapshot. The persisted copy lives in
    /// the `settings` table; this is the in-memory value the UI
    /// edits and new downloads are built from.
    pub settings: Mutex<AppSettings>,
}

impl AppState {
    /// Assemble the state from its already-built parts (database
    /// opened + migrated, tools located, manager constructed on the
    /// same database file, settings loaded from the database).
    pub fn new(
        db: Connection,
        tools: ToolPaths,
        manager: Arc<DownloadManager>,
        settings: AppSettings,
    ) -> Self {
        Self {
            db: Mutex::new(db),
            tools,
            manager,
            settings: Mutex::new(settings),
        }
    }

    /// Lock the database connection.
    ///
    /// Keep the guard's lifetime as short as possible: run the query,
    /// collect the result, drop the guard. A poisoned lock maps to
    /// the same `String` error every command returns.
    pub fn db_lock(&self) -> Result<MutexGuard<'_, Connection>, String> {
        self.db.lock().map_err(to_err)
    }

    /// Run `f` with the locked database connection and return its
    /// result — the common shape of a command's persistence step:
    ///
    /// ```ignore
    /// state.with_db(|conn| snaptube_db::history::recent_searches(conn, 20).map_err(to_err))
    /// ```
    pub fn with_db<T>(
        &self,
        f: impl FnOnce(&Connection) -> Result<T, String>,
    ) -> Result<T, String> {
        let conn = self.db_lock()?;
        f(&conn)
    }

    /// Lock the current settings for an in-place edit. Prefer
    /// [`AppState::settings_snapshot`] for read-only access.
    pub fn settings_lock(&self) -> Result<MutexGuard<'_, AppSettings>, String> {
        self.settings.lock().map_err(to_err)
    }

    /// A cloned snapshot of the current settings, so callers can read
    /// (or hand the value to the frontend / the engine) without
    /// holding the lock.
    pub fn settings_snapshot(&self) -> Result<AppSettings, String> {
        Ok(self.settings_lock()?.clone())
    }

    /// Replace the current settings with `settings`, returning the
    /// previous value. Persisting the new value to the database is
    /// the caller's job (`snaptube_db::settings::save_settings` via
    /// [`AppState::with_db`]).
    pub fn replace_settings(&self, settings: AppSettings) -> Result<AppSettings, String> {
        let mut guard = self.settings_lock()?;
        Ok(std::mem::replace(&mut guard, settings))
    }
}

/// Map any displayable error to the `String` error type every Tauri
/// command returns: `something().map_err(to_err)?`.
///
/// Works uniformly for `snaptube_core::CoreError`,
/// `snaptube_db::DbError`, `snaptube_engine::EngineError`,
/// `std::io::Error`, `serde_json::Error` and lock-poison errors,
/// because all of them implement `std::fmt::Display`.
pub fn to_err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a state on throwaway databases: an in-memory connection
    /// for the app handle and a unique temp file for the manager
    /// (which opens its own connection by path). Returns the state
    /// plus the manager's db path for cleanup.
    fn test_state() -> (AppState, std::path::PathBuf) {
        let db = snaptube_db::conn::open_in_memory().expect("in-memory db should open");
        let manager_path = std::env::temp_dir().join(format!(
            "snaptube-state-test-{}-{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0),
        ));
        let settings = AppSettings::default();
        let manager = DownloadManager::new(&manager_path, ToolPaths::default(), settings.clone())
            .expect("manager should open its db");
        let state = AppState::new(db, ToolPaths::default(), Arc::new(manager), settings);
        (state, manager_path)
    }

    fn cleanup(path: &std::path::Path) {
        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_file(path.with_extension("db-wal"));
        let _ = std::fs::remove_file(path.with_extension("db-shm"));
    }

    #[test]
    fn to_err_uses_display() {
        assert_eq!(to_err("plain message"), "plain message");
        assert_eq!(to_err(42), "42");
        let io = std::io::Error::new(std::io::ErrorKind::Other, "disk gone");
        assert_eq!(to_err(io), "disk gone");
        let db_err = snaptube_db::DbError::NotFound("job-1".to_string());
        assert_eq!(to_err(db_err), "not found: job-1");
    }

    #[test]
    fn db_lock_and_with_db_reach_the_connection() {
        let (state, manager_path) = test_state();

        let guard = state.db_lock().expect("db lock");
        let value: i64 = guard
            .query_row("SELECT 1", [], |row| row.get(0))
            .expect("trivial query");
        assert_eq!(value, 1);
        drop(guard);

        let theme = state
            .with_db(|conn| {
                snaptube_db::settings::load_settings(conn)
                    .map(|s| s.theme)
                    .map_err(to_err)
            })
            .expect("load settings through with_db");
        assert_eq!(theme, "Dark");

        cleanup(&manager_path);
    }

    #[test]
    fn settings_accessors_snapshot_and_replace() {
        let (state, manager_path) = test_state();

        let snapshot = state.settings_snapshot().expect("snapshot");
        assert_eq!(snapshot, AppSettings::default());

        let updated = AppSettings {
            theme: "Light".to_string(),
            concurrent_limit: 5,
            ..AppSettings::default()
        };
        let previous = state.replace_settings(updated.clone()).expect("replace");
        assert_eq!(previous, AppSettings::default());
        assert_eq!(state.settings_snapshot().expect("snapshot"), updated);

        {
            let mut guard = state.settings_lock().expect("settings lock");
            guard.mp3_bitrate = 320;
        }
        assert_eq!(
            state.settings_snapshot().expect("snapshot").mp3_bitrate,
            320
        );

        cleanup(&manager_path);
    }
}
