package com.snaptube.desktop

import com.snaptube.desktop.extractor.ExtractError
import com.snaptube.desktop.extractor.ExtractionException
import com.snaptube.desktop.extractor.PageContext
import com.snaptube.desktop.extractor.PageScrapeClients
import com.snaptube.desktop.extractor.PoTokenException
import com.snaptube.desktop.extractor.PoTokenProvider
import com.snaptube.desktop.extractor.PoTokenResult
import com.snaptube.desktop.extractor.VisitorDataProvider
import com.snaptube.desktop.extractor.YouTubeApiClient
import com.snaptube.desktop.extractor.YouTubeClientConfig
import com.snaptube.desktop.extractor.YouTubeExtractor
import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.http.HttpStatusCode
import io.ktor.http.headersOf
import kotlinx.coroutines.runBlocking
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/**
 * K6-3 / K6 sweep tests for [YouTubeExtractor]: the GVS pot gate
 * (isPostLiveDvr ONLY), the default candidate list, and supplied
 * pseudo-client component failure recording. Network-free (MockEngine).
 */
class YouTubeExtractorTests {

    private val videoId = "dQw4w9WgXcQ"
    private val watchUrl = "https://www.youtube.com/watch?v=$videoId"

    /** GVS provider with a scripted behaviour; counts GVS calls. */
    private class ScriptedPoTokenProvider(
        private val behaviour: () -> PoTokenResult?
    ) : PoTokenProvider {
        var gvsCalls = 0
        override suspend fun playerPoToken(
            config: YouTubeClientConfig,
            visitorData: String
        ): String? = null

        override suspend fun gvsPoToken(
            config: YouTubeClientConfig,
            videoId: String
        ): PoTokenResult? {
            gvsCalls++
            return behaviour()
        }
    }

    /**
     * Player-response fixture. Two non-obvious requirements of the sweep
     * pipeline (SABR strategy filter half, which runs inside
     * attemptClient BEFORE the GVS pot step — CI run 47300367873):
     *  - every parsed format needs a `contentLength`: without one the
     *    parser sets estimatedBytes = 0, the filter's shouldDrop drops
     *    zero-length formats, and with no survivor it throws
     *    ERR_PARSE "No valid media items" before GVS is ever reached;
     *  - a second surviving parsed format (itag 140 audio) is needed:
     *    a sole itag-18 survivor trips the filter's isOnly360pResult
     *    rule and throws ERR_PARSE "Only 360P item".
     * The URLs carry no `dur` parameter, so the truncated-format test
     * (which requires dur > 0) cannot drop either format.
     */
    private fun playerResponseJson(isLive: Boolean, isLiveContent: Boolean, isPostLiveDvr: Boolean): String =
        """
        {
          "playabilityStatus": {"status": "OK"},
          "videoDetails": {
            "videoId": "$videoId",
            "title": "Some Title",
            "author": "Some Author",
            "lengthSeconds": "10",
            "isLive": $isLive,
            "isLiveContent": $isLiveContent,
            "isPostLiveDvr": $isPostLiveDvr
          },
          "streamingData": {
            "formats": [
              {"itag": 18, "url": "https://example.com/videoplayback?itag=18", "contentLength": "1000000", "approxDurationMs": "10000"},
              {"itag": 140, "url": "https://example.com/videoplayback?itag=140", "contentLength": "200000", "approxDurationMs": "10000"}
            ]
          }
        }
        """.trimIndent()

    private fun extractorWithPlayerResponse(
        responseJson: String,
        provider: PoTokenProvider? = null,
        pageScrapeClients: PageScrapeClients? = null,
        youTubeApiClient: YouTubeApiClient? = null
    ): YouTubeExtractor {
        val client = HttpClient(MockEngine {
            respond(
                content = responseJson,
                status = HttpStatusCode.OK,
                headers = headersOf("Content-Type", "application/json")
            )
        })
        return YouTubeExtractor(
            httpClient = client,
            poTokenProvider = provider,
            pageScrapeClients = pageScrapeClients,
            youTubeApiClient = youTubeApiClient
        )
    }

    private fun pinnedContext(clientName: String): PageContext = PageContext(
        url = watchUrl,
        extras = mapOf("youtubeExtractorClient" to clientName)
    )

    private fun format18Pot(url: String?): Boolean = url?.contains("pot=test-token") == true

    // ------------------------------------------------------------------
    // K6-3 (a): provider throws PoTokenException -> client attempt fails
    // ------------------------------------------------------------------

    @Test
    fun gvsProviderThrowingPoTokenExceptionFailsClientAttempt() {
        VisitorDataProvider.globalCachedVisitorData = null
        val provider = ScriptedPoTokenProvider {
            throw PoTokenException(PoTokenException.MINT_FAIL, "fake mint failure")
        }
        val extractor = extractorWithPlayerResponse(
            playerResponseJson(isLive = false, isLiveContent = false, isPostLiveDvr = false),
            provider = provider
        )
        runBlocking {
            val e = runCatching { extractor.extract(pinnedContext("MWEB")) }.exceptionOrNull()
            assertTrue(e is ExtractionException, "expected ExtractionException, got $e")
            assertEquals(
                ExtractionException.ERR_POTOKEN_EXTRACT_FAIL,
                (e as ExtractionException).code
            )
            assertEquals(1, provider.gvsCalls)
        }
    }

    // ------------------------------------------------------------------
    // K6-3 (b): provider returns null -> token-less success
    // ------------------------------------------------------------------

    @Test
    fun gvsProviderReturningNullIsTokenLessSuccess() {
        VisitorDataProvider.globalCachedVisitorData = null
        val provider = ScriptedPoTokenProvider { null }
        val extractor = extractorWithPlayerResponse(
            playerResponseJson(isLive = false, isLiveContent = false, isPostLiveDvr = false),
            provider = provider
        )
        runBlocking {
            val info = extractor.extract(pinnedContext("MWEB"))
            assertEquals("Some Title", info.title)
            assertEquals(1, provider.gvsCalls)
            val format = info.allFormats.first { it.formatId == "18" }
            assertFalse(
                format.downloadUrl?.contains("pot=") == true,
                "null GVS token must leave URLs untouched: ${format.downloadUrl}"
            )
        }
    }

    // ------------------------------------------------------------------
    // K6-3 (c): plain live (not post-live) -> pot appended
    // ------------------------------------------------------------------

    @Test
    fun gvsPotAppendedForPlainLiveStream() {
        VisitorDataProvider.globalCachedVisitorData = null
        val provider = ScriptedPoTokenProvider { PoTokenResult("test-token", null) }
        val extractor = extractorWithPlayerResponse(
            playerResponseJson(isLive = true, isLiveContent = true, isPostLiveDvr = false),
            provider = provider
        )
        runBlocking {
            val info = extractor.extract(pinnedContext("MWEB"))
            assertEquals(1, provider.gvsCalls)
            val format = info.allFormats.first { it.formatId == "18" }
            assertTrue(
                format18Pot(format.downloadUrl),
                "plain live formats must carry pot=: ${format.downloadUrl}"
            )
        }
    }

    // ------------------------------------------------------------------
    // K6-3 (d): post-live-DVR -> excluded (provider not even called)
    // ------------------------------------------------------------------

    @Test
    fun gvsPotExcludedForPostLiveDvr() {
        VisitorDataProvider.globalCachedVisitorData = null
        val provider = ScriptedPoTokenProvider { PoTokenResult("test-token", null) }
        val extractor = extractorWithPlayerResponse(
            playerResponseJson(isLive = false, isLiveContent = false, isPostLiveDvr = true),
            provider = provider
        )
        runBlocking {
            val info = extractor.extract(pinnedContext("MWEB"))
            assertEquals("Some Title", info.title)
            assertEquals(0, provider.gvsCalls, "post-live-DVR must be excluded before minting")
            val format = info.allFormats.first { it.formatId == "18" }
            assertFalse(
                format.downloadUrl?.contains("pot=") == true,
                "post-live-DVR formats must not carry pot=: ${format.downloadUrl}"
            )
        }
    }

    // ------------------------------------------------------------------
    // K6 sweep: YOUTUBEAPI is in the default candidate list
    // ------------------------------------------------------------------

    @Test
    fun defaultCandidateListContainsYouTubeApi() {
        val extractor = extractorWithPlayerResponse(
            playerResponseJson(isLive = false, isLiveContent = false, isPostLiveDvr = false)
        )
        val candidates = extractor.buildCandidateList(PageContext(url = watchUrl))
        assertTrue(
            YouTubeClientConfig.YOUTUBEAPI in candidates,
            "YOUTUBEAPI must be in the default sweep: $candidates"
        )
        // §2.2 position: after WEB_MUSIC_API, before YOUTUBEWEB_HTML_MOBILE.
        assertTrue(
            candidates.indexOf(YouTubeClientConfig.YOUTUBEAPI) >
                candidates.indexOf(YouTubeClientConfig.WEB_MUSIC_API)
        )
        assertTrue(
            candidates.indexOf(YouTubeClientConfig.YOUTUBEAPI) <
                candidates.indexOf(YouTubeClientConfig.YOUTUBEWEB_HTML_MOBILE)
        )
    }

    // ------------------------------------------------------------------
    // K6 sweep: supplied-component failures are recorded as failures,
    // not as "unavailable (no host component)"
    // ------------------------------------------------------------------

    @Test
    fun suppliedYouTubeApiFailureIsRecordedAsThatFailure() {
        val apiClient = YouTubeApiClient(
            enabled = true,
            apiFetcher = {
                throw ExtractionException(
                    ExtractError.OTHER,
                    ExtractionException.ERR_NETWORK,
                    "api boom",
                    null
                )
            }
        )
        val extractor = extractorWithPlayerResponse(
            playerResponseJson(isLive = false, isLiveContent = false, isPostLiveDvr = false),
            youTubeApiClient = apiClient
        )
        runBlocking {
            val e = runCatching { extractor.extract(pinnedContext("YOUTUBEAPI")) }.exceptionOrNull()
            assertTrue(e is ExtractionException, "expected ExtractionException, got $e")
            e as ExtractionException
            assertEquals(ExtractionException.ERR_NETWORK, e.code)
            assertTrue(e.message?.contains("api boom") == true, "surfaced: ${e.message}")
            assertFalse(
                e.message?.contains("unavailable") == true,
                "supplied-component failure must not be labelled unavailable: ${e.message}"
            )
        }
    }

    @Test
    fun suppliedPageScrapeFailureIsRecordedAsThatFailure() {
        val scrapeClients = PageScrapeClients(
            fetcher = com.snaptube.desktop.extractor.PageScrapeFetcher { _, _ ->
                throw ExtractionException(
                    ExtractError.OTHER,
                    ExtractionException.ERR_DOWNLOAD_HTML,
                    "scrape boom",
                    null
                )
            }
        )
        val extractor = extractorWithPlayerResponse(
            playerResponseJson(isLive = false, isLiveContent = false, isPostLiveDvr = false),
            pageScrapeClients = scrapeClients
        )
        runBlocking {
            val e = runCatching {
                extractor.extract(pinnedContext("YOUTUBEWEB_HTML_MOBILE"))
            }.exceptionOrNull()
            assertTrue(e is ExtractionException, "expected ExtractionException, got $e")
            e as ExtractionException
            assertEquals(ExtractionException.ERR_DOWNLOAD_HTML, e.code)
            assertTrue(e.message?.contains("scrape boom") == true, "surfaced: ${e.message}")
            assertFalse(
                e.message?.contains("unavailable") == true,
                "supplied-component failure must not be labelled unavailable: ${e.message}"
            )
        }
    }

    @Test
    fun disabledYouTubeApiIsRecordedAsDisabledNotUnavailable() {
        val apiClient = YouTubeApiClient(enabled = false, apiFetcher = { null })
        val extractor = extractorWithPlayerResponse(
            playerResponseJson(isLive = false, isLiveContent = false, isPostLiveDvr = false),
            youTubeApiClient = apiClient
        )
        runBlocking {
            val e = runCatching { extractor.extract(pinnedContext("YOUTUBEAPI")) }.exceptionOrNull()
            assertTrue(e is ExtractionException, "expected ExtractionException, got $e")
            assertTrue(
                e.message?.contains("YoutubeApi is disabled") == true,
                "the component's own gate message must surface: ${e.message}"
            )
        }
    }
}
