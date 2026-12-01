// theme.js — Theme manager (Download/Play/Settings shell).
//
// Port of the Kotlin theme behaviour:
//   * `ThemeMode` in model/MediaModels.kt — DARK ("Dark"), LIGHT
//     ("Light"), SYSTEM ("System"), with DARK as the AppSettings
//     default.
//   * `SnaptubeTheme` in theme/SnaptubeTheme.kt — DARK always resolves
//     dark, LIGHT always resolves light, and SYSTEM follows the OS
//     setting (`isSystemInDarkTheme()` in Compose), re-evaluating
//     whenever the OS setting changes.
//   * `ThemeSettingsView` in ui/settings/SettingsTabScreen.kt — picking
//     a mode updates the persisted settings
//     (`updateSettings { it.copy(themeMode = mode) }`).
//
// In this rewrite the concrete theme is expressed the way css/app.css
// expects it: `data-theme="dark" | "light"` on <html> (dark is the
// stylesheet default, light activates via [data-theme="light"]), plus
// the matching `color-scheme` so native controls/scrollbars follow.
//
// Persistence goes through the settings API only (CONTRACT.md: JS
// modules talk to Tauri exclusively via js/api.js wrappers):
// `api.getSettings()` / `api.saveSettings(settings)`. The backend
// stores AppSettings.theme as the Kotlin label — "Dark" | "Light" |
// "System" (see snaptube-db settings.rs) — so that exact capitalised
// form is what is written back; every other settings field is carried
// through untouched by re-saving the full settings object.
//
// Vanilla ES module: no framework, no CDN, no localStorage.

import { api } from './api.js';

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/** Theme modes accepted by applyTheme()/setTheme(), normalised form. */
export const THEME_MODES = Object.freeze(['dark', 'light', 'system']);

/** Kotlin `ThemeMode` labels, keyed by normalised mode. */
export const THEME_LABELS = Object.freeze({
  dark: 'Dark',
  light: 'Light',
  system: 'System',
});

/** Mode used when nothing is saved / a value is unrecognised (Kotlin default). */
export const DEFAULT_THEME = 'dark';

/** Media query mirroring Compose's `isSystemInDarkTheme()`. */
const SYSTEM_DARK_QUERY = '(prefers-color-scheme: dark)';

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

/** Currently selected mode: "dark" | "light" | "system". */
let currentMode = DEFAULT_THEME;

/** Concrete theme currently applied to the document: "dark" | "light". */
let currentResolved = 'dark';

/** Last AppSettings object seen, so persisting never drops other fields. */
let cachedSettings = null;

/** Serialises read-modify-write persistence so rapid picks cannot race. */
let persistChain = Promise.resolve();

/** Subscribers notified after every (re-)application. */
const listeners = new Set();

let systemListenerInstalled = false;
let windowListenersInstalled = false;

// ---------------------------------------------------------------------------
// Pure helpers
// ---------------------------------------------------------------------------

/**
 * Normalise any theme value the app may encounter — the brief's
 * "dark" | "light" | "system", the persisted Kotlin labels
 * "Dark" | "Light" | "System", and the Kotlin enum names
 * "DARK" | "LIGHT" | "SYSTEM" — to the lowercase mode.
 * Anything unrecognised falls back to {@link DEFAULT_THEME}, exactly
 * as an unknown stored value falls back to DARK in the Kotlin app.
 *
 * @param {*} value
 * @returns {"dark" | "light" | "system"}
 */
export function normalizeTheme(value) {
  const v = String(value ?? '').trim().toLowerCase();
  return THEME_MODES.includes(v) ? v : DEFAULT_THEME;
}

/**
 * The value to store in AppSettings.theme for a mode: the Kotlin
 * `ThemeMode` label ("Dark" | "Light" | "System").
 *
 * @param {*} mode any value accepted by {@link normalizeTheme}
 * @returns {string}
 */
export function persistedThemeValue(mode) {
  return THEME_LABELS[normalizeTheme(mode)];
}

/** The live system-dark media query, or null outside a browser/webview. */
function systemDarkQuery() {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return null;
  }
  try {
    return window.matchMedia(SYSTEM_DARK_QUERY);
  } catch {
    return null;
  }
}

/**
 * Whether the OS currently prefers a dark colour scheme.
 * Defaults to true (the app's dark default) when no media query is
 * available.
 *
 * @returns {boolean}
 */
export function isSystemDark() {
  const query = systemDarkQuery();
  return query ? Boolean(query.matches) : true;
}

/**
 * Resolve a mode to the concrete theme it applies right now:
 * "system" follows {@link isSystemDark}, the others are themselves.
 *
 * @param {*} mode any value accepted by {@link normalizeTheme}
 * @returns {"dark" | "light"}
 */
export function resolveTheme(mode) {
  const normalized = normalizeTheme(mode);
  if (normalized === 'system') return isSystemDark() ? 'dark' : 'light';
  return normalized;
}

/** The currently selected mode ("dark" | "light" | "system"). */
export function getTheme() {
  return currentMode;
}

/** The concrete theme currently applied ("dark" | "light"). */
export function getResolvedTheme() {
  return currentResolved;
}

// ---------------------------------------------------------------------------
// Applying
// ---------------------------------------------------------------------------

function notifyListeners(detail) {
  for (const listener of [...listeners]) {
    try {
      listener(detail);
    } catch (err) {
      console.warn('[snaptube] theme listener failed:', err);
    }
  }
}

/**
 * Apply a theme mode to the document.
 *
 * With an argument, that mode becomes the selected one; with no
 * argument the currently selected mode is re-applied (used when the
 * OS light/dark preference changes while the mode is "system").
 * This function is purely local — it never persists; use
 * {@link setTheme} for a user pick that must be saved, and
 * {@link initTheme} to load the saved mode at startup.
 *
 * @param {"dark" | "light" | "system"} [mode] any casing / Kotlin label
 * @returns {"dark" | "light"} the concrete theme that was applied
 */
export function applyTheme(mode) {
  if (mode != null && mode !== '') currentMode = normalizeTheme(mode);
  ensureSystemListener();

  currentResolved = resolveTheme(currentMode);

  if (typeof document !== 'undefined' && document.documentElement) {
    const root = document.documentElement;
    // CSS keys off [data-theme="light"]; dark is the default theme.
    root.dataset.theme = currentResolved;
    root.style.colorScheme = currentResolved;
    // Keep <body> in sync for the stylesheet rules that key off it.
    if (document.body) document.body.dataset.theme = currentResolved;
    // Native chrome (e.g. the theme-color meta, when present) follows.
    const meta = document.querySelector?.('meta[name="theme-color"]');
    if (meta) meta.setAttribute('content', currentResolved === 'dark' ? '#0f0f0f' : '#ffffff');
  }

  const detail = {
    theme: persistedThemeValue(currentMode),
    mode: currentMode,
    resolved: currentResolved,
    isDark: currentResolved === 'dark',
  };
  notifyListeners(detail);
  return currentResolved;
}

/**
 * Subscribe to theme applications. The callback receives
 * `{ theme, mode, resolved, isDark }` after every applyTheme() —
 * including the re-application triggered by an OS change in
 * "system" mode.
 *
 * @param {(detail: {theme: string, mode: string, resolved: string, isDark: boolean}) => void} listener
 * @returns {() => void} unsubscribe function
 */
export function onThemeChange(listener) {
  if (typeof listener !== 'function') return () => {};
  listeners.add(listener);
  return () => listeners.delete(listener);
}

// ---------------------------------------------------------------------------
// System (OS) preference listener
// ---------------------------------------------------------------------------

function onSystemThemeChange() {
  // Only "system" tracks the OS; explicit dark/light picks are sticky,
  // mirroring SnaptubeTheme's when(themeMode) resolution.
  if (currentMode === 'system') applyTheme();
}

function ensureSystemListener() {
  if (systemListenerInstalled) return;
  const query = systemDarkQuery();
  if (!query) return;
  if (typeof query.addEventListener === 'function') {
    query.addEventListener('change', onSystemThemeChange);
  } else if (typeof query.addListener === 'function') {
    query.addListener(onSystemThemeChange); // older WebViews
  } else {
    return;
  }
  systemListenerInstalled = true;
}

// ---------------------------------------------------------------------------
// Persistence (settings API)
// ---------------------------------------------------------------------------

/**
 * Seed the cached AppSettings (e.g. from a settings object the
 * settings tab already loaded), so a later {@link setTheme} can
 * re-save the full object without an extra getSettings() round-trip.
 *
 * @param {object | null} settings AppSettings, or null to clear
 */
export function cacheSettings(settings) {
  cachedSettings = settings && typeof settings === 'object' ? settings : null;
}

/**
 * Persist the current mode through the settings API: load the full
 * AppSettings (cached when available), change only its `theme`
 * field to the persisted Kotlin label, and save it back whole so no
 * other setting is lost.
 *
 * @returns {Promise<boolean>} true when the mode was saved
 */
async function persistCurrentTheme() {
  try {
    let settings = cachedSettings;
    if (!settings) {
      if (typeof api.getSettings !== 'function') return false;
      settings = await api.getSettings();
    }
    if (!settings || typeof settings !== 'object') return false;
    const next = { ...settings, theme: persistedThemeValue(currentMode) };
    if (typeof api.saveSettings !== 'function') return false;
    await api.saveSettings(next);
    cachedSettings = next;
    return true;
  } catch (err) {
    console.warn('[snaptube] failed to persist theme:', err);
    return false;
  }
}

/**
 * Select a theme mode, apply it immediately, and persist it via the
 * settings API. This is the handler for a user pick in the theme
 * settings screen (Kotlin: `onSelectTheme` -> updateSettings).
 * Persistence failures never undo the local application and never
 * throw; the returned promise reports whether the save happened.
 *
 * @param {"dark" | "light" | "system"} mode any casing / Kotlin label
 * @param {{persist?: boolean}} [options] persist defaults to true
 * @returns {Promise<{mode: string, resolved: string, persisted: boolean}>}
 */
export function setTheme(mode, options = {}) {
  const resolved = applyTheme(mode);
  const selected = currentMode;
  if (options && options.persist === false) {
    return Promise.resolve({ mode: selected, resolved, persisted: false });
  }
  const run = persistChain.then(() => {
    // A later pick may have superseded this one while it was queued;
    // persisting the then-current mode is still the correct outcome.
    void selected;
    return persistCurrentTheme();
  });
  // Keep the chain alive even if one save fails.
  persistChain = run.then(
    () => undefined,
    () => undefined,
  );
  return run.then((persisted) => ({
    mode: currentMode,
    resolved: currentResolved,
    persisted,
  }));
}

// ---------------------------------------------------------------------------
// Initialisation
// ---------------------------------------------------------------------------

function ensureWindowListeners() {
  if (windowListenersInstalled || typeof window === 'undefined') return;
  windowListenersInstalled = true;

  // Settings loaded elsewhere (main.js dispatches "settings-loaded",
  // the settings tab dispatches "theme-changed") re-apply live,
  // without persisting — the change either came from the backend
  // already or is being saved by whoever dispatched it.
  window.addEventListener('settings-loaded', (event) => {
    const settings = event.detail;
    if (settings && typeof settings === 'object') {
      cacheSettings(settings);
      if (settings.theme != null) applyTheme(settings.theme);
    }
  });
  window.addEventListener('theme-changed', (event) => {
    const detail = event.detail;
    const value =
      detail && typeof detail === 'object' ? detail.theme ?? detail.mode ?? detail.value : detail;
    if (typeof value === 'string' && normalizeTheme(value) !== currentMode) {
      applyTheme(value);
    }
  });
}

/**
 * Load the saved theme from the settings API and apply it, falling
 * back to the dark default when settings cannot be loaded (e.g. the
 * page is opened outside the Tauri webview). Installs the
 * system-preference listener. Never throws.
 *
 * @returns {Promise<{mode: string, resolved: string, settings: object | null}>}
 */
export async function initTheme() {
  ensureWindowListeners();
  ensureSystemListener();
  // Apply the default up front so there is no flash of the wrong
  // theme while settings load.
  applyTheme(currentMode);

  let settings = null;
  try {
    if (typeof api.getSettings === 'function') settings = await api.getSettings();
  } catch (err) {
    console.warn('[snaptube] failed to load settings for theme:', err);
  }
  if (settings && typeof settings === 'object') {
    cacheSettings(settings);
    if (settings.theme != null) applyTheme(settings.theme);
  }
  return { mode: currentMode, resolved: currentResolved, settings };
}

// Apply the dark default (and arm the system listener) as soon as the
// module is imported, so importers get a themed document even before
// initTheme() finishes loading the saved settings.
ensureSystemListener();
applyTheme(currentMode);

export default {
  THEME_MODES,
  THEME_LABELS,
  DEFAULT_THEME,
  normalizeTheme,
  persistedThemeValue,
  isSystemDark,
  resolveTheme,
  getTheme,
  getResolvedTheme,
  applyTheme,
  setTheme,
  initTheme,
  onThemeChange,
  cacheSettings,
};
