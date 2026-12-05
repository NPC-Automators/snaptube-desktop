package com.snaptube.desktop.engine

import com.snaptube.desktop.data.AppPaths
import com.snaptube.desktop.data.SiteCatalog
import com.snaptube.desktop.extractor.BackgroundWebExtractProvider
import com.snaptube.desktop.extractor.CachingPlayerPoTokenProvider
import com.snaptube.desktop.extractor.ExtractError
import com.snaptube.desktop.extractor.ExtractionException
import com.snaptube.desktop.extractor.ExtractorRegistry
import com.snaptube.desktop.extractor.FacebookWebExtractor
import com.snaptube.desktop.extractor.FilePoTokenBreakerStore
import com.snaptube.desktop.extractor.PageContext
import com.snaptube.desktop.extractor.PageScrapeClients
import com.snaptube.desktop.extractor.PageScrapeFetcher
import com.snaptube.desktop.extractor.PlayerJsDecipherer
import com.snaptube.desktop.extractor.PlayerJsManager
import com.snaptube.desktop.extractor.PoTokenBreakerStore
import com.snaptube.desktop.extractor.PoTokenProviders
import com.snaptube.desktop.extractor.RhinoJsEngine
import com.snaptube.desktop.extractor.WebExtractFailureStore
import com.snaptube.desktop.extractor.YouTubeApiClient
import com.snaptube.desktop.extractor.YouTubeDataAdapterClient
import com.snaptube.desktop.extractor.YouTubeExtractor
import com.snaptube.desktop.extractor.onesie.OnesieBridgeTransport
import com.snaptube.desktop.extractor.onesie.OnesieEndpointResolver
import com.snaptube.desktop.extractor.onesie.OnesieHttpTransport
import com.snaptube.desktop.extractor.onesie.OnesieOrchestrator
import com.snaptube.desktop.platform.FileKeyValueStore
import com.snaptube.desktop.platform.FilePluginInfoStore
import com.snaptube.desktop.platform.KeyValueStore
import com.snaptube.desktop.platform.LoadedPlugin
import com.snaptube.desktop.platform.OnlineConfigClient
import com.snaptube.desktop.platform.PluginId
import com.snaptube.desktop.platform.PluginInfoCache
import com.snaptube.desktop.platform.PluginLoader
import com.snaptube.desktop.platform.PluginRuntime
import com.snaptube.desktop.platform.PluginVersion
import com.snaptube.desktop.platform.RemoteSwitches
import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.model.FormatOption
import com.snaptube.desktop.model.MediaItem
import com.snaptube.desktop.model.MediaKind
import com.snaptube.desktop.model.MediaProbeInfo
import com.snaptube.desktop.model.MusicShelf
import com.snaptube.desktop.model.SearchFilter
import com.snaptube.desktop.model.SniffedMediaLink
import com.snaptube.desktop.model.SubtitleOption
import com.snaptube.desktop.model.VideoComment
import io.ktor.client.HttpClient
import io.ktor.client.engine.cio.CIO
import io.ktor.client.request.get
import io.ktor.client.request.header
import io.ktor.client.request.parameter
import io.ktor.client.request.post
import io.ktor.client.request.setBody
import io.ktor.client.statement.bodyAsBytes
import io.ktor.client.statement.bodyAsText
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import java.io.File
import java.util.concurrent.ConcurrentHashMap

/** The original's JS-cache warm-up video id (§1.1: `preloadYouTubeJsCode`). */
private const val PRELOAD_VIDEO_ID = "jNQXAC9IVRw"

class YtDlpService(
    private val httpClient: HttpClient = HttpClient(CIO),
    extractorRegistryOverride: ExtractorRegistry? = null,
    private val youTubeDataAdapter: YouTubeDataAdapterClient = YouTubeDataAdapterClient(httpClient),
    availabilityCheckerOverride: com.snaptube.desktop.platform.AvailabilityChecker? = null,
    // ------------------------------------------------------------------
    // K7 host configuration. The app supplies these (defaults read the
    // app's SNAPTUBE_* environment config, matching the existing
    // SNAPTUBE_APP_DATA_DIR / SNAPTUBE_DOWNLOAD_DIR pattern); tests and
    // hosts may override any of them directly.
    // ------------------------------------------------------------------
    private val appDataDir: File = AppPaths.appDataDir,
    private val onesieApiKey: String = System.getenv("SNAPTUBE_ONESIE_API_KEY") ?: "",
    private val facebookBackgroundWebEnabled: Boolean =
        System.getenv("SNAPTUBE_FACEBOOK_BG_WEB")?.equals("true", ignoreCase = true) ?: false,
    private val facebookBackgroundWebProvider: BackgroundWebExtractProvider? = null,
    /**
     * K8.3-G9: a host-supplied background-WebView bridge. When a
     * bridge is supplied (Android's real WebView host, or any host
     * embedding one) and no explicit [facebookBackgroundWebProvider]
     * override was given, the shipped construction engages the REAL
     * [com.snaptube.desktop.extractor.FacebookBackgroundWebProvider]
     * over it — replacing the K5–K7.1 permanent null. Desktop supplies
     * no bridge (no WebView host), so the provider stays absent there:
     * the honest `webview_unsupported` absence, not a fake provider.
     */
    private val backgroundWebBridge: com.snaptube.desktop.extractor.BackgroundWebBridge? = null,
    /**
     * K7-B6 kill-switch for the availability gate: the original ALWAYS
     * gates non-player sources, so the gate defaults ON here (the
     * pre-K7 opt-in default was a divergence). A host disables it only
     * deliberately, via `SNAPTUBE_AVAILABILITY_GATE=false` or this
     * parameter.
     */
    val availabilityGateEnabled: Boolean =
        availabilityGateEnabledFromEnv(System.getenv("SNAPTUBE_AVAILABILITY_GATE")),
    private val poTokenProviderOverride: com.snaptube.desktop.extractor.PoTokenProvider? = null,
    private val onesieOrchestratorOverride: OnesieOrchestrator? = null,
    val youTubeApiEnabled: Boolean =
        System.getenv("SNAPTUBE_YOUTUBEAPI_ENABLED")?.equals("true", ignoreCase = true) ?: false,
    /**
     * K8.1-G1 gates: the original's registry gates are HOST-MANIFEST
     * meta-data switches (`un4.j()` = `is_meta_search_support`,
     * `un4.k()` = `is_movie_tv_extract_support`, both default FALSE —
     * doc 03 §2). The desktop equivalent is app configuration in the
     * same SNAPTUBE_* pattern, DEFAULT FALSE (only the literal `true`
     * enables), supplied here in the shipped construction: when on,
     * the gated extractors register in PluginProvider order.
     */
    val metaSearchEnabled: Boolean =
        gateEnabledFromEnv(System.getenv("SNAPTUBE_META_SEARCH_SUPPORT")),
    val movieTvEnabled: Boolean =
        gateEnabledFromEnv(System.getenv("SNAPTUBE_MOVIE_TV_EXTRACT_SUPPORT")),
    /**
     * K7.1-C1/Item 4: the player-POT preference gate
     * (`key.is_po_token_enabled`, default TRUE in the original) is now
     * supplied in the SHIPPED construction, from app configuration —
     * the `SNAPTUBE_PO_TOKEN_ENABLED` environment flag, following the
     * same pattern as the other `SNAPTUBE_*` flags — instead of being
     * a constructor seam of [YouTubeExtractor] that this service never
     * passed (which left the shipped flow always default-true by
     * accident). Only the literal value `false` disables it.
     */
    val playerPotEnabled: Boolean =
        poTokenEnabledFromEnv(System.getenv("SNAPTUBE_PO_TOKEN_ENABLED")),
    /**
     * K7.1-B3/Item 1: the startup plugin directory and its pinned
     * signer fingerprints, from app configuration
     * (`SNAPTUBE_PLUGIN_DIR`, `SNAPTUBE_PLUGIN_TRUSTED_CERT_SHA256`
     * as a comma-separated fingerprint list). Null/empty = no startup
     * plugin loading is configured (the desktop has no plugin
     * download channel, so no directory or signer is invented).
     */
    private val pluginDir: File? =
        System.getenv("SNAPTUBE_PLUGIN_DIR")?.takeIf { it.isNotBlank() }?.let { File(it) },
    private val pluginTrustedCertSha256: Set<String> =
        parseTrustedCertSha256(System.getenv("SNAPTUBE_PLUGIN_TRUSTED_CERT_SHA256")),
    /**
     * K8.5 (parity Row 20): test/host seam for the online-config
     * client. The shipped default (null) constructs the real client
     * over the persisted store — see [onlineConfigClient].
     */
    private val onlineConfigClientOverride: OnlineConfigClient? = null,
    /**
     * K8.5: test/host seam for the §3.4 PageContext switch set. The
     * shipped default (null) derives [remoteSwitches] from app
     * configuration (the Facebook background-web env flag seeds
     * `is_extract_background_web_enabled`, as it did pre-K8.5; the
     * remaining switches take the [RemoteSwitches] defaults, which
     * carry the original defaults).
     */
    private val remoteSwitchesOverride: RemoteSwitches? = null
) {
    companion object {
        /** The availability gate is ON unless the flag is literally `false`. */
        fun availabilityGateEnabledFromEnv(value: String?): Boolean =
            value?.equals("false", ignoreCase = true) != true

        /** The player-POT pref gate is ON unless the flag is literally `false`. */
        fun poTokenEnabledFromEnv(value: String?): Boolean =
            value?.equals("false", ignoreCase = true) != true

        /**
         * K8.1 gates (doc 03 §2): the meta-search / movie-TV manifest
         * switches default FALSE — only the literal `true` enables.
         */
        fun gateEnabledFromEnv(value: String?): Boolean =
            value?.equals("true", ignoreCase = true) == true

        /**
         * K8.1-G8: the REAL Ktor fetcher for the YOUTUBEAPI client —
         * the same HTTP stack as [PageScrapeClients]. It POSTs the
         * player request (the YOUTUBEAPI config's ANDROID client
         * context + videoId) to the youtubei player endpoint on the
         * googleapis host and returns the parsed player-response
         * JSON. NO API key is sent: the client table has no apiKey
         * by design (EXTRACTOR-RE §2.1) and none is invented here.
         * A non-success HTTP status throws [java.io.IOException], so
         * the sweep records the attempt as a failure (never as a
         * silent null success).
         */
        fun youTubeApiFetcher(
            client: HttpClient
        ): suspend (videoId: String) -> JsonObject? = { videoId ->
            val response = client.post(YOUTUBE_API_PLAYER_URL) {
                header("Content-Type", "application/json")
                header(
                    "User-Agent",
                    "com.google.android.youtube/19.28.35 (Linux; U;  Android 11) gzip"
                )
                setBody(
                    "{\"context\":{\"client\":{\"clientName\":\"ANDROID\"," +
                        "\"clientVersion\":\"19.28.35\",\"hl\":\"en\",\"gl\":\"US\"}}," +
                        "\"videoId\":\"$videoId\",\"playbackContext\":" +
                        "{\"contentPlaybackContext\":{\"vis\":0,\"lactMilliseconds\":\"-1\"}}," +
                        "\"racyCheckOk\":true,\"contentCheckOk\":true}"
                )
            }
            if (response.status.value !in 200..299) {
                throw java.io.IOException(
                    "YOUTUBEAPI player request failed: HTTP ${response.status.value}"
                )
            }
            val text = response.bodyAsText()
            if (text.isBlank()) {
                null
            } else {
                runCatching {
                    Json.parseToJsonElement(text) as? JsonObject
                }.getOrNull()
            }
        }

        /** The youtubei player endpoint host for the official-API path (no key, §2.1). */
        const val YOUTUBE_API_PLAYER_URL =
            "https://youtubei.googleapis.com/youtubei/v1/player?prettyPrint=false"

        /** Comma-separated SHA-256 fingerprints -> the pinned signer set. */
        fun parseTrustedCertSha256(value: String?): Set<String> =
            value?.split(',')?.map { it.trim() }?.filter { it.isNotEmpty() }?.toSet()
                ?: emptySet()

        /**
         * K8.5: the startup online-config fetch is bounded — a hung
         * config endpoint must never block extraction indefinitely.
         * On timeout the previous rules stay in force and the timeout
         * is recorded (see [refreshOnlineConfig]).
         */
        const val ONLINE_CONFIG_FETCH_TIMEOUT_MILLIS: Long = 15_000
    }
    private val json = Json { ignoreUnknownKeys = true; isLenient = true }
    private val feedCache = ConcurrentHashMap<String, List<MediaItem>>()
    private val musicShelfCache = ConcurrentHashMap<String, List<MusicShelf>>()

    /**
     * K7-B8: the PO-token breaker's PERSISTED store — a file under the
     * app data dir, supplied to both minters through
     * [PoTokenProviders.webViewProvider]. Trips and counters now
     * survive restarts; the shipped default is no longer in-memory-only.
     */
    val poTokenBreakerStore: PoTokenBreakerStore =
        FilePoTokenBreakerStore(File(appDataDir, "po-token-breaker.state"))

    /**
     * K7-B1: the PO provider is CONSTRUCTED and supplied to the
     * YouTube extractor — BotGuard + BaseJsPatch through
     * [PoTokenProviders.webViewProvider] (sharing the persisted
     * breaker store), wrapped in the K7-C1 per-visitorData player-POT
     * cache. Desktop minting still honestly fails
     * `webview_unsupported` at the bridge (no WebView host exists);
     * the wiring, caches and breaker integration are live, not
     * null-defaulted.
     */
    val poTokenProvider: com.snaptube.desktop.extractor.PoTokenProvider =
        poTokenProviderOverride ?: CachingPlayerPoTokenProvider(
            PoTokenProviders.webViewProvider(
                httpClient,
                onesieApiKey,
                breakerStore = poTokenBreakerStore
            )
        )

    /**
     * K7-B2: the Onesie orchestrator, built when the host configured
     * an API key (app config / `SNAPTUBE_ONESIE_API_KEY`). The bridge
     * transport is the app's Ktor client (the original's `xlc.E`
     * position); the resolver's plain-GET transport likewise.
     * Unconfigured ⇒ null, and the sweep records the precise
     * not-wired reason.
     */
    val onesieOrchestrator: OnesieOrchestrator? = onesieOrchestratorOverride
        ?: if (onesieApiKey.isNotBlank()) {
            OnesieOrchestrator(
                onesieApiKey,
                resolver = OnesieEndpointResolver(
                    OnesieHttpTransport { url, headers ->
                        httpClient.get(url) {
                            headers.forEach { (k, v) -> header(k, v) }
                        }.bodyAsText()
                    }
                ),
                bridge = OnesieBridgeTransport { url, headers, base64Body ->
                    httpClient.post(url) {
                        headers.forEach { (k, v) -> header(k, v) }
                        setBody(base64Body)
                    }.bodyAsBytes()
                }
            )
        } else {
            null
        }

    /**
     * K7-B3: the plugin system is supplied with REAL file persistence
     * (`PLUGIN_INFO_<name>` keys under the app data dir), so gate
     * decisions survive restarts as in the original.
     */
    val pluginInfoCache: PluginInfoCache =
        PluginInfoCache(FilePluginInfoStore(File(appDataDir, "plugin-info")))

    /** The hot-swap runtime the app flow loads plugins into (K7-B3). */
    val pluginRuntime: PluginRuntime = PluginRuntime()

    /** The registry extraction dispatches through (plugin extractors first). */
    val extractorRegistry: ExtractorRegistry =
        extractorRegistryOverride ?: buildDefaultRegistry()

    /** The availability checker the gate runs (K7-B6). */
    val availabilityChecker: com.snaptube.desktop.platform.AvailabilityChecker =
        availabilityCheckerOverride
            ?: com.snaptube.desktop.platform.AvailabilityChecker(httpClient)

    /**
     * K8.5 (parity Row 20): the host's main-preferences store — the
     * desktop role of the original's main SharedPreferences file (the
     * one `isOnlineApi()` reads the `api` selection key from). Separate
     * from the rules store, as in the original.
     */
    private val hostPreferencesStore: KeyValueStore =
        FileKeyValueStore(File(appDataDir, "host-preferences.store"))

    /**
     * K8.5: the online-config rules store — PERSISTED, file-backed
     * under the app data dir (the `pref.sites_replace_rules`
     * SharedPreferences role), the same treatment the breaker and
     * plugin-info stores got in K7/K7.1. Applied rules, the stored
     * `_version` and `content_update_time` now survive restarts; the
     * pre-K8.5 in-memory-only default is the gap this wave closes.
     */
    val onlineConfigStore: KeyValueStore =
        FileKeyValueStore(File(appDataDir, "online-config-rules.store"))

    /**
     * K8.5: the shipped online-config client (§3.4). Host selection
     * follows the recovered mechanism: the persisted `api` preference
     * (default `"online"`) — production unless the stored value is not
     * `"online"`, per `PluginOnlineResourceManager.isOnlineApi()`.
     * Constructing it performs no network I/O; [refreshOnlineConfig]
     * fetches.
     */
    val onlineConfigClient: OnlineConfigClient = onlineConfigClientOverride
        ?: OnlineConfigClient(
            httpClient,
            store = onlineConfigStore,
            staging = OnlineConfigClient.stagingFromApiPref(
                hostPreferencesStore.getString(OnlineConfigClient.KEY_API)
            )
        )

    /**
     * K8.5: the §3.4 PageContext remote-switch set as the shipped host
     * supplies it. Its values flow into every extraction's
     * [PageContext] extras at the [extractInfo] construction — the
     * original's `BaseVideoUrlExtractor.D()` position — instead of
     * remaining a standalone model. The Facebook background-web env
     * flag seeds `is_extract_background_web_enabled` (its pre-K8.5
     * route into the same extra); the other switches carry the
     * [RemoteSwitches] defaults (the original defaults).
     */
    val remoteSwitches: RemoteSwitches = remoteSwitchesOverride ?: RemoteSwitches(
        isExtractBackgroundWebEnabled = facebookBackgroundWebEnabled
    )

    private val recordedOnlineConfigFailures = mutableListOf<String>()

    /**
     * Online-config refresh failures recorded so far (K8.5) — a failed
     * or timed-out startup fetch is NEVER swallowed silently and never
     * fails extraction: it lands here, and the previously applied
     * rules stay in force (fail-open, as in the original).
     */
    val onlineConfigRefreshFailures: List<String>
        get() = synchronized(recordedOnlineConfigFailures) {
            recordedOnlineConfigFailures.toList()
        }

    /**
     * K8.5: the shipped startup fetch of the one live online-config
     * document — invoked from `Main.kt` at app startup alongside
     * [loadStartupPlugins] (the original's host config framework
     * fetches the document for the plugin; a startup fetch is the
     * honest desktop equivalent — §3.4 evidences no other timing).
     * Bounded by [ONLINE_CONFIG_FETCH_TIMEOUT_MILLIS]; returns true
     * when an update was applied. A failure or timeout is recorded in
     * [onlineConfigRefreshFailures] and returns false; extraction is
     * never blocked or failed by it.
     */
    suspend fun refreshOnlineConfig(): Boolean {
        val failuresBefore = onlineConfigClient.refreshFailureCount
        val applied = kotlinx.coroutines.withTimeoutOrNull(
            ONLINE_CONFIG_FETCH_TIMEOUT_MILLIS
        ) {
            onlineConfigClient.refresh()
        }
        if (applied == null) {
            synchronized(recordedOnlineConfigFailures) {
                recordedOnlineConfigFailures +=
                    "online config fetch timed out after " +
                    "$ONLINE_CONFIG_FETCH_TIMEOUT_MILLIS ms — previous rules kept"
            }
            return false
        }
        if (onlineConfigClient.refreshFailureCount > failuresBefore) {
            onlineConfigClient.lastRefreshFailure?.let { failure ->
                synchronized(recordedOnlineConfigFailures) {
                    recordedOnlineConfigFailures += failure
                }
            }
        }
        return applied
    }

    private fun buildDefaultRegistry(): ExtractorRegistry {
        // K8.1-G1: the shipped registry is the full PluginProvider
        // order (doc 03 §3), assembled by OtherSiteRegistryFactory.
        // The shared Ktor-backed fetcher is the same HTTP stack as
        // PageScrapeClients; the redirect resolver reads the final
        // request URL after Ktor's redirect handling.
        val siteFetcher = com.snaptube.desktop.extractor.SitePageFetcher { url, headers ->
            httpClient.get(url) {
                headers.forEach { (k, v) -> header(k, v) }
            }.bodyAsText()
        }
        val redirectResolver = com.snaptube.desktop.extractor.RedirectResolver { url ->
            runCatching {
                val response = httpClient.get(url) {
                    header(
                        "User-Agent",
                        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 " +
                            "(KHTML, like Gecko) Chrome/127.0.0.0 Safari/537.36"
                    )
                }
                response.bodyAsText()
                val finalUrl = response.call.request.url.toString()
                finalUrl.takeIf { it.isNotBlank() && it != url }
            }.getOrNull()
        }
        val youtubeExtractor = YouTubeExtractor(
                httpClient,
                decipherer = PlayerJsDecipherer(
                    PlayerJsManager(
                        httpClient,
                        RhinoJsEngine(),
                        watchPageFetcher = { videoId ->
                            httpClient.get("https://www.youtube.com/watch?v=$videoId") {
                                header(
                                    "User-Agent",
                                    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 " +
                                        "(KHTML, like Gecko) Chrome/127.0.0.0 Safari/537.36"
                                )
                            }.bodyAsText()
                        }
                    )
                ),
                // K7-B1: PO providers supplied (see poTokenProvider).
                poTokenProvider = poTokenProvider,
                // K7-B4: real default page-scrape + YOUTUBEAPI
                // components (Ktor-backed fetcher; the API client
                // self-gates on its enabled flag, as the original's
                // mi8.b gate does — supplied, not null, so its failure
                // is recorded as a failure).
                pageScrapeClients = PageScrapeClients(
                    PageScrapeFetcher { url, headers ->
                        httpClient.get(url) {
                            headers.forEach { (k, v) -> header(k, v) }
                        }.bodyAsText()
                    }
                ),
                youTubeApiClient = YouTubeApiClient(
                    enabled = youTubeApiEnabled,
                    // K8.1-G8: a REAL Ktor fetcher (was the null-returning
                    // seam) — with SNAPTUBE_YOUTUBEAPI_ENABLED=true the
                    // client makes real attempts and failures record as
                    // failures. No API key exists by design (§2.1).
                    apiFetcher = youTubeApiFetcher(httpClient)
                ),
                // K7-B2: Onesie transport when configured.
                onesieOrchestrator = onesieOrchestrator,
                // K7.1-C1/Item 4: the POT pref gate, supplied from
                // app configuration (see [playerPotEnabled]).
                playerPotEnabled = { playerPotEnabled }
        )
        // K7-B7: Facebook's background-web provider comes from app
        // configuration; the enable flag is supplied per-request in
        // extractInfo's PageContext extras.
        // K8.3-G9: an explicit provider override wins; otherwise a
        // supplied background-WebView bridge engages the real
        // FacebookBackgroundWebProvider (no more permanent null when
        // a host IS available).
        val effectiveFacebookProvider = facebookBackgroundWebProvider
            ?: backgroundWebBridge?.let {
                com.snaptube.desktop.extractor.FacebookBackgroundWebProvider(it)
            }
        val facebookExtractor = FacebookWebExtractor(effectiveFacebookProvider)
        return ExtractorRegistry(
            com.snaptube.desktop.extractor.OtherSiteRegistryFactory.build(
                youtube = youtubeExtractor,
                facebook = facebookExtractor,
                fetcher = siteFetcher,
                redirectResolver = redirectResolver,
                metaSearchEnabled = metaSearchEnabled,
                movieTvEnabled = movieTvEnabled
            )
        )
    }

    /**
     * K7-B3: the app flow's gated hot-swap entry — loads [jar] as
     * [version] of [plugin] through `PluginId.p`
     * ([PluginLoader.loadNewestInto]) against the service's runtime
     * and info cache. On success the plugin's extractor is registered
     * for dispatch (plugin-first). Returns the loaded plugin, or null
     * when the gate is closed / verification fails.
     */
    fun loadNewestPlugin(
        plugin: PluginId,
        version: PluginVersion,
        jar: File,
        trustedCertSha256: Set<String>
    ): LoadedPlugin? {
        val loaded = PluginLoader(trustedCertSha256)
            .loadNewestInto(pluginRuntime, plugin, version, jar)
            ?: return null
        extractorRegistry.register(loaded.extractor)
        return loaded
    }

    /** Outcome of one startup plugin load pass (K7.1-B3). */
    data class PluginStartupReport(
        val loaded: List<LoadedPlugin>,
        val failures: List<String>
    )

    private val recordedPluginFailures = mutableListOf<String>()

    /**
     * Startup plugin-load failures recorded so far — a failed load is
     * NEVER swallowed silently: it lands here (and in the
     * [PluginStartupReport] of the pass that produced it).
     */
    val pluginLoadFailures: List<String>
        get() = synchronized(recordedPluginFailures) { recordedPluginFailures.toList() }

    /**
     * K7.1-B3 (audit MAJOR): the REAL app-flow caller for
     * [loadNewestPlugin] — invoked from `Main.kt` at app startup, so
     * [PluginLoader.loadNewestInto] actually runs in the shipped flow
     * (through K7 it had no live caller at all). The original loads
     * its plugins during app/provider init; a startup call here is
     * the honest desktop equivalent of that flow.
     *
     * Convention (desktop modelling, documented in
     * docs/EXTRACTOR-IMPL.md): every `*.jar` in the configured plugin
     * directory ([pluginDir], `SNAPTUBE_PLUGIN_DIR`) named
     * `<pluginName>--<version>.jar` (e.g.
     * `site_extractor--2.25.0.jar`) is loaded as that [PluginId] /
     * [PluginVersion] through the hot-swap gate, signed by a
     * certificate pinned in [pluginTrustedCertSha256]
     * (`SNAPTUBE_PLUGIN_TRUSTED_CERT_SHA256`). Successfully loaded
     * plugins are registered into the live registry by
     * [loadNewestPlugin]; every failure — unparseable file name,
     * unknown plugin, missing pinned signer, gate closed, or
     * verification failure — is recorded in [pluginLoadFailures] and
     * in the returned report. No directory configured ⇒ no-op.
     */
    fun loadStartupPlugins(): PluginStartupReport {
        val loaded = mutableListOf<LoadedPlugin>()
        val failures = mutableListOf<String>()
        fun fail(message: String) {
            failures += message
            synchronized(recordedPluginFailures) { recordedPluginFailures += message }
        }
        val dir = pluginDir ?: return PluginStartupReport(loaded, failures)
        if (!dir.isDirectory) {
            fail("plugin directory does not exist: ${dir.path}")
            return PluginStartupReport(loaded, failures)
        }
        val jars = dir.listFiles { f -> f.isFile && f.name.lowercase().endsWith(".jar") }
            ?.sortedBy { it.name } ?: emptyList()
        for (jar in jars) {
            val stem = jar.name.dropLast(4)
            val name = stem.substringBefore("--", "")
            val versionText = stem.substringAfter("--", "")
            val plugin = PluginId.fromName(name)
            val version = PluginVersion.parseOrNull(versionText)
            if (plugin == null || version == null) {
                fail(
                    "plugin jar ${jar.name}: file name is not " +
                        "<pluginName>--<version>.jar for a known plugin — skipped"
                )
                continue
            }
            if (pluginTrustedCertSha256.isEmpty()) {
                fail(
                    "plugin jar ${jar.name}: no pinned signer configured " +
                        "(SNAPTUBE_PLUGIN_TRUSTED_CERT_SHA256) — refused"
                )
                continue
            }
            val result = try {
                loadNewestPlugin(plugin, version, jar, pluginTrustedCertSha256)
            } catch (e: Exception) {
                fail("plugin jar ${jar.name}: load failed: ${e.message}")
                continue
            }
            if (result == null) {
                fail(
                    "plugin jar ${jar.name}: gate closed or verification " +
                        "failed for $name $versionText — not loaded"
                )
            } else {
                loaded += result
            }
        }
        return PluginStartupReport(loaded, failures)
    }

    private val preloadScope = kotlinx.coroutines.CoroutineScope(
        kotlinx.coroutines.SupervisorJob() + Dispatchers.IO
    )

    /**
     * K7-B5: the original's scheduler for the JS-cache warm-up —
     * `PluginProvider.init` schedules `preloadYouTubeJsCode()` ≈5 s
     * after init. The app calls this once at startup; the warm-up
     * itself stays failure-swallowing (it is a cache warm-up, not a
     * user request).
     */
    fun startPreloadScheduler() {
        preloadScope.launch {
            kotlinx.coroutines.delay(5_000)
            preloadYouTubeJsCache()
        }
    }

    /** Wave K5 (§1.1): the JS-cache warm-up body (see [startPreloadScheduler]). */
    suspend fun preloadYouTubeJsCache() {
        runCatching {
            extractorRegistry.extract(
                PageContext(url = "https://www.youtube.com/watch?v=$PRELOAD_VIDEO_ID")
            )
        }
    }

    suspend fun fetchSuggestions(query: String): List<String> = withContext(Dispatchers.IO) {
        val trimmed = query.trim()
        if (trimmed.isEmpty()) return@withContext emptyList()
        runCatching {
            val body = httpClient.get("https://suggestqueries.google.com/complete/search") {
                parameter("client", "firefox")
                parameter("ds", "yt")
                parameter("q", trimmed)
            }.bodyAsText()
            val arr = json.parseToJsonElement(body).jsonArray
            arr.getOrNull(1)?.jsonArray?.mapNotNull { it.jsonPrimitive.contentOrNull }?.take(10).orEmpty()
        }.getOrDefault(emptyList())
    }

    suspend fun search(
        query: String,
        filter: SearchFilter = SearchFilter.ALL,
        limit: Int = 20
    ): Result<List<MediaItem>> = withContext(Dispatchers.IO) {
        val trimmed = query.trim()
        if (trimmed.isEmpty()) return@withContext Result.success(emptyList())
        if (filter == SearchFilter.ALL) {
            // Native data-adapter search first; any failure or empty result falls back to yt-dlp below.
            val nativeItems = runCatching { youTubeDataAdapter.search(trimmed) }.getOrNull()
            if (!nativeItems.isNullOrEmpty()) {
                return@withContext Result.success(nativeItems.take(limit))
            }
        }
        val searchTerm = when (filter) {
            SearchFilter.MUSIC -> "$trimmed official audio song"
            SearchFilter.PLAYLISTS -> "$trimmed playlist mix"
            else -> trimmed
        }
        runFlatPlaylist("ytsearch$limit:$searchTerm")
    }

    suspend fun fetchYouTubeFeed(category: String, forceRefresh: Boolean = false): Result<List<MediaItem>> =
        withContext(Dispatchers.IO) {
            if (!forceRefresh) {
                feedCache[category]?.let { return@withContext Result.success(it) }
            }
            val queryOrUrl = when (category) {
                "Trending" -> "ytsearch16:trending music video 2026"
                "Shorts" -> "ytsearch16:youtube shorts trending viral clips 2026"
                "Music" -> "ytsearch16:new hit songs 2026 official music video"
                "Gaming" -> "ytsearch16:gaming highlights walkthrough 2026"
                "News" -> "ytsearch16:world news live today"
                "Tech" -> "ytsearch16:tech review programming 2026"
                "Bangla" -> "ytsearch16:bangla new song natok 2026"
                else -> "ytsearch16:popular music videos 2026"
            }
            val res = runFlatPlaylist(queryOrUrl)
            res.onSuccess { items ->
                if (items.isNotEmpty()) feedCache[category] = items
            }
            res
        }

    suspend fun fetchMusicShelves(forceRefresh: Boolean = false): Result<List<MusicShelf>> =
        withContext(Dispatchers.IO) {
            if (!forceRefresh) {
                musicShelfCache["default"]?.let { return@withContext Result.success(it) }
            }
            val queries = listOf(
                "Trending Music" to "ytsearch10:top trending songs 2026 official audio",
                "Bollywood & Indian Hits" to "ytsearch10:arijit singh bollywood romantic songs",
                "Bangla Favorites" to "ytsearch10:bangla hit songs acoustic",
                "Chill & Lo-Fi Beats" to "ytsearch10:lofi chill beats mix"
            )
            val shelves = mutableListOf<MusicShelf>()
            var lastError: Throwable? = null
            for ((title, q) in queries) {
                val res = runFlatPlaylist(q)
                res.onSuccess { list ->
                    if (list.isNotEmpty()) {
                        shelves.add(MusicShelf(title = title, items = list))
                    }
                }.onFailure { lastError = it }
            }
            val err = lastError
            if (shelves.isEmpty() && err != null) {
                Result.failure(err)
            } else {
                if (shelves.isNotEmpty()) musicShelfCache["default"] = shelves
                Result.success(shelves)
            }
        }

    suspend fun fetchChannelOrPlaylist(url: String, limit: Int = 20): Result<List<MediaItem>> =
        withContext(Dispatchers.IO) {
            val trimmed = url.trim().trimEnd('/')
            val normalizedTarget = if (
                (trimmed.contains("youtube.com/@") ||
                    trimmed.contains("youtube.com/channel/") ||
                    trimmed.contains("youtube.com/c/") ||
                    trimmed.contains("youtube.com/user/")) &&
                !trimmed.endsWith("/videos") &&
                !trimmed.endsWith("/shorts") &&
                !trimmed.endsWith("/streams") &&
                !trimmed.endsWith("/playlists") &&
                !trimmed.endsWith("/releases")
            ) {
                "$trimmed/videos"
            } else {
                url
            }
            runFlatPlaylist(normalizedTarget, extraArgs = listOf("--playlist-end", limit.toString()))
        }

    suspend fun extractInfo(url: String, cookiesPath: String = ""): Result<ExtractedMediaInfo> =
        withContext(Dispatchers.IO) {
            // §1.1 + K7-B6: the original's pre-extract availability
            // gate — checkAndWait(10 s) runs before extraction for
            // non-player sources (this service's source is never
            // "player"). The gate is ON by default, as in the original;
            // the documented host kill-switch is
            // SNAPTUBE_AVAILABILITY_GATE=false (or the constructor
            // parameter). An unavailable verdict fails the request with
            // the original's message shape instead of silently falling
            // back.
            val gate = availabilityChecker
            if (availabilityGateEnabled && !gate.checkAndWait()) {
                return@withContext Result.failure(
                    // K6-5: the original gate throws the pluginlib
                    // ExtractionException(ExtractError, String) —
                    // NOT_SUPPORTED with the "Code:<status>" message
                    // and NO integer error code (that type has no code
                    // field; the coded ExtractException is a different
                    // class). The previous port invented ERR_NETWORK
                    // (3) here. The desktop merged exception requires a
                    // code argument, so ERR_UNKNOWN (0, the original
                    // coded type's default) stands in for "no code".
                    ExtractionException(
                        ExtractError.NOT_SUPPORTED,
                        ExtractionException.ERR_UNKNOWN,
                        "Code:" + gate.lastHttpStatusCode +
                            " This website is not available in your country or region."
                    )
                )
            }
            // K8.5 (§3.4): the online-config site-replacement rules are
            // consulted at the extraction entry — a matched location is
            // rewritten BEFORE registry dispatch (the original applies
            // the persisted rules to the URLs it hands to extraction
            // via RewriteUrlUtils; key.enable_rewrite_locations is the
            // master switch, honoured inside rewriteLocation). No match
            // ⇒ the caller's URL is used unchanged. The rewritten URL
            // drives dispatch, the PageContext and the yt-dlp fallback
            // below; failure-store records key on the PageContext URL,
            // so clears below use it too.
            val effectiveUrl = onlineConfigClient.rewriteLocation(url) ?: url
            // Native extraction first whenever a registered extractor matches the
            // URL's host (K6: the original dispatches by host through its registry
            // with no YouTube-only pre-gate — YouTubeExtractor still matches first
            // for YouTube URLs, FacebookWebExtractor is now actually reachable);
            // any native failure falls through to the yt-dlp implementation below,
            // unchanged.
            if (extractorRegistry.find(effectiveUrl) != null) {
                runCatching {
                    extractorRegistry.extract(
                        PageContext(
                            url = effectiveUrl,
                            cookiesPath = cookiesPath,
                            // K7-B7 + K8.5: the PageContext switch set
                            // (§3.4) is supplied here, at the original's
                            // BaseVideoUrlExtractor.D() position, from
                            // the host's RemoteSwitches — including the
                            // Facebook background-web flag (§3.2), whose
                            // consumer reads EXTRA_BACKGROUND_WEB_ENABLED.
                            extras = mapOf(
                                FacebookWebExtractor.EXTRA_BACKGROUND_WEB_ENABLED to
                                    remoteSwitches.isExtractBackgroundWebEnabled.toString(),
                                YouTubeExtractor.EXTRA_UMP_TEST_ENABLED to
                                    remoteSwitches.isUmpTestEnabled.toString(),
                                YouTubeExtractor.EXTRA_PLAY_MUX_ENABLED to
                                    remoteSwitches.isPlayMuxEnabled.toString(),
                                YouTubeExtractor.EXTRA_REMOVE_UNPLAYABLE to
                                    remoteSwitches.isRemoveUnplayable.toString()
                            )
                        )
                    )
                }.getOrNull()?.let { nativeInfo ->
                    // K7.1-B5: a success on this extraction clears any
                    // pending web-extract failure record for the URL,
                    // so a stale record cannot surface at the picker
                    // after a later attempt succeeded.
                    WebExtractFailureStore.clearFor(effectiveUrl)
                    return@withContext Result.success(nativeInfo)
                }
            }
            val cmdPrefix = ToolchainLocator.findYtDlpCommand()
                ?: return@withContext Result.failure(
                    IllegalStateException("yt-dlp executable was not found. Install yt-dlp or uv to extract formats.")
                )
            val cmd = buildList {
                addAll(cmdPrefix)
                add("--dump-single-json")
                add("--no-warnings")
                add("--playlist-end")
                add("25")
                if (SiteCatalog.detectPlatform(effectiveUrl) == "YouTube") {
                    // Requesting android + default includes muxed progressive MP4 (e.g. format 18) for instant playback
                    // alongside full HD adaptive streams for downloading.
                    add("--extractor-args")
                    add("youtube:player_client=default,android")
                }
                if (cookiesPath.isNotBlank() && File(cookiesPath).isFile) {
                    add("--cookies")
                    add(cookiesPath)
                }
                add(effectiveUrl)
            }
            val res = runCatching {
                val output = executeCommand(cmd)
                parseExtractedInfo(output, effectiveUrl)
            }
            if (res.isFailure && isDirectStreamUrl(effectiveUrl)) {
                // K7.1-B5: fallback success also clears pending records.
                WebExtractFailureStore.clearFor(effectiveUrl)
                Result.success(buildDirectStreamFallbackInfo(effectiveUrl))
            } else {
                // K7.1-B5: a yt-dlp success clears pending records too.
                if (res.isSuccess) WebExtractFailureStore.clearFor(effectiveUrl)
                res
            }
        }

    /**
     * True only for YouTube single-video URLs that the native extractor can handle:
     * a youtube.com / youtu.be host plus a non-blank video id from `watch?v=`,
     * `/shorts/<id>`, `/live/<id>`, or a youtu.be short link. Playlist-only URLs
     * (`/playlist?list=...` with no video id), channel pages, and non-YouTube
     * URLs return false and keep going through yt-dlp. A `watch` URL that also
     * carries a `list=` parameter is still a single-video URL and returns true.
     */
    internal fun isNativeYouTubeVideoUrl(url: String): Boolean {
        val trimmed = url.trim()
        if (trimmed.isEmpty()) return false
        val withoutScheme = trimmed.substringAfter("://", trimmed)
        val host = withoutScheme.substringBefore('/').substringBefore('?').substringBefore('#')
            .substringBefore(':').lowercase()
        val isShortHost = host == "youtu.be"
        val isYouTubeHost = host == "youtube.com" || host.endsWith(".youtube.com")
        if (!isShortHost && !isYouTubeHost) return false

        val lower = trimmed.lowercase()
        if (isShortHost) {
            val shortId = lower.substringAfter("youtu.be/", "")
                .substringBefore('/').substringBefore('?').substringBefore('&').substringBefore('#')
            return shortId.isNotBlank()
        }
        if (lower.contains("/playlist")) return false
        val watchId = lower.substringAfter("watch?v=", "")
            .substringBefore('&').substringBefore('#')
        if (watchId.isNotBlank()) return true
        val shortsId = lower.substringAfter("/shorts/", "")
            .substringBefore('/').substringBefore('?').substringBefore('&').substringBefore('#')
        if (shortsId.isNotBlank()) return true
        val liveId = lower.substringAfter("/live/", "")
            .substringBefore('/').substringBefore('?').substringBefore('&').substringBefore('#')
        return liveId.isNotBlank()
    }

    internal fun isDirectStreamUrl(url: String): Boolean {
        val clean = url.substringBefore('?').substringBefore('#').lowercase()
        return clean.endsWith(".mp4") ||
            clean.endsWith(".webm") ||
            clean.endsWith(".m3u8") ||
            clean.endsWith(".mpd") ||
            clean.endsWith(".mp3") ||
            clean.endsWith(".m4a") ||
            clean.endsWith(".ogg") ||
            clean.endsWith(".aac") ||
            clean.endsWith(".mov")
    }

    internal fun buildDirectStreamFallbackInfo(url: String, titleHint: String = ""): ExtractedMediaInfo {
        val cleanPath = url.substringBefore('?').substringBefore('#')
        val rawName = cleanPath.substringAfterLast('/').substringBeforeLast('.')
        val title = titleHint.trim().ifBlank { rawName.ifBlank { "Web Media Stream" } }
        val lower = cleanPath.lowercase()
        val isAudio = lower.endsWith(".mp3") || lower.endsWith(".m4a") || lower.endsWith(".ogg") || lower.endsWith(".aac")
        val ext = cleanPath.substringAfterLast('.', if (isAudio) "mp3" else "mp4").lowercase().take(6)

        val directFormat = FormatOption(
            formatId = "direct_$ext",
            title = if (isAudio) "${ext.uppercase()} Audio" else "Original Stream (${ext.uppercase()})",
            subtitle = "Direct browser stream",
            group = if (isAudio) MediaKind.AUDIO else MediaKind.VIDEO,
            container = ext,
            isQuickOption = true,
            ytDlpSelector = "best"
        )
        val mp3Format = FormatOption(
            formatId = "quick_classic_mp3",
            title = "Classic MP3",
            subtitle = "MP3 192kbps with FFmpeg conversion",
            group = MediaKind.AUDIO,
            container = "mp3",
            abrKbps = 192,
            isClassicMp3 = true,
            isQuickOption = true,
            ytDlpSelector = "bestaudio/best"
        )

        return ExtractedMediaInfo(
            url = url,
            title = title,
            sourceSite = SiteCatalog.detectPlatform(url),
            quickMusicFormats = if (isAudio) listOf(directFormat, mp3Format) else listOf(mp3Format),
            quickVideoFormats = if (isAudio) emptyList() else listOf(directFormat),
            allFormats = listOf(directFormat, mp3Format),
            directPlayUrl = if (!isAudio) url else null,
            directAudioUrl = if (isAudio) url else null
        )
    }

    suspend fun fetchComments(url: String, cookiesPath: String = ""): Result<List<VideoComment>> =
        withContext(Dispatchers.IO) {
            val cmdPrefix = ToolchainLocator.findYtDlpCommand()
                ?: return@withContext Result.failure(IllegalStateException("yt-dlp not found"))
            val cmd = buildList {
                addAll(cmdPrefix)
                add("--dump-single-json")
                add("--skip-download")
                add("--write-comments")
                add("--extractor-args")
                add("youtube:max_comments=15,all,0,0")
                add("--no-warnings")
                if (cookiesPath.isNotBlank() && File(cookiesPath).isFile) {
                    add("--cookies")
                    add(cookiesPath)
                }
                add(url)
            }
            runCatching {
                val output = executeCommand(cmd)
                parseCommentsJson(output)
            }
        }

    suspend fun sniffPageMedia(url: String): Result<List<SniffedMediaLink>> =
        withContext(Dispatchers.IO) {
            if (SiteCatalog.isAdBlockedUrl(url)) {
                return@withContext Result.failure(IllegalStateException("Blocked ad/tracker domain"))
            }
            runCatching {
                val html = httpClient.get(url) {
                    header(
                        "User-Agent",
                        "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
                    )
                }.bodyAsText()
                SiteCatalog.extractMediaLinksFromHtml(url, html)
            }
        }

    suspend fun probeMediaFile(filePath: String): MediaProbeInfo? = withContext(Dispatchers.IO) {
        val file = File(filePath)
        if (!file.exists()) return@withContext null
        val ffprobe = ToolchainLocator.findFfmpegPath()
            ?.let { File(File(it).parentFile, "ffprobe").takeIf { fp -> fp.canExecute() }?.absolutePath }
            ?: "ffprobe"
        runCatching {
            val proc = ProcessBuilder(
                ffprobe,
                "-v", "quiet",
                "-print_format", "json",
                "-show_format",
                "-show_streams",
                file.absolutePath
            ).redirectErrorStream(true).start()
            val out = proc.inputStream.bufferedReader().readText()
            if (proc.waitFor() != 0 || out.isBlank()) return@runCatching null
            val root = json.parseToJsonElement(out).jsonObject
            val format = root["format"]?.jsonObject
            val streams = (root["streams"] as? JsonArray)?.mapNotNull { it as? JsonObject }.orEmpty()
            val vStream = streams.firstOrNull { it.str("codec_type") == "video" }
            val aStream = streams.firstOrNull { it.str("codec_type") == "audio" }
            val width = vStream?.int("width") ?: 0
            val height = vStream?.int("height") ?: 0
            MediaProbeInfo(
                filePath = file.absolutePath,
                container = format?.str("format_long_name") ?: file.extension.uppercase(),
                durationSec = format?.double("duration")?.toLong() ?: 0L,
                sizeBytes = file.length(),
                videoCodec = vStream?.str("codec_name") ?: "none",
                resolution = if (width > 0 && height > 0) "${width}x${height}" else "Audio only",
                audioCodec = aStream?.str("codec_name") ?: "none",
                sampleRate = aStream?.str("sample_rate")?.let { "${it} Hz" } ?: "—",
                bitrateKbps = (format?.str("bit_rate")?.toLongOrNull() ?: 0L).div(1000L).toInt()
            )
        }.getOrNull()
    }

    private fun runFlatPlaylist(
        target: String,
        extraArgs: List<String> = emptyList()
    ): Result<List<MediaItem>> {
        val cmdPrefix = ToolchainLocator.findYtDlpCommand()
            ?: return Result.failure(
                IllegalStateException("yt-dlp executable was not found.")
            )
        val cmd = buildList {
            addAll(cmdPrefix)
            add("--flat-playlist")
            add("--dump-single-json")
            add("--no-warnings")
            addAll(extraArgs)
            add(target)
        }
        return runCatching {
            val output = executeCommand(cmd)
            parseFlatPlaylist(output)
        }
    }

    private fun executeCommand(cmd: List<String>): String {
        val proc = ProcessBuilder(cmd)
            .redirectErrorStream(false)
            .start()
        val stdout = proc.inputStream.bufferedReader().readText()
        val stderr = proc.errorStream.bufferedReader().readText()
        val exit = proc.waitFor()
        if (exit != 0 || stdout.isBlank()) {
            val msg = stderr.lineSequence().lastOrNull { it.isNotBlank() } ?: "yt-dlp exited with code $exit"
            throw IllegalStateException(msg)
        }
        return stdout
    }

    internal fun parseFlatPlaylist(rawJson: String): List<MediaItem> {
        val root = json.parseToJsonElement(rawJson).jsonObject
        val result = mutableListOf<MediaItem>()

        fun collect(node: JsonObject) {
            val entries = node["entries"] as? JsonArray
            if (entries != null && entries.isNotEmpty()) {
                entries.forEach { elem ->
                    runCatching { collect(elem.jsonObject) }
                }
                return
            }
            val parsed = runCatching { parseMediaEntry(node) }.getOrNull() ?: return
            // Skip bare channel/tab pointers when flattening feed results
            val isBareChannelTab = parsed.url.contains("/channel/") && parsed.durationSec == 0L
            if (!isBareChannelTab) {
                result.add(parsed)
            }
        }

        collect(root)
        return result.distinctBy { it.url.ifBlank { it.id } }
    }

    internal fun parseCommentsJson(rawJson: String): List<VideoComment> {
        val root = json.parseToJsonElement(rawJson).jsonObject
        val arr = root["comments"] as? JsonArray ?: return emptyList()
        return arr.mapNotNull { el ->
            val obj = el as? JsonObject ?: return@mapNotNull null
            val text = obj.str("text")?.trim().orEmpty()
            if (text.isEmpty()) return@mapNotNull null
            val likes = obj.long("like_count") ?: 0L
            VideoComment(
                author = obj.str("author") ?: "User",
                text = text,
                likesText = if (likes > 0) "$likes likes" else "",
                timeText = obj.str("_time_text") ?: ""
            )
        }
    }

    internal fun parseMediaEntry(obj: JsonObject): MediaItem? {
        val id = obj.str("id") ?: return null
        val title = obj.str("title") ?: "Untitled"
        val rawUrl = obj.str("webpage_url") ?: obj.str("url") ?: "https://www.youtube.com/watch?v=$id"
        val fullUrl = if (rawUrl.startsWith("http")) rawUrl else "https://www.youtube.com/watch?v=$id"
        val thumbs = obj["thumbnails"] as? JsonArray
        val thumb = obj.str("thumbnail")
            ?: thumbs?.lastOrNull()?.jsonObject?.str("url")
            ?: if (fullUrl.contains("youtube.com") || fullUrl.contains("youtu.be")) {
                "https://i.ytimg.com/vi/$id/hqdefault.jpg"
            } else {
                ""
            }
        val channel = obj.str("channel") ?: obj.str("uploader") ?: ""
        val channelUrl = obj.str("channel_url") ?: obj.str("uploader_url") ?: ""
        val duration = obj.double("duration")?.toLong() ?: obj.long("duration") ?: 0L
        val views = obj.long("view_count") ?: 0L
        val liveStatus = obj.str("live_status")
        val isLive = obj.bool("is_live") == true || liveStatus == "is_live"
        val type = obj.str("_type")
        val isPlaylist = type == "playlist" || fullUrl.contains("list=")

        return MediaItem(
            id = id,
            title = title,
            url = fullUrl,
            thumbnailUrl = thumb,
            channelName = channel,
            channelUrl = channelUrl,
            durationSec = duration,
            viewCount = views,
            isLive = isLive,
            isPlaylist = isPlaylist,
            sourceSite = SiteCatalog.detectPlatform(fullUrl)
        )
    }

    internal fun parseExtractedInfo(rawJson: String, fallbackUrl: String): ExtractedMediaInfo {
        val root = json.parseToJsonElement(rawJson).jsonObject
        val type = root.str("_type")
        val entriesArr = root["entries"] as? JsonArray
        if (type == "playlist" && entriesArr != null && entriesArr.isNotEmpty()) {
            val playlistItems = entriesArr.mapNotNull { runCatching { parseMediaEntry(it.jsonObject) }.getOrNull() }
            val firstEntry = entriesArr.firstOrNull()?.jsonObject
            val thumb = root.str("thumbnail")
                ?: firstEntry?.str("thumbnail")
                ?: playlistItems.firstOrNull()?.thumbnailUrl.orEmpty()
            return ExtractedMediaInfo(
                url = root.str("webpage_url") ?: fallbackUrl,
                title = root.str("title") ?: "Playlist",
                channelName = root.str("uploader") ?: root.str("channel") ?: "",
                channelUrl = root.str("uploader_url") ?: "",
                thumbnailUrl = thumb,
                sourceSite = SiteCatalog.detectPlatform(fallbackUrl),
                isPlaylist = true,
                playlistEntries = playlistItems,
                quickMusicFormats = buildQuickMusicFormats(durationSec = 240L, bestAudioBytes = 0L),
                quickVideoFormats = buildQuickVideoFormats(durationSec = 240L, bestAudioBytes = 0L, formats = emptyList()),
                allFormats = buildFallbackFormats(durationSec = 240L)
            )
        }

        val pageUrl = root.str("webpage_url") ?: fallbackUrl
        val title = root.str("title") ?: "Untitled"
        val channel = root.str("channel") ?: root.str("uploader") ?: ""
        val channelUrl = root.str("channel_url") ?: root.str("uploader_url") ?: ""
        val thumbs = root["thumbnails"] as? JsonArray
        val thumb = root.str("thumbnail") ?: thumbs?.lastOrNull()?.jsonObject?.str("url") ?: ""
        val duration = root.double("duration")?.toLong() ?: root.long("duration") ?: 0L
        val views = root.long("view_count") ?: 0L
        val description = root.str("description") ?: ""

        val rawFormats = (root["formats"] as? JsonArray)?.mapNotNull { it as? JsonObject }.orEmpty()
        val parsedFormats = rawFormats.mapNotNull { f -> parseSingleFormat(f, duration) }

        val bestAudioBytes = parsedFormats
            .filter { it.group == MediaKind.AUDIO && it.estimatedBytes > 0 }
            .maxByOrNull { it.abrKbps }?.estimatedBytes ?: estimateBytes(duration, 160)

        val quickMusic = buildQuickMusicFormats(duration, bestAudioBytes)
        val quickVideo = buildQuickVideoFormats(duration, bestAudioBytes, parsedFormats)
        val allFormats = buildAllFormats(duration, bestAudioBytes, parsedFormats)

        val subtitles = parseSubtitles(root)
        val directPlayUrl = pickDirectPlayUrl(rawFormats) ?: root.str("url")
        val directAudioUrl = pickDirectAudioUrl(rawFormats)

        return ExtractedMediaInfo(
            url = pageUrl,
            title = title,
            channelName = channel,
            channelUrl = channelUrl,
            thumbnailUrl = thumb,
            durationSec = duration,
            viewCount = views,
            description = description,
            sourceSite = SiteCatalog.detectPlatform(pageUrl),
            quickMusicFormats = quickMusic,
            quickVideoFormats = quickVideo,
            allFormats = allFormats,
            subtitles = subtitles,
            directPlayUrl = directPlayUrl,
            directAudioUrl = directAudioUrl
        )
    }

    private fun parseSingleFormat(f: JsonObject, durationSec: Long): FormatOption? {
        val formatId = f.str("format_id") ?: return null
        val ext = f.str("ext") ?: "mp4"
        val vcodec = f.str("vcodec") ?: "none"
        val acodec = f.str("acodec") ?: "none"
        if (vcodec == "none" && acodec == "none") return null
        if (ext == "mhtml" || f.str("protocol") == "mhtml") return null

        val height = f.int("height") ?: 0
        val fps = f.double("fps")?.toInt() ?: f.int("fps") ?: 0
        val abr = f.double("abr")?.toInt() ?: 0
        val tbr = f.double("tbr")?.toInt() ?: 0
        val size = f.long("filesize") ?: f.long("filesize_approx") ?: estimateBytes(durationSec, tbr)
        val isAudioOnly = vcodec == "none" && acodec != "none"
        val lang = f.str("language") ?: ""

        val title = if (isAudioOnly) {
            "${ext.uppercase()} ${if (abr > 0) "${abr}kbps" else "Audio"}"
        } else {
            val res = if (height > 0) "${height}p" else (f.str("resolution") ?: "Video")
            val fpsSuffix = if (fps > 30) "${fps}fps" else ""
            "$res$fpsSuffix (${ext.uppercase()})"
        }

        val selector = if (!isAudioOnly && acodec == "none") {
            "$formatId+bestaudio[ext=m4a]/$formatId+bestaudio/$formatId"
        } else {
            formatId
        }

        return FormatOption(
            formatId = formatId,
            title = title,
            subtitle = buildString {
                append(ext.uppercase())
                if (!isAudioOnly && vcodec != "none") append(" • ${vcodec.substringBefore('.')}")
                if (acodec != "none") append(" • ${acodec.substringBefore('.')}")
                if (lang.isNotBlank()) append(" • $lang")
            },
            group = if (isAudioOnly) MediaKind.AUDIO else MediaKind.VIDEO,
            container = ext,
            resolution = if (height > 0) "${height}p" else "",
            height = height,
            fps = fps,
            vcodec = vcodec,
            acodec = acodec,
            abrKbps = abr,
            estimatedBytes = size,
            ytDlpSelector = selector,
            audioLanguage = lang
        )
    }

    private fun buildQuickMusicFormats(durationSec: Long, bestAudioBytes: Long): List<FormatOption> {
        val fastSize = if (bestAudioBytes > 0) bestAudioBytes else estimateBytes(durationSec, 128)
        val mp3Size = estimateBytes(durationSec, 192)
        return listOf(
            FormatOption(
                formatId = "quick_fast_audio",
                title = "Fast",
                subtitle = "M4A / Opus native audio",
                group = MediaKind.AUDIO,
                container = "m4a",
                abrKbps = 128,
                estimatedBytes = fastSize,
                isQuickOption = true,
                ytDlpSelector = "bestaudio[ext=m4a]/bestaudio"
            ),
            FormatOption(
                formatId = "quick_classic_mp3",
                title = "Classic MP3",
                subtitle = "MP3 192kbps with cover & ID3 tags",
                group = MediaKind.AUDIO,
                container = "mp3",
                abrKbps = 192,
                estimatedBytes = mp3Size,
                isClassicMp3 = true,
                isQuickOption = true,
                ytDlpSelector = "bestaudio/best"
            )
        )
    }

    private fun buildQuickVideoFormats(
        durationSec: Long,
        bestAudioBytes: Long,
        formats: List<FormatOption>
    ): List<FormatOption> {
        val size360 = formats.filter { it.group == MediaKind.VIDEO && it.height in 300..400 }
            .maxByOrNull { it.estimatedBytes }?.estimatedBytes?.let {
                if (it > 0) it else estimateBytes(durationSec, 500)
            } ?: estimateBytes(durationSec, 500)

        val size720 = formats.filter { it.group == MediaKind.VIDEO && it.height in 650..760 }
            .maxByOrNull { it.estimatedBytes }?.let {
                val base = if (it.acodec == "none") it.estimatedBytes + bestAudioBytes else it.estimatedBytes
                if (base > 0) base else estimateBytes(durationSec, 1300)
            } ?: estimateBytes(durationSec, 1300)

        return listOf(
            FormatOption(
                formatId = "quick_360p",
                title = "Fast (360p)",
                subtitle = "MP4 • Lightweight playback",
                group = MediaKind.VIDEO,
                container = "mp4",
                resolution = "360p",
                height = 360,
                estimatedBytes = size360,
                isQuickOption = true,
                ytDlpSelector = "bestvideo[height<=360][ext=mp4]+bestaudio[ext=m4a]/best[height<=360][ext=mp4]/best[height<=360]"
            ),
            FormatOption(
                formatId = "quick_720p",
                title = "High quality (720p)",
                subtitle = "MP4 • HD Video + Audio",
                group = MediaKind.VIDEO,
                container = "mp4",
                resolution = "720p",
                height = 720,
                estimatedBytes = size720,
                isQuickOption = true,
                ytDlpSelector = "bestvideo[height<=720][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=720]+bestaudio/best[height<=720]"
            )
        )
    }

    private fun buildAllFormats(
        durationSec: Long,
        bestAudioBytes: Long,
        parsed: List<FormatOption>
    ): List<FormatOption> {
        if (parsed.isEmpty()) return buildFallbackFormats(durationSec)

        val audioChoices = listOf(
            FormatOption(
                formatId = "all_mp3_128",
                title = "MP3 128K",
                subtitle = "MP3 • Standard music",
                group = MediaKind.AUDIO,
                container = "mp3",
                abrKbps = 128,
                estimatedBytes = estimateBytes(durationSec, 128),
                isClassicMp3 = true,
                ytDlpSelector = "bestaudio/best"
            ),
            FormatOption(
                formatId = "all_mp3_192",
                title = "MP3 192K",
                subtitle = "MP3 • Classic SnapTube quality",
                group = MediaKind.AUDIO,
                container = "mp3",
                abrKbps = 192,
                estimatedBytes = estimateBytes(durationSec, 192),
                isClassicMp3 = true,
                ytDlpSelector = "bestaudio/best"
            ),
            FormatOption(
                formatId = "all_mp3_320",
                title = "MP3 320K",
                subtitle = "MP3 • Studio high bitrate",
                group = MediaKind.AUDIO,
                container = "mp3",
                abrKbps = 320,
                estimatedBytes = estimateBytes(durationSec, 320),
                isClassicMp3 = true,
                ytDlpSelector = "bestaudio/best"
            )
        ) + parsed.filter { it.group == MediaKind.AUDIO }
            .sortedByDescending { it.abrKbps }
            .distinctBy { "${it.container}_${it.abrKbps}_${it.audioLanguage}" }
            .take(5)

        val videoChoices = parsed.filter { it.group == MediaKind.VIDEO && it.height > 0 }
            .map { v ->
                val adjustedBytes = if (v.acodec == "none" && v.estimatedBytes > 0) {
                    v.estimatedBytes + bestAudioBytes
                } else {
                    v.estimatedBytes
                }
                v.copy(estimatedBytes = adjustedBytes)
            }
            .sortedWith(compareByDescending<FormatOption> { it.height }.thenByDescending { it.fps }.thenBy { it.container != "mp4" })
            .distinctBy { "${it.height}_${it.fps}_${it.container}" }

        return audioChoices + videoChoices
    }

    private fun buildFallbackFormats(durationSec: Long): List<FormatOption> {
        return listOf(
            FormatOption("fb_mp3_192", "MP3 192K", "MP3 • FFmpeg transcode", MediaKind.AUDIO, "mp3", abrKbps = 192, estimatedBytes = estimateBytes(durationSec, 192), isClassicMp3 = true, ytDlpSelector = "bestaudio/best"),
            FormatOption("fb_m4a", "M4A Audio", "M4A • Native stream", MediaKind.AUDIO, "m4a", abrKbps = 128, estimatedBytes = estimateBytes(durationSec, 128), ytDlpSelector = "bestaudio[ext=m4a]/bestaudio"),
            FormatOption("fb_360", "360p MP4", "MP4 • Fast", MediaKind.VIDEO, "mp4", "360p", 360, estimatedBytes = estimateBytes(durationSec, 500), ytDlpSelector = "bestvideo[height<=360]+bestaudio/best[height<=360]"),
            FormatOption("fb_480", "480p MP4", "MP4 • Standard", MediaKind.VIDEO, "mp4", "480p", 480, estimatedBytes = estimateBytes(durationSec, 850), ytDlpSelector = "bestvideo[height<=480]+bestaudio/best[height<=480]"),
            FormatOption("fb_720", "720p HD MP4", "MP4 • High quality", MediaKind.VIDEO, "mp4", "720p", 720, estimatedBytes = estimateBytes(durationSec, 1400), ytDlpSelector = "bestvideo[height<=720]+bestaudio/best[height<=720]"),
            FormatOption("fb_1080", "1080p Full HD MP4", "MP4 • Full HD", MediaKind.VIDEO, "mp4", "1080p", 1080, estimatedBytes = estimateBytes(durationSec, 2800), ytDlpSelector = "bestvideo[height<=1080]+bestaudio/best[height<=1080]")
        )
    }

    private fun parseSubtitles(root: JsonObject): List<SubtitleOption> {
        val list = mutableListOf<SubtitleOption>()
        fun collect(obj: JsonObject?, auto: Boolean) {
            obj?.forEach { (langCode, value) ->
                val arr = value as? JsonArray
                val name = arr?.firstOrNull()?.jsonObject?.str("name") ?: langCode
                if (list.none { it.languageCode == langCode }) {
                    list.add(SubtitleOption(langCode, name, auto))
                }
            }
        }
        collect(root["subtitles"] as? JsonObject, auto = false)
        collect(root["automatic_captions"] as? JsonObject, auto = true)
        return list.take(25)
    }

    private fun pickDirectPlayUrl(rawFormats: List<JsonObject>): String? {
        val valid = rawFormats.filter { f ->
            val ext = f.str("ext") ?: ""
            val proto = f.str("protocol") ?: "https"
            !f.str("url").isNullOrBlank() && ext != "mhtml" && proto != "mhtml"
        }
        val progressive = valid.filter { f ->
            val vc = f.str("vcodec") ?: "none"
            val ac = f.str("acodec") ?: "none"
            val ext = f.str("ext") ?: ""
            vc != "none" && ac != "none" && (ext == "mp4" || ext == "webm")
        }
        val bestProgressive = progressive
            .sortedWith(
                compareByDescending<JsonObject> { (it.str("protocol") ?: "https") in setOf("https", "http") }
                    .thenByDescending { (it.str("ext") ?: "") == "mp4" }
                    .thenByDescending { (it.str("vcodec") ?: "").contains("avc", ignoreCase = true) }
                    .thenByDescending { (it.int("height") ?: 0).coerceAtMost(1080) }
            )
            .firstOrNull()
            ?.str("url")
        if (bestProgressive != null) return bestProgressive

        return valid
            .filter { (it.str("vcodec") ?: "none") != "none" }
            .sortedWith(
                compareByDescending<JsonObject> { (it.str("protocol") ?: "https") in setOf("https", "http") }
                    .thenByDescending { (it.str("ext") ?: "") == "mp4" }
                    .thenByDescending { (it.str("vcodec") ?: "").contains("avc", ignoreCase = true) }
                    .thenByDescending { (it.int("height") ?: 0).coerceAtMost(720) }
            )
            .firstOrNull()
            ?.str("url")
    }

    private fun pickDirectAudioUrl(rawFormats: List<JsonObject>): String? {
        return rawFormats
            .filter { f ->
                (f.str("vcodec") ?: "none") == "none" &&
                    (f.str("acodec") ?: "none") != "none" &&
                    !f.str("url").isNullOrBlank()
            }
            .sortedWith(
                compareByDescending<JsonObject> { (fProtocol(it)) in setOf("https", "http") }
                    .thenByDescending { it.str("ext") == "m4a" }
                    .thenByDescending { it.double("abr") ?: 0.0 }
            )
            .firstOrNull()
            ?.str("url")
    }

    private fun fProtocol(f: JsonObject): String = f.str("protocol") ?: "https"

    private fun estimateBytes(durationSec: Long, kbps: Int): Long {
        if (durationSec <= 0L || kbps <= 0) return 0L
        return (durationSec * kbps * 1000L) / 8L
    }

    private fun JsonObject.str(key: String): String? =
        this[key]?.let {
            runCatching { it.jsonPrimitive.contentOrNull }.getOrNull()
        }

    private fun JsonObject.int(key: String): Int? =
        this[key]?.let {
            runCatching { it.jsonPrimitive.intOrNull }.getOrNull()
        }

    private fun JsonObject.long(key: String): Long? =
        this[key]?.let {
            runCatching { it.jsonPrimitive.longOrNull }.getOrNull()
        }

    private fun JsonObject.double(key: String): Double? =
        this[key]?.let {
            runCatching { it.jsonPrimitive.doubleOrNull }.getOrNull()
        }

    private fun JsonObject.bool(key: String): Boolean? =
        this[key]?.let {
            runCatching { it.jsonPrimitive.booleanOrNull }.getOrNull()
        }
}
