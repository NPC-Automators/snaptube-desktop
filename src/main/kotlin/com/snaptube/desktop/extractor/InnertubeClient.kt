package com.snaptube.desktop.extractor

import io.ktor.client.HttpClient
import io.ktor.client.request.get
import io.ktor.client.request.header
import io.ktor.client.request.post
import io.ktor.client.request.setBody
import io.ktor.http.ContentType
import io.ktor.http.contentType
import io.ktor.client.statement.bodyAsText
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import java.io.File
import java.security.MessageDigest

/**
 * Innertube player client — EXTRACTOR-RE.md §2.2.
 *
 * Only two Innertube endpoints live in the extractor layer: `player` and
 * `reel/reel_item_watch`. There is no `key=` query parameter and no apiKey in
 * [YouTubeClientConfig]; browse/search/next belong to the dataadapter layer
 * (see YouTubeDataAdapter.kt, §3.1).
 */
class InnertubeClient(
    private val httpClient: HttpClient
) {
    private val json = Json { ignoreUnknownKeys = true; isLenient = true }

    companion object {
        /** Header seed UA from §2.2 (clients without a UA override keep this). */
        const val SEED_USER_AGENT =
            "Mozilla/5.0 (Linux;  Android 6.0; Nexus 5 Build/MRA58N) AppleWebKit/537.36 " +
                "(KHTML, like Gecko) Version/4.0 Chrome/79.0.3945.116 Mobile Safari/537.36"

        const val DEFAULT_HOST = "www.youtube.com"
    }

    /** Player endpoint per §2.2; REEL_API_ANDROID uses the reel endpoint on youtubei.googleapis.com. */
    fun playerEndpoint(config: YouTubeClientConfig): String {
        if (config == YouTubeClientConfig.REEL_API_ANDROID) {
            // "$fields" must stay escaped: it is a literal query key, not a Kotlin template.
            return "https://youtubei.googleapis.com/youtubei/v1/reel/reel_item_watch?prettyPrint=false&\$fields=playerResponse"
        }
        val host = config.host ?: DEFAULT_HOST
        return "https://$host/youtubei/v1/player?prettyPrint=false"
    }

    /**
     * Request context per §2.2 (`getRequestContext` + `updateContextLanguage`):
     * for WEB_EMBEDDED / TV_API / ONESIE_TV_API the ytcfg `INNERTUBE_CONTEXT` is
     * used verbatim, then `hl` is patched and `adSignalsInfo: {}` ensured.
     * Otherwise a minimal `{client:{clientName, clientVersion, hl, +contextFields}}`
     * is built. `gl` is never set by the extractor (§2.1).
     */
    fun buildContext(
        config: YouTubeClientConfig,
        ytcfgContext: JsonObject?,
        languageTag: String
    ): JsonObject {
        val hl = languageTag.ifBlank { "en" }
        val useYtcfgVerbatim = ytcfgContext != null && (
            config == YouTubeClientConfig.WEB_EMBEDDED ||
                config == YouTubeClientConfig.TV_API ||
                config == YouTubeClientConfig.ONESIE_TV_API
            )
        val base: JsonObject = if (useYtcfgVerbatim) {
            ytcfgContext!!
        } else {
            buildJsonObject {
                put("client", buildJsonObject {
                    put("clientName", config.clientName)
                    put("clientVersion", config.clientVersion)
                    put("hl", hl)
                    config.contextFields.forEach { (k, v) -> put(k, v) }
                })
            }
        }
        // Patch hl inside client and ensure adSignalsInfo:{} at the context level.
        val clientObj = base["client"] as? JsonObject
        return buildJsonObject {
            for ((k, v) in base) {
                if (k != "client" && k != "adSignalsInfo") put(k, v)
            }
            put("client", buildJsonObject {
                if (clientObj != null) {
                    for ((k, v) in clientObj) {
                        if (k != "hl") put(k, v)
                    }
                } else {
                    put("clientName", config.clientName)
                    put("clientVersion", config.clientVersion)
                    config.contextFields.forEach { (k, v) -> put(k, v) }
                }
                put("hl", hl)
            })
            put("adSignalsInfo", buildJsonObject { })
        }
    }

    /**
     * Player request body per §2.2 (`preparePlayerApiBody`). Field order in the
     * original is context, videoId, params, contentCheckOk, racyCheckOk,
     * playbackContext, serviceIntegrityDimensions; JSON object order is not
     * semantically required here.
     *
     * [ytcfgContext]/[languageTag] are optional extras beyond the RE contract
     * signature so [fetchPlayer] can route the ytcfg context through
     * [buildContext]; direct callers may omit them.
     */
    fun buildPlayerBody(
        videoId: String,
        config: YouTubeClientConfig,
        visitorData: String?,
        signatureTimestamp: Long?,
        poToken: String?,
        encryptedHostFlags: String?,
        ytcfgContext: JsonObject? = null,
        languageTag: String = "en"
    ): JsonObject {
        var contextObj = buildContext(config, ytcfgContext, languageTag)
        // §2.5A: when a player PO token is attached, visitorData is also written
        // into body.context.client.visitorData.
        if (poToken != null && !visitorData.isNullOrBlank()) {
            val clientObj = contextObj["client"] as? JsonObject
            contextObj = buildJsonObject {
                for ((k, v) in contextObj) {
                    if (k != "client") put(k, v)
                }
                put("client", buildJsonObject {
                    clientObj?.forEach { (k, v) -> if (k != "visitorData") put(k, v) }
                    put("visitorData", visitorData)
                })
            }
        }
        return buildJsonObject {
            put("context", contextObj)
            put("videoId", videoId)
            // params only when playerParams is non-empty (only ONESIE_ANDROID_X86, §2.1).
            val params = config.playerParams
            if (!params.isNullOrEmpty()) put("params", params)
            put("contentCheckOk", true)
            put("racyCheckOk", true)
            put("playbackContext", buildJsonObject {
                put("contentPlaybackContext", buildJsonObject {
                    if (signatureTimestamp != null) put("signatureTimestamp", signatureTimestamp)
                    put("html5Preference", "HTML5_PREF_WANTS")
                    if (!encryptedHostFlags.isNullOrEmpty()) put("encryptedHostFlags", encryptedHostFlags)
                    // isInlinePlaybackNoAd: TV_SAMSUNG only (§2.2).
                    if (config == YouTubeClientConfig.TV_SAMSUNG) put("isInlinePlaybackNoAd", true)
                })
            })
            if (config == YouTubeClientConfig.REEL_API_ANDROID) {
                put("playerRequest", buildJsonObject { put("videoId", videoId) })
                put("disablePlayerResponse", false)
            }
            // serviceIntegrityDimensions is the player-POT slot (§2.5A).
            if (poToken != null) {
                put("serviceIntegrityDimensions", buildJsonObject { put("poToken", poToken) })
            }
        }
    }

    /**
     * API headers per §2.2 (`generateApiHeaders` + `ClientConfig.getHeaders`).
     * [sapisidHash] is (unixSeconds, sapisid); the SAPISIDHASH value is computed
     * here via [sapisidHash] and only sent when the client supports login auth.
     */
    fun buildHeaders(
        config: YouTubeClientConfig,
        cookieHeader: String?,
        visitorData: String?,
        sapisidHash: Pair<Long, String>?
    ): Map<String, String> {
        val host = config.host ?: DEFAULT_HOST
        val headers = LinkedHashMap<String, String>()
        // Seed UA first; the client UA overrides only when non-empty, so
        // DESKTOP / WEB_CREATOR etc. keep the Nexus 5 seed (§2.2).
        headers["User-Agent"] = SEED_USER_AGENT
        val clientUa = config.userAgent
        if (!clientUa.isNullOrEmpty()) headers["User-Agent"] = clientUa
        if (!cookieHeader.isNullOrBlank()) headers["Cookie"] = cookieHeader
        headers["Content-Type"] = "application/json"
        headers["Origin"] = "https://$host"
        if (config.innertubeClientName > 0) {
            headers["X-Youtube-Client-Name"] = config.innertubeClientName.toString()
            headers["X-Youtube-Client-Version"] = config.clientVersion
        }
        var sentAuth = false
        if (config.loginAuthSupport && sapisidHash != null) {
            headers["Authorization"] = "SAPISIDHASH " + sapisidHash(sapisidHash.first, sapisidHash.second, host)
            headers["X-Origin"] = "https://$host"
            sentAuth = true
        }
        if (config.needVisitorDataHeader() && !visitorData.isNullOrBlank() && !sentAuth) {
            headers["X-Goog-Visitor-Id"] = visitorData
        }
        return headers
    }

    /** SAPISIDHASH per §2.2: `"<ts>_<sha1hex("<ts> <sapisid> https://<host>")>"`. */
    fun sapisidHash(unixSeconds: Long, sapisid: String, host: String): String {
        val input = "$unixSeconds $sapisid https://$host"
        val digest = MessageDigest.getInstance("SHA-1").digest(input.toByteArray(Charsets.UTF_8))
        val hex = digest.joinToString("") { "%02x".format(it) }
        return "${unixSeconds}_$hex"
    }

    /**
     * POST the player request and return the parsed response.
     * Non-2xx -> [ExtractionException] with ERR_HTTP_ERROR (18) per the task contract.
     */
    suspend fun fetchPlayer(
        videoId: String,
        config: YouTubeClientConfig,
        context: PageContext,
        ytcfg: YtcfgSnapshot?,
        visitorData: String?,
        poToken: String?
    ): JsonObject {
        val cookieHeader = readCookieHeader(context.cookiesPath)
        val sapisid = cookieHeader?.let { extractSapisid(it) }
        val sapisidPair = sapisid?.let { (System.currentTimeMillis() / 1000L) to it }
        val headers = buildHeaders(config, cookieHeader, visitorData, sapisidPair)
        val body = buildPlayerBody(
            videoId = videoId,
            config = config,
            visitorData = visitorData,
            signatureTimestamp = ytcfg?.signatureTimestamp,
            poToken = poToken,
            encryptedHostFlags = ytcfg?.encryptedHostFlags,
            ytcfgContext = ytcfg?.contextClient,
            languageTag = context.localeLanguageTag
        )
        val response = httpClient.post(playerEndpoint(config)) {
            headers.forEach { (k, v) -> header(k, v) }
            contentType(ContentType.Application.Json)
            setBody(body.toString())
        }
        val text = response.bodyAsText()
        if (response.status.value !in 200..299) {
            throw ExtractionException(
                ExtractError.IO_EXCEPTION,
                ExtractionException.ERR_HTTP_ERROR,
                "Innertube player HTTP ${response.status.value} for client ${config.name}",
                null
            )
        }
        return runCatching { json.parseToJsonElement(text).jsonObject }.getOrElse { e ->
            throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_PARSE,
                "Innertube player response is not JSON for client ${config.name}",
                e
            )
        }
    }

    /**
     * Reads a Netscape cookies file (PageContext.cookiesPath) into a Cookie
     * header for YouTube hosts. Forces `PREF=app=desktop` like
     * `getYtbDesktopCookie()` in §2.2 when no PREF cookie is present.
     * Returns null when there is no usable cookie file.
     */
    private fun readCookieHeader(cookiesPath: String): String? {
        if (cookiesPath.isBlank()) return null
        val file = File(cookiesPath)
        if (!file.isFile) return null
        val pairs = mutableListOf<String>()
        var hasPref = false
        runCatching {
            file.readLines().forEach { line ->
                if (line.isBlank() || line.startsWith("#")) return@forEach
                val parts = line.split('\t')
                if (parts.size < 7) return@forEach
                val domain = parts[0].lowercase()
                if (!domain.contains("youtube.com") && !domain.contains("google.com")) return@forEach
                val name = parts[5]
                var value = parts[6]
                if (name == "PREF") {
                    hasPref = true
                    // K7-B9: YouTubeCookieJar's PREF sanitising
                    // (removeYoutubePrefParam, then
                    // clearYoutubeCountrySetting — the port composes
                    // the two recovered rewrites in that order) at the
                    // desktop's cookie-synthesis position, which is
                    // this header's construction.
                    value = PrefCookieSanitizer.clearCountrySetting(
                        PrefCookieSanitizer.removePrefParams(value)
                    )
                }
                pairs.add("$name=$value")
            }
        }.getOrElse { return null }
        if (pairs.isEmpty()) return null
        if (!hasPref) pairs.add("PREF=app=desktop")
        return pairs.joinToString("; ")
    }

    /** `__Secure-3PAPISID` preferred, else `SAPISID` (§2.2). */
    private fun extractSapisid(cookieHeader: String): String? {
        val cookies = cookieHeader.split(';').mapNotNull {
            val idx = it.indexOf('=')
            if (idx <= 0) null else it.substring(0, idx).trim() to it.substring(idx + 1).trim()
        }.toMap()
        return cookies["__Secure-3PAPISID"] ?: cookies["SAPISID"]
    }
}

/** Snapshot of one client's ytcfg page (§2.2). [contextClient] holds the raw `INNERTUBE_CONTEXT` object. */
data class YtcfgSnapshot(
    val rawJson: JsonObject,
    val contextClient: JsonObject?,
    val visitorData: String?,
    val encryptedHostFlags: String?,
    val signatureTimestamp: Long?
)

/**
 * ytcfg sourcing per §2.2: DESKTOP -> youtube.com home, WEB_EMBEDDED -> embed
 * page (Referer reddit), WEB_MUSIC_API -> music.youtube.com, TV_API /
 * ONESIE_TV_API -> youtube.com/tv; every other client falls back to DESKTOP's
 * ytcfg. Results are cached per client config.
 */
class YtcfgProvider(
    private val httpClient: HttpClient
) {
    private val json = Json { ignoreUnknownKeys = true; isLenient = true }
    private val cache = mutableMapOf<YouTubeClientConfig, YtcfgSnapshot>()

    companion object {
        val PATTERN_YT_CFG = Regex("""ytcfg\.set\s*\(\s*(\{.+?\})\s*\)\s*;""", RegexOption.DOT_MATCHES_ALL)
        // STS patterns from §2.4 (Parser page-level fallbacks + base.js form).
        val STS_PATTERNS = listOf(
            Regex(""""STS"\s*:\s*(\d+)"""),
            Regex("""signatureTimestamp[=:](\d+)""")
        )
        const val EMBEDDED_REFERER_URL = "https://www.reddit.com/"
    }

    /** ytcfg page URL for a client; null means "fall back to DESKTOP" (§2.2). */
    fun ytcfgUrl(config: YouTubeClientConfig, videoId: String): String? = when (config) {
        YouTubeClientConfig.DESKTOP -> "https://www.youtube.com"
        YouTubeClientConfig.WEB_EMBEDDED -> "https://www.youtube.com/embed/$videoId?html5=1"
        YouTubeClientConfig.WEB_MUSIC_API -> "https://music.youtube.com"
        YouTubeClientConfig.TV_API, YouTubeClientConfig.ONESIE_TV_API -> "https://www.youtube.com/tv"
        else -> null
    }

    suspend fun fetch(videoId: String, config: YouTubeClientConfig): YtcfgSnapshot? {
        cache[config]?.let { return it }
        val url = ytcfgUrl(config, videoId)
        if (url == null) {
            // Fall back to DESKTOP's ytcfg (§2.2), but cache it under this client too.
            val desktop = fetch(videoId, YouTubeClientConfig.DESKTOP)
            if (desktop != null) cache[config] = desktop
            return desktop
        }
        val html = runCatching {
            httpClient.get(url) {
                header("User-Agent", InnertubeClient.SEED_USER_AGENT)
                if (config == YouTubeClientConfig.WEB_EMBEDDED) header("Referer", EMBEDDED_REFERER_URL)
            }.bodyAsText()
        }.getOrNull() ?: return null
        val snapshot = parseYtcfg(html, config) ?: return null
        cache[config] = snapshot
        return snapshot
    }

    internal fun parseYtcfg(html: String, config: YouTubeClientConfig): YtcfgSnapshot? {
        val match = PATTERN_YT_CFG.find(html) ?: return null
        val raw = runCatching { json.parseToJsonElement(match.groupValues[1]).jsonObject }.getOrNull() ?: return null
        var context = raw["INNERTUBE_CONTEXT"] as? JsonObject
        // For TV_API, INNERTUBE_CONTEXT.client.configInfo.appInstallData is stripped before caching (§2.2).
        if (config == YouTubeClientConfig.TV_API && context != null) {
            context = stripAppInstallData(context)
        }
        val visitorData = extractVisitorData(raw, context)
        val encryptedHostFlags = raw.strOrNull("encryptedHostFlags")
            ?: context?.strOrNull("encryptedHostFlags")
        val sts = STS_PATTERNS.firstNotNullOfOrNull { p ->
            p.find(html)?.groupValues?.get(1)?.toLongOrNull()
        }
        return YtcfgSnapshot(
            rawJson = raw,
            contextClient = context,
            visitorData = visitorData,
            encryptedHostFlags = encryptedHostFlags,
            signatureTimestamp = sts
        )
    }

    /** visitorData extraction order (§2.1): VISITOR_DATA -> INNERTUBE_CONTEXT.client.visitorData -> responseContext.visitorData. */
    internal fun extractVisitorData(raw: JsonObject, context: JsonObject?): String? {
        raw.strOrNull("VISITOR_DATA")?.let { return it }
        (context?.get("client") as? JsonObject)?.strOrNull("visitorData")?.let { return it }
        (raw["responseContext"] as? JsonObject)?.strOrNull("visitorData")?.let { return it }
        return null
    }

    private fun stripAppInstallData(context: JsonObject): JsonObject {
        val client = context["client"] as? JsonObject ?: return context
        val configInfo = client["configInfo"] as? JsonObject ?: return context
        val newConfigInfo = buildJsonObject {
            for ((k, v) in configInfo) if (k != "appInstallData") put(k, v)
        }
        val newClient = buildJsonObject {
            for ((k, v) in client) if (k != "configInfo") put(k, v)
            put("configInfo", newConfigInfo)
        }
        return buildJsonObject {
            for ((k, v) in context) if (k != "client") put(k, v)
            put("client", newClient)
        }
    }

    private fun JsonObject.strOrNull(key: String): String? =
        runCatching { this[key]?.jsonPrimitive?.contentOrNull }.getOrNull()
}

/**
 * visitorData resolution per §2.1 (`Parser.obtainVisitorData`):
 *  1. GVS-POT-required clients -> process-global cached value only, no fetch.
 *  2. ONESIE_ANDROID_X86 -> fetch with a 3 s lock timeout.
 *  3. Embedded clients -> from that client's ytcfg.
 *  4. Otherwise a per-instance cache filled from ytcfg extraction.
 */
class VisitorDataProvider(
    private val httpClient: HttpClient
) {
    private val json = Json { ignoreUnknownKeys = true; isLenient = true }
    private var instanceCache: String? = null

    companion object {
        /** Process-global cached visitorData (§2.1 step 1 / YoutubeParsingHelper.f()). */
        @Volatile
        var globalCachedVisitorData: String? = null

        private val fetchMutex = Mutex()

        private val CHROME_127_MAC_UA =
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 " +
                "(KHTML, like Gecko) Chrome/127.0.0.0 Safari/537.36"
    }

    suspend fun obtainVisitorData(
        config: YouTubeClientConfig,
        ytcfg: YtcfgSnapshot?
    ): String? {
        // (1) GVS-required: global cache only, never triggers a fetch.
        if (config.gvsPotRequired) {
            return globalCachedVisitorData
        }
        // (2) ONESIE_ANDROID_X86: fetch-with-lock (3 s timeout, §2.1).
        if (config == YouTubeClientConfig.ONESIE_ANDROID_X86) {
            return fetchFreshVisitorData()
        }
        // (3) Embedded clients: from their own ytcfg.
        if (config == YouTubeClientConfig.WEB_EMBEDDED ||
            config == YouTubeClientConfig.TV_EMBEDDED ||
            config == YouTubeClientConfig.YOUTUBEWEB_EMBED_PLAYER
        ) {
            val vd = ytcfg?.visitorData
            if (vd != null) {
                instanceCache = vd
                if (globalCachedVisitorData == null) globalCachedVisitorData = vd
            }
            return vd
        }
        // (4) Per-instance cache, filled from ytcfg extraction.
        instanceCache?.let { return it }
        val vd = ytcfg?.visitorData
        if (vd != null) {
            instanceCache = vd
            if (globalCachedVisitorData == null) globalCachedVisitorData = vd
        }
        return vd
    }

    /**
     * Fresh visitorData via POST /youtubei/v1/visitor_id with the synthetic WEB
     * body/headers from §2.1 (`YoutubeParsingHelper.h()`), cached behind a lock.
     */
    suspend fun fetchFreshVisitorData(): String? {
        globalCachedVisitorData?.let { return it }
        return withTimeoutOrNull(3_000L) {
            fetchMutex.withLock {
                globalCachedVisitorData?.let { return@withLock it }
                val body = buildJsonObject {
                    put("context", buildJsonObject {
                        put("client", buildJsonObject {
                            // clientName/clientVersion of YOUTUBEWEB_HTML_PC (§2.1).
                            put("clientName", "WEB")
                            put("clientVersion", "2.20240718.01.00")
                            put("clientScreen", "WATCH")
                            put("platform", "DESKTOP")
                            put("hl", "en")
                            put("gl", "US")
                            put("utcOffsetMinutes", 0)
                        })
                        put("request", buildJsonObject {
                            put("internalExperimentFlags", JsonArray(emptyList()))
                            put("useSsl", true)
                        })
                        put("user", buildJsonObject { put("lockedSafetyMode", false) })
                    })
                }
                val text = runCatching {
                    httpClient.post("https://www.youtube.com/youtubei/v1/visitor_id?prettyPrint=false") {
                        header("User-Agent", CHROME_127_MAC_UA)
                        header("Origin", "https://www.youtube.com")
                        header("Referer", "https://www.youtube.com")
                        header("X-YouTube-Client-Name", "1")
                        header("X-YouTube-Client-Version", "2.20240718.01.00")
                        header("Cookie", "SOCS=CAE=")
                        contentType(ContentType.Application.Json)
                        setBody(body.toString())
                    }.bodyAsText()
                }.getOrNull() ?: return@withLock null
                val parsed = runCatching { json.parseToJsonElement(text).jsonObject }.getOrNull()
                    ?: return@withLock null
                val vd = (parsed["responseContext"] as? JsonObject)
                    ?.let { runCatching { it["visitorData"]?.jsonPrimitive?.contentOrNull }.getOrNull() }
                if (vd != null) {
                    globalCachedVisitorData = vd
                    instanceCache = vd
                }
                vd
            }
        }
    }
}
