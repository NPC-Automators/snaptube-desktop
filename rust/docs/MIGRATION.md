# Migration Guide — Kotlin / Compose → Rust + Tauri 2

This document is the migration map for the Snaptube Desktop rewrite. It
answers one question for every part of the original application: **where did
it go, and what replaced it?**

- **Original:** Kotlin + Compose Multiplatform, 21 Kotlin files (20 under
  `src/main/kotlin/com/snaptube/desktop/` plus the test suite
  `src/test/kotlin/com/snaptube/desktop/SnaptubeDesktopTests.kt`), in the
  repository root. The original code is **not modified** by the rewrite.
- **Rewrite:** Rust workspace + Tauri 2 under `rust/`, on branch
  `rust-tauri`.
- **Binding sources:** `rust/CONTRACT.md` (exact public APIs, types, Tauri
  command names, and rules) and `rust/docs/LIBRARIES.md` (the
  library-for-library mapping). If this guide and the contract disagree, the
  contract wins.
- **Compatibility promise:** the browser extension in `extension/` is kept
  **unchanged** and must keep working against the new bridge server
  (127.0.0.1:17420, same routes and payloads).
- **Status note:** a mapping in this document means the counterpart exists
  and implements the contract surface. It does **not** by itself mean
  behavioural parity is verified — parity is established by GitHub Actions
  CI and by exercising the built application, not by this table.

---

## 1. Architecture at a glance

| Kotlin world | Rust / Tauri world |
|---|---|
| Single Gradle / JVM process, Compose Desktop window | Tauri 2 binary (`snaptube-app`) hosting a system-webview frontend |
| `snaptube-core` responsibilities were spread across `model/`, `data/`, and `util/` | `rust/crates/snaptube-core/` — pure logic, no I/O except ID3/subtitle byte transforms, `#![forbid(unsafe_code)]`, unit-tested |
| `SnaptubeDatabase` over `java.sql` / sqlite-jdbc | `rust/crates/snaptube-db/` — rusqlite (bundled SQLite), WAL mode, one module per table family |
| `engine/` package: yt-dlp/ffmpeg processes, coroutines, `com.sun.net.httpserver` bridge | `rust/crates/snaptube-engine/` — tokio + axum; yt-dlp/ffmpeg spawned as argv arrays (never through a shell) |
| Compose screens, dialogs, Material3 theme | `rust/app/ui/` — vanilla HTML/CSS/JS, **no build step, no framework, no CDN**; the frontend talks to Rust only through the `js/api.js` invoke wrappers |
| Tauri command / state layer (no Kotlin equivalent — new) | `rust/app/src-tauri/` — `AppState`, one `commands_*.rs` module per feature area, plugins: deep-link, single-instance, dialog, opener |
| Compose Desktop `nativeDistributions` (Deb/Rpm/Msi/Exe/Dmg/Pkg, bundled JVM) | Tauri bundler targets in `app/src-tauri/tauri.conf.json` — one native binary, no bundled JVM |
| Gradle wrapper + JDK 21 toolchain | Cargo workspace (`rust/Cargo.toml`, release profile: `opt-level=3`, `lto="fat"`, `codegen-units=1`, `strip=true`) + GitHub Actions |

Layering rule carried over from the contract: pure logic lives in
`snaptube-core`, persistence in `snaptube-db`, process/network work in
`snaptube-engine`, and only the Tauri app crate touches windows, dialogs,
the clipboard, and the filesystem placement of vault/trash files.

---

## 2. Every Kotlin file → its Rust counterpart(s)

Paths are relative to `src/main/kotlin/com/snaptube/desktop/` on the Kotlin
side and to `rust/` on the Rust side. Line counts are the original Kotlin
file sizes, given only to convey relative weight — several small Kotlin
files fan out into many focused Rust modules, and several large Compose
screens fan out into one JS module per sub-feature.

### 2.1 Entry point, model, data, theme, utilities

| Kotlin file | Lines | Rust counterpart(s) | Notes |
|---|---:|---|---|
| `Main.kt` | 835 | `app/src-tauri/src/main.rs`, `app/src-tauri/src/lib.rs`, `app/src-tauri/src/state.rs`; shell UI in `app/ui/index.html` + `app/ui/js/main.js` | Compose `application { Window { … } }`, tab scaffold, and deep-link entry become the Tauri builder, `AppState { db, tools, manager, settings }`, plugin registration (deep-link, single-instance), and the HTML tab shell. Deep links are forwarded to the frontend as the `deep-link` event; a `Download` action auto-enqueues. |
| `model/MediaModels.kt` | 308 | `crates/snaptube-core/src/model.rs` + `crates/snaptube-core/src/ui_model.rs` | Split in two: wire/domain types in `model.rs` (`MediaItem`, `MediaFormat`, `ExtractResult`, `SubtitleTrack`, `DownloadJob`, `MediaKind`, `DownloadStatus`) and UI-state types in `ui_model.rs` (enums `MainTab`, `DownloadSubTab`, `ThemeMode`, `SearchFilter`, `SearchDurationFilter`, `SearchSortOrder`, `PlaySubTab`, `PlayLibraryFilter`, `PlaySortOrder`, `SettingsScreen`; structs `PlayerSession`, `SniffedMediaLink`, `VideoComment`, `MediaProbeInfo`, `LargeFileItem`). Kotlin `DownloadTask` → Rust `DownloadJob`; `FormatOption` → `MediaFormat`; `SubtitleOption` → `SubtitleTrack`; `ExtractedMediaInfo` → `ExtractResult`. All cross-boundary types derive `Serialize`/`Deserialize`, camelCase where the JS side expects it. `AppSettings` itself lives with its persistence in `crates/snaptube-db/src/settings.rs`. |
| `data/SiteCatalog.kt` | 304 | `crates/snaptube-core/src/site.rs`, `crates/snaptube-core/src/sites.rs`, `crates/snaptube-core/src/detect.rs` | `site.rs` defines `Platform` (18 variants incl. `Generic`) and `SiteDefinition`; `sites.rs` provides `catalog()` / `site_for(platform)`; `detect.rs` provides `detect_platform`, `is_supported_url`, `is_ad_or_tracker_url`, `classify_input` (`Url` vs `Search`), and `normalize_url` (adds https, strips `utm_*`/`fbclid`/`si` tracking parameters). |
| `data/SnaptubeDatabase.kt` (incl. `AppPaths`) | 549 | The whole `crates/snaptube-db/` crate: `conn.rs`, `schema.rs`, `downloads.rs`, `library.rs`, `settings.rs`, `history.rs`, `subscriptions.rs`, `vault.rs`, `trash.rs`, `bookmarks.rs`, `playlists.rs`, `stats.rs` | `java.sql` + a single synchronized connection becomes a single rusqlite `Connection` in WAL mode (`foreign_keys=ON`, `synchronous=NORMAL`); `synchronized(lock)` becomes the app crate's `Mutex<Connection>`. `migrate()` creates `downloads`, `library`, `settings`, `search_history`, `subscriptions`, `vault_items`, `trash_items`, `bookmarks`, `playlists`, `playlist_items` (`SCHEMA_VERSION = 1`). `AppPaths` has no db-crate counterpart: paths come from Tauri's `app_data_dir` in `app/src-tauri/src/state.rs`. Behavioural additions required by the contract: the vault PIN is stored only as an argon2 hash (`set_pin` / `verify_pin` / `is_pin_set`), and `stats.rs` adds `compute_stats`. Seeded default bookmarks/subscriptions are preserved as seed behaviour of the db layer. |
| `theme/SnaptubeTheme.kt` | 200 | `app/ui/css/app.css` + `app/ui/js/theme.js` | See §4. Material3 colour schemes and typography become CSS custom properties and a system font stack; dark is the default (`#0f0f0f` background, Snaptube orange `#ff5722` accent), light theme via `[data-theme=light]`. `ThemeMode` values are modelled in core `ui_model.rs`. |
| `util/AppInfo.kt` | 20 | `app/src-tauri/tauri.conf.json` (version) + engine `bridge_model.rs` (`BridgeHealth { ok, app, version }`) | The `version.properties`-backed constants become the Tauri bundle version, surfaced to the extension in the bridge `/health` payload and to the UI via `bridge_status()`. No standalone Rust `AppInfo` module exists — do not look for one. |
| `util/ClipboardHelper.kt` | 17 | `crates/snaptube-engine/src/clipboard.rs` + `app/ui/js/clipboard_watch.js` | `java.awt.Toolkit` clipboard reads are not available to the Rust engine, so the split is: the frontend watches the clipboard, and engine `ClipboardMonitor` is the pure state machine (`observe(text) -> Option<String>`, `reset()`) that decides whether newly seen text is a new, supported URL (via core `detect`). |
| `util/FormatUtils.kt` | 157 | `crates/snaptube-core/src/format_utils.rs`, plus `crates/snaptube-core/src/subtitle.rs`, `crates/snaptube-core/src/filename.rs`, `crates/snaptube-core/src/text.rs`, `crates/snaptube-core/src/id3.rs` | Formatting helpers map one-to-one: `format_filesize`, `format_duration` (H:MM:SS / M:SS), `format_bitrate`, `format_speed`, `format_eta`, `format_count` (1.2K/3.4M), `parse_duration`. The rest of the Kotlin utility surface is separated by concern in Rust: subtitle cue parsing/conversion (`parse_vtt`, `parse_srt`, `to_srt`, `to_vtt`) in `subtitle.rs`; filename sanitising, output-template rendering, and path de-duplication in `filename.rs`; `truncate` / `slugify` / `human_title_from_url` in `text.rs`; SHA-256 uses move to the `sha2` crate (engine thumbnail names, job ids); ID3v2 tag construction (`build_id3v2`, `prepend_id3`) in `id3.rs`. |

### 2.2 Engine package

| Kotlin file | Lines | Rust counterpart(s) | Notes |
|---|---:|---|---|
| `engine/YtDlpService.kt` | 792 | `crates/snaptube-engine/src/ytdlp_args.rs`, `ytdlp_parse.rs`, `extract.rs`, `feed.rs`, `suggest.rs`, `comments.rs`, `probe.rs`; pure helpers in core `presets.rs`, `quality.rs`, `playlist.rs`, `feed_model.rs`, `lang.rs` | Deliberately decomposed. Argument construction is pure and testable (`extract_args`, `download_args`, `search_args`, `flat_playlist_args`); parsing of `yt-dlp -J` output and progress lines is pure (`parse_extract_json`, `parse_progress_line`, `parse_search_json_lines`); only `extract.rs` actually spawns yt-dlp (`extract_info`, `search_youtube`). Kotlin extras land in their own modules: search suggestions → `suggest.rs` (Google suggest endpoint + pure `parse_suggestions`); category feed / music shelves → `feed.rs` over core `feed_model.rs` (`FeedCategory`, `music_shelves()`); comments → `comments.rs` (`parse_comments_json`, `fetch_comments`); media probing → `probe.rs` (`ffmpeg -i` stderr parsed by pure `parse_ffmpeg_info` — no ffprobe dependency). Preset/format-selection logic (quick music/video formats, fallback formats) becomes core `presets.rs` (`PresetKind`, `format_selector`, `postprocessors`) and `quality.rs` (`sort_formats`, `best_audio`, `best_video`, `merge_candidates`). Ktor HTTP calls become reqwest via engine `net.rs`. |
| `engine/DownloadManager.kt` | 875 | `crates/snaptube-engine/src/manager.rs`, `download.rs`, `events.rs`, `ffmpeg.rs`, `cleaner.rs`; persistence via `crates/snaptube-db/` | The largest engine file fans out the most. `DownloadManager` (tokio semaphore = `concurrent_limit`, every state change persisted to snaptube-db, `EngineEvent`s on a broadcast channel) owns enqueue/pause/resume/cancel/retry/list; `download.rs` runs one job (spawn yt-dlp, stream progress, resolve the final path via `--print after_move:filepath` with template-path fallback); `events.rs` defines `EngineEvent` and its Tauri event name `download-event`. ffmpeg post-steps (merge, MP3 conversion, thumbnail embed) → `ffmpeg.rs` pure arg builders + `run_ffmpeg`. Trash/vault file operations → db `trash.rs`/`vault.rs` for records, with the actual file moving in the engine/app layer; large-file and junk scanning/cleaning → `cleaner.rs` (`scan`, `clean`, junk = `.part`/`.tmp`/`.ytdl`/zero-byte). Coroutine scopes/`StateFlow` become tokio tasks and the broadcast channel; `parseYtDlpProgressLine` moves to `ytdlp_parse.rs`. |
| `engine/ToolchainLocator.kt` | 126 | `crates/snaptube-engine/src/toolchain.rs` | `ToolchainStatus` → `ToolPaths { ytdlp, ffmpeg, uv }`. `locate()` scans `PATH` manually (no `which` crate), plus `~/.local/bin` and app dirs; `ytdlp_command()` returns a `CommandSpec` including the `uv tool run yt-dlp` fallback. Surfaced to the UI by the `get_tool_status()` Tauri command. |
| `engine/BrowserBridgeServer.kt` | 727 | `crates/snaptube-engine/src/bridge.rs` + `crates/snaptube-engine/src/bridge_model.rs`; app wiring in `app/src-tauri/src/commands_bridge.rs` | `com.sun.net.httpserver.HttpServer` → axum router, still bound to **127.0.0.1 only, default port 17420**, with permissive CORS for extension origins. Routes are the exact paths the existing extension already calls: `GET /health`, `POST /share`, `POST /extract`, `POST /download`, `GET /queue`, `POST /queue/{id}/pause`, `POST /queue/{id}/resume`, `DELETE /queue/{id}`. Kotlin DTOs (`BridgeShareRequest`, `BridgeExtractRequest`, …) → `bridge_model.rs` DTOs (`ShareRequest`, `BridgeDownloadRequest`, `BridgeHealth`, `BridgeQueueItem`, serde camelCase). `runBlocking` bridge-client/UI-callback glue has no engine counterpart; the app crate owns callbacks and the `bridge_status()` command. |
| `engine/BrowserExtensionInstaller.kt` | 512 | `crates/snaptube-engine/src/extinstall.rs` + `app/src-tauri/src/commands_bridge.rs`; payload `app/src-tauri/resources/snaptube-native-host.py` | Planning is pure in Rust: `BrowserKind` (Chromium, Chrome, Brave, Edge, Vivaldi, Firefox, LibreWolf), `native_host_manifest(browser, host_path, extension_id) -> String`, and `install_plan(browsers) -> Vec<InstallStep>`. File writes are done by the app layer (`write_manifest`), invoked through `install_extension(browser)` / `supported_browsers()`. The Python native-messaging host is **copied unchanged** (stdlib only) into Tauri resources. See also §5. |
| `engine/DeepLinkRouter.kt` | 195 | `crates/snaptube-engine/src/deeplink.rs` + Tauri plugins in `app/src-tauri/src/lib.rs` | `parse_deep_link(url) -> EngineResult<DeepLinkAction>` handles `snaptube://download?url=..&preset=..`, `snaptube://open?url=..`, `snaptube://share?url=..` (URL-decoded, validated via core `detect`). OS registration and delivery move to `tauri-plugin-deep-link` + `tauri-plugin-single-instance`; actions are forwarded to the frontend as the `deep-link` event. The Kotlin file's bridge-metadata-file / HTTP handoff to an already-running instance is replaced by the single-instance plugin — there is no Rust metadata-file format to stay compatible with. |

### 2.3 UI package — Compose screens → vanilla JS

All rows in this table follow §4: screens become ES modules under
`app/ui/js/`, styling moves to `app/ui/css/`, and every backend call goes
through `app/ui/js/api.js`.

| Kotlin file | Lines | Rust/Tauri counterpart(s) | Notes |
|---|---:|---|---|
| `ui/components/FormatPickerDialog.kt` | 597 | `app/ui/js/format_sheet.js` (backed by core `presets.rs` / `quality.rs` via the `extract_info` command) | The modal dialog becomes the format-sheet modal: preset list, expandable all-formats list, subtitle choices, and filename field. Preset labels/descriptions and yt-dlp selector strings are computed in Rust core, not re-implemented in JS. |
| `ui/components/SnaptubeComponents.kt` | 566 | `app/ui/css/app.css` + `app/ui/js/icons.js` + `app/ui/js/remote_image.js` + `app/ui/js/toast.js` | Shared Compose widgets (cards, chips, buttons, thumbnail and vinyl-style audio artwork, snackbars) become CSS component classes, not a JS component library. Material Icons (Extended, Rounded/AutoMirrored) → inline SVG exports in `icons.js`. Coil `AsyncImage` thumbnails → `remote_image.js` (lazy `<img>`, placeholder, error fallback), with the engine `thumbnail.rs` disk cache (sha256-named files) behind it. Snackbar → `toast.js`. |
| `ui/download/DownloadTabScreen.kt` | 1,603 | `app/ui/js/download_tab.js`, `search.js`, `youtube_feed.js`, `music.js`, `more.js`, `subs.js`, `search_filters.js`, `queue.js`, `history_bookmarks.js` | The largest screen is split by sub-tab/feature instead of ported as one file: Search → `search.js` + `search_filters.js` (the `SearchFilter` / duration / sort logic itself is modelled in core `ui_model.rs`); YouTube feed → `youtube_feed.js`; Music → `music.js`; More hub (site grid, bookmarks/history, ad/tracker blocklist entry points) → `more.js` + `history_bookmarks.js`; Subscriptions → `subs.js`; the download queue panel → `queue.js`. Search/history/subscription/bookmark data comes from snaptube-db via the contract's Tauri commands, not from JS-side storage. |
| `ui/play/PlayTabScreen.kt` | 775 | `app/ui/js/play_tab.js`, `play_filters.js`, `queue.js` | Library grid/list and vinyl audio cards render from `list_library(filter, search)`; filter/sort state follows core `ui_model.rs` (`PlayLibraryFilter`, `PlaySortOrder`) with the JS-side filter helpers in `play_filters.js`. Playback itself is handed to the player (next row); file actions (`play_file`, `open_file_location`, `toggle_favorite`, `mark_played`) are Tauri commands in `app/src-tauri/src/commands_library.rs` / `commands_player.rs`. |
| `ui/player/MediaPlayerView.kt` | 909 | `app/ui/js/player.js`, `app/ui/js/player_extras.js`, `app/ui/css/player.css` | See §3 — this is the GStreamer → HTML5 migration. Full player overlay, mini-player bar, speed/fullscreen/audio-only behaviour → `player.js`; LyricsSyncBox and keyboard shortcuts → `player_extras.js`. |
| `ui/settings/SettingsTabScreen.kt` | 1,224 | `app/ui/js/settings.js`, `vault.js`, `cleaner.js`, `clipboard_watch.js`, `theme.js` | Settings form (theme, download dir, concurrency, MP3 bitrate, clipboard monitor, cookies path) → `settings.js` over `get_settings()` / `save_settings()`; defaults are the Kotlin ones (Dark theme, 3 concurrent, 192 kbps) as defined in db `settings.rs`. Vault and trash screens → `vault.js` (commands in `commands_vault.rs`); storage cleaner → `cleaner.js` over `scan_cleaner()` / `run_cleaner()`; extension-install section → `commands_bridge.rs` (see `BrowserExtensionInstaller.kt` row). The AWT/Swing directory picker becomes the `pick_download_dir()` command on `tauri-plugin-dialog`. |

### 2.4 Tests

| Kotlin file | Rust counterpart(s) | Notes |
|---|---|---|
| `src/test/kotlin/com/snaptube/desktop/SnaptubeDesktopTests.kt` | Inline `#[cfg(test)]` unit tests in snaptube-core / snaptube-engine pure modules, plus integration tests under each crate's `tests/` (e.g. core `detect_platforms`, `filename_format`, `id3_subtitle`, `presets_quality`; db `db_downloads`, `db_settings_vault`) | kotlin-test + kotlinx-coroutines-test are replaced by Rust's built-in test harness (tokio's test runtime where async is needed). The contract requires every pure-logic file to carry its own unit tests, so coverage is distributed across the modules named in §2.1–§2.2 rather than centralised in one test file. |

### 2.5 Things with no Kotlin file — new in the rewrite

These exist because Tauri needs an explicit boundary the single-process
Kotlin app did not:

| New file / area | Why it exists |
|---|---|
| `app/src-tauri/src/commands_*.rs` (`commands_search`, `commands_download`, `commands_library`, `commands_player`, `commands_settings`, `commands_vault`, `commands_subs`, `commands_bridge`) | The Tauri command surface (exact invoke names are listed in `CONTRACT.md`). In Kotlin the UI called `DownloadManager` / `YtDlpService` directly; in Tauri every call crosses the webview boundary as an `async fn` command returning `Result<T, String>`. |
| `app/ui/js/api.js` | The only module allowed to call Tauri `invoke`. All other JS modules go through its wrappers, mirroring how Compose screens went through the engine classes. |
| `crates/snaptube-core/src/error.rs`, `crates/snaptube-db/src/error.rs`, engine `error.rs` | Typed error enums (`CoreError`, `DbError`, `EngineError`, all `thiserror`) replace Kotlin `Result<T>` / exceptions at crate boundaries. |
| `crates/snaptube-core/src/ids.rs` | `new_id()` (UUID v4, replacing `java.util.UUID`) and `new_job_id(url, now)` — promoted to a named module by the contract addendum. |
| `rust/docs/LIBRARIES.md`, `rust/docs/PERF.md`, this file | Documentation deliverables of the rewrite; `LIBRARIES.md` is the binding library mapping, `PERF.md` records the performance/memory-safety strategy. |

### 2.6 Things that did not move

| Original part | Treatment |
|---|---|
| `extension/` (Chromium + Firefox WebExtension, plain JS) | **Kept unchanged.** Compatibility is provided by the Rust bridge (§2.2, `BrowserBridgeServer.kt` row) and the unchanged native host. |
| `src/main/resources/snaptube-native-host.py` | Copied unchanged to `app/src-tauri/resources/snaptube-native-host.py`. |
| `src/main/resources/icon.*` | App icon carried into `app/src-tauri/icons/` / Tauri bundle configuration. |
| External tools yt-dlp and ffmpeg | Still external processes, located by `toolchain.rs` and spawned as argv arrays only — never via a shell, in either implementation. |

---

## 3. GStreamer → HTML5 player

**What the Kotlin app did.** Playback used ComposeMediaPlayer
(kdroidfilter, 0.11.4), which renders into Compose on top of a bundled
**GStreamer 1.0** pipeline. `MediaPlayerView.kt` (909 lines) built the full
player overlay, the floating mini-player bar, and the lyrics-sync box on
that stack: play/pause, seek (±10 s), playback speed, volume, loop /
repeat-one, subtitle tracks, and fullscreen were all driven through the
GStreamer-backed player state.

**What replaces it.** There is no GStreamer dependency in the Rust tree and
no native media pipeline to ship:

- Playback is the webview's built-in **HTML5 `<video>` / `<audio>`**
  element, implemented in `app/ui/js/player.js` with styling in
  `app/ui/css/player.css`. The media stack is therefore the system
  webview's (on Linux, WebKitGTK — which may itself use GStreamer under the
  hood, but as an OS component, not a bundled, version-pinned dependency of
  this app).
- `player.js` covers the player surface from the contract: speed
  0.5–2.0, fullscreen, audio-only mode, and the floating mini-player bar.
  Local files are played through the `play_file(path)` Tauri command, which
  returns an asset URL string for the element's `src`.
- `app/ui/js/player_extras.js` carries the two pieces that were not plain
  transport controls: the **LyricsSyncBox** (synced-subtitle cue display,
  fed by the cue model in core `subtitle.rs`) and the **keyboard
  shortcuts** — Space/K play-pause, arrow keys seek ±10 s / volume, M mute,
  F fullscreen.
- Player state types (`PlayerSession`, subtitle cues, comments, probe
  info) are modelled in Rust core (`ui_model.rs`, `subtitle.rs`) and engine
  (`probe.rs`, `comments.rs`), so the JS player renders state; it does not
  own parsing or probing.

**Consequences a migrator should know:**

1. **Codec support is the webview's, not GStreamer's.** A format the old
   bundled pipeline decoded will only play if the system webview decodes
   it. Downloaded files themselves are unaffected — yt-dlp/ffmpeg still
   produce them exactly as before — but in-app playback coverage can differ
   per platform/webview version.
2. **No native overlay surface.** Anything Compose/GStreamer composited
   (vinyl artwork, lyrics box, mini player) is now DOM/CSS over the
   `<video>` element; fullscreen and picture behaviour follow webview
   semantics.
3. **Subtitles are web-native.** Cue parsing/conversion stays in Rust core
   (`subtitle.rs`), and the player consumes cues as data rather than
   relying on GStreamer subtitle pads.

---

## 4. Compose → vanilla JS

**What the Kotlin app did.** The entire UI was JetBrains Compose
Multiplatform 1.11.1 + Material3 1.9.0 + Material Icons Extended 1.7.3:
declarative `@Composable` screens (Download / Play / Settings tabs),
Compose state and coroutines (`StateFlow`, `Dispatchers.Swing`) for
updates, Coil3 for thumbnails, and `SnaptubeTheme.kt` for the Material3
colour schemes and typography.

**What replaces it.** `rust/app/ui/` is **vanilla HTML/CSS/JS with no build
step** — Tauri serves it directly (`frontendDist = "../ui"`). There is no
framework, no bundler, no npm dependency, and no CDN at runtime:

- **Structure:** `index.html` is the shell (the three main tabs: Download,
  Play, Settings; Download sub-tabs: Search, YouTube, Music, More, Sub).
  Each screen or feature is a plain ES module under `app/ui/js/` — see the
  per-screen rows in §2.3 for the exact split.
- **Backend access:** JS modules communicate with Rust **only** through
  `app/ui/js/api.js`, whose wrappers call Tauri `invoke` with the exact
  command names in `CONTRACT.md`. No other module invokes Tauri directly.
  Download progress and state changes arrive as the Tauri event
  `download-event` (the engine's `EngineEvent`, forwarded by the app
  crate), replacing the `StateFlow` collection the Compose UI used.
- **Theme:** `SnaptubeTheme.kt` becomes CSS custom properties in
  `app/ui/css/app.css` plus `app/ui/js/theme.js`. Dark is the default
  (`#0f0f0f` background, Snaptube orange `#ff5722` accent — the Kotlin
  palette); the light theme is selected with `[data-theme=light]`. Fonts
  are the system font stack; there is no downloaded font.
- **Components & icons:** Material3 widgets and the shared composables in
  `SnaptubeComponents.kt` become hand-written CSS classes; snackbars become
  `js/toast.js`; Material Icons become inline SVG path exports in
  `js/icons.js` (one export per icon name the Kotlin UI used).
- **Images:** Coil3's `AsyncImage` (memory/disk cache, placeholders)
  becomes `js/remote_image.js` (lazy `<img>` with placeholder and error
  fallback), backed where a durable cache is needed by the engine's
  `thumbnail.rs` disk cache.
- **State:** there is no JS state framework. Modules keep local view state,
  treat Rust as the source of truth for downloads, library, settings,
  vault, trash, subscriptions, bookmarks, and history (all in
  snaptube-db), and re-render from command results and `download-event`
  events.

**Consequences a migrator should know:**

1. **No reactive recomposition.** Where Compose re-rendered automatically
   on `StateFlow` updates, the JS modules explicitly re-render on command
   results and events; a missing refresh is a JS bug, not a framework
   setting.
2. **Layout is CSS, not Compose modifiers.** Pixel-level differences from
   the Compose UI are expected; the contract fixes the palette, tabs, and
   feature surface, not identical geometry.
3. **Nothing to build or vendor.** If a change seems to need a package
   manager, a transpiler, or a CDN script, it is outside this
   architecture — re-check `CONTRACT.md` before adding it.

---

## 5. Working with the migrated codebase

- **Find a behaviour:** start from the Kotlin file in the §2 tables, follow
  it to the Rust module or JS module named there, and check `CONTRACT.md`
  for the exact function/command signature before calling it.
- **Change a download behaviour:** argument construction
  (`ytdlp_args.rs`), execution (`download.rs`), and queue policy
  (`manager.rs`) are separate modules — most changes touch exactly one.
- **Change the extension protocol:** you almost certainly should not. The
  extension is unchanged by design; bridge changes must keep the §2.2
  routes and `bridge_model.rs` payload shapes, on 127.0.0.1:17420.
- **Change persisted data:** schema and migrations live in snaptube-db
  `schema.rs` (`SCHEMA_VERSION`); do not add ad-hoc SQL in the app crate.
- **Verify:** this rewrite is verified by GitHub Actions CI, not by local
  builds. A counterpart listed here is a mapping claim; the CI verdict and
  the built app are the parity evidence.
