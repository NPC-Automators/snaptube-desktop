# Building Snaptube Desktop — Rust + Tauri 2

How to build, run, test, and package the Rust rewrite. The rewrite lives in
`rust/` on the `rust-tauri` branch; the original Kotlin/Compose app at the
repository root and the browser extension in `extension/` are untouched and
are **not** needed to build this version — there is no JDK, Gradle, Node, or
npm step in the Rust build.

| Item | Value |
|---|---|
| Workspace root | `rust/` (`rust/Cargo.toml`) |
| Members | `crates/snaptube-core`, `crates/snaptube-db`, `crates/snaptube-engine`, `app/src-tauri` |
| App package | `snaptube-app` (`rust/app/src-tauri/Cargo.toml`) |
| App identifier / product | `com.snaptube.desktop` / `Snaptube Desktop`, version `1.0.0` (in `rust/app/src-tauri/tauri.conf.json`) |
| Language / edition | Rust, edition 2021, `#![forbid(unsafe_code)]` in every crate root |
| Frontend | Vanilla HTML/CSS/JS in `rust/app/ui/` — no framework, no build step; Tauri serves it directly (`frontendDist = "../ui"`) |
| Release profile | Workspace-wide in `rust/Cargo.toml`: `opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `strip = true` |
| CI workflow | `.github/workflows/rust-tauri.yml` (see [CI](#ci) below) |

For the binding API/type/command contract see `rust/CONTRACT.md`; for the
Kotlin-library-to-Rust mapping see `rust/docs/LIBRARIES.md`.

---

## 1. Prerequisites

### 1.1 Rust toolchain

Install [rustup](https://rustup.rs/) and use the current **stable** toolchain:

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
rustup default stable
rustc --version
cargo --version
```

Add the Tauri CLI (v2, matching the `tauri` / `tauri-build` 2.x dependencies
in `app/src-tauri/Cargo.toml`). The Cargo-installed CLI is the canonical one
for this repo — do not substitute an npm `@tauri-apps/cli` install:

```sh
cargo install tauri-cli --version "^2"
cargo tauri --version
```

> The frontend has no build step, so Node/npm are **not** prerequisites.
> Node is only used by CI to syntax-check / package the (unchanged) browser
> extension, never to build the desktop app.

### 1.2 Linux system dependencies (Tauri 2 / WebKitGTK)

Tauri renders the UI in the system webview, so the WebKitGTK development
packages must be present before any `cargo tauri` or `cargo build -p
snaptube-app` command will link. On Debian / Ubuntu:

```sh
sudo apt update
sudo apt install -y \
  build-essential \
  pkg-config \
  curl wget file \
  libwebkit2gtk-4.1-dev \
  libsoup-3.0-dev \
  libjavascriptcoregtk-4.1-dev \
  libssl-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev \
  libxdo-dev
```

Notes:

- `libwebkit2gtk-4.1-dev` pulls in the GTK 3 stack Tauri 2 needs; the
  `-4.1` (Soup 3) variant is required — the older `libwebkit2gtk-4.0-dev`
  set is not sufficient.
- Playback uses the webview's media stack (WebKitGTK / GStreamer under the
  hood on Linux). This replaces the GStreamer runtime the Kotlin app
  bundled via ComposeMediaPlayer — nothing extra to install for normal
  playback beyond the distro's GStreamer plugins.
- Extra packaging tools, only if you build those bundle formats locally:
  `rpm` (for `.rpm`), `fakeroot` — e.g. `sudo apt install -y rpm fakeroot`.

On Fedora / RHEL and Arch the package names differ; follow the current
[Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your
distro, installing the equivalents of WebKitGTK 4.1, Soup 3,
JavaScriptCoreGTK 4.1, OpenSSL, Ayatana AppIndicator, librsvg, and libxdo.

### 1.3 macOS and Windows (brief)

- **macOS:** Xcode Command Line Tools (`xcode-select --install`) plus
  rustup as above. Produces the `.dmg` bundle target.
- **Windows:** Microsoft C++ Build Tools, WebView2 (preinstalled on
  Windows 10/11 current builds), plus rustup with the MSVC toolchain.
  Produces the NSIS `.exe` installer target.

Bundle targets are declared once in `tauri.conf.json` as `"targets": "all"`,
so each OS builds the formats it supports: deb / AppImage / rpm on Linux,
NSIS on Windows, dmg on macOS.

### 1.4 Runtime tools: yt-dlp and ffmpeg (required at run time)

`yt-dlp` and `ffmpeg` are **not linked libraries and are not bundled**.
Snaptube spawns them as external processes (argv arrays only, never through
a shell) for extraction, download, MP3 conversion, merging, and probing —
exactly as the Kotlin app did. The app starts without them, but search /
extract / download will fail until they are found; check
**Settings → Tool status** in the app (the `get_tool_status` command,
backed by `snaptube-engine`'s `toolchain.rs`).

How they are located (`toolchain.rs`, port of Kotlin `ToolchainLocator.kt`),
first executable match wins:

1. A manual scan of every directory on `PATH` for `yt-dlp` / `ffmpeg`.
2. Well-known locations, including:
   - yt-dlp: `~/.local/bin/yt-dlp`, `~/.local/share/uv/tools/yt-dlp/bin/yt-dlp`,
     `/opt/homebrew/bin/yt-dlp`, `/usr/local/bin/yt-dlp`, `/usr/bin/yt-dlp`
     (on Windows also `scoop/shims` and the WinGet links folder).
   - ffmpeg: `/opt/homebrew/bin/ffmpeg`, `/usr/local/bin/ffmpeg`,
     `/usr/bin/ffmpeg` (on Windows also `scoop/shims`, WinGet links, and
     `C:\ffmpeg\bin\ffmpeg.exe`).
3. **yt-dlp fallback only:** if no direct `yt-dlp` is found but `uv` is on
   `PATH` or in `~/.local/bin` / `~/.cargo/bin`, yt-dlp is run as
   `uv tool run yt-dlp …`.

Install them any way that lands on one of those locations, for example:

```sh
# ffmpeg — distro package
sudo apt install -y ffmpeg          # Debian/Ubuntu
# brew install ffmpeg               # macOS

# yt-dlp — option A: standalone binary into ~/.local/bin (what CI does)
mkdir -p "$HOME/.local/bin"
curl -fsSL https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp \
  -o "$HOME/.local/bin/yt-dlp"
chmod +x "$HOME/.local/bin/yt-dlp"

# yt-dlp — option B: via uv (also enables the `uv tool run yt-dlp` fallback)
uv tool install yt-dlp
# or: python3 -m pip install -U yt-dlp
```

Verify before launching the app:

```sh
yt-dlp --version
ffmpeg -version | head -n 1
```

Keep yt-dlp up to date (`yt-dlp -U` or re-install) — extractor breakage
against live sites is almost always a stale yt-dlp, not an app bug.

### 1.5 Python 3 (native-messaging host only)

The browser extension's native host,
`rust/app/src-tauri/resources/snaptube-native-host.py`, is the original
Python script (standard library only) copied unchanged and bundled as a
Tauri resource. It needs a system `python3` at run time when the extension
bridge is installed — it is not used by the desktop build itself.

---

## 2. Develop

All commands below run from the workspace root unless stated otherwise:

```sh
cd rust
```

### 2.1 Run the app in development mode

```sh
cd app/src-tauri
cargo tauri dev
```

`cargo tauri dev` builds the debug binary, starts the app, and watches the
Rust sources. Because the frontend is plain files under `rust/app/ui/`
with no bundler, frontend edits are picked up by reloading the webview /
restarting the app — there is nothing to compile.

In dev mode the app also starts the extension bridge server on
`127.0.0.1:17420` (loopback only), the same port and routes
(`/health`, `/share`, `/extract`, `/download`, `/queue`, …) the existing
extension already calls.

### 2.2 Build / check the library crates without the GUI

Useful for fast iteration on pure logic and persistence; no WebKitGTK
packages are needed for the non-GUI crates except where noted by Cargo:

```sh
cargo build -p snaptube-core -p snaptube-db -p snaptube-engine
cargo build -p snaptube-app        # full app binary crate; needs §1.2 deps
cargo check --workspace            # type-check everything
```

### 2.3 Tests

Unit tests live inline in each module (`#[cfg(test)]`, per the contract)
plus integration tests under each crate's `tests/` directory:

```sh
cargo test --workspace
cargo test -p snaptube-core        # one crate, e.g. the pure-logic crate
```

Project rule carried over from the Kotlin rewrite programme: contributors
in the automated rewrite do not rely on local test runs as the verdict —
**GitHub Actions CI is the source of truth** (see [CI](#ci)). Run tests
locally by all means, but a change is only "verified" when the CI workflow
is green.

---

## 3. Build a release

```sh
cd rust/app/src-tauri
cargo tauri build
```

This compiles the workspace in release mode with the fat-LTO / stripped
profile from `rust/Cargo.toml`, embeds `rust/app/ui/` as the frontend, the
icon (`icons/icon.png`), and the native-host resource, then runs the Tauri
bundler for every target the host OS supports.

Useful variants:

```sh
cargo tauri build --bundles deb            # Linux: only the .deb
cargo tauri build --bundles deb,appimage   # Linux: .deb + AppImage
cargo tauri build --no-bundle              # release binary only, no installers
cargo build --release -p snaptube-app      # same binary, via plain Cargo
```

### 3.1 Output locations

Cargo's target directory is `rust/target/` (workspace root), so from the
repository root:

| Artifact | Path |
|---|---|
| Release binary | `rust/target/release/snaptube-app` (`snaptube-app.exe` on Windows) |
| **Debian package** | `rust/target/release/bundle/deb/Snaptube Desktop_1.0.0_amd64.deb` |
| AppImage | `rust/target/release/bundle/appimage/Snaptube Desktop_1.0.0_amd64.AppImage` |
| RPM package | `rust/target/release/bundle/rpm/Snaptube Desktop-1.0.0-1.x86_64.rpm` |
| Windows installer | `rust/target/release/bundle/nsis/Snaptube Desktop_1.0.0_x64-setup.exe` |
| macOS disk image | `rust/target/release/bundle/dmg/Snaptube Desktop_1.0.0_<arch>.dmg` |

Exact file names follow the product name, `version` (`1.0.0`), and target
architecture from `tauri.conf.json`; list the bundle directory rather than
guessing if you script against them:

```sh
ls -lh rust/target/release/bundle/deb/
```

### 3.2 Install and smoke-test the .deb

```sh
sudo apt install ./rust/target/release/bundle/deb/"Snaptube Desktop_1.0.0_amd64.deb"
snaptube-app            # or launch "Snaptube Desktop" from the app menu
```

Smoke checklist for any packaged build:

1. App opens on the Download tab; theme defaults to dark
   (`#0f0f0f` background, `#ff5722` accent).
2. Settings → Tool status reports yt-dlp and ffmpeg as found (see §1.4).
3. `curl http://127.0.0.1:17420/health` answers with the bridge health
   payload (`ok`, `app`, `version`) while the app is running.
4. A search returns results and a short download completes into the
   configured download directory and appears in the Play tab library.

Uninstall with `sudo apt remove snaptube-desktop` (package name from the
deb metadata; user data under the Tauri app-data dir for
`com.snaptube.desktop` is left in place).

---

## 4. CI

The Rust rewrite has its own workflow, **`.github/workflows/rust-tauri.yml`**,
separate from the legacy `.github/workflows/ci-release.yml`, which still
builds the Kotlin app on `main` and is not part of this pipeline.

The Rust workflow:

- **Triggers** on pushes and pull requests touching the rewrite (branch
  `rust-tauri` / PRs against it), so every consolidated push gets a verdict.
- **Runs on Linux** (`ubuntu-latest`) and performs, in order:
  1. Checkout.
  2. Install the Tauri Linux system dependencies from §1.2.
  3. Install the stable Rust toolchain via rustup (with Cargo caching).
  4. Install the runtime test tools — `ffmpeg` from apt and the standalone
     `yt-dlp` binary into `~/.local/bin`, mirroring §1.4.
  5. `cargo test --workspace` from `rust/` (unit + integration tests).
  6. `cargo tauri build --bundles deb` from `rust/app/src-tauri`.
  7. Upload the resulting `.deb` (and the release binary) from
     `rust/target/release/bundle/deb/` as a workflow artifact.
- **Verdicts are reported per run** — a red workflow is a failed change,
  regardless of local results; do not merge or tag off a red run.

Packaging parity note: the Kotlin app shipped Deb/Rpm/Msi/Exe/Dmg/Pkg via
Compose Desktop `nativeDistributions`. The Tauri bundler covers the same
formats (`"targets": "all"` in `tauri.conf.json`); CI currently gates on
the Linux `.deb`, and the other bundle formats are produced by
`cargo tauri build` on their native OSes (see §1.3 / §3.1).

---

## 5. Troubleshooting

| Symptom | Likely cause / fix |
|---|---|
| `cargo tauri build` fails on `webkit2gtk` / `soup` / pkg-config errors | §1.2 packages missing or the 4.0 (Soup 2) dev set installed instead of 4.1 — install `libwebkit2gtk-4.1-dev libsoup-3.0-dev libjavascriptcoregtk-4.1-dev`. |
| `cargo tauri` — command not found | Tauri CLI not installed: `cargo install tauri-cli --version "^2"` (§1.1), and make sure `~/.cargo/bin` is on `PATH`. |
| App runs but Settings shows yt-dlp / ffmpeg "not found" | Tool not on `PATH` and not in a §1.4 location. Install it, or install `uv` so the `uv tool run yt-dlp` fallback applies (yt-dlp only), then restart the app. |
| Search/extract fails on a site that worked yesterday | Stale yt-dlp — update it first (§1.4) before debugging the app. |
| Extension cannot reach the app | App must be running (bridge binds `127.0.0.1:17420` only); check `curl http://127.0.0.1:17420/health`, then re-install the native host from Settings → Extension if the manifest is missing. |
| Bundle step fails for rpm/AppImage only | Missing host packaging tools — install `rpm` / `fakeroot` (§1.2), or build `--bundles deb` only. |
| Stale frontend after editing `app/ui/` | No build step exists to invalidate — fully restart `cargo tauri dev`; a webview reload alone may serve the cached page. |

---

## 6. Repository map (build-relevant)

```
rust/
├── Cargo.toml                  # workspace + release profile
├── CONTRACT.md                 # binding API contract
├── crates/
│   ├── snaptube-core/          # pure logic, no I/O (unit-tested inline)
│   ├── snaptube-db/            # rusqlite (bundled SQLite, WAL mode)
│   └── snaptube-engine/        # yt-dlp/ffmpeg processes, download manager, axum bridge
├── app/
│   ├── ui/                     # vanilla HTML/CSS/JS frontend (frontendDist, no build step)
│   └── src-tauri/
│       ├── Cargo.toml          # package: snaptube-app
│       ├── build.rs            # tauri_build::build()
│       ├── tauri.conf.json     # identifier, windows, bundle targets, deep-link scheme
│       ├── icons/icon.png
│       ├── capabilities/       # Tauri 2 capability permissions
│       └── resources/
│           └── snaptube-native-host.py   # bundled unchanged (Python 3, stdlib only)
└── docs/
    ├── BUILD.md                # this file
    └── LIBRARIES.md            # Kotlin → Rust library mapping
```
