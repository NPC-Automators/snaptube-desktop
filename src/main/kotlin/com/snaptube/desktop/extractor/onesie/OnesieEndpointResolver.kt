package com.snaptube.desktop.extractor.onesie

import com.snaptube.desktop.extractor.ExtractError
import com.snaptube.desktop.extractor.ExtractionException
import java.io.IOException
import java.net.MalformedURLException
import java.net.URL
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject

/**
 * Wave K5c / K6-5 correction - port of the original `o.tu7` endpoint
 * + key resolver ("OnesieEndpointResolver", EXTRACTOR-RE.md s8.3).
 *
 * Resolution (`tu7.j()`), cached in a volatile; the cache is fresh
 * while `now + 60_000 < expiresAt` (`tu7.h`); TTL =
 * `keyExpiresInSeconds * 1000` when that value is > 0, else the
 * 300 000 ms default (`tu7.g` — K6-5: an explicit
 * `keyExpiresInSeconds: 0` therefore yields the DEFAULT, not 0):
 *
 *  1. GET the redirector `initplayback` probe (Onesie header set,
 *     `tu7.b`) - `tu7.f`: the response must start with `https://`
 *     (else `IOException("Invalid redirector response: <url>")`) and
 *     is TRIMMED; the endpoint base is the response up to the first
 *     `/initplayback` (`tu7.e`: `split("/initplayback")[0]` — the
 *     whole string when the marker is absent, no error).
 *  2. GET `youtube.com/tv_config?...` (TV header set, `tu7.c`);
 *     `tu7.k` strips the anti-JSON-hijacking prefix (see
 *     [stripTvConfigPrefix]); `tu7.i` finds
 *     `webPlayerContextConfig.<any>.onesieHotConfig`.
 *  3. Endpoint = redirectorBase + `baseUrl` (`tu7.e`), validated by
 *     `tu7.d` (`java.net.URL` parse).
 *
 * Error shapes (`tu7.j`): `IOException` / JSON failures raised while
 * resolving are wrapped as
 * `ExtractException(25, "OnesieEndpointResolver.resolve fail", cause)`;
 * the `ExtractException` from `tu7.d` ("url invalid, <url>") is NOT
 * wrapped and propagates as-is. Desktop merged-exception mapping:
 * both surface as [ExtractionException] with code
 * [ExtractionException.ERR_ONESIE_REQUEST] (25).
 *
 * Field decoders (`tu7.a`): `clientKey` via `wa0.a`
 * ([Wa0ClientKeyCodec]); `encryptedClientKey` and
 * `onesieUstreamerConfig` via Okio `ByteString.decodeBase64`
 * ([OkioBase64] — lenient whitespace/padding semantics). A missing
 * or undecodable field makes `tu7.a` throw
 * `IOException("Failed to parse onesieHotConfig fields", cause)`,
 * which `tu7.j` then wraps as a resolve failure.
 */
class OnesieEndpointResolver(
    private val http: OnesieHttpTransport,
    private val nowMs: () -> Long = System::currentTimeMillis
) {

    /**
     * The `tu7.b` key-material record:
     * `a` = client key bytes (from the config's `clientKey` string via
     * [Wa0ClientKeyCodec]), `b` = `encryptedClientKey` (Okio-Base64),
     * `c` = `onesieUstreamerConfig` (Okio-Base64), `d` = `baseUrl`
     * suffix.
     */
    class KeyMaterial(
        val clientKeyBytes: ByteArray,
        val encryptedClientKey: ByteArray,
        val onesieUstreamerConfig: ByteArray,
        val baseUrlSuffix: String
    ) {
        override fun equals(other: Any?): Boolean {
            if (this === other) return true
            if (other !is KeyMaterial) return false
            return clientKeyBytes.contentEquals(other.clientKeyBytes) &&
                encryptedClientKey.contentEquals(other.encryptedClientKey) &&
                onesieUstreamerConfig.contentEquals(other.onesieUstreamerConfig) &&
                baseUrlSuffix == other.baseUrlSuffix
        }

        override fun hashCode(): Int {
            var result = clientKeyBytes.contentHashCode()
            result = 31 * result + encryptedClientKey.contentHashCode()
            result = 31 * result + onesieUstreamerConfig.contentHashCode()
            result = 31 * result + baseUrlSuffix.hashCode()
            return result
        }
    }

    /** A resolved endpoint plus its key material. */
    data class ResolvedEndpoint(
        val endpoint: String,
        val keyMaterial: KeyMaterial,
        val ttlMs: Long
    )

    private class CachedResolution(
        val resolved: ResolvedEndpoint,
        val expiresAtMs: Long
    )

    @Volatile
    private var cached: CachedResolution? = null

    /** Original: `tu7.j()` - resolve, serving the volatile cache while fresh (`tu7.h`). */
    suspend fun resolve(): ResolvedEndpoint {
        val now = nowMs()
        cached?.let { entry ->
            if (now + SAFETY_MARGIN_MS < entry.expiresAtMs) return entry.resolved
        }
        val resolved = try {
            resolveUncached()
        } catch (e: ExtractionException) {
            // tu7.d's ExtractException propagates unwrapped.
            throw e
        } catch (e: Exception) {
            throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_ONESIE_REQUEST,
                "OnesieEndpointResolver.resolve fail",
                e
            )
        }
        cached = CachedResolution(resolved, nowMs() + resolved.ttlMs)
        return resolved
    }

    private suspend fun resolveUncached(): ResolvedEndpoint {
        // Step 1: redirector probe (tu7.f + tu7.e).
        val redirectorResponse = http.get(REDIRECTOR_URL, OnesieHeaders.onesieHeaders())
        if (!redirectorResponse.startsWith("https://")) {
            throw IOException("Invalid redirector response: $REDIRECTOR_URL")
        }
        val redirectorBase = redirectorResponse.trim().substringBefore("/initplayback")

        // Step 2: tv_config -> onesieHotConfig (tu7.g -> tu7.k/tu7.i/tu7.a).
        val tvConfigResponse = http.get(TV_CONFIG_URL, OnesieHeaders.tvHeaders())
        val hotConfig = parseOnesieHotConfig(tvConfigResponse)
        val keyMaterial = try {
            KeyMaterial(
                clientKeyBytes = Wa0ClientKeyCodec.clientKeyToBytes(
                    hotConfig.stringField("clientKey")
                        ?: throw IllegalArgumentException("missing clientKey")
                ),
                encryptedClientKey = OkioBase64.decode(
                    hotConfig.stringField("encryptedClientKey")
                        ?: throw IllegalArgumentException("missing encryptedClientKey")
                ),
                onesieUstreamerConfig = OkioBase64.decode(
                    hotConfig.stringField("onesieUstreamerConfig")
                        ?: throw IllegalArgumentException("missing onesieUstreamerConfig")
                ),
                baseUrlSuffix = hotConfig.stringField("baseUrl")
                    ?: throw IllegalArgumentException("missing baseUrl")
            )
        } catch (e: Exception) {
            // tu7.a: JSONException -> IOException("Failed to parse onesieHotConfig fields").
            throw IOException("Failed to parse onesieHotConfig fields", e)
        }
        // tu7.g: optLong("keyExpiresInSeconds", 0); > 0 ? *1000 : 300_000.
        val keyExpiresInSeconds = hotConfig.longField("keyExpiresInSeconds") ?: 0L
        val ttlMs = if (keyExpiresInSeconds > 0) keyExpiresInSeconds * 1000L else DEFAULT_TTL_MS

        // Step 3: endpoint composition (tu7.e) + validation (tu7.d).
        val endpoint = redirectorBase + keyMaterial.baseUrlSuffix
        validateUrl(endpoint)
        return ResolvedEndpoint(
            endpoint = endpoint,
            keyMaterial = keyMaterial,
            ttlMs = ttlMs
        )
    }

    /** `tu7.d`: a `java.net.URL` parse failure is `ExtractException(25, "url invalid, <url>")`. */
    private fun validateUrl(url: String) {
        try {
            URL(url)
        } catch (e: MalformedURLException) {
            throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_ONESIE_REQUEST,
                "url invalid, $url",
                e
            )
        }
    }

    private fun JsonObject.stringField(name: String): String? =
        (this[name] as? kotlinx.serialization.json.JsonPrimitive)?.content

    private fun JsonObject.longField(name: String): Long? =
        (this[name] as? kotlinx.serialization.json.JsonPrimitive)?.content?.toLongOrNull()

    companion object {
        const val DEFAULT_TTL_MS = 300_000L
        const val SAFETY_MARGIN_MS = 60_000L

        /** Exact probe URL from s8.3 (note the doubled `cmo` parameter, as in the original). */
        const val REDIRECTOR_URL =
            "https://redirector.googlevideo.com/initplayback?source=youtube" +
                "&oeis=1&c=TVHTML5&oad=3200&ovd=3200&oaad=3200&oavd=3200&ocs=700" +
                "&oewis=1&oputc=1&ofpcc=1&msp=1&odepv=1&alr=yes&id=43620" +
                "&cmo=sensitive_content=yes&cmo=td=c.youtube.com&sc=yes"

        const val TV_CONFIG_URL =
            "https://www.youtube.com/tv_config?action_get_config=true&client=lb4&theme=cl"

        /**
         * `tu7.k`: normalises CRLF to LF, requires the response to
         * start with the anti-JSON-hijacking prefix `)]}`, and
         * returns everything after the FIRST newline (the empty
         * string when there is no newline).
         */
        fun stripTvConfigPrefix(response: String?): String {
            if (response == null) throw IOException("tv_config empty response")
            val normalized = response.replace("\r\n", "\n")
            if (!normalized.startsWith(")]}")) {
                throw IOException("Invalid tv_config response format")
            }
            val newline = normalized.indexOf('\n')
            return if (newline < 0) "" else normalized.substring(newline + 1)
        }

        /**
         * `tu7.k` + `tu7.i`: strips the prefix line, then finds
         * `webPlayerContextConfig.<any>.onesieHotConfig` in the
         * `tv_config` payload. A missing `onesieHotConfig` is the
         * original's `IOException("onesieHotConfig not found in
         * tv_config response")`.
         */
        fun parseOnesieHotConfig(tvConfigResponse: String): JsonObject {
            val jsonText = stripTvConfigPrefix(tvConfigResponse)
            val root = Json.parseToJsonElement(jsonText).jsonObject
            val contextConfigs = root["webPlayerContextConfig"]?.jsonObject
                ?: throw IOException("onesieHotConfig not found in tv_config response")
            for ((_, value) in contextConfigs) {
                val config = value as? JsonObject ?: continue
                val hot = config["onesieHotConfig"] as? JsonObject
                if (hot != null) return hot
            }
            throw IOException("onesieHotConfig not found in tv_config response")
        }
    }
}
