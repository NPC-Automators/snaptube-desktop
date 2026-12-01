//! Core data models shared across the workspace.
//!
//! Port of `model/MediaModels.kt`, reshaped to the binding contract in
//! `rust/CONTRACT.md`: the Kotlin `MediaItem` / `FormatOption` /
//! `ExtractedMediaInfo` / `DownloadTask` types map onto [`MediaItem`],
//! [`MediaFormat`], [`ExtractResult`] and [`DownloadJob`] here, with
//! yt-dlp-style field names (`duration_secs`, `format_id`, …) instead of
//! the UI-oriented Kotlin fields.
//!
//! All types crossing the Tauri boundary derive `Serialize` /
//! `Deserialize` and use `camelCase` field names; unit enums use
//! lowercase variant names, matching the contract.

use serde::{Deserialize, Serialize};

use crate::presets::PresetKind;
use crate::site::Platform;

/// What kind of media an item or result represents.
///
/// The Kotlin counterpart only distinguished `VIDEO` / `AUDIO`; the
/// contract extends it with playlist, channel and unknown entries as
/// produced by yt-dlp flat-playlist extraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Video,
    Audio,
    Playlist,
    Channel,
    Unknown,
}

impl Default for MediaKind {
    fn default() -> Self {
        Self::Unknown
    }
}

/// A single piece of media: a video, audio track, playlist or channel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaItem {
    pub id: String,
    pub url: String,
    pub title: String,
    pub platform: Platform,
    pub duration_secs: Option<f64>,
    pub thumbnail: Option<String>,
    pub uploader: Option<String>,
    pub kind: MediaKind,
    pub view_count: Option<u64>,
    pub is_live: bool,
}

/// One downloadable format of a [`MediaItem`], as reported by yt-dlp.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaFormat {
    pub format_id: String,
    pub ext: String,
    pub height: Option<u32>,
    pub width: Option<u32>,
    pub fps: Option<f64>,
    pub vcodec: String,
    pub acodec: String,
    pub filesize: Option<u64>,
    pub tbr: Option<f64>,
    pub abr: Option<f64>,
    pub note: String,
}

/// One available subtitle track for a [`MediaItem`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleTrack {
    pub lang: String,
    pub name: String,
    pub ext: String,
    pub url: String,
}

/// The full result of extracting a URL: the item itself, its formats
/// and subtitle tracks, and — for playlists / channels — its entries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractResult {
    pub item: MediaItem,
    pub formats: Vec<MediaFormat>,
    pub subtitles: Vec<SubtitleTrack>,
    pub entries: Vec<MediaItem>,
}

/// Lifecycle state of a [`DownloadJob`].
///
/// The Kotlin `DownloadStatus` had separate `EXTRACTING` /
/// `DOWNLOADING` / `PROCESSING` states; the contract collapses those
/// into `Running` and adds `Cancelled`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DownloadStatus {
    Queued,
    Running,
    Paused,
    Completed,
    Failed,
    Cancelled,
}

impl Default for DownloadStatus {
    fn default() -> Self {
        Self::Queued
    }
}

/// A queued or running download, persisted by `snaptube-db` and driven
/// by the engine's download manager.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadJob {
    pub id: String,
    pub url: String,
    pub title: String,
    pub platform: Platform,
    pub format_id: Option<String>,
    pub preset: PresetKind,
    pub output_path: String,
    pub status: DownloadStatus,
    pub progress: f64,
    pub speed_bps: Option<u64>,
    pub eta_secs: Option<u64>,
    pub filesize: Option<u64>,
    pub downloaded: u64,
    pub error: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_item() -> MediaItem {
        MediaItem {
            id: "abc123".to_string(),
            url: "https://www.youtube.com/watch?v=abc123".to_string(),
            title: "Sample Video".to_string(),
            platform: Platform::YouTube,
            duration_secs: Some(212.5),
            thumbnail: Some("https://i.ytimg.com/vi/abc123/hqdefault.jpg".to_string()),
            uploader: Some("Sample Channel".to_string()),
            kind: MediaKind::Video,
            view_count: Some(1_234_567),
            is_live: false,
        }
    }

    fn sample_job() -> DownloadJob {
        DownloadJob {
            id: "job-1".to_string(),
            url: "https://www.youtube.com/watch?v=abc123".to_string(),
            title: "Sample Video".to_string(),
            platform: Platform::YouTube,
            format_id: Some("22".to_string()),
            preset: PresetKind::High720,
            output_path: "/downloads/Sample Video.mp4".to_string(),
            status: DownloadStatus::Queued,
            progress: 0.0,
            speed_bps: None,
            eta_secs: None,
            filesize: None,
            downloaded: 0,
            error: None,
            created_at: 1_700_000_000,
            updated_at: 1_700_000_000,
        }
    }

    #[test]
    fn media_kind_serializes_lowercase() {
        assert_eq!(
            serde_json::to_string(&MediaKind::Video).unwrap(),
            "\"video\""
        );
        assert_eq!(
            serde_json::to_string(&MediaKind::Playlist).unwrap(),
            "\"playlist\""
        );
        assert_eq!(
            serde_json::to_string(&MediaKind::Channel).unwrap(),
            "\"channel\""
        );
        assert_eq!(
            serde_json::to_string(&MediaKind::Unknown).unwrap(),
            "\"unknown\""
        );
        let kind: MediaKind = serde_json::from_str("\"audio\"").unwrap();
        assert_eq!(kind, MediaKind::Audio);
    }

    #[test]
    fn media_kind_default_is_unknown() {
        assert_eq!(MediaKind::default(), MediaKind::Unknown);
    }

    #[test]
    fn download_status_serializes_lowercase() {
        let cases = [
            (DownloadStatus::Queued, "\"queued\""),
            (DownloadStatus::Running, "\"running\""),
            (DownloadStatus::Paused, "\"paused\""),
            (DownloadStatus::Completed, "\"completed\""),
            (DownloadStatus::Failed, "\"failed\""),
            (DownloadStatus::Cancelled, "\"cancelled\""),
        ];
        for (status, json) in cases {
            assert_eq!(serde_json::to_string(&status).unwrap(), json);
            let back: DownloadStatus = serde_json::from_str(json).unwrap();
            assert_eq!(back, status);
        }
    }

    #[test]
    fn download_status_default_is_queued() {
        assert_eq!(DownloadStatus::default(), DownloadStatus::Queued);
    }

    #[test]
    fn media_item_uses_camel_case_fields() {
        let json = serde_json::to_value(sample_item()).unwrap();
        assert_eq!(json["id"], "abc123");
        assert_eq!(json["url"], "https://www.youtube.com/watch?v=abc123");
        assert_eq!(json["title"], "Sample Video");
        assert_eq!(json["platform"], "youtube");
        assert_eq!(json["durationSecs"], 212.5);
        assert_eq!(
            json["thumbnail"],
            "https://i.ytimg.com/vi/abc123/hqdefault.jpg"
        );
        assert_eq!(json["uploader"], "Sample Channel");
        assert_eq!(json["kind"], "video");
        assert_eq!(json["viewCount"], 1_234_567);
        assert_eq!(json["isLive"], false);
    }

    #[test]
    fn media_item_round_trips() {
        let item = sample_item();
        let json = serde_json::to_string(&item).unwrap();
        let back: MediaItem = serde_json::from_str(&json).unwrap();
        assert_eq!(back, item);
    }

    #[test]
    fn media_item_optional_fields_serialize_as_null() {
        let item = MediaItem {
            duration_secs: None,
            thumbnail: None,
            uploader: None,
            view_count: None,
            ..sample_item()
        };
        let json = serde_json::to_value(&item).unwrap();
        assert!(json["durationSecs"].is_null());
        assert!(json["thumbnail"].is_null());
        assert!(json["uploader"].is_null());
        assert!(json["viewCount"].is_null());
        let back: MediaItem = serde_json::from_value(json).unwrap();
        assert_eq!(back, item);
    }

    #[test]
    fn media_format_uses_camel_case_fields_and_round_trips() {
        let format = MediaFormat {
            format_id: "137+140".to_string(),
            ext: "mp4".to_string(),
            height: Some(1080),
            width: Some(1920),
            fps: Some(30.0),
            vcodec: "avc1.640028".to_string(),
            acodec: "mp4a.40.2".to_string(),
            filesize: Some(52_428_800),
            tbr: Some(2500.0),
            abr: Some(128.0),
            note: "1080p".to_string(),
        };
        let json = serde_json::to_value(&format).unwrap();
        assert_eq!(json["formatId"], "137+140");
        assert_eq!(json["filesize"], 52_428_800);
        let back: MediaFormat = serde_json::from_value(json).unwrap();
        assert_eq!(back, format);
    }

    #[test]
    fn subtitle_track_round_trips() {
        let track = SubtitleTrack {
            lang: "en".to_string(),
            name: "English".to_string(),
            ext: "vtt".to_string(),
            url: "https://example.com/subs/en.vtt".to_string(),
        };
        let json = serde_json::to_string(&track).unwrap();
        let back: SubtitleTrack = serde_json::from_str(&json).unwrap();
        assert_eq!(back, track);
    }

    #[test]
    fn extract_result_round_trips() {
        let result = ExtractResult {
            item: sample_item(),
            formats: vec![MediaFormat {
                format_id: "22".to_string(),
                ext: "mp4".to_string(),
                height: Some(720),
                width: Some(1280),
                fps: Some(30.0),
                vcodec: "avc1".to_string(),
                acodec: "mp4a".to_string(),
                filesize: None,
                tbr: None,
                abr: None,
                note: String::new(),
            }],
            subtitles: vec![SubtitleTrack {
                lang: "bn".to_string(),
                name: "Bangla".to_string(),
                ext: "srt".to_string(),
                url: "https://example.com/subs/bn.srt".to_string(),
            }],
            entries: vec![sample_item()],
        };
        let json = serde_json::to_string(&result).unwrap();
        let back: ExtractResult = serde_json::from_str(&json).unwrap();
        assert_eq!(back, result);
    }

    #[test]
    fn download_job_uses_camel_case_fields() {
        let json = serde_json::to_value(sample_job()).unwrap();
        assert_eq!(json["formatId"], "22");
        assert_eq!(json["preset"], "high720");
        assert_eq!(json["outputPath"], "/downloads/Sample Video.mp4");
        assert_eq!(json["status"], "queued");
        assert_eq!(json["progress"], 0.0);
        assert!(json["speedBps"].is_null());
        assert!(json["etaSecs"].is_null());
        assert_eq!(json["downloaded"], 0);
        assert_eq!(json["createdAt"], 1_700_000_000);
        assert_eq!(json["updatedAt"], 1_700_000_000);
    }

    #[test]
    fn download_job_round_trips_with_progress_and_error() {
        let mut job = sample_job();
        job.status = DownloadStatus::Failed;
        job.progress = 42.5;
        job.speed_bps = Some(1_048_576);
        job.eta_secs = Some(30);
        job.filesize = Some(10_485_760);
        job.downloaded = 4_456_448;
        job.error = Some("network error".to_string());
        let json = serde_json::to_string(&job).unwrap();
        let back: DownloadJob = serde_json::from_str(&json).unwrap();
        assert_eq!(back, job);
    }
}
