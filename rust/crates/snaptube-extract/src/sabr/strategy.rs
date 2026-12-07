//! Wave K4c — SABR format strategy (port of
//! `com.snaptube.extractor.pluginlib.youtube.SabrFormatStrategy`,
//! EXTRACTOR-RE.md section 2.3 and the decompiled source).
//!
//! Where the strategy value comes from (decompiled evidence):
//! `SabrFormatStrategy.resolve(clientConfig, serverAbrStreamingUrl)`
//! delegates to the companion's `d()`:
//! - dispatch = `clientConfig.isDispatchSabrLink()` AND the
//!   serverAbrStreamingUrl is non-null/non-empty;
//! - force = `clientConfig.isForceSabrLinkType()`;
//! - resolve(dispatch, force): dispatch && force -> FORCE_SABR,
//!   dispatch && !force -> STABLE_FALLBACK_SABR, else DISABLED.
//!
//! `ClientConfig.isDispatchSabrLink()` is
//! `Companion.forceFlag || (isUseSabrLink && hostSabrSupport())`, and
//! `isForceSabrLinkType()` is the Companion force flag alone. The force
//! flag is a static boolean the HOST app sets (default false — nothing
//! in the filtered plugin sources sets it), and `hostSabrSupport()` is
//! `un4.v() && g75.d().g().f()` — host-side capability/config state.
//! Neither carrier exists in the desktop client table: the desktop
//! [`YouTubeClientConfig`] does carry the per-client `useSabrLink`
//! field (the `isUseSabrLink` constructor flag), so
//! [`SabrFormatStrategy::resolve_for_client`] takes the two host values
//! as parameters, both defaulting to the original's defaults (false) in
//! Kotlin, which makes the desktop default strategy DISABLED — the same
//! value the original resolves to with an unset host flag and no host
//! SABR support. (Rust has no default arguments, so both are explicit
//! parameters here.)
//!
//! Desktop model mappings (interpretations, see docs/K4C-NOTES.md on
//! `main`):
//! - The original operates on `uj6.i`, the single parsed-format list.
//!   The desktop equivalent is the parsed subset of
//!   [`ExtractedMediaInfo::all_formats`] — the entries whose formatId
//!   is a numeric itag. The synthetic quick/MP3 choices the desktop
//!   parser adds have no original counterpart in that list and pass
//!   through untouched.
//! - `wj6.i()` is `codec.isSabrSupport()` (recovered Wave K4e,
//!   EXTRACTOR-RE.md section 8.2); [`SabrFormatStrategy::is_sabr_eligible`]
//!   is exactly that: the sabrSupport flag of the format's codec-table
//!   entry (see [`SabrFormatStrategy::codec_entry_for`]).
//! - `hasDownloadUrl(wj6)` tests `wj6.c`, which holds the direct URL
//!   OR the cipher's extracted base URL. The desktop equivalent is
//!   [`SabrFormatStrategy::has_download_url`]: a non-blank downloadUrl
//!   or a pending cipher.
//! - The truncated test (`g3d.g(wj6)`) is ported in Wave K4e as
//!   [`AudioTrackLogic::is_truncated_format`] and wired into
//!   [`SabrFormatStrategy::should_drop`] /
//!   [`SabrFormatStrategy::filter_media_items`] behind the `kj3.b()`
//!   remote-config flag (default true), carried as a parameter. Its
//!   field mappings are documented there.
//! - `wj6.e` (the format `type`, tested against
//!   "FORMAT_STREAM_TYPE_OTF") is not carried by the desktop model;
//!   that drop rule cannot fire on desktop.

use std::sync::OnceLock;

use regex::Regex;

use crate::audio_tracks::AudioTrackLogic;
use crate::clients::YouTubeClientConfig;
use crate::codec_table::{self, YouTubeCodecInfo};
use crate::error::{codes, ExtractError, ExtractResult, ExtractionException};
use crate::model::{ExtractedMediaInfo, FormatOption};
use crate::sabr::descriptor::{SabrDescriptor, SabrUrl};
use crate::sabr::paired_audio::pick_paired_audio;

/// Port of the Kotlin `enum class SabrFormatStrategy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SabrFormatStrategy {
    Disabled,
    ForceSabr,
    StableFallbackSabr,
}

impl SabrFormatStrategy {
    pub fn should_convert_to_sabr_link(&self, format: &FormatOption) -> bool {
        match self {
            SabrFormatStrategy::Disabled => false,
            SabrFormatStrategy::ForceSabr => Self::is_sabr_eligible(format),
            SabrFormatStrategy::StableFallbackSabr => {
                Self::is_sabr_eligible(format) && !Self::has_download_url(format)
            }
        }
    }

    pub fn should_remove(&self, format: &FormatOption) -> bool {
        match self {
            SabrFormatStrategy::Disabled => !Self::has_download_url(format),
            SabrFormatStrategy::ForceSabr => !Self::is_sabr_eligible(format),
            SabrFormatStrategy::StableFallbackSabr => {
                if Self::has_download_url(format) {
                    return false;
                }
                !Self::is_sabr_eligible(format)
            }
        }
    }

    /// Port of `c(wj6, truncated)`: drop when the content length is
    /// zero, or the format is truncated (`g3d.g`, computed here with
    /// the `kj3.b()` flag carried as `truncated_filter_enabled` —
    /// Kotlin default true), or per
    /// [`SabrFormatStrategy::should_remove`]. (The unsupported-type
    /// branch has no desktop signal — see the module doc.) The
    /// original's filterMediaItems computes `g3d.g` for every format
    /// BEFORE calling `c(...)`; the composition here is identical.
    pub fn should_drop(&self, format: &FormatOption, truncated_filter_enabled: bool) -> bool {
        if format.estimated_bytes == 0 {
            return true;
        }
        if Self::is_truncated_format(format, truncated_filter_enabled) {
            return true;
        }
        self.should_remove(format)
    }

    /// Port of `filterMediaItems(mediaItems, allowOnly360pResult)`:
    /// drop the parsed formats [`SabrFormatStrategy::should_drop`]
    /// rejects, returning the filtered info and the dropped formats'
    /// tags (the original returns the dropped truncated formats' tags;
    /// the desktop returns all dropped tags — the return value is
    /// diagnostic only in both).
    ///
    /// # Errors
    /// `ExtractionException` code 6 (ERR_PARSE) with the original's
    /// messages when no parsed format survives ("No valid media
    /// items") or, unless `allow_only_360p_result`, when the sole
    /// survivor is the 360p progressive format ("Only 360P item").
    /// (Kotlin throws; the Rust port returns `Err`.)
    pub fn filter_media_items(
        &self,
        info: &ExtractedMediaInfo,
        allow_only_360p_result: bool,
        truncated_filter_enabled: bool,
    ) -> ExtractResult<(ExtractedMediaInfo, Vec<String>)> {
        let has_parsed = info.all_formats.iter().any(|f| Self::is_parsed_format(f));
        if !has_parsed {
            // The original throws on a null/empty input list; the
            // desktop sweep already guarantees a non-empty format map
            // before this stage, so a list with no parsed formats is
            // passed through untouched instead.
            return Ok((info.clone(), Vec::new()));
        }
        let mut dropped_tags: Vec<String> = Vec::new();
        let mut kept: Vec<FormatOption> = Vec::new();
        for format in &info.all_formats {
            if Self::is_parsed_format(format)
                && self.should_drop(format, truncated_filter_enabled)
            {
                dropped_tags.push(if is_blank(&format.codec_standard) {
                    format.format_id.clone()
                } else {
                    format.codec_standard.clone()
                });
            } else {
                kept.push(format.clone());
            }
        }
        let kept_parsed: Vec<FormatOption> = kept
            .iter()
            .filter(|format| Self::is_parsed_format(format))
            .cloned()
            .collect();
        if kept_parsed.is_empty() {
            return Err(ExtractionException::new(
                ExtractError::Other,
                codes::ERR_PARSE,
                "No valid media items",
            ));
        }
        if !allow_only_360p_result && Self::is_only_360p_result(&kept_parsed) {
            return Err(ExtractionException::new(
                ExtractError::Other,
                codes::ERR_PARSE,
                "Only 360P item",
            ));
        }
        let mut filtered = info.clone();
        filtered.all_formats = kept;
        Ok((filtered, dropped_tags))
    }

    /// Port of `tryConvert(uj6)`: when the media info carries a
    /// serverAbrStreamingUrl, rewrite every convertible format's
    /// download/play URL to its SABR URL (see
    /// [`SabrFormatStrategy::build_sabr_url_for`]). The direct
    /// play/audio URLs are re-pointed when they named a converted
    /// format's old URL. (The original also marks the result
    /// `YtbLinkType.SABR`; the desktop model has no link-type field —
    /// [`SabrUrl::is_sabr_url`] on the URL is the dispatch signal,
    /// mirroring how the original's player dispatches on the
    /// descriptor.)
    pub fn try_convert(&self, info: ExtractedMediaInfo) -> ExtractedMediaInfo {
        if info.server_abr_streaming_url.is_empty() {
            return info;
        }
        let parsed: Vec<FormatOption> = info
            .all_formats
            .iter()
            .filter(|format| Self::is_parsed_format(format))
            .cloned()
            .collect();
        // Kotlin keys both maps by FormatOption value (data-class
        // equality); the Rust port keeps (original, converted) pairs
        // and looks up by value equality, which is the same outcome.
        let mut converted: Vec<(FormatOption, FormatOption)> = Vec::new();
        let mut url_rewrites: Vec<(String, String)> = Vec::new();
        for format in &info.all_formats {
            if !Self::is_parsed_format(format) || !self.should_convert_to_sabr_link(format) {
                continue;
            }
            let Some(sabr_url) = self.build_sabr_url_for(&info, format, &parsed) else {
                continue;
            };
            if let Some(old) = &format.download_url {
                url_rewrites.push((old.clone(), sabr_url.clone()));
            }
            let mut converted_format = format.clone();
            converted_format.download_url = Some(sabr_url.clone());
            converted_format.play_url = Some(sabr_url);
            converted.push((format.clone(), converted_format));
        }
        if converted.is_empty() {
            return info;
        }
        let convert = |format: &FormatOption| -> FormatOption {
            converted
                .iter()
                .find(|(original, _)| original == format)
                .map(|(_, replacement)| replacement.clone())
                .unwrap_or_else(|| format.clone())
        };
        let rewrite = |url: &Option<String>| -> Option<String> {
            url.as_ref().map(|old| {
                url_rewrites
                    .iter()
                    .find(|(from, _)| from == old)
                    .map(|(_, to)| to.clone())
                    .unwrap_or_else(|| old.clone())
            })
        };
        let all_formats: Vec<FormatOption> = info.all_formats.iter().map(convert).collect();
        let quick_video_formats: Vec<FormatOption> =
            info.quick_video_formats.iter().map(convert).collect();
        let quick_music_formats: Vec<FormatOption> =
            info.quick_music_formats.iter().map(convert).collect();
        let direct_play_url = rewrite(&info.direct_play_url);
        let direct_audio_url = rewrite(&info.direct_audio_url);
        ExtractedMediaInfo {
            all_formats,
            quick_video_formats,
            quick_music_formats,
            direct_play_url,
            direct_audio_url,
            ..info
        }
    }

    /// Port of `b(uj6, wj6, serverAbrStreamingUrl, items)`: build one
    /// format's SABR URL. The descriptor's ten fields, in the
    /// original's constructor order: the selected format's itag (the
    /// original passes `wj6.g()`, the format tag — for origin formats
    /// the tag IS the decimal itag, and `esb.d()` parses the field back
    /// as an int itag, so the desktop passes formatId), its
    /// lastModified, the media info's ustreamer config (playConfig),
    /// its videoId, the format's averageBitrate / contentLength /
    /// xtags, and the paired audio format's itag / lastModified /
    /// xtags triple.
    ///
    /// The paired audio is chosen by `oi9.d(mediaItem, items)` in the
    /// original, ported in Wave K4e as
    /// [`crate::sabr::paired_audio`] (the K4c approximation reused
    /// VideoAudioMuxPairing; that reuse is gone — VideoAudioMuxPairing
    /// remains only the section 4.4 download-mux pairing).
    ///
    /// Field-source notes: the desktop FormatOption carries
    /// averageBitrate only as abrKbps (x1000 restores the wire value
    /// the parser derived it from); contentLength is estimatedBytes,
    /// which the parser fills from the clen/contentLength keys and then
    /// mux-adjusts for video-only formats (video + best-audio bytes) —
    /// a recorded deviation from the original's per-format clen (see
    /// EXTRACTOR-IMPL.md, Wave K4c fix round 2).
    ///
    /// The Kotlin original returns a plain `String`; the Rust port
    /// returns `Option<String>` per the wave's assigned signature —
    /// the result is always `Some` today.
    pub fn build_sabr_url_for(
        &self,
        info: &ExtractedMediaInfo,
        format: &FormatOption,
        all_parsed: &[FormatOption],
    ) -> Option<String> {
        let paired = pick_paired_audio(format, all_parsed);
        let descriptor = SabrDescriptor {
            itag: format.format_id.clone(),
            last_modified: format.sabr_last_modified.clone(),
            play_config: info.sabr_ustreamer_config.clone(),
            video_id: parse_video_id(&info.url),
            average_bitrate: if format.abr_kbps > 0 {
                Some((i64::from(format.abr_kbps) * 1000).to_string())
            } else {
                None
            },
            content_length: if format.estimated_bytes > 0 {
                Some(format.estimated_bytes.to_string())
            } else {
                None
            },
            xtags: if is_blank(&format.sabr_xtags) {
                None
            } else {
                Some(format.sabr_xtags.clone())
            },
            audio_itag: paired.as_ref().map(|paired| paired.format_id.clone()),
            audio_last_modified: paired.as_ref().and_then(|paired| {
                if is_blank(&paired.sabr_last_modified) {
                    None
                } else {
                    Some(paired.sabr_last_modified.clone())
                }
            }),
            audio_xtags: paired.as_ref().and_then(|paired| {
                if is_blank(&paired.sabr_xtags) {
                    None
                } else {
                    Some(paired.sabr_xtags.clone())
                }
            }),
        };
        Some(SabrUrl::build_sabr_url(
            &info.server_abr_streaming_url,
            &descriptor,
        ))
    }

    /// A desktop parsed format: numeric itag (synthetic choices have textual ids).
    pub fn is_parsed_format(format: &FormatOption) -> bool {
        format.format_id.parse::<i32>().is_ok()
    }

    /// The codec-table entry a format resolves to, mirroring how the
    /// parser resolved it: the parser sets
    /// [`FormatOption::codec_standard`] to the resolved entry's tag, so
    /// the tag-exact entry ([`codec_table::for_tag`]) wins when the tag
    /// is present; otherwise (synthetic/test formats) the itag lookup
    /// ([`codec_table::for_itag`]) is used.
    pub fn codec_entry_for(format: &FormatOption) -> Option<YouTubeCodecInfo> {
        if !is_blank(&format.codec_standard) {
            if let Some(entry) = codec_table::for_tag(&format.codec_standard) {
                return Some(*entry);
            }
        }
        let itag = format.format_id.parse::<i32>().ok()?;
        codec_table::for_itag(itag).copied()
    }

    /// `wj6.i()` = the codec entry's `isSabrSupport()` (Wave K4e).
    pub fn is_sabr_eligible(format: &FormatOption) -> bool {
        Self::codec_entry_for(format).is_some_and(|entry| entry.sabr_support)
    }

    /// `g3d.g` over desktop carriers (Wave K4e; see AudioTrackLogic).
    pub fn is_truncated_format(format: &FormatOption, truncated_filter_enabled: bool) -> bool {
        AudioTrackLogic::is_truncated_format(format, truncated_filter_enabled)
    }

    /// The desktop `hasDownloadUrl(wj6)` equivalent (see the module doc).
    pub fn has_download_url(format: &FormatOption) -> bool {
        format
            .download_url
            .as_deref()
            .is_some_and(|url| !is_blank(url))
            || format.requires_decipher
    }

    /// The companion's `b(list)`: the result is exactly one format and
    /// it is MP4_360P (itag 18, the origin entry whose tag the original
    /// compares against YoutubeCodec.MP4_360P).
    pub fn is_only_360p_result(parsed_formats: &[FormatOption]) -> bool {
        parsed_formats.len() == 1 && parsed_formats[0].format_id == "18"
    }

    /// Port of the companion's `e(z, z2)`: resolve(dispatch, force).
    pub fn resolve(dispatch: bool, force: bool) -> SabrFormatStrategy {
        if dispatch {
            if force {
                SabrFormatStrategy::ForceSabr
            } else {
                SabrFormatStrategy::StableFallbackSabr
            }
        } else {
            SabrFormatStrategy::Disabled
        }
    }

    /// Port of the companion's `d(clientConfig, serverAbrStreamingUrl)`
    /// / `resolve(clientConfig, str)`, with the two host-side values
    /// the original reads from outside the client table taken as
    /// parameters (see the module doc): `force_sabr_flag` is the host's
    /// static SABR force flag (the original's Companion.b, Kotlin
    /// default false) and `host_sabr_support` is the host SABR-support
    /// check behind `ClientConfig.f()` (Kotlin default false on
    /// desktop). Rust has no default arguments, so both are explicit.
    pub fn resolve_for_client(
        client_config: Option<&YouTubeClientConfig>,
        server_abr_streaming_url: Option<&str>,
        force_sabr_flag: bool,
        host_sabr_support: bool,
    ) -> SabrFormatStrategy {
        let dispatch_sabr_link = force_sabr_flag
            || (client_config.is_some_and(|config| config.spec().use_sabr_link)
                && host_sabr_support);
        let dispatch = dispatch_sabr_link
            && server_abr_streaming_url.is_some_and(|url| !url.is_empty());
        Self::resolve(dispatch, force_sabr_flag)
    }

    /// Convenience for callers/tests: is `url` a SABR URL?
    pub fn is_sabr_url(url: Option<&str>) -> bool {
        SabrUrl::is_sabr_url(url)
    }
}

/// Kotlin `String.isBlank()`: empty or all-whitespace.
fn is_blank(value: &str) -> bool {
    value.trim().is_empty()
}

/// Video id from watch / youtu.be / shorts / live / embed / reel / v
/// URLs; `None` for non-video URLs. Mirror of
/// `YouTubeExtractor.parseVideoId` with the source's verbatim pattern
/// table — the same copy `signature.rs` carries for the decipherer's
/// player-URL fallback (that file's copy is private to it).
fn parse_video_id(url: &str) -> Option<String> {
    static PATTERNS: OnceLock<Vec<Regex>> = OnceLock::new();
    let patterns = PATTERNS.get_or_init(|| {
        vec![
            Regex::new(r"[?&]v=([A-Za-z0-9_-]{11})").expect("static video-id pattern 1"),
            Regex::new(r"youtu\.be/([A-Za-z0-9_-]{11})").expect("static video-id pattern 2"),
            Regex::new(r"/(?:shorts|live|embed|reel|v)/([A-Za-z0-9_-]{11})")
                .expect("static video-id pattern 3"),
        ]
    });
    for pattern in patterns {
        if let Some(captures) = pattern.captures(url) {
            return Some(captures[1].to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::streaming_parser::StreamingParser;
    use serde_json::{json, Value};

    // -- strategy at parser level (Kotlin SabrPlaybackIntegrationTests)

    fn player_response_json() -> Value {
        json!({
            "videoDetails": {
                "videoId": "dQw4w9WgXcQ",
                "title": "T",
                "author": "A",
                "lengthSeconds": "60"
            },
            "playabilityStatus": {"status": "OK"},
            "streamingData": {
                "serverAbrStreamingUrl": "https://example.test/videoplayback?expire=999&itag=0",
                "formats": [],
                "adaptiveFormats": [
                    {
                        "itag": 137,
                        "url": "https://example.test/v137?x=1",
                        "mimeType": "video/mp4",
                        "contentLength": "1000",
                        "averageBitrate": 2500000,
                        "lastModified": "111",
                        "xtags": "vxt",
                        "approxDurationMs": "60000"
                    },
                    {
                        "itag": 140,
                        "url": "https://example.test/a140?x=1",
                        "mimeType": "audio/mp4",
                        "contentLength": "200",
                        "averageBitrate": 128000,
                        "lastModified": "222",
                        "xtags": "axt",
                        "approxDurationMs": "60000"
                    }
                ]
            },
            "playerConfig": {"mediaCommonConfig": {"mediaUstreamerRequestConfig": {
                "videoPlaybackUstreamerConfig": "USTREAMER_B64"
            }}}
        })
    }

    #[test]
    fn parser_carries_sabr_fields_and_force_sabr_converts() {
        // The streaming parser's own tests already cover the info-level
        // fields (serverAbrStreamingUrl / ustreamer config) on a fixture
        // without per-format lastModified/xtags; the per-format SABR
        // fields and the force-SABR conversion are covered only here,
        // mirroring the Kotlin test.
        let response = player_response_json();
        let info = StreamingParser
            .parse_player_response(
                &response,
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
                YouTubeClientConfig::Visionos,
                "",
            )
            .expect("player response parses");
        assert_eq!(
            "https://example.test/videoplayback?expire=999&itag=0",
            info.server_abr_streaming_url
        );
        assert_eq!("USTREAMER_B64", info.sabr_ustreamer_config);
        let parsed137 = info
            .all_formats
            .iter()
            .find(|format| format.format_id == "137")
            .expect("itag 137 parsed");
        assert_eq!("111", parsed137.sabr_last_modified);
        assert_eq!("vxt", parsed137.sabr_xtags);

        let converted = SabrFormatStrategy::ForceSabr.try_convert(info.clone());
        let converted137 = converted
            .all_formats
            .iter()
            .find(|format| format.format_id == "137")
            .expect("itag 137 converted");
        assert!(SabrUrl::is_sabr_url(converted137.download_url.as_deref()));
        let descriptor = SabrUrl::new(converted137.download_url.as_deref().expect("sabr url"))
            .expect("converted url parses")
            .descriptor;
        assert_eq!("137", descriptor.itag);
        assert_eq!("111", descriptor.last_modified);
        assert_eq!(Some("vxt"), descriptor.xtags.as_deref());
        assert_eq!(Some("dQw4w9WgXcQ"), descriptor.video_id.as_deref());
        assert_eq!("USTREAMER_B64", descriptor.play_config);
        assert_eq!(Some("140"), descriptor.audio_itag.as_deref());
        assert_eq!(Some("222"), descriptor.audio_last_modified.as_deref());
        assert_eq!(Some("axt"), descriptor.audio_xtags.as_deref());
        // The descriptor's contentLength is the format's estimatedBytes,
        // which the desktop parser mux-adjusts for video-only formats
        // (video bytes + best audio bytes): 1000 + 200 = 1200 here. The
        // original carries the format's own clen; see EXTRACTOR-IMPL.md
        // K4c fix round 2 for the recorded deviation.
        assert_eq!(Some("1200"), descriptor.content_length.as_deref());

        let disabled = SabrFormatStrategy::Disabled.try_convert(info);
        assert_eq!(
            Some("https://example.test/v137?x=1"),
            disabled
                .all_formats
                .iter()
                .find(|format| format.format_id == "137")
                .expect("itag 137 unconverted")
                .download_url
                .as_deref()
        );
    }

    #[test]
    fn strategy_resolve_mirrors_original_decision_table() {
        // No host flag, no host support: DISABLED even for a SABR-capable client.
        assert_eq!(
            SabrFormatStrategy::Disabled,
            SabrFormatStrategy::resolve_for_client(
                Some(&YouTubeClientConfig::Desktop),
                Some("https://example.test/abr"),
                false,
                false,
            )
        );
        // useSabrLink client + host support + non-empty ABR URL: STABLE_FALLBACK.
        assert_eq!(
            SabrFormatStrategy::StableFallbackSabr,
            SabrFormatStrategy::resolve_for_client(
                Some(&YouTubeClientConfig::Desktop),
                Some("https://example.test/abr"),
                false,
                true,
            )
        );
        // The host force flag forces SABR (and dispatches on its own).
        assert_eq!(
            SabrFormatStrategy::ForceSabr,
            SabrFormatStrategy::resolve_for_client(
                Some(&YouTubeClientConfig::Mweb),
                Some("https://example.test/abr"),
                true,
                false,
            )
        );
        // No ABR URL: never dispatched.
        assert_eq!(
            SabrFormatStrategy::Disabled,
            SabrFormatStrategy::resolve_for_client(
                Some(&YouTubeClientConfig::Desktop),
                Some(""),
                false,
                true,
            )
        );
        // A client without useSabrLink does not dispatch on host support alone.
        assert_eq!(
            SabrFormatStrategy::Disabled,
            SabrFormatStrategy::resolve_for_client(
                Some(&YouTubeClientConfig::Mweb),
                Some("https://example.test/abr"),
                false,
                true,
            )
        );
    }
}
