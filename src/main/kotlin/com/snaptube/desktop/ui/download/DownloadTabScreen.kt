package com.snaptube.desktop.ui.download

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.BookmarkAdd
import androidx.compose.material.icons.rounded.Clear
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.History
import androidx.compose.material.icons.rounded.LocalFireDepartment
import androidx.compose.material.icons.rounded.OpenInBrowser
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Radar
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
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
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.snaptube.desktop.data.SiteCatalog
import com.snaptube.desktop.engine.YtDlpService
import com.snaptube.desktop.model.BookmarkEntry
import com.snaptube.desktop.model.DownloadSubTab
import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.model.MediaItem
import com.snaptube.desktop.model.MusicShelf
import com.snaptube.desktop.model.SearchDurationFilter
import com.snaptube.desktop.model.SearchFilter
import com.snaptube.desktop.model.SearchSortOrder
import com.snaptube.desktop.model.SiteEntry
import com.snaptube.desktop.model.SniffedMediaLink
import com.snaptube.desktop.model.SubscriptionEntry
import com.snaptube.desktop.model.WebHistoryEntry
import com.snaptube.desktop.theme.LocalSnaptubeColors
import com.snaptube.desktop.ui.components.MusicTrackCard
import com.snaptube.desktop.ui.components.PlatformGuideCard
import com.snaptube.desktop.ui.components.SnaptubeBackdropCanvas
import com.snaptube.desktop.ui.components.VideoFeedCard
import com.snaptube.desktop.ui.components.YellowPillButton
import com.snaptube.desktop.util.ClipboardHelper
import com.snaptube.desktop.util.FormatUtils
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.awt.Desktop
import java.net.URI

private data class ChannelTarget(val name: String, val url: String)

@Composable
fun DownloadTabScreen(
    activeSubTab: DownloadSubTab,
    onSubTabSelected: (DownloadSubTab) -> Unit,
    ytDlpService: YtDlpService,
    searchHistory: List<String>,
    subscriptions: List<SubscriptionEntry>,
    bookmarks: List<BookmarkEntry>,
    webHistory: List<WebHistoryEntry>,
    onRecordSearch: (String) -> Unit,
    onClearSearchHistory: () -> Unit,
    onAddSubscription: (String, String) -> Unit,
    onRemoveSubscription: (String) -> Unit,
    onAddBookmark: (String, String, String) -> Unit,
    onRecordWebVisit: (String, String) -> Unit,
    onClearWebHistory: () -> Unit,
    onRequestDownload: (url: String, titleHint: String) -> Unit,
    onRequestBatchPlaylist: (ExtractedMediaInfo) -> Unit,
    onPlayMedia: (item: MediaItem, queue: List<MediaItem>, audioOnly: Boolean) -> Unit,
    onPlayDirectStream: (url: String, title: String, audioOnly: Boolean) -> Unit,
    modifier: Modifier = Modifier
) {
    val colors = LocalSnaptubeColors.current
    var activeChannel by remember { mutableStateOf<ChannelTarget?>(null) }

    Column(modifier = modifier.fillMaxSize().background(colors.bg)) {
        // Top Sub-tabs: Search | YouTube | Music | More | Sub
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(colors.bg.copy(alpha = 0.96f))
                .padding(top = 10.dp, bottom = 4.dp),
            horizontalArrangement = Arrangement.Center,
            verticalAlignment = Alignment.CenterVertically
        ) {
            DownloadSubTab.entries.forEach { tab ->
                val selected = tab == activeSubTab
                Column(
                    modifier = Modifier
                        .clip(RoundedCornerShape(10.dp))
                        .clickable { onSubTabSelected(tab) }
                        .padding(horizontal = 18.dp, vertical = 8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally
                ) {
                    Text(
                        text = tab.label,
                        color = if (selected) colors.textPrimary else colors.textSecondary,
                        fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                        fontSize = 15.sp
                    )
                    Spacer(Modifier.height(5.dp))
                    Box(
                        modifier = Modifier
                            .width(28.dp)
                            .height(3.dp)
                            .clip(RoundedCornerShape(2.dp))
                            .background(if (selected) colors.brandMain else colors.bg.copy(alpha = 0f))
                    )
                }
            }
        }

        Box(modifier = Modifier.weight(1f).fillMaxWidth()) {
            when (activeSubTab) {
                DownloadSubTab.SEARCH -> SearchSubTabContent(
                    ytDlpService = ytDlpService,
                    searchHistory = searchHistory,
                    onRecordSearch = onRecordSearch,
                    onClearSearchHistory = onClearSearchHistory,
                    onRequestDownload = onRequestDownload,
                    onPlayMedia = { item, queue, audio -> onPlayMedia(item, queue, audio) },
                    onOpenChannel = { name, url -> activeChannel = ChannelTarget(name, url) },
                    onNavigateToMore = { onSubTabSelected(DownloadSubTab.MORE) }
                )

                DownloadSubTab.YOUTUBE -> YouTubeSubTabContent(
                    ytDlpService = ytDlpService,
                    onRequestDownload = onRequestDownload,
                    onPlayMedia = { item, queue, audio -> onPlayMedia(item, queue, audio) },
                    onOpenChannel = { name, url -> activeChannel = ChannelTarget(name, url) }
                )

                DownloadSubTab.MUSIC -> MusicSubTabContent(
                    ytDlpService = ytDlpService,
                    onRequestDownload = onRequestDownload,
                    onRequestBatchShelf = { shelf ->
                        val info = ExtractedMediaInfo(
                            url = shelf.items.firstOrNull()?.url.orEmpty(),
                            title = shelf.title,
                            channelName = "Music Playlist",
                            thumbnailUrl = shelf.items.firstOrNull()?.thumbnailUrl.orEmpty(),
                            isPlaylist = true,
                            playlistEntries = shelf.items,
                            quickMusicFormats = listOf(
                                com.snaptube.desktop.model.FormatOption(
                                    formatId = "batch_mp3_192",
                                    title = "Classic MP3 (192K)",
                                    subtitle = "MP3 • FFmpeg transcode with ID3 tags",
                                    group = com.snaptube.desktop.model.MediaKind.AUDIO,
                                    container = "mp3",
                                    abrKbps = 192,
                                    isClassicMp3 = true,
                                    isQuickOption = true,
                                    ytDlpSelector = "bestaudio/best"
                                ),
                                com.snaptube.desktop.model.FormatOption(
                                    formatId = "batch_m4a",
                                    title = "Fast (M4A/Opus)",
                                    subtitle = "Native stream • Fast",
                                    group = com.snaptube.desktop.model.MediaKind.AUDIO,
                                    container = "m4a",
                                    abrKbps = 128,
                                    isQuickOption = true,
                                    ytDlpSelector = "bestaudio[ext=m4a]/bestaudio"
                                )
                            ),
                            quickVideoFormats = listOf(
                                com.snaptube.desktop.model.FormatOption(
                                    formatId = "batch_720p",
                                    title = "High quality (720p)",
                                    subtitle = "MP4 • HD Video + Audio",
                                    group = com.snaptube.desktop.model.MediaKind.VIDEO,
                                    container = "mp4",
                                    resolution = "720p",
                                    height = 720,
                                    isQuickOption = true,
                                    ytDlpSelector = "bestvideo[height<=720][ext=mp4]+bestaudio[ext=m4a]/best[height<=720]"
                                )
                            )
                        )
                        onRequestBatchPlaylist(info)
                    },
                    onPlayAudio = { item, queue -> onPlayMedia(item, queue, true) }
                )

                DownloadSubTab.MORE -> MoreSitesSubTabContent(
                    ytDlpService = ytDlpService,
                    bookmarks = bookmarks,
                    webHistory = webHistory,
                    onRequestDownload = onRequestDownload,
                    onAddBookmark = onAddBookmark,
                    onRecordWebVisit = onRecordWebVisit,
                    onClearWebHistory = onClearWebHistory,
                    onPlayDirectStream = onPlayDirectStream
                )

                DownloadSubTab.SUB -> SubscriptionsSubTabContent(
                    ytDlpService = ytDlpService,
                    subscriptions = subscriptions,
                    onAddSubscription = onAddSubscription,
                    onRemoveSubscription = onRemoveSubscription,
                    onRequestDownload = onRequestDownload,
                    onPlayMedia = { item, queue, audio -> onPlayMedia(item, queue, audio) }
                )
            }
        }
    }

    activeChannel?.let { channel ->
        ChannelExplorerDialog(
            channelName = channel.name,
            channelUrl = channel.url,
            isSubscribed = subscriptions.any { it.url == channel.url },
            ytDlpService = ytDlpService,
            onDismiss = { activeChannel = null },
            onSubscribe = { onAddSubscription(channel.name, channel.url) },
            onDownloadAll = {
                activeChannel = null
                onRequestDownload(channel.url, "${channel.name} Videos")
            },
            onPlayItem = { item, list ->
                activeChannel = null
                onPlayMedia(item, list, false)
            },
            onDownloadItem = { item ->
                activeChannel = null
                onRequestDownload(item.url, item.title)
            }
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SearchSubTabContent(
    ytDlpService: YtDlpService,
    searchHistory: List<String>,
    onRecordSearch: (String) -> Unit,
    onClearSearchHistory: () -> Unit,
    onRequestDownload: (String, String) -> Unit,
    onPlayMedia: (MediaItem, List<MediaItem>, Boolean) -> Unit,
    onOpenChannel: (String, String) -> Unit,
    onNavigateToMore: () -> Unit
) {
    val colors = LocalSnaptubeColors.current
    val scope = rememberCoroutineScope()
    val trendingKeywords = listOf(
        "Top Music 2026",
        "Arijit Singh",
        "New Bangla Natok",
        "Lo-Fi Chill Beats",
        "Tech Reviews",
        "Gaming Highlights"
    )

    var query by remember { mutableStateOf("") }
    var suggestions by remember { mutableStateOf<List<String>>(emptyList()) }
    var searchResults by remember { mutableStateOf<List<MediaItem>?>(null) }
    var searchFilter by remember { mutableStateOf(SearchFilter.ALL) }
    var durationFilter by remember { mutableStateOf(SearchDurationFilter.ANY) }
    var sortOrder by remember { mutableStateOf(SearchSortOrder.RELEVANCE) }
    var isSearching by remember { mutableStateOf(false) }
    var searchError by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(query) {
        if (query.isBlank() || FormatUtils.looksLikeMediaUrl(query)) {
            suggestions = emptyList()
        } else {
            delay(260)
            suggestions = ytDlpService.fetchSuggestions(query)
        }
    }

    fun submitQuery(rawInput: String, filter: SearchFilter = searchFilter) {
        val trimmed = rawInput.trim()
        if (trimmed.isEmpty()) return
        if (FormatUtils.looksLikeMediaUrl(trimmed)) {
            onRequestDownload(FormatUtils.normalizeUrl(trimmed), trimmed)
            return
        }
        onRecordSearch(trimmed)
        suggestions = emptyList()
        isSearching = true
        searchError = null
        scope.launch {
            ytDlpService.search(trimmed, filter)
                .onSuccess { list ->
                    searchResults = list
                    isSearching = false
                }
                .onFailure { err ->
                    searchError = err.message ?: "Search failed"
                    isSearching = false
                }
        }
    }

    val activeResults = searchResults
    if (activeResults == null && !isSearching && searchError == null) {
        Box(modifier = Modifier.fillMaxSize()) {
            SnaptubeBackdropCanvas(
                modifier = Modifier.fillMaxWidth().height(360.dp).align(Alignment.TopCenter)
            )
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(horizontal = 24.dp),
                horizontalAlignment = Alignment.CenterHorizontally
            ) {
                Spacer(Modifier.height(78.dp))
                Text(
                    text = "Snaptube",
                    color = colors.brandMain,
                    fontSize = 44.sp,
                    fontWeight = FontWeight.ExtraBold,
                    letterSpacing = (-1).sp
                )
                Spacer(Modifier.height(6.dp))
                Text(
                    text = "Search videos, music, or paste any supported URL",
                    color = colors.textSecondary,
                    style = MaterialTheme.typography.bodyMedium
                )
                Spacer(Modifier.height(24.dp))

                PillSearchBar(
                    value = query,
                    onValueChange = { query = it },
                    placeholder = "Search or paste YouTube / Instagram / TikTok URL",
                    onSubmit = { submitQuery(query) },
                    onPasteClick = {
                        val clip = ClipboardHelper.readText()
                        if (clip.isNotEmpty()) {
                            query = clip
                            if (FormatUtils.looksLikeMediaUrl(clip)) submitQuery(clip)
                        }
                    },
                    modifier = Modifier.widthIn(max = 660.dp).fillMaxWidth()
                )

                if (suggestions.isNotEmpty()) {
                    Spacer(Modifier.height(8.dp))
                    Surface(
                        modifier = Modifier.widthIn(max = 660.dp).fillMaxWidth(),
                        shape = RoundedCornerShape(16.dp),
                        color = colors.bgCard,
                        tonalElevation = 4.dp
                    ) {
                        Column(modifier = Modifier.padding(vertical = 6.dp)) {
                            suggestions.take(6).forEach { s ->
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clickable {
                                            query = s
                                            submitQuery(s)
                                        }
                                        .padding(horizontal = 16.dp, vertical = 10.dp),
                                    verticalAlignment = Alignment.CenterVertically
                                ) {
                                    Icon(Icons.Rounded.Search, contentDescription = null, tint = colors.textSecondary, modifier = Modifier.size(16.dp))
                                    Spacer(Modifier.width(12.dp))
                                    Text(s, color = colors.textPrimary, style = MaterialTheme.typography.bodyLarge)
                                }
                            }
                        }
                    }
                } else {
                    Spacer(Modifier.height(20.dp))
                    FlowRow(
                        modifier = Modifier.widthIn(max = 660.dp),
                        horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
                        verticalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        SiteCatalog.featuredPlatforms.filter { it.featured }.forEach { site ->
                            Surface(
                                shape = RoundedCornerShape(20.dp),
                                color = colors.bgCard,
                                modifier = Modifier
                                    .border(1.dp, colors.border.copy(alpha = 0.6f), RoundedCornerShape(20.dp))
                                    .clickable { onNavigateToMore() }
                            ) {
                                Row(
                                    modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp),
                                    verticalAlignment = Alignment.CenterVertically
                                ) {
                                    Box(
                                        modifier = Modifier
                                            .size(8.dp)
                                            .clip(CircleShape)
                                            .background(androidx.compose.ui.graphics.Color(site.accentHex))
                                    )
                                    Spacer(Modifier.width(8.dp))
                                    Text(site.title, color = colors.textPrimary, style = MaterialTheme.typography.labelMedium)
                                }
                            }
                        }
                    }

                    // Hot / Trending Search Chips (HotQueryFragment)
                    Spacer(Modifier.height(22.dp))
                    Column(modifier = Modifier.widthIn(max = 660.dp).fillMaxWidth()) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Icon(Icons.Rounded.LocalFireDepartment, contentDescription = null, tint = colors.brandMain, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(6.dp))
                            Text("Trending Searches", style = MaterialTheme.typography.labelMedium, color = colors.textSecondary)
                        }
                        Spacer(Modifier.height(8.dp))
                        FlowRow(
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalArrangement = Arrangement.spacedBy(6.dp)
                        ) {
                            trendingKeywords.forEach { kw ->
                                FilterChip(
                                    selected = false,
                                    onClick = {
                                        query = kw
                                        submitQuery(kw)
                                    },
                                    label = { Text(kw) },
                                    colors = FilterChipDefaults.filterChipColors(
                                        containerColor = colors.bgCard,
                                        labelColor = colors.textPrimary
                                    )
                                )
                            }
                        }
                    }

                    if (searchHistory.isNotEmpty()) {
                        Spacer(Modifier.height(16.dp))
                        Row(
                            modifier = Modifier.widthIn(max = 660.dp).fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Text("Recent Searches", style = MaterialTheme.typography.labelMedium, color = colors.textSecondary)
                            TextButton(onClick = onClearSearchHistory) {
                                Text("Clear", color = colors.textSecondary, fontSize = 12.sp)
                            }
                        }
                        Row(
                            modifier = Modifier.widthIn(max = 660.dp).fillMaxWidth().horizontalScroll(rememberScrollState()),
                            horizontalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            searchHistory.forEach { item ->
                                FilterChip(
                                    selected = false,
                                    onClick = {
                                        query = item
                                        submitQuery(item)
                                    },
                                    leadingIcon = {
                                        Icon(Icons.Rounded.History, contentDescription = null, modifier = Modifier.size(15.dp))
                                    },
                                    label = { Text(item, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                                    colors = FilterChipDefaults.filterChipColors(
                                        containerColor = colors.bgCard,
                                        labelColor = colors.textPrimary,
                                        iconColor = colors.textSecondary
                                    )
                                )
                            }
                        }
                    }
                }
            }
        }
    } else {
        // Search Results View with Type, Duration & Sort filters
        val filteredResults = remember(activeResults, durationFilter, sortOrder) {
            val durFiltered = activeResults.orEmpty().filter { item ->
                when (durationFilter) {
                    SearchDurationFilter.ANY -> true
                    SearchDurationFilter.SHORT -> item.durationSec in 1L..240L
                    SearchDurationFilter.MEDIUM -> item.durationSec in 241L..1200L
                    SearchDurationFilter.LONG -> item.durationSec > 1200L
                }
            }
            when (sortOrder) {
                SearchSortOrder.RELEVANCE -> durFiltered
                SearchSortOrder.VIEWS -> durFiltered.sortedByDescending { it.viewCount }
                SearchSortOrder.DURATION -> durFiltered.sortedByDescending { it.durationSec }
            }
        }

        Column(modifier = Modifier.fillMaxSize().padding(horizontal = 20.dp, vertical = 10.dp)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically
            ) {
                IconButton(onClick = {
                    searchResults = null
                    searchError = null
                }) {
                    Icon(Icons.AutoMirrored.Rounded.ArrowBack, contentDescription = "Back", tint = colors.textPrimary)
                }
                Spacer(Modifier.width(6.dp))
                PillSearchBar(
                    value = query,
                    onValueChange = { query = it },
                    placeholder = "Search or paste URL...",
                    onSubmit = { submitQuery(query) },
                    onPasteClick = {
                        val clip = ClipboardHelper.readText()
                        if (clip.isNotEmpty()) {
                            query = clip
                            submitQuery(clip)
                        }
                    },
                    modifier = Modifier.weight(1f)
                )
            }

            Spacer(Modifier.height(10.dp))
            Row(
                modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                SearchFilter.entries.forEach { f ->
                    FilterChip(
                        selected = f == searchFilter,
                        onClick = {
                            searchFilter = f
                            submitQuery(query, f)
                        },
                        label = { Text(f.label) },
                        colors = FilterChipDefaults.filterChipColors(
                            selectedContainerColor = colors.brandMain,
                            selectedLabelColor = colors.onBrand,
                            containerColor = colors.bgCard,
                            labelColor = colors.textPrimary
                        )
                    )
                }
                Spacer(Modifier.width(8.dp))
                SearchDurationFilter.entries.forEach { df ->
                    FilterChip(
                        selected = df == durationFilter,
                        onClick = { durationFilter = df },
                        label = { Text(df.label) },
                        colors = FilterChipDefaults.filterChipColors(
                            selectedContainerColor = colors.brandBg,
                            selectedLabelColor = colors.brandMain,
                            containerColor = colors.bgCard,
                            labelColor = colors.textSecondary
                        )
                    )
                }
                Spacer(Modifier.width(8.dp))
                SearchSortOrder.entries.forEach { so ->
                    FilterChip(
                        selected = so == sortOrder,
                        onClick = { sortOrder = so },
                        label = { Text(so.label) },
                        colors = FilterChipDefaults.filterChipColors(
                            selectedContainerColor = colors.brandBg,
                            selectedLabelColor = colors.brandMain,
                            containerColor = colors.bgCard,
                            labelColor = colors.textSecondary
                        )
                    )
                }
            }
            Spacer(Modifier.height(10.dp))

            when {
                isSearching -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(color = colors.brandMain)
                }

                searchError != null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        Text(searchError ?: "Search failed", color = colors.danger)
                        Spacer(Modifier.height(12.dp))
                        YellowPillButton("Retry", onClick = { submitQuery(query) })
                    }
                }

                filteredResults.isEmpty() -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        Text("No results found", style = MaterialTheme.typography.titleMedium, color = colors.textPrimary)
                        Spacer(Modifier.height(4.dp))
                        Text("Try different keywords or adjust duration filter", color = colors.textSecondary)
                    }
                }

                else -> LazyVerticalGrid(
                    columns = GridCells.Adaptive(minSize = 300.dp),
                    verticalArrangement = Arrangement.spacedBy(14.dp),
                    horizontalArrangement = Arrangement.spacedBy(14.dp),
                    contentPadding = PaddingValues(bottom = 24.dp),
                    modifier = Modifier.fillMaxSize()
                ) {
                    itemsIndexed(filteredResults, key = { idx, it -> "sr_${idx}_${it.id}" }) { _, item ->
                        VideoFeedCard(
                            item = item,
                            onPlayClick = { onPlayMedia(item, filteredResults, false) },
                            onAudioClick = { onPlayMedia(item, filteredResults, true) },
                            onChannelClick = {
                                if (item.channelUrl.isNotBlank()) {
                                    onOpenChannel(item.channelName.ifBlank { "Channel" }, item.channelUrl)
                                }
                            },
                            onDownloadClick = { onRequestDownload(item.url, item.title) }
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun PillSearchBar(
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    onSubmit: () -> Unit,
    onPasteClick: () -> Unit,
    modifier: Modifier = Modifier
) {
    val colors = LocalSnaptubeColors.current
    Row(
        modifier = modifier
            .height(54.dp)
            .clip(RoundedCornerShape(27.dp))
            .background(colors.bgInput)
            .border(1.dp, colors.border, RoundedCornerShape(27.dp))
            .padding(start = 14.dp, end = 6.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Icon(
            imageVector = Icons.Rounded.Download,
            contentDescription = null,
            tint = colors.textSecondary,
            modifier = Modifier.size(20.dp)
        )
        Spacer(Modifier.width(10.dp))
        Box(modifier = Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
            if (value.isEmpty()) {
                Text(
                    text = placeholder,
                    color = colors.textSecondary,
                    style = MaterialTheme.typography.bodyLarge,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
            BasicTextField(
                value = value,
                onValueChange = onValueChange,
                singleLine = true,
                textStyle = MaterialTheme.typography.bodyLarge.copy(color = colors.textPrimary),
                cursorBrush = SolidColor(colors.brandMain),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { onSubmit() }),
                modifier = Modifier.fillMaxWidth()
            )
        }
        if (value.isNotEmpty()) {
            IconButton(onClick = { onValueChange("") }, modifier = Modifier.size(34.dp)) {
                Icon(Icons.Rounded.Clear, contentDescription = "Clear", tint = colors.textSecondary, modifier = Modifier.size(18.dp))
            }
        } else {
            IconButton(onClick = onPasteClick, modifier = Modifier.size(34.dp)) {
                Icon(Icons.Rounded.ContentPaste, contentDescription = "Paste URL", tint = colors.textSecondary, modifier = Modifier.size(18.dp))
            }
        }
        Spacer(Modifier.width(4.dp))
        Box(
            modifier = Modifier
                .size(42.dp)
                .clip(CircleShape)
                .background(colors.brandMain)
                .clickable(onClick = onSubmit),
            contentAlignment = Alignment.Center
        ) {
            Icon(
                imageVector = Icons.Rounded.Search,
                contentDescription = "Search or Extract",
                tint = colors.onBrand,
                modifier = Modifier.size(22.dp)
            )
        }
    }
}

@Composable
private fun YouTubeSubTabContent(
    ytDlpService: YtDlpService,
    onRequestDownload: (String, String) -> Unit,
    onPlayMedia: (MediaItem, List<MediaItem>, Boolean) -> Unit,
    onOpenChannel: (String, String) -> Unit
) {
    val colors = LocalSnaptubeColors.current
    val scope = rememberCoroutineScope()
    val categories = listOf("Trending", "Shorts", "Music", "Gaming", "News", "Tech", "Bangla")
    var selectedCategory by remember { mutableStateOf("Trending") }
    var feed by remember { mutableStateOf<List<MediaItem>>(emptyList()) }
    var isLoading by remember { mutableStateOf(true) }
    var errorMsg by remember { mutableStateOf<String?>(null) }

    fun loadCategory(cat: String, force: Boolean = false) {
        isLoading = true
        errorMsg = null
        scope.launch {
            ytDlpService.fetchYouTubeFeed(cat, forceRefresh = force)
                .onSuccess {
                    feed = it
                    isLoading = false
                }
                .onFailure {
                    errorMsg = it.message ?: "Unable to load feed"
                    isLoading = false
                }
        }
    }

    LaunchedEffect(selectedCategory) {
        loadCategory(selectedCategory)
    }

    Column(modifier = Modifier.fillMaxSize().padding(horizontal = 20.dp)) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Row(
                modifier = Modifier.weight(1f).horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                categories.forEach { cat ->
                    FilterChip(
                        selected = cat == selectedCategory,
                        onClick = { selectedCategory = cat },
                        label = { Text(cat) },
                        colors = FilterChipDefaults.filterChipColors(
                            selectedContainerColor = colors.brandMain,
                            selectedLabelColor = colors.onBrand,
                            containerColor = colors.bgCard,
                            labelColor = colors.textPrimary
                        )
                    )
                }
            }
            IconButton(onClick = { loadCategory(selectedCategory, force = true) }) {
                Icon(Icons.Rounded.Refresh, contentDescription = "Refresh Feed", tint = colors.textSecondary)
            }
        }

        when {
            isLoading -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                CircularProgressIndicator(color = colors.brandMain)
            }

            errorMsg != null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    Text(errorMsg ?: "Failed to load", color = colors.danger)
                    Spacer(Modifier.height(12.dp))
                    YellowPillButton("Retry", onClick = { loadCategory(selectedCategory, force = true) })
                }
            }

            else -> LazyVerticalGrid(
                columns = GridCells.Adaptive(minSize = 310.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp),
                horizontalArrangement = Arrangement.spacedBy(16.dp),
                contentPadding = PaddingValues(top = 4.dp, bottom = 24.dp),
                modifier = Modifier.fillMaxSize()
            ) {
                itemsIndexed(feed, key = { idx, it -> "yt_${idx}_${it.id}" }) { _, item ->
                    VideoFeedCard(
                        item = item,
                        onPlayClick = { onPlayMedia(item, feed, false) },
                        onAudioClick = { onPlayMedia(item, feed, true) },
                        onChannelClick = {
                            if (item.channelUrl.isNotBlank()) {
                                onOpenChannel(item.channelName.ifBlank { "Channel" }, item.channelUrl)
                            }
                        },
                        onDownloadClick = { onRequestDownload(item.url, item.title) }
                    )
                }
            }
        }
    }
}

@Composable
private fun MusicSubTabContent(
    ytDlpService: YtDlpService,
    onRequestDownload: (String, String) -> Unit,
    onRequestBatchShelf: (MusicShelf) -> Unit,
    onPlayAudio: (MediaItem, List<MediaItem>) -> Unit
) {
    val colors = LocalSnaptubeColors.current
    val scope = rememberCoroutineScope()
    var shelves by remember { mutableStateOf<List<MusicShelf>>(emptyList()) }
    var isLoading by remember { mutableStateOf(true) }
    var errorMsg by remember { mutableStateOf<String?>(null) }

    fun loadMusic(force: Boolean = false) {
        isLoading = true
        errorMsg = null
        scope.launch {
            ytDlpService.fetchMusicShelves(forceRefresh = force)
                .onSuccess {
                    shelves = it
                    isLoading = false
                }
                .onFailure {
                    errorMsg = it.message ?: "Failed to load music shelves"
                    isLoading = false
                }
        }
    }

    LaunchedEffect(Unit) { loadMusic() }

    when {
        isLoading -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            CircularProgressIndicator(color = colors.brandMain)
        }

        errorMsg != null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Text(errorMsg ?: "Error", color = colors.danger)
                Spacer(Modifier.height(12.dp))
                YellowPillButton("Retry", onClick = { loadMusic(force = true) })
            }
        }

        else -> LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(horizontal = 20.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(22.dp)
        ) {
            itemsIndexed(shelves, key = { idx, it -> "sh_${idx}_${it.title}" }) { _, shelf ->
                Column {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text(
                            text = shelf.title,
                            style = MaterialTheme.typography.titleLarge,
                            color = colors.textPrimary,
                            modifier = Modifier.weight(1f)
                        )
                        if (shelf.items.isNotEmpty()) {
                            TextButton(onClick = { onPlayAudio(shelf.items.first(), shelf.items) }) {
                                Icon(Icons.Rounded.PlayArrow, contentDescription = null, tint = colors.brandMain, modifier = Modifier.size(16.dp))
                                Spacer(Modifier.width(4.dp))
                                Text("Play All", color = colors.brandMain, fontWeight = FontWeight.SemiBold)
                            }
                            TextButton(onClick = { onRequestBatchShelf(shelf) }) {
                                Icon(Icons.Rounded.Download, contentDescription = null, tint = colors.brandMain, modifier = Modifier.size(16.dp))
                                Spacer(Modifier.width(4.dp))
                                Text("Download All", color = colors.brandMain, fontWeight = FontWeight.SemiBold)
                            }
                        }
                        IconButton(onClick = { loadMusic(force = true) }, modifier = Modifier.size(30.dp)) {
                            Icon(Icons.Rounded.Refresh, contentDescription = "Refresh", tint = colors.textSecondary, modifier = Modifier.size(18.dp))
                        }
                    }
                    Spacer(Modifier.height(10.dp))
                    LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        itemsIndexed(shelf.items, key = { idx, it -> "mu_${idx}_${it.id}" }) { _, track ->
                            MusicTrackCard(
                                item = track,
                                onPlayClick = { onPlayAudio(track, shelf.items) },
                                onDownloadClick = { onRequestDownload(track.url, track.title) }
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun MoreSitesSubTabContent(
    ytDlpService: YtDlpService,
    bookmarks: List<BookmarkEntry>,
    webHistory: List<WebHistoryEntry>,
    onRequestDownload: (String, String) -> Unit,
    onAddBookmark: (String, String, String) -> Unit,
    onRecordWebVisit: (String, String) -> Unit,
    onClearWebHistory: () -> Unit,
    onPlayDirectStream: (String, String, Boolean) -> Unit
) {
    val colors = LocalSnaptubeColors.current
    val scope = rememberCoroutineScope()
    val categories = listOf("All", "Video", "Social", "Music", "Short Video", "Live")

    var directUrl by remember { mutableStateOf("") }
    var selectedCategory by remember { mutableStateOf("All") }
    var activeSiteGuide by remember { mutableStateOf<SiteEntry?>(null) }
    var adBlockMessage by remember { mutableStateOf<String?>(null) }
    var sniffedLinks by remember { mutableStateOf<List<SniffedMediaLink>?>(null) }
    var isSniffing by remember { mutableStateOf(false) }
    var showAddSiteDialog by remember { mutableStateOf(false) }
    var showHistoryDialog by remember { mutableStateOf(false) }

    val customSites = remember(bookmarks) {
        bookmarks.map { bm ->
            SiteEntry(
                id = bm.id,
                title = bm.title,
                url = bm.url,
                domain = bm.siteName.ifBlank { "Custom" },
                category = "Saved",
                accentHex = 0xFFFFCD22L,
                description = bm.url
            )
        }
    }

    val filteredSites = remember(selectedCategory, customSites) {
        val base = if (selectedCategory == "All") {
            SiteCatalog.featuredPlatforms
        } else {
            SiteCatalog.featuredPlatforms.filter { it.category == selectedCategory }
        }
        if (selectedCategory == "All") base + customSites else base
    }

    fun triggerSniff(rawUrl: String) {
        val norm = FormatUtils.normalizeUrl(rawUrl)
        if (SiteCatalog.isAdBlockedUrl(norm)) {
            adBlockMessage = "Blocked tracker/ad domain by Snaptube shield"
            return
        }
        adBlockMessage = null
        isSniffing = true
        onRecordWebVisit(SiteCatalog.detectPlatform(norm), norm)
        scope.launch {
            ytDlpService.sniffPageMedia(norm)
                .onSuccess { links ->
                    sniffedLinks = links
                    isSniffing = false
                    if (links.isEmpty()) {
                        adBlockMessage = "No direct HTML5 streams found; try Extract & Download (yt-dlp) instead."
                    }
                }
                .onFailure { err ->
                    isSniffing = false
                    adBlockMessage = err.message ?: "Sniff failed"
                }
        }
    }

    Column(modifier = Modifier.fillMaxSize().padding(horizontal = 20.dp, vertical = 10.dp)) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            OutlinedTextField(
                value = directUrl,
                onValueChange = {
                    directUrl = it
                    adBlockMessage = if (SiteCatalog.isAdBlockedUrl(it)) {
                        "Blocked ad/tracker URL by Snaptube ad filter"
                    } else null
                },
                placeholder = { Text("Paste any webpage or video link (Instagram, Facebook, X, TikTok, Vimeo)...") },
                singleLine = true,
                leadingIcon = { Icon(Icons.Rounded.Shield, contentDescription = null, tint = colors.success) },
                trailingIcon = {
                    IconButton(onClick = {
                        val clip = ClipboardHelper.readText()
                        if (clip.isNotEmpty()) directUrl = clip
                    }) {
                        Icon(Icons.Rounded.ContentPaste, contentDescription = "Paste", tint = colors.textSecondary)
                    }
                },
                colors = OutlinedTextFieldDefaults.colors(
                    focusedBorderColor = colors.brandMain,
                    unfocusedBorderColor = colors.border,
                    focusedTextColor = colors.textPrimary,
                    unfocusedTextColor = colors.textPrimary
                ),
                shape = RoundedCornerShape(16.dp),
                modifier = Modifier.weight(1f)
            )
            OutlinedButton(
                onClick = { triggerSniff(directUrl) },
                enabled = directUrl.isNotBlank() && !isSniffing,
                shape = RoundedCornerShape(22.dp),
                modifier = Modifier.height(48.dp)
            ) {
                if (isSniffing) {
                    CircularProgressIndicator(modifier = Modifier.size(16.dp), strokeWidth = 2.dp)
                } else {
                    Icon(Icons.Rounded.Radar, contentDescription = null, modifier = Modifier.size(18.dp))
                }
                Spacer(Modifier.width(6.dp))
                Text("Sniff Page")
            }
            YellowPillButton(
                text = "Extract & Download",
                enabled = directUrl.isNotBlank(),
                onClick = {
                    val norm = FormatUtils.normalizeUrl(directUrl)
                    if (SiteCatalog.isAdBlockedUrl(norm)) {
                        adBlockMessage = "Blocked tracker domain."
                    } else {
                        onRecordWebVisit(SiteCatalog.detectPlatform(norm), norm)
                        onRequestDownload(norm, SiteCatalog.detectPlatform(norm))
                    }
                }
            )
        }

        if (adBlockMessage != null) {
            Spacer(Modifier.height(6.dp))
            Text(adBlockMessage ?: "", color = colors.danger, style = MaterialTheme.typography.labelMedium)
        }

        // Sniffed HTML5/Stream results drawer
        sniffedLinks?.takeIf { it.isNotEmpty() }?.let { links ->
            Spacer(Modifier.height(10.dp))
            Surface(
                shape = RoundedCornerShape(14.dp),
                color = colors.bgCard,
                modifier = Modifier.fillMaxWidth().border(1.dp, colors.brandMain.copy(alpha = 0.5f), RoundedCornerShape(14.dp))
            ) {
                Column(modifier = Modifier.padding(12.dp)) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text("Detected Media on Page (${links.size})", style = MaterialTheme.typography.titleMedium, color = colors.brandMain)
                        IconButton(onClick = { sniffedLinks = null }, modifier = Modifier.size(26.dp)) {
                            Icon(Icons.Rounded.Close, contentDescription = "Close", tint = colors.textSecondary, modifier = Modifier.size(16.dp))
                        }
                    }
                    links.take(5).forEach { link ->
                        Row(
                            modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Text("[${link.kind}] ${link.url}", color = colors.textPrimary, style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                            TextButton(onClick = { onPlayDirectStream(link.url, link.label, link.kind == "Audio") }) {
                                Text("Play", color = colors.brandMain)
                            }
                            TextButton(onClick = { onRequestDownload(link.url, link.label) }) {
                                Text("Download", color = colors.brandMain, fontWeight = FontWeight.Bold)
                            }
                        }
                    }
                }
            }
        }

        Spacer(Modifier.height(10.dp))
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Row(
                modifier = Modifier.weight(1f).horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                categories.forEach { cat ->
                    FilterChip(
                        selected = cat == selectedCategory,
                        onClick = { selectedCategory = cat },
                        label = { Text(cat) },
                        colors = FilterChipDefaults.filterChipColors(
                            selectedContainerColor = colors.brandMain,
                            selectedLabelColor = colors.onBrand,
                            containerColor = colors.bgCard,
                            labelColor = colors.textPrimary
                        )
                    )
                }
            }
            TextButton(onClick = { showAddSiteDialog = true }) {
                Icon(Icons.Rounded.Add, contentDescription = null, tint = colors.brandMain, modifier = Modifier.size(16.dp))
                Spacer(Modifier.width(4.dp))
                Text("Add Site", color = colors.brandMain)
            }
            IconButton(onClick = { showHistoryDialog = true }) {
                Icon(Icons.Rounded.History, contentDescription = "Web History", tint = colors.textSecondary)
            }
        }

        Spacer(Modifier.height(8.dp))
        LazyVerticalGrid(
            columns = GridCells.Adaptive(minSize = 310.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
            horizontalArrangement = Arrangement.spacedBy(14.dp),
            contentPadding = PaddingValues(bottom = 24.dp),
            modifier = Modifier.fillMaxSize()
        ) {
            itemsIndexed(filteredSites, key = { idx, it -> "si_${idx}_${it.id}" }) { _, site ->
                PlatformGuideCard(
                    site = site,
                    onOpenClick = { activeSiteGuide = site }
                )
            }
        }
    }

    activeSiteGuide?.let { site ->
        SiteActionDialog(
            site = site,
            onDismiss = { activeSiteGuide = null },
            onOpenInBrowser = {
                onRecordWebVisit(site.title, site.url)
                runCatching {
                    if (Desktop.isDesktopSupported()) {
                        Desktop.getDesktop().browse(URI(site.url))
                    }
                }
            },
            onBookmark = { onAddBookmark(site.title, site.url, site.title) },
            onSniffUrl = { url ->
                activeSiteGuide = null
                directUrl = url
                triggerSniff(url)
            },
            onExtractUrl = { url ->
                activeSiteGuide = null
                val norm = FormatUtils.normalizeUrl(url)
                onRecordWebVisit(site.title, norm)
                onRequestDownload(norm, site.title)
            }
        )
    }

    if (showAddSiteDialog) {
        var titleInput by remember { mutableStateOf("") }
        var urlInput by remember { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = { showAddSiteDialog = false },
            title = { Text("Add Custom Site") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    OutlinedTextField(
                        value = titleInput,
                        onValueChange = { titleInput = it },
                        label = { Text("Site Title") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth()
                    )
                    OutlinedTextField(
                        value = urlInput,
                        onValueChange = { urlInput = it },
                        label = { Text("Site URL (https://...)") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth()
                    )
                }
            },
            confirmButton = {
                TextButton(
                    enabled = urlInput.isNotBlank(),
                    onClick = {
                        val norm = FormatUtils.normalizeUrl(urlInput)
                        onAddBookmark(titleInput.ifBlank { SiteCatalog.detectPlatform(norm) }, norm, "Saved")
                        showAddSiteDialog = false
                    }
                ) {
                    Text("Save", color = colors.brandMain, fontWeight = FontWeight.Bold)
                }
            },
            dismissButton = {
                TextButton(onClick = { showAddSiteDialog = false }) {
                    Text("Cancel", color = colors.textSecondary)
                }
            }
        )
    }

    if (showHistoryDialog) {
        Dialog(onDismissRequest = { showHistoryDialog = false }) {
            Surface(
                shape = RoundedCornerShape(20.dp),
                color = colors.bgElevated,
                modifier = Modifier.width(480.dp).heightIn(max = 520.dp)
            ) {
                Column(modifier = Modifier.padding(20.dp)) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text("Site History", style = MaterialTheme.typography.titleLarge, color = colors.textPrimary)
                        if (webHistory.isNotEmpty()) {
                            TextButton(onClick = onClearWebHistory) {
                                Text("Clear All", color = colors.danger)
                            }
                        }
                    }
                    Spacer(Modifier.height(10.dp))
                    if (webHistory.isEmpty()) {
                        Text("No visited links yet.", color = colors.textSecondary, modifier = Modifier.padding(vertical = 24.dp))
                    } else {
                        LazyColumn(
                            modifier = Modifier.weight(1f, fill = false),
                            verticalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            itemsIndexed(webHistory, key = { idx, it -> "wh_${idx}_${it.id}" }) { _, h ->
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clip(RoundedCornerShape(10.dp))
                                        .background(colors.bgCard)
                                        .clickable {
                                            showHistoryDialog = false
                                            directUrl = h.url
                                            onRequestDownload(h.url, h.title)
                                        }
                                        .padding(12.dp),
                                    verticalAlignment = Alignment.CenterVertically
                                ) {
                                    Column(modifier = Modifier.weight(1f)) {
                                        Text(h.title, color = colors.textPrimary, style = MaterialTheme.typography.titleMedium, maxLines = 1)
                                        Text(h.url, color = colors.textSecondary, style = MaterialTheme.typography.labelSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    }
                                    Icon(Icons.Rounded.Download, contentDescription = null, tint = colors.brandMain, modifier = Modifier.size(18.dp))
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SiteActionDialog(
    site: SiteEntry,
    onDismiss: () -> Unit,
    onOpenInBrowser: () -> Unit,
    onBookmark: () -> Unit,
    onSniffUrl: (String) -> Unit,
    onExtractUrl: (String) -> Unit
) {
    val colors = LocalSnaptubeColors.current
    var siteLink by remember(site.id) { mutableStateOf("") }

    Dialog(onDismissRequest = onDismiss) {
        Surface(
            shape = RoundedCornerShape(22.dp),
            color = colors.bgElevated,
            modifier = Modifier.width(500.dp)
        ) {
            Column(modifier = Modifier.padding(22.dp)) {
                Text("${site.title} Downloader", style = MaterialTheme.typography.titleLarge, color = colors.textPrimary)
                Spacer(Modifier.height(6.dp))
                Text(site.description, style = MaterialTheme.typography.bodyMedium, color = colors.textSecondary)
                Spacer(Modifier.height(14.dp))

                Text(
                    "1. Open ${site.title} in your browser and copy any video/reel link.\n" +
                        "2. Paste it below to extract formats directly or sniff HTML5 media streams.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.textSecondary,
                    lineHeight = 20.sp
                )
                Spacer(Modifier.height(14.dp))

                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    OutlinedButton(onClick = onOpenInBrowser, modifier = Modifier.weight(1f)) {
                        Icon(Icons.Rounded.OpenInBrowser, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(6.dp))
                        Text("Open ${site.title}")
                    }
                    OutlinedButton(onClick = onBookmark) {
                        Icon(Icons.Rounded.BookmarkAdd, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(6.dp))
                        Text("Save")
                    }
                }

                Spacer(Modifier.height(14.dp))
                OutlinedTextField(
                    value = siteLink,
                    onValueChange = { siteLink = it },
                    placeholder = { Text("Paste ${site.title} link here...") },
                    singleLine = true,
                    trailingIcon = {
                        IconButton(onClick = {
                            ClipboardHelper.readText().let { if (it.isNotEmpty()) siteLink = it }
                        }) {
                            Icon(Icons.Rounded.ContentPaste, contentDescription = "Paste")
                        }
                    },
                    modifier = Modifier.fillMaxWidth()
                )
                Spacer(Modifier.height(16.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    TextButton(onClick = onDismiss) { Text("Close", color = colors.textSecondary) }
                    OutlinedButton(
                        enabled = siteLink.isNotBlank(),
                        onClick = { onSniffUrl(siteLink) }
                    ) {
                        Text("Sniff Page")
                    }
                    YellowPillButton(
                        text = "Download",
                        enabled = siteLink.isNotBlank(),
                        onClick = { onExtractUrl(siteLink) },
                        modifier = Modifier.weight(1f)
                    )
                }
            }
        }
    }
}

@Composable
private fun ChannelExplorerDialog(
    channelName: String,
    channelUrl: String,
    isSubscribed: Boolean,
    ytDlpService: YtDlpService,
    onDismiss: () -> Unit,
    onSubscribe: () -> Unit,
    onDownloadAll: () -> Unit,
    onPlayItem: (MediaItem, List<MediaItem>) -> Unit,
    onDownloadItem: (MediaItem) -> Unit
) {
    val colors = LocalSnaptubeColors.current
    var videos by remember(channelUrl) { mutableStateOf<List<MediaItem>>(emptyList()) }
    var loading by remember(channelUrl) { mutableStateOf(true) }
    var err by remember(channelUrl) { mutableStateOf<String?>(null) }

    LaunchedEffect(channelUrl) {
        loading = true
        ytDlpService.fetchChannelOrPlaylist(channelUrl, limit = 16)
            .onSuccess { videos = it; loading = false }
            .onFailure { err = it.message ?: "Unable to load channel"; loading = false }
    }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false)
    ) {
        Surface(
            shape = RoundedCornerShape(22.dp),
            color = colors.bgElevated,
            modifier = Modifier.width(760.dp).heightIn(max = 680.dp).padding(16.dp)
        ) {
            Column(modifier = Modifier.padding(20.dp)) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(channelName, style = MaterialTheme.typography.titleLarge, color = colors.textPrimary)
                        Text(channelUrl, style = MaterialTheme.typography.labelSmall, color = colors.textSecondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    OutlinedButton(onClick = onSubscribe, enabled = !isSubscribed) {
                        Text(if (isSubscribed) "Subscribed" else "Subscribe")
                    }
                    YellowPillButton("Download All", onClick = onDownloadAll)
                    IconButton(onClick = onDismiss) {
                        Icon(Icons.Rounded.Close, contentDescription = "Close", tint = colors.textSecondary)
                    }
                }
                HorizontalDivider(color = colors.border, modifier = Modifier.padding(vertical = 12.dp))

                when {
                    loading -> Box(Modifier.fillMaxWidth().height(260.dp), contentAlignment = Alignment.Center) {
                        CircularProgressIndicator(color = colors.brandMain)
                    }

                    err != null -> Box(Modifier.fillMaxWidth().height(200.dp), contentAlignment = Alignment.Center) {
                        Text(err ?: "Error", color = colors.danger)
                    }

                    else -> LazyVerticalGrid(
                        columns = GridCells.Adaptive(minSize = 280.dp),
                        verticalArrangement = Arrangement.spacedBy(12.dp),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                        modifier = Modifier.weight(1f, fill = false)
                    ) {
                        itemsIndexed(videos, key = { idx, it -> "ce_${idx}_${it.id}" }) { _, item ->
                            VideoFeedCard(
                                item = item,
                                onPlayClick = { onPlayItem(item, videos) },
                                onDownloadClick = { onDownloadItem(item) }
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SubscriptionsSubTabContent(
    ytDlpService: YtDlpService,
    subscriptions: List<SubscriptionEntry>,
    onAddSubscription: (String, String) -> Unit,
    onRemoveSubscription: (String) -> Unit,
    onRequestDownload: (String, String) -> Unit,
    onPlayMedia: (MediaItem, List<MediaItem>, Boolean) -> Unit
) {
    val colors = LocalSnaptubeColors.current
    var newChannelName by remember { mutableStateOf("") }
    var newChannelUrl by remember { mutableStateOf("") }
    var selectedSub by remember(subscriptions) {
        mutableStateOf(subscriptions.firstOrNull())
    }
    var channelVideos by remember { mutableStateOf<List<MediaItem>>(emptyList()) }
    var isLoading by remember { mutableStateOf(false) }
    var errorMsg by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(selectedSub?.id) {
        val target = selectedSub ?: return@LaunchedEffect
        isLoading = true
        errorMsg = null
        ytDlpService.fetchChannelOrPlaylist(target.url, limit = 15)
            .onSuccess {
                channelVideos = it
                isLoading = false
            }
            .onFailure {
                errorMsg = it.message ?: "Could not load channel videos"
                isLoading = false
            }
    }

    Column(modifier = Modifier.fillMaxSize().padding(horizontal = 20.dp, vertical = 10.dp)) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            OutlinedTextField(
                value = newChannelName,
                onValueChange = { newChannelName = it },
                placeholder = { Text("Channel name") },
                singleLine = true,
                modifier = Modifier.width(180.dp)
            )
            OutlinedTextField(
                value = newChannelUrl,
                onValueChange = { newChannelUrl = it },
                placeholder = { Text("Channel or playlist URL (https://youtube.com/@...)") },
                singleLine = true,
                modifier = Modifier.weight(1f)
            )
            YellowPillButton(
                text = "Subscribe",
                enabled = newChannelUrl.isNotBlank(),
                onClick = {
                    val url = FormatUtils.normalizeUrl(newChannelUrl)
                    val name = newChannelName.ifBlank { url.substringAfter("@").substringBefore("/").ifBlank { "Channel" } }
                    onAddSubscription(name, url)
                    newChannelName = ""
                    newChannelUrl = ""
                }
            )
        }

        Spacer(Modifier.height(12.dp))
        Row(
            modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            subscriptions.forEach { sub ->
                val selected = sub.id == selectedSub?.id
                FilterChip(
                    selected = selected,
                    onClick = { selectedSub = sub },
                    label = { Text(sub.name) },
                    trailingIcon = {
                        Icon(
                            imageVector = Icons.Rounded.DeleteOutline,
                            contentDescription = "Unsubscribe",
                            modifier = Modifier.size(15.dp).clickable { onRemoveSubscription(sub.id) }
                        )
                    },
                    colors = FilterChipDefaults.filterChipColors(
                        selectedContainerColor = colors.brandMain,
                        selectedLabelColor = colors.onBrand,
                        containerColor = colors.bgCard,
                        labelColor = colors.textPrimary
                    )
                )
            }
            if (selectedSub != null) {
                TextButton(onClick = {
                    selectedSub?.let { onRequestDownload(it.url, "${it.name} Playlist") }
                }) {
                    Icon(Icons.Rounded.Add, contentDescription = null, tint = colors.brandMain, modifier = Modifier.size(16.dp))
                    Spacer(Modifier.width(4.dp))
                    Text("Batch Download Channel", color = colors.brandMain)
                }
            }
        }

        Spacer(Modifier.height(10.dp))
        when {
            subscriptions.isEmpty() -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text("Add a channel or playlist URL above to follow updates.", color = colors.textSecondary)
            }

            isLoading -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                CircularProgressIndicator(color = colors.brandMain)
            }

            errorMsg != null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text(errorMsg ?: "Error", color = colors.danger)
            }

            else -> LazyVerticalGrid(
                columns = GridCells.Adaptive(minSize = 300.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
                horizontalArrangement = Arrangement.spacedBy(14.dp),
                contentPadding = PaddingValues(bottom = 24.dp),
                modifier = Modifier.fillMaxSize()
            ) {
                itemsIndexed(channelVideos, key = { idx, it -> "sub_${idx}_${it.id}" }) { _, item ->
                    VideoFeedCard(
                        item = item,
                        onPlayClick = { onPlayMedia(item, channelVideos, false) },
                        onAudioClick = { onPlayMedia(item, channelVideos, true) },
                        onDownloadClick = { onRequestDownload(item.url, item.title) }
                    )
                }
            }
        }
    }
}
