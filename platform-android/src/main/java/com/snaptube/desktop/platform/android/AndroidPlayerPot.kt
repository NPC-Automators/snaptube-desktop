package com.snaptube.desktop.platform.android

import android.content.Context
import android.util.Base64
import com.snaptube.desktop.extractor.PlayerPotEncoding

/**
 * Wave K4d — the §2.5A player-POT routing on Android, honestly split
 * (EXTRACTOR-RE.md §2.5A).
 *
 * In the original, the player POT is produced by
 * `wm.d().c(appContext, visitorData)`, returning a serialized
 * `com.youtube.proto.ServiceIntegrityDimensions` container. That
 * generator is Google's device-side attestation (SafetyNet/DroidGuard
 * class): it runs device/Google-side, the `wm` class is obfuscated and
 * not in the decompiled tree, and NO public Android API implements it.
 * It therefore cannot be written here without faking an attestation —
 * which this code never does.
 *
 * What IS implemented, because it is fully evidenced:
 *  - the routing shape: visitorData in, serialized container bytes from
 *    a platform delegate, token string out;
 *  - the encoding: the container bytes are Base64-encoded with Android
 *    flags `11` (`NO_PADDING | NO_WRAP | URL_SAFE`) — the exact flags
 *    the original passes.
 *
 * A host that has a real delegate (e.g. an app legitimately integrated
 * with Google's integrity stack) supplies it via [PlayerPotDelegate];
 * everyone else gets `null` — token-less — and the K3 caller's PReq/PRec
 * logic decides whether that is fatal (PReq: the client attempt fails;
 * PRec: proceed without a token), exactly as in the original.
 */
fun interface PlayerPotDelegate {
    /**
     * Produce the serialized `ServiceIntegrityDimensions` container
     * bytes for [visitorData], or null when no token can be produced.
     * In the original this is `wm.d().c(appContext, visitorData)`.
     */
    fun generate(context: Context, visitorData: String): ByteArray?
}

/**
 * Android player-POT generator: [PlayerPotDelegate] bytes in, §2.5A
 * token out.
 *
 * [context] is nullable only so JVM unit tests can exercise the routing
 * and encoding without an Android runtime; production hosts pass the
 * application context. A null context behaves like a missing delegate
 * (token-less), because the delegate cannot be invoked without one.
 *
 * The [encode] seam defaults to the real on-device encoding
 * (`android.util.Base64` with flags 11). It exists so unit tests can
 * substitute [PlayerPotEncoding.encodeContainer], which is byte-for-byte
 * equivalent (URL-safe alphabet, no padding, no line wraps — see that
 * object's KDoc); production code should never override it.
 */
class AndroidPlayerPoTokenGenerator(
    private val context: Context?,
    private val delegate: PlayerPotDelegate?,
    private val encode: (ByteArray) -> String = { bytes ->
        Base64.encodeToString(bytes, BASE64_FLAGS)
    }
) {
    constructor(context: Context, delegate: PlayerPotDelegate?) : this(context as Context?, delegate)

    /**
     * The §2.5A player POT for [visitorData], or null when token-less
     * (no delegate, no context, or the delegate produced nothing).
     */
    fun playerPoToken(visitorData: String): String? {
        val activeDelegate = delegate ?: return null
        val activeContext = context ?: return null
        val container = activeDelegate.generate(activeContext, visitorData) ?: return null
        return encode(container)
    }

    companion object {
        /**
         * The original's Base64 flags: 11 =
         * `Base64.NO_PADDING` (2) | `Base64.NO_WRAP` (1) |
         * `Base64.URL_SAFE` (8).
         */
        const val BASE64_FLAGS: Int = 11
    }
}
