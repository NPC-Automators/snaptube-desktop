package com.snaptube.desktop

import com.snaptube.desktop.engine.YtDlpService
import com.snaptube.desktop.extractor.YouTubeApiClient
import com.snaptube.desktop.extractor.YouTubeClientConfig
import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.client.request.HttpRequestData
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpStatusCode
import io.ktor.http.headersOf
import io.ktor.utils.io.ByteReadChannel
import kotlinx.coroutines.runBlocking
import java.io.IOException
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/**
 * Wave K8.1 — G10 (the Onesie POT table check) and G8 (the real
 * YOUTUBEAPI fetcher). No live network: the fetcher is driven through
 * Ktor MockEngine and the request is observed.
 */
class K81PotTableAndApiTests {

    // -----------------------------------------------------------------
    // G10: playerPotRequired / playerPotRecommended for all 32 clients,
    // verified against EXTRACTOR-RE.md §2.1 (PReq/PRec columns) and
    // doc 27 §3 (the getpo chain consumes exactly these flags; doc 27
    // confirms ONESIE_ANDROID_X86 as the table's only required client
    // and the recommended leg as a skip-and-continue path with no
    // config in the recovered table setting it).
    // -----------------------------------------------------------------

    @Test
    fun potTableForAll32ClientsMatchesRecoveredTable() {
        // (enum name) -> (playerPotRequired, playerPotRecommended),
        // transcribed from EXTRACTOR-RE §2.1's PReq/PRec columns.
        val expected: Map<String, Pair<Boolean, Boolean>> = mapOf(
            "MWEB" to (false to false),
            "ONESIE_MWEB" to (false to false),
            "WEB_EMBEDDED" to (false to false),
            "ANDROID_CREATOR" to (false to false),
            "IOS_API" to (false to false),
            "VISIONOS" to (false to false),
            "ANDROID_MUSIC_API" to (false to false),
            "WEB_MUSIC_API" to (false to false),
            "DESKTOP" to (false to false),
            "TV_EMBEDDED" to (false to false),
            "TV_API" to (false to false),
            "TV_SIMPLY" to (false to false),
            "TV_DOWNGRADED" to (false to false),
            "TV_SAMSUNG" to (false to false),
            "ONESIE_TV_API" to (false to false),
            "WEB_SAFARI" to (false to false),
            "WEB_CREATOR" to (false to false),
            "ANDROID_VR" to (false to false),
            "ANDROID_VR_UPGRADED" to (false to false),
            "ANDROID_TESTSUITE" to (false to false),
            "ANDROID_PRODUCER" to (false to false),
            "IOS_MUSIC" to (false to false),
            "IOS_CREATOR" to (false to false),
            "MEDIACONNECT" to (false to false),
            "YOUTUBEWEB_HTML_PC" to (false to false),
            "YOUTUBEWEB_HTML_MOBILE" to (false to false),
            "YOUTUBEAPI" to (false to false),
            "YOUTUBEWEB_EMBED_PLAYER" to (false to false),
            "ANDROID_API" to (false to false),
            "ONESIE_ANDROID_API" to (false to false),
            "ONESIE_ANDROID_X86" to (true to false),
            "REEL_API_ANDROID" to (false to false)
        )
        assertEquals(32, YouTubeClientConfig.entries.size)
        assertEquals(
            expected.keys,
            YouTubeClientConfig.entries.map { it.name }.toSet(),
            "the pinned table must cover exactly the shipped clients"
        )
        for (config in YouTubeClientConfig.entries) {
            val (required, recommended) = expected.getValue(config.name)
            assertEquals(
                required, config.playerPotRequired,
                "${config.name}.playerPotRequired"
            )
            assertEquals(
                recommended, config.playerPotRecommended,
                "${config.name}.playerPotRecommended"
            )
        }
        // The table-level summary the K7.1 audit relied on:
        assertEquals(
            listOf(YouTubeClientConfig.ONESIE_ANDROID_X86),
            YouTubeClientConfig.entries.filter { it.playerPotRequired }
        )
        assertTrue(YouTubeClientConfig.entries.none { it.playerPotRecommended })
    }

    // -----------------------------------------------------------------
    // G8: the shipped YOUTUBEAPI fetcher makes a real attempt
    // -----------------------------------------------------------------

    private val videoId = "abc123XYZ09"

    private fun playerResponseJson(): String =
        """
        {
          "playabilityStatus": {"status": "OK"},
          "videoDetails": {
            "videoId": "$videoId",
            "title": "Some Title",
            "author": "Some Author",
            "lengthSeconds": "10"
          },
          "streamingData": {
            "formats": [
              {"itag": 18, "url": "https://example.com/videoplayback?itag=18", "contentLength": "1000000", "approxDurationMs": "10000"}
            ]
          }
        }
        """.trimIndent()

    @Test
    fun youTubeApiFetcherMakesARealAttemptWhenEnabled() = runBlocking {
        val requests = mutableListOf<HttpRequestData>()
        val bodies = mutableListOf<String>()
        val client = HttpClient(MockEngine { request ->
            requests += request
            val body = request.body
            if (body is io.ktor.http.content.OutgoingContent.ByteArrayContent) {
                bodies += body.bytes().decodeToString()
            }
            respond(
                content = ByteReadChannel(playerResponseJson()),
                status = HttpStatusCode.OK,
                headers = headersOf(HttpHeaders.ContentType, "application/json")
            )
        })
        val apiClient = YouTubeApiClient(
            enabled = true,
            apiFetcher = YtDlpService.youTubeApiFetcher(client)
        )
        val info = apiClient.extract(videoId, "https://www.youtube.com/watch?v=$videoId")
        assertEquals("Some Title", info.title)
        // The attempt was actually made: one POST to the youtubei
        // player endpoint on the googleapis host, carrying the
        // videoId, with NO api key anywhere (none exists by design).
        assertEquals(1, requests.size)
        val request = requests.single()
        assertEquals("POST", request.method.value)
        assertEquals(YtDlpService.YOUTUBE_API_PLAYER_URL, request.url.toString())
        assertFalse(request.url.toString().contains("key="))
        assertTrue(bodies.single().contains("\"videoId\":\"$videoId\""))
        assertTrue(bodies.single().contains("\"clientName\":\"ANDROID\""))
    }

    @Test
    fun youTubeApiFetcherFailureSurfacesAsFailure() = runBlocking {
        val client = HttpClient(MockEngine {
            respond(content = "forbidden", status = HttpStatusCode.Forbidden)
        })
        val apiClient = YouTubeApiClient(
            enabled = true,
            apiFetcher = YtDlpService.youTubeApiFetcher(client)
        )
        val e = assertFailsWith<IOException> {
            apiClient.extract(videoId, "https://www.youtube.com/watch?v=$videoId")
        }
        assertTrue(e.message!!.contains("403"))
    }

    @Test
    fun shippedServiceExposesGateDefaultsAndYouTubeApiFlag() {
        val client = HttpClient(MockEngine {
            respond(content = "{}", status = HttpStatusCode.OK)
        })
        val service = YtDlpService(httpClient = client, youTubeApiEnabled = true)
        assertTrue(service.youTubeApiEnabled)
        // Doc 03 §2: both manifest gates default FALSE.
        assertFalse(service.metaSearchEnabled)
        assertFalse(service.movieTvEnabled)
        assertFalse(YtDlpService.gateEnabledFromEnv(null))
        assertFalse(YtDlpService.gateEnabledFromEnv("false"))
        assertFalse(YtDlpService.gateEnabledFromEnv("1"))
        assertTrue(YtDlpService.gateEnabledFromEnv("true"))
        assertTrue(YtDlpService.gateEnabledFromEnv("TRUE"))
        // The shipped registry reaches the native legs (gates off).
        assertEquals(
            "vk",
            service.extractorRegistry.find("https://vk.com/video1_2")?.id
        )
        assertEquals(
            "okru",
            service.extractorRegistry.find("https://ok.ru/video/123")?.id
        )
    }
}
