//! Vault, trash and cleaner commands (Settings tab).
//!
//! Thin Tauri wrappers over `snaptube_db::vault`, `snaptube_db::trash`
//! and `snaptube_engine::cleaner`, plus the actual file moving, which
//! the contract places in the app layer:
//!
//! - Vaulted files live under `<download_dir>/.vault`; restoring one
//!   moves it back to the path recorded as `moved_from`. This mirrors
//!   the Kotlin `DownloadManager.toggleVault`, which moved the file
//!   into the vault directory and back out to the download directory.
//! - Trashed files live under `<download_dir>/.trash`; restoring one
//!   moves it back to its `original_path`, and emptying the trash
//!   deletes the files permanently (Kotlin `emptyTrash` →
//!   `deletePermanently`).
//! - The cleaner scans the download directory with
//!   `snaptube_engine::cleaner::scan` and runs
//!   `snaptube_engine::cleaner::clean`, which moves junk into the
//!   trash directory instead of deleting it outright; every moved
//!   file is recorded as a trash item so the clean stays recoverable
//!   from the trash screen. The `.vault` / `.trash` folders themselves
//!   are excluded from scans so already-managed files are never
//!   re-reported as junk.
//!
//! The vault PIN is never handled here beyond forwarding it to
//! `snaptube_db::vault`, which stores only an argon2 hash.
//!
//! All commands are `async fn` returning `Result<T, String>` per the
//! contract; database access goes through the `Mutex<Connection>` in
//! [`crate::AppState`], exactly like the other command modules.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::State;

use snaptube_core::filename::dedupe_path;
use snaptube_db::trash::TrashItem;
use snaptube_db::vault::VaultItem;
use snaptube_db::{downloads, library, trash, vault};
use snaptube_engine::cleaner::{self, ScanResult};

use crate::AppState;

/// Name of the vault folder inside the download directory.
const VAULT_DIR_NAME: &str = ".vault";

/// Name of the trash folder inside the download directory.
const TRASH_DIR_NAME: &str = ".trash";

/// Large-file threshold for cleaner scans: 20 MiB, the default the
/// Kotlin `DownloadManager.scanLargeFiles` used.
const LARGE_FILE_THRESHOLD: u64 = 20 * 1024 * 1024;

/// Summary returned by `vault_status()`: whether a PIN has been set
/// (the Kotlin vault screen shows "Create a Vault PIN" until one is)
/// and how many files are currently hidden in the vault (shown as
/// "N locked" in the Kotlin Settings list).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultStatus {
    pub pin_set: bool,
    pub item_count: usize,
}

/// Current Unix time in seconds, for `added_at` / `deleted_at` stamps.
fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// The configured download directory from the shared app settings.
fn download_dir(state: &AppState) -> Result<PathBuf, String> {
    let settings = state.settings.lock().map_err(|e| e.to_string())?;
    Ok(PathBuf::from(&settings.download_dir))
}

/// `<download_dir>/.vault`, created on demand.
fn vault_dir(download_dir: &Path) -> Result<PathBuf, String> {
    let dir = download_dir.join(VAULT_DIR_NAME);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// `<download_dir>/.trash`, created on demand.
fn trash_dir(download_dir: &Path) -> Result<PathBuf, String> {
    let dir = download_dir.join(TRASH_DIR_NAME);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// Move `src` to `dst`, falling back to copy-then-remove when the two
/// live on different filesystems (rename fails with EXDEV). The
/// Kotlin original used `Files.move(..., REPLACE_EXISTING)`; callers
/// here pass an already-deduped `dst`, so nothing is overwritten.
fn move_file(src: &Path, dst: &Path) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::rename(src, dst).or_else(|_| {
        fs::copy(src, dst)
            .map_err(|e| e.to_string())
            .and_then(|_| fs::remove_file(src).map_err(|e| e.to_string()))
    })
}

/// Whether `path` sits inside the managed `.vault` or `.trash`
/// folders of `download_dir` (used to keep cleaner scans from
/// re-reporting files that are already vaulted or trashed).
fn is_managed_path(download_dir: &Path, path: &Path) -> bool {
    path.starts_with(download_dir.join(VAULT_DIR_NAME))
        || path.starts_with(download_dir.join(TRASH_DIR_NAME))
}

/// `vault_status()` — `{ pinSet, itemCount }` for the Settings list.
#[tauri::command]
pub async fn vault_status(state: State<'_, AppState>) -> Result<VaultStatus, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let pin_set = vault::is_pin_set(&conn).map_err(|e| e.to_string())?;
    let item_count = vault::list_vault_items(&conn)
        .map_err(|e| e.to_string())?
        .len();
    Ok(VaultStatus { pin_set, item_count })
}

/// `set_vault_pin(pin)` — set or replace the vault PIN. Only its
/// argon2 hash is stored (see `snaptube_db::vault::set_pin`, which
/// also enforces the Kotlin minimum length of 4 characters).
#[tauri::command]
pub async fn set_vault_pin(state: State<'_, AppState>, pin: String) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    vault::set_pin(&conn, &pin).map_err(|e| e.to_string())
}

/// `verify_vault_pin(pin)` — `true` when the PIN matches the stored
/// hash; `false` for a wrong PIN or when no PIN is set.
#[tauri::command]
pub async fn verify_vault_pin(
    state: State<'_, AppState>,
    pin: String,
) -> Result<bool, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    vault::verify_pin(&conn, &pin).map_err(|e| e.to_string())
}

/// `list_vault()` — every vault item, most recently added first.
#[tauri::command]
pub async fn list_vault(state: State<'_, AppState>) -> Result<Vec<VaultItem>, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    vault::list_vault_items(&conn).map_err(|e| e.to_string())
}

/// `move_to_vault(id)` — move a library entry's (or download's) file
/// into `<download_dir>/.vault` and record it as a vault item under
/// the same id. The destination name is deduped so an identically
/// named file already in the vault is never overwritten. Returns the
/// recorded item.
#[tauri::command]
pub async fn move_to_vault(
    state: State<'_, AppState>,
    id: String,
) -> Result<VaultItem, String> {
    let dir = download_dir(&state)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;

    if vault::list_vault_items(&conn)
        .map_err(|e| e.to_string())?
        .iter()
        .any(|item| item.id == id)
    {
        return Err(format!("item is already in the vault: {id}"));
    }

    // Resolve the id to a (title, file path): a library entry first
    // (the Play tab's "Move to Vault"), then a download job (a
    // private download) — the two places the Kotlin UI offered
    // vaulting from.
    let (title, source) =
        if let Some(entry) = library::get_entry(&conn, &id).map_err(|e| e.to_string())? {
            (entry.title, PathBuf::from(entry.path))
        } else if let Ok(job) = downloads::get_job(&conn, &id) {
            (job.title, PathBuf::from(job.output_path))
        } else {
            return Err(format!("no library entry or download with id: {id}"));
        };
    if !source.is_file() {
        return Err(format!(
            "file not found on disk: {}",
            source.to_string_lossy()
        ));
    }
    let file_name = source
        .file_name()
        .ok_or_else(|| format!("path has no file name: {}", source.to_string_lossy()))?;
    let destination = dedupe_path(&vault_dir(&dir)?.join(file_name), |p| p.exists());

    move_file(&source, &destination)?;

    let item = VaultItem {
        id,
        title,
        path: destination.to_string_lossy().into_owned(),
        moved_from: source.to_string_lossy().into_owned(),
        added_at: now_unix(),
    };
    if let Err(e) = vault::add_vault_item(&conn, &item) {
        // Roll the file back so a failed record never strands it in
        // the vault with no way to restore it from the UI.
        let _ = move_file(&destination, &source);
        return Err(e.to_string());
    }
    Ok(item)
}

/// `restore_from_vault(id)` — move a vaulted file back to the path it
/// was moved from (deduped if that path is occupied again) and drop
/// its vault record. A record whose file has vanished from the vault
/// is stale: it is dropped and reported as an error.
#[tauri::command]
pub async fn restore_from_vault(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let item = vault::list_vault_items(&conn)
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|item| item.id == id)
        .ok_or_else(|| format!("vault item not found: {id}"))?;

    let source = PathBuf::from(&item.path);
    if !source.is_file() {
        vault::remove_vault_item(&conn, &id).map_err(|e| e.to_string())?;
        return Err(format!(
            "vault file is missing on disk (record removed): {}",
            item.path
        ));
    }
    let destination = dedupe_path(Path::new(&item.moved_from), |p| p.exists());
    move_file(&source, &destination)?;
    vault::remove_vault_item(&conn, &id).map_err(|e| e.to_string())
}

/// `list_trash()` — every trash item, most recently deleted first.
#[tauri::command]
pub async fn list_trash(state: State<'_, AppState>) -> Result<Vec<TrashItem>, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    trash::list_trash_items(&conn).map_err(|e| e.to_string())
}

/// `restore_trash(id)` — move a trashed file back to its original
/// path (deduped if that path is occupied again) and drop its trash
/// record. A record whose file has vanished from the trash is stale:
/// it is dropped and reported as an error.
#[tauri::command]
pub async fn restore_trash(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let item = trash::get_trash_item(&conn, &id).map_err(|e| e.to_string())?;

    let source = PathBuf::from(&item.trash_path);
    if !source.is_file() {
        trash::remove_trash_item(&conn, &id).map_err(|e| e.to_string())?;
        return Err(format!(
            "trash file is missing on disk (record removed): {}",
            item.trash_path
        ));
    }
    let destination = dedupe_path(Path::new(&item.original_path), |p| p.exists());
    move_file(&source, &destination)?;
    trash::remove_trash_item(&conn, &id).map_err(|e| e.to_string())
}

/// `empty_trash()` — permanently delete every trashed file and clear
/// all trash records (the Kotlin `emptyTrash`). Files that are
/// already gone are not an error. Returns the total bytes freed.
#[tauri::command]
pub async fn empty_trash(state: State<'_, AppState>) -> Result<u64, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let items = trash::list_trash_items(&conn).map_err(|e| e.to_string())?;

    let mut freed: u64 = 0;
    for item in &items {
        let path = PathBuf::from(&item.trash_path);
        if fs::remove_file(&path).is_ok() {
            freed = freed.saturating_add(item.filesize);
        }
    }
    trash::empty_trash(&conn).map_err(|e| e.to_string())?;
    Ok(freed)
}

/// Scan the download directory, dropping anything inside the managed
/// `.vault` / `.trash` folders from both result lists.
fn scan_download_dir(dir: &Path) -> ScanResult {
    let mut result = cleaner::scan(dir, LARGE_FILE_THRESHOLD);
    result.junk_files.retain(|path| !is_managed_path(dir, path));
    result.cache_bytes = result
        .junk_files
        .iter()
        .filter_map(|path| fs::metadata(path).ok())
        .map(|meta| meta.len())
        .sum();
    result
        .large_files
        .retain(|file| !is_managed_path(dir, &file.path));
    result
}

/// `scan_cleaner()` — scan the download directory for junk (partial /
/// temporary / zero-byte files) and large files, without touching
/// anything. Backs the Kotlin "Junk & Cache Clean" and "Large files
/// clean" screens.
#[tauri::command]
pub async fn scan_cleaner(state: State<'_, AppState>) -> Result<ScanResult, String> {
    let dir = download_dir(&state)?;
    Ok(scan_download_dir(&dir))
}

/// `run_cleaner()` — move every junk file found by the cleaner scan
/// into `<download_dir>/.trash` (via `snaptube_engine::cleaner::clean`)
/// and record each one as a trash item so it can be restored or
/// permanently deleted from the trash screen. Returns the total
/// bytes freed, which the Kotlin UI shows as "Freed …".
#[tauri::command]
pub async fn run_cleaner(state: State<'_, AppState>) -> Result<u64, String> {
    let dir = download_dir(&state)?;
    let trash_folder = trash_dir(&dir)?;
    let scan = scan_download_dir(&dir);
    let stamp = now_unix();

    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let mut freed: u64 = 0;
    for (index, junk) in scan.junk_files.iter().enumerate() {
        // Snapshot the trash folder so the file `clean` just moved in
        // can be identified and recorded, whatever name it landed
        // under (clean dedupes against existing trash contents).
        let before: HashSet<PathBuf> = fs::read_dir(&trash_folder)
            .map(|entries| entries.filter_map(|e| e.ok()).map(|e| e.path()).collect())
            .unwrap_or_default();

        let moved = cleaner::clean(std::slice::from_ref(junk), &trash_folder)
            .map_err(|e| e.to_string())?;
        if moved == 0 {
            continue;
        }
        freed = freed.saturating_add(moved);

        let landed = fs::read_dir(&trash_folder)
            .map(|entries| {
                entries
                    .filter_map(|e| e.ok())
                    .map(|e| e.path())
                    .find(|path| !before.contains(path))
            })
            .unwrap_or_default();
        if let Some(trash_path) = landed {
            let item = TrashItem {
                id: format!("cleaner-{stamp}-{index}"),
                title: junk
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                original_path: junk.to_string_lossy().into_owned(),
                trash_path: trash_path.to_string_lossy().into_owned(),
                filesize: moved,
                deleted_at: stamp,
            };
            // A failed record must not fail the clean: the file is
            // already safely in the trash folder on disk.
            let _ = trash::add_trash_item(&conn, &item);
        }
    }
    Ok(freed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_paths_are_vault_and_trash_children() {
        let dir = Path::new("/downloads");
        assert!(is_managed_path(dir, Path::new("/downloads/.vault/a.mp4")));
        assert!(is_managed_path(dir, Path::new("/downloads/.trash/b.part")));
        assert!(is_managed_path(
            dir,
            Path::new("/downloads/.vault/nested/c.mp4")
        ));
    }

    #[test]
    fn regular_downloads_are_not_managed_paths() {
        let dir = Path::new("/downloads");
        assert!(!is_managed_path(dir, Path::new("/downloads/movie.mp4")));
        assert!(!is_managed_path(dir, Path::new("/downloads/.vaulted.mp4")));
        assert!(!is_managed_path(
            dir,
            Path::new("/other/.trash/movie.mp4")
        ));
    }

    #[test]
    fn vault_status_serializes_camel_case() {
        let status = VaultStatus {
            pin_set: true,
            item_count: 3,
        };
        let json = serde_json::to_value(&status).expect("serialize status");
        assert_eq!(json["pinSet"], true);
        assert_eq!(json["itemCount"], 3);
    }

    #[test]
    fn move_file_round_trips_within_a_directory() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "snaptube-commands-vault-test-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        let src = dir.join("a.mp4");
        let dst = dir.join("sub").join("a.mp4");
        fs::write(&src, b"data").expect("write source");

        move_file(&src, &dst).expect("move succeeds");

        assert!(!src.exists());
        assert_eq!(fs::read(&dst).expect("read destination"), b"data");
        let _ = fs::remove_dir_all(&dir);
    }
}
