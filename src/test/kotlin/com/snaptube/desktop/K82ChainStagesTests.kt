package com.snaptube.desktop

import com.snaptube.desktop.extractor.DeobfuscationInput
import com.snaptube.desktop.extractor.DescrambleNsigLeg
import com.snaptube.desktop.extractor.Eg1NsigChain
import com.snaptube.desktop.extractor.JsEngine
import com.snaptube.desktop.extractor.JsFuncSignature
import com.snaptube.desktop.extractor.L9dPatternException
import com.snaptube.desktop.extractor.L9dSourceExtraction
import com.snaptube.desktop.extractor.NFunctionNameResolver
import com.snaptube.desktop.extractor.NsigSupplierLeg
import com.snaptube.desktop.extractor.Oe8Scripts
import com.snaptube.desktop.extractor.PlayerJsException
import com.snaptube.desktop.extractor.RhinoJsEngine
import com.snaptube.desktop.extractor.SigArg
import com.snaptube.desktop.extractor.TemplateNsigLeg
import com.snaptube.desktop.extractor.TemplateScriptAssembly
import com.snaptube.desktop.extractor.UrlHelperClassExtractor
import com.snaptube.desktop.extractor.WebViewDecipherBridge
import com.snaptube.desktop.extractor.WebViewDecipherException
import com.snaptube.desktop.extractor.WebViewDecipherScript
import com.snaptube.desktop.extractor.Xr5Tokenizer
import com.snaptube.desktop.extractor.Yf5
import com.snaptube.desktop.extractor.YmcFailureClassification
import com.snaptube.desktop.extractor.Zf5Stage
import com.snaptube.desktop.extractor.ZncWebViewLeg
import kotlinx.coroutines.runBlocking
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertSame
import kotlin.test.assertTrue

/**
 * Wave K8.2 tests: the recovered nsig stages as separate units —
 * oe8 script builders, yf5.a verbatim (+ the xr5 tokenizer minimum),
 * l9d.a, b.j, zf5 compile/execute classification, the template legs'
 * recovered a.a() pipeline + failure caching, the znc WebView leg
 * against a FAKE bridge, and the eg1 supplier structure (type names
 * + order).
 */
class K82ChainStagesTests {

    // ------------------------------------------------------------------
    // oe8 — exact wrapper shapes
    // ------------------------------------------------------------------

    private val trailerJs = "CODE})(_yt_player);"

    @Test
    fun oe8PlainWrapperExposesFunctionBeforeTrailer() {
        assertEquals(
            "CODEwindow.NF=NF;})(_yt_player);",
            Oe8Scripts.plain(trailerJs, "NF")
        )
    }

    @Test
    fun oe8UrlHelperWrapperInjectsNDeobfuscateExactly() {
        val expected = "CODE\nwindow.__n_deobfuscate=function(input){\n" +
            "  var url='https://www.youtube.com/videoplayback?n='+encodeURIComponent(String(input));\n" +
            "  var h=new g.Wx(url,true);\n" +
            "  return h.get('n');\n" +
            "};})(_yt_player);"
        assertEquals(expected, Oe8Scripts.urlHelper(trailerJs, "g.Wx"))
    }

    @Test
    fun oe8SigUrlHelperWrapperInjectsSigDeobfuscateExactly() {
        val expected = "CODE\nwindow.__sig_deobfuscate=function(input){\n" +
            "  var h=SF('https://www.youtube.com/videoplayback','signature',String(input));\n" +
            "  return h.get('signature');\n" +
            "};})(_yt_player);"
        assertEquals(expected, Oe8Scripts.sigUrlHelper(trailerJs, "SF"))
    }

    @Test
    fun oe8WithoutTrailerLeavesScriptUnchanged() {
        val js = "var x=1;"
        assertEquals(js, Oe8Scripts.plain(js, "NF"))
        assertEquals(js, Oe8Scripts.urlHelper(js, "g.Wx"))
    }

    // ------------------------------------------------------------------
    // yf5.a — verbatim needle skipping + brace balance via xr5
    // ------------------------------------------------------------------

    @Test
    fun yf5SkipsOccurrencePrecededByLetter() {
        // The first "NF=function" (index 3) is preceded by 'x' (a
        // letter) and is skipped; the real definition follows.
        val js = """zzxNF=function(a){return 1}; NF=function(a){return a+"}"}"""
        assertEquals("""(a){return a+"}"}""", Yf5.extract(js, "NF=function"))
    }

    @Test
    fun yf5SkipsOccurrencesPrecededByDotAmpersandUnderscoreDigit() {
        for (prefix in listOf(".", "&", "_", "9")) {
            val js = """a${prefix}NF=function(a){bad} NF=function(a){good}"""
            assertEquals("(a){good}", Yf5.extract(js, "NF=function"), "prefix $prefix")
        }
    }

    @Test
    fun yf5NeedleAbsentThrowsStartNotFound() {
        val e = assertFailsWith<PlayerJsException> { Yf5.extract("var x=1;", "NF=function") }
        assertEquals("Start not found", e.message)
    }

    @Test
    fun yf5UnbalancedBracesThrowMatchingBraces() {
        val e = assertFailsWith<PlayerJsException> {
            Yf5.extract("NF=function(a){return a;", "NF=function")
        }
        assertEquals("Could not find matching braces", e.message)
    }

    @Test
    fun yf5BracesInsideStringsRegexAndCommentsDoNotCount() {
        val js = """NF=function(a){var s="{";var r=/\}/;/* } */return a}"""
        assertEquals(
            """(a){var s="{";var r=/\}/;/* } */return a}""",
            Yf5.extract(js, "NF=function")
        )
    }

    @Test
    fun xr5UnmatchedClosingBraceMessage() {
        val tokenizer = Xr5Tokenizer("}")
        val e = assertFailsWith<PlayerJsException> { tokenizer.next() }
        assertEquals("unmatched closing brace at 0", e.message)
    }

    @Test
    fun xr5UnmatchedClosingParenMessageKeepsSourceTypo() {
        val tokenizer = Xr5Tokenizer(")")
        val e = assertFailsWith<PlayerJsException> { tokenizer.next() }
        assertEquals("unmached closing paren at 0", e.message)
    }

    // ------------------------------------------------------------------
    // l9d.a — primary (yf5) path, fallback (validate) path
    // ------------------------------------------------------------------

    private val zf5Rhino = Zf5Stage(RhinoJsEngine())

    @Test
    fun l9dPrimaryExtractsViaYf5() {
        val js = """var NF=function(a){return a.split("").reverse().join("")};"""
        assertEquals(
            """NF=function(a){return a.split("").reverse().join("")};""",
            L9dSourceExtraction.extract(js, "NF", zf5Rhino)
        )
    }

    @Test
    fun l9dFallbackBuildsValidatedFunction() {
        // No "NF=function" needle ("NF= function" defeats e()), but
        // the classic split/join body (inner block, then
        // `return b.join("")}`) matches f()'s pattern; the rebuilt
        // candidate is compile-validated via l9d.g/zf5.a.
        val js = """NF= function(a){b=a.split("");if(b){b=b}return b.join("")};"""
        assertEquals(
            """function NF(a){b=a.split("");if(b){b=b}return b.join("")};""",
            L9dSourceExtraction.extract(js, "NF", zf5Rhino)
        )
    }

    @Test
    fun l9dFallbackNoMatchThrowsPatternException() {
        assertFailsWith<L9dPatternException> {
            L9dSourceExtraction.extractFallback("var x=1;", "NF", zf5Rhino)
        }
    }

    @Test
    fun l9dValidateWrapsCompileFailure() {
        val e = assertFailsWith<PlayerJsException> {
            L9dSourceExtraction.validate("function NF(a){", zf5Rhino)
        }
        assertEquals("validateFunction fail", e.message)
        assertTrue(e.cause is Zf5Stage.CompileFailure)
    }

    // ------------------------------------------------------------------
    // b.j — URL-helper class extraction
    // ------------------------------------------------------------------

    private val urlHelperJs =
        """var AB=function(a,b,c){var d=new g.Wx(a,true);d.set("alr","yes");return d};"""

    @Test
    fun urlHelperClassExtractedFromKnownSignature() {
        val sig = JsFuncSignature("AB", listOf(SigArg.UrlHelper))
        assertEquals("g.Wx", UrlHelperClassExtractor.extract(urlHelperJs, sig))
    }

    @Test
    fun urlHelperClassResolvedViaLocatorWhenSignatureUnknown() {
        assertEquals("g.Wx", UrlHelperClassExtractor.extract(urlHelperJs, null))
    }

    @Test
    fun urlHelperClassNullForNonHelperSignature() {
        val sig = JsFuncSignature("AB", listOf(SigArg.Input))
        assertEquals(null, UrlHelperClassExtractor.extract(urlHelperJs, sig))
    }

    // ------------------------------------------------------------------
    // zf5 stage — compile classified distinctly from execution
    // ------------------------------------------------------------------

    @Test
    fun zf5CompileFailureIsDistinctFromExecutionFailure() {
        assertFailsWith<Zf5Stage.CompileFailure> {
            zf5Rhino.compile("function broken(a){")
        }

        assertFailsWith<Zf5Stage.ExecutionFailure> {
            zf5Rhino.execute("var x=1;", "missingFn", "v")
        }
        // And a clean compile + execute round-trip.
        zf5Rhino.compile("function ok(a){return a}")
        assertEquals("v", zf5Rhino.execute("function ok(a){return a}", "ok", "v"))
    }

    // ------------------------------------------------------------------
    // Template legs — recovered a.a() pipeline + a.c failure caching
    // ------------------------------------------------------------------

    /** Engine that records scripts and returns a fixed transform. */
    private class RecordingEngine : JsEngine {
        val scripts = mutableListOf<String>()
        var result: String? = "OUT"
        override fun evaluate(script: String): Any? = null
        override fun callFunction(script: String, functionName: String, arg: String): String? {
            scripts += script
            return result
        }
    }

    @Test
    fun templateLegRunsRecoveredPipelineShape() = runBlocking {
        // Player JS carries a ne8 preamble; the assembled script must
        // be preamble + the l9d.a candidate (NOT a rebuilt definition).
        val js = """"use strict"; var AB = "p,q".split(",");""" +
            """var NF=function(a){return a};"""
        val engine = RecordingEngine()
        val leg = TemplateNsigLeg("new_pipe", Zf5Stage(engine)) { "NF" }
        val out = leg.deobfuscate(DeobfuscationInput(js, null), "in")
        assertEquals("OUT", out)
        assertEquals(1, engine.scripts.size)
        val script = engine.scripts.single()
        assertTrue(script.startsWith("""var AB = "p,q".split(","); NF=function(a){return a};"""), "script: $script")
        assertEquals("NF", leg.resolvedName)
        assertEquals(script, leg.assembledScript)
    }

    @Test
    fun templateAssemblyFallsBackToCandidateOnExtractionFailure() {
        // The candidate is the l9d.f shape ("function NF…"), which
        // FunctionExtractor.a cannot match — a.d returns the candidate.
        val candidate = """function NF(a){b=a.split("");return b.join("");}"""
        assertEquals(candidate, TemplateScriptAssembly.assemble("NF", candidate, "var x=1;"))
    }

    @Test
    fun templateLegCachesBuildFailureAndRethrows() = runBlocking {
        val boom = PlayerJsException("resolve-boom")
        var calls = 0
        val leg = TemplateNsigLeg("new_pipe", Zf5Stage(RecordingEngine())) {
            calls++
            throw boom
        }
        val input = DeobfuscationInput("var x=1;", null)
        val first = assertFailsWith<PlayerJsException> { leg.deobfuscate(input, "v") }
        val second = assertFailsWith<PlayerJsException> { leg.deobfuscate(input, "v") }
        assertSame(boom, first)
        assertSame(boom, second)
        assertEquals(1, calls, "resolver must run once; the failure is cached (a.c)")
    }

    @Test
    fun templateLegWrapsGenericBuildFailureButRethrowsOriginal() = runBlocking {
        val generic = IllegalStateException("generic-build")
        val leg = TemplateNsigLeg("dlp", Zf5Stage(RecordingEngine())) { throw generic }
        val input = DeobfuscationInput("var x=1;", null)
        val first = assertFailsWith<IllegalStateException> { leg.deobfuscate(input, "v") }
        assertSame(generic, first)
        // Later calls rethrow the CACHED ParsingException wrap (a.c).
        val second = assertFailsWith<PlayerJsException> { leg.deobfuscate(input, "v") }
        assertEquals(
            "Could not get throttling parameter deobfuscation JavaScript function",
            second.message
        )
        assertSame(generic, second.cause)
    }

    @Test
    fun descrambleLegCachesBuildFailure() = runBlocking {
        val leg = DescrambleNsigLeg(Zf5Stage(RecordingEngine()))
        val input = DeobfuscationInput("no descramble body here", null)
        val first = assertFailsWith<PlayerJsException> { leg.deobfuscate(input, "v") }
        val second = assertFailsWith<PlayerJsException> { leg.deobfuscate(input, "v") }
        assertEquals("Failed to extract n-token decipher algorithm", first.message)
        assertSame(first, second)
    }

    // ------------------------------------------------------------------
    // znc — the WebView leg against a FAKE bridge
    // ------------------------------------------------------------------

    /** Records every bridge call; behaviour is scriptable per test. */
    private class FakeDecipherBridge(
        var behaviour: (script: String, fn: String, input: String) -> String? = { _, _, _ -> "WV-OUT" }
    ) : WebViewDecipherBridge {
        data class Call(val script: String, val functionName: String, val input: String)

        val calls = mutableListOf<Call>()
        override fun isSupported(): Boolean = true
        override suspend fun executeDecipher(
            script: String,
            functionName: String,
            input: String
        ): String? {
            calls += Call(script, functionName, input)
            return behaviour(script, functionName, input)
        }
    }

    private val plainPlayerJs =
        """var NF=function(a){return a};var tail=1;})(_yt_player);"""

    @Test
    fun zncPlainPathBuildsOe8AScriptAndCachesName() = runBlocking {
        val bridge = FakeDecipherBridge()
        val leg = ZncWebViewLeg(bridge, NFunctionNameResolver { _, _ -> "NF" })
        val input = DeobfuscationInput(plainPlayerJs, null)

        assertEquals("WV-OUT", leg.deobfuscate(input, "n1"))
        assertEquals(1, bridge.calls.size)
        assertEquals(
            "var NF=function(a){return a};var tail=1;window.NF=NF;})(_yt_player);",
            bridge.calls[0].script
        )
        assertEquals("NF", bridge.calls[0].functionName)
        assertEquals("n1", bridge.calls[0].input)
        assertEquals("NF", leg.resolvedName)
        assertFalse(leg.urlHelperMode)

        // Cached name: the second call passes the EMPTY script, as
        // znc does (its strB stays "" on the cached path).
        assertEquals("WV-OUT", leg.deobfuscate(input, "n2"))
        assertEquals("", bridge.calls[1].script)
        assertEquals("NF", bridge.calls[1].functionName)
    }

    @Test
    fun zncUrlHelperFallbackBuildsOe8BScript() = runBlocking {
        val bridge = FakeDecipherBridge()
        // Legacy resolver yields nothing → b.j URL-helper fallback.
        val leg = ZncWebViewLeg(bridge, NFunctionNameResolver { _, _ -> null })
        val js = urlHelperJs + "})(_yt_player);"
        val sig = JsFuncSignature("AB", listOf(SigArg.UrlHelper))
        val out = leg.deobfuscate(DeobfuscationInput(js, sig), "n1")
        assertEquals("WV-OUT", out)
        assertEquals("__n_deobfuscate", bridge.calls.single().functionName)
        assertTrue(
            bridge.calls.single().script.contains("window.__n_deobfuscate=function(input){"),
            "script: ${bridge.calls.single().script}"
        )
        assertTrue(bridge.calls.single().script.contains("var h=new g.Wx(url,true);"))
        assertEquals("__n_deobfuscate", leg.resolvedName)
        assertTrue(leg.urlHelperMode)
    }

    @Test
    fun zncBothApproachesFailThrowsParseFail() = runBlocking {
        val leg = ZncWebViewLeg(FakeDecipherBridge(), NFunctionNameResolver { _, _ -> null })
        val e = assertFailsWith<PlayerJsException> {
            leg.deobfuscate(DeobfuscationInput("var x=1;", null), "n1")
        }
        assertEquals(
            "Parse nFunctionName fail (both legacy and URL helper approaches failed)",
            e.message
        )
    }

    @Test
    fun zncYmcClassifiedFailureClearsCache() = runBlocking {
        val bridge = FakeDecipherBridge { _, _, _ ->
            throw WebViewDecipherException(
                "JavaScript execute error: Function NF is not defined (行号: 3)"
            )
        }
        val leg = ZncWebViewLeg(bridge, NFunctionNameResolver { _, _ -> "NF" })
        val input = DeobfuscationInput(plainPlayerJs, null)
        assertFailsWith<WebViewDecipherException> { leg.deobfuscate(input, "n1") }
        assertEquals(null, leg.resolvedName)
        assertFalse(leg.urlHelperMode)
    }

    @Test
    fun zncUnclassifiedFailureKeepsCache() = runBlocking {
        val bridge = FakeDecipherBridge { _, _, _ ->
            throw WebViewDecipherException("JavaScript execute timeout")
        }
        val leg = ZncWebViewLeg(bridge, NFunctionNameResolver { _, _ -> "NF" })
        val input = DeobfuscationInput(plainPlayerJs, null)
        assertFailsWith<WebViewDecipherException> { leg.deobfuscate(input, "n1") }
        assertEquals("NF", leg.resolvedName)
    }

    @Test
    fun ymcClassificationWalksCauseChainUpTo16() {
        val deep = (1..20).fold(Exception("Function NF is not defined") as Throwable) { acc, _ ->
            Exception("wrap", acc)
        }
        assertFalse(YmcFailureClassification.isCacheClearingFailure(deep))
        val shallow = Exception("outer", Exception("Function NF is not defined"))
        assertTrue(YmcFailureClassification.isCacheClearingFailure(shallow))
        assertFalse(
            YmcFailureClassification.isCacheClearingFailure(Exception("some other error"))
        )
        assertFalse(YmcFailureClassification.isCacheClearingFailure(null))
    }

    // ------------------------------------------------------------------
    // eg1 structure — type names + order
    // ------------------------------------------------------------------

    @Test
    fun eg1LegTypesAndOrderAreTheRecoveredOnes() = runBlocking {
        val order = mutableListOf<String>()
        fun leg(typeName: String, result: String?) = object : NsigSupplierLeg {
            override val type: String = typeName
            override suspend fun deobfuscate(
                input: DeobfuscationInput,
                nValue: String
            ): String? {
                order += typeName
                return result
            }
        }
        val chain = Eg1NsigChain(
            listOf(
                leg("webview", ""),
                leg("new_pipe", ""),
                leg("dlp", ""),
                leg("youtube_js", "WINNER")
            )
        )
        assertEquals("combine", chain.type)
        assertEquals("WINNER", chain.deobfuscate(DeobfuscationInput("js", null), "n"))
        assertEquals(listOf("webview", "new_pipe", "dlp", "youtube_js"), order)
    }

    @Test
    fun webViewDecipherScriptWrapperMatchesYmcH() {
        val wrapped = WebViewDecipherScript.build("SCRIPT;", "NF", "a\"b")
        assertTrue(wrapped.startsWith("(function() {\nSCRIPT;\nvar params = [\"a\\\"b\"];\n"))
        assertTrue(wrapped.contains("if (typeof NF !== 'function')"))
        assertTrue(wrapped.contains("throw new Error('Function NF is not defined');"))
        assertTrue(wrapped.contains("var result = NF.apply(null, params);"))
        assertTrue(wrapped.contains("window.JsCallback.onSuccess(result.toString());"))
        assertTrue(wrapped.endsWith("})();"))
    }
}
