# Snaptube Desktop (Rust + Tauri) — Performance & Memory Safety

> **Status of every number in this document:** all binary-size, memory, and
> throughput figures below are **targets / design budgets, not measurements**.
> No local builds are run for this project (standing rule: GitHub Actions CI
> only), and no benchmark has been executed against the Rust rewrite yet.
> A figure becomes a measurement only when it is produced by a CI job or a
> documented run on target hardware and recorded here with its date, commit,
> platform, and method. Until then, treat every number as an expectation the
> design is built to meet — not as evidence that it does.

This document covers the performance and memory-safety requirements from
`rust/CONTRACT.md` ("Performance / memory-safety requirements (all crates)")
and explains *why* each choice was made, so future changes can be judged
against the intent, not just the letter.

---

## 1. Memory safety: zero `unsafe`

- Every crate root carries `#![forbid(unsafe_code)]`:
  - `crates/snaptube-core/src/lib.rs`
  - `crates/snaptube-db/src/lib.rs`
  - `crates/snaptube-engine/src/lib.rs`
  - `app/src-tauri/src/lib.rs` and `app/src-tauri/src/main.rs`
- `forbid` (not `deny`) means the ban cannot be locally overridden with
  `#[allow(unsafe_code)]` inside the crate. Any future dependency-free code
  that "needs" unsafe is a design problem to solve differently, not an
  exception to grant.
- Consequence: all memory-safety properties — no use-after-free, no data
  races in safe code, no buffer overflows in our code — are enforced by the
  compiler (ownership, borrowing, lifetimes, `Send`/`Sync`) rather than by
  review discipline.
- The unsafe surface that remains is inside audited third-party crates
  (e.g. `rusqlite`/SQLite, `tokio`, Tauri/WebView bindings). That is the
  normal Rust trust boundary: our code contributes **zero** additional
  unsafe blocks.
- Related safety choices in the contract:
  - External tools (yt-dlp, ffmpeg) are spawned as **argv arrays** via
    `tokio::process::Command` / `std::process::Command` — never through a
    shell — so user-supplied URLs and titles cannot become shell injection.
  - The bridge server binds **127.0.0.1 only** (default port 17420).
  - The vault PIN is never stored in plain text (argon2 hash in
    `snaptube-db`).

## 2. Release profile & binary-size strategy

The workspace release profile is defined once, in the parent
`rust/Cargo.toml`, and applies to every crate:

```toml
[profile.release]
opt-level = 3
lto = "fat"
codegen-units = 1
strip = true
```

| Setting | Effect | Cost accepted |
| --- | --- | --- |
| `opt-level = 3` | Maximum LLVM optimisation: inlining, vectorisation, dead-code elimination. | Longer compile times (CI-only, so acceptable). |
| `lto = "fat"` | Whole-program link-time optimisation across all crates: cross-crate inlining and removal of unreachable code — the single biggest binary-size and speed lever for a multi-crate workspace. | Slower, more memory-hungry link step in CI. |
| `codegen-units = 1` | One codegen unit per crate: LLVM sees each crate whole, optimises and deduplicates better, smaller and slightly faster output. | No parallel codegen; longer CI builds. |
| `strip = true` | Symbol table and debug info removed from the shipped binary: smaller file, less information leaked. | Crash reports carry addresses, not names; debug builds are used for diagnosis instead. |

Supporting size choices:

- **One unified binary model in Tauri**: the app is a single executable plus
  the static frontend assets (`app/ui/`, served from `frontendDist`). There
  is no bundled Node runtime, no Electron/Chromium copy — the platform
  WebView (WebKitGTK / WebView2 / WKWebView) is supplied by the OS.
- **SQLite is bundled via rusqlite** (`bundled` feature) so there is no
  system-libsqlite version dependency; the cost is a fixed amount of C code
  compiled in, the benefit is identical behaviour on every machine.
- **No extra dependencies beyond each crate's parent-written `Cargo.toml`.**
  Every crate added is permanent binary weight; the contract deliberately
  routes around several (e.g. `which`-style PATH scanning is hand-written in
  `toolchain.rs`, backoff jitter is a small xorshift in `ratelimit.rs`, the
  thumbnail cache filename is a sha256 from the already-present `sha2`).
- **Frontend assets are plain text** (HTML/CSS/JS, no bundler output): they
  compress well in the Tauri asset embedding and there is no source-map or
  framework runtime weight (see §3).

### Targets — NOT measurements

| Metric | Target | Notes |
| --- | --- | --- |
| Release binary (Linux x86_64, stripped, fat LTO) | ≤ 15 MB | Excludes OS WebView and external tools (yt-dlp/ffmpeg are located, not bundled). |
| Bundled frontend assets (`app/ui/`) | ≤ 1 MB uncompressed | Plain HTML/CSS/JS, system fonts, inline SVG icons — no webfonts, no framework. |
| Idle RSS (app open, no downloads) | ≤ 120 MB total incl. WebView | Dominated by the OS WebView process, not by Rust code; the Rust side alone is expected to be a small fraction of this. |
| RSS per active download | ≤ 10 MB incremental (Rust side) | Excludes the child yt-dlp/ffmpeg processes' own memory, which the app does not control. |
| Cold start to interactive window | ≤ 1.5 s on a mid-range laptop SSD | Target only; WebView initialisation dominates. |
| Bridge `/health` latency (localhost) | ≤ 5 ms p95 | In-process axum router on loopback; no disk I/O on this path. |

These targets exist so regressions have something to be judged against in
CI. They must not be quoted externally as achieved performance until a CI
benchmark job or a documented manual run replaces them with measurements.

## 3. Why vanilla JS for the frontend

The frontend (`app/ui/`) is hand-written HTML, CSS, and vanilla ES modules.
No framework, no build step, no CDN. Rationale:

- **No framework runtime to ship or execute.** A component framework would
  add its runtime (tens to hundreds of KB minified+gzipped) plus a virtual
  DOM / reactivity layer competing with a UI that is, at heart, lists,
  forms, a format sheet, and a media player. The Rust side already owns the
  state that matters (download queue, library, settings — in SQLite via
  Tauri commands); the frontend is a view over it, not a second app.
- **No build step** means `frontendDist = "../ui"` serves exactly the files
  in the repo: no bundler, no transpiler, no node_modules in CI, nothing
  that can silently drift between source and shipped asset. What reviewers
  read is what runs.
- **No CDN** means no network dependency at startup, no third-party
  availability or supply-chain risk, and the app works fully offline —
  which a downloader must.
- **Startup cost** is the platform WebView parsing a handful of small ES
  modules; there is no hydration pass and no framework boot sequence.
- **Discipline that replaces the framework:** all JS modules talk to Tauri
  **only** through the wrappers in `js/api.js` (`invoke` calls matching the
  contract's command names). No module calls `window.__TAURI__` directly,
  so the Rust/JS boundary has one auditable choke point.
- **System font stack** — no downloaded fonts, no layout shift waiting on
  webfonts, and native look on each platform.
- Icons are inline SVG (`js/icons.js`, the Material Icons replacement) and
  images use `js/remote_image.js` (the Coil replacement) with cache-aware
  loading, rather than an icon font or an image library runtime.

The accepted trade-off: more hand-written DOM code for complex widgets
(player, format sheet) and no component ecosystem. For a three-tab desktop
app (Download | Play | Settings) that trade favours shipping less.

## 4. SQLite in WAL mode

`snaptube-db` holds a single `rusqlite::Connection` and `open_db`
(`conn.rs`) sets, on every open:

```sql
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;
PRAGMA synchronous = NORMAL;
```

- **WAL (write-ahead logging)** is the load-bearing choice: readers do not
  block the writer and the writer does not block readers. The download
  manager persists *every* state change (progress, pause, completion) while
  the UI concurrently reads the queue and library — under the default
  rollback journal those reads and writes would serialise on one lock.
- `synchronous = NORMAL` is the WAL-recommended setting: commits are atomic
  and consistent, and durability survives application crashes; only an OS
  crash / power loss can lose the very last transactions. That is the right
  trade for a download queue and library, and it avoids an fsync per commit
  on the progress-write path.
- `foreign_keys = ON` because SQLite defaults it off per connection; the
  schema's relationships (e.g. playlist items → playlists) must actually be
  enforced.
- **Prepared statements** are used for repeated queries (contract
  requirement): statement parsing cost is paid once, and parameters are
  bound, never string-interpolated — a performance and an injection-safety
  property at the same time.
- **Single connection, deliberately.** SQLite serialises writers anyway; a
  pool would add contention, not throughput, at this scale. In the Tauri
  app the connection lives in `AppState` behind a `Mutex`, and blocking
  calls are kept off the UI thread per the contract (commands are `async`,
  errors mapped to `String` at the boundary).
- In-memory databases (`open_in_memory`) back the unit tests, so db tests
  pay no disk or WAL cost.

## 5. Semaphore-bounded downloads

Unbounded concurrency is the fastest way to make a downloader slow:
saturated bandwidth shared N ways, N yt-dlp + ffmpeg process pairs, and
disk contention — with every download crawling and none finishing early.

- `DownloadManager` (`snaptube-engine/manager.rs`) owns an
  `Arc<tokio::sync::Semaphore>` sized from `AppSettings::concurrent_limit`
  (default **3**, clamped to **1..=5**). A download task must acquire a
  permit before spawning yt-dlp; finishing (or failing/cancelling) releases
  it and the next queued job starts.
- Why a semaphore and not a fixed worker pool: the queue itself is dynamic
  (enqueue / pause / resume / retry at any time), jobs are persisted in
  SQLite and survive restarts, and the semaphore expresses exactly the one
  invariant that matters — *at most K child download processes exist* —
  without dedicating idle tasks when the queue is short.
- `Arc` + tokio sync primitives throughout the manager: shared state is
  shared by reference, events fan out on a `tokio::sync::broadcast` channel
  (`EngineEvent`), and **there are no busy loops** — waiting is done by
  awaiting permits, channels, and child-process output, so idle CPU is ~0.
- Progress is event-driven: yt-dlp stdout lines are parsed as they arrive
  and forwarded as `JobUpdated` events (Tauri event `"download-event"`),
  not polled.
- The concurrency limit is a user setting (Settings tab), because the right
  value depends on the user's connection and machine — the clamp keeps a
  bad value from becoming a fork bomb.

## 6. Allocation & hot-path notes

Contract requirement: *"No clone-heavy hot paths in parse code; progress
parsing allocation-light."* Concretely:

- **Progress parsing (`ytdlp_parse.rs`)** runs once per progress line per
  active download — the hottest text path in the engine. It works on the
  line as `&str` (slicing, `trim`, split on known delimiters) and only
  allocates the small `ProgressUpdate` result; it does not clone the line,
  build intermediate `Vec<String>`s, or re-parse with a general-purpose
  parser per line.
- **Argument builders (`ytdlp_args.rs`, `ffmpeg.rs`) are pure** functions
  returning `Vec<String>` built once per process spawn — never per progress
  line — so their allocation cost is amortised over a whole download.
- **Extract/search JSON parsing** (`parse_extract_json`,
  `parse_search_json_lines`) deserialises yt-dlp's `-J` output with serde
  directly into the core types; there is no intermediate DOM walk plus a
  second mapping pass. These run once per user action, not in a loop, so
  clarity wins over micro-optimisation there — but they still avoid
  cloning format lists (sorting in `quality.rs` sorts in place:
  `sort_formats(&mut Vec<MediaFormat>)`).
- **Core is pure logic with borrowing signatures** (e.g.
  `best_audio(&[MediaFormat]) -> Option<&MediaFormat>`) so callers are not
  forced into clones to read results.
- **Thumbnails** are cached on disk under a content-stable name
  (sha256 hex of the URL, `thumbnail.rs`) and skipped if the file exists —
  the cheapest allocation is the request never made. The frontend's
  `remote_image.js` mirrors this on the UI side.
- **Filename handling** (`filename.rs`) caps sanitised names at 180 chars,
  bounding path-related allocations and staying under filesystem limits.
- **Backoff** (`ratelimit.rs`) is allocation-free arithmetic (500 ms ×
  2^attempt, capped at 30 s, xorshift jitter) — retries never spin and
  never hammer a remote host.
- **Database writes** on the progress path are state changes, not log
  appends: one row updated in place per job, via prepared statements
  (§4), so queue persistence cost is O(1) per event, not O(queue).

## 7. What the Kotlin original cost, and what changes

For context only (not a measurement of either version): the Compose
Multiplatform original carried a JVM runtime, Compose/Material3, Ktor,
Coil, and a GStreamer-based media player, with packaging via Compose
Desktop native distributions. The rewrite replaces that stack
library-for-library (see `docs/LIBRARIES.md`): coroutines → tokio,
Ktor client → reqwest/axum, Coil → `remote_image.js` + the engine
thumbnail cache, GStreamer/ComposeMediaPlayer → the OS WebView's HTML5
player, sqlite-jdbc → rusqlite, Compose UI → vanilla JS over the OS
WebView. The expected wins — no JVM to start or GC, no bundled browser or
media framework, one native binary — are exactly the targets in §2. They
remain expectations until measured.

## 8. How these numbers become measurements

When CI benchmarking is added, record results in a table here with:
date, commit SHA, runner/OS, build profile, the exact command or scenario,
and the raw value — and keep the original target beside the measured value
rather than silently replacing it. Suggested first measurements, in order:

1. Stripped release binary size per platform (from the release workflow's
   own artifacts — free to collect).
2. Idle RSS after 60 s, app open on the Download tab.
3. Cold-start time to first interactive window.
4. Throughput/CPU with 1 vs 3 concurrent downloads of the same file on a
   fixed connection, verifying the semaphore bound holds.
5. Bridge `/health` and `/queue` latency under an active queue.

Until a row exists in that future table, the correct citation for any
figure in this document is: **"target, unverified."**
