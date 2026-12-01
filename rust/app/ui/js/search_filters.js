// search_filters.js — Search result filtering for the Download tab.
//
// Port of the search filtering in the Kotlin app:
//   * `SearchFilter`, `SearchDurationFilter` and `SearchSortOrder`
//     enums in model/MediaModels.kt (variant ids are the serde
//     camelCase names from core ui_model.rs; labels are copied
//     character-for-character from the Kotlin `label` values).
//   * The client-side duration filter + sort applied in
//     ui/download/DownloadTabScreen.kt (SearchSubTabContent):
//       - ANY    -> keep everything
//       - SHORT  -> durationSec in 1..240      ("< 4 min")
//       - MEDIUM -> durationSec in 241..1200   ("4–20 min")
//       - LONG   -> durationSec > 1200         ("> 20 min")
//       - RELEVANCE -> original order, VIEWS -> viewCount descending,
//         DURATION -> durationSec descending.
//     In Kotlin the content-type SearchFilter was applied by
//     re-running the search with a modified query (YtDlpService);
//     here `applySearchFilters` also honours it client-side against
//     the MediaItem `kind`, so already-fetched results can be
//     narrowed without another search.
//
// Items are MediaItem-shaped JS objects (core model.rs, serde
// camelCase): { kind, durationSecs, viewCount, title, ... }. The
// Kotlin field spelling `durationSec` is accepted as a fallback.
//
// Vanilla ES module: no framework, no CDN. Icons come from
// js/icons.js (the Material Icons replacement, LIBRARIES.md); the
// lookup is defensive so the bar still renders text-only chips if an
// icon name is missing there.

import * as iconModule from './icons.js';

// ---------------------------------------------------------------------------
// Filter metadata (MediaModels.kt)
// ---------------------------------------------------------------------------

/** SearchFilter entries: content-type filter for search results. */
export const SEARCH_FILTERS = Object.freeze([
  { id: 'all', label: 'All', icon: 'apps' },
  { id: 'videos', label: 'Videos', icon: 'movie' },
  { id: 'music', label: 'Music', icon: 'musicNote' },
  { id: 'playlists', label: 'Playlists', icon: 'playlistPlay' },
]);

/**
 * SearchDurationFilter entries. `minSecs`/`maxSecs` are the inclusive
 * bounds from DownloadTabScreen.kt (null = unbounded); `test(secs)`
 * is the predicate form of the same bounds.
 */
export const DURATION_FILTERS = Object.freeze([
  { id: 'any', label: 'Any length', minSecs: null, maxSecs: null, test: () => true },
  { id: 'short', label: '< 4 min', minSecs: 1, maxSecs: 240, test: (s) => s >= 1 && s <= 240 },
  { id: 'medium', label: '4–20 min', minSecs: 241, maxSecs: 1200, test: (s) => s >= 241 && s <= 1200 },
  { id: 'long', label: '> 20 min', minSecs: 1201, maxSecs: null, test: (s) => s > 1200 },
]);

/** SearchSortOrder entries. */
export const SORT_ORDERS = Object.freeze([
  { id: 'relevance', label: 'Relevance', icon: 'filterList' },
  { id: 'views', label: 'Most views', icon: 'visibility' },
  { id: 'duration', label: 'Longest', icon: 'schedule' },
]);

// ---------------------------------------------------------------------------
// Pure filtering
// ---------------------------------------------------------------------------

const itemDuration = (item) => Number(item?.durationSecs ?? item?.durationSec ?? 0) || 0;
const itemViews = (item) => Number(item?.viewCount ?? 0) || 0;
const itemIsPlaylist = (item) =>
  Boolean(item?.isPlaylist) || item?.kind === 'playlist' || Number(item?.itemCount ?? 0) > 0;

/** Content-type predicate for one SearchFilter id. */
function matchesType(item, filterId) {
  switch (filterId) {
    case 'videos':
      return !itemIsPlaylist(item) && item?.kind !== 'audio';
    case 'music':
      return item?.kind === 'audio';
    case 'playlists':
      return itemIsPlaylist(item);
    case 'all':
    default:
      return true;
  }
}

/**
 * Apply the search type filter, duration filter and sort order to a
 * list of MediaItem-shaped objects.
 *
 * Pure: the input array is never mutated and a new array is returned.
 * Unknown filter/duration/sort ids fall back to the Kotlin defaults
 * (ALL / ANY / RELEVANCE). Sorting is stable; missing view counts and
 * durations count as 0, so items without them sink to the end of a
 * descending sort (matching Kotlin's nulls-last `sortedByDescending`).
 *
 * @param {Array<object>} items MediaItem-shaped objects.
 * @param {{filter?: string, duration?: string, sort?: string}} [options]
 * @returns {Array<object>} the filtered, sorted items.
 */
export function applySearchFilters(items, options = {}) {
  const list = Array.isArray(items) ? items : [];
  const filterId = options?.filter ?? 'all';
  const durationDef =
    DURATION_FILTERS.find((d) => d.id === options?.duration) ?? DURATION_FILTERS[0];
  const sortId = options?.sort ?? 'relevance';

  const filtered = list.filter(
    (item) => matchesType(item, filterId) && durationDef.test(itemDuration(item)),
  );

  if (sortId === 'views') {
    filtered.sort((a, b) => itemViews(b) - itemViews(a));
  } else if (sortId === 'duration') {
    filtered.sort((a, b) => itemDuration(b) - itemDuration(a));
  }
  // 'relevance' (and anything unknown) keeps the original order.
  return filtered;
}

// ---------------------------------------------------------------------------
// Filter bar UI
// ---------------------------------------------------------------------------

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text != null) node.textContent = text;
  return node;
}

/**
 * Resolve an icon from js/icons.js. That module exports one entry per
 * Material icon name used in Kotlin (LIBRARIES.md); accept the shapes
 * such a module plausibly uses — an `icon(name)` / `iconSvg(name)`
 * factory, an `ICONS` map, or a named export per icon — where each
 * value is either an SVG string, an SVG path `d` string, a function
 * returning one of those, or a ready DOM node. Returns null when the
 * icon cannot be resolved, so callers fall back to text-only chips.
 */
function iconNode(name) {
  if (!name) return null;
  const pascal = name.charAt(0).toUpperCase() + name.slice(1);
  let raw;
  if (typeof iconModule.icon === 'function') raw = iconModule.icon(name);
  else if (typeof iconModule.iconSvg === 'function') raw = iconModule.iconSvg(name);
  else if (iconModule.ICONS && typeof iconModule.ICONS === 'object') {
    raw = iconModule.ICONS[name] ?? iconModule.ICONS[pascal];
  } else raw = iconModule[name] ?? iconModule[pascal];
  if (typeof raw === 'function') raw = raw();
  if (raw == null || raw === '') return null;
  if (typeof Node !== 'undefined' && raw instanceof Node) return raw;
  const span = el('span', 'search-filter-icon');
  span.setAttribute('aria-hidden', 'true');
  const svg = String(raw).trim();
  span.innerHTML = svg.startsWith('<')
    ? svg
    : `<svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor" aria-hidden="true"><path d="${svg}"/></svg>`;
  return span;
}

function chipGroup(defs, group, currentId, onPick) {
  const row = el('div', 'search-chip-row search-filter-row');
  row.dataset.filterGroup = group;
  row.setAttribute('role', 'group');
  for (const def of defs) {
    const chip = el('button', 'chip filter-chip search-filter-chip');
    chip.type = 'button';
    chip.dataset.filterId = def.id;
    const icon = iconNode(def.icon);
    if (icon) chip.append(icon);
    chip.append(el('span', '', def.label));
    const active = def.id === currentId;
    chip.classList.toggle('active', active);
    chip.setAttribute('aria-pressed', active ? 'true' : 'false');
    chip.addEventListener('click', () => onPick(def.id));
    row.append(chip);
  }
  return row;
}

/**
 * Render the search filter bar into `container`: SearchFilter chips,
 * SearchDurationFilter chips and a SearchSortOrder <select> (the
 * Kotlin screen used chips for all three; the brief for this module
 * specifies a select for sort).
 *
 * @param {HTMLElement} container element to render into (cleared first).
 * @param {{filter?: string, duration?: string, sort?: string}} [state]
 *   current selection; missing values use the Kotlin defaults
 *   (ALL / ANY / RELEVANCE).
 * @param {(state: {filter: string, duration: string, sort: string}) => void} [onChange]
 *   called with a fresh state object after every change.
 * @returns {HTMLElement|null} the bar element, or null without a container.
 */
export function renderFilterBar(container, state = {}, onChange) {
  if (!container) return null;

  const current = {
    filter: SEARCH_FILTERS.some((d) => d.id === state?.filter) ? state.filter : 'all',
    duration: DURATION_FILTERS.some((d) => d.id === state?.duration) ? state.duration : 'any',
    sort: SORT_ORDERS.some((d) => d.id === state?.sort) ? state.sort : 'relevance',
  };

  const bar = el('div', 'search-filter-bar filter-row');

  const emit = () => {
    if (typeof onChange === 'function') onChange({ ...current });
  };

  const rebuild = () => {
    bar.innerHTML = '';

    bar.append(
      chipGroup(SEARCH_FILTERS, 'filter', current.filter, (id) => {
        current.filter = id;
        rebuild();
        emit();
      }),
    );
    bar.append(
      chipGroup(DURATION_FILTERS, 'duration', current.duration, (id) => {
        current.duration = id;
        rebuild();
        emit();
      }),
    );

    const sortWrap = el('label', 'search-sort');
    const sortIcon = iconNode('sort');
    if (sortIcon) sortWrap.append(sortIcon);
    sortWrap.append(el('span', 'search-sort-label', 'Sort'));
    const select = el('select', 'search-sort-select');
    select.setAttribute('aria-label', 'Sort order');
    for (const def of SORT_ORDERS) {
      const option = el('option', '', def.label);
      option.value = def.id;
      option.selected = def.id === current.sort;
      select.append(option);
    }
    select.addEventListener('change', () => {
      current.sort = select.value;
      emit();
    });
    sortWrap.append(select);
    bar.append(sortWrap);
  };

  rebuild();
  container.innerHTML = '';
  container.append(bar);
  return bar;
}
