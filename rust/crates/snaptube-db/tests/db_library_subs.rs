//! Integration tests for the library, subscriptions, bookmarks and
//! search-history modules of `snaptube-db`, exercised together against
//! a real (in-memory / file-backed) migrated database.
//!
//! Unlike the unit tests inside each `src/*.rs` module — which create
//! only their own table — these tests go through
//! [`snaptube_db::conn::open_in_memory`] /
//! [`snaptube_db::conn::open_db`], so the full `schema::migrate`
//! schema is in play and the modules share one connection exactly as
//! the Tauri app uses them.
//!
//! Covered behaviour (ported from the Kotlin `SnaptubeDatabase`):
//! - Library: CRUD, upsert preserving play stats / favourite flag,
//!   kind + favourites filtering, title/path search, `mark_played`
//!   bookkeeping and `toggle_favorite`.
//! - Subscriptions: CRUD, upsert-by-id, title ordering, strict
//!   `update_subscription`, and `touch_checked` check bookkeeping.
//! - Bookmarks: CRUD keyed by URL, upsert preserving `added_at`,
//!   newest-first listing and `is_bookmarked`.
//! - Search history: dedupe on re-record (moved to the front),
//!   trimming / blank handling, limits and clearing.
//! - Cross-module: the four stores coexist on one connection without
//!   interfering, and all of them survive a file-backed reopen.

use rusqlite::Connection;
use snaptube_core::{MediaKind, Platform};
use snaptube_db::bookmarks::{
    add_bookmark, get_bookmark, is_bookmarked, list_bookmarks, remove_bookmark, Bookmark,
};
use snaptube_db::conn::{open_db, open_in_memory};
use snaptube_db::error::DbError;
use snaptube_db::history::{clear_history, recent_searches, record_search};
use snaptube_db::library::{
    add_entry, get_entry, list_entries, mark_played, remove_entry, toggle_favorite, LibraryEntry,
};
use snaptube_db::subscriptions::{
    add_subscription, get_subscription, list_subscriptions, remove_subscription, touch_checked,
    update_subscription, Subscription,
};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// A fresh, fully migrated in-memory database.
fn fresh_db() -> Connection {
    open_in_memory().expect("open in-memory db")
}

fn entry(id: &str, title: &str, kind: MediaKind, added_at: i64) -> LibraryEntry {
    LibraryEntry {
        id: id.to_string(),
        title: title.to_string(),
        path: format!("/downloads/{id}.mp4"),
        platform: Platform::YouTube,
        kind,
        duration_secs: Some(180.0),
        filesize: Some(4_096),
        thumbnail: None,
        added_at,
        last_played_at: None,
        play_count: 0,
        favorite: false,
    }
}

fn subscription(id: &str, title: &str) -> Subscription {
    Subscription {
        id: id.to_string(),
        channel_url: format!("https://www.youtube.com/@{id}"),
        title: title.to_string(),
        platform: Platform::YouTube,
        last_checked_at: 0,
        last_seen_video_id: None,
    }
}

fn bookmark(url: &str, title: &str, added_at: i64) -> Bookmark {
    Bookmark {
        url: url.to_string(),
        title: title.to_string(),
        platform: Platform::YouTube,
        added_at,
    }
}

fn library_ids(conn: &Connection, filter: &str, search: &str) -> Vec<String> {
    list_entries(conn, filter, search)
        .unwrap()
        .into_iter()
        .map(|e| e.id)
        .collect()
}

// ---------------------------------------------------------------------------
// Library: CRUD
// ---------------------------------------------------------------------------

#[test]
fn library_crud_round_trip_on_migrated_db() {
    let conn = fresh_db();
    assert!(list_entries(&conn, "all", "").unwrap().is_empty());
    assert!(get_entry(&conn, "missing").unwrap().is_none());

    let item = entry("v1", "First Video", MediaKind::Video, 100);
    add_entry(&conn, &item).unwrap();
    assert_eq!(get_entry(&conn, "v1").unwrap(), Some(item));

    assert!(remove_entry(&conn, "v1").unwrap());
    assert!(get_entry(&conn, "v1").unwrap().is_none());
    // Removing twice is not an error; it just reports `false`.
    assert!(!remove_entry(&conn, "v1").unwrap());
}

#[test]
fn library_add_same_id_upserts_metadata_but_preserves_stats() {
    let conn = fresh_db();
    add_entry(&conn, &entry("v1", "Old Title", MediaKind::Video, 100)).unwrap();
    toggle_favorite(&conn, "v1").unwrap();
    mark_played(&conn, "v1").unwrap();

    let mut refreshed = entry("v1", "New Title", MediaKind::Audio, 999);
    refreshed.filesize = Some(8_192);
    refreshed.thumbnail = Some("https://i.ytimg.com/vi/v1/hq.jpg".to_string());
    add_entry(&conn, &refreshed).unwrap();

    assert_eq!(library_ids(&conn, "all", "").len(), 1);
    let got = get_entry(&conn, "v1").unwrap().unwrap();
    assert_eq!(got.title, "New Title");
    assert_eq!(got.kind, MediaKind::Audio);
    assert_eq!(got.filesize, Some(8_192));
    assert_eq!(
        got.thumbnail.as_deref(),
        Some("https://i.ytimg.com/vi/v1/hq.jpg")
    );
    // Stats, favourite flag and original added_at survive the upsert.
    assert!(got.favorite);
    assert_eq!(got.play_count, 1);
    assert!(got.last_played_at.is_some());
    assert_eq!(got.added_at, 100);
}

#[test]
fn library_optional_fields_round_trip_as_none() {
    let conn = fresh_db();
    let mut item = entry("a1", "Bare Track", MediaKind::Audio, 7);
    item.duration_secs = None;
    item.filesize = None;
    item.platform = Platform::SoundCloud;
    add_entry(&conn, &item).unwrap();
    assert_eq!(get_entry(&conn, "a1").unwrap(), Some(item));
}

// ---------------------------------------------------------------------------
// Library: filtering, search and ordering
// ---------------------------------------------------------------------------

#[test]
fn library_list_is_newest_first_and_filters_by_kind() {
    let conn = fresh_db();
    add_entry(&conn, &entry("v1", "Clip One", MediaKind::Video, 10)).unwrap();
    add_entry(&conn, &entry("a1", "Track One", MediaKind::Audio, 30)).unwrap();
    add_entry(&conn, &entry("v2", "Clip Two", MediaKind::Video, 20)).unwrap();
    add_entry(&conn, &entry("p1", "Mix", MediaKind::Playlist, 40)).unwrap();

    assert_eq!(library_ids(&conn, "all", ""), ["p1", "a1", "v2", "v1"]);
    assert_eq!(library_ids(&conn, "video", ""), ["v2", "v1"]);
    assert_eq!(library_ids(&conn, "audio", ""), ["a1"]);
    // "music" is an alias for the audio filter (Kotlin Play tab wording).
    assert_eq!(library_ids(&conn, "music", ""), ["a1"]);
    assert_eq!(library_ids(&conn, "playlist", ""), ["p1"]);
    assert!(library_ids(&conn, "channel", "").is_empty());
    // Unrecognised filters fall back to "all".
    assert_eq!(library_ids(&conn, "bogus", "").len(), 4);
}

#[test]
fn library_search_matches_title_and_path_case_insensitively() {
    let conn = fresh_db();
    add_entry(&conn, &entry("a1", "Lo-Fi Beats", MediaKind::Audio, 1)).unwrap();
    add_entry(&conn, &entry("v1", "Cooking Show", MediaKind::Video, 2)).unwrap();

    assert_eq!(library_ids(&conn, "all", "lo-fi"), ["a1"]);
    assert_eq!(library_ids(&conn, "all", "LO-FI"), ["a1"]);
    // Search also matches the stored path (here: the id-derived filename).
    assert_eq!(library_ids(&conn, "all", "V1.MP4"), ["v1"]);
    assert!(library_ids(&conn, "all", "no such thing").is_empty());
    // LIKE wildcards are literal input, not patterns.
    assert!(library_ids(&conn, "all", "%").is_empty());
    assert!(library_ids(&conn, "all", "_").is_empty());
    // Search composes with the kind filter.
    assert!(library_ids(&conn, "video", "lo-fi").is_empty());
    assert_eq!(library_ids(&conn, "audio", "lo-fi"), ["a1"]);
    // A whitespace-only / empty search matches everything.
    assert_eq!(library_ids(&conn, "all", "   ").len(), 2);
}

// ---------------------------------------------------------------------------
// Library: favourites and played bookkeeping
// ---------------------------------------------------------------------------

#[test]
fn library_favorite_toggle_drives_favorites_filter() {
    let conn = fresh_db();
    add_entry(&conn, &entry("a", "One", MediaKind::Video, 1)).unwrap();
    add_entry(&conn, &entry("b", "Two", MediaKind::Video, 2)).unwrap();

    assert!(library_ids(&conn, "favorites", "").is_empty());
    assert!(
        toggle_favorite(&conn, "a").unwrap(),
        "first toggle turns on"
    );
    assert!(get_entry(&conn, "a").unwrap().unwrap().favorite);
    assert_eq!(library_ids(&conn, "favorites", ""), ["a"]);
    assert_eq!(library_ids(&conn, "favorite", ""), ["a"]);

    assert!(
        !toggle_favorite(&conn, "a").unwrap(),
        "second toggle turns off"
    );
    assert!(library_ids(&conn, "favorites", "").is_empty());

    assert!(matches!(
        toggle_favorite(&conn, "ghost"),
        Err(DbError::NotFound(_))
    ));
}

#[test]
fn library_mark_played_increments_count_and_stamps_time() {
    let conn = fresh_db();
    add_entry(&conn, &entry("a", "One", MediaKind::Video, 1)).unwrap();
    assert_eq!(get_entry(&conn, "a").unwrap().unwrap().play_count, 0);
    assert!(get_entry(&conn, "a")
        .unwrap()
        .unwrap()
        .last_played_at
        .is_none());

    mark_played(&conn, "a").unwrap();
    mark_played(&conn, "a").unwrap();
    mark_played(&conn, "a").unwrap();

    let got = get_entry(&conn, "a").unwrap().unwrap();
    assert_eq!(got.play_count, 3);
    assert!(got.last_played_at.is_some_and(|t| t > 0));
    // Playing an entry does not disturb its other fields.
    assert_eq!(got.title, "One");
    assert!(!got.favorite);

    assert!(matches!(
        mark_played(&conn, "ghost"),
        Err(DbError::NotFound(_))
    ));
}

#[test]
fn library_full_lifecycle_add_favorite_play_remove() {
    let conn = fresh_db();
    add_entry(&conn, &entry("song", "Song", MediaKind::Audio, 10)).unwrap();
    add_entry(&conn, &entry("clip", "Clip", MediaKind::Video, 20)).unwrap();

    toggle_favorite(&conn, "song").unwrap();
    mark_played(&conn, "song").unwrap();
    mark_played(&conn, "clip").unwrap();

    assert_eq!(library_ids(&conn, "favorites", ""), ["song"]);
    assert_eq!(get_entry(&conn, "clip").unwrap().unwrap().play_count, 1);

    assert!(remove_entry(&conn, "song").unwrap());
    assert!(library_ids(&conn, "favorites", "").is_empty());
    assert_eq!(library_ids(&conn, "all", ""), ["clip"]);
}

// ---------------------------------------------------------------------------
// Subscriptions
// ---------------------------------------------------------------------------

#[test]
fn subscription_crud_round_trip_on_migrated_db() {
    let conn = fresh_db();
    assert!(list_subscriptions(&conn).unwrap().is_empty());
    assert!(get_subscription(&conn, "missing").unwrap().is_none());

    let sub = subscription("chan-a", "Channel A");
    add_subscription(&conn, &sub).unwrap();
    assert_eq!(get_subscription(&conn, "chan-a").unwrap(), Some(sub));

    assert!(remove_subscription(&conn, "chan-a").unwrap());
    assert!(get_subscription(&conn, "chan-a").unwrap().is_none());
    assert!(!remove_subscription(&conn, "chan-a").unwrap());
}

#[test]
fn subscription_add_upserts_by_id_without_duplicating() {
    let conn = fresh_db();
    add_subscription(&conn, &subscription("chan-a", "Old Name")).unwrap();

    let mut renamed = subscription("chan-a", "New Name");
    renamed.channel_url = "https://vimeo.com/channela".to_string();
    renamed.platform = Platform::Vimeo;
    renamed.last_seen_video_id = Some("vid-1".to_string());
    add_subscription(&conn, &renamed).unwrap();

    let subs = list_subscriptions(&conn).unwrap();
    assert_eq!(subs, vec![renamed]);
}

#[test]
fn subscription_list_is_ordered_by_title_case_insensitively() {
    let conn = fresh_db();
    add_subscription(&conn, &subscription("c", "gamma")).unwrap();
    add_subscription(&conn, &subscription("a", "Alpha")).unwrap();
    add_subscription(&conn, &subscription("b", "Beta")).unwrap();

    let titles: Vec<String> = list_subscriptions(&conn)
        .unwrap()
        .into_iter()
        .map(|s| s.title)
        .collect();
    assert_eq!(titles, ["Alpha", "Beta", "gamma"]);
}

#[test]
fn subscription_update_is_strict_and_never_inserts() {
    let conn = fresh_db();
    // Updating a subscription that was never added is NotFound, and
    // must not create a row as a side effect.
    let err = update_subscription(&conn, &subscription("ghost", "Ghost")).unwrap_err();
    assert!(matches!(err, DbError::NotFound(ref id) if id == "ghost"));
    assert!(list_subscriptions(&conn).unwrap().is_empty());

    add_subscription(&conn, &subscription("chan-a", "Before")).unwrap();
    let mut edited = subscription("chan-a", "After");
    edited.last_checked_at = 123;
    update_subscription(&conn, &edited).unwrap();
    assert_eq!(get_subscription(&conn, "chan-a").unwrap(), Some(edited));
}

#[test]
fn subscription_touch_checked_records_check_and_seen_video() {
    let conn = fresh_db();
    add_subscription(&conn, &subscription("chan-a", "Channel A")).unwrap();

    touch_checked(&conn, "chan-a", 1_700_000_000, Some("vid-9")).unwrap();
    let sub = get_subscription(&conn, "chan-a").unwrap().unwrap();
    assert_eq!(sub.last_checked_at, 1_700_000_000);
    assert_eq!(sub.last_seen_video_id.as_deref(), Some("vid-9"));

    // A check that found nothing advances the timestamp but keeps
    // the last seen video id.
    touch_checked(&conn, "chan-a", 1_700_000_600, None).unwrap();
    let sub = get_subscription(&conn, "chan-a").unwrap().unwrap();
    assert_eq!(sub.last_checked_at, 1_700_000_600);
    assert_eq!(sub.last_seen_video_id.as_deref(), Some("vid-9"));

    // A newer item replaces the seen id.
    touch_checked(&conn, "chan-a", 1_700_001_200, Some("vid-10")).unwrap();
    let sub = get_subscription(&conn, "chan-a").unwrap().unwrap();
    assert_eq!(sub.last_seen_video_id.as_deref(), Some("vid-10"));

    let err = touch_checked(&conn, "ghost", 1, None).unwrap_err();
    assert!(matches!(err, DbError::NotFound(ref id) if id == "ghost"));
}

#[test]
fn subscription_platforms_round_trip() {
    let conn = fresh_db();
    for (id, platform) in [
        ("yt", Platform::YouTube),
        ("sc", Platform::SoundCloud),
        ("tw", Platform::Twitch),
        ("gen", Platform::Generic),
    ] {
        let mut sub = subscription(id, id);
        sub.platform = platform;
        add_subscription(&conn, &sub).unwrap();
        assert_eq!(
            get_subscription(&conn, id).unwrap().unwrap().platform,
            platform
        );
    }
}

// ---------------------------------------------------------------------------
// Bookmarks
// ---------------------------------------------------------------------------

#[test]
fn bookmark_crud_round_trip_on_migrated_db() {
    let conn = fresh_db();
    assert!(list_bookmarks(&conn).unwrap().is_empty());

    let bm = bookmark("https://www.youtube.com/watch?v=abc", "A Video", 100);
    assert!(!is_bookmarked(&conn, &bm.url).unwrap());
    add_bookmark(&conn, &bm).unwrap();
    assert!(is_bookmarked(&conn, &bm.url).unwrap());
    assert_eq!(get_bookmark(&conn, &bm.url).unwrap(), bm);

    remove_bookmark(&conn, &bm.url).unwrap();
    assert!(!is_bookmarked(&conn, &bm.url).unwrap());
    assert!(list_bookmarks(&conn).unwrap().is_empty());
}

#[test]
fn bookmark_missing_url_is_not_found_for_get_and_remove() {
    let conn = fresh_db();
    let url = "https://example.com/never-saved";
    assert!(matches!(
        get_bookmark(&conn, url),
        Err(DbError::NotFound(ref u)) if u == url
    ));
    assert!(matches!(
        remove_bookmark(&conn, url),
        Err(DbError::NotFound(ref u)) if u == url
    ));
}

#[test]
fn bookmark_add_same_url_upserts_but_keeps_original_added_at() {
    let conn = fresh_db();
    add_bookmark(&conn, &bookmark("https://soundcloud.com/x", "Old", 100)).unwrap();

    let mut refreshed = bookmark("https://soundcloud.com/x", "New", 999);
    refreshed.platform = Platform::SoundCloud;
    add_bookmark(&conn, &refreshed).unwrap();

    let all = list_bookmarks(&conn).unwrap();
    assert_eq!(all.len(), 1, "one bookmark per URL");
    assert_eq!(all[0].title, "New");
    assert_eq!(all[0].platform, Platform::SoundCloud);
    assert_eq!(all[0].added_at, 100, "first-add timestamp wins");
}

#[test]
fn bookmark_list_is_newest_first() {
    let conn = fresh_db();
    add_bookmark(&conn, &bookmark("https://a.example/1", "A", 10)).unwrap();
    add_bookmark(&conn, &bookmark("https://b.example/2", "B", 30)).unwrap();
    add_bookmark(&conn, &bookmark("https://c.example/3", "C", 20)).unwrap();

    let urls: Vec<String> = list_bookmarks(&conn)
        .unwrap()
        .into_iter()
        .map(|b| b.url)
        .collect();
    assert_eq!(
        urls,
        [
            "https://b.example/2",
            "https://c.example/3",
            "https://a.example/1"
        ]
    );
}

#[test]
fn bookmark_toggle_workflow_via_is_bookmarked() {
    // The UI toggle pattern: check, add if absent, remove if present.
    let conn = fresh_db();
    let url = "https://www.youtube.com/feed/trending";

    if !is_bookmarked(&conn, url).unwrap() {
        add_bookmark(&conn, &bookmark(url, "Trending", 1)).unwrap();
    }
    assert!(is_bookmarked(&conn, url).unwrap());

    if is_bookmarked(&conn, url).unwrap() {
        remove_bookmark(&conn, url).unwrap();
    }
    assert!(!is_bookmarked(&conn, url).unwrap());
}

// ---------------------------------------------------------------------------
// Search history: dedupe and ordering
// ---------------------------------------------------------------------------

#[test]
fn history_records_most_recent_first_on_migrated_db() {
    let conn = fresh_db();
    assert!(recent_searches(&conn, 15).unwrap().is_empty());

    record_search(&conn, "kotlin compose").unwrap();
    record_search(&conn, "rust tauri").unwrap();
    record_search(&conn, "lo-fi beats").unwrap();

    assert_eq!(
        recent_searches(&conn, 15).unwrap(),
        ["lo-fi beats", "rust tauri", "kotlin compose"]
    );
}

#[test]
fn history_dedupes_repeated_query_and_moves_it_to_front() {
    let conn = fresh_db();
    record_search(&conn, "alpha").unwrap();
    record_search(&conn, "beta").unwrap();
    record_search(&conn, "gamma").unwrap();
    record_search(&conn, "alpha").unwrap();

    let recent = recent_searches(&conn, 15).unwrap();
    assert_eq!(recent, ["alpha", "gamma", "beta"]);
    assert_eq!(recent.len(), 3, "re-recording must not duplicate the row");
}

#[test]
fn history_trims_queries_and_ignores_blank_ones() {
    let conn = fresh_db();
    record_search(&conn, "").unwrap();
    record_search(&conn, "   ").unwrap();
    record_search(&conn, "\t\n").unwrap();
    assert!(recent_searches(&conn, 15).unwrap().is_empty());

    record_search(&conn, "  music  ").unwrap();
    assert_eq!(recent_searches(&conn, 15).unwrap(), ["music"]);

    // The trimmed and untrimmed spellings are the same history entry.
    record_search(&conn, "music").unwrap();
    record_search(&conn, "  music ").unwrap();
    assert_eq!(recent_searches(&conn, 15).unwrap(), ["music"]);
}

#[test]
fn history_respects_limit_and_zero_limit_is_empty() {
    let conn = fresh_db();
    for q in ["one", "two", "three", "four"] {
        record_search(&conn, q).unwrap();
    }
    assert_eq!(recent_searches(&conn, 2).unwrap(), ["four", "three"]);
    assert_eq!(recent_searches(&conn, 100).unwrap().len(), 4);
    assert!(recent_searches(&conn, 0).unwrap().is_empty());
}

#[test]
fn history_clear_removes_everything_and_recording_still_works() {
    let conn = fresh_db();
    record_search(&conn, "before").unwrap();
    record_search(&conn, "also before").unwrap();

    clear_history(&conn).unwrap();
    assert!(recent_searches(&conn, 15).unwrap().is_empty());

    // Clearing an already empty history is fine, and the store is
    // usable again afterwards.
    clear_history(&conn).unwrap();
    record_search(&conn, "after").unwrap();
    assert_eq!(recent_searches(&conn, 15).unwrap(), ["after"]);
}

// ---------------------------------------------------------------------------
// Cross-module integration
// ---------------------------------------------------------------------------

#[test]
fn all_four_stores_coexist_on_one_connection() {
    let conn = fresh_db();

    add_entry(&conn, &entry("v1", "Shared DB Video", MediaKind::Video, 10)).unwrap();
    add_subscription(&conn, &subscription("chan-a", "Channel A")).unwrap();
    add_bookmark(&conn, &bookmark("https://example.com/page", "Page", 20)).unwrap();
    record_search(&conn, "shared db").unwrap();

    assert_eq!(library_ids(&conn, "all", ""), ["v1"]);
    assert_eq!(list_subscriptions(&conn).unwrap().len(), 1);
    assert_eq!(list_bookmarks(&conn).unwrap().len(), 1);
    assert_eq!(recent_searches(&conn, 15).unwrap(), ["shared db"]);

    // Mutating one store leaves the others untouched.
    remove_entry(&conn, "v1").unwrap();
    clear_history(&conn).unwrap();
    assert!(library_ids(&conn, "all", "").is_empty());
    assert!(recent_searches(&conn, 15).unwrap().is_empty());
    assert_eq!(list_subscriptions(&conn).unwrap().len(), 1);
    assert_eq!(list_bookmarks(&conn).unwrap().len(), 1);

    remove_subscription(&conn, "chan-a").unwrap();
    remove_bookmark(&conn, "https://example.com/page").unwrap();
    assert!(list_subscriptions(&conn).unwrap().is_empty());
    assert!(list_bookmarks(&conn).unwrap().is_empty());
}

#[test]
fn stores_survive_file_backed_reopen() {
    let dir = std::env::temp_dir().join(format!("snaptube-db-library-subs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let db_path = dir.join("snaptube.db");

    {
        let conn = open_db(&db_path).expect("open file db");
        let mut item = entry("v1", "Persisted Video", MediaKind::Video, 42);
        item.favorite = true;
        add_entry(&conn, &item).unwrap();
        mark_played(&conn, "v1").unwrap();

        let mut sub = subscription("chan-a", "Persisted Channel");
        sub.last_seen_video_id = Some("vid-1".to_string());
        add_subscription(&conn, &sub).unwrap();
        touch_checked(&conn, "chan-a", 555, None).unwrap();

        add_bookmark(&conn, &bookmark("https://example.com/keep", "Keep", 77)).unwrap();
        record_search(&conn, "persisted query").unwrap();
    }

    {
        let conn = open_db(&db_path).expect("reopen file db");
        let got = get_entry(&conn, "v1").unwrap().unwrap();
        assert_eq!(got.title, "Persisted Video");
        assert!(got.favorite);
        assert_eq!(got.play_count, 1);

        let sub = get_subscription(&conn, "chan-a").unwrap().unwrap();
        assert_eq!(sub.last_checked_at, 555);
        assert_eq!(sub.last_seen_video_id.as_deref(), Some("vid-1"));

        assert!(is_bookmarked(&conn, "https://example.com/keep").unwrap());
        assert_eq!(recent_searches(&conn, 15).unwrap(), ["persisted query"]);
    }

    let _ = std::fs::remove_dir_all(&dir);
}
