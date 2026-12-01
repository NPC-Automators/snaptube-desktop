//! Integration tests for the yt-dlp boundary of `snaptube_engine`:
//! the pure argv builders in `ytdlp_args` and the output parsers in
//! `ytdlp_parse`, exercised only through the crates' public APIs.
//!
//! The argv tests pin the exact flags the Kotlin `YtDlpService` /
//! `DownloadManager` assembled, and — because external tools are only
//! ever spawned as argv arrays, never through a shell — verify that
//! shell metacharacters in user-controlled input (URLs, search
//! queries) stay inside a single argument instead of becoming separate
//! tokens a shell could act on.
//!
//! The parse tests use minimal hand-written fixtures shaped like real
//! `yt-dlp -J` / `--newline` output; no yt-dlp binary is invoked.

use std::path::Path;

use snaptube_core::presets::PresetKind;
use snaptube_core::{MediaKind, Platform};
use snaptube_engine::ytdlp_args::{download_args, extract_args, flat_playlist_args, search_args};
use snaptube_engine::ytdlp_parse::{
    parse_extract_json, parse_progress_line, parse_search_json_lines,
};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Value following `flag` in `args`; panics with context when absent.
fn value_after<'a>(args: &'a [String], flag: &str) -> &'a str {
    let pos = args
        .iter()
        .position(|a| a == flag)
        .unwrap_or_else(|| panic!("flag {flag} missing from {args:?}"));
    args.get(pos + 1)
        .map(|s| s.as_str())
        .unwrap_or_else(|| panic!("flag {flag} has no value in {args:?}"))
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

/// Tokens that would change meaning if an argv vector were ever joined
/// into a shell string: command separators, pipes, redirections and
/// substitution starters. None of them may appear as a standalone
/// argument produced by any builder.
const SHELL_TOKENS: &[&str] = &[
    ";", "&", "&&", "|", "||", ">", ">>", "<", "<<", "`", "$", "$(", "(", ")", "{", "}", "\n",
];

fn assert_no_shell_tokens(args: &[String]) {
    for arg in args {
        assert!(
            !SHELL_TOKENS.contains(&arg.as_str()),
            "shell token {arg:?} appeared as a separate argument in {args:?}"
        );
    }
}

/// Every builder's output for benign input must be shell-token free.
fn all_benign_argvs() -> Vec<Vec<String>> {
    vec![
        extract_args("https://www.youtube.com/watch?v=abc123"),
        extract_args("https://vimeo.com/12345"),
        download_args(
            "https://www.youtube.com/watch?v=abc123",
            PresetKind::ClassicMp3,
            192,
            "/downloads/%(title)s.%(ext)s",
            Some(Path::new("/home/user/cookies.txt")),
            &["en".to_string(), "bn".to_string()],
        ),
        download_args(
            "https://www.youtube.com/watch?v=abc123",
            PresetKind::Best,
            192,
            "/downloads/%(title)s.%(ext)s",
            None,
            &[],
        ),
        search_args("lofi beats", 20),
        flat_playlist_args("https://www.youtube.com/playlist?list=PL123", 50),
    ]
}

// ---------------------------------------------------------------------------
// extract_args
// ---------------------------------------------------------------------------

#[test]
fn extract_args_youtube_has_dump_flags_cap_and_player_clients() {
    let url = "https://www.youtube.com/watch?v=abc123";
    let args = extract_args(url);
    assert!(has_flag(&args, "--dump-single-json"));
    assert!(has_flag(&args, "--no-warnings"));
    assert_eq!(value_after(&args, "--playlist-end"), "25");
    assert_eq!(
        value_after(&args, "--extractor-args"),
        "youtube:player_client=default,android"
    );
    assert_eq!(args.last().map(String::as_str), Some(url));
    assert_no_shell_tokens(&args);
}

#[test]
fn extract_args_non_youtube_omits_extractor_args() {
    let url = "https://vimeo.com/12345";
    let args = extract_args(url);
    assert!(has_flag(&args, "--dump-single-json"));
    assert!(!has_flag(&args, "--extractor-args"));
    assert_eq!(args.last().map(String::as_str), Some(url));
}

// ---------------------------------------------------------------------------
// download_args
// ---------------------------------------------------------------------------

#[test]
fn download_args_have_progress_resume_selector_print_and_template() {
    let url = "https://www.youtube.com/watch?v=abc123";
    let template = "/downloads/%(title)s.%(ext)s";
    let args = download_args(url, PresetKind::High720, 192, template, None, &[]);
    for flag in ["--newline", "--progress", "--continue", "--no-warnings"] {
        assert!(has_flag(&args, flag), "missing {flag} in {args:?}");
    }
    assert_eq!(
        value_after(&args, "-f"),
        "bestvideo[height<=720][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=720]+bestaudio/best[height<=720]"
    );
    assert_eq!(value_after(&args, "--merge-output-format"), "mp4");
    assert_eq!(value_after(&args, "--print"), "after_move:filepath");
    assert_eq!(value_after(&args, "-o"), template);
    // The output template directly precedes the final URL argument.
    assert_eq!(args[args.len() - 3], "-o");
    assert_eq!(args[args.len() - 2], template);
    assert_eq!(args.last().map(String::as_str), Some(url));
    assert_no_shell_tokens(&args);
}

#[test]
fn download_args_classic_mp3_extracts_audio_at_requested_bitrate() {
    let args = download_args(
        "https://www.youtube.com/watch?v=abc123",
        PresetKind::ClassicMp3,
        256,
        "/music/song.%(ext)s",
        None,
        &[],
    );
    assert!(has_flag(&args, "-x"));
    assert_eq!(value_after(&args, "--audio-format"), "mp3");
    assert_eq!(value_after(&args, "--audio-quality"), "256K");
    assert!(has_flag(&args, "--add-metadata"));
    assert!(has_flag(&args, "--embed-thumbnail"));
    assert!(!has_flag(&args, "--merge-output-format"));
}

#[test]
fn download_args_fast_audio_has_no_postprocessing_flags() {
    let args = download_args(
        "https://www.youtube.com/watch?v=abc123",
        PresetKind::FastAudio,
        192,
        "/music/song.%(ext)s",
        None,
        &[],
    );
    assert_eq!(value_after(&args, "-f"), "bestaudio[ext=m4a]/bestaudio");
    for flag in [
        "-x",
        "--audio-format",
        "--merge-output-format",
        "--add-metadata",
        "--embed-thumbnail",
    ] {
        assert!(!has_flag(&args, flag), "unexpected {flag} in {args:?}");
    }
}

#[test]
fn download_args_include_cookies_and_subtitle_flags_only_when_given() {
    let cookies = Path::new("/home/user/cookies.txt");
    let langs = vec!["en".to_string(), "bn".to_string()];
    let with = download_args(
        "https://www.youtube.com/watch?v=abc123",
        PresetKind::Best,
        192,
        "/video/clip.%(ext)s",
        Some(cookies),
        &langs,
    );
    assert_eq!(value_after(&with, "--cookies"), "/home/user/cookies.txt");
    assert!(has_flag(&with, "--write-subs"));
    assert!(has_flag(&with, "--write-auto-subs"));
    // Languages travel as ONE comma-separated argument, not two.
    assert_eq!(value_after(&with, "--sub-langs"), "en,bn");
    assert_eq!(value_after(&with, "--convert-subs"), "srt");

    let without = download_args(
        "https://www.youtube.com/watch?v=abc123",
        PresetKind::Best,
        192,
        "/video/clip.%(ext)s",
        None,
        &[],
    );
    for flag in [
        "--cookies",
        "--write-subs",
        "--write-auto-subs",
        "--sub-langs",
    ] {
        assert!(
            !has_flag(&without, flag),
            "unexpected {flag} in {without:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// search_args / flat_playlist_args
// ---------------------------------------------------------------------------

#[test]
fn search_args_build_flat_ytsearch_target() {
    let args = search_args("lofi beats", 20);
    assert!(has_flag(&args, "--flat-playlist"));
    assert!(has_flag(&args, "--dump-single-json"));
    assert!(has_flag(&args, "--no-warnings"));
    assert_eq!(
        args.last().map(String::as_str),
        Some("ytsearch20:lofi beats")
    );
    assert_no_shell_tokens(&args);
}

#[test]
fn flat_playlist_args_cap_and_end_with_url() {
    let url = "https://www.youtube.com/playlist?list=PL123";
    let args = flat_playlist_args(url, 50);
    assert!(has_flag(&args, "--flat-playlist"));
    assert!(has_flag(&args, "--dump-single-json"));
    assert_eq!(value_after(&args, "--playlist-end"), "50");
    assert_eq!(args.last().map(String::as_str), Some(url));
    assert_no_shell_tokens(&args);
}

// ---------------------------------------------------------------------------
// Shell-safety: hostile input stays a single argument
// ---------------------------------------------------------------------------

#[test]
fn benign_argvs_contain_no_shell_tokens() {
    for args in all_benign_argvs() {
        assert_no_shell_tokens(&args);
    }
}

#[test]
fn hostile_url_stays_one_verbatim_final_argument() {
    // A URL stuffed with shell metacharacters: if this were ever built
    // as a shell string it would run `rm -rf /`. As an argv element it
    // is inert data, passed through byte-for-byte, exactly once.
    let hostile = "https://example.com/watch?v=1&x=2;rm -rf /|cat /etc/passwd`id`$(whoami)";
    let benign_len = extract_args("https://example.com/watch?v=1").len();
    let args = extract_args(hostile);
    assert_eq!(
        args.len(),
        benign_len,
        "hostile URL changed argv shape: {args:?}"
    );
    assert_eq!(args.last().map(String::as_str), Some(hostile));
    assert_eq!(args.iter().filter(|a| a.contains("rm -rf")).count(), 1);
    assert_no_shell_tokens(&args);

    let dl = download_args(
        hostile,
        PresetKind::Fast360,
        192,
        "/tmp/%(title)s.%(ext)s",
        None,
        &[],
    );
    assert_eq!(dl.last().map(String::as_str), Some(hostile));
    assert_no_shell_tokens(&dl);
}

#[test]
fn hostile_search_query_stays_inside_the_ytsearch_target() {
    let query = "cats; rm -rf / && echo pwned";
    let args = search_args(query, 5);
    // Still exactly one target argument, carrying the query verbatim.
    assert_eq!(
        args.last().map(String::as_str),
        Some("ytsearch5:cats; rm -rf / && echo pwned")
    );
    assert_no_shell_tokens(&args);
}

#[test]
fn no_argument_is_a_joined_shell_command() {
    // No builder may smuggle a whole command line into one argument:
    // flag values with spaces are limited to yt-dlp's own structured
    // values, and none may contain a command separator sequence.
    for args in all_benign_argvs() {
        for arg in &args {
            assert!(!arg.contains(';'), "semicolon in argument {arg:?}");
            assert!(!arg.contains("&&"), "&& in argument {arg:?}");
            assert!(!arg.contains('|'), "pipe in argument {arg:?}");
            assert!(!arg.contains('`'), "backtick in argument {arg:?}");
            assert!(!arg.contains("$("), "substitution in argument {arg:?}");
        }
    }
}

// ---------------------------------------------------------------------------
// parse_progress_line
// ---------------------------------------------------------------------------

#[test]
fn progress_line_full_shape_converts_units() {
    let update = parse_progress_line("[download]  45.3% of ~  10.24MiB at    1.50MiB/s ETA 00:05")
        .expect("progress line should parse");
    assert!((update.percent - 45.3).abs() < 0.001);
    assert_eq!(update.total, Some((10.24 * 1_048_576.0) as u64));
    assert_eq!(
        update.downloaded,
        ((10.24 * 1_048_576.0) as u64 as f64 * 45.3 / 100.0) as u64
    );
    assert_eq!(update.speed_bps, Some((1.50 * 1_048_576.0) as u64));
    assert_eq!(update.eta_secs, Some(5));
}

#[test]
fn progress_line_decimal_units_and_long_eta() {
    let update = parse_progress_line("[download] 10.0% of 500.00MB at 2.00MB/s ETA 01:02:03")
        .expect("progress line should parse");
    assert_eq!(update.total, Some(500_000_000));
    assert_eq!(update.downloaded, 50_000_000);
    assert_eq!(update.speed_bps, Some(2_000_000));
    assert_eq!(update.eta_secs, Some(3723));
}

#[test]
fn progress_line_unknown_speed_and_eta_are_none() {
    let update = parse_progress_line("[download] 12.5% of ~ 50.00MiB at Unknown speed ETA Unknown")
        .expect("progress line should parse");
    assert_eq!(update.total, Some((50.0 * 1_048_576.0) as u64));
    assert_eq!(update.speed_bps, None);
    assert_eq!(update.eta_secs, None);
}

#[test]
fn progress_line_completed_download_is_100_percent() {
    let update = parse_progress_line("[download] 100% of 10.00MiB in 00:00:05")
        .expect("completion line should parse");
    assert_eq!(update.percent, 100.0);
    assert_eq!(Some(update.downloaded), update.total);
}

#[test]
fn non_progress_lines_are_rejected() {
    for line in [
        "",
        "[download] Destination: /tmp/video.mp4",
        "[download] /tmp/video.mp4 has already been downloaded",
        "[Merger] Merging formats into \"/tmp/video.mp4\"",
        "[ExtractAudio] Destination: /tmp/song.mp3",
        "ERROR: Video unavailable",
        "45.3% of 10.24MiB at 1.50MiB/s ETA 00:05",
    ] {
        assert!(parse_progress_line(line).is_none(), "line parsed: {line:?}");
    }
}

// ---------------------------------------------------------------------------
// parse_extract_json — minimal fixtures
// ---------------------------------------------------------------------------

/// Smallest realistic single-video `-J` document: one muxed format,
/// one audio-only format, one storyboard (must be dropped), one
/// manual subtitle track.
const MINIMAL_VIDEO_JSON: &str = r#"{
    "id": "abc123XYZ",
    "title": "Minimal Fixture Video",
    "webpage_url": "https://www.youtube.com/watch?v=abc123XYZ",
    "duration": 95.0,
    "view_count": 42,
    "channel": "Fixture Channel",
    "_type": "video",
    "formats": [
        {"format_id": "sb0", "ext": "mhtml", "protocol": "mhtml", "vcodec": "none", "acodec": "none"},
        {"format_id": "18", "ext": "mp4", "height": 360, "width": 640, "vcodec": "avc1.42001E", "acodec": "mp4a.40.2", "filesize": 5000000, "format_note": "360p"},
        {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "abr": 128.0, "filesize_approx": 1500000}
    ],
    "subtitles": {
        "en": [{"ext": "vtt", "url": "https://example.com/subs/en.vtt", "name": "English"}]
    }
}"#;

#[test]
fn extract_json_minimal_video_fixture() {
    let result = parse_extract_json(MINIMAL_VIDEO_JSON).expect("fixture should parse");
    let item = &result.item;
    assert_eq!(item.id, "abc123XYZ");
    assert_eq!(item.title, "Minimal Fixture Video");
    assert_eq!(item.url, "https://www.youtube.com/watch?v=abc123XYZ");
    assert_eq!(item.platform, Platform::YouTube);
    assert_eq!(item.kind, MediaKind::Video);
    assert_eq!(item.duration_secs, Some(95.0));
    assert_eq!(item.view_count, Some(42));
    assert_eq!(item.uploader.as_deref(), Some("Fixture Channel"));
    // YouTube thumbnail fallback poster is synthesized from the id.
    assert_eq!(
        item.thumbnail.as_deref(),
        Some("https://i.ytimg.com/vi/abc123XYZ/hqdefault.jpg")
    );
    assert!(result.entries.is_empty());
}

#[test]
fn extract_json_minimal_fixture_formats_drop_storyboard() {
    let result = parse_extract_json(MINIMAL_VIDEO_JSON).expect("fixture should parse");
    let ids: Vec<&str> = result
        .formats
        .iter()
        .map(|f| f.format_id.as_str())
        .collect();
    assert_eq!(ids, vec!["18", "140"]);
    let muxed = &result.formats[0];
    assert_eq!(muxed.ext, "mp4");
    assert_eq!(muxed.height, Some(360));
    assert_eq!(muxed.filesize, Some(5_000_000));
    assert_eq!(muxed.note, "360p");
    let audio = &result.formats[1];
    assert_eq!(audio.vcodec, "none");
    // Exact size absent: the approximate size is used.
    assert_eq!(audio.filesize, Some(1_500_000));
}

#[test]
fn extract_json_minimal_fixture_subtitles() {
    let result = parse_extract_json(MINIMAL_VIDEO_JSON).expect("fixture should parse");
    assert_eq!(result.subtitles.len(), 1);
    let track = &result.subtitles[0];
    assert_eq!(track.lang, "en");
    assert_eq!(track.name, "English");
    assert_eq!(track.ext, "vtt");
    assert_eq!(track.url, "https://example.com/subs/en.vtt");
}

#[test]
fn extract_json_minimal_playlist_fixture() {
    let json = r#"{
        "id": "PLfixture",
        "title": "Fixture Playlist",
        "webpage_url": "https://www.youtube.com/playlist?list=PLfixture",
        "_type": "playlist",
        "entries": [
            {"id": "e1", "title": "Entry One", "url": "https://www.youtube.com/watch?v=e1", "duration": 30.0, "_type": "url"},
            {"id": "e2", "title": "Entry Two", "url": "https://www.youtube.com/watch?v=e2", "duration": 60.0, "_type": "url"}
        ]
    }"#;
    let result = parse_extract_json(json).expect("fixture should parse");
    assert_eq!(result.item.kind, MediaKind::Playlist);
    assert_eq!(result.item.title, "Fixture Playlist");
    assert!(result.formats.is_empty());
    assert_eq!(result.entries.len(), 2);
    assert_eq!(result.entries[0].id, "e1");
    assert_eq!(result.entries[1].duration_secs, Some(60.0));
}

#[test]
fn extract_json_rejects_blank_and_malformed_input() {
    assert!(parse_extract_json("").is_err());
    assert!(parse_extract_json("   \n ").is_err());
    assert!(parse_extract_json("{not json").is_err());
    assert!(parse_extract_json("[1,2,3]").is_err());
}

// ---------------------------------------------------------------------------
// parse_search_json_lines — minimal fixture
// ---------------------------------------------------------------------------

#[test]
fn search_json_lines_minimal_fixture_dedupes_and_skips_junk() {
    let text = concat!(
        "{\"id\":\"s1\",\"title\":\"First Hit\",\"url\":\"https://www.youtube.com/watch?v=s1\",\"duration\":61.0,\"view_count\":7}\n",
        "WARNING: unable to extract something\n",
        "{\"id\":\"s2\",\"title\":\"Second Hit\",\"url\":\"https://www.youtube.com/watch?v=s2\",\"duration\":122.0}\n",
        "{\"id\":\"s1copy\",\"title\":\"Duplicate URL\",\"url\":\"https://www.youtube.com/watch?v=s1\",\"duration\":61.0}\n"
    );
    let items = parse_search_json_lines(text);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].id, "s1");
    assert_eq!(items[0].title, "First Hit");
    assert_eq!(items[0].platform, Platform::YouTube);
    assert_eq!(items[0].view_count, Some(7));
    assert_eq!(items[1].id, "s2");
    assert_eq!(items[1].duration_secs, Some(122.0));
}
