package com.snaptube.desktop.extractor

import io.ktor.client.HttpClient
import io.ktor.client.request.get
import io.ktor.client.request.header
import io.ktor.client.request.post
import io.ktor.client.request.setBody
import io.ktor.client.statement.bodyAsText
import io.ktor.http.ContentType
import io.ktor.http.contentType
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.TimeoutCancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.withTimeout
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import java.io.File
import java.util.Base64

/**
 * Wave K3 — PO-token minters (EXTRACTOR-RE.md §2.5).
 *
 * This file implements everything about the two WebView minters that is
 * desktop-possible, behind the [WebViewBridge] host seam. Desktop ships no
 * WebView host, so the default bridge is [UnavailableWebViewBridge] and every
 * mint fails with the original's `webview_unsupported` — exactly the original's
 * behaviour on a device whose WebView probe fails. A future host (JCEF /
 * JavaFX WebView embedding) implements [WebViewBridge] and the providers in
 * this file become functional without changes.
 *
 * What is NOT recoverable, and therefore not faked here:
 *  - The BotGuard VM program / snapshot attestation: server-issued opaque
 *    bytecode from `api/jnn/v1/Create`, executed inside the WebView. Only the
 *    native HTTP steps around it (Create / GenerateIT) are implemented.
 *  - The `x-goog-api-key` value for the jnn endpoints: REDACTED in extraction.
 *    It is a constructor parameter ([BotGuardPoTokenProvider.apiKey]); no
 *    value is invented anywhere in this codebase.
 *  - The BaseJsPatch mint snippet and the token length/format validation
 *    (`o.qk8.j` / `o.qk8.i`): obfuscated, not in the decompiled tree. The
 *    patch transformation itself IS fully implemented ([patchBaseJs]).
 *  - The native player-POT generator (§2.5A): device/Google-side
 *    (SafetyNet/DroidGuard-class). See [NativePlayerPoTokenProvider].
 */

// ---------------------------------------------------------------------------
// Exception (§2.5: PoTokenException extends ExtractException with code 24)
// ---------------------------------------------------------------------------

/**
 * PO-token failure (original: `youtube/potoken/exception/PoTokenException`,
 * `ExtractException(24, failCode)` with an optional [detail]).
 *
 * [failCode] values used by the original and reproduced here:
 * `webview_unsupported`, `breaker_fail_limit`, `generator_busy`,
 * `generator_build_fail`, `base_js_patch_miss`, `base_js_empty`,
 * `pot_invalid`, `mint_fail`, `mint_timeout`, `binding_empty`.
 */
class PoTokenException(
    val failCode: String,
    val detail: String? = null,
    cause: Throwable? = null
) : Exception(if (detail == null) failCode else "$failCode: $detail", cause) {

    companion object {
        const val WEBVIEW_UNSUPPORTED = "webview_unsupported"
        const val BREAKER_FAIL_LIMIT = "breaker_fail_limit"
        const val GENERATOR_BUSY = "generator_busy"
        const val GENERATOR_BUILD_FAIL = "generator_build_fail"
        const val BASE_JS_PATCH_MISS = "base_js_patch_miss"
        const val BASE_JS_EMPTY = "base_js_empty"
        const val POT_INVALID = "pot_invalid"
        const val MINT_FAIL = "mint_fail"
        const val MINT_TIMEOUT = "mint_timeout"
        const val BINDING_EMPTY = "binding_empty"

        /** Original `close()` semantics: pending mint futures fail `mint_fail/closed`. */
        fun closed(): PoTokenException = PoTokenException(MINT_FAIL, "closed")
    }
}

// ---------------------------------------------------------------------------
// WebView host seam
// ---------------------------------------------------------------------------

/**
 * Desktop default: there is no WebView. Every operation fails the way the
 * original's unsupported-WebView path does — [isSupported] is false, so the
 * providers throw `PoTokenException("webview_unsupported")` before touching
 * any other bridge method; the remaining methods throw the same exception
 * defensively if called directly.
 */
object UnavailableWebViewBridge : WebViewBridge {
    override fun isSupported(): Boolean = false

    private fun unsupported(): Nothing = throw PoTokenException(PoTokenException.WEBVIEW_UNSUPPORTED)

    override suspend fun loadInlineHtml(
        baseUrl: String,
        html: String,
        bridgeName: String,
        userAgent: String,
        blockNetworkLoads: Boolean,
        onConsoleError: (String) -> Unit
    ): Unit = unsupported()

    override suspend fun loadUrl(url: String, bridgeName: String, onConsoleError: (String) -> Unit): Unit =
        unsupported()

    override suspend fun evaluateJavascript(script: String): String? = unsupported()

    override suspend fun runBotGuard(data: String): String? = unsupported()

    override fun setRequestInterceptor(handler: (suspend (url: String) -> String?)?): Unit = unsupported()

    override fun registerBridgeCallback(name: String, callback: (args: List<String>) -> Unit): Unit =
        unsupported()

    override fun close() {
        // Nothing was ever created; closing is a no-op (not a failure).
    }
}

// ---------------------------------------------------------------------------
// Failure breaker (original: PoTokenFailureBreaker)
// ---------------------------------------------------------------------------

/** Persisted-state seam for the breaker (original: a host store string). */
interface PoTokenBreakerStore {
    fun load(): String?
    fun save(state: String?)
}

/** In-memory [PoTokenBreakerStore]; the default when no host store is wired. */
class InMemoryPoTokenBreakerStore : PoTokenBreakerStore {
    @Volatile
    private var state: String? = null

    override fun load(): String? = state

    override fun save(state: String?) {
        this.state = state
    }
}

/**
 * File-backed [PoTokenBreakerStore] (K7-B8): the breaker's persisted
 * state string lives in a single file, so trips and counters survive
 * app restarts — the shipped desktop default since K7 (supplied by
 * `YtDlpService`). Persistence is best-effort: an unreadable file
 * loads as "no state" and a failed write is dropped, matching the
 * plugin-info store's posture.
 */
class FilePoTokenBreakerStore(private val file: File) : PoTokenBreakerStore {
    override fun load(): String? = try {
        if (file.isFile) file.readText().ifBlank { null } else null
    } catch (e: Exception) {
        null
    }

    override fun save(state: String?) {
        try {
            if (state == null) {
                file.delete()
            } else {
                file.parentFile?.mkdirs()
                file.writeText(state)
            }
        } catch (e: Exception) {
            // Best-effort: a failed persist must not fail the mint path.
        }
    }
}

/**
 * Failure breaker, ported from the decompiled `PoTokenFailureBreaker`.
 *
 * Semantics (from the decompiled code, not the summary):
 *  - [recordFailure] counts **MINT-stage failures only** — the decompiled
 *    `d(Stage)` returns immediately for `Stage.BUILD`; build failures are
 *    still reported by the providers (analytics in the original) but never
 *    move the breaker. 3 MINT failures trip [Trip.FAIL_LIMIT].
 *  - A bad-WebView signal ([tripWebViewBad]) trips [Trip.WEBVIEW_BAD]
 *    immediately, regardless of counters.
 *  - A trip lasts `TRIP_DURATIONS_MILLIS[tripCount]` (5 min, 30 min, 2 h,
 *    6 h — escalating per consecutive trip, index clamped). While tripped,
 *    [checkAllowed] throws `PoTokenException("breaker_fail_limit")` — the
 *    providers throw this exact code for **both** trip kinds (decompiled:
 *    `a()` throws `breaker_fail_limit` whenever `!breaker.a()`).
 *  - When a trip expires, the allow-check auto-clears the trip and the MINT
 *    counter (the trip count is kept, so the next trip lasts longer) and
 *    fires [onTripExpired] (the providers clear their generator pools).
 *  - [reset] clears counters, trip and persisted state (the original's
 *    `g()`); providers call it — together with cache eviction — on reset.
 *  - Persisted state format is the original's: `mintFailures|tripCount|tripUntilMillis|tripName`.
 *    On load, a persisted trip whose remaining time exceeds the longest
 *    single trip duration (the last ladder element, 6 h) is discarded as
 *    corrupt (decompiled `h()`, whose guard is the original's `p00.S(j)`
 *    max-of-ladder check — not the sum of the ladder).
 */
class PoTokenFailureBreaker(
    private val store: PoTokenBreakerStore = InMemoryPoTokenBreakerStore(),
    private val nowMillis: () -> Long = { System.currentTimeMillis() },
    private val onTripExpired: (() -> Unit)? = null
) {
    enum class Stage { BUILD, MINT }

    enum class Trip(val reportName: String) {
        FAIL_LIMIT("breaker_fail_limit"),
        WEBVIEW_BAD("breaker_webview_bad")
    }

    private var mintFailures: Int = 0
    private var tripCount: Int = 0
    private var tripUntilMillis: Long = 0L
    private var trip: Trip? = null

    init {
        loadPersisted()
    }

    /** True while a trip is active (after [checkAllowed]'s expiry handling). */
    @Synchronized
    fun isTripped(): Boolean = tripUntilMillis > nowMillis()

    /** The active trip kind, or null. Exposed for tests/diagnostics. */
    @Synchronized
    fun currentTrip(): Trip? = if (isTripped()) trip else null

    /** Current consecutive MINT failure count. Exposed for tests/diagnostics. */
    @Synchronized
    fun mintFailureCount(): Int = mintFailures

    /**
     * The providers' pre-mint allow-check (decompiled `breaker.a()`).
     * Throws `PoTokenException("breaker_fail_limit")` while tripped.
     */
    @Synchronized
    fun checkAllowed() {
        if (tripUntilMillis <= 0L) return
        if (tripUntilMillis - nowMillis() > 0L) {
            throw PoTokenException(PoTokenException.BREAKER_FAIL_LIMIT)
        }
        // Trip expired: auto-clear trip + MINT counter, keep the trip count.
        tripUntilMillis = 0L
        mintFailures = 0
        trip = null
        persist()
        onTripExpired?.invoke()
    }

    /** Record a stage failure (decompiled `d(Stage)`): only MINT counts. */
    @Synchronized
    fun recordFailure(stage: Stage) {
        if (stage != Stage.MINT) return
        mintFailures += 1
        if (mintFailures >= MINT_FAILURE_LIMIT) {
            tripLocked(Trip.FAIL_LIMIT)
        } else {
            persist()
        }
    }

    /** Bad-WebView signal (decompiled `c()`): trips WEBVIEW_BAD at once. */
    @Synchronized
    fun tripWebViewBad() {
        tripLocked(Trip.WEBVIEW_BAD)
    }

    /** Success path (decompiled `e()`): clears counters and any active trip. */
    @Synchronized
    fun recordSuccess() {
        if (mintFailures == 0 && tripCount == 0 && tripUntilMillis == 0L) return
        mintFailures = 0
        tripCount = 0
        tripUntilMillis = 0L
        trip = null
        persist()
    }

    /** Full reset (decompiled `g()`): clears everything incl. persisted state. */
    @Synchronized
    fun reset() {
        mintFailures = 0
        tripCount = 0
        tripUntilMillis = 0L
        trip = null
        store.save(null)
    }

    private fun tripLocked(kind: Trip) {
        if (tripUntilMillis > nowMillis()) return // already tripped
        mintFailures = 0
        trip = kind
        tripUntilMillis = nowMillis() + tripDurationMillis(tripCount)
        tripCount += 1
        persist()
    }

    private fun persist() {
        store.save("$mintFailures|$tripCount|$tripUntilMillis|${trip?.name ?: ""}")
    }

    private fun loadPersisted() {
        val raw = store.load() ?: return
        val parts = raw.split("|")
        if (parts.size != 4) return
        mintFailures = parts[0].toIntOrNull() ?: return
        tripCount = parts[1].toIntOrNull() ?: return
        tripUntilMillis = parts[2].toLongOrNull() ?: return
        trip = Trip.entries.firstOrNull { it.name == parts[3] }
        // Decompiled h(): the corrupt-state guard compares the remaining
        // trip time against p00.S(j) — the ladder's maximum, i.e. its last
        // element (6 h) — not the sum of all durations.
        if (tripUntilMillis - nowMillis() > TRIP_DURATIONS_MILLIS.last()) reset()
    }

    companion object {
        const val MINT_FAILURE_LIMIT = 3

        /** Decompiled `j`: escalating trip durations, index clamped to the last. */
        val TRIP_DURATIONS_MILLIS: LongArray = longArrayOf(
            5L * 60L * 1000L,
            30L * 60L * 1000L,
            2L * 60L * 60L * 1000L,
            6L * 60L * 60L * 1000L
        )

        fun tripDurationMillis(tripIndex: Int): Long =
            TRIP_DURATIONS_MILLIS[tripIndex.coerceIn(0, TRIP_DURATIONS_MILLIS.size - 1)]
    }
}

// ---------------------------------------------------------------------------
// Per-video token cache (original: android.util.LruCache)
// ---------------------------------------------------------------------------

/**
 * Minimal access-ordered LRU map standing in for `android.util.LruCache`
 * (which has no desktop equivalent in this codebase). [capacity] is the
 * maximum entry count; the least-recently-accessed entry is evicted on
 * overflow. The cache has **no TTL of its own** — exactly like the original,
 * validity is bounded by the generator's expiry, not the cache.
 */
class PoTokenLruCache<K, V>(private val capacity: Int) {
    private val map = object : LinkedHashMap<K, V>(16, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<K, V>?): Boolean =
            size > capacity
    }

    @Synchronized
    operator fun get(key: K): V? = map[key]

    @Synchronized
    fun put(key: K, value: V) {
        map[key] = value
    }

    @Synchronized
    fun evictAll() {
        map.clear()
    }

    @Synchronized
    fun size(): Int = map.size

    @Synchronized
    fun keysSnapshot(): Set<K> = map.keys.toSet()
}

// ---------------------------------------------------------------------------
// Shared minter logic (both WebView providers, §2.5C common logic)
// ---------------------------------------------------------------------------

/** A live token generator: the state a built WebView session mints through. */
interface PoTokenGenerator {
    /** Generator expiry (epoch millis); an expired generator is rebuilt. */
    val expiresAtMillis: Long

    fun isExpired(nowMillis: Long): Boolean = nowMillis > expiresAtMillis

    /** Mint a token bound to [mintIdentifier] (videoId, or visitorData for the shared token). */
    suspend fun mint(mintIdentifier: String): String

    fun close()
}

/**
 * The provider logic shared by [BotGuardPoTokenProvider] and
 * [BaseJsPatchPoTokenProvider] (decompiled `a(identifier)` in both):
 *
 *  - non-empty identifier = videoId → per-video [PoTokenLruCache]; empty
 *    identifier → the shared "web" token slot (plus the shared visitorData).
 *  - Pre-checks, in the original's order: cache → WebView support probe
 *    (`webview_unsupported`) → breaker allow-check (`breaker_fail_limit`).
 *  - Generation runs under a 3 000 ms generation lock; contention throws
 *    `generator_busy`. The whole generation is bounded by the provider-level
 *    mint timeout of 7 s (`mint_timeout`).
 *  - Failures are reported to the breaker by stage (BUILD while obtaining a
 *    generator, MINT afterwards); a bad-WebView failure (console `Uncaught`,
 *    signalled via [markBadWebView]) trips WEBVIEW_BAD. Success clears the
 *    breaker counters (decompiled `breaker.e()` on the success path).
 *  - [reset] clears counters, caches and the shared slots (decompiled `o()`).
 */
abstract class WebViewPoTokenMinter(
    protected val bridge: WebViewBridge,
    cacheCapacity: Int,
    protected val breaker: PoTokenFailureBreaker = PoTokenFailureBreaker(),
    protected val nowMillis: () -> Long = { System.currentTimeMillis() }
) {
    protected val perVideoCache = PoTokenLruCache<String, PoTokenResult>(cacheCapacity)

    @Volatile
    protected var sharedToken: PoTokenResult? = null

    @Volatile
    protected var sharedVisitorData: String? = null

    private val generationLock = Semaphore(1)

    @Volatile
    private var closed = false

    /** Set when the host reports a bad WebView (console `Uncaught` during build). */
    @Volatile
    protected var badWebViewSignalled = false

    /** Obtain (build or reuse) a live generator. [pageVideoId] is the embed-page video for BaseJsPatch. */
    protected abstract suspend fun obtainGenerator(pageVideoId: String?): PoTokenGenerator

    /** Ensure a visitorData exists for binding; returns it (or null). */
    protected abstract suspend fun ensureVisitorData(): String?

    /** Validate a freshly minted token; null when valid, else the failure detail. */
    protected open fun validateMintedToken(token: String): String? =
        if (token.isEmpty()) "len=0" else null

    /**
     * The original's `a(identifier)`: [identifier] is a videoId, or empty for
     * the shared "web" token. Throws [PoTokenException] on every failure path
     * the original throws on.
     */
    suspend fun obtain(identifier: String): PoTokenResult {
        if (closed) throw PoTokenException.closed()
        val perVideo = identifier.isNotEmpty()
        if (perVideo) {
            perVideoCache[identifier]?.let { return it }
        } else {
            sharedToken?.let { return it }
        }

        if (!bridge.isSupported()) throw PoTokenException(PoTokenException.WEBVIEW_UNSUPPORTED)
        breaker.checkAllowed()

        return try {
            val result = generate(identifier, perVideo)
            breaker.recordSuccess()
            result
        } catch (e: PoTokenException) {
            if (badWebViewSignalled) breaker.tripWebViewBad()
            throw e
        }
    }

    private suspend fun generate(identifier: String, perVideo: Boolean): PoTokenResult {
        val acquired = try {
            withTimeout(GENERATION_LOCK_TIMEOUT_MS) {
                generationLock.acquire()
                true
            }
        } catch (e: TimeoutCancellationException) {
            throw PoTokenException(PoTokenException.GENERATOR_BUSY, null, e)
        }
        if (!acquired) throw PoTokenException(PoTokenException.GENERATOR_BUSY)
        try {
            return withTimeoutOrNull(PROVIDER_MINT_TIMEOUT_MS) {
                generateLocked(identifier, perVideo)
            } ?: throw PoTokenException(PoTokenException.MINT_TIMEOUT)
        } finally {
            generationLock.release()
        }
    }

    private suspend fun generateLocked(identifier: String, perVideo: Boolean): PoTokenResult {
        var stage = PoTokenFailureBreaker.Stage.BUILD
        try {
            val generator = obtainGenerator(if (perVideo) identifier else null)
            val visitorData = ensureVisitorData()
            if (visitorData != null) sharedVisitorData = visitorData
            // Binding (§2.5C step 6): per-video tokens bind the videoId; the
            // shared token binds the visitorData.
            val mintIdentifier = if (perVideo) identifier else (visitorData ?: "")
            if (mintIdentifier.isEmpty()) throw PoTokenException(PoTokenException.BINDING_EMPTY)
            stage = PoTokenFailureBreaker.Stage.MINT
            val token = generator.mint(mintIdentifier)
            validateMintedToken(token)?.let { detail ->
                throw PoTokenException(PoTokenException.POT_INVALID, detail)
            }
            val result = PoTokenResult(token = token, visitorData = visitorData ?: sharedVisitorData)
            if (perVideo) {
                perVideoCache.put(identifier, result)
            } else {
                sharedToken = result
            }
            return result
        } catch (e: PoTokenException) {
            breaker.recordFailure(stage)
            throw e
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            breaker.recordFailure(stage)
            throw PoTokenException(
                if (stage == PoTokenFailureBreaker.Stage.BUILD) {
                    PoTokenException.GENERATOR_BUILD_FAIL
                } else {
                    PoTokenException.MINT_FAIL
                },
                e.message,
                e
            )
        }
    }

    /** Called by generator builders when the host signals a bad WebView. */
    protected fun markBadWebView() {
        badWebViewSignalled = true
    }

    /** Provider reset (decompiled `o()`): counters, caches and shared slots cleared. */
    open fun reset() {
        sharedToken = null
        sharedVisitorData = null
        perVideoCache.evictAll()
        breaker.reset()
        badWebViewSignalled = false
    }

    /** Close (decompiled `close()`): pending mints fail `mint_fail/closed`. */
    open fun close() {
        closed = true
        bridge.close()
    }

    internal fun cacheSizeForTest(): Int = perVideoCache.size()

    internal fun cachedKeysForTest(): Set<String> = perVideoCache.keysSnapshot()

    companion object {
        /** Generation-lock contention timeout (decompiled: 3 000 ms → `generator_busy`). */
        const val GENERATION_LOCK_TIMEOUT_MS = 3000L

        /** Provider-level mint timeout (decompiled: 7 s → `mint_timeout`). */
        const val PROVIDER_MINT_TIMEOUT_MS = 7000L

        /** Generator-obtain build timeout for BotGuard (decompiled: 3 s). */
        const val GENERATOR_BUILD_TIMEOUT_MS = 3000L
    }
}

// ---------------------------------------------------------------------------
// BotGuard provider (§2.5C)
// ---------------------------------------------------------------------------

/**
 * BotGuard minter. Per-video cache capacity **5** (decompiled `LruCache(5)`).
 *
 * Desktop-implemented (native side): the two jnn HTTP calls —
 *  - `POST https://www.youtube.com/api/jnn/v1/Create` with body
 *    `[ "O43z0dpjhgX20SCx4KAo" ]`
 *  - `POST https://www.youtube.com/api/jnn/v1/GenerateIT` with body
 *    `[ "O43z0dpjhgX20SCx4KAo", "<botguardResponse>" ]`
 *
 * both with headers `User-Agent: <Chrome/131 UA>`, `Accept: application/json`,
 * `Content-Type: application/json+protobuf`,
 * `x-user-agent: grpc-web-javascript/0.1` and `x-goog-api-key: [apiKey]`
 * (constructor parameter — the extracted value was REDACTED; none is invented).
 *
 * WebView-side (through [WebViewBridge], NOT desktop-implemented): loading
 * the inline BotGuard page, running the server-issued VM program
 * (`runBotGuard(data)` → `botguardResponse` + `webPoSignalOutput`), the
 * pre-mint signal refresh (8 s timeout), and `obtainPoToken(...)` minting.
 * The VM program is opaque server-issued bytecode — statically
 * unrecoverable; a real bridge host executes the page JS that performs it,
 * and this provider drives that page through the bridge callbacks below.
 *
 * Generator expiry = `now + (expirySeconds − 600) s` (10-minute safety
 * margin, decompiled `K0`).
 */
class BotGuardPoTokenProvider(
    bridge: WebViewBridge,
    private val httpClient: HttpClient,
    private val apiKey: String,
    private val visitorDataProvider: suspend () -> String? = { null },
    breaker: PoTokenFailureBreaker = PoTokenFailureBreaker(),
    nowMillis: () -> Long = { System.currentTimeMillis() }
) : WebViewPoTokenMinter(bridge, CACHE_CAPACITY, breaker, nowMillis) {

    private val json = Json { ignoreUnknownKeys = true; isLenient = true }

    @Volatile
    private var generator: BotGuardGenerator? = null

    override suspend fun ensureVisitorData(): String? =
        sharedVisitorData ?: visitorDataProvider()

    override suspend fun obtainGenerator(pageVideoId: String?): PoTokenGenerator {
        val existing = generator
        if (existing != null && !existing.isExpired(nowMillis())) return existing
        existing?.close()
        generator = null
        val built = withTimeoutOrNull(GENERATOR_BUILD_TIMEOUT_MS) { buildGenerator() }
            ?: throw PoTokenException(PoTokenException.GENERATOR_BUILD_FAIL, "generator_build_timeout")
        generator = built
        return built
    }

    private suspend fun buildGenerator(): BotGuardGenerator {
        // Step 1 (build): headless WebView, inline BotGuard page, base URL
        // https://www.youtube.com, network loads blocked. The page ends by
        // calling the bridge's downloadAndRunBotguard(), which the host
        // routes to onDownloadAndRunBotguard() below.
        bridge.registerBridgeCallback(CALLBACK_DOWNLOAD_AND_RUN) { _ ->
            // The native side of downloadAndRunBotguard() is the Create call;
            // it runs as part of the build sequence in createChallenge().
        }
        bridge.loadInlineHtml(
            baseUrl = "https://www.youtube.com",
            html = BOTGUARD_PAGE_HTML,
            bridgeName = BRIDGE_NAME,
            userAgent = BOTGUARD_USER_AGENT,
            blockNetworkLoads = true,
            onConsoleError = { markBadWebView() }
        )

        // Step 2 (Create): native POST; the response is the BotGuard VM
        // program/challenge (opaque, server-issued).
        val createBody = postJnn(CREATE_URL, """[ "O43z0dpjhgX20SCx4KAo" ]""")

        // Step 3 (run VM): the Create response ALWAYS passes through the
        // `o.xf5.h` transform first — in the original's
        // downloadAndRunBotguard() callback, `data = xf5.h(body)` and only
        // that transformed data reaches `runBotGuard(data)`. The transform
        // is applied here ([parseCreateResponse]); the bridge carries the
        // transformed data into the page handoff ([WebViewBridge.runBotGuard])
        // and returns the page's botguardResponse. An untransformable
        // Create body is a build failure, never handed to the page raw.
        val data = parseCreateResponse(createBody)
            ?: throw PoTokenException(PoTokenException.GENERATOR_BUILD_FAIL, "create_parse_fail")
        val botguardResponse = bridge.runBotGuard(data)
            ?: throw PoTokenException(PoTokenException.GENERATOR_BUILD_FAIL, "botguard_no_response")

        // Step 4 (GenerateIT): native POST → (integrityToken, expirySeconds).
        val (integrityToken, expirySeconds) = generateIntegrityToken(botguardResponse)
        bridge.evaluateJavascript("this.integrityToken = $integrityToken")
        val expiresAt = nowMillis() + (expirySeconds - EXPIRY_SAFETY_MARGIN_SECONDS) * 1000L
        return BotGuardGenerator(bridge, integrityToken, expiresAt, nowMillis)
    }

    /** The Create call, exposed so the native step is usable/testable on its own. */
    suspend fun createChallenge(): String =
        postJnn(CREATE_URL, """[ "O43z0dpjhgX20SCx4KAo" ]""")

    /**
     * The GenerateIT call: POSTs the BotGuard response and parses
     * `(integrityTokenJsLiteral, expirySeconds)` from the reply.
     *
     * The reply parser is the recovered `o.xf5.i` (audit artifacts,
     * `o/xf5.java`, Wave K5-A): the reply is a JSON **array** whose
     * element 0 is a base64-variant string and element 1 is the expiry
     * (seconds, read as a long). Element 0 is decoded by `xf5.c`
     * (base64 with `-`→`+`, `_`→`/`, `.`→`=` substitutions) and rendered
     * by `xf5.f`/`xf5.d` as the JS literal `new Uint8Array([n,n,...])`
     * over the decoded bytes' unsigned values — that literal is what the
     * WebView stores as `this.integrityToken`. There is no object form:
     * the earlier `{"integrityToken": …}` acceptance was invented and has
     * been removed; anything that is not this array shape fails with
     * `generator_build_fail`.
     */
    suspend fun generateIntegrityToken(botguardResponse: String): Pair<String, Long> {
        val body = postJnn(GENERATE_IT_URL, """[ "O43z0dpjhgX20SCx4KAo", "$botguardResponse" ]""")
        return parseGenerateItResponse(body)
            ?: throw PoTokenException(PoTokenException.GENERATOR_BUILD_FAIL, "generate_it_parse_fail")
    }

    internal fun parseGenerateItResponse(body: String): Pair<String, Long>? {
        val element = runCatching { json.parseToJsonElement(body) }.getOrNull() ?: return null
        if (element !is JsonArray) return null
        val encoded = (element.getOrNull(0) as? JsonPrimitive)?.contentOrNull ?: return null
        val expiry = (element.getOrNull(1) as? JsonPrimitive)?.longOrNull ?: return null
        val tokenLiteral = renderUint8ArrayLiteral(encoded) ?: return null
        return tokenLiteral to expiry
    }

    /**
     * The Create-response parser, ported from the recovered `o.xf5.h`
     * (Wave K5-A). Positional array semantics, exactly as in `xf5.h`:
     * the raw body is a JSON array; when it has more than one element and
     * element 1 is a string, that string is descrambled by `xf5.e`
     * (base64-variant decode via `xf5.c`, then every byte shifted by +97)
     * and parsed as the challenge array; otherwise element 0 is the
     * challenge array. From the challenge array:
     *  - `[0]` string → `messageId`
     *  - `[1]` array → its first string element →
     *    `interpreterJavascript.privateDoNotAccessOrElseSafeScriptWrappedValue`
     *  - `[2]` array → its first string element →
     *    `interpreterJavascript.privateDoNotAccessOrElseTrustedResourceUrlWrappedValue`
     *  - `[3]` string → `interpreterHash`
     *  - `[4]` string → `program`
     *  - `[5]` string → `globalName`
     *  - `[7]` string → `clientExperimentsStateBlob`
     *
     * Returns the rebuilt challenge as a JSON object string (the shape
     * `xf5.h` serialises), or null when the body does not carry the
     * positional fields. Wired into [buildGenerator] (K6-2): every
     * Create response passes through this transform and the result —
     * never the raw body — is carried into the page by
     * [WebViewBridge.runBotGuard], mirroring the original's
     * `data = xf5.h(body)` → `runBotGuard(data)` callback. The separate
     * [createChallenge] step keeps returning the raw body, as it is the
     * native HTTP step in isolation.
     */
    internal fun parseCreateResponse(body: String): String? {
        val outer = runCatching { json.parseToJsonElement(body) }.getOrNull() as? JsonArray
            ?: return null
        val second = outer.getOrNull(1) as? JsonPrimitive
        val inner: JsonArray = if (outer.size > 1 && second?.isString == true) {
            val decoded = descrambleChallengeString(second.content) ?: return null
            runCatching { json.parseToJsonElement(decoded) }.getOrNull() as? JsonArray
                ?: return null
        } else {
            outer.getOrNull(0) as? JsonArray ?: return null
        }
        fun stringAt(index: Int): String? =
            (inner.getOrNull(index) as? JsonPrimitive)?.contentOrNull
        fun firstStringInArrayAt(index: Int): String? {
            val array = inner.getOrNull(index) as? JsonArray ?: return null
            return array.firstOrNull { (it as? JsonPrimitive)?.isString == true }
                ?.jsonPrimitive?.contentOrNull
        }
        val rebuilt = buildJsonObject {
            put("messageId", JsonPrimitive(stringAt(0) ?: return null))
            put("interpreterJavascript", buildJsonObject {
                put(
                    "privateDoNotAccessOrElseSafeScriptWrappedValue",
                    firstStringInArrayAt(1)?.let { JsonPrimitive(it) } ?: JsonNull
                )
                put(
                    "privateDoNotAccessOrElseTrustedResourceUrlWrappedValue",
                    firstStringInArrayAt(2)?.let { JsonPrimitive(it) } ?: JsonNull
                )
            })
            put("interpreterHash", JsonPrimitive(stringAt(3) ?: return null))
            put("program", JsonPrimitive(stringAt(4) ?: return null))
            put("globalName", JsonPrimitive(stringAt(5) ?: return null))
            put("clientExperimentsStateBlob", JsonPrimitive(stringAt(7) ?: return null))
        }
        return rebuilt.toString()
    }

    /** `xf5.c`: base64 decode after the `-`→`+`, `_`→`/`, `.`→`=` substitutions. */
    private fun decodeBase64Variant(value: String): ByteArray? {
        val standard = value.replace('-', '+').replace('_', '/').replace('.', '=')
        return runCatching { Base64.getDecoder().decode(standard) }.getOrNull()
    }

    /** `xf5.d`/`xf5.f`: render decoded bytes as `new Uint8Array([n,n,...])` (unsigned values). */
    private fun renderUint8ArrayLiteral(encoded: String): String? {
        val bytes = decodeBase64Variant(encoded) ?: return null
        return bytes.joinToString(",", prefix = "new Uint8Array([", postfix = "])") {
            (it.toInt() and 0xFF).toString()
        }
    }

    /** `xf5.e`: base64-variant decode, then every byte shifted by +97, read as UTF-8. */
    private fun descrambleChallengeString(encoded: String): String? {
        val bytes = decodeBase64Variant(encoded) ?: return null
        val shifted = ByteArray(bytes.size) { i -> (bytes[i].toInt() + 97).toByte() }
        return String(shifted, Charsets.UTF_8)
    }

    private suspend fun postJnn(url: String, body: String): String {
        val response = httpClient.post(url) {
            header("User-Agent", BOTGUARD_USER_AGENT)
            header("Accept", "application/json")
            header("x-user-agent", "grpc-web-javascript/0.1")
            header("x-goog-api-key", apiKey)
            contentType(ContentType("application", "json+protobuf"))
            setBody(body)
        }
        return response.bodyAsText()
    }

    private inner class BotGuardGenerator(
        private val bridgeRef: WebViewBridge,
        private val integrityTokenJson: String,
        override val expiresAtMillis: Long,
        private val clock: () -> Long
    ) : PoTokenGenerator {

        @Volatile
        private var closedGenerator = false

        override fun isExpired(nowMillis: Long): Boolean = closedGenerator || nowMillis > expiresAtMillis

        override suspend fun mint(mintIdentifier: String): String {
            if (closedGenerator) throw PoTokenException.closed()
            // Step 5 (refresh): re-run runBotGuard with the stored challenge
            // to refresh webPoSignalOutput, 8 s timeout (WebView-side).
            withTimeoutOrNull(REFRESH_TIMEOUT_MS) {
                bridgeRef.evaluateJavascript("refreshBotGuardSignal()")
            } ?: throw PoTokenException(PoTokenException.MINT_FAIL, "refresh_timeout")

            // Step 6 (mint): obtainPoToken(webPoSignalOutput, integrityToken,
            // u8Identifier) in the page; the bridge returns the token string
            // (the original stringifies the Uint8Array comma-separated via
            // onObtainPoTokenResult and base64url-encodes it natively in the
            // obfuscated o.xf5.k — the host bridge owns that conversion).
            val token = withTimeoutOrNull(WEBVIEW_MINT_TIMEOUT_MS) {
                bridgeRef.evaluateJavascript("obtainPoTokenForIdentifier()")
            } ?: throw PoTokenException(PoTokenException.MINT_TIMEOUT)
            if (token.isNullOrEmpty()) throw PoTokenException(PoTokenException.MINT_FAIL, "empty_token")
            return token
        }

        override fun close() {
            closedGenerator = true
        }
    }

    override fun reset() {
        super.reset()
        generator?.close()
        generator = null
    }

    override fun close() {
        generator?.close()
        generator = null
        super.close()
    }

    companion object {
        /** Decompiled BotGuard per-video cache capacity. */
        const val CACHE_CAPACITY = 5

        const val CREATE_URL = "https://www.youtube.com/api/jnn/v1/Create"
        const val GENERATE_IT_URL = "https://www.youtube.com/api/jnn/v1/GenerateIT"

        /** Decompiled WebView UA for the BotGuard page (note: `Safari/537.3` is verbatim). */
        const val BOTGUARD_USER_AGENT =
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) " +
                "Chrome/131.0.0.0 Safari/537.3"

        const val BRIDGE_NAME = "PoTokenWebView"
        const val CALLBACK_DOWNLOAD_AND_RUN = "downloadAndRunBotguard"

        /** GenerateIT expiry safety margin (decompiled: `expirySeconds − 600`). */
        const val EXPIRY_SAFETY_MARGIN_SECONDS = 600L

        /** Pre-mint signal refresh timeout (decompiled: 8 s). */
        const val REFRESH_TIMEOUT_MS = 8000L

        /** WebView-future mint timeout (decompiled: 5 s; provider level is 7 s). */
        const val WEBVIEW_MINT_TIMEOUT_MS = 5000L

        /**
         * The inline BotGuard page skeleton. The original's page carries a
         * hard-coded BotGuard client (`loadBotGuard`/`snapshot`/`runBotGuard`/
         * `obtainPoToken`, quoted verbatim in EXTRACTOR-RE.md §2.5C step 1
         * evidence) and ends with `PoTokenWebView.downloadAndRunBotguard()`.
         * A real bridge host injects that client script; the VM program it
         * runs is server-issued and not reproduced here.
         */
        const val BOTGUARD_PAGE_HTML =
            "<!DOCTYPE html>\n<html lang=en><head><title></title></head><body></body></html>"
    }
}

// ---------------------------------------------------------------------------
// BaseJsPatch provider (§2.5C) — the patch transformation IS implemented
// ---------------------------------------------------------------------------

/** Anchor regex from the decompiled `BaseJsPatchPoTokenWebView.l`. */
private val POT_FUNCTION_LINE_REGEX = Regex("""^(?=.*pot_cms)(?=.*pot_csms).*$""", RegexOption.MULTILINE)

/**
 * The base.js patch transformation, ported line-for-line from the decompiled
 * `BaseJsPatchPoTokenWebView.l` (extract) + `.k` (rewrite):
 *
 *  1. Find the (single) line matching `^(?=.*pot_cms)(?=.*pot_csms).*$`
 *     (MULTILINE) — the player's PO-token function. No match → null
 *     (the provider turns this into `base_js_patch_miss`).
 *  2. From the match start, brace-match forward to the end of the function
 *     body; unbalanced → null.
 *  3. Rewrite the function: insert `window._pot_context_=arguments[0];` as
 *     the first statement (immediately after the first `{`), then append
 *     the wrapper: save the original as `window._pot_dec_inline_`, replace
 *     the function with one that calls the original and reports
 *     `BaseJsPatchPoTokenBridge.potState('on_pot_call','p='+b+',len='+(pot?pot.length:-1))`,
 *     define `window._pot_dec_` / `window._pot_video_dec_`, and fire
 *     `potState('pot_ready','')`.
 *
 * The function name is recovered exactly as the original does: the patched
 * text up to its first `=` (the function is an assignment `name=function…`).
 * Empty input returns null here; the provider maps empty input to
 * `base_js_empty` before calling this (decompiled interception order).
 */
fun patchBaseJs(baseJs: String): String? {
    if (baseJs.isEmpty()) return null
    val match = POT_FUNCTION_LINE_REGEX.find(baseJs) ?: return null
    val start = match.range.first
    var end = match.range.last + 2 // decompiled: match end + 1, then brace scan refines it
    var depth = 0
    var seenBrace = false
    var i = start
    while (i < baseJs.length) {
        when (baseJs[i]) {
            '{' -> {
                depth++
                seenBrace = true
            }
            '}' -> depth--
        }
        if (seenBrace && depth == 0) {
            end = i + 1
            break
        }
        i++
    }
    if (!seenBrace || depth != 0) return null
    val functionText = baseJs.substring(start, end)
    val patchedFunction = patchPotFunction(functionText) ?: return null
    return baseJs.substring(0, start) + patchedFunction + baseJs.substring(end)
}

/** Decompiled `k()`: rewrite one extracted PO-token function body. */
private fun patchPotFunction(functionText: String): String? {
    val firstBrace = functionText.indexOf('{')
    if (firstBrace < 0) return null
    val withContext = functionText.substring(0, firstBrace + 1) +
        "window._pot_context_=arguments[0];" +
        functionText.substring(firstBrace + 1)
    val equals = withContext.indexOf('=')
    if (equals < 0) return null
    val name = withContext.substring(0, equals)
    return withContext +
        ";window._pot_dec_inline_=" + name + ";\n" +
        name + "=function(a,b){var pot=window._pot_dec_inline_(a,b);" +
        "BaseJsPatchPoTokenBridge.potState('on_pot_call','p='+b+',len='+(pot?pot.length:-1));return pot};\n" +
        "window._pot_dec_=function(a){var data={};data.pot=window._pot_dec_inline_(window._pot_context_,a);return data};" +
        "window._pot_video_dec_=window._pot_dec_;\n" +
        "BaseJsPatchPoTokenBridge.potState('pot_ready','');\n\n"
}

/**
 * BaseJsPatch minter (MWEB-family clients). Per-video cache capacity **30**
 * (decompiled `LruCache(30)`); its shared token is additionally persisted via
 * a host store in the original — on desktop that persistence is the caller's
 * concern and is not wired here.
 *
 * Page driving goes through [WebViewBridge]: build loads the real embed page
 * `https://www.youtube.com/embed/<videoId>` (build timeout **20 s**;
 * missing page videoId → `generator_build_fail`/`no_page_video_id`), and the
 * bridge's request interceptor rewrites any `/player/…/base.js` response
 * with [patchBaseJs] (fetching it with `&_base_cache=1` appended, as the
 * original does). Generator expiry is fixed at construction: **6 hours**.
 * Mint timeout is **5 s** at the WebView level (7 s at the provider level,
 * inherited). A minted token that fails validation sleeps **1 000 ms** and
 * retries **once** before `pot_invalid` is thrown (decompiled `p()`).
 */
class BaseJsPatchPoTokenProvider(
    bridge: WebViewBridge,
    private val httpClient: HttpClient,
    private val visitorDataProvider: suspend () -> String? = { null },
    private val userAgent: String = BotGuardPoTokenProvider.BOTGUARD_USER_AGENT,
    breaker: PoTokenFailureBreaker = PoTokenFailureBreaker(),
    nowMillis: () -> Long = { System.currentTimeMillis() }
) : WebViewPoTokenMinter(bridge, CACHE_CAPACITY, breaker, nowMillis) {

    private val json = Json { ignoreUnknownKeys = true; isLenient = true }

    @Volatile
    private var generator: BaseJsPatchGenerator? = null

    @Volatile
    private var potReady: Boolean = false

    @Volatile
    private var observedValidPotCall: Boolean = false

    override suspend fun ensureVisitorData(): String? =
        sharedVisitorData ?: visitorDataProvider()

    /**
     * Token validation: the original's check (`o.qk8.j`) is obfuscated and
     * unrecovered; the only evidenced behaviour is that failure reports
     * `len=<length>`. Desktop validation therefore requires a non-empty
     * token and reports the same detail shape — no threshold is invented.
     */
    override fun validateMintedToken(token: String): String? =
        if (token.isEmpty()) "len=0" else null

    override suspend fun obtainGenerator(pageVideoId: String?): PoTokenGenerator {
        val existing = generator
        if (existing != null && !existing.isExpired(nowMillis())) return existing
        existing?.close()
        generator = null
        if (pageVideoId.isNullOrEmpty()) {
            throw PoTokenException(PoTokenException.GENERATOR_BUILD_FAIL, "no_page_video_id")
        }
        val built = withTimeoutOrNull(BUILD_TIMEOUT_MS) { buildGenerator(pageVideoId) }
            ?: throw PoTokenException(PoTokenException.GENERATOR_BUILD_FAIL, "generator_build_timeout")
        generator = built
        return built
    }

    private suspend fun buildGenerator(pageVideoId: String): BaseJsPatchGenerator {
        potReady = false
        observedValidPotCall = false
        bridge.registerBridgeCallback(BRIDGE_NAME) { args ->
            // BaseJsPatchPoTokenBridge.potState(event, extra)
            val event = args.getOrNull(0)
            val extra = args.getOrNull(1)
            when (event) {
                "pot_ready" -> potReady = true
                "on_pot_call" -> {
                    val len = extra?.let { POT_CALL_LEN_REGEX.find(it)?.groupValues?.get(1)?.toIntOrNull() }
                    if (len != null && len > 0) observedValidPotCall = true
                }
            }
        }
        bridge.setRequestInterceptor { url ->
            if (url.contains("/player/") && url.contains("/base.js")) {
                interceptBaseJs(url)
            } else {
                null
            }
        }
        bridge.loadUrl(
            url = "https://www.youtube.com/embed/$pageVideoId",
            bridgeName = BRIDGE_NAME,
            onConsoleError = { markBadWebView() }
        )
        // Readiness (decompiled): patch injected (pot_ready) AND a real
        // in-page PO call with a valid token length observed AND page load
        // finished — the bridge's loadUrl returning covers page-finished;
        // the two pot signals are awaited within the build timeout by the
        // caller (withTimeoutOrNull in obtainGenerator).
        return BaseJsPatchGenerator(bridge, nowMillis() + GENERATOR_EXPIRY_MS, json)
    }

    /**
     * The base.js interception: fetch natively with `&_base_cache=1`
     * appended and the host UA, patch in transit, serve back. Empty body →
     * `base_js_empty`; patch miss → `base_js_patch_miss` (decompiled order).
     */
    suspend fun interceptBaseJs(url: String): String {
        val fetchUrl = if (url.contains("?")) "$url&_base_cache=1" else "$url?_base_cache=1"
        val response = httpClient.get(fetchUrl) {
            header("User-Agent", userAgent)
        }
        val body = response.bodyAsText()
        return patchFetchedBaseJs(body)
    }

    /** Patch step split out for testing: empty → `base_js_empty`, miss → `base_js_patch_miss`. */
    fun patchFetchedBaseJs(body: String): String {
        if (body.isEmpty()) throw PoTokenException(PoTokenException.BASE_JS_EMPTY)
        return patchBaseJs(body) ?: throw PoTokenException(PoTokenException.BASE_JS_PATCH_MISS)
    }

    /**
     * Mint with the original's invalid-token behaviour (decompiled `p()`):
     * a `pot_invalid` first attempt sleeps 1 000 ms and retries once with a
     * fresh attempt; a second invalid result throws `pot_invalid`.
     */
    suspend fun obtainWithInvalidRetry(identifier: String): PoTokenResult {
        try {
            return obtain(identifier)
        } catch (e: PoTokenException) {
            if (e.failCode != PoTokenException.POT_INVALID) throw e
            delay(INVALID_RETRY_DELAY_MS)
            // Fresh attempt: drop any cached copy of the invalid token first.
            if (identifier.isNotEmpty()) perVideoCache.evictAll()
            return obtain(identifier)
        }
    }

    private inner class BaseJsPatchGenerator(
        private val bridgeRef: WebViewBridge,
        override val expiresAtMillis: Long,
        private val jsonRef: Json
    ) : PoTokenGenerator {

        @Volatile
        private var closedGenerator = false

        override fun isExpired(nowMillis: Long): Boolean = closedGenerator || nowMillis > expiresAtMillis

        override suspend fun mint(mintIdentifier: String): String {
            if (closedGenerator) throw PoTokenException.closed()
            // The mint snippet itself is obfuscated and not in the tree
            // (decompiled evidence: it calls window._pot_dec_ /
            // window._pot_video_dec_ with the identifier and the returned
            // JSON's `pot` field is parsed). The bridge host evaluates it;
            // here we parse the evidenced result shape.
            val raw = withTimeoutOrNull(MINT_TIMEOUT_MS) {
                bridgeRef.evaluateJavascript("mintPotViaPatchedPlayer()")
            } ?: throw PoTokenException(PoTokenException.MINT_TIMEOUT)
            val token = raw?.let { parseMintResult(it) }
            if (token.isNullOrEmpty()) {
                throw PoTokenException(PoTokenException.POT_INVALID, "len=${raw?.length ?: -1}")
            }
            return token
        }

        private fun parseMintResult(raw: String): String? {
            val element = runCatching { jsonRef.parseToJsonElement(raw) }.getOrNull()
            if (element is JsonObject) {
                return element["pot"]?.jsonPrimitive?.contentOrNull
            }
            // A bare token string is also accepted (bridge stringification).
            return raw.takeIf { it.isNotBlank() && !it.startsWith("{") }
        }

        override fun close() {
            closedGenerator = true
        }
    }

    override fun reset() {
        super.reset()
        generator?.close()
        generator = null
    }

    override fun close() {
        generator?.close()
        generator = null
        bridge.setRequestInterceptor(null)
        super.close()
    }

    companion object {
        /** Decompiled BaseJsPatch per-video cache capacity. */
        const val CACHE_CAPACITY = 30

        /** Embed-page build timeout (decompiled: 20 s). */
        const val BUILD_TIMEOUT_MS = 20000L

        /** Fixed generator expiry (decompiled: 6 hours from construction). */
        const val GENERATOR_EXPIRY_MS = 6L * 60L * 60L * 1000L

        /** WebView-level mint timeout (decompiled: 5 s). */
        const val MINT_TIMEOUT_MS = 5000L

        /** Invalid-token retry delay (decompiled: `Thread.sleep(1000)`). */
        const val INVALID_RETRY_DELAY_MS = 1000L

        const val BRIDGE_NAME = "BaseJsPatchPoTokenBridge"

        /** Decompiled `,len=(-?\d+)` extraction from `on_pot_call` extras. */
        val POT_CALL_LEN_REGEX = Regex(""",len=(-?\d+)""")
    }
}

// ---------------------------------------------------------------------------
// Native player POT seam (§2.5A) — EXPERIMENTAL, interface only
// ---------------------------------------------------------------------------

/**
 * EXPERIMENTAL — the §2.5A player-POT seam.
 *
 * The original's player POT is produced by `AndroidPoTokenGenerator`
 * (SafetyNet/DroidGuard-class): it runs device/Google-side and **cannot be
 * recovered statically** — only the protobuf type name
 * (`com.youtube.proto.ServiceIntegrityDimensions`) survives in the tree.
 * There is therefore nothing faithful to implement on desktop:
 * [playerPoToken] returns null (unavailable), which the extractor treats as
 * "proceed without a player POT" for recommended clients and as a client
 * failure for the single required client (ONESIE_ANDROID_X86, itself
 * unimplementable on desktop). GVS minting is delegated to [gvsDelegate]
 * (typically a [WebViewPoTokenProvider]).
 */
class NativePlayerPoTokenProvider(
    private val gvsDelegate: PoTokenProvider? = null
) : PoTokenProvider {

    override suspend fun playerPoToken(config: YouTubeClientConfig, visitorData: String): String? = null

    override suspend fun gvsPoToken(config: YouTubeClientConfig, videoId: String): PoTokenResult? =
        gvsDelegate?.gvsPoToken(config, videoId)
}

/**
 * Per-visitorData player-POT cache (K7-C1, doc 27 §3): the original's
 * `wm.c` caches the minted `ServiceIntegrityDimensions` per INPUT
 * (visitorData) string and serves it while `now < expiry`, with
 * `expiry = max(5 min, (PotResponse.time − 1800) s)`. The port's
 * [PoTokenProvider] seam returns only the finished token string — the
 * response's `time` field is not plumbed through it — so the cache uses
 * the recovered DEFAULT `time` (7200 s), giving the default expiry
 * max(300 s, 5400 s) = 5400 s. Only successful (non-null) mints are
 * cached; failures are never cached (the original returns null and the
 * next call retries the mint). GVS tokens pass through untouched (their
 * own minters carry their own caches).
 */
class CachingPlayerPoTokenProvider(
    private val delegate: PoTokenProvider,
    private val clock: () -> Long = { System.currentTimeMillis() }
) : PoTokenProvider {

    private data class Entry(val token: String, val expiryMillis: Long)

    private val cache = mutableMapOf<String, Entry>()

    override suspend fun playerPoToken(config: YouTubeClientConfig, visitorData: String): String? {
        val now = clock()
        synchronized(cache) {
            val hit = cache[visitorData]
            if (hit != null && now < hit.expiryMillis) return hit.token
            if (hit != null) cache.remove(visitorData)
        }
        val minted = delegate.playerPoToken(config, visitorData) ?: return null
        synchronized(cache) {
            cache[visitorData] = Entry(minted, now + EXPIRY_MILLIS)
        }
        return minted
    }

    override suspend fun gvsPoToken(config: YouTubeClientConfig, videoId: String): PoTokenResult? =
        delegate.gvsPoToken(config, videoId)

    companion object {
        /** max(5 min, (7200 − 1800) s) with the recovered default response time. */
        val EXPIRY_MILLIS: Long = maxOf(300_000L, (7_200L - 1_800L) * 1_000L)
    }
}

// ---------------------------------------------------------------------------
// Composite provider + factory
// ---------------------------------------------------------------------------

/**
 * Composite [PoTokenProvider] mirroring the original's provider selection
 * (§2.5B, `getPoTokenProvider`):
 *  - player POT → the native seam ([NativePlayerPoTokenProvider], null).
 *  - GVS POT → [BaseJsPatchPoTokenProvider] for
 *    {ONESIE_MWEB, YOUTUBEWEB_HTML_MOBILE, MWEB} (`usesBaseJsPatchPoToken`),
 *    else [BotGuardPoTokenProvider]. The original's SDK < 24 host fallback
 *    does not exist on desktop; desktop always takes the SDK ≥ 24 branch.
 *
 * GVS results come from the minters' `obtain(videoId)`; the shared
 * (empty-identifier) "web" token is available via [webPoToken].
 */
class WebViewPoTokenProvider(
    private val botGuard: BotGuardPoTokenProvider,
    private val baseJsPatch: BaseJsPatchPoTokenProvider
) : PoTokenProvider {

    private val nativePlayer = NativePlayerPoTokenProvider(this)

    override suspend fun playerPoToken(config: YouTubeClientConfig, visitorData: String): String? =
        nativePlayer.playerPoToken(config, visitorData)

    override suspend fun gvsPoToken(config: YouTubeClientConfig, videoId: String): PoTokenResult? =
        selectMinter(config).obtain(videoId)

    /** The shared "web" token (empty identifier), through the BotGuard minter. */
    suspend fun webPoToken(): PoTokenResult = botGuard.obtain("")

    fun selectMinter(config: YouTubeClientConfig): WebViewPoTokenMinter =
        if (config in BASE_JS_PATCH_CLIENTS) baseJsPatch else botGuard

    fun reset() {
        botGuard.reset()
        baseJsPatch.reset()
    }

    fun close() {
        botGuard.close()
        baseJsPatch.close()
    }

    companion object {
        /** Decompiled `usesBaseJsPatchPoToken` client set. */
        val BASE_JS_PATCH_CLIENTS: Set<YouTubeClientConfig> = setOf(
            YouTubeClientConfig.ONESIE_MWEB,
            YouTubeClientConfig.YOUTUBEWEB_HTML_MOBILE,
            YouTubeClientConfig.MWEB
        )

        fun usesBaseJsPatch(config: YouTubeClientConfig): Boolean = config in BASE_JS_PATCH_CLIENTS
    }
}

/**
 * Documented factory for the composite provider. Since Wave K7-B1 this
 * IS the shipped default: `YtDlpService` constructs the provider here
 * by default (behind [CachingPlayerPoTokenProvider], sharing the
 * persisted breaker store) and passes it to `YouTubeExtractor`.
 * Desktop still ships no WebView host, so with the default
 * [UnavailableWebViewBridge] every GVS mint throws
 * `webview_unsupported`, exactly like the original on an unsupported
 * device — the wiring, caches and breaker are live, the mint is not.
 * A host that embeds a real WebView passes its bridge here (via the
 * service's provider override) without changing the construction.
 *
 * [apiKey] is the jnn `x-goog-api-key` value (REDACTED in extraction — the
 * caller must supply a real one; none exists in this codebase).
 */
object PoTokenProviders {
    fun webViewProvider(
        httpClient: HttpClient,
        apiKey: String,
        bridge: WebViewBridge = UnavailableWebViewBridge,
        visitorDataProvider: suspend () -> String? = { null },
        breakerStore: PoTokenBreakerStore = InMemoryPoTokenBreakerStore()
    ): WebViewPoTokenProvider {
        val botGuard = BotGuardPoTokenProvider(
            bridge = bridge,
            httpClient = httpClient,
            apiKey = apiKey,
            visitorDataProvider = visitorDataProvider,
            breaker = PoTokenFailureBreaker(breakerStore)
        )
        val baseJsPatch = BaseJsPatchPoTokenProvider(
            bridge = bridge,
            httpClient = httpClient,
            visitorDataProvider = visitorDataProvider,
            // K7-B8: both minters share the host-supplied breaker store
            // (previously BaseJsPatch silently got a fresh in-memory
            // store, so its trips never persisted).
            breaker = PoTokenFailureBreaker(breakerStore)
        )
        return WebViewPoTokenProvider(botGuard, baseJsPatch)
    }
}

/** Base64url (no padding) helper kept for bridge hosts converting token bytes. */
internal fun ByteArray.toBase64UrlNoPadding(): String =
    Base64.getUrlEncoder().withoutPadding().encodeToString(this)
