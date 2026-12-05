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
import kotlinx.coroutines.CancellationException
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
/** `ClientSettings.Type` (§3.1); `*_NULL` types mean "no client settings". */
enum class ClientSettingsType {
    MOBILE, DESKTOP, MOBILE_NULL, DESKTOP_NULL, DESKTOP_MUSIC, CHART;

    /** `Type.getClientWebUrl()` (§3.1). */
    fun clientWebUrl(): String = when (this) {
        DESKTOP_MUSIC -> "https://music.youtube.com/"
        CHART -> "https://charts.youtube.com"
        else -> "https://www.youtube.com"
    }
}

data class ScrapedClientSettings(
    val clientName: String,
    val clientVersion: String,
    val innertubeApiKey: String,
    val visitorData: String,
    val gl: String,
    val hl: String,
    // Remaining scraped fields of `ClientSettings.java` (§3.1), added in
    // K5-D. All default to "" so existing call sites stay source-compatible.
    val identityToken: String = "",
    val variantsChecksum: String = "",
    val pageCl: String = "",
    val pageLabel: String = "",
    val xsrfToken: String = "",
    val csn: String = "",
    val requestLanguage: String = "",
    val innerTubeContextHl: String = "",
    val requestDomain: String = "",
    val type: ClientSettingsType = ClientSettingsType.DESKTOP
) {
    /**
     * `ClientSettings.inject(builder)` / `Headers.java` (§3.1): the headers
     * these settings emit. Empty values are omitted (structural: the
     * original writes through its header builder; which empty values it
     * drops is not stated in §3.1).
     */
    fun headers(): Map<String, String> = buildMap {
        if (clientName.isNotEmpty()) put("x-youtube-client-name", clientName)
        if (clientVersion.isNotEmpty()) put("x-youtube-client-version", clientVersion)
        if (pageCl.isNotEmpty()) put("x-youtube-page-cl", pageCl)
        if (pageLabel.isNotEmpty()) put("x-youtube-page-label", pageLabel)
        if (variantsChecksum.isNotEmpty()) put("x-youtube-variants-checksum", variantsChecksum)
        if (innerTubeContextHl.isNotEmpty()) put("accept-language", innerTubeContextHl)
        if (visitorData.isNotEmpty()) put("x-goog-visitor-id", visitorData)
        if (identityToken.isNotEmpty()) put("x-youtube-identity-token", identityToken)
    }

    companion object {
        /** `Constants.DEF_CLIENT_VERSION` (§3.1). */
        const val DEF_CLIENT_VERSION = "2.20240919.01.00"

        /** `UserAgents.DESKTOP` (§3.1). */
        const val DESKTOP_USER_AGENT =
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 " +
                "(KHTML, like Gecko) Chrome/154.0.0.0 Safari/537.36"

        /** `UserAgents.IPHONE` (§3.1). */
        const val IPHONE_USER_AGENT =
            "Mozilla/5.0 (iPhone; CPU iPhone OS 11_0 like Mac OS X) " +
                "AppleWebKit/604.1.38 (KHTML, like Gecko) Version/11.0 Mobile/15A372 Safari/604.1"

        /** `UserAgents.MAC` (§3.1). */
        const val MAC_USER_AGENT =
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_6_1) " +
                "AppleWebKit/531.34 (KHTML, like Gecko) Chrome/82.8.3872.136 Safari/540.35,gzip(gfe)"
    }
}

/**
 * dataadapter-style YouTube client (§3.1): browse / search / next over
 * InnerTube with an API key and client settings scraped from the web page.
 * This is the app's UI data layer, NOT the downloader — stream extraction
 * lives in [YouTubeExtractor].
 */
class YouTubeDataAdapterClient(
    private val httpClient: HttpClient,
    /**
     * K6-4 wiring (§3.1): the 20 MiB response cache. In the original this
     * is the OkHttp disk cache built by `YouTubePlugin.create`
     * (`CACHE_SIZE = 20971520`) and consulted by the transport before any
     * network call; [BoundedAdapterCache] is the desktop seam for it and
     * [postInnertube] consults/populates it in that position.
     */
    private val responseCache: BoundedAdapterCache = BoundedAdapterCache(),
    /**
     * K6-4 wiring (§3.1): force-restrict is compile-time on in the
     * original (`IS_FORCE_RESTRICT_ENABLE = true`) and enforced by
     * `ForceRestrictModeInterceptor`, added in the proxy factory ahead of
     * every adapter request; [postInnertube] runs every InnerTube URL
     * through it.
     */
    private val forceRestrictInterceptor: ForceRestrictInterceptor =
        ForceRestrictInterceptor(ForceRestrictInterceptor.IS_FORCE_RESTRICT_ENABLE),
    /**
     * K6-4 wiring (§3.1): the API-adapter leg of
     * `YouTubeDataAdapterProxy.invoke()`. The original's API adapter is
     * the protobuf browse client (`BaseYouTubeApiDataAdapter` /
     * `BrowseResponseV2`), which has NOT been ported to desktop, so the
     * default is null: [WebApiFallbackSelector] still decides on every
     * web failure, but with no API leg supplied a `FALL_BACK_TO_API`
     * decision rethrows the web error instead of inventing a call.
     * A host that ports/supplies the API adapter passes it here.
     */
    private val apiFallback: (suspend (
        path: String,
        settings: ScrapedClientSettings,
        body: JsonObject
    ) -> JsonObject)? = null,
    /**
     * K6-4 wiring (§3.1): cookies the proxy's login check reads.
     * `SessionStore.isYoutubeLogin()` is cookie-derived
     * ([PrefCookieSanitizer.isYoutubeLogin] over the WebView cookie
     * store); the desktop client owns no cookie store, so the host
     * supplies the current cookies here (default: none = logged out).
     */
    private val loginCookies: () -> Map<String, String> = { emptyMap() },
    /**
     * K6-4 wiring (§3.1): the proxy's forbidden-country check
     * (`YouTubeDataAdapterProxy.invoke()` / `interceptForbiddenCountry`).
     * Desktop has no country probe, so the default is "not failed"; a
     * host with one supplies it here.
     */
    private val countryCheckFailed: () -> Boolean = { false }
) {
    private val json = Json { ignoreUnknownKeys = true; isLenient = true }

    /** Per-type settings cache (`SessionStore` caches one per type, §3.1). */
    private val cachedSettingsByType = java.util.concurrent.ConcurrentHashMap<
        ClientSettingsType, ScrapedClientSettings>()

    /**
     * The engine the proxy dispatch selected for the most recent
     * [postInnertube] call (K7-B9, [DataEngineDispatch]).
     */
    @Volatile
    var lastServedEngine: DataEngineKind? = null
        private set

    /** GET https://www.youtube.com with the desktop UA and regex-extract the client settings (§3.1). */
    suspend fun scrapeClientSettings(): ScrapedClientSettings =
        scrapeClientSettings(ClientSettingsType.DESKTOP)

    /**
     * K8.3-G5: `SessionStore.updateClientSettings(client, type)` per
     * engine type (§3.1): GETs `type.getClientWebUrl()` with the
     * type's UA — `UserAgents.IPHONE` for the mobile types,
     * `UserAgents.DESKTOP` otherwise (the recovered SessionStore
     * rule) — and caches one settings object per type. The returned
     * settings carry [type], which is what [DataEngineDispatch]
     * dispatches on.
     */
    suspend fun scrapeClientSettings(type: ClientSettingsType): ScrapedClientSettings {
        cachedSettingsByType[type]?.let { return it }
        val html = httpClient.get(type.clientWebUrl()) {
            header("User-Agent", DataEngineDispatch.userAgentFor(type))
        }.bodyAsText()
        val settings = parseClientSettings(html).copy(type = type)
        cachedSettingsByType[type] = settings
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
        // Remaining §3.1 scrape keys (K5-D): ID_TOKEN, VARIANTS_CHECKSUM,
        // PAGE_CL, PAGE_BUILD_LABEL, XSRF_TOKEN, csn, REQUEST_LANGUAGE,
        // INNERTUBE_CONTEXT_HL, REQUEST_DOMAIN.
        val identityToken = strField(
            """"ID_TOKEN"\s*:\s*"([^"]+)"""", """"identityToken"\s*:\s*"([^"]+)""""
        ) ?: ""
        val variantsChecksum = strField(
            """"VARIANTS_CHECKSUM"\s*:\s*"([^"]+)"""", """"variantsChecksum"\s*:\s*"([^"]+)""""
        ) ?: ""
        val pageCl = strField(
            """"PAGE_CL"\s*:\s*"?([^",}]+)"?""", """"pageCl"\s*:\s*"?([^",}]+)"?"""
        ) ?: ""
        val pageLabel = strField(
            """"PAGE_BUILD_LABEL"\s*:\s*"([^"]+)"""", """"pageLabel"\s*:\s*"([^"]+)""""
        ) ?: ""
        val xsrfToken = strField(
            """"XSRF_TOKEN"\s*:\s*"([^"]+)"""", """"xsrfToken"\s*:\s*"([^"]+)""""
        ) ?: ""
        val csn = strField(""""csn"\s*:\s*"([^"]+)"""") ?: ""
        val requestLanguage = strField(
            """"REQUEST_LANGUAGE"\s*:\s*"([^"]+)"""", """"requestLanguage"\s*:\s*"([^"]+)""""
        ) ?: ""
        val innerTubeContextHl = strField(
            """"INNERTUBE_CONTEXT_HL"\s*:\s*"([^"]+)"""", """"innerTubeContextHl"\s*:\s*"([^"]+)""""
        ) ?: ""
        val requestDomain = strField(
            """"REQUEST_DOMAIN"\s*:\s*"([^"]+)"""", """"requestDomain"\s*:\s*"([^"]+)""""
        ) ?: ""
        return ScrapedClientSettings(
            clientName = clientName,
            clientVersion = clientVersion,
            innertubeApiKey = apiKey,
            visitorData = visitorData,
            gl = gl,
            hl = hl,
            identityToken = identityToken,
            variantsChecksum = variantsChecksum,
            pageCl = pageCl,
            pageLabel = pageLabel,
            xsrfToken = xsrfToken,
            csn = csn,
            requestLanguage = requestLanguage,
            innerTubeContextHl = innerTubeContextHl,
            requestDomain = requestDomain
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
        return browseWithSettings(settings, browseId, params, continuation)
    }

    /**
     * K8.3-G5: browse with caller-supplied (already scraped) settings —
     * the entry the non-web engines use; the request shape comes from
     * [DataEngineDispatch.planFor] inside [postInnertube].
     */
    suspend fun browseWithSettings(
        settings: ScrapedClientSettings,
        browseId: String,
        params: String? = null,
        continuation: String? = null
    ): JsonObject {
        val body = buildJsonObject {
            put("context", buildContext(settings))
            put("browseId", browseId)
            if (params != null) put("params", params)
            if (continuation != null) put("continuation", continuation)
        }
        return postInnertube("browse", settings, body)
    }

    /**
     * K8.3-G5 CHART engine (§3.1): charts top videos via the Chart
     * engine's own endpoint (`ApiEndPoints.getChartBrowseApi()` =
     * `https://charts.youtube.com/youtubei/v1/browse?alt=json`) with
     * the recovered charts browseId
     * `BROWSE_ID_MUSIC_ANALYTICS_CHARTS_HOME`.
     */
    suspend fun getChartTopVideos(): JsonObject {
        val settings = scrapeClientSettings(ClientSettingsType.CHART)
        return browseWithSettings(settings, BROWSE_ID_MUSIC_ANALYTICS_CHARTS_HOME)
    }

    /**
     * K8.3-G5 DESKTOP_MUSIC engine (§3.1): a Music browse through the
     * music engine's own endpoint (`Constants.YTB_MUSIC_BROWSE` =
     * `https://music.youtube.com/youtubei/v1/browse`).
     */
    suspend fun browseMusic(browseId: String, params: String? = null): JsonObject {
        val settings = scrapeClientSettings(ClientSettingsType.DESKTOP_MUSIC)
        return browseWithSettings(settings, browseId, params)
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

    /**
     * The web adapter's InnerTube POST, wired in the original's call
     * order (§3.1, K6-4):
     *
     * 1. `YouTubeDataAdapterProxy.invoke()` country short-circuit —
     *    a failed country check on an `AdapterResult`-returning method
     *    returns an empty result without calling the web adapter.
     * 2. `BaseDataAdapter.getUrl` builds the URL, then the proxy
     *    factory's [ForceRestrictInterceptor] rewrites it
     *    (`force_restrict_mode=1`, compile-time on).
     * 3. The plugin's 20 MiB cache ([responseCache]) is consulted before
     *    the network call, keyed by the force-restricted URL + body
     *    (the original's carrier is the OkHttp cache in the transport;
     *    a hit here is returned without a second fetch).
     * 4. The POST carries the ported header logic —
     *    [ScrapedClientSettings.headers] (`ClientSettings.inject` /
     *    `Headers.java`) — not ad-hoc headers.
     * 5. A successful response populates the cache.
     * 6. On any throwable from the web call, [WebApiFallbackSelector]
     *    (the proxy's selection logic) decides: fall back to the API
     *    adapter ([apiFallback]) only when the error is not an
     *    interrupt and the session is not logged in
     *    ([PrefCookieSanitizer.isYoutubeLogin] over [loginCookies]);
     *    otherwise the web error is rethrown.
     */
    private suspend fun postInnertube(
        path: String,
        settings: ScrapedClientSettings,
        body: JsonObject
    ): JsonObject {
        // (0) Engine dispatch (K7-B9): the proxy selects the serving
        // engine from the request's pinned client-settings type, in
        // the original's proxy position (in front of the engines).
        lastServedEngine = DataEngineDispatch.engineFor(settings)
        // (1) Proxy country short-circuit (§3.1).
        if (WebApiFallbackSelector.decide(
                countryCheckFailed = countryCheckFailed(),
                returnsAdapterResult = true,
                webFailed = false,
                webErrorIsInterrupt = false,
                isLoggedIn = false
            ) == DataAdapterFallbackDecision.SHORT_CIRCUIT_EMPTY
        ) {
            return buildJsonObject { }
        }
        // (2) URL + ForceRestrict (§3.1). K8.3-G5: the URL/UA are the
        // serving ENGINE's recovered shape (DataEngineDispatch.planFor),
        // not a single hard-coded web shape: CHART browse goes to the
        // charts endpoint with alt=json, DESKTOP_MUSIC browse to the
        // music endpoint, mobile types carry the IPHONE UA; the
        // force-restrict interceptor still rewrites every InnerTube
        // URL, as in the proxy factory.
        val plan = DataEngineDispatch.planFor(settings, path)
        val url = forceRestrictInterceptor.apply(plan.url)
        val bodyText = body.toString()
        // (3) Cache consult (§3.1).
        val cacheKey = "$url\n$bodyText"
        responseCache.get(cacheKey)?.let { cached ->
            return runCatching { json.parseToJsonElement(cached).jsonObject }
                .getOrElse { buildJsonObject { } }
        }
        val text = try {
            httpClient.post(url) {
                header("User-Agent", plan.userAgent)
                // (4) Ported `ClientSettings.inject` headers (§3.1).
                for ((name, value) in settings.headers()) header(name, value)
                contentType(ContentType.Application.Json)
                setBody(bodyText)
            }.bodyAsText()
        } catch (t: Throwable) {
            // (6) Proxy fallback selection (§3.1).
            when (WebApiFallbackSelector.decide(
                countryCheckFailed = false,
                returnsAdapterResult = true,
                webFailed = true,
                webErrorIsInterrupt = t is CancellationException,
                isLoggedIn = PrefCookieSanitizer.isYoutubeLogin(loginCookies())
            )) {
                DataAdapterFallbackDecision.FALL_BACK_TO_API ->
                    // The API leg returns parsed JSON directly and is
                    // returned as-is (it is not this cache's entry: the
                    // original's API adapter is a separate client).
                    return apiFallback?.invoke(path, settings, body) ?: throw t
                DataAdapterFallbackDecision.SHORT_CIRCUIT_EMPTY ->
                    // Unreachable here (the country check above already
                    // short-circuited); kept for decision-table completeness.
                    return buildJsonObject { }
                else -> throw t
            }
        }
        // (5) Cache populate (§3.1).
        responseCache.put(cacheKey, text)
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

// ======================================================================
// K5-D dataadapter remainder (§3.1) — separable, testable components.
// ======================================================================

/**
 * The five engines of `YoutubeDataEngineFactory.createEngines()` (§3.1),
 * in factory order. Structural: only the names/order and the Chart
 * engine's pinned [ClientSettingsType.CHART] are stated in §3.1; the
 * other engines' pinned types are not, so they are not asserted here.
 *
 * K7-B9 WIRED: [DataEngineDispatch.engineFor] selects the serving
 * engine from the request's pinned [ClientSettingsType] in
 * [YouTubeDataAdapterClient.postInnertube], in the original's proxy
 * position (`YouTubeDataEngineProxy` in front of the five engines,
 * §3.1), and the client records it as `lastServedEngine`. The web
 * leg runs first and the API fallback engages only on failure when
 * not logged in — the proxy behaviour ported in
 * [WebApiFallbackSelector]. Stated limits: the desktop has ONE
 * adapter implementation, so the selected engines differ by their
 * pinned settings (which the request already carries) rather than by
 * separate engine classes; COMMON and POST are never selected here
 * because the recovered evidence pins no [ClientSettingsType] to
 * them (only CHART's pin is stated in §3.1; MOBILE/WEB follow the
 * engine names).
 */
enum class DataEngineKind {
    COMMON, MOBILE, WEB, CHART, POST;

    companion object {
        /** Factory order (§3.1). */
        val FACTORY_ORDER: List<DataEngineKind> = entries.toList()
    }
}

/**
 * Engine selection for the data-adapter proxy (K7-B9, §3.1): each
 * engine of `YoutubeDataEngineFactory.createEngines()` pins a
 * `ClientSettings.Type`, so the serving engine follows from the
 * request's settings type.
 */
/** `ApiEndPoints.BROWSE_ID_MUSIC_ANALYTICS_CHARTS_HOME` (§3.1). */
const val BROWSE_ID_MUSIC_ANALYTICS_CHARTS_HOME = "FEmusic_analytics_charts_home"

/**
 * One engine's recovered request shape (K8.3-G5): the InnerTube URL
 * the engine POSTs to and the UA it carries, for one adapter path.
 */
data class EngineRequestPlan(
    val engine: DataEngineKind,
    val url: String,
    val userAgent: String
)

object DataEngineDispatch {
    fun engineFor(settings: ScrapedClientSettings): DataEngineKind =
        when (settings.type) {
            ClientSettingsType.CHART -> DataEngineKind.CHART
            ClientSettingsType.MOBILE, ClientSettingsType.MOBILE_NULL ->
                DataEngineKind.MOBILE
            ClientSettingsType.DESKTOP, ClientSettingsType.DESKTOP_NULL,
            ClientSettingsType.DESKTOP_MUSIC -> DataEngineKind.WEB
        }

    /**
     * The UA `SessionStore.updateClientSettings` scrapes with (§3.1):
     * IPHONE for the mobile types, DESKTOP for every other type.
     */
    fun userAgentFor(type: ClientSettingsType): String = when (type) {
        ClientSettingsType.MOBILE, ClientSettingsType.MOBILE_NULL ->
            ScrapedClientSettings.IPHONE_USER_AGENT
        else -> ScrapedClientSettings.DESKTOP_USER_AGENT
    }

    /**
     * K8.3-G5: the serving engine's REAL request shape, from the
     * §3.1 endpoint evidence — this is dispatch, not a label:
     *
     *  - CHART (browse): `ApiEndPoints.getChartBrowseApi()` =
     *    `https://charts.youtube.com/youtubei/v1/browse?alt=json`
     *    (no `key=`/`prettyPrint` in the recovered literal).
     *  - DESKTOP_MUSIC (browse): `Constants.YTB_MUSIC_BROWSE` =
     *    `https://music.youtube.com/youtubei/v1/browse`
     *    (no query in the recovered literal).
     *  - MOBILE: the InnerTube URL is `BaseDataAdapter.getUrl`'s
     *    (the evidence gives no mobile-specific InnerTube host), but
     *    the request carries the mobile types' recovered UA
     *    (IPHONE, the SessionStore rule above).
     *  - WEB / every non-browse path of the specialised engines:
     *    `BaseDataAdapter.getUrl` =
     *    `https://www.youtube.com/youtubei/v1/<path>?key=<apiKey>&prettyPrint=false`.
     *
     * COMMON and POST have no [ClientSettingsType] pin and no
     * endpoint literal anywhere in the §3.1 evidence (searched:
     * EXTRACTOR-RE.md §3.1, doc 22, the dataadapter deposits), so no
     * plan exists for them — see the Wave K8.3 doc bound. They are
     * never selected, exactly as [engineFor] has always recorded.
     */
    fun planFor(settings: ScrapedClientSettings, path: String): EngineRequestPlan {
        val engine = engineFor(settings)
        val ua = userAgentFor(settings.type)
        return when {
            engine == DataEngineKind.CHART && path == "browse" -> EngineRequestPlan(
                engine,
                "https://charts.youtube.com/youtubei/v1/browse?alt=json",
                ua
            )
            settings.type == ClientSettingsType.DESKTOP_MUSIC && path == "browse" ->
                EngineRequestPlan(
                    engine,
                    "https://music.youtube.com/youtubei/v1/browse",
                    ua
                )
            else -> EngineRequestPlan(
                engine,
                "https://www.youtube.com/youtubei/v1/$path" +
                    "?key=${settings.innertubeApiKey}&prettyPrint=false",
                ua
            )
        }
    }
}

/** Decision of the web-first/API-fallback proxy (§3.1). */
enum class DataAdapterFallbackDecision {
    /** Country check failed and the return type is AdapterResult: return an empty result. */
    SHORT_CIRCUIT_EMPTY,
    /** Use the web adapter's successful result. */
    USE_WEB,
    /** Web failed, session not logged in, not an interrupt: call the API adapter. */
    FALL_BACK_TO_API,
    /** Web failed and fallback is not allowed: rethrow the web error. */
    RETHROW_WEB_ERROR
}

/**
 * Pure port of `YouTubeDataAdapterProxy.invoke()`'s selection logic
 * (§3.1): web first; on any throwable fall back to the API adapter only
 * if the error is not an interrupt AND the session is not logged in —
 * a logged-in session rethrows the web error.
 */
object WebApiFallbackSelector {
    fun decide(
        countryCheckFailed: Boolean,
        returnsAdapterResult: Boolean,
        webFailed: Boolean,
        webErrorIsInterrupt: Boolean,
        isLoggedIn: Boolean
    ): DataAdapterFallbackDecision {
        if (countryCheckFailed && returnsAdapterResult) {
            return DataAdapterFallbackDecision.SHORT_CIRCUIT_EMPTY
        }
        if (!webFailed) return DataAdapterFallbackDecision.USE_WEB
        return if (!webErrorIsInterrupt && !isLoggedIn) {
            DataAdapterFallbackDecision.FALL_BACK_TO_API
        } else {
            DataAdapterFallbackDecision.RETHROW_WEB_ERROR
        }
    }
}

/**
 * PREF-cookie sanitising from `YouTubeCookieJar` (§3.1), as pure
 * functions over the PREF cookie value (the `&`-joined parameter list).
 *
 * - [removePrefParams]: drops parameters named in the remove list. The
 *   original's default list is `{"app=m"}` (full `key=value` entries),
 *   gated by SP `pref.switches` / `key.remove_youtube_pref_param`
 *   (default true) with the list overridable via
 *   `key.remove_youtube_pref_param_list` (split on `\|`). An entry
 *   without `=` matches by parameter name; an entry with `=` matches
 *   the whole `key=value` pair. (Structural: §3.1 names the list and
 *   the gate, not the matcher, so both match forms are supported.)
 * - [clearCountrySetting]: rewrites PREF dropping only `gl`.
 * - [isYoutubeLogin]: a `LOGIN_INFO` cookie with value length > 10.
 *
 * Wiring (K6-4, completed K7-B9): [isYoutubeLogin] is the proxy's
 * login check — [YouTubeDataAdapterClient.postInnertube] consults it
 * (over host-supplied cookies) when [WebApiFallbackSelector] decides
 * a web failure. [removePrefParams] / [clearCountrySetting] run at
 * the desktop's cookie-synthesis position — `InnertubeClient`'s
 * cookie-header construction from the user's cookie file, which is
 * the layer corresponding to the original's
 * `YouTubeCookieJar.loadForRequest` (the original synthesises from
 * the WebView `CookieManager`; the desktop synthesises from the
 * cookie file the user supplied). The data-adapter client itself
 * still owns no cookie store and sends no `Cookie` header, so the
 * sanitising call site is the Innertube client's, not this one's.
 */
object PrefCookieSanitizer {
    const val PREF_COOKIE_KEY = "PREF"
    const val LOGIN_INFO_COOKIE = "LOGIN_INFO"

    /** `YOUTUBE_LOGIN_INFO_MIN_LENGTH` (§3.1); login requires length > this. */
    const val LOGIN_INFO_MIN_LENGTH = 10

    /** `YOUTUBE_PREF_COOKIE_SAFETY_MODE` (§3.1). */
    const val SAFETY_MODE_PREF_VALUE = "f2=8000000"

    val DEFAULT_REMOVE_PREF_PARAM_LIST: Set<String> = setOf("app=m")

    fun removePrefParams(
        prefValue: String,
        removeList: Set<String> = DEFAULT_REMOVE_PREF_PARAM_LIST,
        enabled: Boolean = true
    ): String {
        if (!enabled || prefValue.isEmpty()) return prefValue
        return prefValue.split('&').filter { entry ->
            val name = entry.substringBefore('=')
            entry !in removeList && name !in removeList
        }.joinToString("&")
    }

    fun clearCountrySetting(prefValue: String): String =
        prefValue.split('&').filter { it.substringBefore('=') != "gl" }.joinToString("&")

    /** Parse a `name=value; name=value` cookie header into an ordered map. */
    fun parseCookieHeader(header: String): Map<String, String> {
        val out = LinkedHashMap<String, String>()
        for (part in header.split(';')) {
            val trimmed = part.trim()
            if (trimmed.isEmpty()) continue
            val idx = trimmed.indexOf('=')
            if (idx < 0) out[trimmed] = "" else out[trimmed.substring(0, idx)] = trimmed.substring(idx + 1)
        }
        return out
    }

    fun isYoutubeLogin(cookies: Map<String, String>): Boolean =
        (cookies[LOGIN_INFO_COOKIE]?.length ?: 0) > LOGIN_INFO_MIN_LENGTH
}

/**
 * Pure-function equivalent of `ForceRestrictModeInterceptor` +
 * `ForceRestrictModeUtil` (§3.1): force-restrict is compile-time on
 * (`IS_FORCE_RESTRICT_ENABLE = true`) and appends
 * `force_restrict_mode=1` (`QUERY_FORCE_RESTRICT_MODE =
 * "?force_restrict_mode=1"`; the InnerTube load-more URL hard-codes
 * `…/browse?force_restrict_mode=1`).
 */
class ForceRestrictInterceptor(private val enabled: Boolean = true) {
    fun apply(url: String): String {
        if (!enabled) return url
        if (url.contains("force_restrict_mode=")) return url
        val separator = if ('?' in url) "&" else "?"
        return "$url${separator}force_restrict_mode=1"
    }

    companion object {
        /** `Constants.IS_FORCE_RESTRICT_ENABLE` (§3.1). */
        const val IS_FORCE_RESTRICT_ENABLE = true

        /** `Constants.QUERY_FORCE_RESTRICT_MODE` (§3.1). */
        const val QUERY_FORCE_RESTRICT_MODE = "?force_restrict_mode=1"
    }
}

/**
 * Bounded LRU cache for adapter responses, sized like the plugin's
 * OkHttp disk cache: `CACHE_SIZE = 20971520` (20 MiB) (§3.1,
 * `YouTubePlugin.create`). Byte accounting uses the stored values'
 * UTF-8 length; least-recently-used entries are evicted on [put] until
 * the new entry fits. An entry larger than the whole cache is not
 * stored. Structural: §3.1 gives the size and the OkHttp carrier, not
 * an in-memory eviction policy, so this is the testable desktop seam.
 */
class BoundedAdapterCache(
    val maxBytes: Int = CACHE_SIZE_BYTES
) {
    private val entries = LinkedHashMap<String, String>(16, 0.75f, true)
    private val sizes = HashMap<String, Int>()

    var totalBytes: Int = 0
        private set

    val size: Int get() = entries.size

    @Synchronized
    fun get(key: String): String? = entries[key]

    @Synchronized
    fun put(key: String, value: String) {
        val bytes = value.toByteArray(Charsets.UTF_8).size
        remove(key)
        if (bytes > maxBytes) return
        val iterator = entries.entries.iterator()
        while (totalBytes + bytes > maxBytes && iterator.hasNext()) {
            val eldest = iterator.next()
            totalBytes -= sizes.remove(eldest.key) ?: 0
            iterator.remove()
        }
        entries[key] = value
        sizes[key] = bytes
        totalBytes += bytes
    }

    @Synchronized
    fun remove(key: String) {
        if (entries.remove(key) != null) totalBytes -= sizes.remove(key) ?: 0
    }

    @Synchronized
    fun clear() {
        entries.clear(); sizes.clear(); totalBytes = 0
    }

    companion object {
        /** `YouTubePlugin.CACHE_SIZE` = 20 MiB (§3.1). */
        const val CACHE_SIZE_BYTES = 20_971_520
    }
}
