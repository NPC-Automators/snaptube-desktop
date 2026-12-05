package com.snaptube.desktop

import com.snaptube.desktop.engine.YtDlpService
import com.snaptube.desktop.extractor.CachingPlayerPoTokenProvider
import com.snaptube.desktop.extractor.ClientSettingsType
import com.snaptube.desktop.extractor.DataEngineDispatch
import com.snaptube.desktop.extractor.DataEngineKind
import com.snaptube.desktop.extractor.FilePoTokenBreakerStore
import com.snaptube.desktop.extractor.ScrapedClientSettings
import com.snaptube.desktop.platform.PluginId
import com.snaptube.desktop.platform.PluginInfo
import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.http.HttpStatusCode
import java.io.File
import java.nio.file.Files
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertTrue

/**
 * K7 host-wiring tests: the shipped YtDlpService defaults (B1/B3/B6/B8)
 * and the §3.1 engine dispatch (B9). Network-free (MockEngine).
 */
class K7WiringTests {

    private fun mockClient(): HttpClient = HttpClient(MockEngine {
        respond(content = "{}", status = HttpStatusCode.OK)
    })

    private fun settings(type: ClientSettingsType): ScrapedClientSettings =
        ScrapedClientSettings(
            clientName = "WEB",
            clientVersion = "2.0",
            innertubeApiKey = "key",
            visitorData = "vd",
            gl = "US",
            hl = "en",
            type = type
        )

    @Test
    fun dataEngineDispatchMapsSettingsTypes() {
        assertEquals(
            DataEngineKind.CHART,
            DataEngineDispatch.engineFor(settings(ClientSettingsType.CHART))
        )
        assertEquals(
            DataEngineKind.MOBILE,
            DataEngineDispatch.engineFor(settings(ClientSettingsType.MOBILE))
        )
        assertEquals(
            DataEngineKind.MOBILE,
            DataEngineDispatch.engineFor(settings(ClientSettingsType.MOBILE_NULL))
        )
        assertEquals(
            DataEngineKind.WEB,
            DataEngineDispatch.engineFor(settings(ClientSettingsType.DESKTOP))
        )
        assertEquals(
            DataEngineKind.WEB,
            DataEngineDispatch.engineFor(settings(ClientSettingsType.DESKTOP_MUSIC))
        )
    }

    @Test
    fun shippedServiceDefaultsAreLiveNotNull() {
        val dir = Files.createTempDirectory("k7-wiring").toFile()
        try {
            val service = YtDlpService(httpClient = mockClient(), appDataDir = dir)
            // B1: the player provider is the real WebView-provider chain
            // behind the per-visitorData cache — not a null default.
            assertTrue(
                service.poTokenProvider is CachingPlayerPoTokenProvider,
                "provider: ${service.poTokenProvider}"
            )
            // B8: the breaker store is the persisted file store.
            assertTrue(
                service.poTokenBreakerStore is FilePoTokenBreakerStore,
                "breaker store: ${service.poTokenBreakerStore}"
            )
            // B6: the availability checker is supplied (gate on by default).
            assertNotNull(service.availabilityChecker)
            assertTrue(service.availabilityGateEnabled)
            // B2: without an API key the orchestrator stays null and the
            // sweep records the precise reason (existing behaviour).
            assertEquals(null, service.onesieOrchestrator)
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun pluginInfoSurvivesAcrossServiceInstances() {
        // B3: PluginInfoCache is backed by the file store under the
        // app data dir, so a gate decision written by one service
        // instance is visible to the next (restart survival).
        val dir = Files.createTempDirectory("k7-plugin-info").toFile()
        try {
            val first = YtDlpService(httpClient = mockClient(), appDataDir = dir)
            val info = PluginInfo(
                name = "youtube-data-adapter",
                version = "3.2.1",
                supported = true,
                url = "https://example.com/plugin.jar",
                md5 = "0123456789abcdef0123456789abcdef",
                cpuAbi = "x86_64"
            )
            assertTrue(first.pluginInfoCache.put(info))
            assertTrue(
                File(dir, "plugin-info").walkTopDown().any { it.isFile },
                "plugin info must be persisted under the app data dir"
            )
            val second = YtDlpService(httpClient = mockClient(), appDataDir = dir)
            val reloaded = second.pluginInfoCache.get(PluginId.YOUTUBE_DATA_ADAPTER)
            assertNotNull(reloaded, "persisted plugin info must reload in a new instance")
            assertEquals("3.2.1", reloaded.version)
        } finally {
            dir.deleteRecursively()
        }
    }
}
