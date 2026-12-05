package com.snaptube.desktop

import com.snaptube.desktop.engine.YtDlpService
import com.snaptube.desktop.extractor.ExtractorRegistry
import com.snaptube.desktop.extractor.FacebookWebExtractor
import com.snaptube.desktop.extractor.PageContext
import com.snaptube.desktop.extractor.SiteExtractor
import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.platform.FileKeyValueStore
import com.snaptube.desktop.platform.OnlineConfigClient
import com.snaptube.desktop.platform.RemoteSwitches
import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.http.HttpStatusCode
import kotlinx.coroutines.runBlocking
import java.io.File
import java.nio.file.Files
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * Wave K8.5 wiring tests (parity Row 20): the online-config client is
 * constructed by the shipped service over a PERSISTED file store, the
 * startup refresh fetches + applies the rules document, extractInfo
 * consults rewriteLocation before dispatch, the §3.4 switch set flows
 * into the PageContext extras, and fetch failures are recorded without
 * ever failing extraction. Network-free (MockEngine fake transport).
 */
class K85OnlineConfigWiringTests {

    private val location = "https://old.example/watch"
    private val rewrite = "https://new.example/watch"

    private fun rulesDoc(version: String = "11", enable: Boolean = true, target: String = rewrite) = """
        {
          "_version": "$version",
          "key.enable_rewrite_locations": $enable,
          "config": [
            {
              "name": "key.webview_url_rewrites",
              "value": {
                "urls": [
                  {"location": "$location", "rewrite": "$target"}
                ]
              }
            }
          ]
        }
    """.trimIndent()

    /** An extractor that matches everything and records its PageContext. */
    private class RecordingExtractor : SiteExtractor {
        @Volatile
        var seenContext: PageContext? = null

        override val id: String = "recording"

        override fun hostMatches(url: String): Boolean = true

        override suspend fun extract(context: PageContext): ExtractedMediaInfo {
            seenContext = context
            return ExtractedMediaInfo(url = context.url, title = "recorded")
        }
    }

    private fun clientReturning(body: () -> String, status: HttpStatusCode = HttpStatusCode.OK): HttpClient =
        HttpClient(MockEngine {
            respond(content = body(), status = status)
        })

    private fun service(
        dir: File,
        client: HttpClient,
        registry: ExtractorRegistry? = null,
        remoteSwitches: RemoteSwitches? = null
    ): YtDlpService = YtDlpService(
        httpClient = client,
        appDataDir = dir,
        availabilityGateEnabled = false,
        extractorRegistryOverride = registry,
        remoteSwitchesOverride = remoteSwitches
    )

    @Test
    fun startupClientUsesPersistedFileStoreAndStateSurvivesNewInstance() { runBlocking {
        val dir = Files.createTempDirectory("k85-store").toFile()
        try {
            val first = service(dir, clientReturning({ rulesDoc() }))
            // The shipped construction is the file store, not in-memory.
            assertTrue(
                first.onlineConfigStore is FileKeyValueStore,
                "store: ${first.onlineConfigStore}"
            )
            assertTrue(first.refreshOnlineConfig())
            assertEquals(rewrite, first.onlineConfigClient.rewriteLocation(location))
            assertTrue(
                File(dir, "online-config-rules.store").isFile,
                "rules must be persisted under the app data dir"
            )

            // A fresh service over the same app-data dir — with a
            // transport that would fail — still sees the applied rules
            // WITHOUT any fetch: the state survived in the file store.
            val second = service(
                dir,
                clientReturning({ "" }, HttpStatusCode.InternalServerError)
            )
            assertEquals(rewrite, second.onlineConfigClient.rewriteLocation(location))
            assertEquals("11", second.onlineConfigClient.currentRules().version)
            assertNotNull(
                second.onlineConfigStore.getLong(OnlineConfigClient.KEY_CONTENT_UPDATE_TIME)
            )
        } finally {
            dir.deleteRecursively()
        }
        }
    }

    @Test
    fun fetchAppliesRulesAndExtractInfoObservesTheRewrite() { runBlocking {
        val dir = Files.createTempDirectory("k85-rewrite").toFile()
        try {
            val recorder = RecordingExtractor()
            val svc = service(
                dir,
                clientReturning({ rulesDoc() }),
                registry = ExtractorRegistry(listOf(recorder))
            )
            assertTrue(svc.refreshOnlineConfig())
            val result = svc.extractInfo(location)
            assertTrue(result.isSuccess, "extractInfo failed: $result")
            // Dispatch observed the REWRITTEN url, not the caller's.
            assertEquals(rewrite, recorder.seenContext?.url)
            assertEquals(rewrite, result.getOrNull()?.url)
            // The §3.4 switch set flowed into the PageContext extras at
            // their original names, with the original defaults.
            val extras = recorder.seenContext?.extras.orEmpty()
            assertEquals("false", extras[FacebookWebExtractor.EXTRA_BACKGROUND_WEB_ENABLED])
            assertEquals("false", extras["is_ump_test_enabled"])
            assertEquals("false", extras["is_play_mux_enabled"])
            assertEquals("true", extras["is_remove_unplayable"])
        } finally {
            dir.deleteRecursively()
        }
        }
    }

    @Test
    fun remoteSwitchesOverrideFlowsIntoPageContextExtras() { runBlocking {
        val dir = Files.createTempDirectory("k85-switches").toFile()
        try {
            val recorder = RecordingExtractor()
            val svc = service(
                dir,
                clientReturning({ rulesDoc() }),
                registry = ExtractorRegistry(listOf(recorder)),
                remoteSwitches = RemoteSwitches(
                    isExtractBackgroundWebEnabled = true,
                    isUmpTestEnabled = true,
                    isPlayMuxEnabled = true,
                    isRemoveUnplayable = false
                )
            )
            val result = svc.extractInfo("https://unmatched.example/page")
            assertTrue(result.isSuccess, "extractInfo failed: $result")
            val extras = recorder.seenContext?.extras.orEmpty()
            assertEquals("true", extras[FacebookWebExtractor.EXTRA_BACKGROUND_WEB_ENABLED])
            assertEquals("true", extras["is_ump_test_enabled"])
            assertEquals("true", extras["is_play_mux_enabled"])
            assertEquals("false", extras["is_remove_unplayable"])
        } finally {
            dir.deleteRecursively()
        }
        }
    }

    @Test
    fun versionEqualSkipsReapply() { runBlocking {
        val dir = Files.createTempDirectory("k85-version").toFile()
        try {
            var body = rulesDoc(version = "11", target = rewrite)
            val svc = service(dir, clientReturning({ body }))
            assertTrue(svc.refreshOnlineConfig())
            val appliedAt = svc.onlineConfigStore.getLong(OnlineConfigClient.KEY_CONTENT_UPDATE_TIME)
            assertNotNull(appliedAt)

            // Same _version, DIFFERENT rewrite target: the gate must
            // skip — no re-apply, store untouched, old rules in force.
            body = rulesDoc(version = "11", target = "https://other.example/watch")
            assertFalse(svc.refreshOnlineConfig())
            assertEquals(rewrite, svc.onlineConfigClient.rewriteLocation(location))
            assertEquals(
                appliedAt,
                svc.onlineConfigStore.getLong(OnlineConfigClient.KEY_CONTENT_UPDATE_TIME)
            )
            // A skip is not a failure: nothing is recorded.
            assertTrue(svc.onlineConfigRefreshFailures.isEmpty())
            assertNull(svc.onlineConfigClient.lastRefreshFailure)
        } finally {
            dir.deleteRecursively()
        }
        }
    }

    @Test
    fun masterSwitchOffMeansNoRewriteAtExtraction() { runBlocking {
        val dir = Files.createTempDirectory("k85-off").toFile()
        try {
            val recorder = RecordingExtractor()
            val svc = service(
                dir,
                clientReturning({ rulesDoc(enable = false) }),
                registry = ExtractorRegistry(listOf(recorder))
            )
            // The document applies (rules are stored) ...
            assertTrue(svc.refreshOnlineConfig())
            // ... but the master switch gates application of the rules.
            assertNull(svc.onlineConfigClient.rewriteLocation(location))
            val result = svc.extractInfo(location)
            assertTrue(result.isSuccess, "extractInfo failed: $result")
            assertEquals(location, recorder.seenContext?.url)
        } finally {
            dir.deleteRecursively()
        }
        }
    }

    @Test
    fun fetchFailureIsRecordedAndExtractionProceeds() { runBlocking {
        val dir = Files.createTempDirectory("k85-failure").toFile()
        try {
            val recorder = RecordingExtractor()
            val svc = service(
                dir,
                clientReturning({ "server error" }, HttpStatusCode.InternalServerError),
                registry = ExtractorRegistry(listOf(recorder))
            )
            assertFalse(svc.refreshOnlineConfig())
            // Recorded on the client AND mirrored on the service.
            assertNotNull(svc.onlineConfigClient.lastRefreshFailure)
            assertTrue(
                svc.onlineConfigRefreshFailures.isNotEmpty(),
                "the fetch failure must be recorded on the service"
            )
            // Extraction proceeds fail-open with the caller's URL.
            val result = svc.extractInfo(location)
            assertTrue(result.isSuccess, "extractInfo failed: $result")
            assertEquals(location, recorder.seenContext?.url)
        } finally {
            dir.deleteRecursively()
        }
        }
    }

    @Test
    fun stagingIsSelectedByThePersistedApiPreference() {
        val dir = Files.createTempDirectory("k85-staging").toFile()
        try {
            // Default (no preference stored): production base.
            val prod = service(dir, clientReturning({ rulesDoc() }))
            assertEquals(
                "https://api.thejeu.com/onlineConfig/" +
                    "android_extractor_site_replacement_rules.json",
                prod.onlineConfigClient.documentUrl()
            )
            // The recovered mechanism: the persisted `api` preference,
            // in the host-preferences store (the main SharedPreferences
            // role), selects staging for any value other than "online".
            FileKeyValueStore(File(dir, "host-preferences.store"))
                .putString(OnlineConfigClient.KEY_API, "staging")
            val staging = service(dir, clientReturning({ rulesDoc() }))
            assertEquals(
                "http://staging.api.snaptube.app/onlineConfig/" +
                    "android_extractor_site_replacement_rules.json",
                staging.onlineConfigClient.documentUrl()
            )
            // The pure gate itself.
            assertFalse(OnlineConfigClient.stagingFromApiPref(null))
            assertFalse(OnlineConfigClient.stagingFromApiPref("online"))
            assertTrue(OnlineConfigClient.stagingFromApiPref("staging"))
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun fileKeyValueStoreRoundTripsUrlKeysAndTypes() {
        val dir = Files.createTempDirectory("k85-kv").toFile()
        try {
            val file = File(dir, "store.properties")
            val store = FileKeyValueStore(file)
            store.putString("https://m.youtube.com/", "https://example.org/m?a=b&c=d")
            store.putBoolean("key.enable_rewrite_locations", true)
            store.putLong("content_update_time", 4242L)
            // A fresh instance over the same file sees everything.
            val reloaded = FileKeyValueStore(file)
            assertEquals(
                "https://example.org/m?a=b&c=d",
                reloaded.getString("https://m.youtube.com/")
            )
            assertEquals(true, reloaded.getBoolean("key.enable_rewrite_locations"))
            assertEquals(4242L, reloaded.getLong("content_update_time"))
            assertTrue(reloaded.keys().contains("https://m.youtube.com/"))
            reloaded.clear()
            assertTrue(FileKeyValueStore(file).keys().isEmpty())
        } finally {
            dir.deleteRecursively()
        }
    }
}
