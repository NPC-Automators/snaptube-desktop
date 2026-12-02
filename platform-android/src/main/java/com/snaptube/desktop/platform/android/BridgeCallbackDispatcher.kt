package com.snaptube.desktop.platform.android

import java.util.concurrent.ConcurrentHashMap

/**
 * Pure-Kotlin routing table behind the Android WebView JS bridge
 * (Wave K4d).
 *
 * The K3 providers register native callbacks by name through
 * `WebViewBridge.registerBridgeCallback(name, callback)`; the minters'
 * pages invoke them through the JS bridge object
 * (`window.<bridgeName>.<method>(...)`). This dispatcher is the
 * name-to-callback map both sides meet in:
 *
 *  - BotGuard registers under the method name itself
 *    (`downloadAndRunBotguard`).
 *  - BaseJsPatch registers under its bridge name
 *    (`BaseJsPatchPoTokenBridge`) while the page calls the method
 *    `potState(state, detail)` — see [AndroidWebViewBridge]'s forwarder,
 *    which tries the method name first and then the active bridge name.
 *
 * Kept free of Android types so the routing is JVM-unit-testable.
 * Thread-safe: `@JavascriptInterface` methods run on the WebView's
 * JavaBridge background thread while registrations arrive from provider
 * coroutines.
 */
class BridgeCallbackDispatcher {

    private val callbacks = ConcurrentHashMap<String, (List<String>) -> Unit>()

    /** Register (or replace) the callback for [name]. */
    fun register(name: String, callback: (List<String>) -> Unit) {
        callbacks[name] = callback
    }

    /** Remove the callback for [name], if any. */
    fun unregister(name: String) {
        callbacks.remove(name)
    }

    /** Remove every registered callback (bridge teardown). */
    fun clear() {
        callbacks.clear()
    }

    /** True when a callback is registered under [name]. */
    fun isRegistered(name: String): Boolean = callbacks.containsKey(name)

    /**
     * Invoke the callback registered under [name] with [args].
     * Returns true when a callback handled the call, false when no
     * callback is registered under [name].
     */
    fun dispatch(name: String, args: List<String>): Boolean {
        val callback = callbacks[name] ?: return false
        callback(args)
        return true
    }
}
