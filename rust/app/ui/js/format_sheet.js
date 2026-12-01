// format_sheet.js — Format sheet modal.
//
// Vanilla ES-module port of the Kotlin `FormatPickerDialog`
// (ui/components/FormatPickerDialog.kt), adapted to the Rust contract
// in rust/CONTRACT.md:
//
//   * Presets (snaptube-core presets.rs, in picker order):
//       Fast          fastAudio   — M4A / Opus native audio
//       Classic MP3   classicMp3  — MP3 with FFmpeg conversion, cover & ID3
//       Fast 360p     fast360     — MP4, lightweight playback
//       High 720p     high720     — MP4, HD video + audio
//       Best          best        — MP4, best video + audio
//     Kotlin's default selection is the Classic MP3 quick format, so
//     the sheet opens with `classicMp3` selected.
//   * Expandable "More formats / All" list (Kotlin `showAllFormats`):
//     every MediaFormat from the ExtractResult, grouped Music & Audio
//     first, then All Video Resolutions. Picking a row pins its
//     `formatId`; picking a preset again clears the pin.
//   * Subtitle selection (Kotlin "Subtitles / CC"): Off by default,
//     otherwise one SubtitleTrack (lang / name / ext).
//   * Filename template input: a yt-dlp-style template
//     (`%(title)s.%(ext)s` by default) with a live preview rendered
//     with the same rules as core filename.rs (sanitize + render).
//     NOTE: the contract's `enqueue_download(url, preset, format_id)`
//     command takes no template/subtitle argument, so the chosen
//     template and subtitle are carried in the sheet state and in the
//     "download-enqueued" / "format-sheet-download" event details for
//     any listener that can use them; the enqueue itself uses exactly
//     the contract arguments.
//   * Download button: enqueues via js/api.js ONLY (never
//     window.__TAURI__ directly), then shows a toast. Playlists
//     (ExtractResult.entries) get Kotlin's per-entry checkboxes and a
//     "Download N Selected" button that enqueues each chosen entry.
//
// Markup: index.html provides the shell —
//   <div class="modal-root" id="format-sheet-root" hidden>
//     <div class="modal-backdrop" data-close-format-sheet></div>
//     <div class="modal-sheet format-sheet" role="dialog" …>
//       <h2 id="format-sheet-title">Choose format</h2>
//       <div id="format-sheet-content"></div>
//     </div>
//   </div>
// This module renders into #format-sheet-content. If the shell markup
// is absent it builds an equivalent overlay on <body> so the sheet
// still works standalone.
//
// Opening the sheet (any of):
//   openFormatSheet(itemOrResultOrUrl, context?)
//   window "open-format-sheet" CustomEvent, detail = same input
//   mountFormatSheet(root?, context?) wires backdrop/Esc and returns
//     { open, close, isOpen }
//
// All user-visible strings are set via textContent — titles, format
// notes and error strings come from remote metadata / the backend.

import { api } from "./api.js";

// ---------------------------------------------------------------------------
// Presets (core presets.rs `presets()`, labels/descriptions verbatim)
// ---------------------------------------------------------------------------

export const PRESETS = Object.freeze([
  Object.freeze({
    kind: "fastAudio",
    label: "Fast",
    description: "M4A / Opus native audio",
    group: "music",
    ext: "m4a",
  }),
  Object.freeze({
    kind: "classicMp3",
    label: "Classic MP3",
    description: "MP3 with FFmpeg conversion, cover & ID3 tags",
    group: "music",
    ext: "mp3",
  }),
  Object.freeze({
    kind: "fast360",
    label: "Fast (360p)",
    description: "MP4 • Lightweight playback",
    group: "video",
    ext: "mp4",
  }),
  Object.freeze({
    kind: "high720",
    label: "High quality (720p)",
    description: "MP4 • HD Video + Audio",
    group: "video",
    ext: "mp4",
  }),
  Object.freeze({
    kind: "best",
    label: "Best Quality",
    description: "MP4 • Best video + audio",
    group: "video",
    ext: "mp4",
  }),
]);

/** Kotlin default: the Classic MP3 quick format is preselected. */
export const DEFAULT_PRESET = "classicMp3";

/** Default yt-dlp-style output template (core filename.rs placeholders). */
export const DEFAULT_TEMPLATE = "%(title)s.%(ext)s";

// ---------------------------------------------------------------------------
// Small pure helpers (mirrors of core format_utils.rs / filename.rs)
// ---------------------------------------------------------------------------

/** format_filesize: 1024-based, one decimal under 100 of the unit. */
export function formatFilesize(bytes) {
  const n = Number(bytes);
  if (!Number.isFinite(n) || n <= 0) return "";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = n;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const text = value >= 100 || unit === 0 ? String(Math.round(value)) : value.toFixed(1);
  return `${text} ${units[unit]}`;
}

/** format_duration: H:MM:SS when there are hours, else M:SS. */
export function formatDuration(secs) {
  const total = Math.floor(Number(secs));
  if (!Number.isFinite(total) || total < 0) return "";
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const ss = String(s).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
}

const FORBIDDEN_FILENAME_CHARS = /[/\\?%*:|"<>]/g;

/** sanitize_filename (core filename.rs): forbidden/control -> "_", max 180. */
export function sanitizeFilename(name) {
  const replaced = String(name ?? "")
    .replace(FORBIDDEN_FILENAME_CHARS, "_")
    .replace(/[\u0000-\u001f\u007f]/g, "_")
    .trim()
    .replace(/[. ]+$/, "");
  const truncated = Array.from(replaced).slice(0, 180).join("").trimEnd().replace(/[. ]+$/, "");
  return truncated || "snaptube_media";
}

/**
 * render_template (core filename.rs): %(title)s / %(id)s / %(ext)s /
 * %(uploader)s, %% is a literal %. Unknown placeholders pass through
 * untouched so yt-dlp could still interpret them.
 */
export function renderTemplate(template, item, ext = "") {
  const values = {
    title: sanitizeFilename(item?.title ?? ""),
    id: sanitizeFilename(item?.id ?? ""),
    uploader: item?.uploader ? sanitizeFilename(item.uploader) : "",
    ext: ext || "",
  };
  return String(template ?? "")
    .replace(/%%|%\((title|id|uploader|ext)\)s/g, (match, key) =>
      match === "%%" ? "%" : values[key],
    )
    .replace(/[. ]+$/, "");
}

/** A MediaFormat is audio-only when it carries no video codec. */
function isAudioFormat(format) {
  const v = String(format?.vcodec ?? "").toLowerCase();
  return v === "" || v === "none";
}

/** Display title for a MediaFormat row (Kotlin parseSingleFormat titles). */
export function formatTitle(format) {
  if (!format) return "";
  if (isAudioFormat(format)) {
    const abr = Number(format.abr) > 0 ? ` ${Math.round(format.abr)}kbps` : " Audio";
    return `${String(format.ext || "audio").toUpperCase()}${abr}`;
  }
  const res = Number(format.height) > 0 ? `${format.height}p` : "Video";
  const fps = Number(format.fps) > 30 ? `${Math.round(format.fps)}fps` : "";
  return `${res}${fps} (${String(format.ext || "mp4").toUpperCase()})`;
}

/** Secondary line for a MediaFormat row: codecs, note, bitrate. */
export function formatMeta(format) {
  if (!format) return "";
  const parts = [String(format.ext || "").toUpperCase()];
  if (!isAudioFormat(format) && format.width && format.height) {
    parts.push(`${format.width}×${format.height}`);
  }
  if (Number(format.tbr) > 0) parts.push(`${Math.round(format.tbr)} kbps`);
  else if (Number(format.abr) > 0) parts.push(`${Math.round(format.abr)} kbps audio`);
  if (format.vcodec && format.vcodec !== "none") parts.push(format.vcodec);
  if (format.acodec && format.acodec !== "none") parts.push(format.acodec);
  if (format.note) parts.push(format.note);
  return parts.filter(Boolean).join(" • ");
}

/** Sort copy of formats like core quality.rs: height, fps, tbr descending. */
function sortedFormats(formats) {
  return [...formats].sort(
    (a, b) =>
      (Number(b.height) || 0) - (Number(a.height) || 0) ||
      (Number(b.fps) || 0) - (Number(a.fps) || 0) ||
      (Number(b.tbr) || 0) - (Number(a.tbr) || 0),
  );
}

// ---------------------------------------------------------------------------
// Sheet state
// ---------------------------------------------------------------------------

const state = {
  open: false,
  phase: "idle", // idle | loading | ready | error
  context: null, // mount context ({ showToast, … }) from main.js
  item: null, // MediaItem being downloaded
  formats: [], // MediaFormat[]
  subtitles: [], // SubtitleTrack[]
  entries: [], // playlist MediaItem[]
  selectedEntryIds: new Set(), // playlist checkboxes (all on, like Kotlin)
  preset: DEFAULT_PRESET,
  formatId: null, // pinned explicit format, or null = use preset
  showAllFormats: false, // Kotlin showAllFormats
  subtitleIndex: -1, // -1 = Off
  template: DEFAULT_TEMPLATE,
  error: "",
  sourceUrl: "",
  enqueuing: false,
  lastFocused: null,
};

// ---------------------------------------------------------------------------
// DOM helpers
// ---------------------------------------------------------------------------

function h(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text != null) node.textContent = text;
  return node;
}

function rootEl() {
  return document.getElementById("format-sheet-root");
}

function contentEl() {
  return document.getElementById("format-sheet-content");
}

/** Build the index.html shell on <body> when it is missing. */
function ensureShell() {
  let root = rootEl();
  if (root && contentEl()) return root;

  root = h("div", "modal-root");
  root.id = "format-sheet-root";
  root.hidden = true;

  const backdrop = h("div", "modal-backdrop");
  backdrop.dataset.closeFormatSheet = "";
  root.appendChild(backdrop);

  const sheet = h("div", "modal-sheet format-sheet");
  sheet.id = "format-sheet";
  sheet.setAttribute("role", "dialog");
  sheet.setAttribute("aria-modal", "true");
  sheet.setAttribute("aria-labelledby", "format-sheet-title");

  const title = h("h2", "format-sheet-title", "Choose format");
  title.id = "format-sheet-title";
  sheet.appendChild(title);
  const content = h("div", "format-sheet-content");
  content.id = "format-sheet-content";
  sheet.appendChild(content);

  root.appendChild(sheet);
  document.body.appendChild(root);
  wireBackdrop(root);
  return root;
}

function toast(message, type = "info") {
  const fn = state.context?.showToast;
  if (typeof fn === "function") {
    fn(message, type);
  } else {
    // main.js funnels "app-toast" into its toast stack.
    window.dispatchEvent(
      new CustomEvent("app-toast", { detail: { message, type } }),
    );
  }
}

function selectedPreset() {
  return PRESETS.find((p) => p.kind === state.preset) || PRESETS[1];
}

function selectedFormat() {
  if (!state.formatId) return null;
  return state.formats.find((f) => f.formatId === state.formatId) || null;
}

function selectedSubtitle() {
  return state.subtitleIndex >= 0 ? state.subtitles[state.subtitleIndex] || null : null;
}

/** Extension the current choice will produce (for the template preview). */
function currentExt() {
  const format = selectedFormat();
  if (format?.ext) return String(format.ext).toLowerCase();
  return selectedPreset().ext;
}

function isPlaylist() {
  return state.entries.length > 0;
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

function render() {
  const content = contentEl();
  if (!content) return;
  content.replaceChildren();
  if (state.phase === "loading") renderLoading(content);
  else if (state.phase === "error") renderError(content);
  else if (state.phase === "ready") renderReady(content);
}

function renderHeader(content, heading) {
  const header = h("div", "sheet-header");
  const main = h("div", "main");
  main.appendChild(h("div", "sheet-title", heading));
  const item = state.item;
  if (item?.title) main.appendChild(h("div", "sheet-subtitle", item.title));
  header.appendChild(main);

  const closeBtn = h("button", "btn btn-ghost btn-sm", "×");
  closeBtn.type = "button";
  closeBtn.setAttribute("aria-label", "Close");
  closeBtn.addEventListener("click", closeFormatSheet);
  header.appendChild(closeBtn);
  content.appendChild(header);
  const titleEl = document.getElementById("format-sheet-title");
  if (titleEl) titleEl.textContent = heading;
  return closeBtn;
}

function renderLoading(content) {
  renderHeader(content, "Analyzing media...");
  const body = h("div", "format-sheet-loading");
  body.appendChild(h("p", "sheet-subtitle", state.item?.title || state.sourceUrl));
  body.appendChild(h("p", null, "Fetching formats and subtitles…"));
  content.appendChild(body);
}

function renderError(content) {
  renderHeader(content, "Extraction Failed");
  const body = h("div", "format-sheet-error");
  body.appendChild(h("p", null, state.error || "Could not extract this media."));
  const footer = h("div", "sheet-footer");
  const cancel = h("button", "btn btn-ghost", "Cancel");
  cancel.type = "button";
  cancel.addEventListener("click", closeFormatSheet);
  const retry = h("button", "btn btn-primary", "Retry");
  retry.type = "button";
  retry.addEventListener("click", () => {
    if (state.sourceUrl) void loadFromUrl(state.sourceUrl);
  });
  footer.append(cancel, retry);
  body.appendChild(footer);
  content.appendChild(body);
}

function mediaSummary() {
  const item = state.item;
  const wrap = h("div", "sheet-media");
  if (item?.thumbnail) {
    const thumb = h("div", "thumb");
    const img = document.createElement("img");
    img.src = item.thumbnail;
    img.alt = "";
    img.loading = "lazy";
    thumb.appendChild(img);
    wrap.appendChild(thumb);
  }
  const main = h("div", "main");
  const heading = isPlaylist()
    ? `Download playlist (${state.entries.length} items)`
    : "Download video as";
  main.appendChild(h("div", "option-title", heading));
  const meta = [item?.uploader, formatDuration(item?.durationSecs)]
    .filter(Boolean)
    .join(" • ");
  if (meta) main.appendChild(h("div", "option-meta", meta));
  wrap.appendChild(main);
  return wrap;
}

function checkCircle() {
  return h("span", "check-circle", "✓");
}

function presetRow(preset) {
  const selected = !state.formatId && state.preset === preset.kind;
  const row = h("button", `preset-option${selected ? " selected" : ""}`);
  row.type = "button";
  row.setAttribute("role", "radio");
  row.setAttribute("aria-checked", selected ? "true" : "false");
  row.dataset.preset = preset.kind;
  const main = h("span", "main");
  main.appendChild(h("span", "option-title", preset.label));
  main.appendChild(h("span", "option-meta", preset.description));
  row.append(main, checkCircle());
  row.addEventListener("click", () => {
    state.preset = preset.kind;
    state.formatId = null; // choosing a preset clears any pinned format
    render();
  });
  return row;
}

function formatRow(format) {
  const selected = state.formatId === format.formatId;
  const row = h("button", `format-option${selected ? " selected" : ""}`);
  row.type = "button";
  row.setAttribute("role", "radio");
  row.setAttribute("aria-checked", selected ? "true" : "false");
  row.dataset.formatId = format.formatId;
  const main = h("span", "main");
  main.appendChild(h("span", "format-title", formatTitle(format)));
  const meta = formatMeta(format);
  if (meta) main.appendChild(h("span", "format-meta", meta));
  row.appendChild(main);
  const size = formatFilesize(format.filesize);
  if (size) row.appendChild(h("span", "format-size", size));
  row.appendChild(checkCircle());
  row.addEventListener("click", () => {
    // Clicking the pinned format again unpins it (back to the preset).
    state.formatId = selected ? null : format.formatId;
    render();
  });
  return row;
}

function presetSection() {
  const section = h("section", "sheet-section format-sheet-presets");
  section.appendChild(h("h3", null, "Music"));
  const music = h("div", "option-list");
  for (const p of PRESETS.filter((p) => p.group === "music")) music.appendChild(presetRow(p));
  section.appendChild(music);
  section.appendChild(h("h3", null, "Video"));
  const video = h("div", "option-list");
  for (const p of PRESETS.filter((p) => p.group === "video")) video.appendChild(presetRow(p));
  section.appendChild(video);
  return section;
}

function allFormatsSection() {
  const section = h("section", "sheet-section format-sheet-all-formats");
  const formats = sortedFormats(state.formats);
  const audio = formats.filter(isAudioFormat);
  const video = formats.filter((f) => !isAudioFormat(f));
  if (audio.length) {
    section.appendChild(h("h3", null, "Music & Audio Formats"));
    const list = h("div", "option-list");
    for (const f of audio) list.appendChild(formatRow(f));
    section.appendChild(list);
  }
  if (video.length) {
    section.appendChild(h("h3", null, "All Video Resolutions"));
    const list = h("div", "option-list");
    for (const f of video) list.appendChild(formatRow(f));
    section.appendChild(list);
  }
  if (!audio.length && !video.length) {
    section.appendChild(h("p", "sheet-subtitle", "No individual formats were reported for this media."));
  }
  return section;
}

function formatsToggle() {
  // Kotlin's "More formats / Quick formats" expand-collapse row.
  const toggle = h("button", "btn btn-ghost format-sheet-more-toggle");
  toggle.type = "button";
  toggle.setAttribute("aria-expanded", state.showAllFormats ? "true" : "false");
  toggle.textContent = state.showAllFormats
    ? "Quick formats — Simple"
    : "More formats — All";
  toggle.addEventListener("click", () => {
    state.showAllFormats = !state.showAllFormats;
    render();
  });
  return toggle;
}

function playlistSection() {
  const section = h("section", "sheet-section format-sheet-playlist");
  const head = h("div", "form-row");
  const label = h(
    "span",
    "setting-title",
    `Select tracks/videos (${state.selectedEntryIds.size}/${state.entries.length})`,
  );
  const toggleAll = h(
    "button",
    "btn btn-ghost btn-sm",
    state.selectedEntryIds.size === state.entries.length ? "Unselect all" : "Select all",
  );
  toggleAll.type = "button";
  toggleAll.addEventListener("click", () => {
    if (state.selectedEntryIds.size === state.entries.length) {
      state.selectedEntryIds.clear();
    } else {
      state.selectedEntryIds = new Set(state.entries.map((e) => e.id));
    }
    render();
  });
  head.append(label, toggleAll);
  section.appendChild(head);

  const list = h("div", "option-list");
  for (const entry of state.entries) {
    const row = h("label", "option subtitle-option");
    const box = document.createElement("input");
    box.type = "checkbox";
    box.checked = state.selectedEntryIds.has(entry.id);
    box.addEventListener("change", () => {
      if (box.checked) state.selectedEntryIds.add(entry.id);
      else state.selectedEntryIds.delete(entry.id);
      render();
    });
    const main = h("span", "main");
    main.appendChild(h("span", "option-title", entry.title || entry.url || entry.id));
    const dur = formatDuration(entry.durationSecs);
    if (dur) main.appendChild(h("span", "option-meta", dur));
    row.append(box, main);
    list.appendChild(row);
  }
  section.appendChild(list);
  return section;
}

function subtitleSection() {
  const section = h("section", "sheet-section format-sheet-subtitles");
  section.appendChild(h("h3", null, "Subtitles / CC"));
  const select = document.createElement("select");
  select.className = "subtitle-select";
  select.setAttribute("aria-label", "Subtitles");

  const off = document.createElement("option");
  off.value = "-1";
  off.textContent = "Off";
  select.appendChild(off);
  state.subtitles.forEach((track, index) => {
    const opt = document.createElement("option");
    opt.value = String(index);
    const label = track.name || track.lang || `Track ${index + 1}`;
    opt.textContent = track.ext ? `${label} (${track.ext})` : label;
    select.appendChild(opt);
  });
  select.value = String(state.subtitleIndex);
  select.addEventListener("change", () => {
    state.subtitleIndex = Number.parseInt(select.value, 10) || -1;
    if (select.value === "-1") state.subtitleIndex = -1;
  });
  section.appendChild(select);
  return section;
}

function filenameSection() {
  const section = h("section", "sheet-section format-sheet-filename");
  section.appendChild(h("h3", null, "File name"));
  const input = document.createElement("input");
  input.type = "text";
  input.className = "filename-template-input";
  input.value = state.template;
  input.placeholder = DEFAULT_TEMPLATE;
  input.setAttribute("aria-label", "Filename template");
  input.spellcheck = false;

  const preview = h("p", "option-meta filename-preview");
  const update = () => {
    state.template = input.value;
    preview.textContent = state.item
      ? renderTemplate(state.template || DEFAULT_TEMPLATE, state.item, currentExt())
      : "";
  };
  input.addEventListener("input", update);
  section.append(input, preview);
  update();
  return section;
}

function renderReady(content) {
  renderHeader(content, isPlaylist() ? "Download playlist" : "Download video as");
  content.appendChild(mediaSummary());
  if (isPlaylist()) content.appendChild(playlistSection());
  content.appendChild(presetSection());
  content.appendChild(formatsToggle());
  if (state.showAllFormats) content.appendChild(allFormatsSection());
  if (state.subtitles.length && !isPlaylist()) content.appendChild(subtitleSection());
  if (!isPlaylist()) content.appendChild(filenameSection());

  const footer = h("div", "sheet-footer");
  const cancel = h("button", "btn btn-ghost", "Cancel");
  cancel.type = "button";
  cancel.addEventListener("click", closeFormatSheet);
  const download = h("button", "btn btn-primary format-sheet-download");
  download.type = "button";
  download.textContent = state.enqueuing
    ? "Queuing…"
    : isPlaylist()
      ? `Download ${state.selectedEntryIds.size} Selected`
      : "Download";
  download.disabled =
    state.enqueuing || (isPlaylist() && state.selectedEntryIds.size === 0);
  download.addEventListener("click", () => void confirmDownload());
  footer.append(cancel, download);
  content.appendChild(footer);
}

// ---------------------------------------------------------------------------
// Opening / loading
// ---------------------------------------------------------------------------

/** Normalise the accepted inputs into { item, formats, subtitles, entries }. */
function normaliseInput(input) {
  if (!input) return null;
  if (typeof input === "string") return { url: input };
  // ExtractResult: { item, formats, subtitles, entries }
  if (input.item && typeof input.item === "object") {
    return {
      item: input.item,
      formats: Array.isArray(input.formats) ? input.formats : [],
      subtitles: Array.isArray(input.subtitles) ? input.subtitles : [],
      entries: Array.isArray(input.entries) ? input.entries : [],
    };
  }
  // Kotlin-shaped ExtractedMediaInfo (defensive): title/url/allFormats/…
  if (input.allFormats || input.quickMusicFormats || input.playlistEntries) {
    return {
      item: {
        id: input.id || input.url || "",
        url: input.url || "",
        title: input.title || "Untitled",
        thumbnail: input.thumbnailUrl || input.thumbnail || null,
        uploader: input.channelName || input.uploader || null,
        durationSecs: input.durationSec ?? input.durationSecs ?? null,
      },
      formats: [],
      subtitles: (input.subtitles || []).map((s) => ({
        lang: s.languageCode || s.lang || "",
        name: s.languageName || s.name || s.languageCode || "",
        ext: s.ext || "",
        url: s.url || "",
      })),
      entries: input.playlistEntries || [],
    };
  }
  // A bare MediaItem.
  if (input.url || input.id) return { item: input, formats: [], subtitles: [], entries: [] };
  return null;
}

function resetSelection() {
  state.preset = DEFAULT_PRESET;
  state.formatId = null;
  state.showAllFormats = false;
  state.subtitleIndex = -1;
  state.template = DEFAULT_TEMPLATE;
  state.enqueuing = false;
  state.selectedEntryIds = new Set(state.entries.map((e) => e.id));
}

async function loadFromUrl(url) {
  state.phase = "loading";
  state.sourceUrl = url;
  render();
  try {
    const result = await api.extractInfo(url);
    const normalised = normaliseInput(result) || {};
    if (normalised.item) state.item = normalised.item;
    state.formats = normalised.formats || [];
    state.subtitles = normalised.subtitles || [];
    state.entries = normalised.entries || [];
    resetSelection();
    state.phase = "ready";
  } catch (err) {
    state.error = err instanceof Error ? err.message : String(err ?? "Extraction failed");
    state.phase = "error";
  }
  render();
}

/**
 * Open the format sheet for a URL string, a MediaItem, or an
 * ExtractResult. When no formats are known yet the sheet shows the
 * Kotlin Loading state while `extract_info` runs, then Ready/Error.
 */
export function openFormatSheet(input, context) {
  if (context) state.context = { ...(state.context || {}), ...context };
  const normalised = normaliseInput(input);
  if (!normalised) {
    toast("Nothing to download.", "error");
    return;
  }
  ensureShell();
  const root = rootEl();
  state.lastFocused = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  state.open = true;
  root.hidden = false;

  state.item = normalised.item || null;
  state.formats = normalised.formats || [];
  state.subtitles = normalised.subtitles || [];
  state.entries = normalised.entries || [];
  state.sourceUrl = state.item?.url || normalised.url || "";
  if (!state.item && state.sourceUrl) {
    state.item = { id: state.sourceUrl, url: state.sourceUrl, title: state.sourceUrl };
  }

  const hasExtract = normalised.item && (normalised.formats !== undefined) &&
    (Array.isArray(input?.formats) || Array.isArray(input?.allFormats));
  if (hasExtract) {
    resetSelection();
    state.phase = "ready";
    render();
  } else if (state.sourceUrl) {
    state.phase = "loading";
    render();
    void loadFromUrl(state.sourceUrl);
  } else {
    resetSelection();
    state.phase = "ready";
    render();
  }

  const closeBtn = contentEl()?.querySelector(".sheet-header .btn");
  if (closeBtn instanceof HTMLElement) closeBtn.focus();
}

/** Close the sheet and restore focus to whatever opened it. */
export function closeFormatSheet() {
  state.open = false;
  state.phase = "idle";
  const root = rootEl();
  if (root) root.hidden = true;
  if (state.lastFocused) {
    state.lastFocused.focus?.();
    state.lastFocused = null;
  }
}

export function isFormatSheetOpen() {
  return state.open;
}

// ---------------------------------------------------------------------------
// Download
// ---------------------------------------------------------------------------

/**
 * Enqueue the current selection through api.enqueueDownload and toast
 * the outcome. Single media enqueues once; a playlist enqueues every
 * checked entry (entries carry their own URLs, like Kotlin's batch).
 */
export async function confirmDownload() {
  if (state.enqueuing || state.phase !== "ready") return;
  const targets = isPlaylist()
    ? state.entries.filter((e) => state.selectedEntryIds.has(e.id))
    : state.item
      ? [state.item]
      : [];
  if (!targets.length) {
    toast("Select at least one item to download.", "error");
    return;
  }

  state.enqueuing = true;
  render();
  const detail = {
    preset: state.preset,
    formatId: state.formatId,
    subtitle: selectedSubtitle(),
    template: state.template || DEFAULT_TEMPLATE,
    filename: state.item
      ? renderTemplate(state.template || DEFAULT_TEMPLATE, state.item, currentExt())
      : "",
  };
  window.dispatchEvent(new CustomEvent("format-sheet-download", { detail }));

  let queued = 0;
  let firstError = "";
  for (const target of targets) {
    const url = target.url || state.sourceUrl;
    if (!url) continue;
    try {
      await api.enqueueDownload(url, state.preset, state.formatId);
      queued += 1;
    } catch (err) {
      if (!firstError) firstError = err instanceof Error ? err.message : String(err ?? "");
    }
  }
  state.enqueuing = false;

  if (queued > 0) {
    const title = state.item?.title || targets[0].title || "Download";
    toast(
      queued === 1 ? `Download queued: ${title}` : `${queued} downloads queued`,
      "success",
    );
    window.dispatchEvent(
      new CustomEvent("download-enqueued", { detail: { ...detail, count: queued } }),
    );
    closeFormatSheet();
  } else {
    render();
    toast(firstError || "Could not queue the download.", "error");
  }
}

// ---------------------------------------------------------------------------
// Mounting
// ---------------------------------------------------------------------------

function wireBackdrop(root) {
  const backdrop = root.querySelector("[data-close-format-sheet], .modal-backdrop");
  if (backdrop && !backdrop.dataset.formatSheetWired) {
    backdrop.dataset.formatSheetWired = "1";
    backdrop.addEventListener("click", closeFormatSheet);
  }
}

let escWired = false;
function wireEscape() {
  if (escWired) return;
  escWired = true;
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && state.open) closeFormatSheet();
  });
}

let eventWired = false;
function wireOpenEvent() {
  if (eventWired) return;
  eventWired = true;
  // Other modules open the sheet without importing it:
  //   window.dispatchEvent(new CustomEvent("open-format-sheet",
  //     { detail: mediaItemOrExtractResultOrUrl }))
  window.addEventListener("open-format-sheet", (event) => {
    openFormatSheet(event.detail);
  });
}

/**
 * Mount entry point used by main.js (mounts: mountFormatSheet / mount /
 * init). Wires the backdrop, Escape key and the "open-format-sheet"
 * window event; rendering happens on open.
 */
export function mountFormatSheet(root, context) {
  if (context) state.context = context;
  const shell = ensureShell();
  wireBackdrop(shell);
  wireEscape();
  wireOpenEvent();
  return { open: openFormatSheet, close: closeFormatSheet, isOpen: isFormatSheetOpen };
}

export const mount = mountFormatSheet;
export const init = mountFormatSheet;

export default openFormatSheet;
