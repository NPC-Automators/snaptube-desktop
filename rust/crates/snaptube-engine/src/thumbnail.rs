//! Remote thumbnail fetching with an on-disk cache.
//!
//! In the Kotlin app thumbnails are loaded straight from their remote
//! URL by Coil (`RemoteThumbnail` in `ui/components/SnaptubeComponents.kt`)
//! every time a row renders. The Rust engine instead downloads each
//! thumbnail once into a cache directory so the Tauri frontend can
//! serve it locally and re-renders cost no network traffic.
//!
//! The cache filename is derived purely from the URL — the lowercase
//! hex SHA-256 of the URL string plus a `.jpg` extension — so the
//! mapping is stable across runs, collision-free for practical
//! purposes, and free of characters that would be unsafe in a path
//! (the raw URL is never used as a filename).

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{EngineError, EngineResult};
use crate::net::http_client;

/// Pure cache filename for a thumbnail URL: the lowercase hex SHA-256
/// of the exact URL string, with a `.jpg` extension.
///
/// Deterministic — the same URL always maps to the same filename, and
/// different URLs map to different filenames (up to SHA-256 collision
/// resistance). The result is always 68 characters: 64 hex digits plus
/// `.jpg`.
pub fn thumbnail_filename(url: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(url.as_bytes());
    let mut name = String::with_capacity(68);
    for byte in digest {
        // Two lowercase hex digits per byte, no per-byte allocation.
        name.push(HEX[(byte >> 4) as usize] as char);
        name.push(HEX[(byte & 0x0f) as usize] as char);
    }
    name.push_str(".jpg");
    name
}

/// Fetch the thumbnail at `url` into `cache_dir`, returning the local
/// path of the cached file.
///
/// The destination is `cache_dir.join(thumbnail_filename(url))`. If
/// that file already exists it is returned immediately without any
/// network traffic ("skip if exists"). Otherwise `cache_dir` is
/// created if needed, the URL is downloaded with the shared engine
/// HTTP client, and the response body is written to disk.
///
/// The body is first written to a sibling `*.part` file and then
/// renamed into place, so an interrupted download never leaves a
/// truncated file behind that later calls would mistake for a
/// complete cached thumbnail.
///
/// # Errors
/// - [`EngineError::Invalid`] if `url` is blank.
/// - [`EngineError::Http`] if the request fails or the server answers
///   with a non-success status.
/// - [`EngineError::Io`] if the cache directory or file cannot be
///   created or written.
pub async fn fetch_thumbnail(url: &str, cache_dir: &Path) -> EngineResult<PathBuf> {
    if url.trim().is_empty() {
        return Err(EngineError::Invalid(
            "thumbnail url must not be blank".to_string(),
        ));
    }

    let path = cache_dir.join(thumbnail_filename(url));
    if path.exists() {
        return Ok(path);
    }

    tokio::fs::create_dir_all(cache_dir).await?;

    let client = http_client(None)?;
    let bytes = client
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;

    // Re-check after the download: another task may have populated the
    // cache for the same URL while this request was in flight.
    if path.exists() {
        return Ok(path);
    }

    let tmp_path = cache_dir.join(format!("{}.part", thumbnail_filename(url)));
    tokio::fs::write(&tmp_path, &bytes).await?;
    match tokio::fs::rename(&tmp_path, &path).await {
        Ok(()) => Ok(path),
        Err(err) => {
            // Best effort: don't leave the partial file behind. If a
            // concurrent fetch won the race, its file is the answer.
            let _ = tokio::fs::remove_file(&tmp_path).await;
            if path.exists() {
                Ok(path)
            } else {
                Err(EngineError::Io(err))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filename_is_sha256_hex_of_url_plus_jpg() {
        // SHA-256("https://example.com/thumb.jpg"), computed externally.
        assert_eq!(
            thumbnail_filename("https://example.com/thumb.jpg"),
            "1b226345e6f6fd071da1a7cafd91107ab0c7057d8f506d3a7bd0445aa820d0d1.jpg"
        );
    }

    #[test]
    fn filename_matches_known_sha256_vectors() {
        // Standard SHA-256 test vectors: "" and "abc".
        assert_eq!(
            thumbnail_filename(""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855.jpg"
        );
        assert_eq!(
            thumbnail_filename("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad.jpg"
        );
    }

    #[test]
    fn filename_for_a_real_thumbnail_url() {
        assert_eq!(
            thumbnail_filename("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg"),
            "a0d76e087757c21ab8c97863fe8b092099b3adb0a9a1d70c875061998789e5ea.jpg"
        );
    }

    #[test]
    fn filename_shape_is_64_lowercase_hex_chars_plus_jpg() {
        let name = thumbnail_filename("https://example.com/any/image.png?x=1&y=2");
        assert_eq!(name.len(), 68);
        assert!(name.ends_with(".jpg"));
        let hex = &name[..64];
        assert!(
            hex.chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
            "expected lowercase hex, got {hex}"
        );
    }

    #[test]
    fn filename_is_deterministic() {
        let url = "https://cdn.example.com/thumbs/xyz.webp";
        assert_eq!(thumbnail_filename(url), thumbnail_filename(url));
    }

    #[test]
    fn different_urls_give_different_filenames() {
        let a = thumbnail_filename("https://example.com/a.jpg");
        let b = thumbnail_filename("https://example.com/b.jpg");
        assert_ne!(a, b);
        // Query strings are part of the URL, so they change the hash too.
        let c = thumbnail_filename("https://example.com/a.jpg?v=2");
        assert_ne!(a, c);
    }

    #[test]
    fn filename_contains_no_path_separators_or_url_characters() {
        let name = thumbnail_filename("https://example.com/a/b?c=d#e");
        assert!(!name.contains('/'));
        assert!(!name.contains('\\'));
        assert!(!name.contains('?'));
        assert!(!name.contains('#'));
        assert!(!name.contains(':'));
    }

    #[tokio::test]
    async fn blank_url_is_rejected_without_touching_disk() {
        let dir = std::env::temp_dir().join("snaptube-thumbnail-test-blank");
        let err = fetch_thumbnail("   ", &dir).await.unwrap_err();
        assert!(matches!(err, EngineError::Invalid(_)));
        assert!(!dir.exists());
    }

    #[tokio::test]
    async fn existing_cached_file_is_returned_without_network() {
        let dir = std::env::temp_dir().join(format!(
            "snaptube-thumbnail-test-cache-{}",
            std::process::id()
        ));
        let url = "https://example.invalid/never-fetched.jpg";
        let expected = dir.join(thumbnail_filename(url));
        tokio::fs::create_dir_all(&dir).await.unwrap();
        tokio::fs::write(&expected, b"fake-jpeg-bytes")
            .await
            .unwrap();

        // The host is `.invalid`, so any network attempt would fail;
        // success here proves the skip-if-exists path was taken.
        let got = fetch_thumbnail(url, &dir).await.unwrap();
        assert_eq!(got, expected);
        assert_eq!(tokio::fs::read(&got).await.unwrap(), b"fake-jpeg-bytes");

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }
}
