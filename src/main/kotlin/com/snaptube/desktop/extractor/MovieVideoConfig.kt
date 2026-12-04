package com.snaptube.desktop.extractor

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.jsonArray

/**
 * Wave K5 — movie/TV classification config (EXTRACTOR-RE.md §3.2), ported
 * from the original `premium/extractor/data/MovieVideoConfig.java`.
 *
 * The original is a singleton caching a `MovieVideoData(long duration,
 * Set<String> keywords)` parsed with Gson from the remote-config string
 * `GlobalConfig.getMovieVideoJudgment()` (JSON; cached in a `volatile`
 * field; a null/blank config string means no data). It is the movie/TV
 * heuristic (duration + keyword set) used to classify a video as a movie
 * for the movie-download flow.
 *
 * Desktop port: the config string is supplied by the host (the desktop
 * app has no `GlobalConfig` remote-config source); parsing + volatile
 * caching mirror the original. [isMovie] applies the model's two signals
 * (duration at least the configured threshold AND at least one keyword
 * present, case-insensitive) — the spec quotes the model, not the exact
 * predicate composition, so the predicate is documented here as the
 * straightforward reading rather than quoted as recovered fact.
 */
data class MovieVideoData(
    val durationSeconds: Long,
    val keywords: Set<String>
)

object MovieVideoConfig {

    private val json = Json { ignoreUnknownKeys = true; isLenient = true }

    @Volatile
    private var cached: MovieVideoData? = null

    /**
     * Parse (and cache) the config from [configJson]; null/blank or
     * malformed input yields no data, exactly as the original's
     * null/blank rule. Re-parsing replaces the cache.
     */
    fun load(configJson: String?): MovieVideoData? {
        if (configJson.isNullOrBlank()) {
            cached = null
            return null
        }
        val parsed = runCatching {
            val obj = json.parseToJsonElement(configJson).jsonObject
            val duration = obj["duration"]?.jsonPrimitive?.longOrNull ?: 0L
            val keywords = obj["keywords"]?.jsonArray
                ?.mapNotNull { it.jsonPrimitive.contentOrNull }
                ?.toSet()
                ?: emptySet()
            MovieVideoData(durationSeconds = duration, keywords = keywords)
        }.getOrNull()
        cached = parsed
        return parsed
    }

    /** The cached data, or null when no config has been loaded. */
    fun data(): MovieVideoData? = cached

    /**
     * The movie heuristic over the cached data: false when no data is
     * loaded; otherwise duration and keyword signals as documented above.
     */
    fun isMovie(durationSeconds: Long, haystack: String): Boolean {
        val data = cached ?: return false
        if (durationSeconds < data.durationSeconds) return false
        if (data.keywords.isEmpty()) return false
        val lower = haystack.lowercase()
        return data.keywords.any { it.isNotBlank() && lower.contains(it.lowercase()) }
    }

    /** Drop the cache (test aid). */
    fun clear() {
        cached = null
    }
}
