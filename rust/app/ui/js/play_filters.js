// play_filters.js — Play library filtering, sorting and filter bar.
//
// Port of the library filtering in the Kotlin `PlayTabScreen`
// (ui/play/PlayTabScreen.kt), driven by the enums in
// model/MediaModels.kt (mirrored in snaptube-core `ui_model.rs`,
// serde camelCase — the values below are those wire values):
//
//   * `PlaySubTab`        — DOWNLOADED ("Downloaded"),
//                           DOWNLOADING ("Downloading").
//                           Kotlin splits the visible tasks into the
//                           completed library (`status == COMPLETED`)
//                           and the active queue (every other status),
//                           after dropping trashed/vaulted tasks.
//   * `PlayLibraryFilter` — ALL ("All"), VIDEO ("Video"),
//                           MUSIC ("Music" — audio-kind entries),
//                           CAPTIONS ("With Captions" — entries with a
//                           subtitle path). Default ALL.
//   * `PlaySortOrder`     — NEWEST ("Newest added", createdAt desc),
//                           OLDEST ("Oldest added", createdAt asc),
//                           LARGEST ("Largest file", bytes desc),
//                           SMALLEST ("Smallest file", bytes asc),
//                           NAME_AZ ("Name A–Z", title lowercase asc).
//                           Default NEWEST.
//
// Entry shape: library-entry-shaped objects (snaptube-db
// `LibraryEntry`, camelCase over Tauri):
//   { id, title, path, platform, kind, durationSecs, filesize,
//     thumbnail, addedAt, lastPlayedAt, playCount, favorite }
// `kind` is MediaKind serialised lowercase: video | audio | playlist |
// channel | unknown. Entries that also carry download-task fields
// (`status`, `subtitlePath`, `isTrashed`, `isVaulted`, `totalBytes`,
// `createdAt`) are honoured too, so the same function works on the
// Kotlin DownloadTask shape the original screen filtered.
//
// Vanilla ES module, no framework, no CDN. This module never talks to
// Tauri — it is pure data + DOM for the filter bar only.

/**
 * Play sub-tabs, in header order (Kotlin `PlaySubTab.entries`).
 * `value` is the ui_model.rs serde (camelCase) form.
 */
export const PLAY_SUB_TABS = Object.freeze([
  Object.freeze({ value: "downloaded", label: "Downloaded" }),
  Object.freeze({ value: "downloading", label: "Downloading" }),
]);

/**
 * Library content filters, in menu order
 * (Kotlin `PlayLibraryFilter.entries`).
 */
export const PLAY_LIBRARY_FILTERS = Object.freeze([
  Object.freeze({ value: "all", label: "All" }),
  Object.freeze({ value: "video", label: "Video" }),
  Object.freeze({ value: "music", label: "Music" }),
  Object.freeze({ value: "captions", label: "With Captions" }),
]);

/** Sort orders, in menu order (Kotlin `PlaySortOrder.entries`). */
export const PLAY_SORT_ORDERS = Object.freeze([
  Object.freeze({ value: "newest", label: "Newest added" }),
  Object.freeze({ value: "oldest", label: "Oldest added" }),
  Object.freeze({ value: "largest", label: "Largest file" }),
  Object.freeze({ value: "smallest", label: "Smallest file" }),
  Object.freeze({ value: "nameAz", label: "Name A–Z" }),
]);

/** Default filter state: Kotlin's initial `remember` values. */
export const DEFAULT_PLAY_FILTER_STATE = Object.freeze({
  subTab: "downloaded",
  filter: "all",
  sort: "newest",
});

// ---------------------------------------------------------------------------
// Normalisation (accept Kotlin enum names, serde values and the
// spellings used elsewhere in the frontend interchangeably)
// ---------------------------------------------------------------------------

function squash(value) {
  return String(value ?? "")
    .trim()
    .toLowerCase()
    .replace(/[-_\s]/g, "");
}

/** Normalise a PlaySubTab value; unknown values fall back to downloaded. */
export function normalizePlaySubTab(value) {
  return squash(value) === "downloading" ? "downloading" : "downloaded";
}

/** Normalise a PlayLibraryFilter value; unknown values fall back to all. */
export function normalizePlayFilter(value) {
  switch (squash(value)) {
    case "video":
    case "videos":
      return "video";
    case "music":
    case "audio":
      return "music";
    case "captions":
    case "caption":
    case "withcaptions":
    case "subtitles":
      return "captions";
    case "favorites":
    case "favourites":
    case "favorite":
    case "favourite":
      // Not a Kotlin PlayLibraryFilter, but the backend list_library
      // filter and the Play tab's star surface both use it; the entry
      // shape carries `favorite`, so it is honoured here.
      return "favorites";
    case "all":
    default:
      return "all";
  }
}

/** Normalise a PlaySortOrder value; unknown values fall back to newest. */
export function normalizePlaySort(value) {
  switch (squash(value)) {
    case "oldest":
      return "oldest";
    case "largest":
      return "largest";
    case "smallest":
      return "smallest";
    case "nameaz":
    case "name":
    case "title":
      return "nameAz";
    case "mostplayed":
      return "mostPlayed";
    case "recentlyplayed":
    case "lastplayed":
      return "recentlyPlayed";
    case "newest":
    default:
      return "newest";
  }
}

/**
 * Normalise a (possibly partial) filter state to
 * `{ subTab, filter, sort }` with Kotlin defaults filled in.
 */
export function normalizePlayFilterState(state) {
  const s = state && typeof state === "object" ? state : {};
  return {
    subTab: normalizePlaySubTab(s.subTab ?? s.subtab ?? s.tab),
    filter: normalizePlayFilter(s.filter),
    sort: normalizePlaySort(s.sort ?? s.sortOrder),
  };
}

// ---------------------------------------------------------------------------
// Entry field accessors (LibraryEntry first, DownloadTask fallbacks)
// ---------------------------------------------------------------------------

function num(value) {
  const n = Number(value);
  return Number.isFinite(n) ? n : 0;
}

function entryKind(entry) {
  return squash(entry?.kind ?? entry?.mediaKind);
}

function entryFilesize(entry) {
  return num(
    entry?.filesize ?? entry?.fileSize ?? entry?.totalBytes ??
      entry?.sizeBytes ?? entry?.size,
  );
}

function entryAddedAt(entry) {
  return num(entry?.addedAt ?? entry?.createdAt);
}

function entryTitle(entry) {
  return String(entry?.title ?? entry?.name ?? "");
}

function hasCaptions(entry) {
  if (entry?.hasCaptions === true || entry?.hasSubtitle === true) return true;
  const path = entry?.subtitlePath ?? entry?.subtitle_path;
  if (typeof path === "string" && path.trim() !== "") return true;
  const caps = entry?.captions ?? entry?.subtitles;
  if (Array.isArray(caps)) return caps.length > 0;
  if (typeof caps === "string") return caps.trim() !== "";
  return Boolean(caps);
}

function matchesFilter(entry, filter) {
  switch (filter) {
    case "video":
      return entryKind(entry) === "video";
    case "music":
      return entryKind(entry) === "audio" || entryKind(entry) === "music";
    case "captions":
      return hasCaptions(entry);
    case "favorites":
      return entry?.favorite === true;
    case "all":
    default:
      return true;
  }
}

function matchesSubTab(entry, subTab) {
  // Kotlin first drops trashed/vaulted tasks from both sub-tabs.
  if (entry?.isTrashed || entry?.trashed || entry?.isVaulted || entry?.vaulted) {
    return false;
  }
  const status = squash(entry?.status);
  if (!status) {
    // A plain LibraryEntry is a completed download by definition.
    return subTab === "downloaded";
  }
  const completed = status === "completed" || status === "complete";
  return subTab === "downloaded" ? completed : !completed;
}

function matchesSearch(entry, query) {
  if (!query) return true;
  const haystacks = [entryTitle(entry), entry?.author, entry?.uploader]
    .filter((v) => typeof v === "string")
    .map((v) => v.toLowerCase());
  return haystacks.some((v) => v.includes(query));
}

const SORTERS = {
  // Kotlin: sortedByDescending { createdAt }
  newest: (a, b) => entryAddedAt(b) - entryAddedAt(a),
  // Kotlin: sortedBy { createdAt }
  oldest: (a, b) => entryAddedAt(a) - entryAddedAt(b),
  // Kotlin: sortedByDescending { totalBytes }
  largest: (a, b) => entryFilesize(b) - entryFilesize(a),
  // Kotlin: sortedBy { totalBytes }
  smallest: (a, b) => entryFilesize(a) - entryFilesize(b),
  // Kotlin: sortedBy { title.lowercase() }
  nameAz: (a, b) =>
    entryTitle(a)
      .toLowerCase()
      .localeCompare(entryTitle(b).toLowerCase()),
  // Extensions over the LibraryEntry fields (not Kotlin sort orders):
  mostPlayed: (a, b) => num(b?.playCount) - num(a?.playCount),
  recentlyPlayed: (a, b) => num(b?.lastPlayedAt) - num(a?.lastPlayedAt),
};

// ---------------------------------------------------------------------------
// Pure filter + sort
// ---------------------------------------------------------------------------

/**
 * Apply sub-tab selection, library filter and sort order to entries.
 *
 * Pure: the input array and its entries are never mutated, and a new
 * array is returned (Array.prototype.sort is stable, so equal keys
 * keep their input order, matching Kotlin's sortedBy* semantics).
 *
 * @param {Array<object>} entries library-entry-shaped objects.
 * @param {object} [options]
 * @param {string} [options.subTab="downloaded"] PlaySubTab value.
 * @param {string} [options.filter="all"] PlayLibraryFilter value
 *   ("favorites" is also accepted — see normalizePlayFilter).
 * @param {string} [options.sort="newest"] PlaySortOrder value.
 * @param {string} [options.search] optional title/author search text,
 *   mirroring the Kotlin screen's search field (case-insensitive).
 * @returns {Array<object>} the filtered, sorted entries.
 */
export function applyPlayFilterSort(entries, options = {}) {
  if (!Array.isArray(entries)) return [];
  const { subTab, filter, sort } = normalizePlayFilterState(options);
  const query = String(options?.search ?? options?.query ?? "")
    .trim()
    .toLowerCase();

  const filtered = entries.filter(
    (entry) =>
      entry &&
      typeof entry === "object" &&
      matchesSubTab(entry, subTab) &&
      matchesFilter(entry, filter) &&
      matchesSearch(entry, query),
  );
  return filtered.sort(SORTERS[sort] || SORTERS.newest);
}

// ---------------------------------------------------------------------------
// Filter bar rendering
// ---------------------------------------------------------------------------

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text != null) node.textContent = text;
  return node;
}

/**
 * Render the Play filter bar into `container`: the PlaySubTab switch
 * (Downloaded / Downloading), the PlayLibraryFilter chips and the
 * PlaySortOrder select, plus — while a non-All filter is active — the
 * removable "Filter: <label> ×" chip the Kotlin screen shows.
 *
 * @param {HTMLElement} container element to render into (cleared first).
 * @param {object} [state] initial `{ subTab, filter, sort }`.
 * @param {(next: {subTab: string, filter: string, sort: string}) => void}
 *   [onChange] called with the full new state on every change.
 * @returns {{update: Function, destroy: Function, getState: Function}|null}
 *   a small handle, or null when `container` is not an element.
 */
export function renderPlayFilterBar(container, state, onChange) {
  if (!container || typeof container.appendChild !== "function") return null;
  const notify = typeof onChange === "function" ? onChange : () => {};
  let current = normalizePlayFilterState(state);

  function emit(patch) {
    current = normalizePlayFilterState({ ...current, ...patch });
    render();
    notify({ ...current });
  }

  function render() {
    container.textContent = "";
    const bar = el("div", "play-filter-bar");

    // Sub-tabs (Kotlin header: label + selected underline state).
    const tabs = el("div", "subtabs play-subtabs");
    tabs.setAttribute("role", "group");
    tabs.setAttribute("aria-label", "Play section");
    for (const tab of PLAY_SUB_TABS) {
      const btn = el("button", "subtab play-subtab", tab.label);
      btn.type = "button";
      const selected = current.subTab === tab.value;
      btn.classList.toggle("active", selected);
      btn.setAttribute("aria-selected", selected ? "true" : "false");
      btn.dataset.value = tab.value;
      btn.addEventListener("click", () => emit({ subTab: tab.value }));
      tabs.appendChild(btn);
    }
    bar.appendChild(tabs);

    // Filter chips (Kotlin FilterList menu, rendered as chips).
    const chips = el("div", "chip-row play-filter-chips");
    chips.setAttribute("role", "group");
    chips.setAttribute("aria-label", "Filter library");
    for (const f of PLAY_LIBRARY_FILTERS) {
      const chip = el("button", "chip filter-chip play-filter-chip", f.label);
      chip.type = "button";
      const selected = current.filter === f.value;
      chip.classList.toggle("active", selected);
      chip.setAttribute("aria-selected", selected ? "true" : "false");
      chip.dataset.value = f.value;
      chip.addEventListener("click", () => emit({ filter: f.value }));
      chips.appendChild(chip);
    }
    bar.appendChild(chips);

    // Sort select (Kotlin Sort dropdown menu).
    const sortLabel = el("label", "play-sort-label", "Sort");
    const select = el("select", "select play-sort-select");
    select.setAttribute("aria-label", "Sort library");
    for (const order of PLAY_SORT_ORDERS) {
      const opt = el("option", "", order.label);
      opt.value = order.value;
      opt.selected = current.sort === order.value;
      select.appendChild(opt);
    }
    select.value = current.sort;
    select.addEventListener("change", () => emit({ sort: select.value }));
    sortLabel.appendChild(select);
    bar.appendChild(sortLabel);

    // Active-filter chip, mirroring Kotlin's "Filter: <label> ×" which
    // resets the filter to All when clicked.
    if (current.filter !== "all") {
      const active = PLAY_LIBRARY_FILTERS.find((f) => f.value === current.filter);
      const label = active ? active.label : current.filter;
      const clear = el(
        "button",
        "chip filter-chip play-active-filter",
        `Filter: ${label} ×`,
      );
      clear.type = "button";
      clear.setAttribute("aria-label", "Clear filter");
      clear.addEventListener("click", () => emit({ filter: "all" }));
      bar.appendChild(clear);
    }

    container.appendChild(bar);
  }

  render();

  return {
    /** Replace the bar state (normalised) and re-render, without notifying. */
    update(next) {
      current = normalizePlayFilterState({ ...current, ...(next || {}) });
      render();
    },
    /** Remove the rendered bar. */
    destroy() {
      container.textContent = "";
    },
    /** Current normalised `{ subTab, filter, sort }` state. */
    getState() {
      return { ...current };
    },
  };
}

export default applyPlayFilterSort;
