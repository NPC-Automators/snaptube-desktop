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
 * desktop port keeps the same contract; wiring into the desktop format
 * picker is a host decision.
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
