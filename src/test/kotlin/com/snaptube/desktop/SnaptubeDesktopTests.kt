package com.snaptube.desktop

import com.snaptube.desktop.data.SiteCatalog
import com.snaptube.desktop.data.SnaptubeDatabase
import com.snaptube.desktop.engine.BridgeClient
import com.snaptube.desktop.engine.BridgeUiCallbacks
import com.snaptube.desktop.engine.BrowserBridgeServer
import com.snaptube.desktop.engine.BrowserExtensionInstaller
import com.snaptube.desktop.engine.DeepLinkRouter
import com.snaptube.desktop.engine.DownloadManager
import com.snaptube.desktop.engine.ToolchainLocator
import com.snaptube.desktop.engine.YtDlpService
import com.snaptube.desktop.model.AppSettings
import com.snaptube.desktop.model.BookmarkEntry
import com.snaptube.desktop.model.DownloadStatus
import com.snaptube.desktop.model.DownloadTask
import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.model.FormatOption
import com.snaptube.desktop.model.MediaKind
import com.snaptube.desktop.model.SubscriptionEntry
import com.snaptube.desktop.model.ThemeMode
import com.snaptube.desktop.model.WebHistoryEntry
import com.snaptube.desktop.util.FormatUtils
import io.ktor.client.HttpClient
import io.ktor.client.engine.cio.CIO
import io.ktor.client.request.header
import io.ktor.client.request.request
import io.ktor.client.request.setBody
import io.ktor.client.statement.bodyAsText
import io.ktor.http.ContentType
import io.ktor.http.HttpMethod
import io.ktor.http.contentType
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import java.io.File
import java.nio.file.Files
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class SnaptubeDesktopTests {

    @Test
    fun formatUtilsHandlesDurationsSizesAndUrls() {
        assertEquals("00:00", FormatUtils.formatDuration(0))
        assertEquals("03:07", FormatUtils.formatDuration(187))
        assertEquals("1:05:09", FormatUtils.formatDuration(3909))

        assertEquals("512 KB", FormatUtils.formatBytes(512L * 1024L))
        assertEquals("3.7 MB", FormatUtils.formatBytes((3.7 * 1024 * 1024).toLong()))
        assertEquals("1.50 GB", FormatUtils.formatBytes((1.5 * 1024 * 1024 * 1024).toLong()))

        assertEquals("145.0M views", FormatUtils.formatViews(145_000_000L))
        assertTrue(FormatUtils.looksLikeMediaUrl("https://youtu.be/abc123"))
        assertTrue(FormatUtils.looksLikeMediaUrl("instagram.com/reel/xyz"))
        assertFalse(FormatUtils.looksLikeMediaUrl("arijit singh songs"))
        assertEquals("https://youtube.com/watch?v=1", FormatUtils.normalizeUrl("youtube.com/watch?v=1"))
        assertEquals("My_Video_Title", FormatUtils.sanitizeFileName("My/Video:Title"))
        assertEquals(64, FormatUtils.sha256("1234").length)
    }

    @Test
    fun siteCatalogDetectsPlatformsAndAdTrackers() {
        assertTrue(SiteCatalog.isAdBlockedUrl("https://ads.doubleclick.net/pixel"))
        assertTrue(SiteCatalog.isAdBlockedUrl("https://ssp.pubnative.net/bid"))
        assertFalse(SiteCatalog.isAdBlockedUrl("https://www.youtube.com/watch?v=dQw4w9WgXcQ"))

        assertEquals("YouTube", SiteCatalog.detectPlatform("https://youtu.be/abc"))
        assertEquals("Twitter/X", SiteCatalog.detectPlatform("https://x.com/user/status/1"))
        assertEquals("Instagram", SiteCatalog.detectPlatform("https://www.instagram.com/reel/abc"))
        assertEquals("Web Media", SiteCatalog.detectPlatform("https://example.org/video.mp4"))
    }

    @Test
    fun ytDlpProgressParserParsesPercentagesAndUnits() {
        val snap = DownloadManager.parseYtDlpProgressLine(
            "[download]  45.3% of   29.10MiB at    3.42MiB/s ETA 00:05"
        )
        assertNotNull(snap)
        assertEquals(0.453f, snap.progress, 0.001f)
        assertEquals((29.10 * 1_048_576).toLong(), snap.totalBytes)
        assertEquals("3.42MiB/s", snap.speedText)
        assertEquals("00:05", snap.etaText)

        val approxSnap = DownloadManager.parseYtDlpProgressLine(
            "[download]  100.0% of ~ 12.50MB at Unknown ETA Unknown"
        )
        assertNotNull(approxSnap)
        assertEquals(1.0f, approxSnap.progress, 0.001f)
        assertEquals("", approxSnap.speedText)
        assertEquals("", approxSnap.etaText)

        assertNull(DownloadManager.parseYtDlpProgressLine("[Merger] Merging formats into output.mp4"))
    }

    @Test
    fun ytDlpServiceParsesFlatPlaylistAndFullVideoJson() {
        val service = YtDlpService()
        val flatJson = """
            {
              "_type": "playlist",
              "entries": [
                {
                  "id": "UCdIoazuusB0qK-Pi7Hxfcjw",
                  "title": "Demo Channel - Videos",
                  "url": "https://www.youtube.com/channel/UCdIoazuusB0qK-Pi7Hxfcjw/videos",
                  "entries": [
                    {
                      "id": "vid1",
                      "title": "Sample Track",
                      "url": "https://www.youtube.com/watch?v=vid1",
                      "duration": 218.0,
                      "channel": "Demo Channel",
                      "view_count": 1250000,
                      "live_status": "not_live"
                    }
                  ]
                },
                {
                  "id": "UCdIoazuusB0qK-Pi7Hxfcjw",
                  "title": "Channel Link",
                  "url": "https://www.youtube.com/channel/UCdIoazuusB0qK-Pi7Hxfcjw"
                },
                {
                  "id": "vid1",
                  "title": "Sample Track Duplicate",
                  "url": "https://www.youtube.com/watch?v=vid1"
                }
              ]
            }
        """.trimIndent()
        val items = service.parseFlatPlaylist(flatJson)
        assertEquals(1, items.size)
        assertEquals("vid1", items[0].id)
        assertEquals(218L, items[0].durationSec)
        assertEquals("https://i.ytimg.com/vi/vid1/hqdefault.jpg", items[0].thumbnailUrl)

        val videoJson = """
            {
              "id": "vid1",
              "webpage_url": "https://www.youtube.com/watch?v=vid1",
              "title": "Sample HD Song",
              "channel": "Demo Channel",
              "thumbnail": "https://i.ytimg.com/vi/vid1/maxresdefault.jpg",
              "duration": 200.0,
              "view_count": 500000,
              "formats": [
                {"format_id": "sb0", "ext": "mhtml", "protocol": "mhtml", "vcodec": "none", "acodec": "none", "url": "https://cdn/story.mhtml"},
                {"format_id": "232", "ext": "mp4", "protocol": "m3u8_native", "vcodec": "avc1", "acodec": "none", "height": 720, "url": "https://cdn/720.m3u8"},
                {"format_id": "234", "ext": "mp4", "protocol": "m3u8_native", "vcodec": "none", "acodec": "mp4a.40.2", "abr": 128.0, "url": "https://cdn/audio.m3u8"},
                {"format_id": "140", "ext": "m4a", "protocol": "https", "vcodec": "none", "acodec": "mp4a.40.2", "abr": 128.0, "filesize": 3500000, "url": "https://cdn/audio.m4a"},
                {"format_id": "18", "ext": "mp4", "protocol": "https", "vcodec": "avc1", "acodec": "mp4a.40.2", "height": 360, "fps": 30, "filesize": 12800000, "url": "https://cdn/360.mp4"},
                {"format_id": "136", "ext": "mp4", "vcodec": "avc1", "acodec": "none", "height": 720, "fps": 30, "filesize": 25600000, "url": "https://cdn/720.mp4"},
                {"format_id": "137", "ext": "mp4", "vcodec": "avc1", "acodec": "none", "height": 1080, "fps": 60, "filesize": 55000000, "url": "https://cdn/1080.mp4"}
              ],
              "subtitles": {
                "en": [{"ext": "vtt", "name": "English"}]
              }
            }
        """.trimIndent()
        val extracted = service.parseExtractedInfo(videoJson, "https://www.youtube.com/watch?v=vid1")
        assertEquals("Sample HD Song", extracted.title)
        assertEquals(2, extracted.quickMusicFormats.size)
        assertTrue(extracted.quickMusicFormats.any { it.isClassicMp3 })
        assertEquals(2, extracted.quickVideoFormats.size)
        assertTrue(extracted.allFormats.any { it.height == 1080 })
        assertEquals("https://cdn/360.mp4", extracted.directPlayUrl)
        assertEquals("https://cdn/audio.m4a", extracted.directAudioUrl)
        assertEquals(1, extracted.subtitles.size)
        assertEquals("en", extracted.subtitles[0].languageCode)
    }

    @Test
    fun sqliteDatabasePersistsTasksSettingsSubscriptionsAndBookmarks() {
        val tempDir = Files.createTempDirectory("snaptube_test_").toFile()
        val dbFile = File(tempDir, "test.db")
        val db = SnaptubeDatabase(dbFile)
        try {
            val task = DownloadTask(
                id = "t1",
                url = "https://www.youtube.com/watch?v=abc",
                title = "Test Song",
                author = "Artist",
                formatId = "quick_classic_mp3",
                formatLabel = "Classic MP3",
                ytDlpSelector = "bestaudio/best",
                mediaKind = MediaKind.AUDIO,
                isClassicMp3 = true,
                status = DownloadStatus.DOWNLOADING,
                progress = 0.5f,
                customDir = File(tempDir, "custom_folder").absolutePath
            )
            db.upsertTask(task)
            val savedTask = db.getAllTasks().single()
            assertEquals(File(tempDir, "custom_folder").absolutePath, savedTask.customDir)

            db.normalizeInterruptedTasksOnStartup()
            assertEquals(DownloadStatus.PAUSED, db.getAllTasks().first().status)

            db.upsertTask(task.copy(isTrashed = true, status = DownloadStatus.COMPLETED))
            assertTrue(db.getAllTasks().first().isTrashed)
            db.deleteTaskPermanently("t1")
            assertTrue(db.getAllTasks().isEmpty())

            val customSettings = AppSettings(
                downloadDir = tempDir.absolutePath,
                themeMode = ThemeMode.LIGHT,
                maxConcurrentDownloads = 4,
                speedLimitKbps = 2048,
                defaultMp3Bitrate = 320,
                embedMetadata = false,
                clipboardMonitor = false,
                desktopNotifications = false,
                defaultPlaybackSpeed = 1.5f,
                autoplayNext = false,
                loopPlayback = true,
                cookiesFilePath = "/tmp/c.txt",
                language = "English (US)",
                vaultPinHash = FormatUtils.sha256("9999")
            )
            db.saveSettings(customSettings)
            val loaded = db.loadSettings()
            assertEquals(ThemeMode.LIGHT, loaded.themeMode)
            assertEquals(4, loaded.maxConcurrentDownloads)
            assertEquals(2048, loaded.speedLimitKbps)
            assertEquals(320, loaded.defaultMp3Bitrate)
            assertEquals(1.5f, loaded.defaultPlaybackSpeed)
            assertFalse(loaded.autoplayNext)
            assertTrue(loaded.loopPlayback)

            db.upsertSubscription(SubscriptionEntry("s_custom", "Demo", "https://youtube.com/@demo"))
            assertTrue(db.getSubscriptions().any { it.id == "s_custom" })
            db.deleteSubscription("s_custom")

            db.upsertBookmark(BookmarkEntry("b_custom", "Vimeo", "https://vimeo.com", "Vimeo"))
            assertTrue(db.getBookmarks().any { it.id == "b_custom" })
            db.deleteBookmark("b_custom")

            db.addSearchHistory("kotlin compose")
            assertTrue(db.getSearchHistory().contains("kotlin compose"))
            db.clearSearchHistory()
            assertTrue(db.getSearchHistory().isEmpty())

            db.addWebHistory(WebHistoryEntry("wh1", "Example Video Page", "https://vimeo.com/123"))
            assertTrue(db.getWebHistory().any { it.id == "wh1" && it.url == "https://vimeo.com/123" })
            db.clearWebHistory()
            assertTrue(db.getWebHistory().isEmpty())
        } finally {
            db.close()
            tempDir.deleteRecursively()
        }
    }

    @Test
    fun formatUtilsFormatsSpeedLimitsAndParsesSubtitles() {
        assertEquals("Unlimited", FormatUtils.formatSpeedLimit(0))
        assertEquals("Unlimited", FormatUtils.formatSpeedLimit(-10))
        assertEquals("512 KB/s", FormatUtils.formatSpeedLimit(512))
        assertEquals("2.0 MB/s", FormatUtils.formatSpeedLimit(2048))
        assertEquals(0.0, FormatUtils.parseClockToSec("00:00"), 0.001)
        assertEquals(187.0, FormatUtils.parseClockToSec("03:07"), 0.001)
        assertEquals(3909.0, FormatUtils.parseClockToSec("1:05:09"), 0.001)

        val vtt = """
            WEBVTT

            00:00:01.500 --> 00:00:04.250
            <i>Hello</i> world!

            01:02:03,000 --> 01:02:05,500
            Second cue line
        """.trimIndent()
        val cues = FormatUtils.parseSubtitleCues(vtt)
        assertEquals(2, cues.size)
        assertEquals(1.5, cues[0].startSec, 0.001)
        assertEquals(4.25, cues[0].endSec, 0.001)
        assertEquals("Hello world!", cues[0].text)
        assertEquals(3723.0, cues[1].startSec, 0.001)
        assertEquals("Second cue line", cues[1].text)
        assertTrue(FormatUtils.parseSubtitleCues("").isEmpty())
    }

    @Test
    fun siteCatalogExtractsCleanMediaLinksFromHtmlAndFiltersTrackers() {
        val html = """
            <html>
              <head>
                <meta property="og:video" content="https://cdn.example.org/videos/clip.mp4" />
              </head>
              <body>
                <video src="/media/relative_video.mp4?token=1&amp;hd=1"></video>
                <audio src="https://cdn.example.org/audio/track.mp3"></audio>
                <script src="https://doubleclick.net/ads/promo.mp4"></script>
                <a href="https://stream.example.org/live/playlist.m3u8">HLS</a>
              </body>
            </html>
        """.trimIndent()
        val links = SiteCatalog.extractMediaLinksFromHtml("https://example.org/watch", html)
        assertEquals(4, links.size)
        assertTrue(links.any { it.url == "https://cdn.example.org/videos/clip.mp4" && it.kind == "Video" })
        assertTrue(links.any { it.url == "https://example.org/media/relative_video.mp4?token=1&hd=1" && it.kind == "Video" })
        assertTrue(links.any { it.url == "https://cdn.example.org/audio/track.mp3" && it.kind == "Audio" })
        assertTrue(links.any { it.url == "https://stream.example.org/live/playlist.m3u8" && it.kind == "Stream" })
        assertFalse(links.any { it.url.contains("doubleclick.net") })
    }

    @Test
    fun ytDlpServiceParsesVideoCommentsJson() {
        val service = YtDlpService()
        val raw = """
            {
              "comments": [
                {"author": "@alice", "text": "Great track!", "like_count": 42, "_time_text": "2 days ago"},
                {"author": "@blank", "text": "   ", "like_count": 0},
                {"author": "@bob", "text": "Clean desktop build", "like_count": 0, "_time_text": "1 hour ago"}
              ]
            }
        """.trimIndent()
        val comments = service.parseCommentsJson(raw)
        assertEquals(2, comments.size)
        assertEquals("@alice", comments[0].author)
        assertEquals("Great track!", comments[0].text)
        assertEquals("42 likes", comments[0].likesText)
        assertEquals("2 days ago", comments[0].timeText)
        assertEquals("@bob", comments[1].author)
        assertEquals("", comments[1].likesText)
    }

    @Test
    fun toolchainLocatorFindsFfmpegAndYtDlp() {
        val status = ToolchainLocator.inspectToolchain()
        assertNotNull(status.ffmpegPath, "FFmpeg should be detected on host")
        assertNotNull(status.ytDlpCommand, "yt-dlp (or uv tool run yt-dlp) should be detected on host")
    }

    @Test
    fun deepLinkRouterParsesSnaptubeSchemesAndMediaUrls() {
        val share = DeepLinkRouter.parseArgs(
            arrayOf("snaptube://share?url=https%3A%2F%2Fyoutu.be%2FdQw4w9WgXcQ&title=Demo%20Track&mode=sheet")
        )
        assertNotNull(share)
        assertEquals("share", share.action)
        assertEquals("https://youtu.be/dQw4w9WgXcQ", share.url)
        assertEquals("Demo Track", share.title)
        assertEquals("sheet", share.mode)

        val dl = DeepLinkRouter.parseArgs(
            arrayOf("snaptube://download?url=https%3A%2F%2Fvimeo.com%2F123&preset=classic_mp3&vault=1&referer=https%3A%2F%2Fvimeo.com")
        )
        assertNotNull(dl)
        assertEquals("download", dl.action)
        assertEquals("classic_mp3", dl.preset)
        assertTrue(dl.privateToVault)
        assertEquals("https://vimeo.com", dl.referer)

        val play = DeepLinkRouter.parseArgs(
            arrayOf("snaptube://play?url=https%3A%2F%2Fsoundcloud.com%2Fa%2Fb&audioOnly=1")
        )
        assertNotNull(play)
        assertEquals("play", play.action)
        assertTrue(play.audioOnly)

        val focus = DeepLinkRouter.parseArgs(arrayOf("snaptube://focus"))
        assertNotNull(focus)
        assertEquals("focus", focus.action)

        val rawUrl = DeepLinkRouter.parseArgs(arrayOf("--flag", "https://www.youtube.com/watch?v=abc123"))
        assertNotNull(rawUrl)
        assertEquals("share", rawUrl.action)
        assertEquals("https://www.youtube.com/watch?v=abc123", rawUrl.url)
    }

    @Test
    fun browserBridgeServerEnforcesOriginAndServesShareExtractDownloadTasksAndCookies() {
        val tempDir = Files.createTempDirectory("snaptube_bridge_test_").toFile()
        val db = SnaptubeDatabase(File(tempDir, "bridge.db"))
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
        val manager = DownloadManager(db = db, scope = scope)
        val ytDlp = YtDlpService()
        val bridgeFile = File(tempDir, "bridge.json")
        val cacheDir = File(tempDir, "cache")

        var focusedCount = 0
        var openedSheetUrl = ""
        var openedSheetTitle = ""
        var playedUrl = ""
        var playedAudio = false

        val server = BrowserBridgeServer(
            downloadManager = manager,
            ytDlpService = ytDlp,
            callbacks = object : BridgeUiCallbacks {
                override fun onFocusApp() {
                    focusedCount++
                }
                override fun onOpenFormatSheet(url: String, titleHint: String) {
                    openedSheetUrl = url
                    openedSheetTitle = titleHint
                }
                override fun onPlayMedia(url: String, titleHint: String, audioOnly: Boolean) {
                    playedUrl = url
                    playedAudio = audioOnly
                }
            },
            preferredPort = 0,
            bridgeFile = bridgeFile,
            cacheDir = cacheDir
        )

        try {
            val port = server.start()
            assertTrue(port in 1024..65535)
            assertTrue(bridgeFile.isFile)
            assertEquals(port, BridgeClient.readBridgePort(bridgeFile))

            // 1. Health check works from extension origin
            val healthResp = httpRequest(
                "http://127.0.0.1:$port/api/health",
                "GET",
                origin = "chrome-extension://${BrowserExtensionInstaller.CHROMIUM_EXTENSION_ID}"
            )
            assertEquals(200, healthResp.first)
            val healthJson = Json.parseToJsonElement(healthResp.second).jsonObject
            assertEquals(true, healthJson["ok"]?.jsonPrimitive?.booleanOrNull)
            assertEquals(
                "chrome-extension://${BrowserExtensionInstaller.CHROMIUM_EXTENSION_ID}",
                healthResp.third["access-control-allow-origin"]
            )

            // 2. Rejects web page origin with 403 Forbidden (CSRF protection)
            val evilResp = httpRequest(
                "http://127.0.0.1:$port/api/share",
                "POST",
                body = """{"url":"https://www.youtube.com/watch?v=dQw4w9WgXcQ"}""",
                origin = "https://evil.example.com"
            )
            assertEquals(403, evilResp.first)

            // 3. Allows Firefox moz-extension origin & opens format sheet
            val shareResp = httpRequest(
                "http://127.0.0.1:$port/api/share",
                "POST",
                body = """{"url":"https://www.youtube.com/watch?v=dQw4w9WgXcQ","title":"Shared Clip","mode":"sheet"}""",
                origin = "moz-extension://snaptube-firefox-uuid"
            )
            assertEquals(200, shareResp.first)
            assertTrue(focusedCount >= 1)
            assertEquals("https://www.youtube.com/watch?v=dQw4w9WgXcQ", openedSheetUrl)
            assertEquals("Shared Clip", openedSheetTitle)

            // 4. Play audio via share endpoint
            val playResp = httpRequest(
                "http://127.0.0.1:$port/api/share",
                "POST",
                body = """{"url":"https://soundcloud.com/artist/track","title":"Song","mode":"play_audio"}"""
            )
            assertEquals(200, playResp.first)
            assertEquals("https://soundcloud.com/artist/track", playedUrl)
            assertTrue(playedAudio)

            // 5. Enqueue direct media + format via /api/download and check /api/tasks + task pause/resume
            val media = ExtractedMediaInfo(
                url = "https://example.org/video.mp4",
                title = "Extension Clip",
                channelName = "Creator"
            )
            val format = FormatOption(
                formatId = "quick_720p",
                title = "High quality (720p)",
                group = MediaKind.VIDEO,
                container = "mp4",
                ytDlpSelector = "best"
            )
            val dlPayload = """
                {
                  "media": ${Json.encodeToString(ExtractedMediaInfo.serializer(), media)},
                  "format": ${Json.encodeToString(FormatOption.serializer(), format)},
                  "customTitle": "My Custom Clip",
                  "referer": "https://example.org/watch"
                }
            """.trimIndent()
            val dlResp = httpRequest("http://127.0.0.1:$port/api/download", "POST", body = dlPayload)
            assertEquals(200, dlResp.first)

            val tasksResp = httpRequest("http://127.0.0.1:$port/api/tasks", "GET")
            assertEquals(200, tasksResp.first)
            assertTrue(tasksResp.second.contains("My Custom Clip"))
            val savedTask = manager.tasks.value.first { it.title == "My Custom Clip" }
            assertEquals("https://example.org/watch", savedTask.referer)

            val pauseResp = httpRequest(
                "http://127.0.0.1:$port/api/tasks/action",
                "POST",
                body = """{"taskId":"${savedTask.id}","action":"pause"}"""
            )
            assertEquals(200, pauseResp.first)
            assertEquals(DownloadStatus.PAUSED, manager.tasks.value.first { it.id == savedTask.id }.status)

            // 6. Sync browser cookies writes file and updates settings
            val cookieResp = httpRequest(
                "http://127.0.0.1:$port/api/cookies",
                "POST",
                body = """{"cookiesText":"# Netscape HTTP Cookie File\n.youtube.com\tTRUE\t/\tFALSE\t0\tPREF\t1\n","setAsDefault":true}"""
            )
            assertEquals(200, cookieResp.first)
            val savedCookiesPath = manager.settings.value.cookiesFilePath
            assertTrue(File(savedCookiesPath).isFile)

            // 7. BridgeClient forwards CLI deep link to running bridge
            val forwarded = BridgeClient.tryForwardToRunningInstance(
                DeepLinkRouter.parseInput("snaptube://share?url=https%3A%2F%2Fvimeo.com%2F999&title=Forwarded"),
                bridgeFile = bridgeFile,
                fallbackPort = port
            )
            assertTrue(forwarded)
            assertEquals("https://vimeo.com/999", openedSheetUrl)
        } finally {
            server.stop()
            assertFalse(bridgeFile.exists())
            manager.shutdown()
            scope.cancel()
            tempDir.deleteRecursively()
        }
    }

    @Test
    fun browserExtensionInstallerWritesNativeManifestsAndProtocolHandler() {
        val tempHome = Files.createTempDirectory("snaptube_home_").toFile()
        val tempAppData = Files.createTempDirectory("snaptube_appdata_").toFile()
        try {
            File(tempHome, ".config/BraveSoftware/Brave-Browser").mkdirs()
            File(tempHome, ".mozilla/firefox").mkdirs()

            val status = BrowserExtensionInstaller.installAll(
                homeDir = tempHome,
                appDataDir = tempAppData,
                runXdgRegistration = false
            )
            assertTrue(status.nativeHostScriptReady)
            val hostFile = File(tempAppData, "snaptube-native-host.py")
            assertTrue(hostFile.isFile && hostFile.canExecute())

            val braveManifest = File(tempHome, ".config/BraveSoftware/Brave-Browser/NativeMessagingHosts/com.snaptube.desktop.json")
            assertTrue(braveManifest.isFile)
            assertTrue(braveManifest.readText().contains(BrowserExtensionInstaller.CHROMIUM_EXTENSION_ID))

            val firefoxManifest = File(tempHome, ".mozilla/native-messaging-hosts/com.snaptube.desktop.json")
            assertTrue(firefoxManifest.isFile)
            assertTrue(firefoxManifest.readText().contains(BrowserExtensionInstaller.FIREFOX_EXTENSION_ID))

            val desktopHandler = File(tempHome, ".local/share/applications/snaptube-desktop-handler.desktop")
            assertTrue(desktopHandler.isFile)
            assertTrue(desktopHandler.readText().contains("MimeType=x-scheme-handler/snaptube;"))

            val directFallback = YtDlpService().buildDirectStreamFallbackInfo("https://cdn.example.com/media/sample_video.mp4?token=abc")
            assertEquals("sample_video", directFallback.title)
            assertTrue(directFallback.quickVideoFormats.isNotEmpty())
        } finally {
            tempHome.deleteRecursively()
            tempAppData.deleteRecursively()
        }
    }

    private fun httpRequest(
        url: String,
        method: String,
        body: String? = null,
        origin: String? = null
    ): Triple<Int, String, Map<String, String>> = runBlocking {
        val client = HttpClient(CIO)
        try {
            val resp = client.request(url) {
                this.method = HttpMethod.parse(method)
                if (origin != null) header("Origin", origin)
                if (body != null) {
                    contentType(ContentType.Application.Json)
                    setBody(body)
                }
            }
            val text = resp.bodyAsText()
            val headers = resp.headers.entries().associate { (k, v) -> k.lowercase() to v.firstOrNull().orEmpty() }
            Triple(resp.status.value, text, headers)
        } finally {
            client.close()
        }
    }
}
