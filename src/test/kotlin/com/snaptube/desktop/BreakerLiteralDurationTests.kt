package com.snaptube.desktop

import com.snaptube.desktop.extractor.InMemoryPoTokenBreakerStore
import com.snaptube.desktop.extractor.PoTokenException
import com.snaptube.desktop.extractor.PoTokenFailureBreaker
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * K5-E: PoTokenFailureBreaker tests asserting LITERAL durations.
 *
 * The existing PoTokenProvidersTests breaker tests reference the
 * implementation's own constants (e.g. `TRIP_DURATIONS_MILLIS[0]`),
 * which makes them circular: a wrong constant would pass its own
 * test. Every duration below is a literal number of milliseconds
 * taken from the spec (EXTRACTOR-RE / PoTokenFailureBreaker docs:
 * the escalation ladder is 5 min, 30 min, 2 h, 6 h, clamped at 6 h):
 *
 *   5 min  = 300000 ms
 *   30 min = 1800000 ms
 *   2 h    = 7200000 ms
 *   6 h    = 21600000 ms
 *
 * Persisted-trip load guard: per the independent audit's RE
 * re-verification (2026-12-02), the original's `p00.S(j)` discards a
 * persisted trip whose remaining time exceeds the LAST ladder element
 * (6 h = 21600000 ms) — the pre-K5 desktop code compared against the
 * sum of all durations (30900000 ms), which was one of the audit's
 * corrected constants. These tests pin the corrected boundary with
 * literals: remaining == 21600000 is kept, 21600001 is discarded.
 */
class BreakerLiteralDurationTests {

    private class Clock(var now: Long = 1_000_000L)

    private fun breaker(clock: Clock, store: InMemoryPoTokenBreakerStore = InMemoryPoTokenBreakerStore()) =
        PoTokenFailureBreaker(store = store, nowMillis = { clock.now })

    private fun tripWithMintFailures(b: PoTokenFailureBreaker) {
        repeat(3) { b.recordFailure(PoTokenFailureBreaker.Stage.MINT) }
    }

    @Test
    fun firstTripLastsLiteral300000Millis() {
        val clock = Clock()
        val b = breaker(clock)
        tripWithMintFailures(b)
        assertTrue(b.isTripped())
        assertEquals(PoTokenFailureBreaker.Trip.FAIL_LIMIT, b.currentTrip())

        // 1 ms before the literal 5-minute mark: still tripped, and the
        // allow-check throws the literal fail code.
        clock.now += 299999L
        assertTrue(b.isTripped())
        val e = assertFailsWith<PoTokenException> { b.checkAllowed() }
        assertEquals("breaker_fail_limit", e.failCode)

        // At exactly +300000 ms the trip has expired; the allow-check
        // auto-clears the trip and the MINT counter.
        clock.now += 1L
        assertFalse(b.isTripped())
        b.checkAllowed()
        assertNull(b.currentTrip())
        assertEquals(0, b.mintFailureCount())
    }

    @Test
    fun escalationLadderLiteralDurations() {
        val clock = Clock()
        val b = breaker(clock)
        // Consecutive trips escalate 5m -> 30m -> 2h -> 6h, then the
        // index clamps so the fifth trip is again 6h. All literals.
        val ladder = longArrayOf(300000L, 1800000L, 7200000L, 21600000L, 21600000L)
        for ((index, duration) in ladder.withIndex()) {
            tripWithMintFailures(b)
            assertTrue(b.isTripped(), "trip $index should be active")
            clock.now += duration - 1L
            assertTrue(b.isTripped(), "trip $index should still be active 1 ms before $duration ms")
            clock.now += 1L
            assertFalse(b.isTripped(), "trip $index should expire at exactly $duration ms")
            // Auto-clear on the allow-check so the next trip can start;
            // the trip COUNT is kept, which is what drives the ladder.
            b.checkAllowed()
            assertNull(b.currentTrip())
        }
    }

    @Test
    fun webViewBadTripLastsLiteral300000Millis() {
        val clock = Clock()
        val b = breaker(clock)
        b.tripWebViewBad()
        assertEquals(PoTokenFailureBreaker.Trip.WEBVIEW_BAD, b.currentTrip())
        clock.now += 299999L
        assertTrue(b.isTripped())
        clock.now += 1L
        assertFalse(b.isTripped())
    }

    @Test
    fun persistedTripAtExactly21600000MillisRemainingIsKept() {
        val clock = Clock()
        val store = InMemoryPoTokenBreakerStore()
        // Persisted format: mintFailures|tripCount|tripUntilMillis|tripName.
        store.save("0|1|${clock.now + 21600000L}|FAIL_LIMIT")
        val b = breaker(clock, store)
        assertTrue(b.isTripped())
        assertEquals(PoTokenFailureBreaker.Trip.FAIL_LIMIT, b.currentTrip())
        val e = assertFailsWith<PoTokenException> { b.checkAllowed() }
        assertEquals("breaker_fail_limit", e.failCode)
    }

    @Test
    fun persistedTripJustAbove21600000MillisRemainingIsDiscarded() {
        // K5-corrected load guard (audit, 2026-12-02): the original's
        // p00.S(j) compares the remaining time against the LAST ladder
        // element (6 h = 21600000 ms), not the sum of all durations.
        // 21600001 ms remaining is therefore discarded as stale on load.
        val clock = Clock()
        val store = InMemoryPoTokenBreakerStore()
        store.save("0|1|${clock.now + 21600001L}|WEBVIEW_BAD")
        val b = breaker(clock, store)
        assertFalse(b.isTripped())
        assertNull(b.currentTrip())
        assertNull(store.load(), "stale persisted trip must be cleared on load")
    }

    @Test
    fun persistedGuardBoundaryIsLiteral21600000Millis() {
        // remaining == 21600000 (exactly 6 h) -> kept (covered above by
        // persistedTripAtExactly21600000MillisRemainingIsKept).
        // remaining == 21600001 -> discarded: breaker resets, clearing
        // the persisted state entirely.
        val clockReset = Clock()
        val storeReset = InMemoryPoTokenBreakerStore()
        storeReset.save("0|1|${clockReset.now + 21600001L}|FAIL_LIMIT")
        val reset = breaker(clockReset, storeReset)
        assertFalse(reset.isTripped())
        assertNull(reset.currentTrip())
        assertEquals(0, reset.mintFailureCount())
        assertNull(storeReset.load(), "stale persisted trip must be cleared on load")
        reset.checkAllowed() // must not throw
    }

    @Test
    fun persistedMintFailureCountLoadsAndNextFailureTripsFor300000() {
        val clock = Clock()
        val store = InMemoryPoTokenBreakerStore()
        store.save("2|0|0|")
        val b = breaker(clock, store)
        assertEquals(2, b.mintFailureCount())
        assertFalse(b.isTripped())
        // The third MINT failure trips, for the literal first duration.
        b.recordFailure(PoTokenFailureBreaker.Stage.MINT)
        assertTrue(b.isTripped())
        clock.now += 299999L
        assertTrue(b.isTripped())
        clock.now += 1L
        assertFalse(b.isTripped())
    }
}
