// play_tab.js — Play tab: library + download queue mount.
//
// Port of the Kotlin `PlayTabScreen` (ui/play/PlayTabScreen.kt):
//
//   * Two sections, mirroring PlaySubTab: the completed library
//     ("Downloaded") and the active download queue ("Downloading").
//     The queue itself is rendered by js/queue.js — this module only
//     provides its mount point (index.html's #downloads-container)
//     and loads it, defensively, the first time the tab is shown.
//   * Library toolbar: search toggle + field ("Search downloaded
//     videos & music..."), filter menu (PlayLibraryFilter in Kotlin;
//     the backend list_library filter additionally supports
//     "favorites"), sort menu (PlaySortOrder: Newest added / Oldest
//     added / Largest file / Smallest file / Name A–Z), and a
//     grid/list view toggle (the Compose screen is a list; the
//     contract's Play tab is "library grid/list").
//   * Rows/cards (CompletedMediaRow): thumbnail — a vinyl-style
//     thumb for audio entries — title, duration | size | kind meta,
//     a favourite (star) toggle, and actions: play, play-as-audio,
//     open containing folder, remove from library.
//   * Clicking an entry plays it: the entry is marked played through
//     the backend and a "play-media" CustomEvent is dispatched (on
//     the tab root and on window) with detail
//       { entry, entries, index, audioOnly }
//     for the player module (js/player.js), which owns the HTML5
//     player + mini-player. When the mount context supplies a
//     playMedia / onPlay callback it is called instead of — well,
//     in addition to — the event, matching how main.js forwards
//     context handlers to panels.
//   * Empty states mirror Kotlin: "No files yet" / "No matching
//     downloaded files" with a "Find Videos & Music" action that
//     navigates to the Download tab, and "No active downloads"
//     inside the queue section when queue.js is not present.
//
// Contract notes:
//   * Vanilla ES module, no framework, no CDN.
//   * Backend access ONLY through js/api.js wrappers
//     (listLibrary, toggleFavorite, removeLibraryEntry, markPlayed,
//     openFileLocation). No window.__TAURI__ access here.
//   * All user/backend strings are written with textContent; the
//     only innerHTML in this file is the static skeleton below,
//     which contains no interpolated data.
//   * LibraryEntry (snaptube-db library.rs, camelCase over Tauri):
//       { id, title, path, platform, kind, durationSecs, filesize,
//         thumbnail, addedAt, lastPlayedAt, playCount, favorite }
//     kind is MediaKind serialised lowercase:
//       video | audio | playlist | channel | unknown

import { api } from "./api.js";

// ---------------------------------------------------------------------------
// Constants (mirror MediaModels.kt)
// ---------------------------------------------------------------------------

/**
 * Library filters, in toolbar order. `value` is the exact filter
 * string api.listLibrary() forwards to `list_library`; Kotlin's
 * CAPTIONS filter has no backend equivalent (LibraryEntry carries
 * no subtitle path), so it is not offered here.
 */
export const PLAY_FILTERS = Object.freeze([
  Object.freeze({ value: "all", label: "All" }),
  Object.freeze({ value: "video", label: "Video" }),
  Object.freeze({ value: "audio", label: "Music" }),
  Object.freeze({ value: "favorites", label: "Favorites" }),
  Object.freeze({ value: "playlist", label: "Playlists" }),
  Object.freeze({ value: "channel", label: "Channels" }),
]);

/** Sort orders, mirroring Kotlin PlaySortOrder (applied client-side;
 *  list_library has no sort parameter). */
export const PLAY_SORTS = Object.freeze([
  Object.freeze({ value: "newest", label: "Newest added" }),
  Object.freeze({ value: "oldest", label: "Oldest added" }),
  Object.freeze({ value: "largest", label: "Largest file" }),
  Object.freeze({ value: "smallest", label: "Smallest file" }),
  Object.freeze({ value: "name-az", label: "Name A–Z" }),
]);

const SEARCH_DEBOUNCE_MS = 250;

// ---------------------------------------------------------------------------
// Small pure helpers (mirror core format_utils.rs)
// ---------------------------------------------------------------------------

/** "H:MM:SS" / "M:SS" for a duration in seconds; "" when unknown. */
export function formatDuration(secs) {
  const total = Number(secs);
  if (!Number.isFinite(total) || total <= 0) return "";
  const s = Math.round(total);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = s % 60;
  const mm = h > 0 ? String(m).padStart(2, "0") : String(m);
  const ss = String(r).padStart(2, "0");
  return h > 0 ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
}

/** Human filesize ("1.5 MB"); "" when unknown/zero. */
export function formatFilesize(bytes) {
  const n = Number(bytes);
  if (!Number.isFinite(n) || n <= 0) return "";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = n;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const text = value >= 100 || unit === 0 ? Math.round(value).toString() : value.toFixed(1);
  return `${text} ${units[unit]}`;
}

function isAudio(entry) {
  return String(entry?.kind || "").toLowerCase() === "audio";
}

function sortEntries(entries, sort) {
  const list = [...entries];
  switch (sort) {
    case "oldest":
      return list.sort((a, b) => (a.addedAt ?? 0) - (b.addedAt ?? 0));
    case "largest":
      return list.sort((a, b) => (b.filesize ?? 0) - (a.filesize ?? 0));
    case "smallest":
      return list.sort((a, b) => (a.filesize ?? 0) - (b.filesize ?? 0));
    case "name-az":
      return list.sort((a, b) =>
        String(a.title || "").localeCompare(String(b.title || ""), undefined, {
          sensitivity: "base",
        }),
      );
    case "newest":
    default:
      return list.sort((a, b) => (b.addedAt ?? 0) - (a.addedAt ?? 0));
  }
}

// ---------------------------------------------------------------------------
// DOM helpers
// ---------------------------------------------------------------------------

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text != null) node.textContent = text;
  return node;
}

function button(className, label, ariaLabel) {
  const btn = el("button", className, label);
  btn.type = "button";
  if (ariaLabel) btn.setAttribute("aria-label", ariaLabel);
  return btn;
}

function toast(message, type = "info") {
  window.dispatchEvent(
    new CustomEvent("app-toast", { detail: { message, type } }),
  );
}

// Static skeleton only — no interpolated data, safe as innerHTML.
const SKELETON = `
  <section class="play-queue-section" data-play-section="queue" hidden>
    <div class="section-header play-queue-header">
      <h2 class="play-section-title">Downloading</h2>
      <span class="play-queue-count" data-role="queue-count"></span>
    </div>
    <div class="play-queue-mount" data-role="queue-mount"></div>
  </section>
  <section class="play-library-section" data-play-section="library">
    <div class="play-toolbar">
      <h2 class="play-section-title">Downloaded</h2>
      <span class="play-library-count" data-role="library-count"></span>
      <div class="play-toolbar-actions">
        <button type="button" class="icon-btn play-search-toggle" data-role="search-toggle" aria-label="Search local files">⌕</button>
        <button type="button" class="btn btn-ghost play-view-toggle" data-role="view-toggle" aria-label="Toggle grid or list view">List</button>
        <button type="button" class="btn btn-ghost play-refresh" data-role="refresh" aria-label="Refresh library">Refresh</button>
      </div>
    </div>
    <div class="play-search-row" data-role="search-row" hidden>
      <input type="search" class="input play-search-input" data-role="search-input"
             placeholder="Search downloaded videos &amp; music..." aria-label="Search downloaded videos and music">
      <button type="button" class="icon-btn play-search-clear" data-role="search-clear" aria-label="Clear search" hidden>×</button>
    </div>
    <div class="play-filter-row">
      <div class="chip-row play-filter-chips" data-role="filter-chips" role="group" aria-label="Filter library"></div>
      <label class="play-sort-label">Sort
        <select class="select play-sort-select" data-role="sort-select" aria-label="Sort library"></select>
      </label>
    </div>
    <p class="play-status" data-role="status" role="status" aria-live="polite"></p>
    <div class="play-library-body" data-role="library-body"></div>
  </section>
`;

// ---------------------------------------------------------------------------
// Queue section mount (queue.js)
// ---------------------------------------------------------------------------

/**
 * Mount the download queue into `mountEl` by dynamically importing
 * ./queue.js and calling its mount export under any conventional
 * name. Defensive by design: when queue.js is absent (or exports
 * nothing callable) the mount point is left in place, tagged with
 * data-queue-mount, and a "queue-mount-ready" event is dispatched
 * so a queue module loaded later can claim it. Returns true when a
 * queue mount function ran.
 */
async function mountQueue(mountEl, context) {
  if (!mountEl || mountEl.dataset.queueMounted === "true") {
    return mountEl?.dataset.queueMounted === "true";
  }
  mountEl.dataset.queueMount = "true";
  let mod = null;
  try {
    mod = await import("./queue.js");
  } catch {
    mod = null; // queue module not in this build — placeholder stays
  }
  const fn =
    (mod &&
      (mod.mountQueue ||
        mod.mountDownloadQueue ||
        mod.mountDownloads ||
        mod.mount ||
        mod.init ||
        (typeof mod.default === "function" ? mod.default : null))) ||
    null;
  if (!fn) {
    window.dispatchEvent(
      new CustomEvent("queue-mount-ready", { detail: { container: mountEl } }),
    );
    return false;
  }
  try {
    await fn(mountEl, context);
    mountEl.dataset.queueMounted = "true";
    return true;
  } catch (err) {
    console.error("[snaptube] queue mount failed:", err);
    return false;
  }
}

// ---------------------------------------------------------------------------
// Mount
// ---------------------------------------------------------------------------

/**
 * Mount the Play tab.
 *
 * @param {HTMLElement} [root] the Play tab panel (#tab-play) or the
 *   library container (#library-container); defaults to whichever
 *   index.html provides. The queue mount point is the sibling
 *   #downloads-container when present, otherwise a section built
 *   inside the library root.
 * @param {object} [context] main.js context: { api, showToast,
 *   navigate, navigateSubTab, playMedia?, onPlay?, openPlayer? }.
 * @returns {{refresh: Function, setFilter: Function, destroy: Function}}
 */
export function mountPlayTab(root, context = {}) {
  const doc = document;
  const panel =
    root && root.nodeType === 1
      ? root
      : doc.getElementById("tab-play") || doc.body;

  const libraryRoot =
    panel.id === "library-container"
      ? panel
      : panel.querySelector("#library-container") || panel;

  // Queue mount: prefer index.html's dedicated container inside the
  // Play panel; fall back to a section we build above the library.
  let queueMountEl = null;
  const downloadsContainer =
    panel.querySelector?.("#downloads-container") ||
    doc.getElementById("downloads-container");
  if (downloadsContainer && downloadsContainer !== libraryRoot) {
    queueMountEl = downloadsContainer;
  }

  if (!libraryRoot.querySelector('[data-play-section="library"]')) {
    const wrap = el("div", "play-tab");
    wrap.innerHTML = SKELETON;
    libraryRoot.appendChild(wrap);
    if (!queueMountEl) {
      queueMountEl = wrap.querySelector('[data-role="queue-mount"]');
      wrap
        .querySelector('[data-play-section="queue"]')
        .removeAttribute("hidden");
    } else {
      // Queue lives in its own index.html container; drop our
      // built-in queue section so there is exactly one mount point.
      wrap.querySelector('[data-play-section="queue"]').remove();
    }
  }

  const $ = (role) => libraryRoot.querySelector(`[data-role="${role}"]`);
  const body = $("library-body");
  const statusEl = $("status");
  const countEl = $("library-count");
  const chipsEl = $("filter-chips");
  const sortSelect = $("sort-select");
  const searchRow = $("search-row");
  const searchInput = $("search-input");
  const searchClear = $("search-clear");
  const searchToggle = $("search-toggle");
  const viewToggle = $("view-toggle");
  const refreshBtn = $("refresh");

  const state = {
    filter: "all",
    search: "",
    sort: "newest",
    view: "grid", // "grid" | "list" — Kotlin defaults to a list; the
    // contract asks for grid/list, grid is the richer first paint.
    entries: [],
    loading: false,
    destroyed: false,
    queueMounted: false,
  };

  // --- Toolbar construction --------------------------------------

  for (const filter of PLAY_FILTERS) {
    const chip = button(
      `chip play-filter-chip${filter.value === state.filter ? " is-active active" : ""}`,
      filter.label,
      `Filter: ${filter.label}`,
    );
    chip.dataset.filter = filter.value;
    chip.setAttribute("aria-pressed", filter.value === state.filter ? "true" : "false");
    chip.addEventListener("click", () => setFilter(filter.value));
    chipsEl.appendChild(chip);
  }

  for (const sort of PLAY_SORTS) {
    const opt = el("option", null, sort.label);
    opt.value = sort.value;
    sortSelect.appendChild(opt);
  }
  sortSelect.value = state.sort;
  sortSelect.addEventListener("change", () => {
    state.sort = sortSelect.value;
    renderEntries();
  });

  searchToggle.addEventListener("click", () => {
    const show = searchRow.hidden;
    searchRow.hidden = !show;
    searchToggle.classList.toggle("is-active", show);
    if (show) {
      searchInput.focus();
    } else if (state.search) {
      searchInput.value = "";
      setSearch("");
    }
  });

  let searchTimer = null;
  searchInput.addEventListener("input", () => {
    searchClear.hidden = !searchInput.value;
    if (searchTimer) clearTimeout(searchTimer);
    searchTimer = setTimeout(() => setSearch(searchInput.value.trim()), SEARCH_DEBOUNCE_MS);
  });
  searchClear.addEventListener("click", () => {
    searchInput.value = "";
    searchClear.hidden = true;
    setSearch("");
    searchInput.focus();
  });

  viewToggle.addEventListener("click", () => {
    state.view = state.view === "grid" ? "list" : "grid";
    viewToggle.textContent = state.view === "grid" ? "List" : "Grid";
    renderEntries();
  });

  refreshBtn.addEventListener("click", () => load());

  // --- Data --------------------------------------------------------

  function setFilter(value) {
    if (!PLAY_FILTERS.some((f) => f.value === value)) return;
    state.filter = value;
    for (const chip of chipsEl.querySelectorAll(".play-filter-chip")) {
      const active = chip.dataset.filter === value;
      chip.classList.toggle("is-active", active);
      chip.classList.toggle("active", active);
      chip.setAttribute("aria-pressed", active ? "true" : "false");
    }
    load();
  }

  function setSearch(value) {
    state.search = value;
    load();
  }

  async function load() {
    if (state.destroyed) return;
    state.loading = true;
    statusEl.textContent = "Loading library…";
    try {
      const entries = await api.listLibrary(state.filter, state.search || null);
      if (state.destroyed) return;
      state.entries = Array.isArray(entries) ? entries : [];
      statusEl.textContent = "";
      renderEntries();
    } catch (err) {
      if (state.destroyed) return;
      state.entries = [];
      statusEl.textContent = "";
      renderError(err);
    } finally {
      state.loading = false;
    }
  }

  // --- Rendering ---------------------------------------------------

  function renderError(err) {
    body.replaceChildren();
    const box = el("div", "empty-state play-empty");
    box.appendChild(el("p", "empty-title", "Couldn't load your library"));
    box.appendChild(
      el("p", "empty-text", err instanceof Error ? err.message : String(err || "")),
    );
    const retry = button("btn btn-primary", "Retry");
    retry.addEventListener("click", () => load());
    box.appendChild(retry);
    body.appendChild(box);
    countEl.textContent = "";
  }

  function renderEmpty() {
    body.replaceChildren();
    const box = el("div", "empty-state play-empty");
    if (state.search || state.filter !== "all") {
      // Kotlin: "No matching downloaded files" while searching.
      box.appendChild(el("p", "empty-title", "No matching downloaded files"));
      box.appendChild(
        el("p", "empty-text", "Try a different search or filter."),
      );
      const clear = button("btn btn-ghost", "Clear search & filters");
      clear.addEventListener("click", () => {
        searchInput.value = "";
        searchClear.hidden = true;
        state.search = "";
        setFilter("all");
      });
      box.appendChild(clear);
    } else {
      // Kotlin: "No files yet" + "Find Videos & Music".
      box.appendChild(el("p", "empty-title", "No files yet"));
      box.appendChild(
        el(
          "p",
          "empty-text",
          "Search YouTube, paste any link, or scan your download folder.",
        ),
      );
      const find = button("btn btn-primary", "Find Videos & Music");
      find.addEventListener("click", () => goToDownload());
      box.appendChild(find);
    }
    body.appendChild(box);
  }

  function goToDownload() {
    if (typeof context.navigate === "function") context.navigate("download");
    else if (typeof context.navigateSubTab === "function") context.navigateSubTab("search");
    else {
      window.dispatchEvent(
        new CustomEvent("app-navigate", { detail: { tab: "download" } }),
      );
    }
  }

  function metaLine(entry) {
    const parts = [];
    const duration = formatDuration(entry.durationSecs);
    if (duration) parts.push(duration);
    const size = formatFilesize(entry.filesize);
    if (size) parts.push(size);
    if (entry.platform) parts.push(String(entry.platform));
    if (entry.playCount > 0) parts.push(`Played ${entry.playCount}×`);
    return parts.join("  |  ");
  }

  function buildThumb(entry, audio) {
    if (audio) {
      // VinylAudioThumbnail equivalent (.vinyl styles in app.css).
      const vinyl = el("div", "vinyl play-vinyl");
      if (entry.thumbnail) {
        const img = el("img");
        img.src = entry.thumbnail;
        img.alt = "";
        img.loading = "lazy";
        img.addEventListener("error", () => img.remove());
        vinyl.appendChild(img);
      } else {
        vinyl.appendChild(el("span", "vinyl-icon", "♪"));
      }
      return vinyl;
    }
    const thumb = el("div", "thumb play-thumb");
    if (entry.thumbnail) {
      const img = el("img");
      img.src = entry.thumbnail;
      img.alt = "";
      img.loading = "lazy";
      img.addEventListener("error", () => img.remove());
      thumb.appendChild(img);
    }
    const duration = formatDuration(entry.durationSecs);
    if (duration) thumb.appendChild(el("span", "badge duration-badge", duration));
    return thumb;
  }

  function buildEntry(entry, index, entries, asRow) {
    const audio = isAudio(entry);
    const node = el(
      asRow ? "div" : "article",
      asRow ? "library-row play-row clickable" : "library-card play-card",
    );
    node.dataset.entryId = entry.id;
    node.tabIndex = 0;
    node.setAttribute("role", "button");
    node.setAttribute("aria-label", `Play ${entry.title || "untitled"}`);

    node.appendChild(buildThumb(entry, audio));

    const main = el("div", asRow ? "row-main" : "card-main");
    const title = el("div", asRow ? "row-title" : "card-title", entry.title || "Untitled");
    main.appendChild(title);
    const meta = metaLine(entry);
    if (meta) main.appendChild(el("div", asRow ? "row-meta" : "card-meta", meta));
    if (!asRow) {
      // Card layout in app.css puts .card-main inside .card-body.
      const cardBody = el("div", "card-body");
      cardBody.appendChild(main);
      node.appendChild(cardBody);
    } else {
      node.appendChild(main);
    }

    const actions = el("div", asRow ? "row-actions" : "card-actions");
    actions.addEventListener("click", (event) => event.stopPropagation());

    // Favourite toggle (Kotlin keeps favourites as a library
    // filter; the star is the Play tab's toggle_favorite surface).
    const fav = button(
      `icon-btn play-fav${entry.favorite ? " is-favorite active" : ""}`,
      entry.favorite ? "★" : "☆",
      entry.favorite ? "Remove from favorites" : "Add to favorites",
    );
    fav.setAttribute("aria-pressed", entry.favorite ? "true" : "false");
    fav.addEventListener("click", () => toggleFavorite(entry, fav));
    actions.appendChild(fav);

    if (!audio) {
      const audioOnly = button("icon-btn play-audio-only", "♪", "Play as Audio (Mini-bar)");
      audioOnly.addEventListener("click", () => playEntry(entry, entries, true));
      actions.appendChild(audioOnly);
    }

    const folder = button("icon-btn play-open-folder", "⌂", "Open Containing Folder");
    folder.addEventListener("click", async () => {
      try {
        await api.openFileLocation(entry.path);
      } catch (err) {
        toast(err instanceof Error ? err.message : String(err), "error");
      }
    });
    actions.appendChild(folder);

    const remove = button("icon-btn play-remove", "×", "Remove from library");
    remove.addEventListener("click", () => removeEntry(entry, node));
    actions.appendChild(remove);

    if (asRow) node.appendChild(actions);
    else main.parentElement.appendChild(actions);

    node.addEventListener("click", () => playEntry(entry, entries, audio));
    node.addEventListener("keydown", (event) => {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        playEntry(entry, entries, audio);
      }
    });
    return node;
  }

  function renderEntries() {
    const entries = sortEntries(state.entries, state.sort);
    countEl.textContent = entries.length > 0 ? `(${entries.length})` : "";
    if (entries.length === 0) {
      renderEmpty();
      return;
    }
    body.replaceChildren();
    const asRow = state.view === "list";
    const container = el(
      "div",
      asRow ? "library-list play-list" : "library-grid play-grid",
    );
    entries.forEach((entry, index) => {
      container.appendChild(buildEntry(entry, index, entries, asRow));
    });
    body.appendChild(container);
  }

  // --- Actions -----------------------------------------------------

  async function toggleFavorite(entry, favBtn) {
    try {
      const nowFavorite = await api.toggleFavorite(entry.id);
      entry.favorite = Boolean(nowFavorite);
      favBtn.textContent = entry.favorite ? "★" : "☆";
      favBtn.classList.toggle("is-favorite", entry.favorite);
      favBtn.classList.toggle("active", entry.favorite);
      favBtn.setAttribute("aria-pressed", entry.favorite ? "true" : "false");
      favBtn.setAttribute(
        "aria-label",
        entry.favorite ? "Remove from favorites" : "Add to favorites",
      );
      // In the Favorites filter an un-favourited entry leaves the view.
      if (state.filter === "favorites" && !entry.favorite) renderEntriesAfterRemoval(entry.id);
    } catch (err) {
      toast(err instanceof Error ? err.message : String(err), "error");
    }
  }

  function renderEntriesAfterRemoval(id) {
    state.entries = state.entries.filter((e) => e.id !== id);
    renderEntries();
  }

  async function removeEntry(entry, node) {
    try {
      const removed = await api.removeLibraryEntry(entry.id);
      if (removed === false) return;
      node.remove();
      renderEntriesAfterRemoval(entry.id);
      toast("Removed from library", "success");
    } catch (err) {
      toast(err instanceof Error ? err.message : String(err), "error");
    }
  }

  /**
   * Click → player (Kotlin onPlayTask(task, completed, audioOnly)):
   * mark the entry played, refresh its play count in place, then
   * hand the entry + the visible queue to the player module via
   * context callback (when main.js supplied one) and the
   * "play-media" event the player listens for.
   */
  async function playEntry(entry, entries, audioOnly) {
    try {
      await api.markPlayed(entry.id);
      entry.playCount = (entry.playCount ?? 0) + 1;
      entry.lastPlayedAt = Math.floor(Date.now() / 1000);
      renderEntries();
    } catch {
      // Playback must not be blocked by bookkeeping failing.
    }
    const detail = {
      entry,
      entries: entries || state.entries,
      index: Math.max(0, (entries || state.entries).indexOf(entry)),
      audioOnly: Boolean(audioOnly),
    };
    const handler =
      context.playMedia || context.onPlay || context.openPlayer || null;
    if (typeof handler === "function") {
      try {
        handler(detail);
      } catch (err) {
        console.error("[snaptube] playMedia handler failed:", err);
      }
    }
    panel.dispatchEvent(new CustomEvent("play-media", { detail, bubbles: true }));
    window.dispatchEvent(new CustomEvent("play-media", { detail }));
  }

  // --- Lifecycle ---------------------------------------------------

  // Refresh when the user (re-)enters the Play tab and when a
  // download completes (its file joins the library). main.js
  // re-dispatches both as DOM CustomEvents on window.
  const onTabChanged = (event) => {
    if (event.detail?.tab === "play" || event.detail?.tab == null) load();
  };
  const onDownloadEvent = (event) => {
    const payload = event.detail?.payload ?? event.detail ?? {};
    if (payload && typeof payload === "object" && "jobCompleted" in payload) {
      load();
    }
  };
  window.addEventListener("tab-changed", onTabChanged);
  window.addEventListener("download-event", onDownloadEvent);

  // Mount the queue section (Downloading) alongside the library.
  mountQueue(queueMountEl, context).then((mounted) => {
    state.queueMounted = mounted;
  });

  load();

  const controller = {
    refresh: load,
    setFilter,
    getEntries: () => [...state.entries],
    destroy() {
      state.destroyed = true;
      if (searchTimer) clearTimeout(searchTimer);
      window.removeEventListener("tab-changed", onTabChanged);
      window.removeEventListener("download-event", onDownloadEvent);
    },
  };
  return controller;
}

// Conventional mount names main.js tries for the Play tab module.
export const mountPlay = mountPlayTab;
export const mountLibrary = mountPlayTab;
export const mount = mountPlayTab;
export const init = mountPlayTab;

export default mountPlayTab;
