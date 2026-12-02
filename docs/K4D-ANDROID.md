# K4D — Android actuals for the platform-bound seams

Wave K4d (companion to `docs/EXTRACTOR-IMPL.md`, which the coordinator
merges this wave's notes into). User order behind the wave: the app is
cross-platform, so anything impossible on desktop but possible on mobile
gets a REAL Android implementation, not a dead seam.

Spec source: `EXTRACTOR-RE.md` §2.5 (esp. §2.5A and §2.5C) in the
snaptube-re tree. K3 built the PO-token providers behind the
`WebViewBridge` seam with a desktop `UnavailableWebViewBridge`; K4d
supplies the Android host for that seam plus the §2.5A player-POT
routing.

## Module layout

```
platform-seams/     plain kotlin("jvm") module — the shared seam contracts
  src/main/kotlin/com/snaptube/desktop/extractor/
    WebViewBridge.kt      (moved verbatim from PoTokenProviders.kt)
    PlayerPotEncoding.kt  (pure-JVM §2.5A flags-11 Base64 encoding)
platform-android/   com.android.library module — the Android actuals
  src/main/java/com/snaptube/desktop/platform/android/
    AndroidWebViewBridge.kt       (real android.webkit.WebView host)
    BridgeCallbackDispatcher.kt   (pure-Kotlin JS-bridge routing)
    JsEvalResult.kt               (evaluateJavascript result unwrapping)
    AndroidPlayerPot.kt           (PlayerPotDelegate + generator)
  src/test/java/...               (JUnit4 JVM unit tests)
```

**Why `platform-seams` exists:** the desktop root module is a JVM
*application* module (Compose Desktop). An Android library cannot depend
on an application module, and the desktop providers cannot depend on the
Android library (wrong direction, and it would drag `android.jar` into
the desktop build). The seam contracts therefore live in a tiny shared
JVM module that both sides depend on:

- root (desktop): `implementation(project(":platform-seams"))` — the K3
  providers compile against `WebViewBridge` exactly as before (same
  package `com.snaptube.desktop.extractor`, so no import changed
  anywhere; `UnavailableWebViewBridge` stayed in the desktop module).
- `platform-android`: `implementation(project(":platform-seams"))` —
  `AndroidWebViewBridge` implements the same interface the providers
  already call.

Versions match the root project: Kotlin 2.4.10, kotlinx-coroutines
1.11.0, JVM toolchain 21.

**Android module choices:**

- AGP `com.android.library` **9.0.0** — the AGP line that pairs with
  the project's Gradle 9.5.1 wrapper. (Fallback if the plugin marker is
  unavailable in CI: AGP 8.13.x.)
- `namespace = "com.snaptube.desktop.platform.android"`,
  `compileSdk = 35`, `targetSdk = 35`.
- `minSdk = 24` — the original's provider selection takes the
  WebView-minter branch only on SDK ≥ 24; below that it falls back to a
  host provider (§2.5B). 24 is therefore the honest floor for a module
  whose purpose is hosting those minters.
- Java/Kotlin compatibility **21** (AGP 9 accepts a JDK 21 toolchain, so
  no 17 fallback was needed).
- The library manifest declares **no permissions**. A WebView needs
  `android.permission.INTERNET`, and that permission belongs to the
  **host app's** manifest — a library must not silently grant itself
  network access. Any app embedding `platform-android` must declare
  INTERNET itself.

## The WebView host (`AndroidWebViewBridge`)

A real `android.webkit.WebView` host implementing `WebViewBridge`:

- **Threading.** All WebView operations are marshalled to the Android
  main thread (`Handler(Looper.getMainLooper())`); results return via
  `CompletableDeferred`. The WebView is created lazily on first load.
  Page loads suspend until `onPageFinished` (a main-frame
  `onReceivedError` fails the load), matching the original's build
  semantics; the K3 providers apply their own timeouts around the calls.
- **`isSupported()` = true.** The original probes WebView support
  host-side before constructing a provider. On Android, a host that
  constructs this class has already decided to host a WebView, and
  `WebView` is a framework class present on every API 24+ device this
  module targets — so `true` is the honest answer. (A device with a
  disabled/removed WebView provider package fails later at view
  creation, surfacing as a build failure, not `webview_unsupported`.)
- **`loadInlineHtml`** (BotGuard path): `javaScriptEnabled = true`,
  `blockNetworkLoads` from the seam argument,
  `userAgentString` from the seam argument,
  `safeBrowsingEnabled = false` on API ≥ 26, bridge registered BEFORE
  `loadDataWithBaseURL(baseUrl, html, "text/html", "UTF-8", null)`.
- **`loadUrl`** (BaseJsPatch embed path): same bridge registration,
  plus `domStorageEnabled` and `databaseEnabled` (the embed page needs
  them per §2.5C), network loads allowed. The seam's `loadUrl` carries
  no UA/blockNetworkLoads arguments, so the WebView default UA is used.
- **Console rule.** `WebChromeClient.onConsoleMessage` forwards
  messages starting with `Uncaught` to the caller's `onConsoleError`
  (the original fails the build with a bad-WebView signal on those).
- **Request interception.** `WebViewClient.shouldInterceptRequest`
  consults the seam's interceptor; a non-null body is served as
  `WebResourceResponse("application/javascript", "UTF-8", body)`
  (BaseJsPatch's patched base.js). The seam handler is a `suspend`
  function and `shouldInterceptRequest` runs on a WebView background
  thread (never the main thread), so it is invoked with `runBlocking` —
  documented in the code; only a non-null handler result intercepts.
- **`close()`** mirrors the original's lifecycle: unregister all
  callbacks, and on the main thread remove the JS interfaces,
  `loadUrl("about:blank")`, `destroy()`. After close, later calls throw
  `IllegalStateException`. Failing *pending provider work* with
  `mint_fail/closed` is the provider layer's contract (K3), not the
  bridge's — the bridge only tears down.

### JS bridge methods (enumerated from the K3 provider code + §2.5C)

The page calls native through `window.<bridgeName>.<method>(...)`. One
dispatcher object is exposed under whatever bridge name the seam
supplies; its `@JavascriptInterface` methods are the union of both
minters' methods:

| Bridge name | Method | Args | Registered by |
|---|---|---|---|
| `PoTokenWebView` (BotGuard) | `downloadAndRunBotguard` | 0 | `BotGuardPoTokenProvider` under the method name (`CALLBACK_DOWNLOAD_AND_RUN`) |
| `PoTokenWebView` (BotGuard) | `onRunBotguardResult` | 1 (`botguardResponse`) | §2.5C step 3 — the page reports the VM run result |
| `PoTokenWebView` (BotGuard) | `onObtainPoTokenResult` | 2 (`identifier`, `poTokenU8String`) | §2.5C step 6 — the page reports the minted token bytes, comma-separated |
| `BaseJsPatchPoTokenBridge` (BaseJsPatch) | `potState` | 2 (`state`, `detail`) | `BaseJsPatchPoTokenProvider` — see the quirk below |

Each `@JavascriptInterface` method is a thin forwarder into the
pure-Kotlin `BridgeCallbackDispatcher` (name → callback map with
register/unregister/clear/dispatch), so routing is JVM-unit-testable
without an Android runtime.

**Seam-shape surprise (K3, bridged here, not silently "fixed"):**
BotGuard registers its callback under the *method* name
(`downloadAndRunBotguard`), but BaseJsPatch registers its `potState`
handler under the *bridge* name (`BaseJsPatchPoTokenBridge` — its
`BRIDGE_NAME` constant), not under `potState`. The Android forwarder
therefore dispatches by method name first and falls back to the active
bridge name. Both K3 registration styles work unchanged; harmonising
the seam is a K3-side decision for a later wave.

Also note the K3 providers currently drive most mint steps through
`evaluateJavascript` (e.g. `runBotGuardAndReport()`,
`obtainPoTokenForIdentifier()`, `mintPotViaPatchedPlayer()` — host-side
page functions), and `onRunBotguardResult` / `onObtainPoTokenResult`
have no K3 registration today: the dispatcher implements them because
the *original's pages* call them (§2.5C), so a host page faithful to
the original works against this bridge. Registrations can be added
provider-side without bridge changes.

### `evaluateJavascript` unwrapping — decision and evidence

Android's `evaluateJavascript` delivers results JSON-encoded: a JS
string arrives double-quoted and escaped, JS null/undefined arrives as
the bare literal `null`. **This bridge unwraps exactly one JSON string
layer** (and maps the bare `null` literal to Kotlin null), because the
K3 providers consume the raw string:

- BaseJsPatch's mint parses the result as a JSON object and reads its
  `pot` field; a still-quoted result would parse as a JSON *string*,
  not an object, and the token would be missed. Its bare-token fallback
  (`raw.takeIf { !it.startsWith("{") }`) is likewise written against
  unquoted results.
- BotGuard interpolates the `runBotGuard…` result directly into the
  GenerateIT request body as the BotGuard response; a quoted/escaped
  form would corrupt the payload.
- The desktop test fake (`FakeBridge` in `PoTokenProvidersTests`)
  returns raw strings, so provider behaviour is specified against the
  raw form.

A JS string whose content is literally `null` arrives quoted and
unwraps to the string `"null"`, so it stays distinguishable from a
genuine null result. The unwrapping is a pure function
(`unwrapEvaluateJavascriptResult`) with JVM unit tests.

## Player POT (§2.5A) — `AndroidPlayerPot.kt`

Honestly split into what is evidenced and what is platform-delegated:

- **Platform-delegated (never faked):** the container bytes themselves.
  In the original they come from `wm.d().c(appContext, visitorData)` →
  a serialized `ServiceIntegrityDimensions` container — Google's
  device-side attestation (SafetyNet/DroidGuard class). No public
  Android API implements it. `PlayerPotDelegate` is the seam: a host
  that legitimately has such a generator supplies it; this code does
  not invent one.
- **Implemented:** `AndroidPlayerPoTokenGenerator.playerPoToken(
  visitorData)` = delegate bytes → `Base64.encodeToString(bytes,
  flags 11)` (`NO_PADDING | NO_WRAP | URL_SAFE` — the exact flags from
  §2.5A). Null delegate, null context, or a null delegate result all
  yield null (token-less); the K3 caller's PReq/PRec logic decides
  fatality, as in the original.
- **Pure-Kotlin twin:** `PlayerPotEncoding.encodeContainer` (in
  `platform-seams`) reproduces flags 11 with
  `java.util.Base64.getUrlEncoder().withoutPadding()` — URL_SAFE is the
  `-`/`_` alphabet in both encoders, NO_PADDING matches
  `withoutPadding()`, and NO_WRAP only suppresses line separators the
  URL encoder never emits. Byte-identical; it exists so the encoding is
  JVM-unit-testable and so the generator's tests can substitute it for
  the Android stub (which cannot encode under a JVM test runner).

## Platform matrix — formerly desktop-infeasible items

| Item | Desktop | Android | Why |
|---|---|---|---|
| PO minting via WebView (host seam) | seam-only (`UnavailableWebViewBridge`; mints fail `webview_unsupported`) | **implemented** (`AndroidWebViewBridge`) | Desktop ships no WebView host; Android has a framework WebView |
| BotGuard VM program execution | seam-only (native Create/GenerateIT HTTP implemented in K3; VM runs in the page) | **implemented as host** — the server-issued VM program executes in the real WebView's JS engine via the K3 page flow | The VM program is opaque server-issued bytecode; it was never "unimplemented code", it needs a real WebView to run in |
| BaseJsPatch mint (patched base.js in a real embed page) | seam-only (the `patchBaseJs` transformation itself IS implemented on desktop) | **implemented as host** — embed page loads in the real WebView, interceptor serves the patched base.js, `potState` callbacks wired | Needs a real player page executing in a WebView |
| Native player POT (§2.5A) | seam-only (returns null; PReq client fails, PRec proceeds) | **platform-delegated** — encoding + routing implemented; attestation core is Google's device-side generator, supplied by the host via `PlayerPotDelegate` or null | No public API on ANY platform; the original's generator is obfuscated Google-side code |
| BotGuard snapshot attestation | not applicable (server-side) | not applicable (server-side) | Produced by Google's jnn service / VM, not by client code on any platform |
| Onesie transport (`vu7`) | future common-code wave | future common-code wave | **Not platform-bound:** Onesie is pure network + crypto (the `su7` AES/HMAC scheme is recovered in EXTRACTOR-RE §8.3). It belongs in shared code when scheduled, NOT in the Android module |

## Verification status

- **Compile-verified:** by CI only (no local builds, per project rule) —
  the `android-host` job in `.github/workflows/ci-release.yml` runs
  `:platform-android:assembleDebug` and
  `:platform-android:testDebugUnitTest`; the desktop `test` job covers
  `platform-seams` through the root module's dependency.
- **Unit-tested (JVM, `testDebugUnitTest`):**
  `BridgeCallbackDispatcher` routing (register → dispatch with args,
  unknown name → false, replace, unregister, clear, zero-arg calls);
  `PlayerPotEncoding` vectors (including bytes that produce `+`/`/` in
  standard Base64, proving URL_SAFE, and padding-stripping);
  `AndroidPlayerPoTokenGenerator` with a fake delegate (token = flags-11
  encoding of the delegate's bytes; null delegate → null; delegate
  returning null → null; null context → null);
  `unwrapEvaluateJavascriptResult` (quoted strings, JSON-object
  payloads, escapes, bare literals, the `null` distinction).
- **Device-unproven:** no Android device or emulator run exists.
  `AndroidWebViewBridge` is real code against the real
  `android.webkit` APIs, but its runtime behaviour — an actual BotGuard
  or BaseJsPatch mint against YouTube from a device — is **unproven**
  and must be labelled as such until a device pass happens. The same
  applies to any real `PlayerPotDelegate`: none exists in this
  codebase, by design (see above).

## Host wiring sketch (for the future Android app module)

```kotlin
val bridge: WebViewBridge = AndroidWebViewBridge(applicationContext)
val provider = PoTokenProviders.webViewProvider(
    httpClient = httpClient,
    apiKey = jnnApiKey,          // supplied by the host; none exists in-tree
    bridge = bridge,
    visitorDataProvider = { /* host's visitorData source */ }
)
// Player POT, only if the host has a real delegate:
// val playerPot = AndroidPlayerPoTokenGenerator(applicationContext, delegate)
```

The host app must declare `android.permission.INTERNET` in its own
manifest.

## Build topology correction (coordinator, after CI fix rounds 1–4)

The original layout above (module inside the desktop root build) did
not survive CI: four consecutive runs (46876120702, 46876409290,
46876684143, 46877030706/46877330249) failed in the Android module's
plugin resolution/decoration — explicit Kotlin plugin versions are
rejected ("already on the classpath with an unknown version", from the
root project's versioned Kotlin plugins), and AGP 9.0.0 removed the
legacy `BaseVariant`/`BaseExtension` APIs the available Kotlin plugin
classes decorate against. The module is therefore a **standalone
Gradle build**: `platform-android/settings.gradle.kts` + its own
wrapper (Gradle 9.5.1), AGP 9.0.0 + Kotlin Android 2.4.10 resolved
cleanly in isolation, `:platform-seams` consumed through a composite
build (`includeBuild` + dependency substitution on
`com.snaptube.desktop:platform-seams`, which is why the seams module
carries a group/version and its own settings file). The desktop root
build no longer includes the Android module at all, so AGP can never
break the desktop CI again; the `android-host` CI job runs the
module's own wrapper (`assembleDebug testDebugUnitTest`).
