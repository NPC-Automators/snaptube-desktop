// player_extras.js — Player extras: synced lyrics box + keyboard shortcuts.
//
// Port of the two player extras from ui/player/MediaPlayerView.kt
// (ComposeMediaPlayer / GStreamer in Kotlin, HTML5 media in this
// rewrite — see rust/docs/LIBRARIES.md):
//
//   * LyricsSyncBox (MediaPlayerView.kt) — the "Lyrics / Transcript"
//     panel shown beside the vinyl thumbnail in audio-only mode. It
//     lists the subtitle cues, highlights the cue whose
//     [startSec, endSec] window contains the current playback time in
//     the brand colour / bold, and seeks to a cue's start when the cue
//     is clicked. Here the cues come from core subtitle parsing
//     (subtitle.rs: Cue{start_secs, end_secs, text}), surfaced to the
//     frontend in camelCase as { startSec, endSec, text }.
//
//   * The FullPlayerOverlay key handler (onKeyEvent in
//     MediaPlayerView.kt) — Space toggles play/pause, Left/Right seek
//     ∓/±10 s, M toggles mute, F toggles fullscreen. This port adds
//     the conventional HTML5-player bindings the brief requires on
//     top of the Kotlin set: K as a second play/pause key and
//     Up/Down for volume.
//
// Exports (per rust/CONTRACT.md addendum + this module's brief):
//   createLyricsSyncBox(cues, onSeek)   -> HTMLElement (the box)
//   updateLyricsSyncBox(box, currentTime)
//                                       -> active cue index, or -1
//   attachPlayerShortcuts(mediaEl, handlers)
//                                       -> detach() function
//
// Vanilla ES module, no framework, no CDN. This module never talks to
// the Tauri backend (so it does not go through js/api.js): it is pure
// DOM around a caller-owned HTMLMediaElement. Cue text is assigned
// via textContent only — subtitle/lyric lines are untrusted remote
// content and must never be parsed as HTML.

// ---------------------------------------------------------------------------
// Lyrics / transcript sync box
// ---------------------------------------------------------------------------

/** Per-box state, keyed by the element createLyricsSyncBox returned. */
const boxState = new WeakMap();

/** Normalise one cue defensively; returns null for unusable cues. */
function normaliseCue(cue) {
  if (!cue || typeof cue !== 'object') return null;
  const startSec = Number(cue.startSec ?? cue.start_secs ?? cue.start);
  if (!Number.isFinite(startSec) || startSec < 0) return null;
  let endSec = Number(cue.endSec ?? cue.end_secs ?? cue.end);
  if (!Number.isFinite(endSec) || endSec < startSec) endSec = startSec;
  const text = cue.text != null ? String(cue.text) : '';
  return { startSec, endSec, text };
}

/** Format seconds as M:SS (H:MM:SS past an hour), like format_duration. */
function formatClock(totalSecs) {
  const n = Number(totalSecs);
  if (!Number.isFinite(n) || n < 0) return '0:00';
  const total = Math.floor(n);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const ss = String(s).padStart(2, '0');
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${ss}` : `${m}:${ss}`;
}

/**
 * Render the synced lyrics / transcript box for `cues`.
 *
 * The returned element mirrors the Kotlin Surface: a
 * "Lyrics / Transcript" heading over a scrollable list with one row
 * per cue. Call updateLyricsSyncBox(box, t) as playback progresses
 * (typically from the media element's "timeupdate" event) to move
 * the active highlight. Clicking a cue calls
 * `onSeek(cue.startSec, cue, index)`; when no handler is supplied the
 * click is a no-op here — wire the seek in the caller, or pass a
 * media element's seek through the handler.
 *
 * The box also carries convenience handles for callers that prefer
 * methods over the standalone export: `box.update(t)`,
 * `box.setCues(cues)` and `box.getActiveIndex()`.
 *
 * @param {Array<{startSec: number, endSec: number, text: string}>} cues
 * @param {(startSec: number, cue: object, index: number) => void} [onSeek]
 * @returns {HTMLElement} the box element (append it where it belongs)
 */
export function createLyricsSyncBox(cues, onSeek) {
  const box = document.createElement('section');
  box.className = 'lyrics-sync-box lyrics-box';
  box.setAttribute('aria-label', 'Lyrics / Transcript');

  const heading = document.createElement('h3');
  heading.className = 'lyrics-title';
  heading.textContent = 'Lyrics / Transcript';
  box.appendChild(heading);

  const list = document.createElement('div');
  list.className = 'lyrics-list cue-list';
  list.setAttribute('role', 'list');
  box.appendChild(list);

  const state = {
    cues: [],
    rows: [],
    onSeek: typeof onSeek === 'function' ? onSeek : null,
    activeIndex: -1,
    list,
  };
  boxState.set(box, state);

  const render = (nextCues) => {
    state.cues = (Array.isArray(nextCues) ? nextCues : [])
      .map(normaliseCue)
      .filter(Boolean);
    state.rows = [];
    state.activeIndex = -1;
    list.replaceChildren();

    if (state.cues.length === 0) {
      const empty = document.createElement('p');
      empty.className = 'lyrics-empty empty-state';
      empty.textContent = 'No lyrics / transcript available.';
      list.appendChild(empty);
      return;
    }

    state.cues.forEach((cue, index) => {
      const row = document.createElement('button');
      row.type = 'button';
      row.className = 'lyrics-cue cue';
      row.setAttribute('role', 'listitem');
      row.dataset.index = String(index);
      row.dataset.startSec = String(cue.startSec);
      row.dataset.endSec = String(cue.endSec);
      row.title = formatClock(cue.startSec);

      const time = document.createElement('span');
      time.className = 'lyrics-cue-time cue-time';
      time.textContent = formatClock(cue.startSec);
      row.appendChild(time);

      const text = document.createElement('span');
      text.className = 'lyrics-cue-text cue-text';
      text.textContent = cue.text;
      row.appendChild(text);

      row.addEventListener('click', () => {
        if (state.onSeek) state.onSeek(cue.startSec, cue, index);
      });
      list.appendChild(row);
      state.rows.push(row);
    });
  };

  render(cues);

  // Convenience handles (the standalone exports remain canonical).
  box.update = (currentTime) => updateLyricsSyncBox(box, currentTime);
  box.setCues = (nextCues) => render(nextCues);
  box.getActiveIndex = () => state.activeIndex;

  return box;
}

/**
 * Move the lyrics highlight to the cue active at `currentTime`
 * (seconds). A cue is active when startSec <= t <= endSec, exactly
 * the Kotlin predicate. The first matching cue wins the scroll /
 * aria-current treatment; every matching row is highlighted. When
 * the active cue changes, it is scrolled into view (nearest, so the
 * box never yanks the page around). Unknown / foreign elements and
 * non-finite times are ignored.
 *
 * @param {HTMLElement} box element returned by createLyricsSyncBox
 * @param {number} currentTime playback position in seconds
 * @returns {number} the active cue index, or -1 when none is active
 */
export function updateLyricsSyncBox(box, currentTime) {
  const state = box ? boxState.get(box) : null;
  if (!state) return -1;
  const t = Number(currentTime);
  if (!Number.isFinite(t)) return state.activeIndex;

  let firstActive = -1;
  state.cues.forEach((cue, index) => {
    const active = t >= cue.startSec && t <= cue.endSec;
    const row = state.rows[index];
    if (row) {
      row.classList.toggle('active', active);
      row.dataset.active = active ? 'true' : 'false';
      if (active) row.setAttribute('aria-current', 'true');
      else row.removeAttribute('aria-current');
    }
    if (active && firstActive === -1) firstActive = index;
  });

  if (firstActive !== state.activeIndex) {
    state.activeIndex = firstActive;
    const row = firstActive >= 0 ? state.rows[firstActive] : null;
    if (row && typeof row.scrollIntoView === 'function') {
      row.scrollIntoView({ block: 'nearest' });
    }
  }
  return firstActive;
}

// ---------------------------------------------------------------------------
// Keyboard shortcuts
// ---------------------------------------------------------------------------

/** Seek step for ArrowLeft / ArrowRight, as in the Kotlin player. */
const SEEK_STEP_SEC = 10;

/** Volume step for ArrowUp / ArrowDown. */
const VOLUME_STEP = 0.1;

/** True when the event target is a field the user is typing in. */
function isTypingTarget(target) {
  if (!target || typeof target !== 'object') return false;
  if (target.isContentEditable) return true;
  const tag = String(target.tagName || '').toLowerCase();
  if (tag === 'input' || tag === 'textarea' || tag === 'select') {
    return true;
  }
  if (typeof target.closest === 'function') {
    return Boolean(
      target.closest('input, textarea, select, [contenteditable=""], [contenteditable="true"]'),
    );
  }
  return false;
}

/** Clamp a seek target to [0, duration] when the duration is known. */
function clampTime(mediaEl, secs) {
  const duration = Number(mediaEl.duration);
  const lower = Math.max(0, secs);
  return Number.isFinite(duration) && duration > 0
    ? Math.min(lower, duration)
    : lower;
}

/** First function among `names` on `handlers`, or null. */
function pickHandler(handlers, names) {
  for (const name of names) {
    if (typeof handlers[name] === 'function') return handlers[name];
  }
  return null;
}

/**
 * Attach the player keyboard shortcuts for a media element.
 *
 * Bindings (handled keys are preventDefault()ed):
 *   Space / K      toggle play / pause
 *   ArrowRight     seek +10 s
 *   ArrowLeft      seek -10 s
 *   ArrowUp        volume +0.1 (unmutes when raising from mute)
 *   ArrowDown      volume -0.1
 *   M              toggle mute
 *   F              toggle fullscreen (of the media element, or of
 *                  `handlers.fullscreenTarget` when given)
 *
 * Keys are ignored while the user is typing in an input, textarea,
 * select or contentEditable element, and when Ctrl / Meta / Alt is
 * held (browser/OS shortcuts are never hijacked). The listener lives
 * on the media element's document — the Kotlin overlay is focusable
 * and app-scoped while open, and a bare <video> rarely holds focus —
 * but only fires while the media element is still connected.
 *
 * Every action can be overridden through `handlers`; a supplied
 * handler replaces the default media-element behaviour for that
 * action:
 *   onTogglePlay(mediaEl)            togglePlay / onPlayPause
 *   onSeek(deltaSec, mediaEl)        seek
 *   onVolume(delta, mediaEl)         volume / onVolumeChange
 *   onMute(mediaEl)                  toggleMute / onToggleMute
 *   onFullscreen(mediaEl)            toggleFullscreen
 * `handlers.target` may name another EventTarget to listen on
 * instead of the document (e.g. the player container element).
 *
 * @param {HTMLMediaElement} mediaEl the <video>/<audio> element
 * @param {object} [handlers] optional action overrides (see above)
 * @returns {() => void} detach — removes the listener; also exposed
 *   as detach.detach / detach.destroy for convenience
 */
export function attachPlayerShortcuts(mediaEl, handlers = {}) {
  if (!mediaEl || typeof mediaEl !== 'object') {
    throw new Error('attachPlayerShortcuts: media element is required');
  }
  const opts = handlers && typeof handlers === 'object' ? handlers : {};
  const listenTarget =
    opts.target ||
    mediaEl.ownerDocument ||
    (typeof document !== 'undefined' ? document : null);
  if (!listenTarget || typeof listenTarget.addEventListener !== 'function') {
    throw new Error('attachPlayerShortcuts: no event target available');
  }

  const onTogglePlay = pickHandler(opts, ['onTogglePlay', 'togglePlay', 'onPlayPause']);
  const onSeek = pickHandler(opts, ['onSeek', 'seek']);
  const onVolume = pickHandler(opts, ['onVolume', 'volume', 'onVolumeChange']);
  const onMute = pickHandler(opts, ['onMute', 'toggleMute', 'onToggleMute']);
  const onFullscreen = pickHandler(opts, ['onFullscreen', 'toggleFullscreen']);

  const doTogglePlay = () => {
    if (onTogglePlay) {
      onTogglePlay(mediaEl);
    } else if (mediaEl.paused || mediaEl.ended) {
      // play() returns a promise in modern webviews; a rejected one
      // (autoplay policy, missing source) must not surface as an
      // unhandled rejection from a key press.
      const played = mediaEl.play();
      if (played && typeof played.catch === 'function') played.catch(() => {});
    } else {
      mediaEl.pause();
    }
  };

  const doSeek = (deltaSec) => {
    if (onSeek) {
      onSeek(deltaSec, mediaEl);
    } else {
      const current = Number(mediaEl.currentTime);
      if (Number.isFinite(current)) {
        mediaEl.currentTime = clampTime(mediaEl, current + deltaSec);
      }
    }
  };

  const doVolume = (delta) => {
    if (onVolume) {
      onVolume(delta, mediaEl);
    } else {
      const current = Number(mediaEl.volume);
      const base = Number.isFinite(current) ? current : 1;
      mediaEl.volume = Math.min(1, Math.max(0, base + delta));
      if (delta > 0 && mediaEl.muted) mediaEl.muted = false;
    }
  };

  const doMute = () => {
    if (onMute) onMute(mediaEl);
    else mediaEl.muted = !mediaEl.muted;
  };

  const doFullscreen = () => {
    if (onFullscreen) {
      onFullscreen(mediaEl);
      return;
    }
    const doc = mediaEl.ownerDocument || document;
    if (doc.fullscreenElement) {
      const exited = doc.exitFullscreen && doc.exitFullscreen();
      if (exited && typeof exited.catch === 'function') exited.catch(() => {});
      return;
    }
    const target = opts.fullscreenTarget || mediaEl;
    if (target && typeof target.requestFullscreen === 'function') {
      const entered = target.requestFullscreen();
      if (entered && typeof entered.catch === 'function') entered.catch(() => {});
    }
  };

  const onKeyDown = (event) => {
    if (!event || event.defaultPrevented) return;
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    if (isTypingTarget(event.target)) return;
    // A detached media element (player closed) has no shortcuts.
    if (mediaEl.isConnected === false) return;

    const key = typeof event.key === 'string' ? event.key : '';
    const lower = key.length === 1 ? key.toLowerCase() : key;

    let handled = true;
    if (key === ' ' || key === 'Spacebar' || event.code === 'Space' || lower === 'k') {
      doTogglePlay();
    } else if (key === 'ArrowRight') {
      doSeek(SEEK_STEP_SEC);
    } else if (key === 'ArrowLeft') {
      doSeek(-SEEK_STEP_SEC);
    } else if (key === 'ArrowUp') {
      doVolume(VOLUME_STEP);
    } else if (key === 'ArrowDown') {
      doVolume(-VOLUME_STEP);
    } else if (lower === 'm') {
      doMute();
    } else if (lower === 'f') {
      doFullscreen();
    } else {
      handled = false;
    }

    if (handled) event.preventDefault();
  };

  listenTarget.addEventListener('keydown', onKeyDown);

  let detached = false;
  const detach = () => {
    if (detached) return;
    detached = true;
    listenTarget.removeEventListener('keydown', onKeyDown);
  };
  detach.detach = detach;
  detach.destroy = detach;
  return detach;
}

export default attachPlayerShortcuts;
