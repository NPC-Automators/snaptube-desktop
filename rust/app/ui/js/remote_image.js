// remote_image.js — Coil replacement: remote thumbnails for the webview.
//
// Port of `RemoteThumbnail` in ui/components/SnaptubeComponents.kt,
// which used Coil3's `AsyncImage` (coil-compose + coil-network-ktor3,
// see rust/docs/LIBRARIES.md) over a placeholder box: a card-coloured
// background with a muted play glyph, the image cropped to fill.
//
// The webview needs no image library for that: a native <img> already
// decodes, caches and crops. This module wraps it with the pieces Coil
// provided implicitly:
//
//   * lazy loading — `loading="lazy"` / `decoding="async"` plus an
//     IntersectionObserver gate: the real URL is only assigned once the
//     element is near the viewport, so long grids/feeds never fetch
//     hundreds of thumbnails up front;
//   * placeholder — a card-coloured background (with a generated
//     gradient underneath) is visible from the first paint, before any
//     bytes arrive;
//   * fade-in — the real image fades in on load once it has been seen
//     intersecting (no fade under prefers-reduced-motion);
//   * error fallback — a failed (or missing) URL swaps to a generated
//     initials/gradient placeholder: an inline SVG data-URI derived
//     deterministically from the alt text, so the same title always
//     gets the same gradient and initials, with no network request.
//
// Disk caching of thumbnails for offline/library use lives on the Rust
// side in engine `thumbnail.rs` (sha256-named files); this module only
// owns the in-webview presentation and the browser HTTP cache.
//
// Vanilla ES module: no framework, no CDN, no external dependencies.

// ---------------------------------------------------------------------------
// Styles (injected once — this module owns its classes, app.css has no
// remote-image rules)
// ---------------------------------------------------------------------------

const STYLE_ID = 'remote-image-styles';

const CSS = `
.remote-image {
  background-color: var(--bg-card, #242424);
  object-fit: cover;
  transition: opacity 0.35s ease;
}
.remote-image.is-placeholder {
  background-color: var(--bg-elevated, #202020);
}
.remote-image.is-fading {
  opacity: 0;
}
.remote-image.is-loaded {
  opacity: 1;
}
.remote-image.is-fallback {
  opacity: 1;
}
@media (prefers-reduced-motion: reduce) {
  .remote-image { transition: none; }
}
`;

function ensureStyles() {
  if (typeof document === 'undefined') return;
  if (document.getElementById(STYLE_ID)) return;
  const style = document.createElement('style');
  style.id = STYLE_ID;
  style.textContent = CSS;
  document.head?.append(style);
}

// ---------------------------------------------------------------------------
// Generated placeholder (initials + gradient SVG data-URI)
// ---------------------------------------------------------------------------

/** Deterministic gradient pairs (dark, readable under white initials). */
const GRADIENTS = [
  ['#ff5722', '#b23c17'], // Snaptube orange
  ['#7b1fa2', '#4a1063'],
  ['#1565c0', '#0d3c78'],
  ['#00695c', '#003d33'],
  ['#ad1457', '#6d0b36'],
  ['#4527a0', '#28145e'],
  ['#ef6c00', '#8f3f00'],
  ['#2e7d32', '#17451a'],
  ['#00838f', '#004c54'],
  ['#5d4037', '#2f211c'],
];

/** Small stable string hash (djb2) — picks the gradient, nothing more. */
function hashText(text) {
  let hash = 5381;
  const s = String(text ?? '');
  for (let i = 0; i < s.length; i += 1) {
    hash = ((hash << 5) + hash + s.charCodeAt(i)) >>> 0;
  }
  return hash;
}

/**
 * Up to two initials from a label: first letters of the first two
 * words ("Arijit Singh" -> "AS", "lofi beats" -> "LB"). Falls back to
 * the play glyph the Kotlin placeholder showed when there is no text.
 */
function initialsFor(label) {
  const words = String(label ?? '')
    .trim()
    .split(/\s+/)
    .filter(Boolean);
  if (words.length === 0) return '▶';
  // Alphanumerics only: the initials are interpolated into the SVG
  // placeholder, so a leading '<'/'&' from a title must never reach it.
  const letterOf = (word) => {
    const ch = Array.from(word ?? '')[0] ?? '';
    return /[\p{L}\p{N}]/u.test(ch) ? ch : '';
  };
  const initials = `${letterOf(words[0])}${letterOf(words[1])}`.toUpperCase();
  return initials || '▶';
}

/**
 * Build the fallback image: a 320x180 SVG with a diagonal gradient
 * (seeded by the label), the label's initials centred, and a subtle
 * play triangle beneath them — echoing RemoteThumbnail's muted
 * PlayArrow over the card background. Returned as a data-URI suitable
 * for `img.src`; never touches the network.
 *
 * @param {string} label alt/title text the placeholder stands in for
 * @returns {string} `data:image/svg+xml,...` URI
 */
function placeholderDataUri(label) {
  const seed = String(label ?? '').trim();
  const [from, to] = GRADIENTS[hashText(seed || 'snaptube') % GRADIENTS.length];
  const initials = initialsFor(seed);
  const fontSize = initials === '▶' ? 44 : 56;
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180" viewBox="0 0 320 180">` +
    `<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">` +
    `<stop offset="0" stop-color="${from}"/><stop offset="1" stop-color="${to}"/>` +
    `</linearGradient></defs>` +
    `<rect width="320" height="180" fill="url(#g)"/>` +
    `<text x="160" y="98" font-family="system-ui, sans-serif" font-size="${fontSize}" ` +
    `font-weight="700" fill="rgba(255,255,255,0.92)" text-anchor="middle">${initials}</text>` +
    `<path d="M152 122 L172 133 L152 144 Z" fill="rgba(255,255,255,0.55)"/>` +
    `</svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

// ---------------------------------------------------------------------------
// IntersectionObserver gate (one shared observer for every thumbnail)
// ---------------------------------------------------------------------------

let sharedObserver = null;
const pendingLoads = new WeakMap();

function observer() {
  if (typeof IntersectionObserver === 'undefined') return null;
  if (sharedObserver) return sharedObserver;
  sharedObserver = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        if (!entry.isIntersecting) continue;
        sharedObserver.unobserve(entry.target);
        const start = pendingLoads.get(entry.target);
        pendingLoads.delete(entry.target);
        if (typeof start === 'function') start();
      }
    },
    // Start fetching a little before the thumbnail scrolls into view
    // so the fade-in is ready when it arrives, like Coil's prefetch.
    { rootMargin: '200px 0px', threshold: 0.01 },
  );
  return sharedObserver;
}

/**
 * Run `start` when `img` nears the viewport; run it immediately when
 * IntersectionObserver is unavailable (very old webview) so images
 * are never stranded on their placeholder.
 */
function whenVisible(img, start) {
  const io = observer();
  if (!io) {
    start();
    return;
  }
  pendingLoads.set(img, start);
  io.observe(img);
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/**
 * Create a remote thumbnail <img> — the Coil/`RemoteThumbnail`
 * replacement.
 *
 * The element is returned ready to append: it shows the generated
 * placeholder immediately, loads `src` lazily as it approaches the
 * viewport, fades the real image in on load, and falls back to the
 * placeholder (marked with the `is-fallback` class and
 * `data-remote-image="fallback"`) if the URL is blank or errors.
 *
 * @param {object} args
 * @param {string} [args.src] remote thumbnail URL (may be blank/null)
 * @param {string} [args.alt] alt text; also seeds the fallback
 *        placeholder's initials and gradient
 * @param {string} [args.className] extra class name(s) appended after
 *        the module's own `remote-image` class
 * @returns {HTMLImageElement}
 */
export function remoteImage({ src, alt, className } = {}) {
  ensureStyles();

  const label = typeof alt === 'string' ? alt : '';
  const url = typeof src === 'string' ? src.trim() : '';
  const placeholder = placeholderDataUri(label);

  const img = document.createElement('img');
  img.alt = label;
  img.loading = 'lazy';
  img.decoding = 'async';
  // Thumbnails are decorative crops in cards (Kotlin ContentScale.Crop
  // over fillMaxSize); sizing itself is the caller's CSS.
  img.className = ['remote-image', 'is-placeholder', className]
    .filter((part) => typeof part === 'string' && part.trim())
    .join(' ');
  // Placeholder background while the real image is in flight: the
  // generated gradient shows through wherever the (not yet loaded)
  // image has no pixels yet.
  img.style.backgroundImage = `url("${placeholder}")`;
  img.style.backgroundSize = 'cover';
  img.style.backgroundPosition = 'center';
  img.dataset.remoteImage = 'placeholder';

  if (!url) {
    // No URL at all (Kotlin rendered only the placeholder box too):
    // show the generated placeholder as the image itself.
    img.src = placeholder;
    img.classList.add('is-fallback');
    img.dataset.remoteImage = 'fallback';
    return img;
  }

  img.dataset.src = url;

  let settled = false;

  const showFallback = () => {
    if (settled) return;
    settled = true;
    img.classList.remove('is-fading');
    img.classList.add('is-fallback');
    img.dataset.remoteImage = 'fallback';
    // Guard against an error loop if the placeholder itself were to
    // fail: it is a data-URI, so this assignment cannot re-enter via
    // the network, and `settled` blocks any second swap.
    if (img.src !== placeholder) img.src = placeholder;
    img.style.opacity = '1';
  };

  const startLoad = () => {
    // Fade the real image in over the placeholder background.
    img.classList.add('is-fading');
    img.style.opacity = '0';

    img.addEventListener(
      'load',
      () => {
        if (settled) return;
        // The placeholder data-URI also fires `load` if it was ever
        // assigned; only the real URL counts as loaded.
        if (img.src === placeholder) return;
        settled = true;
        img.classList.remove('is-placeholder', 'is-fading');
        img.classList.add('is-loaded');
        img.dataset.remoteImage = 'loaded';
        img.style.opacity = '1';
        img.style.backgroundImage = '';
      },
      { once: true },
    );
    img.addEventListener('error', showFallback, { once: true });

    img.src = url;
    // Already-complete (browser cache hit before listeners settled the
    // fade): treat a complete, non-broken image as loaded.
    if (img.complete && img.naturalWidth > 0) {
      settled = true;
      img.classList.remove('is-placeholder', 'is-fading');
      img.classList.add('is-loaded');
      img.dataset.remoteImage = 'loaded';
      img.style.opacity = '1';
      img.style.backgroundImage = '';
    } else if (img.complete && img.naturalWidth === 0 && img.src !== '') {
      showFallback();
    }
  };

  whenVisible(img, startLoad);
  return img;
}

/** URLs already warmed by {@link preloadThumbnails} (per page load). */
const preloadedUrls = new Set();

/**
 * Extract a thumbnail URL from one preload item. Accepts a plain URL
 * string or any of the shapes the UI passes around: a MediaItem /
 * LibraryEntry (`thumbnail`), the Kotlin-shaped item (`thumbnailUrl`),
 * or an element-like `{ src }`.
 *
 * @param {string|object} item
 * @returns {string} the URL, or '' when the item carries none
 */
function thumbnailUrlOf(item) {
  if (typeof item === 'string') return item.trim();
  if (!item || typeof item !== 'object') return '';
  const url = item.thumbnail ?? item.thumbnailUrl ?? item.src ?? '';
  return typeof url === 'string' ? url.trim() : '';
}

/**
 * Warm the browser cache for a batch of thumbnails so they render
 * instantly when their cards scroll into view — the equivalent of
 * Coil prefetching a feed's images ahead of display.
 *
 * Duplicates, blanks and URLs already warmed in this page load are
 * skipped. Warming uses detached `Image` objects (no DOM churn) and
 * is scheduled idle when possible so it never competes with the
 * images actually on screen. Individual failures are silent: the
 * card's own {@link remoteImage} error fallback covers them later.
 *
 * @param {Array<string|object>} items URLs or media/library items
 * @returns {number} how many new URLs were queued for warming
 */
export function preloadThumbnails(items) {
  if (!Array.isArray(items) || items.length === 0) return 0;

  const fresh = [];
  for (const item of items) {
    const url = thumbnailUrlOf(item);
    if (!url || url.startsWith('data:')) continue;
    if (preloadedUrls.has(url)) continue;
    preloadedUrls.add(url);
    fresh.push(url);
  }

  const warm = () => {
    for (const url of fresh) {
      const probe = new Image();
      probe.decoding = 'async';
      // Detached probes exist only to fill the HTTP cache; failures
      // must not surface as unhandled errors.
      probe.onerror = () => {};
      probe.src = url;
    }
  };

  if (fresh.length > 0) {
    if (typeof requestIdleCallback === 'function') {
      requestIdleCallback(warm, { timeout: 2000 });
    } else if (typeof setTimeout === 'function') {
      setTimeout(warm, 0);
    } else {
      warm();
    }
  }
  return fresh.length;
}

export default remoteImage;
