package com.snaptube.desktop.engine

import com.snaptube.desktop.data.AppPaths
import com.snaptube.desktop.model.DownloadStatus
import com.snaptube.desktop.model.DownloadTask
import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.model.FormatOption
import com.snaptube.desktop.model.MediaItem
import com.snaptube.desktop.util.AppInfo
import com.snaptube.desktop.util.FormatUtils
import com.sun.net.httpserver.HttpExchange
import com.sun.net.httpserver.HttpServer
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import java.awt.Desktop
import java.io.File
import java.net.InetAddress
import java.net.InetSocketAddress
import java.nio.charset.StandardCharsets
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicInteger

@Serializable
data class BridgeShareRequest(
    val url: String = "",
    val title: String = "",
    val mode: String = "sheet", // "sheet" | "play" | "play_audio" | "quick_mp3" | "quick_m4a" | "quick_360p" | "quick_720p" | "quick_1080p" | "best_video" | "direct"
    val privateToVault: Boolean = false,
    val customDir: String = "",
    val referer: String = "",
    val cookiesText: String = ""
)

@Serializable
data class BridgeExtractRequest(
    val url: String = "",
    val title: String = "",
    val cookiesText: String = ""
)

@Serializable
data class BridgeDownloadRequest(
    val url: String = "",
    val title: String = "",
    val preset: String = "720p",
    val media: ExtractedMediaInfo? = null,
    val format: FormatOption? = null,
    val playlistItems: List<MediaItem> = emptyList(),
    val customTitle: String? = null,
    val subtitleLang: String? = null,
    val customDir: String = "",
    val privateToVault: Boolean = false,
    val referer: String = "",
    val cookiesText: String = ""
)

@Serializable
data class BridgePlayRequest(
    val url: String = "",
    val title: String = "",
    val audioOnly: Boolean = false
)

@Serializable
data class BridgeTaskActionRequest(
    val taskId: String = "",
    val action: String = "" // "pause" | "resume" | "trash" | "play" | "open_folder"
)

@Serializable
data class BridgeCookiesRequest(
    val cookiesText: String = "",
    val setAsDefault: Boolean = true
)

@Serializable
data class BridgeHealthResponse(
    val ok: Boolean = true,
    val app: String = AppInfo.NAME,
    val version: String = AppInfo.VERSION,
    val port: Int,
    val ytDlpAvailable: Boolean,
    val ffmpegAvailable: Boolean,
    val activeDownloads: Int,
    val totalTasks: Int,
    val themeMode: String,
    val defaultMp3Bitrate: Int,
    val downloadDir: String
)

@Serializable
data class BridgeActionResponse(
    val ok: Boolean,
    val action: String = "",
    val message: String = "",
    val url: String = "",
    val task: DownloadTask? = null,
    val tasksQueued: Int = 0,
    val path: String = ""
)

@Serializable
data class BridgeTasksResponse(
    val ok: Boolean = true,
    val activeCount: Int,
    val tasks: List<DownloadTask>
)

@Serializable
data class BridgeErrorResponse(
    val ok: Boolean = false,
    val error: String
)

interface BridgeUiCallbacks {
    fun onFocusApp() {}
    fun onOpenFormatSheet(url: String, titleHint: String) {}
    fun onPlayMedia(url: String, titleHint: String, audioOnly: Boolean) {}
    fun onPlayTask(task: DownloadTask) {}
    fun onNavigateToDownloadsQueue() {}
    fun onShowMessage(message: String) {}
}

class BrowserBridgeServer(
    private val downloadManager: DownloadManager,
    private val ytDlpService: YtDlpService,
    private val callbacks: BridgeUiCallbacks = object : BridgeUiCallbacks {},
    private val preferredPort: Int = DEFAULT_PORT,
    private val bridgeFile: File? = File(AppPaths.appDataDir, "bridge.json"),
    private val cacheDir: File = AppPaths.cacheDir
) {
    private val json = Json {
        ignoreUnknownKeys = true
        isLenient = true
        encodeDefaults = true
    }

    private var server: HttpServer? = null
    private var executor: ExecutorService? = null

    @Volatile
    var boundPort: Int = -1
        private set

    fun start(): Int {
        if (server != null) return boundPort
        val loopback = InetAddress.getByName("127.0.0.1")
        val candidatePorts = if (preferredPort == 0) {
            listOf(0)
        } else {
            (preferredPort..(preferredPort + 10)).toList()
        }

        var lastError: Throwable? = null
        var created: HttpServer? = null
        for (port in candidatePorts) {
            val attempt = runCatching {
                HttpServer.create(InetSocketAddress(loopback, port), 32)
            }
            if (attempt.isSuccess) {
                created = attempt.getOrNull()
                break
            } else {
                lastError = attempt.exceptionOrNull()
            }
        }

        val httpServer = created ?: throw IllegalStateException(
            "Unable to bind Snaptube Desktop browser bridge on 127.0.0.1",
            lastError
        )

        val threadNum = AtomicInteger(1)
        val pool = Executors.newFixedThreadPool(8) { runnable ->
            Thread(runnable, "snaptube-bridge-${threadNum.getAndIncrement()}").apply {
                isDaemon = true
            }
        }

        httpServer.executor = pool
        registerRoutes(httpServer)
        httpServer.start()

        server = httpServer
        executor = pool
        boundPort = httpServer.address.port

        writeBridgeMetadata(boundPort)
        return boundPort
    }

    fun stop() {
        runCatching { server?.stop(0) }
        server = null
        runCatching { executor?.shutdownNow() }
        executor = null
        boundPort = -1
        bridgeFile?.let { file ->
            runCatching {
                if (file.exists()) file.delete()
            }
        }
    }

    private fun registerRoutes(httpServer: HttpServer) {
        httpServer.createContext("/api/health") { ex -> handleRequest(ex, "GET") { handleHealth(it) } }
        httpServer.createContext("/api/focus") { ex -> handleRequest(ex, "POST") { handleFocus(it) } }
        httpServer.createContext("/api/share") { ex -> handleRequest(ex, "POST") { handleShare(it) } }
        httpServer.createContext("/api/extract") { ex -> handleRequest(ex, "POST") { handleExtract(it) } }
        httpServer.createContext("/api/download") { ex -> handleRequest(ex, "POST") { handleDownload(it) } }
        httpServer.createContext("/api/play") { ex -> handleRequest(ex, "POST") { handlePlay(it) } }
        httpServer.createContext("/api/tasks") { ex -> handleRequest(ex, "GET") { handleGetTasks(it) } }
        httpServer.createContext("/api/tasks/action") { ex -> handleRequest(ex, "POST") { handleTaskAction(it) } }
        httpServer.createContext("/api/cookies") { ex -> handleRequest(ex, "POST") { handleCookies(it) } }
    }

    private fun handleRequest(
        exchange: HttpExchange,
        expectedMethod: String,
        handler: (HttpExchange) -> Unit
    ) {
        try {
            val origin = exchange.requestHeaders.getFirst("Origin")
            if (!isAllowedOrigin(origin)) {
                sendJson(exchange, 403, json.encodeToString(BridgeErrorResponse(error = "Origin not allowed")))
                return
            }
            applyCorsHeaders(exchange, origin)

            if (exchange.requestMethod.equals("OPTIONS", ignoreCase = true)) {
                exchange.sendResponseHeaders(204, -1)
                exchange.close()
                return
            }

            if (!exchange.requestMethod.equals(expectedMethod, ignoreCase = true)) {
                sendJson(
                    exchange,
                    405,
                    json.encodeToString(BridgeErrorResponse(error = "Method ${exchange.requestMethod} not allowed"))
                )
                return
            }

            handler(exchange)
        } catch (e: Exception) {
            runCatching {
                sendJson(
                    exchange,
                    500,
                    json.encodeToString(BridgeErrorResponse(error = e.message ?: "Internal bridge error"))
                )
            }
        }
    }

    private fun handleHealth(exchange: HttpExchange) {
        val settings = downloadManager.settings.value
        val tasks = downloadManager.tasks.value
        val activeCount = tasks.count {
            !it.isTrashed && it.status in activeStatuses
        }
        val response = BridgeHealthResponse(
            ok = true,
            port = boundPort,
            ytDlpAvailable = ToolchainLocator.findYtDlpCommand() != null,
            ffmpegAvailable = ToolchainLocator.findFfmpegPath() != null,
            activeDownloads = activeCount,
            totalTasks = tasks.count { !it.isTrashed },
            themeMode = settings.themeMode.name,
            defaultMp3Bitrate = settings.defaultMp3Bitrate,
            downloadDir = settings.downloadDir
        )
        sendJson(exchange, 200, json.encodeToString(response))
    }

    private fun handleFocus(exchange: HttpExchange) {
        callbacks.onFocusApp()
        sendJson(
            exchange,
            200,
            json.encodeToString(BridgeActionResponse(ok = true, action = "focus", message = "Focused Snaptube Desktop"))
        )
    }

    private fun handleShare(exchange: HttpExchange) {
        val body = exchange.requestBody.bufferedReader(StandardCharsets.UTF_8).readText()
        val req = runCatching { json.decodeFromString<BridgeShareRequest>(body) }.getOrElse {
            sendJson(exchange, 400, json.encodeToString(BridgeErrorResponse(error = "Invalid JSON payload")))
            return
        }
        val rawUrl = req.url.trim()
        if (rawUrl.isEmpty()) {
            sendJson(exchange, 400, json.encodeToString(BridgeErrorResponse(error = "Missing url")))
            return
        }
        val normalizedUrl = FormatUtils.normalizeUrl(rawUrl)
        if (!isSafeHttpUrl(normalizedUrl)) {
            sendJson(exchange, 400, json.encodeToString(BridgeErrorResponse(error = "Only http/https URLs are supported")))
            return
        }

        val cookiesOverride = persistEphemeralCookiesIfProvided(req.cookiesText)
        val mode = req.mode.lowercase().trim().ifEmpty { "sheet" }
        when (mode) {
            "sheet", "choose_format", "open" -> {
                callbacks.onFocusApp()
                callbacks.onOpenFormatSheet(normalizedUrl, req.title)
                sendJson(
                    exchange,
                    200,
                    json.encodeToString(
                        BridgeActionResponse(
                            ok = true,
                            action = "sheet",
                            message = "Opened format sheet in Snaptube Desktop",
                            url = normalizedUrl
                        )
                    )
                )
            }

            "play", "play_audio" -> {
                val audioOnly = mode == "play_audio"
                callbacks.onFocusApp()
                callbacks.onPlayMedia(normalizedUrl, req.title, audioOnly)
                sendJson(
                    exchange,
                    200,
                    json.encodeToString(
                        BridgeActionResponse(
                            ok = true,
                            action = mode,
                            message = if (audioOnly) "Playing audio in Snaptube" else "Playing video in Snaptube",
                            url = normalizedUrl
                        )
                    )
                )
            }

            else -> {
                val preset = mode.removePrefix("quick_")
                val task = downloadManager.enqueueQuickUrl(
                    url = normalizedUrl,
                    titleHint = req.title,
                    preset = preset,
                    customDir = req.customDir,
                    privateToVault = req.privateToVault,
                    referer = req.referer,
                    cookiesPathOverride = cookiesOverride
                )
                callbacks.onShowMessage("Extension queued: ${task.title}")
                sendJson(
                    exchange,
                    200,
                    json.encodeToString(
                        BridgeActionResponse(
                            ok = true,
                            action = "download",
                            message = "Queued ${task.formatLabel}",
                            url = normalizedUrl,
                            task = task,
                            tasksQueued = 1
                        )
                    )
                )
            }
        }
    }

    private fun handleExtract(exchange: HttpExchange) {
        val body = exchange.requestBody.bufferedReader(StandardCharsets.UTF_8).readText()
        val req = runCatching { json.decodeFromString<BridgeExtractRequest>(body) }.getOrElse {
            sendJson(exchange, 400, json.encodeToString(BridgeErrorResponse(error = "Invalid JSON payload")))
            return
        }
        val rawUrl = req.url.trim()
        if (rawUrl.isEmpty()) {
            sendJson(exchange, 400, json.encodeToString(BridgeErrorResponse(error = "Missing url")))
            return
        }
        val normalizedUrl = FormatUtils.normalizeUrl(rawUrl)
        if (!isSafeHttpUrl(normalizedUrl)) {
            sendJson(exchange, 400, json.encodeToString(BridgeErrorResponse(error = "Only http/https URLs are supported")))
            return
        }

        val cookiesPath = persistEphemeralCookiesIfProvided(req.cookiesText)
            .ifBlank { downloadManager.settings.value.cookiesFilePath }
        val result = runBlocking {
            ytDlpService.extractInfo(normalizedUrl, cookiesPath)
        }

        result.onSuccess { info ->
            sendJson(exchange, 200, json.encodeToString(info))
        }.onFailure { err ->
            sendJson(
                exchange,
                422,
                json.encodeToString(BridgeErrorResponse(error = err.message ?: "Failed to extract media formats"))
            )
        }
    }

    private fun handleDownload(exchange: HttpExchange) {
        val body = exchange.requestBody.bufferedReader(StandardCharsets.UTF_8).readText()
        val req = runCatching { json.decodeFromString<BridgeDownloadRequest>(body) }.getOrElse {
            sendJson(exchange, 400, json.encodeToString(BridgeErrorResponse(error = "Invalid JSON payload")))
            return
        }
        val cookiesOverride = persistEphemeralCookiesIfProvided(req.cookiesText)

        if (req.playlistItems.isNotEmpty() && req.format != null) {
            val defaultBitrate = downloadManager.settings.value.defaultMp3Bitrate
            val fmt = req.format
            val batchTasks = req.playlistItems.map { entry ->
                DownloadTask(
                    id = "${entry.id}_${System.currentTimeMillis() % 100000}",
                    url = FormatUtils.normalizeUrl(entry.url),
                    title = entry.title,
                    author = entry.channelName,
                    thumbnailUrl = entry.thumbnailUrl,
                    formatId = fmt.formatId,
                    formatLabel = fmt.title,
                    ytDlpSelector = fmt.ytDlpSelector,
                    mediaKind = fmt.group,
                    isClassicMp3 = fmt.isClassicMp3,
                    mp3BitrateKbps = if (fmt.abrKbps > 0) fmt.abrKbps else defaultBitrate,
                    customDir = req.customDir,
                    referer = req.referer,
                    durationSec = entry.durationSec,
                    isVaulted = req.privateToVault
                )
            }
            downloadManager.enqueueBatch(batchTasks)
            callbacks.onShowMessage("Extension queued ${batchTasks.size} items")
            sendJson(
                exchange,
                200,
                json.encodeToString(
                    BridgeActionResponse(
                        ok = true,
                        action = "batch_download",
                        message = "Queued ${batchTasks.size} playlist item(s)",
                        tasksQueued = batchTasks.size
                    )
                )
            )
            return
        }

        if (req.media != null && req.format != null) {
            val task = downloadManager.enqueueDownload(
                media = req.media,
                format = req.format,
                customTitle = req.customTitle,
                subtitleLang = req.subtitleLang,
                customDir = req.customDir,
                privateToVault = req.privateToVault,
                referer = req.referer,
                cookiesPathOverride = cookiesOverride
            )
            callbacks.onShowMessage("Added to downloads: ${task.title}")
            sendJson(
                exchange,
                200,
                json.encodeToString(
                    BridgeActionResponse(
                        ok = true,
                        action = "download",
                        message = "Queued ${task.formatLabel}",
                        url = task.url,
                        task = task,
                        tasksQueued = 1
                    )
                )
            )
            return
        }

        val rawUrl = req.url.trim()
        if (rawUrl.isEmpty()) {
            sendJson(exchange, 400, json.encodeToString(BridgeErrorResponse(error = "Missing url or media+format")))
            return
        }
        val normalizedUrl = FormatUtils.normalizeUrl(rawUrl)
        if (!isSafeHttpUrl(normalizedUrl)) {
            sendJson(exchange, 400, json.encodeToString(BridgeErrorResponse(error = "Only http/https URLs are supported")))
            return
        }

        val task = downloadManager.enqueueQuickUrl(
            url = normalizedUrl,
            titleHint = req.title,
            preset = req.preset,
            customTitle = req.customTitle,
            subtitleLang = req.subtitleLang,
            customDir = req.customDir,
            privateToVault = req.privateToVault,
            referer = req.referer,
            cookiesPathOverride = cookiesOverride
        )
        callbacks.onShowMessage("Added to downloads: ${task.title}")
        sendJson(
            exchange,
            200,
            json.encodeToString(
                BridgeActionResponse(
                    ok = true,
                    action = "download",
                    message = "Queued ${task.formatLabel}",
                    url = normalizedUrl,
                    task = task,
                    tasksQueued = 1
                )
            )
        )
    }

    private fun handlePlay(exchange: HttpExchange) {
        val body = exchange.requestBody.bufferedReader(StandardCharsets.UTF_8).readText()
        val req = runCatching { json.decodeFromString<BridgePlayRequest>(body) }.getOrElse {
            sendJson(exchange, 400, json.encodeToString(BridgeErrorResponse(error = "Invalid JSON payload")))
            return
        }
        val rawUrl = req.url.trim()
        if (rawUrl.isEmpty()) {
            sendJson(exchange, 400, json.encodeToString(BridgeErrorResponse(error = "Missing url")))
            return
        }
        val normalizedUrl = FormatUtils.normalizeUrl(rawUrl)
        if (!isSafeHttpUrl(normalizedUrl)) {
            sendJson(exchange, 400, json.encodeToString(BridgeErrorResponse(error = "Only http/https URLs are supported")))
            return
        }
        callbacks.onFocusApp()
        callbacks.onPlayMedia(normalizedUrl, req.title, req.audioOnly)
        sendJson(
            exchange,
            200,
            json.encodeToString(
                BridgeActionResponse(
                    ok = true,
                    action = "play",
                    message = if (req.audioOnly) "Playing audio in Snaptube" else "Playing video in Snaptube",
                    url = normalizedUrl
                )
            )
        )
    }

    private fun handleGetTasks(exchange: HttpExchange) {
        val allVisible = downloadManager.tasks.value.filter { !it.isTrashed }
        val activeCount = allVisible.count { it.status in activeStatuses }
        val response = BridgeTasksResponse(
            ok = true,
            activeCount = activeCount,
            tasks = allVisible.take(50)
        )
        sendJson(exchange, 200, json.encodeToString(response))
    }

    private fun handleTaskAction(exchange: HttpExchange) {
        val body = exchange.requestBody.bufferedReader(StandardCharsets.UTF_8).readText()
        val req = runCatching { json.decodeFromString<BridgeTaskActionRequest>(body) }.getOrElse {
            sendJson(exchange, 400, json.encodeToString(BridgeErrorResponse(error = "Invalid JSON payload")))
            return
        }
        val task = downloadManager.tasks.value.firstOrNull { it.id == req.taskId }
        if (task == null) {
            sendJson(exchange, 404, json.encodeToString(BridgeErrorResponse(error = "Task not found")))
            return
        }

        when (req.action.lowercase().trim()) {
            "pause" -> downloadManager.pauseTask(task.id)
            "resume" -> downloadManager.resumeTask(task.id)
            "trash" -> downloadManager.moveToTrash(task.id)
            "play" -> {
                callbacks.onFocusApp()
                callbacks.onPlayTask(task)
            }
            "open_folder" -> {
                val targetFile = File(task.filePath).takeIf { task.filePath.isNotBlank() && it.exists() }
                val folder = targetFile?.parentFile ?: File(downloadManager.settings.value.downloadDir)
                if (folder.exists()) {
                    runCatching {
                        if (Desktop.isDesktopSupported()) {
                            Desktop.getDesktop().open(folder)
                        } else {
                            ProcessBuilder("xdg-open", folder.absolutePath).start()
                        }
                    }.onFailure {
                        runCatching { ProcessBuilder("xdg-open", folder.absolutePath).start() }
                    }
                }
            }
            else -> {
                sendJson(exchange, 400, json.encodeToString(BridgeErrorResponse(error = "Unsupported action: ${req.action}")))
                return
            }
        }

        val updated = downloadManager.tasks.value.firstOrNull { it.id == task.id }
        sendJson(
            exchange,
            200,
            json.encodeToString(
                BridgeActionResponse(
                    ok = true,
                    action = req.action,
                    message = "Executed ${req.action}",
                    task = updated
                )
            )
        )
    }

    private fun handleCookies(exchange: HttpExchange) {
        val body = exchange.requestBody.bufferedReader(StandardCharsets.UTF_8).readText()
        val req = runCatching { json.decodeFromString<BridgeCookiesRequest>(body) }.getOrElse {
            sendJson(exchange, 400, json.encodeToString(BridgeErrorResponse(error = "Invalid JSON payload")))
            return
        }
        if (req.cookiesText.isBlank()) {
            sendJson(exchange, 400, json.encodeToString(BridgeErrorResponse(error = "Empty cookiesText")))
            return
        }
        cacheDir.mkdirs()
        val cookieFile = File(cacheDir, "browser_cookies.txt")
        cookieFile.writeText(req.cookiesText, StandardCharsets.UTF_8)
        if (req.setAsDefault) {
            downloadManager.updateSettings { it.copy(cookiesFilePath = cookieFile.absolutePath) }
        }
        callbacks.onShowMessage("Synced browser cookies to Snaptube Desktop")
        sendJson(
            exchange,
            200,
            json.encodeToString(
                BridgeActionResponse(
                    ok = true,
                    action = "cookies",
                    message = "Synced browser cookies",
                    path = cookieFile.absolutePath
                )
            )
        )
    }

    private fun persistEphemeralCookiesIfProvided(cookiesText: String): String {
        if (cookiesText.isBlank()) return ""
        return runCatching {
            cacheDir.mkdirs()
            val file = File(cacheDir, "extension_session_cookies.txt")
            file.writeText(cookiesText, StandardCharsets.UTF_8)
            file.absolutePath
        }.getOrDefault("")
    }

    private fun writeBridgeMetadata(port: Int) {
        val target = bridgeFile ?: return
        runCatching {
            target.parentFile?.mkdirs()
            val exePath = ProcessHandle.current().info().command().orElse("")
            val meta = BridgeMetadataFile(
                port = port,
                pid = ProcessHandle.current().pid(),
                startedAt = System.currentTimeMillis(),
                executablePath = exePath
            )
            target.writeText(json.encodeToString(meta), StandardCharsets.UTF_8)
        }
    }

    private fun applyCorsHeaders(exchange: HttpExchange, origin: String?) {
        if (!origin.isNullOrBlank()) {
            exchange.responseHeaders.set("Access-Control-Allow-Origin", origin)
            exchange.responseHeaders.set("Vary", "Origin")
            exchange.responseHeaders.set("Access-Control-Allow-Methods", "GET, POST, OPTIONS")
            exchange.responseHeaders.set(
                "Access-Control-Allow-Headers",
                "Content-Type, X-Snaptube-Client"
            )
            val pna = exchange.requestHeaders.getFirst("Access-Control-Request-Private-Network")
            if (pna.equals("true", ignoreCase = true)) {
                exchange.responseHeaders.set("Access-Control-Allow-Private-Network", "true")
            }
        }
    }

    private fun sendJson(exchange: HttpExchange, statusCode: Int, payload: String) {
        val bytes = payload.toByteArray(StandardCharsets.UTF_8)
        exchange.responseHeaders.set("Content-Type", "application/json; charset=utf-8")
        exchange.responseHeaders.set("Cache-Control", "no-store")
        exchange.sendResponseHeaders(statusCode, bytes.size.toLong())
        exchange.responseBody.use { it.write(bytes) }
        exchange.close()
    }

    companion object {
        const val DEFAULT_PORT = 17420

        private val activeStatuses = setOf(
            DownloadStatus.QUEUED,
            DownloadStatus.EXTRACTING,
            DownloadStatus.DOWNLOADING,
            DownloadStatus.PROCESSING
        )

        internal fun isAllowedOrigin(origin: String?): Boolean {
            if (origin.isNullOrBlank()) return true
            val lower = origin.trim().lowercase()
            return lower.startsWith("chrome-extension://") ||
                lower.startsWith("moz-extension://") ||
                lower.startsWith("extension://") ||
                lower.startsWith("safari-web-extension://")
        }

        internal fun isSafeHttpUrl(url: String): Boolean {
            val lower = url.trim().lowercase()
            return lower.startsWith("http://") || lower.startsWith("https://")
        }
    }
}
