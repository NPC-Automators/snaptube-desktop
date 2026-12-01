//! Download-queue Tauri commands.
//!
//! Thin wrappers over the engine's [`DownloadManager`], mirroring the
//! Kotlin `DownloadManager` operations the UI used (`enqueueQuickUrl`,
//! `pauseTask`, `resumeTask`, retry, and clearing finished tasks).
//! Per the brief, `enqueue_download` does NOT extract metadata first
//! when the title is unknown: the job is built directly from the URL
//! plus core's platform detection, with a human title derived from the
//! URL (the engine resolves the real title on disk via yt-dlp's output
//! template, exactly like the Kotlin quick-enqueue path).

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use snaptube_core::detect::{detect_platform, normalize_url};
use snaptube_core::filename::sanitize_filename;
use snaptube_core::model::{DownloadJob, DownloadStatus};
use snaptube_core::presets::PresetKind;
use snaptube_core::text::human_title_from_url;
use tauri::State;

use crate::AppState;

/// Current Unix time in seconds (0 if the clock is before the epoch).
fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Monotonic tie-breaker so two enqueues of the same URL inside the
/// same second still get distinct ids.
static ID_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Job id: a sha256-*ish* hex digest of `url + timestamp`, produced
/// with the std hasher only (no extra crypto dependency in the app
/// crate), as specified in the brief.
fn make_job_id(url: &str, now: i64) -> String {
    let counter = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut hasher = DefaultHasher::new();
    url.hash(&mut hasher);
    now.hash(&mut hasher);
    counter.hash(&mut hasher);
    format!("dl_{:016x}", hasher.finish())
}

/// Parse the preset argument coming from JS. Accepts the contract's
/// serde camelCase names (`"fastAudio"`, `"classicMp3"`, `"fast360"`,
/// `"high720"`, `"best"`) plus the Kotlin quick-preset spellings
/// (`"720p"`, `"mp3"`, `"360p"`, …). An empty string selects the
/// Kotlin default quick preset, High720.
fn parse_preset(raw: &str) -> Result<PresetKind, String> {
    let key: String = raw
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| !matches!(c, '-' | '_' | ' '))
        .collect();
    match key.as_str() {
        "" | "high720" | "720p" | "quick720p" => Ok(PresetKind::High720),
        "fastaudio" | "quickm4a" | "m4a" | "audio" => Ok(PresetKind::FastAudio),
        "classicmp3" | "mp3" | "quickmp3" => Ok(PresetKind::ClassicMp3),
        "fast360" | "360p" | "quick360p" => Ok(PresetKind::Fast360),
        "best" | "bestvideo" | "bestquality" | "1080p" | "fhd" => Ok(PresetKind::Best),
        other => Err(format!("unknown preset: {other}")),
    }
}

/// Parse the optional status filter for `list_downloads` (serde
/// lowercase names from the contract, e.g. `"completed"`).
fn parse_status(raw: Option<&str>) -> Result<Option<DownloadStatus>, String> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) => match s.to_lowercase().as_str() {
            "queued" => Ok(Some(DownloadStatus::Queued)),
            "running" => Ok(Some(DownloadStatus::Running)),
            "paused" => Ok(Some(DownloadStatus::Paused)),
            "completed" => Ok(Some(DownloadStatus::Completed)),
            "failed" => Ok(Some(DownloadStatus::Failed)),
            "cancelled" => Ok(Some(DownloadStatus::Cancelled)),
            other => Err(format!("unknown download status: {other}")),
        },
    }
}

/// Expected final extension for a preset, used to build the job's
/// `output_path` (`<download_dir>/<title>.<ext>`); the engine keeps
/// the stem and lets yt-dlp pick the real extension on merge/convert.
fn extension_for(preset: PresetKind) -> &'static str {
    match preset {
        PresetKind::FastAudio => "m4a",
        PresetKind::ClassicMp3 => "mp3",
        PresetKind::Fast360 | PresetKind::High720 | PresetKind::Best => "mp4",
    }
}

/// Enqueue a download from a bare URL + preset (+ optional explicit
/// yt-dlp format id). The job title falls back to a human title
/// derived from the URL — no extraction round-trip is performed.
#[tauri::command]
pub async fn enqueue_download(
    state: State<'_, AppState>,
    url: String,
    preset: String,
    format_id: Option<String>,
) -> Result<DownloadJob, String> {
    let preset = parse_preset(&preset)?;
    let url = normalize_url(&url).map_err(|e| e.to_string())?;
    let platform = detect_platform(&url);
    let title = human_title_from_url(&url);
    let now = now_unix();

    let download_dir = {
        let settings = state
            .settings
            .lock()
            .map_err(|_| "settings lock poisoned".to_string())?;
        settings.download_dir.clone()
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

    let job = DownloadJob {
        id: make_job_id(&url, now),
        url,
        title,
        platform,
        format_id: format_id.filter(|f| !f.trim().is_empty()),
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

    state
        .manager
        .enqueue(job.clone())
        .map_err(|e| e.to_string())?;
    Ok(job)
}

/// Pause a queued or running download (Kotlin `pauseTask`).
#[tauri::command]
pub async fn pause_download(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.manager.pause(&id).map_err(|e| e.to_string())
}

/// Resume a paused download; yt-dlp `--continue` picks up the partial
/// file (Kotlin `resumeTask`).
#[tauri::command]
pub async fn resume_download(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.manager.resume(&id).map_err(|e| e.to_string())
}

/// Cancel a download and mark it `Cancelled`. The partial file is
/// left on disk, matching the engine/Kotlin behaviour.
#[tauri::command]
pub async fn cancel_download(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.manager.cancel(&id).map_err(|e| e.to_string())
}

/// Retry a failed / cancelled / paused download from scratch.
#[tauri::command]
pub async fn retry_download(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.manager.retry(&id).map_err(|e| e.to_string())
}

/// List all downloads, newest first, optionally filtered by status
/// (`"queued" | "running" | "paused" | "completed" | "failed" |
/// "cancelled"`; `None`/empty = all).
#[tauri::command]
pub async fn list_downloads(
    state: State<'_, AppState>,
    status: Option<String>,
) -> Result<Vec<DownloadJob>, String> {
    let filter = parse_status(status.as_deref())?;
    let jobs = state.manager.list();
    Ok(match filter {
        None => jobs,
        Some(wanted) => jobs
            .into_iter()
            .filter(|job| job.status == wanted)
            .collect(),
    })
}

/// Delete every finished (completed / failed / cancelled) job from
/// the database and return how many rows were removed. Goes through
/// the `Mutex<Connection>` held in app state, per the contract's
/// blocking-sqlite rule.
#[tauri::command]
pub async fn clear_finished_downloads(state: State<'_, AppState>) -> Result<u64, String> {
    let conn = state
        .db
        .lock()
        .map_err(|_| "database lock poisoned".to_string())?;
    let removed = snaptube_db::downloads::clear_finished(&conn).map_err(|e| e.to_string())?;
    Ok(removed as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_accepts_contract_camel_case_names() {
        assert_eq!(parse_preset("fastAudio"), Ok(PresetKind::FastAudio));
        assert_eq!(parse_preset("classicMp3"), Ok(PresetKind::ClassicMp3));
        assert_eq!(parse_preset("fast360"), Ok(PresetKind::Fast360));
        assert_eq!(parse_preset("high720"), Ok(PresetKind::High720));
        assert_eq!(parse_preset("best"), Ok(PresetKind::Best));
    }

    #[test]
    fn preset_accepts_kotlin_quick_spellings_and_default() {
        assert_eq!(parse_preset("720p"), Ok(PresetKind::High720));
        assert_eq!(parse_preset("mp3"), Ok(PresetKind::ClassicMp3));
        assert_eq!(parse_preset("360p"), Ok(PresetKind::Fast360));
        assert_eq!(parse_preset(""), Ok(PresetKind::High720));
        assert!(parse_preset("ultra-4k").is_err());
    }

    #[test]
    fn status_filter_parsing() {
        assert_eq!(parse_status(None), Ok(None));
        assert_eq!(parse_status(Some("")), Ok(None));
        assert_eq!(
            parse_status(Some("Completed")),
            Ok(Some(DownloadStatus::Completed))
        );
        assert_eq!(
            parse_status(Some("cancelled")),
            Ok(Some(DownloadStatus::Cancelled))
        );
        assert!(parse_status(Some("bogus")).is_err());
    }

    #[test]
    fn job_ids_are_unique_and_url_shaped() {
        let a = make_job_id("https://youtu.be/abc", 1_700_000_000);
        let b = make_job_id("https://youtu.be/abc", 1_700_000_000);
        assert_ne!(a, b, "counter tie-breaker must separate same-second ids");
        assert!(a.starts_with("dl_"));
        assert_eq!(a.len(), 3 + 16);
    }

    #[test]
    fn extension_matches_preset_family() {
        assert_eq!(extension_for(PresetKind::ClassicMp3), "mp3");
        assert_eq!(extension_for(PresetKind::FastAudio), "m4a");
        assert_eq!(extension_for(PresetKind::Best), "mp4");
    }
}
