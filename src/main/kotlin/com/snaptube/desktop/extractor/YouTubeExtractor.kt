package com.snaptube.desktop.extractor

import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.extractor.onesie.OnesieOrchestrator
import io.ktor.client.HttpClient
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.jsonObject
import java.net.URI

/**
 * PO-token provider seam (§2.5). Wave K3 supplies the real WebView minters
 * (BotGuard / BaseJsPatch); Wave K1 ships with no provider, which means no
 * player POT is attached and no GVS `pot=` is appended — clients that require
 * tokens simply fail in the sweep and the next client is tried, mirroring the
 * original's degradation (§2.5 failure summary).
 */
interface PoTokenProvider {
    /** Player POT for `serviceIntegrityDimensions` (§2.5A). Null = unavailable. */
    suspend fun playerPoToken(config: YouTubeClientConfig, visitorData: String): String?

    /** GVS POT appended as `pot=` to media URLs (§2.5B). Null = token-less success. */
    suspend fun gvsPoToken(config: YouTubeClientConfig, videoId: String): PoTokenResult?
}

data class PoTokenResult(
    val token: String,
    val visitorData: String?
)

/**
 * Host-side client gate (§3.4: `ClientConfigHelper.isValid`). The default
 * rejects the four clients marked @Deprecated in the original pluginlib
 * ClientConfig: ANDROID_CREATOR, ANDROID_MUSIC_API, IOS_CREATOR, MEDIACONNECT.
 */
fun interface ClientConfigGate {
    fun isValid(clientName: String): Boolean

    companion object {
        val DEFAULT: ClientConfigGate = ClientConfigGate { name ->
            name != YouTubeClientConfig.ANDROID_CREATOR.name &&
                name != YouTubeClientConfig.ANDROID_MUSIC_API.name &&
                name != YouTubeClientConfig.IOS_CREATOR.name &&
                name != YouTubeClientConfig.MEDIACONNECT.name
        }
    }
}

/**
 * YouTube site extractor — EXTRACTOR-RE.md §2.2 client sweep.
 *
 * K1 scope notes (documented simplifications):
 *  - Onesie clients (ONESIE_MWEB / ONESIE_TV_API / ONESIE_ANDROID_X86):
 *    the transport (`o.vu7`) is implemented in extractor/onesie and,
 *    since K7-B2, wired into the sweep behind the host-supplied
 *    [onesieOrchestrator] seam; unconfigured hosts record the precise
 *    not-wired failure and the sweep moves on.
 *  - Page-scrape pseudo-clients (YOUTUBEWEB_HTML_MOBILE / YOUTUBEWEB_HTML_PC /
 *    YOUTUBEAPI) are recorded as failures in K1; the sweep continues.
 *  - The `_original_track` grafting pass (§2.2 `z()`) was implemented
 *    in Wave K4e ([OriginalTrackGraft]) once EXTRACTOR-RE.md §8.2
 *    recovered `g3d.j/d/e` + `m9d.J`; it runs at the extract() success
 *    paths, over the winning result and the full candidate list.
 */
class YouTubeExtractor(
    httpClient: HttpClient,
    private val parser: YouTubeStreamingParser = YouTubeStreamingParser(),
    private val poTokenProvider: PoTokenProvider? = null,
    private val decipherer: SignatureDecipherer? = null,
    private val clientConfigGate: ClientConfigGate = ClientConfigGate.DEFAULT,
    /**
     * SABR strategy host values (Wave K4c, §2.3): in the original,
     * `SabrFormatStrategy.resolve(client, serverAbrStreamingUrl)` reads
     * a host-set static force flag (`ClientConfig.Companion.b`, default
     * false, also the entirety of `isForceSabrLinkType()`) and a
     * host-side SABR-support check behind `ClientConfig.f()`. Neither
     * carrier exists on desktop, so both are constructor parameters
     * defaulting to the original's defaults (false), which resolves
     * every client to DISABLED - the original's behaviour with an
     * unset host flag and no host SABR support. See
     * [com.snaptube.desktop.extractor.sabr.SabrFormatStrategy].
     */
    private val sabrForceFlag: Boolean = false,
    private val sabrHostSupport: Boolean = false,
    /**
     * Truncated-format filter flag (Wave K4e, §8.2): the original's
     * `kj3.b()` reads the remote-config key
     * "key.is_ytb_truncated_format_filter_enabled" with DEFAULT TRUE.
     * No remote-config carrier exists on desktop, so it is a
     * constructor parameter defaulting to true - the original's
     * default - and is passed to the SABR strategy's filter half.
     */
    private val truncatedFilterEnabled: Boolean = true,
    /**
     * Wave K5 (§2.2): page-scrape pseudo-clients + the YOUTUBEAPI path,
     * implemented as components in [PageScrapeClients] / [YouTubeApiClient].
     * Null (a bare extractor's default) reproduces the pre-K5 recorded
     * failure for non-player-API configs; the SHIPPED flow supplies
     * them since Wave K7-B4 — `YtDlpService` builds the extractor with
     * real defaults (a Ktor-backed [PageScrapeClients] and a
     * [YouTubeApiClient]). The YOUTUBEAPI client additionally
     * self-gates on its own `enabled` flag (the original's `mi8.b`
     * gate), defaulting disabled.
     */
    private val pageScrapeClients: PageScrapeClients? = null,
    private val youTubeApiClient: YouTubeApiClient? = null,
    /**
     * Player-POT global switch (K7-C1, doc 27 §3): the original's
     * `hj3.e()` reads SharedPreferences file "pref.switches", key
     * "key.is_po_token_enabled", default TRUE; off ⇒
     * `preparePlayerApiBody` returns before any POT work. No
     * SharedPreferences carrier exists on desktop, so the host supplies
     * the read as a lambda, defaulting to the original's default (on).
     * Since K7.1 the shipped host DOES supply it: `YtDlpService`
     * passes its app-config flag (`SNAPTUBE_PO_TOKEN_ENABLED`,
     * default true), so the gate is genuinely reachable in the
     * shipped binary.
     */
    private val playerPotEnabled: () -> Boolean = { true },
    /**
     * Onesie transport (K7-B2, §8.3): when a host supplies the
     * orchestrator (API key + endpoint resolver + bridge transport,
     * built from app configuration), Onesie clients run through `vu7`
     * for real; when it is null the sweep records the precise
     * not-wired failure, as before.
     */
    private val onesieOrchestrator: OnesieOrchestrator? = null
) : SiteExtractor {

    override val id: String = "youtube"

    companion object {
        /**
         * PageContext extras keys for the §3.4 remote-switch set (the
         * original's `BaseVideoUrlExtractor.D()` writes these exact
         * names into the PageContext; the shipped host supplies them
         * from its `RemoteSwitches` at the PageContext construction in
         * `YtDlpService.extractInfo` — Wave K8.5). Of the three carried
         * here, only [EXTRA_UMP_TEST_ENABLED] has a consumer in this
         * extractor (the SABR-force flag in `finishAttempt`, the
         * original's `Youtube.l()` consumption); [EXTRA_PLAY_MUX_ENABLED]
         * and [EXTRA_REMOVE_UNPLAYABLE] are carried in the context —
         * their original consumers (muxed-playback offering and the
         * post-extraction unplayable-format drop) are player/result
         * stages with no desktop extraction-side carrier, recorded in
         * docs/EXTRACTOR-IMPL.md Wave K8.5 rather than invented here.
         */
        const val EXTRA_UMP_TEST_ENABLED = "is_ump_test_enabled"
        const val EXTRA_PLAY_MUX_ENABLED = "is_play_mux_enabled"
        const val EXTRA_REMOVE_UNPLAYABLE = "is_remove_unplayable"
    }

    private val innertubeClient = InnertubeClient(httpClient)
    private val ytcfgProvider = YtcfgProvider(httpClient)
    private val visitorDataProvider = VisitorDataProvider(httpClient)

    /** Previously-successful client names, keyed by URL and URL#audio/#video (§2.2 step 5). */
    private val successHistory = mutableMapOf<String, MutableSet<String>>()

    override fun hostMatches(url: String): Boolean {
        val host = runCatching { URI(url.trim()).host?.lowercase() }.getOrNull() ?: return false
        return host == "youtu.be" ||
            host == "youtube.com" ||
            host.endsWith(".youtube.com") ||
            host == "youtube-nocookie.com" ||
            host.endsWith(".youtube-nocookie.com")
    }

    override suspend fun extract(context: PageContext): ExtractedMediaInfo {
        val videoId = parseVideoId(context.url) ?: throw ExtractionException(
            ExtractError.NOT_SUPPORTED,
            ExtractionException.ERR_UNSUPPORTED_OPERATION,
            "Not a YouTube video URL (caller should fall back): ${context.url}",
            null
        )

        val candidates = buildCandidateList(context)
        val remaining = ArrayDeque(candidates)
        val failures = mutableListOf<Pair<YouTubeClientConfig, ExtractionException>>()
        var tvFallback: ExtractedMediaInfo? = null
        var attemptedAny = false

        while (remaining.isNotEmpty()) {
            val config = remaining.removeFirst()

            // Host-side gate (§3.4): gated clients are skipped, not failed.
            if (!clientConfigGate.isValid(config.name)) continue

            // Onesie clients (K7-B2): with a host-supplied orchestrator
            // the attempt runs through vu7 for real; without one the
            // precise not-wired failure is recorded and the sweep moves
            // on (the pre-K7 behaviour).
            if (config.isOnesieRequest()) {
                val orchestrator = onesieOrchestrator
                if (orchestrator == null) {
                    failures += config to ExtractionException(
                        ExtractError.OTHER,
                        ExtractionException.ERR_ONESIE_REQUEST,
                        "onesie transport not wired (host API key/bridge required)",
                        null
                    )
                    continue
                }
                attemptedAny = true
                val outcome = runCatching {
                    attemptOnesieClient(config, videoId, context, orchestrator)
                }
                val info = outcome.getOrNull()
                if (info != null) {
                    recordSuccess(context, config)
                    return applyOriginalTrackGraft(info, candidates, videoId, context)
                }
                val failure = outcome.exceptionOrNull().toExtractionException()
                failures += config to failure
                if (failure.code == ExtractionException.ERR_CONTENT_INCOMPLETE) break
                continue
            }

            // Page-scrape / official-API pseudo-clients (Wave K5, §2.2):
            // routed to the PageScrapeClients / YouTubeApiClient components
            // when a host supplied them; otherwise the recorded failure
            // stands (the pre-K5 behaviour). K6 sweep fix: when a component
            // WAS supplied and it fails, that failure itself is recorded —
            // a supplied component's error must not be re-labelled
            // "unavailable (no host component)".
            if (!config.isPlayerApi()) {
                val supplied = when (config) {
                    YouTubeClientConfig.YOUTUBEWEB_HTML_MOBILE,
                    YouTubeClientConfig.YOUTUBEWEB_HTML_PC -> pageScrapeClients != null
                    YouTubeClientConfig.YOUTUBEAPI -> youTubeApiClient != null
                    else -> false
                }
                if (!supplied) {
                    failures += config to ExtractionException(
                        ExtractError.OTHER,
                        ExtractionException.ERR_EXTRACTOR_STRATEGY,
                        "page-scrape pseudo-client ${config.name} unavailable (no host component)",
                        null
                    )
                    continue
                }
                val outcome = runCatching {
                    when (config) {
                        YouTubeClientConfig.YOUTUBEWEB_HTML_MOBILE ->
                            pageScrapeClients!!.parseByMobilePage(videoId)
                        YouTubeClientConfig.YOUTUBEWEB_HTML_PC ->
                            pageScrapeClients!!.parseByPcPage(videoId)
                        YouTubeClientConfig.YOUTUBEAPI ->
                            youTubeApiClient!!.extract(videoId, context.url)
                        else -> throw ExtractionException(
                            ExtractError.OTHER,
                            ExtractionException.ERR_EXTRACTOR_STRATEGY,
                            "not a page-scrape pseudo-client: ${config.name}",
                            null
                        )
                    }
                }
                val pseudoInfo = outcome.getOrNull()
                if (pseudoInfo != null) {
                    recordSuccess(context, config)
                    return applyOriginalTrackGraft(pseudoInfo, candidates, videoId, context)
                }
                val failure = outcome.exceptionOrNull().toExtractionException()
                failures += config to failure
                // Same sweep-abort rule as player-API attempts (§2.2).
                if (failure.code == ExtractionException.ERR_CONTENT_INCOMPLETE) break
                continue
            }

            attemptedAny = true
            val outcome = runCatching { attemptClient(config, videoId, context) }
            val info = outcome.getOrNull()
            if (info != null) {
                recordSuccess(context, config)
                // TV-empty-title quirk (§2.2): keep the TV result as fallback
                // and keep sweeping; a later non-TV success only grafts
                // title/author onto the kept TV result.
                if (config.isTvClient() && info.title.isBlank()) {
                    if (tvFallback == null) tvFallback = info
                    continue
                }
                val kept = tvFallback
                if (kept != null) {
                    return applyOriginalTrackGraft(
                        kept.copy(title = info.title, channelName = info.channelName),
                        candidates, videoId, context
                    )
                }
                return applyOriginalTrackGraft(info, candidates, videoId, context)
            }

            val failure = outcome.exceptionOrNull().toExtractionException()
            failures += config to failure

            // Error 27 (ERR_CONTENT_INCOMPLETE) aborts the sweep immediately (§2.2).
            if (failure.code == ExtractionException.ERR_CONTENT_INCOMPLETE) break

            // After a 102 (age-gated) failure, promote WEB_EMBEDDED to the
            // front of the remaining list (§2.2).
            if (failure.code == ExtractionException.ERR_LOGIN_REQUIRED_AGE_GATED) {
                val embedded = YouTubeClientConfig.WEB_EMBEDDED
                if (remaining.remove(embedded)) {
                    remaining.addFirst(embedded)
                } else if (failures.none { it.first == embedded }) {
                    remaining.addFirst(embedded)
                }
            }
        }

        // A kept TV fallback is still a success (§2.2 quirk).
        tvFallback?.let { return applyOriginalTrackGraft(it, candidates, videoId, context) }

        if (!attemptedAny && failures.isEmpty()) {
            throw ExtractionException(
                ExtractError.NOT_SUPPORTED,
                ExtractionException.ERR_EXTRACTOR_STRATEGY,
                "All YouTube clients were gated for ${context.url}",
                null
            )
        }
        throw pickSurfacedError(failures, context)
    }

    /**
     * One Onesie client attempt (K7-B2): build the player body exactly
     * as the direct leg does, carry it through the Onesie orchestrator
     * (`vu7`), and finish through the shared parse/post-process tail.
     * The response body string is the player response JSON.
     */
    private suspend fun attemptOnesieClient(
        config: YouTubeClientConfig,
        videoId: String,
        context: PageContext,
        orchestrator: OnesieOrchestrator
    ): ExtractedMediaInfo {
        val visitorData = visitorDataProvider.obtainVisitorData(config, null)
        val body = innertubeClient.buildPlayerBody(
            videoId = videoId,
            config = config,
            visitorData = visitorData,
            signatureTimestamp = null,
            poToken = obtainPlayerPot(config, context, visitorData),
            encryptedHostFlags = null,
            languageTag = context.localeLanguageTag
        )
        val responseText = orchestrator.executePlayerRequest(
            videoIdBase64 = java.util.Base64.getEncoder()
                .encodeToString(videoId.toByteArray(Charsets.UTF_8)),
            playerRequestJson = body.toString(),
            callerHeaders = innertubeClient.buildHeaders(config, null, visitorData, null),
            visitorData = visitorData,
            clientVersion = config.clientVersion,
            skipEncrypt = config.isOnesieSkipEncrypt(),
            userAgent = config.userAgent ?: ""
        )
        val responseJson = runCatching {
            Json.parseToJsonElement(responseText).jsonObject
        }.getOrElse { e ->
            throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_PARSE,
                "onesie player response is not a JSON object",
                e
            )
        }
        return finishAttempt(config, videoId, context, responseJson, null, visitorData)
    }

    /** Normalise a player-POT failure to the code-24 shape (K7-C1). */
    private fun Throwable.asPotFailure(configName: String): ExtractionException =
        if (this is ExtractionException && code == ExtractionException.ERR_POTOKEN_EXTRACT_FAIL) {
            this
        } else {
            ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_POTOKEN_EXTRACT_FAIL,
                "player pot failed for $configName: $message",
                this
            )
        }

    /** One client attempt: ytcfg -> visitorData -> player POT -> player POST -> parse -> GVS POT. */
    private suspend fun attemptClient(
        config: YouTubeClientConfig,
        videoId: String,
        context: PageContext
    ): ExtractedMediaInfo {
        // ytcfg only exists for embedded/TV/desktop/music clients (§2.2);
        // YtcfgProvider falls back to DESKTOP for the rest.
        val ytcfg = when (config) {
            YouTubeClientConfig.WEB_EMBEDDED,
            YouTubeClientConfig.TV_API,
            YouTubeClientConfig.ONESIE_TV_API,
            YouTubeClientConfig.DESKTOP,
            YouTubeClientConfig.WEB_MUSIC_API -> runCatching { ytcfgProvider.fetch(videoId, config) }.getOrNull()
            else -> null
        }

        val visitorData = visitorDataProvider.obtainVisitorData(config, ytcfg)
        val poToken = obtainPlayerPot(config, context, visitorData)
        val response = innertubeClient.fetchPlayer(videoId, config, context, ytcfg, visitorData, poToken)
        return finishAttempt(config, videoId, context, response, ytcfg, visitorData)
    }

    /**
     * Player POT (§2.5A + K7-C1 doc-27 alignment), shared by the direct
     * and Onesie legs — in the original the token is minted inside
     * Parser's request construction, which both transports feed. The
     * whole block is gated by the global switch (default on); inside,
     * the original's pre-mint rejections apply BEFORE any minting — a
     * logged-in request ("login not support player pot") and an empty
     * visitorData both raise code 24 from addPlayerPoToken, which is
     * FATAL when the client requires POT and logged-and-skipped when
     * it merely recommends it. A missing provider is the generator's
     * null-return case (the original's generator is always present):
     * fatal-if-required, skip-if-recommended. No retry, no fallback
     * to another mechanism for the player slot.
     */
    private suspend fun obtainPlayerPot(
        config: YouTubeClientConfig,
        context: PageContext,
        visitorData: String?
    ): String? = obtainPlayerPot(
        required = config.playerPotRequired,
        recommended = config.playerPotRecommended,
        configName = config.name,
        mint = { vd -> poTokenProvider?.playerPoToken(config, vd) },
        context = context,
        visitorData = visitorData
    )

    /**
     * K7.1-C1: the flag-level core of [obtainPlayerPot], extracted so
     * the recommended-skip branch is directly testable — the recovered
     * 32-client table contains NO `playerPotRecommended=true` client
     * (see docs/EXTRACTOR-IMPL.md Wave K7-C1), so no real config can
     * reach that branch through the sweep. Semantics are identical to
     * the config-level entry above, which delegates here.
     */
    internal suspend fun obtainPlayerPot(
        required: Boolean,
        recommended: Boolean,
        configName: String,
        mint: suspend (String) -> String?,
        context: PageContext,
        visitorData: String?
    ): String? {
        if (!(required || recommended) || !playerPotEnabled()) {
            return null
        }
        val poToken = runCatching {
            if (context.loggedIn) {
                throw ExtractionException(
                    ExtractError.OTHER,
                    ExtractionException.ERR_POTOKEN_EXTRACT_FAIL,
                    "login not support player pot",
                    null
                )
            }
            if (visitorData.isNullOrBlank()) {
                throw ExtractionException(
                    ExtractError.OTHER,
                    ExtractionException.ERR_POTOKEN_EXTRACT_FAIL,
                    "visitorData is empty",
                    null
                )
            }
            mint(visitorData)
        }.getOrElse { e ->
            if (required) throw e.asPotFailure(configName)
            return null // recommended: skip player pot, proceed token-less
        }
        if (poToken == null && required) {
            throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_POTOKEN_EXTRACT_FAIL,
                "player pot unavailable for $configName",
                null
            )
        }
        return poToken
    }

    /**
     * Parse + post-process one player response (parse, SABR
     * filter/convert, decipher, GVS POT append) — shared by the direct
     * player POST in [attemptClient] and the K7-B2 Onesie leg, whose
     * transport returns the same player response body through the
     * Onesie proxy.
     */
    private suspend fun finishAttempt(
        config: YouTubeClientConfig,
        videoId: String,
        context: PageContext,
        response: JsonObject,
        ytcfg: YtcfgSnapshot?,
        visitorData: String?
    ): ExtractedMediaInfo {
        // Parser throws 11 on an empty format map; at the extract level a
        // broken/empty format list is code 23 (§2.2/§2.3).
        val parsed = try {
            parser.parsePlayerResponse(response, context.url, config)
        } catch (e: ExtractionException) {
            if (e.code == ExtractionException.ERR_VIDEO_STRICT) {
                throw ExtractionException(e.error, ExtractionException.ERR_POTOKEN_EXPERIMENTS_BROKEN_FORMAT, "format is broken", e)
            }
            throw e
        }

        var info = parsed.copy(
            extractorType = config.extractorType,
            visitorData = visitorData ?: parsed.visitorData,
            signatureTimestamp = ytcfg?.signatureTimestamp ?: parsed.signatureTimestamp
        )

        // SABR strategy, filter half (§2.3, Wave K4c): the original's
        // Parser.parse() order is filterMediaItems -> tryConvert ->
        // decipher -> addPoToken. The filter runs here, at the original
        // position (on the parsed info, before decipher). The convert
        // half runs after decipher below - a documented desktop
        // divergence: the desktop decipherer rebuilds a cipher format's
        // URL from the cipher's own base URL, which would silently
        // discard a SABR URL written before it, while the original's
        // decipher operates on the single wj6.c field in place. The
        // observable end state is the same: SABR URLs are written once,
        // after deciphering, and the GVS pot append below still runs
        // last, exactly as the original's addPoToken appends pot= to
        // every format URL including converted SABR ones (Parser.java:
        // addPoToken iterates uj6.i and appends the pot query parameter
        // to wj6.c unconditionally) - which is where a SABR URL's pot=
        // comes from (esb.g() reads it back out).
        // K8.5 (§3.4): the PageContext `is_ump_test_enabled` switch is
        // consumed here, at the original's Youtube.l() position — it
        // feeds the SABR-force flag alongside the host's static
        // [sabrForceFlag] (either one forces SABR).
        val umpTestEnabled = context.extras[EXTRA_UMP_TEST_ENABLED] == "true"
        val sabrStrategy = com.snaptube.desktop.extractor.sabr.SabrFormatStrategy.resolve(
            config, info.serverAbrStreamingUrl, sabrForceFlag || umpTestEnabled, sabrHostSupport
        )
        info = sabrStrategy.filterMediaItems(
            info, truncatedFilterEnabled = truncatedFilterEnabled
        ).first

        // Sig/nsig deciphering (§2.4, Wave K2-A): when a decipherer is wired
        // and any format still carries a cipher or an `n` throttling param,
        // decipher in place. A decipher failure (ERR_DECIPHER) fails this
        // client attempt like the original's decipherLocal, and the sweep
        // moves on to the next client.
        val dec = decipherer
        if (dec != null && (info.allFormats + info.quickVideoFormats + info.quickMusicFormats)
                .any { it.requiresDecipher || hasNParam(it.downloadUrl) }
        ) {
            info = dec.decipherFormats(info)
        }

        // SABR strategy, convert half (§2.3, Wave K4c): see the filter
        // note above for the ordering divergence. Under the default
        // strategy (DISABLED) this is a no-op.
        info = sabrStrategy.tryConvert(info)

        // GVS POT (§2.5B): append pot= to every format URL when required and a
        // provider is present; provider returning null = token-less success.
        // A PoTokenException from the provider PROPAGATES and fails this
        // client attempt (§2.5B: it is a checked exception on the original's
        // addPoToken) — it is not swallowed into a token-less success. In
        // the original PoTokenException IS an ExtractException with code
        // 24; here it is a plain Exception, so it is rethrown as the
        // equivalent ExtractionException(ERR_POTOKEN_EXTRACT_FAIL = 24).
        // Post-live-DVR streams are the ONLY exclusion in the original
        // (K6-3, re-audit of the original `Parser.addPoToken` gate at
        // Parser.java:273/1401 via `uj6.y`: the exclusion is
        // isPostLiveDvr ONLY). Plain live streams (isLive /
        // isLiveContent) DO get `pot=` appended. The parsed model
        // carries no live flag, but the raw player response does — the
        // gate reads videoDetails.isPostLiveDvr from [response].
        // Subtitle URLs are not carried in the desktop model, so
        // subtitle pot append is skipped (noted in the K1 report).
        if (config.gvsPotRequired && poTokenProvider != null && !isPostLiveDvr(response)) {
            val gvs = try {
                poTokenProvider.gvsPoToken(config, videoId)
            } catch (e: PoTokenException) {
                throw ExtractionException(
                    ExtractError.OTHER,
                    ExtractionException.ERR_POTOKEN_EXTRACT_FAIL,
                    "gvs pot failed for ${config.name}: ${e.message}",
                    e
                )
            }
            if (gvs != null && gvs.token.isNotBlank()) {
                info = appendPot(info, gvs.token)
            }
        }

        // The _original_track graft (§2.2 z(), Wave K4e) is NOT run
        // here: z() operates on the WINNING result plus the full
        // candidate client list, which only extract() owns. It runs
        // at the extract() success paths via applyOriginalTrackGraft
        // (see OriginalTrackGraft). Its re-extract lambda calls back
        // into this attemptClient, so grafted source formats have
        // been through the same decipher/SABR/POT pipeline as the
        // winner's - see docs/K4E-NOTES.md for the ordering note.

        return info
    }

    /**
     * The `_original_track` graft wiring (§2.2 `z()`, Wave K4e): the
     * re-extract lambda re-runs one candidate client through the same
     * gates the sweep applies (host gate, onesie, player-API only);
     * a gated/unavailable client yields null, which the graft treats
     * as a failed re-extract and moves on - matching the original's
     * per-client Throwable catch.
     */
    private suspend fun applyOriginalTrackGraft(
        winner: ExtractedMediaInfo,
        candidates: List<YouTubeClientConfig>,
        videoId: String,
        context: PageContext
    ): ExtractedMediaInfo = OriginalTrackGraft.apply(winner, candidates) { client ->
        if (!clientConfigGate.isValid(client.name) ||
            client.isOnesieRequest() ||
            !client.isPlayerApi()
        ) {
            null
        } else {
            runCatching { attemptClient(client, videoId, context) }.getOrNull()
        }
    }

    private val nParamPattern = Regex("""[?&]n=""")

    private fun hasNParam(url: String?): Boolean =
        url != null && nParamPattern.containsMatchIn(url)

    /**
     * Post-live-DVR gate for the GVS pot append (§2.5B, K6-3): the
     * original `Parser.addPoToken` exclusion is `isPostLiveDvr` ONLY —
     * `isLive` / `isLiveContent` do not exclude a format from the pot
     * append. Reads the raw player response's `videoDetails` (the
     * parsed [ExtractedMediaInfo] has no live field).
     */
    private fun isPostLiveDvr(response: JsonObject): Boolean {
        val details = response["videoDetails"] as? JsonObject ?: return false
        return (details["isPostLiveDvr"] as? JsonPrimitive)?.booleanOrNull == true
    }

    private fun appendPot(info: ExtractedMediaInfo, token: String): ExtractedMediaInfo {
        fun withPot(url: String?): String? {
            if (url.isNullOrBlank() || url.contains("pot=")) return url
            val sep = if (url.contains('?')) "&" else "?"
            return "$url${sep}pot=$token"
        }
        fun formats(list: List<com.snaptube.desktop.model.FormatOption>) = list.map { f ->
            f.copy(downloadUrl = withPot(f.downloadUrl), playUrl = withPot(f.playUrl))
        }
        return info.copy(
            quickMusicFormats = formats(info.quickMusicFormats),
            quickVideoFormats = formats(info.quickVideoFormats),
            allFormats = formats(info.allFormats),
            directPlayUrl = withPot(info.directPlayUrl),
            directAudioUrl = withPot(info.directAudioUrl)
        )
    }

    // ------------------------------------------------------------------
    // Candidate list construction + reordering (§2.2, Youtube.l())
    // ------------------------------------------------------------------

    internal fun buildCandidateList(context: PageContext): List<YouTubeClientConfig> {
        // (1) Remote pin via PageContext extras: a single named client only.
        val pinned = context.extras["youtubeExtractorClient"]
            ?.let { name -> runCatching { YouTubeClientConfig.valueOf(name) }.getOrNull() }
        if (pinned != null) return listOf(pinned)

        // (2) Music/premium mode: [MWEB] only.
        if (context.musicMode) return listOf(YouTubeClientConfig.MWEB)

        // (3) Default order.
        val list = mutableListOf<YouTubeClientConfig>()
        list += YouTubeClientConfig.VISIONOS
        if (context.loggedIn) list += YouTubeClientConfig.WEB_CREATOR
        list += YouTubeClientConfig.TV_SAMSUNG
        list += YouTubeClientConfig.ONESIE_MWEB
        list += YouTubeClientConfig.WEB_EMBEDDED
        list += YouTubeClientConfig.WEB_MUSIC_API
        // YOUTUBEAPI sits here in the default sweep (§2.2, K6 sweep fix —
        // it was omitted in K1). Its gate is the component's own: the
        // original's `mi8.b` gate is carried by YouTubeApiClient.enabled,
        // and with no host component supplied the sweep records the
        // pseudo-client unavailable failure and moves on.
        list += YouTubeClientConfig.YOUTUBEAPI
        list += YouTubeClientConfig.YOUTUBEWEB_HTML_MOBILE
        list += YouTubeClientConfig.MWEB
        list += YouTubeClientConfig.REEL_API_ANDROID

        // (4) Reordering (if / else-if chain, §2.2).
        if (!context.localDecipherAvailable || context.jsManagerSucceededOnce) {
            // First two clients with requireJsPlayer == false move to the front, order preserved.
            val nonJs = list.filter { !it.requireJsPlayer }.take(2)
            list.removeAll(nonJs)
            list.addAll(0, nonJs)
        } else if (isMusicUrl(context.url)) {
            promote(list, listOf(YouTubeClientConfig.WEB_MUSIC_API))
        } else if (context.extractPosition == "play") {
            promote(list, listOf(YouTubeClientConfig.TV_SAMSUNG, YouTubeClientConfig.WEB_EMBEDDED))
        }

        // (5) On download_retry / play_retry, previously-successful clients for
        // this URL (and its #audio/#video keys) move to the end.
        val extractFrom = context.extras["extractFrom"] ?: context.from
        if (extractFrom.contains("download_retry") || extractFrom.contains("play_retry")) {
            val keys = listOf(context.url, context.url + "#audio", context.url + "#video")
            val succeeded = keys.flatMap { successHistory[it].orEmpty() }.toSet()
            val toEnd = list.filter { it.name in succeeded }
            list.removeAll(toEnd)
            list.addAll(toEnd)
        }
        return list
    }

    private fun promote(list: MutableList<YouTubeClientConfig>, front: List<YouTubeClientConfig>) {
        val present = front.filter { it in list }
        list.removeAll(present)
        list.addAll(0, present)
    }

    private fun isMusicUrl(url: String): Boolean =
        url.contains("music.youtube.com") || url.contains("youtube.com/music")

    private fun recordSuccess(context: PageContext, config: YouTubeClientConfig) {
        successHistory.getOrPut(context.url) { mutableSetOf() }.add(config.name)
    }

    /**
     * h0() error surfacing (§2.2): first, any MWEB failure whose code is
     * >= 100 or == 10; if not logged in, the first failure overall; if logged
     * in, the first failure with code < 100, else the first.
     */
    private fun pickSurfacedError(
        failures: List<Pair<YouTubeClientConfig, ExtractionException>>,
        context: PageContext
    ): ExtractionException {
        if (failures.isEmpty()) {
            return ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_UNKNOWN,
                "YouTube extraction failed with no client attempts",
                null
            )
        }
        failures.firstOrNull { (cfg, e) ->
            cfg == YouTubeClientConfig.MWEB && (e.code >= 100 || e.code == ExtractionException.ERR_NOT_PLAYABLE)
        }?.let { return it.second }
        if (!context.loggedIn) return failures.first().second
        return failures.firstOrNull { it.second.code < 100 }?.second ?: failures.first().second
    }

    private fun Throwable?.toExtractionException(): ExtractionException = when (this) {
        is ExtractionException -> this
        null -> ExtractionException(ExtractError.OTHER, ExtractionException.ERR_UNKNOWN, "unknown extraction failure", null)
        else -> ExtractionException(
            ExtractError.IO_EXCEPTION,
            ExtractionException.ERR_NETWORK,
            message ?: "network failure",
            this
        )
    }

    companion object {
        private val VIDEO_ID_PATTERNS = listOf(
            Regex("""[?&]v=([A-Za-z0-9_-]{11})"""),
            Regex("""youtu\.be/([A-Za-z0-9_-]{11})"""),
            Regex("""/(?:shorts|live|embed|reel|v)/([A-Za-z0-9_-]{11})""")
        )

        /** Video id from watch / youtu.be / shorts / live / embed / reel URLs; null for non-video URLs. */
        fun parseVideoId(url: String): String? {
            for (pattern in VIDEO_ID_PATTERNS) {
                pattern.find(url)?.let { return it.groupValues[1] }
            }
            return null
        }
    }
}
