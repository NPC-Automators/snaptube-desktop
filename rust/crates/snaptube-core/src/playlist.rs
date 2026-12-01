//! Playlist flattening and batch download-job construction.
//!
//! Ports two pieces of Kotlin behaviour onto the contract types:
//!
//! - [`flatten_entries`] is the pure counterpart of
//!   `YtDlpService.parseFlatPlaylist`: a flat-playlist result is reduced
//!   to the downloadable entries themselves — advertisement / tracker
//!   entries are dropped and duplicates are removed, keeping the first
//!   occurrence and the original order (Kotlin used
//!   `distinctBy { it.url.ifBlank { it.id } }`; the contract specifies
//!   de-duplication by id, with the URL as the key for the rare entry
//!   whose id is blank).
//! - [`batch_jobs`] is the pure counterpart of building one queued
//!   `DownloadTask` per playlist entry, as `DownloadManager.enqueueBatch`
//!   persisted them: every item becomes a [`DownloadJob`] in the
//!   `Queued` state, stamped with the caller-supplied time and pointing
//!   at a sanitized file inside the target directory. No I/O happens
//!   here — ids are derived deterministically (see [`job_id`]) instead
//!   of the Kotlin random UUID, so the function stays testable.

use std::collections::HashSet;
use std::path::Path;

use crate::filename::sanitize_filename;
use crate::model::{DownloadJob, DownloadStatus, MediaItem};
use crate::presets::PresetKind;

/// Ad / tracker hosts from the Kotlin `SiteCatalog.adTrackerDomains`
/// blocklist. An entry whose URL host is one of these domains, or a
/// sub-domain of one, is an ad/tracker pointer rather than media.
const AD_TRACKER_HOSTS: &[&str] = &[
    "101com.com",
    "101order.com",
    "2mdn.net",
    "2o7.net",
    "360yield.com",
    "adnxs.com",
    "adservice.google.com",
    "ads.yahoo.com",
    "applovin.com",
    "criteo.com",
    "doubleclick.net",
    "googleadservices.com",
    "googlesyndication.com",
    "inmobi.com",
    "mbridge.com",
    "moatads.com",
    "outbrain.com",
    "pangleglobal.com",
    "pubnative.net",
    "scorecardresearch.com",
    "taboola.com",
    "vungle.com",
];

/// True when `url`'s host is an ad/tracker host (or a sub-domain of
/// one), mirroring Kotlin `SiteCatalog.isAdBlockedUrl`. URLs that do
/// not parse, or have no host, are not ads.
fn is_ad_or_tracker_url(url: &str) -> bool {
    let host = match url::Url::parse(url.trim()) {
        Ok(parsed) => match parsed.host_str() {
            Some(host) => host.to_ascii_lowercase(),
            None => return false,
        },
        Err(_) => return false,
    };
    AD_TRACKER_HOSTS
        .iter()
        .any(|tracker| host == *tracker || host.ends_with(&format!(".{tracker}")))
}

/// Flatten a playlist / channel entry list into the downloadable
/// entries: advertisement and tracker entries (by URL host, see
/// [`AD_TRACKER_HOSTS`]) are dropped, and duplicates are removed by
/// `id` — the first occurrence wins and the relative order of the
/// surviving entries is preserved. Entries with a blank id fall back
/// to their URL as the de-duplication key, as in the Kotlin
/// `distinctBy { it.url.ifBlank { it.id } }`.
pub fn flatten_entries(entries: Vec<MediaItem>) -> Vec<MediaItem> {
    let mut seen: HashSet<String> = HashSet::with_capacity(entries.len());
    let mut flattened = Vec::with_capacity(entries.len());
    for entry in entries {
        if is_ad_or_tracker_url(&entry.url) {
            continue;
        }
        let key = if entry.id.trim().is_empty() {
            entry.url.clone()
        } else {
            entry.id.clone()
        };
        if seen.insert(key) {
            flattened.push(entry);
        }
    }
    flattened
}

/// File extension a preset's output lands in: the audio presets
/// produce `m4a` (native audio, kept as-is) / `mp3` (converted), and
/// every video preset merges into an `mp4` container — matching the
/// preset descriptions in `presets.rs`.
fn extension_for(preset: PresetKind) -> &'static str {
    match preset {
        PresetKind::FastAudio => "m4a",
        PresetKind::ClassicMp3 => "mp3",
        PresetKind::Fast360 | PresetKind::High720 | PresetKind::Best => "mp4",
    }
}

/// Deterministic 12-hex-digit job id for the `index`-th item of a
/// batch, mirroring the shape of the Kotlin `UUID.randomUUID()
/// .toString().take(12)` ids without needing randomness (or an extra
/// crate) in pure core code. FNV-1a over the batch timestamp, the
/// position in the batch and the item's id/URL makes the id stable
/// for identical inputs and distinct for distinct items or positions.
fn job_id(item: &MediaItem, index: usize, now: i64) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |bytes: &[u8]| {
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    mix(&now.to_le_bytes());
    mix(&index.to_le_bytes());
    mix(item.id.as_bytes());
    mix(&[0]);
    mix(item.url.as_bytes());
    format!("{:012x}", hash & 0x0000_ffff_ffff_ffff)
}

/// Build one queued [`DownloadJob`] per item, in input order, all
/// sharing `preset`, the output directory `dir` and the timestamps
/// `now` (used for both `created_at` and `updated_at`).
///
/// Each job's `output_path` is `dir` joined with the item's sanitized
/// title plus the preset's extension; an item whose title sanitizes
/// to nothing falls back to its id (or `"download"`). When several
/// items in the same batch would land on the same path, later ones
/// get a `" (2)"`, `" (3)"`, … suffix so no two jobs in the batch
/// overwrite each other. `format_id` is left `None` — the preset, not
/// a concrete format, drives the download — and progress / speed /
/// eta / filesize start empty with `downloaded == 0`.
pub fn batch_jobs(
    items: &[MediaItem],
    preset: PresetKind,
    dir: &str,
    now: i64,
) -> Vec<DownloadJob> {
    let ext = extension_for(preset);
    let mut used_paths: HashSet<String> = HashSet::with_capacity(items.len());
    let mut jobs = Vec::with_capacity(items.len());

    for (index, item) in items.iter().enumerate() {
        // sanitize_filename never returns an empty string (it falls back
        // to FALLBACK_FILENAME), so the id fallback must key off the raw
        // title being blank, not the sanitized result.
        let base = if item.title.trim().is_empty() {
            sanitize_filename(&item.id)
        } else {
            sanitize_filename(&item.title)
        };

        let mut file_name = format!("{base}.{ext}");
        let mut output_path = join_path(dir, &file_name);
        let mut suffix = 2;
        while !used_paths.insert(output_path.clone()) {
            file_name = format!("{base} ({suffix}).{ext}");
            output_path = join_path(dir, &file_name);
            suffix += 1;
        }

        jobs.push(DownloadJob {
            id: job_id(item, index, now),
            url: item.url.clone(),
            title: item.title.clone(),
            platform: item.platform,
            format_id: None,
            preset,
            output_path,
            status: DownloadStatus::Queued,
            progress: 0.0,
            speed_bps: None,
            eta_secs: None,
            filesize: None,
            downloaded: 0,
            error: None,
            created_at: now,
            updated_at: now,
        });
    }
    jobs
}

/// Join a directory and a file name into a path string. An empty
/// `dir` yields the bare file name rather than a leading separator.
fn join_path(dir: &str, file_name: &str) -> String {
    let dir = dir.trim();
    if dir.is_empty() {
        return file_name.to_string();
    }
    Path::new(dir)
        .join(file_name)
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MediaKind;
    use crate::site::Platform;

    fn item(id: &str, title: &str, url: &str) -> MediaItem {
        MediaItem {
            id: id.to_string(),
            url: url.to_string(),
            title: title.to_string(),
            platform: Platform::YouTube,
            duration_secs: Some(180.0),
            thumbnail: None,
            uploader: Some("Uploader".to_string()),
            kind: MediaKind::Video,
            view_count: None,
            is_live: false,
        }
    }

    fn video(id: &str) -> MediaItem {
        item(
            id,
            &format!("Video {id}"),
            &format!("https://www.youtube.com/watch?v={id}"),
        )
    }

    fn ids(items: &[MediaItem]) -> Vec<&str> {
        items.iter().map(|i| i.id.as_str()).collect()
    }

    // ---- flatten_entries ----

    #[test]
    fn flatten_keeps_distinct_entries_in_order() {
        let flat = flatten_entries(vec![video("a"), video("b"), video("c")]);
        assert_eq!(ids(&flat), vec!["a", "b", "c"]);
    }

    #[test]
    fn flatten_drops_duplicates_by_id_keeping_first() {
        let mut dupe = video("a");
        dupe.title = "Same id, different title".to_string();
        dupe.url = "https://www.youtube.com/watch?v=other".to_string();
        let flat = flatten_entries(vec![video("a"), video("b"), dupe]);
        assert_eq!(ids(&flat), vec!["a", "b"]);
        assert_eq!(flat[0].title, "Video a");
    }

    #[test]
    fn flatten_keeps_same_url_under_different_ids() {
        // De-duplication is by id, per the contract.
        let mut second = video("b");
        second.url = "https://www.youtube.com/watch?v=a".to_string();
        let flat = flatten_entries(vec![video("a"), second]);
        assert_eq!(ids(&flat), vec!["a", "b"]);
    }

    #[test]
    fn flatten_dedupes_blank_ids_by_url() {
        let one = item("", "One", "https://www.youtube.com/watch?v=x");
        let two = item("", "Two", "https://www.youtube.com/watch?v=x");
        let three = item("", "Three", "https://www.youtube.com/watch?v=y");
        let flat = flatten_entries(vec![one, two, three]);
        assert_eq!(flat.len(), 2);
        assert_eq!(flat[0].title, "One");
        assert_eq!(flat[1].title, "Three");
    }

    #[test]
    fn flatten_drops_ad_and_tracker_entries() {
        let ad = item(
            "ad1",
            "Sponsored",
            "https://googleads.g.doubleclick.net/pagead/ads",
        );
        let tracker = item(
            "ad2",
            "Tracker",
            "https://www.googlesyndication.com/pagead/js/adsbygoogle.js",
        );
        let syndication_sub = item(
            "ad3",
            "Ad",
            "https://ads.doubleclick.net/ddm/trackimp",
        );
        let flat = flatten_entries(vec![video("a"), ad, tracker, syndication_sub, video("b")]);
        assert_eq!(ids(&flat), vec!["a", "b"]);
    }

    #[test]
    fn flatten_keeps_lookalike_media_hosts() {
        // A host merely containing a tracker name as a path segment or
        // as a prefix label is not the tracker host itself.
        let keeper = item(
            "k",
            "Keeper",
            "https://doubleclick.net.example.com/watch?v=k",
        );
        let flat = flatten_entries(vec![keeper]);
        assert_eq!(ids(&flat), vec!["k"]);
    }

    #[test]
    fn flatten_empty_input_is_empty() {
        assert!(flatten_entries(Vec::new()).is_empty());
    }

    // ---- batch_jobs ----

    #[test]
    fn batch_jobs_builds_one_queued_job_per_item_in_order() {
        let items = vec![video("a"), video("b")];
        let jobs = batch_jobs(&items, PresetKind::High720, "/downloads", 1_700_000_000);
        assert_eq!(jobs.len(), 2);
        for (job, item) in jobs.iter().zip(&items) {
            assert_eq!(job.url, item.url);
            assert_eq!(job.title, item.title);
            assert_eq!(job.platform, item.platform);
            assert_eq!(job.preset, PresetKind::High720);
            assert_eq!(job.format_id, None);
            assert_eq!(job.status, DownloadStatus::Queued);
            assert_eq!(job.progress, 0.0);
            assert_eq!(job.speed_bps, None);
            assert_eq!(job.eta_secs, None);
            assert_eq!(job.filesize, None);
            assert_eq!(job.downloaded, 0);
            assert_eq!(job.error, None);
            assert_eq!(job.created_at, 1_700_000_000);
            assert_eq!(job.updated_at, 1_700_000_000);
            assert!(!job.id.is_empty());
        }
        assert_ne!(jobs[0].id, jobs[1].id);
    }

    #[test]
    fn batch_jobs_output_paths_use_sanitized_title_and_preset_extension() {
        let items = vec![item(
            "a",
            "My Video: Part 1/2?",
            "https://www.youtube.com/watch?v=a",
        )];
        let jobs = batch_jobs(&items, PresetKind::High720, "/downloads", 42);
        assert!(jobs[0].output_path.starts_with("/downloads/"));
        assert!(jobs[0].output_path.ends_with(".mp4"));
        let file_name = jobs[0].output_path.rsplit('/').next().unwrap();
        assert!(file_name.contains("My Video"));
        assert!(!file_name.contains([':', '/', '?']));

        let mp3 = batch_jobs(&items, PresetKind::ClassicMp3, "/downloads", 42);
        assert!(mp3[0].output_path.ends_with(".mp3"));

        let audio = batch_jobs(&items, PresetKind::FastAudio, "/downloads", 42);
        assert!(audio[0].output_path.ends_with(".m4a"));

        let fast = batch_jobs(&items, PresetKind::Fast360, "/downloads", 42);
        assert!(fast[0].output_path.ends_with(".mp4"));

        let best = batch_jobs(&items, PresetKind::Best, "/downloads", 42);
        assert!(best[0].output_path.ends_with(".mp4"));
    }

    #[test]
    fn batch_jobs_ids_are_deterministic_and_batch_scoped() {
        let items = vec![video("a"), video("b")];
        let first = batch_jobs(&items, PresetKind::Best, "/d", 7);
        let again = batch_jobs(&items, PresetKind::Best, "/d", 7);
        assert_eq!(first, again);
        // The same item queued again in a later batch gets a new id.
        let later = batch_jobs(&items, PresetKind::Best, "/d", 8);
        assert_ne!(first[0].id, later[0].id);
        assert_eq!(first[0].id.len(), 12);
    }

    #[test]
    fn batch_jobs_duplicate_titles_get_distinct_paths() {
        let items = vec![video("a"), {
            let mut b = video("b");
            b.title = "Video a".to_string();
            b
        }];
        let jobs = batch_jobs(&items, PresetKind::Fast360, "/downloads", 1);
        assert_eq!(jobs[0].output_path, "/downloads/Video a.mp4");
        assert_eq!(jobs[1].output_path, "/downloads/Video a (2).mp4");
    }

    #[test]
    fn batch_jobs_empty_title_falls_back_to_id() {
        let items = vec![item("xyz", "", "https://www.youtube.com/watch?v=xyz")];
        let jobs = batch_jobs(&items, PresetKind::ClassicMp3, "/music", 5);
        assert_eq!(jobs[0].output_path, "/music/xyz.mp3");
    }

    #[test]
    fn batch_jobs_empty_dir_and_empty_items() {
        assert!(batch_jobs(&[], PresetKind::Best, "/downloads", 0).is_empty());
        let jobs = batch_jobs(&[video("a")], PresetKind::Best, "", 0);
        assert_eq!(jobs[0].output_path, "Video a.mp4");
    }
}
