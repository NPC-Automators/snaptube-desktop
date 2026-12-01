//! ID3v2.3 tag construction for MP3 downloads.
//!
//! The Kotlin app relied on yt-dlp/ffmpeg to embed "cover & ID3 tags" into
//! MP3 output (see `YtDlpService.kt`'s Classic MP3 preset: "MP3 192kbps with
//! cover & ID3 tags"). This module builds the same tag in pure Rust so the
//! engine can attach metadata to an MP3 byte stream without an extra
//! process: a valid ID3v2.3 header followed by `TIT2` (title), `TPE1`
//! (artist), `TALB` (album) text frames and an optional `APIC` frame holding
//! the front-cover JPEG.
//!
//! Layout notes (ID3v2.3):
//! - Tag header: `"ID3"`, version `0x03 0x00`, flags `0x00`, and the tag
//!   size as a *synchsafe* integer (4 bytes, 7 usable bits each, high bit
//!   always clear) covering everything after the 10-byte header.
//! - Frame header: 4-byte ASCII frame id, 4-byte big-endian size (plain,
//!   *not* synchsafe in v2.3), 2 flag bytes (`0x0000`).
//! - Text frames carry one encoding byte followed by the text. We always
//!   use `0x03` (UTF-8): it round-trips arbitrary Unicode (including the
//!   Bangla titles this app routinely handles) and is accepted by all
//!   common readers even in v2.3 tags.
//! - `APIC` body: encoding byte `0x03`, MIME type `"image/jpeg"` NUL
//!   terminated, picture type `0x03` (cover, front), empty description NUL
//!   terminated, then the raw JPEG bytes.
//!
//! Empty text fields are skipped entirely (a frame containing only an
//! encoding byte is meaningless), and `APIC` is emitted only when cover
//! bytes are supplied.

/// Picture type byte for "Cover (front)" in an APIC frame.
const APIC_PICTURE_TYPE_FRONT_COVER: u8 = 0x03;
/// Text-encoding byte for UTF-8.
const ENCODING_UTF8: u8 = 0x03;
/// MIME type declared in the APIC frame; covers come from YouTube as JPEG.
const COVER_MIME: &[u8] = b"image/jpeg";

/// Encodes `size` as a 4-byte ID3 synchsafe integer (7 bits per byte).
fn synchsafe(size: usize) -> [u8; 4] {
    let size = size as u32;
    [
        ((size >> 21) & 0x7F) as u8,
        ((size >> 14) & 0x7F) as u8,
        ((size >> 7) & 0x7F) as u8,
        (size & 0x7F) as u8,
    ]
}

/// Decodes a 4-byte synchsafe integer. Returns `None` if any byte has its
/// high bit set, which means the bytes are not a valid synchsafe value.
fn parse_synchsafe(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < 4 || bytes.iter().take(4).any(|b| b & 0x80 != 0) {
        return None;
    }
    Some(
        (((bytes[0] as usize) & 0x7F) << 21)
            | (((bytes[1] as usize) & 0x7F) << 14)
            | (((bytes[2] as usize) & 0x7F) << 7)
            | ((bytes[3] as usize) & 0x7F),
    )
}

/// Appends one ID3v2.3 frame (`id` + big-endian size + zero flags + body).
fn push_frame(out: &mut Vec<u8>, id: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(id);
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(&[0x00, 0x00]); // frame flags: none
    out.extend_from_slice(body);
}

/// Appends a text frame for `id` unless `text` is empty.
fn push_text_frame(out: &mut Vec<u8>, id: &[u8; 4], text: &str) {
    if text.is_empty() {
        return;
    }
    let mut body = Vec::with_capacity(1 + text.len());
    body.push(ENCODING_UTF8);
    body.extend_from_slice(text.as_bytes());
    push_frame(out, id, &body);
}

/// Builds a complete ID3v2.3 tag for the given metadata.
///
/// Emits `TIT2` (title), `TPE1` (artist) and `TALB` (album) frames for each
/// non-empty field, in that order, plus an `APIC` front-cover frame when
/// `cover_jpeg` is `Some` and non-empty. The returned bytes start with the
/// 10-byte ID3 header whose synchsafe size covers exactly the frame bytes
/// that follow it.
pub fn build_id3v2(
    title: &str,
    artist: &str,
    album: &str,
    cover_jpeg: Option<&[u8]>,
) -> Vec<u8> {
    let mut frames: Vec<u8> = Vec::new();
    push_text_frame(&mut frames, b"TIT2", title);
    push_text_frame(&mut frames, b"TPE1", artist);
    push_text_frame(&mut frames, b"TALB", album);

    if let Some(cover) = cover_jpeg {
        if !cover.is_empty() {
            let mut body =
                Vec::with_capacity(1 + COVER_MIME.len() + 1 + 1 + 1 + cover.len());
            body.push(ENCODING_UTF8);
            body.extend_from_slice(COVER_MIME);
            body.push(0x00); // MIME terminator
            body.push(APIC_PICTURE_TYPE_FRONT_COVER);
            body.push(0x00); // empty description terminator
            body.extend_from_slice(cover);
            push_frame(&mut frames, b"APIC", &body);
        }
    }

    let mut tag = Vec::with_capacity(10 + frames.len());
    tag.extend_from_slice(b"ID3");
    tag.extend_from_slice(&[0x03, 0x00]); // ID3v2.3.0
    tag.push(0x00); // header flags: no unsync, no extended header, no footer
    tag.extend_from_slice(&synchsafe(frames.len()));
    tag.extend_from_slice(&frames);
    tag
}

/// Returns the total byte length of the ID3v2 tag at the start of `data`,
/// including the 10-byte header (and the 10-byte footer when the footer
/// flag is set), or `None` when `data` does not start with a well-formed
/// ID3v2 header.
fn existing_tag_len(data: &[u8]) -> Option<usize> {
    if data.len() < 10 || &data[0..3] != b"ID3" {
        return None;
    }
    // Major version 2, 3 or 4 all share this header shape.
    if !(2..=4).contains(&data[3]) {
        return None;
    }
    let body_size = parse_synchsafe(&data[6..10])?;
    let mut total = 10 + body_size;
    if data[5] & 0x10 != 0 {
        total += 10; // footer present flag
    }
    // A declared size running past the buffer is not a tag we can skip.
    if total > data.len() {
        return None;
    }
    Some(total)
}

/// Prepends `tag` to an MP3 stream, replacing any existing ID3v2 tag.
///
/// If `mp3` already starts with an ID3v2 header, that whole tag (header,
/// frames and footer if present) is skipped so the result carries exactly
/// one tag: `tag`. Audio bytes after the old tag are preserved verbatim.
/// When `mp3` has no existing tag the result is simply `tag` followed by
/// the untouched input.
pub fn prepend_id3(mp3: &[u8], tag: &[u8]) -> Vec<u8> {
    let audio_start = existing_tag_len(mp3).unwrap_or(0);
    let mut out = Vec::with_capacity(tag.len() + (mp3.len() - audio_start));
    out.extend_from_slice(tag);
    out.extend_from_slice(&mp3[audio_start..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal fake JPEG: SOI marker + payload + EOI marker.
    const FAKE_JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 0xFF, 0xD9];
    /// Bytes that look like the start of an MPEG audio frame.
    const FAKE_AUDIO: &[u8] = &[0xFF, 0xFB, 0x90, 0x00, 0x11, 0x22, 0x33];

    /// One parsed frame: id, declared size, body slice.
    struct Frame<'a> {
        id: &'a [u8],
        size: usize,
        body: &'a [u8],
    }

    /// Splits the frame area of a built tag into frames, asserting the
    /// v2.3 frame-header shape (big-endian size, zero flags) as it goes.
    fn parse_frames(tag: &[u8]) -> Vec<Frame<'_>> {
        let mut frames = Vec::new();
        let mut pos = 10; // skip tag header
        while pos < tag.len() {
            assert!(pos + 10 <= tag.len(), "truncated frame header");
            let size = u32::from_be_bytes([
                tag[pos + 4],
                tag[pos + 5],
                tag[pos + 6],
                tag[pos + 7],
            ]) as usize;
            assert_eq!(&tag[pos + 8..pos + 10], &[0, 0], "frame flags must be 0");
            let body_start = pos + 10;
            assert!(body_start + size <= tag.len(), "frame overruns tag");
            frames.push(Frame {
                id: &tag[pos..pos + 4],
                size,
                body: &tag[body_start..body_start + size],
            });
            pos = body_start + size;
        }
        frames
    }

    #[test]
    fn header_is_valid_id3v23_with_synchsafe_size() {
        let tag = build_id3v2("Song", "Artist", "Album", None);
        assert_eq!(&tag[0..3], b"ID3");
        assert_eq!(tag[3], 0x03, "major version must be 2.3");
        assert_eq!(tag[4], 0x00, "revision must be 0");
        assert_eq!(tag[5], 0x00, "header flags must be 0");
        // Synchsafe: every size byte has its high bit clear ("SYNC" check).
        assert!(
            tag[6..10].iter().all(|b| b & 0x80 == 0),
            "synchsafe size bytes must never set the high bit"
        );
        let declared = parse_synchsafe(&tag[6..10]).expect("valid synchsafe");
        assert_eq!(declared, tag.len() - 10, "size covers frames exactly");
    }

    #[test]
    fn synchsafe_round_trips_and_rejects_high_bits() {
        for n in [0usize, 1, 127, 128, 16_384, 1_000_000, 0x0FFF_FFFF] {
            let enc = synchsafe(n);
            assert!(enc.iter().all(|b| b & 0x80 == 0));
            assert_eq!(parse_synchsafe(&enc), Some(n));
        }
        assert_eq!(parse_synchsafe(&[0x80, 0, 0, 0]), None);
        assert_eq!(parse_synchsafe(&[0, 0, 0]), None);
    }

    #[test]
    fn text_frames_have_expected_ids_sizes_and_utf8_bodies() {
        let tag = build_id3v2("Hello", "The Band", "Records", None);
        let frames = parse_frames(&tag);
        let ids: Vec<&[u8]> = frames.iter().map(|f| f.id).collect();
        assert_eq!(ids, vec![b"TIT2".as_slice(), b"TPE1".as_slice(), b"TALB".as_slice()]);

        // Body = 1 encoding byte + UTF-8 text; size field matches body len.
        assert_eq!(frames[0].size, 1 + "Hello".len());
        assert_eq!(frames[0].body[0], ENCODING_UTF8);
        assert_eq!(&frames[0].body[1..], b"Hello");
        assert_eq!(frames[1].size, 1 + "The Band".len());
        assert_eq!(&frames[1].body[1..], b"The Band");
        assert_eq!(frames[2].size, 1 + "Records".len());
        assert_eq!(&frames[2].body[1..], b"Records");

        // Total tag length = header + sum of (10-byte frame header + body).
        let expected: usize = 10 + frames.iter().map(|f| 10 + f.size).sum::<usize>();
        assert_eq!(tag.len(), expected);
    }

    #[test]
    fn unicode_text_is_stored_as_utf8() {
        let title = "গান — Café ♪";
        let tag = build_id3v2(title, "", "", None);
        let frames = parse_frames(&tag);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].id, b"TIT2");
        assert_eq!(frames[0].size, 1 + title.len());
        assert_eq!(&frames[0].body[1..], title.as_bytes());
    }

    #[test]
    fn empty_fields_are_skipped() {
        let tag = build_id3v2("", "Only Artist", "", None);
        let frames = parse_frames(&tag);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].id, b"TPE1");

        // Everything empty and no cover: header only, size 0.
        let bare = build_id3v2("", "", "", None);
        assert_eq!(bare.len(), 10);
        assert_eq!(parse_synchsafe(&bare[6..10]), Some(0));
    }

    #[test]
    fn apic_frame_layout_and_size() {
        let tag = build_id3v2("T", "", "", Some(FAKE_JPEG));
        let frames = parse_frames(&tag);
        assert_eq!(frames.len(), 2);
        let apic = &frames[1];
        assert_eq!(apic.id, b"APIC");
        // 1 enc + "image/jpeg" + NUL + 1 type + NUL desc + jpeg bytes.
        assert_eq!(apic.size, 1 + 10 + 1 + 1 + 1 + FAKE_JPEG.len());
        assert_eq!(apic.body[0], ENCODING_UTF8);
        assert_eq!(&apic.body[1..11], b"image/jpeg");
        assert_eq!(apic.body[11], 0x00, "MIME terminator");
        assert_eq!(apic.body[12], 0x03, "picture type: cover (front)");
        assert_eq!(apic.body[13], 0x00, "empty description terminator");
        assert_eq!(&apic.body[14..], FAKE_JPEG);
    }

    #[test]
    fn no_apic_without_cover_or_with_empty_cover() {
        let tag = build_id3v2("T", "A", "B", None);
        let frames = parse_frames(&tag);
        assert!(frames.iter().all(|f| f.id != b"APIC"));
        let tag = build_id3v2("T", "A", "B", Some(&[]));
        let frames = parse_frames(&tag);
        assert!(frames.iter().all(|f| f.id != b"APIC"));
    }

    #[test]
    fn frame_order_is_title_artist_album_cover() {
        let tag = build_id3v2("t", "a", "b", Some(FAKE_JPEG));
        let ids: Vec<&[u8]> = parse_frames(&tag).iter().map(|f| f.id).collect();
        assert_eq!(
            ids,
            vec![
                b"TIT2".as_slice(),
                b"TPE1".as_slice(),
                b"TALB".as_slice(),
                b"APIC".as_slice()
            ]
        );
    }

    #[test]
    fn large_cover_uses_multibyte_synchsafe_size() {
        // A cover > 16 KiB forces the tag size past two synchsafe bytes.
        let cover = vec![0xABu8; 20_000];
        let tag = build_id3v2("t", "", "", Some(&cover));
        assert!(tag[6..10].iter().all(|b| b & 0x80 == 0));
        assert_eq!(parse_synchsafe(&tag[6..10]), Some(tag.len() - 10));
        let frames = parse_frames(&tag);
        assert_eq!(frames[1].id, b"APIC");
        assert_eq!(&frames[1].body[14..], cover.as_slice());
    }

    #[test]
    fn prepend_to_untagged_audio() {
        let tag = build_id3v2("t", "a", "b", None);
        let out = prepend_id3(FAKE_AUDIO, &tag);
        assert_eq!(&out[..tag.len()], tag.as_slice());
        assert_eq!(&out[tag.len()..], FAKE_AUDIO);
    }

    #[test]
    fn prepend_replaces_existing_tag() {
        let old = build_id3v2("Old Title", "Old Artist", "", None);
        let mut mp3 = old.clone();
        mp3.extend_from_slice(FAKE_AUDIO);

        let new = build_id3v2("New Title", "", "", Some(FAKE_JPEG));
        let out = prepend_id3(&mp3, &new);

        // Exactly one tag: the new one, followed by the untouched audio.
        assert_eq!(&out[..new.len()], new.as_slice());
        assert_eq!(&out[new.len()..], FAKE_AUDIO);
        assert_eq!(existing_tag_len(&out), Some(new.len()));
    }

    #[test]
    fn prepend_skips_tag_with_footer() {
        // Hand-build a v2.4-style header with the footer flag set.
        let frames_len = 4usize;
        let mut mp3 = Vec::new();
        mp3.extend_from_slice(b"ID3");
        mp3.extend_from_slice(&[0x04, 0x00, 0x10]); // v2.4, footer flag
        mp3.extend_from_slice(&synchsafe(frames_len));
        mp3.extend_from_slice(&[0xAA; 4]); // frame bytes
        mp3.extend_from_slice(&[0xBB; 10]); // footer
        mp3.extend_from_slice(FAKE_AUDIO);

        let tag = build_id3v2("t", "", "", None);
        let out = prepend_id3(&mp3, &tag);
        assert_eq!(&out[..tag.len()], tag.as_slice());
        assert_eq!(&out[tag.len()..], FAKE_AUDIO);
    }

    #[test]
    fn prepend_keeps_audio_when_header_is_malformed() {
        // "ID3" magic but a non-synchsafe size: not a skippable tag.
        let mut mp3 = Vec::new();
        mp3.extend_from_slice(b"ID3");
        mp3.extend_from_slice(&[0x03, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF]);
        mp3.extend_from_slice(FAKE_AUDIO);

        let tag = build_id3v2("t", "", "", None);
        let out = prepend_id3(&mp3, &tag);
        assert_eq!(&out[..tag.len()], tag.as_slice());
        assert_eq!(&out[tag.len()..], mp3.as_slice());
    }

    #[test]
    fn prepend_with_empty_inputs() {
        let tag = build_id3v2("t", "", "", None);
        assert_eq!(prepend_id3(&[], &tag), tag);
        let out = prepend_id3(FAKE_AUDIO, &[]);
        assert_eq!(out, FAKE_AUDIO);
    }
}
