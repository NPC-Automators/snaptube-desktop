// search.js — Search sub-tab panel (Download tab).
//
// Port of the Kotlin `SearchSubTabContent` in
// ui/download/DownloadTabScreen.kt:
//
//   * Hero state: "Snaptube" wordmark, tagline, pill search bar,
//     featured-platform chips, trending-search chips and the recent
//     searches row (with Clear).
//   * Live suggestions dropdown: fetched (debounced 260 ms, max 6
//     shown) while typing, suppressed for blank input and for URLs.
//   * URL detection: submitting something that looks like a media URL
//     does NOT search — it is normalised, extracted via
//     `api.extractInfo()` and handed to the format sheet.
//   * Results state: back button + pill bar, type filter chips
//     (All / Videos / Music / Playlists — Music and Playlists re-run
//     the search with the same query suffixes the Kotlin
//     YtDlpService used), duration filter chips (Any / < 4 min /
//     4–20 min / > 20 min) and sort chips (Relevance / Most views /
//     Longest) applied client-side, and a results grid of video cards.
//
// All Tauri access goes through js/api.js wrappers only (CONTRACT.md).
// Inter-module handoffs use callbacks passed to `initSearch()` when
// the caller provides them, and DOM CustomEvents otherwise:
//   - "snaptube:open-format-sheet"  detail { extract, url, title }
//   - "snaptube:play-media"         detail { item, queue, audioOnly }
//   - "snaptube:open-channel"       detail { name, url }
//   - "snaptube:navigate-more"      detail {}
// If a sibling format-sheet module (js/format-sheet.js) is present and
// exports an opener, it is preferred over the event; if neither is
// available the extracted media is shown inline with preset download
// buttons (via `api.enqueueDownload`) so the flow never dead-ends.
//
// Vanilla ES module: no framework, no CDN.

import { api } from './api.js';

// ---------------------------------------------------------------------------
// Constants (mirroring the Kotlin sources)
// ---------------------------------------------------------------------------

const SEARCH_LIMIT = 20;
const SUGGESTION_DEBOUNCE_MS = 260;
const MAX_SUGGESTIONS = 6;

/** Trending keywords from SearchSubTabContent (HotQueryFragment). */
const TRENDING_KEYWORDS = [
  'Top Music 2026',
  'Arijit Singh',
  'New Bangla Natok',
  'Lo-Fi Chill Beats',
  'Tech Reviews',
  'Gaming Highlights',
];

/** Featured platforms from SiteCatalog.featuredPlatforms (featured = true). */
const FEATURED_PLATFORMS = [
  { id: 'youtube', title: 'YouTube', accent: '#ff0000' },
  { id: 'instagram', title: 'Instagram', accent: '#e1306c' },
  { id: 'facebook', title: 'Facebook', accent: '#1877f2' },
  { id: 'twitter', title: 'Twitter/X', accent: '#e5e5e5' },
  { id: 'tiktok', title: 'TikTok', accent: '#25f4ee' },
  { id: 'vimeo', title: 'Vimeo', accent: '#1ab7ea' },
];

/** SearchFilter entries (MediaModels.kt). */
const TYPE_FILTERS = [
  { id: 'all', label: 'All' },
  { id: 'videos', label: 'Videos' },
  { id: 'music', label: 'Music' },
  { id: 'playlists', label: 'Playlists' },
];

/** SearchDurationFilter entries (MediaModels.kt), bounds in seconds. */
const DURATION_FILTERS = [
  { id: 'any', label: 'Any length', test: () => true },
  { id: 'short', label: '< 4 min', test: (s) => s >= 1 && s <= 240 },
  { id: 'medium', label: '4–20 min', test: (s) => s >= 241 && s <= 1200 },
  { id: 'long', label: '> 20 min', test: (s) => s > 1200 },
];

/** SearchSortOrder entries (MediaModels.kt). */
const SORT_ORDERS = [
  { id: 'relevance', label: 'Relevance' },
  { id: 'views', label: 'Most views' },
  { id: 'duration', label: 'Longest' },
];

/** PresetKind values (CONTRACT.md) used by the inline extract fallback. */
const FALLBACK_PRESETS = [
  { kind: 'fastAudio', label: 'Fast Audio' },
  { kind: 'classicMp3', label: 'Classic MP3' },
  { kind: 'fast360', label: 'Fast 360p' },
  { kind: 'high720', label: 'High 720p' },
  { kind: 'best', label: 'Best quality' },
];

// Hosts recognised by FormatUtils.looksLikeMediaUrl in the Kotlin app.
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

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text != null) node.textContent = text;
  return node;
}

/** FormatUtils.looksLikeMediaUrl port. */
export function looksLikeMediaUrl(input) {
  const trimmed = String(input ?? '').trim().toLowerCase();
  if (!trimmed) return false;
  if (trimmed.startsWith('http://') || trimmed.startsWith('https://')) return true;
  return MEDIA_URL_HINTS.some((hint) => trimmed.includes(hint));
}

/** FormatUtils.normalizeUrl port: prepend https:// when schemeless. */
export function normalizeUrl(input) {
  const trimmed = String(input ?? '').trim();
  if (/^https?:\/\//i.test(trimmed)) return trimmed;
  return `https://${trimmed}`;
}

/** Contract format_duration: H:MM:SS / M:SS. */
function formatDuration(secs) {
  const total = Math.floor(Number(secs) || 0);
  if (total <= 0) return '';
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const ss = String(s).padStart(2, '0');
  if (h > 0) return `${h}:${String(m).padStart(2, '0')}:${ss}`;
  return `${m}:${ss}`;
}

/** Contract format_count: 1.2K / 3.4M, with the Kotlin " views" suffix. */
function formatViews(n) {
  const v = Number(n) || 0;
  if (v <= 0) return '';
  if (v >= 1e9) return `${(v / 1e9).toFixed(1)}B views`;
  if (v >= 1e6) return `${(v / 1e6).toFixed(1)}M views`;
  if (v >= 1e3) return `${(v / 1e3).toFixed(1)}K views`;
  return `${v} views`;
}

// MediaItem field accessors: accept both the Rust contract shape
// (camelCase: durationSecs, thumbnail, uploader, viewCount) and the
// Kotlin shape (durationSec, thumbnailUrl, channelName, channelUrl).
const itemDuration = (item) => Number(item?.durationSecs ?? item?.durationSec ?? 0) || 0;
const itemThumbnail = (item) => item?.thumbnail || item?.thumbnailUrl || '';
const itemUploader = (item) => item?.uploader || item?.channelName || '';
const itemChannelUrl = (item) => item?.channelUrl || '';
const itemViews = (item) => Number(item?.viewCount ?? 0) || 0;
const itemIsPlaylist = (item) =>
  Boolean(item?.isPlaylist) || item?.kind === 'playlist' || Number(item?.itemCount ?? 0) > 0;

/**
 * Classify raw input through the backend (`detect_input`, CONTRACT.md
 * InputKind { Url(String), Search(String) }), falling back to the
 * local looksLikeMediaUrl check when the command is unavailable.
 * @returns {Promise<{kind:'url', url:string}|{kind:'search', query:string}>}
 */
async function classifyInput(raw) {
  const trimmed = String(raw ?? '').trim();
  try {
    const detected = await api.detectInput(trimmed);
    const url = detected?.url ?? detected?.Url;
    const search = detected?.search ?? detected?.Search;
    if (typeof url === 'string' && url) return { kind: 'url', url: normalizeUrl(url) };
    if (typeof search === 'string' && search) return { kind: 'search', query: search };
  } catch {
    // Backend unavailable / older build: fall through to local check.
  }
  if (looksLikeMediaUrl(trimmed)) return { kind: 'url', url: normalizeUrl(trimmed) };
  return { kind: 'search', query: trimmed };
}

// ---------------------------------------------------------------------------
// Panel
// ---------------------------------------------------------------------------

/**
 * Mount the search panel into `container` (the #search-container div
 * from index.html).
 *
 * @param {HTMLElement} container
 * @param {object} [options]
 * @param {(extract: object, url: string) => void} [options.onRequestDownload]
 *        Called with the ExtractResult when a URL (or a result card's
 *        Download button) should open the format sheet.
 * @param {(item: object, queue: object[], audioOnly: boolean) => void} [options.onPlayMedia]
 * @param {(name: string, url: string) => void} [options.onOpenChannel]
 * @param {() => void} [options.onNavigateToMore]
 * @returns {{ submit: (raw: string) => Promise<void>, destroy: () => void }}
 */
export function initSearch(container, options = {}) {
  if (!container) throw new Error('initSearch: container element is required');
  container.innerHTML = '';
  container.dataset.searchInitialized = 'true';

  const state = {
    query: '',
    suggestions: [],
    suggestionIndex: -1,
    results: null, // null = hero state
    typeFilter: 'all',
    durationFilter: 'any',
    sortOrder: 'relevance',
    searching: false,
    extracting: false,
    error: null,
    extractError: null,
    recent: [],
    suggestionTimer: null,
    suggestionSeq: 0,
    destroyed: false,
  };

  // --- Static skeleton -------------------------------------------------------
  const root = el('div', 'search-panel');

  // Hero block (hidden while results are shown).
  const hero = el('div', 'search-hero');
  const heroTitle = el('h1', 'search-hero-title', 'Snaptube');
  const heroTagline = el(
    'p',
    'search-hero-tagline',
    'Search videos, music, or paste any supported URL',
  );
  hero.append(heroTitle, heroTagline);

  // Results header (back button + bar) shares the search bar below.
  const resultsBar = el('div', 'search-results-bar');
  resultsBar.hidden = true;
  const backBtn = el('button', 'search-back-btn', '←');
  backBtn.type = 'button';
  backBtn.setAttribute('aria-label', 'Back to search home');
  resultsBar.append(backBtn);

  // Pill search bar.
  const barWrap = el('div', 'search-bar-wrap');
  const bar = el('form', 'search-bar pill-search-bar');
  bar.setAttribute('role', 'search');
  const barIcon = el('span', 'search-bar-icon', '↓');
  barIcon.setAttribute('aria-hidden', 'true');
  const input = el('input', 'search-input');
  input.type = 'text';
  input.placeholder = 'Search or paste YouTube / Instagram / TikTok URL';
  input.setAttribute('aria-label', 'Search or paste a media URL');
  input.setAttribute('autocomplete', 'off');
  input.setAttribute('spellcheck', 'false');
  input.setAttribute('aria-expanded', 'false');
  input.setAttribute('aria-controls', 'search-suggestions');
  const clearBtn = el('button', 'search-clear-btn', '×');
  clearBtn.type = 'button';
  clearBtn.setAttribute('aria-label', 'Clear search text');
  clearBtn.hidden = true;
  const pasteBtn = el('button', 'search-paste-btn', 'Paste');
  pasteBtn.type = 'button';
  pasteBtn.setAttribute('aria-label', 'Paste from clipboard');
  const submitBtn = el('button', 'search-submit-btn', 'Search');
  submitBtn.type = 'submit';
  submitBtn.setAttribute('aria-label', 'Search or extract URL');
  bar.append(barIcon, input, clearBtn, pasteBtn, submitBtn);
  barWrap.append(bar);
  resultsBar.append(barWrap);

  // Suggestions dropdown (positioned under the bar by CSS).
  const suggestionsBox = el('div', 'search-suggestions');
  suggestionsBox.id = 'search-suggestions';
  suggestionsBox.setAttribute('role', 'listbox');
  suggestionsBox.hidden = true;
  barWrap.append(suggestionsBox);

  hero.append(barWrap);

  // Extract status / inline fallback sheet.
  const extractBox = el('div', 'search-extract');
  extractBox.hidden = true;
  hero.after?.(extractBox);

  // Hero extras: platforms, trending, recent.
  const extras = el('div', 'search-hero-extras');

  const platformsRow = el('div', 'search-platforms');
  platformsRow.setAttribute('aria-label', 'Supported platforms');
  for (const site of FEATURED_PLATFORMS) {
    const chip = el('button', 'search-platform-chip');
    chip.type = 'button';
    chip.dataset.platform = site.id;
    const dot = el('span', 'search-platform-dot');
    dot.style.background = site.accent;
    dot.setAttribute('aria-hidden', 'true');
    chip.append(dot, el('span', '', site.title));
    chip.addEventListener('click', () => navigateToMore());
    platformsRow.append(chip);
  }
  extras.append(platformsRow);

  const trendingBlock = el('div', 'search-trending');
  const trendingHead = el('div', 'search-section-head');
  trendingHead.append(el('span', 'search-trending-icon', '🔥'), el('span', '', 'Trending Searches'));
  trendingBlock.append(trendingHead);
  const trendingRow = el('div', 'search-chip-row');
  for (const kw of TRENDING_KEYWORDS) {
    const chip = el('button', 'chip search-trending-chip', kw);
    chip.type = 'button';
    chip.addEventListener('click', () => {
      input.value = kw;
      state.query = kw;
      void submit(kw);
    });
    trendingRow.append(chip);
  }
  trendingBlock.append(trendingRow);
  extras.append(trendingBlock);

  const recentBlock = el('div', 'search-recent');
  recentBlock.hidden = true;
  const recentHead = el('div', 'search-section-head search-recent-head');
  recentHead.append(el('span', '', 'Recent Searches'));
  const clearHistoryBtn = el('button', 'search-clear-history-btn', 'Clear');
  clearHistoryBtn.type = 'button';
  clearHistoryBtn.addEventListener('click', () => void clearHistory());
  recentHead.append(clearHistoryBtn);
  const recentRow = el('div', 'search-chip-row search-recent-row');
  recentBlock.append(recentHead, recentRow);
  extras.append(recentBlock);
  hero.append(extras);

  // Filter rows (results state only).
  const filtersBox = el('div', 'search-filters');
  filtersBox.hidden = true;
  const typeRow = buildChipRow(TYPE_FILTERS, () => state.typeFilter, (id) => {
    state.typeFilter = id;
    renderFilters();
    if (state.query) void runSearch(state.query, { keepResults: true });
  });
  const durationRow = buildChipRow(DURATION_FILTERS, () => state.durationFilter, (id) => {
    state.durationFilter = id;
    renderFilters();
    renderResults();
  });
  const sortRow = buildChipRow(SORT_ORDERS, () => state.sortOrder, (id) => {
    state.sortOrder = id;
    renderFilters();
    renderResults();
  });
  filtersBox.append(typeRow.row, durationRow.row, sortRow.row);

  // Status + results grid.
  const statusBox = el('div', 'search-status');
  statusBox.setAttribute('aria-live', 'polite');
  const grid = el('div', 'search-results-grid results-grid');
  grid.hidden = true;

  root.append(hero, resultsBar, extractBox, filtersBox, statusBox, grid);
  container.append(root);
  // The hero holds the bar in hero state; in results state the same
  // barWrap node is moved into resultsBar (single input, no dupes).
  hero.insertBefore(barWrap, extras);

  function buildChipRow(defs, getActive, onPick) {
    const row = el('div', 'search-chip-row search-filter-row');
    const buttons = new Map();
    for (const def of defs) {
      const chip = el('button', 'chip search-filter-chip', def.label);
      chip.type = 'button';
      chip.dataset.filterId = def.id;
      chip.addEventListener('click', () => onPick(def.id));
      buttons.set(def.id, chip);
      row.append(chip);
    }
    return {
      row,
      sync() {
        for (const [id, chip] of buttons) {
          const active = id === getActive();
          chip.classList.toggle('is-selected', active);
          chip.setAttribute('aria-pressed', String(active));
        }
      },
    };
  }

  function renderFilters() {
    typeRow.sync();
    durationRow.sync();
    sortRow.sync();
  }

  // --- Recent searches -------------------------------------------------------
  function renderRecent() {
    recentRow.innerHTML = '';
    recentBlock.hidden = state.recent.length === 0 || state.results !== null;
    for (const term of state.recent) {
      const chip = el('button', 'chip search-recent-chip', `↺ ${term}`);
      chip.type = 'button';
      chip.title = term;
      chip.addEventListener('click', () => {
        input.value = term;
        state.query = term;
        void submit(term);
      });
      recentRow.append(chip);
    }
  }

  async function loadRecent() {
    try {
      const list = await api.recentSearches();
      if (Array.isArray(list)) state.recent = list.filter((x) => typeof x === 'string');
    } catch {
      state.recent = [];
    }
    renderRecent();
  }

  async function clearHistory() {
    try {
      await api.clearSearchHistory();
    } catch {
      // History is best-effort; still clear the local view.
    }
    state.recent = [];
    renderRecent();
  }

  // --- Suggestions -----------------------------------------------------------
  function hideSuggestions() {
    state.suggestions = [];
    state.suggestionIndex = -1;
    suggestionsBox.hidden = true;
    suggestionsBox.innerHTML = '';
    input.setAttribute('aria-expanded', 'false');
  }

  function renderSuggestions() {
    suggestionsBox.innerHTML = '';
    if (state.suggestions.length === 0) {
      hideSuggestions();
      return;
    }
    state.suggestions.slice(0, MAX_SUGGESTIONS).forEach((text, idx) => {
      const row = el('button', 'search-suggestion');
      row.type = 'button';
      row.setAttribute('role', 'option');
      row.id = `search-suggestion-${idx}`;
      row.setAttribute('aria-selected', String(idx === state.suggestionIndex));
      row.classList.toggle('is-active', idx === state.suggestionIndex);
      row.append(el('span', 'search-suggestion-icon', '⌕'), el('span', '', text));
      row.addEventListener('mousedown', (ev) => ev.preventDefault());
      row.addEventListener('click', () => {
        input.value = text;
        state.query = text;
        hideSuggestions();
        void submit(text);
      });
      suggestionsBox.append(row);
    });
    suggestionsBox.hidden = false;
    input.setAttribute('aria-expanded', 'true');
    if (state.suggestionIndex >= 0) {
      input.setAttribute('aria-activedescendant', `search-suggestion-${state.suggestionIndex}`);
    } else {
      input.removeAttribute('aria-activedescendant');
    }
  }

  function scheduleSuggestions() {
    if (state.suggestionTimer) clearTimeout(state.suggestionTimer);
    const value = input.value.trim();
    if (!value || looksLikeMediaUrl(value)) {
      state.suggestionSeq += 1;
      hideSuggestions();
      return;
    }
    state.suggestionTimer = setTimeout(async () => {
      const seq = ++state.suggestionSeq;
      try {
        const list = await api.getSuggestions(value);
        if (state.destroyed || seq !== state.suggestionSeq) return;
        if (input.value.trim() !== value) return;
        state.suggestions = Array.isArray(list) ? list.filter((x) => typeof x === 'string') : [];
      } catch {
        if (seq === state.suggestionSeq) state.suggestions = [];
      }
      renderSuggestions();
    }, SUGGESTION_DEBOUNCE_MS);
  }

  // --- View switching ----------------------------------------------------------
  function showHero() {
    state.results = null;
    state.error = null;
    hero.hidden = false;
    resultsBar.hidden = true;
    filtersBox.hidden = true;
    grid.hidden = true;
    statusBox.innerHTML = '';
    if (!hero.contains(barWrap)) hero.insertBefore(barWrap, extras);
    renderRecent();
  }

  function showResultsShell() {
    hero.hidden = true;
    resultsBar.hidden = false;
    filtersBox.hidden = false;
    recentBlock.hidden = true;
    if (!resultsBar.contains(barWrap)) resultsBar.append(barWrap);
    renderFilters();
  }

  backBtn.addEventListener('click', () => {
    hideSuggestions();
    showHero();
    input.focus();
  });

  // --- Search ------------------------------------------------------------------
  function filteredResults() {
    const list = Array.isArray(state.results) ? [...state.results] : [];
    const durationDef = DURATION_FILTERS.find((d) => d.id === state.durationFilter) ?? DURATION_FILTERS[0];
    const durFiltered = list.filter((item) => durationDef.test(itemDuration(item)));
    if (state.sortOrder === 'views') durFiltered.sort((a, b) => itemViews(b) - itemViews(a));
    if (state.sortOrder === 'duration') durFiltered.sort((a, b) => itemDuration(b) - itemDuration(a));
    return durFiltered;
  }

  function renderResults() {
    if (state.results === null) return;
    const items = filteredResults();
    grid.innerHTML = '';
    statusBox.innerHTML = '';

    if (state.searching) {
      grid.hidden = true;
      const wrap = el('div', 'search-loading');
      wrap.append(el('div', 'spinner search-spinner'), el('p', '', 'Searching…'));
      statusBox.append(wrap);
      return;
    }
    if (state.error) {
      grid.hidden = true;
      const wrap = el('div', 'search-error');
      wrap.append(el('p', 'search-error-text', state.error));
      const retry = el('button', 'btn-primary search-retry-btn', 'Retry');
      retry.type = 'button';
      retry.addEventListener('click', () => void runSearch(state.query, { keepResults: true }));
      wrap.append(retry);
      statusBox.append(wrap);
      return;
    }
    if (items.length === 0) {
      grid.hidden = true;
      const wrap = el('div', 'search-empty');
      wrap.append(
        el('p', 'search-empty-title', 'No results found'),
        el('p', 'search-empty-hint', 'Try different keywords or adjust duration filter'),
      );
      statusBox.append(wrap);
      return;
    }

    grid.hidden = false;
    for (const item of items) grid.append(buildResultCard(item, items));
  }

  function buildResultCard(item, queue) {
    const card = el('article', 'video-card search-result-card');
    card.dataset.mediaId = item?.id ?? '';

    const thumbBtn = el('button', 'video-card-thumb');
    thumbBtn.type = 'button';
    thumbBtn.setAttribute('aria-label', `Play ${item?.title ?? 'video'}`);
    const thumbUrl = itemThumbnail(item);
    if (thumbUrl) {
      const img = el('img', 'video-card-img');
      img.src = thumbUrl;
      img.alt = '';
      img.loading = 'lazy';
      thumbBtn.append(img);
    } else {
      thumbBtn.append(el('span', 'video-card-thumb-placeholder', '▶'));
    }
    const duration = formatDuration(itemDuration(item));
    if (item?.isLive) {
      thumbBtn.append(el('span', 'badge badge-live', 'LIVE'));
    } else if (duration) {
      thumbBtn.append(el('span', 'badge video-card-duration', duration));
    }
    if (itemIsPlaylist(item) && Number(item?.itemCount ?? 0) > 0) {
      thumbBtn.append(el('span', 'badge video-card-count', `${item.itemCount} videos`));
    }
    thumbBtn.addEventListener('click', () => playItem(item, queue, false));
    card.append(thumbBtn);

    const body = el('div', 'video-card-body');
    const title = el('h3', 'video-card-title', item?.title || 'Untitled');
    title.title = item?.title || '';
    body.append(title);

    const meta = el('div', 'video-card-meta');
    const uploader = itemUploader(item);
    if (uploader) {
      const channelBtn = el('button', 'video-card-channel', uploader);
      channelBtn.type = 'button';
      channelBtn.addEventListener('click', () => {
        const url = itemChannelUrl(item);
        if (!url) return;
        if (typeof options.onOpenChannel === 'function') options.onOpenChannel(uploader, url);
        else {
          window.dispatchEvent(
            new CustomEvent('snaptube:open-channel', { detail: { name: uploader, url, item } }),
          );
        }
      });
      meta.append(channelBtn);
    }
    const views = formatViews(itemViews(item));
    if (views) meta.append(el('span', 'video-card-views', views));
    if (item?.platform) meta.append(el('span', 'video-card-platform', String(item.platform)));
    body.append(meta);

    const actions = el('div', 'video-card-actions');
    const playBtn = el('button', 'btn video-card-play-btn', '▶ Play');
    playBtn.type = 'button';
    playBtn.addEventListener('click', () => playItem(item, queue, false));
    const audioBtn = el('button', 'btn video-card-audio-btn', '♪ Audio');
    audioBtn.type = 'button';
    audioBtn.addEventListener('click', () => playItem(item, queue, true));
    const downloadBtn = el('button', 'btn-primary video-card-download-btn', '↓ Download');
    downloadBtn.type = 'button';
    downloadBtn.addEventListener('click', () => {
      if (item?.url) void openFormatSheetForUrl(item.url, item.title || item.url);
    });
    actions.append(playBtn, audioBtn, downloadBtn);
    body.append(actions);
    card.append(body);
    return card;
  }

  function playItem(item, queue, audioOnly) {
    if (typeof options.onPlayMedia === 'function') {
      options.onPlayMedia(item, queue, audioOnly);
    } else {
      window.dispatchEvent(
        new CustomEvent('snaptube:play-media', { detail: { item, queue, audioOnly } }),
      );
    }
  }

  function navigateToMore() {
    if (typeof options.onNavigateToMore === 'function') options.onNavigateToMore();
    else window.dispatchEvent(new CustomEvent('snaptube:navigate-more', { detail: {} }));
  }

  async function runSearch(query, { keepResults = false } = {}) {
    state.query = query;
    state.searching = true;
    state.error = null;
    if (!keepResults || state.results === null) state.results = state.results ?? [];
    showResultsShell();
    renderResults();
    // Kotlin YtDlpService.search(): Music / Playlists suffix the query.
    let term = query;
    if (state.typeFilter === 'music') term = `${query} official audio song`;
    if (state.typeFilter === 'playlists') term = `${query} playlist mix`;
    try {
      let list = await api.searchVideos(term, SEARCH_LIMIT);
      list = Array.isArray(list) ? list : [];
      // Client-side type narrowing for Videos / Playlists chips.
      if (state.typeFilter === 'videos') list = list.filter((it) => !itemIsPlaylist(it));
      if (state.typeFilter === 'playlists') list = list.filter((it) => itemIsPlaylist(it));
      state.results = list;
    } catch (err) {
      state.error = err?.message || String(err || 'Search failed');
      state.results = [];
    } finally {
      state.searching = false;
      renderResults();
    }
  }

  // --- URL -> extract -> format sheet -------------------------------------------
  async function openFormatSheet(extract, url) {
    // Preferred: caller-supplied handler.
    if (typeof options.onRequestDownload === 'function') {
      options.onRequestDownload(extract, url);
      return;
    }
    // Next: sibling format-sheet module, if present.
    try {
      const mod = await import('./format-sheet.js');
      const opener = mod.openFormatSheet || mod.showFormatSheet || mod.open || mod.default;
      if (typeof opener === 'function') {
        opener(extract, url);
        return;
      }
    } catch {
      // Module not present (yet): fall through to the event + inline UI.
    }
    window.dispatchEvent(
      new CustomEvent('snaptube:open-format-sheet', {
        detail: { extract, url, title: extract?.item?.title || url },
      }),
    );
    renderInlineExtract(extract, url);
  }

  function renderInlineExtract(extract, url) {
    extractBox.innerHTML = '';
    const item = extract?.item ?? {};
    const card = el('div', 'search-extract-card');
    const thumbUrl = itemThumbnail(item);
    if (thumbUrl) {
      const img = el('img', 'search-extract-thumb');
      img.src = thumbUrl;
      img.alt = '';
      card.append(img);
    }
    const info = el('div', 'search-extract-info');
    info.append(el('h3', 'search-extract-title', item.title || url));
    const metaBits = [itemUploader(item), formatDuration(itemDuration(item)), formatViews(itemViews(item))]
      .filter(Boolean);
    if (metaBits.length) info.append(el('p', 'search-extract-meta', metaBits.join(' • ')));
    if (Array.isArray(extract?.entries) && extract.entries.length > 0) {
      info.append(el('p', 'search-extract-meta', `${extract.entries.length} playlist entries`));
    }
    const presetRow = el('div', 'search-extract-presets');
    for (const preset of FALLBACK_PRESETS) {
      const btn = el('button', 'btn search-preset-btn', preset.label);
      btn.type = 'button';
      btn.addEventListener('click', async () => {
        btn.disabled = true;
        try {
          await api.enqueueDownload(url, preset.kind, null);
          btn.textContent = `${preset.label} ✓ Queued`;
        } catch (err) {
          btn.disabled = false;
          state.extractError = err?.message || String(err || 'Download failed');
          renderExtractError();
        }
      });
      presetRow.append(btn);
    }
    info.append(presetRow);
    const errSlot = el('div', 'search-extract-error-slot');
    info.append(errSlot);
    card.append(info);
    const close = el('button', 'search-extract-close', '×');
    close.type = 'button';
    close.setAttribute('aria-label', 'Dismiss extracted media');
    close.addEventListener('click', () => {
      extractBox.hidden = true;
      extractBox.innerHTML = '';
    });
    card.append(close);
    extractBox.append(card);
    extractBox.hidden = false;

    function renderExtractError() {
      errSlot.innerHTML = '';
      if (state.extractError) errSlot.append(el('p', 'search-error-text', state.extractError));
    }
    extractBox._renderError = renderExtractError;
  }

  async function openFormatSheetForUrl(rawUrl, _titleHint) {
    const url = normalizeUrl(rawUrl);
    hideSuggestions();
    state.extracting = true;
    state.extractError = null;
    extractBox.innerHTML = '';
    const loading = el('div', 'search-loading');
    loading.append(el('div', 'spinner search-spinner'), el('p', '', 'Extracting…'));
    extractBox.append(loading);
    extractBox.hidden = false;
    if (state.results !== null) {
      // In results state the hero (and its sibling extract box) stays
      // visible enough via the status area; keep the box in the flow.
      root.insertBefore(extractBox, filtersBox);
    }
    try {
      const extract = await api.extractInfo(url);
      extractBox.innerHTML = '';
      extractBox.hidden = true;
      await openFormatSheet(extract, url);
    } catch (err) {
      extractBox.innerHTML = '';
      const wrap = el('div', 'search-error');
      wrap.append(el('p', 'search-error-text', err?.message || String(err || 'Extract failed')));
      const retry = el('button', 'btn-primary search-retry-btn', 'Retry');
      retry.type = 'button';
      retry.addEventListener('click', () => void openFormatSheetForUrl(url));
      const dismiss = el('button', 'btn search-dismiss-btn', 'Dismiss');
      dismiss.type = 'button';
      dismiss.addEventListener('click', () => {
        extractBox.hidden = true;
        extractBox.innerHTML = '';
      });
      wrap.append(retry, dismiss);
      extractBox.append(wrap);
      extractBox.hidden = false;
    } finally {
      state.extracting = false;
    }
  }

  // --- Submit ---------------------------------------------------------------------
  async function submit(raw) {
    const trimmed = String(raw ?? input.value).trim();
    if (!trimmed || state.searching || state.extracting) return;
    hideSuggestions();
    const classified = await classifyInput(trimmed);
    if (classified.kind === 'url') {
      await openFormatSheetForUrl(classified.url, trimmed);
      return;
    }
    try {
      await api.recordSearch(classified.query);
    } catch {
      // Recording history must never block a search.
    }
    if (!state.recent.includes(classified.query)) {
      state.recent = [classified.query, ...state.recent];
    }
    void loadRecent();
    await runSearch(classified.query);
  }

  // --- Input events -----------------------------------------------------------------
  bar.addEventListener('submit', (ev) => {
    ev.preventDefault();
    void submit(input.value);
  });

  input.addEventListener('input', () => {
    state.query = input.value;
    clearBtn.hidden = input.value.length === 0;
    pasteBtn.hidden = input.value.length !== 0;
    scheduleSuggestions();
  });

  input.addEventListener('keydown', (ev) => {
    if (suggestionsBox.hidden) return;
    const count = Math.min(state.suggestions.length, MAX_SUGGESTIONS);
    if (ev.key === 'ArrowDown' && count > 0) {
      ev.preventDefault();
      state.suggestionIndex = (state.suggestionIndex + 1) % count;
      renderSuggestions();
    } else if (ev.key === 'ArrowUp' && count > 0) {
      ev.preventDefault();
      state.suggestionIndex = (state.suggestionIndex - 1 + count) % count;
      renderSuggestions();
    } else if (ev.key === 'Enter' && state.suggestionIndex >= 0 && count > 0) {
      ev.preventDefault();
      const picked = state.suggestions[state.suggestionIndex];
      input.value = picked;
      state.query = picked;
      hideSuggestions();
      void submit(picked);
    } else if (ev.key === 'Escape') {
      hideSuggestions();
    }
  });

  input.addEventListener('blur', () => {
    // Delay so a suggestion click can land first.
    setTimeout(() => hideSuggestions(), 120);
  });

  clearBtn.addEventListener('click', () => {
    input.value = '';
    state.query = '';
    clearBtn.hidden = true;
    pasteBtn.hidden = false;
    hideSuggestions();
    input.focus();
  });

  pasteBtn.addEventListener('click', async () => {
    let text = '';
    try {
      text = await navigator.clipboard.readText();
    } catch {
      text = '';
    }
    if (!text) return;
    input.value = text;
    state.query = text;
    clearBtn.hidden = false;
    pasteBtn.hidden = true;
    if (looksLikeMediaUrl(text)) void submit(text);
    else scheduleSuggestions();
  });

  renderFilters();
  void loadRecent();

  return {
    submit,
    destroy() {
      state.destroyed = true;
      if (state.suggestionTimer) clearTimeout(state.suggestionTimer);
      container.innerHTML = '';
      delete container.dataset.searchInitialized;
    },
  };
}

export const mountSearch = initSearch;
export const createSearchPanel = initSearch;
export default initSearch;

// Auto-mount into the index.html container when main.js has not done
// so (guarded so a double init never duplicates the panel).
if (typeof document !== 'undefined') {
  const autoMount = () => {
    const container = document.getElementById('search-container');
    if (container && !container.dataset.searchInitialized && container.childElementCount === 0) {
      initSearch(container);
    }
  };
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', autoMount, { once: true });
  } else {
    autoMount();
  }
}
