# Snaptube Desktop — Rust + Tauri Rewrite

A ground-up rewrite of Snaptube Desktop in **Rust + Tauri 2**, replacing the
original Kotlin + Compose Multiplatform implementation (21 Kotlin files,
~12,000 lines, in `src/main/kotlin/com/snaptube/desktop/` at the repository
root).

Snaptube Desktop is a media discovery, extraction, download manager, and
player modeled on Snaptube Premium. It searches and downloads from YouTube
and many other platforms, manages a local SQLite-backed library, plays media
in a built-in player, and talks to the existing cross-browser share extension
over a local bridge server.

The original Kotlin code and the browser extension in `extension/` are
**untouched** by this rewrite. The extension keeps working unchanged: the
Rust bridge server speaks the same protocol, on the same address
(`127.0.0.1:17420`), with the same routes.

## Status

> **Wave 1 — written, CI pending.**
>
> This rewrite has been written file-by-file against the binding contract in
> [`CONTRACT.md`](CONTRACT.md), but it has **not yet been verified**: no
> local builds were run, and the first GitHub Actions verdict
> (`.github/workflows/rust-tauri.yml`) is still pending. Until CI is green,
> treat feature parity with the Kotlin app as **unverified** — see
> [`docs/PARITY.md`](docs/PARITY.md) for the feature-by-feature accounting,
> which marks each item's verification state honestly.

## What changed vs. the Kotlin app

| Kotlin / Java | Rust rewrite |
|---|---|
| Kotlin + Compose Multiplatform UI | Tauri 2 + vanilla HTML/CSS/JS frontend (no framework, no build step, no CDN) |
| ComposeMediaPlayer on GStreamer | HTML5 `<video>`/`<audio>` player in the system webview — no GStreamer runtime needed |
| `sqlite-jdbc` via `java.sql` | `rusqlite` with bundled SQLite, WAL mode (`snaptube-db`) |
| kotlinx-coroutines | `tokio` (tasks, semaphore-bounded download queue, broadcast events) |
| Ktor client / `com.sun` HttpServer bridge | `reqwest` + `axum` bridge server on `127.0.0.1:17420` |
| Bundled JVM installers (jpackage) | Tauri bundler — one native binary, no JVM |

Every library and module in the original has a named counterpart in this
rewrite; the full census and mapping live in
[`docs/LIBRARIES.md`](docs/LIBRARIES.md).

Safety and performance ground rules for the whole workspace:

- `#![forbid(unsafe_code)]` in every crate — **zero unsafe code**.
- External tools (`yt-dlp`, `ffmpeg`) are spawned as argv arrays, never
  through a shell.
- Release profile: `opt-level = 3`, fat LTO, `codegen-units = 1`, stripped —
  see [`PERF.md`](PERF.md) for the size/performance strategy.

## Layout

```
rust/
  Cargo.toml                  Cargo workspace (members below) + release profile
  CONTRACT.md                 Binding API contract every file was written against
  README.md                   This file
  PERF.md                     Binary-size / performance / memory-safety notes
  docs/
    LIBRARIES.md              Kotlin/Java library → Rust counterpart census
    PARITY.md                 Feature parity checklist vs. the Kotlin app
  crates/
    snaptube-core/            Pure logic, no I/O (except ID3/subtitle byte
                              transforms): platform detection, site catalog,
                              format/filename/preset/quality helpers, ID3v2
                              tags, subtitle parse/convert, feed model
    snaptube-db/              Persistence: rusqlite (bundled) — downloads,
                              library, settings, search history,
                              subscriptions, vault (argon2 PIN), trash,
                              bookmarks, playlists, stats
    snaptube-engine/          Side effects: yt-dlp/ffmpeg process runners,
                              download manager, axum bridge server for the
                              browser extension, deep links, clipboard
                              monitor, cleaner, thumbnails, feed/search
  app/
    src-tauri/                Tauri 2 binary crate (package `snaptube-app`):
                              command handlers, app state, plugins
                              (deep-link, single-instance, dialog, opener),
                              bundled native-host script in resources/
    ui/                       Vanilla frontend served as-is (frontendDist):
      index.html              Tabs: Download | Play | Settings
      css/                    Dark theme (#0f0f0f, accent #ff5722) + light theme
      js/                     ES modules; all Tauri calls go through js/api.js
```

The frontend mirrors the Kotlin UI: the Download tab has Search, YouTube,
Music, More, and Sub sub-tabs plus a format sheet (presets, all-formats,
subtitle choices, filename); the Play tab has the library, an HTML5 player
(speed 0.5–2.0, fullscreen, audio-only mode), and a floating mini-player;
Settings covers theme, download directory, concurrency, MP3 bitrate,
clipboard monitoring, cookies, vault, trash, cleaner, and extension install.

## Quick start

### Prerequisites

- **Rust toolchain** (stable, edition 2021) — <https://rustup.rs>
- **Tauri 2 system dependencies** for your OS — on Linux that is mainly
  WebKitGTK 4.1, GTK 3, and the usual build tools; follow the
  [Tauri prerequisites guide](https://tauri.app/start/prerequisites/).
- **yt-dlp** — found on `PATH`, at `~/.local/bin/yt-dlp`, or run
  automatically via `uv tool run yt-dlp` when `uv` is installed.
- **ffmpeg** — on `PATH`; used for merging HD video+audio streams and for
  the Classic MP3 preset.

No JDK, Gradle, Node, or GStreamer is required for the Rust build.

### Build and run

All commands are run from this `rust/` directory:

```bash
# Run the test suite for the whole workspace
cargo test --workspace

# Run the desktop app (the frontend in app/ui needs no build step)
cargo run -p snaptube-app

# Build an optimized release binary
cargo build --release -p snaptube-app

# Build installers with the Tauri CLI (deb/appimage/rpm, nsis, dmg per OS)
cargo tauri build
```

> Reminder: while Wave 1 is CI-pending, a local build failure does not yet
> say anything definitive — check the GitHub Actions run for
> `.github/workflows/rust-tauri.yml` for the canonical verdict.

### Runtime behaviour

- Downloads are bounded by a semaphore set from the concurrent-download
  limit in Settings (default 3), and every state change is persisted to the
  SQLite database (WAL mode) as it happens.
- The extension bridge binds **127.0.0.1 only**, default port **17420**
  (`GET /health`, `POST /share`, `POST /extract`, `POST /download`,
  `GET /queue`, pause/resume/delete under `/queue/{id}`), so the existing
  extension in `../extension/` connects without any changes.
- Deep links use the `snaptube://` scheme (`download`, `open`, `share`
  actions) and are forwarded into the app by the deep-link plugin.

## Documentation

- [`CONTRACT.md`](CONTRACT.md) — the binding contract: exact public APIs,
  types, Tauri command names, and the rules every crate follows.
- [`docs/PARITY.md`](docs/PARITY.md) — feature parity with the Kotlin app,
  item by item, with verification state.
- [`docs/LIBRARIES.md`](docs/LIBRARIES.md) — every Kotlin/Java library and
  internal module, and its Rust/Tauri replacement.
- [`PERF.md`](PERF.md) — binary-size strategy, why vanilla JS, WAL SQLite,
  semaphore-bounded downloads, and the zero-unsafe guarantee.
- [`../README.md`](../README.md) — the original Kotlin app's README.
- [`../extension/README.md`](../extension/README.md) — the browser
  extension, which this rewrite supports unchanged.
