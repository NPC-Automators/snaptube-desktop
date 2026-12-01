//! Format quality ranking: sorting, best-audio / best-video selection and
//! merge candidates.
//!
//! Ports the ordering the Kotlin app applies when it builds its format
//! lists in `YtDlpService` (video choices sorted by height descending,
//! then fps descending; audio choices by bitrate descending) onto the
//! core [`MediaFormat`] type.
//!
//! Codec conventions follow yt-dlp: a format is audio-only when it has no
//! video codec (`vcodec == "none"` or empty) and video-only when it has no
//! audio codec (`acodec == "none"` or empty).

use std::cmp::Ordering;

use crate::model::MediaFormat;

/// True when a codec field means "no stream of this kind" (yt-dlp uses
/// the literal string `"none"`; missing values arrive as empty strings).
fn is_no_codec(codec: &str) -> bool {
    let codec = codec.trim();
    codec.is_empty() || codec.eq_ignore_ascii_case("none")
}

/// True when the format carries a video stream.
fn has_video(format: &MediaFormat) -> bool {
    !is_no_codec(&format.vcodec)
}

/// True when the format carries an audio stream.
fn has_audio(format: &MediaFormat) -> bool {
    !is_no_codec(&format.acodec)
}

/// True when the format is audio-only (audio stream, no video stream).
fn is_audio_only(format: &MediaFormat) -> bool {
    has_audio(format) && !has_video(format)
}

/// True when the format is video-only (video stream, no audio stream) and
/// therefore needs a separate audio format merged in to be playable.
fn is_video_only(format: &MediaFormat) -> bool {
    has_video(format) && !has_audio(format)
}

fn cmp_f64_desc(a: Option<f64>, b: Option<f64>) -> Ordering {
    b.unwrap_or(0.0)
        .partial_cmp(&a.unwrap_or(0.0))
        .unwrap_or(Ordering::Equal)
}

/// The canonical quality ordering: height descending, then fps
/// descending, then total bitrate (`tbr`) descending. Missing values
/// count as zero, so formats without a height/fps/bitrate sink to the
/// bottom of their group.
fn quality_cmp(a: &MediaFormat, b: &MediaFormat) -> Ordering {
    b.height
        .unwrap_or(0)
        .cmp(&a.height.unwrap_or(0))
        .then_with(|| cmp_f64_desc(a.fps, b.fps))
        .then_with(|| cmp_f64_desc(a.tbr, b.tbr))
}

/// Sort `formats` in place, best quality first: height descending,
/// fps descending, then total bitrate descending.
///
/// The sort is stable, so formats that tie on all three keys keep their
/// original relative order.
pub fn sort_formats(formats: &mut Vec<MediaFormat>) {
    formats.sort_by(quality_cmp);
}

/// Pick the best audio format: the audio-only format with the highest
/// audio bitrate (`abr`), breaking ties by total bitrate, then filesize.
///
/// When there is no audio-only format, falls back to the format carrying
/// audio with the highest `abr` (e.g. a muxed/progressive format), using
/// the same tie-breaks. Returns `None` when no format carries audio.
pub fn best_audio(formats: &[MediaFormat]) -> Option<&MediaFormat> {
    pick_best_audio(formats.iter().filter(|f| is_audio_only(f)))
        .or_else(|| pick_best_audio(formats.iter().filter(|f| has_audio(f))))
}

/// Audio ranking key: audio bitrate, then total bitrate, then filesize.
fn audio_rank(f: &MediaFormat) -> (f64, f64, u64) {
    (
        f.abr.unwrap_or(0.0),
        f.tbr.unwrap_or(0.0),
        f.filesize.unwrap_or(0),
    )
}

/// Highest-ranked candidate; strictly-greater replacement keeps the
/// first format on ties, matching Kotlin's `maxByOrNull` behaviour.
fn pick_best_audio<'a>(
    candidates: impl Iterator<Item = &'a MediaFormat>,
) -> Option<&'a MediaFormat> {
    candidates.fold(None, |best: Option<&'a MediaFormat>, f| match best {
        Some(b) if audio_rank(b) >= audio_rank(f) => Some(b),
        _ => Some(f),
    })
}

/// Pick the best video format at or below `max_height`: among formats
/// carrying video whose height does not exceed `max_height` (a missing
/// height counts as 0 and always qualifies), the winner under the
/// canonical quality ordering (height, fps, tbr — all descending).
///
/// Returns `None` when no format carries video within the height cap.
pub fn best_video(formats: &[MediaFormat], max_height: u32) -> Option<&MediaFormat> {
    // `quality_cmp` orders best-first, so a candidate wins only when it
    // compares strictly before the current best; ties keep the first.
    formats
        .iter()
        .filter(|f| has_video(f) && f.height.unwrap_or(0) <= max_height)
        .fold(None::<&MediaFormat>, |best, f| match best {
            Some(b) if quality_cmp(f, b) != Ordering::Less => Some(b),
            _ => Some(f),
        })
}

/// Return the formats that need an audio partner merged in: video-only
/// formats (a video stream but no audio stream), cloned and sorted best
/// quality first under the canonical ordering. These pair with
/// [`best_audio`], mirroring yt-dlp selectors such as
/// `"<format_id>+bestaudio"`.
pub fn merge_candidates(formats: &[MediaFormat]) -> Vec<MediaFormat> {
    let mut candidates: Vec<MediaFormat> =
        formats.iter().filter(|f| is_video_only(f)).cloned().collect();
    sort_formats(&mut candidates);
    candidates
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fmt(
        format_id: &str,
        height: Option<u32>,
        fps: Option<f64>,
        vcodec: &str,
        acodec: &str,
        tbr: Option<f64>,
        abr: Option<f64>,
    ) -> MediaFormat {
        MediaFormat {
            format_id: format_id.to_string(),
            ext: "mp4".to_string(),
            height,
            width: height.map(|h| h * 16 / 9),
            fps,
            vcodec: vcodec.to_string(),
            acodec: acodec.to_string(),
            filesize: None,
            tbr,
            abr,
            note: String::new(),
        }
    }

    fn video(
        format_id: &str,
        height: u32,
        fps: f64,
        tbr: f64,
    ) -> MediaFormat {
        fmt(
            format_id,
            Some(height),
            Some(fps),
            "avc1.640028",
            "mp4a.40.2",
            Some(tbr),
            None,
        )
    }

    fn video_only(format_id: &str, height: u32, fps: f64, tbr: f64) -> MediaFormat {
        fmt(
            format_id,
            Some(height),
            Some(fps),
            "avc1.640028",
            "none",
            Some(tbr),
            None,
        )
    }

    fn audio(format_id: &str, abr: f64) -> MediaFormat {
        fmt(
            format_id,
            None,
            None,
            "none",
            "mp4a.40.2",
            Some(abr),
            Some(abr),
        )
    }

    fn ids(formats: &[MediaFormat]) -> Vec<&str> {
        formats.iter().map(|f| f.format_id.as_str()).collect()
    }

    #[test]
    fn sort_orders_by_height_then_fps_then_tbr_desc() {
        let mut formats = vec![
            video("360p", 360, 30.0, 500.0),
            video("720p-low", 720, 30.0, 1200.0),
            video("1080p", 1080, 30.0, 2500.0),
            video("720p60", 720, 60.0, 1800.0),
            video("720p-high", 720, 30.0, 1500.0),
        ];
        sort_formats(&mut formats);
        assert_eq!(
            ids(&formats),
            vec!["1080p", "720p60", "720p-high", "720p-low", "360p"]
        );
    }

    #[test]
    fn sort_treats_missing_values_as_zero_and_is_stable() {
        let mut formats = vec![
            audio("audio-a", 128.0),
            video("360p", 360, 30.0, 500.0),
            audio("audio-b", 128.0),
            fmt("unknown", None, None, "avc1", "none", None, None),
        ];
        sort_formats(&mut formats);
        // 360p first (only real height); the height-less entries keep
        // their relative order, with tbr breaking audio ahead of the
        // bitrate-less entry.
        assert_eq!(ids(&formats), vec!["360p", "audio-a", "audio-b", "unknown"]);
    }

    #[test]
    fn sort_empty_and_single_are_noops() {
        let mut empty: Vec<MediaFormat> = Vec::new();
        sort_formats(&mut empty);
        assert!(empty.is_empty());

        let mut single = vec![video("720p", 720, 30.0, 1200.0)];
        sort_formats(&mut single);
        assert_eq!(ids(&single), vec!["720p"]);
    }

    #[test]
    fn best_audio_picks_highest_abr_audio_only() {
        let formats = vec![
            audio("a-low", 48.0),
            video("1080p", 1080, 30.0, 4000.0),
            audio("a-high", 160.0),
            audio("a-mid", 128.0),
        ];
        let best = best_audio(&formats).expect("an audio format exists");
        assert_eq!(best.format_id, "a-high");
    }

    #[test]
    fn best_audio_ignores_muxed_audio_when_audio_only_exists() {
        // The muxed format has a higher tbr, but audio-only formats win
        // as a class; ranking inside the class is by abr.
        let mut muxed = video("muxed", 720, 30.0, 2500.0);
        muxed.abr = Some(192.0);
        let formats = vec![muxed, audio("a-only", 128.0)];
        assert_eq!(best_audio(&formats).unwrap().format_id, "a-only");
    }

    #[test]
    fn best_audio_falls_back_to_formats_carrying_audio() {
        let formats = vec![
            video_only("v-only", 1080, 30.0, 3000.0),
            video("muxed", 360, 30.0, 600.0),
        ];
        assert_eq!(best_audio(&formats).unwrap().format_id, "muxed");
    }

    #[test]
    fn best_audio_none_without_audio() {
        let formats = vec![video_only("v-only", 720, 30.0, 1500.0)];
        assert!(best_audio(&formats).is_none());
        assert!(best_audio(&[]).is_none());
    }

    #[test]
    fn best_video_picks_highest_quality_within_cap() {
        let formats = vec![
            video("360p", 360, 30.0, 500.0),
            video("720p", 720, 30.0, 1500.0),
            video("1080p", 1080, 30.0, 3000.0),
            audio("a", 128.0),
        ];
        assert_eq!(best_video(&formats, 720).unwrap().format_id, "720p");
        assert_eq!(best_video(&formats, 1080).unwrap().format_id, "1080p");
        assert_eq!(best_video(&formats, 400).unwrap().format_id, "360p");
    }

    #[test]
    fn best_video_prefers_fps_then_tbr_at_same_height() {
        let formats = vec![
            video("720p30", 720, 30.0, 2000.0),
            video("720p60-low", 720, 60.0, 1500.0),
            video("720p60-high", 720, 60.0, 2200.0),
        ];
        assert_eq!(
            best_video(&formats, 720).unwrap().format_id,
            "720p60-high"
        );
    }

    #[test]
    fn best_video_includes_video_only_formats() {
        let formats = vec![
            video("muxed-360", 360, 30.0, 500.0),
            video_only("vonly-720", 720, 30.0, 1800.0),
        ];
        assert_eq!(
            best_video(&formats, 720).unwrap().format_id,
            "vonly-720"
        );
    }

    #[test]
    fn best_video_none_when_nothing_fits() {
        let formats = vec![video("1080p", 1080, 30.0, 3000.0), audio("a", 96.0)];
        assert!(best_video(&formats, 720).is_none());
        assert!(best_video(&[], 1080).is_none());
    }

    #[test]
    fn merge_candidates_returns_only_video_only_sorted_best_first() {
        let formats = vec![
            video_only("v-360", 360, 30.0, 400.0),
            video("muxed-720", 720, 30.0, 1500.0),
            audio("a-128", 128.0),
            video_only("v-1080", 1080, 30.0, 2800.0),
            video_only("v-720", 720, 30.0, 1600.0),
        ];
        let candidates = merge_candidates(&formats);
        assert_eq!(ids(&candidates), vec!["v-1080", "v-720", "v-360"]);
        // Input is borrowed, not consumed or reordered.
        assert_eq!(formats.len(), 5);
        assert_eq!(formats[0].format_id, "v-360");
    }

    #[test]
    fn merge_candidates_empty_when_no_video_only() {
        let formats = vec![video("muxed", 720, 30.0, 1500.0), audio("a", 128.0)];
        assert!(merge_candidates(&formats).is_empty());
        assert!(merge_candidates(&[]).is_empty());
    }

    #[test]
    fn empty_codec_strings_count_as_missing_streams() {
        let mut silent = video("empty-acodec", 480, 30.0, 800.0);
        silent.acodec = String::new();
        let mut blind = audio("empty-vcodec", 96.0);
        blind.vcodec = String::new();
        let formats = vec![silent, blind];
        assert_eq!(ids(&merge_candidates(&formats)), vec!["empty-acodec"]);
        assert_eq!(best_audio(&formats).unwrap().format_id, "empty-vcodec");
    }
}
