package com.snaptube.desktop.platform

import io.ktor.client.HttpClient
import io.ktor.client.request.get
import io.ktor.client.request.header
import io.ktor.client.request.parameter
import io.ktor.client.statement.HttpResponse
import java.util.Locale

/**
 * Wave K3 — availability check (EXTRACTOR-RE.md §3.3), ported from the
 * decompiled `extractor/pluginlib/common/AvailabilityChecker.java`.
 *
 * **Wired ON in the shipped flow since Wave K7-B6.** `YtDlpService`
 * constructs this checker by default and its pre-extract gate runs
 * unless the host kill-switch `SNAPTUBE_AVAILABILITY_GATE=false` (or
 * the service's constructor flag) disables it — as in the original,
 * which always gates non-player sources. Constructing the checker
 * itself still performs no network I/O (the Android original starts a
 * check from its singleton constructor — the desktop port deliberately
 * does not; the check runs at the gate, in `extractInfo`).
 *
 * Original semantics, read from the decompiled code:
 *  - Endpoint: `GET https://misc.api.thejeu.com/availability` with query
 *    params `networkCountryIso`, `vc` (app version code, when non-zero),
 *    `gl` and `udid` (device id) when available, and an `Accept-Language`
 *    header. On desktop only the caller-supplied params are sent — there is
 *    no telephony/device-id source, and none is fabricated.
 *  - Verdict rule: the response's status code decides — `available =
 *    (status != 418)`. **Any** completed non-418 response (including other
 *    error statuses, which arrive via the original's HttpException path
 *    with their status preserved) therefore records "available". A 418
 *    records **no verdict at all**: the failure is logged and the check is
 *    rescheduled with exponential backoff. A transport failure likewise
 *    records no verdict.
 *  - Backoff: `checkDelayFactor` starts at 1; each reschedule doubles it,
 *    capped at [MAX_DELAY_IN_SECONDS] = 512, and waits that many seconds —
 *    the delay sequence is 2, 4, 8, …, 512, 512 (see [backoffDelaySeconds]).
 *  - [isAvailable] is **fail-open**: with no verdict yet it returns the
 *    caller's default (the original's `isAvailable(boolean)` returns its
 *    argument when `result == null`; the no-arg form passes `true` when
 *    there is no Android context, and a device-derived value otherwise —
 *    that device input has no desktop equivalent, so the desktop no-arg
 *    equivalent is [isAvailable] with its default of `true`). Once a
 *    verdict exists it wins over the default. (The original also lets a
 *    plugin-loaded checker override the verdict reflectively; there is no
 *    plugin checker on desktop.)
 *  - The last HTTP status is retained ([lastHttpStatusCode], the original's
 *    static `sHttpStatus`).
 *
 * Desktop scheduling: the original drives retries from a main-looper
 * Handler; this port exposes the pure backoff function and a single-shot
 * suspending [checkOnce] — a host that wants the retry loop schedules it
 * with [backoffDelaySeconds]. No loop runs implicitly.
 */
class AvailabilityChecker(
    private val httpClient: HttpClient,
    private val queryParams: () -> Map<String, String> = { emptyMap() },
    private val acceptLanguage: () -> String = { Locale.getDefault().toString() }
) {
    @Volatile
    private var result: Boolean? = null

    @Volatile
    var lastHttpStatusCode: Int = 0
        private set

    /** The cached verdict, or null when no check has produced one yet. */
    fun cachedResult(): Boolean? = result

    /**
     * Fail-open availability: the cached verdict when one exists, else
     * [defaultWhenUnknown] (the original's `isAvailable(boolean)`).
     */
    fun isAvailable(defaultWhenUnknown: Boolean = true): Boolean = result ?: defaultWhenUnknown

    /**
     * One availability check (the original's remote-check runnable).
     * Returns the verdict, or null when the response was 418 or the request
     * failed — in both cases the previous cached verdict is left untouched,
     * exactly as in the original.
     */
    suspend fun checkOnce(): Boolean? {
        val response: HttpResponse = try {
            httpClient.get(AVAILABILITY_BASE_URL) {
                for ((key, value) in queryParams()) {
                    if (value.isNotEmpty()) {
                        parameter(key, value)
                    }
                }
                header("Accept-Language", acceptLanguage())
            }
        } catch (e: Exception) {
            // Transport failure: no verdict (the original logs and reschedules).
            return null
        }
        val status = response.status.value
        lastHttpStatusCode = status
        if (status == HTTP_TEAPOT) {
            // 418: log-fail path in the original — no verdict is recorded.
            return null
        }
        val verdict = status != HTTP_TEAPOT
        result = verdict
        return verdict
    }

    /**
     * Wave K5 — the original's pre-extract gate
     * (`AvailabilityChecker.checkAndWait(10_000 ms)`, EXTRACTOR-RE.md
     * §1.1): drive checks until a verdict exists or [timeoutMillis]
     * elapses, then return the (fail-open) availability. The original
     * blocks the extracting thread; this port suspends. Between attempts
     * it waits the original's backoff delay (see [backoffDelaySeconds]).
     * A verdict reached at any point is cached by [checkOnce] as usual.
     */
    suspend fun checkAndWait(timeoutMillis: Long = DEFAULT_CHECK_AND_WAIT_MILLIS): Boolean {
        if (result != null) return isAvailable()
        val deadline = System.currentTimeMillis() + timeoutMillis
        var attempt = 1
        while (true) {
            checkOnce()
            if (result != null) return isAvailable()
            val remaining = deadline - System.currentTimeMillis()
            if (remaining <= 0) return isAvailable()
            val waitSeconds = backoffDelaySeconds(attempt).toLong()
            attempt++
            kotlinx.coroutines.delay(minOf(waitSeconds * 1000, remaining))
        }
    }

    /** Clear the cached verdict (desktop convenience; the original has no reset). */
    fun clearCachedResult() {
        result = null
    }

    companion object {
        const val AVAILABILITY_BASE_URL = "https://misc.api.thejeu.com/availability"
        const val MAX_DELAY_IN_SECONDS = 512
        const val HTTP_TEAPOT = 418

        /** The original's pre-extract gate timeout (§1.1): 10 s. */
        const val DEFAULT_CHECK_AND_WAIT_MILLIS = 10_000L

        /**
         * Pure backoff (the original's `scheduleNextCheck`): the delay
         * before retry number [attempt] (1-based). The factor starts at 1
         * and doubles per reschedule, capped at [MAX_DELAY_IN_SECONDS]:
         * attempts 1, 2, 3, … → 2, 4, 8, …, 512, 512.
         */
        fun backoffDelaySeconds(attempt: Int): Int {
            require(attempt >= 1) { "attempt is 1-based" }
            var delay = 1
            repeat(attempt) {
                delay = (delay * 2).coerceAtMost(MAX_DELAY_IN_SECONDS)
            }
            return delay
        }
    }
}
