//! Retry policy for engine HTTP / process calls: exponential
//! backoff with full jitter, plus the predicate deciding whether an
//! HTTP status is worth retrying at all.
//!
//! There is no dedicated rate-limit type in the Kotlin original —
//! retries there are ad-hoc UI-level "Retry" buttons (e.g. the
//! format-picker and feed error states). This module is the Rust
//! engine's shared, testable version of that retry behaviour, as
//! specified by `rust/CONTRACT.md`:
//!
//! - The nominal delay for an attempt is `500 ms * 2^attempt`,
//!   capped at 30 s.
//! - The actual delay is drawn with *full jitter*: uniformly in
//!   `0..=nominal`, so concurrent callers that failed together do
//!   not retry in lockstep.
//! - Jitter randomness comes from a small xorshift64* generator —
//!   the engine crate has no `rand` dependency. [`Backoff::next_delay`]
//!   seeds it from the current wall-clock time mixed with the
//!   attempt count; [`Backoff::next_delay_with_seed`] takes the seed
//!   as a parameter so tests (and any caller needing reproducibility)
//!   get a fully deterministic sequence.
//!
//! [`should_retry`] follows the usual transient-failure rule: retry
//! on `408 Request Timeout`, `425 Too Early`, `429 Too Many
//! Requests`, and any `5xx` server error; never on success,
//! redirects, or other `4xx` client errors, which will fail again
//! identically if resent unchanged.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Nominal delay of the first attempt, in milliseconds.
const BASE_DELAY_MS: u64 = 500;

/// Hard cap on the nominal delay, in milliseconds (30 s).
const MAX_DELAY_MS: u64 = 30_000;

/// Golden-ratio constant used to mix seeds / attempt counts into a
/// non-zero xorshift state (xorshift is stuck forever at zero).
const SEED_MIX: u64 = 0x9E37_79B9_7F4A_7C15;

/// Exponential-backoff state: how many delays have been handed out.
///
/// Construct with [`Backoff::new`] (or `Backoff { attempt: 0 }`),
/// call [`Backoff::next_delay`] before each retry, and
/// [`Backoff::reset`] once the guarded operation succeeds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Backoff {
    /// Number of delays already produced; the next delay's nominal
    /// value is `500 ms * 2^attempt`, capped at 30 s.
    pub attempt: u32,
}

impl Backoff {
    /// A fresh backoff whose first delay is based on attempt 0.
    pub fn new() -> Self {
        Self { attempt: 0 }
    }

    /// The next retry delay, seeded from the wall clock.
    ///
    /// Advances `attempt` by one (saturating at `u32::MAX`). The
    /// returned duration is full-jittered: somewhere in
    /// `0..=min(500 ms * 2^attempt, 30 s)` for the pre-increment
    /// attempt count, so successive calls are not reproducible —
    /// use [`Backoff::next_delay_with_seed`] when they must be.
    pub fn next_delay(&mut self) -> Duration {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        // Mix the attempt in so two Backoffs created in the same
        // nanosecond at different depths still diverge.
        let seed = nanos ^ (self.attempt as u64).wrapping_mul(SEED_MIX);
        self.next_delay_with_seed(seed)
    }

    /// The next retry delay, deterministically derived from `seed`.
    ///
    /// Same contract as [`Backoff::next_delay`] — advances `attempt`
    /// by one (saturating) and returns a full-jitter delay in
    /// `0..=min(500 ms * 2^attempt, 30 s)` — but a given
    /// `(attempt, seed)` pair always yields the same delay, which
    /// makes retry behaviour reproducible in tests.
    pub fn next_delay_with_seed(&mut self, seed: u64) -> Duration {
        let cap = cap_ms(self.attempt);
        let delay = jitter_ms(seed, self.attempt, cap);
        self.attempt = self.attempt.saturating_add(1);
        Duration::from_millis(delay)
    }

    /// Forget all previous attempts; the next delay is attempt 0's
    /// again. Call this after the guarded operation succeeds.
    pub fn reset(&mut self) {
        self.attempt = 0;
    }
}

/// Nominal (pre-jitter) delay cap for `attempt`, in milliseconds:
/// `500 * 2^attempt`, saturated at [`MAX_DELAY_MS`].
///
/// `500 * 2^6 = 32_000` already exceeds the cap, so every attempt
/// from 6 upward returns the cap directly — no shift can overflow.
fn cap_ms(attempt: u32) -> u64 {
    if attempt >= 6 {
        MAX_DELAY_MS
    } else {
        BASE_DELAY_MS << attempt
    }
}

/// Full jitter: a pseudo-random delay in `0..=cap` milliseconds,
/// derived from `seed` and `attempt` with one xorshift64* step.
fn jitter_ms(seed: u64, attempt: u32, cap: u64) -> u64 {
    let mut state = seed ^ SEED_MIX ^ (attempt as u64).wrapping_mul(0xD1B5_4A32_D192_ED03);
    if state == 0 {
        state = SEED_MIX;
    }
    // xorshift64* (Marsaglia / Vigna): full period 2^64 - 1 for any
    // non-zero state.
    state ^= state >> 12;
    state ^= state << 25;
    state ^= state >> 27;
    let value = state.wrapping_mul(0x2545_F491_4F6C_DD1D);
    // `cap + 1` cannot overflow: cap <= 30_000.
    value % (cap + 1)
}

/// Whether an HTTP response with `status` is worth retrying.
///
/// Transient: `408`, `425`, `429`, and `500..=599`. Everything else
/// — `1xx`, `2xx`, `3xx`, the remaining `4xx` client errors, and
/// out-of-range codes above 599 — is final.
pub fn should_retry(status: u16) -> bool {
    matches!(status, 408 | 425 | 429 | 500..=599)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_backoff_starts_at_attempt_zero() {
        let backoff = Backoff::new();
        assert_eq!(backoff.attempt, 0);
        assert_eq!(Backoff::default(), backoff);
        assert_eq!(Backoff { attempt: 0 }, backoff);
    }

    #[test]
    fn cap_doubles_each_attempt_until_the_30s_ceiling() {
        assert_eq!(cap_ms(0), 500);
        assert_eq!(cap_ms(1), 1_000);
        assert_eq!(cap_ms(2), 2_000);
        assert_eq!(cap_ms(3), 4_000);
        assert_eq!(cap_ms(4), 8_000);
        assert_eq!(cap_ms(5), 16_000);
        assert_eq!(cap_ms(6), MAX_DELAY_MS);
        assert_eq!(cap_ms(7), MAX_DELAY_MS);
        assert_eq!(cap_ms(100), MAX_DELAY_MS);
        assert_eq!(cap_ms(u32::MAX), MAX_DELAY_MS);
    }

    #[test]
    fn seeded_delay_never_exceeds_the_attempt_cap() {
        for attempt in [0u32, 1, 2, 3, 4, 5, 6, 10, 31] {
            for seed in [0u64, 1, 42, 0xDEAD_BEEF, u64::MAX] {
                let mut backoff = Backoff { attempt };
                let delay = backoff.next_delay_with_seed(seed);
                assert!(
                    delay <= Duration::from_millis(cap_ms(attempt)),
                    "attempt {attempt} seed {seed}: {delay:?} over cap"
                );
            }
        }
    }

    #[test]
    fn seeded_delay_is_deterministic() {
        let mut a = Backoff::new();
        let mut b = Backoff::new();
        for seed in [7u64, 123_456, 9, 0, u64::MAX] {
            assert_eq!(
                a.next_delay_with_seed(seed),
                b.next_delay_with_seed(seed),
                "same attempt + seed must give the same delay (seed {seed})"
            );
        }
        assert_eq!(a.attempt, b.attempt);
    }

    #[test]
    fn different_seeds_usually_give_different_delays() {
        // Not a strict guarantee of the generator, but with a 30 s
        // cap the seeded values for these seeds are spread out; this
        // guards against a jitter function that ignores its seed.
        let delays: Vec<Duration> = (0..16u64)
            .map(|seed| Backoff { attempt: 10 }.next_delay_with_seed(seed))
            .collect();
        let mut distinct = delays.clone();
        distinct.sort();
        distinct.dedup();
        assert!(
            distinct.len() > 1,
            "16 seeds produced a single delay: {delays:?}"
        );
    }

    #[test]
    fn zero_seed_is_not_stuck_at_zero_delay() {
        // xorshift's degenerate all-zero state must be avoided.
        let mut backoff = Backoff { attempt: 6 };
        assert!(backoff.next_delay_with_seed(0) > Duration::ZERO);
    }

    #[test]
    fn next_delay_advances_the_attempt() {
        let mut backoff = Backoff::new();
        assert!(backoff.next_delay() <= Duration::from_millis(500));
        assert_eq!(backoff.attempt, 1);
        assert!(backoff.next_delay() <= Duration::from_millis(1_000));
        assert_eq!(backoff.attempt, 2);
        let _ = backoff.next_delay_with_seed(1);
        assert_eq!(backoff.attempt, 3);
    }

    #[test]
    fn wall_clock_delay_respects_the_cap_at_high_attempts() {
        let mut backoff = Backoff { attempt: 20 };
        for _ in 0..8 {
            assert!(backoff.next_delay() <= Duration::from_millis(MAX_DELAY_MS));
        }
        assert_eq!(backoff.attempt, 28);
    }

    #[test]
    fn attempt_saturates_instead_of_overflowing() {
        let mut backoff = Backoff { attempt: u32::MAX };
        let delay = backoff.next_delay_with_seed(3);
        assert!(delay <= Duration::from_millis(MAX_DELAY_MS));
        assert_eq!(backoff.attempt, u32::MAX);
    }

    #[test]
    fn reset_returns_to_attempt_zero() {
        let mut backoff = Backoff::new();
        let _ = backoff.next_delay_with_seed(1);
        let _ = backoff.next_delay_with_seed(2);
        assert_eq!(backoff.attempt, 2);

        backoff.reset();
        assert_eq!(backoff, Backoff::new());
        // After reset the first-attempt cap applies again.
        assert!(backoff.next_delay_with_seed(1) <= Duration::from_millis(500));
    }

    #[test]
    fn retryable_statuses_are_retried() {
        for status in [408u16, 425, 429, 500, 501, 502, 503, 504, 507, 599] {
            assert!(should_retry(status), "{status} should be retried");
        }
    }

    #[test]
    fn success_redirect_and_client_errors_are_not_retried() {
        for status in [
            100u16, 200, 201, 204, 301, 302, 304, 400, 401, 403, 404, 405, 409, 410, 418, 422, 451,
            499,
        ] {
            assert!(!should_retry(status), "{status} should not be retried");
        }
    }

    #[test]
    fn out_of_range_statuses_are_not_retried() {
        for status in [0u16, 99, 600, 700, u16::MAX] {
            assert!(!should_retry(status), "{status} should not be retried");
        }
    }
}
