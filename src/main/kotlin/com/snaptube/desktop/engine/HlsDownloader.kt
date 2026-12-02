package com.snaptube.desktop.engine

import io.ktor.client.HttpClient
import io.ktor.client.request.get
import io.ktor.client.request.header
import io.ktor.client.statement.bodyAsBytes
import io.ktor.client.statement.bodyAsText
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException
import java.net.URI
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.atomic.AtomicInteger
import javax.crypto.Cipher
import javax.crypto.spec.IvParameterSpec
import javax.crypto.spec.SecretKeySpec

/**
 * HLS (m3u8) downloader — port of `com.wandoujia.m3u8download` from
 * EXTRACTOR-RE.md §4.2.
 *
 * The original playlist parser (`o.qh8`) was not recovered, so [HlsParser]
 * is a standard HLS parser written against the §4.2 playlist *model*
 * (MasterPlaylist / MediaPlaylist / MediaSegment / Key), which is the spec.
 * Everything else — median-bandwidth variant selection, parse retry,
 * VOD-only, 4 segment workers, per-segment requeue retries, AES-128-CBC
 * decrypt during merge, TS concat vs fragmented-MP4 remux, and the errno
 * vocabulary — follows §4.2 as closely as the desktop allows.
 */

// ---------------------------------------------------------------------------
// Playlist model (§4.2 `model/`)
// ---------------------------------------------------------------------------

data class HlsVariant(
    val bandwidth: Int,
    val codecs: String,
    val resolution: String,
    val uri: String
)

data class HlsKey(
    val method: String,
    val uri: String?,
    val ivHex: String?
)

data class HlsSegment(
    val uri: String,
    val durationSec: Float,
    val sequence: Int,
    val key: HlsKey?,
    val rangeStart: Long = -1,
    val rangeLength: Long = -1
)

data class HlsMediaPlaylist(
    val segments: List<HlsSegment>,
    val initSegmentUri: String?,
    val segmentFormat: String,
    val isVod: Boolean,
    val targetDuration: Int
)

sealed interface HlsPlaylist {
    data class Master(val variants: List<HlsVariant>) : HlsPlaylist
    data class Media(val media: HlsMediaPlaylist) : HlsPlaylist
}

// ---------------------------------------------------------------------------
// Parser (own standard parser; original `o.qh8` unrecovered)
// ---------------------------------------------------------------------------

object HlsParser {

    private val fragmentedExtensions = setOf(".m4s", ".mp4", ".m4a", ".m4v", ".cmfv", ".cmfa")

    fun parse(baseUrl: String, text: String): HlsPlaylist {
        val lines = text.lines().map { it.trim() }.filter { it.isNotEmpty() }
        if (lines.any { it.startsWith("#EXT-X-STREAM-INF") }) {
            return HlsPlaylist.Master(parseMaster(baseUrl, lines))
        }
        return HlsPlaylist.Media(parseMedia(baseUrl, lines))
    }

    private fun parseMaster(baseUrl: String, lines: List<String>): List<HlsVariant> {
        val variants = mutableListOf<HlsVariant>()
        var pendingAttrs: Map<String, String>? = null
        for (line in lines) {
            when {
                line.startsWith("#EXT-X-STREAM-INF") -> {
                    pendingAttrs = parseAttributes(line.substringAfter(':', ""))
                }
                line.startsWith("#") -> Unit
                else -> {
                    val attrs = pendingAttrs ?: emptyMap()
                    variants += HlsVariant(
                        bandwidth = attrs["BANDWIDTH"]?.toIntOrNull() ?: 0,
                        codecs = attrs["CODECS"] ?: "",
                        resolution = attrs["RESOLUTION"] ?: "",
                        uri = resolve(baseUrl, line)
                    )
                    pendingAttrs = null
                }
            }
        }
        return variants
    }

    private fun parseMedia(baseUrl: String, lines: List<String>): HlsMediaPlaylist {
        var targetDuration = 0
        var mediaSequence = 0
        var isVod = false
        var initSegmentUri: String? = null
        var currentKey: HlsKey? = null
        var pendingDuration = 0f
        var pendingRangeStart = -1L
        var pendingRangeLength = -1L
        val segments = mutableListOf<HlsSegment>()

        for (line in lines) {
            when {
                line.startsWith("#EXT-X-TARGETDURATION") -> {
                    targetDuration = line.substringAfter(':').trim().toIntOrNull() ?: 0
                }
                line.startsWith("#EXT-X-MEDIA-SEQUENCE") -> {
                    mediaSequence = line.substringAfter(':').trim().toIntOrNull() ?: 0
                }
                line.startsWith("#EXT-X-ENDLIST") -> isVod = true
                line.startsWith("#EXT-X-MAP") -> {
                    val attrs = parseAttributes(line.substringAfter(':', ""))
                    attrs["URI"]?.let { initSegmentUri = resolve(baseUrl, it) }
                }
                line.startsWith("#EXT-X-KEY") -> {
                    val attrs = parseAttributes(line.substringAfter(':', ""))
                    val method = attrs["METHOD"] ?: "NONE"
                    currentKey = if (method.equals("NONE", ignoreCase = true)) {
                        null
                    } else {
                        HlsKey(
                            method = method,
                            uri = attrs["URI"]?.let { resolve(baseUrl, it) },
                            ivHex = attrs["IV"]
                        )
                    }
                }
                line.startsWith("#EXT-X-BYTERANGE") -> {
                    val spec = line.substringAfter(':').trim()
                    val parts = spec.split('@')
                    pendingRangeLength = parts.getOrNull(0)?.trim()?.toLongOrNull() ?: -1L
                    pendingRangeStart = parts.getOrNull(1)?.trim()?.toLongOrNull() ?: -1L
                }
                line.startsWith("#EXTINF") -> {
                    pendingDuration = line.substringAfter(':').substringBefore(',').trim().toFloatOrNull() ?: 0f
                }
                line.startsWith("#") -> Unit
                else -> {
                    segments += HlsSegment(
                        uri = resolve(baseUrl, line),
                        durationSec = pendingDuration,
                        sequence = mediaSequence + segments.size,
                        key = currentKey,
                        rangeStart = pendingRangeStart,
                        rangeLength = pendingRangeLength
                    )
                    pendingDuration = 0f
                    pendingRangeStart = -1L
                    pendingRangeLength = -1L
                }
            }
        }

        // §4.2 format rule: ".ts" stays; a fragmented format is kept only if
        // an init segment URI exists, else the format is cleared to "".
        val firstExt = segments.firstOrNull()?.let { extensionOf(it.uri) } ?: ""
        val segmentFormat = when {
            firstExt.equals(".ts", ignoreCase = true) -> ".ts"
            firstExt.lowercase() in fragmentedExtensions -> if (initSegmentUri != null) firstExt else ""
            else -> firstExt
        }

        return HlsMediaPlaylist(
            segments = segments,
            initSegmentUri = initSegmentUri,
            segmentFormat = segmentFormat,
            isVod = isVod,
            targetDuration = targetDuration
        )
    }

    /** Resolves a possibly-relative playlist URI against the playlist URL. */
    fun resolve(baseUrl: String, uri: String): String {
        val trimmed = uri.trim()
        return runCatching { URI(baseUrl).resolve(trimmed).toString() }.getOrDefault(trimmed)
    }

    private fun extensionOf(uri: String): String {
        val path = uri.substringBefore('?').substringBefore('#')
        val dot = path.lastIndexOf('.')
        val slash = path.lastIndexOf('/')
        return if (dot > slash && dot >= 0) path.substring(dot) else ""
    }

    /** Parses an HLS attribute list (`KEY=value,KEY="quoted,value"`) . */
    private fun parseAttributes(text: String): Map<String, String> {
        val result = mutableMapOf<String, String>()
        var i = 0
        while (i < text.length) {
            val eq = text.indexOf('=', i)
            if (eq < 0) break
            val key = text.substring(i, eq).trim()
            var value: String
            var next: Int
            if (eq + 1 < text.length && text[eq + 1] == '"') {
                val endQuote = text.indexOf('"', eq + 2)
                if (endQuote < 0) {
                    value = text.substring(eq + 2)
                    next = text.length
                } else {
                    value = text.substring(eq + 2, endQuote)
                    next = endQuote + 1
                }
            } else {
                val comma = text.indexOf(',', eq + 1)
                if (comma < 0) {
                    value = text.substring(eq + 1).trim()
                    next = text.length
                } else {
                    value = text.substring(eq + 1, comma).trim()
                    next = comma
                }
            }
            if (key.isNotEmpty()) result[key] = value
            i = if (next < text.length && text[next] == ',') next + 1 else next
            if (next >= text.length) break
        }
        return result
    }
}

/**
 * §4.2 variant selection: sort ascending by bandwidth, take the variant at
 * index `size / 2` (median bandwidth).
 */
fun selectMedianVariant(variants: List<HlsVariant>): HlsVariant {
    require(variants.isNotEmpty()) { "No HLS variants to select from" }
    val sorted = variants.sortedBy { it.bandwidth }
    return sorted[sorted.size / 2]
}

// ---------------------------------------------------------------------------
// Errors (§4.2 errno vocabulary)
// ---------------------------------------------------------------------------

class HlsDownloadException(val errno: Int, message: String) : IOException(message) {
    companion object {
        const val ERRNO_UNKNOWN = 4000
        const val ERRNO_MANIFEST_SAVE_PATH = 4101
        const val ERRNO_MANIFEST_FILE_INVALID = 4102
        const val ERRNO_MANIFEST_URL = 4103
        const val ERRNO_MANIFEST_IO_STREAM = 4104
        const val ERRNO_MANIFEST_CONTENT = 4110
        const val ERRNO_DOWNLOAD_SAVE_PATH = 4201
        const val ERRNO_DOWNLOAD_FILE_INVALID = 4202
        const val ERRNO_DOWNLOAD_IO_STREAM = 4204
        const val ERRNO_NOT_SUPPORT_LIVE_STREAM = 4220
        const val ERRNO_TOO_MANY_REDIRECTS = 4221
        const val ERRNO_DOWNLOAD_QUEUE_TIME_OUT = 4222
        const val ERRNO_MERGE_FILE_INVALID = 4302
        const val ERRNO_MERGE_IO_STREAM = 4304
        const val ERRNO_MERGE_NO_SEGMENTS = 4330
        const val ERRNO_MERGE_DECRYPT_STREAM = 4331
        const val ERRNO_MERGE_FFMPEG = 4332
        const val ERRNO_MERGE_FFMPEG_OUTPUT_INVALID = 4333
        const val ERRNO_MERGE_CONTAINER_UNKNOWN = 4334
    }
}

// ---------------------------------------------------------------------------
// Remux seam (original: injected `MediaRemuxer`; desktop: ffmpeg `-c copy`)
// ---------------------------------------------------------------------------

fun interface HlsRemuxer {
    fun remux(input: File, output: File): Boolean
}

class FfmpegHlsRemuxer(private val ffmpegPath: String) : HlsRemuxer {
    override fun remux(input: File, output: File): Boolean {
        return runCatching {
            val cmd = listOf(
                ffmpegPath,
                "-y",
                "-i", input.absolutePath,
                "-c", "copy",
                output.absolutePath
            )
            val proc = ProcessBuilder(cmd).redirectErrorStream(true).start()
            // Drain output so the process cannot block on a full pipe.
            proc.inputStream.bufferedReader().use { it.readText() }
            proc.waitFor() == 0 && output.exists() && output.length() > 0
        }.getOrDefault(false)
    }
}

// ---------------------------------------------------------------------------
// Downloader (§4.2 orchestrator + segment workers)
// ---------------------------------------------------------------------------

class HlsDownloader(
    private val httpClient: HttpClient,
    private val remuxer: HlsRemuxer? = null
) {

    /**
     * Downloads the VOD HLS stream at [playlistUrl] into [outputFile].
     * [onProgress] receives 0f..1f, throttled to one call per 200 ms (§4.2).
     * Throws [HlsDownloadException] with a §4.2 errno on failure.
     */
    suspend fun download(
        playlistUrl: String,
        headers: Map<String, List<String>>,
        outputFile: File,
        workers: Int = 4,
        onProgress: (Float) -> Unit
    ): File = withContext(Dispatchers.IO) {
        if (playlistUrl.isBlank()) {
            throw HlsDownloadException(HlsDownloadException.ERRNO_MANIFEST_URL, "Empty m3u8 url")
        }
        val parent = outputFile.parentFile
            ?: throw HlsDownloadException(
                HlsDownloadException.ERRNO_MANIFEST_SAVE_PATH,
                "Output path has no parent directory: ${outputFile.path}"
            )
        parent.mkdirs()
        // Desktop equivalent of the original's segment dir: the original used
        // the target path with a trailing ".download" stripped; the desktop
        // download flow has no ".download" staging suffix, so the segment dir
        // is simply the output path + ".segments".
        val segmentDir = File(outputFile.path + ".segments")
        downloadPlaylist(playlistUrl, headers, outputFile, segmentDir, workers.coerceAtLeast(1), onProgress, depth = 0)
        outputFile
    }

    private suspend fun downloadPlaylist(
        playlistUrl: String,
        headers: Map<String, List<String>>,
        outputFile: File,
        segmentDir: File,
        workers: Int,
        onProgress: (Float) -> Unit,
        depth: Int
    ) {
        // §4.2 parse retry: allowed while s <= 2 (up to 2 retries / 3 attempts).
        var playlist: HlsPlaylist? = null
        var lastError: Exception? = null
        var s = 0
        while (s <= 2 && playlist == null) {
            try {
                val text = fetchText(playlistUrl, headers)
                if (text.isBlank()) {
                    throw HlsDownloadException(
                        HlsDownloadException.ERRNO_MANIFEST_FILE_INVALID,
                        "Manifest file invalid (empty) for $playlistUrl"
                    )
                }
                playlist = HlsParser.parse(playlistUrl, text)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                lastError = e
                s++
            }
        }
        val parsed = playlist ?: throw (lastError as? HlsDownloadException)
            ?: HlsDownloadException(HlsDownloadException.ERRNO_MANIFEST_IO_STREAM, "Failed to fetch manifest: ${lastError?.message}")

        when (parsed) {
            is HlsPlaylist.Master -> {
                if (parsed.variants.isEmpty()) {
                    throw HlsDownloadException(HlsDownloadException.ERRNO_MANIFEST_CONTENT, "Master playlist has no variants")
                }
                if (depth > 4) {
                    throw HlsDownloadException(HlsDownloadException.ERRNO_MANIFEST_CONTENT, "Master playlist nesting too deep")
                }
                val variant = selectMedianVariant(parsed.variants)
                downloadPlaylist(variant.uri, headers, outputFile, segmentDir, workers, onProgress, depth + 1)
            }
            is HlsPlaylist.Media -> downloadMedia(parsed.media, headers, outputFile, segmentDir, workers, onProgress)
        }
    }

    private suspend fun downloadMedia(
        media: HlsMediaPlaylist,
        headers: Map<String, List<String>>,
        outputFile: File,
        segmentDir: File,
        workers: Int,
        onProgress: (Float) -> Unit
    ) {
        if (media.segments.isEmpty()) {
            throw HlsDownloadException(HlsDownloadException.ERRNO_MANIFEST_CONTENT, "Media playlist has no segments")
        }
        if (!media.isVod) {
            // §4.2: VOD only — "Not support m3u8 live stream".
            throw HlsDownloadException(HlsDownloadException.ERRNO_NOT_SUPPORT_LIVE_STREAM, "Not support m3u8 live stream")
        }
        segmentDir.mkdirs()

        val count = media.segments.size
        // §4.2 merge head-room: count < 500 -> 5%, < 1000 -> 10%,
        // < 2000 -> 15%, else 20% of the progress range is reserved for the
        // merge phase; the original floors the head-room segment count at
        // max(10, count * f).
        val headRoomFraction = when {
            count < 500 -> 0.05f
            count < 1000 -> 0.10f
            count < 2000 -> 0.15f
            else -> 0.20f
        }
        val headRoomSegments = maxOf(10, (count * headRoomFraction).toInt())
        val progress = ProgressReporter(onProgress)

        // Init segment: 2-attempt loop, 200 ms sleep between attempts (§4.2).
        var initFile: File? = null
        if (media.initSegmentUri != null) {
            initFile = File(segmentDir, "init" + extensionOf(media.initSegmentUri).ifEmpty { ".bin" })
            if (!initFile.exists() || initFile.length() <= 0) {
                var attempt = 0
                var ok = false
                while (attempt < 2 && !ok) {
                    try {
                        val bytes = fetchBytes(media.initSegmentUri, headers)
                        if (bytes.isEmpty()) throw IOException("Empty init segment")
                        initFile.writeBytes(bytes)
                        ok = initFile.length() > 0
                    } catch (e: CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        if (attempt == 0) delay(200)
                    }
                    attempt++
                }
                if (!ok) {
                    throw HlsDownloadException(HlsDownloadException.ERRNO_DOWNLOAD_FILE_INVALID, "Failed to download init segment")
                }
            }
        }

        // AES key files: downloaded once per URI (§4.2 seen-set behaviour),
        // ahead of the segment workers that need them at merge time.
        val keyFiles = mutableMapOf<String, File>()
        val distinctKeyUris = media.segments.mapNotNull { it.key?.uri }.distinct()
        for ((index, keyUri) in distinctKeyUris.withIndex()) {
            val keyFile = File(segmentDir, "key_$index.bin")
            if (!keyFile.exists() || keyFile.length() <= 0) {
                val bytes = try {
                    fetchBytes(keyUri, headers)
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    throw HlsDownloadException(HlsDownloadException.ERRNO_DOWNLOAD_IO_STREAM, "Failed to download AES key: ${e.message}")
                }
                if (bytes.isEmpty()) {
                    throw HlsDownloadException(HlsDownloadException.ERRNO_DOWNLOAD_FILE_INVALID, "Empty AES key file")
                }
                keyFile.writeBytes(bytes)
            }
            keyFiles[keyUri] = keyFile
        }

        // Segment workers: `workers` coroutines pulling from a shared queue
        // filled in playlist order (§4.2).
        val queue = ConcurrentLinkedQueue(media.segments.mapIndexed { index, segment -> index to segment })
        // URI -> index of the segment entry that claimed it (the seen-set).
        // Keyed by claimant index so a re-queued retry of the *same* entry
        // is not mistaken for a duplicate claim by another entry.
        val seenUris = ConcurrentHashMap<String, Int>()
        val uriToFile = ConcurrentHashMap<String, File>()
        val attempts = ConcurrentHashMap<Int, AtomicInteger>()
        val completed = AtomicInteger(0)

        fun creditProgress() {
            val done = completed.incrementAndGet()
            val fraction = (1f - headRoomFraction) * (done.toFloat() / count.toFloat())
            progress.report(fraction.coerceIn(0f, 1f))
        }

        coroutineScope {
            val jobs = (0 until workers).map {
                async(Dispatchers.IO) {
                    while (true) {
                        val item = queue.poll() ?: break
                        val (index, segment) = item
                        val segmentFile = File(segmentDir, "seg_$index" + extensionOf(segment.uri).ifEmpty { ".bin" })
                        val claimant = seenUris.putIfAbsent(segment.uri, index)
                        if (claimant != null && claimant != index) {
                            // Duplicate URI: already claimed by another
                            // segment entry; credit progress and reuse its
                            // file at merge time.
                            creditProgress()
                            continue
                        }
                        uriToFile[segment.uri] = segmentFile
                        if (segmentFile.exists() && segmentFile.length() > 0) {
                            // Already on disk — skipped (§4.2 on-disk resume).
                            creditProgress()
                            continue
                        }
                        try {
                            val bytes = fetchBytes(segment.uri, headers)
                            if (bytes.isEmpty()) {
                                segmentFile.delete()
                                throw HlsDownloadException(
                                    HlsDownloadException.ERRNO_DOWNLOAD_FILE_INVALID,
                                    "Empty segment ${segment.uri}"
                                )
                            }
                            segmentFile.writeBytes(bytes)
                            creditProgress()
                        } catch (e: CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            // §4.2: re-queue before the retry decision; resubmission
                            // permitted while m <= 2, after which the whole task
                            // fails (coroutineScope cancels the sibling workers).
                            val m = attempts.computeIfAbsent(index) { AtomicInteger(0) }.incrementAndGet()
                            if (m <= 2) {
                                queue.add(item)
                            } else {
                                throw (e as? HlsDownloadException)
                                    ?: HlsDownloadException(
                                        HlsDownloadException.ERRNO_DOWNLOAD_QUEUE_TIME_OUT,
                                        "Segment download failed: ${e.message}"
                                    )
                            }
                        }
                    }
                }
            }
            jobs.awaitAll()
        }

        // Merge, in playlist order, into merge.tmp (§4.2).
        val mergeFile = File(segmentDir, "merge.tmp")
        mergeFile.outputStream().buffered().use { out ->
            if (initFile != null && initFile.exists()) {
                initFile.inputStream().buffered().use { it.copyTo(out) }
            }
            media.segments.forEachIndexed { index, segment ->
                val segmentFile = uriToFile[segment.uri]
                    ?: File(segmentDir, "seg_$index" + extensionOf(segment.uri).ifEmpty { ".bin" })
                if (!segmentFile.exists() || segmentFile.length() <= 0) {
                    throw HlsDownloadException(HlsDownloadException.ERRNO_MERGE_NO_SEGMENTS, "Missing segment file for ${segment.uri}")
                }
                val key = segment.key
                if (key != null && key.method.equals("AES-128", ignoreCase = true)) {
                    val keyFile = key.uri?.let { keyFiles[it] }
                        ?: throw HlsDownloadException(HlsDownloadException.ERRNO_MERGE_DECRYPT_STREAM, "AES key file missing")
                    val decrypted = decryptSegment(segmentFile.readBytes(), keyFile.readBytes(), key, segment.sequence)
                    out.write(decrypted)
                } else if (segment.rangeLength >= 0) {
                    segmentFile.inputStream().buffered().use { input ->
                        var toSkip = if (segment.rangeStart >= 0) segment.rangeStart else 0L
                        while (toSkip > 0) {
                            val skipped = input.skip(toSkip)
                            if (skipped <= 0) break
                            toSkip -= skipped
                        }
                        var remaining = segment.rangeLength
                        val buffer = ByteArray(8192)
                        while (remaining > 0) {
                            val read = input.read(buffer, 0, minOf(buffer.size.toLong(), remaining).toInt())
                            if (read < 0) break
                            out.write(buffer, 0, read)
                            remaining -= read
                        }
                    }
                } else {
                    segmentFile.inputStream().buffered().use { it.copyTo(out) }
                }
                // Merge-phase progress occupies the reserved head-room; the
                // original's head-room count is floored at max(10, count * f),
                // which only matters for tiny playlists where it saturates.
                val mergeFraction = (index + 1).toFloat() / maxOf(count, headRoomSegments).toFloat()
                progress.report((1f - headRoomFraction) + headRoomFraction * mergeFraction.coerceIn(0f, 1f))
            }
        }

        // Container decision (§4.2): ".ts" is renamed directly (no remux);
        // any other non-empty format is fragmented MP4 and must be remuxed.
        when {
            media.segmentFormat.equals(".ts", ignoreCase = true) -> {
                copyReplacing(mergeFile, outputFile)
            }
            media.segmentFormat.isNotEmpty() -> {
                val activeRemuxer = remuxer
                    ?: throw HlsDownloadException(HlsDownloadException.ERRNO_MERGE_FFMPEG, "Fragmented HLS requires a remuxer (ffmpeg) but none is available")
                val remuxed = File(segmentDir, "merge_remux.mp4")
                if (!activeRemuxer.remux(mergeFile, remuxed)) {
                    throw HlsDownloadException(HlsDownloadException.ERRNO_MERGE_FFMPEG, "HLS remux failed")
                }
                if (!remuxed.exists() || remuxed.length() <= 0) {
                    throw HlsDownloadException(HlsDownloadException.ERRNO_MERGE_FFMPEG_OUTPUT_INVALID, "HLS remux output invalid")
                }
                copyReplacing(remuxed, outputFile)
            }
            else -> throw HlsDownloadException(HlsDownloadException.ERRNO_MERGE_CONTAINER_UNKNOWN, "Unknown HLS container format")
        }

        if (!outputFile.exists() || outputFile.length() <= 0) {
            throw HlsDownloadException(HlsDownloadException.ERRNO_MERGE_FILE_INVALID, "Merged HLS output is empty")
        }
        segmentDir.deleteRecursively()
        progress.report(1f, force = true)
    }

    private fun decryptSegment(data: ByteArray, keyBytes: ByteArray, key: HlsKey, sequence: Int): ByteArray {
        return try {
            val iv: ByteArray = if (!key.ivHex.isNullOrBlank()) {
                decodeHex(key.ivHex)
            } else {
                // Faithful to §4.2 — the original's quirk: when no IV is
                // present, the IV is the sequence number's *binary string*
                // left-padded with '0' to 16 characters, taken as UTF-8
                // bytes (not the conventional 16-byte big-endian sequence).
                sequence.toString(2).padStart(16, '0').toByteArray(Charsets.UTF_8)
            }
            val cipher = Cipher.getInstance("AES/CBC/PKCS5Padding")
            cipher.init(Cipher.DECRYPT_MODE, SecretKeySpec(keyBytes, "AES"), IvParameterSpec(iv))
            cipher.doFinal(data)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            throw HlsDownloadException(HlsDownloadException.ERRNO_MERGE_DECRYPT_STREAM, "AES decrypt failed: ${e.message}")
        }
    }

    private fun decodeHex(hex: String): ByteArray {
        val cleaned = hex.trim().removePrefix("0x").removePrefix("0X")
        val padded = if (cleaned.length % 2 == 1) "0$cleaned" else cleaned
        return ByteArray(padded.length / 2) { i ->
            padded.substring(i * 2, i * 2 + 2).toInt(16).toByte()
        }
    }

    private fun copyReplacing(from: File, to: File) {
        to.parentFile?.mkdirs()
        from.inputStream().buffered().use { input ->
            to.outputStream().buffered().use { output -> input.copyTo(output) }
        }
    }

    private fun extensionOf(uri: String): String {
        val path = uri.substringBefore('?').substringBefore('#')
        val dot = path.lastIndexOf('.')
        val slash = path.lastIndexOf('/')
        return if (dot > slash && dot >= 0) path.substring(dot) else ""
    }

    private suspend fun fetchText(url: String, headers: Map<String, List<String>>): String {
        val response = try {
            httpClient.get(url) {
                headers.forEach { (name, values) -> values.forEach { value -> header(name, value) } }
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            throw HlsDownloadException(HlsDownloadException.ERRNO_MANIFEST_IO_STREAM, "Manifest fetch failed: ${e.message}")
        }
        if (response.status.value !in 200..299) {
            throw HlsDownloadException(HlsDownloadException.ERRNO_MANIFEST_IO_STREAM, "Manifest HTTP ${response.status.value}")
        }
        return response.bodyAsText()
    }

    private suspend fun fetchBytes(url: String, headers: Map<String, List<String>>): ByteArray {
        val response = try {
            httpClient.get(url) {
                headers.forEach { (name, values) -> values.forEach { value -> header(name, value) } }
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            throw HlsDownloadException(HlsDownloadException.ERRNO_DOWNLOAD_IO_STREAM, "Segment fetch failed: ${e.message}")
        }
        if (response.status.value !in 200..299) {
            throw HlsDownloadException(HlsDownloadException.ERRNO_DOWNLOAD_IO_STREAM, "Segment HTTP ${response.status.value} for $url")
        }
        return response.bodyAsBytes()
    }

    /** §4.2: progress callbacks throttled to one per 200 ms. */
    private class ProgressReporter(private val onProgress: (Float) -> Unit) {
        private val mutex = Mutex()
        private var lastReportMs = 0L
        private var lastValue = -1f

        fun report(value: Float, force: Boolean = false) {
            val now = System.currentTimeMillis()
            var shouldReport = false
            // Non-blocking guard: merge/download loops are sequential per
            // worker pool, and a dropped intermediate value is harmless.
            if (mutex.tryLock()) {
                try {
                    if (force || now - lastReportMs >= 200 || value >= 1f) {
                        lastReportMs = now
                        lastValue = value
                        shouldReport = true
                    }
                } finally {
                    mutex.unlock()
                }
            }
            if (shouldReport) onProgress(value)
        }

        @Suppress("unused")
        suspend fun reportSuspending(value: Float) {
            mutex.withLock { lastValue = value }
            onProgress(value)
        }
    }
}
