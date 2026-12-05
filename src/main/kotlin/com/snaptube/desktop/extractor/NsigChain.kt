package com.snaptube.desktop.extractor

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonPrimitive

/**
 * The recovered nsig supplier chain (`o.eg1`, type "combine"), RE
 * doc 04 §2 — restructured in Wave K8.2 into the recovered supplier
 * structure as distinguishable stages:
 *
 *  1. [ZncWebViewLeg] — `znc`, type "webview": FIRST on a modern
 *     player. Tries `l9d.b` (Result-wrapped, failure → null); on no
 *     result, the URL-helper fallback (`b.j` → the `g.*` helper
 *     class, URL-helper mode). Builds its script via [Oe8Scripts]
 *     (`oe8.a` plain / `oe8.b` URL-helper) and executes through the
 *     [WebViewDecipherBridge] seam as `ymc.i().b(script, fnName,
 *     nValue)`. The resolved name is cached in a volatile field; a
 *     `ymc.l`-classified failure clears the cache ([reset]).
 *  2. [TemplateNsigLeg] "new_pipe" — `vd7`: name resolution is
 *     `l9d.b` VERBATIM ([PatternNFunctionNameResolver]); execution is
 *     the `deobfuscation/a` template (see [TemplateNsigLeg]).
 *  3. [TemplateNsigLeg] "dlp" — `iz1`: its own resolver
 *     ([DlpNFunctionNameResolver]), same template. The composite adds
 *     it only on SDK >= 23 and its pattern stage is SDK >= 26 gated —
 *     desktop takes the modern branches unconditionally.
 *  4. [DescrambleNsigLeg] — `t2d`, type "youtube_js": no template;
 *     its own descramble pattern ([DescrambleNSig]) + `zf5.b`.
 *
 * [Eg1NsigChain] is `eg1.a` verbatim: suppliers are tried in order,
 * the first non-empty result wins; failures are caught per supplier,
 * the FIRST failure is remembered and rethrown if all fail (wrapped
 * as `ParsingException("deobfuscated fail", e)` when it is not
 * already one); if every supplier returned empty without throwing,
 * the failure is `ParsingException("can not deobfuscate param")`.
 *
 * The stages the legs are built from ([Yf5], [L9dSourceExtraction],
 * [Oe8Scripts], [Zf5Stage], [UrlHelperClassExtractor]) live in
 * DecipherStages.kt.
 */

// ---------------------------------------------------------------------------
// o.bi2 / o.ci2 — the supplier interface + its input value class
// ---------------------------------------------------------------------------

/**
 * Mirror of `o.ci2` (`DeobfuscationInput(playerCode=<base.js>,
 * knownSignature=<JsFuncSignature>)` — the class's own `toString()`).
 */
data class DeobfuscationInput(
    val playerCode: String,
    val knownSignature: JsFuncSignature?
)

/** Mirror of `o.bi2`: one nsig supplier leg. */
interface NsigSupplierLeg {
    /** The recovered type name (`bi2.getType()`). */
    val type: String

    /**
     * `bi2.a(input, obfuscatedParam)`: the deobfuscated value, or
     * null/empty for "no result" (the composite then tries the next
     * leg). Failures throw, as in the source.
     */
    suspend fun deobfuscate(input: DeobfuscationInput, nValue: String): String?
}

// ---------------------------------------------------------------------------
// o.eg1 — the composite dispatcher (type "combine")
// ---------------------------------------------------------------------------

/**
 * Port of `o.eg1`: the ordered composite. The constructor's SDK >= 23
 * gate for the dlp leg is taken unconditionally on desktop (there is
 * no SDK; the modern branch is the only honest one, as in K7).
 */
class Eg1NsigChain(private val legs: List<NsigSupplierLeg>) : NsigSupplierLeg {

    override val type: String = "combine"

    /** The leg that produced the most recent successful result, if any. */
    var lastWinningLeg: NsigSupplierLeg? = null
        private set

    override suspend fun deobfuscate(input: DeobfuscationInput, nValue: String): String {
        var firstFailure: PlayerJsException? = null
        for (leg in legs) {
            try {
                val result = leg.deobfuscate(input, nValue)
                if (!result.isNullOrEmpty()) {
                    lastWinningLeg = leg
                    return result
                }
            } catch (e: Exception) {
                if (firstFailure == null) {
                    firstFailure = if (e is PlayerJsException) {
                        e
                    } else {
                        PlayerJsException("deobfuscated fail", e)
                    }
                }
            }
        }
        if (firstFailure != null) throw firstFailure
        throw PlayerJsException("can not deobfuscate param")
    }
}

// ---------------------------------------------------------------------------
// o.ymc.l — the WebView failure classification znc's cache reset uses
// ---------------------------------------------------------------------------

/**
 * Port of `o.ymc.l(Throwable)`, recovered VERBATIM from the full-dex
 * deposit of `o/ymc.java` (no inference was needed): walk the cause
 * chain (at most 16 links) and report true iff any link's message
 * matches the pattern `Function \S+ is not defined` (a `find()`, not
 * a full match). This is the classification under which `znc` clears
 * its cached function name after a WebView execution failure.
 */
object YmcFailureClassification {

    private val PATTERN = Regex("""Function \S+ is not defined""")

    fun isCacheClearingFailure(throwable: Throwable?): Boolean {
        var current = throwable
        var i = 0
        while (current != null && i < 16) {
            val message = current.message
            if (message != null && PATTERN.containsMatchIn(message)) {
                return true
            }
            current = current.cause
            i++
        }
        return false
    }
}

// ---------------------------------------------------------------------------
// o.znc — the WebView leg (type "webview"), FIRST in the chain
// ---------------------------------------------------------------------------

/**
 * Faithful port of `o.znc` (doc 04 §2.3/§2.4), driven through the
 * [WebViewDecipherBridge] seam (the `ymc.i().b(...)` call):
 *
 *  - Name resolution runs only when no name is cached and the player
 *    code is non-empty: first `l9d.b(playerJs)` (the injected legacy
 *    resolver), Result-wrapped — ANY failure becomes null. If that
 *    yields nothing, the URL-helper fallback: [UrlHelperClassExtractor]
 *    (`b.j`) extracts the `g.*` helper class from the known signature;
 *    on success the leg caches the literal [DEOBFUSCATE_FUNCTION]
 *    name and marks URL-helper mode ([urlHelperMode]).
 *  - Script building via [Oe8Scripts]: `oe8.a(js, name)` (plain) or
 *    `oe8.b(js, helperClass)` (URL-helper). When a name is already
 *    cached the script is the empty string, exactly as the source
 *    (its `strB` stays `""` on the cached path) — the bridge receives
 *    it verbatim.
 *  - No resolved name → `ParsingException("Parse nFunctionName fail
 *    (both legacy and URL helper approaches failed)")`, verbatim.
 *  - Execution failure: when [YmcFailureClassification] classifies it
 *    (`ymc.l`), the cache is cleared via [reset] (the leg's `b()`);
 *    the failure itself is rethrown either way.
 *
 * On a WebView-less host the bridge is
 * [UnavailableWebViewDecipherBridge], whose calls throw
 * `WebView init fail` exactly as `ymc.b` does without a WebView — so
 * the leg throws and the chain falls through to `vd7`, the original's
 * own next step. The LEG is fully implemented regardless of host;
 * only the bridge is absent on desktop.
 */
class ZncWebViewLeg(
    private val bridge: WebViewDecipherBridge,
    private val legacyResolver: NFunctionNameResolver = PatternNFunctionNameResolver
) : NsigSupplierLeg {

    override val type: String = "webview"

    /** The cached resolved name (`znc.a`, volatile in the source). */
    @Volatile
    var resolvedName: String? = null
        private set

    /** URL-helper mode flag (`znc.c`, volatile in the source). */
    @Volatile
    var urlHelperMode: Boolean = false
        private set

    /** `znc.b()`: clear the cached name and the URL-helper flag. */
    fun reset() {
        resolvedName = null
        urlHelperMode = false
    }

    override suspend fun deobfuscate(input: DeobfuscationInput, nValue: String): String? {
        val playerJs = input.playerCode
        var script = ""
        val cached = resolvedName
        if ((cached.isNullOrEmpty()) && playerJs.isNotEmpty()) {
            val legacy = runCatching {
                legacyResolver.resolve(playerJs, input.knownSignature?.funcName ?: "")
            }.getOrNull()
            if (legacy.isNullOrEmpty()) {
                val helper = UrlHelperClassExtractor.extract(playerJs, input.knownSignature)
                if (!helper.isNullOrEmpty()) {
                    resolvedName = DEOBFUSCATE_FUNCTION
                    urlHelperMode = true
                    script = Oe8Scripts.urlHelper(playerJs, helper)
                }
            } else {
                resolvedName = legacy
                script = Oe8Scripts.plain(playerJs, legacy)
            }
        }
        val name = resolvedName
        if (name.isNullOrEmpty()) {
            throw PlayerJsException(
                "Parse nFunctionName fail (both legacy and URL helper approaches failed)"
            )
        }
        try {
            return bridge.executeDecipher(script, name, nValue)
        } catch (e: Exception) {
            if (YmcFailureClassification.isCacheClearingFailure(e)) {
                reset()
            }
            throw e
        }
    }

    companion object {
        /** `znc.b` field: the literal URL-helper function name. */
        const val DEOBFUSCATE_FUNCTION = "__n_deobfuscate"
    }
}

// ---------------------------------------------------------------------------
// deobfuscation/a — the template the vd7/iz1 legs share
// ---------------------------------------------------------------------------

/**
 * The `deobfuscation/a.b` + `ne8.d` assembly (doc 04 §2.3/§3.1),
 * ported at its recovered shape (Wave K8.2 — this replaces the K7
 * assembly, which built the definition from FunctionExtractor parts):
 *
 *  1. `FunctionExtractor.a(candidateSource, name)` extracts the
 *     (params, body) parts FROM THE CANDIDATE SOURCE (`l9d.a`'s
 *     output), not from the player JS.
 *  2. `ne8.d(parts, candidateSource, playerJs)` assembles: the
 *     preamble (extracted from the PLAYER JS) is prepended to the
 *     candidate source and the guard clause is stripped
 *     ([Ne8Preamble.assemble]).
 *  3. `a.d`'s fallback: ANY exception in the above, or an empty
 *     result, yields the candidate source unchanged.
 */
object TemplateScriptAssembly {

    fun assemble(name: String, candidateSource: String, playerJs: String): String {
        val assembled = try {
            val (params, body) = NFunctionExtractor.extractFunctionParts(candidateSource, name)
            Ne8Preamble.assemble(listOf(params, body), candidateSource, playerJs)
        } catch (e: Exception) {
            return candidateSource
        }
        return assembled.ifEmpty { candidateSource }
    }
}

/**
 * Port of the abstract `deobfuscation/a` template, shared by `vd7`
 * ("new_pipe") and `iz1` ("dlp") — the subclasses differ only in
 * [resolveName] (`a.c`) and [type]:
 *
 *  - Build (once per instance): `name = c(playerJs)`, then
 *    `script = a.d(name, l9d.a(playerJs, name), playerJs)` — the
 *    candidate source from [L9dSourceExtraction] assembled by
 *    [TemplateScriptAssembly]. A [PlayerJsException] build failure is
 *    cached in the `a.c` field and rethrown on EVERY later call; any
 *    other build exception is cached as
 *    `ParsingException("Could not get throttling parameter
 *    deobfuscation JavaScript function", e)` and the ORIGINAL
 *    exception is rethrown for this call (the source's exact shape).
 *  - Execute: `zf5.b(script, name, nValue)` via [Zf5Stage]; a failure
 *    is wrapped as `ParsingException("Could not run throttling
 *    parameter deobfuscation JavaScript function", e)` and is NOT
 *    cached (the source caches build failures only).
 */
class TemplateNsigLeg(
    override val type: String,
    private val zf5: Zf5Stage,
    private val nameResolver: (playerJs: String) -> String?
) : NsigSupplierLeg {

    /** The resolved function name (`a.a` field), once built. */
    var resolvedName: String? = null
        private set

    /** The assembled script (`a.b` field), once built. */
    var assembledScript: String? = null
        private set

    /** The cached build failure (`a.c` field). */
    private var cachedFailure: PlayerJsException? = null

    /** `a.c(playerJs)`: this leg's name resolution. */
    fun resolveName(playerJs: String): String? = nameResolver(playerJs)

    override suspend fun deobfuscate(input: DeobfuscationInput, nValue: String): String? {
        cachedFailure?.let { throw it }
        if (assembledScript == null) {
            try {
                val name = resolveName(input.playerCode)
                    ?: throw PlayerJsException("n function name resolution returned no name")
                resolvedName = name
                val candidate = L9dSourceExtraction.extract(input.playerCode, name, zf5)
                assembledScript = TemplateScriptAssembly.assemble(name, candidate, input.playerCode)
            } catch (e: PlayerJsException) {
                cachedFailure = e
                throw e
            } catch (e: Exception) {
                cachedFailure = PlayerJsException(
                    "Could not get throttling parameter deobfuscation JavaScript function",
                    e
                )
                throw e
            }
        }
        try {
            return zf5.execute(assembledScript!!, resolvedName!!, nValue)
        } catch (e: Exception) {
            throw PlayerJsException(
                "Could not run throttling parameter deobfuscation JavaScript function",
                e
            )
        }
    }
}

// ---------------------------------------------------------------------------
// o.t2d — the "youtube_js" descramble leg
// ---------------------------------------------------------------------------

/**
 * Port of `o.t2d`: builds its script once via [DescrambleNSig]
 * (`t2d.b`), caching a build failure in the `t2d.b` field and
 * rethrowing it on later calls; execution is `zf5.b(script,
 * "descramble_nsig", nValue)`, failures wrapped as
 * `ParsingException("Could not run throttling parameter
 * deobfuscation JavaScript function", e)` (not cached).
 */
class DescrambleNsigLeg(private val zf5: Zf5Stage) : NsigSupplierLeg {

    override val type: String = "youtube_js"

    /** The built descramble script (`t2d.a` field), once built. */
    var assembledScript: String? = null
        private set

    /** The cached build failure (`t2d.b` field). */
    private var cachedFailure: PlayerJsException? = null

    override suspend fun deobfuscate(input: DeobfuscationInput, nValue: String): String? {
        cachedFailure?.let { throw it }
        if (assembledScript == null) {
            try {
                assembledScript = DescrambleNSig.extractScript(input.playerCode)
            } catch (e: PlayerJsException) {
                cachedFailure = e
                throw e
            } catch (e: Exception) {
                cachedFailure = PlayerJsException(
                    "Could not get throttling parameter deobfuscation JavaScript function",
                    e
                )
                throw e
            }
        }
        try {
            return zf5.execute(assembledScript!!, DescrambleNSig.FUNCTION_NAME, nValue)
        } catch (e: Exception) {
            throw PlayerJsException(
                "Could not run throttling parameter deobfuscation JavaScript function",
                e
            )
        }
    }
}

// ---------------------------------------------------------------------------
// o.ne8 — preamble extraction + script assembly (doc 04 §3.1)
// ---------------------------------------------------------------------------

/**
 * Port of `o.ne8`: `c()` picks pattern `a` on SDK >= 26 (named groups)
 * and `b` below it; desktop takes the `a` branch (documented modern
 * analogue). `d()` is the script assembler used by the
 * `deobfuscation/a` template: prepend the preamble statement (the n/sig
 * functions index into its array), then strip the player's guard
 * clause so the extracted function does not early-return in the
 * standalone engine.
 */
object Ne8Preamble {

    /** `ne8.a` result: (code, name, value) — all null when no preamble matches. */
    data class Preamble(val code: String, val name: String, val value: String)

    // ne8.a's pattern, verbatim (named groups q1/code/name/value/q2/q3/q4).
    private val PATTERN_A = Regex(
        "(?x)(?<q1>[\"'])use\\s+strict\\k<q1>;\\s*(?<code>var\\s+(?<name>[a-zA-Z0-9_${'$'}]+)\\s*=\\s*(?<value>(?<q2>[\"'])((?:(?!\\k<q2>).|\\\\.)+)\\k<q2>\\.split\\((?<q3>[\"'])((?:(?!\\k<q3>).)+)\\k<q3>\\)|\\[\\s*(?:(?<q4>[\"'])(?:(?!\\k<q4>).|\\\\.)*\\k<q4>\\s*,?\\s*)+]))[;,]"
    )

    /** `ne8.c(js)` (SDK >= 26 branch): the preamble statement, or null. */
    fun extract(js: String): Preamble? {
        val m = PATTERN_A.find(js) ?: return null
        val code = m.groups["code"]?.value ?: return null
        val name = m.groups["name"]?.value ?: return null
        val value = m.groups["value"]?.value ?: return null
        return Preamble(code, name, value)
    }

    /**
     * `ne8.d(funcParts, assembled, playerJs)`: prepend the preamble
     * (when code+name are present) and strip the guard statement
     * `; if (typeof <ident> === "undefined" | <preambleName>[<digits>])
     * return <funcParts[0]>;`. [funcParts] mirrors
     * FunctionExtractor.a's array; element 0 is the params string,
     * which the source quotes VERBATIM as the guard's return
     * expression (`Pattern.quote(list.get(0))`).
     */
    fun assemble(funcParts: List<String>, assembled: String, js: String): String {
        var script = assembled
        val preamble = extract(js)
        if (preamble != null) {
            script = preamble.code + "; " + script
        }
        val firstPart = funcParts.firstOrNull()?.trim().orEmpty()
        if (firstPart.isNotEmpty()) {
            val undefinedAlt = "([\"'])undefined\\1"
            val alt = if (preamble != null) {
                "(?:$undefinedAlt|${Regex.escape(preamble.name)}\\[\\d+\\])"
            } else {
                undefinedAlt
            }
            val guard = Regex(
                ";\\s*if\\s*\\(\\s*typeof\\s+[a-zA-Z0-9_${'$'}]+\\s*===?\\s*$alt\\s*\\)\\s*return\\s+" +
                    Regex.escape(firstPart) + ";"
            )
            script = guard.replace(script, ";")
        }
        return script
    }
}

// ---------------------------------------------------------------------------
// o.iz1 — the "dlp" supplier's name resolver (doc 04 §2.3)
// ---------------------------------------------------------------------------

/**
 * Port of `o.iz1`'s name resolution (`c()` = `e()`): on SDK >= 26 the
 * `f()` pattern stage runs first (gated by the same legacy markers as
 * `l9d.d`, via [PatternNFunctionNameResolver.hasLegacyMarker]); any
 * failure falls back to `h()` (the `_w8_` pattern). An `f()` result
 * with an array index is resolved through the
 * `var <name> = [ ... ]` literal. Desktop takes the SDK >= 26 branch
 * unconditionally (the original's `g()` gate).
 */
object DlpNFunctionNameResolver : NFunctionNameResolver {

    // iz1.d / iz1.e / iz1.f, verbatim (DOTALL = Java flag 32), named
    // groups stridx/var/nfunc/idx as in the source.
    private val PATTERN_D = Regex(
        "(?:\\.get\\(\"n\"\\)\\)&&\\(b=|(?:b=String\\.fromCharCode\\(110\\)|(?<stridx>[a-zA-Z0-9_${'$'}.]+)&&\\(b=\"nn\"\\[\\+(\\1)\\])(?:,[a-zA-Z0-9_${'$'}]+\\(a\\))?,c=a\\.(?:get\\(b\\)|[a-zA-Z0-9_${'$'}]+\\[b\\]\\|\\|null)\\)&&\\(c=|\\b(?<var>[a-zA-Z0-9_${'$'}]+)=)(?<nfunc>[a-zA-Z0-9_${'$'}]+)(?:\\[(?<idx>\\d+)\\])?\\([a-zA-Z]\\)",
        RegexOption.DOT_MATCHES_ALL
    )
    private val PATTERN_E = Regex(
        "(?:\\.get\\(\"n\"\\)\\)&&\\(b=|(?:b=String\\.fromCharCode\\(110\\)|(?<stridx>[a-zA-Z0-9_${'$'}.]+)&&\\(b=\"nn\"\\[\\+(\\1)\\])(?:,[a-zA-Z0-9_${'$'}]+\\(a\\))?,c=a\\.(?:get\\(b\\)|[a-zA-Z0-9_${'$'}]+\\[b\\]\\|\\|null)\\)&&\\(c=|\\b(?<var>[a-zA-Z0-9_${'$'}]+)=)(?<nfunc>[a-zA-Z0-9_${'$'}]+)(?:\\[(?<idx>\\d+)\\])?\\([a-zA-Z]\\)(,[a-zA-Z0-9_${'$'}]+\\.set\\((?:\"n+\"|[a-zA-Z0-9_${'$'}]+)\\,(\\3)\\))",
        RegexOption.DOT_MATCHES_ALL
    )
    private val PATTERN_F = Regex(
        ";\\s*([a-zA-Z0-9_${'$'}]+)\\s*=\\s*function\\([a-zA-Z0-9_${'$'}]+\\)\\s*\\{(?:(?!\\};).)+?return\\s*[\"'][\\w-]+_w8_[\"']\\s*\\+\\s*[a-zA-Z0-9_${'$'}]+",
        RegexOption.DOT_MATCHES_ALL
    )

    override fun resolve(js: String, sigFuncName: String): String? {
        // iz1.e: g() first; an indexed result resolves through the array.
        val (name, index) = g(js)
        if (index < 0) return name
        val arrayMatch = Regex("var " + Regex.escape(name) + "\\s*=\\s*(\\[.+?])\\s*[,;]")
            .find(js)
            ?: throw PlayerJsException("dlp function name not found!")
        val elements = try {
            Json.parseToJsonElement(arrayMatch.groupValues[1]).jsonArray
        } catch (e: Exception) {
            throw PlayerJsException("dlp function name not found!", e)
        }
        return elements.getOrNull(index)?.jsonPrimitive?.contentOrNull
            ?: throw PlayerJsException("dlp function name not found!")
    }

    /** iz1.g: f() on SDK >= 26, h() on any failure. */
    private fun g(js: String): Pair<String, Int> =
        try {
            f(js)
        } catch (e: Exception) {
            h(js)
        }

    /** iz1.f: the two-pattern stage (legacy-marker gated). */
    private fun f(js: String): Pair<String, Int> {
        if (!PatternNFunctionNameResolver.hasLegacyMarker(js)) {
            throw PlayerJsException("skip dlp n function patterns: legacy markers absent in player code")
        }
        var foundName: String? = null
        var foundIdx: String? = null
        for (m in PATTERN_D.findAll(js)) {
            val varGroup = m.groups["var"]?.value
            val nfunc = m.groups["nfunc"]?.value
            val idx = m.groups["idx"]?.value
            if (varGroup.isNullOrEmpty()) {
                foundName = nfunc
                foundIdx = idx
                break
            }
            val end = m.range.last + 1
            val close = js.indexOf("};", end)
            if (close < 0) {
                // The source's substring() throws here; g() falls back to h().
                throw PlayerJsException("dlp pattern stage substring failure")
            }
            val m2 = PATTERN_E.find(m.value + js.substring(end, close))
            if (m2 != null) {
                foundName = m2.groups["nfunc"]?.value
                foundIdx = m2.groups["idx"]?.value
                break
            }
            foundIdx = idx
        }
        val index = foundIdx?.toIntOrNull() ?: -1
        if (foundName.isNullOrEmpty()) {
            throw PlayerJsException("function name first match fail")
        }
        return foundName to index
    }

    /** iz1.h: the `_w8_` fallback pattern. */
    private fun h(js: String): Pair<String, Int> {
        val m = PATTERN_F.find(js)
            ?: throw PlayerJsException("dlp fallback n function find fail")
        return m.groupValues[1] to -1
    }
}

// ---------------------------------------------------------------------------
// o.t2d — the "youtube_js" supplier's descramble script (doc 04 §2.3)
// ---------------------------------------------------------------------------

/**
 * Port of `o.t2d.b`: extract the split/join descramble body and wrap it
 * as `descramble_nsig=function(a){var <body>;`. The supplier executes
 * it on the standalone engine under the fixed name `descramble_nsig`.
 */
object DescrambleNSig {

    const val FUNCTION_NAME = "descramble_nsig"

    // t2d.c, verbatim (DOTALL = Java flag 32).
    private val PATTERN_C = Regex(
        """b=(?:a\.split\(|String\.prototype\.split\.call\(a,)\n?(?:""|\("",""\)|a\.slice\(0,0\))\).*?\}return (?:b\.join\(|Array\.prototype\.join\.call\(b,)\n?(?:""|\("",""\))\)\}""",
        RegexOption.DOT_MATCHES_ALL
    )

    /** The ready-to-run script, or the source's exact failure. */
    fun extractScript(js: String): String {
        val m = PATTERN_C.find(js)
            ?: throw PlayerJsException("Failed to extract n-token decipher algorithm")
        return "descramble_nsig=function(a){var " + m.value + ";"
    }
}
