package com.snaptube.desktop

import com.snaptube.desktop.extractor.JsEngine
import com.snaptube.desktop.extractor.NFunctionExtractor
import com.snaptube.desktop.extractor.NFunctionNameResolver
import com.snaptube.desktop.extractor.PatternNFunctionNameResolver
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
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.http.HttpStatusCode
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

    private fun managerWith(
        jsEngine: JsEngine,
        resolver: NFunctionNameResolver = NFunctionNameResolver { _, _ -> "NF" }
    ): PlayerJsManager = PlayerJsManager(
        httpClient = HttpClient(MockEngine { respond(content = baseJs, status = HttpStatusCode.OK) }),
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

    // (h) Direct unit tests for the l9d-based resolver
    // (PatternNFunctionNameResolver, the K5 port of o/l9d.java from the
    // audit artifacts: jadx-extractor-sources/filtered/classes4/o/l9d.java).
    // Each fixture is shaped against the recovered l9d.d semantics:
    // the l9d.c legacy-marker gate runs first, then the 8 l9d.d patterns
    // are tried in table order; a two-group winner resolves group 1 as a
    // `var <name> = [...]` array and returns element group 2, while the
    // one-group pattern (pattern 5) returns group 1 directly. The
    // sigFuncName argument is unused by l9d.b, as the differing names
    // passed below demonstrate.

    private fun resolveN(js: String, sigName: String = "SIGFUNC"): String? =
        PatternNFunctionNameResolver.resolve(js, sigName)

    @Test
    fun l9dLegacyMarkerGateRejectsPlayerCodeWithoutMarkers() {
        for (js in listOf("", "var x=1;var y=x+1;")) {
            val thrown = assertFailsWith<PlayerJsException> { resolveN(js) }
            assertEquals(
                "skip legacy n function patterns: legacy markers absent in player code",
                thrown.message
            )
        }
        // hasLegacyMarker (l9d.d over the l9d.c list): each marker alone
        // opens the gate, unrelated code does not.
        assertTrue(PatternNFunctionNameResolver.hasLegacyMarker("""var a="nn"[0];"""))
        assertTrue(PatternNFunctionNameResolver.hasLegacyMarker("""var a="n"[0];"""))
        assertTrue(PatternNFunctionNameResolver.hasLegacyMarker("""var a=String.fromCharCode(110);"""))
        assertTrue(PatternNFunctionNameResolver.hasLegacyMarker("""x.get("n"))&&(y);"""))
        assertFalse(PatternNFunctionNameResolver.hasLegacyMarker("var x=1;"))
        assertFalse(PatternNFunctionNameResolver.hasLegacyMarker(""))
    }

    @Test
    fun l9dMarkerPresentButNoPatternMatchesIsWrapped() {
        val thrown = assertFailsWith<PlayerJsException> {
            resolveN("""var z="nn"[0];var nothing=1;""")
        }
        assertEquals(
            "Could not find deobfuscation function with any of the known patterns " +
                "in the base JavaScript player code",
            thrown.message
        )
    }

    // l9d pattern 1: null)&&(b=ARR[idx](x) — array-indexed form.
    @Test
    fun l9dPattern1ArrayIndexed() {
        val js = """var m="nn"[0];null)&&(b=NFARR[1](q);var NFARR=[zero,chosenOne,two];"""
        assertEquals("chosenOne", resolveN(js))
        assertEquals("chosenOne", resolveN(js, sigName = "ANOTHER_SIG"))
    }

    // l9d pattern 2: &&(b="nn"[...],c=a.get(b))&&(c=ARR[idx](x).
    @Test
    fun l9dPattern2GetFormArrayIndexed() {
        val js = """var z="nn"[0];&&(b="nn"[xyz],c=a.get(b))&&(c=NARR[1](q));var NARR=[first,chosenTwo,third];"""
        assertEquals("chosenTwo", resolveN(js))
    }

    // l9d pattern 3: f(x),a=b.c[d]||null)&&(a=ARR[idx](.
    @Test
    fun l9dPattern3NullFallbackArrayIndexed() {
        val js = """var z="nn"[0];aa(bb),cc=dd.ee[ff]||null)&&(cc=FNARR[2](q);var FNARR=[a0,b1,chosenThree];"""
        assertEquals("chosenThree", resolveN(js))
    }

    // l9d pattern 4: a="nn"[+b.c],d(e),f=g.h[i]||null)&&(ff=ARR[idx](.
    // Note: pattern 3's substring (the d(e),f=g.h[i]||null)&&(…) tail)
    // also matches this shape and is tried first, but it captures the
    // same candidate array and index as pattern 4, so the resolved name
    // is identical either way; the fixture pins the pattern-4 shape's
    // outcome through resolve().
    @Test
    fun l9dPattern4NnIndexedForm() {
        val js = """a="nn"[+b.c],d(e),f=g.h[i]||null)&&(ff=ARR4[1](q);var ARR4=[x,chosenFour,y];"""
        assertEquals("chosenFour", resolveN(js))
    }

    // l9d pattern 5: a="nn"[+b.c],d=e.get(f))…||NAME("") — the only
    // one-group pattern, so group 1 is returned directly (no array).
    @Test
    fun l9dPattern5SingleGroupDirectReturn() {
        val js = """a="nn"[+b.c],d=e.get(f))junk||chosenFive("");"""
        assertEquals("chosenFive", resolveN(js))
    }

    // l9d pattern 6: a="nn"[+b.c],d=e.get(f))&&(d=ARR[idx](x).
    @Test
    fun l9dPattern6NnGetFormArrayIndexed() {
        val js = """a="nn"[+b.c],d=e.get(f))&&(d=ARR6[2](q);var ARR6=[x,y,chosenSix];"""
        assertEquals("chosenSix", resolveN(js))
    }

    // l9d pattern 7: (a=String.fromCharCode(110),b=c.get(d))&&(e=ARR[idx](x).
    @Test
    fun l9dPattern7FromCharCodeArrayIndexed() {
        val js = """(a=String.fromCharCode(110),b=c.get(d))&&(e=ARR7[1](q);var ARR7=[x,chosenSeven];"""
        assertEquals("chosenSeven", resolveN(js))
    }

    // l9d pattern 8: .get("n"))&&(y=ARR[idx](x) — its prefix is itself
    // one of the legacy markers.
    @Test
    fun l9dPattern8GetNArrayIndexed() {
        val js = """x.get("n"))&&(y=ARR8[0](q);var ARR8=[chosenEight,z];"""
        assertEquals("chosenEight", resolveN(js))
    }

    // A winning pattern whose array index is out of range fails through
    // l9d.b's wrap, with the source's exact message.
    @Test
    fun l9dArrayIndexOutOfBoundsIsWrapped() {
        val thrown = assertFailsWith<PlayerJsException> {
            resolveN("""var z="nn"[0];null)&&(b=NFARR[9](q);var NFARR=[zero,one];""")
        }
        assertEquals(
            "Could not find deobfuscation function with any of the known patterns " +
                "in the base JavaScript player code",
            thrown.message
        )
    }

    // ------------------------------------------------------------------
    // K7-A1: the recovered eg1 chain (eg1 -> znc -> vd7 -> iz1 -> t2d)
    // ------------------------------------------------------------------

    @Test
    fun ne8PreambleExtractsNamedSplitVariable() {
        val js = """"use strict"; var AB = "p,q".split(","); var other = 1;"""
        val preamble = com.snaptube.desktop.extractor.Ne8Preamble.extract(js)
        assertEquals("AB", preamble?.name)
        assertEquals("""var AB = "p,q".split(",")""", preamble?.code)
    }

    @Test
    fun ne8AssemblePrependsPreambleAndStripsGuard() {
        val js = """"use strict"; var AB = "p,q".split(",");"""
        val assembled = """NF=function(a){var b=1;if(typeof zz==="undefined")return a;return b}"""
        val out = com.snaptube.desktop.extractor.Ne8Preamble
            .assemble(listOf("a"), assembled, js)
        assertTrue(out.startsWith("""var AB = "p,q".split(",");"""), "preamble first: $out")
        assertTrue(out.contains("NF=function(a)"), "definition kept: $out")
        assertFalse(out.contains("typeof zz"), "guard stripped: $out")
    }

    @Test
    fun dlpResolverFallsBackToPlayerPattern() {
        // No legacy markers: iz1.f's gate fails, so g() falls through
        // to h() — the D pattern finds the `_w8_`-referencing function.
        val js = """;XYZ=function(a){var b=1;return "p_w8_"+a}"""
        val name = com.snaptube.desktop.extractor.DlpNFunctionNameResolver
            .resolve(js, "someSig")
        assertEquals("XYZ", name)
    }

    @Test
    fun descrambleNSigExtractsScript() {
        val js = """xx}b=a.split("")}yy}return b.join("")}zz"""
        val script = com.snaptube.desktop.extractor.DescrambleNSig.extractScript(js)
        assertTrue(
            script.startsWith("descramble_nsig=function(a){var b=a.split"),
            "script: $script"
        )
    }

    @Test
    fun chainFallsThroughToDescrambleLeg() = runBlocking {
        // Player JS with a locatable sig function and a t2d-shaped
        // n-function, but NO legacy (vd7) markers and NO `_w8_` (iz1)
        // function: the chain must reach the t2d leg.
        val js = sigFixtureJs +
            """ z}b=a.split("")} w}return b.join("")}"""
        val engine = FakeJsEngine()
        val manager = PlayerJsManager(
            httpClient = HttpClient(MockEngine {
                respond(content = js, status = HttpStatusCode.OK)
            }),
            jsEngine = engine,
            watchPageFetcher = { "" },
            nFunctionNameResolver = com.snaptube.desktop.extractor.PatternNFunctionNameResolver
        )
        val out = manager.decipherNParam("https://www.youtube.com/s/player/x/player.js", "abc")
        assertEquals("n-deciphered", out)
        assertTrue(
            engine.scripts.any { it.contains("descramble_nsig=function") },
            "t2d script must reach the engine: ${engine.scripts}"
        )
    }
}
