//! DTOs for the browser-extension bridge server.
//!
//! Port of the `@Serializable` request/response types in the Kotlin
//! `engine/BrowserBridgeServer.kt`, with field names taken from the
//! payloads the JS extension actually sends (`extension/src/shared/
//! bridge-client.js`, plus its call sites in `popup.js` /
//! `background.js`). The extension must keep working unchanged, so
//! every type here serializes with camelCase field names exactly as
//! on the wire:
//!
//! - `GET  /api/health`        → [`BridgeHealth`] (client checks `ok`)
//! - `POST /api/share`         → [`ShareRequest`]
//! - `POST /api/extract`       → [`ExtractRequest`] (`{url, title, cookiesText}`)
//! - `POST /api/download`      → [`BridgeDownloadRequest`]
//! - `POST /api/play`          → [`PlayRequest`] (`{url, title, audioOnly}`)
//! - `GET  /api/tasks`         → [`BridgeQueueResponse`] of [`BridgeQueueItem`]
//! - `POST /api/tasks/action`  → [`TaskActionRequest`] (`{taskId, action}`)
//! - `POST /api/cookies`       → [`CookiesRequest`] (`{cookiesText, setAsDefault}`)
//! - `POST /api/focus`         → empty body, [`BridgeActionResponse`] reply
//!
//! Requests are lenient, mirroring the Kotlin server's
//! `ignoreUnknownKeys` / defaulted fields: missing optional fields
//! deserialize to `None` / `false` (or the Kotlin default where one
//! exists, e.g. `setAsDefault = true`) instead of failing, and unknown
//! fields sent by newer extension builds are ignored.

use serde::{Deserialize, Serialize};

use snaptube_core::{DownloadJob, DownloadStatus};

/// Default bridge port; the extension probes this port (and the next
/// few) in `findActiveBridgePort`.
pub const DEFAULT_BRIDGE_PORT: u16 = 17420;

/// App name reported by `/api/health`, matching Kotlin `AppInfo.NAME`.
pub const BRIDGE_APP_NAME: &str = "SnaptubeDesktop";

fn default_true() -> bool {
    true
}

// ---------------------------------------------------------------------------
// Health
// ---------------------------------------------------------------------------

/// Response of `GET /api/health`.
///
/// The contract shape is exactly `{ok, app, version}`: the extension
/// only checks `health.ok` before using a port (see
/// `findActiveBridgePort` in `bridge-client.js`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeHealth {
    pub ok: bool,
    pub app: String,
    pub version: String,
}

impl BridgeHealth {
    /// A healthy response for this build of the engine crate.
    pub fn new() -> Self {
        Self {
            ok: true,
            app: BRIDGE_APP_NAME.to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }
}

impl Default for BridgeHealth {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Requests
// ---------------------------------------------------------------------------

/// Body of `POST /api/share`.
///
/// Contract fields are `url` and `title`; the remaining fields are the
/// extra keys the extension sends alongside them (`mode`,
/// `privateToVault`, `referer`, `cookiesText` — see `shareToDesktop`
/// and its deep-link fallback in `bridge-client.js`, and the Kotlin
/// `BridgeShareRequest`). `mode` is `"sheet"` by default on the Kotlin
/// side; the recognised quick modes are `"play"`, `"play_audio"`,
/// `"quick_mp3"`, `"quick_m4a"`, `"quick_360p"`, `"quick_720p"`,
/// `"quick_1080p"`, `"best_video"` and `"direct"`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareRequest {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub private_to_vault: bool,
    #[serde(default)]
    pub custom_dir: Option<String>,
    #[serde(default)]
    pub referer: Option<String>,
    #[serde(default)]
    pub cookies_text: Option<String>,
}

/// Body of `POST /api/extract`, sent by `extractFormatsViaDesktop` as
/// exactly `{ url, title, cookiesText }`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractRequest {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub cookies_text: Option<String>,
}

/// Body of `POST /api/download`.
///
/// Contract fields are `url`, `preset` and `format_id`. The extension
/// sends three shapes (see `downloadViaDesktop` call sites in
/// `popup.js`):
///
/// 1. Quick download: `{url, title, preset, privateToVault, referer,
///    cookiesText}` where `preset` is a Kotlin preset label such as
///    `"720p"` (the deep-link fallback default), `"direct"` or
///    `"classic_mp3"`.
/// 2. Format-sheet download: `{media, format, customTitle,
///    subtitleLang, privateToVault, referer, cookiesText}` — no `url`.
/// 3. Playlist download: `{playlistItems, format, privateToVault,
///    referer, cookiesText}` — again no `url`.
///
/// `media`, `format` and `playlistItems` are the Kotlin
/// `ExtractedMediaInfo` / `FormatOption` / `MediaItem` JSON objects;
/// they are carried as opaque [`serde_json::Value`]s here because the
/// Rust core types (`ExtractResult`, `MediaFormat`, `MediaItem`) are
/// yt-dlp-shaped and do not match those wire objects field-for-field.
/// `url` therefore defaults to empty, as in the Kotlin request type.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeDownloadRequest {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub preset: Option<String>,
    #[serde(default)]
    pub format_id: Option<String>,
    #[serde(default)]
    pub media: Option<serde_json::Value>,
    #[serde(default)]
    pub format: Option<serde_json::Value>,
    #[serde(default)]
    pub playlist_items: Vec<serde_json::Value>,
    #[serde(default)]
    pub custom_title: Option<String>,
    #[serde(default)]
    pub subtitle_lang: Option<String>,
    #[serde(default)]
    pub custom_dir: Option<String>,
    #[serde(default)]
    pub private_to_vault: bool,
    #[serde(default)]
    pub referer: Option<String>,
    #[serde(default)]
    pub cookies_text: Option<String>,
}

/// Body of `POST /api/play`, sent by `playInDesktop` as
/// `{url, title, audioOnly}`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayRequest {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub audio_only: bool,
}

/// Body of `POST /api/cookies`, sent by `syncCookiesToDesktop` as
/// `{cookiesText, setAsDefault}`. `setAsDefault` defaults to `true`,
/// matching the Kotlin `BridgeCookiesRequest`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CookiesRequest {
    #[serde(default)]
    pub cookies_text: String,
    #[serde(default = "default_true")]
    pub set_as_default: bool,
}

impl Default for CookiesRequest {
    fn default() -> Self {
        Self {
            cookies_text: String::new(),
            set_as_default: true,
        }
    }
}

/// Body of `POST /api/tasks/action`, sent by `performTaskAction` as
/// `{taskId, action}`. Recognised actions on the Kotlin side are
/// `"pause"`, `"resume"`, `"trash"`, `"play"` and `"open_folder"`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskActionRequest {
    #[serde(default)]
    pub task_id: String,
    #[serde(default)]
    pub action: String,
}

// ---------------------------------------------------------------------------
// Responses
// ---------------------------------------------------------------------------

/// One queue entry in `GET /api/tasks` / `GET /queue` replies: the
/// compact projection of a [`DownloadJob`] the extension renders.
/// `status` uses the core lowercase status names (`"queued"`,
/// `"running"`, …) and `progress` is a percentage (0–100).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeQueueItem {
    pub id: String,
    pub title: String,
    pub status: DownloadStatus,
    pub progress: f64,
}

impl From<&DownloadJob> for BridgeQueueItem {
    fn from(job: &DownloadJob) -> Self {
        Self {
            id: job.id.clone(),
            title: job.title.clone(),
            status: job.status,
            progress: job.progress,
        }
    }
}

impl From<DownloadJob> for BridgeQueueItem {
    fn from(job: DownloadJob) -> Self {
        Self::from(&job)
    }
}

/// Response of `GET /api/tasks`: Kotlin `BridgeTasksResponse`
/// (`{ok, activeCount, tasks}`), with tasks projected to
/// [`BridgeQueueItem`]. The Kotlin server caps the list at 50 tasks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeQueueResponse {
    pub ok: bool,
    pub active_count: usize,
    pub tasks: Vec<BridgeQueueItem>,
}

impl BridgeQueueResponse {
    /// Build a response from queue items, counting the ones still in
    /// flight (`Queued` / `Running`) as active.
    pub fn new(tasks: Vec<BridgeQueueItem>) -> Self {
        let active_count = tasks
            .iter()
            .filter(|item| {
                matches!(
                    item.status,
                    DownloadStatus::Queued | DownloadStatus::Running
                )
            })
            .count();
        Self {
            ok: true,
            active_count,
            tasks,
        }
    }
}

/// Generic success reply for the POST endpoints, mirroring the Kotlin
/// `BridgeActionResponse`: fields the handler does not set keep their
/// Kotlin defaults (empty string / `null` / `0`) and are still
/// serialized, as the Kotlin server used `encodeDefaults = true`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeActionResponse {
    pub ok: bool,
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub task: Option<BridgeQueueItem>,
    #[serde(default)]
    pub tasks_queued: usize,
    #[serde(default)]
    pub path: String,
}

impl BridgeActionResponse {
    /// A successful reply for `action` with a human-readable message.
    pub fn ok(action: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            ok: true,
            action: action.into(),
            message: message.into(),
            ..Self::default()
        }
    }
}

/// Error reply, mirroring the Kotlin `BridgeErrorResponse`
/// (`{ok: false, error}`); the extension surfaces `error` to the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeErrorResponse {
    pub ok: bool,
    pub error: String,
}

impl BridgeErrorResponse {
    pub fn new(error: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: error.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use snaptube_core::{Platform, PresetKind};

    fn sample_job() -> DownloadJob {
        DownloadJob {
            id: "job-1".to_string(),
            url: "https://www.youtube.com/watch?v=abc123".to_string(),
            title: "Sample Video".to_string(),
            platform: Platform::YouTube,
            format_id: Some("22".to_string()),
            preset: PresetKind::High720,
            output_path: "/downloads/Sample Video.mp4".to_string(),
            status: DownloadStatus::Running,
            progress: 42.5,
            speed_bps: Some(1_048_576),
            eta_secs: Some(30),
            filesize: Some(10_485_760),
            downloaded: 4_456_448,
            error: None,
            created_at: 1_700_000_000,
            updated_at: 1_700_000_000,
        }
    }

    #[test]
    fn health_serializes_contract_shape() {
        let health = BridgeHealth {
            ok: true,
            app: "SnaptubeDesktop".to_string(),
            version: "1.0.0".to_string(),
        };
        let json = serde_json::to_value(&health).unwrap();
        assert_eq!(json["ok"], true);
        assert_eq!(json["app"], "SnaptubeDesktop");
        assert_eq!(json["version"], "1.0.0");
        let back: BridgeHealth = serde_json::from_value(json).unwrap();
        assert_eq!(back, health);
    }

    #[test]
    fn health_new_is_ok_and_names_the_app() {
        let health = BridgeHealth::new();
        assert!(health.ok);
        assert_eq!(health.app, BRIDGE_APP_NAME);
        assert_eq!(health.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(BridgeHealth::default(), health);
    }

    #[test]
    fn default_bridge_port_matches_extension() {
        assert_eq!(DEFAULT_BRIDGE_PORT, 17420);
    }

    #[test]
    fn share_request_parses_full_extension_payload() {
        // Shape sent by shareToDesktop call sites (popup/background).
        let req: ShareRequest = serde_json::from_str(
            r##"{
                "url": "https://www.youtube.com/watch?v=abc123",
                "title": "Some Title",
                "mode": "sheet",
                "privateToVault": true,
                "referer": "https://www.youtube.com/",
                "cookiesText": "# Netscape HTTP Cookie File"
            }"##,
        )
        .unwrap();
        assert_eq!(req.url, "https://www.youtube.com/watch?v=abc123");
        assert_eq!(req.title.as_deref(), Some("Some Title"));
        assert_eq!(req.mode.as_deref(), Some("sheet"));
        assert!(req.private_to_vault);
        assert_eq!(req.referer.as_deref(), Some("https://www.youtube.com/"));
        assert_eq!(
            req.cookies_text.as_deref(),
            Some("# Netscape HTTP Cookie File")
        );
        assert_eq!(req.custom_dir, None);
    }

    #[test]
    fn share_request_parses_minimal_payload_and_ignores_unknown_keys() {
        let req: ShareRequest =
            serde_json::from_str(r#"{"url":"https://vimeo.com/1","futureField":3}"#).unwrap();
        assert_eq!(req.url, "https://vimeo.com/1");
        assert_eq!(req.title, None);
        assert_eq!(req.mode, None);
        assert!(!req.private_to_vault);
    }

    #[test]
    fn extract_request_uses_exact_js_field_names() {
        // extractFormatsViaDesktop sends { url, title, cookiesText }.
        let req: ExtractRequest = serde_json::from_str(
            r#"{"url":"https://youtu.be/abc123","title":"T","cookiesText":"cookies"}"#,
        )
        .unwrap();
        assert_eq!(req.url, "https://youtu.be/abc123");
        assert_eq!(req.title.as_deref(), Some("T"));
        assert_eq!(req.cookies_text.as_deref(), Some("cookies"));
        let json = serde_json::to_value(&req).unwrap();
        assert_eq!(json["cookiesText"], "cookies");
    }

    #[test]
    fn download_request_parses_quick_payload() {
        let req: BridgeDownloadRequest = serde_json::from_str(
            r#"{
                "url": "https://www.youtube.com/watch?v=abc123",
                "title": "Some Title",
                "preset": "720p",
                "privateToVault": false,
                "referer": "",
                "cookiesText": ""
            }"#,
        )
        .unwrap();
        assert_eq!(req.url, "https://www.youtube.com/watch?v=abc123");
        assert_eq!(req.title.as_deref(), Some("Some Title"));
        assert_eq!(req.preset.as_deref(), Some("720p"));
        assert_eq!(req.format_id, None);
        assert!(req.playlist_items.is_empty());
        assert_eq!(req.media, None);
        assert_eq!(req.format, None);
    }

    #[test]
    fn download_request_parses_format_sheet_payload_without_url() {
        // Format-sheet shape: {media, format, customTitle, subtitleLang, ...}.
        let req: BridgeDownloadRequest = serde_json::from_str(
            r#"{
                "media": {"id": "abc123", "title": "Some Title"},
                "format": {"formatId": "22", "title": "720p"},
                "customTitle": "My Name",
                "subtitleLang": "en",
                "privateToVault": true,
                "referer": "https://www.youtube.com/",
                "cookiesText": "cookies"
            }"#,
        )
        .unwrap();
        assert_eq!(req.url, "");
        assert_eq!(req.custom_title.as_deref(), Some("My Name"));
        assert_eq!(req.subtitle_lang.as_deref(), Some("en"));
        assert!(req.private_to_vault);
        assert_eq!(req.media.unwrap()["id"], "abc123");
        assert_eq!(req.format.unwrap()["formatId"], "22");
    }

    #[test]
    fn download_request_parses_playlist_payload() {
        let req: BridgeDownloadRequest = serde_json::from_str(
            r#"{
                "playlistItems": [{"id": "a"}, {"id": "b"}],
                "format": {"formatId": "140"},
                "privateToVault": false,
                "referer": "",
                "cookiesText": ""
            }"#,
        )
        .unwrap();
        assert_eq!(req.playlist_items.len(), 2);
        assert_eq!(req.playlist_items[0]["id"], "a");
        assert!(req.format.is_some());
    }

    #[test]
    fn download_request_serializes_camel_case() {
        let req = BridgeDownloadRequest {
            url: "https://example.com/v".to_string(),
            preset: Some("classic_mp3".to_string()),
            format_id: Some("140".to_string()),
            ..BridgeDownloadRequest::default()
        };
        let json = serde_json::to_value(&req).unwrap();
        assert_eq!(json["preset"], "classic_mp3");
        assert_eq!(json["formatId"], "140");
        assert_eq!(json["privateToVault"], false);
        assert_eq!(json["playlistItems"], serde_json::json!([]));
    }

    #[test]
    fn play_request_parses_js_payload() {
        let req: PlayRequest = serde_json::from_str(
            r#"{"url":"https://example.com/a.mp3","title":"Song","audioOnly":true}"#,
        )
        .unwrap();
        assert!(req.audio_only);
        let json = serde_json::to_value(&req).unwrap();
        assert_eq!(json["audioOnly"], true);
    }

    #[test]
    fn cookies_request_defaults_set_as_default_to_true() {
        let req: CookiesRequest =
            serde_json::from_str(r#"{"cookiesText":"cookies"}"#).unwrap();
        assert_eq!(req.cookies_text, "cookies");
        assert!(req.set_as_default);
        assert!(CookiesRequest::default().set_as_default);

        let req: CookiesRequest =
            serde_json::from_str(r#"{"cookiesText":"c","setAsDefault":false}"#).unwrap();
        assert!(!req.set_as_default);
    }

    #[test]
    fn task_action_request_uses_camel_case_task_id() {
        let req: TaskActionRequest =
            serde_json::from_str(r#"{"taskId":"job-1","action":"pause"}"#).unwrap();
        assert_eq!(req.task_id, "job-1");
        assert_eq!(req.action, "pause");
        let json = serde_json::to_value(&req).unwrap();
        assert_eq!(json["taskId"], "job-1");
    }

    #[test]
    fn queue_item_projects_download_job() {
        let job = sample_job();
        let item = BridgeQueueItem::from(&job);
        assert_eq!(item.id, "job-1");
        assert_eq!(item.title, "Sample Video");
        assert_eq!(item.status, DownloadStatus::Running);
        assert_eq!(item.progress, 42.5);

        let json = serde_json::to_value(&item).unwrap();
        assert_eq!(json["status"], "running");
        assert_eq!(json["progress"], 42.5);

        let owned = BridgeQueueItem::from(job);
        assert_eq!(owned, item);
    }

    #[test]
    fn queue_response_counts_active_items() {
        let response = BridgeQueueResponse::new(vec![
            BridgeQueueItem {
                id: "1".to_string(),
                title: "A".to_string(),
                status: DownloadStatus::Queued,
                progress: 0.0,
            },
            BridgeQueueItem {
                id: "2".to_string(),
                title: "B".to_string(),
                status: DownloadStatus::Running,
                progress: 10.0,
            },
            BridgeQueueItem {
                id: "3".to_string(),
                title: "C".to_string(),
                status: DownloadStatus::Completed,
                progress: 100.0,
            },
        ]);
        assert!(response.ok);
        assert_eq!(response.active_count, 2);
        let json = serde_json::to_value(&response).unwrap();
        assert_eq!(json["activeCount"], 2);
        assert_eq!(json["tasks"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn action_response_ok_helper_and_defaults() {
        let resp = BridgeActionResponse::ok("download", "Queued 720p");
        assert!(resp.ok);
        assert_eq!(resp.action, "download");
        assert_eq!(resp.message, "Queued 720p");
        assert_eq!(resp.url, "");
        assert_eq!(resp.task, None);
        assert_eq!(resp.tasks_queued, 0);
        let json = serde_json::to_value(&resp).unwrap();
        assert_eq!(json["tasksQueued"], 0);
    }

    #[test]
    fn error_response_is_not_ok() {
        let resp = BridgeErrorResponse::new("Missing url");
        assert!(!resp.ok);
        assert_eq!(
            serde_json::to_string(&resp).unwrap(),
            r#"{"ok":false,"error":"Missing url"}"#
        );
        let back: BridgeErrorResponse =
            serde_json::from_str(r#"{"ok":false,"error":"Task not found"}"#).unwrap();
        assert_eq!(back.error, "Task not found");
    }
}
