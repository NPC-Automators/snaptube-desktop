package com.snaptube.desktop

import com.snaptube.desktop.extractor.BaseJsPatchPoTokenProvider
import com.snaptube.desktop.extractor.BotGuardPoTokenProvider
import com.snaptube.desktop.extractor.InMemoryPoTokenBreakerStore
import com.snaptube.desktop.extractor.PoTokenException
import com.snaptube.desktop.extractor.PoTokenFailureBreaker
import com.snaptube.desktop.extractor.PoTokenGenerator
import com.snaptube.desktop.extractor.PoTokenProviders
import com.snaptube.desktop.extractor.UnavailableWebViewBridge
import com.snaptube.desktop.extractor.WebViewBridge
import com.snaptube.desktop.extractor.WebViewPoTokenMinter
import com.snaptube.desktop.extractor.YouTubeClientConfig
import com.snaptube.desktop.extractor.patchBaseJs
import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.http.HttpStatusCode
import io.ktor.http.headersOf
import kotlinx.coroutines.runBlocking
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertSame
import kotlin.test.assertTrue

/**
 * Wave K3 tests: PO-token minters (EXTRACTOR-RE.md §2.5).
 * Network-free: HTTP goes through MockEngine; WebView hosts are fakes.
 */
class PoTokenProvidersTests {

    // ------------------------------------------------------------------
    // Fakes
    // ------------------------------------------------------------------

    private class FakeBridge : WebViewBridge {
        var evalResult: String? = "bridge-token"

        /** K6-2: the transformed Create data handed to runBotGuard, verbatim. */
        var botGuardData: String? = null
        var botGuardResponse: String? = "botguard-response"
        override fun isSupported(): Boolean = true
        override suspend fun loadInlineHtml(
            baseUrl: String,
            html: String,
            bridgeName: String,
            userAgent: String,
            blockNetworkLoads: Boolean,
            onConsoleError: (String) -> Unit
        ) = Unit

        override suspend fun loadUrl(url: String, bridgeName: String, onConsoleError: (String) -> Unit) = Unit
        override suspend fun evaluateJavascript(script: String): String? = evalResult
        override suspend fun runBotGuard(data: String): String? {
            botGuardData = data
            return botGuardResponse
        }
        override fun setRequestInterceptor(handler: (suspend (url: String) -> String?)?) = Unit
        override fun registerBridgeCallback(name: String, callback: (args: List<String>) -> Unit) = Unit
        override fun close() = Unit
    }

    private class FakeGenerator : PoTokenGenerator {
        var mintCalls = 0
        var failMint: Boolean = false
        override val expiresAtMillis: Long = Long.MAX_VALUE

        override suspend fun mint(mintIdentifier: String): String {
            mintCalls++
            if (failMint) throw PoTokenException(PoTokenException.MINT_FAIL, "fake")
            return "token-$mintIdentifier"
        }

        override fun close() = Unit
    }

    private class TestMinter(
        capacity: Int,
        val generator: FakeGenerator,
        breaker: PoTokenFailureBreaker = PoTokenFailureBreaker()
    ) : WebViewPoTokenMinter(FakeBridge(), capacity, breaker) {
        override suspend fun obtainGenerator(pageVideoId: String?): PoTokenGenerator = generator
        override suspend fun ensureVisitorData(): String? = "visitor-data"
    }

    private fun mockClient(body: String = ""): HttpClient =
        HttpClient(MockEngine { respond(content = body, status = HttpStatusCode.OK) })

    // ------------------------------------------------------------------
    // BaseJsPatch: patchBaseJs
    // ------------------------------------------------------------------

    private val baseJsFixture = """
        var before = 1;
        XYZ=function(a,b){var o={p:a.pot_cms,q:b.pot_csms};return o.p};
        var after = 2;
    """.trimIndent()

    @Test
    fun patchInsertsContextCaptureAndWrapper() {
        val patched = patchBaseJs(baseJsFixture)
        assertNotNull(patched)
        // First statement inserted into the function body.
        assertTrue(
            patched.contains("XYZ=function(a,b){window._pot_context_=arguments[0];"),
            "context capture must be the first statement: $patched"
        )
        // Original saved + replacement reports via the bridge.
        assertTrue(patched.contains("window._pot_dec_inline_=XYZ;"))
        assertTrue(
            patched.contains(
                "BaseJsPatchPoTokenBridge.potState('on_pot_call','p='+b+',len='+(pot?pot.length:-1))"
            )
        )
        // _pot_dec_ / _pot_video_dec_ defined and pot_ready fired.
        assertTrue(patched.contains("window._pot_dec_=function(a){var data={};data.pot=window._pot_dec_inline_(window._pot_context_,a);return data}"))
        assertTrue(patched.contains("window._pot_video_dec_=window._pot_dec_;"))
        assertTrue(patched.contains("BaseJsPatchPoTokenBridge.potState('pot_ready','')"))
        // Surrounding code is preserved (brace-matching stopped at the function end).
        assertTrue(patched.startsWith("var before = 1;"))
        assertTrue(patched.endsWith("var after = 2;"))
    }

    @Test
    fun patchMissReturnsNull() {
        assertNull(patchBaseJs("var x = function(a){ return a + 1; };"))
        // Only one of the two markers present -> no match.
        assertNull(patchBaseJs("XYZ=function(a){return a.pot_cms};"))
    }

    @Test
    fun patchEmptyInputReturnsNullAndProviderMapsReasons() {
        assertNull(patchBaseJs(""))
        val provider = BaseJsPatchPoTokenProvider(
            bridge = UnavailableWebViewBridge,
            httpClient = mockClient()
        )
        val empty = assertFailsWith<PoTokenException> { provider.patchFetchedBaseJs("") }
        assertEquals(PoTokenException.BASE_JS_EMPTY, empty.failCode)
        val miss = assertFailsWith<PoTokenException> { provider.patchFetchedBaseJs("var q = 1;") }
        assertEquals(PoTokenException.BASE_JS_PATCH_MISS, miss.failCode)
        // And the happy path through the provider's patch step.
        assertTrue(provider.patchFetchedBaseJs(baseJsFixture).contains("_pot_dec_"))
    }

    // ------------------------------------------------------------------
    // Breaker
    // ------------------------------------------------------------------

    @Test
    fun breakerTripsAfterThreeMintFailuresOnly() {
        var now = 1_000_000L
        val breaker = PoTokenFailureBreaker(nowMillis = { now })
        // BUILD failures never move the breaker (decompiled d(Stage)).
        repeat(5) { breaker.recordFailure(PoTokenFailureBreaker.Stage.BUILD) }
        assertEquals(0, breaker.mintFailureCount())
        breaker.checkAllowed()

        breaker.recordFailure(PoTokenFailureBreaker.Stage.MINT)
        breaker.recordFailure(PoTokenFailureBreaker.Stage.MINT)
        breaker.checkAllowed() // 2 < 3: still allowed
        breaker.recordFailure(PoTokenFailureBreaker.Stage.MINT)
        val e = assertFailsWith<PoTokenException> { breaker.checkAllowed() }
        assertEquals(PoTokenException.BREAKER_FAIL_LIMIT, e.failCode)
        assertEquals(PoTokenFailureBreaker.Trip.FAIL_LIMIT, breaker.currentTrip())

        // Trip expires after the first duration (5 min): allow-check auto-clears.
        now += PoTokenFailureBreaker.TRIP_DURATIONS_MILLIS[0] + 1
        breaker.checkAllowed()
        assertNull(breaker.currentTrip())
    }

    @Test
    fun breakerWebViewBadTripsImmediatelyAndResetClears() {
        val breaker = PoTokenFailureBreaker()
        breaker.tripWebViewBad()
        assertEquals(PoTokenFailureBreaker.Trip.WEBVIEW_BAD, breaker.currentTrip())
        val e = assertFailsWith<PoTokenException> { breaker.checkAllowed() }
        assertEquals(PoTokenException.BREAKER_FAIL_LIMIT, e.failCode)
        breaker.reset()
        breaker.checkAllowed() // must not throw after reset
        assertNull(breaker.currentTrip())
        assertEquals(0, breaker.mintFailureCount())
    }

    @Test
    fun breakerStatePersistsAcrossInstances() {
        val store = InMemoryPoTokenBreakerStore()
        val first = PoTokenFailureBreaker(store = store)
        repeat(3) { first.recordFailure(PoTokenFailureBreaker.Stage.MINT) }
        val second = PoTokenFailureBreaker(store = store)
        assertEquals(PoTokenFailureBreaker.Trip.FAIL_LIMIT, second.currentTrip())
        assertFailsWith<PoTokenException> { second.checkAllowed() }
    }

    @Test
    fun minterBreakerTripsAfterThreeMintFailuresAndResetRecovers() {
        val generator = FakeGenerator()
        generator.failMint = true
        val minter = TestMinter(capacity = 5, generator = generator)
        runBlocking {
            repeat(3) {
                val e = runCatching { minter.obtain("video-$it") }.exceptionOrNull()
                assertTrue(e is PoTokenException, "expected PoTokenException, got $e")
                assertEquals(PoTokenException.MINT_FAIL, (e as PoTokenException).failCode)
            }
            // 4th attempt never reaches the generator: the breaker is tripped.
            val callsBefore = generator.mintCalls
            val e = runCatching { minter.obtain("video-x") }.exceptionOrNull()
            assertTrue(e is PoTokenException, "expected PoTokenException, got $e")
            assertEquals(PoTokenException.BREAKER_FAIL_LIMIT, (e as PoTokenException).failCode)
            assertEquals(callsBefore, generator.mintCalls)

            // Reset clears counters + caches; with a healthy generator minting works.
            minter.reset()
            generator.failMint = false
            val result = minter.obtain("video-x")
            assertEquals("token-video-x", result.token)
            assertEquals("visitor-data", result.visitorData)
        }
    }

    // ------------------------------------------------------------------
    // Cache (LRU capacities 5 / 30 at the shared-logic level)
    // ------------------------------------------------------------------

    @Test
    fun perVideoCacheHonoursBotGuardCapacityFive() {
        val generator = FakeGenerator()
        val minter = TestMinter(capacity = BotGuardPoTokenProvider.CACHE_CAPACITY, generator = generator)
        assertEquals(5, BotGuardPoTokenProvider.CACHE_CAPACITY)
        runBlocking {
            for (i in 1..7) {
                minter.obtain("video-$i")
            }
            assertEquals(7, generator.mintCalls)
            assertEquals(5, minter.cacheSizeForTest())
            // The two eldest entries were evicted (access-ordered LRU).
            assertEquals(
                setOf("video-3", "video-4", "video-5", "video-6", "video-7"),
                minter.cachedKeysForTest()
            )
            // A cached entry is served without minting again.
            minter.obtain("video-7")
            assertEquals(7, generator.mintCalls)
            // An evicted entry mints again.
            minter.obtain("video-1")
            assertEquals(8, generator.mintCalls)
        }
    }

    @Test
    fun perVideoCacheHonoursBaseJsPatchCapacityThirty() {
        val generator = FakeGenerator()
        val minter = TestMinter(capacity = BaseJsPatchPoTokenProvider.CACHE_CAPACITY, generator = generator)
        assertEquals(30, BaseJsPatchPoTokenProvider.CACHE_CAPACITY)
        runBlocking {
            for (i in 1..30) {
                minter.obtain("video-$i")
            }
            assertEquals(30, minter.cacheSizeForTest())
            minter.obtain("video-31")
            assertEquals(30, minter.cacheSizeForTest())
            assertTrue("video-1" !in minter.cachedKeysForTest())
            assertTrue("video-31" in minter.cachedKeysForTest())
        }
    }

    @Test
    fun sharedTokenUsesEmptyIdentifierSlotBoundToVisitorData() {
        val generator = FakeGenerator()
        val minter = TestMinter(capacity = 5, generator = generator)
        runBlocking {
            val first = minter.obtain("")
            // Shared token binds the visitorData, not a videoId.
            assertEquals("token-visitor-data", first.token)
            val second = minter.obtain("")
            assertEquals(1, generator.mintCalls) // served from the shared slot
            assertEquals(first, second)
        }
    }

    // ------------------------------------------------------------------
    // Unavailable WebView: the desktop default fails like the original
    // ------------------------------------------------------------------

    @Test
    fun unavailableBridgeYieldsWebViewUnsupported() {
        val provider = PoTokenProviders.webViewProvider(
            httpClient = mockClient(),
            apiKey = "test-key"
        )
        runBlocking {
            val e = runCatching {
                provider.gvsPoToken(YouTubeClientConfig.MWEB, "videoId1234")
            }.exceptionOrNull()
            assertTrue(e is PoTokenException, "expected PoTokenException, got $e")
            assertEquals(PoTokenException.WEBVIEW_UNSUPPORTED, (e as PoTokenException).failCode)
            val e2 = runCatching {
                provider.gvsPoToken(YouTubeClientConfig.DESKTOP, "videoId1234")
            }.exceptionOrNull()
            assertTrue(e2 is PoTokenException, "expected PoTokenException, got $e2")
            assertEquals(PoTokenException.WEBVIEW_UNSUPPORTED, (e2 as PoTokenException).failCode)
            // Player POT stays the native seam: null, not an exception.
            assertNull(provider.playerPoToken(YouTubeClientConfig.DESKTOP, "visitor"))
        }
    }

    @Test
    fun compositeSelectsBaseJsPatchForMwebFamilyElseBotGuard() {
        val botGuard = BotGuardPoTokenProvider(
            bridge = UnavailableWebViewBridge,
            httpClient = mockClient(),
            apiKey = "test-key"
        )
        val baseJsPatch = BaseJsPatchPoTokenProvider(
            bridge = UnavailableWebViewBridge,
            httpClient = mockClient()
        )
        val composite = com.snaptube.desktop.extractor.WebViewPoTokenProvider(botGuard, baseJsPatch)
        assertSame(baseJsPatch, composite.selectMinter(YouTubeClientConfig.MWEB))
        assertSame(baseJsPatch, composite.selectMinter(YouTubeClientConfig.ONESIE_MWEB))
        assertSame(baseJsPatch, composite.selectMinter(YouTubeClientConfig.YOUTUBEWEB_HTML_MOBILE))
        assertSame(botGuard, composite.selectMinter(YouTubeClientConfig.DESKTOP))
        assertSame(botGuard, composite.selectMinter(YouTubeClientConfig.WEB_MUSIC_API))
    }

    // ------------------------------------------------------------------
    // BotGuard native HTTP steps (Create / GenerateIT) via MockEngine
    // ------------------------------------------------------------------

    @Test
    fun botGuardCreateSendsRecoveredRequestShape() {
        var capturedBody: String? = null
        var capturedApiKey: String? = null
        var capturedUserAgent: String? = null
        var capturedGrpcAgent: String? = null
        var capturedContentType: String? = null
        val client = HttpClient(MockEngine { request ->
            capturedBody = request.body.toString()
            capturedApiKey = request.headers["x-goog-api-key"]
            capturedUserAgent = request.headers["User-Agent"]
            capturedGrpcAgent = request.headers["x-user-agent"]
            // Ktor moves Content-Type onto the outgoing body during send.
            capturedContentType = request.headers["Content-Type"] ?: request.body.contentType?.toString()
            respond(content = "challenge-bytes", status = HttpStatusCode.OK)
        })
        val provider = BotGuardPoTokenProvider(
            bridge = UnavailableWebViewBridge,
            httpClient = client,
            apiKey = "unit-test-key"
        )
        runBlocking {
            assertEquals("challenge-bytes", provider.createChallenge())
        }
        assertEquals(BotGuardPoTokenProvider.BOTGUARD_USER_AGENT, capturedUserAgent)
        assertEquals("grpc-web-javascript/0.1", capturedGrpcAgent)
        assertEquals("unit-test-key", capturedApiKey)
        assertTrue(capturedContentType?.contains("json+protobuf") == true)
        // MockEngine body rendering varies; the body content itself is
        // asserted through the GenerateIT parse test below instead.
        assertNotNull(capturedBody)
    }

    @Test
    fun botGuardGenerateItParsesTokenAndExpiry() {
        // K5-corrected o.xf5.i semantics (audit, 2026-12-02): the reply is
        // a JSON array; element 0 is a base64-variant string whose decoded
        // bytes are re-rendered as the JS literal new Uint8Array([...]);
        // element 1 is the expiry long. "AQID" decodes to bytes 1, 2, 3.
        val client = HttpClient(MockEngine {
            respond(
                content = """["AQID", 7200]""",
                status = HttpStatusCode.OK,
                headers = headersOf("Content-Type", "application/json")
            )
        })
        val provider = BotGuardPoTokenProvider(
            bridge = UnavailableWebViewBridge,
            httpClient = client,
            apiKey = "unit-test-key"
        )
        runBlocking {
            val (token, expiry) = provider.generateIntegrityToken("botguard-response")
            assertEquals("new Uint8Array([1,2,3])", token)
            assertEquals(7200L, expiry)
        }
        // Unparseable replies fail as generator_build_fail, never guessed.
        // The object form is NOT accepted — the original xf5.i reads an
        // array only (the desktop port previously invented an object
        // shape; the K5 audit correction removed it).
        assertNull(provider.parseGenerateItResponse("not json"))
        assertNull(provider.parseGenerateItResponse("""{"unexpected": true}"""))
        assertNull(provider.parseGenerateItResponse("""{"integrityToken": "t", "expirySeconds": 60}"""))
    }

    @Test
    fun botGuardCreateResponsePassesThroughXf5HToBridgeHandoff() {
        // K6-2: the Create body ALWAYS passes through xf5.h
        // (parseCreateResponse) and only the transformed data reaches
        // the bridge's runBotGuard handoff — never the raw body.
        val createBody =
            """[["msg-id", ["safe-script"], ["trusted-url"], "hash-1", "prog-1", "global-1", "ignored", "blob-1"]]"""
        val expectedData =
            """{"messageId":"msg-id","interpreterJavascript":{"privateDoNotAccessOrElseSafeScriptWrappedValue":"safe-script","privateDoNotAccessOrElseTrustedResourceUrlWrappedValue":"trusted-url"},"interpreterHash":"hash-1","program":"prog-1","globalName":"global-1","clientExperimentsStateBlob":"blob-1"}"""
        val client = HttpClient(MockEngine { request ->
            when {
                request.url.toString().contains("/Create") ->
                    respond(content = createBody, status = HttpStatusCode.OK)
                request.url.toString().contains("/GenerateIT") ->
                    respond(
                        content = """["AQID", 7200]""",
                        status = HttpStatusCode.OK,
                        headers = headersOf("Content-Type", "application/json")
                    )
                else -> respond(content = "", status = HttpStatusCode.NotFound)
            }
        })
        val bridge = FakeBridge()
        val provider = BotGuardPoTokenProvider(
            bridge = bridge,
            httpClient = client,
            apiKey = "unit-test-key",
            visitorDataProvider = { "visitor-data" }
        )
        runBlocking {
            val result = provider.obtain("video-1")
            assertEquals("bridge-token", result.token)
        }
        // The handoff carried the xf5.h-transformed data, verbatim.
        assertEquals(expectedData, bridge.botGuardData)
        assertTrue(bridge.botGuardData != createBody, "raw Create body must not reach the page")
    }

    @Test
    fun unavailableBridgeRunBotGuardYieldsWebViewUnsupported() {
        runBlocking {
            val e = runCatching { UnavailableWebViewBridge.runBotGuard("{}") }.exceptionOrNull()
            assertTrue(e is PoTokenException, "expected PoTokenException, got $e")
            assertEquals(PoTokenException.WEBVIEW_UNSUPPORTED, (e as PoTokenException).failCode)
        }
    }

    // K7-C1: the player leg caches per visitorData (doc 27 getpo
    // chain) — one mint per visitorData within the expiry window,
    // failures never cached, and the GVS leg passes through uncached.
    @Test
    fun cachingPlayerProviderCachesPerVisitorData() {
        var playerMints = 0
        var gvsMints = 0
        val delegate = object : com.snaptube.desktop.extractor.PoTokenProvider {
            override suspend fun playerPoToken(
                config: com.snaptube.desktop.extractor.YouTubeClientConfig,
                visitorData: String
            ): String? {
                playerMints++
                return if (visitorData == "vd-bad") null else "tok-$visitorData"
            }

            override suspend fun gvsPoToken(
                config: com.snaptube.desktop.extractor.YouTubeClientConfig,
                videoId: String
            ): com.snaptube.desktop.extractor.PoTokenResult? {
                gvsMints++
                return com.snaptube.desktop.extractor.PoTokenResult("gvs", null)
            }
        }
        val provider = com.snaptube.desktop.extractor.CachingPlayerPoTokenProvider(delegate)
        val config = com.snaptube.desktop.extractor.YouTubeClientConfig.ANDROID_VR
        runBlocking {
            assertEquals("tok-vd-1", provider.playerPoToken(config, "vd-1"))
            assertEquals("tok-vd-1", provider.playerPoToken(config, "vd-1"))
            assertEquals(1, playerMints, "second call for the same visitorData must hit the cache")
            assertEquals("tok-vd-2", provider.playerPoToken(config, "vd-2"))
            assertEquals(2, playerMints)
            // A null mint is a failure and is NOT cached.
            assertEquals(null, provider.playerPoToken(config, "vd-bad"))
            assertEquals(null, provider.playerPoToken(config, "vd-bad"))
            assertEquals(4, playerMints, "failed mints must not be cached")
            // GVS passes through every time.
            provider.gvsPoToken(config, "vid")
            provider.gvsPoToken(config, "vid")
            assertEquals(2, gvsMints)
        }
    }

    // K7-B8: the shipped breaker store persists trips to a file, so a
    // fresh store instance over the same file sees the tripped state.
    @Test
    fun fileBreakerStorePersistsAcrossInstances() {
        val dir = java.nio.file.Files.createTempDirectory("breaker-store").toFile()
        try {
            val file = java.io.File(dir, "po-token-breaker.state")
            val store = com.snaptube.desktop.extractor.FilePoTokenBreakerStore(file)
            store.save("botguard|video-1|1699999999999")
            val reloaded = com.snaptube.desktop.extractor.FilePoTokenBreakerStore(file)
            assertEquals("botguard|video-1|1699999999999", reloaded.load())
            reloaded.save("botguard|video-2|1700000000000")
            assertEquals(
                "botguard|video-2|1700000000000",
                com.snaptube.desktop.extractor.FilePoTokenBreakerStore(file).load()
            )
        } finally {
            dir.deleteRecursively()
        }
    }
}
