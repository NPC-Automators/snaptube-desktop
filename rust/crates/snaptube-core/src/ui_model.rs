//! UI navigation / filter enums and player-adjacent data types.
//!
//! Port of the parts of `model/MediaModels.kt` that are not in
//! [`crate::model`]: the tab, theme, search-filter and play-filter
//! enums (with their Kotlin display labels) and the plain data
//! classes `PlayerSession`, `SniffedMediaLink`, `VideoComment`,
//! `MediaProbeInfo` and `LargeFileItem`.
//!
//! All types crossing the Tauri boundary derive `Serialize` /
//! `Deserialize`; structs use `camelCase` field names and enums use
//! `camelCase` variant names, matching the other core enums
//! (e.g. `PresetKind`). Kotlin `Long` fields map to `i64` (or `u64`
//! for byte counts) and Kotlin `Int` fields to `u32`.

use serde::{Deserialize, Serialize};

use crate::model::{DownloadJob, MediaItem};

// ---------------------------------------------------------------------------
// Navigation enums
// ---------------------------------------------------------------------------

/// Top-level tab of the main window (Kotlin `MainTab`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MainTab {
    Download,
    Play,
    Settings,
}

impl MainTab {
    /// Display label, exactly as in Kotlin `MainTab.label`.
    pub fn label(&self) -> &'static str {
        match self {
            MainTab::Download => "Download",
            MainTab::Play => "Play",
            MainTab::Settings => "Settings",
        }
    }
}

impl Default for MainTab {
    fn default() -> Self {
        Self::Download
    }
}

/// Sub-tab of the Download tab (Kotlin `DownloadSubTab`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DownloadSubTab {
    Search,
    YouTube,
    Music,
    More,
    Sub,
}

impl DownloadSubTab {
    /// Display label, exactly as in Kotlin `DownloadSubTab.label`.
    pub fn label(&self) -> &'static str {
        match self {
            DownloadSubTab::Search => "Search",
            DownloadSubTab::YouTube => "YouTube",
            DownloadSubTab::Music => "Music",
            DownloadSubTab::More => "More",
            DownloadSubTab::Sub => "Sub",
        }
    }
}

impl Default for DownloadSubTab {
    fn default() -> Self {
        Self::Search
    }
}

/// App colour theme (Kotlin `ThemeMode`).
///
/// The Kotlin `AppSettings` default is `ThemeMode.DARK`, mirrored by
/// the `Default` impl here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ThemeMode {
    Dark,
    Light,
    System,
}

impl ThemeMode {
    /// Display label, exactly as in Kotlin `ThemeMode.label`.
    pub fn label(&self) -> &'static str {
        match self {
            ThemeMode::Dark => "Dark",
            ThemeMode::Light => "Light",
            ThemeMode::System => "System",
        }
    }
}

impl Default for ThemeMode {
    fn default() -> Self {
        Self::Dark
    }
}

/// Sub-tab of the Play tab (Kotlin `PlaySubTab`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlaySubTab {
    Downloaded,
    Downloading,
}

impl PlaySubTab {
    /// Display label, exactly as in Kotlin `PlaySubTab.label`.
    pub fn label(&self) -> &'static str {
        match self {
            PlaySubTab::Downloaded => "Downloaded",
            PlaySubTab::Downloading => "Downloading",
        }
    }
}

impl Default for PlaySubTab {
    fn default() -> Self {
        Self::Downloaded
    }
}

/// A screen within the Settings tab (Kotlin `SettingsScreen`).
///
/// The Kotlin enum carried no display label, so none is provided
/// here either.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SettingsScreen {
    Home,
    DownloadSettings,
    PlaybackSettings,
    NotificationSettings,
    Theme,
    RecoverDeleted,
    Vault,
    Bookmarks,
    JunkClean,
    LargeFiles,
    AccountCookies,
    BrowserExtension,
    Language,
    About,
}

impl Default for SettingsScreen {
    fn default() -> Self {
        Self::Home
    }
}

// ---------------------------------------------------------------------------
// Search filter enums
// ---------------------------------------------------------------------------

/// Content-type filter for search results (Kotlin `SearchFilter`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SearchFilter {
    All,
    Videos,
    Music,
    Playlists,
}

impl SearchFilter {
    /// Display label, exactly as in Kotlin `SearchFilter.label`.
    pub fn label(&self) -> &'static str {
        match self {
            SearchFilter::All => "All",
            SearchFilter::Videos => "Videos",
            SearchFilter::Music => "Music",
            SearchFilter::Playlists => "Playlists",
        }
    }
}

impl Default for SearchFilter {
    fn default() -> Self {
        Self::All
    }
}

/// Duration filter for search results (Kotlin `SearchDurationFilter`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SearchDurationFilter {
    Any,
    Short,
    Medium,
    Long,
}

impl SearchDurationFilter {
    /// Display label, exactly as in Kotlin `SearchDurationFilter.label`.
    pub fn label(&self) -> &'static str {
        match self {
            SearchDurationFilter::Any => "Any length",
            SearchDurationFilter::Short => "< 4 min",
            SearchDurationFilter::Medium => "4\u{2013}20 min",
            SearchDurationFilter::Long => "> 20 min",
        }
    }
}

impl Default for SearchDurationFilter {
    fn default() -> Self {
        Self::Any
    }
}

/// Sort order for search results (Kotlin `SearchSortOrder`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SearchSortOrder {
    Relevance,
    Views,
    Duration,
}

impl SearchSortOrder {
    /// Display label, exactly as in Kotlin `SearchSortOrder.label`.
    pub fn label(&self) -> &'static str {
        match self {
            SearchSortOrder::Relevance => "Relevance",
            SearchSortOrder::Views => "Most views",
            SearchSortOrder::Duration => "Longest",
        }
    }
}

impl Default for SearchSortOrder {
    fn default() -> Self {
        Self::Relevance
    }
}

// ---------------------------------------------------------------------------
// Play / library filter enums
// ---------------------------------------------------------------------------

/// Content filter for the Play library (Kotlin `PlayLibraryFilter`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlayLibraryFilter {
    All,
    Video,
    Music,
    Captions,
}

impl PlayLibraryFilter {
    /// Display label, exactly as in Kotlin `PlayLibraryFilter.label`.
    pub fn label(&self) -> &'static str {
        match self {
            PlayLibraryFilter::All => "All",
            PlayLibraryFilter::Video => "Video",
            PlayLibraryFilter::Music => "Music",
            PlayLibraryFilter::Captions => "With Captions",
        }
    }
}

impl Default for PlayLibraryFilter {
    fn default() -> Self {
        Self::All
    }
}

/// Sort order for the Play library (Kotlin `PlaySortOrder`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlaySortOrder {
    Newest,
    Oldest,
    Largest,
    Smallest,
    NameAz,
}

impl PlaySortOrder {
    /// Display label, exactly as in Kotlin `PlaySortOrder.label`.
    pub fn label(&self) -> &'static str {
        match self {
            PlaySortOrder::Newest => "Newest added",
            PlaySortOrder::Oldest => "Oldest added",
            PlaySortOrder::Largest => "Largest file",
            PlaySortOrder::Smallest => "Smallest file",
            PlaySortOrder::NameAz => "Name A\u{2013}Z",
        }
    }
}

impl Default for PlaySortOrder {
    fn default() -> Self {
        Self::Newest
    }
}

// ---------------------------------------------------------------------------
// Data classes
// ---------------------------------------------------------------------------

/// The media currently loaded in the player (Kotlin `PlayerSession`).
///
/// The Kotlin `queue` held `MediaItem`s and `localQueue` held
/// `DownloadTask`s; here they hold this crate's [`MediaItem`] and
/// [`DownloadJob`] (the contract's reshaped counterparts of those
/// Kotlin types). Fields that had Kotlin defaults keep them via
/// `#[serde(default)]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerSession {
    pub title: String,
    pub author: String,
    pub media_url: String,
    pub source_page_url: String,
    #[serde(default)]
    pub thumbnail_url: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub view_count: u64,
    #[serde(default)]
    pub duration_sec: i64,
    #[serde(default)]
    pub is_audio_only: bool,
    #[serde(default)]
    pub is_minimized: bool,
    #[serde(default)]
    pub is_local_file: bool,
    #[serde(default)]
    pub subtitle_path: String,
    #[serde(default)]
    pub queue: Vec<MediaItem>,
    #[serde(default)]
    pub local_queue: Vec<DownloadJob>,
}

/// A media link sniffed from a browsed page (Kotlin `SniffedMediaLink`).
///
/// `kind` stays a free-form string, as in Kotlin (e.g. `"video"`,
/// `"audio"`), rather than the [`crate::model::MediaKind`] enum.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SniffedMediaLink {
    pub url: String,
    pub kind: String,
    pub label: String,
}

/// One comment on a video (Kotlin `VideoComment`), as parsed from the
/// yt-dlp `-J` `comments` array by the engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoComment {
    pub author: String,
    pub text: String,
    #[serde(default)]
    pub likes_text: String,
    #[serde(default)]
    pub time_text: String,
}

/// Technical details of a media file (Kotlin `MediaProbeInfo`), as
/// parsed from `ffmpeg -i` output by the engine's probe module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaProbeInfo {
    pub file_path: String,
    pub container: String,
    pub duration_sec: i64,
    pub size_bytes: u64,
    pub video_codec: String,
    pub resolution: String,
    pub audio_codec: String,
    pub sample_rate: String,
    pub bitrate_kbps: u32,
}

/// One oversized file found by the cleaner (Kotlin `LargeFileItem`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LargeFileItem {
    pub path: String,
    pub name: String,
    pub size_bytes: u64,
    pub modified_at: i64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MediaKind;
    use crate::presets::PresetKind;
    use crate::site::Platform;

    #[test]
    fn main_tab_labels_match_kotlin() {
        assert_eq!(MainTab::Download.label(), "Download");
        assert_eq!(MainTab::Play.label(), "Play");
        assert_eq!(MainTab::Settings.label(), "Settings");
    }

    #[test]
    fn download_sub_tab_labels_match_kotlin() {
        assert_eq!(DownloadSubTab::Search.label(), "Search");
        assert_eq!(DownloadSubTab::YouTube.label(), "YouTube");
        assert_eq!(DownloadSubTab::Music.label(), "Music");
        assert_eq!(DownloadSubTab::More.label(), "More");
        assert_eq!(DownloadSubTab::Sub.label(), "Sub");
    }

    #[test]
    fn theme_mode_labels_match_kotlin_and_default_is_dark() {
        assert_eq!(ThemeMode::Dark.label(), "Dark");
        assert_eq!(ThemeMode::Light.label(), "Light");
        assert_eq!(ThemeMode::System.label(), "System");
        assert_eq!(ThemeMode::default(), ThemeMode::Dark);
    }

    #[test]
    fn search_filter_labels_match_kotlin() {
        assert_eq!(SearchFilter::All.label(), "All");
        assert_eq!(SearchFilter::Videos.label(), "Videos");
        assert_eq!(SearchFilter::Music.label(), "Music");
        assert_eq!(SearchFilter::Playlists.label(), "Playlists");
    }

    #[test]
    fn search_duration_filter_labels_match_kotlin() {
        assert_eq!(SearchDurationFilter::Any.label(), "Any length");
        assert_eq!(SearchDurationFilter::Short.label(), "< 4 min");
        assert_eq!(SearchDurationFilter::Medium.label(), "4\u{2013}20 min");
        assert_eq!(SearchDurationFilter::Long.label(), "> 20 min");
    }

    #[test]
    fn search_sort_order_labels_match_kotlin() {
        assert_eq!(SearchSortOrder::Relevance.label(), "Relevance");
        assert_eq!(SearchSortOrder::Views.label(), "Most views");
        assert_eq!(SearchSortOrder::Duration.label(), "Longest");
    }

    #[test]
    fn play_sub_tab_labels_match_kotlin() {
        assert_eq!(PlaySubTab::Downloaded.label(), "Downloaded");
        assert_eq!(PlaySubTab::Downloading.label(), "Downloading");
    }

    #[test]
    fn play_library_filter_labels_match_kotlin() {
        assert_eq!(PlayLibraryFilter::All.label(), "All");
        assert_eq!(PlayLibraryFilter::Video.label(), "Video");
        assert_eq!(PlayLibraryFilter::Music.label(), "Music");
        assert_eq!(PlayLibraryFilter::Captions.label(), "With Captions");
    }

    #[test]
    fn play_sort_order_labels_match_kotlin() {
        assert_eq!(PlaySortOrder::Newest.label(), "Newest added");
        assert_eq!(PlaySortOrder::Oldest.label(), "Oldest added");
        assert_eq!(PlaySortOrder::Largest.label(), "Largest file");
        assert_eq!(PlaySortOrder::Smallest.label(), "Smallest file");
        assert_eq!(PlaySortOrder::NameAz.label(), "Name A\u{2013}Z");
    }

    #[test]
    fn enum_serde_names_are_camel_case() {
        let cases: Vec<(String, String)> = vec![
            (
                serde_json::to_string(&MainTab::Download).unwrap(),
                "\"download\"".to_string(),
            ),
            (
                serde_json::to_string(&DownloadSubTab::YouTube).unwrap(),
                "\"youTube\"".to_string(),
            ),
            (
                serde_json::to_string(&ThemeMode::System).unwrap(),
                "\"system\"".to_string(),
            ),
            (
                serde_json::to_string(&SearchFilter::Playlists).unwrap(),
                "\"playlists\"".to_string(),
            ),
            (
                serde_json::to_string(&SearchDurationFilter::Medium).unwrap(),
                "\"medium\"".to_string(),
            ),
            (
                serde_json::to_string(&SearchSortOrder::Relevance).unwrap(),
                "\"relevance\"".to_string(),
            ),
            (
                serde_json::to_string(&PlaySubTab::Downloading).unwrap(),
                "\"downloading\"".to_string(),
            ),
            (
                serde_json::to_string(&PlayLibraryFilter::Captions).unwrap(),
                "\"captions\"".to_string(),
            ),
            (
                serde_json::to_string(&PlaySortOrder::NameAz).unwrap(),
                "\"nameAz\"".to_string(),
            ),
            (
                serde_json::to_string(&SettingsScreen::Home).unwrap(),
                "\"home\"".to_string(),
            ),
            (
                serde_json::to_string(&SettingsScreen::DownloadSettings).unwrap(),
                "\"downloadSettings\"".to_string(),
            ),
            (
                serde_json::to_string(&SettingsScreen::PlaybackSettings).unwrap(),
                "\"playbackSettings\"".to_string(),
            ),
            (
                serde_json::to_string(&SettingsScreen::NotificationSettings).unwrap(),
                "\"notificationSettings\"".to_string(),
            ),
            (
                serde_json::to_string(&SettingsScreen::RecoverDeleted).unwrap(),
                "\"recoverDeleted\"".to_string(),
            ),
            (
                serde_json::to_string(&SettingsScreen::JunkClean).unwrap(),
                "\"junkClean\"".to_string(),
            ),
            (
                serde_json::to_string(&SettingsScreen::LargeFiles).unwrap(),
                "\"largeFiles\"".to_string(),
            ),
            (
                serde_json::to_string(&SettingsScreen::AccountCookies).unwrap(),
                "\"accountCookies\"".to_string(),
            ),
            (
                serde_json::to_string(&SettingsScreen::BrowserExtension).unwrap(),
                "\"browserExtension\"".to_string(),
            ),
        ];
        for (actual, expected) in cases {
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn enums_round_trip_through_serde() {
        macro_rules! round_trip {
            ($ty:ty, $variants:expr) => {
                for variant in $variants {
                    let json = serde_json::to_string(&variant).unwrap();
                    let back: $ty = serde_json::from_str(&json).unwrap();
                    assert_eq!(back, variant);
                }
            };
        }
        round_trip!(
            MainTab,
            [MainTab::Download, MainTab::Play, MainTab::Settings]
        );
        round_trip!(
            DownloadSubTab,
            [
                DownloadSubTab::Search,
                DownloadSubTab::YouTube,
                DownloadSubTab::Music,
                DownloadSubTab::More,
                DownloadSubTab::Sub
            ]
        );
        round_trip!(
            ThemeMode,
            [ThemeMode::Dark, ThemeMode::Light, ThemeMode::System]
        );
        round_trip!(
            SearchFilter,
            [
                SearchFilter::All,
                SearchFilter::Videos,
                SearchFilter::Music,
                SearchFilter::Playlists
            ]
        );
        round_trip!(
            SearchDurationFilter,
            [
                SearchDurationFilter::Any,
                SearchDurationFilter::Short,
                SearchDurationFilter::Medium,
                SearchDurationFilter::Long
            ]
        );
        round_trip!(
            SearchSortOrder,
            [
                SearchSortOrder::Relevance,
                SearchSortOrder::Views,
                SearchSortOrder::Duration
            ]
        );
        round_trip!(
            PlaySubTab,
            [PlaySubTab::Downloaded, PlaySubTab::Downloading]
        );
        round_trip!(
            PlayLibraryFilter,
            [
                PlayLibraryFilter::All,
                PlayLibraryFilter::Video,
                PlayLibraryFilter::Music,
                PlayLibraryFilter::Captions
            ]
        );
        round_trip!(
            PlaySortOrder,
            [
                PlaySortOrder::Newest,
                PlaySortOrder::Oldest,
                PlaySortOrder::Largest,
                PlaySortOrder::Smallest,
                PlaySortOrder::NameAz
            ]
        );
        round_trip!(
            SettingsScreen,
            [
                SettingsScreen::Home,
                SettingsScreen::DownloadSettings,
                SettingsScreen::PlaybackSettings,
                SettingsScreen::NotificationSettings,
                SettingsScreen::Theme,
                SettingsScreen::RecoverDeleted,
                SettingsScreen::Vault,
                SettingsScreen::Bookmarks,
                SettingsScreen::JunkClean,
                SettingsScreen::LargeFiles,
                SettingsScreen::AccountCookies,
                SettingsScreen::BrowserExtension,
                SettingsScreen::Language,
                SettingsScreen::About
            ]
        );
    }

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
            status: crate::model::DownloadStatus::Completed,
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

    #[test]
    fn player_session_uses_camel_case_and_round_trips() {
        let session = PlayerSession {
            title: "Sample Video".to_string(),
            author: "Sample Channel".to_string(),
            media_url: "https://example.com/media.mp4".to_string(),
            source_page_url: "https://www.youtube.com/watch?v=abc123".to_string(),
            thumbnail_url: "https://i.ytimg.com/vi/abc123/hqdefault.jpg".to_string(),
            description: "A sample.".to_string(),
            view_count: 1_234_567,
            duration_sec: 212,
            is_audio_only: false,
            is_minimized: true,
            is_local_file: false,
            subtitle_path: "/downloads/sample.en.srt".to_string(),
            queue: vec![sample_item()],
            local_queue: vec![sample_job()],
        };
        let json = serde_json::to_value(&session).unwrap();
        assert_eq!(json["mediaUrl"], "https://example.com/media.mp4");
        assert_eq!(
            json["sourcePageUrl"],
            "https://www.youtube.com/watch?v=abc123"
        );
        assert_eq!(
            json["thumbnailUrl"],
            "https://i.ytimg.com/vi/abc123/hqdefault.jpg"
        );
        assert_eq!(json["viewCount"], 1_234_567);
        assert_eq!(json["durationSec"], 212);
        assert_eq!(json["isAudioOnly"], false);
        assert_eq!(json["isMinimized"], true);
        assert_eq!(json["isLocalFile"], false);
        assert_eq!(json["subtitlePath"], "/downloads/sample.en.srt");
        assert_eq!(json["queue"][0]["title"], "Queued Video");
        assert_eq!(json["localQueue"][0]["title"], "Local Video");
        let back: PlayerSession = serde_json::from_value(json).unwrap();
        assert_eq!(back, session);
    }

    #[test]
    fn player_session_defaults_fill_omitted_fields() {
        let session: PlayerSession = serde_json::from_str(
            r#"{"title":"T","author":"A","mediaUrl":"m","sourcePageUrl":"p"}"#,
        )
        .unwrap();
        assert_eq!(session.thumbnail_url, "");
        assert_eq!(session.description, "");
        assert_eq!(session.view_count, 0);
        assert_eq!(session.duration_sec, 0);
        assert!(!session.is_audio_only);
        assert!(!session.is_minimized);
        assert!(!session.is_local_file);
        assert_eq!(session.subtitle_path, "");
        assert!(session.queue.is_empty());
        assert!(session.local_queue.is_empty());
    }

    #[test]
    fn sniffed_media_link_round_trips() {
        let link = SniffedMediaLink {
            url: "https://cdn.example.com/movie.mp4".to_string(),
            kind: "video".to_string(),
            label: "movie.mp4 (1080p)".to_string(),
        };
        let json = serde_json::to_string(&link).unwrap();
        let back: SniffedMediaLink = serde_json::from_str(&json).unwrap();
        assert_eq!(back, link);
    }

    #[test]
    fn video_comment_uses_camel_case_and_round_trips() {
        let comment = VideoComment {
            author: "@viewer".to_string(),
            text: "Great video!".to_string(),
            likes_text: "1.2K".to_string(),
            time_text: "3 days ago".to_string(),
        };
        let json = serde_json::to_value(&comment).unwrap();
        assert_eq!(json["likesText"], "1.2K");
        assert_eq!(json["timeText"], "3 days ago");
        let back: VideoComment = serde_json::from_value(json).unwrap();
        assert_eq!(back, comment);
    }

    #[test]
    fn video_comment_defaults_fill_omitted_fields() {
        let comment: VideoComment = serde_json::from_str(r#"{"author":"@a","text":"hi"}"#).unwrap();
        assert_eq!(comment.likes_text, "");
        assert_eq!(comment.time_text, "");
    }

    #[test]
    fn media_probe_info_uses_camel_case_and_round_trips() {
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
        assert_eq!(json["filePath"], "/downloads/movie.mkv");
        assert_eq!(json["durationSec"], 5_432);
        assert_eq!(json["sizeBytes"], 734_003_200);
        assert_eq!(json["videoCodec"], "h264");
        assert_eq!(json["audioCodec"], "aac");
        assert_eq!(json["sampleRate"], "48000 Hz");
        assert_eq!(json["bitrateKbps"], 1_080);
        let back: MediaProbeInfo = serde_json::from_value(json).unwrap();
        assert_eq!(back, info);
    }

    #[test]
    fn large_file_item_uses_camel_case_and_round_trips() {
        let item = LargeFileItem {
            path: "/downloads/big.iso".to_string(),
            name: "big.iso".to_string(),
            size_bytes: 4_294_967_296,
            modified_at: 1_700_000_000,
        };
        let json = serde_json::to_value(&item).unwrap();
        assert_eq!(json["sizeBytes"], 4_294_967_296u64);
        assert_eq!(json["modifiedAt"], 1_700_000_000);
        let back: LargeFileItem = serde_json::from_value(json).unwrap();
        assert_eq!(back, item);
    }
}
