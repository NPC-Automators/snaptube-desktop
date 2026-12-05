package com.snaptube.desktop.platform.android

import android.content.Context
import android.webkit.WebSettings
import com.snaptube.desktop.extractor.WebViewDecipherBridge
import com.snaptube.desktop.extractor.WebViewDecipherException
import com.snaptube.desktop.extractor.WebViewDecipherScript
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.withTimeoutOrNull

/**
 * Wave K8.2 — the REAL Android actual for the [WebViewDecipherBridge]
 * seam: the `o.znc` leg's `ymc.i().b(script, fnName, nValue)`
 * execution on a genuine WebView host.
 *
 * Built on the [AndroidWebViewBridge] machinery (the K4d WebView
 * host: main-thread marshalling, JS enabled, the JS bridge object
 * registered before page load, teardown in [close]):
 *
 *  - The base page is `ymc`'s: an empty `<html></html>` loaded with
 *    base URL `https://www.youtube.com`, with the bridge object
 *    registered under the name `JsCallback` (ymc's
 *    `addJavascriptInterface(cVar, "JsCallback")`).
 *  - The evaluated script is [WebViewDecipherScript.build] — `ymc.h`'s
 *    wrapper verbatim — so a missing function surfaces through
 *    `JsCallback.onError` with the `Function <fn> is not defined`
 *    message the chain's `ymc.l` classification matches on.
 *  - Timeouts mirror `ymc.b`: 20 s for the WebView/page init
 *    ("WebView init timeout"), 10 s for the execution callback
 *    ("JavaScript execute timeout"); page-side errors arrive as
 *    "JavaScript execute error: …" (`ExtractException(22, …)` in the
 *    source, [WebViewDecipherException] here).
 *
 * Each call re-registers the `onSuccess`/`onError` callbacks with a
 * fresh [CompletableDeferred] (registration replaces, per
 * [BridgeCallbackDispatcher]); a late callback for a timed-out call
 * completes an orphaned deferred and is dropped.
 *
 * DEVICE STATUS: real code against the real `android.webkit` APIs via
 * the K4d host, compile-verified and unit-tested at the pure layers
 * (the wrapper builder in the seams module; callback routing via the
 * host's dispatcher tests). It has NOT been run on a device or
 * emulator — actual decipher execution against YouTube player JS is
 * unproven, the same status as the K4d host itself.
 */
class AndroidWebViewDecipherBridge(context: Context) : WebViewDecipherBridge {

    private val appContext: Context = context.applicationContext
    private val host = AndroidWebViewBridge(context)

    override fun isSupported(): Boolean = host.isSupported()

    override suspend fun executeDecipher(
        script: String,
        functionName: String,
        input: String
    ): String? {
        val result = CompletableDeferred<String?>()
        host.registerBridgeCallback("onSuccess") { args ->
            result.complete(args.firstOrNull())
        }
        host.registerBridgeCallback("onError") { args ->
            result.completeExceptionally(
                WebViewDecipherException(
                    "JavaScript execute error: " + (args.firstOrNull() ?: "")
                )
            )
        }
        val loaded = withTimeoutOrNull(INIT_TIMEOUT_MS) {
            host.loadInlineHtml(
                baseUrl = "https://www.youtube.com",
                html = "<html></html>",
                bridgeName = "JsCallback",
                userAgent = WebSettings.getDefaultUserAgent(appContext),
                blockNetworkLoads = false
            )
            true
        }
        if (loaded != true) {
            throw WebViewDecipherException("WebView init timeout")
        }
        host.evaluateJavascript(WebViewDecipherScript.build(script, functionName, input))
        return withTimeoutOrNull(EXECUTE_TIMEOUT_MS) { result.await() }
            ?: throw WebViewDecipherException("JavaScript execute timeout")
    }

    /** Tear down the underlying WebView host. */
    fun close() = host.close()

    companion object {
        /** `ymc.b`'s WebView init latch: 20 s. */
        const val INIT_TIMEOUT_MS = 20_000L

        /** `ymc.b`'s execution latch: 10 s. */
        const val EXECUTE_TIMEOUT_MS = 10_000L
    }
}
