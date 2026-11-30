# Snaptube Desktop (Kotlin + Compose Multiplatform)

A desktop media discovery, extraction, download manager, and player built in **Kotlin** (`2.4.10`) and **JetBrains Compose Multiplatform Desktop** (`1.11.1`), modeled on `com.snaptube.premium` (`v7.69.0.76950110`).

## Features

- **Download Tab (`Search` | `YouTube` | `Music` | `More` | `Sub`)**:
  - **Search**: Snaptube dark/light theme hero screen, live YouTube search suggestions, recent search history, and instant URL detection (YouTube, Instagram, Facebook, Twitter/X, TikTok, Vimeo, SoundCloud, etc.).
  - **YouTube**: Multi-column live feed by category (`Trending`, `Music`, `Gaming`, `News`, `Tech`, `Bangla`) with quick playback and download.
  - **Music**: Curated audio carousels (`Trending Music`, `Bollywood & Indian Hits`, `Bangla Favorites`, `Chill & Lo-Fi Beats`).
  - **More**: Platform downloader hub (`YouTube`, `Instagram`, `Facebook`, `Twitter/X`, `TikTok`, `Vimeo`, `Dailymotion`, `SoundCloud`, `Twitch`, `Reddit`, `Bilibili`, etc.) with ad/tracker URL filter and bookmarking.
  - **Sub**: Channel & playlist subscriptions with batch downloads.
- **Choose Format Sheet**:
  - Quick presets (`Fast` M4A/Opus, `Classic MP3` with ID3 metadata & cover art, `Fast 360p`, `High quality 720p`) plus expandable **More formats (All)** up to 1080p/4K, subtitle/caption selection, and filename customization.
- **Play Tab & Built-in Media Player**:
  - SQLite-backed library (`~/.local/share/snaptube-desktop/snaptube.db`) with live download queue progress, pause/resume/retry, filter, search, rename, and vinyl disc audio cards.
  - GStreamer-powered embedded video & audio player (`composemediaplayer`) with speed control (`0.5x`–`2.0x`), subtitles, fullscreen, **Audio-only** mode, and a **Floating Mini-Player Bar**.
- **Settings, Vault, Trash & Cleaner**:
  - Theme (`Dark`, `Light`, `System`), download directory picker, concurrent download limit, MP3 bitrate (`128`/`192`/`320` kbps), clipboard link monitor, `cookies.txt` support, PIN-protected **Vault**, **Recover deleted files** Trash, **Junk & Cache Clean**, **Large files clean**, and **Browser Extension** bridge/installer (`127.0.0.1:17420`, Native Messaging, and `snaptube://` deep-link handler).
- **Cross-Browser Share Extension (`extension/`)**:
  - Works on **Brave, Google Chrome, Chromium, Edge, Vivaldi** (`extension/chromium`) and **Mozilla Firefox / LibreWolf** (`extension/firefox`).
  - Supports **Share to Snaptube** (opens Desktop Format Sheet), in-popup format extraction, one-click `Classic MP3` / `720p` / `1080p` downloads, passive media stream sniffing, live Queue monitoring, floating Share button, context menus, and `Alt+Shift+S`. See [extension/README.md](extension/README.md).

## Requirements

- **JDK 21+**
- **FFmpeg** (for merging HD video+audio streams and converting Classic MP3)
- **yt-dlp** (detected on `PATH`, `~/.local/bin/yt-dlp`, or automatically via `uv tool run yt-dlp`)
- **GStreamer 1.0** runtime libraries (for embedded playback on Linux)

## Run, Install & Test (Linux)

### 1. Install the Linux `.deb` package
```bash
sudo apt install ./dist/snaptube-desktop_1.0.0_amd64.deb
```
Then launch **SnaptubeDesktop** from your application menu or run `/opt/snaptube-desktop/bin/SnaptubeDesktop`.

### 2. Run the standalone Linux binary directly (no install required)
```bash
./build/compose/binaries/main/app/SnaptubeDesktop/bin/SnaptubeDesktop
```

### 3. Build from source & run unit tests
```bash
# Run unit tests
./gradlew test

# Rebuild .deb installer and standalone Linux app bundle
./gradlew packageDeb createDistributable

# Launch directly via Gradle
./gradlew run
```
