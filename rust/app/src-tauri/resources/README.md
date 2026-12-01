# Bundled resources — the browser Native Messaging host

This folder is shipped with the app by the Tauri bundler (see
[Bundling](#bundling-note-for-tauriconfjson) below). It currently contains
exactly one payload file:

| File | What it is |
|---|---|
| `snaptube-native-host.py` | The Native Messaging host that lets the Snaptube browser extension talk to the desktop app even when the app is not running yet. |

## Copied unchanged — do not port it, do not "improve" it

`snaptube-native-host.py` is **not** a Rust rewrite. Per the binding
library-for-library mapping (`rust/docs/LIBRARIES.md`, "Non-Kotlin parts of
the repo"), it is copied **unchanged** from the Kotlin app:

```
src/main/resources/snaptube-native-host.py      (Kotlin app resource)
extension/native-host/snaptube-native-host.py   (same script, extension copy)
        │
        └── copied byte-for-byte ──►  rust/app/src-tauri/resources/snaptube-native-host.py
```

The copy in this folder is byte-identical to
`src/main/resources/snaptube-native-host.py`. That identity is deliberate:
the existing browser extension in `extension/` is also kept unchanged, and
it must keep working against the Rust/Tauri app exactly as it worked
against the Kotlin app. If the host ever has to change, change the Kotlin
original and re-copy it — do not let the bundled copy drift into a fork.

### Runtime requirement: Python 3, standard library only

The host needs nothing but a Python 3 interpreter on the user's machine.
It imports only the standard library —

```
json, os, shutil, struct, subprocess, sys, time, urllib.error, urllib.request
```

— so there are no `pip` installs, no virtualenv, and nothing extra for the
installer to bundle. It starts with `#!/usr/bin/env python3` and must keep
its executable bit where the platform requires one.

## How browsers find it

Browsers never look in this `resources/` folder directly. Discovery goes
through a per-browser **Native Messaging host manifest**:

1. The extension calls `chrome.runtime.connectNative("com.snaptube.desktop")`
   (the host name is the constant `NATIVE_HOST_NAME` in the engine's
   `extinstall` module, and `NATIVE_HOST_NAME` in the extension's
   `bridge-client.js`).
2. The browser looks up a manifest named for that host —
   `com.snaptube.desktop.json` — in its well-known
   `NativeMessagingHosts` directory (Linux/macOS), or under the
   `HKCU\Software\…\NativeMessagingHosts\com.snaptube.desktop` registry
   key (Windows).
3. The manifest's `path` field points at the host launcher, its `type` is
   `stdio`, and it restricts callers via `allowed_origins`
   (Chromium family) or `allowed_extensions` (Firefox family). The browser
   then launches the host process itself and speaks to it over the
   process's stdin/stdout.

Those manifests are **generated at install time, not stored here**:

- `crates/snaptube-engine/src/extinstall.rs` renders the manifest JSON
  (`native_host_manifest`) and plans where each browser expects it
  (`install_plan`, covering Chromium, Chrome, Brave, Edge, Vivaldi,
  Firefox, and LibreWolf).
- The app layer does the actual file writes: the `install_extension`
  Tauri command in `app/src-tauri/src/commands_bridge.rs` (via
  `extinstall::write_manifest`).

Following the Kotlin installer, the manifest points at a copy of the host
in the **app data dir** — `<appDataDir>/snaptube-native-host.py`
(on Windows, a `snaptube-native-host.bat` launcher for it) — e.g.
`~/.local/share/snaptube-desktop/snaptube-native-host.py` on Linux. The
bundled file in this folder is the pristine source that copy is made
from, which is why it has to travel with the installed app.

## What the host does at runtime

The host is a small, one-shot translator between two protocols:

```
Browser extension
    │  Native Messaging: length-prefixed JSON over stdio
    ▼
snaptube-native-host.py          (launched by the browser, one message in,
    │                             one response out, then it exits)
    │  Plain HTTP + JSON
    ▼
Desktop app bridge server  ──►  http://127.0.0.1:17420
```

### Extension side: length-prefixed JSON (stdio)

This is the standard Chrome/Firefox Native Messaging framing, implemented
with `struct`:

- **Read:** a 4-byte little-endian unsigned length prefix
  (`struct.unpack("<I", …)`), followed by exactly that many bytes of
  UTF-8 JSON from `sys.stdin.buffer`. Inbound messages larger than
  8 MiB (or with a missing/truncated prefix) are rejected.
- **Write:** the response JSON is encoded the same way — 4-byte
  little-endian length prefix (`struct.pack("<I", …)`) + payload — to
  `sys.stdout.buffer`, then flushed.

Each invocation reads **one** message, handles it, writes **one**
response object, and exits.

### App side: HTTP to the bridge at 127.0.0.1:17420

The host forwards the request to the desktop app's local bridge server
(the axum server in `crates/snaptube-engine/src/bridge.rs`, the Rust
replacement for the Kotlin `BrowserBridgeServer`):

- **Port:** `17420` by default. Before calling, the host reads
  `bridge.json` from the app data dir (the `SNAPTUBE_APP_DATA_DIR`
  environment variable, or `~/.local/share/snaptube-desktop` by default)
  and uses its `port` value instead when it is a valid port
  (1024–65535).
- **Requests:** `urllib.request` against `http://127.0.0.1:<port><path>`,
  with header `X-Snaptube-Client: native-host` and, for payloads,
  `Content-Type: application/json; charset=utf-8`.
- **Actions:** the incoming message's `action` field selects the bridge
  endpoint. `ping` only probes `GET /api/health`; `share`, `download`,
  `play`, and `extract` POST their `payload` to `/api/share`,
  `/api/download`, `/api/play`, and `/api/extract` respectively
  (`extract` gets a 45 s timeout, the others 5 s); `focus` POSTs to
  `/api/focus`. Unknown actions return
  `{"ok": false, "error": "Unknown action: …"}`.
- **Auto-launch:** if the bridge is not alive, the host starts the
  desktop app first — the executable is resolved from `launcher.json` in
  the app data dir, then well-known install locations, then `PATH` —
  and polls `/api/health` for up to ~14 seconds before forwarding the
  request or reporting the launch failure. This is what makes the
  extension work when Snaptube Desktop is closed.
- **Deep-link mode:** invoked as `snaptube-native-host.py --uri <uri>`,
  the host skips Native Messaging entirely and just launches the app
  with that URI as an argument.

Responses from the bridge are passed back to the extension as the native
message body, so the extension sees the same `{"ok": …, …}` JSON shape it
got from the Kotlin app.

## Bundling note for `tauri.conf.json`

The Tauri bundler only ships files it is told about. For the installed
app to contain this host, `app/src-tauri/tauri.conf.json` **must** list
this folder under `bundle.resources`, e.g.:

```json
{
  "bundle": {
    "resources": ["resources/*"]
  }
}
```

(or `"resources": ["resources/snaptube-native-host.py"]` if listing the
file explicitly is preferred).

> **Status:** at the time this README was written, `tauri.conf.json` had
> **no** `bundle.resources` field yet. Until it is added, installers will
> build and run fine but silently ship **without** the native host, and
> extension → app communication via Native Messaging (including launching
> the app from the browser) will not work on end-user machines. At
> runtime the bundled copy is resolved through Tauri's resource dir
> (`resource_dir` / `BaseDirectory::Resource`).
