# Wave K4c — SABR playback source + integration (notes for EXTRACTOR-IMPL.md merge)

This file is the K4c agent's doc contribution, written separately because
EXTRACTOR-IMPL.md is owned by another agent this round. The coordinator
merges this into EXTRACTOR-IMPL.md.

## What landed

| File | Content |
|---|---|
| `extractor/sabr/SabrDescriptor.kt` | `SabrDescriptor` (port of `o.vi9`) + `SabrUrl` (port of `o.esb`) |
| `extractor/sabr/SabrPlaybackDataSource.kt` | Data source port + nested `ErrorInfo` / `SabrPlaybackTerminalException` + the `UmpException.toSabrTerminalException()` conversion |
| `extractor/sabr/KtorSabrTransport.kt` | `KtorSabrTransport : SabrTransport` |
| `extractor/sabr/SabrFormatStrategy.kt` | Strategy enum + resolve + filter/convert over `ExtractedMediaInfo` |
| `model/MediaModels.kt` | `FormatOption.sabrLastModified/sabrXtags` (defaulted `""`); `ExtractedMediaInfo.sabrUstreamerConfig` (defaulted `""`) |
| `extractor/YouTubeStreamingParser.kt` | Populates the three fields above |
| `extractor/YouTubeExtractor.kt` | Strategy wiring in `attemptClient` + two SABR host-value constructor params |
| `engine/DownloadManager.kt` | SABR branch of the native download path |
| `src/test/kotlin/com/snaptube/desktop/SabrPlaybackIntegrationTests.kt` | 22 tests (see "Tests" below) |

## Descriptor (`vi9` / `esb`) port

- JSON keys exactly per §8.1: required `itag`, `lastModified`, `playConfig`;
  optional `videoId`, `averageBitrate`, `contentLength`, `xtags`,
  `audioItag`, `audioLastModified`, `audioXtags`. Serialisation puts the
  required keys unconditionally and each optional only when non-null
  (`vi9.d`/`vi9.c`). Parse (`vi9.b`): any JSON failure or a missing required
  key returns null for the whole descriptor.
- Parse fidelity detail: the non-audio optionals use `JSONObject.optString`
  semantics — a missing key yields `""`, NOT null (so a descriptor parsed
  from minimal JSON has `videoId == ""`). Only the audio triple passes
  through `vi9.a`'s empty-to-null normaliser. This is deliberate and
  test-asserted.
- URL encoding: the original's producer (`SabrFormatStrategy.b`) builds the
  URL with Android `Uri.Builder.appendQueryParameter("__sabr", json)`,
  which percent-encodes the value; `SabrUrl.buildSabrUrl` mirrors it with
  `URLEncoder.encode` and appends with `&` when the base already has a
  query string (in practice `serverAbrStreamingUrl` always does — the
  original appends via Uri.Builder regardless, which has the same effect).
  `SabrUrl` decodes values with `URLDecoder`, matching Android's
  `getQueryParameter`. The one asymmetry — form encoding writes a space as
  `+` — cannot occur: `SabrDescriptor.toJson()` output (kotlinx
  `buildJsonObject`, compact) contains no spaces and no `+`. Original-app
  URLs and desktop URLs therefore decode identically for the JSON subset
  both produce.
- `SabrUrl` parses the descriptor eagerly in the constructor (the original
  is lazy via `xq5` delegates); the failure is the same
  `IllegalArgumentException("parse SabrParams fail, " + param)`.
- `baseUrl()` removes only the `__sabr` and `pot` parameters and preserves
  every other query segment verbatim (raw/encoded, original order),
  mirroring `mvb.a.a(uri, ["__sabr","pot"])`.
- `audioFormatId()` is `esb.c()`: null when the audio itag or
  last-modified is missing/unparseable; xtags set only when non-empty.
  (The data source does not use it — as in the original build, where
  `SabrPlaybackDataSource` builds only the selected format; it exists for
  parity and for future player-side use.)
- `streamTypes()` is `esb.j()`: `[AUDIO]` iff the codec table entry for
  the itag is audio (desktop: `YouTubeCodecTable.forItag(itag).kind ==
  AUDIO`; the original uses `YoutubeCodec.queryCodec(...).isAudio()` with
  a null codec falling into the non-audio branch — mirrored). A
  `streamTypes(isAudio)` overload takes the test from the caller.

## Data source port

Faithful to the .java, including the quirks:

- State: `ArrayBlockingQueue` capacity 10 of sealed items
  Block/Error/End; current block + `MediaBlockReader`; per-block byte
  counter = `getPosition()`; seen-sequence `HashSet`; `@Volatile` closed
  flag; pending seek. Field letters of the original are noted in code.
- `open(url, startPosition = 0, startTimeMs = 0)` is `suspend` per the
  desktop contract (the original `u(DataParams)` is not; nothing in the
  port needs suspension except launching the helper). It resets via the
  original's `p()`, parses `SabrUrl`, gates the itag on
  `YouTubeCodecTable.forItag` with the exact
  `IllegalArgumentException("unSupported " + itag)`, builds the single
  selected `FormatId{itag, lastModified, xtags}` into the audio slot iff
  the codec kind is AUDIO else the video slot (`e(esb, isAudio)`), and
  constructs the helper as `l(...)` does: baseUrl = `esb.i()`,
  ustreamer config = `esb.l()`, sticky resolution 720, initial PO token
  = `esb.g()` (the URL's `pot=`), videoId argument = `esb.k()` (stored
  unused by the K4b helper, as in the original). `helper.listener = this`
  is the `V(this)` registration; the session runs via `scope.launch`
  (the `w()` submit). The launch swallows the helper's terminal rethrow
  because `UmpRequestHelper.run()` (K4b, documented divergence) delivers
  the outcome to the listener AND rethrows — the data source consumes it
  through the queue.
- Producer (`onFormatReady`, the original's `b(b75)`): drops when closed
  or the format's itag != selected itag; iterates `pendingSorted()` and
  enqueues (blocking `put`, as the original) each block whose sequence is
  not in the seen set, adding it as enqueued.
- `onError`: an `UmpException` is converted by
  `toSabrTerminalException()` (the original's `d()`): errorCode and
  `ErrorInfo.originalErrorCode` are the code as a string; requestRound /
  protectCode / waitTimeMs are extracted from the message with the
  original's exact regexes `requestRound=(\d+)`,
  `protectCode\s*=\s*(\d+)`, `waitTime=(\d+)ms`. A non-UmpException (the
  K4b helper never delivers one; defensive) is enqueued as-is and wrapped
  by read as `IOException("UMP request error", cause)`.
- `onFinish` enqueues End. `close()` is the original's: cancel helper,
  clear queue, offer End, zero position, and zero the pending seek in the
  finally-equivalent position; idempotent.
- `read()` is §5.3-exact, including two decompiled quirks reproduced on
  purpose: (1) the block copy's own return value is ignored — the
  requested `min(remaining, length)` is returned and counted; (2) the
  seek fall-through in `q()`: a seek at/past the block end keeps the skip
  amount at the block's full contentLength (the whole block is skipped,
  read returns 0, the next read moves on). A seek before the block start
  throws `IOException("Seek position " + seek + " is before block start "
  + startDataRange)` with the exact original message. Timeout throws
  `IOException("UMP data read timeout")`; an interrupted poll rethrows
  `IOException("UMP read interrupted", e)` (or -1 when closed), as in the
  original's catch block.
- Desktop testability choice: the queue poll timeout is the constructor
  parameter `readTimeoutMs`, default 20_000 ms = the original's fixed
  20 s. This is the only deliberate configurability divergence.
- `downloadTo(output, onProgress)` is desktop-only convenience (no
  original counterpart): Dispatchers.IO loop, 64 KiB buffer, cumulative
  byte callbacks, `close()` in finally. DownloadManager uses it.
- `DataSourceInfo`/`StreamInfo` are the K4a wire classes
  (`dywx/media_data.proto`): audio-only → `[StreamInfo("audio", AUDIO)]`,
  else `[("video", VIDEO), ("audio", AUDIO)]`, contentLength 0.

## Transport

`KtorSabrTransport(client)` POSTs with `preparePost` + `execute()` (the
streaming shape MtDownloader uses with `prepareGet`) and bridges the
response channel via `io.ktor.utils.io.jvm.javaio.toInputStream`
(ktor-io JVM, Ktor 3.6.2 — the version pinned in build.gradle.kts). No
status check: the original's host-bridged transport hands the response
stream to the parser the same way, and a non-UMP body parses as an
empty/truncated response inside the helper's ladder. The helper closes
the stream with `use`, which completes response consumption.

## Parser wiring (§2.3)

- `FormatOption.sabrLastModified` ← format map key `lastModified`
  (`wj6.g = map.get(Format.Fields.LAST_MODIFIED)` in Parser.java,
  verified in the decompiled source) and `sabrXtags` ← `xtags` (`wj6.n`),
  both copied verbatim as strings.
- `ExtractedMediaInfo.sabrUstreamerConfig` ←
  `playerConfig.mediaCommonConfig.mediaUstreamerRequestConfig
  .videoPlaybackUstreamerConfig` (Parser.java:
  `uj6.t = qf5.j(jSONObject, "playerConfig", "mediaCommonConfig",
  "mediaUstreamerRequestConfig", "videoPlaybackUstreamerConfig")`,
  verified). The K1 parser ignored playerConfig; it no longer does.

## Strategy wiring — where the strategy value comes from (evidence)

Decompiled `SabrFormatStrategy` companion + `ClientConfig`:

- `resolve(clientConfig, serverAbrStreamingUrl)` → `d()`:
  dispatch = `clientConfig.isDispatchSabrLink()` AND url non-empty;
  force = `clientConfig.isForceSabrLinkType()`;
  `e(dispatch, force)`: dispatch+force → FORCE_SABR, dispatch → 
  STABLE_FALLBACK_SABR, else DISABLED.
- `ClientConfig.isDispatchSabrLink()` =
  `Companion.a() || (isUseSabrLink && f())`, where `Companion.a()` is a
  static boolean `b` with a setter (host-set; default false; nothing in
  the filtered plugin sources sets it) and `f()` is the lazy
  `hostSabrSupport = un4.v() && g75.d().g().f()` — host-side
  capability/config state. `isForceSabrLinkType()` = `Companion.a()`
  alone.
- Desktop carriers: the per-client `isUseSabrLink` flag EXISTS in the
  desktop client table (`YouTubeClientConfig.useSabrLink`; true for
  DESKTOP, WEB_SAFARI, ANDROID_VR, ANDROID_VR_UPGRADED,
  REEL_API_ANDROID). The two host values have NO desktop carrier.
  Therefore `SabrFormatStrategy.resolve(clientConfig, url,
  forceSabrFlag = false, hostSabrSupport = false)` takes them as
  parameters, and `YouTubeExtractor` exposes them as the constructor
  parameters `sabrForceFlag` / `sabrHostSupport`, both defaulting to
  false — the original's defaults — so the desktop default strategy is
  DISABLED, exactly what the original resolves with an unset host flag
  and no host SABR support.

## Strategy semantics + the pot-append finding

- Call order in the original `Parser.parse()` (verified in Parser.java):
  `filterMediaItems(playerResponse.i)` → `tryConvert(playerResponse)` →
  `decipher(playerResponse, …)` → `addPoToken(pageContext,
  playerResponse, clientConfig)`.
- POT FINDING: `addPoToken` (Parser.java) iterates ALL formats in
  `uj6.i` and does `wj6.c = Uri.parse(wj6.c).buildUpon()
  .appendQueryParameter("pot", token).toString()` unconditionally
  (when GVS POT is required and a token exists). It runs AFTER
  tryConvert, so a converted SABR URL gets `&pot=<gvs token>` appended
  as a plain query parameter outside the `__sabr` JSON — which is
  exactly what `esb.g()` reads back and `esb.i()` strips. The desktop
  GVS append path (`YouTubeExtractor.appendPot`) already appends `pot=`
  to every format URL the same way, so no change was needed there; SABR
  URLs produced by the desktop strategy receive their `pot=` from that
  existing step.
- Desktop ordering divergence (deliberate, documented in code): the
  filter half runs at the original position (right after parse, before
  decipher), but the convert half runs AFTER decipher and BEFORE the
  GVS pot append. Reason: the desktop `PlayerJsDecipherer` rebuilds a
  cipher format's URL from the cipher's own `url=` base, which would
  silently discard a SABR URL written before it (the original's
  decipher mutates the single `wj6.c` field in place, so the question
  does not arise there). The observable end state — SABR URLs written
  once, pot appended last — matches the original.
- filter/convert operate on the parsed subset of
  `ExtractedMediaInfo.allFormats` (numeric-itag entries). The original
  operates on `uj6.i`, which contains only parsed formats; the desktop
  parser's synthetic quick/MP3 choices in `allFormats` have no original
  counterpart there and pass through untouched.
- `filterMediaItems` drop rule (`c(wj6, truncated)`): contentLength
  zero, or per-strategy `shouldRemove`. Throws
  `ExtractionException(ERR_PARSE = 6, "No valid media items")` when no
  parsed format survives, and `"Only 360P item"` when the sole survivor
  is MP4_360P (itag 18) unless `allowOnly360pResult` — the companion's
  `b(list)` check. It returns the dropped formats' tags (diagnostic;
  the original returns only truncated drops' tags).
- Per-strategy predicates, from the decompiled enum:
  DISABLED: convert = false, remove = !hasDownloadUrl.
  FORCE_SABR: convert = eligible, remove = !eligible.
  STABLE_FALLBACK_SABR: convert = eligible && !hasDownloadUrl,
  remove = !hasDownloadUrl && !eligible.
- Descriptor construction (`b(...)`): the paired audio comes from
  `oi9.d(mediaItem, items)` in the original — NOT recovered. The desktop
  reuses `VideoAudioMuxPairing.pickAudioFormat` over the parsed formats
  (the mux pair for a video-only format, null otherwise), which plays
  the same role. Descriptor field sources on desktop: itag =
  `formatId` (the original passes `wj6.g()`, the format tag — for
  origin formats the tag IS the decimal itag, and `esb.d()` parses the
  field back as an int itag), lastModified/xtags = the new
  `sabrLastModified`/`sabrXtags` fields, playConfig =
  `info.sabrUstreamerConfig` (`uj6.t`), videoId = parsed from
  `info.url` (`uj6.b`), contentLength = `estimatedBytes` (which the
  parser fills from exactly the clen/contentLength keys feeding
  `wj6.f`), averageBitrate = `abrKbps * 1000` (the parser derives
  abrKbps from the averageBitrate/bitrate keys feeding `wj6.h`/`wj6.i`).

## Interpretations (unrecovered originals, desktop equivalents chosen)

1. `wj6.i()` — the per-format SABR-eligibility predicate used by
   FORCE/STABLE — was not in the filtered set. Desktop equivalent:
   `isSabrEligible` = numeric itag AND the codec table knows the itag
   (every parsed format satisfies this by construction, since the
   parser drops unknown itags).
2. `hasDownloadUrl(wj6)` tests `wj6.c`, which holds the direct URL OR
   the cipher's extracted base URL (Parser.parseMediaItem sets
   `wj6.c = str2` in both branches). Desktop equivalent: non-blank
   `downloadUrl` OR `requiresDecipher`.
3. The truncated test `g3d.g(wj6)` and the unsupported-type test
   (`wj6.e == "FORMAT_STREAM_TYPE_OTF"`) have no desktop signal: the
   model carries neither a truncation flag nor the legacy `type` field.
   Both branches are inert on desktop (truncated = false). The
   zero-contentLength branch uses `estimatedBytes == 0`, which conflates
   "clen literally 0" with "clen absent" (the original compares the
   string `wj6.f` to `"0"`); the desktop parser does not retain the
   distinction.
4. `oi9.d` pairing — see above (VideoAudioMuxPairing reuse).
5. `SabrPlaybackTerminalException` allows a null `errorMessage` /
   `errorInfo` in this port (the original's constructor requires
   non-null); the UmpException conversion always supplies both, using
   the original's fallback strings when the source message is null.

## DownloadManager integration

- `executeDownload`'s native branch dispatches on
  `SabrUrl.isSabrUrl(task.directUrl)` (`url.contains("__sabr=")`) to the
  new `executeSabrDownload`, mirroring how the original's player
  dispatches on the descriptor.
- `executeSabrDownload` mirrors `executeNativeDownload`'s shape:
  EXTRACTING → DOWNLOADING with progress mapped from `downloadTo`'s
  cumulative bytes (fraction of the task's totalBytes when known) →
  optional paired-audio mux → optional Classic MP3 conversion →
  COMPLETED; any exception fails the task with the exception's message
  (the data source's terminal exception message included) and there is
  NO silent yt-dlp fallback mid-task — the native path's existing
  failure behaviour.
- The SABR container extension is fixed to `mp4`: a SABR URL carries no
  filename extension (the task record has no container column, the same
  gap noted for the native path in K2), and SABR sessions here are
  MP4-family.
- Paired audio: if `task.pairedAudioUrl` is also a SABR URL it is
  downloaded through its own data-source session to the paired file;
  a non-SABR paired URL keeps the existing MtDownloader step. The
  ffmpeg mux step is unchanged.
- Transport: `KtorSabrTransport` over DownloadManager's existing
  `httpClient` (the same client Mt/HLS use).
- PO token callback: a callback that returns null. DownloadManager has
  no `PoTokenProvider` in reach — `YtDlpService` constructs its
  `YouTubeExtractor` without one — so there is no GVS minter to back a
  refresh. With a null-returning callback, a protect-code refresh fails
  inside the helper as `UmpException(-11, "protectCode = …, refresh
  poToken empty")`, exactly the original's behaviour without a
  provider. The session's initial token is unaffected: it is the URL's
  own `pot=` parameter, read by the data source from the descriptor
  URL. Wiring a real provider later only means passing a
  `SabrPoTokenCallback` backed by `PoTokenProvider.gvsPoToken` in
  `downloadViaSabr`.

## _original_track TODO (§2.2 z()) — outcome: LEFT OPEN, precisely blocked

Re-assessed with the `sites/Youtube.java` source (present in the
artifacts6 filtered set):

- `z()` filters the winning result's formats with the `o.y3d` predicate,
  takes the FIRST such format, computes `g3d.j(format.downloadUrl)` and
  returns early when that value is empty or `g3d.d(value)` is true
  (i.e. the track IS original). Otherwise it re-extracts with each
  remaining `supportMultiAudioTracks` client, grafts via
  `g0(videoInfo, otherInfo)`, and suffixes the extractor type with
  `_original_track`.
- The original-track signal is therefore `g3d.d(g3d.j(downloadUrl))` —
  a track-id derivation from the format URL plus an is-original test,
  both inside `o.g3d`, which is NOT in any filtered artifact set
  (checked artifacts6; `g3d` is referenced by Parser/SabrFormatStrategy
  but its source was never decompiled into the set). The related
  `o.y3d` format filter and the `g0` graft are likewise only visible as
  call sites.
- What the desktop parser CAN see does not substitute: `fillAudioTrackInfo`
  (Parser.java, recovered) reads `audioIsDefault`, `isAutoDubbed`, `id`,
  `displayName`, `languageCode` from the audioTrack JSON — none of these
  is an original flag, and the desktop parser currently flattens only
  `displayName`/`id` out of audioTrack. Guessing that `id` ending in
  some suffix means "original" would be inventing the very predicate
  `g3d.d` implements.
- Missing, precisely: the decompiled sources of `o.g3d` (at least
  `j(String)` and `d(String)`), `o.y3d`'s predicate, and `Youtube.g0`'s
  graft semantics (g0 IS in Youtube.java but its inputs depend on the
  g3d/y3d outputs). One more targeted JADX pass over `o/g3d.java`,
  `o/y3d.java` unblocks a faithful port; the TODO comment in
  YouTubeExtractor.kt was updated with this assessment.

## Tests

`SabrPlaybackIntegrationTests` (22 tests), all fixture/fake-transport:

- Descriptor: full JSON round trip; missing-required → null; empty audio
  triple → nulls (with the optString `""` semantics asserted);
  serialise omits null optionals.
- SabrUrl: all accessors on a hand-built URL with exact base-URL
  stripping (`__sabr`/`pot` removed, other params verbatim); audio
  stream types; bad/missing descriptor → the original exception message.
- Data source end-to-end (scripted UMP: FIM 42 with field4 = last seq,
  header 20, data 21 ×2, end 22): video open → stream infos
  [video, audio]; reads return the exact concatenated bytes in 4-byte
  slices, then -1; `getPosition()` tracks per-block reads (6 after block
  1, 4 mid-block-2). Audio itag open → [audio] only. `downloadTo` writes
  byte-identical content and reports cumulative progress.
- Dedup: a second round resending sequence 1 does not duplicate bytes
  (seen set); exactly 2 transport posts.
- Errors: a SabrError part (44) → read throws
  `SabrPlaybackTerminalException` with errorCode "-1" and the "[7] …"
  message; six empty protect-3 responses with a working token callback
  drive the helper to its -11 SPS cap and the terminal's ErrorInfo
  parses to requestRound 1 / protectCode 3 / waitTimeMs 0; the
  conversion function is also unit-tested directly against both the -10
  and -11 message shapes.
- Seek: startPosition inside the block starts reads at the offset byte;
  startPosition before the block's startDataRange throws the exact
  IOException message; startPosition at the block end exercises the q()
  fall-through (read 0, then -1).
- Timeout: `readTimeoutMs = 300` with a never-completing transport →
  `IOException("UMP data read timeout")`.
- Unsupported itag → `IllegalArgumentException("unSupported 99999")`.
- KtorSabrTransport with MockEngine: POST method, Content-Type header
  and raw body asserted; the returned stream yields the response bytes.
- Strategy at parser level: a hand-built player-response JSON
  (serverAbrStreamingUrl + itag 137/140 formats with
  lastModified/xtags + playerConfig ustreamer config) parses with all
  SABR fields populated; FORCE_SABR converts the 137 format's URL to a
  SABR URL whose descriptor parses back to the same
  itag/lastModified/xtags/videoId/playConfig with the audio triple set
  from the paired 140 format; DISABLED leaves the direct URL.
  `resolve()` is unit-tested against the original's decision table
  (host flag / host support / useSabrLink / empty URL).

## Proven vs unproven boundary

Everything above is proven only against hand-built fixtures, fake
transports and MockEngine. A real `serverAbrStreamingUrl` session
against YouTube — a live player response whose formats actually convert
(requires the host SABR flags, which default off), a real UMP response
stream, real protect-code/token-refresh behaviour, and a real SABR
download through DownloadManager — remains LIVE-UNPROVEN, as does the
whole K4a/K4b stack beneath it.
