// settings.js — Settings tab panel.
//
// Port of the Kotlin `SettingsTabScreen` (ui/settings/SettingsTabScreen.kt),
// scoped to the settings panel proper:
//   * Theme select                — ThemeSettingsView / ThemeMode
//                                   (Dark | Light | System; Kotlin default Dark)
//   * Download directory + pick   — DownloadSettingsView's "Download Path"
//                                   row (OutlinedTextField + Browse, which in
//                                   Kotlin opened a JFileChooser; here the
//                                   Tauri `pick_download_dir` command)
//   * Concurrency                 — "Max Concurrent Downloads" slider,
//                                   1..5, Kotlin default 3
//   * Classic MP3 bitrate         — "Default Classic MP3 Bitrate" chips,
//                                   128 | 192 | 320 kbps, default 192
//   * Clipboard monitor toggle    — "Clipboard Video URL Monitor" switch
//                                   (detects copied video URLs), default on
//   * Cookies path                — AccountCookiesView: optional Netscape
//                                   cookies.txt for authenticated downloads,
//                                   with a clear action
//   * Tool status display         — AboutDiagnosticsView's "Runtime
//                                   Toolchain" card (yt-dlp / FFmpeg), plus
//                                   uv, from the `get_tool_status` command
//   * Extension install buttons   — BrowserExtensionView: one install
//                                   button per supported browser, plus the
//                                   local bridge status line (port 17420)
//
// Contract notes (rust/CONTRACT.md):
//   * Vanilla ES module, no framework, no CDN.
//   * Backend access ONLY through the js/api.js wrappers (`api` object) —
//     never window.__TAURI__ directly.
//   * Settings cross the Tauri boundary as the snaptube-db `AppSettings`
//     shape, serde camelCase:
//       { theme, downloadDir, concurrentLimit, mp3Bitrate,
//         clipboardMonitor, cookiesPath, language }
//     Every save sends the whole object back, so fields this panel does
//     not edit (e.g. language) survive a round-trip untouched.
//   * Like the Kotlin screen — where every control called
//     `downloadManager.updateSettings { it.copy(...) }` immediately —
//     each change here persists at once via api.saveSettings(), and a
//     "settings-updated" DOM event is dispatched so main.js re-applies
//     the theme live.
//
// Mounting: main.js imports this module and calls mountSettings(root,
// context) with the Settings tab panel element; the panel renders into
// #settings-container when present. If the module is loaded without
// main.js calling it, it self-mounts into #settings-container on
// DOMContentLoaded.

import { api } from "./api.js";

// ---------------------------------------------------------------------------
// Constants (mirror MediaModels.kt / snaptube-db settings.rs)
// ---------------------------------------------------------------------------

/** ThemeMode entries, in Kotlin order, with their display labels. */
export const THEMES = Object.freeze([
  Object.freeze({ value: "Dark", label: "Dark" }),
  Object.freeze({ value: "Light", label: "Light" }),
  Object.freeze({ value: "System", label: "System" }),
]);

/** "Default Classic MP3 Bitrate" chip values (kbps). */
export const MP3_BITRATES = Object.freeze([128, 192, 320]);

/** Concurrency slider bounds (Kotlin: coerceIn(1, 5), steps over 1f..5f). */
export const CONCURRENCY_MIN = 1;
export const CONCURRENCY_MAX = 5;

/** Fallbacks matching the Kotlin / db defaults, used before load and
 *  whenever the backend omits a field. */
export const DEFAULT_SETTINGS = Object.freeze({
  theme: "Dark",
  downloadDir: "",
  concurrentLimit: 3,
  mp3Bitrate: 192,
  clipboardMonitor: true,
  cookiesPath: null,
  language: "English (US)",
});

/** BrowserKind (engine extinstall.rs) -> display name, Kotlin installer order. */
export const BROWSER_LABELS = Object.freeze({
  brave: "Brave",
  chrome: "Google Chrome",
  chromium: "Chromium",
  edge: "Microsoft Edge",
  vivaldi: "Vivaldi",
  firefox: "Mozilla Firefox",
  librewolf: "LibreWolf",
});

/** Fallback browser list when `supported_browsers` is unavailable. */
const FALLBACK_BROWSERS = Object.freeze([
  "chromium",
  "chrome",
  "brave",
  "edge",
  "vivaldi",
  "firefox",
  "librewolf",
]);

/** Tool status rows: [settings key, display name]. */
const TOOLS = Object.freeze([
  Object.freeze(["ytdlp", "yt-dlp"]),
  Object.freeze(["ffmpeg", "FFmpeg"]),
  Object.freeze(["uv", "uv"]),
]);

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

function toast(message, type = "info") {
  window.dispatchEvent(
    new CustomEvent("app-toast", { detail: { message, type } })
  );
}

/** Canonical "Dark" | "Light" | "System" for any casing the backend sends. */
function normalizeTheme(value) {
  const v = String(value || "").trim().toLowerCase();
  if (v === "light") return "Light";
  if (v === "system") return "System";
  return "Dark";
}

function clampConcurrency(value) {
  const n = Math.round(Number(value));
  if (!Number.isFinite(n)) return DEFAULT_SETTINGS.concurrentLimit;
  return Math.min(CONCURRENCY_MAX, Math.max(CONCURRENCY_MIN, n));
}

function normalizeBitrate(value) {
  const n = Number(value);
  return MP3_BITRATES.includes(n) ? n : DEFAULT_SETTINGS.mp3Bitrate;
}

/**
 * Normalise one tool-status entry. The contract only promises
 * "{ytdlp, ffmpeg, uv} booleans+paths", so accept a bare boolean, a
 * bare path string, or an object with any of
 * { found | available | installed | ok, path }.
 */
function normalizeTool(entry) {
  if (entry === true) return { found: true, path: "" };
  if (typeof entry === "string") return { found: entry !== "", path: entry };
  if (entry && typeof entry === "object") {
    const path = typeof entry.path === "string" ? entry.path : "";
    const found =
      typeof entry.found === "boolean"
        ? entry.found
        : typeof entry.available === "boolean"
          ? entry.available
          : typeof entry.installed === "boolean"
            ? entry.installed
            : typeof entry.ok === "boolean"
              ? entry.ok
              : path !== "";
    return { found, path };
  }
  return { found: false, path: "" };
}

/** Merge a (possibly partial) backend settings object over the defaults. */
function normalizeSettings(raw) {
  const s = raw && typeof raw === "object" ? raw : {};
  return {
    theme: normalizeTheme(s.theme ?? DEFAULT_SETTINGS.theme),
    downloadDir:
      typeof s.downloadDir === "string"
        ? s.downloadDir
        : DEFAULT_SETTINGS.downloadDir,
    concurrentLimit: clampConcurrency(
      s.concurrentLimit ?? DEFAULT_SETTINGS.concurrentLimit
    ),
    mp3Bitrate: normalizeBitrate(s.mp3Bitrate ?? DEFAULT_SETTINGS.mp3Bitrate),
    clipboardMonitor:
      typeof s.clipboardMonitor === "boolean"
        ? s.clipboardMonitor
        : DEFAULT_SETTINGS.clipboardMonitor,
    cookiesPath:
      typeof s.cookiesPath === "string" && s.cookiesPath !== ""
        ? s.cookiesPath
        : null,
    language:
      typeof s.language === "string" && s.language !== ""
        ? s.language
        : DEFAULT_SETTINGS.language,
  };
}

// ---------------------------------------------------------------------------
// Panel
// ---------------------------------------------------------------------------

/**
 * Mount the settings panel.
 *
 * @param {HTMLElement} [root] Settings tab panel (main.js passes the
 *   tab panel element); renders into its #settings-container child
 *   when present, else into the element itself. Defaults to
 *   #settings-container / #tab-settings in the document.
 * @param {object} [context] main.js context ({ api, showToast, … });
 *   only used for its showToast when provided — backend calls always
 *   go through the imported api.js wrappers.
 * @returns {Promise<{reload: Function, getSettings: Function, destroy: Function}>}
 */
export async function mountSettings(root, context = {}) {
  const doc = document;
  const host =
    root ??
    doc.getElementById("settings-container") ??
    doc.getElementById("tab-settings");
  if (!host) return { reload: async () => {}, getSettings: () => null, destroy: () => {} };
  const container =
    host.id === "settings-container"
      ? host
      : (host.querySelector?.("#settings-container") ?? host);

  const showToast =
    typeof context.showToast === "function"
      ? (msg, type) => context.showToast(msg, type)
      : toast;

  // Static skeleton only — every dynamic value (paths, status text) is
  // written afterwards via value / textContent, never interpolated.
  container.innerHTML = `
    <div class="settings settings-view">
      <section class="settings-section" aria-labelledby="settings-general-title">
        <h2 id="settings-general-title">General</h2>

        <div class="setting-row">
          <div class="main">
            <div class="setting-title">Theme</div>
            <div class="setting-desc">Dark is the default, matching the original app.</div>
          </div>
          <div class="control">
            <select id="settings-theme" aria-label="Theme">
              ${THEMES.map((t) => `<option value="${t.value}">${t.label}</option>`).join("")}
            </select>
          </div>
        </div>

        <div class="setting-row">
          <div class="main">
            <div class="setting-title">Clipboard Video URL Monitor</div>
            <div class="setting-desc">Detects copied video URLs and offers one-click extraction.</div>
          </div>
          <div class="control">
            <input type="checkbox" id="settings-clipboard" aria-label="Clipboard Video URL Monitor">
          </div>
        </div>
      </section>

      <section class="settings-section" aria-labelledby="settings-download-title">
        <h2 id="settings-download-title">Downloads</h2>

        <div class="setting-row stacked">
          <div class="main">
            <div class="setting-title">Download Path</div>
          </div>
          <div class="path-row">
            <input type="text" id="settings-download-dir" aria-label="Download Path" spellcheck="false">
            <button type="button" class="btn" id="settings-pick-dir">Browse</button>
          </div>
        </div>

        <div class="setting-row stacked">
          <div class="main">
            <div class="setting-title">Max Concurrent Downloads: <span id="settings-concurrency-value">3</span></div>
            <div class="setting-desc">How many downloads may run at the same time (1–5).</div>
          </div>
          <input type="range" id="settings-concurrency" min="${CONCURRENCY_MIN}" max="${CONCURRENCY_MAX}" step="1" aria-label="Max Concurrent Downloads">
        </div>

        <div class="setting-row">
          <div class="main">
            <div class="setting-title">Default Classic MP3 Bitrate</div>
            <div class="setting-desc">Audio quality used by the Classic MP3 preset.</div>
          </div>
          <div class="control">
            <div class="chip-row" id="settings-bitrate" role="group" aria-label="Default Classic MP3 Bitrate">
              ${MP3_BITRATES.map((kbps) => `<button type="button" class="chip" data-bitrate="${kbps}">${kbps}kbps</button>`).join("")}
            </div>
          </div>
        </div>
      </section>

      <section class="settings-section" aria-labelledby="settings-cookies-title">
        <h2 id="settings-cookies-title">Account &amp; Cookies</h2>
        <p class="section-desc">Optional Netscape cookies.txt file for authenticated YouTube, Instagram, or Facebook downloads.</p>
        <div class="setting-row stacked">
          <div class="path-row">
            <input type="text" id="settings-cookies" aria-label="Cookies file path" placeholder="/path/to/cookies.txt" spellcheck="false">
            <button type="button" class="btn" id="settings-cookies-clear">Clear</button>
          </div>
        </div>
      </section>

      <section class="settings-section" aria-labelledby="settings-tools-title">
        <h2 id="settings-tools-title">Runtime Toolchain</h2>
        <p class="section-desc">External tools the download engine shells out to.</p>
        <div id="settings-tools"></div>
        <div class="setting-row">
          <div class="main">
            <div class="setting-desc" id="settings-tools-note">Checking tools…</div>
          </div>
          <div class="control">
            <button type="button" class="btn" id="settings-tools-refresh">Refresh</button>
          </div>
        </div>
      </section>

      <section class="settings-section" aria-labelledby="settings-extension-title">
        <h2 id="settings-extension-title">Browser Extension (Share)</h2>
        <p class="section-desc">Lets Brave, Google Chrome, Chromium, Edge, Vivaldi, Firefox, and LibreWolf extensions share links, inspect formats, and queue downloads in Snaptube Desktop.</p>
        <div class="status-line">
          <span class="dot" id="settings-bridge-dot" aria-hidden="true"></span>
          <span id="settings-bridge-status">Local Desktop Bridge: checking…</span>
        </div>
        <div id="settings-browsers"></div>
        <div class="setting-desc" id="settings-extension-feedback" role="status" aria-live="polite"></div>
      </section>

      <div class="setting-desc" id="settings-save-status" role="status" aria-live="polite"></div>
    </div>`;

  const els = {
    theme: container.querySelector("#settings-theme"),
    clipboard: container.querySelector("#settings-clipboard"),
    downloadDir: container.querySelector("#settings-download-dir"),
    pickDir: container.querySelector("#settings-pick-dir"),
    concurrency: container.querySelector("#settings-concurrency"),
    concurrencyValue: container.querySelector("#settings-concurrency-value"),
    bitrate: container.querySelector("#settings-bitrate"),
    cookies: container.querySelector("#settings-cookies"),
    cookiesClear: container.querySelector("#settings-cookies-clear"),
    tools: container.querySelector("#settings-tools"),
    toolsNote: container.querySelector("#settings-tools-note"),
    toolsRefresh: container.querySelector("#settings-tools-refresh"),
    bridgeDot: container.querySelector("#settings-bridge-dot"),
    bridgeStatus: container.querySelector("#settings-bridge-status"),
    browsers: container.querySelector("#settings-browsers"),
    extensionFeedback: container.querySelector("#settings-extension-feedback"),
    saveStatus: container.querySelector("#settings-save-status"),
  };

  let settings = normalizeSettings(null);
  let destroyed = false;
  const abort = new AbortController();
  const { signal } = abort;

  // --- Rendering ------------------------------------------------------

  function render() {
    els.theme.value = settings.theme;
    els.clipboard.checked = settings.clipboardMonitor;
    if (doc.activeElement !== els.downloadDir) {
      els.downloadDir.value = settings.downloadDir;
    }
    els.concurrency.value = String(settings.concurrentLimit);
    els.concurrencyValue.textContent = String(settings.concurrentLimit);
    for (const chip of els.bitrate.querySelectorAll("[data-bitrate]")) {
      const selected = Number(chip.dataset.bitrate) === settings.mp3Bitrate;
      chip.classList.toggle("is-active", selected);
      chip.classList.toggle("selected", selected);
      chip.setAttribute("aria-pressed", selected ? "true" : "false");
    }
    if (doc.activeElement !== els.cookies) {
      els.cookies.value = settings.cookiesPath ?? "";
    }
    els.cookiesClear.disabled = !settings.cookiesPath;
  }

  // --- Persistence ------------------------------------------------------

  let saveTimer = null;

  async function persist() {
    els.saveStatus.textContent = "Saving…";
    try {
      await api.saveSettings({ ...settings });
      els.saveStatus.textContent = "All changes saved.";
      // main.js listens for this to re-apply the theme live.
      window.dispatchEvent(
        new CustomEvent("settings-updated", { detail: { ...settings } })
      );
    } catch (err) {
      els.saveStatus.textContent = "";
      showToast(err instanceof Error ? err : `Failed to save settings: ${err}`, "error");
    }
  }

  /** Apply a partial change, re-render, and save (Kotlin: copy + update). */
  function update(patch) {
    settings = normalizeSettings({ ...settings, ...patch });
    render();
    return persist();
  }

  /** Debounced save for free-text fields, so typing a path does not
   *  fire one invoke per keystroke; the value lands on a short pause
   *  and immediately on change/blur (the `change` event calls update). */
  function updateDebounced(patch) {
    settings = normalizeSettings({ ...settings, ...patch });
    render();
    if (saveTimer !== null) clearTimeout(saveTimer);
    saveTimer = setTimeout(() => {
      saveTimer = null;
      if (!destroyed) persist();
    }, 600);
  }

  // --- Tool status ------------------------------------------------------

  async function refreshToolStatus() {
    els.toolsNote.textContent = "Checking tools…";
    let status = null;
    try {
      status = await api.getToolStatus();
    } catch (err) {
      els.toolsNote.textContent = "Could not check tool status.";
      showToast(err instanceof Error ? err : `Failed to load tool status: ${err}`, "error");
      return;
    }
    if (destroyed) return;
    els.tools.textContent = "";
    for (const [key, label] of TOOLS) {
      const tool = normalizeTool(status ? status[key] : undefined);
      const line = doc.createElement("div");
      line.className = "status-line";

      const dot = doc.createElement("span");
      dot.className = `dot ${tool.found ? "ok" : "off"}`;
      dot.setAttribute("aria-hidden", "true");
      line.appendChild(dot);

      const name = doc.createElement("span");
      name.textContent = tool.found ? `${label}: ` : `${label}: not found`;
      line.appendChild(name);

      if (tool.path) {
        const path = doc.createElement("span");
        path.className = "mono path-text";
        path.textContent = tool.path;
        line.appendChild(path);
      }
      els.tools.appendChild(line);
    }
    els.toolsNote.textContent =
      "yt-dlp and FFmpeg are required for downloads; uv is an optional yt-dlp launcher.";
  }

  // --- Browser extension --------------------------------------------------

  async function refreshBridgeStatus() {
    try {
      const bridge = await api.bridgeStatus();
      if (destroyed) return;
      const running = Boolean(bridge && bridge.running);
      const port = bridge && Number.isFinite(Number(bridge.port)) ? Number(bridge.port) : null;
      els.bridgeDot.className = `dot ${running ? "running" : "off"}`;
      els.bridgeStatus.textContent = running
        ? `Local Desktop Bridge: active${port ? ` on http://127.0.0.1:${port}` : ""}`
        : "Local Desktop Bridge: inactive";
    } catch {
      if (destroyed) return;
      els.bridgeDot.className = "dot off";
      els.bridgeStatus.textContent = "Local Desktop Bridge: status unavailable";
    }
  }

  async function renderBrowsers() {
    let browsers = FALLBACK_BROWSERS;
    try {
      const supported = await api.supportedBrowsers();
      if (Array.isArray(supported) && supported.length > 0) {
        browsers = supported
          .map((b) => String(b).trim().toLowerCase())
          .filter((b) => b !== "");
      }
    } catch {
      // Fall back to the full BrowserKind list; install errors surface
      // per-button when the user actually tries one.
    }
    if (destroyed) return;
    els.browsers.textContent = "";
    for (const browser of browsers) {
      const row = doc.createElement("div");
      row.className = "setting-row";

      const main = doc.createElement("div");
      main.className = "main";
      const title = doc.createElement("div");
      title.className = "setting-title";
      title.textContent = BROWSER_LABELS[browser] ?? browser;
      main.appendChild(title);
      row.appendChild(main);

      const control = doc.createElement("div");
      control.className = "control";
      const button = doc.createElement("button");
      button.type = "button";
      button.className = "btn";
      button.textContent = "Install Extension";
      button.addEventListener(
        "click",
        async () => {
          button.disabled = true;
          els.extensionFeedback.textContent = `Installing extension for ${BROWSER_LABELS[browser] ?? browser}…`;
          try {
            await api.installExtension(browser);
            els.extensionFeedback.textContent = `Extension installed for ${BROWSER_LABELS[browser] ?? browser}.`;
            showToast(`Extension installed for ${BROWSER_LABELS[browser] ?? browser}.`, "success");
            refreshBridgeStatus();
          } catch (err) {
            els.extensionFeedback.textContent = "";
            showToast(
              err instanceof Error ? err : `Extension install failed: ${err}`,
              "error"
            );
          } finally {
            button.disabled = false;
          }
        },
        { signal }
      );
      control.appendChild(button);
      row.appendChild(control);
      els.browsers.appendChild(row);
    }
  }

  // --- Wiring -----------------------------------------------------------

  els.theme.addEventListener(
    "change",
    () => update({ theme: els.theme.value }),
    { signal }
  );

  els.clipboard.addEventListener(
    "change",
    () => update({ clipboardMonitor: els.clipboard.checked }),
    { signal }
  );

  els.downloadDir.addEventListener(
    "input",
    () => updateDebounced({ downloadDir: els.downloadDir.value }),
    { signal }
  );
  els.downloadDir.addEventListener(
    "change",
    () => update({ downloadDir: els.downloadDir.value }),
    { signal }
  );

  els.pickDir.addEventListener(
    "click",
    async () => {
      els.pickDir.disabled = true;
      try {
        const picked = await api.pickDownloadDir();
        if (typeof picked === "string" && picked !== "") {
          await update({ downloadDir: picked });
        }
      } catch (err) {
        showToast(err instanceof Error ? err : `Folder picker failed: ${err}`, "error");
      } finally {
        els.pickDir.disabled = false;
      }
    },
    { signal }
  );

  els.concurrency.addEventListener(
    "input",
    () => {
      // Live label while sliding; the save itself rides `change`.
      els.concurrencyValue.textContent = els.concurrency.value;
    },
    { signal }
  );
  els.concurrency.addEventListener(
    "change",
    () => update({ concurrentLimit: Number(els.concurrency.value) }),
    { signal }
  );

  els.bitrate.addEventListener(
    "click",
    (event) => {
      const chip = event.target.closest?.("[data-bitrate]");
      if (!chip) return;
      update({ mp3Bitrate: Number(chip.dataset.bitrate) });
    },
    { signal }
  );

  els.cookies.addEventListener(
    "input",
    () =>
      updateDebounced({
        cookiesPath: els.cookies.value.trim() === "" ? null : els.cookies.value,
      }),
    { signal }
  );
  els.cookies.addEventListener(
    "change",
    () =>
      update({
        cookiesPath: els.cookies.value.trim() === "" ? null : els.cookies.value.trim(),
      }),
    { signal }
  );
  els.cookiesClear.addEventListener(
    "click",
    () => update({ cookiesPath: null }),
    { signal }
  );

  els.toolsRefresh.addEventListener("click", () => refreshToolStatus(), {
    signal,
  });

  // main.js dispatches this after its own getSettings() during boot;
  // adopt the values if our load has not landed yet / has been superseded.
  const onSettingsLoaded = (event) => {
    if (destroyed || !event.detail) return;
    settings = normalizeSettings(event.detail);
    render();
  };
  window.addEventListener("settings-loaded", onSettingsLoaded, { signal });

  // Leaving and returning to Settings resets to the panel home in
  // Kotlin (SettingsScreen.HOME); there is no sub-screen stack in this
  // panel, so a reset simply reloads the persisted values.
  const onReset = () => {
    if (!destroyed) reload();
  };
  window.addEventListener("settings-reset", onReset, { signal });

  // --- Load -------------------------------------------------------------

  async function reload() {
    try {
      const loaded = await api.getSettings();
      if (destroyed) return;
      settings = normalizeSettings(loaded);
    } catch (err) {
      if (destroyed) return;
      showToast(err instanceof Error ? err : `Failed to load settings: ${err}`, "error");
    }
    render();
  }

  render();
  await reload();
  refreshToolStatus();
  refreshBridgeStatus();
  renderBrowsers();

  return {
    reload,
    getSettings: () => ({ ...settings }),
    destroy() {
      destroyed = true;
      if (saveTimer !== null) clearTimeout(saveTimer);
      abort.abort();
    },
  };
}

/** Conventional aliases main.js tries when mounting tab modules. */
export const mount = mountSettings;
export const init = mountSettings;
export const mountSettingsTab = mountSettings;

export default mountSettings;

// Self-mount when loaded standalone (main.js normally mounts us, and
// its import is the same module instance, so guard against doubling:
// only self-mount if main.js has not already filled the container).
if (typeof document !== "undefined") {
  const selfMount = () => {
    const el = document.getElementById("settings-container");
    if (el && !el.hasChildNodes()) {
      mountSettings(el).catch((err) =>
        console.error("[snaptube] settings self-mount failed:", err)
      );
    }
  };
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", selfMount, { once: true });
  } else {
    // Defer a tick so main.js's own mount (same task batch) wins.
    setTimeout(selfMount, 0);
  }
}
