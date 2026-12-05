package com.snaptube.desktop.extractor

import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.model.FormatOption
import com.snaptube.desktop.model.MediaKind
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

/**
 * Wave K5 — Facebook extractor registration (EXTRACTOR-RE.md §3.2),
 * mirroring the original's structure: `sites/Facebook.java` constructs
 * its extractor with `SiteInjectCode.FACEBOOK` +
 * `getBackgroundWebExtractor()` — Facebook extraction in the original is
 * **not** an API extractor; it is JS injection into a background WebView
 * (`BackgroundWebExtractor` + the `SiteInjectCode` bundles), invoked
 * through the host bridge and gated by the PageContext flag
 * `is_extract_background_web_enabled`.
 *
 * Desktop port: the extractor is registered (so host matching and
 * dispatch match the original's registry), and extraction delegates to
 * an injected [BackgroundWebExtractProvider]. Since Wave K8.3 the
 * provider is REAL ([FacebookBackgroundWebProvider] over the
 * [BackgroundWebBridge] seam, with an Android WebView actual); on a
 * host with no WebView bridge the provider is absent and extraction
 * fails with [ExtractError.NOT_SUPPORTED] when invoked.
 *
 * K6 reachability: `YtDlpService.extractInfo` consults the registry
 * whenever [ExtractorRegistry.find] matches the URL's host (the K6
 * routing change — previously a YouTube-only pre-gate made this
 * extractor unreachable). A facebook.com / fb.watch URL therefore
 * reaches this extractor; with no host provider it fails with
 * NOT_SUPPORTED and the service falls through to yt-dlp — by
 * fallback, as the original's host-without-capability behaves.
 */
fun interface BackgroundWebExtractProvider {
    /** Run the background-WebView extraction for [context]; throws on failure. */
    suspend fun extractInBackgroundWeb(context: PageContext): ExtractedMediaInfo
}

/**
 * Wave K8.3-G9 — the REAL background-web provider for Facebook,
 * replacing the K5–K7.1 permanent absence. It drives the host's
 * [BackgroundWebBridge] (the `BackgroundWebExtractor` role: Facebook's
 * delegate in the original IS the background-WebView extractor,
 * doc 03 §3): load the page in the WebView host, run the extraction
 * script ([BackgroundWebExtractionScript] — the fh5 FACEBOOK payload
 * when the host carries the bundle, plus the port's DOM collection
 * script), and map the page's OWN result JSON onto
 * [ExtractedMediaInfo]. Nothing is fabricated: a page that yields no
 * media fails with `ERR_NO_VIDEO`, a bridge that cannot run fails
 * with NOT_SUPPORTED carrying the bridge's reason, and no format is
 * produced that the loaded page did not itself report.
 *
 * On desktop the shipped bridge is absent (no WebView host), so the
 * provider is supplied only when a host supplies a bridge — see
 * `YtDlpService`'s `backgroundWebBridge` construction, which now
 * engages this provider instead of the previous permanent null.
 * In platform-android, `AndroidBackgroundWebBridge` supplies the
 * real WebView host.
 */
class FacebookBackgroundWebProvider(
    private val bridge: BackgroundWebBridge,
    private val bundleProvider: InjectBundleProvider = NoInjectBundles
) : BackgroundWebExtractProvider {

    private val json = Json { ignoreUnknownKeys = true; isLenient = true }

    override suspend fun extractInBackgroundWeb(context: PageContext): ExtractedMediaInfo {
        if (!bridge.isSupported()) {
            throw ExtractionException(
                ExtractError.NOT_SUPPORTED,
                ExtractionException.ERR_EXTRACTOR_STRATEGY,
                "webview_unsupported"
            )
        }
        val injectSource = SiteInjectHelper(SiteInjectCode.FACEBOOK, bundleProvider)
            .injectionSource()
        val script = BackgroundWebExtractionScript.build(injectSource)
        val raw = try {
            bridge.loadAndExtract(context.url, script)
        } catch (e: ExtractionException) {
            throw e
        } catch (e: Exception) {
            throw ExtractionException(
                ExtractError.UNHANDLED_EXCEPTION,
                ExtractionException.ERR_EXTRACTOR_STRATEGY,
                e.message ?: "background web extract failed",
                e
            )
        }
        return parseResult(context, raw)
    }

    /**
     * Map the collection script's result JSON onto the media model.
     * Pure and separately testable: null/blank/unparseable input and
     * a result with no formats all fail `ERR_NO_VIDEO` — the provider
     * never invents a format.
     */
    fun parseResult(context: PageContext, raw: String?): ExtractedMediaInfo {
        val root = raw?.takeIf { it.isNotBlank() }?.let {
            runCatching { json.parseToJsonElement(it).jsonObject }.getOrNull()
        } ?: throw ExtractionException(
            ExtractError.NO_VIDEO,
            ExtractionException.ERR_PARSE,
            "background web extract produced no result"
        )
        val title = root.str("title")?.takeIf { it.isNotBlank() } ?: "Facebook video"
        val thumbnail = root.str("thumbnail") ?: ""
        val formatsJson = root["formats"] as? JsonArray ?: emptyList()
        val seen = LinkedHashSet<String>()
        val formats = mutableListOf<FormatOption>()
        for (el in formatsJson) {
            val obj = el as? JsonObject ?: continue
            val mediaUrl = obj.str("url")?.takeIf { it.isNotBlank() } ?: continue
            if (!seen.add(mediaUrl)) continue
            val ext = obj.str("ext")?.takeIf { it.isNotBlank() } ?: "mp4"
            formats += FormatOption(
                formatId = mediaUrl,
                title = title,
                group = MediaKind.VIDEO,
                container = ext,
                downloadUrl = mediaUrl,
                playUrl = mediaUrl,
                mimeType = "video/$ext",
                nativeExtractorType = FacebookWebExtractor.ID
            )
        }
        if (formats.isEmpty()) {
            throw ExtractionException(
                ExtractError.NO_VIDEO,
                ExtractionException.ERR_PARSE,
                "background web extract found no media in page"
            )
        }
        return ExtractedMediaInfo(
            url = context.url,
            title = title,
            thumbnailUrl = thumbnail,
            sourceSite = "Facebook",
            quickVideoFormats = formats,
            allFormats = formats,
            directPlayUrl = formats.first().playUrl,
            extractorType = FacebookWebExtractor.ID
        )
    }

    private fun JsonObject.str(key: String): String? =
        runCatching { this[key]?.jsonPrimitive?.contentOrNull }.getOrNull()
}

class FacebookWebExtractor(
    private val backgroundWebProvider: BackgroundWebExtractProvider? = null
) : SiteExtractor {

    override val id: String = ID

    override fun hostMatches(url: String): Boolean {
        val host = runCatching { java.net.URI(url.trim()).host?.lowercase() }
            .getOrNull() ?: return false
        return host == "facebook.com" || host.endsWith(".facebook.com") ||
            host == "fb.watch" || host == "fb.com" || host.endsWith(".fb.com")
    }

    override suspend fun extract(context: PageContext): ExtractedMediaInfo {
        if (context.extras[EXTRA_BACKGROUND_WEB_ENABLED] != "true") {
            throw ExtractionException(
                ExtractError.NOT_SUPPORTED,
                ExtractionException.ERR_EXTRACTOR_STRATEGY,
                "facebook background web extract disabled by host flag"
            )
        }
        val provider = backgroundWebProvider ?: throw ExtractionException(
            ExtractError.NOT_SUPPORTED,
            ExtractionException.ERR_EXTRACTOR_STRATEGY,
            "background web extract unavailable on this platform"
        )
        return try {
            provider.extractInBackgroundWeb(context)
        } catch (e: ExtractionException) {
            WebExtractFailureStore.record(context.url, e)
            throw e
        } catch (e: Exception) {
            WebExtractFailureStore.record(context.url, e)
            throw ExtractionException(
                ExtractError.UNHANDLED_EXCEPTION,
                ExtractionException.ERR_EXTRACTOR_STRATEGY,
                e.message ?: "background web extract failed",
                e
            )
        }
    }

    companion object {
        const val ID = "facebook"

        /** PageContext extras key (original host switch, §3.2). */
        const val EXTRA_BACKGROUND_WEB_ENABLED = "is_extract_background_web_enabled"
    }
}
