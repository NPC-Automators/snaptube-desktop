package com.snaptube.desktop

import com.snaptube.desktop.extractor.PlayerJsException
import com.snaptube.desktop.extractor.PlayerJsManager
import com.snaptube.desktop.extractor.PlayerScriptAssembler
import com.snaptube.desktop.extractor.RhinoJsEngine
import com.snaptube.desktop.extractor.SigArg
import com.snaptube.desktop.extractor.SigFunctionLocator
import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.http.HttpStatusCode
import kotlinx.coroutines.runBlocking
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertTrue

/**
 * K5-E: end-to-end decipher tests through the REAL [RhinoJsEngine]
 * (SignatureDeciphererTests uses a fake JsEngine for the pipeline and
 * only smoke-tests Rhino). Each synthetic player-JS fixture below is
 * shaped for ONE of the seven [SigFunctionLocator] patterns (the
 * patterns are tried in table order 1..7, so each fixture is also
 * checked not to be claimed by an earlier pattern where that is
 * decidable), embeds a transform object in the form the assembler
 * requires (`var XY={...};` + `;XY[...]` access inside the sig
 * function), and an n function `NF` (plain reverse).
 *
 * Transform arithmetic used below (input "abcdefgh"):
 *   rv = reverse -> "hgfedcba"; sp(a,1) = splice(0,1) drops the first
 *   char -> "gfedcba". For pattern 2 the constant arg 5 drives
 *   sp(a,5) -> "cba". The n function reverses: "nparam" -> "marapn".
 *
 * Pattern-coverage honesty notes (from reading SigFunctionLocator):
 *  - Pattern 1 (URL_HELPER) can be LOCATED, but the standalone
 *    assembler refuses URL_HELPER signatures by design (they require
 *    WebView execution in the original), so no assembled-script
 *    execution exists for it; it is covered at locator + refusal level.
 *  - Pattern 5 (PATTERN_C, the `c&&(c=...` form) is SHADOWED by
 *    pattern 3. It is NOT a verbatim duplicate of pattern 3: it is
 *    pattern 3's c-specialisation, with different strings (the
 *    variable is pinned to the literal `c`). Pattern 3's regex
 *    matches any identifier in that shape, including the literal
 *    `c` — a superset of pattern 5's shape — and pattern 3 is tried first.
 *    Every string matching pattern 5 therefore also matches pattern 3,
 *    so pattern 5 can never be the pattern that fires through
 *    locate(). The c-shaped fixture is still exercised end-to-end
 *    (its JsFuncSignature result is identical either way), but the
 *    firing pattern is pattern 3.
 */
class DecipherEndToEndTests {

    private val playerUrl =
        "https://www.youtube.com/s/player/xyz789/player_ias.vflset/en_US/base.js"

    private val transformObject =
        """var XY={rv:function(a){a.reverse()},sp:function(a,b){a.splice(0,b)}};"""

    private val nFunction =
        """var NF=function(a){return a.split("").reverse().join("")};"""

    private fun fixture(vararg lines: String): String =
        (listOf(transformObject) + lines + listOf(nFunction)).joinToString("\n")

    /** Assembled-script execution through the real Rhino engine. */
    private fun rhinoDecipher(js: String, input: String): String? {
        val script = PlayerScriptAssembler.buildDeobfuscationScript(js)
        return RhinoJsEngine().callFunction(script, "deobfuscate", input)
    }

    /** Full PlayerJsManager path (MockEngine-served base.js, real Rhino). */
    private fun managerDecipher(js: String, sigInput: String, nInput: String): Pair<String, String> =
        runBlocking {
            val manager = PlayerJsManager(
                httpClient = HttpClient(MockEngine { respond(content = js, status = HttpStatusCode.OK) }),
                jsEngine = RhinoJsEngine(),
                watchPageFetcher = { "" },
                nFunctionNameResolver = { _, _ -> "NF" }
            )
            manager.decipherSignature(playerUrl, sigInput) to manager.decipherNParam(playerUrl, nInput)
        }

    private fun assertEndToEnd(
        js: String,
        expectedName: String,
        expectedArgs: List<SigArg>,
        sigInput: String,
        expectedSig: String
    ) {
        val sig = SigFunctionLocator.locate(js)
        assertEquals(expectedName, sig.funcName)
        assertEquals(expectedArgs, sig.args)
        assertEquals(expectedSig, rhinoDecipher(js, sigInput))
        val (sigOut, nOut) = managerDecipher(js, sigInput, "nparam")
        assertEquals(expectedSig, sigOut)
        assertEquals("marapn", nOut)
    }

    // Pattern 2 — CONSTANT + INPUT: x&&(x=CF(5,decodeURIComponent(x)))
    // renders the call CF(5, a): the constant 5 is the splice count.
    @Test
    fun pattern2ConstantInputEndToEnd() {
        val js = fixture(
            """var CF=function(k,a){a=a.split('');XY["rv"](a);XY["sp"](a,k);return a.join('')};""",
            """x&&(x=CF(5,decodeURIComponent(x)));"""
        )
        assertEndToEnd(
            js, "CF",
            listOf(SigArg.Constant("5"), SigArg.Input),
            sigInput = "abcdefgh", expectedSig = "cba"
        )
    }

    // Pattern 3 — decode variant: v&&(v=DV(decodeURIComponent(v))
    @Test
    fun pattern3DecodeVariantEndToEnd() {
        val js = fixture(
            """var DV=function(a){a=a.split('');XY["rv"](a);XY["sp"](a,1);return a.join('')};""",
            """v&&(v=DV(decodeURIComponent(v)));"""
        )
        assertEndToEnd(js, "DV", listOf(SigArg.Input), "abcdefgh", "gfedcba")
    }

    // Pattern 4 — h.s form: m=HF(decodeURIComponent(h.s))
    @Test
    fun pattern4HSFormEndToEnd() {
        val js = fixture(
            """var HF=function(a){a=a.split('');XY["rv"](a);XY["sp"](a,1);return a.join('')};""",
            """m=HF(decodeURIComponent(h.s));"""
        )
        assertEndToEnd(js, "HF", listOf(SigArg.Input), "abcdefgh", "gfedcba")
    }

    // Pattern 5 — c form. See the class doc: this shape is matched by
    // pattern 3 first (pattern 5 is unreachable through locate()); the
    // fixture still proves the c-shaped player JS locates, assembles
    // and deciphers end-to-end with the expected signature result.
    @Test
    fun pattern5CShapeEndToEndViaShadowingPattern3() {
        val js = fixture(
            """var PF=function(a){a=a.split('');XY["rv"](a);XY["sp"](a,1);return a.join('')};""",
            """c&&(c=PF(decodeURIComponent(c)));"""
        )
        assertEndToEnd(js, "PF", listOf(SigArg.Input), "abcdefgh", "gfedcba")
    }

    // Pattern 6 — classic split, parameter literally named `a`. The
    // spaced split( "" ) form cannot match pattern 7 (which requires
    // split("") immediately followed by ';'), so pattern 6 is provably
    // the firing pattern here.
    @Test
    fun pattern6ClassicSplitEndToEnd() {
        val js = fixture(
            """var CS=function(a){a = a.split( "" );XY["rv"](a);XY["sp"](a,1);return a.join("")};"""
        )
        assertEndToEnd(js, "CS", listOf(SigArg.Input), "abcdefgh", "gfedcba")
    }

    // Pattern 7 — split with a non-`a` parameter name (pattern 6
    // requires the literal parameter `a`, so it cannot fire here).
    @Test
    fun pattern7SplitParamEndToEnd() {
        val js = fixture(
            """var SF=function(q){q=q.split("");XY["rv"](q);XY["sp"](q,1);return q.join("")};"""
        )
        assertEndToEnd(js, "SF", listOf(SigArg.Input), "abcdefgh", "gfedcba")
    }

    // Pattern 1 — URL_HELPER: locatable, but the standalone assembler
    // refuses it with the source's exact message (WebView-only form),
    // so no Rhino execution exists for this pattern by design.
    @Test
    fun pattern1UrlHelperLocatesButStandaloneExecutionIsRefused() {
        val js = """var AB=function(a,b,c){var d=new g.Wx(a,true);d.set("alr","yes");return d};"""
        val sig = SigFunctionLocator.locate(js)
        assertEquals("AB", sig.funcName)
        assertEquals(listOf(SigArg.UrlHelper), sig.args)
        assertTrue(SigFunctionLocator.isUrlHelper(sig))
        val thrown = assertFailsWith<PlayerJsException> {
            PlayerScriptAssembler.buildDeobfuscationScript(js)
        }
        assertEquals(
            "URL helper sig format requires WebView execution, not standalone JS",
            thrown.message
        )
    }
}
