package com.snaptube.desktop.platform.android

import com.snaptube.desktop.extractor.BackgroundWebExtractionScript
import com.snaptube.desktop.extractor.UnavailableBackgroundWebBridge
import com.snaptube.desktop.extractor.WebViewDecipherException
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

/**
 * Wave K8.3-G9 — JVM unit tests for the background-web seam's pure
 * layers: the collection-script builder (seams module) and the
 * unavailable-host bridge. The Android actual
 * ([AndroidBackgroundWebBridge]) needs a device WebView and is
 * compile-verified here, not run — the same status as the K4d host.
 */
class BackgroundWebBridgeTest {

    @Test
    fun collectionScriptShapeWithoutBundle() {
        val script = BackgroundWebExtractionScript.build(null)
        assertTrue(script.startsWith("(function(){"))
        assertTrue(script.contains("document.querySelectorAll('video')"))
        assertTrue(script.contains("og:video"))
        assertTrue(script.contains(BackgroundWebExtractionScript.RESULT_MARKER))
        assertTrue(script.endsWith("})();"))
    }

    @Test
    fun collectionScriptPrependsInjectSourceVerbatim() {
        val script = BackgroundWebExtractionScript.build("INJECT_SOURCE;")
        assertTrue(script.startsWith("INJECT_SOURCE;\n(function(){"))
    }

    @Test
    fun unavailableBridgeReportsUnsupported() = runBlocking {
        assertFalse(UnavailableBackgroundWebBridge.isSupported())
        try {
            UnavailableBackgroundWebBridge.loadAndExtract("https://www.facebook.com/x", "s")
            fail("expected WebViewDecipherException")
        } catch (e: WebViewDecipherException) {
            assertEquals("webview_unsupported", e.message)
        }
    }

    @Test
    fun androidBridgeNameIsStable() {
        assertEquals("BackgroundWebExtract", AndroidBackgroundWebBridge.BRIDGE_NAME)
    }
}
