package com.snaptube.desktop.extractor

/**
 * Wave K8.2 — the recovered decipher stages as separate, individually
 * testable units (RE doc 04 §2/§3 + the deposited sources):
 *
 *  - [Xr5Tokenizer] — the minimal `o.xr5` token behaviour `yf5.a`'s
 *    brace-balance needs (see its KDoc for exactly what it covers).
 *  - [Yf5] — `o.yf5.a` VERBATIM (doc 04 §3.3), replacing the K2-era
 *    call-site reconstruction in [PlayerScriptAssembler].
 *  - [Oe8Scripts] — `o.oe8`, the WebView call-site script builders.
 *  - [L9dSourceExtraction] — `o.l9d.a` (function-source extraction),
 *    the candidate step of the `deobfuscation/a` template.
 *  - [UrlHelperClassExtractor] — `b.j`, the URL-helper (`g.*`) class
 *    extraction the `znc` leg falls back to.
 *  - [Zf5Stage] — `o.zf5`, the standalone-engine facade, with its
 *    compile step (`zf5.a`) distinct from execution (`zf5.b`).
 */

// ---------------------------------------------------------------------------
// o.xr5 — minimal tokenizer for yf5.a's brace balance
// ---------------------------------------------------------------------------

enum class Xr5TokenType { LC, RC, LP, RP, EOF, OTHER }

/** One token: its [type] and the half-open source range [start, end). */
data class Xr5Token(val type: Xr5TokenType, val start: Int, val end: Int)

/**
 * Minimal port of `o.xr5` (the `jsextractor` tokenizer) covering
 * EXACTLY what `yf5.a` consumes:
 *
 *  - the token stream's LC / EOF distinction and each token's end
 *    offset (`xr5.h.c`, the offset `yf5` substrings at);
 *  - brace/paren balance (`xr5.g()`: both stacks empty), with `xr5.c` /
 *    `xr5.d`'s exact failure messages on unmatched closers (including
 *    the source's "unmached" typo);
 *  - enough lexical fidelity that braces inside strings, template
 *    literals, regex literals and comments do NOT move the balance.
 *
 * What it deliberately does NOT port: `xr5`'s full Token enum, its
 * 3-token history buffer (`xr5.d`) and the object-vs-block brace
 * classification (`xr5.e`'s CASE/COLON/RETURN logic) — none of those
 * change the balance outcome `yf5` observes; they only feed the
 * regex-vs-division disambiguation, which this port approximates with
 * a single `regexAllowed` flag carried from the previous significant
 * token (operand → division, operator/opener/keyword → regex), the
 * same decision `xr5.h()` makes for the token shapes that occur in
 * function bodies. Template literals are scanned to their closing
 * backtick (escapes honoured); `${…}` interpolations are NOT
 * tokenised, so braces inside an interpolation do not move the
 * balance — a documented divergence from a full tokenizer, safe for
 * the extracted player functions whose bodies do not rely on it.
 */
class Xr5Tokenizer(private val input: String) {

    private var pos = 0
    private val braceStack = mutableListOf<Unit>()
    private val parenStack = mutableListOf<Unit>()
    private var regexAllowed = true

    /** `xr5.g()`: true iff both the brace and paren stacks are empty. */
    val isBalanced: Boolean get() = braceStack.isEmpty() && parenStack.isEmpty()

    /** `xr5.b()` + `xr5.i(token)`: read the next token, applying its stack effect. */
    fun next(): Xr5Token {
        skipWhitespaceAndComments()
        if (pos >= input.length) {
            return Xr5Token(Xr5TokenType.EOF, input.length, input.length)
        }
        val start = pos
        return when (val c = input[pos]) {
            '{' -> {
                pos++
                braceStack.add(Unit)
                regexAllowed = true
                Xr5Token(Xr5TokenType.LC, start, pos)
            }
            '}' -> {
                pos++
                if (braceStack.isEmpty()) {
                    throw PlayerJsException("unmatched closing brace at $start")
                }
                braceStack.removeAt(braceStack.lastIndex)
                regexAllowed = false
                Xr5Token(Xr5TokenType.RC, start, pos)
            }
            '(' -> {
                pos++
                parenStack.add(Unit)
                regexAllowed = true
                Xr5Token(Xr5TokenType.LP, start, pos)
            }
            ')' -> {
                pos++
                if (parenStack.isEmpty()) {
                    throw PlayerJsException("unmached closing paren at $start")
                }
                parenStack.removeAt(parenStack.lastIndex)
                regexAllowed = false
                Xr5Token(Xr5TokenType.RP, start, pos)
            }
            '\'', '"', '`' -> {
                scanString(c)
                regexAllowed = false
                Xr5Token(Xr5TokenType.OTHER, start, pos)
            }
            '/' -> when {
                // Comments were consumed by skipWhitespaceAndComments,
                // which runs before every token; a '/' here is an
                // operator or a regex literal.
                regexAllowed -> {
                    scanRegex()
                    regexAllowed = false
                    Xr5Token(Xr5TokenType.OTHER, start, pos)
                }
                else -> {
                    pos++
                    if (pos < input.length && input[pos] == '=') pos++
                    regexAllowed = true
                    Xr5Token(Xr5TokenType.OTHER, start, pos)
                }
            }
            else -> when {
                c.isLetter() || c == '_' || c == '$' -> {
                    while (pos < input.length &&
                        (input[pos].isLetterOrDigit() || input[pos] == '_' || input[pos] == '$')
                    ) {
                        pos++
                    }
                    val word = input.substring(start, pos)
                    // Names (non-keywords) are operands; keywords are
                    // operators except the operand keywords (this/true/
                    // false/null/super): operand → division next,
                    // operator keyword → regex next.
                    regexAllowed = when {
                        word in OPERAND_KEYWORDS -> false
                        word in KEYWORDS -> true
                        else -> false
                    }
                    Xr5Token(Xr5TokenType.OTHER, start, pos)
                }
                c.isDigit() || (c == '.' && pos + 1 < input.length && input[pos + 1].isDigit()) -> {
                    while (pos < input.length &&
                        (input[pos].isLetterOrDigit() || input[pos] == '.' || input[pos] == '_')
                    ) {
                        pos++
                    }
                    regexAllowed = false
                    Xr5Token(Xr5TokenType.OTHER, start, pos)
                }
                else -> {
                    // Any other single character: an operator or
                    // punctuation token; none of them move the balance.
                    pos++
                    regexAllowed = true
                    Xr5Token(Xr5TokenType.OTHER, start, pos)
                }
            }
        }
    }

    private fun skipWhitespaceAndComments() {
        while (pos < input.length) {
            val c = input[pos]
            if (c.isWhitespace()) {
                pos++
                continue
            }
            if (c == '/' && pos + 1 < input.length && input[pos + 1] == '/') {
                pos += 2
                while (pos < input.length && input[pos] != '\n') pos++
                continue
            }
            if (c == '/' && pos + 1 < input.length && input[pos + 1] == '*') {
                pos += 2
                while (pos + 1 < input.length && !(input[pos] == '*' && input[pos + 1] == '/')) {
                    pos++
                }
                pos = minOf(pos + 2, input.length)
                continue
            }
            return
        }
    }

    private fun scanString(quote: Char) {
        pos++ // opening quote
        while (pos < input.length) {
            val c = input[pos]
            if (c == '\\') {
                pos += 2
                continue
            }
            pos++
            if (c == quote) return
        }
    }

    private fun scanRegex() {
        pos++ // opening '/'
        var inClass = false
        while (pos < input.length) {
            val c = input[pos]
            if (c == '\\') {
                pos += 2
                continue
            }
            if (c == '[') inClass = true
            if (c == ']') inClass = false
            pos++
            if (c == '/' && !inClass) {
                while (pos < input.length && input[pos].isLetter()) pos++ // flags
                return
            }
            if (c == '\n') return // unterminated; bail at the newline
        }
    }

    companion object {
        private val KEYWORDS = setOf(
            "break", "case", "catch", "continue", "debugger", "default",
            "delete", "do", "else", "finally", "for", "function", "if",
            "in", "instanceof", "new", "return", "switch", "throw",
            "try", "typeof", "var", "void", "while", "with", "yield",
            "await", "let", "const", "class", "extends", "of"
        )
        private val OPERAND_KEYWORDS = setOf("this", "true", "false", "null", "super")
    }
}

// ---------------------------------------------------------------------------
// o.yf5.a — brace-matched function remainder, VERBATIM (doc 04 §3.3)
// ---------------------------------------------------------------------------

/**
 * Port of `o.yf5.a(js, needle)`, verbatim from the deposited source:
 *
 *  1. Find [needle] with `indexOf`, SKIPPING occurrences whose
 *     preceding character is a letter/digit/`_`/`&`/`.` — the search
 *     restarts after such an occurrence (`indexOf(needle, i +
 *     needle.length)`). The source's loop condition is `i > 1`, so an
 *     occurrence at index 0 or 1 is accepted without the preceding-
 *     character check; that quirk is preserved.
 *  2. Tokenise the remainder with [Xr5Tokenizer]: wait for the first
 *     LC token, then return the substring up to the end of the token
 *     at which the tokenizer reports brace-balance closure.
 *  3. Needle absent → `ParsingException("Start not found")`; EOF
 *     before closure → `ParsingException("Could not find matching
 *     braces")` (both are [PlayerJsException] here).
 */
object Yf5 {

    fun extract(js: String, needle: String): String {
        var index = js.indexOf(needle)
        while (index > 1) {
            val c = js[index - 1]
            if (!c.isLetterOrDigit() && c != '_' && c != '&' && c != '.') {
                break
            }
            index = js.indexOf(needle, index + needle.length)
        }
        if (index < 0) {
            throw PlayerJsException("Start not found")
        }
        val rest = js.substring(index + needle.length)
        val tokenizer = Xr5Tokenizer(rest)
        var seenLc = false
        while (true) {
            val token = tokenizer.next()
            if (token.type == Xr5TokenType.LC) {
                seenLc = true
            } else {
                if (seenLc && tokenizer.isBalanced) {
                    return rest.substring(0, token.end)
                }
                if (token.type == Xr5TokenType.EOF) {
                    throw PlayerJsException("Could not find matching braces")
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// o.oe8 — WebView call-site script builders (doc 04 §3.2)
// ---------------------------------------------------------------------------

/**
 * Port of `o.oe8` (Kotlin object in the source): whole-player-JS
 * transformers that string-replace the player trailer
 * `})(_yt_player);`. `xra.L` is Kotlin's literal `String.replace`, so
 * every trailer occurrence is replaced and a missing trailer leaves
 * the script unchanged — preserved here.
 */
object Oe8Scripts {

    private const val TRAILER = "})(_yt_player);"

    /** `oe8.a(js, functionName)`: expose a plain function on `window`. */
    fun plain(js: String, functionName: String): String =
        js.replace(TRAILER, "window.$functionName=$functionName;$TRAILER")

    /**
     * `oe8.b(js, urlHelperClassName)`: the nsig URL-helper wrapper
     * (used by `znc`), injecting `window.__n_deobfuscate` exactly as
     * doc 04 §3.2 quotes it.
     */
    fun urlHelper(js: String, urlHelperClassName: String): String =
        js.replace(
            TRAILER,
            "\nwindow.__n_deobfuscate=function(input){\n" +
                "  var url='https://www.youtube.com/videoplayback?n='+encodeURIComponent(String(input));\n" +
                "  var h=new $urlHelperClassName(url,true);\n" +
                "  return h.get('n');\n" +
                "};$TRAILER"
        )

    /** `oe8.c(js, functionName)`: the sig URL-helper wrapper. */
    fun sigUrlHelper(js: String, functionName: String): String =
        js.replace(
            TRAILER,
            "\nwindow.__sig_deobfuscate=function(input){\n" +
                "  var h=$functionName('https://www.youtube.com/videoplayback','signature',String(input));\n" +
                "  return h.get('signature');\n" +
                "};$TRAILER"
        )
}

// ---------------------------------------------------------------------------
// o.zf5 — the standalone-engine facade, as a stage
// ---------------------------------------------------------------------------

/**
 * Port of `o.zf5` (doc 04 §2.3, EXTRACTOR-RE §2.4): a facade over the
 * host's `lu4` JS provider. The recovered provider behaviours (from
 * the deposited sources):
 *
 *  - `zf5.a(script)` — the COMPILE step: `lu4.a` delegates to
 *    `JavaScriptEnvironment.compileOrThrow(script)` when present,
 *    else Rhino's `Context.compileString` (compile WITHOUT executing
 *    — `o.ag5.c`); on the WebView provider (`o.ymc`) `a()` is a no-op.
 *  - `zf5.b(script, name, args…)` — execution: evaluate the script
 *    and invoke the named function; a null provider yields `""`.
 *
 * Here the provider is the [JsEngine] seam: [compile] maps to
 * [JsEngine.compile] (a real `compileString` on [RhinoJsEngine]; the
 * interface default is the no-op, mirroring the WebView provider's
 * `a()`), and [execute] maps to [JsEngine.callFunction]. The two steps
 * are distinct and separately testable, and their failures are
 * classified distinctly: [CompileFailure] vs [ExecutionFailure].
 */
class Zf5Stage(private val engine: JsEngine) {

    /** `zf5.a` failure: the script did not compile. */
    class CompileFailure(message: String, cause: Throwable? = null) :
        Exception(message, cause)

    /** `zf5.b` failure: the script compiled but execution failed. */
    class ExecutionFailure(message: String, cause: Throwable? = null) :
        Exception(message, cause)

    /** `zf5.a(script)`: compile-check [script] without executing it. */
    fun compile(script: String) {
        try {
            engine.compile(script)
        } catch (e: JsEngineException) {
            throw CompileFailure(e.message ?: "JavaScript compile failed", e)
        }
    }

    /** `zf5.b(script, name, value)`: execute and invoke [name] with [value]. */
    fun execute(script: String, functionName: String, value: String): String? {
        try {
            return engine.callFunction(script, functionName, value)
        } catch (e: JsEngineException) {
            throw ExecutionFailure(e.message ?: "JavaScript execution failed", e)
        }
    }
}

// ---------------------------------------------------------------------------
// o.l9d.a — function-source extraction (the template's candidate step)
// ---------------------------------------------------------------------------

/** `l9d.f`'s pattern-stage failure (the source's `RegexParser` exception is not a ParsingException). */
class L9dPatternException(message: String) : Exception(message)

/**
 * Port of `o.l9d.a(js, name)` from the deposited `o/l9d.java`:
 * `a()` is `e()` with a fallback to `f()` on ANY exception.
 *
 *  - `e(js, name)`: `needle = name + "=function"`, result is
 *    `needle + yf5.a(js, needle) + ";"` — the primary path, now on
 *    the verbatim [Yf5] port.
 *  - `f(js, name)`: regex-extract the classic split/join body
 *    (`<name>=\s*function([\S\s]*?\}\s*return [\w$]+?\.join\(""\)\s*\};)`,
 *    DOTALL; `RegexParser.d` returns group 1), rebuild as
 *    `"function " + name + group`, and VALIDATE it through
 *    `l9d.g` = `zf5.a(candidate)`, whose failure becomes
 *    `ParsingException("validateFunction fail", e)`.
 */
object L9dSourceExtraction {

    // l9d.f's pattern, verbatim (DOTALL = Java flag 32).
    private val FALLBACK_PATTERN = Regex(
        """=\s*function([\S\s]*?\}\s*return [\w$]+?\.join\(""\)\s*\};)""",
        RegexOption.DOT_MATCHES_ALL
    )

    /** `l9d.a(js, name)`: [extractPrimary], falling back to [extractFallback]. */
    fun extract(js: String, name: String, zf5: Zf5Stage): String =
        try {
            extractPrimary(js, name)
        } catch (e: Exception) {
            extractFallback(js, name, zf5)
        }

    /** `l9d.e(js, name)`. */
    fun extractPrimary(js: String, name: String): String {
        val needle = "$name=function"
        return needle + Yf5.extract(js, needle) + ";"
    }

    /** `l9d.f(js, name)` + `l9d.g` validation. */
    fun extractFallback(js: String, name: String, zf5: Zf5Stage): String {
        val pattern = Regex(Regex.escape(name) + FALLBACK_PATTERN.pattern, RegexOption.DOT_MATCHES_ALL)
        val group = pattern.find(js)?.groupValues?.get(1)
            ?: throw L9dPatternException("Failed to find pattern \"${pattern.pattern}\"")
        return validate("function $name$group", zf5)
    }

    /** `l9d.g(candidate)`: `zf5.a` compile validation, wrapped as in the source. */
    fun validate(candidate: String, zf5: Zf5Stage): String {
        try {
            zf5.compile(candidate)
        } catch (e: Exception) {
            throw PlayerJsException("validateFunction fail", e)
        }
        return candidate
    }
}

// ---------------------------------------------------------------------------
// b.j — URL-helper (g.*) class extraction (the znc fallback)
// ---------------------------------------------------------------------------

/**
 * Port of `b.j(js, knownSignature)` (EXTRACTOR-RE §2.4, doc 04 §2.3):
 * the `g.*` helper class name for a URL_HELPER signature.
 *
 *  - A null [knownSignature] is resolved via `b.g` ([SigFunctionLocator]);
 *    any failure there yields null (the source catches and returns null).
 *  - A non-URL_HELPER signature yields null (`b.k` check).
 *  - Otherwise the helper class is regex-extracted from the function
 *    body — `new\s+(g\.[A-Za-z0-9_$]+)\s*\(<ident>,\s*(?:!0|true)\)` —
 *    where the body is `yf5.a(js, "<name>=function")` (the verbatim
 *    [Yf5] port since K8.2). `yf5` / pattern failures propagate, as in
 *    the source (`RegexParser.c` throws on no match).
 */
object UrlHelperClassExtractor {

    private val HELPER_PATTERN = Regex(
        """new\s+(g\.[a-zA-Z0-9_$]+)\s*\([a-zA-Z0-9_$]+,\s*(?:!0|true)\)"""
    )

    fun extract(js: String, knownSignature: JsFuncSignature?): String? {
        val sig = knownSignature ?: try {
            SigFunctionLocator.locate(js)
        } catch (e: Exception) {
            return null
        }
        if (!SigFunctionLocator.isUrlHelper(sig)) return null
        val needle = sig.funcName + "=function"
        val body = Yf5.extract(js, needle)
        return HELPER_PATTERN.find(needle + body)?.groupValues?.get(1)
            ?: throw PlayerJsException("Failed to find pattern \"${HELPER_PATTERN.pattern}\"")
    }
}
