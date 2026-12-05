package com.snaptube.desktop.extractor

import org.mozilla.javascript.Context
import org.mozilla.javascript.Function
import org.mozilla.javascript.RhinoException
import org.mozilla.javascript.Scriptable
import org.mozilla.javascript.Undefined

/**
 * Standalone JavaScript execution seam — EXTRACTOR-RE.md §2.4.
 *
 * The original executes extracted player functions through the obfuscated
 * bridge `o.zf5` (`zf5.b(script, functionName, arg)` evaluates a whole script
 * string and invokes a named function with one string argument; `zf5.a(script)`
 * is its compile step). `zf5` was recovered in RE phase 1 (doc 04) as a
 * facade over the host `lu4` provider; since Wave K8.2 the facade itself
 * is ported as [Zf5Stage] over this seam, and [compile] below is the
 * provider-side compile primitive `zf5.a` delegates to. Keeping it an
 * interface means the engine is swappable (e.g. GraalJS later) without
 * touching the decipher pipeline.
 */
class JsEngineException(message: String, cause: Throwable? = null) : Exception(message, cause)

interface JsEngine {
    /** Evaluate [script] in a fresh scope; returns the script's result value, if any. */
    fun evaluate(script: String): Any?

    /**
     * Compile-check [script] WITHOUT executing it — the `zf5.a` step
     * (Wave K8.2): the recovered standalone provider (`o.ag5`) maps it
     * to Rhino's `Context.compileString` / `compileOrThrow`, while the
     * WebView provider's (`o.ymc`) `a()` is a no-op. The default here
     * is therefore the no-op; engines with a real compile primitive
     * override it. [RhinoJsEngine] does.
     *
     * @throws JsEngineException when compilation fails.
     */
    fun compile(script: String) = Unit

    /**
     * Evaluate [script], then call the named top-level function with [arg] as
     * its single string argument. Returns the result via JS string conversion,
     * or null when the function returns undefined/null.
     */
    fun callFunction(script: String, functionName: String, arg: String): String?
}

/**
 * Rhino-backed [JsEngine] (Wave K2-A decision — see docs/EXTRACTOR-IMPL.md).
 *
 * Rhino contexts are thread-confined, so every call runs under a lock and
 * enters/exits its own [Context]. The interpreter runs with
 * `optimizationLevel = -1` (interpreted mode), which avoids bytecode
 * generation entirely and is the safe mode for arbitrary player JS.
 *
 * Honesty limit: Rhino's language level may reject or mis-run some modern
 * player syntax. Failures surface as [JsEngineException] and the decipher
 * layer converts them to ERR_PLAYER_JS / ERR_DECIPHER so extraction degrades
 * to the yt-dlp fallback — a wrong signature is never silently produced.
 */
class RhinoJsEngine : JsEngine {

    private val lock = Any()

    override fun evaluate(script: String): Any? = synchronized(lock) {
        withContext { cx, scope ->
            val result = cx.evaluateString(scope, script, "<player>", 1, null)
            if (result == null || result == Undefined.instance) null else result
        }
    }

    /**
     * `ag5.c`: Rhino `Context.compileString` — parses/compiles the
     * script and discards the compiled form; nothing is executed.
     */
    override fun compile(script: String) {
        synchronized(lock) {
            withContext { cx, _ ->
                cx.compileString(script, "<player>", 1, null)
            }
        }
    }

    override fun callFunction(script: String, functionName: String, arg: String): String? =
        synchronized(lock) {
            withContext { cx, scope ->
                cx.evaluateString(scope, script, "<player>", 1, null)
                val fn = scope.get(functionName, scope) as? Function
                    ?: throw JsEngineException("JS function not found: $functionName")
                val result = fn.call(cx, scope, scope, arrayOf<Any>(arg))
                if (result == null || result == Undefined.instance) null else Context.toString(result)
            }
        }

    private fun <T> withContext(block: (Context, Scriptable) -> T): T {
        val cx = Context.enter()
        try {
            cx.optimizationLevel = -1
            try {
                cx.languageVersion = Context.VERSION_ES6
            } catch (e: IllegalArgumentException) {
                // Fall back to Rhino's default language version on builds that
                // do not accept ES6.
            }
            val scope = cx.initStandardObjects()
            return block(cx, scope)
        } catch (e: RhinoException) {
            throw JsEngineException(e.message ?: "JavaScript execution failed", e)
        } finally {
            Context.exit()
        }
    }
}
