package com.snaptube.desktop

import com.snaptube.desktop.engine.HlsDownloadException
import com.snaptube.desktop.engine.HlsMediaPlaylist
import com.snaptube.desktop.engine.HlsParser
import com.snaptube.desktop.engine.HlsPlaylist
import com.snaptube.desktop.engine.selectMedianVariant
import com.snaptube.desktop.extractor.VideoAudioMuxPairing
import com.snaptube.desktop.model.DownloadStatus
import com.snaptube.desktop.model.DownloadTask
import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.model.FormatOption
import com.snaptube.desktop.model.MediaKind
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * Wave K2 Part C — network-free tests for the HLS parser / variant
 * selection (§4.2), the mux pairing subset (§4.4), and the DownloadTask
 * native-field serialization round-trip.
 */
class HlsAndPairingTests {

    private val masterText = """
        #EXTM3U
        #EXT-X-VERSION:3
        #EXT-X-STREAM-INF:BANDWIDTH=400000,CODECS="avc1.4d401f,mp4a.40.2",RESOLUTION=640x360
        low/index.m3u8
        #EXT-X-STREAM-INF:BANDWIDTH=1200000,CODECS="avc1.4d401f,mp4a.40.2",RESOLUTION=1280x720
        mid/index.m3u8
        #EXT-X-STREAM-INF:BANDWIDTH=800000,CODECS="avc1.640028,mp4a.40.2",RESOLUTION=960x540
        https://cdn.example.com/hi/index.m3u8
    """.trimIndent()

    private val mediaText = """
        #EXTM3U
        #EXT-X-VERSION:6
        #EXT-X-TARGETDURATION:10
        #EXT-X-MEDIA-SEQUENCE:42
        #EXT-X-MAP:URI="init.mp4"
        #EXT-X-KEY:METHOD=AES-128,URI="keys/key.bin",IV=0x0000000000000000000000000000002a
        #EXTINF:9.5,
        seg1.m4s
        #EXT-X-BYTERANGE:1000@2000
        #EXTINF:8.0,
        seg2.m4s
        #EXT-X-ENDLIST
    """.trimIndent()

    private fun parseMedia(text: String, base: String = "https://cdn.example.com/vod/playlist.m3u8"): HlsMediaPlaylist {
        val parsed = HlsParser.parse(base, text)
        assertTrue(parsed is HlsPlaylist.Media, "expected a media playlist")
        return (parsed as HlsPlaylist.Media).media
    }

    @Test
    fun masterPlaylistParsesVariantsWithResolvedUris() {
        val parsed = HlsParser.parse("https://cdn.example.com/vod/master.m3u8", masterText)
        assertTrue(parsed is HlsPlaylist.Master)
        val variants = (parsed as HlsPlaylist.Master).variants
        assertEquals(3, variants.size)
        assertEquals(400000, variants[0].bandwidth)
        assertEquals("avc1.4d401f,mp4a.40.2", variants[0].codecs)
        assertEquals("640x360", variants[0].resolution)
        assertEquals("https://cdn.example.com/vod/low/index.m3u8", variants[0].uri)
        assertEquals("https://cdn.example.com/hi/index.m3u8", variants[2].uri)
    }

    @Test
    fun medianVariantUsesAscendingSortAndMiddleIndex() {
        val parsed = HlsParser.parse("https://cdn.example.com/vod/master.m3u8", masterText)
        val variants = (parsed as HlsPlaylist.Master).variants
        // Sorted ascending: 400k, 800k, 1200k -> index 3/2 = 1 -> 800k.
        val median = selectMedianVariant(variants)
        assertEquals(800000, median.bandwidth)
        // Even count: index size/2 (e.g. 4 -> 2, the upper median).
        val even = listOf(
            variants[0].copy(bandwidth = 100),
            variants[0].copy(bandwidth = 400),
            variants[0].copy(bandwidth = 200),
            variants[0].copy(bandwidth = 300)
        )
        assertEquals(300, selectMedianVariant(even).bandwidth)
    }

    @Test
    fun mediaPlaylistParsesKeyMapByterangeAndSequence() {
        val media = parseMedia(mediaText)
        assertTrue(media.isVod)
        assertEquals(10, media.targetDuration)
        assertEquals("https://cdn.example.com/vod/init.mp4", media.initSegmentUri)
        assertEquals(".m4s", media.segmentFormat)
        assertEquals(2, media.segments.size)

        val first = media.segments[0]
        assertEquals("https://cdn.example.com/vod/seg1.m4s", first.uri)
        assertEquals(9.5f, first.durationSec)
        assertEquals(42, first.sequence)
        assertNotNull(first.key)
        assertEquals("AES-128", first.key?.method)
        assertEquals("https://cdn.example.com/vod/keys/key.bin", first.key?.uri)
        assertEquals("0x0000000000000000000000000000002a", first.key?.ivHex)
        assertEquals(-1L, first.rangeStart)
        assertEquals(-1L, first.rangeLength)

        val second = media.segments[1]
        assertEquals(43, second.sequence)
        assertEquals(2000L, second.rangeStart)
        assertEquals(1000L, second.rangeLength)
    }

    @Test
    fun fragmentedFormatClearedWhenNoInitSegment() {
        val text = """
            #EXTM3U
            #EXT-X-TARGETDURATION:6
            #EXTINF:6.0,
            seg1.m4s
            #EXT-X-ENDLIST
        """.trimIndent()
        val media = parseMedia(text)
        assertEquals("", media.segmentFormat)
    }

    @Test
    fun tsFormatKeptAndLiveWhenNoEndlist() {
        val text = """
            #EXTM3U
            #EXT-X-TARGETDURATION:6
            #EXT-X-MEDIA-SEQUENCE:7
            #EXTINF:6.0,
            chunk1.ts
            #EXTINF:6.0,
            chunk2.ts
        """.trimIndent()
        val media = parseMedia(text)
        assertEquals(".ts", media.segmentFormat)
        assertFalse(media.isVod, "no EXT-X-ENDLIST means live")
        assertEquals(7, media.segments[0].sequence)
        assertEquals(8, media.segments[1].sequence)
        assertNull(media.initSegmentUri)
    }

    @Test
    fun errnoConstantsMatchSpec() {
        assertEquals(4000, HlsDownloadException.ERRNO_UNKNOWN)
        assertEquals(4101, HlsDownloadException.ERRNO_MANIFEST_SAVE_PATH)
        assertEquals(4102, HlsDownloadException.ERRNO_MANIFEST_FILE_INVALID)
        assertEquals(4103, HlsDownloadException.ERRNO_MANIFEST_URL)
        assertEquals(4104, HlsDownloadException.ERRNO_MANIFEST_IO_STREAM)
        assertEquals(4110, HlsDownloadException.ERRNO_MANIFEST_CONTENT)
        assertEquals(4201, HlsDownloadException.ERRNO_DOWNLOAD_SAVE_PATH)
        assertEquals(4202, HlsDownloadException.ERRNO_DOWNLOAD_FILE_INVALID)
        assertEquals(4204, HlsDownloadException.ERRNO_DOWNLOAD_IO_STREAM)
        assertEquals(4220, HlsDownloadException.ERRNO_NOT_SUPPORT_LIVE_STREAM)
        assertEquals(4221, HlsDownloadException.ERRNO_TOO_MANY_REDIRECTS)
        assertEquals(4222, HlsDownloadException.ERRNO_DOWNLOAD_QUEUE_TIME_OUT)
        assertEquals(4302, HlsDownloadException.ERRNO_MERGE_FILE_INVALID)
        assertEquals(4304, HlsDownloadException.ERRNO_MERGE_IO_STREAM)
        assertEquals(4330, HlsDownloadException.ERRNO_MERGE_NO_SEGMENTS)
        assertEquals(4331, HlsDownloadException.ERRNO_MERGE_DECRYPT_STREAM)
        assertEquals(4332, HlsDownloadException.ERRNO_MERGE_FFMPEG)
        assertEquals(4333, HlsDownloadException.ERRNO_MERGE_FFMPEG_OUTPUT_INVALID)
        assertEquals(4334, HlsDownloadException.ERRNO_MERGE_CONTAINER_UNKNOWN)
    }

    // -- Pairing (§4.4 subset) ---------------------------------------------

    private fun format(
        id: String,
        group: MediaKind,
        container: String = "mp4",
        acodec: String = "",
        abr: Int = 0,
        downloadUrl: String? = "https://cdn.example.com/$id"
    ) = FormatOption(
        formatId = id,
        title = id,
        group = group,
        container = container,
        acodec = acodec,
        abrKbps = abr,
        downloadUrl = downloadUrl
    )

    @Test
    fun needMuxOnlyForVideoWithoutAudio() {
        assertTrue(VideoAudioMuxPairing.isFormatNeedMux(format("v1", MediaKind.VIDEO, acodec = "")))
        assertTrue(VideoAudioMuxPairing.isFormatNeedMux(format("v2", MediaKind.VIDEO, acodec = "none")))
        assertFalse(VideoAudioMuxPairing.isFormatNeedMux(format("v3", MediaKind.VIDEO, acodec = "mp4a.40.2")))
        assertFalse(VideoAudioMuxPairing.isFormatNeedMux(format("a1", MediaKind.AUDIO, acodec = "")))
    }

    @Test
    fun pickAudioPrefersM4aClosestTo128WithinRange() {
        val video = format("v", MediaKind.VIDEO, acodec = "none")
        val audios = listOf(
            format("opus256", MediaKind.AUDIO, container = "webm", acodec = "opus", abr = 256),
            format("m4a96", MediaKind.AUDIO, container = "m4a", acodec = "mp4a", abr = 96),
            format("m4a160", MediaKind.AUDIO, container = "m4a", acodec = "mp4a", abr = 160),
            format("m4a48", MediaKind.AUDIO, container = "m4a", acodec = "mp4a", abr = 48)
        )
        // In-range m4a candidates: 96 (dist 32) and 160 (dist 32) — the
        // first minimal-distance one wins; both are valid per the rule, so
        // assert membership + range instead of an arbitrary tie-break.
        val picked = VideoAudioMuxPairing.pickAudioFormat(video, audios)
        assertNotNull(picked)
        assertEquals("m4a", picked.container)
        assertTrue(picked.abrKbps in 96..192)
    }

    @Test
    fun pickAudioFallsBackToHighestM4aThenHighestAny() {
        val video = format("v", MediaKind.VIDEO, acodec = "")
        val outOfRange = listOf(
            format("m4a256", MediaKind.AUDIO, container = "m4a", acodec = "mp4a", abr = 256),
            format("m4a64", MediaKind.AUDIO, container = "m4a", acodec = "mp4a", abr = 64),
            format("opus320", MediaKind.AUDIO, container = "webm", acodec = "opus", abr = 320)
        )
        assertEquals("m4a256", VideoAudioMuxPairing.pickAudioFormat(video, outOfRange)?.formatId)

        val noM4a = listOf(
            format("opus128", MediaKind.AUDIO, container = "webm", acodec = "opus", abr = 128),
            format("opus256", MediaKind.AUDIO, container = "webm", acodec = "opus", abr = 256)
        )
        assertEquals("opus256", VideoAudioMuxPairing.pickAudioFormat(video, noM4a)?.formatId)
    }

    @Test
    fun pickAudioNullWhenNoCandidatesOrNoMuxNeeded() {
        val video = format("v", MediaKind.VIDEO, acodec = "none")
        assertNull(VideoAudioMuxPairing.pickAudioFormat(video, emptyList()))
        assertNull(
            VideoAudioMuxPairing.pickAudioFormat(
                video,
                listOf(format("a", MediaKind.AUDIO, container = "m4a", acodec = "mp4a", abr = 128, downloadUrl = null))
            )
        )
        val muxed = format("v2", MediaKind.VIDEO, acodec = "mp4a.40.2")
        assertNull(
            VideoAudioMuxPairing.pickAudioFormat(
                muxed,
                listOf(format("a", MediaKind.AUDIO, container = "m4a", acodec = "mp4a", abr = 128))
            )
        )
    }

    @Test
    fun pairForUsesAllFormats() {
        val video = format("v", MediaKind.VIDEO, acodec = "none")
        val audio = format("a128", MediaKind.AUDIO, container = "m4a", acodec = "mp4a", abr = 128)
        val info = ExtractedMediaInfo(
            url = "https://www.youtube.com/watch?v=x",
            title = "t",
            allFormats = listOf(video, audio)
        )
        assertEquals("a128", VideoAudioMuxPairing.pairFor(info, video)?.formatId)
    }

    // -- DownloadTask serialization ----------------------------------------

    @Test
    fun downloadTaskRoundTripsNativeFields() {
        val task = DownloadTask(
            id = "t1",
            url = "https://www.youtube.com/watch?v=x",
            title = "Title",
            formatId = "137",
            formatLabel = "1080p",
            ytDlpSelector = "137",
            mediaKind = MediaKind.VIDEO,
            status = DownloadStatus.QUEUED,
            // Pin createdAt: its default is System.currentTimeMillis(), which
            // makes JSON round-trip equality time-dependent.
            createdAt = 1_700_000_000_000L,
            directUrl = "https://cdn.example.com/v.mp4",
            directHeadersJson = """{"User-Agent":["UA"],"Referer":["https://www.youtube.com/"]}""",
            pairedAudioUrl = "https://cdn.example.com/a.m4a",
            pairedAudioHeadersJson = """{"User-Agent":["UA"]}"""
        )
        val json = Json { ignoreUnknownKeys = true }
        val encoded = json.encodeToString(task)
        val decoded = json.decodeFromString<DownloadTask>(encoded)
        assertEquals(task, decoded)
        assertEquals("https://cdn.example.com/v.mp4", decoded.directUrl)
        assertEquals("https://cdn.example.com/a.m4a", decoded.pairedAudioUrl)
    }
}
