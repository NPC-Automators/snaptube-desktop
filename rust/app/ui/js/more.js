// more.js — More sub-tab: the platform hub.
//
// Vanilla ES module, no framework, no CDN. Port of the Kotlin
// `MoreSitesSubTabContent` + `SiteActionDialog` in
// `ui/download/DownloadTabScreen.kt`, driven by `data/SiteCatalog.kt`:
//
//   - A filterable grid (All | Video | Social | Music | Short Video |
//     Live) with one guide card per platform in the contract's
//     `Platform` enum (rust/CONTRACT.md, `site.rs` / `sites.rs`).
//   - A top "paste any link" bar: live ad/tracker warning while typing
//     (the Kotlin shield, `SiteCatalog.isAdBlockedUrl`) and an
//     Extract & Download action that refuses blocked URLs.
//   - A per-platform panel (the Kotlin SiteActionDialog): guidance
//     text, a paste field for a link from that platform, a Download
//     button, and a bookmark toggle.
//   - Bookmarks are the backend's, via js/api.js only:
//     `listBookmarks` on load, `addBookmark` / `removeBookmark` on
//     toggle. Bookmarked URLs that are not a platform home page show
//     up as extra "Saved" cards, exactly like the Kotlin custom sites
//     derived from `bookmarks`.
//   - Downloads go through `api.enqueueDownload(url, preset)`; the
//     preset defaults to `best` for video platforms and `classicMp3`
//     for the audio-focused ones (SoundCloud / Mixcloud / Bandcamp),
//     and can be changed in the per-platform panel.
//
// All backend access goes through js/api.js wrappers (contract rule);
// this module never touches `window.__TAURI__` directly.

import { api } from './api.js';

// ---------------------------------------------------------------------------
// Platform catalog (contract platforms; Kotlin SiteCatalog data)
// ---------------------------------------------------------------------------

/**
 * One entry per `Platform` variant from the contract, in catalog
 * order. `id` is the serde lowercase platform name, `name` the
 * display name, `baseUrl` / `audioFocused` mirror `sites.rs`,
 * `category` / `accent` / `description` mirror the Kotlin
 * `SiteEntry`s. Snapchat and Tumblr have no Kotlin catalog entry, so
 * their category/description follow the neighbouring social entries;
 * `generic` is the fallback hub for any other site and has no home
 * page of its own.
 */
export const PLATFORMS = [
  { id: 'youtube', name: 'YouTube', baseUrl: 'https://www.youtube.com/', domain: 'youtube.com', hosts: ['youtube.com', 'youtu.be'], category: 'Video', accent: '#ff0000', description: 'HD/4K videos, Shorts, playlists & MP3 music', audioFocused: false },
  { id: 'instagram', name: 'Instagram', baseUrl: 'https://www.instagram.com/', domain: 'instagram.com', hosts: ['instagram.com'], category: 'Social', accent: '#e1306c', description: 'Reels, videos, stories & audio tracks', audioFocused: false },
  { id: 'facebook', name: 'Facebook', baseUrl: 'https://www.facebook.com/watch/', domain: 'facebook.com', hosts: ['facebook.com', 'fb.watch', 'fb.com'], category: 'Social', accent: '#1877f2', description: 'Reels, Watch feeds & public video posts', audioFocused: false },
  { id: 'twitter', name: 'Twitter/X', baseUrl: 'https://x.com/', domain: 'x.com', hosts: ['x.com', 'twitter.com'], category: 'Social', accent: '#e5e5e5', description: 'Videos, clips & Spaces recordings', audioFocused: false },
  { id: 'tiktok', name: 'TikTok', baseUrl: 'https://www.tiktok.com/', domain: 'tiktok.com', hosts: ['tiktok.com'], category: 'Short Video', accent: '#25f4ee', description: 'Short videos & trending sounds', audioFocused: false },
  { id: 'vimeo', name: 'Vimeo', baseUrl: 'https://vimeo.com/', domain: 'vimeo.com', hosts: ['vimeo.com'], category: 'Video', accent: '#1ab7ea', description: 'Creative films & high-bitrate streams', audioFocused: false },
  { id: 'dailymotion', name: 'Dailymotion', baseUrl: 'https://www.dailymotion.com/', domain: 'dailymotion.com', hosts: ['dailymotion.com', 'dai.ly'], category: 'Video', accent: '#00aaff', description: 'News, sports & entertainment clips', audioFocused: false },
  { id: 'soundcloud', name: 'SoundCloud', baseUrl: 'https://soundcloud.com/discover', domain: 'soundcloud.com', hosts: ['soundcloud.com'], category: 'Music', accent: '#ff5500', description: 'Independent music tracks & DJ sets', audioFocused: true },
  { id: 'twitch', name: 'Twitch', baseUrl: 'https://www.twitch.tv/', domain: 'twitch.tv', hosts: ['twitch.tv'], category: 'Live', accent: '#9146ff', description: 'VOD highlights & stream clips', audioFocused: false },
  { id: 'reddit', name: 'Reddit', baseUrl: 'https://www.reddit.com/', domain: 'reddit.com', hosts: ['reddit.com', 'redd.it'], category: 'Social', accent: '#ff4500', description: 'Hosted video posts & audio-muxed clips', audioFocused: false },
  { id: 'bilibili', name: 'Bilibili', baseUrl: 'https://www.bilibili.com/', domain: 'bilibili.com', hosts: ['bilibili.com', 'b23.tv'], category: 'Video', accent: '#00a1d6', description: 'Anime, gaming & creator uploads', audioFocused: false },
  { id: 'pinterest', name: 'Pinterest', baseUrl: 'https://www.pinterest.com/', domain: 'pinterest.com', hosts: ['pinterest.com', 'pin.it'], category: 'Social', accent: '#e60023', description: 'Video pins & idea clips', audioFocused: false },
  { id: 'okru', name: 'OK.ru', baseUrl: 'https://ok.ru/video', domain: 'ok.ru', hosts: ['ok.ru'], category: 'Video', accent: '#ee8208', description: 'Movies, series & music videos', audioFocused: false },
  { id: 'snapchat', name: 'Snapchat', baseUrl: 'https://www.snapchat.com/', domain: 'snapchat.com', hosts: ['snapchat.com'], category: 'Social', accent: '#fffc00', description: 'Spotlight videos & public stories', audioFocused: false },
  { id: 'linkedin', name: 'LinkedIn Video', baseUrl: 'https://www.linkedin.com/', domain: 'linkedin.com', hosts: ['linkedin.com'], category: 'Social', accent: '#0a66c2', description: 'Public talks, demos & feed videos', audioFocused: false },
  { id: 'tumblr', name: 'Tumblr', baseUrl: 'https://www.tumblr.com/', domain: 'tumblr.com', hosts: ['tumblr.com'], category: 'Social', accent: '#36465d', description: 'Video posts & GIF sets', audioFocused: false },
  { id: 'mixcloud', name: 'Mixcloud', baseUrl: 'https://www.mixcloud.com/', domain: 'mixcloud.com', hosts: ['mixcloud.com'], category: 'Music', accent: '#5000ff', description: 'Radio shows & long-form mixes', audioFocused: true },
  { id: 'bandcamp', name: 'Bandcamp', baseUrl: 'https://bandcamp.com/', domain: 'bandcamp.com', hosts: ['bandcamp.com'], category: 'Music', accent: '#1da0c3', description: 'Albums & lossless/MP3 tracks', audioFocused: true },
  { id: 'rumble', name: 'Rumble', baseUrl: 'https://rumble.com/', domain: 'rumble.com', hosts: ['rumble.com'], category: 'Video', accent: '#85c742', description: 'Independent video channels & livestreams', audioFocused: false },
  { id: 'snackvideo', name: 'SnackVideo', baseUrl: 'https://www.snackvideo.com/', domain: 'snackvideo.com', hosts: ['snackvideo.com'], category: 'Short Video', accent: '#ffb700', description: 'Short viral clips & trending reels', audioFocused: false },
  { id: 'audiomack', name: 'Audiomack', baseUrl: 'https://audiomack.com/', domain: 'audiomack.com', hosts: ['audiomack.com'], category: 'Music', accent: '#ffa200', description: 'Hip-hop, Afrobeats & mixtapes', audioFocused: true },
  { id: 'kick', name: 'Kick', baseUrl: 'https://kick.com/', domain: 'kick.com', hosts: ['kick.com'], category: 'Live', accent: '#53fc18', description: 'Livestream replays & creator clips', audioFocused: false },
  { id: 'generic', name: 'Generic', baseUrl: '', domain: '', hosts: [], category: 'Video', accent: '#ff5722', description: 'Any other site yt-dlp supports — paste a link above', audioFocused: false },
];

/** Category filter chips, in the Kotlin hub's order. */
export const CATEGORIES = ['All', 'Video', 'Social', 'Music', 'Short Video', 'Live'];

/** Preset choices offered next to each Download button (PresetKind). */
const PRESETS = [
  { id: 'best', label: 'Best quality' },
  { id: 'high720', label: '720p' },
  { id: 'fast360', label: '360p (fast)' },
  { id: 'classicMp3', label: 'MP3' },
  { id: 'fastAudio', label: 'Audio (fast)' },
];

/**
 * Ad / tracker hosts blocked by the Snaptube shield.
 * Exact port of `adTrackerDomains` in `SiteCatalog.kt` (mirrored by
 * `is_ad_or_tracker_url` in core `detect.rs`).
 */
export const AD_TRACKER_HOSTS = [
  '101com.com',
  '101order.com',
  '2mdn.net',
  '2o7.net',
  '360yield.com',
  'adnxs.com',
  'adservice.google.com',
  'ads.yahoo.com',
  'applovin.com',
  'criteo.com',
  'doubleclick.net',
  'googleadservices.com',
  'googlesyndication.com',
  'inmobi.com',
  'mbridge.com',
  'moatads.com',
  'outbrain.com',
  'pangleglobal.com',
  'pubnative.net',
  'scorecardresearch.com',
  'taboola.com',
  'vungle.com',
];

// ---------------------------------------------------------------------------
// Pure URL helpers (mirror core detect.rs)
// ---------------------------------------------------------------------------

/** Lower-cased host of `url`, or null when none can be parsed. */
function hostOf(url) {
  const trimmed = String(url ?? '').trim();
  if (!trimmed || /\s/.test(trimmed)) return null;
  const candidate = trimmed.includes('://') ? trimmed : `https://${trimmed}`;
  try {
    return new URL(candidate).hostname.toLowerCase() || null;
  } catch {
    return null;
  }
}

/** True when `host` equals `hint` or is a subdomain of it. */
function hostMatches(host, hint) {
  return host === hint || host.endsWith(`.${hint}`);
}

/**
 * True when `url`'s host is, or is a subdomain of, a blocklisted
 * ad/tracker host. Port of `SiteCatalog.isAdBlockedUrl`.
 *
 * @param {string} url
 * @returns {boolean}
 */
export function isAdOrTrackerUrl(url) {
  const host = hostOf(url);
  if (!host) return false;
  return AD_TRACKER_HOSTS.some((tracker) => hostMatches(host, tracker));
}

/**
 * The catalog entry whose hosts claim `url`, or the `generic` entry.
 * Port of `SiteCatalog.detectPlatform` (suffix-aware, like detect.rs).
 *
 * @param {string} url
 * @returns {object} one of {@link PLATFORMS}
 */
export function platformForUrl(url) {
  const host = hostOf(url);
  if (host) {
    for (const platform of PLATFORMS) {
      if (platform.hosts.some((hint) => hostMatches(host, hint))) return platform;
    }
  }
  return PLATFORMS[PLATFORMS.length - 1];
}

/**
 * Normalise a pasted URL the way the Kotlin hub does before handing
 * it to the downloader: trim and add `https://` when schemeless.
 *
 * @param {string} raw
 * @returns {string}
 */
export function normalizeUrl(raw) {
  const trimmed = String(raw ?? '').trim();
  if (!trimmed) return '';
  return trimmed.includes('://') ? trimmed : `https://${trimmed}`;
}

/** Default preset for a platform: MP3 for audio-focused sites. */
function defaultPreset(platform) {
  return platform && platform.audioFocused ? 'classicMp3' : 'best';
}

// ---------------------------------------------------------------------------
// Small DOM helpers (textContent only for user/backend data — no injection)
// ---------------------------------------------------------------------------

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text != null) node.textContent = text;
  return node;
}

function button(className, text, onClick) {
  const node = el('button', className, text);
  node.type = 'button';
  if (onClick) node.addEventListener('click', onClick);
  return node;
}

/** Read the clipboard into `input`; silently no-ops when denied. */
async function pasteInto(input) {
  try {
    const text = await navigator.clipboard.readText();
    if (text) {
      input.value = text;
      input.dispatchEvent(new Event('input', { bubbles: true }));
      input.focus();
    }
  } catch {
    input.focus();
  }
}

// ---------------------------------------------------------------------------
// The panel
// ---------------------------------------------------------------------------

/**
 * Render the More panel into `container` (defaults to
 * `#more-container` from index.html) and load its bookmarks.
 *
 * @param {HTMLElement} [container]
 * @returns {{ refresh: () => Promise<void> }} handle to reload bookmarks
 */
export function initMore(container) {
  const root = container ?? document.getElementById('more-container');
  if (!root) throw new Error('more.js: #more-container not found');
  root.replaceChildren();
  root.classList.add('more-panel');

  const state = {
    category: 'All',
    activePlatform: null, // PLATFORMS entry whose detail panel is open
    bookmarks: new Map(), // url -> Bookmark from the backend
    bookmarksLoaded: false,
    busyUrls: new Set(), // urls with a download/bookmark call in flight
  };

  // --- Status line ---------------------------------------------------------
  const status = el('p', 'more-status');
  status.setAttribute('role', 'status');
  status.setAttribute('aria-live', 'polite');
  status.hidden = true;

  function setStatus(message, isError = false) {
    status.textContent = message ?? '';
    status.hidden = !message;
    status.classList.toggle('is-error', Boolean(isError && message));
  }

  // --- Top paste bar (Kotlin: directUrl field + Extract & Download) --------
  const directSection = el('section', 'more-direct');
  const directLabel = el('label', 'more-direct-label', 'Download from any site');
  const directRow = el('div', 'more-direct-row');
  const directInput = el('input', 'more-url-input');
  directInput.type = 'url';
  directInput.placeholder = 'Paste any webpage or video link (Instagram, Facebook, X, TikTok, Vimeo)…';
  directInput.setAttribute('aria-label', 'Paste any webpage or video link');
  directLabel.htmlFor = 'more-direct-input';
  directInput.id = 'more-direct-input';

  const directPaste = button('more-paste-btn', 'Paste', () => pasteInto(directInput));
  const directBookmark = button('more-bookmark-btn', '☆ Save', () =>
    toggleBookmark(normalizeUrl(directInput.value)),
  );
  const directDownload = button('more-download-btn', 'Extract & Download', () =>
    downloadFrom(directInput, platformForUrl(directInput.value), directPreset.value),
  );
  const directPreset = document.createElement('select');
  directPreset.className = 'more-preset-select';
  directPreset.setAttribute('aria-label', 'Download preset');
  for (const preset of PRESETS) {
    const option = el('option', null, preset.label);
    option.value = preset.id;
    directPreset.append(option);
  }
  directPreset.value = 'best';

  const directWarning = el('p', 'more-ad-warning', 'Blocked ad/tracker URL by Snaptube ad filter');
  directWarning.setAttribute('role', 'alert');
  directWarning.hidden = true;

  function refreshDirectBar() {
    const url = normalizeUrl(directInput.value);
    const blocked = url !== '' && isAdOrTrackerUrl(url);
    // Live shield warning, exactly as the Kotlin field's onValueChange.
    directWarning.hidden = !blocked;
    directWarning.textContent = blocked
      ? 'Blocked ad/tracker URL by Snaptube ad filter'
      : '';
    const empty = url === '';
    directDownload.disabled = empty || blocked || state.busyUrls.has(url);
    directBookmark.disabled = empty || blocked || state.busyUrls.has(url);
    directBookmark.textContent = state.bookmarks.has(url) ? '★ Saved' : '☆ Save';
    directBookmark.setAttribute('aria-pressed', String(state.bookmarks.has(url)));
    if (!empty && !blocked) {
      directPreset.value = defaultPreset(platformForUrl(url)) === 'classicMp3'
        ? 'classicMp3'
        : directPreset.value;
    }
  }
  directInput.addEventListener('input', refreshDirectBar);
  directInput.addEventListener('keydown', (event) => {
    if (event.key === 'Enter' && !directDownload.disabled) directDownload.click();
  });
  directRow.append(directPaste, directInput, directPreset, directBookmark, directDownload);
  directSection.append(directLabel, directRow, directWarning);

  // --- Category chips --------------------------------------------------------
  const chipRow = el('div', 'more-category-row');
  chipRow.setAttribute('role', 'group');
  chipRow.setAttribute('aria-label', 'Filter platforms by category');
  const chipByCategory = new Map();
  for (const category of CATEGORIES) {
    const chip = button('more-chip', category, () => {
      state.category = category;
      renderGrid();
      refreshChips();
    });
    chipByCategory.set(category, chip);
    chipRow.append(chip);
  }
  function refreshChips() {
    for (const [category, chip] of chipByCategory) {
      const selected = category === state.category;
      chip.classList.toggle('is-active', selected);
      chip.setAttribute('aria-pressed', String(selected));
    }
  }

  // --- Hub grid + detail panel ------------------------------------------------
  const grid = el('div', 'more-grid');
  const detail = el('section', 'more-detail');
  detail.hidden = true;

  /** Bookmarks that are not a platform home page become Saved cards. */
  function savedCards() {
    const homeUrls = new Set(PLATFORMS.map((p) => p.baseUrl).filter(Boolean));
    const cards = [];
    for (const bookmark of state.bookmarks.values()) {
      if (!bookmark.url || homeUrls.has(bookmark.url)) continue;
      cards.push({
        id: 'saved',
        name: bookmark.title || platformForUrl(bookmark.url).name,
        baseUrl: bookmark.url,
        domain: hostOf(bookmark.url) ?? 'Custom',
        hosts: [],
        category: 'Saved',
        accent: '#ffcd22',
        description: bookmark.url,
        audioFocused: false,
        saved: true,
      });
    }
    return cards;
  }

  function visiblePlatforms() {
    const base = state.category === 'All'
      ? PLATFORMS
      : PLATFORMS.filter((p) => p.category === state.category);
    // Kotlin: saved/bookmark sites are appended on the "All" view only.
    return state.category === 'All' ? [...base, ...savedCards()] : base;
  }

  function renderGrid() {
    grid.replaceChildren();
    const platforms = visiblePlatforms();
    if (platforms.length === 0) {
      grid.append(el('p', 'more-empty', 'No platforms in this category yet.'));
      return;
    }
    for (const platform of platforms) {
      grid.append(platformCard(platform));
    }
  }

  function platformCard(platform) {
    const card = el('article', 'more-card');
    card.style.setProperty('--platform-accent', platform.accent);
    if (state.activePlatform?.baseUrl === platform.baseUrl && platform.baseUrl) {
      card.classList.add('is-active');
    }

    const header = el('div', 'more-card-header');
    const dot = el('span', 'more-card-dot');
    dot.setAttribute('aria-hidden', 'true');
    dot.style.background = platform.accent;
    header.append(
      dot,
      el('h3', 'more-card-title', platform.name),
      el('span', 'more-card-category', platform.saved ? 'Saved' : platform.category),
    );

    const toggle = button(
      'more-card-bookmark',
      state.bookmarks.has(platform.baseUrl) ? '★' : '☆',
      (event) => {
        event.stopPropagation();
        toggleBookmark(platform.baseUrl);
      },
    );
    toggle.title = state.bookmarks.has(platform.baseUrl)
      ? `Remove ${platform.name} bookmark`
      : `Bookmark ${platform.name}`;
    toggle.setAttribute(
      'aria-label',
      state.bookmarks.has(platform.baseUrl)
        ? `Remove ${platform.name} bookmark`
        : `Bookmark ${platform.name}`,
    );
    toggle.setAttribute('aria-pressed', String(state.bookmarks.has(platform.baseUrl)));
    toggle.disabled = !platform.baseUrl || state.busyUrls.has(platform.baseUrl);
    header.append(toggle);

    card.append(header, el('p', 'more-card-description', platform.description));
    if (platform.domain) card.append(el('p', 'more-card-domain', platform.domain));

    const open = button('more-card-open', platform.saved ? 'Download…' : `Open ${platform.name}`, () =>
      openDetail(platform),
    );
    open.disabled = !platform.baseUrl && !platform.saved;
    card.append(open);
    return card;
  }

  // --- Per-platform detail (Kotlin SiteActionDialog) --------------------------
  function openDetail(platform) {
    state.activePlatform = platform;
    detail.replaceChildren();
    detail.hidden = false;

    const title = el('h3', 'more-detail-title', `${platform.name} Downloader`);
    const close = button('more-detail-close', 'Close', () => {
      state.activePlatform = null;
      detail.hidden = true;
      renderGrid();
    });
    const header = el('div', 'more-detail-header');
    header.append(title, close);

    const guide = el(
      'p',
      'more-detail-guide',
      platform.baseUrl
        ? `1. Open ${platform.name} and copy any video/reel link.\n` +
          '2. Paste it below to download it directly.'
        : 'Paste a link from any site below to download it directly.',
    );

    const row = el('div', 'more-detail-row');
    const input = el('input', 'more-url-input');
    input.type = 'url';
    input.placeholder = `Paste ${platform.name} link here…`;
    input.setAttribute('aria-label', `Paste ${platform.name} link`);
    if (platform.saved) input.value = platform.baseUrl;

    const warning = el('p', 'more-ad-warning', '');
    warning.setAttribute('role', 'alert');
    warning.hidden = true;

    const preset = document.createElement('select');
    preset.className = 'more-preset-select';
    preset.setAttribute('aria-label', 'Download preset');
    for (const option of PRESETS) {
      const node = el('option', null, option.label);
      node.value = option.id;
      preset.append(node);
    }
    preset.value = defaultPreset(platform);

    const bookmarkBtn = button('more-bookmark-btn', '', () =>
      toggleBookmark(normalizeUrl(input.value) || platform.baseUrl),
    );
    const downloadBtn = button('more-download-btn', 'Download', () =>
      downloadFrom(input, platform, preset.value),
    );
    const pasteBtn = button('more-paste-btn', 'Paste', () => pasteInto(input));

    function refreshDetail() {
      const url = normalizeUrl(input.value);
      const blocked = url !== '' && isAdOrTrackerUrl(url);
      warning.hidden = !blocked;
      warning.textContent = blocked ? 'Blocked tracker domain.' : '';
      const target = url || platform.baseUrl;
      downloadBtn.disabled = url === '' || blocked || state.busyUrls.has(url);
      bookmarkBtn.disabled = !target || (url !== '' && blocked) || state.busyUrls.has(target);
      bookmarkBtn.textContent = state.bookmarks.has(target) ? '★ Saved' : '☆ Save';
      bookmarkBtn.setAttribute('aria-pressed', String(state.bookmarks.has(target)));
    }
    input.addEventListener('input', refreshDetail);
    input.addEventListener('keydown', (event) => {
      if (event.key === 'Enter' && !downloadBtn.disabled) downloadBtn.click();
    });

    row.append(pasteBtn, input, preset, bookmarkBtn, downloadBtn);
    detail.append(header, el('p', 'more-detail-description', platform.description), guide, row, warning);
    refreshDetail();
    renderGrid();
    input.focus();
  }

  // --- Actions -----------------------------------------------------------------

  /**
   * Shared download path for the top bar and the per-platform panel:
   * refuse ad/tracker URLs with the Kotlin shield messages, otherwise
   * enqueue via api.js. Mirrors the Kotlin Extract & Download click.
   */
  async function downloadFrom(input, platform, preset) {
    const url = normalizeUrl(input.value);
    if (!url) return;
    if (isAdOrTrackerUrl(url)) {
      setStatus('Blocked tracker domain. Snaptube shield stopped this download.', true);
      input.focus();
      return;
    }
    if (state.busyUrls.has(url)) return;
    state.busyUrls.add(url);
    refreshDirectBar();
    renderGrid();
    try {
      await api.enqueueDownload(url, preset || defaultPreset(platform));
      setStatus(`Queued ${platform?.name ?? 'download'}: ${url}`);
    } catch (error) {
      setStatus(`Download failed: ${String(error)}`, true);
    } finally {
      state.busyUrls.delete(url);
      refreshDirectBar();
      renderGrid();
      if (state.activePlatform) openDetailKeepInput(state.activePlatform, input);
    }
  }

  /** Re-render the open detail panel without losing its pasted URL. */
  function openDetailKeepInput(platform, oldInput) {
    const value = oldInput?.value ?? '';
    openDetail(platform);
    const input = detail.querySelector('.more-url-input');
    if (input) {
      input.value = value;
      input.dispatchEvent(new Event('input', { bubbles: true }));
    }
  }

  /** Add the URL's bookmark when absent, remove it when present. */
  async function toggleBookmark(url) {
    if (!url) return;
    if (isAdOrTrackerUrl(url)) {
      setStatus('Blocked ad/tracker URL by Snaptube ad filter', true);
      return;
    }
    if (state.busyUrls.has(url)) return;
    const wasBookmarked = state.bookmarks.has(url);
    state.busyUrls.add(url);
    try {
      if (wasBookmarked) {
        await api.removeBookmark(url);
        state.bookmarks.delete(url);
        setStatus(`Bookmark removed: ${url}`);
      } else {
        const created = await api.addBookmark(url);
        state.bookmarks.set(url, created ?? { url, title: platformForUrl(url).name, platform: platformForUrl(url).id, addedAt: Date.now() });
        setStatus(`Bookmarked: ${url}`);
      }
    } catch (error) {
      setStatus(`Bookmark failed: ${String(error)}`, true);
    } finally {
      state.busyUrls.delete(url);
      refreshDirectBar();
      renderGrid();
      if (state.activePlatform) {
        const input = detail.querySelector('.more-url-input');
        openDetailKeepInput(state.activePlatform, input);
      }
    }
  }

  /** Reload bookmarks from the backend and repaint. */
  async function refresh() {
    try {
      const bookmarks = await api.listBookmarks();
      state.bookmarks = new Map(
        (Array.isArray(bookmarks) ? bookmarks : [])
          .filter((bookmark) => bookmark && bookmark.url)
          .map((bookmark) => [bookmark.url, bookmark]),
      );
      state.bookmarksLoaded = true;
    } catch (error) {
      state.bookmarksLoaded = false;
      setStatus(`Could not load bookmarks: ${String(error)}`, true);
    }
    refreshDirectBar();
    renderGrid();
  }

  // --- Assemble ------------------------------------------------------------------
  const heading = el('h2', 'more-heading', 'More sites');
  const subheading = el(
    'p',
    'more-subheading',
    'Pick a platform, paste a link, and download — ad & tracker URLs are blocked by the Snaptube shield.',
  );
  root.append(heading, subheading, directSection, chipRow, grid, detail, status);
  refreshChips();
  refreshDirectBar();
  renderGrid();
  void refresh();

  return { refresh };
}

/** Alias matching the naming used by the other frontend modules. */
export const renderMore = initMore;

export default initMore;
