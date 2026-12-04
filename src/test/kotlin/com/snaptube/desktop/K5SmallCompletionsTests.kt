package com.snaptube.desktop

import com.snaptube.desktop.extractor.AudioTrackLogic
import com.snaptube.desktop.extractor.BoundedAdapterCache
import com.snaptube.desktop.extractor.ForceRestrictInterceptor
import com.snaptube.desktop.extractor.PrefCookieSanitizer
import com.snaptube.desktop.extractor.WebApiFallbackSelector
import com.snaptube.desktop.extractor.DataAdapterFallbackDecision
import com.snaptube.desktop.extractor.YouTubeClientConfig
import com.snaptube.desktop.extractor.YouTubeDataAdapterClient
import com.snaptube.desktop.extractor.YouTubeStreamingParser
import com.snaptube.desktop.extractor.sabr.wire.KeyValuePair
import com.snaptube.desktop.extractor.sabr.wire.WireWriter
import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import java.util.Base64
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * K5-D small completions: dataadapter scraped-fields remainder, the
 * g3d.p XTags fallback (§8.2), and the §1.1 VideoInfo title rule.
 * All fixture/fake-proven only — no network.
 */
class K5SmallCompletionsTests {

    // -- 1) DataAdapter: remaining scraped ClientSettings fields ------

    @Test
    fun dataAdapterParsesAllScrapedSettingsFields() {
        val html = """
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
        val client = YouTubeDataAdapterClient(HttpClient(MockEngine { respond("") }))
        val settings = client.parseClientSettings(html)
        assertEquals("test-api-key", settings.innertubeApiKey)
        assertEquals("WEB", settings.clientName)
        assertEquals("visitor-xyz", settings.visitorData)
        assertEquals("BD", settings.gl)
        assertEquals("en", settings.hl)
        assertEquals("identity-token-1", settings.identityToken)
        assertEquals("variants-abc", settings.variantsChecksum)
        assertEquals("123456789", settings.pageCl)
        assertEquals("youtube.desktop.web_20240919", settings.pageLabel)
        assertEquals("xsrf-token-1", settings.xsrfToken)
        assertEquals("csn-value-1", settings.csn)
        assertEquals("en", settings.requestLanguage)
        assertEquals("en", settings.innerTubeContextHl)
        assertEquals("youtube.com", settings.requestDomain)
        // Headers injection (§3.1) carries the newly scraped fields.
        val headers = settings.headers()
        assertEquals("123456789", headers["x-youtube-page-cl"])
        assertEquals("variants-abc", headers["x-youtube-variants-checksum"])
        assertEquals("identity-token-1", headers["x-youtube-identity-token"])
    }

    @Test
    fun dataAdapterSeparableComponents() {
        // Web-first/API-fallback selection (§3.1).
        assertEquals(
            DataAdapterFallbackDecision.FALL_BACK_TO_API,
            WebApiFallbackSelector.decide(false, true, webFailed = true, webErrorIsInterrupt = false, isLoggedIn = false)
        )
        assertEquals(
            DataAdapterFallbackDecision.RETHROW_WEB_ERROR,
            WebApiFallbackSelector.decide(false, true, webFailed = true, webErrorIsInterrupt = false, isLoggedIn = true)
        )
        assertEquals(
            DataAdapterFallbackDecision.SHORT_CIRCUIT_EMPTY,
            WebApiFallbackSelector.decide(true, true, webFailed = false, webErrorIsInterrupt = false, isLoggedIn = false)
        )
        // PREF sanitising (§3.1): default list {"app=m"}; gl-only country clear.
        assertEquals("f1=1&f2=2", PrefCookieSanitizer.removePrefParams("f1=1&app=m&f2=2"))
        assertEquals("f1=1&app=m", PrefCookieSanitizer.removePrefParams("f1=1&app=m", enabled = false))
        assertEquals("f1=1", PrefCookieSanitizer.clearCountrySetting("gl=BD&f1=1"))
        assertTrue(PrefCookieSanitizer.isYoutubeLogin(mapOf("LOGIN_INFO" to "12345678901")))
        // ForceRestrict interceptor (§3.1).
        val interceptor = ForceRestrictInterceptor()
        assertEquals(
            "https://www.youtube.com/youtubei/v1/browse?force_restrict_mode=1",
            interceptor.apply("https://www.youtube.com/youtubei/v1/browse")
        )
        assertEquals(
            "https://www.youtube.com/youtubei/v1/browse?key=k&force_restrict_mode=1",
            interceptor.apply("https://www.youtube.com/youtubei/v1/browse?key=k")
        )
        // 20 MiB bounded cache (§3.1): oversized entries are not stored,
        // and the total never exceeds the bound.
        val cache = BoundedAdapterCache(maxBytes = 10)
        cache.put("a", "12345")
        cache.put("b", "12345")
        cache.put("c", "12345") // evicts LRU ("a")
        assertNull(cache.get("a"))
        assertEquals(10, cache.totalBytes)
        cache.put("huge", "x".repeat(11))
        assertNull(cache.get("huge"))
        assertEquals(20_971_520, BoundedAdapterCache.CACHE_SIZE_BYTES)
    }

    // -- 3) g3d.p / g3d.i / g3d.k XTags fallback (§8.2) ----------------

    /** Hand-built XTags bytes: repeated field-1 items of {1=key, 2=value}. */
    private fun xtagsBase64(vararg pairs: Pair<String, String>): String {
        val writer = WireWriter()
        for ((key, value) in pairs) {
            writer.writeTag(1, 2)
            writer.writeMessage(KeyValuePair(key = key, value = value).encode())
        }
        // URL_SAFE without padding, like the on-the-wire xtags strings.
        return Base64.getUrlEncoder().withoutPadding().encodeToString(writer.toByteArray())
    }

    @Test
    fun g3dPFallbackDecodesXTagsProto() {
        val xtags = xtagsBase64("acont" to "original", "lang" to "en")
        assertEquals("original", AudioTrackLogic.xtagsProtoValue(xtags, "acont"))
        assertEquals("en", AudioTrackLogic.xtagsProtoValue(xtags, "lang"))
        assertNull(AudioTrackLogic.xtagsProtoValue(xtags, "missing"))
        assertNull(AudioTrackLogic.xtagsProtoValue("!!!not-base64!!!", "acont"))
        assertNull(AudioTrackLogic.xtagsProtoValue(null, "acont"))
        // i(): URL wins; xtags proto is the fallback.
        assertEquals(
            "original",
            AudioTrackLogic.trackTypeWithFallback(xtags, "https://example.com/v?xtags=acont%3Doriginal")
        )
        assertEquals(
            "original",
            AudioTrackLogic.trackTypeWithFallback(xtags, "https://example.com/v")
        )
        // k(): same composition for "lang".
        assertEquals("en", AudioTrackLogic.trackLanguageWithFallback(xtags, "https://example.com/v"))
        // e(): d(i(...)).
        assertTrue(AudioTrackLogic.isOriginalWithFallback(xtags, "https://example.com/v"))
    }

    // -- 4c) §1.1 title rule via the parser path ------------------------

    @Test
    fun titleIsNfkcNormalizedAndTruncatedTo50() {
        // Direct rule checks: fullwidth Latin NFKC-folds to ASCII.
        assertEquals("ABC", YouTubeStreamingParser.normalizeVideoTitle("ＡＢＣ"))
        assertEquals(50, YouTubeStreamingParser.normalizeVideoTitle("x".repeat(80)).length)

        // Through parsePlayerResponse (the path that sets the info title).
        val longTitle = "Ｔｉｔｌｅ " + "y".repeat(80)
        val responseJson = """
            {
              "videoDetails": {
                "videoId": "dQw4w9WgXcQ",
                "title": "$longTitle",
                "author": "channel",
                "lengthSeconds": "60"
              },
              "playabilityStatus": {"status": "OK"},
              "streamingData": {
                "formats": [
                  {"itag": 18, "url": "https://example.com/v18", "mimeType": "video/mp4",
                   "approxDurationMs": "60000", "contentLength": "1000000"}
                ]
              }
            }
        """.trimIndent()
        val response = Json.parseToJsonElement(responseJson).jsonObject
        val info = YouTubeStreamingParser().parsePlayerResponse(
            response,
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            YouTubeClientConfig.DESKTOP
        )
        assertEquals(50, info.title.length)
        assertTrue(info.title.startsWith("Title "))
    }
}
