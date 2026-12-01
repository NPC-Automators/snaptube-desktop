// clipboard_watch.js — Clipboard link monitor (Download toast).
//
// Port of the Kotlin clipboard flow in Main.kt:
//
//   * `util/ClipboardHelper.kt` read the system clipboard's text
//     (trimmed, "" when unavailable). In the webview that reader is
//     `navigator.clipboard.readText()`.
//   * The ClipMonitor loop in Main.kt polled the clipboard while
//     `settings.clipboardMonitor` was on: non-empty text that differed
//     from `lastSeenClipboard` replaced it, and when the text looked
//     like a media URL a banner appeared showing the normalised URL
//     with a "Download" action (which dismissed the banner and opened
//     the format dialog via `startExtractForDownload(url, "Copied
//     Link")`) and a close button that simply dismissed it.
//
// This module mirrors that behaviour with the brief's cadence:
//
//   * Poll `navigator.clipboard.readText()` every 2 s, but only while
//     the clipboard monitor is enabled in settings
//     (`AppSettings.clipboardMonitor`, loaded through js/api.js and
//     kept live via the "settings-loaded" / "settings-updated" DOM
//     events the shell dispatches).
//   * A pure observe-step (same state machine as the engine's
//     `ClipboardMonitor::observe` in clipboard.rs) decides whether a
//     polled text is a *new* supported URL: blank text is ignored and
//     does not re-arm the previous URL, repeats surface only once,
//     and unsupported text is remembered so it is not re-examined on
//     every poll.
//   * A new supported URL shows a toast/banner with the URL, a
//     "Download" action that dismisses it and opens the format sheet
//     for the URL (the sheet itself runs `extract_info`, exactly like
//     Kotlin's Loading -> Ready format dialog), and a dismiss button.
//
// All Tauri access goes through js/api.js wrappers only (CONTRACT.md):
// the only backend call here is `api.getSettings()`. Opening the
// format sheet follows the sibling-module convention used by
// search.js: prefer the format sheet module's exported opener when it
// can be imported, otherwise dispatch the "open-format-sheet" window
// CustomEvent that format_sheet.js listens for.
//
// Vanilla ES module: no framework, no CDN.

import { api } from './api.js';

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/** Poll cadence from the brief: check the clipboard every 2 seconds. */
export const POLL_INTERVAL_MS = 2000;

/** How long the link toast stays before auto-dismissing. */
const TOAST_TIMEOUT_MS = 12000;

/** Title hint Kotlin passed when opening the format dialog. */
const TITLE_HINT = 'Copied Link';

/**
 * Host hints recognised as media URLs, mirroring
 * `FormatUtils.looksLikeMediaUrl` (Kotlin) / the MEDIA_URL_HINTS list
 * in search.js. A bare http(s) URL on any other host is also accepted
 * (core `is_supported_url` treats generic hosts as supported), as
 * long as the whole clipboard text is that one URL.
 */
const MEDIA_URL_HINTS = [
  'youtu.be/',
  'youtube.com/',
  'instagram.com/',
  'facebook.com/',
  'fb.watch/',
  'tiktok.com/',
  'twitter.com/',
  'x.com/',
  'vimeo.com/',
  'soundcloud.com/',
  'dailymotion.com/',
];

/** Tracking parameters stripped by core `normalize_url`. */
function isTrackingParam(name) {
  const key = String(name || '').toLowerCase();
  return key.startsWith('utm_') || key === 'fbclid' || key === 'si';
}

// ---------------------------------------------------------------------------
// Pure helpers (mirrors of core detect.rs / FormatUtils.kt)
// ---------------------------------------------------------------------------

/**
 * FormatUtils.normalizeUrl + core normalize_url port: trim, prepend
 * https:// when schemeless, and strip tracking parameters
 * (utm_* / fbclid / si). Unparseable input is returned trimmed with a
 * scheme, unchanged apart from that.
 */
export function normalizeUrl(input) {
  const trimmed = String(input ?? '').trim();
  if (!trimmed) return '';
  const withScheme = /^https?:\/\//i.test(trimmed)
    ? trimmed
    : `https://${trimmed}`;
  try {
    const url = new URL(withScheme);
    for (const key of Array.from(url.searchParams.keys())) {
      if (isTrackingParam(key)) url.searchParams.delete(key);
    }
    return url.toString();
  } catch {
    return withScheme;
  }
}

/**
 * Decide whether a whole clipboard text is one supported URL.
 *
 * The clipboard text must be a single token (the Kotlin monitor fed
 * the entire clipboard string to `looksLikeMediaUrl`, and core
 * `classify_input` only classifies a lone URL as Url — prose with a
 * link buried in it is a search string, not a URL). Schemeless media
 * hosts (e.g. "youtu.be/abc123") count, as in Kotlin; any other
 * schemeless text must still parse as a host with a dot.
 */
export function isSupportedClipboardUrl(input) {
  const trimmed = String(input ?? '').trim();
  if (!trimmed || /\s/.test(trimmed)) return false;
  const lower = trimmed.toLowerCase();
  if (MEDIA_URL_HINTS.some((hint) => lower.includes(hint))) return true;
  if (!/^https?:\/\//i.test(trimmed)) return false;
  try {
    const host = new URL(trimmed).hostname;
    return host.includes('.');
  } catch {
    return false;
  }
}

/**
 * Create the pure observe state machine (engine clipboard.rs port).
 * `observe(text)` returns the normalised URL exactly once per
 * distinct supported URL, or null. Blank text never touches the
 * remembered text, so clearing the clipboard does not re-arm the
 * previous URL; `reset()` forgets it entirely.
 */
export function createClipboardObserver() {
  let lastSeen = '';
  return {
    get lastSeen() {
      return lastSeen;
    },
    observe(text) {
      const trimmed = String(text ?? '').trim();
      if (!trimmed || trimmed === lastSeen) return null;
      lastSeen = trimmed;
      return isSupportedClipboardUrl(trimmed) ? normalizeUrl(trimmed) : null;
    },
    reset() {
      lastSeen = '';
    },
  };
}

// ---------------------------------------------------------------------------
// Toast with a Download action
// ---------------------------------------------------------------------------

function ensureToastContainer() {
  let container =
    document.getElementById('toast-container') ||
    document.getElementById('toasts') ||
    document.querySelector('.toast-container');
  if (!container) {
    container = document.createElement('div');
    container.id = 'toast-container';
    container.className = 'toast-container';
    container.setAttribute('role', 'status');
    container.setAttribute('aria-live', 'polite');
    document.body.appendChild(container);
  }
  return container;
}

let activeToast = null;

/** Dismiss the clipboard toast if one is showing. */
export function dismissClipboardToast() {
  if (activeToast) {
    activeToast.dismiss();
    activeToast = null;
  }
}

/**
 * Show the "link copied" toast for `url`: the (normalised) URL as
 * text — set via textContent only, URLs are untrusted input — plus a
 * Download action and a dismiss button, like the Kotlin banner.
 * A newer URL replaces any toast still on screen.
 */
function showClipboardToast(url, onDownload) {
  dismissClipboardToast();

  const toast = document.createElement('div');
  toast.className = 'toast toast-clipboard';
  toast.dataset.type = 'clipboard';

  const label = document.createElement('span');
  label.className = 'toast-message clipboard-toast-url';
  label.textContent = url;
  label.title = url;
  toast.appendChild(label);

  let timer = null;
  const dismiss = () => {
    if (timer !== null) clearTimeout(timer);
    toast.remove();
    if (activeToast && activeToast.element === toast) activeToast = null;
  };

  const download = document.createElement('button');
  download.type = 'button';
  download.className = 'toast-action clipboard-toast-download';
  download.textContent = 'Download';
  download.addEventListener('click', () => {
    dismiss();
    onDownload(url);
  });
  toast.appendChild(download);

  const close = document.createElement('button');
  close.type = 'button';
  close.className = 'toast-close';
  close.textContent = '×';
  close.setAttribute('aria-label', 'Dismiss');
  close.addEventListener('click', dismiss);
  toast.appendChild(close);

  timer = setTimeout(dismiss, TOAST_TIMEOUT_MS);
  activeToast = { element: toast, dismiss };

  ensureToastContainer().appendChild(toast);
}

// ---------------------------------------------------------------------------
// Opening the format sheet
// ---------------------------------------------------------------------------

/**
 * Open the format sheet for `url`, mirroring Kotlin's
 * `startExtractForDownload(clipUrl, "Copied Link")`: the sheet is
 * handed just the URL and runs extraction itself (Loading -> Ready).
 * Prefers the sibling module's exported opener; falls back to the
 * "open-format-sheet" window event format_sheet.js wires up, and to
 * the "snaptube:open-format-sheet" alias search.js dispatches.
 */
async function openFormatSheet(url) {
  try {
    const mod = await import('./format_sheet.js');
    const opener =
      mod.openFormatSheet || mod.showFormatSheet || mod.open || mod.default;
    if (typeof opener === 'function') {
      opener(url);
      return;
    }
  } catch {
    // Module not present (yet): fall through to the event handoff.
  }
  const detail = { url, title: TITLE_HINT };
  window.dispatchEvent(new CustomEvent('open-format-sheet', { detail: url }));
  window.dispatchEvent(
    new CustomEvent('snaptube:open-format-sheet', { detail }),
  );
}

// ---------------------------------------------------------------------------
// The watcher
// ---------------------------------------------------------------------------

/**
 * Create a clipboard watcher. Options:
 *   - enabled {boolean} initial enabled state; when omitted the
 *     watcher asks `api.getSettings()` for `clipboardMonitor`.
 *   - onDownload {(url: string) => void} replaces the default
 *     format-sheet opening (used by callers that own the sheet).
 *   - readText {() => Promise<string>} replaces
 *     `navigator.clipboard.readText` (kept injectable for parity with
 *     ClipboardHelper: returns "" when the clipboard is unavailable).
 *   - pollIntervalMs {number} overrides POLL_INTERVAL_MS.
 */
export function createClipboardWatch(options = {}) {
  const observer = createClipboardObserver();
  const intervalMs =
    Number(options.pollIntervalMs) > 0
      ? Number(options.pollIntervalMs)
      : POLL_INTERVAL_MS;
  const onDownload =
    typeof options.onDownload === 'function'
      ? options.onDownload
      : (url) => {
          void openFormatSheet(url);
        };
  const readText =
    typeof options.readText === 'function'
      ? options.readText
      : async () => {
          if (!navigator.clipboard?.readText) return '';
          return navigator.clipboard.readText();
        };

  let timer = null;
  let reading = false;

  /** One poll: read, observe, toast on a new supported URL. */
  async function pollOnce() {
    if (reading) return;
    reading = true;
    try {
      const text = await readText();
      const url = observer.observe(typeof text === 'string' ? text : '');
      if (url) showClipboardToast(url, onDownload);
    } catch {
      // Clipboard reads routinely reject (no permission, webview not
      // focused, non-string contents). Kotlin's ClipboardHelper
      // swallowed the same failures into ""; stay silent and let the
      // next poll try again.
    } finally {
      reading = false;
    }
  }

  const watcher = {
    /** Whether the polling timer is currently running. */
    get running() {
      return timer !== null;
    },

    /** The last clipboard text the observer remembers. */
    get lastSeen() {
      return observer.lastSeen;
    },

    /**
     * Start polling (immediately, then every interval). Mirrors the
     * Kotlin monitor loop starting when the setting turns on; the
     * remembered last-seen text is kept across stop/start, as
     * `lastSeenClipboard` was in Main.kt.
     */
    start() {
      if (timer !== null) return watcher;
      timer = setInterval(() => {
        void pollOnce();
      }, intervalMs);
      void pollOnce();
      return watcher;
    },

    /** Stop polling and clear any toast on screen (Kotlin cleared
     *  the banner when the setting turned off). */
    stop() {
      if (timer !== null) {
        clearInterval(timer);
        timer = null;
      }
      dismissClipboardToast();
      return watcher;
    },

    /** Forget the last seen text; the current clipboard URL, if any,
     *  will surface again on the next poll. */
    reset() {
      observer.reset();
      return watcher;
    },

    /** Run a single poll by hand (also used by the interval). */
    pollOnce,

    /** Feed one clipboard text through the state machine directly. */
    observe(text) {
      const url = observer.observe(text);
      if (url) showClipboardToast(url, onDownload);
      return url;
    },
  };

  return watcher;
}

// ---------------------------------------------------------------------------
// Settings wiring + default singleton
// ---------------------------------------------------------------------------

const defaultWatch = createClipboardWatch();

/** Start the shared watcher (no-op when already running). */
export function startClipboardWatch() {
  return defaultWatch.start();
}

/** Stop the shared watcher and dismiss its toast. */
export function stopClipboardWatch() {
  return defaultWatch.stop();
}

/** Whether the shared watcher is polling. */
export function isClipboardWatchRunning() {
  return defaultWatch.running;
}

function applySettings(settings) {
  if (!settings || typeof settings !== 'object') return;
  if (settings.clipboardMonitor) defaultWatch.start();
  else defaultWatch.stop();
}

let settingsWired = false;

/**
 * Mount entry point (main.js convention: mount / init). Wires the
 * settings events once and applies the persisted setting: the saved
 * settings when the caller passes them in the mount context, the
 * "settings-loaded" payload when the shell broadcasts it, and a
 * direct `api.getSettings()` load as the fallback.
 */
export function mountClipboardWatch(_root, context) {
  if (context?.settings) applySettings(context.settings);

  if (!settingsWired) {
    settingsWired = true;
    window.addEventListener('settings-loaded', (event) => {
      applySettings(event.detail);
    });
    window.addEventListener('settings-updated', (event) => {
      applySettings(event.detail);
    });
  }

  if (!context?.settings && typeof api.getSettings === 'function') {
    api
      .getSettings()
      .then(applySettings)
      .catch(() => {
        // Settings unavailable (e.g. page opened outside the webview):
        // stay stopped rather than reading the clipboard uninvited.
      });
  }

  return defaultWatch;
}

export const mount = mountClipboardWatch;
export const init = mountClipboardWatch;
export const initClipboardWatch = mountClipboardWatch;

export default defaultWatch;

// Self-start: this module is not in main.js's mount plan, so when it
// is loaded (imported or added as a script) it wires itself to the
// settings flow and begins polling only if the saved setting says
// the monitor is enabled.
if (typeof document !== 'undefined') {
  if (document.readyState === 'loading') {
    document.addEventListener(
      'DOMContentLoaded',
      () => mountClipboardWatch(),
      { once: true },
    );
  } else {
    mountClipboardWatch();
  }
}
