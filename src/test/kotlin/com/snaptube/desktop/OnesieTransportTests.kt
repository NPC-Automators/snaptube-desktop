package com.snaptube.desktop

import com.snaptube.desktop.extractor.ExtractionException
import com.snaptube.desktop.extractor.onesie.OnesieBridgeTransport
import com.snaptube.desktop.extractor.onesie.OnesieEndpointResolver
import com.snaptube.desktop.extractor.onesie.OnesieHttpTransport
import com.snaptube.desktop.extractor.onesie.OnesieOrchestrator
import com.snaptube.desktop.extractor.onesie.Su7Crypto
import com.snaptube.desktop.extractor.onesie.UrbUmpReader
import com.snaptube.desktop.extractor.onesie.Wa0ClientKeyCodec
import com.snaptube.desktop.extractor.sabr.wire.CryptoParams
import com.snaptube.desktop.extractor.sabr.wire.OnesieHeader
import com.snaptube.desktop.extractor.sabr.wire.OnesieHeaderType
import com.snaptube.desktop.extractor.sabr.wire.OnesieInnertubeRequest
import com.snaptube.desktop.extractor.sabr.wire.OnesieInnertubeResponse
import com.snaptube.desktop.extractor.sabr.wire.OnesieProxyStatus
import com.snaptube.desktop.extractor.sabr.wire.OnesieRequest
import com.snaptube.desktop.extractor.sabr.wire.UmpVarint
import java.io.ByteArrayOutputStream
import java.util.Base64
import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertTrue

/**
 * Wave K5c tests: the Onesie transport (EXTRACTOR-RE.md s8.3) -
 * su7 crypto, wa0 Base64 client-key codec, tu7 endpoint resolver,
 * urb UMP reader and vu7 orchestration. All network-free: HTTP and
 * the host bridge are fakes.
 */
class OnesieTransportTests {

    private val clientKey = ByteArray(32) { it.toByte() }
    private val encryptedClientKey = byteArrayOf(9, 8, 7, 6)
    private val ustreamerConfig = byteArrayOf(1, 2, 3, 4, 5)

    // -- su7 ---------------------------------------------------------------

    @Test
    fun su7RoundTrip() {
        val plaintext = "onesie player request".toByteArray()
        val encrypted = Su7Crypto.encrypt(clientKey, plaintext)
        assertEquals(16, encrypted.iv.size)
        assertEquals(32, encrypted.hmac.size)
        assertContentEquals(
            plaintext,
            Su7Crypto.decrypt(encrypted.iv, encrypted.hmac, encrypted.ciphertext, clientKey)
        )
    }

    @Test
    fun su7TamperedCiphertextFailsHmac() {
        val encrypted = Su7Crypto.encrypt(clientKey, "payload".toByteArray())
        val tampered = encrypted.ciphertext.copyOf()
        tampered[0] = (tampered[0].toInt() xor 0xFF).toByte()
        val ex = assertFailsWith<SecurityException> {
            Su7Crypto.decrypt(encrypted.iv, encrypted.hmac, tampered, clientKey)
        }
        assertEquals("HMAC verification failed", ex.message)
    }

    @Test
    fun su7BadKeyLengths() {
        val ex = assertFailsWith<IllegalArgumentException> {
            Su7Crypto.encrypt(ByteArray(16), byteArrayOf(1))
        }
        assertEquals("Invalid client key length", ex.message)
        assertFailsWith<IllegalArgumentException> {
            Su7Crypto.decrypt(ByteArray(16), ByteArray(32), byteArrayOf(1), ByteArray(16))
        }
    }

    // -- wa0 ---------------------------------------------------------------

    @Test
    fun wa0IsBase64NotHex() {
        // Audit-corrected mapping: android.util.Base64, not hex.
        assertEquals("aGVsbG8=", Wa0ClientKeyCodec.bytesToClientKey("hello".toByteArray()))
        assertContentEquals("hello".toByteArray(), Wa0ClientKeyCodec.clientKeyToBytes("aGVsbG8="))
        assertContentEquals(
            clientKey,
            Wa0ClientKeyCodec.clientKeyToBytes(Wa0ClientKeyCodec.bytesToClientKey(clientKey))
        )
    }

    // -- urb ---------------------------------------------------------------

    private fun umpPart(type: Int, payload: ByteArray): ByteArray =
        UmpVarint.encode(type) + UmpVarint.encode(payload.size) + payload

    @Test
    fun urbReadsPartsAcrossChunkBoundaries() {
        val stream = umpPart(10, "header".toByteArray()) + umpPart(11, "body".toByteArray())
        val chunks = stream.map { byteArrayOf(it) } // one byte per chunk
        val parts = UrbUmpReader(chunks).readParts()
        assertEquals(2, parts.size)
        assertEquals(10, parts[0].type)
        assertContentEquals("header".toByteArray(), parts[0].payload)
        assertEquals(11, parts[1].type)
        assertContentEquals("body".toByteArray(), parts[1].payload)
    }

    @Test
    fun urbFiveByteBranchIsLittleEndianInt32() {
        // urb divergence from sqb: marker byte 0xF0 is SKIPPED and the
        // value is a little-endian int32 from the next 4 bytes:
        // 0x2C,0x01,0x00,0x00 -> 300 (sqb's big-endian shift loop
        // would produce a completely different value).
        val stream = byteArrayOf(
            0xF0.toByte(), 0x2C, 0x01, 0x00, 0x00, // type = 300
            0x01, // length = 1
            0x55 // payload
        )
        val parts = UrbUmpReader(listOf(stream)).readParts()
        assertEquals(1, parts.size)
        assertEquals(300, parts[0].type)
        assertContentEquals(byteArrayOf(0x55), parts[0].payload)
    }

    // -- tu7 resolver ------------------------------------------------------

    private fun tvConfigJson(keyExpiresInSeconds: Long?): String {
        val expires = keyExpiresInSeconds?.let { ""","keyExpiresInSeconds":$it""" } ?: ""
        return ")]}'\n" +
            """{"webPlayerContextConfig":{"LB4":{"onesieHotConfig":{""" +
            """"clientKey":"${Wa0ClientKeyCodec.bytesToClientKey(clientKey)}",""" +
            """"encryptedClientKey":"${Base64.getEncoder().encodeToString(encryptedClientKey)}",""" +
            """"onesieUstreamerConfig":"${Base64.getEncoder().encodeToString(ustreamerConfig)}",""" +
            """"baseUrl":"/onesie_proxy"""" +
            expires +
            "}}}}"
    }

    private class FakeHttp(
        var redirectorResponse: String = "https://rr1.googlevideo.com/initplayback?foo=bar",
        var tvConfigResponse: String = ""
    ) : OnesieHttpTransport {
        var calls = 0
        val requestedUrls = mutableListOf<String>()
        val requestedHeaders = mutableListOf<Map<String, String>>()

        override suspend fun get(url: String, headers: Map<String, String>): String {
            calls++
            requestedUrls.add(url)
            requestedHeaders.add(headers)
            return when {
                url.startsWith("https://redirector.googlevideo.com/") -> redirectorResponse
                url.startsWith("https://www.youtube.com/tv_config") -> tvConfigResponse
                else -> throw IllegalArgumentException("unexpected url: $url")
            }
        }
    }

    @Test
    fun resolverComposesEndpointAndCachesWithDefaultTtl() = runTest {
        val http = FakeHttp(tvConfigResponse = tvConfigJson(null))
        val resolver = OnesieEndpointResolver(http)
        val first = resolver.resolve()
        assertEquals("https://rr1.googlevideo.com/onesie_proxy", first.endpoint)
        assertEquals(OnesieEndpointResolver.DEFAULT_TTL_MS, first.ttlMs)
        assertContentEquals(clientKey, first.keyMaterial.clientKeyBytes)
        assertContentEquals(encryptedClientKey, first.keyMaterial.encryptedClientKey)
        assertContentEquals(ustreamerConfig, first.keyMaterial.onesieUstreamerConfig)
        assertEquals("/onesie_proxy", first.keyMaterial.baseUrlSuffix)
        // Second resolve is served from the volatile cache.
        val second = resolver.resolve()
        assertEquals(first.endpoint, second.endpoint)
        assertEquals(2, http.calls)
        assertEquals(OnesieEndpointResolver.REDIRECTOR_URL, http.requestedUrls[0])
        assertEquals(OnesieEndpointResolver.TV_CONFIG_URL, http.requestedUrls[1])
    }

    @Test
    fun resolverHonoursKeyExpiryWithSafetyMargin() = runTest {
        var now = 1_000_000L
        val http = FakeHttp(tvConfigResponse = tvConfigJson(600))
        val resolver = OnesieEndpointResolver(http) { now }
        resolver.resolve()
        assertEquals(600_000L, resolver.resolve().ttlMs)
        assertEquals(2, http.calls)
        // 600 s TTL minus the 60 s safety margin: still fresh at +539 s.
        now += 539_000L
        resolver.resolve()
        assertEquals(2, http.calls)
        // Past the margin-adjusted expiry: refetch.
        now += 2_000L
        resolver.resolve()
        assertEquals(4, http.calls)
    }

    @Test
    fun resolverRejectsNonHttpsRedirector() = runTest {
        // tu7.f raises IOException("Invalid redirector response: <url>")
        // and tu7.j wraps it as ExtractException(25,
        // "OnesieEndpointResolver.resolve fail", cause) — the previous
        // port (and test) wrongly surfaced this as "url invalid".
        val http = FakeHttp(
            redirectorResponse = "http://rr1.googlevideo.com/initplayback",
            tvConfigResponse = tvConfigJson(null)
        )
        val ex = assertFailsWith<ExtractionException> {
            OnesieEndpointResolver(http).resolve()
        }
        assertEquals(ExtractionException.ERR_ONESIE_REQUEST, ex.code)
        // ExtractionException formats messages as "[<code>] <msg>" (§1.1).
        assertTrue(ex.message!!.startsWith("[25] OnesieEndpointResolver.resolve fail"))
        assertTrue(ex.cause!!.message!!.startsWith("Invalid redirector response: "))
    }

    @Test
    fun resolverRejectsMalformedComposedEndpointAsUrlInvalid() = runTest {
        // tu7.d's ExtractException(25, "url invalid, <url>") is NOT
        // wrapped by tu7.j — it propagates with its own message.
        val http = FakeHttp(
            redirectorResponse = "https://exa mple.googlevideo.com/initplayback?foo=bar",
            tvConfigResponse = tvConfigJson(null)
        )
        val ex = assertFailsWith<ExtractionException> {
            OnesieEndpointResolver(http).resolve()
        }
        assertEquals(ExtractionException.ERR_ONESIE_REQUEST, ex.code)
        assertTrue(ex.message!!.startsWith("[25] url invalid, https://exa mple.googlevideo.com"))
    }

    @Test
    fun tvHeadersCarryRealPlayStationUaAndSecGpc() = runTest {
        // K6-5: the previous TV UA ("PlayStation 5/2.26 ... Version/13.0")
        // was invented. tu7.c()'s literal is PlayStation 5/10.20 +
        // PlayStation 4, Version/14.0, and the set includes Sec-GPC: 1.
        val headers = com.snaptube.desktop.extractor.onesie.OnesieHeaders.tvHeaders()
        assertEquals(
            "Mozilla/5.0 (PlayStation; PlayStation 5/10.20; PlayStation 4) " +
                "AppleWebKit/605.1.15 (KHTML, like Gecko) Version/14.0 Safari/605.1.15",
            headers["User-Agent"]
        )
        assertEquals("1", headers["Sec-GPC"])
        assertEquals("https://www.youtube.com/tv", headers["Referer"])
        assertEquals("*/*", headers["Accept"])
        assertEquals("*", headers["Accept-Language"])
        assertEquals("empty", headers["Sec-Fetch-Dest"])
        assertEquals("cors", headers["Sec-Fetch-Mode"])
        assertEquals("same-origin", headers["Sec-Fetch-Site"])
        // And the resolver actually sends this set to tv_config.
        val http = FakeHttp(tvConfigResponse = tvConfigJson(null))
        OnesieEndpointResolver(http).resolve()
        assertEquals(headers, http.requestedHeaders[1])
    }

    @Test
    fun resolverTtlZeroFallsBackToDefault() = runTest {
        // tu7.g: optLong("keyExpiresInSeconds", 0); ttl = >0 ? *1000 : 300_000.
        // An explicit 0 must yield the default, not a 0 ms TTL.
        val http = FakeHttp(tvConfigResponse = tvConfigJson(0))
        val resolved = OnesieEndpointResolver(http).resolve()
        assertEquals(OnesieEndpointResolver.DEFAULT_TTL_MS, resolved.ttlMs)
    }

    @Test
    fun stripTvConfigPrefixEdgeCases() {
        // tu7.k: CRLF normalised; everything after the FIRST newline.
        assertEquals(
            "{\"a\":1}",
            OnesieEndpointResolver.stripTvConfigPrefix(")]}'\r\n{\"a\":1}")
        )
        // The checked prefix is only ")]}" — trailing junk on the
        // prefix line is discarded with the line.
        assertEquals(
            "{\"a\":1}",
            OnesieEndpointResolver.stripTvConfigPrefix(")]}garbage\n{\"a\":1}")
        )
        // No newline at all -> empty string (the JSON parse then fails).
        assertEquals("", OnesieEndpointResolver.stripTvConfigPrefix(")]}'"))
        // Missing prefix / null -> IOException with tu7.k's messages.
        val bad = assertFailsWith<java.io.IOException> {
            OnesieEndpointResolver.stripTvConfigPrefix("{\"a\":1}")
        }
        assertEquals("Invalid tv_config response format", bad.message)
        val empty = assertFailsWith<java.io.IOException> {
            OnesieEndpointResolver.stripTvConfigPrefix(null)
        }
        assertEquals("tv_config empty response", empty.message)
    }

    @Test
    fun resolverAcceptsWhitespaceAndUnpaddedOkioFields() = runTest {
        // tu7.a decodes encryptedClientKey / onesieUstreamerConfig via
        // Okio ByteString.decodeBase64: whitespace-tolerant and
        // padding-optional, unlike java.util.Base64's basic decoder.
        val encB64 = Base64.getEncoder().encodeToString(encryptedClientKey) // "CQgHBg=="
        val ustB64 = Base64.getEncoder().encodeToString(ustreamerConfig)
        val spaced = encB64.removeSuffix("==").chunked(2).joinToString(" ")
        val json = ")]}'\n" +
            """{"webPlayerContextConfig":{"LB4":{"onesieHotConfig":{""" +
            """"clientKey":"${Wa0ClientKeyCodec.bytesToClientKey(clientKey)}",""" +
            """"encryptedClientKey":"$spaced",""" +
            """"onesieUstreamerConfig":"${ustB64.removeSuffix("=")}",""" +
            """"baseUrl":"/onesie_proxy"}}}}"""
        val http = FakeHttp(tvConfigResponse = json)
        val resolved = OnesieEndpointResolver(http).resolve()
        assertContentEquals(encryptedClientKey, resolved.keyMaterial.encryptedClientKey)
        assertContentEquals(ustreamerConfig, resolved.keyMaterial.onesieUstreamerConfig)
    }

    @Test
    fun resolverMissingHotConfigFieldIsParseFailure() = runTest {
        // tu7.a: a missing field -> IOException("Failed to parse
        // onesieHotConfig fields", cause), wrapped by tu7.j.
        val json = ")]}'\n" +
            """{"webPlayerContextConfig":{"LB4":{"onesieHotConfig":{""" +
            """"clientKey":"${Wa0ClientKeyCodec.bytesToClientKey(clientKey)}"}}}}"""
        val http = FakeHttp(tvConfigResponse = json)
        val ex = assertFailsWith<ExtractionException> {
            OnesieEndpointResolver(http).resolve()
        }
        assertTrue(ex.message!!.startsWith("[25] OnesieEndpointResolver.resolve fail"))
        assertEquals("Failed to parse onesieHotConfig fields", ex.cause!!.message)
    }

    @Test
    fun wa0ToleratesWhitespace() {
        // android.util.Base64 DEFAULT decoding (wa0.a) skips
        // whitespace; java.util.Base64's basic decoder does not.
        val encoded = Wa0ClientKeyCodec.bytesToClientKey(clientKey)
        val spaced = encoded.chunked(4).joinToString("\n ")
        assertContentEquals(clientKey, Wa0ClientKeyCodec.clientKeyToBytes(spaced))
    }

    @Test
    fun videoIdHexUsesOkioSemantics() {
        // vu7.h: ByteString.decodeBase64(str).hex() — whitespace is
        // ignored and missing padding tolerated (Okio), but junk
        // characters are rejected (a MIME decoder would drop them).
        assertEquals(
            "abcdef",
            OnesieOrchestrator.videoIdToHexId("q83v")
        )
        assertEquals(
            "abcdef",
            OnesieOrchestrator.videoIdToHexId("q8 3v")
        )
        assertFailsWith<IllegalArgumentException> {
            OnesieOrchestrator.videoIdToHexId("q83!")
        }
    }

    // -- vu7 orchestration ---------------------------------------------------

    private class FakeBridge(private val response: ByteArray) : OnesieBridgeTransport {
        var capturedUrl: String? = null
        var capturedHeaders: Map<String, String>? = null
        var capturedBase64Body: String? = null

        override suspend fun post(
            url: String,
            headers: Map<String, String>,
            base64Body: String
        ): ByteArray {
            capturedUrl = url
            capturedHeaders = headers
            capturedBase64Body = base64Body
            return response
        }
    }

    private fun playerResponseStream(playerJson: String): ByteArray {
        val responseProto = OnesieInnertubeResponse(
            onesie_proxy_status = OnesieProxyStatus.OK,
            http_status = 200,
            body = playerJson.toByteArray()
        ).encode()
        val encrypted = Su7Crypto.encrypt(clientKey, responseProto)
        val header = OnesieHeader(
            type = OnesieHeaderType.ONESIE_PLAYER_RESPONSE,
            crypto_params = CryptoParams(hmac = encrypted.hmac, iv = encrypted.iv)
        )
        val out = ByteArrayOutputStream()
        out.write(umpPart(10, header.encode()))
        out.write(umpPart(11, encrypted.ciphertext))
        return out.toByteArray()
    }

    @Test
    fun vu7EncryptedModeRequestShapeAndResponseUnwrap() = runTest {
        val playerJson = """{"playabilityStatus":{"status":"OK"}}"""
        val bridge = FakeBridge(playerResponseStream(playerJson))
        val http = FakeHttp(tvConfigResponse = tvConfigJson(600))
        val orchestrator = OnesieOrchestrator(
            apiKey = "TEST_API_KEY",
            resolver = OnesieEndpointResolver(http),
            bridge = bridge
        )
        val videoIdBase64 = Base64.getEncoder()
            .encodeToString(byteArrayOf(0xAB.toByte(), 0xCD.toByte(), 0xEF.toByte()))

        val result = orchestrator.executePlayerRequest(
            videoIdBase64 = videoIdBase64,
            playerRequestJson = """{"videoId":"x"}""",
            callerHeaders = mapOf("X-Caller" to "1"),
            visitorData = "VISITOR_DATA",
            clientVersion = "1.0",
            skipEncrypt = false
        )
        assertEquals(playerJson, result)

        // Query + content type for encrypted mode; id = hex(base64-decode(videoId)).
        assertEquals(
            "https://rr1.googlevideo.com/onesie_proxy?id=abcdef&opr=1&por=1&rn=1",
            bridge.capturedUrl
        )
        assertEquals("text/plain", bridge.capturedHeaders!!["Content-Type"])

        // Body crosses the bridge Base64-encoded; decode and inspect.
        val onesieRequest = OnesieRequest.decode(
            Base64.getDecoder().decode(bridge.capturedBase64Body!!)
        )
        assertContentEquals(ustreamerConfig, onesieRequest.onesie_ustreamer_config)
        assertEquals("1.0", onesieRequest.streamer_context?.client_info?.client_version)
        val innertube = assertNotNull(onesieRequest.innertube_request)
        assertContentEquals(encryptedClientKey, innertube.encrypted_client_key)
        assertEquals(false, innertube.enable_compression)
        assertEquals(true, innertube.serialize_response_as_json)
        assertEquals(true, innertube.use_jsonformatter_to_parse_player_response)

        // The encrypted payload decrypts to the OnesieInnertubeRequest.
        val payload = OnesieInnertubeRequest.decode(
            Su7Crypto.decrypt(
                assertNotNull(innertube.iv),
                assertNotNull(innertube.hmac),
                assertNotNull(innertube.encrypted_onesie_innertube_request),
                clientKey
            )
        )
        assertEquals(
            "https://youtubei.googleapis.com/youtubei/v1/player?key=TEST_API_KEY",
            payload.url
        )
        assertEquals(true, payload.proxied_by_trusted_bandaid)
        assertEquals(true, payload.skip_response_encryption)
        assertTrue(
            payload.headers.any { it.name == "X-Goog-Visitor-Id" && it.value == "VISITOR_DATA" }
        )
        assertTrue(payload.headers.any { it.name == "X-Caller" && it.value == "1" })
    }

    @Test
    fun vu7SabrErrorIsWrappedAsExecutePostRequestFail() = runTest {
        // vu7.n throws IOException("SABR_ERROR, ...") inside the urb
        // scan; vu7.l's inner catch wraps it as
        // ExtractException(25, "executePostRequest fail", cause).
        // The previous port let the IOException escape raw.
        val sabrError = com.snaptube.desktop.extractor.sabr.wire.SabrError(
            type = "SABR_ERROR_TYPE", code = 1
        ).encode()
        val bridge = FakeBridge(umpPart(44, sabrError))
        val orchestrator = OnesieOrchestrator(
            apiKey = "TEST_API_KEY",
            resolver = OnesieEndpointResolver(FakeHttp(tvConfigResponse = tvConfigJson(600))),
            bridge = bridge
        )
        val ex = assertFailsWith<ExtractionException> {
            orchestrator.executePlayerRequest(
                videoIdBase64 = Base64.getEncoder().encodeToString(byteArrayOf(1)),
                playerRequestJson = """{"videoId":"x"}"""
            )
        }
        assertEquals(ExtractionException.ERR_ONESIE_REQUEST, ex.code)
        assertTrue(ex.message!!.startsWith("[25] executePostRequest fail"))
        assertTrue(ex.cause!!.message!!.startsWith("SABR_ERROR, "))
    }

    @Test
    fun vu7MissingPlayerHeaderIsWrappedAsExecutePostRequestFail() = runTest {
        // vu7.l: no ONESIE_PLAYER_RESPONSE entry -> IOException
        // ("findPlayerHeader failed") -> inner wrap.
        val bridge = FakeBridge(ByteArray(0))
        val orchestrator = OnesieOrchestrator(
            apiKey = "TEST_API_KEY",
            resolver = OnesieEndpointResolver(FakeHttp(tvConfigResponse = tvConfigJson(600))),
            bridge = bridge
        )
        val ex = assertFailsWith<ExtractionException> {
            orchestrator.executePlayerRequest(
                videoIdBase64 = Base64.getEncoder().encodeToString(byteArrayOf(1)),
                playerRequestJson = """{"videoId":"x"}"""
            )
        }
        assertTrue(ex.message!!.startsWith("[25] executePostRequest fail"))
        assertEquals("findPlayerHeader failed", ex.cause!!.message)
    }

    @Test
    fun vu7BodyPartWithoutHeaderHitsOuterWrap() = runTest {
        // vu7.n attaches a body part via LinkedList.getLast(): with
        // no preceding header that is a NoSuchElementException, which
        // vu7.l's OUTER catch wraps as ExtractException(25, cause)
        // (message = the cause's message), not "executePostRequest
        // fail". The previous port silently dropped the part.
        val bridge = FakeBridge(umpPart(11, "orphan".toByteArray()))
        val orchestrator = OnesieOrchestrator(
            apiKey = "TEST_API_KEY",
            resolver = OnesieEndpointResolver(FakeHttp(tvConfigResponse = tvConfigJson(600))),
            bridge = bridge
        )
        val ex = assertFailsWith<ExtractionException> {
            orchestrator.executePlayerRequest(
                videoIdBase64 = Base64.getEncoder().encodeToString(byteArrayOf(1)),
                playerRequestJson = """{"videoId":"x"}"""
            )
        }
        assertEquals(ExtractionException.ERR_ONESIE_REQUEST, ex.code)
        assertFalse(ex.message!!.contains("executePostRequest fail"))
        assertTrue(ex.cause is NoSuchElementException)
    }

    @Test
    fun vu7SkipEncryptModeRequestShape() = runTest {
        val playerJson = """{"playabilityStatus":{"status":"OK"}}"""
        val bridge = FakeBridge(playerResponseStream(playerJson))
        val http = FakeHttp(tvConfigResponse = tvConfigJson(600))
        val orchestrator = OnesieOrchestrator(
            apiKey = "TEST_API_KEY",
            resolver = OnesieEndpointResolver(http),
            bridge = bridge
        )
        val videoIdBase64 = Base64.getEncoder()
            .encodeToString(byteArrayOf(0xAB.toByte(), 0xCD.toByte(), 0xEF.toByte()))

        val result = orchestrator.executePlayerRequest(
            videoIdBase64 = videoIdBase64,
            playerRequestJson = """{"videoId":"x"}""",
            skipEncrypt = true
        )
        assertEquals(playerJson, result)
        assertEquals(
            "https://rr1.googlevideo.com/onesie_proxy?id=abcdef&opr=1&por=1" +
                "&onem=1&pvi=134,133,160&pai=139,140&rn=1",
            bridge.capturedUrl
        )
        assertEquals("application/x-protobuf", bridge.capturedHeaders!!["Content-Type"])
        val innertube = assertNotNull(
            OnesieRequest.decode(Base64.getDecoder().decode(bridge.capturedBase64Body!!))
                .innertube_request
        )
        assertNotNull(innertube.unencrypted_onesie_innertube_request)
        assertEquals(true, innertube.enable_compression)
        assertEquals(true, innertube.enable_ad_placements_preroll)
        assertEquals(true, innertube.serialize_response_as_json)
        assertEquals(true, innertube.use_jsonformatter_to_parse_player_response)
    }
}
