package com.snaptube.desktop.platform.android

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/**
 * Wave K4d — JVM unit tests for the evaluateJavascript result unwrapping
 * (see JsEvalResult.kt for the provider-consumption evidence).
 */
class JsEvalResultTest {

    @Test
    fun nullStaysNull() {
        assertNull(unwrapEvaluateJavascriptResult(null))
    }

    @Test
    fun bareNullLiteralBecomesNull() {
        // JS null / undefined arrive as the bare literal `null`.
        assertNull(unwrapEvaluateJavascriptResult("null"))
    }

    @Test
    fun quotedNullStringUnwrapsToTheStringNull() {
        assertEquals("null", unwrapEvaluateJavascriptResult("\"null\""))
    }

    @Test
    fun quotedStringIsUnwrapped() {
        assertEquals("bridge-token", unwrapEvaluateJavascriptResult("\"bridge-token\""))
    }

    @Test
    fun quotedJsonObjectStringIsUnwrappedForThePotParser() {
        // BaseJsPatch's mint parses the result as a JSON object and reads
        // `pot`; the Android JSON string layer must be removed first.
        val raw = "\"{\\\"pot\\\":\\\"abc123\\\"}\""
        assertEquals("{\"pot\":\"abc123\"}", unwrapEvaluateJavascriptResult(raw))
    }

    @Test
    fun escapesAreDecoded() {
        assertEquals("a\nb\tc\"d\\e", unwrapEvaluateJavascriptResult("\"a\\nb\\tc\\\"d\\\\e\""))
        assertEquals("A", unwrapEvaluateJavascriptResult("\"\\u0041\""))
    }

    @Test
    fun bareLiteralsPassThrough() {
        assertEquals("42", unwrapEvaluateJavascriptResult("42"))
        assertEquals("true", unwrapEvaluateJavascriptResult("true"))
    }

    @Test
    fun commaSeparatedByteStringSurvivesUnwrapping() {
        // BotGuard's token byte string form (comma-separated).
        assertEquals("1,2,3,255", unwrapEvaluateJavascriptResult("\"1,2,3,255\""))
    }
}
