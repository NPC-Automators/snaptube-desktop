// youtube_feed.js — YouTube sub-tab panel (Download tab).
//
// Vanilla ES module, no framework, no CDN. Port of the Kotlin
// `YouTubeSubTabContent` in DownloadTabScreen.kt:
//
//   * a horizontally scrollable row of category chips
//     (Trending / Music / Gaming / News / Tech / Bangla — the
//     FeedCategory set from rust/CONTRACT.md `feed_model.rs`),
//   * a refresh button that force-reloads the selected category,
//   * a responsive grid of video feed cards, each with a 16:9
//     thumbnail, a LIVE or duration badge, the channel initial
//     avatar, title, "uploader • views" meta line, a quick-play
//     button, an audio-only button and a download button,
//   * loading / error (with Retry) / empty states, and a
//     per-category in-memory cache like the Kotlin `feedCache`
//     (a plain re-select does not refetch; refresh does).
//
// All backend access goes through js/api.js (`api.categoryFeed`),
// per the contract: JS modules talk to Tauri only via api.js.
//
// Inter-module wiring (no direct imports of sibling panels):
//   * Quick play: calls `options.onPlay(item, queue, audioOnly)`
//     when the host (main.js) supplies it; otherwise dispatches a
//     bubbling `snaptube:play-request` CustomEvent with
//     `detail = { item, queue, audioOnly }` and activates the
//     Play main tab (`#tab-btn-play`) so the player module can
//     take over — "quick play opens the Play tab player".
//   * Download: calls `options.onDownload(item)` when supplied
//     (the host opens the format sheet, as the Kotlin
//     `onRequestDownload(url, title)` did); otherwise dispatches
//     a bubbling `snaptube:download-request` CustomEvent with
//     `detail = { item, url, title }`.
//
// MediaItem shape (core model.rs, serde camelCase):
//   { id, url, title, platform, durationSecs, thumbnail,
//     uploader, kind, viewCount, isLive }

import { api } from './api.js';

/** Feed categories in display order: value sent to the backend + chip label. */
export const FEED_CATEGORIES = Object.freeze([
  Object.freeze({ value: 'trending', label: 'Trending' }),
  Object.freeze({ value: 'music', label: 'Music' }),
  Object.freeze({ value: 'gaming', label: 'Gaming' }),
  Object.freeze({ value: 'news', label: 'News' }),
  Object.freeze({ value: 'tech', label: 'Tech' }),
  Object.freeze({ value: 'bangla', label: 'Bangla' }),
]);

const DEFAULT_CATEGORY = FEED_CATEGORIES[0].value;

// ---------------------------------------------------------------------------
// Small pure formatting helpers (mirror core format_utils.rs /
// Kotlin FormatUtils: durations as H:MM:SS or M:SS, counts as 1.2K / 3.4M).
// ---------------------------------------------------------------------------

/** Format a duration in seconds as `H:MM:SS` or `M:SS`; '' when unknown. */
export function formatDuration(secs) {
  const total = Number(secs);
  if (!Number.isFinite(total) || total <= 0) return '';
  const whole = Math.floor(total);
  const seconds = whole % 60;
  const minutes = Math.floor(whole / 60) % 60;
  const hours = Math.floor(whole / 3600);
  const ss = String(seconds).padStart(2, '0');
  if (hours > 0) return `${hours}:${String(minutes).padStart(2, '0')}:${ss}`;
  return `${Math.floor(whole / 60)}:${ss}`;
}

/** Format a view count compactly: 999, 1.2K, 3.4M, 1.0B. */
export function formatCount(n) {
  const value = Number(n);
  if (!Number.isFinite(value) || value <= 0) return '';
  if (value < 1000) return String(Math.floor(value));
  const units = [
    [1e9, 'B'],
    [1e6, 'M'],
    [1e3, 'K'],
  ];
  for (const [divisor, suffix] of units) {
    if (value >= divisor) return `${(value / divisor).toFixed(1)}${suffix}`;
  }
  return String(Math.floor(value));
}

/** "1.2M views" label for a count, or '' when the count is unknown. */
function viewsLabel(viewCount) {
  const text = formatCount(viewCount);
  return text ? `${text} views` : '';
}

// MediaItem field accessors. The Rust model is authoritative
// (`thumbnail`, `uploader`, `durationSecs`); the Kotlin-era names
// are accepted as fallbacks so older payloads still render.
function itemThumbnail(item) {
  return item?.thumbnail || item?.thumbnailUrl || '';
}
function itemUploader(item) {
  return item?.uploader || item?.channelName || '';
}
function itemDuration(item) {
  return item?.durationSecs ?? item?.durationSec ?? 0;
}

// ---------------------------------------------------------------------------
// Panel state
// ---------------------------------------------------------------------------

const state = {
  /** @type {HTMLElement | null} */
  root: null,
  /** @type {{onPlay: Function|null, onDownload: Function|null}} */
  handlers: { onPlay: null, onDownload: null },
  selectedCategory: DEFAULT_CATEGORY,
  /** Per-category cache of the last successful feed (Kotlin feedCache). */
  cache: new Map(),
  /** Items currently shown, used as the quick-play queue. */
  currentItems: [],
  loading: false,
  error: '',
  /** Monotonic token so a slow earlier request cannot overwrite a newer one. */
  requestSeq: 0,
  elements: null,
};

// ---------------------------------------------------------------------------
// DOM construction (item data is only ever assigned via textContent /
// properties, never interpolated into HTML, so feed titles cannot inject
// markup).
// ---------------------------------------------------------------------------

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text != null) node.textContent = text;
  return node;
}

function buildSkeleton(root) {
  root.replaceChildren();
  root.classList.add('youtube-feed');

  const toolbar = el('div', 'youtube-feed-toolbar');

  const chips = el('div', 'youtube-feed-chips');
  chips.setAttribute('role', 'tablist');
  chips.setAttribute('aria-label', 'YouTube categories');
  for (const category of FEED_CATEGORIES) {
    const chip = el('button', 'feed-chip', category.label);
    chip.type = 'button';
    chip.dataset.category = category.value;
    chip.setAttribute('role', 'tab');
    chip.addEventListener('click', () => {
      void selectCategory(category.value);
    });
    chips.appendChild(chip);
  }

  const refresh = el('button', 'feed-refresh-btn', '↻');
  refresh.type = 'button';
  refresh.title = 'Refresh feed';
  refresh.setAttribute('aria-label', 'Refresh feed');
  refresh.addEventListener('click', () => {
    void loadCategory(state.selectedCategory, { force: true });
  });

  toolbar.append(chips, refresh);

  const status = el('div', 'youtube-feed-status');
  status.setAttribute('role', 'status');
  status.setAttribute('aria-live', 'polite');

  const grid = el('div', 'youtube-feed-grid');
  grid.setAttribute('aria-label', 'YouTube feed');

  root.append(toolbar, status, grid);
  return { chips, refresh, status, grid };
}

function syncChips() {
  const { chips } = state.elements;
  for (const chip of chips.querySelectorAll('.feed-chip')) {
    const selected = chip.dataset.category === state.selectedCategory;
    chip.classList.toggle('is-active', selected);
    chip.setAttribute('aria-selected', selected ? 'true' : 'false');
  }
}

function renderStatus() {
  const { status, grid } = state.elements;
  status.replaceChildren();
  grid.replaceChildren();
  state.currentItems = [];

  if (state.loading) {
    const box = el('div', 'feed-state feed-state-loading');
    box.appendChild(el('span', 'feed-spinner'));
    box.appendChild(el('p', 'feed-state-text', 'Loading feed…'));
    status.appendChild(box);
    return;
  }

  if (state.error) {
    const box = el('div', 'feed-state feed-state-error');
    box.appendChild(el('p', 'feed-state-text feed-error-text', state.error));
    const retry = el('button', 'feed-retry-btn', 'Retry');
    retry.type = 'button';
    retry.addEventListener('click', () => {
      void loadCategory(state.selectedCategory, { force: true });
    });
    box.appendChild(retry);
    status.appendChild(box);
    return;
  }

  const items = state.cache.get(state.selectedCategory) || [];
  if (items.length === 0) {
    const box = el('div', 'feed-state feed-state-empty');
    box.appendChild(el('p', 'feed-state-text', 'No videos found for this category.'));
    status.appendChild(box);
    return;
  }

  state.currentItems = items;
  for (const item of items) {
    grid.appendChild(buildFeedCard(item));
  }
}

function buildFeedCard(item) {
  const card = el('article', 'feed-card');
  card.dataset.itemId = item?.id || '';

  // --- Thumbnail (click = quick play, as in the Kotlin card) ---
  const thumbBtn = el('button', 'feed-card-thumb');
  thumbBtn.type = 'button';
  thumbBtn.setAttribute('aria-label', item?.title ? `Play ${item.title}` : 'Play video');
  thumbBtn.addEventListener('click', () => requestPlay(item, false));

  const thumbnail = itemThumbnail(item);
  if (thumbnail) {
    const img = el('img', 'feed-card-img');
    img.src = thumbnail;
    img.alt = item?.title || '';
    img.loading = 'lazy';
    img.addEventListener('error', () => img.remove(), { once: true });
    thumbBtn.appendChild(img);
  }

  if (item?.isLive) {
    thumbBtn.appendChild(el('span', 'feed-badge feed-badge-live', 'LIVE'));
  } else {
    const duration = formatDuration(itemDuration(item));
    if (duration) thumbBtn.appendChild(el('span', 'feed-badge feed-badge-duration', duration));
  }
  card.appendChild(thumbBtn);

  // --- Body: channel initial avatar + title/meta + actions ---
  const body = el('div', 'feed-card-body');

  const uploader = itemUploader(item);
  const avatar = el('span', 'feed-card-avatar', (uploader.trim().charAt(0) || 'S').toUpperCase());
  avatar.setAttribute('aria-hidden', 'true');
  body.appendChild(avatar);

  const textCol = el('div', 'feed-card-text');
  textCol.appendChild(el('h3', 'feed-card-title', item?.title || 'Untitled'));
  const meta = [uploader, viewsLabel(item?.viewCount)].filter(Boolean).join(' • ');
  if (meta) textCol.appendChild(el('p', 'feed-card-meta', meta));
  body.appendChild(textCol);

  const audioBtn = el('button', 'feed-icon-btn feed-audio-btn', '♪');
  audioBtn.type = 'button';
  audioBtn.title = 'Listen as audio';
  audioBtn.setAttribute('aria-label', 'Listen as audio');
  audioBtn.addEventListener('click', () => requestPlay(item, true));
  body.appendChild(audioBtn);

  const downloadBtn = el('button', 'feed-icon-btn feed-download-btn', '↓');
  downloadBtn.type = 'button';
  downloadBtn.title = 'Download';
  downloadBtn.setAttribute('aria-label', item?.title ? `Download ${item.title}` : 'Download');
  downloadBtn.addEventListener('click', () => requestDownload(item));
  body.appendChild(downloadBtn);

  const playBtn = el('button', 'feed-play-btn', '▶ Play');
  playBtn.type = 'button';
  playBtn.addEventListener('click', () => requestPlay(item, false));
  body.appendChild(playBtn);

  card.appendChild(body);
  return card;
}

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

/** Switch the main tab strip to the Play tab, if it is on the page. */
function activatePlayTab() {
  const tab = document.querySelector('#tab-btn-play, [data-tab="play"]');
  if (tab) tab.click();
}

/**
 * Quick play: hand the item (plus the visible feed as the queue)
 * to the Play tab player, mirroring Kotlin
 * `onPlayMedia(item, feed, audioOnly)`.
 */
function requestPlay(item, audioOnly) {
  if (!item || !item.url) return;
  const queue = state.currentItems.length ? [...state.currentItems] : [item];
  if (typeof state.handlers.onPlay === 'function') {
    state.handlers.onPlay(item, queue, Boolean(audioOnly));
    return;
  }
  const detail = { item, queue, audioOnly: Boolean(audioOnly) };
  const target = state.root || document;
  target.dispatchEvent(new CustomEvent('snaptube:play-request', { detail, bubbles: true }));
  activatePlayTab();
}

/**
 * Download: hand the item to the host's format sheet, mirroring
 * Kotlin `onRequestDownload(item.url, item.title)`.
 */
function requestDownload(item) {
  if (!item || !item.url) return;
  if (typeof state.handlers.onDownload === 'function') {
    state.handlers.onDownload(item);
    return;
  }
  const detail = { item, url: item.url, title: item.title || '' };
  const target = state.root || document;
  target.dispatchEvent(new CustomEvent('snaptube:download-request', { detail, bubbles: true }));
}

// ---------------------------------------------------------------------------
// Loading
// ---------------------------------------------------------------------------

/**
 * Load (or, with `force`, reload) a category feed through api.js.
 * Successful results are cached per category, like the Kotlin
 * service; failures keep the error state with a Retry affordance.
 *
 * @param {string} category one of FEED_CATEGORIES' values
 * @param {{force?: boolean}} [options]
 * @returns {Promise<Array<object>>} the items shown (possibly cached)
 */
export async function loadCategory(category, options = {}) {
  const value = FEED_CATEGORIES.some((c) => c.value === category) ? category : DEFAULT_CATEGORY;
  state.selectedCategory = value;
  syncChips();

  if (!options.force && state.cache.has(value)) {
    state.loading = false;
    state.error = '';
    renderStatus();
    return state.cache.get(value);
  }

  const seq = ++state.requestSeq;
  state.loading = true;
  state.error = '';
  renderStatus();

  try {
    const items = await api.categoryFeed(value);
    if (seq !== state.requestSeq) return state.currentItems; // superseded
    const list = Array.isArray(items) ? items : [];
    if (list.length) state.cache.set(value, list);
    else state.cache.delete(value);
    state.loading = false;
    renderStatus();
    return list;
  } catch (err) {
    if (seq !== state.requestSeq) return state.currentItems; // superseded
    state.loading = false;
    state.error = err?.message || String(err || 'Unable to load feed');
    renderStatus();
    return [];
  }
}

/** Select a category chip and show its feed (cached when available). */
export function selectCategory(category) {
  return loadCategory(category);
}

/** Force-reload the currently selected category. */
export function refreshFeed() {
  return loadCategory(state.selectedCategory, { force: true });
}

/** The currently selected category value (e.g. 'trending'). */
export function getSelectedCategory() {
  return state.selectedCategory;
}

// ---------------------------------------------------------------------------
// Initialisation
// ---------------------------------------------------------------------------

/**
 * Render the YouTube panel into a container and load the default
 * (Trending) feed.
 *
 * @param {HTMLElement|string} [container] element or selector;
 *   defaults to `#youtube-container`, falling back to
 *   `#feed-container` (both are declared in index.html).
 * @param {{onPlay?: (item: object, queue: object[], audioOnly: boolean) => void,
 *          onDownload?: (item: object) => void,
 *          category?: string}} [options]
 * @returns {Promise<HTMLElement>} the container the panel rendered into
 */
export async function initYouTubeFeed(container, options = {}) {
  const root =
    (typeof container === 'string' ? document.querySelector(container) : container) ||
    document.getElementById('youtube-container') ||
    document.getElementById('feed-container');
  if (!root) throw new Error('youtube_feed: no container found (#youtube-container / #feed-container)');

  state.root = root;
  state.handlers = {
    onPlay: typeof options.onPlay === 'function' ? options.onPlay : null,
    onDownload: typeof options.onDownload === 'function' ? options.onDownload : null,
  };
  state.elements = buildSkeleton(root);
  syncChips();
  await loadCategory(options.category || DEFAULT_CATEGORY);
  return root;
}

export default {
  FEED_CATEGORIES,
  initYouTubeFeed,
  loadCategory,
  selectCategory,
  refreshFeed,
  getSelectedCategory,
  formatDuration,
  formatCount,
};
