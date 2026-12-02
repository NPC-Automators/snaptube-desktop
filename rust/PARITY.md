# Snaptube Desktop — Parity Matrix (Kotlin/Compose → Rust + Tauri 2)

Every feature advertised in the top-level `README.md` (and, for the browser
extension, in `extension/README.md`) of the Kotlin + Compose Multiplatform app,
mapped to the Rust/Tauri file(s) that implement it in this rewrite.

## Status legend — read this first

- **`implemented (CI green: compile+tests+release build)`** — the code
  compiles, the workspace test suite passes, and the release build succeeds
  in GitHub Actions CI (`.github/workflows/rust-tauri.yml`). First green
  run: **46585238091** (2026-12-01, head `4df39e9`) — **884 tests passed,
  0 failed**, `cargo build --workspace --release` success, frontend JS
  syntax job success.
- **CI green is not runtime verification.** The app has not yet been run
  on a desktop and the browser extension has not yet been exercised
  live against the Rust bridge. Rows become "verified" only after those
  runtime checks.
- **Wave 2 (2026-12-02):** `cargo fmt --check` and
  `cargo clippy --workspace --all-targets -- -D warnings` are now **hard
  gates** (both verified clean workspace-wide in run **46773036773**:
  0 fmt diffs, 0 clippy errors; gate flip confirmed green in run
  **46774776691**). The CI `bundle` job builds the Linux installers —
  `.deb`, `.rpm` and `.AppImage` — with the Tauri CLI on every push
  (first success run **46764009259**, artifact `snaptube-linux-installers`,
  ~102 MB total) — but no installer has been *installed* on a desktop
  yet. The five Kotlin catalog brands Wave 1 left as Generic (OK.ru,
  Rumble, SnackVideo, Audiomack, Kick) are now dedicated `Platform`
  variants: the core catalog holds all 20 Kotlin entries 1:1.
- Library-for-library parity (every Gradle dependency, JDK module, and
  internal Kotlin module) is tracked separately in
  [`docs/LIBRARIES.md`](docs/LIBRARIES.md); performance and memory-safety
  strategy is documented in [`PERF.md`](PERF.md).

Paths are relative to `rust/` unless they start with `extension/` (repo root).

## 1. Download Tab — sub-tabs and shell

| README feature | Kotlin source | Rust implementation file(s) | Status |
|---|---|---|---|
| Download tab with `Search \| YouTube \| Music \| More \| Sub` sub-tabs | `ui/download/DownloadTabScreen.kt`, `model/MediaModels.kt` (`MainTab`, `DownloadSubTab`) | `app/ui/js/download_tab.js`, `app/ui/index.html`; sub-tab enums in `crates/snaptube-core/src/ui_model.rs` | implemented (CI green: compile+tests+release build) |
| Snaptube dark/light theme (hero screens, orange accent) | `theme/SnaptubeTheme.kt` | `app/ui/css/app.css` (dark `#0f0f0f`, accent `#ff5722`, `[data-theme=light]`), `app/ui/js/theme.js` | implemented (CI green: compile+tests+release build) |

## 2. Search sub-tab

| README feature | Kotlin source | Rust implementation file(s) | Status |
|---|---|---|---|
| Live YouTube search suggestions | `ui/download/DownloadTabScreen.kt`, `engine/YtDlpService.kt` | `crates/snaptube-engine/src/suggest.rs` (`fetch_suggestions`, `parse_suggestions`); command `get_suggestions` in `app/src-tauri/src/commands_search.rs`; UI in `app/ui/js/search.js` | implemented (CI green: compile+tests+release build) |
| Recent search history | `data/SnaptubeDatabase.kt` | `crates/snaptube-db/src/history.rs` (`record_search`, `recent_searches`, `clear_history`); commands in `app/src-tauri/src/commands_subs.rs`; UI in `app/ui/js/history_bookmarks.js` | implemented (CI green: compile+tests+release build) |
| Instant URL detection (YouTube, Instagram, Facebook, Twitter/X, TikTok, Vimeo, SoundCloud, etc.) | `data/SiteCatalog.kt`, `ui/download/DownloadTabScreen.kt` | `crates/snaptube-core/src/detect.rs` (`detect_platform`, `is_supported_url`, `classify_input`, `normalize_url`), `crates/snaptube-core/src/site.rs`, `crates/snaptube-core/src/sites.rs`; command `detect_input` in `app/src-tauri/src/commands_search.rs`; UI in `app/ui/js/search.js` | implemented (CI green: compile+tests+release build) |
| Search execution via yt-dlp (`ytsearch`) | `engine/YtDlpService.kt` | `crates/snaptube-engine/src/extract.rs` (`search_youtube`), `crates/snaptube-engine/src/ytdlp_args.rs` (`search_args`), `crates/snaptube-engine/src/ytdlp_parse.rs` (`parse_search_json_lines`); command `search_videos` in `app/src-tauri/src/commands_search.rs` | implemented (CI green: compile+tests+release build) |
| Search filters (type / duration / sort) | `model/MediaModels.kt` (`SearchFilter`, `SearchDurationFilter`, `SearchSortOrder`), `ui/download/DownloadTabScreen.kt` | Filter enums in `crates/snaptube-core/src/ui_model.rs`; UI logic in `app/ui/js/search_filters.js` | implemented (CI green: compile+tests+release build) |

## 3. YouTube sub-tab (category feed)

| README feature | Kotlin source | Rust implementation file(s) | Status |
|---|---|---|---|
| Multi-column live feed by category (`Trending`, `Music`, `Gaming`, `News`, `Tech`, `Bangla`) | `ui/download/DownloadTabScreen.kt` | `crates/snaptube-core/src/feed_model.rs` (`FeedCategory`, `search_query_for`); `crates/snaptube-engine/src/feed.rs` (`category_feed`); command `category_feed` in `app/src-tauri/src/commands_search.rs`; UI in `app/ui/js/youtube_feed.js` | implemented (CI green: compile+tests+release build) |
| Quick playback and download from feed cards | `ui/download/DownloadTabScreen.kt` | `app/ui/js/youtube_feed.js` with `app/ui/js/player.js` and the `enqueue_download` command in `app/src-tauri/src/commands_download.rs` | implemented (CI green: compile+tests+release build) |

## 4. Music sub-tab

| README feature | Kotlin source | Rust implementation file(s) | Status |
|---|---|---|---|
| Curated audio carousels (`Trending Music`, `Bollywood & Indian Hits`, `Bangla Favorites`, `Chill & Lo-Fi Beats`) | `ui/download/DownloadTabScreen.kt` | `crates/snaptube-core/src/feed_model.rs` (`music_shelves`); `crates/snaptube-engine/src/feed.rs` (`music_shelf_items`); commands `music_shelves` / `music_shelf_items` in `app/src-tauri/src/commands_search.rs`; UI in `app/ui/js/music.js` | implemented (CI green: compile+tests+release build) |

## 5. More sub-tab (platform hub)

| README feature | Kotlin source | Rust implementation file(s) | Status |
|---|---|---|---|
| Platform downloader hub (YouTube, Instagram, Facebook, Twitter/X, TikTok, Vimeo, Dailymotion, SoundCloud, Twitch, Reddit, Bilibili, etc. — full catalog incl. Pinterest, Snapchat, LinkedIn, Tumblr, Mixcloud, Bandcamp, OK.ru, Rumble, SnackVideo, Audiomack, Kick, Generic) | `data/SiteCatalog.kt`, `ui/download/DownloadTabScreen.kt` | `crates/snaptube-core/src/sites.rs` (`catalog`, `site_for`), `crates/snaptube-core/src/site.rs` (`Platform`, `SiteDefinition`); UI in `app/ui/js/more.js` | implemented (CI green: compile+tests+release build) |
| Ad/tracker URL filter | `ui/download/DownloadTabScreen.kt` | `crates/snaptube-core/src/detect.rs` (`is_ad_or_tracker_url`) | implemented (CI green: compile+tests+release build) |
| Bookmarking of hub sites/pages | `data/SnaptubeDatabase.kt`, `ui/download/DownloadTabScreen.kt` | `crates/snaptube-db/src/bookmarks.rs`; commands `list_bookmarks` / `add_bookmark` / `remove_bookmark` in `app/src-tauri/src/commands_subs.rs`; UI in `app/ui/js/history_bookmarks.js`, `app/ui/js/more.js` | implemented (CI green: compile+tests+release build) |

## 6. Sub sub-tab (subscriptions)

| README feature | Kotlin source | Rust implementation file(s) | Status |
|---|---|---|---|
| Channel & playlist subscriptions | `data/SnaptubeDatabase.kt`, `ui/download/DownloadTabScreen.kt` | `crates/snaptube-db/src/subscriptions.rs`; `crates/snaptube-engine/src/subscribe_update.rs` (`check_subscription`); commands `list_subscriptions` / `add_subscription` / `remove_subscription` / `check_subscriptions` in `app/src-tauri/src/commands_subs.rs`; UI in `app/ui/js/subs.js` | implemented (CI green: compile+tests+release build) |
| Batch downloads from subscriptions / playlists | `engine/DownloadManager.kt`, `ui/download/DownloadTabScreen.kt` | `crates/snaptube-core/src/playlist.rs` (`flatten_entries`, `batch_jobs`); `crates/snaptube-engine/src/ytdlp_args.rs` (`flat_playlist_args`); `crates/snaptube-engine/src/manager.rs` (`DownloadManager::enqueue`) | implemented (CI green: compile+tests+release build) |
| User playlists (create, add/remove items) | `data/SnaptubeDatabase.kt` | `crates/snaptube-db/src/playlists.rs` | implemented (CI green: compile+tests+release build) |

## 7. Choose Format Sheet

| README feature | Kotlin source | Rust implementation file(s) | Status |
|---|---|---|---|
| Quick preset `Fast` (M4A/Opus audio) | `ui/components/FormatPickerDialog.kt` | `crates/snaptube-core/src/presets.rs` (`PresetKind::FastAudio`, `format_selector`, `postprocessors`); UI in `app/ui/js/format_sheet.js` | implemented (CI green: compile+tests+release build) |
| Quick preset `Classic MP3` | `ui/components/FormatPickerDialog.kt`, `engine/YtDlpService.kt` | `crates/snaptube-core/src/presets.rs` (`PresetKind::ClassicMp3`); ffmpeg conversion args in `crates/snaptube-engine/src/ffmpeg.rs` (`to_mp3_args`); UI in `app/ui/js/format_sheet.js` | implemented (CI green: compile+tests+release build) |
| ID3 metadata & cover art embedded in Classic MP3 | `ui/components/FormatPickerDialog.kt`, `engine/YtDlpService.kt` | `crates/snaptube-core/src/id3.rs` (`build_id3v2` — TIT2/TPE1/TALB/APIC, `prepend_id3`); `crates/snaptube-engine/src/ffmpeg.rs` (`embed_thumbnail_args`); thumbnail bytes from `crates/snaptube-engine/src/thumbnail.rs` | implemented (CI green: compile+tests+release build) |
| Quick preset `Fast 360p` | `ui/components/FormatPickerDialog.kt` | `crates/snaptube-core/src/presets.rs` (`PresetKind::Fast360`); UI in `app/ui/js/format_sheet.js` | implemented (CI green: compile+tests+release build) |
| Quick preset `High quality 720p` | `ui/components/FormatPickerDialog.kt` | `crates/snaptube-core/src/presets.rs` (`PresetKind::High720`); UI in `app/ui/js/format_sheet.js` | implemented (CI green: compile+tests+release build) |
| Best-quality preset | `ui/components/FormatPickerDialog.kt` | `crates/snaptube-core/src/presets.rs` (`PresetKind::Best`); UI in `app/ui/js/format_sheet.js` | implemented (CI green: compile+tests+release build) |
| Expandable **More formats (All)** up to 1080p/4K | `ui/components/FormatPickerDialog.kt`, `model/MediaModels.kt` (`MediaFormat`) | `crates/snaptube-core/src/model.rs` (`MediaFormat`, `ExtractResult`); ranking in `crates/snaptube-core/src/quality.rs` (`sort_formats`, `best_audio`, `best_video`, `merge_candidates`); extraction in `crates/snaptube-engine/src/extract.rs` (`extract_info`) + `crates/snaptube-engine/src/ytdlp_parse.rs` (`parse_extract_json`); command `extract_info` in `app/src-tauri/src/commands_search.rs`; expandable list in `app/ui/js/format_sheet.js` | implemented (CI green: compile+tests+release build) |
| Subtitle/caption selection | `ui/components/FormatPickerDialog.kt`, `model/MediaModels.kt` (`SubtitleTrack`) | `crates/snaptube-core/src/model.rs` (`SubtitleTrack`); language matching in `crates/snaptube-core/src/lang.rs` (`subtitle_preferences`, `normalize_lang`); subtitle args in `crates/snaptube-engine/src/ytdlp_args.rs` (`download_args`); UI in `app/ui/js/format_sheet.js` | implemented (CI green: compile+tests+release build) |
| Filename customization | `ui/components/FormatPickerDialog.kt`, `util/FormatUtils.kt` | `crates/snaptube-core/src/filename.rs` (`sanitize_filename`, `render_template`, `dedupe_path`); UI in `app/ui/js/format_sheet.js` | implemented (CI green: compile+tests+release build) |

## 8. Play Tab & built-in media player

| README feature | Kotlin source | Rust implementation file(s) | Status |
|---|---|---|---|
| SQLite-backed library at `~/.local/share/snaptube-desktop/snaptube.db` (app-data dir equivalent under Tauri) | `data/SnaptubeDatabase.kt` | `crates/snaptube-db/src/conn.rs` (`open_db`, WAL), `crates/snaptube-db/src/schema.rs` (`migrate`), `crates/snaptube-db/src/library.rs` (`LibraryEntry` + CRUD); DB path resolved via Tauri `app_data_dir` in `app/src-tauri/src/state.rs` | implemented (CI green: compile+tests+release build) |
| Live download queue progress | `engine/DownloadManager.kt`, `ui/play/PlayTabScreen.kt` | `crates/snaptube-engine/src/manager.rs`, `crates/snaptube-engine/src/download.rs` (progress streaming), `crates/snaptube-engine/src/ytdlp_parse.rs` (`parse_progress_line`), `crates/snaptube-engine/src/events.rs` (`EngineEvent`, forwarded as Tauri event `download-event`); UI in `app/ui/js/queue.js` | implemented (CI green: compile+tests+release build) |
| Pause / resume / retry downloads | `engine/DownloadManager.kt` | `crates/snaptube-engine/src/manager.rs` (`pause`, `resume`, `cancel`, `retry`); commands `pause_download` / `resume_download` / `cancel_download` / `retry_download` / `list_downloads` / `clear_finished_downloads` in `app/src-tauri/src/commands_download.rs`; persistence in `crates/snaptube-db/src/downloads.rs`; UI in `app/ui/js/queue.js` | implemented (CI green: compile+tests+release build) |
| Library filter, search, rename | `ui/play/PlayTabScreen.kt`, `model/MediaModels.kt` (`PlayLibraryFilter`, `PlaySortOrder`) | Filter/sort enums in `crates/snaptube-core/src/ui_model.rs`; `crates/snaptube-db/src/library.rs` (`list_entries(filter, search)`); commands in `app/src-tauri/src/commands_library.rs`; UI in `app/ui/js/play_tab.js`, `app/ui/js/play_filters.js` | implemented (CI green: compile+tests+release build) |
| Library favorites and play counts | `data/SnaptubeDatabase.kt`, `ui/play/PlayTabScreen.kt` | `crates/snaptube-db/src/library.rs` (`toggle_favorite`, `mark_played`); commands `toggle_favorite` / `mark_played` / `remove_library_entry` in `app/src-tauri/src/commands_library.rs` | implemented (CI green: compile+tests+release build) |
| Vinyl disc audio cards | `ui/components/SnaptubeComponents.kt` (`VinylAudioThumbnail`), `ui/play/PlayTabScreen.kt` | `app/ui/js/play_tab.js`, `app/ui/css/app.css`; thumbnails via `app/ui/js/remote_image.js` | implemented (CI green: compile+tests+release build) |
| Embedded video & audio player (was GStreamer/`composemediaplayer`; now the system webview's HTML5 media stack) | `ui/player/MediaPlayerView.kt` | `app/ui/js/player.js`, `app/ui/css/player.css`; commands in `app/src-tauri/src/commands_player.rs` (`play_file` returns an asset URL) | implemented (CI green: compile+tests+release build) |
| Speed control `0.5x`–`2.0x` | `ui/player/MediaPlayerView.kt` | `app/ui/js/player.js` | implemented (CI green: compile+tests+release build) |
| Player subtitles | `ui/player/MediaPlayerView.kt`, `util/FormatUtils.kt` | Cue parsing/conversion in `crates/snaptube-core/src/subtitle.rs` (`parse_vtt`, `parse_srt`, `to_srt`, `to_vtt`); rendering in `app/ui/js/player.js` | implemented (CI green: compile+tests+release build) |
| Fullscreen | `ui/player/MediaPlayerView.kt` | `app/ui/js/player.js`, `app/ui/js/player_extras.js` | implemented (CI green: compile+tests+release build) |
| Audio-only mode | `ui/player/MediaPlayerView.kt` | `app/ui/js/player.js` | implemented (CI green: compile+tests+release build) |
| Floating Mini-Player Bar | `ui/player/MediaPlayerView.kt` (`MiniPlayerBar`) | `app/ui/js/player.js`, `app/ui/css/player.css` | implemented (CI green: compile+tests+release build) |
| Lyrics-sync box + player keyboard shortcuts (Space/K, arrows ±10s/volume, M mute, F fullscreen) | `ui/player/MediaPlayerView.kt` (`LyricsSyncBox`) | `app/ui/js/player_extras.js` | implemented (CI green: compile+tests+release build) |
| Video comments | `model/MediaModels.kt` (`VideoComment`), `engine/YtDlpService.kt` | `crates/snaptube-core/src/ui_model.rs` (`VideoComment`); `crates/snaptube-engine/src/comments.rs` (`parse_comments_json`, `fetch_comments`) | implemented (CI green: compile+tests+release build) |
| Media probe info (duration/streams of local files) | `model/MediaModels.kt` (`MediaProbeInfo`), `engine/YtDlpService.kt` | `crates/snaptube-core/src/ui_model.rs` (`MediaProbeInfo`); `crates/snaptube-engine/src/probe.rs` (`parse_ffmpeg_info`, `probe_file`) | implemented (CI green: compile+tests+release build) |
| Open file location | `ui/play/PlayTabScreen.kt` | Command `open_file_location` in `app/src-tauri/src/commands_library.rs` (tauri-plugin-opener) | implemented (CI green: compile+tests+release build) |

## 9. Settings, Vault, Trash & Cleaner

| README feature | Kotlin source | Rust implementation file(s) | Status |
|---|---|---|---|
| Theme setting (`Dark`, `Light`, `System`) | `ui/settings/SettingsTabScreen.kt`, `theme/SnaptubeTheme.kt` | `crates/snaptube-db/src/settings.rs` (`AppSettings`); `crates/snaptube-core/src/ui_model.rs` (`ThemeMode`); commands `get_settings` / `save_settings` in `app/src-tauri/src/commands_settings.rs`; UI in `app/ui/js/settings.js`, `app/ui/js/theme.js` | implemented (CI green: compile+tests+release build) |
| Download directory picker | `ui/settings/SettingsTabScreen.kt` | Command `pick_download_dir` in `app/src-tauri/src/commands_settings.rs` (tauri-plugin-dialog); UI in `app/ui/js/settings.js` | implemented (CI green: compile+tests+release build) |
| Concurrent download limit | `ui/settings/SettingsTabScreen.kt`, `engine/DownloadManager.kt` | `crates/snaptube-db/src/settings.rs` (`concurrent_limit`, default 3); enforced by the tokio semaphore in `crates/snaptube-engine/src/manager.rs` | implemented (CI green: compile+tests+release build) |
| MP3 bitrate (`128`/`192`/`320` kbps) | `ui/settings/SettingsTabScreen.kt` | `crates/snaptube-db/src/settings.rs` (`mp3_bitrate`, default 192); consumed by `crates/snaptube-core/src/presets.rs` (`format_selector`, `postprocessors`) and `crates/snaptube-engine/src/ffmpeg.rs` (`to_mp3_args`) | implemented (CI green: compile+tests+release build) |
| Clipboard link monitor | `util/ClipboardHelper.kt`, `ui/settings/SettingsTabScreen.kt` | `crates/snaptube-engine/src/clipboard.rs` (`ClipboardMonitor::observe`); UI watcher in `app/ui/js/clipboard_watch.js`; toggle in `crates/snaptube-db/src/settings.rs` (`clipboard_monitor`) | implemented (CI green: compile+tests+release build) |
| `cookies.txt` support | `ui/settings/SettingsTabScreen.kt`, `engine/YtDlpService.kt` | `crates/snaptube-db/src/settings.rs` (`cookies_path`); `crates/snaptube-engine/src/net.rs` (`http_client`, `cookies_header`); cookies passed through `crates/snaptube-engine/src/ytdlp_args.rs` (`download_args`) | implemented (CI green: compile+tests+release build) |
| PIN-protected Vault | `ui/settings/SettingsTabScreen.kt`, `data/SnaptubeDatabase.kt` | `crates/snaptube-db/src/vault.rs` (argon2 PIN hash — PIN never stored plain; `set_pin`, `verify_pin`, `is_pin_set`, `VaultItem` CRUD); commands `vault_status` / `set_vault_pin` / `verify_vault_pin` / `list_vault` / `move_to_vault` / `restore_from_vault` in `app/src-tauri/src/commands_vault.rs`; UI in `app/ui/js/vault.js` | implemented (CI green: compile+tests+release build) |
| Trash — recover deleted files | `ui/settings/SettingsTabScreen.kt`, `data/SnaptubeDatabase.kt` | `crates/snaptube-db/src/trash.rs` (`TrashItem` CRUD); commands `list_trash` / `restore_trash` / `empty_trash` in `app/src-tauri/src/commands_vault.rs`; UI in `app/ui/js/settings.js` | implemented (CI green: compile+tests+release build) |
| Junk & Cache Clean | `ui/settings/SettingsTabScreen.kt` | `crates/snaptube-engine/src/cleaner.rs` (`scan`, `clean` — `.part`/`.tmp`/`.ytdl`/zero-byte junk); commands `scan_cleaner` / `run_cleaner` in `app/src-tauri/src/commands_vault.rs`; UI in `app/ui/js/cleaner.js` | implemented (CI green: compile+tests+release build) |
| Large files clean | `ui/settings/SettingsTabScreen.kt`, `model/MediaModels.kt` (`LargeFileItem`) | `crates/snaptube-engine/src/cleaner.rs` (`LargeFile`, threshold scan); `crates/snaptube-core/src/ui_model.rs` (`LargeFileItem`); UI in `app/ui/js/cleaner.js` | implemented (CI green: compile+tests+release build) |
| Settings / usage statistics | `data/SnaptubeDatabase.kt` | `crates/snaptube-db/src/stats.rs` (`DbStats`, `compute_stats`) | implemented (CI green: compile+tests+release build) |
| Tool status (yt-dlp / ffmpeg / uv detected) | `engine/ToolchainLocator.kt`, `ui/settings/SettingsTabScreen.kt` | `crates/snaptube-engine/src/toolchain.rs` (`locate`, `ToolPaths`); command `get_tool_status` in `app/src-tauri/src/commands_settings.rs` | implemented (CI green: compile+tests+release build) |

## 10. Browser Extension bridge & installer (desktop side)

| README feature | Kotlin source | Rust implementation file(s) | Status |
|---|---|---|---|
| Bridge server on `127.0.0.1:17420` (same paths the existing extension already calls: `GET /health`, `POST /share`, `POST /extract`, `POST /download`, `GET /queue`, `POST /queue/{id}/pause`, `POST /queue/{id}/resume`, `DELETE /queue/{id}`) | `engine/BrowserBridgeServer.kt` | `crates/snaptube-engine/src/bridge.rs` (`bridge_router`, `serve_bridge`, binds 127.0.0.1 only); DTOs in `crates/snaptube-engine/src/bridge_model.rs`; command `bridge_status` in `app/src-tauri/src/commands_bridge.rs` | implemented (CI green: compile+tests+release build) |
| Browser Extension installer (Native Messaging manifests) | `engine/BrowserExtensionInstaller.kt` | `crates/snaptube-engine/src/extinstall.rs` (`native_host_manifest`, `install_plan`, `write_manifest` called by the app layer); commands `install_extension` / `supported_browsers` in `app/src-tauri/src/commands_bridge.rs`; UI in `app/ui/js/settings.js` | implemented (CI green: compile+tests+release build) |
| `snaptube://` deep-link handler (`download` / `open` / `share`) | `engine/DeepLinkRouter.kt`, `Main.kt` | `crates/snaptube-engine/src/deeplink.rs` (`parse_deep_link`, `DeepLinkAction`); wired via tauri-plugin-deep-link + tauri-plugin-single-instance in `app/src-tauri/src/lib.rs`, forwarded to the frontend as the `deep-link` event, `Download` actions auto-enqueue | implemented (CI green: compile+tests+release build) |
| Native Messaging host script | `src/main/resources/snaptube-native-host.py` | Copied unchanged to `app/src-tauri/resources/snaptube-native-host.py` (bundled resource) | implemented (CI green: compile+tests+release build) |

## 11. Cross-Browser Share Extension (`extension/` — kept unchanged)

The extension itself is **not rewritten**: the JS under `extension/` stays
byte-for-byte the original, and parity means the Rust side keeps the protocol
it speaks. The rows below are therefore about the Rust counterparts the
extension depends on.

| Extension feature (extension/README.md) | Rust counterpart it depends on | Status |
|---|---|---|
| Works on Brave, Chrome, Chromium, Edge, Vivaldi (`extension/chromium`) and Firefox / LibreWolf (`extension/firefox`) | `crates/snaptube-engine/src/extinstall.rs` (`BrowserKind` incl. Chromium, Chrome, Brave, Edge, Vivaldi, Firefox, LibreWolf) | implemented (CI green: compile+tests+release build) |
| Share to Snaptube — opens the desktop Format Sheet (`Alt+Shift+S`, floating button, context menus) | `POST /share` in `crates/snaptube-engine/src/bridge.rs`; format sheet in `app/ui/js/format_sheet.js` | implemented (CI green: compile+tests+release build) |
| In-popup format extraction | `POST /extract` in `crates/snaptube-engine/src/bridge.rs` → `crates/snaptube-engine/src/extract.rs` (`extract_info`) | implemented (CI green: compile+tests+release build) |
| One-click `Classic MP3` / `720p` / `1080p` downloads | `POST /download` in `crates/snaptube-engine/src/bridge.rs` (`BridgeDownloadRequest` in `bridge_model.rs`) → `crates/snaptube-engine/src/manager.rs` | implemented (CI green: compile+tests+release build) |
| Passive media stream sniffing (with ad/tracker filtering) | Sniffing stays in the unchanged extension; link type in `crates/snaptube-core/src/ui_model.rs` (`SniffedMediaLink`); filter in `crates/snaptube-core/src/detect.rs` (`is_ad_or_tracker_url`) | implemented (CI green: compile+tests+release build) |
| Live Queue monitoring (progress, pause/resume, play, open folder) | `GET /queue`, `POST /queue/{id}/pause`, `POST /queue/{id}/resume`, `DELETE /queue/{id}` in `crates/snaptube-engine/src/bridge.rs` (`BridgeQueueItem` in `bridge_model.rs`) | implemented (CI green: compile+tests+release build) |
| Auto-launch when the app is closed (Native Messaging host / `snaptube://` fallback) | `app/src-tauri/resources/snaptube-native-host.py` (unchanged); `crates/snaptube-engine/src/deeplink.rs`; single-instance handling in `app/src-tauri/src/lib.rs` | implemented (CI green: compile+tests+release build) |

## 12. Requirements & runtime tools

| README requirement | Rust treatment | Status |
|---|---|---|
| FFmpeg (merge HD video+audio, convert Classic MP3) | Same external tool, located by `crates/snaptube-engine/src/toolchain.rs`, spawned as argv arrays only (no shell) from `crates/snaptube-engine/src/ffmpeg.rs` and `crates/snaptube-engine/src/download.rs` | implemented (CI green: compile+tests+release build) |
| yt-dlp on `PATH`, `~/.local/bin/yt-dlp`, or via `uv tool run yt-dlp` | `crates/snaptube-engine/src/toolchain.rs` (`locate`, `ytdlp_command` with the `uv tool run yt-dlp` fallback) | implemented (CI green: compile+tests+release build) |
| GStreamer 1.0 runtime for embedded playback | **Replaced, not ported:** playback uses the system webview's HTML5 media stack (WebKitGTK on Linux, which itself uses GStreamer under the hood). No GStreamer binding exists in the Rust code — see `docs/LIBRARIES.md` | implemented (CI green: compile+tests+release build) |
| JDK 21+ | **No longer required at runtime:** the Tauri bundler ships one native binary with no bundled JVM (installers per `app/src-tauri/tauri.conf.json`) | implemented (CI green: compile+tests+release build) |

## 13. Cross-cutting behaviour

| Behaviour | Rust implementation file(s) | Status |
|---|---|---|
| Formatting helpers (filesize, duration, bitrate, speed, ETA, view counts) | `crates/snaptube-core/src/format_utils.rs` (port of `util/FormatUtils.kt`) | implemented (CI green: compile+tests+release build) |
| Text helpers (truncate, slugify, title-from-URL) | `crates/snaptube-core/src/text.rs` | implemented (CI green: compile+tests+release build) |
| Unique IDs for jobs/items | `crates/snaptube-core/src/ids.rs` (`new_id`, `new_job_id`; uuid v4 replacing `java.util.UUID`) | implemented (CI green: compile+tests+release build) |
| Rate-limit backoff / retry policy for network calls | `crates/snaptube-engine/src/ratelimit.rs` (`Backoff`, `should_retry`) | implemented (CI green: compile+tests+release build) |
| Thumbnail disk cache (sha256-named files) | `crates/snaptube-engine/src/thumbnail.rs` (`fetch_thumbnail`, `thumbnail_filename`); frontend loading/placeholder in `app/ui/js/remote_image.js` | implemented (CI green: compile+tests+release build) |
| App version / info | `app/src-tauri/tauri.conf.json` version, surfaced in the bridge health payload (`BridgeHealth` in `crates/snaptube-engine/src/bridge_model.rs`) | implemented (CI green: compile+tests+release build) |
| Unit tests (Kotlin: 12 `@Test` cases in `SnaptubeDesktopTests.kt`) | Inline `#[cfg(test)]` tests in pure-logic modules across `crates/snaptube-core`, plus integration tests under each crate's `tests/` (`crates/snaptube-core/tests/`, `crates/snaptube-db/tests/`, `crates/snaptube-engine/tests/`) | implemented (CI green: compile+tests+release build) |
| Linux `.deb` / distributable packaging (was `./gradlew packageDeb createDistributable`) | Tauri bundler targets in `app/src-tauri/tauri.conf.json`; CI `bundle` job in `.github/workflows/rust-tauri.yml` builds `.deb` + `.rpm` + `.AppImage` and uploads them as the `snaptube-linux-installers` artifact (Wave 2) | implemented (CI green: compile+tests+release build) |

## 14. Known gaps & unverified areas (honest list)

- **CI state (Wave 2, 2026-12-02).** Every row above is
  `implemented (CI green: compile+tests+release build)`, now with fmt and
  clippy as hard gates and the installer bundle job green alongside
  (latest fully-green run at the time of writing: **46774776691**,
  884 tests passed / 0 failed).
- **Runtime behaviour is unverified everywhere**, including after CI goes
  green: live yt-dlp extraction/downloads against real sites, ffmpeg
  merge/MP3 conversion, HTML5 playback inside the webview (including
  fullscreen, audio-only mode, and the mini-player), clipboard monitoring,
  and deep-link delivery all need a real desktop run to be called verified.
- **Extension end-to-end is unverified:** the extension code is unchanged and
  the bridge implements its documented paths/DTOs, but no browser has yet
  talked to the Rust bridge in a recorded test.
- **Installer artefacts are built but not yet installed:** the CI bundle
  job produces `.deb`, `.rpm` and `.AppImage` on every push (Wave 2), but
  none has been installed and run on a desktop yet; Windows/macOS bundles
  (nsis/dmg) are configured in `tauri.conf.json` but have no CI job.
- **GStreamer parity is by substitution, not equivalence:** codec support now
  depends on the user's system webview instead of a bundled GStreamer
  runtime; formats that played in the Kotlin app may not play on a minimal
  system. This is a deliberate, documented substitution (see
  `docs/LIBRARIES.md`), not a silent drop — but playback coverage is
  unverified.
- **Database compatibility:** the Rust app creates its own rusqlite schema
  (`SCHEMA_VERSION = 1` in `crates/snaptube-db/src/schema.rs`); migration of
  an existing Kotlin-app `snaptube.db` is not implemented and is not claimed
  here.
