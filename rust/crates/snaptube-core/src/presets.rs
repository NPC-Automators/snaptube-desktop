//! Download presets: the quick format choices offered by the format
//! picker (Kotlin `FormatPickerDialog` + the quick formats built in
//! `YtDlpService` / resolved in `DownloadManager.resolveQuickPreset`).
//!
//! Each preset maps to:
//! - a yt-dlp format selector string ([`format_selector`]), taken verbatim
//!   from the Kotlin quick formats, and
//! - a list of postprocessor descriptors ([`postprocessors`]), expressed
//!   as data (not CLI arguments) so the engine layer can translate them
//!   into yt-dlp `--postprocessor-args` / ffmpeg arguments. Descriptors
//!   use the forms `name`, `name:value` and `ffmpeg:<ffmpeg args>`.

use serde::{Deserialize, Serialize};

/// A named download preset, as stored on a `DownloadJob`.
///
/// Serialized in camelCase to match the Kotlin/JS side:
/// `fastAudio`, `classicMp3`, `fast360`, `high720`, `best`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PresetKind {
    /// Quick music "Fast": native M4A/Opus audio, no conversion.
    FastAudio,
    /// Quick music "Classic MP3": best audio, converted to MP3 by ffmpeg
    /// at the configured bitrate, with cover art and ID3 tags.
    ClassicMp3,
    /// Quick video "Fast (360p)": MP4, lightweight playback.
    Fast360,
    /// Quick video "High quality (720p)": MP4 HD video + audio.
    High720,
    /// "Best Quality": best MP4 video merged with best M4A audio.
    Best,
}

/// Static description of one preset for display in the format picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Preset {
    pub kind: PresetKind,
    pub label: &'static str,
    pub description: &'static str,
}

/// All presets, in the order the Kotlin picker presents them:
/// music presets first (Fast, Classic MP3), then video presets
/// (Fast 360p, High quality 720p, Best).
pub fn presets() -> Vec<Preset> {
    vec![
        Preset {
            kind: PresetKind::FastAudio,
            label: "Fast Audio",
            description: "M4A / Opus native audio",
        },
        Preset {
            kind: PresetKind::ClassicMp3,
            label: "Classic MP3",
            description: "MP3 with FFmpeg conversion, cover & ID3 tags",
        },
        Preset {
            kind: PresetKind::Fast360,
            label: "Fast (360p)",
            description: "MP4 \u{2022} Lightweight playback",
        },
        Preset {
            kind: PresetKind::High720,
            label: "High quality (720p)",
            description: "MP4 \u{2022} HD Video + Audio",
        },
        Preset {
            kind: PresetKind::Best,
            label: "Best Quality",
            description: "MP4 \u{2022} Best video + audio",
        },
    ]
}

/// The yt-dlp `-f` format selector for a preset.
///
/// The selector strings are the Kotlin quick-format selectors verbatim.
/// `mp3_bitrate` does not influence any selector: for
/// [`PresetKind::ClassicMp3`] the bitrate is applied by the conversion
/// postprocessor (see [`postprocessors`]), exactly as in Kotlin, where
/// the MP3 presets all download with `bestaudio/best` and convert with
/// `--audio-quality <bitrate>K`.
pub fn format_selector(preset: PresetKind, mp3_bitrate: u32) -> String {
    let _ = mp3_bitrate;
    match preset {
        PresetKind::FastAudio => "bestaudio[ext=m4a]/bestaudio".to_string(),
        PresetKind::ClassicMp3 => "bestaudio/best".to_string(),
        PresetKind::Fast360 => {
            "bestvideo[height<=360][ext=mp4]+bestaudio[ext=m4a]/best[height<=360][ext=mp4]/best[height<=360]"
                .to_string()
        }
        PresetKind::High720 => {
            "bestvideo[height<=720][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=720]+bestaudio/best[height<=720]"
                .to_string()
        }
        PresetKind::Best => {
            "bestvideo[ext=mp4]+bestaudio[ext=m4a]/bestvideo+bestaudio/best".to_string()
        }
    }
}

/// Postprocessor descriptors for a preset, as data.
///
/// - [`PresetKind::FastAudio`]: none — the native audio stream is kept
///   as-is, which is what makes it the fast option.
/// - [`PresetKind::ClassicMp3`]: extract the audio and convert it to
///   MP3 with ffmpeg at `mp3_bitrate` kbps (`ffmpeg:-b:a <bitrate>k`,
///   mirroring the Kotlin `-x --audio-format mp3 --audio-quality
///   <bitrate>K` step and its local `libmp3lame -b:a <bitrate>k`
///   conversion), then embed the thumbnail as cover art and add
///   metadata / ID3 tags.
/// - Video presets: merge the selected video + audio streams into an
///   MP4 container (Kotlin `--merge-output-format mp4`), then embed the
///   thumbnail and add metadata.
pub fn postprocessors(preset: PresetKind, mp3_bitrate: u32) -> Vec<String> {
    match preset {
        PresetKind::FastAudio => Vec::new(),
        PresetKind::ClassicMp3 => vec![
            "extract-audio:mp3".to_string(),
            format!("ffmpeg:-b:a {mp3_bitrate}k"),
            "embed-thumbnail".to_string(),
            "add-metadata".to_string(),
        ],
        PresetKind::Fast360 | PresetKind::High720 | PresetKind::Best => vec![
            "merge-output-format:mp4".to_string(),
            "embed-thumbnail".to_string(),
            "add-metadata".to_string(),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_lists_all_five_in_picker_order() {
        let all = presets();
        assert_eq!(all.len(), 5);
        let kinds: Vec<PresetKind> = all.iter().map(|p| p.kind).collect();
        assert_eq!(
            kinds,
            vec![
                PresetKind::FastAudio,
                PresetKind::ClassicMp3,
                PresetKind::Fast360,
                PresetKind::High720,
                PresetKind::Best,
            ]
        );
        for preset in &all {
            assert!(!preset.label.is_empty());
            assert!(!preset.description.is_empty());
        }
    }

    #[test]
    fn preset_kind_serializes_camel_case() {
        assert_eq!(
            serde_json::to_string(&PresetKind::FastAudio).unwrap(),
            "\"fastAudio\""
        );
        assert_eq!(
            serde_json::to_string(&PresetKind::ClassicMp3).unwrap(),
            "\"classicMp3\""
        );
        assert_eq!(
            serde_json::to_string(&PresetKind::Fast360).unwrap(),
            "\"fast360\""
        );
        assert_eq!(
            serde_json::to_string(&PresetKind::High720).unwrap(),
            "\"high720\""
        );
        assert_eq!(
            serde_json::to_string(&PresetKind::Best).unwrap(),
            "\"best\""
        );
        assert_eq!(
            serde_json::from_str::<PresetKind>("\"classicMp3\"").unwrap(),
            PresetKind::ClassicMp3
        );
    }

    #[test]
    fn selectors_match_kotlin_quick_formats() {
        assert_eq!(
            format_selector(PresetKind::FastAudio, 192),
            "bestaudio[ext=m4a]/bestaudio"
        );
        assert_eq!(
            format_selector(PresetKind::ClassicMp3, 192),
            "bestaudio/best"
        );
        assert_eq!(
            format_selector(PresetKind::Fast360, 192),
            "bestvideo[height<=360][ext=mp4]+bestaudio[ext=m4a]/best[height<=360][ext=mp4]/best[height<=360]"
        );
        assert_eq!(
            format_selector(PresetKind::High720, 192),
            "bestvideo[height<=720][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=720]+bestaudio/best[height<=720]"
        );
        assert_eq!(
            format_selector(PresetKind::Best, 192),
            "bestvideo[ext=mp4]+bestaudio[ext=m4a]/bestvideo+bestaudio/best"
        );
    }

    #[test]
    fn selector_does_not_depend_on_mp3_bitrate() {
        for kind in [
            PresetKind::FastAudio,
            PresetKind::ClassicMp3,
            PresetKind::Fast360,
            PresetKind::High720,
            PresetKind::Best,
        ] {
            assert_eq!(format_selector(kind, 128), format_selector(kind, 320));
        }
    }

    #[test]
    fn classic_mp3_postprocessors_carry_the_bitrate() {
        let pp = postprocessors(PresetKind::ClassicMp3, 192);
        assert_eq!(pp[0], "extract-audio:mp3");
        assert!(pp.iter().any(|d| d == "ffmpeg:-b:a 192k"));
        assert!(pp.iter().any(|d| d == "embed-thumbnail"));
        assert!(pp.iter().any(|d| d == "add-metadata"));

        let pp320 = postprocessors(PresetKind::ClassicMp3, 320);
        assert!(pp320.iter().any(|d| d == "ffmpeg:-b:a 320k"));
        assert!(!pp320.iter().any(|d| d.contains("192k")));
    }

    #[test]
    fn fast_audio_has_no_postprocessors() {
        assert!(postprocessors(PresetKind::FastAudio, 192).is_empty());
    }

    #[test]
    fn video_presets_merge_to_mp4() {
        for kind in [PresetKind::Fast360, PresetKind::High720, PresetKind::Best] {
            let pp = postprocessors(kind, 192);
            assert!(pp.iter().any(|d| d == "merge-output-format:mp4"));
            assert!(!pp.iter().any(|d| d.starts_with("extract-audio")));
            // The video bitrate path never depends on the MP3 bitrate.
            assert_eq!(pp, postprocessors(kind, 320));
        }
    }
}
