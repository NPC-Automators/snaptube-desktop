//! Video comments via yt-dlp.
//!
//! Port of `YtDlpService.fetchComments` / `YtDlpService.parseCommentsJson`
//! in the Kotlin `engine/YtDlpService.kt`:
//!
//! * [`fetch_comments`] runs yt-dlp extract-style —
//!   `--dump-single-json --skip-download --write-comments` with the
//!   YouTube extractor arg `youtube:max_comments=<limit>,all,0,0`
//!   (the Kotlin service hard-coded a limit of 15; here the caller's
//!   `limit` takes that slot, and `0` selects the Kotlin default) —
//!   and parses stdout with [`parse_comments_json`].
//! * [`parse_comments_json`] is pure: it reads the `comments` array of
//!   a yt-dlp `-J` document into [`VideoComment`]s.
//!
//! yt-dlp comment objects carry more fields than the Kotlin
//! `VideoComment` model has (`id`, `timestamp`, `is_favorited`,
//! `author_id`, …); like the Kotlin parser, only the fields the model
//! holds are mapped — `author`, `text`, `like_count`, and the
//! human-readable `time_text` (some extractors spell it `_time_text`,
//! which the Kotlin parser read).
//!
//! External tools are spawned strictly as argv arrays through the
//! `CommandSpec` returned by `toolchain::ytdlp_command` (which already
//! encodes the `uv tool run yt-dlp` fallback) — never through a shell.

use std::process::Stdio;

use serde_json::Value;
use snaptube_core::ui_model::VideoComment;
use tokio::process::Command;

use crate::error::{EngineError, EngineResult};
use crate::toolchain::{ytdlp_command, CommandSpec, ToolPaths};

/// Comment cap used when the caller passes `limit == 0` — the value
/// the Kotlin `fetchComments` hard-coded in its extractor args.
const DEFAULT_LIMIT: u32 = 15;

/// Parse the `comments` array of a yt-dlp `-J` JSON document into
/// [`VideoComment`]s, in the order yt-dlp returned them.
///
/// Mapping per entry (Kotlin `parseCommentsJson` parity):
///
/// * `text` — trimmed; entries whose text is missing, not a string,
///   or blank after trimming are skipped.
/// * `author` — falls back to `"User"` when missing or blank.
/// * `like_count` — rendered as `"<n> likes"` in `likes_text` when
///   positive, otherwise an empty string.
/// * `time_text` — copied into `time_text`; the `_time_text` spelling
///   is accepted as a fallback.
///
/// A document that is not valid JSON, is not an object, or has no
/// `comments` array yields an empty vec rather than an error — this
/// is a pure, infallible parser by contract.
pub fn parse_comments_json(text: &str) -> Vec<VideoComment> {
    let Ok(root) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let Some(comments) = root.get("comments").and_then(Value::as_array) else {
        return Vec::new();
    };
    comments.iter().filter_map(parse_comment).collect()
}

/// Map one yt-dlp comment object to a [`VideoComment`], or `None`
/// when it has no usable text (see [`parse_comments_json`]).
fn parse_comment(entry: &Value) -> Option<VideoComment> {
    let obj = entry.as_object()?;
    let text = obj
        .get("text")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())?;
    let author = obj
        .get("author")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|author| !author.is_empty())
        .unwrap_or("User");
    let likes = like_count(obj.get("like_count"));
    let time_text = obj
        .get("time_text")
        .and_then(Value::as_str)
        .or_else(|| obj.get("_time_text").and_then(Value::as_str))
        .unwrap_or("");
    Some(VideoComment {
        author: author.to_string(),
        text: text.to_string(),
        likes_text: if likes > 0 {
            format!("{likes} likes")
        } else {
            String::new()
        },
        time_text: time_text.to_string(),
    })
}

/// Read a yt-dlp `like_count`, tolerating integer, unsigned, and
/// float encodings; anything else (or a negative value) counts as 0.
fn like_count(value: Option<&Value>) -> i64 {
    match value {
        Some(Value::Number(n)) => n
            .as_i64()
            .or_else(|| n.as_u64().map(|v| v.min(i64::MAX as u64) as i64))
            .or_else(|| n.as_f64().map(|v| v as i64))
            .unwrap_or(0)
            .max(0),
        _ => 0,
    }
}

/// Fetch up to `limit` comments for `url` by running yt-dlp with
/// `--write-comments --skip-download` and parsing its `-J` output.
///
/// `limit == 0` selects [`DEFAULT_LIMIT`] (the Kotlin hard-coded
/// cap). The parsed list is also truncated to the effective limit,
/// in case an extractor returns more than it was asked for.
///
/// # Errors
/// [`EngineError::Invalid`] for a blank URL,
/// [`EngineError::ToolMissing`] when no yt-dlp command (direct binary
/// or `uv tool run yt-dlp`) is available, and
/// [`EngineError::Process`] with the last non-empty stderr line when
/// yt-dlp exits unsuccessfully.
pub async fn fetch_comments(
    tools: &ToolPaths,
    url: &str,
    limit: u32,
) -> EngineResult<Vec<VideoComment>> {
    let url = url.trim();
    if url.is_empty() {
        return Err(EngineError::Invalid("empty URL".to_string()));
    }
    let effective_limit = if limit == 0 { DEFAULT_LIMIT } else { limit };
    let spec = require_ytdlp(tools)?;
    let args = comments_args(url, effective_limit);
    let stdout = run_ytdlp(&spec, &args).await?;
    let mut comments = parse_comments_json(&stdout);
    comments.truncate(effective_limit as usize);
    Ok(comments)
}

/// Build the yt-dlp argv for a comments fetch (Kotlin
/// `fetchComments`): dump one JSON document, download nothing, ask
/// the YouTube extractor for comments, and stay quiet. The URL is
/// the final argument.
fn comments_args(url: &str, limit: u32) -> Vec<String> {
    vec![
        "--dump-single-json".to_string(),
        "--skip-download".to_string(),
        "--write-comments".to_string(),
        "--extractor-args".to_string(),
        format!("youtube:max_comments={limit},all,0,0"),
        "--no-warnings".to_string(),
        url.to_string(),
    ]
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixture mirroring the Kotlin `ytDlpServiceParsesVideoCommentsJson`
    /// test, extended with the full field set yt-dlp emits (`id`,
    /// `timestamp`, `is_favorited`) and the `time_text` spelling.
    const FIXTURE: &str = r#"{
      "id": "dQw4w9WgXcQ",
      "title": "Some video",
      "comments": [
        {
          "id": "Ugx1",
          "author": "@alice",
          "author_id": "UCalice",
          "text": "Great track!",
          "timestamp": 1735689600,
          "time_text": "2 days ago",
          "like_count": 42,
          "is_favorited": true
        },
        {
          "id": "Ugx2",
          "author": "@blank",
          "text": "   ",
          "timestamp": 1735689600,
          "time_text": "2 days ago",
          "like_count": 0,
          "is_favorited": false
        },
        {
          "id": "Ugx3",
          "author": "@bob",
          "text": "Clean desktop build",
          "timestamp": 1735776000,
          "_time_text": "1 hour ago",
          "like_count": 0,
          "is_favorited": false
        }
      ]
    }"#;

    #[test]
    fn parses_fixture_comments() {
        let comments = parse_comments_json(FIXTURE);
        assert_eq!(comments.len(), 2);

        assert_eq!(comments[0].author, "@alice");
        assert_eq!(comments[0].text, "Great track!");
        assert_eq!(comments[0].likes_text, "42 likes");
        assert_eq!(comments[0].time_text, "2 days ago");

        assert_eq!(comments[1].author, "@bob");
        assert_eq!(comments[1].text, "Clean desktop build");
        assert_eq!(comments[1].likes_text, "");
        assert_eq!(comments[1].time_text, "1 hour ago");
    }

    #[test]
    fn blank_text_entries_are_skipped() {
        let comments = parse_comments_json(
            r#"{"comments": [
                {"author": "@a", "text": ""},
                {"author": "@b"},
                {"author": "@c", "text": "  hi  "}
            ]}"#,
        );
        assert_eq!(comments.len(), 1);
        assert_eq!(comments[0].text, "hi");
    }

    #[test]
    fn missing_author_falls_back_to_user() {
        let comments = parse_comments_json(
            r#"{"comments": [
                {"text": "no author"},
                {"author": "  ", "text": "blank author"}
            ]}"#,
        );
        assert_eq!(comments.len(), 2);
        assert_eq!(comments[0].author, "User");
        assert_eq!(comments[1].author, "User");
    }

    #[test]
    fn like_count_rendering() {
        let comments = parse_comments_json(
            r#"{"comments": [
                {"author": "@a", "text": "one", "like_count": 1},
                {"author": "@b", "text": "none"},
                {"author": "@c", "text": "negative", "like_count": -3},
                {"author": "@d", "text": "float", "like_count": 7.0}
            ]}"#,
        );
        assert_eq!(comments.len(), 4);
        assert_eq!(comments[0].likes_text, "1 likes");
        assert_eq!(comments[1].likes_text, "");
        assert_eq!(comments[2].likes_text, "");
        assert_eq!(comments[3].likes_text, "7 likes");
    }

    #[test]
    fn time_text_prefers_time_text_over_underscore_spelling() {
        let comments = parse_comments_json(
            r#"{"comments": [
                {"author": "@a", "text": "x", "time_text": "3 weeks ago", "_time_text": "other"},
                {"author": "@b", "text": "y"}
            ]}"#,
        );
        assert_eq!(comments[0].time_text, "3 weeks ago");
        assert_eq!(comments[1].time_text, "");
    }

    #[test]
    fn missing_or_malformed_documents_yield_empty() {
        assert!(parse_comments_json("").is_empty());
        assert!(parse_comments_json("not json").is_empty());
        assert!(parse_comments_json("{}").is_empty());
        assert!(parse_comments_json(r#"{"comments": null}"#).is_empty());
        assert!(parse_comments_json(r#"{"comments": "nope"}"#).is_empty());
        assert!(parse_comments_json(r#"{"comments": [42, null]}"#).is_empty());
        assert!(parse_comments_json("[]").is_empty());
    }

    #[test]
    fn comments_args_match_kotlin_invocation() {
        let args = comments_args("https://www.youtube.com/watch?v=abc123", 15);
        assert_eq!(
            args,
            vec![
                "--dump-single-json",
                "--skip-download",
                "--write-comments",
                "--extractor-args",
                "youtube:max_comments=15,all,0,0",
                "--no-warnings",
                "https://www.youtube.com/watch?v=abc123",
            ]
        );
    }

    #[test]
    fn comments_args_carry_the_requested_limit() {
        let args = comments_args("https://example.com/v", 50);
        assert!(args.iter().any(|a| a == "youtube:max_comments=50,all,0,0"));
        assert_eq!(
            args.last().map(String::as_str),
            Some("https://example.com/v")
        );
    }

    #[test]
    fn stderr_tail_picks_last_nonempty_line() {
        assert_eq!(
            stderr_tail("WARNING: something\n\nERROR: no comments\n", Some(1)),
            "ERROR: no comments"
        );
        assert_eq!(stderr_tail("", Some(2)), "yt-dlp exited with code 2");
    }

    fn no_tools() -> ToolPaths {
        ToolPaths {
            ytdlp: None,
            ffmpeg: None,
            uv: None,
        }
    }

    #[tokio::test]
    async fn fetch_comments_without_tool_is_tool_missing() {
        let err = fetch_comments(&no_tools(), "https://www.youtube.com/watch?v=abc123", 15)
            .await
            .unwrap_err();
        assert!(matches!(err, EngineError::ToolMissing(ref tool) if tool == "yt-dlp"));
    }

    #[tokio::test]
    async fn fetch_comments_rejects_empty_url() {
        let err = fetch_comments(&no_tools(), "   ", 15).await.unwrap_err();
        assert!(matches!(err, EngineError::Invalid(_)));
    }
}
