package com.snaptube.desktop

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Link
import androidx.compose.material.icons.rounded.PlayCircleOutline
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.VideoLibrary
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.painter.BitmapPainter
import androidx.compose.ui.graphics.toComposeImageBitmap
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Window
import androidx.compose.ui.window.WindowPosition
import androidx.compose.ui.window.application
import androidx.compose.ui.window.rememberWindowState
import com.snaptube.desktop.engine.BridgeClient
import com.snaptube.desktop.engine.BridgeUiCallbacks
import com.snaptube.desktop.engine.BrowserBridgeServer
import com.snaptube.desktop.engine.DeepLinkPayload
import com.snaptube.desktop.engine.DeepLinkRouter
import com.snaptube.desktop.engine.DownloadManager
import com.snaptube.desktop.engine.YtDlpService
import com.snaptube.desktop.extractor.WebExtractFailureStore
import com.snaptube.desktop.model.DownloadStatus
import com.snaptube.desktop.model.DownloadSubTab
import com.snaptube.desktop.model.DownloadTask
import com.snaptube.desktop.model.MainTab
import com.snaptube.desktop.model.MediaItem
import com.snaptube.desktop.model.MediaKind
import com.snaptube.desktop.model.PlayerSession
import com.snaptube.desktop.model.SettingsScreen
import com.snaptube.desktop.theme.LocalSnaptubeColors
import com.snaptube.desktop.theme.SnaptubeTheme
import com.snaptube.desktop.ui.components.FormatDialogState
import com.snaptube.desktop.ui.components.FormatPickerDialog
import com.snaptube.desktop.ui.download.DownloadTabScreen
import com.snaptube.desktop.ui.play.PlayTabScreen
import com.snaptube.desktop.ui.player.FullPlayerOverlay
import com.snaptube.desktop.ui.player.MiniPlayerBar
import com.snaptube.desktop.ui.player.rememberSnaptubePlayerController
import com.snaptube.desktop.ui.settings.SettingsTabScreen
import com.snaptube.desktop.util.ClipboardHelper
import com.snaptube.desktop.util.FormatUtils
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.launch
import java.awt.Frame
import java.io.File
import javax.imageio.ImageIO
import javax.swing.SwingUtilities
import kotlin.system.exitProcess

sealed interface BridgeUiEvent {
    data object FocusApp : BridgeUiEvent
    data class OpenFormatSheet(val url: String, val titleHint: String) : BridgeUiEvent
    data class PlayMedia(val url: String, val titleHint: String, val audioOnly: Boolean) : BridgeUiEvent
    data class PlayTask(val task: DownloadTask) : BridgeUiEvent
    data object NavigateToQueue : BridgeUiEvent
    data class ShowMessage(val message: String) : BridgeUiEvent
}

fun main(args: Array<String>) {
    val initialDeepLink = DeepLinkRouter.parseArgs(args)
    val allowMultiple = "--new-instance" in args || System.getenv("SNAPTUBE_ALLOW_MULTIPLE") == "1"
    if (!allowMultiple && BridgeClient.tryForwardToRunningInstance(initialDeepLink)) {
        exitProcess(0)
    }

    application {
        val windowState = rememberWindowState(
            size = DpSize(1180.dp, 820.dp),
            position = WindowPosition(Alignment.Center)
        )
        // K7.1/Item 7: the shipped construction is deliberate, not
        // accidental — the app-data path the app genuinely holds
        // (AppPaths, honoring SNAPTUBE_APP_DATA_DIR) is passed
        // explicitly. The remaining host seams take the service's
        // app-config defaults (the SNAPTUBE_* environment flags:
        // availability gate, POT pref, Onesie key, Facebook flag,
        // YouTube-API flag, plugin dir + pinned signers), because the
        // app has no other config layer holding those values; see
        // docs/EXTRACTOR-IMPL.md Wave K7.1.
        val ytDlpService = remember {
            YtDlpService(appDataDir = com.snaptube.desktop.data.AppPaths.appDataDir)
        }
        // K7-B5: the original schedules the YouTube JS-cache warm-up
        // ≈5 s after init (PluginProvider.init); the app starts that
        // scheduler once at startup.
        // K7.1-B3: the same startup point is the live caller for the
        // plugin loader — configured startup plugins are loaded into
        // the live registry here (PluginProvider.init position);
        // failures are recorded on the service (pluginLoadFailures),
        // never swallowed silently.
        // K8.5: the same startup point is the live caller for the
        // online-config fetch — the one live rules document is fetched
        // and applied here (bounded, fail-open; failures are recorded
        // on the service as onlineConfigRefreshFailures), so the
        // site-replacement rules are in force for extraction.
        LaunchedEffect(ytDlpService) {
            ytDlpService.startPreloadScheduler()
            kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
                ytDlpService.loadStartupPlugins()
                ytDlpService.refreshOnlineConfig()
            }
        }
        val downloadManager = remember { DownloadManager(ytDlpService = ytDlpService) }
        val bridgeEvents = remember { MutableSharedFlow<BridgeUiEvent>(extraBufferCapacity = 64) }
        val bridgeServer = remember {
            BrowserBridgeServer(
                downloadManager = downloadManager,
                ytDlpService = ytDlpService,
                callbacks = object : BridgeUiCallbacks {
                    override fun onFocusApp() {
                        bridgeEvents.tryEmit(BridgeUiEvent.FocusApp)
                    }

                    override fun onOpenFormatSheet(url: String, titleHint: String) {
                        bridgeEvents.tryEmit(BridgeUiEvent.OpenFormatSheet(url, titleHint))
                    }

                    override fun onPlayMedia(url: String, titleHint: String, audioOnly: Boolean) {
                        bridgeEvents.tryEmit(BridgeUiEvent.PlayMedia(url, titleHint, audioOnly))
                    }

                    override fun onPlayTask(task: DownloadTask) {
                        bridgeEvents.tryEmit(BridgeUiEvent.PlayTask(task))
                    }

                    override fun onNavigateToDownloadsQueue() {
                        bridgeEvents.tryEmit(BridgeUiEvent.NavigateToQueue)
                    }

                    override fun onShowMessage(message: String) {
                        bridgeEvents.tryEmit(BridgeUiEvent.ShowMessage(message))
                    }
                }
            )
        }
        val bridgePort = remember {
            runCatching { bridgeServer.start() }.getOrDefault(-1)
        }
        val appIcon = remember {
            runCatching {
                Thread.currentThread().contextClassLoader
                    .getResourceAsStream("icon.png")
                    ?.use { stream -> ImageIO.read(stream)?.toComposeImageBitmap() }
                    ?.let { BitmapPainter(it) }
            }.getOrNull()
        }

        DisposableEffect(Unit) {
            onDispose {
                bridgeServer.stop()
                downloadManager.shutdown()
            }
        }

        Window(
            onCloseRequest = {
                exitApplication()
                Thread({
                    runCatching { bridgeServer.stop() }
                    runCatching { downloadManager.shutdown() }
                    runCatching { Thread.sleep(350) }
                    exitProcess(0)
                }, "snaptube-exit").apply { isDaemon = true }.start()
            },
            state = windowState,
            title = "Snaptube",
            icon = appIcon
        ) {
            SnaptubeDesktopApp(
                downloadManager = downloadManager,
                ytDlpService = ytDlpService,
                bridgePort = bridgePort,
                bridgeEvents = bridgeEvents.asSharedFlow(),
                initialDeepLink = initialDeepLink,
                onFocusWindow = { focusAppWindow(this.window) }
            )
        }
    }
}

private fun focusAppWindow(window: java.awt.Window) {
    SwingUtilities.invokeLater {
        if (window is Frame && (window.extendedState and Frame.ICONIFIED) != 0) {
            window.extendedState = window.extendedState and Frame.ICONIFIED.inv()
        }
        if (!window.isVisible) {
            window.isVisible = true
        }
        val prevAlwaysOnTop = window.isAlwaysOnTop
        runCatching { window.isAlwaysOnTop = true }
        window.toFront()
        window.requestFocus()
        runCatching { window.isAlwaysOnTop = prevAlwaysOnTop }
    }
}

@Composable
fun SnaptubeDesktopApp(
    downloadManager: DownloadManager,
    ytDlpService: YtDlpService,
    bridgePort: Int = -1,
    bridgeEvents: SharedFlow<BridgeUiEvent>? = null,
    initialDeepLink: DeepLinkPayload? = null,
    onFocusWindow: () -> Unit = {}
) {
    val settings by downloadManager.settings.collectAsState()
    val tasks by downloadManager.tasks.collectAsState()
    val subscriptions by downloadManager.subscriptions.collectAsState()
    val bookmarks by downloadManager.bookmarks.collectAsState()
    val webHistory by downloadManager.webHistory.collectAsState()
    val searchHistory by downloadManager.searchHistory.collectAsState()

    var currentTab by remember { mutableStateOf(MainTab.DOWNLOAD) }
    var currentDownloadSubTab by remember { mutableStateOf(DownloadSubTab.SEARCH) }
    var currentSettingsScreen by remember { mutableStateOf(SettingsScreen.HOME) }

    var formatDialogState by remember { mutableStateOf<FormatDialogState?>(null) }
    var playerSession by remember { mutableStateOf<PlayerSession?>(null) }
    var resolvingPlayerTitle by remember { mutableStateOf<String?>(null) }
    var resolvingPlayerJob by remember { mutableStateOf<Job?>(null) }
    var sleepTimerMinutesLeft by remember { mutableStateOf(0) }

    var clipboardBannerUrl by remember { mutableStateOf<String?>(null) }
    var lastSeenClipboard by remember { mutableStateOf("") }

    val scope = rememberCoroutineScope()
    val snackbarHostState = remember { SnackbarHostState() }

    // Clipboard link monitor (ClipMonitor equivalent)
    LaunchedEffect(settings.clipboardMonitor) {
        if (!settings.clipboardMonitor) {
            clipboardBannerUrl = null
            return@LaunchedEffect
        }
        while (true) {
            val text = ClipboardHelper.readText()
            if (text.isNotEmpty() && text != lastSeenClipboard) {
                lastSeenClipboard = text
                if (FormatUtils.looksLikeMediaUrl(text)) {
                    clipboardBannerUrl = FormatUtils.normalizeUrl(text)
                }
            }
            delay(1800)
        }
    }

    fun startExtractForDownload(url: String, titleHint: String) {
        val norm = FormatUtils.normalizeUrl(url)
        formatDialogState = FormatDialogState.Loading(norm, titleHint)
        scope.launch {
            ytDlpService.extractInfo(norm, settings.cookiesFilePath)
                .onSuccess { info ->
                    formatDialogState = FormatDialogState.Ready(info)
                }
                .onFailure { err ->
                    // K7-B5: drain the web-extract failure store at the
                    // format-picker point — the original's
                    // ChooseFormatViewModel.b.h() position. A recorded
                    // background-web failure for this URL is surfaced
                    // with the extraction error (one-shot).
                    val drained = WebExtractFailureStore.drain(norm)
                    val base = err.message ?: "Failed to extract media formats"
                    formatDialogState = FormatDialogState.Error(
                        norm,
                        if (drained != null) {
                            "$base (web extract: ${drained.message ?: drained.javaClass.simpleName})"
                        } else {
                            base
                        }
                    )
                }
        }
    }

    fun playRemoteItem(item: MediaItem, queue: List<MediaItem>, audioOnly: Boolean) {
        resolvingPlayerJob?.cancel()
        resolvingPlayerTitle = item.title
        resolvingPlayerJob = scope.launch {
            ytDlpService.extractInfo(item.url, settings.cookiesFilePath)
                .onSuccess { info ->
                    resolvingPlayerTitle = null
                    val streamUrl = if (audioOnly) {
                        info.directAudioUrl ?: info.directPlayUrl
                    } else {
                        info.directPlayUrl ?: info.directAudioUrl
                    }
                    if (streamUrl.isNullOrBlank()) {
                        snackbarHostState.showSnackbar("No direct playable stream found; use Download instead.")
                    } else {
                        playerSession = PlayerSession(
                            title = info.title,
                            author = info.channelName,
                            mediaUrl = streamUrl,
                            sourcePageUrl = info.url,
                            thumbnailUrl = info.thumbnailUrl,
                            description = info.description,
                            viewCount = info.viewCount,
                            durationSec = info.durationSec,
                            isAudioOnly = audioOnly,
                            isMinimized = false,
                            isLocalFile = false,
                            queue = queue
                        )
                    }
                }
                .onFailure { err ->
                    resolvingPlayerTitle = null
                    snackbarHostState.showSnackbar("Playback failed: ${err.message ?: "unable to load stream"}")
                }
        }
    }

    fun playLocalTask(task: DownloadTask, localQueue: List<DownloadTask>, audioOnly: Boolean, keepMinimized: Boolean = false) {
        val file = File(task.filePath)
        if (!file.exists()) {
            scope.launch { snackbarHostState.showSnackbar("File missing on disk: ${task.filePath}") }
            return
        }
        playerSession = PlayerSession(
            title = task.title,
            author = task.author,
            mediaUrl = file.toURI().toString(),
            sourcePageUrl = task.url,
            thumbnailUrl = task.thumbnailUrl,
            durationSec = task.durationSec,
            isAudioOnly = audioOnly || task.mediaKind == MediaKind.AUDIO,
            isMinimized = keepMinimized,
            isLocalFile = true,
            subtitlePath = task.subtitlePath,
            localQueue = localQueue
        )
    }

    fun skipInQueue(delta: Int) {
        val sess = playerSession ?: return
        if (sess.isLocalFile && sess.localQueue.size > 1) {
            val idx = sess.localQueue.indexOfFirst { File(it.filePath).toURI().toString() == sess.mediaUrl }
            if (idx >= 0) {
                val nextIdx = (idx + delta + sess.localQueue.size) % sess.localQueue.size
                val nextTask = sess.localQueue[nextIdx]
                playLocalTask(nextTask, sess.localQueue, sess.isAudioOnly, keepMinimized = sess.isMinimized)
            }
        } else if (!sess.isLocalFile && sess.queue.size > 1) {
            val idx = sess.queue.indexOfFirst { it.url == sess.sourcePageUrl }
            if (idx >= 0) {
                val nextIdx = (idx + delta + sess.queue.size) % sess.queue.size
                playRemoteItem(sess.queue[nextIdx], sess.queue, sess.isAudioOnly)
            }
        }
    }

    // Collect browser extension bridge events safely on the Compose UI thread
    LaunchedEffect(bridgeEvents) {
        bridgeEvents?.collect { event ->
            when (event) {
                BridgeUiEvent.FocusApp -> onFocusWindow()
                is BridgeUiEvent.OpenFormatSheet -> {
                    onFocusWindow()
                    startExtractForDownload(event.url, event.titleHint)
                }
                is BridgeUiEvent.PlayMedia -> {
                    onFocusWindow()
                    val item = MediaItem(
                        id = FormatUtils.sha256(event.url).take(12),
                        title = event.titleHint.ifBlank { event.url },
                        url = event.url
                    )
                    playRemoteItem(item, listOf(item), event.audioOnly)
                }
                is BridgeUiEvent.PlayTask -> {
                    onFocusWindow()
                    playLocalTask(event.task, listOf(event.task), event.task.mediaKind == MediaKind.AUDIO, keepMinimized = false)
                }
                BridgeUiEvent.NavigateToQueue -> {
                    currentTab = MainTab.PLAY
                }
                is BridgeUiEvent.ShowMessage -> {
                    snackbarHostState.showSnackbar(event.message)
                }
            }
        }
    }

    // Handle initial snaptube:// or CLI URL argument when cold-launched
    LaunchedEffect(initialDeepLink) {
        val link = initialDeepLink ?: return@LaunchedEffect
        when (link.action) {
            "focus" -> onFocusWindow()
            "play" -> {
                if (link.url.isNotBlank()) {
                    val item = MediaItem(
                        id = FormatUtils.sha256(link.url).take(12),
                        title = link.title.ifBlank { link.url },
                        url = link.url
                    )
                    playRemoteItem(item, listOf(item), link.audioOnly)
                }
            }
            "download" -> {
                if (link.url.isNotBlank()) {
                    val task = downloadManager.enqueueQuickUrl(
                        url = link.url,
                        titleHint = link.title,
                        preset = link.preset,
                        privateToVault = link.privateToVault,
                        referer = link.referer
                    )
                    currentTab = if (link.privateToVault) MainTab.SETTINGS else MainTab.PLAY
                    if (link.privateToVault) currentSettingsScreen = SettingsScreen.VAULT
                    snackbarHostState.showSnackbar("Queued ${task.formatLabel}: ${task.title}")
                }
            }
            else -> {
                if (link.url.isNotBlank()) {
                    when (link.mode.lowercase()) {
                        "play", "play_audio" -> {
                            val item = MediaItem(
                                id = FormatUtils.sha256(link.url).take(12),
                                title = link.title.ifBlank { link.url },
                                url = link.url
                            )
                            playRemoteItem(item, listOf(item), link.mode.equals("play_audio", true))
                        }
                        "sheet", "choose_format", "open" -> startExtractForDownload(link.url, link.title)
                        else -> {
                            val task = downloadManager.enqueueQuickUrl(
                                url = link.url,
                                titleHint = link.title,
                                preset = link.mode.removePrefix("quick_"),
                                privateToVault = link.privateToVault,
                                referer = link.referer
                            )
                            currentTab = MainTab.PLAY
                            snackbarHostState.showSnackbar("Queued ${task.formatLabel}: ${task.title}")
                        }
                    }
                }
            }
        }
    }

    SnaptubeTheme(themeMode = settings.themeMode) {
        val colors = LocalSnaptubeColors.current
        val playerState = rememberSnaptubePlayerController(
            session = playerSession,
            defaultPlaybackSpeed = settings.defaultPlaybackSpeed,
            loopPlayback = settings.loopPlayback,
            onEnded = {
                if (settings.autoplayNext && !settings.loopPlayback) {
                    skipInQueue(1)
                }
            }
        )

        // Sleep timer countdown (CountDownView equivalent)
        LaunchedEffect(sleepTimerMinutesLeft) {
            if (sleepTimerMinutesLeft <= 0) return@LaunchedEffect
            delay(60_000L)
            if (sleepTimerMinutesLeft <= 1) {
                sleepTimerMinutesLeft = 0
                playerState.pause()
                snackbarHostState.showSnackbar("Sleep timer paused playback")
            } else {
                sleepTimerMinutesLeft -= 1
            }
        }

        val activeDownloadCount = tasks.count {
            !it.isTrashed && it.status in setOf(
                DownloadStatus.QUEUED,
                DownloadStatus.EXTRACTING,
                DownloadStatus.DOWNLOADING,
                DownloadStatus.PROCESSING
            )
        }

        Scaffold(
            containerColor = colors.bg,
            snackbarHost = { SnackbarHost(snackbarHostState) },
            bottomBar = {
                val showFullPlayer = playerSession != null && playerSession?.isMinimized == false
                if (!showFullPlayer) {
                    Column(modifier = Modifier.fillMaxWidth()) {
                        playerSession?.let { activeSession ->
                            val hasNext = activeSession.queue.size > 1 || activeSession.localQueue.size > 1
                            MiniPlayerBar(
                                session = activeSession,
                                playerState = playerState,
                                onExpand = { playerSession = activeSession.copy(isMinimized = false) },
                                onSkipNext = if (hasNext) ({ skipInQueue(1) }) else null,
                                onClose = {
                                    sleepTimerMinutesLeft = 0
                                    playerSession = null
                                }
                            )
                        }
                        SnaptubeBottomBar(
                            currentTab = currentTab,
                            activeDownloads = activeDownloadCount,
                            onSelectTab = { tab ->
                                currentTab = tab
                                if (tab != MainTab.SETTINGS) {
                                    currentSettingsScreen = SettingsScreen.HOME
                                }
                            }
                        )
                    }
                }
            }
        ) { innerPadding ->
            Box(modifier = Modifier.fillMaxSize().padding(innerPadding)) {
                when (currentTab) {
                    MainTab.DOWNLOAD -> DownloadTabScreen(
                        activeSubTab = currentDownloadSubTab,
                        onSubTabSelected = { currentDownloadSubTab = it },
                        ytDlpService = ytDlpService,
                        searchHistory = searchHistory,
                        subscriptions = subscriptions,
                        bookmarks = bookmarks,
                        webHistory = webHistory,
                        onRecordSearch = { downloadManager.recordSearch(it) },
                        onClearSearchHistory = { downloadManager.clearSearchHistory() },
                        onAddSubscription = { name, url ->
                            downloadManager.addSubscription(name, url)
                            scope.launch { snackbarHostState.showSnackbar("Subscribed to $name") }
                        },
                        onRemoveSubscription = { downloadManager.removeSubscription(it) },
                        onAddBookmark = { title, url, site ->
                            downloadManager.addBookmark(title, url, site)
                            scope.launch { snackbarHostState.showSnackbar("Saved bookmark: $title") }
                        },
                        onRecordWebVisit = { title, url -> downloadManager.recordWebVisit(title, url) },
                        onClearWebHistory = { downloadManager.clearWebHistory() },
                        onRequestDownload = ::startExtractForDownload,
                        onRequestBatchPlaylist = { batchInfo ->
                            formatDialogState = FormatDialogState.Ready(batchInfo)
                        },
                        onPlayMedia = ::playRemoteItem,
                        onPlayDirectStream = { streamUrl, title, audioOnly ->
                            playerSession = PlayerSession(
                                title = title,
                                author = "Sniffed Stream",
                                mediaUrl = streamUrl,
                                sourcePageUrl = streamUrl,
                                isAudioOnly = audioOnly,
                                isMinimized = false,
                                isLocalFile = false
                            )
                        }
                    )

                    MainTab.PLAY -> PlayTabScreen(
                        tasks = tasks,
                        ytDlpService = ytDlpService,
                        onPlayTask = { task, queue, audioOnly ->
                            val minimizeOnStart = audioOnly && task.mediaKind == MediaKind.AUDIO && queue.size <= 1
                            playLocalTask(task, queue, audioOnly, keepMinimized = minimizeOnStart)
                        },
                        onPauseTask = { downloadManager.pauseTask(it) },
                        onResumeTask = { downloadManager.resumeTask(it) },
                        onPauseAll = { downloadManager.pauseAllActive() },
                        onResumeAll = { downloadManager.resumeAllPausedOrFailed() },
                        onClearFailed = { downloadManager.clearFailedTasks() },
                        onMoveToTrash = { downloadManager.moveToTrash(it) },
                        onMoveToVault = { id ->
                            downloadManager.toggleVault(id, vaulted = true)
                            scope.launch { snackbarHostState.showSnackbar("Moved to private Vault") }
                        },
                        onRenameTask = { id, newName -> downloadManager.renameTask(id, newName) },
                        onConvertToMp3 = { task ->
                            scope.launch {
                                snackbarHostState.showSnackbar("Converting ${task.title} to MP3...")
                                downloadManager.convertLocalVideoToMp3(task.id)
                                    .onSuccess { mp3 ->
                                        snackbarHostState.showSnackbar("Created MP3: ${mp3.title}")
                                    }
                                    .onFailure { err ->
                                        snackbarHostState.showSnackbar("Conversion failed: ${err.message}")
                                    }
                            }
                        },
                        onScanLocalFolder = {
                            scope.launch {
                                val count = downloadManager.scanDownloadDirectory()
                                snackbarHostState.showSnackbar(
                                    if (count > 0) "Imported $count media file(s) from folder" else "No new files found in folder"
                                )
                            }
                        },
                        onDeleteTaskPermanently = { downloadManager.deletePermanently(it) },
                        onOpenTrashScreen = {
                            currentTab = MainTab.SETTINGS
                            currentSettingsScreen = SettingsScreen.RECOVER_DELETED
                        },
                        onNavigateToDownload = { currentTab = MainTab.DOWNLOAD }
                    )

                    MainTab.SETTINGS -> SettingsTabScreen(
                        currentScreen = currentSettingsScreen,
                        onNavigateScreen = { currentSettingsScreen = it },
                        settings = settings,
                        tasks = tasks,
                        bookmarks = bookmarks,
                        downloadManager = downloadManager,
                        bridgePort = bridgePort,
                        onPlayTask = { task ->
                            playLocalTask(task, listOf(task), task.mediaKind == MediaKind.AUDIO, keepMinimized = false)
                        },
                        onExtractUrl = ::startExtractForDownload
                    )
                }

                // Clipboard detected URL banner
                AnimatedVisibility(
                    visible = clipboardBannerUrl != null && playerSession?.isMinimized != false,
                    modifier = Modifier.align(Alignment.TopEnd).padding(16.dp)
                ) {
                    clipboardBannerUrl?.let { clipUrl ->
                        Surface(
                            shape = RoundedCornerShape(16.dp),
                            color = colors.bgCard,
                            tonalElevation = 8.dp,
                            modifier = Modifier.border(1.dp, colors.brandMain, RoundedCornerShape(16.dp))
                        ) {
                            Row(
                                modifier = Modifier.padding(horizontal = 14.dp, vertical = 10.dp),
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Icon(Icons.Rounded.Link, contentDescription = null, tint = colors.brandMain, modifier = Modifier.size(18.dp))
                                Spacer(Modifier.width(8.dp))
                                Text(
                                    text = clipUrl,
                                    color = colors.textPrimary,
                                    style = MaterialTheme.typography.labelMedium,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.width(220.dp)
                                )
                                TextButton(onClick = {
                                    clipboardBannerUrl = null
                                    startExtractForDownload(clipUrl, "Copied Link")
                                }) {
                                    Text("Download", color = colors.brandMain, fontWeight = FontWeight.Bold)
                                }
                                IconButton(onClick = { clipboardBannerUrl = null }, modifier = Modifier.size(28.dp)) {
                                    Icon(Icons.Rounded.Close, contentDescription = "Dismiss", tint = colors.textSecondary, modifier = Modifier.size(16.dp))
                                }
                            }
                        }
                    }
                }

                // Stream resolving overlay before opening player
                resolvingPlayerTitle?.let { title ->
                    Surface(
                        shape = RoundedCornerShape(16.dp),
                        color = colors.bgCard,
                        tonalElevation = 10.dp,
                        modifier = Modifier.align(Alignment.Center)
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 22.dp, vertical = 16.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            CircularProgressIndicator(color = colors.brandMain, modifier = Modifier.size(22.dp), strokeWidth = 2.5.dp)
                            Spacer(Modifier.width(14.dp))
                            Text("Loading player: $title", color = colors.textPrimary, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.width(240.dp))
                            IconButton(
                                onClick = {
                                    resolvingPlayerJob?.cancel()
                                    resolvingPlayerJob = null
                                    resolvingPlayerTitle = null
                                },
                                modifier = Modifier.size(28.dp)
                            ) {
                                Icon(Icons.Rounded.Close, contentDescription = "Cancel", tint = colors.textSecondary, modifier = Modifier.size(16.dp))
                            }
                        }
                    }
                }

                // Full Player Overlay
                val activePlayer = playerSession
                if (activePlayer != null && !activePlayer.isMinimized) {
                    FullPlayerOverlay(
                        session = activePlayer,
                        playerState = playerState,
                        ytDlpService = ytDlpService,
                        cookiesPath = settings.cookiesFilePath,
                        sleepTimerMinutesLeft = sleepTimerMinutesLeft,
                        onSetSleepTimer = { mins ->
                            sleepTimerMinutesLeft = mins
                            scope.launch {
                                snackbarHostState.showSnackbar(
                                    if (mins > 0) "Sleep timer set for $mins min" else "Sleep timer turned off"
                                )
                            }
                        },
                        onToggleAudioOnly = {
                            playerSession = activePlayer.copy(isAudioOnly = !activePlayer.isAudioOnly)
                        },
                        onMinimize = {
                            playerSession = activePlayer.copy(isMinimized = true)
                        },
                        onClose = {
                            sleepTimerMinutesLeft = 0
                            playerSession = null
                        },
                        onDownloadCurrent = ::startExtractForDownload,
                        onSkipPrevious = { skipInQueue(-1) },
                        onSkipNext = { skipInQueue(1) },
                        onSelectQueueItem = { nextItem ->
                            playRemoteItem(nextItem, activePlayer.queue, activePlayer.isAudioOnly)
                        },
                        onSelectLocalQueueItem = { nextTask ->
                            playLocalTask(nextTask, activePlayer.localQueue, activePlayer.isAudioOnly, keepMinimized = false)
                        }
                    )
                }
            }
        }

        // Format Picker Modal Dialog
        formatDialogState?.let { dlgState ->
            FormatPickerDialog(
                state = dlgState,
                defaultDownloadDir = settings.downloadDir,
                defaultMp3Bitrate = settings.defaultMp3Bitrate,
                onDismiss = { formatDialogState = null },
                onRetry = { retryUrl -> startExtractForDownload(retryUrl, "") },
                onConfirmSingle = { info, format, customTitle, subtitleLang, customDir, privateToVault ->
                    downloadManager.enqueueDownload(
                        media = info,
                        format = format,
                        customTitle = customTitle,
                        subtitleLang = subtitleLang,
                        customDir = customDir,
                        privateToVault = privateToVault
                    )
                    formatDialogState = null
                    currentTab = if (privateToVault) MainTab.SETTINGS else MainTab.PLAY
                    if (privateToVault) {
                        currentSettingsScreen = SettingsScreen.VAULT
                    }
                    scope.launch {
                        snackbarHostState.showSnackbar(
                            if (privateToVault) "Private download queued into Vault" else "Added to downloads: $customTitle"
                        )
                    }
                },
                onConfirmBatch = { batchTasks ->
                    downloadManager.enqueueBatch(batchTasks)
                    formatDialogState = null
                    currentTab = MainTab.PLAY
                    scope.launch { snackbarHostState.showSnackbar("Queued ${batchTasks.size} items") }
                }
            )
        }
    }
}

@Composable
private fun SnaptubeBottomBar(
    currentTab: MainTab,
    activeDownloads: Int,
    onSelectTab: (MainTab) -> Unit
) {
    val colors = LocalSnaptubeColors.current
    Column(modifier = Modifier.fillMaxWidth().background(colors.bgBottomBar)) {
        HorizontalDivider(color = colors.border.copy(alpha = 0.45f))
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(64.dp),
            horizontalArrangement = Arrangement.SpaceEvenly,
            verticalAlignment = Alignment.CenterVertically
        ) {
            MainTab.entries.forEach { tab ->
                val selected = tab == currentTab
                val icon = when (tab) {
                    MainTab.DOWNLOAD -> Icons.Rounded.Search
                    MainTab.PLAY -> if (selected) Icons.Rounded.VideoLibrary else Icons.Rounded.PlayCircleOutline
                    MainTab.SETTINGS -> Icons.Rounded.Settings
                }
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .height(64.dp)
                        .clickable { onSelectTab(tab) },
                    contentAlignment = Alignment.Center
                ) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        Box {
                            Icon(
                                imageVector = icon,
                                contentDescription = tab.label,
                                tint = if (selected) colors.textPrimary else colors.textSecondary,
                                modifier = Modifier.size(24.dp)
                            )
                            if (tab == MainTab.PLAY && activeDownloads > 0) {
                                Box(
                                    modifier = Modifier
                                        .align(Alignment.TopEnd)
                                        .size(15.dp)
                                        .clip(CircleShape)
                                        .background(colors.brandMain),
                                    contentAlignment = Alignment.Center
                                ) {
                                    Text(
                                        text = activeDownloads.coerceAtMost(9).toString(),
                                        color = colors.onBrand,
                                        fontSize = 9.sp,
                                        fontWeight = FontWeight.ExtraBold
                                    )
                                }
                            }
                        }
                        Spacer(Modifier.height(3.dp))
                        Text(
                            text = tab.label,
                            color = if (selected) colors.textPrimary else colors.textSecondary,
                            fontSize = 11.sp,
                            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium
                        )
                    }
                }
            }
        }
    }
}
