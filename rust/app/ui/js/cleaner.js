// cleaner.js — Settings ▸ Desktop clean panel: junk/cache scan + clean,
// and the large-files report.
//
// Vanilla ES module, no framework, no CDN. Port of the Kotlin
// `JunkCleanView` + `LargeFilesView` in
// `ui/settings/SettingsTabScreen.kt` (the "Desktop clean" section,
// SettingsScreen.JUNK_CLEAN / LARGE_FILES), whose data came from
// `DownloadManager.scanJunkBreakdown()` / `scanLargeFiles()` /
// `cleanJunkAndCache()`. In the rewrite those live behind the two
// contract commands in js/api.js (rust/CONTRACT.md, engine
// `cleaner.rs`):
//
//   api.scanCleaner() -> ScanResult {
//     cacheBytes: number,          // total bytes in the app cache dir
//     junkFiles: string[],         // .part/.tmp/.ytdl/zero-byte paths
//     largeFiles: [{ path, size }] // files at/over the large threshold
//   }
//   api.runCleaner()  -> number    // bytes freed (junk moved to trash)
//
// Behaviour mirrored from the Kotlin views:
//   - The panel scans as soon as it opens (Kotlin LaunchedEffect).
//   - Headline: "<size> junk & cache found", or "No temporary junk
//     files found" when there is nothing to clean.
//   - Breakdown line: incomplete partial files vs app cache. The
//     contract's ScanResult carries the cache total and the junk file
//     paths (not per-file junk sizes), so the partial side is shown
//     as a file count with the paths listed below it.
//   - "Clean Now" is enabled only when something was found; after a
//     clean it shows "Freed <size>" (the runCleaner byte count) and
//     re-scans, exactly like the Kotlin click handler.
//   - Large files are a read-only report ("Files ≥ 20 MB (n)" in
//     Kotlin, sorted largest first) with a Rescan button and an
//     open-folder action per file (api.openFileLocation). The Kotlin
//     per-file delete has no contract command — runCleaner only
//     clears junk/cache — so no delete button is offered here.
//
// All backend access goes through js/api.js wrappers (contract rule);
// this module never touches `window.__TAURI__` directly.

import { api } from './api.js';

// ---------------------------------------------------------------------------
// Pure helpers
// ---------------------------------------------------------------------------

/**
 * Format a byte count the way Kotlin `FormatUtils.formatBytes` does:
 * "—" for zero/negative, whole KB under 1 MB, one-decimal MB under
 * 1 GB, two-decimal GB above that.
 *
 * @param {number} bytes
 * @returns {string}
 */
export function formatBytes(bytes) {
  const value = Number(bytes) || 0;
  if (value <= 0) return '—';
  const kb = value / 1024;
  if (kb < 1024) return `${kb.toFixed(0)} KB`;
  const mb = kb / 1024;
  if (mb < 1024) return `${mb.toFixed(1)} MB`;
  const gb = mb / 1024;
  return `${gb.toFixed(2)} GB`;
}

/**
 * Final path segment of a backend-supplied path (both `/` and `\`
 * separators), for display next to the full path.
 *
 * @param {string} path
 * @returns {string}
 */
export function fileNameOf(path) {
  const text = String(path ?? '');
  const cut = Math.max(text.lastIndexOf('/'), text.lastIndexOf('\\'));
  return cut >= 0 ? text.slice(cut + 1) : text;
}

/**
 * Normalise whatever `scan_cleaner` returned into the shape this
 * panel renders: defensive against missing fields, large files
 * sorted largest first (the Kotlin scan order), junk paths sorted
 * for a stable list.
 *
 * @param {object} result raw ScanResult from the backend
 * @returns {{cacheBytes: number, junkFiles: string[],
 *   largeFiles: Array<{path: string, size: number}>}}
 */
export function normalizeScanResult(result) {
  const source = result && typeof result === 'object' ? result : {};
  const junkFiles = (Array.isArray(source.junkFiles) ? source.junkFiles : [])
    .map((path) => String(path ?? ''))
    .filter(Boolean)
    .sort();
  const largeFiles = (Array.isArray(source.largeFiles) ? source.largeFiles : [])
    .filter((file) => file && file.path)
    .map((file) => ({ path: String(file.path), size: Number(file.size) || 0 }))
    .sort((a, b) => b.size - a.size);
  return {
    cacheBytes: Number(source.cacheBytes) || 0,
    junkFiles,
    largeFiles,
  };
}

// ---------------------------------------------------------------------------
// Small DOM helpers (textContent only for backend data — no injection)
// ---------------------------------------------------------------------------

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text != null) node.textContent = text;
  return node;
}

function button(className, text, onClick) {
  const node = el('button', className, text);
  node.type = 'button';
  if (onClick) node.addEventListener('click', onClick);
  return node;
}

// ---------------------------------------------------------------------------
// The panel
// ---------------------------------------------------------------------------

/**
 * Render the cleaner panel into `container` (defaults to
 * `#cleaner-container`) and run the first scan, like the Kotlin
 * views do when they appear.
 *
 * @param {HTMLElement} [container]
 * @returns {{ refresh: () => Promise<void>, scan: () => Promise<void> }}
 *   handle whose `refresh`/`scan` re-runs the backend scan
 */
export function initCleaner(container) {
  const root = container ?? document.getElementById('cleaner-container');
  if (!root) throw new Error('cleaner.js: #cleaner-container not found');
  root.replaceChildren();
  root.classList.add('cleaner-panel');

  const state = {
    scanning: false,
    cleaning: false,
    scanned: false, // at least one scan has completed
    result: normalizeScanResult(null),
    cleanedMessage: null, // "Freed …" line, as in the Kotlin view
  };

  // --- Status line ---------------------------------------------------------
  const status = el('p', 'cleaner-status');
  status.setAttribute('role', 'status');
  status.setAttribute('aria-live', 'polite');
  status.hidden = true;

  function setStatus(message, isError = false) {
    status.textContent = message ?? '';
    status.hidden = !message;
    status.classList.toggle('is-error', Boolean(isError && message));
  }

  // --- Junk & cache section (Kotlin JunkCleanView) ---------------------------
  const junkSection = el('section', 'cleaner-junk');
  const junkHeading = el('h3', 'cleaner-heading', 'Junk & Cache Clean');
  const junkSummary = el('p', 'cleaner-summary');
  const junkBreakdown = el('p', 'cleaner-breakdown');
  const cleanedLine = el('p', 'cleaner-cleaned');
  cleanedLine.setAttribute('role', 'status');
  cleanedLine.hidden = true;

  const junkList = el('ul', 'cleaner-junk-list');

  const junkActions = el('div', 'cleaner-actions');
  const scanButton = button('cleaner-scan-btn', 'Scan', () => void scan());
  const cleanButton = button('cleaner-clean-btn', 'Clean Now', () => void clean());
  junkActions.append(scanButton, cleanButton);
  junkSection.append(junkHeading, junkSummary, junkBreakdown, cleanedLine, junkList, junkActions);

  // --- Large files section (Kotlin LargeFilesView) ---------------------------
  const largeSection = el('section', 'cleaner-large');
  const largeHeader = el('div', 'cleaner-large-header');
  const largeHeading = el('h3', 'cleaner-heading', 'Large files');
  const largeCount = el('span', 'cleaner-large-count');
  const rescanButton = button('cleaner-rescan-btn', 'Rescan', () => void scan());
  largeHeader.append(largeHeading, largeCount, rescanButton);
  const largeList = el('div', 'cleaner-large-list');
  largeSection.append(largeHeader, largeList);

  // --- Rendering ---------------------------------------------------------------

  function render() {
    const { cacheBytes, junkFiles, largeFiles } = state.result;
    const busy = state.scanning || state.cleaning;
    const junkFound = cacheBytes > 0 || junkFiles.length > 0;

    // Junk summary + breakdown.
    if (state.scanning) {
      junkSummary.textContent = 'Scanning download folder and cache…';
      junkBreakdown.textContent = '';
    } else if (!state.scanned) {
      junkSummary.textContent = 'Scan to find junk & cache files.';
      junkBreakdown.textContent = '';
    } else if (junkFound) {
      junkSummary.textContent = cacheBytes > 0
        ? `${formatBytes(cacheBytes)} junk & cache found`
        : 'Junk files found';
      junkBreakdown.textContent =
        `Incomplete .part / .ytdl files: ${junkFiles.length} file${junkFiles.length === 1 ? '' : 's'}` +
        `  •  App cache: ${formatBytes(cacheBytes)}`;
    } else {
      junkSummary.textContent = 'No temporary junk files found';
      junkBreakdown.textContent =
        `Incomplete .part / .ytdl files: 0 files  •  App cache: ${formatBytes(cacheBytes)}`;
    }

    cleanedLine.textContent = state.cleanedMessage ?? '';
    cleanedLine.hidden = !state.cleanedMessage;

    // Junk file paths, so the user sees exactly what Clean will move
    // to the trash.
    junkList.replaceChildren();
    junkList.hidden = junkFiles.length === 0;
    for (const path of junkFiles) {
      const item = el('li', 'cleaner-junk-item');
      item.append(
        el('span', 'cleaner-junk-name', fileNameOf(path)),
        el('span', 'cleaner-junk-path', path),
      );
      junkList.append(item);
    }

    scanButton.disabled = busy;
    scanButton.textContent = state.scanning
      ? 'Scanning…'
      : state.scanned
        ? 'Rescan'
        : 'Scan';
    cleanButton.disabled = busy || !state.scanned || !junkFound;
    cleanButton.textContent = state.cleaning ? 'Cleaning…' : 'Clean Now';

    // Large files report.
    rescanButton.disabled = busy;
    largeCount.textContent = state.scanned
      ? `Files ≥ 20 MB (${largeFiles.length})` +
        (largeFiles.length > 0
          ? ` — ${formatBytes(largeFiles.reduce((sum, file) => sum + file.size, 0))} total`
          : '')
      : '';
    largeList.replaceChildren();
    if (state.scanning) {
      largeList.append(el('p', 'cleaner-empty', 'Scanning…'));
    } else if (!state.scanned || largeFiles.length === 0) {
      largeList.append(
        el('p', 'cleaner-empty', 'No large files found in download directory'),
      );
    } else {
      for (const file of largeFiles) largeList.append(largeRow(file));
    }
  }

  function largeRow(file) {
    const row = el('article', 'cleaner-large-row');
    const info = el('div', 'cleaner-large-info');
    info.append(
      el('span', 'cleaner-large-name', fileNameOf(file.path)),
      el('span', 'cleaner-large-size', formatBytes(file.size)),
      el('span', 'cleaner-large-path', file.path),
    );
    const open = button('cleaner-open-btn', 'Open folder', async () => {
      try {
        await api.openFileLocation(file.path);
      } catch (error) {
        setStatus(`Could not open folder: ${String(error)}`, true);
      }
    });
    open.title = `Open the folder containing ${fileNameOf(file.path)}`;
    row.append(info, open);
    return row;
  }

  // --- Actions -------------------------------------------------------------------

  /** Run `api.scanCleaner()` and repaint (Kotlin: scan on open + Rescan). */
  async function scan() {
    if (state.scanning || state.cleaning) return;
    state.scanning = true;
    state.cleanedMessage = null;
    setStatus(null);
    render();
    try {
      state.result = normalizeScanResult(await api.scanCleaner());
      state.scanned = true;
    } catch (error) {
      setStatus(`Scan failed: ${String(error)}`, true);
    } finally {
      state.scanning = false;
      render();
    }
  }

  /**
   * Run `api.runCleaner()`: the backend moves the scanned junk to
   * the trash and returns the bytes freed. Show "Freed …" and
   * re-scan so the numbers reflect the now-clean state — the exact
   * Kotlin Clean Now flow.
   */
  async function clean() {
    if (state.scanning || state.cleaning || !state.scanned) return;
    const { cacheBytes, junkFiles } = state.result;
    if (cacheBytes <= 0 && junkFiles.length === 0) return;
    state.cleaning = true;
    setStatus(null);
    render();
    try {
      const freed = Number(await api.runCleaner()) || 0;
      state.cleanedMessage = `Freed ${formatBytes(freed)}`;
      try {
        state.result = normalizeScanResult(await api.scanCleaner());
        state.scanned = true;
      } catch {
        // Keep the pre-clean numbers if the follow-up scan fails;
        // the "Freed …" line already reports the outcome.
      }
    } catch (error) {
      setStatus(`Clean failed: ${String(error)}`, true);
    } finally {
      state.cleaning = false;
      render();
    }
  }

  // --- Assemble ------------------------------------------------------------------
  const heading = el('h2', 'cleaner-title', 'Desktop clean');
  const subheading = el(
    'p',
    'cleaner-subheading',
    'Remove incomplete downloads and cached files, and see the largest files in your download folder.',
  );
  root.append(heading, subheading, junkSection, largeSection, status);
  render();
  void scan();

  return { refresh: scan, scan };
}

/** Aliases matching the naming used by the other frontend modules. */
export const renderCleaner = initCleaner;
export const mountCleaner = initCleaner;

export default initCleaner;
