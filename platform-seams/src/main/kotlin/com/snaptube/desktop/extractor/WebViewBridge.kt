package com.snaptube.desktop.extractor

// ---------------------------------------------------------------------------
// WebView host seam
// ---------------------------------------------------------------------------

/**
 * The minimal host capability the PO-token minters need from an embedded
 * WebView. This is deliberately NOT [JsEngine]: PO minting needs DOM/WebView
 * semantics (page loads, request interception, native JS bridges, BotGuard's
 * VM) that a standalone JS interpreter does not have — the original never
 * mints through its standalone engine either (cf. the URL_HELPER refusal in
 * Wave K2-A).
 *
 * A real implementation must be confined to a single UI/WebView thread model
 * of its host toolkit; the providers call it from coroutines and apply the
 * original's timeouts around every call.
 */
interface WebViewBridge {

    /** The original's WebView-support probe (`YoutubeParsingHelper`-side check). */
    fun isSupported(): Boolean

    /**
     * Load an inline [html] page with [baseUrl], registering the native bridge
     * object under [bridgeName] before the page's scripts run (the original
     * registers `PoTokenWebView` / `BaseJsPatchPoTokenBridge` this way).
     * [onConsoleError] is invoked for console messages starting with
     * `Uncaught`, which fail the build with a bad-WebView signal in the
     * original.
     */
    suspend fun loadInlineHtml(
        baseUrl: String,
        html: String,
        bridgeName: String,
        userAgent: String,
        blockNetworkLoads: Boolean,
        onConsoleError: (String) -> Unit = {}
    )

    /** Load a real page URL (BaseJsPatch loads the watch embed page). */
    suspend fun loadUrl(
        url: String,
        bridgeName: String,
        onConsoleError: (String) -> Unit = {}
    )

    /** Evaluate JS in the current page; returns the result stringified, or null. */
    suspend fun evaluateJavascript(script: String): String?

    /**
     * BotGuard page handoff (K6-2): carry the transformed Create
     * challenge [data] — the output of the `o.xf5.h` transform, already
     * applied natively by the caller — into the loaded BotGuard page and
     * run the VM with it (`data = xf5.h(body)` → `runBotGuard(data)` in
     * the original's `PoTokenWebView.downloadAndRunBotguard()` callback).
     * Returns the page's `botguardResponse`, or null when the page
     * produced none. Implementations must receive [data] verbatim: the
     * transform is the caller's, never the bridge's.
     */
    suspend fun runBotGuard(data: String): String?

    /**
     * Register (or replace) the request interceptor. The handler returns a
     * replacement response body for a request URL, or null to let the request
     * proceed untouched. BaseJsPatch uses this for `/player/…/base.js`.
     */
    fun setRequestInterceptor(handler: (suspend (url: String) -> String?)?)

    /** Register a native callback the page can invoke through its JS bridge. */
    fun registerBridgeCallback(name: String, callback: (args: List<String>) -> Unit)

    /** Tear down: fail pending work, remove the JS interface, destroy the view. */
    fun close()
}
