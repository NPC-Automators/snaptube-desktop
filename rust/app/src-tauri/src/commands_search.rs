//! Search / discovery Tauri commands.
//!
//! Thin adapters over `snaptube-engine` and `snaptube-core`, porting
//! the search-facing behaviour of the Kotlin `YtDlpService`
//! (`engine/YtDlpService.kt`) as wired up in `DownloadTabScreen.kt`:
//!
//! * [`search_videos`] — `YtDlpService.search` (a `ytsearch<limit>:`
//!   flat listing; Kotlin default limit 20).
//! * [`get_suggestions`] — `YtDlpService.fetchSuggestions` (Google
//!   suggest endpoint, at most 10 strings, failures collapse to an
//!   empty list inside the engine).
//! * [`category_feed`] — `YtDlpService.fetchYouTubeFeed`: the category
//!   chip's search phrase comes from
//!   `snaptube_core::feed_model::search_query_for` and is run as a
//!   `ytsearch16:` listing by the engine.
//! * [`music_shelves`] / [`music_shelf_items`] —
//!   `YtDlpService.fetchMusicShelves`, split per the contract: the
//!   first command returns the static shelf metadata (title + query)
//!   from `snaptube_core::feed_model::music_shelves`, the second loads
//!   one shelf's items (`ytsearch10:`) for a shelf query string.
//! * [`extract_info`] — `YtDlpService.extractInfo` (yt-dlp
//!   `--dump-single-json`, with the engine's direct-stream fallback).
//! * [`detect_input`] — the Download tab's submit logic: raw input
//!   that looks like a media URL is classified as a (normalised) URL,
//!   everything else as search terms
//!   (`snaptube_core::detect::classify_input`).
//!
//! Every command is `async` and returns `Result<T, String>`, mapping
//! engine errors with `to_string()`, as the contract requires.

use serde::{Deserialize, Serialize};
use tauri::State;

use snaptube_core::detect::{classify_input, normalize_url, InputKind};
use snaptube_core::feed_model::{
    music_shelves as core_music_shelves, FeedCategory,
};
use snaptube_core::{ExtractResult, MediaItem};
use snaptube_engine::extract::{
    extract_info as engine_extract_info, search_youtube,
};
use snaptube_engine::feed::category_feed as engine_category_feed;
use snaptube_engine::suggest::fetch_suggestions;

use crate::AppState;

/// Default number of search results, matching the Kotlin
/// `YtDlpService.search` default (`limit: Int = 20`).
const DEFAULT_SEARCH_LIMIT: u32 = 20;

/// Hard cap on search results per request, so a stray frontend value
/// cannot turn into an unbounded yt-dlp search.
const MAX_SEARCH_LIMIT: u32 = 50;

/// Number of results loaded for one music shelf, matching the
/// `ytsearch10:` prefix in Kotlin `fetchMusicShelves` (and the
/// engine's `feed::SHELF_LIMIT`).
const MUSIC_SHELF_LIMIT: u32 = 10;

/// Static metadata for one Music-tab shelf, as returned by
/// [`music_shelves`].
///
/// The core `MusicShelf` pairs a `&'static str` title with the plain
/// search `query` that fills the shelf; this DTO owns both strings so
/// it can cross the Tauri boundary. The frontend passes `query` back
/// to [`music_shelf_items`] to load the shelf's videos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MusicShelfInfo {
    /// Display title of the shelf (e.g. `"Trending Music"`).
    pub title: String,
    /// Plain YouTube search phrase that fills the shelf.
    pub query: String,
}

/// Resolve the effective search limit: `None` falls back to the
/// Kotlin default of 20, and any value is clamped into `1..=50`.
fn effective_limit(limit: Option<u32>) -> u32 {
    limit
        .unwrap_or(DEFAULT_SEARCH_LIMIT)
        .clamp(1, MAX_SEARCH_LIMIT)
}

/// Parse a feed-category name coming from the frontend.
///
/// Accepts both the serialized variant name (`"trending"`) and the
/// Kotlin chip label (`"Trending"`), case-insensitively and ignoring
/// surrounding whitespace, so the JS side may send either form.
fn parse_feed_category(raw: &str) -> Result<FeedCategory, String> {
    let normalized = raw.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "trending" => Ok(FeedCategory::Trending),
        "music" => Ok(FeedCategory::Music),
        "gaming" => Ok(FeedCategory::Gaming),
        "news" => Ok(FeedCategory::News),
        "tech" => Ok(FeedCategory::Tech),
        "bangla" => Ok(FeedCategory::Bangla),
        _ => Err(format!("unknown feed category: {}", raw.trim())),
    }
}

/// Search YouTube for `query`, returning at most `limit` items
/// (default 20, clamped to 1..=50).
///
/// A blank query returns an empty list without spawning yt-dlp
/// (engine parity with the Kotlin service). Errors — yt-dlp missing
/// or exiting unsuccessfully — are returned as their message string.
#[tauri::command]
pub async fn search_videos(
    state: State<'_, AppState>,
    query: String,
    limit: Option<u32>,
) -> Result<Vec<MediaItem>, String> {
    search_youtube(&state.tools, &query, effective_limit(limit))
        .await
        .map_err(|err| err.to_string())
}

/// Fetch up to 10 autocomplete suggestions for `query` from the
/// Google suggest endpoint.
///
/// Suggestions are a typing aid: the engine collapses every lookup
/// failure (network, non-2xx, malformed body) and blank queries to an
/// empty list, exactly like the Kotlin `fetchSuggestions`.
#[tauri::command]
pub async fn get_suggestions(query: String) -> Result<Vec<String>, String> {
    fetch_suggestions(&query)
        .await
        .map_err(|err| err.to_string())
}

/// Load the YouTube sub-tab feed for `category` — one of
/// `trending`, `music`, `gaming`, `news`, `tech`, `bangla`
/// (chip labels such as `"Trending"` are also accepted).
///
/// Delegates to the engine's `category_feed`, which runs the
/// category's search phrase as a `ytsearch16:` listing.
#[tauri::command]
pub async fn category_feed(
    state: State<'_, AppState>,
    category: String,
) -> Result<Vec<MediaItem>, String> {
    let category = parse_feed_category(&category)?;
    engine_category_feed(&state.tools, category)
        .await
        .map_err(|err| err.to_string())
}

/// Return the Music tab's shelf metadata (title + search query) in
/// display order, without loading any items.
///
/// Port of the static shelf list in Kotlin `fetchMusicShelves`;
/// items are loaded on demand via [`music_shelf_items`].
#[tauri::command]
pub async fn music_shelves() -> Result<Vec<MusicShelfInfo>, String> {
    Ok(core_music_shelves()
        .into_iter()
        .map(|shelf| MusicShelfInfo {
            title: shelf.title.to_string(),
            query: shelf.query.to_string(),
        })
        .collect())
}

/// Load the items for one music shelf, identified by the shelf's
/// search `query` (as returned by [`music_shelves`]).
///
/// Runs the query as a `ytsearch10:` listing via the engine's search
/// path (the engine's `music_shelf_items` takes the core `MusicShelf`
/// with `&'static str` fields, so a runtime query string goes through
/// `search_youtube` with the same limit of 10). A blank query returns
/// an empty list without spawning yt-dlp.
#[tauri::command]
pub async fn music_shelf_items(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<MediaItem>, String> {
    search_youtube(&state.tools, &query, MUSIC_SHELF_LIMIT)
        .await
        .map_err(|err| err.to_string())
}

/// Extract full metadata, formats, subtitles and playlist entries
/// for `url` via yt-dlp.
///
/// Tracking parameters are stripped first when the URL normalises
/// cleanly (`normalize_url`); otherwise the trimmed input is passed
/// through unchanged and the engine reports any problem. Direct
/// media-file URLs that yt-dlp cannot handle fall back to the
/// engine's synthesized direct-stream result (Kotlin parity).
#[tauri::command]
pub async fn extract_info(
    state: State<'_, AppState>,
    url: String,
) -> Result<ExtractResult, String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("empty URL".to_string());
    }
    let target = normalize_url(trimmed).unwrap_or_else(|_| trimmed.to_string());
    engine_extract_info(&state.tools, &target)
        .await
        .map_err(|err| err.to_string())
}

/// Classify raw user input (search box, clipboard, deep link) as a
/// URL or as search terms.
///
/// Returns the core `InputKind`: `{ "url": "<normalised url>" }` when
/// the input looks like a supported media URL, otherwise
/// `{ "search": "<trimmed text>" }`.
#[tauri::command]
pub async fn detect_input(input: String) -> Result<InputKind, String> {
    Ok(classify_input(&input))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effective_limit_defaults_to_kotlin_default() {
        assert_eq!(effective_limit(None), 20);
    }

    #[test]
    fn effective_limit_clamps_into_range() {
        assert_eq!(effective_limit(Some(0)), 1);
        assert_eq!(effective_limit(Some(1)), 1);
        assert_eq!(effective_limit(Some(10)), 10);
        assert_eq!(effective_limit(Some(50)), 50);
        assert_eq!(effective_limit(Some(51)), 50);
        assert_eq!(effective_limit(Some(u32::MAX)), 50);
    }

    #[test]
    fn parse_feed_category_accepts_variant_names_and_labels() {
        assert_eq!(parse_feed_category("trending"), Ok(FeedCategory::Trending));
        assert_eq!(parse_feed_category("Trending"), Ok(FeedCategory::Trending));
        assert_eq!(parse_feed_category("MUSIC"), Ok(FeedCategory::Music));
        assert_eq!(parse_feed_category(" gaming "), Ok(FeedCategory::Gaming));
        assert_eq!(parse_feed_category("News"), Ok(FeedCategory::News));
        assert_eq!(parse_feed_category("tech"), Ok(FeedCategory::Tech));
        assert_eq!(parse_feed_category("Bangla"), Ok(FeedCategory::Bangla));
    }

    #[test]
    fn parse_feed_category_rejects_unknown_names() {
        // "Shorts" was a Kotlin chip but has no FeedCategory variant
        // in the contract, so it must be an error, not a fallback.
        assert!(parse_feed_category("Shorts").is_err());
        assert!(parse_feed_category("").is_err());
        assert!(parse_feed_category("movies").is_err());
    }

    #[test]
    fn music_shelf_limit_matches_kotlin_ytsearch_prefix() {
        assert_eq!(MUSIC_SHELF_LIMIT, 10);
    }

    #[test]
    fn shelf_info_serializes_camel_case() {
        let info = MusicShelfInfo {
            title: "Trending Music".to_string(),
            query: "top trending songs 2026 official audio".to_string(),
        };
        let json = serde_json::to_value(&info).unwrap();
        assert_eq!(json["title"], "Trending Music");
        assert_eq!(json["query"], "top trending songs 2026 official audio");
    }

    #[test]
    fn core_shelves_convert_to_owned_info() {
        // Mirrors the conversion in `music_shelves` without invoking
        // the Tauri command itself.
        let infos: Vec<MusicShelfInfo> = core_music_shelves()
            .into_iter()
            .map(|shelf| MusicShelfInfo {
                title: shelf.title.to_string(),
                query: shelf.query.to_string(),
            })
            .collect();
        assert_eq!(infos.len(), 4);
        assert_eq!(infos[0].title, "Trending Music");
        assert_eq!(infos[3].title, "Chill & Lo-Fi Beats");
        assert!(infos.iter().all(|info| !info.query.is_empty()));
    }
}
