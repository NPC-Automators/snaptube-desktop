//! Integration tests for the `ui_model` and `ids` modules.
//!
//! Exercises only the public `snaptube_core` API, the way the Tauri
//! app and frontend consume it:
//! - every `ui_model` enum round-trips through serde, with a spot
//!   check on the Kotlin display labels and the camelCase wire names,
//! - `PlayerSession`, `VideoComment` and `MediaProbeInfo` serialize
//!   with camelCase field names (and round-trip losslessly),
//! - `ids::new_id` produces well-formed UUID v4 strings, unique over
//!   100 generated ids,
//! - `ids::new_job_id` is deterministic for the same `(url, now)`
//!   pair and changes when either input changes.
//!
//! These tests live outside the modules on purpose: a serde rename,
//! a label drift, or an id-format change fails here even if the
//! per-module unit tests were updated to match.

use std::collections::HashSet;

use snaptube_core::ids::{new_id, new_job_id};
use snaptube_core::model::{DownloadJob, DownloadStatus, MediaItem, MediaKind};
use snaptube_core::presets::PresetKind;
use snaptube_core::site::Platform;
use snaptube_core::ui_model::{
    DownloadSubTab, LargeFileItem, MainTab, MediaProbeInfo, PlayLibraryFilter, PlaySortOrder,
    PlaySubTab, PlayerSession, SearchDurationFilter, SearchFilter, SearchSortOrder, SettingsScreen,
    SniffedMediaLink, ThemeMode, VideoComment,
};

// ---------------------------------------------------------------------------
// Enum serde round-trips
// ---------------------------------------------------------------------------

/// Serializes `variant`, asserts the exact wire form, and asserts the
/// value deserializes back to itself.
macro_rules! assert_enum_round_trip {
    ($ty:ty, $variant:expr, $wire:expr) => {{
        let variant: $ty = $variant;
        let json = serde_json::to_string(&variant).unwrap();
        assert_eq!(json, $wire, "wire form of {variant:?}");
        let back: $ty = serde_json::from_str(&json).unwrap();
        assert_eq!(back, variant, "round-trip of {variant:?}");
    }};
}

#[test]
fn main_tab_round_trips() {
    assert_enum_round_trip!(MainTab, MainTab::Download, "\"download\"");
    assert_enum_round_trip!(MainTab, MainTab::Play, "\"play\"");
    assert_enum_round_trip!(MainTab, MainTab::Settings, "\"settings\"");
}

#[test]
fn download_sub_tab_round_trips() {
    assert_enum_round_trip!(DownloadSubTab, DownloadSubTab::Search, "\"search\"");
    // camelCase, not lowercase: the multi-word variant keeps its cap.
    assert_enum_round_trip!(DownloadSubTab, DownloadSubTab::YouTube, "\"youTube\"");
    assert_enum_round_trip!(DownloadSubTab, DownloadSubTab::Music, "\"music\"");
    assert_enum_round_trip!(DownloadSubTab, DownloadSubTab::More, "\"more\"");
    assert_enum_round_trip!(DownloadSubTab, DownloadSubTab::Sub, "\"sub\"");
}

#[test]
fn theme_mode_round_trips() {
    assert_enum_round_trip!(ThemeMode, ThemeMode::Dark, "\"dark\"");
    assert_enum_round_trip!(ThemeMode, ThemeMode::Light, "\"light\"");
    assert_enum_round_trip!(ThemeMode, ThemeMode::System, "\"system\"");
}

#[test]
fn search_enums_round_trip() {
    assert_enum_round_trip!(SearchFilter, SearchFilter::All, "\"all\"");
    assert_enum_round_trip!(SearchFilter, SearchFilter::Videos, "\"videos\"");
    assert_enum_round_trip!(SearchFilter, SearchFilter::Music, "\"music\"");
    assert_enum_round_trip!(SearchFilter, SearchFilter::Playlists, "\"playlists\"");

    assert_enum_round_trip!(SearchDurationFilter, SearchDurationFilter::Any, "\"any\"");
    assert_enum_round_trip!(
        SearchDurationFilter,
        SearchDurationFilter::Short,
        "\"short\""
    );
    assert_enum_round_trip!(
        SearchDurationFilter,
        SearchDurationFilter::Medium,
        "\"medium\""
    );
    assert_enum_round_trip!(SearchDurationFilter, SearchDurationFilter::Long, "\"long\"");

    assert_enum_round_trip!(SearchSortOrder, SearchSortOrder::Relevance, "\"relevance\"");
    assert_enum_round_trip!(SearchSortOrder, SearchSortOrder::Views, "\"views\"");
    assert_enum_round_trip!(SearchSortOrder, SearchSortOrder::Duration, "\"duration\"");
}

#[test]
fn play_enums_round_trip() {
    assert_enum_round_trip!(PlaySubTab, PlaySubTab::Downloaded, "\"downloaded\"");
    assert_enum_round_trip!(PlaySubTab, PlaySubTab::Downloading, "\"downloading\"");

    assert_enum_round_trip!(PlayLibraryFilter, PlayLibraryFilter::All, "\"all\"");
    assert_enum_round_trip!(PlayLibraryFilter, PlayLibraryFilter::Video, "\"video\"");
    assert_enum_round_trip!(PlayLibraryFilter, PlayLibraryFilter::Music, "\"music\"");
    assert_enum_round_trip!(
        PlayLibraryFilter,
        PlayLibraryFilter::Captions,
        "\"captions\""
    );

    assert_enum_round_trip!(PlaySortOrder, PlaySortOrder::Newest, "\"newest\"");
    assert_enum_round_trip!(PlaySortOrder, PlaySortOrder::Oldest, "\"oldest\"");
    assert_enum_round_trip!(PlaySortOrder, PlaySortOrder::Largest, "\"largest\"");
    assert_enum_round_trip!(PlaySortOrder, PlaySortOrder::Smallest, "\"smallest\"");
    assert_enum_round_trip!(PlaySortOrder, PlaySortOrder::NameAz, "\"nameAz\"");
}

#[test]
fn settings_screen_round_trips() {
    assert_enum_round_trip!(SettingsScreen, SettingsScreen::Home, "\"home\"");
    assert_enum_round_trip!(
        SettingsScreen,
        SettingsScreen::DownloadSettings,
        "\"downloadSettings\""
    );
    assert_enum_round_trip!(
        SettingsScreen,
        SettingsScreen::PlaybackSettings,
        "\"playbackSettings\""
    );
    assert_enum_round_trip!(
        SettingsScreen,
        SettingsScreen::NotificationSettings,
        "\"notificationSettings\""
    );
    assert_enum_round_trip!(SettingsScreen, SettingsScreen::Theme, "\"theme\"");
    assert_enum_round_trip!(
        SettingsScreen,
        SettingsScreen::RecoverDeleted,
        "\"recoverDeleted\""
    );
    assert_enum_round_trip!(SettingsScreen, SettingsScreen::Vault, "\"vault\"");
    assert_enum_round_trip!(SettingsScreen, SettingsScreen::Bookmarks, "\"bookmarks\"");
    assert_enum_round_trip!(SettingsScreen, SettingsScreen::JunkClean, "\"junkClean\"");
    assert_enum_round_trip!(SettingsScreen, SettingsScreen::LargeFiles, "\"largeFiles\"");
    assert_enum_round_trip!(
        SettingsScreen,
        SettingsScreen::AccountCookies,
        "\"accountCookies\""
    );
    assert_enum_round_trip!(
        SettingsScreen,
        SettingsScreen::BrowserExtension,
        "\"browserExtension\""
    );
    assert_enum_round_trip!(SettingsScreen, SettingsScreen::Language, "\"language\"");
    assert_enum_round_trip!(SettingsScreen, SettingsScreen::About, "\"about\"");
}

// ---------------------------------------------------------------------------
// Enum labels: spot checks on the labels that differ from the variant
// name (the plain ones are covered exhaustively by the unit tests).
// ---------------------------------------------------------------------------

#[test]
fn label_spot_checks_match_kotlin() {
    // Identity labels.
    assert_eq!(MainTab::Play.label(), "Play");
    assert_eq!(DownloadSubTab::YouTube.label(), "YouTube");
    assert_eq!(ThemeMode::System.label(), "System");
    assert_eq!(PlaySubTab::Downloading.label(), "Downloading");

    // Labels that are not just the variant name spelled out.
    assert_eq!(SearchDurationFilter::Any.label(), "Any length");
    assert_eq!(SearchDurationFilter::Short.label(), "< 4 min");
    assert_eq!(SearchDurationFilter::Medium.label(), "4\u{2013}20 min");
    assert_eq!(SearchDurationFilter::Long.label(), "> 20 min");
    assert_eq!(SearchSortOrder::Views.label(), "Most views");
    assert_eq!(SearchSortOrder::Duration.label(), "Longest");
    assert_eq!(PlayLibraryFilter::Captions.label(), "With Captions");
    assert_eq!(PlaySortOrder::Newest.label(), "Newest added");
    assert_eq!(PlaySortOrder::Oldest.label(), "Oldest added");
    assert_eq!(PlaySortOrder::Largest.label(), "Largest file");
    assert_eq!(PlaySortOrder::Smallest.label(), "Smallest file");
    assert_eq!(PlaySortOrder::NameAz.label(), "Name A\u{2013}Z");

    // Every labelled enum variant has a non-empty label.
    assert!(!SearchFilter::Playlists.label().is_empty());
    assert!(!PlayLibraryFilter::All.label().is_empty());
}

// ---------------------------------------------------------------------------
// Struct fixtures
// ---------------------------------------------------------------------------

fn sample_item() -> MediaItem {
    MediaItem {
        id: "abc123".to_string(),
        url: "https://www.youtube.com/watch?v=abc123".to_string(),
        title: "Queued Video".to_string(),
        platform: Platform::YouTube,
        duration_secs: Some(95.0),
        thumbnail: None,
        uploader: Some("Sample Channel".to_string()),
        kind: MediaKind::Video,
        view_count: Some(42),
        is_live: false,
    }
}

fn sample_job() -> DownloadJob {
    DownloadJob {
        id: "job-1".to_string(),
        url: "https://www.youtube.com/watch?v=abc123".to_string(),
        title: "Local Video".to_string(),
        platform: Platform::YouTube,
        format_id: Some("22".to_string()),
        preset: PresetKind::High720,
        output_path: "/downloads/Local Video.mp4".to_string(),
        status: DownloadStatus::Completed,
        progress: 100.0,
        speed_bps: None,
        eta_secs: None,
        filesize: Some(1_048_576),
        downloaded: 1_048_576,
        error: None,
        created_at: 1_700_000_000,
        updated_at: 1_700_000_100,
    }
}

fn sample_session() -> PlayerSession {
    PlayerSession {
        title: "Sample Video".to_string(),
        author: "Sample Channel".to_string(),
        media_url: "https://example.com/media.mp4".to_string(),
        source_page_url: "https://www.youtube.com/watch?v=abc123".to_string(),
        thumbnail_url: "https://i.ytimg.com/vi/abc123/hqdefault.jpg".to_string(),
        description: "A sample.".to_string(),
        view_count: 1_234_567,
        duration_sec: 212,
        is_audio_only: true,
        is_minimized: false,
        is_local_file: true,
        subtitle_path: "/downloads/sample.en.srt".to_string(),
        queue: vec![sample_item()],
        local_queue: vec![sample_job()],
    }
}

// ---------------------------------------------------------------------------
// PlayerSession: camelCase field names + round-trip
// ---------------------------------------------------------------------------

#[test]
fn player_session_serializes_camel_case_field_names() {
    let json = serde_json::to_value(sample_session()).unwrap();
    let obj = json.as_object().unwrap();

    // Single-word fields keep their name; multi-word fields camelCase.
    assert_eq!(obj["title"], "Sample Video");
    assert_eq!(obj["author"], "Sample Channel");
    assert_eq!(obj["mediaUrl"], "https://example.com/media.mp4");
    assert_eq!(
        obj["sourcePageUrl"],
        "https://www.youtube.com/watch?v=abc123"
    );
    assert_eq!(
        obj["thumbnailUrl"],
        "https://i.ytimg.com/vi/abc123/hqdefault.jpg"
    );
    assert_eq!(obj["description"], "A sample.");
    assert_eq!(obj["viewCount"], 1_234_567);
    assert_eq!(obj["durationSec"], 212);
    assert_eq!(obj["isAudioOnly"], true);
    assert_eq!(obj["isMinimized"], false);
    assert_eq!(obj["isLocalFile"], true);
    assert_eq!(obj["subtitlePath"], "/downloads/sample.en.srt");
    assert_eq!(obj["queue"][0]["id"], "abc123");
    assert_eq!(obj["localQueue"][0]["id"], "job-1");

    // No snake_case key may leak onto the wire.
    for snake in [
        "media_url",
        "source_page_url",
        "thumbnail_url",
        "view_count",
        "duration_sec",
        "is_audio_only",
        "is_minimized",
        "is_local_file",
        "subtitle_path",
        "local_queue",
    ] {
        assert!(!obj.contains_key(snake), "snake_case key leaked: {snake}");
    }
    assert_eq!(obj.len(), 14, "unexpected PlayerSession field set");
}

#[test]
fn player_session_round_trips_and_reads_camel_case_json() {
    let session = sample_session();
    let text = serde_json::to_string(&session).unwrap();
    let back: PlayerSession = serde_json::from_str(&text).unwrap();
    assert_eq!(back, session);

    // The exact wire shape the frontend sends must deserialize, with
    // the defaulted fields filled in when omitted.
    let minimal: PlayerSession =
        serde_json::from_str(r#"{"title":"T","author":"A","mediaUrl":"m","sourcePageUrl":"p"}"#)
            .unwrap();
    assert_eq!(minimal.media_url, "m");
    assert_eq!(minimal.source_page_url, "p");
    assert_eq!(minimal.view_count, 0);
    assert_eq!(minimal.duration_sec, 0);
    assert!(!minimal.is_audio_only);
    assert!(minimal.queue.is_empty());
    assert!(minimal.local_queue.is_empty());
}

// ---------------------------------------------------------------------------
// VideoComment: camelCase field names + round-trip
// ---------------------------------------------------------------------------

#[test]
fn video_comment_serializes_camel_case_field_names() {
    let comment = VideoComment {
        author: "@viewer".to_string(),
        text: "Great video!".to_string(),
        likes_text: "1.2K".to_string(),
        time_text: "3 days ago".to_string(),
    };
    let json = serde_json::to_value(&comment).unwrap();
    let obj = json.as_object().unwrap();
    assert_eq!(obj["author"], "@viewer");
    assert_eq!(obj["text"], "Great video!");
    assert_eq!(obj["likesText"], "1.2K");
    assert_eq!(obj["timeText"], "3 days ago");
    assert!(!obj.contains_key("likes_text"));
    assert!(!obj.contains_key("time_text"));
    assert_eq!(obj.len(), 4, "unexpected VideoComment field set");

    let back: VideoComment = serde_json::from_value(json).unwrap();
    assert_eq!(back, comment);

    // yt-dlp comment JSON without like/time text still parses.
    let sparse: VideoComment = serde_json::from_str(r#"{"author":"@a","text":"hi"}"#).unwrap();
    assert_eq!(sparse.likes_text, "");
    assert_eq!(sparse.time_text, "");
}

// ---------------------------------------------------------------------------
// MediaProbeInfo: camelCase field names + round-trip
// ---------------------------------------------------------------------------

#[test]
fn media_probe_info_serializes_camel_case_field_names() {
    let info = MediaProbeInfo {
        file_path: "/downloads/movie.mkv".to_string(),
        container: "matroska".to_string(),
        duration_sec: 5_432,
        size_bytes: 734_003_200,
        video_codec: "h264".to_string(),
        resolution: "1920x1080".to_string(),
        audio_codec: "aac".to_string(),
        sample_rate: "48000 Hz".to_string(),
        bitrate_kbps: 1_080,
    };
    let json = serde_json::to_value(&info).unwrap();
    let obj = json.as_object().unwrap();
    assert_eq!(obj["filePath"], "/downloads/movie.mkv");
    assert_eq!(obj["container"], "matroska");
    assert_eq!(obj["durationSec"], 5_432);
    assert_eq!(obj["sizeBytes"], 734_003_200);
    assert_eq!(obj["videoCodec"], "h264");
    assert_eq!(obj["resolution"], "1920x1080");
    assert_eq!(obj["audioCodec"], "aac");
    assert_eq!(obj["sampleRate"], "48000 Hz");
    assert_eq!(obj["bitrateKbps"], 1_080);
    for snake in [
        "file_path",
        "duration_sec",
        "size_bytes",
        "video_codec",
        "audio_codec",
        "sample_rate",
        "bitrate_kbps",
    ] {
        assert!(!obj.contains_key(snake), "snake_case key leaked: {snake}");
    }
    assert_eq!(obj.len(), 9, "unexpected MediaProbeInfo field set");

    let back: MediaProbeInfo = serde_json::from_value(json).unwrap();
    assert_eq!(back, info);
}

// ---------------------------------------------------------------------------
// Remaining ui_model structs: round-trip smoke tests
// ---------------------------------------------------------------------------

#[test]
fn sniffed_media_link_and_large_file_item_round_trip() {
    let link = SniffedMediaLink {
        url: "https://cdn.example.com/movie.mp4".to_string(),
        kind: "video".to_string(),
        label: "movie.mp4 (1080p)".to_string(),
    };
    let text = serde_json::to_string(&link).unwrap();
    assert_eq!(
        serde_json::from_str::<SniffedMediaLink>(&text).unwrap(),
        link
    );

    let item = LargeFileItem {
        path: "/downloads/big.iso".to_string(),
        name: "big.iso".to_string(),
        size_bytes: 4_294_967_296,
        modified_at: 1_700_000_000,
    };
    let json = serde_json::to_value(&item).unwrap();
    assert_eq!(json["sizeBytes"], 4_294_967_296u64);
    assert_eq!(json["modifiedAt"], 1_700_000_000);
    assert_eq!(serde_json::from_value::<LargeFileItem>(json).unwrap(), item);
}

// ---------------------------------------------------------------------------
// ids::new_id — UUID v4 format + uniqueness
// ---------------------------------------------------------------------------

/// Asserts the hyphenated UUID shape: 36 chars, hyphens at 8/13/18/23,
/// lowercase hex elsewhere, and the expected version nibble.
fn assert_uuid_shape(id: &str, version: u8) {
    assert_eq!(id.len(), 36, "id should be 36 chars: {id}");
    let bytes = id.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if [8, 13, 18, 23].contains(&i) {
            assert_eq!(b, b'-', "expected hyphen at {i} in {id}");
        } else {
            assert!(
                b.is_ascii_hexdigit() && !b.is_ascii_uppercase(),
                "expected lowercase hex at {i} in {id}"
            );
        }
    }
    assert_eq!(
        bytes[14],
        b'0' + version,
        "version nibble should be {version} in {id}"
    );
    assert!(
        matches!(bytes[19], b'8' | b'9' | b'a' | b'b'),
        "variant nibble should be 8, 9, a or b in {id}"
    );
}

#[test]
fn new_id_has_uuid_v4_format() {
    for _ in 0..20 {
        assert_uuid_shape(&new_id(), 4);
    }
}

#[test]
fn new_id_is_unique_over_100_ids() {
    let mut seen = HashSet::with_capacity(100);
    for _ in 0..100 {
        let id = new_id();
        assert!(seen.insert(id.clone()), "duplicate id generated: {id}");
    }
    assert_eq!(seen.len(), 100);
}

// ---------------------------------------------------------------------------
// ids::new_job_id — determinism
// ---------------------------------------------------------------------------

#[test]
fn new_job_id_is_deterministic_for_same_url_and_timestamp() {
    let url = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
    let now = 1_764_000_000;
    let first = new_job_id(url, now);
    // Repeated calls — including interleaved with other ids — agree.
    let _ = new_id();
    let _ = new_job_id("https://example.com/other", now);
    for _ in 0..10 {
        assert_eq!(new_job_id(url, now), first);
    }
    assert_uuid_shape(&first, 5);
}

#[test]
fn new_job_id_changes_with_url_or_timestamp() {
    let now = 1_764_000_000;
    let base = new_job_id("https://www.youtube.com/watch?v=aaaaaaaaaaa", now);
    assert_ne!(
        base,
        new_job_id("https://www.youtube.com/watch?v=bbbbbbbbbbb", now),
        "a different URL must give a different job id"
    );
    assert_ne!(
        base,
        new_job_id("https://www.youtube.com/watch?v=aaaaaaaaaaa", now + 1),
        "a different timestamp must give a different job id"
    );
    assert_ne!(
        base,
        new_job_id("https://www.youtube.com/watch?v=aaaaaaaaaaa", now - 1)
    );
    // Boundary inputs stay well-formed and deterministic.
    assert_uuid_shape(&new_job_id("", 0), 5);
    assert_eq!(new_job_id("", 0), new_job_id("", 0));
    assert_ne!(new_job_id("", 0), new_job_id("", 1));
}
