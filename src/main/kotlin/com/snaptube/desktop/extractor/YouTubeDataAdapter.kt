package com.snaptube.desktop.extractor

import com.snaptube.desktop.model.MediaItem
import io.ktor.client.HttpClient
import io.ktor.client.request.get
import io.ktor.client.request.header
import io.ktor.client.request.post
import io.ktor.client.request.setBody
import io.ktor.client.statement.bodyAsText
import io.ktor.http.ContentType
import io.ktor.http.contentType
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put

/**
 * Client settings scraped live from the YouTube web page — EXTRACTOR-RE.md
 * §3.1 (`dataadapter/youtube/ClientSettings.java` + `SessionStore`). The
 * dataadapter layer has no constants table: values come from the page's
 * ytcfg, with only [DEF_CLIENT_VERSION] hard-coded as a fallback.
 */
data class ScrapedClientSettings(
    val clientName: String,
    val clientVersion: String,
    val innertubeApiKey: String,
    val visitorData: String,
    val gl: String,
    val hl: String
) {
    companion object {
        /** `Constants.DEF_CLIENT_VERSION` (§3.1). */
        const val DEF_CLIENT_VERSION = "2.20240919.01.00"

        /** `UserAgents.DESKTOP` (§3.1). */
        const val DESKTOP_USER_AGENT =
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 " +
                "(KHTML, like Gecko) Chrome/154.0.0.0 Safari/537.36"
    }
}

/**
 * dataadapter-style YouTube client (§3.1): browse / search / next over
 * InnerTube with an API key and client settings scraped from the web page.
 * This is the app's UI data layer, NOT the downloader — stream extraction
 * lives in [YouTubeExtractor].
 */
class YouTubeDataAdapterClient(
    private val httpClient: HttpClient
) {
    private val json = Json { ignoreUnknownKeys = true; isLenient = true }

    @Volatile
    private var cachedSettings: ScrapedClientSettings? = null

    /** GET https://www.youtube.com with the desktop UA and regex-extract the client settings (§3.1). */
    suspend fun scrapeClientSettings(): ScrapedClientSettings {
        cachedSettings?.let { return it }
        val html = httpClient.get("https://www.youtube.com") {
            header("User-Agent", ScrapedClientSettings.DESKTOP_USER_AGENT)
        }.bodyAsText()
        val settings = parseClientSettings(html)
        cachedSettings = settings
        return settings
    }

    internal fun parseClientSettings(html: String): ScrapedClientSettings {
        fun strField(vararg patterns: String): String? {
            for (p in patterns) {
                Regex(p).find(html)?.groupValues?.get(1)?.let { return it }
            }
            return null
        }
        val apiKey = strField(""""INNERTUBE_API_KEY"\s*:\s*"([^"]+)"""") ?: ""
        // INNERTUBE_CONTEXT_CLIENT_NAME in ytcfg is numeric; the context's
        // clientName string ("WEB") is what browse/search/next bodies need.
        val clientName = strField(
            """"INNERTUBE_CONTEXT"\s*:\s*\{[^}]*?"clientName"\s*:\s*"([^"]+)"""",
            """"clientName"\s*:\s*"([^"]+)""""
        ) ?: "WEB"
        val clientVersion = strField(
            """"INNERTUBE_CONTEXT_CLIENT_VERSION"\s*:\s*"([^"]+)"""",
            """"clientVersion"\s*:\s*"([^"]+)""""
        ) ?: ScrapedClientSettings.DEF_CLIENT_VERSION
        val visitorData = strField(
            """"VISITOR_DATA"\s*:\s*"([^"]+)"""",
            """"visitorData"\s*:\s*"([^"]+)""""
        ) ?: ""
        val gl = strField(""""GL"\s*:\s*"([^"]+)"""", """"gl"\s*:\s*"([^"]+)"""") ?: ""
        val hl = strField(""""HL"\s*:\s*"([^"]+)"""", """"hl"\s*:\s*"([^"]+)"""") ?: ""
        return ScrapedClientSettings(
            clientName = clientName,
            clientVersion = clientVersion,
            innertubeApiKey = apiKey,
            visitorData = visitorData,
            gl = gl,
            hl = hl
        )
    }

    /**
     * POST /youtubei/v1/browse (§3.1: `BaseDataAdapter.getUrl` =
     * `https://www.youtube.com/youtubei/v1/browse?key=<apiKey>&prettyPrint=false`,
     * body = context + browseId/params/continuation).
     */
    suspend fun browse(
        browseId: String,
        params: String? = null,
        continuation: String? = null
    ): JsonObject {
        val settings = scrapeClientSettings()
        val body = buildJsonObject {
            put("context", buildContext(settings))
            put("browseId", browseId)
            if (params != null) put("params", params)
            if (continuation != null) put("continuation", continuation)
        }
        return postInnertube("browse", settings, body)
    }

    /** POST /youtubei/v1/search with the query, parsed via [parseSearchResults]. */
    suspend fun search(
        query: String,
        continuation: String? = null
    ): List<MediaItem> {
        val settings = scrapeClientSettings()
        val body = buildJsonObject {
            put("context", buildContext(settings))
            put("query", query)
            if (continuation != null) put("continuation", continuation)
        }
        val response = postInnertube("search", settings, body)
        return parseSearchResults(response)
    }

    /** POST /youtubei/v1/next (`Constants.YTB_WATCH_RECOMMEND`, §3.1). */
    suspend fun next(
        videoId: String,
        playlistId: String? = null,
        continuation: String? = null
    ): JsonObject {
        val settings = scrapeClientSettings()
        val body = buildJsonObject {
            put("context", buildContext(settings))
            put("videoId", videoId)
            if (playlistId != null) put("playlistId", playlistId)
            if (continuation != null) put("continuation", continuation)
        }
        return postInnertube("next", settings, body)
    }

    private fun buildContext(settings: ScrapedClientSettings): JsonObject = buildJsonObject {
        put("client", buildJsonObject {
            put("clientName", settings.clientName)
            put("clientVersion", settings.clientVersion)
            if (settings.hl.isNotEmpty()) put("hl", settings.hl)
            if (settings.gl.isNotEmpty()) put("gl", settings.gl)
        })
    }

    private suspend fun postInnertube(
        path: String,
        settings: ScrapedClientSettings,
        body: JsonObject
    ): JsonObject {
        val url = "https://www.youtube.com/youtubei/v1/$path?key=${settings.innertubeApiKey}&prettyPrint=false"
        val text = httpClient.post(url) {
            header("User-Agent", ScrapedClientSettings.DESKTOP_USER_AGENT)
            header("X-Youtube-Client-Name", "1")
            header("X-Youtube-Client-Version", settings.clientVersion)
            if (settings.visitorData.isNotEmpty()) header("X-Goog-Visitor-Id", settings.visitorData)
            contentType(ContentType.Application.Json)
            setBody(body.toString())
        }.bodyAsText()
        return runCatching { json.parseToJsonElement(text).jsonObject }
            .getOrElse { buildJsonObject { } }
    }

    // ------------------------------------------------------------------
    // Search-result parsing: recursive renderer walk (§3.1 two-stage parse)
    // ------------------------------------------------------------------

    /**
     * Recursively walks an InnerTube search response collecting
     * `videoRenderer` / `compactVideoRenderer` / `reelItemRenderer` nodes
     * into [MediaItem]s. Pure function of the response JSON — no network.
     */
    fun parseSearchResults(response: JsonObject): List<MediaItem> {
        val out = mutableListOf<MediaItem>()
        walkForRenderers(response, out)
        return out.distinctBy { it.id }
    }

    private fun walkForRenderers(element: JsonElement, out: MutableList<MediaItem>) {
        when (element) {
            is JsonObject -> {
                val renderer = (element["videoRenderer"] as? JsonObject)
                    ?: (element["compactVideoRenderer"] as? JsonObject)
                    ?: (element["reelItemRenderer"] as? JsonObject)
                if (renderer != null) {
                    parseVideoRenderer(renderer)?.let { out.add(it) }
                    return // renderers do not nest other renderers
                }
                element.values.forEach { walkForRenderers(it, out) }
            }
            is JsonArray -> element.forEach { walkForRenderers(it, out) }
            else -> Unit
        }
    }

    private fun parseVideoRenderer(renderer: JsonObject): MediaItem? {
        val id = renderer.dstr("videoId") ?: return null
        // videoRenderer/compactVideoRenderer use `title`; reelItemRenderer uses `headline`.
        val title = rendererText(renderer["title"] as? JsonObject)
            ?: rendererText(renderer["headline"] as? JsonObject)
            ?: "Untitled"
        val thumbs = ((renderer["thumbnail"] as? JsonObject)?.get("thumbnails") as? JsonArray)
        val thumb = (thumbs?.lastOrNull() as? JsonObject)?.dstr("url")
            ?: "https://i.ytimg.com/vi/$id/hqdefault.jpg"
        val channelObj = (renderer["ownerText"] as? JsonObject)
            ?: (renderer["longBylineText"] as? JsonObject)
            ?: (renderer["shortBylineText"] as? JsonObject)
        val channelName = rendererText(channelObj) ?: ""
        val channelUrl = channelBrowseUrl(channelObj)
        val durationSec = parseDurationText(
            (renderer["lengthText"] as? JsonObject)?.dstr("simpleText")
        )
        val viewCount = parseViewCount(
            (renderer["viewCountText"] as? JsonObject)?.dstr("simpleText")
                ?: rendererText(renderer["viewCountText"] as? JsonObject)
        )
        return MediaItem(
            id = id,
            title = title,
            url = "https://www.youtube.com/watch?v=$id",
            thumbnailUrl = thumb,
            channelName = channelName,
            channelUrl = channelUrl,
            durationSec = durationSec,
            viewCount = viewCount,
            sourceSite = "YouTube"
        )
    }

    /** Text of a `{runs:[{text}]}` or `{simpleText}` node, runs concatenated. */
    private fun rendererText(node: JsonObject?): String? {
        if (node == null) return null
        node.dstr("simpleText")?.let { return it }
        val runs = node["runs"] as? JsonArray ?: return null
        val text = runs.mapNotNull { (it as? JsonObject)?.dstr("text") }.joinToString("")
        return text.ifEmpty { null }
    }

    private fun channelBrowseUrl(byline: JsonObject?): String {
        val runs = byline?.get("runs") as? JsonArray ?: return ""
        val first = runs.firstOrNull() as? JsonObject ?: return ""
        val browse = ((first["navigationEndpoint"] as? JsonObject)
            ?.get("browseEndpoint") as? JsonObject) ?: return ""
        val browseId = browse.dstr("browseId") ?: return ""
        return "https://www.youtube.com/channel/$browseId"
    }

    /** "12:34" / "1:02:03" -> seconds; empty/garbled -> 0. */
    private fun parseDurationText(text: String?): Long {
        if (text.isNullOrBlank()) return 0L
        val parts = text.trim().split(':').map { it.trim().toLongOrNull() ?: return 0L }
        return parts.fold(0L) { acc, p -> acc * 60L + p }
    }

    /** "1,234 views" / "1.2M views" / "No views" -> count (approximate for K/M/B suffixes). */
    private fun parseViewCount(text: String?): Long {
        if (text.isNullOrBlank()) return 0L
        val token = text.trim().split(' ').firstOrNull() ?: return 0L
        val clean = token.replace(",", "")
        val multiplier = when {
            clean.endsWith("K", ignoreCase = true) -> 1_000.0
            clean.endsWith("M", ignoreCase = true) -> 1_000_000.0
            clean.endsWith("B", ignoreCase = true) -> 1_000_000_000.0
            else -> 1.0
        }
        val number = clean.trimEnd('K', 'k', 'M', 'm', 'B', 'b').toDoubleOrNull() ?: return 0L
        return (number * multiplier).toLong()
    }

    private fun JsonObject.dstr(key: String): String? =
        runCatching { this[key]?.jsonPrimitive?.contentOrNull }.getOrNull()
}
