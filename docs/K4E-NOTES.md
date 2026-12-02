# Wave K4e — Faithful closure of the SABR wave's last documented approximations (notes for EXTRACTOR-IMPL.md merge)

This file is the K4e agent's doc contribution, written separately because
EXTRACTOR-IMPL.md is owned by the coordinator this round, who merges this
in. Evidence base: EXTRACTOR-RE.md §8.2 (appended 2026-12-02) plus the
decompiled sources it cites — jadx-artifacts7 filtered/classes4
(`o/g3d.java`, `o/oi9.java`, `o/wj6.java`, `o/uj6.java`,
`com/snaptube/extractor/pluginlib/models/AudioTrack.java`,
`com/snaptube/extractor/pluginlib/youtube/YoutubeCodec.java`,
`com/snaptube/extractor/pluginlib/youtube/Parser.java`,
`com/snaptube/extractor/pluginlib/youtube/SabrFormatStrategy.java`),
jadx-artifacts8 filtered/classes/o (`m9d.java`, `kj3.java`, `vqb.java`),
and jadx-artifacts6 `com/snaptube/extractor/pluginlib/sites/Youtube.java`
(`z()` ~1121, `g0()` ~942, `W()` ~267).

## What landed

| File | Content |
|---|---|
| `extractor/YouTubeCodecTable.kt` | `YouTubeCodecInfo.sabrSupport` (defaulted `false`) + the flag set on 48 of 112 entries (Task 1) |
| `extractor/AudioTrackLogic.kt` (new) | Ports of `vqb.b`, `m9d.J`, `g3d.j`, `g3d.d`, `g3d.l`, `g3d.f`, `g3d.g` |
| `extractor/sabr/SabrPairedAudio.kt` (new) | Port of `oi9.d` (+ its `a`/`b`/`c` helpers) |
| `extractor/sabr/SabrFormatStrategy.kt` | Faithful `isSabrEligible` (`wj6.i()`), truncated drop in `shouldDrop`/`filterMediaItems`, `codecEntryFor`, paired audio via `SabrPairedAudio` (the `VideoAudioMuxPairing` reuse is gone) |
| `extractor/OriginalTrackGraft.kt` (new) | Port of `Youtube.z()` / `g0()` / `W()` as a testable function with an injected re-extract lambda |
| `model/MediaModels.kt` | `FormatOption.audioTrackMember` / `audioIsDefault` / `audioIsOriginal` (all defaulted `false`) |
| `extractor/YouTubeStreamingParser.kt` | Populates the three audio-track flags; flattens `audioIsDefault` + the raw `audioTrack` entry |
| `extractor/YouTubeExtractor.kt` | `truncatedFilterEnabled: Boolean = true` constructor param wired to the filter; TODO block replaced by the graft wiring (`applyOriginalTrackGraft`) at all three extract() success paths; class-doc note updated |
| `src/test/kotlin/com/snaptube/desktop/OriginalTrackAndPairingTests.kt` (new) | 16 tests (see "Tests" below) |

Android modules untouched; no new dependencies; every new constructor /
function parameter has a default, so the public API stays compatible.

## Task 1 — codec table `sabrSupport`: extraction method + result

- **Constructor position (evidence):** in `YoutubeCodec.java` the field
  is declared `private final boolean isSabrSupport;` and the 11-arg
  constructor ends `...(boolean z, int i3, int i4, int i5, boolean z2)`
  with `this.isSabrSupport = z2;` — i.e. `isSabrSupport` is the **last**
  constructor parameter. The 10-arg constructor delegates with
  `this(..., false)`, so every entry built with 10 args has
  `sabrSupport == false`.
- **Method:** mechanical parse of every `new YoutubeCodec(...)` call in
  the decompiled source (balanced-paren scan, top-level comma split),
  in source order; the resulting 112 enum names were matched 1:1, in
  order, against the desktop table's 112 entries (the `// NAME`
  comments) — **zero name mismatches**, which validates the alignment.
- **Ambiguity: none.** Every 11-arg call site passes the literal
  `true` as the last argument; no entry passes a variable or constant
  expression for that parameter. (Constants like
  `SnapAdConstants.SUCCESS_CODE` appear only in the recommendBitrate
  position of 10-arg calls, where they cannot affect this flag.)
- **Result: 48 of 112 entries are `sabrSupport == true`.** Shape of the
  result, for sanity: all of MP3/OPUS 50K–160K and M4A_128K among the
  audios (MP3/M4A 48K, all 256K audios, and every mock entry are false);
  among videos, the origin + mux entries of each rung are mostly true
  while the 394/395/396/397/398/212 secondary entries are false;
  2K/4K base entries are false but their 60FPS entries are true; MP4_8K
  and MP4_8K_VIDEO_ONLY are true, the other 8K entries false; all
  Vimeo/INS/Musically/Facebook/Mobiuspace/HLS/mock-MP4 entries false.

## Task 2 — faithful SABR eligibility + truncated test

- **Eligibility:** `wj6.i()` is `a.isSabrSupport()` on the format's
  codec. `SabrFormatStrategy.isSabrEligible` is now exactly
  `codecEntryFor(format)?.sabrSupport == true`. `codecEntryFor`
  mirrors how the parser resolved the format's entry: the parser sets
  `FormatOption.codecStandard` to the resolved entry's tag, so the
  **tag-exact** entry (`YouTubeCodecTable.forTag(codecStandard)`) wins
  when present; the itag lookup (`forItag`, origin-entry-preferred) is
  the fallback for formats without a tag. This matters where entries
  share an itag with different flags (e.g. itag 140: the mock MP3 entry
  is false, the origin M4A entry the parser resolves is true).
- **Truncated composition (evidence):** the decompiled
  `SabrFormatStrategy.filterMediaItems` computes `boolean zG =
  g3d.g(next)` for every format and drops when `c(next, zG)` is true;
  `c(wj6, truncated)` = `f == "0"` OR type-unsupported OR `truncated`
  OR `shouldRemove`. Desktop `shouldDrop(format,
  truncatedFilterEnabled)` reproduces that order: zero-bytes, then
  truncated, then per-strategy `shouldRemove`. The OTF-type branch
  remains inert (no desktop `type` carrier — unchanged from K4c).
- **`g3d.g` port** (`AudioTrackLogic.isTruncatedFormat`): gates are
  `kj3.b()` (parameter, see below), `!wj6.o`, non-empty downloadUrl;
  then `g3d.f(clen, bitrate, durationSec)` = all three > 0 AND
  `clen < (bitrate/8 * durationSec) * 0.1`.
- **Desktop field mappings (each an interpretation, with its reason):**
  - `kj3.b()` := the new `truncatedFilterEnabled` parameter.
    `kj3.b()` reads remote-config key
    `"key.is_ytb_truncated_format_filter_enabled"` with **default
    TRUE**; there is no desktop remote-config carrier, so it is a
    `SabrFormatStrategy.filterMediaItems` / `shouldDrop` parameter
    (default `true`) and a `YouTubeExtractor` constructor parameter
    `truncatedFilterEnabled: Boolean = true`, passed through at the
    K4c filter call site in `attemptClient`.
  - `!wj6.o` := always satisfied. `wj6.o` is a
    downloadUrlAlreadyFailed-ish boolean the host sets after a failed
    download attempt; no desktop carrier exists, so it is treated as
    false and this gate never vetoes.
  - clen := `FormatOption.estimatedBytes` first (the `wj6.f` field),
    the URL's `clen` query parameter only when the field is <= 0 —
    the original's exact precedence. Caveat carried over from K4c:
    for video-only formats `estimatedBytes` is mux-adjusted (video +
    best-audio bytes) by the parser's `buildAllFormats`; it is used
    anyway as the only clen carrier.
  - bitrate := `abrKbps * 1000`. The original tries positive-long
    (`wj6.h` = averageBitrate) then positive-long (`wj6.i` =
    bitrate); the desktop parser already collapsed that precedence
    when deriving `abrKbps` (`averageBitrate ?: bitrate`), so the
    single carrier is used. One further collapse inside the parser:
    for AUDIO formats `abrKbps` prefers the codec table's
    `bitrateKbps` when positive, so an audio format's truncated
    bitrate can be the table value rather than the JSON value.
  - durationSec := the URL's `dur` query parameter **only**.
    `FormatOption` carries no per-format approxDurationMs (the parser
    reads it only for the info-level duration), so the original's
    primary source (`wj6.j` / 1000) has no desktop carrier and the
    fallback is the only source. Consequence: a format whose URL has
    no `dur` parameter is never truncated on desktop.
  - downloadUrl gate := `FormatOption.downloadUrl`. In the original
    `wj6.c` also holds the cipher's extracted base URL, so a cipher
    format can be truncated there; on desktop a cipher format's
    `downloadUrl` is null until deciphering and the filter runs
    before deciphering, so cipher formats are never truncated. (The
    base URL exists inside `signatureCipher` but is not a separate
    carrier.)

## Task 3 — `oi9.d` paired-audio port

`SabrPairedAudio.pickPairedAudio` ports `oi9.d` step for step:
null when the selected format is audio (`wj6.h()`) or the list is
empty; candidates = audio formats whose codec entry `isSabrSupport`;
`g3d.l(candidates)` (ported as `AudioTrackLogic.preferredAudioSubset`)
replaces the candidate list **only when non-empty** — note `g3d.l`
itself returns the original-flagged subset if non-empty ELSE the
default-flagged subset, **possibly empty**, and oi9.d's non-empty
check is on that combined result; container match on webm-ness
(`oi9.c`: mime contains "webm", case-insensitive); keep `oi9.b`
(lastModified non-empty AND NOT (audio-track member AND xtags
empty)); pick the maximum by `oi9.a` (first maximum wins ties, as in
the original's iterator scan).

Desktop mappings:

- mime (`oi9.c`: `wj6.y` else codec mime) := `FormatOption.mimeType`
  when non-blank, else a mime synthesised from the codec entry as
  `"audio/"+container` or `"video/"+container` by kind — the desktop
  codec entry carries the container (the source mime's subtype), not
  the full mime string. Webm-ness is unaffected by the prefix.
- bitrate (`oi9.a`: positive(`h`) else positive(`i`) else codec
  recommendBitrate × 1000) := `abrKbps * 1000` when positive, else
  codec `bitrateKbps * 1000` — the h-then-i precedence was already
  collapsed into `abrKbps` by the parser (same collapse as Task 2),
  and `bitrateKbps` is the desktop carrier of recommendBitrate.
- **Per-format audio-track flags (wj6 q/r/t) — what the decompiled
  parser actually sets** (Parser.java `parseMediaItem` +
  `fillAudioTrackInfo`, jadx-artifacts filtered set):
  - `q` = `map.get("audioTrack") != null` — the format JSON carried
    an audioTrack object at all. Desktop: `audioTrackMember`,
    populated from the flattened map's `audioTrack` entry (the K4e
    parser now keeps the raw entry, as the original's flattened map
    does).
  - `r` = `fillAudioTrackInfo`'s `optBoolean("audioIsDefault")`.
    Desktop: `audioIsDefault`, flattened out of the audioTrack JSON
    alongside the previously-flattened displayName/id.
    (`fillAudioTrackInfo` also reads `isAutoDubbed` → `wj6.s`,
    `id` → `wj6.v`, `displayName` → `wj6.x`, `languageCode` →
    `wj6.w`; none of s/v/x/w has a K4e consumer, so only r was added.)
  - `t` is **not** a JSON flag: `parseMediaItem` sets it only when an
    audioTrack entry exists, as `t = g3d.d(g3d.i(wj6.n, wj6.c))` —
    the track type derived from the format's xtags/URL is "original".
    Desktop: `audioIsOriginal` = member AND
    `isOriginalTrackType(trackTypeFromUrl(baseUrl)?.first)`, where
    baseUrl is the parser's `wj6.c` equivalent (direct URL or the
    cipher's extracted base URL). **Partially unfaithful:** `g3d.i`
    falls back to `g3d.p(xtags, "acont")` — Base64-decoding the
    format's xtags field as a Square Wire XTags proto — when the URL
    yields no type. The desktop has no XTags proto carrier/decoder,
    so `t` is URL-derived only; a format whose URL lacks an
    `xtags=acont=…` parameter but whose xtags proto says "original"
    reads as non-original on desktop. When neither q/r/t can fire
    (no audioTrack JSON — the common single-track case), `g3d.l`
    returns an empty list and oi9.d proceeds with the full candidate
    list, exactly as in the original.
  - The desktop parser's flattening reads the audioTrack fields only
    when `audioTrack` is a JSON object (the real Innertube shape);
    if a client ever sent it as a pre-stringified JSON string, q
    would still be set but r would read false. The original's
    `m9d.G` flattening + `fillAudioTrackInfo(JSONObject(str))`
    handles that shape; no observed client sends it.
- **Not applied:** `g3d.a` / `g3d.c` list reordering (the
  q-subset/original-subset move-to-front over `uj6.i` and the
  `uj6.j` carrier list). The desktop `ExtractedMediaInfo` has no
  `uj6.j` counterpart and no consumer reorders `allFormats` by track,
  so there is nothing truthful to apply it to; `g3d.l` (the subset
  computation oi9.d needs) IS ported and used.

## Task 4 — the `_original_track` graft (K1 TODO closed)

- **`m9d.J` port** (`AudioTrackLogic.trackTypeFromUrl`): reads the
  URL's `xtags` query parameter via the `vqb.b` port (URL-decoded,
  "" when absent/failing); split on ':'; entries split on '=' with
  limit 2; `acont` → first, `lang` → second; null when xtags is
  empty or both values are empty. The one inference §8.2 records is
  kept: the original compares the second key against
  `GuardianManager.LANG`, whose literal is outside the filtered set;
  "lang" is the standard xtags key paired with "acont".
  `g3d.j` = `.first`; `g3d.d` = equality with
  `AudioTrack.TYPE_ORIGINAL` ("original").
- **`z()` port** (`OriginalTrackGraft.apply`): a testable internal
  function taking the winning `ExtractedMediaInfo`, the candidate
  client list, and a re-extract `suspend (YouTubeClientConfig) ->
  ExtractedMediaInfo?` lambda. Semantics ported exactly: audio
  formats = `allFormats` with `group == AUDIO` (the `y3d` =
  isAudio predicate); empty → unchanged; first audio's URL track
  type empty/null or original → unchanged; then, for each
  `supportMultiAudioTracks` client in order: failure (exception or
  null) → next client (the original catches Throwable per client);
  success with NO audio formats → **stop, return unchanged**;
  success with audio → `g0` graft + `extractorType +=
  "_original_track"` + return.
- **`g0()` port** (`OriginalTrackGraft.graft`): for each target audio
  format, the first source audio format with an equal tag (`W` =
  TextUtils.equals on tags; desktop: `codecStandard` equality,
  falling back to `formatId` when codecStandard is blank) such that
  `g3d.e(null, source.downloadUrl)` — with the xtags-proto argument
  null this reduces to "the source URL's track type is original" —
  replaces the target at its index. **Only `allFormats` is grafted:**
  the original's Format list is the single format list; the desktop
  quick lists are desktop-only synthetic choices with no original
  counterpart (and their entries are not the parsed formats z/g0
  operate on).
- **Wiring:** `YouTubeExtractor.extract()` applies the graft at all
  three success returns (normal winner, TV-fallback-with-grafted-
  title, and the kept TV fallback). The re-extract lambda re-runs
  `attemptClient` behind the same gates the sweep applies (host
  gate, onesie skip, player-API only); a gated client yields null =
  a failed re-extract. The candidate list is the full
  `buildCandidateList` result, as in the original (z receives the
  site's client list, not just the untried remainder — a client that
  already ran can be re-run by the original too, since `A()` is a
  fresh extraction).
- **Pipeline-position / ordering note:** in the desktop flow the
  winner has already been deciphered, SABR-converted and
  POT-appended inside `attemptClient` before the graft runs, and the
  re-extracted source client's formats have been through the same
  full pipeline — so grafted formats arrive fully processed, as in
  the original (whose z() likewise runs on the post-`Parser.parse`
  result and grafts formats from a second full extraction). One
  divergence: the original's `y()` wrapper also gates z() on a host
  predicate (`un4.t()`, not recovered; likely a host kill-switch)
  and on the client list being non-empty; the desktop has no such
  carrier, so the graft runs whenever a winner exists (a non-empty
  candidate list is guaranteed by construction). The extractorType
  suffix lands on `ExtractedMediaInfo.extractorType`, which
  `attemptClient` set from the winning client — the same field the
  original suffixes.

## Tests

`OriginalTrackAndPairingTests` (16 tests), all network-free:

- Codec table: 112 entries, exactly 48 `sabrSupport == true`;
  true/false spot checks by itag and by tag (140/249/137/`_youtube_hd_8K`
  true; 18/139/141/264/`394` false); strategy eligibility through the
  tag-exact resolution, including an unknown itag.
- Truncated: clen below / at / above the 10% line at
  bitrate 128 kbps × 100 s (threshold 160 000; the at-line case
  asserts the strict `<`); flag disabled; zero bitrate / missing
  `dur` / null and empty URL; clen precedence (field beats URL param,
  URL param used when the field is ≤ 0); the drop running before
  `shouldRemove` under FORCE_SABR (and not running when disabled).
- `m9d.J`: acont+lang, acont only, lang only, missing xtags, empty
  xtags, malformed entries (`foo:bar`, `acont=:lang=`), null/empty
  URL, percent-encoded xtags; `g3d.d` / `g3d.j` spot checks.
- `oi9.d`: non-SABR audio excluded (itag 141); original-track subset
  preferred over a higher-bitrate plain track, plus `g3d.l` directly
  (original subset / default subset / empty); webm container match
  and mismatch, including the container-derived mime fallback when
  `mimeType` is blank; `b()` rejection on missing lastModified and on
  member-without-xtags (and acceptance with xtags); max-bitrate pick
  among webm audios; audio-selected → null; empty list → null.
- `z()` graft with fake re-extract lambdas: already-original → no
  re-extract call (and no-audio → no call); non-original + graft
  success → audio replaced, video untouched, `_original_track`
  suffix, non-multi clients never called; source without audio →
  stop, unchanged, second multi client NOT tried; first client
  throwing → second client tried (and null-returning first client
  likewise); non-matching/non-original source tags are not grafted
  while the suffix is still applied (g0 ran, replaced nothing).

The pre-existing K4c strategy test
(`parserCarriesSabrFieldsAndForceSabrConverts`) still exercises the
new pairing: itag 140 is SABR-supported, container-matched and
lastModified-carrying, so the descriptor's audio triple is unchanged.

## Left unfaithful, and why

1. `g3d.p` XTags-proto fallback for track type (affects `wj6.t` and
   `g3d.e`'s xtags argument): no XTags proto carrier/decoder on
   desktop; URL-derived track type only. (Tasks 3/4.)
2. Truncated test's duration: URL `dur` param only — no per-format
   approxDurationMs carrier on `FormatOption`. (Task 2.)
3. Truncated test on cipher formats: never fires — `wj6.c`'s cipher
   base URL is not a desktop carrier at filter time. (Task 2.)
4. `wj6.o` veto in `g3d.g`: treated as false — no desktop carrier.
   (Task 2.)
5. `g3d.a`/`g3d.c` reordering + `uj6.j`: not applied — no desktop
   carrier list exists. (Task 3.)
6. z()'s host gate `un4.t()`: not ported — unrecovered host
   predicate, no desktop carrier. (Task 4.)
7. AudioTrack-as-string JSON shape: q set, r reads false. No
   observed client sends it. (Task 3.)

## Proven vs unproven boundary

Everything above is proven only against hand-built fixtures, the
decompiled-source extraction, and fake re-extract lambdas — no live
extraction, no live SABR session, and no real multi-audio-track
player response has exercised the new flags, the truncated drop, the
oi9.d pairing, or the graft. The sabrSupport extraction is
source-proven (mechanical parse, 112/112 name-aligned, no ambiguous
entries) but its effect on live format lists is unproven. As with
K4a–K4d, the whole stack remains LIVE-UNPROVEN until a real session
runs.
