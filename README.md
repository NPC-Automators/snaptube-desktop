# Snaptube Desktop — Rust + Tauri rewrite (branch `rust-tauri`)

This branch contains the **Rust + Tauri 2 rewrite** of Snaptube Desktop.
The original Kotlin + Compose Multiplatform app lives on the **`main`**
branch, unchanged — nothing from it is built or shipped from here.

## Layout

- `rust/` — the whole rewrite:
  - `crates/snaptube-core` — pure logic (catalog, detection, presets,
    ID3, playlists); `#![forbid(unsafe_code)]`
  - `crates/snaptube-db` — SQLite library (rusqlite, WAL, argon2 vault PIN)
  - `crates/snaptube-engine` — tokio + axum: yt-dlp/ffmpeg downloads and
    the `127.0.0.1:17420` bridge for the browser extension
  - `app/` — Tauri 2 app with a vanilla HTML/CSS/JS frontend (no npm deps);
    HTML5 player replaces GStreamer
  - `PARITY.md` — feature-by-feature Kotlin → Rust parity matrix
  - `docs/LIBRARIES.md` — library-for-library mapping of every Kotlin
    dependency to its Rust counterpart
  - `PERF.md`, `CONTRACT.md` — performance strategy and the binding
    architecture contract
- `extension/` — the JavaScript browser extension, **unchanged**: it talks
  to the Rust bridge over the same `/api/*` routes it used with Kotlin.

## CI

`.github/workflows/rust-tauri.yml` runs on every push to this branch:
workspace tests (884), release build, `cargo fmt --check` and
`cargo clippy -- -D warnings` as hard gates, a frontend JS syntax check,
and a bundle job that builds the Linux installers (`.deb`, `.rpm`,
`.AppImage`) and uploads them as the `snaptube-linux-installers` artifact.
