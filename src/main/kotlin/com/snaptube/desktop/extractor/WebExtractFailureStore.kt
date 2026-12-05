package com.snaptube.desktop.extractor

/**
 * Wave K5 — WebView-extract failure tracking (EXTRACTOR-RE.md §3.2),
 * ported from the original `premium/extractor/WebExtractFailureStore.java`.
 *
 * The original is a Kotlin singleton over an access-ordered
 * [LinkedHashMap] capped at **8** entries (`removeEldestEntry =
 * size() > 8`), keyed by URL:
 *  - `b(url, error)` records a failure;
 *  - `a(url)` **removes and returns** the stored throwable (one-shot);
 *  - `c(url)` is a decompiled no-op stub in the original — kept here as
 *    [touch], a deliberate no-op for call-site parity.
 *
 * Sole consumer in the original: the choose-format flow drains the store
 * and forwards the throwable to the UI error callback — WebView-extract
 * failures surface to the format picker rather than being retried. The
 * desktop port keeps the same contract, and since Wave K7-B5 the store
 * IS wired into the shipped desktop format picker: `Main.kt` drains it
 * at the format-picker failure point (the ChooseFormatViewModel
 * position) and surfaces the drained failure with the extraction
 * error.
 *
 * K7.1-B5 consume/clear semantics: [drain] is one-shot — a surfaced
 * record is consumed and can never surface twice. In addition,
 * [clearFor] drops any pending record for a URL, and
 * `YtDlpService.extractInfo` calls it on EVERY successful extraction
 * for that URL (native or yt-dlp, including the direct-stream
 * fallback), so a record left by an earlier failed attempt cannot
 * surface stale after a later attempt for the same URL succeeded.
 * (Per-URL keying is the store's own keying, so this is exact, not
 * approximate.)
 */
object WebExtractFailureStore {

    const val MAX_ENTRIES = 8

    private val failures = object : LinkedHashMap<String, Throwable>(16, 0.75f, true) {
        override fun removeEldestEntry(
            eldest: MutableMap.MutableEntry<String, Throwable>?
        ): Boolean = size > MAX_ENTRIES
    }

    /** Original `b(url, error)`: record (or refresh) the failure for [url]. */
    @Synchronized
    fun record(url: String, error: Throwable) {
        failures[url] = error
    }

    /** Original `a(url)`: remove and return the stored failure, if any (one-shot). */
    @Synchronized
    fun drain(url: String): Throwable? = failures.remove(url)

    /**
     * K7.1-B5: drop any pending record for [url] without surfacing it —
     * called by the extraction flow when an extraction for [url]
     * succeeds, so the record of an earlier failure goes stale-proof.
     * (Not in the original, whose `c(url)` is the no-op [touch]; this is
     * the desktop consume/clear counterpart the picker's one-shot drain
     * requires.)
     */
    @Synchronized
    fun clearFor(url: String) {
        failures.remove(url)
    }

    /** Original `c(url)`: a no-op in the decompiled source; kept for parity. */
    @Synchronized
    fun touch(url: String) {
        // Deliberately empty — the original method body is a stub.
    }

    /** Current entry count (test/diagnostic aid; not in the original). */
    @Synchronized
    fun size(): Int = failures.size

    /** Drop all entries (test/diagnostic aid; not in the original). */
    @Synchronized
    fun clear() {
        failures.clear()
    }
}
