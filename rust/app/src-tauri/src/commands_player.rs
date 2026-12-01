//! Player commands: in-app playback and revealing files in the OS file
//! manager.
//!
//! Ported from the Kotlin UI behaviour:
//! - `MediaPlayerView.kt` / `PlayTabScreen.kt` play a downloaded file in the
//!   app's own player. In the Tauri rewrite the player is an HTML5
//!   `<video>` / `<audio>` element, which cannot load a raw filesystem path,
//!   so [`play_file`] hands the frontend an asset-protocol URL instead.
//! - `PlayTabScreen.kt`'s "Open Containing Folder" menu item opened the
//!   file's parent directory with `java.awt.Desktop`. [`open_file_location`]
//!   does the same through the opener plugin, preferring a *reveal* (the
//!   file selected in Explorer/Finder/the Linux file manager) and falling
//!   back to opening the parent directory, exactly like the Kotlin code
//!   fell back to the file's `parentFile`.
//!
//! Both commands follow the contract: `async fn` returning
//! `Result<T, String>` with errors mapped via `to_string`.

use std::path::{Path, PathBuf};

use tauri::Manager;
use tauri_plugin_opener::OpenerExt;

/// Returns the directory that contains `path`, treating `path` as a file.
///
/// Returns `None` when the path has no meaningful parent (a bare file name
/// such as `"movie.mp4"`, or the filesystem root). An empty parent — which
/// `Path::parent` yields for single-component relative paths — counts as
/// "no parent" so callers never try to open `""`.
fn containing_dir(path: &Path) -> Option<PathBuf> {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(Path::to_path_buf)
}

/// Picks the directory to open when revealing `path` is not possible:
/// the directory itself when `path` is one, otherwise its parent.
fn dir_to_open(path: &Path, is_dir: bool) -> Option<PathBuf> {
    if is_dir {
        Some(path.to_path_buf())
    } else {
        containing_dir(path)
    }
}

/// `play_file(path)` — prepare a local media file for the HTML5 player.
///
/// Validates that the file exists, explicitly allows it (and, best-effort,
/// its containing directory, so sidecar subtitle/thumbnail files sitting
/// next to the media can be served too) in the asset protocol scope via
/// `tauri::Manager::asset_protocol_scope`, then converts the path to the
/// asset URL the webview can load (`asset://localhost/…` on Linux/macOS,
/// `http://asset.localhost/…` on Windows) using the calling webview's
/// `convert_file_src` — the Rust equivalent of the JS `convertFileSrc`.
///
/// Returns the asset URL string for the frontend to assign to the player's
/// `src`.
#[tauri::command]
pub async fn play_file(
    app: tauri::AppHandle,
    webview: tauri::WebviewWindow,
    path: String,
) -> Result<String, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Cannot play an empty file path".to_string());
    }
    let file = PathBuf::from(trimmed);
    if !file.is_file() {
        return Err(format!("File not found: {trimmed}"));
    }

    // The asset protocol only serves files inside its scope; downloads live
    // in a user-chosen directory, so allow this file at runtime.
    let scope = app.asset_protocol_scope();
    scope.allow_file(&file).map_err(|e| e.to_string())?;
    // Sidecar files (subtitles, cover art) live next to the media file;
    // allow the folder non-recursively so the player can load them too.
    if let Some(dir) = containing_dir(&file) {
        let _ = scope.allow_directory(&dir, false);
    }

    webview
        .convert_file_src(&file, None)
        .map_err(|e| e.to_string())
}

/// `open_file_location(path)` — show a file in the OS file manager.
///
/// Mirrors the Kotlin "Open Containing Folder" action: if the path exists,
/// reveal it with the opener plugin (`reveal_item_in_dir`); if revealing is
/// unsupported or fails, open the containing directory instead (the file
/// itself when the path *is* a directory). If the file itself is gone but
/// its parent directory still exists, that directory is opened. Only when
/// neither exists is an error returned.
#[tauri::command]
pub async fn open_file_location(app: tauri::AppHandle, path: String) -> Result<(), String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Cannot open an empty file path".to_string());
    }
    let target = PathBuf::from(trimmed);

    if target.exists() {
        if app.opener().reveal_item_in_dir(&target).is_ok() {
            return Ok(());
        }
        // Reveal unsupported/failed on this platform: fall back to opening
        // the containing folder, like `Desktop.open(parentFile)` in Kotlin.
        let dir = dir_to_open(&target, target.is_dir())
            .ok_or_else(|| format!("No containing folder for: {trimmed}"))?;
        return app
            .opener()
            .open_path(dir.to_string_lossy().into_owned(), None::<&str>)
            .map_err(|e| e.to_string());
    }

    // File is gone (moved/deleted): still honour the intent by opening its
    // parent folder when that survives.
    if let Some(dir) = containing_dir(&target).filter(|dir| dir.is_dir()) {
        return app
            .opener()
            .open_path(dir.to_string_lossy().into_owned(), None::<&str>)
            .map_err(|e| e.to_string());
    }

    Err(format!("File not found: {trimmed}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn containing_dir_of_nested_file() {
        let path = Path::new("/home/user/Downloads/movie.mp4");
        assert_eq!(
            containing_dir(path),
            Some(PathBuf::from("/home/user/Downloads"))
        );
    }

    #[test]
    fn containing_dir_of_root_level_file() {
        let path = Path::new("/movie.mp4");
        assert_eq!(containing_dir(path), Some(PathBuf::from("/")));
    }

    #[test]
    fn containing_dir_of_bare_filename_is_none() {
        // `Path::parent` yields `Some("")` here; that must not be treated
        // as a real directory to open.
        assert_eq!(containing_dir(Path::new("movie.mp4")), None);
    }

    #[test]
    fn dir_to_open_uses_directory_itself() {
        let path = Path::new("/home/user/Downloads");
        assert_eq!(dir_to_open(path, true), Some(path.to_path_buf()));
    }

    #[test]
    fn dir_to_open_uses_parent_for_files() {
        let path = Path::new("/home/user/Downloads/song.mp3");
        assert_eq!(
            dir_to_open(path, false),
            Some(PathBuf::from("/home/user/Downloads"))
        );
    }
}
