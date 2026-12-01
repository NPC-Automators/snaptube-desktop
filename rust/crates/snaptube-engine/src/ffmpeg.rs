//! ffmpeg argument builders and runner.
//!
//! Ported from the Kotlin engine: the only direct ffmpeg invocation in
//! the original is `convertLocalVideoToMp3` in `DownloadManager.kt`,
//! which ran
//! `ffmpeg -y -i <src> -vn -codec:a libmp3lame -b:a <bitrate>k
//! -map_metadata 0 <out>`; merging separate video/audio streams and
//! embedding cover art were previously delegated to yt-dlp's ffmpeg
//! post-processors (`--merge-output-format`, `--embed-thumbnail`).
//!
//! All builders are pure: they return argv arrays (without the program
//! name) and never spawn a process. [`run_ffmpeg`] is the sole runner
//! and, like everywhere else in the engine, spawns ffmpeg as an argv
//! array via `tokio::process::Command` — never through a shell.

use std::path::Path;

use crate::error::{EngineError, EngineResult};
use crate::toolchain::ToolPaths;

/// Lossy string form of a path, as passed to ffmpeg on the command line.
fn path_arg(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Arguments to merge a video-only file and an audio-only file into a
/// single container, copying both streams without re-encoding:
///
/// `-y -i <video> -i <audio> -map 0:v:0 -map 1:a:0 -c copy <out>`
pub fn merge_args(video: &Path, audio: &Path, out: &Path) -> Vec<String> {
    vec![
        "-y".to_string(),
        "-i".to_string(),
        path_arg(video),
        "-i".to_string(),
        path_arg(audio),
        "-map".to_string(),
        "0:v:0".to_string(),
        "-map".to_string(),
        "1:a:0".to_string(),
        "-c".to_string(),
        "copy".to_string(),
        path_arg(out),
    ]
}

/// Arguments to convert any media file to MP3 at `bitrate` kbps,
/// mirroring the Kotlin `convertLocalVideoToMp3` command exactly
/// (video dropped, `libmp3lame`, source metadata carried over):
///
/// `-y -i <input> -vn -codec:a libmp3lame -b:a <bitrate>k
/// -map_metadata 0 <out>`
pub fn to_mp3_args(input: &Path, out: &Path, bitrate: u32) -> Vec<String> {
    vec![
        "-y".to_string(),
        "-i".to_string(),
        path_arg(input),
        "-vn".to_string(),
        "-codec:a".to_string(),
        "libmp3lame".to_string(),
        "-b:a".to_string(),
        format!("{bitrate}k"),
        "-map_metadata".to_string(),
        "0".to_string(),
        path_arg(out),
    ]
}

/// Arguments to embed `img` as the cover art of an MP3, mirroring what
/// yt-dlp's `--embed-thumbnail` post-processor does for MP3 files:
///
/// `-y -i <mp3> -i <img> -map 0:a -map 1:0 -c copy -id3v2_version 3
/// -metadata:s:v title=Album cover -metadata:s:v comment=Cover (front)
/// <tmp_out>`
///
/// ffmpeg cannot rewrite a file in place, so the output path is the
/// MP3 path with its extension replaced by `tmp.mp3`
/// (e.g. `song.mp3` becomes `song.tmp.mp3`); the caller renames the
/// result over the original once [`run_ffmpeg`] succeeds.
pub fn embed_thumbnail_args(mp3: &Path, img: &Path) -> Vec<String> {
    let tmp_out = mp3.with_extension("tmp.mp3");
    vec![
        "-y".to_string(),
        "-i".to_string(),
        path_arg(mp3),
        "-i".to_string(),
        path_arg(img),
        "-map".to_string(),
        "0:a".to_string(),
        "-map".to_string(),
        "1:0".to_string(),
        "-c".to_string(),
        "copy".to_string(),
        "-id3v2_version".to_string(),
        "3".to_string(),
        "-metadata:s:v".to_string(),
        "title=Album cover".to_string(),
        "-metadata:s:v".to_string(),
        "comment=Cover (front)".to_string(),
        path_arg(&tmp_out),
    ]
}

/// Run ffmpeg (located via `tools`) with `args` — an argv array as
/// built by the builders in this module, without the program name.
///
/// Fails with [`EngineError::ToolMissing`] when no ffmpeg executable
/// was located, [`EngineError::Io`] when the process cannot be
/// spawned, and [`EngineError::Process`] carrying ffmpeg's stderr
/// when it exits with a non-zero status.
pub async fn run_ffmpeg(tools: &ToolPaths, args: &[String]) -> EngineResult<()> {
    let ffmpeg = tools
        .ffmpeg
        .as_ref()
        .ok_or_else(|| EngineError::ToolMissing("ffmpeg".to_string()))?;

    let output = tokio::process::Command::new(ffmpeg)
        .args(args)
        .output()
        .await?;

    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stderr = if stderr.is_empty() {
            format!("ffmpeg exited with status {}", output.status)
        } else {
            stderr
        };
        Err(EngineError::Process {
            tool: "ffmpeg".to_string(),
            stderr,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(args: &[&str]) -> Vec<String> {
        args.iter().map(|arg| (*arg).to_string()).collect()
    }

    #[test]
    fn merge_args_copies_both_streams_without_reencoding() {
        let args = merge_args(
            Path::new("/downloads/video.webm"),
            Path::new("/downloads/audio.m4a"),
            Path::new("/downloads/video.mp4"),
        );
        assert_eq!(
            args,
            strings(&[
                "-y",
                "-i",
                "/downloads/video.webm",
                "-i",
                "/downloads/audio.m4a",
                "-map",
                "0:v:0",
                "-map",
                "1:a:0",
                "-c",
                "copy",
                "/downloads/video.mp4",
            ])
        );
    }

    #[test]
    fn merge_args_preserves_paths_with_spaces() {
        let args = merge_args(
            Path::new("my video.f137.mp4"),
            Path::new("my video.f140.m4a"),
            Path::new("my video.mp4"),
        );
        // Each path stays a single argv element; no shell quoting is added.
        assert_eq!(args[2], "my video.f137.mp4");
        assert_eq!(args[4], "my video.f140.m4a");
        assert_eq!(args[args.len() - 1], "my video.mp4");
    }

    #[test]
    fn to_mp3_args_matches_kotlin_conversion_command() {
        let args = to_mp3_args(
            Path::new("/downloads/video.mp4"),
            Path::new("/downloads/video.mp3"),
            192,
        );
        assert_eq!(
            args,
            strings(&[
                "-y",
                "-i",
                "/downloads/video.mp4",
                "-vn",
                "-codec:a",
                "libmp3lame",
                "-b:a",
                "192k",
                "-map_metadata",
                "0",
                "/downloads/video.mp3",
            ])
        );
    }

    #[test]
    fn to_mp3_args_uses_requested_bitrate() {
        for (bitrate, expected) in [(128, "128k"), (192, "192k"), (320, "320k")] {
            let args = to_mp3_args(Path::new("in.m4a"), Path::new("out.mp3"), bitrate);
            let pos = args
                .iter()
                .position(|arg| arg == "-b:a")
                .expect("-b:a flag present");
            assert_eq!(args[pos + 1], expected);
        }
    }

    #[test]
    fn embed_thumbnail_args_maps_audio_and_cover_to_tmp_output() {
        let args = embed_thumbnail_args(
            Path::new("/music/song.mp3"),
            Path::new("/music/cover.jpg"),
        );
        assert_eq!(
            args,
            strings(&[
                "-y",
                "-i",
                "/music/song.mp3",
                "-i",
                "/music/cover.jpg",
                "-map",
                "0:a",
                "-map",
                "1:0",
                "-c",
                "copy",
                "-id3v2_version",
                "3",
                "-metadata:s:v",
                "title=Album cover",
                "-metadata:s:v",
                "comment=Cover (front)",
                "/music/song.tmp.mp3",
            ])
        );
    }

    #[test]
    fn embed_thumbnail_args_never_writes_in_place() {
        let args = embed_thumbnail_args(Path::new("track.mp3"), Path::new("art.png"));
        let out = args.last().expect("output path present");
        assert_ne!(out, "track.mp3");
        assert_eq!(out, "track.tmp.mp3");
    }

    #[test]
    fn builders_do_not_include_program_name() {
        for args in [
            merge_args(Path::new("v.mp4"), Path::new("a.m4a"), Path::new("o.mp4")),
            to_mp3_args(Path::new("i.mp4"), Path::new("o.mp3"), 192),
            embed_thumbnail_args(Path::new("s.mp3"), Path::new("c.jpg")),
        ] {
            assert_eq!(args.first().map(String::as_str), Some("-y"));
            assert!(!args.iter().any(|arg| arg == "ffmpeg"));
        }
    }
}
