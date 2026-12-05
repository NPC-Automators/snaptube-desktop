package com.snaptube.desktop.platform.android

import android.content.Context
import android.webkit.WebSettings
import com.snaptube.desktop.extractor.BackgroundWebBridge

/**
 * Wave K8.3-G9 — the REAL Android actual for the [BackgroundWebBridge]
 * seam: the original's `BackgroundWebExtractor` role (Facebook's
 * delegate, doc 03 §3) on a genuine WebView host.
 *
 * Built on the [AndroidWebViewBridge] machinery (the K4d host:
 * main-thread marshalling, JS enabled, page loads suspending until
 * `onPageFinished`): load the target page at its own URL, then
 * evaluate the caller's extraction script in the loaded page and
 * return its stringified result (the host's `evaluateJavascript`
 * unwraps the JSON-quoted string the WebView returns).
 *
 * No extraction logic lives here — the script and the result mapping
 * are the shared provider's ([BackgroundWebBridge]'s caller,
 * `FacebookBackgroundWebProvider` in the app module); this class is
 * purely the host: page load + script evaluation on a real WebView.
 *
 * DEVICE STATUS: real code against the real `android.webkit` APIs
 * via the K4d host, compile-verified and unit-tested at the pure
 * layers. It has NOT been run on a device or emulator — actual
 * Facebook page extraction on hardware is unproven, the same status
 * as the K4d host itself.
 */
class AndroidBackgroundWebBridge(context: Context) : BackgroundWebBridge {

    private val appContext: Context = context.applicationContext
    private val host = AndroidWebViewBridge(context)

    override fun isSupported(): Boolean = host.isSupported()

    override suspend fun loadAndExtract(url: String, script: String): String? {
        host.loadUrl(url, bridgeName = BRIDGE_NAME)
        return host.evaluateJavascript(script)
    }

    /** The default UA the host would use (exposed for hosts/tests). */
    fun defaultUserAgent(): String = WebSettings.getDefaultUserAgent(appContext)

    /** Tear down the underlying WebView host. */
    fun close() = host.close()

    companion object {
        /**
         * JS bridge name registered for background loads. The
         * collection script does not call back through a native
         * bridge (its result is the evaluation result), so the name
         * is a host registration only.
         */
        const val BRIDGE_NAME = "BackgroundWebExtract"
    }
}
