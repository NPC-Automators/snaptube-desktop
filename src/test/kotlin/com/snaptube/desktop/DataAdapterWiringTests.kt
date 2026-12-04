package com.snaptube.desktop

import com.snaptube.desktop.extractor.ScrapedClientSettings
import com.snaptube.desktop.extractor.YouTubeDataAdapterClient
import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.client.request.HttpRequestData
import io.ktor.http.HttpMethod
import io.ktor.http.HttpStatusCode
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import java.io.IOException
import java.util.concurrent.atomic.AtomicInteger
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * K6-4 §3.1 DataAdapter wiring: proves [YouTubeDataAdapterClient]'s
 * InnerTube POST actually uses the ported components — ported
 * `ClientSettings.inject` headers (not the old ad-hoc ones),
 * ForceRestrict on the URL, the 20 MiB cache consulted/populated, and
 * the web-first/API-fallback selector on failure. Fake transport only
 * (MockEngine) — no network.
 */
class DataAdapterWiringTests {

    private val settingsHtml = """
        <html><script>ytcfg.set({
          "INNERTUBE_API_KEY":"test-api-key",
          "INNERTUBE_CONTEXT":{"clientName":"WEB"},
          "INNERTUBE_CONTEXT_CLIENT_VERSION":"2.20240919.01.00",
          "VISITOR_DATA":"visitor-xyz",
          "GL":"BD","HL":"en",
          "ID_TOKEN":"identity-token-1",
          "VARIANTS_CHECKSUM":"variants-abc",
          "PAGE_CL":123456789,
          "PAGE_BUILD_LABEL":"youtube.desktop.web_20240919",
          "XSRF_TOKEN":"xsrf-token-1",
          "csn":"csn-value-1",
          "REQUEST_LANGUAGE":"en",
          "INNERTUBE_CONTEXT_HL":"en",
          "REQUEST_DOMAIN":"youtube.com"
        });</script></html>
    """.trimIndent()

    private fun isInnertube(request: HttpRequestData): Boolean =
        request.url.encodedPath.startsWith("/youtubei/")

    @Test
    fun postInnertubeUsesPortedHeadersAndForceRestrict() = runBlocking {
        var captured: HttpRequestData? = null
        val engine = MockEngine { request ->
            if (isInnertube(request)) {
                captured = request
                respond(content = """{"ok":true}""", status = HttpStatusCode.OK)
            } else {
                respond(content = settingsHtml, status = HttpStatusCode.OK)
            }
        }
        val client = YouTubeDataAdapterClient(HttpClient(engine))
        val result = client.browse("FEwhat_to_watch")
        assertEquals("true", result["ok"]?.jsonPrimitive?.contentOrNull)

        val request = assertNotNull(captured)
        assertEquals(HttpMethod.Post, request.method)
        // ForceRestrict (§3.1): compile-time on, appended to the
        // getUrl-built URL (which already carries ?key=…&prettyPrint=false).
        val url = request.url.toString()
        assertTrue(url.startsWith("https://www.youtube.com/youtubei/v1/browse?"), url)
        assertTrue(url.contains("key=test-api-key"), url)
        assertTrue(url.contains("force_restrict_mode=1"), url)
        // Ported ClientSettings.inject headers (§3.1), not ad-hoc values:
        // the old code hard-coded X-Youtube-Client-Name "1"; the ported
        // logic emits the scraped settings' values.
        val headers = request.headers
        assertEquals("WEB", headers["x-youtube-client-name"])
        assertEquals("2.20240919.01.00", headers["x-youtube-client-version"])
        assertEquals("visitor-xyz", headers["x-goog-visitor-id"])
        assertEquals("identity-token-1", headers["x-youtube-identity-token"])
        assertEquals("123456789", headers["x-youtube-page-cl"])
        assertEquals("youtube.desktop.web_20240919", headers["x-youtube-page-label"])
        assertEquals("variants-abc", headers["x-youtube-variants-checksum"])
        assertEquals("en", headers["accept-language"])
        assertEquals(ScrapedClientSettings.DESKTOP_USER_AGENT, headers["User-Agent"])
    }

    @Test
    fun cacheHitAvoidsSecondFetch() = runBlocking {
        val postCount = AtomicInteger(0)
        val engine = MockEngine { request ->
            if (isInnertube(request)) {
                postCount.incrementAndGet()
                respond(content = """{"ok":true}""", status = HttpStatusCode.OK)
            } else {
                respond(content = settingsHtml, status = HttpStatusCode.OK)
            }
        }
        val client = YouTubeDataAdapterClient(HttpClient(engine))
        client.browse("FEwhat_to_watch")
        assertEquals(1, postCount.get())
        // Identical request: served from the 20 MiB adapter cache (§3.1),
        // no second fetch.
        val cached = client.browse("FEwhat_to_watch")
        assertEquals("true", cached["ok"]?.jsonPrimitive?.contentOrNull)
        assertEquals(1, postCount.get())
        // A different body is a different cache key and does fetch.
        client.browse("FEtrending")
        assertEquals(2, postCount.get())
    }

    @Test
    fun fallbackEngagesOnWebFailureWhenLoggedOut() = runBlocking {
        val engine = MockEngine { request ->
            if (isInnertube(request)) throw IOException("web adapter boom")
            respond(content = settingsHtml, status = HttpStatusCode.OK)
        }
        var fallbackPath: String? = null
        val client = YouTubeDataAdapterClient(
            HttpClient(engine),
            apiFallback = { path, _, _ ->
                fallbackPath = path
                buildJsonObject { put("via", "api") }
            }
        )
        // Web fails, not an interrupt, not logged in -> FALL_BACK_TO_API.
        val result = client.browse("FEwhat_to_watch")
        assertEquals("browse", fallbackPath)
        assertEquals("api", result["via"]?.jsonPrimitive?.contentOrNull)
    }

    @Test
    fun fallbackRethrowsWebErrorWhenLoggedIn() = runBlocking {
        val engine = MockEngine { request ->
            if (isInnertube(request)) throw IOException("web adapter boom")
            respond(content = settingsHtml, status = HttpStatusCode.OK)
        }
        var fallbackCalled = false
        val client = YouTubeDataAdapterClient(
            HttpClient(engine),
            apiFallback = { _, _, _ ->
                fallbackCalled = true
                buildJsonObject { put("via", "api") }
            },
            // LOGIN_INFO length 11 > 10 -> isYoutubeLogin (§3.1).
            loginCookies = { mapOf("LOGIN_INFO" to "12345678901") }
        )
        val error = runCatching { client.browse("FEwhat_to_watch") }.exceptionOrNull()
        assertTrue(error is IOException, "expected web error rethrown, got $error")
        assertTrue(!fallbackCalled, "logged-in session must not fall back (§3.1)")
    }

    @Test
    fun fallbackDecisionWithoutApiLegRethrows() = runBlocking {
        val engine = MockEngine { request ->
            if (isInnertube(request)) throw IOException("web adapter boom")
            respond(content = settingsHtml, status = HttpStatusCode.OK)
        }
        // Default client: selector decides FALL_BACK_TO_API, but no API
        // adapter is ported/supplied, so the web error is rethrown
        // rather than an invented call being made.
        val client = YouTubeDataAdapterClient(HttpClient(engine))
        val error = runCatching { client.browse("FEwhat_to_watch") }.exceptionOrNull()
        assertTrue(error is IOException, "expected web error rethrown, got $error")
    }

    @Test
    fun countryCheckShortCircuitsWithoutFetch() = runBlocking {
        val postCount = AtomicInteger(0)
        val engine = MockEngine { request ->
            if (isInnertube(request)) {
                postCount.incrementAndGet()
                respond(content = """{"ok":true}""", status = HttpStatusCode.OK)
            } else {
                respond(content = settingsHtml, status = HttpStatusCode.OK)
            }
        }
        val client = YouTubeDataAdapterClient(
            HttpClient(engine),
            countryCheckFailed = { true }
        )
        val result = client.browse("FEwhat_to_watch")
        assertTrue(result.isEmpty(), "country short-circuit returns an empty result (§3.1)")
        assertEquals(0, postCount.get())
        assertNull(result["ok"])
    }
}
