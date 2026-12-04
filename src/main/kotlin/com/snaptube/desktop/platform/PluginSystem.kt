package com.snaptube.desktop.platform

import java.io.Closeable
import java.io.File
import java.util.concurrent.ConcurrentHashMap

/**
 * Wave K6-1 — plugin gate fidelity: the original's plugin framework
 * semantics, ported from the decompiled sources read directly for this
 * wave: `o/ck8.java` (version comparator `d`, `u`, `v`, `w`, `y`),
 * `com.snaptube.plugin.PluginId` (registry + hot-swap gate `p`),
 * `com.snaptube.plugin.PluginInfoCache` (`a`/`b`/`c`/`d`),
 * `com.snaptube.plugin.a` (status machine `z`, attempt counter `A`,
 * retry check `m`, FAILED handling in the task listener) and
 * `com.snaptube.plugin.PluginStatus` /
 * `PluginInstallationStatus`.
 *
 * ## Evidenced semantics (K6-1 corrections over K5)
 *
 *  - **Version comparison (`ck8.d`)** is NOT a padded numeric compare.
 *    Segments are compared as strings first: the comparator advances
 *    past leading segments that are **string-equal**, then compares the
 *    first differing pair numerically (`Integer.signum` of the integer
 *    comparison); if one version is a strict prefix of the other the
 *    result is `signum(length difference)` — so `"1.0" < "1.0.0"`, with
 *    NO zero-padding equality. A non-numeric differing segment falls
 *    back to the same length signum. [PluginVersion.compareTo] ports
 *    this exactly, on the raw segment strings.
 *  - **Minimum-version admissibility (`ck8.y`)** is
 *    `u(min, offered) && d.compare(min, offered) <= 0`, where `ck8.u`
 *    requires the **first segments to be string-equal**. A cross-major
 *    offer is therefore inadmissible no matter how large it is: min
 *    `6.0.5` vs offered `7.0.0` FAILS the gate. [PluginVersion.isAtLeast]
 *    is exactly `ck8.y(min, this)`.
 *  - **Structural validity (`ck8.w`)**: an info is invalid when its name
 *    is empty or `supported` is null. When `supported == true` it
 *    additionally requires non-empty version, cpu_abi, url and md5.
 *    When `supported == false` it is valid as-is — that is how the
 *    UNSUPPORTED status arises. `size` is NOT checked by `ck8.w` (it is
 *    used elsewhere, for the mobile-download size limit in
 *    `com.snaptube.plugin.a`).
 *  - **Cache admission (`PluginInfoCache.d`)** checks ONLY `ck8.w`:
 *    supported=false infos and below-minimum infos ARE cached (in
 *    memory and persisted). The minimum-version test appears only in
 *    `PluginInfoCache.b`'s read-back path, and there it gates only the
 *    **memory** caching — `b` returns the persisted info either way.
 *  - **Status machine (`com.snaptube.plugin.a.z`)** is THE status
 *    model, [PluginStatus]: NOT_INSTALLED / INSTALLED / NEED_UPGRADE /
 *    UNSUPPORTED, computed in [PluginStatusResolver]. The K5 invented
 *    `PluginGateStatus` and `PluginUpdateStatus` lifecycle enums are
 *    gone.
 *  - **FAILED is a per-attempt event, not a state**
 *    (`PluginInstallationStatus.Status.FAILED`): when a task reports
 *    FAILED, the original immediately initiates a fresh download while
 *    `a.m(id)` allows (recorded attempt count absent or < 3). The
 *    counter (`a.A`) is an in-memory map only, increments on each
 *    download initiation and **wraps 3 → 1** on the next initiation.
 *    There is no reset API. [PluginUpdateManager] mirrors this; a failed
 *    *check* never touches the counter (fetch failures are not download
 *    attempts).
 *  - **Hot-swap gate (`PluginId.p`)**: the newest version is (re)loaded
 *    only when the plugin is **not yet supported/loaded OR supports hot
 *    swap**; on success `mCurrentVersion` is replaced in place,
 *    `mIsSupported` becomes true and the version joins `versionsInUse`.
 *    [PluginRuntime.tryLoadNewestVersion] ports the gate and is the
 *    path that finally calls [PluginLoader.load] (via
 *    [PluginLoader.loadNewestInto]).
 *  - **Cache persistence (`PluginInfoCache.b`/`d`)**: infos are stored
 *    as Gson JSON under `PLUGIN_INFO_<name>` (SharedPreferences in the
 *    original, the host-supplied [PluginInfoStore] seam here) and read
 *    back on a memory miss, so gate decisions can use the persisted
 *    info when a fresh fetch fails.
 *
 * ## Flagged inferences / desktop modelling
 *
 *  - INFERENCE: the desktop has no plugin directory to scan, so
 *    `ck8.o`'s "newest on-disk version passing `ck8.y`" is modelled by
 *    the host supplying the installed version ([PluginStatusResolver]
 *    takes it explicitly; [PluginUpdateManager] uses the runtime's
 *    active version). A supplied installed version that fails `ck8.y`
 *    is treated by [PluginMinVersionGate] the way `ck8.o` treats such
 *    files — invisible, hence NOT_INSTALLED rather than a distinct
 *    below-minimum state.
 *  - INFERENCE: `PluginInfo.supported` is modelled as a nullable
 *    [Boolean] so the proto's null case (which `ck8.w` rejects) is
 *    representable; it defaults to true for call-site convenience.
 *  - INFERENCE: [PluginInfoJson] is a hand-rolled codec producing
 *    Gson-compatible JSON for this flat shape (same field names —
 *    `cpu_abi` included — null fields omitted, as Gson does). The exact
 *    Gson field ordering of the original (`kg4.i`) was not evidenced;
 *    field order here is declaration order and parsers must not depend
 *    on it.
 *  - INFERENCE: [FilePluginInfoStore] stores one `<key>.json` file per
 *    key under a host directory, standing in for the original's single
 *    SharedPreferences file; the key→value contract is the evidenced
 *    part, the file layout is desktop modelling.
 *  - INFERENCE (carried from K5): closing a replaced plugin handle when
 *    it is [Closeable] / [AutoCloseable] is a desktop resource rule; the
 *    Android original creates a fresh DexClassLoader per load and has
 *    no close step. [PluginRuntime.uninstall] likewise has no original
 *    counterpart; it also clears the supported flag so a later load is
 *    gated as a first load.
 *  - INFERENCE: an external SUCCESS installation event loads the
 *    pending version through the same `p` gate (the original's listener
 *    calls `tryLoadNewestVersion` on SUCCESS); the desktop event entry
 *    point is [PluginUpdateManager.onInstallationEvent].
 *
 * Everything here is platform-neutral pure Kotlin (no Android types),
 * so the framework runs and is tested on the desktop JVM unchanged.
 */

// ---------------------------------------------------------------------
// Versions (ck8.d / ck8.u / ck8.v / ck8.y)
// ---------------------------------------------------------------------

/**
 * A dotted plugin version, kept as its **raw segment strings** so the
 * `ck8.d` comparator and the `ck8.u` first-segment test behave exactly
 * as the original's string-based code (e.g. `"01"` and `"1"` are not
 * string-equal even though they are numerically equal).
 */
data class PluginVersion(val rawSegments: List<String>) : Comparable<PluginVersion> {

    init {
        require(rawSegments.isNotEmpty()) { "a version needs at least one segment" }
        require(rawSegments.none { it.isEmpty() }) { "version segments must be non-empty: $rawSegments" }
    }

    constructor(segments: List<Int>) : this(segments.map { it.toString() })

    /** Numeric view of the segments (non-numeric segments read as 0; display/debug use only). */
    val segments: List<Int> get() = rawSegments.map { it.toIntOrNull() ?: 0 }

    /**
     * The `ck8.d` comparator, ported exactly: advance past string-equal
     * leading segments; if either side is exhausted return
     * `signum(length difference)` (the prefix rule — `"1.0" < "1.0.0"`);
     * otherwise compare the first differing pair numerically, falling
     * back to the length signum when either fails to parse as an Int.
     */
    override fun compareTo(other: PluginVersion): Int {
        var i = 0
        while (i < rawSegments.size && i < other.rawSegments.size &&
            rawSegments[i] == other.rawSegments[i]
        ) {
            i++
        }
        if (i >= rawSegments.size || i >= other.rawSegments.size) {
            return Integer.signum(rawSegments.size - other.rawSegments.size)
        }
        return try {
            Integer.signum(rawSegments[i].toInt().compareTo(other.rawSegments[i].toInt()))
        } catch (e: NumberFormatException) {
            Integer.signum(rawSegments.size - other.rawSegments.size)
        }
    }

    /** `ck8.u`: the first segments of the two versions are string-equal. */
    fun hasSameFirstSegment(other: PluginVersion): Boolean = rawSegments[0] == other.rawSegments[0]

    /**
     * `ck8.y(min, this)`: this version is admissible against the
     * required minimum [min] — same first segment (string-equal) AND
     * `compare(min, this) <= 0`. Cross-major offers are rejected.
     */
    fun isAtLeast(min: PluginVersion): Boolean =
        min.hasSameFirstSegment(this) && min.compareTo(this) <= 0

    /**
     * `ck8.v(installed, this)`: this version is an upgrade over
     * [installed] — true when [installed] is empty/null, otherwise the
     * first segments must be string-equal and
     * `compare(installed, this) < 0`.
     */
    fun isNewerThanInstalled(installed: String?): Boolean {
        if (installed.isNullOrEmpty()) return true
        val installedVersion = parseRawOrNull(installed) ?: return false
        return installedVersion.hasSameFirstSegment(this) && installedVersion.compareTo(this) < 0
    }

    override fun toString(): String = rawSegments.joinToString(".")

    companion object {
        /** The original's `PluginId.VERSION_PATTERN_STRING`. */
        const val VERSION_PATTERN_STRING = "[0-9]+\\.[0-9]+\\.[0-9]{1,10}"

        private val SEGMENT = Regex("[0-9]+")

        /**
         * Parse a dotted-numeric version ("2.24.504"), preserving the
         * raw segment strings.
         * @throws IllegalArgumentException on any non-numeric or empty segment.
         */
        fun parse(text: String): PluginVersion {
            val raw = parseRawOrNull(text)
                ?: throw IllegalArgumentException("empty version string")
            require(raw.rawSegments.all { SEGMENT.matches(it) }) {
                "not a dotted-numeric version: '$text'"
            }
            return raw
        }

        /** [parse] returning null instead of throwing. */
        fun parseOrNull(text: String?): PluginVersion? =
            if (text.isNullOrBlank()) null else runCatching { parse(text) }.getOrNull()

        /**
         * Split a version string into raw segments WITHOUT the numeric
         * validation of [parse] — the form the `ck8` helpers operate on
         * (their comparator has its own non-numeric fallback).
         */
        fun parseRawOrNull(text: String?): PluginVersion? {
            val trimmed = text?.trim().orEmpty()
            if (trimmed.isEmpty()) return null
            val parts = trimmed.split(".")
            if (parts.any { it.isEmpty() }) return null
            return PluginVersion(parts)
        }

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
// Status machine (PluginStatus + com.snaptube.plugin.a.z)
// ---------------------------------------------------------------------

/** The original's `PluginStatus` — THE per-plugin status model. */
enum class PluginStatus {
    NOT_INSTALLED,
    INSTALLED,
    NEED_UPGRADE,
    UNSUPPORTED
}

/**
 * Installation-attempt vocabulary (the original's
 * `PluginInstallationStatus.Status`). These are per-attempt **events**,
 * not a lifecycle state: in particular FAILED is emitted per failed
 * attempt and is answered by an immediate auto-retry while the attempt
 * counter allows (see [PluginUpdateManager]).
 */
enum class PluginInstallationStatus {
    UNKNOWN,
    SUCCESS,
    FAILED,
    CANCELED,
    PENDING,
    PAUSED,
    INSTALLING
}

/**
 * The `a.z(id)` status computation, ported:
 *
 *  1. Start NOT_INSTALLED. A newest on-disk version ([installedVersion],
 *     host-supplied — see the file KDoc) makes it INSTALLED; failing
 *     that, a plugin with a local backup is INSTALLED and its current
 *     version reads as the required minimum.
 *  2. With no cached info, that is the result.
 *  3. A supported cached info whose version is an upgrade over the
 *     current version (`ck8.v`) makes it NEED_UPGRADE — including over
 *     "no current version", since `ck8.v` treats an empty installed
 *     version as upgradeable.
 *  4. Otherwise the step-1 status stands, except that an unsupported
 *     info over a not-installed plugin yields UNSUPPORTED.
 */
object PluginStatusResolver {

    fun compute(plugin: PluginId, installedVersion: String?, info: PluginInfo?): PluginStatus {
        var status = PluginStatus.NOT_INSTALLED
        var current: String? = installedVersion?.takeIf { it.isNotEmpty() }
        if (current != null) {
            status = PluginStatus.INSTALLED
        } else if (plugin.hasLocalBackup) {
            status = PluginStatus.INSTALLED
            current = plugin.minVersionString
        }
        if (info == null) return status
        val supported = info.supported == true
        if (supported) {
            val offered = PluginVersion.parseRawOrNull(info.version)
            if (offered != null && offered.isNewerThanInstalled(current)) {
                return PluginStatus.NEED_UPGRADE
            }
            // ck8.v treats an empty installed version as upgradeable even
            // when the offered version string itself is unusable.
            if (current.isNullOrEmpty() && offered == null) {
                return PluginStatus.NEED_UPGRADE
            }
        }
        return if (supported || status == PluginStatus.INSTALLED) status else PluginStatus.UNSUPPORTED
    }
}

/**
 * The minimum-version slice of the status machine: which plugins are
 * INSTALLED at an admissible version. Mirrors `ck8.o`, which only ever
 * surfaces an on-disk version passing `ck8.y(min, version)` — so a
 * missing, unparseable, below-minimum or cross-major installed version
 * all read as NOT_INSTALLED here.
 */
object PluginMinVersionGate {

    fun evaluate(plugin: PluginId, installedVersion: String?): PluginStatus {
        val parsed = PluginVersion.parseRawOrNull(installedVersion) ?: return PluginStatus.NOT_INSTALLED
        return if (parsed.isAtLeast(plugin.minVersion)) {
            PluginStatus.INSTALLED
        } else {
            PluginStatus.NOT_INSTALLED
        }
    }

    /** Evaluate every registry plugin against [installedByName] (wire name → version). */
    fun evaluateAll(installedByName: Map<String, String>): Map<PluginId, PluginStatus> =
        PluginId.all().associateWith { evaluate(it, installedByName[it.pluginName]) }

    /** True when every registry plugin is INSTALLED at an admissible version. */
    fun allOk(installedByName: Map<String, String>): Boolean =
        evaluateAll(installedByName).values.all { it == PluginStatus.INSTALLED }
}

// ---------------------------------------------------------------------
// Plugin info + cache (PluginInfo / PluginInfoCache / ck8.w)
// ---------------------------------------------------------------------

/**
 * Remote/stored information about one plugin (the original's
 * `com.dayuwuxian.em.api.proto.PluginInfo` shape): [name], [version],
 * [supported], [cpuAbi] (wire name `cpu_abi`), [url], [md5] and [size].
 */
data class PluginInfo(
    val name: String,
    val version: String,
    /** Nullable, as in the proto: null is structurally invalid under `ck8.w`. */
    val supported: Boolean? = true,
    val url: String? = null,
    val md5: String? = null,
    val cpuAbi: String? = null,
    val size: Long? = null
) {
    /**
     * `ck8.w`: structurally valid — name non-empty, `supported`
     * non-null, and when supported, version / cpu_abi / url / md5 all
     * non-empty. A supported=false info needs nothing else.
     */
    fun isStructurallyValid(): Boolean {
        if (name.isEmpty()) return false
        val isSupported = supported ?: return false
        if (!isSupported) return true
        return !(version.isEmpty() || cpuAbi.isNullOrEmpty() || url.isNullOrEmpty() || md5.isNullOrEmpty())
    }
}

/**
 * Gson-compatible JSON codec for [PluginInfo] (the original's `kg4`
 * Gson calls in `PluginInfoCache`). Flat object, proto field names
 * (`cpu_abi`), null fields omitted. See the file KDoc for the flagged
 * inference about field order.
 */
object PluginInfoJson {

    fun encode(info: PluginInfo): String {
        val fields = mutableListOf<String>()
        fields += "\"name\":${encodeString(info.name)}"
        fields += "\"version\":${encodeString(info.version)}"
        info.supported?.let { fields += "\"supported\":$it" }
        info.cpuAbi?.let { fields += "\"cpu_abi\":${encodeString(it)}" }
        info.url?.let { fields += "\"url\":${encodeString(it)}" }
        info.md5?.let { fields += "\"md5\":${encodeString(it)}" }
        info.size?.let { fields += "\"size\":$it" }
        return fields.joinToString(",", "{", "}")
    }

    /** Decode one info, or null on any malformed input (the original's JsonParseException → null). */
    fun decode(text: String): PluginInfo? = runCatching { Parser(text).parseInfo() }.getOrNull()

    private fun encodeString(value: String): String {
        val out = StringBuilder("\"")
        for (ch in value) {
            when (ch) {
                '"' -> out.append("\\\"")
                '\\' -> out.append("\\\\")
                '\n' -> out.append("\\n")
                '\r' -> out.append("\\r")
                '\t' -> out.append("\\t")
                '\b' -> out.append("\\b")
                '\u000C' -> out.append("\\f")
                else -> if (ch < ' ') out.append("\\u%04x".format(ch.code)) else out.append(ch)
            }
        }
        return out.append('"').toString()
    }

    /** Minimal parser for the flat JSON object shape [encode] produces (and Gson emits). */
    private class Parser(private val text: String) {
        private var pos = 0

        fun parseInfo(): PluginInfo {
            val values = mutableMapOf<String, Any?>()
            skipWhitespace()
            expect('{')
            skipWhitespace()
            if (peek() == '}') {
                pos++
            } else {
                while (true) {
                    skipWhitespace()
                    val key = parseString()
                    skipWhitespace()
                    expect(':')
                    skipWhitespace()
                    values[key] = parseValue()
                    skipWhitespace()
                    when (peek()) {
                        ',' -> pos++
                        '}' -> {
                            pos++
                            break
                        }
                        else -> error("expected ',' or '}' at $pos")
                    }
                }
            }
            skipWhitespace()
            require(pos == text.length) { "trailing content at $pos" }
            return PluginInfo(
                name = values["name"] as? String ?: error("missing name"),
                version = values["version"] as? String ?: "",
                supported = if (values.containsKey("supported")) values["supported"] as? Boolean else null,
                url = values["url"] as? String,
                md5 = values["md5"] as? String,
                cpuAbi = values["cpu_abi"] as? String,
                size = (values["size"] as? Number)?.toLong()
            )
        }

        private fun parseValue(): Any? {
            return when {
                peek() == '"' -> parseString()
                text.startsWith("true", pos) -> {
                    pos += 4
                    true
                }
                text.startsWith("false", pos) -> {
                    pos += 5
                    false
                }
                text.startsWith("null", pos) -> {
                    pos += 4
                    null
                }
                else -> parseNumber()
            }
        }

        private fun parseNumber(): Number {
            val start = pos
            while (pos < text.length && text[pos] in "-+0123456789.eE") pos++
            require(pos > start) { "expected a value at $start" }
            val token = text.substring(start, pos)
            return token.toLongOrNull() ?: token.toDoubleOrNull()
                ?: error("bad number '$token'")
        }

        private fun parseString(): String {
            expect('"')
            val out = StringBuilder()
            while (pos < text.length) {
                val ch = text[pos++]
                when (ch) {
                    '"' -> return out.toString()
                    '\\' -> {
                        require(pos < text.length) { "dangling escape" }
                        when (val esc = text[pos++]) {
                            '"' -> out.append('"')
                            '\\' -> out.append('\\')
                            '/' -> out.append('/')
                            'n' -> out.append('\n')
                            'r' -> out.append('\r')
                            't' -> out.append('\t')
                            'b' -> out.append('\b')
                            'f' -> out.append('\u000C')
                            'u' -> {
                                require(pos + 4 <= text.length) { "bad unicode escape" }
                                out.append(text.substring(pos, pos + 4).toInt(16).toChar())
                                pos += 4
                            }
                            else -> error("bad escape '\\$esc'")
                        }
                    }
                    else -> out.append(ch)
                }
            }
            error("unterminated string")
        }

        private fun skipWhitespace() {
            while (pos < text.length && text[pos].isWhitespace()) pos++
        }

        private fun peek(): Char = if (pos < text.length) text[pos] else '\u0000'

        private fun expect(ch: Char) {
            require(peek() == ch) { "expected '$ch' at $pos" }
            pos++
        }
    }
}

/**
 * Host-supplied persistence for [PluginInfoCache] — the seam standing
 * in for the original's SharedPreferences (`Config.e0()`), keyed by
 * `PLUGIN_INFO_<name>`, values Gson JSON. The host decides where the
 * values live; the cache decides when they are read and written.
 */
interface PluginInfoStore {
    fun read(key: String): String?
    fun write(key: String, value: String)
}

/** In-memory [PluginInfoStore] — the default; also the test double for the persisted layer. */
class InMemoryPluginInfoStore : PluginInfoStore {
    private val values = ConcurrentHashMap<String, String>()

    override fun read(key: String): String? = values[key]

    override fun write(key: String, value: String) {
        values[key] = value
    }

    /** Snapshot of everything persisted, keyed by storage key. */
    fun snapshot(): Map<String, String> = values.toMap()
}

/**
 * File-backed [PluginInfoStore]: one `<key>.json` file per key under
 * [dir] (desktop modelling of the SharedPreferences role — see the file
 * KDoc). Keys are sanitised to filename-safe characters.
 */
class FilePluginInfoStore(private val dir: File) : PluginInfoStore {
    override fun read(key: String): String? {
        val file = fileFor(key)
        return if (file.isFile) file.readText() else null
    }

    override fun write(key: String, value: String) {
        dir.mkdirs()
        fileFor(key).writeText(value)
    }

    private fun fileFor(key: String): File =
        File(dir, key.replace(Regex("[^A-Za-z0-9_.-]"), "_") + ".json")
}

/**
 * Plugin-info cache mirroring `PluginInfoCache`:
 *
 *  - [put] (the original's `d`) admits any info passing `ck8.w` —
 *    including supported=false and below-minimum infos — into memory
 *    AND persists it as JSON under `PLUGIN_INFO_<name>`.
 *  - [get] (the original's `b`) returns the memory entry when present;
 *    on a miss it reads the persisted JSON back, returns it either way,
 *    and re-caches it in memory only when it passes `ck8.w` AND
 *    `ck8.y(requiredMin, version)`. Malformed persisted JSON yields
 *    null. Because [get] falls back to persistence, gate decisions can
 *    use the last persisted info when a fresh fetch fails — the
 *    original behaviour.
 */
class PluginInfoCache(private val store: PluginInfoStore = InMemoryPluginInfoStore()) {
    private val cache = ConcurrentHashMap<String, PluginInfo>()

    /** Offer [info] to the cache (the original's `d`). Returns true when it was admitted. */
    fun put(info: PluginInfo): Boolean {
        if (!info.isStructurallyValid()) return false
        cache[info.name] = info
        // The original logs and swallows a to-JSON failure; the memory entry stands.
        runCatching { store.write(storageKey(info.name), PluginInfoJson.encode(info)) }
        return true
    }

    /** The info for [plugin] (the original's `b`): memory first, persisted JSON on a miss. */
    fun get(plugin: PluginId): PluginInfo? {
        cache[plugin.pluginName]?.let { return it }
        val stored = store.read(storageKey(plugin.pluginName))?.takeIf { it.isNotEmpty() } ?: return null
        val info = PluginInfoJson.decode(stored) ?: return null
        if (info.isStructurallyValid() &&
            PluginVersion.parseRawOrNull(info.version)?.isAtLeast(plugin.minVersion) == true
        ) {
            cache[info.name] = info
        }
        return info
    }

    /** True when the memory cache holds at least one entry (the original's `c()`). */
    fun isNotEmpty(): Boolean = cache.isNotEmpty()

    /** Snapshot of the memory cache, keyed by wire name. */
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
// Hot-swap runtime (PluginId.p)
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
 * Registry/runtime holder for active plugins.
 *
 * [tryLoadNewestVersion] ports `PluginId.p`'s gate: a load happens only
 * when the plugin is not yet supported/loaded OR supports hot swap; on
 * success the current version is replaced in place, the plugin becomes
 * supported and the version joins `versionsInUse` — no restart.
 * [installOrSwap] is the lower-level unconditional-swap primitive the
 * K5 wave built (it refuses a swap for a non-hot-swap plugin that is
 * already active, which is the same gate seen from the other side).
 * A replaced handle is closed when closeable (desktop rule, see the
 * file KDoc).
 */
class PluginRuntime {
    private val active = ConcurrentHashMap<PluginId, ActivePlugin>()
    private val supported = ConcurrentHashMap.newKeySet<PluginId>()
    private val versionsInUseByPlugin = ConcurrentHashMap<PluginId, MutableSet<String>>()
    private val swapLock = Any()

    /** The active incarnation of [plugin], or null when none is installed. */
    fun active(plugin: PluginId): ActivePlugin? = active[plugin]

    /** The active version of [plugin], or null when none is installed. */
    fun activeVersion(plugin: PluginId): PluginVersion? = active[plugin]?.version

    /** The original's `PluginId.isSupported`: a version of this plugin loaded successfully. */
    fun isSupported(plugin: PluginId): Boolean = plugin in supported

    /** Versions successfully loaded in this process (the original's `versionsInUse`). */
    fun versionsInUse(plugin: PluginId): Set<String> = versionsInUseByPlugin[plugin]?.toSet() ?: emptySet()

    /**
     * The original's `getCurrentVersionWithBackup`: the current version,
     * or the required minimum when there is none and the plugin has a
     * local backup; null otherwise.
     */
    fun currentVersionWithBackup(plugin: PluginId): String? =
        activeVersion(plugin)?.toString()
            ?: if (plugin.hasLocalBackup) plugin.minVersionString else null

    /** Wire name → current version (with backup) for every registry plugin. */
    fun currentVersionMap(): Map<String, String?> =
        PluginId.all().associate { it.pluginName to currentVersionWithBackup(it) }

    /**
     * The `PluginId.p` gate: would a (re)load of [plugin] be attempted
     * right now? True when the plugin is not yet supported OR supports
     * hot swap.
     */
    fun loadGateAllows(plugin: PluginId): Boolean = !isSupported(plugin) || plugin.supportsHotSwap

    /**
     * Port of `PluginId.p`: when [loadGateAllows], invoke [load] with
     * [newestVersion] (the host's newest available version, e.g. from
     * `ck8.o`); on success replace the current version in place, mark
     * the plugin supported and record the version in use. Returns true
     * on a successful load; false when the gate is closed, the version
     * is null, or [load] throws / returns null.
     */
    fun tryLoadNewestVersion(
        plugin: PluginId,
        newestVersion: PluginVersion?,
        load: (PluginVersion) -> Any?
    ): Boolean {
        if (!loadGateAllows(plugin)) return false
        if (newestVersion == null) return false
        val handle = try {
            load(newestVersion) ?: return false
        } catch (e: Exception) {
            return false
        }
        synchronized(swapLock) {
            val previous = active[plugin]
            active[plugin] = ActivePlugin(plugin, newestVersion, handle)
            supported += plugin
            versionsInUseByPlugin.computeIfAbsent(plugin) { ConcurrentHashMap.newKeySet() } += newestVersion.toString()
            closeQuietly(previous?.handle)
        }
        return true
    }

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
            supported += plugin
            versionsInUseByPlugin.computeIfAbsent(plugin) { ConcurrentHashMap.newKeySet() } += version.toString()
            closeQuietly(previous?.handle)
            return previous
        }
    }

    /**
     * Remove the active incarnation of [plugin], closing its handle when
     * closeable. Returns the removed incarnation, or null. (Desktop
     * modelling — the original has no uninstall; see the file KDoc.)
     */
    fun uninstall(plugin: PluginId): ActivePlugin? {
        val removed = active.remove(plugin)
        supported -= plugin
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
// Update manager (com.snaptube.plugin.a: z / A / m / Q + FAILED listener)
// ---------------------------------------------------------------------

/** Immutable snapshot of one plugin's update state. */
data class PluginUpdateState(
    val plugin: PluginId,
    /** The `a.z` status as last computed for this plugin. */
    val status: PluginStatus = PluginStatus.NOT_INSTALLED,
    /** The `a.A` attempt counter: download initiations, wrapping 3 → 1, in-memory only. */
    val attemptCount: Int = 0,
    /** The most recent installation **event** (FAILED here is per-attempt, never a terminal state). */
    val lastInstallationStatus: PluginInstallationStatus? = null,
    /** The newer version a successful check found, when one is pending. */
    val availableVersion: PluginVersion? = null,
    /** Clock reading of the last completed check, when any. */
    val lastCheckedMillis: Long? = null,
    /** Message of the most recent failure (check or attempt), when any. */
    val lastError: String? = null
)

/**
 * Source of update information and payloads — the seam the host (and
 * tests) implement. Both calls may throw; a [latestVersion] throw is a
 * failed *check* (never counted as an attempt), a [fetchHandle] throw
 * is a failed download *attempt* (a FAILED event, with auto-retry).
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
 * Per-plugin update manager: check (via the `a.z` status machine) →
 * download → load through the `PluginId.p` gate in
 * [PluginRuntime.tryLoadNewestVersion].
 *
 * Retry semantics (evidenced, see the file KDoc): the attempt counter
 * is the original's in-memory `a.e` map. [beginDownloadAttempt] is
 * `a.A` — it increments on each download initiation and wraps 3 → 1.
 * [canRetry] is `a.m` — true while the recorded count is absent or
 * < 3. A FAILED attempt is answered by an immediate retry while
 * [canRetry] allows; when it does not, the manager simply stops — the
 * plugin is NOT in a terminal failed state, there is no reset API, and
 * the next explicit [update] initiates a fresh download (wrapping the
 * counter). A successful load does not clear the counter (the original
 * never clears `a.e`).
 */
class PluginUpdateManager(
    private val source: PluginUpdateSource,
    private val runtime: PluginRuntime = PluginRuntime(),
    private val nowMillis: () -> Long = { System.currentTimeMillis() },
    private val onStatusChanged: ((PluginId, PluginStatus) -> Unit)? = null
) {
    private val states = ConcurrentHashMap<PluginId, PluginUpdateState>()
    private val attemptCounts = ConcurrentHashMap<PluginId, Int>()
    private val attemptLock = Any()

    /** Current update state of [plugin] (a fresh NOT_INSTALLED snapshot when never touched). */
    fun state(plugin: PluginId): PluginUpdateState = states[plugin] ?: PluginUpdateState(plugin)

    /** Current `a.z` status of [plugin], as last computed. */
    fun status(plugin: PluginId): PluginStatus = state(plugin).status

    /** The recorded attempt count for [plugin], or null when no download was ever initiated. */
    fun attemptCount(plugin: PluginId): Int? = attemptCounts[plugin]

    /** `a.m`: a retry is allowed while the recorded attempt count is absent or < [MAX_UPDATE_ATTEMPTS]. */
    fun canRetry(plugin: PluginId): Boolean {
        val count = attemptCounts[plugin]
        return count == null || count < MAX_UPDATE_ATTEMPTS
    }

    /**
     * `a.A`: record a new download initiation for [plugin] and return
     * the new counter value — 1 when absent or already at the cap
     * (the 3 → 1 wrap), otherwise the incremented count.
     */
    fun beginDownloadAttempt(plugin: PluginId): Int {
        val next = synchronized(attemptLock) {
            val current = attemptCounts[plugin]
            val value = if (current != null && current < MAX_UPDATE_ATTEMPTS) current + 1 else 1
            attemptCounts[plugin] = value
            value
        }
        transition(plugin) { it.copy(attemptCount = next) }
        return next
    }

    private fun transition(plugin: PluginId, update: (PluginUpdateState) -> PluginUpdateState): PluginUpdateState {
        val previous = state(plugin)
        val next = update(previous)
        states[plugin] = next
        if (next.status != previous.status) {
            onStatusChanged?.invoke(plugin, next.status)
        }
        return next
    }

    private fun statusFromRuntime(plugin: PluginId, info: PluginInfo? = null): PluginStatus =
        PluginStatusResolver.compute(plugin, runtime.activeVersion(plugin)?.toString(), info)

    /**
     * Check [source] for the latest version of [plugin] and recompute
     * its `a.z` status, treating the offered version as a supported
     * cached info for the status computation. Ends in NEED_UPGRADE (with
     * [PluginUpdateState.availableVersion] set) only when the status
     * machine says an upgrade is due AND the offered version is
     * admissible for download under `ck8.y` (the `ck8.j` test). A source
     * throw is a failed check: it records the error but does NOT touch
     * the attempt counter and does NOT produce a FAILED event.
     */
    fun checkForUpdate(plugin: PluginId): PluginUpdateState {
        val latest = try {
            source.latestVersion(plugin)
        } catch (e: Exception) {
            return transition(plugin) {
                it.copy(lastError = e.message ?: e.javaClass.simpleName)
            }
        }
        val offeredInfo = latest?.let {
            PluginInfo(name = plugin.pluginName, version = it.toString(), supported = true)
        }
        val computed = statusFromRuntime(plugin, offeredInfo)
        val admissible = latest != null && latest.isAtLeast(plugin.minVersion)
        val upgradeDue = computed == PluginStatus.NEED_UPGRADE && admissible
        return transition(plugin) {
            it.copy(
                status = if (upgradeDue) PluginStatus.NEED_UPGRADE else statusFromRuntime(plugin),
                availableVersion = if (upgradeDue) latest else null,
                lastCheckedMillis = nowMillis(),
                lastError = null
            )
        }
    }

    /**
     * Run the download for [plugin]: check first when no pending version
     * is known, then initiate downloads until one loads (via the `p`
     * gate) or a FAILED event finds [canRetry] exhausted. Returns true
     * on a successful load. Each initiation goes through
     * [beginDownloadAttempt], so a later explicit call after exhaustion
     * wraps the counter 3 → 1 and tries again — no reset needed or
     * offered.
     */
    fun update(plugin: PluginId): Boolean {
        val target = state(plugin).availableVersion ?: checkForUpdate(plugin).availableVersion
            ?: return false
        return attemptDownload(plugin, target)
    }

    /**
     * Entry point for externally-reported installation events (the
     * original's task listener in `com.snaptube.plugin.a`):
     *
     *  - FAILED: while [canRetry] allows, immediately initiate a fresh
     *    download (the original's "can retry download … auto-retry");
     *    when it does not, record the event and stop.
     *  - SUCCESS: load the pending version through the `p` gate, as the
     *    original's listener calls `tryLoadNewestVersion` on success.
     *  - Anything else: recorded only.
     *
     * Returns the download result for FAILED/SUCCESS handling, false
     * otherwise.
     */
    fun onInstallationEvent(
        plugin: PluginId,
        status: PluginInstallationStatus,
        message: String? = null
    ): Boolean {
        transition(plugin) { it.copy(lastInstallationStatus = status, lastError = message ?: it.lastError) }
        return when (status) {
            PluginInstallationStatus.FAILED -> if (canRetry(plugin)) update(plugin) else false
            PluginInstallationStatus.SUCCESS -> {
                val target = state(plugin).availableVersion ?: return false
                attemptDownload(plugin, target)
            }
            else -> false
        }
    }

    private fun attemptDownload(plugin: PluginId, target: PluginVersion): Boolean {
        while (true) {
            beginDownloadAttempt(plugin)
            var fetchError: Exception? = null
            val loaded = runtime.tryLoadNewestVersion(plugin, target) { version ->
                try {
                    source.fetchHandle(plugin, version)
                } catch (e: Exception) {
                    fetchError = e
                    throw e
                }
            }
            if (loaded) {
                transition(plugin) {
                    it.copy(
                        status = PluginStatus.INSTALLED,
                        lastInstallationStatus = PluginInstallationStatus.SUCCESS,
                        availableVersion = null,
                        lastError = null
                    )
                }
                return true
            }
            // Per-attempt FAILED event — answered by an immediate retry
            // while a.m allows, exactly as the original's listener does.
            transition(plugin) {
                it.copy(
                    status = statusFromRuntime(plugin),
                    lastInstallationStatus = PluginInstallationStatus.FAILED,
                    lastError = fetchError?.message ?: "plugin load failed"
                )
            }
            if (!canRetry(plugin)) return false
        }
    }

    companion object {
        /** Evidenced retry cap: the original allows a retry only while the attempt count is < 3. */
        const val MAX_UPDATE_ATTEMPTS = 3
    }
}
