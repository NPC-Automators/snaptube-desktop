# Native Extractor — Implementation & Parity Doc

This document is the maintained record of the native (in-app) extractor
program: what has been implemented from the reverse-engineering findings, how
it maps to the original app, and — just as importantly — what is **not** done
yet. Keep it updated in the same change that lands extractor work.

## Authorization

This program is implemented on the Kotlin `main` repo under the user's
plain-words order of 2026-12-02:

> "All reverse engineer finding implement on kotlin github main repo and
> continue implementing continue reverse engineer and continue implementing
> in main repo after completing the main repo we will work on porting rust"

Scope consequences: all waves land in this Kotlin codebase first; the Rust
port comes only after the main repo is complete. Verification is CI-only
(no local builds); the coordinator pushes consolidated changes.

## Wave K1 — framework, YouTube player extraction, data-adapter search

### Implemented

- **Extractor framework / registry** (`com.snaptube.desktop.extractor`):
  `PageContext` carries the full extraction context (source URL and origin,
  partial-info flag, extras, cookies path, locale, login/music mode,
  position, local-decipher availability, JS-manager and SABR flags).
  `SiteExtractor` is the per-site interface (`id`, `hostMatches`,
  `extract`). `ExtractorRegistry` dispatches to the **first** extractor whose
  `hostMatches` accepts the URL — first match wins, there is **no chaining**
  to the next extractor on failure; failure propagates to the caller, which
  owns the fallback (see integration below).
- **Media model native carriage** (`MediaModels`): `FormatOption` now carries
  the native fields alongside the yt-dlp ones — `downloadUrl`, `playUrl`,
  `headers`, `cookies`, `mimeType`, `originTag`, `codecStandard`,
  `expireTimeEpochSec`, `signatureCipher`, `signatureParameter`,
  `encryptedSignature`, `playerUrl`, `requiresDecipher`,
  `nativeExtractorType`. `ExtractedMediaInfo` carries `extractorType` (and
  related native metadata). All new fields are defaulted, so existing
  yt-dlp-produced values and stored/serialized data remain compatible, and
  the fields survive kotlinx-serialization round-trips (guarded by
  `ExtractorIntegrationTests` — the bridge serializes these models).
- **Innertube client table**: the 32-client table is reproduced **exactly**
  as recovered (client names, versions, user agents, device fields) and
  contains **no `apiKey`** — matching the original, requests are not keyed
  the way the public Data API is.
- **YouTube extraction** (`YouTubeExtractor`, id `youtube`): Innertube
  **player** and **reel** (Shorts) requests; page context is assembled in the
  recovered order — **ytcfg first, then visitorData** — and authenticated
  requests use **SAPISIDHASH** authorization derived from the session
  cookies. `streamingData` is parsed into `FormatOption`s using the **itag
  table with identity mapping** (an itag means exactly what the recovered
  table says it means; no re-interpretation).
- **Data-adapter search** (`YouTubeDataAdapterClient`): browse / search /
  next (continuation) requests in the data-adapter style, driven by the
  **scraped settings** recovered from the original rather than hard-coded
  public-API parameters. Returns plain `MediaItem` lists.
- **Native-first integration** (`YtDlpService`):
  - `extractInfo`: for YouTube single-video URLs (`watch?v=`, `/shorts/`,
    `/live/`, youtu.be short links — see `isNativeYouTubeVideoUrl`), the
    registry is tried **first**; on success its result is returned, on
    **any** exception the call falls through to the existing yt-dlp
    implementation, which is unchanged.
  - `search`: for `SearchFilter.ALL`, the data-adapter client is tried
    first and its items returned when non-empty; on failure or an empty
    result the existing `ytsearch` path runs unchanged. Other filters are
    untouched.
  - yt-dlp remains the fallback for everything else: all non-YouTube sites,
    playlists, channels, feeds, comments, sniffing, and probing are exactly
    as before.

### Honest status

| Area | Status |
|---|---|
| Signature (`sig`) / `nsig` deciphering | **IMPLEMENTED (standalone path) — Wave K2 Part A; `o.l9d` nsig resolution ported in Wave K5** (the K2-era "unrecovered" note was corrected by the 2026-12-02 audit). `PlayerJsDecipherer` deciphers cipher formats and rewrites `n`; not yet wired into the extractor by default (Part C passes a real decipherer). Remaining gap: URL_HELPER sigs refused (WebView-only in the original too). |
| PO token | **Wave K3 — seams + desktop-possible logic implemented; no working mint on desktop.** The full provider logic (caches, breaker, timeouts), the BotGuard Create/GenerateIT HTTP steps and the BaseJsPatch base.js patch are implemented behind the `WebViewBridge` host seam; desktop ships no WebView host, so minting fails `webview_unsupported` exactly like the original on an unsupported device. See the Wave K3 section. |
| SABR | **Inventory only — later wave.** The recovered Square Wire surface (59 messages) is catalogued; no SABR streaming is implemented. |
| `mtdownload` / HLS native download path | **Wave K2.** |
| Plugin loader | **Wave K3 — implemented**, with **mandatory pinned-certificate signature verification as a deliberate hardening divergence**: the original loader performs no signature verification at all; ours refuses unsigned/untrusted JARs with no bypass. See the Wave K3 section. |
| Online config / availability | **Wave K3 — implemented; Wave K7-B6 — the availability gate is wired ON by default in the shipped flow, as in the original** (documented host kill-switch `SNAPTUBE_AVAILABILITY_GATE=false`). Online config remains host-constructed. See the Wave K3 + K7 sections. |
| `server_extract` | **Intentionally NOT implemented** — dead in the reverse-engineered build; reproducing it would be fiction, not parity. |

## Wave K2 (Parts B/C) — native downloaders, pairing, DownloadManager integration

### mtdownload port status (Part B)

- `engine/MtDownloader.kt` implements the §4.1 multi-thread ranged
  downloader behind `MtDownloadRequest` / `MtProgress`: dynamic
  split-of-largest scheduling, sections-JSON resume, health-score
  throttling, CDN fallback on HTTP 498.
- **Sections-file shape (aligned in Wave K7-A3):** the original persists
  resume state as a JSON array of `{"start", "length"}` objects only —
  no URL, no ETag, no total size, no hash (§4.1; doc 05 §6.3). The port
  wrote an object `{"total":…,"sections":[…]}` through Wave K6; since
  K7 it writes exactly the original's bare-array shape. The old object
  shape is still read tolerantly (one-time migration: its stored total
  drives the original's full resume check; new writes are bare-array).
  A bare-array resume carries no total, so the total is re-probed and
  validated against the recorded sections before the ranged run. The
  desktop integration stores it next to the output file as
  `<output name>.sections.json` (a desktop naming choice; the original
  keeps its sections file inside its own task bookkeeping). Size/coverage
  is the only completion check, exactly as in the original: there is no
  hash verification anywhere in `mtdownload`.

### HLS port status (Part C)

- `engine/HlsDownloader.kt` implements §4.2: median-bandwidth variant
  selection (ascending sort, index `size/2`), parse retry while `s <= 2`,
  VOD-only (live → errno 4220), 4 segment workers pulling from a shared
  queue in playlist order, per-segment requeue with retry while `m <= 2`
  (exhaustion fails the whole task and cancels siblings), init segment
  fetched with a 2-attempt / 200 ms loop, on-disk segments skipped,
  duplicate URIs de-duplicated via a seen-set, AES key file downloaded
  once per URI, 200 ms-throttled progress with the §4.2 merge head-room
  percentages, merge in playlist order into `merge.tmp` honouring byte
  ranges, AES-128-CBC decrypt during merge (including the original's IV
  quirk: absent an explicit IV, the sequence number's *binary string*
  left-padded with `'0'` to 16 chars as UTF-8 bytes), TS concatenated
  directly to the output, fragmented MP4 remuxed via ffmpeg
  (`FfmpegHlsRemuxer`, `-c copy`), output verified non-empty (else 4302),
  segment dir deleted on success. The full §4.2 errno vocabulary
  (4000/4101/4102/4103/4104/4110/4201/4202/4204/4220/4221/4222/4302/4304/
  4330/4331/4332/4333/4334) is carried by `HlsDownloadException`.
- **Parser caveat:** the original HLS playlist parser is `o.qh8`, which
  was **not recovered**. `HlsParser` in the port is an own standard HLS
  parser written against the §4.2 playlist *model* (variants, segments,
  keys, byte ranges, EXT-X-MAP init segment, media sequence, ENDLIST →
  VOD, and the §4.2 segment-format rule: `.ts` stays; a fragmented format
  is kept only if an init segment exists, else cleared to `""`). Any
  `o.qh8`-specific quirks are by construction not reproduced.
- Desktop divergence, documented in code: the original's segment dir is
  the target path with a trailing `".download"` stripped; the desktop
  flow has no `".download"` staging suffix, so the segment dir is the
  output path + `".segments"`.

### Pairing subset honesty (§4.4)

- `extractor/VideoAudioMuxPairing.kt` ports the **decision logic** of
  `VideoAudioMuxImpl` — which, per §4.4, is pairing only and contains no
  mux execution. The original dispatches through five adapters
  (`o.r9d/wl3/v95/rca/a39`) that are **unrecovered**, so this is the
  YouTube codec-table-driven subset only, flagged partial in code:
  `isFormatNeedMux` = video format with blank/`"none"` audio codec;
  `pickAudioFormat` prefers an m4a with abr in 96..192 closest to 128,
  else the highest-abr m4a, else the highest-abr native audio format,
  else null. The other four adapters' site/format families are unknown
  and are not invented here.

### Native download integration behaviour

- `DownloadTask` gained `directUrl`, `directHeadersJson`,
  `pairedAudioUrl`, `pairedAudioHeadersJson` (DB columns `direct_url`,
  `direct_headers_json`, `paired_audio_url`, `paired_audio_headers_json`,
  added to the CREATE TABLE plus `runCatching` ALTER migrations in the
  existing custom_dir/referer pattern). Headers are stored as kotlinx
  JSON of `Map<String, List<String>>`, encoded/decoded by
  `DownloadManager`.
- `enqueueDownload`: when the chosen format carries a non-blank native
  `downloadUrl`, the task records it (plus its headers) and, when
  `VideoAudioMuxPairing` finds a pair in `allFormats`, the paired audio
  URL/headers. Such tasks execute natively in `executeDownload`
  (now a `suspend fun`; its only call site is the coroutine in
  `launchDownloadJob`):
  - `.m3u8` direct URLs → `HlsDownloader` (remuxer = ffmpeg when
    `ToolchainLocator` finds it; fragmented HLS without ffmpeg fails
    with errno 4332);
  - other direct URLs → `MtDownloader` (4 threads, settings speed limit
    passed through), progress mapped to task progress / bytes / speed;
  - a paired audio track is downloaded with `MtDownloader` and muxed
    with ffmpeg (`-c copy -map 0:v:0 -map 1:a:0` — the ffmpeg executor
    role per §6.1); ffmpeg missing → the task fails with a clear message;
  - `isClassicMp3` tasks are converted after download with the same
    ffmpeg MP3 command shape as `convertLocalVideoToMp3`;
  - subtitles are **skipped** on the native path (native formats carry
    no subtitle files; subtitle download remains a yt-dlp-path feature);
  - pause works as before: pausing cancels the job, the
    `CancellationException` propagates, and the status stays PAUSED.
- **What still routes to yt-dlp:** every task without a native direct
  URL — all quick-URL/batch tasks, all non-YouTube sites, formats whose
  URLs need deciphering (`requiresDecipher`, still Wave K2/K3 scope for
  the decipher itself), playlists/channels/search-driven downloads, and
  anything the native extractor did not produce a `downloadUrl` for.
  The yt-dlp path itself is unchanged.

### Desktop-infeasible (cannot be implemented on desktop, by construction)

- **AndroidPoTokenGenerator internals** — device/Google-side; the generator
  runs inside Google's Android stack, not in app code we can reproduce.
- **BotGuard VM program** — server-issued; the program is delivered by
  Google's servers per-session and is not present in the app to port.
- **Onesie transport** — **CORRECTED BY AUDIT (2026-12-04).** The
  K1–K4 text here claimed the `o.vu7` endpoint/mechanism "was not
  recovered" and Onesie was therefore desktop-infeasible. That premise
  was false: §8.3 of the RE report had already recovered
  su7/tu7/vu7/urb, and the independent audit re-verified them verbatim.
  **Wave K5 implemented the transport** (`extractor/onesie/`); the one
  genuine gap is the redacted player API key, which is a constructor
  parameter there (never invented). See the Wave K5 section below.
- **`x-goog-api-key` value** — unrecoverable from the build; the header slot
  is known, the value is not, and inventing one would be fabrication.

## Wave K2 (Part A) — JS engine decision + sig/nsig deciphering

### JS engine decision: Rhino, behind a seam

Player signature deciphering works by extracting the player's own
deobfuscation function from base.js and *executing* it (there is no
reimplemented transform table in the original), so a JS engine is required.
Decision: **Rhino** — `implementation("org.mozilla:rhino:1.8.0")` — behind
the `JsEngine` interface (`extractor/JsEngine.kt`), so the engine is
swappable without touching the decipher pipeline.

Rationale: Rhino is a single pure-JVM dependency from Maven Central that CI
can resolve and the Compose/jpackage build can carry; it has no native
components and no module-path requirements. **GraalJS**
(`org.graalvm.polyglot`) was evaluated and deferred: it is a multi-artifact
dependency with a much larger distribution footprint and module /
native-access complications against the jpackage `includeAllModules` build.
The `JsEngine` seam keeps GraalJS a drop-in replacement later if Rhino's
language level proves insufficient in practice.

Honesty limits: Rhino's JS level may fail on some modern player syntax.
Such failures surface as `ERR_PLAYER_JS` / `ERR_DECIPHER` and degrade to the
yt-dlp fallback — the decipher layer never silently produces a wrong
signature. The Rhino engine runs interpreted (`optimizationLevel = -1`),
enters/exits a `Context` per call under a lock (Rhino contexts are
thread-confined), and requests ES6 with a fallback to the default language
version.

### What was ported (§2.4)

- `SigFunctionLocator` — the 7-pattern table from `sites/youtube/b.java`
  verbatim (pattern 1 is the URL_HELPER 3-arg form, compiled DOTALL as in
  `b.l`), producing `JsFuncSignature` (`funcName` + `Constant` / `Input` /
  `UrlHelper` args, mirroring `JsFuncSignature.java`). Failure throws with
  the source's exact message: "Could not find deobfuscation function with
  any of the known patterns".
- `PlayerScriptAssembler` — ports `b.f` / `b.h` / `b.d` / `b.e` / `b.c`:
  transform-object extraction, function-source extraction, and the
  `function deobfuscate(a){...}` wrapper with CONSTANT/INPUT positional
  mapping (a, b, c; a 4th input throws the source's
  `IllegalArgumentException`). One substitution is documented in code: the
  source's transform-object regex uses an atomic group `(?>...)`, which
  Kotlin Regex does not support, so extraction is done with a manual
  brace-matching scan from the `var <obj>={` start instead.
- `NFunctionExtractor` — ports `deobfuscation/FunctionExtractor.java`: the
  quoted-name regex (DOTALL) plus brace-balance truncation of the body.
  Faithful quirk: the body group is lazy, so a body whose first closing
  brace is an inner one is truncated there, exactly as in the source.
- `PlayerJsManager` — ports `sites/youtube/a.java`: player JS URL discovery
  from watch-page HTML via Parser's `PLAYER_JS_PATTERNS` (+ `formatPlayer`),
  base.js fetch/cache keyed by player id (the URL's `/player/<id>/` segment,
  else SHA-256 of the URL, else the default/global literal `"9f4cc5e4"`),
  a lock with a 15 s timeout, failure decay (>= 5 failures blocks for
  5 minutes; a cached failure is rethrown until 30 minutes pass), STS
  extraction (`signatureTimestamp[=:](\d+)` with the `"STS"` fallback), and
  a per-instance n-result cache. An n result equal to its input is rejected
  with the source's exact message ("deobfuscated param is same as
  obfuscated!!!").
- `PlayerJsDecipherer` — ports `Parser.decipherLocal` / `resolveNParam`:
  per cipher format, the base URL is parsed out of the raw `signatureCipher`
  (`url=` part), the signature is deciphered and appended under the `sp`
  parameter name, and every format URL's `n` parameter is rewritten.
  Failures wrap as `ExtractionException(OTHER, ERR_DECIPHER=7, "local
  decipher fail sig: ..." / "local decipher fail n: ...")`, failing the
  client attempt in the sweep. `YouTubeExtractor` gained an optional
  `decipherer` constructor parameter (default null = K1 behaviour); Part C
  wiring passes a real one.

### Honest gaps in Part A

- **URL_HELPER signatures require WebView in the original, and are refused
  standalone here too.** The original tries a WebView bridge first and only
  falls back to the standalone engine; `b.f` itself refuses URL_HELPER sigs
  with "URL helper sig format requires WebView execution, not standalone
  JS". Desktop has no WebView, so only the standalone path (the original's
  own fallback) is ported, and URL_HELPER players fail with ERR_DECIPHER
  and degrade to yt-dlp.
- **`o.l9d` (n-function name resolution) — CORRECTED BY AUDIT
  (2026-12-04).** The K2-era text here claimed `l9d` was "UNRECOVERED"
  and shipped a null-returning `PatternNFunctionNameResolver`. The
  independent audit (2026-12-02) recovered `o/l9d.java` with one filter
  widening (snaptube-re-ci run 46904763920): it is plain readable Java —
  a legacy-marker gate plus 8 explicit regex patterns. **Wave K5 ported
  it faithfully**, replacing the null stub, so nsig resolution now
  works. The "unrecovered" premise was a filter-set omission, not a
  fact; see the Wave K5 section below.
- **Other obfuscated helpers not in the filter set** were reconstructed
  only where call sites pin their behaviour: `o.g49`'s int-constructor
  pattern entries (group N = function name, single INPUT arg), `o.yf5.a`
  (brace-matched function remainder, per its two call sites in `b.d`/`b.j`),
  and `o.l9d.c` (n-value extraction, implemented as query-parameter parsing
  + the source's literal value-substring replacement in `a.m`). `o.ne8`'s
  script preamble (`ne8.c`) was omitted through Wave K6 and its n-script
  assembly (`ne8.d`) replaced by the verbatim extracted function
  definition. **Wave K7-A1 supersedes that:** the RE phase-1 recovery of
  the real chain (`eg1 → znc → vd7 → iz1 → t2d`, doc 04) is now what
  the port implements — see the Wave K7 section; the preamble is
  extracted and prepended, and the guard-strip assembly is ported.

## Wave K3 — platform seams: PO tokens, online config / availability, plugin loader

### PO tokens (`extractor/PoTokenProviders.kt`, §2.5)

- **`WebViewBridge` host seam.** PO minting needs DOM/WebView semantics, so
  it does NOT go through the K2 `JsEngine`/Rhino seam (the original likewise
  refuses to mint through its standalone engine). The bridge is the minimal
  host capability the minters need: support probe, inline-HTML and URL page
  loads with a named native JS bridge, JS evaluation returning a string,
  request interception, bridge callbacks, close. Desktop has no WebView, so
  the shipped default is `UnavailableWebViewBridge` (`isSupported() == false`,
  everything else throws `webview_unsupported`). A future host (JCEF / JavaFX
  WebView embedding) plugs in here and the providers below become functional
  without changes. Through Wave K6 nothing wired a provider into
  `YtDlpService` by default; **Wave K7-B1 wires it:** the shipped
  service constructs the `PoTokenProviders.webViewProvider(...)` chain
  by default (desktop mint still fails `webview_unsupported` without a
  WebView host — the wiring, caches and breaker are live, not the mint).
- **Shared provider logic** (`WebViewPoTokenMinter`), faithful to §2.5C and
  to the decompiled providers: non-empty identifier = videoId → per-video
  LRU cache (BotGuard **5**, BaseJsPatch **30**; no TTL of its own — validity
  is bounded by generator expiry); empty identifier → the shared "web" token
  slot, bound to the visitorData (per-video tokens bind the videoId).
  Pre-check order is the original's: cache → WebView probe
  (`webview_unsupported`) → breaker (`breaker_fail_limit`). Generation lock
  3 000 ms (`generator_busy`); provider-level mint timeout 7 s
  (`mint_timeout`); BotGuard generator-obtain build timeout 3 s.
- **`PoTokenFailureBreaker`** is ported from the decompiled class, including
  the parts the summary omits: only **MINT**-stage failures count (the
  decompiled `d(Stage)` ignores BUILD), 3 MINT failures trip `FAIL_LIMIT`,
  a bad-WebView signal trips `WEBVIEW_BAD` immediately, trips escalate
  5 min / 30 min / 2 h / 6 h per consecutive trip, an expired trip
  auto-clears on the allow-check, and the persisted state format is the
  original's `mintFailures|tripCount|tripUntilMillis|tripName` behind a
  store seam (in-memory default at the seam; **the shipped app supplies
  a persisted file store since Wave K7-B8**). While tripped, the allow-check throws
  `PoTokenException("breaker_fail_limit")` for both trip kinds, as in the
  original. `PoTokenException` carries the original's failCode strings
  (`webview_unsupported`, `breaker_fail_limit`, `generator_busy`,
  `generator_build_fail`, `base_js_patch_miss`, `base_js_empty`,
  `pot_invalid`, `mint_fail`/`closed`, `mint_timeout`, `binding_empty`).
- **BotGuard provider**: the desktop-possible native steps are implemented —
  `POST https://www.youtube.com/api/jnn/v1/Create` with body
  `[ "O43z0dpjhgX20SCx4KAo" ]` and `POST …/api/jnn/v1/GenerateIT` with body
  `[ "O43z0dpjhgX20SCx4KAo", "<botguardResponse>" ]`, headers per §2.5C
  (Chrome/131 UA verbatim incl. `Safari/537.3`, `Accept: application/json`,
  `Content-Type: application/json+protobuf`,
  `x-user-agent: grpc-web-javascript/0.1`). The **`x-goog-api-key` value was
  REDACTED in extraction and is a constructor parameter** (`apiKey`) — no
  value is invented. Generator expiry = `now + (expirySeconds − 600) s`;
  pre-mint signal refresh has an 8 s timeout; the WebView-future mint
  timeout is 5 s. The GenerateIT response parser is a documented
  reconstruction: the original parses via the obfuscated `o.xf5.i`, which is
  not in the tree, so the parser accepts a JSON array `[token, expiry, …]`
  or an object with the conventional field names and fails
  `generator_build_fail` on anything else rather than guessing further.
- **BaseJsPatch provider**: the **patch transformation is fully implemented**
  as the pure function `patchBaseJs(baseJs)` — ported line-for-line from the
  decompiled `BaseJsPatchPoTokenWebView.l`/`.k`: find the single line
  matching `^(?=.*pot_cms)(?=.*pot_csms).*$` (MULTILINE), brace-match the
  function body, insert `window._pot_context_=arguments[0];` as the first
  statement, and append the wrapper saving `window._pot_dec_inline_`,
  replacing the function with one reporting
  `BaseJsPatchPoTokenBridge.potState('on_pot_call','p='+b+',len='+(pot?pot.length:-1))`,
  defining `window._pot_dec_` / `window._pot_video_dec_`, and firing
  `potState('pot_ready','')`. The function name is recovered as the original
  does (patched text up to the first `=`). Patch miss → `base_js_patch_miss`;
  empty input → `base_js_empty`. Provider: embed-page build timeout 20 s,
  missing page videoId → `generator_build_fail`/`no_page_video_id`,
  generator expiry fixed at 6 h, mint timeout 5 s, base.js intercepted via
  the bridge with `&_base_cache=1` appended to the native fetch. Token
  validation failure sleeps 1 000 ms and retries once before `pot_invalid`
  (with `len=…` detail). The original's length/format check itself
  (`o.qk8.j`) is obfuscated and unrecovered; the desktop validation only
  requires a non-empty token and invents no threshold.
- **Native player POT** (`NativePlayerPoTokenProvider`, §2.5A) is an
  **EXPERIMENTAL interface seam only**: `playerPoToken` returns null, GVS
  delegates. The native generator is device/Google-side
  (SafetyNet/DroidGuard-class) and statically unrecoverable.
- **Composite** (`WebViewPoTokenProvider`): player POT → native seam (null);
  GVS → BaseJsPatch for {ONESIE_MWEB, YOUTUBEWEB_HTML_MOBILE, MWEB}, else
  BotGuard — the original's `usesBaseJsPatchPoToken` / SDK ≥ 24 selection;
  desktop always takes the ≥ 24 branch (there is no SDK < 24 host fallback).

#### Desktop-infeasible for PO tokens (cannot be implemented on desktop, by construction)

- **Native player POT generator** (`AndroidPoTokenGenerator`) — runs
  device/Google-side; only the protobuf type name survives.
- **BotGuard VM / snapshot semantics** — the VM program is server-issued
  opaque bytecode delivered per-session by `api/jnn/v1/Create`; it exists
  only inside a real WebView at runtime.
- **BaseJsPatch mint snippet** — the in-page mint evaluation is obfuscated
  and not in the tree (only its evidenced shape: it calls
  `window._pot_dec_`/`_pot_video_dec_` and the returned JSON's `pot` field
  is parsed). The patch itself IS implemented (above).
- **WebView host** — desktop ships none; until a host is embedded, every
  mint fails `webview_unsupported`, which is the original's own behaviour
  on an unsupported device (not a desktop-specific degradation).

### Online config + availability (`platform/OnlineConfig.kt`, `platform/AvailabilityChecker.kt`, §3.4 / §3.3)

- **SUPERSEDED IN PART BY WAVE K8.5 (see the end of this document):**
  the online-config half of this section describes the K3 state —
  library-only, opt-in, persistence not wired. Since K8.5 the shipped
  service constructs `OnlineConfigClient` over a persisted file store,
  `Main.kt` fetches at startup, and `extractInfo` applies the rules;
  the availability half below is unchanged. The K3 semantics recorded
  here (version gate, document shape, switch defaults) remain the
  client's semantics.
- **OPT-IN — no phone-home by default (K3 state).** Nothing in the app constructs or
  calls either client unless a host explicitly enables it; constructing
  them performs no network I/O. The desktop app does not contact
  thejeu.com on its own.
- **OnlineConfigClient** fetches the ONE live document
  (`android_extractor_site_replacement_rules.json` under
  `https://api.thejeu.com/onlineConfig/`; staging
  `http://staging.api.snaptube.app/onlineConfig/` selectable) and applies
  the original's `updatePreference` semantics: `_version` vs the stored
  version (absent reads as the literal default `"_old_version"`) — equal ⇒
  skip; on apply, `key.enable_rewrite_locations` (root boolean, default
  true) and the `config[]` entry `key.webview_url_rewrites`
  (`{urls:[{location, rewrite}]}`) become a `SiteReplacementRules` model,
  and `content_update_time` is stored. `rewriteLocation(location)` honours
  the master switch. Storage is a tiny key-value seam with an in-memory
  impl; persistence is deliberately not wired. `RemoteSwitches` carries
  the §3.4 PageContext switch set with the original defaults
  (`is_remove_unplayable` plugin-side default true; `is_play_mux_enabled`
  is host-side with no default in the filtered code — false is used and is
  flagged as a desktop choice, not a recovered default).
- **AvailabilityChecker** is ported from the decompiled class:
  `GET https://misc.api.thejeu.com/availability`, verdict =
  `(status != 418)` for any completed response, **418 records no verdict**
  (log + reschedule), transport failure records no verdict, and
  `isAvailable` is **fail-open** (no verdict ⇒ the caller's default, true
  for the desktop no-arg equivalent). Backoff is exposed as the pure
  `backoffDelaySeconds(attempt)`: factor starts at 1 and doubles per
  reschedule, capped at `MAX_DELAY_IN_SECONDS = 512` (delays 2, 4, 8, …,
  512). The original's Handler-driven retry loop and its
  telephony/device-id query params have no desktop equivalent and are not
  fabricated; a host schedules retries itself.

### Plugin loader (`platform/PluginLoader.kt`, §1.2) — DELIBERATE HARDENING

- **The original loads downloadable plugin APKs via `DexClassLoader` with
  ZERO signature verification** — no PackageManager signature check, no
  certificate comparison, no hash before loading (RE §1.2). **That gap is
  deliberately NOT replicated.**
- Desktop equivalent: `SiteExtractor` implementations are loaded from
  plugin JARs via a per-plugin, closable `URLClassLoader`. Discovery is by
  the JAR manifest attribute `Snaptube-Plugin-Class` naming the
  implementation class (public no-arg constructor). Verification is
  **mandatory, with no bypass flag**: the JAR is opened with
  `JarFile(file, verify = true)`, every entry is fully read (triggering
  digest verification) and must be signed, all entries must share one
  signer-certificate set, and every signer's SHA-256 fingerprint must be
  in the loader's pinned `trustedCertSha256` set. Unsigned JARs, untrusted
  or mixed signers, and a missing manifest attribute all fail with
  `PluginVerificationException` before any plugin class loads. The loader
  KDoc states exactly what is/isn't covered (signature files and directory
  entries are exempt from the per-entry cert requirement; pinning replaces
  PKI trust, so expiry/revocation are not checked; a verified plugin still
  runs with app privileges — verification authenticates, it does not
  sandbox). Loaded extractors are returned to the caller, which registers
  them into `ExtractorRegistry`; the loader never mutates the registry.

## Wave K4a — SABR Square Wire layer (`extractor/sabr/wire/`)

### Hand-written codecs decision

The 59 SABR messages (46 top-level + 13 nested, ~313 fields,
EXTRACTOR-RE.md §5.1) are implemented as hand-written Kotlin data classes
in `com.snaptube.desktop.extractor.sabr.wire`, one `encode(): ByteArray` +
companion `decode(ByteArray)` per message, over a minimal in-repo
protobuf wire runtime (`WireCodec.kt`: varint, zigzag sint32/sint64,
fixed32/fixed64 float/double, length-delimited bytes/string/message, tag
read/write, unknown-field skipping with preservation). **No Square Wire
runtime dependency was added** (build.gradle.kts untouched). Justification:
the schema is transcribed as data classes, and the wire format Square Wire
implements is the standard protobuf encoding — a runtime dependency would
buy nothing but its generated-code model, which we reproduce directly.
The bytes are pinned by hand-built golden fixtures in
`SabrWireCodecTests.kt` (literal byte arrays derived from the wire format
by hand, with the derivation in comments — never produced by calling the
encoder under test).

### Rules (also stated in the package header)

- **PROTO_2 semantics:** every singular field is nullable so presence is
  preserved; encode omits null fields; repeated fields default to empty.
  Fields encode in ascending tag order, as the original adapters do.
  Fields the original marks REQUIRED are modelled nullable too — a missing
  required field decodes as null instead of throwing (Square Wire's decode
  is equally lenient; its builders throw only on explicit build checks we
  do not reproduce).
- **Unknown fields** are preserved verbatim per message as
  `unknownFields: ByteArray` (raw tag + value bytes, appended on encode),
  mirroring Square Wire's `unknownFields` ByteString, so decode → encode
  round-trips unknown data byte-exact. `equals`/`hashCode` compare
  `unknownFields` and all BYTES fields by content (a plain Kotlin data
  class would compare ByteArrays by reference).
- **Unknown enum values (aligned in Wave K7-A2):** through Wave K6 an
  unknown enum value decoded to a null field and was dropped on
  re-encode. The original PRESERVES unknown enum values (RE phase-3
  E8, Square Wire semantics), and since K7 the port does too: the
  field still decodes to null, but the raw field bytes are diverted
  into `unknownFields` and re-emitted verbatim on encode, so
  decode → encode is lossless. In the one packed repeated enum field
  (`DataParams.selectStreamTypes`) an unknown packed element is
  re-emitted as an unpacked element (wire-equivalent). Fixture tests
  prove preservation for singular, repeated-unpacked and
  repeated-packed forms.
- **Packed vs unpacked:** checked against the decompiled adapters — no
  adapter in the proto set uses a packed encoding; every repeated field
  is written with `ProtoAdapter.asRepeated()` (unpacked), including the
  two repeated-INT32 cases called out during the wave
  (`StreamerContext.unsent_sabr_contexts`,
  `SabrContextSendingPolicy.start/stop/discard_policy`) and the repeated
  enum `DataParams.selectStreamTypes`. Our encoder therefore emits
  unpacked, and our decoder accepts BOTH packed and unpacked forms for
  repeated numeric/enum fields (pinned by tests).
- **UMP varint** (`UmpVarint.kt`, §7.1): the custom `sqb` framing varint
  is implemented exactly (1–4 byte little-endian-style branches chosen by
  the first byte's leading bits; 5-byte branch = big-endian shift loop
  over all 5 bytes with Int wrap). Encoder asymmetry, documented in the
  file: values in [268435456, 0xF0000000) cannot be represented (above the
  4-byte maximum, and their top byte would be < 240 so the decoder would
  not select the 5-byte branch) and `encode` throws
  `IllegalArgumentException` for them; the 5-byte form is emitted only
  for negative Ints down to -268435456. In practice this port only
  decodes server streams — UMP framing is never encoded by the client —
  so the encoder exists for tests/fixtures.
- **Types resolved from the adapters where §5.1 is silent or abbreviated:**
  `ClientAbrState.last_manual_direction` (tag 14) is the schema's only
  SINT32 (there is no SINT64 anywhere); `MediaHeader.header_id` is
  UINT32 and its `lmt`/`start_data_range` are UINT64;
  `OnesieHeader.last_modified` is UINT64 while
  `expected_media_size_bytes` is signed INT64; `GLDeviceInfo` nests under
  `StreamerContext` (adapter `StreamerContext$GLDeviceInfo`), not under
  `ClientInfo`; enum constant names use the adapters' full prefixed forms
  (`NETWORK_METERED_STATE_*`, `VIDEO_QUALITY_SETTING_*`,
  `ONESIE_REQUEST_TARGET_*`) where §5.1/§5.2 abbreviate them.

### Fixture-proven vs live-unproven boundary

Everything in this wave is **fixture-proven only**: the golden fixtures
are hand-built from the spec and the decompiled adapters — **no server
bytes were captured**. Byte-level interop with a real SABR server (a live
`VideoPlaybackAbrRequest` POST answered by googlevideo, UMP part streams
decoded end-to-end) remains **live-unproven**, as does everything above
this layer (UMP part dispatch §7.2, the request/retry ladder §5.3), which
is later K4 work. The Onesie messages are schema carriers only — no
encryption implementation exists here, exactly as in the original sources
in scope (§5.2).

---

## Wave K4b — UMP transport: stream reader, session state, request loop

Ports the behavioural layer above the K4a wire codecs, in package
`com.snaptube.desktop.extractor.sabr` (the wire subpackage is untouched):

- **`UmpStreamReader.kt`** — `sqb` + `bqa`: an internal buffered reader
  (initial buffer 65536, compaction on fill, growth to
  max(2×current, used+need)) with peek/ensure/consume and bqa's EOF
  behaviour; `readVarint()` with `sqb.b()` semantics (-1 on
  EOF/insufficient, decoding delegated to K4a's `UmpVarint` so the two
  cannot drift); `readParts` implementing `sqb.a` (empty-payload parts
  emitted, truncated tail dropped silently). `UmpPart` is the `j28`
  equivalent (type + payload; length is `payload.size`).
- **`SabrState.kt`** — `ln6` as `MediaHeader.startMsComputed()` /
  `durationMsComputed()` (direct field, else (time_range value /
  timescale) × 1000 with integer division first, any failure → 0);
  `MediaBlock` (`go6`) + `MediaBlockReader` (`ho6`, remaining =
  contentLength − consumed, header-authoritative, cross-chunk
  read/skip); `ConsumedRange` (`fq1`, exact §8.1 semantics);
  `FormatState` (`b75`: pending blocks by headerId, sorted+merged
  consumed ranges, promotion, `bufferedRanges()` projection,
  `hasLastSequence()`, `isVideo()` = mimeType contains "video");
  `UmpSessionState` (`xrb`: all 11 dispatch handlers of §7.2, the
  format/context/pending-header state, per-response and full resets,
  request projections); `UmpResponseSummary` (`xi9`);
  `UmpException` (IOException + errorCode, original constructors).
- **`UmpRequestHelper.kt`** — the §5.3 session loop as a suspend
  `run()`: request build (ClientAbrState, selected/buffered/context
  projections, base64 ustreamer config + PO token), URL
  `&cver=…&rn=counter++`, the round loop (≤10 rounds, server backoff
  slept per round), the empty-response protectCode ladder (3 → refresh;
  2 → refresh + backoff/500 ms floor; redirect-or-active-contexts →
  retry; else -10), refresh cap 5 → -11, pre-emptive refresh on
  non-empty protect 2/3 (failures logged only), outer transport retry
  ≤2 with 500/1000 ms backoff (-11 exempt), progress arithmetic
  (t/u/Y), the stall ladder (-12/-14, coverage finish), completion,
  cancellation (-7) and error normalisation (-100 root cause). All
  error-message format strings reproduce the original's, including the
  fullwidth commas in the -10 messages.

### Seams (K4c plugs in behind these)

- `SabrTransport.post(url, headers, body): InputStream` — the HTTP
  seam. The original sends the body via the host-app bridge as base64
  (data-encode-type 2, use_host_app_request=TRUE); the desktop seam
  sends raw bytes with the same five headers (Content-Length is left
  to the transport) — the same wire outcome at the server.
- `SabrPoTokenCallback.refreshPoToken(bypassCache): String?` — the
  GVS PO-token source (youtube/ump/a.java's callback role).
- `SabrSleeper.sleep(ms)` — every wait in the ladder (round backoff,
  500 ms floor, transport-retry backoff) goes through it; default is
  the kotlinx `delay`. Tests fake all three seams: no network, no
  real sleeping.

### Interpretations the decompile forced (with evidence)

1. **Helper constructor's 5th argument.** The task brief names it
   `videoId`, but §7.5 + the data source's `l()` call show the
   original passes `esb.g()` there — the `pot` URI parameter, i.e.
   the *initial GVS PO token*, stored in the helper's token field.
   The port keeps a stored `videoId` parameter (unused by the loop,
   as no video id is used by the original loop) and takes the token
   as `initialPoToken`.
2. **`b75.o()` overflow constant.** Overflow returns
   `com.google.protobuf.h0.READ_DONE` in b75.java; that class is
   outside the filtered set. The only value consistent with the
   `value > Int.MAX_VALUE` branch is `Int.MAX_VALUE`, so
   `clampToInt` clamps overflow to `Int.MAX_VALUE` (underflow is
   written out in b75.java as `Int.MIN_VALUE`). Pinned by a test with
   a 3 000 000 000 sequence number.
3. **Completion mode (`helper.t`, setter `W()`).** No caller exists
   in the filtered data source, so in the shipped original the flag
   stays false: completion is `xi9.g()` alone, `F()` is `xi9.f()`,
   and `D()` only attempts progress (the stall ladder is inert).
   The port defaults it false the same way and exposes
   `setCompletionMode(true)` (the `W()` seam), which enables the
   decompiled full behaviour: coverage-based completion, the
   completion-mode `F()` test, and the -12/-14 stall ladder. The
   stall test runs with it enabled.
4. **Terminal-error delivery.** The original `call()` runs on an
   executor and delivers the normalised error ONLY via the listener
   callback, returning null. The suspend port delivers the same
   normalised `UmpException` to `listener.onError` once AND throws
   it, so coroutine callers cannot miss it.
5. **Cancel-before-run.** The original returns silently if the
   cancel flag is already set at `call()` entry (the -7 arises there
   only from interrupting the worker thread). The port raises
   `UmpException(-7)` at entry instead, per the wave spec; a cancel
   observed mid-parse follows the original exactly
   (InterruptedIOException from the part callback → normalised -7).
6. **Negative decoded UMP length.** `sqb.a`'s loop condition
   (`iB2 >= 0`) ends the loop on a negative length rather than
   emitting an empty part; only length 0 emits an empty part.
   `readParts` follows the decompile.
7. **`xi9.e()` on an empty format list** throws in the original (its
   list-last helper); `UmpResponseSummary.primaryFormat()` returns
   null there instead, with `isEmpty()` covering the case before any
   caller can observe the difference.
8. **`UmpException` cause type.** The original's (code, cause)
   constructor takes `Exception`; the port takes `Throwable` so the
   -5/-100 wrappers can carry any handler failure. No behavioural
   difference at any call site in scope.

### Fixture-proven vs live-unproven boundary

Everything in this wave is **fixture-proven only**: the tests build
UMP byte streams with K4a's `UmpVarint`/message encoders and drive
the reader, dispatcher and helper ladder against hand-scripted fake
transports — **no server bytes were captured, no live SABR session
has run**. Live-unproven: real googlevideo responses (part streams
with server-chosen field combinations), the actual protectCode
cadence, redirect behaviour, PO-token acceptance of the request
shape, and the K4c pieces that consume this layer (Ktor transport,
data source / media queueing, PO-token minting).

## Wave K4c — SABR playback source + integration (2026-12-02)

Full agent notes: git history (docs/K4C-NOTES.md, merged here in
summary). SabrDescriptor (vi9 JSON port, §8.1 keys, optString ""
semantics preserved) + SabrUrl (esb port: baseUrl strips only __sabr
and pot; audioFormatId; streamTypes) in extractor/sabr/.
SabrPlaybackDataSource: §5.3-faithful port — queue capacity 10,
seen-sequence dedup, blocking enqueue, 20 s read timeout as the
constructor parameter readTimeoutMs (the one deliberate
configurability divergence), both read() quirks reproduced (ignored
block-copy return; seek-at-block-end fall-through), exact error
messages, SabrPlaybackTerminalException with the original's ErrorInfo
regexes. KtorSabrTransport over the existing Ktor client.
Model/parser: FormatOption.sabrLastModified/sabrXtags and
ExtractedMediaInfo.sabrUstreamerConfig populated from the player
response (§2.3 paths verified in Parser.java).
SabrFormatStrategy: resolve() = the original's decision table —
dispatch = host force flag OR (client useSabrLink AND host SABR
support); the two host values have no desktop carrier and are
YouTubeExtractor constructor parameters defaulting to false (the
original's defaults), so the desktop default strategy is DISABLED.
POT finding: the original appends pot= AFTER conversion, to every
format URL — the desktop appendPot GVS step already does exactly
this, so SABR URLs get their pot= from the existing step (which is
what esb.g() reads back). Desktop ordering divergence (documented in
code): filter at the original position, convert AFTER decipher
(the desktop decipherer rebuilds URLs from the cipher base and would
discard a pre-written SABR URL). Unrecovered pieces replaced by
documented desktop equivalents: wj6.i() eligibility (numeric itag +
known codec), oi9.d pairing (VideoAudioMuxPairing reuse), truncated /
OTF tests inert (no desktop signal).
DownloadManager: native branch dispatches on __sabr= to
executeSabrDownload (data source downloadTo, paired-audio SABR or
MtDownloader, existing ffmpeg mux; container fixed mp4; PO-token
refresh callback returns null — no provider in reach — so a protect
refresh fails as the original's -11 "refresh poToken empty"; the
session's initial token is the URL's own pot=).
_original_track TODO: LEFT OPEN, precisely blocked — the original
signal is g3d.d(g3d.j(downloadUrl)) and neither o.g3d nor o.y3d was
ever in a filtered artifact set; the parser's audioTrack fields are
not a substitute and guessing a suffix rule would invent the
predicate. One targeted JADX pass over o/g3d + o/y3d unblocks it.
Tests: SabrPlaybackIntegrationTests, 22 fixture/fake-transport tests
(descriptor/URL round trips, scripted-UMP end-to-end reads, dedup,
SabrError terminal + ErrorInfo parsing, seek incl. fall-through,
timeout, unsupported itag, MockEngine transport, strategy at parser
level). LIVE-UNPROVEN: any real serverAbrStreamingUrl session.

## Wave K4d — Android actuals for the platform-bound seams (2026-12-02)

Per the user's platform-routing order (desktop-infeasible but
mobile-possible ⇒ real Android implementation). Full record:
docs/K4D-ANDROID.md. WebViewBridge moved verbatim into the new
:platform-seams JVM module (same package; the root app depends on
it). platform-android/ is a STANDALONE Gradle build (own settings +
wrapper; composite-includes platform-seams) — inside the root build,
four CI runs failed on AGP/Kotlin plugin-classpath conflicts, and
AGP 9's built-in Kotlin (2.2.0) additionally needs
-Xskip-metadata-version-check against the project's Kotlin 2.4.10
metadata; both facts are documented in the module's build files.
AndroidWebViewBridge: real android.webkit.WebView host (main-thread
marshalling, JS dispatcher with the providers' exact bridge method
names/arities, base.js request interception, "Uncaught" console
rule, close() teardown). AndroidPlayerPoTokenGenerator: the §2.5A
split — flags-11 Base64 container encoding implemented; the Google
device-side attestation stays an injectable PlayerPotDelegate
(never faked; null delegate ⇒ token-less, K3 PReq/PRec semantics).
23 JVM unit tests (dispatcher, encoding, eval unwrap, POT routing).
CI: the android-host job runs the module's own wrapper
(assembleDebug + testDebugUnitTest). Device behaviour (a real
WebView minting on a phone) remains UNPROVEN — no device run exists.

K4c fix rounds (CI): round 1 (run 46880449035) failed 3 of the 22 new
tests - a test-side race (the data-source session is launched async;
its URL assertion now runs after the reads), the Ktor transport
dropping Content-Type when the body defines none (production fix:
the content type now travels on the ByteArrayContent), and the
descriptor contentLength expectation: the desktop parser mux-adjusts
estimatedBytes for video-only formats (video + best-audio bytes), so
the descriptor carries the adjusted value (1200 in the fixture), not
the original's per-format clen (1000) - recorded deviation; the field
is informational for the data source and the SABR wire itself does
not depend on it. Test reports are now uploaded as a CI artifact on
failure (test-reports).

## Wave K4e — faithful closure of the K4c approximations (2026-12-02)

From the §8.2 RE pass (re-ci runs 46880497230 + 46881640361:
o/g3d, o/y3d, o/oi9, o/wj6, o/uj6, o/m9d, o/kj3, o/vqb + AudioTrack +
YoutubeCodec + Youtube.z/g0 all recovered verbatim). Full notes:
docs/K4E-NOTES.md.
- Codec table: YouTubeCodecInfo.sabrSupport added — isSabrSupport is
  the original enum's last constructor parameter; mechanically
  extracted for all 112 entries (zero ambiguity): 48 true.
- SabrFormatStrategy.isSabrEligible is now exactly wj6.i()
  (codec sabrSupport, tag-exact entry first). shouldDrop composes
  the g3d.g truncated test BEFORE shouldRemove (clen <
  (bitrate/8 * durationSec) * 0.1, all inputs > 0), gated by
  kj3.b()'s flag — remote-config
  "key.is_ytb_truncated_format_filter_enabled", default TRUE —
  wired as YouTubeExtractor's truncatedFilterEnabled parameter.
  Desktop mappings documented in code: clen := estimatedBytes (URL
  clen param only when the field is <= 0), bitrate := abrKbps*1000,
  duration := URL dur param (no per-format duration carrier),
  wj6.o veto := false (no carrier).
- Paired audio: oi9.d ported exactly (extractor/sabr/
  SabrPairedAudio.kt) replacing the VideoAudioMuxPairing reuse:
  SABR-supported audio candidates -> g3d.l subset (original-track
  else default-track, only when non-empty) -> webm-ness container
  match -> oi9.b keep (lastModified non-empty; not
  member-without-xtags) -> max by bitrate. FormatOption gained
  audioTrackMember/audioIsDefault/audioIsOriginal, populated by the
  parser per Parser.java (q = audioTrack JSON present, r =
  audioIsDefault, t = URL-xtags-derived original per g3d.i).
- _original_track CLOSED: extractor/OriginalTrackGraft.kt ports
  Youtube.z/g0/W with m9d.J/g3d.j/g3d.d in AudioTrackLogic (track
  type = the acont value inside the format URL's xtags parameter;
  "original" = AudioTrack.TYPE_ORIGINAL). Wired at all three
  extract() success paths; re-extracts go through the normal client
  sweep gates. TODO removed.
- Still documented-unfaithful (K4E-NOTES.md): ~~the g3d.p XTags-proto
  fallback for track type~~ **(ported in Wave K5 — see below)**,
  g3d.a/c audio-list reordering (no desktop carrier list), z()'s
  un4.t() host gate, cipher-format truncation inputs.
Tests: OriginalTrackAndPairingTests, 16 fixture/fake tests.
LIVE-UNPROVEN boundary unchanged.

## Wave K5 — closure of the independent audit's findings (2026-12-04)

Ordered by the user after the independent audit returned NOT-COMPLETE
(2026-12-02). The audit's own RE re-verification (snaptube-re-ci runs
46904653884–46906611417) is the evidence base for the corrections; the
two false premises it exposed are corrected in place above (Onesie
"infeasible", `o.l9d` "unrecovered") and in EXTRACTOR-RE §8.3/§8.4
(`wa0.a` is Base64, not hex).

- **§1.2 plugin system (was BLOCKER)** — `platform/PluginSystem.kt`:
  the original's `PluginId` registry (6 plugins with required-minimum
  versions: video_search_engine 1.4.72, site_extractor 2.24.504,
  ffmpeg 6.0.5, youtube-data-adapter 1.1.101, ad_infomobi 1.0.103,
  ad_ifc 1.0.0, with hot-swap/backup flags), `PluginInfoCache`
  min-version gate + cache admission, update manager (retry cap 3,
  status machine, FAILED terminal until reset), and hot-swap runtime
  (atomic active-version replacement, replaced handle closed). The
  existing pinned-certificate JAR loader remains the desktop loading
  mechanism — a deliberate hardening divergence (the original's load
  path verifies nothing; audit-confirmed). Inferred-and-flagged in
  code: the numeric-segment version comparator (the original's
  comparator class was outside the decompiled set), the phase names of
  the update status machine, and in-memory-only info cache (the
  original persists to SharedPreferences under `PLUGIN_INFO_<name>`;
  the storage key is modelled, persistence is a host concern).
  **K6 CORRECTION (re-audit, 2026-12-04):** three of those K5 claims
  were wrong — `o/ck8.java` WAS in the audit artifacts (the comparator
  and gate semantics are now ported exactly, Wave K6), FAILED is a
  per-attempt auto-retry event in the original (not terminal), and
  the info cache gained the host persistence seam the re-audit
  required (waiver rejected). See the Wave K6 section.
- **Onesie transport (was BLOCKER)** — `extractor/onesie/`:
  `Su7Crypto` (32-byte key split AES-128/HMAC, AES/CTR/NoPadding,
  fresh IV, encrypt-then-MAC over ciphertext‖IV, full HmacSHA256 tag,
  original exception messages), `Wa0ClientKeyCodec` (Base64 — the
  audit correction), `OnesieEndpointResolver` (tu7: exact redirector
  URL, tv_config onesieHotConfig, TTL default 300 s, 60 s safety
  margin), `UrbUmpReader` (urb's little-endian 5-byte varint branch
  kept divergent from sqb, as decompiled), `OnesieOrchestrator` (vu7:
  both wrapping modes, bridge POST shapes, response unwrap incl.
  gzip + status checks). The player API key is a constructor
  parameter (redacted in the source; never invented). Not wired into
  the YouTube client sweep — a host must supply key + bridge
  transport; the sweep records that honestly.
- **nsig + BotGuard parsers** — `o.l9d` ported (legacy-marker gate +
  8 patterns, character-verified against the recovered source),
  replacing the null resolver. `o.xf5.i` GenerateIT parser corrected:
  JSON array only, element 0 base64-variant-decoded and re-rendered as
  `new Uint8Array([...])`, element 1 = expiry; the previously invented
  `{"integrityToken": …}` object acceptance is removed. `o.xf5.h`
  Create parser added with positional-field semantics (not wired into
  the raw-body Create contract — documented in code).
  **K6 CORRECTION:** that non-wiring was a gap, not a design choice —
  the original's Create response always flows through `xf5.h` into
  `runBotGuard(data)`; Wave K6 wires it (see below). Also on `l9d`:
  its 8 patterns + markers are byte-identical to the recovered source
  and the resolver is wired, but the supplier chain (abstract
  `deobfuscation/a.c`, concrete `o.eg1`) is absent from all artifacts,
  so whether `l9d.b` IS the live supplier implementation (vs. a
  legacy-only path) is **unverified** — the K5 text asserted the
  port unconditionally.
- **GVS exception semantics** — the `runCatching{}.getOrNull()`
  swallow in `YouTubeExtractor` is gone: a `PoTokenException` fails
  that client attempt (surfaced as ERR_POTOKEN_EXTRACT_FAIL, the
  faithful equivalent of the original's ExtractException(24)); only a
  null return yields token-less success. GVS POT is also no longer
  appended for live/post-live-DVR streams (the original's exclusion),
  detected from the player response with the parser's own rule.
  **K6 CORRECTION:** the K5 exclusion was over-broad — the original's
  `Parser.addPoToken` gate is `isPostLiveDvr` ONLY (plain live streams
  DO get `pot=`); Wave K6 narrows the condition to match.
- **Corrected constants (audit RE-verified)** — client hosts
  YOUTUBEWEB_HTML_MOBILE + YOUTUBEAPI = `www.youtube.com`; codec
  recommendBitrate 144P family = 200 (8 entries), 240P family = 300
  (8 entries), HLS_720P_60FPS itag/tag = 300/"300"; breaker persisted
  load guard = last ladder element 6 h (was the 515-min sum); HLS
  explicit IV = the attribute string's raw UTF-8 bytes (was hex
  decode).
- **§3.2 host orchestration** — `AvailabilityChecker.checkAndWait`
  added and wired as an OPT-IN gate in `YtDlpService.extractInfo`
  (original message shape on unavailable; no checker = no gate, no
  phone-home). **DISCLOSED DEVIATION (superseded by Wave K7-B6):**
  the original ALWAYS gates — the desktop default-off opt-in diverged
  deliberately (no phone-home without host consent); since K7 the
  shipped service supplies the checker and the gate is ON by default,
  with the documented kill-switch
  `SNAPTUBE_AVAILABILITY_GATE=false`. The original's tracked-source
  condition for gating remains dropped (this service's source is
  never "player"); JS-cache warm-up exposed as
  `YtDlpService.preloadYouTubeJsCache()` (the original schedules it
  5 s after init; the scheduler itself landed in Wave K7-B5);
  `WebExtractFailureStore` (8-entry, one-shot drain) and
  `MovieVideoConfig` ported; `FacebookWebExtractor` registered
  (background-WebView seam — NOT_SUPPORTED without a host provider,
  falling back to yt-dlp exactly as a host without the capability
  behaves); page-scrape pseudo-clients + YOUTUBEAPI implemented as
  `PageScrapeClients`/`YouTubeApiClient` components and routed in the
  sweep when a host supplies them (default: recorded unavailable).
  The anti-piracy branch (§1.1) is NOT ported: it detects pirate
  copies of the original APK itself and has no desktop analogue
  (waiver candidate, flagged for the user).
- **§4.3 DashMpdException** — errno table 0–8 ported verbatim
  (`engine/DashMpdException.kt`); no DASH downloader exists in the
  recovered sources, so none was invented.
- **DataAdapter remainder (§3.1)** — remaining scraped settings
  fields, client-settings types + headers, web-API fallback selector,
  5-engine enumeration, PREF/cookie sanitiser, ForceRestrict
  interceptor, 20 MiB bounded cache.
- **g3d.p XTags fallback** — ported (URL-safe Base64 XTags decode;
  the item field shape reuses the KeyValuePair codec and is marked
  structural in code — the XTags message's field numbers were not in
  the recovered inventory).
- **Assorted minors** — ExtractionException message now carries the
  original's `"[<code>] <msg>"` format; `PageContext.sabrEnabled`
  dead field removed (SABR enablement lives in the extractor's host
  flags); UmpRequestHelper's empty catch now reports through a
  `swallowedErrorLog` seam; Android `shouldInterceptRequest` failures
  surface as HTTP 500 + a recorded `interceptorFailure` instead of
  silently proceeding with the unpatched page; ClientAbrState KDoc
  corrected to 46 fields; VideoInfo title rule (NFKC + 50-char
  truncation, §1.1) applied in the streaming parser (no feature-flag
  carrier exists on desktop, so truncation is unconditional — noted
  in code). The `expriation` wire key (§1.1) is not reproduced: the
  desktop ExtractResult equivalent is the typed
  `ExtractedMediaInfo` model with no JSON envelope (waiver candidate).
- **Test hardening** — inventory-derived byte fixtures for all 59
  Wire messages (50 new; derivation arithmetic in comments, produced
  with an independent encoder, not the codecs — the encoder script is
  committed at `tools/gen_fixtures.py` since K6; the fixture test
  header now states this provenance accurately); MtDownloader
  full + resume execution tests and HlsDownloader execution tests
  (MockEngine, incl. an AES-128 segment with sequence IV); Rhino
  end-to-end decipher tests (5 of 7 locator patterns execute
  end-to-end; pattern 1 is located but refused standalone by design,
  pattern 5 is shadowed by pattern 3 — both documented in the test
  file); breaker tests asserting literal durations incl. the
  corrected 6 h load-guard boundary. The pre-K5 GenerateIT test was
  updated to the corrected xf5.i semantics.

## Wave K6 — bounded closure of the re-audit's findings (2026-12-04)

The independent re-audit of K5 returned NOT-COMPLETE with 4 MAJOR
items. K6 closes them; a separate team spot-re-audits the touched
items only.

- **Plugin gate fidelity (§1.2, was MAJOR)** — `PluginSystem.kt`
  rewritten against `o/ck8.java` (which WAS in the audit artifacts;
  the K5 "outside the decompiled set" premise is retracted above):
  version compare ports `ck8.d` (string-equal segment advance,
  numeric compare of first differing pair, prefix rule by length
  signum — `"1.0" < "1.0.0"`, no zero-padding equality) and `ck8.y`
  requires first-segment string equality, so cross-major versions are
  REJECTED (min 6.0.5 vs offered 7.0.0 inadmissible). Cache admission
  ports `ck8.w` only: `supported=false` and below-min infos ARE
  admitted (the K5 test that enshrined the refusal inversion is
  replaced); `PluginInfo` gained `cpu_abi`/`size`, `supported` is
  nullable. The status model is now the original's `PluginStatus`
  (`a.z()`: NOT_INSTALLED/INSTALLED/NEED_UPGRADE/UNSUPPORTED) — the
  K5 invented lifecycle enums are deleted. FAILED is a per-attempt
  event with immediate auto-retry while the counter allows; the
  counter wraps 3→1 on new download initiation, is in-memory only,
  and there is NO `reset()`; `checkForUpdate` throws no longer touch
  the counter. Hot-swap is connected: `PluginLoader.loadNewestInto`
  routes loads through `PluginId.p()`'s gate (`PluginRuntime.
  tryLoadNewestVersion`); gate-closed ⇒ the JAR is never opened.
  Persistence seam added (re-audit rejected the waiver):
  `PluginInfoStore` (in-memory default + file store in the
  SharedPreferences role), Gson-compatible JSON under
  `PLUGIN_INFO_<name>`, read back on memory-miss and used for gate
  decisions when fetch fails. Flagged inferences (in code KDoc):
  host-supplied installed version (no desktop plugin-dir scan), the
  hand-rolled JSON codec's field order, the file-store layout.
- **xf5.h wiring (was MAJOR)** — `WebViewBridge` gains
  `runBotGuard(data)`: the Create response now always passes through
  `parseCreateResponse` (the xf5.h transform) and the transformed
  `data` is what the bridge hands to the page; an untransformable
  Create body fails the generator build — the raw body never reaches
  the page. Implemented in `UnavailableWebViewBridge`, the Android
  bridge, and the test fake. The "not wired by design" wording is
  gone.
- **GVS live gate (was MAJOR)** — exclusion narrowed to
  `isPostLiveDvr` ONLY, per the original's `Parser.addPoToken`
  (`uj6.y`); plain live streams get `pot=` again. Extractor-level
  tests cover all four cases (throw → client fails, null →
  token-less, live → appended, post-live-DVR → excluded).
- **§3.1 wiring (was MAJOR)** — `YouTubeDataAdapterClient.
  postInnertube` now uses the ported components in the original's
  order: `ScrapedClientSettings.headers()` (no more ad-hoc headers),
  `ForceRestrictInterceptor` on every InnerTube URL, the 20 MiB
  `BoundedAdapterCache` (consulted pre-POST, populated on success;
  the original's carrier is the OkHttp disk cache — the desktop seam
  sits in that position), `WebApiFallbackSelector` (country
  short-circuit seam + throwable fallback decision using the
  sanitiser's login check). NOT wired, with evidence recorded in
  code: the API-adapter leg itself (no protobuf BrowseResponseV2
  adapter exists in the desktop tree — the selector decides and the
  host-supplied `apiFallback` seam engages; default rethrows, as
  before), PREF sanitiser entry points (they run in the original's
  cookie-jar layer; this client owns no cookie store), and the
  5-engine dispatch (only the enumeration was ever ported; the
  original's dispatch sits in a proxy class with no desktop call
  site).
- **Small corrections** — MovieVideoConfig predicate ported from
  `data/a.java` (strict `>`, 600 s default, title-only keywords,
  isYoutube + format-is-video gates; the boundary test corrected);
  Onesie TV headers are now `tu7.c()` verbatim — the K5 PlayStation
  UA literal was INVENTED and is replaced by the real one, `Sec-GPC:
  1` added, header order/casing corrected; decoder strictness aligned
  (Okio-equivalent decoding for Okio-decoded fields, wa0 whitespace
  tolerance, MIME/Okio semantics on the videoId path), `tu7` edges
  (TTL-0 → 300 s default, anti-hijack prefix strip, redirector/URL
  error shapes), `vu7` two-level error wrapping; availability gate
  error no longer uses the invented ERR_NETWORK numeric — it throws
  NOT_SUPPORTED with the original's `"Code:…"` message (the desktop
  merged `ExtractionException` still requires a code argument, so
  ERR_UNKNOWN/0 stands in for the original's code-less exception —
  flagged here for the spot re-audit); YOUTUBEAPI is in the default
  sweep candidate list and supplied-component failures are recorded
  as failures, not "unavailable"; registry routing in
  `YtDlpService.extractInfo` is host-match based (`find(url) !=
  null`), so FacebookWebExtractor is reachable (NOT_SUPPORTED →
  yt-dlp fall-through), matching the original's host dispatch.
- **Housekeeping** — `tools/gen_fixtures.py` committed (the K5
  builders' independent encoder); the SABR fixture test header now
  states provenance accurately; the pattern-5 wording is corrected
  everywhere (P5 is P3's c-specialisation with different strings,
  shadowed because P3 matches a superset first — NOT a verbatim
  duplicate); direct l9d resolver unit tests added (gate + all 8
  patterns); HLS explicit-IV execution test added (raw UTF-8 IV
  attribute, deliberately non-hex string).

## Wave K7 — RE follow-ups, PARTIAL-tier wiring, phase-3/4 alignments

Ordered 2026-12-05 ("implement properly everything that still hasn't
been done"). Sources: RE phase-1 doc 04 (A3 closure), phase-3 E8,
phase-4 doc 27, and the parity matrix's PARTIAL tier. All items below
describe the shipped code on `main` after this wave.

### A1 — the nsig supplier chain is settled and implemented

The phase-1 recovery (doc 04 §2/§3) established the real chain:
`eg1` (orchestrator) → `znc` (WebView decipher, `YoutubeJavaScript:
decipher`) → `vd7` (template decipher via `l9d`) → `iz1`
(DlpNFunctionNameResolver) → `t2d` (DescrambleNSig). The K2/K5-era
caveat ("whether `l9d.b` IS the live supplier is unresolved") is
**settled**: `l9d.b` is the name resolver of the vd7 TEMPLATE leg
only — it is not the chain's entry point and not the live supplier of
first resort. The port now models the chain in
`PlayerJsManager.decipherNParam` / `extractor/NsigChain.kt`:

- **znc (WebView leg):** not runnable on desktop (no WebView host) —
  the same host-absence as the PO minters; the chain proceeds to the
  template leg, which is the original's own next step on failure.
  **Superseded by Wave K8.2:** the leg is now fully implemented and
  runs first through a decipher-bridge seam (see the K8.2 section);
  only the bridge is absent on desktop.
- **vd7 (template leg):** parts are extracted from the player JS by
  the ported FunctionExtractor machinery and assembled with the
  **ne8 preamble** (`Ne8Preamble`: `ne8.a`'s named split-variable
  pattern, `ne8.d`'s preamble-prepend + guard-strip assembly) — this
  replaces the K6-era "verbatim definition only" assembly. The leg's
  function NAME still comes from `l9d.b`
  (`PatternNFunctionNameResolver`), byte-identical in that role.
  Modelling note (corrected for precision in Wave K7.1, per the spot
  re-audit): the port's template legs do NOT port `ne8.d`/`l9d.a`
  source extraction. They assemble function parts via the existing
  FunctionExtractor rather than porting `ne8.d`/`l9d.a` source
  extraction; `l9d.a`'s player-state candidate step has no ported
  counterpart (the port has no Android player-state object). The
  equivalence scope is exactly the single-parameter guard shape:
  the guard-strip assembly is equivalent for the single-parameter
  functions that guard shape occurs in, and no broader equivalence
  is claimed. **Superseded by Wave K8.2:** the template legs now run
  the recovered `a.a()` pipeline shape (name → `l9d.a` candidate →
  FunctionExtractor parts over the candidate → `ne8.d`), and
  `ne8.d`'s guard strip now quotes `funcParts[0]` verbatim as the
  source does; see the K8.2 section.
- **iz1 leg:** `DlpNFunctionNameResolver` — `f()` (legacy-marker
  gated candidate scan), `h()` (the D/E/F player patterns, SDK≥26
  branch taken unconditionally on desktop), `g()` = f-then-h with
  the source's failure wrap.
- **t2d leg:** `DescrambleNSig.extractScript` builds the
  `descramble_nsig` function from the player's split/join body.
- Chain semantics are eg1's: first non-empty result wins (and is
  cached on the player state); the first failure is remembered and
  rethrown (wrapped "deobfuscated fail") only when every leg fails;
  all-empty throws "can not deobfuscate param". The pre-K7
  cached-script fast path is retained.

### A2 — SABR unknown-enum preservation

See the corrected K4a paragraph above: unknown enum values are now
preserved through `unknownFields` in all 15 singular decode sites
plus the packed/unpacked repeated site in `DataParams`, with
fixture tests (`SabrWireCodecTests.unknownEnumValueIsPreserved*`).

### A3 — mtdownload resume-file shape

See the corrected §4.1 note above: bare-array writes, tolerant
one-time read of the legacy object shape, probe-based total for
bare-array resumes. Tests: `DownloaderExecutionTests` (legacy-shape
resume + new bare-array resume).

### B — the PARTIAL tier is wired into the shipped app flow

- **B1 (PO providers):** `YtDlpService` constructs the provider by
  default: `PoTokenProviders.webViewProvider(...)` (BotGuard +
  BaseJsPatch sharing the host breaker store) behind
  `CachingPlayerPoTokenProvider`. Desktop mint still honestly fails
  `webview_unsupported` (no WebView host); wiring, caches and the
  breaker are live.
- **B2 (Onesie):** `YouTubeExtractor` takes an optional
  `OnesieOrchestrator`; `YtDlpService` builds one when an API key is
  configured (`SNAPTUBE_ONESIE_API_KEY` env or constructor) with
  Ktor GET/POST transports, and the sweep's Onesie clients then run
  the real vu7 request through `finishAttempt`. Unconfigured ⇒ the
  sweep records the precise "transport not wired" reason, as before.
- **B3 (plugin system):** the service supplies
  `PluginInfoCache(FilePluginInfoStore(<appData>/plugin-info))`
  (`PLUGIN_INFO_<name>` keys — gate decisions survive restarts) and
  exposes `loadNewestPlugin(...)`, which routes through
  `PluginLoader.loadNewestInto` and registers a successfully loaded
  plugin's extractor into the live registry
  (`ExtractorRegistry.register`, consulted before built-ins).
- **B4 (page-scrape + YOUTUBEAPI):** the shipped YouTubeExtractor is
  built with real defaults — `PageScrapeClients` over a Ktor fetcher
  and a `YouTubeApiClient` (host-gated by
  `SNAPTUBE_YOUTUBEAPI_ENABLED`, default off; its fetcher is a null
  seam until a host supplies Google API credentials, so attempts
  record real failures, never "unavailable").
- **B5 (host orchestration):** `YtDlpService.startPreloadScheduler()`
  runs `preloadYouTubeJsCache()` ≈5 s after init (started from
  `Main.kt` at startup); `WebExtractFailureStore` is drained at the
  format-picker failure point in `Main.kt` (the
  ChooseFormatViewModel position) and the drained failure is
  surfaced with the extraction error; `MovieVideoConfig.isMovie`
  has its real caller in `ui/components/FormatPickerDialog.kt`
  (movie badge on the header when the selected format classifies
  the video as a movie) — not in `Main.kt`; only the failure-store
  drain is. (Attribution corrected in Wave K8.5 per the K8.4
  re-score's minor doc finding.)
- **B6 (availability gate):** the shipped service always supplies
  `AvailabilityChecker` and the gate is ON by default, as in the
  original; the documented host kill-switch is
  `SNAPTUBE_AVAILABILITY_GATE=false` (or the constructor flag).
- **B7 (Facebook):** `extractInfo` supplies the background-web flag
  from app configuration (`SNAPTUBE_FACEBOOK_BG_WEB=true` env or
  constructor) as the `is_extract_background_web_enabled` page
  extra, and the registry's Facebook extractor is built with the
  host-supplied `BackgroundWebExtractProvider` when one is provided.
- **B8 (breaker persistence):** the shipped breaker store is
  `FilePoTokenBreakerStore(<appData>/po-token-breaker.state)`,
  shared by both minters (previously BaseJsPatch silently used a
  fresh in-memory store inside the factory — fixed).
- **B9 (§3.1 remainder):** `DataEngineDispatch.engineFor` gives
  `DataEngineKind` real dispatch from the request's pinned
  `ClientSettingsType` (CHART→CHART, MOBILE*→MOBILE,
  DESKTOP*→WEB), recorded as `lastServedEngine` on every
  `postInnertube` at the original's proxy position. Stated limits:
  the port has ONE adapter implementation, so engines differ by the
  pinned settings a request carries, not by separate code paths;
  COMMON/POST are never selected (no pinned type for them exists in
  the recovered evidence). `PrefCookieSanitizer` is wired at
  `InnertubeClient.readCookieHeader` — the desktop analogue of the
  original's `YouTubeCookieJar.loadForRequest` call site: the PREF
  cookie synthesised from a host cookie file is sanitised with
  `clearCountrySetting(removePrefParams(value))` (composition order
  is the port's choice; both functions are the original's verbatim).

### C — phase-3/4 evidence alignments

- **C1 (getpo chain, doc 27):** the player-POT leg in
  `YouTubeExtractor.finishAttempt` is aligned point-by-point:
  the host pref gate (`key.is_po_token_enabled`, default true) as
  the `playerPotEnabled` seam; pre-mint rejections (logged-in →
  code 24 "login not support player pot"; empty visitorData →
  code 24) before any mint; provider-null treated exactly like a
  generator null-return (fatal-if-required / skip-if-recommended);
  no retry/fallback in the leg. The token lands in
  `serviceIntegrityDimensions.poToken` (unchanged, distinct from
  the GVS `?pot=` leg). Per-visitorData caching is supplied by
  `CachingPlayerPoTokenProvider` (successful mints only; expiry
  `max(5 min, (PotResponse.time − 1800) s)` with the recovered
  7200 s default ⇒ 90 min). Table check owed by doc 27 is recorded:
  the port's 32-client table has `playerPotRecommended=true` for
  zero clients and only ONESIE_ANDROID_X86 `playerPotRequired=true`
  — the gate expression is faithful; the per-client values remain
  as recovered in EXTRACTOR-RE §2 and are not independently
  re-verified here.
- **C2 (proto v2, doc 27):** FINDING — the port does not model
  `AlbumList`, `SongList` or `ListPageResponse` anywhere (no
  wandoujia-em proto models exist in the codebase; repo-wide search
  is empty). Nothing to align. The v2 types are recorded here for
  any future modelling: `AlbumList.nextOffset` int32,
  `SongList.nextOffset` int32, `ListPageResponse.clear` bool
  (`ListPageResponse.nextOffset` stays string).
- **C3 (feedback host, doc 27):** FINDING — no feedback client
  exists in the port (no Zendesk/ticket surface at all), so there
  is no host selection to align. The recovered mechanism is
  recorded for any future implementation: `o.pdd.c()` returns the
  literal pair `https://api.thejeu.com` (default) vs
  `https://staging.api.snappea.com`, chosen by a LOCAL
  SharedPreferences flag (file `com.snaptube.premium`, key `"api"`,
  default `"online"`) — it is NOT remote-config-driven. (Do not
  confuse with OnlineConfig's unrelated staging host.)

## Wave K7.1 — closure of the K7 spot re-audit (PASS-WITH-NOTES)

The independent spot re-audit of K7 returned PASS-WITH-NOTES with
1 MAJOR + MINORs. Each finding and its closure:

- **B3 MAJOR — plugin loading had no live caller: CLOSED.**
  `YtDlpService.loadNewestPlugin(...)` existed but nothing in the
  shipped flow invoked it. `YtDlpService.loadStartupPlugins()` is
  now the real app-flow caller, invoked from `Main.kt` at app
  startup (the PluginProvider.init position — the original loads
  its plugins during app/provider init, so a startup call is the
  honest desktop equivalent of the original's flow). Convention
  (desktop modelling): every `*.jar` in the configured plugin
  directory (`SNAPTUBE_PLUGIN_DIR`) named
  `<pluginName>--<version>.jar` is loaded through
  `PluginLoader.loadNewestInto`; successfully loaded plugins are
  registered into the live registry by `loadNewestPlugin`, and
  EVERY failure (unparseable name, unknown plugin, no pinned
  signer configured via `SNAPTUBE_PLUGIN_TRUSTED_CERT_SHA256`,
  gate closed, verification failure) is recorded in the returned
  `PluginStartupReport` and in `YtDlpService.pluginLoadFailures` —
  never swallowed silently. No directory configured ⇒ no-op (the
  desktop has no plugin download channel, so none is invented).
  Service-level test: `K71ClosureTests.startupPluginLoadReaches
  RegistryThroughService` (signed JAR → live registry + runtime)
  plus the recorded-failure and no-op cases.
- **Stale KDocs: CORRECTED.** The `PoTokenProviders` factory
  comment (was: "nothing in the app calls it by default…
  YtDlpService is deliberately left untouched" — false since
  K7-B1) and the `WebExtractFailureStore` comment (was: picker
  wiring is "a host decision" — wired since K7-B5) now describe
  the shipped wiring. The same sweep corrected
  `AvailabilityChecker`'s "OPT-IN / nothing in the app constructs
  this" header (wired ON since K7-B6) and `YouTubeExtractor`'s
  page-scrape "Null (the desktop default)" comment (real defaults
  supplied since K7-B4) and its POT-switch comment (supplied since
  this wave, below).
- **Test pins for inspection-only branches: ADDED**
  (`K71ClosureTests`, plus the C1 refactor below):
  (a) eg1 all-empty branch ("can not deobfuscate param") and
  first-failure-rethrow branch (a `PlayerJsException` first failure
  is rethrown verbatim; a non-`PlayerJsException` first failure is
  wrapped as "deobfuscated fail");
  (b) the availability kill-switch: with the gate flag false in the
  shipped construction, `extractInfo` never consults the checker
  (counting-checker pin), plus the env-parsing pin
  (`availabilityGateEnabledFromEnv`);
  (c) C1 recommended-POT skip: provider-null mint + recommended ⇒
  skip and proceed token-less (also throwing-mint and logged-in
  variants), with the required-client fatal contrast. NOTE: the
  recovered table has zero `playerPotRecommended=true` clients, so
  no real config reaches this branch through the sweep; the pin is
  at the flag level of the extracted decision function
  (`YouTubeExtractor.obtainPlayerPot(required, recommended, …)`),
  which the config-level entry delegates to — that is the level
  the design honestly exposes;
  (d) breaker TRIP persistence: 3 MINT failures trip
  FAIL_LIMIT in one `PoTokenFailureBreaker`, and a FRESH breaker
  over a FRESH `FilePoTokenBreakerStore` on the same file is
  tripped, reports `Trip.FAIL_LIMIT`, and throws
  `breaker_fail_limit` from `checkAllowed()` (the K7 pin covered
  only the raw state string);
  (e) the 90-minute POT cache expiry: `CachingPlayerPoTokenProvider`
  already admitted a controllable `clock`; the pin drives it —
  `EXPIRY_MILLIS` = 5 400 000, a call 1 ms before expiry is a
  cache hit, a call exactly at expiry re-mints;
  (f) B9 call-site integration: `YouTubeDataAdapterClient.browse`
  through the real MockEngine client path records
  `lastServedEngine == WEB` (DESKTOP settings), starting from null
  — not only the `DataEngineDispatch` unit mapping.
- **C1 POT pref gate reachable in the shipped binary: CLOSED.**
  The gate was a `YouTubeExtractor` constructor seam
  `YtDlpService` never passed (shipped flow always default-true).
  `YtDlpService` now holds `playerPotEnabled` from app
  configuration — `SNAPTUBE_PO_TOKEN_ENABLED`, the same pattern as
  the other `SNAPTUBE_*` flags, only the literal `false` disables,
  default true — and passes it into the extractor construction.
- **A1 doc precision: CORRECTED** (see the amended modelling note
  in the Wave K7-A1 section above): the template legs assemble
  function parts via the existing FunctionExtractor rather than
  porting `ne8.d`/`l9d.a` source extraction; equivalence scope is
  the single-parameter guard shape.
- **B5 stale failure record: CLOSED.** `WebExtractFailureStore`
  now has consume/clear semantics matching the record's purpose:
  `drain` was already one-shot (a surfaced record is consumed);
  K7.1 adds `clearFor(url)`, and `YtDlpService.extractInfo` calls
  it on EVERY successful extraction for that URL (native success,
  yt-dlp success, and the direct-stream fallback success), so a
  record drained at the picker can no longer surface after a
  later attempt for the same URL succeeded. Per-URL keying is the
  store's own keying, so the clear is exact — no residual.
- **Root pattern — deliberate shipped construction:** `Main.kt`
  no longer relies on a bare `YtDlpService()`: it passes
  `appDataDir = AppPaths.appDataDir` explicitly (the value the app
  genuinely holds, honoring `SNAPTUBE_APP_DATA_DIR`). The other
  host seams (availability gate, POT pref, Onesie key, Facebook
  background-web flag, YouTube-API flag, plugin dir + pinned
  signers, breaker/plugin-info paths under the app-data dir) are
  supplied inside the service from the app's only config layer —
  the `SNAPTUBE_*` environment flags — with the originals'
  defaults. What remains defaulted, and why: the HTTP client
  (no app-level client exists to share), the WebView bridge
  (desktop has no WebView host — minting honestly fails
  `webview_unsupported`), the Facebook background-web provider
  (same host absence), and the Onesie orchestrator when no API
  key is configured (no key exists in the codebase to supply).
  No configuration the app does not have was invented.

## Wave K8.1 — the 13 other-site extractors (G1), the POT table check (G10), the real YOUTUBEAPI fetcher (G8)

Spec: `~/workspace/snaptube-re/full/03-other-site-extractors.md` (doc 03),
evidence under `evidence/A1/filtered/classes4/o/…`. All of G1/G10/G8
landed; per-item record below. The parity matrix is NOT re-scored in
this wave (the coordinator re-scores at program end).

### G1 — registry and framework

- **Registry order (PluginProvider, doc 03 §3)** is now the shipped
  order, assembled by `OtherSiteRegistryFactory.build(...)` and used
  by `YtDlpService.buildDefaultRegistry()`: Youtube, Facebook,
  TikTok (c8b), LOCAL_BUNDLE (jw5), [meta-search gate] Shazam (h3a),
  Spotify (zka), Deezer (f52), Tidal (z7b), YoVideo (h1d), SnapTube
  domains (yca), VK (g0c), OK.ru (ps7), IndiaMoviePro (s65), Google
  video search (ef4), YMusic shim (c1d), share.google (ff4, wrapping
  the registry-so-far), sniffer carrier (tea), Twitter (pob),
  [movie/TV gate] d37(t27). Pinned by
  `K81OtherSiteExtractorTests.registryOrderMatchesPluginProvider`
  (gates off / both on / each independently).
- **`o.y9a` port** (`PatternSiteExtractor`): host patterns are
  FULL-match regexes against the URL host; path patterns full-match
  against path+query; null pattern lists ⇒ no match.
  `getInjectionCode`/`isJavaScriptControlled` delegate to the fh5
  model (below).
- **`o.o5c` port** (`LegacyAdapterExtractor`): PageContext extras are
  copied into the dispatch map and `enable_js_video_multi_parse` is
  added from a host-flag lambda (default false); malformed URIs fail
  code 1 `"wrong uri syntax"`; legacy `ExtractException` codes pass
  through (negatives clamp to 0) except an `IOException` cause ⇒
  code 14. jw5's variant remap (codes ≥ 100 and 12 preserved) is
  `remapBundleErrorCode`. Both remaps are unit-pinned.

### G1 — per-extractor record

- **TikTok (c8b) / Twitter (pob)** — the o5c pair, modelled
  faithfully to the recovered design: `SiteInjectCode.TIKTOK` /
  `TWITTER` + a legacy-engine delegate seam
  (`LegacyVideoExtractorDelegate`). Their rule tables
  (`videoextractor.impl.z` / `impl.a0`) are documented-unrecovered
  (doc 03 §6.2), so the shipped delegate is `AbsentLegacyDelegate`:
  it claims no hosts and its extract fails NOT_SUPPORTED with the
  reason recorded — no site rules or results were invented.
- **LOCAL_BUNDLE (jw5)** — y9a with null patterns, host/URL matching
  overridden to the legacy manager's rules behind
  `LegacyBundleDelegate` (shipped: absent, claims nothing — the
  bundled `impl.*` tables are likewise unrecovered, §6.2). The
  `g(ctx)` cookie-seed site list (animeflv.net/.one, animeyt.tv,
  pornhub.com, instagram.com, twitter.com, host exactly x.com) is
  modelled as `LocalBundleExtractor.needsCookieSeed`.
- **Shazam (h3a)** — REAL native leg: the amp discovery fetch
  `https://amp.shazam.com/discovery/v5/<lang>/SG/web/-/track/<id>`
  with the recovered headers (Dalvik UA, `Range: bytes=0-131071`,
  `Accept-Encoding: identity`), JSON item = title / `subtitle`
  (artist) / `share.image` (cover), kind `track_api`; then the
  page-meta worker (og: scrape, kind `document_meta`, og:title split
  at `:` then `-` per h3a.d); then the intent-extra worker.
- **Spotify (zka)** — REAL: page fetch with the
  `facebookexternalhit/1.1` UA and og:/music: meta parse (og:title
  with the "– Spotify" suffix cut, `music:musician_description` or
  the og:description segment before "·", og:image), oEmbed fallback
  (`open.spotify.com/oembed?url=…`), and the oEmbed worker's
  explicit `"show is unsupported"` (code 6).
- **Deezer (f52)** — REAL: `https://api.deezer.com<path>` per-type
  parse (track: contributors joined "," else artist.name, cover
  `album.cover`; album: `cover_medium`; artist: `name` +
  `picture_medium`; playlist: `creator.name` + `picture_medium`);
  `/show/` takes the page-scrape fallback; unmatched path code 28,
  empty API body code 6, unknown type code 6. MODELLING CHOICE:
  `link.deezer.com` `/s/…` short links are redirect-resolved by the
  original before dispatch; with no resolver supplied they take the
  page-scrape fallback here.
- **Tidal (z7b)** — REAL: per-type API URLs from z7b.e (upload →
  `https://api.tidal.com/v2/upload/open/items/shares/<id>` with no
  query; artist → `tidal.com/v2/…&platform=WEB`; track/video/
  playlist/album/mix → the v1 shapes), headers Accept/Referer/
  Chrome-127 UA plus the recovered `x-tidal-token` for
  tidal.com/v1|v2 (and the literal `x-tidal-client-version` header
  for v2); per-type items per z7b's qv6 subclasses; covers via
  `https://resources.tidal.com/images/<id '-'→'/'>/320x320.jpg`.
  z7b's base is `o.uv6`, not y9a (doc 03 §6.1) — the 2-arg pattern
  semantics are identical at every use site, so it shares the
  `PatternSiteExtractor` port.
- **YoVideo (h1d)** — inject-only stub, faithful: claims
  yovideo.in/yevideo.com, `GENERAL` bundle, extract throws
  NOT_SUPPORTED (the original's pluginlib exception carries no
  integer code; ERR_UNKNOWN (0) stands in, per the K7-B6 precedent).
- **SnapTube domains (yca)** — marker, faithful: the 16 own-domain
  host patterns (including the sic spellings `enjoysapce.com` /
  `funsapce.com` and the `100.64.5.\d+` pattern), `.*` paths,
  extract throws NOT_SUPPORTED, `isUrlSupported` always false, and
  `hostMatches` additionally matches any URL containing
  `needSnaptubeJsBridge=true`.
- **VK (g0c)** — REAL native leg: page fetch with the caller's
  cookie/UA (default UA verbatim from g0c), `<video>`/`<source>`
  parse (a source counts only for ext mp4 + type video/mp4),
  poster → thumbnail, `.vv_summary` → title, quality
  `\.(\d+)\.mp4` → `"<n>P"`, the hard-coded special-case id
  `5b2a8728-d737-4f24-a37e-5202d067c7d1` routing to the `data`-param
  JSON path, and the iframe/`.pi_medias` recursions (depth-bounded).
  The original parses with Jsoup; the desktop has no Jsoup, so the
  same elements are scraped structurally — recorded here as the
  one parser substitution.
- **OK.ru (ps7)** — REAL native leg: URL id regex (no match ⇒
  `"url matcher failed."`), `https://ok.ru/videoembed/<id>` fetch,
  `div[data-module=OKVideo]` `data-options` → `flashvars` →
  `metadata` JSON; `movie` gives title/duration/poster; the
  `metadataEmbedded` DASH MPD is parsed with DocumentBuilder as in
  the original (each Representation height + mimeType + BaseURL →
  a format, alias `"<height> P"`), with the `videos`-array fallback
  (ps7.f) when no MPD is embedded.
- **IndiaMoviePro (s65)** — inject-only stub, faithful: extract
  returns null in the original. The desktop's typed `SiteExtractor`
  cannot return null, so `IndiaMovieProExtractor.extractOrNull`
  carries the exact behaviour (always null, pinned by test) and
  `extract` translates null into the registry-level NOT_SUPPORTED
  failure. MODELLING CHOICE, recorded per the wave brief.
- **Google video search (ef4)** — REAL re-dispatch: the
  `.*vid:(\w+),.*` id in the search URL first (→ the YouTube watch
  URL, m9d.b's shape), else the page scrape for the first
  `div[data-curl]` (non-YouTube target ⇒ code 6
  `"site unsupported: …"`; empty HTML code 5; IOException code 14
  `"download html fail"`), then the wrapped YouTube extractor runs.
  Its `isUrlSupported` override (path+query+fragment) is ported.
- **YMusic shim (c1d)** — REAL re-dispatch: host regex over the
  whole URL (case-insensitive), watch-URL `v=` → YouTube watch URL →
  the wrapped extractor; otherwise
  `ExtractException(1, "youtube video id not found")`, verbatim.
- **share.google (ff4)** — REAL re-dispatch: the redirect is
  resolved through the `RedirectResolver` seam (shipped: the Ktor
  client, final request URL after redirect handling) and the
  resolved URL is re-dispatched through the registry-so-far; no
  redirect / a redirect back to share.google ⇒ code 1
  `"redirect url fail"`; a resolved URL no earlier extractor claims
  ⇒ the synthetic ff4.c format (tag `"route"`, alias `"ROUTE"`,
  mime `text/plain`, size 1). NOT ported: ff4.f's route-intent
  classification (SEARCH/PLAYLIST/MIX/PROFILE via `un4.c()` +
  `m9d` classifiers) — those classifier bodies are outside the
  recovered evidence; the SEARCH route shape is ff4.c itself, which
  is what the synthetic format models.
- **Sniffer carrier (tea)** — faithful: `hostMatches` is exactly
  the detect-video-v2.js URL equality; extract throws the coded
  `ExtractException(29, "")`.
- **Movie/TV (d37 + t27)** — gated (below). The three strategies
  are modelled with their `VideoInfo.extractorType` tags:
  `extract_mt_intercept` (a `requestUrl` context extra → the
  `video/mp4` format of d37.c carrying the sniffed Referer, with
  Origin derived and the recovered Accept-Language set),
  `extract_mt_partial` (the `ts`/`video/mp4` format of d37.e), and
  `extract_mt_bg_web` (the t27 sniff behind the `MovieTvSniffer`
  WebView seam — shipped absent, reporting t27's
  `"sniff finished without result"`). t27's semantics are pinned as
  constants: 10 s timeout, `"sniff request forbidden,
  statusCode=403"`, `"sniff timeout after 10s"`. RESIDUE:
  `MovieTvParseHelper` (the site-knowledge helper d37 delegates
  host/URL/intercept decisions to) is a separate readable-tree data
  recovery that was not part of this wave's evidence deposit; the
  desktop claim is d37's recovered ctor host patterns, and the
  helper's `C()` open-browser decision is modelled by the
  `open_browser_to_download` context extra. Recorded, not invented.

### G1 — gates, inject bundles, HTTP seam

- **Gates (un4.j/k)**: host-manifest meta-data in the original
  (`is_meta_search_support` / `is_movie_tv_extract_support`,
  default false). Desktop equivalent: `SNAPTUBE_META_SEARCH_SUPPORT`
  / `SNAPTUBE_MOVIE_TV_EXTRACT_SUPPORT` app-configuration flags on
  `YtDlpService`, DEFAULT FALSE (only the literal `true` enables),
  supplied in the shipped construction; when on, the gated
  extractors register in order. Pinned by gate on/off factory tests
  + `gateEnabledFromEnv` pins.
- **SiteInjectCode**: the 13-constant enum is modelled as data
  (`SiteInjectCode.kt`); the fh5 payload shape
  `{"source": "<COMMON|COMMON_LEGACY>!(function(app){<site
  bundle>})(common)"}` is assembled by `SiteInjectHelper` exactly.
  MODELLING CHOICE (per the wave brief): the 244 KB of bundle JS is
  data in the original and is NOT transcribed; bundle content sits
  behind the `InjectBundleProvider` seam (host supplies/runs it;
  the desktop default supplies none, so no payload is produced —
  the honest absence, like the WebView seams).
- **HTTP**: every native leg runs behind the injectable
  `SitePageFetcher` seam; the shipped construction backs it with
  the app's Ktor client (the PageScrapeClients stack). Tests use
  recording fakes / MockEngine only — no real network.

### G10 — Onesie POT table check: VERIFIED, no wrong values

`playerPotRequired` / `playerPotRecommended` for all 32 clients
were checked against EXTRACTOR-RE.md §2.1 (the PReq/PRec columns)
and doc 27 §3 (whose getpo chain consumes exactly these flags and
confirms ONESIE_ANDROID_X86 as the sole required client). Result:
**every shipped value already matches the recovered table** —
`playerPotRequired` is true ONLY for ONESIE_ANDROID_X86, and
`playerPotRecommended` is false for all 32 (the recommended leg is
the skip-and-continue path the K7.1 pin exercises at flag level).
No fix was needed; the full 32-row table is now pinned by
`K81PotTableAndApiTests.potTableForAll32ClientsMatchesRecoveredTable`.
This closes C1's "table check owed" note.

### G8 — YOUTUBEAPI real fetcher: WIRED

`YouTubeApiClient` previously received a null-returning fetcher
(`apiFetcher = { null }`) from the shipped construction. It now
receives `YtDlpService.youTubeApiFetcher(httpClient)`: a real Ktor
POST of the player request (the YOUTUBEAPI config's ANDROID client
context + videoId) to
`https://youtubei.googleapis.com/youtubei/v1/player?prettyPrint=false`,
returning the parsed player-response JSON. No API key is sent —
the client table has no apiKey by design (§2.1) and none was
invented. A non-success HTTP status throws `IOException`, so with
`SNAPTUBE_YOUTUBEAPI_ENABLED=true` attempts are real and failures
record as failures in the sweep. Pinned by
`K81PotTableAndApiTests`: MockEngine observes exactly one POST to
the endpoint carrying the videoId (and no `key=`), a 403 surfaces
as a thrown failure, and the shipped service exposes the flag +
gate defaults.

## Wave K8.2 — the znc WebView leg (G2), the l9d.a/yf5/zf5 stages (G3), the recovered supplier structure (G4)

Spec: RE doc 04 §2/§3 plus the deposited sources it cites
(`o/eg1.java`, `o/znc.java`, `o/vd7.java`, `o/iz1.java`, `o/t2d.java`,
`o/bi2.java`, `o/ci2.java`, `o/ne8.java`, `o/oe8.java`, `o/yf5.java`,
`o/g49.java`, `deobfuscation/a.java`, `o/l9d.java`), EXTRACTOR-RE
§2.4, and — for `ymc.l`/`zf5`'s providers — the full-dex deposits of
`o/ymc.java`, `o/zf5.java`, `o/ag5.java` and `o/xr5.java`. The parity
matrix is NOT re-scored in this wave.

### G2 — znc, the WebView leg, REAL and FIRST in the chain

- **`ZncWebViewLeg`** (type `"webview"`) is a faithful port of
  `o.znc`: name resolution only when no name is cached and the
  player code is non-empty — first `l9d.b(playerJs)`, Result-wrapped
  (any failure → null); if that yields nothing, the URL-helper
  fallback `b.j(playerJs, knownSignature)` (ported as
  `UrlHelperClassExtractor`: null signature → `b.g` locate, failure →
  null; non-URL_HELPER → null; otherwise the `g.*` class regex over
  the `yf5.a` body). URL-helper success caches the literal name
  `"__n_deobfuscate"` and sets the URL-helper mode flag. No name →
  the source's exact `ParsingException("Parse nFunctionName fail
  (both legacy and URL helper approaches failed)")`.
- **Script building via `oe8`** is its own stage (`Oe8Scripts`):
  `oe8.a(js, name)` plain wrapper and `oe8.b(js, helperClass)`
  URL-helper wrapper injecting `window.__n_deobfuscate` exactly as
  doc 04 §3.2 quotes it; `oe8.c` (the sig wrapper) is ported too.
  All three are trailer replacements (`})(_yt_player);`); a missing
  trailer leaves the script unchanged, as `xra.L` does. Fixture
  tests pin the exact wrapper shapes (`K82ChainStagesTests.oe8*`).
  When znc's name is already cached, the script passed to the
  bridge is the empty string — the source's exact behaviour (its
  `strB` stays `""` on the cached path); pinned by test.
- **Bridge-seam decision: a NEW minimal seam.** The existing
  `WebViewBridge` surface is the PO minters' page lifecycle
  (inline/URL loads, BotGuard handoff, request interception); it has
  no operation that loads an arbitrary script into a fresh page
  context and calls a named function with a latch-style callback,
  which is exactly `ymc.i().b(script, fnName, nValue)`'s shape.
  Bolting decipher onto `evaluateJavascript` (which requires a
  prior page load and returns the evaluation result, not a
  `JsCallback` delivery) would misrepresent both seams. K8.2
  therefore adds `WebViewDecipherBridge` in platform-seams (same
  module/style as `WebViewBridge`): `isSupported()` +
  `executeDecipher(script, functionName, input)`, with
  `WebViewDecipherException` mirroring `ymc.b`'s
  `ExtractException(22, …)` failures, and `WebViewDecipherScript`
  building `ymc.h`'s evaluated wrapper verbatim (including the
  `Function <fn> is not defined` throw and the `JsCallback`
  onSuccess/onError delivery).
- **Android actual supplied:** `AndroidWebViewDecipherBridge`
  (platform-android) drives the real WebView host
  (`AndroidWebViewBridge` machinery: main-thread marshalling, bridge
  registered before load): empty `<html></html>` page at base URL
  `https://www.youtube.com`, bridge name `JsCallback` (the host's
  JS forwarder gained the `onSuccess`/`onError` methods), `ymc.h`
  wrapper evaluated, 20 s init / 10 s execute timeouts with `ymc.b`'s
  messages. JVM tests pin the pure layers (wrapper shape, JSON
  escaping, the unavailable bridge, the timeout constants) at the
  same standard as the existing Android tests; actual on-device
  decipher execution is UNPROVEN, the same status as the K4d host.
- **Desktop:** `PlayerJsManager` defaults to
  `UnavailableWebViewDecipherBridge`, whose calls throw
  `WebView init fail` exactly as `ymc.b` does without a WebView —
  znc throws, the chain falls through to vd7 (the original's own
  next step). The LEG is fully implemented and test-pinned against
  a FAKE bridge on desktop: script content asserted for both the
  plain and URL-helper paths, fnName selection (`<resolved name>`
  vs the literal `"__n_deobfuscate"`), and cache behaviour.
- **Caching / `ymc.l`:** znc caches the resolved name in a volatile
  field; a `ymc.l`-classified execution failure clears it via the
  leg's `reset()` (the source's `b()`), which also clears the
  URL-helper flag. **No inference was needed for `ymc.l`:** the
  brief anticipated its exact rule might not be in evidence, but
  the full-dex deposit contains `o/ymc.java` verbatim —
  `YmcFailureClassification` ports it exactly: walk the cause chain
  (at most 16 links), true iff any link's message matches
  `Function \S+ is not defined` (`find()`, not full match). Pinned
  by tests, including the 16-link bound and the cache-kept contrast
  for an unclassified failure (timeout).

### G3 — l9d.a / yf5 / zf5 as separate recovered stages

- **`yf5.a` VERBATIM** (`Yf5` in DecipherStages.kt): `indexOf`
  needle search SKIPPING occurrences whose preceding char is a
  letter/digit/`_`/`&`/`.` (restart after such an occurrence; the
  source's `i > 1` loop condition is preserved, so an occurrence at
  index 0/1 is accepted unchecked), then brace balance on the xr5
  tokenizer; EOF → `ParsingException("Could not find matching
  braces")`, needle absent → `ParsingException("Start not found")`.
  It REPLACES the call-site reconstruction wherever `yf5.a` is the
  recovered mechanism: `PlayerScriptAssembler.extractFunctionSource`
  (b.d) and the body extraction inside `b.j` / `l9d.e`.
  **`xr5` minimal port** (`Xr5Tokenizer`): covers exactly what
  `yf5.a` consumes — the LC/EOF token distinction, token end
  offsets, brace/paren balance (`xr5.g()`), and `xr5.c`/`xr5.d`'s
  exact unmatched-closer messages (including the source's
  "unmached" typo) — with enough lexical fidelity that braces in
  strings, template literals, regex literals and comments do not
  move the balance. NOT ported (documented in its KDoc): the full
  Token enum, the 3-token history, and the object-vs-block brace
  classification; the regex-vs-division decision is approximated by
  a previous-token flag, and `${…}` template interpolations are not
  tokenised (their braces do not move the balance).
- **`l9d.a` as its own stage** (`L9dSourceExtraction`): `a()` =
  `e()` with fallback to `f()` on any exception; `e()` =
  `needle + yf5.a(js, needle) + ";"`; `f()` = the split/join regex
  rebuild (`"function " + name + group`) validated through `l9d.g`
  = `zf5.a` compile, failure → `ParsingException("validateFunction
  fail", e)`. The template legs now run the recovered `a.a()`
  pipeline shape (below), replacing the K7 assembly where it
  differed mechanically: K7 built the script from FunctionExtractor
  parts extracted from the PLAYER JS; the recovered pipeline
  extracts the candidate source via `l9d.a`, runs
  `FunctionExtractor.a` over the CANDIDATE (its parts feed only
  `ne8.d`'s guard strip), and assembles candidate + preamble via
  `ne8.d` (`TemplateScriptAssembly`, with `a.d`'s fallback to the
  candidate on any assembly exception/empty result). `ne8.d`'s
  guard strip now quotes `funcParts[0]` verbatim
  (`Pattern.quote(list.get(0))`), as the source does.
- **`zf5` as its own stage** (`Zf5Stage` over the `JsEngine` seam):
  the recovered facade behaviour — `zf5.a(script)` is the COMPILE
  step (the standalone provider `o.ag5` maps it to
  `compileOrThrow` / Rhino `compileString`, compile WITHOUT
  executing; the WebView provider's `a()` is a no-op) and
  `zf5.b(script, name, value)` is execution. `JsEngine` gained
  `compile(script)`: a real `compileString` on `RhinoJsEngine`,
  the no-op as the interface default (mirroring `ymc.a()`). Compile
  and execution are distinct, separately testable steps with
  distinctly classified failures (`Zf5Stage.CompileFailure` vs
  `Zf5Stage.ExecutionFailure`). Recovered compile call sites wired:
  `l9d.g` validation inside `l9d.a`'s fallback, and `b.f`'s
  `zf5.a(functionSource)` in `PlayerJsManager.decipherSignature`
  (via the assembler's validator hook, wrapped as "Could not parse
  deobfuscation function" exactly as `b.f` wraps it).
- **Failure caching verified + completed:** the template legs
  (`vd7`/`iz1`, via `TemplateNsigLeg`) cache a BUILD failure per
  instance in the `a.c` field and rethrow it on later calls — a
  `ParsingException` failure is cached/rethrown verbatim; a generic
  build exception is rethrown verbatim for that call and cached as
  the `ParsingException("Could not get throttling parameter
  deobfuscation JavaScript function", e)` wrap for later calls (the
  source's exact shape). Execution failures are wrapped
  ("Could not run throttling parameter deobfuscation JavaScript
  function") and NOT cached. `t2d` keeps its own shape
  (`DescrambleNsigLeg`): descramble script built once, failure
  cached in `t2d.b`, execution via `zf5.b` under
  `descramble_nsig`. All pinned by `K82ChainStagesTests`.

### G4 — structural fidelity of the chain

- `PlayerJsManager.runNsigChain` now builds the recovered supplier
  structure per player state: `DeobfuscationInput(playerCode,
  knownSignature)` (the `ci2` value class, whose own `toString()`
  names it) and an `Eg1NsigChain` (type `"combine"`) over distinct
  legs with the recovered type names — znc `"webview"`, vd7
  `"new_pipe"`, iz1 `"dlp"`, t2d `"youtube_js"` — in the recovered
  order znc→vd7→iz1→t2d. `eg1` orchestration semantics are
  unchanged and now carried by `Eg1NsigChain` itself: first
  non-empty wins (+ the winner's script/name cached on the player
  state for the manager's fast path, where the winner has a
  standalone script), first failure remembered and rethrown wrapped
  only if all legs fail, all-empty → `"can not deobfuscate param"`.
- **Equivalence argument for what remains internal:** (1) The
  manager's per-value n-result cache and its cached-script fast
  path have no counterpart split in the original (they are
  `a.java`'s own caches, wrapped AROUND `eg1` there too — `a.d`
  calls `eg1.a` only on a cache miss), so keeping them in the
  manager rather than the composite is the original's own layering,
  not a modelling shortcut. (2) `eg1`'s analytics/timer calls
  (`jh3.a().e(type)`, `z8b`) have no observable decipher behaviour
  and are not ported, as elsewhere in this program. (3) The SDK
  gates (composite adds iz1 only on SDK ≥ 23; iz1's pattern stage
  and `ne8.c`'s named-group branch on SDK ≥ 26) are taken
  unconditionally on desktop — there is no SDK on this host, and
  the modern branch is the only one a modern player exercises;
  this was already the K7 modelling and is unchanged. (4) The sig
  path's WebView leg (`a.c()`/`oe8.c`) remains unported as a leg:
  it is a different call site from znc (signature, not nsig), the
  standalone sig path is the original's own fallback, and
  URL_HELPER sigs are refused there exactly as the original's
  standalone path refuses them; `oe8.c` itself IS ported (above)
  so the wrapper shape is pinned if that leg is ever wired.
- **Existing K7/K7.1 chain tests:** all stay green. Two K7.1 eg1
  pins (`nsigChainRethrowsFirstFailureVerbatim`,
  `nsigChainWrapsNonPlayerFirstFailure`) were ADAPTED, not weakened:
  with znc now genuinely first, their fixtures supply a fake empty
  decipher bridge and a URL-helper sig function, so znc yields
  empty and the first failure is vd7's resolver — the branch the
  pins exist for (first-failure verbatim rethrow / wrap). The
  all-empty pin likewise supplies the empty bridge so every leg
  yields empty. No assertion was loosened; the fixtures now model
  the recovered chain order the K7 fixtures pre-dated.

### Honest residue (K8.2)

- Android decipher execution is real code against real WebView
  APIs but has NOT run on a device/emulator (same status as the
  K4d host); desktop has no WebView host, so znc's desktop
  behaviour is the honest bridge absence, leg fully implemented.
- The xr5 port is the documented minimum for `yf5.a` (see G3);
  template-literal interpolations and the full regex/division
  disambiguation are the named gaps.
- `RegexParser.c`'s exact failure message for a missing helper
  class in `b.j` is not in the deposited evidence; the port throws
  the codebase's established `"Failed to find pattern …"` shape
  for that failure (the failure itself, and that it propagates out
  of znc uncaught, are recovered).

## Wave K8.3 — engine dispatch evidence-first (G5), wandoujia-em models (G6), feedback client (G7), Facebook background-web provider (G9)

Spec: the K8.3 brief. Evidence: EXTRACTOR-RE.md §3.1, docs 14 §4,
15 §1.1/§1.5, 22 §2.8/§4, 27 §1/§2, doc 03 §1.2/§3, and the deposited
sources/protos they cite (`o/pdd.java`, `o/hp3.java`, `o/qq3.java`,
the protomodel sources, `com_wandoujia_em_common_protomodel_wire.proto`,
`com_wandoujia_em_common_proto_protostuff_v2.proto`,
`com_youtube_proto_wire.proto`, `BaseYouTubeApiDataAdapter.java`).
The parity matrix is NOT re-scored in this wave.

### G5 — §3.1 engine dispatch: IMPLEMENTED where recovered, bounded where not

Re-check of the evidence for the five engines' DISTINCT behaviours
found exactly these recovered differences, and they are now real
dispatch in `YouTubeDataAdapterClient` (`DataEngineDispatch.planFor`,
used by `postInnertube` for the URL + UA of every request; settings
scraping is per-type via `scrapeClientSettings(type)`, one cached
settings object per type as in `SessionStore`):

- **CHART**: browse POSTs to the engine's own endpoint literal
  `ApiEndPoints.getChartBrowseApi()` =
  `https://charts.youtube.com/youtubei/v1/browse?alt=json` (no
  `key=`/`prettyPrint` in the literal); settings scrape from
  `https://charts.youtube.com`; entry point `getChartTopVideos()`
  with the recovered browseId `FEmusic_analytics_charts_home`.
- **DESKTOP_MUSIC**: browse POSTs to `Constants.YTB_MUSIC_BROWSE` =
  `https://music.youtube.com/youtubei/v1/browse` (no query in the
  literal); settings scrape from `https://music.youtube.com/`;
  entry point `browseMusic(...)`.
- **MOBILE**: settings scrape and engine requests carry
  `UserAgents.IPHONE` (the recovered SessionStore rule: IPHONE for
  mobile types, DESKTOP otherwise). The InnerTube URL itself stays
  `BaseDataAdapter.getUrl`'s shape — the evidence gives NO
  mobile-specific InnerTube host (the `m.youtube.com` literals in
  §3.1 are the page/AJAX family, not the engine's InnerTube POST),
  and none was invented.
- **WEB**: `BaseDataAdapter.getUrl` =
  `https://www.youtube.com/youtubei/v1/<path>?key=<apiKey>&prettyPrint=false`,
  DESKTOP UA — unchanged from K6/K7.
- Non-browse paths of CHART/DESKTOP_MUSIC use the WEB shape: their
  endpoint literals are browse-only in the evidence.

**API-adapter leg — PARTIALLY implemented, network leg BOUND.**
Implemented: the top-level `BrowseResponseV2` Wire codec
(`extractor/BrowseResponseV2Wire.kt`) at its recovered tags
(watch=7, more=8, content=9, continuation=10, second=13, from doc 22
§4 file 9 / the deposited proto), with the recovered browse IDs
(`ID_HOME = "FEwhat_to_watch"`, `ID_TRENDING = "FEtrending"`), and
the `ApiBrowseTransport` seam carrying the leg's recovered call
shape (`loadByBrowseId = iq.a(id)`, `loadMore = iq.b(null, null,
token)` from `BaseYouTubeApiDataAdapter.java`). BOUND, verbatim
reasoning: (1) the nested renderer messages under those five tags
are NOT faithfully recoverable — doc 22 §4.3 states the census
extractor flattened deeply nested Wire classes into the top-level
file, the nested field lists carry hash-like tags (e.g.
`BrowseContentV2.tabList = 58173949`), and "the nesting hierarchy is
not reconstructed" (doc 22 §5 residue 1); the codec therefore
carries each sub-message as raw preserved bytes rather than
inventing nested structure, and the `YoutubeApiParser` UI-model
mapping is bounded by the same residue. (2) The `o.iq` client's own
transport — the endpoint and request encoding the protobuf browse
client POSTs — appears NOWHERE in the searched evidence (§3.1 names
only the proxy structure and the browse IDs; doc 22 §4.3 establishes
only that `com.youtube.proto` is "the `o.iq` client's language"; the
deposited `BaseYouTubeApiDataAdapter.java` delegates every load to
`iq.g()`). With no endpoint evidenced, no network call was invented:
the shipped `apiFallback` seam stays host-supplied (default absent ⇒
a FALL_BACK_TO_API decision rethrows the web error, as since K6),
now fronted by the recovered `ApiBrowseTransport` shape for a host
that recovers/supplies the iq transport.

**COMMON/POST — BOUND.** Verbatim reasoning: the §3.1 evidence
states each engine pins a `ClientSettings.Type` and gives exactly
one pin (`ChartDataEngine.getClientType() = CHART`); the `Type` enum
itself has six values (MOBILE, DESKTOP, MOBILE_NULL, DESKTOP_NULL,
DESKTOP_MUSIC, CHART) — none for COMMON or POST; and no endpoint
literal, request shape or selection rule for CommonDataEngine /
PostDataEngine appears in EXTRACTOR-RE.md §3.1, doc 22, or the
deposited dataadapter sources searched for this wave. With no
pinned type and no selection rule in evidence, there is nothing to
implement without inventing engine behaviour: COMMON/POST remain
never selected, and `DataEngineDispatch.planFor` has no plan for
them. What would unblock this: a deposit of
`dataadapter/youtube/engine/CommonDataEngine.java` /
`PostDataEngine.java` (or their `getClientType()` / request
overrides) showing a pin or a distinct shape.

### G6 — wandoujia-em backend models: IMPLEMENTED

- **Wire protomodel generation** (`extractor/wandoujia/
  WandoujiaWireModels.kt`, package
  `com.wandoujia.em.common.protomodel` shape): `Card` (cardId INT32
  tag 1 REQUIRED — decoded leniently per the SABR rule, annotation=2,
  subcard=3, action=5, cardType=6, extension=7; non-wire `data`-role
  state `isExposed`/`isFixed`/`isIndependentContainer`/`listId`
  carried, never encoded), `CardAnnotation` (annotationId=1,
  stringValue=2, intValue=3, longValue INT64=4, doubleValue=5,
  action=6 per the deposited adapter's decode switch; `hypertextValue`
  non-wire), `ExtensionMeta` (clickUrl=1, downloadUrl=2),
  `ListPageResponse` (card=1, nextOffset STRING=2, clear BOOL=3,
  totalCount INT64=4 — the deposited decode switch's INT64 adapter
  is authoritative over one listing's INT32 annotation; plus the
  non-wire `extras`/`recommendExtras` maps, the five
  `EXTRAS_KEY_*`/`EXTRAS_VALUE_*` constants verbatim, and `EMPTY`
  built exactly as the deposited static initialiser:
  `clear(false).totalCount(0)`), `Tab` (name=1, action=2 required,
  selected=3), `TabResponse` (tab=1, page=2).
- **Protostuff generation** (`extractor/wandoujia/
  WandoujiaProtostuffModels.kt`, package `…wandoujia.protostuff`):
  `ProtoListPageResponse` (card=1, nextOffset STRING=2, clear
  BOOL=3 — v2-resolved; NO totalCount — a DISTINCT message from the
  Wire generation's, in a distinct package, modelled separately as
  required), its `ProtoCard`/`ProtoCardAnnotation`/
  `ProtoExtensionMeta` tree, `AlbumList` (albumMeta=1, nextOffset
  INT32=2 v2-resolved, total INT32=3), `SongList` (song=1,
  nextOffset INT32=2 v2-resolved, total=3), and the nested
  `AlbumMeta`/`ArtistMeta`/`SongMeta`/`SingleSong`/`Photo` from the
  v2 proto. One documented structural modelling: `SongMeta.videoInfo`
  (tag 7, the 20-field Protostuff `Video`, outside this wave's
  subset) is carried as raw preserved bytes at its recovered tag.
  All codecs are hand-written in the SABR-wire style (presence
  semantics, ascending tags, unknown-field preservation).
- **Client surface** (`MixedListClient` over an injectable
  `MixedListTransport`; shipped `KtorMixedListTransport` on the
  app's Ktor stack): `fetchPage(url)` / `fetchTabs(url)` decode
  Wire pages. BOUND, verbatim reasoning: doc 15 §1.5 recovers the
  fragment's flow — a server-supplied URL (fragment argument
  `"url"`) plus a `nextOffset` cursor passed to `o.ut5.d(url,
  nextOffset, …)` — but no deposited `o.ut5` source was part of
  this wave's evidence, so HOW the cursor is combined with the URL
  on the wire (parameter name/encoding) is not evidenced. The
  client therefore takes the complete server-supplied URL verbatim
  (per doc 15 §1.5's URL shape) and invents no pagination
  parameter; composition of the next URL from `nextOffset` stays
  the caller's, exactly where the evidence stops.
- Fixture tests (`K83WandoujiaWireTests`): hand-derived golden
  bytes per message (derivations in comments, independent of the
  encoders), round-trips, unknown-field preservation, the
  EMPTY/extras semantics, both generations' ListPageResponse
  distinction, and client decode of a fixture page via a fake
  transport and via Ktor MockEngine.

### G7 — feedback client: IMPLEMENTED

`platform/FeedbackClient.kt`, over an injectable `FeedbackTransport`
(shipped: `KtorFeedbackTransport` on the app's Ktor stack):

- **Host selection EXACTLY per `o.pdd`** (deposited `o/pdd.java`):
  `pdd.c()` = `https://api.thejeu.com` iff `pdd.i()`, else
  `https://staging.api.snappea.com`; `pdd.i()` =
  `TextUtils.equals("online", prefs.getString("api", "online"))`
  over the SharedPreferences file `hz7.a` = `"com.snaptube.premium"`.
  Desktop role: `FeedbackApiPreference` (in-memory + a file store
  named after the prefs file — the desktop file FORMAT is a
  modelling choice; name/key/default are the original's). Stored
  `"online"` or absent ⇒ production; ANY other value ⇒ staging.
  Pinned both ways + default by tests.
- **Ticket surface per `o.hp3`** (deposited annotations, exact paths
  and query names): POST `…/bc-user-growth-ops-server/api/ticket/create?app&u&uid`,
  GET `…/ticket/search?app&query&u`, GET `…/ticket/comment/get?app&ticketId`,
  GET `…/ticket/unread?app&u`, PUT `…/ticket/update?app&ticketId&uid`;
  bodies are the recovered `FeedbackCreateUpdateRequest{ticket}`
  wrapper with the deposited Gson models (`Ticket`, `Comment`,
  `Requester`, `CustomField`, `Attachment` + the recovered
  `@SerializedName`s: `custom_fields`, `author_id`, `created_at`,
  `upload_detail`, `file_name`, `content_url`, `content_type`,
  `unread_count`, `ticket_id`, `comment_id`).
- **Attachment upload per `o.qq3`**: POST
  `https://aquila-space.zendesk.com/api/v2/uploads.json?filename&token`
  — the upload base is `pdd.g()`'s SEPARATE literal for the qq3
  Retrofit instance, NOT the `pdd.c()` ticket host (a distinction
  the brief's "two-step upload" summary does not state; the deposit
  does). Body = the filePath string (the recovered `@Body String`
  shape). `createTicketWithAttachments` runs the two-step flow:
  every upload first, each returned `UploadResult.upload.token`
  collected, then create with the tokens as the comment's `uploads`.
  The token is a server-returned runtime value; no token constant
  exists in the code.
- **BOUND**: response-envelope fields beyond the deposited model
  classes, any request headers/auth for the ticket API (doc 22 §2.8:
  "none evidenced"), and the `tt4` params-provider's app/udid/uid
  VALUES (host-supplied parameters here, as in the original's
  injected provider) are not modelled — the evidence gives the
  parameter NAMES and positions (hp3 annotations), not values or
  headers, and none were invented. `GlobalConfig.getFeedbackUrl()`'s
  in-app/web switch (doc 14 §4.4) is a UI entry decision in
  `NavigationManager`, not part of this client; the client is the
  in-app leg it switches to.

### G9 — Facebook background-web provider: IMPLEMENTED (seam supplied both hosts)

- **New seam** (`platform-seams`: `BackgroundWebBridge` +
  `BackgroundWebExtractionScript` + `UnavailableBackgroundWebBridge`):
  load one page at its own URL in a background WebView, evaluate one
  extraction script, return its string result — the
  `BackgroundWebExtractor` shape (Facebook's delegate IS that
  extractor, doc 03 §3: `sites/Facebook.java` constructs it with
  `SiteInjectCode.FACEBOOK` + `getBackgroundWebExtractor()`).
  Deliberately separate from `WebViewBridge` (PO lifecycle) and
  `WebViewDecipherBridge` (single-function player execution), for
  the same reason K8.2 separated decipher: the shapes differ.
- **Provider** (`FacebookBackgroundWebProvider`, app module):
  builds the script (the fh5 FACEBOOK payload first when the host
  carries the bundle via `InjectBundleProvider`, then the port's
  DOM collection script), loads the page through the bridge, and
  maps the page's OWN result JSON
  (`{title, thumbnail, formats[{url, ext}]}`) onto
  `ExtractedMediaInfo`. It fakes nothing: no media in the page ⇒
  `ERR_NO_VIDEO`; an unsupported bridge ⇒ NOT_SUPPORTED
  `webview_unsupported`; bridge failures surface as extraction
  failures (and are recorded by `FacebookWebExtractor` in
  `WebExtractFailureStore`, as before). BOUND, stated plainly: the
  FACEBOOK bundle's JS content is not transcribed in this port
  (K8.1 bundle seam), so the collection script is the port's own
  DOM script — it reads only what the loaded page's DOM exposes
  (`<video>`/`<source>`, `og:video`, `og:title`, `og:image`) and
  invents no URLs or titles beyond the `og:title`-or-`"Facebook
  video"` title fallback the VK leg's pattern already uses for
  title-less pages.
- **Android actual** (`AndroidBackgroundWebBridge`,
  platform-android): real WebView host via the K4d
  `AndroidWebViewBridge` machinery (page load at the page URL, then
  script evaluation); JVM tests pin the pure layers (script shape,
  unavailable bridge, bridge name). On-device Facebook extraction
  is UNPROVEN, the same status as the K4d host.
- **Desktop + shipped wiring**: `YtDlpService` gained a
  `backgroundWebBridge` construction parameter; when a bridge is
  supplied and no explicit provider override exists, the shipped
  construction engages `FacebookBackgroundWebProvider` over it —
  the K5–K7.1 permanent null is gone. Desktop supplies no bridge
  (no WebView host exists there), so the desktop absence remains
  the honest `webview_unsupported` one; the provider implementation
  itself exists and is test-pinned against a fake bridge (page load
  observed, script shape, result mapping, no-fake failures) plus a
  shipped-service test that extracts a Facebook URL natively
  through the supplied bridge.

### Honest residue (K8.3)

- G5's API-adapter network leg and COMMON/POST engines are
  evidence-bound as written above — not implemented, not invented.
- G6's `SongMeta.videoInfo` is raw-bytes carriage; the Protostuff
  `Video` message and the remaining 90-odd Protostuff messages of
  doc 22 §4.1 are not modelled (outside the exercised subset).
- G7 has never spoken to the real ticket servers; request shapes
  are fixture-pinned from the deposited Retrofit interfaces only.
- G9's Android extraction has not run on a device; desktop has no
  WebView host, so its provider engages only where a host supplies
  the bridge (Android).

## Wave K8.4 — final re-score (2026-12-05, independent auditor)

The parity matrix (`~/workspace/snaptube-re/full/01-parity-matrix.md`) was
re-scored in full against head `9756220` (472 desktop + 32 Android tests).
Final counts: **22 PARITY / 6 CLOSED-BY-BOUND (incl. 2 PLATFORM-DELEGATED) /
2 WAIVED / 1 DIVERGENCE / 1 OPEN**. The finish definition is **not fully
met**: 31/32 rows are closed; **Row 20 remains OPEN** — its availability-gate
half is PARITY (gate on by default since K7-B6), but `OnlineConfigClient`
still has zero callers in `src/main` (only `PlatformConfigTests` constructs
it), and that remainder is recoverable behaviour, not an evidence bound.
Row 19 is recorded as the program's one deliberate, documented divergence
(pinned-cert plugin verification added where the original verifies nothing;
K3-era hardening, not parity and not a defect). Doc-vs-code disagreements
found: (1) Row 20 above — disclosed in this doc as "host-constructed", but
not wired; (2) minor — the K7-B5 text places the `MovieVideoConfig` caller
in `Main.kt`; the actual caller is `ui/components/FormatPickerDialog.kt`
(the failure-store drain is in `Main.kt`). All other spot-checked
K7/K7.1/K8.1/K8.2/K8.3 claims (Rows 3, 5, 6, 12, 16, 22, 31 in depth)
matched the shipped code. This note is doc-only; no code changed.

## Wave K8.5 — Row 20 closure: online config wired into the shipped flow

The K8.4 re-score left parity Row 20 (onlineConfig + availability) OPEN
on one half: `OnlineConfigClient` (K3) was library-only — zero
production callers in `src/main`, an in-memory store, and `RemoteSwitches`
a standalone model. The availability half was already PARITY. K8.5 wires
the online-config half; the behaviour was recoverable, so it is wired,
not bounded.

- **Persisted store.** New `FileKeyValueStore` (`platform/OnlineConfig.kt`)
  is the file-backed `KeyValueStore` — one `java.util.Properties` file per
  preferences file, write-through on every mutation, best-effort on I/O
  failure (the breaker / plugin-info stores' posture). `YtDlpService`
  constructs the client over
  `FileKeyValueStore(<appData>/online-config-rules.store)` — the
  `pref.sites_replace_rules` SharedPreferences role, the same treatment
  the breaker (K7-B8) and plugin-info (K7-B3) stores got. Applied rules,
  the stored `_version` and `content_update_time` survive restarts; a
  fresh service over the same app-data dir sees them with no fetch
  (pinned by test).
- **Startup fetch.** `Main.kt`'s startup `LaunchedEffect` — the same
  point that calls `loadStartupPlugins()` — now also calls
  `YtDlpService.refreshOnlineConfig()` on `Dispatchers.IO`. §3.4
  evidences the document and its handling (`PluginOnlineResourceManager`
  + the host's pref-config fetch) but no fetch timing; a startup fetch
  is the honest desktop equivalent, recorded here as a choice. The fetch
  is bounded (`ONLINE_CONFIG_FETCH_TIMEOUT_MILLIS` = 15 s,
  `withTimeoutOrNull`) and fail-open: transport errors, non-200 status,
  unparseable or `_version`-less documents are recorded on the client
  (`lastRefreshFailure` / `refreshFailureCount`) and mirrored on the
  service (`onlineConfigRefreshFailures`), the previously applied rules
  stay in force, and extraction is never blocked or failed by them. The
  original's failure semantics are silent-keep-old-config; the evidence
  is silent on any user-visible surfacing, so recording (not surfacing)
  is the desktop choice, flagged as such. A version-equal response is a
  skip, not a failure, and records nothing.
- **Rules routed into extraction.** `YtDlpService.extractInfo` consults
  `onlineConfigClient.rewriteLocation(url)` immediately after the
  availability gate: a matched location is rewritten BEFORE
  `ExtractorRegistry.find` dispatch, and the rewritten URL drives the
  `PageContext`, the yt-dlp fallback and the failure-store clears
  (records key on the PageContext URL). `key.enable_rewrite_locations`
  remains the master switch, honoured inside `rewriteLocation`
  (master-off ⇒ no rewrite, pinned by test).
- **Switches routed into PageContext.** The service holds the host's
  `RemoteSwitches` (constructor seam; the shipped default seeds
  `is_extract_background_web_enabled` from the existing
  `SNAPTUBE_FACEBOOK_BG_WEB` app-config flag, the other switches take
  the original defaults). `extractInfo` writes all four §3.4 switches
  into the `PageContext` extras at their original names — the original's
  `BaseVideoUrlExtractor.D()` position. Consumers: `is_extract_background_web_enabled`
  is read by `FacebookWebExtractor` (pre-existing carrier);
  `is_ump_test_enabled` is now read by `YouTubeExtractor.finishAttempt`
  and OR-ed into the SABR-force flag at `SabrFormatStrategy.resolve` —
  the original's `Youtube.l()` consumption (§3.4). `is_play_mux_enabled`
  and `is_remove_unplayable` are carried in the PageContext with **no
  desktop consumer**: their original consumers are the muxed-playback
  offering and the post-extraction unplayable-format drop, which are
  player/result stages this port has no extraction-side carrier for;
  they are named here rather than given invented consumers.
- **Host selection.** Follows the recovered mechanism (§3.4):
  `PluginOnlineResourceManager.isOnlineApi()` reads the host
  preferences key `api`, default `"online"`; production iff the value
  equals `"online"`, any other value selects the staging base
  (`http://staging.api.snaptube.app/onlineConfig/`). The service reads
  it at construction from a separate persisted host-preferences store
  (`<appData>/host-preferences.store` — the main SharedPreferences role,
  a different file from the rules store, as in the original) via
  `OnlineConfigClient.stagingFromApiPref`. This is NOT the feedback
  client's `o.pdd` mechanism (doc 27): that is a separate consumer with
  its own staging host (`staging.api.snappea.com`); the two share only
  the preference-key convention. Default (nothing stored) ⇒ production.
- **Tests.** `K85OnlineConfigWiringTests` (8 tests, MockEngine fake
  transport, no real network): persisted-store construction + state
  surviving a fresh service instance; fetch applies rules and a
  subsequent `extractInfo` observes the rewrite at dispatch; the switch
  set (defaults and override) in the PageContext extras; version-equal
  ⇒ skip with the store untouched and nothing recorded; master-switch
  off ⇒ no rewrite at extraction; HTTP-500 fetch failure recorded on
  client + service with extraction proceeding fail-open; staging
  selection by the persisted `api` preference; `FileKeyValueStore`
  round-trip of URL keys and typed values.
- **Doc fix (K8.4 minor finding).** The K7-B5 text's `MovieVideoConfig`
  attribution is corrected above: the caller is
  `ui/components/FormatPickerDialog.kt`; only the failure-store drain
  is in `Main.kt`.

**Row 20 closure.** Both halves are now shipped behaviour: the
availability gate (PARITY since K7-B6) and online config — client
constructed by the shipped service over a persisted store, fetched at
startup, rules applied at the extraction entry, switches flowing into
PageContext. The parity matrix itself is closed by the coordinator,
not edited here.
