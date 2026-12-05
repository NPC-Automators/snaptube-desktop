package com.snaptube.desktop.engine

import io.ktor.client.HttpClient
import io.ktor.client.request.header
import io.ktor.client.request.prepareGet
import io.ktor.client.statement.bodyAsChannel
import io.ktor.http.HttpHeaders
import io.ktor.utils.io.readAvailable
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.longOrNull
import java.io.File
import java.io.RandomAccessFile

/**
 * One mtdownload-style segmented download (EXTRACTOR-RE §4.1).
 *
 * [sectionsFile] is the resume-state file; see the format note on
 * [MtDownloader]. [threads] is the hard worker limit (the original clamps
 * its `download_threads_per_task` preference to 1..10; the same clamp is
 * applied here). [cdnFallbackUrl] is swapped in once if a worker fails with
 * finalStatus 498. [speedLimitKbps] <= 0 means unlimited.
 */
data class MtDownloadRequest(
    val url: String,
    val headers: Map<String, List<String>> = emptyMap(),
    val outputFile: File,
    val sectionsFile: File,
    val threads: Int = 4,
    val cdnFallbackUrl: String? = null,
    val speedLimitKbps: Int = 0
)

/** Progress snapshot. [totalBytes] is -1 while the total size is unknown. */
data class MtProgress(val totalBytes: Long, val downloadedBytes: Long, val bytesPerSecond: Long)

/**
 * Segmented downloader ported from `com.wandoujia.mtdownload`
 * (EXTRACTOR-RE §4.1): dynamic split-of-largest scheduling ([MtScheduler]),
 * a coalescing downloaded-sections set as the resume state
 * ([DownloadSections]), health-score throttling ([HealthScore]) and CDN
 * fallback on status 498. Completion is verified by section coverage only —
 * the original has no hash check anywhere.
 *
 * Sections-file format (K7-A3, aligned with the original): the file is
 * the original's bare sections array (`[{"start":..,"length":..},...]`,
 * see [DownloadSections.toJson]); the total length is NOT in the file —
 * the original keeps it in the task record, and this port re-probes it
 * on resume (see [tryResume]). The pre-K7 desktop object shape
 * (`{"total":..,"sections":[...]}`) is still read tolerantly so an
 * interrupted download from an older build resumes instead of
 * restarting. Remaining divergences from the original, by design:
 * - **Pre-allocation:** the original's sparse 4 MiB+1 stepping writes are an
 *   Android-era quirk; the desktop equivalent is a single
 *   [RandomAccessFile.setLength].
 * - **Range header:** the original's construction lives in the unrecovered
 *   `o.u6b` (EXTRACTOR-RE §6.3); the standard form
 *   `Range: bytes=<start>-<endInclusive>` is used, as documented there.
 * - **Speed limiting:** simple aggregate token pacing (delay between
 *   buffers to hold the average rate), instead of the original's
 *   app-level traffic shaper.
 */
class MtDownloader(private val httpClient: HttpClient) {

    /**
     * Download [request], invoking [onProgress] at most every ~250 ms plus
     * once at completion. Returns the completed output file and deletes the
     * sections file on success. On failure or cancellation the sections file
     * is persisted (forced) so a later call can resume.
     *
     * @throws StopRequestException on validation, HTTP or IO failure.
     */
    suspend fun download(request: MtDownloadRequest, onProgress: (MtProgress) -> Unit): File {
        val scheme = request.url.substringBefore("://", missingDelimiterValue = "").lowercase()
        if (scheme != "http" && scheme != "https") {
            // The original raises StopRequestException("Invalid url: ...") with no code.
            throw StopRequestException(0, "Invalid url: ${request.url}")
        }
        if (request.outputFile.path.isBlank()) {
            throw StopRequestException(499, "file path is empty")
        }
        request.outputFile.parentFile?.mkdirs()
        request.sectionsFile.parentFile?.mkdirs()

        val engine = EngineState(request.sectionsFile)
        try {
            val resumed = tryResume(engine, request)
            if (resumed && engine.total > 0) {
                // Resume with a known total (legacy object sections file):
                // the original's reconstruction path, no probe needed.
                runRanged(request, engine, onProgress)
            } else {
                when (val probe = probe(request)) {
                    is ProbeResult.Ranged -> {
                        if (resumed && probe.total >= engine.sections.lastSectionEnd()) {
                            // K7-A3 bare-array resume: the sections file
                            // carries no total (the original keeps it in
                            // the task record); the probed total plays the
                            // task record's role for scheduling.
                            engine.total = probe.total
                            preallocate(request.outputFile, probe.total)
                            runRanged(request, engine, onProgress)
                        } else {
                            if (resumed) discardResume(engine, request)
                            engine.total = probe.total
                            preallocate(request.outputFile, probe.total)
                            runRanged(request, engine, onProgress)
                        }
                    }
                    is ProbeResult.SingleStream -> {
                        // Server ignores ranges: one sequential stream.
                        if (resumed) discardResume(engine, request)
                        engine.total = probe.total
                        if (probe.total > 0) preallocate(request.outputFile, probe.total)
                        runSequential(request.url, request, engine, onProgress)
                    }
                    ProbeResult.Unbounded -> {
                        // Probe failed / size unknown: single unbounded worker,
                        // total := downloaded at completion (per the original).
                        if (resumed) discardResume(engine, request)
                        runSequential(request.url, request, engine, onProgress)
                    }
                }
            }
        } catch (e: CancellationException) {
            // Pause support: persist sections before propagating cancellation.
            withContext(NonCancellable) { engine.persist() }
            throw e
        } catch (e: StopRequestException) {
            engine.persist()
            throw e
        } catch (e: Exception) {
            engine.persist()
            throw e
        }

        request.sectionsFile.delete()
        val downloaded = engine.downloadedBytes()
        onProgress(MtProgress(engine.total, downloaded, engine.lastBytesPerSecond))
        return request.outputFile
    }

    // ---------------------------------------------------------------- resume

    /**
     * The original's `Dispatcher.G(totalLength, sections)` reconstruction
     * (K7-A3): the sections file is the bare array; the total length
     * comes from OUTSIDE the file in the original (the task record).
     * Two cases here:
     *  - Legacy object file (`{"total":..,"sections":[...]}`): the total
     *    is known, so the original's full check applies —
     *    `outputFile.length() <= total && >= sections.lastSectionEnd()` —
     *    and on success the probe is skipped, as before.
     *  - Bare-array file (the current format): only the lower bound can
     *    be checked here; [download] then re-probes and the probed total
     *    plays the task record's role before scheduling.
     * On any mismatch both files are deleted and the download starts
     * fresh.
     */
    private fun tryResume(engine: EngineState, request: MtDownloadRequest): Boolean {
        val sectionsFile = request.sectionsFile
        val outputFile = request.outputFile
        if (!sectionsFile.exists()) return false
        if (!outputFile.exists()) {
            sectionsFile.delete()
            return false
        }
        val parsed = try {
            parseSectionsFile(sectionsFile.readText())
        } catch (e: Exception) {
            null
        }
        if (parsed == null || parsed.second.sections().isEmpty()) {
            outputFile.delete()
            sectionsFile.delete()
            return false
        }
        val (knownTotal, sections) = parsed
        val fileLength = outputFile.length()
        return if (fileLength >= sections.lastSectionEnd() &&
            (knownTotal == null || (knownTotal > 0 && fileLength <= knownTotal))
        ) {
            engine.sections = sections
            if (knownTotal != null && knownTotal > 0) engine.total = knownTotal
            true
        } else {
            outputFile.delete()
            sectionsFile.delete()
            false
        }
    }

    /** Drop a loaded resume state and its files (the probe disagreed with it). */
    private fun discardResume(engine: EngineState, request: MtDownloadRequest) {
        engine.sections = DownloadSections()
        engine.total = 0
        runCatching { request.outputFile.delete() }
        runCatching { request.sectionsFile.delete() }
    }

    /**
     * Sections-file parse (K7-A3). Current format: the original's bare
     * JSON array — returns `(null, sections)`. Legacy pre-K7 object
     * shape: returns `(total, sections)` with its stored total honoured.
     * Null on malformed input.
     */
    private fun parseSectionsFile(text: String): Pair<Long?, DownloadSections>? {
        val root = try {
            Json.parseToJsonElement(text)
        } catch (e: Exception) {
            return null
        }
        return when (root) {
            is JsonArray -> Pair(null, DownloadSections.fromJson(text))
            is JsonObject -> {
                val array = root["sections"] ?: return null
                val total = (root["total"] as? JsonPrimitive)?.longOrNull
                Pair(total, DownloadSections.fromJson(array.toString()))
            }
            else -> null
        }
    }

    // ----------------------------------------------------------------- probe

    private sealed interface ProbeResult {
        data class Ranged(val total: Long) : ProbeResult
        data class SingleStream(val total: Long) : ProbeResult
        object Unbounded : ProbeResult
    }

    /**
     * Total-size probe (the original's `mtdownload/b.java`, whose delegate
     * `o.iwb` is unrecovered): a ranged GET of the first byte.
     * 206 → total from `Content-Range`; 200 → server ignores ranges,
     * single-stream with total from `Content-Length`; any other status →
     * [StopRequestException.fromHttpCode]. A transport failure falls back to
     * a single unbounded worker, as in the original.
     */
    private suspend fun probe(request: MtDownloadRequest): ProbeResult {
        var result: ProbeResult = ProbeResult.Unbounded
        try {
            httpClient.prepareGet(request.url) {
                applyHeaders(request)
                header(HttpHeaders.Range, "bytes=0-0")
            }.execute { response ->
                when (val status = response.status.value) {
                    206 -> {
                        val contentRange = response.headers[HttpHeaders.ContentRange]
                        val total = contentRange?.substringAfterLast('/')?.trim()?.toLongOrNull()
                        result = if (total != null && total > 0) {
                            ProbeResult.Ranged(total)
                        } else {
                            ProbeResult.Unbounded
                        }
                    }
                    200 -> {
                        val length = response.headers[HttpHeaders.ContentLength]?.toLongOrNull() ?: -1L
                        result = ProbeResult.SingleStream(length)
                    }
                    else -> throw StopRequestException.fromHttpCode(status)
                }
            }
        } catch (e: StopRequestException) {
            throw e
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            result = ProbeResult.Unbounded
        }
        return result
    }

    private fun preallocate(outputFile: File, total: Long) {
        RandomAccessFile(outputFile, "rw").use { it.setLength(total) }
    }

    // ------------------------------------------------------- sequential mode

    /**
     * Single-stream download: used when the server ignores ranges (probe
     * 200) and as the unbounded fallback when the total is unknown. Sections
     * grow as one coalescing section from offset 0. Any worker error fails
     * the download (there is no ranged rescheduling without ranges).
     */
    private suspend fun runSequential(
        url: String,
        request: MtDownloadRequest,
        engine: EngineState,
        onProgress: (MtProgress) -> Unit
    ) {
        httpClient.prepareGet(url) {
            applyHeaders(request)
        }.execute { response ->
            val status = response.status.value
            if (status != 200) throw StopRequestException.fromHttpCode(status)
            val channel = response.bodyAsChannel()
            val buffer = ByteArray(BUFFER_SIZE)
            var pos = 0L
            RandomAccessFile(request.outputFile, "rw").use { raf ->
                raf.seek(0)
                while (true) {
                    val read = channel.readAvailable(buffer, 0, buffer.size)
                    if (read == -1) break
                    if (read == 0) continue
                    raf.write(buffer, 0, read)
                    engine.recordWrite(pos, read)?.let(onProgress)
                    pos += read
                    engine.throttle(read, request.speedLimitKbps)
                }
            }
            when {
                engine.total > 0 && pos < engine.total ->
                    throw StopRequestException(0, "Incomplete body: $pos of ${engine.total} bytes")
                engine.total > 0 && pos > engine.total ->
                    engine.total = pos // adopt the worker's total-size correction, as the original does
                engine.total <= 0 ->
                    engine.total = pos // total was unknown: total := downloaded at completion
            }
        }
    }

    // ----------------------------------------------------------- ranged mode

    /** Mutable per-worker state; [length] is shrunk in place by resize actions. */
    private class WorkerState(val start: Long, @Volatile var length: Long) {
        val end: Long get() = start + length
        fun range(): WorkerRange = WorkerRange(start, length)
    }

    private sealed interface WorkerOutcome {
        val state: WorkerState
        class Completed(override val state: WorkerState) : WorkerOutcome
        class Failed(override val state: WorkerState, val error: StopRequestException) : WorkerOutcome
    }

    /**
     * The scheduler loop (the original's `Dispatcher` state machine,
     * simplified to its downloading state): maintain the live worker list;
     * whenever a worker finishes or errors, recompute the plan via
     * [MtScheduler] with `HealthScore.softLimit(threads)`. A late error after
     * coverage completed still succeeds, per the original.
     */
    private suspend fun runRanged(
        request: MtDownloadRequest,
        engine: EngineState,
        onProgress: (MtProgress) -> Unit
    ) {
        val hardLimit = request.threads.coerceIn(1, 10)
        var workingUrl = request.url
        var cdnSwapped = false
        var lastError: StopRequestException? = null

        coroutineScope {
            val results = Channel<WorkerOutcome>(Channel.UNLIMITED)
            val order = mutableListOf<WorkerState>()
            val jobs = mutableMapOf<WorkerState, kotlinx.coroutines.Job>()

            fun launchWorker(start: Long, length: Long) {
                val state = WorkerState(start, length)
                val urlSnapshot = workingUrl
                val job = launch {
                    try {
                        runRangedWorker(state, urlSnapshot, request, engine, onProgress)
                        results.trySend(WorkerOutcome.Completed(state))
                    } catch (e: CancellationException) {
                        throw e
                    } catch (e: StopRequestException) {
                        results.trySend(WorkerOutcome.Failed(state, e))
                    } catch (e: Exception) {
                        results.trySend(WorkerOutcome.Failed(state, StopRequestException(0, e.message, e)))
                    }
                }
                order += state
                jobs[state] = job
            }

            try {
                while (true) {
                    if (engine.isComplete()) break
                    val softLimit = engine.withHealth { it.softLimit(hardLimit) }
                    val actions = MtScheduler.plan(
                        total = engine.total,
                        sections = engine.snapshotSections(),
                        workers = order.map { it.range() },
                        softLimit = softLimit
                    )
                    for (action in actions) {
                        when (action) {
                            is PlanAction.StartWorker -> launchWorker(action.start, action.length)
                            is PlanAction.ResizeWorker -> {
                                val target = order.getOrNull(action.workerIndex)
                                if (target != null && action.newLength < target.length) {
                                    target.length = action.newLength
                                }
                            }
                        }
                    }
                    if (jobs.isEmpty()) {
                        if (engine.isComplete()) break
                        // Soft limit exhausted with nothing live: the original's
                        // "schedule no thread error".
                        throw lastError ?: StopRequestException(0, "schedule no thread error")
                    }
                    val outcome = results.receive()
                    order.remove(outcome.state)
                    jobs.remove(outcome.state)
                    when (outcome) {
                        is WorkerOutcome.Completed ->
                            engine.withHealth { it.onWorkerComplete() }
                        is WorkerOutcome.Failed -> {
                            lastError = outcome.error
                            if (engine.isComplete()) break // late error, coverage complete: succeed
                            engine.withHealth { it.onError(outcome.error.finalStatus) }
                            if (outcome.error.finalStatus == 498 && !cdnSwapped &&
                                request.cdnFallbackUrl != null
                            ) {
                                workingUrl = request.cdnFallbackUrl
                                cdnSwapped = true
                            }
                        }
                    }
                }
            } finally {
                jobs.values.forEach { it.cancel() }
            }
        }

        if (!engine.isComplete()) {
            throw lastError ?: StopRequestException(0, "Download incomplete")
        }
    }

    /**
     * One ranged worker: GET its range, stream the body in 64 KiB buffers,
     * write via its own [RandomAccessFile] at offset, and merge-insert every
     * written sub-section into the shared [DownloadSections]. The range limit
     * is re-read each buffer, so a scheduler resize takes effect live.
     */
    private suspend fun runRangedWorker(
        state: WorkerState,
        url: String,
        request: MtDownloadRequest,
        engine: EngineState,
        onProgress: (MtProgress) -> Unit
    ) {
        httpClient.prepareGet(url) {
            applyHeaders(request)
            header(HttpHeaders.Range, "bytes=${state.start}-${state.end - 1}")
        }.execute { response ->
            val status = response.status.value
            if (status != 206) throw StopRequestException.fromHttpCode(status)
            val channel = response.bodyAsChannel()
            val buffer = ByteArray(BUFFER_SIZE)
            var pos = state.start
            RandomAccessFile(request.outputFile, "rw").use { raf ->
                raf.seek(state.start)
                while (pos < state.end) {
                    val want = minOf(buffer.size.toLong(), state.end - pos).toInt()
                    val read = channel.readAvailable(buffer, 0, want)
                    if (read == -1) break
                    if (read == 0) continue
                    raf.write(buffer, 0, read)
                    engine.recordWrite(pos, read)?.let(onProgress)
                    pos += read
                    engine.throttle(read, request.speedLimitKbps)
                }
            }
            if (pos < state.end) {
                throw StopRequestException(0, "Unexpected end of stream at $pos, expected ${state.end}")
            }
        }
    }

    private fun io.ktor.client.request.HttpRequestBuilder.applyHeaders(request: MtDownloadRequest) {
        for ((name, values) in request.headers) {
            for (value in values) header(name, value)
        }
    }

    // ------------------------------------------------------------ shared state

    /**
     * Mutex-guarded shared download state: the sections set, persistence
     * (at most every 1100 ms, as in the original, plus forced writes), the
     * health score and its 10 s progress window, the sliding-window speed
     * estimate, and the aggregate speed-limit pacer.
     */
    private class EngineState(private val sectionsFile: File) {
        private val mutex = Mutex()

        var sections: DownloadSections = DownloadSections()

        @Volatile
        var total: Long = -1L

        private val health = HealthScore()
        private var lastPersistMs = 0L
        private var lastProgressMs = 0L
        private var windowStartMs = System.currentTimeMillis()
        private var windowDownloaded = 0L
        private val samples = ArrayDeque<Pair<Long, Long>>()

        @Volatile
        var lastBytesPerSecond: Long = 0
            private set

        private val throttleLock = Any()
        private var throttleStartMs = 0L
        private var throttleBytes = 0L

        suspend fun <T> withHealth(block: (HealthScore) -> T): T = mutex.withLock { block(health) }

        suspend fun isComplete(): Boolean = mutex.withLock { sections.isComplete(total) }

        suspend fun downloadedBytes(): Long = mutex.withLock { sections.totalDownloaded() }

        suspend fun snapshotSections(): DownloadSections = mutex.withLock {
            val copy = DownloadSections()
            for (section in sections.sections()) copy.insert(section)
            copy
        }

        /**
         * Record one written buffer: merge-insert its sub-section, persist if
         * the 1100 ms interval elapsed, run the health progress window, and
         * return a progress snapshot if the ~250 ms report interval elapsed.
         */
        suspend fun recordWrite(start: Long, count: Int): MtProgress? = mutex.withLock {
            sections.insert(DownloadSection(start, count.toLong()))
            val now = System.currentTimeMillis()
            if (now - lastPersistMs >= PERSIST_INTERVAL_MS) {
                lastPersistMs = now
                writeSectionsFileLocked()
            }
            if (now - windowStartMs >= HealthScore.WINDOW_MS) {
                health.onProgressWindow(now - windowStartMs, sections.totalDownloaded() > windowDownloaded)
                windowStartMs = now
                windowDownloaded = sections.totalDownloaded()
            }
            val downloaded = sections.totalDownloaded()
            samples.addLast(now to downloaded)
            while (samples.size > 1 && now - samples.first().first > SPEED_WINDOW_MS) {
                samples.removeFirst()
            }
            lastBytesPerSecond = computeBytesPerSecondLocked(now, downloaded)
            if (now - lastProgressMs >= PROGRESS_INTERVAL_MS) {
                lastProgressMs = now
                MtProgress(total, downloaded, lastBytesPerSecond)
            } else {
                null
            }
        }

        private fun computeBytesPerSecondLocked(now: Long, downloaded: Long): Long {
            if (samples.size < 2) return 0L
            val (firstTime, firstBytes) = samples.first()
            val elapsed = now - firstTime
            if (elapsed <= 0) return 0L
            return (downloaded - firstBytes) * 1000L / elapsed
        }

        /** Forced persistence (completion is handled by deleting the file instead). */
        suspend fun persist() {
            mutex.withLock {
                lastPersistMs = System.currentTimeMillis()
                writeSectionsFileLocked()
            }
        }

        private fun writeSectionsFileLocked() {
            try {
                // K7-A3: the original's bare-array shape — no total in
                // the file (it lives in the task record / re-probe).
                sectionsFile.writeText(sections.toJson())
            } catch (e: Exception) {
                // Persistence is best-effort during the download; a failed
                // write only loses resume granularity, not the download.
            }
        }

        /**
         * Desktop simplification of the speed limit: aggregate token pacing —
         * after each buffer, delay if the average rate since the start is
         * ahead of [speedLimitKbps].
         */
        suspend fun throttle(bytes: Int, speedLimitKbps: Int) {
            if (speedLimitKbps <= 0) return
            val delayMs = synchronized(throttleLock) {
                val now = System.currentTimeMillis()
                if (throttleStartMs == 0L) throttleStartMs = now
                throttleBytes += bytes
                val bytesPerSecond = speedLimitKbps.toLong() * 1024L
                val expectedMs = throttleBytes * 1000L / bytesPerSecond
                val elapsed = now - throttleStartMs
                if (expectedMs > elapsed) expectedMs - elapsed else 0L
            }
            if (delayMs > 0) delay(delayMs)
        }
    }

    companion object {
        private const val BUFFER_SIZE = 64 * 1024
        private const val PERSIST_INTERVAL_MS = 1_100L
        private const val PROGRESS_INTERVAL_MS = 250L
        private const val SPEED_WINDOW_MS = 5_000L
    }
}
