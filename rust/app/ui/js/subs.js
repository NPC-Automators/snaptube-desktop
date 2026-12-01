// subs.js — Sub sub-tab panel (Download tab → "Sub").
//
// Port of the Kotlin `SubscriptionsSubTabContent` in
// ui/download/DownloadTabScreen.kt, extended per the rewrite brief:
//
//   - subscriptions list (channel chips/cards, one removable per row)
//   - add a subscription by channel (or playlist) URL
//   - "Check updates" — asks the backend to poll every subscription
//     (`check_subscriptions`) and shows the new items per channel
//   - batch download — enqueue every new item (or one channel's new
//     items) in one click, using the panel's preset selector
//   - bookmarks + search-history sections, delegated to the sibling
//     module js/history_bookmarks.js (loaded lazily; if that module
//     is unavailable this panel falls back to a minimal built-in
//     rendering driven by the same api.js wrappers, so the Sub panel
//     never breaks)
//
// Vanilla ES module, no framework, no CDN. Backend access goes ONLY
// through js/api.js (`api.*`), per rust/CONTRACT.md. The panel mounts
// into #subscriptions-container inside the #subtab-sub panel (see
// index.html) and is initialised by js/main.js:
//
//   import { initSubsPanel } from './subs.js';
//   const subs = initSubsPanel(document.getElementById('subscriptions-container'), {
//     onDownload(url, title) { ... },   // optional; defaults to enqueue
//     onPlay(item, items) { ... },      // optional
//     onOpenUrl(url) { ... },           // optional (bookmarks/history)
//   });
//   subs.refresh();                     // re-load everything
//   subs.destroy();                     // tear down listeners
//
// Backend shapes (contract, serde camelCase):
//   Subscription  { id, channelUrl, title, platform,
//                   lastCheckedAt, lastSeenVideoId }
//   ChannelUpdate { subscriptionId, newItems: MediaItem[] }
//   MediaItem     { id, url, title, platform, durationSecs,
//                   thumbnail, uploader, kind, viewCount, isLive }
//   Bookmark      { url, title, platform, addedAt }

import { api } from './api.js';

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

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
 * Format a backend timestamp for display. The db stores unix seconds,
 * but tolerate milliseconds (and ISO strings) defensively.
 * Returns '' for missing/zero values ("never checked").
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
  return date.toLocaleString(undefined, {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
}

/** Format a duration in seconds as H:MM:SS / M:SS ('' when unknown). */
function formatDuration(secs) {
  if (secs == null || !Number.isFinite(secs) || secs <= 0) return '';
  const total = Math.round(secs);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const mm = h > 0 ? String(m).padStart(2, '0') : String(m);
  const ss = String(s).padStart(2, '0');
  return h > 0 ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
}

/** Compact view counts: 1234 -> "1.2K", 3_400_000 -> "3.4M". */
function formatCount(n) {
  if (n == null || !Number.isFinite(n)) return '';
  if (n < 1000) return String(n);
  if (n < 1_000_000) return `${(n / 1000).toFixed(1).replace(/\.0$/, '')}K`;
  if (n < 1_000_000_000) return `${(n / 1_000_000).toFixed(1).replace(/\.0$/, '')}M`;
  return `${(n / 1_000_000_000).toFixed(1).replace(/\.0$/, '')}B`;
}

/** Title shown for a subscription row (backend title, else the URL). */
function subTitle(sub) {
  return sub.title && sub.title.trim() ? sub.title : sub.channelUrl;
}

/** Presets offered by the batch-download selector (contract PresetKind). */
const PRESETS = [
  { kind: 'best', label: 'Best quality' },
  { kind: 'high720', label: 'HD 720p' },
  { kind: 'fast360', label: 'Fast 360p' },
  { kind: 'classicMp3', label: 'MP3 (classic)' },
  { kind: 'fastAudio', label: 'Audio (fast)' },
];

// ---------------------------------------------------------------------------
// Panel
// ---------------------------------------------------------------------------

/**
 * Initialise the Sub panel inside `container`.
 *
 * @param {HTMLElement} container typically #subscriptions-container
 * @param {object} [options]
 * @param {(url: string, title: string) => void} [options.onDownload]
 *        Called when the user downloads a single new item. Default:
 *        enqueue it with the panel's selected preset via api.js.
 * @param {(item: object, items: object[]) => void} [options.onPlay]
 *        Called when a new item's Play button is clicked. When absent,
 *        Play buttons are not rendered.
 * @param {(url: string) => void} [options.onOpenUrl]
 *        Forwarded to the bookmarks/history sections (open a saved URL
 *        in the Download flow). Also re-emitted as a bubbling
 *        `snaptube:open-url` CustomEvent on the container.
 * @returns {{ refresh: () => Promise<void>, destroy: () => void,
 *             element: HTMLElement }}
 */
export function initSubsPanel(container, options = {}) {
  if (!container) throw new Error('initSubsPanel: container element is required');

  const state = {
    subscriptions: [],
    /** @type {Array<{subscriptionId: string, newItems: object[]}>} */
    updates: [],
    selectedSubId: null,
    loading: false,
    checking: false,
    batchRunning: false,
    error: '',
    status: '',
    destroyed: false,
    delegatedSections: false,
  };

  container.innerHTML = `
    <div class="subs-panel">
      <form class="subs-add-form" data-role="add-form">
        <label class="subs-field subs-field-url">
          <span class="subs-field-label">Channel or playlist URL</span>
          <input type="url" class="subs-input" data-role="add-url"
                 placeholder="https://youtube.com/@channel"
                 autocomplete="off" spellcheck="false" required>
        </label>
        <button type="submit" class="subs-btn subs-btn-primary" data-role="add-btn">
          Subscribe
        </button>
        <button type="button" class="subs-btn" data-role="check-btn">
          Check updates
        </button>
        <label class="subs-field subs-field-preset">
          <span class="subs-field-label">Batch preset</span>
          <select class="subs-select" data-role="preset">
            ${PRESETS.map((p) => `<option value="${esc(p.kind)}">${esc(p.label)}</option>`).join('')}
          </select>
        </label>
      </form>

      <p class="subs-status" data-role="status" role="status" aria-live="polite" hidden></p>
      <p class="subs-error" data-role="error" role="alert" hidden></p>

      <section class="subs-section" data-role="subs-section" aria-label="Subscriptions">
        <h3 class="subs-section-title">Subscriptions</h3>
        <div class="subs-list" data-role="subs-list"></div>
      </section>

      <section class="subs-section" data-role="updates-section" aria-label="New from subscriptions" hidden>
        <div class="subs-section-head">
          <h3 class="subs-section-title">New from your subscriptions</h3>
          <button type="button" class="subs-btn subs-btn-primary" data-role="batch-all-btn">
            Download all new
          </button>
        </div>
        <div class="subs-updates" data-role="updates"></div>
      </section>

      <section class="subs-section" data-role="bookmarks-section" aria-label="Bookmarks">
        <h3 class="subs-section-title">Bookmarks</h3>
        <div class="subs-bookmarks" data-role="bookmarks"></div>
      </section>

      <section class="subs-section" data-role="history-section" aria-label="Search history">
        <h3 class="subs-section-title">History</h3>
        <div class="subs-history" data-role="history"></div>
      </section>
    </div>
  `;

  const el = {
    form: container.querySelector('[data-role="add-form"]'),
    urlInput: container.querySelector('[data-role="add-url"]'),
    addBtn: container.querySelector('[data-role="add-btn"]'),
    checkBtn: container.querySelector('[data-role="check-btn"]'),
    preset: container.querySelector('[data-role="preset"]'),
    status: container.querySelector('[data-role="status"]'),
    error: container.querySelector('[data-role="error"]'),
    subsList: container.querySelector('[data-role="subs-list"]'),
    updatesSection: container.querySelector('[data-role="updates-section"]'),
    updates: container.querySelector('[data-role="updates"]'),
    batchAllBtn: container.querySelector('[data-role="batch-all-btn"]'),
    bookmarks: container.querySelector('[data-role="bookmarks"]'),
    history: container.querySelector('[data-role="history"]'),
  };

  // ------------------------------------------------------------- status UI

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

  function syncBusy() {
    const busy = state.loading || state.checking || state.batchRunning;
    el.addBtn.disabled = busy;
    el.checkBtn.disabled = busy;
    el.checkBtn.textContent = state.checking ? 'Checking…' : 'Check updates';
    el.batchAllBtn.disabled = busy;
    el.batchAllBtn.textContent = state.batchRunning ? 'Downloading…' : 'Download all new';
    el.preset.disabled = state.batchRunning;
  }

  // -------------------------------------------------------- subscriptions

  function renderSubscriptions() {
    if (state.subscriptions.length === 0) {
      el.subsList.innerHTML = `
        <p class="subs-empty">
          Add a channel or playlist URL above to follow updates.
        </p>`;
      return;
    }
    el.subsList.innerHTML = state.subscriptions
      .map((sub) => {
        const checked = formatTimestamp(sub.lastCheckedAt);
        const selected = sub.id === state.selectedSubId;
        return `
          <article class="subs-item${selected ? ' is-selected' : ''}" data-sub-id="${esc(sub.id)}">
            <button type="button" class="subs-item-main" data-action="select"
                    aria-pressed="${selected ? 'true' : 'false'}">
              <span class="subs-item-title">${esc(subTitle(sub))}</span>
              <span class="subs-item-meta">
                ${sub.platform ? `<span class="subs-item-platform">${esc(sub.platform)}</span>` : ''}
                <span class="subs-item-url">${esc(sub.channelUrl)}</span>
                <span class="subs-item-checked">${checked ? `Last checked ${esc(checked)}` : 'Never checked'}</span>
              </span>
            </button>
            <button type="button" class="subs-btn subs-btn-danger" data-action="remove"
                    aria-label="Unsubscribe from ${esc(subTitle(sub))}">
              Unsubscribe
            </button>
          </article>`;
      })
      .join('');
  }

  async function loadSubscriptions() {
    state.loading = true;
    syncBusy();
    try {
      state.subscriptions = (await api.listSubscriptions()) || [];
      if (
        state.selectedSubId &&
        !state.subscriptions.some((s) => s.id === state.selectedSubId)
      ) {
        state.selectedSubId = null;
      }
      if (!state.selectedSubId && state.subscriptions.length > 0) {
        state.selectedSubId = state.subscriptions[0].id;
      }
      renderSubscriptions();
    } catch (err) {
      setError(`Could not load subscriptions: ${err}`);
    } finally {
      state.loading = false;
      syncBusy();
    }
  }

  async function addSubscription(event) {
    event.preventDefault();
    const url = el.urlInput.value.trim();
    if (!url) return;
    setError('');
    setStatus('');
    state.loading = true;
    syncBusy();
    try {
      const created = await api.addSubscription(url);
      el.urlInput.value = '';
      if (created && created.id) state.selectedSubId = created.id;
      await loadSubscriptions();
      setStatus(`Subscribed to ${created ? subTitle(created) : url}.`);
    } catch (err) {
      setError(`Could not subscribe: ${err}`);
    } finally {
      state.loading = false;
      syncBusy();
    }
  }

  async function removeSubscription(id) {
    const sub = state.subscriptions.find((s) => s.id === id);
    setError('');
    try {
      await api.removeSubscription(id);
      state.updates = state.updates.filter((u) => u.subscriptionId !== id);
      if (state.selectedSubId === id) state.selectedSubId = null;
      await loadSubscriptions();
      renderUpdates();
      setStatus(sub ? `Unsubscribed from ${subTitle(sub)}.` : 'Unsubscribed.');
    } catch (err) {
      setError(`Could not unsubscribe: ${err}`);
    }
  }

  // -------------------------------------------------------------- updates

  /** New items across all updates, de-duplicated by item id/url. */
  function allNewItems() {
    const seen = new Set();
    const items = [];
    for (const update of state.updates) {
      for (const item of update.newItems || []) {
        const key = item.id || item.url;
        if (!key || seen.has(key)) continue;
        seen.add(key);
        items.push(item);
      }
    }
    return items;
  }

  function newItemCount() {
    return allNewItems().length;
  }

  function renderUpdates() {
    const groups = state.updates.filter((u) => (u.newItems || []).length > 0);
    if (groups.length === 0) {
      el.updatesSection.hidden = true;
      el.updates.innerHTML = '';
      return;
    }
    el.updatesSection.hidden = false;
    el.updates.innerHTML = groups
      .map((update) => {
        const sub = state.subscriptions.find((s) => s.id === update.subscriptionId);
        const name = sub ? subTitle(sub) : 'Subscription';
        const items = (update.newItems || [])
          .map((item) => {
            const duration = formatDuration(item.durationSecs);
            const views = formatCount(item.viewCount);
            const meta = [
              item.uploader ? esc(item.uploader) : '',
              duration ? esc(duration) : '',
              views ? `${esc(views)} views` : '',
              item.isLive ? 'LIVE' : '',
            ]
              .filter(Boolean)
              .join(' · ');
            return `
              <article class="subs-update-item" data-item-url="${esc(item.url)}">
                ${item.thumbnail ? `<img class="subs-update-thumb" src="${esc(item.thumbnail)}" alt="" loading="lazy">` : ''}
                <div class="subs-update-body">
                  <span class="subs-update-title">${esc(item.title || item.url)}</span>
                  ${meta ? `<span class="subs-update-meta">${meta}</span>` : ''}
                </div>
                ${options.onPlay ? `<button type="button" class="subs-btn" data-action="play">Play</button>` : ''}
                <button type="button" class="subs-btn" data-action="download-one">Download</button>
                <button type="button" class="subs-btn" data-action="bookmark-one">Bookmark</button>
              </article>`;
          })
          .join('');
        return `
          <div class="subs-update-group" data-sub-id="${esc(update.subscriptionId)}">
            <div class="subs-update-group-head">
              <h4 class="subs-update-group-title">${esc(name)}</h4>
              <span class="subs-update-count">${(update.newItems || []).length} new</span>
              <button type="button" class="subs-btn" data-action="download-group">
                Download new from this channel
              </button>
            </div>
            <div class="subs-update-items">${items}</div>
          </div>`;
      })
      .join('');
  }

  async function checkUpdates() {
    if (state.subscriptions.length === 0) {
      setStatus('Subscribe to a channel first, then check for updates.');
      return;
    }
    setError('');
    setStatus('Checking subscriptions for new items…');
    state.checking = true;
    syncBusy();
    try {
      state.updates = (await api.checkSubscriptions()) || [];
      // The backend stamps last_checked_at during the check; reload so
      // the "Last checked" labels reflect it.
      state.subscriptions = (await api.listSubscriptions()) || state.subscriptions;
      renderSubscriptions();
      renderUpdates();
      const count = newItemCount();
      setStatus(
        count > 0
          ? `${count} new item${count === 1 ? '' : 's'} found.`
          : 'No new items — every subscription is up to date.',
      );
    } catch (err) {
      setError(`Could not check subscriptions: ${err}`);
      setStatus('');
    } finally {
      state.checking = false;
      syncBusy();
    }
  }

  // ------------------------------------------------------- batch download

  function requestDownload(item) {
    if (typeof options.onDownload === 'function') {
      options.onDownload(item.url, item.title || item.url);
      return Promise.resolve();
    }
    return api.enqueueDownload(item.url, el.preset.value, null);
  }

  /**
   * Enqueue `items` one by one (the backend manager enforces the
   * concurrency limit), reporting progress in the status line.
   * Resolves with { ok, failed } counts; never rejects.
   */
  async function batchDownload(items, label) {
    if (state.batchRunning || items.length === 0) return { ok: 0, failed: 0 };
    setError('');
    state.batchRunning = true;
    syncBusy();
    let ok = 0;
    let failed = 0;
    for (let i = 0; i < items.length; i += 1) {
      if (state.destroyed) break;
      setStatus(`Queueing ${label}: ${i + 1} / ${items.length}…`);
      try {
        // eslint-disable-next-line no-await-in-loop -- sequential on purpose:
        // keeps queue order identical to the on-screen list order.
        await requestDownload(items[i]);
        ok += 1;
      } catch {
        failed += 1;
      }
    }
    state.batchRunning = false;
    syncBusy();
    setStatus(
      failed === 0
        ? `Queued ${ok} download${ok === 1 ? '' : 's'} (${label}).`
        : `Queued ${ok} of ${items.length} (${label}); ${failed} failed.`,
    );
    return { ok, failed };
  }

  // ------------------------------------------- bookmarks + history sections

  function emitOpenUrl(url) {
    if (typeof options.onOpenUrl === 'function') options.onOpenUrl(url);
    container.dispatchEvent(
      new CustomEvent('snaptube:open-url', { bubbles: true, detail: { url } }),
    );
  }

  /**
   * Delegate the bookmarks + history sections to history_bookmarks.js.
   * The sibling module may expose any of the conventional shapes:
   *   renderBookmarks(el, opts) / renderHistory(el, opts)
   *   mountBookmarks(el, opts)  / mountHistory(el, opts)
   *   initBookmarks(el, opts)   / initHistory(el, opts)
   *   createBookmarksSection(opts) / createHistorySection(opts) -> Element
   *   mountHistoryBookmarks({ bookmarksEl, historyEl, ...opts })
   * Returns true when delegation succeeded for both sections.
   */
  async function delegateSections() {
    let mod;
    try {
      mod = await import('./history_bookmarks.js');
    } catch {
      return false;
    }
    if (state.destroyed || !mod) return false;
    const opts = {
      api,
      onOpenUrl: emitOpenUrl,
      onDownload: (url, title) => requestDownload({ url, title }),
    };
    try {
      if (typeof mod.mountHistoryBookmarks === 'function') {
        await mod.mountHistoryBookmarks({
          bookmarksEl: el.bookmarks,
          historyEl: el.history,
          bookmarksContainer: el.bookmarks,
          historyContainer: el.history,
          ...opts,
        });
        return true;
      }
      const pick = (names) => names.map((n) => mod[n]).find((f) => typeof f === 'function');
      const renderBookmarks = pick(['renderBookmarks', 'mountBookmarks', 'initBookmarks']);
      const renderHistory = pick(['renderHistory', 'mountHistory', 'initHistory']);
      if (renderBookmarks && renderHistory) {
        await renderBookmarks(el.bookmarks, opts);
        await renderHistory(el.history, opts);
        return true;
      }
      const createBookmarks = pick(['createBookmarksSection']);
      const createHistory = pick(['createHistorySection']);
      if (createBookmarks && createHistory) {
        const b = await createBookmarks(opts);
        const h = await createHistory(opts);
        if (b instanceof Element) el.bookmarks.replaceChildren(b);
        if (h instanceof Element) el.history.replaceChildren(h);
        return true;
      }
    } catch {
      return false;
    }
    return false;
  }

  // Fallback sections, used only when history_bookmarks.js is missing
  // or does not expose a recognised entry point. Same api.js wrappers,
  // deliberately minimal.

  async function renderFallbackBookmarks() {
    try {
      const bookmarks = (await api.listBookmarks()) || [];
      if (bookmarks.length === 0) {
        el.bookmarks.innerHTML = `<p class="subs-empty">No bookmarks yet.</p>`;
        return;
      }
      el.bookmarks.innerHTML = bookmarks
        .map((bm) => {
          const added = formatTimestamp(bm.addedAt);
          return `
            <article class="subs-bookmark" data-bookmark-url="${esc(bm.url)}">
              <button type="button" class="subs-item-main" data-action="open-bookmark">
                <span class="subs-item-title">${esc(bm.title || bm.url)}</span>
                <span class="subs-item-meta">
                  ${bm.platform ? `<span class="subs-item-platform">${esc(bm.platform)}</span>` : ''}
                  <span class="subs-item-url">${esc(bm.url)}</span>
                  ${added ? `<span class="subs-item-checked">Saved ${esc(added)}</span>` : ''}
                </span>
              </button>
              <button type="button" class="subs-btn" data-action="download-bookmark">Download</button>
              <button type="button" class="subs-btn subs-btn-danger" data-action="remove-bookmark">Remove</button>
            </article>`;
        })
        .join('');
    } catch (err) {
      el.bookmarks.innerHTML = `<p class="subs-error">Could not load bookmarks: ${esc(err)}</p>`;
    }
  }

  async function renderFallbackHistory() {
    try {
      const searches = (await api.recentSearches()) || [];
      if (searches.length === 0) {
        el.history.innerHTML = `<p class="subs-empty">No recent searches.</p>`;
        return;
      }
      el.history.innerHTML = `
        <ul class="subs-history-list">
          ${searches.map((q) => `<li class="subs-history-item">${esc(q)}</li>`).join('')}
        </ul>
        <button type="button" class="subs-btn" data-action="clear-history">Clear history</button>`;
    } catch (err) {
      el.history.innerHTML = `<p class="subs-error">Could not load history: ${esc(err)}</p>`;
    }
  }

  async function loadSections() {
    if (!state.delegatedSections) {
      state.delegatedSections = await delegateSections();
    }
    if (!state.delegatedSections && !state.destroyed) {
      await Promise.all([renderFallbackBookmarks(), renderFallbackHistory()]);
    }
  }

  async function bookmarkUrl(url, title) {
    setError('');
    try {
      await api.addBookmark(url);
      setStatus(`Bookmarked ${title || url}.`);
      if (!state.delegatedSections) await renderFallbackBookmarks();
    } catch (err) {
      setError(`Could not bookmark: ${err}`);
    }
  }

  // ------------------------------------------------------------ event wiring

  function onSubsListClick(event) {
    const itemEl = event.target.closest('[data-sub-id]');
    if (!itemEl) return;
    const id = itemEl.dataset.subId;
    const actionEl = event.target.closest('[data-action]');
    const action = actionEl ? actionEl.dataset.action : null;
    if (action === 'remove') {
      removeSubscription(id);
    } else if (action === 'select') {
      state.selectedSubId = id;
      renderSubscriptions();
    }
  }

  function findUpdateItem(url) {
    for (const update of state.updates) {
      const found = (update.newItems || []).find((i) => i.url === url);
      if (found) return found;
    }
    return null;
  }

  function onUpdatesClick(event) {
    const actionEl = event.target.closest('[data-action]');
    if (!actionEl) return;
    const action = actionEl.dataset.action;

    if (action === 'download-group') {
      const groupEl = actionEl.closest('[data-sub-id]');
      const update = state.updates.find((u) => u.subscriptionId === groupEl?.dataset.subId);
      if (update) {
        const sub = state.subscriptions.find((s) => s.id === update.subscriptionId);
        batchDownload(update.newItems || [], sub ? subTitle(sub) : 'channel');
      }
      return;
    }

    const itemEl = actionEl.closest('[data-item-url]');
    if (!itemEl) return;
    const item = findUpdateItem(itemEl.dataset.itemUrl);
    if (!item) return;
    if (action === 'download-one') {
      batchDownload([item], item.title || 'item');
    } else if (action === 'play' && typeof options.onPlay === 'function') {
      options.onPlay(item, allNewItems());
    } else if (action === 'bookmark-one') {
      bookmarkUrl(item.url, item.title);
    }
  }

  function onSectionsClick(event) {
    // Only active for the fallback sections; the delegated module owns
    // its own listeners when history_bookmarks.js rendered the content.
    if (state.delegatedSections) return;
    const actionEl = event.target.closest('[data-action]');
    if (!actionEl) return;
    const action = actionEl.dataset.action;
    if (action === 'clear-history') {
      api
        .clearSearchHistory()
        .then(() => renderFallbackHistory())
        .catch((err) => setError(`Could not clear history: ${err}`));
      return;
    }
    const bmEl = actionEl.closest('[data-bookmark-url]');
    if (!bmEl) return;
    const url = bmEl.dataset.bookmarkUrl;
    if (action === 'open-bookmark') {
      emitOpenUrl(url);
    } else if (action === 'download-bookmark') {
      batchDownload([{ url, title: url }], 'bookmark');
    } else if (action === 'remove-bookmark') {
      api
        .removeBookmark(url)
        .then(() => renderFallbackBookmarks())
        .catch((err) => setError(`Could not remove bookmark: ${err}`));
    }
  }

  function onBatchAllClick() {
    batchDownload(allNewItems(), 'all subscriptions');
  }

  el.form.addEventListener('submit', addSubscription);
  el.checkBtn.addEventListener('click', checkUpdates);
  el.batchAllBtn.addEventListener('click', onBatchAllClick);
  el.subsList.addEventListener('click', onSubsListClick);
  el.updates.addEventListener('click', onUpdatesClick);
  el.bookmarks.addEventListener('click', onSectionsClick);
  el.history.addEventListener('click', onSectionsClick);

  // ---------------------------------------------------------------- public

  /** Reload subscriptions and the bookmarks/history sections. */
  async function refresh() {
    setError('');
    await Promise.all([loadSubscriptions(), loadSections()]);
    renderUpdates();
  }

  /** Remove every listener this panel registered and clear its DOM. */
  function destroy() {
    state.destroyed = true;
    el.form.removeEventListener('submit', addSubscription);
    el.checkBtn.removeEventListener('click', checkUpdates);
    el.batchAllBtn.removeEventListener('click', onBatchAllClick);
    el.subsList.removeEventListener('click', onSubsListClick);
    el.updates.removeEventListener('click', onUpdatesClick);
    el.bookmarks.removeEventListener('click', onSectionsClick);
    el.history.removeEventListener('click', onSectionsClick);
    container.innerHTML = '';
  }

  // Initial paint: static skeleton first, data right behind it.
  renderSubscriptions();
  syncBusy();
  refresh();

  return { refresh, destroy, element: container };
}

/** Convenience alias matching the naming used by the other panels. */
export const mountSubsPanel = initSubsPanel;

/** Convenience alias: render the Sub panel into a container. */
export const renderSubsPanel = initSubsPanel;

export default initSubsPanel;
