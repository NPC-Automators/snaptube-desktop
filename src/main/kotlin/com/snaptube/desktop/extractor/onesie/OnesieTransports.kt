package com.snaptube.desktop.extractor.onesie

/**
 * Wave K5c - transport seams for the Onesie chain (EXTRACTOR-RE.md
 * s8.3). Both are injected so the resolver and the orchestrator are
 * fully testable without a network.
 */

/**
 * Plain-text GET seam used by the endpoint resolver (`tu7`): the
 * redirector probe and the `tv_config` fetch.
 */
fun interface OnesieHttpTransport {
    suspend fun get(url: String, headers: Map<String, String>): String
}

/**
 * Host HTTP bridge seam used by the orchestrator (`vu7`): the
 * original's `xlc.E(url, headers, base64(body))`. The request body
 * crosses the bridge Base64-encoded in BOTH wrapping modes; the raw
 * response bytes (a UMP stream) come back.
 */
fun interface OnesieBridgeTransport {
    suspend fun post(url: String, headers: Map<String, String>, base64Body: String): ByteArray
}

/**
 * Header sets from s8.3. The spec names the user agents only as
 * "Mac/Chrome-138 UA" (Onesie set) and "PlayStation 5 UA" (TV set);
 * the literals below are the standard strings for those descriptions -
 * the exact original literals were not reproduced in the spec.
 */
object OnesieHeaders {

    const val DEFAULT_ONESIE_USER_AGENT =
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 " +
            "(KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36"

    const val TV_USER_AGENT =
        "Mozilla/5.0 (PlayStation; PlayStation 5/2.26) AppleWebKit/605.1.15 " +
            "(KHTML, like Gecko) Version/13.0 Safari/605.1.15"

    /** Onesie header set (redirector probe): `vu7.b(ua)` shape. */
    fun onesieHeaders(userAgent: String = DEFAULT_ONESIE_USER_AGENT): Map<String, String> = linkedMapOf(
        "sec-fetch-mode" to "cors",
        "Accept-Language" to "*",
        "accept" to "*/*",
        "User-Agent" to userAgent
    )

    /** TV header set (`tv_config` fetch). */
    fun tvHeaders(): Map<String, String> = linkedMapOf(
        "User-Agent" to TV_USER_AGENT,
        "Referer" to "https://www.youtube.com/tv",
        "Accept-Language" to "*",
        "accept" to "*/*",
        "Sec-Fetch-Mode" to "cors",
        "Sec-Fetch-Site" to "same-origin",
        "Sec-Fetch-Dest" to "empty"
    )

    /**
     * POST header set (`vu7.b(ua)` + Referer + per-mode Content-Type).
     * An empty supplied UA falls back to the Mac/Chrome-138 default,
     * as in the original.
     */
    fun postHeaders(userAgent: String, contentType: String): Map<String, String> = linkedMapOf(
        "sec-fetch-mode" to "cors",
        "Accept-Language" to "*",
        "accept" to "*/*",
        "User-Agent" to userAgent.ifEmpty { DEFAULT_ONESIE_USER_AGENT },
        "Referer" to "https://www.youtube.com/",
        "Content-Type" to contentType
    )
}
