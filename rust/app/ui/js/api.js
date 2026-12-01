// api.js — the ONLY bridge between the frontend and the Tauri backend.
//
// Every other JS module in app/ui talks to Rust exclusively through the
// `api` object exported here (per rust/CONTRACT.md). No framework, no
// build step, no CDN: this is a plain ES module that uses the global
// Tauri bridge exposed by `withGlobalTauri: true` in tauri.conf.json:
//
//   window.__TAURI__.core.invoke(command, args)  -> Promise<any>
//   window.__TAURI__.event.listen(name, handler) -> Promise<unlisten>
//
// Command names and argument keys match the contract exactly. Tauri 2
// converts the Rust commands' snake_case parameters to camelCase on
// the JS side, so e.g. `format_id` is sent as `formatId`. Optional
// Rust parameters (`Option<T>`) are sent as `null` when the caller
// passes `undefined`, which Tauri deserialises back to `None`.
//
// All command wrappers return the backend's promise unchanged: on
// success it resolves with the command's return value, on failure it
// rejects with the error string every Tauri command returns
// (`Result<T, String>` in Rust).

/**
 * Resolve the Tauri core API or fail with a clear message when the
 * page is opened outside the Tauri webview (e.g. in a plain browser
 * during UI development).
 */
function tauriCore() {
  const core = window.__TAURI__?.core;
  if (!core || typeof core.invoke !== 'function') {
    throw new Error('Tauri core API unavailable: not running inside the Snaptube Desktop webview');
  }
  return core;
}

/** Resolve the Tauri event API (same availability rules as above). */
function tauriEvent() {
  const event = window.__TAURI__?.event;
  if (!event || typeof event.listen !== 'function') {
    throw new Error('Tauri event API unavailable: not running inside the Snaptube Desktop webview');
  }
  return event;
}

/**
 * Thin wrapper over `window.__TAURI__.core.invoke` so every command
 * below is a one-liner and the bridge lookup lives in exactly one
 * place.
 *
 * @param {string} command exact Tauri command name from the contract
 * @param {object} [args] camelCase argument object
 * @returns {Promise<any>} the command's return value
 */
function invoke(command, args) {
  return tauriCore().invoke(command, args);
}

/**
 * Thin wrapper over `window.__TAURI__.event.listen`.
 *
 * The returned promise resolves to Tauri's `unlisten` function; call
 * it to stop receiving events (e.g. when a view is torn down).
 *
 * @param {string} name exact Tauri event name
 * @param {(event: {event: string, payload: any}) => void} handler
 * @returns {Promise<() => void>} resolves to the unlisten function
 */
function listen(name, handler) {
  return tauriEvent().listen(name, handler);
}

export const api = {
  // -----------------------------------------------------------------
  // Search / discovery
  // -----------------------------------------------------------------

  /**
   * Search YouTube for `query`.
   * @param {string} query
   * @param {number} [limit] max results (backend default 20)
   * @returns {Promise<Array<object>>} MediaItem[]
   */
  searchVideos(query, limit) {
    return invoke('search_videos', { query, limit: limit ?? null });
  },

  /**
   * Autocomplete suggestions for a partially typed `query`.
   * @param {string} query
   * @returns {Promise<string[]>}
   */
  getSuggestions(query) {
    return invoke('get_suggestions', { query });
  },

  /**
   * YouTube sub-tab feed for a category.
   * @param {string} category one of: trending | music | gaming | news | tech | bangla
   * @returns {Promise<Array<object>>} MediaItem[]
   */
  categoryFeed(category) {
    return invoke('category_feed', { category });
  },

  /**
   * Music tab shelf metadata (title + search query), in display order.
   * @returns {Promise<Array<{title: string, query: string}>>}
   */
  musicShelves() {
    return invoke('music_shelves');
  },

  /**
   * Items for one music shelf, identified by the shelf's search query
   * (as returned by `musicShelves()`).
   * @param {string} query
   * @returns {Promise<Array<object>>} MediaItem[]
   */
  musicShelfItems(query) {
    return invoke('music_shelf_items', { query });
  },

  /**
   * Extract full metadata, formats, subtitles and playlist entries
   * for a media URL via yt-dlp.
   * @param {string} url
   * @returns {Promise<object>} ExtractResult
   */
  extractInfo(url) {
    return invoke('extract_info', { url });
  },

  /**
   * Classify raw user input (search box, clipboard, deep link) as a
   * URL or as search terms.
   * @param {string} input
   * @returns {Promise<{url: string} | {search: string}>} InputKind
   */
  detectInput(input) {
    return invoke('detect_input', { input });
  },

  // -----------------------------------------------------------------
  // Downloads
  // -----------------------------------------------------------------

  /**
   * Enqueue a download for `url`.
   * @param {string} url
   * @param {string} preset PresetKind: fastAudio | classicMp3 | fast360 | high720 | best
   * @param {string} [formatId] optional explicit yt-dlp format id
   * @returns {Promise<object>} the created DownloadJob
   */
  enqueueDownload(url, preset, formatId) {
    return invoke('enqueue_download', { url, preset, formatId: formatId ?? null });
  },

  /**
   * Pause a queued or running download.
   * @param {string} id download job id
   * @returns {Promise<void>}
   */
  pauseDownload(id) {
    return invoke('pause_download', { id });
  },

  /**
   * Resume a paused download.
   * @param {string} id download job id
   * @returns {Promise<void>}
   */
  resumeDownload(id) {
    return invoke('resume_download', { id });
  },

  /**
   * Cancel a download; the partial file is left on disk.
   * @param {string} id download job id
   * @returns {Promise<void>}
   */
  cancelDownload(id) {
    return invoke('cancel_download', { id });
  },

  /**
   * Retry a failed / cancelled / paused download.
   * @param {string} id download job id
   * @returns {Promise<void>}
   */
  retryDownload(id) {
    return invoke('retry_download', { id });
  },

  /**
   * List downloads, newest first.
   * @param {string} [status] optional DownloadStatus filter:
   *   queued | running | paused | completed | failed | cancelled
   * @returns {Promise<Array<object>>} DownloadJob[]
   */
  listDownloads(status) {
    return invoke('list_downloads', { status: status ?? null });
  },

  /**
   * Delete every finished (completed / failed / cancelled) download.
   * @returns {Promise<number>} how many jobs were removed
   */
  clearFinishedDownloads() {
    return invoke('clear_finished_downloads');
  },

  // -----------------------------------------------------------------
  // Library (Play tab)
  // -----------------------------------------------------------------

  /**
   * List library entries, newest first.
   * @param {string} [filter] all | video | audio | playlist | channel | favorites
   * @param {string} [search] case-insensitive title/path substring
   * @returns {Promise<Array<object>>} LibraryEntry[]
   */
  listLibrary(filter, search) {
    return invoke('list_library', { filter: filter ?? null, search: search ?? null });
  },

  /**
   * Remove a library entry (the file on disk is left untouched).
   * @param {string} id library entry id
   * @returns {Promise<boolean>} true when an entry was removed
   */
  removeLibraryEntry(id) {
    return invoke('remove_library_entry', { id });
  },

  /**
   * Flip a library entry's favourite flag.
   * @param {string} id library entry id
   * @returns {Promise<boolean>} the new favourite state
   */
  toggleFavorite(id) {
    return invoke('toggle_favorite', { id });
  },

  /**
   * Record a play of a library entry (bumps play count / timestamp).
   * @param {string} id library entry id
   * @returns {Promise<void>}
   */
  markPlayed(id) {
    return invoke('mark_played', { id });
  },

  /**
   * Reveal a file in the OS file manager (opener plugin).
   * @param {string} path absolute file path
   * @returns {Promise<void>}
   */
  openFileLocation(path) {
    return invoke('open_file_location', { path });
  },

  /**
   * Get a playable asset URL for a local file (for the HTML5 player).
   * @param {string} path absolute file path
   * @returns {Promise<string>} asset URL string
   */
  playFile(path) {
    return invoke('play_file', { path });
  },

  // -----------------------------------------------------------------
  // Settings
  // -----------------------------------------------------------------

  /**
   * Load the current application settings.
   * @returns {Promise<object>} AppSettings
   */
  getSettings() {
    return invoke('get_settings');
  },

  /**
   * Persist application settings.
   * @param {object} settings AppSettings (camelCase fields)
   * @returns {Promise<void>}
   */
  saveSettings(settings) {
    return invoke('save_settings', { settings });
  },

  /**
   * Open the folder picker for the download directory.
   * @returns {Promise<string | null>} chosen path, or null if cancelled
   */
  pickDownloadDir() {
    return invoke('pick_download_dir');
  },

  /**
   * Report which external tools were located on this machine.
   * @returns {Promise<object>} { ytdlp, ffmpeg, uv } availability/paths
   */
  getToolStatus() {
    return invoke('get_tool_status');
  },

  // -----------------------------------------------------------------
  // Vault / trash / cleaner
  // -----------------------------------------------------------------

  /**
   * Vault state: whether a PIN is set and how many items it holds.
   * @returns {Promise<object>}
   */
  vaultStatus() {
    return invoke('vault_status');
  },

  /**
   * Set (or replace) the vault PIN. The backend stores only an
   * argon2 hash, never the PIN itself.
   * @param {string} pin
   * @returns {Promise<void>}
   */
  setVaultPin(pin) {
    return invoke('set_vault_pin', { pin });
  },

  /**
   * Check a PIN against the stored vault hash.
   * @param {string} pin
   * @returns {Promise<boolean>} true when the PIN matches
   */
  verifyVaultPin(pin) {
    return invoke('verify_vault_pin', { pin });
  },

  /**
   * List the items currently in the vault.
   * @returns {Promise<Array<object>>} VaultItem[]
   */
  listVault() {
    return invoke('list_vault');
  },

  /**
   * Move a library item into the vault.
   * @param {string} id library entry id
   * @returns {Promise<void>}
   */
  moveToVault(id) {
    return invoke('move_to_vault', { id });
  },

  /**
   * Restore a vault item back to its original location.
   * @param {string} id vault item id
   * @returns {Promise<void>}
   */
  restoreFromVault(id) {
    return invoke('restore_from_vault', { id });
  },

  /**
   * List the items currently in the trash.
   * @returns {Promise<Array<object>>} TrashItem[]
   */
  listTrash() {
    return invoke('list_trash');
  },

  /**
   * Restore a trash item to its original path.
   * @param {string} id trash item id
   * @returns {Promise<void>}
   */
  restoreTrash(id) {
    return invoke('restore_trash', { id });
  },

  /**
   * Permanently delete everything in the trash.
   * @returns {Promise<void>}
   */
  emptyTrash() {
    return invoke('empty_trash');
  },

  /**
   * Scan the download directory for cache/junk and large files.
   * @returns {Promise<object>} ScanResult
   */
  scanCleaner() {
    return invoke('scan_cleaner');
  },

  /**
   * Run the cleaner: move the scanned junk files to the trash.
   * @returns {Promise<number>} bytes freed
   */
  runCleaner() {
    return invoke('run_cleaner');
  },

  // -----------------------------------------------------------------
  // Subscriptions / bookmarks / search history
  // -----------------------------------------------------------------

  /**
   * List channel subscriptions.
   * @returns {Promise<Array<object>>} Subscription[]
   */
  listSubscriptions() {
    return invoke('list_subscriptions');
  },

  /**
   * Subscribe to a channel URL.
   * @param {string} url channel URL
   * @returns {Promise<object>} the created Subscription
   */
  addSubscription(url) {
    return invoke('add_subscription', { url });
  },

  /**
   * Remove a subscription.
   * @param {string} id subscription id
   * @returns {Promise<void>}
   */
  removeSubscription(id) {
    return invoke('remove_subscription', { id });
  },

  /**
   * Check every subscription for new items.
   * @returns {Promise<Array<object>>} ChannelUpdate[]
   */
  checkSubscriptions() {
    return invoke('check_subscriptions');
  },

  /**
   * List bookmarks.
   * @returns {Promise<Array<object>>} Bookmark[]
   */
  listBookmarks() {
    return invoke('list_bookmarks');
  },

  /**
   * Bookmark a URL.
   * @param {string} url
   * @returns {Promise<object>} the created Bookmark
   */
  addBookmark(url) {
    return invoke('add_bookmark', { url });
  },

  /**
   * Remove the bookmark for a URL.
   * @param {string} url the bookmarked URL (bookmarks are keyed by URL)
   * @returns {Promise<void>}
   */
  removeBookmark(url) {
    return invoke('remove_bookmark', { url });
  },

  /**
   * Recent search queries, most recent first.
   * @returns {Promise<string[]>}
   */
  recentSearches() {
    return invoke('recent_searches');
  },

  /**
   * Record a search query in the history.
   * @param {string} query
   * @returns {Promise<void>}
   */
  recordSearch(query) {
    return invoke('record_search', { query });
  },

  /**
   * Clear the whole search history.
   * @returns {Promise<void>}
   */
  clearSearchHistory() {
    return invoke('clear_search_history');
  },

  // -----------------------------------------------------------------
  // Browser-extension bridge
  // -----------------------------------------------------------------

  /**
   * Extension bridge server state.
   * @returns {Promise<{running: boolean, port: number}>}
   */
  bridgeStatus() {
    return invoke('bridge_status');
  },

  /**
   * Install the browser extension / native host for a browser.
   * @param {string} browser BrowserKind: chromium | chrome | brave |
   *   edge | vivaldi | firefox | librewolf
   * @returns {Promise<void>}
   */
  installExtension(browser) {
    return invoke('install_extension', { browser });
  },

  /**
   * Browsers the extension installer supports on this machine.
   * @returns {Promise<string[]>} BrowserKind[]
   */
  supportedBrowsers() {
    return invoke('supported_browsers');
  },

  // -----------------------------------------------------------------
  // Events
  // -----------------------------------------------------------------

  /**
   * Subscribe to download progress/state events. The backend forwards
   * every engine `EngineEvent` as the Tauri event "download-event";
   * the handler receives the raw Tauri event, whose `payload` is the
   * serde-tagged EngineEvent (camelCase), e.g.
   * `{ jobUpdated: {...} }`, `{ jobCompleted: { id, path } }`,
   * `{ jobFailed: { id, error } }` or `{ queueChanged: null }`.
   *
   * @param {(event: {event: string, payload: object}) => void} handler
   * @returns {Promise<() => void>} resolves to the unlisten function
   */
  onDownloadEvent(handler) {
    return listen('download-event', handler);
  },

  /** Alias for {@link api.onDownloadEvent}. */
  listenDownloadEvent(handler) {
    return listen('download-event', handler);
  },

  /**
   * Subscribe to deep links. The backend forwards every incoming
   * `snaptube://…` link as the Tauri event "deep-link"; the handler
   * receives the raw Tauri event, whose `payload` carries the link
   * (and, for download links, the backend may already have enqueued
   * the download before forwarding).
   *
   * @param {(event: {event: string, payload: any}) => void} handler
   * @returns {Promise<() => void>} resolves to the unlisten function
   */
  onDeepLink(handler) {
    return listen('deep-link', handler);
  },

  /** Alias for {@link api.onDeepLink}. */
  listenDeepLink(handler) {
    return listen('deep-link', handler);
  },

  /**
   * Generic event subscription escape hatch, for event names not
   * covered by the helpers above.
   *
   * @param {string} name Tauri event name
   * @param {(event: {event: string, payload: any}) => void} handler
   * @returns {Promise<() => void>} resolves to the unlisten function
   */
  listen(name, handler) {
    return listen(name, handler);
  },
};

export default api;
