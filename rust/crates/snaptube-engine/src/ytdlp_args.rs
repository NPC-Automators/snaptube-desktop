//! Pure yt-dlp argv builders (Kotlin `YtDlpService` + the command
//! assembly in `DownloadManager.executeDownload`).
//!
//! Every function returns the argument vector that follows the yt-dlp
//! program / prefix args (see `toolchain::ytdlp_command`); the target
//! URL or search term is always the last element. Nothing here spawns a
//! process, touches the filesystem, or builds a shell string — callers
//! pass the returned vector straight to `tokio::process::Command`.
//!
//! Flag provenance:
//! - Extraction mirrors `YtDlpService.extractInfo`: `--dump-single-json`,
//!   `--no-warnings`, a 25-entry playlist cap, and — for YouTube only —
//!   the `default,android` player clients, which make yt-dlp return the
//!   muxed progressive MP4 (e.g. format 18) alongside the adaptive HD
//!   streams.
//! - Flat listings mirror `YtDlpService.runFlatPlaylist`:
//!   `--flat-playlist --dump-single-json --no-warnings`, with the
//!   `--playlist-end` cap used by `fetchChannelOrPlaylist`.
//! - Downloads mirror `DownloadManager.executeDownload`: newline
//!   progress output, resume, the preset's `-f` selector, the MP3 /
//!   merge post-processing, metadata + thumbnail embedding, subtitle
//!   download/conversion, cookies, a final-path `--print`, and the
//!   `-o` output template. Format selection and postprocessor choice
//!   are delegated to `snaptube_core::presets` so the Kotlin quick
//!   presets live in exactly one place.

use std::path::Path;

use snaptube_core::detect::detect_platform;
use snaptube_core::presets::{format_selector, postprocessors, PresetKind};
use snaptube_core::Platform;

/// Arguments for a full metadata extraction (`yt-dlp -J` equivalent):
/// dump the info JSON for `url` without downloading anything.
///
/// Playlists are capped at 25 entries, matching the Kotlin service.
/// YouTube URLs additionally request the `default,android` player
/// clients (see the module docs); other platforms get no extractor
/// args. The URL is the final argument.
pub fn extract_args(url: &str) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "--dump-single-json".to_string(),
        "--no-warnings".to_string(),
        "--playlist-end".to_string(),
        "25".to_string(),
    ];
    if detect_platform(url) == Platform::YouTube {
        args.push("--extractor-args".to_string());
        args.push("youtube:player_client=default,android".to_string());
    }
    args.push(url.to_string());
    args
}

/// Arguments for downloading `url` with a quick preset.
///
/// - `-f` is `snaptube_core::presets::format_selector(preset, mp3_bitrate)`.
/// - Post-processing is translated from
///   `snaptube_core::presets::postprocessors` into real yt-dlp flags:
///   Classic MP3 becomes `-x --audio-format mp3 --audio-quality <n>K`,
///   video presets become `--merge-output-format mp4`, and any preset
///   carrying the embed descriptors gets `--add-metadata` and
///   `--embed-thumbnail` (Fast Audio carries none, so it stays a pure
///   native-stream download).
/// - When `subtitle_langs` contains at least one non-blank language,
///   subtitles and auto-captions are written and converted to SRT,
///   with the languages passed as one comma-separated `--sub-langs`
///   value (blank entries are dropped).
/// - When `cookies` is `Some`, `--cookies <path>` is appended; the
///   caller is responsible for only passing a path that exists (the
///   Kotlin code checked `File.isFile` before adding the flag).
/// - The final resolved file path is requested with
///   `--print after_move:filepath`, then `-o <output_template>`, and
///   the URL comes last.
pub fn download_args(
    url: &str,
    preset: PresetKind,
    mp3_bitrate: u32,
    output_template: &str,
    cookies: Option<&Path>,
    subtitle_langs: &[String],
) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "--newline".to_string(),
        "--progress".to_string(),
        "--continue".to_string(),
        "--no-warnings".to_string(),
        "-f".to_string(),
        format_selector(preset, mp3_bitrate),
    ];

    let descriptors = postprocessors(preset, mp3_bitrate);
    if descriptors.iter().any(|d| d == "extract-audio:mp3") {
        args.push("-x".to_string());
        args.push("--audio-format".to_string());
        args.push("mp3".to_string());
        args.push("--audio-quality".to_string());
        args.push(format!("{mp3_bitrate}K"));
    } else if descriptors.iter().any(|d| d == "merge-output-format:mp4") {
        args.push("--merge-output-format".to_string());
        args.push("mp4".to_string());
    }
    if descriptors.iter().any(|d| d == "add-metadata") {
        args.push("--add-metadata".to_string());
    }
    if descriptors.iter().any(|d| d == "embed-thumbnail") {
        args.push("--embed-thumbnail".to_string());
    }

    let langs: Vec<&str> = subtitle_langs
        .iter()
        .map(|lang| lang.trim())
        .filter(|lang| !lang.is_empty())
        .collect();
    if !langs.is_empty() {
        args.push("--write-subs".to_string());
        args.push("--write-auto-subs".to_string());
        args.push("--sub-langs".to_string());
        args.push(langs.join(","));
        args.push("--convert-subs".to_string());
        args.push("srt".to_string());
    }

    if let Some(path) = cookies {
        args.push("--cookies".to_string());
        args.push(path.to_string_lossy().into_owned());
    }

    args.push("--print".to_string());
    args.push("after_move:filepath".to_string());
    args.push("-o".to_string());
    args.push(output_template.to_string());
    args.push(url.to_string());
    args
}

/// Arguments for a YouTube search: a flat listing of the
/// `ytsearch<limit>:` pseudo-URL for `query`, exactly as the Kotlin
/// `search` builds its target for `runFlatPlaylist`. The search target
/// is the final (and only non-flag) argument.
pub fn search_args(query: &str, limit: u32) -> Vec<String> {
    vec![
        "--flat-playlist".to_string(),
        "--dump-single-json".to_string(),
        "--no-warnings".to_string(),
        format!("ytsearch{limit}:{query}"),
    ]
}

/// Arguments for listing a playlist / channel page without extracting
/// every entry: `--flat-playlist` with a `--playlist-end <limit>` cap,
/// mirroring `fetchChannelOrPlaylist`. The URL is the final argument.
pub fn flat_playlist_args(url: &str, limit: u32) -> Vec<String> {
    vec![
        "--flat-playlist".to_string(),
        "--dump-single-json".to_string(),
        "--no-warnings".to_string(),
        "--playlist-end".to_string(),
        limit.to_string(),
        url.to_string(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn strings(expected: &[&str]) -> Vec<String> {
        expected.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn extract_args_for_youtube_include_player_clients_and_cap() {
        let args = extract_args("https://www.youtube.com/watch?v=abc123");
        assert_eq!(
            args,
            strings(&[
                "--dump-single-json",
                "--no-warnings",
                "--playlist-end",
                "25",
                "--extractor-args",
                "youtube:player_client=default,android",
                "https://www.youtube.com/watch?v=abc123",
            ])
        );
    }

    #[test]
    fn extract_args_for_non_youtube_skip_extractor_args() {
        let args = extract_args("https://vimeo.com/12345");
        assert_eq!(
            args,
            strings(&[
                "--dump-single-json",
                "--no-warnings",
                "--playlist-end",
                "25",
                "https://vimeo.com/12345",
            ])
        );
        assert!(!args.iter().any(|a| a == "--extractor-args"));
    }

    #[test]
    fn search_args_build_ytsearch_target() {
        let args = search_args("lofi beats", 20);
        assert_eq!(
            args,
            strings(&[
                "--flat-playlist",
                "--dump-single-json",
                "--no-warnings",
                "ytsearch20:lofi beats",
            ])
        );
    }

    #[test]
    fn flat_playlist_args_cap_entries_and_end_with_url() {
        let url = "https://www.youtube.com/playlist?list=PL123";
        let args = flat_playlist_args(url, 50);
        assert_eq!(
            args,
            strings(&[
                "--flat-playlist",
                "--dump-single-json",
                "--no-warnings",
                "--playlist-end",
                "50",
                url,
            ])
        );
    }

    #[test]
    fn download_args_fast_audio_is_native_with_no_postprocessing() {
        let args = download_args(
            "https://www.youtube.com/watch?v=abc123",
            PresetKind::FastAudio,
            192,
            "/music/%(title)s.%(ext)s",
            None,
            &[],
        );
        assert_eq!(
            args,
            strings(&[
                "--newline",
                "--progress",
                "--continue",
                "--no-warnings",
                "-f",
                "bestaudio[ext=m4a]/bestaudio",
                "--print",
                "after_move:filepath",
                "-o",
                "/music/%(title)s.%(ext)s",
                "https://www.youtube.com/watch?v=abc123",
            ])
        );
    }

    #[test]
    fn download_args_classic_mp3_converts_at_bitrate_and_embeds() {
        let args = download_args(
            "https://www.youtube.com/watch?v=abc123",
            PresetKind::ClassicMp3,
            320,
            "/music/song.%(ext)s",
            None,
            &[],
        );
        let pos = |flag: &str| args.iter().position(|a| a == flag).unwrap();
        assert_eq!(args[pos("-f") + 1], "bestaudio/best");
        assert!(args.iter().any(|a| a == "-x"));
        assert_eq!(args[pos("--audio-format") + 1], "mp3");
        assert_eq!(args[pos("--audio-quality") + 1], "320K");
        assert!(args.iter().any(|a| a == "--add-metadata"));
        assert!(args.iter().any(|a| a == "--embed-thumbnail"));
        assert!(!args.iter().any(|a| a == "--merge-output-format"));
    }

    #[test]
    fn download_args_video_preset_merges_to_mp4() {
        let args = download_args(
            "https://www.youtube.com/watch?v=abc123",
            PresetKind::High720,
            192,
            "/video/clip.%(ext)s",
            None,
            &[],
        );
        let pos = |flag: &str| args.iter().position(|a| a == flag).unwrap();
        assert_eq!(
            args[pos("-f") + 1],
            "bestvideo[height<=720][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=720]+bestaudio/best[height<=720]"
        );
        assert_eq!(args[pos("--merge-output-format") + 1], "mp4");
        assert!(!args.iter().any(|a| a == "-x"));
    }

    #[test]
    fn download_args_include_cookies_and_subtitles() {
        let cookies = PathBuf::from("/home/user/cookies.txt");
        let langs = vec!["en".to_string(), "bn".to_string()];
        let args = download_args(
            "https://www.youtube.com/watch?v=abc123",
            PresetKind::Best,
            192,
            "/video/clip.%(ext)s",
            Some(&cookies),
            &langs,
        );
        let pos = |flag: &str| args.iter().position(|a| a == flag).unwrap();
        assert_eq!(args[pos("--cookies") + 1], "/home/user/cookies.txt");
        assert!(args.iter().any(|a| a == "--write-subs"));
        assert!(args.iter().any(|a| a == "--write-auto-subs"));
        assert_eq!(args[pos("--sub-langs") + 1], "en,bn");
        assert_eq!(args[pos("--convert-subs") + 1], "srt");
        // The URL is always last, after the output template.
        assert_eq!(
            args.last().unwrap(),
            "https://www.youtube.com/watch?v=abc123"
        );
        assert_eq!(args[pos("-o") + 1], "/video/clip.%(ext)s");
    }

    #[test]
    fn download_args_omit_cookies_and_subs_when_absent() {
        let args = download_args(
            "https://example.com/video",
            PresetKind::Fast360,
            192,
            "/video/clip.%(ext)s",
            None,
            &[],
        );
        assert!(!args.iter().any(|a| a == "--cookies"));
        assert!(!args.iter().any(|a| a == "--write-subs"));
        assert!(!args.iter().any(|a| a == "--sub-langs"));
    }

    #[test]
    fn download_args_drop_blank_subtitle_langs() {
        let langs = vec!["  ".to_string(), " en ".to_string()];
        let args = download_args(
            "https://example.com/video",
            PresetKind::Fast360,
            192,
            "/video/clip.%(ext)s",
            None,
            &langs,
        );
        let pos = args.iter().position(|a| a == "--sub-langs").unwrap();
        assert_eq!(args[pos + 1], "en");

        let all_blank = download_args(
            "https://example.com/video",
            PresetKind::Fast360,
            192,
            "/video/clip.%(ext)s",
            None,
            &[" ".to_string()],
        );
        assert!(!all_blank.iter().any(|a| a == "--write-subs"));
    }
}
