package com.snaptube.desktop

import com.snaptube.desktop.platform.AvailabilityChecker
import com.snaptube.desktop.platform.InMemoryKeyValueStore
import com.snaptube.desktop.platform.OnlineConfigClient
import com.snaptube.desktop.platform.RemoteSwitches
import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.http.HttpStatusCode
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * Wave K3 tests: online config (§3.4) and availability (§3.3).
 * Network-free via MockEngine. (The online-config client gained its
 * shipped caller in Wave K8.5 — see K85OnlineConfigWiringTests.)
 */
class PlatformConfigTests {

    private val rulesFixture = """
        {
          "_version": "7",
          "key.enable_rewrite_locations": true,
          "config": [
            {
              "name": "key.webview_url_rewrites",
              "value": {
                "urls": [
                  {"location": "https://m.youtube.com/", "rewrite": "https://example.org/m"},
                  {"location": "https://www.youtube.com/", "rewrite": "https://example.org/www"}
                ]
              }
            },
            {
              "name": "key.unrelated",
              "value": {"urls": [{"location": "https://ignored.example/", "rewrite": "https://ignored.example/x"}]}
            }
          ]
        }
    """.trimIndent()

    private fun fixtureDoc(body: String = rulesFixture) =
        Json.parseToJsonElement(body).jsonObject

    @Test
    fun parsesRulesAndRewritesWhenEnabled() {
        val client = OnlineConfigClient(httpClient = HttpClient(MockEngine { respond("") }))
        val rules = client.parseRules(fixtureDoc())
        assertTrue(rules.enableRewriteLocations)
        assertEquals("7", rules.version)
        assertEquals("https://example.org/m", rules.rewriteLocation("https://m.youtube.com/"))
        assertEquals("https://example.org/www", rules.rewriteLocation("https://www.youtube.com/"))
        // Unrelated config entries and unknown locations are not rewrites.
        assertNull(rules.rewriteLocation("https://ignored.example/"))
        assertNull(rules.rewriteLocation("https://unknown.example/"))
    }

    @Test
    fun masterSwitchOffDisablesRewrites() {
        val offFixture = rulesFixture.replace(
            "\"key.enable_rewrite_locations\": true",
            "\"key.enable_rewrite_locations\": false"
        )
        val client = OnlineConfigClient(httpClient = HttpClient(MockEngine { respond("") }))
        val rules = client.parseRules(fixtureDoc(offFixture))
        assertFalse(rules.enableRewriteLocations)
        assertNull(rules.rewriteLocation("https://m.youtube.com/"))
        // The rules themselves are still parsed — only application is gated.
        assertEquals("https://example.org/m", rules.rewrites["https://m.youtube.com/"])
    }

    @Test
    fun applyDocumentStoresAndVersionGateSkipsEqualVersion() {
        val store = InMemoryKeyValueStore()
        val client = OnlineConfigClient(
            httpClient = HttpClient(MockEngine { respond("") }),
            store = store,
            nowMillis = { 4242L }
        )
        assertTrue(client.applyDocument(fixtureDoc()))
        assertEquals("https://example.org/m", client.rewriteLocation("https://m.youtube.com/"))
        assertEquals("7", store.getString(OnlineConfigClient.KEY_VERSION))
        assertEquals(4242L, store.getLong(OnlineConfigClient.KEY_CONTENT_UPDATE_TIME))

        // Equal version ⇒ skipped: returns false and the store is untouched.
        assertFalse(client.applyDocument(fixtureDoc()))
        assertEquals(4242L, store.getLong(OnlineConfigClient.KEY_CONTENT_UPDATE_TIME))

        // A newer version applies and replaces the rules wholesale.
        val v8 = fixtureDoc(rulesFixture.replace("\"_version\": \"7\"", "\"_version\": \"8\""))
        assertTrue(client.applyDocument(v8))
        assertEquals("8", store.getString(OnlineConfigClient.KEY_VERSION))
    }

    @Test
    fun refreshFetchesTheOneLiveDocument() {
        var requestedUrl: String? = null
        val http = HttpClient(MockEngine { request ->
            requestedUrl = request.url.toString()
            respond(content = rulesFixture, status = HttpStatusCode.OK)
        })
        val client = OnlineConfigClient(httpClient = http)
        runBlocking {
            assertTrue(client.refresh())
            // Second fetch: same version -> gate skips, returns false.
            assertFalse(client.refresh())
        }
        assertEquals(
            "https://api.thejeu.com/onlineConfig/android_extractor_site_replacement_rules.json",
            requestedUrl
        )
        assertEquals("https://example.org/www", client.rewriteLocation("https://www.youtube.com/"))

        // Staging base is selectable.
        val stagingClient = OnlineConfigClient(httpClient = http, staging = true)
        assertEquals(
            "http://staging.api.snaptube.app/onlineConfig/android_extractor_site_replacement_rules.json",
            stagingClient.documentUrl()
        )
    }

    @Test
    fun defaultsAreFaithfulWhenNothingFetched() {
        val client = OnlineConfigClient(httpClient = HttpClient(MockEngine { respond("") }))
        // Master switch defaults to true; no rewrites exist yet.
        assertTrue(client.currentRules().enableRewriteLocations)
        assertNull(client.rewriteLocation("https://m.youtube.com/"))
        // §3.4 switch defaults: is_remove_unplayable is the only plugin-side
        // default (true); the host-side switches have no recovered default.
        val switches = RemoteSwitches()
        assertTrue(switches.isRemoveUnplayable)
        assertFalse(switches.isPlayMuxEnabled)
        assertFalse(switches.isExtractBackgroundWebEnabled)
        assertFalse(switches.isUmpTestEnabled)
    }

    // ------------------------------------------------------------------
    // Availability
    // ------------------------------------------------------------------

    @Test
    fun backoffDoublesAndCapsAt512() {
        val expected = listOf(2, 4, 8, 16, 32, 64, 128, 256, 512, 512, 512)
        val actual = (1..expected.size).map { AvailabilityChecker.backoffDelaySeconds(it) }
        assertEquals(expected, actual)
        assertEquals(512, AvailabilityChecker.MAX_DELAY_IN_SECONDS)
    }

    @Test
    fun availabilityVerdictSemanticsMatchDecompiledCode() {
        runBlocking {
            // 200 -> verdict true, cached, wins over a false default.
            val ok = AvailabilityChecker(HttpClient(MockEngine { respond("", status = HttpStatusCode.OK) }))
            assertNull(ok.cachedResult())
            assertTrue(ok.isAvailable()) // fail-open before any verdict
            assertEquals(true, ok.checkOnce())
            assertEquals(true, ok.cachedResult())
            assertTrue(ok.isAvailable(defaultWhenUnknown = false))
            assertEquals(200, ok.lastHttpStatusCode)

            // 418 -> NO verdict recorded (original's log-fail path), still fail-open.
            val teapot = AvailabilityChecker(
                HttpClient(MockEngine { respond("", status = HttpStatusCode.fromValue(418)) })
            )
            assertNull(teapot.checkOnce())
            assertNull(teapot.cachedResult())
            assertTrue(teapot.isAvailable())
            assertFalse(teapot.isAvailable(defaultWhenUnknown = false))
            assertEquals(418, teapot.lastHttpStatusCode)

            // Any other completed status is "available" in the original:
            // the verdict is literally (status != 418).
            val error = AvailabilityChecker(
                HttpClient(MockEngine { respond("", status = HttpStatusCode.InternalServerError) })
            )
            assertEquals(true, error.checkOnce())
            assertNotNull(error.cachedResult())
        }
    }
}
