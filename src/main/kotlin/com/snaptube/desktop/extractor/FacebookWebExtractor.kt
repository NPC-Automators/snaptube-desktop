package com.snaptube.desktop.extractor

import com.snaptube.desktop.model.ExtractedMediaInfo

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
 * an injected [BackgroundWebExtractProvider]. No desktop WebView host
 * exists, so the default provider is absent and extraction fails with
 * [ExtractError.NOT_SUPPORTED] — which the integration layer
 * (`YtDlpService`) already treats as a native failure and falls back to
 * yt-dlp, the same net behaviour as the original on a host without the
 * background-WebView capability. On Android a real provider can be
 * supplied by the platform host.
 */
fun interface BackgroundWebExtractProvider {
    /** Run the background-WebView extraction for [context]; throws on failure. */
    suspend fun extractInBackgroundWeb(context: PageContext): ExtractedMediaInfo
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
