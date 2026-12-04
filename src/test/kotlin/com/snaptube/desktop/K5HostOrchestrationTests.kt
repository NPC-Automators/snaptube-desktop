package com.snaptube.desktop

import com.snaptube.desktop.engine.DashMpdException
import com.snaptube.desktop.extractor.ExtractError
import com.snaptube.desktop.extractor.ExtractionException
import com.snaptube.desktop.extractor.FacebookWebExtractor
import com.snaptube.desktop.extractor.MovieVideoConfig
import com.snaptube.desktop.extractor.PageContext
import com.snaptube.desktop.extractor.WebExtractFailureStore
import com.snaptube.desktop.platform.AvailabilityChecker
import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.http.HttpStatusCode
import kotlinx.coroutines.runBlocking
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertSame
import kotlin.test.assertTrue

/**
 * Wave K5 tests: §4.3 DashMpd errno table, §3.2 host orchestration
 * (failure store, MovieVideoConfig, availability checkAndWait gate,
 * Facebook background-WebView registration). Network-free (MockEngine).
 */
class K5HostOrchestrationTests {

    @Test
    fun dashMpdErrnoTableMatchesOriginal() {
        assertEquals(0, DashMpdException.ERRNO_UNKNOWN)
        assertEquals(1, DashMpdException.ERRNO_ERROR_SAVE_PATH)
        assertEquals(2, DashMpdException.ERRNO_DOWNLOAD_FILE_INVALID)
        assertEquals(3, DashMpdException.ERRNO_ERROR_URL)
        assertEquals(4, DashMpdException.ERRNO_NOT_SUPPORT_LIVE_STREAM)
        assertEquals(5, DashMpdException.ERRNO_PARSE_SUBRANGE_SEGMENT)
        assertEquals(6, DashMpdException.ERRNO_MERGE_SEGMENTS)
        assertEquals(7, DashMpdException.ERRNO_ENCRYPT_STREAM)
        assertEquals(8, DashMpdException.ERRNO_PARSE)
        val e = DashMpdException(DashMpdException.ERRNO_PARSE, "bad mpd")
        assertEquals(8, e.errorNo)
        assertEquals("bad mpd", e.message)
    }

    @Test
    fun failureStoreCapsAtEightAndDrainsOneShot() {
        WebExtractFailureStore.clear()
        val errors = (1..10).map { RuntimeException("e$it") }
        errors.forEachIndexed { i, err ->
            WebExtractFailureStore.record("https://example.com/$i", err)
        }
        assertEquals(WebExtractFailureStore.MAX_ENTRIES, WebExtractFailureStore.size())
        // Access-ordered eviction: the two eldest are gone.
        assertNull(WebExtractFailureStore.drain("https://example.com/0"))
        assertNull(WebExtractFailureStore.drain("https://example.com/1"))
        assertSame(errors[9], WebExtractFailureStore.drain("https://example.com/9"))
        // One-shot: a second drain returns null.
        assertNull(WebExtractFailureStore.drain("https://example.com/9"))
        WebExtractFailureStore.clear()
    }

    @Test
    fun movieVideoConfigParsesAndClassifies() {
        MovieVideoConfig.clear()
        assertNull(MovieVideoConfig.data())
        assertFalse(MovieVideoConfig.isMovie(9999, "anything"))
        val data = MovieVideoConfig.load(
            """{"duration": 3600, "keywords": ["movie", "film"]}"""
        )
        assertEquals(3600L, data?.durationSeconds)
        assertEquals(setOf("movie", "film"), data?.keywords)
        assertTrue(MovieVideoConfig.isMovie(3600, "A Great Movie"))
        assertFalse(MovieVideoConfig.isMovie(3599, "A Great Movie"))
        assertFalse(MovieVideoConfig.isMovie(7200, "a vlog"))
        assertNull(MovieVideoConfig.load(null))
        assertNull(MovieVideoConfig.load("   "))
        MovieVideoConfig.clear()
    }

    @Test
    fun checkAndWaitReturnsVerdictWhenEndpointAnswers() = runBlocking {
        val client = HttpClient(MockEngine { respond("", HttpStatusCode.OK) })
        val checker = AvailabilityChecker(client)
        assertTrue(checker.checkAndWait(5_000))
        assertEquals(true, checker.cachedResult())
    }

    @Test
    fun checkAndWaitFailsOpenAfterTimeoutOn418() = runBlocking {
        val client = HttpClient(MockEngine { respond("", HttpStatusCode(418, "Teapot")) })
        val checker = AvailabilityChecker(client)
        // 418 records no verdict; after the (short) timeout the gate is
        // fail-open, exactly like isAvailable's default.
        assertTrue(checker.checkAndWait(50))
        assertNull(checker.cachedResult())
        assertEquals(418, checker.lastHttpStatusCode)
    }

    @Test
    fun facebookExtractorMatchesHostsAndFailsNotSupportedWithoutProvider() = runBlocking {
        val extractor = FacebookWebExtractor()
        assertTrue(extractor.hostMatches("https://www.facebook.com/watch/?v=1"))
        assertTrue(extractor.hostMatches("https://fb.watch/abc"))
        assertFalse(extractor.hostMatches("https://www.youtube.com/watch?v=1"))
        // Host flag off -> NOT_SUPPORTED.
        val off = assertFailsWith<ExtractionException> {
            extractor.extract(PageContext(url = "https://www.facebook.com/watch/?v=1"))
        }
        assertEquals(ExtractError.NOT_SUPPORTED, off.error)
        // Flag on but no provider on desktop -> NOT_SUPPORTED as well.
        val on = assertFailsWith<ExtractionException> {
            extractor.extract(
                PageContext(
                    url = "https://www.facebook.com/watch/?v=1",
                    extras = mapOf(FacebookWebExtractor.EXTRA_BACKGROUND_WEB_ENABLED to "true")
                )
            )
        }
        assertEquals(ExtractError.NOT_SUPPORTED, on.error)
    }
}
