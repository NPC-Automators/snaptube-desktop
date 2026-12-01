//! Filename helpers: sanitising untrusted media titles, rendering
//! yt-dlp-style output templates, and de-duplicating output paths.
//!
//! Ported from Kotlin `FormatUtils.sanitizeFileName`
//! (`util/FormatUtils.kt`): illegal characters are replaced with `'_'`
//! rather than dropped, so `"My/Video:Title"` becomes `"My_Video_Title"`.
//! The contract widens the Kotlin behaviour slightly: `%` is also
//! illegal, the length cap is 180 characters instead of 160, and the
//! result never ends with a dot or a space (both are problematic on
//! Windows filesystems).

use std::path::{Path, PathBuf};

use crate::model::MediaItem;

/// Maximum length, in Unicode scalar values, of a sanitised filename.
pub const MAX_FILENAME_CHARS: usize = 180;

/// Fallback used when sanitising leaves nothing usable.
///
/// The Kotlin original appends the current time
/// (`"snaptube_media_<millis>"`); this pure port stays deterministic and
/// returns the plain prefix instead.
pub const FALLBACK_FILENAME: &str = "snaptube_media";

/// Characters that may not appear in a filename on any supported
/// filesystem: `/ \ ? % * : | " < >`.
fn is_forbidden(c: char) -> bool {
    matches!(
        c,
        '/' | '\\' | '?' | '%' | '*' | ':' | '|' | '"' | '<' | '>'
    )
}

/// Remove trailing dots and spaces, repeatedly (`"name. ."` → `"name"`).
fn trim_trailing_dots_and_spaces(s: &str) -> &str {
    s.trim_end_matches(|c| c == '.' || c == ' ')
}

/// Sanitise an arbitrary (usually remote-supplied) string into a safe
/// filename component.
///
/// - Every forbidden character (`/ \ ? % * : | " < >`) and every control
///   character is replaced with `'_'`, mirroring the Kotlin original.
/// - Leading and trailing whitespace is trimmed, and the result never
///   ends with a dot or a space.
/// - The result is truncated to at most [`MAX_FILENAME_CHARS`]
///   characters (char-boundary safe), then re-trimmed.
/// - If nothing usable remains (empty input, only whitespace or dots),
///   [`FALLBACK_FILENAME`] is returned.
pub fn sanitize_filename(name: &str) -> String {
    let replaced: String = name
        .chars()
        .map(|c| {
            if is_forbidden(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();

    let trimmed = trim_trailing_dots_and_spaces(replaced.trim());

    let truncated: String = trimmed.chars().take(MAX_FILENAME_CHARS).collect();
    let truncated = trim_trailing_dots_and_spaces(truncated.trim_end());

    if truncated.is_empty() {
        FALLBACK_FILENAME.to_string()
    } else {
        truncated.to_string()
    }
}

/// Render a yt-dlp-style output template against `item`.
///
/// Supported placeholders: `%(title)s`, `%(id)s`, `%(ext)s` and
/// `%(uploader)s`. Substituted values are passed through
/// [`sanitize_filename`] (title and uploader are remote metadata and may
/// contain path separators), except that an absent uploader renders as
/// an empty string. `MediaItem` carries no extension, so `%(ext)s`
/// renders as an empty string — callers that know the real extension
/// append it themselves (or leave the placeholder in place for yt-dlp).
///
/// `%%` renders as a literal `%`. Unknown or malformed placeholders are
/// left untouched so they can still be interpreted by yt-dlp later.
/// Finally, trailing dots and spaces are stripped from the rendered
/// string, so `"%(title)s.%(ext)s"` with no known extension does not
/// leave a dangling dot.
pub fn render_template(template: &str, item: &MediaItem) -> String {
    let chars: Vec<char> = template.chars().collect();
    let mut out = String::with_capacity(template.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '%' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        // `%%` is an escaped literal percent sign.
        if chars.get(i + 1) == Some(&'%') {
            out.push('%');
            i += 2;
            continue;
        }
        // Try to parse a `%(key)s` placeholder.
        if chars.get(i + 1) == Some(&'(') {
            let close = (i + 2..chars.len()).find(|&j| chars[j] == ')');
            if let Some(close) = close {
                if chars.get(close + 1) == Some(&'s') {
                    let key: String = chars[i + 2..close].iter().collect();
                    match key.as_str() {
                        "title" => out.push_str(&sanitize_filename(&item.title)),
                        "id" => out.push_str(&sanitize_filename(&item.id)),
                        "uploader" => {
                            if let Some(uploader) = item.uploader.as_deref() {
                                if !uploader.is_empty() {
                                    out.push_str(&sanitize_filename(uploader));
                                }
                            }
                        }
                        "ext" => {}
                        _ => {
                            // Unknown placeholder: keep it verbatim.
                            out.extend(&chars[i..=close + 1]);
                        }
                    }
                    i = close + 2;
                    continue;
                }
            }
        }
        // A lone `%` (or malformed placeholder) is kept as-is.
        out.push('%');
        i += 1;
    }

    let rendered = trim_trailing_dots_and_spaces(&out);
    if rendered.is_empty() {
        FALLBACK_FILENAME.to_string()
    } else {
        rendered.to_string()
    }
}

/// Return `path` unchanged when it does not exist, otherwise find the
/// first free `"name (n).ext"` variant with `n` starting at 1.
///
/// Existence is decided by the caller-supplied `exists` predicate, which
/// keeps this function pure and testable (no filesystem access here).
/// Files without an extension become `"name (n)"`; the parent directory
/// is always preserved.
pub fn dedupe_path(path: &Path, exists: impl Fn(&Path) -> bool) -> PathBuf {
    if !exists(path) {
        return path.to_path_buf();
    }

    let parent = path.parent();
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let extension = path.extension().map(|e| e.to_string_lossy().into_owned());

    for n in 1.. {
        let file_name = match &extension {
            Some(ext) if !ext.is_empty() => format!("{stem} ({n}).{ext}"),
            _ => format!("{stem} ({n})"),
        };
        let candidate = match parent {
            Some(parent) => parent.join(&file_name),
            None => PathBuf::from(&file_name),
        };
        if !exists(&candidate) {
            return candidate;
        }
    }
    unreachable!("the counter loop always finds a free candidate")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MediaKind;
    use crate::site::Platform;
    use std::collections::HashSet;

    fn sample_item() -> MediaItem {
        MediaItem {
            id: "dQw4w9WgXcQ".to_string(),
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
            title: "My Video: Title?".to_string(),
            platform: Platform::YouTube,
            duration_secs: Some(212.0),
            thumbnail: None,
            uploader: Some("Some Channel".to_string()),
            kind: MediaKind::Video,
            view_count: Some(1_000),
            is_live: false,
        }
    }

    // --- sanitize_filename -------------------------------------------

    #[test]
    fn sanitize_matches_kotlin_example() {
        // SnaptubeDesktopTests.kt: sanitizeFileName("My/Video:Title")
        assert_eq!(sanitize_filename("My/Video:Title"), "My_Video_Title");
    }

    #[test]
    fn sanitize_replaces_every_forbidden_char() {
        assert_eq!(
            sanitize_filename(r#"a/b\c?d%e*f:g|h"i<j>k"#),
            "a_b_c_d_e_f_g_h_i_j_k"
        );
    }

    #[test]
    fn sanitize_replaces_control_chars() {
        assert_eq!(sanitize_filename("a\tb\nc\u{7}"), "a_b_c_");
    }

    #[test]
    fn sanitize_trims_whitespace() {
        assert_eq!(sanitize_filename("  hello world  "), "hello world");
    }

    #[test]
    fn sanitize_strips_trailing_dot_and_space() {
        assert_eq!(sanitize_filename("name."), "name");
        assert_eq!(sanitize_filename("name. . ."), "name");
        assert_eq!(sanitize_filename("name "), "name");
    }

    #[test]
    fn sanitize_keeps_inner_dots_and_spaces() {
        assert_eq!(sanitize_filename("my.file name.v2"), "my.file name.v2");
    }

    #[test]
    fn sanitize_caps_at_180_chars() {
        let long = "a".repeat(500);
        let out = sanitize_filename(&long);
        assert_eq!(out.chars().count(), MAX_FILENAME_CHARS);
    }

    #[test]
    fn sanitize_truncation_is_char_safe_and_retrims() {
        // 179 ascii chars + a dot at position 180 + more: the truncated
        // result must not end with the exposed dot.
        let mut name = "a".repeat(179);
        name.push('.');
        name.push_str(&"b".repeat(50));
        let out = sanitize_filename(&name);
        assert_eq!(out.chars().count(), 179);
        assert!(!out.ends_with('.'));

        // Multi-byte characters are counted as chars, not bytes.
        let unicode = "é".repeat(300);
        assert_eq!(sanitize_filename(&unicode).chars().count(), 180);
    }

    #[test]
    fn sanitize_empty_inputs_fall_back() {
        assert_eq!(sanitize_filename(""), FALLBACK_FILENAME);
        assert_eq!(sanitize_filename("   "), FALLBACK_FILENAME);
        assert_eq!(sanitize_filename("..."), FALLBACK_FILENAME);
    }

    #[test]
    fn sanitize_only_forbidden_chars_become_underscores() {
        assert_eq!(sanitize_filename("???"), "___");
    }

    // --- render_template ----------------------------------------------

    #[test]
    fn render_all_supported_placeholders() {
        let item = sample_item();
        assert_eq!(
            render_template("%(title)s [%(id)s] by %(uploader)s", &item),
            "My Video_ Title_ [dQw4w9WgXcQ] by Some Channel"
        );
    }

    #[test]
    fn render_ext_is_empty_and_dangling_dot_is_stripped() {
        let item = sample_item();
        assert_eq!(
            render_template("%(title)s.%(ext)s", &item),
            "My Video_ Title_"
        );
        assert_eq!(render_template("%(ext)s", &item), FALLBACK_FILENAME);
    }

    #[test]
    fn render_sanitizes_substituted_values() {
        let mut item = sample_item();
        item.title = "a/b\\c".to_string();
        item.uploader = Some("x:y".to_string());
        assert_eq!(
            render_template("%(title)s - %(uploader)s", &item),
            "a_b_c - x_y"
        );
    }

    #[test]
    fn render_missing_uploader_is_empty() {
        let mut item = sample_item();
        item.uploader = None;
        assert_eq!(
            render_template("[%(uploader)s] %(title)s", &item),
            "[] My Video_ Title_"
        );
    }

    #[test]
    fn render_unknown_placeholders_are_left_for_ytdlp() {
        let item = sample_item();
        assert_eq!(
            render_template("%(title)s/%(filepath)s", &item),
            "My Video_ Title_/%(filepath)s"
        );
    }

    #[test]
    fn render_escaped_percent_and_lone_percent() {
        let item = sample_item();
        assert_eq!(
            render_template("100%% %(title)s", &item),
            "100% My Video_ Title_"
        );
        assert_eq!(render_template("100% sure", &item), "100% sure");
    }

    #[test]
    fn render_plain_template_passes_through() {
        let item = sample_item();
        assert_eq!(render_template("plain name", &item), "plain name");
    }

    // --- dedupe_path ---------------------------------------------------

    fn exists_from(set: &HashSet<PathBuf>) -> impl Fn(&Path) -> bool + '_ {
        move |p: &Path| set.contains(p)
    }

    #[test]
    fn dedupe_returns_path_when_free() {
        let existing = HashSet::new();
        let path = Path::new("/dl/song.mp3");
        assert_eq!(dedupe_path(path, exists_from(&existing)), path);
    }

    #[test]
    fn dedupe_appends_counter_before_extension() {
        let mut existing = HashSet::new();
        existing.insert(PathBuf::from("/dl/song.mp3"));
        assert_eq!(
            dedupe_path(Path::new("/dl/song.mp3"), exists_from(&existing)),
            PathBuf::from("/dl/song (1).mp3")
        );
    }

    #[test]
    fn dedupe_skips_taken_counters() {
        let mut existing = HashSet::new();
        existing.insert(PathBuf::from("song.mp3"));
        existing.insert(PathBuf::from("song (1).mp3"));
        existing.insert(PathBuf::from("song (2).mp3"));
        assert_eq!(
            dedupe_path(Path::new("song.mp3"), exists_from(&existing)),
            PathBuf::from("song (3).mp3")
        );
    }

    #[test]
    fn dedupe_handles_missing_extension() {
        let mut existing = HashSet::new();
        existing.insert(PathBuf::from("/dl/README"));
        assert_eq!(
            dedupe_path(Path::new("/dl/README"), exists_from(&existing)),
            PathBuf::from("/dl/README (1)")
        );
    }

    #[test]
    fn dedupe_handles_hidden_and_multi_dot_files() {
        let mut existing = HashSet::new();
        existing.insert(PathBuf::from(".gitignore"));
        existing.insert(PathBuf::from("archive.tar.gz"));
        assert_eq!(
            dedupe_path(Path::new(".gitignore"), exists_from(&existing)),
            PathBuf::from(".gitignore (1)")
        );
        assert_eq!(
            dedupe_path(Path::new("archive.tar.gz"), exists_from(&existing)),
            PathBuf::from("archive.tar (1).gz")
        );
    }
}
