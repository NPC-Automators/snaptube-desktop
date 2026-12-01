# Snaptube Desktop — Security

Security design of the Rust + Tauri rewrite. This document describes the
security-relevant behaviour of the code in `rust/` (crates `snaptube-core`,
`snaptube-db`, `snaptube-engine`, and the Tauri app in `app/src-tauri`). Where
the rewrite intentionally strengthens the original Kotlin app, that is called
out explicitly.

## Principles

- **Local-first.** All user data (downloads, library, history, settings,
  vault records) lives on the user's machine in a single SQLite database and
  the user's own download folders. There is no Snaptube account and no
  Snaptube server.
- **No telemetry.** See [No telemetry](#no-telemetry) below.
- **Memory safety.** Every crate root carries `#![forbid(unsafe_code)]`;
  there is no `unsafe` anywhere in the rewrite.
- **Least surface.** The only listening socket is the loopback bridge
  (below). The only child processes are `yt-dlp` and `ffmpeg`, and they are
  only ever spawned with argument arrays (below).

## Localhost-only bridge server

The browser extension talks to the app through the bridge server
(`snaptube-engine` · `bridge.rs`, ported from `BrowserBridgeServer.kt`).

- **Loopback bind only.** `serve_bridge` binds `127.0.0.1` exclusively —
  never `0.0.0.0` or a LAN interface. The bridge is unreachable from other
  machines on the network. Default port is `17420` (same as the Kotlin app,
  so the existing extension keeps working unchanged).
- **Origin allowlist.** Requests are accepted only from browser-extension
  origins (`chrome-extension://`, `moz-extension://`, `extension://`,
  `safari-web-extension://`) or requests with no `Origin` header (e.g. local
  tooling). Web pages cannot call the bridge: a page's `Origin` is rejected
  with `403`. CORS headers echo back only an allowed origin.
- **Narrow API.** The bridge exposes only the routes the extension already
  uses: `GET /health`, `POST /share`, `POST /extract`, `POST /download`,
  `GET /queue`, `POST /queue/{id}/pause`, `POST /queue/{id}/resume`,
  `DELETE /queue/{id}`. There is no route that reads arbitrary files, runs
  commands, or returns the database.
- **URL validation.** Every URL handed to the bridge is validated before it
  reaches the engine: it must be `http://` or `https://`, must classify as a
  supported URL via `snaptube_core::detect`, and must pass the ad/tracker
  filter below. Anything else is rejected before a download is queued.

## Process spawning: argv only, never a shell

External tools (`yt-dlp`, `ffmpeg`, and `uv` as a `yt-dlp` launcher
fallback) are the app's main injection surface, so the rule is absolute:

- **No shell is ever invoked.** There is no `sh -c`, no `cmd /c`, no
  string-built command line anywhere in the rewrite. Processes are spawned
  with `tokio::process::Command` / `std::process::Command` using an argv
  array: program first, then one argument per element.
- **Arguments are data, never code.** Argument vectors are built by the pure
  builder functions in `snaptube-engine` (`ytdlp_args.rs`, `ffmpeg.rs`) from
  typed inputs (preset, bitrate, output template, cookie path, subtitle
  languages). A URL — however hostile its characters — arrives at `yt-dlp`
  as a single argv element and cannot break out into extra flags typed by
  the user or smuggle in a second command.
- **Fixed tool lookup.** Tool paths come from `toolchain.rs`, which scans
  `PATH` and known app directories for `yt-dlp` / `ffmpeg` / `uv`
  executables. The app never downloads or executes a tool from a URL at
  runtime.
- **Bounded concurrency.** The download manager runs at most
  `concurrent_limit` child processes at once (a tokio semaphore; default 3),
  so a large playlist cannot fork-bomb the machine.

## URL ad/tracker filter

Ported from `SiteCatalog.isAdBlockedUrl` in the Kotlin app and enforced in
`snaptube_core::detect::is_ad_or_tracker_url`.

- A built-in blocklist of known ad and tracker domains (including
  `doubleclick.net`, `googlesyndication.com`, `googleadservices.com`,
  `adservice.google.com`, `ads.yahoo.com`, `adnxs.com`, `criteo.com`,
  `scorecardresearch.com`, `outbrain.com`, `taboola.com`, `moatads.com`,
  and the rest of the Kotlin set) is matched against the URL's host:
  an exact host match **or** any subdomain of a blocked domain is blocked.
- The filter is applied wherever a URL enters the app — typed or pasted
  input, the clipboard monitor, deep links, subscriptions, and every bridge
  route — so an ad/tracker link cannot be downloaded or extracted through
  any path.
- Separately, `normalize_url` strips tracking query parameters (`utm_*`,
  `fbclid`, `si`, …) from URLs before they are stored or passed to
  `yt-dlp`, so shared links don't carry the user's click identifiers into
  history or subscriptions.

## Vault and the argon2 PIN

The vault hides selected downloads behind a PIN
(`snaptube-db` · `vault.rs`; Tauri commands `set_vault_pin`,
`verify_vault_pin`, `vault_status`, `list_vault`, `move_to_vault`,
`restore_from_vault`).

- **The PIN is never stored in plain text.** `set_pin` stores only an
  **argon2** hash (salted, memory-hard) of the PIN in the database.
  `verify_pin` hashes the candidate PIN and compares it against the stored
  hash; the PIN itself is never written to the database, to settings, to
  logs, or anywhere else on disk.
  - *Change from the Kotlin app:* the original stored a plain SHA-256 hash
    of the PIN (`vaultPinHash`). A fast hash lets anyone who copies the
    database brute-force a short numeric PIN almost instantly; argon2's
    memory-hard cost is the deliberate fix in the rewrite.
- **What the vault does.** Moving an item to the vault relocates the file
  into the app's vault directory and records a `VaultItem`
  (`id, title, path, moved_from, added_at`) in the database. Vault contents
  are only listed or restored after `verify_vault_pin` succeeds in the
  current session.
- **What the vault does not do.** The vault is an access-control and
  privacy feature, **not** encryption at rest: vaulted files are ordinary
  files in the vault directory, readable by anyone with unrestricted access
  to the user's OS account. Users who need protection against someone with
  filesystem access should use full-disk encryption. This limitation is
  inherited from the Kotlin design and is stated here so nobody over-trusts
  the feature.

## Cookies handling

Some sites only serve media to signed-in users, so the app can use a
browser cookie file — the most sensitive file the app touches.

- **User-supplied, local file only.** The app reads cookies solely from the
  Netscape-format `cookies.txt` path the user picks in Settings
  (`AppSettings.cookies_path`). Settings store the *path*, never the cookie
  values.
- **Cookies go only to the target site, via yt-dlp.** The path is passed to
  `yt-dlp` as a `--cookies <path>` argv element so `yt-dlp` can authenticate
  to the site the user is downloading from. The one place the engine itself
  reads cookie values is `net.rs::cookies_header`, which parses the file
  for the `youtube.com` domain only, to authenticate the app's own requests
  to YouTube. Cookie values are never sent to any other destination, never
  logged, and never included in bridge responses.
- **Bridge cookie sync stays on the machine.** When the extension shares
  cookies (the Kotlin bridge's `/api/cookies` behaviour), the received text
  is written to `browser_cookies.txt` inside the app's own cache directory
  and used as the cookie file from then on. It is received over the
  loopback-only, origin-checked bridge (above) and never leaves the
  machine.
- **Treat the file like a password.** A `cookies.txt` contains live session
  tokens. The app never uploads, syncs, or backs it up anywhere — but users
  should not share it, and deleting it (or signing out in the browser)
  immediately cuts off the app's authenticated access.

## No telemetry

- The app contains **no analytics, no crash reporting, no usage metrics, no
  advertising SDKs, and no "phone home" of any kind**. (The Kotlin app had
  none either; the rewrite keeps it that way.)
- Network traffic is limited to requests the user's action directly implies:
  - `yt-dlp` / `ffmpeg` fetching the media URL the user asked for;
  - search-suggestion lookups (`suggest.rs`) to
    `suggestqueries.google.com` while the user types a search;
  - thumbnail fetches (`thumbnail.rs`) for media shown in feeds/search;
  - subscription checks against the channel URLs the user subscribed to.
- Search history, download history, and the library are stored only in the
  local SQLite database, and the user can clear search history from the UI
  (`clear_search_history`).

## Other hardening

- **Filename sanitisation.** Downloaded file names pass through
  `snaptube_core::filename::sanitize_filename`: path separators and
  `?%*:|"<>` are removed, length is capped at 180 characters, and trailing
  dots/spaces are stripped, so a hostile media title cannot traverse out of
  the download directory or create special files. Collisions are resolved
  with `dedupe_path`, never by overwriting.
- **Deep links.** `snaptube://` links (`engine/deeplink.rs`) are parsed
  into a small closed set of actions (`OpenUrl`, `Download`, `Share`); the
  embedded URL is URL-decoded and then validated with the same
  supported-URL and ad/tracker checks as typed input before anything is
  enqueued.
- **Clipboard monitor.** When enabled, the clipboard state machine
  (`engine/clipboard.rs`) only *recognises* supported URLs locally; it
  never fetches a clipboard URL on its own — the user still confirms the
  download.
- **Database.** SQLite runs in WAL mode with foreign keys on; all queries
  use prepared statements (no string-built SQL). Blocking database work in
  the Tauri app is kept off the UI thread.
- **Trash instead of delete.** The cleaner and library removals move files
  to the app's trash (`snaptube-db` · `trash.rs`) rather than unlinking
  them, so destructive actions are reversible until the user empties the
  trash.

## Reporting a vulnerability

This is a small open-source project, not a commercial product: there is no
bug-bounty programme and no dedicated security team. If you find a security
problem, please open an issue on the project repository — or, if the issue
would put users at risk before a fix is available, contact the maintainers
privately through the repository first and give them a reasonable chance to
ship a fix before publishing details.
