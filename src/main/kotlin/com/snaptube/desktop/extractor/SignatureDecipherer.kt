package com.snaptube.desktop.extractor

import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.model.FormatOption
import com.snaptube.desktop.model.MediaKind
import io.ktor.client.HttpClient
import io.ktor.client.request.get
import io.ktor.client.statement.bodyAsText
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withTimeoutOrNull
import java.net.URLDecoder
import java.security.MessageDigest
import java.util.IdentityHashMap
import java.util.concurrent.ConcurrentHashMap

/**
 * Sig / nsig deciphering — EXTRACTOR-RE.md §2.4, Wave K2 Part A.
 *
 * Faithful port of the readable sources:
 *  - `sites/youtube/b.java` — sig-function locator patterns, script assembly.
 *  - `sites/youtube/a.java` — JavaScriptPlayerManager (player JS caching,
 *    failure decay, STS, sig + n execution).
 *  - `sites/youtube/JsFuncSignature.java` — the signature model.
 *  - `sites/youtube/deobfuscation/FunctionExtractor.java` + `deobfuscation/a.java`
 *    — n-function extraction and execution.
 *  - `youtube/Parser.java` `decipherLocal` / `resolveNParam` — the per-format
 *    driver and its `"local decipher fail sig: …"` / `"local decipher fail n: …"`
 *    wrapping (code ERR_DECIPHER = 7).
 *
 * Deliberate divergences, all documented in docs/EXTRACTOR-IMPL.md (K2-A):
 *  - No WebView on desktop: the original tries a WebView bridge first and
 *    falls back to the standalone JS engine; only the standalone path (the
 *    original's own fallback) is ported. URL_HELPER signatures, which the
 *    original's standalone path itself refuses, are refused here too.
 *  - The obfuscated helpers `o.g49` (pattern-table semantics), `o.yf5`
 *    (brace-matched function remainder) and `o.ne8` (script preamble /
 *    n-script assembly) were NOT in the decompiled filter set. Their
 *    behaviour is reconstructed only where call sites pin it down.
 *  - `o.l9d` WAS recovered later (audit run 46904763920 artifacts,
 *    `o/l9d.java`): [PatternNFunctionNameResolver] is a faithful port of
 *    `l9d.b` + the `l9d.d` legacy-marker gate + the `l9d.d` pattern table
 *    (Wave K5-A).
 */

/** Desktop counterpart of the original's `ParsingException` for player-JS failures. */
class PlayerJsException(message: String, cause: Throwable? = null) : Exception(message, cause)

// ---------------------------------------------------------------------------
// JsFuncSignature (JsFuncSignature.java)
// ---------------------------------------------------------------------------

/** One decipher-function argument, mirroring `JsFuncSignature.ArgumentType`. */
sealed interface SigArg {
    /** A literal constant rendered verbatim into the call (source: CONSTANT). */
    data class Constant(val value: String) : SigArg

    /** The runtime input, mapped positionally to a/b/c (source: INPUT). */
    data object Input : SigArg

    /** The modern 3-arg URL-helper form; standalone execution is refused (source: URL_HELPER). */
    data object UrlHelper : SigArg
}

/** Mirror of `JsFuncSignature.java`: function name + ordered argument descriptors. */
data class JsFuncSignature(
    val funcName: String,
    val args: List<SigArg>
)

// ---------------------------------------------------------------------------
// Sig function location (b.g + the g49 pattern table in b.java)
// ---------------------------------------------------------------------------

object SigFunctionLocator {

    // Pattern 1 — URL_HELPER form. b.l compiles it with flags 32 (DOTALL).
    private val PATTERN_URL_HELPER = Regex(
        """([a-zA-Z0-9_$]{2,})=function\s*\([a-zA-Z0-9_$]+,[a-zA-Z0-9_$]+,[a-zA-Z0-9_$]+\)\{(?:[^}{]{0,600}\bnew\s+g\.[a-zA-Z0-9_$]+\s*\([a-zA-Z0-9_$]+,(?:!0|true)\)[^}{]{0,400}\.set\(["']alr["'],["']yes["']\)[^}{]{0,200}\breturn\b)""",
        RegexOption.DOT_MATCHES_ALL
    )

    // Pattern 2 — b.m: func = group 2, args = [CONSTANT(group 3), INPUT]; group count must be 3.
    private val PATTERN_CONSTANT_INPUT = Regex(
        """\b([a-zA-Z0-9_$]+)&&\(\1=([a-zA-Z0-9_$]{2,})\((?:(\d+),decodeURIComponent)\(\1\)\)"""
    )

    // Pattern 3 — g49 int form, group 3 is the function name.
    private val PATTERN_DECODE_VARIANT = Regex(
        """\b([a-zA-Z0-9_$]+)&&\((\1)=([a-zA-Z0-9_$]{2,})\(decodeURIComponent\((\1)\)\)"""
    )

    // Pattern 4 — g49 int form, group 1.
    private val PATTERN_H_S = Regex(
        """\bm=([a-zA-Z0-9$]{2,})\(decodeURIComponent\(h\.s\)\)"""
    )

    // Pattern 5 — g49 int form, group 1. NOT a verbatim duplicate of
    // pattern 3: it is pattern 3's c-specialisation, with different
    // strings (the variable is pinned to the literal `c`, and the source
    // pattern has no closing paren). Pattern 3 matches a superset of
    // pattern 5's shape and is tried first, so pattern 5 is unreachable
    // (shadowed) through locate() — it is kept for table fidelity.
    private val PATTERN_C = Regex(
        """\bc&&\(c=([a-zA-Z0-9$]{2,})\(decodeURIComponent\(c\)\)"""
    )

    // Pattern 6 — classic split-based decipher, group 1.
    private val PATTERN_CLASSIC_SPLIT = Regex(
        """(?:\b|[^a-zA-Z0-9$])([a-zA-Z0-9$]{2,})\s*=\s*function\(\s*a\s*\)\s*\{\s*a\s*=\s*a\.split\(\s*""\s*\)"""
    )

    // Pattern 7 — split-based variant capturing the parameter name, group 1.
    private val PATTERN_SPLIT_PARAM = Regex(
        """([\w$]+)\s*=\s*function\((\w+)\)\{\s*\2=\s*\2\.split\(""\)\s*;"""
    )

    /** b.k: a signature is URL_HELPER-typed iff its first arg is URL_HELPER. */
    fun isUrlHelper(sig: JsFuncSignature): Boolean = sig.args.firstOrNull() is SigArg.UrlHelper

    /**
     * b.g: try the patterns in table order; the first match wins. The `g49`
     * int-constructor entries are reconstructed from their call sites as
     * "group N is the function name, single INPUT argument" — `o.g49` itself
     * was not in the decompiled filter set.
     *
     * @throws PlayerJsException with the source's exact failure message when
     * no pattern matches.
     */
    fun locate(js: String): JsFuncSignature {
        // 1. URL_HELPER (b.l).
        PATTERN_URL_HELPER.find(js)?.let { m ->
            val name = m.groupValues[1]
            if (name.isNotEmpty()) return JsFuncSignature(name, listOf(SigArg.UrlHelper))
        }
        // 2. CONSTANT + INPUT (b.m).
        PATTERN_CONSTANT_INPUT.find(js)?.let { m ->
            val name = m.groupValues[2]
            if (name.isNotEmpty()) {
                return JsFuncSignature(
                    name,
                    listOf(SigArg.Constant(m.groupValues[3]), SigArg.Input)
                )
            }
        }
        // 3–7. g49 int form: named group is the function, single INPUT arg.
        PATTERN_DECODE_VARIANT.find(js)?.let { m ->
            val name = m.groupValues[3]
            if (name.isNotEmpty()) return JsFuncSignature(name, listOf(SigArg.Input))
        }
        PATTERN_H_S.find(js)?.let { m ->
            val name = m.groupValues[1]
            if (name.isNotEmpty()) return JsFuncSignature(name, listOf(SigArg.Input))
        }
        PATTERN_C.find(js)?.let { m ->
            val name = m.groupValues[1]
            if (name.isNotEmpty()) return JsFuncSignature(name, listOf(SigArg.Input))
        }
        PATTERN_CLASSIC_SPLIT.find(js)?.let { m ->
            val name = m.groupValues[1]
            if (name.isNotEmpty()) return JsFuncSignature(name, listOf(SigArg.Input))
        }
        PATTERN_SPLIT_PARAM.find(js)?.let { m ->
            val name = m.groupValues[1]
            if (name.isNotEmpty()) return JsFuncSignature(name, listOf(SigArg.Input))
        }
        throw PlayerJsException("Could not find deobfuscation function with any of the known patterns")
    }
}

// ---------------------------------------------------------------------------
// Script assembly (b.c / b.d / b.e / b.f / b.h)
// ---------------------------------------------------------------------------

object PlayerScriptAssembler {

    /** Positional input names, verbatim from b.a = {"a", "b", "c"}. */
    private val INPUT_NAMES = listOf("a", "b", "c")

    // Transform-object name lookup inside the function source, verbatim from b.f.
    private val TRANSFORM_OBJ_NAME = Regex(""";([A-Za-z0-9_$]{2,})(?:\.\.\.\(|\[)""")

    /**
     * b.c: render the argument list for the deobfuscate wrapper.
     * A signature with at most one arg renders as just `a`. Otherwise CONSTANT
     * args render verbatim, INPUT args map positionally to a/b/c, and a fourth
     * INPUT throws with the source's exact message. URL_HELPER args are skipped
     * by the source's c()/d() checks (such signatures never reach here — b.f
     * refuses them first).
     */
    fun renderArgs(sig: JsFuncSignature): String {
        if (sig.args.size <= 1) return INPUT_NAMES[0]
        val sb = StringBuilder()
        var inputIndex = 0
        for (arg in sig.args) {
            if (sb.isNotEmpty()) sb.append(',')
            when (arg) {
                is SigArg.Constant -> sb.append(arg.value)
                SigArg.Input -> {
                    if (inputIndex > 2) {
                        throw IllegalArgumentException("input argument count is more than 3")
                    }
                    sb.append(INPUT_NAMES[inputIndex])
                    inputIndex++
                }
                SigArg.UrlHelper -> Unit // skipped, mirroring b.c's continue
            }
        }
        return sb.toString()
    }

    /**
     * Brace-balance truncation — a port of `FunctionExtractor.b` (also the
     * observable behaviour of `o.yf5` at its call sites): copy characters,
     * counting `{`/`}`, and stop as soon as the balance returns to 0.
     */
    fun truncateAtBraceBalance(text: String): String {
        val sb = StringBuilder()
        var balance = 0
        for (c in text) {
            if (c == '{') balance++
            if (c == '}') balance--
            sb.append(c)
            if (balance == 0) break
        }
        return sb.toString()
    }

    /**
     * b.d: `funcName + "=function"` + the brace-matched remainder.
     * The remainder is what `o.yf5.a(js, prefix)` returns at both of its call
     * sites (b.d and b.j): the `(params){body}` text starting right after the
     * prefix, with the body truncated at brace balance 0. `yf5` was not in the
     * decompiled filter set; this is the call-site-pinned reconstruction.
     *
     * @throws PlayerJsException when the prefix or its body cannot be found.
     */
    fun extractFunctionSource(js: String, funcName: String): String {
        val prefix = "$funcName=function"
        val start = js.indexOf(prefix)
        if (start < 0) throw PlayerJsException("Failed to find pattern \"$prefix\"")
        val rest = js.substring(start + prefix.length)
        val braceStart = rest.indexOf('{')
        if (braceStart < 0) throw PlayerJsException("Failed to find pattern \"$prefix\"")
        val body = truncateAtBraceBalance(rest.substring(braceStart))
        if (!body.endsWith('}')) throw PlayerJsException("Failed to find pattern \"$prefix\"")
        return prefix + rest.substring(0, braceStart) + body
    }

    /**
     * b.e (fallback when b.d fails): regex-extract the function and prefix it
     * with `var `, verbatim pattern from the source.
     */
    fun extractFunctionSourceFallback(js: String, funcName: String): String {
        val pattern = Regex("""[^\w$.](""" + Regex.escape(funcName) + """=function\([a-zA-Z0-9_,]+\)\{.+?\})""")
        val m = pattern.find(js)
            ?: throw PlayerJsException("Failed to find pattern \"${pattern.pattern}\"")
        return "var " + m.groupValues[1]
    }

    /**
     * b.h: extract the transform-object definition for [objName].
     *
     * SUBSTITUTION (documented): the source uses the regex
     * `(var <obj>=\{(?>.|\n)+?\}\};)` — Kotlin/Java Regex has no atomic groups
     * `(?>...)`, so the extraction is done manually: locate `var <obj>={` and
     * brace-balance-scan to the matching close, requiring the `;` the source
     * pattern demands, then strip newlines exactly like b.h does.
     */
    fun extractTransformObject(js: String, objName: String): String {
        val marker = "var $objName={"
        val start = js.indexOf(marker)
        if (start < 0) throw PlayerJsException("Failed to find pattern \"$marker\"")
        val braceStart = start + marker.length - 1
        val balanced = truncateAtBraceBalance(js.substring(braceStart))
        if (!balanced.endsWith('}')) throw PlayerJsException("Failed to find pattern \"$marker\"")
        val end = braceStart + balanced.length
        if (end >= js.length || js[end] != ';') {
            throw PlayerJsException("Failed to find pattern \"$marker\"")
        }
        return js.substring(start, end + 1).replace("\n", "")
    }

    /**
     * b.f: build the standalone deobfuscation script —
     * [transform object] + [function source] + `function deobfuscate(a){...}`.
     *
     * K7-A1: `o.ne8` is now recovered (doc 04 §3.1 — `ne8.c` is the
     * preamble extractor used by both script assemblers), so the
     * preamble statement is prepended when one is present, as the
     * source does. (The guard-clause strip is `ne8.d`-only and applies
     * to the n-side assembly, not here.) The source's `zf5.a(script)`
     * syntax check has no separate counterpart: script errors surface
     * at execution time through [JsEngine] instead.
     */
    fun buildDeobfuscationScript(js: String): String {
        try {
            val sig = SigFunctionLocator.locate(js)
            if (SigFunctionLocator.isUrlHelper(sig)) {
                throw PlayerJsException("URL helper sig format requires WebView execution, not standalone JS")
            }
            val functionSource = try {
                extractFunctionSource(js, sig.funcName)
            } catch (e: Exception) {
                extractFunctionSourceFallback(js, sig.funcName)
            }
            val objName = TRANSFORM_OBJ_NAME.find(functionSource)?.groupValues?.get(1)
                ?: throw PlayerJsException("Failed to find pattern \"${TRANSFORM_OBJ_NAME.pattern}\"")
            val transform = extractTransformObject(js, objName)
            val assembled = transform + functionSource + ";" +
                "function deobfuscate(a){return " + sig.funcName + "(" + renderArgs(sig) + ");}"
            val preamble = Ne8Preamble.extract(js)
            return if (preamble != null) preamble.code + "; " + assembled else assembled
        } catch (e: PlayerJsException) {
            throw e
        } catch (e: Exception) {
            throw PlayerJsException("Could not parse deobfuscation function", e)
        }
    }
}

// ---------------------------------------------------------------------------
// n-function extraction (deobfuscation/FunctionExtractor.java)
// ---------------------------------------------------------------------------

object NFunctionExtractor {

    /** Mirror of `FunctionExtractor.FunctionNotFoundException`. */
    class FunctionNotFoundException(message: String) : Exception(message)

    /**
     * FunctionExtractor.a: returns (params, body) for the named function.
     * The regex is the source's, compiled with flags 32 (DOTALL) and the name
     * quoted; the captured body is then brace-balance truncated by
     * FunctionExtractor.b (see [PlayerScriptAssembler.truncateAtBraceBalance]).
     *
     * Faithful quirk: the body group is lazy (`\{.*?\}`), so it ends at the
     * first `}`; for a body whose first closing brace is an inner one, the
     * extracted body is truncated there — exactly as the source behaves.
     */
    fun extractFunctionParts(js: String, name: String): Pair<String, String> {
        val pattern = Regex(
            """(?:\s*""" + Regex.escape(name) + """\s*=\s*function\s*|(?:var|const|let)\s*""" +
                Regex.escape(name) + """\s*=\s*function|(?:function\s*=\s*""" + Regex.escape(name) +
                """\s*))\s*\(([^\)]*)\)\s*(\{.*?\})""",
            RegexOption.DOT_MATCHES_ALL
        )
        val m = pattern.find(js)
            ?: throw FunctionNotFoundException("Could not find JS function \"$name\"")
        val rawParams = m.groupValues[1].trim()
        val params = if (rawParams.isEmpty()) {
            ""
        } else {
            rawParams.split(Regex("""\s*,\s*""")).joinToString(",")
        }
        val body = PlayerScriptAssembler.truncateAtBraceBalance(m.groupValues[2].trim())
        return params to body
    }

    /**
     * The extracted function as a runnable definition, `name=function(params){body}`.
     * (K7-A1: the chain's template legs assemble the full script via
     * `o.ne8.d` — see [PlayerJsManager.assembleTemplateScript] and
     * [Ne8Preamble]; this bare definition remains for direct callers.)
     */
    fun extractFunction(js: String, name: String): String {
        val (params, body) = extractFunctionParts(js, name)
        return "$name=function($params)$body"
    }
}

// ---------------------------------------------------------------------------
// n-function name resolution (o.l9d — recovered, Wave K5-A)
// ---------------------------------------------------------------------------

/** Resolves the throttling (n) function name from base.js + the sig function name. */
fun interface NFunctionNameResolver {
    fun resolve(js: String, sigFuncName: String): String?
}

/**
 * Faithful port of the recovered `o.l9d` n-function NAME resolution
 * (`l9d.b`, gated by `l9d.d`), from the audit artifacts of run 46904763920
 * (`jadx-extractor-sources/filtered/classes4/o/l9d.java`, read verbatim —
 * the pattern strings below are transcribed character-for-character from
 * that file, Java string escapes decoded).
 *
 * Semantics, mirroring `l9d.b`:
 *  1. Legacy-marker gate (`l9d.d` over the `l9d.c` marker list): if none of
 *     the markers occurs in the player code, resolution is skipped with the
 *     source's exact failure, `"skip legacy n function patterns: legacy
 *     markers absent in player code"` (a `ParsingException` there, a
 *     [PlayerJsException] here).
 *  2. The 8 patterns of `l9d.d` are tried in table order via the
 *     `RegexParser.e` rule (first pattern whose `find()` succeeds wins).
 *     Group 1 is the candidate name; when the winning pattern has exactly
 *     one group it is returned directly.
 *  3. Otherwise group 2 is an index into a name array: the source resolves
 *     `var <group1>\s*=\s*\[(.+?)][;,]`, splits the captured list on `,`
 *     and returns element `group2` (verbatim regex from `l9d.b`; note the
 *     source's own character class `[;,]` after the closing bracket).
 *  4. Any failure in steps 2–3 is wrapped in the source's exact message,
 *     `"Could not find deobfuscation function with any of the known
 *     patterns in the base JavaScript player code"`. (In the source, a
 *     missing optional group 2 or a bad index escapes `l9d.b` as an
 *     unchecked exception and surfaces as a generic decipher failure in
 *     the caller; here it is normalised into the same wrapped failure.)
 *
 * The [sigFuncName] parameter of the seam is unused: `l9d.b` takes only
 * the player code. `l9d`'s other entry points: `l9d.c` (n-value
 * extraction from a URL) is covered by [PlayerJsDecipherer]'s
 * raw-query-param handling; `l9d.d` is the marker gate above (also
 * reused by the dlp leg); `l9d.a` (function-source extraction) feeds
 * the `deobfuscation/a` template in the original — in this port the
 * template legs extract FunctionExtractor parts directly from the
 * player JS, which subsumes that candidate step (K7-A1 modelling,
 * documented in EXTRACTOR-IMPL.md).
 *
 * K7-A1 settled role: this resolver is the name-resolution half of the
 * chain's `vd7` ("new_pipe") leg — NOT the live supplier by itself.
 * The live supplier is the `o.eg1` composite; see NsigChain.kt.
 */
object PatternNFunctionNameResolver : NFunctionNameResolver {

    // l9d.c: the legacy markers, verbatim.
    private val LEGACY_MARKERS = listOf(
        "\"nn\"[",
        "=\"n\"[",
        "String.fromCharCode(110)",
        ".get(\"n\"))&&("
    )

    // l9d.d: the 8 n-function name patterns, in table order, verbatim.
    private val NAME_PATTERNS = listOf(
        Regex("""null\)(?:&&)?\(?[a-zA-Z]=([_a-zA-Z0-9$]+)\[(\d+)]\([a-zA-Z0-9]\)"""),
        Regex("""(?x)&&\(b="n+"\[[a-zA-Z0-9.+$]+\],c=a\.get\(b\)\)&&\(c=([a-zA-Z0-9$]+)(?:\[(\d+)\])?\([a-zA-Z0-9]\)"""),
        Regex("""[a-zA-Z0-9${'$'}_]+\([a-zA-Z0-9${'$'}_]+\),[a-zA-Z0-9${'$'}_]+=[a-zA-Z0-9${'$'}_]+\.[a-zA-Z0-9${'$'}_]+\[[a-zA-Z0-9${'$'}_]+]\|\|null\)&&\([a-zA-Z0-9${'$'}_]+=([a-zA-Z0-9${'$'}_]+)\[(\d+)]\("""),
        Regex("""[a-zA-Z0-9${'$'}_]="nn"\[\+[a-zA-Z0-9${'$'}_]+\.[a-zA-Z0-9${'$'}_]+],[a-zA-Z0-9${'$'}_]+\([a-zA-Z0-9${'$'}_]+\),[a-zA-Z0-9${'$'}_]+=[a-zA-Z0-9${'$'}_]+\.[a-zA-Z0-9${'$'}_]+\[[a-zA-Z0-9${'$'}_]+]\|\|null\)&&\([a-zA-Z0-9${'$'}_]+=([a-zA-Z0-9${'$'}_]+)\[(\d+)]"""),
        Regex("""[a-zA-Z0-9${'$'}_]="nn"\[\+[a-zA-Z0-9${'$'}_]+\.[a-zA-Z0-9${'$'}_]+],[a-zA-Z0-9${'$'}_]+=[a-zA-Z0-9${'$'}_]+\.get\([a-zA-Z0-9${'$'}_]+\)\).+\|\|([a-zA-Z0-9${'$'}_]+)\(""\)"""),
        Regex("""[a-zA-Z0-9${'$'}_]="nn"\[\+[a-zA-Z0-9${'$'}_]+\.[a-zA-Z0-9${'$'}_]+],[a-zA-Z0-9${'$'}_]+=[a-zA-Z0-9${'$'}_]+\.get\([a-zA-Z0-9${'$'}_]+\)\)&&\([a-zA-Z0-9${'$'}_]+=([a-zA-Z0-9${'$'}_]+)\[(\d+)]"""),
        Regex("""\([a-zA-Z0-9${'$'}_]=String\.fromCharCode\(110\),[a-zA-Z0-9${'$'}_]=[a-zA-Z0-9${'$'}_]\.get\([a-zA-Z0-9${'$'}_]\)\)&&\([a-zA-Z0-9${'$'}_]=([a-zA-Z0-9${'$'}_]+)(?:\[(\d+)])?\([a-zA-Z0-9${'$'}_]\)"""),
        Regex("""\.get\("n"\)\)&&\([a-zA-Z0-9${'$'}_]=([a-zA-Z0-9${'$'}_]+)(?:\[(\d+)])?\([a-zA-Z0-9${'$'}_]\)""")
    )

    /** l9d.d: true iff any legacy marker occurs in [js]. */
    fun hasLegacyMarker(js: String): Boolean =
        js.isNotEmpty() && LEGACY_MARKERS.any { js.contains(it) }

    override fun resolve(js: String, sigFuncName: String): String? {
        // Step 1 — l9d.d legacy-marker gate (l9d.b's entry check).
        if (!hasLegacyMarker(js)) {
            throw PlayerJsException("skip legacy n function patterns: legacy markers absent in player code")
        }
        try {
            // Step 2 — RegexParser.e over l9d.d: first matching pattern wins.
            val match = NAME_PATTERNS.firstNotNullOfOrNull { it.find(js) }
                ?: throw PlayerJsException("no l9d pattern matched")
            val candidate = match.groupValues[1]
            if (match.groupValues.size == 2) return candidate
            // Step 3 — group 2 indexes the `var <candidate> = [...]` name array.
            val index = match.groups[2]?.value?.toIntOrNull()
                ?: throw PlayerJsException("l9d pattern matched without an array index")
            val arrayPattern = Regex("""var """ + Regex.escape(candidate) + """\s*=\s*\[(.+?)][;,]""")
            val arrayMatch = arrayPattern.find(js)
                ?: throw PlayerJsException("Failed to find pattern \"${arrayPattern.pattern}\"")
            return arrayMatch.groupValues[1].split(",")[index]
        } catch (e: PlayerJsException) {
            // Step 4 — l9d.b's wrap of any pattern-stage failure.
            throw PlayerJsException(
                "Could not find deobfuscation function with any of the known patterns " +
                    "in the base JavaScript player code",
                e
            )
        } catch (e: IndexOutOfBoundsException) {
            throw PlayerJsException(
                "Could not find deobfuscation function with any of the known patterns " +
                    "in the base JavaScript player code",
                e
            )
        }
    }
}

// ---------------------------------------------------------------------------
// Player JS manager (sites/youtube/a.java — JavaScriptPlayerManager)
// ---------------------------------------------------------------------------

/**
 * Per-player base.js cache + decipher execution, porting `a.java`.
 *
 * Instances in the original are keyed by a player-id hash (`o.c8d.g`); here a
 * single manager holds per-player state keyed the same way: the URL's
 * `/player/<id>/` segment when present, else the SHA-256 of the URL, else the
 * default/global literal id `"9f4cc5e4"` for the no-URL case.
 *
 * Failure decay (a.java): a fetch is guarded by a lock with a 15 s timeout;
 * after >= 5 failures extraction is blocked for 5 minutes; a cached failure
 * (ParsingException in the original) is rethrown until 30 minutes have
 * passed, then state resets. Once STS + sig + a successful n deobfuscation
 * are all obtained, the base.js source is dropped to save memory (a.z).
 *
 * The original tries a WebView bridge first for signatures and falls back to
 * the standalone engine; desktop has no WebView, so only the standalone path
 * runs here. Player JS URL discovery from a watch page uses Parser's
 * PLAYER_JS_PATTERNS + formatPlayer (`//…` -> `http://…`).
 *
 * For the n parameter, K7-A1 replaced the single-resolver model with
 * the recovered `o.eg1` supplier chain (see [runNsigChain] and
 * NsigChain.kt): WebView leg first in the original (absent here), then
 * vd7/l9d, iz1/dlp, t2d/youtube_js on the standalone engine.
 */
class PlayerJsManager(
    private val httpClient: HttpClient,
    private val jsEngine: JsEngine,
    private val watchPageFetcher: suspend (videoId: String) -> String,
    private val nFunctionNameResolver: NFunctionNameResolver = PatternNFunctionNameResolver
) {
    companion object {
        /** Default/global player id literal from a.java (`c8d.a("9f4cc5e4")` keying). */
        const val DEFAULT_PLAYER_ID = "9f4cc5e4"

        private const val MAX_FAILURES = 5
        private const val BLOCK_MILLIS = 5L * 60L * 1000L
        private const val CACHED_FAILURE_MILLIS = 30L * 60L * 1000L
        private const val LOCK_TIMEOUT_MILLIS = 15_000L

        // Parser.PLAYER_JS_PATTERNS, verbatim.
        val PLAYER_JS_PATTERNS = listOf(
            Regex(""""jsUrl":"(.*?base\.js)""""),
            Regex(""""js":"(.*?base\.js)""""),
            Regex(""""PLAYER_JS_URL":"(.*?base\.js)""""),
            Regex("""src\s*=\s*"(.*?base\.js)"""")
        )

        // b.i's pattern, plus Parser's page-level STS fallback.
        private val STS_PATTERN = Regex("""signatureTimestamp[=:](\d+)""")
        private val STS_FALLBACK_PATTERN = Regex(""""STS"\s*:\s*(\d+)""")

        private val PLAYER_ID_SEGMENT = Regex("""/player/([^/]+)/""")
    }

    private class PlayerState {
        val mutex = Mutex()

        @Volatile
        var js: String? = null
        var sigScript: String? = null
        var sigFuncName: String? = null
        var sigBuildFailure: PlayerJsException? = null
        var sts: Long? = null
        var failureCount: Int = 0
        var lastFailureAtMs: Long = 0L
        var cachedFailure: PlayerJsException? = null
        var cachedFailureAtMs: Long = 0L
        val nCache = mutableMapOf<String, String>()
        var nScript: String? = null
        var nFuncName: String? = null
        var nBuildFailure: PlayerJsException? = null
        var nSucceeded: Boolean = false
    }

    private val states = ConcurrentHashMap<String, PlayerState>()

    /** Player-id key for a base.js URL (see class doc). */
    fun playerIdFor(playerUrl: String?): String {
        if (playerUrl.isNullOrBlank()) return DEFAULT_PLAYER_ID
        PLAYER_ID_SEGMENT.find(playerUrl)?.let { return it.groupValues[1] }
        val digest = MessageDigest.getInstance("SHA-256").digest(playerUrl.toByteArray(Charsets.UTF_8))
        return digest.joinToString("") { "%02x".format(it) }
    }

    private fun stateFor(playerUrl: String?): PlayerState =
        states.computeIfAbsent(playerIdFor(playerUrl)) { PlayerState() }

    /** First PLAYER_JS_PATTERNS match in a watch/embed page, formatPlayer-applied. */
    fun findPlayerJsUrl(pageHtml: String): String? {
        for (pattern in PLAYER_JS_PATTERNS) {
            val raw = pattern.find(pageHtml)?.groupValues?.get(1) ?: continue
            if (raw.isEmpty()) return null
            return if (raw.startsWith("//")) "http:$raw" else raw
        }
        return null
    }

    /** Discover the player JS URL for a video via the watch page. */
    suspend fun discoverPlayerUrl(videoId: String): String? =
        runCatching { findPlayerJsUrl(watchPageFetcher(videoId)) }.getOrNull()

    // -- failure decay helpers (a.e / a.s / a.u / a.w / a.x) ------------------

    private fun nowMs(): Long = System.currentTimeMillis()

    private fun expireCachedFailure(state: PlayerState) {
        val failure = state.cachedFailure ?: return
        if (nowMs() - state.cachedFailureAtMs >= CACHED_FAILURE_MILLIS) {
            state.cachedFailure = null
            state.js = null
        }
    }

    private fun recordFetchFailure(state: PlayerState) {
        state.failureCount++
        state.lastFailureAtMs = nowMs()
    }

    private fun isBlocked(state: PlayerState): Boolean =
        state.failureCount >= MAX_FAILURES && nowMs() - state.lastFailureAtMs < BLOCK_MILLIS

    private fun cacheFailure(state: PlayerState, e: PlayerJsException) {
        state.cachedFailure = e
        state.cachedFailureAtMs = nowMs()
    }

    /** a.z/a.t: drop the base.js source once STS + sig + n are all obtained. */
    private fun maybeDropJs(state: PlayerState) {
        if (state.sts != null &&
            (state.sigScript != null || state.sigFuncName != null) &&
            state.nSucceeded
        ) {
            state.js = null
        }
    }

    // -- base.js fetch (a.f) --------------------------------------------------

    private suspend fun ensureJs(playerUrl: String, state: PlayerState): String {
        state.js?.let { return it }
        expireCachedFailure(state)
        state.cachedFailure?.let { throw it }
        if (isBlocked(state)) {
            throw PlayerJsException("js code extract blocked by decay window")
        }
        try {
            return withTimeoutOrNull(LOCK_TIMEOUT_MILLIS) {
                state.mutex.withLock {
                    state.js?.let { return@withLock it }
                    if (playerUrl.isBlank()) {
                        throw PlayerJsException("JavaScript base player's code is empty")
                    }
                    val text = httpClient.get(playerUrl).bodyAsText()
                    if (text.isEmpty()) {
                        throw PlayerJsException("JavaScript base player's code is empty")
                    }
                    state.js = text
                    state.failureCount = 0
                    text
                }
            } ?: throw PlayerJsException("tryLock timeout")
        } catch (e: CancellationException) {
            throw e
        } catch (e: PlayerJsException) {
            recordFetchFailure(state)
            throw e
        } catch (e: Exception) {
            recordFetchFailure(state)
            throw PlayerJsException(e.message ?: "player js fetch failed", e)
        }
    }

    // -- public API ------------------------------------------------------------

    /** a.l/a.h: the signature timestamp from base.js, cached per player. */
    suspend fun signatureTimestamp(playerUrl: String): Long? {
        if (playerUrl.isBlank()) return null
        val state = stateFor(playerUrl)
        state.sts?.let { return it }
        expireCachedFailure(state)
        state.cachedFailure?.let { throw it }
        val js = ensureJs(playerUrl, state)
        val match = STS_PATTERN.find(js) ?: STS_FALLBACK_PATTERN.find(js)
        val value = match?.groupValues?.get(1)?.toLongOrNull()
        if (value == null) {
            val e = PlayerJsException("Could not extract signature timestamp from JavaScript code")
            cacheFailure(state, e)
            throw e
        }
        state.sts = value
        maybeDropJs(state)
        return value
    }

    /**
     * a.b (standalone path of a.a): build the deobfuscation script once per
     * player (a.g, with its failure cached like the original's `e` field) and
     * run it through the [JsEngine].
     */
    suspend fun decipherSignature(playerUrl: String, encryptedSig: String): String {
        val state = stateFor(playerUrl)
        state.sigBuildFailure?.let { throw it }
        val js = ensureJs(playerUrl, state)
        if (state.sigFuncName == null) {
            runCatching { SigFunctionLocator.locate(js) }.getOrNull()?.let {
                state.sigFuncName = it.funcName
            }
        }
        val script = state.sigScript ?: try {
            PlayerScriptAssembler.buildDeobfuscationScript(js).also { state.sigScript = it }
        } catch (e: PlayerJsException) {
            state.sigBuildFailure = e
            throw e
        }
        val result = try {
            jsEngine.callFunction(script, "deobfuscate", encryptedSig)
        } catch (e: JsEngineException) {
            throw PlayerJsException("Could not run signature parameter deobfuscation JavaScript function", e)
        }
        return result ?: ""
    }

    /**
     * a.m/a.d + deobfuscation/a: rewrite one obfuscated `n` value. Results are
     * cached per player instance (a.a map in the original). A result equal to
     * the input is rejected with the source's exact message.
     */
    suspend fun decipherNParam(playerUrl: String, nValue: String): String {
        val state = stateFor(playerUrl)
        state.nCache[nValue]?.let { return it }
        val js = ensureJs(playerUrl, state)
        state.nBuildFailure?.let { throw it }
        val result = try {
            val cachedScript = state.nScript
            val cachedName = state.nFuncName
            if (cachedScript != null && cachedName != null) {
                // A previous chain run already produced this player's
                // script (the template suppliers cache theirs the same
                // way); execution failure here is final, as before.
                runNScript(cachedScript, cachedName, nValue)
                    ?: throw PlayerJsException(
                        "Could not run throttling parameter deobfuscation JavaScript function"
                    )
            } else {
                runNsigChain(js, state, nValue)
            }
        } catch (e: PlayerJsException) {
            state.nBuildFailure = e
            throw e
        }
        if (result == nValue) {
            throw PlayerJsException("deobfuscated param is same as obfuscated!!!")
        }
        state.nCache[nValue] = result
        state.nSucceeded = true
        maybeDropJs(state)
        return result
    }

    /**
     * K7-A1: the recovered `o.eg1` composite (doc 04 §2.2) — suppliers
     * in order: znc "webview" (no WebView bridge on desktop: yields
     * nothing, the leg is skipped), vd7 "new_pipe" (the injected
     * [nFunctionNameResolver] — `l9d.b` by default — plus the
     * `deobfuscation/a` template), iz1 "dlp" ([DlpNFunctionNameResolver]
     * plus the same template), t2d "youtube_js"
     * ([DescrambleNSig]). First non-empty result wins and its script is
     * cached on [state]; failures are caught per supplier, the first is
     * remembered and rethrown when all fail (wrapped as
     * "deobfuscated fail" when it is not already a [PlayerJsException]);
     * all-empty yields "can not deobfuscate param" — `eg1.a` verbatim.
     */
    private suspend fun runNsigChain(js: String, state: PlayerState, nValue: String): String {
        val sigName = state.sigFuncName
            ?: SigFunctionLocator.locate(js).funcName.also { state.sigFuncName = it }
        var firstFailure: Exception? = null

        suspend fun attempt(build: suspend () -> String?): String? =
            try {
                build()
            } catch (e: Exception) {
                if (firstFailure == null) firstFailure = e
                null
            }

        // vd7 "new_pipe": l9d.b name resolution + deobfuscation/a template.
        attempt {
            val name = nFunctionNameResolver.resolve(js, sigName)
            if (name == null) {
                null
            } else {
                val script = assembleTemplateScript(js, name)
                runNScript(script, name, nValue)?.also {
                    state.nScript = script
                    state.nFuncName = name
                }
            }
        }?.let { return it }

        // iz1 "dlp": own resolver + the same template.
        attempt {
            val name = DlpNFunctionNameResolver.resolve(js, sigName)
            if (name == null) {
                null
            } else {
                val script = assembleTemplateScript(js, name)
                runNScript(script, name, nValue)?.also {
                    state.nScript = script
                    state.nFuncName = name
                }
            }
        }?.let { return it }

        // t2d "youtube_js": self-contained descramble script.
        attempt {
            val script = DescrambleNSig.extractScript(js)
            runNScript(script, DescrambleNSig.FUNCTION_NAME, nValue)?.also {
                state.nScript = script
                state.nFuncName = DescrambleNSig.FUNCTION_NAME
            }
        }?.let { return it }

        val failure = firstFailure
        if (failure != null) {
            throw if (failure is PlayerJsException) failure
            else PlayerJsException("deobfuscated fail", failure)
        }
        throw PlayerJsException("can not deobfuscate param")
    }

    /**
     * The `deobfuscation/a` template assembly (doc 04 §2.3/§3.1):
     * FunctionExtractor parts for [name], assembled by `ne8.d` (preamble
     * prepend + guard strip). An empty assembly falls back to the bare
     * definition, mirroring `a.d`'s empty-result fallback to the
     * candidate script.
     */
    private fun assembleTemplateScript(js: String, name: String): String {
        val (params, body) = try {
            NFunctionExtractor.extractFunctionParts(js, name)
        } catch (e: Exception) {
            throw PlayerJsException(
                "Could not get throttling parameter deobfuscation JavaScript function",
                e
            )
        }
        val definition = "$name=function($params)$body"
        val assembled = Ne8Preamble.assemble(listOf(params), definition, js)
        return assembled.ifEmpty { definition }
    }

    /** Run one n script on the standalone engine (`zf5.b`); null/empty = no result. */
    private suspend fun runNScript(script: String, funcName: String, nValue: String): String? {
        val result = try {
            jsEngine.callFunction(script, funcName, nValue)
        } catch (e: JsEngineException) {
            throw PlayerJsException(
                "Could not run throttling parameter deobfuscation JavaScript function",
                e
            )
        }
        return result?.takeIf { it.isNotEmpty() }
    }

}

// ---------------------------------------------------------------------------
// Per-format driver (Parser.decipherLocal / resolveNParam)
// ---------------------------------------------------------------------------

/** Applies sig + nsig deciphering to every format of an extraction result. */
interface SignatureDecipherer {
    suspend fun decipherFormats(info: ExtractedMediaInfo): ExtractedMediaInfo
}

/**
 * `Parser.decipherLocal` port: for each cipher-carrying format, decipher the
 * signature and append it under the format's `sp` parameter name to the base
 * URL taken from the cipher's `url=` part; then rewrite the `n` query
 * parameter of every format URL. Failures are wrapped exactly like the
 * original: `ExtractionException(OTHER, ERR_DECIPHER=7, "local decipher fail
 * sig: …" / "local decipher fail n: …")`, which fails the calling client
 * attempt in the extractor sweep.
 *
 * Formats are deduplicated by identity across the all/quick lists (the same
 * instance may appear in several lists) and each list is rebuilt from the
 * deciphered copies. Formats without a cipher pass through untouched except
 * for the `n` rewrite, mirroring `resolveNParam`.
 */
class PlayerJsDecipherer(
    private val manager: PlayerJsManager
) : SignatureDecipherer {

    override suspend fun decipherFormats(info: ExtractedMediaInfo): ExtractedMediaInfo {
        val ordered = mutableListOf<FormatOption>()
        val deciphered = IdentityHashMap<FormatOption, FormatOption>()
        for (list in listOf(info.allFormats, info.quickVideoFormats, info.quickMusicFormats)) {
            for (format in list) {
                if (!deciphered.containsKey(format)) {
                    deciphered[format] = format
                    ordered += format
                }
            }
        }

        // Player URL fallback: formats parsed without a playerUrl resolve one
        // from the watch page, once per decipherFormats call.
        val needsFallback = ordered.any {
            it.playerUrl.isBlank() && (it.requiresDecipher || !it.downloadUrl.isNullOrBlank())
        }
        val fallbackPlayerUrl = if (needsFallback) {
            YouTubeExtractor.parseVideoId(info.url)?.let { manager.discoverPlayerUrl(it) }
        } else {
            null
        }
        fun playerUrlFor(format: FormatOption): String =
            format.playerUrl.ifBlank { fallbackPlayerUrl ?: "" }

        // Pass 1 — signatures (decipherLocal's per-format loop).
        for (format in ordered) {
            if (!format.requiresDecipher || format.encryptedSignature.isEmpty()) continue
            val cipherParts = parseQueryString(format.signatureCipher)
            val baseUrl = cipherParts["url"] ?: format.downloadUrl
                ?: throw ExtractionException(
                    ExtractError.OTHER,
                    ExtractionException.ERR_DECIPHER,
                    "local decipher fail sig: missing base url in signatureCipher",
                    null
                )
            val sp = format.signatureParameter.ifBlank { cipherParts["sp"] ?: "sig" }
            val encrypted = format.encryptedSignature.ifBlank {
                cipherParts["s"] ?: cipherParts["sig"] ?: ""
            }
            val plain = try {
                manager.decipherSignature(playerUrlFor(format), encrypted)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                throw ExtractionException(
                    ExtractError.OTHER,
                    ExtractionException.ERR_DECIPHER,
                    "local decipher fail sig: ${e.message}",
                    e
                )
            }
            val sep = if (baseUrl.contains('?')) "&" else "?"
            val newUrl = "$baseUrl$sep$sp=$plain"
            deciphered[format] = format.copy(
                downloadUrl = newUrl,
                playUrl = newUrl,
                requiresDecipher = false
            )
        }

        // Pass 2 — n-parameter rewrite (resolveNParam, over every format URL).
        for (format in ordered) {
            val current = deciphered.getValue(format)
            val url = current.downloadUrl
            if (url.isNullOrBlank()) continue
            val rewritten = rewriteNParam(url, playerUrlFor(current))
            if (rewritten != url) {
                deciphered[format] = current.copy(
                    downloadUrl = rewritten,
                    playUrl = current.playUrl?.let { p ->
                        if (p == url) rewritten else rewriteNParam(p, playerUrlFor(current))
                    }
                )
            }
        }

        fun rebuild(list: List<FormatOption>): List<FormatOption> =
            list.map { deciphered[it] ?: it }

        val newAll = rebuild(info.allFormats)
        var directPlay = info.directPlayUrl
        var directAudio = info.directAudioUrl
        if (directPlay == null) {
            directPlay = newAll.firstOrNull {
                it.group == MediaKind.VIDEO &&
                    it.acodec.isNotBlank() && it.acodec != "none" &&
                    !it.downloadUrl.isNullOrBlank()
            }?.downloadUrl
        }
        if (directAudio == null) {
            directAudio = newAll.firstOrNull {
                it.group == MediaKind.AUDIO && !it.downloadUrl.isNullOrBlank()
            }?.downloadUrl
        }

        return info.copy(
            quickMusicFormats = rebuild(info.quickMusicFormats),
            quickVideoFormats = rebuild(info.quickVideoFormats),
            allFormats = newAll,
            directPlayUrl = directPlay,
            directAudioUrl = directAudio
        )
    }

    /** Rewrite the `n` param of [url]; throws the wrapped ERR_DECIPHER on failure. */
    private suspend fun rewriteNParam(url: String, playerUrl: String): String {
        val rawN = rawQueryParam(url, "n") ?: return url
        if (rawN.isEmpty()) return url
        val plain = try {
            manager.decipherNParam(playerUrl, urlDecode(rawN))
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_DECIPHER,
                "local decipher fail n: ${e.message}",
                e
            )
        }
        // a.m replaces the obfuscated value substring in the full URL.
        return url.replace(rawN, plain)
    }

    companion object {
        /** Query-string split with URL-decoding, as in the K1 parser. */
        fun parseQueryString(qs: String): Map<String, String> {
            val out = mutableMapOf<String, String>()
            for (pair in qs.split('&')) {
                if (pair.isEmpty()) continue
                val idx = pair.indexOf('=')
                if (idx < 0) {
                    out[urlDecode(pair)] = ""
                } else {
                    out[urlDecode(pair.substring(0, idx))] = urlDecode(pair.substring(idx + 1))
                }
            }
            return out
        }

        /** Raw (still-encoded) value of a query parameter, or null when absent. */
        fun rawQueryParam(url: String, name: String): String? {
            val qs = url.substringAfter('?', "")
            if (qs.isEmpty()) return null
            for (pair in qs.split('&')) {
                val idx = pair.indexOf('=')
                if (idx < 0) continue
                if (urlDecode(pair.substring(0, idx)) == name) {
                    return pair.substring(idx + 1)
                }
            }
            return null
        }

        fun urlDecode(s: String): String =
            runCatching { URLDecoder.decode(s, "UTF-8") }.getOrDefault(s)
    }
}
