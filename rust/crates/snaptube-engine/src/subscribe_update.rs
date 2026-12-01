//! Subscription update checks.
//!
//! Port of the subscription half of the Kotlin app: the Sub tab in
//! `ui/download/DownloadTabScreen.kt` (`SubscriptionsSubTabContent`)
//! loads a followed channel's latest uploads through
//! `YtDlpService.fetchChannelOrPlaylist`, which lists the channel with
//! a flat playlist and — for bare YouTube channel URLs — first points
//! the URL at the channel's `/videos` tab.
//!
//! [`check_subscription`] reshapes that listing for polling: it runs
//! yt-dlp with `ytdlp_args::flat_playlist_args` against the
//! subscription's channel URL and returns only the items that are
//! newer than the subscription's `last_seen_video_id`. Flat channel
//! listings are newest-first, so the new items are exactly the entries
//! preceding the last-seen entry. The caller (the Tauri app layer) is
//! responsible for persisting the check afterwards — e.g. via
//! `snaptube_db::subscriptions::touch_checked` with the first returned
//! item's id as the new `last_seen_video_id` — this module itself
//! touches no database.
//!
//! External tools are spawned strictly as argv arrays through the
//! `CommandSpec` returned by `toolchain::ytdlp_command` (which already
//! encodes the `uv tool run yt-dlp` fallback) — never through a shell.

use std::process::Stdio;

use serde::{Deserialize, Serialize};
use snaptube_core::MediaItem;
use snaptube_db::subscriptions::Subscription;
use tokio::process::Command;

use crate::error::{EngineError, EngineResult};
use crate::toolchain::{ytdlp_command, CommandSpec, ToolPaths};
use crate::ytdlp_args::flat_playlist_args;
use crate::ytdlp_parse::parse_search_json_lines;

/// How many of a channel's newest items one check lists, matching the
/// `fetchChannelOrPlaylist` default limit in the Kotlin service.
const CHECK_LIMIT: u32 = 20;

/// The result of checking one subscription for new uploads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelUpdate {
    /// Id of the subscription that was checked (copied from
    /// `Subscription::id`, so callers can match updates to rows).
    pub subscription_id: String,
    /// Items published since the subscription's `last_seen_video_id`,
    /// newest first — the order yt-dlp's flat listing returned them.
    /// Empty when the channel has nothing new (or no items at all).
    pub new_items: Vec<MediaItem>,
}

/// Check one subscription for uploads newer than its last-seen item.
///
/// Runs yt-dlp as a flat playlist over `sub.channel_url` (bare YouTube
/// channel URLs are first normalised to their `/videos` tab, as in the
/// Kotlin `fetchChannelOrPlaylist`) and returns the items preceding
/// `sub.last_seen_video_id` in the newest-first listing:
///
/// * `last_seen_video_id == None` (never checked, or no item seen
///   yet): every listed item is new.
/// * The last-seen id is found: only the items before it are new;
///   when it is the newest item, `new_items` is empty.
/// * The last-seen id is absent from the listing (it fell out of the
///   [`CHECK_LIMIT`] window or was removed): every listed item is
///   treated as new, since none of them can be proven old.
///
/// # Errors
/// [`EngineError::Invalid`] for a blank channel URL,
/// [`EngineError::ToolMissing`] when no yt-dlp command (direct binary
/// or `uv tool run yt-dlp`) is available, and
/// [`EngineError::Process`] with the last non-empty stderr line when
/// yt-dlp exits unsuccessfully.
pub async fn check_subscription(
    tools: &ToolPaths,
    sub: &Subscription,
) -> EngineResult<ChannelUpdate> {
    let channel_url = sub.channel_url.trim();
    if channel_url.is_empty() {
        return Err(EngineError::Invalid(
            "empty subscription channel URL".to_string(),
        ));
    }
    let spec = require_ytdlp(tools)?;
    let target = channel_videos_url(channel_url);
    let args = flat_playlist_args(&target, CHECK_LIMIT);
    let stdout = run_ytdlp(&spec, &args).await?;
    let items = parse_search_json_lines(&stdout);
    Ok(ChannelUpdate {
        subscription_id: sub.id.clone(),
        new_items: new_items_since(items, sub.last_seen_video_id.as_deref()),
    })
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

/// The URL a subscription check should list: for a bare YouTube
/// channel URL (`youtube.com/@…`, `/channel/…`, `/c/…` or `/user/…`)
/// the channel's `/videos` tab, exactly as the Kotlin
/// `fetchChannelOrPlaylist` normalises it; every other URL (playlists,
/// channels on other platforms, channel URLs already pointing at a
/// tab) is used unchanged. Trailing slashes are ignored when deciding
/// whether a tab is already present.
fn channel_videos_url(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    let is_youtube_channel = trimmed.contains("youtube.com/@")
        || trimmed.contains("youtube.com/channel/")
        || trimmed.contains("youtube.com/c/")
        || trimmed.contains("youtube.com/user/");
    let already_a_tab = ["/videos", "/shorts", "/streams", "/playlists", "/releases"]
        .iter()
        .any(|tab| trimmed.ends_with(tab));
    if is_youtube_channel && !already_a_tab {
        format!("{trimmed}/videos")
    } else {
        url.trim().to_string()
    }
}

/// The items in a newest-first flat listing that are newer than
/// `last_seen_video_id`: everything before the entry carrying that id.
///
/// A `None` (or blank) last-seen id — and a last-seen id that does not
/// appear in `items` at all — means the whole listing is new. The
/// relative order of the items is preserved.
fn new_items_since(items: Vec<MediaItem>, last_seen_video_id: Option<&str>) -> Vec<MediaItem> {
    let Some(last_seen) = last_seen_video_id
        .map(str::trim)
        .filter(|id| !id.is_empty())
    else {
        return items;
    };
    items
        .into_iter()
        .take_while(|item| item.id != last_seen)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use snaptube_core::{MediaKind, Platform};

    fn no_tools() -> ToolPaths {
        ToolPaths {
            ytdlp: None,
            ffmpeg: None,
            uv: None,
        }
    }

    fn subscription(last_seen_video_id: Option<&str>) -> Subscription {
        Subscription {
            id: "sub_abc".to_string(),
            channel_url: "https://www.youtube.com/@SomeChannel".to_string(),
            title: "Some Channel".to_string(),
            platform: Platform::YouTube,
            last_checked_at: 0,
            last_seen_video_id: last_seen_video_id.map(str::to_string),
        }
    }

    fn item(id: &str) -> MediaItem {
        MediaItem {
            id: id.to_string(),
            url: format!("https://www.youtube.com/watch?v={id}"),
            title: format!("Video {id}"),
            platform: Platform::YouTube,
            duration_secs: Some(60.0),
            thumbnail: None,
            uploader: Some("Some Channel".to_string()),
            kind: MediaKind::Video,
            view_count: None,
            is_live: false,
        }
    }

    fn items(ids: &[&str]) -> Vec<MediaItem> {
        ids.iter().map(|id| item(id)).collect()
    }

    fn ids_of(items: &[MediaItem]) -> Vec<&str> {
        items.iter().map(|item| item.id.as_str()).collect()
    }

    // ---- new_items_since ----

    #[test]
    fn never_checked_subscription_treats_everything_as_new() {
        let new = new_items_since(items(&["v3", "v2", "v1"]), None);
        assert_eq!(ids_of(&new), vec!["v3", "v2", "v1"]);
    }

    #[test]
    fn blank_last_seen_id_treats_everything_as_new() {
        let new = new_items_since(items(&["v2", "v1"]), Some("  "));
        assert_eq!(ids_of(&new), vec!["v2", "v1"]);
    }

    #[test]
    fn items_before_last_seen_are_new() {
        let new = new_items_since(items(&["v5", "v4", "v3", "v2"]), Some("v3"));
        assert_eq!(ids_of(&new), vec!["v5", "v4"]);
    }

    #[test]
    fn last_seen_newest_item_means_no_new_items() {
        let new = new_items_since(items(&["v3", "v2", "v1"]), Some("v3"));
        assert!(new.is_empty());
    }

    #[test]
    fn unknown_last_seen_id_treats_everything_as_new() {
        // The seen item fell out of the listing window (or was
        // removed): nothing listed can be proven old.
        let new = new_items_since(items(&["v9", "v8"]), Some("v1"));
        assert_eq!(ids_of(&new), vec!["v9", "v8"]);
    }

    #[test]
    fn empty_listing_has_no_new_items() {
        assert!(new_items_since(Vec::new(), None).is_empty());
        assert!(new_items_since(Vec::new(), Some("v1")).is_empty());
    }

    // ---- channel_videos_url ----

    #[test]
    fn bare_youtube_channel_urls_get_videos_tab() {
        assert_eq!(
            channel_videos_url("https://www.youtube.com/@SomeChannel"),
            "https://www.youtube.com/@SomeChannel/videos"
        );
        assert_eq!(
            channel_videos_url("https://www.youtube.com/@SomeChannel/"),
            "https://www.youtube.com/@SomeChannel/videos"
        );
        assert_eq!(
            channel_videos_url("https://www.youtube.com/channel/UC123"),
            "https://www.youtube.com/channel/UC123/videos"
        );
        assert_eq!(
            channel_videos_url("https://www.youtube.com/c/SomeChannel"),
            "https://www.youtube.com/c/SomeChannel/videos"
        );
        assert_eq!(
            channel_videos_url("https://www.youtube.com/user/SomeUser"),
            "https://www.youtube.com/user/SomeUser/videos"
        );
    }

    #[test]
    fn channel_urls_already_on_a_tab_are_unchanged() {
        for url in [
            "https://www.youtube.com/@SomeChannel/videos",
            "https://www.youtube.com/@SomeChannel/shorts",
            "https://www.youtube.com/@SomeChannel/streams",
            "https://www.youtube.com/@SomeChannel/playlists",
            "https://www.youtube.com/@SomeChannel/releases",
        ] {
            assert_eq!(channel_videos_url(url), url);
        }
    }

    #[test]
    fn non_channel_urls_are_unchanged() {
        for url in [
            "https://www.youtube.com/playlist?list=PLabc123",
            "https://www.youtube.com/watch?v=abc123",
            "https://vimeo.com/channels/staffpicks",
            "https://soundcloud.com/some-artist",
        ] {
            assert_eq!(channel_videos_url(url), url);
        }
    }

    // ---- ChannelUpdate shape ----

    #[test]
    fn channel_update_serializes_camel_case() {
        let update = ChannelUpdate {
            subscription_id: "sub_abc".to_string(),
            new_items: items(&["v1"]),
        };
        let json = serde_json::to_value(&update).unwrap();
        assert_eq!(json["subscriptionId"], "sub_abc");
        assert_eq!(json["newItems"][0]["id"], "v1");
        let round_tripped: ChannelUpdate = serde_json::from_value(json).unwrap();
        assert_eq!(round_tripped, update);
    }

    // ---- check_subscription error paths (no tool needed) ----

    #[tokio::test]
    async fn check_without_tool_is_tool_missing() {
        let err = check_subscription(&no_tools(), &subscription(None))
            .await
            .unwrap_err();
        assert!(matches!(err, EngineError::ToolMissing(ref tool) if tool == "yt-dlp"));
    }

    #[tokio::test]
    async fn check_rejects_blank_channel_url() {
        let mut sub = subscription(None);
        sub.channel_url = "   ".to_string();
        let err = check_subscription(&no_tools(), &sub).await.unwrap_err();
        assert!(matches!(err, EngineError::Invalid(_)));
    }

    #[test]
    fn stderr_tail_picks_last_nonempty_line() {
        assert_eq!(
            stderr_tail(
                "WARNING: something\n\nERROR: Channel unavailable\n",
                Some(1)
            ),
            "ERROR: Channel unavailable"
        );
        assert_eq!(stderr_tail("", Some(2)), "yt-dlp exited with code 2");
        assert_eq!(
            stderr_tail("  \n", None),
            "yt-dlp was terminated by a signal"
        );
    }
}
