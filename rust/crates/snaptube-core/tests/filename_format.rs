//! Integration tests for the filename and human-formatting surface of
//! `snaptube-core`: `filename::{sanitize_filename, render_template,
//! dedupe_path}` together with every `format_utils` function.
//!
//! These exercise the public API exactly as downstream crates (db,
//! engine, Tauri app) consume it, cross-checking the helpers against
//! each other (template rendering over sanitised values, duration
//! format/parse round-trips, ETA/duration agreement) and against the
//! behaviour of the Kotlin originals in `util/FormatUtils.kt`
//! (`sanitizeFileName`, `formatBytes`, `formatDuration`,
//! `parseClockToSec`, `formatViews`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use snaptube_core::filename::{
    dedupe_path, render_template, sanitize_filename, FALLBACK_FILENAME, MAX_FILENAME_CHARS,
};
use snaptube_core::format_utils::{
    format_bitrate, format_count, format_duration, format_eta, format_filesize, format_speed,
    parse_duration,
};
use snaptube_core::{MediaItem, MediaKind, Platform};

fn item(title: &str, uploader: Option<&str>) -> MediaItem {
    MediaItem {
        id: "dQw4w9WgXcQ".to_string(),
        url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(),
        title: title.to_string(),
        platform: Platform::YouTube,
        duration_secs: Some(212.0),
        thumbnail: None,
        uploader: uploader.map(str::to_string),
        kind: MediaKind::Video,
        view_count: Some(145_000_000),
        is_live: false,
    }
}

fn sample_item() -> MediaItem {
    item("My Video: Title?", Some("Some Channel"))
}

// ---------------------------------------------------------------------------
// sanitize_filename: edge cases
// ---------------------------------------------------------------------------

#[test]
fn sanitize_replaces_each_forbidden_character_individually() {
    for bad in ['/', '\\', '?', '%', '*', ':', '|', '"', '<', '>'] {
        assert_eq!(
            sanitize_filename(&format!("a{bad}b")),
            "a_b",
            "forbidden character {bad:?} must become an underscore"
        );
    }
}

#[test]
fn sanitize_replaces_control_characters_but_keeps_printable_unicode() {
    assert_eq!(sanitize_filename("a\tb\nc\rd\u{0}e"), "a_b_c_d_e");
    // Non-ASCII letters, accents, CJK and emoji are all preserved.
    assert_eq!(sanitize_filename("café — naïve"), "café — naïve");
    assert_eq!(sanitize_filename("বাংলা গান 🎵"), "বাংলা গান 🎵");
}

#[test]
fn sanitize_falls_back_when_nothing_usable_remains() {
    for input in ["", " ", "   ", ".", "...", ". . .", " . ", "\u{3000}"] {
        assert_eq!(
            sanitize_filename(input),
            FALLBACK_FILENAME,
            "input {input:?} should fall back"
        );
    }
    assert_eq!(FALLBACK_FILENAME, "snaptube_media");
}

#[test]
fn sanitize_underscores_are_usable_and_not_a_fallback() {
    // Forbidden-only input becomes underscores, which are a valid name.
    assert_eq!(sanitize_filename("???"), "___");
    assert_eq!(sanitize_filename("///"), "___");
    assert_eq!(sanitize_filename("\u{0}"), "_");
}

#[test]
fn sanitize_never_ends_with_dot_or_space_and_trims_leading_space() {
    for input in [
        "name.",
        "name ",
        "name. . .",
        "name. ",
        "  name  ",
        "name..",
    ] {
        let out = sanitize_filename(input);
        assert_eq!(out, "name", "input {input:?}");
        assert!(!out.ends_with('.') && !out.ends_with(' '));
    }
    // Leading dots are not stripped: only trailing ones are unsafe.
    assert_eq!(sanitize_filename("...hello"), "...hello");
    assert_eq!(sanitize_filename(".hidden file"), ".hidden file");
}

#[test]
fn sanitize_preserves_inner_punctuation_and_spacing() {
    assert_eq!(
        sanitize_filename("my.file  name (2024) [HD] - v2.mp3"),
        "my.file  name (2024) [HD] - v2.mp3"
    );
    assert_eq!(sanitize_filename("a & b's tune"), "a & b's tune");
}

#[test]
fn sanitize_enforces_the_180_character_cap() {
    assert_eq!(MAX_FILENAME_CHARS, 180);

    let out = sanitize_filename(&"a".repeat(500));
    assert_eq!(out.chars().count(), 180);

    // The cap counts characters, not bytes.
    let out = sanitize_filename(&"é".repeat(300));
    assert_eq!(out.chars().count(), 180);
    assert_eq!(out.len(), 360);

    // Exactly at the cap is untouched; one over loses exactly one.
    let exact = "b".repeat(180);
    assert_eq!(sanitize_filename(&exact), exact);
    assert_eq!(sanitize_filename(&"b".repeat(181)).chars().count(), 180);
}

#[test]
fn sanitize_truncation_retrims_an_exposed_trailing_dot_or_space() {
    // Character 180 is a dot: truncation must not leave it dangling.
    let mut name = "a".repeat(179);
    name.push('.');
    name.push_str(&"b".repeat(50));
    let out = sanitize_filename(&name);
    assert_eq!(out, "a".repeat(179));

    // Same for a space exposed at the cut point.
    let mut name = "a".repeat(179);
    name.push(' ');
    name.push_str(&"b".repeat(50));
    assert_eq!(sanitize_filename(&name), "a".repeat(179));
}

#[test]
fn sanitize_is_idempotent() {
    for input in [
        "My/Video:Title?",
        "  spaced name.  ",
        "???",
        "",
        "café 🎵.mp3",
    ] {
        let once = sanitize_filename(input);
        assert_eq!(sanitize_filename(&once), once, "input {input:?}");
    }
}

#[test]
fn sanitize_result_is_a_single_path_component() {
    let out = sanitize_filename("../../etc/passwd");
    assert!(!out.contains('/') && !out.contains('\\'));
    assert_eq!(Path::new(&out).components().count(), 1);
}

// ---------------------------------------------------------------------------
// render_template
// ---------------------------------------------------------------------------

#[test]
fn render_substitutes_all_supported_placeholders() {
    let it = sample_item();
    assert_eq!(
        render_template("%(title)s [%(id)s] by %(uploader)s", &it),
        "My Video_ Title_ [dQw4w9WgXcQ] by Some Channel"
    );
    assert_eq!(render_template("%(id)s", &it), "dQw4w9WgXcQ");
    // Repeated placeholders each expand.
    assert_eq!(
        render_template("%(title)s/%(title)s", &it),
        "My Video_ Title_/My Video_ Title_"
    );
}

#[test]
fn render_sanitises_values_but_not_template_literals() {
    let it = item("a/b\\c:d", Some("x?y|z"));
    // Slashes/colons inside substituted values are sanitised away, while
    // the literal separator written in the template itself survives.
    assert_eq!(
        render_template("%(uploader)s/%(title)s", &it),
        "x_y_z/a_b_c_d"
    );
}

#[test]
fn render_ext_is_empty_because_media_item_has_no_extension() {
    let it = sample_item();
    assert_eq!(
        render_template("%(title)s.%(ext)s", &it),
        "My Video_ Title_"
    );
    assert_eq!(render_template("file.%(ext)s", &it), "file");
    // A template that renders to nothing at all falls back.
    assert_eq!(render_template("%(ext)s", &it), FALLBACK_FILENAME);
}

#[test]
fn render_missing_or_empty_uploader_is_an_empty_string() {
    assert_eq!(
        render_template("[%(uploader)s] %(title)s", &item("Song", None)),
        "[] Song"
    );
    assert_eq!(
        render_template("[%(uploader)s] %(title)s", &item("Song", Some(""))),
        "[] Song"
    );
    assert_eq!(
        render_template("%(uploader)s", &item("Song", None)),
        FALLBACK_FILENAME
    );
}

#[test]
fn render_unusable_title_falls_back_through_sanitise() {
    // sanitize_filename maps an empty / dots-only title to the fallback,
    // and the template inherits that instead of producing "".
    assert_eq!(
        render_template("%(title)s", &item("", None)),
        FALLBACK_FILENAME
    );
    assert_eq!(
        render_template("%(title)s", &item("...", None)),
        FALLBACK_FILENAME
    );
}

#[test]
fn render_leaves_unknown_and_malformed_placeholders_verbatim() {
    let it = sample_item();
    assert_eq!(
        render_template("%(title)s/%(filepath)s", &it),
        "My Video_ Title_/%(filepath)s"
    );
    assert_eq!(
        render_template("%(playlist_index)s", &it),
        "%(playlist_index)s"
    );
    assert_eq!(render_template("%()s", &it), "%()s");
    // Missing the trailing `s`, or never closed: not a placeholder.
    assert_eq!(render_template("%(title)x", &it), "%(title)x");
    assert_eq!(render_template("%(title", &it), "%(title");
    assert_eq!(render_template("%(title)", &it), "%(title)");
}

#[test]
fn render_percent_escaping_and_lone_percents() {
    let it = sample_item();
    assert_eq!(
        render_template("100%% %(title)s", &it),
        "100% My Video_ Title_"
    );
    assert_eq!(render_template("%%(title)s", &it), "%(title)s");
    assert_eq!(render_template("100% sure", &it), "100% sure");
    assert_eq!(render_template("trailing %", &it), "trailing %");
    // A `%` inside a substituted title is sanitised, not an escape.
    assert_eq!(
        render_template("%(title)s", &item("100% legit", None)),
        "100_ legit"
    );
}

#[test]
fn render_empty_and_plain_templates() {
    let it = sample_item();
    assert_eq!(render_template("", &it), FALLBACK_FILENAME);
    assert_eq!(render_template("plain name", &it), "plain name");
    // Trailing dots/spaces of the whole render are stripped.
    assert_eq!(render_template("%(title)s. ", &it), "My Video_ Title_");
}

#[test]
fn render_then_sanitise_is_stable_for_download_filenames() {
    // The pipeline the engine uses: render a template, then treat the
    // result as a filename. Sanitising the render must change nothing
    // except a literal path separator written into the template.
    let it = item("AC/DC: Live?", Some("Band"));
    let rendered = render_template("%(uploader)s - %(title)s", &it);
    assert_eq!(rendered, "Band - AC_DC_ Live_");
    assert_eq!(sanitize_filename(&rendered), rendered);
}

// ---------------------------------------------------------------------------
// dedupe_path (integration with the other filename helpers)
// ---------------------------------------------------------------------------

fn exists_from(set: &HashSet<PathBuf>) -> impl Fn(&Path) -> bool + '_ {
    move |p: &Path| set.contains(p)
}

#[test]
fn dedupe_walks_counters_and_preserves_directory_and_extension() {
    let mut taken: HashSet<PathBuf> = HashSet::new();
    let base = PathBuf::from("/downloads/song.mp3");
    taken.insert(base.clone());
    let first = dedupe_path(&base, exists_from(&taken));
    assert_eq!(first, PathBuf::from("/downloads/song (1).mp3"));

    taken.insert(first);
    let second = dedupe_path(&base, exists_from(&taken));
    assert_eq!(second, PathBuf::from("/downloads/song (2).mp3"));
}

#[test]
fn dedupe_of_a_rendered_filename_avoids_collisions() {
    let it = sample_item();
    let name = format!("{}.mp3", render_template("%(title)s", &it));
    let taken: HashSet<PathBuf> = [PathBuf::from(&name)].into_iter().collect();
    let free = dedupe_path(Path::new(&name), exists_from(&taken));
    assert_eq!(free, PathBuf::from("My Video_ Title_ (1).mp3"));
    // The deduped name is itself already sanitised.
    assert_eq!(
        sanitize_filename(free.file_name().unwrap().to_str().unwrap()),
        free.file_name().unwrap().to_str().unwrap()
    );
}

// ---------------------------------------------------------------------------
// format_utils: filesize / speed / bitrate
// ---------------------------------------------------------------------------

#[test]
fn filesize_zero_is_the_placeholder_and_units_scale_by_1024() {
    assert_eq!(format_filesize(0), "—");
    assert_eq!(format_filesize(1024), "1 KB");
    assert_eq!(format_filesize(512 * 1024), "512 KB");
    assert_eq!(format_filesize(1024 * 1024), "1.0 MB");
    assert_eq!(format_filesize((3.7 * 1024.0 * 1024.0) as u64), "3.7 MB");
    assert_eq!(
        format_filesize((1.5 * 1024.0 * 1024.0 * 1024.0) as u64),
        "1.50 GB"
    );
}

#[test]
fn filesize_unit_boundaries_roll_over_cleanly() {
    // Just below 1 MiB stays in KB (rounding up inside the unit), and
    // exactly 1 MiB switches to MB; same at the GB boundary.
    assert_eq!(format_filesize(1024 * 1024 - 1), "1024 KB");
    assert_eq!(format_filesize(1024 * 1024), "1.0 MB");
    assert_eq!(format_filesize(1024 * 1024 * 1024 - 1), "1024.0 MB");
    assert_eq!(format_filesize(1024 * 1024 * 1024), "1.00 GB");
    // No TB step (matching Kotlin formatBytes): huge values stay in GB.
    assert_eq!(format_filesize(5 * 1024 * 1024 * 1024 * 1024), "5120.00 GB");
}

#[test]
fn speed_uses_bytes_below_one_kb_then_mirrors_filesize_scaling() {
    assert_eq!(format_speed(0), "0 B/s");
    assert_eq!(format_speed(1), "1 B/s");
    assert_eq!(format_speed(1023), "1023 B/s");
    assert_eq!(format_speed(1024), "1 KB/s");
    assert_eq!(format_speed(1024 * 1024 - 1), "1024 KB/s");
    assert_eq!(format_speed(1024 * 1024), "1.0 MB/s");
    assert_eq!(
        format_speed((1.5 * 1024.0 * 1024.0 * 1024.0) as u64),
        "1.50 GB/s"
    );
    // A zero filesize is the "unknown" placeholder, but a zero speed is
    // a real measurement and must render as such.
    assert_ne!(format_speed(0), format_filesize(0));
}

#[test]
fn bitrate_switches_from_kbps_to_mbps_at_1000() {
    assert_eq!(format_bitrate(0.0), "—");
    assert_eq!(format_bitrate(-192.0), "—");
    assert_eq!(format_bitrate(f64::NAN), "—");
    assert_eq!(format_bitrate(f64::INFINITY), "—");
    assert_eq!(format_bitrate(128.0), "128 kbps");
    assert_eq!(format_bitrate(192.0), "192 kbps");
    assert_eq!(format_bitrate(320.0), "320 kbps");
    assert_eq!(format_bitrate(999.0), "999 kbps");
    assert_eq!(format_bitrate(1000.0), "1.0 Mbps");
    assert_eq!(format_bitrate(1500.0), "1.5 Mbps");
    assert_eq!(format_bitrate(8000.0), "8.0 Mbps");
}

// ---------------------------------------------------------------------------
// format_utils: duration / ETA / parse_duration
// ---------------------------------------------------------------------------

#[test]
fn duration_renders_mm_ss_below_an_hour_and_h_mm_ss_above() {
    assert_eq!(format_duration(0.0), "00:00");
    assert_eq!(format_duration(7.0), "00:07");
    assert_eq!(format_duration(59.0), "00:59");
    assert_eq!(format_duration(60.0), "01:00");
    assert_eq!(format_duration(187.0), "03:07");
    assert_eq!(format_duration(3599.0), "59:59");
    assert_eq!(format_duration(3600.0), "1:00:00");
    assert_eq!(format_duration(3909.0), "1:05:09");
    assert_eq!(format_duration(86_399.0), "23:59:59");
    assert_eq!(format_duration(86_400.0), "24:00:00");
    assert_eq!(format_duration(360_000.0), "100:00:00");
}

#[test]
fn duration_collapses_invalid_input_and_truncates_fractions() {
    assert_eq!(format_duration(-1.0), "00:00");
    assert_eq!(format_duration(f64::NAN), "00:00");
    assert_eq!(format_duration(f64::INFINITY), "00:00");
    assert_eq!(format_duration(f64::NEG_INFINITY), "00:00");
    assert_eq!(format_duration(59.9), "00:59");
    assert_eq!(format_duration(187.999), "03:07");
}

#[test]
fn eta_agrees_with_duration_for_the_same_seconds() {
    for secs in [0_u64, 1, 5, 59, 60, 65, 3599, 3600, 3909, 86_400] {
        assert_eq!(
            format_eta(secs),
            format_duration(secs as f64),
            "secs {secs}"
        );
    }
    assert_eq!(format_eta(3909), "1:05:09");
}

#[test]
fn parse_duration_reads_every_form_format_duration_writes() {
    assert_eq!(parse_duration("00:00"), Some(0.0));
    assert_eq!(parse_duration("03:07"), Some(187.0));
    assert_eq!(parse_duration("59:59"), Some(3599.0));
    assert_eq!(parse_duration("1:05:09"), Some(3909.0));
    assert_eq!(parse_duration("24:00:00"), Some(86_400.0));
    // Plain seconds, fractions, and whitespace tolerance.
    assert_eq!(parse_duration("187"), Some(187.0));
    assert_eq!(parse_duration("03:07.5"), Some(187.5));
    assert_eq!(parse_duration("  03:07  "), Some(187.0));
    assert_eq!(parse_duration("1 : 02"), Some(62.0));
    // Components are not range-checked (matches the permissive parser).
    assert_eq!(parse_duration("1:60"), Some(120.0));
}

#[test]
fn parse_duration_rejects_unparseable_input() {
    for input in [
        "",
        "   ",
        "abc",
        "ab:cd",
        "1:02:03:04",
        "1::30",
        ":",
        "-30",
        "1:-30",
        "NaN",
        "inf",
        "1.5.2",
    ] {
        assert_eq!(parse_duration(input), None, "input {input:?}");
    }
}

#[test]
fn duration_format_and_parse_round_trip() {
    for secs in [
        0.0, 1.0, 7.0, 59.0, 60.0, 187.0, 3599.0, 3600.0, 3909.0, 86_400.0, 360_000.0,
    ] {
        assert_eq!(
            parse_duration(&format_duration(secs)),
            Some(secs),
            "secs {secs}"
        );
        assert_eq!(parse_duration(&format_eta(secs as u64)), Some(secs));
    }
}

// ---------------------------------------------------------------------------
// format_utils: counts
// ---------------------------------------------------------------------------

#[test]
fn count_is_plain_below_a_thousand_then_compacts_with_one_decimal() {
    assert_eq!(format_count(0), "0");
    assert_eq!(format_count(1), "1");
    assert_eq!(format_count(999), "999");
    assert_eq!(format_count(1_000), "1.0K");
    assert_eq!(format_count(1_200), "1.2K");
    assert_eq!(format_count(999_499), "999.5K");
    assert_eq!(format_count(1_000_000), "1.0M");
    assert_eq!(format_count(3_400_000), "3.4M");
    // The sample item's view count, as the UI would label it.
    assert_eq!(format_count(145_000_000), "145.0M");
    assert_eq!(format_count(1_000_000_000), "1.0B");
    assert_eq!(format_count(1_260_000_000), "1.3B");
    assert_eq!(format_count(1_000_000_000_000), "1.0T");
    assert_eq!(format_count(2_500_000_000_000), "2.5T");
}

#[test]
fn count_rounding_can_reach_the_top_of_a_magnitude() {
    // Values just under a boundary round to 1000.0 of the lower unit
    // rather than switching units early.
    assert_eq!(format_count(999_999), "1000.0K");
    assert_eq!(format_count(999_999_999), "1000.0M");
}

// ---------------------------------------------------------------------------
// Cross-function integration: a formatted download summary line
// ---------------------------------------------------------------------------

#[test]
fn download_summary_combines_filename_and_format_helpers() {
    // Mirrors how the download UI composes these helpers for one job:
    // sanitised template name, duration, size, speed, ETA and views.
    let it = item("Big Buck Bunny: 4K?", Some("Blender"));
    let name = render_template("%(uploader)s - %(title)s", &it);
    assert_eq!(name, "Blender - Big Buck Bunny_ 4K_");

    let summary = format!(
        "{} | {} | {} | {} | ETA {} | {} views",
        name,
        format_duration(it.duration_secs.unwrap()),
        format_filesize(52_428_800),
        format_speed(2 * 1024 * 1024),
        format_eta(65),
        format_count(it.view_count.unwrap())
    );
    assert_eq!(
        summary,
        "Blender - Big Buck Bunny_ 4K_ | 03:32 | 50.0 MB | 2.0 MB/s | ETA 01:05 | 145.0M views"
    );
    // And the duration shown in that summary parses back to the item's.
    assert_eq!(parse_duration("03:32"), it.duration_secs);
}
