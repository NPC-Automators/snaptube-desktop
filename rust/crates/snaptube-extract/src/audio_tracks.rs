//! Audio-track logic, ported from the Kotlin `AudioTrackLogic.kt`
//! (Wave K4e/K5-D: ports of `o.g3d`, `o.m9d` and `o.vqb`,
//! EXTRACTOR-RE.md §8.2).
//!
//! Only the members the SABR strategy, the paired-audio selection and
//! the `_original_track` graft need are ported, exactly as in the
//! Kotlin file. The XTags proto decoding is hand-written here (base64
//! URL_SAFE + a minimal protobuf wire reader + the `KeyValuePair`
//! field shape, field 1 = key / field 2 = value) because the Rust
//! SABR wire codecs land in a later wave (R6); the decoding behaviour
//! mirrors the Kotlin `WireReader` / `KeyValuePair.decode` exactly:
//! any malformed input fails the whole lookup, which returns `None`.

use crate::model::FormatOption;

/// Port of the Kotlin `object AudioTrackLogic`.
pub struct AudioTrackLogic;

impl AudioTrackLogic {
    /// `AudioTrack.TYPE_ORIGINAL`.
    pub const TYPE_ORIGINAL: &'static str = "original";

    /// Port of `vqb.b(url, name)`: the URL-decoded value of the query
    /// parameter `name` in `url`, or `""` when the url/name is empty,
    /// the parameter is absent, or parsing fails.
    pub fn query_param(url: Option<&str>, name: &str) -> String {
        let url = match url {
            Some(url) if !url.is_empty() => url,
            _ => return String::new(),
        };
        if name.is_empty() {
            return String::new();
        }
        let query = match url.split_once('?') {
            Some((_, query)) => query,
            None => return String::new(),
        };
        if query.is_empty() {
            return String::new();
        }
        for pair in query.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (key, value) = match pair.split_once('=') {
                Some((key, value)) => (key, Some(value)),
                None => (pair, None),
            };
            if url_decode(key) == name {
                return match value {
                    Some(value) => url_decode(value),
                    None => String::new(),
                };
            }
        }
        String::new()
    }

    /// Port of `m9d.J(url)`: the (trackType, language) pair encoded in
    /// the url's `xtags` query parameter. The xtags value is split on
    /// ':'; each entry is split on '=' with limit 2; key `"acont"`
    /// fills the first element, key `"lang"` the second. Returns
    /// `None` when xtags is empty/absent or both values end up empty;
    /// either element of the pair may itself be `None`.
    pub fn track_type_from_url(url: Option<&str>) -> Option<(Option<String>, Option<String>)> {
        let xtags = Self::query_param(url, "xtags");
        if xtags.is_empty() {
            return None;
        }
        let mut track_type: Option<String> = None;
        let mut lang: Option<String> = None;
        for entry in xtags.split(':') {
            if let Some((key, value)) = entry.split_once('=') {
                match key {
                    "acont" => track_type = Some(value.to_string()),
                    "lang" => lang = Some(value.to_string()),
                    _ => {}
                }
            }
        }
        let type_empty = track_type.as_deref().unwrap_or("").is_empty();
        let lang_empty = lang.as_deref().unwrap_or("").is_empty();
        if type_empty && lang_empty {
            return None;
        }
        Some((track_type, lang))
    }

    /// Port of `g3d.j(url)`: the track TYPE from a format URL.
    pub fn track_type_of(url: Option<&str>) -> Option<String> {
        Self::track_type_from_url(url).and_then(|(track_type, _)| track_type)
    }

    /// Port of `g3d.p(xtagsB64, name)` (§8.2): Base64-decode (flags 8 =
    /// URL_SAFE; `java.util.Base64`'s URL decoder, padding-tolerant)
    /// the xtags string as the Square Wire XTags proto and return the
    /// named item's value. `None` on ANY failure (bad base64,
    /// malformed wire, absent name, empty input).
    pub fn xtags_proto_value(xtags_b64: Option<&str>, name: &str) -> Option<String> {
        let xtags_b64 = xtags_b64?;
        if xtags_b64.is_empty() || name.is_empty() {
            return None;
        }
        decode_xtags_proto_value(xtags_b64, name).flatten()
    }

    /// Port of `g3d.i(xtags, url)` (§8.2): `j(url) ?: p(xtags, "acont")`.
    pub fn track_type_with_fallback(
        xtags_b64: Option<&str>,
        url: Option<&str>,
    ) -> Option<String> {
        Self::track_type_of(url).or_else(|| Self::xtags_proto_value(xtags_b64, "acont"))
    }

    /// Port of `g3d.k(xtags, url)` (§8.2): the URL's lang (non-empty)
    /// ?: `p(xtags, "lang")`.
    pub fn track_language_with_fallback(
        xtags_b64: Option<&str>,
        url: Option<&str>,
    ) -> Option<String> {
        Self::track_type_from_url(url)
            .and_then(|(_, lang)| lang)
            .filter(|lang| !lang.is_empty())
            .or_else(|| Self::xtags_proto_value(xtags_b64, "lang"))
    }

    /// Port of `g3d.e(xtags, url)` (§8.2): `d(i(xtags, url))`.
    pub fn is_original_with_fallback(xtags_b64: Option<&str>, url: Option<&str>) -> bool {
        Self::is_original_track_type(Self::track_type_with_fallback(xtags_b64, url).as_deref())
    }

    /// Port of `g3d.d(s)`: is `track_type` the original track type?
    pub fn is_original_track_type(track_type: Option<&str>) -> bool {
        track_type == Some(Self::TYPE_ORIGINAL)
    }

    /// Port of `g3d.l(audios)`: the subset of `audios` flagged original
    /// (`FormatOption.audio_is_original`) when that subset is
    /// non-empty, otherwise the subset flagged default
    /// (`FormatOption.audio_is_default`) — which may itself be EMPTY;
    /// callers that fall back to the full list when the result is
    /// empty do so themselves, exactly as the original does.
    pub fn preferred_audio_subset(audios: &[FormatOption]) -> Vec<FormatOption> {
        let originals: Vec<FormatOption> = audios
            .iter()
            .filter(|format| format.audio_is_original)
            .cloned()
            .collect();
        if !originals.is_empty() {
            return originals;
        }
        audios
            .iter()
            .filter(|format| format.audio_is_default)
            .cloned()
            .collect()
    }

    /// Port of `g3d.f(clen, bitrate, durationSec)`: the truncated
    /// comparison itself.
    pub fn truncated_test(clen: i64, bitrate: i64, duration_sec: f64) -> bool {
        clen > 0
            && bitrate > 0
            && duration_sec > 0.0
            && (clen as f64) < (bitrate as f64 / 8.0 * duration_sec) * 0.1
    }

    /// Port of `g3d.g(wj6)`: the truncated-format test.
    ///
    /// Original gates, in order: the remote-config flag
    /// `kj3.b()` (key "key.is_ytb_truncated_format_filter_enabled",
    /// default TRUE — carried here as `truncated_filter_enabled`);
    /// `!wj6.o` (a veto with NO desktop signal — treated as false, so
    /// this gate never vetoes); and a non-empty downloadUrl.
    ///
    /// Desktop field mappings (as documented in the Kotlin file):
    /// - clen := `FormatOption.estimated_bytes`, falling back to the
    ///   URL's "clen" query parameter only when the field is <= 0.
    /// - bitrate := `abr_kbps * 1000`.
    /// - durationSec := the URL's "dur" query parameter only.
    pub fn is_truncated_format(format: &FormatOption, truncated_filter_enabled: bool) -> bool {
        if !truncated_filter_enabled {
            return false;
        }
        // !wj6.o: no desktop signal -> treated as false (never vetoes).
        let url = match format.download_url.as_deref() {
            Some(url) if !url.is_empty() => url,
            _ => return false,
        };
        let clen = if format.estimated_bytes > 0 {
            format.estimated_bytes
        } else {
            Self::query_param(Some(url), "clen")
                .parse::<i64>()
                .unwrap_or(0)
        };
        let bitrate = if format.abr_kbps > 0 {
            i64::from(format.abr_kbps) * 1000
        } else {
            0
        };
        let duration_sec = Self::query_param(Some(url), "dur")
            .parse::<f64>()
            .ok()
            .filter(|value| *value > 0.0)
            .unwrap_or(0.0);
        Self::truncated_test(clen, bitrate, duration_sec)
    }
}

/// Port of the Kotlin `urlDecode` helper: `URLDecoder.decode(s,
/// "UTF-8")`, falling back to the input itself on any failure.
fn url_decode(s: &str) -> String {
    if !s.contains('+') && !s.contains('%') {
        return s.to_string();
    }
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
                let hi = hex_value(bytes[i + 1]);
                let lo = hex_value(bytes[i + 2]);
                match (hi, lo) {
                    (Some(hi), Some(lo)) => {
                        out.push(hi * 16 + lo);
                        i += 3;
                    }
                    _ => return s.to_string(),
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

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Base64 URL_SAFE decode, mirroring `java.util.Base64`'s URL decoder
/// after the Kotlin padding step (the caller pads to a multiple of 4;
/// trailing '=' padding is accepted and ignored here, any other
/// non-alphabet byte or a dangling single-char group fails).
fn base64_url_decode(input: &str) -> Option<Vec<u8>> {
    let bytes = input.as_bytes();
    let mut end = bytes.len();
    while end > 0 && bytes[end - 1] == b'=' {
        end -= 1;
    }
    let data = &bytes[..end];
    if data.len() % 4 == 1 {
        return None;
    }
    let mut out: Vec<u8> = Vec::with_capacity(data.len() * 3 / 4);
    let mut acc: u32 = 0;
    let mut nbits: u32 = 0;
    for &byte in data {
        let value = base64_value(byte)?;
        acc = (acc << 6) | u32::from(value);
        nbits += 6;
        if nbits >= 8 {
            nbits -= 8;
            out.push((acc >> nbits) as u8);
        }
    }
    Some(out)
}

fn base64_value(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'-' => Some(62),
        b'_' => Some(63),
        _ => None,
    }
}

/// Minimal sequential protobuf wire reader, mirroring the Kotlin
/// `WireReader`'s failure behaviour: malformed input (truncation,
/// overlong varints, overrun lengths, group/unknown wire types on
/// skip) fails with `None` instead of guessing.
struct WireReader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> WireReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        WireReader { bytes, pos: 0 }
    }

    fn exhausted(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    /// Unsigned 64-bit varint; at most 10 bytes.
    fn read_varint(&mut self) -> Option<u64> {
        let mut result: u64 = 0;
        let mut shift: u32 = 0;
        while shift < 70 {
            if self.pos >= self.bytes.len() {
                return None;
            }
            let byte = self.bytes[self.pos];
            self.pos += 1;
            result |= u64::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return Some(result);
            }
            shift += 7;
        }
        None
    }

    /// Reads a field tag (field number + wire type, still packed).
    /// Returns `Some(None)` at end of input (the Kotlin `-1`).
    fn read_tag(&mut self) -> Option<Option<i64>> {
        if self.exhausted() {
            return Some(None);
        }
        self.read_varint().map(|value| Some(value as i64))
    }

    /// Reads a length-delimited value.
    fn read_bytes(&mut self) -> Option<&'a [u8]> {
        let len = self.read_varint()?;
        if len > (self.bytes.len() - self.pos) as u64 {
            return None;
        }
        let start = self.pos;
        self.pos += len as usize;
        Some(&self.bytes[start..self.pos])
    }

    fn read_string(&mut self) -> Option<String> {
        self.read_bytes()
            .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
    }

    /// Skips one field value of the given wire type.
    fn skip(&mut self, wire_type: i64) -> Option<()> {
        match wire_type {
            0 => {
                self.read_varint()?;
            }
            1 => {
                if self.pos + 8 > self.bytes.len() {
                    return None;
                }
                self.pos += 8;
            }
            2 => {
                self.read_bytes()?;
            }
            5 => {
                if self.pos + 4 > self.bytes.len() {
                    return None;
                }
                self.pos += 4;
            }
            _ => return None,
        }
        Some(())
    }
}

/// Decodes one XTags item (`KeyValuePair`: field 1 = key, field 2 =
/// value, both strings), mirroring the Kotlin `KeyValuePair.decode`:
/// known fields with the wrong wire type, and unknown fields, are
/// skipped.
fn decode_key_value_pair(bytes: &[u8]) -> Option<(Option<String>, Option<String>)> {
    let mut reader = WireReader::new(bytes);
    let mut key: Option<String> = None;
    let mut value: Option<String> = None;
    while !reader.exhausted() {
        let raw_tag = reader.read_tag()??;
        let wire_type = raw_tag & 7;
        match (raw_tag as u64) >> 3 {
            1 if wire_type == 2 => key = Some(reader.read_string()?),
            2 if wire_type == 2 => value = Some(reader.read_string()?),
            _ => reader.skip(wire_type)?,
        }
    }
    Some((key, value))
}

/// The body of `g3d.p`: the outer result is `None` on any decoding
/// failure; the inner result is the named item's value, if present.
fn decode_xtags_proto_value(xtags_b64: &str, name: &str) -> Option<Option<String>> {
    let bytes = base64_url_decode(xtags_b64)?;
    let mut reader = WireReader::new(&bytes);
    let mut found: Option<String> = None;
    while !reader.exhausted() {
        let start = reader.pos;
        let raw_tag = match reader.read_tag()? {
            Some(tag) => tag,
            None => break,
        };
        let wire_type = raw_tag & 7;
        if wire_type == 2 {
            let item_bytes = reader.read_bytes()?;
            let (key, value) = decode_key_value_pair(item_bytes)?;
            if key.as_deref() == Some(name) {
                found = value;
            }
        } else {
            reader.skip(wire_type)?;
        }
        if reader.pos <= start {
            return None;
        }
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MediaKind;

    fn format(
        id: &str,
        group: MediaKind,
        abr_kbps: i32,
        audio_is_default: bool,
        audio_is_original: bool,
    ) -> FormatOption {
        let mut format = FormatOption::new(id, id, group, "webm");
        format.abr_kbps = abr_kbps;
        format.audio_is_default = audio_is_default;
        format.audio_is_original = audio_is_original;
        format
    }

    // -- m9d.J parsing (Kotlin OriginalTrackAndPairingTests) ----------

    #[test]
    fn track_type_from_url_parsing() {
        assert_eq!(
            Some((Some("original".to_string()), Some("en".to_string()))),
            AudioTrackLogic::track_type_from_url(
                Some("https://example.test/v?xtags=acont=original:lang=en&x=1")
            )
        );
        assert_eq!(
            Some((Some("dubbed".to_string()), None)),
            AudioTrackLogic::track_type_from_url(Some("https://example.test/v?xtags=acont=dubbed"))
        );
        assert_eq!(
            Some((None, Some("hi".to_string()))),
            AudioTrackLogic::track_type_from_url(Some("https://example.test/v?xtags=lang=hi"))
        );
        // Missing xtags / empty xtags / malformed entries -> None.
        assert_eq!(
            None,
            AudioTrackLogic::track_type_from_url(Some("https://example.test/v?x=1"))
        );
        assert_eq!(
            None,
            AudioTrackLogic::track_type_from_url(Some("https://example.test/v?xtags="))
        );
        assert_eq!(
            None,
            AudioTrackLogic::track_type_from_url(Some("https://example.test/v?xtags=foo:bar"))
        );
        assert_eq!(
            None,
            AudioTrackLogic::track_type_from_url(Some("https://example.test/v?xtags=acont=:lang="))
        );
        assert_eq!(None, AudioTrackLogic::track_type_from_url(None));
        assert_eq!(None, AudioTrackLogic::track_type_from_url(Some("")));
        // URL-encoded xtags value decodes before splitting.
        assert_eq!(
            Some((Some("original".to_string()), Some("en".to_string()))),
            AudioTrackLogic::track_type_from_url(
                Some("https://example.test/v?xtags=acont%3Doriginal%3Alang%3Den")
            )
        );
        assert!(AudioTrackLogic::is_original_track_type(Some("original")));
        assert!(!AudioTrackLogic::is_original_track_type(Some("dubbed")));
        assert!(!AudioTrackLogic::is_original_track_type(None));
        assert_eq!(
            Some("original".to_string()),
            AudioTrackLogic::track_type_of(
                Some("https://example.test/v?xtags=acont=original:lang=en")
            )
        );
    }

    #[test]
    fn query_param_decoding_and_absence() {
        let url = "https://example.test/v?a=1&b=two+words&c=%41%42&flag";
        assert_eq!("1", AudioTrackLogic::query_param(Some(url), "a"));
        assert_eq!("two words", AudioTrackLogic::query_param(Some(url), "b"));
        assert_eq!("AB", AudioTrackLogic::query_param(Some(url), "c"));
        assert_eq!("", AudioTrackLogic::query_param(Some(url), "flag"));
        assert_eq!("", AudioTrackLogic::query_param(Some(url), "missing"));
        assert_eq!("", AudioTrackLogic::query_param(None, "a"));
        assert_eq!("", AudioTrackLogic::query_param(Some(""), "a"));
        assert_eq!("", AudioTrackLogic::query_param(Some(url), ""));
        assert_eq!(
            "",
            AudioTrackLogic::query_param(Some("https://example.test/v"), "a")
        );
    }

    // -- g3d.p / g3d.i / g3d.k / g3d.e (Kotlin K5SmallCompletionsTests)
    //
    // Hand-built XTags bytes: repeated field-1 items of {1=key,
    // 2=value} for ("acont", "original") and ("lang", "en"),
    // base64 URL_SAFE without padding, like the on-the-wire strings.
    const XTAGS: &str = "ChEKBWFjb250EghvcmlnaW5hbAoKCgRsYW5nEgJlbg";

    #[test]
    fn xtags_proto_value_decodes_items() {
        assert_eq!(
            Some("original".to_string()),
            AudioTrackLogic::xtags_proto_value(Some(XTAGS), "acont")
        );
        assert_eq!(
            Some("en".to_string()),
            AudioTrackLogic::xtags_proto_value(Some(XTAGS), "lang")
        );
        assert_eq!(
            None,
            AudioTrackLogic::xtags_proto_value(Some(XTAGS), "missing")
        );
        assert_eq!(
            None,
            AudioTrackLogic::xtags_proto_value(Some("!!!not-base64!!!"), "acont")
        );
        assert_eq!(None, AudioTrackLogic::xtags_proto_value(None, "acont"));
        assert_eq!(None, AudioTrackLogic::xtags_proto_value(Some(""), "acont"));
        assert_eq!(None, AudioTrackLogic::xtags_proto_value(Some(XTAGS), ""));
    }

    #[test]
    fn fallback_compositions_prefer_url_then_xtags_proto() {
        // i(): URL wins; xtags proto is the fallback.
        assert_eq!(
            Some("original".to_string()),
            AudioTrackLogic::track_type_with_fallback(
                Some(XTAGS),
                Some("https://example.com/v?xtags=acont%3Doriginal")
            )
        );
        assert_eq!(
            Some("original".to_string()),
            AudioTrackLogic::track_type_with_fallback(
                Some(XTAGS),
                Some("https://example.com/v")
            )
        );
        // k(): same composition for "lang".
        assert_eq!(
            Some("en".to_string()),
            AudioTrackLogic::track_language_with_fallback(
                Some(XTAGS),
                Some("https://example.com/v")
            )
        );
        // The URL's lang wins over the proto's when present.
        assert_eq!(
            Some("hi".to_string()),
            AudioTrackLogic::track_language_with_fallback(
                Some(XTAGS),
                Some("https://example.com/v?xtags=lang=hi")
            )
        );
        // e(): d(i(...)).
        assert!(AudioTrackLogic::is_original_with_fallback(
            Some(XTAGS),
            Some("https://example.com/v")
        ));
        assert!(!AudioTrackLogic::is_original_with_fallback(
            None,
            Some("https://example.com/v?xtags=acont=dubbed")
        ));
    }

    // -- g3d.l preferred subset (Kotlin pairedAudioPrefersOriginalTrackSubset)

    #[test]
    fn preferred_audio_subset_prefers_originals_then_defaults() {
        let plain = format("251", MediaKind::Audio, 160, false, false);
        let original = format("249", MediaKind::Audio, 50, false, true);
        let defaulted = format("250", MediaKind::Audio, 70, true, false);
        assert_eq!(
            vec![original.clone()],
            AudioTrackLogic::preferred_audio_subset(&[plain.clone(), original])
        );
        assert_eq!(
            vec![defaulted.clone()],
            AudioTrackLogic::preferred_audio_subset(&[plain.clone(), defaulted])
        );
        assert_eq!(
            Vec::<FormatOption>::new(),
            AudioTrackLogic::preferred_audio_subset(&[plain])
        );
    }

    // -- g3d.g truncated predicate (Kotlin truncated tests) -----------
    // bitrate 128 kbps = 128000; duration 100 s ->
    // threshold = (128000 / 8 * 100) * 0.1 = 160000 bytes.

    fn truncated_candidate(bytes: i64, url: Option<&str>, abr_kbps: i32) -> FormatOption {
        let mut format = FormatOption::new("140", "140", MediaKind::Audio, "m4a");
        format.abr_kbps = abr_kbps;
        format.estimated_bytes = bytes;
        format.download_url = url.map(str::to_string);
        format
    }

    #[test]
    fn truncated_below_at_and_above_the_ten_percent_line() {
        let url = Some("https://example.test/v?dur=100");
        assert!(AudioTrackLogic::is_truncated_format(
            &truncated_candidate(159_999, url, 128),
            true
        ));
        // At the line: strict <.
        assert!(!AudioTrackLogic::is_truncated_format(
            &truncated_candidate(160_000, url, 128),
            true
        ));
        assert!(!AudioTrackLogic::is_truncated_format(
            &truncated_candidate(160_001, url, 128),
            true
        ));
        assert!(AudioTrackLogic::is_truncated_format(
            &truncated_candidate(1_000, url, 128),
            true
        ));
    }

    #[test]
    fn truncated_flag_disabled_and_zero_inputs() {
        let url = Some("https://example.test/v?dur=100");
        assert!(!AudioTrackLogic::is_truncated_format(
            &truncated_candidate(1_000, url, 128),
            false
        ));
        // Zero bitrate / zero duration / no URL: never truncated.
        assert!(!AudioTrackLogic::is_truncated_format(
            &truncated_candidate(1_000, url, 0),
            true
        ));
        assert!(!AudioTrackLogic::is_truncated_format(
            &truncated_candidate(1_000, Some("https://example.test/v"), 128),
            true
        ));
        assert!(!AudioTrackLogic::is_truncated_format(
            &truncated_candidate(1_000, None, 128),
            true
        ));
        assert!(!AudioTrackLogic::is_truncated_format(
            &truncated_candidate(1_000, Some(""), 128),
            true
        ));
    }

    #[test]
    fn truncated_clen_precedence_field_first_then_url_param() {
        // Field (estimatedBytes) wins over the URL param, per g3d.g:
        // field 200000 is above the line even though clen=1 is below.
        assert!(!AudioTrackLogic::is_truncated_format(
            &truncated_candidate(
                200_000,
                Some("https://example.test/v?dur=100&clen=1"),
                128
            ),
            true
        ));
        // Field <= 0 -> the URL "clen" param is used.
        assert!(AudioTrackLogic::is_truncated_format(
            &truncated_candidate(
                0,
                Some("https://example.test/v?dur=100&clen=1000"),
                128
            ),
            true
        ));
    }
}
