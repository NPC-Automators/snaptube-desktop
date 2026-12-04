package com.snaptube.desktop.extractor.sabr

import com.snaptube.desktop.extractor.sabr.wire.ClientAbrState
import com.snaptube.desktop.extractor.sabr.wire.EnabledTrackTypes
import com.snaptube.desktop.extractor.sabr.wire.FormatId
import com.snaptube.desktop.extractor.sabr.wire.StreamerContext
import com.snaptube.desktop.extractor.sabr.wire.VideoPlaybackAbrRequest
import java.io.InputStream
import java.io.InterruptedIOException
import java.util.Base64
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.delay

/**
 * Wave K4b - the UMP request session loop (port of
 * `com.snaptube.extractor.pluginlib.youtube.ump.UmpRequestHelper`,
 * EXTRACTOR-RE.md sections 5.3, 7.2 and 7.3). Method letters of the
 * original are noted per member.
 *
 * Transport note: the original sends the request body through the host
 * app bridge as base64 with data-encode-type 2 and the custom param
 * use_host_app_request=TRUE (the host executes the HTTP call). This
 * desktop port sends the raw body bytes through the [SabrTransport]
 * seam with the same headers - the same wire outcome at the server.
 * The Ktor-backed transport arrives in K4c; tests fake the seam.
 */

/** The HTTP seam: POST [body] to [url] with [headers], returning the response stream. */
interface SabrTransport {
    suspend fun post(url: String, headers: Map<String, String>, body: ByteArray): InputStream
}

/**
 * The PO-token seam (mirrors the callback role of youtube/ump/a.java):
 * return the current GVS PO token, or null/empty on failure.
 * [bypassCache] is true when a token is already held.
 */
interface SabrPoTokenCallback {
    suspend fun refreshPoToken(bypassCache: Boolean): String?
}

/** The sleep seam so tests never really sleep. The default is the kotlinx delay. */
fun interface SabrSleeper {
    suspend fun sleep(ms: Long)
}

/** The data-source-facing callbacks of section 5.3 (UmpRequestHelper.b in the original). */
interface UmpRequestListener {
    /** b(b75): a block was promoted for this format (end-of-media). */
    fun onFormatReady(state: FormatState)

    /** a(UmpException): the terminal, normalised error (delivered once, then rethrown by run()). */
    fun onError(e: Exception)

    /** onFinish(): the session completed. */
    fun onFinish()
}

class UmpRequestHelper(
    baseUrl: String,
    private val ustreamerConfigBase64: String,
    private val videoFormatId: FormatId?,
    private val audioFormatId: FormatId?,
    /** Stored for parity with the original constructor; see the note on initialPoToken below. */
    val videoId: String,
    private val transport: SabrTransport,
    private val poTokenCallback: SabrPoTokenCallback? = null,
    private val sleeper: SabrSleeper = SabrSleeper { ms -> delay(ms) },
    private val stickyResolution: Int = 720,
    initialPoToken: String = "",
) : UmpSessionCallback {

    /*
     * Constructor note (evidence: EXTRACTOR-RE.md section 7.5): in the
     * original, the 5th constructor argument is esb.g() - the `pot` URI
     * parameter, i.e. the INITIAL GVS PO token - and it is stored in the
     * helper's token field (j), not used as a video id. This port keeps
     * the task-specified videoId parameter (stored, unused by the loop,
     * exactly as no video id is used by the original loop) and takes the
     * initial token separately as initialPoToken.
     */

    /** The session state (xrb), exposed so K4c and tests can inspect it. */
    val state = UmpSessionState(this)

    var listener: UmpRequestListener? = null

    /**
     * Log seam for failures the original only logs (K5-D): currently
     * the Q() pre-emptive-refresh failure in onNonEmptyProtect. Null
     * (the default) preserves the previous no-logger behaviour.
     */
    var swallowedErrorLog: ((String) -> Unit)? = null

    private var currentBaseUrl: String = baseUrl // helper.i - redirect target replaces it (xrb.a.b)
    private var currentPoToken: String = initialPoToken // helper.j

    @Volatile
    var cancelled: Boolean = false // helper.g (AtomicBoolean)
        private set

    private var requestCounter = 1 // helper.f14o (o in the decompile's naming)

    // helper.k: current player_time_ms; -1 until setStartTimeMs is called (X()).
    private var playerTimeMs: Long = -1

    // helper.l: "anchor from scratch" flag used by T(); set by the first X() call.
    private var anchorFromScratch: Boolean = true

    // helper.m: whether X() has ever been called.
    private var startTimeSet: Boolean = false

    // helper.t: completion mode (W()); no caller in the filtered data
    // source, so it stays false in the original build - see setCompletionMode.
    private var completionMode: Boolean = false

    // helper.u: consecutive stall rounds (D()).
    private var stallRounds: Int = 0

    /** The headers of P(), minus Content-Length (left to the transport, which knows the body). */
    private val headers: Map<String, String> = linkedMapOf(
        "Accept" to "application/vnd.yt-ump",
        "Accept-Language" to "*",
        "Accept-Encoding" to "identity",
        "User-Agent" to "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 " +
            "(KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
        "Content-Type" to "application/x-protobuf",
    )

    // -- xrb.a wiring (the helper implements the session callback) ------

    /** xrb.a.a: empty in the original - parse errors surface via the rethrow, not this callback. */
    override fun onError(e: UmpException) = Unit

    /** xrb.a.b: the redirect target becomes the base URL of the next request. */
    override fun onRedirect(url: String) {
        currentBaseUrl = url
    }

    /** xrb.a.c: forward format-ready to the data-source listener. */
    override fun onFormatReady(format: FormatState) {
        listener?.onFormatReady(format)
    }

    /** xrb.a.e: empty stub in the original. */
    override fun onFormatsChanged(formats: List<FormatState>) = Unit

    // -- public controls -------------------------------------------------

    /** X(): set the start position; clamps to >= 0. The first call also fixes the T() anchor mode. */
    fun setStartTimeMs(ms: Long) {
        playerTimeMs = maxOf(ms, 0L)
        if (!startTimeSet) {
            anchorFromScratch = playerTimeMs <= 0
            startTimeSet = true
        }
    }

    /**
     * W(z): completion mode. In the original build nothing calls W(), so
     * completion is xi9.g() alone and the stall ladder in D() is inert;
     * enabling it here turns on the full-coverage completion test and
     * the -12/-14 stall ladder exactly as written in the decompile.
     */
    fun setCompletionMode(enabled: Boolean) {
        completionMode = enabled
    }

    /** r(): cancel the session. In-flight parses abort at the next part; see run() for the -7 path. */
    fun cancel() {
        cancelled = true
    }

    fun currentPlayerTimeMs(): Long = playerTimeMs

    fun currentPoTokenLength(): Int = currentPoToken.length

    // -- the session loop (call()) ---------------------------------------

    /**
     * Port of call(). Drives executeRounds() until completion, applying
     * the stall ladder (D()) between round batches.
     *
     * Divergence from the original, deliberate and documented: the
     * original runs on an executor as a Callable, so its terminal error
     * is delivered ONLY via the listener callback (b.a) and call()
     * returns null. This suspend port delivers the same normalised
     * UmpException to listener.onError once AND throws it, so coroutine
     * callers cannot miss it.
     *
     * Cancellation: the original's Future.cancel(true) interrupts the
     * worker thread, and the resulting InterruptedException normalises
     * to -7 via a0(). A coroutine has no thread to interrupt here, so a
     * cancel observed before the loop starts raises the same -7
     * directly; a cancel observed mid-parse throws InterruptedIOException
     * from the part callback (J()), which normalises to -7 the same way.
     */
    suspend fun run() {
        try {
            if (cancelled) throw UmpException(-7, "request cancelled")
            if (playerTimeMs < 0) return
            var lastSeqReceived = false // zG in call(): xi9.g() of any round so far
            while (true) {
                if (cancelled) return // loop-top check in call(): silent return
                val summary = executeRounds() ?: return // cancelled inside the transport retry
                lastSeqReceived = lastSeqReceived || summary.hasLastSequence()
                val complete = if (!completionMode) {
                    summary.hasLastSequence()
                } else {
                    lastSeqReceived && allFormatsAtFinalSegment()
                }
                if (complete) {
                    listener?.onFinish()
                    return
                }
                if (checkStall(lastSeqReceived)) return
            }
        } catch (e: CancellationException) {
            if (!cancelled) throw e
            val ue = UmpException(-7, e.message, e)
            listener?.onError(ue)
            throw ue
        } catch (e: Exception) {
            val ue = normalizeError(e)
            listener?.onError(ue)
            throw ue
        }
    }

    /** a0(): error normalisation - UmpException passes through; cancelled becomes -7; else -100 with the root cause. */
    internal fun normalizeError(e: Exception): UmpException {
        if (e is UmpException) return e
        if (cancelled) return UmpException(-7, e.message, e)
        var root: Throwable = e
        while (root.cause != null && root.cause !== root) root = root.cause!!
        return UmpException(-100, "${root.javaClass.simpleName}:${root.message}", e)
    }

    // -- x(): the request-round loop (<= 10 rounds) ----------------------

    private suspend fun executeRounds(): UmpResponseSummary? {
        var spsRetryCount = 0 // i in x()
        var lastSummary: UmpResponseSummary? = null
        var round = 1 // i2 in x()
        while (round <= 10) {
            sleepBackoff(round)
            val summary = postWithTransportRetry() ?: return null
            lastSummary = summary
            if (!isEmptyResponse(summary)) {
                onNonEmptyProtect(summary, round)
                return summary
            }
            when (emptyFollowUp(summary, round, spsRetryCount)) {
                FollowUp.SPS_RETRY -> spsRetryCount++
                FollowUp.REQUEST_ROUND_RETRY -> round++
                FollowUp.NONE -> {
                    state.fullReset()
                    throw UmpException(-10, emptyResponseMessage(summary, round))
                }
            }
        }
        val summary = lastSummary
            ?: throw UmpException(-100, "executeWithRetry finished unexpectedly")
        state.fullReset()
        if (isProtectRetryable(summary.protectCode)) {
            throw UmpException(-11, afterRoundsProtectMessage(summary.protectCode, 10, spsRetryCount))
        }
        throw UmpException(-10, afterRoundsMessage(summary, 10))
    }

    private enum class FollowUp { NONE, REQUEST_ROUND_RETRY, SPS_RETRY }

    /** F(xi9): the empty-response test; its shape depends on completion mode (t). */
    internal fun isEmptyResponse(summary: UmpResponseSummary): Boolean {
        if (!completionMode) return summary.isEmpty()
        val formats = summary.formats
        if (formats.isEmpty()) return true
        return formats.all { it.pendingSorted().isEmpty() }
    }

    /** B(xi9, round, spsRetryCount): the empty-response policy branch. */
    private suspend fun emptyFollowUp(
        summary: UmpResponseSummary,
        round: Int,
        spsRetryCount: Int,
    ): FollowUp {
        val protectCode = summary.protectCode
        if (protectCode == 3) {
            checkSpsCap(protectCode, round, spsRetryCount)
            refreshToken(protectCode, round, "empty-response")
            return FollowUp.SPS_RETRY
        }
        if (protectCode == 2) {
            checkSpsCap(protectCode, round, spsRetryCount)
            refreshTokenOrKeep(protectCode, round)
            sleepProtect2Floor(round)
            return FollowUp.SPS_RETRY
        }
        if (!canProgressByProtocol(summary)) return FollowUp.NONE
        return FollowUp.REQUEST_ROUND_RETRY
    }

    /** I(xi9): redirect-flagged or active SABR contexts present. */
    private fun canProgressByProtocol(summary: UmpResponseSummary): Boolean =
        summary.hasRedirect || state.activeContextTypes.isNotEmpty()

    /** C(xi9, round): non-empty responses with protectCode 2/3 get a best-effort pre-emptive refresh. */
    private suspend fun onNonEmptyProtect(summary: UmpResponseSummary, round: Int) {
        val protectCode = summary.protectCode
        if (!isProtectRetryable(protectCode)) return
        // Q(): failures are logged only, never thrown.
        if (poTokenCallback == null) return
        try {
            refreshToken(protectCode, round, "non-empty-response")
        } catch (e: Exception) {
            // K5-D: the original LOGS this failure (it is not a silent
            // swallow). This file has no logger, so the failure is
            // surfaced through the [swallowedErrorLog] seam (settable
            // by the host/tests) instead of being dropped; the control
            // flow is unchanged — Q() never throws.
            swallowedErrorLog?.invoke("onNonEmptyProtect refresh failed (round=$round): $e")
        }
    }

    /** H(code): protect codes that trigger a token refresh. */
    internal fun isProtectRetryable(code: Int): Boolean = code == 2 || code == 3

    /** v(code, round, spsRetryCount): refresh-driven retries are capped at 5. */
    private fun checkSpsCap(protectCode: Int, round: Int, spsRetryCount: Int) {
        if (spsRetryCount >= 5) {
            throw UmpException(-11, spsCapMessage(protectCode, round, spsRetryCount))
        }
    }

    /** R(round, code): like S() but keeps the current token when no callback is configured. */
    private suspend fun refreshTokenOrKeep(protectCode: Int, round: Int) {
        if (poTokenCallback != null) {
            refreshToken(protectCode, round, "empty-response")
        }
    }

    /**
     * S(round, code, trigger): the token refresh. bypassCache is true
     * when a token is already held. No callback, an empty result or a
     * failing callback all become -11 with the original's messages.
     */
    private suspend fun refreshToken(protectCode: Int, round: Int, trigger: String) {
        val callback = poTokenCallback
            ?: throw UmpException(-11, noCallbackMessage(protectCode, round))
        val bypassCache = currentPoToken.isNotEmpty()
        try {
            val refreshed = callback.refreshPoToken(bypassCache)
            if (refreshed.isNullOrEmpty()) {
                throw UmpException(-11, "protectCode = $protectCode, refresh poToken empty")
            }
            currentPoToken = refreshed
        } catch (e: UmpException) {
            throw e
        } catch (e: Exception) {
            throw UmpException(-11, "refresh poToken fail: ${e.message}", e)
        }
    }

    /** i(round): protectCode-2 wait - the server backoff is slept at the next round's Z(); only the 500 ms floor is slept here. */
    private suspend fun sleepProtect2Floor(round: Int) {
        if (state.backoffTimeMs <= 0) {
            sleeper.sleep(500L)
        }
    }

    /** Z(round): sleep the server-supplied backoff at the start of every round. */
    private suspend fun sleepBackoff(round: Int) {
        val backoff = state.backoffTimeMs
        if (backoff > 0) sleeper.sleep(backoff.toLong())
    }

    // -- z(): outer transport retry (<= 2 retries) ------------------------

    /** s(i): min(2^(i-1) * 500, 8000) ms - 500, 1000 for the two retries. */
    internal fun backoffForRetry(retry: Int): Long =
        minOf((500L shl (retry - 1)), 8000L)

    private suspend fun postWithTransportRetry(): UmpResponseSummary? {
        var retries = 0
        while (true) {
            try {
                return doPost()
            } catch (e: Exception) {
                if (cancelled) return null
                if (e is UmpException && e.errorCode == -11) throw e // G(e): -11 is never retried here
                if (retries >= 2) throw e
                retries++
                sleeper.sleep(backoffForRetry(retries))
            }
        }
    }

    /** y(): build URL + body, POST, parse the response stream. */
    private suspend fun doPost(): UmpResponseSummary {
        val url = buildRequestUrl()
        val body = buildRequestBody()
        val stream = transport.post(url, headers, body)
        stream.use { return parseResponse(it) }
    }

    /** O(stream): reset, parse parts into the state, snapshot the summary. */
    internal fun parseResponse(stream: InputStream): UmpResponseSummary {
        state.resetForNextResponse()
        UmpStreamReader(stream).readParts { part ->
            // J(j28): the cancel guard inside the parse loop.
            if (cancelled) throw InterruptedIOException("请求被取消（解析时）")
            state.dispatch(part)
        }
        val formats = state.formatsList()
        // A(list): every format's external player time becomes the current player_time_ms.
        for (format in formats) format.playerTimeExternal = playerTimeMs
        return UmpResponseSummary(formats, state.protectCode, state.redirectUrl, state.playbackCookie)
    }

    // -- p() / o(): request construction ---------------------------------

    /** p(): base URL + "&cver=2.20250701.09.00&rn=" + counter++. */
    internal fun buildRequestUrl(): String =
        currentBaseUrl + "&cver=2.20250701.09.00&rn=" + (requestCounter++)

    /** o(): the VideoPlaybackAbrRequest for the next round, encoded. */
    internal fun buildRequestBody(): ByteArray {
        val request = VideoPlaybackAbrRequest(
            client_abr_state = ClientAbrState(
                sticky_resolution = if (stickyResolution > 0) stickyResolution else 360,
                player_time_ms = maxOf(playerTimeMs, 0L),
                visibility = 1,
                playback_rate = 1.0f,
                client_viewport_is_flexible = false,
                enabled_track_types_bitfield =
                    if (videoFormatId != null) EnabledTrackTypes.VIDEO_AND_AUDIO.value
                    else EnabledTrackTypes.AUDIO_ONLY.value,
            ),
            selected_format_ids = state.formatsList().mapNotNull { it.formatId },
            buffered_ranges = state.formatsList().flatMap { it.bufferedRanges() },
            video_playback_ustreamer_config = decodeBase64OrNull(ustreamerConfigBase64),
            selected_audio_format_ids = listOfNotNull(audioFormatId),
            selected_video_format_ids = listOfNotNull(videoFormatId),
            streamer_context = StreamerContext(
                client_info = StreamerContext.ClientInfo(
                    client_name = 1,
                    client_version = "2.20250701.09.00",
                ),
                po_token = if (currentPoToken.isEmpty()) null else decodeBase64OrNull(currentPoToken),
                playback_cookie = state.playbackCookie?.encode(),
                sabr_contexts = state.sabrContextsForRequest(),
                unsent_sabr_contexts = state.unsentSabrContextTypes(),
            ),
            field1000 = emptyList(),
        )
        return request.encode()
    }

    /** ByteString.decodeBase64 equivalent: null on empty/invalid input. */
    private fun decodeBase64OrNull(value: String): ByteArray? {
        if (value.isEmpty()) return null
        return try {
            Base64.getDecoder().decode(value)
        } catch (e: IllegalArgumentException) {
            null
        }
    }

    // -- progress / stall / completion arithmetic (t, u, Y, D, h, T, E) --

    /** Y(): advance player_time_ms to the candidate if it is ahead; returns whether it advanced. */
    internal fun advancePlayerTime(): Boolean {
        val candidate = computeCandidatePlayerTime()
        if (candidate < 0) return false
        if (candidate > playerTimeMs) {
            playerTimeMs = candidate
            return true
        }
        return false
    }

    /**
     * t(): the candidate player_time_ms - the minimum continuously
     * covered end time over all formats; -1 while any format cannot
     * contribute (no formats, no anchor, or a coverage gap).
     */
    internal fun computeCandidatePlayerTime(): Long {
        val formats = state.formatsList()
        if (formats.isEmpty()) return -1L
        var min = Long.MAX_VALUE
        for (format in formats) {
            val ranges = format.consumedRangesSorted()
            var anchor = format.anchorSeq
            if (anchor == 0L && completionMode && ranges.isNotEmpty()) {
                // t(): with completion mode on and no anchor yet, start
                // from the highest range's start sequence (b75.h().c).
                anchor = format.highestConsumedRange()!!.startSeq
            }
            if (anchor == 0L) return -1L
            val covered = walkRanges(ranges, anchor)
            if (covered < 0) return -1L
            min = minOf(min, covered)
        }
        return if (min == Long.MAX_VALUE) -1L else min
    }

    /**
     * u(ranges, anchor): walk the sorted consumed ranges from the
     * anchor. The first range at or past the anchor must cover it; each
     * following range must start no later than prev.endSeq + 1. Returns
     * the covering range's end time, or -1 if the anchor is not covered.
     */
    internal fun walkRanges(ranges: List<ConsumedRange>, anchor: Long): Long {
        var started = false
        var lastEnd = anchor
        var candidate = -1L
        for (range in ranges) {
            if (range.endSeq >= anchor) {
                if (started) {
                    if (range.startSeq > lastEnd + 1) break
                    if (range.endSeq > lastEnd) candidate = range.endTimeMs()
                } else {
                    if (range.startSeq > anchor || range.endSeq < anchor) return -1L
                    candidate = range.endTimeMs()
                    started = true
                }
                lastEnd = range.endSeq
            }
        }
        return if (started) candidate else -1L
    }

    /**
     * D(lastSeqReceived): the stall ladder. Outside completion mode it
     * only attempts progress and never fails (as in the original, where
     * W() has no caller). In completion mode, 3 consecutive rounds
     * without progress are fatal: -14 when the last sequence arrived
     * but coverage is incomplete, -12 otherwise - unless every format
     * already reaches its final segment, which is a successful finish.
     * Returns true when the session finished via the coverage path.
     */
    internal suspend fun checkStall(lastSeqReceived: Boolean): Boolean {
        if (!completionMode) {
            advancePlayerTime()
            return false
        }
        if (advancePlayerTime()) {
            stallRounds = 0
            return false
        }
        stallRounds++
        if (stallRounds < 3) return false
        if (allFormatsAtFinalSegment()) {
            listener?.onFinish()
            return true
        }
        if (lastSeqReceived) {
            throw UmpException(
                -14,
                "last sequence received but consumed ranges do not continuously cover " +
                    "sequenceCount after $stallRounds stall rounds",
            )
        }
        throw UmpException(-12, "连续 $stallRounds 轮无新分片，player_time_ms 停滞在 ${playerTimeMs}ms")
    }

    /** h(): every format's consumed ranges reach its final segment (field4). */
    internal fun allFormatsAtFinalSegment(): Boolean {
        val formats = state.formatsList()
        if (formats.isEmpty()) return false
        for (format in formats) {
            val ranges = format.consumedRangesSorted()
            val startSeq = startSeqForCoverage(ranges)
            val field4 = format.field4
            if (field4 <= 0 || !coversFinal(ranges, field4.toLong(), startSeq)) return false
        }
        return true
    }

    /** T(ranges): 1 while anchoring from scratch; else the first range-with-content's start, at least 1. */
    private fun startSeqForCoverage(ranges: List<ConsumedRange>): Long {
        if (anchorFromScratch) return 1L
        for (range in ranges) {
            if (range.endSeq >= 1) return maxOf(range.startSeq, 1L)
        }
        return 1L
    }

    /** E(ranges, finalSeq, startSeq): some range starts at or before startSeq and ends at or after finalSeq. */
    private fun coversFinal(ranges: List<ConsumedRange>, finalSeq: Long, startSeq: Long): Boolean {
        for (range in ranges) {
            if (range.startSeq <= startSeq && range.endSeq >= finalSeq) return true
        }
        return false
    }

    // -- message formats (j, k, l, m, n in the original) ------------------
    // These reproduce the original's format strings exactly, including
    // the fullwidth commas in j() and k().

    /** j(xi9, round): the -10 empty-response message. */
    internal fun emptyResponseMessage(summary: UmpResponseSummary, round: Int): String =
        "Response empty，protectCode=%d，poTokenLength=%d，waitTime=%dms，retryCount=%d".format(
            summary.protectCode, currentPoToken.length, state.backoffTimeMs, round,
        )

    /** k(xi9, rounds): the -10 message after the round budget is exhausted. */
    internal fun afterRoundsMessage(summary: UmpResponseSummary, rounds: Int): String =
        "executeWithRetry exceed max request rounds=$rounds，protectCode=${summary.protectCode}，" +
            "redirect=${summary.hasRedirect}，activeContexts=${state.activeContextTypes.size}，" +
            "waitTime=${state.backoffTimeMs}ms，poTokenLength=${currentPoToken.length}"

    /** l(code, round): the -11 message when a refresh is required but no callback is configured. */
    internal fun noCallbackMessage(protectCode: Int, round: Int): String =
        "protectCode = $protectCode，requestRound=$round/10，poTokenLength=${currentPoToken.length}"

    /** m(code, rounds, spsRetryCount): the -11 message after the round budget with protect 2/3. */
    internal fun afterRoundsProtectMessage(protectCode: Int, rounds: Int, spsRetryCount: Int): String =
        "protectCode = $protectCode，requestRound=$rounds/10，spsRetryCount=$spsRetryCount/5，" +
            "waitTime=${state.backoffTimeMs}ms，poTokenLength=${currentPoToken.length}"

    /** n(code, round, spsRetryCount): the -11 message when the refresh cap is hit. */
    internal fun spsCapMessage(protectCode: Int, round: Int, spsRetryCount: Int): String =
        "protectCode = $protectCode，spsRetryCount=$spsRetryCount/5，requestRound=$round/10，" +
            "waitTime=${state.backoffTimeMs}ms，poTokenLength=${currentPoToken.length}"
}
