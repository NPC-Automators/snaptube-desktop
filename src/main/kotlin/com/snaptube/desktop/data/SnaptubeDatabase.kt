package com.snaptube.desktop.data

import com.snaptube.desktop.model.AppSettings
import com.snaptube.desktop.model.BookmarkEntry
import com.snaptube.desktop.model.DownloadStatus
import com.snaptube.desktop.model.DownloadTask
import com.snaptube.desktop.model.MediaKind
import com.snaptube.desktop.model.SubscriptionEntry
import com.snaptube.desktop.model.ThemeMode
import com.snaptube.desktop.model.WebHistoryEntry
import java.io.File
import java.sql.Connection
import java.sql.DriverManager
import java.sql.ResultSet

object AppPaths {
    val appDataDir: File by lazy {
        val override = System.getenv("SNAPTUBE_APP_DATA_DIR")?.takeIf { it.isNotBlank() }
        val dir = if (override != null) File(override) else File(System.getProperty("user.home"), ".local/share/snaptube-desktop")
        dir.apply { mkdirs() }
    }

    val defaultDownloadDir: File by lazy {
        val override = System.getenv("SNAPTUBE_DOWNLOAD_DIR")?.takeIf { it.isNotBlank() }
        val dir = if (override != null) File(override) else File(System.getProperty("user.home"), "Downloads/Snaptube")
        dir.apply { mkdirs() }
    }

    val vaultDir: File by lazy {
        File(appDataDir, "vault").apply { mkdirs() }
    }

    val cacheDir: File by lazy {
        File(appDataDir, "cache").apply { mkdirs() }
    }

    val defaultDbFile: File by lazy {
        File(appDataDir, "snaptube.db")
    }
}

class SnaptubeDatabase(private val dbFile: File = AppPaths.defaultDbFile) {
    private val lock = Any()
    private val connection: Connection

    init {
        dbFile.parentFile?.mkdirs()
        connection = DriverManager.getConnection("jdbc:sqlite:${dbFile.absolutePath}")
        synchronized(lock) {
            connection.createStatement().use { st ->
                st.execute("PRAGMA journal_mode=WAL;")
                st.execute("PRAGMA synchronous=NORMAL;")
                st.execute(
                    """
                    CREATE TABLE IF NOT EXISTS download_tasks (
                        id TEXT PRIMARY KEY,
                        url TEXT NOT NULL,
                        title TEXT NOT NULL,
                        author TEXT NOT NULL,
                        thumbnail_url TEXT NOT NULL,
                        format_id TEXT NOT NULL,
                        format_label TEXT NOT NULL,
                        yt_dlp_selector TEXT NOT NULL,
                        media_kind TEXT NOT NULL,
                        is_classic_mp3 INTEGER NOT NULL,
                        mp3_bitrate_kbps INTEGER NOT NULL,
                        subtitle_lang TEXT,
                        status TEXT NOT NULL,
                        progress REAL NOT NULL,
                        speed_text TEXT NOT NULL,
                        eta_text TEXT NOT NULL,
                        total_bytes INTEGER NOT NULL,
                        downloaded_bytes INTEGER NOT NULL,
                        file_path TEXT NOT NULL,
                        subtitle_path TEXT NOT NULL,
                        custom_dir TEXT NOT NULL DEFAULT '',
                        referer TEXT NOT NULL DEFAULT '',
                        duration_sec INTEGER NOT NULL,
                        is_vaulted INTEGER NOT NULL,
                        is_trashed INTEGER NOT NULL,
                        error_message TEXT,
                        created_at INTEGER NOT NULL,
                        direct_url TEXT NOT NULL DEFAULT '',
                        direct_headers_json TEXT NOT NULL DEFAULT '',
                        paired_audio_url TEXT NOT NULL DEFAULT '',
                        paired_audio_headers_json TEXT NOT NULL DEFAULT ''
                    );
                    """.trimIndent()
                )
                // Migrate older DBs safely if custom_dir/referer weren't present
                runCatching {
                    st.execute("ALTER TABLE download_tasks ADD COLUMN custom_dir TEXT NOT NULL DEFAULT '';")
                }
                runCatching {
                    st.execute("ALTER TABLE download_tasks ADD COLUMN referer TEXT NOT NULL DEFAULT '';")
                }
                // Wave K2 native-download columns (older DBs).
                runCatching {
                    st.execute("ALTER TABLE download_tasks ADD COLUMN direct_url TEXT NOT NULL DEFAULT '';")
                }
                runCatching {
                    st.execute("ALTER TABLE download_tasks ADD COLUMN direct_headers_json TEXT NOT NULL DEFAULT '';")
                }
                runCatching {
                    st.execute("ALTER TABLE download_tasks ADD COLUMN paired_audio_url TEXT NOT NULL DEFAULT '';")
                }
                runCatching {
                    st.execute("ALTER TABLE download_tasks ADD COLUMN paired_audio_headers_json TEXT NOT NULL DEFAULT '';")
                }
                st.execute(
                    """
                    CREATE TABLE IF NOT EXISTS subscriptions (
                        id TEXT PRIMARY KEY,
                        name TEXT NOT NULL,
                        url TEXT NOT NULL,
                        thumbnail_url TEXT NOT NULL,
                        platform TEXT NOT NULL,
                        added_at INTEGER NOT NULL
                    );
                    """.trimIndent()
                )
                st.execute(
                    """
                    CREATE TABLE IF NOT EXISTS bookmarks (
                        id TEXT PRIMARY KEY,
                        title TEXT NOT NULL,
                        url TEXT NOT NULL,
                        site_name TEXT NOT NULL,
                        created_at INTEGER NOT NULL
                    );
                    """.trimIndent()
                )
                st.execute(
                    """
                    CREATE TABLE IF NOT EXISTS web_history (
                        id TEXT PRIMARY KEY,
                        title TEXT NOT NULL,
                        url TEXT NOT NULL,
                        visited_at INTEGER NOT NULL
                    );
                    """.trimIndent()
                )
                st.execute(
                    """
                    CREATE TABLE IF NOT EXISTS search_history (
                        query TEXT PRIMARY KEY,
                        searched_at INTEGER NOT NULL
                    );
                    """.trimIndent()
                )
                st.execute(
                    """
                    CREATE TABLE IF NOT EXISTS app_settings (
                        key TEXT PRIMARY KEY,
                        value TEXT NOT NULL
                    );
                    """.trimIndent()
                )
            }
        }
        seedDefaultBookmarksIfEmpty()
        seedDefaultSubscriptionsIfEmpty()
    }

    fun close() {
        synchronized(lock) {
            if (!connection.isClosed) connection.close()
        }
    }

    fun upsertTask(task: DownloadTask) {
        synchronized(lock) {
            val sql = """
                INSERT INTO download_tasks (
                    id, url, title, author, thumbnail_url, format_id, format_label, yt_dlp_selector,
                    media_kind, is_classic_mp3, mp3_bitrate_kbps, subtitle_lang, status, progress,
                    speed_text, eta_text, total_bytes, downloaded_bytes, file_path, subtitle_path,
                    custom_dir, referer, duration_sec, is_vaulted, is_trashed, error_message, created_at,
                    direct_url, direct_headers_json, paired_audio_url, paired_audio_headers_json
                ) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?, ?,?,?,?)
                ON CONFLICT(id) DO UPDATE SET
                    title=excluded.title,
                    author=excluded.author,
                    thumbnail_url=excluded.thumbnail_url,
                    format_id=excluded.format_id,
                    format_label=excluded.format_label,
                    yt_dlp_selector=excluded.yt_dlp_selector,
                    media_kind=excluded.media_kind,
                    is_classic_mp3=excluded.is_classic_mp3,
                    mp3_bitrate_kbps=excluded.mp3_bitrate_kbps,
                    subtitle_lang=excluded.subtitle_lang,
                    status=excluded.status,
                    progress=excluded.progress,
                    speed_text=excluded.speed_text,
                    eta_text=excluded.eta_text,
                    total_bytes=excluded.total_bytes,
                    downloaded_bytes=excluded.downloaded_bytes,
                    file_path=excluded.file_path,
                    subtitle_path=excluded.subtitle_path,
                    custom_dir=excluded.custom_dir,
                    referer=excluded.referer,
                    duration_sec=excluded.duration_sec,
                    is_vaulted=excluded.is_vaulted,
                    is_trashed=excluded.is_trashed,
                    error_message=excluded.error_message,
                    direct_url=excluded.direct_url,
                    direct_headers_json=excluded.direct_headers_json,
                    paired_audio_url=excluded.paired_audio_url,
                    paired_audio_headers_json=excluded.paired_audio_headers_json;
            """.trimIndent()
            connection.prepareStatement(sql).use { ps ->
                ps.setString(1, task.id)
                ps.setString(2, task.url)
                ps.setString(3, task.title)
                ps.setString(4, task.author)
                ps.setString(5, task.thumbnailUrl)
                ps.setString(6, task.formatId)
                ps.setString(7, task.formatLabel)
                ps.setString(8, task.ytDlpSelector)
                ps.setString(9, task.mediaKind.name)
                ps.setInt(10, if (task.isClassicMp3) 1 else 0)
                ps.setInt(11, task.mp3BitrateKbps)
                ps.setString(12, task.subtitleLang)
                ps.setString(13, task.status.name)
                ps.setFloat(14, task.progress)
                ps.setString(15, task.speedText)
                ps.setString(16, task.etaText)
                ps.setLong(17, task.totalBytes)
                ps.setLong(18, task.downloadedBytes)
                ps.setString(19, task.filePath)
                ps.setString(20, task.subtitlePath)
                ps.setString(21, task.customDir)
                ps.setString(22, task.referer)
                ps.setLong(23, task.durationSec)
                ps.setInt(24, if (task.isVaulted) 1 else 0)
                ps.setInt(25, if (task.isTrashed) 1 else 0)
                ps.setString(26, task.errorMessage)
                ps.setLong(27, task.createdAt)
                ps.setString(28, task.directUrl)
                ps.setString(29, task.directHeadersJson)
                ps.setString(30, task.pairedAudioUrl)
                ps.setString(31, task.pairedAudioHeadersJson)
                ps.executeUpdate()
            }
        }
    }

    fun getAllTasks(): List<DownloadTask> = synchronized(lock) {
        val list = mutableListOf<DownloadTask>()
        connection.createStatement().use { st ->
            st.executeQuery("SELECT * FROM download_tasks ORDER BY created_at DESC;").use { rs ->
                while (rs.next()) list.add(rs.toDownloadTask())
            }
        }
        list
    }

    fun deleteTaskPermanently(id: String) = synchronized(lock) {
        connection.prepareStatement("DELETE FROM download_tasks WHERE id = ?;").use { ps ->
            ps.setString(1, id)
            ps.executeUpdate()
        }
    }

    fun normalizeInterruptedTasksOnStartup() {
        synchronized(lock) {
            val sql = """
                UPDATE download_tasks
                SET status = ?, speed_text = '', eta_text = ''
                WHERE status IN (?, ?, ?, ?);
            """.trimIndent()
            connection.prepareStatement(sql).use { ps ->
                ps.setString(1, DownloadStatus.PAUSED.name)
                ps.setString(2, DownloadStatus.QUEUED.name)
                ps.setString(3, DownloadStatus.EXTRACTING.name)
                ps.setString(4, DownloadStatus.DOWNLOADING.name)
                ps.setString(5, DownloadStatus.PROCESSING.name)
                ps.executeUpdate()
            }
        }
    }

    fun getSubscriptions(): List<SubscriptionEntry> = synchronized(lock) {
        val list = mutableListOf<SubscriptionEntry>()
        connection.createStatement().use { st ->
            st.executeQuery("SELECT * FROM subscriptions ORDER BY added_at DESC;").use { rs ->
                while (rs.next()) {
                    list.add(
                        SubscriptionEntry(
                            id = rs.getString("id"),
                            name = rs.getString("name"),
                            url = rs.getString("url"),
                            thumbnailUrl = rs.getString("thumbnail_url"),
                            platform = rs.getString("platform"),
                            addedAt = rs.getLong("added_at")
                        )
                    )
                }
            }
        }
        list
    }

    fun upsertSubscription(sub: SubscriptionEntry) = synchronized(lock) {
        connection.prepareStatement(
            """
            INSERT INTO subscriptions (id, name, url, thumbnail_url, platform, added_at)
            VALUES (?,?,?,?,?,?)
            ON CONFLICT(id) DO UPDATE SET
                name=excluded.name, url=excluded.url, thumbnail_url=excluded.thumbnail_url, platform=excluded.platform;
            """.trimIndent()
        ).use { ps ->
            ps.setString(1, sub.id)
            ps.setString(2, sub.name)
            ps.setString(3, sub.url)
            ps.setString(4, sub.thumbnailUrl)
            ps.setString(5, sub.platform)
            ps.setLong(6, sub.addedAt)
            ps.executeUpdate()
        }
    }

    fun deleteSubscription(id: String) = synchronized(lock) {
        connection.prepareStatement("DELETE FROM subscriptions WHERE id = ?;").use { ps ->
            ps.setString(1, id)
            ps.executeUpdate()
        }
    }

    fun getBookmarks(): List<BookmarkEntry> = synchronized(lock) {
        val list = mutableListOf<BookmarkEntry>()
        connection.createStatement().use { st ->
            st.executeQuery("SELECT * FROM bookmarks ORDER BY created_at DESC;").use { rs ->
                while (rs.next()) {
                    list.add(
                        BookmarkEntry(
                            id = rs.getString("id"),
                            title = rs.getString("title"),
                            url = rs.getString("url"),
                            siteName = rs.getString("site_name"),
                            createdAt = rs.getLong("created_at")
                        )
                    )
                }
            }
        }
        list
    }

    fun upsertBookmark(entry: BookmarkEntry) = synchronized(lock) {
        connection.prepareStatement(
            """
            INSERT INTO bookmarks (id, title, url, site_name, created_at)
            VALUES (?,?,?,?,?)
            ON CONFLICT(id) DO UPDATE SET
                title=excluded.title, url=excluded.url, site_name=excluded.site_name;
            """.trimIndent()
        ).use { ps ->
            ps.setString(1, entry.id)
            ps.setString(2, entry.title)
            ps.setString(3, entry.url)
            ps.setString(4, entry.siteName)
            ps.setLong(5, entry.createdAt)
            ps.executeUpdate()
        }
    }

    fun deleteBookmark(id: String) = synchronized(lock) {
        connection.prepareStatement("DELETE FROM bookmarks WHERE id = ?;").use { ps ->
            ps.setString(1, id)
            ps.executeUpdate()
        }
    }

    fun addWebHistory(entry: WebHistoryEntry) = synchronized(lock) {
        connection.prepareStatement(
            """
            INSERT INTO web_history (id, title, url, visited_at) VALUES (?,?,?,?)
            ON CONFLICT(id) DO UPDATE SET title=excluded.title, visited_at=excluded.visited_at;
            """.trimIndent()
        ).use { ps ->
            ps.setString(1, entry.id)
            ps.setString(2, entry.title)
            ps.setString(3, entry.url)
            ps.setLong(4, entry.visitedAt)
            ps.executeUpdate()
        }
    }

    fun getWebHistory(limit: Int = 30): List<WebHistoryEntry> = synchronized(lock) {
        val list = mutableListOf<WebHistoryEntry>()
        connection.prepareStatement("SELECT * FROM web_history ORDER BY visited_at DESC LIMIT ?;").use { ps ->
            ps.setInt(1, limit)
            ps.executeQuery().use { rs ->
                while (rs.next()) {
                    list.add(
                        WebHistoryEntry(
                            id = rs.getString("id"),
                            title = rs.getString("title"),
                            url = rs.getString("url"),
                            visitedAt = rs.getLong("visited_at")
                        )
                    )
                }
            }
        }
        list
    }

    fun clearWebHistory() = synchronized(lock) {
        connection.createStatement().use { st ->
            st.execute("DELETE FROM web_history;")
        }
    }

    fun addSearchHistory(query: String) {
        val cleaned = query.trim()
        if (cleaned.isEmpty()) return
        synchronized(lock) {
            connection.prepareStatement(
                """
                INSERT INTO search_history (query, searched_at) VALUES (?,?)
                ON CONFLICT(query) DO UPDATE SET searched_at=excluded.searched_at;
                """.trimIndent()
            ).use { ps ->
                ps.setString(1, cleaned)
                ps.setLong(2, System.currentTimeMillis())
                ps.executeUpdate()
            }
        }
    }

    fun getSearchHistory(limit: Int = 15): List<String> = synchronized(lock) {
        val list = mutableListOf<String>()
        connection.prepareStatement("SELECT query FROM search_history ORDER BY searched_at DESC LIMIT ?;").use { ps ->
            ps.setInt(1, limit)
            ps.executeQuery().use { rs ->
                while (rs.next()) list.add(rs.getString("query"))
            }
        }
        list
    }

    fun clearSearchHistory() = synchronized(lock) {
        connection.createStatement().use { st ->
            st.execute("DELETE FROM search_history;")
        }
    }

    fun loadSettings(): AppSettings = synchronized(lock) {
        val map = mutableMapOf<String, String>()
        connection.createStatement().use { st ->
            st.executeQuery("SELECT key, value FROM app_settings;").use { rs ->
                while (rs.next()) map[rs.getString("key")] = rs.getString("value")
            }
        }
        AppSettings(
            downloadDir = map["downloadDir"] ?: AppPaths.defaultDownloadDir.absolutePath,
            themeMode = map["themeMode"]?.let { runCatching { ThemeMode.valueOf(it) }.getOrNull() } ?: ThemeMode.DARK,
            maxConcurrentDownloads = map["maxConcurrentDownloads"]?.toIntOrNull()?.coerceIn(1, 5) ?: 3,
            speedLimitKbps = map["speedLimitKbps"]?.toIntOrNull()?.coerceAtLeast(0) ?: 0,
            defaultMp3Bitrate = map["defaultMp3Bitrate"]?.toIntOrNull() ?: 192,
            embedMetadata = map["embedMetadata"]?.toBooleanStrictOrNull() ?: true,
            clipboardMonitor = map["clipboardMonitor"]?.toBooleanStrictOrNull() ?: true,
            desktopNotifications = map["desktopNotifications"]?.toBooleanStrictOrNull() ?: true,
            defaultPlaybackSpeed = map["defaultPlaybackSpeed"]?.toFloatOrNull()?.coerceIn(0.5f, 2.0f) ?: 1.0f,
            autoplayNext = map["autoplayNext"]?.toBooleanStrictOrNull() ?: true,
            loopPlayback = map["loopPlayback"]?.toBooleanStrictOrNull() ?: false,
            cookiesFilePath = map["cookiesFilePath"] ?: "",
            language = map["language"] ?: "English (US)",
            vaultPinHash = map["vaultPinHash"] ?: ""
        )
    }

    fun saveSettings(settings: AppSettings) {
        val entries = mapOf(
            "downloadDir" to settings.downloadDir,
            "themeMode" to settings.themeMode.name,
            "maxConcurrentDownloads" to settings.maxConcurrentDownloads.toString(),
            "speedLimitKbps" to settings.speedLimitKbps.toString(),
            "defaultMp3Bitrate" to settings.defaultMp3Bitrate.toString(),
            "embedMetadata" to settings.embedMetadata.toString(),
            "clipboardMonitor" to settings.clipboardMonitor.toString(),
            "desktopNotifications" to settings.desktopNotifications.toString(),
            "defaultPlaybackSpeed" to settings.defaultPlaybackSpeed.toString(),
            "autoplayNext" to settings.autoplayNext.toString(),
            "loopPlayback" to settings.loopPlayback.toString(),
            "cookiesFilePath" to settings.cookiesFilePath,
            "language" to settings.language,
            "vaultPinHash" to settings.vaultPinHash
        )
        synchronized(lock) {
            connection.prepareStatement(
                "INSERT INTO app_settings (key, value) VALUES (?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value;"
            ).use { ps ->
                entries.forEach { (k, v) ->
                    ps.setString(1, k)
                    ps.setString(2, v)
                    ps.addBatch()
                }
                ps.executeBatch()
            }
        }
    }

    private fun seedDefaultBookmarksIfEmpty() {
        if (getBookmarks().isNotEmpty()) return
        upsertBookmark(BookmarkEntry("bm_yt", "YouTube Trending", "https://www.youtube.com/feed/trending", "YouTube", 1L))
        upsertBookmark(BookmarkEntry("bm_sc", "SoundCloud Charts", "https://soundcloud.com/charts/top", "SoundCloud", 2L))
        upsertBookmark(BookmarkEntry("bm_vm", "Vimeo Staff Picks", "https://vimeo.com/channels/staffpicks", "Vimeo", 3L))
    }

    private fun seedDefaultSubscriptionsIfEmpty() {
        if (getSubscriptions().isNotEmpty()) return
        upsertSubscription(
            SubscriptionEntry(
                id = "sub_tseries",
                name = "T-Series",
                url = "https://www.youtube.com/@tseries/videos",
                platform = "YouTube",
                addedAt = 1L
            )
        )
        upsertSubscription(
            SubscriptionEntry(
                id = "sub_yrf",
                name = "YRF",
                url = "https://www.youtube.com/@yrf/videos",
                platform = "YouTube",
                addedAt = 2L
            )
        )
        upsertSubscription(
            SubscriptionEntry(
                id = "sub_nocopyright",
                name = "NoCopyrightSounds",
                url = "https://www.youtube.com/@NoCopyrightSounds/videos",
                platform = "YouTube",
                addedAt = 3L
            )
        )
    }

    private fun ResultSet.toDownloadTask(): DownloadTask {
        return DownloadTask(
            id = getString("id"),
            url = getString("url"),
            title = getString("title"),
            author = getString("author"),
            thumbnailUrl = getString("thumbnail_url"),
            formatId = getString("format_id"),
            formatLabel = getString("format_label"),
            ytDlpSelector = getString("yt_dlp_selector"),
            mediaKind = runCatching { MediaKind.valueOf(getString("media_kind")) }.getOrDefault(MediaKind.VIDEO),
            isClassicMp3 = getInt("is_classic_mp3") == 1,
            mp3BitrateKbps = getInt("mp3_bitrate_kbps"),
            subtitleLang = getString("subtitle_lang"),
            status = runCatching { DownloadStatus.valueOf(getString("status")) }.getOrDefault(DownloadStatus.PAUSED),
            progress = getFloat("progress"),
            speedText = getString("speed_text"),
            etaText = getString("eta_text"),
            totalBytes = getLong("total_bytes"),
            downloadedBytes = getLong("downloaded_bytes"),
            filePath = getString("file_path"),
            subtitlePath = getString("subtitle_path"),
            customDir = runCatching { getString("custom_dir") }.getOrNull().orEmpty(),
            referer = runCatching { getString("referer") }.getOrNull().orEmpty(),
            durationSec = getLong("duration_sec"),
            isVaulted = getInt("is_vaulted") == 1,
            isTrashed = getInt("is_trashed") == 1,
            errorMessage = getString("error_message"),
            createdAt = getLong("created_at"),
            directUrl = runCatching { getString("direct_url") }.getOrNull().orEmpty(),
            directHeadersJson = runCatching { getString("direct_headers_json") }.getOrNull().orEmpty(),
            pairedAudioUrl = runCatching { getString("paired_audio_url") }.getOrNull().orEmpty(),
            pairedAudioHeadersJson = runCatching { getString("paired_audio_headers_json") }.getOrNull().orEmpty()
        )
    }
}
