package com.snaptube.desktop

import com.snaptube.desktop.extractor.YouTubeClientConfig
import com.snaptube.desktop.extractor.YouTubeStreamingParser
import com.snaptube.desktop.extractor.sabr.KtorSabrTransport
import com.snaptube.desktop.extractor.sabr.SabrDescriptor
import com.snaptube.desktop.extractor.sabr.SabrPlaybackDataSource
import com.snaptube.desktop.extractor.sabr.SabrPlaybackTerminalException
import com.snaptube.desktop.extractor.sabr.SabrPoTokenCallback
import com.snaptube.desktop.extractor.sabr.SabrTransport
import com.snaptube.desktop.extractor.sabr.SabrUrl
import com.snaptube.desktop.extractor.sabr.UmpException
import com.snaptube.desktop.extractor.sabr.toSabrTerminalException
import com.snaptube.desktop.extractor.sabr.wire.FormatId
import com.snaptube.desktop.extractor.sabr.wire.FormatInitializationMetadata
import com.snaptube.desktop.extractor.sabr.wire.MediaHeader
import com.snaptube.desktop.extractor.sabr.wire.SabrError
import com.snaptube.desktop.extractor.sabr.wire.StreamProtectionStatus
import com.snaptube.desktop.extractor.sabr.wire.StreamType
import com.snaptube.desktop.extractor.sabr.wire.UmpVarint
import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpMethod
import io.ktor.http.content.OutgoingContent
import io.ktor.http.headersOf
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream
import java.nio.file.Files
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * Wave K4c tests: the SABR descriptor (vi9/esb), the playback data
 * source against scripted fake transports, the Ktor transport against
 * MockEngine, and the format strategy at parser level. No network, no
 * real SABR server - everything is fixture/fake-transport proven.
 */
class SabrPlaybackIntegrationTests {

    // -- descriptor fixtures ----------------------------------------------

    private val fullDescriptor = SabrDescriptor(
        itag = "137",
        lastModified = "12345",
        playConfig = "AQID",
        videoId = "vid1",
        averageBitrate = "2500000",
        contentLength = "1000",
        xtags = "vxt",
        audioItag = "140",
        audioLastModified = "678",
        audioXtags = "axt",
    )

    private fun sabrUrlFor(descriptor: SabrDescriptor, pot: String? = null): String {
        val base = SabrUrl.buildSabrUrl("https://example.test/videoplayback?expire=1&itag=0", descriptor)
        return if (pot != null) "$base&pot=$pot" else base
    }

    // -- SabrDescriptor / SabrUrl ------------------------------------------

    @Test
    fun descriptorJsonRoundTripAllFields() {
        val parsed = SabrDescriptor.parse(fullDescriptor.toJson())
        assertEquals(fullDescriptor, parsed)
        val json = fullDescriptor.toJson()
        assertTrue(json.contains("\"itag\":\"137\""))
        assertTrue(json.contains("\"lastModified\":\"12345\""))
        assertTrue(json.contains("\"playConfig\":\"AQID\""))
        assertTrue(json.contains("\"audioItag\":\"140\""))
    }

    @Test
    fun descriptorParseMissingRequiredReturnsNull() {
        assertNull(SabrDescriptor.parse(null))
        assertNull(SabrDescriptor.parse("not json"))
        assertNull(SabrDescriptor.parse("""{"itag":"137"}"""))
        assertNull(SabrDescriptor.parse("""{"itag":"137","lastModified":"1"}"""))
        assertNull(SabrDescriptor.parse("""{"lastModified":"1","playConfig":"x"}"""))
    }

    @Test
    fun descriptorParseEmptyAudioTripleNormalisesToNull() {
        // vi9.b: optString yields "" for missing keys; the audio triple
        // passes through the empty-to-null normaliser, the other
        // optionals keep the "" (JSONObject.optString semantics).
        val parsed = SabrDescriptor.parse(
            """{"itag":"140","lastModified":"222","playConfig":"AQID","audioItag":"","audioLastModified":"","audioXtags":""}"""
        )
        assertNotNull(parsed)
        assertNull(parsed.audioItag)
        assertNull(parsed.audioLastModified)
        assertNull(parsed.audioXtags)
        assertEquals("", parsed.videoId)
        assertEquals("", parsed.xtags)
    }

    @Test
    fun descriptorSerialiseOmitsNullOptionals() {
        val minimal = SabrDescriptor(itag = "140", lastModified = "222", playConfig = "AQID")
        val json = minimal.toJson()
        assertTrue(!json.contains("audioItag"))
        assertTrue(!json.contains("videoId"))
        assertEquals(minimal, SabrDescriptor.parse(json)?.copy(videoId = null, averageBitrate = null, contentLength = null, xtags = null))
    }

    @Test
    fun sabrUrlAccessorsAndBaseUrlStripping() {
        val url = sabrUrlFor(fullDescriptor, pot = "TOKEN123")
        val sabrUrl = SabrUrl(url)
        assertEquals(137, sabrUrl.itag())
        assertEquals(12345L, sabrUrl.lastModified())
        assertEquals("AQID", sabrUrl.playConfig())
        assertEquals("vid1", sabrUrl.videoId())
        assertEquals("vxt", sabrUrl.xtags())
        assertEquals(FormatId(itag = 140, last_modified = 678L, xtags = "axt"), sabrUrl.audioFormatId())
        assertEquals("TOKEN123", sabrUrl.poToken())
        // __sabr and pot are stripped; every other parameter is kept verbatim.
        assertEquals("https://example.test/videoplayback?expire=1&itag=0", sabrUrl.baseUrl())
        assertEquals(listOf(StreamType.VIDEO, StreamType.AUDIO), sabrUrl.streamTypes())
        assertTrue(SabrUrl.isSabrUrl(url))
    }

    @Test
    fun sabrUrlAudioStreamTypesAndMissingAudioTriple() {
        val audioDescriptor = SabrDescriptor(itag = "140", lastModified = "222", playConfig = "AQID")
        val sabrUrl = SabrUrl(sabrUrlFor(audioDescriptor))
        assertEquals(listOf(StreamType.AUDIO), sabrUrl.streamTypes())
        assertNull(sabrUrl.audioFormatId())
        assertNull(sabrUrl.poToken())
    }

    @Test
    fun sabrUrlBadDescriptorThrowsOriginalMessage() {
        val failure = assertFailsWith<IllegalArgumentException> {
            SabrUrl("https://example.test/videoplayback?__sabr=%7Bbad")
        }
        assertTrue(failure.message!!.startsWith("parse SabrParams fail, "))
        assertFailsWith<IllegalArgumentException> {
            SabrUrl("https://example.test/videoplayback?x=1")
        }
    }

    // -- UMP fixtures --------------------------------------------------------

    private fun umpPart(type: Int, payload: ByteArray): ByteArray =
        UmpVarint.encode(type) + UmpVarint.encode(payload.size) + payload

    private fun umpStream(vararg parts: ByteArray): ByteArray {
        val out = ByteArrayOutputStream()
        for (part in parts) out.write(part)
        return out.toByteArray()
    }

    private val videoFormatId = FormatId(itag = 137, last_modified = 12345L)
    private val audioFormatId = FormatId(itag = 140, last_modified = 222L)

    private fun fimPart(formatId: FormatId, field4: Int, mimeType: String): ByteArray =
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
        formatId: FormatId,
        headerId: Int,
        seq: Long,
        contentLength: Long,
        startDataRange: Long = 0,
    ): ByteArray = umpPart(
        20,
        MediaHeader(
            header_id = headerId,
            itag = formatId.itag,
            format_id = formatId,
            sequence_number = seq,
            start_ms = 0,
            duration_ms = 4_000,
            start_data_range = startDataRange,
            content_length = contentLength,
            is_init_seg = false,
        ).encode(),
    )

    private fun dataPart(headerId: Int, data: ByteArray): ByteArray =
        umpPart(21, byteArrayOf(headerId.toByte()) + data)

    private fun endPart(headerId: Int): ByteArray = umpPart(22, byteArrayOf(headerId.toByte()))

    /** FIM(field4 = last seq) + two blocks "hello " (seq 1) and "world" (seq 2). */
    private fun twoBlockResponse(): ByteArray = umpStream(
        fimPart(videoFormatId, field4 = 2, mimeType = "video/mp4"),
        headerPart(videoFormatId, headerId = 1, seq = 1, contentLength = 6),
        dataPart(1, "hello ".encodeToByteArray()),
        endPart(1),
        headerPart(videoFormatId, headerId = 2, seq = 2, contentLength = 5),
        dataPart(2, "world".encodeToByteArray()),
        endPart(2),
    )

    private class ScriptTransport : SabrTransport {
        val handlers = ArrayDeque<() -> InputStream>()
        val urls = ArrayList<String>()
        override suspend fun post(url: String, headers: Map<String, String>, body: ByteArray): InputStream {
            urls.add(url)
            return handlers.removeFirst().invoke()
        }
    }

    private class FixedTokenCallback(private val result: String?) : SabrPoTokenCallback {
        override suspend fun refreshPoToken(bypassCache: Boolean): String? = result
    }

    private fun newScope(): CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    private fun videoDescriptor() = SabrDescriptor(
        itag = "137", lastModified = "12345", playConfig = "AQID", videoId = "vid1",
    )

    private fun audioDescriptor() = SabrDescriptor(
        itag = "140", lastModified = "222", playConfig = "AQID", videoId = "vid1",
    )

    // -- data source end-to-end ----------------------------------------------

    @Test
    fun dataSourceVideoOpenReadAndPositions() = runBlocking {
        val transport = ScriptTransport()
        transport.handlers.add { ByteArrayInputStream(twoBlockResponse()) }
        val scope = newScope()
        try {
            val dataSource = SabrPlaybackDataSource(transport, scope = scope)
            val info = dataSource.open(sabrUrlFor(videoDescriptor()))
            assertEquals(2, info.streamInfos.size)
            assertEquals("video", info.streamInfos[0].streamId)
            assertEquals(StreamType.VIDEO, info.streamInfos[0].streamType)
            assertEquals("audio", info.streamInfos[1].streamId)
            assertEquals(StreamType.AUDIO, info.streamInfos[1].streamType)
            assertEquals(0L, info.contentLength)
            assertEquals(0L, dataSource.getContentLength())

            val buffer = ByteArray(4)
            assertEquals(4, dataSource.read(buffer, 0, 4))
            assertContentEquals("hell".encodeToByteArray(), buffer)
            assertEquals(4L, dataSource.getPosition())
            assertEquals(2, dataSource.read(buffer, 0, 4))
            assertContentEquals("o ".encodeToByteArray(), buffer.copyOf(2))
            assertEquals(6L, dataSource.getPosition())
            assertEquals(4, dataSource.read(buffer, 0, 4))
            assertContentEquals("worl".encodeToByteArray(), buffer)
            assertEquals(4L, dataSource.getPosition())
            assertEquals(1, dataSource.read(buffer, 0, 4))
            assertEquals('d'.code.toByte(), buffer[0])
            assertEquals(-1, dataSource.read(buffer, 0, 4))
            assertEquals(0, dataSource.read(buffer, 0, 0))
            // The helper posted exactly once, to the descriptor's base
            // URL (+ cver/rn). Asserted after the reads: the session
            // runs asynchronously (scope.launch in open()), so the URL
            // list is only settled once the stream is consumed.
            assertTrue(transport.urls.single().startsWith("https://example.test/videoplayback?expire=1&itag=0&cver="))
            dataSource.close()
            assertEquals(-1, dataSource.read(buffer, 0, 4))
        } finally {
            scope.cancel()
        }
    }

    @Test
    fun dataSourceAudioOpenHasAudioOnlyStreamInfo() = runBlocking {
        val transport = ScriptTransport()
        transport.handlers.add {
            ByteArrayInputStream(
                umpStream(
                    fimPart(audioFormatId, field4 = 1, mimeType = "audio/mp4"),
                    headerPart(audioFormatId, headerId = 1, seq = 1, contentLength = 3),
                    dataPart(1, "abc".encodeToByteArray()),
                    endPart(1),
                )
            )
        }
        val scope = newScope()
        try {
            val dataSource = SabrPlaybackDataSource(transport, scope = scope)
            val info = dataSource.open(sabrUrlFor(audioDescriptor()))
            assertEquals(1, info.streamInfos.size)
            assertEquals("audio", info.streamInfos[0].streamId)
            assertEquals(StreamType.AUDIO, info.streamInfos[0].streamType)
            val buffer = ByteArray(8)
            assertEquals(3, dataSource.read(buffer, 0, 8))
            assertContentEquals("abc".encodeToByteArray(), buffer.copyOf(3))
            assertEquals(-1, dataSource.read(buffer, 0, 8))
        } finally {
            scope.cancel()
        }
    }

    @Test
    fun dataSourceDownloadToWritesExactBytes() = runBlocking {
        val transport = ScriptTransport()
        transport.handlers.add { ByteArrayInputStream(twoBlockResponse()) }
        val scope = newScope()
        try {
            val dataSource = SabrPlaybackDataSource(transport, scope = scope)
            dataSource.open(sabrUrlFor(videoDescriptor()))
            val file = Files.createTempFile("sabr-k4c", ".bin").toFile()
            try {
                val progress = ArrayList<Long>()
                dataSource.downloadTo(file) { progress.add(it) }
                assertContentEquals("hello world".encodeToByteArray(), file.readBytes())
                assertEquals(11L, progress.last())
            } finally {
                file.delete()
            }
        } finally {
            scope.cancel()
        }
    }

    @Test
    fun dataSourceDeduplicatesResentSequencesAcrossRounds() = runBlocking {
        val transport = ScriptTransport()
        // Round 1: only seq 1 (field4 = 2, so the session continues).
        transport.handlers.add {
            ByteArrayInputStream(
                umpStream(
                    fimPart(videoFormatId, field4 = 2, mimeType = "video/mp4"),
                    headerPart(videoFormatId, headerId = 1, seq = 1, contentLength = 6),
                    dataPart(1, "hello ".encodeToByteArray()),
                    endPart(1),
                )
            )
        }
        // Round 2: seq 1 resent, then seq 2 - the seen set must drop the resend.
        transport.handlers.add {
            ByteArrayInputStream(
                umpStream(
                    headerPart(videoFormatId, headerId = 1, seq = 1, contentLength = 6),
                    dataPart(1, "hello ".encodeToByteArray()),
                    endPart(1),
                    headerPart(videoFormatId, headerId = 2, seq = 2, contentLength = 5),
                    dataPart(2, "world".encodeToByteArray()),
                    endPart(2),
                )
            )
        }
        val scope = newScope()
        try {
            val dataSource = SabrPlaybackDataSource(transport, scope = scope)
            dataSource.open(sabrUrlFor(videoDescriptor()))
            val file = Files.createTempFile("sabr-k4c-dedup", ".bin").toFile()
            try {
                dataSource.downloadTo(file)
                assertContentEquals("hello world".encodeToByteArray(), file.readBytes())
                assertEquals(2, transport.urls.size)
            } finally {
                file.delete()
            }
        } finally {
            scope.cancel()
        }
    }

    @Test
    fun dataSourceUnsupportedItagThrowsOriginalMessage() = runBlocking {
        val transport = ScriptTransport()
        val scope = newScope()
        try {
            val dataSource = SabrPlaybackDataSource(transport, scope = scope)
            val failure = try {
                dataSource.open(sabrUrlFor(SabrDescriptor(itag = "99999", lastModified = "1", playConfig = "AQID")))
                null
            } catch (e: IllegalArgumentException) {
                e
            }
            assertNotNull(failure)
            assertEquals("unSupported 99999", failure.message)
        } finally {
            scope.cancel()
        }
    }

    // -- data source errors ----------------------------------------------------

    @Test
    fun dataSourceSabrErrorPartBecomesTerminalException() = runBlocking {
        val transport = ScriptTransport()
        // The helper's outer transport retry consumes the error response 3 times.
        repeat(3) {
            transport.handlers.add {
                ByteArrayInputStream(umpStream(umpPart(44, SabrError(type = "sabr_error_type", code = 7).encode())))
            }
        }
        val scope = newScope()
        try {
            val dataSource = SabrPlaybackDataSource(transport, scope = scope)
            dataSource.open(sabrUrlFor(videoDescriptor()))
            val failure = assertFailsWith<SabrPlaybackTerminalException> {
                dataSource.read(ByteArray(4), 0, 4)
            }
            assertEquals("-1", failure.errorCode)
            assertEquals("[7] sabr_error_type", failure.message)
            assertEquals("-1", failure.errorInfo?.originalErrorCode)
        } finally {
            scope.cancel()
        }
    }

    @Test
    fun dataSourceProtectLadderParsesErrorInfoFields() = runBlocking {
        val transport = ScriptTransport()
        // Six empty protect-3 responses with a working token callback run
        // the helper into its -11 SPS cap, whose message carries all three
        // diagnostics the terminal conversion extracts.
        repeat(6) {
            transport.handlers.add {
                ByteArrayInputStream(umpStream(umpPart(58, StreamProtectionStatus(status = 3).encode())))
            }
        }
        val scope = newScope()
        try {
            val dataSource = SabrPlaybackDataSource(
                transport,
                poTokenCallback = FixedTokenCallback("dG9rZW4"),
                scope = scope,
            )
            dataSource.open(sabrUrlFor(videoDescriptor()))
            val failure = assertFailsWith<SabrPlaybackTerminalException> {
                dataSource.read(ByteArray(4), 0, 4)
            }
            assertEquals("-11", failure.errorCode)
            val info = assertNotNull(failure.errorInfo)
            assertEquals("-11", info.originalErrorCode)
            assertEquals(1, info.requestRound)
            assertEquals(3, info.protectCode)
            assertEquals(0L, info.waitTimeMs)
        } finally {
            scope.cancel()
        }
    }

    @Test
    fun terminalConversionExtractsDiagnosticsDirectly() {
        val converted = UmpException(
            -10,
            "Response empty，protectCode=3，poTokenLength=0，waitTime=250ms，retryCount=1",
        ).toSabrTerminalException()
        assertEquals("-10", converted.errorCode)
        assertEquals(3, converted.errorInfo?.protectCode)
        assertEquals(250L, converted.errorInfo?.waitTimeMs)
        assertNull(converted.errorInfo?.requestRound)

        val converted11 = UmpException(
            -11,
            "protectCode = 2，requestRound=4/10，spsRetryCount=5/5，waitTime=500ms，poTokenLength=3",
        ).toSabrTerminalException()
        assertEquals(4, converted11.errorInfo?.requestRound)
        assertEquals(2, converted11.errorInfo?.protectCode)
        assertEquals(500L, converted11.errorInfo?.waitTimeMs)
    }

    // -- data source seek / timeout ---------------------------------------------

    @Test
    fun dataSourceSeekInsideBlockStartsAtOffset() = runBlocking {
        val transport = ScriptTransport()
        transport.handlers.add {
            ByteArrayInputStream(
                umpStream(
                    fimPart(videoFormatId, field4 = 1, mimeType = "video/mp4"),
                    headerPart(videoFormatId, headerId = 1, seq = 1, contentLength = 10),
                    dataPart(1, "0123456789".encodeToByteArray()),
                    endPart(1),
                )
            )
        }
        val scope = newScope()
        try {
            val dataSource = SabrPlaybackDataSource(transport, scope = scope)
            dataSource.open(sabrUrlFor(videoDescriptor()), startPosition = 3)
            val buffer = ByteArray(4)
            assertEquals(4, dataSource.read(buffer, 0, 4))
            assertContentEquals("3456".encodeToByteArray(), buffer)
        } finally {
            scope.cancel()
        }
    }

    @Test
    fun dataSourceSeekBeforeBlockStartThrowsExactMessage() = runBlocking {
        val transport = ScriptTransport()
        transport.handlers.add {
            ByteArrayInputStream(
                umpStream(
                    fimPart(videoFormatId, field4 = 1, mimeType = "video/mp4"),
                    headerPart(videoFormatId, headerId = 1, seq = 1, contentLength = 5, startDataRange = 100),
                    dataPart(1, "abcde".encodeToByteArray()),
                    endPart(1),
                )
            )
        }
        val scope = newScope()
        try {
            val dataSource = SabrPlaybackDataSource(transport, scope = scope)
            dataSource.open(sabrUrlFor(videoDescriptor()), startPosition = 50)
            val failure = assertFailsWith<IOException> {
                dataSource.read(ByteArray(4), 0, 4)
            }
            assertEquals("Seek position 50 is before block start 100", failure.message)
        } finally {
            scope.cancel()
        }
    }

    @Test
    fun dataSourceSeekPastBlockEndSkipsWholeBlock() = runBlocking {
        val transport = ScriptTransport()
        transport.handlers.add {
            ByteArrayInputStream(
                umpStream(
                    fimPart(videoFormatId, field4 = 1, mimeType = "video/mp4"),
                    headerPart(videoFormatId, headerId = 1, seq = 1, contentLength = 5),
                    dataPart(1, "abcde".encodeToByteArray()),
                    endPart(1),
                )
            )
        }
        val scope = newScope()
        try {
            val dataSource = SabrPlaybackDataSource(transport, scope = scope)
            dataSource.open(sabrUrlFor(videoDescriptor()), startPosition = 5)
            val buffer = ByteArray(4)
            // The q() fall-through: the whole block is skipped, read yields 0,
            // and the next read sees the end of the session.
            assertEquals(0, dataSource.read(buffer, 0, 4))
            assertEquals(-1, dataSource.read(buffer, 0, 4))
        } finally {
            scope.cancel()
        }
    }

    @Test
    fun dataSourceReadTimeoutThrowsOriginalMessage() = runBlocking {
        val transport = object : SabrTransport {
            override suspend fun post(url: String, headers: Map<String, String>, body: ByteArray): InputStream {
                awaitCancellation()
            }
        }
        val scope = newScope()
        try {
            val dataSource = SabrPlaybackDataSource(transport, scope = scope, readTimeoutMs = 300)
            dataSource.open(sabrUrlFor(videoDescriptor()))
            val failure = assertFailsWith<IOException> {
                dataSource.read(ByteArray(4), 0, 4)
            }
            assertEquals("UMP data read timeout", failure.message)
            dataSource.close()
        } finally {
            scope.cancel()
        }
    }

    // -- Ktor transport -----------------------------------------------------------

    @Test
    fun ktorTransportPostsAndStreamsResponse() = runBlocking {
        var seenMethod: HttpMethod? = null
        var seenContentType: String? = null
        var seenBody: ByteArray? = null
        val engine = MockEngine { request ->
            seenMethod = request.method
            // Ktor carries the content type on the body (that is what a
            // real engine serialises as the Content-Type header);
            // MockEngine never surfaces it in request.headers - two CI
            // rounds (46881452923 / 46881853165) showed null there for
            // both the header() and the body arrangements.
            seenContentType = request.body.contentType?.toString()
            seenBody = (request.body as OutgoingContent.ByteArrayContent).bytes()
            respond(
                byteArrayOf(9, 8, 7),
                headers = headersOf(HttpHeaders.ContentType, "application/vnd.yt-ump"),
            )
        }
        val transport = KtorSabrTransport(HttpClient(engine))
        val stream = transport.post(
            "https://example.test/ump",
            mapOf("Content-Type" to "application/x-protobuf", "Accept" to "application/vnd.yt-ump"),
            byteArrayOf(1, 2, 3),
        )
        assertContentEquals(byteArrayOf(9, 8, 7), stream.use { it.readBytes() })
        assertEquals(HttpMethod.Post, seenMethod)
        assertEquals("application/x-protobuf", seenContentType)
        assertContentEquals(byteArrayOf(1, 2, 3), assertNotNull(seenBody))
    }

    // -- strategy at parser level ---------------------------------------------------

    private val playerResponseJson = """
        {
          "videoDetails": {"videoId": "dQw4w9WgXcQ", "title": "T", "author": "A", "lengthSeconds": "60"},
          "playabilityStatus": {"status": "OK"},
          "streamingData": {
            "serverAbrStreamingUrl": "https://example.test/videoplayback?expire=999&itag=0",
            "formats": [],
            "adaptiveFormats": [
              {"itag": 137, "url": "https://example.test/v137?x=1", "mimeType": "video/mp4",
               "contentLength": "1000", "averageBitrate": 2500000, "lastModified": "111",
               "xtags": "vxt", "approxDurationMs": "60000"},
              {"itag": 140, "url": "https://example.test/a140?x=1", "mimeType": "audio/mp4",
               "contentLength": "200", "averageBitrate": 128000, "lastModified": "222",
               "xtags": "axt", "approxDurationMs": "60000"}
            ]
          },
          "playerConfig": {"mediaCommonConfig": {"mediaUstreamerRequestConfig": {"videoPlaybackUstreamerConfig": "USTREAMER_B64"}}}
        }
    """.trimIndent()

    @Test
    fun parserCarriesSabrFieldsAndForceSabrConverts() {
        val response = Json.parseToJsonElement(playerResponseJson).jsonObject
        val info = YouTubeStreamingParser().parsePlayerResponse(
            response,
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            YouTubeClientConfig.VISIONOS,
        )
        assertEquals("https://example.test/videoplayback?expire=999&itag=0", info.serverAbrStreamingUrl)
        assertEquals("USTREAMER_B64", info.sabrUstreamerConfig)
        val parsed137 = info.allFormats.first { it.formatId == "137" }
        assertEquals("111", parsed137.sabrLastModified)
        assertEquals("vxt", parsed137.sabrXtags)

        val converted = com.snaptube.desktop.extractor.sabr.SabrFormatStrategy.FORCE_SABR.tryConvert(info)
        val converted137 = converted.allFormats.first { it.formatId == "137" }
        assertTrue(SabrUrl.isSabrUrl(converted137.downloadUrl))
        val descriptor = SabrUrl(converted137.downloadUrl!!).descriptor
        assertEquals("137", descriptor.itag)
        assertEquals("111", descriptor.lastModified)
        assertEquals("vxt", descriptor.xtags)
        assertEquals("dQw4w9WgXcQ", descriptor.videoId)
        assertEquals("USTREAMER_B64", descriptor.playConfig)
        assertEquals("140", descriptor.audioItag)
        assertEquals("222", descriptor.audioLastModified)
        assertEquals("axt", descriptor.audioXtags)
        // The descriptor's contentLength is the format's estimatedBytes,
        // which the desktop parser mux-adjusts for video-only formats
        // (video bytes + best audio bytes): 1000 + 200 = 1200 here. The
        // original carries the format's own clen; see EXTRACTOR-IMPL.md
        // K4c fix round 2 for the recorded deviation.
        assertEquals("1200", descriptor.contentLength)

        val disabled = com.snaptube.desktop.extractor.sabr.SabrFormatStrategy.DISABLED.tryConvert(info)
        assertEquals(
            "https://example.test/v137?x=1",
            disabled.allFormats.first { it.formatId == "137" }.downloadUrl,
        )
    }

    @Test
    fun strategyResolveMirrorsOriginalDecisionTable() {
        // No host flag, no host support: DISABLED even for a SABR-capable client.
        assertEquals(
            com.snaptube.desktop.extractor.sabr.SabrFormatStrategy.DISABLED,
            com.snaptube.desktop.extractor.sabr.SabrFormatStrategy.resolve(
                YouTubeClientConfig.DESKTOP, "https://example.test/abr",
            ),
        )
        // useSabrLink client + host support + non-empty ABR URL: STABLE_FALLBACK.
        assertEquals(
            com.snaptube.desktop.extractor.sabr.SabrFormatStrategy.STABLE_FALLBACK_SABR,
            com.snaptube.desktop.extractor.sabr.SabrFormatStrategy.resolve(
                YouTubeClientConfig.DESKTOP, "https://example.test/abr", hostSabrSupport = true,
            ),
        )
        // The host force flag forces SABR (and dispatches on its own).
        assertEquals(
            com.snaptube.desktop.extractor.sabr.SabrFormatStrategy.FORCE_SABR,
            com.snaptube.desktop.extractor.sabr.SabrFormatStrategy.resolve(
                YouTubeClientConfig.MWEB, "https://example.test/abr", forceSabrFlag = true,
            ),
        )
        // No ABR URL: never dispatched.
        assertEquals(
            com.snaptube.desktop.extractor.sabr.SabrFormatStrategy.DISABLED,
            com.snaptube.desktop.extractor.sabr.SabrFormatStrategy.resolve(
                YouTubeClientConfig.DESKTOP, "", hostSabrSupport = true,
            ),
        )
        // A client without useSabrLink does not dispatch on host support alone.
        assertEquals(
            com.snaptube.desktop.extractor.sabr.SabrFormatStrategy.DISABLED,
            com.snaptube.desktop.extractor.sabr.SabrFormatStrategy.resolve(
                YouTubeClientConfig.MWEB, "https://example.test/abr", hostSabrSupport = true,
            ),
        )
    }
}
