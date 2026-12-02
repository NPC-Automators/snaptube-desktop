package com.snaptube.desktop.platform.android

import com.snaptube.desktop.extractor.PlayerPotEncoding
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test

/**
 * Wave K4d — encoding vectors for the §2.5A player-POT Base64 variant
 * (Android flags 11 = NO_PADDING | NO_WRAP | URL_SAFE).
 */
class PlayerPotEncodingTest {

    @Test
    fun emptyContainerEncodesToEmptyString() {
        assertEquals("", PlayerPotEncoding.encodeContainer(ByteArray(0)))
    }

    @Test
    fun knownBytesEncodeWithoutPadding() {
        // "Hello" -> standard base64 "SGVsbG8=" -> padding stripped.
        assertEquals("SGVsbG8", PlayerPotEncoding.encodeContainer("Hello".encodeToByteArray()))
        // Single byte 0x01 -> "AQ==" -> "AQ".
        assertEquals("AQ", PlayerPotEncoding.encodeContainer(byteArrayOf(1)))
    }

    @Test
    fun urlSafeAlphabetReplacesPlusAndSlash() {
        // 0xFB 0xFF 0xFE encodes as "+//+" in standard base64; the
        // URL_SAFE alphabet must produce "-__-" instead, proving the
        // URL_SAFE flag is in effect.
        val bytes = byteArrayOf(0xFB.toByte(), 0xFF.toByte(), 0xFE.toByte())
        assertEquals("-__-", PlayerPotEncoding.encodeContainer(bytes))
    }

    @Test
    fun longerVectorMatchesUrlEncoder() {
        val bytes = ByteArray(32) { (it * 7 + 3).toByte() }
        val encoded = PlayerPotEncoding.encodeContainer(bytes)
        assertEquals(43, encoded.length) // ceil(32/3)*4 - 1 padding char
        assertFalse(encoded.contains('='))
        assertFalse(encoded.contains('+'))
        assertFalse(encoded.contains('/'))
    }
}
