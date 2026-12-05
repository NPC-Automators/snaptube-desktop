# Share to Snaptube Desktop (Browser Extension)

Bring Android's **Share → Snaptube** experience to desktop browsers (**Brave, Google Chrome, Chromium, Microsoft Edge, Vivaldi, and Mozilla Firefox**).

## Features

- **Android-Style Share Sheet**: Click **Share to Snaptube** (or press `Alt+Shift+S`, or use the floating yellow button / right-click menu) to send any link straight into Snaptube Desktop's **Choose Format** dialog and bring the window to focus.
- **In-Popup Format Picker**: Fetch formats (`Fast M4A`, `Classic MP3`, `Fast 360p`, `High 720p`, `1080p`/`4K`, subtitles, playlists, Vault privacy) directly inside the browser popup.
- **One-Click Quick Downloads**: Instant `Classic MP3`, `Fast Audio`, `360p`, `720p`, `1080p`, or `Play in App`.
- **Page Media Sniffer**: Detects HTML5 `<video>` / `<audio>`, OpenGraph media tags, and live `.mp4` / `.m3u8` / `.mpd` / `.mp3` network streams on the active tab (with ad/tracker domain filtering).
- **Floating Button, Only Where Downloadable**: The floating button appears only on pages that actually offer media — YouTube watch/shorts/playlist pages, `youtu.be` video links, pages with OpenGraph/Twitter player media, an embedded player, or a real `<video>`/`<audio>` source (decorative muted/looping background videos don't count). It tracks dynamic pages live (DOM changes and in-page navigation) and disappears when the media does.
- **Floating Button Transparency**: Extension Settings → *Floating button transparency* sets the button's opacity (20%–100%, default 100%) with a live preview; changes apply to open pages immediately, no reload.
- **Live Queue Tab**: View active progress, speed, ETA, pause/resume/retry, play in Snaptube, or open the output folder.
- **Auto-Launch Desktop Integration**: Works both when Snaptube Desktop is already open (`http://127.0.0.1:17420`) and when closed (via Native Messaging host `com.snaptube.desktop` or `snaptube://` URL scheme fallback).
- **Optional Site Cookies**: Include or sync cookies for the active domain when downloading authenticated/age-restricted media.

## Load Extension

### Brave / Google Chrome / Chromium / Edge / Vivaldi
1. Open `brave://extensions` (or `chrome://extensions`, `edge://extensions`).
2. Enable **Developer mode**.
3. Click **Load unpacked** and select:
   - `extension/chromium`
4. Deterministic Chromium Extension ID: `andlgganhnpeicjbpjclaonenjdjlipo`.

### Mozilla Firefox / LibreWolf
1. Open `about:debugging#/runtime/this-firefox`.
2. Click **Load Temporary Add-on…** and select:
   - `extension/firefox/manifest.json`
   *(A packaged `.xpi` is also generated at `extension/dist/snaptube-desktop-firefox.xpi` for Firefox Developer Edition / Nightly.)*
3. Firefox Add-on ID: `snaptube-desktop@snaptube.local`.

## Enable Auto-Launch (Native Messaging & `snaptube://`)

Either click **Settings → Browser Extension → Install Native Bridge** inside Snaptube Desktop, or run:

```bash
./extension/install-native-host.sh
```

## Rebuild Extension Packages

```bash
node extension/build.mjs
```

## Extension Logic Tests

The floating button's visibility gate and transparency rules live in the pure
module `src/shared/fab-logic.js` and are pinned by dependency-free tests:

```bash
node --test extension/tests/fab-logic.test.mjs
```
