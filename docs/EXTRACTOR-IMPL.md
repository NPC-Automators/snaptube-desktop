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
| Signature (`sig`) / `nsig` deciphering | **IMPLEMENTED (standalone path) — Wave K2 Part A.** `PlayerJsDecipherer` deciphers cipher formats and rewrites `n`; not yet wired into the extractor by default (Part C passes a real decipherer). Known gaps: URL_HELPER sigs refused (WebView-only in the original too), n-function name resolution (`o.l9d`) unrecovered — see the K2-A section below. |
| PO token | **Interface seam only — Wave K3.** No token is generated yet. |
| SABR | **Inventory only — later wave.** The recovered Square Wire surface (59 messages) is catalogued; no SABR streaming is implemented. |
| `mtdownload` / HLS native download path | **Wave K2.** |
| Plugin loader | **Wave K3**, with **signature verification as a deliberate hardening divergence**: the original loader performs no signature verification; ours will. |
| `server_extract` | **Intentionally NOT implemented** — dead in the reverse-engineered build; reproducing it would be fiction, not parity. |

## Wave K2 (Parts B/C) — native downloaders, pairing, DownloadManager integration

### mtdownload port status (Part B)

- `engine/MtDownloader.kt` implements the §4.1 multi-thread ranged
  downloader behind `MtDownloadRequest` / `MtProgress`: dynamic
  split-of-largest scheduling, sections-JSON resume, health-score
  throttling, CDN fallback on HTTP 498.
- **Sections-file divergence note:** the original persists resume state as
  a JSON array of `{"start", "length"}` objects only — no URL, no ETag,
  no total size, no hash (§4.1) — and the port keeps exactly that shape.
  The desktop integration stores it next to the output file as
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
- **Onesie transport** — the `o.vu7` endpoint/mechanism was not recovered;
  there is nothing faithful to implement against.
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
- **`o.l9d` (n-function name resolution) is UNRECOVERED.** The original
  resolves the n-function name via the obfuscated `l9d.a(js, sigFuncName)`,
  which was not in the decompiled filter set; neither
  `FunctionExtractor.java` nor `deobfuscation/a.java` evidences a
  pattern-based alternative. `PatternNFunctionNameResolver` therefore
  returns null — no heuristic is invented and none is claimed as parity —
  and `decipherNParam` fails loudly (ERR_DECIPHER via the decipherer) until
  RE recovers `l9d` or a resolver is injected. The resolver is a seam
  (`NFunctionNameResolver`) precisely so a recovered implementation drops
  in without pipeline changes.
- **Other obfuscated helpers not in the filter set** were reconstructed
  only where call sites pin their behaviour: `o.g49`'s int-constructor
  pattern entries (group N = function name, single INPUT arg), `o.yf5.a`
  (brace-matched function remainder, per its two call sites in `b.d`/`b.j`),
  and `o.l9d.c` (n-value extraction, implemented as query-parameter parsing
  + the source's literal value-substring replacement in `a.m`). `o.ne8`'s
  script preamble (`ne8.c`) is omitted and its n-script assembly (`ne8.d`)
  is replaced by the verbatim extracted function definition; if real
  players turn out to need the preamble/helpers, failures will surface as
  ERR_DECIPHER and degrade to the fallback, not as wrong signatures.
