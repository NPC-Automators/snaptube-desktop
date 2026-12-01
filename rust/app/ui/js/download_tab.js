// download_tab.js — Download tab container.
//
// Port of the container half of the Kotlin `DownloadTabScreen`
// (ui/download/DownloadTabScreen.kt): it owns *only* the sub-tab bar
// and the panel switch — Search | YouTube | Music | More | Sub
// (model.DownloadSubTab, in that order) — and delegates everything
// inside a panel to that panel's own module.
//
// The markup it drives lives in index.html:
//
//   <nav class="sub-tabs" id="download-subtabs" role="tablist">
//     <button class="sub-tab" id="subtab-btn-search"
//             aria-controls="subtab-search" data-subtab="search">Search</button>
//     … youtube / music / more / sub …
//   </nav>
//   <section class="subtab-panel" id="subtab-search" data-subpanel="search">
//     <div class="panel-container" id="search-container"></div>
//   </section>
//   …
//
// Contract notes:
//   * Vanilla ES module, no framework, no CDN.
//   * This module never talks to Tauri: it makes no invoke calls at
//     all (panels reach the backend only through js/api.js wrappers).
//   * Panels are wired in by the caller (js/main.js), either by
//     passing a `panels` map to initDownloadTab() or by listening for
//     the DOM events below. The container imports no panel module, so
//     a missing / not-yet-loaded panel can never break switching.
//
// Panel lifecycle (per panel object, every hook optional):
//   mount(containerEl, context)  — once, the first time it is shown
//   show(context)                — every time it becomes visible
//   hide()                       — every time another panel replaces it
//   setVisible(visible)          — the whole Download tab was shown/hidden
//
// DOM events (dispatched on the Download tab root, bubbling):
//   "download-subtab-change"  detail { subtab, previous, label }
//   "subtab-show"             detail { subtab }   (after the switch)
//   "subtab-hide"             detail { subtab }   (before the switch)
// Panels may also *request* navigation, mirroring the Kotlin
// callbacks (e.g. the Search panel's featured-platform chips call
// onSubTabSelected(MORE), and Search/YouTube/Sub ask the container to
// open the channel explorer for a channel):
//   dispatch "navigate-download-subtab"  detail { subtab } | "more"
//   dispatch "open-channel"              detail { name, url }
// The container honours both; "open-channel" is additionally forwarded
// to the optional `onOpenChannel(name, url)` init option, which is
// where main.js hooks the channel-explorer dialog (in Kotlin the
// dialog state — `activeChannel` — lives in this container).

/** Sub-tabs in Kotlin `DownloadSubTab.entries` order. */
export const DOWNLOAD_SUBTABS = Object.freeze([
  Object.freeze({
    id: "search",
    label: "Search",
    buttonId: "subtab-btn-search",
    panelId: "subtab-search",
    containerId: "search-container",
  }),
  Object.freeze({
    id: "youtube",
    label: "YouTube",
    buttonId: "subtab-btn-youtube",
    panelId: "subtab-youtube",
    containerId: "youtube-container",
  }),
  Object.freeze({
    id: "music",
    label: "Music",
    buttonId: "subtab-btn-music",
    panelId: "subtab-music",
    containerId: "music-container",
  }),
  Object.freeze({
    id: "more",
    label: "More",
    buttonId: "subtab-btn-more",
    panelId: "subtab-more",
    containerId: "more-container",
  }),
  Object.freeze({
    id: "sub",
    label: "Sub",
    buttonId: "subtab-btn-sub",
    panelId: "subtab-sub",
    // index.html names the Sub panel's container for its content.
    containerId: "subscriptions-container",
  }),
]);

const SUBTAB_IDS = new Set(DOWNLOAD_SUBTABS.map((tab) => tab.id));

/** True when `id` is one of the five Download sub-tab ids. */
export function isDownloadSubTab(id) {
  return SUBTAB_IDS.has(id);
}

/** The sub-tab descriptor for `id`, or null when unknown. */
export function downloadSubTab(id) {
  return DOWNLOAD_SUBTABS.find((tab) => tab.id === id) ?? null;
}

// The most recently initialised controller, so other modules can
// navigate without holding a reference (e.g. a deep link landing on
// the Music panel). Set by initDownloadTab(), cleared by destroy().
let activeController = null;

/**
 * Programmatically select a sub-tab on the live Download tab.
 * Returns true when a controller existed and the id was valid.
 */
export function selectDownloadSubTab(id, options = {}) {
  if (!activeController || !isDownloadSubTab(id)) return false;
  activeController.select(id, options);
  return true;
}

/** Id of the currently selected sub-tab, or null before init. */
export function activeDownloadSubTab() {
  return activeController ? activeController.getActive() : null;
}

/**
 * Wire the Download sub-tab bar in index.html.
 *
 * @param {object} [options]
 * @param {HTMLElement} [options.root]  Download tab section
 *   (default: #tab-download, falling back to document).
 * @param {string} [options.initial]    Sub-tab to show first
 *   (default: the button marked .is-active in the markup, else "search").
 * @param {Object<string, object>} [options.panels]
 *   Panel lifecycle objects keyed by sub-tab id (see header comment).
 * @param {object} [options.context]    Shared handlers/context handed
 *   verbatim to panel mount()/show() hooks (requestDownload, playMedia,
 *   openChannel, … — owned by main.js, merely forwarded here).
 * @param {(id: string, previous: string|null) => void} [options.onChange]
 * @param {(name: string, url: string) => void} [options.onOpenChannel]
 * @returns {{select: Function, getActive: Function, registerPanel: Function,
 *            openChannel: Function, setVisible: Function, destroy: Function}}
 */
export function initDownloadTab(options = {}) {
  const doc = document;
  const root =
    options.root ?? doc.getElementById("tab-download") ?? doc.body;

  const panels = new Map(Object.entries(options.panels ?? {}));
  const mounted = new Set();
  const context = options.context ?? {};
  const abort = new AbortController();
  const { signal } = abort;

  // Resolve the static markup once; a sub-tab whose button or panel is
  // absent is skipped rather than breaking the remaining four.
  const tabs = [];
  for (const def of DOWNLOAD_SUBTABS) {
    const button =
      root.querySelector?.(`[data-subtab="${def.id}"]`) ??
      doc.getElementById(def.buttonId);
    const panel =
      root.querySelector?.(`[data-subpanel="${def.id}"]`) ??
      doc.getElementById(def.panelId);
    if (!button || !panel) continue;
    const container =
      panel.querySelector(".panel-container") ??
      doc.getElementById(def.containerId) ??
      panel;
    tabs.push({ ...def, button, panel, container });
  }

  let activeId =
    (isDownloadSubTab(options.initial) && options.initial) ||
    tabs.find((tab) => tab.button.classList.contains("is-active"))?.id ||
    tabs.find((tab) => !tab.panel.hidden)?.id ||
    tabs[0]?.id ||
    null;
  let destroyed = false;

  function emit(type, detail) {
    root.dispatchEvent(new CustomEvent(type, { detail, bubbles: true }));
  }

  function callPanelHook(id, hook, ...args) {
    const panel = panels.get(id);
    if (!panel || typeof panel[hook] !== "function") return;
    try {
      panel[hook](...args);
    } catch (err) {
      // One broken panel must not wedge the switcher for the others.
      console.error(`download_tab: panel "${id}" ${hook}() failed`, err);
    }
  }

  function mountIfNeeded(tab) {
    if (mounted.has(tab.id)) return;
    mounted.add(tab.id);
    callPanelHook(tab.id, "mount", tab.container, context);
  }

  function applySelection(next, { focus = false } = {}) {
    for (const tab of tabs) {
      const selected = tab.id === next.id;
      tab.button.classList.toggle("is-active", selected);
      tab.button.setAttribute("aria-selected", selected ? "true" : "false");
      // Roving tabindex, matching the main tab bar in index.html.
      tab.button.tabIndex = selected ? 0 : -1;
      tab.panel.classList.toggle("is-active", selected);
      tab.panel.hidden = !selected;
      if (selected && focus) tab.button.focus();
    }
  }

  /**
   * Switch to sub-tab `id`. Unknown ids and re-selecting the current
   * panel are no-ops (re-selection still refocuses with {focus:true}).
   */
  function select(id, selectOptions = {}) {
    if (destroyed || !isDownloadSubTab(id)) return;
    const next = tabs.find((tab) => tab.id === id);
    if (!next) return;

    if (id === activeId) {
      applySelection(next, selectOptions);
      return;
    }

    const previous = activeId;
    if (previous) {
      emit("subtab-hide", { subtab: previous });
      callPanelHook(previous, "hide");
    }

    activeId = id;
    applySelection(next, selectOptions);
    // Lazy first activation: a feed/shelf panel only loads its data
    // when the user actually visits it, as in the Compose `when`.
    mountIfNeeded(next);
    callPanelHook(id, "show", context);
    emit("subtab-show", { subtab: id });
    emit("download-subtab-change", {
      subtab: id,
      previous,
      label: next.label,
    });
    if (typeof options.onChange === "function") {
      options.onChange(id, previous);
    }
  }

  // --- Wiring -------------------------------------------------------

  for (const tab of tabs) {
    tab.button.addEventListener(
      "click",
      () => select(tab.id),
      { signal },
    );
  }

  // ARIA tablist keyboard pattern: arrows move + activate, Home/End
  // jump to the ends. Activation follows focus (Compose: a tap both
  // focuses and selects the sub-tab).
  const tablist = doc.getElementById("download-subtabs") ?? root;
  tablist.addEventListener(
    "keydown",
    (event) => {
      if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) {
        return;
      }
      const index = tabs.findIndex((tab) => tab.id === activeId);
      if (index < 0) return;
      let nextIndex;
      if (event.key === "Home") nextIndex = 0;
      else if (event.key === "End") nextIndex = tabs.length - 1;
      else if (event.key === "ArrowRight") {
        nextIndex = (index + 1) % tabs.length;
      } else {
        nextIndex = (index - 1 + tabs.length) % tabs.length;
      }
      event.preventDefault();
      select(tabs[nextIndex].id, { focus: true });
    },
    { signal },
  );

  // Cross-panel navigation requests (see header comment).
  root.addEventListener(
    "navigate-download-subtab",
    (event) => {
      const id =
        typeof event.detail === "string"
          ? event.detail
          : event.detail?.subtab;
      if (isDownloadSubTab(id)) select(id);
    },
    { signal },
  );

  root.addEventListener(
    "open-channel",
    (event) => {
      const { name, url } = event.detail ?? {};
      if (typeof url === "string" && url) openChannel(name, url);
    },
    { signal },
  );

  // When main.js switches the *main* tab away/back, let the visible
  // panel pause/resume (e.g. the YouTube feed's previews).
  doc.addEventListener(
    "main-tab-change",
    (event) => setVisible(event.detail?.tab === "download"),
    { signal },
  );

  // --- Controller ---------------------------------------------------

  function openChannel(name, url) {
    if (typeof url !== "string" || !url) return;
    const channelName = typeof name === "string" && name ? name : "Channel";
    if (typeof options.onOpenChannel === "function") {
      options.onOpenChannel(channelName, url);
    } else if (typeof context.openChannel === "function") {
      context.openChannel(channelName, url);
    }
    // If nobody consumed it above, the event still reached any dialog
    // module listening on the root — nothing else for the container
    // to do; in Kotlin this only set the dialog state.
  }

  function setVisible(visible) {
    if (activeId) {
      callPanelHook(activeId, "setVisible", Boolean(visible));
    }
  }

  const controller = {
    select,
    getActive: () => activeId,
    /** Register (or replace) a panel's lifecycle hooks after init. */
    registerPanel(id, panel) {
      if (!isDownloadSubTab(id) || !panel) return;
      panels.set(id, panel);
      // Registered late for the already-visible panel: mount it now
      // so it does not sit empty until the next switch.
      if (id === activeId) {
        const tab = tabs.find((entry) => entry.id === id);
        if (tab) {
          mountIfNeeded(tab);
          callPanelHook(id, "show", context);
        }
      }
    },
    openChannel,
    setVisible,
    destroy() {
      destroyed = true;
      abort.abort();
      if (activeController === controller) activeController = null;
    },
  };

  // Initial paint: honour the markup/option choice, mount only that
  // one panel, and announce it so listeners start in sync.
  if (activeId) {
    const initial = tabs.find((tab) => tab.id === activeId);
    applySelection(initial);
    mountIfNeeded(initial);
    callPanelHook(activeId, "show", context);
    emit("subtab-show", { subtab: activeId });
    emit("download-subtab-change", {
      subtab: activeId,
      previous: null,
      label: initial.label,
    });
  }

  activeController = controller;
  return controller;
}

export default initDownloadTab;
