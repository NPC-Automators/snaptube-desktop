//! Wave K4c — the SABR URL descriptor (ports of `o.vi9` and `o.esb`,
//! EXTRACTOR-RE.md sections 7.5 and 8.1).
//!
//! A format whose URL was converted by
//! [`crate::sabr::strategy::SabrFormatStrategy`] carries a JSON
//! descriptor in the `__sabr` query parameter of its URL:
//! `serverAbrStreamingUrl&__sabr=<json>`. The original builds that URL
//! with Android's `Uri.Builder.appendQueryParameter`, which
//! percent-encodes the value; [`SabrUrl::build_sabr_url`] does the same
//! with `URLEncoder` (form encoding — the `+`/space asymmetry is safe
//! here because the JSON produced by [`SabrDescriptor::to_json`] never
//! contains a space or a `+`), and [`SabrUrl`] decodes with
//! `URLDecoder`, matching Android's `getQueryParameter`. Producer and
//! parser therefore agree, and URLs produced by the original app decode
//! identically for the JSON subset both sides emit.

use serde_json::{Map, Value};

use crate::codec_table;
use crate::model::MediaKind;
use crate::sabr::wire::{FormatId, StreamType};

/// Port of `o.vi9`: the `__sabr` descriptor. Field order in the JSON is
/// the serialisation order of the original (required keys first as
/// written in `vi9.d()`, then the optionals in field order).
///
/// Parse semantics (`vi9.b`), reproduced exactly:
/// - `itag`, `lastModified`, `playConfig` are required (`getString`);
///   any JSON failure or a missing required key makes the whole parse
///   return `None`.
/// - The other keys use `optString`: a missing key yields `""` for
///   `video_id`, `average_bitrate`, `content_length` and `xtags`.
/// - The audio triple (`audio_itag`, `audio_last_modified`,
///   `audio_xtags`) passes through the empty-to-null normaliser
///   (`vi9.a`): an empty string (or a missing key) becomes `None`.
///
/// Serialise semantics (`vi9.d`): the required keys are put
/// unconditionally; each optional key is put only when non-`None`.
/// (`Default` — empty required strings, all optionals `None` — exists
/// for test/fixture construction via struct-update syntax.)
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SabrDescriptor {
    pub itag: String,
    pub last_modified: String,
    pub play_config: String,
    pub video_id: Option<String>,
    pub average_bitrate: Option<String>,
    pub content_length: Option<String>,
    pub xtags: Option<String>,
    pub audio_itag: Option<String>,
    pub audio_last_modified: Option<String>,
    pub audio_xtags: Option<String>,
}

impl SabrDescriptor {
    /// Port of `vi9.d()`: descriptor to its JSON string form. Built
    /// field-by-field so the key order is the original's serialisation
    /// order regardless of map ordering.
    pub fn to_json(&self) -> String {
        let mut out = String::from("{");
        let mut first = true;
        append_field(&mut out, &mut first, "itag", &self.itag);
        append_field(&mut out, &mut first, "lastModified", &self.last_modified);
        append_field(&mut out, &mut first, "playConfig", &self.play_config);
        // vi9.c(json, key, value): put only when non-null.
        if let Some(value) = &self.video_id {
            append_field(&mut out, &mut first, "videoId", value);
        }
        if let Some(value) = &self.average_bitrate {
            append_field(&mut out, &mut first, "averageBitrate", value);
        }
        if let Some(value) = &self.content_length {
            append_field(&mut out, &mut first, "contentLength", value);
        }
        if let Some(value) = &self.xtags {
            append_field(&mut out, &mut first, "xtags", value);
        }
        if let Some(value) = &self.audio_itag {
            append_field(&mut out, &mut first, "audioItag", value);
        }
        if let Some(value) = &self.audio_last_modified {
            append_field(&mut out, &mut first, "audioLastModified", value);
        }
        if let Some(value) = &self.audio_xtags {
            append_field(&mut out, &mut first, "audioXtags", value);
        }
        out.push('}');
        out
    }

    /// Port of `vi9.b(String)`: parse a descriptor JSON string.
    /// Returns `None` on any failure (malformed JSON, a missing
    /// required key). The Kotlin signature also accepts a null input
    /// (`JSONObject(null)` throws in the original and is caught the
    /// same way); Rust callers pass `&str`, so that case is handled by
    /// [`SabrUrl::new`] before it gets here.
    pub fn parse(json: &str) -> Option<SabrDescriptor> {
        let value: Value = serde_json::from_str(json).ok()?;
        let obj = value.as_object()?;
        Some(SabrDescriptor {
            itag: required_string(obj, "itag")?,
            last_modified: required_string(obj, "lastModified")?,
            play_config: required_string(obj, "playConfig")?,
            video_id: Some(opt_string(obj, "videoId")),
            average_bitrate: Some(opt_string(obj, "averageBitrate")),
            content_length: Some(opt_string(obj, "contentLength")),
            xtags: Some(opt_string(obj, "xtags")),
            audio_itag: empty_to_null(&opt_string(obj, "audioItag")),
            audio_last_modified: empty_to_null(&opt_string(obj, "audioLastModified")),
            audio_xtags: empty_to_null(&opt_string(obj, "audioXtags")),
        })
    }
}

/// Appends `"key":"value"` (JSON-escaped) to `out`, comma-separated.
fn append_field(out: &mut String, first: &mut bool, key: &str, value: &str) {
    if !*first {
        out.push(',');
    }
    *first = false;
    // Serialising a bare string cannot fail.
    out.push_str(&serde_json::to_string(key).expect("string key serialises"));
    out.push(':');
    out.push_str(&serde_json::to_string(value).expect("string value serialises"));
}

/// Port of `vi9.a`: empty (or null) string normalises to null.
fn empty_to_null(value: &str) -> Option<String> {
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

/// The string content of a JSON primitive (string / number / boolean),
/// mirroring kotlinx's `JsonPrimitive.contentOrNull` as used by the
/// Kotlin `requiredString` / `optString` helpers; `None` for null,
/// objects and arrays.
fn primitive_content(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

/// `JSONObject.getString`: the string value, or null when absent / not a string.
fn required_string(obj: &Map<String, Value>, key: &str) -> Option<String> {
    obj.get(key).and_then(primitive_content)
}

/// `JSONObject.optString`: the string value, or "" when absent.
fn opt_string(obj: &Map<String, Value>, key: &str) -> String {
    obj.get(key).and_then(primitive_content).unwrap_or_default()
}

/// Port of `o.esb`: a parsed SABR format URL. The descriptor is parsed
/// eagerly (the original parses it lazily on first access; the failure
/// mode is identical — see the constructor).
///
/// [`SabrUrl::new`] returns `Err` with the original's exact message
/// `parse SabrParams fail, <param>` when the `__sabr` parameter is
/// missing or its JSON does not parse (`esb.o`); the Kotlin original
/// throws `IllegalArgumentException` with that message, and a missing
/// parameter stringifies as `null` in the message, as in Kotlin string
/// concatenation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SabrUrl {
    pub url: String,
    /// The descriptor (`esb.h()` / the lazy `esb.c` value).
    pub descriptor: SabrDescriptor,
    /// The raw query parameters of `url`, values URL-decoded, in order.
    query_params: Vec<(String, String)>,
}

impl SabrUrl {
    pub fn new(url: &str) -> Result<SabrUrl, String> {
        let query_params = parse_query_params(url);
        let raw_param = query_param(&query_params, "__sabr");
        let descriptor = raw_param
            .as_deref()
            .and_then(SabrDescriptor::parse)
            .ok_or_else(|| {
                format!(
                    "parse SabrParams fail, {}",
                    raw_param.as_deref().unwrap_or("null")
                )
            })?;
        Ok(SabrUrl {
            url: url.to_string(),
            descriptor,
            query_params,
        })
    }

    fn query_param(&self, name: &str) -> Option<String> {
        query_param(&self.query_params, name)
    }

    /// esb.d(): the selected itag. Panics on a non-numeric descriptor
    /// itag, mirroring the original's `String.toInt()` throw.
    pub fn itag(&self) -> i32 {
        self.descriptor.itag.parse::<i32>().unwrap_or_else(|_| {
            panic!("For input string: \"{}\"", self.descriptor.itag)
        })
    }

    /// esb.e(): the selected format's last_modified. Panics on a
    /// non-numeric value, mirroring the original's `String.toLong()`.
    pub fn last_modified(&self) -> i64 {
        self.descriptor
            .last_modified
            .parse::<i64>()
            .unwrap_or_else(|_| {
                panic!("For input string: \"{}\"", self.descriptor.last_modified)
            })
    }

    /// esb.l(): the ustreamer config handed to the request helper.
    pub fn play_config(&self) -> &str {
        &self.descriptor.play_config
    }

    /// esb.k(): the video id (feeds the PoToken-callback factory in the original).
    pub fn video_id(&self) -> Option<&str> {
        self.descriptor.video_id.as_deref()
    }

    /// esb.m(): the selected format's xtags.
    pub fn xtags(&self) -> Option<&str> {
        self.descriptor.xtags.as_deref()
    }

    /**
     * esb.c(): the paired (audio) format id from the descriptor's
     * h/i/j triple. Null when the audio itag or last-modified is absent
     * or unparseable; xtags is set only when non-empty, exactly as the
     * original's builder call.
     */
    pub fn audio_format_id(&self) -> Option<FormatId> {
        let audio_itag = self.descriptor.audio_itag.as_ref()?;
        let audio_last_modified = self.descriptor.audio_last_modified.as_ref()?;
        let itag = audio_itag.parse::<i32>().ok()?;
        let last_modified = audio_last_modified.parse::<i64>().ok()?;
        let xtags = self
            .descriptor
            .audio_xtags
            .clone()
            .filter(|value| !value.is_empty());
        Some(FormatId {
            itag: Some(itag),
            last_modified: Some(last_modified),
            xtags,
            unknown_fields: Vec::new(),
        })
    }

    /// esb.g(): the `pot` query parameter (outside `__sabr`) — the initial GVS PO token.
    pub fn po_token(&self) -> Option<String> {
        self.query_param("pot")
    }

    /**
     * esb.i(): the URL with the `__sabr` and `pot` parameters removed —
     * the SABR base URL handed to the request helper (which appends
     * `&cver=...&rn=...` itself). All other parameters are preserved
     * verbatim (raw, still-encoded segments, original order).
     */
    pub fn base_url(&self) -> String {
        let url = &self.url;
        let Some(q_index) = url.find('?') else {
            return url.clone();
        };
        let fragment_index = url[q_index..].find('#').map(|index| q_index + index);
        let query_end = fragment_index.unwrap_or(url.len());
        let kept: Vec<&str> = url[q_index + 1..query_end]
            .split('&')
            .filter(|segment| {
                if segment.is_empty() {
                    return false;
                }
                let key = url_decode(segment.split('=').next().unwrap_or(*segment));
                key != "__sabr" && key != "pot"
            })
            .collect();
        let head = &url[..q_index];
        let tail = fragment_index.map(|index| &url[index..]).unwrap_or("");
        if kept.is_empty() {
            format!("{head}{tail}")
        } else {
            format!("{}?{}{}", head, kept.join("&"), tail)
        }
    }

    /**
     * esb.j(): the stream types of this URL's selected format —
     * [StreamType::Audio] alone for an audio format, else
     * [StreamType::Video, StreamType::Audio]. The original decides via
     * `YoutubeCodec.queryCodec(itag).isAudio()`; the desktop equivalent
     * is the codec table's kind. An unknown itag is treated as
     * non-audio, mirroring the original's null-codec branch.
     */
    pub fn stream_types(&self) -> Vec<StreamType> {
        self.stream_types_for(self.is_audio())
    }

    /// The [`SabrUrl::stream_types`] decision with the audio test supplied by the caller.
    pub fn stream_types_for(&self, is_audio: bool) -> Vec<StreamType> {
        if is_audio {
            vec![StreamType::Audio]
        } else {
            vec![StreamType::Video, StreamType::Audio]
        }
    }

    fn is_audio(&self) -> bool {
        self.descriptor
            .itag
            .parse::<i32>()
            .ok()
            .and_then(codec_table::for_itag)
            .is_some_and(|entry| entry.kind == MediaKind::Audio)
    }

    /**
     * Build a SABR URL the way `SabrFormatStrategy.b()` does:
     * `Uri.parse(serverAbrStreamingUrl).buildUpon()
     * .appendQueryParameter("__sabr", descriptorJson)` — i.e. the
     * parameter is appended with `&` when the base already carries
     * a query string (in practice it always does), and the JSON
     * value is percent-encoded.
     */
    pub fn build_sabr_url(server_abr_streaming_url: &str, descriptor: &SabrDescriptor) -> String {
        let separator = if server_abr_streaming_url.contains('?') {
            "&"
        } else {
            "?"
        };
        format!(
            "{server_abr_streaming_url}{separator}__sabr={}",
            url_encode(&descriptor.to_json())
        )
    }

    /// Whether `url` is a SABR URL (carries a `__sabr` parameter).
    pub fn is_sabr_url(url: Option<&str>) -> bool {
        url.is_some_and(|url| url.contains("__sabr="))
    }
}

fn query_param(params: &[(String, String)], name: &str) -> Option<String> {
    params
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.clone())
}

fn parse_query_params(url: &str) -> Vec<(String, String)> {
    let Some(q_index) = url.find('?') else {
        return Vec::new();
    };
    let fragment_index = url[q_index..].find('#').map(|index| q_index + index);
    let query_end = fragment_index.unwrap_or(url.len());
    if query_end <= q_index + 1 {
        return Vec::new();
    }
    url[q_index + 1..query_end]
        .split('&')
        .filter(|segment| !segment.is_empty())
        .map(|segment| match segment.find('=') {
            None => (url_decode(segment), String::new()),
            Some(eq) => (
                url_decode(&segment[..eq]),
                url_decode(&segment[eq + 1..]),
            ),
        })
        .collect()
}

/// Port of the Kotlin `urlDecode` helper: `URLDecoder.decode(value,
/// "UTF-8")`, falling back to the input itself on any failure.
fn url_decode(value: &str) -> String {
    if !value.contains('+') && !value.contains('%') {
        return value.to_string();
    }
    let bytes = value.as_bytes();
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
                    return value.to_string();
                }
                match (hex_value(bytes[i + 1]), hex_value(bytes[i + 2])) {
                    (Some(hi), Some(lo)) => {
                        out.push(hi * 16 + lo);
                        i += 3;
                    }
                    _ => return value.to_string(),
                }
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `URLEncoder.encode(value, "UTF-8")`: alphanumerics and `. - * _`
/// are kept, space becomes `+`, every other byte is `%XX` (uppercase
/// hex) over the value's UTF-8 bytes.
fn url_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-' | b'*' | b'_' => {
                out.push(char::from(byte));
            }
            b' ' => out.push('+'),
            _ => {
                out.push('%');
                out.push_str(&format!("{byte:02X}"));
            }
        }
    }
    out
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // -- descriptor fixtures (Kotlin SabrPlaybackIntegrationTests) ----

    fn full_descriptor() -> SabrDescriptor {
        SabrDescriptor {
            itag: "137".to_string(),
            last_modified: "12345".to_string(),
            play_config: "AQID".to_string(),
            video_id: Some("vid1".to_string()),
            average_bitrate: Some("2500000".to_string()),
            content_length: Some("1000".to_string()),
            xtags: Some("vxt".to_string()),
            audio_itag: Some("140".to_string()),
            audio_last_modified: Some("678".to_string()),
            audio_xtags: Some("axt".to_string()),
        }
    }

    fn sabr_url_for(descriptor: &SabrDescriptor, pot: Option<&str>) -> String {
        let base = SabrUrl::build_sabr_url(
            "https://example.test/videoplayback?expire=1&itag=0",
            descriptor,
        );
        match pot {
            Some(pot) => format!("{base}&pot={pot}"),
            None => base,
        }
    }

    // -- SabrDescriptor / SabrUrl (Kotlin descriptorJsonRoundTripAllFields)

    #[test]
    fn descriptor_json_round_trip_all_fields() {
        let full = full_descriptor();
        let parsed = SabrDescriptor::parse(&full.to_json());
        assert_eq!(Some(full.clone()), parsed);
        let json = full.to_json();
        assert!(json.contains("\"itag\":\"137\""), "{json}");
        assert!(json.contains("\"lastModified\":\"12345\""), "{json}");
        assert!(json.contains("\"playConfig\":\"AQID\""), "{json}");
        assert!(json.contains("\"audioItag\":\"140\""), "{json}");
    }

    #[test]
    fn descriptor_parse_missing_required_returns_null() {
        // The Kotlin test also covers parse(null); the Rust signature
        // takes &str, so the null case is unrepresentable here (it is
        // handled by SabrUrl::new before parse is reached).
        assert_eq!(None, SabrDescriptor::parse("not json"));
        assert_eq!(None, SabrDescriptor::parse(r#"{"itag":"137"}"#));
        assert_eq!(
            None,
            SabrDescriptor::parse(r#"{"itag":"137","lastModified":"1"}"#)
        );
        assert_eq!(
            None,
            SabrDescriptor::parse(r#"{"lastModified":"1","playConfig":"x"}"#)
        );
    }

    #[test]
    fn descriptor_parse_empty_audio_triple_normalises_to_null() {
        // vi9.b: optString yields "" for missing keys; the audio triple
        // passes through the empty-to-null normaliser, the other
        // optionals keep the "" (JSONObject.optString semantics).
        let parsed = SabrDescriptor::parse(
            r#"{"itag":"140","lastModified":"222","playConfig":"AQID","audioItag":"","audioLastModified":"","audioXtags":""}"#,
        )
        .expect("descriptor parses");
        assert_eq!(None, parsed.audio_itag);
        assert_eq!(None, parsed.audio_last_modified);
        assert_eq!(None, parsed.audio_xtags);
        assert_eq!(Some(""), parsed.video_id.as_deref());
        assert_eq!(Some(""), parsed.xtags.as_deref());
    }

    #[test]
    fn descriptor_serialise_omits_null_optionals() {
        let minimal = SabrDescriptor {
            itag: "140".to_string(),
            last_modified: "222".to_string(),
            play_config: "AQID".to_string(),
            video_id: None,
            average_bitrate: None,
            content_length: None,
            xtags: None,
            audio_itag: None,
            audio_last_modified: None,
            audio_xtags: None,
        };
        let json = minimal.to_json();
        assert!(!json.contains("audioItag"), "{json}");
        assert!(!json.contains("videoId"), "{json}");
        // Kotlin: minimal == parse(json)?.copy(videoId = null,
        // averageBitrate = null, contentLength = null, xtags = null).
        let mut parsed = SabrDescriptor::parse(&json).expect("descriptor parses");
        parsed.video_id = None;
        parsed.average_bitrate = None;
        parsed.content_length = None;
        parsed.xtags = None;
        assert_eq!(minimal, parsed);
    }

    #[test]
    fn sabr_url_accessors_and_base_url_stripping() {
        let url = sabr_url_for(&full_descriptor(), Some("TOKEN123"));
        let sabr_url = SabrUrl::new(&url).expect("sabr url parses");
        assert_eq!(137, sabr_url.itag());
        assert_eq!(12345, sabr_url.last_modified());
        assert_eq!("AQID", sabr_url.play_config());
        assert_eq!(Some("vid1"), sabr_url.video_id());
        assert_eq!(Some("vxt"), sabr_url.xtags());
        assert_eq!(
            Some(FormatId {
                itag: Some(140),
                last_modified: Some(678),
                xtags: Some("axt".to_string()),
                unknown_fields: Vec::new(),
            }),
            sabr_url.audio_format_id()
        );
        assert_eq!(Some("TOKEN123".to_string()), sabr_url.po_token());
        // __sabr and pot are stripped; every other parameter is kept verbatim.
        assert_eq!(
            "https://example.test/videoplayback?expire=1&itag=0",
            sabr_url.base_url()
        );
        assert_eq!(
            vec![StreamType::Video, StreamType::Audio],
            sabr_url.stream_types()
        );
        assert!(SabrUrl::is_sabr_url(Some(&url)));
    }

    #[test]
    fn sabr_url_audio_stream_types_and_missing_audio_triple() {
        let audio_descriptor = SabrDescriptor {
            itag: "140".to_string(),
            last_modified: "222".to_string(),
            play_config: "AQID".to_string(),
            video_id: None,
            average_bitrate: None,
            content_length: None,
            xtags: None,
            audio_itag: None,
            audio_last_modified: None,
            audio_xtags: None,
        };
        let sabr_url =
            SabrUrl::new(&sabr_url_for(&audio_descriptor, None)).expect("sabr url parses");
        assert_eq!(vec![StreamType::Audio], sabr_url.stream_types());
        assert_eq!(None, sabr_url.audio_format_id());
        assert_eq!(None, sabr_url.po_token());
    }

    #[test]
    fn sabr_url_bad_descriptor_throws_original_message() {
        // Kotlin asserts an IllegalArgumentException; the Rust port
        // returns Err(String) carrying the same message.
        let failure = SabrUrl::new("https://example.test/videoplayback?__sabr=%7Bbad")
            .expect_err("bad descriptor must fail");
        assert!(
            failure.starts_with("parse SabrParams fail, "),
            "{failure}"
        );
        assert!(SabrUrl::new("https://example.test/videoplayback?x=1").is_err());
    }
}
