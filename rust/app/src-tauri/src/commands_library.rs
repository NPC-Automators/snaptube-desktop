//! Library commands for the Play tab.
//!
//! Thin Tauri wrappers over `snaptube_db::library`: listing with the
//! Kotlin `PlayLibraryFilter`-style filter/search, removal, the favourite
//! toggle, and play bookkeeping. All database work happens while holding
//! the `Mutex<Connection>` in [`crate::AppState`]; the calls are short
//! prepared-statement queries, so they never block the UI thread for long.
//! Errors are flattened to `String` as the contract requires.

use tauri::State;

use snaptube_db::library::{self, LibraryEntry};

use crate::AppState;

/// `list_library(filter, search)` — library entries, newest first.
///
/// `filter` is `"all"`, `"video"`, `"audio"`/`"music"`, `"playlist"`,
/// `"channel"`, or `"favorites"` (anything unrecognised means `"all"`,
/// matching the Kotlin default). `search` is a case-insensitive substring
/// match on title and path; empty matches everything. `None` arguments
/// from the frontend are treated as the defaults.
#[tauri::command]
pub async fn list_library(
    state: State<'_, AppState>,
    filter: Option<String>,
    search: Option<String>,
) -> Result<Vec<LibraryEntry>, String> {
    let filter = filter.unwrap_or_else(|| "all".to_string());
    let search = search.unwrap_or_default();
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    library::list_entries(&conn, &filter, &search).map_err(|e| e.to_string())
}

/// `remove_library_entry(id)` — drop an entry from the library.
///
/// Only the database row is removed; the downloaded file on disk is left
/// untouched (file deletion is the trash/cleaner flow's job). Returns
/// `true` when an entry was actually removed.
#[tauri::command]
pub async fn remove_library_entry(
    state: State<'_, AppState>,
    id: String,
) -> Result<bool, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    library::remove_entry(&conn, &id).map_err(|e| e.to_string())
}

/// `toggle_favorite(id)` — flip an entry's favourite flag.
///
/// Returns the new favourite state so the frontend can update the star
/// without re-listing. Errors when the id is unknown.
#[tauri::command]
pub async fn toggle_favorite(
    state: State<'_, AppState>,
    id: String,
) -> Result<bool, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    library::toggle_favorite(&conn, &id).map_err(|e| e.to_string())
}

/// `mark_played(id)` — record a play: bumps `play_count` and stamps
/// `last_played_at`. Errors when the id is unknown.
#[tauri::command]
pub async fn mark_played(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    library::mark_played(&conn, &id).map_err(|e| e.to_string())
}
