package com.snaptube.desktop.platform

import io.ktor.client.HttpClient
import io.ktor.client.request.get
import io.ktor.client.statement.bodyAsText
import io.ktor.http.HttpStatusCode
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

/**
 * Wave K3 — online config (EXTRACTOR-RE.md §3.4). Wired into the shipped
 * flow in Wave K8.5 (parity Row 20): `YtDlpService` constructs
 * [OnlineConfigClient] with the file-backed store ([FileKeyValueStore]
 * under the app-data dir, the `pref.sites_replace_rules` SharedPreferences
 * role), `Main.kt` triggers a bounded startup fetch
 * (`YtDlpService.refreshOnlineConfig`), and `extractInfo` consults
 * [OnlineConfigClient.rewriteLocation] before registry dispatch. Merely
 * constructing the client still performs no network I/O; only `refresh`
 * fetches. Fetch failures are recorded on the client
 * ([OnlineConfigClient.lastRefreshFailure]) and on the service, never
 * thrown into extraction (the original silently keeps the old config on
 * any failure — fail-open).
 *
 * The original fetches exactly ONE live document for extraction:
 * `android_extractor_site_replacement_rules.json` under
 * `https://api.thejeu.com/onlineConfig/` (staging:
 * `http://staging.api.snaptube.app/onlineConfig/`, selected when the host's
 * `api` preference is not `"online"`). This port reproduces that document's
 * handling (`PluginOnlineResourceManager`):
 *
 *  - Version gate: the document's `_version` is compared with the stored
 *    `_old_version` (here: the value stored under key `_version`, whose
 *    absence reads as the literal default `"_old_version"` — the original
 *    passes `"_old_version"` as the SharedPreferences default). Equal ⇒ the
 *    update is skipped entirely. On a successful update the new `_version`
 *    and `content_update_time` (current time, millis) are stored.
 *  - `key.enable_rewrite_locations` (root-level boolean) is the master
 *    switch, default **true**.
 *  - The root-level `config` array holds `{name, value}` entries; the entry
 *    named `key.webview_url_rewrites` has a value of shape
 *    `{urls: [{location, rewrite}]}` — each pair becomes a
 *    location → rewrite rule.
 *
 * Storage is a seam ([KeyValueStore]): an in-memory implementation (tests
 * and bare constructions) and, since K8.5, the shipped file-backed
 * implementation. The original's SharedPreferences file for the rules is
 * `pref.sites_replace_rules`; the `api` host-selection preference lives in
 * the host's main preferences file, a separate store.
 */

/** Tiny key-value storage seam (the original's SharedPreferences role). */
interface KeyValueStore {
    fun getString(key: String): String?
    fun getBoolean(key: String): Boolean?
    fun getLong(key: String): Long?
    fun putString(key: String, value: String)
    fun putBoolean(key: String, value: Boolean)
    fun putLong(key: String, value: Long)
    fun clear()
    fun keys(): Set<String>
}

/**
 * File-backed [KeyValueStore] (Wave K8.5): the SharedPreferences role with
 * real persistence — one file per preferences file, in
 * `java.util.Properties` format (its escaping round-trips URL keys and
 * values safely). Values are stored as strings; booleans and longs are
 * written in their canonical text form and parsed back on read. Every
 * mutation is written through to disk; a failed write is dropped
 * (best-effort, matching the breaker / plugin-info stores' posture), and
 * an unreadable file loads as empty. Supplied by `YtDlpService` for both
 * the online-config rules store (`pref.sites_replace_rules` role) and the
 * host-preferences store (the main SharedPreferences role, holding the
 * `api` selection key).
 */
class FileKeyValueStore(private val file: java.io.File) : KeyValueStore {
    private val values = mutableMapOf<String, String>()

    init {
        try {
            if (file.isFile) {
                val props = java.util.Properties()
                file.inputStream().use { props.load(it) }
                for (name in props.stringPropertyNames()) {
                    props.getProperty(name)?.let { values[name] = it }
                }
            }
        } catch (e: Exception) {
            // Best-effort: an unreadable store loads as empty.
            values.clear()
        }
    }

    @Synchronized
    override fun getString(key: String): String? = values[key]

    @Synchronized
    override fun getBoolean(key: String): Boolean? = values[key]?.toBooleanStrictOrNull()

    @Synchronized
    override fun getLong(key: String): Long? = values[key]?.toLongOrNull()

    @Synchronized
    override fun putString(key: String, value: String) {
        values[key] = value
        persist()
    }

    @Synchronized
    override fun putBoolean(key: String, value: Boolean) {
        values[key] = value.toString()
        persist()
    }

    @Synchronized
    override fun putLong(key: String, value: Long) {
        values[key] = value.toString()
        persist()
    }

    @Synchronized
    override fun clear() {
        values.clear()
        persist()
    }

    @Synchronized
    override fun keys(): Set<String> = values.keys.toSet()

    private fun persist() {
        try {
            file.parentFile?.mkdirs()
            val props = java.util.Properties()
            for ((k, v) in values) props.setProperty(k, v)
            file.outputStream().use { props.store(it, null) }
        } catch (e: Exception) {
            // Best-effort: a failed persist must not fail the caller.
        }
    }
}

/** In-memory [KeyValueStore] (no persistence; the default). */
class InMemoryKeyValueStore : KeyValueStore {
    private val strings = mutableMapOf<String, String>()
    private val booleans = mutableMapOf<String, Boolean>()
    private val longs = mutableMapOf<String, Long>()

    @Synchronized
    override fun getString(key: String): String? = strings[key]

    @Synchronized
    override fun getBoolean(key: String): Boolean? = booleans[key]

    @Synchronized
    override fun getLong(key: String): Long? = longs[key]

    @Synchronized
    override fun putString(key: String, value: String) {
        strings[key] = value
    }

    @Synchronized
    override fun putBoolean(key: String, value: Boolean) {
        booleans[key] = value
    }

    @Synchronized
    override fun putLong(key: String, value: Long) {
        longs[key] = value
    }

    @Synchronized
    override fun clear() {
        strings.clear()
        booleans.clear()
        longs.clear()
    }

    @Synchronized
    override fun keys(): Set<String> = strings.keys + booleans.keys + longs.keys
}

/**
 * Parsed site-replacement rules (the original persists these as flat
 * location → rewrite string entries alongside the switch/version keys).
 */
data class SiteReplacementRules(
    val enableRewriteLocations: Boolean = true,
    val rewrites: Map<String, String> = emptyMap(),
    val version: String? = null
) {
    /** The rewrite for [location], or null — always null when the master switch is off. */
    fun rewriteLocation(location: String): String? =
        if (!enableRewriteLocations) null else rewrites[location]
}

/**
 * Fetches and applies the one live online-config document. Constructing
 * this client is harmless and does no network I/O; only [refresh]
 * fetches. Since Wave K8.5 the shipped flow (`YtDlpService`) constructs
 * it with a [FileKeyValueStore] and refreshes it at startup.
 */
class OnlineConfigClient(
    private val httpClient: HttpClient,
    private val store: KeyValueStore = InMemoryKeyValueStore(),
    private val staging: Boolean = false,
    private val nowMillis: () -> Long = { System.currentTimeMillis() }
) {
    private val json = Json { ignoreUnknownKeys = true; isLenient = true }

    @Volatile
    private var cachedRules: SiteReplacementRules? = null

    /**
     * K8.5: the most recent refresh failure, or null when the last
     * refresh applied an update or was skipped by the version gate.
     * Failures are RECORDED here (and mirrored by the host service),
     * never thrown: the original silently keeps the old config on any
     * failure, and extraction proceeds with whatever rules are current.
     */
    @Volatile
    var lastRefreshFailure: String? = null
        private set

    /** K8.5: total recorded refresh failures since construction. */
    @Volatile
    var refreshFailureCount: Int = 0
        private set

    private fun recordFailure(reason: String) {
        lastRefreshFailure = reason
        refreshFailureCount++
    }

    /** Full URL of the one live document, per the selected environment. */
    fun documentUrl(): String = (if (staging) BASE_URL_STAGING else BASE_URL_ONLINE) + DOCUMENT_NAME

    /**
     * Fetch the document and apply it through the version gate.
     * Returns true when an update was applied, false when the fetch failed
     * (the original silently keeps the old config on any failure; the
     * failure is recorded in [lastRefreshFailure]) or the version gate
     * skipped the update (not a failure — nothing is recorded).
     */
    suspend fun refresh(): Boolean {
        val response = try {
            httpClient.get(documentUrl())
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            recordFailure("online config fetch failed: ${e.message ?: e.javaClass.simpleName}")
            return false
        }
        if (response.status != HttpStatusCode.OK) {
            recordFailure("online config fetch failed: HTTP ${response.status.value}")
            return false
        }
        val body = runCatching { response.bodyAsText() }.getOrElse { e ->
            recordFailure("online config body read failed: ${e.message ?: e.javaClass.simpleName}")
            return false
        }
        val doc = runCatching { json.parseToJsonElement(body).jsonObject }.getOrElse { e ->
            recordFailure("online config document parse failed: ${e.message ?: e.javaClass.simpleName}")
            return false
        }
        val applied = applyDocument(doc)
        if (applied) {
            lastRefreshFailure = null
        } else if (doc[KEY_VERSION]?.jsonPrimitive?.contentOrNull == null) {
            // Not a version-gate skip: the document is malformed.
            recordFailure("online config document has no $KEY_VERSION — not applied")
        }
        return applied
    }

    /**
     * Apply an already-fetched document (the original's
     * `updatePreference(name, JSONObject)`), honouring the version gate:
     * a document whose `_version` equals the stored one is skipped
     * (returns false, store untouched). On apply, the store is cleared and
     * rewritten — switch, rewrite pairs, `_version`, `content_update_time` —
     * mirroring the original's `editor.clear()` + puts.
     */
    fun applyDocument(doc: JsonObject): Boolean {
        val version = doc[KEY_VERSION]?.jsonPrimitive?.contentOrNull ?: return false
        val storedVersion = store.getString(KEY_VERSION) ?: OLD_VERSION_DEFAULT
        if (version == storedVersion) return false

        val rules = parseRules(doc, version)
        store.clear()
        store.putBoolean(KEY_ENABLE_REWRITE_LOCATIONS, rules.enableRewriteLocations)
        for ((location, rewrite) in rules.rewrites) {
            store.putString(location, rewrite)
        }
        store.putString(KEY_VERSION, version)
        store.putLong(KEY_CONTENT_UPDATE_TIME, nowMillis())
        cachedRules = rules
        return true
    }

    /**
     * Parse a document into [SiteReplacementRules] without touching the
     * store (the pure core of [applyDocument], exposed for testing).
     *
     * Shape (from the decompiled `PluginOnlineResourceManager`):
     * root object with `_version`, optional root boolean
     * `key.enable_rewrite_locations`, and a root `config` array of
     * `{name, value}`; the `key.webview_url_rewrites` entry's value is
     * `{urls: [{location, rewrite}]}`.
     */
    fun parseRules(doc: JsonObject, version: String? = null): SiteReplacementRules {
        val enable = doc[KEY_ENABLE_REWRITE_LOCATIONS]?.jsonPrimitive?.booleanOrNull ?: true
        val rewrites = linkedMapOf<String, String>()
        val config = doc[KEY_CONFIG]?.let { runCatching { it.jsonArray }.getOrNull() }
        if (config != null) {
            for (entry in config) {
                val entryObj = runCatching { entry.jsonObject }.getOrNull() ?: continue
                val name = entryObj[KEY_NAME]?.jsonPrimitive?.contentOrNull ?: continue
                if (name != KEY_WEBVIEW_URL_REWRITE) continue
                val value = runCatching { entryObj[KEY_VALUE]?.jsonObject }.getOrNull() ?: continue
                val urls = runCatching { value[KEY_URLS]?.jsonArray }.getOrNull() ?: continue
                for (urlEntry in urls) {
                    val urlObj = runCatching { urlEntry.jsonObject }.getOrNull() ?: continue
                    val location = urlObj[KEY_LOCATION]?.jsonPrimitive?.contentOrNull ?: continue
                    val rewrite = urlObj[KEY_REWRITE]?.jsonPrimitive?.contentOrNull ?: continue
                    rewrites[location] = rewrite
                }
            }
        }
        return SiteReplacementRules(
            enableRewriteLocations = enable,
            rewrites = rewrites,
            version = version ?: doc[KEY_VERSION]?.jsonPrimitive?.contentOrNull
        )
    }

    /** Current rules: the last applied document, else re-read from the store. */
    fun currentRules(): SiteReplacementRules {
        cachedRules?.let { return it }
        val enable = store.getBoolean(KEY_ENABLE_REWRITE_LOCATIONS) ?: true
        val rewrites = linkedMapOf<String, String>()
        for (key in store.keys()) {
            if (key == KEY_VERSION || key == KEY_CONTENT_UPDATE_TIME || key == KEY_ENABLE_REWRITE_LOCATIONS) {
                continue
            }
            store.getString(key)?.let { rewrites[key] = it }
        }
        val rules = SiteReplacementRules(
            enableRewriteLocations = enable,
            rewrites = rewrites,
            version = store.getString(KEY_VERSION)
        )
        cachedRules = rules
        return rules
    }

    /** The rewrite for [location] under the current rules (master switch honoured). */
    fun rewriteLocation(location: String): String? = currentRules().rewriteLocation(location)

    companion object {
        const val BASE_URL_ONLINE = "https://api.thejeu.com/onlineConfig/"
        const val BASE_URL_STAGING = "http://staging.api.snaptube.app/onlineConfig/"
        const val DOCUMENT_NAME = "android_extractor_site_replacement_rules.json"

        const val PREF_SITES_REPLACE_RULES = "pref.sites_replace_rules"
        const val KEY_VERSION = "_version"

        /**
         * The host-selection preference (§3.4): `PluginOnlineResourceManager
         * .isOnlineApi()` reads the host preferences key `"api"` with
         * default `"online"`; the production base is used iff the value
         * equals `"online"`, any other value selects staging. (Not to be
         * confused with the feedback client's separate `o.pdd` mechanism,
         * which reads the same-named key for its own Retrofit base —
         * different consumer, different staging host.)
         */
        const val KEY_API = "api"
        const val API_ONLINE = "online"

        /** True when [apiPref] selects the staging base (see [KEY_API]). */
        fun stagingFromApiPref(apiPref: String?): Boolean =
            (apiPref ?: API_ONLINE) != API_ONLINE

        /** The original's SharedPreferences default when no version is stored. */
        const val OLD_VERSION_DEFAULT = "_old_version"
        const val KEY_CONTENT_UPDATE_TIME = "content_update_time"
        const val KEY_ENABLE_REWRITE_LOCATIONS = "key.enable_rewrite_locations"
        const val KEY_WEBVIEW_URL_REWRITE = "key.webview_url_rewrites"
        const val KEY_CONFIG = "config"
        const val KEY_NAME = "name"
        const val KEY_VALUE = "value"
        const val KEY_URLS = "urls"
        const val KEY_LOCATION = "location"
        const val KEY_REWRITE = "rewrite"
    }
}

/**
 * The §3.4 PageContext remote-switch set, with the original defaults.
 *
 * The first three are host-side `GlobalConfig` values (the host class is
 * outside the decompiled filter set, so no in-plugin default is evidenced):
 *  - [isExtractBackgroundWebEnabled] — `is_extract_background_web_enabled`
 *  - [isUmpTestEnabled] — `is_ump_test_enabled`
 *  - [isPlayMuxEnabled] — `is_play_mux_enabled` (host-side; **no default in
 *    the filtered code — false is used here and is a desktop choice, not a
 *    recovered default**)
 *  - [isRemoveUnplayable] — `is_remove_unplayable`, plugin-side default **true**.
 */
data class RemoteSwitches(
    val isExtractBackgroundWebEnabled: Boolean = false,
    val isUmpTestEnabled: Boolean = false,
    val isPlayMuxEnabled: Boolean = false,
    val isRemoveUnplayable: Boolean = true
)
