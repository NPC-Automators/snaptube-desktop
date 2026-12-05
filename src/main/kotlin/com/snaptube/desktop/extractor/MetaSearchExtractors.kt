package com.snaptube.desktop.extractor

import com.snaptube.desktop.model.ExtractedMediaInfo
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import java.io.IOException
import java.net.URLEncoder

/**
 * Wave K8.1 — the meta-search group of doc 03 §3.3 (`o.h3a` Shazam,
 * `o.zka` Spotify, `o.f52` Deezer, `o.z7b` Tidal), registered only
 * behind the `is_meta_search_support` gate (see the registry factory
 * in OtherSiteExtractors.kt).
 *
 * Shared shape (recovered): fetch the share/track page (or the
 * service's public API / oEmbed), parse it into the `o.qv6` document
 * model — `document_meta` results carrying title / artist / cover —
 * i.e. they resolve a music link to searchable metadata rather than
 * to a media file. All extend y9a with a null SiteInjectCode (no
 * inject bundle) except z7b, whose base is `o.uv6` with the same
 * pattern semantics (its body was not in the filter set, doc 03 §6.1;
 * the 2-arg pattern behaviour is identical at every use site).
 *
 * Desktop mapping of a qv6 item: [ExtractedMediaInfo.title] = item
 * title, [ExtractedMediaInfo.channelName] = item artist,
 * [ExtractedMediaInfo.thumbnailUrl] = item cover,
 * [ExtractedMediaInfo.extractorType] = the qv6 kind (`document_meta`,
 * `track_api`, `oembed`, or the per-type kind for Deezer/Tidal).
 * No media formats are produced — the originals produce none either.
 */

internal val metaJson = Json { ignoreUnknownKeys = true; isLenient = true }

internal fun JsonObject?.str(key: String): String? =
    this?.get(key)?.jsonPrimitive?.contentOrNull?.takeIf { it.isNotBlank() }

internal fun JsonObject?.obj(key: String): JsonObject? =
    this?.get(key) as? JsonObject

internal fun JsonObject?.arr(key: String): JsonArray? =
    this?.get(key) as? JsonArray

internal fun parseJsonObject(text: String): JsonObject? =
    runCatching { metaJson.parseToJsonElement(text).jsonObject }.getOrNull()

/** One qv6 item: title / artist / cover + its kind tag. */
data class MetaSearchItem(
    val title: String?,
    val artist: String?,
    val coverUrl: String?,
    val kind: String
) {
    fun toMediaInfo(url: String, sourceSite: String): ExtractedMediaInfo =
        ExtractedMediaInfo(
            url = url,
            title = title ?: "",
            channelName = artist ?: "",
            thumbnailUrl = coverUrl ?: "",
            sourceSite = sourceSite,
            extractorType = kind
        )
}

/** Contributors/artists array → "name,name" (f52's `c.a` / z7b's `c.b`). */
internal fun joinedNames(array: JsonArray?): String? {
    if (array == null) return null
    val names = array.mapNotNull { (it as? JsonObject).str("name") }
    return names.takeIf { it.isNotEmpty() }?.joinToString(",")
}

/** Minimal `<meta property/name="…" content="…">` scrape (the Jsoup position). */
internal fun metaContent(html: String, attr: String, value: String): String? {
    // <meta ... property="og:title" ... content="..."> in either order.
    val tagRegex = Regex("<meta[^>]*>", RegexOption.IGNORE_CASE)
    for (tag in tagRegex.findAll(html)) {
        val text = tag.value
        val attrValue = Regex(
            "$attr\\s*=\\s*\"([^\"]*)\"|$attr\\s*=\\s*'([^']*)'",
            RegexOption.IGNORE_CASE
        ).find(text)?.let { it.groupValues[1].ifEmpty { it.groupValues[2] } }
        if (attrValue == value) {
            return Regex(
                "content\\s*=\\s*\"([^\"]*)\"|content\\s*=\\s*'([^']*)'",
                RegexOption.IGNORE_CASE
            ).find(text)?.let {
                htmlUnescape(it.groupValues[1].ifEmpty { it.groupValues[2] })
            }
        }
    }
    return null
}

internal fun htmlUnescape(text: String): String =
    text.replace("&quot;", "\"").replace("&#39;", "'").replace("&apos;", "'")
        .replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")

internal fun metaFailure(code: Int, message: String, cause: Throwable? = null) =
    ExtractionException(ExtractError.OTHER, code, message, cause)

// ---------------------------------------------------------------------
// Shazam — o.h3a
// ---------------------------------------------------------------------

/**
 * Shazam (`o.h3a`, doc 03 §3.3). Worker chain (`oh3` over
 * `b`, `c`, `e`): the amp discovery API first, then the page-meta
 * scrape, then the intent-extra worker.
 *
 * The API worker fetches
 * `https://amp.shazam.com/discovery/v5/%s/SG/web/-/track/%s`
 * (language, track id) — the recovered headers are the Dalvik UA,
 * `Range: bytes=0-131071` and `Accept-Encoding: identity` (worker
 * `c.a()`'s header map, used by the chain). The JSON item reads
 * `title`, `subtitle` (artist) and `share.image` (cover), kind
 * `track_api`. The page worker parses `og:` meta (kind
 * `document_meta`): `og:title` is split at `:` then at `-`
 * (artist before, title after, per `h3a.d`).
 */
class ShazamExtractor(
    private val fetcher: SitePageFetcher,
    private val language: () -> String = { "en" },
    bundleProvider: InjectBundleProvider = NoInjectBundles
) : PatternSiteExtractor(
    id = ID,
    injectCode = null,
    hostPatterns = listOf("(?:.*\\.)?shazam.com"),
    pathPatterns = listOf("/track/(\\d+).*", "/song/(\\d+).*"),
    bundleProvider = bundleProvider
) {
    override suspend fun extract(context: PageContext): ExtractedMediaInfo {
        val failures = mutableListOf<ExtractionException>()
        // Worker b: amp discovery API (needs a /track/ id).
        trackId(context.url)?.let { id ->
            try {
                return fetchApiItem(id).toMediaInfo(context.url, "Shazam")
            } catch (e: ExtractionException) {
                failures += e
            }
        }
        // Worker c: page-meta scrape.
        try {
            return fetchPageItem(context.url).toMediaInfo(context.url, "Shazam")
        } catch (e: ExtractionException) {
            failures += e
        }
        // Worker e: intent-extra worker.
        val intentUri = context.extras["intent_uri"]
        if (!intentUri.isNullOrEmpty()) {
            parseIntentItem(intentUri)?.let { return it.toMediaInfo(context.url, "Shazam") }
            failures += metaFailure(ExtractionException.ERR_PARSE, "parse from intent fail")
        } else {
            failures += metaFailure(ExtractionException.ERR_PARSE, "intent meta unsupported")
        }
        throw failures.firstOrNull()
            ?: metaFailure(ExtractionException.ERR_PARSE, "meta extract fail")
    }

    /** The amp discovery fetch (URL shape + headers verbatim from h3a). */
    suspend fun fetchApiItem(trackId: String): MetaSearchItem {
        val url = API_URL_TEMPLATE.format(language().lowercase(), trackId)
        val body = try {
            fetcher.fetch(url, API_HEADERS)
        } catch (e: IOException) {
            throw metaFailure(
                ExtractionException.ERR_NETWORK_IO_EXCEPTION, "api fail: amp.shazam.com: ${e.message}", e
            )
        }
        if (body.isBlank()) {
            throw metaFailure(ExtractionException.ERR_PARSE, "api fail: amp.shazam.com: empty response")
        }
        val obj = parseJsonObject(body)
            ?: throw metaFailure(ExtractionException.ERR_PARSE, "api fail: amp.shazam.com: parse fail")
        val title = obj.str("title")
            ?: throw metaFailure(ExtractionException.ERR_PARSE, "api fail: amp.shazam.com: parse fail")
        return MetaSearchItem(
            title = title,
            artist = obj.str("subtitle"),
            coverUrl = obj.obj("share").str("image"),
            kind = "track_api"
        )
    }

    /** The page-meta worker (h3a.c + h3a.d). */
    suspend fun fetchPageItem(url: String): MetaSearchItem {
        val html = try {
            fetcher.fetch(url, API_HEADERS)
        } catch (e: Exception) {
            throw metaFailure(ExtractionException.ERR_DOWNLOAD_HTML, "html fail: meta extract fail", e)
        }
        if (html.isBlank()) {
            throw metaFailure(ExtractionException.ERR_DOWNLOAD_HTML, "html empty: meta extract fail")
        }
        val ogTitle = metaContent(html, "property", "og:title")
            ?: throw metaFailure(ExtractionException.ERR_PARSE, "meta extract fail")
        // h3a.d: u() = og:title before ":"; artist = u() before "-",
        // title (l()) = u() after "-", trimmed; cover = og:image.
        val u = ogTitle.substringBefore(":").trim()
        val artist = u.substringBefore("-").trim().takeIf { it.isNotEmpty() }
        val title = if ("-" in u) u.substringAfter("-").trim() else u
        return MetaSearchItem(
            title = title.takeIf { it.isNotEmpty() } ?: artist,
            artist = artist,
            coverUrl = metaContent(html, "property", "og:image"),
            kind = "document_meta"
        )
    }

    /** The intent worker (h3a.e + h3a.f): SUBJECT extra "artist - title". */
    fun parseIntentItem(intentUri: String): MetaSearchItem? {
        val subject = Regex("android\\.intent\\.extra\\.SUBJECT=([^;]+)")
            .find(intentUri)?.groupValues?.get(1)?.let { htmlUnescape(it) } ?: return null
        val artist = subject.substringBefore("-").trim().takeIf { it.isNotEmpty() }
        val title = if ("-" in subject) subject.substringAfter("-").trim() else subject.trim()
        return MetaSearchItem(title = title, artist = artist, coverUrl = null, kind = "intent")
    }

    companion object {
        const val ID = "shazam"
        const val API_URL_TEMPLATE = "https://amp.shazam.com/discovery/v5/%s/SG/web/-/track/%s"
        val API_HEADERS: Map<String, String> = mapOf(
            "User-Agent" to "Dalvik/2.1.0 (Linux; U; Android 10)",
            "Range" to "bytes=0-131071",
            "Accept-Encoding" to "identity"
        )
        private val TRACK_ID_REGEX = Regex("/track/(\\d+).*")

        fun trackId(url: String): String? =
            TRACK_ID_REGEX.find(url)?.groupValues?.get(1)
    }
}

// ---------------------------------------------------------------------
// Spotify — o.zka
// ---------------------------------------------------------------------

/**
 * Spotify (`o.zka`, doc 03 §3.3). Worker chain: the page scrape with
 * the `facebookexternalhit` UA first (inner `zka.c extends qv6`,
 * kind `document_meta`: `og:title` with the trailing "– Spotify"
 * suffix cut, artist from `music:musician_description` or the
 * `og:description` segment before "·", cover from `og:image`), then
 * the oEmbed fallback (`https://open.spotify.com/oembed?url=%s`,
 * kind `oembed`). The oEmbed worker explicitly rejects show URLs:
 * `ExtractException(6, "show is unsupported")`.
 */
class SpotifyExtractor(
    private val fetcher: SitePageFetcher,
    bundleProvider: InjectBundleProvider = NoInjectBundles
) : PatternSiteExtractor(
    id = ID,
    injectCode = null,
    hostPatterns = listOf("(?:.*\\.)?spotify.(?:com|link)"),
    pathPatterns = listOf(".*/(?:album|artist|track|show|playlist|episode)/.*", "/[^/]+([/?].*)?"),
    bundleProvider = bundleProvider
) {
    override suspend fun extract(context: PageContext): ExtractedMediaInfo {
        try {
            return fetchPageItem(context.url).toMediaInfo(context.url, "Spotify")
        } catch (e: ExtractionException) {
            // Fall through to the oEmbed worker (zka's chain order).
        }
        return fetchOembedItem(context.url).toMediaInfo(context.url, "Spotify")
    }

    suspend fun fetchPageItem(url: String): MetaSearchItem {
        val html = fetcher.fetch(url, mapOf("User-Agent" to PAGE_USER_AGENT))
        if (html.isBlank()) {
            throw metaFailure(ExtractionException.ERR_PARSE, "html is empty")
        }
        val rawTitle = metaContent(html, "property", "og:title")
            ?: throw metaFailure(ExtractionException.ERR_PARSE, "extract fail")
        // zka.c.o(): a title containing "Spotify" is cut at the "–".
        val title = if ("Spotify" in rawTitle && "–" in rawTitle) {
            rawTitle.substringBefore("–").trim()
        } else {
            rawTitle
        }
        val artist = when {
            "/show/" in url || "/playlist/" in url || "/artist/" in url -> null
            else -> metaContent(html, "name", "music:musician_description")
                ?: metaContent(html, "property", "og:description")
                    ?.substringBefore("·")?.trim()?.takeIf { it.isNotEmpty() }
        }
        return MetaSearchItem(
            title = title,
            artist = artist,
            coverUrl = metaContent(html, "property", "og:image"),
            kind = "document_meta"
        )
    }

    suspend fun fetchOembedItem(url: String): MetaSearchItem {
        if ("/show/" in url) {
            throw metaFailure(ExtractionException.ERR_PARSE, "show is unsupported")
        }
        val oembedUrl = "https://open.spotify.com/oembed?url=" +
            URLEncoder.encode(url, "UTF-8")
        val body = fetcher.fetch(oembedUrl, mapOf("User-Agent" to OEMBED_USER_AGENT))
        if (body.isBlank()) {
            throw metaFailure(ExtractionException.ERR_PARSE, "extract fail")
        }
        val obj = parseJsonObject(body)
            ?: throw metaFailure(ExtractionException.ERR_PARSE, "extract fail")
        return MetaSearchItem(
            title = obj.str("title"),
            artist = null,
            coverUrl = obj.str("thumbnail_url"),
            kind = "oembed"
        )
    }

    companion object {
        const val ID = "spotify"
        const val PAGE_USER_AGENT =
            "facebookexternalhit/1.1 (+http://www.facebook.com/externalhit_uatext.php)"
        const val OEMBED_USER_AGENT =
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 " +
                "(KHTML, like Gecko) Chrome/127.0.0.0 Safari/537.36"

        /** zka's companion `a.a()`: spotify.link short-link detection. */
        fun isShortLink(url: String): Boolean =
            runCatching { java.net.URI(url.trim()).host }.getOrNull()
                ?.contains("spotify.link") == true
    }
}

// ---------------------------------------------------------------------
// Deezer — o.f52
// ---------------------------------------------------------------------

/**
 * Deezer (`o.f52`, doc 03 §3.3). The typed path
 * (`/(artist|track|playlist|album|show)/\d+`) is dispatched to the
 * public API at `https://api.deezer.com<path>` and parsed per the
 * JSON `type` (f52's qv6 subclasses):
 *  - track: `title`, artist from `contributors` (joined ",") else
 *    `artist.name`, cover from `album.cover`;
 *  - album: `title`, `cover_medium`, artist as track;
 *  - artist: `name` (title and artist), `picture_medium`;
 *  - playlist: `title`, `picture_medium`, artist from `creator.name`.
 * `/show/` paths take the page-scrape fallback (kind `podcast`,
 * `og:title`). An unmatched path fails code 28
 * `"path unsupported: …"`; an empty API body code 6
 * `"api result empty"`; an unknown type code 6 `"unsupported type: …"`.
 * `link.deezer.com` `/s/…` short links are resolved by the original
 * before dispatch; on desktop they take the page-scrape fallback
 * when no redirect resolver is supplied (documented in
 * docs/EXTRACTOR-IMPL.md, Wave K8.1).
 */
class DeezerExtractor(
    private val fetcher: SitePageFetcher,
    bundleProvider: InjectBundleProvider = NoInjectBundles
) : PatternSiteExtractor(
    id = ID,
    injectCode = null,
    hostPatterns = listOf("(?:.*\\.)?deezer.com"),
    pathPatterns = listOf(".*(/(?:artist|track|playlist|album|show)/\\d+)", "/s/\\w+"),
    bundleProvider = bundleProvider
) {
    override suspend fun extract(context: PageContext): ExtractedMediaInfo {
        val uri = runCatching { java.net.URI(context.url.trim()) }.getOrNull()
            ?: throw metaFailure(ExtractionException.ERR_ILLEGAL_ARGUMENT, "url illegal")
        var path = uri.path ?: ""
        if (uri.query != null) path += "?" + uri.query
        if ("/show/" in path) {
            return fetchPageItem(context.url).toMediaInfo(context.url, "Deezer")
        }
        val match = TYPE_PATH_REGEX.matchEntire(path)
            ?: return fetchShortLinkOrFail(context, path)
        val apiPath = match.groupValues[1]
        val body = fetcher.fetch(API_BASE + apiPath, mapOf("User-Agent" to API_USER_AGENT))
        if (body.isBlank()) {
            throw metaFailure(ExtractionException.ERR_PARSE, "api result empty")
        }
        val obj = parseJsonObject(body)
            ?: throw metaFailure(ExtractionException.ERR_PARSE, "api result empty")
        return parseApiItem(obj).toMediaInfo(context.url, "Deezer")
    }

    private suspend fun fetchShortLinkOrFail(
        context: PageContext,
        path: String
    ): ExtractedMediaInfo {
        if (SHORT_LINK_REGEX.matches(path)) {
            return fetchPageItem(context.url).toMediaInfo(context.url, "Deezer")
        }
        throw metaFailure(ExtractionException.ERR_ILLEGAL_ARGUMENT, "path unsupported: $path")
    }

    /** f52.f: the page-scrape fallback (podcast item, og:title). */
    suspend fun fetchPageItem(url: String): MetaSearchItem {
        val html = fetcher.fetch(url, mapOf("User-Agent" to API_USER_AGENT))
        if (html.isBlank()) {
            throw metaFailure(ExtractionException.ERR_PARSE, "html empty")
        }
        val title = metaContent(html, "property", "og:title")
            ?: throw metaFailure(ExtractionException.ERR_PARSE, "html empty")
        return MetaSearchItem(title = title, artist = null, coverUrl = null, kind = "podcast")
    }

    /** Per-type parse of an api.deezer.com response (f52's qv6 subclasses). */
    fun parseApiItem(obj: JsonObject): MetaSearchItem {
        fun contributorsOrArtist(): String? =
            joinedNames(obj.arr("contributors")) ?: obj.obj("artist").str("name")
        return when (val type = obj.str("type")) {
            "track" -> MetaSearchItem(
                title = obj.str("title"),
                artist = contributorsOrArtist(),
                coverUrl = obj.obj("album").str("cover"),
                kind = "track"
            )
            "album" -> MetaSearchItem(
                title = obj.str("title"),
                artist = contributorsOrArtist(),
                coverUrl = obj.str("cover_medium"),
                kind = "album"
            )
            "artist" -> MetaSearchItem(
                title = obj.str("name"),
                artist = obj.str("name"),
                coverUrl = obj.str("picture_medium"),
                kind = "artist"
            )
            "playlist" -> MetaSearchItem(
                title = obj.str("title"),
                artist = obj.obj("creator").str("name"),
                coverUrl = obj.str("picture_medium"),
                kind = "playlist"
            )
            else -> throw metaFailure(
                ExtractionException.ERR_PARSE,
                "unsupported type: ${type ?: obj.obj("error").str("type")}"
            )
        }
    }

    companion object {
        const val ID = "deezer"
        const val API_BASE = "https://api.deezer.com"
        const val API_USER_AGENT =
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 " +
                "(KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36"
        val TYPE_PATH_REGEX = Regex(".*(/(?:artist|track|playlist|album|show)/\\d+)")
        val SHORT_LINK_REGEX = Regex("/s/\\w+")
    }
}

// ---------------------------------------------------------------------
// Tidal — o.z7b
// ---------------------------------------------------------------------

/**
 * Tidal (`o.z7b`, doc 03 §3.3; base `o.uv6`, same pattern semantics).
 * The URL's type/id are matched by
 * `.*/(track|video|album|artist|playlist|upload|mix)/([\w-]+)(?:[/\?].*)?`
 * against the whole URL; the API URL is built per type by `z7b.e`:
 *  - upload → `https://api.tidal.com/v2/upload/open/items/shares/<id>`
 *    (the v2 shares call — no query params);
 *  - artist → `https://tidal.com/v2/artist/<id>?<params>&platform=WEB`;
 *  - track/video/playlist → `https://tidal.com/v1/{tracks|videos|
 *    playlists}/<id>?<params>`;
 *  - album → `https://tidal.com/v1/pages/album?albumId=<id>&<params>`;
 *  - mix → `https://tidal.com/v1/pages/mix?mixId=<id>&<params>`;
 * where `<params>` = `countryCode=<cc>&locale=<locale>&deviceType=
 * BROWSER` (plus `&platform=WEB` for the v2 artist call). Requests
 * carry `Accept: application/json`, the page as `Referer`, a
 * Chrome/127 UA, and — for `tidal.com/v1|v2` URLs — the recovered
 * `x-tidal-token` header (plus the literal `x-tidal-client-version`
 * header for v2). Covers are built by `z7b.c.a`:
 * `https://resources.tidal.com/images/<id with '-'→'/'>/320x320.jpg`.
 * Per-type items follow z7b's qv6 subclasses (title/artist/cover
 * field names quoted in each branch).
 */
class TidalExtractor(
    private val fetcher: SitePageFetcher,
    private val countryCode: () -> String = { "US" },
    private val localeTag: () -> String = { "en_US" },
    bundleProvider: InjectBundleProvider = NoInjectBundles
) : PatternSiteExtractor(
    id = ID,
    injectCode = null,
    hostPatterns = listOf("(?:.*\\.)?tidal.com"),
    pathPatterns = listOf(".*/(track|video|album|artist|playlist|upload|mix)/([\\w-]+)(?:[/\\?].*)?"),
    bundleProvider = bundleProvider
) {
    override suspend fun extract(context: PageContext): ExtractedMediaInfo {
        val match = URL_REGEX.matchEntire(context.url.trim())
            ?: throw metaFailure(ExtractionException.ERR_ILLEGAL_ARGUMENT, "url illegal")
        val type = match.groupValues[1]
        val itemId = match.groupValues[2]
        val apiUrl = apiUrlFor(type, itemId)
        val headers = LinkedHashMap<String, String>()
        headers["Accept"] = "application/json"
        headers["Referer"] = context.url
        headers["User-Agent"] = API_USER_AGENT
        if (apiUrl.startsWith("https://tidal.com/v1") || apiUrl.startsWith("https://tidal.com/v2")) {
            headers["x-tidal-token"] = TIDAL_TOKEN
        }
        if (apiUrl.startsWith("https://tidal.com/v2")) {
            headers["x-tidal-client-version"] = "x-tidal-client-version"
        }
        val body = fetcher.fetch(apiUrl, headers)
        if (body.isBlank()) {
            throw metaFailure(ExtractionException.ERR_PARSE, "api response empty")
        }
        val obj = parseJsonObject(body)
            ?: throw metaFailure(ExtractionException.ERR_PARSE, "api response empty")
        return parseApiItem(type, obj).toMediaInfo(context.url, "Tidal")
    }

    /** z7b.e: the per-type API URL. Unknown types fail code 28. */
    fun apiUrlFor(type: String, itemId: String): String {
        val cc = countryCode()
        val params = "countryCode=$cc&locale=${localeTag()}&deviceType=BROWSER"
        return when (type) {
            "upload" -> "https://api.tidal.com/v2/upload/open/items/shares/$itemId"
            "artist" -> "https://tidal.com/v2/artist/$itemId?$params&platform=WEB"
            "mix" -> "https://tidal.com/v1/pages/mix?mixId=$itemId&$params"
            "album" -> "https://tidal.com/v1/pages/album?albumId=$itemId&$params"
            "track" -> "https://tidal.com/v1/tracks/$itemId?$params"
            "video" -> "https://tidal.com/v1/videos/$itemId?$params"
            "playlist" -> "https://tidal.com/v1/playlists/$itemId?$params"
            else -> throw metaFailure(
                ExtractionException.ERR_ILLEGAL_ARGUMENT, "unsupported type: $type"
            )
        }
    }

    /** Per-type item parse (z7b's qv6 subclasses a–g). */
    fun parseApiItem(type: String, obj: JsonObject): MetaSearchItem {
        return when (type) {
            "track", "video" -> {
                // z7b.f: title; artists[] joined else artist.name;
                // cover from imageId else album.cover.
                val coverId = obj.str("imageId") ?: obj.obj("album").str("cover")
                MetaSearchItem(
                    title = obj.str("title"),
                    artist = joinedNames(obj.arr("artists")) ?: obj.obj("artist").str("name"),
                    coverUrl = coverId?.let { coverUrl(it) },
                    kind = type
                )
            }
            "album" -> {
                // z7b.a: the ALBUM_HEADER module in rows[].modules[];
                // title from the top object, artists/cover from it.
                val header = findModule(obj, "ALBUM_HEADER")
                MetaSearchItem(
                    title = obj.str("title"),
                    artist = header?.obj("album")?.let { joinedNames(it.arr("artists")) },
                    coverUrl = header?.obj("album").str("cover")?.let { coverUrl(it) },
                    kind = "album"
                )
            }
            "artist" -> {
                // z7b.b: item.data → name; cover from
                // selectedAlbumCoverFallback.
                val data = obj.obj("item").obj("data") ?: obj.obj("item") ?: obj
                MetaSearchItem(
                    title = data.str("name"),
                    artist = data.str("name"),
                    coverUrl = data.str("selectedAlbumCoverFallback")?.let { coverUrl(it) },
                    kind = "artist"
                )
            }
            "playlist" -> MetaSearchItem(
                title = obj.str("title"),
                artist = null,
                coverUrl = obj.str("squareImage")?.let { coverUrl(it) },
                kind = "playlist"
            )
            "mix" -> {
                val header = findModule(obj, "MIX_HEADER")
                MetaSearchItem(
                    title = obj.str("title") ?: header.str("title"),
                    artist = null,
                    coverUrl = null,
                    kind = "mix"
                )
            }
            "upload" -> MetaSearchItem(
                title = obj.obj("data").str("name") ?: obj.str("name"),
                artist = obj.obj("data").obj("artist").str("name"),
                coverUrl = null,
                kind = "upload"
            )
            else -> throw metaFailure(ExtractionException.ERR_PARSE, "unsupported type: $type")
        }
    }

    private fun findModule(obj: JsonObject, moduleType: String): JsonObject? {
        val rows = obj.arr("rows") ?: return null
        for (row in rows) {
            val modules = (row as? JsonObject).arr("modules") ?: continue
            for (module in modules) {
                val m = module as? JsonObject ?: continue
                if (m.str("type") == moduleType) return m
            }
        }
        return null
    }

    companion object {
        const val ID = "tidal"
        const val API_USER_AGENT =
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 " +
                "(KHTML, like Gecko) Chrome/127.0.0.0 Safari/537.36"

        /** The client token recovered verbatim in z7b.d (evidence, not a user secret). */
        const val TIDAL_TOKEN = "txNoH4kkV41MfH25"

        val URL_REGEX =
            Regex(".*/(track|video|album|artist|playlist|upload|mix)/([\\w-]+)(?:[/\\?].*)?")

        /** z7b.c.a: the resources.tidal.com cover URL shape. */
        fun coverUrl(imageId: String): String =
            "https://resources.tidal.com/images/${imageId.replace("-", "/")}/320x320.jpg"
    }
}
