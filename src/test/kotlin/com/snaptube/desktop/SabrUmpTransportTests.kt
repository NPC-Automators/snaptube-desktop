package com.snaptube.desktop

import com.snaptube.desktop.extractor.sabr.ConsumedRange
import com.snaptube.desktop.extractor.sabr.FormatState
import com.snaptube.desktop.extractor.sabr.MediaBlock
import com.snaptube.desktop.extractor.sabr.MediaBlockReader
import com.snaptube.desktop.extractor.sabr.SabrPoTokenCallback
import com.snaptube.desktop.extractor.sabr.SabrSleeper
import com.snaptube.desktop.extractor.sabr.SabrTransport
import com.snaptube.desktop.extractor.sabr.UmpException
import com.snaptube.desktop.extractor.sabr.UmpPart
import com.snaptube.desktop.extractor.sabr.UmpRequestHelper
import com.snaptube.desktop.extractor.sabr.UmpRequestListener
import com.snaptube.desktop.extractor.sabr.UmpSessionCallback
import com.snaptube.desktop.extractor.sabr.UmpSessionState
import com.snaptube.desktop.extractor.sabr.UmpStreamReader
import com.snaptube.desktop.extractor.sabr.wire.FormatId
import com.snaptube.desktop.extractor.sabr.wire.FormatInitializationMetadata
import com.snaptube.desktop.extractor.sabr.wire.MediaHeader
import com.snaptube.desktop.extractor.sabr.wire.NextRequestPolicy
import com.snaptube.desktop.extractor.sabr.wire.PlaybackCookie
import com.snaptube.desktop.extractor.sabr.wire.SabrContextSendingPolicy
import com.snaptube.desktop.extractor.sabr.wire.SabrContextUpdate
import com.snaptube.desktop.extractor.sabr.wire.SabrContextUpdateWritePolicy
import com.snaptube.desktop.extractor.sabr.wire.SabrError
import com.snaptube.desktop.extractor.sabr.wire.SabrRedirect
import com.snaptube.desktop.extractor.sabr.wire.StreamProtectionStatus
import com.snaptube.desktop.extractor.sabr.wire.TimeRange
import com.snaptube.desktop.extractor.sabr.wire.UmpVarint
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream
import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * Wave K4b tests: UMP stream reader (sqb/bqa), session state and
 * dispatch (xrb/b75/go6/ho6/fq1/xi9) and the request-helper ladder
 * (UmpRequestHelper), all against hand-built UMP fixtures. No network,
 * no real sleeping.
 */
class SabrUmpTransportTests {

    // -- fixture helpers --------------------------------------------------

    private fun umpPart(type: Int, payload: ByteArray): ByteArray =
        UmpVarint.encode(type) + UmpVarint.encode(payload.size) + payload

    private fun umpStream(vararg parts: ByteArray): ByteArray {
        val out = ByteArrayOutputStream()
        for (part in parts) out.write(part)
        return out.toByteArray()
    }

    private val formatId = FormatId(itag = 137, last_modified = 123L)

    private fun fimPart(field4: Int = 5, mimeType: String = "video/mp4"): ByteArray =
        umpPart(
            42,
            FormatInitializationMetadata(
                video_id = "vid1",
                format_id = formatId,
                end_time_ms = 60_000,
                field4 = field4,
                mime_type = mimeType,
            ).encode(),
        )

    private fun headerPart(
        headerId: Int = 1,
        seq: Long = 5,
        startMs: Int? = 0,
        durationMs: Int? = 4_000,
        contentLength: Long = 6,
    ): ByteArray = umpPart(
        20,
        MediaHeader(
            header_id = headerId,
            itag = 137,
            format_id = formatId,
            sequence_number = seq,
            start_ms = startMs,
            duration_ms = durationMs,
            content_length = contentLength,
            is_init_seg = false,
        ).encode(),
    )

    private fun dataPart(headerId: Int = 1, data: ByteArray = "hello!".encodeToByteArray()): ByteArray =
        umpPart(21, byteArrayOf(headerId.toByte()) + data)

    private fun endPart(headerId: Int = 1): ByteArray = umpPart(22, byteArrayOf(headerId.toByte()))

    private fun fullResponse(field4: Int = 5, seq: Long = 5): ByteArray =
        umpStream(fimPart(field4), headerPart(seq = seq), dataPart(), endPart())

    /** An InputStream that returns at most [maxChunk] bytes per read. */
    private class ChunkedInputStream(data: ByteArray, private val maxChunk: Int) : InputStream() {
        private val inner = ByteArrayInputStream(data)
        override fun read(): Int = inner.read()
        override fun read(b: ByteArray, off: Int, len: Int): Int =
            inner.read(b, off, minOf(len, maxChunk))
    }

    private class RecordingCallback : UmpSessionCallback {
        val errors = ArrayList<UmpException>()
        val redirects = ArrayList<String>()
        val ready = ArrayList<FormatState>()
        var formatsChanged: List<FormatState>? = null
        override fun onError(e: UmpException) { errors.add(e) }
        override fun onRedirect(url: String) { redirects.add(url) }
        override fun onFormatReady(format: FormatState) { ready.add(format) }
        override fun onFormatsChanged(formats: List<FormatState>) { formatsChanged = formats }
    }

    private fun newState(): Pair<UmpSessionState, RecordingCallback> {
        val callback = RecordingCallback()
        return UmpSessionState(callback) to callback
    }

    private fun dispatchAll(state: UmpSessionState, bytes: ByteArray) {
        UmpStreamReader(ByteArrayInputStream(bytes)).readParts { state.dispatch(it) }
    }

    // -- UmpStreamReader ---------------------------------------------------

    @Test
    fun readerParsesExactPartSequence() {
        val payloadA = FormatInitializationMetadata(video_id = "x").encode()
        val stream = umpStream(
            umpPart(42, payloadA),
            umpPart(21, byteArrayOf(1, 10, 20, 30)),
            umpPart(67, ByteArray(0)),
        )
        val parts = ArrayList<UmpPart>()
        UmpStreamReader(ByteArrayInputStream(stream)).readParts { parts.add(it) }
        assertEquals(3, parts.size)
        assertEquals(UmpPart(42, payloadA), parts[0])
        assertEquals(UmpPart(21, byteArrayOf(1, 10, 20, 30)), parts[1])
        assertEquals(67, parts[2].type)
        assertEquals(0, parts[2].payload.size)
    }

    @Test
    fun readerDropsTruncatedTail() {
        val good = umpPart(42, byteArrayOf(1, 2, 3))
        val truncated = UmpVarint.encode(21) + UmpVarint.encode(100) + ByteArray(10) { it.toByte() }
        val parts = ArrayList<UmpPart>()
        UmpStreamReader(ByteArrayInputStream(good + truncated)).readParts { parts.add(it) }
        assertEquals(listOf(UmpPart(42, byteArrayOf(1, 2, 3))), parts)
    }

    @Test
    fun readerHandlesTinyChunksAndBufferGrowth() {
        val bigPayload = ByteArray(100_000) { (it % 251).toByte() }
        val stream = umpStream(umpPart(21, bigPayload), umpPart(22, byteArrayOf(7)))
        val parts = ArrayList<UmpPart>()
        UmpStreamReader(ChunkedInputStream(stream, 3)).readParts { parts.add(it) }
        assertEquals(2, parts.size)
        assertContentEquals(bigPayload, parts[0].payload)
        assertEquals(UmpPart(22, byteArrayOf(7)), parts[1])
    }

    @Test
    fun readerVarintMatchesWireCodec() {
        for (value in listOf(0, 1, 127, 128, 300, 16_383, 16_384, 2_097_151, 2_097_152, 268_435_455)) {
            val reader = UmpStreamReader(ByteArrayInputStream(UmpVarint.encode(value)))
            assertEquals(value, reader.readVarint(), "varint $value")
        }
        val empty = UmpStreamReader(ByteArrayInputStream(ByteArray(0)))
        assertEquals(-1, empty.readVarint())
    }

    // -- session state / dispatch ------------------------------------------

    @Test
    fun dispatchFullSequencePromotesAndProjects() {
        val (state, callback) = newState()
        dispatchAll(state, fullResponse())
        val format = state.formats.values.single()
        assertEquals(1, callback.ready.size)
        assertSameFormat(format, callback.ready[0])
        assertNotNull(callback.formatsChanged)
        // Consumed range = fq1 of the block.
        assertEquals(
            listOf(ConsumedRange(startTimeMs = 0, durationMs = 4_000, startSeq = 5, endSeq = 5)),
            format.consumedRangesSorted(),
        )
        // BufferedRange projection.
        val ranges = format.bufferedRanges()
        assertEquals(1, ranges.size)
        assertEquals(formatId, ranges[0].format_id)
        assertEquals(0L, ranges[0].start_time_ms)
        assertEquals(4_000L, ranges[0].duration_ms)
        assertEquals(5, ranges[0].start_segment_index)
        assertEquals(5, ranges[0].end_segment_index)
        assertEquals(TimeRange(start = 0, duration = 4_000, timescale = 1000), ranges[0].time_range)
        // The block stays pending after promotion (original semantics) and is the last sequence.
        assertTrue(format.hasLastSequence())
        assertEquals(5L, format.anchorSeq)
        assertEquals("hello!", format.pendingBlock(1)!!.bytes().decodeToString())
    }

    private fun assertSameFormat(expected: FormatState, actual: FormatState) {
        assertTrue(expected === actual)
    }

    @Test
    fun dispatchDuplicateSeqHeaderDropped() {
        val (state, _) = newState()
        dispatchAll(state, umpStream(fimPart(), headerPart(headerId = 1, seq = 5), headerPart(headerId = 2, seq = 5)))
        val format = state.formats.values.single()
        assertEquals(1, format.pendingSorted().size)
        assertNotNull(format.pendingBlock(1))
        assertNull(format.pendingBlock(2))
    }

    @Test
    fun dispatchDataForUnknownHeaderDropped() {
        val (state, _) = newState()
        dispatchAll(state, umpStream(fimPart(), dataPart(headerId = 99)))
        val format = state.formats.values.single()
        assertTrue(format.pendingSorted().isEmpty())
        assertTrue(format.consumedRangesSorted().isEmpty())
    }

    @Test
    fun dispatchSabrErrorThrowsAndNotifies() {
        val (state, callback) = newState()
        val part = UmpPart(44, SabrError(type = "sabr_error_type", code = 7).encode())
        val thrown = assertFailsWith<UmpException> { state.dispatch(part) }
        assertEquals(-1, thrown.errorCode)
        assertEquals("[7] sabr_error_type", thrown.message)
        assertEquals(1, callback.errors.size)
        assertEquals(-1, callback.errors[0].errorCode)
    }

    @Test
    fun dispatchRedirectStoredAndEmptyRejected() {
        val (state, callback) = newState()
        state.dispatch(UmpPart(43, SabrRedirect(url = "https://example.test/next").encode()))
        assertEquals("https://example.test/next", state.redirectUrl)
        assertEquals(listOf("https://example.test/next"), callback.redirects)
        val thrown = assertFailsWith<UmpException> {
            state.dispatch(UmpPart(43, SabrRedirect(url = "").encode()))
        }
        assertEquals(-2, thrown.errorCode)
        assertEquals("redirect url is empty", thrown.message)
    }

    @Test
    fun dispatchPolicyStoresCookieAndBackoffKeepsPreviousWhenNull() {
        val (state, _) = newState()
        state.dispatch(
            UmpPart(
                35,
                NextRequestPolicy(backoff_time_ms = 250, playback_cookie = PlaybackCookie(field1 = 7)).encode(),
            ),
        )
        assertEquals(250, state.backoffTimeMs)
        assertEquals(7, state.playbackCookie?.field1)
        state.dispatch(
            UmpPart(35, NextRequestPolicy(playback_cookie = PlaybackCookie(field1 = 8)).encode()),
        )
        assertEquals(250, state.backoffTimeMs) // unchanged: new policy carried no backoff
        assertEquals(8, state.playbackCookie?.field1) // cookie replaced wholesale
    }

    @Test
    fun dispatchProtectionStatusSetsProtectCode() {
        val (state, _) = newState()
        assertEquals(-1, state.protectCode)
        state.dispatch(UmpPart(58, StreamProtectionStatus(status = 3).encode()))
        assertEquals(3, state.protectCode)
    }

    @Test
    fun dispatchContextLifecycleAndProjections() {
        val (state, _) = newState()
        val valueA = byteArrayOf(1, 2, 3)
        state.dispatch(
            UmpPart(
                57,
                SabrContextUpdate(
                    type = 3,
                    value = valueA,
                    send_by_default = true,
                    write_policy = SabrContextUpdateWritePolicy.SABR_CONTEXT_WRITE_POLICY_OVERWRITE,
                ).encode(),
            ),
        )
        assertEquals(1, state.sabrContextsForRequest().size)
        assertEquals(3, state.sabrContextsForRequest()[0].type)
        assertContentEquals(valueA, state.sabrContextsForRequest()[0].value)
        assertTrue(state.unsentSabrContextTypes().isEmpty())

        // KEEP_EXISTING must not overwrite.
        state.dispatch(
            UmpPart(
                57,
                SabrContextUpdate(
                    type = 3,
                    value = byteArrayOf(9),
                    send_by_default = true,
                    write_policy = SabrContextUpdateWritePolicy.SABR_CONTEXT_WRITE_POLICY_KEEP_EXISTING,
                ).encode(),
            ),
        )
        assertContentEquals(valueA, state.contexts[3]?.value)

        // A non-default context is unsent until a sending policy starts it.
        state.dispatch(
            UmpPart(
                57,
                SabrContextUpdate(
                    type = 4,
                    value = byteArrayOf(5),
                    send_by_default = false,
                    write_policy = SabrContextUpdateWritePolicy.SABR_CONTEXT_WRITE_POLICY_OVERWRITE,
                ).encode(),
            ),
        )
        assertEquals(listOf(4), state.unsentSabrContextTypes())
        state.dispatch(
            UmpPart(59, SabrContextSendingPolicy(start_policy = listOf(4), stop_policy = listOf(3)).encode()),
        )
        assertEquals(setOf(4), state.activeContextTypes)
        assertEquals(listOf(3), state.unsentSabrContextTypes())
        // Discard removes the stored context itself.
        state.dispatch(UmpPart(59, SabrContextSendingPolicy(discard_policy = listOf(4)).encode()))
        assertFalse(state.contexts.containsKey(4))
    }

    @Test
    fun dispatchUnknownPartIgnored() {
        val (state, callback) = newState()
        state.dispatch(UmpPart(999, byteArrayOf(1, 2, 3)))
        assertTrue(state.formats.isEmpty())
        assertTrue(callback.errors.isEmpty())
    }

    @Test
    fun resetSemanticsPendingClearedConsumedSurviveFullResetClearsMore() {
        val (state, _) = newState()
        dispatchAll(state, fullResponse())
        state.dispatch(
            UmpPart(
                57,
                SabrContextUpdate(
                    type = 3,
                    value = byteArrayOf(1),
                    send_by_default = true,
                    write_policy = SabrContextUpdateWritePolicy.SABR_CONTEXT_WRITE_POLICY_OVERWRITE,
                ).encode(),
            ),
        )
        state.resetForNextResponse()
        val format = state.formats.values.single()
        assertTrue(format.pendingSorted().isEmpty())
        assertEquals(1, format.consumedRangesSorted().size) // consumed survives
        assertEquals(1, state.contexts.size) // contexts survive
        assertEquals(-1, state.protectCode)
        assertNull(state.redirectUrl)
        assertTrue(state.pendingHeader.isEmpty())

        state.fullReset()
        assertTrue(format.consumedRangesSorted().isEmpty())
        assertTrue(state.contexts.isEmpty())
        assertTrue(state.activeContextTypes.isEmpty())
    }

    @Test
    fun bufferedRangeClampsHugeSequenceToIntMax() {
        val (state, _) = newState()
        val bigSeq = 3_000_000_000L
        dispatchAll(
            state,
            umpStream(fimPart(field4 = 5), headerPart(seq = bigSeq), dataPart(), endPart()),
        )
        val range = state.formats.values.single().bufferedRanges().single()
        assertEquals(Int.MAX_VALUE, range.start_segment_index)
        assertEquals(Int.MAX_VALUE, range.end_segment_index)
    }

    @Test
    fun mediaHeaderTimeRangeDerivation() {
        val (state, _) = newState()
        // No start_ms/duration_ms: derived from time_range with integer division first.
        val header = MediaHeader(
            header_id = 1,
            itag = 137,
            format_id = formatId,
            sequence_number = 5,
            content_length = 6,
            time_range = TimeRange(start = 15_999, duration = 8_001, timescale = 1000),
        )
        dispatchAll(state, umpStream(fimPart(), umpPart(20, header.encode())))
        val block = state.formats.values.single().pendingBlock(1)!!
        assertEquals(15_000, block.startMs) // (15999 / 1000) * 1000
        assertEquals(8_000L, block.durationMs)
    }

    // -- MediaBlockReader (ho6) ---------------------------------------------

    @Test
    fun mediaBlockReaderHonoursContentLengthAndCrossesChunks() {
        val block = MediaBlock(
            headerId = 1, itag = 137, formatId = formatId, startMs = 0, durationMs = 4_000,
            sequenceNumber = 5, startDataRange = 0, contentLength = 10, isInitSeg = false,
            timeRange = null,
        )
        block.append("abc".encodeToByteArray())
        block.append("def".encodeToByteArray())
        val reader = MediaBlockReader(block)
        assertEquals(10L, reader.remaining()) // header-authoritative, not the buffered 6
        val dst = ByteArray(4)
        assertEquals(4, reader.read(dst, 0, 4))
        assertEquals("abcd", dst.decodeToString())
        assertEquals(6L, reader.remaining())
        assertEquals(2, reader.read(dst, 0, 4))
        assertEquals("ef", dst.copyOfRange(0, 2).decodeToString())
        assertEquals(-1, reader.read(dst, 0, 4)) // buffered bytes exhausted
        assertEquals(-1, reader.read(dst, 0, 0))
    }

    @Test
    fun mediaBlockReaderSkip() {
        val block = MediaBlock(
            headerId = 1, itag = 137, formatId = formatId, startMs = 0, durationMs = 4_000,
            sequenceNumber = 5, startDataRange = 0, contentLength = 10, isInitSeg = false,
            timeRange = null,
        )
        block.append("abc".encodeToByteArray())
        block.append("def".encodeToByteArray())
        val reader = MediaBlockReader(block)
        assertEquals(4L, reader.skip(4))
        assertEquals(6L, reader.remaining())
        assertEquals(2L, reader.skip(100)) // only buffered bytes can be skipped
        assertEquals(0L, reader.skip(0))
    }

    // -- UmpRequestHelper ----------------------------------------------------

    private class FakeTransport : SabrTransport {
        val urls = ArrayList<String>()
        val bodies = ArrayList<ByteArray>()
        val handlers = ArrayDeque<() -> InputStream>()
        override suspend fun post(url: String, headers: Map<String, String>, body: ByteArray): InputStream {
            urls.add(url)
            bodies.add(body)
            return handlers.removeFirst().invoke()
        }
    }

    private class FakeSleeper : SabrSleeper {
        val sleeps = ArrayList<Long>()
        override suspend fun sleep(ms: Long) { sleeps.add(ms) }
    }

    private class FakeTokenCallback(var result: String?) : SabrPoTokenCallback {
        val bypassFlags = ArrayList<Boolean>()
        override suspend fun refreshPoToken(bypassCache: Boolean): String? {
            bypassFlags.add(bypassCache)
            return result
        }
    }

    private class RecordingListener : UmpRequestListener {
        val ready = ArrayList<FormatState>()
        val errors = ArrayList<Exception>()
        var finished = false
        override fun onFormatReady(state: FormatState) { ready.add(state) }
        override fun onError(e: Exception) { errors.add(e) }
        override fun onFinish() { finished = true }
    }

    /** assertFailsWith cannot wrap a suspend call; this is the suspend-aware equivalent. */
    private suspend fun assertUmpFails(block: suspend () -> Unit): UmpException {
        try {
            block()
        } catch (e: UmpException) {
            return e
        }
        throw AssertionError("Expected UmpException but the block completed normally")
    }

    private fun newHelper(
        transport: SabrTransport,
        sleeper: FakeSleeper = FakeSleeper(),
        tokenCallback: SabrPoTokenCallback? = null,
        initialPoToken: String = "",
    ): UmpRequestHelper {
        val helper = UmpRequestHelper(
            baseUrl = "https://example.test/ump?x=1",
            ustreamerConfigBase64 = "AQID", // bytes 01 02 03
            videoFormatId = formatId,
            audioFormatId = null,
            videoId = "vid1",
            transport = transport,
            poTokenCallback = tokenCallback,
            sleeper = sleeper,
            initialPoToken = initialPoToken,
        )
        helper.setStartTimeMs(0)
        return helper
    }

    @Test
    fun helperHappyPathFinishesAndForwardsFormatReady() = runTest {
        val transport = FakeTransport()
        transport.handlers.add { ByteArrayInputStream(fullResponse()) }
        val listener = RecordingListener()
        val helper = newHelper(transport)
        helper.listener = listener
        helper.run()
        assertTrue(listener.finished)
        assertEquals(1, listener.ready.size)
        assertTrue(listener.errors.isEmpty())
        assertEquals(1, transport.urls.size)
        assertTrue(transport.urls[0].startsWith("https://example.test/ump?x=1&cver=2.20250701.09.00&rn=1"))
        // The request body decodes as a VideoPlaybackAbrRequest carrying the config bytes.
        val request = com.snaptube.desktop.extractor.sabr.wire.VideoPlaybackAbrRequest
            .decode(transport.bodies[0])
        assertContentEquals(byteArrayOf(1, 2, 3), request.video_playback_ustreamer_config)
        assertEquals(720, request.client_abr_state?.sticky_resolution)
        assertEquals(listOf(formatId), request.selected_video_format_ids)
    }

    @Test
    fun helperEmptyProtect3RefreshesTokenAndRetries() = runTest {
        val transport = FakeTransport()
        transport.handlers.add { ByteArrayInputStream(umpStream(umpPart(58, StreamProtectionStatus(status = 3).encode()))) }
        transport.handlers.add { ByteArrayInputStream(fullResponse()) }
        val tokens = FakeTokenCallback("bmV3VG9rZW4") // "newToken" base64
        val listener = RecordingListener()
        val helper = newHelper(transport, tokenCallback = tokens, initialPoToken = "dG9r")
        helper.listener = listener
        helper.run()
        assertTrue(listener.finished)
        assertEquals(listOf(true), tokens.bypassFlags) // bypassCache: a token was already held
        assertEquals(2, transport.urls.size)
    }

    @Test
    fun helperEmptyProtect0ThrowsMinus10WithFormattedMessage() = runTest {
        val transport = FakeTransport()
        transport.handlers.add { ByteArrayInputStream(umpStream(umpPart(58, StreamProtectionStatus(status = 0).encode()))) }
        val listener = RecordingListener()
        val helper = newHelper(transport)
        helper.listener = listener
        val thrown = assertUmpFails { helper.run() }
        assertEquals(-10, thrown.errorCode)
        assertEquals(
            "Response empty，protectCode=0，poTokenLength=0，waitTime=0ms，retryCount=1",
            thrown.message,
        )
        assertEquals(1, listener.errors.size)
        assertTrue(listener.errors[0] === thrown)
    }

    @Test
    fun helperRefreshReturningEmptyThrowsMinus11() = runTest {
        val transport = FakeTransport()
        transport.handlers.add { ByteArrayInputStream(umpStream(umpPart(58, StreamProtectionStatus(status = 3).encode()))) }
        val helper = newHelper(transport, tokenCallback = FakeTokenCallback(""))
        val thrown = assertUmpFails { helper.run() }
        assertEquals(-11, thrown.errorCode)
        assertEquals("protectCode = 3, refresh poToken empty", thrown.message)
    }

    @Test
    fun helperRedirectBecomesNextRoundUrl() = runTest {
        val transport = FakeTransport()
        transport.handlers.add {
            ByteArrayInputStream(umpStream(umpPart(43, SabrRedirect(url = "https://example.test/redirect?y=2").encode())))
        }
        transport.handlers.add { ByteArrayInputStream(fullResponse()) }
        val listener = RecordingListener()
        val helper = newHelper(transport)
        helper.listener = listener
        helper.run()
        assertTrue(listener.finished)
        assertEquals(2, transport.urls.size)
        assertTrue(transport.urls[1].startsWith("https://example.test/redirect?y=2&cver=2.20250701.09.00&rn="))
    }

    @Test
    fun helperTransportRetryBackoff500Then1000() = runTest {
        val transport = FakeTransport()
        transport.handlers.add { throw IOException("boom-1") }
        transport.handlers.add { throw IOException("boom-2") }
        transport.handlers.add { ByteArrayInputStream(fullResponse()) }
        val sleeper = FakeSleeper()
        val helper = newHelper(transport, sleeper = sleeper)
        helper.listener = RecordingListener()
        helper.run()
        assertEquals(listOf(500L, 1000L), sleeper.sleeps)
        assertEquals(3, transport.urls.size)
    }

    @Test
    fun helperStallThrowsMinus12InCompletionMode() = runTest {
        val transport = FakeTransport()
        val stallResponse = umpStream(
            fimPart(field4 = 9),
            headerPart(seq = 1, contentLength = 3),
            dataPart(data = "abc".encodeToByteArray()),
            endPart(),
        )
        repeat(6) { transport.handlers.add { ByteArrayInputStream(stallResponse) } }
        val helper = newHelper(transport)
        helper.setCompletionMode(true)
        helper.listener = RecordingListener()
        val thrown = assertUmpFails { helper.run() }
        assertEquals(-12, thrown.errorCode)
        assertEquals("连续 3 轮无新分片，player_time_ms 停滞在 4000ms", thrown.message)
    }

    @Test
    fun helperCancelBeforeRunThrowsMinus7() = runTest {
        val transport = FakeTransport()
        val listener = RecordingListener()
        val helper = newHelper(transport)
        helper.listener = listener
        helper.cancel()
        val thrown = assertUmpFails { helper.run() }
        assertEquals(-7, thrown.errorCode)
        assertEquals(1, listener.errors.size)
        assertTrue(transport.urls.isEmpty())
    }
}
