//! Model types ported from the Kotlin `MediaModels.kt`:
//! [`ExtractedMediaInfo`] plus the types it references ([`FormatOption`],
//! [`SubtitleOption`] and the playlist-entry type [`MediaItem`]).
//!
//! Field names are snake_case forms of the Kotlin camelCase names; types
//! map Long→i64, Int→i32, Boolean→bool, List→Vec, nullable→Option. Kotlin
//! defaults are mirrored in the `Default` impls and the `new`
//! constructors. Serde uses camelCase renames, matching the Kotlin
//! `@Serializable` shapes.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

fn default_source_site() -> String {
    "YouTube".to_string()
}

/// Kotlin `MediaKind` (in `MediaModels.kt`): the format-group kind.
/// Serialised by name, as in Kotlin (`"VIDEO"` / `"AUDIO"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum MediaKind {
    Video,
    Audio,
}

/// Playlist entry / list item (Kotlin `MediaItem` in `MediaModels.kt`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaItem {
    pub id: String,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub thumbnail_url: String,
    #[serde(default)]
    pub channel_name: String,
    #[serde(default)]
    pub channel_url: String,
    #[serde(default)]
    pub duration_sec: i64,
    #[serde(default)]
    pub view_count: i64,
    #[serde(default)]
    pub is_live: bool,
    #[serde(default)]
    pub is_playlist: bool,
    #[serde(default)]
    pub item_count: i32,
    #[serde(default = "default_source_site")]
    pub source_site: String,
}

impl MediaItem {
    pub fn new(id: impl Into<String>, title: impl Into<String>, url: impl Into<String>) -> Self {
        MediaItem {
            id: id.into(),
            title: title.into(),
            url: url.into(),
            ..MediaItem::default()
        }
    }
}

impl Default for MediaItem {
    fn default() -> Self {
        MediaItem {
            id: String::new(),
            title: String::new(),
            url: String::new(),
            thumbnail_url: String::new(),
            channel_name: String::new(),
            channel_url: String::new(),
            duration_sec: 0,
            view_count: 0,
            is_live: false,
            is_playlist: false,
            item_count: 0,
            source_site: default_source_site(),
        }
    }
}

/// One downloadable format (Kotlin `FormatOption` in `MediaModels.kt`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormatOption {
    pub format_id: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    pub group: MediaKind,
    pub container: String,
    #[serde(default)]
    pub resolution: String,
    #[serde(default)]
    pub height: i32,
    #[serde(default)]
    pub fps: i32,
    #[serde(default)]
    pub vcodec: String,
    #[serde(default)]
    pub acodec: String,
    #[serde(default)]
    pub abr_kbps: i32,
    #[serde(default)]
    pub estimated_bytes: i64,
    #[serde(default)]
    pub is_classic_mp3: bool,
    #[serde(default)]
    pub is_quick_option: bool,
    /// Kotlin default is `ytDlpSelector = formatId` (the format's own id);
    /// see [`FormatOption::new`]. A bare `Default` leaves it empty.
    #[serde(default)]
    pub yt_dlp_selector: String,
    #[serde(default)]
    pub audio_language: String,
    // Native-extractor fields (EXTRACTOR-RE.md §1.1 Format model / §6.4
    // item 1): a native extraction result carries its own URLs and
    // request headers, which the yt-dlp path never needed.
    #[serde(default)]
    pub download_url: Option<String>,
    #[serde(default)]
    pub play_url: Option<String>,
    #[serde(default)]
    pub headers: HashMap<String, Vec<String>>,
    #[serde(default)]
    pub cookies: String,
    #[serde(default)]
    pub mime_type: String,
    #[serde(default)]
    pub origin_tag: i32,
    #[serde(default)]
    pub codec_standard: String,
    #[serde(default = "default_expire_time")]
    pub expire_time_epoch_sec: i64,
    #[serde(default)]
    pub signature_cipher: String,
    #[serde(default)]
    pub signature_parameter: String,
    #[serde(default)]
    pub encrypted_signature: String,
    #[serde(default)]
    pub player_url: String,
    #[serde(default)]
    pub requires_decipher: bool,
    #[serde(default)]
    pub native_extractor_type: String,
    // SABR descriptor fields (Wave K4c, EXTRACTOR-RE.md §2.3/§8.1): the
    // format JSON's lastModified / xtags, carried verbatim as strings
    // because the SABR descriptor (vi9) serialises them as strings.
    // Blank = absent in the source format JSON.
    #[serde(default)]
    pub sabr_last_modified: String,
    #[serde(default)]
    pub sabr_xtags: String,
    // Audio-track flags (Wave K4e, port of the wj6 q/r/t flags set by
    // Parser.parseMediaItem / fillAudioTrackInfo, EXTRACTOR-RE.md §8.2):
    // q = the format JSON carried an `audioTrack` object at all;
    // r = that object's `audioIsDefault`; t = the track is original,
    // derived by the parser from the format URL's track type
    // (g3d.d(g3d.i(xtags, url))). All false for non-audio-track formats.
    #[serde(default)]
    pub audio_track_member: bool,
    #[serde(default)]
    pub audio_is_default: bool,
    #[serde(default)]
    pub audio_is_original: bool,
}

fn default_expire_time() -> i64 {
    -1
}

impl FormatOption {
    pub fn new(
        format_id: impl Into<String>,
        title: impl Into<String>,
        group: MediaKind,
        container: impl Into<String>,
    ) -> Self {
        let format_id = format_id.into();
        FormatOption {
            yt_dlp_selector: format_id.clone(),
            format_id,
            title: title.into(),
            group,
            container: container.into(),
            ..FormatOption::default()
        }
    }
}

impl Default for FormatOption {
    fn default() -> Self {
        FormatOption {
            format_id: String::new(),
            title: String::new(),
            subtitle: String::new(),
            group: MediaKind::Video,
            container: String::new(),
            resolution: String::new(),
            height: 0,
            fps: 0,
            vcodec: String::new(),
            acodec: String::new(),
            abr_kbps: 0,
            estimated_bytes: 0,
            is_classic_mp3: false,
            is_quick_option: false,
            yt_dlp_selector: String::new(),
            audio_language: String::new(),
            download_url: None,
            play_url: None,
            headers: HashMap::new(),
            cookies: String::new(),
            mime_type: String::new(),
            origin_tag: 0,
            codec_standard: String::new(),
            expire_time_epoch_sec: -1,
            signature_cipher: String::new(),
            signature_parameter: String::new(),
            encrypted_signature: String::new(),
            player_url: String::new(),
            requires_decipher: false,
            native_extractor_type: String::new(),
            sabr_last_modified: String::new(),
            sabr_xtags: String::new(),
            audio_track_member: false,
            audio_is_default: false,
            audio_is_original: false,
        }
    }
}

/// One subtitle track choice (Kotlin `SubtitleOption` in `MediaModels.kt`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleOption {
    pub language_code: String,
    pub language_name: String,
    #[serde(default)]
    pub is_auto_generated: bool,
}

impl SubtitleOption {
    pub fn new(language_code: impl Into<String>, language_name: impl Into<String>) -> Self {
        SubtitleOption {
            language_code: language_code.into(),
            language_name: language_name.into(),
            is_auto_generated: false,
        }
    }
}

/// The result of a native extraction (Kotlin `ExtractedMediaInfo` in
/// `MediaModels.kt`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedMediaInfo {
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub channel_name: String,
    #[serde(default)]
    pub channel_url: String,
    #[serde(default)]
    pub thumbnail_url: String,
    #[serde(default)]
    pub duration_sec: i64,
    #[serde(default)]
    pub view_count: i64,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_source_site")]
    pub source_site: String,
    #[serde(default)]
    pub quick_music_formats: Vec<FormatOption>,
    #[serde(default)]
    pub quick_video_formats: Vec<FormatOption>,
    #[serde(default)]
    pub all_formats: Vec<FormatOption>,
    #[serde(default)]
    pub subtitles: Vec<SubtitleOption>,
    #[serde(default)]
    pub direct_play_url: Option<String>,
    #[serde(default)]
    pub direct_audio_url: Option<String>,
    #[serde(default)]
    pub is_playlist: bool,
    #[serde(default)]
    pub playlist_entries: Vec<MediaItem>,
    // Native-extractor fields (EXTRACTOR-RE.md §1.1 VideoInfo model,
    // §2.1, §2.3).
    #[serde(default)]
    pub extractor_type: String,
    #[serde(default)]
    pub visitor_data: String,
    #[serde(default)]
    pub signature_timestamp: Option<i64>,
    #[serde(default)]
    pub server_abr_streaming_url: String,
    #[serde(default)]
    pub dash_manifest_url: String,
    #[serde(default)]
    pub hls_manifest_url: String,
    // SABR ustreamer config (Wave K4c, §2.3): playerConfig
    // .mediaCommonConfig.mediaUstreamerRequestConfig
    // .videoPlaybackUstreamerConfig, the base64 proto the UMP request
    // helper decodes into its request body.
    #[serde(default)]
    pub sabr_ustreamer_config: String,
}

impl ExtractedMediaInfo {
    pub fn new(url: impl Into<String>, title: impl Into<String>) -> Self {
        ExtractedMediaInfo {
            url: url.into(),
            title: title.into(),
            ..ExtractedMediaInfo::default()
        }
    }
}

impl Default for ExtractedMediaInfo {
    fn default() -> Self {
        ExtractedMediaInfo {
            url: String::new(),
            title: String::new(),
            channel_name: String::new(),
            channel_url: String::new(),
            thumbnail_url: String::new(),
            duration_sec: 0,
            view_count: 0,
            description: String::new(),
            source_site: default_source_site(),
            quick_music_formats: Vec::new(),
            quick_video_formats: Vec::new(),
            all_formats: Vec::new(),
            subtitles: Vec::new(),
            direct_play_url: None,
            direct_audio_url: None,
            is_playlist: false,
            playlist_entries: Vec::new(),
            extractor_type: String::new(),
            visitor_data: String::new(),
            signature_timestamp: None,
            server_abr_streaming_url: String::new(),
            dash_manifest_url: String::new(),
            hls_manifest_url: String::new(),
            sabr_ustreamer_config: String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kotlin_defaults_are_mirrored() {
        let info = ExtractedMediaInfo::new("https://example.com/watch", "Title");
        assert_eq!("YouTube", info.source_site);
        assert_eq!(0, info.duration_sec);
        assert!(info.all_formats.is_empty());
        assert_eq!(None, info.signature_timestamp);
        assert!(!info.is_playlist);

        let format = FormatOption::new("18", "360p", MediaKind::Video, "mp4");
        // Kotlin: ytDlpSelector defaults to the formatId itself.
        assert_eq!("18", format.yt_dlp_selector);
        assert_eq!(-1, format.expire_time_epoch_sec);
        assert_eq!(None, format.download_url);
        assert!(format.headers.is_empty());

        let item = MediaItem::new("id", "t", "https://example.com");
        assert_eq!("YouTube", item.source_site);
    }

    #[test]
    fn serde_uses_camel_case_field_names() {
        let info = ExtractedMediaInfo::new("https://example.com/watch", "Title");
        let json = serde_json::to_string(&info).expect("serialise");
        assert!(json.contains("\"sourceSite\":\"YouTube\""), "{json}");
        assert!(json.contains("\"quickVideoFormats\":[]"), "{json}");
        assert!(json.contains("\"serverAbrStreamingUrl\":\"\""), "{json}");

        let back: ExtractedMediaInfo = serde_json::from_str(&json).expect("deserialise");
        assert_eq!(info, back);

        // Minimal JSON (required fields only) fills the Kotlin defaults.
        let minimal: ExtractedMediaInfo =
            serde_json::from_str(r#"{"url":"u","title":"t"}"#).expect("deserialise minimal");
        assert_eq!("YouTube", minimal.source_site);
    }
}
