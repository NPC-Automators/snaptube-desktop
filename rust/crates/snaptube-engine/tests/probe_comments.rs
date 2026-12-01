//! Integration tests for the engine's two pure text parsers, using
//! ONLY the public engine API:
//!
//! * [`snaptube_engine::probe::parse_ffmpeg_info`] — parses the
//!   stderr report of `ffmpeg -i <file>` into a
//!   `snaptube_core::ui_model::MediaProbeInfo`.
//! * [`snaptube_engine::comments::parse_comments_json`] — parses the
//!   `comments` array of a yt-dlp `-J` document into
//!   `snaptube_core::ui_model::VideoComment`s.
//!
//! Both parsers are infallible by contract: empty or invalid input
//! degrades to defaults / an empty vec rather than an error.

use snaptube_engine::comments::parse_comments_json;
use snaptube_engine::probe::parse_ffmpeg_info;

// ---------------------------------------------------------------------------
// parse_ffmpeg_info
// ---------------------------------------------------------------------------

/// Realistic `ffmpeg -i` stderr for an MP4 (h264 video + AAC audio),
/// as printed by ffmpeg 7.x on Linux.
const FFMPEG_MP4_STDERR: &str = "\
ffmpeg version 7.1.1 Copyright (c) 2000-2025 the FFmpeg developers
  built with gcc 14 (Debian 14.2.0-19)
Input #0, mov,mp4,m4a,3gp,3g2,mj2, from '/home/user/Downloads/Integration Sample.mp4':
  Metadata:
    major_brand     : isom
    minor_version   : 512
    compatible_brands: isomiso2avc1mp41
    encoder         : Lavf61.7.100
  Duration: 00:07:41.60, start: 0.000000, bitrate: 1950 kb/s
  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(progressive), 1280x720 [SAR 1:1 DAR 16:9], 1800 kb/s, 25 fps, 25 tbr, 12800 tbn (default)
    Metadata:
      handler_name    : VideoHandler
  Stream #0:1[0x2](und): Audio: aac (LC) (mp4a / 0x6134706D), 44100 Hz, stereo, fltp, 128 kb/s (default)
    Metadata:
      handler_name    : SoundHandler
At least one output file must be specified
";

#[test]
fn ffmpeg_info_parses_duration_and_bitrate() {
    let info = parse_ffmpeg_info(FFMPEG_MP4_STDERR);
    // 00:07:41.60 truncates to whole seconds, as the Kotlin probe did.
    assert_eq!(info.duration_sec, 461);
    assert_eq!(info.bitrate_kbps, 1950);
}

#[test]
fn ffmpeg_info_parses_container_and_file_path() {
    let info = parse_ffmpeg_info(FFMPEG_MP4_STDERR);
    assert_eq!(info.container, "mov,mp4,m4a,3gp,3g2,mj2");
    assert_eq!(
        info.file_path,
        "/home/user/Downloads/Integration Sample.mp4"
    );
    // The pure parser cannot know the on-disk size; probe_file fills it.
    assert_eq!(info.size_bytes, 0);
}

#[test]
fn ffmpeg_info_parses_video_stream_fields() {
    let info = parse_ffmpeg_info(FFMPEG_MP4_STDERR);
    assert_eq!(info.video_codec, "h264");
    assert_eq!(info.resolution, "1280x720");
}

#[test]
fn ffmpeg_info_parses_audio_stream_fields() {
    let info = parse_ffmpeg_info(FFMPEG_MP4_STDERR);
    assert_eq!(info.audio_codec, "aac");
    assert_eq!(info.sample_rate, "44100 Hz");
}

#[test]
fn ffmpeg_info_audio_only_file_uses_video_defaults() {
    let stderr = "\
Input #0, mp3, from '/music/track.mp3':
  Duration: 00:03:15.00, start: 0.025057, bitrate: 320 kb/s
  Stream #0:0: Audio: mp3 (mp3float), 48000 Hz, stereo, fltp, 320 kb/s
";
    let info = parse_ffmpeg_info(stderr);
    assert_eq!(info.duration_sec, 195);
    assert_eq!(info.bitrate_kbps, 320);
    assert_eq!(info.video_codec, "none");
    assert_eq!(info.resolution, "Audio only");
    assert_eq!(info.audio_codec, "mp3");
    assert_eq!(info.sample_rate, "48000 Hz");
}

#[test]
fn ffmpeg_info_empty_input_yields_defaults() {
    let info = parse_ffmpeg_info("");
    assert_eq!(info.file_path, "");
    assert_eq!(info.container, "");
    assert_eq!(info.duration_sec, 0);
    assert_eq!(info.size_bytes, 0);
    assert_eq!(info.video_codec, "none");
    assert_eq!(info.resolution, "Audio only");
    assert_eq!(info.audio_codec, "none");
    assert_eq!(info.sample_rate, "—");
    assert_eq!(info.bitrate_kbps, 0);
}

#[test]
fn ffmpeg_info_garbage_input_yields_defaults() {
    let info = parse_ffmpeg_info("not ffmpeg output\njust some noise\nDuration: N/A\n");
    assert_eq!(info.duration_sec, 0);
    assert_eq!(info.bitrate_kbps, 0);
    assert_eq!(info.video_codec, "none");
    assert_eq!(info.audio_codec, "none");
    assert_eq!(info.resolution, "Audio only");
}

// ---------------------------------------------------------------------------
// parse_comments_json
// ---------------------------------------------------------------------------

/// yt-dlp `-J` document whose `comments` array holds two comments,
/// with the extra fields yt-dlp emits (`id`, `timestamp`, …).
const COMMENTS_JSON: &str = r#"{
  "id": "dQw4w9WgXcQ",
  "title": "Some video",
  "comments": [
    {
      "id": "Ugx100",
      "author": "@alice",
      "author_id": "UCalice",
      "text": "Great track!",
      "timestamp": 1735689600,
      "time_text": "2 days ago",
      "like_count": 42,
      "is_favorited": true
    },
    {
      "id": "Ugx200",
      "author": "@bob",
      "author_id": "UCbob",
      "text": "Clean desktop build",
      "timestamp": 1735776000,
      "time_text": "1 hour ago",
      "like_count": 7,
      "is_favorited": false
    }
  ]
}"#;

#[test]
fn comments_json_parses_two_comments() {
    let comments = parse_comments_json(COMMENTS_JSON);
    assert_eq!(comments.len(), 2);
}

#[test]
fn comments_json_maps_author_text_likes_and_time() {
    let comments = parse_comments_json(COMMENTS_JSON);

    assert_eq!(comments[0].author, "@alice");
    assert_eq!(comments[0].text, "Great track!");
    assert_eq!(comments[0].likes_text, "42 likes");
    assert_eq!(comments[0].time_text, "2 days ago");

    assert_eq!(comments[1].author, "@bob");
    assert_eq!(comments[1].text, "Clean desktop build");
    assert_eq!(comments[1].likes_text, "7 likes");
    assert_eq!(comments[1].time_text, "1 hour ago");
}

#[test]
fn comments_json_zero_likes_render_as_empty_text() {
    let comments = parse_comments_json(
        r#"{"comments": [
            {"author": "@a", "text": "no likes yet", "like_count": 0}
        ]}"#,
    );
    assert_eq!(comments.len(), 1);
    assert_eq!(comments[0].author, "@a");
    assert_eq!(comments[0].text, "no likes yet");
    assert_eq!(comments[0].likes_text, "");
}

#[test]
fn comments_json_empty_input_yields_empty_vec() {
    assert!(parse_comments_json("").is_empty());
    assert!(parse_comments_json("   ").is_empty());
    assert!(parse_comments_json("{}").is_empty());
    assert!(parse_comments_json(r#"{"comments": []}"#).is_empty());
}

#[test]
fn comments_json_invalid_input_yields_empty_vec() {
    assert!(parse_comments_json("not json").is_empty());
    assert!(parse_comments_json("{").is_empty());
    assert!(parse_comments_json("[]").is_empty());
    assert!(parse_comments_json(r#"{"comments": null}"#).is_empty());
    assert!(parse_comments_json(r#"{"comments": "nope"}"#).is_empty());
    assert!(parse_comments_json(r#"{"comments": [42, null]}"#).is_empty());
}
