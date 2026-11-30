package com.snaptube.desktop.ui.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.PlaylistPlay
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.GraphicEq
import androidx.compose.material.icons.rounded.Headphones
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import com.snaptube.desktop.model.MediaItem
import com.snaptube.desktop.model.SiteEntry
import com.snaptube.desktop.theme.LocalSnaptubeColors
import com.snaptube.desktop.util.FormatUtils

@Composable
fun SnaptubeBackdropCanvas(modifier: Modifier = Modifier) {
    val colors = LocalSnaptubeColors.current
    val baseBg = colors.bg
    Canvas(modifier = modifier.clipToBounds()) {
        val tileColors = listOf(
            Color(0xFF1877F2),
            Color(0xFFFF0000),
            Color(0xFF25F4EE),
            Color(0xFFE1306C),
            Color(0xFF25D366),
            Color(0xFFFFCD22)
        )
        val tileSize = 110f
        val gap = 36f
        val step = tileSize + gap
        rotate(degrees = -22f, pivot = Offset(size.width * 0.5f, size.height * 0.35f)) {
            var row = 0
            var y = -180f
            while (y < size.height + 160f) {
                var col = 0
                var x = -180f + (if (row % 2 == 1) step * 0.45f else 0f)
                while (x < size.width + 180f) {
                    val c = tileColors[(row * 3 + col) % tileColors.size]
                    drawRoundRect(
                        color = c.copy(alpha = if (colors.isDark) 0.13f else 0.08f),
                        topLeft = Offset(x, y),
                        size = Size(tileSize, tileSize),
                        cornerRadius = CornerRadius(24f, 24f)
                    )
                    // Subtle inner glyph accent
                    drawCircle(
                        color = Color.White.copy(alpha = if (colors.isDark) 0.08f else 0.25f),
                        radius = tileSize * 0.22f,
                        center = Offset(x + tileSize * 0.5f, y + tileSize * 0.5f)
                    )
                    x += step
                    col++
                }
                y += step
                row++
            }
        }
        drawRect(
            brush = Brush.verticalGradient(
                colors = listOf(
                    baseBg.copy(alpha = 0.20f),
                    baseBg.copy(alpha = 0.72f),
                    baseBg
                )
            )
        )
    }
}

@Composable
fun RemoteThumbnail(
    url: String,
    contentDescription: String,
    modifier: Modifier = Modifier,
    fallbackColor: Color = LocalSnaptubeColors.current.bgCard
) {
    Box(
        modifier = modifier.background(fallbackColor),
        contentAlignment = Alignment.Center
    ) {
        Icon(
            imageVector = Icons.Rounded.PlayArrow,
            contentDescription = null,
            tint = LocalSnaptubeColors.current.textMuted.copy(alpha = 0.4f),
            modifier = Modifier.size(32.dp)
        )
        if (url.isNotBlank()) {
            AsyncImage(
                model = url,
                contentDescription = contentDescription,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize()
            )
        }
    }
}

@Composable
fun VinylAudioThumbnail(
    thumbnailUrl: String,
    title: String,
    size: Dp = 64.dp
) {
    val colors = LocalSnaptubeColors.current
    Box(
        modifier = Modifier
            .size(size)
            .clip(RoundedCornerShape(10.dp))
            .background(Color(0xFF1E1E1E)),
        contentAlignment = Alignment.Center
    ) {
        Canvas(modifier = Modifier.fillMaxSize().padding(4.dp)) {
            val r = this.size.minDimension / 2f
            drawCircle(color = Color(0xFF0E0E0E), radius = r)
            drawCircle(color = Color(0xFF2B2B2B), radius = r * 0.85f, style = androidx.compose.ui.graphics.drawscope.Stroke(width = 1.5f))
            drawCircle(color = Color(0xFF2B2B2B), radius = r * 0.68f, style = androidx.compose.ui.graphics.drawscope.Stroke(width = 1.5f))
        }
        Box(
            modifier = Modifier
                .size(size * 0.52f)
                .clip(CircleShape)
                .background(colors.brandMain.copy(alpha = 0.2f)),
            contentAlignment = Alignment.Center
        ) {
            if (thumbnailUrl.isNotBlank()) {
                AsyncImage(
                    model = thumbnailUrl,
                    contentDescription = title,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize()
                )
            } else {
                Icon(
                    imageVector = Icons.Rounded.MusicNote,
                    contentDescription = null,
                    tint = colors.brandMain,
                    modifier = Modifier.size(18.dp)
                )
            }
        }
    }
}

@Composable
fun VideoFeedCard(
    item: MediaItem,
    onPlayClick: () -> Unit,
    onDownloadClick: () -> Unit,
    onChannelClick: (() -> Unit)? = null,
    onAudioClick: (() -> Unit)? = null,
    modifier: Modifier = Modifier
) {
    val colors = LocalSnaptubeColors.current
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(14.dp))
            .background(colors.bgCard)
            .border(1.dp, colors.border.copy(alpha = 0.45f), RoundedCornerShape(14.dp))
            .clickable(onClick = onPlayClick)
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(16f / 9f)
                .clip(RoundedCornerShape(topStart = 14.dp, topEnd = 14.dp))
        ) {
            RemoteThumbnail(
                url = item.thumbnailUrl,
                contentDescription = item.title,
                modifier = Modifier.fillMaxSize()
            )
            if (item.isLive) {
                Box(
                    modifier = Modifier
                        .align(Alignment.BottomEnd)
                        .padding(8.dp)
                        .clip(RoundedCornerShape(6.dp))
                        .background(colors.danger)
                        .padding(horizontal = 7.dp, vertical = 2.dp)
                ) {
                    Text("LIVE", color = Color.White, fontSize = 11.sp, fontWeight = FontWeight.Bold)
                }
            } else if (item.durationSec > 0) {
                Box(
                    modifier = Modifier
                        .align(Alignment.BottomEnd)
                        .padding(8.dp)
                        .clip(RoundedCornerShape(6.dp))
                        .background(Color.Black.copy(alpha = 0.78f))
                        .padding(horizontal = 7.dp, vertical = 2.dp)
                ) {
                    Text(
                        text = FormatUtils.formatDuration(item.durationSec),
                        color = Color.White,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.Medium
                    )
                }
            }
        }

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 12.dp, vertical = 10.dp),
            verticalAlignment = Alignment.Top
        ) {
            val initial = item.channelName.trim().firstOrNull()?.uppercaseChar()?.toString() ?: "S"
            Box(
                modifier = Modifier
                    .size(36.dp)
                    .clip(CircleShape)
                    .background(colors.brandBg)
                    .border(1.dp, colors.brandMain.copy(alpha = 0.45f), CircleShape)
                    .then(if (onChannelClick != null && item.channelUrl.isNotBlank()) Modifier.clickable(onClick = onChannelClick) else Modifier),
                contentAlignment = Alignment.Center
            ) {
                Text(
                    text = initial,
                    color = colors.brandMain,
                    fontWeight = FontWeight.Bold,
                    fontSize = 14.sp
                )
            }
            Spacer(Modifier.width(10.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = item.title,
                    style = MaterialTheme.typography.titleMedium,
                    color = colors.textPrimary,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    lineHeight = 19.sp
                )
                Spacer(Modifier.height(4.dp))
                val meta = buildList {
                    if (item.channelName.isNotBlank()) add(item.channelName)
                    val views = FormatUtils.formatViews(item.viewCount)
                    if (views.isNotBlank()) add(views)
                }.joinToString(" • ")
                if (meta.isNotBlank()) {
                    Text(
                        text = meta,
                        style = MaterialTheme.typography.bodyMedium,
                        color = if (onChannelClick != null && item.channelUrl.isNotBlank()) colors.brandText else colors.textSecondary,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = if (onChannelClick != null && item.channelUrl.isNotBlank()) {
                            Modifier.clickable(onClick = onChannelClick)
                        } else {
                            Modifier
                        }
                    )
                }
            }
            if (onAudioClick != null) {
                IconButton(
                    onClick = onAudioClick,
                    modifier = Modifier.size(34.dp)
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Headphones,
                        contentDescription = "Listen as audio",
                        tint = colors.textSecondary,
                        modifier = Modifier.size(19.dp)
                    )
                }
            }
            IconButton(
                onClick = onDownloadClick,
                modifier = Modifier.size(36.dp)
            ) {
                Icon(
                    imageVector = Icons.Rounded.Download,
                    contentDescription = "Download",
                    tint = colors.textPrimary
                )
            }
        }
    }
}

@Composable
fun MusicTrackCard(
    item: MediaItem,
    onPlayClick: () -> Unit,
    onDownloadClick: () -> Unit,
    modifier: Modifier = Modifier
) {
    val colors = LocalSnaptubeColors.current
    Column(
        modifier = modifier
            .width(196.dp)
            .clip(RoundedCornerShape(14.dp))
            .background(colors.bgCard)
            .border(1.dp, colors.border.copy(alpha = 0.4f), RoundedCornerShape(14.dp))
            .clickable(onClick = onPlayClick)
            .padding(10.dp)
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(1f)
                .clip(RoundedCornerShape(10.dp))
        ) {
            RemoteThumbnail(
                url = item.thumbnailUrl,
                contentDescription = item.title,
                modifier = Modifier.fillMaxSize()
            )
            Box(
                modifier = Modifier
                    .align(Alignment.TopStart)
                    .padding(6.dp)
                    .size(24.dp)
                    .clip(CircleShape)
                    .background(Color.Black.copy(alpha = 0.55f)),
                contentAlignment = Alignment.Center
            ) {
                Icon(
                    imageVector = Icons.Rounded.GraphicEq,
                    contentDescription = null,
                    tint = colors.brandMain,
                    modifier = Modifier.size(14.dp)
                )
            }
            Box(
                modifier = Modifier
                    .align(Alignment.BottomEnd)
                    .padding(6.dp)
                    .clip(RoundedCornerShape(6.dp))
                    .background(Color.Black.copy(alpha = 0.65f))
                    .padding(horizontal = 5.dp, vertical = 2.dp)
            ) {
                Icon(
                    imageVector = Icons.AutoMirrored.Rounded.PlaylistPlay,
                    contentDescription = null,
                    tint = Color.White,
                    modifier = Modifier.size(16.dp)
                )
            }
        }
        Spacer(Modifier.height(8.dp))
        Text(
            text = item.title,
            style = MaterialTheme.typography.titleMedium,
            color = colors.textPrimary,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            lineHeight = 18.sp
        )
        Spacer(Modifier.height(4.dp))
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(
                text = item.channelName.ifBlank { FormatUtils.formatDuration(item.durationSec) },
                style = MaterialTheme.typography.labelMedium,
                color = colors.textSecondary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f)
            )
            IconButton(
                onClick = onDownloadClick,
                modifier = Modifier.size(30.dp)
            ) {
                Icon(
                    imageVector = Icons.Rounded.Download,
                    contentDescription = "Download Music",
                    tint = colors.textPrimary,
                    modifier = Modifier.size(20.dp)
                )
            }
        }
    }
}

@Composable
fun PlatformGuideCard(
    site: SiteEntry,
    onOpenClick: () -> Unit,
    modifier: Modifier = Modifier
) {
    val colors = LocalSnaptubeColors.current
    val accent = Color(site.accentHex)
    Box(
        modifier = modifier
            .clip(RoundedCornerShape(16.dp))
            .background(colors.bgCard)
            .border(1.dp, colors.border.copy(alpha = 0.65f), RoundedCornerShape(16.dp))
            .clickable(onClick = onOpenClick)
            .height(144.dp)
    ) {
        // Tilted decorative platform emblem on bottom-right matching MoreFragment
        Canvas(modifier = Modifier.fillMaxSize()) {
            rotate(degrees = -16f, pivot = Offset(size.width * 0.85f, size.height * 0.8f)) {
                drawRoundRect(
                    color = accent.copy(alpha = 0.20f),
                    topLeft = Offset(size.width - 102f, size.height - 96f),
                    size = Size(88f, 88f),
                    cornerRadius = CornerRadius(24f, 24f)
                )
                drawRoundRect(
                    color = accent.copy(alpha = 0.65f),
                    topLeft = Offset(size.width - 102f, size.height - 96f),
                    size = Size(88f, 88f),
                    cornerRadius = CornerRadius(24f, 24f),
                    style = androidx.compose.ui.graphics.drawscope.Stroke(width = 5f)
                )
            }
        }

        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(16.dp),
            verticalArrangement = Arrangement.SpaceBetween
        ) {
            Column {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(
                        imageVector = Icons.Rounded.Download,
                        contentDescription = null,
                        tint = colors.textSecondary,
                        modifier = Modifier.size(18.dp)
                    )
                    Spacer(Modifier.width(8.dp))
                    Text(
                        text = site.title,
                        style = MaterialTheme.typography.titleMedium,
                        color = colors.textPrimary,
                        fontWeight = FontWeight.Bold
                    )
                }
                Spacer(Modifier.height(4.dp))
                Text(
                    text = site.description,
                    style = MaterialTheme.typography.labelMedium,
                    color = colors.textSecondary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(end = 68.dp)
                )
            }

            Button(
                onClick = onOpenClick,
                colors = ButtonDefaults.buttonColors(
                    containerColor = colors.brandMain,
                    contentColor = colors.onBrand
                ),
                shape = RoundedCornerShape(22.dp),
                contentPadding = PaddingValues(horizontal = 18.dp, vertical = 8.dp),
                modifier = Modifier.height(36.dp)
            ) {
                Text(
                    text = "How to start",
                    fontWeight = FontWeight.Bold,
                    fontSize = 13.sp
                )
            }
        }
    }
}

@Composable
fun SnaptubeCheckCircle(selected: Boolean) {
    val colors = LocalSnaptubeColors.current
    Box(
        modifier = Modifier
            .size(22.dp)
            .clip(CircleShape)
            .background(if (selected) colors.brandMain else Color.Transparent)
            .border(
                width = if (selected) 0.dp else 1.5.dp,
                color = if (selected) colors.brandMain else colors.textMuted,
                shape = CircleShape
            ),
        contentAlignment = Alignment.Center
    ) {
        if (selected) {
            Icon(
                imageVector = Icons.Rounded.Check,
                contentDescription = null,
                tint = colors.onBrand,
                modifier = Modifier.size(14.dp)
            )
        }
    }
}

@Composable
fun YellowPillButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true
) {
    val colors = LocalSnaptubeColors.current
    Button(
        onClick = onClick,
        enabled = enabled,
        colors = ButtonDefaults.buttonColors(
            containerColor = colors.brandMain,
            contentColor = colors.onBrand,
            disabledContainerColor = colors.brandMain.copy(alpha = 0.35f),
            disabledContentColor = colors.onBrand.copy(alpha = 0.5f)
        ),
        shape = RoundedCornerShape(26.dp),
        modifier = modifier.height(48.dp)
    ) {
        Text(
            text = text,
            fontWeight = FontWeight.Bold,
            fontSize = 15.sp
        )
    }
}
