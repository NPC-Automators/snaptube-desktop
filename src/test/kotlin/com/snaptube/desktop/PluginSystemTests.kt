package com.snaptube.desktop

import com.snaptube.desktop.platform.ActivePlugin
import com.snaptube.desktop.platform.FilePluginInfoStore
import com.snaptube.desktop.platform.InMemoryPluginInfoStore
import com.snaptube.desktop.platform.PluginHotSwapException
import com.snaptube.desktop.platform.PluginId
import com.snaptube.desktop.platform.PluginInfo
import com.snaptube.desktop.platform.PluginInfoCache
import com.snaptube.desktop.platform.PluginInfoJson
import com.snaptube.desktop.platform.PluginInstallationStatus
import com.snaptube.desktop.platform.PluginMinVersionGate
import com.snaptube.desktop.platform.PluginRuntime
import com.snaptube.desktop.platform.PluginStatus
import com.snaptube.desktop.platform.PluginStatusResolver
import com.snaptube.desktop.platform.PluginUpdateManager
import com.snaptube.desktop.platform.PluginUpdateSource
import com.snaptube.desktop.platform.PluginVersion
import java.io.Closeable
import kotlin.io.path.createTempDirectory
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertSame
import kotlin.test.assertTrue

/**
 * Wave K6-1 tests: plugin gate fidelity — the `ck8` version comparator
 * and minimum gate, `ck8.w` cache admission, the `a.z` [PluginStatus]
 * machine, FAILED per-attempt auto-retry with the 3 → 1 counter wrap,
 * the `PluginId.p` hot-swap gate, and the PluginInfoCache persistence
 * seam. Pure JVM, no fixtures on disk (except the file-store test's
 * temp directory).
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

    /** Scriptable [PluginUpdateSource]: a fixed offered version, fetches/checks that can be told to fail. */
    private class FakeSource(
        var latest: PluginVersion?,
        var failFetch: Boolean = false,
        var failCheck: Boolean = false,
        var handleFactory: (PluginId, PluginVersion) -> Any? = { _, v -> FakeHandle("handle-$v") }
    ) : PluginUpdateSource {
        var fetchCalls: Int = 0
            private set
        var latestCalls: Int = 0
            private set

        override fun latestVersion(plugin: PluginId): PluginVersion? {
            latestCalls++
            if (failCheck) throw IllegalStateException("simulated check failure")
            return latest
        }

        override fun fetchHandle(plugin: PluginId, version: PluginVersion): Any? {
            fetchCalls++
            if (failFetch) throw IllegalStateException("simulated fetch failure")
            return handleFactory(plugin, version)
        }
    }

    /** A `ck8.w`-valid supported info for [name] at [version] (all structural fields present). */
    private fun validInfo(name: String, version: String, supported: Boolean? = true) = PluginInfo(
        name = name,
        version = version,
        supported = supported,
        url = "https://example.invalid/$name-$version.apk",
        md5 = "0123456789abcdef0123456789abcdef",
        cpuAbi = "arm64-v8a",
        size = 4242L
    )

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
    // Version comparison (ck8.d / ck8.u / ck8.y)
    // ------------------------------------------------------------------

    @Test
    fun versionComparisonFollowsTheCk8Comparator() {
        // First differing segment compared numerically (string compare would invert these).
        assertTrue(PluginVersion.parse("2.24.504") > PluginVersion.parse("2.9.9"))
        assertTrue(PluginVersion.parse("2.9.9") < PluginVersion.parse("2.24.504"))
        assertTrue(PluginVersion.parse("1.0.103") > PluginVersion.parse("1.0.99"))
        assertTrue(PluginVersion.parse("6.0.5") > PluginVersion.parse("6.0.4"))
        assertTrue(PluginVersion.parse("10.0.0") > PluginVersion.parse("9.9.9"))
        assertEquals(0, PluginVersion.parse("1.4.72").compareTo(PluginVersion.parse("1.4.72")))
        assertEquals(PluginVersion.parse("1.4.72"), PluginVersion.parse("1.4.72"))
        assertEquals("2.24.504", PluginVersion.parse("2.24.504").toString())
    }

    @Test
    fun versionPrefixRuleShorterIsSmallerWithNoZeroPaddingEquality() {
        // ck8.d: one version a strict prefix of the other -> signum(length difference).
        assertTrue(PluginVersion.parse("1.0") < PluginVersion.parse("1.0.0"))
        assertTrue(PluginVersion.parse("1.0.0") > PluginVersion.parse("1.0"))
        assertFalse(PluginVersion.parse("1.0") == PluginVersion.parse("1.0.0"))
        // Through ck8.y: "1.0.0" meets a "1.0" minimum, but "1.0" does NOT meet "1.0.0".
        assertTrue(PluginVersion.parse("1.0.0").isAtLeast(PluginVersion.parse("1.0")))
        assertFalse(PluginVersion.parse("1.0").isAtLeast(PluginVersion.parse("1.0.0")))
    }

    @Test
    fun versionComparatorFallsBackToLengthSignumForNonNumericSegments() {
        // ck8.d catches NumberFormatException on the first differing pair
        // and returns signum(length difference) instead.
        val shorter = PluginVersion(listOf("1", "x"))
        val longer = PluginVersion(listOf("1", "y", "0"))
        assertTrue(shorter < longer)
        assertTrue(longer > shorter)
        val sameLength = PluginVersion(listOf("1", "y"))
        assertEquals(0, shorter.compareTo(sameLength))
    }

    @Test
    fun crossMajorOfferIsRejectedByTheMinimumGate() {
        // ck8.u: first segments must be STRING-equal, so 7.0.0 does not
        // satisfy ffmpeg's 6.0.5 minimum even though it is numerically larger.
        assertFalse(PluginVersion.parse("7.0.0").isAtLeast(PluginId.FFMPEG.minVersion))
        assertFalse(PluginVersion.parse("7.0.0").hasSameFirstSegment(PluginId.FFMPEG.minVersion))
        assertTrue(PluginVersion.parse("6.0.5").isAtLeast(PluginId.FFMPEG.minVersion))
        assertTrue(PluginVersion.parse("6.1.0").isAtLeast(PluginId.FFMPEG.minVersion))
        assertFalse(PluginVersion.parse("6.0.4").isAtLeast(PluginId.FFMPEG.minVersion))
        assertFalse(PluginVersion.parse("5.9.9").isAtLeast(PluginId.FFMPEG.minVersion))
        // Same-major larger is fine where the major matches.
        assertTrue(PluginVersion.parse("2.25.0").isAtLeast(PluginId.SITE_EXTRACTOR.minVersion))
        assertFalse(PluginVersion.parse("3.0.0").isAtLeast(PluginId.SITE_EXTRACTOR.minVersion))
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
    // Minimum-version gate (ck8.o slice of the status machine)
    // ------------------------------------------------------------------

    @Test
    fun gatePassesEveryPluginInstalledExactlyAtItsMinimum() {
        val installed = PluginId.all().associate { it.pluginName to it.minVersionString }
        val results = PluginMinVersionGate.evaluateAll(installed)
        assertEquals(6, results.size)
        assertTrue(results.values.all { it == PluginStatus.INSTALLED })
        assertTrue(PluginMinVersionGate.allOk(installed))
    }

    @Test
    fun gateReportsNotInstalledForMissingBelowMinAndCrossMajor() {
        val installed = mapOf(
            "video_search_engine" to "1.4.72", // boundary: == min passes (ck8.y <= 0)
            "site_extractor" to "2.24.503", // one patch below min: ck8.o never surfaces it
            "ffmpeg" to "7.0.0", // cross-major: rejected by ck8.u despite being larger
            "youtube-data-adapter" to "1.1.101",
            "ad_infomobi" to "0.9.9" // below min AND cross-major
            // ad_ifc absent entirely
        )
        val results = PluginMinVersionGate.evaluateAll(installed)
        assertEquals(PluginStatus.INSTALLED, results.getValue(PluginId.VIDEO_SEARCH_ENGINE))
        assertEquals(PluginStatus.NOT_INSTALLED, results.getValue(PluginId.SITE_EXTRACTOR))
        assertEquals(PluginStatus.NOT_INSTALLED, results.getValue(PluginId.FFMPEG))
        assertEquals(PluginStatus.INSTALLED, results.getValue(PluginId.YOUTUBE_DATA_ADAPTER))
        assertEquals(PluginStatus.NOT_INSTALLED, results.getValue(PluginId.AD_INFOMOBI))
        assertEquals(PluginStatus.NOT_INSTALLED, results.getValue(PluginId.AD_IFC))
        assertFalse(PluginMinVersionGate.allOk(installed))
        assertEquals(PluginStatus.NOT_INSTALLED, PluginMinVersionGate.evaluate(PluginId.FFMPEG, null))
        assertEquals(PluginStatus.NOT_INSTALLED, PluginMinVersionGate.evaluate(PluginId.FFMPEG, "junk"))
    }

    // ------------------------------------------------------------------
    // Status machine (a.z)
    // ------------------------------------------------------------------

    @Test
    fun statusMachineBasicTransitions() {
        // Nothing installed, no info.
        assertEquals(
            PluginStatus.NOT_INSTALLED,
            PluginStatusResolver.compute(PluginId.FFMPEG, null, null)
        )
        // Local backup counts as INSTALLED, at the required minimum.
        assertEquals(
            PluginStatus.INSTALLED,
            PluginStatusResolver.compute(PluginId.SITE_EXTRACTOR, null, null)
        )
        // On-disk version installed.
        assertEquals(
            PluginStatus.INSTALLED,
            PluginStatusResolver.compute(PluginId.FFMPEG, "6.0.5", null)
        )
        // Supported, newer cached info over an installed version -> NEED_UPGRADE.
        assertEquals(
            PluginStatus.NEED_UPGRADE,
            PluginStatusResolver.compute(PluginId.FFMPEG, "6.0.5", validInfo("ffmpeg", "6.1.0"))
        )
        // Supported, same-version info -> stays INSTALLED (ck8.v is strict <).
        assertEquals(
            PluginStatus.INSTALLED,
            PluginStatusResolver.compute(PluginId.FFMPEG, "6.0.5", validInfo("ffmpeg", "6.0.5"))
        )
        // Supported info over nothing installed -> NEED_UPGRADE (ck8.v empty rule).
        assertEquals(
            PluginStatus.NEED_UPGRADE,
            PluginStatusResolver.compute(PluginId.FFMPEG, null, validInfo("ffmpeg", "6.0.5"))
        )
        // Cross-major info is NOT an upgrade (ck8.v requires ck8.u).
        assertEquals(
            PluginStatus.INSTALLED,
            PluginStatusResolver.compute(PluginId.FFMPEG, "6.0.5", validInfo("ffmpeg", "7.0.0"))
        )
    }

    @Test
    fun statusMachineUnsupportedOnlyWhenNotInstalledAndInfoUnsupported() {
        val unsupported = validInfo("ffmpeg", "6.0.5", supported = false)
        assertEquals(
            PluginStatus.UNSUPPORTED,
            PluginStatusResolver.compute(PluginId.FFMPEG, null, unsupported)
        )
        // An installed plugin stays INSTALLED even with an unsupported info.
        assertEquals(
            PluginStatus.INSTALLED,
            PluginStatusResolver.compute(PluginId.FFMPEG, "6.0.5", unsupported)
        )
        // A local-backup plugin likewise stays INSTALLED.
        assertEquals(
            PluginStatus.INSTALLED,
            PluginStatusResolver.compute(
                PluginId.SITE_EXTRACTOR, null, validInfo("site_extractor", "2.24.504", supported = false)
            )
        )
    }

    // ------------------------------------------------------------------
    // Info cache admission (ck8.w + PluginInfoCache.d)
    // ------------------------------------------------------------------

    @Test
    fun infoCacheAdmitsSupportedFalseInfos() {
        val cache = PluginInfoCache()
        assertFalse(cache.isNotEmpty())
        // K5 refused this; ck8.w ADMITs a supported=false info as-is —
        // that admission is exactly how UNSUPPORTED arises in a.z.
        val unsupported = PluginInfo("ad_ifc", "1.0.0", supported = false)
        assertTrue(cache.put(unsupported))
        assertEquals(unsupported, cache.get(PluginId.AD_IFC))
        assertEquals(PluginStatus.UNSUPPORTED, PluginStatusResolver.compute(PluginId.AD_IFC, null, cache.get(PluginId.AD_IFC)))
    }

    @Test
    fun infoCacheAdmissionIsCk8WOnlyNoMinimumCheck() {
        val cache = PluginInfoCache()
        // PluginInfoCache.d checks ck8.w only: a below-minimum but
        // structurally valid info IS cached (the minimum test lives in
        // the read-back path of b, and in ck8.j's download creation).
        assertTrue(cache.put(validInfo("ffmpeg", "6.0.4")))
        assertEquals("6.0.4", cache.get(PluginId.FFMPEG)?.version)
        // Structurally invalid supported=true infos (ck8.w) are refused:
        // missing cpu_abi / url / md5.
        assertFalse(cache.put(PluginInfo("ffmpeg", "6.0.5", supported = true)))
        assertFalse(cache.put(validInfo("ffmpeg", "6.0.5").copy(cpuAbi = "")))
        assertFalse(cache.put(validInfo("ffmpeg", "6.0.5").copy(url = null)))
        assertFalse(cache.put(validInfo("ffmpeg", "6.0.5").copy(md5 = "")))
        // supported == null is invalid in ck8.w; empty name likewise.
        assertFalse(cache.put(validInfo("ffmpeg", "6.0.5", supported = null)))
        assertFalse(cache.put(PluginInfo("", "1.0.0", supported = false)))
        assertEquals("PLUGIN_INFO_ffmpeg", PluginInfoCache.storageKey("ffmpeg"))
    }

    @Test
    fun pluginInfoStructuralValidityMatchesCk8W() {
        assertTrue(validInfo("ffmpeg", "6.0.5").isStructurallyValid())
        // size is NOT part of ck8.w.
        assertTrue(validInfo("ffmpeg", "6.0.5").copy(size = null).isStructurallyValid())
        assertTrue(PluginInfo("ffmpeg", "", supported = false).isStructurallyValid())
        assertFalse(PluginInfo("ffmpeg", "6.0.5", supported = null).isStructurallyValid())
    }

    // ------------------------------------------------------------------
    // Cache persistence seam (PluginInfoCache.b read-back)
    // ------------------------------------------------------------------

    @Test
    fun persistenceRoundTripThroughTheStore() {
        val store = InMemoryPluginInfoStore()
        val cache = PluginInfoCache(store)
        val info = validInfo("ffmpeg", "6.0.5")
        assertTrue(cache.put(info))
        // Written under the original's key, as Gson-shaped JSON with cpu_abi.
        val persisted = requireNotNull(store.read("PLUGIN_INFO_ffmpeg")) { "info must be persisted" }
        assertTrue(persisted.contains("\"cpu_abi\":\"arm64-v8a\""), "persisted: $persisted")
        assertTrue(persisted.contains("\"size\":4242"), "persisted: $persisted")
        assertEquals(info, PluginInfoJson.decode(persisted))
        // A fresh cache over the same store reads it back on a memory miss.
        val fresh = PluginInfoCache(store)
        assertFalse(fresh.isNotEmpty())
        assertEquals(info, fresh.get(PluginId.FFMPEG))
        assertTrue(fresh.isNotEmpty(), "admissible read-back is re-cached in memory (b)")
    }

    @Test
    fun persistenceReadBackReturnsBelowMinInfoWithoutMemoryCachingIt() {
        val store = InMemoryPluginInfoStore()
        // Written straight to the store, as a previous process's d() would.
        store.write("PLUGIN_INFO_ffmpeg", PluginInfoJson.encode(validInfo("ffmpeg", "6.0.4")))
        val cache = PluginInfoCache(store)
        // b() returns the persisted info even though ck8.y fails...
        val info = cache.get(PluginId.FFMPEG)
        assertEquals("6.0.4", info?.version)
        // ...but only memory-caches infos passing ck8.w AND ck8.y.
        assertFalse(cache.isNotEmpty())
        assertTrue(cache.snapshot().isEmpty())
    }

    @Test
    fun persistenceReadBackDrivesGateDecisionsWhenFetchFails() {
        val store = InMemoryPluginInfoStore()
        store.write(
            "PLUGIN_INFO_ffmpeg",
            PluginInfoJson.encode(PluginInfo("ffmpeg", "6.0.5", supported = false))
        )
        store.write(
            "PLUGIN_INFO_site_extractor",
            PluginInfoJson.encode(validInfo("site_extractor", "2.25.0"))
        )
        // Fresh process: memory is empty, the fetch has failed — the
        // persisted infos still drive the a.z status computation.
        val cache = PluginInfoCache(store)
        assertEquals(
            PluginStatus.UNSUPPORTED,
            PluginStatusResolver.compute(PluginId.FFMPEG, null, cache.get(PluginId.FFMPEG))
        )
        assertEquals(
            PluginStatus.NEED_UPGRADE,
            PluginStatusResolver.compute(PluginId.SITE_EXTRACTOR, "2.24.504", cache.get(PluginId.SITE_EXTRACTOR))
        )
    }

    @Test
    fun fileStorePersistsInfosAcrossCacheInstances() {
        val dir = createTempDirectory("plugin-info-store").toFile()
        val info = validInfo("youtube-data-adapter", "1.2.0")
        val first = PluginInfoCache(FilePluginInfoStore(dir))
        assertTrue(first.put(info))
        assertTrue(dir.listFiles()?.any { it.name == "PLUGIN_INFO_youtube-data-adapter.json" } == true)
        val second = PluginInfoCache(FilePluginInfoStore(dir))
        assertEquals(info, second.get(PluginId.YOUTUBE_DATA_ADAPTER))
    }

    @Test
    fun malformedPersistedJsonYieldsNullOnReadBack() {
        val store = InMemoryPluginInfoStore()
        store.write("PLUGIN_INFO_ffmpeg", "{not json")
        assertNull(PluginInfoCache(store).get(PluginId.FFMPEG))
        assertNull(PluginInfoJson.decode(""))
        assertNull(PluginInfoJson.decode("[1,2]"))
    }

    // ------------------------------------------------------------------
    // Hot-swap runtime (PluginId.p)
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

        assertEquals(PluginVersion.parse("2.25.0"), runtime.activeVersion(PluginId.SITE_EXTRACTOR))
        assertSame(newHandle, runtime.active(PluginId.SITE_EXTRACTOR)?.handle)
        assertTrue(oldHandle.closed)
        assertFalse(newHandle.closed)
        assertEquals(PluginVersion.parse("2.24.504"), replaced?.version)
        assertSame(oldHandle, replaced?.handle)
        assertEquals("2.25.0", runtime.currentVersionWithBackup(PluginId.SITE_EXTRACTOR))
        assertEquals(setOf("2.24.504", "2.25.0"), runtime.versionsInUse(PluginId.SITE_EXTRACTOR))
    }

    @Test
    fun hotSwapIsRefusedForPluginsWithoutHotSwapSupportOnceActive() {
        val runtime = PluginRuntime()
        runtime.installOrSwap(PluginId.FFMPEG, PluginVersion.parse("6.0.5"), FakeHandle("ffmpeg-6.0.5"))
        assertFailsWith<PluginHotSwapException> {
            runtime.installOrSwap(PluginId.FFMPEG, PluginVersion.parse("6.1.0"), FakeHandle("ffmpeg-6.1.0"))
        }
        assertEquals(PluginVersion.parse("6.0.5"), runtime.activeVersion(PluginId.FFMPEG))
    }

    @Test
    fun tryLoadNewestVersionFollowsThePluginIdPGate() {
        val runtime = PluginRuntime()
        var loadCalls = 0
        val load: (PluginVersion) -> Any? = { v -> loadCalls++; FakeHandle("h-$v") }

        // Not yet supported: the gate is open even without hot-swap support.
        assertTrue(runtime.tryLoadNewestVersion(PluginId.FFMPEG, PluginVersion.parse("6.0.5"), load))
        assertEquals(1, loadCalls)
        assertTrue(runtime.isSupported(PluginId.FFMPEG))
        // Now supported AND no hot swap: p() does nothing at all.
        assertFalse(runtime.tryLoadNewestVersion(PluginId.FFMPEG, PluginVersion.parse("6.1.0"), load))
        assertEquals(1, loadCalls)
        assertEquals(PluginVersion.parse("6.0.5"), runtime.activeVersion(PluginId.FFMPEG))

        // A hot-swap plugin reloads in place after becoming supported.
        assertTrue(runtime.tryLoadNewestVersion(PluginId.SITE_EXTRACTOR, PluginVersion.parse("2.24.504"), load))
        val firstHandle = runtime.active(PluginId.SITE_EXTRACTOR)?.handle as FakeHandle
        assertTrue(runtime.tryLoadNewestVersion(PluginId.SITE_EXTRACTOR, PluginVersion.parse("2.25.0"), load))
        assertEquals(PluginVersion.parse("2.25.0"), runtime.activeVersion(PluginId.SITE_EXTRACTOR))
        assertTrue(firstHandle.closed)
        assertEquals(setOf("2.24.504", "2.25.0"), runtime.versionsInUse(PluginId.SITE_EXTRACTOR))

        // Empty version and failing loads are refused without state change.
        assertFalse(runtime.tryLoadNewestVersion(PluginId.AD_IFC, null, load))
        assertFalse(
            runtime.tryLoadNewestVersion(PluginId.AD_IFC, PluginVersion.parse("1.0.0")) {
                throw IllegalStateException("load boom")
            }
        )
        assertNull(runtime.activeVersion(PluginId.AD_IFC))
        assertFalse(runtime.isSupported(PluginId.AD_IFC))
    }

    @Test
    fun currentVersionWithBackupFallsBackToTheRequiredMinimum() {
        val runtime = PluginRuntime()
        assertEquals("2.24.504", runtime.currentVersionWithBackup(PluginId.SITE_EXTRACTOR))
        assertNull(runtime.currentVersionWithBackup(PluginId.FFMPEG))
        runtime.installOrSwap(PluginId.FFMPEG, PluginVersion.parse("6.0.5"), null)
        assertEquals("6.0.5", runtime.currentVersionWithBackup(PluginId.FFMPEG))
    }

    // ------------------------------------------------------------------
    // Update manager: FAILED as a per-attempt event (a.A / a.m)
    // ------------------------------------------------------------------

    @Test
    fun failedAttemptsAutoRetryUpToThreeThenStopWithoutTerminalState() {
        val runtime = PluginRuntime()
        runtime.installOrSwap(PluginId.SITE_EXTRACTOR, PluginVersion.parse("2.24.504"), FakeHandle("old"))
        val source = FakeSource(latest = PluginVersion.parse("2.25.0"), failFetch = true)
        val manager = PluginUpdateManager(source, runtime, nowMillis = { 42L })

        // One update() call: initiation 1 fails -> FAILED event -> auto-retry
        // while a.m allows (counts 1, 2) -> initiation 3 fails -> a.m refuses.
        assertFalse(manager.update(PluginId.SITE_EXTRACTOR))
        assertEquals(3, source.fetchCalls)
        assertEquals(3, manager.attemptCount(PluginId.SITE_EXTRACTOR))
        assertEquals(PluginInstallationStatus.FAILED, manager.state(PluginId.SITE_EXTRACTOR).lastInstallationStatus)
        assertFalse(manager.canRetry(PluginId.SITE_EXTRACTOR))
        // NOT a terminal FAILED state: the status machine still reports the
        // installed plugin, and there is no reset() — the next explicit
        // update wraps the counter 3 -> 1 and tries again.
        assertEquals(PluginStatus.INSTALLED, manager.status(PluginId.SITE_EXTRACTOR))
        assertEquals(PluginVersion.parse("2.24.504"), runtime.activeVersion(PluginId.SITE_EXTRACTOR))

        source.failFetch = false
        assertTrue(manager.update(PluginId.SITE_EXTRACTOR))
        assertEquals(1, manager.attemptCount(PluginId.SITE_EXTRACTOR), "counter wraps 3 -> 1 on a new initiation")
        assertEquals(PluginStatus.INSTALLED, manager.status(PluginId.SITE_EXTRACTOR))
        assertEquals(PluginInstallationStatus.SUCCESS, manager.state(PluginId.SITE_EXTRACTOR).lastInstallationStatus)
        assertEquals(PluginVersion.parse("2.25.0"), runtime.activeVersion(PluginId.SITE_EXTRACTOR))
    }

    @Test
    fun attemptCounterWrapsThreeToOneOnNewInitiation() {
        val manager = PluginUpdateManager(FakeSource(latest = null), PluginRuntime())
        assertNull(manager.attemptCount(PluginId.FFMPEG))
        assertTrue(manager.canRetry(PluginId.FFMPEG))
        assertEquals(1, manager.beginDownloadAttempt(PluginId.FFMPEG))
        assertEquals(2, manager.beginDownloadAttempt(PluginId.FFMPEG))
        assertEquals(3, manager.beginDownloadAttempt(PluginId.FFMPEG))
        assertFalse(manager.canRetry(PluginId.FFMPEG))
        // a.A: a recorded count of 3 is replaced by 1 on the next initiation.
        assertEquals(1, manager.beginDownloadAttempt(PluginId.FFMPEG))
        assertTrue(manager.canRetry(PluginId.FFMPEG))
    }

    @Test
    fun externalFailedEventAutoRetriesWhileTheCounterAllows() {
        val runtime = PluginRuntime()
        runtime.installOrSwap(PluginId.SITE_EXTRACTOR, PluginVersion.parse("2.24.504"), FakeHandle("old"))
        val source = FakeSource(latest = PluginVersion.parse("2.25.0"), failFetch = true)
        val manager = PluginUpdateManager(source, runtime, nowMillis = { 1L })
        manager.checkForUpdate(PluginId.SITE_EXTRACTOR)
        assertEquals(PluginStatus.NEED_UPGRADE, manager.status(PluginId.SITE_EXTRACTOR))

        // The task listener's FAILED branch: can-retry -> immediate download.
        assertFalse(manager.onInstallationEvent(PluginId.SITE_EXTRACTOR, PluginInstallationStatus.FAILED, "task failed"))
        assertEquals(3, source.fetchCalls)
        // Counter exhausted: a further FAILED event initiates nothing.
        assertFalse(manager.onInstallationEvent(PluginId.SITE_EXTRACTOR, PluginInstallationStatus.FAILED, "task failed again"))
        assertEquals(3, source.fetchCalls)
    }

    @Test
    fun checkFailureDoesNotCountAsAnAttempt() {
        val source = FakeSource(latest = PluginVersion.parse("2.25.0"), failCheck = true)
        val manager = PluginUpdateManager(source, PluginRuntime(), nowMillis = { 1L })
        val state = manager.checkForUpdate(PluginId.SITE_EXTRACTOR)
        assertEquals("simulated check failure", state.lastError)
        assertNull(manager.attemptCount(PluginId.SITE_EXTRACTOR))
        assertEquals(0, state.attemptCount)
        assertNull(state.lastInstallationStatus)
        assertTrue(manager.canRetry(PluginId.SITE_EXTRACTOR))
        // And a later healthy check still works.
        source.failCheck = false
        val ok = manager.checkForUpdate(PluginId.SITE_EXTRACTOR)
        assertEquals(PluginStatus.NEED_UPGRADE, ok.status)
        assertEquals(PluginVersion.parse("2.25.0"), ok.availableVersion)
    }

    @Test
    fun successfulUpdateHotSwapsTheActiveVersion() {
        val runtime = PluginRuntime()
        val oldHandle = FakeHandle("youtube-data-adapter-1.1.101")
        runtime.installOrSwap(PluginId.YOUTUBE_DATA_ADAPTER, PluginVersion.parse("1.1.101"), oldHandle)
        val seenStatuses = mutableListOf<PluginStatus>()
        val source = FakeSource(latest = PluginVersion.parse("1.2.0"))
        val manager = PluginUpdateManager(
            source, runtime,
            nowMillis = { 7L },
            onStatusChanged = { _, status -> seenStatuses += status }
        )

        val check = manager.checkForUpdate(PluginId.YOUTUBE_DATA_ADAPTER)
        assertEquals(PluginStatus.NEED_UPGRADE, check.status)
        assertEquals(PluginVersion.parse("1.2.0"), check.availableVersion)
        assertEquals(7L, check.lastCheckedMillis)

        assertTrue(manager.update(PluginId.YOUTUBE_DATA_ADAPTER))
        assertEquals(PluginStatus.INSTALLED, manager.status(PluginId.YOUTUBE_DATA_ADAPTER))
        assertEquals(PluginVersion.parse("1.2.0"), runtime.activeVersion(PluginId.YOUTUBE_DATA_ADAPTER))
        assertTrue(oldHandle.closed)
        assertTrue(seenStatuses.contains(PluginStatus.NEED_UPGRADE))
        assertTrue(seenStatuses.contains(PluginStatus.INSTALLED))
    }

    @Test
    fun checkFindsNoUpdateWhenOfferedVersionIsNotNewerBelowMinimumOrCrossMajor() {
        val runtime = PluginRuntime()
        runtime.installOrSwap(PluginId.VIDEO_SEARCH_ENGINE, PluginVersion.parse("1.4.72"), null)
        val sameSource = FakeSource(latest = PluginVersion.parse("1.4.72"))
        val manager = PluginUpdateManager(sameSource, runtime, nowMillis = { 1L })
        val same = manager.checkForUpdate(PluginId.VIDEO_SEARCH_ENGINE)
        assertEquals(PluginStatus.INSTALLED, same.status)
        assertNull(same.availableVersion)
        assertFalse(manager.update(PluginId.VIDEO_SEARCH_ENGINE))

        // Below the registry minimum: never admissible (ck8.j's ck8.y test).
        val lowManager = PluginUpdateManager(FakeSource(latest = PluginVersion.parse("1.0.0")), PluginRuntime(), nowMillis = { 1L })
        val low = lowManager.checkForUpdate(PluginId.AD_INFOMOBI)
        assertNull(low.availableVersion)
        assertFalse(lowManager.update(PluginId.AD_INFOMOBI))

        // Cross-major over the minimum: also inadmissible under ck8.y.
        val crossManager = PluginUpdateManager(FakeSource(latest = PluginVersion.parse("7.0.0")), PluginRuntime(), nowMillis = { 1L })
        val cross = crossManager.checkForUpdate(PluginId.FFMPEG)
        assertNull(cross.availableVersion)
        assertFalse(crossManager.update(PluginId.FFMPEG))
    }

    @Test
    fun updateForNonHotSwapPluginAlreadySupportedIsGatedByP() {
        val runtime = PluginRuntime()
        runtime.installOrSwap(PluginId.FFMPEG, PluginVersion.parse("6.0.5"), FakeHandle("ffmpeg-6.0.5"))
        val source = FakeSource(latest = PluginVersion.parse("6.1.0"))
        val manager = PluginUpdateManager(source, runtime, nowMillis = { 1L })
        // The check sees the upgrade, but PluginId.p refuses the reload
        // (supported + no hot swap): attempts happen, nothing changes.
        assertEquals(PluginStatus.NEED_UPGRADE, manager.checkForUpdate(PluginId.FFMPEG).status)
        assertFalse(manager.update(PluginId.FFMPEG))
        assertEquals(PluginVersion.parse("6.0.5"), runtime.activeVersion(PluginId.FFMPEG))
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
