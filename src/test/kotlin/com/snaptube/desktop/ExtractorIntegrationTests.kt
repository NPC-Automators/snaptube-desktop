package com.snaptube.desktop

import com.snaptube.desktop.engine.YtDlpService
import com.snaptube.desktop.extractor.ExtractorRegistry
import com.snaptube.desktop.extractor.PageContext
import com.snaptube.desktop.extractor.SiteExtractor
import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.model.FormatOption
import com.snaptube.desktop.model.MediaKind
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.decodeFromString
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFails
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * Wave K1 integration tests for the native extractor framework.
 *
 * These tests never touch the network: URL classification is pure string
 * logic, the registry is exercised with a fake in-test [SiteExtractor], and
 * the serialization tests only encode/decode the shared media models (the
 * same models the browser bridge serializes, so native fields must survive
 * a round-trip intact).
 */
class ExtractorIntegrationTests {

    private class FakeSiteExtractor : SiteExtractor {
        override val id: String = "fake"

        override fun hostMatches(url: String): Boolean = url.contains("fake.example")

        override suspend fun extract(context: PageContext): ExtractedMediaInfo =
            ExtractedMediaInfo(
                url = context.url,
                title = "Fake Result",
                sourceSite = "Fake"
            )
    }

    @Test
    fun nativeYouTubeVideoUrlDetection() {
        val service = YtDlpService()

        // Single-video URLs the native extractor should claim.
        assertTrue(service.isNativeYouTubeVideoUrl("https://www.youtube.com/watch?v=dQw4w9WgXcQ"))
        assertTrue(service.isNativeYouTubeVideoUrl("https://m.youtube.com/watch?v=dQw4w9WgXcQ"))
        assertTrue(service.isNativeYouTubeVideoUrl("https://www.youtube.com/shorts/abc123XYZ_-"))
        assertTrue(service.isNativeYouTubeVideoUrl("https://www.youtube.com/live/abc123XYZ_-?feature=share"))
        assertTrue(service.isNativeYouTubeVideoUrl("https://youtu.be/dQw4w9WgXcQ"))
        assertTrue(service.isNativeYouTubeVideoUrl("https://youtu.be/dQw4w9WgXcQ?t=42"))
        // A watch URL that also carries a playlist parameter is still a single video.
        assertTrue(service.isNativeYouTubeVideoUrl("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL123"))

        // Playlist-only, channel, and other non-video YouTube URLs stay on yt-dlp.
        assertFalse(service.isNativeYouTubeVideoUrl("https://www.youtube.com/playlist?list=PL123"))
        assertFalse(service.isNativeYouTubeVideoUrl("https://www.youtube.com/@SomeChannel"))
        assertFalse(service.isNativeYouTubeVideoUrl("https://www.youtube.com/channel/UCdIoazuusB0qK-Pi7Hxfcjw"))
        assertFalse(service.isNativeYouTubeVideoUrl("https://www.youtube.com/"))
        assertFalse(service.isNativeYouTubeVideoUrl("https://www.youtube.com/watch?v="))
        assertFalse(service.isNativeYouTubeVideoUrl("https://youtu.be/"))

        // Non-YouTube URLs are never claimed, even when they look video-shaped.
        assertFalse(service.isNativeYouTubeVideoUrl("https://vimeo.com/123456789"))
        assertFalse(service.isNativeYouTubeVideoUrl("https://www.dailymotion.com/video/x8abcd"))
        assertFalse(service.isNativeYouTubeVideoUrl("https://example.com/watch?v=dQw4w9WgXcQ"))
        assertFalse(service.isNativeYouTubeVideoUrl(""))
    }

    @Test
    fun extractorRegistryDispatchesToMatchingExtractorAndThrowsOtherwise() {
        // Block body (not `= runBlocking { ... }`): the expression form
        // would infer Throwable from assertFails as the return type,
        // which JUnit rejects with InvalidTestClassError.
        runBlocking {
            val registry = ExtractorRegistry(listOf(FakeSiteExtractor()))

            val found = registry.find("https://fake.example/watch/1")
            assertNotNull(found)
            assertEquals("fake", found.id)
            assertNull(registry.find("https://other.example/watch/1"))

            val info = registry.extract(PageContext(url = "https://fake.example/watch/1"))
            assertEquals("Fake Result", info.title)
            assertEquals("https://fake.example/watch/1", info.url)

            assertFails {
                registry.extract(PageContext(url = "https://other.example/watch/1"))
            }
        }
    }

    @Test
    fun formatOptionNativeFieldsSurviveSerializationRoundTrip() {
        val json = Json { ignoreUnknownKeys = true }
        val format = FormatOption(
            formatId = "137",
            title = "1080p (MP4)",
            group = MediaKind.VIDEO,
            container = "mp4",
            height = 1080,
            vcodec = "avc1.640028",
            downloadUrl = "https://rr1---sn-example.googlevideo.com/videoplayback?itag=137",
            playUrl = "https://rr1---sn-example.googlevideo.com/videoplayback?itag=137",
            headers = mapOf(
                "User-Agent" to listOf("Mozilla/5.0 (X11; Linux x86_64)"),
                "Referer" to listOf("https://www.youtube.com/")
            ),
            cookies = "SID=fake-cookie; HSID=fake-cookie",
            requiresDecipher = true
        )

        val decoded = json.decodeFromString<FormatOption>(json.encodeToString(format))

        assertEquals(format, decoded)
        assertEquals("https://rr1---sn-example.googlevideo.com/videoplayback?itag=137", decoded.downloadUrl)
        assertEquals(listOf("Mozilla/5.0 (X11; Linux x86_64)"), decoded.headers["User-Agent"])
        assertEquals(listOf("https://www.youtube.com/"), decoded.headers["Referer"])
        assertEquals("SID=fake-cookie; HSID=fake-cookie", decoded.cookies)
        assertTrue(decoded.requiresDecipher)
    }

    @Test
    fun extractedMediaInfoExtractorTypeSurvivesSerializationRoundTrip() {
        val json = Json { ignoreUnknownKeys = true }
        val info = ExtractedMediaInfo(
            url = "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            title = "Native Extraction Sample",
            sourceSite = "YouTube",
            extractorType = "youtube"
        )

        val decoded = json.decodeFromString<ExtractedMediaInfo>(json.encodeToString(info))

        assertEquals(info, decoded)
        assertEquals("youtube", decoded.extractorType)
    }
}
