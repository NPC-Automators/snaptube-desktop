package com.snaptube.desktop.extractor

import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.model.FormatOption
import com.snaptube.desktop.model.MediaKind
import java.net.URI

/**
 * Wave K8.1 — the remaining extractors of doc 03: the `o5c` pair
 * (TikTok/Twitter), the `jw5` LOCAL_BUNDLE catch-all, the inject-only
 * stubs (h1d/s65), the JS-bridge marker (yca), the sniffer carrier
 * (tea), the three re-dispatch neighbours (ef4/c1d/ff4), the gated
 * movie/TV extractor (d37 + t27), and the registry factory that
 * assembles them in the original PluginProvider order (doc 03 §3).
 */

// ---------------------------------------------------------------------
// TikTok / Twitter — o.c8b / o.pob (the o5c pair, doc 03 §3.1)
// ---------------------------------------------------------------------

/**
 * TikTok (`o.c8b`): exactly `o5c(SiteInjectCode.TIKTOK, impl.z)` —
 * extraction runs through the legacy-engine adapter flow; the
 * delegate's rule table is unrecovered (doc 03 §6.2), so the shipped
 * delegate is the honest [AbsentLegacyDelegate].
 */
class TikTokExtractor(
    delegate: LegacyVideoExtractorDelegate = AbsentLegacyDelegate("tiktok"),
    jsVideoMultiParseEnabled: () -> Boolean = { false },
    bundleProvider: InjectBundleProvider = NoInjectBundles
) : LegacyAdapterExtractor(
    id = ID,
    injectCode = SiteInjectCode.TIKTOK,
    delegate = delegate,
    jsVideoMultiParseEnabled = jsVideoMultiParseEnabled,
    bundleProvider = bundleProvider
) {
    companion object { const val ID = "tiktok" }
}

/**
 * Twitter / X (`o.pob`): exactly `o5c(SiteInjectCode.TWITTER,
 * impl.a0)`. Registry position is late (second-to-last), so Twitter
 * URLs first pass every earlier extractor's host matching.
 */
class TwitterExtractor(
    delegate: LegacyVideoExtractorDelegate = AbsentLegacyDelegate("twitter"),
    jsVideoMultiParseEnabled: () -> Boolean = { false },
    bundleProvider: InjectBundleProvider = NoInjectBundles
) : LegacyAdapterExtractor(
    id = ID,
    injectCode = SiteInjectCode.TWITTER,
    delegate = delegate,
    jsVideoMultiParseEnabled = jsVideoMultiParseEnabled,
    bundleProvider = bundleProvider
) {
    companion object { const val ID = "twitter" }
}

// ---------------------------------------------------------------------
// LOCAL_BUNDLE catch-all — o.jw5 (doc 03 §3.2)
// ---------------------------------------------------------------------

/**
 * Seam for jw5's legacy-manager front-end: the bundled legacy
 * extractors' rule set (host/URL matching) plus the manager dispatch.
 * The bundled `impl.*` rule tables are documented-unrecovered
 * (doc 03 §6.2); the desktop default is [AbsentLegacyBundleDelegate].
 */
interface LegacyBundleDelegate {
    fun hostMatches(url: String): Boolean
    fun isUrlSupported(url: String): Boolean
    suspend fun extract(url: String, extras: Map<String, String>): ExtractedMediaInfo
}

/** Desktop default: the legacy bundle is absent — claims nothing, extracts nothing. */
object AbsentLegacyBundleDelegate : LegacyBundleDelegate {
    override fun hostMatches(url: String): Boolean = false
    override fun isUrlSupported(url: String): Boolean = false
    override suspend fun extract(url: String, extras: Map<String, String>): ExtractedMediaInfo {
        throw ExtractionException(
            ExtractError.NOT_SUPPORTED,
            ExtractionException.ERR_EXTRACTOR_STRATEGY,
            "legacy LOCAL_BUNDLE engine is absent on this platform " +
                "(its bundled rule tables are unrecovered — doc 03 §6.2)"
        )
    }
}

/**
 * The LOCAL_BUNDLE catch-all (`o.jw5`): a y9a with null patterns that
 * OVERRIDES host/URL matching with the legacy manager's rule-based
 * statics. `extract()` dispatches through the legacy manager and
 * converts via o5c's statics; its error remap preserves codes ≥ 100
 * and code 12 (see [remapBundleErrorCode]). `g(ctx)` pre-seeds
 * cookie + UA for the marquee cookie-assisted sites in
 * [COOKIE_SEED_MARKERS] (host exactly `x.com` for X) — modelled by
 * [needsCookieSeed].
 */
class LocalBundleExtractor(
    private val bundleDelegate: LegacyBundleDelegate = AbsentLegacyBundleDelegate,
    bundleProvider: InjectBundleProvider = NoInjectBundles
) : PatternSiteExtractor(
    id = ID,
    injectCode = SiteInjectCode.LOCAL_BUNDLE,
    hostPatterns = null,
    pathPatterns = null,
    bundleProvider = bundleProvider
) {
    override fun hostMatches(url: String): Boolean = bundleDelegate.hostMatches(url)

    override fun isUrlSupported(url: String): Boolean = bundleDelegate.isUrlSupported(url)

    override suspend fun extract(context: PageContext): ExtractedMediaInfo {
        val extras = LinkedHashMap<String, String>(context.extras)
        return try {
            bundleDelegate.extract(context.url, extras)
        } catch (e: LegacyExtractException) {
            throw ExtractionException(
                ExtractError.OTHER,
                remapBundleErrorCode(e),
                e.message ?: "legacy bundle extract failed",
                e
            )
        }
    }

    companion object {
        const val ID = "local_bundle"

        /** jw5.g's cookie-seed URL markers (substring matches). */
        val COOKIE_SEED_MARKERS: List<String> = listOf(
            "animeflv.net", "animeflv.one", "animeyt.tv", "pornhub.com",
            "instagram.com", "twitter.com"
        )

        /** jw5.g: cookie+UA are pre-seeded for the marquee sites (x.com by exact host). */
        fun needsCookieSeed(url: String): Boolean {
            if (COOKIE_SEED_MARKERS.any { url.contains(it) }) return true
            val host = runCatching { URI(url.trim()).host }.getOrNull()
            return host == "x.com"
        }
    }
}

// ---------------------------------------------------------------------
// Inject-only stubs + marker + carrier (doc 03 §3.4 / §3.5)
// ---------------------------------------------------------------------

/**
 * YoVideo / YeVideo (`o.h1d`): inject-only stub. Claims its hosts so
 * the WebView layer runs the `GENERAL` inject bundle; `extract()`
 * throws NOT_SUPPORTED — there is no native extraction. (The
 * original throws the pluginlib `ExtractionException(ExtractError.
 * NOT_SUPPORTED)`, which carries no integer code; the desktop's
 * merged exception requires one, so ERR_UNKNOWN (0) stands in for
 * "no code", per the K7-B6 precedent in `YtDlpService.extractInfo`.)
 */
class YoVideoExtractor(
    bundleProvider: InjectBundleProvider = NoInjectBundles
) : PatternSiteExtractor(
    id = ID,
    injectCode = SiteInjectCode.GENERAL,
    hostPatterns = listOf("(?:.*\\.)?yovideo\\.in", "(?:.*\\.)?yevideo\\.com"),
    pathPatterns = null,
    bundleProvider = bundleProvider
) {
    override suspend fun extract(context: PageContext): ExtractedMediaInfo {
        throw ExtractionException(
            ExtractError.NOT_SUPPORTED,
            ExtractionException.ERR_UNKNOWN,
            "yovideo extraction is inject-only (GENERAL bundle); no native extraction"
        )
    }

    companion object { const val ID = "yovideo" }
}

/**
 * SnapTube's own domains (`o.yca`): the JS-bridge marker. Claims the
 * own-domain hosts (and any URL carrying `needSnaptubeJsBridge=true`),
 * `isUrlSupported` is always false, and `extract()` throws
 * NOT_SUPPORTED — it flags own-site pages for the SnapTube JS bridge
 * in the browser layer and never extracts.
 */
class SnaptubeDomainExtractor(
    bundleProvider: InjectBundleProvider = NoInjectBundles
) : PatternSiteExtractor(
    id = ID,
    injectCode = SiteInjectCode.SNAPTUBE,
    hostPatterns = listOf(
        "(?:.*\\.)?snaptubeapp\\.com", "(?:.*\\.)?snaptubevideo\\.com",
        "(?:.*\\.)?snaptube\\.in", "(?:.*\\.)?getsnap\\.link",
        "(?:.*\\.)?snappea\\.com", "(?:.*\\.)?mobiuhome\\.com",
        "(?:.*\\.)?snapgoto\\.com", "(?:.*\\.)?enjoysapce\\.com",
        "(?:.*\\.)?funsapce\\.com", "(?:.*\\.)?oursitemap\\.com",
        "(?:.*\\.)?larkgame\\.com", "(?:.*\\.)?ilarkgame\\.com",
        "(?:.*\\.)?ularkgame\\.com", "(?:.*\\.)?lark2game\\.com",
        "(?:.*\\.)?lark4game\\.com", "100\\.64\\.5\\.\\d+"
    ),
    pathPatterns = listOf(".*"),
    bundleProvider = bundleProvider
) {
    override fun hostMatches(url: String): Boolean =
        super.hostMatches(url) || url.contains(JS_BRIDGE_MARKER)

    override fun isUrlSupported(url: String): Boolean = false

    override suspend fun extract(context: PageContext): ExtractedMediaInfo {
        throw ExtractionException(
            ExtractError.NOT_SUPPORTED,
            ExtractionException.ERR_UNKNOWN,
            "snaptube own-domain marker: flags the JS bridge, never extracts"
        )
    }

    companion object {
        const val ID = "snaptube"
        const val JS_BRIDGE_MARKER = "needSnaptubeJsBridge=true"
    }
}

/**
 * IndiaMoviePro (`o.s65`): inject-only stub whose `extract()` returns
 * null in the original — bundle-only like h1d. The desktop's typed
 * [SiteExtractor] cannot return null, so [extractOrNull] carries the
 * original's exact behaviour (always null) and [extract] translates
 * a null result into the registry-level NOT_SUPPORTED failure,
 * documented here and in docs/EXTRACTOR-IMPL.md (Wave K8.1).
 */
class IndiaMovieProExtractor(
    bundleProvider: InjectBundleProvider = NoInjectBundles
) : PatternSiteExtractor(
    id = ID,
    injectCode = SiteInjectCode.INDIAMOVIEPRO,
    hostPatterns = listOf("www.indianmoviepro.com"),
    pathPatterns = listOf(".*\\.html"),
    bundleProvider = bundleProvider
) {
    /** The original s65.extract(): returns null, always. */
    suspend fun extractOrNull(context: PageContext): ExtractedMediaInfo? = null

    override suspend fun extract(context: PageContext): ExtractedMediaInfo {
        extractOrNull(context)?.let { return it }
        throw ExtractionException(
            ExtractError.NOT_SUPPORTED,
            ExtractionException.ERR_UNKNOWN,
            "indiamoviepro extract returns null in the original (bundle-only)"
        )
    }

    companion object { const val ID = "indiamoviepro" }
}

/**
 * The video-sniffer pseudo-extractor (`o.tea`): a carrier for the
 * generic sniffing JS. Its `hostMatches` is a single equality — the
 * URL must equal the detect-video-v2.js URL — identifying it to the
 * WebView layer so the `SNIFF_VIDEO` bundle is injected into
 * arbitrary pages. `extract()` throws the coded
 * `ExtractException(29, "")` (ERR_UNSUPPORTED_OPERATION).
 */
class SnifferCarrierExtractor(
    bundleProvider: InjectBundleProvider = NoInjectBundles
) : PatternSiteExtractor(
    id = ID,
    injectCode = SiteInjectCode.SNIFF_VIDEO,
    hostPatterns = null,
    pathPatterns = null,
    bundleProvider = bundleProvider
) {
    override fun hostMatches(url: String): Boolean = url == DETECT_VIDEO_URL

    override suspend fun extract(context: PageContext): ExtractedMediaInfo {
        throw ExtractionException(
            ExtractError.OTHER,
            ExtractionException.ERR_UNSUPPORTED_OPERATION,
            ""
        )
    }

    companion object {
        const val ID = "sniff_video"
        const val DETECT_VIDEO_URL =
            "https://2bb6498bd14bff2dfe1f7d05b871d80e.com/static/js/detect-video-v2.js"
    }
}

// ---------------------------------------------------------------------
// The re-dispatch neighbours (doc 03 §3.6)
// ---------------------------------------------------------------------

/**
 * Google video search (`o.ef4`, wrapping the YouTube extractor):
 * hosts `google.com`, paths `/search?…(&ibp=video&|vid:)…`. The
 * video id is first read from the search URL itself
 * (`.*vid:(\w+),.*` → the YouTube watch URL); otherwise the search
 * page is scraped for the first `div[data-curl]`, whose target must
 * be a YouTube URL (else code 6 `"site unsupported: …"`; empty HTML
 * code 5; IOException code 14 `"download html fail"`). The resolved
 * URL is re-dispatched to the wrapped YouTube extractor.
 */
class GoogleVideoSearchExtractor(
    private val youtube: SiteExtractor,
    private val fetcher: SitePageFetcher,
    bundleProvider: InjectBundleProvider = NoInjectBundles
) : PatternSiteExtractor(
    id = ID,
    injectCode = null,
    hostPatterns = listOf("(?:www\\.)?google.com"),
    pathPatterns = listOf("/search\\?.*(?:&ibp=video&|vid:).*"),
    bundleProvider = bundleProvider
) {
    /** ef4's isUrlSupported override: path+query+FRAGMENT full-match. */
    override fun isUrlSupported(url: String): Boolean {
        val patterns = pathRegexes ?: return false
        val uri = runCatching { URI(url.trim()) }.getOrNull() ?: return false
        var path = uri.path ?: return false
        if (uri.query != null) path += "?" + uri.query
        if (uri.fragment != null) path += "#" + uri.fragment
        return patterns.any { it.matches(path) }
    }

    override suspend fun extract(context: PageContext): ExtractedMediaInfo {
        val youtubeUrl = resolveYouTubeUrl(context.url)
            ?: throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_PARSE,
                "youtube url not found"
            )
        return youtube.extract(context.copy(url = youtubeUrl))
    }

    /** ef4.f/g: URL-embedded vid first, then the data-curl scrape. */
    suspend fun resolveYouTubeUrl(url: String): String? {
        VID_REGEX.matchEntire(url)?.groupValues?.get(1)
            ?.takeIf { it.isNotEmpty() }
            ?.let { return youtubeWatchUrl(it) }
        val html = try {
            fetcher.fetch(url, emptyMap())
        } catch (e: java.io.IOException) {
            throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_NETWORK_IO_EXCEPTION,
                "download html fail",
                e
            )
        }
        if (html.isBlank()) {
            throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_INVALID_HTML,
                "html is empty"
            )
        }
        val curl = Regex("data-curl\\s*=\\s*\"([^\"]*)\"|data-curl\\s*=\\s*'([^']*)'")
            .find(html)?.let { it.groupValues[1].ifEmpty { it.groupValues[2] } }
        if (curl.isNullOrEmpty()) return null
        if (isYouTubeUrl(curl)) return curl
        throw ExtractionException(
            ExtractError.OTHER,
            ExtractionException.ERR_PARSE,
            "site unsupported: $curl"
        )
    }

    companion object {
        const val ID = "google_video_search"
        val VID_REGEX = Regex(".*vid:(\\w+),.*")

        fun youtubeWatchUrl(videoId: String): String =
            "https://www.youtube.com/watch?v=$videoId"

        fun isYouTubeUrl(url: String): Boolean {
            val host = runCatching { URI(url.trim()).host?.lowercase() }.getOrNull()
                ?: return false
            return host == "youtu.be" || host == "youtube.com" ||
                host.endsWith(".youtube.com")
        }
    }
}

/**
 * The YMusicApp shim (`o.c1d`, wrapping the YouTube extractor): the
 * host regex is matched against the whole URL (case-insensitive);
 * a watch URL's `v=` parameter becomes a YouTube video id and the
 * wrapped extractor runs on the watch URL. Anything else fails with
 * `ExtractException(1, "youtube video id not found")`.
 */
class YMusicShimExtractor(
    private val youtube: SiteExtractor,
    bundleProvider: InjectBundleProvider = NoInjectBundles
) : PatternSiteExtractor(
    id = ID,
    injectCode = null,
    hostPatterns = null,
    pathPatterns = null,
    bundleProvider = bundleProvider
) {
    override fun hostMatches(url: String): Boolean = HOST_REGEX.containsMatchIn(url)

    /** c1d.c: the watch-URL `v=` capture → the YouTube watch URL (m9d.b). */
    fun youTubeUrlFor(url: String): String? =
        WATCH_REGEX.find(url)?.groupValues?.get(1)
            ?.let { GoogleVideoSearchExtractor.youtubeWatchUrl(it) }

    fun isUrlSupportedShim(url: String): Boolean {
        val youtubeUrl = youTubeUrlFor(url) ?: return false
        return youtube.hostMatches(youtubeUrl)
    }

    override suspend fun extract(context: PageContext): ExtractedMediaInfo {
        val youtubeUrl = youTubeUrlFor(context.url)
            ?: throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_INVALID_URL,
                "youtube video id not found"
            )
        return youtube.extract(context.copy(url = youtubeUrl))
    }

    companion object {
        const val ID = "ymusic"
        val HOST_REGEX = Regex(
            "^https?://(?:www\\.)?ymusicapp\\.com(?:[:/?#]|$)",
            RegexOption.IGNORE_CASE
        )
        val WATCH_REGEX = Regex(
            "^https?://(?:www\\.)?ymusicapp\\.com/watch/?\\?(?:[^#]*&)?v=([^&#]+)",
            RegexOption.IGNORE_CASE
        )
    }
}

/**
 * The share.google resolver (`o.ff4`, wrapping an ExtractorWrapper
 * over the registry-so-far): resolves the share link through its
 * redirect (the [RedirectResolver] seam; `nq4.g` in the original)
 * and re-dispatches the resolved URL through the wrapped registry.
 * No redirect / a redirect back to share.google fails code 1
 * `"redirect url fail"`; a resolved URL no earlier extractor claims
 * produces the synthetic single format of ff4.c — tag `"route"`,
 * alias `"ROUTE"`, mime `text/plain`, size 1.
 */
class ShareGoogleExtractor(
    private val redispatch: suspend (url: String, context: PageContext) -> ExtractedMediaInfo?,
    private val resolver: RedirectResolver?,
    bundleProvider: InjectBundleProvider = NoInjectBundles
) : PatternSiteExtractor(
    id = ID,
    injectCode = null,
    hostPatterns = listOf("share.google"),
    pathPatterns = listOf("/[^\\/]+"),
    bundleProvider = bundleProvider
) {
    override suspend fun extract(context: PageContext): ExtractedMediaInfo {
        val resolve = resolver ?: throw ExtractionException(
            ExtractError.OTHER,
            ExtractionException.ERR_INVALID_URL,
            "redirect url fail"
        )
        val target = resolve.resolve(context.url)
        if (target.isNullOrEmpty() || target == context.url ||
            (runCatching { URI(target).host }.getOrNull()?.contains("share.google") == true)
        ) {
            throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_INVALID_URL,
                "redirect url fail"
            )
        }
        redispatch(target, context)?.let { return it }
        return routeResult(context.url, target, target)
    }

    /** ff4.c: the synthetic "route" result. */
    fun routeResult(source: String, title: String, targetUrl: String): ExtractedMediaInfo {
        val format = FormatOption(
            formatId = "route",
            title = "ROUTE",
            group = MediaKind.VIDEO,
            container = "text/plain",
            downloadUrl = targetUrl,
            playUrl = targetUrl,
            mimeType = "text/plain",
            estimatedBytes = 1
        )
        return ExtractedMediaInfo(
            url = source,
            title = title,
            sourceSite = "share.google",
            extractorType = ID,
            allFormats = listOf(format),
            directPlayUrl = targetUrl
        )
    }

    companion object { const val ID = "share_google" }
}

// ---------------------------------------------------------------------
// Movie/TV — o.d37 + o.t27 (doc 03 §3.5, gated by un4.k)
// ---------------------------------------------------------------------

/** One sniff outcome (the original's `sea`): media URL + headers, or an error. */
data class SniffResult(
    val mediaUrl: String?,
    val headers: Map<String, String>,
    val error: Throwable?
)

/**
 * The background-WebView sniffer seam (`o.t27`). The original owns a
 * lazily created WebView whose client watches requests for a playable
 * media URL (decisions delegated to `MovieTvParseHelper.B`); a 403 on
 * the page URL fails `"sniff request forbidden, statusCode=403"`,
 * and the wait is bounded at 10 s — `"sniff timeout after 10s"` /
 * `"sniff finished without result"`. No WebView host exists on
 * desktop, so the shipped sniffer is [AbsentMovieTvSniffer]; hosts
 * with a WebView supply their own behind this seam.
 */
fun interface MovieTvSniffer {
    suspend fun sniff(url: String): SniffResult
}

/** Desktop default: no WebView — the sniff finishes without result, as t27 reports it. */
object AbsentMovieTvSniffer : MovieTvSniffer {
    override suspend fun sniff(url: String): SniffResult = SniffResult(
        mediaUrl = null,
        headers = emptyMap(),
        error = IllegalStateException(MovieTvSnifferSemantics.NO_RESULT_MESSAGE)
    )
}

/** t27's recovered constants/messages (verbatim). */
object MovieTvSnifferSemantics {
    const val TIMEOUT_SECONDS = 10L
    const val FORBIDDEN_MESSAGE = "sniff request forbidden, statusCode=403"
    const val TIMEOUT_MESSAGE = "sniff timeout after 10s"
    const val NO_RESULT_MESSAGE = "sniff finished without result"
}

/**
 * The movie/TV streaming-site extractor (`o.d37`, gated by
 * `is_movie_tv_extract_support`). Host knowledge is delegated to
 * `MovieTvParseHelper` in the original (readable tree, not ported —
 * its site tables are a separate data recovery); on desktop the
 * y9a host patterns recovered in d37's ctor are the claim, and the
 * three strategies are modelled:
 *  - `extract_mt_intercept`: the context carries a `requestUrl`
 *    extra (an intercepted media request) → `c(...)` builds a
 *    `video/mp4` format carrying the sniffed Referer header;
 *  - `extract_mt_partial`: results assembled from intercepted
 *    requests for open-browser-to-download pages (modelled by the
 *    `open_browser_to_download` context extra — the helper's `C()`
 *    decision is unported data) → the `ts`/`video/mp4` format of
 *    `e()`;
 *  - `extract_mt_bg_web`: the background-WebView sniff via the
 *    [MovieTvSniffer] seam (t27).
 */
class MovieTvExtractor(
    private val sniffer: MovieTvSniffer = AbsentMovieTvSniffer,
    bundleProvider: InjectBundleProvider = NoInjectBundles
) : PatternSiteExtractor(
    id = ID,
    injectCode = null,
    hostPatterns = listOf(
        "(?:.*\\.)?asd\\.pics",
        ".*\\.cimawbas\\.tv.*",
        ".*\\.pobreflixtv.*",
        "(?:.*\\.)?redecanais.*"
    ),
    pathPatterns = null,
    bundleProvider = bundleProvider
) {
    override suspend fun extract(context: PageContext): ExtractedMediaInfo {
        val requestUrl = context.extras[EXTRA_REQUEST_URL]
        if (!requestUrl.isNullOrEmpty()) {
            return interceptResult(context, requestUrl)
        }
        if (context.extras[EXTRA_OPEN_BROWSER_TO_DOWNLOAD] == "true") {
            return partialResult(context.url)
        }
        return bgWebResult(context)
    }

    /** d37.i: the intercept strategy. */
    fun interceptResult(context: PageContext, requestUrl: String): ExtractedMediaInfo {
        val headers = mutableListOf<Pair<String, String>>()
        val referer = context.extras["Referer"]?.takeIf { it.isNotEmpty() }
            ?: context.url
        if (referer.isNotEmpty()) headers += "Referer" to referer
        context.extras["User-Agent"]?.takeIf { it.isNotEmpty() }
            ?.let { headers += "User-Agent" to it }
        val source = context.url.ifEmpty { requestUrl }
        return buildResult(requestUrl, source, headers, EXTRACTOR_TYPE_INTERCEPT)
    }

    /** d37.e: the partial strategy (single ts format, mime video/mp4). */
    fun partialResult(url: String): ExtractedMediaInfo {
        val format = FormatOption(
            formatId = url.hashCode().toString(),
            title = "TS",
            group = MediaKind.VIDEO,
            container = "ts",
            downloadUrl = url,
            playUrl = url,
            mimeType = "video/mp4"
        )
        return ExtractedMediaInfo(
            url = url,
            title = runCatching { URI(url).path }.getOrNull() ?: url,
            sourceSite = "MovieTV",
            extractorType = EXTRACTOR_TYPE_PARTIAL,
            allFormats = listOf(format),
            directPlayUrl = url
        )
    }

    /** d37.f: the background-WebView strategy (t27 sniff → c(...)). */
    suspend fun bgWebResult(context: PageContext): ExtractedMediaInfo {
        val result = sniffer.sniff(context.url)
        result.error?.let { error ->
            throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_UNKNOWN,
                error.message ?: "sniff failed",
                error
            )
        }
        val mediaUrl = result.mediaUrl
            ?: throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_UNKNOWN,
                MovieTvSnifferSemantics.NO_RESULT_MESSAGE
            )
        return buildResult(
            mediaUrl,
            context.url,
            result.headers.map { (k, v) -> k to v },
            EXTRACTOR_TYPE_BG_WEB
        )
    }

    /** d37.c/h: one video/mp4 format carrying the sniffed headers. */
    fun buildResult(
        mediaUrl: String,
        sourceUrl: String,
        headers: List<Pair<String, String>>,
        extractorType: String
    ): ExtractedMediaInfo {
        val headerList = headers.toMutableList()
        // c(): a present Referer seeds Origin; Accept-Language is set.
        val referer = headerList.firstOrNull { it.first.equals("Referer", ignoreCase = true) }?.second
        if (referer != null) {
            val origin = runCatching {
                val uri = URI(referer)
                "${uri.scheme}://${uri.host}"
            }.getOrNull()
            if (origin != null) setHeader(headerList, "Origin", origin)
        }
        setHeader(
            headerList, "Accept-Language",
            "zh,zh-CN;q=0.9,en-US;q=0.8,en;q=0.7"
        )
        val headerMap = headerList.groupBy({ it.first }, { it.second })
        val format = FormatOption(
            formatId = mediaUrl.hashCode().toString(),
            title = "MP4",
            group = MediaKind.VIDEO,
            container = "mp4",
            downloadUrl = mediaUrl,
            playUrl = mediaUrl,
            mimeType = "video/mp4",
            headers = headerMap
        )
        return ExtractedMediaInfo(
            url = sourceUrl,
            title = runCatching { URI(sourceUrl).path }.getOrNull() ?: sourceUrl,
            sourceSite = "MovieTV",
            extractorType = extractorType,
            allFormats = listOf(format),
            directPlayUrl = mediaUrl
        )
    }

    private fun setHeader(
        headers: MutableList<Pair<String, String>>,
        name: String,
        value: String
    ) {
        val idx = headers.indexOfFirst { it.first.equals(name, ignoreCase = true) }
        if (idx < 0) {
            headers += name to value
        } else {
            headers[idx] = name to value
            var i = headers.size - 1
            while (i > idx) {
                if (headers[i].first.equals(name, ignoreCase = true)) headers.removeAt(i)
                i--
            }
        }
    }

    companion object {
        const val ID = "movietv"
        const val EXTRACTOR_TYPE_PARTIAL = "extract_mt_partial"
        const val EXTRACTOR_TYPE_BG_WEB = "extract_mt_bg_web"
        const val EXTRACTOR_TYPE_INTERCEPT = "extract_mt_intercept"

        /** PageContext extras key carrying an intercepted request URL (d37's `requestUrl`). */
        const val EXTRA_REQUEST_URL = "requestUrl"

        /** Desktop modelling of MovieTvParseHelper.C's decision (see class doc). */
        const val EXTRA_OPEN_BROWSER_TO_DOWNLOAD = "open_browser_to_download"
    }
}

// ---------------------------------------------------------------------
// Registry factory — PluginProvider order (doc 03 §3)
// ---------------------------------------------------------------------

/**
 * Assembles the extractor list in the original PluginProvider order:
 * Youtube, Facebook, TikTok (c8b), LOCAL_BUNDLE (jw5),
 * [meta-search gate] Shazam (h3a), Spotify (zka), Deezer (f52),
 * Tidal (z7b), YoVideo (h1d), SnapTube domains (yca), VK (g0c),
 * OK.ru (ps7), IndiaMoviePro (s65), Google video search (ef4),
 * YMusic shim (c1d), share.google (ff4, wrapping the list so far),
 * sniffer carrier (tea), Twitter (pob), [movie/TV gate] d37(t27).
 *
 * The gates are the original's host-manifest meta-data switches
 * (`is_meta_search_support` / `is_movie_tv_extract_support`, default
 * false — doc 03 §2); the desktop supplies them as app-configuration
 * flags (see `YtDlpService`).
 */
object OtherSiteRegistryFactory {

    fun build(
        youtube: SiteExtractor,
        facebook: SiteExtractor,
        fetcher: SitePageFetcher,
        redirectResolver: RedirectResolver? = null,
        metaSearchEnabled: Boolean = false,
        movieTvEnabled: Boolean = false,
        tiktokDelegate: LegacyVideoExtractorDelegate = AbsentLegacyDelegate("tiktok"),
        twitterDelegate: LegacyVideoExtractorDelegate = AbsentLegacyDelegate("twitter"),
        bundleDelegate: LegacyBundleDelegate = AbsentLegacyBundleDelegate,
        movieTvSniffer: MovieTvSniffer = AbsentMovieTvSniffer,
        bundleProvider: InjectBundleProvider = NoInjectBundles,
        jsVideoMultiParseEnabled: () -> Boolean = { false },
        shazamLanguage: () -> String = { "en" },
        tidalCountryCode: () -> String = { "US" },
        tidalLocaleTag: () -> String = { "en_US" }
    ): List<SiteExtractor> {
        val list = mutableListOf<SiteExtractor>()
        list += youtube
        list += facebook
        list += TikTokExtractor(tiktokDelegate, jsVideoMultiParseEnabled, bundleProvider)
        list += LocalBundleExtractor(bundleDelegate, bundleProvider)
        if (metaSearchEnabled) {
            list += ShazamExtractor(fetcher, shazamLanguage, bundleProvider)
            list += SpotifyExtractor(fetcher, bundleProvider)
            list += DeezerExtractor(fetcher, bundleProvider)
            list += TidalExtractor(fetcher, tidalCountryCode, tidalLocaleTag, bundleProvider)
        }
        list += YoVideoExtractor(bundleProvider)
        list += SnaptubeDomainExtractor(bundleProvider)
        list += VkExtractor(fetcher, bundleProvider)
        list += OkRuExtractor(fetcher, bundleProvider)
        list += IndiaMovieProExtractor(bundleProvider)
        list += GoogleVideoSearchExtractor(youtube, fetcher, bundleProvider)
        list += YMusicShimExtractor(youtube, bundleProvider)
        // ff4 wraps an ExtractorWrapper over the registry-so-far.
        val soFar = ExtractorRegistry(list.toList())
        list += ShareGoogleExtractor(
            redispatch = { url, ctx ->
                if (soFar.find(url) != null) soFar.extract(ctx.copy(url = url)) else null
            },
            resolver = redirectResolver,
            bundleProvider = bundleProvider
        )
        list += SnifferCarrierExtractor(bundleProvider)
        list += TwitterExtractor(twitterDelegate, jsVideoMultiParseEnabled, bundleProvider)
        if (movieTvEnabled) {
            list += MovieTvExtractor(movieTvSniffer, bundleProvider)
        }
        return list
    }
}
