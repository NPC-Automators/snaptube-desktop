//! Wave K4e — port of `o.oi9`, the SABR paired-audio selection the
//! original's `SabrFormatStrategy.b()` calls as `oi9.d(mediaItem,
//! items)` (EXTRACTOR-RE.md section 8.2). This replaces the K4c
//! approximation, which reused
//! [`crate::mux_pairing::VideoAudioMuxPairing`] (the section 4.4
//! download-mux pairing — a different decision).
//!
//! Desktop mappings (documented in docs/K4E-NOTES.md on `main`):
//! - `wj6.h()` (isAudio) := `group == MediaKind::Audio`; `wj6.i()`
//!   (codec SABR support) := the format's codec-table entry's
//!   `sabr_support` (see
//!   [`crate::sabr::strategy::SabrFormatStrategy::codec_entry_for`]).
//! - `oi9.c` webm-ness: mime = `wj6.y` else the codec's mime. Desktop:
//!   [`FormatOption::mime_type`] when non-blank, else a mime synthesised
//!   from the codec entry's container ("audio/<container>" /
//!   "video/<container>" by kind) — the desktop codec entry carries
//!   the container (the source mime's subtype), not the full mime.
//! - `oi9.a` bitrate: positive-long(`wj6.h`) else positive-long
//!   (`wj6.i`) else codec recommendBitrate * 1000. Desktop: the parser
//!   already collapsed the h-then-i precedence into
//!   [`FormatOption::abr_kbps`], so `abr_kbps * 1000` when positive,
//!   else the codec entry's `bitrate_kbps * 1000` (the desktop carrier
//!   of recommendBitrate).
//!
//! The Kotlin original is an `object SabrPairedAudio`; the Rust port
//! exposes its members as free functions of this module.

use crate::audio_tracks::AudioTrackLogic;
use crate::codec_table::YouTubeCodecInfo;
use crate::model::{FormatOption, MediaKind};
use crate::sabr::strategy::SabrFormatStrategy;

/// Port of `oi9.d(videoItem, items)`: the audio format paired with
/// `selected` for a SABR descriptor, or `None`. `None` when `selected`
/// is itself audio or `formats` is empty; candidates are the audio
/// formats whose codec entry is SABR-supported; the `g3d.l` preferred
/// subset (original-, else default-track audios) replaces the
/// candidate list when non-empty; survivors must match `selected`'s
/// webm-ness and pass [`keep_b`]; the pick is the maximum by
/// [`bitrate_of`] (first maximum wins ties, as in the original's
/// iterator scan).
pub fn pick_paired_audio(
    selected: &FormatOption,
    formats: &[FormatOption],
) -> Option<FormatOption> {
    if selected.group == MediaKind::Audio || formats.is_empty() {
        return None;
    }
    let mut candidates: Vec<FormatOption> = formats
        .iter()
        .filter(|format| {
            format.group == MediaKind::Audio
                && SabrFormatStrategy::codec_entry_for(format)
                    .is_some_and(|entry| entry.sabr_support)
        })
        .cloned()
        .collect();
    if candidates.is_empty() {
        return None;
    }
    let preferred = AudioTrackLogic::preferred_audio_subset(&candidates);
    if !preferred.is_empty() {
        candidates = preferred;
    }
    let selected_webm = is_webm(selected);
    let mut best: Option<FormatOption> = None;
    let mut best_bitrate: i64 = 0;
    for candidate in candidates
        .into_iter()
        .filter(|format| is_webm(format) == selected_webm)
        .filter(|format| keep_b(format))
    {
        let bitrate = bitrate_of(&candidate);
        if best.is_none() || bitrate > best_bitrate {
            best = Some(candidate);
            best_bitrate = bitrate;
        }
    }
    best
}

/// Port of `oi9.c(wj6)`: does the format's mime contain "webm" (case-insensitive)?
pub fn is_webm(format: &FormatOption) -> bool {
    let mime = if !format.mime_type.trim().is_empty() {
        format.mime_type.clone()
    } else {
        let entry = SabrFormatStrategy::codec_entry_for(format);
        let container = entry
            .as_ref()
            .map(|entry| entry.container)
            .unwrap_or(format.container.as_str());
        let kind = entry.as_ref().map_or(format.group, |entry| entry.kind);
        let kind_prefix = if kind == MediaKind::Audio {
            "audio"
        } else {
            "video"
        };
        format!("{kind_prefix}/{container}")
    };
    mime.to_lowercase().contains("webm")
}

/// Port of `oi9.b(wj6)`: lastModified (`wj6.g`, desktop
/// [`FormatOption::sabr_last_modified`]) non-empty AND NOT (audio-track
/// member (`wj6.q`) with empty xtags (`wj6.n`, desktop
/// [`FormatOption::sabr_xtags`])).
pub fn keep_b(format: &FormatOption) -> bool {
    if format.sabr_last_modified.is_empty() {
        return false;
    }
    !(format.audio_track_member && format.sabr_xtags.is_empty())
}

/// Port of `oi9.a(wj6)`: the bitrate the maximum is taken over (see module doc).
pub fn bitrate_of(format: &FormatOption) -> i64 {
    if format.abr_kbps > 0 {
        return i64::from(format.abr_kbps) * 1000;
    }
    let entry: Option<YouTubeCodecInfo> = SabrFormatStrategy::codec_entry_for(format);
    i64::from(entry.map_or(0, |entry| entry.bitrate_kbps)) * 1000
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(
        id: &str,
        group: MediaKind,
        container: &str,
        mime_type: &str,
        abr_kbps: i32,
    ) -> FormatOption {
        let mut format = FormatOption::new(id, id, group, container);
        // Parser-shaped: codecStandard carries the resolved entry's tag.
        format.codec_standard = id.to_string();
        format.mime_type = mime_type.to_string();
        format.abr_kbps = abr_kbps;
        format.sabr_last_modified = "222".to_string();
        format
    }

    fn opus_format() -> FormatOption {
        format("251", MediaKind::Audio, "webm", "audio/webm", 160)
    }

    #[test]
    fn pick_pairs_highest_bitrate_with_matching_webm_ness() {
        let m4a = format("140", MediaKind::Audio, "m4a", "audio/mp4", 128);
        let opus = opus_format();
        // The mp4 video pairs with the mp4 audio despite the webm
        // audio's higher bitrate (webm-ness must match).
        let selected = format("137", MediaKind::Video, "m4v", "video/mp4", 2500);
        assert_eq!(
            Some(m4a.clone()),
            pick_paired_audio(&selected, &[m4a.clone(), opus.clone()])
        );
        // A webm video pairs with the webm audio.
        let webm_selected = format("248", MediaKind::Video, "webm", "video/webm", 2500);
        assert_eq!(
            Some(opus),
            pick_paired_audio(&webm_selected, &[m4a, opus_format()])
        );
    }

    #[test]
    fn pick_is_none_for_audio_selected_empty_or_unsupported() {
        let audio = format("140", MediaKind::Audio, "m4a", "audio/mp4", 128);
        assert_eq!(None, pick_paired_audio(&audio, &[audio.clone()]));
        let video = format("137", MediaKind::Video, "m4v", "video/mp4", 2500);
        assert_eq!(None, pick_paired_audio(&video, &[]));
        // itag 141 (M4A 256K) is not SABR-supported: no candidates.
        let unsupported = format("141", MediaKind::Audio, "m4a", "audio/mp4", 256);
        assert_eq!(None, pick_paired_audio(&video, &[unsupported]));
    }

    #[test]
    fn keep_b_requires_last_modified_and_track_xtags() {
        let mut format = format("140", MediaKind::Audio, "m4a", "audio/mp4", 128);
        assert!(keep_b(&format));
        format.sabr_last_modified = String::new();
        assert!(!keep_b(&format));
        format.sabr_last_modified = "222".to_string();
        format.audio_track_member = true;
        // Track member with empty xtags is dropped; with xtags, kept.
        assert!(!keep_b(&format));
        format.sabr_xtags = "axt".to_string();
        assert!(keep_b(&format));
    }

    #[test]
    fn bitrate_of_prefers_abr_then_codec_recommendation() {
        let with_abr = format("140", MediaKind::Audio, "m4a", "audio/mp4", 96);
        assert_eq!(96_000, bitrate_of(&with_abr));
        // abr 0: the codec entry's recommendBitrate (M4A 128K -> 128).
        let without_abr = format("140", MediaKind::Audio, "m4a", "audio/mp4", 0);
        assert_eq!(128_000, bitrate_of(&without_abr));
    }

    #[test]
    fn is_webm_reads_mime_then_synthesised_container() {
        let opus = opus_format();
        assert!(is_webm(&opus));
        let m4a = format("140", MediaKind::Audio, "m4a", "audio/mp4", 128);
        assert!(!is_webm(&m4a));
        // Blank mime: synthesised from the codec entry's container.
        let mut blank_mime = opus_format();
        blank_mime.mime_type = String::new();
        assert!(is_webm(&blank_mime));
    }
}
