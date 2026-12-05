package com.snaptube.desktop

import com.snaptube.desktop.extractor.AbsentLegacyDelegate
import com.snaptube.desktop.extractor.AbsentMovieTvSniffer
import com.snaptube.desktop.extractor.DeezerExtractor
import com.snaptube.desktop.extractor.ExtractError
import com.snaptube.desktop.extractor.ExtractionException
import com.snaptube.desktop.extractor.GoogleVideoSearchExtractor
import com.snaptube.desktop.extractor.IndiaMovieProExtractor
import com.snaptube.desktop.extractor.LegacyBundleDelegate
import com.snaptube.desktop.extractor.LegacyExtractException
import com.snaptube.desktop.extractor.LegacyVideoExtractorDelegate
import com.snaptube.desktop.extractor.LocalBundleExtractor
import com.snaptube.desktop.extractor.MovieTvExtractor
import com.snaptube.desktop.extractor.MovieTvSniffer
import com.snaptube.desktop.extractor.MovieTvSnifferSemantics
import com.snaptube.desktop.extractor.OkRuExtractor
import com.snaptube.desktop.extractor.OtherSiteRegistryFactory
import com.snaptube.desktop.extractor.PageContext
import com.snaptube.desktop.extractor.PatternSiteExtractor
import com.snaptube.desktop.extractor.RedirectResolver
import com.snaptube.desktop.extractor.ShareGoogleExtractor
import com.snaptube.desktop.extractor.ShazamExtractor
import com.snaptube.desktop.extractor.SiteInjectCode
import com.snaptube.desktop.extractor.SiteInjectHelper
import com.snaptube.desktop.extractor.SitePageFetcher
import com.snaptube.desktop.extractor.SiteExtractor
import com.snaptube.desktop.extractor.SnaptubeDomainExtractor
import com.snaptube.desktop.extractor.SnifferCarrierExtractor
import com.snaptube.desktop.extractor.SpotifyExtractor
import com.snaptube.desktop.extractor.TidalExtractor
import com.snaptube.desktop.extractor.TikTokExtractor
import com.snaptube.desktop.extractor.VkExtractor
import com.snaptube.desktop.extractor.YMusicShimExtractor
import com.snaptube.desktop.extractor.YoVideoExtractor
import com.snaptube.desktop.extractor.remapBundleErrorCode
import com.snaptube.desktop.extractor.remapLegacyErrorCode
import com.snaptube.desktop.model.ExtractedMediaInfo
import kotlinx.coroutines.runBlocking
import java.io.IOException
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * Wave K8.1 — fixture tests for the 13 other-site extractors (doc 03):
 * host/path matching (positive + negative), the native legs against
 * recorded-shape fixtures, stub/marker/carrier behaviours, the o5c
 * adapter semantics, gate on/off registration and registry order.
 * NO live network: every fetch goes through a recording fake.
 */
class K81OtherSiteExtractorTests {

    private class RecordingFetcher(
        private val handler: (url: String) -> String
    ) : SitePageFetcher {
        val calls = mutableListOf<Pair<String, Map<String, String>>>()

        override suspend fun fetch(url: String, headers: Map<String, String>): String {
            calls += url to headers
            return handler(url)
        }
    }

    private class FakeYouTube : SiteExtractor {
        override val id = "youtube"
        val seenUrls = mutableListOf<String>()
        override fun hostMatches(url: String): Boolean =
            url.contains("youtube.com") || url.contains("youtu.be")
        override suspend fun extract(context: PageContext): ExtractedMediaInfo {
            seenUrls += context.url
            return ExtractedMediaInfo(url = context.url, title = "yt-result")
        }
    }

    private class FakeFacebook : SiteExtractor {
        override val id = "facebook"
        override fun hostMatches(url: String): Boolean = url.contains("facebook.com")
        override suspend fun extract(context: PageContext): ExtractedMediaInfo =
            ExtractedMediaInfo(url = context.url, title = "fb-result")
    }

    private fun ctx(url: String, extras: Map<String, String> = emptyMap()) =
        PageContext(url = url, extras = extras)

    // -----------------------------------------------------------------
    // SiteInjectCode + fh5 payload shape
    // -----------------------------------------------------------------

    @Test
    fun siteInjectCodeHasExactlyThe13Constants() {
        assertEquals(
            listOf(
                "COMMON", "COMMON_LEGACY", "FACEBOOK", "GENERAL", "INDIAMOVIEPRO",
                "LOCAL_BUNDLE", "OKRU", "SNAPTUBE", "SNIFF_VIDEO", "TIKTOK",
                "TWITTER", "VK", "YOUTUBE"
            ),
            SiteInjectCode.entries.map { it.name }
        )
    }

    @Test
    fun fh5PayloadShapeAssemblesCommonAndSiteBundle() {
        val provider = com.snaptube.desktop.extractor.InjectBundleProvider { code -> "B_${code.name}" }
        val helper = SiteInjectHelper(SiteInjectCode.VK, provider)
        assertEquals(
            "B_COMMON!(function(app){B_VK})(common)",
            helper.injectionSource()
        )
        assertTrue(helper.isJavaScriptControlled())
        val legacy = SiteInjectHelper(SiteInjectCode.VK, provider) { true }
        assertEquals(
            "B_COMMON_LEGACY!(function(app){B_VK})(common)",
            legacy.injectionSource()
        )
        // No bundle content on this host ⇒ no payload (honest absence).
        val absent = SiteInjectHelper(SiteInjectCode.VK)
        assertNull(absent.injectionSource())
        assertFalse(absent.isJavaScriptControlled())
        // Null code (meta-search group) ⇒ no payload either.
        assertNull(SiteInjectHelper(null, provider).injectionSource())
    }

    // -----------------------------------------------------------------
    // y9a pattern semantics
    // -----------------------------------------------------------------

    @Test
    fun y9aNullPatternsNeverMatch() {
        val tea = SnifferCarrierExtractor()
        assertFalse(tea.isUrlSupported("https://example.com/anything"))
        val h1d = YoVideoExtractor()
        assertFalse(h1d.isUrlSupported("https://yovideo.in/watch/1"))
    }

    @Test
    fun y9aFullMatchSemantics() {
        val vk = VkExtractor(RecordingFetcher { "" })
        assertTrue(vk.hostMatches("https://vk.com/video1_2"))
        assertTrue(vk.hostMatches("https://m.vk.com/video1_2"))
        // Exact-host patterns: subdomains do NOT match.
        assertFalse(vk.hostMatches("https://www.vk.com/video1_2"))
        assertFalse(vk.hostMatches("https://notvk.com/video1_2"))
        assertTrue(vk.isUrlSupported("https://vk.com/video123_456"))
        assertTrue(vk.isUrlSupported("https://vk.com/wall-12_34"))
        assertTrue(vk.isUrlSupported("https://vk.com/video_ext.php?oid=1"))
        assertTrue(vk.isUrlSupported("https://vk.com/song.mp3"))
        assertFalse(vk.isUrlSupported("https://vk.com/feed"))
        assertFalse(vk.isUrlSupported("https://vk.com/video"))
    }

    // -----------------------------------------------------------------
    // o5c adapter semantics (TikTok / Twitter)
    // -----------------------------------------------------------------

    private class FakeLegacyDelegate(
        override val siteHosts: List<String>,
        private val behaviour: (String, Map<String, String>) -> ExtractedMediaInfo
    ) : LegacyVideoExtractorDelegate {
        var lastExtras: Map<String, String>? = null
        override suspend fun extract(
            uri: String,
            extras: Map<String, String>
        ): ExtractedMediaInfo {
            lastExtras = extras
            return behaviour(uri, extras)
        }
    }

    @Test
    fun o5cAdapterCopiesExtrasAndAddsMultiParseFlag() = runBlocking {
        val delegate = FakeLegacyDelegate(listOf("tiktok.com")) { uri, _ ->
            ExtractedMediaInfo(url = uri, title = "legacy-result")
        }
        val tiktok = TikTokExtractor(delegate, jsVideoMultiParseEnabled = { true })
        assertTrue(tiktok.hostMatches("https://www.tiktok.com/@a/video/1"))
        assertTrue(tiktok.hostMatches("https://tiktok.com/@a/video/1"))
        assertFalse(tiktok.hostMatches("https://example.com/@a/video/1"))
        val info = tiktok.extract(ctx("https://www.tiktok.com/@a/video/1", mapOf("k" to "v")))
        assertEquals("legacy-result", info.title)
        assertEquals("v", delegate.lastExtras?.get("k"))
        assertEquals("true", delegate.lastExtras?.get("enable_js_video_multi_parse"))
    }

    @Test
    fun o5cErrorMappingPassesCodesThroughAndRemapsIoCause() = runBlocking {
        fun extractorWith(error: LegacyExtractException) = TikTokExtractor(
            FakeLegacyDelegate(listOf("tiktok.com")) { _, _ -> throw error }
        )
        val passthrough = assertFailsWith<ExtractionException> {
            extractorWith(LegacyExtractException(7, "seven"))
                .extract(ctx("https://tiktok.com/x"))
        }
        assertEquals(7, passthrough.code)
        val ioRemap = assertFailsWith<ExtractionException> {
            extractorWith(LegacyExtractException(7, "io", IOException("down")))
                .extract(ctx("https://tiktok.com/x"))
        }
        assertEquals(ExtractionException.ERR_NETWORK_IO_EXCEPTION, ioRemap.code)
        val negative = assertFailsWith<ExtractionException> {
            extractorWith(LegacyExtractException(-5, "neg"))
                .extract(ctx("https://tiktok.com/x"))
        }
        assertEquals(0, negative.code)
        // The pure remap functions pin the same rules directly.
        assertEquals(14, remapLegacyErrorCode(LegacyExtractException(3, "x", IOException())))
        assertEquals(3, remapLegacyErrorCode(LegacyExtractException(3, "x")))
    }

    @Test
    fun absentLegacyDelegateClaimsNothingAndFailsHonestly() = runBlocking {
        val tiktok = TikTokExtractor()
        assertFalse(tiktok.hostMatches("https://www.tiktok.com/@a/video/1"))
        val e = assertFailsWith<ExtractionException> {
            tiktok.extract(ctx("https://www.tiktok.com/@a/video/1"))
        }
        assertEquals(ExtractError.NOT_SUPPORTED, e.error)
        assertTrue(e.message!!.contains("unrecovered"))
    }

    // -----------------------------------------------------------------
    // jw5 LOCAL_BUNDLE
    // -----------------------------------------------------------------

    @Test
    fun jw5RemapPreserves100PlusAnd12() {
        assertEquals(12, remapBundleErrorCode(LegacyExtractException(12, "x", IOException())))
        assertEquals(150, remapBundleErrorCode(LegacyExtractException(150, "x", IOException())))
        assertEquals(14, remapBundleErrorCode(LegacyExtractException(50, "x", IOException())))
        assertEquals(50, remapBundleErrorCode(LegacyExtractException(50, "x")))
    }

    @Test
    fun jw5CookieSeedMarkers() {
        assertTrue(LocalBundleExtractor.needsCookieSeed("https://www.instagram.com/p/1"))
        assertTrue(LocalBundleExtractor.needsCookieSeed("https://x.com/home"))
        assertTrue(LocalBundleExtractor.needsCookieSeed("https://animeflv.net/ver/x"))
        assertFalse(LocalBundleExtractor.needsCookieSeed("https://example.com/x.com"))
        assertFalse(LocalBundleExtractor.needsCookieSeed("https://youtube.com/watch?v=1"))
    }

    @Test
    fun jw5MatchingDelegatesToBundleRules() = runBlocking {
        val delegate = object : LegacyBundleDelegate {
            override fun hostMatches(url: String) = url.contains("instagram.com")
            override fun isUrlSupported(url: String) = url.contains("/p/")
            override suspend fun extract(
                url: String,
                extras: Map<String, String>
            ): ExtractedMediaInfo = ExtractedMediaInfo(url = url, title = "bundle-result")
        }
        val jw5 = LocalBundleExtractor(delegate)
        assertTrue(jw5.hostMatches("https://www.instagram.com/p/1"))
        assertFalse(jw5.hostMatches("https://example.com/p/1"))
        assertTrue(jw5.isUrlSupported("https://www.instagram.com/p/1"))
        assertEquals(
            "bundle-result",
            jw5.extract(ctx("https://www.instagram.com/p/1")).title
        )
        // The shipped (absent) bundle claims nothing.
        assertFalse(LocalBundleExtractor().hostMatches("https://www.instagram.com/p/1"))
    }

    // -----------------------------------------------------------------
    // Stubs / marker / carrier
    // -----------------------------------------------------------------

    @Test
    fun h1dYoVideoThrowsNotSupported() = runBlocking {
        val h1d = YoVideoExtractor()
        assertTrue(h1d.hostMatches("https://yovideo.in/watch/1"))
        assertTrue(h1d.hostMatches("https://www.yevideo.com/watch/1"))
        assertFalse(h1d.hostMatches("https://yovideo.in.evil.com/watch/1"))
        val e = assertFailsWith<ExtractionException> { h1d.extract(ctx("https://yovideo.in/watch/1")) }
        assertEquals(ExtractError.NOT_SUPPORTED, e.error)
    }

    @Test
    fun ycaMarkerSemantics() = runBlocking {
        val yca = SnaptubeDomainExtractor()
        assertTrue(yca.hostMatches("https://www.snaptubeapp.com/page"))
        assertTrue(yca.hostMatches("https://getsnap.link/abc"))
        assertTrue(yca.hostMatches("https://100.64.5.23/home"))
        // The JS-bridge marker matches ANY url carrying it.
        assertTrue(yca.hostMatches("https://example.com/?needSnaptubeJsBridge=true"))
        assertFalse(yca.hostMatches("https://example.com/"))
        // isUrlSupported is always false for the marker.
        assertFalse(yca.isUrlSupported("https://www.snaptubeapp.com/page"))
        val e = assertFailsWith<ExtractionException> {
            yca.extract(ctx("https://www.snaptubeapp.com/page"))
        }
        assertEquals(ExtractError.NOT_SUPPORTED, e.error)
    }

    @Test
    fun s65IndiaMovieProReturnsNull() = runBlocking {
        val s65 = IndiaMovieProExtractor()
        assertTrue(s65.hostMatches("https://www.indianmoviepro.com/movie.html"))
        assertFalse(s65.hostMatches("https://indianmoviepro.com/movie.html"))
        assertTrue(s65.isUrlSupported("https://www.indianmoviepro.com/movie.html"))
        assertFalse(s65.isUrlSupported("https://www.indianmoviepro.com/movie.htm"))
        // The original returns null; the typed port pins that exactly.
        assertNull(s65.extractOrNull(ctx("https://www.indianmoviepro.com/movie.html")))
        val e = assertFailsWith<ExtractionException> {
            s65.extract(ctx("https://www.indianmoviepro.com/movie.html"))
        }
        assertEquals(ExtractError.NOT_SUPPORTED, e.error)
        assertTrue(e.message!!.contains("returns null"))
    }

    @Test
    fun teaSnifferCarrierSemantics() = runBlocking {
        val tea = SnifferCarrierExtractor()
        assertTrue(tea.hostMatches(SnifferCarrierExtractor.DETECT_VIDEO_URL))
        assertFalse(tea.hostMatches("https://example.com/static/js/detect-video-v2.js"))
        assertFalse(tea.hostMatches(SnifferCarrierExtractor.DETECT_VIDEO_URL + "?x=1"))
        val e = assertFailsWith<ExtractionException> {
            tea.extract(ctx(SnifferCarrierExtractor.DETECT_VIDEO_URL))
        }
        assertEquals(ExtractionException.ERR_UNSUPPORTED_OPERATION, e.code)
    }

    // -----------------------------------------------------------------
    // VK native leg
    // -----------------------------------------------------------------

    private val vkPage = """
        <html><body>
        <div class="vv_summary">My VK Video</div>
        <video poster="https://cdn.example/poster.jpg">
          <source src="https://cdn.example/movie.720.mp4" type="video/mp4">
          <source src="https://cdn.example/movie.360.mp4" type="video/mp4">
          <source src="https://cdn.example/movie.webm" type="video/webm">
        </video>
        </body></html>
    """.trimIndent()

    @Test
    fun vkNativeLegParsesVideoSourcesPosterAndQuality() = runBlocking {
        val fetcher = RecordingFetcher { vkPage }
        val vk = VkExtractor(fetcher)
        val info = vk.extract(ctx("https://vk.com/video123_456", mapOf("userAgent" to "TestUA")))
        assertEquals("My VK Video", info.title)
        assertEquals("https://cdn.example/poster.jpg", info.thumbnailUrl)
        assertEquals(2, info.allFormats.size)
        assertEquals("720P", info.allFormats[0].title)
        assertEquals(720, info.allFormats[0].height)
        assertEquals("https://cdn.example/movie.720.mp4", info.allFormats[0].downloadUrl)
        assertEquals("360P", info.allFormats[1].title)
        assertEquals("TestUA", fetcher.calls.single().second["User-Agent"])
        assertEquals("720P", VkExtractor.qualityOf("https://x/v.720.mp4"))
        assertNull(VkExtractor.qualityOf("https://x/v.mp4"))
    }

    @Test
    fun vkSpecialCaseIdPathParsesDataParam() = runBlocking {
        val vk = VkExtractor(RecordingFetcher { error("must not fetch") })
        val data = "%7B%22title%22%3A%22Special%22%2C%22file%22%3A%22https%3A%2F%2Fcdn.example%2Fs.mp4%22%7D"
        val url = "https://vk.com/video_ext.php?data=$data&ref=${VkExtractor.SPECIAL_CASE_ID}"
        val info = vk.extract(ctx(url))
        assertEquals("Special", info.title)
        assertEquals("https://cdn.example/s.mp4", info.allFormats.single().downloadUrl)
    }

    // -----------------------------------------------------------------
    // OK.ru native leg
    // -----------------------------------------------------------------

    private fun jsonString(s: String): String =
        "\"" + s.replace("\\", "\\\\").replace("\"", "\\\"") + "\""

    private fun okEmbedHtml(metadataJson: String): String {
        val optionsJson = "{\"flashvars\":{\"metadata\":${jsonString(metadataJson)}}}"
        // Full HTML-attribute escaping, as the served page carries it.
        val attr = optionsJson.replace("&", "&amp;").replace("\"", "&quot;")
            .replace("<", "&lt;").replace(">", "&gt;")
        return "<html><body><div data-module=\"OKVideo\" data-options=\"$attr\"></div></body></html>"
    }

    @Test
    fun okRuDashMpdParse() = runBlocking {
        val mpd = "<MPD><Period><AdaptationSet>" +
            "<Representation height=\"720\" mimeType=\"video/mp4\">" +
            "<BaseURL>https://cdn.example/720.mp4</BaseURL></Representation>" +
            "<Representation height=\"360\" mimeType=\"video/mp4\">" +
            "<BaseURL>https://cdn.example/360.mp4</BaseURL></Representation>" +
            "</AdaptationSet></Period></MPD>"
        val metadata = "{\"movie\":{\"title\":\"OK Movie\",\"duration\":\"95\"," +
            "\"poster\":\"https://cdn.example/p.jpg\"},\"metadataEmbedded\":${jsonString(mpd)}}"
        val fetcher = RecordingFetcher { okEmbedHtml(metadata) }
        val ok = OkRuExtractor(fetcher)
        val info = ok.extract(ctx("https://ok.ru/video/12345"))
        assertEquals("https://ok.ru/videoembed/12345", fetcher.calls.single().first)
        assertEquals("OK Movie", info.title)
        assertEquals(95L, info.durationSec)
        assertEquals("https://cdn.example/p.jpg", info.thumbnailUrl)
        assertEquals(2, info.allFormats.size)
        assertEquals("720 P", info.allFormats[0].title)
        assertEquals(720, info.allFormats[0].height)
        assertEquals("mp4", info.allFormats[0].container)
        assertEquals("https://cdn.example/720.mp4", info.allFormats[0].downloadUrl)
        assertEquals("360 P", info.allFormats[1].title)
    }

    @Test
    fun okRuVideosArrayFallbackAndUrlMatcherFailure() = runBlocking {
        val ok = OkRuExtractor(RecordingFetcher { "" })
        val metadata = parseTestJson(
            "{\"movie\":{\"title\":\"V\"},\"videos\":[" +
                "{\"url\":\"https://cdn.example/a.mp4\",\"name\":\"hd\"}," +
                "{\"url\":\"https://cdn.example/b.mp4\"}]}"
        )
        val info = ok.parseMetadata("https://ok.ru/videoembed/1", metadata)
        assertEquals(2, info.allFormats.size)
        assertEquals("HD", info.allFormats[0].title)
        assertEquals("MP4", info.allFormats[1].title)
        val e = assertFailsWith<ExtractionException> {
            ok.extract(ctx("https://ok.ru/topic/123"))
        }
        assertTrue(e.message!!.contains("url matcher failed."))
        // Host/path matching.
        assertTrue(ok.hostMatches("https://ok.ru/video/123"))
        assertTrue(ok.isUrlSupported("https://ok.ru/video/123"))
        assertTrue(ok.isUrlSupported("https://ok.ru/dk?st.mvId=123"))
        assertFalse(ok.isUrlSupported("https://ok.ru/video/abc"))
    }

    private fun parseTestJson(text: String) =
        kotlinx.serialization.json.Json.parseToJsonElement(text)
            .let { it as kotlinx.serialization.json.JsonObject }

    // -----------------------------------------------------------------
    // Meta-search group: Shazam / Spotify / Deezer / Tidal
    // -----------------------------------------------------------------

    @Test
    fun shazamAmpDiscoveryFetchShapeAndParse() = runBlocking {
        val fetcher = RecordingFetcher {
            "{\"title\":\"Song\",\"subtitle\":\"Artist\",\"share\":{\"image\":\"https://img/c.jpg\"}}"
        }
        val shazam = ShazamExtractor(fetcher)
        assertTrue(shazam.hostMatches("https://www.shazam.com/track/12345"))
        assertTrue(shazam.hostMatches("https://shazam.com/song/678"))
        assertFalse(shazam.hostMatches("https://notshazam.com/track/1"))
        assertTrue(shazam.isUrlSupported("https://www.shazam.com/track/12345"))
        assertFalse(shazam.isUrlSupported("https://www.shazam.com/artist/1"))
        val info = shazam.extract(ctx("https://www.shazam.com/track/12345"))
        assertEquals("Song", info.title)
        assertEquals("Artist", info.channelName)
        assertEquals("https://img/c.jpg", info.thumbnailUrl)
        assertEquals("track_api", info.extractorType)
        val (url, headers) = fetcher.calls.single()
        assertEquals(
            "https://amp.shazam.com/discovery/v5/en/SG/web/-/track/12345", url
        )
        assertEquals("bytes=0-131071", headers["Range"])
        assertEquals("Dalvik/2.1.0 (Linux; U; Android 10)", headers["User-Agent"])
    }

    @Test
    fun shazamPageMetaFallback() = runBlocking {
        val page = "<html><head>" +
            "<meta property=\"og:title\" content=\"The Artist - The Song: Shazam\">" +
            "<meta property=\"og:image\" content=\"https://img/p.jpg\">" +
            "</head></html>"
        val fetcher = RecordingFetcher { url -> if (url.contains("amp.shazam.com")) "" else page }
        val info = ShazamExtractor(fetcher).extract(ctx("https://www.shazam.com/song/777"))
        assertEquals("The Song", info.title)
        assertEquals("The Artist", info.channelName)
        assertEquals("https://img/p.jpg", info.thumbnailUrl)
        assertEquals("document_meta", info.extractorType)
    }

    @Test
    fun spotifyPageMetaAndOembedFallbackAndShowUnsupported() = runBlocking {
        val page = "<html><head>" +
            "<meta property=\"og:title\" content=\"My Song – Spotify\">" +
            "<meta name=\"music:musician_description\" content=\"My Artist\">" +
            "<meta property=\"og:image\" content=\"https://img/s.jpg\">" +
            "</head></html>"
        val spotify = SpotifyExtractor(RecordingFetcher { page })
        assertTrue(spotify.hostMatches("https://open.spotify.com/track/abc"))
        assertTrue(spotify.hostMatches("https://spotify.link/xyz"))
        assertFalse(spotify.hostMatches("https://spotify.com.evil.com/track/abc"))
        val info = spotify.extract(ctx("https://open.spotify.com/track/abc"))
        assertEquals("My Song", info.title)
        assertEquals("My Artist", info.channelName)
        assertEquals("document_meta", info.extractorType)

        val oembed = SpotifyExtractor(RecordingFetcher { url ->
            if (url.contains("oembed")) {
                "{\"title\":\"Oth Song\",\"thumbnail_url\":\"https://img/o.jpg\"}"
            } else {
                ""
            }
        })
        val info2 = oembed.extract(ctx("https://open.spotify.com/track/abc"))
        assertEquals("Oth Song", info2.title)
        assertEquals("oembed", info2.extractorType)

        val show = SpotifyExtractor(RecordingFetcher { "" })
        val e = assertFailsWith<ExtractionException> {
            show.extract(ctx("https://open.spotify.com/show/abc"))
        }
        assertEquals(ExtractionException.ERR_PARSE, e.code)
        assertTrue(e.message!!.contains("show is unsupported"))
    }

    @Test
    fun deezerApiPerTypeParse() = runBlocking {
        val track = DeezerExtractor(RecordingFetcher {
            "{\"type\":\"track\",\"title\":\"T\",\"contributors\":[" +
                "{\"name\":\"A1\"},{\"name\":\"A2\"}],\"album\":{\"cover\":\"https://c.jpg\"}}"
        })
        assertTrue(track.hostMatches("https://www.deezer.com/track/123"))
        assertTrue(track.isUrlSupported("https://www.deezer.com/track/123"))
        assertTrue(track.isUrlSupported("https://link.deezer.com/s/abc123"))
        assertFalse(track.isUrlSupported("https://www.deezer.com/us/"))
        val info = track.extract(ctx("https://www.deezer.com/track/123"))
        assertEquals("T", info.title)
        assertEquals("A1,A2", info.channelName)
        assertEquals("https://c.jpg", info.thumbnailUrl)
        assertEquals("track", info.extractorType)

        val album = DeezerExtractor(RecordingFetcher {
            "{\"type\":\"album\",\"title\":\"AL\",\"cover_medium\":\"https://cm.jpg\"," +
                "\"artist\":{\"name\":\"AA\"}}"
        })
        val albumInfo = album.extract(ctx("https://www.deezer.com/album/9"))
        assertEquals("https://cm.jpg", albumInfo.thumbnailUrl)
        assertEquals("AA", albumInfo.channelName)

        val bad = DeezerExtractor(RecordingFetcher { "{\"type\":\"radio\"}" })
        val e = assertFailsWith<ExtractionException> {
            bad.extract(ctx("https://www.deezer.com/track/1"))
        }
        assertTrue(e.message!!.contains("unsupported type: radio"))
        val badPath = assertFailsWith<ExtractionException> {
            track.extract(ctx("https://www.deezer.com/us/"))
        }
        assertEquals(ExtractionException.ERR_ILLEGAL_ARGUMENT, badPath.code)
    }

    @Test
    fun tidalApiUrlShapeTokenAndCover() = runBlocking {
        val fetcher = RecordingFetcher {
            "{\"title\":\"TT\",\"artists\":[{\"name\":\"TA\"}]," +
                "\"album\":{\"cover\":\"123e4567-e89b-12d3-a456-426614174000\"}}"
        }
        val tidal = TidalExtractor(fetcher)
        assertTrue(tidal.hostMatches("https://tidal.com/track/abc-1"))
        assertTrue(tidal.isUrlSupported("https://tidal.com/track/abc-1"))
        assertFalse(tidal.isUrlSupported("https://tidal.com/browse"))
        val info = tidal.extract(ctx("https://tidal.com/track/abc-1"))
        assertEquals("TT", info.title)
        assertEquals("TA", info.channelName)
        assertEquals(
            "https://resources.tidal.com/images/123e4567/e89b/12d3/a456/426614174000/320x320.jpg",
            info.thumbnailUrl
        )
        val (url, headers) = fetcher.calls.single()
        assertEquals(
            "https://tidal.com/v1/tracks/abc-1?countryCode=US&locale=en_US&deviceType=BROWSER",
            url
        )
        assertEquals(TidalExtractor.TIDAL_TOKEN, headers["x-tidal-token"])
        assertEquals("application/json", headers["Accept"])
        assertEquals(
            "https://api.tidal.com/v2/upload/open/items/shares/xyz",
            tidal.apiUrlFor("upload", "xyz")
        )
        assertTrue(
            tidal.apiUrlFor("artist", "42")
                .startsWith("https://tidal.com/v2/artist/42?")
        )
        assertTrue(tidal.apiUrlFor("artist", "42").endsWith("&platform=WEB"))
    }

    // -----------------------------------------------------------------
    // ef4 / c1d / ff4 re-dispatch
    // -----------------------------------------------------------------

    @Test
    fun ef4VidInUrlRedispatchesToYouTube() = runBlocking {
        val youtube = FakeYouTube()
        val ef4 = GoogleVideoSearchExtractor(youtube, RecordingFetcher { error("no fetch") })
        assertTrue(ef4.hostMatches("https://www.google.com/search?q=x"))
        assertFalse(ef4.hostMatches("https://maps.google.com/search?q=x"))
        assertTrue(ef4.isUrlSupported("https://www.google.com/search?q=cats&ibp=video&x=1"))
        val info = ef4.extract(ctx("https://www.google.com/search?q=x&ibp=video&vid:abc123,zzz"))
        assertEquals("yt-result", info.title)
        assertEquals(
            listOf("https://www.youtube.com/watch?v=abc123"), youtube.seenUrls
        )
    }

    @Test
    fun ef4ScrapeDataCurlAndUnsupportedSite() = runBlocking {
        val youtube = FakeYouTube()
        val page = "<html><body><div data-curl=\"https://www.youtube.com/watch?v=zz9\"></div></body></html>"
        val ef4 = GoogleVideoSearchExtractor(youtube, RecordingFetcher { page })
        val info = ef4.extract(ctx("https://www.google.com/search?ibp=video&q=cats"))
        assertEquals("yt-result", info.title)
        assertEquals(listOf("https://www.youtube.com/watch?v=zz9"), youtube.seenUrls)

        val bad = GoogleVideoSearchExtractor(
            FakeYouTube(),
            RecordingFetcher { "<div data-curl=\"https://vimeo.com/1\"></div>" }
        )
        val e = assertFailsWith<ExtractionException> {
            bad.extract(ctx("https://www.google.com/search?ibp=video&q=cats"))
        }
        assertTrue(e.message!!.contains("site unsupported: https://vimeo.com/1"))
    }

    @Test
    fun c1dYMusicShimConvertsWatchUrl() = runBlocking {
        val youtube = FakeYouTube()
        val c1d = YMusicShimExtractor(youtube)
        assertTrue(c1d.hostMatches("https://ymusicapp.com/watch?v=abc"))
        assertTrue(c1d.hostMatches("https://www.ymusicapp.com/home"))
        assertFalse(c1d.hostMatches("https://ymusicapp.com.evil.com/watch?v=abc"))
        val info = c1d.extract(ctx("https://www.ymusicapp.com/watch?foo=1&v=vid9"))
        assertEquals("yt-result", info.title)
        assertEquals(listOf("https://www.youtube.com/watch?v=vid9"), youtube.seenUrls)
        val e = assertFailsWith<ExtractionException> {
            c1d.extract(ctx("https://ymusicapp.com/home"))
        }
        assertEquals(ExtractionException.ERR_INVALID_URL, e.code)
        assertTrue(e.message!!.contains("youtube video id not found"))
    }

    @Test
    fun ff4ShareGoogleResolveRedispatchAndRouteFallback() = runBlocking {
        val youtube = FakeYouTube()
        val registry = com.snaptube.desktop.extractor.ExtractorRegistry(listOf(youtube))
        val ff4 = ShareGoogleExtractor(
            redispatch = { url, context ->
                if (registry.find(url) != null) registry.extract(context.copy(url = url)) else null
            },
            resolver = RedirectResolver { "https://www.youtube.com/watch?v=abc" }
        )
        assertTrue(ff4.hostMatches("https://share.google/AbC123"))
        assertTrue(ff4.isUrlSupported("https://share.google/AbC123"))
        assertFalse(ff4.isUrlSupported("https://share.google/a/b"))
        val info = ff4.extract(ctx("https://share.google/AbC123"))
        assertEquals("yt-result", info.title)

        val unrouted = ShareGoogleExtractor(
            redispatch = { _, _ -> null },
            resolver = RedirectResolver { "https://example.com/page" }
        )
        val route = unrouted.extract(ctx("https://share.google/AbC123"))
        assertEquals("https://example.com/page", route.title)
        val format = route.allFormats.single()
        assertEquals("route", format.formatId)
        assertEquals("ROUTE", format.title)
        assertEquals("text/plain", format.mimeType)
        assertEquals("https://example.com/page", format.downloadUrl)

        val unresolved = ShareGoogleExtractor(
            redispatch = { _, _ -> null },
            resolver = RedirectResolver { null }
        )
        val e = assertFailsWith<ExtractionException> {
            unresolved.extract(ctx("https://share.google/AbC123"))
        }
        assertEquals(ExtractionException.ERR_INVALID_URL, e.code)
        assertTrue(e.message!!.contains("redirect url fail"))
    }

    // -----------------------------------------------------------------
    // Movie/TV (d37/t27)
    // -----------------------------------------------------------------

    @Test
    fun movieTvStrategiesAndSnifferSemantics() = runBlocking {
        val mt = MovieTvExtractor()
        assertTrue(mt.hostMatches("https://www.asd.pics/movie/1"))
        assertTrue(mt.hostMatches("https://filmes.cimawbas.tv/x"))
        assertTrue(mt.hostMatches("https://redecanais.example/watch"))
        assertFalse(mt.hostMatches("https://example.com/movie/1"))

        // Intercept strategy.
        val intercept = mt.extract(
            ctx(
                "https://www.asd.pics/movie/1",
                mapOf(
                    MovieTvExtractor.EXTRA_REQUEST_URL to "https://cdn.example/m.mp4",
                    "Referer" to "https://www.asd.pics/movie/1"
                )
            )
        )
        assertEquals(MovieTvExtractor.EXTRACTOR_TYPE_INTERCEPT, intercept.extractorType)
        assertEquals("video/mp4", intercept.allFormats.single().mimeType)
        assertTrue(
            intercept.allFormats.single().headers.containsKey("Accept-Language")
        )

        // Partial strategy.
        val partial = mt.extract(
            ctx(
                "https://www.asd.pics/movie/1",
                mapOf(MovieTvExtractor.EXTRA_OPEN_BROWSER_TO_DOWNLOAD to "true")
            )
        )
        assertEquals(MovieTvExtractor.EXTRACTOR_TYPE_PARTIAL, partial.extractorType)
        assertEquals("ts", partial.allFormats.single().container)

        // BG-web strategy with a working sniffer seam.
        val sniffing = MovieTvExtractor(
            MovieTvSniffer {
                com.snaptube.desktop.extractor.SniffResult(
                    "https://cdn.example/f.mp4", mapOf("Referer" to "https://www.asd.pics/"), null
                )
            }
        )
        val bg = sniffing.extract(ctx("https://www.asd.pics/movie/1"))
        assertEquals(MovieTvExtractor.EXTRACTOR_TYPE_BG_WEB, bg.extractorType)
        assertEquals("https://cdn.example/f.mp4", bg.directPlayUrl)

        // Absent sniffer: t27's no-result failure, verbatim.
        val e = assertFailsWith<ExtractionException> {
            mt.extract(ctx("https://www.asd.pics/movie/1"))
        }
        assertTrue(e.message!!.contains("sniff finished without result"))
        assertEquals("sniff timeout after 10s", MovieTvSnifferSemantics.TIMEOUT_MESSAGE)
        assertEquals(
            "sniff request forbidden, statusCode=403",
            MovieTvSnifferSemantics.FORBIDDEN_MESSAGE
        )
        assertEquals(10L, MovieTvSnifferSemantics.TIMEOUT_SECONDS)
    }

    // -----------------------------------------------------------------
    // Registry order + gates
    // -----------------------------------------------------------------

    private fun factoryIds(meta: Boolean, movie: Boolean): List<String> =
        OtherSiteRegistryFactory.build(
            youtube = FakeYouTube(),
            facebook = FakeFacebook(),
            fetcher = RecordingFetcher { "" },
            metaSearchEnabled = meta,
            movieTvEnabled = movie
        ).map { it.id }

    @Test
    fun registryOrderMatchesPluginProvider() {
        assertEquals(
            listOf(
                "youtube", "facebook", "tiktok", "local_bundle", "yovideo",
                "snaptube", "vk", "okru", "indiamoviepro", "google_video_search",
                "ymusic", "share_google", "sniff_video", "twitter"
            ),
            factoryIds(meta = false, movie = false)
        )
        assertEquals(
            listOf(
                "youtube", "facebook", "tiktok", "local_bundle",
                "shazam", "spotify", "deezer", "tidal",
                "yovideo", "snaptube", "vk", "okru", "indiamoviepro",
                "google_video_search", "ymusic", "share_google", "sniff_video",
                "twitter", "movietv"
            ),
            factoryIds(meta = true, movie = true)
        )
        // Each gate opens independently.
        assertTrue("shazam" in factoryIds(meta = true, movie = false))
        assertFalse("movietv" in factoryIds(meta = true, movie = false))
        assertTrue("movietv" in factoryIds(meta = false, movie = true))
        assertFalse("shazam" in factoryIds(meta = false, movie = true))
    }

    @Test
    fun registryDispatchReachesNativeExtractors() {
        val registry = com.snaptube.desktop.extractor.ExtractorRegistry(
            OtherSiteRegistryFactory.build(
                youtube = FakeYouTube(),
                facebook = FakeFacebook(),
                fetcher = RecordingFetcher { "" }
            )
        )
        assertEquals("vk", registry.find("https://vk.com/video1_2")?.id)
        assertEquals("okru", registry.find("https://ok.ru/video/123")?.id)
        assertEquals("yovideo", registry.find("https://yovideo.in/watch/1")?.id)
        assertEquals(
            "google_video_search",
            registry.find("https://www.google.com/search?q=x")?.id
        )
        assertEquals(
            "sniff_video",
            registry.find(SnifferCarrierExtractor.DETECT_VIDEO_URL)?.id
        )
        // Gates off by default: meta-search sites are not claimed.
        assertNull(registry.find("https://www.shazam.com/track/123"))
        assertNull(registry.find("https://open.spotify.com/track/abc"))
    }
}
