package com.snaptube.desktop.extractor

import java.util.Base64

/**
 * Wave K4d — the pure-Kotlin half of the §2.5A player-POT encoding.
 *
 * In the original, the serialized `ServiceIntegrityDimensions` container
 * bytes are Base64-encoded with Android flags `11`
 * (`Base64.NO_PADDING | Base64.NO_WRAP | Base64.URL_SAFE`) before being
 * placed in `body.serviceIntegrityDimensions.poToken`
 * (EXTRACTOR-RE.md §2.5A).
 *
 * [encodeContainer] reproduces that encoding byte-for-byte with
 * `java.util.Base64.getUrlEncoder().withoutPadding()`:
 *  - URL_SAFE selects the `-`/`_` alphabet in both encoders,
 *  - NO_PADDING matches `withoutPadding()`,
 *  - NO_WRAP only suppresses line separators, which the URL encoder never
 *    emits in the first place.
 *
 * Keeping the encoder here (pure JVM, no Android types) makes the encoding
 * unit-testable on any host; the Android generator
 * (`AndroidPlayerPoTokenGenerator`) uses `android.util.Base64` with flags
 * 11 on device, which is equivalent by the argument above.
 */
object PlayerPotEncoding {

    /** Encode serialized container bytes exactly as the original does (flags 11). */
    fun encodeContainer(container: ByteArray): String =
        Base64.getUrlEncoder().withoutPadding().encodeToString(container)
}
