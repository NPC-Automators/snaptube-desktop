//! Media-file probing via `ffmpeg -i`, ported from
//! `probeMediaFile` in the Kotlin `YtDlpService.kt`.
//!
//! The Kotlin original shelled out to `ffprobe -show_format
//! -show_streams` and read JSON; the rewrite deliberately has **no
//! ffprobe dependency** (contract Addendum): it runs the already
//! located `ffmpeg` binary with `-i <file>` and parses the human
//! readable report ffmpeg prints to **stderr**. `ffmpeg -i` without an
//! output target exits non-zero by design — that is not an error here;
//! the report on stderr is the result.
//!
//! [`parse_ffmpeg_info`] is the pure parser: it turns that stderr text
//! into a [`MediaProbeInfo`] (from `snaptube_core::ui_model`, field for
//! field the Kotlin data class). ffmpeg reports more than the Kotlin
//! type carries — frame rate and audio channel layout are parsed too
//! (see the internal stream parsers) and currently only width/height
//! survive, folded into the `resolution` string exactly as Kotlin
//! built it (`"<w>x<h>"`, or `"Audio only"`).
//!
//! [`probe_file`] is the async runner: argv array only, never a shell.
//! It fills in the two fields stderr cannot know — the file path as
//! given and the on-disk size — after parsing.

use std::path::Path;

use snaptube_core::ui_model::MediaProbeInfo;

use crate::error::{EngineError, EngineResult};
use crate::toolchain::ToolPaths;

/// Placeholder used for a missing sample rate, as in the Kotlin probe.
const NO_SAMPLE_RATE: &str = "—";
/// Codec placeholder used when a stream kind is absent, as in Kotlin.
const NO_CODEC: &str = "none";
/// Resolution placeholder for files without a video stream, as in Kotlin.
const AUDIO_ONLY: &str = "Audio only";

/// Parse the stderr report of `ffmpeg -i <file>` into a
/// [`MediaProbeInfo`].
///
/// Pure: no I/O, no process. Anything missing or unparsable degrades to
/// the same defaults the Kotlin probe used (`"none"` codecs,
/// `"Audio only"` resolution, `"—"` sample rate, zeroes elsewhere)
/// rather than failing. `size_bytes` is always `0` here — the parser
/// cannot know it; [`probe_file`] fills it in. `file_path` is taken
/// from ffmpeg's `Input #0, ..., from '<path>':` line when present.
pub fn parse_ffmpeg_info(stderr: &str) -> MediaProbeInfo {
    let mut info = MediaProbeInfo {
        file_path: String::new(),
        container: String::new(),
        duration_sec: 0,
        size_bytes: 0,
        video_codec: NO_CODEC.to_string(),
        resolution: AUDIO_ONLY.to_string(),
        audio_codec: NO_CODEC.to_string(),
        sample_rate: NO_SAMPLE_RATE.to_string(),
        bitrate_kbps: 0,
    };

    let mut video: Option<VideoStream> = None;
    let mut audio: Option<AudioStream> = None;

    for line in stderr.lines() {
        let line = line.trim();
        if info.file_path.is_empty() {
            if let Some((container, path)) = parse_input_line(line) {
                info.container = container;
                info.file_path = path;
                continue;
            }
        }
        if line.starts_with("Duration:") {
            let (duration, bitrate) = parse_duration_line(line);
            if let Some(duration) = duration {
                // Kotlin truncated the fractional seconds (`toLong()`).
                info.duration_sec = duration as i64;
            }
            if let Some(bitrate) = bitrate {
                info.bitrate_kbps = bitrate;
            }
            continue;
        }
        if line.contains(": Video:") {
            if let Some(stream) = parse_video_stream(line) {
                // Prefer a real video stream over an attached picture
                // (album art in an MP3 reports as Video + attached pic).
                let replace = match &video {
                    None => true,
                    Some(current) => current.attached_pic && !stream.attached_pic,
                };
                if replace {
                    video = Some(stream);
                }
            }
            continue;
        }
        if line.contains(": Audio:") && audio.is_none() {
            audio = parse_audio_stream(line);
        }
    }

    if let Some(video) = video {
        info.video_codec = video.codec;
        if let (Some(width), Some(height)) = (video.width, video.height) {
            if width > 0 && height > 0 {
                info.resolution = format!("{width}x{height}");
            }
        }
    }
    if let Some(audio) = audio {
        info.audio_codec = audio.codec;
        if let Some(rate) = audio.sample_rate_hz {
            info.sample_rate = format!("{rate} Hz");
        }
    }

    info
}

/// Probe `path` with the located `ffmpeg` binary (`ffmpeg -i <path>`,
/// argv array, report parsed from stderr).
///
/// Fails with [`EngineError::ToolMissing`] when no ffmpeg was located,
/// [`EngineError::NotFound`] when `path` does not exist,
/// [`EngineError::Io`] when the process cannot be spawned, and
/// [`EngineError::Process`] when ffmpeg's output contains no input
/// report at all (unreadable or non-media file). ffmpeg's non-zero
/// exit status for a bare `-i` is expected and ignored.
pub async fn probe_file(tools: &ToolPaths, path: &Path) -> EngineResult<MediaProbeInfo> {
    let ffmpeg = tools
        .ffmpeg
        .as_ref()
        .ok_or_else(|| EngineError::ToolMissing("ffmpeg".to_string()))?;

    let metadata = match tokio::fs::metadata(path).await {
        Ok(metadata) => metadata,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(EngineError::NotFound(path.to_string_lossy().into_owned()));
        }
        Err(err) => return Err(EngineError::Io(err)),
    };

    let output = tokio::process::Command::new(ffmpeg)
        .arg("-i")
        .arg(path)
        .output()
        .await?;

    let stderr = String::from_utf8_lossy(&output.stderr);
    if !stderr.contains("Input #") {
        return Err(EngineError::Process {
            tool: "ffmpeg".to_string(),
            stderr: stderr.trim().to_string(),
        });
    }

    let mut info = parse_ffmpeg_info(&stderr);
    info.file_path = path.to_string_lossy().into_owned();
    info.size_bytes = metadata.len();
    Ok(info)
}

// ---------------------------------------------------------------------------
// Internal parsers
// ---------------------------------------------------------------------------

/// The pieces of one `Stream ...: Video: ...` line.
struct VideoStream {
    codec: String,
    width: Option<u32>,
    height: Option<u32>,
    /// Parsed because ffmpeg reports it and callers/tests rely on the
    /// parse being correct; `MediaProbeInfo` has no fps field, so it
    /// does not survive into the result.
    #[allow(dead_code)]
    fps: Option<f64>,
    attached_pic: bool,
}

/// The pieces of one `Stream ...: Audio: ...` line.
struct AudioStream {
    codec: String,
    sample_rate_hz: Option<u32>,
    /// Parsed alongside the sample rate; `MediaProbeInfo` has no
    /// channels field, so it does not survive into the result.
    #[allow(dead_code)]
    channels: Option<u32>,
}

/// Parse `Input #0, mov,mp4,m4a, from '/path/to/file.mp4':` into
/// `(container, file_path)`. The container is the comma-separated
/// format list exactly as ffmpeg prints it.
fn parse_input_line(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix("Input #")?;
    // Skip the input index up to the first comma.
    let (_, rest) = rest.split_once(',')?;
    let (container, rest) = rest.split_once(", from ")?;
    let quoted = rest.trim().strip_suffix(':')?;
    let path = quoted
        .strip_prefix('\'')
        .and_then(|p| p.strip_suffix('\''))
        .unwrap_or(quoted);
    Some((container.trim().to_string(), path.to_string()))
}

/// Parse a `Duration: HH:MM:SS.xx, start: ..., bitrate: N kb/s` line
/// into `(duration_secs, bitrate_kbps)`. `Duration: N/A` yields
/// `(None, None)`.
fn parse_duration_line(line: &str) -> (Option<f64>, Option<u32>) {
    let mut duration = None;
    let mut bitrate = None;
    for part in line.split(',') {
        let part = part.trim();
        if let Some(value) = part.strip_prefix("Duration:") {
            duration = parse_hms(value.trim());
        } else if let Some(value) = part.strip_prefix("bitrate:") {
            bitrate = value
                .trim()
                .trim_end_matches("kb/s")
                .trim()
                .parse::<u32>()
                .ok();
        }
    }
    (duration, bitrate)
}

/// Parse an `HH:MM:SS.xx` timestamp into total seconds.
fn parse_hms(text: &str) -> Option<f64> {
    let mut parts = text.split(':');
    let hours: f64 = parts.next()?.parse().ok()?;
    let minutes: f64 = parts.next()?.parse().ok()?;
    let seconds: f64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(hours * 3600.0 + minutes * 60.0 + seconds)
}

/// First token of a stream description: the codec name, i.e. the text
/// after `Video:` / `Audio:` up to the first space, comma or `(`.
fn codec_name(after_kind: &str) -> String {
    after_kind
        .trim()
        .split(|c: char| c == ' ' || c == ',' || c == '(')
        .next()
        .unwrap_or_default()
        .to_string()
}

/// Parse one `Stream ...: Video: ...` line.
///
/// Shape: `Stream #0:0[0x1](und): Video: h264 (High) (avc1 / ...),
/// yuv420p(progressive), 1920x1080 [SAR 1:1 DAR 16:9], 2398 kb/s,
/// 30 fps, 30 tbr, 15360 tbn (default)`
fn parse_video_stream(line: &str) -> Option<VideoStream> {
    let after = line.split(": Video:").nth(1)?;
    let codec = codec_name(after);
    if codec.is_empty() {
        return None;
    }

    let mut width = None;
    let mut height = None;
    let mut fps = None;
    for token in after.split(|c: char| c == ',' || c == ' ') {
        let token = token.trim_matches(|c: char| c == '[' || c == ']');
        if width.is_none() {
            if let Some((w, h)) = parse_dimensions(token) {
                width = Some(w);
                height = Some(h);
            }
        }
    }
    // fps is printed as `<value> fps`; scan the comma fields for it.
    for field in after.split(',') {
        let field = field.trim();
        if let Some(value) = field.strip_suffix("fps") {
            fps = value.trim().parse::<f64>().ok().or(fps);
        }
    }

    Some(VideoStream {
        codec,
        width,
        height,
        fps,
        attached_pic: after.contains("attached pic"),
    })
}

/// Parse a `1920x1080`-shaped token into `(width, height)`.
/// Rejects codec tags such as `0x31637661` (the `x` there is part of a
/// hex literal, and the sides do not parse as plain dimensions with a
/// plausible height) by requiring both sides to be non-zero numbers
/// and the token to contain nothing else.
fn parse_dimensions(token: &str) -> Option<(u32, u32)> {
    let (w, h) = token.split_once('x')?;
    if w.is_empty() || h.is_empty() {
        return None;
    }
    if !w.bytes().all(|b| b.is_ascii_digit()) || !h.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let width: u32 = w.parse().ok()?;
    let height: u32 = h.parse().ok()?;
    if width == 0 || height == 0 {
        return None;
    }
    Some((width, height))
}

/// Parse one `Stream ...: Audio: ...` line.
///
/// Shape: `Stream #0:1[0x2](und): Audio: aac (LC) (mp4a / ...),
/// 48000 Hz, stereo, fltp, 128 kb/s (default)` — newer ffmpeg builds
/// may print the layout as e.g. `5.1(side)` or append an explicit
/// channel count.
fn parse_audio_stream(line: &str) -> Option<AudioStream> {
    let after = line.split(": Audio:").nth(1)?;
    let codec = codec_name(after);
    if codec.is_empty() {
        return None;
    }

    let mut sample_rate_hz = None;
    let mut channels = None;
    for field in after.split(',') {
        let field = field.trim();
        if let Some(value) = field.strip_suffix("Hz") {
            sample_rate_hz = value.trim().parse::<u32>().ok().or(sample_rate_hz);
            continue;
        }
        if channels.is_none() {
            channels = channel_count(field);
        }
    }

    Some(AudioStream {
        codec,
        sample_rate_hz,
        channels,
    })
}

/// Channel count for an ffmpeg channel-layout token: `mono` → 1,
/// `stereo` → 2, `2.1` → 3, `5.1` / `5.1(side)` → 6, `7.1` → 8.
/// Returns `None` for anything that is not a layout token.
fn channel_count(field: &str) -> Option<u32> {
    let layout = field
        .trim()
        .trim_end_matches("(default)")
        .trim()
        .split('(')
        .next()?
        .trim();
    match layout {
        "mono" => Some(1),
        "stereo" => Some(2),
        "2.1" => Some(3),
        "quad" => Some(4),
        "5.0" | "5.0(side)" => Some(5),
        "5.1" => Some(6),
        "6.1" => Some(7),
        "7.1" => Some(8),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Realistic `ffmpeg -i` stderr for an MP4 (h264 + AAC), as printed
    /// by ffmpeg 7.x on Linux.
    const MP4_FIXTURE: &str = "\
ffmpeg version 7.1.1 Copyright (c) 2000-2025 the FFmpeg developers
  built with gcc 14 (Debian 14.2.0-19)
Input #0, mov,mp4,m4a,3gp,3g2,mj2, from '/home/user/Downloads/Sample Video.mp4':
  Metadata:
    major_brand     : isom
    minor_version   : 512
    compatible_brands: isomiso2avc1mp41
    encoder         : Lavf61.7.100
  Duration: 00:03:32.48, start: 0.000000, bitrate: 2543 kb/s
  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(progressive), 1920x1080 [SAR 1:1 DAR 16:9], 2398 kb/s, 30 fps, 30 tbr, 15360 tbn (default)
    Metadata:
      handler_name    : VideoHandler
  Stream #0:1[0x2](und): Audio: aac (LC) (mp4a / 0x6134706D), 48000 Hz, stereo, fltp, 128 kb/s (default)
    Metadata:
      handler_name    : SoundHandler
At least one output file must be specified
";

    /// Realistic `ffmpeg -i` stderr for a WebM (vp9 + opus, 5.1).
    const WEBM_FIXTURE: &str = "\
Input #0, matroska,webm, from 'clip.webm':
  Metadata:
    encoder         : Lavf61.7.100
  Duration: 00:00:16.04, start: 0.000000, bitrate: 812 kb/s
  Stream #0:0: Video: vp9 (Profile 0), yuv420p(tv, progressive), 1280x720, SAR 1:1 DAR 16:9, 29.97 fps, 29.97 tbr, 1k tbn (default)
  Stream #0:1(eng): Audio: opus, 48000 Hz, 5.1, fltp (default)
";

    /// Realistic `ffmpeg -i` stderr for an audio-only MP3.
    const MP3_FIXTURE: &str = "\
Input #0, mp3, from '/music/song.mp3':
  Metadata:
    title           : A Song
    artist          : An Artist
  Duration: 00:04:05.12, start: 0.025057, bitrate: 192 kb/s
  Stream #0:0: Audio: mp3 (mp3float), 44100 Hz, stereo, fltp, 192 kb/s
At least one output file must be specified
";

    #[test]
    fn parses_mp4_fixture() {
        let info = parse_ffmpeg_info(MP4_FIXTURE);
        assert_eq!(info.file_path, "/home/user/Downloads/Sample Video.mp4");
        assert_eq!(info.container, "mov,mp4,m4a,3gp,3g2,mj2");
        assert_eq!(info.duration_sec, 212);
        assert_eq!(info.size_bytes, 0);
        assert_eq!(info.video_codec, "h264");
        assert_eq!(info.resolution, "1920x1080");
        assert_eq!(info.audio_codec, "aac");
        assert_eq!(info.sample_rate, "48000 Hz");
        assert_eq!(info.bitrate_kbps, 2543);
    }

    #[test]
    fn parses_webm_fixture() {
        let info = parse_ffmpeg_info(WEBM_FIXTURE);
        assert_eq!(info.file_path, "clip.webm");
        assert_eq!(info.container, "matroska,webm");
        assert_eq!(info.duration_sec, 16);
        assert_eq!(info.video_codec, "vp9");
        assert_eq!(info.resolution, "1280x720");
        assert_eq!(info.audio_codec, "opus");
        assert_eq!(info.sample_rate, "48000 Hz");
        assert_eq!(info.bitrate_kbps, 812);
    }

    #[test]
    fn audio_only_fixture_uses_kotlin_defaults_for_video() {
        let info = parse_ffmpeg_info(MP3_FIXTURE);
        assert_eq!(info.container, "mp3");
        assert_eq!(info.duration_sec, 245);
        assert_eq!(info.video_codec, "none");
        assert_eq!(info.resolution, "Audio only");
        assert_eq!(info.audio_codec, "mp3");
        assert_eq!(info.sample_rate, "44100 Hz");
        assert_eq!(info.bitrate_kbps, 192);
    }

    #[test]
    fn video_stream_parse_extracts_codec_dimensions_and_fps() {
        let stream = parse_video_stream(
            "  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), \
             yuv420p(progressive), 1920x1080 [SAR 1:1 DAR 16:9], 2398 kb/s, \
             30 fps, 30 tbr, 15360 tbn (default)",
        )
        .expect("video stream should parse");
        assert_eq!(stream.codec, "h264");
        assert_eq!(stream.width, Some(1920));
        assert_eq!(stream.height, Some(1080));
        assert_eq!(stream.fps, Some(30.0));
        assert!(!stream.attached_pic);
    }

    #[test]
    fn audio_stream_parse_extracts_codec_rate_and_channels() {
        let stereo = parse_audio_stream(
            "  Stream #0:1[0x2](und): Audio: aac (LC) (mp4a / 0x6134706D), \
             48000 Hz, stereo, fltp, 128 kb/s (default)",
        )
        .expect("audio stream should parse");
        assert_eq!(stereo.codec, "aac");
        assert_eq!(stereo.sample_rate_hz, Some(48000));
        assert_eq!(stereo.channels, Some(2));

        let surround =
            parse_audio_stream("  Stream #0:1(eng): Audio: opus, 48000 Hz, 5.1, fltp (default)")
                .expect("audio stream should parse");
        assert_eq!(surround.codec, "opus");
        assert_eq!(surround.channels, Some(6));

        let mono = parse_audio_stream(
            "  Stream #0:0: Audio: mp3 (mp3float), 22050 Hz, mono, fltp, 64 kb/s",
        )
        .expect("audio stream should parse");
        assert_eq!(mono.sample_rate_hz, Some(22050));
        assert_eq!(mono.channels, Some(1));
    }

    #[test]
    fn attached_pic_does_not_shadow_real_video_stream() {
        // Attached-pic stream listed after the real video stream.
        let text = "\
Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'v.mp4':
  Duration: 00:01:00.00, start: 0.000000, bitrate: 1000 kb/s
  Stream #0:0: Video: h264 (High), yuv420p, 640x360, 500 kb/s, 25 fps, 25 tbr, 12800 tbn
  Stream #0:1: Video: mjpeg (Baseline), yuvj420p, 200x200 [SAR 1:1 DAR 1:1], 90k tbr, 90k tbn (attached pic)
  Stream #0:2: Audio: aac (LC), 44100 Hz, stereo, fltp, 96 kb/s
";
        let info = parse_ffmpeg_info(text);
        assert_eq!(info.video_codec, "h264");
        assert_eq!(info.resolution, "640x360");
    }

    #[test]
    fn duration_line_variants() {
        assert_eq!(
            parse_duration_line("Duration: 01:02:03.50, start: 0.000000, bitrate: 2543 kb/s"),
            (Some(3723.5), Some(2543))
        );
        assert_eq!(
            parse_duration_line("Duration: N/A, bitrate: N/A"),
            (None, None)
        );
        assert_eq!(
            parse_duration_line("Duration: 00:00:16.04, start: 0.000000, bitrate: 812 kb/s"),
            (Some(16.04), Some(812))
        );
    }

    #[test]
    fn parse_hms_rejects_bad_shapes() {
        assert_eq!(parse_hms("00:03:32.48"), Some(212.48));
        assert_eq!(parse_hms("N/A"), None);
        assert_eq!(parse_hms("03:32"), None);
        assert_eq!(parse_hms(""), None);
    }

    #[test]
    fn parse_dimensions_rejects_non_dimensions() {
        assert_eq!(parse_dimensions("1920x1080"), Some((1920, 1080)));
        assert_eq!(parse_dimensions("0x31637661"), None);
        assert_eq!(parse_dimensions("x1080"), None);
        assert_eq!(parse_dimensions("1920x"), None);
        assert_eq!(parse_dimensions("0x0"), None);
    }

    #[test]
    fn channel_count_layouts() {
        assert_eq!(channel_count("mono"), Some(1));
        assert_eq!(channel_count("stereo"), Some(2));
        assert_eq!(channel_count("5.1"), Some(6));
        assert_eq!(channel_count("5.1(side)"), Some(6));
        assert_eq!(channel_count("7.1"), Some(8));
        assert_eq!(channel_count("fltp"), None);
        assert_eq!(channel_count("128 kb/s (default)"), None);
    }

    #[test]
    fn garbage_input_yields_defaults() {
        let info = parse_ffmpeg_info("not ffmpeg output\nnothing useful here\n");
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
    fn empty_input_yields_defaults() {
        let info = parse_ffmpeg_info("");
        assert_eq!(info.video_codec, "none");
        assert_eq!(info.audio_codec, "none");
        assert_eq!(info.duration_sec, 0);
    }

    #[tokio::test]
    async fn probe_file_without_ffmpeg_is_tool_missing() {
        let tools = ToolPaths::default();
        let err = probe_file(&tools, Path::new("/nonexistent/file.mp4"))
            .await
            .expect_err("missing ffmpeg must fail");
        assert!(matches!(err, EngineError::ToolMissing(tool) if tool == "ffmpeg"));
    }
}
