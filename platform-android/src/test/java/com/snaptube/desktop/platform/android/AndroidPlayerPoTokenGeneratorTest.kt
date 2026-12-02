package com.snaptube.desktop.platform.android

import android.content.Context
import android.content.ContextWrapper
import com.snaptube.desktop.extractor.PlayerPotEncoding
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/**
 * Wave K4d — JVM unit tests for the §2.5A player-POT routing.
 *
 * The generator's Android dependencies are kept out of these tests:
 *  - the [Context] is a bare [ContextWrapper] around null (the fake
 *    delegates ignore it; no Android runtime method is ever invoked);
 *  - the encoder is [PlayerPotEncoding.encodeContainer], the pure-JVM
 *    twin of the production `android.util.Base64` flags-11 encoding
 *    (the Android stub jar cannot encode in local unit tests).
 */
class AndroidPlayerPoTokenGeneratorTest {

    private val context: Context = ContextWrapper(null)

    private fun generator(delegate: PlayerPotDelegate?) =
        AndroidPlayerPoTokenGenerator(
            context = context,
            delegate = delegate,
            encode = PlayerPotEncoding::encodeContainer
        )

    @Test
    fun tokenIsEncodingOfDelegateBytes() {
        val container = byteArrayOf(0xFB.toByte(), 0xFF.toByte(), 0xFE.toByte(), 0x01)
        val delegate = PlayerPotDelegate { _, visitorData ->
            assertEquals("visitor-data-1", visitorData)
            container
        }
        assertEquals(
            PlayerPotEncoding.encodeContainer(container),
            generator(delegate).playerPoToken("visitor-data-1")
        )
        // And the encoding is the flags-11 form (URL-safe, unpadded).
        assertEquals("-__-AQ", generator(delegate).playerPoToken("visitor-data-1"))
    }

    @Test
    fun nullDelegateYieldsNullToken() {
        assertNull(generator(null).playerPoToken("visitor-data-1"))
    }

    @Test
    fun delegateReturningNullYieldsNullToken() {
        val delegate = PlayerPotDelegate { _, _ -> null }
        assertNull(generator(delegate).playerPoToken("visitor-data-1"))
    }

    @Test
    fun nullContextYieldsNullToken() {
        val delegate = PlayerPotDelegate { _, _ -> byteArrayOf(1, 2, 3) }
        val noContext = AndroidPlayerPoTokenGenerator(
            context = null,
            delegate = delegate,
            encode = PlayerPotEncoding::encodeContainer
        )
        assertNull(noContext.playerPoToken("visitor-data-1"))
    }

    @Test
    fun base64FlagsAreTheOriginalsEleven() {
        // NO_PADDING (2) | NO_WRAP (1) | URL_SAFE (8) = 11 (§2.5A) — the
        // bit decomposition of our own constant. (The framework values
        // themselves cannot be asserted here: AGP's mockable android.jar
        // zeroes field values, so reading android.util.Base64.NO_PADDING
        // et al. under the JVM runner returns 0 — CI run 46879647742.)
        assertEquals(11, AndroidPlayerPoTokenGenerator.BASE64_FLAGS)
        assertEquals(2, AndroidPlayerPoTokenGenerator.BASE64_FLAGS and 2)
        assertEquals(1, AndroidPlayerPoTokenGenerator.BASE64_FLAGS and 1)
        assertEquals(8, AndroidPlayerPoTokenGenerator.BASE64_FLAGS and 8)
    }
}
