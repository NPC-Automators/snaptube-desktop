package com.snaptube.desktop.extractor

// ---------------------------------------------------------------------------
// WebView decipher host seam (Wave K8.2 — the `o.znc` / `o.ymc` leg)
// ---------------------------------------------------------------------------

/**
 * Failure type for the WebView decipher seam. Mirrors the original's
 * `ExtractException(22, …)` failures from `o.ymc.b` ("WebView init
 * timeout", "WebView init fail", "JavaScript execute timeout",
 * "JavaScript execute error: …") at the seam boundary; the nsig chain
 * treats it as an ordinary per-supplier failure.
 */
class WebViewDecipherException(message: String, cause: Throwable? = null) :
    Exception(message, cause)

/**
 * The minimal host capability the nsig chain's WebView leg (`o.znc`)
 * needs: execute ONE whole player script in a WebView and invoke a
 * named top-level function with one string argument — the recovered
 * `ymc.i().b(script, fnName, nValue)` call (doc 04 §2.3).
 *
 * This is deliberately NOT [WebViewBridge]: that seam's surface is the
 * PO-token minters' page lifecycle (inline/URL page loads, BotGuard
 * handoff, request interception). It has no operation that loads an
 * arbitrary script into a fresh page context and calls a named
 * function with a latch-style result callback, which is exactly
 * `ymc.b`'s shape (empty base page at `https://www.youtube.com`, a
 * `JsCallback` JavascriptInterface, a 20 s init wait and a 10 s
 * execution wait). Bolting the decipher call onto
 * `evaluateJavascript` would misrepresent both seams, so K8.2 adds
 * this minimal decipher-only seam in the same module/style.
 *
 * A real implementation lives in the Android module
 * (`AndroidWebViewDecipherBridge`, built on the
 * `AndroidWebViewBridge` machinery). Hosts without a WebView use
 * [UnavailableWebViewDecipherBridge].
 */
interface WebViewDecipherBridge {

    /** True when this host can actually run a WebView decipher. */
    fun isSupported(): Boolean

    /**
     * Run [script] in the WebView and call [functionName] with [input]
     * as its single string argument (`ymc.b`). Returns the function's
     * result stringified, or null/empty when the page produced none.
     *
     * @throws WebViewDecipherException on init/execute failure or
     * timeout, mirroring `ymc.b`'s `ExtractException(22, …)` failures.
     */
    suspend fun executeDecipher(script: String, functionName: String, input: String): String?
}

/**
 * The honest WebView-less host: every call fails exactly as `ymc.b`
 * does when its WebView never initialised
 * (`ExtractException(22, "WebView init fail")`), so the `znc` leg
 * throws and the `eg1` chain falls through to the standalone legs —
 * the original's own next step on a WebView-less host.
 */
object UnavailableWebViewDecipherBridge : WebViewDecipherBridge {
    override fun isSupported(): Boolean = false

    override suspend fun executeDecipher(
        script: String,
        functionName: String,
        input: String
    ): String? = throw WebViewDecipherException("WebView init fail")
}

/**
 * Pure builder for the evaluated wrapper `o.ymc.h(script, fnName,
 * args)` builds before `evaluateJavascript` (recovered verbatim from
 * the full-dex deposit of `o/ymc.java`): the script is inlined, the
 * argument is bound as `var params = [<json string>]`, a missing
 * function throws `Error('Function <fn> is not defined')` (the message
 * `ymc.l`'s failure classification matches on), and the result is
 * delivered through `window.JsCallback.onSuccess(result.toString())`
 * / `onError(e.message + ' (行号: ' + e.lineNumber + ')')`.
 *
 * Kept in the seams module, free of Android types, so both the Android
 * actual and the tests pin the exact wrapper shape.
 */
object WebViewDecipherScript {

    fun build(script: String, functionName: String, input: String): String {
        val sb = StringBuilder()
        sb.append("(function() {\n")
        sb.append(script)
        sb.append("\n")
        sb.append("var params = [")
        sb.append(jsonEncodeString(input))
        sb.append("];\n")
        sb.append("try {\n")
        sb.append("  if (typeof ")
        sb.append(functionName)
        sb.append(" !== 'function') {\n")
        sb.append("    throw new Error('Function ")
        sb.append(functionName)
        sb.append(" is not defined');\n")
        sb.append("  }\n")
        sb.append("  var result = ")
        sb.append(functionName)
        sb.append(".apply(null, params);\n")
        sb.append("  window.JsCallback.onSuccess(result.toString());\n")
        sb.append("} catch (e) {\n")
        sb.append("  window.JsCallback.onError(e.message + ' (行号: ' + e.lineNumber + ')');\n")
        sb.append("}\n")
        sb.append("})();")
        return sb.toString()
    }

    /** JSON string-literal encoding (the `JSONArray.toString()` element shape). */
    internal fun jsonEncodeString(value: String): String {
        val sb = StringBuilder(value.length + 2)
        sb.append('"')
        for (c in value) {
            when (c) {
                '"' -> sb.append("\\\"")
                '\\' -> sb.append("\\\\")
                '\b' -> sb.append("\\b")
                '\u000C' -> sb.append("\\f")
                '\n' -> sb.append("\\n")
                '\r' -> sb.append("\\r")
                '\t' -> sb.append("\\t")
                else -> if (c < ' ') {
                    sb.append("\\u")
                    sb.append(c.code.toString(16).padStart(4, '0'))
                } else {
                    sb.append(c)
                }
            }
        }
        sb.append('"')
        return sb.toString()
    }
}
