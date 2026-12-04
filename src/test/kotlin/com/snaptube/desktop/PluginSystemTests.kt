package com.snaptube.desktop

import com.snaptube.desktop.platform.ActivePlugin
import com.snaptube.desktop.platform.PluginGateStatus
import com.snaptube.desktop.platform.PluginHotSwapException
import com.snaptube.desktop.platform.PluginId
import com.snaptube.desktop.platform.PluginInfo
import com.snaptube.desktop.platform.PluginInfoCache
import com.snaptube.desktop.platform.PluginMinVersionGate
import com.snaptube.desktop.platform.PluginRuntime
import com.snaptube.desktop.platform.PluginUpdateManager
import com.snaptube.desktop.platform.PluginUpdateSource
import com.snaptube.desktop.platform.PluginUpdateStatus
import com.snaptube.desktop.platform.PluginVersion
import java.io.Closeable
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertSame
import kotlin.test.assertTrue

/**
 * Wave K5-B tests: the plugin-system framework (§1.2) — registry,
 * numeric version comparison, the minimum-version gate, the update
 * retry cap and hot-swap reload. Pure JVM, no fixtures on disk.
 */
class PluginSystemTests {

    /** Closeable fake plugin handle, to observe hot-swap release of the old incarnation. */
    private class FakeHandle(val label: String) : Closeable {
        var closed: Boolean = false
            private set

        override fun close() {
            closed = true
        }

        override fun toString(): String = "FakeHandle($label)"
    }

    /** Scriptable [PluginUpdateSource]: a fixed offered version, a fetch that can be told to fail. */
    private class FakeSource(
        var latest: PluginVersion?,
        var failFetch: Boolean = false,
        var handleFactory: (PluginId, PluginVersion) -> Any? = { _, v -> FakeHandle("handle-$v") }
    ) : PluginUpdateSource {
        var fetchCalls: Int = 0
            private set
        var latestCalls: Int = 0
            private set

        override fun latestVersion(plugin: PluginId): PluginVersion? {
            latestCalls++
            return latest
        }

        override fun fetchHandle(plugin: PluginId, version: PluginVersion): Any? {
            fetchCalls++
            if (failFetch) throw IllegalStateException("simulated fetch failure")
            return handleFactory(plugin, version)
        }
    }

    // ------------------------------------------------------------------
    // Registry
    // ------------------------------------------------------------------

    @Test
    fun registryContainsExactlyTheSixOriginalPluginsWithTheirMinVersions() {
        val expected = mapOf(
            "video_search_engine" to "1.4.72",
            "site_extractor" to "2.24.504",
            "ffmpeg" to "6.0.5",
            "youtube-data-adapter" to "1.1.101",
            "ad_infomobi" to "1.0.103",
            "ad_ifc" to "1.0.0"
        )
        assertEquals(6, PluginId.all().size)
        assertEquals(expected, PluginId.all().associate { it.pluginName to it.minVersionString })
        for ((name, minVersion) in expected) {
            val plugin = PluginId.fromName(name)
            assertTrue(plugin != null, "registry must contain $name")
            assertEquals(minVersion, plugin.minVersionString)
            assertEquals(PluginVersion.parse(minVersion), plugin.minVersion)
        }
        assertNull(PluginId.fromName("no_such_plugin"))
        assertNull(PluginId.fromName(""))
    }

    @Test
    fun registryHotSwapAndBackupFlagsMatchTheOriginal() {
        assertTrue(PluginId.VIDEO_SEARCH_ENGINE.supportsHotSwap)
        assertTrue(PluginId.VIDEO_SEARCH_ENGINE.hasLocalBackup)
        assertTrue(PluginId.SITE_EXTRACTOR.supportsHotSwap)
        assertTrue(PluginId.SITE_EXTRACTOR.hasLocalBackup)
        assertFalse(PluginId.FFMPEG.supportsHotSwap)
        assertFalse(PluginId.FFMPEG.hasLocalBackup)
        assertTrue(PluginId.YOUTUBE_DATA_ADAPTER.supportsHotSwap)
        assertTrue(PluginId.YOUTUBE_DATA_ADAPTER.hasLocalBackup)
        assertFalse(PluginId.AD_INFOMOBI.supportsHotSwap)
        assertFalse(PluginId.AD_INFOMOBI.hasLocalBackup)
        assertFalse(PluginId.AD_IFC.supportsHotSwap)
        assertFalse(PluginId.AD_IFC.hasLocalBackup)
    }

    // ------------------------------------------------------------------
    // Version comparison
    // ------------------------------------------------------------------

    @Test
    fun versionComparisonIsNumericPerSegmentNotLexicographic() {
        // The brief's canonical case: string compare would order these backwards.
        assertTrue(PluginVersion.parse("2.24.504") > PluginVersion.parse("2.9.9"))
        assertTrue(PluginVersion.parse("2.9.9") < PluginVersion.parse("2.24.504"))
        assertTrue(PluginVersion.parse("1.0.103") > PluginVersion.parse("1.0.99"))
        assertTrue(PluginVersion.parse("6.0.5") > PluginVersion.parse("6.0.4"))
        assertTrue(PluginVersion.parse("1.1.101") > PluginVersion.parse("1.1.99"))
        assertTrue(PluginVersion.parse("10.0.0") > PluginVersion.parse("9.9.9"))
    }

    @Test
    fun versionComparisonEqualityAndMinGatePrimitive() {
        assertEquals(PluginVersion.parse("1.4.72"), PluginVersion.parse("1.4.72"))
        assertEquals(0, PluginVersion.parse("1.4.72").compareTo(PluginVersion.parse("1.4.72")))
        assertTrue(PluginVersion.parse("1.4.72").isAtLeast(PluginVersion.parse("1.4.72")))
        assertTrue(PluginVersion.parse("1.4.73").isAtLeast(PluginVersion.parse("1.4.72")))
        assertFalse(PluginVersion.parse("1.4.71").isAtLeast(PluginVersion.parse("1.4.72")))
        assertEquals("2.24.504", PluginVersion.parse("2.24.504").toString())
    }

    @Test
    fun versionParsingRejectsNonNumericAndMatchesOriginalPattern() {
        assertFailsWith<IllegalArgumentException> { PluginVersion.parse("") }
        assertFailsWith<IllegalArgumentException> { PluginVersion.parse("2.x.1") }
        assertFailsWith<IllegalArgumentException> { PluginVersion.parse("2..1") }
        assertFailsWith<IllegalArgumentException> { PluginVersion.parse("v1.2.3") }
        assertNull(PluginVersion.parseOrNull("not-a-version"))
        assertNull(PluginVersion.parseOrNull(null))
        assertTrue(PluginVersion.matchesOriginalPattern("2.24.504"))
        assertFalse(PluginVersion.matchesOriginalPattern("2.24"))
    }

    // ------------------------------------------------------------------
    // Minimum-version gate
    // ------------------------------------------------------------------

    @Test
    fun gatePassesEveryPluginInstalledExactlyAtItsMinimum() {
        val installed = PluginId.all().associate { it.pluginName to it.minVersionString }
        val results = PluginMinVersionGate.evaluateAll(installed)
        assertEquals(6, results.size)
        assertTrue(results.values.all { it.status == PluginGateStatus.OK })
        assertTrue(PluginMinVersionGate.allOk(installed))
    }

    @Test
    fun gateReportsMissingAndBelowMinPerPlugin() {
        val installed = mapOf(
            "video_search_engine" to "1.4.72", // boundary: == min passes
            "site_extractor" to "2.24.503", // one patch below min
            "ffmpeg" to "7.0.0", // above min
            "youtube-data-adapter" to "1.1.101",
            "ad_infomobi" to "0.9.9"
            // ad_ifc absent entirely
        )
        val results = PluginMinVersionGate.evaluateAll(installed)
        assertEquals(PluginGateStatus.OK, results.getValue(PluginId.VIDEO_SEARCH_ENGINE).status)
        assertEquals(PluginGateStatus.BELOW_MIN, results.getValue(PluginId.SITE_EXTRACTOR).status)
        assertEquals(PluginGateStatus.OK, results.getValue(PluginId.FFMPEG).status)
        assertEquals(PluginGateStatus.OK, results.getValue(PluginId.YOUTUBE_DATA_ADAPTER).status)
        assertEquals(PluginGateStatus.BELOW_MIN, results.getValue(PluginId.AD_INFOMOBI).status)
        assertEquals(PluginGateStatus.MISSING, results.getValue(PluginId.AD_IFC).status)
        assertFalse(PluginMinVersionGate.allOk(installed))

        val single = PluginMinVersionGate.evaluate(PluginId.FFMPEG, null)
        assertEquals(PluginGateStatus.MISSING, single.status)
        assertNull(single.installed)
    }

    @Test
    fun infoCacheAdmitsOnlyValidInfosMeetingTheMinimum() {
        val cache = PluginInfoCache()
        assertFalse(cache.isNotEmpty())
        // Below minimum: not cached (the original's cache-admission rule).
        assertFalse(cache.put(PluginInfo("ffmpeg", "6.0.4")))
        assertNull(cache.get(PluginId.FFMPEG))
        // Exactly at minimum: cached.
        assertTrue(cache.put(PluginInfo("ffmpeg", "6.0.5")))
        assertEquals("6.0.5", cache.get(PluginId.FFMPEG)?.version)
        // Unknown plugin and unsupported info: not cached.
        assertFalse(cache.put(PluginInfo("no_such_plugin", "9.9.9")))
        assertFalse(cache.put(PluginInfo("ad_ifc", "1.0.0", supported = false)))
        assertEquals("PLUGIN_INFO_ffmpeg", PluginInfoCache.storageKey("ffmpeg"))
    }

    // ------------------------------------------------------------------
    // Hot-swap runtime
    // ------------------------------------------------------------------

    @Test
    fun hotSwapReplacesActiveVersionAndClosesOldHandle() {
        val runtime = PluginRuntime()
        val oldHandle = FakeHandle("site_extractor-2.24.504")
        val first = runtime.installOrSwap(PluginId.SITE_EXTRACTOR, PluginVersion.parse("2.24.504"), oldHandle)
        assertNull(first)
        assertEquals(PluginVersion.parse("2.24.504"), runtime.activeVersion(PluginId.SITE_EXTRACTOR))

        val newHandle = FakeHandle("site_extractor-2.25.0")
        val replaced = runtime.installOrSwap(PluginId.SITE_EXTRACTOR, PluginVersion.parse("2.25.0"), newHandle)

        // Lookups see the new version without restart; the old handle was released.
        assertEquals(PluginVersion.parse("2.25.0"), runtime.activeVersion(PluginId.SITE_EXTRACTOR))
        assertSame(newHandle, runtime.active(PluginId.SITE_EXTRACTOR)?.handle)
        assertTrue(oldHandle.closed)
        assertFalse(newHandle.closed)
        assertEquals(PluginVersion.parse("2.24.504"), replaced?.version)
        assertSame(oldHandle, replaced?.handle)
        assertEquals(
            mapOf("site_extractor" to "2.25.0"),
            runtime.currentVersionMap()
        )
    }

    @Test
    fun hotSwapIsRefusedForPluginsWithoutHotSwapSupportOnceActive() {
        val runtime = PluginRuntime()
        runtime.installOrSwap(PluginId.FFMPEG, PluginVersion.parse("6.0.5"), FakeHandle("ffmpeg-6.0.5"))
        assertFailsWith<PluginHotSwapException> {
            runtime.installOrSwap(PluginId.FFMPEG, PluginVersion.parse("6.1.0"), FakeHandle("ffmpeg-6.1.0"))
        }
        // The refused swap leaves the active incarnation untouched.
        assertEquals(PluginVersion.parse("6.0.5"), runtime.activeVersion(PluginId.FFMPEG))
    }

    // ------------------------------------------------------------------
    // Update manager
    // ------------------------------------------------------------------

    @Test
    fun updateRetryCapThreeFailuresLandsInTerminalFailedUntilReset() {
        val runtime = PluginRuntime()
        runtime.installOrSwap(PluginId.SITE_EXTRACTOR, PluginVersion.parse("2.24.504"), FakeHandle("old"))
        val source = FakeSource(latest = PluginVersion.parse("2.25.0"), failFetch = true)
        val manager = PluginUpdateManager(source, runtime, nowMillis = { 42L })

        assertFalse(manager.update(PluginId.SITE_EXTRACTOR))
        assertEquals(1, manager.state(PluginId.SITE_EXTRACTOR).failedAttempts)
        assertEquals(PluginUpdateStatus.UPDATE_AVAILABLE, manager.status(PluginId.SITE_EXTRACTOR))

        assertFalse(manager.update(PluginId.SITE_EXTRACTOR))
        assertEquals(2, manager.state(PluginId.SITE_EXTRACTOR).failedAttempts)

        assertFalse(manager.update(PluginId.SITE_EXTRACTOR))
        assertEquals(3, manager.state(PluginId.SITE_EXTRACTOR).failedAttempts)
        assertEquals(PluginUpdateStatus.FAILED, manager.status(PluginId.SITE_EXTRACTOR))
        assertEquals(3, source.fetchCalls)

        // Terminal: further attempts are refused without touching the source.
        assertFalse(manager.update(PluginId.SITE_EXTRACTOR))
        assertEquals(3, source.fetchCalls)
        assertEquals(PluginUpdateStatus.FAILED, manager.status(PluginId.SITE_EXTRACTOR))
        // The failed updates never disturbed the active version.
        assertEquals(PluginVersion.parse("2.24.504"), runtime.activeVersion(PluginId.SITE_EXTRACTOR))

        // Reset is the only way out; afterwards an update can succeed.
        manager.reset(PluginId.SITE_EXTRACTOR)
        assertEquals(PluginUpdateStatus.IDLE, manager.status(PluginId.SITE_EXTRACTOR))
        assertEquals(0, manager.state(PluginId.SITE_EXTRACTOR).failedAttempts)
        source.failFetch = false
        assertTrue(manager.update(PluginId.SITE_EXTRACTOR))
        assertEquals(PluginUpdateStatus.INSTALLED, manager.status(PluginId.SITE_EXTRACTOR))
        assertEquals(PluginVersion.parse("2.25.0"), runtime.activeVersion(PluginId.SITE_EXTRACTOR))
    }

    @Test
    fun successfulUpdateHotSwapsTheActiveVersion() {
        val runtime = PluginRuntime()
        val oldHandle = FakeHandle("youtube-data-adapter-1.1.101")
        runtime.installOrSwap(PluginId.YOUTUBE_DATA_ADAPTER, PluginVersion.parse("1.1.101"), oldHandle)
        val seenStatuses = mutableListOf<PluginUpdateStatus>()
        val source = FakeSource(latest = PluginVersion.parse("1.2.0"))
        val manager = PluginUpdateManager(
            source, runtime,
            nowMillis = { 7L },
            onStatusChanged = { _, status -> seenStatuses += status }
        )

        val check = manager.checkForUpdate(PluginId.YOUTUBE_DATA_ADAPTER)
        assertEquals(PluginUpdateStatus.UPDATE_AVAILABLE, check.status)
        assertEquals(PluginVersion.parse("1.2.0"), check.availableVersion)
        assertEquals(7L, check.lastCheckedMillis)

        assertTrue(manager.update(PluginId.YOUTUBE_DATA_ADAPTER))
        assertEquals(PluginUpdateStatus.INSTALLED, manager.status(PluginId.YOUTUBE_DATA_ADAPTER))
        assertEquals(0, manager.state(PluginId.YOUTUBE_DATA_ADAPTER).failedAttempts)
        // Hot swap: the runtime now serves the new version, old handle closed.
        assertEquals(PluginVersion.parse("1.2.0"), runtime.activeVersion(PluginId.YOUTUBE_DATA_ADAPTER))
        assertTrue(oldHandle.closed)
        assertTrue(seenStatuses.contains(PluginUpdateStatus.DOWNLOADING))
        assertTrue(seenStatuses.contains(PluginUpdateStatus.READY_TO_INSTALL))
    }

    @Test
    fun checkFindsNoUpdateWhenOfferedVersionIsNotNewerOrBelowMinimum() {
        val runtime = PluginRuntime()
        runtime.installOrSwap(PluginId.VIDEO_SEARCH_ENGINE, PluginVersion.parse("1.4.72"), null)
        val sameSource = FakeSource(latest = PluginVersion.parse("1.4.72"))
        val manager = PluginUpdateManager(sameSource, runtime, nowMillis = { 1L })
        val same = manager.checkForUpdate(PluginId.VIDEO_SEARCH_ENGINE)
        assertEquals(PluginUpdateStatus.IDLE, same.status)
        assertNull(same.availableVersion)
        assertFalse(manager.update(PluginId.VIDEO_SEARCH_ENGINE))

        // An offered version below the registry minimum is never admissible.
        val lowSource = FakeSource(latest = PluginVersion.parse("1.0.0"))
        val lowManager = PluginUpdateManager(lowSource, PluginRuntime(), nowMillis = { 1L })
        val low = lowManager.checkForUpdate(PluginId.AD_INFOMOBI)
        assertEquals(PluginUpdateStatus.IDLE, low.status)
        assertNull(low.availableVersion)
    }

    @Test
    fun activePluginHolderCarriesVersionAndHandle() {
        val handle = FakeHandle("ad_ifc-1.0.0")
        val active = ActivePlugin(PluginId.AD_IFC, PluginVersion.parse("1.0.0"), handle)
        assertEquals(PluginId.AD_IFC, active.plugin)
        assertEquals("1.0.0", active.version.toString())
        assertSame(handle, active.handle)
    }
}
