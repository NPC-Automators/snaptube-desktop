# Snaptube Desktop — Rust + Tauri Rewrite Contract (BINDING)

Original: Kotlin + Compose Multiplatform, 21 Kotlin files / 12,038 lines, in `src/main/kotlin/com/snaptube/desktop/`.
Rewrite lives in `rust/` on branch `rust-tauri`. Original Kotlin code and `extension/` stay untouched.
The existing browser extension (JS) must keep working against the new bridge server unchanged.

## Rules for every agent
- Write ONLY your assigned file. Read this contract first. Implement EXACTLY the public API named for your file — no renamed/extra public items that other files would need to guess.
- NO local builds: never run cargo, rustc, gradle, npm, git. Write code only. CI on GitHub verifies.
- Memory safety: `#![forbid(unsafe_code)]` is in every crate root — no `unsafe` anywhere.
- Pure logic files MUST include `#[cfg(test)]` unit tests covering the main cases.
- Dependencies: only the ones declared in the crate's Cargo.toml (parent-written). Use them; do not invent others.
- Errors: core uses `CoreError` (error.rs); db/engine use their own `DbError`/`EngineError` wrapping core where sensible, both `thiserror`.
- All types crossing the Tauri boundary derive `Serialize, Deserialize` (serde) and use `#[serde(rename_all = "camelCase")]` where the Kotlin/JS side expects camelCase.
- Async engine code uses tokio. Blocking sqlite calls in the Tauri app go through `tauri::async_runtime::spawn_blocking` or a Mutex<Connection> held in state — never block the UI thread in core/db themselves.
- No shell invocation anywhere: external tools (yt-dlp, ffmpeg) are spawned as argv arrays via `tokio::process::Command` / `std::process::Command`.

## Workspace layout
```
rust/
  Cargo.toml                 (workspace; parent) members: crates/snaptube-core, crates/snaptube-db, crates/snaptube-engine, app/src-tauri
  crates/snaptube-core/      pure logic, no I/O except id3/subtitle byte transforms
  crates/snaptube-db/        rusqlite (bundled) persistence
  crates/snaptube-engine/    yt-dlp/ffmpeg processes, download manager, axum bridge server
  app/src-tauri/             Tauri 2 binary crate (package name: snaptube-app)
  app/ui/                    vanilla HTML/CSS/JS frontend (NO build step; tauri frontendDist = "../ui")
```

## snaptube-core API (crate name `snaptube_core`)
- `error.rs`: `pub enum CoreError { InvalidUrl(String), UnsupportedPlatform(String), Parse(String), Io(std::io::Error), Json(serde_json::Error) }`, `pub type CoreResult<T> = Result<T, CoreError>;`
- `model.rs`: `MediaKind{Video,Audio,Playlist,Channel,Unknown}`, `MediaItem{id:String,url:String,title:String,platform:Platform,duration_secs:Option<f64>,thumbnail:Option<String>,uploader:Option<String>,kind:MediaKind,view_count:Option<u64>,is_live:bool}`, `MediaFormat{format_id:String,ext:String,height:Option<u32>,width:Option<u32>,fps:Option<f64>,vcodec:String,acodec:String,filesize:Option<u64>,tbr:Option<f64>,abr:Option<f64>,note:String}`, `ExtractResult{item:MediaItem,formats:Vec<MediaFormat>,subtitles:Vec<SubtitleTrack>,entries:Vec<MediaItem>}`, `SubtitleTrack{lang:String,name:String,ext:String,url:String}`, `DownloadStatus{Queued,Running,Paused,Completed,Failed,Cancelled}` (serde lowercase), `DownloadJob{id:String,url:String,title:String,platform:Platform,format_id:Option<String>,preset:PresetKind,output_path:String,status:DownloadStatus,progress:f64,speed_bps:Option<u64>,eta_secs:Option<u64>,filesize:Option<u64>,downloaded:u64,error:Option<String>,created_at:i64,updated_at:i64}`.
- `site.rs`: `Platform` enum: `YouTube, Instagram, Facebook, Twitter, TikTok, Vimeo, Dailymotion, SoundCloud, Twitch, Reddit, Bilibili, Pinterest, Snapchat, LinkedIn, Tumblr, Mixcloud, Bandcamp, Generic` (serde lowercase names), with `Platform::display_name(&self)->&'static str`, `Platform::host_hints(&self)->&'static [&'static str]`, `SiteDefinition{platform:Platform,name:&'static str,base_url:&'static str,supports_search:bool,audio_focused:bool}`.
- `sites.rs`: `pub fn catalog() -> Vec<SiteDefinition>` (all platforms from SiteCatalog.kt), `pub fn site_for(platform: Platform) -> SiteDefinition`.
- `detect.rs`: `pub fn detect_platform(url:&str)->Platform`, `pub fn is_supported_url(url:&str)->bool`, `pub fn is_ad_or_tracker_url(url:&str)->bool` (blocklist hosts from DownloadTabScreen/More hub), `pub fn classify_input(input:&str)->InputKind` with `InputKind{Url(String),Search(String)}`, `pub fn normalize_url(url:&str)->CoreResult<String>` (adds https, strips tracking params utm_*/fbclid/si).
- `format_utils.rs` (port of FormatUtils.kt): `format_filesize(bytes:u64)->String`, `format_duration(secs:f64)->String` (H:MM:SS / M:SS), `format_bitrate(kbps:f64)->String`, `format_speed(bps:u64)->String`, `format_eta(secs:u64)->String`, `format_count(n:u64)->String` (1.2K/3.4M), `parse_duration(s:&str)->Option<f64>`.
- `filename.rs`: `sanitize_filename(name:&str)->String` (no /\\?%*:|"<> , max 180 chars, no trailing dot/space), `render_template(template:&str,item:&MediaItem)->String` (supports %(title)s %(id)s %(ext)s %(uploader)s), `dedupe_path(path:&Path, exists:impl Fn(&Path)->bool)->PathBuf`.
- `presets.rs`: `PresetKind{FastAudio,ClassicMp3,Fast360,High720,Best}` (serde camelCase), `Preset{kind:PresetKind,label:&'static str,description:&'static str}`, `pub fn presets()->Vec<Preset>`, `pub fn format_selector(preset:PresetKind, mp3_bitrate:u32)->String` (yt-dlp -f selector string), `pub fn postprocessors(preset:PresetKind, mp3_bitrate:u32)->Vec<String>` (yt-dlp --postprocessor-args style keys, e.g. "ffmpeg:-b:a 192k" descriptors as data).
- `quality.rs`: `sort_formats(formats:&mut Vec<MediaFormat>)` (height desc, fps desc, tbr desc), `best_audio(formats:&[MediaFormat])->Option<&MediaFormat>`, `best_video(formats:&[MediaFormat], max_height:u32)->Option<&MediaFormat>`, `merge_candidates(formats:&[MediaFormat])->Vec<MediaFormat>`.
- `id3.rs`: `pub fn build_id3v2(title:&str,artist:&str,album:&str,cover_jpeg:Option<&[u8]>)->Vec<u8>` (valid ID3v2.3 header + TIT2/TPE1/TALB/APIC frames), `pub fn prepend_id3(mp3: &[u8], tag: &[u8]) -> Vec<u8>` (skips existing ID3).
- `subtitle.rs`: `Cue{start_secs:f64,end_secs:f64,text:String}`, `parse_vtt(text:&str)->CoreResult<Vec<Cue>>`, `parse_srt(text:&str)->CoreResult<Vec<Cue>>`, `to_srt(cues:&[Cue])->String`, `to_vtt(cues:&[Cue])->String`.
- `playlist.rs`: `flatten_entries(entries:Vec<MediaItem>)->Vec<MediaItem>` (drops ads/duplicates by id), `batch_jobs(items:&[MediaItem], preset:PresetKind, dir:&str, now:i64)->Vec<DownloadJob>`.
- `feed_model.rs`: `FeedCategory{Trending,Music,Gaming,News,Tech,Bangla}` + `label()`, `search_query_for(category:FeedCategory)->&'static str`, `MusicShelf{title:&'static str,query:&'static str}`, `pub fn music_shelves()->Vec<MusicShelf>` (Trending Music, Bollywood & Indian Hits, Bangla Favorites, Chill & Lo-Fi Beats).
- `lang.rs`: `pub fn subtitle_preferences(preferred:&[String], available:&[SubtitleTrack])->Vec<SubtitleTrack>` (exact lang, then prefix, then en fallback), `pub fn normalize_lang(code:&str)->String`.
- `text.rs`: `truncate(s:&str,max:usize)->String` (char-safe, ellipsis), `slugify(s:&str)->String`, `human_title_from_url(url:&str)->String`.

## snaptube-db API (crate `snaptube_db`, rusqlite bundled)
Connection: single `rusqlite::Connection`, WAL mode. `DbError{Sql(rusqlite::Error), Core(CoreError), NotFound(String), Locked}`.
- `schema.rs`: `pub const SCHEMA_VERSION: i32 = 1; pub fn migrate(conn:&Connection)->DbResult<()>` creating tables: downloads, library, settings, search_history, subscriptions, vault_items, trash_items, bookmarks, playlists, playlist_items (columns matching the core structs + noted extras).
- `conn.rs`: `pub fn open_db(path:&Path)->DbResult<Connection>` (create dirs, pragmas: journal_mode=WAL, foreign_keys=ON, synchronous=NORMAL), `pub fn open_in_memory()->DbResult<Connection>`.
- `downloads.rs`: `insert_job, update_job, get_job, list_jobs(status:Option<DownloadStatus>), delete_job, clear_finished` (conn + core::DownloadJob).
- `library.rs`: `LibraryEntry{id,title,path,platform,kind,duration_secs,filesize,thumbnail,added_at,last_played_at,play_count,favorite:bool}` + `add_entry, list_entries(filter:&str,search:&str), get_entry, remove_entry, mark_played, toggle_favorite`.
- `settings.rs`: `AppSettings{theme:String,download_dir:String,concurrent_limit:u32,mp3_bitrate:u32,clipboard_monitor:bool,cookies_path:Option<String>,language:String}` with `Default` matching Kotlin defaults (Dark theme, 3 concurrent, 192 kbps) + `load_settings(conn)->DbResult<AppSettings>`, `save_settings(conn,&AppSettings)`.
- `history.rs`: `record_search, recent_searches(limit), clear_history` (dedupe, most-recent first).
- `subscriptions.rs`: `Subscription{id,channel_url,title,platform,last_checked_at,last_seen_video_id:Option<String>}` + CRUD + `touch_checked`.
- `vault.rs`: PIN never stored plain: argon2 hash. `set_pin(conn,&pin)`, `verify_pin(conn,&pin)->DbResult<bool>`, `is_pin_set`, `VaultItem{id,title,path,moved_from,added_at}` + `add_vault_item,list_vault_items,remove_vault_item`. (File moving itself lives in engine/app; db stores records.)
- `trash.rs`: `TrashItem{id,title,original_path,trash_path,filesize,deleted_at}` + CRUD.
- `bookmarks.rs`: `Bookmark{url,title,platform,added_at}` + CRUD by url.
- `playlists.rs`: `Playlist{id,name,created_at}` + CRUD + `add_item, remove_item, list_items(playlist_id)->Vec<MediaItem-ish ids as String>`.
- `stats.rs`: `DbStats{downloads_total,downloads_completed,library_count,total_library_bytes,vault_count,trash_bytes}` + `compute_stats(conn)`.

## snaptube-engine API (crate `snaptube_engine`, tokio + axum)
`EngineError{Core(CoreError), Db(DbError), Io, Process{tool:String,stderr:String}, Http(reqwest::Error), NotFound(String)}`.
- `toolchain.rs`: `ToolPaths{ytdlp:Option<PathBuf>,ffmpeg:Option<PathBuf>,uv:Option<PathBuf>}`, `locate()->ToolPaths` (PATH via `which`-style manual PATH scan — no extra crate; ~/.local/bin; app dirs), `ytdlp_command(paths:&ToolPaths)->Option<CommandSpec>` where `CommandSpec{program:PathBuf,prefix_args:Vec<String>}` includes `uv tool run yt-dlp` fallback.
- `ytdlp_args.rs`: pure builders returning `Vec<String>`: `extract_args(url:&str)`, `download_args(url:&str, preset:PresetKind, mp3_bitrate:u32, output_template:&str, cookies:Option<&Path>, subtitle_langs:&[String])`, `search_args(query:&str, limit:u32)`, `flat_playlist_args(url:&str, limit:u32)`.
- `ytdlp_parse.rs`: `parse_extract_json(text:&str)->EngineResult<ExtractResult>` (serde structs over yt-dlp -J output), `parse_progress_line(line:&str)->Option<ProgressUpdate>` with `ProgressUpdate{percent:f64,downloaded:u64,total:Option<u64>,speed_bps:Option<u64>,eta_secs:Option<u64>}`, `parse_search_json_lines(text:&str)->Vec<MediaItem>`.
- `extract.rs`: `pub async fn extract_info(tools:&ToolPaths, url:&str)->EngineResult<ExtractResult>`, `pub async fn search_youtube(tools:&ToolPaths, query:&str, limit:u32)->EngineResult<Vec<MediaItem>>`.
- `download.rs`: `pub async fn run_download(tools:&ToolPaths, job:&DownloadJob, settings:&EngineSettings, tx:tokio::sync::mpsc::Sender<EngineEvent>)->EngineResult<PathBuf>` — spawns yt-dlp, streams stdout progress, then ffmpeg post-step for ClassicMp3 handled by yt-dlp postprocessors; resolves final path via --print after_move:filepath fallback to template path.
- `manager.rs`: `DownloadManager` with `new(db_path, tools, settings)`, `enqueue(job)->EngineResult<()>`, `pause(id)`, `resume(id)`, `cancel(id)`, `retry(id)`, `list()->Vec<DownloadJob>`, internal semaphore = concurrent_limit, persists every state change to db, emits `EngineEvent` on a broadcast channel (`events()->broadcast::Receiver<EngineEvent>`).
- `events.rs`: `EngineEvent{JobUpdated(DownloadJob), JobCompleted{id:String,path:String}, JobFailed{id:String,error:String}, QueueChanged}` (serde tagged, camelCase) + `event_name(&self)->&'static str` returning "download-event".
- `ffmpeg.rs`: pure arg builders + async runners: `merge_args(video:&Path,audio:&Path,out:&Path)->Vec<String>`, `to_mp3_args(input:&Path,out:&Path,bitrate:u32)->Vec<String>`, `embed_thumbnail_args(mp3:&Path,img:&Path)->Vec<String>`, `pub async fn run_ffmpeg(tools:&ToolPaths,args:&[String])->EngineResult<()>`.
- `bridge_model.rs`: DTOs for the extension bridge, EXACT paths the JS extension already calls: health, share/extract, download, queue. `ShareRequest{url:String,title:Option<String>}`, `BridgeDownloadRequest{url:String,preset:Option<String>,format_id:Option<String>}`, `BridgeHealth{ok:bool,app:String,version:String}`, `BridgeQueueItem{id,title,status,progress}` — all serde camelCase.
- `bridge.rs`: `pub fn bridge_router(state:BridgeState)->axum::Router`, `pub async fn serve_bridge(state:BridgeState, port:u16)->EngineResult<()>` binding 127.0.0.1 only, default port 17420, permissive CORS for extension origins, routes: GET /health, POST /share, POST /extract, POST /download, GET /queue, POST /queue/{id}/pause, POST /queue/{id}/resume, DELETE /queue/{id}. BridgeState wraps Arc<DownloadManager> + ToolPaths.
- `deeplink.rs`: `DeepLinkAction{OpenUrl(String), Download{url:String,preset:Option<String>}, Share(String)}`, `parse_deep_link(url:&str)->EngineResult<DeepLinkAction>` for `snaptube://download?url=..&preset=..`, `snaptube://open?url=..`, `snaptube://share?url=..` (url-decoded, validated via core detect).
- `extinstall.rs`: `BrowserKind{Chromium,Chrome,Brave,Edge,Vivaldi,Firefox,LibreWolf}`, `native_host_manifest(browser:BrowserKind, host_path:&Path, extension_id:&str)->String` (JSON), `install_plan(browsers:&[BrowserKind])->Vec<InstallStep>` with `InstallStep{browser:BrowserKind,manifest_path:PathBuf,description:String}` — pure planning; file writes done by app layer calling `write_manifest(step, json)`.
- `clipboard.rs`: `ClipboardMonitor{last_seen:String}` pure state machine: `observe(&mut self, text:&str)->Option<String>` returns URL when new supported URL appears (uses core detect), `reset()`.
- `cleaner.rs`: `ScanResult{cache_bytes:u64,junk_files:Vec<PathBuf>,large_files:Vec<LargeFile>}`, `LargeFile{path:PathBuf,size:u64}`, `scan(dir:&Path, large_threshold:u64)->ScanResult` (walks dir, junk = .part/.tmp/.ytdl/zero-byte), `clean(junk:&[PathBuf])->u64` bytes freed (moves to trash dir param — signature `clean(junk:&[PathBuf], trash_dir:&Path)->EngineResult<u64>`).
- `suggest.rs`: `pub async fn fetch_suggestions(query:&str)->EngineResult<Vec<String>>` (https://suggestqueries.google.com/complete/search?client=firefox&q=.. , parse JSON array), `parse_suggestions(body:&str)->Vec<String>` pure.
- `feed.rs`: `pub async fn category_feed(tools:&ToolPaths, category:FeedCategory)->EngineResult<Vec<MediaItem>>` (ytsearch), `pub async fn music_shelf_items(tools:&ToolPaths, shelf:&MusicShelf)->EngineResult<Vec<MediaItem>>`.
- `subscribe_update.rs`: `ChannelUpdate{subscription_id:String,new_items:Vec<MediaItem>}`, `pub async fn check_subscription(tools:&ToolPaths, sub:&Subscription)->EngineResult<ChannelUpdate>` (flat playlist, items after last_seen_video_id).
- `thumbnail.rs`: `pub async fn fetch_thumbnail(url:&str, cache_dir:&Path)->EngineResult<PathBuf>` (filename = sha256 hex of url + .jpg; skip if exists), `thumbnail_filename(url:&str)->String` pure (sha2 crate).
- `ratelimit.rs`: `Backoff{attempt:u32}` with `next_delay(&mut self)->Duration` (500ms * 2^attempt, cap 30s, full jitter via simple xorshift on attempt+time — no rand crate in engine; deterministic seed param), `should_retry(status:u16)->bool`.
- `net.rs`: `pub fn http_client(cookies_path:Option<&Path>)->EngineResult<reqwest::Client>` (UA header "SnaptubeDesktop/1.0", timeouts 20s connect/60s total), `pub fn cookies_header(path:&Path)->EngineResult<Option<String>>` (parses Netscape cookies.txt for youtube.com domain).

## Tauri app (app/src-tauri, package `snaptube-app`, Tauri 2)
State: `AppState{db:Mutex<Connection>, tools:ToolPaths, manager:Arc<DownloadManager>, settings:Mutex<AppSettings>}`.
Commands (exact JS invoke names):
search: `search_videos(query,limit)`, `get_suggestions(query)`, `category_feed(category)`, `music_shelves()` -> shelves with items via `music_shelf_items(query)`, `extract_info(url)`, `detect_input(input)`.
downloads: `enqueue_download(url,preset,format_id)`, `pause_download(id)`, `resume_download(id)`, `cancel_download(id)`, `retry_download(id)`, `list_downloads(status)`, `clear_finished_downloads()`.
library: `list_library(filter,search)`, `remove_library_entry(id)`, `toggle_favorite(id)`, `mark_played(id)`, `open_file_location(path)` (opener), `play_file(path)` returns asset URL string.
settings: `get_settings()`, `save_settings(settings)`, `pick_download_dir()` (dialog plugin, may return via frontend dialog instead — implement command using tauri-plugin-dialog blocking pick), `get_tool_status()` -> {ytdlp,ffmpeg,uv} booleans+paths.
vault/trash/cleaner: `vault_status()`, `set_vault_pin(pin)`, `verify_vault_pin(pin)`, `list_vault()`, `move_to_vault(id)`, `restore_from_vault(id)`, `list_trash()`, `restore_trash(id)`, `empty_trash()`, `scan_cleaner()`, `run_cleaner()`.
subs/bookmarks/history: `list_subscriptions()`, `add_subscription(url)`, `remove_subscription(id)`, `check_subscriptions()`, `list_bookmarks()`, `add_bookmark(url)`, `remove_bookmark(url)`, `recent_searches()`, `record_search(query)`, `clear_search_history()`.
bridge: `bridge_status()` -> {running,port}, `install_extension(browser)` , `supported_browsers()`.
All commands: `async fn` returning `Result<T, String>` (map errors with to_string).
Plugins: tauri-plugin-deep-link, tauri-plugin-single-instance, tauri-plugin-dialog, tauri-plugin-opener. Deep links forward to frontend event "deep-link" and auto-enqueue on Download action.
Events: manager EngineEvent forwarded as Tauri event "download-event".

## Frontend (app/ui, vanilla, no build step)
Dark theme default (#0f0f0f bg, Snaptube orange #ff5722 accent — match Kotlin SnaptubeTheme), light theme via [data-theme=light]. Tabs: Download | Play | Settings. Download tab sub-tabs: Search | YouTube | Music | More | Sub. Format sheet modal with presets + expandable all-formats + subtitle choices + filename. Play tab: library grid/list, vinyl audio cards, HTML5 player with speed 0.5–2.0, fullscreen, audio-only mode, floating mini-player bar. Settings: theme, download dir, concurrency, mp3 bitrate, clipboard monitor toggle, cookies path, vault, trash, cleaner, extension install. JS modules communicate ONLY through js/api.js invoke wrappers. No framework, no CDN, system font stack. All files plain .js ES modules, .css, index.html.

## Performance / memory-safety requirements (all crates)
- Workspace release profile (parent Cargo.toml): opt-level=3, lto="fat", codegen-units=1, strip=true.
- No clone-heavy hot paths in parse code; progress parsing allocation-light; db uses prepared statements; manager uses Arc + tokio sync primitives, no busy loops.
- PERF.md documents: binary size strategy, why vanilla JS (no framework runtime), WAL sqlite, semaphore-bounded downloads, zero unsafe.

## Addendum — Library-for-library rewrite (user order 2026-12-01)
Every library/module in the Kotlin/Java app must have a named Rust/Tauri counterpart — see `docs/LIBRARIES.md` for the full binding mapping (Gradle deps, JDK modules, internal modules, packaging). Additional modules beyond the original seat list:
- core `ids.rs`: `pub fn new_id() -> String` (uuid v4, replaces java.util.UUID) + `pub fn new_job_id(url:&str, now:i64) -> String`.
- core `ui_model.rs`: the MediaModels.kt types not in model.rs — enums `MainTab, DownloadSubTab, ThemeMode, SearchFilter, SearchDurationFilter, SearchSortOrder, PlaySubTab, PlayLibraryFilter, PlaySortOrder, SettingsScreen` (serde, label via `label()->&'static str` where Kotlin had one) and structs `PlayerSession, SniffedMediaLink, VideoComment, MediaProbeInfo, LargeFileItem` (serde camelCase).
- engine `probe.rs`: `parse_ffmpeg_info(stderr:&str)->MediaProbeInfo` pure + `pub async fn probe_file(tools:&ToolPaths, path:&Path)->EngineResult<MediaProbeInfo>` (ffmpeg -i, parse stderr; no ffprobe dependency).
- engine `comments.rs`: `parse_comments_json(text:&str)->Vec<VideoComment>` pure (yt-dlp -J `comments` array) + `pub async fn fetch_comments(tools:&ToolPaths, url:&str, limit:u32)->EngineResult<Vec<VideoComment>>`.
- Frontend: `js/icons.js` (Material Icons replacement), `js/remote_image.js` (Coil replacement), `js/player_extras.js` (LyricsSyncBox + keyboard shortcuts: Space/K play-pause, arrows seek ±10 / volume, M mute, F fullscreen), `js/search_filters.js`, `js/play_filters.js`.
- The Python native-host script (stdlib only) is bundled unchanged at `app/src-tauri/resources/snaptube-native-host.py`.


---

# Addendum — Extractor Port Program (R0 survey + plan, 2026-12-05) (BINDING)

User order 2026-12-05: after Kotlin `main` was made 100% same (K8), the
extension improved, and `main` released as v0.0.2, work starts on this branch
("pore rust branch e kaj suru koro" — the plain-words go-ahead for processing
this repo's `rust-tauri` branch). This addendum governs the port of the
**recovered native extractor** (Kotlin K1→K8) into Rust. The sections above
(the Nov desktop-app rewrite) remain in force where they do not conflict;
where they conflict for extractor scope, THIS addendum wins.

## Reference implementation (spec of record, READ-ONLY)

Kotlin on branch `main`, extractor code at head `d792446` (K8-complete;
`main` has since advanced only in `extension/`). 480 desktop `@Test` in 37
files + 32 Android `@Test` (Android module out of scope except contracts).
Behavioural evidence: `docs/EXTRACTOR-IMPL.md` on `main` (K1→K8 sections),
`~/workspace/snaptube-re/EXTRACTOR-RE.md`, the parity matrix
`~/workspace/snaptube-re/full/01-parity-matrix.md` (32/32 rows closed:
23 PARITY, 6 CLOSED-BY-BOUND, 2 WAIVED, 1 deliberate DIVERGENCE — plugin
pinned-cert verification, user-sanctioned; **port the divergence too**).

## R0 survey — what is actually on this branch (2026-12-05)

- Workspace: `snaptube-core` (pure logic: models, site catalog, detect,
  filename/format/id3/subtitle utilities), `snaptube-db` (rusqlite app
  persistence), `snaptube-engine` (yt-dlp/ffmpeg orchestration, download
  manager, axum bridge on 127.0.0.1:17420), `app/src-tauri` (Tauri 2
  commands) + vanilla-JS UI. 80 `.rs` files, 28,721 lines, **884 tests**.
- **There is NO recovered-extractor code on this branch.** No Innertube
  client, no sig/nsig, no PO tokens, no SABR, no Onesie, no plugin system,
  no native downloaders (mtdownload/HLS), no onlineConfig. Extraction is
  yt-dlp only (`engine/extract.rs`, `ytdlp_args.rs`, `ytdlp_parse.rs`).
  This matches the Kotlin app's own fallback role for yt-dlp; the native
  extractor is added as the primary path, yt-dlp stays as fallback —
  exactly the Kotlin `YtDlpService` behaviour.
- CI: `.github/workflows/rust-tauri.yml` — one `rust` job (test, release
  build, fmt hard gate, clippy `-D warnings` hard gate) + Linux bundle job.
  Push to `rust-tauri` under `rust/**` triggers it; `workflow_dispatch`
  available for the second verification run.
- Deps on hand: serde/serde_json/thiserror/tokio (workspace), reqwest
  (rustls) + axum + sha2 (engine), rusqlite + argon2 (db), url + uuid (core).

## Architecture decisions (binding for all R-waves)

1. **New crate `crates/snaptube-extract`** holds the ported extractor:
   pure logic + transport *traits* (mirroring the Kotlin seams). It must not
   depend on reqwest/Tauri directly. `snaptube-engine` provides the concrete
   transports (reqwest HTTP, JS engine) and the orchestration service;
   `app/src-tauri` only calls engine. `#![forbid(unsafe_code)]` everywhere.
2. **HTTP seam**: an `HttpTransport` trait in snaptube-extract mirroring the
   Kotlin Ktor seam's call shape; reqwest implementation in engine (rustls,
   as already configured). Tests use fake transports, as the Kotlin tests do.
3. **JS engine seam**: a `JsEngine` trait in snaptube-extract mirroring
   Kotlin's `JsEngine.kt` seam (Kotlin chose Rhino behind the seam; the
   WebView leg stays a host seam). Rust desktop implementation = **Boa**
   (`boa_engine`, pure Rust) in engine, added in R3. Decipher code must
   never call Boa directly — only the trait.
4. **SABR Wire codecs are hand-written** (as in Kotlin K4a): no prost /
   protobuf codegen. This is what makes the unknown-enum preservation rule
   (parity row 12, K7 A2) expressible exactly. Unknown fields round-trip
   through `unknown_fields` storage, as in Kotlin.
5. **Plugin payload execution is a documented bound, not a fake**: the
   Kotlin desktop loader executes JVM JAR plugins; a Rust runtime cannot.
   R10 ports the gate (ck8-exact), the `PluginStatus` machine, persistence,
   startup loading (K7.1 convention) and the pinned-cert verification
   divergence (fail-closed), and records payload execution as a
   JVM-runtime-bound seam in this contract — the analogue of Kotlin's own
   "desktop-infeasible" notes. Nothing may pretend a JAR ran.
6. **Evidence bounds carry over**: parity-matrix bounds for rows
   7/8/9/15/17/22/24/27/31 are documented bounds in the Rust port too
   (device/Google POT, BotGuard VM bytecode, BaseJsPatch mint snippet,
   Onesie live key, `o.qh8` HLS parser, `o.iq` network leg, Facebook inject
   JS, attestation, legacy rule tables). Honest seams stay honest: desktop
   PO mint returns `webview_unsupported`; Onesie runs only with a
   configured key (`SNAPTUBE_ONESIE_API_KEY`).
7. **Tests are the parity instrument**: each wave translates the named
   Kotlin test files; per-area Rust counts are reported against Kotlin
   counts in the wave report and in the reconciliation table (§R16).
   Tests that cannot translate (host/WebView/device-dependent) are recorded
   in the table with the reason — never silently dropped. Superseded
   Nov-era tests are never deleted silently: a removal is named in the
   wave report and replaced by the Kotlin-derived counterpart where one
   exists.
8. **Native-libs reuse verdicts** (`turjaun985123/snaptube-native-libs-rs`,
   340 tests): `libvideo-rs` (MP4 muxer) and `mp3cvt-rs` (M4A→MP3) are
   *candidates* for the R9 download post-processing path — the Kotlin
   desktop code itself uses ffmpeg there, so reuse is optional and decided
   in R9 with the parity behaviour as the judge; `mmkv-rs`, `fastmd5-rs`,
   `imagehash-rs`, `zstd-jni-rs`, `nms-rs`, `pglarmor-rs`, `daemon-rs`,
   `crashlytics-rs`, `matrix-hook-rs`, `buffer-pgl-rs`, `file-lock-pgl-rs`,
   `tt-ugen-layout-rs` have **no desktop-extractor equivalent** in the
   Kotlin reference (Android-native concerns) — not reused, recorded here
   so the question is settled, not re-litigated per wave.

## Kotlin → Rust module map (extractor scope)

| Kotlin (main, `com.snaptube.desktop`) | Rust target | Wave |
|---|---|---|
| `extractor/ExtractorFramework.kt`, error model | `extract::framework`, `extract::error` | R1 |
| `extractor/YouTubeClientConfig.kt` (32 clients + hosts) | `extract::clients` | R1 |
| `extractor/InnertubeClient.kt` (request/context) | `extract::innertube` | R1 |
| Circuit breaker + persisted store (`PoTokenFailureBreaker` + stores, in `PoTokenProviders.kt`) | `extract::po_token` | R5 |
| `extractor/YouTubeStreamingParser.kt` | `extract::streaming_parser` | R2 |
| `extractor/MovieVideoConfig.kt`, `YouTubeCodecTable.kt` | `extract::movie_config`, `extract::codec_table` | R2 |
| `extractor/AudioTrackLogic.kt`, `OriginalTrackGraft.kt`, `VideoAudioMuxPairing.kt` | `extract::audio_tracks`, `extract::mux_pairing` | R2 |
| `extractor/JsEngine.kt` (seam) + `SignatureDecipherer.kt` | `extract::js_engine` (trait), `extract::decipher`; Boa impl in engine | R3 |
| `extractor/NsigChain.kt`, `DecipherStages.kt` (eg1→znc→vd7→iz1→t2d) | `extract::nsig_chain`, `extract::decipher_stages` | R4 |
| `extractor/PoTokenProviders.kt` (incl. BaseJsPatch, caching, breaker tie-in) | `extract::po_token` | R5 |
| Player POT leg (doc 27 semantics, in `YouTubeExtractor.kt`) | `extract::player_pot` | R5 |
| xf5 parsers (in `PoTokenProviders.kt` / extractor) | `extract::xf5` | R5 |
| GVS token rules (in `YouTubeExtractor.kt`) | `extract::gvs` | R5 |
| `extractor/sabr/wire/*` (8 files: codec, varint, enums, messages) | `extract::sabr::wire` | R6 |
| `extractor/sabr/UmpStreamReader.kt`, `UmpRequestHelper.kt` | `extract::sabr::ump` | R6 |
| `extractor/sabr/SabrPlaybackDataSource.kt`, `SabrState.kt`, `SabrDescriptor.kt`, `SabrFormatStrategy.kt`, `SabrPairedAudio.kt`, `KtorSabrTransport.kt` | `extract::sabr::playback`, engine transport impl | R7 |
| `extractor/onesie/*` (6 files: orchestrator, transports, endpoint resolver, Wa0 codec, Su7 crypto, Urb reader) | `extract::onesie` | R8 |
| `engine/MtDownloader.kt`, `MtSections.kt`, `MtScheduler.kt` | `extract::mtdownload` (+ engine manager integration) | R9 |
| `engine/HlsDownloader.kt` | `extract::hls` | R9 |
| `platform/PluginSystem.kt`, `platform/PluginLoader.kt` | `extract::plugins` | R10 |
| `platform/OnlineConfig.kt`, `platform/AvailabilityChecker.kt` | `extract::online_config`, `extract::availability` | R11 |
| `engine/YtDlpService.kt` (orchestration), `extractor/WebExtractFailureStore.kt` | engine `extract_service` + `extract::failure_store` | R12 |
| `extractor/YouTubeDataAdapter.kt`, `BrowseResponseV2Wire.kt`, §3.1 dispatch + cookie sanitizer | `extract::data_adapter` | R12 |
| `extractor/PageScrapeClients.kt` (+ real fetcher, K8 G8) | `extract::page_scrape` | R13 |
| `extractor/FacebookWebExtractor.kt` (+ background-web provider) | `extract::facebook` | R13 |
| `extractor/OtherSiteFramework.kt`, `OtherSiteExtractors.kt`, `NativeSiteExtractors.kt`, `MetaSearchExtractors.kt`, `SiteInjectCode.kt` | `extract::sites` | R14 |
| `extractor/wandoujia/*` (wire + protostuff models, MixedListClient) | `extract::wandoujia` | R15 |
| `platform/FeedbackClient.kt` (o.pdd mechanism) | `extract::feedback` | R15 |
| App wiring: native-first `extract_info` in Tauri commands, bridge unchanged | engine + `app/src-tauri` | R16 |

Out of scope: Kotlin app UI (`ui/`, `theme/`, `Main.kt` Compose) — the
Tauri UI already exists; `platform-android/` and `platform-seams/` Android
actuals (contracts only, where the desktop seams name them); `data/`
(SQLite app DB — superseded by `snaptube-db`, already at parity for the
app shell); `engine/BrowserBridgeServer.kt` (superseded by engine
`bridge.rs`, contract-compatible); `engine/DownloadManager.kt` app-level
queue (superseded by engine `manager.rs`; the *native downloader* parts
port in R9 behind it).

## Wave plan (dependency order; each wave: consolidated push, CI
## twice-verified green on identical head, report with per-area counts)

- **R0** — this survey + plan (docs only).
- **R1** — extract crate foundation: framework + error model (row 25),
  32-client table + hosts (row 1), Innertube request/context (row 2),
  HTTP transport trait + engine reqwest impl. Tests ←
  `YouTubeExtractorTests` (config/request parts), `ExtractorFrameworkTests`.
  **DONE** — head `1bcbf98`, 54 tests, twice-verified green (push
  47552298882 + dispatch 47553367764).
- **R2** — streaming parser (row 4), MovieVideoConfig, codec table,
  audio-track logic + mux pairing. (Row 3's breaker lives in
  `PoTokenProviders.kt`, so it moved to R5 with the rest of that file.)
  Tests ← `YouTubeExtractorTests` (parser parts),
  `OriginalTrackAndPairingTests`, codec/movie tests in
  `ExtractorFrameworkTests` + `K5HostOrchestrationTests`.
  **DONE** — head `e01b92b`, twice-verified green (push
  47557590373 + dispatch 47558483410).
- **R3** — JS engine trait + Boa impl, SignatureDecipherer (row 5):
  player-JS fetch/cache, function extraction, sig execution; preload
  scheduler hook shape (wired in R12). Tests ← `SignatureDeciphererTests`,
  `DecipherEndToEndTests` (sig parts).
  **DONE** — head `0e4bc56`, 36 new tests (15 JS-seam + 21 decipher;
  workspace 1,027 tests green at the fmt round), twice-verified green
  (push 47852910962 + dispatch 47883923659) after 5 fix rounds
  (raw-string typo, Boa 0.20 `as_function` on `JsValue`, pattern
  transcription slips — all 8 l9d patterns differ-verified
  byte-identical to Kotlin, fmt, clippy).
- **R4** — nsig chain (row 6): eg1→znc→vd7→iz1→t2d, byte-identical
  patterns incl. ne8 preamble; znc via WebView seam (desktop honest
  absence, as Kotlin desktop). Tests ← `K82ChainStagesTests`,
  `DecipherEndToEndTests` (nsig parts).
  **DONE** — head `e7700ef`, 46 new tests (decipher_stages 19 +
  nsig_chain 27), twice-verified green (push 47901127449 + dispatch
  47902547067).
- **R5** — PO tokens (rows 7, 8, 9, 11): providers (WebView seam →
  `webview_unsupported` on desktop; BaseJsPatch), caching provider,
  player-POT leg per doc 27, xf5 parsers (row 10), GVS rules, and the
  row-3 circuit breaker (`PoTokenFailureBreaker` + in-memory/file stores).
  Tests ← `PoTokenProvidersTests`, `BreakerLiteralDurationTests`.
  **DONE** — head `61447be`, 69 new tests (po_token 26, xf5 20,
  player_pot 14, gvs 9; all 24 named Kotlin tests translated — the
  caching test lives in player_pot — plus supporting units for the
  xf5/GVS/player-pot legs), twice-verified green (push 47914129510 +
  dispatch 47916700223) after 4 fix rounds (MutexGuard deref ×2,
  test-side Arc move ×2, 30 fmt hunks, 1 clippy as_chunks).
- **R6** — SABR wire (rows 12, 13): hand-written codecs, enums WITH
  unknown-value preservation, unknown-fields round-trip, UMP reader +
  retry. Tests ← `SabrWireCodecTests`, `SabrWireInventoryFixtureTests`,
  `SabrUmpTransportTests` (reader parts).
  **DONE** — head `da76285`, 115 new tests (codec 14, ump_varint 9,
  enums 15, common 12, data 6, request 24, response 21, onesie 10,
  ump reader 4; workspace 1,257 tests green), twice-verified green
  (push 47935909125 + dispatch 47938187361) after 4 fix rounds
  (UMP-encode unwrap in reader tests + Debug bound, 110 rustfmt hunks,
  scoped `collapsible_match` allow for the Kotlin-mirroring decode
  loops + doc-indent fix, 26 redundant-closure fn paths). Boundary
  adjustment, recorded: `UmpRequestHelper` ports in R7, not R6 — it is
  inseparable from `UmpSessionState`/`FormatState`/`UmpException`
  (`SabrState.kt`, R7 scope), and its tests are the dispatch parts of
  `SabrUmpTransportTests`, already assigned to R7.
- **R7** — SABR playback (row 14): data source, session state,
  descriptor, format strategy, paired audio, transport impl in engine.
  Tests ← `SabrPlaybackIntegrationTests`, `SabrUmpTransportTests`.
- **R8** — Onesie (row 15): orchestrator, transports, endpoint resolver,
  Wa0 client-key codec, Su7 crypto, Urb UMP reader; POT table pinned
  (K8 G10). Tests ← `OnesieTransportTests`, `K81PotTableAndApiTests`.
- **R9** — downloaders (rows 16, 17): mtdownload (sections, **bare-array
  resume shape**, scheduler), HLS; native path integrated behind engine's
  DownloadManager next to yt-dlp. Tests ← `MtDownloaderTests`,
  `DownloaderExecutionTests`, `HlsAndPairingTests`.
- **R10** — plugin system (rows 18, 19): ck8-exact gate, PluginStatus
  machine, `PLUGIN_INFO_<name>` persistence, startup loading
  (`SNAPTUBE_PLUGIN_DIR`, `<name>--<version>.jar`, pinned certs via
  `SNAPTUBE_PLUGIN_TRUSTED_CERT_SHA256`), **pinned-cert verification
  divergence ported, fail-closed**; payload execution = JVM-bound seam
  (decision 5). Tests ← `PluginSystemTests`, `PluginLoaderTests`.
  Known-hard item: JAR signer-cert fingerprint from META-INF PKCS#7 in
  pure Rust — if it cannot be done with available crates, the loader
  fails closed and the bound is documented here, never bypassed.
- **R11** — onlineConfig + availability (row 20): client over persisted
  file KV store, startup refresh (fail-open), `rewriteLocation` in the
  extraction flow, availability gate default-ON + `SNAPTUBE_AVAILABILITY_GATE`
  kill switch. Tests ← `PlatformConfigTests`, `K85OnlineConfigWiringTests`.
- **R12** — host orchestration + dataadapter (rows 21, 22): engine
  `extract_service` (native-first sweep with yt-dlp fallback, preload
  scheduler ≈5 s + dummy `jNQXAC9IVRw`, failure-store drain/clear),
  YouTubeDataAdapter search/browse, engine dispatch (the `o.iq` network
  leg stays a seam — K8 bound), cookie sanitizer call site.
  Tests ← `K5HostOrchestrationTests`, `K5SmallCompletionsTests`,
  `DataAdapterWiringTests`, `K7WiringTests`, `K71ClosureTests` (applicable).
- **R13** — page-scrape + YOUTUBEAPI (row 23), Facebook (row 24):
  PageScrapeClients with the real reqwest fetcher, host-gated API client;
  FacebookWebExtractor + background-web provider seam.
  Tests ← `K83EngineAndFacebookTests`, `ExtractorIntegrationTests`.
- **R14** — other-site extractors (row 31): framework + 13 extractors +
  meta-search + SiteInjectCode; documented-unrecovered rule tables stay
  honest seams (`NOT_SUPPORTED`, claiming nothing). Tests ←
  `K81OtherSiteExtractorTests`.
- **R15** — wandoujia-em + feedback: wire/protostuff models (proto-v2
  types: `nextOffset` int32 ×2, `clear` bool), MixedListClient;
  FeedbackClient with the recovered `o.pdd` local-flag host mechanism.
  Tests ← `K83WandoujiaWireTests`, `K83FeedbackClientTests`.
- **R16** — app integration + closure: Tauri `extract_info` native-first
  (bridge contract untouched), full 480-test reconciliation table
  (translated / recorded-untranslatable with reasons), `PARITY.md`
  addendum scoring the extractor program, final self-audit of this
  contract's claims. Tests ← `SnaptubeDesktopTests`,
  `ExtractorIntegrationTests` (remaining), `K7WiringTests` (remaining).

## Standing rules (unchanged, restated for this program)

NO local builds — GitHub Actions CI only; consolidated pushes per wave;
report every CI verdict, pass or fail; finish standard per wave =
twice-verified green (two consecutive successful runs, identical head);
`main` is read-only reference; `extension/` untouched; bridge
127.0.0.1:17420 contract keeps working throughout; fmt + clippy
`-D warnings` are hard gates on this branch.
