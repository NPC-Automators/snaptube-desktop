package com.snaptube.desktop

import com.snaptube.desktop.engine.YtDlpService
import com.snaptube.desktop.extractor.CachingPlayerPoTokenProvider
import com.snaptube.desktop.extractor.DataEngineKind
import com.snaptube.desktop.extractor.ExtractionException
import com.snaptube.desktop.extractor.FilePoTokenBreakerStore
import com.snaptube.desktop.extractor.JsEngine
import com.snaptube.desktop.extractor.NFunctionNameResolver
import com.snaptube.desktop.extractor.PageContext
import com.snaptube.desktop.extractor.PlayerJsException
import com.snaptube.desktop.extractor.PlayerJsManager
import com.snaptube.desktop.extractor.PoTokenFailureBreaker
import com.snaptube.desktop.extractor.PoTokenProvider
import com.snaptube.desktop.extractor.WebExtractFailureStore
import com.snaptube.desktop.extractor.YouTubeClientConfig
import com.snaptube.desktop.extractor.YouTubeDataAdapterClient
import com.snaptube.desktop.extractor.YouTubeExtractor
import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.platform.AvailabilityChecker
import com.snaptube.desktop.platform.PluginId
import com.snaptube.desktop.platform.PluginLoader
import com.snaptube.desktop.platform.PluginVersion
import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.http.HttpStatusCode
import java.io.File
import java.nio.file.Files
import java.util.concurrent.atomic.AtomicInteger
import java.util.jar.Attributes
import java.util.jar.JarEntry
import java.util.jar.JarOutputStream
import java.util.jar.Manifest
import kotlinx.coroutines.runBlocking
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * K7.1 closure tests: pins for the spot re-audit's findings — the
 * branches K7 verified by inspection only (nsig chain eg1 branches,
 * availability kill-switch, C1 recommended-POT skip, breaker TRIP
 * persistence, the 90-minute POT cache expiry, B9 call-site
 * integration), the B3 startup plugin caller, the C1 POT pref gate in
 * the shipped construction, and the B5 failure-store clear semantics.
 * Network-free (MockEngine / fake JS engine).
 */
class K71ClosureTests {

    private fun mockClient(): HttpClient = HttpClient(MockEngine {
        respond(content = "{}", status = HttpStatusCode.OK)
    })

    // ------------------------------------------------------------------
    // Item 1 / B3: the startup app-flow caller reaches loadNewestInto
    // ------------------------------------------------------------------

    private fun jdkTool(name: String): File? =
        File(System.getProperty("java.home"), "bin/$name").takeIf { it.exists() }

    private fun runTool(vararg args: String) {
        val process = ProcessBuilder(*args).redirectErrorStream(true).start()
        val output = process.inputStream.readBytes().decodeToString()
        check(process.waitFor() == 0) { "tool failed: ${args.joinToString(" ")}\n$output" }
    }

    private fun buildPluginJar(dir: File, name: String): File {
        val jarFile = File(dir, name)
        val manifest = Manifest()
        manifest.mainAttributes[Attributes.Name.MANIFEST_VERSION] = "1.0"
        manifest.mainAttributes[Attributes.Name(PluginLoader.MANIFEST_PLUGIN_CLASS)] =
            FakePluginExtractor::class.java.name
        JarOutputStream(jarFile.outputStream(), manifest).use { out ->
            val entryName = FakePluginExtractor::class.java.name.replace('.', '/') + ".class"
            val bytes = FakePluginExtractor::class.java.classLoader
                .getResourceAsStream(entryName)?.readBytes()
                ?: error("FakePluginExtractor class bytes not found")
            out.putNextEntry(JarEntry(entryName))
            out.write(bytes)
            out.closeEntry()
        }
        return jarFile
    }

    @Test
    fun startupPluginLoadReachesRegistryThroughService() {
        if (jdkTool("keytool") == null || jdkTool("jarsigner") == null) {
            println("K71ClosureTests: keytool/jarsigner absent — plugin startup test skipped")
            return
        }
        val root = Files.createTempDirectory("k71-plugin").toFile()
        try {
            val pluginDir = File(root, "plugins").apply { mkdirs() }
            val ks = File(root, "ks.jks")
            runTool(
                jdkTool("keytool")!!.absolutePath,
                "-genkeypair", "-alias", "t", "-keyalg", "RSA", "-keysize", "2048",
                "-validity", "365", "-keystore", ks.absolutePath,
                "-storepass", "changeit", "-keypass", "changeit",
                "-dname", "CN=K71 Signer, O=Test"
            )
            val jar = buildPluginJar(pluginDir, "site_extractor--2.25.0.jar")
            runTool(
                jdkTool("jarsigner")!!.absolutePath,
                "-keystore", ks.absolutePath, "-storepass", "changeit",
                "-keypass", "changeit", jar.absolutePath, "t"
            )
            val fingerprints = PluginLoader.signerFingerprints(jar)
            assertTrue(fingerprints.isNotEmpty())

            val appDir = File(root, "app").apply { mkdirs() }
            val service = YtDlpService(
                httpClient = mockClient(),
                appDataDir = appDir,
                pluginDir = pluginDir,
                pluginTrustedCertSha256 = fingerprints
            )
            val report = service.loadStartupPlugins()
            assertEquals(1, report.loaded.size, "failures: ${report.failures}")
            assertTrue(report.failures.isEmpty(), "failures: ${report.failures}")
            // Registered into the LIVE registry (plugin-first dispatch):
            val found = service.extractorRegistry.find("https://fake.example/video")
            assertEquals("fake-plugin", found?.id)
            // And the hot-swap runtime recorded the load:
            assertEquals(
                PluginVersion.parse("2.25.0"),
                service.pluginRuntime.activeVersion(PluginId.SITE_EXTRACTOR)
            )
        } finally {
            root.deleteRecursively()
        }
    }

    @Test
    fun startupPluginFailureIsRecordedNotSwallowed() {
        val root = Files.createTempDirectory("k71-plugin-bad").toFile()
        try {
            val pluginDir = File(root, "plugins").apply { mkdirs() }
            buildPluginJar(pluginDir, "site_extractor--2.25.0.jar") // unsigned
            val service = YtDlpService(
                httpClient = mockClient(),
                appDataDir = File(root, "app"),
                pluginDir = pluginDir,
                pluginTrustedCertSha256 = setOf("00".repeat(32))
            )
            val report = service.loadStartupPlugins()
            assertTrue(report.loaded.isEmpty())
            assertEquals(1, report.failures.size, "failures: ${report.failures}")
            assertEquals(report.failures, service.pluginLoadFailures)
            assertNull(service.pluginRuntime.activeVersion(PluginId.SITE_EXTRACTOR))
        } finally {
            root.deleteRecursively()
        }
    }

    @Test
    fun startupPluginLoadWithoutConfiguredDirIsNoOp() {
        val dir = Files.createTempDirectory("k71-plugin-none").toFile()
        try {
            val service = YtDlpService(httpClient = mockClient(), appDataDir = dir)
            val report = service.loadStartupPlugins()
            assertTrue(report.loaded.isEmpty())
            assertTrue(report.failures.isEmpty())
        } finally {
            dir.deleteRecursively()
        }
    }

    // ------------------------------------------------------------------
    // Item 3a: eg1 all-empty + first-failure-rethrow branches
    // ------------------------------------------------------------------

    private class EmptyNEngine : JsEngine {
        override fun evaluate(script: String): Any? = null
        override fun callFunction(script: String, functionName: String, arg: String): String? =
            if (functionName == "deobfuscate") "SIG" else ""
    }

    private val sigFixtureJs = """
        var XY={ab:function(a,b){a.splice(0,b)},cd:function(a){a.reverse()}};
        var XY2=function(a){a=a.split("");XY[0](a,2);return a.join("")};
    """.trimIndent()

    /**
     * K8.2: the znc leg now runs FIRST (recovered order), so the eg1
     * branch pins supply a fake WebView decipher bridge that returns
     * empty — the znc leg then yields empty (not a failure) and the
     * standalone legs decide the outcome, exactly the branches these
     * pins exist for.
     */
    private class EmptyDecipherBridge : com.snaptube.desktop.extractor.WebViewDecipherBridge {
        override fun isSupported(): Boolean = true
        override suspend fun executeDecipher(
            script: String,
            functionName: String,
            input: String
        ): String? = ""
    }

    private fun nsigManager(js: String, engine: JsEngine, resolver: NFunctionNameResolver): PlayerJsManager =
        PlayerJsManager(
            httpClient = HttpClient(MockEngine { respond(content = js, status = HttpStatusCode.OK) }),
            jsEngine = engine,
            watchPageFetcher = { "" },
            nFunctionNameResolver = resolver,
            webViewDecipherBridge = EmptyDecipherBridge()
        )

    // URL-helper sig function: with the empty bridge above, znc
    // resolves it through b.j, runs the bridge, and yields empty —
    // so in the two pins below the FIRST failure is vd7's resolver,
    // as the pins intend.
    private val urlHelperFixture =
        """var AB=function(a,b,c){var d=new g.Wx(a,true);d.set("alr","yes");return d};"""

    @Test
    fun nsigChainAllEmptyThrowsCanNotDeobfuscate() = runBlocking {
        // Every leg assembles and runs, every run returns empty:
        // vd7 (NF present), iz1 (XYZ _w8_ present), t2d (split/join present).
        val js = sigFixtureJs + "\n" + """
            var NF=function(a){return a};
            ;XYZ=function(a){var b=1;return "p_w8_"+a}
            z}b=a.split("")} w}return b.join("")}
        """.trimIndent()
        val manager = nsigManager(js, EmptyNEngine(), NFunctionNameResolver { _, _ -> "NF" })
        val e = runCatching {
            manager.decipherNParam("https://www.youtube.com/s/player/x/player.js", "abc")
        }.exceptionOrNull()
        assertTrue(e is PlayerJsException, "expected PlayerJsException, got $e")
        assertEquals("can not deobfuscate param", e?.message)
    }

    @Test
    fun nsigChainRethrowsFirstFailureVerbatim() = runBlocking {
        val first = PlayerJsException("first-boom-marker")
        val manager = nsigManager(
            sigFixtureJs + "\n" + urlHelperFixture,
            EmptyNEngine(),
            NFunctionNameResolver { _, _ -> throw first }
        )
        val e = runCatching {
            manager.decipherNParam("https://www.youtube.com/s/player/y/player.js", "abc")
        }.exceptionOrNull()
        assertTrue(e is PlayerJsException, "expected PlayerJsException, got $e")
        assertEquals("first-boom-marker", e?.message)
    }

    @Test
    fun nsigChainWrapsNonPlayerFirstFailure() = runBlocking {
        val manager = nsigManager(
            sigFixtureJs + "\n" + urlHelperFixture,
            EmptyNEngine(),
            NFunctionNameResolver { _, _ -> throw IllegalStateException("generic-first") }
        )
        val e = runCatching {
            manager.decipherNParam("https://www.youtube.com/s/player/z/player.js", "abc")
        }.exceptionOrNull()
        assertTrue(e is PlayerJsException, "expected PlayerJsException, got $e")
        assertEquals("deobfuscated fail", e?.message)
        assertEquals("generic-first", e?.cause?.message)
    }

    // ------------------------------------------------------------------
    // Item 3b + Item 4: env-flag parsing and the shipped construction
    // ------------------------------------------------------------------

    @Test
    fun availabilityGateEnvParsing() {
        assertEquals(false, YtDlpService.availabilityGateEnabledFromEnv("false"))
        assertEquals(false, YtDlpService.availabilityGateEnabledFromEnv("FALSE"))
        assertEquals(true, YtDlpService.availabilityGateEnabledFromEnv(null))
        assertEquals(true, YtDlpService.availabilityGateEnabledFromEnv("true"))
        assertEquals(true, YtDlpService.availabilityGateEnabledFromEnv(""))
    }

    @Test
    fun availabilityGateOffInShippedConstructionSkipsTheChecker() = runBlocking {
        val checkerCalls = AtomicInteger(0)
        val checkerClient = HttpClient(MockEngine {
            checkerCalls.incrementAndGet()
            respond(content = "ok", status = HttpStatusCode.OK)
        })
        val dir = Files.createTempDirectory("k71-gate").toFile()
        try {
            val service = YtDlpService(
                httpClient = mockClient(),
                appDataDir = dir,
                availabilityGateEnabled = false,
                availabilityCheckerOverride = AvailabilityChecker(checkerClient)
            )
            assertEquals(false, service.availabilityGateEnabled)
            // The result itself is environment-dependent (yt-dlp may or
            // may not exist on the runner); what this pins is that the
            // gate — and therefore the checker — is never consulted.
            service.extractInfo("https://example.com/video.mp4")
            assertEquals(0, checkerCalls.get(), "gate off must not consult the checker")
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun poTokenPrefGateEnvParsingAndShippedConstruction() {
        assertEquals(false, YtDlpService.poTokenEnabledFromEnv("false"))
        assertEquals(false, YtDlpService.poTokenEnabledFromEnv("False"))
        assertEquals(true, YtDlpService.poTokenEnabledFromEnv(null))
        assertEquals(true, YtDlpService.poTokenEnabledFromEnv("true"))
        val dir = Files.createTempDirectory("k71-pot-pref").toFile()
        try {
            val off = YtDlpService(httpClient = mockClient(), appDataDir = dir, playerPotEnabled = false)
            assertEquals(false, off.playerPotEnabled)
            val on = YtDlpService(httpClient = mockClient(), appDataDir = dir)
            assertEquals(true, on.playerPotEnabled, "default stays true")
        } finally {
            dir.deleteRecursively()
        }
    }

    // ------------------------------------------------------------------
    // Item 3c: C1 recommended-POT skip (provider-null + recommended)
    // ------------------------------------------------------------------

    @Test
    fun recommendedPotSkipsWhenProviderReturnsNull() = runBlocking {
        val extractor = YouTubeExtractor(httpClient = mockClient(), poTokenProvider = null)
        val context = PageContext(url = "https://www.youtube.com/watch?v=abc123")
        // Provider-null is modelled by a mint returning null (the
        // extractor's provider-null case delegates to exactly this).
        val viaNullProvider = extractor.obtainPlayerPot(
            required = false, recommended = true, configName = "TEST",
            mint = { null }, context = context, visitorData = "vd"
        )
        assertNull(viaNullProvider, "recommended + null mint must skip, not fail")
        // A mint that throws also skips for recommended clients:
        val viaThrowingMint = extractor.obtainPlayerPot(
            required = false, recommended = true, configName = "TEST",
            mint = { throw RuntimeException("mint boom") },
            context = context, visitorData = "vd"
        )
        assertNull(viaThrowingMint)
        // And the pre-mint logged-in rejection is also a skip here:
        val viaLoggedIn = extractor.obtainPlayerPot(
            required = false, recommended = true, configName = "TEST",
            mint = { "tok" }, context = context.copy(loggedIn = true), visitorData = "vd"
        )
        assertNull(viaLoggedIn)
        // Contrast: the same null mint is FATAL for a required client.
        val requiredFailure = runCatching {
            extractor.obtainPlayerPot(
                required = true, recommended = false, configName = "TEST",
                mint = { null }, context = context, visitorData = "vd"
            )
        }.exceptionOrNull()
        assertTrue(
            requiredFailure is ExtractionException,
            "required + null mint must fail fatally, got $requiredFailure"
        )
    }

    // ------------------------------------------------------------------
    // Item 3d: breaker TRIP persists through the file store
    // ------------------------------------------------------------------

    @Test
    fun breakerTripPersistsThroughFileStoreAcrossInstances() {
        val dir = Files.createTempDirectory("k71-breaker").toFile()
        try {
            val file = File(dir, "po-token-breaker.state")
            val first = PoTokenFailureBreaker(FilePoTokenBreakerStore(file))
            repeat(PoTokenFailureBreaker.MINT_FAILURE_LIMIT) {
                first.recordFailure(PoTokenFailureBreaker.Stage.MINT)
            }
            assertTrue(first.isTripped())
            // A FRESH breaker over a FRESH store instance on the same
            // file must see the trip (not merely the raw state string):
            val second = PoTokenFailureBreaker(FilePoTokenBreakerStore(file))
            assertTrue(second.isTripped(), "trip must survive across instances")
            assertEquals(PoTokenFailureBreaker.Trip.FAIL_LIMIT, second.currentTrip())
            val e = assertFailsWith<com.snaptube.desktop.extractor.PoTokenException> {
                second.checkAllowed()
            }
            assertEquals(
                com.snaptube.desktop.extractor.PoTokenException.BREAKER_FAIL_LIMIT,
                e.failCode
            )
        } finally {
            dir.deleteRecursively()
        }
    }

    // ------------------------------------------------------------------
    // Item 3e: the 90-minute POT cache expiry arithmetic
    // ------------------------------------------------------------------

    @Test
    fun playerPotCacheExpiresAtNinetyMinuteBoundary() = runBlocking {
        assertEquals(5_400_000L, CachingPlayerPoTokenProvider.EXPIRY_MILLIS)
        var now = 1_000_000L
        var mints = 0
        val delegate = object : PoTokenProvider {
            override suspend fun playerPoToken(
                config: YouTubeClientConfig, visitorData: String
            ): String? {
                mints++
                return "tok-$mints"
            }

            override suspend fun gvsPoToken(
                config: YouTubeClientConfig, videoId: String
            ): com.snaptube.desktop.extractor.PoTokenResult? = null
        }
        val provider = CachingPlayerPoTokenProvider(delegate, clock = { now })
        val config = YouTubeClientConfig.ANDROID_VR
        assertEquals("tok-1", provider.playerPoToken(config, "vd"))
        now += CachingPlayerPoTokenProvider.EXPIRY_MILLIS - 1
        assertEquals("tok-1", provider.playerPoToken(config, "vd"), "1 ms before expiry: cached")
        assertEquals(1, mints)
        now += 1 // exactly at expiry: now < expiry is false -> re-mint
        assertEquals("tok-2", provider.playerPoToken(config, "vd"), "at expiry: re-minted")
        assertEquals(2, mints)
    }

    // ------------------------------------------------------------------
    // Item 3f: B9 call-site integration through the real client path
    // ------------------------------------------------------------------

    @Test
    fun postInnertubeRecordsLastServedEngineThroughRealClientPath() = runBlocking {
        val settingsHtml = """
            <html><script>ytcfg.set({
              "INNERTUBE_API_KEY":"test-api-key",
              "INNERTUBE_CONTEXT":{"clientName":"WEB"},
              "INNERTUBE_CONTEXT_CLIENT_VERSION":"2.20240919.01.00",
              "VISITOR_DATA":"visitor-xyz","GL":"BD","HL":"en"
            });</script></html>
        """.trimIndent()
        val engine = MockEngine { request ->
            if (request.url.encodedPath.startsWith("/youtubei/")) {
                respond(content = """{"ok":true}""", status = HttpStatusCode.OK)
            } else {
                respond(content = settingsHtml, status = HttpStatusCode.OK)
            }
        }
        val client = YouTubeDataAdapterClient(HttpClient(engine))
        assertNull(client.lastServedEngine, "no call yet -> no engine recorded")
        client.browse("FEwhat_to_watch")
        // The scraped settings are the DESKTOP type; the dispatch maps
        // DESKTOP -> WEB, recorded at the postInnertube call site.
        assertEquals(DataEngineKind.WEB, client.lastServedEngine)
    }

    // ------------------------------------------------------------------
    // Item 6 / B5: failure-store consume + success-clears semantics
    // ------------------------------------------------------------------

    private class FakeSuccessExtractor : com.snaptube.desktop.extractor.SiteExtractor {
        override val id: String = "fake-success"
        override fun hostMatches(url: String): Boolean = url.contains("example.com")
        override suspend fun extract(context: PageContext): ExtractedMediaInfo =
            ExtractedMediaInfo(url = context.url, title = "ok")
    }

    @Test
    fun failureStoreDrainIsOneShotAndClearForDropsPending() {
        WebExtractFailureStore.clear()
        val url = "https://example.com/k71-store"
        WebExtractFailureStore.record(url, RuntimeException("boom"))
        assertNotNull(WebExtractFailureStore.drain(url))
        assertNull(WebExtractFailureStore.drain(url), "a surfaced record is consumed")
        WebExtractFailureStore.record(url, RuntimeException("boom2"))
        WebExtractFailureStore.clearFor(url)
        assertNull(WebExtractFailureStore.drain(url), "clearFor drops the pending record")
        WebExtractFailureStore.clear()
    }

    @Test
    fun successfulExtractionClearsPendingFailureRecord() = runBlocking {
        WebExtractFailureStore.clear()
        val url = "https://example.com/k71-clear"
        WebExtractFailureStore.record(url, RuntimeException("stale web failure"))
        val dir = Files.createTempDirectory("k71-clear").toFile()
        try {
            val registry = com.snaptube.desktop.extractor.ExtractorRegistry(
                listOf(FakeSuccessExtractor())
            )
            val service = YtDlpService(
                httpClient = mockClient(),
                appDataDir = dir,
                availabilityGateEnabled = false,
                extractorRegistryOverride = registry
            )
            val result = service.extractInfo(url)
            assertTrue(result.isSuccess, "extraction should succeed: $result")
            assertNull(
                WebExtractFailureStore.drain(url),
                "a success on the same extraction must clear its pending record"
            )
        } finally {
            dir.deleteRecursively()
            WebExtractFailureStore.clear()
        }
    }
}
