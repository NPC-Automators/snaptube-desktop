//! Integration tests for the engine's cleaner and clipboard monitor,
//! exercised through the crate's public API only.
//!
//! - Cleaner: a temporary fixture download directory (finished files,
//!   partial-download leftovers, a zero-byte file, nested folders and
//!   one large file) is scanned with
//!   [`snaptube_engine::cleaner::scan`], then its junk is moved to a
//!   trash directory with [`snaptube_engine::cleaner::clean`], and the
//!   post-clean state is verified by scanning again.
//! - Clipboard: a polling sequence of clipboard texts — as the Kotlin
//!   `ClipboardHelper.readText()` would hand them to the ClipMonitor
//!   loop in `Main.kt` — is fed to
//!   [`snaptube_engine::clipboard::ClipboardMonitor`], and each new
//!   supported URL must be surfaced exactly once.

#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use snaptube_engine::cleaner::{clean, scan, LargeFile};
use snaptube_engine::clipboard::ClipboardMonitor;

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A fresh, uniquely named directory under `std::env::temp_dir()`.
fn temp_test_dir(label: &str) -> PathBuf {
    let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "snaptube-engine-it-{}-{label}-{unique}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

fn write_file(dir: &Path, name: &str, contents: &[u8]) -> PathBuf {
    let path = dir.join(name);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dir");
    }
    fs::write(&path, contents).expect("write test file");
    path
}

fn cleanup(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
}

/// Build the fixture download tree used by the cleaner tests:
///
/// ```text
/// downloads/
///   finished.mp4          17 bytes, kept
///   finished.mp3           5 bytes, kept
///   partial.mp4.part       7 bytes, junk (partial suffix)
///   state.ytdl             4 bytes, junk (yt-dlp state suffix)
///   scratch.tmp            3 bytes, junk (temp suffix)
///   empty.mkv              0 bytes, junk (zero-byte)
///   nested/
///     leftover.part        6 bytes, junk (nested partial)
///     big-movie.mkv       64 bytes, kept, above the 32-byte threshold
/// ```
///
/// Returns `(downloads_dir, junk_paths_sorted, kept_paths)`.
fn fixture_downloads(root: &Path) -> (PathBuf, Vec<PathBuf>, Vec<PathBuf>) {
    let downloads = root.join("downloads");
    let kept = vec![
        write_file(&downloads, "finished.mp4", b"finished video!!!"),
        write_file(&downloads, "finished.mp3", b"audio"),
        write_file(&downloads, "nested/big-movie.mkv", &[9u8; 64]),
    ];
    let mut junk = vec![
        write_file(&downloads, "partial.mp4.part", b"partial"),
        write_file(&downloads, "state.ytdl", b"stat"),
        write_file(&downloads, "scratch.tmp", b"tmp"),
        write_file(&downloads, "empty.mkv", b""),
        write_file(&downloads, "nested/leftover.part", b"nested"),
    ];
    junk.sort();
    (downloads, junk, kept)
}

#[test]
fn cleaner_scan_classifies_fixture_dir() {
    let root = temp_test_dir("scan-fixture");
    let (downloads, junk, kept) = fixture_downloads(&root);

    let result = scan(&downloads, 32);

    // Every junk file is found, in sorted path order, and nothing
    // finished is misclassified.
    assert_eq!(result.junk_files, junk);
    for path in &kept {
        assert!(
            !result.junk_files.contains(path),
            "kept file classified as junk: {}",
            path.display()
        );
    }
    // cache_bytes is the summed size of the junk: 7 + 4 + 3 + 0 + 6.
    assert_eq!(result.cache_bytes, 20);

    // Only the 64-byte movie clears the 32-byte threshold.
    assert_eq!(
        result.large_files,
        vec![LargeFile {
            path: downloads.join("nested/big-movie.mkv"),
            size: 64,
        }]
    );

    cleanup(&root);
}

#[test]
fn cleaner_clean_moves_fixture_junk_to_trash_and_frees_bytes() {
    let root = temp_test_dir("clean-fixture");
    let (downloads, junk, kept) = fixture_downloads(&root);
    let trash = root.join("trash");

    let scanned = scan(&downloads, 32);
    let freed = clean(&scanned.junk_files, &trash).expect("clean succeeds");

    // Freed bytes match the scan's cache figure exactly.
    assert_eq!(freed, scanned.cache_bytes);
    assert_eq!(freed, 20);

    // Every junk file left the downloads tree and landed in the trash
    // with its contents intact.
    for path in &junk {
        assert!(!path.exists(), "junk still in place: {}", path.display());
        let name = path.file_name().expect("junk file has a name");
        let trashed = trash.join(name);
        assert!(
            trashed.is_file(),
            "junk missing from trash: {}",
            trashed.display()
        );
    }
    assert_eq!(
        fs::read(trash.join("partial.mp4.part")).expect("read trashed part"),
        b"partial"
    );
    assert_eq!(
        fs::read(trash.join("leftover.part")).expect("read trashed nested part"),
        b"nested"
    );

    // Kept files are untouched, in place and byte-identical.
    for path in &kept {
        assert!(path.is_file(), "kept file vanished: {}", path.display());
    }
    assert_eq!(
        fs::read(downloads.join("finished.mp4")).expect("read kept video"),
        b"finished video!!!"
    );
    assert_eq!(
        fs::metadata(downloads.join("nested/big-movie.mkv"))
            .expect("stat kept movie")
            .len(),
        64
    );

    // A fresh scan of the downloads tree finds no junk and no cache
    // bytes, while the large file is still reported.
    let after = scan(&downloads, 32);
    assert!(after.junk_files.is_empty());
    assert_eq!(after.cache_bytes, 0);
    assert_eq!(after.large_files.len(), 1);

    cleanup(&root);
}

#[test]
fn cleaner_scan_of_missing_dir_is_empty_not_an_error() {
    let root = temp_test_dir("scan-missing");
    let missing = root.join("no-such-downloads");

    let result = scan(&missing, 1);

    assert!(result.junk_files.is_empty());
    assert!(result.large_files.is_empty());
    assert_eq!(result.cache_bytes, 0);

    cleanup(&root);
}

#[test]
fn clipboard_monitor_surfaces_each_new_url_exactly_once() {
    // A realistic poll sequence: the clipboard starts empty, the user
    // copies a bare YouTube short link (with share tracking), the
    // monitor polls it several times, the clipboard is cleared, the
    // same link is still reported by the OS once more, and finally a
    // different video is copied.
    let polls = [
        "",
        "   ",
        "youtu.be/abc123?si=share&utm_source=app",
        "youtu.be/abc123?si=share&utm_source=app",
        "youtu.be/abc123?si=share&utm_source=app",
        "",
        "youtu.be/abc123?si=share&utm_source=app",
        "https://www.youtube.com/watch?v=xyz789",
        "https://www.youtube.com/watch?v=xyz789",
    ];

    let mut monitor = ClipboardMonitor::new();
    let surfaced: Vec<String> = polls
        .iter()
        .filter_map(|text| monitor.observe(text))
        .collect();

    // Each distinct URL surfaced exactly once, normalised: scheme
    // added and tracking parameters stripped. Clearing the clipboard
    // in between did not re-arm the first URL.
    assert_eq!(
        surfaced,
        vec![
            "https://youtu.be/abc123".to_string(),
            "https://www.youtube.com/watch?v=xyz789".to_string(),
        ]
    );
    assert_eq!(monitor.last_seen, "https://www.youtube.com/watch?v=xyz789");
}

#[test]
fn clipboard_monitor_ignores_text_trackers_and_repeats_until_reset() {
    let mut monitor = ClipboardMonitor::new();

    // Free text, a URL embedded in a sentence, and an ad/tracker host
    // never surface.
    assert_eq!(monitor.observe("lofi beats to relax to"), None);
    assert_eq!(monitor.observe("watch https://youtu.be/abc123 now"), None);
    assert_eq!(monitor.observe("https://doubleclick.net/ad"), None);

    // A supported URL surfaces once; repeats do not.
    let url = "https://vimeo.com/12345";
    assert_eq!(monitor.observe(url), Some(url.to_string()));
    assert_eq!(monitor.observe(url), None);
    assert_eq!(monitor.observe(url), None);

    // After a reset (monitor toggled off and back on) the URL still
    // sitting on the clipboard is surfaced again — once.
    monitor.reset();
    assert_eq!(monitor.last_seen, "");
    assert_eq!(monitor.observe(url), Some(url.to_string()));
    assert_eq!(monitor.observe(url), None);
}

#[test]
fn clipboard_monitor_tracks_urls_across_cleaner_workflow() {
    // The two features side by side, as in the app: while a download
    // directory accumulates junk, copied links keep surfacing once
    // each, independent of the cleaner state.
    let root = temp_test_dir("combined");
    let (downloads, _junk, _kept) = fixture_downloads(&root);

    let mut monitor = ClipboardMonitor::new();
    assert_eq!(
        monitor.observe("https://soundcloud.com/artist/track"),
        Some("https://soundcloud.com/artist/track".to_string())
    );

    let scanned = scan(&downloads, 32);
    assert_eq!(scanned.junk_files.len(), 5);
    let trash = root.join("trash");
    assert_eq!(
        clean(&scanned.junk_files, &trash).expect("clean succeeds"),
        scanned.cache_bytes
    );

    // Cleaning did not disturb the monitor: the same clipboard text is
    // still a repeat, and the next copied URL still surfaces.
    assert_eq!(monitor.observe("https://soundcloud.com/artist/track"), None);
    assert_eq!(
        monitor.observe("instagram.com/reel/xyz"),
        Some("https://instagram.com/reel/xyz".to_string())
    );

    cleanup(&root);
}
