package com.snaptube.desktop.extractor

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonPrimitive

/**
 * Wave K7-A1 — the recovered nsig supplier chain (`o.eg1`, type
 * "combine"), RE phase-1 doc 04 §2. The port previously modelled
 * `o.l9d.b` as THE n-function supplier; the recovered chain shows l9d
 * is one resolver used by two of four ordered suppliers:
 *
 *  1. `znc` — type "webview": tries `l9d.b`, else the URL-helper class
 *     from the known sig signature, and executes in the WebView bridge
 *     (`ymc`). Desktop has no WebView bridge, so this leg yields
 *     nothing here (the same host-absence treatment as the PO-token
 *     WebView seams); [PlayerJsManager] skips straight to leg 2.
 *  2. `vd7` — type "new_pipe": name resolution is `l9d.b` VERBATIM
 *     ([PatternNFunctionNameResolver]); execution is the
 *     `deobfuscation/a` template (FunctionExtractor parts + `ne8.d`
 *     assembly) on the standalone engine (`zf5` = [JsEngine]).
 *  3. `iz1` — type "dlp": its own resolver ([DlpNFunctionNameResolver]),
 *     gated in the original on SDK >= 23 (the composite adds it only
 *     then) with its pattern stage additionally gated on SDK >= 26 —
 *     desktop takes the modern branch unconditionally. Same template
 *     execution as vd7.
 *  4. `t2d` — type "youtube_js": no template; its own descramble
 *     pattern produces a ready script ([DescrambleNSig]).
 *
 * `eg1.a` semantics: suppliers are tried in order, the first non-empty
 * result wins; failures are caught per supplier, the FIRST failure is
 * remembered and rethrown if all fail (wrapped as
 * `ParsingException("deobfuscated fail", e)` when it is not already
 * one); if every supplier returned empty without throwing, the failure
 * is `ParsingException("can not deobfuscate param")`.
 */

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
     * return <funcParts[0]>;`. [funcParts] mirrors FunctionExtractor.a's
     * array; element 0 is the params string, whose first identifier is
     * the guard's return expression for the single-parameter functions
     * this guard shape occurs in.
     */
    fun assemble(funcParts: List<String>, assembled: String, js: String): String {
        var script = assembled
        val preamble = extract(js)
        if (preamble != null) {
            script = preamble.code + "; " + script
        }
        val firstParam = funcParts.firstOrNull()?.trim()?.substringBefore(',')?.trim().orEmpty()
        if (firstParam.isNotEmpty()) {
            val undefinedAlt = "([\"'])undefined\\1"
            val alt = if (preamble != null) {
                "(?:$undefinedAlt|${Regex.escape(preamble.name)}\\[\\d+\\])"
            } else {
                undefinedAlt
            }
            val guard = Regex(
                ";\\s*if\\s*\\(\\s*typeof\\s+[a-zA-Z0-9_${'$'}]+\\s*===?\\s*$alt\\s*\\)\\s*return\\s+" +
                    Regex.escape(firstParam) + ";"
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
        "b=(?:a\\.split\\(|String\\.prototype\\.split\\.call\\(a,)\n?(?:\"\"|\\(\",\",\"\"\\)|a\\.slice\\(0,0\\))\\).*?\\}return (?:b\\.join\\(|Array\\.prototype\\.join\\.call\\(b,)\n?(?:\"\"|\\(\",\",\"\"\\)\\)\\}\\}",
        RegexOption.DOT_MATCHES_ALL
    )

    /** The ready-to-run script, or the source's exact failure. */
    fun extractScript(js: String): String {
        val m = PATTERN_C.find(js)
            ?: throw PlayerJsException("Failed to extract n-token decipher algorithm")
        return "descramble_nsig=function(a){var " + m.value + ";"
    }
}
