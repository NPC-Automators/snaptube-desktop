#![forbid(unsafe_code)]
//! Snaptube Desktop — Tauri 2 application entry point.
//!
//! Port of the Kotlin `main()` in `Main.kt`: there, startup parsed a
//! `snaptube://` deep link from the process arguments, forwarded it to
//! an already-running instance when one answered on the bridge port
//! (exiting instead of opening a second window), created the
//! `YtDlpService` + `DownloadManager`, started the
//! `BrowserBridgeServer` on port 17420, and opened the main window.
//!
//! The Rust wiring mirrors that shape with Tauri idioms:
//!
//! - the single-instance plugin replaces the Kotlin
//!   forward-to-running-instance check: a second launch focuses the
//!   existing window and hands it any `snaptube://` argument instead
//!   of starting over;
//! - [`Builder::setup`] opens the SQLite database (`snaptube.db`) in
//!   the app data directory, loads the persisted settings, locates
//!   the external tools (yt-dlp / ffmpeg / uv), builds the engine's
//!   `DownloadManager` on the same database file, and registers the
//!   resulting [`AppState`] with Tauri;
//! - the extension bridge server (`snaptube_engine::bridge`) is
//!   spawned in the background on 127.0.0.1:17420, so the shipped
//!   browser extension keeps working unchanged;
//! - every `EngineEvent` the manager broadcasts is forwarded to the
//!   frontend as the Tauri event `"download-event"`;
//! - deep links (plugin `on_open_url`, cold-start `get_current`, and
//!   second-instance arguments) are parsed by the engine, forwarded
//!   to the frontend as the `"deep-link"` event, and — for
//!   `snaptube://download?…` — auto-enqueued, exactly as `Main.kt`
//!   queued its initial deep link via `enqueueQuickUrl`.

pub mod commands_bridge;
pub mod commands_download;
pub mod commands_library;
pub mod commands_player;
pub mod commands_search;
pub mod commands_settings;
pub mod commands_subs;
pub mod commands_vault;
pub mod state;

pub use state::AppState;

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{Emitter, Manager};
use tauri_plugin_deep_link::DeepLinkExt;
use tokio::sync::broadcast::error::RecvError;

use snaptube_core::detect::detect_platform;
use snaptube_core::filename::sanitize_filename;
use snaptube_core::model::{DownloadJob, DownloadStatus};
use snaptube_core::presets::PresetKind;
use snaptube_core::text::human_title_from_url;
use snaptube_engine::bridge::{serve_bridge, BridgeState};
use snaptube_engine::bridge_model::DEFAULT_BRIDGE_PORT;
use snaptube_engine::deeplink::{parse_deep_link, DeepLinkAction};
use snaptube_engine::manager::DownloadManager;
use snaptube_engine::toolchain;

/// Database file name inside the app data directory (the Kotlin app
/// kept its SQLite database in its app-data folder as well).
const DB_FILE_NAME: &str = "snaptube.db";

/// Tauri event name deep links are forwarded to the frontend under
/// (the contract's `"deep-link"` event; `js/api.js` subscribes to
/// exactly this name).
const DEEP_LINK_EVENT: &str = "deep-link";

// ---------------------------------------------------------------------------
// Deep-link payload + handling
// ---------------------------------------------------------------------------

/// Payload of the `"deep-link"` Tauri event.
///
/// The frontend shell (`js/main.js`) switches on `action` (falling
/// back to `type`): `"download"` routes to the Play/queue tab, every
/// other action routes to Download/Search — matching how `Main.kt`
/// handled its initial deep link. `raw` is the link exactly as it
/// arrived, for listeners that want to re-parse it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DeepLinkPayload {
    /// `"open"`, `"download"` or `"share"` (the engine's actions).
    action: String,
    /// The normalised target URL of the link (empty when the link
    /// carried no usable target).
    url: String,
    /// The requested preset for a download link, when present.
    preset: Option<String>,
    /// The deep link exactly as received.
    raw: String,
}

/// Bring the main window forward: show it, un-minimise it and focus
/// it. The Rust equivalent of `Main.kt`'s `focusAppWindow` (which
/// de-iconified the AWT window and brought it to front), used by the
/// single-instance callback and by deep-link handling.
fn focus_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Parse the preset name of a deep link the same lenient way the
/// download commands parse theirs (contract camelCase names plus the
/// Kotlin quick-preset spellings). Deep links never fail on an
/// unknown preset: the Kotlin router defaulted to its quick preset,
/// so anything unrecognised falls back to `High720`.
fn parse_deep_link_preset(raw: Option<&str>) -> PresetKind {
    let key: String = raw
        .unwrap_or_default()
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| !matches!(c, '-' | '_' | ' '))
        .collect();
    match key.as_str() {
        "fastaudio" | "quickm4a" | "m4a" | "audio" => PresetKind::FastAudio,
        "classicmp3" | "mp3" | "quickmp3" => PresetKind::ClassicMp3,
        "fast360" | "360p" | "quick360p" => PresetKind::Fast360,
        "best" | "bestvideo" | "bestquality" | "1080p" | "fhd" => PresetKind::Best,
        // "", "high720", "720p", "quick720p" and anything unknown.
        _ => PresetKind::High720,
    }
}

/// Expected final extension for a preset, used to build the job's
/// `output_path`; the engine keeps the stem and lets yt-dlp pick the
/// real extension on merge/convert.
fn extension_for(preset: PresetKind) -> &'static str {
    match preset {
        PresetKind::FastAudio => "m4a",
        PresetKind::ClassicMp3 => "mp3",
        PresetKind::Fast360 | PresetKind::High720 | PresetKind::Best => "mp4",
    }
}

/// Monotonic tie-breaker so two deep-link enqueues of the same URL
/// inside the same second still get distinct job ids.
static DEEP_LINK_ID_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Build and enqueue the download a `snaptube://download?…` link
/// asked for, mirroring `Main.kt`'s `enqueueQuickUrl` call: no
/// extraction round-trip, the title is derived from the URL and the
/// output path is `<download_dir>/<title>.<ext>` from the current
/// settings. Failures are logged, never fatal — the link has already
/// been forwarded to the frontend either way.
fn enqueue_deep_link_download(app: &tauri::AppHandle, url: &str, preset: Option<&str>) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let preset = parse_deep_link_preset(preset);
    let title = human_title_from_url(url);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let download_dir = match state.settings_snapshot() {
        Ok(settings) => settings.download_dir,
        Err(err) => {
            eprintln!("[snaptube] deep-link download skipped: {err}");
            return;
        }
    };
    let file_name = format!("{}.{}", sanitize_filename(&title), extension_for(preset));
    let output_path = if download_dir.trim().is_empty() {
        file_name
    } else {
        PathBuf::from(&download_dir)
            .join(file_name)
            .to_string_lossy()
            .into_owned()
    };

    let counter = DEEP_LINK_ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut hasher = DefaultHasher::new();
    url.hash(&mut hasher);
    now.hash(&mut hasher);
    counter.hash(&mut hasher);

    let job = DownloadJob {
        id: format!("dl_{:016x}", hasher.finish()),
        url: url.to_string(),
        title,
        platform: detect_platform(url),
        format_id: None,
        preset,
        output_path,
        status: DownloadStatus::Queued,
        progress: 0.0,
        speed_bps: None,
        eta_secs: None,
        filesize: None,
        downloaded: 0,
        error: None,
        created_at: now,
        updated_at: now,
    };
    if let Err(err) = state.manager.enqueue(job) {
        eprintln!("[snaptube] deep-link download failed to enqueue: {err}");
    }
}

/// Handle one incoming `snaptube://…` link (or a raw URL argument
/// forwarded by a second instance): focus the window, auto-enqueue
/// `Download` actions, and forward the link to the frontend as the
/// `"deep-link"` event. Unparseable links are still forwarded (with
/// action `"open"` and the raw string as the URL) so the frontend
/// can route them, mirroring the Kotlin router's share/open fallback
/// for unknown hosts.
fn handle_deep_link(app: &tauri::AppHandle, raw: &str) {
    let raw = raw.trim();
    if raw.is_empty() {
        return;
    }
    focus_main_window(app);

    let payload = match parse_deep_link(raw) {
        Ok(DeepLinkAction::Download { url, preset }) => {
            enqueue_deep_link_download(app, &url, preset.as_deref());
            DeepLinkPayload {
                action: "download".to_string(),
                url,
                preset,
                raw: raw.to_string(),
            }
        }
        Ok(DeepLinkAction::OpenUrl(url)) => DeepLinkPayload {
            action: "open".to_string(),
            url,
            preset: None,
            raw: raw.to_string(),
        },
        Ok(DeepLinkAction::Share(url)) => DeepLinkPayload {
            action: "share".to_string(),
            url,
            preset: None,
            raw: raw.to_string(),
        },
        Err(err) => {
            eprintln!("[snaptube] ignoring malformed deep link {raw:?}: {err}");
            DeepLinkPayload {
                action: "open".to_string(),
                url: raw.to_string(),
                preset: None,
                raw: raw.to_string(),
            }
        }
    };
    let _ = app.emit(DEEP_LINK_EVENT, payload);
}

// ---------------------------------------------------------------------------
// Application entry point
// ---------------------------------------------------------------------------

/// Build and run the Tauri application. Called by `main.rs` (and by
/// the mobile entry point on Android/iOS builds).
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Single instance FIRST (the plugin requires it): a second
        // launch hands its arguments — typically a `snaptube://`
        // link — to the running instance and focuses its window,
        // replacing the Kotlin `tryForwardToRunningInstance` exit.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            focus_main_window(app);
            for arg in &args {
                if arg.trim_start().to_lowercase().starts_with("snaptube://") {
                    handle_deep_link(app, arg);
                }
            }
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let handle = app.handle().clone();

            // --- Database, settings, tools, manager -------------------
            //
            // The database lives in the app data directory as
            // `snaptube.db`; `open_db` creates the directory, applies
            // the WAL pragmas and migrates the schema. The manager
            // opens its own connection on the same file (WAL allows
            // the concurrent readers/writers), exactly as its
            // constructor contract specifies.
            let app_data_dir = app.path().app_data_dir()?;
            let db_path = app_data_dir.join(DB_FILE_NAME);

            let tools = toolchain::locate();
            let conn = snaptube_db::conn::open_db(&db_path)?;
            let settings = snaptube_db::settings::load_settings(&conn).unwrap_or_default();
            let manager = Arc::new(DownloadManager::new(
                &db_path,
                tools.clone(),
                settings.clone(),
            )?);

            app.manage(AppState::new(
                conn,
                tools.clone(),
                manager.clone(),
                settings,
            ));

            // --- Engine event forwarding ------------------------------
            //
            // Every EngineEvent the manager broadcasts is re-emitted
            // to the frontend under the event's own name
            // ("download-event"). A lagging receiver just skips the
            // events it missed (the frontend re-lists on
            // QueueChanged); a closed channel ends the task.
            {
                let mut events = manager.events();
                let handle = handle.clone();
                tauri::async_runtime::spawn(async move {
                    loop {
                        match events.recv().await {
                            Ok(event) => {
                                let _ = handle.emit(event.event_name(), event);
                            }
                            Err(RecvError::Lagged(_)) => continue,
                            Err(RecvError::Closed) => break,
                        }
                    }
                });
            }

            // --- Browser-extension bridge server ----------------------
            //
            // Served in the background on 127.0.0.1:17420 (the port
            // the shipped extension probes first). A bind failure —
            // e.g. another copy already serving — is logged and the
            // app keeps running, as in Kotlin where a failed
            // `bridgeServer.start()` left the port at -1 ("Inactive").
            {
                let bridge_state = BridgeState::new(manager, tools);
                tauri::async_runtime::spawn(async move {
                    if let Err(err) = serve_bridge(bridge_state, DEFAULT_BRIDGE_PORT).await {
                        eprintln!(
                            "[snaptube] bridge server on port {DEFAULT_BRIDGE_PORT} stopped: {err}"
                        );
                    }
                });
            }

            // --- Deep links -------------------------------------------
            //
            // Register the `snaptube` scheme at runtime (needed for
            // unpackaged/desktop-dev runs; packaged builds register
            // it via the installer), subscribe to links opened while
            // running, and replay any link the app was cold-launched
            // with (the Kotlin `initialDeepLink`).
            #[cfg(desktop)]
            {
                let _ = app.deep_link().register_all();
            }
            app.deep_link().on_open_url(move |event| {
                for url in event.urls() {
                    handle_deep_link(&handle, url.as_str());
                }
            });
            if let Ok(Some(urls)) = app.deep_link().get_current() {
                for url in &urls {
                    handle_deep_link(app.handle(), url.as_str());
                }
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // Search / discovery (commands_search)
            commands_search::search_videos,
            commands_search::get_suggestions,
            commands_search::category_feed,
            commands_search::music_shelves,
            commands_search::music_shelf_items,
            commands_search::extract_info,
            commands_search::detect_input,
            // Download queue (commands_download)
            commands_download::enqueue_download,
            commands_download::pause_download,
            commands_download::resume_download,
            commands_download::cancel_download,
            commands_download::retry_download,
            commands_download::list_downloads,
            commands_download::clear_finished_downloads,
            // Library (commands_library)
            commands_library::list_library,
            commands_library::remove_library_entry,
            commands_library::toggle_favorite,
            commands_library::mark_played,
            // Player (commands_player)
            commands_player::play_file,
            commands_player::open_file_location,
            // Settings (commands_settings)
            commands_settings::get_settings,
            commands_settings::save_settings,
            commands_settings::pick_download_dir,
            commands_settings::get_tool_status,
            // Vault / trash / cleaner (commands_vault)
            commands_vault::vault_status,
            commands_vault::set_vault_pin,
            commands_vault::verify_vault_pin,
            commands_vault::list_vault,
            commands_vault::move_to_vault,
            commands_vault::restore_from_vault,
            commands_vault::list_trash,
            commands_vault::restore_trash,
            commands_vault::empty_trash,
            commands_vault::scan_cleaner,
            commands_vault::run_cleaner,
            // Subscriptions / bookmarks / search history (commands_subs)
            commands_subs::list_subscriptions,
            commands_subs::add_subscription,
            commands_subs::remove_subscription,
            commands_subs::check_subscriptions,
            commands_subs::list_bookmarks,
            commands_subs::add_bookmark,
            commands_subs::remove_bookmark,
            commands_subs::recent_searches,
            commands_subs::record_search,
            commands_subs::clear_search_history,
            // Browser-extension bridge (commands_bridge)
            commands_bridge::bridge_status,
            commands_bridge::install_extension,
            commands_bridge::supported_browsers,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Snaptube Desktop");
}
