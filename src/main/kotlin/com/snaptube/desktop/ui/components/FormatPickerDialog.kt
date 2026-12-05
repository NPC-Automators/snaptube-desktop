package com.snaptube.desktop.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.LibraryMusic
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.Movie
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.SmartDisplay
import androidx.compose.material.icons.rounded.Subtitles
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.snaptube.desktop.model.DownloadTask
import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.model.FormatOption
import com.snaptube.desktop.model.MediaKind
import com.snaptube.desktop.theme.LocalSnaptubeColors
import com.snaptube.desktop.util.FormatUtils
import java.io.File
import javax.swing.JFileChooser

sealed interface FormatDialogState {
    data class Loading(val url: String, val titleHint: String = "") : FormatDialogState
    data class Ready(val info: ExtractedMediaInfo) : FormatDialogState
    data class Error(val url: String, val message: String) : FormatDialogState
}

@Composable
fun FormatPickerDialog(
    state: FormatDialogState,
    defaultDownloadDir: String,
    defaultMp3Bitrate: Int,
    onDismiss: () -> Unit,
    onRetry: (String) -> Unit,
    onConfirmSingle: (ExtractedMediaInfo, FormatOption, String, String?, String, Boolean) -> Unit,
    onConfirmBatch: (List<DownloadTask>) -> Unit
) {
    val colors = LocalSnaptubeColors.current

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false)
    ) {
        Surface(
            modifier = Modifier
                .width(540.dp)
                .heightIn(max = 780.dp)
                .padding(16.dp),
            shape = RoundedCornerShape(24.dp),
            color = colors.bgElevated,
            tonalElevation = 8.dp
        ) {
            when (state) {
                is FormatDialogState.Loading -> {
                    Column(
                        modifier = Modifier.fillMaxWidth().padding(28.dp),
                        horizontalAlignment = Alignment.CenterHorizontally
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Text(
                                text = "Analyzing media...",
                                style = MaterialTheme.typography.titleLarge,
                                color = colors.textPrimary
                            )
                            IconButton(onClick = onDismiss) {
                                Icon(Icons.Rounded.Close, contentDescription = "Close", tint = colors.textSecondary)
                            }
                        }
                        Spacer(Modifier.height(24.dp))
                        CircularProgressIndicator(color = colors.brandMain)
                        Spacer(Modifier.height(16.dp))
                        Text(
                            text = state.titleHint.ifBlank { state.url },
                            style = MaterialTheme.typography.bodyMedium,
                            color = colors.textSecondary,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis
                        )
                        Spacer(Modifier.height(16.dp))
                    }
                }

                is FormatDialogState.Error -> {
                    Column(modifier = Modifier.fillMaxWidth().padding(24.dp)) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Text("Extraction Failed", style = MaterialTheme.typography.titleLarge, color = colors.danger)
                            IconButton(onClick = onDismiss) {
                                Icon(Icons.Rounded.Close, contentDescription = "Close", tint = colors.textSecondary)
                            }
                        }
                        Spacer(Modifier.height(12.dp))
                        Text(state.message, color = colors.textSecondary, style = MaterialTheme.typography.bodyMedium)
                        Spacer(Modifier.height(20.dp))
                        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                            TextButton(onClick = onDismiss) {
                                Text("Cancel", color = colors.textSecondary)
                            }
                            YellowPillButton(
                                text = "Retry",
                                onClick = { onRetry(state.url) },
                                modifier = Modifier.weight(1f)
                            )
                        }
                    }
                }

                is FormatDialogState.Ready -> {
                    FormatPickerReadyBody(
                        info = state.info,
                        defaultDownloadDir = defaultDownloadDir,
                        defaultMp3Bitrate = defaultMp3Bitrate,
                        onDismiss = onDismiss,
                        onConfirmSingle = onConfirmSingle,
                        onConfirmBatch = onConfirmBatch
                    )
                }
            }
        }
    }
}

@Composable
private fun FormatPickerReadyBody(
    info: ExtractedMediaInfo,
    defaultDownloadDir: String,
    defaultMp3Bitrate: Int,
    onDismiss: () -> Unit,
    onConfirmSingle: (ExtractedMediaInfo, FormatOption, String, String?, String, Boolean) -> Unit,
    onConfirmBatch: (List<DownloadTask>) -> Unit
) {
    val colors = LocalSnaptubeColors.current
    val defaultSelection = info.quickMusicFormats.firstOrNull { it.isClassicMp3 }
        ?: info.quickVideoFormats.lastOrNull()
        ?: info.allFormats.firstOrNull()
    var selectedFormat by remember(info.url) { mutableStateOf(defaultSelection) }
    var showAllFormats by remember(info.url) { mutableStateOf(false) }
    var editableTitle by remember(info.url) { mutableStateOf(info.title) }
    var selectedSubLang by remember(info.url) { mutableStateOf<String?>(null) }
    var subMenuExpanded by remember { mutableStateOf(false) }
    var privateToVault by remember(info.url) { mutableStateOf(false) }
    var customDir by remember(info.url) { mutableStateOf(defaultDownloadDir) }

    val selectedBatchIds = remember(info.url) {
        mutableStateListOf<String>().apply {
            addAll(info.playlistEntries.map { it.id })
        }
    }

    Column(modifier = Modifier.fillMaxWidth().padding(20.dp)) {
        Box(
            modifier = Modifier
                .align(Alignment.CenterHorizontally)
                .width(44.dp)
                .height(4.dp)
                .clip(RoundedCornerShape(2.dp))
                .background(colors.textMuted.copy(alpha = 0.5f))
        )
        Spacer(Modifier.height(14.dp))

        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically
        ) {
            RemoteThumbnail(
                url = info.thumbnailUrl,
                contentDescription = info.title,
                modifier = Modifier.size(width = 84.dp, height = 50.dp).clip(RoundedCornerShape(8.dp))
            )
            Spacer(Modifier.width(12.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = if (info.isPlaylist) "Download playlist (${info.playlistEntries.size} items)" else "Download video as",
                    style = MaterialTheme.typography.titleLarge,
                    color = colors.textPrimary
                )
                Text(
                    text = info.title,
                    style = MaterialTheme.typography.labelMedium,
                    color = colors.textSecondary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                // K7-B5: MovieVideoConfig's real caller — the
                // choose-format surface classifies the video against
                // the currently selected format (the original's
                // movie/TV classification drives its download-offer
                // UI) and badges movie-length videos.
                if (com.snaptube.desktop.extractor.MovieVideoConfig.isMovie(info, selectedFormat)) {
                    Text(
                        text = "Movie",
                        style = MaterialTheme.typography.labelSmall,
                        color = colors.brandMain
                    )
                }
            }
            IconButton(onClick = onDismiss) {
                Icon(Icons.Rounded.Close, contentDescription = "Close", tint = colors.textSecondary)
            }
        }

        Spacer(Modifier.height(14.dp))

        Column(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f, fill = false)
                .verticalScroll(rememberScrollState())
        ) {
            if (info.isPlaylist && info.playlistEntries.isNotEmpty()) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Text(
                        text = "Select tracks/videos (${selectedBatchIds.size}/${info.playlistEntries.size})",
                        style = MaterialTheme.typography.labelMedium,
                        color = colors.textSecondary
                    )
                    TextButton(onClick = {
                        if (selectedBatchIds.size == info.playlistEntries.size) {
                            selectedBatchIds.clear()
                        } else {
                            selectedBatchIds.clear()
                            selectedBatchIds.addAll(info.playlistEntries.map { it.id })
                        }
                    }) {
                        Text(
                            text = if (selectedBatchIds.size == info.playlistEntries.size) "Unselect all" else "Select all",
                            color = colors.brandMain
                        )
                    }
                }
                info.playlistEntries.forEach { entry ->
                    val checked = entry.id in selectedBatchIds
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(10.dp))
                            .clickable {
                                if (checked) selectedBatchIds.remove(entry.id) else selectedBatchIds.add(entry.id)
                            }
                            .padding(vertical = 4.dp, horizontal = 4.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Checkbox(
                            checked = checked,
                            onCheckedChange = { c -> if (c) selectedBatchIds.add(entry.id) else selectedBatchIds.remove(entry.id) },
                            colors = CheckboxDefaults.colors(checkedColor = colors.brandMain, checkmarkColor = colors.onBrand)
                        )
                        Text(
                            text = entry.title,
                            style = MaterialTheme.typography.bodyMedium,
                            color = colors.textPrimary,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f)
                        )
                    }
                }
                HorizontalDivider(color = colors.border, modifier = Modifier.padding(vertical = 8.dp))
            }

            if (!showAllFormats) {
                Text("Music", style = MaterialTheme.typography.labelMedium, color = colors.textSecondary)
                Spacer(Modifier.height(6.dp))
                info.quickMusicFormats.forEach { fmt ->
                    FormatOptionRow(
                        format = fmt,
                        selected = selectedFormat?.formatId == fmt.formatId,
                        onClick = { selectedFormat = fmt }
                    )
                }

                Spacer(Modifier.height(10.dp))
                Text("Video", style = MaterialTheme.typography.labelMedium, color = colors.textSecondary)
                Spacer(Modifier.height(6.dp))
                info.quickVideoFormats.forEach { fmt ->
                    FormatOptionRow(
                        format = fmt,
                        selected = selectedFormat?.formatId == fmt.formatId,
                        onClick = { selectedFormat = fmt }
                    )
                }
            } else {
                val audioAll = info.allFormats.filter { it.group == MediaKind.AUDIO }
                val videoAll = info.allFormats.filter { it.group == MediaKind.VIDEO }
                if (audioAll.isNotEmpty()) {
                    Text("Music & Audio Formats", style = MaterialTheme.typography.labelMedium, color = colors.textSecondary)
                    Spacer(Modifier.height(6.dp))
                    audioAll.forEach { fmt ->
                        FormatOptionRow(
                            format = fmt,
                            selected = selectedFormat?.formatId == fmt.formatId,
                            onClick = { selectedFormat = fmt }
                        )
                    }
                    Spacer(Modifier.height(10.dp))
                }
                if (videoAll.isNotEmpty()) {
                    Text("All Video Resolutions", style = MaterialTheme.typography.labelMedium, color = colors.textSecondary)
                    Spacer(Modifier.height(6.dp))
                    videoAll.forEach { fmt ->
                        FormatOptionRow(
                            format = fmt,
                            selected = selectedFormat?.formatId == fmt.formatId,
                            onClick = { selectedFormat = fmt }
                        )
                    }
                }
            }

            HorizontalDivider(color = colors.border, modifier = Modifier.padding(vertical = 8.dp))

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(10.dp))
                    .clickable { showAllFormats = !showAllFormats }
                    .padding(horizontal = 6.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    text = if (showAllFormats) "Quick formats" else "More formats",
                    style = MaterialTheme.typography.titleMedium,
                    color = colors.textPrimary,
                    modifier = Modifier.weight(1f)
                )
                Text(
                    text = if (showAllFormats) "Simple" else "All",
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.textSecondary
                )
                Spacer(Modifier.width(4.dp))
                Icon(
                    imageVector = if (showAllFormats) Icons.Rounded.ExpandLess else Icons.AutoMirrored.Rounded.KeyboardArrowRight,
                    contentDescription = null,
                    tint = colors.textSecondary
                )
            }

            if (info.subtitles.isNotEmpty() && !info.isPlaylist) {
                Box(modifier = Modifier.fillMaxWidth()) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(10.dp))
                            .clickable { subMenuExpanded = true }
                            .padding(horizontal = 6.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Icon(Icons.Rounded.Subtitles, contentDescription = null, tint = colors.textSecondary, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(10.dp))
                        Text("Subtitles / CC", style = MaterialTheme.typography.bodyLarge, color = colors.textPrimary, modifier = Modifier.weight(1f))
                        Text(
                            text = selectedSubLang?.let { code ->
                                info.subtitles.firstOrNull { it.languageCode == code }?.languageName ?: code
                            } ?: "Off",
                            style = MaterialTheme.typography.bodyMedium,
                            color = if (selectedSubLang != null) colors.brandMain else colors.textSecondary
                        )
                    }
                    DropdownMenu(
                        expanded = subMenuExpanded,
                        onDismissRequest = { subMenuExpanded = false }
                    ) {
                        DropdownMenuItem(
                            text = { Text("Off") },
                            onClick = { selectedSubLang = null; subMenuExpanded = false }
                        )
                        info.subtitles.forEach { sub ->
                            val suffix = if (sub.isAutoGenerated) " (Auto)" else ""
                            DropdownMenuItem(
                                text = { Text("${sub.languageName}$suffix") },
                                onClick = { selectedSubLang = sub.languageCode; subMenuExpanded = false }
                            )
                        }
                    }
                }
            }

            // Private download into Vault toggle (vault_private_download_tittle)
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(10.dp))
                    .clickable { privateToVault = !privateToVault }
                    .padding(horizontal = 6.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Icon(
                    Icons.Rounded.Lock,
                    contentDescription = null,
                    tint = if (privateToVault) colors.brandMain else colors.textSecondary,
                    modifier = Modifier.size(18.dp)
                )
                Spacer(Modifier.width(10.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text("Private download (Vault)", style = MaterialTheme.typography.bodyLarge, color = colors.textPrimary)
                    Text(
                        text = if (privateToVault) "Locked into Vault; hidden from Play tab" else "Save normally to Play library",
                        style = MaterialTheme.typography.labelSmall,
                        color = colors.textSecondary
                    )
                }
                Switch(
                    checked = privateToVault,
                    onCheckedChange = { privateToVault = it },
                    colors = SwitchDefaults.colors(checkedThumbColor = colors.onBrand, checkedTrackColor = colors.brandMain)
                )
            }

            // Custom destination folder selector (ChooseDownloadPath)
            if (!privateToVault) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .clickable {
                            val chooser = JFileChooser(File(customDir)).apply {
                                fileSelectionMode = JFileChooser.DIRECTORIES_ONLY
                            }
                            if (chooser.showOpenDialog(null) == JFileChooser.APPROVE_OPTION) {
                                chooser.selectedFile?.absolutePath?.let { customDir = it }
                            }
                        }
                        .padding(horizontal = 6.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Icon(Icons.Rounded.FolderOpen, contentDescription = null, tint = colors.textSecondary, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(10.dp))
                    Text(
                        text = customDir,
                        style = MaterialTheme.typography.labelMedium,
                        color = colors.textSecondary,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f)
                    )
                    Text("Change", style = MaterialTheme.typography.labelMedium, color = colors.brandMain, fontWeight = FontWeight.Bold)
                }
            }

            if (!info.isPlaylist) {
                Spacer(Modifier.height(6.dp))
                OutlinedTextField(
                    value = editableTitle,
                    onValueChange = { editableTitle = it },
                    label = { Text("File name") },
                    singleLine = true,
                    colors = OutlinedTextFieldDefaults.colors(
                        focusedBorderColor = colors.brandMain,
                        unfocusedBorderColor = colors.border,
                        focusedLabelColor = colors.brandMain,
                        unfocusedLabelColor = colors.textSecondary,
                        focusedTextColor = colors.textPrimary,
                        unfocusedTextColor = colors.textPrimary
                    ),
                    modifier = Modifier.fillMaxWidth()
                )
            }
        }

        Spacer(Modifier.height(14.dp))

        YellowPillButton(
            text = if (info.isPlaylist) "Download ${selectedBatchIds.size} Selected" else "Download",
            enabled = selectedFormat != null && (!info.isPlaylist || selectedBatchIds.isNotEmpty()),
            onClick = {
                val fmt = selectedFormat ?: return@YellowPillButton
                val dirOverride = if (!privateToVault && customDir != defaultDownloadDir) customDir else ""
                if (info.isPlaylist) {
                    val chosen = info.playlistEntries.filter { it.id in selectedBatchIds }
                    val tasks = chosen.map { entry ->
                        DownloadTask(
                            id = "${entry.id}_${System.currentTimeMillis() % 100000}",
                            url = entry.url,
                            title = entry.title,
                            author = entry.channelName.ifBlank { info.channelName },
                            thumbnailUrl = entry.thumbnailUrl,
                            formatId = fmt.formatId,
                            formatLabel = fmt.title,
                            ytDlpSelector = fmt.ytDlpSelector,
                            mediaKind = fmt.group,
                            isClassicMp3 = fmt.isClassicMp3,
                            mp3BitrateKbps = if (fmt.abrKbps > 0) fmt.abrKbps else defaultMp3Bitrate,
                            customDir = dirOverride,
                            durationSec = entry.durationSec,
                            isVaulted = privateToVault
                        )
                    }
                    onConfirmBatch(tasks)
                } else {
                    onConfirmSingle(info, fmt, editableTitle, selectedSubLang, dirOverride, privateToVault)
                }
            },
            modifier = Modifier.fillMaxWidth()
        )
    }
}

@Composable
private fun FormatOptionRow(
    format: FormatOption,
    selected: Boolean,
    onClick: () -> Unit
) {
    val colors = LocalSnaptubeColors.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(if (selected) colors.brandBg.copy(alpha = 0.55f) else colors.bgElevated)
            .clickable(onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Icon(
            imageVector = when {
                format.isClassicMp3 -> Icons.Rounded.LibraryMusic
                format.group == MediaKind.AUDIO -> Icons.Rounded.MusicNote
                format.height >= 720 -> Icons.Rounded.Movie
                else -> Icons.Rounded.SmartDisplay
            },
            contentDescription = null,
            tint = if (selected) colors.brandMain else colors.textSecondary,
            modifier = Modifier.size(22.dp)
        )
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = format.title,
                style = MaterialTheme.typography.titleMedium,
                color = colors.textPrimary
            )
            if (format.subtitle.isNotBlank()) {
                Text(
                    text = format.subtitle,
                    style = MaterialTheme.typography.labelSmall,
                    color = colors.textSecondary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
        }
        Text(
            text = FormatUtils.formatBytes(format.estimatedBytes),
            style = MaterialTheme.typography.bodyMedium,
            color = colors.textSecondary
        )
        Spacer(Modifier.width(12.dp))
        SnaptubeCheckCircle(selected = selected)
    }
}
