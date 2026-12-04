package com.snaptube.desktop.extractor.onesie

import java.util.Base64

/**
 * Wave K5c / K6-5 correction - port of the original `o.wa0.a`, the
 * `clientKey` string-to-bytes conversion used by the Onesie endpoint
 * resolver (`tu7`, EXTRACTOR-RE.md s8.3).
 *
 * AUDIT CORRECTION: s8.3's text (and s8.4) calls this conversion "most
 * plausibly a hex decode" - an inference from `vu7.h()`'s base64-to-hex
 * pattern in the same flow. The audit chain
 * `wa0.a -> p5c.g() -> o.jf2 -> o.jm` proves it is in fact
 * `android.util.Base64.decode(str, 0)` / `encodeToString(bytes, 2)`:
 * a Base64 codec, NOT hex. This port follows the audit, not the
 * s8.3 inference.
 *
 * Android flag mapping onto `java.util.Base64`:
 *  - decode flag `0` (DEFAULT): standard alphabet, padding accepted -
 *    [Base64.getDecoder].
 *  - encode flag `2` (NO_WRAP): standard alphabet with padding, no
 *    line separators - [Base64.getEncoder] (the basic encoder never
 *    wraps).
 *
 * K6-5 strictness alignment: `android.util.Base64`'s DEFAULT decoder
 * SKIPS whitespace in its input, while `java.util.Base64`'s basic
 * decoder rejects it. [clientKeyToBytes] therefore strips whitespace
 * before decoding, matching the original's tolerance; all other
 * strictness (alphabet, padding) stays the basic decoder's, as with
 * the Android DEFAULT decoder.
 */
object Wa0ClientKeyCodec {

    /** Original: `wa0.a(clientKeyString)` - Base64-decodes the config's `clientKey`. */
    fun clientKeyToBytes(clientKey: String): ByteArray =
        Base64.getDecoder().decode(clientKey.filterNot { it.isWhitespace() })

    /** Inverse of [clientKeyToBytes]: Base64, NO_WRAP. */
    fun bytesToClientKey(bytes: ByteArray): String =
        Base64.getEncoder().encodeToString(bytes)
}

/**
 * K6-5 - Okio `ByteString.decodeBase64` equivalent semantics, for the
 * fields the original decodes through Okio rather than through
 * `android.util.Base64` or a MIME decoder:
 *  - `tu7.a`: `encryptedClientKey` and `onesieUstreamerConfig`
 *    (`ByteString.decodeBase64(...).toByteArray()`);
 *  - `vu7.h`: the videoId on the hex path
 *    (`ByteString.decodeBase64(str).hex()`).
 *
 * Okio's decoder is LENIENT where `java.util.Base64`'s basic decoder
 * is strict: it ignores whitespace anywhere in the input and accepts
 * missing trailing padding. It is NOT a MIME decoder - characters
 * outside the Base64 alphabet (other than whitespace) make Okio
 * return null (which the original then dereferences). This helper
 * reproduces the lenient parts (whitespace skipped, padding
 * synthesised) and throws [IllegalArgumentException] for the inputs
 * Okio would have rejected with null.
 */
object OkioBase64 {

    /** Decodes [value] with Okio `ByteString.decodeBase64` semantics. */
    fun decode(value: String): ByteArray {
        val compact = value.filterNot { it.isWhitespace() }
        val padded = when (compact.length % 4) {
            0 -> compact
            2 -> "$compact=="
            3 -> "$compact="
            else -> throw IllegalArgumentException("Invalid base64 length: ${compact.length}")
        }
        return try {
            Base64.getDecoder().decode(padded)
        } catch (e: IllegalArgumentException) {
            throw IllegalArgumentException("Invalid base64 input", e)
        }
    }
}
