package com.snaptube.desktop.platform.android

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Wave K4d — JVM unit tests for the JS-bridge routing table.
 * These run under `testDebugUnitTest` on the JVM (no Android runtime).
 */
class BridgeCallbackDispatcherTest {

    @Test
    fun dispatchRoutesArgsToRegisteredCallback() {
        val dispatcher = BridgeCallbackDispatcher()
        var received: List<String>? = null
        dispatcher.register("onObtainPoTokenResult") { args -> received = args }

        val handled = dispatcher.dispatch("onObtainPoTokenResult", listOf("video-1", "1,2,3"))

        assertTrue(handled)
        assertEquals(listOf("video-1", "1,2,3"), received)
    }

    @Test
    fun dispatchToUnknownNameReturnsFalse() {
        val dispatcher = BridgeCallbackDispatcher()
        assertFalse(dispatcher.dispatch("potState", listOf("pot_ready", "")))
    }

    @Test
    fun registerReplacesPreviousCallback() {
        val dispatcher = BridgeCallbackDispatcher()
        val calls = mutableListOf<String>()
        dispatcher.register("downloadAndRunBotguard") { calls += "first" }
        dispatcher.register("downloadAndRunBotguard") { calls += "second" }

        assertTrue(dispatcher.dispatch("downloadAndRunBotguard", emptyList()))
        assertEquals(listOf("second"), calls)
    }

    @Test
    fun unregisterRemovesCallback() {
        val dispatcher = BridgeCallbackDispatcher()
        dispatcher.register("potState") { }
        dispatcher.unregister("potState")
        assertFalse(dispatcher.isRegistered("potState"))
        assertFalse(dispatcher.dispatch("potState", listOf("pot_ready", "")))
    }

    @Test
    fun clearRemovesAllCallbacks() {
        val dispatcher = BridgeCallbackDispatcher()
        dispatcher.register("downloadAndRunBotguard") { }
        dispatcher.register("potState") { }
        dispatcher.clear()
        assertFalse(dispatcher.dispatch("downloadAndRunBotguard", emptyList()))
        assertFalse(dispatcher.dispatch("potState", listOf("pot_ready", "")))
    }

    @Test
    fun zeroArgCallbackReceivesEmptyList() {
        val dispatcher = BridgeCallbackDispatcher()
        var received: List<String>? = null
        dispatcher.register("downloadAndRunBotguard") { args -> received = args }
        assertTrue(dispatcher.dispatch("downloadAndRunBotguard", emptyList()))
        assertEquals(emptyList<String>(), received)
    }
}
