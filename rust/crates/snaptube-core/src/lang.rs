//! Subtitle language selection: normalising language codes and
//! ranking the available subtitle tracks against the user's
//! preferences.
//!
//! Port of the subtitle handling scattered through the Kotlin code:
//! `YtDlpService.parseSubtitles` builds the track list from yt-dlp's
//! `subtitles` / `automatic_captions` maps (keyed by raw language code,
//! e.g. `en`, `en-US`, `bn`), `FormatPickerDialog` lets the user pick
//! one of those codes, and `DownloadManager` passes the chosen code to
//! yt-dlp as `--sub-langs <code>`. The Kotlin side compared codes
//! verbatim, so `en_US` / `EN` / `en-us` spellings of the same language
//! never matched; this module is the single place where codes are
//! normalised and where a preference list is resolved against the
//! tracks that actually exist.

use crate::model::SubtitleTrack;

/// Normalise a language code to canonical BCP 47 form.
///
/// - Surrounding whitespace is trimmed and `_` separators become `-`
///   (`en_US` → `en-US`), and empty subtags from repeated separators
///   are dropped (`en--US` → `en-US`).
/// - The primary language subtag is lowercased (`EN` → `en`).
/// - A two-letter subtag after the primary is uppercased as a region
///   (`pt-br` → `pt-BR`); a four-letter subtag is title-cased as a
///   script (`zh-hans-cn` → `zh-Hans-CN`); any other subtag (numeric
///   regions such as `es-419`, variants, extensions) is lowercased.
///
/// An empty / whitespace-only code normalises to an empty string,
/// which callers treat as "no language".
pub fn normalize_lang(code: &str) -> String {
    let cleaned = code.trim().replace('_', "-");
    let mut out = String::with_capacity(cleaned.len());
    for (index, subtag) in cleaned.split('-').filter(|s| !s.is_empty()).enumerate() {
        if index > 0 {
            out.push('-');
        }
        if index == 0 {
            out.push_str(&subtag.to_lowercase());
        } else if subtag.len() == 2 && subtag.chars().all(|c| c.is_ascii_alphabetic()) {
            out.push_str(&subtag.to_uppercase());
        } else if subtag.len() == 4 && subtag.chars().all(|c| c.is_ascii_alphabetic()) {
            let mut chars = subtag.chars();
            if let Some(first) = chars.next() {
                out.extend(first.to_uppercase());
                out.push_str(&chars.as_str().to_lowercase());
            }
        } else {
            out.push_str(&subtag.to_lowercase());
        }
    }
    out
}

/// The primary (first) subtag of an already-normalised code:
/// `primary_subtag("en-US") == "en"`.
fn primary_subtag(normalized: &str) -> &str {
    normalized.split('-').next().unwrap_or("")
}

/// Whether two normalised codes match at a subtag boundary in either
/// direction: `en` ↔ `en-US`, `en-US` ↔ `en`. A bare string prefix that
/// does not end at a `-` never matches (`en` does not match `eng`).
fn is_prefix_match(a: &str, b: &str) -> bool {
    a == b
        || a.strip_prefix(b).is_some_and(|rest| rest.starts_with('-'))
        || b.strip_prefix(a).is_some_and(|rest| rest.starts_with('-'))
}

/// Rank `available` subtitle tracks against the `preferred` languages.
///
/// Resolution happens in three tiers, in order:
///
/// 1. **Exact** — for each preferred language (in preference order),
///    the available tracks whose normalised lang equals it, in the
///    order they appear in `available`.
/// 2. **Prefix** — for each preferred language, the remaining tracks
///    that match it at a subtag boundary in either direction, so a
///    preference for `en` also accepts `en-US` / `en-GB`, and a
///    preference for `en-US` also accepts a plain `en` track.
/// 3. **English fallback** — only when tiers 1–2 produced nothing:
///    the `en` tracks, exact first and then `en-*` prefix matches,
///    so a caller asking for an unavailable language still gets
///    English subtitles when they exist (and an empty list when they
///    do not). With no preferences at all this tier is the whole
///    behaviour.
///
/// Preferred codes are normalised with [`normalize_lang`], empty
/// codes are skipped, and duplicates are ignored. No track is
/// returned twice; distinct tracks for the same language (e.g. a
/// `vtt` and an `srt` track) are all kept, in `available` order
/// within a tier.
pub fn subtitle_preferences(
    preferred: &[String],
    available: &[SubtitleTrack],
) -> Vec<SubtitleTrack> {
    // Normalised, de-duplicated preference list, order preserved.
    let mut prefs: Vec<String> = Vec::with_capacity(preferred.len());
    for raw in preferred {
        let norm = normalize_lang(raw);
        if !norm.is_empty() && !prefs.contains(&norm) {
            prefs.push(norm);
        }
    }

    // Normalised lang of every available track, computed once.
    let available_langs: Vec<String> = available.iter().map(|t| normalize_lang(&t.lang)).collect();

    let mut picked: Vec<bool> = vec![false; available.len()];
    let mut result: Vec<SubtitleTrack> = Vec::new();

    // Tier 1: exact matches, preference order outer, available order inner.
    for pref in &prefs {
        for (index, track) in available.iter().enumerate() {
            if !picked[index] && available_langs[index] == *pref {
                picked[index] = true;
                result.push(track.clone());
            }
        }
    }

    // Tier 2: subtag-prefix matches, same ordering.
    for pref in &prefs {
        for (index, track) in available.iter().enumerate() {
            if !picked[index]
                && !available_langs[index].is_empty()
                && is_prefix_match(pref, &available_langs[index])
            {
                picked[index] = true;
                result.push(track.clone());
            }
        }
    }

    // Tier 3: English fallback, only if nothing matched above. Exact
    // `en` before `en-*` variants; a primary subtag of `en` is the
    // prefix test once the exact pass has run.
    if result.is_empty() {
        for (index, track) in available.iter().enumerate() {
            if available_langs[index] == "en" {
                picked[index] = true;
                result.push(track.clone());
            }
        }
        for (index, track) in available.iter().enumerate() {
            if !picked[index] && primary_subtag(&available_langs[index]) == "en" {
                picked[index] = true;
                result.push(track.clone());
            }
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(lang: &str) -> SubtitleTrack {
        SubtitleTrack {
            lang: lang.to_string(),
            name: lang.to_string(),
            ext: "vtt".to_string(),
            url: format!("https://example.com/subs/{lang}.vtt"),
        }
    }

    fn tracks(langs: &[&str]) -> Vec<SubtitleTrack> {
        langs.iter().map(|l| track(l)).collect()
    }

    fn prefs(codes: &[&str]) -> Vec<String> {
        codes.iter().map(|c| c.to_string()).collect()
    }

    fn langs(result: &[SubtitleTrack]) -> Vec<&str> {
        result.iter().map(|t| t.lang.as_str()).collect()
    }

    // --- normalize_lang -------------------------------------------------

    #[test]
    fn normalize_lowercases_primary_and_uppercases_region() {
        assert_eq!(normalize_lang("en"), "en");
        assert_eq!(normalize_lang("EN"), "en");
        assert_eq!(normalize_lang("en-us"), "en-US");
        assert_eq!(normalize_lang("EN-US"), "en-US");
        assert_eq!(normalize_lang("pt-br"), "pt-BR");
        assert_eq!(normalize_lang("bn"), "bn");
    }

    #[test]
    fn normalize_converts_underscores_and_trims() {
        assert_eq!(normalize_lang("en_US"), "en-US");
        assert_eq!(normalize_lang("  en_US  "), "en-US");
        assert_eq!(normalize_lang("pt_BR"), "pt-BR");
    }

    #[test]
    fn normalize_title_cases_script_and_keeps_numeric_region() {
        assert_eq!(normalize_lang("zh-hans-cn"), "zh-Hans-CN");
        assert_eq!(normalize_lang("ZH-HANS-CN"), "zh-Hans-CN");
        assert_eq!(normalize_lang("es-419"), "es-419");
    }

    #[test]
    fn normalize_empty_and_degenerate_codes() {
        assert_eq!(normalize_lang(""), "");
        assert_eq!(normalize_lang("   "), "");
        assert_eq!(normalize_lang("-"), "");
        assert_eq!(normalize_lang("en--US"), "en-US");
        assert_eq!(normalize_lang("-en-"), "en");
    }

    #[test]
    fn normalize_is_idempotent() {
        for code in ["en", "en-US", "pt-BR", "zh-Hans-CN", "es-419", "bn"] {
            assert_eq!(normalize_lang(&normalize_lang(code)), normalize_lang(code));
        }
    }

    // --- subtitle_preferences: exact tier --------------------------------

    #[test]
    fn exact_matches_follow_preference_order_not_available_order() {
        let available = tracks(&["en", "bn", "hi"]);
        let result = subtitle_preferences(&prefs(&["bn", "en"]), &available);
        assert_eq!(langs(&result), vec!["bn", "en"]);
    }

    #[test]
    fn exact_match_is_case_and_separator_insensitive() {
        let available = tracks(&["en-US", "fr"]);
        let result = subtitle_preferences(&prefs(&["EN_us"]), &available);
        assert_eq!(langs(&result), vec!["en-US"]);
    }

    #[test]
    fn exact_match_keeps_distinct_tracks_for_the_same_lang() {
        let mut srt = track("en");
        srt.ext = "srt".to_string();
        srt.url = "https://example.com/subs/en.srt".to_string();
        let available = vec![track("en"), srt, track("bn")];
        let result = subtitle_preferences(&prefs(&["en"]), &available);
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].ext, "vtt");
        assert_eq!(result[1].ext, "srt");
    }

    // --- subtitle_preferences: prefix tier -------------------------------

    #[test]
    fn prefix_match_base_preference_accepts_regional_tracks() {
        let available = tracks(&["en-US", "en-GB", "fr"]);
        let result = subtitle_preferences(&prefs(&["en"]), &available);
        assert_eq!(langs(&result), vec!["en-US", "en-GB"]);
    }

    #[test]
    fn prefix_match_regional_preference_accepts_base_track() {
        let available = tracks(&["fr", "en"]);
        let result = subtitle_preferences(&prefs(&["en-US"]), &available);
        assert_eq!(langs(&result), vec!["en"]);
    }

    #[test]
    fn exact_tier_ranks_before_prefix_tier() {
        // `en` is exact for the preference, `en-US` only a prefix
        // match, so `en` comes first even though it is listed last.
        let available = tracks(&["en-US", "en"]);
        let result = subtitle_preferences(&prefs(&["en"]), &available);
        assert_eq!(langs(&result), vec!["en", "en-US"]);
    }

    #[test]
    fn prefix_match_requires_a_subtag_boundary() {
        let available = tracks(&["eng", "fr"]);
        let result = subtitle_preferences(&prefs(&["en"]), &available);
        // No exact/prefix match for `en`; the English fallback does
        // not fire either (`eng` is not English), so nothing is picked.
        assert!(result.is_empty());
    }

    // --- subtitle_preferences: English fallback --------------------------

    #[test]
    fn english_fallback_when_no_preference_matches() {
        let available = tracks(&["de", "en", "bn"]);
        let result = subtitle_preferences(&prefs(&["fr"]), &available);
        assert_eq!(langs(&result), vec!["en"]);
    }

    #[test]
    fn english_fallback_accepts_regional_english() {
        let available = tracks(&["de", "en-GB"]);
        let result = subtitle_preferences(&prefs(&["fr"]), &available);
        assert_eq!(langs(&result), vec!["en-GB"]);
    }

    #[test]
    fn english_fallback_prefers_exact_en_over_regional() {
        let available = tracks(&["en-GB", "en"]);
        let result = subtitle_preferences(&prefs(&["fr"]), &available);
        assert_eq!(langs(&result), vec!["en", "en-GB"]);
    }

    #[test]
    fn no_fallback_appended_when_a_preference_matched() {
        let available = tracks(&["bn", "en"]);
        let result = subtitle_preferences(&prefs(&["bn"]), &available);
        assert_eq!(langs(&result), vec!["bn"]);
    }

    #[test]
    fn empty_preferences_fall_back_to_english() {
        let available = tracks(&["bn", "en-US"]);
        let result = subtitle_preferences(&[], &available);
        assert_eq!(langs(&result), vec!["en-US"]);
    }

    #[test]
    fn no_match_and_no_english_returns_empty() {
        let available = tracks(&["de", "fr"]);
        assert!(subtitle_preferences(&prefs(&["bn"]), &available).is_empty());
        assert!(subtitle_preferences(&prefs(&["bn"]), &[]).is_empty());
        assert!(subtitle_preferences(&[], &[]).is_empty());
    }

    // --- subtitle_preferences: duplicates / degenerate input -------------

    #[test]
    fn duplicate_preferences_and_tracks_are_not_repeated() {
        let available = tracks(&["en", "en-US"]);
        let result = subtitle_preferences(&prefs(&["en", "EN", "en_US", "en-us"]), &available);
        assert_eq!(langs(&result), vec!["en", "en-US"]);
    }

    #[test]
    fn blank_preferences_are_skipped() {
        let available = tracks(&["bn", "en"]);
        let result = subtitle_preferences(&prefs(&["", "  ", "bn"]), &available);
        assert_eq!(langs(&result), vec!["bn"]);
    }
}
