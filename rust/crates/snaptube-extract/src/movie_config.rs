//! Movie/TV classification config, ported from the Kotlin
//! `MovieVideoConfig.kt` (Wave K5 / K6-5 correction), itself a port of
//! the original `premium/extractor/data/MovieVideoConfig.java` plus its
//! predicate helper `premium/extractor/data/a.java`.
//!
//! The original config is a singleton caching a
//! `MovieVideoData(duration, keywords)` parsed with Gson from the
//! remote-config string `GlobalConfig.getMovieVideoJudgment()` (JSON; a
//! null/blank config string means no data). The desktop port takes the
//! config string from the host; here the Kotlin `object` becomes a
//! struct holding the cache behind a mutex, one instance per host.
//!
//! The predicate is `a.c(videoInfo, format)` verbatim, composed of:
//!  - `a.b(format)` — the format-is-video gate ([`MovieVideoConfig::is_video_format`]);
//!  - `videoInfo.isYoutube()` — the YouTube-source gate;
//!  - `a.a(duration)` — a STRICT duration comparison with a 600 s
//!    default when no config is loaded ([`MovieVideoConfig::is_long_duration`]);
//!  - `a.d(title)` — a TITLE-ONLY keyword match
//!    ([`MovieVideoConfig::title_matches_keywords`]).

use std::collections::HashSet;
use std::sync::Mutex;

use serde_json::Value;

use crate::model::{ExtractedMediaInfo, FormatOption};

/// The parsed config (Kotlin `MovieVideoData`): the `duration` and
/// `keywords` fields of the remote-config JSON.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MovieVideoData {
    pub duration_seconds: i64,
    pub keywords: HashSet<String>,
}

/// `MediaUtil.e` — the video-extension set consulted by `a.b` when the
/// format's MIME type does not classify as VIDEO (`MediaUtil.a` in the
/// original, verbatim).
static VIDEO_EXTENSIONS: &[&str] = &[
    "avi", "mov", "asf", "wmv", "mp4", "3gp", "gp3", "mkv", "flv", "f4v", "rmvb", "rm", "asx",
    "mpg", "mpeg", "m4v", "ts",
];

/// The cached movie-video config (Kotlin `object MovieVideoConfig`).
#[derive(Debug, Default)]
pub struct MovieVideoConfig {
    cached: Mutex<Option<MovieVideoData>>,
}

impl MovieVideoConfig {
    /// `a.a`: the fallback duration threshold when no config data is
    /// loaded.
    pub const DEFAULT_DURATION_SECONDS: i64 = 600;

    pub fn new() -> Self {
        MovieVideoConfig {
            cached: Mutex::new(None),
        }
    }

    fn lock_cached(&self) -> std::sync::MutexGuard<'_, Option<MovieVideoData>> {
        self.cached
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Parse (and cache) the config from `config_json`; null/blank or
    /// malformed input yields no data, exactly as the original's
    /// null/blank rule. Re-parsing replaces the cache.
    ///
    /// JSON field names are the remote config's own: `duration`
    /// (read with `longOrNull` semantics — a JSON number, or a string
    /// holding one; anything else counts as 0) and `keywords` (an
    /// array; only its string elements are kept, mirroring
    /// `contentOrNull`). Unknown keys are ignored, as with the Kotlin
    /// lenient parser.
    pub fn load(&self, config_json: Option<&str>) -> Option<MovieVideoData> {
        let parsed = match config_json {
            None => None,
            Some(text) if text.trim().is_empty() => None,
            Some(text) => parse_config_json(text),
        };
        *self.lock_cached() = parsed.clone();
        parsed
    }

    /// The cached data, or `None` when no config has been loaded.
    pub fn data(&self) -> Option<MovieVideoData> {
        self.lock_cached().clone()
    }

    /// `a.a(j)`: `j > (data?.duration ?: 600)` — a STRICT comparison,
    /// and with no config loaded the threshold defaults to 600 s (so a
    /// long video can classify on duration alone before any config
    /// arrives; the keyword gate in
    /// [`MovieVideoConfig::title_matches_keywords`] still requires
    /// loaded keywords).
    pub fn is_long_duration(&self, duration_seconds: i64) -> bool {
        let cached = self.lock_cached();
        let threshold = match cached.as_ref() {
            Some(data) => data.duration_seconds,
            None => Self::DEFAULT_DURATION_SECONDS,
        };
        duration_seconds > threshold
    }

    /// `a.d(title)`: false for a null/blank title or a null/empty
    /// keyword set; otherwise true when the TITLE contains at least one
    /// keyword, case-insensitive (the Kotlin-stdlib
    /// `contains(other, ignoreCase = true)` helper). Only the title is
    /// searched — never the description or any other field.
    ///
    /// The case-insensitive match lowercases both sides; Kotlin's
    /// per-character ignore-case comparison can differ on exotic
    /// Unicode folds, which the ASCII keyword lists never hit.
    pub fn title_matches_keywords(&self, title: Option<&str>) -> bool {
        let title = match title {
            Some(title) if !title.trim().is_empty() => title,
            _ => return false,
        };
        let cached = self.lock_cached();
        let keywords = match cached.as_ref() {
            Some(data) if !data.keywords.is_empty() => &data.keywords,
            _ => return false,
        };
        let lowered_title = title.to_lowercase();
        keywords
            .iter()
            .any(|kw| lowered_title.contains(&kw.to_lowercase()))
    }

    /// `a.b(format)`: a null format passes; otherwise the format is a
    /// video when its MIME type starts with `video/` (`MediaUtil.s`
    /// classifying as `MediaType.VIDEO`) OR its extension is in
    /// `MediaUtil.e` ([`VIDEO_EXTENSIONS`]).
    ///
    /// Desktop mapping: `FormatOption.mime_type` is the original
    /// `Format.getMime()`, `FormatOption.container` its `getExt()`.
    /// The extension is trimmed, stripped of ALL leading `.`s and
    /// lowercased, mirroring Kotlin's `trim().trimStart('.').lowercase()`.
    pub fn is_video_format(&self, format: Option<&FormatOption>) -> bool {
        let format = match format {
            None => return true,
            Some(format) => format,
        };
        if format.mime_type.starts_with("video/") {
            return true;
        }
        let ext = format
            .container
            .trim()
            .trim_start_matches('.')
            .to_lowercase();
        VIDEO_EXTENSIONS.contains(&ext.as_str())
    }

    /// `a.c(videoInfo, format)`:
    /// `b(format) && videoInfo.isYoutube() && a(videoInfo.duration) && d(videoInfo.title)`.
    ///
    /// Desktop mapping: `VideoInfo.isYoutube()` (source resolves to a
    /// YouTube source) is carried here by
    /// `ExtractedMediaInfo.source_site` / `extractor_type`;
    /// `getDurationInSecond()` is `duration_sec`; `getTitle()` is
    /// `title`.
    pub fn is_movie(&self, info: &ExtractedMediaInfo, format: Option<&FormatOption>) -> bool {
        let is_youtube = info.source_site.eq_ignore_ascii_case("YouTube")
            || info.extractor_type.eq_ignore_ascii_case("youtube");
        self.is_video_format(format)
            && is_youtube
            && self.is_long_duration(info.duration_sec)
            && self.title_matches_keywords(Some(&info.title))
    }

    /// Drop the cache (test aid).
    pub fn clear(&self) {
        *self.lock_cached() = None;
    }
}

/// The Kotlin `load` parse step (its `runCatching` block): any failure —
/// malformed JSON, a non-object root — yields `None`.
fn parse_config_json(text: &str) -> Option<MovieVideoData> {
    let value: Value = serde_json::from_str(text).ok()?;
    let obj = value.as_object()?;
    let duration_seconds = match obj.get("duration") {
        Some(Value::Number(number)) => number.as_i64().unwrap_or(0),
        Some(Value::String(string)) => string.parse::<i64>().unwrap_or(0),
        _ => 0,
    };
    let mut keywords = HashSet::new();
    if let Some(Value::Array(items)) = obj.get("keywords") {
        for item in items {
            if let Some(word) = item.as_str() {
                keywords.insert(word.to_string());
            }
        }
    }
    Some(MovieVideoData {
        duration_seconds,
        keywords,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MediaKind;

    // Mirrors the Kotlin `movieVideoConfigParsesAndClassifies` test
    // (K5HostOrchestrationTests.kt, as corrected in K6-5). The Kotlin
    // object is a singleton; here each test owns an instance, so no
    // cross-test cache clearing is needed.
    fn info(title: &str, duration_sec: i64, source_site: &str) -> ExtractedMediaInfo {
        ExtractedMediaInfo {
            url: "https://www.youtube.com/watch?v=x".to_string(),
            title: title.to_string(),
            duration_sec,
            source_site: source_site.to_string(),
            ..ExtractedMediaInfo::default()
        }
    }

    fn video_format() -> FormatOption {
        let mut format = FormatOption::new("18", "360p", MediaKind::Video, "mp4");
        format.mime_type = "video/mp4".to_string();
        format
    }

    fn audio_format() -> FormatOption {
        let mut format = FormatOption::new("140", "audio", MediaKind::Audio, "m4a");
        format.mime_type = "audio/mp4".to_string();
        format
    }

    #[test]
    fn unloaded_config_uses_strict_600_second_default() {
        let config = MovieVideoConfig::new();
        assert_eq!(None, config.data());
        // No config loaded: the duration gate uses the 600 s default
        // (strict >), but the keyword gate has no keywords -> no movie.
        assert!(config.is_long_duration(601));
        assert!(!config.is_long_duration(600));
        assert!(!config.title_matches_keywords(Some("A Great Movie")));
        let long_info = info("A Great Movie", 9999, "YouTube");
        assert!(!config.is_movie(&long_info, None));
    }

    #[test]
    fn load_parses_duration_and_keywords() {
        let config = MovieVideoConfig::new();
        let data = config
            .load(Some(r#"{"duration": 3600, "keywords": ["movie", "film"]}"#))
            .expect("parsed");
        assert_eq!(3600, data.duration_seconds);
        let mut expected = HashSet::new();
        expected.insert("movie".to_string());
        expected.insert("film".to_string());
        assert_eq!(expected, data.keywords);
        assert_eq!(Some(data), config.data());
    }

    #[test]
    fn load_rejects_null_blank_and_malformed_input() {
        let config = MovieVideoConfig::new();
        assert_eq!(None, config.load(None));
        assert_eq!(None, config.load(Some("   ")));
        assert_eq!(None, config.load(Some("not json")));
        assert_eq!(None, config.load(Some("[1, 2]")));
        assert_eq!(None, config.data());

        // A later null/blank load clears a previously loaded config,
        // exactly like the Kotlin cache assignment.
        config.load(Some(r#"{"duration": 3600, "keywords": ["movie"]}"#));
        assert!(config.data().is_some());
        assert_eq!(None, config.load(None));
        assert_eq!(None, config.data());
    }

    #[test]
    fn load_defaults_missing_fields_like_kotlin() {
        let config = MovieVideoConfig::new();
        // Missing `duration` -> 0; missing `keywords` -> empty set;
        // non-string keyword elements are dropped (contentOrNull).
        let data = config
            .load(Some(r#"{"keywords": ["movie", 7, null]}"#))
            .expect("parsed");
        assert_eq!(0, data.duration_seconds);
        assert_eq!(1, data.keywords.len());
        assert!(data.keywords.contains("movie"));
    }

    #[test]
    fn is_movie_applies_all_four_gates() {
        let config = MovieVideoConfig::new();
        config.load(Some(r#"{"duration": 3600, "keywords": ["movie", "film"]}"#));
        let video = video_format();

        // Strict >: exactly at the threshold is NOT a movie; one second
        // past it is. A null format passes the format gate.
        assert!(!config.is_movie(&info("A Great Movie", 3600, "YouTube"), Some(&video)));
        assert!(config.is_movie(&info("A Great Movie", 3601, "YouTube"), Some(&video)));
        assert!(config.is_movie(&info("A Great Movie", 3601, "YouTube"), None));

        // Keyword match is title-ONLY, case-insensitive: a keyword in
        // the description does not count.
        assert!(!config.is_movie(&info("a vlog", 3601, "YouTube"), Some(&video)));
        let mut described = info("a vlog", 3601, "YouTube");
        described.description = "a great movie".to_string();
        assert!(!config.is_movie(&described, Some(&video)));
        assert!(config.is_movie(&info("A GREAT FILM", 3601, "YouTube"), Some(&video)));

        // isYoutube gate: a non-YouTube source never classifies.
        assert!(!config.is_movie(&info("A Great Movie", 3601, "Facebook"), Some(&video)));

        // Format-is-video gate: an audio format blocks classification;
        // a video extension passes even without a video MIME type.
        let movie = info("A Great Movie", 3601, "YouTube");
        assert!(!config.is_movie(&movie, Some(&audio_format())));
        let mut mkv = video_format();
        mkv.mime_type = String::new();
        mkv.container = "mkv".to_string();
        assert!(config.is_movie(&movie, Some(&mkv)));
    }

    #[test]
    fn title_matching_is_case_insensitive_and_title_only() {
        let config = MovieVideoConfig::new();
        assert!(!config.title_matches_keywords(None));
        assert!(!config.title_matches_keywords(Some("")));
        assert!(!config.title_matches_keywords(Some("   ")));

        config.load(Some(r#"{"duration": 1, "keywords": ["Movie"]}"#));
        assert!(config.title_matches_keywords(Some("a great MOVIE night")));
        assert!(!config.title_matches_keywords(Some("a great film night")));
        assert!(!config.title_matches_keywords(None));
    }

    #[test]
    fn video_format_gate_uses_mime_then_extension() {
        let config = MovieVideoConfig::new();
        assert!(config.is_video_format(None));

        let mut by_mime = FormatOption::new("x", "t", MediaKind::Video, "bin");
        by_mime.mime_type = "video/webm".to_string();
        assert!(config.is_video_format(Some(&by_mime)));

        // Extension path: trimmed, leading dots stripped, lowercased.
        let by_ext = FormatOption::new("x", "t", MediaKind::Video, " .MKV");
        assert!(config.is_video_format(Some(&by_ext)));

        let audio = audio_format();
        assert!(!config.is_video_format(Some(&audio)));
    }

    #[test]
    fn clear_drops_the_cache() {
        let config = MovieVideoConfig::new();
        config.load(Some(r#"{"duration": 3600, "keywords": ["movie"]}"#));
        assert!(config.data().is_some());
        config.clear();
        assert_eq!(None, config.data());
        // Back to the 600 s default after clearing.
        assert!(config.is_long_duration(601));
        assert!(!config.is_long_duration(600));
    }
}
