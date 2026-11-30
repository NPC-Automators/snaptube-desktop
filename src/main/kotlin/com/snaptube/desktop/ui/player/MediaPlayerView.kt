package com.snaptube.desktop.ui.player

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Comment
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.Bedtime
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Forward10
import androidx.compose.material.icons.rounded.Fullscreen
import androidx.compose.material.icons.rounded.FullscreenExit
import androidx.compose.material.icons.rounded.Headphones
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.KeyboardArrowUp
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Repeat
import androidx.compose.material.icons.rounded.RepeatOne
import androidx.compose.material.icons.rounded.Replay10
import androidx.compose.material.icons.rounded.SkipNext
import androidx.compose.material.icons.rounded.SkipPrevious
import androidx.compose.material.icons.rounded.Speed
import androidx.compose.material.icons.rounded.Subtitles
import androidx.compose.material.icons.rounded.Videocam
import androidx.compose.material.icons.automirrored.rounded.VolumeOff
import androidx.compose.material.icons.automirrored.rounded.VolumeUp
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.snaptube.desktop.engine.YtDlpService
import com.snaptube.desktop.model.DownloadTask
import com.snaptube.desktop.model.MediaItem
import com.snaptube.desktop.model.PlayerSession
import com.snaptube.desktop.model.SubtitleCue
import com.snaptube.desktop.model.VideoComment
import com.snaptube.desktop.theme.LocalSnaptubeColors
import com.snaptube.desktop.ui.components.RemoteThumbnail
import com.snaptube.desktop.ui.components.VinylAudioThumbnail
import com.snaptube.desktop.ui.components.YellowPillButton
import com.snaptube.desktop.util.FormatUtils
import io.github.kdroidfilter.composemediaplayer.InitialPlayerState
import io.github.kdroidfilter.composemediaplayer.SubtitleTrack
import io.github.kdroidfilter.composemediaplayer.VideoPlayerState
import io.github.kdroidfilter.composemediaplayer.VideoPlayerSurface
import io.github.kdroidfilter.composemediaplayer.rememberVideoPlayerState
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.awt.Desktop
import java.io.File

@Composable
fun rememberSnaptubePlayerController(
    session: PlayerSession?,
    defaultPlaybackSpeed: Float,
    loopPlayback: Boolean,
    onEnded: () -> Unit
): VideoPlayerState {
    val playerState = rememberVideoPlayerState()

    LaunchedEffect(loopPlayback) {
        playerState.loop = loopPlayback
    }

    LaunchedEffect(onEnded) {
        playerState.onPlaybackEnded = onEnded
    }

    LaunchedEffect(session?.mediaUrl) {
        if (session != null && session.mediaUrl.isNotBlank()) {
            // Note: do NOT call playerState.clearError() on Main/LaunchedEffect because
            // LinuxVideoPlayerState.clearError() runs runBlocking { withContext(Dispatchers.Main) },
            // which deadlocks AWT-EventQueue-0. openUri() clears error safely internally.
            playerState.openUri(session.mediaUrl, InitialPlayerState.PLAY)
            if (session.subtitlePath.isNotBlank() && File(session.subtitlePath).exists()) {
                playerState.selectSubtitleTrack(
                    SubtitleTrack(
                        label = "Subtitles",
                        language = "default",
                        src = File(session.subtitlePath).toURI().toString()
                    )
                )
            } else if (playerState.subtitlesEnabled) {
                playerState.disableSubtitles()
            }
        } else if (playerState.hasMedia || playerState.isPlaying) {
            playerState.stop()
        }
    }

    LaunchedEffect(session?.mediaUrl, playerState.isLoading, defaultPlaybackSpeed) {
        if (session != null && !playerState.isLoading && playerState.hasMedia) {
            playerState.playbackSpeed = defaultPlaybackSpeed
        }
    }

    DisposableEffect(Unit) {
        onDispose {
            runCatching { playerState.dispose() }
        }
    }
    return playerState
}

@Composable
fun FullPlayerOverlay(
    session: PlayerSession,
    playerState: VideoPlayerState,
    ytDlpService: YtDlpService,
    cookiesPath: String,
    sleepTimerMinutesLeft: Int,
    onSetSleepTimer: (Int) -> Unit,
    onToggleAudioOnly: () -> Unit,
    onMinimize: () -> Unit,
    onClose: () -> Unit,
    onDownloadCurrent: (String, String) -> Unit,
    onSkipPrevious: () -> Unit,
    onSkipNext: () -> Unit,
    onSelectQueueItem: (MediaItem) -> Unit,
    onSelectLocalQueueItem: (DownloadTask) -> Unit,
    modifier: Modifier = Modifier
) {
    val colors = LocalSnaptubeColors.current
    val scope = rememberCoroutineScope()
    val focusRequester = remember { FocusRequester() }

    var speedMenuOpen by remember { mutableStateOf(false) }
    var sleepMenuOpen by remember { mutableStateOf(false) }
    var showDescription by remember { mutableStateOf(false) }
    var showLyrics by remember(session.mediaUrl) { mutableStateOf(session.subtitlePath.isNotBlank()) }
    var comments by remember(session.sourcePageUrl) { mutableStateOf<List<VideoComment>?>(null) }
    var loadingComments by remember(session.sourcePageUrl) { mutableStateOf(false) }
    var commentsError by remember(session.sourcePageUrl) { mutableStateOf<String?>(null) }

    val subtitleCues = remember(session.subtitlePath) {
        if (session.subtitlePath.isNotBlank() && File(session.subtitlePath).exists()) {
            runCatching { FormatUtils.parseSubtitleCues(File(session.subtitlePath).readText()) }.getOrDefault(emptyList())
        } else {
            emptyList()
        }
    }

    LaunchedEffect(Unit) {
        runCatching { focusRequester.requestFocus() }
    }

    fun totalDurationSec(): Double {
        return FormatUtils.parseClockToSec(playerState.durationText)
            .takeIf { it > 0.0 }
            ?: session.durationSec.toDouble().takeIf { it > 0.0 }
            ?: 0.0
    }

    fun seekRelativeSeconds(deltaSec: Double) {
        val dur = totalDurationSec()
        if (dur <= 0.0) return
        val cur = FormatUtils.parseClockToSec(playerState.positionText)
            .takeIf { it > 0.0 || playerState.sliderPos <= 0f }
            ?: (playerState.sliderPos / 1000.0) * dur
        val nextSec = (cur + deltaSec).coerceIn(0.0, dur)
        val slider = ((nextSec / dur) * 1000.0).toFloat().coerceIn(0f, 1000f)
        playerState.seekTo(slider)
    }

    val hasQueuePrevNext = session.queue.size > 1 || session.localQueue.size > 1

    Column(
        modifier = modifier
            .fillMaxSize()
            .background(colors.bg)
            .focusRequester(focusRequester)
            .focusable()
            .onKeyEvent { ev ->
                if (ev.type != KeyEventType.KeyDown) return@onKeyEvent false
                when (ev.key) {
                    Key.Spacebar -> {
                        if (playerState.isPlaying) playerState.pause() else playerState.play()
                        true
                    }
                    Key.DirectionLeft -> {
                        seekRelativeSeconds(-10.0)
                        true
                    }
                    Key.DirectionRight -> {
                        seekRelativeSeconds(10.0)
                        true
                    }
                    Key.M -> {
                        playerState.volume = if (playerState.volume > 0f) 0f else 1f
                        true
                    }
                    Key.F -> {
                        playerState.toggleFullscreen()
                        true
                    }
                    else -> false
                }
            }
    ) {
        // Top Header Bar
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(colors.bgElevated)
                .padding(horizontal = 12.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            IconButton(onClick = onMinimize) {
                Icon(Icons.Rounded.KeyboardArrowDown, contentDescription = "Minimize to mini-bar", tint = colors.textPrimary)
            }
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = session.title,
                    style = MaterialTheme.typography.titleMedium,
                    color = colors.textPrimary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                if (session.author.isNotBlank()) {
                    Text(
                        text = session.author,
                        style = MaterialTheme.typography.labelSmall,
                        color = colors.textSecondary,
                        maxLines = 1
                    )
                }
            }
            if (sleepTimerMinutesLeft > 0) {
                Surface(
                    shape = RoundedCornerShape(12.dp),
                    color = colors.brandBg,
                    modifier = Modifier.padding(end = 6.dp)
                ) {
                    Text(
                        text = "Sleep ${sleepTimerMinutesLeft}m",
                        color = colors.brandMain,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 3.dp)
                    )
                }
            }
            if (session.isLocalFile) {
                TextButton(onClick = {
                    val f = File(session.mediaUrl.removePrefix("file://"))
                    if (f.exists() && Desktop.isDesktopSupported()) {
                        runCatching { Desktop.getDesktop().open(f) }
                    }
                }) {
                    Icon(Icons.AutoMirrored.Rounded.OpenInNew, contentDescription = null, tint = colors.textSecondary, modifier = Modifier.size(16.dp))
                    Spacer(Modifier.width(4.dp))
                    Text("System Player", color = colors.textSecondary, fontSize = 12.sp)
                }
            }
            IconButton(onClick = onClose) {
                Icon(Icons.Rounded.Close, contentDescription = "Close player", tint = colors.textPrimary)
            }
        }

        // Video / Audio + Lyrics Stage
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .then(if (playerState.isFullscreen) Modifier.weight(1f) else Modifier.height(360.dp))
                .background(Color.Black),
            contentAlignment = Alignment.Center
        ) {
            if (!session.isAudioOnly) {
                VideoPlayerSurface(
                    playerState = playerState,
                    modifier = Modifier.fillMaxSize(),
                    contentScale = ContentScale.Fit
                )
            } else {
                Row(
                    modifier = Modifier.fillMaxSize().background(Color(0xFF121212)).padding(horizontal = 24.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.Center
                ) {
                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.Center,
                        modifier = Modifier.weight(1f)
                    ) {
                        VinylAudioThumbnail(session.thumbnailUrl, session.title, size = 168.dp)
                        Spacer(Modifier.height(12.dp))
                        Text(
                            text = "Audio-Only Mode",
                            color = colors.brandMain,
                            style = MaterialTheme.typography.labelMedium,
                            fontWeight = FontWeight.Bold
                        )
                    }
                    if (subtitleCues.isNotEmpty() && showLyrics) {
                        LyricsSyncBox(
                            cues = subtitleCues,
                            currentTimeSec = FormatUtils.parseClockToSec(playerState.positionText),
                            onSeekSec = { targetSec ->
                                val dur = totalDurationSec()
                                if (dur > 0.0) {
                                    playerState.seekTo(((targetSec / dur) * 1000.0).toFloat().coerceIn(0f, 1000f))
                                }
                            },
                            modifier = Modifier.weight(1.2f).height(290.dp)
                        )
                    }
                }
            }

            if (playerState.isLoading && playerState.error == null) {
                Surface(
                    shape = RoundedCornerShape(14.dp),
                    color = Color.Black.copy(alpha = 0.65f)
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        CircularProgressIndicator(
                            modifier = Modifier.size(18.dp),
                            strokeWidth = 2.dp,
                            color = colors.brandMain
                        )
                        Spacer(Modifier.width(10.dp))
                        Text("Buffering stream...", color = Color.White, style = MaterialTheme.typography.labelMedium)
                    }
                }
            }

            if (playerState.error != null) {
                Surface(
                    shape = RoundedCornerShape(12.dp),
                    color = Color.Black.copy(alpha = 0.85f),
                    modifier = Modifier.padding(16.dp)
                ) {
                    Column(
                        modifier = Modifier.padding(16.dp),
                        horizontalAlignment = Alignment.CenterHorizontally
                    ) {
                        Text(
                            text = "Playback issue: ${playerState.error}",
                            color = colors.danger,
                            style = MaterialTheme.typography.bodyMedium
                        )
                        Spacer(Modifier.height(8.dp))
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            TextButton(onClick = {
                                playerState.openUri(session.mediaUrl, InitialPlayerState.PLAY)
                            }) {
                                Text("Retry", color = colors.brandMain)
                            }
                            if (session.isLocalFile) {
                                TextButton(onClick = {
                                    val f = File(session.mediaUrl.removePrefix("file://"))
                                    if (f.exists() && Desktop.isDesktopSupported()) {
                                        runCatching { Desktop.getDesktop().open(f) }
                                    }
                                }) {
                                    Text("Open Externally", color = Color.White)
                                }
                            }
                        }
                    }
                }
            }
        }

        // Transport Controls Strip
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .background(colors.bgElevated)
                .padding(horizontal = 16.dp, vertical = 8.dp)
        ) {
            Slider(
                value = playerState.sliderPos.coerceIn(0f, 1000f),
                onValueChange = {
                    playerState.userDragging = true
                    playerState.sliderPos = it
                },
                onValueChangeFinished = {
                    playerState.seekTo(playerState.sliderPos)
                    playerState.userDragging = false
                },
                valueRange = 0f..1000f,
                colors = SliderDefaults.colors(
                    thumbColor = colors.brandMain,
                    activeTrackColor = colors.brandMain,
                    inactiveTrackColor = colors.border
                ),
                modifier = Modifier.fillMaxWidth().height(26.dp)
            )
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically
            ) {
                if (hasQueuePrevNext) {
                    IconButton(onClick = onSkipPrevious) {
                        Icon(Icons.Rounded.SkipPrevious, contentDescription = "Previous", tint = colors.textPrimary)
                    }
                }
                IconButton(onClick = { seekRelativeSeconds(-10.0) }) {
                    Icon(Icons.Rounded.Replay10, contentDescription = "Back 10s", tint = colors.textSecondary, modifier = Modifier.size(21.dp))
                }
                IconButton(onClick = {
                    if (playerState.isPlaying) playerState.pause() else playerState.play()
                }) {
                    Icon(
                        imageVector = if (playerState.isPlaying) Icons.Rounded.Pause else Icons.Rounded.PlayArrow,
                        contentDescription = if (playerState.isPlaying) "Pause" else "Play",
                        tint = colors.brandMain,
                        modifier = Modifier.size(32.dp)
                    )
                }
                IconButton(onClick = { seekRelativeSeconds(10.0) }) {
                    Icon(Icons.Rounded.Forward10, contentDescription = "Forward 10s", tint = colors.textSecondary, modifier = Modifier.size(21.dp))
                }
                if (hasQueuePrevNext) {
                    IconButton(onClick = onSkipNext) {
                        Icon(Icons.Rounded.SkipNext, contentDescription = "Next", tint = colors.textPrimary)
                    }
                }
                Text(
                    text = "${playerState.positionText} / ${playerState.durationText}",
                    style = MaterialTheme.typography.labelMedium,
                    color = colors.textSecondary
                )
                Spacer(Modifier.weight(1f))

                IconButton(onClick = { playerState.loop = !playerState.loop }) {
                    Icon(
                        imageVector = if (playerState.loop) Icons.Rounded.RepeatOne else Icons.Rounded.Repeat,
                        contentDescription = "Loop",
                        tint = if (playerState.loop) colors.brandMain else colors.textSecondary,
                        modifier = Modifier.size(20.dp)
                    )
                }

                IconButton(onClick = {
                    playerState.volume = if (playerState.volume > 0f) 0f else 1f
                }) {
                    Icon(
                        imageVector = if (playerState.volume > 0f) Icons.AutoMirrored.Rounded.VolumeUp else Icons.AutoMirrored.Rounded.VolumeOff,
                        contentDescription = "Mute",
                        tint = colors.textPrimary,
                        modifier = Modifier.size(20.dp)
                    )
                }
                Slider(
                    value = playerState.volume,
                    onValueChange = { playerState.volume = it },
                    valueRange = 0f..1f,
                    colors = SliderDefaults.colors(thumbColor = colors.brandMain, activeTrackColor = colors.brandMain),
                    modifier = Modifier.width(80.dp)
                )

                // Sleep timer
                Box {
                    IconButton(onClick = { sleepMenuOpen = true }) {
                        Icon(
                            Icons.Rounded.Bedtime,
                            contentDescription = "Sleep Timer",
                            tint = if (sleepTimerMinutesLeft > 0) colors.brandMain else colors.textSecondary,
                            modifier = Modifier.size(20.dp)
                        )
                    }
                    DropdownMenu(expanded = sleepMenuOpen, onDismissRequest = { sleepMenuOpen = false }) {
                        listOf(0 to "Off", 15 to "15 minutes", 30 to "30 minutes", 45 to "45 minutes", 60 to "60 minutes").forEach { (mins, label) ->
                            DropdownMenuItem(
                                text = { Text(label) },
                                onClick = {
                                    onSetSleepTimer(mins)
                                    sleepMenuOpen = false
                                }
                            )
                        }
                    }
                }

                // Speed selector
                Box {
                    TextButton(onClick = { speedMenuOpen = true }) {
                        Icon(Icons.Rounded.Speed, contentDescription = null, tint = colors.textPrimary, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(4.dp))
                        Text("${playerState.playbackSpeed}x", color = colors.textPrimary, fontSize = 12.sp)
                    }
                    DropdownMenu(expanded = speedMenuOpen, onDismissRequest = { speedMenuOpen = false }) {
                        listOf(0.5f, 0.75f, 1.0f, 1.25f, 1.5f, 2.0f).forEach { sp ->
                            DropdownMenuItem(
                                text = { Text("${sp}x") },
                                onClick = {
                                    playerState.playbackSpeed = sp
                                    speedMenuOpen = false
                                }
                            )
                        }
                    }
                }

                if (playerState.availableSubtitleTracks.isNotEmpty() || session.subtitlePath.isNotBlank()) {
                    IconButton(onClick = {
                        showLyrics = !showLyrics
                        if (playerState.subtitlesEnabled) {
                            playerState.disableSubtitles()
                        } else {
                            val track = playerState.availableSubtitleTracks.firstOrNull()
                                ?: session.subtitlePath.takeIf { it.isNotBlank() }?.let {
                                    SubtitleTrack("Subtitles", "default", File(it).toURI().toString())
                                }
                            track?.let { playerState.selectSubtitleTrack(it) }
                        }
                    }) {
                        Icon(
                            imageVector = Icons.Rounded.Subtitles,
                            contentDescription = "Toggle Captions",
                            tint = if (playerState.subtitlesEnabled || showLyrics) colors.brandMain else colors.textSecondary
                        )
                    }
                }

                IconButton(onClick = { playerState.toggleFullscreen() }) {
                    Icon(
                        imageVector = if (playerState.isFullscreen) Icons.Rounded.FullscreenExit else Icons.Rounded.Fullscreen,
                        contentDescription = "Fullscreen",
                        tint = colors.textPrimary
                    )
                }
            }
        }

        if (!playerState.isFullscreen) {
            LazyColumn(
                modifier = Modifier.weight(1f).fillMaxWidth().padding(horizontal = 20.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                item {
                    Spacer(Modifier.height(10.dp))
                    Text(
                        text = session.title,
                        style = MaterialTheme.typography.titleLarge,
                        color = colors.textPrimary
                    )
                    val metaLine = buildList {
                        if (session.author.isNotBlank()) add(session.author)
                        val views = FormatUtils.formatViews(session.viewCount)
                        if (views.isNotBlank()) add(views)
                    }.joinToString(" • ")
                    if (metaLine.isNotBlank() || session.description.isNotBlank()) {
                        Spacer(Modifier.height(4.dp))
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(
                                text = metaLine,
                                style = MaterialTheme.typography.bodyMedium,
                                color = colors.textSecondary,
                                modifier = Modifier.weight(1f)
                            )
                            if (session.description.isNotBlank()) {
                                TextButton(onClick = { showDescription = !showDescription }) {
                                    Text(if (showDescription) "Hide info" else "More info", color = colors.brandMain, fontSize = 12.sp)
                                }
                            }
                        }
                        if (showDescription && session.description.isNotBlank()) {
                            Surface(shape = RoundedCornerShape(12.dp), color = colors.bgCard) {
                                Text(
                                    text = session.description,
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = colors.textSecondary,
                                    modifier = Modifier.fillMaxWidth().padding(12.dp)
                                )
                            }
                        }
                    }

                    Spacer(Modifier.height(10.dp))
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp)
                    ) {
                        if (!session.isLocalFile) {
                            YellowPillButton(
                                text = "Download",
                                onClick = { onDownloadCurrent(session.sourcePageUrl, session.title) },
                                modifier = Modifier.weight(1f)
                            )
                        } else {
                            YellowPillButton(
                                text = "Playing Local File",
                                onClick = {},
                                enabled = false,
                                modifier = Modifier.weight(1f)
                            )
                        }

                        Box(
                            modifier = Modifier
                                .size(48.dp)
                                .clip(CircleShape)
                                .background(if (session.isAudioOnly) colors.brandBg else colors.bgCard)
                                .border(
                                    1.dp,
                                    if (session.isAudioOnly) colors.brandMain else colors.border,
                                    CircleShape
                                )
                                .clickable(onClick = onToggleAudioOnly),
                            contentAlignment = Alignment.Center
                        ) {
                            Icon(
                                imageVector = if (session.isAudioOnly) Icons.Rounded.Videocam else Icons.Rounded.Headphones,
                                contentDescription = "Toggle Audio-Only Mode",
                                tint = if (session.isAudioOnly) colors.brandMain else colors.textPrimary
                            )
                        }
                    }

                    // Comments Card matching player/screen.png
                    if (!session.isLocalFile && session.sourcePageUrl.contains("youtube", ignoreCase = true)) {
                        Spacer(Modifier.height(12.dp))
                        Surface(
                            shape = RoundedCornerShape(14.dp),
                            color = colors.bgCard,
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            Column(modifier = Modifier.padding(14.dp)) {
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                    verticalAlignment = Alignment.CenterVertically
                                ) {
                                    Row(verticalAlignment = Alignment.CenterVertically) {
                                        Icon(Icons.AutoMirrored.Rounded.Comment, contentDescription = null, tint = colors.textSecondary, modifier = Modifier.size(18.dp))
                                        Spacer(Modifier.width(8.dp))
                                        Text("Comments", style = MaterialTheme.typography.titleMedium, color = colors.textPrimary)
                                    }
                                    if (comments == null && !loadingComments) {
                                        TextButton(onClick = {
                                            loadingComments = true
                                            commentsError = null
                                            scope.launch {
                                                ytDlpService.fetchComments(session.sourcePageUrl, cookiesPath)
                                                    .onSuccess { comments = it; loadingComments = false }
                                                    .onFailure { commentsError = it.message ?: "Unavailable"; loadingComments = false }
                                            }
                                        }) {
                                            Text("Load Comments", color = colors.brandMain)
                                        }
                                    }
                                }
                                if (loadingComments) {
                                    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(top = 6.dp)) {
                                        CircularProgressIndicator(modifier = Modifier.size(16.dp), strokeWidth = 2.dp, color = colors.brandMain)
                                        Spacer(Modifier.width(8.dp))
                                        Text("Fetching top comments...", color = colors.textSecondary, style = MaterialTheme.typography.labelMedium)
                                    }
                                } else if (commentsError != null) {
                                    Text(commentsError ?: "", color = colors.danger, style = MaterialTheme.typography.labelSmall)
                                } else if (comments != null) {
                                    if (comments.isNullOrEmpty()) {
                                        Text("No comments available.", color = colors.textSecondary, style = MaterialTheme.typography.bodyMedium)
                                    } else {
                                        comments!!.take(8).forEach { c ->
                                            Spacer(Modifier.height(8.dp))
                                            Text(
                                                text = "${c.author}  ${c.timeText}".trim(),
                                                style = MaterialTheme.typography.labelSmall,
                                                color = colors.brandText,
                                                fontWeight = FontWeight.SemiBold
                                            )
                                            Text(
                                                text = c.text,
                                                style = MaterialTheme.typography.bodyMedium,
                                                color = colors.textPrimary,
                                                maxLines = 3,
                                                overflow = TextOverflow.Ellipsis
                                            )
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if (session.queue.isNotEmpty() || session.localQueue.isNotEmpty()) {
                        Spacer(Modifier.height(12.dp))
                        Text(
                            text = "Up Next (${if (session.isLocalFile) session.localQueue.size else session.queue.size})",
                            style = MaterialTheme.typography.titleMedium,
                            color = colors.textPrimary
                        )
                    }
                }

                if (session.isLocalFile) {
                    itemsIndexed(session.localQueue, key = { idx, it -> "loc_${idx}_${it.id}" }) { _, t ->
                        val active = File(t.filePath).toURI().toString() == session.mediaUrl
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(12.dp))
                                .background(if (active) colors.brandBg.copy(alpha = 0.45f) else colors.bgCard)
                                .clickable { onSelectLocalQueueItem(t) }
                                .padding(10.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            VinylAudioThumbnail(t.thumbnailUrl, t.title, size = 48.dp)
                            Spacer(Modifier.width(12.dp))
                            Column(modifier = Modifier.weight(1f)) {
                                Text(t.title, style = MaterialTheme.typography.titleMedium, color = colors.textPrimary, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                Text("${t.formatLabel} • ${FormatUtils.formatDuration(t.durationSec)}", style = MaterialTheme.typography.labelSmall, color = colors.textSecondary)
                            }
                        }
                    }
                } else {
                    itemsIndexed(session.queue, key = { idx, qItem -> "q_${idx}_${qItem.id}" }) { _, qItem ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(12.dp))
                                .background(if (qItem.url == session.sourcePageUrl) colors.brandBg.copy(alpha = 0.45f) else colors.bgCard)
                                .clickable { onSelectQueueItem(qItem) }
                                .padding(10.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            RemoteThumbnail(
                                url = qItem.thumbnailUrl,
                                contentDescription = qItem.title,
                                modifier = Modifier
                                    .width(116.dp)
                                    .aspectRatio(16f / 9f)
                                    .clip(RoundedCornerShape(8.dp))
                            )
                            Spacer(Modifier.width(12.dp))
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = qItem.title,
                                    style = MaterialTheme.typography.titleMedium,
                                    color = colors.textPrimary,
                                    maxLines = 2,
                                    overflow = TextOverflow.Ellipsis
                                )
                                Spacer(Modifier.height(4.dp))
                                val meta = buildList {
                                    if (qItem.channelName.isNotBlank()) add(qItem.channelName)
                                    if (qItem.durationSec > 0) add(FormatUtils.formatDuration(qItem.durationSec))
                                }.joinToString(" • ")
                                Text(meta, style = MaterialTheme.typography.labelMedium, color = colors.textSecondary)
                            }
                            IconButton(onClick = { onDownloadCurrent(qItem.url, qItem.title) }) {
                                Icon(Icons.Rounded.Download, contentDescription = "Download", tint = colors.textPrimary)
                            }
                        }
                    }
                }
                item { Spacer(Modifier.height(18.dp)) }
            }
        }
    }
}

@Composable
private fun LyricsSyncBox(
    cues: List<SubtitleCue>,
    currentTimeSec: Double,
    onSeekSec: (Double) -> Unit,
    modifier: Modifier = Modifier
) {
    val colors = LocalSnaptubeColors.current
    Surface(
        modifier = modifier.padding(start = 16.dp),
        shape = RoundedCornerShape(16.dp),
        color = Color(0xFF1A1A1A)
    ) {
        Column(modifier = Modifier.padding(14.dp)) {
            Text("Lyrics / Transcript", style = MaterialTheme.typography.labelMedium, color = colors.brandMain)
            Spacer(Modifier.height(8.dp))
            LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                itemsIndexed(cues, key = { idx, _ -> "cue_$idx" }) { _, cue ->
                    val active = currentTimeSec >= cue.startSec && currentTimeSec <= cue.endSec
                    Text(
                        text = cue.text,
                        color = if (active) colors.brandMain else colors.textSecondary,
                        fontWeight = if (active) FontWeight.Bold else FontWeight.Normal,
                        style = MaterialTheme.typography.bodyMedium,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(6.dp))
                            .clickable { onSeekSec(cue.startSec) }
                            .padding(vertical = 3.dp, horizontal = 4.dp)
                    )
                }
            }
        }
    }
}

@Composable
fun MiniPlayerBar(
    session: PlayerSession,
    playerState: VideoPlayerState,
    onExpand: () -> Unit,
    onSkipNext: (() -> Unit)?,
    onClose: () -> Unit,
    modifier: Modifier = Modifier
) {
    val colors = LocalSnaptubeColors.current
    Surface(
        modifier = modifier
            .fillMaxWidth()
            .clickable(onClick = onExpand),
        color = colors.bgCard,
        tonalElevation = 6.dp
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .border(1.dp, colors.border.copy(alpha = 0.5f))
                .padding(horizontal = 14.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            VinylAudioThumbnail(session.thumbnailUrl, session.title, size = 42.dp)
            Spacer(Modifier.width(12.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = session.title,
                    style = MaterialTheme.typography.titleMedium,
                    color = colors.textPrimary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Text(
                    text = "${playerState.positionText} / ${playerState.durationText}  •  ${session.author.ifBlank { "Playing" }}",
                    style = MaterialTheme.typography.labelSmall,
                    color = colors.textSecondary,
                    maxLines = 1
                )
            }
            IconButton(onClick = { if (playerState.isPlaying) playerState.pause() else playerState.play() }) {
                Icon(
                    imageVector = if (playerState.isPlaying) Icons.Rounded.Pause else Icons.Rounded.PlayArrow,
                    contentDescription = "Play/Pause",
                    tint = colors.brandMain
                )
            }
            if (onSkipNext != null) {
                IconButton(onClick = onSkipNext) {
                    Icon(Icons.Rounded.SkipNext, contentDescription = "Next", tint = colors.textPrimary)
                }
            }
            IconButton(onClick = onExpand) {
                Icon(Icons.Rounded.KeyboardArrowUp, contentDescription = "Expand Player", tint = colors.textPrimary)
            }
            IconButton(onClick = onClose) {
                Icon(Icons.Rounded.Close, contentDescription = "Stop Player", tint = colors.textSecondary)
            }
        }
    }
}
