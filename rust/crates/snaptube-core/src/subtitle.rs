//! WebVTT / SubRip (SRT) subtitle parsing and conversion.
//!
//! Ported from the Kotlin `FormatUtils.parseSubtitleCues`
//! (`util/FormatUtils.kt`) and the `SubtitleCue` model
//! (`model/MediaModels.kt`), extended with the serialisers the Rust
//! rewrite needs to convert between the two formats yt-dlp produces.
//!
//! Behaviour carried over from the Kotlin original:
//! - Timestamps are `HH:MM:SS.mmm` / `MM:SS.mmm` (VTT, `.` separator) or
//!   `HH:MM:SS,mmm` / `MM:SS,mmm` (SRT, `,` separator); the hours part is
//!   optional and the fractional part is read as milliseconds, padded or
//!   truncated to three digits (`"5"` = 500 ms, `"05"` = 50 ms).
//! - Cue payload lines have HTML-style markup (`<c>`, `<v …>`, `<i>`, …)
//!   stripped, exactly like the Kotlin `Regex("<[^>]+>")` cleanup, so the
//!   player never renders raw tags.
//! - Non-cue lines (the `WEBVTT` header, SRT sequence numbers, cue
//!   identifiers) are skipped rather than treated as errors.
//!
//! One deliberate difference: where the Kotlin display parser joined a
//! cue's lines with a space, this converter preserves the line break
//! (`'\n'`) inside [`Cue::text`] so a VTT → SRT → VTT round trip does not
//! lose the cue's line structure. The serialisers emit the stored text
//! verbatim, one stored line per output line.

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};

/// A single subtitle cue: a time span plus its (markup-free) text.
///
/// Mirrors Kotlin `SubtitleCue(startSec, endSec, text)`; the field names
/// follow the contract (`start_secs` / `end_secs`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cue {
    /// Cue start time, in seconds.
    pub start_secs: f64,
    /// Cue end time, in seconds.
    pub end_secs: f64,
    /// Cue text, markup stripped; multi-line cues keep their `'\n'`.
    pub text: String,
}

/// Parse WebVTT text into cues.
///
/// Accepts an optional UTF-8 BOM, CRLF or LF line endings, cue
/// identifiers, cue settings after the end timestamp (ignored), and
/// `NOTE` / `STYLE` / `REGION` blocks (skipped). A line containing
/// `-->` whose timestamps cannot be parsed is a
/// [`CoreError::Parse`]; any other non-cue line is ignored. Empty or
/// cue-less input parses to an empty vector.
pub fn parse_vtt(text: &str) -> CoreResult<Vec<Cue>> {
    parse_cues(text, true)
}

/// Parse SubRip (SRT) text into cues.
///
/// Sequence-number lines are ignored, CRLF or LF line endings and an
/// optional UTF-8 BOM are accepted, and a `.` fractional separator is
/// tolerated in place of the canonical `,`. A line containing `-->`
/// whose timestamps cannot be parsed is a [`CoreError::Parse`]; empty
/// or cue-less input parses to an empty vector.
pub fn parse_srt(text: &str) -> CoreResult<Vec<Cue>> {
    parse_cues(text, false)
}

/// Serialise cues as SubRip (SRT): numbered cues, `HH:MM:SS,mmm`
/// timestamps, blocks separated by a blank line, trailing newline.
/// An empty cue slice yields an empty string.
pub fn to_srt(cues: &[Cue]) -> String {
    let mut out = String::new();
    for (idx, cue) in cues.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        out.push_str(&(idx + 1).to_string());
        out.push('\n');
        out.push_str(&format_timestamp(cue.start_secs, ','));
        out.push_str(" --> ");
        out.push_str(&format_timestamp(cue.end_secs, ','));
        out.push('\n');
        out.push_str(&cue.text);
        out.push('\n');
    }
    out
}

/// Serialise cues as WebVTT: a `WEBVTT` header followed by cues with
/// `HH:MM:SS.mmm` timestamps, blocks separated by a blank line and a
/// trailing newline. An empty cue slice yields just the header.
pub fn to_vtt(cues: &[Cue]) -> String {
    let mut out = String::from("WEBVTT\n");
    for cue in cues {
        out.push('\n');
        out.push_str(&format_timestamp(cue.start_secs, '.'));
        out.push_str(" --> ");
        out.push_str(&format_timestamp(cue.end_secs, '.'));
        out.push('\n');
        out.push_str(&cue.text);
        out.push('\n');
    }
    out
}

/// Shared line-oriented cue parser. `is_vtt` enables skipping the
/// `NOTE` / `STYLE` / `REGION` metadata blocks WebVTT allows.
fn parse_cues(text: &str, is_vtt: bool) -> CoreResult<Vec<Cue>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let lines: Vec<&str> = text.lines().collect();
    let mut cues = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim();
        if is_vtt && is_metadata_block_start(line) {
            // Skip the whole block: up to (and including) the blank line
            // that terminates it, or to end of input.
            i += 1;
            while i < lines.len() && !lines[i].trim().is_empty() {
                i += 1;
            }
            continue;
        }
        if !line.contains("-->") {
            i += 1;
            continue;
        }
        let (start_secs, end_secs) = parse_timing_line(line)?;
        i += 1;
        let mut text_lines: Vec<String> = Vec::new();
        while i < lines.len() && !lines[i].trim().is_empty() {
            let cleaned = strip_tags(lines[i]).trim().to_string();
            if !cleaned.is_empty() {
                text_lines.push(cleaned);
            }
            i += 1;
        }
        let cue_text = text_lines.join("\n");
        if !cue_text.is_empty() {
            cues.push(Cue {
                start_secs,
                end_secs,
                text: cue_text,
            });
        }
    }
    Ok(cues)
}

/// True for the first line of a WebVTT `NOTE`, `STYLE` or `REGION`
/// block. `NOTE` may be followed by a space and comment text on the
/// same line; the others stand alone.
fn is_metadata_block_start(line: &str) -> bool {
    line == "STYLE"
        || line == "REGION"
        || line == "NOTE"
        || line.starts_with("NOTE ")
        || line.starts_with("NOTE\t")
}

/// Parse a `start --> end [settings…]` timing line into seconds.
/// Cue settings after the end timestamp (WebVTT position/align data)
/// are ignored.
fn parse_timing_line(line: &str) -> CoreResult<(f64, f64)> {
    let (start, rest) = line
        .split_once("-->")
        .ok_or_else(|| CoreError::Parse(format!("missing '-->' in timing line: {line}")))?;
    let end_token = rest
        .split_whitespace()
        .next()
        .ok_or_else(|| CoreError::Parse(format!("missing end timestamp in timing line: {line}")))?;
    let start_secs = parse_timestamp(start.trim())
        .ok_or_else(|| CoreError::Parse(format!("bad start timestamp in timing line: {line}")))?;
    let end_secs = parse_timestamp(end_token)
        .ok_or_else(|| CoreError::Parse(format!("bad end timestamp in timing line: {line}")))?;
    Ok((start_secs, end_secs))
}

/// Parse one timestamp: `HH:MM:SS.mmm`, `MM:SS.mmm`, `HH:MM:SS,mmm` or
/// `MM:SS,mmm`. Returns `None` for anything else. Mirrors the Kotlin
/// `parseTimestampSec`: the fraction is padded/truncated to exactly
/// three millisecond digits.
fn parse_timestamp(token: &str) -> Option<f64> {
    let (main, fraction) = match token.split_once(['.', ',']) {
        Some((main, fraction)) => (main, fraction),
        None => return None,
    };
    if fraction.is_empty() || !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut millis_digits: String = fraction.chars().take(3).collect();
    while millis_digits.len() < 3 {
        millis_digits.push('0');
    }
    let millis: f64 = millis_digits.parse().ok()?;

    let parts: Vec<&str> = main.split(':').collect();
    let (hours, minutes, seconds) = match parts.as_slice() {
        [minutes, seconds] => (0.0, parse_clock_part(minutes)?, parse_clock_part(seconds)?),
        [hours, minutes, seconds] => (
            parse_clock_part(hours)?,
            parse_clock_part(minutes)?,
            parse_clock_part(seconds)?,
        ),
        _ => return None,
    };
    Some(hours * 3600.0 + minutes * 60.0 + seconds + millis / 1000.0)
}

/// Parse a plain non-negative integer clock component (hours, minutes
/// or seconds). Signs, spaces and decimals are rejected.
fn parse_clock_part(part: &str) -> Option<f64> {
    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    part.parse().ok()
}

/// Remove HTML-style tags (`<…>`) from a cue payload line, like the
/// Kotlin parser's `Regex("<[^>]+>")`. An unterminated `<` is kept
/// verbatim, matching the regex (which only matches closed tags).
fn strip_tags(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '<' {
            // Tentatively consume up to '>'; if there is none, the '<'
            // was literal text.
            let mut tag = String::new();
            let mut closed = false;
            for inner in chars.by_ref() {
                if inner == '>' {
                    closed = true;
                    break;
                }
                tag.push(inner);
            }
            if !closed {
                out.push('<');
                out.push_str(&tag);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Format seconds as `HH:MM:SS<sep>mmm`, rounding to the nearest
/// millisecond. Negative or non-finite values clamp to zero, and the
/// hours field grows past two digits when needed.
fn format_timestamp(secs: f64, separator: char) -> String {
    let total_ms: u64 = if secs.is_finite() && secs > 0.0 {
        (secs * 1000.0).round() as u64
    } else {
        0
    };
    let hours = total_ms / 3_600_000;
    let minutes = (total_ms % 3_600_000) / 60_000;
    let seconds = (total_ms % 60_000) / 1000;
    let millis = total_ms % 1000;
    format!("{hours:02}:{minutes:02}:{seconds:02}{separator}{millis:03}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cue(start_secs: f64, end_secs: f64, text: &str) -> Cue {
        Cue {
            start_secs,
            end_secs,
            text: text.to_string(),
        }
    }

    // ---------- parse_vtt ----------

    #[test]
    fn vtt_basic_cues() {
        let vtt = "WEBVTT\n\
                   \n\
                   00:00:01.000 --> 00:00:04.500\n\
                   Hello world\n\
                   \n\
                   00:00:05.000 --> 00:00:08.250\n\
                   Second line\n";
        let cues = parse_vtt(vtt).unwrap();
        assert_eq!(
            cues,
            vec![
                cue(1.0, 4.5, "Hello world"),
                cue(5.0, 8.25, "Second line"),
            ]
        );
    }

    #[test]
    fn vtt_identifier_settings_and_missing_hours() {
        // Cue identifier line, cue settings after the end time, and the
        // short MM:SS.mmm timestamp form are all legal WebVTT.
        let vtt = "WEBVTT - demo\n\
                   \n\
                   cue-1\n\
                   00:01.500 --> 00:03.000 position:50% align:center\n\
                   Short form\n";
        let cues = parse_vtt(vtt).unwrap();
        assert_eq!(cues, vec![cue(1.5, 3.0, "Short form")]);
    }

    #[test]
    fn vtt_multiline_text_keeps_line_break() {
        let vtt = "WEBVTT\n\n00:00:00.000 --> 00:00:02.000\nline one\nline two\n";
        let cues = parse_vtt(vtt).unwrap();
        assert_eq!(cues, vec![cue(0.0, 2.0, "line one\nline two")]);
    }

    #[test]
    fn vtt_strips_markup_tags() {
        let vtt = "WEBVTT\n\n00:00:00.000 --> 00:00:02.000\n\
                   <c.color>Name:</c> <v Speaker>Hello</v> <i>there</i>\n";
        let cues = parse_vtt(vtt).unwrap();
        assert_eq!(cues, vec![cue(0.0, 2.0, "Name: Hello there")]);
    }

    #[test]
    fn vtt_skips_note_style_region_blocks() {
        let vtt = "WEBVTT\n\
                   \n\
                   NOTE this comment mentions 00:00:09.000 --> 00:00:10.000\n\
                   and continues here\n\
                   \n\
                   STYLE\n\
                   ::cue { color: lime }\n\
                   \n\
                   REGION\n\
                   id:fred\n\
                   \n\
                   00:00:01.000 --> 00:00:02.000\n\
                   Real cue\n";
        let cues = parse_vtt(vtt).unwrap();
        assert_eq!(cues, vec![cue(1.0, 2.0, "Real cue")]);
    }

    #[test]
    fn vtt_bom_and_crlf() {
        let vtt = "\u{feff}WEBVTT\r\n\r\n00:00:01.000 --> 00:00:02.500\r\nCRLF cue\r\n";
        let cues = parse_vtt(vtt).unwrap();
        assert_eq!(cues, vec![cue(1.0, 2.5, "CRLF cue")]);
    }

    #[test]
    fn vtt_fraction_is_milliseconds_padded_and_truncated() {
        // Kotlin parseTimestampSec: "5" -> 500 ms, "05" -> 50 ms,
        // "1234" -> 123 ms.
        let vtt = "WEBVTT\n\
                   \n\
                   00:00:00.5 --> 00:00:01.05\n\
                   a\n\
                   \n\
                   00:00:02.1234 --> 00:00:03.000\n\
                   b\n";
        let cues = parse_vtt(vtt).unwrap();
        assert_eq!(cues[0].start_secs, 0.5);
        assert!((cues[0].end_secs - 1.05).abs() < 1e-9);
        assert!((cues[1].start_secs - 2.123).abs() < 1e-9);
    }

    #[test]
    fn vtt_empty_and_cueless_inputs_are_empty() {
        assert_eq!(parse_vtt("").unwrap(), Vec::<Cue>::new());
        assert_eq!(parse_vtt("WEBVTT\n").unwrap(), Vec::<Cue>::new());
        assert_eq!(parse_vtt("  \n\n").unwrap(), Vec::<Cue>::new());
    }

    #[test]
    fn vtt_malformed_timing_line_is_parse_error() {
        let vtt = "WEBVTT\n\nsoon --> later\nBroken\n";
        match parse_vtt(vtt) {
            Err(CoreError::Parse(msg)) => assert!(msg.contains("timing line")),
            other => panic!("expected Parse error, got {other:?}"),
        }
    }

    #[test]
    fn vtt_cue_without_text_is_dropped() {
        // Matches the Kotlin parser: a timing line with no payload
        // produces no cue.
        let vtt = "WEBVTT\n\
                   \n\
                   00:00:01.000 --> 00:00:02.000\n\
                   \n\
                   00:00:03.000 --> 00:00:04.000\n\
                   Kept\n";
        let cues = parse_vtt(vtt).unwrap();
        assert_eq!(cues, vec![cue(3.0, 4.0, "Kept")]);
    }

    // ---------- parse_srt ----------

    #[test]
    fn srt_basic_cues() {
        let srt = "1\n\
                   00:00:01,000 --> 00:00:04,500\n\
                   Hello world\n\
                   \n\
                   2\n\
                   00:00:05,000 --> 00:00:08,250\n\
                   Second line\n";
        let cues = parse_srt(srt).unwrap();
        assert_eq!(
            cues,
            vec![
                cue(1.0, 4.5, "Hello world"),
                cue(5.0, 8.25, "Second line"),
            ]
        );
    }

    #[test]
    fn srt_without_sequence_numbers_and_with_crlf() {
        let srt = "00:00:00,500 --> 00:00:01,000\r\nNo numbers\r\n\r\n00:00:02,000 --> 00:00:03,000\r\nNext\r\n";
        let cues = parse_srt(srt).unwrap();
        assert_eq!(cues, vec![cue(0.5, 1.0, "No numbers"), cue(2.0, 3.0, "Next")]);
    }

    #[test]
    fn srt_tolerates_dot_separator_and_strips_tags() {
        let srt = "1\n00:00:01.000 --> 00:00:02.000\n<b>Bold</b> move\n";
        let cues = parse_srt(srt).unwrap();
        assert_eq!(cues, vec![cue(1.0, 2.0, "Bold move")]);
    }

    #[test]
    fn srt_empty_input_is_empty() {
        assert_eq!(parse_srt("").unwrap(), Vec::<Cue>::new());
        assert_eq!(parse_srt("\n\n").unwrap(), Vec::<Cue>::new());
    }

    #[test]
    fn srt_malformed_timing_line_is_parse_error() {
        let srt = "1\n00:00:01 --> 00:00:02\nNo fraction\n";
        assert!(matches!(parse_srt(srt), Err(CoreError::Parse(_))));
    }

    #[test]
    fn srt_hours_minutes_seconds_accumulate() {
        let srt = "1\n01:02:03,004 --> 02:00:00,000\nLong\n";
        let cues = parse_srt(srt).unwrap();
        assert_eq!(cues.len(), 1);
        assert!((cues[0].start_secs - 3723.004).abs() < 1e-9);
        assert_eq!(cues[0].end_secs, 7200.0);
        assert_eq!(cues[0].text, "Long");
    }

    // ---------- to_srt / to_vtt ----------

    #[test]
    fn to_srt_exact_output() {
        let cues = vec![cue(1.0, 4.5, "Hello world"), cue(5.0, 8.25, "Second")];
        assert_eq!(
            to_srt(&cues),
            "1\n00:00:01,000 --> 00:00:04,500\nHello world\n\
             \n\
             2\n00:00:05,000 --> 00:00:08,250\nSecond\n"
        );
    }

    #[test]
    fn to_vtt_exact_output() {
        let cues = vec![cue(1.0, 4.5, "Hello world"), cue(5.0, 8.25, "Second")];
        assert_eq!(
            to_vtt(&cues),
            "WEBVTT\n\
             \n00:00:01.000 --> 00:00:04.500\nHello world\n\
             \n00:00:05.000 --> 00:00:08.250\nSecond\n"
        );
    }

    #[test]
    fn to_srt_empty_is_empty_and_to_vtt_empty_is_header_only() {
        assert_eq!(to_srt(&[]), "");
        assert_eq!(to_vtt(&[]), "WEBVTT\n");
    }

    #[test]
    fn serialise_rounds_to_nearest_millisecond() {
        let cues = vec![cue(1.2344, 1.2346, "x")];
        let srt = to_srt(&cues);
        assert!(srt.contains("00:00:01,234 --> 00:00:01,235"), "got: {srt}");
    }

    #[test]
    fn serialise_clamps_negative_and_handles_long_hours() {
        let cues = vec![cue(-3.0, 360_000.0 + 61.0, "x")];
        let vtt = to_vtt(&cues);
        assert!(
            vtt.contains("00:00:00.000 --> 100:01:01.000"),
            "got: {vtt}"
        );
    }

    // ---------- conversions / round trips ----------

    #[test]
    fn vtt_to_srt_to_cues_round_trip() {
        let vtt = "WEBVTT\n\
                   \n\
                   00:00:01.000 --> 00:00:04.500\n\
                   Hello world\n\
                   \n\
                   00:01:05.250 --> 00:01:08.000\n\
                   Multi\nline cue\n";
        let cues = parse_vtt(vtt).unwrap();
        let srt = to_srt(&cues);
        assert_eq!(parse_srt(&srt).unwrap(), cues);
    }

    #[test]
    fn srt_to_vtt_to_cues_round_trip() {
        let srt = "1\n00:00:01,000 --> 00:00:04,500\nHello world\n\n\
                   2\n00:01:05,250 --> 00:01:08,000\nMulti\nline cue\n";
        let cues = parse_srt(srt).unwrap();
        let vtt = to_vtt(&cues);
        assert!(vtt.starts_with("WEBVTT\n"));
        assert_eq!(parse_vtt(&vtt).unwrap(), cues);
    }

    #[test]
    fn cross_format_parse_of_same_cues_agrees() {
        // The same cue set in both formats parses identically — the
        // unified behaviour the Kotlin parseSubtitleCues provided.
        let vtt = "WEBVTT\n\n00:00:10.100 --> 00:00:12.200\nSame\n";
        let srt = "1\n00:00:10,100 --> 00:00:12,200\nSame\n";
        assert_eq!(parse_vtt(vtt).unwrap(), parse_srt(srt).unwrap());
    }

    #[test]
    fn unterminated_angle_bracket_is_literal_text() {
        let srt = "1\n00:00:01,000 --> 00:00:02,000\na < b\n";
        let cues = parse_srt(srt).unwrap();
        assert_eq!(cues, vec![cue(1.0, 2.0, "a < b")]);
    }
}
