package com.snaptube.desktop.extractor

import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.model.FormatOption
import com.snaptube.desktop.model.MediaKind
import kotlinx.serialization.json.JsonObject
import org.w3c.dom.Element
import org.xml.sax.InputSource
import java.io.StringReader
import java.net.URI
import java.net.URLDecoder
import javax.xml.parsers.DocumentBuilderFactory

/**
 * Wave K8.1 — the two unconditional native legs of doc 03 §3.4 with
 * real page parsing: `o.g0c` (VK) and `o.ps7` (OK.ru). Both run
 * behind the injectable [SitePageFetcher] seam (Ktor in the shipped
 * construction, fixtures in tests — no real network in tests). The
 * originals parse with Jsoup / DocumentBuilder; the desktop has no
 * Jsoup, so VK uses a structural regex scrape of the same elements
 * and OK.ru keeps the original's DocumentBuilder MPD parse.
 */

// ---------------------------------------------------------------------
// VK — o.g0c
// ---------------------------------------------------------------------

/**
 * VK (`o.g0c`, doc 03 §3.4): `SiteInjectCode.VK` plus a real native
 * leg. `c(url, map)` fetches the page with the caller's cookie/UA,
 * parses `<video>`/`<source>` tags, poster → thumbnail, title from
 * the `.vv_summary` element, and quality from `\.(\d+)\.mp4`
 * (`f()` → `"<n>P"`). A source becomes a format only when its file
 * extension is `mp4` and its `type` is `video/mp4` (`d()`).
 *
 * The hard-coded special-case id
 * `5b2a8728-d737-4f24-a37e-5202d067c7d1` in the URL routes to `e(url)`:
 * the `data` query parameter is a JSON object `{title, file}` that
 * becomes a single format. Without a `<video>` element the original
 * recurses into a `vv_inline_video` iframe or a `.pi_medias` video
 * link; both recursions are modelled (depth-bounded).
 */
class VkExtractor(
    private val fetcher: SitePageFetcher,
    bundleProvider: InjectBundleProvider = NoInjectBundles
) : PatternSiteExtractor(
    id = ID,
    injectCode = SiteInjectCode.VK,
    hostPatterns = listOf("m.vk.com", "vk.com"),
    pathPatterns = listOf(
        "/video.*\\d*_\\d*(\\?.*)?",
        "/wall-?\\d+_\\d+(\\?.*)?",
        "/video_ext.php(\\?.*)?",
        "/.*\\.mp3(\\?.*)?"
    ),
    bundleProvider = bundleProvider
) {
    override suspend fun extract(context: PageContext): ExtractedMediaInfo {
        val userAgent = context.extras["userAgent"]?.takeIf { it.isNotEmpty() }
            ?: DEFAULT_USER_AGENT
        val cookie = context.extras["cookie"]?.takeIf { it.isNotEmpty() }
            ?: context.extras["Cookie"]
        return extractPage(context.url, userAgent, cookie, depth = 0)
            .copy(url = context.url, sourceSite = "VK", extractorType = ID)
    }

    private suspend fun extractPage(
        url: String,
        userAgent: String,
        cookie: String?,
        depth: Int
    ): ExtractedMediaInfo {
        if (url.contains(SPECIAL_CASE_ID)) return extractSpecialCase(url)
        val headers = LinkedHashMap<String, String>()
        headers["User-Agent"] = userAgent
        if (!cookie.isNullOrEmpty()) headers["Cookie"] = cookie
        val html = fetcher.fetch(url, headers)
        return parsePage(html, url, userAgent, cookie, depth)
    }

    /** g0c.e: the special-case `data`-parameter JSON path. */
    fun extractSpecialCase(url: String): ExtractedMediaInfo {
        val query = runCatching { URI(url).rawQuery }.getOrNull()
            ?: throw IllegalArgumentException("url $url doesn't have data parameter")
        val dataParam = query.split("&").firstNotNullOfOrNull { part ->
            if (part.startsWith("data=")) {
                URLDecoder.decode(part.removePrefix("data="), "UTF-8")
            } else {
                null
            }
        } ?: throw IllegalArgumentException("url $url doesn't have data parameter")
        val obj = parseJsonObject(dataParam)
            ?: throw IllegalArgumentException("wrong data format")
        val title = obj.str("title") ?: ""
        val file = obj.str("file") ?: ""
        val format = FormatOption(
            formatId = file,
            title = title,
            group = MediaKind.VIDEO,
            container = file.substringAfterLast('.', ""),
            downloadUrl = file,
            playUrl = file,
            mimeType = "video/mp4"
        )
        return ExtractedMediaInfo(
            url = url,
            title = title,
            sourceSite = "VK",
            extractorType = ID,
            allFormats = listOf(format),
            directPlayUrl = file
        )
    }

    /** g0c.c's page parse (Jsoup position — structural scrape of the same tags). */
    suspend fun parsePage(
        html: String,
        url: String,
        userAgent: String,
        cookie: String?,
        depth: Int = 0
    ): ExtractedMediaInfo {
        val title = Regex(
            "<[^>]*class=\"[^\"]*vv_summary[^\"]*\"[^>]*>(.*?)</[^>]+>",
            setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL)
        ).find(html)?.groupValues?.get(1)?.let { stripTags(it).trim() }

        val videoTag = Regex(
            "<video\\b[^>]*>", RegexOption.IGNORE_CASE
        ).find(html)
        if (videoTag != null) {
            val poster = attrValue(videoTag.value, "poster")
            val videoBody = html.substring(
                videoTag.range.last,
                (html.indexOf("</video>", videoTag.range.last).takeIf { it >= 0 }
                    ?: minOf(html.length, videoTag.range.last + 8192))
            )
            val formats = Regex("<source\\b[^>]*>", RegexOption.IGNORE_CASE)
                .findAll(videoBody)
                .mapNotNull { sourceFormat(it.value) }
                .toList()
            return ExtractedMediaInfo(
                url = url,
                title = title ?: "",
                thumbnailUrl = poster ?: "",
                sourceSite = "VK",
                extractorType = ID,
                allFormats = formats,
                directPlayUrl = formats.firstOrNull()?.downloadUrl
            )
        }

        if (depth < MAX_RECURSION_DEPTH) {
            // iframe.vv_inline_video recursion (g0c.c's iframe loop).
            for (iframe in Regex("<iframe\\b[^>]*>", RegexOption.IGNORE_CASE).findAll(html)) {
                val className = attrValue(iframe.value, "class") ?: ""
                val src = attrValue(iframe.value, "src") ?: continue
                if (className == "vv_inline_video" && src.isNotEmpty()) {
                    val resolved = if (src.startsWith("//")) "https:$src" else src
                    if (test(resolved)) {
                        return extractPage(resolved, userAgent, cookie, depth + 1)
                    }
                }
            }
            // .pi_medias a[href^=/video] fallback.
            val mediaLink = Regex(
                "<a\\b[^>]*href=\"(/video[^\"]*)\"",
                RegexOption.IGNORE_CASE
            ).find(html)?.groupValues?.get(1)
            if (!mediaLink.isNullOrEmpty()) {
                val base = runCatching { URI(url) }.getOrNull()
                val resolved = if (base != null) {
                    "${base.scheme}://${base.host}$mediaLink"
                } else {
                    mediaLink
                }
                return extractPage(resolved, userAgent, cookie, depth + 1)
            }
        }
        throw ExtractionException(
            ExtractError.NO_VIDEO,
            ExtractionException.ERR_PARSE,
            "vk: no <video> element found on page"
        )
    }

    /** g0c.d: a `<source>` becomes a format only for mp4 / video/mp4. */
    fun sourceFormat(sourceTag: String): FormatOption? {
        val src = attrValue(sourceTag, "src") ?: return null
        val type = attrValue(sourceTag, "type")
        val ext = src.substringBefore("?").substringAfterLast('.', "")
        if (ext != "mp4" || type != "video/mp4") return null
        val alias = qualityOf(src)
        return FormatOption(
            formatId = src,
            title = alias ?: src,
            group = MediaKind.VIDEO,
            container = "mp4",
            resolution = alias ?: "",
            height = alias?.removeSuffix("P")?.toIntOrNull() ?: 0,
            downloadUrl = src,
            playUrl = src,
            mimeType = "video/mp4"
        )
    }

    companion object {
        const val ID = "vk"
        const val SPECIAL_CASE_ID = "5b2a8728-d737-4f24-a37e-5202d067c7d1"
        const val DEFAULT_USER_AGENT =
            "Mozilla/5.0 (Linux;  Android 6.0; Nexus 5 Build/MRA58N) AppleWebKit/537.36 " +
                "(KHTML, like Gecko) Version/4.0 Chrome/79.0.3945.116 Mobile Safari/537.36"
        private const val MAX_RECURSION_DEPTH = 3
        private val QUALITY_REGEX = Regex("\\.(\\d+)\\.mp4")

        /** g0c.f: `\.(\d+)\.mp4` → `"<n>P"`, null when absent. */
        fun qualityOf(fileUrl: String): String? =
            QUALITY_REGEX.find(fileUrl)?.groupValues?.get(1)?.let { "${it}P" }

        internal fun attrValue(tag: String, name: String): String? =
            Regex(
                "$name\\s*=\\s*\"([^\"]*)\"|$name\\s*=\\s*'([^']*)'",
                RegexOption.IGNORE_CASE
            ).find(tag)?.let { htmlUnescape(it.groupValues[1].ifEmpty { it.groupValues[2] }) }

        internal fun stripTags(html: String): String =
            htmlUnescape(Regex("<[^>]+>").replace(html, ""))
    }
}

// ---------------------------------------------------------------------
// OK.ru — o.ps7
// ---------------------------------------------------------------------

/**
 * OK.ru (`o.ps7`, doc 03 §3.4): `SiteInjectCode.OKRU` plus native
 * parsing. `extract()` matches the page URL against
 * `https?://(?:.*\.)?ok\.ru/video/(.*)$` (no match →
 * `"url matcher failed."`) and fetches
 * `https://ok.ru/videoembed/<id>`; `c()` reads the
 * `div[data-module=OKVideo]` `data-options` attribute → `flashvars`
 * → `metadata` JSON, whose `movie` object gives title / duration /
 * poster. Formats come from `d()`: when the metadata carries
 * `metadataEmbedded`, that value is a DASH MPD parsed with
 * DocumentBuilder — each `Representation` (height + mimeType) +
 * `BaseURL` becomes a format (`e()`); otherwise the `videos` array
 * is used (`f()`).
 */
class OkRuExtractor(
    private val fetcher: SitePageFetcher,
    bundleProvider: InjectBundleProvider = NoInjectBundles
) : PatternSiteExtractor(
    id = ID,
    injectCode = SiteInjectCode.OKRU,
    hostPatterns = listOf("(?:.*\\.)?ok\\.ru"),
    pathPatterns = listOf("/video/\\d+", "/dk?.*st\\.mvId=\\d+.*"),
    bundleProvider = bundleProvider
) {
    override suspend fun extract(context: PageContext): ExtractedMediaInfo {
        val matcher = URL_ID_REGEX.find(context.url)
            ?: throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_UNKNOWN,
                "url matcher failed."
            )
        val embedUrl = "https://ok.ru/videoembed/" + matcher.groupValues[1]
        return extractEmbed(embedUrl).copy(url = context.url)
    }

    /** ps7.c: fetch + parse the videoembed page. */
    suspend fun extractEmbed(embedUrl: String): ExtractedMediaInfo {
        val html = fetcher.fetch(embedUrl, mapOf("User-Agent" to USER_AGENT))
        val optionsAttr = Regex(
            "<div[^>]*data-module\\s*=\\s*\"OKVideo\"[^>]*>",
            RegexOption.IGNORE_CASE
        ).find(html)?.value?.let { VkExtractor.attrValue(it, "data-options") }
            // Fallback: the attribute anywhere in the document (the
            // value is entity-escaped in the page, so a raw scan is safe).
            ?: Regex("data-options\\s*=\\s*\"([^\"]*)\"", RegexOption.IGNORE_CASE)
                .find(html)?.groupValues?.get(1)?.let { htmlUnescape(it) }
            ?: throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_PARSE,
                "ok.ru: OKVideo data-options not found"
            )
        val options = parseJsonObject(optionsAttr)
            ?: throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_JSON_EXCEPTION,
                "ok.ru: data-options is not JSON"
            )
        val metadataText = options.obj("flashvars").str("metadata")
            ?: throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_JSON_EXCEPTION,
                "ok.ru: flashvars.metadata missing"
            )
        val metadata = parseJsonObject(metadataText)
            ?: throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_JSON_EXCEPTION,
                "ok.ru: metadata is not JSON"
            )
        return parseMetadata(embedUrl, metadata)
    }

    /** ps7.c/d: movie fields + the format list. */
    fun parseMetadata(pageUrl: String, metadata: JsonObject): ExtractedMediaInfo {
        val formats = if (metadata.containsKey("metadataEmbedded")) {
            parseMpdFormats(pageUrl, metadata)
        } else {
            parseVideosFormats(pageUrl, metadata)
        }
        val movie = metadata.obj("movie")
        return ExtractedMediaInfo(
            url = pageUrl,
            title = movie.str("title") ?: "",
            thumbnailUrl = movie.str("poster") ?: "",
            durationSec = movie.str("duration")?.toLongOrNull() ?: 0,
            sourceSite = "OK.ru",
            extractorType = ID,
            allFormats = formats,
            directPlayUrl = formats.firstOrNull()?.downloadUrl
        )
    }

    /** ps7.e: the DASH MPD in `metadataEmbedded` → one format per Representation. */
    fun parseMpdFormats(pageUrl: String, metadata: JsonObject): List<FormatOption> {
        val mpd = metadata.str("metadataEmbedded")
            ?: return emptyList()
        val factory = DocumentBuilderFactory.newInstance()
        factory.isNamespaceAware = false
        runCatching { factory.setFeature("http://apache.org/xml/features/disallow-doctype-decl", true) }
        val document = factory.newDocumentBuilder()
            .parse(InputSource(StringReader(mpd)))
        val representations = document.getElementsByTagName("Representation")
        val formats = mutableListOf<FormatOption>()
        for (i in 0 until representations.length) {
            val element = representations.item(i) as Element
            val alias = element.getAttribute("height") + " P"
            val mimeType = element.getAttribute("mimeType")
            val ext = if (!mimeType.isNullOrBlank()) {
                val parts = mimeType.trim().split("/")
                if (parts.size == 2) parts[1] else mimeType
            } else {
                "mp4"
            }
            val baseUrls = element.getElementsByTagName("BaseURL")
            if (baseUrls.length == 0) continue
            val baseUrl = baseUrls.item(0).textContent
            formats += FormatOption(
                formatId = baseUrl,
                title = alias,
                group = MediaKind.VIDEO,
                container = ext,
                resolution = alias,
                height = element.getAttribute("height").toIntOrNull() ?: 0,
                downloadUrl = baseUrl,
                playUrl = baseUrl,
                mimeType = mimeType?.takeIf { it.isNotBlank() } ?: "video/$ext",
                headers = mapOf("User-Agent" to listOf(USER_AGENT))
            )
        }
        return formats
    }

    /** ps7.f: the `videos` array fallback. */
    fun parseVideosFormats(pageUrl: String, metadata: JsonObject): List<FormatOption> {
        val videos = metadata.arr("videos") ?: return emptyList()
        return videos.mapNotNull { entry ->
            val obj = entry as? JsonObject ?: return@mapNotNull null
            val url = obj.str("url")?.takeIf { it.isNotEmpty() } ?: return@mapNotNull null
            val name = obj.str("name")?.takeIf { it.isNotEmpty() } ?: "mp4"
            FormatOption(
                formatId = url,
                title = name.uppercase(),
                group = MediaKind.VIDEO,
                container = "mp4",
                resolution = name.uppercase(),
                downloadUrl = url,
                playUrl = url,
                mimeType = "video/mp4",
                headers = mapOf("User-Agent" to listOf(USER_AGENT))
            )
        }
    }

    companion object {
        const val ID = "okru"
        const val USER_AGENT =
            "Mozilla/5.0 (Linux; Android 10.0.0; Nexus 7P Build/OPP3.670518.006) " +
                "AppleWebKit/537.36 (KHTML, like Gecko) Chrome/104.0.5112.79 Mobile Safari/537.36"
        val URL_ID_REGEX = Regex("https?://(?:.*\\.)?ok\\.ru/video/(.*)$")
    }
}
