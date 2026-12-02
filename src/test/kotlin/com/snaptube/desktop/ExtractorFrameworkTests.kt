package com.snaptube.desktop

import com.snaptube.desktop.extractor.ExtractError
import com.snaptube.desktop.extractor.ExtractionException
import com.snaptube.desktop.extractor.ExtractorRegistry
import com.snaptube.desktop.extractor.PageContext
import com.snaptube.desktop.extractor.SiteExtractor
import com.snaptube.desktop.extractor.UrlFix
import com.snaptube.desktop.extractor.YouTubeClientConfig
import com.snaptube.desktop.extractor.YouTubeCodecTable
import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.model.MediaKind
import kotlinx.coroutines.runBlocking
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class ExtractorFrameworkTests {

    private class FakeExtractor(
        override val id: String,
        private val matcher: (String) -> Boolean
    ) : SiteExtractor {
        var lastContext: PageContext? = null

        override fun hostMatches(url: String): Boolean = matcher(url)

        override suspend fun extract(context: PageContext): ExtractedMediaInfo {
            lastContext = context
            return ExtractedMediaInfo(url = context.url, title = "from-$id")
        }
    }

    @Test
    fun registryFirstMatchWins() = runBlocking {
        val first = FakeExtractor("first") { true }
        val second = FakeExtractor("second") { true }
        val registry = ExtractorRegistry(listOf(first, second))

        assertEquals(first, registry.find("https://example.com/watch"))
        val info = registry.extract(PageContext(url = "https://example.com/watch"))
        assertEquals("from-first", info.title)
        assertNull(second.lastContext)
    }

    @Test
    fun registryThrowsNotSupportedWhenNoMatch() {
        val registry = ExtractorRegistry(listOf(FakeExtractor("never") { false }))
        val thrown = assertFailsWith<ExtractionException> {
            runBlocking { registry.extract(PageContext(url = "https://example.com/x")) }
        }
        assertEquals(ExtractError.NOT_SUPPORTED, thrown.error)
        assertEquals(ExtractionException.ERR_UNSUPPORTED_OPERATION, thrown.code)
    }

    @Test
    fun registryTruncatesUrlAtFirstWhitespace() = runBlocking {
        val fake = FakeExtractor("fake") { it == "https://example.com/watch?v=1" }
        val registry = ExtractorRegistry(listOf(fake))
        val info = registry.extract(PageContext(url = "https://example.com/watch?v=1 extra words"))
        assertEquals("https://example.com/watch?v=1", info.url)
        assertEquals("https://example.com/watch?v=1", fake.lastContext?.url)
    }

    @Test
    fun fixUrlTruncatesAtFirstWhitespace() {
        assertEquals("https://a.b/c", UrlFix.fixUrl("https://a.b/c d"))
        assertEquals("https://a.b/c", UrlFix.fixUrl("https://a.b/c\td"))
        assertEquals("https://a.b/c", UrlFix.fixUrl("https://a.b/c"))
        assertEquals("", UrlFix.fixUrl(""))
    }

    @Test
    fun clientTableHasAll32ClientsInSourceOrder() {
        val entries = YouTubeClientConfig.entries
        assertEquals(32, entries.size)
        assertEquals(YouTubeClientConfig.MWEB, entries.first())
        assertEquals(YouTubeClientConfig.REEL_API_ANDROID, entries.last())
    }

    @Test
    fun clientTableSpotChecks() {
        val mweb = YouTubeClientConfig.MWEB
        assertEquals("MWEB", mweb.clientName)
        assertEquals("2.20260708.05.00", mweb.clientVersion)
        assertEquals("m.youtube.com", mweb.host)
        assertTrue(mweb.gvsPotRequired)

        assertEquals(101, YouTubeClientConfig.VISIONOS.innertubeClientName)
        assertEquals("1.65.10", YouTubeClientConfig.ANDROID_VR.clientVersion)
        assertEquals("1.71.26", YouTubeClientConfig.ANDROID_VR_UPGRADED.clientVersion)

        val x86 = YouTubeClientConfig.ONESIE_ANDROID_X86
        assertNotNull(x86.playerParams)
        assertEquals(1, YouTubeClientConfig.entries.count { it.playerParams != null })
        assertTrue(x86.playerPotRequired)
        assertTrue(x86.isOnesieSkipEncrypt())

        assertTrue(YouTubeClientConfig.DESKTOP.useSabrLink)
        assertEquals("desktop", YouTubeClientConfig.DESKTOP.extractorType)
    }

    @Test
    fun clientPlayerUrlHasNoApiKey() {
        assertEquals(
            "https://m.youtube.com/youtubei/v1/player?prettyPrint=false",
            YouTubeClientConfig.MWEB.playerUrl()
        )
        // Null host in the source falls back to www.youtube.com.
        assertEquals(
            "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
            YouTubeClientConfig.YOUTUBEWEB_HTML_MOBILE.playerUrl()
        )
        for (client in YouTubeClientConfig.entries) {
            assertFalse(client.playerUrl().contains("key="), client.name)
        }
    }

    @Test
    fun clientHelperSetsMatchSpec() {
        assertEquals(
            setOf(
                YouTubeClientConfig.YOUTUBEWEB_HTML_MOBILE,
                YouTubeClientConfig.YOUTUBEWEB_HTML_PC,
                YouTubeClientConfig.YOUTUBEAPI
            ),
            YouTubeClientConfig.entries.filter { !it.isPlayerApi() }.toSet()
        )
        assertEquals(
            setOf(
                YouTubeClientConfig.ONESIE_MWEB,
                YouTubeClientConfig.ONESIE_TV_API,
                YouTubeClientConfig.ONESIE_ANDROID_X86
            ),
            YouTubeClientConfig.entries.filter { it.isOnesieRequest() }.toSet()
        )
        assertFalse(YouTubeClientConfig.ONESIE_ANDROID_API.isOnesieRequest())
        assertTrue(YouTubeClientConfig.TV_SAMSUNG.isTvClient())
        assertTrue(YouTubeClientConfig.MWEB in YouTubeClientConfig.BOT_DETECT_TYPES)
        assertTrue(YouTubeClientConfig.TV_SIMPLY.needVisitorDataHeader())
    }

    @Test
    fun codecTableSpotChecks() {
        assertEquals(112, YouTubeCodecTable.entries.size)

        val mp4_360 = YouTubeCodecTable.forItag(18)
        assertNotNull(mp4_360)
        assertEquals("18", mp4_360.tag)
        assertEquals(MediaKind.VIDEO, mp4_360.kind)
        assertEquals("mp4", mp4_360.container)
        assertEquals(360, mp4_360.height)
        assertEquals(750, mp4_360.bitrateKbps)
        assertFalse(mp4_360.needNativeMux)

        val mp4_720 = YouTubeCodecTable.forItag(22)
        assertNotNull(mp4_720)
        assertEquals("22", mp4_720.tag)
        assertEquals(720, mp4_720.height)
        assertEquals(2500, mp4_720.bitrateKbps)
        assertFalse(mp4_720.needNativeMux)

        // itag 137 has two entries; the origin entry (tag == "137", no
        // mockTag) is the M4V video-only format.
        val video137 = YouTubeCodecTable.forItag(137)
        assertNotNull(video137)
        assertEquals("137", video137.tag)
        assertEquals(MediaKind.VIDEO, video137.kind)
        assertEquals("m4v", video137.container)
        assertEquals(1080, video137.height)
        assertEquals(4000, video137.bitrateKbps)
        assertTrue(video137.needNativeMux)
        assertEquals("_youtube_hd_1080p", YouTubeCodecTable.forTag("_youtube_hd_1080p")?.tag)
        assertEquals(137, YouTubeCodecTable.forTag("_youtube_hd_1080p")?.itag)

        // itag 140: the origin entry is M4A 128K; the MP3 mock shares the itag.
        val audio140 = YouTubeCodecTable.forItag(140)
        assertNotNull(audio140)
        assertEquals("140", audio140.tag)
        assertEquals(MediaKind.AUDIO, audio140.kind)
        assertEquals("m4a", audio140.container)
        assertEquals(128, audio140.bitrateKbps)
        assertFalse(audio140.needNativeMux)
        assertEquals("mp3", YouTubeCodecTable.forTag("_youtube_mp3_128k")?.container)
        assertEquals(140, YouTubeCodecTable.forTag("_youtube_mp3_128k")?.itag)
    }

    @Test
    fun codecTableUnplayableAndUnknownItags() {
        // GP3_144P is always marked unplayable (EXTRACTOR-RE.md §2.3).
        val gp3 = YouTubeCodecTable.forItag(17)
        assertNotNull(gp3)
        assertEquals("17", gp3.tag)
        assertFalse(gp3.playable)

        assertNull(YouTubeCodecTable.forItag(99999))
        assertNull(YouTubeCodecTable.forTag("no_such_tag"))
        assertFalse(YouTubeCodecTable.isKnown(99999))
        assertTrue(YouTubeCodecTable.isKnown(140))
    }
}
