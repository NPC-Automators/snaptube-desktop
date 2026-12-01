//! Unique identifiers, replacing `java.util.UUID` in the Kotlin app.
//!
//! Two kinds of id are produced here:
//!
//! - [`new_id`] — a random UUID v4, for entities that simply need a fresh,
//!   unique identity (library entries, subscriptions, vault items, ...).
//! - [`new_job_id`] — a deterministic, name-based id derived from a download
//!   URL and a creation timestamp. Enqueuing the same URL at the same moment
//!   yields the same job id, so duplicate enqueues can be recognised and
//!   de-duplicated by callers; a different URL (or a different timestamp)
//!   yields a different id.
//!
//! `snaptube-core` deliberately has no `sha2` dependency (the contract
//! assigns SHA-256 hashing to the engine crate), so the deterministic
//! derivation below uses FNV-1a hashing plus a SplitMix64 expansion — both
//! fully specified, platform-independent, and stable across runs and builds,
//! which is the only property [`new_job_id`] promises.

use uuid::Uuid;

/// Returns a fresh random UUID v4 as a hyphenated 36-character string,
/// e.g. `"550e8400-e29b-41d4-a716-446655440000"`.
///
/// This is the direct replacement for Kotlin's `UUID.randomUUID().toString()`.
pub fn new_id() -> String {
    Uuid::new_v4().to_string()
}

/// Returns the deterministic job id for a download of `url` created at
/// `now` (seconds since the Unix epoch, matching the `created_at` field of
/// `DownloadJob`).
///
/// The id is formatted as a hyphenated 36-character UUID string with the
/// version nibble set to `5` (name-based, per RFC 4122) and the standard
/// variant bits, so it parses with [`Uuid::from_str`] exactly like the
/// random ids from [`new_id`]. It is stable for the same `(url, now)` pair
/// and differs when either input differs.
pub fn new_job_id(url: &str, now: i64) -> String {
    // Hash the URL and the timestamp together, with a domain separator and
    // an explicit separator byte so that e.g. ("ab", 1) and ("a", ...) style
    // boundary ambiguities cannot collide by construction.
    let mut hash = fnv1a_64(b"snaptube-job-id\0");
    hash = fnv1a_64_continue(hash, url.as_bytes());
    hash = fnv1a_64_continue(hash, &[0xff]);
    hash = fnv1a_64_continue(hash, &now.to_le_bytes());

    // Expand the 64-bit hash to 128 bits with SplitMix64, whose output is
    // deterministic for a given seed on every platform.
    let mut state = hash;
    let mut bytes = [0u8; 16];
    for chunk in bytes.as_chunks_mut::<8>().0 {
        chunk.copy_from_slice(&splitmix64(&mut state).to_le_bytes());
    }

    // Set the RFC 4122 version (5, name-based) and variant (10xx) bits so
    // the value is a well-formed UUID string.
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;

    Uuid::from_bytes(bytes).to_string()
}

/// FNV-1a 64-bit hash of `data`, starting from the standard offset basis.
fn fnv1a_64(data: &[u8]) -> u64 {
    fnv1a_64_continue(0xcbf2_9ce4_8422_2325, data)
}

/// FNV-1a 64-bit hash of `data`, continuing from a previous hash value.
fn fnv1a_64_continue(mut hash: u64, data: &[u8]) -> u64 {
    const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
    for &byte in data {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// One SplitMix64 step: advances `state` and returns the mixed output.
fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn new_id_has_uuid_v4_format() {
        let id = new_id();
        // Hyphenated UUID string: 8-4-4-4-12 hex digits = 36 chars.
        assert_eq!(id.len(), 36, "id should be 36 chars: {id}");
        let bytes = id.as_bytes();
        for pos in [8, 13, 18, 23] {
            assert_eq!(bytes[pos], b'-', "expected hyphen at {pos} in {id}");
        }
        // All non-hyphen characters are lowercase hex digits.
        for (i, &b) in bytes.iter().enumerate() {
            if [8, 13, 18, 23].contains(&i) {
                continue;
            }
            assert!(
                b.is_ascii_hexdigit() && !b.is_ascii_uppercase(),
                "expected lowercase hex at {i} in {id}"
            );
        }
        // Version nibble (first char of the third group) must be '4'.
        assert_eq!(bytes[14], b'4', "version nibble should be 4 in {id}");
        // Variant nibble (first char of the fourth group) must be 8/9/a/b.
        assert!(
            matches!(bytes[19], b'8' | b'9' | b'a' | b'b'),
            "variant nibble should be 8, 9, a or b in {id}"
        );
        // And it must round-trip through the uuid parser as version 4.
        let parsed = Uuid::parse_str(&id).expect("new_id should parse as a UUID");
        assert_eq!(parsed.get_version(), Some(uuid::Version::Random));
    }

    #[test]
    fn new_id_is_unique_over_1000_ids() {
        let mut seen = HashSet::with_capacity(1000);
        for _ in 0..1000 {
            let id = new_id();
            assert!(seen.insert(id.clone()), "duplicate id generated: {id}");
        }
        assert_eq!(seen.len(), 1000);
    }

    #[test]
    fn new_job_id_is_stable_for_same_inputs() {
        let url = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
        let now = 1_764_000_000;
        let first = new_job_id(url, now);
        let second = new_job_id(url, now);
        assert_eq!(first, second, "same url + now must give the same job id");
    }

    #[test]
    fn new_job_id_differs_by_url() {
        let now = 1_764_000_000;
        let a = new_job_id("https://www.youtube.com/watch?v=aaaaaaaaaaa", now);
        let b = new_job_id("https://www.youtube.com/watch?v=bbbbbbbbbbb", now);
        let c = new_job_id("https://vimeo.com/123456789", now);
        assert_ne!(a, b);
        assert_ne!(a, c);
        assert_ne!(b, c);
    }

    #[test]
    fn new_job_id_differs_by_timestamp() {
        let url = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
        let a = new_job_id(url, 1_764_000_000);
        let b = new_job_id(url, 1_764_000_001);
        assert_ne!(a, b, "different creation times must give different job ids");
    }

    #[test]
    fn new_job_id_has_uuid_format() {
        let id = new_job_id("https://example.com/video", 0);
        assert_eq!(id.len(), 36, "job id should be 36 chars: {id}");
        let bytes = id.as_bytes();
        for pos in [8, 13, 18, 23] {
            assert_eq!(bytes[pos], b'-', "expected hyphen at {pos} in {id}");
        }
        // Name-based version nibble.
        assert_eq!(bytes[14], b'5', "job id version nibble should be 5 in {id}");
        assert!(
            Uuid::parse_str(&id).is_ok(),
            "job id should parse as a UUID"
        );
    }

    #[test]
    fn new_job_id_handles_empty_and_unicode_urls() {
        // No panics, and distinct inputs still produce distinct ids.
        let empty = new_job_id("", 42);
        assert_eq!(empty.len(), 36);
        let unicode = new_job_id("https://example.com/ভিডিও", 42);
        assert_eq!(unicode.len(), 36);
        assert_ne!(empty, unicode);
        assert_eq!(unicode, new_job_id("https://example.com/ভিডিও", 42));
    }
}
