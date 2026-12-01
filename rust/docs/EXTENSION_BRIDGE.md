# Snaptube Desktop — Extension Bridge Protocol

The wire protocol between the **Share to Snaptube Desktop** browser
extension and the desktop app. This document is the reference for the
Rust + Tauri rewrite; it describes the protocol as the shipped
extension already speaks it, so the rewrite stays compatible with the
extension **unchanged**.

| | |
|---|---|
| Sources of truth | Kotlin: `src/main/kotlin/com/snaptube/desktop/engine/BrowserBridgeServer.kt`, `DeepLinkRouter.kt`, `BrowserExtensionInstaller.kt` · Extension: `extension/src/shared/bridge-client.js`, `extension/src/shared/media-utils.js`, `extension/native-host/snaptube-native-host.py` · Rust: `rust/CONTRACT.md` (§ bridge), `crates/snaptube-engine/src/bridge.rs`, `bridge_model.rs`, `deeplink.rs`, `extinstall.rs` |
| Rust implementation | `snaptube_engine::bridge::bridge_router(state)` / `serve_bridge(state, port)` (axum, tokio); DTOs in `snaptube_engine::bridge_model` |
| Transport | HTTP/1.1 + JSON on loopback, Native Messaging (stdio), or the `snaptube://` URL scheme |
| Default port | **17420** (`BrowserBridgeServer.DEFAULT_PORT` in Kotlin, `DEFAULT_BRIDGE_PORT` in `bridge_model.rs`) |
| Bind address | `127.0.0.1` **only** — never a routable interface |

> **Compatibility rule (binding):** the code under `extension/` is not
> modified by the rewrite. Every path, field name, default, status
> code, and fallback behaviour below is therefore fixed by what the
> extension already sends and parses. If the Rust bridge and this
> document disagree with the extension, the extension wins.

---

## 1. Architecture — three ways in

The extension reaches the app through three channels, tried in this
order (`extension/src/shared/bridge-client.js`):

```
Browser extension (Chromium / Firefox builds, from extension/src)
  │
  ├─ 1. HTTP bridge ──────► axum server in snaptube-engine, 127.0.0.1:17420
  │      findActiveBridgePort() probes GET /api/health; all actions are
  │      POST/GET calls under /api/… (see §3).
  │
  ├─ 2. Native Messaging ─► host "com.snaptube.desktop"
  │      (extension/native-host/snaptube-native-host.py, stdlib only)
  │      Used to *launch* the app when the bridge is offline, and to
  │      proxy share/download/play/extract/focus when needed (see §7).
  │
  └─ 3. snaptube:// scheme ► OS protocol handler → running instance
         Last-resort fallback for share / play / download when both
         the bridge and the native host are unavailable (see §8).
```

Inside the app, the pieces are:

- **Engine:** `BridgeState { manager: Arc<DownloadManager>, tools: ToolPaths }`
  wrapped by `bridge_router(state)`; `serve_bridge(state, port)`
  binds `127.0.0.1:port` and serves until the process exits.
- **App (Tauri):** commands `bridge_status() -> {running, port}`,
  `supported_browsers()`, and `install_extension(browser)` expose the
  bridge and the native-host installer to Settings → Browser
  Extension. Deep links arrive through `tauri-plugin-deep-link` /
  `tauri-plugin-single-instance`, are parsed by
  `snaptube_engine::deeplink::parse_deep_link`, forwarded to the
  frontend as the `deep-link` event, and a `Download` action
  auto-enqueues.
- **UI callbacks:** the Kotlin server called `BridgeUiCallbacks`
  (`onFocusApp`, `onOpenFormatSheet`, `onPlayMedia`, `onPlayTask`,
  `onNavigateToDownloadsQueue`, `onShowMessage`). The engine layer has
  no UI, so the Rust bridge acknowledges those actions exactly like
  the Kotlin default no-op callbacks; any real UI reaction (focus,
  format sheet, player) is owned by the Tauri app layer.

---

## 2. Discovery, ports, and the `bridge.json` file

### 2.1 Port selection

- The server prefers **17420**. The Kotlin server tried
  `17420..=17430` in order and used the first port that bound; the
  Rust `serve_bridge` binds the port it is given (0 means the default
  17420).
- The extension does **not** assume 17420. `findActiveBridgePort()`:
  1. reads the user-configured `bridgePort` setting (default 17420),
  2. probes that port, then the next five (`+1..=+5`), then 17420
     again if it was not already in the list,
  3. issues `GET http://127.0.0.1:<port>/api/health` with a ~550 ms
     timeout per port, and accepts the first port whose JSON reply has
     a truthy `ok`.
- Client timeouts (from `bridge-client.js`): health probe ≈ 550 ms,
  generic requests 4 s, share/play 5 s, download 8 s, tasks 2.5 s,
  **extract 45 s** (extraction runs yt-dlp and is slow — do not lower
  server-side work below this budget).

### 2.2 `bridge.json` metadata file

On start, the Kotlin server wrote a metadata file; on stop it deleted
it. The native host and the single-instance forwarder read it to find
the live port without probing.

- Location: `<appDataDir>/bridge.json` (Linux app-data dir:
  `~/.local/share/snaptube-desktop/`, overridable via
  `SNAPTUBE_APP_DATA_DIR` for the native host).
- Shape (`BridgeMetadataFile` in `DeepLinkRouter.kt`):

```json
{
  "port": 17420,
  "pid": 12345,
  "startedAt": 1764566400000,
  "appVersion": "1.0.0",
  "executablePath": "/opt/snaptube-desktop/bin/SnaptubeDesktop"
}
```

| Field | Type | Notes |
|---|---|---|
| `port` | int | Bound port. Readers accept it only if `1024 ≤ port ≤ 65535`. |
| `pid` | long | PID of the running desktop process. |
| `startedAt` | long | Start time, epoch **milliseconds**. |
| `appVersion` | string | App version (`AppInfo.VERSION`); has a default, may be omitted by old writers. |
| `executablePath` | string | Path of the running executable; `""` if unknown. |

Readers that fall back when the file is missing/stale:
`BridgeClient.readBridgePort()` (Kotlin) and `active_bridge_port()`
(native host) both fall back to 17420.

A sibling file, `launcher.json` (`{executable, repoDir, updatedAt}`),
is written by the extension installer and tells the native host which
executable to launch (see §7.3).

---

## 3. HTTP endpoints

Two spellings exist and both must work:

- **`/api/…`** — the spelling the shipped extension actually calls.
  This is the compatibility surface.
- **Bare contract routes** (`/health`, `/share`, …) — the canonical
  routes named in `rust/CONTRACT.md` for `bridge.rs`. The Rust router
  registers them alongside the `/api/…` aliases, so both spellings
  reach the same handlers.

### 3.1 Endpoint table

| Method & path (extension spelling) | Contract alias | Request DTO | Success response | Purpose |
|---|---|---|---|---|
| `GET /api/health` | `GET /health` | — | `BridgeHealth` (§4.4) | Liveness probe / port discovery |
| `POST /api/focus` | — | `{}` (empty) | `BridgeActionResponse`, `action:"focus"` | Bring the app window to the front |
| `POST /api/share` | `POST /share` | `ShareRequest` (§4.1) | `BridgeActionResponse` | Share a URL: format sheet, play, or quick download, per `mode` |
| `POST /api/extract` | `POST /extract` | `ExtractRequest` (§4.2) | Extracted-media JSON (yt-dlp info) | Fetch formats for the in-popup format picker |
| `POST /api/download` | `POST /download` | `BridgeDownloadRequest` (§4.3) | `BridgeActionResponse` (`task`, `tasksQueued`) | Enqueue one, format-chosen, or playlist-batch download |
| `POST /api/play` | — | `PlayRequest` (§4.2) | `BridgeActionResponse`, `action:"play"` | Play a URL in the built-in player |
| `GET /api/tasks` | `GET /queue`, `GET /api/queue` | — | `BridgeTasksResponse` (§4.5) | Live queue for the popup's Queue tab (max 50 tasks) |
| `POST /api/tasks/action` | `POST /queue/{id}/pause`, `POST /queue/{id}/resume`, `DELETE /queue/{id}` | `TaskActionRequest` (§4.2) | `BridgeActionResponse` with updated `task` | Pause / resume / trash / play / open folder for one task |
| `POST /api/cookies` | — | `CookiesRequest` (§4.2) | `BridgeActionResponse`, `action:"cookies"`, `path` | Sync browser cookies (Netscape format) to the app |

Notes on individual endpoints:

- **`GET /api/health`** is the only endpoint the extension calls
  speculatively (during port probing), so it must be cheap, must not
  enqueue or mutate anything, and must return `ok:true` only when the
  bridge is fully up.
- **`POST /api/share`** dispatches on `mode` (lower-cased, default
  `"sheet"`):
  - `sheet`, `choose_format`, `open` → focus app + open the format
    sheet; reply `action:"sheet"`.
  - `play`, `play_audio` → focus app + play in the built-in player
    (`play_audio` = audio-only); reply `action` echoes the mode.
  - anything else → treated as a quick download: the `quick_` prefix
    is stripped and the remainder is the preset (`quick_mp3`,
    `quick_m4a`, `quick_360p`, `quick_720p`, `quick_1080p`,
    `best_video`, `direct`, …); reply `action:"download"` with the
    queued `task` and `tasksQueued:1`.
- **`POST /api/download`** accepts three shapes, checked in this order:
  1. **Playlist batch:** non-empty `playlistItems` **and** a `format`
     → one task per item, all with that format; reply
     `action:"batch_download"`, `tasksQueued:<n>`, no single `task`.
  2. **Format-sheet:** `media` **and** `format` (no `url` needed) →
     one task built from the previously extracted media + chosen
     format, honouring `customTitle` and `subtitleLang`; reply
     `action:"download"`, `tasksQueued:1`.
  3. **Quick:** bare `url` (+ optional `preset`, default `"720p"`) →
     one quick task; reply `action:"download"`, `tasksQueued:1`.
  If none applies (no items/media and an empty `url`) → `400`.
- **`POST /api/extract`** replies `200` with the extracted-media JSON
  object itself (the Kotlin `ExtractedMediaInfo` — the same object a
  format-sheet download later sends back as `media`), or `422` on
  extraction failure. Per-request `cookiesText` takes precedence over
  the app's configured cookies file.
- **`GET /api/tasks`** returns only non-trashed tasks, capped at the
  first **50**, plus `activeCount` (tasks in an active status:
  queued / extracting / downloading / processing in Kotlin;
  `queued` / `running` in the Rust core `DownloadStatus`).
- **`POST /api/tasks/action`** actions (lower-cased): `pause`,
  `resume`, `trash`, `play`, `open_folder`. Unknown task → `404`;
  unknown action → `400`. The contract aliases express the first
  three as path operations on the queue: `POST /queue/{id}/pause`,
  `POST /queue/{id}/resume`, `DELETE /queue/{id}` (cancel/remove).
- **`POST /api/cookies`** writes the Netscape-format `cookiesText` to
  `browser_cookies.txt` in the cache dir; if `setAsDefault` is true
  (the default) it also becomes the app's configured cookies file.
  Empty `cookiesText` → `400`. Separately, a non-empty `cookiesText`
  on share/extract/download is stored as an *ephemeral* session
  cookies file and used for that request only.

### 3.2 Common request behaviour

- **Content type:** `application/json; charset=utf-8` bodies, UTF-8
  throughout. The extension also sends `X-Snaptube-Client:
  browser-extension` on every request (the native host sends
  `native-host`, the desktop forwarder `desktop-cli`); the server
  does not require it.
- **Lenient parsing:** request DTOs ignore unknown keys and default
  missing fields (Kotlin `ignoreUnknownKeys` / `isLenient`); malformed
  JSON → `400 {"ok":false,"error":"Invalid JSON payload"}`.
- **URL handling:** `url` is trimmed, normalised (https added if
  missing, tracking parameters such as `utm_*` / `fbclid` / `si`
  stripped — core `normalize_url`), and rejected unless the result
  starts with `http://` or `https://`. Empty `url` where one is
  required → `400 "Missing url"`.
- **Wrong method** on a known path → `405` with the error shape.
- **Responses** always carry `Content-Type: application/json;
  charset=utf-8` and `Cache-Control: no-store`.

---

## 4. DTOs

All DTOs are JSON objects with **camelCase** field names (serde
`rename_all = "camelCase"` on the Rust side). Rust types live in
`crates/snaptube-engine/src/bridge_model.rs`; the Kotlin originals are
the `@Serializable` classes in `BrowserBridgeServer.kt`.

### 4.1 `ShareRequest` — body of `POST /api/share`

```json
{
  "url": "https://www.youtube.com/watch?v=…",
  "title": "Some Title",
  "mode": "sheet",
  "privateToVault": false,
  "customDir": "",
  "referer": "",
  "cookiesText": ""
}
```

| Field | Type | Default | Notes |
|---|---|---|---|
| `url` | string | `""` | Required in practice; empty → `400`. |
| `title` | string / `null` | `""` / `None` | Title hint from the page. |
| `mode` | string / `null` | `"sheet"` | See the dispatch table in §3.1. |
| `privateToVault` | bool | `false` | Download into the PIN vault instead of the library. |
| `customDir` | string / `null` | `""` | Per-request output directory override. |
| `referer` | string / `null` | `""` | Page referer, passed through to yt-dlp. |
| `cookiesText` | string / `null` | `""` | Netscape cookies for this request only (ephemeral). |

Contract name: `ShareRequest{url:String, title:Option<String>}` —
`url` and `title` are the contract fields; the rest are the extra
keys the extension sends, kept so nothing it sends is dropped.

### 4.2 Small request DTOs

```json
// ExtractRequest — POST /api/extract   (sent as exactly {url, title, cookiesText})
{ "url": "https://…", "title": "", "cookiesText": "" }

// PlayRequest — POST /api/play         (sent as exactly {url, title, audioOnly})
{ "url": "https://…", "title": "", "audioOnly": false }

// TaskActionRequest — POST /api/tasks/action
{ "taskId": "bridge-…", "action": "pause" }   // pause|resume|trash|play|open_folder

// CookiesRequest — POST /api/cookies
{ "cookiesText": "# Netscape HTTP Cookie File\n…", "setAsDefault": true }
```

`CookiesRequest.setAsDefault` defaults to `true` when absent — the
one request default that is not false/empty.

### 4.3 `BridgeDownloadRequest` — body of `POST /api/download`

```json
{
  "url": "https://www.youtube.com/watch?v=…",
  "title": "Some Title",
  "preset": "720p",
  "formatId": null,
  "media": null,
  "format": null,
  "playlistItems": [],
  "customTitle": null,
  "subtitleLang": null,
  "customDir": "",
  "privateToVault": false,
  "referer": "",
  "cookiesText": ""
}
```

| Field | Type | Default | Notes |
|---|---|---|---|
| `url` | string | `""` | Quick shape only; format-sheet and playlist shapes omit it. |
| `title` | string / `null` | `""` | Title hint for the quick shape. |
| `preset` | string / `null` | `"720p"` (Kotlin) | Quick preset label: `720p`, `360p`, `1080p`, `classic_mp3`, `direct`, … Contract field `preset: Option<String>`. |
| `formatId` | string / `null` | `null` | Contract field `format_id`; explicit yt-dlp format id when the caller picked one. |
| `media` | object / `null` | `null` | Previously extracted media (the `/api/extract` reply object). Carried opaquely (`serde_json::Value`) in Rust — its fields are the Kotlin extracted-media shape, not the yt-dlp-shaped core types. |
| `format` | object / `null` | `null` | Chosen format option object from the format picker. Also opaque in Rust. |
| `playlistItems` | array of objects | `[]` | Playlist entries for the batch shape; each entry carries at least `id`, `url`, `title`. |
| `customTitle` | string / `null` | `null` | Rename override for the output file. |
| `subtitleLang` | string / `null` | `null` | Subtitle language to fetch with the download. |
| `customDir`, `privateToVault`, `referer`, `cookiesText` | — | as in §4.1 | Same meaning as on share. |

**Preset spellings:** the extension/Kotlin labels (`mp3`, `m4a`,
`360p`, `720p`, `1080p`, `best_video`, …) and the contract
`PresetKind` names (`fastAudio`, `classicMp3`, `fast360`, `high720`,
`best`) are both accepted; unknown or empty spellings fall back to
the 720p default (`PresetKind::High720`).

### 4.4 Responses — health

Contract shape (`BridgeHealth` in `bridge_model.rs`) — the extension
only checks `ok` before trusting a port:

```json
{ "ok": true, "app": "SnaptubeDesktop", "version": "1.0.0" }
```

| Field | Type | Notes |
|---|---|---|
| `ok` | bool | `true` when the bridge is up. |
| `app` | string | App name (`AppInfo.NAME` in Kotlin). |
| `version` | string | App version. |

The Kotlin server returned an **extended** health object with the
same first field plus diagnostics:

```json
{
  "ok": true, "app": "SnaptubeDesktop", "version": "1.0.0",
  "port": 17420, "ytDlpAvailable": true, "ffmpegAvailable": true,
  "activeDownloads": 1, "totalTasks": 7,
  "themeMode": "Dark", "defaultMp3Bitrate": 192, "downloadDir": "/home/…/Downloads"
}
```

Extra fields are safe: the extension ignores unknown keys, so a Rust
reply may include the extended fields, but it must always include
`ok`, `app`, and `version`.

### 4.5 Responses — action, tasks, error

```json
// BridgeActionResponse — every POST endpoint; unset fields keep
// their defaults and are still serialised (Kotlin encodeDefaults).
{
  "ok": true,
  "action": "download",
  "message": "Queued 720p",
  "url": "https://www.youtube.com/watch?v=…",
  "task": { /* task / queue item, or null */ },
  "tasksQueued": 1,
  "path": ""
}

// BridgeTasksResponse — GET /api/tasks
{
  "ok": true,
  "activeCount": 1,
  "tasks": [ /* ≤ 50 task / queue items, trashed excluded */ ]
}

// BridgeErrorResponse — every failure
{ "ok": false, "error": "Missing url" }
```

- `BridgeQueueItem` (contract DTO, the compact queue projection of a
  core `DownloadJob`): `{id, title, status, progress}` — `status` is
  the core lowercase status string (`queued`, `running`, `paused`,
  `completed`, `failed`, `cancelled`) and `progress` is a percentage
  `0–100`. The Kotlin server serialised its full task object in
  `task` / `tasks`; the extension renders the queue from these fields
  and tolerates the richer object, so either projection is wire-safe
  as long as the names match.
- The extension's fetch wrapper treats any non-2xx reply as an error
  and surfaces the body's `error` string to the user — error replies
  must therefore always use the `BridgeErrorResponse` shape, never a
  bare string or HTML.

### 4.6 Status codes

| Code | When |
|---|---|
| `200` | Success (all endpoints, including queued downloads). |
| `204` | `OPTIONS` preflight (no body). |
| `400` | Malformed JSON, missing/empty `url`, non-http(s) URL, empty `cookiesText`, unsupported task action, download with neither items/media nor URL. |
| `403` | `Origin` present but not an extension origin (§5). |
| `404` | Task action for an unknown `taskId`. |
| `405` | Wrong HTTP method for the path. |
| `422` | `/api/extract` failed to extract media info. |
| `500` | Unexpected server error (still the JSON error shape). |

---

## 5. Origin gate and CORS

The bridge is unauthenticated, so the origin gate is its access
control (Kotlin `isAllowedOrigin` / `applyCorsHeaders`):

- **No `Origin` header → allowed.** This covers curl, the native
  host, and the app's own forwarder, none of which send `Origin`.
- **`Origin` present → allowed only if it starts with** one of:
  `chrome-extension://`, `moz-extension://`, `extension://`,
  `safari-web-extension://`. Anything else (notably any `http(s)://`
  web page) → `403 {"ok":false,"error":"Origin not allowed"}`.
- **CORS on allowed responses:** `Access-Control-Allow-Origin`
  echoes the request origin (never `*`), with `Vary: Origin`,
  `Access-Control-Allow-Methods: GET, POST, OPTIONS` (the Rust router
  also lists `DELETE` for the contract queue route), and
  `Access-Control-Allow-Headers: Content-Type, X-Snaptube-Client`.
- **Preflight:** `OPTIONS` is answered `204` before method routing.
- **Private Network Access:** if the request carries
  `Access-Control-Request-Private-Network: true`, the reply adds
  `Access-Control-Allow-Private-Network: true` — required for a
  Chrome extension page to fetch `127.0.0.1` at all.

Combined with the loopback-only bind, this means: local processes
and installed extensions can use the bridge; web pages cannot.

---

## 6. Compatibility with the existing extension (unchanged)

The rewrite must preserve, byte-for-byte at the JSON level:

1. **Paths** — the `/api/…` spellings of §3.1, including the
   non-RESTful `POST /api/tasks/action` with `{taskId, action}` in
   the body (the extension never calls the contract's
   `/queue/{id}/…` spelling; those are additive aliases only).
2. **Port behaviour** — default 17420, health-probe discovery over
   the following ports (§2.1), and the `bridge.json` file (§2.2) the
   native host and forwarder read.
3. **Field names and defaults** — camelCase everywhere; request
   parsing stays lenient (unknown keys ignored, missing keys
   defaulted, `setAsDefault` defaulting to `true`); response defaults
   are serialised, not omitted.
4. **The `ok` flag contract** — success is `ok:true` in a `200` JSON
   body; failure is a non-2xx status **and** `{ok:false,error:"…"}`.
   The extension keys solely off these.
5. **Timeout headroom** — especially extract's 45 s client budget.
6. **Identity constants** — native host name `com.snaptube.desktop`,
   Chromium extension id `andlgganhnpeicjbpjclaonenjdjlipo`, Firefox
   add-on id `snaptube-desktop@snaptube.local` (§7.2). The Chromium id
   is deterministic (derived from the unpacked extension's key), and
   the native-host manifest allow-lists exactly it.
7. **Header tolerance** — requests arrive with
   `X-Snaptube-Client: browser-extension`; replies must not require
   any header the extension does not send.

What the Rust side changes internally (invisible on the wire): axum
replaces `com.sun.net.httpserver`, the `DownloadManager` /
`DownloadJob` core types replace the Kotlin task model (hence the
`BridgeQueueItem` projection in §4.5), and UI callbacks become Tauri
app-layer concerns (§1).

---

## 7. Native Messaging host

### 7.1 Role and implementation

- The host is a **Python 3, stdlib-only** script,
  `snaptube-native-host.py`. The Kotlin app bundled it as a resource;
  the rewrite bundles it **unchanged** at
  `app/src-tauri/resources/snaptube-native-host.py` (contract
  addendum), and the copy under `extension/native-host/` stays as-is.
- Browsers launch it by the name **`com.snaptube.desktop`**; it speaks
  the standard Native Messaging framing on stdio: a 4-byte
  little-endian length prefix followed by that many bytes of UTF-8
  JSON, one request → one response. Messages over 8 MiB are refused.
- It is a *launcher and proxy*, not a second server: it finds the
  bridge port via `bridge.json` (fallback 17420), checks
  `GET /api/health`, launches the app if needed, and forwards actions
  to the HTTP bridge with header `X-Snaptube-Client: native-host`.

### 7.2 Installation (manifests)

Installed from Settings → Browser Extension (`install_extension(browser)`
Tauri command; engine side: `extinstall::native_host_manifest(browser,
host_path, extension_id)` + `install_plan(browsers)`, pure planning —
the app layer writes the files), or by
`extension/install-native-host.sh`.

- **Manifest JSON** written per browser as `com.snaptube.desktop.json`:
  - Chromium family (`type:"stdio"`, `path` = host script — on Windows
    a `.bat` wrapper — plus
    `allowed_origins:["chrome-extension://andlgganhnpeicjbpjclaonenjdjlipo/"]`).
  - Firefox family (same, but
    `allowed_extensions:["snaptube-desktop@snaptube.local"]`).
  - `description`: `"Snaptube Desktop Browser Native Messaging Host"`.
- **Locations** (Linux): Brave
  `~/.config/BraveSoftware/Brave-Browser/NativeMessagingHosts/`,
  Chrome `~/.config/google-chrome/NativeMessagingHosts/`, Chromium
  `~/.config/chromium/NativeMessagingHosts/`, Edge
  `~/.config/microsoft-edge/NativeMessagingHosts/`, Vivaldi
  `~/.config/vivaldi/NativeMessagingHosts/`, Firefox
  `~/.mozilla/native-messaging-hosts/`, LibreWolf
  `~/.librewolf/native-messaging-hosts/`. macOS uses the analogous
  `Library/Application Support/…/NativeMessagingHosts/` dirs; Windows
  writes the manifests into the app-data dir and points the per-browser
  `HKCU\Software\…\NativeMessagingHosts\com.snaptube.desktop` registry
  keys at them. The Rust `BrowserKind` set is `{Chromium, Chrome,
  Brave, Edge, Vivaldi, Firefox, LibreWolf}`.
- The installer also: copies the host script into the app-data dir
  (marked executable; plus the `.bat` wrapper on Windows), writes
  `launcher.json` (§2.2) recording the desktop executable, and
  registers the `snaptube://` handler (§8.2).

### 7.3 Host message protocol

Request: `{ "action": "…", "payload": { … } }` (`payload` optional).
Response: a JSON object, `ok` first.

| `action` | Behaviour | Response |
|---|---|---|
| `ping` | Health-check the bridge only. | `{ok:true, alive:<bool>, port:<port\|null>}` |
| `launch` | If the bridge is alive, `POST /api/focus` it; otherwise launch the app (executable from `launcher.json`, then well-known install paths, then `PATH`) and poll health every 250 ms for up to ~14 s. | `{ok:<bool>, launched:<bool>, port:<port\|null>, error:"…"}` |
| `share`, `download`, `play`, `extract`, `focus` | Launch-and-wait first if the bridge is down, then proxy `payload` verbatim to the matching `/api/…` POST endpoint (timeout 5 s; `extract` 45 s) and return the bridge's JSON reply as-is. HTTP errors are unwrapped to `{ok:false, error:"<body or message>"}`. | Bridge response object |
| anything else | — | `{ok:false, error:"Unknown action: <action>"}` |

The extension's use of this channel is narrow:
`ensureDesktopBridgeOnline()` sends only
`{action:"launch", payload:{}}` via `sendNativeMessage`, then re-checks
`GET /api/health` on the returned port. The proxy actions exist for
other callers and for the host's own forwarding.

Special invocation: `snaptube-native-host.py --uri <url>` acts as the
`snaptube://` handler fallback on Linux — it launches the desktop app
with the URI as its argument and exits (used by the `.desktop` handler
when no runnable desktop executable is found, §8.2).

---

## 8. The `snaptube://` flow

### 8.1 When it is used

Only as a fallback, and only by three extension helpers in
`bridge-client.js`: when the bridge is offline **and** the native
host did not bring it up (`DESKTOP_OFFLINE`), `shareToDesktop`,
`playInDesktop`, and `downloadViaDesktop` (the latter only when the
payload has a bare `url`) build a deep link with
`buildDeepLinkUrl(action, params)` and open it via the browser's
protocol-handler mechanism. Extract, tasks, task actions, focus, and
cookies have **no** protocol fallback — they fail offline.

### 8.2 Link format

Scheme `snaptube`, host = action, query parameters form-url-encoded,
empty values omitted by the builder:

```
snaptube://share?url=<enc>&title=<enc>&mode=sheet&vault=1&referer=<enc>
snaptube://play?url=<enc>&title=<enc>&audioOnly=1
snaptube://download?url=<enc>&title=<enc>&preset=720p&vault=1&referer=<enc>
```

| Link (as built by the extension) | Parameters |
|---|---|
| `snaptube://share` | `url`, `title`, `mode` (default `sheet`), `vault` (`"1"` if private), `referer` |
| `snaptube://play` | `url`, `title`, `audioOnly` (`"1"` / `"0"`) |
| `snaptube://download` | `url`, `title`, `preset` (default `720p`), `vault`, `referer` |

Registration (done by the installer, §7.2): Linux writes
`~/.local/share/applications/snaptube-desktop-handler.desktop` with
`MimeType=x-scheme-handler/snaptube;` and `Exec="<executable>" %u`
(or `Exec="<host script>" --uri %u` as fallback), then
`xdg-mime default … x-scheme-handler/snaptube`; Windows writes
`HKCU\Software\Classes\snaptube` with a `URL Protocol` value and a
`shell\open\command` of `"<executable>" "%1"`; macOS relies on the app
bundle's `Info.plist`.

### 8.3 Handling inside the app

1. **Single instance:** if an instance is already running, the OS
   handler starts a second process whose only job is forwarding: the
   Kotlin `BridgeClient.tryForwardToRunningInstance()` read the port
   from `bridge.json` (fallback 17420) and POSTed to the running
   bridge — `POST /api/focus` with `{}` for a focus/no-payload link,
   otherwise `POST /api/share` with
   `{url, title, mode, privateToVault, referer}` derived from the
   link (700 ms connect / 1500 ms read timeout, header
   `X-Snaptube-Client: desktop-cli`) — then exited on any 2xx. The
   Tauri rewrite gets the same effect from
   `tauri-plugin-single-instance` + `tauri-plugin-deep-link`: the
   running instance receives the link directly.
2. **Parsing:** `deeplink::parse_deep_link(url)` (port of
   `DeepLinkRouter.kt`) maps the link to a `DeepLinkAction`:
   - `snaptube://download?url=..&preset=..` →
     `Download { url, preset }` (preset optional in Rust; Kotlin
     defaulted it to `720p`),
   - `snaptube://open?url=..` → `OpenUrl(url)` (Kotlin `focus`/`open`
     with no URL = focus only),
   - `snaptube://share?url=..` → `Share(url)`,
   - unknown/missing host → the share flow, as in Kotlin.
   Query values are URL-decoded; the target `url` is normalised and
   validated through core `detect` (`normalize_url` +
   `is_supported_url`) — a missing, blank, or non-http(s)/unsupported
   target is an error in Rust, where every action carries its URL.
   Kotlin additionally mapped the full link vocabulary onto its
   payload (`mode: quick_<preset>` for downloads, `play_audio` for
   `audioOnly=1`, `vault=1/true` → `privateToVault`); the app layer
   applies the same reading when it turns a `DeepLinkAction` into UI
   behaviour.
3. **Effect:** the app focuses, emits the Tauri `deep-link` event to
   the frontend, and acts: `Share` opens the format sheet for the
   URL, `Download` auto-enqueues with the given preset, `OpenUrl`
   opens the URL in the app.
4. A plain http(s) media URL passed as a command-line argument (no
   scheme) is treated as a share/sheet link, as in Kotlin's
   `parseInput`.

### 8.4 End-to-end fallback sequence (share example)

```
User clicks "Share to Snaptube" (app closed)
  → extension probes GET /api/health on 17420…+5        → no answer
  → sendNativeMessage("com.snaptube.desktop", {action:"launch"})
      → host launches the app, bridge comes up on 17420, bridge.json written
      → host replies {ok:true, launched:true, port:17420}
  → extension POSTs /api/share to 127.0.0.1:17420       → format sheet opens
  (if the native host is not installed either)
  → extension opens snaptube://share?url=…              → OS handler starts
    the app with the link → single-instance/deep-link path (§8.3)
```

---

## 9. Worked examples

```http
GET /api/health HTTP/1.1
Host: 127.0.0.1:17420
X-Snaptube-Client: browser-extension

HTTP/1.1 200 OK
Content-Type: application/json; charset=utf-8
Cache-Control: no-store

{"ok":true,"app":"SnaptubeDesktop","version":"1.0.0"}
```

```http
POST /api/share HTTP/1.1
Host: 127.0.0.1:17420
Origin: chrome-extension://andlgganhnpeicjbpjclaonenjdjlipo/
Content-Type: application/json
X-Snaptube-Client: browser-extension

{"url":"https://www.youtube.com/watch?v=…","title":"Some Title","mode":"quick_mp3"}

HTTP/1.1 200 OK
Access-Control-Allow-Origin: chrome-extension://andlgganhnpeicjbpjclaonenjdjlipo/

{"ok":true,"action":"download","message":"Queued Classic MP3",
 "url":"https://www.youtube.com/watch?v=…","task":{…},"tasksQueued":1,"path":""}
```

```http
POST /api/tasks/action HTTP/1.1
{"taskId":"bridge-…","action":"pause"}

HTTP/1.1 404 Not Found
{"ok":false,"error":"Task not found"}
```
