package com.snaptube.desktop.extractor.onesie

import com.snaptube.desktop.extractor.ExtractError
import com.snaptube.desktop.extractor.ExtractionException
import com.snaptube.desktop.extractor.sabr.wire.HttpHeader
import com.snaptube.desktop.extractor.sabr.wire.InnertubeRequest
import com.snaptube.desktop.extractor.sabr.wire.OnesieHeader
import com.snaptube.desktop.extractor.sabr.wire.OnesieHeaderType
import com.snaptube.desktop.extractor.sabr.wire.OnesieInnertubeRequest
import com.snaptube.desktop.extractor.sabr.wire.OnesieInnertubeResponse
import com.snaptube.desktop.extractor.sabr.wire.OnesieProxyStatus
import com.snaptube.desktop.extractor.sabr.wire.OnesieRequest
import com.snaptube.desktop.extractor.sabr.wire.SabrError
import com.snaptube.desktop.extractor.sabr.wire.StreamerContext
import java.io.ByteArrayInputStream
import java.io.IOException
import java.util.Base64
import java.util.zip.GZIPInputStream

/**
 * Wave K5c - port of the original `o.vu7` request/response
 * orchestration (EXTRACTOR-RE.md s8.3): an encrypted (or, for
 * skip-encrypt clients, plaintext) Innertube player request proxied
 * through the Onesie endpoint resolved by [OnesieEndpointResolver].
 *
 * All wire messages reuse the existing Square Wire codecs in
 * `extractor/sabr/wire` (`OnesieInnertubeRequest`, `InnertubeRequest`,
 * `OnesieRequest`, `OnesieHeader`/`CryptoParams`,
 * `OnesieInnertubeResponse`, `SabrError`); no local message models
 * were needed.
 *
 * The Onesie API key is a CONSTRUCTOR PARAMETER: it is present in the
 * original source but redacted in the spec and is never invented here.
 */
class OnesieOrchestrator(
    private val apiKey: String,
    private val resolver: OnesieEndpointResolver,
    private val bridge: OnesieBridgeTransport
) {

    /**
     * Executes one Onesie player request and returns the player
     * response body string.
     *
     * @param videoIdBase64 the video id as the original receives it:
     *   Base64-encoded bytes; the POST query `id` is
     *   `hex(base64-decode(videoId))` (the `vu7.h()` pattern).
     * @param playerRequestJson the player-request JSON string carried
     *   as the payload's `body`.
     * @param callerHeaders the caller's header map for the payload;
     *   `X-Goog-Visitor-Id` is added from [visitorData] when absent.
     * @param skipEncrypt the client's `ClientConfig.isOnesieSkipEncrypt`.
     */
    suspend fun executePlayerRequest(
        videoIdBase64: String,
        playerRequestJson: String,
        callerHeaders: Map<String, String> = emptyMap(),
        visitorData: String? = null,
        clientVersion: String = "",
        skipEncrypt: Boolean = false,
        userAgent: String = ""
    ): String {
        // vu7.l error-wrapping shape (K6-5 alignment):
        //  - the OUTER catch rethrows ExtractException as-is and wraps
        //    any other exception as ExtractException(25, cause) — its
        //    message is the cause's message;
        //  - the INNER catch (around the POST + response unwrap)
        //    wraps IOException as
        //    ExtractException(25, "executePostRequest fail", cause).
        // The encrypt/decrypt/gzip stages throw their own
        // ExtractException(25, "<stage> fail", cause) inside, which
        // both catches pass through.
        try {
            return executePlayerRequestWrapped(
                videoIdBase64, playerRequestJson, callerHeaders,
                visitorData, clientVersion, skipEncrypt, userAgent
            )
        } catch (e: ExtractionException) {
            throw e
        } catch (e: Exception) {
            throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_ONESIE_REQUEST,
                e.message ?: "",
                e
            )
        }
    }

    private suspend fun executePlayerRequestWrapped(
        videoIdBase64: String,
        playerRequestJson: String,
        callerHeaders: Map<String, String> = emptyMap(),
        visitorData: String? = null,
        clientVersion: String = "",
        skipEncrypt: Boolean = false,
        userAgent: String = ""
    ): String {
        val resolved = resolver.resolve()
        val keyMaterial = resolved.keyMaterial

        val payload = buildPayload(playerRequestJson, callerHeaders, visitorData)
        val payloadBytes = payload.encode()

        val innertubeRequest = if (skipEncrypt) {
            // Skip-encrypt clients: unencrypted request, s8.3 flag set.
            InnertubeRequest(
                unencrypted_onesie_innertube_request = payloadBytes,
                encrypted_client_key = keyMaterial.encryptedClientKey,
                serialize_response_as_json = true,
                enable_ad_placements_preroll = true,
                enable_compression = true,
                use_jsonformatter_to_parse_player_response = true
            )
        } else {
            val encrypted = try {
                Su7Crypto.encrypt(keyMaterial.clientKeyBytes, payloadBytes)
            } catch (e: Exception) {
                throw ExtractionException(
                    ExtractError.OTHER,
                    ExtractionException.ERR_ONESIE_REQUEST,
                    "encryptRequest fail",
                    e
                )
            }
            InnertubeRequest(
                encrypted_onesie_innertube_request = encrypted.ciphertext,
                hmac = encrypted.hmac,
                iv = encrypted.iv,
                encrypted_client_key = keyMaterial.encryptedClientKey,
                enable_compression = false,
                use_jsonformatter_to_parse_player_response = true,
                serialize_response_as_json = true
            )
        }

        val onesieRequest = OnesieRequest(
            innertube_request = innertubeRequest,
            streamer_context = StreamerContext(
                client_info = StreamerContext.ClientInfo(client_version = clientVersion),
                po_token = null
            ),
            buffered_ranges = emptyList(),
            onesie_ustreamer_config = keyMaterial.onesieUstreamerConfig
        )

        // The body crosses the bridge Base64-encoded in both modes (xlc.E).
        val base64Body = Base64.getEncoder().encodeToString(onesieRequest.encode())
        val idHex = videoIdToHexId(videoIdBase64)
        val url: String
        val contentType: String
        if (skipEncrypt) {
            contentType = "application/x-protobuf"
            url = resolved.endpoint +
                "?id=$idHex&opr=1&por=1&onem=1&pvi=134,133,160&pai=139,140&rn=1"
        } else {
            contentType = "text/plain"
            url = resolved.endpoint + "?id=$idHex&opr=1&por=1&rn=1"
        }
        // vu7.l inner try: the POST (xlc.E), the urb UMP scan and the
        // vu7.r unwrap — IOException anywhere here is wrapped as
        // ExtractException(25, "executePostRequest fail", cause).
        try {
            val responseBytes = bridge.post(url, OnesieHeaders.postHeaders(userAgent, contentType), base64Body)
            val entry = selectPlayerResponseEntry(responseBytes)
            return unwrapPlayerResponse(entry, keyMaterial.clientKeyBytes)
        } catch (e: ExtractionException) {
            throw e
        } catch (e: IOException) {
            throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_ONESIE_REQUEST,
                "executePostRequest fail",
                e
            )
        }
    }

    /** The `OnesieInnertubeRequest` plaintext payload (s8.3). */
    private fun buildPayload(
        playerRequestJson: String,
        callerHeaders: Map<String, String>,
        visitorData: String?
    ): OnesieInnertubeRequest {
        val headers = LinkedHashMap(callerHeaders)
        if (!headers.containsKey("X-Goog-Visitor-Id") && !visitorData.isNullOrEmpty()) {
            headers["X-Goog-Visitor-Id"] = visitorData
        }
        return OnesieInnertubeRequest(
            url = "https://youtubei.googleapis.com/youtubei/v1/player?key=$apiKey",
            headers = headers.map { (name, value) -> HttpHeader(name = name, value = value) },
            body = playerRequestJson,
            proxied_by_trusted_bandaid = true,
            skip_response_encryption = true
        )
    }

    private class ResponseEntry(val header: OnesieHeader, var body: ByteArray? = null)

    /**
     * Parses the response UMP stream with the in-memory [UrbUmpReader]:
     * part 10 starts a pending entry (`OnesieHeader`), part 11 attaches
     * body bytes to the last entry, part 44 is a `SabrError`. Selects
     * the `ONESIE_PLAYER_RESPONSE` entry.
     */
    private fun selectPlayerResponseEntry(responseBytes: ByteArray): ResponseEntry {
        val parts = UrbUmpReader(listOf(responseBytes)).readParts()
        val entries = mutableListOf<ResponseEntry>()
        for (part in parts) {
            when (part.type) {
                PART_TYPE_HEADER -> entries.add(ResponseEntry(OnesieHeader.decode(part.payload)))
                // vu7.n: a body part attaches to the LAST entry via
                // LinkedList.getLast() — with no preceding header it
                // throws NoSuchElementException, which vu7.l's outer
                // catch wraps as ExtractException(25, cause). The
                // previous port silently dropped such a part.
                PART_TYPE_BODY -> entries.last().let { it.body = part.payload }
                PART_TYPE_SABR_ERROR -> {
                    val error = SabrError.decode(part.payload)
                    throw IOException("SABR_ERROR, " + error)
                }
            }
        }
        // vu7.m + vu7.l: no ONESIE_PLAYER_RESPONSE entry -> the inner
        // try raises IOException("findPlayerHeader failed"), wrapped
        // by the caller as "executePostRequest fail".
        return entries.firstOrNull { it.header.type == OnesieHeaderType.ONESIE_PLAYER_RESPONSE }
            ?: throw IOException("findPlayerHeader failed")
    }

    /** The `vu7.r` response unwrap. */
    private fun unwrapPlayerResponse(entry: ResponseEntry, clientKeyBytes: ByteArray): String {
        val cryptoParams = entry.header.crypto_params
            ?: throw IOException("Crypto params not found")
        // vu7.r: a header entry with no body part is
        // IOException("playerResponseBytes == null"), not an empty body.
        var bytes = entry.body ?: throw IOException("playerResponseBytes == null")

        val hmac = cryptoParams.hmac
        val iv = cryptoParams.iv
        if (hmac != null && iv != null) {
            bytes = try {
                Su7Crypto.decrypt(iv, hmac, bytes, clientKeyBytes)
            } catch (e: Exception) {
                throw ExtractionException(
                    ExtractError.OTHER,
                    ExtractionException.ERR_ONESIE_REQUEST,
                    "decryptResponse fail",
                    e
                )
            }
        }

        if (bytes.size >= 2 && bytes[0] == GZIP_MAGIC_0 && bytes[1] == GZIP_MAGIC_1) {
            bytes = try {
                GZIPInputStream(ByteArrayInputStream(bytes)).use { it.readBytes() }
            } catch (e: Exception) {
                throw ExtractionException(
                    ExtractError.OTHER,
                    ExtractionException.ERR_ONESIE_REQUEST,
                    "gzip decompress fail",
                    e
                )
            }
        }

        val response = OnesieInnertubeResponse.decode(bytes)
        if (response.onesie_proxy_status != OnesieProxyStatus.OK || response.http_status != 200) {
            throw IOException("playerResponse is not valid")
        }
        return response.body?.toString(Charsets.UTF_8) ?: ""
    }

    companion object {
        const val PART_TYPE_HEADER = 10
        const val PART_TYPE_BODY = 11
        const val PART_TYPE_SABR_ERROR = 44

        private val GZIP_MAGIC_0: Byte = 0x1f
        private val GZIP_MAGIC_1: Byte = 0x8b.toByte()

        /**
         * `hex(base64-decode(videoId))`, lowercase, per `vu7.h()`:
         * `ByteString.decodeBase64(str).hex()` — an OKIO decoder, so
         * [OkioBase64] semantics apply (whitespace ignored, missing
         * padding tolerated, other junk rejected). K6-5: the previous
         * port used `java.util.Base64`'s MIME decoder here, which is
         * lenient in the wrong places (it silently discards
         * non-alphabet characters Okio would reject).
         */
        fun videoIdToHexId(videoIdBase64: String): String {
            val decoded = OkioBase64.decode(videoIdBase64)
            return decoded.joinToString("") { "%02x".format(it.toInt() and 0xFF) }
        }
    }
}
