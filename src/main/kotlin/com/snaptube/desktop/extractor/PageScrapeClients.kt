package com.snaptube.desktop.extractor

import com.snaptube.desktop.model.ExtractedMediaInfo
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject

/**
 * K5-D — the page-scrape pseudo-clients and the YOUTUBEAPI path of
 * EXTRACTOR-RE.md §2.2, as standalone components. Wired into
 * [YouTubeExtractor]'s sweep: a host supplies these components to the
 * extractor, which routes the pseudo-client configs to them (K6 sweep
 * fix: a supplied component's failure is recorded as that failure by
 * the sweep, not re-labelled "unavailable").
 *
 * Original dispatch (`Youtube.d0()`, §2.2): `YOUTUBEWEB_HTML_MOBILE` →
 * `parseByMobilePage`, `YOUTUBEWEB_HTML_PC` → `parseByPcPage`, all
 * other configs → `parseByPlayerApi`. Both page-scrape clients GET a
 * watch page and extract the embedded player response JSON with the
 * original's assignment patterns, then hand it to the player-response
 * parser — here, the desktop's [YouTubeStreamingParser.parsePlayerResponse].
 *
 * HTTP is an injected suspend fetcher so tests (and the coordinator's
 * chosen HTTP stack) supply transport: `(url, headers) -> pageHtml`.
 */
fun interface PageScrapeFetcher {
    suspend fun fetch(url: String, headers: Map<String, String>): String
}

class PageScrapeClients(
    private val fetcher: PageScrapeFetcher,
    private val parser: YouTubeStreamingParser = YouTubeStreamingParser()
) {
    private val json = Json { ignoreUnknownKeys = true; isLenient = true }

    /**
     * `parseByMobilePage` (§2.2): GET the `m.youtube.com` watch page
     * with the iPad UA (the MWEB client UA from §2.1), patterns
     * `ytInitialPlayerConfig\s*=\s*(\{.+?\});` /
     * `ytInitialPlayerResponse\s*=\s*(\{.+?\});`.
     */
    suspend fun parseByMobilePage(videoId: String): ExtractedMediaInfo {
        val pageUrl = "https://m.youtube.com/watch?v=$videoId"
        val ua = YouTubeClientConfig.YOUTUBEWEB_HTML_MOBILE.userAgent
            ?: YouTubeClientConfig.MWEB.userAgent
            ?: ""
        val html = fetcher.fetch(pageUrl, mapOf("User-Agent" to ua))
        val response = extractEmbeddedPlayerResponse(html)
            ?: throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_DOWNLOAD_HTML,
                "no embedded player response in mobile watch page for $videoId",
                null
            )
        return parser.parsePlayerResponse(
            response, pageUrl, YouTubeClientConfig.YOUTUBEWEB_HTML_MOBILE
        )
    }

    /**
     * `parseByPcPage` (§2.2): GET
     * `https://www.youtube.com/watch?v=<id>&has_verified=1&bpctr=9999999999`
     * with a Chrome/127 macOS UA, patterns
     * `ytplayer\.config\s*=\s*(\{.+?\});` / `ytInitialPlayerResponse…`.
     *
     * Structural: §2.2 describes the UA only as "Chrome/127 macOS", so
     * [PC_PAGE_USER_AGENT] is the standard Chrome/127 macOS string,
     * not a verbatim quote.
     */
    suspend fun parseByPcPage(videoId: String): ExtractedMediaInfo {
        val pageUrl = "https://www.youtube.com/watch?v=$videoId&has_verified=1&bpctr=9999999999"
        val html = fetcher.fetch(pageUrl, mapOf("User-Agent" to PC_PAGE_USER_AGENT))
        val response = extractEmbeddedPlayerResponse(html)
            ?: throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_DOWNLOAD_HTML,
                "no embedded player response in PC watch page for $videoId",
                null
            )
        return parser.parsePlayerResponse(
            response, "https://www.youtube.com/watch?v=$videoId",
            YouTubeClientConfig.YOUTUBEWEB_HTML_PC
        )
    }

    /**
     * Extract the embedded player-response JSON from a watch page.
     * Tries, in the originals' pattern order, `ytInitialPlayerConfig`,
     * `ytplayer.config` and `ytInitialPlayerResponse` assignments,
     * brace-balancing from the opening `{` (string/escape aware, so a
     * `};` inside a string cannot truncate it — the originals' regexes
     * are non-greedy to the first `};`, which the brace balance
     * supersedes safely). A config object is unwrapped: its
     * `player_response` member (object, or JSON string) is the player
     * response. Returns null when no assignment yields a JSON object
     * carrying `videoDetails` or `streamingData`.
     */
    fun extractEmbeddedPlayerResponse(html: String): JsonObject? {
        for (marker in ASSIGNMENT_MARKERS) {
            var searchFrom = 0
            while (true) {
                val idx = html.indexOf(marker, searchFrom)
                if (idx < 0) break
                val braceStart = html.indexOf('{', idx + marker.length)
                if (braceStart < 0) break
                val balanced = balancedJsonObject(html, braceStart) ?: break
                val parsed = runCatching { json.parseToJsonElement(balanced).jsonObject }.getOrNull()
                if (parsed != null) {
                    unwrapPlayerResponse(parsed)?.let { return it }
                }
                searchFrom = braceStart + balanced.length
            }
        }
        return null
    }

    private fun unwrapPlayerResponse(obj: JsonObject): JsonObject? {
        if (obj.containsKey("videoDetails") || obj.containsKey("streamingData")) return obj
        val nested = obj["player_response"] ?: obj["playerResponse"] ?: return null
        return when (nested) {
            is JsonObject -> unwrapPlayerResponse(nested)
            is kotlinx.serialization.json.JsonPrimitive -> runCatching {
                json.parseToJsonElement(nested.content).jsonObject
            }.getOrNull()?.let { unwrapPlayerResponse(it) }
            else -> null
        }
    }

    /** The balanced `{…}` starting at [start] (which must be `{`), or null if unbalanced. */
    internal fun balancedJsonObject(text: String, start: Int): String? {
        if (start !in text.indices || text[start] != '{') return null
        var depth = 0
        var inString = false
        var escaped = false
        for (i in start until text.length) {
            val c = text[i]
            if (inString) {
                when {
                    escaped -> escaped = false
                    c == '\\' -> escaped = true
                    c == '"' -> inString = false
                }
                continue
            }
            when (c) {
                '"' -> inString = true
                '{' -> depth++
                '}' -> {
                    depth--
                    if (depth == 0) return text.substring(start, i + 1)
                }
            }
        }
        return null
    }

    companion object {
        /** Structural Chrome/127 macOS UA for `parseByPcPage` (see its KDoc). */
        const val PC_PAGE_USER_AGENT =
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 " +
                "(KHTML, like Gecko) Chrome/127.0.0.0 Safari/537.36"

        private val ASSIGNMENT_MARKERS = listOf(
            "ytInitialPlayerConfig", "ytplayer.config", "ytInitialPlayerResponse"
        )
    }
}

/**
 * The `YOUTUBEAPI` client path (§2.1/§2.2): not an InnerTube call —
 * the official-API path (`Youtube.c0()` → `e5d.e(...)`), gated by
 * `mi8.b(context)`; when the gate is off the original throws
 * `IgnoreException("YoutubeApi is disabled")`.
 *
 * Desktop seam: [enabled] carries the gate, and [apiFetcher] is the
 * injected official-API call returning a player-response-shaped
 * [JsonObject]. Since Wave K8.1-G8 the shipped construction supplies
 * a REAL Ktor fetcher (`YtDlpService.youTubeApiFetcher` — the same
 * HTTP stack as [PageScrapeClients]); there is still no API key, by
 * design (the client table has none, §2.1). The disabled case throws
 * [ExtractionException] with [ExtractError.NOT_SUPPORTED] because
 * the desktop has no `IgnoreException` type; the message is the
 * original's verbatim.
 */
class YouTubeApiClient(
    private val enabled: Boolean,
    private val apiFetcher: suspend (videoId: String) -> JsonObject?,
    private val parser: YouTubeStreamingParser = YouTubeStreamingParser()
) {
    suspend fun extract(videoId: String, pageUrl: String): ExtractedMediaInfo {
        if (!enabled) {
            throw ExtractionException(
                ExtractError.NOT_SUPPORTED,
                ExtractionException.ERR_UNSUPPORTED_OPERATION,
                "YoutubeApi is disabled",
                null
            )
        }
        val response = apiFetcher(videoId)
            ?: throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_NETWORK,
                "YOUTUBEAPI returned no player response for $videoId",
                null
            )
        return parser.parsePlayerResponse(response, pageUrl, YouTubeClientConfig.YOUTUBEAPI)
    }
}
