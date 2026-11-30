package com.snaptube.desktop.ui.play

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Sort
import androidx.compose.material.icons.rounded.AudioFile
import androidx.compose.material.icons.rounded.Checklist
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.FilterList
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.Headphones
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.MoreVert
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.SmartDisplay
import androidx.compose.material.icons.rounded.Sync
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.snaptube.desktop.engine.YtDlpService
import com.snaptube.desktop.model.DownloadStatus
import com.snaptube.desktop.model.DownloadTask
import com.snaptube.desktop.model.MediaKind
import com.snaptube.desktop.model.MediaProbeInfo
import com.snaptube.desktop.model.PlayLibraryFilter
import com.snaptube.desktop.model.PlaySortOrder
import com.snaptube.desktop.model.PlaySubTab
import com.snaptube.desktop.theme.LocalSnaptubeColors
import com.snaptube.desktop.ui.components.RemoteThumbnail
import com.snaptube.desktop.ui.components.VinylAudioThumbnail
import com.snaptube.desktop.ui.components.YellowPillButton
import com.snaptube.desktop.util.FormatUtils
import kotlinx.coroutines.launch
import java.awt.Desktop
import java.io.File

@Composable
fun PlayTabScreen(
    tasks: List<DownloadTask>,
    ytDlpService: YtDlpService,
    onPlayTask: (DownloadTask, List<DownloadTask>, Boolean) -> Unit,
    onPauseTask: (String) -> Unit,
    onResumeTask: (String) -> Unit,
    onPauseAll: () -> Unit,
    onResumeAll: () -> Unit,
    onClearFailed: () -> Unit,
    onMoveToTrash: (String) -> Unit,
    onMoveToVault: (String) -> Unit,
    onRenameTask: (String, String) -> Unit,
    onConvertToMp3: (DownloadTask) -> Unit,
    onScanLocalFolder: () -> Unit,
    onDeleteTaskPermanently: (String) -> Unit,
    onOpenTrashScreen: () -> Unit,
    onNavigateToDownload: () -> Unit,
    modifier: Modifier = Modifier
) {
    val colors = LocalSnaptubeColors.current
    var activeSubTab by remember { mutableStateOf(PlaySubTab.DOWNLOADED) }
    var showSearch by remember { mutableStateOf(false) }
    var searchQuery by remember { mutableStateOf("") }
    var filter by remember { mutableStateOf(PlayLibraryFilter.ALL) }
    var sortOrder by remember { mutableStateOf(PlaySortOrder.NEWEST) }
    var filterMenuOpen by remember { mutableStateOf(false) }
    var sortMenuOpen by remember { mutableStateOf(false) }
    var multiSelectMode by remember { mutableStateOf(false) }
    val selectedIds = remember { mutableStateListOf<String>() }

    var renamingTask by remember { mutableStateOf<DownloadTask?>(null) }
    var infoTask by remember { mutableStateOf<DownloadTask?>(null) }

    val visibleTasks = remember(tasks) {
        tasks.filter { !it.isTrashed && !it.isVaulted }
    }
    val activeQueue = remember(visibleTasks) {
        visibleTasks.filter { it.status != DownloadStatus.COMPLETED }
    }
    val completed = remember(visibleTasks, searchQuery, filter, sortOrder) {
        val filtered = visibleTasks.filter { it.status == DownloadStatus.COMPLETED }
            .filter { t ->
                val matchesQuery = searchQuery.isBlank() ||
                    t.title.contains(searchQuery, ignoreCase = true) ||
                    t.author.contains(searchQuery, ignoreCase = true)
                val matchesFilter = when (filter) {
                    PlayLibraryFilter.ALL -> true
                    PlayLibraryFilter.VIDEO -> t.mediaKind == MediaKind.VIDEO
                    PlayLibraryFilter.MUSIC -> t.mediaKind == MediaKind.AUDIO
                    PlayLibraryFilter.CAPTIONS -> t.subtitlePath.isNotBlank()
                }
                matchesQuery && matchesFilter
            }
        when (sortOrder) {
            PlaySortOrder.NEWEST -> filtered.sortedByDescending { it.createdAt }
            PlaySortOrder.OLDEST -> filtered.sortedBy { it.createdAt }
            PlaySortOrder.LARGEST -> filtered.sortedByDescending { it.totalBytes }
            PlaySortOrder.SMALLEST -> filtered.sortedBy { it.totalBytes }
            PlaySortOrder.NAME_AZ -> filtered.sortedBy { it.title.lowercase() }
        }
    }

    LaunchedEffect(activeQueue.size) {
        if (activeQueue.isNotEmpty() && completed.isEmpty()) {
            activeSubTab = PlaySubTab.DOWNLOADING
        }
    }

    Column(modifier = modifier.fillMaxSize().background(colors.bg)) {
        // Header matching Downloaded + Downloading tabs
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Row(
                modifier = Modifier.weight(1f),
                horizontalArrangement = Arrangement.spacedBy(18.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                PlaySubTab.entries.forEach { tab ->
                    val selected = tab == activeSubTab
                    val count = if (tab == PlaySubTab.DOWNLOADED) completed.size else activeQueue.size
                    Column(
                        modifier = Modifier
                            .clip(RoundedCornerShape(8.dp))
                            .clickable {
                                activeSubTab = tab
                                multiSelectMode = false
                                selectedIds.clear()
                            }
                            .padding(horizontal = 4.dp, vertical = 4.dp),
                        horizontalAlignment = Alignment.CenterHorizontally
                    ) {
                        Text(
                            text = if (count > 0) "${tab.label} ($count)" else tab.label,
                            style = MaterialTheme.typography.titleLarge,
                            color = if (selected) colors.textPrimary else colors.textSecondary,
                            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium
                        )
                        Spacer(Modifier.height(4.dp))
                        Box(
                            modifier = Modifier
                                .width(32.dp)
                                .height(3.dp)
                                .clip(RoundedCornerShape(2.dp))
                                .background(if (selected) colors.brandMain else colors.bg.copy(alpha = 0f))
                        )
                    }
                }
            }

            if (activeSubTab == PlaySubTab.DOWNLOADED) {
                IconButton(onClick = onScanLocalFolder) {
                    Icon(Icons.Rounded.Sync, contentDescription = "Scan download folder", tint = colors.textPrimary)
                }
                IconButton(onClick = {
                    multiSelectMode = !multiSelectMode
                    if (!multiSelectMode) selectedIds.clear()
                }) {
                    Icon(
                        Icons.Rounded.Checklist,
                        contentDescription = "Batch select",
                        tint = if (multiSelectMode) colors.brandMain else colors.textPrimary
                    )
                }
                Box {
                    IconButton(onClick = { sortMenuOpen = true }) {
                        Icon(
                            Icons.AutoMirrored.Rounded.Sort,
                            contentDescription = "Sort",
                            tint = if (sortOrder != PlaySortOrder.NEWEST) colors.brandMain else colors.textPrimary
                        )
                    }
                    DropdownMenu(expanded = sortMenuOpen, onDismissRequest = { sortMenuOpen = false }) {
                        PlaySortOrder.entries.forEach { order ->
                            DropdownMenuItem(
                                text = { Text(order.label) },
                                onClick = {
                                    sortOrder = order
                                    sortMenuOpen = false
                                }
                            )
                        }
                    }
                }
                Box {
                    IconButton(onClick = { filterMenuOpen = true }) {
                        Icon(
                            imageVector = Icons.Rounded.FilterList,
                            contentDescription = "Filter",
                            tint = if (filter != PlayLibraryFilter.ALL) colors.brandMain else colors.textPrimary
                        )
                    }
                    DropdownMenu(expanded = filterMenuOpen, onDismissRequest = { filterMenuOpen = false }) {
                        PlayLibraryFilter.entries.forEach { f ->
                            DropdownMenuItem(
                                text = { Text(f.label) },
                                onClick = {
                                    filter = f
                                    filterMenuOpen = false
                                }
                            )
                        }
                    }
                }
            }
            IconButton(onClick = onOpenTrashScreen) {
                Icon(Icons.Rounded.DeleteOutline, contentDescription = "Recover deleted files", tint = colors.textPrimary)
            }
            IconButton(onClick = {
                showSearch = !showSearch
                if (!showSearch) searchQuery = ""
            }) {
                Icon(
                    imageVector = Icons.Rounded.Search,
                    contentDescription = "Search local files",
                    tint = if (showSearch) colors.brandMain else colors.textPrimary
                )
            }
        }

        AnimatedVisibility(visible = showSearch) {
            OutlinedTextField(
                value = searchQuery,
                onValueChange = { searchQuery = it },
                placeholder = { Text("Search downloaded videos & music...") },
                singleLine = true,
                trailingIcon = {
                    if (searchQuery.isNotEmpty()) {
                        IconButton(onClick = { searchQuery = "" }) {
                            Icon(Icons.Rounded.Close, contentDescription = "Clear")
                        }
                    }
                },
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp, vertical = 4.dp)
            )
        }

        // Batch Multi-Select Action Bar
        AnimatedVisibility(visible = multiSelectMode && activeSubTab == PlaySubTab.DOWNLOADED) {
            Surface(
                color = colors.bgElevated,
                modifier = Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 4.dp),
                shape = RoundedCornerShape(12.dp)
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Text("${selectedIds.size} selected", color = colors.textPrimary, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
                    TextButton(onClick = {
                        if (selectedIds.size == completed.size) selectedIds.clear() else {
                            selectedIds.clear()
                            selectedIds.addAll(completed.map { it.id })
                        }
                    }) {
                        Text(if (selectedIds.size == completed.size) "None" else "All", color = colors.brandMain)
                    }
                    TextButton(
                        enabled = selectedIds.isNotEmpty(),
                        onClick = {
                            selectedIds.toList().forEach { onMoveToVault(it) }
                            selectedIds.clear()
                            multiSelectMode = false
                        }
                    ) {
                        Text("Vault", color = colors.brandMain)
                    }
                    TextButton(
                        enabled = selectedIds.isNotEmpty(),
                        onClick = {
                            selectedIds.toList().forEach { onMoveToTrash(it) }
                            selectedIds.clear()
                            multiSelectMode = false
                        }
                    ) {
                        Text("Trash", color = colors.danger)
                    }
                }
            }
        }

        if (activeSubTab == PlaySubTab.DOWNLOADING) {
            if (activeQueue.isEmpty()) {
                Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        Text("No active downloads", style = MaterialTheme.typography.titleLarge, color = colors.textPrimary)
                        Spacer(Modifier.height(8.dp))
                        Text("All queued and ongoing downloads will appear here.", color = colors.textSecondary)
                        Spacer(Modifier.height(16.dp))
                        YellowPillButton("Find Videos & Music", onClick = onNavigateToDownload)
                    }
                }
            } else {
                Row(
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 4.dp),
                    horizontalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    TextButton(onClick = onPauseAll) { Text("Pause All", color = colors.brandMain) }
                    TextButton(onClick = onResumeAll) { Text("Resume All", color = colors.brandMain) }
                    if (activeQueue.any { it.status == DownloadStatus.FAILED }) {
                        TextButton(onClick = onClearFailed) { Text("Clear Failed", color = colors.danger) }
                    }
                }
                LazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(horizontal = 20.dp, vertical = 8.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    itemsIndexed(activeQueue, key = { idx, it -> "act_${idx}_${it.id}" }) { _, task ->
                        ActiveDownloadRow(
                            task = task,
                            onPause = { onPauseTask(task.id) },
                            onResume = { onResumeTask(task.id) },
                            onCancel = { onDeleteTaskPermanently(task.id) }
                        )
                    }
                }
            }
        } else {
            if (filter != PlayLibraryFilter.ALL) {
                Row(modifier = Modifier.padding(horizontal = 20.dp, vertical = 4.dp)) {
                    FilterChip(
                        selected = true,
                        onClick = { filter = PlayLibraryFilter.ALL },
                        label = { Text("Filter: ${filter.label} ×") },
                        colors = FilterChipDefaults.filterChipColors(
                            selectedContainerColor = colors.brandMain,
                            selectedLabelColor = colors.onBrand
                        )
                    )
                }
            }

            if (completed.isEmpty()) {
                Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        Text(
                            text = if (searchQuery.isNotBlank()) "No matching downloaded files" else "No files yet",
                            style = MaterialTheme.typography.titleLarge,
                            color = colors.textPrimary
                        )
                        Spacer(Modifier.height(8.dp))
                        Text(
                            text = "Search YouTube, paste any link, or scan your download folder.",
                            style = MaterialTheme.typography.bodyMedium,
                            color = colors.textSecondary
                        )
                        Spacer(Modifier.height(18.dp))
                        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                            YellowPillButton("Find Videos & Music", onClick = onNavigateToDownload)
                            TextButton(onClick = onScanLocalFolder) {
                                Text("Scan Folder", color = colors.brandMain)
                            }
                        }
                    }
                }
            } else {
                LazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(horizontal = 20.dp, vertical = 8.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    itemsIndexed(completed, key = { idx, it -> "cmp_${idx}_${it.id}" }) { _, task ->
                        val checked = task.id in selectedIds
                        CompletedMediaRow(
                            task = task,
                            multiSelectMode = multiSelectMode,
                            checked = checked,
                            onToggleSelect = {
                                if (checked) selectedIds.remove(task.id) else selectedIds.add(task.id)
                            },
                            onPlay = { onPlayTask(task, completed, task.mediaKind == MediaKind.AUDIO) },
                            onPlayAudioOnly = { onPlayTask(task, completed, true) },
                            onConvertToMp3 = { onConvertToMp3(task) },
                            onShowInfo = { infoTask = task },
                            onRename = { renamingTask = task },
                            onMoveToVault = { onMoveToVault(task.id) },
                            onMoveToTrash = { onMoveToTrash(task.id) }
                        )
                    }
                }
            }
        }
    }

    renamingTask?.let { task ->
        var text by remember(task.id) { mutableStateOf(task.title) }
        AlertDialog(
            onDismissRequest = { renamingTask = null },
            title = { Text("Rename file") },
            text = {
                OutlinedTextField(
                    value = text,
                    onValueChange = { text = it },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    onRenameTask(task.id, text)
                    renamingTask = null
                }) {
                    Text("Save", color = colors.brandMain, fontWeight = FontWeight.Bold)
                }
            },
            dismissButton = {
                TextButton(onClick = { renamingTask = null }) {
                    Text("Cancel", color = colors.textSecondary)
                }
            }
        )
    }

    infoTask?.let { task ->
        var probe by remember(task.id) { mutableStateOf<MediaProbeInfo?>(null) }
        var probing by remember(task.id) { mutableStateOf(true) }
        LaunchedEffect(task.id) {
            probing = true
            probe = ytDlpService.probeMediaFile(task.filePath)
            probing = false
        }
        AlertDialog(
            onDismissRequest = { infoTask = null },
            title = { Text("Media Properties") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(task.title, fontWeight = FontWeight.Bold, color = colors.textPrimary)
                    Text("Path: ${task.filePath}", style = MaterialTheme.typography.labelSmall, color = colors.textSecondary)
                    Text("Size: ${FormatUtils.formatBytes(task.totalBytes)}", style = MaterialTheme.typography.bodyMedium)
                    if (probing) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            CircularProgressIndicator(modifier = Modifier.size(16.dp), strokeWidth = 2.dp)
                            Spacer(Modifier.width(8.dp))
                            Text("Reading codec metadata with ffprobe...")
                        }
                    } else if (probe != null) {
                        val p = probe!!
                        Text("Container: ${p.container}", style = MaterialTheme.typography.bodyMedium)
                        Text("Resolution: ${p.resolution}", style = MaterialTheme.typography.bodyMedium)
                        Text("Video codec: ${p.videoCodec}", style = MaterialTheme.typography.bodyMedium)
                        Text("Audio codec: ${p.audioCodec} (${p.sampleRate})", style = MaterialTheme.typography.bodyMedium)
                        Text("Bitrate: ${p.bitrateKbps} kbps", style = MaterialTheme.typography.bodyMedium)
                        Text("Duration: ${FormatUtils.formatDuration(p.durationSec)}", style = MaterialTheme.typography.bodyMedium)
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { infoTask = null }) {
                    Text("OK", color = colors.brandMain)
                }
            }
        )
    }
}

@Composable
private fun ActiveDownloadRow(
    task: DownloadTask,
    onPause: () -> Unit,
    onResume: () -> Unit,
    onCancel: () -> Unit
) {
    val colors = LocalSnaptubeColors.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(colors.bgCard)
            .border(1.dp, colors.border.copy(alpha = 0.55f), RoundedCornerShape(14.dp))
            .padding(12.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        if (task.mediaKind == MediaKind.AUDIO) {
            VinylAudioThumbnail(task.thumbnailUrl, task.title, size = 56.dp)
        } else {
            RemoteThumbnail(
                url = task.thumbnailUrl,
                contentDescription = task.title,
                modifier = Modifier.size(width = 88.dp, height = 56.dp).clip(RoundedCornerShape(8.dp))
            )
        }
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = task.title,
                    style = MaterialTheme.typography.titleMedium,
                    color = colors.textPrimary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f)
                )
                Spacer(Modifier.width(8.dp))
                Surface(
                    shape = RoundedCornerShape(6.dp),
                    color = colors.brandBg
                ) {
                    Text(
                        text = task.formatLabel,
                        color = colors.brandMain,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.SemiBold,
                        modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp)
                    )
                }
            }
            Spacer(Modifier.height(6.dp))
            LinearProgressIndicator(
                progress = { task.progress.coerceIn(0f, 1f) },
                color = if (task.status == DownloadStatus.FAILED) colors.danger else colors.brandMain,
                trackColor = colors.border,
                modifier = Modifier.fillMaxWidth().height(5.dp).clip(RoundedCornerShape(3.dp))
            )
            Spacer(Modifier.height(5.dp))
            val statusLine = when (task.status) {
                DownloadStatus.QUEUED -> "Queued..."
                DownloadStatus.EXTRACTING -> "Resolving stream..."
                DownloadStatus.DOWNLOADING -> buildList {
                    add(FormatUtils.percentText(task.progress))
                    if (task.totalBytes > 0) {
                        add("${FormatUtils.formatBytes(task.downloadedBytes)} / ${FormatUtils.formatBytes(task.totalBytes)}")
                    }
                    if (task.speedText.isNotBlank()) add(task.speedText)
                    if (task.etaText.isNotBlank()) add("ETA ${task.etaText}")
                }.joinToString(" • ")
                DownloadStatus.PROCESSING -> task.speedText.ifBlank { "Muxing / Converting with FFmpeg..." }
                DownloadStatus.PAUSED -> "Paused (${FormatUtils.percentText(task.progress)})"
                DownloadStatus.FAILED -> task.errorMessage ?: "Download failed"
                DownloadStatus.COMPLETED -> "Completed"
            }
            Text(
                text = statusLine,
                style = MaterialTheme.typography.labelSmall,
                color = if (task.status == DownloadStatus.FAILED) colors.danger else colors.textSecondary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
        }
        Spacer(Modifier.width(8.dp))
        when (task.status) {
            DownloadStatus.DOWNLOADING, DownloadStatus.EXTRACTING, DownloadStatus.QUEUED, DownloadStatus.PROCESSING -> {
                IconButton(onClick = onPause) {
                    Icon(Icons.Rounded.Pause, contentDescription = "Pause", tint = colors.textPrimary)
                }
            }
            DownloadStatus.PAUSED, DownloadStatus.FAILED -> {
                IconButton(onClick = onResume) {
                    Icon(Icons.Rounded.Refresh, contentDescription = "Resume / Retry", tint = colors.brandMain)
                }
            }
            else -> {}
        }
        IconButton(onClick = onCancel) {
            Icon(Icons.Rounded.Close, contentDescription = "Remove", tint = colors.textSecondary)
        }
    }
}

@Composable
private fun CompletedMediaRow(
    task: DownloadTask,
    multiSelectMode: Boolean,
    checked: Boolean,
    onToggleSelect: () -> Unit,
    onPlay: () -> Unit,
    onPlayAudioOnly: () -> Unit,
    onConvertToMp3: () -> Unit,
    onShowInfo: () -> Unit,
    onRename: () -> Unit,
    onMoveToVault: () -> Unit,
    onMoveToTrash: () -> Unit
) {
    val colors = LocalSnaptubeColors.current
    var menuOpen by remember { mutableStateOf(false) }

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(if (checked) colors.brandBg.copy(alpha = 0.4f) else colors.bgCard.copy(alpha = 0.65f))
            .clickable(onClick = if (multiSelectMode) onToggleSelect else onPlay)
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        if (multiSelectMode) {
            Checkbox(
                checked = checked,
                onCheckedChange = { onToggleSelect() },
                colors = CheckboxDefaults.colors(checkedColor = colors.brandMain, checkmarkColor = colors.onBrand)
            )
            Spacer(Modifier.width(6.dp))
        }
        if (task.mediaKind == MediaKind.AUDIO) {
            VinylAudioThumbnail(task.thumbnailUrl, task.title, size = 64.dp)
        } else {
            RemoteThumbnail(
                url = task.thumbnailUrl,
                contentDescription = task.title,
                modifier = Modifier
                    .size(width = 104.dp, height = 62.dp)
                    .clip(RoundedCornerShape(8.dp))
            )
        }

        Spacer(Modifier.width(14.dp))

        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = task.title,
                style = MaterialTheme.typography.titleMedium,
                color = colors.textPrimary,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                lineHeight = 19.sp
            )
            Spacer(Modifier.height(6.dp))
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Icon(
                    imageVector = if (task.mediaKind == MediaKind.AUDIO) Icons.Rounded.MusicNote else Icons.Rounded.SmartDisplay,
                    contentDescription = null,
                    tint = colors.textSecondary,
                    modifier = Modifier.size(15.dp)
                )
                val meta = buildList {
                    if (task.durationSec > 0) add(FormatUtils.formatDuration(task.durationSec))
                    if (task.totalBytes > 0) add(FormatUtils.formatBytes(task.totalBytes))
                    add(task.formatLabel)
                }.joinToString("  |  ")
                Text(
                    text = meta,
                    style = MaterialTheme.typography.labelMedium,
                    color = colors.textSecondary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                if (task.subtitlePath.isNotBlank()) {
                    Box(
                        modifier = Modifier
                            .border(1.dp, colors.textSecondary, RoundedCornerShape(4.dp))
                            .padding(horizontal = 4.dp, vertical = 1.dp)
                    ) {
                        Text("CC", fontSize = 10.sp, color = colors.textSecondary, fontWeight = FontWeight.Bold)
                    }
                }
            }
        }

        if (!multiSelectMode) {
            Box {
                IconButton(onClick = { menuOpen = true }) {
                    Icon(Icons.Rounded.MoreVert, contentDescription = "More actions", tint = colors.textSecondary)
                }
                DropdownMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
                    DropdownMenuItem(
                        text = { Text("Play") },
                        leadingIcon = { Icon(Icons.Rounded.PlayArrow, contentDescription = null) },
                        onClick = { menuOpen = false; onPlay() }
                    )
                    DropdownMenuItem(
                        text = { Text("Play as Audio (Mini-bar)") },
                        leadingIcon = { Icon(Icons.Rounded.Headphones, contentDescription = null) },
                        onClick = { menuOpen = false; onPlayAudioOnly() }
                    )
                    if (task.mediaKind == MediaKind.VIDEO) {
                        DropdownMenuItem(
                            text = { Text("Convert to MP3 (FFmpeg)") },
                            leadingIcon = { Icon(Icons.Rounded.AudioFile, contentDescription = null) },
                            onClick = { menuOpen = false; onConvertToMp3() }
                        )
                    }
                    DropdownMenuItem(
                        text = { Text("Media Info") },
                        leadingIcon = { Icon(Icons.Rounded.Info, contentDescription = null) },
                        onClick = { menuOpen = false; onShowInfo() }
                    )
                    DropdownMenuItem(
                        text = { Text("Open Containing Folder") },
                        leadingIcon = { Icon(Icons.Rounded.FolderOpen, contentDescription = null) },
                        onClick = {
                            menuOpen = false
                            val f = File(task.filePath)
                            val target = if (f.exists()) f.parentFile else f
                            if (target != null && target.exists() && Desktop.isDesktopSupported()) {
                                runCatching { Desktop.getDesktop().open(target) }
                            }
                        }
                    )
                    DropdownMenuItem(
                        text = { Text("Open in System Player") },
                        leadingIcon = { Icon(Icons.Rounded.SmartDisplay, contentDescription = null) },
                        onClick = {
                            menuOpen = false
                            val f = File(task.filePath)
                            if (f.exists() && Desktop.isDesktopSupported()) {
                                runCatching { Desktop.getDesktop().open(f) }
                            }
                        }
                    )
                    DropdownMenuItem(
                        text = { Text("Rename") },
                        onClick = { menuOpen = false; onRename() }
                    )
                    DropdownMenuItem(
                        text = { Text("Move to Vault") },
                        leadingIcon = { Icon(Icons.Rounded.Lock, contentDescription = null) },
                        onClick = { menuOpen = false; onMoveToVault() }
                    )
                    DropdownMenuItem(
                        text = { Text("Delete to Trash", color = colors.danger) },
                        leadingIcon = { Icon(Icons.Rounded.DeleteOutline, contentDescription = null, tint = colors.danger) },
                        onClick = { menuOpen = false; onMoveToTrash() }
                    )
                }
            }
        }
    }
}
