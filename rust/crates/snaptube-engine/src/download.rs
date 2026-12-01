//! Single-download execution: spawn yt-dlp, stream its progress, and
//! resolve the finished file.
//!
//! Port of `DownloadManager.executeDownload` (with
//! `resolveFinalFile` / `findSiblingSubtitle`) from the Kotlin app
//! (`engine/DownloadManager.kt`):
//!
//! - The process is spawned as an argv array via
//!   [`tokio::process::Command`] — never through a shell — using the
//!   command prefix from [`crate::toolchain::ytdlp_command`] (a direct
//!   `yt-dlp` binary, or the `uv tool run yt-dlp` fallback).
//! - The argument list itself is the pure builder
//!   [`crate::ytdlp_args::download_args`]: format selector for the
//!   job's preset, output template, cookies and subtitle languages.
//!   The Classic MP3 preset needs no separate ffmpeg step here — its
//!   conversion is one of yt-dlp's own postprocessors, exactly as in
//!   Kotlin (`-x --audio-format mp3 --audio-quality <bitrate>K` built
//!   into the download arguments).
//! - Two arguments are added by this module, inserted before the URL
//!   (the last argument the builder emits): `--ffmpeg-location` when
//!   ffmpeg was located (Kotlin passed the ffmpeg *directory*), and
//!   `--print after_move:FINAL_FILE=%(filepath)s`, the marker line the
//!   Kotlin code used to learn the final path after merging /
//!   conversion has renamed the file.
//! - When the job carries an explicit `format_id`, it replaces the
//!   preset selector the builder emitted (see
//!   [`apply_format_id`]); preset jobs (`format_id == None`, e.g. every
//!   batch job from core's `batch_jobs`) keep the preset selector.
//! - stdout is streamed line by line: `[download]` lines are parsed by
//!   [`crate::ytdlp_parse::parse_progress_line`] and forwarded as
//!   [`EngineEvent::JobUpdated`] over the caller's `mpsc` channel;
//!   `[Merger]` / `[ExtractAudio]` / … lines mark the processing phase
//!   (progress floored at 95 %, as in Kotlin); `ERROR:` lines and
//!   stderr are remembered for the failure message.
//! - On a zero exit the final path is resolved by
//!   [`resolve_final_path`]: the printed `FINAL_FILE=` path when it
//!   exists, otherwise the newest non-partial file in the download
//!   directory whose name starts with the expected file stem — the
//!   Kotlin fallback — otherwise the job's expected output path.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use snaptube_core::filename::sanitize_filename;
use snaptube_core::model::{DownloadJob, DownloadStatus};
use snaptube_core::presets::PresetKind;
use snaptube_db::settings::AppSettings;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;

use crate::error::{EngineError, EngineResult};
use crate::events::EngineEvent;
use crate::toolchain::{ytdlp_command, ToolPaths};
use crate::ytdlp_args::download_args;
use crate::ytdlp_parse::parse_progress_line;

/// Engine-level settings a download needs, distilled from the
/// persisted [`AppSettings`] plus the per-session subtitle languages
/// (which the Kotlin app stored per task; the contract's
/// `download_args` builder takes them as a list, so they live here).
///
/// Defined in this module — the primary consumer — so
/// `crate::manager::DownloadManager` and the Tauri app can build one
/// value and share it between the manager and [`run_download`].
/// Build one from the persisted settings with `EngineSettings::from`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineSettings {
    /// Directory downloads are written to when a job's
    /// `output_path` does not already name a directory.
    pub download_dir: String,
    /// Classic MP3 conversion bitrate in kbps.
    pub mp3_bitrate: u32,
    /// Optional Netscape `cookies.txt` file; ignored when it does
    /// not name an existing file (the Kotlin check).
    pub cookies_path: Option<PathBuf>,
    /// Subtitle languages to download (yt-dlp `--sub-langs` values);
    /// empty means no subtitles.
    pub subtitle_langs: Vec<String>,
    /// Maximum simultaneous downloads; used by the manager's
    /// semaphore, carried here so there is one settings value.
    pub concurrent_limit: u32,
}

impl Default for EngineSettings {
    /// Mirrors the Kotlin / [`AppSettings`] defaults: 192 kbps MP3,
    /// 3 concurrent downloads, no cookies file, no subtitles, and
    /// the default download directory.
    fn default() -> Self {
        Self::from(AppSettings::default())
    }
}

impl From<AppSettings> for EngineSettings {
    fn from(settings: AppSettings) -> Self {
        Self::from(&settings)
    }
}

impl From<&AppSettings> for EngineSettings {
    fn from(settings: &AppSettings) -> Self {
        Self {
            download_dir: settings.download_dir.clone(),
            mp3_bitrate: settings.mp3_bitrate,
            cookies_path: settings
                .cookies_path
                .as_deref()
                .map(str::trim)
                .filter(|path| !path.is_empty())
                .map(PathBuf::from),
            subtitle_langs: Vec::new(),
            concurrent_limit: settings.concurrent_limit,
        }
    }
}

/// Current Unix time in seconds, for `updated_at` stamps; falls back
/// to the job's previous stamp if the clock is before the epoch.
fn now_secs(fallback: i64) -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(fallback)
}

/// File extension a preset's output normally lands in, matching
/// core's `playlist::extension_for`: native audio stays `m4a`,
/// Classic MP3 converts to `mp3`, video presets merge to `mp4`.
fn extension_for(preset: PresetKind) -> &'static str {
    match preset {
        PresetKind::FastAudio => "m4a",
        PresetKind::ClassicMp3 => "mp3",
        PresetKind::Fast360 | PresetKind::High720 | PresetKind::Best => "mp4",
    }
}

/// Where a job downloads to: the download directory, the yt-dlp
/// output template inside it, and the expected final file path.
///
/// When the job's `output_path` already names a file (the normal
/// case — core's `batch_jobs` builds `dir/<title>.<ext>`), the
/// template keeps its directory and stem and leaves the extension to
/// yt-dlp (`<stem>.%(ext)s`), so a merge or MP3 conversion that
/// changes the container still lands next to the expected path.
/// With no usable `output_path`, the template is built from the
/// sanitised title inside `settings.download_dir`.
fn output_target(job: &DownloadJob, settings: &EngineSettings) -> (PathBuf, String, PathBuf) {
    let fallback_dir = PathBuf::from(settings.download_dir.trim()).join("");
    let fallback_dir = if settings.download_dir.trim().is_empty() {
        PathBuf::from(".")
    } else {
        fallback_dir
    };

    let requested = Path::new(job.output_path.trim());
    let stem = requested
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .filter(|stem| !stem.trim().is_empty());

    if let Some(stem) = stem {
        let dir = requested
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| fallback_dir.clone());
        let template = dir.join(format!("{stem}.%(ext)s"));
        let expected = requested.to_path_buf();
        return (dir, template.to_string_lossy().into_owned(), expected);
    }

    let stem = sanitize_filename(&job.title);
    let template = fallback_dir.join(format!("{stem}.%(ext)s"));
    let expected = fallback_dir.join(format!("{stem}.{}", extension_for(job.preset)));
    (
        fallback_dir,
        template.to_string_lossy().into_owned(),
        expected,
    )
}

/// Insert `extra` arguments immediately before the trailing URL
/// argument of a built yt-dlp argument list (the builder appends the
/// URL last). When no argument equals `url`, the extras are appended
/// — yt-dlp still parses options after the URL, this only keeps the
/// conventional order in the common case.
fn insert_before_url(args: &mut Vec<String>, url: &str, extra: &[String]) {
    if extra.is_empty() {
        return;
    }
    let position = args
        .iter()
        .rposition(|arg| arg == url)
        .unwrap_or(args.len());
    for (offset, arg) in extra.iter().enumerate() {
        args.insert(position + offset, arg.clone());
    }
}

/// Apply an explicit per-job format selection: replace the value of
/// the builder's `-f` / `--format` argument, or insert one before
/// the URL when the builder emitted none. Preset selectors use the
/// same `-f` slot, so a second `-f` is never added alongside one.
fn apply_format_id(args: &mut Vec<String>, url: &str, format_id: &str) {
    let format_id = format_id.trim();
    if format_id.is_empty() {
        return;
    }
    for index in 0..args.len() {
        if (args[index] == "-f" || args[index] == "--format") && index + 1 < args.len() {
            args[index + 1] = format_id.to_string();
            return;
        }
        if let Some(value) = args[index]
            .strip_prefix("--format=")
            .or_else(|| args[index].strip_prefix("-f"))
        {
            let _ = value;
            args[index] = format!("--format={format_id}");
            return;
        }
    }
    insert_before_url(args, url, &["-f".to_string(), format_id.to_string()]);
}

/// The `FINAL_FILE=` marker prefix printed via
/// `--print after_move:FINAL_FILE=%(filepath)s`.
const FINAL_FILE_PREFIX: &str = "FINAL_FILE=";

/// Extract the printed final path from an output line, if it is the
/// `after_move` marker line this module asked yt-dlp to print.
fn parse_final_file_line(line: &str) -> Option<PathBuf> {
    let path = line.trim().strip_prefix(FINAL_FILE_PREFIX)?.trim();
    if path.is_empty() {
        None
    } else {
        Some(PathBuf::from(path))
    }
}

/// True for the post-processing banner lines (`[Merger]`,
/// `[ExtractAudio]`, …) with which yt-dlp announces the conversion /
/// muxing phase after the transfer itself is done — the lines the
/// Kotlin code mapped onto its `PROCESSING` state.
fn is_processing_line(line: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "[Merger]",
        "[ExtractAudio]",
        "[EmbedThumbnail]",
        "[Metadata]",
        "[VideoConvertor]",
        "[Fixup",
        "[MoveFiles]",
    ];
    let line = line.trim_start();
    PREFIXES.iter().any(|prefix| line.starts_with(prefix))
}

/// Resolve the finished file after a successful run.
///
/// Order, mirroring Kotlin `resolveFinalFile`:
/// 1. the `--print`ed path, when it exists on disk;
/// 2. the expected path itself, when it exists;
/// 3. the most recently modified file in `download_dir` whose name
///    starts with the expected file stem, skipping subtitle files
///    (`.srt` / `.vtt`) and partial downloads (`.part` / `.ytdl` /
///    `.tmp` / `.temp`);
/// 4. the printed path even though it was not found (Kotlin still
///    recorded it as the task's file path), else the expected path.
fn resolve_final_path(printed: Option<&Path>, expected: &Path, download_dir: &Path) -> PathBuf {
    if let Some(printed) = printed {
        if printed.is_file() {
            return printed.to_path_buf();
        }
    }
    if expected.is_file() {
        return expected.to_path_buf();
    }

    let stem = expected
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    if !stem.is_empty() {
        if let Ok(entries) = std::fs::read_dir(download_dir) {
            let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().into_owned();
                if !name.starts_with(&stem) {
                    continue;
                }
                let lower = name.to_ascii_lowercase();
                if lower.ends_with(".srt")
                    || lower.ends_with(".vtt")
                    || lower.ends_with(".part")
                    || lower.ends_with(".ytdl")
                    || lower.ends_with(".tmp")
                    || lower.ends_with(".temp")
                {
                    continue;
                }
                let modified = entry
                    .metadata()
                    .and_then(|meta| meta.modified())
                    .unwrap_or(UNIX_EPOCH);
                if best
                    .as_ref()
                    .map(|(time, _)| modified > *time)
                    .unwrap_or(true)
                {
                    best = Some((modified, path));
                }
            }
            if let Some((_, path)) = best {
                return path;
            }
        }
    }

    printed
        .map(Path::to_path_buf)
        .unwrap_or_else(|| expected.to_path_buf())
}

/// Run one download job to completion, streaming progress events.
///
/// Emits [`EngineEvent::JobUpdated`] when the job starts, on every
/// parsed progress line, and when post-processing begins; on success
/// it additionally emits `JobCompleted` and `QueueChanged`, and on
/// failure `JobFailed` and `QueueChanged`. Sends are best-effort: a
/// dropped receiver never aborts the download.
///
/// On success the returned path is the resolved final file (see
/// [`resolve_final_path`]) and the completed event clone carries it
/// in `output_path` with `progress == 100.0`. On failure the returned
/// error is [`EngineError::ToolMissing`] when no yt-dlp command is
/// available, or [`EngineError::Process`] with the last `ERROR:` line
/// (or stderr tail) when yt-dlp exits non-zero.
pub async fn run_download(
    tools: &ToolPaths,
    job: &DownloadJob,
    settings: &EngineSettings,
    tx: mpsc::Sender<EngineEvent>,
) -> EngineResult<PathBuf> {
    let mut current = job.clone();

    // Local helper closures cannot borrow `tx` mutably across awaits
    // in a loop, so events are sent through small inline blocks below.

    let Some(spec) = ytdlp_command(tools) else {
        let message = "yt-dlp not found on PATH or via uv".to_string();
        current.status = DownloadStatus::Failed;
        current.error = Some(message.clone());
        current.updated_at = now_secs(current.updated_at);
        let _ = tx.send(EngineEvent::JobUpdated(current.clone())).await;
        let _ = tx
            .send(EngineEvent::JobFailed {
                id: job.id.clone(),
                error: message.clone(),
            })
            .await;
        let _ = tx.send(EngineEvent::QueueChanged).await;
        return Err(EngineError::ToolMissing(message));
    };

    let (download_dir, output_template, expected_path) = output_target(job, settings);
    tokio::fs::create_dir_all(&download_dir).await?;

    let cookies: Option<&Path> = settings
        .cookies_path
        .as_deref()
        .filter(|path| path.is_file());
    let mut args = download_args(
        &job.url,
        job.preset,
        settings.mp3_bitrate,
        &output_template,
        cookies,
        &settings.subtitle_langs,
    );
    if let Some(format_id) = job.format_id.as_deref() {
        apply_format_id(&mut args, &job.url, format_id);
    }

    let mut extra: Vec<String> = Vec::new();
    if let Some(ffmpeg) = tools.ffmpeg.as_deref() {
        // Kotlin passed the ffmpeg *directory* (yt-dlp expects a
        // location it can find the ffmpeg/ffprobe pair in).
        let location = ffmpeg
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(ffmpeg);
        extra.push("--ffmpeg-location".to_string());
        extra.push(location.to_string_lossy().into_owned());
    }
    extra.push("--print".to_string());
    extra.push(format!("after_move:{FINAL_FILE_PREFIX}%(filepath)s"));
    insert_before_url(&mut args, &job.url, &extra);

    current.status = DownloadStatus::Running;
    current.error = None;
    current.updated_at = now_secs(current.updated_at);
    let _ = tx.send(EngineEvent::JobUpdated(current.clone())).await;

    let mut child = Command::new(&spec.program)
        .args(&spec.prefix_args)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(EngineError::Io)?;

    let stdout = child.stdout.take().ok_or_else(|| EngineError::Process {
        tool: "yt-dlp".to_string(),
        stderr: "yt-dlp stdout was not piped".to_string(),
    })?;
    let stderr = child.stderr.take().ok_or_else(|| EngineError::Process {
        tool: "yt-dlp".to_string(),
        stderr: "yt-dlp stderr was not piped".to_string(),
    })?;

    // Drain stderr concurrently so a chatty yt-dlp cannot block on a
    // full pipe while we are reading stdout; keep its lines for the
    // failure message.
    let stderr_task = tokio::spawn(async move {
        let mut lines = BufReader::new(stderr).lines();
        let mut collected: Vec<String> = Vec::new();
        while let Ok(Some(line)) = lines.next_line().await {
            let trimmed = line.trim().to_string();
            if !trimmed.is_empty() {
                collected.push(trimmed);
            }
        }
        collected
    });

    let mut printed_path: Option<PathBuf> = None;
    let mut last_error_line = String::new();
    let mut processing = false;
    {
        let mut lines = BufReader::new(stdout).lines();
        while let Some(line) = lines.next_line().await? {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(path) = parse_final_file_line(trimmed) {
                printed_path = Some(path);
                continue;
            }
            if is_processing_line(trimmed) {
                if !processing || current.progress < 95.0 {
                    processing = true;
                    current.status = DownloadStatus::Running;
                    current.progress = current.progress.max(95.0);
                    current.speed_bps = None;
                    current.eta_secs = None;
                    current.updated_at = now_secs(current.updated_at);
                    let _ = tx.send(EngineEvent::JobUpdated(current.clone())).await;
                }
                continue;
            }
            if let Some(update) = parse_progress_line(trimmed) {
                current.status = DownloadStatus::Running;
                current.progress = update.percent.clamp(0.0, 100.0);
                current.downloaded = update.downloaded;
                if update.total.is_some() {
                    current.filesize = update.total;
                }
                current.speed_bps = update.speed_bps;
                current.eta_secs = update.eta_secs;
                current.updated_at = now_secs(current.updated_at);
                let _ = tx.send(EngineEvent::JobUpdated(current.clone())).await;
                continue;
            }
            if let Some(error) = trimmed.strip_prefix("ERROR:") {
                last_error_line = format!("ERROR:{}", error);
            }
        }
    }

    let status = child.wait().await.map_err(EngineError::Io)?;
    let stderr_lines = stderr_task.await.unwrap_or_default();
    if last_error_line.is_empty() {
        if let Some(error) = stderr_lines
            .iter()
            .rev()
            .find(|line| line.starts_with("ERROR:"))
        {
            last_error_line = error.clone();
        }
    }

    if status.success() {
        let resolved = resolve_final_path(printed_path.as_deref(), &expected_path, &download_dir);
        let final_size = tokio::fs::metadata(&resolved)
            .await
            .map(|meta| meta.len())
            .ok()
            .or(current.filesize)
            .unwrap_or(current.downloaded);

        current.status = DownloadStatus::Completed;
        current.progress = 100.0;
        current.speed_bps = None;
        current.eta_secs = None;
        current.filesize = Some(final_size);
        current.downloaded = final_size;
        current.error = None;
        current.output_path = resolved.to_string_lossy().into_owned();
        current.updated_at = now_secs(current.updated_at);
        let _ = tx.send(EngineEvent::JobUpdated(current.clone())).await;
        let _ = tx
            .send(EngineEvent::JobCompleted {
                id: job.id.clone(),
                path: current.output_path.clone(),
            })
            .await;
        let _ = tx.send(EngineEvent::QueueChanged).await;
        return Ok(resolved);
    }

    let message = if !last_error_line.is_empty() {
        last_error_line
    } else if let Some(tail) = stderr_lines.last() {
        tail.clone()
    } else {
        match status.code() {
            Some(code) => format!("Download failed (exit {code})"),
            None => "Download failed (yt-dlp terminated by signal)".to_string(),
        }
    };

    current.status = DownloadStatus::Failed;
    current.speed_bps = None;
    current.eta_secs = None;
    current.error = Some(message.clone());
    current.updated_at = now_secs(current.updated_at);
    let _ = tx.send(EngineEvent::JobUpdated(current.clone())).await;
    let _ = tx
        .send(EngineEvent::JobFailed {
            id: job.id.clone(),
            error: message.clone(),
        })
        .await;
    let _ = tx.send(EngineEvent::QueueChanged).await;
    Err(EngineError::Process {
        tool: "yt-dlp".to_string(),
        stderr: message,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use snaptube_core::site::Platform;

    fn sample_job(output_path: &str) -> DownloadJob {
        DownloadJob {
            id: "job-1".to_string(),
            url: "https://www.youtube.com/watch?v=abc123".to_string(),
            title: "Sample Video: Part 1?".to_string(),
            platform: Platform::YouTube,
            format_id: None,
            preset: PresetKind::High720,
            output_path: output_path.to_string(),
            status: DownloadStatus::Queued,
            progress: 0.0,
            speed_bps: None,
            eta_secs: None,
            filesize: None,
            downloaded: 0,
            error: None,
            created_at: 1_700_000_000,
            updated_at: 1_700_000_000,
        }
    }

    fn sample_settings() -> EngineSettings {
        EngineSettings {
            download_dir: "/downloads".to_string(),
            mp3_bitrate: 192,
            cookies_path: None,
            subtitle_langs: Vec::new(),
            concurrent_limit: 3,
        }
    }

    #[test]
    fn engine_settings_default_matches_kotlin_defaults() {
        let settings = EngineSettings::default();
        assert_eq!(settings.mp3_bitrate, 192);
        assert_eq!(settings.concurrent_limit, 3);
        assert_eq!(settings.cookies_path, None);
        assert!(settings.subtitle_langs.is_empty());
        assert!(!settings.download_dir.is_empty());
    }

    #[test]
    fn engine_settings_from_app_settings_maps_fields() {
        let app = AppSettings {
            download_dir: "/music".to_string(),
            mp3_bitrate: 320,
            cookies_path: Some("/tmp/cookies.txt".to_string()),
            concurrent_limit: 5,
            ..AppSettings::default()
        };
        let settings = EngineSettings::from(&app);
        assert_eq!(settings.download_dir, "/music");
        assert_eq!(settings.mp3_bitrate, 320);
        assert_eq!(
            settings.cookies_path,
            Some(PathBuf::from("/tmp/cookies.txt"))
        );
        assert_eq!(settings.concurrent_limit, 5);

        // An empty cookies string (the Kotlin "unset" value) is None.
        let app = AppSettings {
            cookies_path: Some("  ".to_string()),
            ..AppSettings::default()
        };
        assert_eq!(EngineSettings::from(app).cookies_path, None);
    }

    #[test]
    fn output_target_keeps_job_directory_and_stem() {
        let job = sample_job("/music/My Song.mp3");
        let (dir, template, expected) = output_target(&job, &sample_settings());
        assert_eq!(dir, PathBuf::from("/music"));
        assert_eq!(template, "/music/My Song.%(ext)s");
        assert_eq!(expected, PathBuf::from("/music/My Song.mp3"));
    }

    #[test]
    fn output_target_falls_back_to_settings_dir_and_sanitised_title() {
        let job = sample_job("");
        let (dir, template, expected) = output_target(&job, &sample_settings());
        assert_eq!(dir, PathBuf::from("/downloads"));
        assert_eq!(template, "/downloads/Sample Video_ Part 1_.%(ext)s");
        assert_eq!(
            expected,
            PathBuf::from("/downloads/Sample Video_ Part 1_.mp4")
        );

        let mut mp3_job = sample_job("");
        mp3_job.preset = PresetKind::ClassicMp3;
        let (_, _, expected) = output_target(&mp3_job, &sample_settings());
        assert!(expected.to_string_lossy().ends_with(".mp3"));
    }

    #[test]
    fn insert_before_url_puts_extras_before_trailing_url() {
        let mut args = vec![
            "-f".to_string(),
            "best".to_string(),
            "https://example.com/watch".to_string(),
        ];
        insert_before_url(
            &mut args,
            "https://example.com/watch",
            &[
                "--print".to_string(),
                "after_move:FINAL_FILE=%(filepath)s".to_string(),
            ],
        );
        assert_eq!(
            args,
            vec![
                "-f",
                "best",
                "--print",
                "after_move:FINAL_FILE=%(filepath)s",
                "https://example.com/watch"
            ]
        );
    }

    #[test]
    fn apply_format_id_replaces_preset_selector() {
        let mut args = vec![
            "-f".to_string(),
            "bestaudio/best".to_string(),
            "https://example.com/watch".to_string(),
        ];
        apply_format_id(&mut args, "https://example.com/watch", "140");
        assert_eq!(args[1], "140");
        assert_eq!(args.len(), 3);
    }

    #[test]
    fn apply_format_id_inserts_when_no_selector_present() {
        let mut args = vec![
            "--no-warnings".to_string(),
            "https://example.com/watch".to_string(),
        ];
        apply_format_id(&mut args, "https://example.com/watch", "22");
        assert_eq!(
            args,
            vec!["--no-warnings", "-f", "22", "https://example.com/watch"]
        );
        // Blank ids are a no-op.
        apply_format_id(&mut args, "https://example.com/watch", "  ");
        assert_eq!(args.len(), 4);
    }

    #[test]
    fn final_file_line_parsing() {
        assert_eq!(
            parse_final_file_line("FINAL_FILE=/downloads/Song.mp3"),
            Some(PathBuf::from("/downloads/Song.mp3"))
        );
        assert_eq!(
            parse_final_file_line("  FINAL_FILE= /downloads/a b.mp4 "),
            Some(PathBuf::from("/downloads/a b.mp4"))
        );
        assert_eq!(parse_final_file_line("FINAL_FILE="), None);
        assert_eq!(parse_final_file_line("[download] 50% of 10MiB"), None);
    }

    #[test]
    fn processing_lines_are_recognised() {
        assert!(is_processing_line(
            "[Merger] Merging formats into \"x.mp4\""
        ));
        assert!(is_processing_line("[ExtractAudio] Destination: x.mp3"));
        assert!(is_processing_line("[EmbedThumbnail] ffmpeg: ..."));
        assert!(is_processing_line("[Metadata] Adding metadata to 'x.mp4'"));
        assert!(!is_processing_line("[download]  42.0% of 10.00MiB"));
        assert!(!is_processing_line("[youtube] Extracting URL"));
    }

    #[test]
    fn resolve_prefers_existing_printed_path() {
        let dir = std::env::temp_dir().join(format!(
            "snaptube-download-test-printed-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let printed = dir.join("actual.mkv");
        std::fs::write(&printed, b"x").unwrap();
        let expected = dir.join("expected.mp4");
        let resolved = resolve_final_path(Some(&printed), &expected, &dir);
        assert_eq!(resolved, printed);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn resolve_scans_directory_skipping_partials_and_subtitles() {
        let dir = std::env::temp_dir().join(format!(
            "snaptube-download-test-scan-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("My Video.srt"), b"subs").unwrap();
        std::fs::write(dir.join("My Video.mp4.part"), b"partial").unwrap();
        let media = dir.join("My Video.webm");
        std::fs::write(&media, b"media").unwrap();
        std::fs::write(dir.join("Other.mp4"), b"other").unwrap();

        let expected = dir.join("My Video.mp4");
        let resolved = resolve_final_path(None, &expected, &dir);
        assert_eq!(resolved, media);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn resolve_falls_back_to_printed_then_expected() {
        let dir = Path::new("/nonexistent-snaptube-dir");
        let expected = dir.join("Title.mp4");
        let printed = dir.join("Printed.mp4");
        assert_eq!(resolve_final_path(Some(&printed), &expected, dir), printed);
        assert_eq!(resolve_final_path(None, &expected, dir), expected);
    }
}
