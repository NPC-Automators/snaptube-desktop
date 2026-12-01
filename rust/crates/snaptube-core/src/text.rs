//! Small text helpers: display truncation, URL slugs, and deriving a
//! human-readable title from a URL.
//!
//! There is no single Kotlin counterpart for this module — the Kotlin
//! app derives a fallback title inline in
//! `YtDlpService.buildDirectStreamFallbackInfo`
//! (`engine/YtDlpService.kt`): take the last path segment of the URL
//! with query/fragment removed, drop its extension, and fall back to
//! `"Web Media Stream"` when nothing usable remains.
//! [`human_title_from_url`] keeps that shape and humanises the segment
//! (separators become spaces, words are capitalised). [`truncate`] and
//! [`slugify`] are the general-purpose companions used by the UI layer.
//!
//! Everything here is pure and char-boundary safe: lengths are counted
//! in Unicode scalar values, never bytes.

/// The ellipsis appended by [`truncate`] (U+2026, a single char).
const ELLIPSIS: char = '\u{2026}';

/// Fallback title used by [`human_title_from_url`], matching the Kotlin
/// direct-stream fallback (`"Web Media Stream"`).
pub const FALLBACK_TITLE: &str = "Web Media Stream";

/// Truncate `s` to at most `max` characters, appending an ellipsis
/// (`'…'`) when anything was cut.
///
/// - If `s` already fits (`s.chars().count() <= max`) it is returned
///   unchanged.
/// - Otherwise the result is the first `max - 1` characters of `s`
///   (right-trimmed, so the ellipsis never follows a dangling space)
///   plus `'…'`, i.e. at most `max` characters in total.
/// - `max == 0` yields an empty string; `max == 1` yields just `"…"`
///   for any over-long input.
///
/// The cut is made on char boundaries, so multi-byte characters are
/// never split.
pub fn truncate(s: &str, max: usize) -> String {
    if max == 0 {
        return String::new();
    }
    if s.chars().count() <= max {
        return s.to_string();
    }
    if max == 1 {
        return ELLIPSIS.to_string();
    }
    let head: String = s.chars().take(max - 1).collect();
    let mut out = String::with_capacity(max);
    out.push_str(head.trim_end());
    out.push(ELLIPSIS);
    out
}

/// Convert arbitrary text into a lowercase, hyphen-separated slug.
///
/// - Letters and digits (Unicode alphanumeric) are kept, lowercased.
/// - Apostrophes (`'` and `’`) are dropped, so `"Don't"` → `"dont"`.
/// - Every other character is a word separator; runs of separators
///   collapse into a single `'-'` and no hyphen is emitted at either
///   end.
/// - Input with no alphanumeric characters at all yields `""`.
pub fn slugify(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut pending_separator = false;
    for c in s.chars() {
        if c.is_alphanumeric() {
            if pending_separator && !out.is_empty() {
                out.push('-');
            }
            pending_separator = false;
            out.extend(c.to_lowercase());
        } else if c == '\'' || c == '\u{2019}' {
            // Apostrophes join rather than split: "don't" -> "dont".
        } else {
            pending_separator = true;
        }
    }
    out
}

/// Derive a human-readable title from a URL (or bare file name).
///
/// Mirrors the Kotlin fallback in
/// `YtDlpService.buildDirectStreamFallbackInfo`:
///
/// 1. Query string and fragment are discarded.
/// 2. The last non-empty path segment is taken (`"…/a/b/"` uses `b`).
/// 3. Its extension (text after the last `'.'`, unless the segment
///    starts with that dot) is dropped.
/// 4. The segment is percent-decoded and humanised: `-`, `_`, `+`,
///    `.`, `/` and `\` become spaces, whitespace runs collapse, and
///    each word's first character is uppercased (the rest of the word
///    is left untouched, preserving things like `"iPhone"` or IDs).
///
/// When the URL has no usable path segment, the host is humanised
/// instead (`"https://www.soundcloud.com/"` → `"Soundcloud"`). When
/// nothing usable remains at all, [`FALLBACK_TITLE`]
/// (`"Web Media Stream"`) is returned.
pub fn human_title_from_url(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return FALLBACK_TITLE.to_string();
    }

    // 1. Drop fragment and query, like the Kotlin original.
    let clean = trimmed
        .split('#')
        .next()
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("");

    // 2. Split off the scheme, then host vs. path.
    let after_scheme = match clean.split_once("://") {
        Some((_, rest)) => rest,
        None => clean.trim_start_matches('/'),
    };
    let (host, path) = match after_scheme.split_once('/') {
        Some((host, path)) => (host, path),
        None => (after_scheme, ""),
    };

    // 3. Last non-empty path segment wins.
    let segment = path.split('/').rev().find(|seg| !seg.is_empty());
    if let Some(segment) = segment {
        let title = humanize_segment(segment);
        if !title.is_empty() {
            return title;
        }
    }

    // 4. No path segment: humanise the host's first label, ignoring a
    //    leading "www." ("www.youtube.com" -> "Youtube"). A slash-less
    //    input that is not host-like (e.g. a bare "song.mp3") is treated
    //    as a segment instead — it was never split into host/path above
    //    because `split_once('/')` failed, so detect that case here by
    //    checking whether a scheme was present.
    if clean.contains("://") || clean.contains('/') {
        let label = host
            .strip_prefix("www.")
            .unwrap_or(host)
            .split('.')
            .next()
            .unwrap_or("");
        let title = humanize_segment(label);
        if !title.is_empty() {
            return title;
        }
    } else {
        let title = humanize_segment(after_scheme);
        if !title.is_empty() {
            return title;
        }
    }

    FALLBACK_TITLE.to_string()
}

/// Percent-decode, drop the extension, and humanise one URL segment.
fn humanize_segment(segment: &str) -> String {
    let decoded = percent_decode(segment);

    // Drop the extension: everything from the last '.', unless that
    // dot is the segment's first character (".hidden" keeps its name,
    // the dot itself is just a separator below).
    let stem = match decoded.rfind('.') {
        Some(idx) if idx > 0 => &decoded[..idx],
        _ => decoded.as_str(),
    };

    // Separators become spaces; collapse runs and trim.
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    for c in stem.chars() {
        if is_title_separator(c) || c.is_whitespace() {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
        } else {
            word.push(c);
        }
    }
    if !word.is_empty() {
        words.push(word);
    }

    words
        .iter()
        .map(|w| capitalize_word(w))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Characters treated as word separators inside a title segment.
fn is_title_separator(c: char) -> bool {
    matches!(c, '-' | '_' | '+' | '.' | '/' | '\\')
}

/// Uppercase the first character of `word`, leaving the rest untouched.
fn capitalize_word(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// Decode `%XX` escapes into bytes and interpret the result as UTF-8
/// (lossy). A `'%'` not followed by two hex digits is kept literally.
fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = hex_value(bytes[i + 1]);
            let lo = hex_value(bytes[i + 2]);
            if let (Some(hi), Some(lo)) = (hi, lo) {
                out.push(hi * 16 + lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Value of an ASCII hex digit, or `None` for any other byte.
fn hex_value(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- truncate ------------------------------------------------------

    #[test]
    fn truncate_returns_short_input_unchanged() {
        assert_eq!(truncate("hello", 10), "hello");
        assert_eq!(truncate("hello", 5), "hello");
        assert_eq!(truncate("", 5), "");
    }

    #[test]
    fn truncate_appends_ellipsis_within_budget() {
        let out = truncate("hello world", 8);
        assert_eq!(out, "hello w\u{2026}");
        assert_eq!(out.chars().count(), 8);
    }

    #[test]
    fn truncate_never_exceeds_max_chars() {
        for max in 0..12 {
            let out = truncate("a much longer sentence", max);
            assert!(out.chars().count() <= max, "max={max}: {out:?}");
        }
    }

    #[test]
    fn truncate_zero_and_one_max() {
        assert_eq!(truncate("hello", 0), "");
        assert_eq!(truncate("hello", 1), "\u{2026}");
        // A single char already fits in max = 1, so no ellipsis.
        assert_eq!(truncate("x", 1), "x");
    }

    #[test]
    fn truncate_is_char_safe_for_multibyte_text() {
        // Each 'é' is two bytes; a byte-wise cut would corrupt it.
        let out = truncate("éééééé", 4);
        assert_eq!(out, "ééé\u{2026}");
        // Emoji are single chars here and must survive whole.
        assert_eq!(truncate("a🎵b🎵c", 4), "a🎵b\u{2026}");
    }

    #[test]
    fn truncate_trims_space_before_ellipsis() {
        assert_eq!(truncate("hello world", 7), "hello\u{2026}");
    }

    // --- slugify -------------------------------------------------------

    #[test]
    fn slugify_basic_sentence() {
        assert_eq!(slugify("Hello World!"), "hello-world");
    }

    #[test]
    fn slugify_collapses_separator_runs_and_trims_ends() {
        assert_eq!(slugify("  --My  Video__2024-- "), "my-video-2024");
        assert_eq!(slugify("a/b\\c:d"), "a-b-c-d");
    }

    #[test]
    fn slugify_drops_apostrophes() {
        assert_eq!(slugify("Don't Stop Believin'"), "dont-stop-believin");
        assert_eq!(slugify("Rock ’n’ Roll"), "rock-n-roll");
    }

    #[test]
    fn slugify_keeps_digits_and_unicode_letters() {
        assert_eq!(slugify("Top 10 Goals"), "top-10-goals");
        assert_eq!(slugify("Crème Brûlée"), "crème-brûlée");
        assert_eq!(slugify("বাংলা গান"), "বাংলা-গান");
    }

    #[test]
    fn slugify_empty_when_nothing_alphanumeric() {
        assert_eq!(slugify(""), "");
        assert_eq!(slugify("!!! ---"), "");
    }

    #[test]
    fn slugify_is_idempotent() {
        let once = slugify("Hello, World — 2024!");
        assert_eq!(slugify(&once), once);
    }

    // --- human_title_from_url ------------------------------------------

    #[test]
    fn title_from_file_url_strips_extension_and_humanizes() {
        assert_eq!(
            human_title_from_url("https://cdn.example.com/media/my-first_video.mp4"),
            "My First Video"
        );
        assert_eq!(
            human_title_from_url("https://example.com/audio/lofi-beats-to-relax.mp3"),
            "Lofi Beats To Relax"
        );
    }

    #[test]
    fn title_ignores_query_and_fragment() {
        assert_eq!(
            human_title_from_url("https://example.com/files/report-2024.pdf?dl=1#page=2"),
            "Report 2024"
        );
    }

    #[test]
    fn title_uses_last_nonempty_segment_for_trailing_slash() {
        assert_eq!(
            human_title_from_url("https://example.com/videos/funny-cats/"),
            "Funny Cats"
        );
    }

    #[test]
    fn title_percent_decodes_segment() {
        assert_eq!(
            human_title_from_url("https://example.com/My%20Song%20%28Live%29.flac"),
            "My Song (Live)"
        );
        // Multi-byte UTF-8 percent-encoding (é = %C3%A9).
        assert_eq!(
            human_title_from_url("https://example.com/caf%C3%A9-del-mar.mp3"),
            "Café Del Mar"
        );
    }

    #[test]
    fn title_keeps_inner_word_casing() {
        assert_eq!(
            human_title_from_url("https://example.com/iPhone-review-4K.mp4"),
            "IPhone Review 4K"
        );
    }

    #[test]
    fn title_falls_back_to_host_without_path() {
        assert_eq!(
            human_title_from_url("https://www.soundcloud.com/"),
            "Soundcloud"
        );
        assert_eq!(human_title_from_url("https://vimeo.com"), "Vimeo");
    }

    #[test]
    fn title_fallback_for_unusable_input() {
        assert_eq!(human_title_from_url(""), FALLBACK_TITLE);
        assert_eq!(human_title_from_url("   "), FALLBACK_TITLE);
        assert_eq!(human_title_from_url("https://"), FALLBACK_TITLE);
        assert_eq!(FALLBACK_TITLE, "Web Media Stream");
    }

    #[test]
    fn title_from_bare_filename() {
        assert_eq!(human_title_from_url("my-song.mp3"), "My Song");
        assert_eq!(human_title_from_url("plainname"), "Plainname");
    }

    #[test]
    fn title_handles_dotfile_and_multi_dot_names() {
        assert_eq!(
            human_title_from_url("https://example.com/.hidden-file"),
            "Hidden File"
        );
        assert_eq!(
            human_title_from_url("https://example.com/archive.backup.tar.gz"),
            "Archive Backup Tar"
        );
    }

    #[test]
    fn title_bad_percent_sequences_are_kept_literally() {
        // '%' without two hex digits must not panic or drop the name.
        assert_eq!(
            human_title_from_url("https://example.com/100%-sure.mp4"),
            "100% Sure"
        );
    }
}
