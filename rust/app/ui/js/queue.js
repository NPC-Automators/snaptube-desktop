// queue.js — Download queue UI (Play tab → #downloads-container).
//
// Port of the Kotlin download-queue behaviour (DownloadManager.kt +
// the DownloadTask rows in model/MediaModels.kt, surfaced in the
// Compose UI as the live downloads list):
//
//   - lists every DownloadJob, newest first (`api.listDownloads`)
//   - live progress bars driven by the backend "download-event"
//     listener (`api.onDownloadEvent`): running jobs update their bar,
//     percentage, speed and ETA in place — no full re-render per tick
//   - per-job actions, shown only for the states they apply to:
//       queued / running  → Pause, Cancel
//       paused            → Resume, Cancel
//       failed / cancelled→ Retry
//       completed         → Open folder (reveals the finished file)
//   - "Clear finished" button — removes every completed / failed /
//     cancelled job (`api.clearFinishedDownloads`), disabled while
//     nothing is finished
//
// Vanilla ES module, no framework, no CDN. Backend access goes ONLY
// through js/api.js (`api.*`), per rust/CONTRACT.md. The panel mounts
// into #downloads-container inside the #tab-play panel (see
// index.html) and is initialised by js/main.js:
//
//   import { initQueue } from './queue.js';
//   const queue = initQueue(document.getElementById('downloads-container'));
//   queue.refresh();   // re-load the job list from the backend
//   queue.destroy();   // tear down the event listener
//
// Backend shapes (contract, serde camelCase):
//   DownloadJob { id, url, title, platform, formatId, preset,
//                 outputPath, status, progress (0..1), speedBps,
//                 etaSecs, filesize, downloaded, error,
//                 createdAt, updatedAt }
//   DownloadStatus (serde lowercase):
//                 queued | running | paused | completed | failed | cancelled
//   EngineEvent (serde tagged, camelCase), forwarded as the Tauri
//   event "download-event":
//                 { jobUpdated: DownloadJob }
//                 { jobCompleted: { id, path } }
//                 { jobFailed: { id, error } }
//                 { queueChanged: null }

import { api } from './api.js';

// ---------------------------------------------------------------------------
// Constants / small helpers
// ---------------------------------------------------------------------------

/** Statuses that count as "finished" for the Clear finished button. */
const FINISHED_STATUSES = new Set(['completed', 'failed', 'cancelled']);

/** Statuses that count as active for the header summary. */
const ACTIVE_STATUSES = new Set(['queued', 'running']);

/** Human label per status (the CSS badge lowercases/capitalises too). */
const STATUS_LABELS = {
  queued: 'Queued',
  running: 'Downloading',
  paused: 'Paused',
  completed: 'Completed',
  failed: 'Failed',
  cancelled: 'Cancelled',
};

/** Normalise a backend status value to its lowercase string form. */
function statusOf(job) {
  return String(job?.status ?? '').toLowerCase();
}

/** Clamp a 0..1 (defensively also 0..100) progress value to 0..1. */
function progressFraction(job) {
  const raw = Number(job?.progress);
  if (!Number.isFinite(raw) || raw <= 0) return 0;
  const fraction = raw > 1 ? raw / 100 : raw;
  return Math.min(1, fraction);
}

/**
 * Format a byte count the way core `format_filesize` does
 * (B / KB / MB / GB with one decimal once past whole units).
 */
export function formatBytes(bytes) {
  const n = Number(bytes);
  if (!Number.isFinite(n) || n < 0) return '';
  if (n < 1024) return `${Math.round(n)} B`;
  const units = ['KB', 'MB', 'GB', 'TB'];
  let value = n / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value >= 100 ? Math.round(value) : value.toFixed(1)} ${units[unit]}`;
}

/** Format a transfer speed (bytes/sec) like core `format_speed`. */
export function formatSpeed(bps) {
  const text = formatBytes(bps);
  return text ? `${text}/s` : '';
}

/** Format an ETA in seconds like core `format_eta` (H:MM:SS / M:SS). */
export function formatEta(secs) {
  const n = Number(secs);
  if (!Number.isFinite(n) || n < 0) return '';
  const total = Math.round(n);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const ss = String(s).padStart(2, '0');
  return h > 0
    ? `${h}:${String(m).padStart(2, '0')}:${ss}`
    : `${m}:${ss}`;
}

/** Build an element with a class and optional text content. */
function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text != null) node.textContent = text;
  return node;
}

// ---------------------------------------------------------------------------
// Queue panel
// ---------------------------------------------------------------------------

/**
 * Mount the download queue into `container`.
 *
 * @param {HTMLElement} container the #downloads-container element
 * @param {object} [options]
 * @param {(message: string) => void} [options.onStatus] status-line hook
 *   (defaults to the panel's own status line)
 * @returns {{ refresh: () => Promise<void>, destroy: () => void,
 *             getJobs: () => Array<object> }}
 */
export function initQueue(container, options = {}) {
  if (!container) throw new Error('initQueue: container element is required');

  const state = {
    /** @type {Array<object>} jobs in display order (newest first) */
    jobs: [],
    /** id -> row record for in-place progress updates */
    rows: new Map(),
    /** job ids with an action request currently in flight */
    busy: new Set(),
    unlisten: null,
    destroyed: false,
    refreshQueued: false,
  };

  // --- Static skeleton -----------------------------------------------------
  container.classList.add('queue-panel');
  container.replaceChildren();

  const header = el('div', 'queue-header panel-header');
  const heading = el('h2', 'queue-title panel-title', 'Downloads');
  const summary = el('span', 'queue-summary');
  summary.setAttribute('aria-live', 'polite');
  const clearBtn = el('button', 'btn btn-ghost queue-clear-btn', 'Clear finished');
  clearBtn.type = 'button';
  clearBtn.disabled = true;
  clearBtn.addEventListener('click', () => void clearFinished());
  header.append(heading, summary, clearBtn);

  const statusLine = el('p', 'queue-status status-line');
  statusLine.setAttribute('role', 'status');
  statusLine.setAttribute('aria-live', 'polite');

  const list = el('div', 'queue-list download-list');
  list.setAttribute('role', 'list');
  list.setAttribute('aria-label', 'Download queue');

  const empty = el('p', 'queue-empty empty-state', 'No downloads yet. Queue one from the Download tab and it will appear here.');
  empty.hidden = true;

  container.append(header, statusLine, list, empty);

  function setStatus(message) {
    statusLine.textContent = message ?? '';
    if (typeof options.onStatus === 'function' && message) options.onStatus(message);
  }

  // --- Rendering -----------------------------------------------------------

  function renderAll() {
    list.replaceChildren();
    state.rows.clear();
    for (const job of state.jobs) {
      const record = buildRow(job);
      state.rows.set(job.id, record);
      list.append(record.row);
    }
    empty.hidden = state.jobs.length > 0;
    renderSummary();
  }

  function renderSummary() {
    const active = state.jobs.filter((j) => ACTIVE_STATUSES.has(statusOf(j))).length;
    const paused = state.jobs.filter((j) => statusOf(j) === 'paused').length;
    const done = state.jobs.filter((j) => statusOf(j) === 'completed').length;
    const parts = [];
    if (active) parts.push(`${active} active`);
    if (paused) parts.push(`${paused} paused`);
    if (done) parts.push(`${done} completed`);
    summary.textContent = parts.length ? parts.join(' · ') : '';
    clearBtn.disabled = !state.jobs.some((j) => FINISHED_STATUSES.has(statusOf(j)));
  }

  /** Progress / speed / ETA / size line for one job. */
  function metaText(job) {
    const status = statusOf(job);
    const parts = [];
    const pct = Math.round(progressFraction(job) * 100);
    if (status === 'running' || status === 'paused') parts.push(`${pct}%`);
    const downloaded = formatBytes(job.downloaded);
    const total = formatBytes(job.filesize);
    if (downloaded && total) parts.push(`${downloaded} of ${total}`);
    else if (downloaded) parts.push(downloaded);
    else if (total) parts.push(total);
    if (status === 'running') {
      const speed = formatSpeed(job.speedBps);
      if (speed) parts.push(speed);
      const eta = formatEta(job.etaSecs);
      if (eta) parts.push(`${eta} left`);
    }
    if (status === 'failed' && job.error) parts.push(String(job.error));
    return parts.join(' · ');
  }

  function buildRow(job) {
    const row = el('div', 'queue-row download-row');
    row.setAttribute('role', 'listitem');
    row.dataset.jobId = job.id;

    const main = el('div', 'row-main');
    const title = el('div', 'row-title queue-row-title', job.title || job.url || 'Untitled download');
    title.title = job.title || job.url || '';
    const badge = el('span', 'status job-status');
    const meta = el('div', 'row-meta queue-row-meta');
    main.append(title, meta);

    const actions = el('div', 'row-actions queue-row-actions');

    const progressWrap = el('div', 'progress-wrap');
    const bar = el('div', 'progress progress-bar');
    bar.setAttribute('role', 'progressbar');
    bar.setAttribute('aria-label', `Download progress for ${job.title || job.url || 'download'}`);
    bar.setAttribute('aria-valuemin', '0');
    bar.setAttribute('aria-valuemax', '100');
    const fill = el('span', 'fill progress-fill');
    bar.append(fill);
    const progressMeta = el('div', 'progress-meta download-meta');
    progressWrap.append(bar, progressMeta);

    row.append(main, badge, actions, progressWrap);

    const record = { row, title, badge, meta, actions, bar, fill, progressMeta, status: '' };
    updateRow(record, job);
    return record;
  }

  /**
   * Refresh one row from a job object. Progress-only changes update the
   * bar/meta in place; a status change also rebuilds the action buttons.
   */
  function updateRow(record, job) {
    const status = statusOf(job);
    const fraction = progressFraction(job);

    record.row.dataset.status = status;
    record.title.textContent = job.title || job.url || 'Untitled download';
    record.badge.textContent = STATUS_LABELS[status] ?? (status || 'Unknown');
    record.badge.dataset.status = status;
    record.meta.textContent = job.url ?? '';

    record.fill.style.width = `${Math.round(fraction * 100)}%`;
    record.bar.setAttribute('aria-valuenow', String(Math.round(fraction * 100)));
    record.progressMeta.textContent = metaText(job);

    if (record.status !== status) {
      record.status = status;
      buildActions(record, job);
    }
    // Keep button disabled-state in sync with in-flight actions.
    for (const btn of record.actions.querySelectorAll('button')) {
      btn.disabled = state.busy.has(job.id);
    }
  }

  function buildActions(record, job) {
    const status = statusOf(job);
    record.actions.replaceChildren();
    const add = (label, action) => {
      const btn = el('button', 'btn btn-small queue-action-btn', label);
      btn.type = 'button';
      btn.dataset.action = action;
      btn.disabled = state.busy.has(job.id);
      btn.addEventListener('click', () => void runAction(job.id, action));
      record.actions.append(btn);
    };
    if (status === 'queued' || status === 'running') {
      add('Pause', 'pause');
      add('Cancel', 'cancel');
    } else if (status === 'paused') {
      add('Resume', 'resume');
      add('Cancel', 'cancel');
    } else if (status === 'failed' || status === 'cancelled') {
      add('Retry', 'retry');
    } else if (status === 'completed' && job.outputPath) {
      add('Open folder', 'open');
    }
  }

  // --- Backend actions -----------------------------------------------------

  async function runAction(id, action) {
    if (state.busy.has(id)) return;
    if (action === 'open') {
      const job = state.jobs.find((j) => j.id === id);
      if (job?.outputPath) {
        try {
          await api.openFileLocation(job.outputPath);
        } catch (err) {
          setStatus(`Could not open the file location: ${err}`);
        }
      }
      return;
    }
    state.busy.add(id);
    const record = state.rows.get(id);
    if (record) {
      for (const btn of record.actions.querySelectorAll('button')) btn.disabled = true;
    }
    try {
      if (action === 'pause') await api.pauseDownload(id);
      else if (action === 'resume') await api.resumeDownload(id);
      else if (action === 'cancel') await api.cancelDownload(id);
      else if (action === 'retry') await api.retryDownload(id);
      // The backend emits a download-event for the state change; refresh
      // anyway so the row is correct even if that event was missed.
      await refresh();
    } catch (err) {
      setStatus(`Download action failed: ${err}`);
      await refresh();
    } finally {
      state.busy.delete(id);
    }
  }

  async function clearFinished() {
    clearBtn.disabled = true;
    try {
      const removed = await api.clearFinishedDownloads();
      await refresh();
      setStatus(removed ? `Cleared ${removed} finished download${removed === 1 ? '' : 's'}.` : '');
    } catch (err) {
      setStatus(`Could not clear finished downloads: ${err}`);
      renderSummary();
    }
  }

  // --- Loading + live events ----------------------------------------------

  async function refresh() {
    if (state.destroyed) return;
    try {
      const jobs = await api.listDownloads();
      state.jobs = Array.isArray(jobs) ? jobs : [];
      renderAll();
    } catch (err) {
      setStatus(`Could not load the download queue: ${err}`);
    }
  }

  /** Coalesce bursts of queueChanged events into a single reload. */
  function scheduleRefresh() {
    if (state.refreshQueued || state.destroyed) return;
    state.refreshQueued = true;
    queueMicrotask(() => {
      state.refreshQueued = false;
      void refresh();
    });
  }

  /** Upsert one job from a JobUpdated event, updating its row in place. */
  function upsertJob(job) {
    if (!job || typeof job.id !== 'string') return;
    const index = state.jobs.findIndex((j) => j.id === job.id);
    if (index === -1) {
      state.jobs.unshift(job);
      renderAll();
      return;
    }
    state.jobs[index] = job;
    const record = state.rows.get(job.id);
    if (record) {
      updateRow(record, job);
      renderSummary();
    } else {
      renderAll();
    }
  }

  /**
   * Handle one EngineEvent payload from the "download-event" listener.
   * JobUpdated carries the full job (live progress); JobCompleted /
   * JobFailed carry only an id, so those (and QueueChanged) reload.
   */
  function handleDownloadEvent(payload) {
    if (state.destroyed || !payload || typeof payload !== 'object') return;
    if (payload.jobUpdated) {
      upsertJob(payload.jobUpdated);
    } else if (payload.jobCompleted || payload.jobFailed || 'queueChanged' in payload) {
      scheduleRefresh();
    }
  }

  // Subscribe to live events; the initial list load happens alongside.
  api.onDownloadEvent((event) => handleDownloadEvent(event?.payload))
    .then((unlisten) => {
      if (state.destroyed) unlisten();
      else state.unlisten = unlisten;
    })
    .catch((err) => console.warn('[snaptube] queue: download-event listen failed:', err));
  void refresh();

  return {
    refresh,
    getJobs: () => [...state.jobs],
    destroy() {
      state.destroyed = true;
      if (state.unlisten) {
        state.unlisten();
        state.unlisten = null;
      }
      state.rows.clear();
      container.replaceChildren();
    },
  };
}

export const mountQueue = initQueue;
export const renderQueue = initQueue;
export default initQueue;
