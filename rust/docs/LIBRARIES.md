# Library & Module Inventory — Kotlin/Java → Rust/Tauri Mapping (BINDING)

Complete census of every library, Gradle plugin, JDK module, and internal module the
original Kotlin app uses (from `build.gradle.kts`, all `import` statements in the 21
Kotlin files, the test source set, and the extension/native-host), and the Rust/Tauri
replacement each one is rewritten with. Nothing on this list may be silently dropped:
if a row has no Rust counterpart yet, it is a parity gap and must be reported as one.

## Gradle dependencies (build.gradle.kts)

| Kotlin/Java library | Version | Used for | Rust/Tauri replacement |
|---|---|---|---|
| Kotlin JVM + Compose compiler plugin | 2.4.10 | language + UI compiler | Rust (edition 2021) + Tauri 2 |
| JetBrains Compose Multiplatform | 1.11.1 | whole UI runtime | Tauri webview + vanilla HTML/CSS/JS (`app/ui`) — no framework runtime |
| Compose Material3 | 1.9.0 | widgets, theme, dialogs, sliders, switches, chips, snackbar | Hand-written CSS components in `app/ui/css/app.css` matching SnaptubeTheme (dark #0f0f0f / light, accent #ff5722); snackbar → `js/toast.js` |
| Compose Material Icons Extended | 1.7.3 | ~70 Rounded/AutoMirrored icons | `app/ui/js/icons.js` — inline SVG paths, one export per icon name used in Kotlin |
| kotlinx-coroutines-core | 1.11.0 | async, Dispatchers, SupervisorJob, Semaphore, StateFlow/SharedFlow | tokio (full) — tasks, `tokio::sync::{Semaphore, Mutex, broadcast, mpsc}` in engine `manager.rs`/`events.rs` |
| kotlinx-coroutines-swing | 1.11.0 | UI-thread dispatcher | Tauri main thread + `tauri::async_runtime` |
| kotlinx-serialization-json | 1.11.0 | JSON models, yt-dlp `-J` parsing, bridge payloads | serde + serde_json (all crates) |
| Ktor client core + CIO engine | 3.6.2 | HTTP calls (suggestions, bridge client, thumbnails) | reqwest (rustls) in engine `net.rs`, `suggest.rs`, `thumbnail.rs` |
| Ktor content-negotiation + kotlinx-json | 3.6.2 | JSON request/response bodies | serde_json via reqwest `json` feature; axum `Json` extractor in `bridge.rs` |
| Coil3 Compose + coil-network-ktor3 | 3.6.3 | `AsyncImage` thumbnails (memory/disk cache, placeholders) | `app/ui/js/remote_image.js` (lazy `<img>`, placeholder, error fallback) + engine `thumbnail.rs` disk cache (sha256-named files) |
| ComposeMediaPlayer (kdroidfilter) | 0.11.4 | video/audio playback on GStreamer: state, seek, ±10s, speed, volume, loop/repeat-one, subtitle tracks, fullscreen, mini player | HTML5 `<video>/<audio>` in `app/ui/js/player.js` + `player_extras.js` (lyrics-sync cue box, keyboard shortcuts) + `css/player.css`; media stack = system webview (WebKitGTK) instead of bundled GStreamer |
| sqlite-jdbc (Xerial) | 3.54.1.0 | SQLite via `java.sql` DriverManager | rusqlite with `bundled` SQLite in snaptube-db (WAL mode) |
| kotlin-test + kotlinx-coroutines-test (test) | 1.11.0 | 12 `@Test` cases in SnaptubeDesktopTests.kt | Rust `#[test]` unit tests inline per module + integration tests in each crate's `tests/` (tokio test runtime from tokio full) |

## Gradle plugins & packaging

| Item | Used for | Replacement |
|---|---|---|
| `kotlin("jvm")`, `plugin.compose`, `plugin.serialization` 2.4.10 | build plugins | cargo workspace; serde derive |
| `org.jetbrains.compose` 1.11.1, Compose Desktop `nativeDistributions` (Deb, Rpm, Msi, Exe, Dmg, Pkg; jpackage, `includeAllModules`) | installers | Tauri bundler targets in `tauri.conf.json` (`all`: deb, appimage, rpm, nsis, dmg) — one native binary, no bundled JVM |
| Gradle wrapper 9.5.1, JDK toolchain 21 | build | cargo + GitHub Actions (`.github/workflows/rust-tauri.yml`) |

## JDK / Java standard library actually used (by import census)

| JDK module | Kotlin usage | Rust replacement |
|---|---|---|
| `java.io.File`, `java.nio.file.*` | file handling everywhere | `std::fs`, `std::path` |
| `java.net.URI`, `URLDecoder`, `HttpURLConnection` | URL parsing, deep links, fetches | `url` crate, `percent-encoding` via url, reqwest |
| `com.sun.net.httpserver.HttpServer` | BrowserBridgeServer (127.0.0.1:17420) | axum server in engine `bridge.rs` (same port/paths) |
| `java.sql.*` | SnaptubeDatabase | rusqlite (snaptube-db) |
| `java.security.MessageDigest` | SHA-256 hashes | `sha2` crate (engine thumbnail names, job ids) |
| `java.util.UUID` | unique ids | `uuid` crate v4 — core `ids.rs` |
| `java.util.Locale`, `kotlin.math` | formatting | core `format_utils.rs`, `text.rs` |
| `java.util.concurrent.*` (Executors, ConcurrentHashMap, AtomicInteger) | download engine pools/state | tokio + `Arc<Mutex/RwLock>` |
| `java.awt.Desktop`, `Toolkit` clipboard, `Frame` | open files, clipboard monitor | tauri-plugin-opener, tauri-plugin-dialog; clipboard via frontend `clipboard_watch.js` + engine `clipboard.rs` state machine |
| `javax.swing.JFileChooser`, `SwingUtilities` | directory picker | tauri-plugin-dialog `pick_download_dir` command |
| `javax.imageio.ImageIO` | cover/thumbnail image decode | bytes pass-through (ID3 APIC in core `id3.rs`); webview decodes images natively |

## Internal Kotlin modules (com.snaptube.desktop.*)

| Kotlin module | Rust counterpart |
|---|---|
| `Main.kt` (Compose window, deep-link entry) | `app/src-tauri/src/lib.rs` + `main.rs` |
| `model/MediaModels.kt` (all data classes + enums incl. SearchFilter, PlaySortOrder, PlayerSession, SniffedMediaLink, VideoComment, MediaProbeInfo, LargeFileItem) | core `model.rs` + core `ui_model.rs` |
| `data/SiteCatalog.kt` | core `site.rs` + `sites.rs` + `detect.rs` |
| `data/SnaptubeDatabase.kt` (+ `AppPaths`) | snaptube-db (all modules); paths via Tauri `app_data_dir` in app `state.rs` |
| `engine/YtDlpService.kt` | engine `ytdlp_args.rs`, `ytdlp_parse.rs`, `extract.rs`, `probe.rs`, `comments.rs` |
| `engine/DownloadManager.kt` | engine `manager.rs`, `download.rs`, `events.rs` |
| `engine/ToolchainLocator.kt` | engine `toolchain.rs` |
| `engine/BrowserBridgeServer.kt` + `BridgeClient`/`BridgeUiCallbacks` | engine `bridge.rs` + `bridge_model.rs` |
| `engine/BrowserExtensionInstaller.kt` | engine `extinstall.rs` + app `commands_bridge.rs` |
| `engine/DeepLinkRouter.kt` | engine `deeplink.rs` |
| `theme/SnaptubeTheme.kt` | `app/ui/css/app.css` + `js/theme.js` |
| `ui/components/*` (FormatPickerDialog, SnaptubeComponents, RemoteThumbnail, VinylAudioThumbnail) | `js/format_sheet.js`, `js/icons.js`, `js/remote_image.js`, CSS |
| `ui/download/DownloadTabScreen.kt` | `js/download_tab.js`, `search.js`, `youtube_feed.js`, `music.js`, `more.js`, `subs.js`, `search_filters.js` |
| `ui/play/PlayTabScreen.kt` | `js/play_tab.js`, `play_filters.js`, `queue.js` |
| `ui/player/MediaPlayerView.kt` (FullPlayerOverlay, MiniPlayerBar, LyricsSyncBox) | `js/player.js`, `player_extras.js`, `css/player.css` |
| `ui/settings/SettingsTabScreen.kt` | `js/settings.js`, `vault.js`, `cleaner.js` |
| `util/FormatUtils.kt` | core `format_utils.rs` (+ subtitle cue parsing in core `subtitle.rs`) |
| `util/ClipboardHelper.kt` | engine `clipboard.rs` + `js/clipboard_watch.js` |
| `util/AppInfo.kt` (version.properties) | tauri.conf.json version + `bridge_status`/health payload |

## Non-Kotlin parts of the repo

| Part | Stack | Rewrite treatment |
|---|---|---|
| `extension/` (Chromium + Firefox) | plain JS, no dependencies, WebExtensions APIs + Native Messaging | **kept unchanged**; the Rust bridge + native host stay protocol-compatible |
| `extension/native-host/snaptube-native-host.py` | Python 3 stdlib only (json, struct, subprocess, urllib, shutil) | copied unchanged into `app/src-tauri/resources/`; still the native-messaging host |
| External runtime tools | yt-dlp, FFmpeg (not libraries — spawned processes) | same tools, located by engine `toolchain.rs`, spawned as argv arrays only |
| GStreamer 1.0 runtime (transitive, via ComposeMediaPlayer) | media decoding on Linux | replaced by the system webview's media stack (WebKitGTK/GStreamer on Linux under the hood) |
