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
| Signature (`sig`) / `nsig` deciphering | **NOT YET — Wave K2.** Formats whose URLs carry a cipher are flagged `requiresDecipher` and are **not downloadable natively yet**; yt-dlp fallback covers them in practice. |
| PO token | **Interface seam only — Wave K3.** No token is generated yet. |
| SABR | **Inventory only — later wave.** The recovered Square Wire surface (59 messages) is catalogued; no SABR streaming is implemented. |
| `mtdownload` / HLS native download path | **Wave K2.** |
| Plugin loader | **Wave K3**, with **signature verification as a deliberate hardening divergence**: the original loader performs no signature verification; ours will. |
| `server_extract` | **Intentionally NOT implemented** — dead in the reverse-engineered build; reproducing it would be fiction, not parity. |

### Desktop-infeasible (cannot be implemented on desktop, by construction)

- **AndroidPoTokenGenerator internals** — device/Google-side; the generator
  runs inside Google's Android stack, not in app code we can reproduce.
- **BotGuard VM program** — server-issued; the program is delivered by
  Google's servers per-session and is not present in the app to port.
- **Onesie transport** — the `o.vu7` endpoint/mechanism was not recovered;
  there is nothing faithful to implement against.
- **`x-goog-api-key` value** — unrecoverable from the build; the header slot
  is known, the value is not, and inventing one would be fabrication.
