//! YouTube category feed and Music-tab shelf loading.
//!
//! Port of the feed paths of the Kotlin `engine/YtDlpService.kt`:
//!
//! * [`category_feed`] is `fetchYouTubeFeed`: the category's plain
//!   search phrase comes from
//!   `snaptube_core::feed_model::search_query_for` and is run as a
//!   `ytsearch16:` flat listing (the Kotlin query strings embedded
//!   `ytsearch16:` directly).
//! * [`music_shelf_items`] is one row of `fetchMusicShelves`: the
//!   shelf's plain search phrase (`MusicShelf::query`) is run as a
//!   `ytsearch10:` flat listing (Kotlin embedded `ytsearch10:`).
//!
//! Both delegate the actual yt-dlp run to
//! [`crate::extract::search_youtube`], which builds the argv with
//! `ytdlp_args::search_args` — the same `--flat-playlist
//! --dump-single-json --no-warnings` invocation as the Kotlin
//! `runFlatPlaylist` — and parses the result with
//! `ytdlp_parse::parse_search_json_lines` (with the flat-playlist
//! document fallback). Tools are spawned strictly as argv arrays,
//! never through a shell.
//!
//! The Kotlin service cached feed and shelf results in memory
//! (`feedCache` / `musicShelfCache`); the Rust engine keeps no cache
//! here — callers that want one can layer it on top, and a refresh is
//! simply a second call.

use snaptube_core::feed_model::{search_query_for, FeedCategory, MusicShelf};
use snaptube_core::MediaItem;

use crate::error::EngineResult;
use crate::extract::search_youtube;
use crate::toolchain::ToolPaths;

/// Number of results requested for a category feed.
///
/// Matches the `ytsearch16:` prefix in Kotlin `fetchYouTubeFeed`.
pub const FEED_LIMIT: u32 = 16;

/// Number of results requested for one music shelf.
///
/// Matches the `ytsearch10:` prefix in Kotlin `fetchMusicShelves`.
pub const SHELF_LIMIT: u32 = 10;

/// Load the YouTube feed for `category`: the top [`FEED_LIMIT`]
/// results for the category's search phrase (see
/// `snaptube_core::feed_model::search_query_for`).
///
/// Returns [`crate::EngineError::ToolMissing`] when no yt-dlp command
/// is available and [`crate::EngineError::Process`] when yt-dlp exits
/// unsuccessfully — the same errors as
/// [`crate::extract::search_youtube`].
pub async fn category_feed(
    tools: &ToolPaths,
    category: FeedCategory,
) -> EngineResult<Vec<MediaItem>> {
    search_youtube(tools, search_query_for(category), FEED_LIMIT).await
}

/// Load the items for one Music-tab `shelf`: the top [`SHELF_LIMIT`]
/// results for the shelf's search phrase (`shelf.query`).
///
/// A shelf with a blank query yields an empty vec without spawning
/// yt-dlp (inherited from [`crate::extract::search_youtube`]); the
/// shelves from `snaptube_core::feed_model::music_shelves` always
/// carry a non-blank query. Errors follow the same rules as
/// [`category_feed`].
pub async fn music_shelf_items(
    tools: &ToolPaths,
    shelf: &MusicShelf,
) -> EngineResult<Vec<MediaItem>> {
    search_youtube(tools, shelf.query, SHELF_LIMIT).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::EngineError;
    use snaptube_core::feed_model::music_shelves;

    fn no_tools() -> ToolPaths {
        ToolPaths {
            ytdlp: None,
            ffmpeg: None,
            uv: None,
        }
    }

    #[test]
    fn limits_match_kotlin_ytsearch_prefixes() {
        // `ytsearch16:` in fetchYouTubeFeed, `ytsearch10:` in
        // fetchMusicShelves.
        assert_eq!(FEED_LIMIT, 16);
        assert_eq!(SHELF_LIMIT, 10);
    }

    #[tokio::test]
    async fn category_feed_without_tool_is_tool_missing() {
        for category in [
            FeedCategory::Trending,
            FeedCategory::Music,
            FeedCategory::Gaming,
            FeedCategory::News,
            FeedCategory::Tech,
            FeedCategory::Bangla,
        ] {
            let err = category_feed(&no_tools(), category).await.unwrap_err();
            assert!(
                matches!(err, EngineError::ToolMissing(ref tool) if tool == "yt-dlp"),
                "category {category:?} gave {err:?}"
            );
        }
    }

    #[tokio::test]
    async fn music_shelf_items_without_tool_is_tool_missing() {
        for shelf in music_shelves() {
            let err = music_shelf_items(&no_tools(), &shelf).await.unwrap_err();
            assert!(
                matches!(err, EngineError::ToolMissing(ref tool) if tool == "yt-dlp"),
                "shelf {:?} gave {err:?}",
                shelf.title
            );
        }
    }

    #[tokio::test]
    async fn music_shelf_items_blank_query_returns_empty_without_tool() {
        let shelf = MusicShelf {
            title: "Empty",
            query: "   ",
        };
        let items = music_shelf_items(&no_tools(), &shelf).await.unwrap();
        assert!(items.is_empty());
    }
}
