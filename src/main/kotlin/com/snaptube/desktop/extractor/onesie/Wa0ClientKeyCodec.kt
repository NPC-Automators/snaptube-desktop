package com.snaptube.desktop.extractor.onesie

import java.util.Base64

/**
 * Wave K5c - port of the original `o.wa0.a`, the `clientKey`
 * string-to-bytes conversion used by the Onesie endpoint resolver
 * (`tu7`, EXTRACTOR-RE.md s8.3).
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
 */
object Wa0ClientKeyCodec {

    /** Original: `wa0.a(clientKeyString)` - Base64-decodes the config's `clientKey`. */
    fun clientKeyToBytes(clientKey: String): ByteArray =
        Base64.getDecoder().decode(clientKey)

    /** Inverse of [clientKeyToBytes]: Base64, NO_WRAP. */
    fun bytesToClientKey(bytes: ByteArray): String =
        Base64.getEncoder().encodeToString(bytes)
}
