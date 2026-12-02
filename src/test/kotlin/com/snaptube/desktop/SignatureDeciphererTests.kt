package com.snaptube.desktop

import com.snaptube.desktop.extractor.JsEngine
import com.snaptube.desktop.extractor.NFunctionExtractor
import com.snaptube.desktop.extractor.NFunctionNameResolver
import com.snaptube.desktop.extractor.PlayerJsDecipherer
import com.snaptube.desktop.extractor.PlayerJsException
import com.snaptube.desktop.extractor.PlayerJsManager
import com.snaptube.desktop.extractor.PlayerScriptAssembler
import com.snaptube.desktop.extractor.RhinoJsEngine
import com.snaptube.desktop.extractor.SigArg
import com.snaptube.desktop.extractor.SigFunctionLocator
import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.model.FormatOption
import com.snaptube.desktop.model.MediaKind
import io.ktor.client.HttpClient
import io.ktor.client.engine.HttpClientEngineBase
import io.ktor.client.engine.HttpClientEngineCapability
import io.ktor.client.engine.HttpClientEngineConfig
import io.ktor.client.engine.HttpResponseData
import io.ktor.client.request.HttpRequestData
import io.ktor.http.Headers
import io.ktor.http.HttpProtocolVersion
import io.ktor.http.HttpStatusCode
import io.ktor.util.date.GMTDate
import io.ktor.utils.io.ByteReadChannel
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertSame
import kotlin.test.assertTrue

/**
 * Wave K2-A tests: sig/nsig deciphering (EXTRACTOR-RE.md §2.4).
 * Network-free: a fake Ktor engine serves synthetic base.js, and a fake
 * [JsEngine] returns canned transforms. The Rhino smoke test runs for real
 * on CI's JVM (Rhino is pure JVM).
 */
class SignatureDeciphererTests {

    private val playerUrl =
        "https://www.youtube.com/s/player/abc123/player_ias.vflset/en_US/base.js"

    // Classic split-based sig function (patterns 6/7 shape) + transform object
    // accessed via bracket notation, as b.h/b.f expect.
    private val sigFixtureJs = """
        var XY={ab:function(a,b){a.splice(0,b)},cd:function(a){a.reverse()}};
        var XY2=function(a){a=a.split("");XY[0](a,2);return a.join("")};
    """.trimIndent()

    private val baseJs = sigFixtureJs + "\n" + """
        var NF=function(a){return a.split("").reverse().join("")};
        var yt={signatureTimestamp:19999};
    """.trimIndent()

    /** Records every script it is asked to run; returns canned transforms. */
    private class FakeJsEngine : JsEngine {
        val scripts = mutableListOf<String>()
        var sigResult = "DECIPHERED"
        var nResult = "n-deciphered"

        override fun evaluate(script: String): Any? {
            scripts += script
            return null
        }

        override fun callFunction(script: String, functionName: String, arg: String): String? {
            scripts += script
            return if (functionName == "deobfuscate") sigResult else nResult
        }
    }

    /** Minimal Ktor engine that serves one fixed body for any request. */
    private class FakeHttpEngine(private val body: String) : HttpClientEngineBase("fake-player-js") {
        override val config: HttpClientEngineConfig = HttpClientEngineConfig()
        override val dispatcher: CoroutineDispatcher = Dispatchers.Default
        override val supportedCapabilities: Set<HttpClientEngineCapability<*>> = emptySet()

        override suspend fun execute(data: HttpRequestData): HttpResponseData =
            HttpResponseData(
                HttpStatusCode.OK,
                GMTDate(),
                Headers.Empty,
                HttpProtocolVersion.HTTP_1_1,
                ByteReadChannel(body.toByteArray(Charsets.UTF_8)),
                data.executionContext
            )

        override fun close() = Unit
    }

    private fun managerWith(
        jsEngine: JsEngine,
        resolver: NFunctionNameResolver = NFunctionNameResolver { _, _ -> "NF" }
    ): PlayerJsManager = PlayerJsManager(
        httpClient = HttpClient(FakeHttpEngine(baseJs)),
        jsEngine = jsEngine,
        watchPageFetcher = { "" },
        nFunctionNameResolver = resolver
    )

    // (a) Locator finds the classic split-based function; the assembler builds
    // a script containing function source + transform object + wrapper.
    @Test
    fun locatorFindsClassicSplitFunctionAndAssemblerBuildsScript() {
        val sig = SigFunctionLocator.locate(sigFixtureJs)
        assertEquals("XY2", sig.funcName)
        assertEquals(listOf(SigArg.Input), sig.args)
        assertFalse(SigFunctionLocator.isUrlHelper(sig))

        val script = PlayerScriptAssembler.buildDeobfuscationScript(sigFixtureJs)
        assertTrue(script.contains("var XY={"), "script should embed the transform object: $script")
        assertTrue(script.contains("XY2=function(a)"), "script should embed the function source: $script")
        assertTrue(
            script.contains("function deobfuscate(a){return XY2(a);}"),
            "script should end with the deobfuscate wrapper: $script"
        )
    }

    // (b) Garbage input -> the source's exact failure message.
    @Test
    fun locatorThrowsExactMessageOnGarbage() {
        val thrown = assertFailsWith<PlayerJsException> {
            SigFunctionLocator.locate("garbage !!! no decipher function here")
        }
        assertEquals(
            "Could not find deobfuscation function with any of the known patterns",
            thrown.message
        )
    }

    // (c) URL_HELPER fixture (pattern 1 shape) -> the assembler refuses with
    // the source's exact WebView-required message.
    @Test
    fun urlHelperSignatureIsRefusedStandalone() {
        val js = """var AB=function(a,b,c){var d=new g.Wx(a,true);d.set("alr","yes");return d};"""
        val sig = SigFunctionLocator.locate(js)
        assertEquals("AB", sig.funcName)
        assertTrue(SigFunctionLocator.isUrlHelper(sig))

        val thrown = assertFailsWith<PlayerJsException> {
            PlayerScriptAssembler.buildDeobfuscationScript(js)
        }
        assertEquals(
            "URL helper sig format requires WebView execution, not standalone JS",
            thrown.message
        )
    }

    // (d) FunctionExtractor: params/body extraction + brace-balance truncation.
    @Test
    fun functionExtractorBraceBalance() {
        // Balance truncation stops at the matching close, ignoring trailing text.
        assertEquals(
            "{a{b}c}",
            PlayerScriptAssembler.truncateAtBraceBalance("{a{b}c}extra")
        )

        val (params, body) = NFunctionExtractor.extractFunctionParts(
            "var NF=function(a){return a}", "NF"
        )
        assertEquals("a", params)
        assertEquals("{return a}", body)
        assertEquals(
            "NF=function(a){return a}",
            NFunctionExtractor.extractFunction("var NF=function(a){return a}", "NF")
        )

        // Faithful quirk of the source: the body group is lazy (\{.*?\}), so a
        // body whose first closing brace is an inner one is truncated there,
        // and the balance pass (which never reaches 0) returns it unchanged.
        assertEquals(
            "NF=function(a){if(a){a=a+\"!\"}",
            NFunctionExtractor.extractFunction("NF=function(a){if(a){a=a+\"!\"};return a}", "NF")
        )

        val notFound = assertFailsWith<NFunctionExtractor.FunctionNotFoundException> {
            NFunctionExtractor.extractFunction("var NF=function(a){return a}", "ZZ")
        }
        assertEquals("Could not find JS function \"ZZ\"", notFound.message)
    }

    // (e) Full decipher pass with fake engines: cipher format gets sig
    // appended and n rewritten; a no-cipher format is untouched.
    @Test
    fun deciphererRewritesSigAndN() = runBlocking {
        val decipherer = PlayerJsDecipherer(managerWith(FakeJsEngine()))

        val cipherFormat = FormatOption(
            formatId = "137",
            title = "720p (MP4)",
            group = MediaKind.VIDEO,
            container = "mp4",
            height = 720,
            signatureCipher = "s=ABC&sp=sig&url=" +
                "https%3A%2F%2Frr.example%2Fvideoplayback%3Fitag%3D137%26n%3Dxyz",
            signatureParameter = "sig",
            encryptedSignature = "ABC",
            playerUrl = playerUrl,
            requiresDecipher = true,
            downloadUrl = null,
            playUrl = null
        )
        val plainFormat = FormatOption(
            formatId = "140",
            title = "M4A 128kbps",
            group = MediaKind.AUDIO,
            container = "m4a",
            downloadUrl = "https://rr.example/videoplayback?itag=140",
            playUrl = "https://rr.example/videoplayback?itag=140"
        )
        val info = ExtractedMediaInfo(
            url = "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            title = "fixture",
            allFormats = listOf(cipherFormat, plainFormat)
        )

        val result = decipherer.decipherFormats(info)
        val deciphered = result.allFormats[0]
        assertFalse(deciphered.requiresDecipher)
        val url = deciphered.downloadUrl
        assertTrue(url != null && url.startsWith("https://rr.example/videoplayback?itag=137"), "base url kept: $url")
        assertTrue(url!!.contains("sig=DECIPHERED"), "deciphered sig appended: $url")
        assertTrue(url.contains("n=n-deciphered"), "n param rewritten: $url")
        assertFalse(url.contains("xyz"), "obfuscated n gone: $url")
        assertEquals(url, deciphered.playUrl)

        assertSame(plainFormat, result.allFormats[1])
    }

    // (f) Rhino smoke test on the real engine (runs on CI's JVM).
    @Test
    fun rhinoEngineSmoke() {
        val engine = RhinoJsEngine()
        val result = engine.callFunction(
            "function deobfuscate(a){return a.split('').reverse().join('')}",
            "deobfuscate",
            "abc"
        )
        assertEquals("cba", result)
    }

    // (g) Manager extracts + caches the signature timestamp from base.js.
    @Test
    fun managerExtractsSignatureTimestamp() = runBlocking {
        val manager = managerWith(FakeJsEngine())
        assertEquals(19999L, manager.signatureTimestamp(playerUrl))
        assertEquals(19999L, manager.signatureTimestamp(playerUrl))
    }
}
