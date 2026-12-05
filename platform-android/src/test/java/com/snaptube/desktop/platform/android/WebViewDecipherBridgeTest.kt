package com.snaptube.desktop.platform.android

import com.snaptube.desktop.extractor.WebViewDecipherScript
import com.snaptube.desktop.extractor.WebViewDecipherException
import com.snaptube.desktop.extractor.UnavailableWebViewDecipherBridge
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

/**
 * Wave K8.2 — JVM unit tests for the WebView decipher seam's pure
 * layers: the `ymc.h` wrapper builder (in the seams module) and the
 * unavailable-host bridge. The Android actual
 * ([AndroidWebViewDecipherBridge]) itself needs a device WebView and
 * is compile-verified here, not run — the same status as the K4d
 * host's page execution.
 */
class WebViewDecipherBridgeTest {

    @Test
    fun wrapperMatchesYmcHShape() {
        val wrapped = WebViewDecipherScript.build("PLAYER_JS;", "NF", "n-value")
        assertTrue(wrapped.startsWith("(function() {\nPLAYER_JS;\n"))
        assertTrue(wrapped.contains("var params = [\"n-value\"];"))
        assertTrue(wrapped.contains("if (typeof NF !== 'function')"))
        assertTrue(wrapped.contains("throw new Error('Function NF is not defined');"))
        assertTrue(wrapped.contains("var result = NF.apply(null, params);"))
        assertTrue(wrapped.contains("window.JsCallback.onSuccess(result.toString());"))
        assertTrue(wrapped.contains("window.JsCallback.onError(e.message + ' (行号: ' + e.lineNumber + ')');"))
        assertTrue(wrapped.endsWith("})();"))
    }

    @Test
    fun wrapperUsesUrlHelperFunctionNameVerbatim() {
        val wrapped = WebViewDecipherScript.build("S;", "__n_deobfuscate", "x")
        assertTrue(wrapped.contains("if (typeof __n_deobfuscate !== 'function')"))
        assertTrue(wrapped.contains("var result = __n_deobfuscate.apply(null, params);"))
    }

    @Test
    fun wrapperJsonEscapesTheInputArgument() {
        val wrapped = WebViewDecipherScript.build("S;", "NF", "a\"b\\c\nd")
        assertTrue(
            "params line must JSON-escape quotes/backslash/newline: $wrapped",
            wrapped.contains("var params = [\"a\\\"b\\\\c\\nd\"];")
        )
    }

    @Test
    fun unavailableBridgeReportsUnsupportedAndFailsLikeYmc() = runBlocking {
        assertFalse(UnavailableWebViewDecipherBridge.isSupported())
        try {
            UnavailableWebViewDecipherBridge.executeDecipher("s", "NF", "v")
            fail("expected WebViewDecipherException")
        } catch (e: WebViewDecipherException) {
            assertEquals("WebView init fail", e.message)
        }
    }

    @Test
    fun decipherTimeoutsMirrorYmcLatches() {
        assertEquals(20_000L, AndroidWebViewDecipherBridge.INIT_TIMEOUT_MS)
        assertEquals(10_000L, AndroidWebViewDecipherBridge.EXECUTE_TIMEOUT_MS)
    }
}
