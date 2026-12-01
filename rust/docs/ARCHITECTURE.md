# Snaptube Desktop — Architecture (Rust + Tauri Rewrite)

> Status: describes the rewrite in `rust/` on branch `rust-tauri`, as specified by the
> binding contract in `rust/CONTRACT.md` and the library mapping in
> `rust/docs/LIBRARIES.md`.
>
> The original app — Kotlin + Compose Multiplatform, 21 Kotlin files / 12,038 lines under
> `src/main/kotlin/com/snaptube/desktop/` — and the browser extension under `extension/`
> are untouched. The extension is **not** rewritten: the Rust bridge server and the bundled
> native-messaging host stay protocol-compatible with it.

---

## 1. System overview

Snaptube Desktop is a single native binary with three cooperating surfaces:

| Surface | Technology | Talks to |
|---|---|---|
| Desktop UI | Tauri 2 webview, vanilla HTML/CSS/JS in `app/ui/` (no build step, no framework, no CDN) | Rust backend via Tauri `invoke` commands and events, through `app/ui/js/api.js` only |
| Rust backend | Tauri app crate (`app/src-tauri/`) + workspace crates below | SQLite, external `yt-dlp` / `ffmpeg` processes, the network |
| Browser extension | Shipped JS extension in `extension/` (Chromium + Firefox), unchanged | Localhost bridge server (HTTP/JSON) and the Python native-messaging host |

There is no remote Snaptube server. Discovery, extraction, and downloading all happen
locally by spawning `yt-dlp` (and `ffmpeg` for merging/conversion) as child processes.
The only inbound network listener in the whole system is the bridge server, bound to
`127.0.0.1` only.

```
                        ┌──────────────────────────────────────────────┐
   Browser tab          │                Desktop process                │
  ┌────────────┐  HTTP  │  ┌────────────┐   invoke    ┌──────────────┐ │
  │ extension  ├────────┼─►│  bridge    │             │  Webview UI  │ │
  │ (unchanged)│ /api/* │  │  (axum)    ├──┐       ┌──┤  app/ui/     │ │
  └─────┬──────┘        │  └────────────┘  │       │   └──────┬───────┘ │
        │ native        │                  ▼       ▼          │ events │
        │ messaging     │           ┌─────────────────────┐     │        │
        ▼               │           │ Tauri app crate     │◄────┘        │
  ┌────────────┐        │           │ AppState + commands │              │
  │ native host│──HTTP──┼──► bridge └───────┬─────────────┘              │
  │ (Python,   │        │                   │                            │
  │  bundled)  │        │     ┌─────────────┼───────────────┐            │
  └────────────┘        │     ▼             ▼               ▼            │
                        │  engine        db (rusqlite)   core (pure)   │
                        │     │             │                            │
                        │     ▼             ▼                            │
                        │  yt-dlp /     snaptube.db                      │
                        │  ffmpeg       (SQLite, WAL)                    │
                        └──────────────────────────────────────────────┘
```

---

## 2. Workspace crates

The Cargo workspace is declared in `rust/Cargo.toml`
(`resolver = "2"`; release profile `opt-level = 3`, `lto = "fat"`,
`codegen-units = 1`, `strip = true` — see §10).

| Member | Package | Role | May depend on |
|---|---|---|---|
| `crates/snaptube-core/` | `snaptube-core` | Pure logic only: types, site catalogue, URL detection/normalisation, format/filename helpers, presets, quality ranking, ID3v2 byte construction, subtitle (VTT/SRT) transforms, playlist/feed/language/text helpers, UI-model enums, UUID job ids | serde, serde_json, thiserror, `url`, `uuid` |
| `crates/snaptube-db/` | `snaptube-db` | All persistence: one `rusqlite` connection (bundled SQLite), schema migration, and one module per table/domain | core |
| `crates/snaptube-engine/` | `snaptube-engine` | All side effects beyond the database: toolchain location, yt-dlp argument building/parsing, process execution, the download manager, ffmpeg helpers, the axum bridge server, deep-link parsing, extension-install planning, clipboard state machine, cleaner, suggestions/feed/subscription checks, thumbnail cache, HTTP client, retry backoff | core, db |
| `app/src-tauri/` | `snaptube-app` | The Tauri 2 binary: startup wiring, `AppState`, and the `#[tauri::command]` handlers the UI invokes | core, db, engine, Tauri + plugins |
| `app/ui/` | — (not a crate) | Frontend served by Tauri (`frontendDist = "../ui"`): `index.html`, `css/`, `js/` ES modules | Nothing directly — backend access only via `js/api.js` |

Dependency direction is strictly one-way:

```
snaptube-app ──► snaptube-engine ──► snaptube-db ──► snaptube-core
      │                  │                              ▲
      └──────────────────┴──────────────────────────────┘
              (app and engine also use core directly)
```

Rules that keep this layering honest (from the contract):

- **Core has no I/O** except pure byte transforms (ID3, subtitles). Everything in core is
  unit-testable without a filesystem, a database, or a network, and pure-logic files carry
  `#[cfg(test)]` tests.
- **No `unsafe` anywhere.** Every crate root carries `#![forbid(unsafe_code)]`.
- **No shell invocation.** External tools are spawned as argv arrays via
  `tokio::process::Command` / `std::process::Command`; argument vectors are built by pure
  functions in engine (`ytdlp_args.rs`, `ffmpeg.rs`) so they can be tested without running
  a process.
- **Errors are typed per layer:** core uses `CoreError`; db uses `DbError` and engine uses
  `EngineError` (both `thiserror`, wrapping the layer below where sensible). Only at the
  Tauri boundary are errors flattened to `String` (§3).
- **Types crossing the Tauri boundary** derive `Serialize`/`Deserialize` and use
  `#[serde(rename_all = "camelCase")]` where the Kotlin/JS side expects camelCase.

### 2.1 Core (`snaptube-core`)

| Module | Contents |
|---|---|
| `error.rs` | `CoreError` (`InvalidUrl`, `UnsupportedPlatform`, `Parse`, `Io`, `Json`), `CoreResult<T>` |
| `model.rs` | `MediaKind`, `MediaItem`, `MediaFormat`, `ExtractResult`, `SubtitleTrack`, `DownloadStatus` (serde lowercase), `DownloadJob` |
| `site.rs` / `sites.rs` | `Platform` (18 variants: YouTube … Generic), `display_name()`, `host_hints()`, `SiteDefinition`, `catalog()`, `site_for()` — port of `SiteCatalog.kt` |
| `detect.rs` | `detect_platform()`, `is_supported_url()`, `is_ad_or_tracker_url()`, `classify_input()` → `InputKind::{Url, Search}`, `normalize_url()` (adds https, strips `utm_*` / `fbclid` / `si`) |
| `format_utils.rs` | Filesize/duration/bitrate/speed/ETA/count formatting and `parse_duration()` — port of `FormatUtils.kt` |
| `filename.rs` | `sanitize_filename()` (no `/\?%*:\|"<>`, max 180 chars), `render_template()` (`%(title)s`, `%(id)s`, `%(ext)s`, `%(uploader)s`), `dedupe_path()` |
| `presets.rs` | `PresetKind` (`FastAudio`, `ClassicMp3`, `Fast360`, `High720`, `Best`), `presets()`, `format_selector()`, `postprocessors()` |
| `quality.rs` | `sort_formats()` (height, then fps, then tbr, descending), `best_audio()`, `best_video()`, `merge_candidates()` |
| `id3.rs` | `build_id3v2()` (ID3v2.3 header + TIT2/TPE1/TALB/APIC frames), `prepend_id3()` (skips an existing tag) |
| `subtitle.rs` | `Cue`, `parse_vtt()`, `parse_srt()`, `to_srt()`, `to_vtt()` |
| `playlist.rs` | `flatten_entries()` (drops ads/duplicates by id), `batch_jobs()` |
| `feed_model.rs` | `FeedCategory` (Trending, Music, Gaming, News, Tech, Bangla), `search_query_for()`, `music_shelves()` |
| `lang.rs` | `subtitle_preferences()` (exact → prefix → `en` fallback), `normalize_lang()` |
| `text.rs` | `truncate()` (char-safe), `slugify()`, `human_title_from_url()` |
| `ids.rs` | `new_id()` (UUID v4 — replaces `java.util.UUID`), `new_job_id()` |
| `ui_model.rs` | The remaining `MediaModels.kt` types: `MainTab`, `DownloadSubTab`, `ThemeMode`, `SearchFilter`, `SearchDurationFilter`, `SearchSortOrder`, `PlaySubTab`, `PlayLibraryFilter`, `PlaySortOrder`, `SettingsScreen`, plus `PlayerSession`, `SniffedMediaLink`, `VideoComment`, `MediaProbeInfo`, `LargeFileItem` |

### 2.2 DB (`snaptube-db`)

One `rusqlite::Connection` over bundled SQLite, opened by `conn::open_db(path)` (creates
parent directories; pragmas `journal_mode = WAL`, `foreign_keys = ON`,
`synchronous = NORMAL`) or `conn::open_in_memory()` for tests. `schema::migrate()` creates
the schema at `SCHEMA_VERSION = 1`:

| Table | Module | Notes |
|---|---|---|
| `downloads` | `downloads.rs` | One row per `DownloadJob`; insert/update/get/list-by-status/delete/clear-finished |
| `library` | `library.rs` | Downloaded/playable media: `LibraryEntry` with filter + search listing, `mark_played`, `toggle_favorite` |
| `settings` | `settings.rs` | Single `AppSettings` row-set: theme, download dir, concurrent limit (default 3), mp3 bitrate (default 192 kbps), clipboard monitor, cookies path, language. Defaults match the Kotlin app (Dark theme) |
| `search_history` | `history.rs` | Deduped, most-recent-first |
| `subscriptions` | `subscriptions.rs` | Channel URL/title/platform + `last_checked_at` / `last_seen_video_id` |
| `vault_items` | `vault.rs` | The vault PIN is **never stored in plain text** — only an argon2 hash (`set_pin` / `verify_pin` / `is_pin_set`). The db stores vault records; moving files is engine/app work |
| `trash_items` | `trash.rs` | Original path, trash path, size, deletion time |
| `bookmarks` | `bookmarks.rs` | CRUD keyed by URL |
| `playlists`, `playlist_items` | `playlists.rs` | Named playlists and their item ids |
| — | `stats.rs` | `compute_stats()` → `DbStats` (download totals, library count/bytes, vault count, trash bytes) |

All queries use prepared statements. Because a `rusqlite::Connection` is not `Sync`, the
app holds it behind a mutex (§3) and the download manager opens its **own** connection to
the same database file — WAL mode is what makes those concurrent readers/writers safe.

### 2.3 Engine (`snaptube-engine`)

Async code runs on tokio. The engine is where every process spawn and HTTP request lives.

| Module | Contents |
|---|---|
| `toolchain.rs` | `ToolPaths { ytdlp, ffmpeg, uv }`, `locate()` (manual PATH scan — no extra crate — plus `~/.local/bin` and app dirs), `ytdlp_command()` → `CommandSpec { program, prefix_args }`, including the `uv tool run yt-dlp` fallback when no yt-dlp binary exists |
| `ytdlp_args.rs` | Pure `Vec<String>` builders: `extract_args()`, `download_args()`, `search_args()`, `flat_playlist_args()` |
| `ytdlp_parse.rs` | `parse_extract_json()` (yt-dlp `-J` output → `ExtractResult`), `parse_progress_line()` → `ProgressUpdate`, `parse_search_json_lines()` — allocation-light, no clone-heavy hot paths |
| `extract.rs` | `extract_info()`, `search_youtube()` (async process runners) |
| `download.rs` | `run_download()`: spawns yt-dlp, streams stdout progress lines over an mpsc channel as they arrive, lets yt-dlp postprocessors handle the ClassicMp3 ffmpeg step, resolves the final path via `--print after_move:filepath` with the template path as fallback |
| `manager.rs` | `DownloadManager` — see §5 |
| `events.rs` | `EngineEvent` (`JobUpdated`, `JobCompleted`, `JobFailed`, `QueueChanged`), serde-tagged camelCase; `event_name()` returns `"download-event"` |
| `ffmpeg.rs` | Pure arg builders (`merge_args()`, `to_mp3_args()`, `embed_thumbnail_args()`) + `run_ffmpeg()` |
| `probe.rs` | `probe_file()` runs `ffmpeg -i` and parses stderr via pure `parse_ffmpeg_info()` → `MediaProbeInfo` (deliberately no ffprobe dependency) |
| `comments.rs` | `fetch_comments()` + pure `parse_comments_json()` over the yt-dlp `-J` `comments` array → `Vec<VideoComment>` |
| `bridge_model.rs` / `bridge.rs` | Extension bridge DTOs and the axum server — see §6 |
| `deeplink.rs` | `parse_deep_link()` → `DeepLinkAction` — see §7 |
| `extinstall.rs` | Pure install planning: `BrowserKind` (Chromium, Chrome, Brave, Edge, Vivaldi, Firefox, LibreWolf), `native_host_manifest()`, `install_plan()` → `Vec<InstallStep>`. File writes are done by the app layer (`write_manifest`) |
| `clipboard.rs` | `ClipboardMonitor` pure state machine: `observe(text)` returns a URL only when a *new* supported URL appears |
| `cleaner.rs` | `scan()` (cache bytes, junk = `.part` / `.tmp` / `.ytdl` / zero-byte files, large files over a threshold), `clean(junk, trash_dir)` → bytes freed (moves to trash, does not unlink) |
| `suggest.rs` | `fetch_suggestions()` against Google's suggest endpoint (`client=firefox`) + pure `parse_suggestions()` |
| `feed.rs` | `category_feed()` and `music_shelf_items()`, both implemented as `ytsearch` extractions |
| `subscribe_update.rs` | `check_subscription()`: flat-playlist fetch, returns items newer than `last_seen_video_id` |
| `thumbnail.rs` | `fetch_thumbnail()` with a disk cache; filename is the SHA-256 hex of the URL + `.jpg` (`thumbnail_filename()`, pure); existing files are not re-fetched |
| `ratelimit.rs` | `Backoff::next_delay()` — 500 ms × 2^attempt, capped at 30 s, with jitter; `should_retry(status)` |
| `net.rs` | `http_client()` — reqwest (rustls) with UA `SnaptubeDesktop/1.0`, 20 s connect / 60 s total timeouts; `cookies_header()` parses a Netscape `cookies.txt` for the `youtube.com` domain |

### 2.4 App (`app/src-tauri/`) and frontend (`app/ui/`)

`AppState` (fixed by the contract) is registered once with `tauri::Builder::manage`:

```rust
pub struct AppState {
    pub db: Mutex<Connection>,
    pub tools: ToolPaths,
    pub manager: Arc<DownloadManager>,
    pub settings: Mutex<AppSettings>,
}
```

Plugins: `tauri-plugin-deep-link`, `tauri-plugin-single-instance`,
`tauri-plugin-dialog`, `tauri-plugin-opener`. Command handlers are grouped by domain into
`commands_search.rs`, `commands_download.rs`, `commands_library.rs`,
`commands_player.rs`, `commands_settings.rs`, `commands_vault.rs`, `commands_subs.rs`,
and `commands_bridge.rs`, with shared state in `state.rs` and startup in `lib.rs` /
`main.rs`. The Python native host is bundled unchanged as a Tauri resource at
`app/src-tauri/resources/snaptube-native-host.py`.

The frontend mirrors the Kotlin screens: tabs **Download | Play | Settings**; the Download
tab has Search | YouTube | Music | More | Sub sub-tabs; a format-sheet modal (presets,
expandable all-formats list, subtitle choices, filename); the Play tab has the library
grid/list, vinyl audio cards, and the player (§8). Theming ports `SnaptubeTheme.kt`: dark
by default (`#0f0f0f` background, Snaptube orange `#ff5722` accent), light theme via
`[data-theme=light]`. Material icons become inline SVGs in `js/icons.js`; Coil image
loading becomes `js/remote_image.js`. See `docs/LIBRARIES.md` for the full
library-for-library mapping.

---

## 3. Data flow: UI → commands → engine / db

The frontend never touches Tauri, the database, or a process directly. Every call goes
through one wrapper:

```
app/ui/js/*.js ──► app/ui/js/api.js ──► window.__TAURI__.core.invoke(name, args)
                                              │
                                              ▼
                              #[tauri::command] async fn … -> Result<T, String>
                                              │
                        ┌─────────────────────┼──────────────────────┐
                        ▼                     ▼                      ▼
                 AppState.db lock      DownloadManager        engine async fns
                 (snaptube-db fns)     (Arc, tokio)           (extract, feed, …)
                        │                     │                      │
                        ▼                     ▼                      ▼
                   snaptube.db          yt-dlp / ffmpeg        reqwest / files
```

Concretely:

1. A UI module calls e.g. `api.enqueueDownload(url, preset, formatId)`.
   `js/api.js` is the **only** module allowed to call `invoke`, and it uses the exact
   contract command names.
2. The command handler runs as an `async fn` returning `Result<T, String>`; typed errors
   from core/db/engine are mapped with `to_string()`. The JS promise therefore resolves
   with the serde-serialised value or rejects with a plain message string.
3. **Database work** takes `AppState.db`'s `std::sync::Mutex` for a short, blocking
   rusqlite call — via `tauri::async_runtime::spawn_blocking` or a brief lock — and never
   holds the lock across an `.await`, so the UI thread is never blocked by SQLite.
4. **Engine work** (extraction, search, downloads) is awaited on tokio. Downloads are not
   run by the command itself: the command builds a `DownloadJob` and hands it to the
   shared `Arc<DownloadManager>`, which owns scheduling and persistence (§5).
5. **Push updates flow the other way.** Commands are request/response only; progress
   reaches the UI as the Tauri event `"download-event"` (§5.2). Deep links arrive as the
   Tauri event `"deep-link"` (§7). The frontend re-lists downloads/library after events
   rather than trying to reconstruct state from event payloads alone.

### 3.1 Command surface (exact `invoke` names)

| Group | Commands |
|---|---|
| Search / discovery | `search_videos(query, limit)`, `get_suggestions(query)`, `category_feed(category)`, `music_shelves()`, `music_shelf_items(query)`, `extract_info(url)`, `detect_input(input)` |
| Downloads | `enqueue_download(url, preset, format_id)`, `pause_download(id)`, `resume_download(id)`, `cancel_download(id)`, `retry_download(id)`, `list_downloads(status)`, `clear_finished_downloads()` |
| Library / player | `list_library(filter, search)`, `remove_library_entry(id)`, `toggle_favorite(id)`, `mark_played(id)`, `open_file_location(path)` (opener plugin), `play_file(path)` → asset URL string (§8) |
| Settings / tools | `get_settings()`, `save_settings(settings)`, `pick_download_dir()` (dialog plugin), `get_tool_status()` → `{ ytdlp, ffmpeg, uv }` booleans + paths |
| Vault / trash / cleaner | `vault_status()`, `set_vault_pin(pin)`, `verify_vault_pin(pin)`, `list_vault()`, `move_to_vault(id)`, `restore_from_vault(id)`, `list_trash()`, `restore_trash(id)`, `empty_trash()`, `scan_cleaner()`, `run_cleaner()` |
| Subscriptions / bookmarks / history | `list_subscriptions()`, `add_subscription(url)`, `remove_subscription(id)`, `check_subscriptions()`, `list_bookmarks()`, `add_bookmark(url)`, `remove_bookmark(url)`, `recent_searches()`, `record_search(query)`, `clear_search_history()` |
| Bridge / extension | `bridge_status()` → `{ running, port }`, `install_extension(browser)`, `supported_browsers()` |

`detect_input` is the entry point for the main input box: core's `classify_input()` decides
whether the text is a URL (→ `extract_info`) or a search phrase (→ `search_videos`), which
is how the Kotlin UI behaved.

### 3.2 Startup sequence

`lib.rs::run()` mirrors the Kotlin `main()` in `Main.kt`:

1. Register the single-instance plugin **first**: a second launch focuses the existing
   window and hands it any `snaptube://` argument, instead of starting over. This replaces
   the Kotlin behaviour of forwarding the link to the running instance over the bridge
   (`BridgeClient.tryForwardToRunningInstance`) and exiting.
2. Register deep-link, dialog, and opener plugins.
3. In `setup`: resolve the app data directory, open `snaptube.db` there via
   `open_db()` (creating directories, applying pragmas, migrating), load settings
   (falling back to defaults), locate tools via `toolchain::locate()`, construct the
   `DownloadManager` on the same database file, and `manage(AppState)`.
4. Spawn the event-forwarding task (§5.2) and the bridge server (§6) in the background.
   A bridge bind failure is logged and the app keeps running — as in Kotlin, where a
   failed `bridgeServer.start()` simply left the bridge inactive.
5. Register the `snaptube` scheme at runtime, subscribe to deep links opened while
   running, and replay any link the app was cold-launched with (Kotlin's
   `initialDeepLink`).

---

## 4. The download pipeline (engine internals)

```
extract_info ──► ExtractResult { item, formats, subtitles, entries }
                      │
        preset ───────┤  presets::format_selector(preset, mp3_bitrate)
                      ▼
                 DownloadJob ──► DownloadManager::enqueue ──► downloads table
                                          │
                          semaphore (concurrent_limit permits)
                                          ▼
                 run_download: tokio::process yt-dlp with download_args(...)
                                          │  stdout lines
                                          ▼
                 parse_progress_line ──► ProgressUpdate ──► job update
                                          │                     ├─► db write
                                          │                     └─► EngineEvent
                                          ▼
                 exit ──► resolve final path ──► Completed / Failed
                                          │
                                          ▼
                              library entry for the finished file
```

- **Extraction** is `yt-dlp -J` parsed by `parse_extract_json()` into core types; nothing
  in the UI parses yt-dlp JSON itself.
- **Playlists** go through core's `flatten_entries()` (ads and duplicate ids removed) and
  `batch_jobs()`, producing one job per entry.
- **Subtitles** are chosen with core's `subtitle_preferences()` (exact language, then
  prefix, then English) and converted with `subtitle.rs` when a format change is needed.
- **Audio presets** rely on yt-dlp postprocessors for the ffmpeg step (e.g. ClassicMp3);
  standalone ffmpeg operations (merge, mp3 conversion, thumbnail embedding) use
  `ffmpeg.rs` arg builders. Finished MP3s can receive a locally built ID3v2 tag from
  core's `id3.rs`, including cover art.

---

## 5. DownloadManager

`engine/manager.rs` is the single owner of the queue, replacing Kotlin's
coroutine-based `DownloadManager.kt`:

- Constructed with `new(db_path, tools, settings)`; it opens its own db connection.
- API: `enqueue(job)`, `pause(id)`, `resume(id)`, `cancel(id)`, `retry(id)`,
  `list() -> Vec<DownloadJob>`, and `events() -> broadcast::Receiver<EngineEvent>`.
- **Concurrency is bounded by a tokio `Semaphore`** sized from the settings'
  `concurrent_limit` (default 3). There are no busy loops; waiting jobs park on the
  semaphore and on process output.
- **Every state change is persisted** to the `downloads` table before/with the event
  emission, so a restart recovers the queue exactly as it was: queued jobs are still
  queued, finished jobs keep their paths, failed jobs keep their error string.
- Job status is core's `DownloadStatus`: `Queued`, `Running`, `Paused`, `Completed`,
  `Failed`, `Cancelled` (serialised lowercase).

### 5.1 Per-job task

Each running job owns a tokio task running `run_download()`. Progress lines from yt-dlp's
stdout are parsed and forwarded over an mpsc channel; the manager applies them to the job,
writes the update to the db, and broadcasts it. Pause/cancel act on the job's task and
child process; retry re-queues the job from its persisted row.

### 5.2 Events: engine → Tauri → frontend

```
DownloadManager ──broadcast──► EngineEvent ──► app forwarding task
                                                    │  app.emit(event.event_name(), event)
                                                    ▼
                                          Tauri event "download-event"
                                                    │
                                                    ▼
                                          frontend listener in js/api.js / main.js
```

`EngineEvent` variants: `JobUpdated(DownloadJob)`, `JobCompleted { id, path }`,
`JobFailed { id, error }`, `QueueChanged`. A lagging broadcast receiver simply skips the
events it missed; the frontend treats `QueueChanged` (and any reconnect) as a cue to
re-list via `list_downloads`, so dropped progress events never corrupt the displayed
state — only the persisted db state is authoritative.

---

## 6. Bridge protocol (browser extension)

The bridge exists for one reason: the shipped extension in `extension/` must keep working
**unchanged**. It is a port of Kotlin's `engine/BrowserBridgeServer.kt`
(`com.sun.net.httpserver.HttpServer`) to an axum router in `engine/bridge.rs`:

- `bridge_router(state: BridgeState) -> Router` and
  `serve_bridge(state, port) -> EngineResult<()>`, where `BridgeState` wraps
  `Arc<DownloadManager>` + `ToolPaths`.
- Binds **`127.0.0.1` only**, default port **17420** (Kotlin `DEFAULT_PORT`). The
  extension probes `GET /api/health` on 17420 first, then the next few ports.
- DTOs live in `bridge_model.rs`: `ShareRequest { url, title }`,
  `BridgeDownloadRequest { url, preset, format_id }`,
  `BridgeHealth { ok, app, version }`, `BridgeQueueItem { id, title, status, progress }`
  — all serde camelCase.

### 6.1 Routes

The contract's canonical routes are registered, and the `/api/…` spellings the shipped
extension actually calls (`extension/src/shared/bridge-client.js`) are registered as
aliases of the same handlers:

| Contract route | Extension alias | Meaning |
|---|---|---|
| `GET /health` | `GET /api/health` | Liveness + app/version; the extension's discovery probe |
| `POST /share` | `POST /api/share` | Hand a URL/title to the desktop app (open the format sheet) |
| `POST /extract` | `POST /api/extract` | Run extraction and return the `ExtractResult` JSON |
| `POST /download` | `POST /api/download` | Enqueue a download by URL + preset/format |
| `GET /queue` | `GET /api/queue`, `GET /api/tasks` | Current queue/tasks snapshot |
| `POST /queue/{id}/pause` | `POST /api/tasks/action` (`action: "pause"`) | Pause a job |
| `POST /queue/{id}/resume` | `POST /api/tasks/action` (`action: "resume"`) | Resume a job |
| `DELETE /queue/{id}` | `POST /api/tasks/action` (`action: "trash"`) | Cancel/remove a job |
| — | `POST /api/focus` | Bring the desktop window to the front |
| — | `POST /api/play` | Play a URL in the built-in player (optionally audio-only) |
| — | `POST /api/cookies` | Sync browser cookies text for use as the yt-dlp cookies file |

Responses follow the Kotlin shapes the extension parses: successes are
`{ "ok": true, "action": …, "message": …, … }` and failures are
`{ "ok": false, "error": "…" }` with a suitable HTTP status (400 for a missing/invalid
URL or malformed JSON, 404 for an unknown task id, 405 for a wrong method, 422 when
extraction fails).

### 6.2 Origin and CORS rules

Ported from Kotlin's `handleRequest` / `applyCorsHeaders` / `isAllowedOrigin`:

- A request with **no** `Origin` header is allowed (curl, the native host, the app
  itself).
- A present `Origin` must start with `chrome-extension://`, `moz-extension://`,
  `extension://`, or `safari-web-extension://`; anything else gets **403**
  `{ "ok": false, "error": "Origin not allowed" }`. This is the bridge's main defence:
  arbitrary web pages cannot drive the downloader just because it is on localhost.
- Allowed origins are echoed back in `Access-Control-Allow-Origin` (with `Vary: Origin`),
  `Access-Control-Allow-Methods: GET, POST, OPTIONS`,
  `Access-Control-Allow-Headers: Content-Type, X-Snaptube-Client`, and
  `Access-Control-Allow-Private-Network: true` when the preflight asks for it (Chrome
  Private Network Access — required for an extension page to fetch localhost).
  `OPTIONS` preflights are answered `204`.
- URLs in requests are normalised with core's `normalize_url()` and only `http`/`https`
  URLs are accepted.
- Clients identify themselves with the `X-Snaptube-Client` header
  (`browser-extension`, `native-host`, `desktop-cli`).

One deliberate difference from Kotlin: the Kotlin server also invoked desktop UI
callbacks (`BridgeUiCallbacks`: focus app, open format sheet, play media, show message).
The engine layer has no UI, so bridge handlers perform the queue/extraction work and
acknowledge those actions; any visible UI reaction is owned by the Tauri app layer.

### 6.3 Native messaging host

The extension's other path into the desktop is Native Messaging:
`extension/native-host/snaptube-native-host.py` — a Python 3, standard-library-only
script — is bundled **unchanged** at `app/src-tauri/resources/snaptube-native-host.py`.
It speaks the browser's length-prefixed JSON native-messaging protocol on stdio, reads
the bridge port from `bridge.json` in the app data directory (falling back to 17420),
checks `GET /api/health`, forwards requests to the bridge over HTTP, and can launch the
desktop app when it is not running. Installing it is a pure planning step in the engine
(`extinstall::install_plan()` + `native_host_manifest()` per browser); the app layer
writes the manifest files (`install_extension(browser)` command).

---

## 7. Deep links

The `snaptube://` scheme is registered in `tauri.conf.json`
(`plugins.deep-link.desktop.schemes = ["snaptube"]`) and handled by
`tauri-plugin-deep-link` plus `tauri-plugin-single-instance`:

```
snaptube://… ──► plugin on_open_url / get_current (cold start)
                 or single-instance argv (second launch)
                        │
                        ▼
        engine::deeplink::parse_deep_link(url) -> DeepLinkAction
                        │
                        ├─► Download ──► auto-enqueue a DownloadJob
                        └─► always ──► Tauri event "deep-link" ──► frontend routes it
```

`parse_deep_link` (engine `deeplink.rs`, port of Kotlin's `DeepLinkRouter.kt`) accepts:

| Link | Action |
|---|---|
| `snaptube://download?url=<enc>&preset=<enc>` | `DeepLinkAction::Download { url, preset }` |
| `snaptube://open?url=<enc>` | `DeepLinkAction::OpenUrl(url)` |
| `snaptube://share?url=<enc>` | `DeepLinkAction::Share(url)` |

Query values are URL-decoded, the target is validated and normalised through core's
detection/normalisation (so tracking parameters are stripped and non-media URLs are
rejected), and — in the app layer — an unknown deep-link preset falls back to `High720`
rather than failing the link, matching the Kotlin router's default of `720p`. A
`download` link is auto-enqueued without an extraction round-trip: the title is derived
from the URL (`human_title_from_url`), the output path is
`<download_dir>/<sanitised title>.<ext-for-preset>`, and failures are logged, never fatal.
Every link — including unparseable ones, forwarded as an `open` action carrying the raw
string — is also emitted to the frontend as the `"deep-link"` event with payload
`{ action, url, preset, raw }`, so the UI can route to the right tab.

The Kotlin app additionally supported `snaptube://play` / `snaptube://focus` hosts and a
richer payload (title, mode, vault flag, referer) in `DeepLinkPayload`; the contract's
engine API is the three actions above, and the frontend event is where richer routing
would be layered if it is ever re-added.

---

## 8. Player via the asset protocol

Playback replaces ComposeMediaPlayer/GStreamer with the webview's HTML5
`<video>`/`<audio>` element (`app/ui/js/player.js`, `player_extras.js`,
`css/player.css`). The problem this design solves: a webview cannot load arbitrary
`file://` paths, and the frontend must never guess a playable URL for a local file.

```
Play tab ──► api.playFile(path) ──► invoke("play_file", { path })
                                          │
                                          ▼
                        commands_player::play_file:
                          1. allow the file (and its folder) in the
                             asset-protocol scope at runtime
                          2. convert the path to an asset URL
                                          │
                                          ▼
              "asset://localhost/<path>"        (Linux/macOS)
              "http://asset.localhost/<path>"   (Windows)
                                          │
                                          ▼
              player.js assigns it to <video>/<audio>.src
```

Configuration, in `tauri.conf.json`:

- Tauri is built with the `protocol-asset` feature, and
  `app.security.assetProtocol.enable = true`.
- The static scope is deliberately broad — `**` plus the `$HOME`, `$DOWNLOAD`, `$DESKTOP`,
  `$DOCUMENT`, `$PICTURE`, `$VIDEO`, `$AUDIO`, app-data/config/cache, and `$TEMP`
  variables — because downloads can live in any user-chosen download directory. At
  runtime `play_file` additionally allows the exact file through
  `asset_protocol_scope()` before converting it, so a file outside the static scope
  still plays.
- The CSP is written for this: `media-src 'self' asset: http://asset.localhost https: blob:`
  and `img-src … asset: http://asset.localhost https: data: blob:` (thumbnails use the
  same protocol), while `script-src 'self'` and `object-src 'none'` keep the page itself
  locked down.

Player behaviour on top of that URL:

- **Local files** come from `play_file`; **remote media** (e.g. a bridge `play` request)
  is handed to the player as its direct URL. `player.js` accepts either, but only the
  `play_file` result is ever used as a local file's `src`.
- Controls port `MediaPlayerView.kt`: play/pause, seek ±10 s, playback speed 0.5–2.0,
  volume, fullscreen, audio-only mode, and a floating mini-player bar that survives tab
  switches.
- `player_extras.js` adds the lyrics/subtitle sync box (cues from core's `subtitle.rs`
  parsing, highlighted by current playback time) and keyboard shortcuts: Space/K
  play-pause, ←/→ seek ∓/±10 s, ↑/↓ volume, M mute, F fullscreen.
- Playback is recorded through the library commands (`mark_played`), which update
  `last_played_at` and `play_count` in the `library` table.

Security note: the asset protocol serves local files to the app's own webview only; it is
not an HTTP server and is not reachable from the network or from other applications. The
broad static scope is a usability trade-off (any folder the user picks must be playable)
and is the reason the CSP and the `invoke`-only frontend rule matter.

---

## 9. Cross-cutting flows

### 9.1 Search and feeds

`search_videos` runs yt-dlp search through engine `search_youtube()`; `category_feed` and
`music_shelf_items` turn core's feed model (`search_query_for`, `music_shelves`) into
`ytsearch` extractions. `get_suggestions` is the one plain-HTTPS engine call that does not
involve yt-dlp. Every search is recorded via `record_search` (deduped history), and
subscription checks compare a channel's flat playlist against `last_seen_video_id`.

### 9.2 Vault, trash, and cleaner

These are file operations split across layers by design: the **db** stores records and
the argon2 PIN hash, the **engine** provides scanning (`cleaner::scan`), and the **app**
performs the actual file moves for vault/trash commands, then records the result.
Cleaner "deletion" moves junk to the trash directory rather than unlinking, so
`run_cleaner` is recoverable through `list_trash` / `restore_trash` until `empty_trash`.

### 9.3 Clipboard monitor

The frontend watcher (`js/clipboard_watch.js`, gated by the `clipboard_monitor` setting)
feeds clipboard text to engine's `ClipboardMonitor` state machine, which surfaces a URL
only when a *new* supported URL appears — the port of Kotlin's `ClipboardHelper.kt`
behaviour, without the AWT clipboard dependency.

### 9.4 Cookies

A Netscape-format cookies file (path in settings, or synced from the browser via the
bridge's `/api/cookies`) is passed to yt-dlp argument builders as an optional path, and
`net::cookies_header()` can derive a `youtube.com` cookie header for direct HTTP calls.
Cookie file contents are never stored in the database.

---

## 10. Performance and safety posture

Detailed rationale lives in `docs/PERF.md`; the architectural commitments are:

- **Zero unsafe code** (`#![forbid(unsafe_code)]` in every crate root) and no shell
  invocation — process spawning is argv-only, which removes a whole class of injection
  bugs from user-supplied URLs and titles.
- **Release profile:** `opt-level = 3`, fat LTO, one codegen unit, stripped symbols.
- **Vanilla JS frontend:** no framework runtime, no build step, no CDN — the webview
  loads plain files from `app/ui/`.
- **SQLite in WAL mode** with prepared statements; one connection for the UI, one for
  the manager, concurrent within WAL's guarantees.
- **Bounded concurrency everywhere:** the download semaphore, the bridge's axum runtime,
  and allocation-light progress parsing on the hot path.
- **Loopback-only inbound surface:** the bridge is the sole listener, origin-gated as
  described in §6.2.

---

## 11. Kotlin → Rust module map (summary)

| Kotlin (`com.snaptube.desktop.*`) | Rust counterpart |
|---|---|
| `Main.kt` | `app/src-tauri/src/lib.rs` + `main.rs` |
| `model/MediaModels.kt` | core `model.rs` + `ui_model.rs` |
| `data/SiteCatalog.kt` | core `site.rs`, `sites.rs`, `detect.rs` |
| `data/SnaptubeDatabase.kt` (+ `AppPaths`) | `snaptube-db` (all modules); paths via Tauri `app_data_dir` in app `state.rs` |
| `engine/YtDlpService.kt` | engine `ytdlp_args.rs`, `ytdlp_parse.rs`, `extract.rs`, `probe.rs`, `comments.rs` |
| `engine/DownloadManager.kt` | engine `manager.rs`, `download.rs`, `events.rs` |
| `engine/ToolchainLocator.kt` | engine `toolchain.rs` |
| `engine/BrowserBridgeServer.kt` | engine `bridge.rs` + `bridge_model.rs` |
| `engine/BrowserExtensionInstaller.kt` | engine `extinstall.rs` + app `commands_bridge.rs` |
| `engine/DeepLinkRouter.kt` (+ `BridgeClient`) | engine `deeplink.rs`; forwarding replaced by the single-instance plugin |
| `theme/SnaptubeTheme.kt` | `app/ui/css/app.css` + `js/theme.js` |
| `ui/download/DownloadTabScreen.kt` | `js/download_tab.js`, `search.js`, `youtube_feed.js`, `music.js`, `more.js`, `subs.js`, `search_filters.js` |
| `ui/play/PlayTabScreen.kt` | `js/play_tab.js`, `play_filters.js`, `queue.js` |
| `ui/player/MediaPlayerView.kt` | `js/player.js`, `player_extras.js`, `css/player.css` (§8) |
| `ui/settings/SettingsTabScreen.kt` | `js/settings.js`, `vault.js`, `cleaner.js` |
| `ui/components/*` | `js/format_sheet.js`, `js/icons.js`, `js/remote_image.js`, CSS |
| `util/FormatUtils.kt` | core `format_utils.rs` (+ `subtitle.rs`) |
| `util/ClipboardHelper.kt` | engine `clipboard.rs` + `js/clipboard_watch.js` |
| `util/AppInfo.kt` | `tauri.conf.json` version + bridge health payload |

The full library-for-library census (Gradle dependencies, JDK modules, packaging) is in
`docs/LIBRARIES.md`, which is binding: any Kotlin library without a named Rust
counterpart there is a parity gap, not an omission in this document.
