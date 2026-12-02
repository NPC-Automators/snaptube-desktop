package com.snaptube.desktop.extractor.sabr

import com.snaptube.desktop.extractor.sabr.wire.FormatId
import com.snaptube.desktop.extractor.sabr.wire.StreamType
import com.snaptube.desktop.model.MediaKind
import com.snaptube.desktop.extractor.YouTubeCodecTable
import java.net.URLDecoder
import java.net.URLEncoder
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.put

/**
 * Wave K4c - the SABR URL descriptor (ports of `o.vi9` and `o.esb`,
 * EXTRACTOR-RE.md sections 7.5 and 8.1).
 *
 * A format whose URL was converted by [SabrFormatStrategy] carries a
 * JSON descriptor in the `__sabr` query parameter of its URL:
 * `serverAbrStreamingUrl&__sabr=<json>`. The original builds that URL
 * with Android's `Uri.Builder.appendQueryParameter`, which
 * percent-encodes the value; [buildSabrUrl] does the same with
 * [URLEncoder] (form encoding - the `+`/space asymmetry is safe here
 * because the JSON produced by [SabrDescriptor.toJson] never contains
 * a space or a `+`), and [SabrUrl] decodes with [URLDecoder], matching
 * Android's `getQueryParameter`. Producer and parser therefore agree,
 * and URLs produced by the original app decode identically for the
 * JSON subset both sides emit.
 */

/**
 * Port of `o.vi9`: the `__sabr` descriptor. Field order in the JSON is
 * the serialisation order of the original (required keys first as
 * written in `vi9.d()`, then the optionals in field order).
 *
 * Parse semantics (`vi9.b`), reproduced exactly:
 * - `itag`, `lastModified`, `playConfig` are required (`getString`);
 *   any JSON failure or a missing required key makes the whole parse
 *   return null.
 * - The other keys use `optString`: a missing key yields `""` for
 *   [videoId], [averageBitrate], [contentLength] and [xtags].
 * - The audio triple ([audioItag], [audioLastModified], [audioXtags])
 *   passes through the empty-to-null normaliser (`vi9.a`): an empty
 *   string (or a missing key) becomes null.
 *
 * Serialise semantics (`vi9.d`): the required keys are put
 * unconditionally; each optional key is put only when non-null.
 */
data class SabrDescriptor(
    val itag: String,
    val lastModified: String,
    val playConfig: String,
    val videoId: String? = null,
    val averageBitrate: String? = null,
    val contentLength: String? = null,
    val xtags: String? = null,
    val audioItag: String? = null,
    val audioLastModified: String? = null,
    val audioXtags: String? = null,
) {
    /** Port of `vi9.d()`: descriptor to its JSON string form. */
    fun toJson(): String {
        val obj = buildJsonObject {
            put("itag", itag)
            put("lastModified", lastModified)
            put("playConfig", playConfig)
            // vi9.c(json, key, value): put only when non-null.
            videoId?.let { put("videoId", it) }
            averageBitrate?.let { put("averageBitrate", it) }
            contentLength?.let { put("contentLength", it) }
            xtags?.let { put("xtags", it) }
            audioItag?.let { put("audioItag", it) }
            audioLastModified?.let { put("audioLastModified", it) }
            audioXtags?.let { put("audioXtags", it) }
        }
        return obj.toString()
    }

    companion object {
        /** Port of `vi9.a`: empty (or null) string normalises to null. */
        private fun emptyToNull(value: String?): String? =
            if (value.isNullOrEmpty()) null else value

        /**
         * Port of `vi9.b(String)`: parse a descriptor JSON string.
         * Returns null on any failure (malformed JSON, a missing
         * required key, or a null input - `JSONObject(null)` throws in
         * the original and is caught the same way).
         */
        fun parse(json: String?): SabrDescriptor? {
            if (json == null) return null
            return try {
                val obj = Json.parseToJsonElement(json).jsonObject
                SabrDescriptor(
                    itag = obj.requiredString("itag") ?: return null,
                    lastModified = obj.requiredString("lastModified") ?: return null,
                    playConfig = obj.requiredString("playConfig") ?: return null,
                    videoId = obj.optString("videoId"),
                    averageBitrate = obj.optString("averageBitrate"),
                    contentLength = obj.optString("contentLength"),
                    xtags = obj.optString("xtags"),
                    audioItag = emptyToNull(obj.optString("audioItag")),
                    audioLastModified = emptyToNull(obj.optString("audioLastModified")),
                    audioXtags = emptyToNull(obj.optString("audioXtags")),
                )
            } catch (e: Exception) {
                null
            }
        }

        /** `JSONObject.getString`: the string value, or null when absent / not a string. */
        private fun JsonObject.requiredString(key: String): String? =
            (this[key] as? JsonPrimitive)?.contentOrNull

        /** `JSONObject.optString`: the string value, or "" when absent. */
        private fun JsonObject.optString(key: String): String =
            (this[key] as? JsonPrimitive)?.contentOrNull ?: ""
    }
}

/**
 * Port of `o.esb`: a parsed SABR format URL. The descriptor is parsed
 * eagerly (the original parses it lazily on first access; the failure
 * mode is identical - see the constructor).
 *
 * @throws IllegalArgumentException with the original's exact message
 *   `parse SabrParams fail, <param>` when the `__sabr` parameter is
 *   missing or its JSON does not parse (`esb.o`).
 */
class SabrUrl(val url: String) {

    /** The raw query parameters of [url], values URL-decoded, in order. */
    private val queryParams: List<Pair<String, String>> = parseQueryParams(url)

    private fun queryParam(name: String): String? =
        queryParams.firstOrNull { it.first == name }?.second

    /** The descriptor (`esb.h()` / the lazy `esb.c` value). */
    val descriptor: SabrDescriptor = SabrDescriptor.parse(queryParam("__sabr"))
        ?: throw IllegalArgumentException("parse SabrParams fail, " + queryParam("__sabr"))

    /** esb.d(): the selected itag. */
    fun itag(): Int = descriptor.itag.toInt()

    /** esb.e(): the selected format's last_modified. */
    fun lastModified(): Long = descriptor.lastModified.toLong()

    /** esb.l(): the ustreamer config handed to the request helper. */
    fun playConfig(): String = descriptor.playConfig

    /** esb.k(): the video id (feeds the PoToken-callback factory in the original). */
    fun videoId(): String? = descriptor.videoId

    /** esb.m(): the selected format's xtags. */
    fun xtags(): String? = descriptor.xtags

    /**
     * esb.c(): the paired (audio) format id from the descriptor's
     * h/i/j triple. Null when the audio itag or last-modified is absent
     * or unparseable; xtags is set only when non-empty, exactly as the
     * original's builder call.
     */
    fun audioFormatId(): FormatId? {
        val audioItag = descriptor.audioItag ?: return null
        val audioLastModified = descriptor.audioLastModified ?: return null
        val itag = audioItag.toIntOrNull() ?: return null
        val lastModified = audioLastModified.toLongOrNull() ?: return null
        val xtags = descriptor.audioXtags?.takeIf { it.isNotEmpty() }
        return FormatId(itag = itag, last_modified = lastModified, xtags = xtags)
    }

    /** esb.g(): the `pot` query parameter (outside `__sabr`) - the initial GVS PO token. */
    fun poToken(): String? = queryParam("pot")

    /**
     * esb.i(): the URL with the `__sabr` and `pot` parameters removed -
     * the SABR base URL handed to the request helper (which appends
     * `&cver=...&rn=...` itself). All other parameters are preserved
     * verbatim (raw, still-encoded segments, original order).
     */
    fun baseUrl(): String {
        val qIndex = url.indexOf('?')
        if (qIndex < 0) return url
        val fragmentIndex = url.indexOf('#', qIndex)
        val queryEnd = if (fragmentIndex >= 0) fragmentIndex else url.length
        val kept = url.substring(qIndex + 1, queryEnd)
            .split('&')
            .filter { segment ->
                if (segment.isEmpty()) return@filter false
                val key = urlDecode(segment.substringBefore('='))
                key != "__sabr" && key != "pot"
            }
        val head = url.substring(0, qIndex)
        val tail = if (fragmentIndex >= 0) url.substring(fragmentIndex) else ""
        return if (kept.isEmpty()) head + tail else head + "?" + kept.joinToString("&") + tail
    }

    /**
     * esb.j(): the stream types of this URL's selected format -
     * [StreamType.AUDIO] alone for an audio format, else
     * [StreamType.VIDEO, StreamType.AUDIO]. The original decides via
     * `YoutubeCodec.queryCodec(itag).isAudio()`; the desktop equivalent
     * is the codec table's kind. An unknown itag is treated as
     * non-audio, mirroring the original's null-codec branch.
     */
    fun streamTypes(): List<StreamType> = streamTypes(isAudio())

    /** The [streamTypes] decision with the audio test supplied by the caller. */
    fun streamTypes(isAudio: Boolean): List<StreamType> =
        if (isAudio) listOf(StreamType.AUDIO) else listOf(StreamType.VIDEO, StreamType.AUDIO)

    private fun isAudio(): Boolean =
        descriptor.itag.toIntOrNull()
            ?.let { YouTubeCodecTable.forItag(it)?.kind == MediaKind.AUDIO } ?: false

    companion object {
        /**
         * Build a SABR URL the way `SabrFormatStrategy.b()` does:
         * `Uri.parse(serverAbrStreamingUrl).buildUpon()
         * .appendQueryParameter("__sabr", descriptorJson)` - i.e. the
         * parameter is appended with `&` when the base already carries
         * a query string (in practice it always does), and the JSON
         * value is percent-encoded.
         */
        fun buildSabrUrl(serverAbrStreamingUrl: String, descriptor: SabrDescriptor): String {
            val separator = if (serverAbrStreamingUrl.contains('?')) "&" else "?"
            return serverAbrStreamingUrl + separator + "__sabr=" +
                URLEncoder.encode(descriptor.toJson(), "UTF-8")
        }

        /** Whether [url] is a SABR URL (carries a `__sabr` parameter). */
        fun isSabrUrl(url: String?): Boolean = url != null && url.contains("__sabr=")

        private fun parseQueryParams(url: String): List<Pair<String, String>> {
            val qIndex = url.indexOf('?')
            if (qIndex < 0) return emptyList()
            val fragmentIndex = url.indexOf('#', qIndex)
            val queryEnd = if (fragmentIndex >= 0) fragmentIndex else url.length
            if (queryEnd <= qIndex + 1) return emptyList()
            return url.substring(qIndex + 1, queryEnd).split('&')
                .filter { it.isNotEmpty() }
                .map { segment ->
                    val eq = segment.indexOf('=')
                    if (eq < 0) {
                        urlDecode(segment) to ""
                    } else {
                        urlDecode(segment.substring(0, eq)) to urlDecode(segment.substring(eq + 1))
                    }
                }
        }

        private fun urlDecode(value: String): String =
            runCatching { URLDecoder.decode(value, "UTF-8") }.getOrDefault(value)
    }
}
