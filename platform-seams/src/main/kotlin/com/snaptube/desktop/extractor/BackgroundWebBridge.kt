package com.snaptube.desktop.extractor

// ---------------------------------------------------------------------------
// Background-WebView host seam (Wave K8.3-G9 — the Facebook delegate)
// ---------------------------------------------------------------------------

/**
 * The minimal host capability the original's `BackgroundWebExtractor`
 * needs (EXTRACTOR-RE §0 / doc 03 §1.2): load ONE page in a background
 * WebView, run an extraction script in it once the page has loaded,
 * and return the script's string result. Facebook's delegate IS this
 * extractor (`sites/Facebook.java`:
 * `super(SiteInjectCode.FACEBOOK, new i(getBackgroundWebExtractor()))`,
 * doc 03 §3), so this seam is the Facebook extraction path itself,
 * not an auxiliary.
 *
 * This is deliberately NOT [WebViewBridge] (the PO minters' page
 * lifecycle: inline pages, BotGuard handoff, base.js interception)
 * and NOT [WebViewDecipherBridge] (single-function player-script
 * execution): a background extraction is a real page load at the
 * page's own URL followed by one injected-script evaluation whose
 * result comes back as a string — the `BackgroundWebExtractor` shape.
 *
 * A real implementation lives in the Android module
 * (`AndroidBackgroundWebBridge`, built on the `AndroidWebViewBridge`
 * machinery). Hosts without a WebView use
 * [UnavailableBackgroundWebBridge].
 */
interface BackgroundWebBridge {

    /** True when this host can actually run a background WebView. */
    fun isSupported(): Boolean

    /**
     * Load [url] in the background WebView, then evaluate [script]
     * in the loaded page and return its stringified result, or null
     * when the page produced none. Throws on load/evaluation failure.
     */
    suspend fun loadAndExtract(url: String, script: String): String?
}

/**
 * The honest WebView-less host: unsupported, and every call throws —
 * the provider above it surfaces that as the extraction failure it
 * is, and the service falls through to yt-dlp, exactly as a host
 * without the background-WebView capability behaves in the original.
 */
object UnavailableBackgroundWebBridge : BackgroundWebBridge {
    override fun isSupported(): Boolean = false

    override suspend fun loadAndExtract(url: String, script: String): String? =
        throw WebViewDecipherException("webview_unsupported")
}

/**
 * Pure builder for the port's Facebook background-extraction script
 * (Wave K8.3-G9). Two layers, in order:
 *
 *  1. When the host carries the recovered `SiteInjectCode.FACEBOOK`
 *     bundle (behind the app-side `InjectBundleProvider` seam), the
 *     fh5 payload source is prepended verbatim — the original runs
 *     the FACEBOOK bundle in the page.
 *  2. The port's own result-collection script: it reads the page's
 *     DOM for media the page itself exposes (the `<video>` element
 *     and its `<source>` children, `og:video` / `og:title` /
 *     `og:image` meta, and the document title) and delivers them as
 *     one JSON string of the shape
 *     `{"title":…,"thumbnail":…,"formats":[{"url":…,"ext":…}]}`.
 *
 * BOUND, stated plainly: the FACEBOOK bundle's own JS content is NOT
 * transcribed in this port (K8.1: the 244 KB of bundle JS is data
 * behind the bundle seam, not recovered logic), so layer 2 is the
 * port's collection script — it extracts only what the loaded page's
 * DOM actually contains and invents no URLs, titles or formats.
 * Kept in the seams module, free of Android types, so the Android
 * actual and the tests pin the exact script shape.
 */
object BackgroundWebExtractionScript {

    /** Marker the tests pin: the collection script's JSON delivery line. */
    const val RESULT_MARKER = "JSON.stringify({title:__t,thumbnail:__thumb,formats:__f})"

    fun build(injectSource: String?): String {
        val sb = StringBuilder()
        if (injectSource != null) {
            sb.append(injectSource)
            sb.append("\n")
        }
        sb.append("(function(){\n")
        sb.append("var __f=[];\n")
        sb.append("var __vs=document.querySelectorAll('video');\n")
        sb.append("for(var i=0;i<__vs.length;i++){var v=__vs[i];\n")
        sb.append("if(v.src){__f.push({url:v.src,ext:'mp4'});}\n")
        sb.append("var __ss=v.querySelectorAll('source');\n")
        sb.append("for(var j=0;j<__ss.length;j++){if(__ss[j].src){__f.push({url:__ss[j].src,ext:'mp4'});}}}\n")
        sb.append("function __meta(p){var m=document.querySelector('meta[property=\"'+p+'\"]');return m?m.getAttribute('content'):null;}\n")
        sb.append("var __ogv=__meta('og:video:secure_url')||__meta('og:video');\n")
        sb.append("if(__ogv){__f.push({url:__ogv,ext:'mp4'});}\n")
        sb.append("var __t=__meta('og:title')||document.title||'';\n")
        sb.append("var __thumb=__meta('og:image')||'';\n")
        sb.append("return ")
        sb.append(RESULT_MARKER)
        sb.append(";\n")
        sb.append("})();")
        return sb.toString()
    }
}
