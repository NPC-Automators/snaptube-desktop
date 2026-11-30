package com.snaptube.desktop.ui.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.Bookmark
import androidx.compose.material.icons.rounded.CleaningServices
import androidx.compose.material.icons.rounded.DarkMode
import androidx.compose.material.icons.rounded.DeleteForever
import androidx.compose.material.icons.rounded.DeleteSweep
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Extension
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Language
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.LockOpen
import androidx.compose.material.icons.rounded.Notifications
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material.icons.rounded.PlayCircleOutline
import androidx.compose.material.icons.rounded.RestoreFromTrash
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.snaptube.desktop.engine.BrowserExtensionInstaller
import com.snaptube.desktop.engine.DownloadManager
import com.snaptube.desktop.engine.ExtensionIntegrationStatus
import com.snaptube.desktop.engine.ToolchainLocator
import com.snaptube.desktop.engine.ToolchainStatus
import com.snaptube.desktop.model.AppSettings
import com.snaptube.desktop.model.BookmarkEntry
import com.snaptube.desktop.model.DownloadTask
import com.snaptube.desktop.model.LargeFileItem
import com.snaptube.desktop.model.SettingsScreen
import com.snaptube.desktop.model.ThemeMode
import com.snaptube.desktop.theme.LocalSnaptubeColors
import com.snaptube.desktop.ui.components.SnaptubeCheckCircle
import com.snaptube.desktop.ui.components.YellowPillButton
import com.snaptube.desktop.util.AppInfo
import com.snaptube.desktop.util.FormatUtils
import kotlinx.coroutines.launch
import java.awt.Desktop
import java.io.File
import javax.swing.JFileChooser
import kotlin.math.roundToInt

@Composable
fun SettingsTabScreen(
    currentScreen: SettingsScreen,
    onNavigateScreen: (SettingsScreen) -> Unit,
    settings: AppSettings,
    tasks: List<DownloadTask>,
    bookmarks: List<BookmarkEntry>,
    downloadManager: DownloadManager,
    bridgePort: Int = -1,
    onPlayTask: (DownloadTask) -> Unit,
    onExtractUrl: (String, String) -> Unit,
    modifier: Modifier = Modifier
) {
    val colors = LocalSnaptubeColors.current
    val scope = rememberCoroutineScope()
    var largeFilesTotalBytes by remember { mutableStateOf(0L) }
    var largeFiles by remember { mutableStateOf<List<LargeFileItem>>(emptyList()) }

    LaunchedEffect(currentScreen, settings.downloadDir, tasks.size) {
        val scanned = downloadManager.scanLargeFiles()
        largeFiles = scanned
        largeFilesTotalBytes = scanned.sumOf { it.sizeBytes }
    }

    Column(modifier = modifier.fillMaxSize().background(colors.bg)) {
        if (currentScreen == SettingsScreen.HOME) {
            SettingsHomeList(
                settings = settings,
                trashedCount = tasks.count { it.isTrashed },
                vaultedCount = tasks.count { it.isVaulted && !it.isTrashed },
                largeFilesBytes = largeFilesTotalBytes,
                bridgePort = bridgePort,
                onNavigate = onNavigateScreen
            )
        } else {
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                IconButton(onClick = { onNavigateScreen(SettingsScreen.HOME) }) {
                    Icon(Icons.AutoMirrored.Rounded.ArrowBack, contentDescription = "Back", tint = colors.textPrimary)
                }
                Spacer(Modifier.width(4.dp))
                val title = when (currentScreen) {
                    SettingsScreen.DOWNLOAD_SETTINGS -> "Download settings"
                    SettingsScreen.PLAYBACK_SETTINGS -> "Playback settings"
                    SettingsScreen.NOTIFICATION_SETTINGS -> "Notification settings"
                    SettingsScreen.THEME -> "Theme"
                    SettingsScreen.RECOVER_DELETED -> "Recover deleted files"
                    SettingsScreen.VAULT -> "Vault"
                    SettingsScreen.BOOKMARKS -> "Bookmarks"
                    SettingsScreen.JUNK_CLEAN -> "Junk & Cache Clean"
                    SettingsScreen.LARGE_FILES -> "Large files clean"
                    SettingsScreen.ACCOUNT_COOKIES -> "Account & Cookies"
                    SettingsScreen.BROWSER_EXTENSION -> "Browser Extension (Share)"
                    SettingsScreen.LANGUAGE -> "APP Language"
                    SettingsScreen.ABOUT -> "About & Diagnostics"
                    SettingsScreen.HOME -> "Settings"
                }
                Text(title, style = MaterialTheme.typography.titleLarge, color = colors.textPrimary)
            }

            Box(modifier = Modifier.weight(1f).fillMaxWidth().padding(horizontal = 20.dp)) {
                when (currentScreen) {
                    SettingsScreen.DOWNLOAD_SETTINGS -> DownloadSettingsView(
                        settings = settings,
                        onUpdate = { downloadManager.updateSettings(it) }
                    )

                    SettingsScreen.PLAYBACK_SETTINGS -> PlaybackSettingsView(
                        settings = settings,
                        onUpdate = { downloadManager.updateSettings(it) }
                    )

                    SettingsScreen.NOTIFICATION_SETTINGS -> NotificationSettingsView(
                        settings = settings,
                        onUpdate = { downloadManager.updateSettings(it) }
                    )

                    SettingsScreen.THEME -> ThemeSettingsView(
                        settings = settings,
                        onSelectTheme = { mode -> downloadManager.updateSettings { it.copy(themeMode = mode) } }
                    )

                    SettingsScreen.RECOVER_DELETED -> RecoverDeletedView(
                        trashedTasks = tasks.filter { it.isTrashed },
                        onRestore = { downloadManager.restoreFromTrash(it) },
                        onDeleteForever = { downloadManager.deletePermanently(it) },
                        onEmptyTrash = { downloadManager.emptyTrash() }
                    )

                    SettingsScreen.VAULT -> VaultView(
                        settings = settings,
                        vaultTasks = tasks.filter { it.isVaulted && !it.isTrashed },
                        onSetPin = { hash -> downloadManager.updateSettings { it.copy(vaultPinHash = hash) } },
                        onPlay = onPlayTask,
                        onUnvault = { downloadManager.toggleVault(it, vaulted = false) },
                        onTrash = { downloadManager.moveToTrash(it) }
                    )

                    SettingsScreen.BOOKMARKS -> BookmarksView(
                        bookmarks = bookmarks,
                        onOpen = { bm -> onExtractUrl(bm.url, bm.title) },
                        onDelete = { downloadManager.removeBookmark(it) }
                    )

                    SettingsScreen.JUNK_CLEAN -> JunkCleanView(
                        downloadManager = downloadManager
                    )

                    SettingsScreen.LARGE_FILES -> LargeFilesView(
                        items = largeFiles,
                        onRefresh = {
                            scope.launch {
                                val scanned = downloadManager.scanLargeFiles()
                                largeFiles = scanned
                                largeFilesTotalBytes = scanned.sumOf { it.sizeBytes }
                            }
                        },
                        onDeleteFile = { item ->
                            runCatching { File(item.path).delete() }
                            val updated = largeFiles.filterNot { it.path == item.path }
                            largeFiles = updated
                            largeFilesTotalBytes = updated.sumOf { it.sizeBytes }
                        }
                    )

                    SettingsScreen.ACCOUNT_COOKIES -> AccountCookiesView(
                        settings = settings,
                        onUpdate = { downloadManager.updateSettings(it) }
                    )

                    SettingsScreen.BROWSER_EXTENSION -> BrowserExtensionView(
                        bridgePort = bridgePort,
                        onTestShare = { onExtractUrl("https://www.youtube.com/watch?v=dQw4w9WgXcQ", "Test Share") }
                    )

                    SettingsScreen.LANGUAGE -> LanguageView(
                        settings = settings,
                        onSelect = { lang -> downloadManager.updateSettings { it.copy(language = lang) } }
                    )

                    SettingsScreen.ABOUT -> AboutDiagnosticsView()
                    SettingsScreen.HOME -> {}
                }
            }
        }
    }
}

@Composable
private fun SettingsHomeList(
    settings: AppSettings,
    trashedCount: Int,
    vaultedCount: Int,
    largeFilesBytes: Long,
    bridgePort: Int,
    onNavigate: (SettingsScreen) -> Unit
) {
    val colors = LocalSnaptubeColors.current
    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = 20.dp, vertical = 14.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp)
    ) {
        item {
            Text(
                text = "Settings",
                style = MaterialTheme.typography.headlineMedium,
                color = colors.textPrimary,
                modifier = Modifier.padding(bottom = 12.dp)
            )
        }

        item { SettingsSectionHeader("General") }
        item {
            SettingsRow(
                icon = Icons.Rounded.Download,
                title = "Download settings",
                subtitle = "${FormatUtils.formatSpeedLimit(settings.speedLimitKbps)} • ${settings.maxConcurrentDownloads} tasks",
                onClick = { onNavigate(SettingsScreen.DOWNLOAD_SETTINGS) }
            )
        }
        item {
            SettingsRow(
                icon = Icons.Rounded.PlayCircleOutline,
                title = "Playback settings",
                subtitle = "${settings.defaultPlaybackSpeed}x • ${if (settings.autoplayNext) "Autoplay on" else "Autoplay off"}",
                onClick = { onNavigate(SettingsScreen.PLAYBACK_SETTINGS) }
            )
        }
        item {
            SettingsRow(
                icon = Icons.Rounded.Notifications,
                title = "Notification settings",
                subtitle = if (settings.desktopNotifications) "Enabled" else "Off",
                onClick = { onNavigate(SettingsScreen.NOTIFICATION_SETTINGS) }
            )
        }
        item {
            SettingsRow(
                icon = Icons.Rounded.DarkMode,
                title = "Theme",
                subtitle = settings.themeMode.label,
                onClick = { onNavigate(SettingsScreen.THEME) }
            )
        }

        item { SettingsSectionHeader("Download tools") }
        item {
            SettingsRow(
                icon = Icons.Rounded.RestoreFromTrash,
                title = "Recover deleted files",
                subtitle = if (trashedCount > 0) "$trashedCount items" else null,
                onClick = { onNavigate(SettingsScreen.RECOVER_DELETED) }
            )
        }
        item {
            SettingsRow(
                icon = Icons.Rounded.Lock,
                title = "Vault",
                subtitle = if (vaultedCount > 0) "$vaultedCount locked" else "PIN protected",
                onClick = { onNavigate(SettingsScreen.VAULT) }
            )
        }
        item {
            SettingsRow(
                icon = Icons.Rounded.Bookmark,
                title = "Bookmarks",
                onClick = { onNavigate(SettingsScreen.BOOKMARKS) }
            )
        }

        item { SettingsSectionHeader("Desktop clean") }
        item {
            SettingsRow(
                icon = Icons.Rounded.CleaningServices,
                title = "Junk Clean",
                subtitle = "Temp & partial downloads",
                onClick = { onNavigate(SettingsScreen.JUNK_CLEAN) }
            )
        }
        item {
            SettingsRow(
                icon = Icons.Rounded.Folder,
                title = "Large files clean",
                badgeText = if (largeFilesBytes > 0L) FormatUtils.formatBytes(largeFilesBytes) else null,
                onClick = { onNavigate(SettingsScreen.LARGE_FILES) }
            )
        }

        item { SettingsSectionHeader("Info") }
        item {
            SettingsRow(
                icon = Icons.Rounded.Extension,
                title = "Browser Extension",
                subtitle = if (bridgePort > 0) "Brave, Chrome, Firefox • Port $bridgePort" else "Brave, Chrome, Firefox",
                onClick = { onNavigate(SettingsScreen.BROWSER_EXTENSION) }
            )
        }
        item {
            SettingsRow(
                icon = Icons.Rounded.Person,
                title = "Account & Cookies",
                subtitle = if (settings.cookiesFilePath.isNotBlank()) "cookies.txt active" else "Optional login cookies",
                onClick = { onNavigate(SettingsScreen.ACCOUNT_COOKIES) }
            )
        }
        item {
            SettingsRow(
                icon = Icons.Rounded.Language,
                title = "APP Language",
                subtitle = settings.language,
                onClick = { onNavigate(SettingsScreen.LANGUAGE) }
            )
        }
        item {
            SettingsRow(
                icon = Icons.Rounded.Info,
                title = "About",
                subtitle = "Snaptube Desktop ${AppInfo.VERSION} • Kotlin Compose",
                onClick = { onNavigate(SettingsScreen.ABOUT) }
            )
        }
    }
}

@Composable
private fun SettingsSectionHeader(title: String) {
    val colors = LocalSnaptubeColors.current
    Text(
        text = title,
        style = MaterialTheme.typography.labelMedium,
        color = colors.textSecondary,
        modifier = Modifier.padding(top = 14.dp, bottom = 6.dp)
    )
}

@Composable
private fun SettingsRow(
    icon: ImageVector,
    title: String,
    subtitle: String? = null,
    badgeText: String? = null,
    onClick: () -> Unit
) {
    val colors = LocalSnaptubeColors.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .clickable(onClick = onClick)
            .padding(horizontal = 8.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Icon(icon, contentDescription = null, tint = colors.textSecondary, modifier = Modifier.size(22.dp))
        Spacer(Modifier.width(16.dp))
        Text(
            text = title,
            style = MaterialTheme.typography.titleMedium,
            color = colors.textPrimary,
            modifier = Modifier.weight(1f)
        )
        if (badgeText != null) {
            Surface(
                shape = RoundedCornerShape(16.dp),
                color = colors.brandMain
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 12.dp, vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Icon(Icons.Rounded.DeleteSweep, contentDescription = null, tint = colors.onBrand, modifier = Modifier.size(15.dp))
                    Spacer(Modifier.width(5.dp))
                    Text(badgeText, color = colors.onBrand, fontWeight = FontWeight.Bold, fontSize = 12.sp)
                }
            }
        } else {
            if (!subtitle.isNullOrBlank()) {
                Text(
                    text = subtitle,
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.textSecondary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.width(210.dp)
                )
                Spacer(Modifier.width(6.dp))
            }
            Icon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, contentDescription = null, tint = colors.textSecondary)
        }
    }
}

@Composable
private fun DownloadSettingsView(
    settings: AppSettings,
    onUpdate: ((AppSettings) -> AppSettings) -> Unit
) {
    val colors = LocalSnaptubeColors.current
    val speedPresets = listOf(0, 512, 1024, 2048, 5120, 10240)
    Column(
        modifier = Modifier.fillMaxSize().verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(16.dp)
    ) {
        Text("Download Path", style = MaterialTheme.typography.titleMedium, color = colors.textPrimary)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            OutlinedTextField(
                value = settings.downloadDir,
                onValueChange = { path -> onUpdate { it.copy(downloadDir = path) } },
                singleLine = true,
                modifier = Modifier.weight(1f)
            )
            OutlinedButton(onClick = {
                val chooser = JFileChooser(File(settings.downloadDir)).apply {
                    fileSelectionMode = JFileChooser.DIRECTORIES_ONLY
                }
                if (chooser.showOpenDialog(null) == JFileChooser.APPROVE_OPTION) {
                    chooser.selectedFile?.absolutePath?.let { path ->
                        onUpdate { it.copy(downloadDir = path) }
                    }
                }
            }) {
                Text("Browse")
            }
        }

        Column {
            Text(
                text = "Max Concurrent Downloads: ${settings.maxConcurrentDownloads}",
                style = MaterialTheme.typography.titleMedium,
                color = colors.textPrimary
            )
            Slider(
                value = settings.maxConcurrentDownloads.toFloat(),
                onValueChange = { v -> onUpdate { it.copy(maxConcurrentDownloads = v.roundToInt().coerceIn(1, 5)) } },
                valueRange = 1f..5f,
                steps = 3,
                colors = SliderDefaults.colors(thumbColor = colors.brandMain, activeTrackColor = colors.brandMain)
            )
        }

        // Download Speed Limit (dialog_adjust_speed_limit_layout)
        Column {
            Text(
                text = "Download Speed Limit: ${FormatUtils.formatSpeedLimit(settings.speedLimitKbps)}",
                style = MaterialTheme.typography.titleMedium,
                color = colors.textPrimary
            )
            Spacer(Modifier.height(6.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                speedPresets.forEach { kbps ->
                    FilterChip(
                        selected = settings.speedLimitKbps == kbps,
                        onClick = { onUpdate { it.copy(speedLimitKbps = kbps) } },
                        label = { Text(FormatUtils.formatSpeedLimit(kbps)) },
                        colors = FilterChipDefaults.filterChipColors(
                            selectedContainerColor = colors.brandMain,
                            selectedLabelColor = colors.onBrand
                        )
                    )
                }
            }
        }

        Column {
            Text("Default Classic MP3 Bitrate", style = MaterialTheme.typography.titleMedium, color = colors.textPrimary)
            Spacer(Modifier.height(8.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                listOf(128, 192, 320).forEach { kbps ->
                    FilterChip(
                        selected = settings.defaultMp3Bitrate == kbps,
                        onClick = { onUpdate { it.copy(defaultMp3Bitrate = kbps) } },
                        label = { Text("${kbps}kbps") },
                        colors = FilterChipDefaults.filterChipColors(
                            selectedContainerColor = colors.brandMain,
                            selectedLabelColor = colors.onBrand
                        )
                    )
                }
            }
        }

        SettingToggleRow(
            title = "Embed Cover Art & ID3 Metadata",
            subtitle = "Adds video thumbnail and artist tags to MP3/MP4 outputs via FFmpeg",
            checked = settings.embedMetadata,
            onCheckedChange = { c -> onUpdate { it.copy(embedMetadata = c) } }
        )

        SettingToggleRow(
            title = "Clipboard Video URL Monitor",
            subtitle = "Detects copied video URLs and offers one-click extraction",
            checked = settings.clipboardMonitor,
            onCheckedChange = { c -> onUpdate { it.copy(clipboardMonitor = c) } }
        )
        Spacer(Modifier.height(16.dp))
    }
}

@Composable
private fun PlaybackSettingsView(
    settings: AppSettings,
    onUpdate: ((AppSettings) -> AppSettings) -> Unit
) {
    val colors = LocalSnaptubeColors.current
    Column(verticalArrangement = Arrangement.spacedBy(16.dp)) {
        Column {
            Text("Default Playback Speed: ${settings.defaultPlaybackSpeed}x", style = MaterialTheme.typography.titleMedium, color = colors.textPrimary)
            Spacer(Modifier.height(8.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf(0.5f, 0.75f, 1.0f, 1.25f, 1.5f, 2.0f).forEach { sp ->
                    FilterChip(
                        selected = settings.defaultPlaybackSpeed == sp,
                        onClick = { onUpdate { it.copy(defaultPlaybackSpeed = sp) } },
                        label = { Text("${sp}x") },
                        colors = FilterChipDefaults.filterChipColors(
                            selectedContainerColor = colors.brandMain,
                            selectedLabelColor = colors.onBrand
                        )
                    )
                }
            }
        }
        SettingToggleRow(
            title = "Autoplay Next in Queue",
            subtitle = "Automatically plays the next track or video when playback finishes",
            checked = settings.autoplayNext,
            onCheckedChange = { c -> onUpdate { it.copy(autoplayNext = c) } }
        )
        SettingToggleRow(
            title = "Loop Current Media",
            subtitle = "Repeats the active track or video continuously",
            checked = settings.loopPlayback,
            onCheckedChange = { c -> onUpdate { it.copy(loopPlayback = c) } }
        )
    }
}

@Composable
private fun NotificationSettingsView(
    settings: AppSettings,
    onUpdate: ((AppSettings) -> AppSettings) -> Unit
) {
    Column(verticalArrangement = Arrangement.spacedBy(16.dp)) {
        SettingToggleRow(
            title = "Download completed notifications",
            subtitle = "Show desktop notification when downloads finish",
            checked = settings.desktopNotifications,
            onCheckedChange = { c -> onUpdate { it.copy(desktopNotifications = c) } }
        )
    }
}

@Composable
private fun SettingToggleRow(
    title: String,
    subtitle: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit
) {
    val colors = LocalSnaptubeColors.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(colors.bgCard)
            .padding(14.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleMedium, color = colors.textPrimary)
            Text(subtitle, style = MaterialTheme.typography.bodyMedium, color = colors.textSecondary)
        }
        Switch(
            checked = checked,
            onCheckedChange = onCheckedChange,
            colors = SwitchDefaults.colors(checkedThumbColor = colors.onBrand, checkedTrackColor = colors.brandMain)
        )
    }
}

@Composable
private fun ThemeSettingsView(
    settings: AppSettings,
    onSelectTheme: (ThemeMode) -> Unit
) {
    val colors = LocalSnaptubeColors.current
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        ThemeMode.entries.forEach { mode ->
            val selected = settings.themeMode == mode
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .background(colors.bgCard)
                    .clickable { onSelectTheme(mode) }
                    .padding(16.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(mode.label, style = MaterialTheme.typography.titleMedium, color = colors.textPrimary, modifier = Modifier.weight(1f))
                SnaptubeCheckCircle(selected = selected)
            }
        }
    }
}

@Composable
private fun RecoverDeletedView(
    trashedTasks: List<DownloadTask>,
    onRestore: (String) -> Unit,
    onDeleteForever: (String) -> Unit,
    onEmptyTrash: () -> Unit
) {
    val colors = LocalSnaptubeColors.current
    if (trashedTasks.isEmpty()) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            Text("Trash is empty", color = colors.textSecondary)
        }
    } else {
        Column(modifier = Modifier.fillMaxSize()) {
            Row(
                modifier = Modifier.fillMaxWidth().padding(bottom = 10.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text("${trashedTasks.size} deleted item(s)", color = colors.textSecondary, style = MaterialTheme.typography.bodyMedium)
                TextButton(onClick = onEmptyTrash) {
                    Text("Empty Trash", color = colors.danger, fontWeight = FontWeight.Bold)
                }
            }
            LazyColumn(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                itemsIndexed(trashedTasks, key = { idx, it -> "tr_${idx}_${it.id}" }) { _, task ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(colors.bgCard)
                            .padding(14.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(task.title, style = MaterialTheme.typography.titleMedium, color = colors.textPrimary, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(FormatUtils.formatBytes(task.totalBytes), style = MaterialTheme.typography.labelSmall, color = colors.textSecondary)
                        }
                        TextButton(onClick = { onRestore(task.id) }) {
                            Text("Restore", color = colors.brandMain)
                        }
                        IconButton(onClick = { onDeleteForever(task.id) }) {
                            Icon(Icons.Rounded.DeleteForever, contentDescription = "Delete permanently", tint = colors.danger)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun VaultView(
    settings: AppSettings,
    vaultTasks: List<DownloadTask>,
    onSetPin: (String) -> Unit,
    onPlay: (DownloadTask) -> Unit,
    onUnvault: (String) -> Unit,
    onTrash: (String) -> Unit
) {
    val colors = LocalSnaptubeColors.current
    var unlocked by remember { mutableStateOf(false) }
    var changingPin by remember { mutableStateOf(false) }
    var pinInput by remember { mutableStateOf("") }
    var pinError by remember { mutableStateOf<String?>(null) }
    var vaultQuery by remember { mutableStateOf("") }

    if (!unlocked || changingPin) {
        Column(
            modifier = Modifier.fillMaxSize(),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center
        ) {
            Icon(Icons.Rounded.Lock, contentDescription = null, tint = colors.brandMain, modifier = Modifier.size(48.dp))
            Spacer(Modifier.height(12.dp))
            Text(
                text = when {
                    changingPin -> "Enter New Vault PIN"
                    settings.vaultPinHash.isBlank() -> "Create a Vault PIN"
                    else -> "Enter Vault PIN"
                },
                style = MaterialTheme.typography.titleLarge,
                color = colors.textPrimary
            )
            Spacer(Modifier.height(14.dp))
            OutlinedTextField(
                value = pinInput,
                onValueChange = { pinInput = it; pinError = null },
                placeholder = { Text("4+ digits PIN") },
                visualTransformation = PasswordVisualTransformation(),
                singleLine = true,
                modifier = Modifier.width(240.dp)
            )
            if (pinError != null) {
                Spacer(Modifier.height(6.dp))
                Text(pinError ?: "", color = colors.danger, style = MaterialTheme.typography.labelSmall)
            }
            Spacer(Modifier.height(14.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                if (changingPin) {
                    TextButton(onClick = { changingPin = false; pinInput = ""; pinError = null }) {
                        Text("Cancel", color = colors.textSecondary)
                    }
                }
                YellowPillButton(
                    text = if (changingPin || settings.vaultPinHash.isBlank()) "Save PIN" else "Unlock Vault",
                    onClick = {
                        val trimmed = pinInput.trim()
                        if (trimmed.length < 4) {
                            pinError = "PIN must be at least 4 characters"
                            return@YellowPillButton
                        }
                        val hash = FormatUtils.sha256(trimmed)
                        if (changingPin || settings.vaultPinHash.isBlank()) {
                            onSetPin(hash)
                            changingPin = false
                            unlocked = true
                            pinInput = ""
                        } else if (hash == settings.vaultPinHash) {
                            unlocked = true
                            pinInput = ""
                        } else {
                            pinError = "Incorrect PIN"
                        }
                    }
                )
            }
        }
    } else {
        val filtered = remember(vaultTasks, vaultQuery) {
            if (vaultQuery.isBlank()) vaultTasks else vaultTasks.filter {
                it.title.contains(vaultQuery, ignoreCase = true)
            }
        }
        Column(modifier = Modifier.fillMaxSize()) {
            Row(
                modifier = Modifier.fillMaxWidth().padding(bottom = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                OutlinedTextField(
                    value = vaultQuery,
                    onValueChange = { vaultQuery = it },
                    placeholder = { Text("Search private files...") },
                    leadingIcon = { Icon(Icons.Rounded.Search, contentDescription = null) },
                    singleLine = true,
                    modifier = Modifier.weight(1f)
                )
                TextButton(onClick = { changingPin = true; pinInput = "" }) {
                    Text("Change PIN", color = colors.brandMain)
                }
            }
            if (filtered.isEmpty()) {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Text("Your private Vault is empty. Use Private Download or Play -> ⋮ -> Move to Vault.", color = colors.textSecondary)
                }
            } else {
                LazyColumn(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    itemsIndexed(filtered, key = { idx, it -> "vlt_${idx}_${it.id}" }) { _, task ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(12.dp))
                                .background(colors.bgCard)
                                .clickable { onPlay(task) }
                                .padding(14.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Column(modifier = Modifier.weight(1f)) {
                                Text(task.title, style = MaterialTheme.typography.titleMedium, color = colors.textPrimary, maxLines = 1)
                                Text("${task.formatLabel} • ${FormatUtils.formatBytes(task.totalBytes)}", style = MaterialTheme.typography.labelSmall, color = colors.textSecondary)
                            }
                            IconButton(onClick = { onUnvault(task.id) }) {
                                Icon(Icons.Rounded.LockOpen, contentDescription = "Move out of Vault", tint = colors.brandMain)
                            }
                            IconButton(onClick = { onTrash(task.id) }) {
                                Icon(Icons.Rounded.DeleteForever, contentDescription = "Delete", tint = colors.danger)
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun BookmarksView(
    bookmarks: List<BookmarkEntry>,
    onOpen: (BookmarkEntry) -> Unit,
    onDelete: (String) -> Unit
) {
    val colors = LocalSnaptubeColors.current
    if (bookmarks.isEmpty()) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            Text("No saved bookmarks yet", color = colors.textSecondary)
        }
    } else {
        LazyColumn(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            itemsIndexed(bookmarks, key = { idx, it -> "bm_${idx}_${it.id}" }) { _, bm ->
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(12.dp))
                        .background(colors.bgCard)
                        .clickable { onOpen(bm) }
                        .padding(14.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(bm.title, style = MaterialTheme.typography.titleMedium, color = colors.textPrimary)
                        Text(bm.url, style = MaterialTheme.typography.labelSmall, color = colors.textSecondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    IconButton(onClick = { onDelete(bm.id) }) {
                        Icon(Icons.Rounded.DeleteForever, contentDescription = "Remove bookmark", tint = colors.textSecondary)
                    }
                }
            }
        }
    }
}

@Composable
private fun JunkCleanView(downloadManager: DownloadManager) {
    val colors = LocalSnaptubeColors.current
    val scope = rememberCoroutineScope()
    var partialBytes by remember { mutableStateOf(0L) }
    var cacheBytes by remember { mutableStateOf(0L) }
    var cleanedMessage by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(Unit) {
        val (part, cache) = downloadManager.scanJunkBreakdown()
        partialBytes = part
        cacheBytes = cache
    }

    val totalJunk = partialBytes + cacheBytes
    Column(
        modifier = Modifier.fillMaxSize(),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center
    ) {
        Icon(Icons.Rounded.CleaningServices, contentDescription = null, tint = colors.brandMain, modifier = Modifier.size(56.dp))
        Spacer(Modifier.height(14.dp))
        Text(
            text = if (totalJunk > 0) "${FormatUtils.formatBytes(totalJunk)} junk & cache found" else "No temporary junk files found",
            style = MaterialTheme.typography.titleLarge,
            color = colors.textPrimary
        )
        Spacer(Modifier.height(10.dp))
        Text(
            text = "Incomplete .part / .ytdl files: ${FormatUtils.formatBytes(partialBytes)}  •  App cache: ${FormatUtils.formatBytes(cacheBytes)}",
            style = MaterialTheme.typography.bodyMedium,
            color = colors.textSecondary
        )
        if (cleanedMessage != null) {
            Spacer(Modifier.height(8.dp))
            Text(cleanedMessage ?: "", color = colors.success, style = MaterialTheme.typography.bodyMedium)
        }
        Spacer(Modifier.height(20.dp))
        YellowPillButton(
            text = "Clean Now",
            enabled = totalJunk > 0L,
            onClick = {
                scope.launch {
                    val freed = downloadManager.cleanJunkAndCache()
                    val (part, cache) = downloadManager.scanJunkBreakdown()
                    partialBytes = part
                    cacheBytes = cache
                    cleanedMessage = "Freed ${FormatUtils.formatBytes(freed)}"
                }
            }
        )
    }
}

@Composable
private fun LargeFilesView(
    items: List<LargeFileItem>,
    onRefresh: () -> Unit,
    onDeleteFile: (LargeFileItem) -> Unit
) {
    val colors = LocalSnaptubeColors.current
    Column(modifier = Modifier.fillMaxSize()) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(bottom = 12.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(
                text = "Files ≥ 20 MB (${items.size})",
                style = MaterialTheme.typography.titleMedium,
                color = colors.textSecondary
            )
            TextButton(onClick = onRefresh) {
                Text("Rescan", color = colors.brandMain)
            }
        }
        if (items.isEmpty()) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text("No large files found in download directory", color = colors.textSecondary)
            }
        } else {
            LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                itemsIndexed(items, key = { idx, it -> "lg_${idx}_${it.path}" }) { _, item ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(colors.bgCard)
                            .padding(12.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(item.name, style = MaterialTheme.typography.titleMedium, color = colors.textPrimary, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(FormatUtils.formatBytes(item.sizeBytes), style = MaterialTheme.typography.labelSmall, color = colors.brandText)
                        }
                        IconButton(onClick = {
                            val f = File(item.path)
                            if (f.exists() && Desktop.isDesktopSupported()) {
                                runCatching { Desktop.getDesktop().open(f.parentFile) }
                            }
                        }) {
                            Icon(Icons.Rounded.FolderOpen, contentDescription = "Open folder", tint = colors.textSecondary)
                        }
                        IconButton(onClick = { onDeleteFile(item) }) {
                            Icon(Icons.Rounded.DeleteForever, contentDescription = "Delete", tint = colors.danger)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun AccountCookiesView(
    settings: AppSettings,
    onUpdate: ((AppSettings) -> AppSettings) -> Unit
) {
    val colors = LocalSnaptubeColors.current
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(
            text = "Optional Netscape cookies.txt file for authenticated YouTube, Instagram, or Facebook downloads.",
            style = MaterialTheme.typography.bodyMedium,
            color = colors.textSecondary
        )
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            OutlinedTextField(
                value = settings.cookiesFilePath,
                onValueChange = { path -> onUpdate { it.copy(cookiesFilePath = path) } },
                placeholder = { Text("/path/to/cookies.txt") },
                singleLine = true,
                modifier = Modifier.weight(1f)
            )
            OutlinedButton(onClick = {
                val chooser = JFileChooser()
                if (chooser.showOpenDialog(null) == JFileChooser.APPROVE_OPTION) {
                    chooser.selectedFile?.absolutePath?.let { path ->
                        onUpdate { it.copy(cookiesFilePath = path) }
                    }
                }
            }) {
                Text("Select File")
            }
        }
        if (settings.cookiesFilePath.isNotBlank()) {
            TextButton(onClick = { onUpdate { it.copy(cookiesFilePath = "") } }) {
                Text("Clear Cookies Path", color = colors.danger)
            }
        }
    }
}

@Composable
private fun BrowserExtensionView(
    bridgePort: Int,
    onTestShare: () -> Unit
) {
    val colors = LocalSnaptubeColors.current
    val scope = rememberCoroutineScope()
    var status by remember { mutableStateOf<ExtensionIntegrationStatus?>(null) }
    var feedback by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(Unit) {
        status = BrowserExtensionInstaller.inspectStatus()
    }

    Column(
        modifier = Modifier.fillMaxSize().verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Surface(shape = RoundedCornerShape(16.dp), color = colors.bgCard) {
            Column(modifier = Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text("Local Desktop Bridge", style = MaterialTheme.typography.titleMedium, color = colors.textPrimary)
                Text(
                    text = if (bridgePort > 0) "Active on http://127.0.0.1:$bridgePort" else "Inactive",
                    style = MaterialTheme.typography.bodyMedium,
                    color = if (bridgePort > 0) colors.success else colors.danger
                )
                Text(
                    text = "Allows Brave, Google Chrome, Chromium, Edge, and Firefox extensions to share links, inspect formats, queue downloads, and auto-launch Snaptube Desktop.",
                    style = MaterialTheme.typography.labelSmall,
                    color = colors.textSecondary
                )
            }
        }

        Surface(shape = RoundedCornerShape(16.dp), color = colors.bgCard) {
            Column(modifier = Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text("Auto-Launch Integration (Native Messaging & snaptube://)", style = MaterialTheme.typography.titleMedium, color = colors.textPrimary)
                val st = status
                if (st != null) {
                    Text(
                        text = "Native Host: ${if (st.nativeHostScriptReady) "Installed" else "Not installed"} • snaptube:// scheme: ${if (st.protocolHandlerRegistered) "Registered" else "Not registered"}",
                        style = MaterialTheme.typography.bodyMedium,
                        color = if (st.nativeHostScriptReady && st.protocolHandlerRegistered) colors.success else colors.textSecondary
                    )
                    st.browsers.filter { it.browserInstalled || it.nativeHostInstalled }.forEach { b ->
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Text("${b.name} (${b.family})", style = MaterialTheme.typography.bodyMedium, color = colors.textPrimary)
                            Text(
                                text = if (b.nativeHostInstalled) "Ready" else "Pending",
                                style = MaterialTheme.typography.labelMedium,
                                color = if (b.nativeHostInstalled) colors.success else colors.textSecondary
                            )
                        }
                    }
                    if (st.extensionDirectory.isNotBlank()) {
                        Text(
                            text = "Extension folder: ${st.extensionDirectory}",
                            style = MaterialTheme.typography.labelSmall,
                            color = colors.textSecondary,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis
                        )
                    }
                }

                if (feedback != null) {
                    Text(feedback ?: "", style = MaterialTheme.typography.labelMedium, color = colors.brandMain)
                }

                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    YellowPillButton(
                        text = "Install Native Bridge",
                        onClick = {
                            scope.launch {
                                val updated = BrowserExtensionInstaller.installAll()
                                status = updated
                                feedback = "Installed native messaging hosts & snaptube:// handler for Chrome, Brave, Chromium, Edge, and Firefox."
                            }
                        },
                        modifier = Modifier.weight(1f)
                    )
                    OutlinedButton(onClick = {
                        val extRoot = status?.extensionDirectory?.takeIf { it.isNotBlank() }?.let { File(it) }
                        val chromiumDir = extRoot?.let { File(it, "chromium") }?.takeIf { it.exists() } ?: extRoot
                        if (chromiumDir != null && chromiumDir.exists()) {
                            runCatching {
                                if (Desktop.isDesktopSupported()) {
                                    Desktop.getDesktop().open(chromiumDir)
                                } else {
                                    ProcessBuilder("xdg-open", chromiumDir.absolutePath).start()
                                }
                            }.onFailure {
                                runCatching { ProcessBuilder("xdg-open", chromiumDir.absolutePath).start() }
                            }
                        } else {
                            feedback = "Extension folder not found in current working directory."
                        }
                    }) {
                        Text("Open Chromium Folder")
                    }
                }
            }
        }

        Surface(shape = RoundedCornerShape(16.dp), color = colors.bgCard) {
            Column(modifier = Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text("How to Load in Your Browser", style = MaterialTheme.typography.titleMedium, color = colors.textPrimary)
                Text("• Brave / Chrome / Edge: Open brave://extensions or chrome://extensions -> enable Developer mode -> Load unpacked -> select extension/chromium", style = MaterialTheme.typography.bodyMedium, color = colors.textSecondary)
                Text("• Firefox: Open about:debugging#/runtime/this-firefox -> Load Temporary Add-on -> select extension/firefox/manifest.json (or install .xpi in Firefox Nightly/Developer)", style = MaterialTheme.typography.bodyMedium, color = colors.textSecondary)
                Text("• Extension IDs: Chromium ${BrowserExtensionInstaller.CHROMIUM_EXTENSION_ID} • Firefox ${BrowserExtensionInstaller.FIREFOX_EXTENSION_ID}", style = MaterialTheme.typography.labelSmall, color = colors.textMuted)
                Spacer(Modifier.height(4.dp))
                TextButton(onClick = onTestShare) {
                    Text("Test Format Sheet Extraction", color = colors.brandMain)
                }
            }
        }
        Spacer(Modifier.height(16.dp))
    }
}

@Composable
private fun LanguageView(
    settings: AppSettings,
    onSelect: (String) -> Unit
) {
    val colors = LocalSnaptubeColors.current
    val langs = listOf("English (US)", "বাংলা (Bengali)", "हिन्दी (Hindi)", "Español", "العربية")
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        langs.forEach { lang ->
            val selected = settings.language == lang
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .background(colors.bgCard)
                    .clickable { onSelect(lang) }
                    .padding(16.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(lang, style = MaterialTheme.typography.titleMedium, color = colors.textPrimary, modifier = Modifier.weight(1f))
                SnaptubeCheckCircle(selected = selected)
            }
        }
    }
}

@Composable
private fun AboutDiagnosticsView() {
    val colors = LocalSnaptubeColors.current
    var toolchain by remember { mutableStateOf<ToolchainStatus?>(null) }

    LaunchedEffect(Unit) {
        toolchain = ToolchainLocator.inspectToolchain()
    }

    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Surface(shape = RoundedCornerShape(16.dp), color = colors.bgCard) {
            Column(modifier = Modifier.fillMaxWidth().padding(18.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Snaptube Desktop", style = MaterialTheme.typography.headlineMedium, color = colors.brandMain)
                Text("Built in Kotlin + Compose Multiplatform Desktop", style = MaterialTheme.typography.bodyLarge, color = colors.textPrimary)
                Text("Target parity: com.snaptube.premium v7.69.0.76950110", style = MaterialTheme.typography.bodyMedium, color = colors.textSecondary)
            }
        }
        Surface(shape = RoundedCornerShape(16.dp), color = colors.bgCard) {
            Column(modifier = Modifier.fillMaxWidth().padding(18.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Runtime Toolchain", style = MaterialTheme.typography.titleMedium, color = colors.textPrimary)
                Text(
                    "yt-dlp: ${toolchain?.ytDlpLabel ?: "checking..."}",
                    style = MaterialTheme.typography.bodyMedium,
                    color = if (toolchain?.ytDlpCommand != null) colors.success else colors.danger
                )
                Text(
                    "FFmpeg: ${toolchain?.ffmpegVersion ?: "checking..."}",
                    style = MaterialTheme.typography.bodyMedium,
                    color = if (toolchain?.ffmpegPath != null) colors.success else colors.danger
                )
                Text(
                    "Java Runtime: ${System.getProperty("java.version")} (${System.getProperty("os.name")} ${System.getProperty("os.arch")})",
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.textSecondary
                )
            }
        }
    }
}
