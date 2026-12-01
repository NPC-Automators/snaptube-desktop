//! Junk / cache scanning and cleaning for the download directory,
//! ported from the cleaner behaviour in the Kotlin original
//! (`DownloadManager.scanLargeFiles`, `scanJunkBreakdown` and
//! `cleanJunkAndCache`, surfaced by the Settings tab's "Junk & Cache
//! Clean" and "Large files clean" screens).
//!
//! A file counts as junk when it is a leftover partial download or
//! temporary file — its name ends in `.part`, `.ytdl`, `.tmp` or
//! `.temp` (the Kotlin cleaner matches `.part` / `.ytdl` / `.temp`;
//! the contract adds `.tmp`) — or when it is zero bytes long. Files at
//! or above a caller-supplied size threshold are additionally
//! reported as large files, largest first, mirroring
//! `scanLargeFiles` (20 MiB by default in Kotlin).
//!
//! [`clean`] never deletes outright: each junk file is moved into a
//! trash directory, so a clean is recoverable from the trash screen,
//! and the number of bytes freed (the total size of the files actually
//! moved) is returned.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::EngineResult;

/// Name suffixes that mark a file as a partial / temporary leftover.
const JUNK_SUFFIXES: [&str; 4] = [".part", ".ytdl", ".tmp", ".temp"];

/// One file at or above the large-file threshold passed to [`scan`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LargeFile {
    pub path: PathBuf,
    pub size: u64,
}

/// Outcome of scanning a directory tree with [`scan`].
///
/// `cache_bytes` is the total size in bytes of everything in
/// `junk_files` — the figure the Kotlin UI shows as "junk & cache
/// found". `large_files` is sorted by size, largest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub cache_bytes: u64,
    pub junk_files: Vec<PathBuf>,
    pub large_files: Vec<LargeFile>,
}

/// Whether a file name marks the file as junk: a partial-download or
/// temporary suffix (case-insensitive, as download tools are not
/// consistent about casing).
fn has_junk_suffix(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    JUNK_SUFFIXES.iter().any(|suffix| lower.ends_with(suffix))
}

/// Whether the file at `path` with size `size` is junk: a junk suffix
/// or a zero-byte file.
fn is_junk(path: &Path, size: u64) -> bool {
    size == 0 || has_junk_suffix(path)
}

/// Walk `dir` recursively and classify the regular files in it.
///
/// Junk files (see the module docs) are collected in `junk_files`,
/// sorted by path, and their total size is reported as `cache_bytes`.
/// Files whose size is at least `large_threshold` are collected in
/// `large_files`, sorted by size descending (path ascending on ties).
/// The two lists are independent, as in the Kotlin original, so a
/// huge `.part` file can appear in both.
///
/// A missing or unreadable `dir` — and unreadable entries below it —
/// are not errors: they simply contribute nothing, mirroring the
/// Kotlin scans, which return empty results for a missing download
/// directory. Symbolic links are not followed, so a link cycle can
/// never loop the walk.
pub fn scan(dir: &Path, large_threshold: u64) -> ScanResult {
    let mut result = ScanResult::default();
    let mut pending: Vec<PathBuf> = vec![dir.to_path_buf()];

    while let Some(current) = pending.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        // Sort each directory's entries so the walk order — and thus
        // the order of `junk_files` — is deterministic.
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .collect();
        paths.sort();
        for path in paths {
            let Ok(file_type) = fs::symlink_metadata(&path).map(|meta| meta.file_type()) else {
                continue;
            };
            if file_type.is_dir() {
                pending.push(path);
            } else if file_type.is_file() {
                let Ok(metadata) = fs::metadata(&path) else {
                    continue;
                };
                let size = metadata.len();
                if is_junk(&path, size) {
                    result.cache_bytes = result.cache_bytes.saturating_add(size);
                    result.junk_files.push(path.clone());
                }
                if size >= large_threshold {
                    result.large_files.push(LargeFile { path, size });
                }
            }
            // Symlinks and anything else are skipped entirely.
        }
    }

    result.junk_files.sort();
    result
        .large_files
        .sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
    result
}

/// First free destination for `file_name` inside `trash_dir`: the name
/// itself, or `name.1`, `name.2`, … when earlier cleans (or an
/// identically named file from another folder) already claimed it, so
/// a move never overwrites something already in the trash.
fn free_trash_destination(trash_dir: &Path, file_name: &std::ffi::OsStr) -> PathBuf {
    let direct = trash_dir.join(file_name);
    if !direct.exists() {
        return direct;
    }
    for counter in 1..u64::MAX {
        let mut candidate_name = file_name.to_os_string();
        candidate_name.push(format!(".{counter}"));
        let candidate = trash_dir.join(candidate_name);
        if !candidate.exists() {
            return candidate;
        }
    }
    direct
}

/// Move every file in `junk` into `trash_dir` and return the total
/// number of bytes freed (the summed sizes of the files moved).
///
/// `trash_dir` is created when missing. Entries that have vanished
/// since the scan, are no longer regular files, or cannot be moved
/// are skipped without failing the whole clean — as in the Kotlin
/// cleaner, which only counts a file as freed when its delete
/// succeeds. A rename that fails because source and trash live on
/// different filesystems falls back to copy-then-remove.
pub fn clean(junk: &[PathBuf], trash_dir: &Path) -> EngineResult<u64> {
    fs::create_dir_all(trash_dir)?;

    let mut freed: u64 = 0;
    for source in junk {
        let Ok(metadata) = fs::metadata(source) else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let Some(file_name) = source.file_name() else {
            continue;
        };
        let destination = free_trash_destination(trash_dir, file_name);
        let moved = fs::rename(source, &destination).or_else(|_| {
            fs::copy(source, &destination).and_then(|_| fs::remove_file(source))
        });
        if moved.is_ok() {
            freed = freed.saturating_add(metadata.len());
        } else {
            // A failed copy fallback may have left a partial copy
            // behind; do not leave a duplicate masquerading as trash.
            let _ = fs::remove_file(&destination);
        }
    }
    Ok(freed)
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    /// A fresh, uniquely named directory under `std::env::temp_dir()`.
    fn temp_test_dir(label: &str) -> PathBuf {
        let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "snaptube-cleaner-test-{}-{label}-{unique}",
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

    #[test]
    fn scan_finds_junk_by_suffix_and_zero_byte() {
        let dir = temp_test_dir("junk-kinds");
        let part = write_file(&dir, "video.mp4.part", b"partial");
        let ytdl = write_file(&dir, "video.ytdl", b"state");
        let tmp = write_file(&dir, "scratch.tmp", b"tmp");
        let temp = write_file(&dir, "scratch.temp", b"temp");
        let empty = write_file(&dir, "empty.mp4", b"");
        let keep = write_file(&dir, "movie.mp4", b"real movie bytes");

        let result = scan(&dir, 1024);

        assert_eq!(
            result.junk_files,
            {
                let mut expected = vec![
                    part.clone(),
                    ytdl.clone(),
                    tmp.clone(),
                    temp.clone(),
                    empty.clone(),
                ];
                expected.sort();
                expected
            }
        );
        assert!(!result.junk_files.contains(&keep));
        assert_eq!(
            result.cache_bytes,
            7 + 5 + 3 + 4 // .part + .ytdl + .tmp + .temp; zero-byte adds 0
        );
        assert!(result.large_files.is_empty());

        cleanup(&dir);
    }

    #[test]
    fn scan_junk_suffix_is_case_insensitive() {
        let dir = temp_test_dir("junk-case");
        let upper = write_file(&dir, "VIDEO.MP4.PART", b"x");

        let result = scan(&dir, 1024);

        assert_eq!(result.junk_files, vec![upper]);
        assert_eq!(result.cache_bytes, 1);

        cleanup(&dir);
    }

    #[test]
    fn scan_recurses_into_subdirectories() {
        let dir = temp_test_dir("nested");
        let nested_part = write_file(&dir, "a/b/c/clip.mkv.part", b"deep");
        let nested_large = write_file(&dir, "a/big.bin", &[7u8; 64]);
        write_file(&dir, "top.mp4", b"small");

        let result = scan(&dir, 32);

        assert_eq!(result.junk_files, vec![nested_part]);
        assert_eq!(
            result.large_files,
            vec![LargeFile {
                path: nested_large,
                size: 64,
            }]
        );

        cleanup(&dir);
    }

    #[test]
    fn scan_large_files_sorted_largest_first() {
        let dir = temp_test_dir("large-order");
        let medium = write_file(&dir, "medium.bin", &[0u8; 50]);
        let biggest = write_file(&dir, "biggest.bin", &[0u8; 200]);
        let smallest = write_file(&dir, "smallest.bin", &[0u8; 10]);
        write_file(&dir, "tiny.bin", &[0u8; 4]);

        let result = scan(&dir, 10);

        assert_eq!(
            result.large_files,
            vec![
                LargeFile {
                    path: biggest,
                    size: 200,
                },
                LargeFile {
                    path: medium,
                    size: 50,
                },
                LargeFile {
                    path: smallest,
                    size: 10,
                },
            ]
        );
        // None of these are junk: no junk suffix and none are empty.
        assert!(result.junk_files.is_empty());
        assert_eq!(result.cache_bytes, 0);

        cleanup(&dir);
    }

    #[test]
    fn scan_large_threshold_is_inclusive() {
        let dir = temp_test_dir("large-threshold");
        let exact = write_file(&dir, "exact.bin", &[1u8; 16]);
        write_file(&dir, "under.bin", &[1u8; 15]);

        let result = scan(&dir, 16);

        assert_eq!(
            result.large_files,
            vec![LargeFile {
                path: exact,
                size: 16,
            }]
        );

        cleanup(&dir);
    }

    #[test]
    fn scan_missing_and_empty_dirs_yield_empty_result() {
        let missing = std::env::temp_dir().join(format!(
            "snaptube-cleaner-test-{}-missing-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        assert_eq!(scan(&missing, 1), ScanResult::default());

        let dir = temp_test_dir("empty");
        assert_eq!(scan(&dir, 1), ScanResult::default());
        cleanup(&dir);
    }

    #[test]
    fn clean_moves_junk_to_trash_and_reports_freed_bytes() {
        let dir = temp_test_dir("clean-move");
        let trash = dir.join("trash");
        let part = write_file(&dir, "downloads/video.mp4.part", b"partial-data");
        let ytdl = write_file(&dir, "downloads/video.ytdl", b"st");
        let keep = write_file(&dir, "downloads/movie.mp4", b"keep me");

        let freed = clean(&[part.clone(), ytdl.clone()], &trash).expect("clean succeeds");

        assert_eq!(freed, 12 + 2);
        assert!(!part.exists());
        assert!(!ytdl.exists());
        assert_eq!(
            fs::read(trash.join("video.mp4.part")).expect("trashed part readable"),
            b"partial-data"
        );
        assert_eq!(
            fs::read(trash.join("video.ytdl")).expect("trashed ytdl readable"),
            b"st"
        );
        // Files not passed to clean are untouched.
        assert_eq!(fs::read(&keep).expect("kept file readable"), b"keep me");

        cleanup(&dir);
    }

    #[test]
    fn clean_creates_trash_dir_when_missing() {
        let dir = temp_test_dir("clean-create-trash");
        let trash = dir.join("deeply/nested/trash");
        let junk = write_file(&dir, "leftover.tmp", b"junk");

        let freed = clean(&[junk], &trash).expect("clean succeeds");

        assert_eq!(freed, 4);
        assert!(trash.join("leftover.tmp").is_file());

        cleanup(&dir);
    }

    #[test]
    fn clean_never_overwrites_existing_trash() {
        let dir = temp_test_dir("clean-collision");
        let trash = dir.join("trash");
        fs::create_dir_all(&trash).expect("create trash dir");
        fs::write(trash.join("same.part"), b"old trash").expect("seed trash");
        let first = write_file(&dir, "one/same.part", b"first");
        let second = write_file(&dir, "two/same.part", b"second!");

        let freed =
            clean(&[first, second], &trash).expect("clean with collisions succeeds");

        assert_eq!(freed, 5 + 7);
        assert_eq!(
            fs::read(trash.join("same.part")).expect("original trash readable"),
            b"old trash"
        );
        assert_eq!(
            fs::read(trash.join("same.part.1")).expect("first collision readable"),
            b"first"
        );
        assert_eq!(
            fs::read(trash.join("same.part.2")).expect("second collision readable"),
            b"second!"
        );

        cleanup(&dir);
    }

    #[test]
    fn clean_skips_missing_files_and_directories() {
        let dir = temp_test_dir("clean-skips");
        let trash = dir.join("trash");
        let real = write_file(&dir, "real.part", b"data");
        let missing = dir.join("gone.part");
        let subdir = dir.join("folder.part");
        fs::create_dir_all(&subdir).expect("create directory entry");

        let freed = clean(&[missing, subdir, real], &trash).expect("clean succeeds");

        assert_eq!(freed, 4);
        assert!(trash.join("real.part").is_file());
        assert!(dir.join("folder.part").is_dir());

        cleanup(&dir);
    }

    #[test]
    fn clean_empty_list_frees_nothing() {
        let dir = temp_test_dir("clean-empty");
        let trash = dir.join("trash");

        let freed = clean(&[], &trash).expect("clean succeeds");

        assert_eq!(freed, 0);
        assert!(trash.is_dir());

        cleanup(&dir);
    }

    #[test]
    fn scan_then_clean_round_trip() {
        let dir = temp_test_dir("round-trip");
        let trash = dir.join("trash");
        write_file(&dir, "downloads/a.mp4.part", b"12345");
        write_file(&dir, "downloads/b.mp4", b"finished download");
        write_file(&dir, "downloads/empty.ytdl", b"");

        let scanned = scan(&dir, 1024 * 1024);
        assert_eq!(scanned.cache_bytes, 5);
        assert_eq!(scanned.junk_files.len(), 2);

        let freed = clean(&scanned.junk_files, &trash).expect("clean succeeds");
        assert_eq!(freed, scanned.cache_bytes);

        // The trashed copies live under `dir/trash`, so scan the
        // downloads folder itself for the post-clean state.
        let downloads_after = scan(&dir.join("downloads"), 1024 * 1024);
        assert!(downloads_after.junk_files.is_empty());
        assert_eq!(downloads_after.cache_bytes, 0);

        cleanup(&dir);
    }
}
