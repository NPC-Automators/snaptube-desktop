package com.snaptube.desktop.extractor.onesie

import com.snaptube.desktop.extractor.ExtractError
import com.snaptube.desktop.extractor.ExtractionException
import java.util.Base64
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject

/**
 * Wave K5c - port of the original `o.tu7` endpoint + key resolver
 * ("OnesieEndpointResolver", EXTRACTOR-RE.md s8.3).
 *
 * Resolution (`tu7.j()`), cached in a volatile with a 60 s safety
 * margin; TTL = `keyExpiresInSeconds * 1000`, default 300 000 ms:
 *
 *  1. GET the redirector `initplayback` probe (Onesie header set) -
 *     the response must start with `https://`; the endpoint base is
 *     the response up to `/initplayback`.
 *  2. GET `youtube.com/tv_config?...` (TV header set); strip the
 *     `)]}'` anti-JSON-hijacking prefix line; find
 *     `webPlayerContextConfig.<any>.onesieHotConfig`.
 *  3. Endpoint = redirectorBase + `baseUrl`.
 *
 * Failures surface as the repo's [ExtractionException] with code
 * [ExtractionException.ERR_ONESIE_REQUEST] (25) - the original's
 * `ExtractException(25, ...)` - so no local exception type is needed.
 */
class OnesieEndpointResolver(
    private val http: OnesieHttpTransport,
    private val nowMs: () -> Long = System::currentTimeMillis
) {

    /**
     * The `tu7.b` key-material record:
     * `a` = client key bytes (from the config's `clientKey` string via
     * [Wa0ClientKeyCodec]), `b` = `encryptedClientKey` (Base64-decoded),
     * `c` = `onesieUstreamerConfig` (Base64-decoded), `d` = `baseUrl`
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

    /** Original: `tu7.j()` - resolve, serving the volatile cache while fresh. */
    suspend fun resolve(): ResolvedEndpoint {
        val now = nowMs()
        cached?.let { entry ->
            if (now < entry.expiresAtMs - SAFETY_MARGIN_MS) return entry.resolved
        }
        val resolved = try {
            resolveUncached()
        } catch (e: ExtractionException) {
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
        // Step 1: redirector probe.
        val redirectorResponse = http.get(REDIRECTOR_URL, OnesieHeaders.onesieHeaders())
        if (!redirectorResponse.startsWith("https://")) {
            throw urlInvalid("redirector response is not an https url: $redirectorResponse")
        }
        val initplaybackIndex = redirectorResponse.indexOf("/initplayback")
        if (initplaybackIndex < 0) {
            throw urlInvalid("redirector response has no /initplayback: $redirectorResponse")
        }
        val redirectorBase = redirectorResponse.substring(0, initplaybackIndex)

        // Step 2: tv_config -> onesieHotConfig.
        val tvConfigResponse = http.get(TV_CONFIG_URL, OnesieHeaders.tvHeaders())
        val hotConfig = parseOnesieHotConfig(tvConfigResponse)
        val clientKey = hotConfig.stringField("clientKey")
        val encryptedClientKey = hotConfig.stringField("encryptedClientKey")
        val onesieUstreamerConfig = hotConfig.stringField("onesieUstreamerConfig")
        val baseUrl = hotConfig.stringField("baseUrl")
        if (clientKey == null || encryptedClientKey == null ||
            onesieUstreamerConfig == null || baseUrl == null
        ) {
            throw urlInvalid("onesieHotConfig is missing required fields: $hotConfig")
        }
        val ttlMs = hotConfig.longField("keyExpiresInSeconds")?.times(1000L) ?: DEFAULT_TTL_MS

        // Step 3: endpoint composition.
        val endpoint = redirectorBase + baseUrl
        if (!endpoint.startsWith("https://")) {
            throw urlInvalid("composed endpoint is not an https url: $endpoint")
        }
        return ResolvedEndpoint(
            endpoint = endpoint,
            keyMaterial = KeyMaterial(
                clientKeyBytes = Wa0ClientKeyCodec.clientKeyToBytes(clientKey),
                encryptedClientKey = Base64.getDecoder().decode(encryptedClientKey),
                onesieUstreamerConfig = Base64.getDecoder().decode(onesieUstreamerConfig),
                baseUrlSuffix = baseUrl
            ),
            ttlMs = ttlMs
        )
    }

    private fun urlInvalid(detail: String): ExtractionException = ExtractionException(
        ExtractError.OTHER,
        ExtractionException.ERR_ONESIE_REQUEST,
        "url invalid, $detail"
    )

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
         * Strips the `)]}'` anti-JSON-hijacking prefix line and finds
         * `webPlayerContextConfig.<any>.onesieHotConfig` in the
         * `tv_config` payload.
         */
        fun parseOnesieHotConfig(tvConfigResponse: String): JsonObject {
            val jsonText = tvConfigResponse
                .removePrefix(")]}'")
                .trimStart('\r', '\n', ' ', '\t')
            val root = Json.parseToJsonElement(jsonText).jsonObject
            val contextConfigs = root["webPlayerContextConfig"]?.jsonObject
                ?: throw IllegalArgumentException("webPlayerContextConfig not found in tv_config")
            for ((_, value) in contextConfigs) {
                val config = value as? JsonObject ?: continue
                val hot = config["onesieHotConfig"] as? JsonObject
                if (hot != null) return hot
            }
            throw IllegalArgumentException("onesieHotConfig not found in tv_config")
        }
    }
}
