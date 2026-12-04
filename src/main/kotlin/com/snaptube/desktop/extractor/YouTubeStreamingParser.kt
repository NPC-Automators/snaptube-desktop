package com.snaptube.desktop.extractor

import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.model.FormatOption
import com.snaptube.desktop.model.MediaKind
import com.snaptube.desktop.model.SubtitleOption
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import java.net.URLDecoder
import kotlin.math.ceil

/**
 * streamingData parser — EXTRACTOR-RE.md §2.3.
 *
 * Formats come from `streamingData.formats[]` then `streamingData.adaptiveFormats[]`,
 * concatenated in that order. Format identity (resolution/codec/container) is
 * decided by the itag table ([YouTubeCodecTable]); unknown itags are dropped.
 * SABR inputs are recorded (`serverAbrStreamingUrl`, the playerConfig
 * ustreamer config, and per-format lastModified/xtags) — the conversion
 * itself is SabrFormatStrategy's, applied by YouTubeExtractor (K4c).
 */
class YouTubeStreamingParser {

    companion object {
        private val VIDEO_ID_REGEX = Regex("""[?&]v=([A-Za-z0-9_-]{11})|youtu\.be/([A-Za-z0-9_-]{11})|/(?:shorts|live|embed|reel)/([A-Za-z0-9_-]{11})""")

        /** `VideoInfo.MAX_TITLE_LENGTH` (§1.1). */
        const val MAX_TITLE_LENGTH = 50

        /**
         * The `VideoInfo` title rule (§1.1): the stored title is
         * NFKC-normalized, and `getTitle()` truncates it to
         * [MAX_TITLE_LENGTH] unless a feature flag is on. This codebase
         * has no such feature-flag concept (checked K5-D), so the
         * truncation is applied unconditionally here, at the point the
         * parser sets the info title — the flag's absence is noted in
         * docs/K5-notes if the coordinator adds one later.
         */
        fun normalizeVideoTitle(raw: String): String {
            val normalized = java.text.Normalizer.normalize(raw, java.text.Normalizer.Form.NFKC)
            return if (normalized.length > MAX_TITLE_LENGTH) {
                normalized.substring(0, MAX_TITLE_LENGTH)
            } else {
                normalized
            }
        }
    }

    /**
     * Parse one Innertube player response into an [ExtractedMediaInfo].
     *
     * Playability mapping (§2.2): bot LOGIN_REQUIRED -> 101, age-gated -> 102,
     * other LOGIN_REQUIRED -> 103, videoId mismatch / not playable -> 10,
     * empty format map -> 11. (The extractor layer re-codes an empty/broken
     * format list to 23, ERR_POTOKEN_EXPERIMENTS_BROKEN_FORMAT.)
     */
    fun parsePlayerResponse(
        response: JsonObject,
        pageUrl: String,
        config: YouTubeClientConfig,
        playerUrl: String = ""
    ): ExtractedMediaInfo {
        val videoDetails = response["videoDetails"] as? JsonObject
        val expectedVideoId = extractVideoId(pageUrl)
        val responseVideoId = videoDetails?.pstr("videoId")
        if (expectedVideoId != null && responseVideoId != null && expectedVideoId != responseVideoId) {
            throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_NOT_PLAYABLE,
                "videoId mismatch: expected $expectedVideoId, response has $responseVideoId",
                null
            )
        }

        checkPlayability(response, config)

        val streamingData = response["streamingData"] as? JsonObject
        val fmtList = parseFmtList(response)
        val formats = parseFormats(streamingData, fmtList, config, playerUrl)
        if (formats.isEmpty()) {
            throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_VIDEO_STRICT,
                "empty format map for client ${config.name}",
                null
            )
        }

        // §1.1 title rule: NFKC-normalize + truncate to 50 (see
        // normalizeVideoTitle; no feature flag exists in this codebase).
        val title = normalizeVideoTitle(videoDetails?.pstr("title") ?: "")
        val author = videoDetails?.pstr("author") ?: ""
        val isLive = videoDetails?.pbool("isLive") == true ||
            videoDetails?.pbool("isLiveContent") == true ||
            videoDetails?.pbool("isPostLiveDvr") == true

        // Duration: first approxDurationMs rounded up (§2.3), else videoDetails.lengthSeconds.
        val durationSec = firstApproxDurationSec(streamingData)
            ?: videoDetails?.pstr("lengthSeconds")?.toLongOrNull()
            ?: 0L

        val videoId = responseVideoId ?: expectedVideoId ?: ""
        val thumbnail = pickThumbnail(videoDetails)
            ?: if (videoId.isNotEmpty()) "https://i.ytimg.com/vi/$videoId/hqdefault.jpg" else ""

        val subtitles = parseSubtitles(response)

        val bestAudioBytes = formats
            .filter { it.group == MediaKind.AUDIO && it.estimatedBytes > 0 }
            .maxByOrNull { it.abrKbps }?.estimatedBytes ?: estimateBytes(durationSec, 160)

        val quickMusic = buildQuickMusicFormats(durationSec, bestAudioBytes)
        val quickVideo = buildQuickVideoFormats(durationSec, bestAudioBytes, formats)
        val allFormats = buildAllFormats(durationSec, bestAudioBytes, formats)

        val directPlayUrl = pickDirectPlayUrl(formats)
        val directAudioUrl = pickDirectAudioUrl(formats)

        return ExtractedMediaInfo(
            url = pageUrl,
            title = title,
            channelName = author,
            thumbnailUrl = thumbnail,
            durationSec = durationSec,
            sourceSite = "YouTube",
            quickMusicFormats = quickMusic,
            quickVideoFormats = quickVideo,
            allFormats = allFormats,
            subtitles = subtitles,
            directPlayUrl = directPlayUrl,
            directAudioUrl = directAudioUrl,
            extractorType = config.extractorType,
            serverAbrStreamingUrl = streamingData?.pstr("serverAbrStreamingUrl") ?: "",
            dashManifestUrl = streamingData?.pstr("dashManifestUrl") ?: "",
            hlsManifestUrl = streamingData?.pstr("hlsManifestUrl") ?: "",
            // §2.3: qf5.j(response, "playerConfig", "mediaCommonConfig",
            // "mediaUstreamerRequestConfig", "videoPlaybackUstreamerConfig").
            sabrUstreamerConfig = parseUstreamerConfig(response)
            // signatureTimestamp / visitorData are grafted by YouTubeExtractor,
            // which owns the ytcfg snapshot.
        )
    }

    // ------------------------------------------------------------------
    // Playability (§2.2: correctErrorCodeByPlayabilityStatus)
    // ------------------------------------------------------------------

    private fun checkPlayability(response: JsonObject, config: YouTubeClientConfig) {
        val ps = response["playabilityStatus"] as? JsonObject ?: return
        val status = ps.pstr("status") ?: return
        if (status == "OK") return
        val reason = ps.pstr("reason") ?: ""

        // Age-gated detection (§2.2).
        val ageGated = ps.containsKey("desktopLegacyAgeGateReason") ||
            status == "age_verification_required" ||
            status == "age_check_required" ||
            reason.contains("confirm your age", ignoreCase = true) ||
            reason.contains("age-restricted", ignoreCase = true) ||
            reason.contains("inappropriate", ignoreCase = true)
        if (ageGated) {
            throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_LOGIN_REQUIRED_AGE_GATED,
                "age-gated: $reason",
                null
            )
        }

        if (status == "LOGIN_REQUIRED") {
            // Bot detection: errorScreen subreason with > 1 runs on a
            // BOT_DETECT_TYPES client, or a bot-matching reason (§2.2).
            val errorScreen = ps["errorScreen"] as? JsonObject
            val errorRenderer = errorScreen?.get("playerErrorMessageRenderer") as? JsonObject
            val subreasonObj = errorRenderer?.get("subreason") as? JsonObject
            val subreasonRuns = subreasonObj?.get("runs") as? JsonArray
            val botByRuns = (subreasonRuns?.size ?: 0) > 1 && config.isBotDetectType()
            val botByReason = reason.contains("not a bot", ignoreCase = true) ||
                reason.contains("Sign in to confirm", ignoreCase = true)
            if (botByRuns || botByReason) {
                throw ExtractionException(
                    ExtractError.OTHER,
                    ExtractionException.ERR_LOGIN_REQUIRED_BOT,
                    "bot login required: $reason",
                    null
                )
            }
            throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_LOGIN_REQUIRED_OTHER,
                "login required: $reason",
                null
            )
        }

        throw ExtractionException(
            ExtractError.OTHER,
            ExtractionException.ERR_NOT_PLAYABLE,
            "not playable: status=$status reason=$reason",
            null
        )
    }

    // ------------------------------------------------------------------
    // Format parsing (§2.3: parseResponseFormatMap / parseMediaItem)
    // ------------------------------------------------------------------

    /** fmt_list: map of itag -> spec string; only the itag-36 "x180" rewrite is consumed (§2.3). */
    private fun parseFmtList(response: JsonObject): Map<String, String> {
        val out = mutableMapOf<String, String>()
        when (val fl = response["fmt_list"]) {
            is JsonObject -> fl.forEach { (k, v) ->
                (v as? JsonPrimitive)?.contentOrNull?.let { out[k] = it }
            }
            is JsonArray -> fl.forEach { entry ->
                val pair = entry as? JsonArray ?: return@forEach
                val k = (pair.getOrNull(0) as? JsonPrimitive)?.contentOrNull ?: return@forEach
                val v = (pair.getOrNull(1) as? JsonPrimitive)?.contentOrNull ?: return@forEach
                out[k] = v
            }
            else -> Unit
        }
        return out
    }

    private fun parseFormats(
        streamingData: JsonObject?,
        fmtList: Map<String, String>,
        config: YouTubeClientConfig,
        playerUrl: String
    ): List<FormatOption> {
        if (streamingData == null) return emptyList()
        // formats[] then adaptiveFormats[], concatenated in that order (§2.3).
        val rawObjects = mutableListOf<JsonObject>()
        (streamingData["formats"] as? JsonArray)?.forEach { (it as? JsonObject)?.let(rawObjects::add) }
        (streamingData["adaptiveFormats"] as? JsonArray)?.forEach { (it as? JsonObject)?.let(rawObjects::add) }

        val byItag = LinkedHashMap<Int, FormatOption>()
        for (obj in rawObjects) {
            val flat = flattenFormat(obj)
            val parsed = parseMediaItem(flat, fmtList, config, playerUrl) ?: continue
            val itag = parsed.formatId.toIntOrNull() ?: continue
            // Dedup by itag: first occurrence wins (§2.3).
            if (!byItag.containsKey(itag)) byItag[itag] = parsed
        }
        return byItag.values.toList()
    }

    /**
     * Flatten one format JSON object to a string map (§2.3: `m9d.G(obj)`).
     * A `cipher` key's value is additionally parsed as a query string and
     * merged in (existing keys win).
     */
    private fun flattenFormat(obj: JsonObject): MutableMap<String, String> {
        val map = mutableMapOf<String, String>()
        for ((k, v) in obj) {
            when (v) {
                is JsonPrimitive -> v.contentOrNull?.let { map[k] = it }
                is JsonObject -> {
                    if (k == "audioTrack") {
                        // Parser.java's flattened map keeps the raw
                        // audioTrack JSON string under "audioTrack"
                        // (parseMediaItem tests it for q and parses it
                        // in fillAudioTrackInfo); the desktop additionally
                        // flattens the fields it consumes (K4e: r =
                        // audioIsDefault joins displayName / id).
                        map["audioTrack"] = v.toString()
                        v.pstr("displayName")?.let { map["audioTrackName"] = it }
                        v.pstr("id")?.let { map["audioTrackId"] = it }
                        v.pstr("audioIsDefault")?.let { map["audioIsDefault"] = it }
                    } else {
                        map[k] = v.toString()
                    }
                }
                else -> map[k] = v.toString()
            }
        }
        val cipher = map["cipher"]
        if (cipher != null) {
            for ((k, v) in parseQueryString(cipher)) {
                if (!map.containsKey(k)) map[k] = v
            }
        }
        return map
    }

    private fun parseMediaItem(
        map: Map<String, String>,
        fmtList: Map<String, String>,
        config: YouTubeClientConfig,
        playerUrl: String
    ): FormatOption? {
        var itag = map["itag"]?.toIntOrNull() ?: return null
        // itag 36 -> 1800 rewrite when fmt_list says 36 ends with "x180" (§2.3).
        if (itag == 36 && fmtList["36"]?.endsWith("x180") == true) itag = 1800

        // Itag table decides identity; unknown itag => format dropped (§2.3).
        val codec = YouTubeCodecTable.forItag(itag) ?: return null

        // URL / cipher split (§2.3): `url` direct, else cipher/signatureCipher
        // is split on & and =, values URL-decoded, url extracted as base.
        val directUrl = map["url"]
        val cipherRaw = map["signatureCipher"] ?: map["cipher"]
        var baseUrl = directUrl
        var encSig = map["s"] ?: map["sig"]
        var sigParam = map["sp"]
        if (directUrl == null && cipherRaw != null) {
            val parts = parseQueryString(cipherRaw)
            baseUrl = parts["url"]
            encSig = parts["s"] ?: parts["sig"] ?: encSig
            sigParam = parts["sp"] ?: sigParam
        }
        val sigParamFinal: String = sigParam?.takeIf { it.isNotBlank() } ?: "sig"
        val hasCipher = cipherRaw != null

        val sizeBytes = (map["clen"] ?: map["contentLength"])?.toLongOrNull() ?: 0L
        val bitrate = (map["averageBitrate"] ?: map["bitrate"])?.toIntOrNull() ?: 0
        val abrKbps = if (codec.kind == MediaKind.AUDIO) {
            if (codec.bitrateKbps > 0) codec.bitrateKbps else bitrate / 1000
        } else {
            bitrate / 1000
        }
        val height = if (codec.height > 0) codec.height else (map["height"]?.toIntOrNull() ?: 0)
        val fps = if (codec.fps > 0) codec.fps else 0

        val isVideoOnly = codec.kind == MediaKind.VIDEO &&
            (codec.acodec.isBlank() || codec.acodec == "none")
        val selector = if (isVideoOnly) {
            "$itag+bestaudio[ext=m4a]/$itag+bestaudio/$itag"
        } else {
            itag.toString()
        }

        // Native carriage (§2.3 + task contract): direct URL only when present
        // and no cipher; cipher-carrying formats wait for the decipher step (K2).
        val downloadUrl = if (!hasCipher) baseUrl else null

        val title = if (codec.kind == MediaKind.AUDIO) {
            "${codec.container.uppercase()} ${if (abrKbps > 0) "${abrKbps}kbps" else "Audio"}"
        } else {
            val res = if (height > 0) "${height}p" else "Video"
            val fpsSuffix = if (fps > 30) "${fps}fps" else ""
            "$res$fpsSuffix (${codec.container.uppercase()})"
        }

        return FormatOption(
            formatId = itag.toString(),
            title = title,
            subtitle = buildString {
                append(codec.container.uppercase())
                if (codec.vcodec.isNotBlank() && codec.vcodec != "none") append(" • ${codec.vcodec.substringBefore('.')}")
                if (codec.acodec.isNotBlank() && codec.acodec != "none") append(" • ${codec.acodec.substringBefore('.')}")
                map["audioTrackName"]?.let { append(" • $it") }
            },
            group = codec.kind,
            container = codec.container,
            resolution = if (height > 0) "${height}p" else "",
            height = height,
            fps = fps,
            vcodec = codec.vcodec,
            acodec = codec.acodec,
            abrKbps = abrKbps,
            estimatedBytes = sizeBytes,
            ytDlpSelector = selector,
            audioLanguage = map["audioTrackName"] ?: "",
            downloadUrl = downloadUrl,
            playUrl = downloadUrl,
            mimeType = map["mimeType"] ?: "",
            originTag = itag,
            codecStandard = codec.tag,
            expireTimeEpochSec = baseUrl?.let { queryParam(it, "expire")?.toLongOrNull() } ?: -1L,
            signatureCipher = if (hasCipher) cipherRaw ?: "" else "",
            signatureParameter = if (hasCipher) sigParamFinal else "",
            encryptedSignature = if (hasCipher) encSig ?: "" else "",
            playerUrl = playerUrl,
            requiresDecipher = hasCipher,
            nativeExtractorType = config.extractorType,
            // §2.3 parseMediaItem: wj6.g = map "lastModified"
            // (Format.Fields.LAST_MODIFIED), wj6.n = map "xtags", copied
            // verbatim as strings.
            sabrLastModified = map["lastModified"] ?: "",
            sabrXtags = map["xtags"] ?: "",
            // wj6 q/r/t (Wave K4e, §8.2): q = the flattened map carries
            // an "audioTrack" entry at all; r = fillAudioTrackInfo's
            // audioIsDefault out of that JSON; t = g3d.d(g3d.i(n, c)),
            // set only when an audioTrack entry exists. K5-D: g3d.i is
            // now fully ported in AudioTrackLogic — the URL half
            // (m9d.J over the format's base URL, wj6.c, kept in baseUrl
            // for both branches) with the g3d.p XTags-proto fallback
            // over wj6.n (map "xtags").
            audioTrackMember = map.containsKey("audioTrack"),
            audioIsDefault = map["audioIsDefault"] == "true",
            audioIsOriginal = map.containsKey("audioTrack") &&
                AudioTrackLogic.isOriginalWithFallback(map["xtags"], baseUrl)
        )
    }

    /** playerConfig.mediaCommonConfig.mediaUstreamerRequestConfig.videoPlaybackUstreamerConfig (§2.3). */
    private fun parseUstreamerConfig(response: JsonObject): String {
        val playerConfig = response["playerConfig"] as? JsonObject ?: return ""
        val mediaCommonConfig = playerConfig["mediaCommonConfig"] as? JsonObject ?: return ""
        val requestConfig = mediaCommonConfig["mediaUstreamerRequestConfig"] as? JsonObject ?: return ""
        return requestConfig.pstr("videoPlaybackUstreamerConfig") ?: ""
    }

    // ------------------------------------------------------------------
    // Non-format streamingData / videoDetails / captions (§2.3)
    // ------------------------------------------------------------------

    private fun firstApproxDurationSec(streamingData: JsonObject?): Long? {
        if (streamingData == null) return null
        val arrays = listOf(streamingData["formats"], streamingData["adaptiveFormats"])
        for (arr in arrays) {
            val list = arr as? JsonArray ?: continue
            for (el in list) {
                val obj = el as? JsonObject ?: continue
                val ms = obj.pstr("approxDurationMs")?.toLongOrNull() ?: continue
                return ceil(ms / 1000.0).toLong()
            }
        }
        return null
    }

    private fun pickThumbnail(videoDetails: JsonObject?): String? {
        val thumbs = ((videoDetails?.get("thumbnail") as? JsonObject)
            ?.get("thumbnails") as? JsonArray) ?: return null
        return (thumbs.lastOrNull() as? JsonObject)?.pstr("url")
    }

    private fun parseSubtitles(response: JsonObject): List<SubtitleOption> {
        val tracklist = ((response["captions"] as? JsonObject)
            ?.get("playerCaptionsTracklistRenderer") as? JsonObject) ?: return emptyList()
        val tracks = tracklist["captionTracks"] as? JsonArray ?: return emptyList()
        return tracks.mapNotNull { el ->
            val track = el as? JsonObject ?: return@mapNotNull null
            val lang = track.pstr("languageCode") ?: return@mapNotNull null
            val nameObj = track["name"] as? JsonObject
            val name = nameObj?.pstr("simpleText")
                ?: ((nameObj?.get("runs") as? JsonArray)?.firstOrNull() as? JsonObject)?.pstr("text")
                ?: lang
            SubtitleOption(
                languageCode = lang,
                languageName = name,
                isAutoGenerated = track.pstr("kind") == "asr"
            )
        }
    }

    // ------------------------------------------------------------------
    // Direct URLs + quick/all format construction (mirrors YtDlpService)
    // ------------------------------------------------------------------

    private fun pickDirectPlayUrl(formats: List<FormatOption>): String? {
        val progressive = formats.filter {
            it.group == MediaKind.VIDEO &&
                it.acodec.isNotBlank() && it.acodec != "none" &&
                !it.downloadUrl.isNullOrBlank() &&
                (it.container == "mp4" || it.container == "webm")
        }
        return progressive
            .sortedWith(
                compareByDescending<FormatOption> { it.container == "mp4" }
                    .thenByDescending { it.vcodec.contains("avc", ignoreCase = true) }
                    .thenByDescending { it.height.coerceAtMost(1080) }
            )
            .firstOrNull()?.downloadUrl
    }

    private fun pickDirectAudioUrl(formats: List<FormatOption>): String? {
        return formats
            .filter { it.group == MediaKind.AUDIO && !it.downloadUrl.isNullOrBlank() }
            .sortedWith(
                compareByDescending<FormatOption> { it.container == "m4a" }
                    .thenByDescending { it.abrKbps }
            )
            .firstOrNull()?.downloadUrl
    }

    private fun buildQuickMusicFormats(durationSec: Long, bestAudioBytes: Long): List<FormatOption> {
        val fastSize = if (bestAudioBytes > 0) bestAudioBytes else estimateBytes(durationSec, 128)
        return listOf(
            FormatOption(
                formatId = "quick_fast_audio",
                title = "Fast",
                subtitle = "M4A / Opus native audio",
                group = MediaKind.AUDIO,
                container = "m4a",
                abrKbps = 128,
                estimatedBytes = fastSize,
                isQuickOption = true,
                ytDlpSelector = "bestaudio[ext=m4a]/bestaudio"
            ),
            FormatOption(
                formatId = "quick_classic_mp3",
                title = "Classic MP3",
                subtitle = "MP3 192kbps with cover & ID3 tags",
                group = MediaKind.AUDIO,
                container = "mp3",
                abrKbps = 192,
                estimatedBytes = estimateBytes(durationSec, 192),
                isClassicMp3 = true,
                isQuickOption = true,
                ytDlpSelector = "bestaudio/best"
            )
        )
    }

    private fun buildQuickVideoFormats(
        durationSec: Long,
        bestAudioBytes: Long,
        formats: List<FormatOption>
    ): List<FormatOption> {
        val size360 = formats.filter { it.group == MediaKind.VIDEO && it.height in 300..400 }
            .maxByOrNull { it.estimatedBytes }?.estimatedBytes?.let {
                if (it > 0) it else estimateBytes(durationSec, 500)
            } ?: estimateBytes(durationSec, 500)
        val size720 = formats.filter { it.group == MediaKind.VIDEO && it.height in 650..760 }
            .maxByOrNull { it.estimatedBytes }?.let {
                val base = if (it.acodec == "none" || it.acodec.isBlank()) it.estimatedBytes + bestAudioBytes else it.estimatedBytes
                if (base > 0) base else estimateBytes(durationSec, 1300)
            } ?: estimateBytes(durationSec, 1300)
        return listOf(
            FormatOption(
                formatId = "quick_360p",
                title = "Fast (360p)",
                subtitle = "MP4 • Lightweight playback",
                group = MediaKind.VIDEO,
                container = "mp4",
                resolution = "360p",
                height = 360,
                estimatedBytes = size360,
                isQuickOption = true,
                ytDlpSelector = "bestvideo[height<=360][ext=mp4]+bestaudio[ext=m4a]/best[height<=360][ext=mp4]/best[height<=360]"
            ),
            FormatOption(
                formatId = "quick_720p",
                title = "High quality (720p)",
                subtitle = "MP4 • HD Video + Audio",
                group = MediaKind.VIDEO,
                container = "mp4",
                resolution = "720p",
                height = 720,
                estimatedBytes = size720,
                isQuickOption = true,
                ytDlpSelector = "bestvideo[height<=720][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=720]+bestaudio/best[height<=720]"
            )
        )
    }

    private fun buildAllFormats(
        durationSec: Long,
        bestAudioBytes: Long,
        parsed: List<FormatOption>
    ): List<FormatOption> {
        val audioChoices = listOf(
            FormatOption(
                formatId = "all_mp3_128",
                title = "MP3 128K",
                subtitle = "MP3 • Standard music",
                group = MediaKind.AUDIO,
                container = "mp3",
                abrKbps = 128,
                estimatedBytes = estimateBytes(durationSec, 128),
                isClassicMp3 = true,
                ytDlpSelector = "bestaudio/best"
            ),
            FormatOption(
                formatId = "all_mp3_192",
                title = "MP3 192K",
                subtitle = "MP3 • Classic SnapTube quality",
                group = MediaKind.AUDIO,
                container = "mp3",
                abrKbps = 192,
                estimatedBytes = estimateBytes(durationSec, 192),
                isClassicMp3 = true,
                ytDlpSelector = "bestaudio/best"
            ),
            FormatOption(
                formatId = "all_mp3_320",
                title = "MP3 320K",
                subtitle = "MP3 • Studio high bitrate",
                group = MediaKind.AUDIO,
                container = "mp3",
                abrKbps = 320,
                estimatedBytes = estimateBytes(durationSec, 320),
                isClassicMp3 = true,
                ytDlpSelector = "bestaudio/best"
            )
        ) + parsed.filter { it.group == MediaKind.AUDIO }
            .sortedByDescending { it.abrKbps }
            .distinctBy { "${it.container}_${it.abrKbps}_${it.audioLanguage}" }
            .take(5)

        val videoChoices = parsed.filter { it.group == MediaKind.VIDEO && it.height > 0 }
            .map { v ->
                val adjusted = if ((v.acodec == "none" || v.acodec.isBlank()) && v.estimatedBytes > 0) {
                    v.estimatedBytes + bestAudioBytes
                } else {
                    v.estimatedBytes
                }
                v.copy(estimatedBytes = adjusted)
            }
            .sortedWith(compareByDescending<FormatOption> { it.height }.thenByDescending { it.fps }.thenBy { it.container != "mp4" })
            .distinctBy { "${it.height}_${it.fps}_${it.container}" }

        return audioChoices + videoChoices
    }

    // ------------------------------------------------------------------
    // Small helpers
    // ------------------------------------------------------------------

    private fun extractVideoId(url: String): String? {
        val m = VIDEO_ID_REGEX.find(url) ?: return null
        return m.groupValues.drop(1).firstOrNull { it.isNotEmpty() }
    }

    private fun parseQueryString(qs: String): Map<String, String> {
        val out = mutableMapOf<String, String>()
        for (pair in qs.split('&')) {
            if (pair.isEmpty()) continue
            val idx = pair.indexOf('=')
            if (idx < 0) {
                out[urlDecode(pair)] = ""
            } else {
                out[urlDecode(pair.substring(0, idx))] = urlDecode(pair.substring(idx + 1))
            }
        }
        return out
    }

    private fun queryParam(url: String, name: String): String? {
        val qs = url.substringAfter('?', "")
        if (qs.isEmpty()) return null
        return parseQueryString(qs)[name]
    }

    private fun urlDecode(s: String): String =
        runCatching { URLDecoder.decode(s, "UTF-8") }.getOrDefault(s)

    private fun estimateBytes(durationSec: Long, kbps: Int): Long {
        if (durationSec <= 0L || kbps <= 0) return 0L
        return (durationSec * kbps * 1000L) / 8L
    }

    private fun JsonObject.pstr(key: String): String? =
        runCatching { this[key]?.jsonPrimitive?.contentOrNull }.getOrNull()

    private fun JsonObject.pbool(key: String): Boolean? =
        runCatching { this[key]?.jsonPrimitive?.contentOrNull?.toBooleanStrictOrNull() }.getOrNull()
}
