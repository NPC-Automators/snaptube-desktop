package com.snaptube.desktop.engine

import com.snaptube.desktop.data.AppPaths
import com.snaptube.desktop.data.SnaptubeDatabase
import com.snaptube.desktop.model.AppSettings
import com.snaptube.desktop.model.BookmarkEntry
import com.snaptube.desktop.model.DownloadStatus
import com.snaptube.desktop.model.DownloadTask
import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.model.FormatOption
import com.snaptube.desktop.model.LargeFileItem
import com.snaptube.desktop.model.MediaKind
import com.snaptube.desktop.model.SubscriptionEntry
import com.snaptube.desktop.model.WebHistoryEntry
import com.snaptube.desktop.extractor.VideoAudioMuxPairing
import com.snaptube.desktop.util.FormatUtils
import io.ktor.client.HttpClient
import io.ktor.client.engine.cio.CIO
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import kotlinx.serialization.decodeFromString
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import java.io.File
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap

data class ProgressSnapshot(
    val progress: Float,
    val totalBytes: Long,
    val downloadedBytes: Long,
    val speedText: String,
    val etaText: String
)

class DownloadManager(
    private val db: SnaptubeDatabase = SnaptubeDatabase(),
    private val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.IO),
    private val ytDlpService: YtDlpService = YtDlpService(),
    private val httpClient: HttpClient = HttpClient(CIO)
) {
    private val _tasks = MutableStateFlow<List<DownloadTask>>(emptyList())
    val tasks: StateFlow<List<DownloadTask>> = _tasks.asStateFlow()

    private val _settings = MutableStateFlow(db.loadSettings())
    val settings: StateFlow<AppSettings> = _settings.asStateFlow()

    private val _subscriptions = MutableStateFlow(db.getSubscriptions())
    val subscriptions: StateFlow<List<SubscriptionEntry>> = _subscriptions.asStateFlow()

    private val _bookmarks = MutableStateFlow(db.getBookmarks())
    val bookmarks: StateFlow<List<BookmarkEntry>> = _bookmarks.asStateFlow()

    private val _webHistory = MutableStateFlow(db.getWebHistory())
    val webHistory: StateFlow<List<WebHistoryEntry>> = _webHistory.asStateFlow()

    private val _searchHistory = MutableStateFlow(db.getSearchHistory())
    val searchHistory: StateFlow<List<String>> = _searchHistory.asStateFlow()

    private val activeJobs = ConcurrentHashMap<String, Job>()
    private val activeProcesses = ConcurrentHashMap<String, Process>()
    private val taskCookiesOverrides = ConcurrentHashMap<String, String>()
    @Volatile
    private var concurrencySemaphore = Semaphore(_settings.value.maxConcurrentDownloads.coerceIn(1, 5))

    init {
        db.normalizeInterruptedTasksOnStartup()
        _tasks.value = db.getAllTasks()
    }

    fun shutdown() {
        activeProcesses.values.forEach { runCatching { it.destroyForcibly() } }
        activeProcesses.clear()
        scope.cancel()
        db.close()
    }

    fun updateSettings(transform: (AppSettings) -> AppSettings) {
        val updated = transform(_settings.value)
        _settings.value = updated
        db.saveSettings(updated)
        File(updated.downloadDir).mkdirs()
        if (updated.maxConcurrentDownloads != concurrencySemaphore.availablePermits) {
            concurrencySemaphore = Semaphore(updated.maxConcurrentDownloads.coerceIn(1, 5))
        }
    }

    fun recordSearch(query: String) {
        db.addSearchHistory(query)
        _searchHistory.value = db.getSearchHistory()
    }

    fun clearSearchHistory() {
        db.clearSearchHistory()
        _searchHistory.value = emptyList()
    }

    fun addSubscription(name: String, url: String, thumbnailUrl: String = "", platform: String = "YouTube") {
        val entry = SubscriptionEntry(
            id = "sub_${UUID.randomUUID().toString().take(8)}",
            name = name.trim().ifEmpty { "Channel" },
            url = FormatUtils.normalizeUrl(url),
            thumbnailUrl = thumbnailUrl,
            platform = platform
        )
        db.upsertSubscription(entry)
        _subscriptions.value = db.getSubscriptions()
    }

    fun removeSubscription(id: String) {
        db.deleteSubscription(id)
        _subscriptions.value = db.getSubscriptions()
    }

    fun addBookmark(title: String, url: String, siteName: String) {
        val entry = BookmarkEntry(
            id = "bm_${UUID.randomUUID().toString().take(8)}",
            title = title.trim().ifEmpty { url },
            url = FormatUtils.normalizeUrl(url),
            siteName = siteName
        )
        db.upsertBookmark(entry)
        _bookmarks.value = db.getBookmarks()
    }

    fun removeBookmark(id: String) {
        db.deleteBookmark(id)
        _bookmarks.value = db.getBookmarks()
    }

    fun recordWebVisit(title: String, url: String) {
        val norm = FormatUtils.normalizeUrl(url)
        val entry = WebHistoryEntry(
            id = FormatUtils.sha256(norm).take(16),
            title = title.trim().ifEmpty { norm },
            url = norm
        )
        db.addWebHistory(entry)
        _webHistory.value = db.getWebHistory()
    }

    fun clearWebHistory() {
        db.clearWebHistory()
        _webHistory.value = emptyList()
    }

    fun enqueueDownload(
        media: ExtractedMediaInfo,
        format: FormatOption,
        customTitle: String? = null,
        subtitleLang: String? = null,
        customDir: String = "",
        privateToVault: Boolean = false,
        referer: String = "",
        cookiesPathOverride: String = ""
    ): DownloadTask {
        val currentSettings = _settings.value
        val title = (customTitle?.trim()?.takeIf { it.isNotEmpty() } ?: media.title)
        // Wave K2 native path: a format carrying its own direct URL is
        // downloaded natively (MtDownloader / HlsDownloader) instead of via
        // yt-dlp. A video-only format also records its paired audio track
        // (§4.4 pairing) so the two can be muxed with ffmpeg after download.
        val nativeDirectUrl = format.downloadUrl?.takeIf { it.isNotBlank() } ?: ""
        val pairedAudio = if (nativeDirectUrl.isNotBlank()) {
            VideoAudioMuxPairing.pairFor(media, format)
        } else {
            null
        }
        val task = DownloadTask(
            id = UUID.randomUUID().toString().take(12),
            url = media.url,
            title = title,
            author = media.channelName,
            thumbnailUrl = media.thumbnailUrl,
            formatId = format.formatId,
            formatLabel = format.title,
            ytDlpSelector = format.ytDlpSelector,
            mediaKind = format.group,
            isClassicMp3 = format.isClassicMp3,
            mp3BitrateKbps = if (format.abrKbps > 0) format.abrKbps else currentSettings.defaultMp3Bitrate,
            subtitleLang = subtitleLang,
            status = DownloadStatus.QUEUED,
            totalBytes = format.estimatedBytes,
            customDir = customDir,
            referer = referer.trim(),
            durationSec = media.durationSec,
            isVaulted = privateToVault,
            directUrl = nativeDirectUrl,
            directHeadersJson = if (nativeDirectUrl.isNotBlank()) encodeHeaders(format.headers) else "",
            pairedAudioUrl = pairedAudio?.downloadUrl?.takeIf { it.isNotBlank() } ?: "",
            pairedAudioHeadersJson = pairedAudio?.let { encodeHeaders(it.headers) } ?: ""
        )
        if (cookiesPathOverride.isNotBlank()) {
            taskCookiesOverrides[task.id] = cookiesPathOverride
        }
        saveTask(task)
        launchDownloadJob(task)
        return task
    }

    fun enqueueQuickUrl(
        url: String,
        titleHint: String = "",
        preset: String = "720p",
        customTitle: String? = null,
        subtitleLang: String? = null,
        customDir: String = "",
        privateToVault: Boolean = false,
        referer: String = "",
        cookiesPathOverride: String = ""
    ): DownloadTask {
        val normalizedUrl = FormatUtils.normalizeUrl(url)
        val currentSettings = _settings.value
        val spec = resolveQuickPreset(preset, currentSettings.defaultMp3Bitrate)
        val initialTitle = customTitle?.trim()?.takeIf { it.isNotEmpty() }
            ?: titleHint.trim().takeIf { it.isNotEmpty() }
            ?: normalizedUrl
        val shouldResolveMetadata = customTitle.isNullOrBlank() &&
            (titleHint.isBlank() || FormatUtils.looksLikeMediaUrl(titleHint))

        val task = DownloadTask(
            id = UUID.randomUUID().toString().take(12),
            url = normalizedUrl,
            title = initialTitle,
            author = "",
            thumbnailUrl = "",
            formatId = spec.formatId,
            formatLabel = spec.formatLabel,
            ytDlpSelector = spec.ytDlpSelector,
            mediaKind = spec.mediaKind,
            isClassicMp3 = spec.isClassicMp3,
            mp3BitrateKbps = spec.mp3BitrateKbps,
            subtitleLang = subtitleLang,
            status = DownloadStatus.QUEUED,
            customDir = customDir,
            referer = referer.trim(),
            isVaulted = privateToVault
        )
        if (cookiesPathOverride.isNotBlank()) {
            taskCookiesOverrides[task.id] = cookiesPathOverride
        }
        saveTask(task)
        launchDownloadJob(task, resolveMetadataFirst = shouldResolveMetadata || task.thumbnailUrl.isBlank())
        return task
    }

    fun enqueueBatch(items: List<DownloadTask>) {
        items.forEach { task ->
            saveTask(task)
            launchDownloadJob(task)
        }
    }

    fun pauseTask(taskId: String) {
        activeProcesses.remove(taskId)?.let { proc ->
            runCatching { proc.destroyForcibly() }
        }
        activeJobs.remove(taskId)?.cancel()
        updateTask(taskId) {
            it.copy(status = DownloadStatus.PAUSED, speedText = "", etaText = "")
        }
    }

    fun pauseAllActive() {
        _tasks.value.filter {
            !it.isTrashed && it.status in setOf(
                DownloadStatus.QUEUED,
                DownloadStatus.EXTRACTING,
                DownloadStatus.DOWNLOADING,
                DownloadStatus.PROCESSING
            )
        }.forEach { pauseTask(it.id) }
    }

    fun resumeAllPausedOrFailed() {
        _tasks.value.filter {
            !it.isTrashed && it.status in setOf(DownloadStatus.PAUSED, DownloadStatus.FAILED)
        }.forEach { resumeTask(it.id) }
    }

    fun clearFailedTasks() {
        _tasks.value.filter { !it.isTrashed && it.status == DownloadStatus.FAILED }
            .forEach { deletePermanently(it.id) }
    }

    fun resumeTask(taskId: String) {
        val existing = _tasks.value.firstOrNull { it.id == taskId } ?: return
        val resumed = existing.copy(
            status = DownloadStatus.QUEUED,
            errorMessage = null,
            speedText = "",
            etaText = ""
        )
        saveTask(resumed)
        launchDownloadJob(resumed)
    }

    fun moveToTrash(taskId: String) {
        pauseIfRunning(taskId)
        updateTask(taskId) { it.copy(isTrashed = true) }
    }

    fun restoreFromTrash(taskId: String) {
        updateTask(taskId) { it.copy(isTrashed = false) }
    }

    fun emptyTrash() {
        _tasks.value.filter { it.isTrashed }.forEach { deletePermanently(it.id) }
    }

    fun deletePermanently(taskId: String) {
        pauseIfRunning(taskId)
        val existing = _tasks.value.firstOrNull { it.id == taskId }
        if (existing != null) {
            if (existing.filePath.isNotBlank()) runCatching { File(existing.filePath).delete() }
            if (existing.subtitlePath.isNotBlank()) runCatching { File(existing.subtitlePath).delete() }
        }
        db.deleteTaskPermanently(taskId)
        _tasks.update { list -> list.filterNot { it.id == taskId } }
    }

    fun toggleVault(taskId: String, vaulted: Boolean) {
        val existing = _tasks.value.firstOrNull { it.id == taskId } ?: return
        var newPath = existing.filePath
        if (existing.filePath.isNotBlank()) {
            val src = File(existing.filePath)
            if (src.exists()) {
                val targetDir = if (vaulted) {
                    AppPaths.vaultDir
                } else {
                    File(existing.customDir.ifBlank { _settings.value.downloadDir })
                }
                targetDir.mkdirs()
                val dst = File(targetDir, src.name)
                if (src.absolutePath != dst.absolutePath) {
                    runCatching {
                        Files.move(src.toPath(), dst.toPath(), StandardCopyOption.REPLACE_EXISTING)
                        newPath = dst.absolutePath
                    }
                }
            }
        }
        updateTask(taskId) { it.copy(isVaulted = vaulted, filePath = newPath) }
    }

    fun renameTask(taskId: String, newTitle: String) {
        val cleaned = FormatUtils.sanitizeFileName(newTitle)
        val existing = _tasks.value.firstOrNull { it.id == taskId } ?: return
        var updatedPath = existing.filePath
        if (existing.filePath.isNotBlank()) {
            val currentFile = File(existing.filePath)
            if (currentFile.exists()) {
                val ext = currentFile.extension
                val target = File(currentFile.parentFile, if (ext.isNotEmpty()) "$cleaned.$ext" else cleaned)
                if (currentFile.renameTo(target)) {
                    updatedPath = target.absolutePath
                }
            }
        }
        updateTask(taskId) { it.copy(title = newTitle.trim().ifEmpty { it.title }, filePath = updatedPath) }
    }

    suspend fun convertLocalVideoToMp3(taskId: String): Result<DownloadTask> = withContext(Dispatchers.IO) {
        val sourceTask = _tasks.value.firstOrNull { it.id == taskId }
            ?: return@withContext Result.failure(IllegalArgumentException("Source task not found"))
        val srcFile = File(sourceTask.filePath)
        if (!srcFile.exists()) {
            return@withContext Result.failure(IllegalStateException("Source media file missing on disk"))
        }
        val ffmpeg = ToolchainLocator.findFfmpegPath()
            ?: return@withContext Result.failure(IllegalStateException("FFmpeg executable not found"))

        val bitrate = _settings.value.defaultMp3Bitrate
        val baseName = FormatUtils.sanitizeFileName(sourceTask.title)
        val outDir = srcFile.parentFile ?: File(_settings.value.downloadDir)
        var outFile = File(outDir, "$baseName.mp3")
        if (outFile.exists()) {
            outFile = File(outDir, "${baseName}_${System.currentTimeMillis() % 10000}.mp3")
        }

        val cmd = listOf(
            ffmpeg,
            "-y",
            "-i", srcFile.absolutePath,
            "-vn",
            "-codec:a", "libmp3lame",
            "-b:a", "${bitrate}k",
            "-map_metadata", "0",
            outFile.absolutePath
        )
        runCatching {
            val proc = ProcessBuilder(cmd).redirectErrorStream(true).start()
            val log = proc.inputStream.bufferedReader().readText()
            val exit = proc.waitFor()
            if (exit != 0 || !outFile.exists()) {
                throw IllegalStateException("FFmpeg MP3 conversion failed: ${log.lineSequence().lastOrNull().orEmpty()}")
            }
            val newTask = DownloadTask(
                id = "mp3_${UUID.randomUUID().toString().take(8)}",
                url = sourceTask.url,
                title = "${sourceTask.title} (MP3)",
                author = sourceTask.author,
                thumbnailUrl = sourceTask.thumbnailUrl,
                formatId = "ffmpeg_mp3_$bitrate",
                formatLabel = "Classic MP3 ${bitrate}K",
                ytDlpSelector = "local_convert",
                mediaKind = MediaKind.AUDIO,
                isClassicMp3 = true,
                mp3BitrateKbps = bitrate,
                status = DownloadStatus.COMPLETED,
                progress = 1f,
                totalBytes = outFile.length(),
                downloadedBytes = outFile.length(),
                filePath = outFile.absolutePath,
                durationSec = sourceTask.durationSec,
                isVaulted = sourceTask.isVaulted
            )
            saveTask(newTask)
            newTask
        }
    }

    suspend fun scanDownloadDirectory(): Int = withContext(Dispatchers.IO) {
        val dir = File(_settings.value.downloadDir)
        if (!dir.exists()) return@withContext 0
        val knownPaths = _tasks.value.map { it.filePath }.toSet()
        val videoExts = setOf("mp4", "mkv", "webm", "mov", "avi")
        val audioExts = setOf("mp3", "m4a", "opus", "ogg", "aac", "flac", "wav")
        var imported = 0
        dir.listFiles()?.filter { it.isFile && it.absolutePath !in knownPaths }?.forEach { file ->
            val ext = file.extension.lowercase()
            val kind = when {
                ext in videoExts -> MediaKind.VIDEO
                ext in audioExts -> MediaKind.AUDIO
                else -> null
            } ?: return@forEach
            val importedTask = DownloadTask(
                id = "scan_${UUID.randomUUID().toString().take(8)}",
                url = file.toURI().toString(),
                title = file.nameWithoutExtension,
                author = "Local Media",
                formatId = "local_$ext",
                formatLabel = ext.uppercase(),
                ytDlpSelector = "local",
                mediaKind = kind,
                isClassicMp3 = ext == "mp3",
                status = DownloadStatus.COMPLETED,
                progress = 1f,
                totalBytes = file.length(),
                downloadedBytes = file.length(),
                filePath = file.absolutePath
            )
            saveTask(importedTask)
            imported++
        }
        imported
    }

    suspend fun scanLargeFiles(minSizeBytes: Long = 20L * 1024L * 1024L): List<LargeFileItem> =
        withContext(Dispatchers.IO) {
            val dir = File(_settings.value.downloadDir)
            if (!dir.exists()) return@withContext emptyList()
            dir.walkTopDown()
                .filter { it.isFile && it.length() >= minSizeBytes }
                .map { LargeFileItem(it.absolutePath, it.name, it.length(), it.lastModified()) }
                .sortedByDescending { it.sizeBytes }
                .toList()
        }

    suspend fun scanJunkBreakdown(): Pair<Long, Long> = withContext(Dispatchers.IO) {
        val partialJunk = File(_settings.value.downloadDir)
            .takeIf { it.exists() }
            ?.walkTopDown()
            ?.filter { it.isFile && (it.name.endsWith(".part") || it.name.endsWith(".ytdl") || it.name.endsWith(".temp")) }
            ?.sumOf { it.length() } ?: 0L
        val cacheJunk = AppPaths.cacheDir.walkTopDown().filter { it.isFile }.sumOf { it.length() }
        partialJunk to cacheJunk
    }

    suspend fun cleanJunkAndCache(): Long = withContext(Dispatchers.IO) {
        var freed = 0L
        File(_settings.value.downloadDir).takeIf { it.exists() }?.walkTopDown()
            ?.filter { it.isFile && (it.name.endsWith(".part") || it.name.endsWith(".ytdl") || it.name.endsWith(".temp")) }
            ?.forEach { f ->
                val len = f.length()
                if (f.delete()) freed += len
            }
        AppPaths.cacheDir.walkTopDown().filter { it.isFile }.forEach { f ->
            val len = f.length()
            if (f.delete()) freed += len
        }
        freed
    }

    private fun pauseIfRunning(taskId: String) {
        activeProcesses.remove(taskId)?.let { runCatching { it.destroyForcibly() } }
        activeJobs.remove(taskId)?.cancel()
    }

    private fun launchDownloadJob(task: DownloadTask, resolveMetadataFirst: Boolean = false) {
        activeJobs[task.id]?.cancel()
        val job = scope.launch {
            concurrencySemaphore.withPermit {
                if (resolveMetadataFirst) {
                    resolveQuickTaskMetadata(task.id)
                }
                executeDownload(task.id)
            }
        }
        activeJobs[task.id] = job
    }

    private suspend fun resolveQuickTaskMetadata(taskId: String) {
        val current = _tasks.value.firstOrNull { it.id == taskId } ?: return
        if (current.status == DownloadStatus.PAUSED || current.isTrashed) return
        updateTask(taskId) { it.copy(status = DownloadStatus.EXTRACTING, errorMessage = null) }
        val cookies = taskCookiesOverrides[taskId]?.takeIf { File(it).isFile }
            ?: _settings.value.cookiesFilePath
        ytDlpService.extractInfo(current.url, cookies).onSuccess { info ->
            updateTask(taskId) { latest ->
                if (latest.status == DownloadStatus.PAUSED) return@updateTask latest
                val keepCustomTitle = !FormatUtils.looksLikeMediaUrl(latest.title) && latest.title != current.url
                latest.copy(
                    title = if (keepCustomTitle) latest.title else info.title.ifBlank { latest.title },
                    author = info.channelName.ifBlank { latest.author },
                    thumbnailUrl = info.thumbnailUrl.ifBlank { latest.thumbnailUrl },
                    durationSec = if (info.durationSec > 0) info.durationSec else latest.durationSec
                )
            }
        }
    }

    // Suspend since Wave K2: the only call site is inside the coroutine
    // launched by launchDownloadJob (scope.launch + withPermit), and the
    // native branch below calls suspend downloaders. The yt-dlp body is
    // unchanged (its process IO was already blocking in practice).
    private suspend fun executeDownload(taskId: String) {
        val task = _tasks.value.firstOrNull { it.id == taskId } ?: return
        val currentSettings = _settings.value
        val downloadDir = when {
            task.isVaulted -> AppPaths.vaultDir
            task.customDir.isNotBlank() -> File(task.customDir)
            else -> File(currentSettings.downloadDir)
        }.apply { mkdirs() }

        // Wave K2: tasks with a native direct URL bypass yt-dlp entirely.
        // Wave K4c: a SABR URL (carrying a __sabr descriptor) routes to
        // the SABR data source instead of Mt/HLS.
        if (task.directUrl.isNotBlank()) {
            if (com.snaptube.desktop.extractor.sabr.SabrUrl.isSabrUrl(task.directUrl)) {
                executeSabrDownload(taskId, downloadDir)
            } else {
                executeNativeDownload(taskId, downloadDir)
            }
            return
        }

        val cmdPrefix = ToolchainLocator.findYtDlpCommand()
        if (cmdPrefix == null) {
            updateTask(taskId) {
                it.copy(
                    status = DownloadStatus.FAILED,
                    errorMessage = "yt-dlp not found on PATH or uv"
                )
            }
            return
        }

        val safeBase = FormatUtils.sanitizeFileName(task.title)
        val outputTemplate = File(downloadDir, "$safeBase [${task.formatId}].%(ext)s").absolutePath

        val cmd = buildList {
            addAll(cmdPrefix)
            add("--newline")
            add("--progress")
            add("--continue")
            add("--no-warnings")
            add("-f")
            add(task.ytDlpSelector)

            if (currentSettings.speedLimitKbps > 0) {
                add("--limit-rate")
                add("${currentSettings.speedLimitKbps}K")
            }

            ToolchainLocator.findFfmpegPath()?.let { ff ->
                add("--ffmpeg-location")
                add(File(ff).parent ?: ff)
            }

            if (task.isClassicMp3 || (task.mediaKind == MediaKind.AUDIO && task.formatLabel.contains("MP3", ignoreCase = true))) {
                add("-x")
                add("--audio-format")
                add("mp3")
                add("--audio-quality")
                add("${task.mp3BitrateKbps}K")
            } else if (task.mediaKind == MediaKind.VIDEO) {
                add("--merge-output-format")
                add("mp4")
            }

            if (currentSettings.embedMetadata) {
                add("--add-metadata")
                add("--embed-thumbnail")
            }

            if (!task.subtitleLang.isNullOrBlank()) {
                add("--write-subs")
                add("--write-auto-subs")
                add("--sub-langs")
                add(task.subtitleLang)
                add("--convert-subs")
                add("srt")
            }

            val effectiveCookies = taskCookiesOverrides[taskId]?.takeIf { File(it).isFile }
                ?: currentSettings.cookiesFilePath.takeIf { it.isNotBlank() && File(it).isFile }
            if (effectiveCookies != null) {
                add("--cookies")
                add(effectiveCookies)
            }

            if (task.referer.isNotBlank()) {
                add("--referer")
                add(task.referer)
            }

            add("--print")
            add("after_move:FINAL_FILE=%(filepath)s")
            add("-o")
            add(outputTemplate)
            add(task.url)
        }

        updateTask(taskId) { it.copy(status = DownloadStatus.EXTRACTING, errorMessage = null) }

        try {
            val proc = ProcessBuilder(cmd).redirectErrorStream(true).start()
            activeProcesses[taskId] = proc
            var finalFilePath = ""
            var lastErrorLine = ""

            proc.inputStream.bufferedReader().useLines { lines ->
                for (line in lines) {
                    val trimmed = line.trim()
                    if (trimmed.isEmpty()) continue
                    if (trimmed.startsWith("FINAL_FILE=")) {
                        finalFilePath = trimmed.removePrefix("FINAL_FILE=").trim()
                        continue
                    }
                    if (trimmed.startsWith("[Merger]") ||
                        trimmed.startsWith("[ExtractAudio]") ||
                        trimmed.startsWith("[EmbedThumbnail]") ||
                        trimmed.startsWith("[Metadata]")
                    ) {
                        updateTask(taskId) {
                            it.copy(
                                status = DownloadStatus.PROCESSING,
                                progress = it.progress.coerceAtLeast(0.95f),
                                speedText = "Converting / Muxing...",
                                etaText = ""
                            )
                        }
                        continue
                    }
                    val snap = parseYtDlpProgressLine(trimmed)
                    if (snap != null) {
                        updateTask(taskId) {
                            it.copy(
                                status = DownloadStatus.DOWNLOADING,
                                progress = snap.progress,
                                totalBytes = if (snap.totalBytes > 0) snap.totalBytes else it.totalBytes,
                                downloadedBytes = snap.downloadedBytes,
                                speedText = snap.speedText,
                                etaText = snap.etaText
                            )
                        }
                    } else if (trimmed.startsWith("ERROR:")) {
                        lastErrorLine = trimmed
                    }
                }
            }

            val exitCode = proc.waitFor()
            activeProcesses.remove(taskId)
            activeJobs.remove(taskId)

            val latest = _tasks.value.firstOrNull { it.id == taskId } ?: return
            if (latest.status == DownloadStatus.PAUSED) return

            if (exitCode == 0) {
                val resolvedFile = resolveFinalFile(finalFilePath, downloadDir, safeBase, task.formatId)
                val finalSize = resolvedFile?.length() ?: latest.totalBytes
                val subFile = resolvedFile?.let { findSiblingSubtitle(it) }?.absolutePath.orEmpty()
                updateTask(taskId) {
                    it.copy(
                        status = DownloadStatus.COMPLETED,
                        progress = 1f,
                        speedText = "",
                        etaText = "",
                        totalBytes = finalSize,
                        downloadedBytes = finalSize,
                        filePath = resolvedFile?.absolutePath ?: finalFilePath,
                        subtitlePath = subFile,
                        errorMessage = null
                    )
                }
                if (currentSettings.desktopNotifications) {
                    sendDesktopNotification("Snaptube Desktop", "Downloaded: ${latest.title}")
                }
            } else {
                updateTask(taskId) {
                    it.copy(
                        status = DownloadStatus.FAILED,
                        speedText = "",
                        etaText = "",
                        errorMessage = lastErrorLine.ifEmpty { "Download failed (exit $exitCode)" }
                    )
                }
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            activeProcesses.remove(taskId)
            activeJobs.remove(taskId)
            val latest = _tasks.value.firstOrNull { it.id == taskId }
            if (latest != null && latest.status != DownloadStatus.PAUSED) {
                updateTask(taskId) {
                    it.copy(
                        status = DownloadStatus.FAILED,
                        speedText = "",
                        etaText = "",
                        errorMessage = e.message ?: "Unexpected download error"
                    )
                }
            }
        }
    }

    /**
     * Wave K2 native download path (§4.1 mtdownload / §4.2 HLS / §4.4
     * pairing + ffmpeg as the mux executor per §6.1).
     *
     * Subtitles are intentionally skipped on this path (documented in
     * docs/EXTRACTOR-IMPL.md): native formats carry no subtitle files, and
     * subtitle download stays a yt-dlp-path feature for now.
     *
     * Cancellation: pauseTask cancels the owning job, so a
     * [CancellationException] out of the downloaders propagates and the
     * status stays PAUSED, mirroring the yt-dlp path.
     */
    private suspend fun executeNativeDownload(taskId: String, downloadDir: File) {
        val task = _tasks.value.firstOrNull { it.id == taskId } ?: return
        val currentSettings = _settings.value
        updateTask(taskId) { it.copy(status = DownloadStatus.EXTRACTING, errorMessage = null) }
        try {
            val headers = decodeHeaders(task.directHeadersJson)
            val safeBase = FormatUtils.sanitizeFileName(task.title)
            val isHls = task.directUrl.substringBefore('?').endsWith(".m3u8", ignoreCase = true)
            // Extension from the direct URL's container, default mp4. (The
            // task record has no container column; the URL extension is the
            // desktop-faithful source — see EXTRACTOR-IMPL.md.)
            val ext = task.directUrl.substringBefore('?').substringAfterLast('.', "")
                .takeIf { it.isNotBlank() && it.length <= 5 && !isHls } ?: "mp4"
            val finalExt = if (task.isClassicMp3) "mp3" else ext
            val finalFile = File(downloadDir, "$safeBase [${task.formatId}].$finalExt")
            val needsPairMux = task.pairedAudioUrl.isNotBlank()
            val workingFile = if (needsPairMux || task.isClassicMp3) {
                File(downloadDir, "$safeBase [${task.formatId}].video.$ext")
            } else {
                finalFile
            }

            updateTask(taskId) { it.copy(status = DownloadStatus.DOWNLOADING) }
            if (isHls) {
                val remuxer = ToolchainLocator.findFfmpegPath()?.let { FfmpegHlsRemuxer(it) }
                HlsDownloader(httpClient, remuxer).download(
                    playlistUrl = task.directUrl,
                    headers = headers,
                    outputFile = workingFile,
                    workers = 4
                ) { fraction ->
                    updateTask(taskId) { latest ->
                        if (latest.status == DownloadStatus.PAUSED) latest else latest.copy(
                            status = DownloadStatus.DOWNLOADING,
                            progress = fraction.coerceIn(0f, 1f),
                            totalBytes = if (latest.totalBytes > 0) latest.totalBytes else 0L,
                            downloadedBytes = if (latest.totalBytes > 0) {
                                (latest.totalBytes * fraction).toLong()
                            } else {
                                latest.downloadedBytes
                            }
                        )
                    }
                }
            } else {
                MtDownloader(httpClient).download(
                    MtDownloadRequest(
                        url = task.directUrl,
                        headers = headers,
                        outputFile = workingFile,
                        sectionsFile = File(downloadDir, workingFile.name + ".sections.json"),
                        threads = 4,
                        speedLimitKbps = currentSettings.speedLimitKbps
                    )
                ) { progress ->
                    updateTask(taskId) { latest ->
                        if (latest.status == DownloadStatus.PAUSED) latest else latest.copy(
                            status = DownloadStatus.DOWNLOADING,
                            progress = if (progress.totalBytes > 0) {
                                (progress.downloadedBytes.toFloat() / progress.totalBytes.toFloat()).coerceIn(0f, 1f)
                            } else {
                                latest.progress
                            },
                            totalBytes = if (progress.totalBytes > 0) progress.totalBytes else latest.totalBytes,
                            downloadedBytes = progress.downloadedBytes,
                            speedText = if (progress.bytesPerSecond > 0) {
                                FormatUtils.formatBytes(progress.bytesPerSecond) + "/s"
                            } else {
                                ""
                            },
                            etaText = ""
                        )
                    }
                }
            }

            var producedFile = workingFile

            // §4.4 pairing, executed: mux the paired audio in with ffmpeg
            // (the ffmpeg executor role per §6.1; pairing itself decided
            // the URLs at enqueue time).
            if (needsPairMux) {
                val ffmpeg = ToolchainLocator.findFfmpegPath()
                    ?: throw IllegalStateException("FFmpeg not found: required to mux the paired audio track")
                val audioFile = File(downloadDir, "$safeBase [${task.formatId}].audio.tmp")
                val audioHeaders = decodeHeaders(task.pairedAudioHeadersJson)
                MtDownloader(httpClient).download(
                    MtDownloadRequest(
                        url = task.pairedAudioUrl,
                        headers = audioHeaders,
                        outputFile = audioFile,
                        sectionsFile = File(downloadDir, audioFile.name + ".sections.json"),
                        threads = 4,
                        speedLimitKbps = currentSettings.speedLimitKbps
                    )
                ) { /* audio progress is not surfaced separately */ }
                updateTask(taskId) {
                    it.copy(status = DownloadStatus.PROCESSING, progress = it.progress.coerceAtLeast(0.95f), speedText = "Converting / Muxing...", etaText = "")
                }
                val muxTarget = if (task.isClassicMp3) {
                    File(downloadDir, "$safeBase [${task.formatId}].muxed.$ext")
                } else {
                    finalFile
                }
                val muxCmd = listOf(
                    ffmpeg,
                    "-y",
                    "-i", workingFile.absolutePath,
                    "-i", audioFile.absolutePath,
                    "-c", "copy",
                    "-map", "0:v:0",
                    "-map", "1:a:0",
                    muxTarget.absolutePath
                )
                val muxLog = runFfmpegForNative(muxCmd)
                if (!muxTarget.exists() || muxTarget.length() <= 0) {
                    throw IllegalStateException("FFmpeg mux failed: ${muxLog.lineSequence().lastOrNull().orEmpty()}")
                }
                runCatching { workingFile.delete() }
                runCatching { audioFile.delete() }
                runCatching { File(downloadDir, audioFile.name + ".sections.json").delete() }
                producedFile = muxTarget
            }

            // Classic MP3: mirror convertLocalVideoToMp3's ffmpeg shape.
            if (task.isClassicMp3) {
                val ffmpeg = ToolchainLocator.findFfmpegPath()
                    ?: throw IllegalStateException("FFmpeg not found: required for Classic MP3 conversion")
                updateTask(taskId) {
                    it.copy(status = DownloadStatus.PROCESSING, progress = it.progress.coerceAtLeast(0.95f), speedText = "Converting / Muxing...", etaText = "")
                }
                val mp3Cmd = listOf(
                    ffmpeg,
                    "-y",
                    "-i", producedFile.absolutePath,
                    "-vn",
                    "-codec:a", "libmp3lame",
                    "-b:a", "${task.mp3BitrateKbps}k",
                    "-map_metadata", "0",
                    finalFile.absolutePath
                )
                val mp3Log = runFfmpegForNative(mp3Cmd)
                if (!finalFile.exists() || finalFile.length() <= 0) {
                    throw IllegalStateException("FFmpeg MP3 conversion failed: ${mp3Log.lineSequence().lastOrNull().orEmpty()}")
                }
                if (producedFile.absolutePath != finalFile.absolutePath) {
                    runCatching { producedFile.delete() }
                }
                producedFile = finalFile
            }

            if (!producedFile.exists() || producedFile.length() <= 0) {
                throw IllegalStateException("Native download produced no output file")
            }
            activeJobs.remove(taskId)
            val latest = _tasks.value.firstOrNull { it.id == taskId } ?: return
            if (latest.status == DownloadStatus.PAUSED) return
            val finalSize = producedFile.length()
            updateTask(taskId) {
                it.copy(
                    status = DownloadStatus.COMPLETED,
                    progress = 1f,
                    speedText = "",
                    etaText = "",
                    totalBytes = finalSize,
                    downloadedBytes = finalSize,
                    filePath = producedFile.absolutePath,
                    errorMessage = null
                )
            }
            if (currentSettings.desktopNotifications) {
                sendDesktopNotification("Snaptube Desktop", "Downloaded: ${latest.title}")
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            activeJobs.remove(taskId)
            val latest = _tasks.value.firstOrNull { it.id == taskId }
            if (latest != null && latest.status != DownloadStatus.PAUSED) {
                val message = if (e is HlsDownloadException) "[${e.errno}] ${e.message}" else (e.message ?: "Unexpected native download error")
                updateTask(taskId) {
                    it.copy(
                        status = DownloadStatus.FAILED,
                        speedText = "",
                        etaText = "",
                        errorMessage = message
                    )
                }
            }
        }
    }

    /**
     * Wave K4c SABR download path: the task's direct URL is a SABR URL
     * (see SabrFormatStrategy), so the bytes come from a
     * [com.snaptube.desktop.extractor.sabr.SabrPlaybackDataSource]
     * session over a Ktor transport instead of Mt/HLS. The paired-audio
     * mux and Classic MP3 steps are the same ffmpeg steps as the native
     * path; a SABR failure fails the task with the data source's
     * exception message, mirroring the native path's failure behaviour
     * (no silent yt-dlp fallback mid-task).
     *
     * PO token callback choice (documented in docs/K4C-NOTES.md):
     * DownloadManager has no PoTokenProvider in reach (YtDlpService
     * wires its YouTubeExtractor without one), so the callback returns
     * null - a protect-code refresh then fails in the helper with
     * UmpException -11, exactly as the original behaves without a
     * provider. The session's initial token is the URL's own pot=
     * parameter, read by the data source itself.
     */
    private suspend fun executeSabrDownload(taskId: String, downloadDir: File) {
        val task = _tasks.value.firstOrNull { it.id == taskId } ?: return
        val currentSettings = _settings.value
        updateTask(taskId) { it.copy(status = DownloadStatus.EXTRACTING, errorMessage = null) }
        try {
            val safeBase = FormatUtils.sanitizeFileName(task.title)
            val ext = "mp4"
            val finalExt = if (task.isClassicMp3) "mp3" else ext
            val finalFile = File(downloadDir, "$safeBase [${task.formatId}].$finalExt")
            val needsPairMux = task.pairedAudioUrl.isNotBlank()
            val workingFile = if (needsPairMux || task.isClassicMp3) {
                File(downloadDir, "$safeBase [${task.formatId}].video.$ext")
            } else {
                finalFile
            }

            updateTask(taskId) { it.copy(status = DownloadStatus.DOWNLOADING) }
            downloadViaSabr(task.directUrl, workingFile) { downloaded ->
                updateTask(taskId) { latest ->
                    if (latest.status == DownloadStatus.PAUSED) latest else latest.copy(
                        status = DownloadStatus.DOWNLOADING,
                        progress = if (latest.totalBytes > 0) {
                            (downloaded.toFloat() / latest.totalBytes.toFloat()).coerceIn(0f, 1f)
                        } else {
                            latest.progress
                        },
                        downloadedBytes = downloaded
                    )
                }
            }

            var producedFile = workingFile

            if (needsPairMux) {
                val ffmpeg = ToolchainLocator.findFfmpegPath()
                    ?: throw IllegalStateException("FFmpeg not found: required to mux the paired audio track")
                val audioFile = File(downloadDir, "$safeBase [${task.formatId}].audio.tmp")
                if (com.snaptube.desktop.extractor.sabr.SabrUrl.isSabrUrl(task.pairedAudioUrl)) {
                    downloadViaSabr(task.pairedAudioUrl, audioFile) { /* audio progress is not surfaced separately */ }
                } else {
                    val audioHeaders = decodeHeaders(task.pairedAudioHeadersJson)
                    MtDownloader(httpClient).download(
                        MtDownloadRequest(
                            url = task.pairedAudioUrl,
                            headers = audioHeaders,
                            outputFile = audioFile,
                            sectionsFile = File(downloadDir, audioFile.name + ".sections.json"),
                            threads = 4,
                            speedLimitKbps = currentSettings.speedLimitKbps
                        )
                    ) { /* audio progress is not surfaced separately */ }
                    runCatching { File(downloadDir, audioFile.name + ".sections.json").delete() }
                }
                updateTask(taskId) {
                    it.copy(status = DownloadStatus.PROCESSING, progress = it.progress.coerceAtLeast(0.95f), speedText = "Converting / Muxing...", etaText = "")
                }
                val muxTarget = if (task.isClassicMp3) {
                    File(downloadDir, "$safeBase [${task.formatId}].muxed.$ext")
                } else {
                    finalFile
                }
                val muxCmd = listOf(
                    ffmpeg,
                    "-y",
                    "-i", workingFile.absolutePath,
                    "-i", audioFile.absolutePath,
                    "-c", "copy",
                    "-map", "0:v:0",
                    "-map", "1:a:0",
                    muxTarget.absolutePath
                )
                val muxLog = runFfmpegForNative(muxCmd)
                if (!muxTarget.exists() || muxTarget.length() <= 0) {
                    throw IllegalStateException("FFmpeg mux failed: ${muxLog.lineSequence().lastOrNull().orEmpty()}")
                }
                runCatching { workingFile.delete() }
                runCatching { audioFile.delete() }
                producedFile = muxTarget
            }

            if (task.isClassicMp3) {
                val ffmpeg = ToolchainLocator.findFfmpegPath()
                    ?: throw IllegalStateException("FFmpeg not found: required for Classic MP3 conversion")
                updateTask(taskId) {
                    it.copy(status = DownloadStatus.PROCESSING, progress = it.progress.coerceAtLeast(0.95f), speedText = "Converting / Muxing...", etaText = "")
                }
                val mp3Cmd = listOf(
                    ffmpeg,
                    "-y",
                    "-i", producedFile.absolutePath,
                    "-vn",
                    "-codec:a", "libmp3lame",
                    "-b:a", "${task.mp3BitrateKbps}k",
                    "-map_metadata", "0",
                    finalFile.absolutePath
                )
                val mp3Log = runFfmpegForNative(mp3Cmd)
                if (!finalFile.exists() || finalFile.length() <= 0) {
                    throw IllegalStateException("FFmpeg MP3 conversion failed: ${mp3Log.lineSequence().lastOrNull().orEmpty()}")
                }
                if (producedFile.absolutePath != finalFile.absolutePath) {
                    runCatching { producedFile.delete() }
                }
                producedFile = finalFile
            }

            if (!producedFile.exists() || producedFile.length() <= 0) {
                throw IllegalStateException("SABR download produced no output file")
            }
            activeJobs.remove(taskId)
            val latest = _tasks.value.firstOrNull { it.id == taskId } ?: return
            if (latest.status == DownloadStatus.PAUSED) return
            val finalSize = producedFile.length()
            updateTask(taskId) {
                it.copy(
                    status = DownloadStatus.COMPLETED,
                    progress = 1f,
                    speedText = "",
                    etaText = "",
                    totalBytes = finalSize,
                    downloadedBytes = finalSize,
                    filePath = producedFile.absolutePath,
                    errorMessage = null
                )
            }
            if (currentSettings.desktopNotifications) {
                sendDesktopNotification("Snaptube Desktop", "Downloaded: ${latest.title}")
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            activeJobs.remove(taskId)
            val latest = _tasks.value.firstOrNull { it.id == taskId }
            if (latest != null && latest.status != DownloadStatus.PAUSED) {
                updateTask(taskId) {
                    it.copy(
                        status = DownloadStatus.FAILED,
                        speedText = "",
                        etaText = "",
                        errorMessage = e.message ?: "Unexpected SABR download error"
                    )
                }
            }
        }
    }

    /** One SABR session: open [url] on a fresh data source and drain it into [outputFile]. */
    private suspend fun downloadViaSabr(
        url: String,
        outputFile: File,
        onProgress: (Long) -> Unit
    ) {
        val dataSource = com.snaptube.desktop.extractor.sabr.SabrPlaybackDataSource(
            transport = com.snaptube.desktop.extractor.sabr.KtorSabrTransport(httpClient),
            poTokenCallback = object : com.snaptube.desktop.extractor.sabr.SabrPoTokenCallback {
                override suspend fun refreshPoToken(bypassCache: Boolean): String? = null
            },
            scope = scope
        )
        dataSource.open(url)
        dataSource.downloadTo(outputFile, onProgress)
    }

    private fun runFfmpegForNative(cmd: List<String>): String {
        val proc = ProcessBuilder(cmd).redirectErrorStream(true).start()
        val log = proc.inputStream.bufferedReader().readText()
        proc.waitFor()
        return log
    }

    private fun encodeHeaders(headers: Map<String, List<String>>): String {
        if (headers.isEmpty()) return ""
        return runCatching { Json.encodeToString(headers) }.getOrDefault("")
    }

    private fun decodeHeaders(json: String): Map<String, List<String>> {
        if (json.isBlank()) return emptyMap()
        return runCatching {
            Json.decodeFromString<Map<String, List<String>>>(json)
        }.getOrDefault(emptyMap())
    }

    private fun resolveFinalFile(
        printedPath: String,
        downloadDir: File,
        safeBase: String,
        formatId: String
    ): File? {
        if (printedPath.isNotBlank()) {
            val f = File(printedPath)
            if (f.exists()) return f
        }
        val marker = "$safeBase [$formatId]"
        return downloadDir.listFiles()
            ?.filter { it.isFile && it.name.startsWith(marker) && !it.name.endsWith(".srt") && !it.name.endsWith(".vtt") && !it.name.endsWith(".part") }
            ?.maxByOrNull { it.lastModified() }
    }

    private fun findSiblingSubtitle(mediaFile: File): File? {
        val base = mediaFile.nameWithoutExtension
        return mediaFile.parentFile?.listFiles()?.firstOrNull {
            it.isFile && it.name.startsWith(base) && (it.extension.equals("srt", true) || it.extension.equals("vtt", true))
        }
    }

    private fun saveTask(task: DownloadTask) {
        db.upsertTask(task)
        _tasks.update { list ->
            val idx = list.indexOfFirst { it.id == task.id }
            if (idx >= 0) list.toMutableList().apply { set(idx, task) } else listOf(task) + list
        }
    }

    private fun updateTask(taskId: String, transform: (DownloadTask) -> DownloadTask) {
        var updatedTask: DownloadTask? = null
        _tasks.update { list ->
            list.map {
                if (it.id == taskId) {
                    transform(it).also { u -> updatedTask = u }
                } else {
                    it
                }
            }
        }
        updatedTask?.let { db.upsertTask(it) }
    }

    private fun sendDesktopNotification(title: String, body: String) {
        runCatching {
            ProcessBuilder("notify-send", title, body).start()
        }
    }

    companion object {
        private data class QuickPresetSpec(
            val formatId: String,
            val formatLabel: String,
            val ytDlpSelector: String,
            val mediaKind: MediaKind,
            val isClassicMp3: Boolean,
            val mp3BitrateKbps: Int
        )

        private fun resolveQuickPreset(preset: String, defaultMp3Bitrate: Int): QuickPresetSpec {
            return when (preset.lowercase().trim()) {
                "classic_mp3", "quick_mp3", "mp3" -> QuickPresetSpec(
                    formatId = "quick_classic_mp3",
                    formatLabel = "Classic MP3",
                    ytDlpSelector = "bestaudio/best",
                    mediaKind = MediaKind.AUDIO,
                    isClassicMp3 = true,
                    mp3BitrateKbps = defaultMp3Bitrate
                )
                "fast_audio", "quick_m4a", "m4a", "audio" -> QuickPresetSpec(
                    formatId = "quick_fast_audio",
                    formatLabel = "Fast Audio",
                    ytDlpSelector = "bestaudio[ext=m4a]/bestaudio",
                    mediaKind = MediaKind.AUDIO,
                    isClassicMp3 = false,
                    mp3BitrateKbps = defaultMp3Bitrate
                )
                "360p", "quick_360p" -> QuickPresetSpec(
                    formatId = "quick_360p",
                    formatLabel = "Fast (360p)",
                    ytDlpSelector = "bestvideo[height<=360][ext=mp4]+bestaudio[ext=m4a]/best[height<=360][ext=mp4]/best[height<=360]",
                    mediaKind = MediaKind.VIDEO,
                    isClassicMp3 = false,
                    mp3BitrateKbps = defaultMp3Bitrate
                )
                "1080p", "quick_1080p", "fhd" -> QuickPresetSpec(
                    formatId = "quick_1080p",
                    formatLabel = "Full HD (1080p)",
                    ytDlpSelector = "bestvideo[height<=1080][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=1080]+bestaudio/best[height<=1080]",
                    mediaKind = MediaKind.VIDEO,
                    isClassicMp3 = false,
                    mp3BitrateKbps = defaultMp3Bitrate
                )
                "best_video", "best" -> QuickPresetSpec(
                    formatId = "quick_best",
                    formatLabel = "Best Quality",
                    ytDlpSelector = "bestvideo[ext=mp4]+bestaudio[ext=m4a]/bestvideo+bestaudio/best",
                    mediaKind = MediaKind.VIDEO,
                    isClassicMp3 = false,
                    mp3BitrateKbps = defaultMp3Bitrate
                )
                "direct", "direct_stream" -> QuickPresetSpec(
                    formatId = "direct_stream",
                    formatLabel = "Direct Media",
                    ytDlpSelector = "best",
                    mediaKind = MediaKind.VIDEO,
                    isClassicMp3 = false,
                    mp3BitrateKbps = defaultMp3Bitrate
                )
                else -> QuickPresetSpec(
                    formatId = "quick_720p",
                    formatLabel = "High quality (720p)",
                    ytDlpSelector = "bestvideo[height<=720][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=720]+bestaudio/best[height<=720]",
                    mediaKind = MediaKind.VIDEO,
                    isClassicMp3 = false,
                    mp3BitrateKbps = defaultMp3Bitrate
                )
            }
        }

        private val progressRegex = Regex(
            """\[download\]\s+(\d+(?:\.\d+)?)%\s+of\s+~?\s*([\d.]+)([KMGTP]?i?B)(?:\s+at\s+([^\s]+))?(?:\s+ETA\s+([^\s]+))?"""
        )

        fun parseYtDlpProgressLine(line: String): ProgressSnapshot? {
            val m = progressRegex.find(line) ?: return null
            val pct = (m.groupValues[1].toFloatOrNull() ?: 0f) / 100f
            val sizeVal = m.groupValues[2].toDoubleOrNull() ?: 0.0
            val unit = m.groupValues[3]
            val totalBytes = toBytes(sizeVal, unit)
            val downloadedBytes = (totalBytes * pct).toLong()
            val speed = m.groupValues.getOrNull(4).orEmpty().takeIf { it != "Unknown" && it != "N/A" }.orEmpty()
            val eta = m.groupValues.getOrNull(5).orEmpty().takeIf { it != "Unknown" && it != "N/A" }.orEmpty()
            return ProgressSnapshot(
                progress = pct.coerceIn(0f, 1f),
                totalBytes = totalBytes,
                downloadedBytes = downloadedBytes,
                speedText = speed,
                etaText = eta
            )
        }

        private fun toBytes(value: Double, unit: String): Long {
            val mult = when (unit.uppercase()) {
                "B" -> 1.0
                "KB" -> 1_000.0
                "KIB" -> 1_024.0
                "MB" -> 1_000_000.0
                "MIB" -> 1_048_576.0
                "GB" -> 1_000_000_000.0
                "GIB" -> 1_073_741_824.0
                else -> 1.0
            }
            return (value * mult).toLong()
        }
    }
}
