// history_bookmarks.js — History + Bookmarks panels.
//
// Port of the Kotlin behaviour in data/SnaptubeDatabase.kt +
// ui/download/DownloadTabScreen.kt:
//
//   * Search history: `search_history` table, most-recent first
//     (Kotlin getSearchHistory(limit = 15)), de-duplicated by the
//     backend's record_search; the Search hero shows the recent
//     searches as chips with a "Clear" button
//     (SearchSubTabContent), and submitting a search records it.
//   * Bookmarks: `bookmarks` table ordered newest first (Kotlin
//     getBookmarks: ORDER BY created_at DESC). Kotlin BookmarkEntry
//     is { id, title, url, siteName, createdAt }; the Rust contract
//     Bookmark is { url, title, platform, addedAt } and bookmarks
//     are keyed by URL (add_bookmark(url) / remove_bookmark(url)).
//     In the Kotlin More hub a bookmark opens its site, can be
//     downloaded, and can be removed; new bookmarks are added by URL.
//
// This module renders two independent sections:
//
//   History section    — recent searches list (click re-runs the
//                        search) + "Clear history" button.
//   Bookmarks section  — add-by-URL form + bookmarks list with
//                        Open / Download / Remove per row.
//
// Consumers (per the rewrite brief: "used by subs.js and search.js"):
//   * js/subs.js lazily imports this module and delegates its
//     Bookmarks + History sections to it. It recognises any of:
//       mountHistoryBookmarks({ bookmarksEl, historyEl, ...opts })
//       renderBookmarks(el, opts) / renderHistory(el, opts)
//       mountBookmarks / mountHistory / initBookmarks / initHistory
//       createBookmarksSection(opts) / createHistorySection(opts)
//     All of those shapes are exported here; mountHistoryBookmarks
//     is the primary entry point.
//   * js/search.js (or any other caller) can use the standalone
//     mounts (initHistory / initBookmarks) for a recent-searches row,
//     and the data helpers (loadRecentSearches, recordSearchQuery,
//     clearRecentSearches, loadBookmarks, addBookmarkFor,
//     removeBookmarkFor, isBookmarked) without mounting anything.
//
// Vanilla ES module, no framework, no CDN. Backend access goes ONLY
// through js/api.js (`api.*`), per rust/CONTRACT.md. An alternate
// api-shaped object may be passed as `options.api` (subs.js does).
//
// Options accepted by every mount:
//   { api?,                       // api.js-compatible wrapper object
//     onOpenUrl(url),             // open a bookmarked URL (Download flow)
//     onSearch(query),            // re-run a recent search
//     onDownload(url, title),     // download a bookmarked URL
//     preset? }                   // PresetKind for default downloads
//
// When a callback is absent the module falls back to a bubbling DOM
// CustomEvent on the section element ("snaptube:open-url" /
// "snaptube:search" / "snaptube:download-url") and, for downloads,
// to api.enqueueDownload(url, preset ?? 'best', null) so no action
// ever dead-ends. Sections also refresh themselves when a
// "snaptube:bookmarks-changed" or "snaptube:history-changed" event
// bubbles/window-fires after an external change.
//
// Every mount returns a handle: { refresh(), destroy(), element }.

import { api as defaultApi } from './api.js';

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

/** Resolve the api wrapper for a mount (options.api wins). */
function resolveApi(options) {
  return options && options.api ? options.api : defaultApi;
}

/** Escape a value for safe interpolation into HTML text/attributes. */
function esc(value) {
  return String(value ?? '')
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;');
}

/**
 * Format a backend timestamp for display. The db stores unix
 * seconds, but tolerate milliseconds (Kotlin used millis) and ISO
 * strings defensively. Returns '' for missing/zero values.
 */
function formatTimestamp(value) {
  if (value == null || value === '' || value === 0) return '';
  let ms;
  if (typeof value === 'string') {
    const parsed = Date.parse(value);
    if (Number.isNaN(parsed)) return '';
    ms = parsed;
  } else {
    ms = value > 1e12 ? value : value * 1000;
  }
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) return '';
  return date.toLocaleDateString(undefined, {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
  });
}

/** Prepend https:// when the user typed a schemeless URL. */
function normalizeUrl(input) {
  const trimmed = String(input ?? '').trim();
  if (!trimmed) return '';
  if (/^https?:\/\//i.test(trimmed)) return trimmed;
  return `https://${trimmed}`;
}

/** Title shown for a bookmark row (backend title, else the URL). */
function bookmarkTitle(bookmark) {
  return bookmark.title && String(bookmark.title).trim()
    ? bookmark.title
    : bookmark.url;
}

/** Site label for a bookmark: contract `platform`, Kotlin `siteName`. */
function bookmarkSite(bookmark) {
  return bookmark.platform || bookmark.siteName || '';
}

/** Timestamp for a bookmark: contract `addedAt`, Kotlin `createdAt`. */
function bookmarkAddedAt(bookmark) {
  return bookmark.addedAt ?? bookmark.createdAt ?? null;
}

// ---------------------------------------------------------------------------
// Data helpers (no DOM; usable by search.js and any other module)
// ---------------------------------------------------------------------------

/**
 * Recent search queries, most recent first.
 * @param {object} [options] `{ api? }`
 * @returns {Promise<string[]>} never rejects; [] on backend failure
 */
export async function loadRecentSearches(options = {}) {
  try {
    const list = await resolveApi(options).recentSearches();
    return Array.isArray(list) ? list.filter((q) => typeof q === 'string' && q) : [];
  } catch {
    return [];
  }
}

/**
 * Record a query in the search history (backend de-dupes and moves
 * it to the front). Best-effort: never rejects.
 * @param {string} query
 * @param {object} [options] `{ api? }`
 * @returns {Promise<boolean>} true when recorded
 */
export async function recordSearchQuery(query, options = {}) {
  const trimmed = String(query ?? '').trim();
  if (!trimmed) return false;
  try {
    await resolveApi(options).recordSearch(trimmed);
    return true;
  } catch {
    return false;
  }
}

/**
 * Clear the whole search history.
 * @param {object} [options] `{ api? }`
 * @returns {Promise<boolean>} true on success
 */
export async function clearRecentSearches(options = {}) {
  try {
    await resolveApi(options).clearSearchHistory();
    return true;
  } catch {
    return false;
  }
}

/**
 * All bookmarks, newest first (backend order).
 * @param {object} [options] `{ api? }`
 * @returns {Promise<Array<object>>} Bookmark[]; never rejects
 */
export async function loadBookmarks(options = {}) {
  try {
    const list = await resolveApi(options).listBookmarks();
    return Array.isArray(list) ? list.filter((b) => b && b.url) : [];
  } catch {
    return [];
  }
}

/**
 * Bookmark a URL (bookmarks are keyed by URL in the contract).
 * @param {string} url
 * @param {object} [options] `{ api? }`
 * @returns {Promise<object>} the created Bookmark
 */
export async function addBookmarkFor(url, options = {}) {
  return resolveApi(options).addBookmark(normalizeUrl(url));
}

/**
 * Remove the bookmark for a URL.
 * @param {string} url
 * @param {object} [options] `{ api? }`
 * @returns {Promise<void>}
 */
export async function removeBookmarkFor(url, options = {}) {
  return resolveApi(options).removeBookmark(url);
}

/**
 * Whether `url` is currently bookmarked.
 * @param {string} url
 * @param {object} [options] `{ api? }`
 * @returns {Promise<boolean>}
 */
export async function isBookmarked(url, options = {}) {
  const bookmarks = await loadBookmarks(options);
  return bookmarks.some((b) => b.url === url);
}

// ---------------------------------------------------------------------------
// History section
// ---------------------------------------------------------------------------

/**
 * Mount the recent-searches section into `container`.
 *
 * Renders the queries most-recent first as clickable rows (click
 * re-runs the search via options.onSearch / a "snaptube:search"
 * event) plus a "Clear history" button that calls
 * api.clearSearchHistory() and empties the list.
 *
 * @param {HTMLElement} container
 * @param {object} [options] see module header
 * @returns {{ refresh: () => Promise<void>, destroy: () => void,
 *             element: HTMLElement }}
 */
export function initHistory(container, options = {}) {
  if (!container) throw new Error('initHistory: container element is required');
  const backend = resolveApi(options);
  const state = { searches: [], loading: false, error: '', destroyed: false };

  container.innerHTML = `
    <div class="hb-history">
      <p class="hb-error" data-role="error" role="alert" hidden></p>
      <div class="hb-history-list" data-role="list"></div>
      <div class="hb-history-actions">
        <button type="button" class="hb-btn hb-btn-danger" data-role="clear" disabled>
          Clear history
        </button>
      </div>
    </div>
  `;
  const el = {
    list: container.querySelector('[data-role="list"]'),
    clear: container.querySelector('[data-role="clear"]'),
    error: container.querySelector('[data-role="error"]'),
  };

  function setError(text) {
    state.error = text || '';
    el.error.textContent = state.error;
    el.error.hidden = !state.error;
  }

  function emitSearch(query) {
    if (typeof options.onSearch === 'function') {
      options.onSearch(query);
    }
    container.dispatchEvent(
      new CustomEvent('snaptube:search', { bubbles: true, detail: { query } }),
    );
  }

  function render() {
    el.clear.disabled = state.searches.length === 0 || state.loading;
    if (state.loading && state.searches.length === 0) {
      el.list.innerHTML = `<p class="hb-empty">Loading recent searches…</p>`;
      return;
    }
    if (state.searches.length === 0) {
      el.list.innerHTML = `<p class="hb-empty">No recent searches.</p>`;
      return;
    }
    el.list.innerHTML = `
      <ul class="hb-history-items">
        ${state.searches
          .map(
            (query) => `
          <li class="hb-history-item">
            <button type="button" class="hb-history-query" data-action="search"
                    data-query="${esc(query)}" title="${esc(query)}">
              <span class="hb-history-icon" aria-hidden="true">↺</span>
              <span class="hb-history-text">${esc(query)}</span>
            </button>
          </li>`,
          )
          .join('')}
      </ul>`;
  }

  async function refresh() {
    if (state.destroyed) return;
    state.loading = true;
    render();
    try {
      state.searches = await loadRecentSearches({ api: backend });
      setError('');
    } finally {
      state.loading = false;
      if (!state.destroyed) render();
    }
  }

  async function clearHistory() {
    setError('');
    try {
      await backend.clearSearchHistory();
      state.searches = [];
      render();
      container.dispatchEvent(
        new CustomEvent('snaptube:history-changed', { bubbles: true, detail: {} }),
      );
    } catch (err) {
      setError(`Could not clear history: ${err}`);
    }
  }

  function onListClick(event) {
    const btn = event.target.closest('[data-action="search"]');
    if (!btn) return;
    const query = btn.dataset.query;
    if (query) emitSearch(query);
  }

  function onExternalChange() {
    void refresh();
  }

  el.list.addEventListener('click', onListClick);
  el.clear.addEventListener('click', clearHistory);
  window.addEventListener('snaptube:history-changed', onExternalChange);

  function destroy() {
    state.destroyed = true;
    el.list.removeEventListener('click', onListClick);
    el.clear.removeEventListener('click', clearHistory);
    window.removeEventListener('snaptube:history-changed', onExternalChange);
    container.innerHTML = '';
  }

  render();
  void refresh();
  return { refresh, destroy, element: container };
}

// ---------------------------------------------------------------------------
// Bookmarks section
// ---------------------------------------------------------------------------

/**
 * Mount the bookmarks section into `container`.
 *
 * Renders an add-by-URL form (the contract's add_bookmark takes
 * only a URL; the backend fills in title/platform) and the list of
 * bookmarks, newest first, each with Open / Download / Remove.
 * Remove is keyed by URL, matching remove_bookmark(url).
 *
 * @param {HTMLElement} container
 * @param {object} [options] see module header
 * @returns {{ refresh: () => Promise<void>, destroy: () => void,
 *             element: HTMLElement,
 *             add: (url: string) => Promise<void> }}
 */
export function initBookmarks(container, options = {}) {
  if (!container) throw new Error('initBookmarks: container element is required');
  const backend = resolveApi(options);
  const state = { bookmarks: [], loading: false, error: '', status: '', destroyed: false };

  container.innerHTML = `
    <div class="hb-bookmarks">
      <form class="hb-add-form" data-role="add-form">
        <label class="hb-field">
          <span class="hb-field-label">Bookmark a URL</span>
          <input type="url" class="hb-input" data-role="add-url"
                 placeholder="https://youtube.com/watch?v=…"
                 autocomplete="off" spellcheck="false" required>
        </label>
        <button type="submit" class="hb-btn hb-btn-primary" data-role="add-btn">
          Add bookmark
        </button>
      </form>
      <p class="hb-status" data-role="status" role="status" aria-live="polite" hidden></p>
      <p class="hb-error" data-role="error" role="alert" hidden></p>
      <div class="hb-bookmark-list" data-role="list"></div>
    </div>
  `;
  const el = {
    form: container.querySelector('[data-role="add-form"]'),
    urlInput: container.querySelector('[data-role="add-url"]'),
    addBtn: container.querySelector('[data-role="add-btn"]'),
    status: container.querySelector('[data-role="status"]'),
    error: container.querySelector('[data-role="error"]'),
    list: container.querySelector('[data-role="list"]'),
  };

  function setStatus(text) {
    state.status = text || '';
    el.status.textContent = state.status;
    el.status.hidden = !state.status;
  }

  function setError(text) {
    state.error = text || '';
    el.error.textContent = state.error;
    el.error.hidden = !state.error;
  }

  function emitOpenUrl(url) {
    if (typeof options.onOpenUrl === 'function') options.onOpenUrl(url);
    container.dispatchEvent(
      new CustomEvent('snaptube:open-url', { bubbles: true, detail: { url } }),
    );
  }

  function requestDownload(bookmark) {
    if (typeof options.onDownload === 'function') {
      options.onDownload(bookmark.url, bookmarkTitle(bookmark));
      return Promise.resolve();
    }
    container.dispatchEvent(
      new CustomEvent('snaptube:download-url', {
        bubbles: true,
        detail: { url: bookmark.url, title: bookmarkTitle(bookmark) },
      }),
    );
    return backend.enqueueDownload(bookmark.url, options.preset || 'best', null);
  }

  function render() {
    el.addBtn.disabled = state.loading;
    if (state.loading && state.bookmarks.length === 0) {
      el.list.innerHTML = `<p class="hb-empty">Loading bookmarks…</p>`;
      return;
    }
    if (state.bookmarks.length === 0) {
      el.list.innerHTML = `<p class="hb-empty">No bookmarks yet. Add a URL above to save it here.</p>`;
      return;
    }
    el.list.innerHTML = state.bookmarks
      .map((bookmark) => {
        const site = bookmarkSite(bookmark);
        const added = formatTimestamp(bookmarkAddedAt(bookmark));
        return `
          <article class="hb-bookmark" data-bookmark-url="${esc(bookmark.url)}">
            <button type="button" class="hb-bookmark-main" data-action="open"
                    aria-label="Open ${esc(bookmarkTitle(bookmark))}">
              <span class="hb-bookmark-title">${esc(bookmarkTitle(bookmark))}</span>
              <span class="hb-bookmark-meta">
                ${site ? `<span class="hb-bookmark-site">${esc(site)}</span>` : ''}
                <span class="hb-bookmark-url">${esc(bookmark.url)}</span>
                ${added ? `<span class="hb-bookmark-added">Saved ${esc(added)}</span>` : ''}
              </span>
            </button>
            <button type="button" class="hb-btn" data-action="download">Download</button>
            <button type="button" class="hb-btn hb-btn-danger" data-action="remove"
                    aria-label="Remove bookmark ${esc(bookmarkTitle(bookmark))}">
              Remove
            </button>
          </article>`;
      })
      .join('');
  }

  async function refresh() {
    if (state.destroyed) return;
    state.loading = true;
    render();
    try {
      state.bookmarks = await loadBookmarks({ api: backend });
      setError('');
    } finally {
      state.loading = false;
      if (!state.destroyed) render();
    }
  }

  /** Add a bookmark for `rawUrl`, then re-render. Never rejects. */
  async function add(rawUrl) {
    const url = normalizeUrl(rawUrl);
    if (!url) return;
    setError('');
    setStatus('');
    try {
      await backend.addBookmark(url);
      setStatus(`Bookmarked ${url}.`);
      await refresh();
      container.dispatchEvent(
        new CustomEvent('snaptube:bookmarks-changed', { bubbles: true, detail: { url } }),
      );
    } catch (err) {
      setError(`Could not add bookmark: ${err}`);
    }
  }

  async function onAddSubmit(event) {
    event.preventDefault();
    const url = el.urlInput.value.trim();
    if (!url) return;
    await add(url);
    if (!state.error) el.urlInput.value = '';
  }

  async function remove(url) {
    setError('');
    try {
      await backend.removeBookmark(url);
      state.bookmarks = state.bookmarks.filter((b) => b.url !== url);
      render();
      setStatus('Bookmark removed.');
      container.dispatchEvent(
        new CustomEvent('snaptube:bookmarks-changed', { bubbles: true, detail: { url } }),
      );
    } catch (err) {
      setError(`Could not remove bookmark: ${err}`);
    }
  }

  function onListClick(event) {
    const actionEl = event.target.closest('[data-action]');
    if (!actionEl) return;
    const row = actionEl.closest('[data-bookmark-url]');
    if (!row) return;
    const url = row.dataset.bookmarkUrl;
    const bookmark = state.bookmarks.find((b) => b.url === url) || { url };
    const action = actionEl.dataset.action;
    if (action === 'open') {
      emitOpenUrl(url);
    } else if (action === 'remove') {
      void remove(url);
    } else if (action === 'download') {
      requestDownload(bookmark)
        .then(() => setStatus(`Queued download for ${bookmarkTitle(bookmark)}.`))
        .catch((err) => setError(`Could not queue download: ${err}`));
    }
  }

  function onExternalChange() {
    void refresh();
  }

  el.form.addEventListener('submit', onAddSubmit);
  el.list.addEventListener('click', onListClick);
  window.addEventListener('snaptube:bookmarks-changed', onExternalChange);

  function destroy() {
    state.destroyed = true;
    el.form.removeEventListener('submit', onAddSubmit);
    el.list.removeEventListener('click', onListClick);
    window.removeEventListener('snaptube:bookmarks-changed', onExternalChange);
    container.innerHTML = '';
  }

  render();
  void refresh();
  return { refresh, destroy, element: container, add };
}

// ---------------------------------------------------------------------------
// Combined mount + the entry-point shapes subs.js recognises
// ---------------------------------------------------------------------------

/**
 * Mount BOTH sections (primary entry point; used by subs.js).
 *
 * @param {object} args
 * @param {HTMLElement} args.bookmarksEl container for the bookmarks section
 * @param {HTMLElement} args.historyEl container for the history section
 * @param {HTMLElement} [args.bookmarksContainer] alias of bookmarksEl
 * @param {HTMLElement} [args.historyContainer] alias of historyEl
 * @param {object} [args] remaining fields are the shared mount options
 * @returns {{ refresh: () => Promise<void>, destroy: () => void,
 *             bookmarks: object, history: object }}
 */
export function mountHistoryBookmarks(args = {}) {
  const bookmarksEl = args.bookmarksEl || args.bookmarksContainer;
  const historyEl = args.historyEl || args.historyContainer;
  if (!bookmarksEl) throw new Error('mountHistoryBookmarks: bookmarksEl is required');
  if (!historyEl) throw new Error('mountHistoryBookmarks: historyEl is required');
  const { bookmarksContainer, historyContainer, ...options } = args;
  void bookmarksContainer;
  void historyContainer;
  const bookmarks = initBookmarks(bookmarksEl, options);
  const history = initHistory(historyEl, options);
  return {
    bookmarks,
    history,
    async refresh() {
      await Promise.all([bookmarks.refresh(), history.refresh()]);
    },
    destroy() {
      bookmarks.destroy();
      history.destroy();
    },
  };
}

/** subs.js-recognised alias: render the bookmarks section. */
export const renderBookmarks = initBookmarks;
/** subs.js-recognised alias: render the history section. */
export const renderHistory = initHistory;
/** subs.js-recognised alias: mount the bookmarks section. */
export const mountBookmarks = initBookmarks;
/** subs.js-recognised alias: mount the history section. */
export const mountHistory = initHistory;
/** Convenience alias matching the other panels' naming. */
export const initHistoryBookmarks = mountHistoryBookmarks;

/**
 * subs.js-recognised factory shape: build a detached bookmarks
 * section element. The mount handle is attached as
 * `element._hbHandle` so the caller can refresh/destroy it.
 * @param {object} [options] see module header
 * @returns {HTMLElement}
 */
export function createBookmarksSection(options = {}) {
  const element = document.createElement('div');
  element.className = 'hb-section hb-bookmarks-section';
  element._hbHandle = initBookmarks(element, options);
  return element;
}

/**
 * subs.js-recognised factory shape: build a detached history
 * section element. Handle attached as `element._hbHandle`.
 * @param {object} [options] see module header
 * @returns {HTMLElement}
 */
export function createHistorySection(options = {}) {
  const element = document.createElement('div');
  element.className = 'hb-section hb-history-section';
  element._hbHandle = initHistory(element, options);
  return element;
}

export default mountHistoryBookmarks;
