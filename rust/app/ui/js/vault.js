// vault.js — Vault + Trash panel (Settings tab).
//
// Vanilla ES module, no framework, no CDN. Port of the Kotlin
// `VaultView` and `RecoverDeletedView` in
// ui/settings/SettingsTabScreen.kt:
//
//   * PIN gate: until a PIN exists the panel shows "Create a Vault
//     PIN"; afterwards it shows "Enter Vault PIN" and stays locked
//     until the PIN verifies. The PIN itself is never stored here —
//     the backend keeps only an argon2 hash (snaptube-db vault.rs)
//     and this module only forwards the typed PIN to
//     `api.setVaultPin` / `api.verifyVaultPin`.
//   * PIN rules mirror the Kotlin screen: trimmed, at least 4
//     characters ("PIN must be at least 4 characters"), a wrong PIN
//     reports "Incorrect PIN", and creating a PIN asks for it twice.
//   * Unlocked vault: a "Search private files..." filter over the
//     item titles, a "Change PIN" flow (Save PIN / Cancel, as in
//     Kotlin), one row per vault item with its original location and
//     the date it was added, a Restore ("Move out of Vault") action
//     per item, and a Lock action that drops back to the PIN gate
//     (the Kotlin `unlocked` flag was screen-local state, lost on
//     navigation — main.js's "settings-reset" event re-locks here
//     the same way).
//   * Move to Vault: items normally arrive from the Play tab
//     (Play -> ⋮ -> Move to Vault), so the panel also lists the
//     current library with a "Move to Vault" button per entry,
//     calling `api.moveToVault(libraryEntryId)`.
//   * Trash: "N deleted item(s)" header with an "Empty Trash"
//     action (two-step inline confirm — permanent deletion), one
//     row per trash item with its size and original path, and a
//     Restore action per item. "Trash is empty" when there is
//     nothing to show. The trash is NOT PIN-gated, matching the
//     Kotlin settings screens.
//
// All backend access goes through js/api.js, per the contract:
//   api.vaultStatus()      -> { pinSet, itemCount }
//   api.setVaultPin(pin)   -> void
//   api.verifyVaultPin(pin)-> boolean
//   api.listVault()        -> VaultItem[]  { id, title, path, movedFrom, addedAt }
//   api.moveToVault(id)    -> VaultItem    (id = library entry / download id)
//   api.restoreFromVault(id) -> void
//   api.listTrash()        -> TrashItem[]  { id, title, originalPath, trashPath, filesize, deletedAt }
//   api.restoreTrash(id)   -> void
//   api.emptyTrash()       -> number (bytes freed)
//   api.listLibrary(filter, search) -> LibraryEntry[] (for Move to Vault)
//
// Inter-module wiring (no direct imports of sibling panels):
//   * Play: clicking a vault row calls `options.onPlay(item)` when
//     the host supplies it; otherwise it dispatches a bubbling
//     `snaptube:play-request` CustomEvent with
//     `detail = { item, vaultItem: item }` (item.path is the file
//     inside the vault), like the Kotlin row click -> onPlay(task).
//   * Toasts: `options.showToast(message, type)` when supplied,
//     otherwise an "app-toast" CustomEvent on window, which
//     main.js renders.

import { api } from './api.js';

/** Minimum PIN length, from the Kotlin VaultView validation. */
export const MIN_PIN_LENGTH = 4;

// ---------------------------------------------------------------------------
// Small pure formatting helpers (mirror core format_utils.rs /
// Kotlin FormatUtils: sizes as B / KB / MB / GB with 1024 steps).
// ---------------------------------------------------------------------------

/** Format a byte count: `512 B`, `1.5 KB`, `23.4 MB`, `1.2 GB`. */
export function formatBytes(bytes) {
  const value = Number(bytes);
  if (!Number.isFinite(value) || value <= 0) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let size = value;
  let unit = 0;
  while (size >= 1024 && unit < units.length - 1) {
    size /= 1024;
    unit += 1;
  }
  const text = unit === 0 ? String(Math.floor(size)) : size.toFixed(1);
  return `${text} ${units[unit]}`;
}

/** Format unix seconds as a short local date/time; '' when unknown. */
export function formatTimestamp(unixSecs) {
  const secs = Number(unixSecs);
  if (!Number.isFinite(secs) || secs <= 0) return '';
  const date = new Date(secs * 1000);
  if (Number.isNaN(date.getTime())) return '';
  return date.toLocaleString(undefined, {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
}

// ---------------------------------------------------------------------------
// Panel state
// ---------------------------------------------------------------------------

const state = {
  /** @type {HTMLElement | null} */
  root: null,
  /** @type {{onPlay: Function|null, showToast: Function|null}} */
  handlers: { onPlay: null, showToast: null },
  /** @type {{pinSet: boolean, itemCount: number} | null} */
  status: null,
  statusError: '',
  /** PIN-gate mode: 'create' | 'unlock' | 'change'. */
  pinMode: 'unlock',
  unlocked: false,
  pinError: '',
  pinBusy: false,
  /** @type {Array<object>} VaultItem[] as returned by api.listVault */
  vaultItems: [],
  vaultQuery: '',
  vaultError: '',
  vaultLoading: false,
  /** @type {Array<object>} LibraryEntry[] offered for Move to Vault */
  libraryItems: [],
  libraryLoaded: false,
  libraryError: '',
  /** @type {Array<object>} TrashItem[] as returned by api.listTrash */
  trashItems: [],
  trashError: '',
  trashLoading: false,
  /** Two-step Empty Trash confirm is armed. */
  emptyConfirmArmed: false,
  /** Ids with an action in flight, to disable double clicks. */
  busyIds: new Set(),
  elements: null,
};

// ---------------------------------------------------------------------------
// DOM helpers (item data is only ever assigned via textContent /
// properties, never interpolated into HTML, so titles and paths
// cannot inject markup).
// ---------------------------------------------------------------------------

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text != null) node.textContent = text;
  return node;
}

function toast(message, type = 'info') {
  if (!message) return;
  if (typeof state.handlers.showToast === 'function') {
    state.handlers.showToast(message, type);
    return;
  }
  window.dispatchEvent(
    new CustomEvent('app-toast', { detail: { message, type } }),
  );
}

function errorText(err, fallback) {
  if (err && typeof err === 'object' && err.message) return String(err.message);
  if (typeof err === 'string' && err) return err;
  return fallback;
}

// ---------------------------------------------------------------------------
// Skeleton: a vault section (PIN gate / contents) + a trash section.
// The whole panel re-renders from state on every change; the PIN and
// search inputs are rebuilt too, so their values live in state and
// are restored on render (focus is re-applied to the PIN field while
// the gate is up, as the Kotlin screen kept the field focused).
// ---------------------------------------------------------------------------

function buildSkeleton(root) {
  root.replaceChildren();

  const vaultSection = el('section', 'vault-panel');
  vaultSection.setAttribute('aria-label', 'Vault');

  const trashSection = el('section', 'trash-panel');
  trashSection.setAttribute('aria-label', 'Trash');

  root.append(vaultSection, trashSection);
  return { vaultSection, trashSection };
}

function render() {
  if (!state.elements) return;
  renderVaultSection();
  renderTrashSection();
}

// ---------------------------------------------------------------------------
// Vault section
// ---------------------------------------------------------------------------

function renderVaultSection() {
  const section = state.elements.vaultSection;
  section.replaceChildren();

  const heading = el('h2', 'section-title', 'Vault');
  section.appendChild(heading);

  if (state.statusError) {
    const box = el('div', 'error-state');
    box.appendChild(el('p', 'error-text', state.statusError));
    const retry = el('button', 'btn', 'Retry');
    retry.type = 'button';
    retry.addEventListener('click', () => void refreshStatus());
    box.appendChild(retry);
    section.appendChild(box);
    return;
  }

  if (!state.status) {
    const box = el('div', 'loading');
    box.appendChild(el('span', 'spinner'));
    box.appendChild(el('p', '', 'Loading vault…'));
    section.appendChild(box);
    return;
  }

  if (!state.unlocked) {
    section.appendChild(buildPinGate());
    return;
  }

  section.appendChild(buildVaultContents());
}

/**
 * The PIN gate, in one of three modes (Kotlin VaultView):
 *   create — no PIN stored yet:      "Create a Vault PIN" / Save PIN
 *   unlock — PIN stored, locked:     "Enter Vault PIN"    / Unlock Vault
 *   change — unlocked, changing PIN: "Enter New Vault PIN" / Save PIN + Cancel
 * Create mode asks for the PIN twice; the Kotlin original did not,
 * but a mistyped first PIN would otherwise lock the user out of
 * their own vault with no recovery path in the app.
 */
function buildPinGate() {
  const mode = state.pinMode;
  const box = el('div', 'pin-box vault-lock');

  box.appendChild(el('div', 'empty-icon', '🔒'));
  const title =
    mode === 'change'
      ? 'Enter New Vault PIN'
      : mode === 'create'
        ? 'Create a Vault PIN'
        : 'Enter Vault PIN';
  box.appendChild(el('h3', 'pin-title', title));

  const form = el('form', 'pin-form');
  form.setAttribute('autocomplete', 'off');

  const pinInput = el('input', 'pin-input');
  pinInput.type = 'password';
  pinInput.placeholder = '4+ digits PIN';
  pinInput.setAttribute('aria-label', title);
  pinInput.setAttribute('autocomplete', 'off');
  pinInput.disabled = state.pinBusy;
  form.appendChild(pinInput);

  let confirmInput = null;
  if (mode === 'create') {
    confirmInput = el('input', 'pin-input');
    confirmInput.type = 'password';
    confirmInput.placeholder = 'Confirm PIN';
    confirmInput.setAttribute('aria-label', 'Confirm PIN');
    confirmInput.setAttribute('autocomplete', 'off');
    confirmInput.disabled = state.pinBusy;
    form.appendChild(confirmInput);
  }

  if (state.pinError) {
    form.appendChild(el('p', 'error-text pin-error', state.pinError));
  }

  const actions = el('div', 'pin-actions');
  if (mode === 'change') {
    const cancel = el('button', 'btn btn-ghost', 'Cancel');
    cancel.type = 'button';
    cancel.disabled = state.pinBusy;
    cancel.addEventListener('click', () => {
      state.pinMode = 'unlock';
      state.pinError = '';
      renderVaultSection();
    });
    actions.appendChild(cancel);
  }
  const submit = el(
    'button',
    'btn btn-primary',
    mode === 'unlock' ? 'Unlock Vault' : 'Save PIN',
  );
  submit.type = 'submit';
  submit.disabled = state.pinBusy;
  actions.appendChild(submit);
  form.appendChild(actions);

  form.addEventListener('submit', (event) => {
    event.preventDefault();
    void submitPin(pinInput.value, confirmInput ? confirmInput.value : null);
  });

  box.appendChild(form);
  // Keep the PIN field focused while the gate is up (Kotlin kept the
  // single field front and centre); do not steal focus on re-renders
  // triggered from elsewhere once the user has clicked away.
  queueMicrotask(() => {
    if (document.activeElement === document.body) pinInput.focus();
  });
  return box;
}

async function submitPin(rawPin, rawConfirm) {
  if (state.pinBusy) return;
  const pin = String(rawPin || '').trim();
  if (pin.length < MIN_PIN_LENGTH) {
    state.pinError = 'PIN must be at least 4 characters';
    renderVaultSection();
    focusPinInput();
    return;
  }

  state.pinBusy = true;
  state.pinError = '';
  renderVaultSection();

  try {
    if (state.pinMode === 'unlock') {
      const ok = await api.verifyVaultPin(pin);
      if (!ok) {
        state.pinError = 'Incorrect PIN';
        return;
      }
      state.unlocked = true;
      toast('Vault unlocked', 'success');
      await loadVaultItems();
      await loadLibraryItems();
    } else {
      // create | change
      if (state.pinMode === 'create' && String(rawConfirm || '').trim() !== pin) {
        state.pinError = 'PINs do not match';
        return;
      }
      await api.setVaultPin(pin);
      const wasChange = state.pinMode === 'change';
      state.pinMode = 'unlock';
      state.unlocked = true;
      if (state.status) state.status.pinSet = true;
      toast(wasChange ? 'Vault PIN changed' : 'Vault PIN created', 'success');
      await loadVaultItems();
      await loadLibraryItems();
    }
  } catch (err) {
    state.pinError = errorText(err, 'Something went wrong. Try again.');
  } finally {
    state.pinBusy = false;
    renderVaultSection();
    if (!state.unlocked || state.pinError) focusPinInput();
  }
}

function focusPinInput() {
  const input = state.elements?.vaultSection.querySelector('.pin-input');
  if (input) {
    input.focus();
    input.select();
  }
}

/** Drop back to the PIN gate (Kotlin lost `unlocked` on navigation). */
export function lockVault() {
  state.unlocked = false;
  state.pinMode = 'unlock';
  state.pinError = '';
  state.vaultItems = [];
  state.libraryItems = [];
  state.libraryLoaded = false;
  state.vaultQuery = '';
  if (state.elements) renderVaultSection();
}

/** The unlocked vault contents: search + Change PIN + item rows. */
function buildVaultContents() {
  const wrap = el('div', 'vault-contents');

  // Toolbar: search field (filters titles, as in Kotlin) + actions.
  const toolbar = el('div', 'vault-toolbar');
  const searchWrap = el('div', 'search-bar');
  const search = el('input', 'vault-search');
  search.type = 'search';
  search.placeholder = 'Search private files...';
  search.setAttribute('aria-label', 'Search private files');
  search.value = state.vaultQuery;
  search.addEventListener('input', () => {
    state.vaultQuery = search.value;
    renderVaultListOnly();
  });
  searchWrap.appendChild(search);
  toolbar.appendChild(searchWrap);

  const changePin = el('button', 'btn btn-ghost', 'Change PIN');
  changePin.type = 'button';
  changePin.addEventListener('click', () => {
    state.pinMode = 'change';
    state.pinError = '';
    renderVaultSection();
    focusPinInput();
  });
  toolbar.appendChild(changePin);

  const lock = el('button', 'btn btn-ghost', 'Lock');
  lock.type = 'button';
  lock.addEventListener('click', () => lockVault());
  toolbar.appendChild(lock);

  wrap.appendChild(toolbar);

  const listHost = el('div', 'vault-list-host');
  listHost.appendChild(buildVaultList());
  wrap.appendChild(listHost);

  wrap.appendChild(buildMoveToVaultSection());
  return wrap;
}

/** Re-render only the item list (search typing must not lose focus). */
function renderVaultListOnly() {
  const host = state.elements?.vaultSection.querySelector('.vault-list-host');
  if (!host) {
    renderVaultSection();
    return;
  }
  host.replaceChildren(buildVaultList());
}

function filteredVaultItems() {
  const query = state.vaultQuery.trim().toLowerCase();
  if (!query) return state.vaultItems;
  return state.vaultItems.filter((item) =>
    String(item?.title || '').toLowerCase().includes(query),
  );
}

function buildVaultList() {
  const host = el('div', 'vault-list-wrap');

  if (state.vaultError) {
    const banner = el('div', 'error-banner');
    banner.appendChild(el('span', '', state.vaultError));
    const retry = el('button', 'btn btn-sm', 'Retry');
    retry.type = 'button';
    retry.addEventListener('click', () => void loadVaultItems(true));
    banner.appendChild(retry);
    host.appendChild(banner);
    return host;
  }

  if (state.vaultLoading) {
    const box = el('div', 'loading');
    box.appendChild(el('span', 'spinner sm'));
    box.appendChild(el('p', '', 'Loading vault items…'));
    host.appendChild(box);
    return host;
  }

  const items = filteredVaultItems();
  if (items.length === 0) {
    const box = el('div', 'empty-state');
    box.appendChild(
      el(
        'p',
        'empty-text',
        state.vaultItems.length === 0
          ? 'Your private Vault is empty. Use Private Download or Play -> ⋮ -> Move to Vault.'
          : 'No vault items match your search.',
      ),
    );
    host.appendChild(box);
    return host;
  }

  const list = el('div', 'list vault-list');
  for (const item of items) list.appendChild(buildVaultRow(item));
  host.appendChild(list);
  return host;
}

function buildVaultRow(item) {
  const row = el('div', 'row vault-row');
  row.dataset.itemId = item?.id || '';

  const main = el('div', 'row-main');
  const titleBtn = el('button', 'row-title vault-row-title', item?.title || 'Untitled');
  titleBtn.type = 'button';
  titleBtn.title = 'Play';
  titleBtn.addEventListener('click', () => requestPlay(item));
  main.appendChild(titleBtn);
  const meta = [item?.movedFrom, formatTimestamp(item?.addedAt)]
    .filter(Boolean)
    .join(' • ');
  if (meta) main.appendChild(el('p', 'row-meta', meta));
  row.appendChild(main);

  const actions = el('div', 'row-actions');
  const busy = state.busyIds.has(item?.id);

  const restore = el('button', 'btn btn-ghost btn-sm', 'Move out of Vault');
  restore.type = 'button';
  restore.disabled = busy;
  restore.setAttribute(
    'aria-label',
    item?.title ? `Move ${item.title} out of Vault` : 'Move out of Vault',
  );
  restore.addEventListener('click', () => void restoreVaultItem(item));
  actions.appendChild(restore);

  row.appendChild(actions);
  return row;
}

/**
 * "Move to Vault" picker: the current library, one row per entry.
 * This is the in-panel half of the move flow; the Play tab's
 * per-item menu calls the same `api.moveToVault(id)`.
 */
function buildMoveToVaultSection() {
  const section = el('div', 'vault-add');
  section.appendChild(el('h3', 'subsection-title', 'Move to Vault'));

  if (state.libraryError) {
    const banner = el('div', 'error-banner');
    banner.appendChild(el('span', '', state.libraryError));
    const retry = el('button', 'btn btn-sm', 'Retry');
    retry.type = 'button';
    retry.addEventListener('click', () => void loadLibraryItems(true));
    banner.appendChild(retry);
    section.appendChild(banner);
    return section;
  }

  if (!state.libraryLoaded) {
    const box = el('div', 'loading');
    box.appendChild(el('span', 'spinner sm'));
    section.appendChild(box);
    return section;
  }

  // Library entries already vaulted keep the same id as their vault
  // item (the backend records them under it), so filter those out.
  const vaultIds = new Set(state.vaultItems.map((item) => item?.id));
  const available = state.libraryItems.filter((entry) => !vaultIds.has(entry?.id));

  if (available.length === 0) {
    section.appendChild(
      el('p', 'empty-text', 'Nothing in your library to move right now.'),
    );
    return section;
  }

  const list = el('div', 'list vault-add-list');
  for (const entry of available) {
    const row = el('div', 'row vault-add-row');
    row.dataset.itemId = entry?.id || '';
    const main = el('div', 'row-main');
    main.appendChild(el('span', 'row-title', entry?.title || 'Untitled'));
    const meta = [entry?.path, formatBytes(entry?.filesize)]
      .filter(Boolean)
      .join(' • ');
    if (meta) main.appendChild(el('p', 'row-meta', meta));
    row.appendChild(main);

    const move = el('button', 'btn btn-ghost btn-sm', 'Move to Vault');
    move.type = 'button';
    move.disabled = state.busyIds.has(entry?.id);
    move.setAttribute(
      'aria-label',
      entry?.title ? `Move ${entry.title} to Vault` : 'Move to Vault',
    );
    move.addEventListener('click', () => void moveLibraryItemToVault(entry));
    row.appendChild(move);
    list.appendChild(row);
  }
  section.appendChild(list);
  return section;
}

// ---------------------------------------------------------------------------
// Trash section
// ---------------------------------------------------------------------------

function renderTrashSection() {
  const section = state.elements.trashSection;
  section.replaceChildren();

  section.appendChild(el('h2', 'section-title', 'Trash'));

  if (state.trashError) {
    const banner = el('div', 'error-banner');
    banner.appendChild(el('span', '', state.trashError));
    const retry = el('button', 'btn btn-sm', 'Retry');
    retry.type = 'button';
    retry.addEventListener('click', () => void loadTrashItems(true));
    banner.appendChild(retry);
    section.appendChild(banner);
    return;
  }

  if (state.trashLoading) {
    const box = el('div', 'loading');
    box.appendChild(el('span', 'spinner sm'));
    box.appendChild(el('p', '', 'Loading trash…'));
    section.appendChild(box);
    return;
  }

  if (state.trashItems.length === 0) {
    const box = el('div', 'empty-state');
    box.appendChild(el('p', 'empty-text', 'Trash is empty'));
    section.appendChild(box);
    return;
  }

  const header = el('div', 'trash-header');
  header.appendChild(
    el('span', 'trash-count', `${state.trashItems.length} deleted item(s)`),
  );
  const emptyBtn = el(
    'button',
    state.emptyConfirmArmed ? 'btn btn-danger btn-sm' : 'btn btn-danger-ghost btn-sm',
    state.emptyConfirmArmed ? 'Confirm Empty Trash' : 'Empty Trash',
  );
  emptyBtn.type = 'button';
  emptyBtn.addEventListener('click', () => {
    if (!state.emptyConfirmArmed) {
      // First click arms the confirm; it disarms on the next render
      // cycle or after a few seconds, so a stray click can never
      // permanently delete anything.
      state.emptyConfirmArmed = true;
      renderTrashSection();
      setTimeout(() => {
        if (state.emptyConfirmArmed) {
          state.emptyConfirmArmed = false;
          if (state.elements) renderTrashSection();
        }
      }, 4000);
      return;
    }
    void emptyTrash();
  });
  header.appendChild(emptyBtn);
  section.appendChild(header);

  const list = el('div', 'list trash-list');
  for (const item of state.trashItems) list.appendChild(buildTrashRow(item));
  section.appendChild(list);
}

function buildTrashRow(item) {
  const row = el('div', 'row trash-row');
  row.dataset.itemId = item?.id || '';

  const main = el('div', 'row-main');
  main.appendChild(el('span', 'row-title', item?.title || 'Untitled'));
  const meta = [
    formatBytes(item?.filesize),
    item?.originalPath,
    formatTimestamp(item?.deletedAt),
  ]
    .filter(Boolean)
    .join(' • ');
  if (meta) main.appendChild(el('p', 'row-meta', meta));
  row.appendChild(main);

  const restore = el('button', 'btn btn-ghost btn-sm', 'Restore');
  restore.type = 'button';
  restore.disabled = state.busyIds.has(item?.id);
  restore.setAttribute(
    'aria-label',
    item?.title ? `Restore ${item.title}` : 'Restore',
  );
  restore.addEventListener('click', () => void restoreTrashItem(item));
  row.appendChild(restore);
  return row;
}

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

/**
 * Play a vault item: hand it to the host's player when one is
 * registered, otherwise broadcast the shared play-request event
 * (the Kotlin vault row click -> onPlay(task)).
 */
function requestPlay(item) {
  if (!item || !item.path) return;
  if (typeof state.handlers.onPlay === 'function') {
    state.handlers.onPlay(item);
    return;
  }
  const detail = {
    item: {
      id: item.id,
      title: item.title || '',
      path: item.path,
      url: item.path,
    },
    vaultItem: item,
  };
  const target = state.root || document;
  target.dispatchEvent(
    new CustomEvent('snaptube:play-request', { detail, bubbles: true }),
  );
}

async function restoreVaultItem(item) {
  if (!item?.id || state.busyIds.has(item.id)) return;
  state.busyIds.add(item.id);
  renderVaultListOnly();
  try {
    await api.restoreFromVault(item.id);
    state.vaultItems = state.vaultItems.filter((v) => v.id !== item.id);
    if (state.status) state.status.itemCount = state.vaultItems.length;
    toast(`Moved out of Vault: ${item.title || 'item'}`, 'success');
    // The restored file is a library/download item again.
    await loadLibraryItems();
  } catch (err) {
    toast(errorText(err, 'Could not restore the vault item.'), 'error');
    await loadVaultItems();
  } finally {
    state.busyIds.delete(item.id);
    renderVaultSection();
  }
}

async function moveLibraryItemToVault(entry) {
  if (!entry?.id || state.busyIds.has(entry.id)) return;
  state.busyIds.add(entry.id);
  renderVaultSection();
  try {
    const item = await api.moveToVault(entry.id);
    if (item && item.id) {
      state.vaultItems = [item, ...state.vaultItems.filter((v) => v.id !== item.id)];
    } else {
      await loadVaultItems();
    }
    state.libraryItems = state.libraryItems.filter((e) => e.id !== entry.id);
    if (state.status) state.status.itemCount = state.vaultItems.length;
    toast(`Moved to Vault: ${entry.title || 'item'}`, 'success');
  } catch (err) {
    toast(errorText(err, 'Could not move the item to the vault.'), 'error');
    await loadVaultItems();
    await loadLibraryItems();
  } finally {
    state.busyIds.delete(entry.id);
    renderVaultSection();
  }
}

async function restoreTrashItem(item) {
  if (!item?.id || state.busyIds.has(item.id)) return;
  state.busyIds.add(item.id);
  renderTrashSection();
  try {
    await api.restoreTrash(item.id);
    state.trashItems = state.trashItems.filter((t) => t.id !== item.id);
    toast(`Restored: ${item.title || 'item'}`, 'success');
  } catch (err) {
    toast(errorText(err, 'Could not restore the trash item.'), 'error');
    await loadTrashItems();
  } finally {
    state.busyIds.delete(item.id);
    renderTrashSection();
  }
}

async function emptyTrash() {
  state.emptyConfirmArmed = false;
  try {
    const freed = await api.emptyTrash();
    state.trashItems = [];
    const freedText = formatBytes(freed);
    toast(
      Number(freed) > 0 ? `Trash emptied — freed ${freedText}` : 'Trash emptied',
      'success',
    );
  } catch (err) {
    toast(errorText(err, 'Could not empty the trash.'), 'error');
    await loadTrashItems();
  } finally {
    renderTrashSection();
  }
}

// ---------------------------------------------------------------------------
// Loading
// ---------------------------------------------------------------------------

/** (Re)read the vault status and pick the right PIN-gate mode. */
export async function refreshStatus() {
  state.statusError = '';
  try {
    const status = await api.vaultStatus();
    state.status = {
      pinSet: Boolean(status?.pinSet),
      itemCount: Number(status?.itemCount) || 0,
    };
    if (!state.status.pinSet) {
      state.pinMode = 'create';
      state.unlocked = false;
    } else if (state.pinMode === 'create') {
      state.pinMode = 'unlock';
    }
  } catch (err) {
    state.statusError = errorText(err, 'Unable to load vault status.');
  }
  renderVaultSection();
  return state.status;
}

/** (Re)load the vault item list. No-op while the vault is locked. */
export async function loadVaultItems(rerender = false) {
  if (!state.unlocked) return state.vaultItems;
  state.vaultLoading = true;
  state.vaultError = '';
  if (rerender) renderVaultListOnly();
  try {
    const items = await api.listVault();
    state.vaultItems = Array.isArray(items) ? items : [];
    if (state.status) state.status.itemCount = state.vaultItems.length;
  } catch (err) {
    state.vaultError = errorText(err, 'Unable to load vault items.');
  } finally {
    state.vaultLoading = false;
    renderVaultSection();
  }
  return state.vaultItems;
}

/** (Re)load the library list offered by the Move to Vault picker. */
export async function loadLibraryItems(rerender = false) {
  if (!state.unlocked) return state.libraryItems;
  state.libraryError = '';
  if (rerender) renderVaultSection();
  try {
    const entries = await api.listLibrary('all', '');
    state.libraryItems = Array.isArray(entries) ? entries : [];
    state.libraryLoaded = true;
  } catch (err) {
    state.libraryError = errorText(err, 'Unable to load the library.');
    state.libraryLoaded = false;
  }
  if (state.elements) renderVaultSection();
  return state.libraryItems;
}

/** (Re)load the trash item list. */
export async function loadTrashItems(rerender = false) {
  state.trashLoading = true;
  state.trashError = '';
  if (rerender) renderTrashSection();
  try {
    const items = await api.listTrash();
    state.trashItems = Array.isArray(items) ? items : [];
  } catch (err) {
    state.trashError = errorText(err, 'Unable to load the trash.');
  } finally {
    state.trashLoading = false;
    if (state.elements) renderTrashSection();
  }
  return state.trashItems;
}

/** Reload everything the panel shows (status, vault if unlocked, trash). */
export async function refreshVault() {
  await refreshStatus();
  if (state.unlocked) {
    await loadVaultItems();
    await loadLibraryItems();
  }
  await loadTrashItems();
}

/** Whether the vault is currently unlocked in this panel instance. */
export function isUnlocked() {
  return state.unlocked;
}

// ---------------------------------------------------------------------------
// Initialisation
// ---------------------------------------------------------------------------

/**
 * Render the Vault + Trash panel into a container and load the
 * vault status and trash list. The vault contents stay behind the
 * PIN gate until the PIN is created / verified.
 *
 * @param {HTMLElement|string} [container] element or selector;
 *   defaults to `#vault-container`, falling back to
 *   `#settings-container` (declared in index.html).
 * @param {{onPlay?: (item: object) => void,
 *          showToast?: (message: string, type?: string) => void}} [options]
 * @returns {Promise<HTMLElement>} the container the panel rendered into
 */
export async function initVault(container, options = {}) {
  const root =
    (typeof container === 'string' ? document.querySelector(container) : container) ||
    document.getElementById('vault-container') ||
    document.getElementById('settings-container');
  if (!root) throw new Error('vault: no container found (#vault-container / #settings-container)');

  state.root = root;
  state.handlers = {
    onPlay: typeof options.onPlay === 'function' ? options.onPlay : null,
    showToast: typeof options.showToast === 'function' ? options.showToast : null,
  };
  state.elements = buildSkeleton(root);
  render();

  // Leaving the Settings tab resets its screens in the Kotlin app
  // (Main.kt), which dropped the vault's unlocked flag with them.
  window.addEventListener('settings-reset', () => lockVault());

  await refreshStatus();
  await loadTrashItems();
  return root;
}

/** Conventional mount alias used by main.js's module plan. */
export const mountVault = initVault;
/** Generic mount alias. */
export const mount = initVault;

export default {
  MIN_PIN_LENGTH,
  initVault,
  mountVault,
  mount,
  refreshVault,
  refreshStatus,
  loadVaultItems,
  loadLibraryItems,
  loadTrashItems,
  lockVault,
  isUnlocked,
  formatBytes,
  formatTimestamp,
};
