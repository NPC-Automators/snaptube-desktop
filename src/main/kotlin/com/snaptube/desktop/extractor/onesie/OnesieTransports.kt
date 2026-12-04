package com.snaptube.desktop.extractor.onesie

/**
 * Wave K5c / K6-5 correction - transport seams for the Onesie chain
 * (EXTRACTOR-RE.md s8.3). Both are injected so the resolver and the
 * orchestrator are fully testable without a network.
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
 * Header sets, verbatim from the decompiled originals
 * (jadx classes4 `o/tu7.java` and `o/vu7.java`).
 *
 * K6-5 correction: the previous TV user agent
 * ("Mozilla/5.0 (PlayStation; PlayStation 5/2.26) AppleWebKit/605.1.15
 * (KHTML, like Gecko) Version/13.0 Safari/605.1.15") was INVENTED —
 * the spec had only named it "PlayStation 5 UA". The real literal
 * from `tu7.c()` is [TV_USER_AGENT] below. The TV set also carries
 * `Sec-GPC: 1` (the original's `DbParams.GZIP_DATA_EVENT` value),
 * which the previous port omitted, and its `Accept` header is
 * capitalised exactly as in `tu7.c()`.
 */
object OnesieHeaders {

    /** `tu7.b()` / `vu7.b(ua)` fallback UA, verbatim. */
    const val DEFAULT_ONESIE_USER_AGENT =
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 " +
            "(KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36"

    /** `tu7.c()` User-Agent, verbatim — PlayStation 5/10.20 + PS4, Version/14.0. */
    const val TV_USER_AGENT =
        "Mozilla/5.0 (PlayStation; PlayStation 5/10.20; PlayStation 4) " +
            "AppleWebKit/605.1.15 (KHTML, like Gecko) Version/14.0 Safari/605.1.15"

    /** Onesie header set (redirector probe): `tu7.b()` shape. */
    fun onesieHeaders(userAgent: String = DEFAULT_ONESIE_USER_AGENT): Map<String, String> = linkedMapOf(
        "sec-fetch-mode" to "cors",
        "Accept-Language" to "*",
        "accept" to "*/*",
        "User-Agent" to userAgent
    )

    /** TV header set (`tv_config` fetch): `tu7.c()`, verbatim and in order. */
    fun tvHeaders(): Map<String, String> = linkedMapOf(
        "User-Agent" to TV_USER_AGENT,
        "Referer" to "https://www.youtube.com/tv",
        "Accept" to "*/*",
        "Accept-Language" to "*",
        "Sec-Fetch-Dest" to "empty",
        "Sec-Fetch-Mode" to "cors",
        "Sec-Fetch-Site" to "same-origin",
        "Sec-GPC" to "1"
    )

    /**
     * POST header set (`vu7.b(ua)`, then `vu7.i/k` append
     * Content-Type and Referer in that order). An empty supplied UA
     * falls back to the Mac/Chrome-138 default, as in `vu7.b`
     * (`d5b.b(str)` blank check).
     */
    fun postHeaders(userAgent: String, contentType: String): Map<String, String> = linkedMapOf(
        "sec-fetch-mode" to "cors",
        "Accept-Language" to "*",
        "accept" to "*/*",
        "User-Agent" to userAgent.ifEmpty { DEFAULT_ONESIE_USER_AGENT },
        "Content-Type" to contentType,
        "Referer" to "https://www.youtube.com/"
    )
}
