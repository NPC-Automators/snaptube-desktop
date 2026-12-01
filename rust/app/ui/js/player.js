// player.js — HTML5 media player + floating mini-player bar.
//
// Vanilla ES module, no framework, no CDN. Port of the Kotlin player:
//   * ui/player/MediaPlayerView.kt — FullPlayerOverlay (header, stage,
//     transport strip, speed menu, subtitles, sleep timer, queue),
//     LyricsSyncBox (clickable, time-synced subtitle cues) and
//     MiniPlayerBar (thumbnail, title, position, play/pause, next,
//     expand, close);
//   * model/MediaModels.kt — PlayerSession { title, author, mediaUrl,
//     sourcePageUrl, thumbnailUrl, description, viewCount, durationSec,
//     isAudioOnly, isMinimized, isLocalFile, subtitlePath, queue,
//     localQueue } and AppSettings.defaultPlaybackSpeed / loopPlayback.
//
// Contract notes (rust/CONTRACT.md):
//   * The backend is reached ONLY through js/api.js wrappers — here
//     that is `play_file(path)` (api.playFile), which returns the asset
//     URL string the HTML5 media element is pointed at, and
//     `mark_played(id)` (api.markPlayed) for library entries. No direct
//     window.__TAURI__ access anywhere in this file.
//   * index.html provides the mount points:
//       <div id="player-root">     inside the Play tab (full player)
//       <div id="player-bar-root"> floating mini-player bar
//     js/main.js mounts this module with mount names
//     mountPlayer / mount / init and root = the Play tab panel.
//
// Playback model:
//   * One <video> element plays both video and audio files (exactly
//     like the single Kotlin VideoPlayerState). In audio-only mode the
//     element is hidden and the vinyl-disc UI takes the stage; the
//     audio keeps playing.
//   * Local files are never loaded by path: the path goes through
//     api.playFile() and only the returned asset URL becomes `src`.
//   * Speeds are the Kotlin menu values 0.5 / 0.75 / 1 / 1.25 / 1.5 / 2
//     (contract range 0.5–2.0), applied as media.playbackRate and
//     re-applied after every load (Kotlin re-applies the default speed
//     once the player has media).
//   * Subtitles: a session may carry a local `subtitlePath`, a direct
//     `subtitleUrl`, or `subtitles` tracks ({ lang, name, ext, url } —
//     the contract SubtitleTrack shape, `path` also accepted). Local
//     paths are resolved through api.playFile() too. A native <track>
//     is attached for VTT sources, and the cue text is additionally
//     parsed (VTT or SRT, port of FormatUtils.parseSubtitleCues) to
//     drive the caption overlay and the audio-mode lyrics pane, since
//     browsers cannot render SRT through <track> at all.
//
// Sessions accepted by playSession()/the DOM events below — fields are
// read tolerantly so a LibraryEntry ({ id, title, path, kind,
// durationSecs, thumbnail }), a DownloadJob ({ outputPath, … }) or a
// Kotlin-shaped PlayerSession all work:
//   { path | filePath | outputPath,        // local file (via play_file)
//     url | mediaUrl | src | assetUrl,     // direct/remote media URL
//     title, author | uploader | channelName,
//     thumbnail | thumbnailUrl, durationSec | durationSecs,
//     kind ("audio"|"video") | isAudioOnly | audioOnly,
//     isLocalFile, subtitlePath, subtitleUrl, subtitles: [...],
//     queue: [session-like, …], id | libraryId (for mark_played) }
//
// DOM events:
//   listens  "play-media" / "player-play" / "play-local-file"
//            detail = session (or a bare path string) — start playback
//   listens  "player-minimize" / "player-close" — bar/full synchronisation
//   emits    "player-opened"   detail { session }
//            "player-closed"   detail {}
//            "player-minimized" / "player-expanded" detail {}
//            "player-ended"    detail { session }
//   errors are reported through context.showToast when available, else
//   an "app-toast" CustomEvent (the main.js toast funnel).

import { api as importedApi } from "./api.js";

// ---------------------------------------------------------------------------
// Constants (mirror MediaPlayerView.kt)
// ---------------------------------------------------------------------------

/** Playback speeds offered by the Kotlin speed menu, in order. */
export const PLAYBACK_SPEEDS = Object.freeze([0.5, 0.75, 1, 1.25, 1.5, 2]);

/** Smallest / largest selectable speed (contract: 0.5–2.0). */
export const MIN_SPEED = 0.5;
export const MAX_SPEED = 2.0;

/** Sleep-timer choices from the Kotlin menu: [minutes, label]. */
export const SLEEP_TIMER_OPTIONS = Object.freeze([
  Object.freeze([0, "Off"]),
  Object.freeze([15, "15 minutes"]),
  Object.freeze([30, "30 minutes"]),
  Object.freeze([45, "45 minutes"]),
  Object.freeze([60, "60 minutes"]),
]);

const AUDIO_EXTENSIONS = new Set([
  "mp3", "m4a", "aac", "ogg", "oga", "opus", "flac", "wav", "wma",
]);

// ---------------------------------------------------------------------------
// Pure helpers
// ---------------------------------------------------------------------------

/** Clamp a requested speed into the supported 0.5–2.0 range. */
export function clampSpeed(value) {
  const n = Number(value);
  if (!Number.isFinite(n) || n <= 0) return 1;
  return Math.min(MAX_SPEED, Math.max(MIN_SPEED, n));
}

/** Format seconds as H:MM:SS / M:SS (core format_duration semantics). */
export function formatClock(totalSecs) {
  const n = Number(totalSecs);
  if (!Number.isFinite(n) || n <= 0) return "0:00";
  const whole = Math.floor(n);
  const hrs = Math.floor(whole / 3600);
  const mins = Math.floor((whole % 3600) / 60);
  const secs = whole % 60;
  const mm = hrs > 0 ? String(mins).padStart(2, "0") : String(mins);
  const ss = String(secs).padStart(2, "0");
  return hrs > 0 ? `${hrs}:${mm}:${ss}` : `${mm}:${ss}`;
}

function parseTimestampSec(text) {
  // "HH:MM:SS.mmm" | "MM:SS.mmm" | "MM:SS,mmm" (VTT and SRT spellings).
  const parts = String(text).trim().replace(",", ".").split(":");
  if (parts.length < 2 || parts.length > 3) return NaN;
  const nums = parts.map((p) => Number(p));
  if (nums.some((v) => !Number.isFinite(v))) return NaN;
  return nums.length === 3
    ? nums[0] * 3600 + nums[1] * 60 + nums[2]
    : nums[0] * 60 + nums[1];
}

const TIMESPAN_RE =
  /(\d{1,2}:\d{2}(?::\d{2})?[.,]\d{1,3})\s*-->\s*(\d{1,2}:\d{2}(?::\d{2})?[.,]\d{1,3})/;

/**
 * Parse WebVTT or SRT text into cues [{ startSecs, endSecs, text }],
 * a port of FormatUtils.parseSubtitleCues: find a timing line, then
 * collect the following non-blank lines (HTML tags stripped) as text.
 */
export function parseSubtitleCues(rawContent) {
  if (!rawContent || !String(rawContent).trim()) return [];
  const lines = String(rawContent).replace(/\r\n/g, "\n").split("\n");
  const cues = [];
  let i = 0;
  while (i < lines.length) {
    const match = TIMESPAN_RE.exec(lines[i].trim());
    if (!match) {
      i += 1;
      continue;
    }
    const startSecs = parseTimestampSec(match[1]);
    const endSecs = parseTimestampSec(match[2]);
    i += 1;
    const textLines = [];
    while (i < lines.length && lines[i].trim() !== "") {
      const cleaned = lines[i].replace(/<[^>]+>/g, "").trim();
      if (cleaned) textLines.push(cleaned);
      i += 1;
    }
    const text = textLines.join(" ").trim();
    if (text && Number.isFinite(startSecs) && Number.isFinite(endSecs)) {
      cues.push({ startSecs, endSecs, text });
    }
  }
  return cues;
}

/** True when a path/URL/kind string names an audio-only source. */
export function isAudioSource(value, kind) {
  const k = String(kind || "").trim().toLowerCase();
  if (k === "audio" || k === "music") return true;
  if (k === "video") return false;
  const clean = String(value || "").split(/[?#]/)[0];
  const ext = clean.includes(".") ? clean.split(".").pop().toLowerCase() : "";
  return AUDIO_EXTENSIONS.has(ext);
}

function extensionOf(value) {
  const clean = String(value || "").split(/[?#]/)[0];
  return clean.includes(".") ? clean.split(".").pop().toLowerCase() : "";
}

// ---------------------------------------------------------------------------
// Small DOM helpers (textContent only for user/backend strings)
// ---------------------------------------------------------------------------

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text != null) node.textContent = text;
  return node;
}

function button(className, label, title) {
  const btn = el("button", className, label);
  btn.type = "button";
  if (title) {
    btn.title = title;
    btn.setAttribute("aria-label", title);
  }
  return btn;
}

function toast(context, message, type = "error") {
  if (!message) return;
  if (context && typeof context.showToast === "function") {
    context.showToast(message, type);
  } else {
    window.dispatchEvent(
      new CustomEvent("app-toast", { detail: { message: String(message), type } })
    );
  }
}

/** The api.js object, tolerating the shapes main.js may pass in context. */
function resolveApi(context) {
  const candidate = context && context.api;
  if (candidate && typeof candidate.playFile === "function") return candidate;
  if (candidate && candidate.api && typeof candidate.api.playFile === "function") {
    return candidate.api;
  }
  return importedApi;
}

// ---------------------------------------------------------------------------
// Session normalisation
// ---------------------------------------------------------------------------

function normalizeQueueItem(raw) {
  if (!raw || typeof raw !== "object") return null;
  const path = raw.path || raw.filePath || raw.outputPath || "";
  const url = raw.url || raw.mediaUrl || raw.src || raw.assetUrl || "";
  if (!path && !url) return null;
  return { ...raw, path, url };
}

function normalizeSession(raw) {
  if (typeof raw === "string") raw = { path: raw };
  if (!raw || typeof raw !== "object") return null;
  const path = raw.path || raw.filePath || raw.outputPath || "";
  const url = raw.url || raw.mediaUrl || raw.src || raw.assetUrl || "";
  if (!path && !url) return null;

  const queueSource = Array.isArray(raw.queue)
    ? raw.queue
    : Array.isArray(raw.localQueue)
      ? raw.localQueue
      : [];
  const queue = queueSource.map(normalizeQueueItem).filter(Boolean);

  const audioOnly =
    raw.isAudioOnly === true ||
    raw.audioOnly === true ||
    isAudioSource(path || url, raw.kind);

  return {
    raw,
    path,
    url,
    title: raw.title || "Untitled",
    author: raw.author || raw.uploader || raw.channelName || "",
    thumbnail: raw.thumbnail || raw.thumbnailUrl || "",
    durationSecs:
      Number(raw.durationSecs ?? raw.durationSec ?? raw.duration_secs) || 0,
    isAudioOnly: audioOnly,
    isLocalFile: raw.isLocalFile === true || Boolean(path),
    subtitlePath: raw.subtitlePath || "",
    subtitleUrl: raw.subtitleUrl || "",
    subtitles: Array.isArray(raw.subtitles) ? raw.subtitles.slice() : [],
    libraryId: raw.libraryId || raw.id || null,
    queue,
    queueIndex: -1,
  };
}

/** Normalise one subtitle source descriptor to { lang, name, ext, url, path }. */
function normalizeSubtitleTrack(track) {
  if (typeof track === "string") track = { url: track };
  if (!track || typeof track !== "object") return null;
  const url = track.url || track.src || "";
  const path = track.path || "";
  if (!url && !path) return null;
  return {
    lang: track.lang || track.language || track.languageCode || "und",
    name: track.name || track.label || track.languageName || "Subtitles",
    ext: (track.ext || extensionOf(url || path) || "vtt").toLowerCase(),
    url,
    path,
  };
}

// ---------------------------------------------------------------------------
// Vinyl disc (audio-only stage; port of VinylAudioThumbnail)
// ---------------------------------------------------------------------------

let vinylStyleInjected = false;

function ensureVinylStyle() {
  if (vinylStyleInjected) return;
  vinylStyleInjected = true;
  // Only the spin keyframes live here: layout/colours belong to
  // css/player.css, but the disc must visibly spin even if that sheet
  // names its classes slightly differently.
  const style = document.createElement("style");
  style.textContent =
    "@keyframes snaptube-vinyl-spin{from{transform:rotate(0deg)}to{transform:rotate(360deg)}}" +
    ".vinyl-disc.is-spinning{animation:snaptube-vinyl-spin 6s linear infinite}";
  document.head.appendChild(style);
}

/**
 * Build the vinyl disc: dark grooved disc with the artwork (or a music
 * note) as its centre label — VinylAudioThumbnail at stage size.
 */
function buildVinylDisc(session) {
  ensureVinylStyle();
  const disc = el("div", "vinyl-disc");
  disc.setAttribute("aria-hidden", "true");
  for (let i = 0; i < 3; i += 1) disc.appendChild(el("span", "vinyl-groove"));
  const label = el("div", "vinyl-label");
  if (session.thumbnail) {
    const img = document.createElement("img");
    img.className = "vinyl-art";
    img.src = session.thumbnail;
    img.alt = "";
    img.loading = "lazy";
    img.addEventListener("error", () => img.remove());
    label.appendChild(img);
  } else {
    label.appendChild(el("span", "vinyl-note", "♪"));
  }
  disc.appendChild(label);
  disc.appendChild(el("span", "vinyl-hole"));
  return disc;
}

// ---------------------------------------------------------------------------
// Player controller
// ---------------------------------------------------------------------------

class Player {
  constructor(root, context) {
    this.context = context || {};
    this.api = resolveApi(this.context);
    this.root = root || document.getElementById("player-root") || document.body;
    this.barRoot =
      document.getElementById("player-bar-root") || this.root;

    this.session = null;
    this.speed = 1;
    this.audioOnly = false;
    this.minimized = false;
    this.loop = false;
    this.subtitlesOn = false;
    this.cues = [];
    this.activeCueIndex = -1;
    this.sleepTimerId = null;
    this.sleepDeadline = 0;
    this.sleepTickId = null;
    this.loadToken = 0; // guards against out-of-order async loads

    this.buildFullPlayer();
    this.buildMiniBar();
    this.bindEvents();
  }

  // -- DOM construction ----------------------------------------------------

  buildFullPlayer() {
    const wrap = el("section", "player full-player");
    wrap.id = "player";
    wrap.hidden = true;
    wrap.tabIndex = 0;
    wrap.setAttribute("aria-label", "Media player");

    // Header (Kotlin: minimize chevron, title/author, close).
    const header = el("div", "player-header");
    this.minimizeBtn = button("player-btn player-minimize", "⌄", "Minimize to mini-bar");
    const heading = el("div", "player-heading");
    this.titleEl = el("div", "player-title", "");
    this.authorEl = el("div", "player-author", "");
    heading.append(this.titleEl, this.authorEl);
    this.sleepBadge = el("span", "player-sleep-badge", "");
    this.sleepBadge.hidden = true;
    this.closeBtn = button("player-btn player-close", "×", "Close player");
    header.append(this.minimizeBtn, heading, this.sleepBadge, this.closeBtn);

    // Stage: video surface OR vinyl audio stage, plus overlays.
    const stage = el("div", "player-stage");
    this.stageEl = stage;
    this.media = document.createElement("video");
    this.media.className = "player-media";
    this.media.playsInline = true;
    this.media.preload = "metadata";
    stage.appendChild(this.media);

    this.vinylStage = el("div", "player-vinyl-stage");
    this.vinylStage.hidden = true;
    this.vinylHolder = el("div", "player-vinyl");
    const vinylText = el("div", "player-vinyl-text");
    vinylText.appendChild(el("div", "player-vinyl-label", "Audio-Only Mode"));
    this.lyricsEl = el("div", "player-lyrics");
    this.lyricsEl.hidden = true;
    this.vinylStage.append(this.vinylHolder, vinylText, this.lyricsEl);
    stage.appendChild(this.vinylStage);

    this.captionEl = el("div", "player-caption");
    this.captionEl.hidden = true;
    stage.appendChild(this.captionEl);

    this.bufferingEl = el("div", "player-buffering", "Buffering stream…");
    this.bufferingEl.hidden = true;
    stage.appendChild(this.bufferingEl);

    this.errorEl = el("div", "player-error");
    this.errorEl.hidden = true;
    this.errorText = el("span", "player-error-text", "");
    this.retryBtn = button("player-btn player-retry", "Retry", "Retry playback");
    this.errorEl.append(this.errorText, this.retryBtn);
    stage.appendChild(this.errorEl);

    // Transport strip (Kotlin order: seek slider, then the button row).
    const transport = el("div", "player-transport");
    this.seekSlider = document.createElement("input");
    this.seekSlider.type = "range";
    this.seekSlider.className = "player-seek";
    this.seekSlider.min = "0";
    this.seekSlider.max = "1000"; // Kotlin sliderPos range 0..1000
    this.seekSlider.step = "1";
    this.seekSlider.value = "0";
    this.seekSlider.setAttribute("aria-label", "Seek");

    const row = el("div", "player-controls");
    this.prevBtn = button("player-btn", "⏮", "Previous");
    this.backBtn = button("player-btn", "↺10", "Back 10 seconds");
    this.playBtn = button("player-btn player-play", "▶", "Play");
    this.fwdBtn = button("player-btn", "10↻", "Forward 10 seconds");
    this.nextBtn = button("player-btn", "⏭", "Next");
    this.timeEl = el("span", "player-time", "0:00 / 0:00");
    this.loopBtn = button("player-btn", "🔁", "Loop");
    this.muteBtn = button("player-btn", "🔊", "Mute");
    this.volumeSlider = document.createElement("input");
    this.volumeSlider.type = "range";
    this.volumeSlider.className = "player-volume";
    this.volumeSlider.min = "0";
    this.volumeSlider.max = "1";
    this.volumeSlider.step = "0.05";
    this.volumeSlider.value = "1";
    this.volumeSlider.setAttribute("aria-label", "Volume");

    this.sleepSelect = document.createElement("select");
    this.sleepSelect.className = "player-sleep";
    this.sleepSelect.setAttribute("aria-label", "Sleep timer");
    for (const [mins, label] of SLEEP_TIMER_OPTIONS) {
      const opt = document.createElement("option");
      opt.value = String(mins);
      opt.textContent = mins === 0 ? "Sleep: Off" : `Sleep: ${label}`;
      this.sleepSelect.appendChild(opt);
    }

    this.speedSelect = document.createElement("select");
    this.speedSelect.className = "player-speed";
    this.speedSelect.setAttribute("aria-label", "Playback speed");
    for (const speed of PLAYBACK_SPEEDS) {
      const opt = document.createElement("option");
      opt.value = String(speed);
      opt.textContent = `${speed}x`;
      if (speed === 1) opt.selected = true;
      this.speedSelect.appendChild(opt);
    }

    this.subtitleSelect = document.createElement("select");
    this.subtitleSelect.className = "player-subtitles-select";
    this.subtitleSelect.setAttribute("aria-label", "Subtitle track");
    this.subtitleSelect.hidden = true;

    this.ccBtn = button("player-btn", "CC", "Toggle captions");
    this.ccBtn.hidden = true;
    this.audioOnlyBtn = button("player-btn", "🎧", "Toggle audio-only mode");
    this.fullscreenBtn = button("player-btn", "⛶", "Fullscreen");

    row.append(
      this.prevBtn, this.backBtn, this.playBtn, this.fwdBtn, this.nextBtn,
      this.timeEl,
      this.loopBtn, this.muteBtn, this.volumeSlider,
      this.sleepSelect, this.speedSelect,
      this.subtitleSelect, this.ccBtn, this.audioOnlyBtn, this.fullscreenBtn
    );
    transport.append(this.seekSlider, row);

    wrap.append(header, stage, transport);
    this.root.appendChild(wrap);
    this.wrap = wrap;
  }

  buildMiniBar() {
    const bar = el("div", "mini-player-bar");
    bar.hidden = true;
    bar.setAttribute("role", "region");
    bar.setAttribute("aria-label", "Mini player");

    this.barThumb = el("div", "mini-player-thumb");
    const text = el("div", "mini-player-text");
    this.barTitle = el("div", "mini-player-title", "");
    this.barMeta = el("div", "mini-player-meta", "");
    text.append(this.barTitle, this.barMeta);

    // Progress: thin clickable track under/over the bar content.
    this.barProgress = el("div", "mini-player-progress");
    this.barProgressFill = el("div", "mini-player-progress-fill");
    this.barProgress.appendChild(this.barProgressFill);
    this.barProgress.setAttribute("role", "slider");
    this.barProgress.setAttribute("aria-label", "Seek");

    this.barPlayBtn = button("mini-player-btn mini-player-play", "▶", "Play/Pause");
    this.barNextBtn = button("mini-player-btn", "⏭", "Next");
    this.barExpandBtn = button("mini-player-btn", "⌃", "Expand player");
    this.barCloseBtn = button("mini-player-btn mini-player-close", "×", "Stop player");

    bar.append(
      this.barThumb, text, this.barPlayBtn, this.barNextBtn,
      this.barExpandBtn, this.barCloseBtn, this.barProgress
    );
    this.barRoot.appendChild(bar);
    this.bar = bar;
  }

  // -- Event wiring ----------------------------------------------------------

  bindEvents() {
    const media = this.media;
    const togglePlay = () => (media.paused ? this.play() : this.pause());

    this.playBtn.addEventListener("click", togglePlay);
    this.barPlayBtn.addEventListener("click", (e) => { e.stopPropagation(); togglePlay(); });
    this.backBtn.addEventListener("click", () => this.seekRelative(-10));
    this.fwdBtn.addEventListener("click", () => this.seekRelative(10));
    this.prevBtn.addEventListener("click", () => this.skip(-1));
    this.nextBtn.addEventListener("click", () => this.skip(1));
    this.barNextBtn.addEventListener("click", (e) => { e.stopPropagation(); this.skip(1); });
    this.closeBtn.addEventListener("click", () => this.close());
    this.barCloseBtn.addEventListener("click", (e) => { e.stopPropagation(); this.close(); });
    this.minimizeBtn.addEventListener("click", () => this.minimize());
    this.barExpandBtn.addEventListener("click", (e) => { e.stopPropagation(); this.expand(); });
    this.bar.addEventListener("click", () => this.expand());
    this.retryBtn.addEventListener("click", () => {
      if (this.session) this.openSession(this.session.raw, { keepQueue: true });
    });
    this.audioOnlyBtn.addEventListener("click", () => this.setAudioOnly(!this.audioOnly));
    this.fullscreenBtn.addEventListener("click", () => this.toggleFullscreen());
    this.loopBtn.addEventListener("click", () => {
      this.loop = !this.loop;
      media.loop = this.loop;
      this.loopBtn.classList.toggle("is-active", this.loop);
    });
    this.muteBtn.addEventListener("click", () => {
      media.muted = !media.muted;
      if (!media.muted && media.volume === 0) media.volume = 1;
      this.syncVolume();
    });
    this.volumeSlider.addEventListener("input", () => {
      media.volume = Number(this.volumeSlider.value);
      media.muted = media.volume === 0;
      this.syncVolume();
    });
    this.speedSelect.addEventListener("change", () => {
      this.setSpeed(Number(this.speedSelect.value));
    });
    this.sleepSelect.addEventListener("change", () => {
      this.setSleepTimer(Number(this.sleepSelect.value));
    });
    this.ccBtn.addEventListener("click", () => this.setSubtitlesOn(!this.subtitlesOn));
    this.subtitleSelect.addEventListener("change", () => {
      this.loadSelectedSubtitle();
    });

    // Seek slider: Kotlin sets userDragging on change and seeks on finish.
    this.seekSlider.addEventListener("input", () => { this.seeking = true; });
    this.seekSlider.addEventListener("change", () => {
      const dur = this.duration();
      if (dur > 0) media.currentTime = (Number(this.seekSlider.value) / 1000) * dur;
      this.seeking = false;
    });
    this.barProgress.addEventListener("click", (e) => {
      e.stopPropagation();
      const rect = this.barProgress.getBoundingClientRect();
      if (rect.width <= 0) return;
      const ratio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
      const dur = this.duration();
      if (dur > 0) media.currentTime = ratio * dur;
    });

    media.addEventListener("timeupdate", () => this.syncProgress());
    media.addEventListener("loadedmetadata", () => {
      media.playbackRate = this.speed; // re-apply speed once media exists
      this.syncProgress();
    });
    media.addEventListener("play", () => this.syncPlayState());
    media.addEventListener("pause", () => this.syncPlayState());
    media.addEventListener("waiting", () => { this.bufferingEl.hidden = false; });
    media.addEventListener("playing", () => { this.bufferingEl.hidden = true; });
    media.addEventListener("canplay", () => { this.bufferingEl.hidden = true; });
    media.addEventListener("error", () => this.showError());
    media.addEventListener("ended", () => this.onEnded());

    document.addEventListener("fullscreenchange", () => this.syncFullscreen());

    // Keyboard shortcuts from MediaPlayerView: Space play/pause,
    // ←/→ seek ∓10s, M mute, F fullscreen (scoped to the player box).
    this.wrap.addEventListener("keydown", (e) => {
      if (/INPUT|SELECT|TEXTAREA/.test(document.activeElement?.tagName || "")) return;
      switch (e.key) {
        case " ": e.preventDefault(); togglePlay(); break;
        case "ArrowLeft": this.seekRelative(-10); break;
        case "ArrowRight": this.seekRelative(10); break;
        case "m": case "M": this.muteBtn.click(); break;
        case "f": case "F": this.toggleFullscreen(); break;
        default: break;
      }
    });
  }

  // -- Playback ---------------------------------------------------------------

  duration() {
    const d = this.media.duration;
    return Number.isFinite(d) && d > 0 ? d : this.session?.durationSecs || 0;
  }

  async openSession(rawSession, options = {}) {
    const session = normalizeSession(rawSession);
    if (!session) {
      toast(this.context, "Nothing playable in that item.");
      return false;
    }
    if (options.keepQueue && this.session) {
      session.queue = this.session.queue;
      session.queueIndex = this.session.queueIndex;
    }
    const token = ++this.loadToken;
    this.session = session;
    this.audioOnly = session.isAudioOnly;
    this.errorEl.hidden = true;
    this.bufferingEl.hidden = false;

    // Resolve the playable URL: local files go through play_file.
    let src = session.url;
    try {
      if (session.path) {
        src = await this.api.playFile(session.path);
      }
    } catch (err) {
      this.bufferingEl.hidden = true;
      toast(this.context, err instanceof Error ? err.message : String(err));
      return false;
    }
    if (token !== this.loadToken) return false; // superseded by a newer open
    if (!src) {
      this.bufferingEl.hidden = true;
      toast(this.context, "Player: no playable URL for that file.");
      return false;
    }

    this.titleEl.textContent = session.title;
    this.authorEl.textContent = session.author;
    this.authorEl.hidden = !session.author;
    this.barTitle.textContent = session.title;

    // (Re)build the vinyl disc for this session's artwork.
    this.vinylHolder.replaceChildren(buildVinylDisc(session));
    this.barThumb.replaceChildren(buildVinylDisc(session));

    this.media.pause();
    this.media.removeAttribute("src");
    for (const track of Array.from(this.media.querySelectorAll("track"))) track.remove();
    this.media.src = src;
    this.media.playbackRate = this.speed;
    this.media.loop = this.loop;
    this.setAudioOnly(this.audioOnly, { silent: true });
    this.syncQueueButtons();

    await this.loadSubtitles(session, token);

    this.wrap.hidden = false;
    this.minimized = false;
    this.bar.hidden = true;
    this.wrap.focus({ preventScroll: true });

    // Record the play for library entries (best-effort, like markPlayed).
    if (session.libraryId && typeof this.api.markPlayed === "function") {
      Promise.resolve(this.api.markPlayed(session.libraryId)).catch(() => {});
    }

    try {
      await this.media.play();
    } catch {
      // Autoplay refusal / not-yet-ready: the element still shows the
      // first frame and the play button starts it — not an error state.
    }
    this.syncPlayState();
    this.syncProgress();
    window.dispatchEvent(new CustomEvent("player-opened", { detail: { session } }));
    return true;
  }

  play() {
    return this.media.play().catch(() => {});
  }

  pause() {
    this.media.pause();
  }

  seekRelative(deltaSecs) {
    const dur = this.duration();
    if (dur <= 0) return;
    this.media.currentTime = Math.min(dur, Math.max(0, this.media.currentTime + deltaSecs));
  }

  skip(direction) {
    const session = this.session;
    if (!session || session.queue.length === 0) return;
    let index = session.queueIndex;
    if (index < 0) {
      // Locate the current item in its queue by path/url identity.
      index = session.queue.findIndex((item) => {
        const n = normalizeQueueItem(item);
        return n && ((n.path && n.path === session.path) || (n.url && n.url === session.url));
      });
    }
    const next = index + direction;
    if (next < 0 || next >= session.queue.length) return;
    const raw = { ...session.queue[next] };
    this.openSession(raw, {}).then((ok) => {
      if (ok && this.session) this.session.queueIndex = next;
      if (ok && this.session) this.session.queue = session.queue;
    });
  }

  onEnded() {
    window.dispatchEvent(
      new CustomEvent("player-ended", { detail: { session: this.session } })
    );
    // Kotlin: onEnded advances the queue when autoplay-next applies;
    // loop is handled natively by media.loop before `ended` fires.
    if (this.session && this.session.queue.length > 0) this.skip(1);
  }

  close() {
    this.loadToken += 1;
    this.clearSleepTimer();
    this.media.pause();
    this.media.removeAttribute("src");
    this.media.load();
    this.session = null;
    this.cues = [];
    this.wrap.hidden = true;
    this.bar.hidden = true;
    if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
    window.dispatchEvent(new CustomEvent("player-closed", { detail: {} }));
  }

  minimize() {
    if (!this.session) return;
    this.minimized = true;
    this.wrap.hidden = true;
    this.bar.hidden = false;
    this.syncProgress();
    window.dispatchEvent(new CustomEvent("player-minimized", { detail: {} }));
  }

  expand() {
    if (!this.session) return;
    this.minimized = false;
    this.bar.hidden = true;
    this.wrap.hidden = false;
    window.dispatchEvent(new CustomEvent("player-expanded", { detail: {} }));
  }

  showError() {
    this.bufferingEl.hidden = true;
    const message = this.media.error
      ? `Playback issue: ${this.media.error.message || "could not play this file"}`
      : "Playback issue: could not play this file";
    this.errorText.textContent = message;
    this.errorEl.hidden = false;
  }

  // -- Modes -------------------------------------------------------------------

  setSpeed(value) {
    this.speed = clampSpeed(value);
    this.media.playbackRate = this.speed;
    this.speedSelect.value = String(
      PLAYBACK_SPEEDS.includes(this.speed) ? this.speed : 1
    );
    if (!PLAYBACK_SPEEDS.includes(this.speed)) this.speedSelect.value = "1";
  }

  setAudioOnly(on, options = {}) {
    this.audioOnly = Boolean(on);
    this.vinylStage.hidden = !this.audioOnly;
    this.media.hidden = this.audioOnly;
    this.audioOnlyBtn.classList.toggle("is-active", this.audioOnly);
    this.audioOnlyBtn.textContent = this.audioOnly ? "🎬" : "🎧";
    this.lyricsEl.hidden = !(this.audioOnly && this.cues.length > 0);
    if (!options.silent) this.syncPlayState();
  }

  async toggleFullscreen() {
    try {
      if (document.fullscreenElement) {
        await document.exitFullscreen();
      } else if (this.stageEl.requestFullscreen) {
        await this.stageEl.requestFullscreen();
      } else if (this.media.requestFullscreen) {
        await this.media.requestFullscreen();
      }
    } catch {
      // Fullscreen denied (permissions/gesture): stay inline silently.
    }
    this.syncFullscreen();
  }

  syncFullscreen() {
    const isFull = Boolean(document.fullscreenElement);
    this.fullscreenBtn.textContent = isFull ? "🗗" : "⛶";
    this.wrap.classList.toggle("is-fullscreen", isFull);
  }

  setSleepTimer(minutes) {
    this.clearSleepTimer();
    if (!minutes || minutes <= 0) return;
    this.sleepDeadline = Date.now() + minutes * 60_000;
    this.sleepTimerId = setTimeout(() => {
      this.pause(); // Kotlin sleep timer stops playback at expiry
      this.clearSleepTimer();
      this.sleepSelect.value = "0";
    }, minutes * 60_000);
    const tick = () => {
      const left = Math.max(0, Math.round((this.sleepDeadline - Date.now()) / 60_000));
      this.sleepBadge.hidden = left <= 0;
      this.sleepBadge.textContent = left > 0 ? `Sleep ${left}m` : "";
    };
    tick();
    this.sleepTickId = setInterval(tick, 15_000);
  }

  clearSleepTimer() {
    if (this.sleepTimerId) clearTimeout(this.sleepTimerId);
    if (this.sleepTickId) clearInterval(this.sleepTickId);
    this.sleepTimerId = null;
    this.sleepTickId = null;
    this.sleepBadge.hidden = true;
  }

  // -- Subtitles -----------------------------------------------------------------

  subtitleSources(session) {
    const sources = [];
    for (const track of session.subtitles) {
      const n = normalizeSubtitleTrack(track);
      if (n) sources.push(n);
    }
    if (session.subtitlePath) {
      sources.push({
        lang: "und", name: "Subtitles",
        ext: extensionOf(session.subtitlePath) || "vtt",
        url: "", path: session.subtitlePath,
      });
    }
    if (session.subtitleUrl) {
      sources.push({
        lang: "und", name: "Subtitles",
        ext: extensionOf(session.subtitleUrl) || "vtt",
        url: session.subtitleUrl, path: "",
      });
    }
    return sources;
  }

  async loadSubtitles(session, token) {
    const sources = this.subtitleSources(session);
    this.cues = [];
    this.activeCueIndex = -1;
    this.captionEl.hidden = true;
    this.lyricsEl.replaceChildren();
    this.lyricsEl.hidden = true;

    this.subtitleSelect.replaceChildren();
    for (const [i, source] of sources.entries()) {
      const opt = document.createElement("option");
      opt.value = String(i);
      opt.textContent = source.name === "Subtitles"
        ? `Subtitles (${source.lang})`
        : source.name;
      this.subtitleSelect.appendChild(opt);
    }
    this.subtitleSelect.hidden = sources.length === 0;
    this.ccBtn.hidden = sources.length === 0;
    this.currentSubtitleSources = sources;
    if (sources.length === 0) {
      this.subtitlesOn = false;
      return;
    }
    // Kotlin: a session that arrives with a subtitle path starts with
    // subtitles selected and the lyrics pane visible.
    this.subtitlesOn = true;
    this.ccBtn.classList.add("is-active");
    await this.loadSelectedSubtitle(token);
  }

  async loadSelectedSubtitle(token = this.loadToken) {
    const sources = this.currentSubtitleSources || [];
    const source = sources[Number(this.subtitleSelect.value) || 0];
    if (!source) return;

    // Resolve a local subtitle file through play_file, like media.
    let src = source.url;
    try {
      if (source.path) src = await this.api.playFile(source.path);
    } catch {
      src = "";
    }
    if (token !== this.loadToken || !src) return;
    source.resolvedUrl = src;

    // Native track for VTT (the only format <track> can render).
    for (const track of Array.from(this.media.querySelectorAll("track"))) track.remove();
    if (source.ext === "vtt") {
      const track = document.createElement("track");
      track.kind = "subtitles";
      track.label = source.name;
      track.srclang = source.lang === "und" ? "" : source.lang;
      track.src = src;
      track.default = this.subtitlesOn;
      this.media.appendChild(track);
      if (this.media.textTracks && this.media.textTracks[0]) {
        this.media.textTracks[0].mode = this.subtitlesOn ? "showing" : "hidden";
      }
    }

    // Parsed cues drive the caption overlay + lyrics pane (SRT too).
    try {
      const response = await fetch(src);
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      const text = await response.text();
      if (token !== this.loadToken) return;
      this.cues = parseSubtitleCues(text);
    } catch {
      this.cues = []; // native <track> (if any) still carries VTT subs
    }
    this.renderLyrics();
    this.syncCaption();
  }

  setSubtitlesOn(on) {
    this.subtitlesOn = Boolean(on);
    this.ccBtn.classList.toggle("is-active", this.subtitlesOn);
    if (this.media.textTracks) {
      for (const track of Array.from(this.media.textTracks)) {
        track.mode = this.subtitlesOn ? "showing" : "hidden";
      }
    }
    // The parsed-cue overlay mirrors the native track state; when it
    // is on, hide native rendering duplication by preferring overlay:
    // (both show the same cue text, so only the overlay is styled).
    this.syncCaption();
    this.lyricsEl.hidden = !(this.audioOnly && this.cues.length > 0);
  }

  renderLyrics() {
    this.lyricsEl.replaceChildren();
    if (this.cues.length === 0) {
      this.lyricsEl.hidden = true;
      return;
    }
    const heading = el("div", "player-lyrics-title", "Lyrics / Transcript");
    this.lyricsEl.appendChild(heading);
    this.cueEls = this.cues.map((cue) => {
      const line = el("div", "player-lyric-line", cue.text);
      line.addEventListener("click", () => {
        this.media.currentTime = cue.startSecs;
      });
      this.lyricsEl.appendChild(line);
      return line;
    });
    this.lyricsEl.hidden = !this.audioOnly;
  }

  syncCaption() {
    if (!this.subtitlesOn || this.cues.length === 0) {
      this.captionEl.hidden = true;
      this.activeCueIndex = -1;
      return;
    }
    const now = this.media.currentTime || 0;
    const index = this.cues.findIndex((c) => now >= c.startSecs && now <= c.endSecs);
    if (index === this.activeCueIndex) return;
    this.activeCueIndex = index;
    if (index < 0) {
      this.captionEl.hidden = true;
    } else {
      this.captionEl.textContent = this.cues[index].text;
      this.captionEl.hidden = false;
    }
    if (this.cueEls) {
      this.cueEls.forEach((node, i) => node.classList.toggle("is-active", i === index));
    }
  }

  // -- Synchronised UI state ------------------------------------------------------

  syncPlayState() {
    const playing = !this.media.paused && !this.media.ended;
    this.playBtn.textContent = playing ? "⏸" : "▶";
    this.playBtn.setAttribute("aria-label", playing ? "Pause" : "Play");
    this.barPlayBtn.textContent = playing ? "⏸" : "▶";
    const disc = this.vinylHolder.querySelector(".vinyl-disc");
    if (disc) disc.classList.toggle("is-spinning", playing);
    const barDisc = this.barThumb.querySelector(".vinyl-disc");
    if (barDisc) barDisc.classList.toggle("is-spinning", playing);
  }

  syncVolume() {
    const muted = this.media.muted || this.media.volume === 0;
    this.muteBtn.textContent = muted ? "🔇" : "🔊";
    if (!muted) this.volumeSlider.value = String(this.media.volume);
  }

  syncQueueButtons() {
    const hasQueue = Boolean(this.session && this.session.queue.length > 1);
    this.prevBtn.hidden = !hasQueue;
    this.nextBtn.hidden = !hasQueue;
    this.barNextBtn.hidden = !hasQueue;
  }

  syncProgress() {
    const dur = this.duration();
    const cur = this.media.currentTime || 0;
    if (!this.seeking && dur > 0) {
      this.seekSlider.value = String(Math.round((cur / dur) * 1000));
    }
    const position = formatClock(cur);
    const total = formatClock(dur);
    this.timeEl.textContent = `${position} / ${total}`;
    const author = this.session?.author;
    this.barMeta.textContent = author
      ? `${position} / ${total}  •  ${author}`
      : `${position} / ${total}  •  Playing`;
    const ratio = dur > 0 ? Math.min(1, cur / dur) : 0;
    this.barProgressFill.style.width = `${ratio * 100}%`;
    this.barProgress.setAttribute("aria-valuenow", String(Math.round(ratio * 100)));
    this.syncCaption();
  }

  destroy() {
    this.close();
    this.wrap.remove();
    this.bar.remove();
  }
}

// ---------------------------------------------------------------------------
// Module-level controller + public API
// ---------------------------------------------------------------------------

let activePlayer = null;

/** The live player controller, or null before mount. */
export function getPlayer() {
  return activePlayer;
}

/**
 * Open a session in the player (see the session shape documented at
 * the top of this file). Mounts the player first if needed.
 */
export async function playSession(session, context) {
  if (!activePlayer) mountPlayer(null, context);
  if (!activePlayer) return false;
  return activePlayer.openSession(session);
}

/** Convenience: play one local file by path (goes through play_file). */
export function playLocalFile(path, options = {}) {
  return playSession({ ...options, path, isLocalFile: true });
}

/** Close/stop the player and hide both the full view and the mini bar. */
export function closePlayer() {
  if (activePlayer) activePlayer.close();
}

/** Collapse the full player into the floating mini-player bar. */
export function minimizePlayer() {
  if (activePlayer) activePlayer.minimize();
}

/**
 * Mount the player into the Play tab.
 *
 * @param {HTMLElement} [root] the Play tab panel (main.js passes it);
 *   the full player is rendered into its #player-root child when one
 *   exists, and the mini bar into #player-bar-root.
 * @param {object} [context] { api, showToast, navigate, settings, … }
 *   from main.js; the saved defaultPlaybackSpeed / loopPlayback
 *   settings are honoured when present.
 */
export function mountPlayer(root, context = {}) {
  if (activePlayer) {
    // Re-mounting (hot route change) reuses the live controller so
    // playback is never interrupted by navigation.
    return activePlayer;
  }
  const playRoot =
    (root && root.querySelector && root.querySelector("#player-root")) ||
    document.getElementById("player-root") ||
    root ||
    document.body;

  activePlayer = new Player(playRoot, context);

  const settings = context.settings || {};
  if (settings.defaultPlaybackSpeed != null) {
    activePlayer.setSpeed(settings.defaultPlaybackSpeed);
  }
  if (settings.loopPlayback === true) {
    activePlayer.loop = true;
    activePlayer.media.loop = true;
    activePlayer.loopBtn.classList.add("is-active");
  }

  // Other modules (library grid, download rows, deep links) start
  // playback by dispatching one of these events with a session detail.
  const onPlayRequest = (event) => {
    const detail = event.detail || {};
    const session = detail.session || detail.entry || detail.item || detail;
    activePlayer.openSession(session).catch((err) => {
      toast(context, err instanceof Error ? err.message : String(err));
    });
  };
  window.addEventListener("play-media", onPlayRequest);
  window.addEventListener("player-play", onPlayRequest);
  window.addEventListener("play-local-file", onPlayRequest);
  window.addEventListener("player-minimize", () => activePlayer.minimize());
  window.addEventListener("player-close", () => activePlayer.close());

  return activePlayer;
}

/** Alias used by main.js's mount-name search. */
export function mount(root, context) {
  return mountPlayer(root, context);
}

/** Alias used by main.js's mount-name search. */
export function init(root, context) {
  return mountPlayer(root, context);
}

export default mountPlayer;
