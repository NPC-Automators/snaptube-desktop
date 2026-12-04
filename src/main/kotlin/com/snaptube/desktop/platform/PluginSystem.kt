package com.snaptube.desktop.platform

import java.io.Closeable
import java.util.concurrent.ConcurrentHashMap

/**
 * Wave K5-B — plugin system (§1.2 BLOCKER): the original's plugin
 * framework semantics, ported from the decompiled `com.snaptube.plugin`
 * sources (`PluginId.java`, `PluginInfoCache.java`, `PluginStatus.java`,
 * `PluginInstallationStatus.java`, `com.snaptube.plugin.a`, audit CI runs
 * 46904653884..46906611417). This file is the registry / version-gate /
 * update / hot-swap layer; the signature-verifying JAR loading itself
 * lives in [PluginLoader] (K3, with its deliberate hardening divergence).
 *
 * ## Evidenced from the decompiled sources
 *
 *  - [PluginId] is a closed registry of exactly six plugins, each with a
 *    wire name and a **required minimum version** (`mRequiredMinVersion`):
 *    `video_search_engine` 1.4.72, `site_extractor` 2.24.504, `ffmpeg`
 *    6.0.5, `youtube-data-adapter` 1.1.101, `ad_infomobi` 1.0.103 and
 *    `ad_ifc` 1.0.0. Lookup by wire name is `PluginId.fromName` over a
 *    name → identity map; an unknown name yields null.
 *  - Each registry entry also carries two booleans, modelled here as
 *    [PluginId.supportsHotSwap] and [PluginId.hasLocalBackup]:
 *    video_search_engine (true, true), site_extractor (true, true),
 *    ffmpeg (false, false), youtube-data-adapter (true, true),
 *    ad_infomobi (false, false), ad_ifc (false, false).
 *  - The original's version format is the pattern
 *    `[0-9]+\.[0-9]+\.[0-9]{1,10}` ([PluginVersion.VERSION_PATTERN_STRING]):
 *    three numeric segments.
 *  - `PluginInfoCache.b(id)` returns a stored `PluginInfo` but only
 *    **caches** it in memory when the info is valid (`ck8.w`) AND its
 *    version satisfies the registry minimum (`ck8.y(requiredMinVersion,
 *    info.version)`); `PluginInfoCache.d(info)` likewise refuses to store
 *    an invalid info. [PluginInfoCache] below mirrors that cache-admission
 *    rule.
 *  - `com.snaptube.plugin.a.z(id)` computes a per-plugin status
 *    (`PluginStatus`): NOT_INSTALLED, INSTALLED (a newest on-disk version
 *    exists, or the plugin has a local backup — in which case the current
 *    version reads as the required minimum), NEED_UPGRADE (the cached
 *    remote info is supported and newer than the installed version) or
 *    UNSUPPORTED. The OK / MISSING / BELOW_MIN gate in [PluginMinVersionGate]
 *    is the minimum-version slice of that status computation.
 *  - Update retry cap **3**: in `com.snaptube.plugin.a`, the per-plugin
 *    attempt counter (`A(id)`) is incremented on each download attempt and
 *    `m(id)` reports "can retry" only while the recorded count is absent
 *    or **< 3**; a FAILED installation status consults exactly that check
 *    before an auto-retry is scheduled.
 *  - Hot-swap reload rule (`PluginId.p`, `tryLoadNewestVersion`): the
 *    newest version is (re)loaded only when the plugin is **not yet
 *    supported/loaded OR supports hot swap**; on a successful load the
 *    plugin's `mCurrentVersion` is replaced in place and the version is
 *    added to `versionsInUse` — no process restart. [PluginRuntime]
 *    mirrors that rule.
 *  - Installation status vocabulary (`PluginInstallationStatus.Status`):
 *    UNKNOWN, SUCCESS, FAILED, CANCELED, PENDING, PAUSED, INSTALLING.
 *
 * ## Inferred / desktop modelling (not directly evidenced)
 *
 *  - **Version comparison** is numeric-segment comparison. The original's
 *    comparison helpers (`ck8.y`, `ck8.v`) are in an obfuscated class
 *    outside the filtered decompiled set, so their internals were not
 *    read; numeric comparison is inferred from the dotted-numeric version
 *    pattern and from the task brief (2.24.504 > 2.9.9 — a plain string
 *    compare would order those the other way). [PluginVersion] also
 *    accepts segment counts other than three (missing trailing segments
 *    compare as 0); only the registry minima are guaranteed three-segment.
 *  - The [PluginUpdateStatus] state machine (IDLE / CHECKING /
 *    UPDATE_AVAILABLE / DOWNLOADING / READY_TO_INSTALL / INSTALLED /
 *    FAILED) is a desktop synthesis: CHECKING / UPDATE_AVAILABLE /
 *    DOWNLOADING / READY_TO_INSTALL have no exact counterparts in the
 *    original enums — they split the original's PENDING / INSTALLING /
 *    NEED_UPGRADE stretch into named phases. FAILED as a **terminal**
 *    state after 3 failed attempts (until [PluginUpdateManager.reset])
 *    is the direct consequence of the evidenced retry cap: once the cap
 *    is reached the original schedules no further auto-retry.
 *  - [PluginGateStatus.BELOW_MIN] for an installed version string that
 *    does not parse: the original's helpers were not readable (above), so
 *    treating an unparseable installed version as failing the minimum
 *    gate is a fail-closed desktop choice.
 *  - [PluginRuntime] closing the replaced handle when it is [Closeable] /
 *    [AutoCloseable] is a desktop resource rule; the Android original
 *    creates a fresh DexClassLoader per load and has no close step.
 *
 * Everything here is platform-neutral pure Kotlin (no Android types), so
 * the framework runs and is tested on the desktop JVM unchanged.
 */

// ---------------------------------------------------------------------
// Versions
// ---------------------------------------------------------------------

/**
 * A dotted-numeric plugin version, compared **by numeric segment**
 * (see the file KDoc for the evidenced-vs-inferred note).
 */
data class PluginVersion(val segments: List<Int>) : Comparable<PluginVersion> {

    init {
        require(segments.isNotEmpty()) { "a version needs at least one segment" }
        require(segments.all { it >= 0 }) { "version segments must be non-negative: $segments" }
    }

    override fun compareTo(other: PluginVersion): Int {
        val size = maxOf(segments.size, other.segments.size)
        for (i in 0 until size) {
            val mine = segments.getOrElse(i) { 0 }
            val theirs = other.segments.getOrElse(i) { 0 }
            if (mine != theirs) return mine.compareTo(theirs)
        }
        return 0
    }

    /** True when this version is at or above [min] (the minimum-version gate test). */
    fun isAtLeast(min: PluginVersion): Boolean = compareTo(min) >= 0

    override fun toString(): String = segments.joinToString(".")

    companion object {
        /** The original's `PluginId.VERSION_PATTERN_STRING`. */
        const val VERSION_PATTERN_STRING = "[0-9]+\\.[0-9]+\\.[0-9]{1,10}"

        private val SEGMENT = Regex("[0-9]+")

        /**
         * Parse a dotted-numeric version ("2.24.504").
         * @throws IllegalArgumentException on any non-numeric or empty segment.
         */
        fun parse(text: String): PluginVersion {
            val trimmed = text.trim()
            require(trimmed.isNotEmpty()) { "empty version string" }
            val parts = trimmed.split(".")
            require(parts.all { SEGMENT.matches(it) }) { "not a dotted-numeric version: '$text'" }
            return PluginVersion(parts.map { it.toInt() })
        }

        /** [parse] returning null instead of throwing. */
        fun parseOrNull(text: String?): PluginVersion? =
            if (text.isNullOrBlank()) null else runCatching { parse(text) }.getOrNull()

        /** True when [text] matches the original's three-segment version pattern. */
        fun matchesOriginalPattern(text: String): Boolean = Regex(VERSION_PATTERN_STRING).matches(text)
    }
}

// ---------------------------------------------------------------------
// Registry (the original's PluginId enum)
// ---------------------------------------------------------------------

/**
 * One entry of the closed plugin registry: wire [pluginName], required
 * minimum version [minVersion], and the original's hot-swap / local-backup
 * flags. See the file KDoc for the evidenced values.
 */
enum class PluginId(
    val pluginName: String,
    val minVersion: PluginVersion,
    val supportsHotSwap: Boolean,
    val hasLocalBackup: Boolean
) {
    VIDEO_SEARCH_ENGINE("video_search_engine", PluginVersion.parse("1.4.72"), true, true),
    SITE_EXTRACTOR("site_extractor", PluginVersion.parse("2.24.504"), true, true),
    FFMPEG("ffmpeg", PluginVersion.parse("6.0.5"), false, false),
    YOUTUBE_DATA_ADAPTER("youtube-data-adapter", PluginVersion.parse("1.1.101"), true, true),
    AD_INFOMOBI("ad_infomobi", PluginVersion.parse("1.0.103"), false, false),
    AD_IFC("ad_ifc", PluginVersion.parse("1.0.0"), false, false);

    /** The required minimum version in its original dotted-string form. */
    val minVersionString: String get() = minVersion.toString()

    companion object {
        private val byName: Map<String, PluginId> = values().associateBy { it.pluginName }

        /** The original's `PluginId.fromName`: the entry for a wire name, or null. */
        fun fromName(name: String): PluginId? = byName[name]

        /** All six registry entries, in registry order. */
        fun all(): List<PluginId> = values().toList()
    }
}

// ---------------------------------------------------------------------
// Minimum-version gate + info cache (the original's PluginInfoCache)
// ---------------------------------------------------------------------

/** Per-plugin outcome of the minimum-version gate. */
enum class PluginGateStatus {
    /** Installed, at or above the required minimum (== the minimum passes). */
    OK,

    /** No installed version is known for the plugin. */
    MISSING,

    /** Installed, but below the required minimum — an update is required. */
    BELOW_MIN
}

/** The gate verdict for one plugin. */
data class PluginGateResult(
    val plugin: PluginId,
    val status: PluginGateStatus,
    /** The installed version as supplied (null when [status] is MISSING). */
    val installedVersion: String?,
    /** The parsed installed version, or null when missing/unparseable. */
    val installed: PluginVersion?
) {
    val isOk: Boolean get() = status == PluginGateStatus.OK
}

/**
 * The minimum-version gate: given the installed plugin versions (wire
 * name → version string), decide per registry plugin whether it is
 * [PluginGateStatus.OK], [PluginGateStatus.MISSING] or
 * [PluginGateStatus.BELOW_MIN]. A version exactly equal to the required
 * minimum passes (the original's cache admission uses the same
 * at-or-above test — see the file KDoc).
 */
object PluginMinVersionGate {

    fun evaluate(plugin: PluginId, installedVersion: String?): PluginGateResult {
        if (installedVersion.isNullOrBlank()) {
            return PluginGateResult(plugin, PluginGateStatus.MISSING, installedVersion, null)
        }
        val parsed = PluginVersion.parseOrNull(installedVersion)
            // Unparseable installed version: fail closed as below-min (inferred, see file KDoc).
            ?: return PluginGateResult(plugin, PluginGateStatus.BELOW_MIN, installedVersion, null)
        val status = if (parsed.isAtLeast(plugin.minVersion)) {
            PluginGateStatus.OK
        } else {
            PluginGateStatus.BELOW_MIN
        }
        return PluginGateResult(plugin, status, installedVersion, parsed)
    }

    /** Gate every registry plugin against [installedByName] (wire name → version). */
    fun evaluateAll(installedByName: Map<String, String>): Map<PluginId, PluginGateResult> =
        PluginId.all().associateWith { evaluate(it, installedByName[it.pluginName]) }

    /** True when every registry plugin passes the gate. */
    fun allOk(installedByName: Map<String, String>): Boolean =
        evaluateAll(installedByName).values.all { it.isOk }
}

/** Remote/stored information about one plugin (the original's `PluginInfo` shape, reduced). */
data class PluginInfo(
    val name: String,
    val version: String,
    val supported: Boolean = true,
    val url: String? = null,
    val md5: String? = null
)

/**
 * In-memory plugin-info cache mirroring `PluginInfoCache`'s admission
 * rule: an info is **cached only when it is valid and its version meets
 * the registry minimum** for its plugin. "Valid" on desktop means: the
 * name is a known registry plugin, the version parses, and the info is
 * marked supported (the original's `ck8.w` validity internals were not in
 * the readable decompiled set — see the file KDoc).
 *
 * Persistence (the original's SharedPreferences JSON under
 * `PLUGIN_INFO_<name>`) is deliberately not reproduced: this cache is the
 * in-memory layer only.
 */
class PluginInfoCache {
    private val cache = ConcurrentHashMap<String, PluginInfo>()

    /**
     * Offer [info] to the cache (the original's `d(info)` / the caching
     * half of `b(id)`). Returns true when it was cached.
     */
    fun put(info: PluginInfo): Boolean {
        val plugin = PluginId.fromName(info.name) ?: return false
        if (!info.supported) return false
        val version = PluginVersion.parseOrNull(info.version) ?: return false
        if (!version.isAtLeast(plugin.minVersion)) return false
        cache[info.name] = info
        return true
    }

    /** The cached info for [plugin], or null when nothing admissible was stored. */
    fun get(plugin: PluginId): PluginInfo? = cache[plugin.pluginName]

    /** True when the cache holds at least one entry (the original's `c()`). */
    fun isNotEmpty(): Boolean = cache.isNotEmpty()

    /** Snapshot of everything currently cached, keyed by wire name. */
    fun snapshot(): Map<String, PluginInfo> = cache.toMap()

    fun clear() {
        cache.clear()
    }

    companion object {
        /** The original's stored-preference key for a plugin name: `PLUGIN_INFO_<name>`. */
        fun storageKey(name: String): String = "PLUGIN_INFO_$name"
    }
}

// ---------------------------------------------------------------------
// Hot-swap runtime
// ---------------------------------------------------------------------

/** Thrown when a reload is attempted for a plugin that does not support hot swap and is already active. */
class PluginHotSwapException(message: String) : Exception(message)

/** The currently active incarnation of a plugin: its version plus the host's handle to it. */
data class ActivePlugin(
    val plugin: PluginId,
    val version: PluginVersion,
    /** Host-defined handle (e.g. a [LoadedPlugin]); may be null for handle-less registrations. */
    val handle: Any?
)

/**
 * Registry/runtime holder for active plugins, with hot-swap reload
 * mirroring `PluginId.p`'s rule: a plugin with no active incarnation can
 * always be installed; replacing the active incarnation in place is only
 * allowed for plugins whose registry entry [PluginId.supportsHotSwap].
 * A successful swap is atomic from a reader's point of view — lookups
 * before the swap see the old [ActivePlugin], lookups after it see the
 * new one, with no restart and no in-between state — and the replaced
 * handle is closed when it is [Closeable] / [AutoCloseable] (desktop
 * resource rule, see the file KDoc).
 */
class PluginRuntime {
    private val active = ConcurrentHashMap<PluginId, ActivePlugin>()
    private val swapLock = Any()

    /** The active incarnation of [plugin], or null when none is installed. */
    fun active(plugin: PluginId): ActivePlugin? = active[plugin]

    /** The active version of [plugin], or null when none is installed. */
    fun activeVersion(plugin: PluginId): PluginVersion? = active[plugin]?.version

    /** Wire name → current version for every active plugin (the original's `getPluginCurrentVersionMap` shape). */
    fun currentVersionMap(): Map<String, String> =
        active.entries.associate { (plugin, incarnation) -> plugin.pluginName to incarnation.version.toString() }

    /**
     * Install [version] of [plugin] with [handle], hot-swapping the
     * previous incarnation when there is one. Returns the replaced
     * incarnation, or null on a first install. The replaced handle is
     * closed (when closeable) **after** the new incarnation is visible.
     *
     * @throws PluginHotSwapException when an incarnation is already active
     * and the plugin does not support hot swap.
     */
    fun installOrSwap(plugin: PluginId, version: PluginVersion, handle: Any? = null): ActivePlugin? {
        synchronized(swapLock) {
            val previous = active[plugin]
            if (previous != null && !plugin.supportsHotSwap) {
                throw PluginHotSwapException(
                    "plugin ${plugin.pluginName} does not support hot swap; " +
                        "active version ${previous.version} stays until restart"
                )
            }
            val next = ActivePlugin(plugin, version, handle)
            active[plugin] = next
            closeQuietly(previous?.handle)
            return previous
        }
    }

    /**
     * Remove the active incarnation of [plugin], closing its handle when
     * closeable. Returns the removed incarnation, or null.
     */
    fun uninstall(plugin: PluginId): ActivePlugin? {
        val removed = active.remove(plugin)
        closeQuietly(removed?.handle)
        return removed
    }

    private fun closeQuietly(handle: Any?) {
        when (handle) {
            is Closeable -> runCatching { handle.close() }
            is AutoCloseable -> runCatching { handle.close() }
        }
    }
}

// ---------------------------------------------------------------------
// Update manager
// ---------------------------------------------------------------------

/** Update lifecycle of one plugin (desktop synthesis — see the file KDoc). */
enum class PluginUpdateStatus {
    IDLE,
    CHECKING,
    UPDATE_AVAILABLE,
    DOWNLOADING,
    READY_TO_INSTALL,
    INSTALLED,
    FAILED
}

/** Immutable snapshot of one plugin's update state. */
data class PluginUpdateState(
    val plugin: PluginId,
    val status: PluginUpdateStatus = PluginUpdateStatus.IDLE,
    /** Failed update attempts since the last success or [PluginUpdateManager.reset]. */
    val failedAttempts: Int = 0,
    /** The newer version a successful check found, when one is pending. */
    val availableVersion: PluginVersion? = null,
    /** Clock reading of the last completed check, when any. */
    val lastCheckedMillis: Long? = null,
    /** Message of the most recent failure, when any. */
    val lastError: String? = null
)

/**
 * Source of update information and payloads — the seam the host (and
 * tests) implement. Both calls may throw on failure; the manager turns a
 * throw into a failed attempt.
 */
interface PluginUpdateSource {
    /** The latest version offered for [plugin], or null when none is offered. */
    fun latestVersion(plugin: PluginId): PluginVersion?

    /**
     * Fetch the payload for [plugin] at [version] and return a handle to
     * it (e.g. a [LoadedPlugin]); the handle becomes the active
     * incarnation's handle on a successful install.
     */
    fun fetchHandle(plugin: PluginId, version: PluginVersion): Any?
}

/**
 * Per-plugin update manager: check → download → install (via
 * [PluginRuntime.installOrSwap], so a successful update hot-swaps the
 * active version where the registry allows it).
 *
 * Retry rule (evidenced, see the file KDoc): at most [MAX_UPDATE_ATTEMPTS]
 * failed attempts; the attempt that reaches the cap moves the plugin to
 * [PluginUpdateStatus.FAILED], which is terminal — further [update] calls
 * are refused without touching the source — until [reset].
 *
 * Seams are constructor-injected: the [source], the [runtime] and a
 * [nowMillis] clock; [onStatusChanged] is an optional observer the host
 * can use to surface the transient DOWNLOADING / READY_TO_INSTALL phases.
 */
class PluginUpdateManager(
    private val source: PluginUpdateSource,
    private val runtime: PluginRuntime = PluginRuntime(),
    private val nowMillis: () -> Long = { System.currentTimeMillis() },
    private val onStatusChanged: ((PluginId, PluginUpdateStatus) -> Unit)? = null
) {
    private val states = ConcurrentHashMap<PluginId, PluginUpdateState>()

    /** Current update state of [plugin] (IDLE when never touched). */
    fun state(plugin: PluginId): PluginUpdateState = states[plugin] ?: PluginUpdateState(plugin)

    /** Current update status of [plugin]. */
    fun status(plugin: PluginId): PluginUpdateStatus = state(plugin).status

    private fun transition(plugin: PluginId, update: (PluginUpdateState) -> PluginUpdateState): PluginUpdateState {
        val previous = state(plugin)
        val next = update(previous)
        states[plugin] = next
        if (next.status != previous.status) {
            onStatusChanged?.invoke(plugin, next.status)
        }
        return next
    }

    /**
     * Check [source] for a newer version of [plugin] than the active one
     * (a plugin with no active incarnation counts as needing the offered
     * version when it meets the registry minimum). Ends in
     * UPDATE_AVAILABLE when a newer admissible version exists, otherwise
     * back in IDLE (already INSTALLED when one is active). A source throw
     * counts as a failed attempt under the same retry cap as [update].
     */
    fun checkForUpdate(plugin: PluginId): PluginUpdateState {
        if (state(plugin).status == PluginUpdateStatus.FAILED) return state(plugin)
        transition(plugin) { it.copy(status = PluginUpdateStatus.CHECKING) }
        val latest = try {
            source.latestVersion(plugin)
        } catch (e: Exception) {
            return recordFailure(plugin, e)
        }
        val current = runtime.activeVersion(plugin)
        val admissible = latest != null && latest.isAtLeast(plugin.minVersion)
        val newer = admissible && (current == null || latest > current)
        return transition(plugin) {
            it.copy(
                status = if (newer) PluginUpdateStatus.UPDATE_AVAILABLE else PluginUpdateStatus.IDLE,
                availableVersion = if (newer) latest else null,
                lastCheckedMillis = nowMillis(),
                lastError = null
            )
        }
    }

    /**
     * Run one update attempt for [plugin]: check first when no pending
     * version is known, then download and install it. Returns true on a
     * successful install (status INSTALLED, failure count cleared). On
     * any failure the attempt is counted; reaching [MAX_UPDATE_ATTEMPTS]
     * lands in terminal FAILED (see the class KDoc).
     */
    fun update(plugin: PluginId): Boolean {
        val before = state(plugin)
        if (before.status == PluginUpdateStatus.FAILED) return false
        val target = before.availableVersion ?: checkForUpdate(plugin).availableVersion
            ?: return false
        transition(plugin) { it.copy(status = PluginUpdateStatus.DOWNLOADING) }
        val handle = try {
            source.fetchHandle(plugin, target)
        } catch (e: Exception) {
            recordFailure(plugin, e)
            return false
        }
        transition(plugin) { it.copy(status = PluginUpdateStatus.READY_TO_INSTALL) }
        try {
            runtime.installOrSwap(plugin, target, handle)
        } catch (e: Exception) {
            // The fetched handle never became active; do not leak it.
            when (handle) {
                is Closeable -> runCatching { handle.close() }
                is AutoCloseable -> runCatching { handle.close() }
            }
            recordFailure(plugin, e)
            return false
        }
        transition(plugin) {
            it.copy(
                status = PluginUpdateStatus.INSTALLED,
                failedAttempts = 0,
                availableVersion = null,
                lastError = null
            )
        }
        return true
    }

    /** Clear a plugin's failure count and return it to IDLE (the only way out of terminal FAILED). */
    fun reset(plugin: PluginId): PluginUpdateState =
        transition(plugin) {
            it.copy(
                status = PluginUpdateStatus.IDLE,
                failedAttempts = 0,
                availableVersion = null,
                lastError = null
            )
        }

    private fun recordFailure(plugin: PluginId, error: Exception): PluginUpdateState {
        return transition(plugin) {
            val attempts = it.failedAttempts + 1
            it.copy(
                status = if (attempts >= MAX_UPDATE_ATTEMPTS) {
                    PluginUpdateStatus.FAILED
                } else {
                    // A pending version stays pending so the next update() retries the download.
                    if (it.availableVersion != null) PluginUpdateStatus.UPDATE_AVAILABLE else PluginUpdateStatus.IDLE
                },
                failedAttempts = attempts,
                lastError = error.message ?: error.javaClass.simpleName
            )
        }
    }

    companion object {
        /** Evidenced retry cap: the original allows a retry only while the attempt count is < 3. */
        const val MAX_UPDATE_ATTEMPTS = 3
    }
}
