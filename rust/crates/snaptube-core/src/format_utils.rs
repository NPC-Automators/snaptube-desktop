//! Human-readable formatting helpers, ported from `util/FormatUtils.kt`.
//!
//! Covers the contract surface for sizes, durations, bitrates, speeds,
//! ETAs and view-style counts, plus the inverse clock parser
//! (Kotlin `parseClockToSec`, here returning `Option` instead of `0.0`
//! on failure so callers can distinguish "zero" from "unparseable").
//!
//! Formatting conventions follow the Kotlin original exactly where one
//! exists:
//! - [`format_filesize`] is `FormatUtils.formatBytes`: `0` renders as
//!   the em-dash placeholder `"—"`, KB with no decimals, MB with one,
//!   GB with two (values beyond GB stay in GB, as in Kotlin).
//! - [`format_duration`] is `FormatUtils.formatDuration`: `MM:SS` with
//!   a zero-padded minute field below one hour, `H:MM:SS` at/above it,
//!   and `"00:00"` for non-positive input.
//! - [`format_count`] is `FormatUtils.formatViews` without the
//!   `" views"` suffix: one decimal for K/M/B magnitudes.

/// Format a byte count the way Kotlin `formatBytes` does.
///
/// `0` (Kotlin: any non-positive value) renders as `"—"`. Otherwise the
/// value is scaled by 1024: `"{:.0} KB"` below 1 MB, `"{:.1} MB"` below
/// 1 GB, and `"{:.2} GB"` from 1 GB up.
pub fn format_filesize(bytes: u64) -> String {
    if bytes == 0 {
        return "—".to_string();
    }
    let kb = bytes as f64 / 1024.0;
    if kb < 1024.0 {
        return format!("{kb:.0} KB");
    }
    let mb = kb / 1024.0;
    if mb < 1024.0 {
        return format!("{mb:.1} MB");
    }
    let gb = mb / 1024.0;
    format!("{gb:.2} GB")
}

/// Format a duration in seconds as `MM:SS`, or `H:MM:SS` once it
/// reaches an hour (Kotlin `formatDuration`).
///
/// Non-finite or non-positive values render as `"00:00"`; fractional
/// seconds are truncated, matching the Kotlin `Long`-based original.
pub fn format_duration(secs: f64) -> String {
    if !secs.is_finite() || secs <= 0.0 {
        return "00:00".to_string();
    }
    let total = secs as u64;
    let hrs = total / 3600;
    let mins = (total % 3600) / 60;
    let secs_part = total % 60;
    if hrs > 0 {
        format!("{hrs}:{mins:02}:{secs_part:02}")
    } else {
        format!("{mins:02}:{secs_part:02}")
    }
}

/// Format a bitrate given in kilobits per second.
///
/// Non-finite or non-positive values render as `"—"` (unknown bitrate).
/// Below 1000 kbps the value renders as `"{:.0} kbps"` (e.g. `"192 kbps"`,
/// matching the `"${kbps}kbps"` labels used for MP3 presets); at or
/// above 1000 kbps it renders in megabits as `"{:.1} Mbps"`.
pub fn format_bitrate(kbps: f64) -> String {
    if !kbps.is_finite() || kbps <= 0.0 {
        return "—".to_string();
    }
    if kbps < 1000.0 {
        format!("{kbps:.0} kbps")
    } else {
        format!("{:.1} Mbps", kbps / 1000.0)
    }
}

/// Format a transfer speed given in bytes per second.
///
/// Uses the same 1024-based scaling and precision steps as
/// [`format_filesize`], with a plain byte unit below 1 KB:
/// `"512 B/s"`, `"512 KB/s"`, `"3.4 MB/s"`, `"1.50 GB/s"`.
pub fn format_speed(bps: u64) -> String {
    if bps < 1024 {
        return format!("{bps} B/s");
    }
    let kb = bps as f64 / 1024.0;
    if kb < 1024.0 {
        return format!("{kb:.0} KB/s");
    }
    let mb = kb / 1024.0;
    if mb < 1024.0 {
        return format!("{mb:.1} MB/s");
    }
    let gb = mb / 1024.0;
    format!("{gb:.2} GB/s")
}

/// Format an estimated time remaining, in seconds, as a clock string.
///
/// ETA values are displayed in the same `MM:SS` / `H:MM:SS` clock form
/// yt-dlp itself prints (`ETA 00:05`), so this shares
/// [`format_duration`]'s rendering; `0` renders as `"00:00"`.
pub fn format_eta(secs: u64) -> String {
    format_duration(secs as f64)
}

/// Format a large count compactly (Kotlin `formatViews` minus the
/// `" views"` suffix): plain below 1000, otherwise one decimal with a
/// `K` / `M` / `B` / `T` suffix, e.g. `"1.2K"`, `"3.4M"`, `"145.0M"`.
pub fn format_count(n: u64) -> String {
    if n < 1_000 {
        return n.to_string();
    }
    if n < 1_000_000 {
        format!("{:.1}K", n as f64 / 1_000.0)
    } else if n < 1_000_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n < 1_000_000_000_000 {
        format!("{:.1}B", n as f64 / 1_000_000_000.0)
    } else {
        format!("{:.1}T", n as f64 / 1_000_000_000_000.0)
    }
}

/// Parse a duration string into seconds.
///
/// Accepts the clock forms produced by [`format_duration`] —
/// `"SS"`, `"MM:SS"` and `"HH:MM:SS"` — as well as a plain number of
/// seconds (the port of Kotlin `parseClockToSec`). The seconds
/// component may carry a fraction (`"03:07.5"` -> `187.5`), and
/// surrounding whitespace is ignored.
///
/// Returns `None` for empty input, more than three components, empty
/// or non-numeric components, and negative or non-finite values,
/// where the Kotlin original silently fell back to `0.0`.
pub fn parse_duration(s: &str) -> Option<f64> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut parts: Vec<f64> = Vec::new();
    for part in trimmed.split(':') {
        let value: f64 = part.trim().parse().ok()?;
        if !value.is_finite() || value < 0.0 {
            return None;
        }
        parts.push(value);
    }
    match parts.as_slice() {
        [secs] => Some(*secs),
        [mins, secs] => Some(mins * 60.0 + secs),
        [hrs, mins, secs] => Some(hrs * 3600.0 + mins * 60.0 + secs),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filesize_matches_kotlin_format_bytes() {
        // Kotlin: formatBytes(0 / negative) is the em-dash placeholder.
        assert_eq!(format_filesize(0), "—");
        // Kotlin test: 512 * 1024 bytes -> "512 KB".
        assert_eq!(format_filesize(512 * 1024), "512 KB");
        assert_eq!(format_filesize(1024), "1 KB");
        // Kotlin test: 3.7 MiB -> "3.7 MB".
        assert_eq!(format_filesize((3.7 * 1024.0 * 1024.0) as u64), "3.7 MB");
        // Kotlin test: 1.5 GiB -> "1.50 GB".
        assert_eq!(
            format_filesize((1.5 * 1024.0 * 1024.0 * 1024.0) as u64),
            "1.50 GB"
        );
        // Kotlin has no TB step: 2 TiB stays in GB.
        assert_eq!(format_filesize(2 * 1024 * 1024 * 1024 * 1024), "2048.00 GB");
    }

    #[test]
    fn duration_matches_kotlin_format_duration() {
        // Kotlin tests for formatDuration.
        assert_eq!(format_duration(0.0), "00:00");
        assert_eq!(format_duration(187.0), "03:07");
        assert_eq!(format_duration(3909.0), "1:05:09");
        // Non-positive / non-finite input collapses to "00:00".
        assert_eq!(format_duration(-5.0), "00:00");
        assert_eq!(format_duration(f64::NAN), "00:00");
        assert_eq!(format_duration(f64::INFINITY), "00:00");
        // Fractional seconds truncate, hours are not zero-padded.
        assert_eq!(format_duration(59.9), "00:59");
        assert_eq!(format_duration(60.0), "01:00");
        assert_eq!(format_duration(3600.0), "1:00:00");
        assert_eq!(format_duration(36_000.0), "10:00:00");
    }

    #[test]
    fn bitrate_formats_kbps_and_mbps() {
        assert_eq!(format_bitrate(0.0), "—");
        assert_eq!(format_bitrate(-128.0), "—");
        assert_eq!(format_bitrate(f64::NAN), "—");
        assert_eq!(format_bitrate(128.0), "128 kbps");
        assert_eq!(format_bitrate(192.0), "192 kbps");
        assert_eq!(format_bitrate(320.0), "320 kbps");
        assert_eq!(format_bitrate(1500.0), "1.5 Mbps");
        assert_eq!(format_bitrate(2500.0), "2.5 Mbps");
    }

    #[test]
    fn speed_formats_bytes_per_second() {
        assert_eq!(format_speed(0), "0 B/s");
        assert_eq!(format_speed(512), "512 B/s");
        assert_eq!(format_speed(512 * 1024), "512 KB/s");
        // Kotlin formatSpeedLimit(2048 KB/s) style: one decimal for MB/s.
        assert_eq!(format_speed(2 * 1024 * 1024), "2.0 MB/s");
        assert_eq!(
            format_speed((1.5 * 1024.0 * 1024.0 * 1024.0) as u64),
            "1.50 GB/s"
        );
    }

    #[test]
    fn eta_uses_clock_form() {
        assert_eq!(format_eta(0), "00:00");
        assert_eq!(format_eta(5), "00:05");
        assert_eq!(format_eta(65), "01:05");
        assert_eq!(format_eta(3909), "1:05:09");
    }

    #[test]
    fn count_matches_kotlin_format_views_without_suffix() {
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1_000), "1.0K");
        assert_eq!(format_count(1_200), "1.2K");
        assert_eq!(format_count(3_400_000), "3.4M");
        // Kotlin test: formatViews(145_000_000) == "145.0M views".
        assert_eq!(format_count(145_000_000), "145.0M");
        assert_eq!(format_count(1_260_000_000), "1.3B");
        assert_eq!(format_count(2_500_000_000_000), "2.5T");
    }

    #[test]
    fn parse_duration_reads_clock_and_plain_seconds() {
        // Kotlin tests for parseClockToSec.
        assert_eq!(parse_duration("00:00"), Some(0.0));
        assert_eq!(parse_duration("03:07"), Some(187.0));
        assert_eq!(parse_duration("1:05:09"), Some(3909.0));
        // Plain seconds and fractional seconds.
        assert_eq!(parse_duration("187"), Some(187.0));
        assert_eq!(parse_duration("03:07.5"), Some(187.5));
        assert_eq!(parse_duration("90.25"), Some(90.25));
        // Surrounding whitespace is ignored.
        assert_eq!(parse_duration("  03:07  "), Some(187.0));
    }

    #[test]
    fn parse_duration_rejects_garbage() {
        assert_eq!(parse_duration(""), None);
        assert_eq!(parse_duration("   "), None);
        assert_eq!(parse_duration("abc"), None);
        assert_eq!(parse_duration("ab:cd"), None);
        assert_eq!(parse_duration("1:02:03:04"), None);
        assert_eq!(parse_duration("1::30"), None);
        assert_eq!(parse_duration("-30"), None);
        assert_eq!(parse_duration("1:-30"), None);
    }

    #[test]
    fn duration_round_trips_through_parse() {
        for secs in [0.0, 7.0, 187.0, 3599.0, 3909.0, 86_400.0] {
            assert_eq!(parse_duration(&format_duration(secs)), Some(secs));
        }
    }
}
