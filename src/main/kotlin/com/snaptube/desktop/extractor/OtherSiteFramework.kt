package com.snaptube.desktop.extractor

import com.snaptube.desktop.model.ExtractedMediaInfo
import java.io.IOException
import java.net.URI

/**
 * Wave K8.1 — framework for the 13 other-site extractors of doc 03
 * (`~/workspace/snaptube-re/full/03-other-site-extractors.md`; evidence in
 * `evidence/A1/filtered/classes4/o/…`). This file ports the two base
 * classes — `o.y9a` (pattern matcher) and `o.o5c` (legacy-bundle
 * adapter) — plus the HTTP fetcher seam every native leg runs behind,
 * so tests drive fixtures/MockEngine and never touch the network.
 */

/**
 * Injectable page fetcher (the desktop's `nq4`/`xlc` position): GET
 * [url] with [headers], returning the response body as text. The
 * shipped construction backs this with the app's Ktor client (the same
 * HTTP stack as [PageScrapeClients]); tests supply fixtures.
 */
fun interface SitePageFetcher {
    suspend fun fetch(url: String, headers: Map<String, String>): String
}

/**
 * Injectable redirect resolver (the `nq4.g` position): resolves [url]
 * through its redirects and returns the final URL, or null when the
 * resolution fails / no redirect happens.
 */
fun interface RedirectResolver {
    suspend fun resolve(url: String): String?
}

/**
 * Port of `o.y9a` (doc 03 §1.1): the pattern-matcher base.
 *
 * Semantics, verbatim from the recovered source:
 *  - host patterns are FULL-match regexes (`Matcher.matches()`) against
 *    the URL's host; a null pattern list ⇒ no match;
 *  - path patterns are FULL-match regexes against path+query
 *    (`path + "?" + query` when a query is present); null ⇒ no match;
 *  - `getInjectionCode` / `isJavaScriptControlled` delegate to the
 *    `o.fh5` helper built from the extractor's [SiteInjectCode]
 *    (modelled by [SiteInjectHelper]).
 */
abstract class PatternSiteExtractor(
    override val id: String,
    injectCode: SiteInjectCode?,
    hostPatterns: List<String>?,
    pathPatterns: List<String>?,
    bundleProvider: InjectBundleProvider = NoInjectBundles,
    useLegacyCommon: () -> Boolean = { false }
) : SiteExtractor {

    protected val hostRegexes: List<Regex>? = hostPatterns?.map { Regex(it) }
    protected val pathRegexes: List<Regex>? = pathPatterns?.map { Regex(it) }

    /** The fh5 helper (doc 03 §5). */
    val injectHelper: SiteInjectHelper =
        SiteInjectHelper(injectCode, bundleProvider, useLegacyCommon)

    override fun hostMatches(url: String): Boolean {
        val patterns = hostRegexes ?: return false
        val host = runCatching { URI(url.trim()).host }.getOrNull() ?: return false
        return patterns.any { it.matches(host) }
    }

    /** y9a's `isUrlSupported`: path+query full-match; null patterns ⇒ false. */
    open fun isUrlSupported(url: String): Boolean {
        val patterns = pathRegexes ?: return false
        val uri = runCatching { URI(url.trim()) }.getOrNull() ?: return false
        var path = uri.path ?: return false
        if (uri.query != null) path = path + "?" + uri.query
        return patterns.any { it.matches(path) }
    }

    /** y9a's `test()`: hostMatches && isUrlSupported. */
    fun test(url: String): Boolean = hostMatches(url) && isUrlSupported(url)

    /** y9a's `getInjectionCode(url)` (delegates to fh5). */
    fun getInjectionCode(): String? = injectHelper.injectionCodeJson()

    /** y9a's `isJavaScriptControlled(url)` (delegates to fh5). */
    fun isJavaScriptControlled(): Boolean = injectHelper.isJavaScriptControlled()
}

/**
 * The legacy engine's `com.snaptube.video.videoextractor.ExtractException`
 * as seen by the `o.o5c` adapter: a numeric code plus an optional cause.
 * Kept distinct from [ExtractionException] so the adapter's error
 * mapping (below) is exercised exactly as recovered.
 */
class LegacyExtractException(
    val legacyCode: Int,
    message: String,
    cause: Throwable? = null
) : Exception(message, cause)

/**
 * `o.o5c.c(ExtractException)` (doc 03 §1.2): legacy codes pass through
 * (negatives clamp to 0), EXCEPT an [IOException] cause remaps to
 * code 14 (`ERR_NETWORK_IO_EXCEPTION`).
 */
fun remapLegacyErrorCode(e: LegacyExtractException): Int {
    val code = if (e.legacyCode < 0) 0 else e.legacyCode
    return if (e.cause is IOException) ExtractionException.ERR_NETWORK_IO_EXCEPTION else code
}

/**
 * `o.jw5`'s variant of the same remap (its `extract()` catch block):
 * codes ≥ 100 and code 12 are preserved even with an [IOException]
 * cause; otherwise an IOException cause remaps to 14.
 */
fun remapBundleErrorCode(e: LegacyExtractException): Int {
    var code = if (e.legacyCode < 0) 0 else e.legacyCode
    if (code < 100 && code != 12 && e.cause is IOException) {
        code = ExtractionException.ERR_NETWORK_IO_EXCEPTION
    }
    return code
}

/**
 * Seam for a legacy `videoextractor` engine delegate (o5c's `n5c`
 * videoExtractor). The delegate supplies the site rules the adapter
 * matches against ([siteHosts] — the desktop stand-in for the
 * delegate's `DetailPageRules.SiteRules`) and performs the extraction
 * itself (the legacy engine, which may drive a background WebView with
 * the injected JS).
 *
 * The delegates' rule tables (`videoextractor.impl.*`) are
 * documented-unrecovered (doc 03 §6.2) — they live outside the
 * recovered package filter — so the desktop default is
 * [AbsentLegacyDelegate], which honestly records the absence instead
 * of inventing site rules or fake results.
 */
interface LegacyVideoExtractorDelegate {
    /** Hosts this delegate's rules claim (exact host or parent domain). */
    val siteHosts: List<String>

    /**
     * Run the legacy extraction for [uri] with the adapter-built
     * [extras] map (PageContext extras copied, plus
     * `enable_js_video_multi_parse`). Throws [LegacyExtractException]
     * for legacy failures, mapped by the adapter.
     */
    suspend fun extract(uri: String, extras: Map<String, String>): ExtractedMediaInfo
}

/**
 * The desktop default legacy delegate: no legacy engine exists on
 * desktop, so extraction fails with NOT_SUPPORTED and matching claims
 * nothing. This is the honest absence, mirroring the existing WebView
 * seams (e.g. [FacebookWebExtractor]'s absent background provider).
 */
class AbsentLegacyDelegate(private val siteName: String) : LegacyVideoExtractorDelegate {
    override val siteHosts: List<String> = emptyList()

    override suspend fun extract(uri: String, extras: Map<String, String>): ExtractedMediaInfo {
        throw ExtractionException(
            ExtractError.NOT_SUPPORTED,
            ExtractionException.ERR_EXTRACTOR_STRATEGY,
            "legacy videoextractor delegate for $siteName is absent on this platform " +
                "(its rule table is unrecovered — doc 03 §6.2)"
        )
    }
}

/**
 * Port of `o.o5c` (doc 03 §1.2): the adapter from the pluginlib
 * interface onto the legacy `videoextractor` engine.
 *
 * `extract()` semantics, verbatim from the recovered source: copy all
 * PageContext extras into a map, add `enable_js_video_multi_parse`
 * (the host flag `g75.d().g().q()` — a constructor lambda here,
 * defaulting false), then run the delegate; a malformed URI fails
 * with code 1 `"wrong uri syntax"`; a legacy [LegacyExtractException]
 * is rethrown as an [ExtractionException] with [remapLegacyErrorCode]
 * applied. Host/URL matching runs against the delegate's rules
 * (`laa.b` host match / `laa.c` URI match over `SiteSupportRules` —
 * modelled here as exact-or-subdomain host matching over
 * [LegacyVideoExtractorDelegate.siteHosts], since the rule tables
 * themselves are unrecovered, doc 03 §6.2).
 */
abstract class LegacyAdapterExtractor(
    override val id: String,
    injectCode: SiteInjectCode,
    protected val delegate: LegacyVideoExtractorDelegate,
    private val jsVideoMultiParseEnabled: () -> Boolean = { false },
    bundleProvider: InjectBundleProvider = NoInjectBundles,
    useLegacyCommon: () -> Boolean = { false }
) : SiteExtractor {

    val injectHelper: SiteInjectHelper =
        SiteInjectHelper(injectCode, bundleProvider, useLegacyCommon)

    override fun hostMatches(url: String): Boolean {
        val host = runCatching { URI(url.trim()).host?.lowercase() }.getOrNull() ?: return false
        return delegate.siteHosts.any { rule ->
            val r = rule.lowercase()
            host == r || host.endsWith(".$r")
        }
    }

    override suspend fun extract(context: PageContext): ExtractedMediaInfo {
        // The adapter copies the context extras and adds the host's
        // multi-parse flag before dispatching to the legacy engine.
        val extras = LinkedHashMap<String, String>(context.extras)
        extras[EXTRA_ENABLE_JS_VIDEO_MULTI_PARSE] =
            jsVideoMultiParseEnabled().toString()
        val uri = try {
            URI(context.url)
        } catch (e: Exception) {
            throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_INVALID_URL,
                "wrong uri syntax",
                e
            )
        }
        return try {
            delegate.extract(uri.toString(), extras)
        } catch (e: LegacyExtractException) {
            throw ExtractionException(
                ExtractError.OTHER,
                remapLegacyErrorCode(e),
                e.message ?: "legacy extract failed",
                e
            )
        }
    }

    companion object {
        /** The extras key o5c adds before dispatch (verbatim). */
        const val EXTRA_ENABLE_JS_VIDEO_MULTI_PARSE = "enable_js_video_multi_parse"
    }
}
