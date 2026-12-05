package com.snaptube.desktop

import com.snaptube.desktop.engine.YtDlpService
import com.snaptube.desktop.extractor.BackgroundWebBridge
import com.snaptube.desktop.extractor.BackgroundWebExtractionScript
import com.snaptube.desktop.extractor.BrowseResponseV2
import com.snaptube.desktop.extractor.ClientSettingsType
import com.snaptube.desktop.extractor.DataEngineDispatch
import com.snaptube.desktop.extractor.DataEngineKind
import com.snaptube.desktop.extractor.ExtractError
import com.snaptube.desktop.extractor.ExtractionException
import com.snaptube.desktop.extractor.FacebookBackgroundWebProvider
import com.snaptube.desktop.extractor.PageContext
import com.snaptube.desktop.extractor.ScrapedClientSettings
import com.snaptube.desktop.extractor.UnavailableBackgroundWebBridge
import com.snaptube.desktop.extractor.YouTubeDataAdapterClient
import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.client.request.HttpRequestData
import io.ktor.http.HttpStatusCode
import kotlinx.coroutines.runBlocking
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertNotNull
import kotlin.test.assertTrue

/**
 * Wave K8.3 — G5 (engine dispatch as real request shapes + the
 * BrowseResponseV2 top-level codec) and G9 (Facebook background-web
 * provider against a fake bridge + the shipped service wiring).
 */
class K83EngineAndFacebookTests {

    private fun bytes(vararg v: Int): ByteArray = ByteArray(v.size) { v[it].toByte() }

    private fun settings(type: ClientSettingsType) = ScrapedClientSettings(
        clientName = "WEB", clientVersion = "2.0", innertubeApiKey = "KEY",
        visitorData = "", gl = "", hl = "", type = type
    )

    // ------------------------------------------------------------ G5 dispatch

    @Test
    fun enginePlansCarryRecoveredEndpointShapes() {
        val web = DataEngineDispatch.planFor(settings(ClientSettingsType.DESKTOP), "browse")
        assertEquals(DataEngineKind.WEB, web.engine)
        assertEquals(
            "https://www.youtube.com/youtubei/v1/browse?key=KEY&prettyPrint=false", web.url
        )
        assertEquals(ScrapedClientSettings.DESKTOP_USER_AGENT, web.userAgent)

        val chart = DataEngineDispatch.planFor(settings(ClientSettingsType.CHART), "browse")
        assertEquals(DataEngineKind.CHART, chart.engine)
        assertEquals("https://charts.youtube.com/youtubei/v1/browse?alt=json", chart.url)

        val music = DataEngineDispatch.planFor(settings(ClientSettingsType.DESKTOP_MUSIC), "browse")
        assertEquals("https://music.youtube.com/youtubei/v1/browse", music.url)

        val mobile = DataEngineDispatch.planFor(settings(ClientSettingsType.MOBILE), "browse")
        assertEquals(DataEngineKind.MOBILE, mobile.engine)
        assertEquals(ScrapedClientSettings.IPHONE_USER_AGENT, mobile.userAgent)
        // No mobile-specific InnerTube host is evidenced: getUrl's shape stands.
        assertEquals(
            "https://www.youtube.com/youtubei/v1/browse?key=KEY&prettyPrint=false", mobile.url
        )

        // Specialised engines fall back to getUrl for non-browse paths
        // (their endpoint literals are browse-only in the evidence).
        val chartNext = DataEngineDispatch.planFor(settings(ClientSettingsType.CHART), "next")
        assertEquals(
            "https://www.youtube.com/youtubei/v1/next?key=KEY&prettyPrint=false", chartNext.url
        )
    }

    @Test
    fun scrapeUsesPerTypeUrlAndUa() = runBlocking {
        val seen = mutableListOf<HttpRequestData>()
        val engine = MockEngine { request ->
            seen += request
            respond(
                content = """<html>"INNERTUBE_API_KEY":"k1","VISITOR_DATA":"v"</html>""",
                status = HttpStatusCode.OK
            )
        }
        val client = YouTubeDataAdapterClient(HttpClient(engine))
        val mobile = client.scrapeClientSettings(ClientSettingsType.MOBILE)
        assertEquals(ClientSettingsType.MOBILE, mobile.type)
        // Mobile types scrape www.youtube.com too (getClientWebUrl), but
        // with the IPHONE UA (the SessionStore rule).
        assertEquals(ScrapedClientSettings.IPHONE_USER_AGENT, seen.single().headers["User-Agent"])
        val chart = client.scrapeClientSettings(ClientSettingsType.CHART)
        assertEquals(ClientSettingsType.CHART, chart.type)
        assertTrue(seen[1].url.toString().startsWith("https://charts.youtube.com"))
        assertEquals(ScrapedClientSettings.DESKTOP_USER_AGENT, seen[1].headers["User-Agent"])
    }

    @Test
    fun chartBrowsePostsToChartsEndpoint() = runBlocking {
        val posts = mutableListOf<HttpRequestData>()
        val engine = MockEngine { request ->
            if (request.url.encodedPath.startsWith("/youtubei/")) {
                posts += request
                respond(content = """{"chart":true}""", status = HttpStatusCode.OK)
            } else {
                respond(
                    content = """<html>"INNERTUBE_API_KEY":"k1"</html>""",
                    status = HttpStatusCode.OK
                )
            }
        }
        val client = YouTubeDataAdapterClient(HttpClient(engine))
        client.getChartTopVideos()
        val post = posts.single()
        assertTrue(
            post.url.toString().startsWith("https://charts.youtube.com/youtubei/v1/browse"),
            post.url.toString()
        )
        assertTrue(post.url.toString().contains("alt=json"), post.url.toString())
        assertEquals(DataEngineKind.CHART, client.lastServedEngine)
    }

    @Test
    fun musicBrowsePostsToMusicEndpoint() = runBlocking {
        val posts = mutableListOf<HttpRequestData>()
        val engine = MockEngine { request ->
            if (request.url.encodedPath.startsWith("/youtubei/")) {
                posts += request
                respond(content = """{"music":true}""", status = HttpStatusCode.OK)
            } else {
                respond(
                    content = """<html>"INNERTUBE_API_KEY":"k1"</html>""",
                    status = HttpStatusCode.OK
                )
            }
        }
        val client = YouTubeDataAdapterClient(HttpClient(engine))
        client.browseMusic("FEmusic_home")
        val post = posts.single()
        assertEquals(
            "https://music.youtube.com/youtubei/v1/browse?force_restrict_mode=1",
            post.url.toString()
        )
    }

    // ------------------------------------------------------------ G5 BrowseResponseV2

    @Test
    fun browseResponseV2GoldenBytes() {
        // Hand-derived: 9:MSG [08 01] -> 0x4A 02 08 01;
        // 10:MSG [12 02 'a' 'b'] -> 0x52 04 ...; unknown 99 varint 7 -> tag varint 98 06, 07.
        val golden = bytes(74, 2, 8, 1, 82, 4, 18, 2, 97, 98, -104, 6, 7)
        val decoded = BrowseResponseV2.decode(golden)
        assertContentEquals(bytes(8, 1), decoded.content)
        assertContentEquals(bytes(18, 2, 97, 98), decoded.continuation)
        assertEquals(null, decoded.watch)
        // Unknown field preserved byte-exact through re-encode.
        assertContentEquals(golden, decoded.encode())
        assertEquals("FEwhat_to_watch", BrowseResponseV2.ID_HOME)
        assertEquals("FEtrending", BrowseResponseV2.ID_TRENDING)
    }

    // ------------------------------------------------------------ G9 Facebook provider

    private class FakeBridge(
        private val result: String?,
        private val supported: Boolean = true
    ) : BackgroundWebBridge {
        var seenUrl: String? = null
        var seenScript: String? = null
        override fun isSupported(): Boolean = supported
        override suspend fun loadAndExtract(url: String, script: String): String? {
            seenUrl = url; seenScript = script
            return result
        }
    }

    private val fbContext = PageContext(url = "https://www.facebook.com/watch/?v=123")

    @Test
    fun facebookProviderLoadsPageAndMapsResult() = runBlocking {
        val bridge = FakeBridge(
            """{"title":"Cat video","thumbnail":"https://img.example/t.jpg",""" +
                """"formats":[{"url":"https://cdn.example/v.mp4","ext":"mp4"}]}"""
        )
        val provider = FacebookBackgroundWebProvider(bridge)
        val info = provider.extractInBackgroundWeb(fbContext)
        // Page load observed at the page's own URL, with the collection script.
        assertEquals("https://www.facebook.com/watch/?v=123", bridge.seenUrl)
        val script = assertNotNull(bridge.seenScript)
        assertTrue(script.contains(BackgroundWebExtractionScript.RESULT_MARKER), script)
        assertTrue(script.contains("querySelectorAll('video')"), script)
        // Result mapping: only what the page reported.
        assertEquals("Cat video", info.title)
        assertEquals("https://img.example/t.jpg", info.thumbnailUrl)
        assertEquals("Facebook", info.sourceSite)
        assertEquals(1, info.allFormats.size)
        assertEquals("https://cdn.example/v.mp4", info.allFormats[0].downloadUrl)
        assertEquals("video/mp4", info.allFormats[0].mimeType)
    }

    @Test
    fun facebookProviderNeverFakesResults() = runBlocking {
        // Empty page result -> NO_VIDEO failure, not an invented format.
        val empty = FacebookBackgroundWebProvider(
            FakeBridge("""{"title":"x","thumbnail":"","formats":[]}""")
        )
        val e1 = assertFailsWith<ExtractionException> {
            empty.extractInBackgroundWeb(fbContext)
        }
        assertEquals(ExtractError.NO_VIDEO, e1.error)
        // Null result -> NO_VIDEO.
        val nullResult = FacebookBackgroundWebProvider(FakeBridge(null))
        assertFailsWith<ExtractionException> { nullResult.extractInBackgroundWeb(fbContext) }
        // Unsupported bridge -> NOT_SUPPORTED webview_unsupported.
        val unsupported = FacebookBackgroundWebProvider(
            FakeBridge("{}", supported = false)
        )
        val e3 = assertFailsWith<ExtractionException> {
            unsupported.extractInBackgroundWeb(fbContext)
        }
        assertEquals(ExtractError.NOT_SUPPORTED, e3.error)
        assertTrue(e3.message!!.contains("webview_unsupported"), e3.message!!)
        // The unavailable seam itself is unsupported.
        assertEquals(false, UnavailableBackgroundWebBridge.isSupported())
    }

    @Test
    fun shippedServiceEngagesRealProviderWhenBridgeSupplied() = runBlocking {
        val bridge = FakeBridge(
            """{"title":"Service video","thumbnail":"",""" +
                """"formats":[{"url":"https://cdn.example/s.mp4","ext":"mp4"}]}"""
        )
        val service = YtDlpService(
            httpClient = HttpClient(MockEngine { respond(content = "{}", status = HttpStatusCode.OK) }),
            facebookBackgroundWebEnabled = true,
            backgroundWebBridge = bridge,
            availabilityGateEnabled = false
        )
        val result = service.extractInfo("https://www.facebook.com/watch/?v=123")
        val info = result.getOrNull()
        assertNotNull(info, "expected native Facebook success, got: $result")
        assertEquals("Service video", info.title)
        assertEquals("https://www.facebook.com/watch/?v=123", bridge.seenUrl)
    }
}
