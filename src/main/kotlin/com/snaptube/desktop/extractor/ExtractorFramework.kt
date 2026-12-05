package com.snaptube.desktop.extractor

import com.snaptube.desktop.model.ExtractedMediaInfo

/**
 * Native extractor framework, modelled on the original SnapTube pluginlib
 * (EXTRACTOR-RE.md §0 and §1.1).
 *
 * The original crosses a host/plugin boundary as JSON (`extract(String json,
 * Object) -> String json`); this desktop port keeps a typed Kotlin core with
 * the same shapes: [PageContext] in, [ExtractedMediaInfo] out, dispatch by
 * an ordered registry where the first `hostMatches` wins and there is **no**
 * cross-extractor fallback chain.
 */

/**
 * Per-request extraction context (original: `PageContext`, §1.1).
 *
 * [from] is the caller's source tag (the original's `"from"` JSON key; the
 * value `"player"` skips the original's availability gate). [extras] is the
 * original's free-form extras map, string-valued here.
 */
data class PageContext(
    val url: String,
    val from: String = "desktop",
    val requestPartialInfo: Boolean = false,
    val extras: Map<String, String> = emptyMap(),
    val cookiesPath: String = "",
    val localeLanguageTag: String = "en",
    val loggedIn: Boolean = false,
    val musicMode: Boolean = false,
    val extractPosition: String = "",
    val localDecipherAvailable: Boolean = true,
    val jsManagerSucceededOnce: Boolean = false
    // K5-A: the former `sabrEnabled` field was dead — declared here but
    // never read anywhere (SABR enablement is carried by YouTubeExtractor's
    // sabrForceFlag/sabrHostSupport constructor parameters, mirroring the
    // original's host statics). It has been removed rather than wired to a
    // synthetic read site; no caller constructed PageContext with it.
)

/** Original: `models/ExtractError` (§1.1), names verbatim. */
enum class ExtractError {
    OK,
    EXTRAS_REQUIRED,
    IO_EXCEPTION,
    NO_VIDEO,
    NOT_SUPPORTED,
    UNHANDLED_EXCEPTION,
    OTHER
}

/**
 * Extraction failure carrying an [ExtractError] plus the original's integer
 * code (original: `common/ExtractException`, whose message format is
 * `"[<code>] <msg>"`, §1.1).
 */
class ExtractionException(
    val error: ExtractError,
    val code: Int,
    message: String,
    cause: Throwable? = null
) : Exception("[$code] $message", cause) {

    companion object {
        // Error codes from EXTRACTOR-RE.md §1.1 (common/ExtractException).
        const val ERR_UNKNOWN = 0
        const val ERR_INVALID_URL = 1
        const val ERR_UNSUPPORTED_ENCODING = 2
        const val ERR_NETWORK = 3
        const val ERR_DOWNLOAD_HTML = 4
        const val ERR_INVALID_HTML = 5
        const val ERR_PARSE = 6
        const val ERR_DECIPHER = 7
        const val ERR_SERVER = 8
        const val ERR_JSON_EXCEPTION = 9
        const val ERR_NOT_PLAYABLE = 10
        const val ERR_VIDEO_STRICT = 11
        const val ERR_MEDIA_UNAVAILABLE = 12
        const val ERR_EXTRACTOR_STRATEGY = 13
        const val ERR_NETWORK_IO_EXCEPTION = 14
        const val ERR_YOUTUBE_DOWNLOAD_HOST_PAGE = 15
        const val ERR_DISABLE_RETRY = 16
        const val ERR_HLS_LIVE_STREAM = 17
        const val ERR_HTTP_ERROR = 18
        const val ERR_ADDON_EXTRACT = 19
        const val ERR_REGEX = 20
        const val ERR_HOST_COMPAT = 21
        const val ERR_PLAYER_JS = 22
        const val ERR_POTOKEN_EXPERIMENTS_BROKEN_FORMAT = 23
        const val ERR_POTOKEN_EXTRACT_FAIL = 24
        const val ERR_ONESIE_REQUEST = 25
        const val ERR_OTHER_IO_EXCEPTION = 26

        // Note: ERR_PIRATE_APK is also 27 in the source (duplicate code).
        const val ERR_CONTENT_INCOMPLETE = 27
        const val ERR_ILLEGAL_ARGUMENT = 28
        const val ERR_UNSUPPORTED_OPERATION = 29

        // Login band.
        const val ERR_LOGIN_STATUS = 100
        const val ERR_LOGIN_REQUIRED_BOT = 101
        const val ERR_LOGIN_REQUIRED_AGE_GATED = 102
        const val ERR_LOGIN_REQUIRED_OTHER = 103
        const val ERR_LOGIN_REQUIRED_UPPER = 199
    }
}

/**
 * One site extractor (original: the per-site `lz4` interface, §1.1).
 * [id] is the extractor type reported in results (e.g. `"youtube"`).
 */
interface SiteExtractor {
    val id: String
    fun hostMatches(url: String): Boolean
    suspend fun extract(context: PageContext): ExtractedMediaInfo
}

/** Original: the single-method partial-result callback `qw4` (§1.1). */
fun interface PartialResultListener {
    fun onPartial(info: ExtractedMediaInfo)
}

/** URL pre-cleaning, mirroring the original `fixUrl` (§1.1). */
object UrlFix {
    // Original: PATTER_URL_FIX = Pattern.compile("^(\\S+).*", 32) — the URL
    // is truncated at the first whitespace character.
    fun fixUrl(url: String): String = url.takeWhile { !it.isWhitespace() }
}

/**
 * Ordered extractor registry (original: `PluginProvider` +
 * `ExtractorWrapper.findSite`, §0/§1.1): the first extractor whose
 * [SiteExtractor.hostMatches] accepts the (fixed) URL runs, and only that
 * one — there is no fallback chain.
 */
class ExtractorRegistry(private val extractors: List<SiteExtractor>) {

    /**
     * Runtime-registered extractors (K7-B3): plugin extractors loaded
     * through the hot-swap gate are consulted BEFORE the built-ins,
     * mirroring the original's plugin-first dispatch.
     */
    private val dynamicExtractors = java.util.concurrent.CopyOnWriteArrayList<SiteExtractor>()

    /** Register a runtime (plugin) extractor; it takes dispatch precedence. */
    fun register(extractor: SiteExtractor) {
        dynamicExtractors.add(0, extractor)
    }

    fun find(url: String): SiteExtractor? =
        (dynamicExtractors + extractors).firstOrNull { it.hostMatches(UrlFix.fixUrl(url)) }

    suspend fun extract(context: PageContext): ExtractedMediaInfo {
        val fixedUrl = UrlFix.fixUrl(context.url)
        val extractor = find(fixedUrl)
            ?: throw ExtractionException(
                ExtractError.NOT_SUPPORTED,
                ExtractionException.ERR_UNSUPPORTED_OPERATION,
                "No extractor supports url: $fixedUrl"
            )
        return extractor.extract(context.copy(url = fixedUrl))
    }
}
