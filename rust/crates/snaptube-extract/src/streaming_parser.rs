//! Streaming-data parser, ported from the Kotlin
//! `YouTubeStreamingParser.kt` (EXTRACTOR-RE.md §2.3).
//!
//! Formats come from `streamingData.formats[]` then
//! `streamingData.adaptiveFormats[]`, concatenated in that order. Format
//! identity (resolution/codec/container) is decided by the itag table
//! ([`crate::codec_table`]); unknown itags are dropped. SABR inputs are
//! recorded (`server_abr_streaming_url`, the playerConfig ustreamer
//! config, and per-format lastModified/xtags) — the conversion itself is
//! SabrFormatStrategy's, applied by YouTubeExtractor (K4c, later wave).
//!
//! Signature note: the Kotlin `parsePlayerResponse(response, pageUrl,
//! config, playerUrl = "")` takes **no** decipherer — cipher-carrying
//! formats are only flagged (`requires_decipher`, `signature_cipher`,
//! `encrypted_signature`, `signature_parameter`) and deciphering is a
//! later step owned by YouTubeExtractor. This port mirrors that exact
//! signature, so there is no decipher closure seam here.
//!
//! Cross-module seams used (both landed in this wave):
//! [`crate::codec_table::for_itag`] and
//! [`crate::audio_tracks::AudioTrackLogic::is_original_with_fallback`].
//!
//! Approximations vs the Kotlin source, both forced by the crate's
//! dependency set (no unicode-normalization crate is declared):
//! - `normalize_video_title` applies only the common-case slice of
//!   NFKC: fullwidth forms (U+FF01..=U+FF5E) fold to ASCII, U+3000 and
//!   U+00A0 fold to a plain space, and the Latin ligatures
//!   U+FB00..=U+FB06 expand. Other compatibility decompositions are
//!   identity here, as they are for plain ASCII titles.
//! - The 50-char truncation counts Unicode scalar values; Kotlin's
//!   `String.length`/`substring` count UTF-16 code units. They agree
//!   for all BMP text without surrogate pairs at the cut point.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use regex::Regex;
use serde_json::{Map, Value};

use crate::audio_tracks::AudioTrackLogic;
use crate::clients::YouTubeClientConfig;
use crate::codec_table::{for_itag, YouTubeCodecInfo};
use crate::error::{codes, ExtractError, ExtractResult, ExtractionException};
use crate::model::{ExtractedMediaInfo, FormatOption, MediaKind, SubtitleOption};

/// Port of the Kotlin `YouTubeStreamingParser` (stateless).
pub struct StreamingParser;

impl StreamingParser {
    /// `VideoInfo.MAX_TITLE_LENGTH` (§1.1).
    pub const MAX_TITLE_LENGTH: usize = 50;

    /// The `VideoInfo` title rule (§1.1): the stored title is
    /// NFKC-normalized, and `getTitle()` truncates it to
    /// [`Self::MAX_TITLE_LENGTH`] unless a feature flag is on. The
    /// Kotlin codebase has no such feature-flag concept (checked
    /// K5-D), so the truncation is applied unconditionally here, at
    /// the point the parser sets the info title. (NFKC is approximated
    /// as documented in the module header.)
    pub fn normalize_video_title(raw: &str) -> String {
        let normalized = nfkc_approx(raw);
        if normalized.chars().count() > Self::MAX_TITLE_LENGTH {
            normalized.chars().take(Self::MAX_TITLE_LENGTH).collect()
        } else {
            normalized
        }
    }

    /// Parse one Innertube player response into an
    /// [`ExtractedMediaInfo`].
    ///
    /// Playability mapping (§2.2): bot LOGIN_REQUIRED -> 101,
    /// age-gated -> 102, other LOGIN_REQUIRED -> 103, videoId mismatch
    /// / not playable -> 10, empty format map -> 11. (The extractor
    /// layer re-codes an empty/broken format list to 23,
    /// ERR_POTOKEN_EXPERIMENTS_BROKEN_FORMAT.)
    pub fn parse_player_response(
        &self,
        response: &Value,
        page_url: &str,
        config: YouTubeClientConfig,
        player_url: &str,
    ) -> ExtractResult<ExtractedMediaInfo> {
        let video_details = response.get("videoDetails").and_then(Value::as_object);
        let expected_video_id = extract_video_id(page_url);
        let response_video_id = video_details.and_then(|details| pstr(details, "videoId"));
        if let (Some(expected), Some(actual)) = (&expected_video_id, &response_video_id) {
            if expected != actual {
                return Err(ExtractionException::new(
                    ExtractError::Other,
                    codes::ERR_NOT_PLAYABLE,
                    format!(
                        "videoId mismatch: expected {expected}, response has {actual}"
                    ),
                ));
            }
        }

        check_playability(response, config)?;

        let streaming_data = response.get("streamingData").and_then(Value::as_object);
        let fmt_list = parse_fmt_list(response);
        let formats = parse_formats(streaming_data, &fmt_list, config, player_url);
        if formats.is_empty() {
            return Err(ExtractionException::new(
                ExtractError::Other,
                codes::ERR_VIDEO_STRICT,
                format!(
                    "empty format map for client {}",
                    config.extractor_type().to_ascii_uppercase()
                ),
            ));
        }

        // §1.1 title rule: NFKC-normalize + truncate to 50 (see
        // normalize_video_title; no feature flag exists in this codebase).
        let title = Self::normalize_video_title(
            video_details.and_then(|details| pstr(details, "title")).as_deref().unwrap_or(""),
        );
        let author = video_details
            .and_then(|details| pstr(details, "author"))
            .unwrap_or_default();
        // Kotlin computes isLive here (isLive || isLiveContent ||
        // isPostLiveDvr); ExtractedMediaInfo carries no is-live field,
        // so the value is computed for parity and not stored.
        let _is_live = video_details.is_some_and(|details| {
            pbool(details, "isLive") == Some(true)
                || pbool(details, "isLiveContent") == Some(true)
                || pbool(details, "isPostLiveDvr") == Some(true)
        });

        // Duration: first approxDurationMs rounded up (§2.3), else
        // videoDetails.lengthSeconds.
        let duration_sec = first_approx_duration_sec(streaming_data)
            .or_else(|| {
                video_details
                    .and_then(|details| pstr(details, "lengthSeconds"))
                    .and_then(|s| s.parse::<i64>().ok())
            })
            .unwrap_or(0);

        let video_id = response_video_id.or(expected_video_id).unwrap_or_default();
        let thumbnail = pick_thumbnail(video_details).unwrap_or_else(|| {
            if video_id.is_empty() {
                String::new()
            } else {
                format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg")
            }
        });

        let subtitles = parse_subtitles(response);

        let best_audio_bytes = formats
            .iter()
            .filter(|f| f.group == MediaKind::Audio && f.estimated_bytes > 0)
            .fold(None::<&FormatOption>, |best, f| match best {
                Some(current) if current.abr_kbps >= f.abr_kbps => Some(current),
                _ => Some(f),
            })
            .map(|f| f.estimated_bytes)
            .unwrap_or_else(|| estimate_bytes(duration_sec, 160));

        let quick_music = build_quick_music_formats(duration_sec, best_audio_bytes);
        let quick_video = build_quick_video_formats(duration_sec, best_audio_bytes, &formats);
        let all_formats = build_all_formats(duration_sec, best_audio_bytes, &formats);

        let direct_play_url = pick_direct_play_url(&formats);
        let direct_audio_url = pick_direct_audio_url(&formats);

        Ok(ExtractedMediaInfo {
            url: page_url.to_string(),
            title,
            channel_name: author,
            thumbnail_url: thumbnail,
            duration_sec,
            source_site: "YouTube".to_string(),
            quick_music_formats: quick_music,
            quick_video_formats: quick_video,
            all_formats,
            subtitles,
            direct_play_url,
            direct_audio_url,
            extractor_type: config.extractor_type().to_string(),
            server_abr_streaming_url: streaming_data
                .and_then(|data| pstr(data, "serverAbrStreamingUrl"))
                .unwrap_or_default(),
            dash_manifest_url: streaming_data
                .and_then(|data| pstr(data, "dashManifestUrl"))
                .unwrap_or_default(),
            hls_manifest_url: streaming_data
                .and_then(|data| pstr(data, "hlsManifestUrl"))
                .unwrap_or_default(),
            // §2.3: qf5.j(response, "playerConfig", "mediaCommonConfig",
            // "mediaUstreamerRequestConfig",
            // "videoPlaybackUstreamerConfig").
            sabr_ustreamer_config: parse_ustreamer_config(response),
            // signature_timestamp / visitor_data are grafted by
            // YouTubeExtractor, which owns the ytcfg snapshot.
            ..ExtractedMediaInfo::default()
        })
    }
}

// ------------------------------------------------------------------
// Playability (§2.2: correctErrorCodeByPlayabilityStatus)
// ------------------------------------------------------------------

fn check_playability(response: &Value, config: YouTubeClientConfig) -> ExtractResult<()> {
    let Some(ps) = response.get("playabilityStatus").and_then(Value::as_object) else {
        return Ok(());
    };
    let Some(status) = pstr(ps, "status") else {
        return Ok(());
    };
    if status == "OK" {
        return Ok(());
    }
    let reason = pstr(ps, "reason").unwrap_or_default();

    // Age-gated detection (§2.2).
    let reason_lower = reason.to_lowercase();
    let age_gated = ps.contains_key("desktopLegacyAgeGateReason")
        || status == "age_verification_required"
        || status == "age_check_required"
        || reason_lower.contains("confirm your age")
        || reason_lower.contains("age-restricted")
        || reason_lower.contains("inappropriate");
    if age_gated {
        return Err(ExtractionException::new(
            ExtractError::Other,
            codes::ERR_LOGIN_REQUIRED_AGE_GATED,
            format!("age-gated: {reason}"),
        ));
    }

    if status == "LOGIN_REQUIRED" {
        // Bot detection: errorScreen subreason with > 1 runs on a
        // BOT_DETECT_TYPES client, or a bot-matching reason (§2.2).
        let subreason_runs = ps
            .get("errorScreen")
            .and_then(Value::as_object)
            .and_then(|screen| screen.get("playerErrorMessageRenderer"))
            .and_then(Value::as_object)
            .and_then(|renderer| renderer.get("subreason"))
            .and_then(Value::as_object)
            .and_then(|subreason| subreason.get("runs"))
            .and_then(Value::as_array);
        let bot_by_runs =
            subreason_runs.is_some_and(|runs| runs.len() > 1) && config.is_bot_detect_type();
        let bot_by_reason =
            reason_lower.contains("not a bot") || reason_lower.contains("sign in to confirm");
        if bot_by_runs || bot_by_reason {
            return Err(ExtractionException::new(
                ExtractError::Other,
                codes::ERR_LOGIN_REQUIRED_BOT,
                format!("bot login required: {reason}"),
            ));
        }
        return Err(ExtractionException::new(
            ExtractError::Other,
            codes::ERR_LOGIN_REQUIRED_OTHER,
            format!("login required: {reason}"),
        ));
    }

    Err(ExtractionException::new(
        ExtractError::Other,
        codes::ERR_NOT_PLAYABLE,
        format!("not playable: status={status} reason={reason}"),
    ))
}

// ------------------------------------------------------------------
// Format parsing (§2.3: parseResponseFormatMap / parseMediaItem)
// ------------------------------------------------------------------

/// fmt_list: map of itag -> spec string; only the itag-36 "x180"
/// rewrite is consumed (§2.3).
fn parse_fmt_list(response: &Value) -> HashMap<String, String> {
    let mut out = HashMap::new();
    match response.get("fmt_list") {
        Some(Value::Object(map)) => {
            for (key, value) in map {
                if let Some(content) = primitive_content(value) {
                    out.insert(key.clone(), content);
                }
            }
        }
        Some(Value::Array(entries)) => {
            for entry in entries {
                let Some(pair) = entry.as_array() else { continue };
                let (Some(key), Some(value)) = (
                    pair.first().and_then(primitive_content),
                    pair.get(1).and_then(primitive_content),
                ) else {
                    continue;
                };
                out.insert(key, value);
            }
        }
        _ => {}
    }
    out
}

fn parse_formats(
    streaming_data: Option<&Map<String, Value>>,
    fmt_list: &HashMap<String, String>,
    config: YouTubeClientConfig,
    player_url: &str,
) -> Vec<FormatOption> {
    let Some(streaming_data) = streaming_data else {
        return Vec::new();
    };
    // formats[] then adaptiveFormats[], concatenated in that order (§2.3).
    let mut raw_objects: Vec<&Map<String, Value>> = Vec::new();
    for key in ["formats", "adaptiveFormats"] {
        if let Some(Value::Array(items)) = streaming_data.get(key) {
            for item in items {
                if let Some(obj) = item.as_object() {
                    raw_objects.push(obj);
                }
            }
        }
    }

    let mut seen_itags: HashSet<i32> = HashSet::new();
    let mut formats: Vec<FormatOption> = Vec::new();
    for obj in raw_objects {
        let flat = flatten_format(obj);
        let Some(parsed) = parse_media_item(&flat, fmt_list, config, player_url) else {
            continue;
        };
        let Ok(itag) = parsed.format_id.parse::<i32>() else {
            continue;
        };
        // Dedup by itag: first occurrence wins (§2.3).
        if seen_itags.insert(itag) {
            formats.push(parsed);
        }
    }
    formats
}

/// Flatten one format JSON object to a string map (§2.3: `m9d.G(obj)`).
/// A `cipher` key's value is additionally parsed as a query string and
/// merged in (existing keys win).
fn flatten_format(obj: &Map<String, Value>) -> HashMap<String, String> {
    let mut map: HashMap<String, String> = HashMap::new();
    for (key, value) in obj {
        match value {
            Value::Object(inner) => {
                if key == "audioTrack" {
                    // Parser.java's flattened map keeps the raw
                    // audioTrack JSON string under "audioTrack"
                    // (parseMediaItem tests it for q and parses it in
                    // fillAudioTrackInfo); the desktop additionally
                    // flattens the fields it consumes (K4e: r =
                    // audioIsDefault joins displayName / id).
                    map.insert("audioTrack".to_string(), value.to_string());
                    if let Some(name) = pstr(inner, "displayName") {
                        map.insert("audioTrackName".to_string(), name);
                    }
                    if let Some(id) = pstr(inner, "id") {
                        map.insert("audioTrackId".to_string(), id);
                    }
                    if let Some(is_default) = pstr(inner, "audioIsDefault") {
                        map.insert("audioIsDefault".to_string(), is_default);
                    }
                } else {
                    map.insert(key.clone(), value.to_string());
                }
            }
            // Kotlin's else branch: arrays are stored as their JSON
            // text; a JSON null primitive has no content and is skipped.
            Value::Array(_) => {
                map.insert(key.clone(), value.to_string());
            }
            Value::Null => {}
            _ => {
                if let Some(content) = primitive_content(value) {
                    map.insert(key.clone(), content);
                }
            }
        }
    }
    if let Some(cipher) = map.get("cipher").cloned() {
        for (key, value) in parse_query_string(&cipher) {
            map.entry(key).or_insert(value);
        }
    }
    map
}

fn parse_media_item(
    map: &HashMap<String, String>,
    fmt_list: &HashMap<String, String>,
    config: YouTubeClientConfig,
    player_url: &str,
) -> Option<FormatOption> {
    let mut itag = map.get("itag")?.parse::<i32>().ok()?;
    // itag 36 -> 1800 rewrite when fmt_list says 36 ends with "x180" (§2.3).
    if itag == 36 && fmt_list.get("36").is_some_and(|spec| spec.ends_with("x180")) {
        itag = 1800;
    }

    // Itag table decides identity; unknown itag => format dropped (§2.3).
    let codec: &YouTubeCodecInfo = for_itag(itag)?;

    // URL / cipher split (§2.3): `url` direct, else cipher/signatureCipher
    // is split on & and =, values URL-decoded, url extracted as base.
    let direct_url = map.get("url");
    let cipher_raw = map.get("signatureCipher").or_else(|| map.get("cipher"));
    let mut base_url: Option<String> = direct_url.cloned();
    let mut enc_sig: Option<String> =
        map.get("s").cloned().or_else(|| map.get("sig").cloned());
    let mut sig_param: Option<String> = map.get("sp").cloned();
    if direct_url.is_none() {
        if let Some(cipher) = cipher_raw {
            let parts = parse_query_string(cipher);
            base_url = parts.get("url").cloned();
            enc_sig = parts
                .get("s")
                .cloned()
                .or_else(|| parts.get("sig").cloned())
                .or(enc_sig);
            sig_param = parts.get("sp").cloned().or(sig_param);
        }
    }
    let sig_param_final: String = match sig_param {
        Some(param) if !param.trim().is_empty() => param,
        _ => "sig".to_string(),
    };
    let has_cipher = cipher_raw.is_some();

    let size_bytes = map
        .get("clen")
        .or_else(|| map.get("contentLength"))
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);
    let bitrate = map
        .get("averageBitrate")
        .or_else(|| map.get("bitrate"))
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(0);
    let abr_kbps = if codec.kind == MediaKind::Audio {
        if codec.bitrate_kbps > 0 {
            codec.bitrate_kbps
        } else {
            bitrate / 1000
        }
    } else {
        bitrate / 1000
    };
    let height = if codec.height > 0 {
        codec.height
    } else {
        map.get("height")
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or(0)
    };
    let fps = if codec.fps > 0 { codec.fps } else { 0 };

    let is_video_only = codec.kind == MediaKind::Video
        && (codec.acodec.trim().is_empty() || codec.acodec == "none");
    let selector = if is_video_only {
        format!("{itag}+bestaudio[ext=m4a]/{itag}+bestaudio/{itag}")
    } else {
        itag.to_string()
    };

    // Native carriage (§2.3 + task contract): direct URL only when
    // present and no cipher; cipher-carrying formats wait for the
    // decipher step (K2).
    let download_url: Option<String> = if has_cipher { None } else { base_url.clone() };

    let container_upper = codec.container.to_uppercase();
    let title = if codec.kind == MediaKind::Audio {
        if abr_kbps > 0 {
            format!("{container_upper} {abr_kbps}kbps")
        } else {
            format!("{container_upper} Audio")
        }
    } else {
        let res = if height > 0 {
            format!("{height}p")
        } else {
            "Video".to_string()
        };
        let fps_suffix = if fps > 30 {
            format!("{fps}fps")
        } else {
            String::new()
        };
        format!("{res}{fps_suffix} ({container_upper})")
    };

    let mut subtitle = container_upper.clone();
    if !codec.vcodec.trim().is_empty() && codec.vcodec != "none" {
        subtitle.push_str(" \u{2022} ");
        subtitle.push_str(codec_part(codec.vcodec));
    }
    if !codec.acodec.trim().is_empty() && codec.acodec != "none" {
        subtitle.push_str(" \u{2022} ");
        subtitle.push_str(codec_part(codec.acodec));
    }
    if let Some(track_name) = map.get("audioTrackName") {
        subtitle.push_str(" \u{2022} ");
        subtitle.push_str(track_name);
    }

    Some(FormatOption {
        format_id: itag.to_string(),
        title,
        subtitle,
        group: codec.kind,
        container: codec.container.to_string(),
        resolution: if height > 0 {
            format!("{height}p")
        } else {
            String::new()
        },
        height,
        fps,
        vcodec: codec.vcodec.to_string(),
        acodec: codec.acodec.to_string(),
        abr_kbps,
        estimated_bytes: size_bytes,
        yt_dlp_selector: selector,
        audio_language: map.get("audioTrackName").cloned().unwrap_or_default(),
        download_url: download_url.clone(),
        play_url: download_url,
        mime_type: map.get("mimeType").cloned().unwrap_or_default(),
        origin_tag: itag,
        codec_standard: codec.tag.to_string(),
        expire_time_epoch_sec: base_url
            .as_deref()
            .and_then(|url| query_param(url, "expire"))
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(-1),
        signature_cipher: if has_cipher {
            cipher_raw.cloned().unwrap_or_default()
        } else {
            String::new()
        },
        signature_parameter: if has_cipher {
            sig_param_final
        } else {
            String::new()
        },
        encrypted_signature: if has_cipher {
            enc_sig.unwrap_or_default()
        } else {
            String::new()
        },
        player_url: player_url.to_string(),
        requires_decipher: has_cipher,
        native_extractor_type: config.extractor_type().to_string(),
        // §2.3 parseMediaItem: wj6.g = map "lastModified"
        // (Format.Fields.LAST_MODIFIED), wj6.n = map "xtags", copied
        // verbatim as strings.
        sabr_last_modified: map.get("lastModified").cloned().unwrap_or_default(),
        sabr_xtags: map.get("xtags").cloned().unwrap_or_default(),
        // wj6 q/r/t (Wave K4e, §8.2): q = the flattened map carries an
        // "audioTrack" entry at all; r = fillAudioTrackInfo's
        // audioIsDefault out of that JSON; t = g3d.d(g3d.i(n, c)), set
        // only when an audioTrack entry exists.
        audio_track_member: map.contains_key("audioTrack"),
        audio_is_default: map.get("audioIsDefault").map(String::as_str) == Some("true"),
        audio_is_original: map.contains_key("audioTrack")
            && AudioTrackLogic::is_original_with_fallback(
                map.get("xtags").map(String::as_str),
                base_url.as_deref(),
            ),
        ..FormatOption::default()
    })
}

/// playerConfig.mediaCommonConfig.mediaUstreamerRequestConfig
/// .videoPlaybackUstreamerConfig (§2.3).
fn parse_ustreamer_config(response: &Value) -> String {
    let request_config = response
        .get("playerConfig")
        .and_then(Value::as_object)
        .and_then(|config| config.get("mediaCommonConfig"))
        .and_then(Value::as_object)
        .and_then(|config| config.get("mediaUstreamerRequestConfig"))
        .and_then(Value::as_object);
    request_config
        .and_then(|config| pstr(config, "videoPlaybackUstreamerConfig"))
        .unwrap_or_default()
}

// ------------------------------------------------------------------
// Non-format streamingData / videoDetails / captions (§2.3)
// ------------------------------------------------------------------

fn first_approx_duration_sec(streaming_data: Option<&Map<String, Value>>) -> Option<i64> {
    let streaming_data = streaming_data?;
    for key in ["formats", "adaptiveFormats"] {
        let Some(Value::Array(items)) = streaming_data.get(key) else {
            continue;
        };
        for item in items {
            let Some(obj) = item.as_object() else { continue };
            let Some(ms) = pstr(obj, "approxDurationMs")
                .and_then(|s| s.parse::<i64>().ok())
            else {
                continue;
            };
            return Some((ms as f64 / 1000.0).ceil() as i64);
        }
    }
    None
}

fn pick_thumbnail(video_details: Option<&Map<String, Value>>) -> Option<String> {
    let thumbs = video_details?
        .get("thumbnail")
        .and_then(Value::as_object)?
        .get("thumbnails")
        .and_then(Value::as_array)?;
    thumbs
        .last()
        .and_then(Value::as_object)
        .and_then(|thumb| pstr(thumb, "url"))
}

fn parse_subtitles(response: &Value) -> Vec<SubtitleOption> {
    let tracklist = response
        .get("captions")
        .and_then(Value::as_object)
        .and_then(|captions| captions.get("playerCaptionsTracklistRenderer"))
        .and_then(Value::as_object);
    let Some(tracks) = tracklist
        .and_then(|list| list.get("captionTracks"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for el in tracks {
        let Some(track) = el.as_object() else { continue };
        let Some(lang) = pstr(track, "languageCode") else {
            continue;
        };
        let name_obj = track.get("name").and_then(Value::as_object);
        let name = name_obj
            .and_then(|obj| pstr(obj, "simpleText"))
            .or_else(|| {
                name_obj
                    .and_then(|obj| obj.get("runs"))
                    .and_then(Value::as_array)
                    .and_then(|runs| runs.first())
                    .and_then(Value::as_object)
                    .and_then(|run| pstr(run, "text"))
            })
            .unwrap_or_else(|| lang.clone());
        out.push(SubtitleOption {
            language_code: lang,
            language_name: name,
            is_auto_generated: pstr(track, "kind").as_deref() == Some("asr"),
        });
    }
    out
}

// ------------------------------------------------------------------
// Direct URLs + quick/all format construction (mirrors YtDlpService)
// ------------------------------------------------------------------

fn pick_direct_play_url(formats: &[FormatOption]) -> Option<String> {
    let mut progressive: Vec<&FormatOption> = formats
        .iter()
        .filter(|f| {
            f.group == MediaKind::Video
                && !f.acodec.trim().is_empty()
                && f.acodec != "none"
                && f.download_url
                    .as_deref()
                    .is_some_and(|url| !url.trim().is_empty())
                && (f.container == "mp4" || f.container == "webm")
        })
        .collect();
    progressive.sort_by(|a, b| {
        (b.container == "mp4")
            .cmp(&(a.container == "mp4"))
            .then_with(|| {
                b.vcodec
                    .to_lowercase()
                    .contains("avc")
                    .cmp(&a.vcodec.to_lowercase().contains("avc"))
            })
            .then_with(|| b.height.min(1080).cmp(&a.height.min(1080)))
    });
    progressive.first().and_then(|f| f.download_url.clone())
}

fn pick_direct_audio_url(formats: &[FormatOption]) -> Option<String> {
    let mut audio: Vec<&FormatOption> = formats
        .iter()
        .filter(|f| {
            f.group == MediaKind::Audio
                && f.download_url
                    .as_deref()
                    .is_some_and(|url| !url.trim().is_empty())
        })
        .collect();
    audio.sort_by(|a, b| {
        (b.container == "m4a")
            .cmp(&(a.container == "m4a"))
            .then_with(|| b.abr_kbps.cmp(&a.abr_kbps))
    });
    audio.first().and_then(|f| f.download_url.clone())
}

fn build_quick_music_formats(duration_sec: i64, best_audio_bytes: i64) -> Vec<FormatOption> {
    let fast_size = if best_audio_bytes > 0 {
        best_audio_bytes
    } else {
        estimate_bytes(duration_sec, 128)
    };
    vec![
        FormatOption {
            format_id: "quick_fast_audio".to_string(),
            title: "Fast".to_string(),
            subtitle: "M4A / Opus native audio".to_string(),
            group: MediaKind::Audio,
            container: "m4a".to_string(),
            abr_kbps: 128,
            estimated_bytes: fast_size,
            is_quick_option: true,
            yt_dlp_selector: "bestaudio[ext=m4a]/bestaudio".to_string(),
            ..FormatOption::default()
        },
        FormatOption {
            format_id: "quick_classic_mp3".to_string(),
            title: "Classic MP3".to_string(),
            subtitle: "MP3 192kbps with cover & ID3 tags".to_string(),
            group: MediaKind::Audio,
            container: "mp3".to_string(),
            abr_kbps: 192,
            estimated_bytes: estimate_bytes(duration_sec, 192),
            is_classic_mp3: true,
            is_quick_option: true,
            yt_dlp_selector: "bestaudio/best".to_string(),
            ..FormatOption::default()
        },
    ]
}

fn build_quick_video_formats(
    duration_sec: i64,
    best_audio_bytes: i64,
    formats: &[FormatOption],
) -> Vec<FormatOption> {
    let size360 = formats
        .iter()
        .filter(|f| f.group == MediaKind::Video && (300..=400).contains(&f.height))
        .fold(None::<&FormatOption>, |best, f| match best {
            Some(current) if current.estimated_bytes >= f.estimated_bytes => Some(current),
            _ => Some(f),
        })
        .map(|f| {
            if f.estimated_bytes > 0 {
                f.estimated_bytes
            } else {
                estimate_bytes(duration_sec, 500)
            }
        })
        .unwrap_or_else(|| estimate_bytes(duration_sec, 500));
    let size720 = formats
        .iter()
        .filter(|f| f.group == MediaKind::Video && (650..=760).contains(&f.height))
        .fold(None::<&FormatOption>, |best, f| match best {
            Some(current) if current.estimated_bytes >= f.estimated_bytes => Some(current),
            _ => Some(f),
        })
        .map(|f| {
            let base = if f.acodec == "none" || f.acodec.trim().is_empty() {
                f.estimated_bytes + best_audio_bytes
            } else {
                f.estimated_bytes
            };
            if base > 0 {
                base
            } else {
                estimate_bytes(duration_sec, 1300)
            }
        })
        .unwrap_or_else(|| estimate_bytes(duration_sec, 1300));
    vec![
        FormatOption {
            format_id: "quick_360p".to_string(),
            title: "Fast (360p)".to_string(),
            subtitle: "MP4 \u{2022} Lightweight playback".to_string(),
            group: MediaKind::Video,
            container: "mp4".to_string(),
            resolution: "360p".to_string(),
            height: 360,
            estimated_bytes: size360,
            is_quick_option: true,
            yt_dlp_selector: "bestvideo[height<=360][ext=mp4]+bestaudio[ext=m4a]/best[height<=360][ext=mp4]/best[height<=360]".to_string(),
            ..FormatOption::default()
        },
        FormatOption {
            format_id: "quick_720p".to_string(),
            title: "High quality (720p)".to_string(),
            subtitle: "MP4 \u{2022} HD Video + Audio".to_string(),
            group: MediaKind::Video,
            container: "mp4".to_string(),
            resolution: "720p".to_string(),
            height: 720,
            estimated_bytes: size720,
            is_quick_option: true,
            yt_dlp_selector: "bestvideo[height<=720][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=720]+bestaudio/best[height<=720]".to_string(),
            ..FormatOption::default()
        },
    ]
}

fn build_all_formats(
    duration_sec: i64,
    best_audio_bytes: i64,
    parsed: &[FormatOption],
) -> Vec<FormatOption> {
    let mut audio_choices: Vec<FormatOption> = vec![
        FormatOption {
            format_id: "all_mp3_128".to_string(),
            title: "MP3 128K".to_string(),
            subtitle: "MP3 \u{2022} Standard music".to_string(),
            group: MediaKind::Audio,
            container: "mp3".to_string(),
            abr_kbps: 128,
            estimated_bytes: estimate_bytes(duration_sec, 128),
            is_classic_mp3: true,
            yt_dlp_selector: "bestaudio/best".to_string(),
            ..FormatOption::default()
        },
        FormatOption {
            format_id: "all_mp3_192".to_string(),
            title: "MP3 192K".to_string(),
            subtitle: "MP3 \u{2022} Classic SnapTube quality".to_string(),
            group: MediaKind::Audio,
            container: "mp3".to_string(),
            abr_kbps: 192,
            estimated_bytes: estimate_bytes(duration_sec, 192),
            is_classic_mp3: true,
            yt_dlp_selector: "bestaudio/best".to_string(),
            ..FormatOption::default()
        },
        FormatOption {
            format_id: "all_mp3_320".to_string(),
            title: "MP3 320K".to_string(),
            subtitle: "MP3 \u{2022} Studio high bitrate".to_string(),
            group: MediaKind::Audio,
            container: "mp3".to_string(),
            abr_kbps: 320,
            estimated_bytes: estimate_bytes(duration_sec, 320),
            is_classic_mp3: true,
            yt_dlp_selector: "bestaudio/best".to_string(),
            ..FormatOption::default()
        },
    ];

    let mut parsed_audio: Vec<&FormatOption> = parsed
        .iter()
        .filter(|f| f.group == MediaKind::Audio)
        .collect();
    parsed_audio.sort_by(|a, b| b.abr_kbps.cmp(&a.abr_kbps));
    let mut seen_audio: HashSet<String> = HashSet::new();
    for format in parsed_audio {
        let key = format!(
            "{}_{}_{}",
            format.container, format.abr_kbps, format.audio_language
        );
        if seen_audio.insert(key) {
            audio_choices.push(format.clone());
            if audio_choices.len() - 3 >= 5 {
                break;
            }
        }
    }

    let mut video_choices: Vec<FormatOption> = parsed
        .iter()
        .filter(|f| f.group == MediaKind::Video && f.height > 0)
        .map(|v| {
            let mut adjusted = v.clone();
            if (v.acodec == "none" || v.acodec.trim().is_empty()) && v.estimated_bytes > 0 {
                adjusted.estimated_bytes = v.estimated_bytes + best_audio_bytes;
            }
            adjusted
        })
        .collect();
    video_choices.sort_by(|a, b| {
        b.height
            .cmp(&a.height)
            .then_with(|| b.fps.cmp(&a.fps))
            .then_with(|| (a.container != "mp4").cmp(&(b.container != "mp4")))
    });
    let mut seen_video: HashSet<String> = HashSet::new();
    video_choices.retain(|f| {
        seen_video.insert(format!("{}_{}_{}", f.height, f.fps, f.container))
    });

    audio_choices.extend(video_choices);
    audio_choices
}

// ------------------------------------------------------------------
// Small helpers
// ------------------------------------------------------------------

fn video_id_regex() -> &'static Regex {
    static VIDEO_ID_REGEX: OnceLock<Regex> = OnceLock::new();
    VIDEO_ID_REGEX.get_or_init(|| {
        Regex::new(
            r"[?&]v=([A-Za-z0-9_-]{11})|youtu\.be/([A-Za-z0-9_-]{11})|/(?:shorts|live|embed|reel)/([A-Za-z0-9_-]{11})",
        )
        .expect("video id regex is valid")
    })
}

fn extract_video_id(url: &str) -> Option<String> {
    let captures = video_id_regex().captures(url)?;
    (1..=3)
        .filter_map(|group| captures.get(group))
        .map(|m| m.as_str())
        .find(|s| !s.is_empty())
        .map(str::to_string)
}

fn parse_query_string(qs: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for pair in qs.split('&') {
        if pair.is_empty() {
            continue;
        }
        match pair.split_once('=') {
            Some((key, value)) => {
                out.insert(url_decode(key), url_decode(value));
            }
            None => {
                out.insert(url_decode(pair), String::new());
            }
        }
    }
    out
}

fn query_param(url: &str, name: &str) -> Option<String> {
    let qs = url.split_once('?')?.1;
    if qs.is_empty() {
        return None;
    }
    parse_query_string(qs).get(name).cloned()
}

/// Port of `URLDecoder.decode(s, "UTF-8")` with the Kotlin
/// `runCatching { ... }.getOrDefault(s)` wrapper: any decoding failure
/// (a malformed `%` escape) returns the input unchanged.
fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' => {
                if i + 2 >= bytes.len() {
                    return s.to_string();
                }
                let (Some(hi), Some(lo)) = (
                    hex_value(bytes[i + 1]),
                    hex_value(bytes[i + 2]),
                ) else {
                    return s.to_string();
                };
                out.push(hi * 16 + lo);
                i += 3;
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn estimate_bytes(duration_sec: i64, kbps: i32) -> i64 {
    if duration_sec <= 0 || kbps <= 0 {
        return 0;
    }
    (duration_sec * i64::from(kbps) * 1000) / 8
}

/// Kotlin `JsonPrimitive.contentOrNull`: strings verbatim, numbers and
/// booleans in their literal form, JSON null / objects / arrays -> None.
fn primitive_content(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// Kotlin `JsonObject.pstr(key)`: `this[key]?.jsonPrimitive?.contentOrNull`
/// inside a `runCatching`, so non-primitive values yield None.
fn pstr(obj: &Map<String, Value>, key: &str) -> Option<String> {
    obj.get(key).and_then(primitive_content)
}

/// Kotlin `JsonObject.pbool(key)`: the primitive content parsed with
/// `toBooleanStrictOrNull` — only JSON booleans and the exact strings
/// "true"/"false" yield a value.
fn pbool(obj: &Map<String, Value>, key: &str) -> Option<bool> {
    match obj.get(key) {
        Some(Value::Bool(b)) => Some(*b),
        Some(Value::String(s)) => match s.as_str() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

/// Kotlin `codec.vcodec.substringBefore('.')` / acodec equivalent.
fn codec_part(codec: &str) -> &str {
    codec.split('.').next().unwrap_or(codec)
}

/// The common-case slice of NFKC documented in the module header.
fn nfkc_approx(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\u{ff01}'..='\u{ff5e}' => {
                let folded = char::from_u32(ch as u32 - 0xfee0).unwrap_or(ch);
                out.push(folded);
            }
            '\u{3000}' | '\u{00a0}' => out.push(' '),
            '\u{fb00}' => out.push_str("ff"),
            '\u{fb01}' => out.push_str("fi"),
            '\u{fb02}' => out.push_str("fl"),
            '\u{fb03}' => out.push_str("ffi"),
            '\u{fb04}' => out.push_str("ffl"),
            '\u{fb05}' | '\u{fb06}' => out.push_str("st"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const WATCH_URL: &str = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";

    fn parse(response: Value) -> ExtractResult<ExtractedMediaInfo> {
        StreamingParser.parse_player_response(
            &response,
            WATCH_URL,
            YouTubeClientConfig::Desktop,
            "",
        )
    }

    fn parse_with(
        response: Value,
        config: YouTubeClientConfig,
    ) -> ExtractResult<ExtractedMediaInfo> {
        StreamingParser.parse_player_response(&response, WATCH_URL, config, "")
    }

    /// Player-response fixture mirroring the Kotlin
    /// `YouTubeExtractorTests.playerResponseJson` fixture (itags 18 +
    /// 140, each with a `contentLength` and `approxDurationMs`), extended
    /// with thumbnails, captions and the SABR ustreamer config.
    fn normal_response() -> Value {
        json!({
            "playabilityStatus": {"status": "OK"},
            "videoDetails": {
                "videoId": "dQw4w9WgXcQ",
                "title": "Some Title",
                "author": "Some Author",
                "lengthSeconds": "10",
                "isLive": false,
                "isLiveContent": false,
                "isPostLiveDvr": false,
                "thumbnail": {"thumbnails": [
                    {"url": "https://i.ytimg.com/vi/dQw4w9WgXcQ/default.jpg"},
                    {"url": "https://i.ytimg.com/vi/dQw4w9WgXcQ/maxres.jpg"}
                ]}
            },
            "streamingData": {
                "formats": [
                    {"itag": 18, "url": "https://example.com/videoplayback?itag=18&expire=2000000000", "contentLength": "1000000", "approxDurationMs": "10000"}
                ],
                "adaptiveFormats": [
                    {"itag": 140, "url": "https://example.com/videoplayback?itag=140", "contentLength": "200000", "approxDurationMs": "10000"}
                ],
                "serverAbrStreamingUrl": "https://example.com/sabr",
                "dashManifestUrl": "https://example.com/dash.mpd",
                "hlsManifestUrl": "https://example.com/hls.m3u8"
            },
            "captions": {"playerCaptionsTracklistRenderer": {"captionTracks": [
                {"languageCode": "en", "name": {"simpleText": "English"}},
                {"languageCode": "en", "name": {"runs": [{"text": "English (auto)"}]}, "kind": "asr"},
                {"name": {"simpleText": "No language code"}}
            ]}},
            "playerConfig": {"mediaCommonConfig": {"mediaUstreamerRequestConfig": {
                "videoPlaybackUstreamerConfig": "USTREAMER_B64"
            }}}
        })
    }

    #[test]
    fn normalize_video_title_truncates_and_folds() {
        assert_eq!(50, StreamingParser::MAX_TITLE_LENGTH);
        let long = "a".repeat(60);
        let normalized = StreamingParser::normalize_video_title(&long);
        assert_eq!(50, normalized.chars().count());
        assert_eq!("a".repeat(50), normalized);
        assert_eq!(
            "Short title",
            StreamingParser::normalize_video_title("Short title")
        );
        // NFKC common case: fullwidth letters fold to ASCII.
        assert_eq!(
            "ABC 123",
            StreamingParser::normalize_video_title("\u{ff21}\u{ff22}\u{ff23}\u{3000}123")
        );
    }

    #[test]
    fn normal_response_fields_formats_and_subtitles() {
        let info = parse(normal_response()).expect("parse succeeds");
        assert_eq!(WATCH_URL, info.url);
        assert_eq!("Some Title", info.title);
        assert_eq!("Some Author", info.channel_name);
        assert_eq!(10, info.duration_sec);
        assert_eq!(
            "https://i.ytimg.com/vi/dQw4w9WgXcQ/maxres.jpg",
            info.thumbnail_url
        );
        assert_eq!("YouTube", info.source_site);
        assert_eq!("desktop", info.extractor_type);
        assert_eq!("https://example.com/sabr", info.server_abr_streaming_url);
        assert_eq!("https://example.com/dash.mpd", info.dash_manifest_url);
        assert_eq!("https://example.com/hls.m3u8", info.hls_manifest_url);
        assert_eq!("USTREAMER_B64", info.sabr_ustreamer_config);

        // Subtitles: the track without a languageCode is dropped; the
        // runs-based name and the asr flag are honoured.
        assert_eq!(2, info.subtitles.len());
        assert_eq!("en", info.subtitles[0].language_code);
        assert_eq!("English", info.subtitles[0].language_name);
        assert!(!info.subtitles[0].is_auto_generated);
        assert_eq!("English (auto)", info.subtitles[1].language_name);
        assert!(info.subtitles[1].is_auto_generated);

        // All formats: 3 synthetic MP3 choices, then parsed audio
        // (abr desc), then parsed video (height desc).
        let ids: Vec<&str> = info
            .all_formats
            .iter()
            .map(|f| f.format_id.as_str())
            .collect();
        assert_eq!(
            vec!["all_mp3_128", "all_mp3_192", "all_mp3_320", "140", "18"],
            ids
        );

        let audio = &info.all_formats[3];
        assert_eq!(MediaKind::Audio, audio.group);
        assert_eq!("M4A 128kbps", audio.title);
        assert_eq!(128, audio.abr_kbps);
        assert_eq!(200_000, audio.estimated_bytes);
        assert_eq!(
            Some("https://example.com/videoplayback?itag=140"),
            audio.download_url.as_deref()
        );

        let video = &info.all_formats[4];
        assert_eq!(MediaKind::Video, video.group);
        assert_eq!("360p (MP4)", video.title);
        assert_eq!("MP4", video.subtitle);
        assert_eq!("360p", video.resolution);
        assert_eq!(360, video.height);
        // Video-only (codec table acodec is blank): mux selector, and
        // the all-formats copy adds the best audio bytes.
        assert_eq!(
            "18+bestaudio[ext=m4a]/18+bestaudio/18",
            video.yt_dlp_selector
        );
        assert_eq!(1_200_000, video.estimated_bytes);
        assert_eq!(2_000_000_000, video.expire_time_epoch_sec);
        assert!(!video.requires_decipher);

        // Direct URLs: no progressive format exists (the codec table
        // carries no acodec for itag 18), so play is None; audio is the
        // itag-140 URL.
        assert_eq!(None, info.direct_play_url);
        assert_eq!(
            Some("https://example.com/videoplayback?itag=140"),
            info.direct_audio_url.as_deref()
        );
    }

    #[test]
    fn normal_response_quick_formats() {
        let info = parse(normal_response()).expect("parse succeeds");

        let music = &info.quick_music_formats;
        assert_eq!(2, music.len());
        assert_eq!("quick_fast_audio", music[0].format_id);
        assert_eq!(200_000, music[0].estimated_bytes);
        assert_eq!(128, music[0].abr_kbps);
        assert!(music[0].is_quick_option);
        assert_eq!("quick_classic_mp3", music[1].format_id);
        assert_eq!(240_000, music[1].estimated_bytes);
        assert!(music[1].is_classic_mp3);

        let video = &info.quick_video_formats;
        assert_eq!(2, video.len());
        assert_eq!("quick_360p", video[0].format_id);
        assert_eq!(1_000_000, video[0].estimated_bytes);
        assert_eq!("quick_720p", video[1].format_id);
        // No 720p format in the response: estimate at 1300 kbps.
        assert_eq!(1_625_000, video[1].estimated_bytes);
    }

    #[test]
    fn long_title_is_truncated_in_response() {
        let mut response = normal_response();
        response["videoDetails"]["title"] = json!("T".repeat(80));
        let info = parse(response).expect("parse succeeds");
        assert_eq!("T".repeat(50), info.title);
    }

    #[test]
    fn duration_falls_back_to_length_seconds_and_thumbnail_to_hqdefault() {
        let mut response = normal_response();
        response["streamingData"]["formats"][0]
            .as_object_mut()
            .expect("format object")
            .remove("approxDurationMs");
        response["streamingData"]["adaptiveFormats"][0]
            .as_object_mut()
            .expect("format object")
            .remove("approxDurationMs");
        response["videoDetails"]
            .as_object_mut()
            .expect("details object")
            .remove("thumbnail");
        let info = parse(response).expect("parse succeeds");
        assert_eq!(10, info.duration_sec);
        assert_eq!(
            "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg",
            info.thumbnail_url
        );
    }

    #[test]
    fn video_id_mismatch_is_not_playable() {
        let mut response = normal_response();
        response["videoDetails"]["videoId"] = json!("abc123XYZ09");
        let err = parse(response).expect_err("mismatch must fail");
        assert_eq!(codes::ERR_NOT_PLAYABLE, err.code);
        assert_eq!(10, err.code);
        assert!(err.message.contains("videoId mismatch"), "{}", err.message);
    }

    #[test]
    fn playability_age_gated_by_reason() {
        let response = json!({
            "playabilityStatus": {
                "status": "LOGIN_REQUIRED",
                "reason": "This video is age-restricted"
            }
        });
        let err = parse(response).expect_err("age gate must fail");
        assert_eq!(codes::ERR_LOGIN_REQUIRED_AGE_GATED, err.code);
        assert_eq!(102, err.code);
    }

    #[test]
    fn playability_age_gated_by_status() {
        let response = json!({
            "playabilityStatus": {"status": "age_check_required", "reason": ""}
        });
        let err = parse(response).expect_err("age gate must fail");
        assert_eq!(102, err.code);
    }

    #[test]
    fn playability_login_required_bot_by_reason() {
        let response = json!({
            "playabilityStatus": {
                "status": "LOGIN_REQUIRED",
                "reason": "Sign in to confirm you're not a bot"
            }
        });
        let err = parse(response).expect_err("bot gate must fail");
        assert_eq!(codes::ERR_LOGIN_REQUIRED_BOT, err.code);
        assert_eq!(101, err.code);
    }

    #[test]
    fn playability_login_required_bot_by_subreason_runs_only_on_bot_clients() {
        let response = json!({
            "playabilityStatus": {
                "status": "LOGIN_REQUIRED",
                "reason": "Please sign in",
                "errorScreen": {"playerErrorMessageRenderer": {
                    "subreason": {"runs": [{"text": "a"}, {"text": "b"}]}
                }}
            }
        });
        // DESKTOP is a BOT_DETECT_TYPES client: >1 runs means bot.
        let err = parse_with(response.clone(), YouTubeClientConfig::Desktop)
            .expect_err("bot gate must fail");
        assert_eq!(101, err.code);
        // TV_API is not: the same response is a plain login requirement.
        let err = parse_with(response, YouTubeClientConfig::TvApi)
            .expect_err("login gate must fail");
        assert_eq!(codes::ERR_LOGIN_REQUIRED_OTHER, err.code);
        assert_eq!(103, err.code);
    }

    #[test]
    fn playability_login_required_other() {
        let response = json!({
            "playabilityStatus": {
                "status": "LOGIN_REQUIRED",
                "reason": "This video is private"
            }
        });
        let err = parse(response).expect_err("login gate must fail");
        assert_eq!(103, err.code);
        assert!(err.message.contains("login required"), "{}", err.message);
    }

    #[test]
    fn playability_unplayable_status_is_not_playable() {
        let response = json!({
            "playabilityStatus": {"status": "UNPLAYABLE", "reason": "Video unavailable"}
        });
        let err = parse(response).expect_err("unplayable must fail");
        assert_eq!(codes::ERR_NOT_PLAYABLE, err.code);
        assert!(
            err.message.contains("status=UNPLAYABLE"),
            "{}",
            err.message
        );
    }

    #[test]
    fn empty_format_map_is_video_strict() {
        let response = json!({
            "playabilityStatus": {"status": "OK"},
            "videoDetails": {"videoId": "dQw4w9WgXcQ", "title": "x"}
        });
        let err = parse(response).expect_err("no formats must fail");
        assert_eq!(codes::ERR_VIDEO_STRICT, err.code);
        assert_eq!(11, err.code);
        assert!(
            err.message.contains("empty format map for client DESKTOP"),
            "{}",
            err.message
        );
    }

    #[test]
    fn unknown_itags_are_dropped_and_duplicate_itags_deduped() {
        let mut response = normal_response();
        response["streamingData"]["formats"] = json!([
            {"itag": 9999, "url": "https://example.com/unknown", "contentLength": "1", "approxDurationMs": "10000"},
            {"itag": 18, "url": "https://example.com/videoplayback?itag=18", "contentLength": "1000000", "approxDurationMs": "10000"},
            {"itag": 18, "url": "https://example.com/duplicate", "contentLength": "5", "approxDurationMs": "10000"}
        ]);
        let info = parse(response).expect("parse succeeds");
        assert!(info
            .all_formats
            .iter()
            .all(|f| f.format_id != "9999"));
        let video: Vec<&FormatOption> = info
            .all_formats
            .iter()
            .filter(|f| f.format_id == "18")
            .collect();
        assert_eq!(1, video.len());
        // First occurrence wins the dedup.
        assert_eq!(
            Some("https://example.com/videoplayback?itag=18"),
            video[0].download_url.as_deref()
        );
    }

    #[test]
    fn ciphered_formats_are_flagged_not_deciphered() {
        let response = json!({
            "playabilityStatus": {"status": "OK"},
            "videoDetails": {"videoId": "dQw4w9WgXcQ", "title": "Ciphered", "lengthSeconds": "10"},
            "streamingData": {"formats": [
                {"itag": 137, "cipher": "s=ENCSIG&sp=sig&url=https%3A%2F%2Fexample.com%2Fvideoplayback%3Fexpire%3D1890000000", "contentLength": "5000", "approxDurationMs": "10000"},
                {"itag": 136, "signatureCipher": "url=https%3A%2F%2Fexample.com%2Fv136&s=SIG136", "contentLength": "4000", "approxDurationMs": "10000"}
            ]}
        });
        let info = parse(response).expect("parse succeeds");
        let by_id = |id: &str| {
            info.all_formats
                .iter()
                .find(|f| f.format_id == id)
                .expect("format present")
        };

        // Via the flattened `cipher` key: its query parts were merged
        // into the format map (url/s/sp), and the raw cipher is kept.
        let f137 = by_id("137");
        assert!(f137.requires_decipher);
        assert_eq!(None, f137.download_url);
        assert_eq!("ENCSIG", f137.encrypted_signature);
        assert_eq!("sig", f137.signature_parameter);
        assert!(f137.signature_cipher.starts_with("s=ENCSIG"));
        assert_eq!(1_890_000_000, f137.expire_time_epoch_sec);

        // Via `signatureCipher` directly: no sp in the cipher, so the
        // parameter falls back to "sig".
        let f136 = by_id("136");
        assert!(f136.requires_decipher);
        assert_eq!(None, f136.download_url);
        assert_eq!("SIG136", f136.encrypted_signature);
        assert_eq!("sig", f136.signature_parameter);
        assert_eq!(
            "url=https%3A%2F%2Fexample.com%2Fv136&s=SIG136",
            f136.signature_cipher
        );
    }

    #[test]
    fn itag36_rewrite_via_fmt_list() {
        let response = json!({
            "playabilityStatus": {"status": "OK"},
            "videoDetails": {"videoId": "dQw4w9WgXcQ", "title": "x", "lengthSeconds": "10"},
            "fmt_list": {"36": "320x180"},
            "streamingData": {"formats": [
                {"itag": 36, "url": "https://example.com/v36", "contentLength": "100", "approxDurationMs": "10000"}
            ]}
        });
        let info = parse(response).expect("parse succeeds");
        let video = info
            .all_formats
            .iter()
            .find(|f| f.format_id == "1800")
            .expect("itag 36 rewritten to 1800");
        assert_eq!(180, video.height);
    }

    #[test]
    fn audio_track_fields_come_from_audio_track_object() {
        let response = json!({
            "playabilityStatus": {"status": "OK"},
            "videoDetails": {"videoId": "dQw4w9WgXcQ", "title": "x", "lengthSeconds": "10"},
            "streamingData": {"adaptiveFormats": [
                {"itag": 251, "url": "https://example.com/audio?xtags=acont%3Doriginal%3Alang%3Den", "contentLength": "300000", "approxDurationMs": "10000",
                 "audioTrack": {"displayName": "English original", "id": "en.4", "audioIsDefault": true}}
            ]}
        });
        let info = parse(response).expect("parse succeeds");
        let audio = info
            .all_formats
            .iter()
            .find(|f| f.format_id == "251")
            .expect("opus format present");
        assert!(audio.audio_track_member);
        assert!(audio.audio_is_default);
        assert!(audio.audio_is_original);
        assert_eq!("English original", audio.audio_language);
        assert_eq!("WEBM \u{2022} English original", audio.subtitle);
        assert_eq!("WEBM 160kbps", audio.title);
    }

    #[test]
    fn extract_video_id_variants() {
        assert_eq!(
            Some("dQw4w9WgXcQ".to_string()),
            extract_video_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=1")
        );
        assert_eq!(
            Some("dQw4w9WgXcQ".to_string()),
            extract_video_id("https://youtu.be/dQw4w9WgXcQ")
        );
        assert_eq!(
            Some("dQw4w9WgXcQ".to_string()),
            extract_video_id("https://www.youtube.com/shorts/dQw4w9WgXcQ")
        );
        assert_eq!(None, extract_video_id("https://example.com/watch"));
    }

    #[test]
    fn query_string_and_estimate_helpers() {
        let parsed = parse_query_string("a=1&b=hello+world&c=%3D&flag");
        assert_eq!(Some("1"), parsed.get("a").map(String::as_str));
        assert_eq!(Some("hello world"), parsed.get("b").map(String::as_str));
        assert_eq!(Some("="), parsed.get("c").map(String::as_str));
        assert_eq!(Some(""), parsed.get("flag").map(String::as_str));
        // Malformed escapes fall back to the raw input (Kotlin
        // runCatching + getOrDefault).
        assert_eq!("%zz", url_decode("%zz"));
        assert_eq!(0, estimate_bytes(0, 128));
        assert_eq!(160_000, estimate_bytes(10, 128));
    }
}
