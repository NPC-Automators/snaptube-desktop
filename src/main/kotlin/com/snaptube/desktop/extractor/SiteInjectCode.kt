package com.snaptube.desktop.extractor

/**
 * Wave K8.1 — `SiteInjectCode` + the `o.fh5` injection helper, modelled
 * from doc 03 §4/§5 (evidence: `evidence/A1/filtered/classes4/com/snaptube/
 * extractor/pluginlib/sites/resources/SiteInjectCode.java` and the fh5
 * quotes in `evidence/A1/evidence-greps.txt`).
 *
 * The original `SiteInjectCode` is an enum with exactly 13 constants, each
 * carrying its JS bundle string(s) — 244 KB of minified JS in total. That
 * bundle *content* is data in the original, not logic: this port models
 * the constants and the assembly rule, and keeps the bundle content
 * behind the [InjectBundleProvider] seam (a host that ships the bundles
 * supplies/runs them; the desktop default supplies none, so no injection
 * payload is produced — the honest absence, like the WebView seams).
 *
 * `o.fh5.a(code)` builds the injection payload as a JSON object whose
 * `"source"` is
 * `String.format("%s!(function(app){%s})(common)", <COMMON or
 * COMMON_LEGACY bundle>, <site bundle>)` — the common runtime is chosen
 * by the host flag `g75.d().f().j()` (legacy vs current). [SiteInjectHelper]
 * reproduces that shape exactly when a bundle provider is present.
 */
enum class SiteInjectCode {
    COMMON,
    COMMON_LEGACY,
    FACEBOOK,
    GENERAL,
    INDIAMOVIEPRO,
    LOCAL_BUNDLE,
    OKRU,
    SNAPTUBE,
    SNIFF_VIDEO,
    TIKTOK,
    TWITTER,
    VK,
    YOUTUBE
}

/**
 * Seam for the SiteInjectCode bundle *contents*. Returns the bundle JS
 * for [code], or null when this host does not carry it (the desktop
 * default: bundles are not transcribed into this port — see the class
 * doc of [SiteInjectCode]'s file).
 */
fun interface InjectBundleProvider {
    fun bundleFor(code: SiteInjectCode): String?
}

/** Desktop default: no bundle content is carried, so nothing is injected. */
object NoInjectBundles : InjectBundleProvider {
    override fun bundleFor(code: SiteInjectCode): String? = null
}

/**
 * Port of `o.fh5`: the per-extractor injection helper built from a
 * [SiteInjectCode] (nullable — the meta-search group and d37 pass null).
 */
class SiteInjectHelper(
    val code: SiteInjectCode?,
    private val bundleProvider: InjectBundleProvider = NoInjectBundles,
    private val useLegacyCommon: () -> Boolean = { false }
) {
    /**
     * The fh5 payload shape: `{"source": "<COMMON|COMMON_LEGACY>!
     * (function(app){<site bundle>})(common)"}`. Null when this extractor
     * has no bundle (null code) or the host carries no bundle content.
     */
    fun injectionSource(): String? {
        val siteCode = code ?: return null
        if (siteCode == SiteInjectCode.COMMON || siteCode == SiteInjectCode.COMMON_LEGACY) {
            return bundleProvider.bundleFor(siteCode)
        }
        val siteBundle = bundleProvider.bundleFor(siteCode) ?: return null
        val commonCode =
            if (useLegacyCommon()) SiteInjectCode.COMMON_LEGACY else SiteInjectCode.COMMON
        val commonBundle = bundleProvider.bundleFor(commonCode) ?: return null
        return assembleSource(commonBundle, siteBundle)
    }

    /** The payload as the original's JSONObject serialisation: `{"source":"…"}`. */
    fun injectionCodeJson(): String? {
        val source = injectionSource() ?: return null
        val escaped = source.replace("\\", "\\\\").replace("\"", "\\\"")
            .replace("\n", "\\n").replace("\r", "\\r").replace("\t", "\\t")
        return "{\"source\":\"$escaped\"}"
    }

    /** fh5's `isJavaScriptControlled`: true only when a payload can be built. */
    fun isJavaScriptControlled(): Boolean = injectionSource() != null

    companion object {
        /** The verbatim fh5 format: `"%s!(function(app){%s})(common)"`. */
        fun assembleSource(commonBundle: String, siteBundle: String): String =
            "$commonBundle!(function(app){$siteBundle})(common)"
    }
}
