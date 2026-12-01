// music.js — Music sub-tab panel (Download tab).
//
// Vanilla ES module, no framework, no CDN. Talks to the Rust backend
// ONLY through the wrappers in js/api.js (per rust/CONTRACT.md):
//
//   api.musicShelves()          -> [{ title, query }]   shelf metadata
//   api.musicShelfItems(query)  -> MediaItem[]          one shelf's tracks
//   api.enqueueDownload(url, preset, formatId?)         audio shortcuts
//
// This is the port of the Kotlin `MusicSubTabContent` composable
// (DownloadTabScreen.kt) and its `MusicTrackCard`
// (SnaptubeComponents.kt):
//
//   * On first show, load the shelf list, then fetch each shelf's
//     items; every shelf is a titled horizontal carousel of track
//     cards (the Kotlin LazyRow of MusicTrackCards).
//   * Shelf header actions mirror the Kotlin header row: "Play All"
//     (plays the first track with the whole shelf as the queue,
//     audio-only), "Download All" and a refresh button that force
//     reloads the whole panel.
//   * Track cards show a square thumbnail with an audio badge, the
//     title, and the uploader — falling back to the formatted
//     duration when the uploader is blank, exactly like the Kotlin
//     card (`channelName.ifBlank { formatDuration(durationSec) }`).
//   * Audio download shortcuts: each card enqueues the track directly
//     with an audio preset — "MP3" (classicMp3, the Kotlin default
//     batch option "Classic MP3 (192K)") or "Fast" (fastAudio, the
//     Kotlin "Fast (M4A/Opus)" option). "Download All" offers the same
//     two audio presets plus the Kotlin batch video option
//     "High quality (720p)" (high720) and enqueues the whole shelf.
//
// Playback itself lives in the player module. This panel never touches
// the player directly: a play request is handed over as a
// `snaptube:play-media` CustomEvent on `window` with detail
// `{ item, queue, audioOnly: true }` (the Kotlin
// `onPlayAudio(item, queue)` callback, which always played music
// audio-only), and also through the optional `onPlay` callback passed
// to `initMusicPanel`. Likewise a `snaptube:toast` CustomEvent is
// dispatched for transient feedback; an in-panel aria-live status line
// is kept as the always-available fallback.

import { api } from './api.js';

// ---------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------

/** Container the panel renders into (see index.html). */
const CONTAINER_ID = 'music-container';

/** PresetKind values from the contract used by the audio shortcuts. */
const PRESET_CLASSIC_MP3 = 'classicMp3';
const PRESET_FAST_AUDIO = 'fastAudio';
const PRESET_HIGH_720 = 'high720';

/**
 * "Download All" batch options, mirroring the quick formats the
 * Kotlin Download tab built for a batch shelf request: Classic MP3
 * (192K), Fast (M4A/Opus) and High quality (720p).
 */
const BATCH_OPTIONS = [
  { preset: PRESET_CLASSIC_MP3, label: 'Classic MP3 (192K)' },
  { preset: PRESET_FAST_AUDIO, label: 'Fast (M4A/Opus)' },
  { preset: PRESET_HIGH_720, label: 'High quality (720p)' },
];

// ---------------------------------------------------------------------
// Small DOM / formatting helpers (no innerHTML with remote data:
// everything remote goes through textContent)
// ---------------------------------------------------------------------

/**
 * Create an element with an optional class and text content.
 * @param {string} tag
 * @param {string} [className]
 * @param {string} [text]
 * @returns {HTMLElement}
 */
function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text != null) node.textContent = text;
  return node;
}

/**
 * Create a button element.
 * @param {string} className
 * @param {string} label visible text
 * @param {string} [ariaLabel] accessible name when it differs
 * @returns {HTMLButtonElement}
 */
function button(className, label, ariaLabel) {
  const btn = el('button', className, label);
  btn.type = 'button';
  if (ariaLabel) btn.setAttribute('aria-label', ariaLabel);
  return btn;
}

/**
 * Format a duration in seconds the way core `format_duration` does:
 * `H:MM:SS` at an hour or more, otherwise `M:SS`.
 * @param {number | null | undefined} secs
 * @returns {string} '' when there is no duration to show
 */
function formatDuration(secs) {
  if (secs == null || !Number.isFinite(secs) || secs < 0) return '';
  const total = Math.floor(secs);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;
  const ss = String(seconds).padStart(2, '0');
  if (hours > 0) return `${hours}:${String(minutes).padStart(2, '0')}:${ss}`;
  return `${minutes}:${ss}`;
}

/** Extract a displayable message from a rejected api promise. */
function errorMessage(err) {
  if (err == null) return 'Unknown error';
  if (typeof err === 'string') return err;
  return err.message || String(err);
}

// ---------------------------------------------------------------------
// Panel state
// ---------------------------------------------------------------------

/**
 * Per-panel state, keyed by container so re-initialising the same
 * container never double-binds or double-loads.
 * @type {WeakMap<HTMLElement, object>}
 */
const panelStates = new WeakMap();

function createState(container, options) {
  return {
    container,
    onPlay: typeof options.onPlay === 'function' ? options.onPlay : null,
    /** @type {Array<{title: string, query: string, items: Array<object> | null, error: string | null}>} */
    shelves: [],
    loading: false,
    loaded: false,
    error: null,
    statusEl: null,
  };
}

// ---------------------------------------------------------------------
// Cross-module hand-offs (player / toast)
// ---------------------------------------------------------------------

/**
 * Ask the player module to play `item` audio-only, with `queue` as
 * the play queue — the Kotlin `onPlayAudio(item, shelf.items)`.
 * @param {object} state panel state
 * @param {object} item MediaItem to start with
 * @param {Array<object>} queue MediaItem[] queue (the whole shelf)
 */
function requestPlay(state, item, queue) {
  if (state.onPlay) {
    state.onPlay(item, queue, true);
  }
  window.dispatchEvent(
    new CustomEvent('snaptube:play-media', {
      detail: { item, queue, audioOnly: true },
    }),
  );
}

/**
 * Report transient feedback: a `snaptube:toast` event for the toast
 * module, plus the panel's own aria-live status line as fallback.
 * @param {object} state panel state
 * @param {string} message
 */
function announce(state, message) {
  window.dispatchEvent(
    new CustomEvent('snaptube:toast', { detail: { message } }),
  );
  if (state.statusEl) state.statusEl.textContent = message;
}

// ---------------------------------------------------------------------
// Loading (api.musicShelves + api.musicShelfItems per shelf)
// ---------------------------------------------------------------------

/**
 * Load (or reload) the whole panel: shelf metadata first, then each
 * shelf's items. Mirrors the Kotlin `loadMusic(force)` lifecycle —
 * a spinner state, an error state with Retry, then the shelves.
 * Individual shelf failures degrade to a per-shelf retry row instead
 * of failing the whole panel.
 *
 * @param {object} state panel state
 */
async function loadMusic(state) {
  if (state.loading) return;
  state.loading = true;
  state.error = null;
  render(state);

  let shelfDefs;
  try {
    shelfDefs = await api.musicShelves();
  } catch (err) {
    state.loading = false;
    state.loaded = true;
    state.error = errorMessage(err) || 'Failed to load music shelves';
    render(state);
    return;
  }

  state.shelves = (Array.isArray(shelfDefs) ? shelfDefs : []).map((def) => ({
    title: def?.title ?? '',
    query: def?.query ?? '',
    items: null,
    error: null,
  }));
  state.loading = false;
  state.loaded = true;
  render(state);

  // Fetch every shelf's items; each shelf re-renders as it lands.
  await Promise.all(state.shelves.map((shelf) => loadShelfItems(state, shelf)));
}

/**
 * Fetch one shelf's items via `api.musicShelfItems(shelf.query)` and
 * re-render just that shelf's carousel.
 * @param {object} state panel state
 * @param {object} shelf shelf record from `state.shelves`
 */
async function loadShelfItems(state, shelf) {
  shelf.error = null;
  try {
    const items = await api.musicShelfItems(shelf.query);
    shelf.items = Array.isArray(items) ? items : [];
  } catch (err) {
    shelf.items = null;
    shelf.error = errorMessage(err) || 'Failed to load this shelf';
  }
  renderShelfBody(state, shelf);
}

// ---------------------------------------------------------------------
// Audio download shortcuts (api.enqueueDownload)
// ---------------------------------------------------------------------

/**
 * Enqueue one track with an audio preset — the card's MP3 / Fast
 * shortcut buttons.
 * @param {object} state panel state
 * @param {object} item MediaItem
 * @param {string} preset PresetKind (classicMp3 | fastAudio)
 * @param {HTMLButtonElement} btn button to disable while in flight
 */
async function downloadTrack(state, item, preset, btn) {
  if (!item?.url) return;
  btn.disabled = true;
  try {
    await api.enqueueDownload(item.url, preset);
    announce(
      state,
      preset === PRESET_CLASSIC_MP3
        ? `Downloading MP3: ${item.title}`
        : `Downloading audio: ${item.title}`,
    );
  } catch (err) {
    announce(state, `Download failed: ${errorMessage(err)}`);
  } finally {
    btn.disabled = false;
  }
}

/**
 * Enqueue every track of a shelf with one preset — "Download All".
 * The Kotlin flow opened the batch format sheet with the shelf as a
 * playlist; here the three Kotlin batch options enqueue directly.
 * Failures are counted and reported, never silently swallowed.
 * @param {object} state panel state
 * @param {object} shelf shelf record (items already loaded)
 * @param {string} preset PresetKind from BATCH_OPTIONS
 * @param {HTMLButtonElement} btn button to disable while in flight
 */
async function downloadShelf(state, shelf, preset, btn) {
  const items = shelf.items ?? [];
  if (items.length === 0) return;
  btn.disabled = true;
  let queued = 0;
  let failed = 0;
  for (const item of items) {
    if (!item?.url) {
      failed += 1;
      continue;
    }
    try {
      await api.enqueueDownload(item.url, preset);
      queued += 1;
    } catch {
      failed += 1;
    }
  }
  btn.disabled = false;
  announce(
    state,
    failed === 0
      ? `Queued ${queued} tracks from "${shelf.title}"`
      : `Queued ${queued} of ${items.length} tracks from "${shelf.title}" (${failed} failed)`,
  );
}

// ---------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------

/** Render the panel's top-level state (loading / error / shelves). */
function render(state) {
  const { container } = state;
  container.textContent = '';

  const root = el('div', 'music-panel');

  // Always-present live region for download feedback.
  state.statusEl = el('p', 'music-status');
  state.statusEl.setAttribute('role', 'status');
  state.statusEl.setAttribute('aria-live', 'polite');
  root.append(state.statusEl);

  if (state.loading && !state.loaded) {
    root.append(el('p', 'music-loading', 'Loading music…'));
    container.append(root);
    return;
  }

  if (state.error) {
    const box = el('div', 'music-error');
    box.append(el('p', 'music-error-text', state.error));
    const retry = button('music-retry-btn', 'Retry');
    retry.addEventListener('click', () => loadMusic(state));
    box.append(retry);
    root.append(box);
    container.append(root);
    return;
  }

  if (state.shelves.length === 0) {
    root.append(el('p', 'music-empty', 'No music shelves available.'));
    container.append(root);
    return;
  }

  for (const shelf of state.shelves) {
    root.append(renderShelf(state, shelf));
  }
  container.append(root);
}

/**
 * Render one shelf: header row (title, Play All, Download All menu,
 * refresh) plus its carousel body. The body element carries a
 * data attribute so `renderShelfBody` can update it in place when
 * the shelf's items arrive.
 */
function renderShelf(state, shelf) {
  const section = el('section', 'music-shelf');
  section.setAttribute('aria-label', shelf.title);

  const header = el('div', 'music-shelf-header');
  header.append(el('h3', 'music-shelf-title', shelf.title));

  const actions = el('div', 'music-shelf-actions');

  const playAll = button('music-play-all-btn', '▶ Play All', `Play all: ${shelf.title}`);
  playAll.disabled = !shelf.items || shelf.items.length === 0;
  playAll.addEventListener('click', () => {
    if (shelf.items && shelf.items.length > 0) {
      requestPlay(state, shelf.items[0], shelf.items);
    }
  });
  actions.append(playAll);

  actions.append(renderDownloadAllMenu(state, shelf));

  const refresh = button('music-refresh-btn', '⟳', `Refresh ${shelf.title}`);
  refresh.addEventListener('click', () => loadMusic(state));
  actions.append(refresh);

  header.append(actions);
  section.append(header);

  const body = el('div', 'music-shelf-body');
  body.dataset.shelfQuery = shelf.query;
  section.append(body);
  fillShelfBody(state, shelf, body);

  return section;
}

/**
 * The "Download All" control: a button that expands the three batch
 * preset options inline (Classic MP3 / Fast M4A-Opus / 720p), like
 * the quick formats on the Kotlin batch playlist sheet.
 */
function renderDownloadAllMenu(state, shelf) {
  const wrap = el('div', 'music-download-all');
  const toggle = button('music-download-all-btn', '↓ Download All', `Download all: ${shelf.title}`);
  toggle.setAttribute('aria-expanded', 'false');
  toggle.disabled = !shelf.items || shelf.items.length === 0;

  const menu = el('div', 'music-download-all-menu');
  menu.hidden = true;
  for (const option of BATCH_OPTIONS) {
    const choice = button('music-download-all-option', option.label);
    choice.addEventListener('click', () => {
      menu.hidden = true;
      toggle.setAttribute('aria-expanded', 'false');
      downloadShelf(state, shelf, option.preset, toggle);
    });
    menu.append(choice);
  }

  toggle.addEventListener('click', () => {
    menu.hidden = !menu.hidden;
    toggle.setAttribute('aria-expanded', String(!menu.hidden));
  });

  wrap.append(toggle, menu);
  return wrap;
}

/** Re-render one shelf's body (and its header action states) in place. */
function renderShelfBody(state, shelf) {
  const body = state.container.querySelector(
    `.music-shelf-body[data-shelf-query="${CSS.escape(shelf.query)}"]`,
  );
  if (!body) {
    render(state);
    return;
  }
  fillShelfBody(state, shelf, body);

  // Header buttons enable/disable with item availability; the
  // simplest correct refresh is a full render once items land.
  render(state);
}

/** Fill a shelf body element for the shelf's current load state. */
function fillShelfBody(state, shelf, body) {
  body.textContent = '';

  if (shelf.error) {
    const box = el('div', 'music-shelf-error');
    box.append(el('p', 'music-shelf-error-text', shelf.error));
    const retry = button('music-shelf-retry-btn', 'Retry');
    retry.addEventListener('click', () => loadShelfItems(state, shelf));
    box.append(retry);
    body.append(box);
    return;
  }

  if (shelf.items == null) {
    body.append(el('p', 'music-shelf-loading', 'Loading…'));
    return;
  }

  if (shelf.items.length === 0) {
    body.append(el('p', 'music-shelf-empty', 'No tracks found.'));
    return;
  }

  body.append(renderCarousel(state, shelf));
}

/**
 * The horizontal carousel for a shelf: prev/next scroll buttons
 * around a scrollable row of track cards (the Kotlin LazyRow).
 */
function renderCarousel(state, shelf) {
  const wrap = el('div', 'music-carousel');

  const row = el('div', 'music-carousel-row');
  row.setAttribute('role', 'list');
  for (const item of shelf.items) {
    row.append(renderTrackCard(state, shelf, item));
  }

  const scrollByCard = (direction) => {
    const card = row.querySelector('.music-track-card');
    const step = card ? card.getBoundingClientRect().width + 12 : 320;
    row.scrollBy({ left: direction * step * 2, behavior: 'smooth' });
  };

  const prev = button('music-carousel-prev', '‹', `Scroll ${shelf.title} back`);
  prev.addEventListener('click', () => scrollByCard(-1));
  const next = button('music-carousel-next', '›', `Scroll ${shelf.title} forward`);
  next.addEventListener('click', () => scrollByCard(1));

  wrap.append(prev, row, next);
  return wrap;
}

/**
 * One track card — the port of Kotlin `MusicTrackCard`: square
 * thumbnail with an audio badge, title (the card click plays the
 * track with the shelf as queue), uploader or duration line, and
 * the audio download shortcuts (MP3 / Fast) plus a generic download
 * button that opens the format sheet via a
 * `snaptube:request-download` event for the format-sheet module
 * (the Kotlin `onRequestDownload(url, title)` flow).
 */
function renderTrackCard(state, shelf, item) {
  const card = el('article', 'music-track-card');
  card.setAttribute('role', 'listitem');

  const thumbWrap = el('div', 'music-track-thumb');
  if (item.thumbnail) {
    const img = el('img', 'music-track-img');
    img.src = item.thumbnail;
    img.alt = item.title ?? '';
    img.loading = 'lazy';
    thumbWrap.append(img);
  } else {
    thumbWrap.append(el('div', 'music-track-thumb-placeholder', '♪'));
  }
  thumbWrap.append(el('span', 'music-track-badge', '♪'));
  if (item.isLive) {
    thumbWrap.append(el('span', 'music-track-live', 'LIVE'));
  }
  const playOverlay = button('music-track-play', '▶', `Play: ${item.title}`);
  playOverlay.addEventListener('click', () => requestPlay(state, item, shelf.items));
  thumbWrap.append(playOverlay);
  card.append(thumbWrap);

  const title = el('h4', 'music-track-title', item.title ?? '');
  title.title = item.title ?? '';
  card.append(title);

  const meta = el('div', 'music-track-meta');
  const uploader = typeof item.uploader === 'string' ? item.uploader.trim() : '';
  meta.append(
    el('span', 'music-track-uploader', uploader || formatDuration(item.durationSecs)),
  );
  if (uploader && formatDuration(item.durationSecs)) {
    meta.append(el('span', 'music-track-duration', formatDuration(item.durationSecs)));
  }
  card.append(meta);

  const actions = el('div', 'music-track-actions');

  const mp3Btn = button('music-track-mp3-btn', 'MP3', `Download MP3: ${item.title}`);
  mp3Btn.addEventListener('click', () =>
    downloadTrack(state, item, PRESET_CLASSIC_MP3, mp3Btn),
  );
  actions.append(mp3Btn);

  const fastBtn = button('music-track-fast-btn', 'Fast', `Download fast audio: ${item.title}`);
  fastBtn.addEventListener('click', () =>
    downloadTrack(state, item, PRESET_FAST_AUDIO, fastBtn),
  );
  actions.append(fastBtn);

  const sheetBtn = button('music-track-download-btn', '↓', `Download options: ${item.title}`);
  sheetBtn.addEventListener('click', () => {
    window.dispatchEvent(
      new CustomEvent('snaptube:request-download', {
        detail: { url: item.url, title: item.title },
      }),
    );
  });
  actions.append(sheetBtn);

  card.append(actions);
  return card;
}

// ---------------------------------------------------------------------
// Public entry points
// ---------------------------------------------------------------------

/**
 * Initialise the music panel inside `container` (defaults to
 * `#music-container` from index.html) and start loading shelves.
 * Safe to call more than once for the same container: later calls
 * just return the existing state.
 *
 * @param {HTMLElement} [container]
 * @param {{ onPlay?: (item: object, queue: Array<object>, audioOnly: boolean) => void }} [options]
 *   `onPlay` mirrors the Kotlin `onPlayAudio(item, queue)` callback;
 *   when omitted, play requests go out as `snaptube:play-media`
 *   window events only.
 * @returns {object} the panel state
 */
export function initMusicPanel(container, options = {}) {
  const target =
    container ?? document.getElementById(CONTAINER_ID) ?? document.body;
  const existing = panelStates.get(target);
  if (existing) return existing;

  const state = createState(target, options);
  panelStates.set(target, state);
  loadMusic(state);
  return state;
}

/**
 * Force a full reload of the music panel (the Kotlin refresh
 * action, `loadMusic(force = true)`).
 * @param {HTMLElement} [container]
 */
export function refreshMusic(container) {
  const target = container ?? document.getElementById(CONTAINER_ID);
  const state = target ? panelStates.get(target) : null;
  if (state) {
    state.loaded = false;
    loadMusic(state);
  }
}

export default { initMusicPanel, refreshMusic };
