//! yt-dlp extraction and YouTube search.
//!
//! Port of the `extractInfo` / `search` paths of the Kotlin
//! `engine/YtDlpService.kt`:
//!
//! * [`extract_info`] runs yt-dlp with the argv built by
//!   `ytdlp_args::extract_args` (the Kotlin `--dump-single-json`
//!   invocation, including the YouTube extractor args and the
//!   25-entry playlist cap that live in that builder) and parses the
//!   JSON with `ytdlp_parse::parse_extract_json`. If yt-dlp fails and
//!   the URL points directly at a media file (`.mp4`, `.mp3`, …), it
//!   falls back to a synthesized single-format result, exactly like
//!   the Kotlin `buildDirectStreamFallbackInfo`.
//! * [`search_youtube`] runs yt-dlp with
//!   `ytdlp_args::search_args` (a `ytsearch<limit>:` target) and
//!   parses the output with `ytdlp_parse::parse_search_json_lines`;
//!   if the tool emitted one flat-playlist JSON document instead of
//!   JSON lines, the document's entries are used.
//!
//! External tools are spawned strictly as argv arrays through the
//! `CommandSpec` returned by `toolchain::ytdlp_command` (which already
//! encodes the `uv tool run yt-dlp` fallback) — never through a shell.

use std::process::Stdio;

use snaptube_core::{ExtractResult, MediaFormat, MediaItem, MediaKind};
use tokio::process::Command;

use crate::error::{EngineError, EngineResult};
use crate::toolchain::{ytdlp_command, CommandSpec, ToolPaths};
use crate::ytdlp_args::{extract_args, search_args};
use crate::ytdlp_parse::{parse_extract_json, parse_search_json_lines};

/// Extract full metadata, formats and subtitles for `url` by running
/// yt-dlp and parsing its `-J` JSON output.
///
/// Returns [`EngineError::ToolMissing`] when no yt-dlp command (direct
/// binary or `uv tool run yt-dlp`) is available, and
/// [`EngineError::Process`] with the last non-empty stderr line when
/// yt-dlp exits unsuccessfully — unless `url` is a direct media-file
/// URL, in which case a synthesized direct-stream result is returned
/// instead (Kotlin parity).
pub async fn extract_info(tools: &ToolPaths, url: &str) -> EngineResult<ExtractResult> {
    let url = url.trim();
    if url.is_empty() {
        return Err(EngineError::Invalid("empty URL".to_string()));
    }
    let spec = require_ytdlp(tools)?;
    let args = extract_args(url);
    match run_ytdlp(&spec, &args).await {
        Ok(stdout) => parse_extract_json(&stdout),
        Err(err) => {
            if is_direct_stream_url(url) {
                Ok(direct_stream_result(url))
            } else {
                Err(err)
            }
        }
    }
}

/// Search YouTube for `query`, returning at most `limit` items.
///
/// A blank query yields an empty vec without spawning yt-dlp (Kotlin
/// parity). Errors follow the same rules as [`extract_info`], except
/// there is no direct-stream fallback for search.
pub async fn search_youtube(
    tools: &ToolPaths,
    query: &str,
    limit: u32,
) -> EngineResult<Vec<MediaItem>> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let spec = require_ytdlp(tools)?;
    let args = search_args(query, limit.max(1));
    let stdout = run_ytdlp(&spec, &args).await?;
    let items = parse_search_json_lines(&stdout);
    if !items.is_empty() {
        return Ok(items);
    }
    // Fallback: the search command may have emitted a single
    // flat-playlist JSON document (`--dump-single-json`) rather than
    // one JSON object per line; its entries are the search results.
    if stdout.trim_start().starts_with('{') {
        if let Ok(result) = parse_extract_json(&stdout) {
            if !result.entries.is_empty() {
                return Ok(result.entries);
            }
        }
    }
    Ok(items)
}

/// Resolve the yt-dlp [`CommandSpec`] or report the tool as missing.
fn require_ytdlp(tools: &ToolPaths) -> EngineResult<CommandSpec> {
    ytdlp_command(tools).ok_or_else(|| EngineError::ToolMissing("yt-dlp".to_string()))
}

/// Spawn yt-dlp with `prefix_args` + `args` (argv only, no shell) and
/// return its stdout on success.
///
/// On a non-zero exit — or a successful exit with blank stdout, which
/// the Kotlin service also treated as failure — returns
/// [`EngineError::Process`] carrying the last non-empty stderr line,
/// or a generic exit-code message when stderr has none.
async fn run_ytdlp(spec: &CommandSpec, args: &[String]) -> EngineResult<String> {
    let output = Command::new(&spec.program)
        .args(&spec.prefix_args)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    if output.status.success() && !stdout.trim().is_empty() {
        return Ok(stdout);
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(EngineError::Process {
        tool: "yt-dlp".to_string(),
        stderr: stderr_tail(&stderr, output.status.code()),
    })
}

/// The last non-empty line of `stderr`, or a fallback message naming
/// the exit code — mirrors the Kotlin `executeCommand` error choice.
fn stderr_tail(stderr: &str, exit_code: Option<i32>) -> String {
    stderr
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .map(|line| line.trim().to_string())
        .unwrap_or_else(|| match exit_code {
            Some(code) => format!("yt-dlp exited with code {code}"),
            None => "yt-dlp was terminated by a signal".to_string(),
        })
}

/// Whether `url` points directly at a streamable media file, ignoring
/// any query string or fragment (Kotlin `isDirectStreamUrl`).
fn is_direct_stream_url(url: &str) -> bool {
    let clean = url
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    [
        ".mp4", ".webm", ".m3u8", ".mpd", ".mp3", ".m4a", ".ogg", ".aac", ".mov",
    ]
    .iter()
    .any(|ext| clean.ends_with(ext))
}

/// Synthesize an [`ExtractResult`] for a direct media-file URL that
/// yt-dlp could not handle (Kotlin `buildDirectStreamFallbackInfo`):
/// one `direct_<ext>` format for the stream itself, playable as-is.
fn direct_stream_result(url: &str) -> ExtractResult {
    let clean_path = url.split(['?', '#']).next().unwrap_or(url);
    let lower = clean_path.to_ascii_lowercase();
    let is_audio = [".mp3", ".m4a", ".ogg", ".aac"]
        .iter()
        .any(|ext| lower.ends_with(ext));
    let ext = clean_path
        .rsplit('.')
        .next()
        .filter(|ext| !ext.is_empty() && !ext.contains('/'))
        .map(|ext| ext.to_ascii_lowercase())
        .filter(|ext| ext.len() <= 6)
        .unwrap_or_else(|| {
            if is_audio {
                "mp3".to_string()
            } else {
                "mp4".to_string()
            }
        });

    let file_name = clean_path.rsplit('/').next().unwrap_or("");
    let stem = match file_name.rsplit_once('.') {
        Some((stem, _ext)) => stem.to_string(),
        None => file_name.to_string(),
    };
    let title = if stem.trim().is_empty() {
        "Web Media Stream".to_string()
    } else {
        stem
    };

    let item = MediaItem {
        id: url.to_string(),
        url: url.to_string(),
        title,
        platform: snaptube_core::detect::detect_platform(url),
        duration_secs: None,
        thumbnail: None,
        uploader: None,
        kind: if is_audio {
            MediaKind::Audio
        } else {
            MediaKind::Video
        },
        view_count: None,
        is_live: false,
    };
    let format = MediaFormat {
        format_id: format!("direct_{ext}"),
        ext,
        height: None,
        width: None,
        fps: None,
        vcodec: if is_audio {
            "none".to_string()
        } else {
            String::new()
        },
        acodec: String::new(),
        filesize: None,
        tbr: None,
        abr: None,
        note: "Direct browser stream".to_string(),
    };
    ExtractResult {
        item,
        formats: vec![format],
        subtitles: Vec::new(),
        entries: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_tools() -> ToolPaths {
        ToolPaths {
            ytdlp: None,
            ffmpeg: None,
            uv: None,
        }
    }

    #[test]
    fn direct_stream_url_detects_media_extensions() {
        assert!(is_direct_stream_url("https://example.com/video.mp4"));
        assert!(is_direct_stream_url(
            "https://example.com/CLIP.WEBM?token=abc"
        ));
        assert!(is_direct_stream_url(
            "https://example.com/live/stream.m3u8#frag"
        ));
        assert!(is_direct_stream_url("https://example.com/song.m4a"));
        assert!(is_direct_stream_url("https://example.com/movie.mov"));
    }

    #[test]
    fn direct_stream_url_rejects_pages_and_lookalikes() {
        assert!(!is_direct_stream_url(
            "https://www.youtube.com/watch?v=abc123"
        ));
        assert!(!is_direct_stream_url("https://example.com/video.mp4.html"));
        assert!(!is_direct_stream_url("https://example.com/mp4"));
        assert!(!is_direct_stream_url(""));
    }

    #[test]
    fn direct_stream_result_for_video() {
        let result = direct_stream_result("https://example.com/media/My%20Clip.mp4?dl=1");
        assert_eq!(result.item.kind, MediaKind::Video);
        assert_eq!(result.item.title, "My%20Clip");
        assert_eq!(result.formats.len(), 1);
        assert_eq!(result.formats[0].format_id, "direct_mp4");
        assert_eq!(result.formats[0].ext, "mp4");
        assert!(result.subtitles.is_empty());
        assert!(result.entries.is_empty());
    }

    #[test]
    fn direct_stream_result_for_audio() {
        let result = direct_stream_result("https://example.com/track.mp3");
        assert_eq!(result.item.kind, MediaKind::Audio);
        assert_eq!(result.item.title, "track");
        assert_eq!(result.formats[0].format_id, "direct_mp3");
        assert_eq!(result.formats[0].vcodec, "none");
    }

    #[test]
    fn stderr_tail_picks_last_nonempty_line() {
        assert_eq!(
            stderr_tail("WARNING: something\n\nERROR: Video unavailable\n", Some(1)),
            "ERROR: Video unavailable"
        );
    }

    #[test]
    fn stderr_tail_falls_back_to_exit_code() {
        assert_eq!(stderr_tail("", Some(2)), "yt-dlp exited with code 2");
        assert_eq!(
            stderr_tail("  \n", None),
            "yt-dlp was terminated by a signal"
        );
    }

    #[tokio::test]
    async fn extract_info_without_tool_is_tool_missing() {
        let err = extract_info(&no_tools(), "https://www.youtube.com/watch?v=abc123")
            .await
            .unwrap_err();
        assert!(matches!(err, EngineError::ToolMissing(ref tool) if tool == "yt-dlp"));
    }

    #[tokio::test]
    async fn extract_info_rejects_empty_url() {
        let err = extract_info(&no_tools(), "   ").await.unwrap_err();
        assert!(matches!(err, EngineError::Invalid(_)));
    }

    #[tokio::test]
    async fn search_youtube_blank_query_returns_empty_without_tool() {
        let items = search_youtube(&no_tools(), "  ", 10).await.unwrap();
        assert!(items.is_empty());
    }

    #[tokio::test]
    async fn search_youtube_without_tool_is_tool_missing() {
        let err = search_youtube(&no_tools(), "lofi beats", 10)
            .await
            .unwrap_err();
        assert!(matches!(err, EngineError::ToolMissing(ref tool) if tool == "yt-dlp"));
    }
}
