//! Settings and toolchain commands.
//!
//! Thin Tauri wrappers over `snaptube_db::settings` and
//! `snaptube_engine::toolchain`, porting the behaviour of the Kotlin
//! settings screens (`ui/settings/SettingsTabScreen.kt`):
//!
//! - `get_settings` / `save_settings` — the persisted [`AppSettings`]
//!   edited by the Download settings / Theme / Language / Account &
//!   Cookies views, stored through `SnaptubeDatabase.loadSettings` /
//!   `saveSettings` in the original.
//! - `get_tool_status` — the About & Diagnostics toolchain readout
//!   (`ToolchainLocator.inspectToolchain` in the original): which of
//!   yt-dlp, ffmpeg and `uv` are available, and where they were found.
//! - `pick_download_dir` — the "Browse" button next to the download
//!   path field (a `JFileChooser` in `DIRECTORIES_ONLY` mode in the
//!   original), here the tauri-plugin-dialog folder picker.
//!
//! All commands are `async fn` returning `Result<T, String>` as the
//! contract requires. Database work happens while holding the
//! `Mutex<Connection>` in [`crate::AppState`]; the folder picker is
//! blocking by design, so it runs inside `spawn_blocking` and never
//! stalls the UI thread.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::State;
use tauri_plugin_dialog::DialogExt;

use snaptube_db::settings::{self, AppSettings};
use snaptube_engine::toolchain::{self, ToolPaths};

use crate::AppState;

/// Availability and location of the external tools, as returned by
/// `get_tool_status`.
///
/// Mirrors the contract shape `{ytdlp, ffmpeg, uv}` booleans + paths:
/// each boolean says whether that tool was located, and the matching
/// `*Path` field carries its absolute path (`null` when not found).
/// Note that yt-dlp is still usable when `ytdlp` is `false` but `uv`
/// is `true`, via the `uv tool run yt-dlp` fallback (see
/// `snaptube_engine::toolchain::ytdlp_command`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolStatus {
    /// Whether a standalone yt-dlp executable was located.
    pub ytdlp: bool,
    /// Whether an ffmpeg executable was located.
    pub ffmpeg: bool,
    /// Whether a `uv` executable was located (yt-dlp fallback provider).
    pub uv: bool,
    /// Absolute path of yt-dlp, when found.
    pub ytdlp_path: Option<String>,
    /// Absolute path of ffmpeg, when found.
    pub ffmpeg_path: Option<String>,
    /// Absolute path of `uv`, when found.
    pub uv_path: Option<String>,
}

/// Build a [`ToolStatus`] from located tool paths (pure, for testing).
fn tool_status_from_paths(paths: &ToolPaths) -> ToolStatus {
    fn path_string(path: &Option<PathBuf>) -> Option<String> {
        path.as_ref().map(|p| p.to_string_lossy().into_owned())
    }
    ToolStatus {
        ytdlp: paths.ytdlp.is_some(),
        ffmpeg: paths.ffmpeg.is_some(),
        uv: paths.uv.is_some(),
        ytdlp_path: path_string(&paths.ytdlp),
        ffmpeg_path: path_string(&paths.ffmpeg),
        uv_path: path_string(&paths.uv),
    }
}

/// Normalise settings coming from the frontend before they are saved,
/// mirroring the constraints the Kotlin settings UI enforces:
///
/// - `concurrent_limit` is clamped to `1..=5` (the range of the Kotlin
///   "Max Concurrent Downloads" slider);
/// - an empty / whitespace-only `download_dir` falls back to the
///   default download directory instead of persisting a useless path;
/// - a blank `cookies_path` becomes `None` (the Kotlin app stores this
///   as an empty string; the Rust model uses `Option`).
fn normalize_settings(mut settings: AppSettings) -> AppSettings {
    settings.concurrent_limit = settings.concurrent_limit.clamp(1, 5);
    if settings.download_dir.trim().is_empty() {
        settings.download_dir = AppSettings::default().download_dir;
    }
    if let Some(cookies_path) = &settings.cookies_path {
        if cookies_path.trim().is_empty() {
            settings.cookies_path = None;
        }
    }
    settings
}

/// `get_settings()` — the current persisted settings.
///
/// Reloads from the database (like Kotlin `loadSettings`) so the
/// frontend always sees the stored values, and refreshes the cached
/// copy in [`crate::AppState`] to match.
#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    let loaded = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        settings::load_settings(&conn).map_err(|e| e.to_string())?
    };
    if let Ok(mut cached) = state.settings.lock() {
        *cached = loaded.clone();
    }
    Ok(loaded)
}

/// `save_settings(settings)` — persist new settings.
///
/// Saves through `snaptube_db::settings::save_settings` (Kotlin
/// `saveSettings`) after [`normalize_settings`], then updates the
/// cached copy in [`crate::AppState`] so the rest of the app (download
/// manager settings snapshot, clipboard monitor, …) sees the change.
/// Returns the settings as stored, so the frontend can reflect any
/// normalisation (e.g. the clamped concurrency limit).
#[tauri::command]
pub async fn save_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    let settings = normalize_settings(settings);
    {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        settings::save_settings(&conn, &settings).map_err(|e| e.to_string())?;
    }
    if let Ok(mut cached) = state.settings.lock() {
        *cached = settings.clone();
    }
    Ok(settings)
}

/// `get_tool_status()` — availability and paths of yt-dlp / ffmpeg / uv.
///
/// Re-scans the machine with `snaptube_engine::toolchain::locate`
/// (the Kotlin `inspectToolchain` also probes on demand rather than
/// caching), so tools installed after startup are picked up. The scan
/// touches the filesystem, so it runs in `spawn_blocking`.
#[tauri::command]
pub async fn get_tool_status() -> Result<ToolStatus, String> {
    let paths = tauri::async_runtime::spawn_blocking(toolchain::locate)
        .await
        .map_err(|e| e.to_string())?;
    Ok(tool_status_from_paths(&paths))
}

/// `pick_download_dir()` — native folder picker for the download path.
///
/// Ports the Kotlin "Browse" button (`JFileChooser` with
/// `DIRECTORIES_ONLY`, seeded with the current download directory).
/// The dialog's blocking pick runs in `spawn_blocking`, as
/// `blocking_pick_folder` must not be called on the main thread.
///
/// Returns the picked directory as a string, or `None` when the user
/// cancels the dialog (the frontend then keeps the current setting).
#[tauri::command]
pub async fn pick_download_dir(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let start_dir = state
        .settings
        .lock()
        .map(|cached| cached.download_dir.clone())
        .unwrap_or_else(|_| AppSettings::default().download_dir);

    let picked = tauri::async_runtime::spawn_blocking(move || {
        let mut builder = app.dialog().file().set_title("Choose download folder");
        if !start_dir.trim().is_empty() {
            builder = builder.set_directory(PathBuf::from(&start_dir));
        }
        builder.blocking_pick_folder()
    })
    .await
    .map_err(|e| e.to_string())?;

    match picked {
        None => Ok(None),
        Some(file_path) => match file_path.into_path() {
            Ok(path) => Ok(Some(path.to_string_lossy().into_owned())),
            Err(_) => Err("picked folder is not a local filesystem path".to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_status_reports_all_missing() {
        let status = tool_status_from_paths(&ToolPaths::default());
        assert!(!status.ytdlp);
        assert!(!status.ffmpeg);
        assert!(!status.uv);
        assert_eq!(status.ytdlp_path, None);
        assert_eq!(status.ffmpeg_path, None);
        assert_eq!(status.uv_path, None);
    }

    #[test]
    fn tool_status_reports_found_paths() {
        let paths = ToolPaths {
            ytdlp: Some(PathBuf::from("/usr/local/bin/yt-dlp")),
            ffmpeg: None,
            uv: Some(PathBuf::from("/home/u/.local/bin/uv")),
        };
        let status = tool_status_from_paths(&paths);
        assert!(status.ytdlp);
        assert!(!status.ffmpeg);
        assert!(status.uv);
        assert_eq!(
            status.ytdlp_path,
            Some("/usr/local/bin/yt-dlp".to_string())
        );
        assert_eq!(status.ffmpeg_path, None);
        assert_eq!(status.uv_path, Some("/home/u/.local/bin/uv".to_string()));
    }

    #[test]
    fn tool_status_serializes_camel_case() {
        let status = tool_status_from_paths(&ToolPaths::default());
        let json = serde_json::to_value(&status).expect("serialize tool status");
        assert_eq!(json["ytdlp"], false);
        assert_eq!(json["ffmpeg"], false);
        assert_eq!(json["uv"], false);
        assert!(json.get("ytdlpPath").is_some());
        assert!(json.get("ffmpegPath").is_some());
        assert!(json.get("uvPath").is_some());
        assert!(json.get("ytdlp_path").is_none());
    }

    #[test]
    fn normalize_clamps_concurrent_limit_to_kotlin_range() {
        let high = normalize_settings(AppSettings {
            concurrent_limit: 99,
            ..AppSettings::default()
        });
        assert_eq!(high.concurrent_limit, 5);

        let low = normalize_settings(AppSettings {
            concurrent_limit: 0,
            ..AppSettings::default()
        });
        assert_eq!(low.concurrent_limit, 1);

        let inside = normalize_settings(AppSettings {
            concurrent_limit: 3,
            ..AppSettings::default()
        });
        assert_eq!(inside.concurrent_limit, 3);
    }

    #[test]
    fn normalize_replaces_blank_download_dir_with_default() {
        let settings = normalize_settings(AppSettings {
            download_dir: "   ".to_string(),
            ..AppSettings::default()
        });
        assert_eq!(settings.download_dir, AppSettings::default().download_dir);
        assert!(!settings.download_dir.trim().is_empty());
    }

    #[test]
    fn normalize_keeps_explicit_download_dir() {
        let settings = normalize_settings(AppSettings {
            download_dir: "/data/media".to_string(),
            ..AppSettings::default()
        });
        assert_eq!(settings.download_dir, "/data/media");
    }

    #[test]
    fn normalize_turns_blank_cookies_path_into_none() {
        let blank = normalize_settings(AppSettings {
            cookies_path: Some("  ".to_string()),
            ..AppSettings::default()
        });
        assert_eq!(blank.cookies_path, None);

        let kept = normalize_settings(AppSettings {
            cookies_path: Some("/home/u/cookies.txt".to_string()),
            ..AppSettings::default()
        });
        assert_eq!(kept.cookies_path, Some("/home/u/cookies.txt".to_string()));
    }

    #[test]
    fn normalize_preserves_other_fields() {
        let input = AppSettings {
            theme: "Light".to_string(),
            download_dir: "/data/media".to_string(),
            concurrent_limit: 4,
            mp3_bitrate: 320,
            clipboard_monitor: false,
            cookies_path: None,
            language: "Bangla".to_string(),
        };
        assert_eq!(normalize_settings(input.clone()), input);
    }
}
