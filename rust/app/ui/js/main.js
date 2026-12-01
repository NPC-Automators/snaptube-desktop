// main.js — Snaptube Desktop app bootstrap.
//
// Responsibilities (port of the shell behaviour in Main.kt / SnaptubeTheme.kt):
//   * Tab routing:        Download | Play | Settings            (MainTab)
//   * Sub-tab routing:    Search | YouTube | Music | More | Sub (DownloadSubTab,
//                         inside the Download tab only)
//   * Theme:              applied from AppSettings.theme ("Dark" | "Light" |
//                         "System") as [data-theme="dark"|"light"] on <html>;
//                         dark is the default (Kotlin default: Dark, 3 concurrent,
//                         192 kbps — see snaptube-db settings.rs).
//   * Mounting:           imports and mounts every tab module; each module is
//                         optional/defensive so one broken panel never kills
//                         the whole shell.
//   * Global error toast: window "error" / "unhandledrejection" events and the
//                         "app-toast" CustomEvent all funnel into one toast
//                         stack (the SnackbarHost equivalent from Main.kt).
//   * Tauri events:       "download-event" and "deep-link" are subscribed via
//                         js/api.js wrappers ONLY (never window.__TAURI__
//                         directly) and re-dispatched as DOM CustomEvents for
//                         the tab modules.
//
// Vanilla ES module, no framework, no CDN. All backend access goes through
// ./api.js invoke wrappers.

import * as api from "./api.js";

// ---------------------------------------------------------------------------
// Constants (mirror MediaModels.kt)
// ---------------------------------------------------------------------------

/** Main tabs, in bottom-bar order: Download, Play, Settings. */
export const MAIN_TABS = ["download", "play", "settings"];

/** Download-tab sub-tabs, in order: Search, YouTube, Music, More, Sub. */
export const DOWNLOAD_SUB_TABS = ["search", "youtube", "music", "more", "sub"];

/** Aliases accepted in hashes / data attributes for the "Sub" sub-tab. */
const SUB_TAB_ALIASES = { subs: "sub", subscription: "sub", subscriptions: "sub" };

const DEFAULT_TAB = "download";
const DEFAULT_SUB_TAB = "search";

// ---------------------------------------------------------------------------
// Small DOM helpers
// ---------------------------------------------------------------------------

function $(selector, root = document) {
  return root.querySelector(selector);
}

function $all(selector, root = document) {
  return Array.from(root.querySelectorAll(selector));
}

function firstExisting(selectors, root = document) {
  for (const selector of selectors) {
    const el = $(selector, root);
    if (el) return el;
  }
  return null;
}

/** Panel element for a main tab, across the index.html naming conventions. */
function tabPanel(tab) {
  return firstExisting([
    `[data-tab-panel="${tab}"]`,
    `#tab-${tab}`,
    `#panel-${tab}`,
    `#${tab}-tab`,
    `#${tab}-panel`,
  ]);
}

/** Panel element for a Download sub-tab. */
function subTabPanel(subTab) {
  return firstExisting([
    `[data-subtab-panel="${subTab}"]`,
    `#subtab-${subTab}`,
    `#sub-${subTab}`,
    `#${subTab}-panel`,
  ]);
}

function normalizeTab(value) {
  const tab = String(value || "").trim().toLowerCase();
  return MAIN_TABS.includes(tab) ? tab : null;
}

function normalizeSubTab(value) {
  let sub = String(value || "").trim().toLowerCase();
  if (SUB_TAB_ALIASES[sub]) sub = SUB_TAB_ALIASES[sub];
  return DOWNLOAD_SUB_TABS.includes(sub) ? sub : null;
}

// ---------------------------------------------------------------------------
// Toast stack (SnackbarHost equivalent)
// ---------------------------------------------------------------------------

const TOAST_TIMEOUT_MS = 4200;
let toastContainer = null;

function ensureToastContainer() {
  if (toastContainer && document.body.contains(toastContainer)) {
    return toastContainer;
  }
  toastContainer =
    $("#toast-container") || $("#toasts") || $(".toast-container");
  if (!toastContainer) {
    toastContainer = document.createElement("div");
    toastContainer.id = "toast-container";
    toastContainer.className = "toast-container";
    toastContainer.setAttribute("role", "status");
    toastContainer.setAttribute("aria-live", "polite");
    document.body.appendChild(toastContainer);
  }
  return toastContainer;
}

/**
 * Show a toast. Accepts a string, an Error, or { message, type } where
 * type is "info" | "error" | "success". Text is set via textContent only —
 * messages routinely contain URLs and backend error strings.
 */
export function showToast(input, type = "info") {
  let message = "";
  let kind = type;
  if (input instanceof Error) {
    message = input.message || String(input);
    kind = "error";
  } else if (input && typeof input === "object") {
    message = input.message || input.error || "";
    if (input.type) kind = input.type;
  } else if (input != null) {
    message = String(input);
  }
  if (!message) return;

  const container = ensureToastContainer();
  const toast = document.createElement("div");
  toast.className = `toast toast-${kind}`;
  toast.dataset.type = kind;

  const text = document.createElement("span");
  text.className = "toast-message";
  text.textContent = message;
  toast.appendChild(text);

  const close = document.createElement("button");
  close.type = "button";
  close.className = "toast-close";
  close.textContent = "×";
  close.setAttribute("aria-label", "Dismiss");
  close.addEventListener("click", () => dismiss());
  toast.appendChild(close);

  let timer = null;
  const dismiss = () => {
    if (timer !== null) clearTimeout(timer);
    toast.remove();
  };
  timer = setTimeout(dismiss, TOAST_TIMEOUT_MS);

  container.appendChild(toast);
}

/** Global error hookup: uncaught errors + rejected promises become toasts. */
function installGlobalErrorToasts() {
  window.addEventListener("error", (event) => {
    const message =
      (event.error && event.error.message) || event.message || "";
    if (message) {
      console.error("[snaptube] uncaught error:", event.error || message);
      showToast(message, "error");
    }
  });

  window.addEventListener("unhandledrejection", (event) => {
    const reason = event.reason;
    const message =
      (reason instanceof Error && reason.message) ||
      (typeof reason === "string" && reason) ||
      "Something went wrong.";
    console.error("[snaptube] unhandled rejection:", reason);
    showToast(message, "error");
  });

  // Modules report user-facing messages by dispatching:
  //   window.dispatchEvent(new CustomEvent("app-toast",
  //     { detail: { message: "...", type: "error" } }))
  // (a bare string detail works too). "toast" is accepted as an alias.
  const onToastEvent = (event) => showToast(event.detail);
  window.addEventListener("app-toast", onToastEvent);
  window.addEventListener("toast", onToastEvent);
}

// ---------------------------------------------------------------------------
// Theme (SnaptubeTheme.kt: Dark / Light / System)
// ---------------------------------------------------------------------------

const systemDarkQuery =
  typeof window.matchMedia === "function"
    ? window.matchMedia("(prefers-color-scheme: dark)")
    : null;

/** The raw theme value from settings: "dark" | "light" | "system". */
let themeSetting = "dark";

/** Resolve a settings theme value to the concrete "dark" | "light" applied. */
function resolveTheme(value) {
  const v = String(value || "dark").trim().toLowerCase();
  if (v === "light") return "light";
  if (v === "system") {
    return systemDarkQuery && systemDarkQuery.matches ? "dark" : "light";
  }
  return "dark"; // "dark" and anything unknown fall back to the dark default.
}

/**
 * Apply a theme value ("Dark" | "Light" | "System", any casing) from
 * settings. The CSS keys off [data-theme="light"]; dark is the default.
 */
export function applyTheme(value) {
  if (value != null && value !== "") themeSetting = String(value).toLowerCase();
  const resolved = resolveTheme(themeSetting);
  document.documentElement.dataset.theme = resolved;
  document.documentElement.style.colorScheme = resolved;
  return resolved;
}

if (systemDarkQuery) {
  const onSystemThemeChange = () => {
    if (themeSetting === "system") applyTheme();
  };
  if (typeof systemDarkQuery.addEventListener === "function") {
    systemDarkQuery.addEventListener("change", onSystemThemeChange);
  } else if (typeof systemDarkQuery.addListener === "function") {
    systemDarkQuery.addListener(onSystemThemeChange); // older WebViews
  }
}

/** Load settings through api.js and apply the saved theme. Never throws. */
async function loadAndApplySettings() {
  if (typeof api.getSettings !== "function") return null;
  try {
    const settings = await api.getSettings();
    if (settings && settings.theme != null) applyTheme(settings.theme);
    // Let modules (e.g. the settings tab) pick up the loaded settings.
    window.dispatchEvent(new CustomEvent("settings-loaded", { detail: settings }));
    return settings;
  } catch (err) {
    console.warn("[snaptube] failed to load settings:", err);
    return null;
  }
}

// ---------------------------------------------------------------------------
// Routing
// ---------------------------------------------------------------------------

const route = { tab: DEFAULT_TAB, subTab: DEFAULT_SUB_TAB };

export function currentRoute() {
  return { ...route };
}

function syncHash() {
  const hash =
    route.tab === "download"
      ? `#/${route.tab}/${route.subTab}`
      : `#/${route.tab}`;
  if (window.location.hash !== hash) {
    // replaceState, not location.hash: no scroll jump, no extra history spam
    // beyond the navigation the user actually made.
    history.replaceState(null, "", hash);
  }
}

function renderRoute() {
  for (const tab of MAIN_TABS) {
    const active = tab === route.tab;
    for (const btn of $all(
      `[data-tab="${tab}"], [data-main-tab="${tab}"]`
    )) {
      btn.classList.toggle("active", active);
      btn.setAttribute("aria-selected", active ? "true" : "false");
    }
    const panel = tabPanel(tab);
    if (panel) {
      panel.hidden = !active;
      panel.classList.toggle("active", active);
    }
  }

  for (const sub of DOWNLOAD_SUB_TABS) {
    const active = route.tab === "download" && sub === route.subTab;
    for (const btn of $all(
      `[data-subtab="${sub}"], [data-sub-tab="${sub}"]`
    )) {
      btn.classList.toggle("active", active);
      btn.setAttribute("aria-selected", active ? "true" : "false");
    }
    const panel = subTabPanel(sub);
    if (panel && route.tab === "download") {
      panel.hidden = !active;
      panel.classList.toggle("active", active);
    }
  }
}

/** Switch the main tab (Download | Play | Settings). */
export function navigate(tabValue) {
  const tab = normalizeTab(tabValue);
  if (!tab) return;
  const changed = tab !== route.tab;
  route.tab = tab;
  // Main.kt: leaving Settings resets the settings screen stack to HOME;
  // the settings module owns its screens, so just notify it.
  if (changed && tab !== "settings") {
    window.dispatchEvent(new CustomEvent("settings-reset"));
  }
  renderRoute();
  syncHash();
  if (changed) {
    window.dispatchEvent(
      new CustomEvent("tab-changed", { detail: { ...route } })
    );
  }
}

/** Switch the Download sub-tab; always lands on the Download tab. */
export function navigateSubTab(subValue) {
  const sub = normalizeSubTab(subValue);
  if (!sub) return;
  const changed = sub !== route.subTab || route.tab !== "download";
  route.subTab = sub;
  route.tab = "download";
  renderRoute();
  syncHash();
  if (changed) {
    window.dispatchEvent(
      new CustomEvent("subtab-changed", { detail: { ...route } })
    );
  }
}

/** Parse "#/download/music", "#/play", "#/settings/vault", … */
function routeFromHash() {
  const parts = window.location.hash
    .replace(/^#\/?/, "")
    .split("/")
    .filter(Boolean)
    .map((p) => decodeURIComponent(p).toLowerCase());
  if (parts.length === 0) return;
  const tab = normalizeTab(parts[0]);
  if (!tab) return;
  route.tab = tab;
  if (tab === "download" && parts[1]) {
    const sub = normalizeSubTab(parts[1]);
    if (sub) route.subTab = sub;
  } else if (tab === "settings" && parts[1]) {
    // Settings sub-screens (vault, trash, theme, …) belong to the settings
    // module; forward the requested screen name.
    window.dispatchEvent(
      new CustomEvent("settings-navigate", { detail: { screen: parts[1] } })
    );
  }
  renderRoute();
}

function installRouting() {
  // Bottom bar: [data-tab] buttons (Download / Play / Settings).
  for (const btn of $all("[data-tab], [data-main-tab]")) {
    const tab = normalizeTab(btn.dataset.tab || btn.dataset.mainTab);
    if (!tab) continue;
    btn.addEventListener("click", () => navigate(tab));
  }
  // Download sub-tab bar: [data-subtab] buttons.
  for (const btn of $all("[data-subtab], [data-sub-tab]")) {
    const sub = normalizeSubTab(btn.dataset.subtab || btn.dataset.subTab);
    if (!sub) continue;
    btn.addEventListener("click", () => navigateSubTab(sub));
  }
  window.addEventListener("hashchange", routeFromHash);
  // Programmatic navigation from other modules.
  window.addEventListener("app-navigate", (event) => {
    const detail = event.detail || {};
    if (detail.subTab) navigateSubTab(detail.subTab);
    else if (detail.tab) navigate(detail.tab);
  });
}

// ---------------------------------------------------------------------------
// Active-download badge on the Play tab (Main.kt bottom bar badge)
// ---------------------------------------------------------------------------

function updateDownloadBadge(count) {
  const badge = firstExisting([
    '[data-tab="play"] .tab-badge',
    '[data-main-tab="play"] .tab-badge',
    "#play-tab-badge",
  ]);
  if (!badge) return;
  badge.hidden = !(count > 0);
  badge.textContent = count > 0 ? String(Math.min(count, 9)) : "";
}

async function refreshDownloadBadge() {
  if (typeof api.listDownloads !== "function") return;
  try {
    const jobs = await api.listDownloads(null);
    if (!Array.isArray(jobs)) return;
    const active = jobs.filter((j) =>
      ["queued", "running"].includes(String(j.status || "").toLowerCase())
    ).length;
    updateDownloadBadge(active);
  } catch {
    // Badge is best-effort; download modules render the real queue state.
  }
}

// ---------------------------------------------------------------------------
// Tauri event wiring (via api.js wrappers only)
// ---------------------------------------------------------------------------

function installEventBridges() {
  // Download progress/state: engine "download-event" -> DOM "download-event"
  // so play/download modules can listen without touching Tauri themselves.
  const onDownload =
    api.onDownloadEvent || api.listenDownloadEvent || api.onDownload;
  if (typeof onDownload === "function") {
    Promise.resolve(
      onDownload((payload) => {
        window.dispatchEvent(
          new CustomEvent("download-event", { detail: payload })
        );
        refreshDownloadBadge();
      })
    ).catch((err) => console.warn("[snaptube] download-event listen failed:", err));
  }

  // Deep links (snaptube://…): the Tauri layer forwards them as the
  // "deep-link" event and auto-enqueues Download actions itself; the shell
  // only routes the UI — a shared/opened link lands on Download/Search,
  // a queued download lands on Play (matching Main.kt's deep-link handling).
  const onDeepLink = api.onDeepLink || api.listenDeepLink;
  if (typeof onDeepLink === "function") {
    Promise.resolve(
      onDeepLink((payload) => {
        window.dispatchEvent(
          new CustomEvent("deep-link", { detail: payload })
        );
        const action =
          payload && typeof payload === "object"
            ? String(payload.action || payload.type || "").toLowerCase()
            : "";
        if (action === "download") navigate("play");
        else navigateSubTab("search");
      })
    ).catch((err) => console.warn("[snaptube] deep-link listen failed:", err));
  }
}

// ---------------------------------------------------------------------------
// Tab module mounting
// ---------------------------------------------------------------------------

/**
 * Candidate modules per surface. The first path that imports wins; mount
 * functions are tried under their conventional names and receive
 * (rootElement, context). A module that self-mounts on import is fine too —
 * absence of a known export is not an error.
 */
const MODULE_PLAN = [
  {
    key: "download",
    tab: "download",
    paths: ["./download.js", "./download-tab.js", "./tabs/download.js"],
    mounts: ["mountDownload", "mountDownloadTab", "mount", "init"],
  },
  {
    key: "search",
    tab: "download",
    subTab: "search",
    paths: ["./search.js", "./tabs/search.js", "./download/search.js"],
    mounts: ["mountSearch", "mount", "init"],
  },
  {
    key: "youtube",
    tab: "download",
    subTab: "youtube",
    paths: ["./youtube.js", "./tabs/youtube.js", "./download/youtube.js"],
    mounts: ["mountYouTube", "mountYoutube", "mount", "init"],
  },
  {
    key: "music",
    tab: "download",
    subTab: "music",
    paths: ["./music.js", "./tabs/music.js", "./download/music.js"],
    mounts: ["mountMusic", "mount", "init"],
  },
  {
    key: "more",
    tab: "download",
    subTab: "more",
    paths: ["./more.js", "./tabs/more.js", "./download/more.js"],
    mounts: ["mountMore", "mount", "init"],
  },
  {
    key: "sub",
    tab: "download",
    subTab: "sub",
    paths: [
      "./sub.js",
      "./subscriptions.js",
      "./tabs/sub.js",
      "./tabs/subscriptions.js",
      "./download/sub.js",
    ],
    mounts: ["mountSub", "mountSubscriptions", "mount", "init"],
  },
  {
    key: "play",
    tab: "play",
    paths: ["./play.js", "./play-tab.js", "./library.js", "./tabs/play.js"],
    mounts: ["mountPlay", "mountPlayTab", "mountLibrary", "mount", "init"],
  },
  {
    key: "player",
    tab: "play",
    paths: ["./player.js", "./tabs/player.js"],
    mounts: ["mountPlayer", "mount", "init"],
  },
  {
    key: "format-sheet",
    paths: ["./format-sheet.js", "./formatSheet.js", "./components/format-sheet.js"],
    mounts: ["mountFormatSheet", "mount", "init"],
  },
  {
    key: "settings",
    tab: "settings",
    paths: ["./settings.js", "./settings-tab.js", "./tabs/settings.js"],
    mounts: ["mountSettings", "mountSettingsTab", "mount", "init"],
  },
];

function moduleRoot(entry) {
  if (entry.subTab) return subTabPanel(entry.subTab) || tabPanel(entry.tab);
  if (entry.tab) return tabPanel(entry.tab);
  return document.body;
}

async function mountModule(entry, context) {
  let mod = null;
  for (const path of entry.paths) {
    try {
      mod = await import(path);
      break;
    } catch {
      mod = null; // not this path — try the next convention
    }
  }
  if (!mod) return; // module not present in this build; shell still works

  const fn =
    entry.mounts.map((name) => mod[name]).find((f) => typeof f === "function") ||
    (typeof mod.default === "function" ? mod.default : null);
  if (!fn) return; // self-mounting module

  try {
    await fn(moduleRoot(entry), context);
  } catch (err) {
    console.error(`[snaptube] mounting "${entry.key}" failed:`, err);
    showToast(err, "error");
  }
}

async function mountAllModules(context) {
  await Promise.allSettled(
    MODULE_PLAN.map((entry) => mountModule(entry, context))
  );
}

// ---------------------------------------------------------------------------
// Bootstrap
// ---------------------------------------------------------------------------

let booted = false;

async function boot() {
  if (booted) return;
  booted = true;

  // Dark is the Kotlin default; apply it before settings load so there is
  // no light flash, then re-apply from the persisted settings.
  applyTheme("dark");
  installGlobalErrorToasts();
  ensureToastContainer();
  installRouting();
  routeFromHash();
  renderRoute();

  const context = {
    api,
    showToast,
    navigate,
    navigateSubTab,
    applyTheme,
    currentRoute,
  };

  // Public handle for modules / debugging, mirroring the exports above.
  window.SnaptubeApp = {
    navigate,
    navigateSubTab,
    showToast,
    applyTheme,
    currentRoute,
  };

  // Theme comes from settings; a saved-settings change re-applies it live.
  window.addEventListener("settings-updated", (event) => {
    const settings = event.detail;
    if (settings && settings.theme != null) applyTheme(settings.theme);
  });
  window.addEventListener("theme-changed", (event) => {
    const theme =
      event.detail && (event.detail.theme || event.detail.value || event.detail);
    if (typeof theme === "string") applyTheme(theme);
  });

  installEventBridges();

  const settings = await loadAndApplySettings();
  if (settings) context.settings = settings;

  await mountAllModules(context);
  refreshDownloadBadge();
}

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", () => {
    boot().catch((err) => {
      console.error("[snaptube] bootstrap failed:", err);
      showToast(err, "error");
    });
  });
} else {
  boot().catch((err) => {
    console.error("[snaptube] bootstrap failed:", err);
    showToast(err, "error");
  });
}
