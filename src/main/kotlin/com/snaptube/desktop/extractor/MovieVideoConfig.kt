package com.snaptube.desktop.extractor

import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.model.FormatOption
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.jsonArray

/**
 * Wave K5 / K6-5 correction — movie/TV classification config, ported
 * from the original `premium/extractor/data/MovieVideoConfig.java`
 * plus its predicate helper `premium/extractor/data/a.java`
 * (decompiled evidence: jadx classes4 `com/snaptube/premium/extractor/data/a.java`).
 *
 * The original config is a singleton caching a
 * `MovieVideoData(long duration, Set<String> keywords)` parsed with
 * Gson from the remote-config string
 * `GlobalConfig.getMovieVideoJudgment()` (JSON; cached in a `volatile`
 * field; a null/blank config string means no data).
 *
 * Desktop port: the config string is supplied by the host (the desktop
 * app has no `GlobalConfig` remote-config source); parsing + volatile
 * caching mirror the original.
 *
 * The predicate is `a.c(videoInfo, format)` verbatim, composed of:
 *  - `a.b(format)` — format-is-video gate (see [isVideoFormat]);
 *  - `videoInfo.isYoutube()` — the YouTube-source gate;
 *  - `a.a(duration)` — STRICT duration comparison with a 600 s
 *    default when no config is loaded (see [isLongDuration]);
 *  - `a.d(title)` — TITLE-ONLY keyword match (see [titleMatchesKeywords]).
 *
 * K6-5 correction: the previous port used `>=` against the configured
 * threshold only (no 600 s default, no classification when unloaded),
 * matched keywords against a generic caller-supplied haystack, and
 * had neither the isYoutube nor the format-is-video gate. All four
 * divergences are fixed below.
 */
data class MovieVideoData(
    val durationSeconds: Long,
    val keywords: Set<String>
)

object MovieVideoConfig {

    /** `a.a`: the fallback duration threshold when no config data is loaded. */
    const val DEFAULT_DURATION_SECONDS = 600L

    /**
     * `MediaUtil.e` — the video-extension set consulted by `a.b` when
     * the format's MIME type does not classify as VIDEO
     * (`MediaUtil.a` in the original, verbatim).
     */
    private val VIDEO_EXTENSIONS = setOf(
        "avi", "mov", "asf", "wmv", "mp4", "3gp", "gp3", "mkv", "flv",
        "f4v", "rmvb", "rm", "asx", "mpg", "mpeg", "m4v", "ts"
    )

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
     * `a.a(j)`: `j > (data?.duration ?: 600)` — a STRICT comparison,
     * and with no config loaded the threshold defaults to 600 s (so a
     * long video can classify on duration alone before any config
     * arrives; the keyword gate in [titleMatchesKeywords] still
     * requires loaded keywords).
     */
    fun isLongDuration(durationSeconds: Long): Boolean =
        durationSeconds > (cached?.durationSeconds ?: DEFAULT_DURATION_SECONDS)

    /**
     * `a.d(title)`: false for a null/blank title or a null/empty
     * keyword set; otherwise true when the TITLE contains at least
     * one keyword, case-insensitive (`asa.V(title, keyword, true)` —
     * the Kotlin-stdlib `contains(other, ignoreCase = true)` helper).
     * Only the title is searched — never the description or any
     * other field.
     */
    fun titleMatchesKeywords(title: String?): Boolean {
        if (title.isNullOrBlank()) return false
        val keywords = cached?.keywords
        if (keywords.isNullOrEmpty()) return false
        return keywords.any { title.contains(it, ignoreCase = true) }
    }

    /**
     * `a.b(format)`: a null format passes; otherwise the format is a
     * video when `MediaUtil.s(format.mime) == MediaType.VIDEO` (MIME
     * type starting with `video/`) OR its extension is in
     * `MediaUtil.e` ([VIDEO_EXTENSIONS]).
     *
     * Desktop mapping: [FormatOption.mimeType] is the original
     * `Format.getMime()`, [FormatOption.container] its `getExt()`.
     */
    fun isVideoFormat(format: FormatOption?): Boolean {
        if (format == null) return true
        if (format.mimeType.startsWith("video/")) return true
        val ext = format.container.trim().trimStart('.').lowercase()
        return ext in VIDEO_EXTENSIONS
    }

    /**
     * `a.c(videoInfo, format)`:
     * `b(format) && videoInfo.isYoutube() && a(videoInfo.duration) && d(videoInfo.title)`.
     *
     * Desktop mapping: `VideoInfo.isYoutube()` (source resolves to a
     * YouTube source) is carried here by [ExtractedMediaInfo.sourceSite]
     * / [ExtractedMediaInfo.extractorType]; `getDurationInSecond()`
     * is [ExtractedMediaInfo.durationSec]; `getTitle()` is
     * [ExtractedMediaInfo.title].
     */
    fun isMovie(info: ExtractedMediaInfo, format: FormatOption?): Boolean {
        val isYoutube = info.sourceSite.equals("YouTube", ignoreCase = true) ||
            info.extractorType.equals("youtube", ignoreCase = true)
        return isVideoFormat(format) && isYoutube &&
            isLongDuration(info.durationSec) && titleMatchesKeywords(info.title)
    }

    /** Drop the cache (test aid). */
    fun clear() {
        cached = null
    }
}
