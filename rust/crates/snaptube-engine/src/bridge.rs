//! Localhost bridge server for the browser extension.
//!
//! Port of Kotlin `engine/BrowserBridgeServer.kt`, reshaped to the
//! binding contract in `rust/CONTRACT.md`. The existing JS extension
//! (`extension/src/shared/bridge-client.js`) talks to this server
//! unchanged: it probes `GET /api/health` on ports 17420..=17425,
//! then calls `/api/share`, `/api/extract`, `/api/download`,
//! `/api/play`, `/api/focus`, `/api/tasks`, `/api/tasks/action` and
//! `/api/cookies`, always with an `X-Snaptube-Client: browser-extension`
//! header. The contract's canonical routes (`/health`, `/share`,
//! `/extract`, `/download`, `/queue`, `/queue/{id}/pause`,
//! `/queue/{id}/resume`, `DELETE /queue/{id}`) are registered
//! alongside the `/api/…` aliases so both spellings work.
//!
//! Behaviour ported from Kotlin:
//! - binds 127.0.0.1 only (never a routable interface);
//! - requests whose `Origin` is present but is not a browser-extension
//!   origin (`chrome-extension://`, `moz-extension://`,
//!   `extension://`, `safari-web-extension://`) are rejected with 403;
//!   requests with no `Origin` (curl, native messaging, the app
//!   itself) are allowed;
//! - CORS echoes the allowed origin, answers `OPTIONS` preflights
//!   with 204, and honours `Access-Control-Request-Private-Network`
//!   (Chrome Private Network Access, needed for extension →
//!   localhost fetches);
//! - URLs are normalised via core (`normalize_url` strips tracking
//!   parameters) and only http/https URLs are accepted;
//! - errors are JSON `{ "ok": false, "error": "…" }` and successes
//!   `{ "ok": true, "action": …, "message": …, … }`, matching the
//!   Kotlin `BridgeErrorResponse` / `BridgeActionResponse` shapes the
//!   extension parses.
//!
//! The Kotlin server also drove desktop UI callbacks (focus the app,
//! open the format sheet, play in the built-in player). The engine
//! layer has no UI, so those actions are acknowledged exactly like
//! the Kotlin default no-op `BridgeUiCallbacks`; the Tauri app layer
//! owns any real UI reaction. Likewise `/api/cookies` is
//! acknowledged: persisting cookies is a settings write owned by the
//! app layer, and extraction through this contract's `extract_info`
//! takes no per-request cookie override.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::{Path, Request, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde_json::{json, Value};

use snaptube_core::detect::{detect_platform, normalize_url};
use snaptube_core::presets::PresetKind;
use snaptube_core::text::human_title_from_url;
use snaptube_core::{DownloadJob, DownloadStatus};

use crate::error::{EngineError, EngineResult};
use crate::extract::extract_info;
use crate::manager::DownloadManager;
use crate::toolchain::ToolPaths;

/// Default bridge port (Kotlin `BrowserBridgeServer.DEFAULT_PORT`);
/// the extension probes this port first, then the next few.
const DEFAULT_PORT: u16 = 17420;

/// Shared state for the bridge routes: the download manager the
/// extension queues into, plus the located external tools reported
/// by the health endpoint.
#[derive(Clone)]
pub struct BridgeState {
    pub manager: Arc<DownloadManager>,
    pub tools: ToolPaths,
}

impl BridgeState {
    pub fn new(manager: Arc<DownloadManager>, tools: ToolPaths) -> Self {
        Self { manager, tools }
    }
}

/// Build the bridge router (contract routes + the `/api/…` aliases
/// the shipped extension calls).
pub fn bridge_router(state: BridgeState) -> Router {
    Router::new()
        // Contract routes.
        .route("/health", get(health))
        .route("/share", post(share))
        .route("/extract", post(extract))
        .route("/download", post(download))
        .route("/queue", get(queue))
        .route("/queue/{id}/pause", post(pause_job))
        .route("/queue/{id}/resume", post(resume_job))
        .route("/queue/{id}", delete(cancel_job))
        // Extension aliases (bridge-client.js, unchanged).
        .route("/api/health", get(health))
        .route("/api/share", post(share))
        .route("/api/extract", post(extract))
        .route("/api/download", post(download))
        .route("/api/queue", get(queue))
        .route("/api/focus", post(focus))
        .route("/api/play", post(play))
        .route("/api/tasks", get(tasks))
        .route("/api/tasks/action", post(task_action))
        .route("/api/cookies", post(cookies))
        .layer(middleware::from_fn(origin_and_cors))
        .with_state(state)
}

/// Serve the bridge on 127.0.0.1:`port` (default 17420) until the
/// process exits. Binding is loopback-only, as in Kotlin.
pub async fn serve_bridge(state: BridgeState, port: u16) -> EngineResult<()> {
    let port = if port == 0 { DEFAULT_PORT } else { port };
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    axum::serve(listener, bridge_router(state)).await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Middleware: origin gate + CORS (Kotlin handleRequest / applyCorsHeaders)
// ---------------------------------------------------------------------------

/// Whether an `Origin` header value may talk to the bridge. Absent
/// origins are allowed (Kotlin `isAllowedOrigin`).
fn is_allowed_origin(origin: Option<&str>) -> bool {
    match origin {
        None => true,
        Some(raw) => {
            let lower = raw.trim().to_ascii_lowercase();
            if lower.is_empty() {
                return true;
            }
            lower.starts_with("chrome-extension://")
                || lower.starts_with("moz-extension://")
                || lower.starts_with("extension://")
                || lower.starts_with("safari-web-extension://")
        }
    }
}

fn is_safe_http_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

fn apply_cors_headers(headers: &mut HeaderMap, origin: Option<&str>, private_network: bool) {
    if let Some(origin) = origin {
        if let Ok(value) = HeaderValue::from_str(origin) {
            headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, value);
        }
        headers.insert(header::VARY, HeaderValue::from_static("Origin"));
        headers.insert(
            header::ACCESS_CONTROL_ALLOW_METHODS,
            HeaderValue::from_static("GET, POST, DELETE, OPTIONS"),
        );
        headers.insert(
            header::ACCESS_CONTROL_ALLOW_HEADERS,
            HeaderValue::from_static("Content-Type, X-Snaptube-Client"),
        );
        if private_network {
            headers.insert(
                HeaderName::from_static("access-control-allow-private-network"),
                HeaderValue::from_static("true"),
            );
        }
    }
}

async fn origin_and_cors(req: Request, next: Next) -> Response {
    let origin = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    if !is_allowed_origin(origin.as_deref()) {
        return error_response(StatusCode::FORBIDDEN, "Origin not allowed");
    }
    let private_network = req
        .headers()
        .get("access-control-request-private-network")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    if req.method() == Method::OPTIONS {
        let mut resp = StatusCode::NO_CONTENT.into_response();
        apply_cors_headers(resp.headers_mut(), origin.as_deref(), private_network);
        return resp;
    }

    let mut resp = next.run(req).await;
    apply_cors_headers(resp.headers_mut(), origin.as_deref(), private_network);
    resp
}

// ---------------------------------------------------------------------------
// Response helpers (Kotlin Bridge*Response shapes)
// ---------------------------------------------------------------------------

fn error_response(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "ok": false, "error": message }))).into_response()
}

fn error_from_engine(status: StatusCode, err: EngineError) -> Response {
    error_response(status, &err.to_string())
}

fn action_response(extra: Value) -> Response {
    let mut body = json!({ "ok": true });
    if let (Value::Object(body_map), Value::Object(extra_map)) = (&mut body, extra) {
        body_map.extend(extra_map);
    }
    (StatusCode::OK, Json(body)).into_response()
}

/// Parse a JSON request body the lenient Kotlin way: malformed JSON
/// is a 400 with the shared error shape, never a panic.
fn parse_body(body: &str) -> Result<Value, Response> {
    if body.trim().is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_str(body)
        .map_err(|_| error_response(StatusCode::BAD_REQUEST, "Invalid JSON payload"))
}

fn body_str<'a>(body: &'a Value, key: &str) -> &'a str {
    body.get(key).and_then(Value::as_str).unwrap_or("")
}

/// Normalise + validate a request URL the Kotlin way: missing → 400,
/// non-http(s) after normalisation → 400.
fn validated_url(body: &Value) -> Result<String, Response> {
    let raw = body_str(body, "url").trim();
    if raw.is_empty() {
        return Err(error_response(StatusCode::BAD_REQUEST, "Missing url"));
    }
    let normalized =
        normalize_url(raw).map_err(|e| error_response(StatusCode::BAD_REQUEST, &e.to_string()))?;
    if !is_safe_http_url(&normalized) {
        return Err(error_response(
            StatusCode::BAD_REQUEST,
            "Only http/https URLs are supported",
        ));
    }
    Ok(normalized)
}

// ---------------------------------------------------------------------------
// Job construction
// ---------------------------------------------------------------------------

static JOB_COUNTER: AtomicU64 = AtomicU64::new(1);

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Map an extension / Kotlin preset spelling onto a [`PresetKind`].
/// Kotlin quick presets arrive as `mp3`, `m4a`, `360p`, `720p`,
/// `1080p`, `best_video`, …; the contract preset names (`fastAudio`,
/// `classicMp3`, `fast360`, `high720`, `best`) are accepted too.
/// Unknown or empty spellings fall back to the Kotlin download
/// default, 720p ([`PresetKind::High720`]).
fn parse_preset(raw: &str) -> PresetKind {
    let normalized = raw.trim().to_ascii_lowercase().replace(['-', ' '], "_");
    let key = normalized
        .strip_prefix("quick_")
        .unwrap_or(normalized.as_str());
    match key {
        "mp3" | "classicmp3" | "classic_mp3" => PresetKind::ClassicMp3,
        "m4a" | "fastaudio" | "fast_audio" | "audio" => PresetKind::FastAudio,
        "360p" | "360" | "fast360" | "fast_360" => PresetKind::Fast360,
        "1080p" | "1080" | "best" | "best_video" | "bestvideo" => PresetKind::Best,
        _ => PresetKind::High720,
    }
}

fn build_job(
    url: &str,
    title_hint: &str,
    preset: PresetKind,
    format_id: Option<String>,
) -> DownloadJob {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let seq = JOB_COUNTER.fetch_add(1, Ordering::Relaxed);
    let title = {
        let hinted = title_hint.trim();
        if hinted.is_empty() {
            human_title_from_url(url)
        } else {
            hinted.to_string()
        }
    };
    DownloadJob {
        id: format!("bridge-{now_ms}-{seq}"),
        url: url.to_string(),
        title,
        platform: detect_platform(url),
        format_id,
        preset,
        output_path: String::new(),
        status: DownloadStatus::Queued,
        progress: 0.0,
        speed_bps: None,
        eta_secs: None,
        filesize: None,
        downloaded: 0,
        error: None,
        created_at: now_secs(),
        updated_at: now_secs(),
    }
}

fn enqueue_from_body(
    state: &BridgeState,
    body: &Value,
    url: &str,
    preset: PresetKind,
) -> Result<DownloadJob, Response> {
    let format_id = body
        .get("formatId")
        .or_else(|| body.get("format_id"))
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned);
    let job = build_job(url, body_str(body, "title"), preset, format_id);
    state
        .manager
        .enqueue(job.clone())
        .map_err(|e| error_from_engine(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(job)
}

fn download_action_response(url: &str, job: &DownloadJob) -> Response {
    action_response(json!({
        "action": "download",
        "message": format!("Queued {}", job.title),
        "url": url,
        "task": job,
        "tasksQueued": 1,
    }))
}

fn is_active(status: DownloadStatus) -> bool {
    matches!(status, DownloadStatus::Queued | DownloadStatus::Running)
}

fn queue_item(job: &DownloadJob) -> Value {
    json!({
        "id": job.id,
        "title": job.title,
        "status": job.status,
        "progress": job.progress,
    })
}

fn find_job(state: &BridgeState, id: &str) -> Option<DownloadJob> {
    state.manager.list().into_iter().find(|job| job.id == id)
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

/// GET /health and /api/health — Kotlin `BridgeHealthResponse`.
async fn health(State(state): State<BridgeState>) -> Response {
    let jobs = state.manager.list();
    let active = jobs.iter().filter(|j| is_active(j.status)).count();
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "app": "SnaptubeDesktop",
            "version": env!("CARGO_PKG_VERSION"),
            "ytDlpAvailable": state.tools.ytdlp.is_some(),
            "ffmpegAvailable": state.tools.ffmpeg.is_some(),
            "activeDownloads": active,
            "totalTasks": jobs.len(),
        })),
    )
        .into_response()
}

/// POST /api/focus — the Kotlin default UI callback is a no-op at
/// engine level; acknowledge so the extension sees success.
async fn focus() -> Response {
    action_response(json!({
        "action": "focus",
        "message": "Focused Snaptube Desktop",
    }))
}

/// POST /share and /api/share — Kotlin `handleShare`: `sheet` /
/// `choose_format` / `open` open the format sheet (acknowledged —
/// UI lives in the app layer), `play` / `play_audio` are
/// acknowledged the same way, and every other mode is a quick
/// download with that preset (`quick_mp3`, `quick_720p`,
/// `best_video`, `direct`, …).
async fn share(State(state): State<BridgeState>, body: String) -> Response {
    let parsed = match parse_body(&body) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let url = match validated_url(&parsed) {
        Ok(u) => u,
        Err(resp) => return resp,
    };
    let mode_raw = body_str(&parsed, "mode").trim().to_ascii_lowercase();
    let mode = if mode_raw.is_empty() {
        "sheet"
    } else {
        mode_raw.as_str()
    };
    match mode {
        "sheet" | "choose_format" | "open" => action_response(json!({
            "action": "sheet",
            "message": "Opened format sheet in Snaptube Desktop",
            "url": url,
        })),
        "play" | "play_audio" => action_response(json!({
            "action": mode,
            "message": if mode == "play_audio" { "Playing audio in Snaptube" } else { "Playing video in Snaptube" },
            "url": url,
        })),
        _ => {
            let preset = parse_preset(mode);
            match enqueue_from_body(&state, &parsed, &url, preset) {
                Ok(job) => download_action_response(&url, &job),
                Err(resp) => resp,
            }
        }
    }
}

/// POST /extract and /api/extract — run yt-dlp extraction and return
/// the `ExtractResult` JSON, as Kotlin returned the extracted info.
/// Extraction failure is a 422, as in Kotlin.
async fn extract(State(state): State<BridgeState>, body: String) -> Response {
    let parsed = match parse_body(&body) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let url = match validated_url(&parsed) {
        Ok(u) => u,
        Err(resp) => return resp,
    };
    match extract_info(&state.tools, &url).await {
        Ok(result) => (StatusCode::OK, Json(result)).into_response(),
        Err(e) => error_from_engine(StatusCode::UNPROCESSABLE_ENTITY, e),
    }
}

/// POST /download and /api/download — queue a download for the URL
/// with the requested preset (Kotlin default `720p`) / format id.
async fn download(State(state): State<BridgeState>, body: String) -> Response {
    let parsed = match parse_body(&body) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let url = match validated_url(&parsed) {
        Ok(u) => u,
        Err(resp) => return resp,
    };
    let preset_raw = body_str(&parsed, "preset");
    let preset = parse_preset(if preset_raw.is_empty() {
        "720p"
    } else {
        preset_raw
    });
    match enqueue_from_body(&state, &parsed, &url, preset) {
        Ok(job) => download_action_response(&url, &job),
        Err(resp) => resp,
    }
}

/// POST /api/play — validated and acknowledged; actual playback is
/// an app-layer UI action (Kotlin default callback is a no-op here).
async fn play(body: String) -> Response {
    let parsed = match parse_body(&body) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let url = match validated_url(&parsed) {
        Ok(u) => u,
        Err(resp) => return resp,
    };
    let audio_only = parsed
        .get("audioOnly")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    action_response(json!({
        "action": "play",
        "message": if audio_only { "Playing audio in Snaptube" } else { "Playing video in Snaptube" },
        "url": url,
    }))
}

/// GET /queue and /api/queue — contract queue view
/// (`BridgeQueueItem` shape: id, title, status, progress).
async fn queue(State(state): State<BridgeState>) -> Response {
    let jobs = state.manager.list();
    let items: Vec<Value> = jobs.iter().map(queue_item).collect();
    (StatusCode::OK, Json(json!({ "ok": true, "queue": items }))).into_response()
}

/// GET /api/tasks — Kotlin `BridgeTasksResponse`: the visible jobs
/// (capped at 50, as in Kotlin) plus the active count.
async fn tasks(State(state): State<BridgeState>) -> Response {
    let jobs = state.manager.list();
    let active = jobs.iter().filter(|j| is_active(j.status)).count();
    let visible: Vec<&DownloadJob> = jobs.iter().take(50).collect();
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "activeCount": active,
            "tasks": visible,
        })),
    )
        .into_response()
}

async fn pause_job(State(state): State<BridgeState>, Path(id): Path<String>) -> Response {
    if find_job(&state, &id).is_none() {
        return error_response(StatusCode::NOT_FOUND, "Task not found");
    }
    match state.manager.pause(&id) {
        Ok(()) => action_response(json!({
            "action": "pause",
            "message": "Executed pause",
            "task": find_job(&state, &id),
        })),
        Err(e) => error_from_engine(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

async fn resume_job(State(state): State<BridgeState>, Path(id): Path<String>) -> Response {
    if find_job(&state, &id).is_none() {
        return error_response(StatusCode::NOT_FOUND, "Task not found");
    }
    match state.manager.resume(&id) {
        Ok(()) => action_response(json!({
            "action": "resume",
            "message": "Executed resume",
            "task": find_job(&state, &id),
        })),
        Err(e) => error_from_engine(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

/// DELETE /queue/{id} — remove a job from the queue (manager cancel).
async fn cancel_job(State(state): State<BridgeState>, Path(id): Path<String>) -> Response {
    if find_job(&state, &id).is_none() {
        return error_response(StatusCode::NOT_FOUND, "Task not found");
    }
    match state.manager.cancel(&id) {
        Ok(()) => action_response(json!({
            "action": "cancel",
            "message": "Executed cancel",
        })),
        Err(e) => error_from_engine(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

/// POST /api/tasks/action — Kotlin `handleTaskAction` with
/// `{ taskId, action }`: pause / resume / trash (manager cancel) /
/// retry. `play` and `open_folder` need desktop UI the engine layer
/// does not own, so they are reported as unsupported, like any
/// unknown action in Kotlin.
async fn task_action(State(state): State<BridgeState>, body: String) -> Response {
    let parsed = match parse_body(&body) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let task_id = body_str(&parsed, "taskId").trim().to_string();
    let action = body_str(&parsed, "action").trim().to_ascii_lowercase();
    if find_job(&state, &task_id).is_none() {
        return error_response(StatusCode::NOT_FOUND, "Task not found");
    }
    let result = match action.as_str() {
        "pause" => state.manager.pause(&task_id),
        "resume" => state.manager.resume(&task_id),
        "trash" | "cancel" => state.manager.cancel(&task_id),
        "retry" => state.manager.retry(&task_id),
        _ => {
            return error_response(
                StatusCode::BAD_REQUEST,
                &format!("Unsupported action: {}", body_str(&parsed, "action")),
            )
        }
    };
    match result {
        Ok(()) => action_response(json!({
            "action": action,
            "message": format!("Executed {action}"),
            "task": find_job(&state, &task_id),
        })),
        Err(e) => error_from_engine(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

/// POST /api/cookies — Kotlin `handleCookies`: an empty payload is a
/// 400. Persisting the cookies as the default settings value is an
/// app-layer settings write, so the engine bridge acknowledges
/// receipt (the extension only checks `ok`).
async fn cookies(body: String) -> Response {
    let parsed = match parse_body(&body) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if body_str(&parsed, "cookiesText").trim().is_empty() {
        return error_response(StatusCode::BAD_REQUEST, "Empty cookiesText");
    }
    action_response(json!({
        "action": "cookies",
        "message": "Synced browser cookies",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_origins_are_allowed() {
        assert!(is_allowed_origin(None));
        assert!(is_allowed_origin(Some("")));
        assert!(is_allowed_origin(Some("chrome-extension://abc123")));
        assert!(is_allowed_origin(Some("moz-extension://abc123")));
        assert!(is_allowed_origin(Some("extension://abc123")));
        assert!(is_allowed_origin(Some("safari-web-extension://abc123")));
        assert!(is_allowed_origin(Some("Chrome-Extension://ABC123")));
    }

    #[test]
    fn web_origins_are_rejected() {
        assert!(!is_allowed_origin(Some("https://example.com")));
        assert!(!is_allowed_origin(Some("http://127.0.0.1:9999")));
        assert!(!is_allowed_origin(Some("null")));
    }

    #[test]
    fn only_http_urls_are_safe() {
        assert!(is_safe_http_url("https://www.youtube.com/watch?v=x"));
        assert!(is_safe_http_url("http://example.com/a.mp4"));
        assert!(is_safe_http_url("HTTPS://example.com"));
        assert!(!is_safe_http_url("file:///etc/passwd"));
        assert!(!is_safe_http_url("snaptube://download?url=x"));
        assert!(!is_safe_http_url("javascript:alert(1)"));
    }

    #[test]
    fn preset_spellings_map_to_kotlin_quick_presets() {
        assert_eq!(parse_preset("mp3"), PresetKind::ClassicMp3);
        assert_eq!(parse_preset("quick_mp3"), PresetKind::ClassicMp3);
        assert_eq!(parse_preset("classicMp3"), PresetKind::ClassicMp3);
        assert_eq!(parse_preset("m4a"), PresetKind::FastAudio);
        assert_eq!(parse_preset("quick_m4a"), PresetKind::FastAudio);
        assert_eq!(parse_preset("fastAudio"), PresetKind::FastAudio);
        assert_eq!(parse_preset("360p"), PresetKind::Fast360);
        assert_eq!(parse_preset("quick_360p"), PresetKind::Fast360);
        assert_eq!(parse_preset("720p"), PresetKind::High720);
        assert_eq!(parse_preset("quick_720p"), PresetKind::High720);
        assert_eq!(parse_preset("1080p"), PresetKind::Best);
        assert_eq!(parse_preset("best_video"), PresetKind::Best);
        assert_eq!(parse_preset("best"), PresetKind::Best);
    }

    #[test]
    fn unknown_presets_default_to_720p() {
        assert_eq!(parse_preset(""), PresetKind::High720);
        assert_eq!(parse_preset("direct"), PresetKind::High720);
        assert_eq!(parse_preset("nonsense"), PresetKind::High720);
    }

    #[test]
    fn built_jobs_are_queued_with_detected_platform() {
        let job = build_job(
            "https://www.youtube.com/watch?v=abc123",
            "  My Video  ",
            PresetKind::High720,
            Some("22".to_string()),
        );
        assert_eq!(job.title, "My Video");
        assert_eq!(job.status, DownloadStatus::Queued);
        assert_eq!(job.progress, 0.0);
        assert_eq!(job.format_id.as_deref(), Some("22"));
        assert!(job.id.starts_with("bridge-"));
        assert_eq!(job.created_at, job.updated_at);

        let untitled = build_job(
            "https://example.com/media/my-song.mp3",
            "",
            PresetKind::FastAudio,
            None,
        );
        assert!(!untitled.title.is_empty());
        assert_ne!(untitled.id, job.id);
    }

    #[test]
    fn queue_item_shape_matches_bridge_model() {
        let job = build_job("https://example.com/a.mp4", "A", PresetKind::Best, None);
        let item = queue_item(&job);
        assert_eq!(item["id"], job.id);
        assert_eq!(item["title"], "A");
        assert_eq!(item["status"], "queued");
        assert_eq!(item["progress"], 0.0);
    }

    #[test]
    fn active_statuses_are_queued_and_running() {
        assert!(is_active(DownloadStatus::Queued));
        assert!(is_active(DownloadStatus::Running));
        assert!(!is_active(DownloadStatus::Paused));
        assert!(!is_active(DownloadStatus::Completed));
        assert!(!is_active(DownloadStatus::Failed));
        assert!(!is_active(DownloadStatus::Cancelled));
    }
}
