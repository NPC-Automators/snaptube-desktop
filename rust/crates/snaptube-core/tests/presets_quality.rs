//! Integration tests for the preset + quality modules working together.
//!
//! Exercises the public `snaptube_core` API the way the engine and the
//! format picker consume it:
//! - `presets::format_selector` — the exact yt-dlp `-f` selector string
//!   for every preset (ported verbatim from the Kotlin quick formats in
//!   `YtDlpService` / `DownloadManager.resolveQuickPreset`),
//! - `quality::sort_formats` — the canonical quality ordering
//!   (height desc, fps desc, tbr desc) over a realistic yt-dlp format
//!   list,
//! - `quality::best_audio` / `quality::best_video` — picking the formats
//!   the preset height caps (360 / 720 / uncapped) would select.
//!
//! These tests live outside the modules on purpose: they only use the
//! crate's public surface, so a signature or selector drift in either
//! module fails here even if the per-module unit tests were updated.

use snaptube_core::model::MediaFormat;
use snaptube_core::presets::{format_selector, postprocessors, presets, PresetKind};
use snaptube_core::quality::{best_audio, best_video, merge_candidates, sort_formats};

// ---------------------------------------------------------------------------
// Format fixtures: a realistic, deliberately unsorted yt-dlp format list
// for one YouTube video (muxed, video-only and audio-only formats mixed).
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)] // positional fixture builder for tests
fn fmt(
    format_id: &str,
    ext: &str,
    height: Option<u32>,
    fps: Option<f64>,
    vcodec: &str,
    acodec: &str,
    tbr: Option<f64>,
    abr: Option<f64>,
) -> MediaFormat {
    MediaFormat {
        format_id: format_id.to_string(),
        ext: ext.to_string(),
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

/// Muxed (progressive) format: video + audio in one stream, like itag 18/22.
fn muxed(format_id: &str, height: u32, fps: f64, tbr: f64) -> MediaFormat {
    fmt(
        format_id,
        "mp4",
        Some(height),
        Some(fps),
        "avc1.64001f",
        "mp4a.40.2",
        Some(tbr),
        Some(96.0),
    )
}

/// Video-only format: needs a separate audio format merged in (itag 137…).
fn video_only(format_id: &str, height: u32, fps: f64, tbr: f64) -> MediaFormat {
    fmt(
        format_id,
        "mp4",
        Some(height),
        Some(fps),
        "avc1.640028",
        "none",
        Some(tbr),
        None,
    )
}

/// Audio-only format (itag 140 m4a, 251 opus, 139 low).
fn audio_only(format_id: &str, ext: &str, abr: f64) -> MediaFormat {
    fmt(
        format_id,
        ext,
        None,
        None,
        "none",
        if ext == "webm" { "opus" } else { "mp4a.40.2" },
        Some(abr),
        Some(abr),
    )
}

/// One video's formats in the scrambled order yt-dlp might report them.
fn realistic_formats() -> Vec<MediaFormat> {
    vec![
        audio_only("140", "m4a", 128.0),
        muxed("18", 360, 30.0, 500.0),
        video_only("137", 1080, 30.0, 2_500.0),
        video_only("136", 720, 30.0, 1_500.0),
        audio_only("251", "webm", 160.0),
        muxed("22", 720, 30.0, 2_000.0),
        audio_only("139", "m4a", 48.0),
        video_only("134", 360, 30.0, 400.0),
    ]
}

fn ids(formats: &[MediaFormat]) -> Vec<&str> {
    formats.iter().map(|f| f.format_id.as_str()).collect()
}

// ---------------------------------------------------------------------------
// format_selector: exact strings per preset
// ---------------------------------------------------------------------------

#[test]
fn format_selector_matches_kotlin_quick_formats_for_every_preset() {
    assert_eq!(
        format_selector(PresetKind::FastAudio, 192),
        "bestaudio[ext=m4a]/bestaudio"
    );
    assert_eq!(
        format_selector(PresetKind::ClassicMp3, 192),
        "bestaudio/best"
    );
    assert_eq!(
        format_selector(PresetKind::Fast360, 192),
        "bestvideo[height<=360][ext=mp4]+bestaudio[ext=m4a]/best[height<=360][ext=mp4]/best[height<=360]"
    );
    assert_eq!(
        format_selector(PresetKind::High720, 192),
        "bestvideo[height<=720][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=720]+bestaudio/best[height<=720]"
    );
    assert_eq!(
        format_selector(PresetKind::Best, 192),
        "bestvideo[ext=mp4]+bestaudio[ext=m4a]/bestvideo+bestaudio/best"
    );
}

#[test]
fn every_preset_has_a_distinct_nonempty_selector() {
    let all = presets();
    assert_eq!(all.len(), 5);
    let mut selectors: Vec<String> = all.iter().map(|p| format_selector(p.kind, 192)).collect();
    for selector in &selectors {
        assert!(!selector.is_empty());
        assert!(!selector.contains(char::is_whitespace));
    }
    selectors.sort();
    selectors.dedup();
    assert_eq!(selectors.len(), 5, "preset selectors must all differ");
}

#[test]
fn selector_does_not_depend_on_mp3_bitrate_for_any_preset() {
    // The bitrate only reaches the Classic MP3 conversion postprocessor;
    // no selector may change when the user changes their MP3 setting.
    for preset in presets() {
        assert_eq!(
            format_selector(preset.kind, 128),
            format_selector(preset.kind, 320),
            "selector for {:?} changed with the MP3 bitrate",
            preset.kind
        );
    }
    // …and the bitrate lands in the postprocessors instead.
    let pp = postprocessors(PresetKind::ClassicMp3, 256);
    assert!(pp.iter().any(|d| d == "ffmpeg:-b:a 256k"));
}

#[test]
fn audio_preset_selectors_never_request_video() {
    for kind in [PresetKind::FastAudio, PresetKind::ClassicMp3] {
        let selector = format_selector(kind, 192);
        assert!(selector.contains("bestaudio"), "{selector}");
        assert!(!selector.contains("bestvideo"), "{selector}");
        assert!(!selector.contains('+'), "{selector}");
    }
}

#[test]
fn video_preset_selectors_cap_height_except_best() {
    let fast = format_selector(PresetKind::Fast360, 192);
    assert!(fast.contains("[height<=360]"), "{fast}");
    assert!(!fast.contains("height<=720"), "{fast}");

    let high = format_selector(PresetKind::High720, 192);
    assert!(high.contains("[height<=720]"), "{high}");
    assert!(!high.contains("height<=360"), "{high}");

    // Best is the uncapped preset: no height filter anywhere.
    let best = format_selector(PresetKind::Best, 192);
    assert!(!best.contains("height<="), "{best}");

    // Every video preset merges a video stream with a separate audio
    // stream first, and falls back to a single `best` format last —
    // plain `/best` only for the uncapped Best preset; the capped
    // presets end in `/best[height<=…]`, exactly as the Kotlin
    // DownloadManager/YtDlpService selectors do.
    for selector in [&fast, &high, &best] {
        assert!(selector.contains("bestvideo"), "{selector}");
        assert!(selector.contains("+bestaudio"), "{selector}");
        assert!(
            selector.ends_with("/best") || selector.contains("/best[height<="),
            "{selector}"
        );
    }
    assert!(best.ends_with("/best"), "{best}");
}

#[test]
fn presets_are_listed_in_picker_order_with_labels() {
    let all = presets();
    let kinds: Vec<PresetKind> = all.iter().map(|p| p.kind).collect();
    assert_eq!(
        kinds,
        vec![
            PresetKind::FastAudio,
            PresetKind::ClassicMp3,
            PresetKind::Fast360,
            PresetKind::High720,
            PresetKind::Best,
        ]
    );
    for preset in &all {
        assert!(!preset.label.is_empty());
        assert!(!preset.description.is_empty());
    }
}

// ---------------------------------------------------------------------------
// sort_formats: canonical quality ordering
// ---------------------------------------------------------------------------

#[test]
fn sort_formats_orders_realistic_list_best_first() {
    let mut formats = realistic_formats();
    sort_formats(&mut formats);
    // Height desc first: 1080, then the two 720s by tbr desc (muxed 22
    // at 2000 ahead of video-only 136 at 1500), then the 360s by tbr
    // desc, then the height-less audio formats by tbr desc.
    assert_eq!(
        ids(&formats),
        vec!["137", "22", "136", "18", "134", "251", "140", "139"]
    );
}

#[test]
fn sort_formats_breaks_height_ties_by_fps_then_tbr() {
    let mut formats = vec![
        video_only("720p30-hi", 720, 30.0, 2_000.0),
        video_only("720p60-lo", 720, 60.0, 1_500.0),
        video_only("720p30-lo", 720, 30.0, 1_200.0),
        video_only("720p60-hi", 720, 60.0, 2_200.0),
        video_only("480p60", 480, 60.0, 9_999.0),
    ];
    sort_formats(&mut formats);
    // fps outranks tbr at equal height; a lower height never wins on
    // bitrate alone.
    assert_eq!(
        ids(&formats),
        vec!["720p60-hi", "720p60-lo", "720p30-hi", "720p30-lo", "480p60"]
    );
}

#[test]
fn sort_formats_is_lossless_idempotent_and_input_order_independent() {
    let mut formats = realistic_formats();
    let len = formats.len();
    sort_formats(&mut formats);
    assert_eq!(formats.len(), len);
    let sorted_ids = ids(&formats).to_vec();
    let mut sorted_again = formats.clone();
    sort_formats(&mut sorted_again);
    assert_eq!(
        ids(&sorted_again),
        sorted_ids,
        "sorting twice must not move anything"
    );

    // The same formats in reverse input order sort to the same output
    // (no ties on height/fps/tbr exist in this fixture).
    let mut reversed = realistic_formats();
    reversed.reverse();
    sort_formats(&mut reversed);
    assert_eq!(ids(&reversed), sorted_ids);
}

#[test]
fn sort_formats_keeps_input_order_for_full_ties() {
    let mut formats = vec![
        video_only("first", 720, 30.0, 1_500.0),
        video_only("second", 720, 30.0, 1_500.0),
        video_only("third", 720, 30.0, 1_500.0),
    ];
    sort_formats(&mut formats);
    assert_eq!(ids(&formats), vec!["first", "second", "third"]);
}

#[test]
fn sort_formats_handles_empty_and_single_inputs() {
    let mut empty: Vec<MediaFormat> = Vec::new();
    sort_formats(&mut empty);
    assert!(empty.is_empty());

    let mut single = vec![muxed("22", 720, 30.0, 2_000.0)];
    sort_formats(&mut single);
    assert_eq!(ids(&single), vec!["22"]);
}

// ---------------------------------------------------------------------------
// best_audio
// ---------------------------------------------------------------------------

#[test]
fn best_audio_picks_highest_abr_audio_only_format() {
    let formats = realistic_formats();
    let best = best_audio(&formats).expect("audio formats exist");
    assert_eq!(best.format_id, "251"); // opus, 160 kbps
    assert_eq!(best.abr, Some(160.0));
    assert_eq!(best.vcodec, "none");
}

#[test]
fn best_audio_prefers_audio_only_over_muxed_regardless_of_tbr() {
    // A muxed format's total bitrate dwarfs the audio-only formats, but
    // its audio component is not the best audio stream.
    let formats = vec![
        muxed("22", 720, 30.0, 4_000.0),
        audio_only("140", "m4a", 128.0),
    ];
    assert_eq!(best_audio(&formats).unwrap().format_id, "140");
}

#[test]
fn best_audio_breaks_ties_by_tbr_then_filesize_then_first_seen() {
    let mut low_tbr = audio_only("low-tbr", "m4a", 128.0);
    low_tbr.tbr = Some(130.0);
    let mut high_tbr = audio_only("high-tbr", "m4a", 128.0);
    high_tbr.tbr = Some(150.0);
    let formats = vec![low_tbr.clone(), high_tbr];
    assert_eq!(best_audio(&formats).unwrap().format_id, "high-tbr");

    let mut small = audio_only("small", "m4a", 128.0);
    small.filesize = Some(1_000);
    let mut large = audio_only("large", "m4a", 128.0);
    large.filesize = Some(2_000);
    let formats = vec![small, large];
    assert_eq!(best_audio(&formats).unwrap().format_id, "large");

    // Fully tied: the first format wins (Kotlin maxByOrNull semantics).
    let formats = vec![
        audio_only("first", "m4a", 128.0),
        audio_only("second", "m4a", 128.0),
    ];
    assert_eq!(best_audio(&formats).unwrap().format_id, "first");
}

#[test]
fn best_audio_falls_back_to_muxed_and_is_none_without_audio() {
    let formats = vec![
        video_only("137", 1080, 30.0, 2_500.0),
        muxed("18", 360, 30.0, 500.0),
    ];
    assert_eq!(best_audio(&formats).unwrap().format_id, "18");

    let silent = vec![video_only("137", 1080, 30.0, 2_500.0)];
    assert!(best_audio(&silent).is_none());
    assert!(best_audio(&[]).is_none());
}

// ---------------------------------------------------------------------------
// best_video
// ---------------------------------------------------------------------------

#[test]
fn best_video_respects_the_preset_height_caps() {
    let formats = realistic_formats();
    // The caps the video presets encode in their selectors.
    assert_eq!(best_video(&formats, 360).unwrap().format_id, "18");
    assert_eq!(best_video(&formats, 720).unwrap().format_id, "22");
    // Uncapped (the Best preset) reaches the 1080p video-only format.
    assert_eq!(best_video(&formats, u32::MAX).unwrap().format_id, "137");
    assert_eq!(best_video(&formats, 1080).unwrap().format_id, "137");
    // A cap between rungs selects the highest rung at or below it.
    assert_eq!(best_video(&formats, 480).unwrap().format_id, "18");
    assert_eq!(best_video(&formats, 719).unwrap().format_id, "18");
}

#[test]
fn best_video_cap_is_inclusive_and_never_selects_audio() {
    let formats = vec![
        audio_only("251", "webm", 160.0),
        video_only("136", 720, 30.0, 1_500.0),
    ];
    assert_eq!(best_video(&formats, 720).unwrap().format_id, "136");
    assert!(best_video(&formats, 719).is_none());
    // No height-less video format exists here, so a 0 cap fits nothing.
    assert!(best_video(&formats, 0).is_none());
}

#[test]
fn best_video_prefers_fps_then_tbr_at_the_same_height() {
    let formats = vec![
        video_only("720p30", 720, 30.0, 2_500.0),
        video_only("720p60", 720, 60.0, 1_800.0),
        muxed("720-muxed", 720, 60.0, 2_100.0),
    ];
    assert_eq!(best_video(&formats, 720).unwrap().format_id, "720-muxed");
}

#[test]
fn best_video_treats_missing_height_as_zero() {
    let mut unknown = video_only("unknown-height", 720, 30.0, 900.0);
    unknown.height = None;
    unknown.width = None;
    let formats = vec![unknown, audio_only("140", "m4a", 128.0)];
    // Qualifies under any cap, but ranks below any real height.
    assert_eq!(
        best_video(&formats, 144).unwrap().format_id,
        "unknown-height"
    );
    let with_real = vec![formats[0].clone(), muxed("18", 360, 30.0, 500.0)];
    assert_eq!(best_video(&with_real, 360).unwrap().format_id, "18");
}

#[test]
fn best_video_is_none_when_nothing_fits() {
    let formats = realistic_formats();
    assert!(best_video(&formats, 144).is_none());
    assert!(best_video(&[], 1080).is_none());
    let audio = vec![audio_only("140", "m4a", 128.0)];
    assert!(best_video(&audio, 1080).is_none());
}

// ---------------------------------------------------------------------------
// Presets + quality together: what a preset download would actually pick
// ---------------------------------------------------------------------------

#[test]
fn sorted_first_within_cap_matches_best_video_for_each_video_preset() {
    // After sorting, the first video format at or below a preset's cap
    // must be exactly what best_video returns for that cap.
    let mut formats = realistic_formats();
    sort_formats(&mut formats);
    for (kind, cap) in [
        (PresetKind::Fast360, 360),
        (PresetKind::High720, 720),
        (PresetKind::Best, u32::MAX),
    ] {
        let from_sort = formats
            .iter()
            .find(|f| f.vcodec != "none" && f.height.unwrap_or(0) <= cap)
            .map(|f| f.format_id.as_str());
        let picked = best_video(&formats, cap).map(|f| f.format_id.as_str());
        assert_eq!(from_sort, picked, "mismatch for preset {kind:?}");
        assert!(picked.is_some(), "preset {kind:?} picked nothing");
    }
}

#[test]
fn merge_pairing_for_best_preset_uses_top_merge_candidate_and_best_audio() {
    // The Best selector is "bestvideo+bestaudio": the video half is the
    // top merge candidate, the audio half is best_audio.
    let formats = realistic_formats();
    let candidates = merge_candidates(&formats);
    assert_eq!(ids(&candidates), vec!["137", "136", "134"]);
    assert_eq!(
        candidates[0].format_id,
        best_video(&formats, u32::MAX).unwrap().format_id
    );
    assert_eq!(best_audio(&formats).unwrap().format_id, "251");
    // Muxed and audio-only formats are never merge candidates.
    assert!(candidates
        .iter()
        .all(|f| f.vcodec != "none" && f.acodec == "none"));
}

#[test]
fn quality_picks_do_not_mutate_or_consume_the_format_list() {
    let formats = realistic_formats();
    let before = ids(&formats).to_vec();
    let _ = best_audio(&formats);
    let _ = best_video(&formats, 720);
    let _ = merge_candidates(&formats);
    assert_eq!(ids(&formats), before);
    assert_eq!(formats.len(), 8);
}
