//! Parsing of yt-dlp output: `-J` extract JSON, `--newline` progress
//! lines, and one-JSON-per-line flat search output.
//!
//! Port of the parsing half of the Kotlin `YtDlpService.kt`
//! (`parseExtractedInfo`, `parseMediaEntry`, `parseFlatPlaylist`,
//! `parseSingleFormat`, `parseSubtitles`) and of
//! `DownloadManager.parseYtDlpProgressLine`, reshaped to the binding
//! contract types ([`ExtractResult`], [`MediaItem`], [`MediaFormat`],
//! [`SubtitleTrack`]).
//!
//! No `regex` crate is available to this crate, so progress lines are
//! parsed by hand with a small allocation-light scanner: it only
//! allocates for the returned values, never per token.

use std::collections::{BTreeMap, HashSet};

use serde::Deserialize;
use snaptube_core::detect::detect_platform;
use snaptube_core::{
    CoreError, ExtractResult, MediaFormat, MediaItem, MediaKind, Platform, SubtitleTrack,
};

use crate::error::{EngineError, EngineResult};

// ---------------------------------------------------------------------------
// Public progress type
// ---------------------------------------------------------------------------

/// One parsed `[download] …% of … at … ETA …` progress line.
#[derive(Debug, Clone, PartialEq)]
pub struct ProgressUpdate {
    /// Completion percentage, `0.0..=100.0` (percent, not a fraction).
    pub percent: f64,
    /// Bytes downloaded so far: `total * percent / 100` when the total
    /// is known, otherwise `0`.
    pub downloaded: u64,
    /// Total size in bytes when yt-dlp reports one (`~` estimates are
    /// reported the same way, as in the Kotlin parser).
    pub total: Option<u64>,
    /// Download speed in bytes per second, when reported and known.
    pub speed_bps: Option<u64>,
    /// Estimated seconds remaining, when reported and known.
    pub eta_secs: Option<u64>,
}

// ---------------------------------------------------------------------------
// Raw yt-dlp JSON shapes (serde structs over `-J` / flat output)
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct RawThumbnail {
    url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawFormat {
    format_id: Option<String>,
    ext: Option<String>,
    height: Option<u32>,
    width: Option<u32>,
    fps: Option<f64>,
    vcodec: Option<String>,
    acodec: Option<String>,
    filesize: Option<u64>,
    filesize_approx: Option<u64>,
    tbr: Option<f64>,
    abr: Option<f64>,
    format_note: Option<String>,
    resolution: Option<String>,
    protocol: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawSubtitleFormat {
    ext: Option<String>,
    url: Option<String>,
    name: Option<String>,
}

/// One yt-dlp info object: a video, a flat entry, a playlist or a
/// channel. The same shape serves the top-level `-J` document and
/// every (possibly nested) entry inside it.
#[derive(Debug, Deserialize)]
struct RawInfo {
    id: Option<String>,
    title: Option<String>,
    webpage_url: Option<String>,
    url: Option<String>,
    thumbnail: Option<String>,
    thumbnails: Option<Vec<RawThumbnail>>,
    uploader: Option<String>,
    channel: Option<String>,
    duration: Option<f64>,
    view_count: Option<u64>,
    is_live: Option<bool>,
    live_status: Option<String>,
    #[serde(rename = "_type")]
    info_type: Option<String>,
    formats: Option<Vec<RawFormat>>,
    subtitles: Option<BTreeMap<String, Vec<RawSubtitleFormat>>>,
    automatic_captions: Option<BTreeMap<String, Vec<RawSubtitleFormat>>>,
    entries: Option<Vec<RawInfo>>,
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|s| !s.trim().is_empty())
}

fn raw_url(raw: &RawInfo, id: &str) -> String {
    let candidate = non_empty(raw.webpage_url.clone()).or_else(|| non_empty(raw.url.clone()));
    match candidate {
        Some(url) if url.starts_with("http") => url,
        Some(url) => url,
        None if !id.is_empty() => format!("https://www.youtube.com/watch?v={id}"),
        None => String::new(),
    }
}

fn raw_thumbnail(raw: &RawInfo, id: &str, url: &str) -> Option<String> {
    if let Some(thumb) = non_empty(raw.thumbnail.clone()) {
        return Some(thumb);
    }
    if let Some(thumbs) = &raw.thumbnails {
        for thumb in thumbs.iter().rev() {
            if let Some(u) = non_empty(thumb.url.clone()) {
                return Some(u);
            }
        }
    }
    // Kotlin fallback poster for YouTube items without a thumbnail.
    if !id.is_empty() && (url.contains("youtube.com") || url.contains("youtu.be")) {
        return Some(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"));
    }
    None
}

fn raw_is_live(raw: &RawInfo) -> bool {
    raw.is_live == Some(true) || raw.live_status.as_deref() == Some("is_live")
}

fn raw_duration(raw: &RawInfo) -> Option<f64> {
    raw.duration.filter(|d| *d > 0.0)
}

fn raw_uploader(raw: &RawInfo) -> Option<String> {
    non_empty(raw.channel.clone()).or_else(|| non_empty(raw.uploader.clone()))
}

fn kind_for(raw: &RawInfo, url: &str, formats: &[MediaFormat]) -> MediaKind {
    match raw.info_type.as_deref() {
        Some("playlist") | Some("multi_video") => return MediaKind::Playlist,
        Some("channel") => return MediaKind::Channel,
        _ => {}
    }
    if url.contains("list=") {
        return MediaKind::Playlist;
    }
    if url.contains("/channel/")
        || url.contains("/@") && raw_duration(raw).is_none() && raw.entries.is_some()
    {
        // A channel pointer rather than a playable item.
        if raw.info_type.as_deref() == Some("url") {
            return MediaKind::Channel;
        }
    }
    if !formats.is_empty()
        && formats
            .iter()
            .all(|f| f.vcodec == "none" && f.acodec != "none")
    {
        return MediaKind::Audio;
    }
    MediaKind::Video
}

/// Convert one raw entry to a [`MediaItem`]; `None` when it carries no
/// `id` (Kotlin `parseMediaEntry` returned null in that case).
fn info_to_item(raw: &RawInfo) -> Option<MediaItem> {
    let id = non_empty(raw.id.clone())?;
    let url = raw_url(raw, &id);
    let formats: Vec<MediaFormat> = raw
        .formats
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .filter_map(format_to_media_format)
        .collect();
    let kind = if raw.entries.as_ref().is_some_and(|e| !e.is_empty())
        && matches!(
            raw.info_type.as_deref(),
            Some("playlist") | Some("multi_video")
        ) {
        MediaKind::Playlist
    } else {
        kind_for(raw, &url, &formats)
    };
    Some(MediaItem {
        platform: detect_platform(&url),
        id: id.clone(),
        url: url.clone(),
        title: non_empty(raw.title.clone()).unwrap_or_else(|| "Untitled".to_string()),
        duration_secs: raw_duration(raw),
        thumbnail: raw_thumbnail(raw, &id, &url),
        uploader: raw_uploader(raw),
        kind,
        view_count: raw.view_count,
        is_live: raw_is_live(raw),
    })
}

/// Convert one raw format; `None` for storyboards / empty formats the
/// Kotlin parser dropped (`vcodec` and `acodec` both `none`, or the
/// `mhtml` storyboard container/protocol).
fn format_to_media_format(raw: &RawFormat) -> Option<MediaFormat> {
    let format_id = non_empty(raw.format_id.clone())?;
    let ext = non_empty(raw.ext.clone()).unwrap_or_else(|| "mp4".to_string());
    let vcodec = non_empty(raw.vcodec.clone()).unwrap_or_else(|| "none".to_string());
    let acodec = non_empty(raw.acodec.clone()).unwrap_or_else(|| "none".to_string());
    if vcodec == "none" && acodec == "none" {
        return None;
    }
    if ext == "mhtml" || raw.protocol.as_deref() == Some("mhtml") {
        return None;
    }
    Some(MediaFormat {
        format_id,
        ext,
        height: raw.height.filter(|h| *h > 0),
        width: raw.width.filter(|w| *w > 0),
        fps: raw.fps.filter(|f| *f > 0.0),
        vcodec,
        acodec,
        filesize: raw.filesize.or(raw.filesize_approx),
        tbr: raw.tbr,
        abr: raw.abr,
        note: non_empty(raw.format_note.clone())
            .or_else(|| non_empty(raw.resolution.clone()))
            .unwrap_or_default(),
    })
}

/// Subtitle tracks from `subtitles` first, then `automatic_captions`
/// for languages not already present (Kotlin `parseSubtitles`). For
/// each language the `vtt` rendition is preferred, else the first
/// rendition carrying a URL.
fn collect_subtitles(raw: &RawInfo) -> Vec<SubtitleTrack> {
    let mut tracks: Vec<SubtitleTrack> = Vec::new();
    let mut collect = |map: &BTreeMap<String, Vec<RawSubtitleFormat>>,
                       tracks: &mut Vec<SubtitleTrack>| {
        for (lang, renditions) in map {
            if tracks.iter().any(|t| &t.lang == lang) {
                continue;
            }
            let chosen = renditions
                .iter()
                .find(|r| r.ext.as_deref() == Some("vtt") && non_empty(r.url.clone()).is_some())
                .or_else(|| {
                    renditions
                        .iter()
                        .find(|r| non_empty(r.url.clone()).is_some())
                });
            if let Some(chosen) = chosen {
                tracks.push(SubtitleTrack {
                    lang: lang.clone(),
                    name: non_empty(chosen.name.clone()).unwrap_or_else(|| lang.clone()),
                    ext: non_empty(chosen.ext.clone()).unwrap_or_else(|| "vtt".to_string()),
                    url: chosen.url.clone().unwrap_or_default(),
                });
            }
        }
    };
    if let Some(subs) = &raw.subtitles {
        collect(subs, &mut tracks);
    }
    if let Some(auto) = &raw.automatic_captions {
        collect(auto, &mut tracks);
    }
    tracks
}

// ---------------------------------------------------------------------------
// parse_extract_json
// ---------------------------------------------------------------------------

/// Parse the output of `yt-dlp -J` / `--dump-single-json` into an
/// [`ExtractResult`].
///
/// A playlist document yields the playlist itself as `item` (kind
/// [`MediaKind::Playlist`]) with its entries converted via the same
/// entry rules as Kotlin `parseMediaEntry`; a single-video document
/// yields the video, its usable formats and its subtitle tracks, with
/// `entries` empty.
///
/// # Errors
/// [`EngineError::Core`] wrapping [`CoreError::Json`] for malformed
/// JSON, or [`CoreError::Parse`] for blank input.
pub fn parse_extract_json(text: &str) -> EngineResult<ExtractResult> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(EngineError::Core(CoreError::Parse(
            "empty yt-dlp output".to_string(),
        )));
    }
    let raw: RawInfo =
        serde_json::from_str(trimmed).map_err(|e| EngineError::Core(CoreError::Json(e)))?;

    let entries: Vec<MediaItem> = raw
        .entries
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .filter_map(info_to_item)
        .collect();

    let is_playlist_doc = matches!(
        raw.info_type.as_deref(),
        Some("playlist") | Some("multi_video")
    ) && !entries.is_empty();

    if is_playlist_doc {
        // Kotlin playlist branch: formats/subtitles belong to the
        // entries, not the playlist; the playlist thumbnail falls back
        // to the first entry's.
        let mut item = info_to_item(&raw).unwrap_or_else(|| MediaItem {
            id: String::new(),
            url: non_empty(raw.webpage_url.clone()).unwrap_or_default(),
            title: non_empty(raw.title.clone()).unwrap_or_else(|| "Playlist".to_string()),
            platform: Platform::Generic,
            duration_secs: None,
            thumbnail: None,
            uploader: raw_uploader(&raw),
            kind: MediaKind::Playlist,
            view_count: raw.view_count,
            is_live: false,
        });
        item.kind = MediaKind::Playlist;
        if item.thumbnail.is_none() {
            item.thumbnail = entries.first().and_then(|e| e.thumbnail.clone());
        }
        if item.url.is_empty() {
            // Keep the platform detection honest for the fallback case.
            item.platform = detect_platform(&item.url);
        }
        return Ok(ExtractResult {
            item,
            formats: Vec::new(),
            subtitles: Vec::new(),
            entries,
        });
    }

    let formats: Vec<MediaFormat> = raw
        .formats
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .filter_map(format_to_media_format)
        .collect();
    let subtitles = collect_subtitles(&raw);
    let item = info_to_item(&raw).unwrap_or_else(|| {
        let url = non_empty(raw.webpage_url.clone())
            .or_else(|| non_empty(raw.url.clone()))
            .unwrap_or_default();
        MediaItem {
            platform: detect_platform(&url),
            id: String::new(),
            title: non_empty(raw.title.clone()).unwrap_or_else(|| "Untitled".to_string()),
            duration_secs: raw_duration(&raw),
            thumbnail: raw.thumbnail.clone().filter(|s| !s.is_empty()),
            uploader: raw_uploader(&raw),
            kind: kind_for(&raw, &url, &formats),
            view_count: raw.view_count,
            is_live: raw_is_live(&raw),
            url,
        }
    });

    Ok(ExtractResult {
        item,
        formats,
        subtitles,
        entries,
    })
}

// ---------------------------------------------------------------------------
// parse_search_json_lines
// ---------------------------------------------------------------------------

/// Recursively collect items from one raw document, mirroring Kotlin
/// `parseFlatPlaylist`: a node with non-empty `entries` contributes
/// its entries (recursively), a leaf node contributes itself. Bare
/// channel/tab pointers (URL contains `/channel/` and no duration)
/// are skipped, as in the Kotlin feed flattening.
fn collect_flat(raw: &RawInfo, out: &mut Vec<MediaItem>) {
    if let Some(entries) = &raw.entries {
        if !entries.is_empty() {
            for entry in entries {
                collect_flat(entry, out);
            }
            return;
        }
    }
    if let Some(item) = info_to_item(raw) {
        let is_bare_channel_tab = item.url.contains("/channel/") && item.duration_secs.is_none();
        if !is_bare_channel_tab {
            out.push(item);
        }
    }
}

/// Parse yt-dlp flat output where each line is one JSON object
/// (`--flat-playlist -j` / `--dump-json` over `ytsearch…:`), as used
/// for search and feed results.
///
/// Blank lines and lines that are not JSON objects are skipped rather
/// than failing the whole result. Items are de-duplicated keeping the
/// first occurrence, by URL (falling back to id), exactly like Kotlin
/// `distinctBy { it.url.ifBlank { it.id } }`. If no line parses but the
/// whole text is a single JSON document (a `--dump-single-json` flat
/// playlist), that document is flattened instead.
pub fn parse_search_json_lines(text: &str) -> Vec<MediaItem> {
    let mut collected: Vec<MediaItem> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || !line.starts_with('{') {
            continue;
        }
        if let Ok(raw) = serde_json::from_str::<RawInfo>(line) {
            collect_flat(&raw, &mut collected);
        }
    }
    if collected.is_empty() {
        if let Ok(raw) = serde_json::from_str::<RawInfo>(text.trim()) {
            collect_flat(&raw, &mut collected);
        }
    }
    let mut seen: HashSet<String> = HashSet::with_capacity(collected.len());
    collected.retain(|item| {
        let key = if item.url.is_empty() {
            item.id.clone()
        } else {
            item.url.clone()
        };
        seen.insert(key)
    });
    collected
}

// ---------------------------------------------------------------------------
// parse_progress_line
// ---------------------------------------------------------------------------

/// Multiplier for a yt-dlp size unit, matching the Kotlin `toBytes`
/// (decimal KB/MB/GB, binary KiB/MiB/GiB) extended to T/P the same way.
fn unit_multiplier(unit: &str) -> Option<f64> {
    match unit {
        "B" => Some(1.0),
        "KB" => Some(1_000.0),
        "KIB" => Some(1_024.0),
        "MB" => Some(1_000_000.0),
        "MIB" => Some(1_048_576.0),
        "GB" => Some(1_000_000_000.0),
        "GIB" => Some(1_073_741_824.0),
        "TB" => Some(1_000_000_000_000.0),
        "TIB" => Some(1_099_511_627_776.0),
        "PB" => Some(1_000_000_000_000_000.0),
        "PIB" => Some(1_125_899_906_842_624.0),
        _ => None,
    }
}

/// Parse `<number><unit>` at the start of `s`; returns the byte count
/// and the unparsed remainder. The unit is the run of ASCII letters
/// following the number, upper-cased for the multiplier lookup.
fn parse_size_prefix(s: &str) -> Option<(u64, &str)> {
    let s = s.trim_start();
    let num_end = s
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(s.len());
    if num_end == 0 {
        return None;
    }
    let value: f64 = s[..num_end].parse().ok()?;
    let rest = &s[num_end..];
    let unit_end = rest
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(rest.len());
    if unit_end == 0 {
        return None;
    }
    let multiplier = unit_multiplier(&rest[..unit_end].to_ascii_uppercase())?;
    Some((((value * multiplier) as u64), &rest[unit_end..]))
}

/// Parse a speed token such as `1.23MiB/s`; `Unknown` / `N/A` and
/// unparseable tokens yield `None`.
fn parse_speed_token(token: &str) -> Option<u64> {
    let token = token.trim().trim_end_matches("/s").trim_end_matches('s');
    if token.is_empty()
        || token.eq_ignore_ascii_case("unknown")
        || token.eq_ignore_ascii_case("n/a")
    {
        return None;
    }
    parse_size_prefix(token).map(|(bytes, _)| bytes)
}

/// Parse an ETA token: `MM:SS` or `HH:MM:SS` (a bare number is taken
/// as seconds). `Unknown` / `N/A` yield `None`.
fn parse_eta_token(token: &str) -> Option<u64> {
    let token = token.trim();
    if token.is_empty()
        || token.eq_ignore_ascii_case("unknown")
        || token.eq_ignore_ascii_case("n/a")
    {
        return None;
    }
    let mut total: u64 = 0;
    for part in token.split(':') {
        let value: u64 = part.parse().ok()?;
        total = total.checked_mul(60)?.checked_add(value)?;
    }
    Some(total)
}

fn next_token(s: &str) -> &str {
    let s = s.trim_start();
    match s.find(char::is_whitespace) {
        Some(idx) => &s[..idx],
        None => s,
    }
}

/// Parse one yt-dlp progress line, e.g.
/// `[download]  45.3% of ~  10.24MiB at    1.23MiB/s ETA 00:05`.
///
/// Port of Kotlin `DownloadManager.parseYtDlpProgressLine` (same
/// `[download] <pct>% of [~] <size><unit> [at <speed>] [ETA <eta>]`
/// shape), reshaped to the contract's typed fields: `percent` is the
/// raw percentage clamped to `0.0..=100.0`, `downloaded` is derived
/// from the total, and speed / ETA are converted to bytes-per-second
/// and seconds (`Unknown` / `N/A` become `None`). Lines that are not
/// download-progress lines return `None`. A line whose total size is
/// unknown still yields an update with `total: None`.
pub fn parse_progress_line(line: &str) -> Option<ProgressUpdate> {
    let line = line.trim();
    let rest = line.strip_prefix("[download]")?;
    let rest = rest.trim_start();

    // `<pct>%`
    let pct_end = rest.find('%')?;
    let percent: f64 = rest[..pct_end].trim().parse().ok()?;
    let percent = percent.clamp(0.0, 100.0);
    let after_pct = rest[pct_end + 1..].trim_start();

    // `of [~] <size><unit>`
    let after_of = after_pct.strip_prefix("of")?;
    let after_of = after_of.trim_start().trim_start_matches('~').trim_start();
    let (total, after_size) = match parse_size_prefix(after_of) {
        Some((bytes, remainder)) => (Some(bytes), remainder),
        None => (None, after_of),
    };
    let downloaded = total
        .map(|t| ((t as f64) * percent / 100.0) as u64)
        .unwrap_or(0);

    // `[at <speed>]` and `[ETA <eta>]`, in either order of appearance.
    let mut speed_bps = None;
    let mut eta_secs = None;
    if let Some(at_idx) = after_size.find(" at ") {
        speed_bps = parse_speed_token(next_token(&after_size[at_idx + 4..]));
    }
    if let Some(eta_idx) = after_size.find("ETA ") {
        eta_secs = parse_eta_token(next_token(&after_size[eta_idx + 4..]));
    }

    Some(ProgressUpdate {
        percent,
        downloaded,
        total,
        speed_bps,
        eta_secs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_VIDEO_JSON: &str = r#"{
        "id": "dQw4w9WgXcQ",
        "title": "Sample Video Title",
        "webpage_url": "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        "url": "https://rr.example/videoplayback",
        "thumbnail": "https://i.ytimg.com/vi/dQw4w9WgXcQ/maxresdefault.jpg",
        "thumbnails": [
            {"url": "https://i.ytimg.com/vi/dQw4w9WgXcQ/default.jpg", "height": 90, "width": 120},
            {"url": "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg", "height": 360, "width": 480}
        ],
        "channel": "Sample Channel",
        "uploader": "Sample Uploader",
        "duration": 212.5,
        "view_count": 1234567,
        "is_live": false,
        "live_status": "not_live",
        "_type": "video",
        "formats": [
            {"format_id": "sb0", "ext": "mhtml", "protocol": "mhtml", "vcodec": "none", "acodec": "none", "format_note": "storyboard"},
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "abr": 129.5, "tbr": 129.5, "filesize_approx": 3440000, "format_note": "medium"},
            {"format_id": "137", "ext": "mp4", "height": 1080, "width": 1920, "fps": 30.0, "vcodec": "avc1.640028", "acodec": "none", "tbr": 2500.0, "filesize": 66300000, "format_note": "1080p"},
            {"format_id": "22", "ext": "mp4", "height": 720, "width": 1280, "fps": 30.0, "vcodec": "avc1.64001F", "acodec": "mp4a.40.2", "tbr": 1300.0, "abr": 192.0, "filesize": 34500000, "format_note": "720p"}
        ],
        "subtitles": {
            "en": [{"ext": "vtt", "url": "https://example.com/subs/en.vtt", "name": "English"}]
        },
        "automatic_captions": {
            "en": [{"ext": "vtt", "url": "https://example.com/auto/en.vtt", "name": "English"}],
            "bn": [{"ext": "json3", "url": "https://example.com/auto/bn.json3", "name": "Bangla"},
                   {"ext": "vtt", "url": "https://example.com/auto/bn.vtt", "name": "Bangla"}]
        }
    }"#;

    const SAMPLE_PLAYLIST_JSON: &str = r#"{
        "id": "PLabc123",
        "title": "Sample Playlist",
        "webpage_url": "https://www.youtube.com/playlist?list=PLabc123",
        "_type": "playlist",
        "uploader": "Playlist Owner",
        "entries": [
            {"id": "vid001", "title": "First", "url": "https://www.youtube.com/watch?v=vid001", "duration": 100.0, "view_count": 10, "_type": "url"},
            {"id": "vid002", "title": "Second", "webpage_url": "https://www.youtube.com/watch?v=vid002", "duration": 200.0, "channel": "Chan", "_type": "url"}
        ]
    }"#;

    // ---- parse_extract_json ----

    #[test]
    fn extract_video_parses_item_fields() {
        let result = parse_extract_json(SAMPLE_VIDEO_JSON).unwrap();
        let item = &result.item;
        assert_eq!(item.id, "dQw4w9WgXcQ");
        assert_eq!(item.title, "Sample Video Title");
        assert_eq!(item.url, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        assert_eq!(item.platform, Platform::YouTube);
        assert_eq!(item.duration_secs, Some(212.5));
        assert_eq!(
            item.thumbnail.as_deref(),
            Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/maxresdefault.jpg")
        );
        // `channel` wins over `uploader`, as in Kotlin.
        assert_eq!(item.uploader.as_deref(), Some("Sample Channel"));
        assert_eq!(item.kind, MediaKind::Video);
        assert_eq!(item.view_count, Some(1_234_567));
        assert!(!item.is_live);
        assert!(result.entries.is_empty());
    }

    #[test]
    fn extract_video_parses_formats_and_skips_storyboards() {
        let result = parse_extract_json(SAMPLE_VIDEO_JSON).unwrap();
        let ids: Vec<&str> = result
            .formats
            .iter()
            .map(|f| f.format_id.as_str())
            .collect();
        assert_eq!(ids, vec!["140", "137", "22"]);
        let audio = &result.formats[0];
        assert_eq!(audio.ext, "m4a");
        assert_eq!(audio.vcodec, "none");
        assert_eq!(audio.acodec, "mp4a.40.2");
        assert_eq!(audio.filesize, Some(3_440_000));
        assert_eq!(audio.abr, Some(129.5));
        let hd = &result.formats[1];
        assert_eq!(hd.height, Some(1080));
        assert_eq!(hd.width, Some(1920));
        assert_eq!(hd.fps, Some(30.0));
        assert_eq!(hd.filesize, Some(66_300_000));
        assert_eq!(hd.note, "1080p");
    }

    #[test]
    fn extract_video_parses_subtitles_with_auto_fallback_and_vtt_preference() {
        let result = parse_extract_json(SAMPLE_VIDEO_JSON).unwrap();
        assert_eq!(result.subtitles.len(), 2);
        let en = result.subtitles.iter().find(|s| s.lang == "en").unwrap();
        assert_eq!(en.name, "English");
        assert_eq!(en.ext, "vtt");
        assert_eq!(en.url, "https://example.com/subs/en.vtt");
        // bn only exists as automatic captions; the vtt rendition wins.
        let bn = result.subtitles.iter().find(|s| s.lang == "bn").unwrap();
        assert_eq!(bn.url, "https://example.com/auto/bn.vtt");
        assert_eq!(bn.ext, "vtt");
    }

    #[test]
    fn extract_playlist_returns_entries_and_playlist_item() {
        let result = parse_extract_json(SAMPLE_PLAYLIST_JSON).unwrap();
        assert_eq!(result.item.kind, MediaKind::Playlist);
        assert_eq!(result.item.title, "Sample Playlist");
        assert_eq!(result.item.uploader.as_deref(), Some("Playlist Owner"));
        assert!(result.formats.is_empty());
        assert_eq!(result.entries.len(), 2);
        assert_eq!(result.entries[0].id, "vid001");
        assert_eq!(result.entries[0].duration_secs, Some(100.0));
        assert_eq!(result.entries[1].uploader.as_deref(), Some("Chan"));
        // Entries without an explicit thumbnail get the YouTube fallback.
        assert_eq!(
            result.entries[0].thumbnail.as_deref(),
            Some("https://i.ytimg.com/vi/vid001/hqdefault.jpg")
        );
    }

    #[test]
    fn extract_audio_only_result_is_audio_kind() {
        let json = r#"{"id":"a1","title":"Song","webpage_url":"https://soundcloud.com/x/song","duration":180.0,"formats":[{"format_id":"0","ext":"mp3","vcodec":"none","acodec":"mp3","abr":128.0}]}"#;
        let result = parse_extract_json(json).unwrap();
        assert_eq!(result.item.kind, MediaKind::Audio);
        assert_eq!(result.item.platform, Platform::SoundCloud);
        assert_eq!(result.formats.len(), 1);
    }

    #[test]
    fn extract_live_flag_from_live_status() {
        let json = r#"{"id":"live1","title":"Live","webpage_url":"https://www.youtube.com/watch?v=live1","live_status":"is_live","duration":0}"#;
        let result = parse_extract_json(json).unwrap();
        assert!(result.item.is_live);
        assert_eq!(result.item.duration_secs, None);
    }

    #[test]
    fn extract_rejects_blank_and_invalid_json() {
        assert!(parse_extract_json("").is_err());
        assert!(parse_extract_json("   ").is_err());
        assert!(parse_extract_json("{not json").is_err());
        assert!(parse_extract_json("[1,2,3]").is_err());
    }

    // ---- parse_progress_line ----

    #[test]
    fn progress_parses_full_line() {
        let update =
            parse_progress_line("[download]  45.3% of ~  10.24MiB at    1.50MiB/s ETA 00:05")
                .unwrap();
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
    fn progress_parses_decimal_units_and_hour_eta() {
        let update =
            parse_progress_line("[download] 10.0% of 500.00MB at 2.00MB/s ETA 01:02:03").unwrap();
        assert_eq!(update.total, Some(500_000_000));
        assert_eq!(update.downloaded, 50_000_000);
        assert_eq!(update.speed_bps, Some(2_000_000));
        assert_eq!(update.eta_secs, Some(3723));
    }

    #[test]
    fn progress_parses_kib_and_bytes_per_sec() {
        let update =
            parse_progress_line("[download] 99.9% of 1024.00KiB at 512.00B/s ETA 00:01").unwrap();
        assert_eq!(update.total, Some(1_048_576));
        assert_eq!(update.speed_bps, Some(512));
        assert_eq!(update.eta_secs, Some(1));
    }

    #[test]
    fn progress_unknown_speed_and_eta_become_none() {
        let update =
            parse_progress_line("[download] 12.5% of ~ 50.00MiB at Unknown speed ETA Unknown")
                .unwrap();
        assert_eq!(update.total, Some((50.0 * 1_048_576.0) as u64));
        assert_eq!(update.speed_bps, None);
        assert_eq!(update.eta_secs, None);
    }

    #[test]
    fn progress_completed_line_has_no_speed_or_eta() {
        let update = parse_progress_line("[download] 100% of 10.00MiB in 00:00:05").unwrap();
        assert_eq!(update.percent, 100.0);
        assert_eq!(update.downloaded, update.total.unwrap());
        assert_eq!(update.speed_bps, None);
        assert_eq!(update.eta_secs, None);
    }

    #[test]
    fn progress_rejects_non_progress_lines() {
        assert!(parse_progress_line("").is_none());
        assert!(parse_progress_line("[download] Destination: /tmp/video.mp4").is_none());
        assert!(parse_progress_line("[Merger] Merging formats").is_none());
        assert!(parse_progress_line("ERROR: video unavailable").is_none());
        assert!(parse_progress_line(" 45.3% of 10MiB at 1MiB/s").is_none());
    }

    // ---- parse_search_json_lines ----

    #[test]
    fn search_lines_parse_flat_entries() {
        let text = concat!(
            "{\"id\":\"s1\",\"title\":\"One\",\"url\":\"https://www.youtube.com/watch?v=s1\",\"duration\":61.0,\"view_count\":100,\"channel\":\"Chan A\"}\n",
            "{\"id\":\"s2\",\"title\":\"Two\",\"webpage_url\":\"https://www.youtube.com/watch?v=s2\",\"duration\":122.0}\n"
        );
        let items = parse_search_json_lines(text);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, "s1");
        assert_eq!(items[0].title, "One");
        assert_eq!(items[0].uploader.as_deref(), Some("Chan A"));
        assert_eq!(items[0].view_count, Some(100));
        assert_eq!(items[0].platform, Platform::YouTube);
        assert_eq!(items[1].id, "s2");
        assert_eq!(items[1].duration_secs, Some(122.0));
    }

    #[test]
    fn search_lines_skip_junk_and_dedupe_by_url() {
        let text = concat!(
            "WARNING: something\n",
            "\n",
            "{\"id\":\"s1\",\"title\":\"One\",\"url\":\"https://www.youtube.com/watch?v=s1\"}\n",
            "{broken json}\n",
            "{\"id\":\"s1b\",\"title\":\"Dupe URL\",\"url\":\"https://www.youtube.com/watch?v=s1\"}\n"
        );
        let items = parse_search_json_lines(text);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "One");
    }

    #[test]
    fn search_lines_flatten_playlist_document_and_skip_bare_channels() {
        let text = concat!(
            "{\"id\":\"PL1\",\"title\":\"Feed\",\"_type\":\"playlist\",\"entries\":[",
            "{\"id\":\"f1\",\"title\":\"Feed One\",\"url\":\"https://www.youtube.com/watch?v=f1\",\"duration\":30.0},",
            "{\"id\":\"ch1\",\"title\":\"Channel Tab\",\"url\":\"https://www.youtube.com/channel/UC123\"}",
            "]}\n"
        );
        let items = parse_search_json_lines(text);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "f1");
    }

    #[test]
    fn search_lines_empty_input_is_empty() {
        assert!(parse_search_json_lines("").is_empty());
        assert!(parse_search_json_lines("\n\nnot json\n").is_empty());
    }
}
