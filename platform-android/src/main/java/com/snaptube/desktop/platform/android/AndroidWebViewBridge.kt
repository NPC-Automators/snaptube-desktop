package com.snaptube.desktop.platform.android

import android.annotation.SuppressLint
import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.webkit.ConsoleMessage
import android.webkit.JavascriptInterface
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import com.snaptube.desktop.extractor.WebViewBridge
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.runBlocking
import java.io.ByteArrayInputStream

/**
 * Wave K4d — the REAL Android actual for the [WebViewBridge] seam
 * (EXTRACTOR-RE.md §2.5C).
 *
 * Hosts a single headless [WebView] and drives it exactly the way the
 * original's `PoTokenWebView` / `BaseJsPatchPoTokenWebView` do:
 *
 *  - JavaScript enabled; the JS bridge object is registered under the
 *    seam's bridge name BEFORE any page load
 *    (`PoTokenWebView` for BotGuard, `BaseJsPatchPoTokenBridge` for
 *    BaseJsPatch).
 *  - Inline pages (BotGuard): UA from the seam, `blockNetworkLoads` from
 *    the seam, base URL `https://www.youtube.com` supplied by the caller.
 *  - URL pages (BaseJsPatch embed page): DOM storage + database enabled,
 *    network loads allowed, the `/player/…/base.js` request interceptor
 *    served as `application/javascript; charset=utf-8`.
 *  - Safe browsing disabled on API 26+ (the original turns it off where
 *    the API exists).
 *  - Console messages starting with `Uncaught` are forwarded to the
 *    caller's `onConsoleError` (the original fails the build with a
 *    bad-WebView signal on those).
 *
 * Threading: every WebView operation is marshalled to the Android main
 * thread (WebView's required thread); results come back through
 * [CompletableDeferred]. Page loads suspend until `onPageFinished` (or a
 * main-frame error), matching the original's build semantics — the K3
 * providers apply their own timeouts around these calls.
 *
 * Lifecycle: [close] mirrors the original — remove the JS interfaces,
 * load `about:blank`, destroy the view. After [close], every other call
 * throws [IllegalStateException]; failing pending provider work with
 * `mint_fail/closed` is the provider layer's job, not the bridge's.
 *
 * DEVICE STATUS: this is real code against the real `android.webkit`
 * APIs, compile-verified and unit-tested at the routing/encoding layer,
 * but it has NOT been run on a device or emulator. Runtime behaviour
 * (actual BotGuard/BaseJsPatch minting against YouTube) is unproven —
 * see docs/K4D-ANDROID.md.
 */
class AndroidWebViewBridge(context: Context) : WebViewBridge {

    private val appContext: Context = context.applicationContext
    private val mainHandler = Handler(Looper.getMainLooper())

    /** Name-to-callback routing for the JS bridge (JVM-unit-tested). */
    internal val dispatcher = BridgeCallbackDispatcher()

    private val jsBridge = JsBridgeForwarder()

    @Volatile
    private var webView: WebView? = null

    @Volatile
    private var closed = false

    @Volatile
    private var requestInterceptor: (suspend (url: String) -> String?)? = null

    /**
     * K5-D: the most recent request-interceptor failure, recorded by
     * `shouldInterceptRequest` instead of being swallowed (see the call
     * site). Readable by hosts/tests to surface why a load failed.
     */
    @Volatile
    var interceptorFailure: Throwable? = null
        private set

    @Volatile
    private var consoleErrorHandler: ((String) -> Unit)? = null

    @Volatile
    private var activeBridgeName: String? = null

    /** Bridge names ever registered on the live view, for [close] teardown. */
    private val registeredBridgeNames = mutableSetOf<String>()

    /** Completed by the WebViewClient when the pending page load settles. */
    @Volatile
    private var pendingLoad: CompletableDeferred<Unit>? = null

    // ------------------------------------------------------------------
    // WebViewBridge
    // ------------------------------------------------------------------

    /**
     * The original probes WebView support host-side
     * (`YoutubeParsingHelper`-side check) before constructing a provider.
     * On Android, a host that constructs this class has already decided to
     * host a WebView, and [WebView] is a framework class present on every
     * API 24+ device this module targets — so `true` is the honest answer
     * here. (A device with a disabled/removed WebView provider package
     * would fail later at view creation, surfacing as a build failure,
     * not as `webview_unsupported`.)
     */
    override fun isSupported(): Boolean = true

    @SuppressLint("SetJavaScriptEnabled")
    override suspend fun loadInlineHtml(
        baseUrl: String,
        html: String,
        bridgeName: String,
        userAgent: String,
        blockNetworkLoads: Boolean,
        onConsoleError: (String) -> Unit
    ) {
        checkOpen()
        val load = CompletableDeferred<Unit>()
        onMain {
            val view = ensureWebView()
            consoleErrorHandler = onConsoleError
            registerBridgeOn(view, bridgeName)
            with(view.settings) {
                javaScriptEnabled = true
                // Explicit receiver: the seam parameter of the same name
                // otherwise shadows this property and the assignment hits
                // the val parameter (CI run 46879264601 compile error).
                this.blockNetworkLoads = blockNetworkLoads
                userAgentString = userAgent
                disableSafeBrowsing()
            }
            pendingLoad = load
            view.loadDataWithBaseURL(baseUrl, html, "text/html", "UTF-8", null)
        }
        load.await()
    }

    @SuppressLint("SetJavaScriptEnabled")
    override suspend fun loadUrl(
        url: String,
        bridgeName: String,
        onConsoleError: (String) -> Unit
    ) {
        checkOpen()
        val load = CompletableDeferred<Unit>()
        onMain {
            val view = ensureWebView()
            consoleErrorHandler = onConsoleError
            registerBridgeOn(view, bridgeName)
            with(view.settings) {
                javaScriptEnabled = true
                // BaseJsPatch's embed page needs DOM storage + database
                // (EXTRACTOR-RE.md §2.5C); network loads must proceed so
                // the page and its player can load (the base.js rewrite
                // happens in the request interceptor, not by blocking).
                domStorageEnabled = true
                @Suppress("DEPRECATION")
                databaseEnabled = true
                blockNetworkLoads = false
                disableSafeBrowsing()
            }
            pendingLoad = load
            view.loadUrl(url)
        }
        load.await()
    }

    override suspend fun evaluateJavascript(script: String): String? {
        checkOpen()
        val result = CompletableDeferred<String?>()
        onMain {
            val view = webView
                ?: throw IllegalStateException("evaluateJavascript before any page load")
            view.evaluateJavascript(script) { raw ->
                result.complete(unwrapEvaluateJavascriptResult(raw))
            }
        }
        return result.await()
    }

    /**
     * K6-2 BotGuard handoff: [data] is the `o.xf5.h` output — a JSON
     * object string built natively by the provider — so it is embedded
     * as the object literal argument of the page's `runBotGuard(data)`
     * call, exactly the value the original's callback assigns before
     * invoking `runBotGuard`. The evaluated result is the page's
     * botguardResponse, stringified by [evaluateJavascript].
     */
    override suspend fun runBotGuard(data: String): String? =
        evaluateJavascript("runBotGuard($data)")

    override fun setRequestInterceptor(handler: (suspend (url: String) -> String?)?) {
        requestInterceptor = handler
    }

    override fun registerBridgeCallback(name: String, callback: (args: List<String>) -> Unit) {
        dispatcher.register(name, callback)
    }

    override fun close() {
        if (closed) return
        closed = true
        dispatcher.clear()
        requestInterceptor = null
        consoleErrorHandler = null
        pendingLoad?.cancel()
        pendingLoad = null
        val view = webView
        webView = null
        if (view != null) {
            val teardown = {
                for (name in registeredBridgeNames) view.removeJavascriptInterface(name)
                registeredBridgeNames.clear()
                view.loadUrl("about:blank")
                view.destroy()
            }
            if (Looper.myLooper() == Looper.getMainLooper()) teardown() else mainHandler.post(teardown)
        }
    }

    // ------------------------------------------------------------------
    // Internals (main thread unless noted)
    // ------------------------------------------------------------------

    private fun checkOpen() {
        if (closed) throw IllegalStateException("AndroidWebViewBridge is closed")
    }

    private fun WebSettings.disableSafeBrowsing() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            safeBrowsingEnabled = false
        }
    }

    private fun registerBridgeOn(view: WebView, bridgeName: String) {
        activeBridgeName = bridgeName
        if (registeredBridgeNames.add(bridgeName)) {
            view.addJavascriptInterface(jsBridge, bridgeName)
        }
    }

    private fun ensureWebView(): WebView {
        webView?.let { return it }
        val view = WebView(appContext)
        view.webChromeClient = object : WebChromeClient() {
            override fun onConsoleMessage(consoleMessage: ConsoleMessage?): Boolean {
                val message = consoleMessage?.message()
                if (message != null && message.startsWith("Uncaught")) {
                    consoleErrorHandler?.invoke(message)
                }
                return true
            }
        }
        view.webViewClient = object : WebViewClient() {
            override fun onPageFinished(view: WebView?, url: String?) {
                pendingLoad?.complete(Unit)
                pendingLoad = null
            }

            override fun onReceivedError(
                view: WebView?,
                request: WebResourceRequest?,
                error: WebResourceError?
            ) {
                if (request?.isForMainFrame == true) {
                    pendingLoad?.completeExceptionally(
                        IllegalStateException(
                            "page load failed: ${error?.description} (${error?.errorCode})"
                        )
                    )
                    pendingLoad = null
                }
            }

            override fun shouldInterceptRequest(
                view: WebView?,
                request: WebResourceRequest?
            ): WebResourceResponse? {
                val handler = requestInterceptor ?: return null
                val url = request?.url?.toString() ?: return null
                // shouldInterceptRequest runs on a WebView background
                // thread (never the main thread), and the seam's handler
                // is a suspend function (BaseJsPatch fetches base.js over
                // HTTP) — blocking this thread on it with runBlocking is
                // the documented, safe option here.
                //
                // K5-D audit fix: an interceptor EXCEPTION must not be
                // silently converted into "proceed untouched" (returning
                // null), which previously let the page load the
                // UNPATCHED base.js and fail later in misleading ways.
                // The failure is now recorded in [interceptorFailure]
                // and the request is failed with an HTTP 500 empty
                // response, so the load errors out at the actual cause.
                // A handler returning null (no rewrite for this URL) is
                // NOT a failure and still proceeds untouched.
                val body = try {
                    runBlocking { handler(url) }
                } catch (t: Throwable) {
                    interceptorFailure = t
                    return WebResourceResponse(
                        "application/javascript",
                        "UTF-8",
                        500,
                        "Interceptor failed: ${t.message}",
                        emptyMap(),
                        ByteArrayInputStream(ByteArray(0))
                    )
                }
                body ?: return null
                return WebResourceResponse(
                    "application/javascript",
                    "UTF-8",
                    ByteArrayInputStream(body.toByteArray(Charsets.UTF_8))
                )
            }
        }
        webView = view
        return view
    }

    /** Run [block] on the main thread and suspend until it has run. */
    private suspend fun onMain(block: () -> Unit) {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            block()
            return
        }
        val done = CompletableDeferred<Unit>()
        mainHandler.post {
            try {
                block()
                done.complete(Unit)
            } catch (t: Throwable) {
                done.completeExceptionally(t)
            }
        }
        done.await()
    }

    // ------------------------------------------------------------------
    // JS bridge object (the page-visible native side)
    // ------------------------------------------------------------------

    /**
     * The single object exposed to pages under whatever bridge name the
     * seam supplies. Its methods are the union of every bridge method the
     * K3 providers' pages call (enumerated from PoTokenProviders.kt and
     * EXTRACTOR-RE.md §2.5C):
     *
     *  - BotGuard (`PoTokenWebView`): `downloadAndRunBotguard()` (0 args),
     *    `onRunBotguardResult(botguardResponse)` (1 arg),
     *    `onObtainPoTokenResult(identifier, poTokenU8String)` (2 args).
     *  - BaseJsPatch (`BaseJsPatchPoTokenBridge`): `potState(state,
     *    detail)` (2 args).
     *
     * Each method is a thin forwarder into [dispatcher]. Routing tries
     * the method name first (BotGuard registers by method name) and then
     * the active bridge name (BaseJsPatch registers its `potState`
     * handler under `BaseJsPatchPoTokenBridge` itself — a K3 seam quirk
     * documented in docs/K4D-ANDROID.md).
     *
     * `@JavascriptInterface` methods run on the WebView's JavaBridge
     * background thread; the registered callbacks are plain
     * `(List<String>) -> Unit` and the providers' handlers are
     * thread-safe state writes.
     */
    private inner class JsBridgeForwarder {

        @JavascriptInterface
        fun downloadAndRunBotguard() {
            forward("downloadAndRunBotguard", emptyList())
        }

        @JavascriptInterface
        fun onRunBotguardResult(botguardResponse: String) {
            forward("onRunBotguardResult", listOf(botguardResponse))
        }

        @JavascriptInterface
        fun onObtainPoTokenResult(identifier: String, result: String) {
            forward("onObtainPoTokenResult", listOf(identifier, result))
        }

        @JavascriptInterface
        fun potState(state: String, detail: String) {
            forward("potState", listOf(state, detail))
        }

        /**
         * Wave K8.2: the `o.ymc` `JsCallback` surface the WebView
         * decipher leg uses (`window.JsCallback.onSuccess/onError`) —
         * registered under the bridge name `JsCallback` by
         * [AndroidWebViewDecipherBridge]; routing is by method name
         * through the dispatcher, like the BotGuard callbacks.
         */
        @JavascriptInterface
        fun onSuccess(result: String) {
            forward("onSuccess", listOf(result))
        }

        @JavascriptInterface
        fun onError(message: String) {
            forward("onError", listOf(message))
        }

        private fun forward(method: String, args: List<String>) {
            if (dispatcher.dispatch(method, args)) return
            val bridgeName = activeBridgeName ?: return
            if (bridgeName != method) dispatcher.dispatch(bridgeName, args)
        }
    }
}
