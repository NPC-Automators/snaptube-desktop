//! Subscriptions, bookmarks and search-history commands.
//!
//! Thin Tauri wrappers porting the corresponding slices of the
//! Kotlin app:
//!
//! * Subscriptions — the Sub tab in `DownloadTabScreen.kt`
//!   (`SubscriptionsSubTabContent`) backed by `SnaptubeDatabase`'s
//!   `getSubscriptions` / `upsertSubscription` / `deleteSubscription`.
//!   The Kotlin add-dialog collected a display name alongside the
//!   URL; the contract's `add_subscription(url)` takes only the URL,
//!   so the title is derived from the URL itself (see
//!   [`title_from_url`]) and the platform from core detection.
//!   [`check_subscriptions`] polls every subscription through the
//!   engine's `check_subscription` and persists each check with
//!   `subscriptions::touch_checked`, exactly the bookkeeping the
//!   engine module leaves to this layer.
//! * Bookmarks — `SnaptubeDatabase`'s `getBookmarks` /
//!   `upsertBookmark` / `deleteBookmark`, reshaped to the Rust db
//!   crate's URL-keyed [`Bookmark`]: `add_bookmark(url)` derives the
//!   title and platform from the URL, `remove_bookmark(url)` deletes
//!   by URL.
//! * Search history — `SnaptubeDatabase`'s `addSearchHistory` /
//!   `getSearchHistory` (Kotlin default limit 15) /
//!   `clearSearchHistory`, via `snaptube_db::history`.
//!
//! All commands are `async` and return `Result<T, String>`, mapping
//! errors with `to_string()`, as the contract requires. Database work
//! holds the `Mutex<Connection>` in [`crate::AppState`] only for the
//! short query itself — never across an engine `.await`.

use std::time::{SystemTime, UNIX_EPOCH};

use tauri::State;

use snaptube_core::detect::{detect_platform, normalize_url};
use snaptube_core::text::human_title_from_url;
use snaptube_db::bookmarks::{self, Bookmark};
use snaptube_db::history;
use snaptube_db::subscriptions::{self, Subscription};
use snaptube_db::DbError;
use snaptube_engine::subscribe_update::{check_subscription, ChannelUpdate};

use crate::AppState;

/// Number of entries [`recent_searches`] returns, matching the
/// Kotlin `getSearchHistory(limit: Int = 15)` default.
const RECENT_SEARCH_LIMIT: u32 = 15;

/// Current wall-clock time in seconds since the Unix epoch, the
/// timestamp unit the db crate stores for subscriptions/bookmarks.
fn now_secs() -> i64 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    i64::try_from(secs).unwrap_or(i64::MAX)
}

/// FNV-1a 64-bit hash of `text`.
///
/// Used only to derive stable ids (see [`subscription_id_for`]); a
/// tiny self-contained hash keeps the ids deterministic across runs
/// without another dependency (the app crate has no hashing crate).
fn fnv1a_64(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Stable subscription id for a (normalised) channel URL.
///
/// Deriving the id from the URL means re-adding a channel the user
/// already follows upserts the existing row (the db crate upserts by
/// id) instead of creating a duplicate subscription.
fn subscription_id_for(channel_url: &str) -> String {
    format!("sub_{:016x}", fnv1a_64(channel_url))
}

/// Humanise one URL path segment (`"lo-fi_beats"` → `"Lo fi beats"`,
/// `"@tseries"` → `"Tseries"`): strips a leading `@`, turns `-`/`_`/`+`
/// separators into spaces, and capitalises the first character,
/// leaving the rest of the segment (e.g. camel-case handles) intact.
fn humanize_segment(segment: &str) -> String {
    let cleaned = segment.trim().trim_start_matches('@').replace(['-', '_', '+'], " ");
    let cleaned = cleaned.trim();
    let mut chars = cleaned.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// Best-effort display title for a channel/page URL.
///
/// Channel tab segments (`videos`, `shorts`, `streams`, `playlists`,
/// `releases`) name the tab, not the channel, so when one ends the
/// URL the preceding segment is used instead
/// (`youtube.com/@tseries/videos` → `"Tseries"`). File-like final
/// segments and host-only URLs defer to core's
/// [`human_title_from_url`].
fn title_from_url(url: &str) -> String {
    let without_scheme = url.split("://").nth(1).unwrap_or(url);
    let path = without_scheme.split(['?', '#']).next().unwrap_or("");
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    // segments[0] is the host; a title needs a path segment after it.
    if segments.len() < 2 {
        return human_title_from_url(url);
    }
    let mut last = segments[segments.len() - 1];
    if last.contains('.') {
        return human_title_from_url(url);
    }
    const TAB_SEGMENTS: [&str; 5] = ["videos", "shorts", "streams", "playlists", "releases"];
    let last_lower = last.to_ascii_lowercase();
    if TAB_SEGMENTS.contains(&last_lower.as_str()) && segments.len() >= 3 {
        last = segments[segments.len() - 2];
    }
    let title = humanize_segment(last);
    if title.is_empty() {
        human_title_from_url(url)
    } else {
        title
    }
}

/// Build the [`Subscription`] row for a normalised channel URL.
fn make_subscription(channel_url: &str) -> Subscription {
    Subscription {
        id: subscription_id_for(channel_url),
        channel_url: channel_url.to_string(),
        title: title_from_url(channel_url),
        platform: detect_platform(channel_url),
        last_checked_at: 0,
        last_seen_video_id: None,
    }
}

/// Build the [`Bookmark`] row for a normalised page URL.
fn make_bookmark(url: &str, added_at: i64) -> Bookmark {
    Bookmark {
        url: url.to_string(),
        title: title_from_url(url),
        platform: detect_platform(url),
        added_at,
    }
}

/// Normalise a user-supplied URL for storage: trims, adds `https`
/// and strips tracking parameters via core's `normalize_url`;
/// blank input is an error.
fn normalize_input_url(url: &str) -> Result<String, String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("empty URL".to_string());
    }
    normalize_url(trimmed).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Subscriptions
// ---------------------------------------------------------------------------

/// `list_subscriptions()` — every followed channel, in the db
/// crate's title order.
#[tauri::command]
pub async fn list_subscriptions(
    state: State<'_, AppState>,
) -> Result<Vec<Subscription>, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    subscriptions::list_subscriptions(&conn).map_err(|e| e.to_string())
}

/// `add_subscription(url)` — follow a channel/creator page.
///
/// The URL is normalised, its platform detected and its title
/// derived from the URL; the created subscription is returned.
/// Adding a URL that is already followed refreshes that row rather
/// than duplicating it (stable id + db upsert).
#[tauri::command]
pub async fn add_subscription(
    state: State<'_, AppState>,
    url: String,
) -> Result<Subscription, String> {
    let channel_url = normalize_input_url(&url)?;
    let sub = make_subscription(&channel_url);
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    subscriptions::add_subscription(&conn, &sub).map_err(|e| e.to_string())?;
    Ok(sub)
}

/// `remove_subscription(id)` — unfollow a channel. Returns `true`
/// when a subscription was actually removed.
#[tauri::command]
pub async fn remove_subscription(
    state: State<'_, AppState>,
    id: String,
) -> Result<bool, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    subscriptions::remove_subscription(&conn, &id).map_err(|e| e.to_string())
}

/// `check_subscriptions()` — poll every subscription for new uploads.
///
/// Each subscription is checked through the engine (flat channel
/// listing, items newer than its `last_seen_video_id`); a successful
/// check is persisted with `touch_checked`, advancing
/// `last_checked_at` and, when new items were found, the newest
/// item's id as the new `last_seen_video_id`. The per-subscription
/// updates (including empty ones) are returned in list order.
///
/// A subscription whose check fails is skipped so one dead channel
/// cannot block the rest; only when *every* check fails (e.g. yt-dlp
/// is missing) is the first error returned.
#[tauri::command]
pub async fn check_subscriptions(
    state: State<'_, AppState>,
) -> Result<Vec<ChannelUpdate>, String> {
    let subs = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        subscriptions::list_subscriptions(&conn).map_err(|e| e.to_string())?
    };

    let mut updates = Vec::new();
    let mut first_error: Option<String> = None;
    for sub in &subs {
        match check_subscription(&state.tools, sub).await {
            Ok(update) => {
                let newest_id = update.new_items.first().map(|item| item.id.clone());
                let conn = state.db.lock().map_err(|e| e.to_string())?;
                subscriptions::touch_checked(
                    &conn,
                    &sub.id,
                    now_secs(),
                    newest_id.as_deref(),
                )
                .map_err(|e| e.to_string())?;
                updates.push(update);
            }
            Err(err) => {
                if first_error.is_none() {
                    first_error = Some(err.to_string());
                }
            }
        }
    }

    if updates.is_empty() && !subs.is_empty() {
        if let Some(err) = first_error {
            return Err(err);
        }
    }
    Ok(updates)
}

// ---------------------------------------------------------------------------
// Bookmarks
// ---------------------------------------------------------------------------

/// `list_bookmarks()` — every saved bookmark, most recently added
/// first.
#[tauri::command]
pub async fn list_bookmarks(state: State<'_, AppState>) -> Result<Vec<Bookmark>, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    bookmarks::list_bookmarks(&conn).map_err(|e| e.to_string())
}

/// `add_bookmark(url)` — bookmark a page.
///
/// The URL is normalised, its platform detected and its title
/// derived from the URL; the created bookmark is returned.
/// Re-adding a bookmarked URL refreshes its title/platform and
/// keeps the original `added_at` (db upsert semantics).
#[tauri::command]
pub async fn add_bookmark(
    state: State<'_, AppState>,
    url: String,
) -> Result<Bookmark, String> {
    let url = normalize_input_url(&url)?;
    let bookmark = make_bookmark(&url, now_secs());
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    bookmarks::add_bookmark(&conn, &bookmark).map_err(|e| e.to_string())?;
    Ok(bookmark)
}

/// `remove_bookmark(url)` — drop the bookmark for `url`. Returns
/// `true` when a bookmark was actually removed (`false` when the
/// URL was not bookmarked).
#[tauri::command]
pub async fn remove_bookmark(
    state: State<'_, AppState>,
    url: String,
) -> Result<bool, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    match bookmarks::remove_bookmark(&conn, url.trim()) {
        Ok(()) => Ok(true),
        Err(DbError::NotFound(_)) => Ok(false),
        Err(err) => Err(err.to_string()),
    }
}

// ---------------------------------------------------------------------------
// Search history
// ---------------------------------------------------------------------------

/// `recent_searches()` — up to 15 recorded search queries,
/// most-recent first (the Kotlin `getSearchHistory` default).
#[tauri::command]
pub async fn recent_searches(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    history::recent_searches(&conn, RECENT_SEARCH_LIMIT).map_err(|e| e.to_string())
}

/// `record_search(query)` — record a search in the history.
///
/// Blank queries are ignored and re-recording a query moves it to
/// the front without duplicating it (db crate semantics, ported
/// from Kotlin `addSearchHistory`).
#[tauri::command]
pub async fn record_search(state: State<'_, AppState>, query: String) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    history::record_search(&conn, &query).map_err(|e| e.to_string())
}

/// `clear_search_history()` — delete every recorded search query.
#[tauri::command]
pub async fn clear_search_history(state: State<'_, AppState>) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    history::clear_history(&conn).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use snaptube_core::Platform;

    #[test]
    fn subscription_id_is_stable_and_url_specific() {
        let url = "https://www.youtube.com/@tseries/videos";
        assert_eq!(subscription_id_for(url), subscription_id_for(url));
        assert!(subscription_id_for(url).starts_with("sub_"));
        assert_ne!(
            subscription_id_for(url),
            subscription_id_for("https://www.youtube.com/@yrf/videos")
        );
    }

    #[test]
    fn title_from_channel_url_skips_tab_segment() {
        assert_eq!(
            title_from_url("https://www.youtube.com/@tseries/videos"),
            "Tseries"
        );
        assert_eq!(
            title_from_url("https://www.youtube.com/@NoCopyrightSounds/shorts"),
            "NoCopyrightSounds"
        );
        assert_eq!(
            title_from_url("https://www.youtube.com/channel/UC123456"),
            "UC123456"
        );
    }

    #[test]
    fn title_from_plain_page_url_humanizes_last_segment() {
        assert_eq!(
            title_from_url("https://soundcloud.com/charts/top"),
            "Top"
        );
        assert_eq!(
            title_from_url("https://vimeo.com/channels/staffpicks"),
            "Staffpicks"
        );
        assert_eq!(
            title_from_url("https://example.com/lo-fi_beats"),
            "Lo fi beats"
        );
    }

    #[test]
    fn title_from_host_only_url_uses_core_fallback() {
        assert_eq!(title_from_url("https://vimeo.com"), "Vimeo");
        assert_eq!(title_from_url("https://www.soundcloud.com/"), "Soundcloud");
    }

    #[test]
    fn make_subscription_fills_derived_fields() {
        let sub = make_subscription("https://www.youtube.com/@tseries/videos");
        assert_eq!(sub.channel_url, "https://www.youtube.com/@tseries/videos");
        assert_eq!(sub.title, "Tseries");
        assert_eq!(sub.platform, Platform::YouTube);
        assert_eq!(sub.last_checked_at, 0);
        assert_eq!(sub.last_seen_video_id, None);
        assert_eq!(sub.id, subscription_id_for(&sub.channel_url));
    }

    #[test]
    fn make_bookmark_fills_derived_fields() {
        let bookmark = make_bookmark("https://soundcloud.com/charts/top", 42);
        assert_eq!(bookmark.url, "https://soundcloud.com/charts/top");
        assert_eq!(bookmark.title, "Top");
        assert_eq!(bookmark.platform, Platform::SoundCloud);
        assert_eq!(bookmark.added_at, 42);
    }

    #[test]
    fn normalize_input_url_normalizes_and_rejects_blank() {
        assert_eq!(
            normalize_input_url("  youtube.com/@tseries/videos?utm_source=x  ").unwrap(),
            "https://youtube.com/@tseries/videos"
        );
        assert!(normalize_input_url("").is_err());
        assert!(normalize_input_url("   ").is_err());
    }

    #[test]
    fn recent_search_limit_matches_kotlin_default() {
        assert_eq!(RECENT_SEARCH_LIMIT, 15);
    }

    #[test]
    fn fnv1a_known_vectors() {
        // FNV-1a 64 of the empty string is the offset basis itself.
        assert_eq!(fnv1a_64(""), 0xcbf2_9ce4_8422_2325);
        assert_ne!(fnv1a_64("a"), fnv1a_64("b"));
    }
}
