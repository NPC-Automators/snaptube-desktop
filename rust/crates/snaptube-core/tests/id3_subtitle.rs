//! Integration tests for the `id3` and `subtitle` modules of
//! `snaptube-core`, exercising them only through their public API
//! (`snaptube_core::id3::*` and `snaptube_core::subtitle::*`).
//!
//! Two areas are covered, matching the Kotlin behaviour these modules
//! port (ID3/cover embedding for the Classic MP3 preset in
//! `YtDlpService.kt`, and `FormatUtils.parseSubtitleCues` in
//! `util/FormatUtils.kt`):
//!
//! 1. ID3 header validity: tags built by `build_id3v2` are validated by
//!    an independent, test-local ID3v2.3 parser (synchsafe size decoding,
//!    frame walking) rather than by re-using the implementation's own
//!    helpers, and `prepend_id3` is checked for exactly-one-tag and
//!    audio-preservation guarantees.
//! 2. VTT -> SRT roundtrip: WebVTT is parsed, serialised as SRT,
//!    re-parsed, serialised back as VTT and re-parsed again, asserting
//!    cue-for-cue equality and canonical string stability at each hop.
//!    The reverse SRT -> VTT -> SRT direction is covered too.

use snaptube_core::id3::{build_id3v2, prepend_id3};
use snaptube_core::subtitle::{parse_srt, parse_vtt, to_srt, to_vtt, Cue};
use snaptube_core::CoreError;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Bytes that look like the start of an MPEG audio frame plus payload.
const FAKE_AUDIO: &[u8] = &[0xFF, 0xFB, 0x90, 0x00, 0xDE, 0xAD, 0xBE, 0xEF, 0x42];

/// A minimal fake JPEG: SOI marker + payload + EOI marker.
const FAKE_JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 1, 2, 3, 0xFF, 0xD9];

fn cue(start_secs: f64, end_secs: f64, text: &str) -> Cue {
    Cue {
        start_secs,
        end_secs,
        text: text.to_string(),
    }
}

/// Asserts two cue slices agree on text exactly and on times to within
/// half a millisecond (the precision both subtitle formats carry).
fn assert_cues_close(actual: &[Cue], expected: &[Cue]) {
    assert_eq!(
        actual.len(),
        expected.len(),
        "cue count differs: {actual:?} vs {expected:?}"
    );
    for (a, e) in actual.iter().zip(expected.iter()) {
        assert!(
            (a.start_secs - e.start_secs).abs() < 0.0005,
            "start differs: {} vs {}",
            a.start_secs,
            e.start_secs
        );
        assert!(
            (a.end_secs - e.end_secs).abs() < 0.0005,
            "end differs: {} vs {}",
            a.end_secs,
            e.end_secs
        );
        assert_eq!(a.text, e.text, "cue text differs");
    }
}

// --- Independent ID3v2.3 reading (test-local, spec-derived) ----------------

/// Decodes a synchsafe integer the way an external tag reader would:
/// every byte must have its high bit clear, 7 usable bits per byte.
fn decode_synchsafe(bytes: &[u8]) -> usize {
    assert_eq!(bytes.len(), 4, "synchsafe integers are 4 bytes");
    assert!(
        bytes.iter().all(|b| b & 0x80 == 0),
        "synchsafe byte has high bit set: {bytes:02X?}"
    );
    ((bytes[0] as usize) << 21)
        | ((bytes[1] as usize) << 14)
        | ((bytes[2] as usize) << 7)
        | (bytes[3] as usize)
}

/// One frame as seen by the test-local parser.
struct ParsedFrame {
    id: String,
    body: Vec<u8>,
}

/// Validates the full header of a built tag and walks its frames,
/// asserting the frame area is consumed exactly with no slack or
/// overrun. Returns the parsed frames for further assertions.
fn validate_tag_and_parse_frames(tag: &[u8]) -> Vec<ParsedFrame> {
    // Header validity: magic, version, flags, synchsafe size.
    assert!(tag.len() >= 10, "tag shorter than the 10-byte header");
    assert_eq!(&tag[0..3], b"ID3", "missing ID3 magic");
    assert_eq!(tag[3], 0x03, "major version must be 3 (ID3v2.3)");
    assert_eq!(tag[4], 0x00, "revision must be 0");
    assert_eq!(tag[5], 0x00, "no header flags may be set");
    let declared = decode_synchsafe(&tag[6..10]);
    assert_eq!(
        declared,
        tag.len() - 10,
        "synchsafe size must cover exactly the bytes after the header"
    );

    // Frame walk: 4-byte id, 4-byte big-endian (non-synchsafe in v2.3)
    // size, 2 zero flag bytes, then the body.
    let mut frames = Vec::new();
    let mut pos = 10;
    while pos < tag.len() {
        assert!(pos + 10 <= tag.len(), "truncated frame header at {pos}");
        let id_bytes = &tag[pos..pos + 4];
        assert!(
            id_bytes
                .iter()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()),
            "frame id must be ASCII A-Z0-9: {id_bytes:?}"
        );
        let size =
            u32::from_be_bytes([tag[pos + 4], tag[pos + 5], tag[pos + 6], tag[pos + 7]]) as usize;
        assert_eq!(&tag[pos + 8..pos + 10], &[0, 0], "frame flags must be 0");
        let body_start = pos + 10;
        assert!(body_start + size <= tag.len(), "frame body overruns tag");
        frames.push(ParsedFrame {
            id: String::from_utf8(id_bytes.to_vec()).expect("frame id is ASCII"),
            body: tag[body_start..body_start + size].to_vec(),
        });
        pos = body_start + size;
    }
    assert_eq!(pos, tag.len(), "frames must consume the tag exactly");
    frames
}

/// Reads a text frame body: encoding byte 0x03 (UTF-8) + the text.
fn text_frame_value(frame: &ParsedFrame) -> &str {
    assert_eq!(frame.body[0], 0x03, "text frames must declare UTF-8");
    std::str::from_utf8(&frame.body[1..]).expect("text frame body must be valid UTF-8")
}

/// Counts how many ID3v2 headers appear at the very start when tags are
/// stripped one at a time using only the header's declared size.
fn count_stacked_tags(mut data: &[u8]) -> usize {
    let mut count = 0;
    while data.len() >= 10 && &data[0..3] == b"ID3" {
        let total = 10 + decode_synchsafe(&data[6..10]);
        assert!(total <= data.len(), "declared tag overruns the buffer");
        count += 1;
        data = &data[total..];
    }
    count
}

// ---------------------------------------------------------------------------
// ID3: header validity
// ---------------------------------------------------------------------------

#[test]
fn built_tag_has_valid_id3v23_header_and_frames() {
    let tag = build_id3v2("Song Title", "The Artist", "The Album", None);
    let frames = validate_tag_and_parse_frames(&tag);

    let ids: Vec<&str> = frames.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(ids, ["TIT2", "TPE1", "TALB"]);
    assert_eq!(text_frame_value(&frames[0]), "Song Title");
    assert_eq!(text_frame_value(&frames[1]), "The Artist");
    assert_eq!(text_frame_value(&frames[2]), "The Album");
}

#[test]
fn built_tag_with_cover_has_valid_header_and_apic_frame() {
    let tag = build_id3v2("T", "A", "B", Some(FAKE_JPEG));
    let frames = validate_tag_and_parse_frames(&tag);

    let ids: Vec<&str> = frames.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(ids, ["TIT2", "TPE1", "TALB", "APIC"]);

    // APIC body: UTF-8 byte, "image/jpeg" + NUL, picture type 0x03
    // (cover, front), empty description + NUL, then the JPEG verbatim.
    let apic = &frames[3].body;
    assert_eq!(apic[0], 0x03);
    assert_eq!(&apic[1..11], b"image/jpeg");
    assert_eq!(apic[11], 0x00, "MIME terminator");
    assert_eq!(apic[12], 0x03, "picture type: cover (front)");
    assert_eq!(apic[13], 0x00, "empty description terminator");
    assert_eq!(&apic[14..], FAKE_JPEG);
}

#[test]
fn empty_metadata_tag_is_a_valid_bare_header() {
    let tag = build_id3v2("", "", "", None);
    assert_eq!(tag.len(), 10, "no frames means header only");
    let frames = validate_tag_and_parse_frames(&tag);
    assert!(frames.is_empty());
    assert_eq!(decode_synchsafe(&tag[6..10]), 0);
}

#[test]
fn unicode_metadata_survives_header_and_frame_validation() {
    // Bangla + accented + symbol text, as in real Snaptube titles.
    let title = "বাংলা গান — Café ♪";
    let artist = "শিল্পী";
    let tag = build_id3v2(title, artist, "", None);
    let frames = validate_tag_and_parse_frames(&tag);
    assert_eq!(frames.len(), 2, "empty album must be skipped");
    assert_eq!(text_frame_value(&frames[0]), title);
    assert_eq!(text_frame_value(&frames[1]), artist);
}

#[test]
fn large_cover_keeps_synchsafe_size_valid() {
    // ~20 KiB of cover forces a multi-byte synchsafe tag size; every
    // size byte must still keep its high bit clear and decode exactly.
    let cover = vec![0x5Au8; 20_000];
    let tag = build_id3v2("t", "", "", Some(&cover));
    let frames = validate_tag_and_parse_frames(&tag);
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[1].id, "APIC");
    assert_eq!(&frames[1].body[14..], cover.as_slice());
}

// ---------------------------------------------------------------------------
// ID3: prepend_id3
// ---------------------------------------------------------------------------

#[test]
fn prepend_to_untagged_audio_yields_one_valid_tag_then_audio() {
    let tag = build_id3v2("t", "a", "b", Some(FAKE_JPEG));
    let out = prepend_id3(FAKE_AUDIO, &tag);

    assert_eq!(count_stacked_tags(&out), 1);
    validate_tag_and_parse_frames(&out[..tag.len()]);
    assert_eq!(&out[..tag.len()], tag.as_slice());
    assert_eq!(&out[tag.len()..], FAKE_AUDIO, "audio must be untouched");
}

#[test]
fn prepend_replaces_existing_tag_instead_of_stacking() {
    let old = build_id3v2("Old", "Old Artist", "", None);
    let mut mp3 = old.clone();
    mp3.extend_from_slice(FAKE_AUDIO);

    let new = build_id3v2("New", "", "", Some(FAKE_JPEG));
    let out = prepend_id3(&mp3, &new);

    assert_eq!(count_stacked_tags(&out), 1, "exactly one tag may remain");
    assert_eq!(&out[..new.len()], new.as_slice());
    assert_eq!(&out[new.len()..], FAKE_AUDIO);
    // The old title must be gone entirely, not merely shadowed.
    assert!(
        !out.windows(3).any(|w| w == b"Old".as_slice()),
        "replaced tag bytes leaked into the output"
    );
}

#[test]
fn prepend_is_idempotent_for_the_same_tag() {
    let tag = build_id3v2("t", "a", "b", None);
    let once = prepend_id3(FAKE_AUDIO, &tag);
    let twice = prepend_id3(&once, &tag);
    assert_eq!(once, twice, "re-prepending the same tag changes nothing");
    assert_eq!(count_stacked_tags(&twice), 1);
}

#[test]
fn prepend_handles_empty_inputs() {
    let tag = build_id3v2("t", "", "", None);
    assert_eq!(prepend_id3(&[], &tag), tag);
    assert_eq!(prepend_id3(FAKE_AUDIO, &[]), FAKE_AUDIO);
    assert_eq!(prepend_id3(&[], &[]), Vec::<u8>::new());
}

// ---------------------------------------------------------------------------
// Subtitles: VTT -> SRT roundtrip
// ---------------------------------------------------------------------------

/// Canonical sample exercising identifiers, cue settings, markup,
/// multi-line text and Unicode — the shapes yt-dlp actually emits.
const SAMPLE_VTT: &str = "WEBVTT\n\
    \n\
    intro\n\
    00:00:01.000 --> 00:00:04.500 position:50% align:center\n\
    <c>Hello</c> world\n\
    \n\
    00:00:05.000 --> 00:00:08.250\n\
    Multi\n\
    line cue\n\
    \n\
    00:01:05.250 --> 00:01:08.000\n\
    বাংলা সাবটাইটেল ♪\n";

fn sample_cues() -> Vec<Cue> {
    vec![
        cue(1.0, 4.5, "Hello world"),
        cue(5.0, 8.25, "Multi\nline cue"),
        cue(65.25, 68.0, "বাংলা সাবটাইটেল ♪"),
    ]
}

#[test]
fn vtt_to_srt_conversion_shape() {
    let cues = parse_vtt(SAMPLE_VTT).unwrap();
    assert_cues_close(&cues, &sample_cues());

    // SRT shape: 1-based numbering, comma millisecond separator,
    // zero-padded HH:MM:SS, blank line between blocks.
    let srt = to_srt(&cues);
    assert_eq!(
        srt,
        "1\n00:00:01,000 --> 00:00:04,500\nHello world\n\
         \n\
         2\n00:00:05,000 --> 00:00:08,250\nMulti\nline cue\n\
         \n\
         3\n00:01:05,250 --> 00:01:08,000\nবাংলা সাবটাইটেল ♪\n"
    );
}

#[test]
fn vtt_srt_vtt_full_roundtrip_preserves_cues() {
    let original = parse_vtt(SAMPLE_VTT).unwrap();

    // VTT -> SRT -> cues: nothing lost.
    let srt = to_srt(&original);
    let from_srt = parse_srt(&srt).unwrap();
    assert_eq!(from_srt, original);
    assert_cues_close(&from_srt, &sample_cues());

    // SRT -> VTT -> cues: still nothing lost.
    let vtt = to_vtt(&from_srt);
    assert!(vtt.starts_with("WEBVTT\n"), "VTT output needs its header");
    assert!(
        vtt.contains("00:00:01.000 --> 00:00:04.500"),
        "VTT timestamps use '.' milliseconds: {vtt}"
    );
    assert!(
        !vtt.contains(','),
        "no SRT comma separators may leak into VTT"
    );
    let back = parse_vtt(&vtt).unwrap();
    assert_eq!(back, original);
}

#[test]
fn srt_vtt_srt_full_roundtrip_preserves_cues() {
    let srt = "1\n00:00:01,000 --> 00:00:04,500\nHello world\n\
               \n\
               2\n01:02:03,004 --> 02:00:00,000\nLong cue\n";
    let original = parse_srt(srt).unwrap();
    assert_eq!(original.len(), 2);
    assert!((original[1].start_secs - 3723.004).abs() < 0.0005);
    assert_eq!(original[1].end_secs, 7200.0);

    let vtt = to_vtt(&original);
    let from_vtt = parse_vtt(&vtt).unwrap();
    assert_cues_close(&from_vtt, &original);

    // Converting back yields the canonical SRT byte-for-byte.
    assert_eq!(to_srt(&from_vtt), srt);
}

#[test]
fn canonical_serialisations_are_stable_under_reparse() {
    let cues = sample_cues();

    let srt = to_srt(&cues);
    assert_eq!(
        to_srt(&parse_srt(&srt).unwrap()),
        srt,
        "SRT serialisation must be a fixed point"
    );

    let vtt = to_vtt(&cues);
    assert_eq!(
        to_vtt(&parse_vtt(&vtt).unwrap()),
        vtt,
        "VTT serialisation must be a fixed point"
    );
}

#[test]
fn roundtrip_preserves_millisecond_precision_and_zero_start() {
    let cues = vec![
        cue(0.0, 0.001, "first millisecond"),
        cue(59.999, 61.001, "minute boundary"),
        cue(3599.999, 3600.0, "hour boundary"),
    ];
    let via_srt = parse_srt(&to_srt(&cues)).unwrap();
    assert_cues_close(&via_srt, &cues);
    let via_vtt = parse_vtt(&to_vtt(&cues)).unwrap();
    assert_cues_close(&via_vtt, &cues);
}

#[test]
fn roundtrip_of_empty_cue_list() {
    assert_eq!(to_srt(&[]), "");
    assert_eq!(parse_srt(&to_srt(&[])).unwrap(), Vec::<Cue>::new());
    assert_eq!(to_vtt(&[]), "WEBVTT\n");
    assert_eq!(parse_vtt(&to_vtt(&[])).unwrap(), Vec::<Cue>::new());
}

#[test]
fn cross_format_parses_of_same_content_agree() {
    let vtt = "WEBVTT\n\n00:00:10.100 --> 00:00:12.200\nSame cue\n";
    let srt = "1\n00:00:10,100 --> 00:00:12,200\nSame cue\n";
    assert_eq!(parse_vtt(vtt).unwrap(), parse_srt(srt).unwrap());
    // And each converts into the other's canonical text.
    assert_eq!(to_srt(&parse_vtt(vtt).unwrap()), srt);
    assert_eq!(
        to_vtt(&parse_srt(srt).unwrap()),
        "WEBVTT\n\n00:00:10.100 --> 00:00:12.200\nSame cue\n"
    );
}

#[test]
fn malformed_timing_lines_surface_parse_errors_through_public_api() {
    match parse_vtt("WEBVTT\n\nsoon --> later\nBroken\n") {
        Err(CoreError::Parse(msg)) => assert!(msg.contains("timing line")),
        other => panic!("expected CoreError::Parse, got {other:?}"),
    }
    assert!(matches!(
        parse_srt("1\n00:00:01 --> 00:00:02\nNo fraction\n"),
        Err(CoreError::Parse(_))
    ));
    // A failed conversion hop must not be confused with empty input:
    // genuinely empty input is Ok and roundtrips to empty.
    assert_eq!(parse_vtt("").unwrap(), Vec::<Cue>::new());
    assert_eq!(parse_srt("").unwrap(), Vec::<Cue>::new());
}

// ---------------------------------------------------------------------------
// Combined: the MP3 download post-processing shape
// ---------------------------------------------------------------------------

#[test]
fn tagged_mp3_and_converted_subtitles_together() {
    // Simulates the Classic MP3 flow end to end at the byte level:
    // tag the audio, convert its subtitles VTT -> SRT, and verify the
    // two transforms neither disturb each other nor the payloads.
    let tag = build_id3v2("বাংলা গান", "শিল্পী", "অ্যালবাম", Some(FAKE_JPEG));
    let mp3 = prepend_id3(FAKE_AUDIO, &tag);
    validate_tag_and_parse_frames(&mp3[..tag.len()]);
    assert_eq!(&mp3[tag.len()..], FAKE_AUDIO);

    let cues = parse_vtt(SAMPLE_VTT).unwrap();
    let srt = to_srt(&cues);
    assert_eq!(parse_srt(&srt).unwrap(), cues);
    assert!(srt.contains("বাংলা সাবটাইটেল ♪"));
}
