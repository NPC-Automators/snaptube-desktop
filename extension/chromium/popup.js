import {
    ext,
    getActiveTab,
    getCookiesForUrl,
    getSettings,
    openProtocolUrl,
    sendRuntimeMessage,
    sendTabMessage
} from "./shared/browser-api.js";
import {
    downloadViaDesktop,
    ensureDesktopBridgeOnline,
    extractFormatsViaDesktop,
    fetchTasksFromDesktop,
    findActiveBridgePort,
    focusDesktopApp,
    performTaskAction,
    playInDesktop,
    shareToDesktop,
    syncCookiesToDesktop
} from "./shared/bridge-client.js";
import {
    cookiesToNetscapeText,
    detectPlatform,
    formatBytes,
    formatDuration,
    guessThumbnailUrl,
    isSupportedHttpUrl,
    isSupportedMediaSite,
    splitYouTubePlaylistInfo
} from "./shared/media-utils.js";

const el = (id) => document.getElementById(id);

const state = {
    tab: null,
    pageInfo: null,
    sniffedItems: [],
    bridgeOnline: false,
    bridgePort: null,
    extractedInfo: null,
    selectedFormat: null,
    selectedPlaylistIds: new Set(),
    showMoreFormats: false,
    playlistScopeUrl: null,
    singleVideoUrl: null,
    usePlaylistScope: false,
    queueTimer: null
};

function showToast(msg, durationMs = 2400) {
    const toast = el("toast");
    toast.textContent = msg;
    toast.classList.remove("hidden");
    clearTimeout(toast._timer);
    toast._timer = setTimeout(() => toast.classList.add("hidden"), durationMs);
}

function applyTheme(themeMode, desktopTheme = "") {
    let target = themeMode;
    if (target === "auto") {
        if (desktopTheme === "LIGHT") target = "light";
        else if (desktopTheme === "DARK") target = "dark";
        else target = window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
    }
    document.body.setAttribute("data-theme", target === "light" ? "light" : "dark");
}

function getEffectiveUrl() {
    return el("urlInput").value.trim();
}

async function resolveOptionalCookiesText(url) {
    if (!el("includeCookiesChk").checked) return "";
    const cookies = await getCookiesForUrl(url);
    return cookiesToNetscapeText(cookies);
}

async function refreshConnectionStatus() {
    const conn = await findActiveBridgePort();
    const statusBtn = el("statusBtn");
    const statusText = el("statusText");
    const settings = await getSettings();

    if (conn?.health?.ok) {
        state.bridgeOnline = true;
        state.bridgePort = conn.port;
        statusBtn.classList.remove("offline");
        statusBtn.classList.add("online");
        statusText.textContent = `Online :${conn.port}`;
        applyTheme(settings.themeMode, conn.health.themeMode);

        const active = conn.health.activeDownloads || 0;
        const badge = el("queueCount");
        if (active > 0) {
            badge.textContent = String(active);
            badge.classList.remove("hidden");
        } else {
            badge.classList.add("hidden");
        }
    } else {
        state.bridgeOnline = false;
        state.bridgePort = null;
        statusBtn.classList.remove("online");
        statusBtn.classList.add("offline");
        statusText.textContent = "Offline • Launch";
        applyTheme(settings.themeMode);
    }
    return conn;
}

function updateMediaHeader(url, title, thumbUrl = "") {
    const platform = detectPlatform(url);
    el("platformBadge").textContent = platform.name;
    el("pageTitle").textContent = title || url || "Paste a media link";

    const thumb = guessThumbnailUrl(url, thumbUrl);
    const imgEl = el("pageThumb");
    const fallbackEl = el("pageThumbFallback");
    if (thumb) {
        imgEl.src = thumb;
        imgEl.classList.remove("hidden");
        fallbackEl.classList.add("hidden");
    } else {
        imgEl.classList.add("hidden");
        fallbackEl.classList.remove("hidden");
    }

    const ytSplit = splitYouTubePlaylistInfo(url);
    const switchEl = el("playlistSwitch");
    if (ytSplit.hasPlaylist && ytSplit.videoUrl !== ytSplit.playlistUrl) {
        state.singleVideoUrl = ytSplit.videoUrl;
        state.playlistScopeUrl = ytSplit.playlistUrl;
        switchEl.classList.remove("hidden");
    } else {
        switchEl.classList.add("hidden");
    }
}

function renderFormatOptionRow(fmt, selectedId, onSelect) {
    const row = document.createElement("div");
    row.className = "fmt-row" + (fmt.formatId === selectedId ? " selected" : "");
    row.innerHTML = `
        <div class="fmt-left">
            <div class="fmt-title">${escapeHtml(fmt.title)}</div>
            <div class="fmt-sub">${escapeHtml(fmt.subtitle || fmt.container?.toUpperCase() || "")}</div>
        </div>
        <div class="fmt-right">
            <span class="fmt-size">${escapeHtml(formatBytes(fmt.estimatedBytes))}</span>
            <span class="fmt-radio"></span>
        </div>
    `;
    row.addEventListener("click", () => onSelect(fmt));
    return row;
}

function renderExtractedFormats() {
    const info = state.extractedInfo;
    if (!info) return;

    el("extractResults").classList.remove("hidden");
    const dur = formatDuration(info.durationSec);
    const parts = [info.channelName, dur, info.sourceSite].filter(Boolean);
    el("extractSummary").textContent = parts.join(" • ") || info.title;

    if (!el("customTitleInput").value.trim()) {
        el("customTitleInput").value = info.title || "";
    }

    const playlistBox = el("playlistItemsBox");
    if (info.isPlaylist && Array.isArray(info.playlistEntries) && info.playlistEntries.length > 0) {
        playlistBox.classList.remove("hidden");
        const listEl = el("playlistItemsList");
        listEl.innerHTML = "";
        el("playlistCountLabel").textContent = `Selected ${state.selectedPlaylistIds.size}/${info.playlistEntries.length}`;
        info.playlistEntries.forEach((entry) => {
            const label = document.createElement("label");
            label.className = "playlist-item";
            const checked = state.selectedPlaylistIds.has(entry.id);
            label.innerHTML = `<input type="checkbox" ${checked ? "checked" : ""} /><span>${escapeHtml(entry.title)}</span>`;
            label.querySelector("input").addEventListener("change", (ev) => {
                if (ev.target.checked) state.selectedPlaylistIds.add(entry.id);
                else state.selectedPlaylistIds.delete(entry.id);
                el("playlistCountLabel").textContent = `Selected ${state.selectedPlaylistIds.size}/${info.playlistEntries.length}`;
            });
            listEl.appendChild(label);
        });
    } else {
        playlistBox.classList.add("hidden");
    }

    const selectFmt = (fmt) => {
        state.selectedFormat = fmt;
        renderExtractedFormats();
    };

    const musicList = el("musicFormatsList");
    musicList.innerHTML = "";
    (info.quickMusicFormats || []).forEach((fmt) => {
        musicList.appendChild(renderFormatOptionRow(fmt, state.selectedFormat?.formatId, selectFmt));
    });

    const videoList = el("videoFormatsList");
    videoList.innerHTML = "";
    (info.quickVideoFormats || []).forEach((fmt) => {
        videoList.appendChild(renderFormatOptionRow(fmt, state.selectedFormat?.formatId, selectFmt));
    });

    const moreWrap = el("moreFormatsWrap");
    const allList = el("allFormatsList");
    if (state.showMoreFormats) {
        moreWrap.classList.remove("hidden");
        allList.innerHTML = "";
        (info.allFormats || []).forEach((fmt) => {
            allList.appendChild(renderFormatOptionRow(fmt, state.selectedFormat?.formatId, selectFmt));
        });
        el("toggleMoreFormatsBtn").textContent = "Hide all formats ▴";
    } else {
        moreWrap.classList.add("hidden");
        el("toggleMoreFormatsBtn").textContent = `More formats (${(info.allFormats || []).length} available) ▾`;
    }

    const subRow = el("subtitleRow");
    const subSelect = el("subtitleSelect");
    if (Array.isArray(info.subtitles) && info.subtitles.length > 0 && !info.isPlaylist) {
        subRow.classList.remove("hidden");
        const prev = subSelect.value;
        subSelect.innerHTML = `<option value="">Off</option>`;
        info.subtitles.forEach((s) => {
            const opt = document.createElement("option");
            opt.value = s.languageCode;
            opt.textContent = `${s.languageName}${s.isAutoGenerated ? " (Auto)" : ""}`;
            subSelect.appendChild(opt);
        });
        if (prev) subSelect.value = prev;
    } else {
        subRow.classList.add("hidden");
    }
}

async function runExtraction() {
    const url = getEffectiveUrl();
    if (!isSupportedHttpUrl(url)) {
        showToast("Enter a valid http/https URL");
        return;
    }

    el("extractStateError").classList.add("hidden");
    el("extractResults").classList.add("hidden");
    el("extractStateLoading").classList.remove("hidden");
    el("extractBtn").disabled = true;

    try {
        const cookiesText = await resolveOptionalCookiesText(url);
        const info = await extractFormatsViaDesktop(url, el("pageTitle").textContent, cookiesText);
        state.extractedInfo = info;
        state.selectedFormat =
            info.quickVideoFormats?.[info.quickVideoFormats.length - 1] ||
            info.quickMusicFormats?.[0] ||
            info.allFormats?.[0] ||
            null;
        state.selectedPlaylistIds = new Set((info.playlistEntries || []).map((e) => e.id));
        el("customTitleInput").value = info.title || "";
        updateMediaHeader(info.url || url, info.title, info.thumbnailUrl);
        renderExtractedFormats();
    } catch (err) {
        const errBox = el("extractStateError");
        errBox.textContent = err.message || "Format extraction failed";
        errBox.classList.remove("hidden");
    } finally {
        el("extractStateLoading").classList.add("hidden");
        el("extractBtn").disabled = false;
    }
}

async function loadPageMedia() {
    const tab = state.tab;
    const domItems = [];
    if (tab?.id && isSupportedHttpUrl(tab.url)) {
        const inspected = await sendTabMessage(tab.id, { type: "SNAPTUBE_INSPECT_PAGE" });
        if (inspected?.ok && inspected.page) {
            state.pageInfo = inspected.page;
            if (Array.isArray(inspected.page.mediaItems)) {
                domItems.push(...inspected.page.mediaItems);
            }
        }
    }

    let netItems = [];
    if (tab?.id >= 0) {
        const res = await sendRuntimeMessage({ type: "SNAPTUBE_GET_SNIFFED", tabId: tab.id }).catch(() => null);
        if (res?.ok && Array.isArray(res.items)) {
            netItems = res.items;
        }
    }

    const mergedMap = new Map();
    for (const item of [...netItems, ...domItems]) {
        if (item?.url && !mergedMap.has(item.url)) {
            mergedMap.set(item.url, item);
        }
    }
    state.sniffedItems = Array.from(mergedMap.values());

    const badge = el("mediaCount");
    if (state.sniffedItems.length > 0) {
        badge.textContent = String(state.sniffedItems.length);
        badge.classList.remove("hidden");
    } else {
        badge.classList.add("hidden");
    }

    const listEl = el("mediaList");
    const emptyEl = el("mediaEmpty");
    listEl.innerHTML = "";
    if (state.sniffedItems.length === 0) {
        emptyEl.classList.remove("hidden");
        return;
    }
    emptyEl.classList.add("hidden");

    state.sniffedItems.forEach((item) => {
        const card = document.createElement("div");
        card.className = "item-card";
        card.innerHTML = `
            <div class="item-top">
                <span class="item-title" title="${escapeHtml(item.url)}">${escapeHtml(item.fileName || item.label)}</span>
                <span class="badge">${escapeHtml(item.kind || "Media")}</span>
            </div>
            <div class="item-sub">${escapeHtml(item.label || "")} • ${escapeHtml(item.url)}</div>
            <div class="item-actions">
                <button class="mini-btn accent" data-act="sheet">Choose Format</button>
                <button class="mini-btn" data-act="dl">Quick Download</button>
                <button class="mini-btn" data-act="mp3">MP3</button>
                <button class="mini-btn" data-act="play">Play</button>
            </div>
        `;
        card.addEventListener("click", async (ev) => {
            const btn = ev.target.closest("[data-act]");
            if (!btn) return;
            const act = btn.getAttribute("data-act");
            const referer = state.tab?.url || "";
            try {
                if (act === "sheet") {
                    await shareToDesktop({ url: item.url, title: item.fileName || item.label, mode: "sheet", referer });
                    showToast("Opened in Snaptube Format Sheet ✓");
                } else if (act === "dl") {
                    await downloadViaDesktop({
                        url: item.url,
                        title: item.fileName || item.label,
                        preset: "direct",
                        referer
                    });
                    showToast("Queued direct stream ✓");
                } else if (act === "mp3") {
                    await downloadViaDesktop({
                        url: item.url,
                        title: item.fileName || item.label,
                        preset: "classic_mp3",
                        referer
                    });
                    showToast("Queued Classic MP3 ✓");
                } else if (act === "play") {
                    await playInDesktop({ url: item.url, title: item.fileName || item.label, audioOnly: item.kind === "Audio" });
                    showToast("Playing in Snaptube ▶");
                }
                refreshConnectionStatus();
            } catch (err) {
                showToast(err.message || "Action failed");
            }
        });
        listEl.appendChild(card);
    });
}

async function refreshQueueTab() {
    const listEl = el("queueList");
    const offlineEl = el("queueOffline");
    const emptyEl = el("queueEmpty");

    try {
        const res = await fetchTasksFromDesktop();
        offlineEl.classList.add("hidden");
        const tasks = res?.tasks || [];
        const badge = el("queueCount");
        if (res.activeCount > 0) {
            badge.textContent = String(res.activeCount);
            badge.classList.remove("hidden");
        } else {
            badge.classList.add("hidden");
        }

        listEl.innerHTML = "";
        if (tasks.length === 0) {
            emptyEl.classList.remove("hidden");
            return;
        }
        emptyEl.classList.add("hidden");

        tasks.slice(0, 20).forEach((task) => {
            const card = document.createElement("div");
            card.className = "item-card";
            const pct = Math.round((task.progress || 0) * 100);
            const statusClass =
                task.status === "COMPLETED" ? "completed" : task.status === "FAILED" ? "failed" : "";
            const isActive = ["QUEUED", "EXTRACTING", "DOWNLOADING", "PROCESSING"].includes(task.status);
            const subParts = [task.formatLabel];
            if (task.totalBytes > 0) subParts.push(formatBytes(task.totalBytes));
            if (task.speedText) subParts.push(task.speedText);
            if (task.etaText) subParts.push(`ETA ${task.etaText}`);
            if (task.errorMessage) subParts.push(task.errorMessage);

            let buttonsHtml = "";
            if (isActive) {
                buttonsHtml += `<button class="mini-btn" data-qact="pause">Pause</button>`;
            } else if (task.status === "PAUSED" || task.status === "FAILED") {
                buttonsHtml += `<button class="mini-btn accent" data-qact="resume">${task.status === "FAILED" ? "Retry" : "Resume"}</button>`;
            } else if (task.status === "COMPLETED") {
                buttonsHtml += `<button class="mini-btn accent" data-qact="play">Play</button>`;
                buttonsHtml += `<button class="mini-btn" data-qact="open_folder">Open Folder</button>`;
            }
            buttonsHtml += `<button class="mini-btn" data-qact="trash">Remove</button>`;

            card.innerHTML = `
                <div class="item-top">
                    <span class="item-title" title="${escapeHtml(task.title)}">${escapeHtml(task.title)}</span>
                    <span class="badge ${statusClass}">${escapeHtml(task.status)}</span>
                </div>
                <div class="item-sub">${escapeHtml(subParts.filter(Boolean).join(" • "))}</div>
                ${task.status !== "COMPLETED" ? `<div class="progress-bar"><div class="progress-fill" style="width:${pct}%"></div></div>` : ""}
                <div class="item-actions">${buttonsHtml}</div>
            `;

            card.addEventListener("click", async (ev) => {
                const btn = ev.target.closest("[data-qact]");
                if (!btn) return;
                const action = btn.getAttribute("data-qact");
                try {
                    await performTaskAction(task.id, action);
                    await refreshQueueTab();
                } catch (err) {
                    showToast(err.message || "Task action failed");
                }
            });

            listEl.appendChild(card);
        });
    } catch {
        listEl.innerHTML = "";
        emptyEl.classList.add("hidden");
        offlineEl.classList.remove("hidden");
    }
}

function escapeHtml(text) {
    return String(text ?? "")
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;");
}

function switchTab(tabName) {
    document.querySelectorAll(".tab").forEach((t) => t.classList.toggle("active", t.dataset.tab === tabName));
    document.querySelectorAll(".panel").forEach((p) => p.classList.toggle("active", p.id === `tab-${tabName}`));

    clearInterval(state.queueTimer);
    if (tabName === "queue") {
        refreshQueueTab();
        state.queueTimer = setInterval(refreshQueueTab, 1200);
    } else if (tabName === "media") {
        loadPageMedia();
    }
}

async function init() {
    const settings = await getSettings();
    applyTheme(settings.themeMode);

    document.querySelectorAll(".tab").forEach((btn) => {
        btn.addEventListener("click", () => switchTab(btn.dataset.tab));
    });

    el("optionsBtn").addEventListener("click", () => {
        ext.runtime.openOptionsPage();
    });

    el("statusBtn").addEventListener("click", async () => {
        if (state.bridgeOnline) {
            await focusDesktopApp().catch(() => {});
            showToast("Focused Snaptube Desktop");
        } else {
            showToast("Launching Snaptube Desktop...");
            const conn = await ensureDesktopBridgeOnline();
            if (conn) {
                await refreshConnectionStatus();
                showToast("Snaptube Desktop Connected ✓");
            } else {
                await openProtocolUrl("snaptube://focus");
                setTimeout(refreshConnectionStatus, 1800);
            }
        }
    });

    el("scopeVideoBtn").addEventListener("click", () => {
        state.usePlaylistScope = false;
        el("scopeVideoBtn").classList.add("active");
        el("scopePlaylistBtn").classList.remove("active");
        if (state.singleVideoUrl) el("urlInput").value = state.singleVideoUrl;
    });

    el("scopePlaylistBtn").addEventListener("click", () => {
        state.usePlaylistScope = true;
        el("scopePlaylistBtn").classList.add("active");
        el("scopeVideoBtn").classList.remove("active");
        if (state.playlistScopeUrl) el("urlInput").value = state.playlistScopeUrl;
    });

    el("urlInput").addEventListener("input", () => {
        const u = getEffectiveUrl();
        updateMediaHeader(u, el("pageTitle").textContent);
    });

    el("shareSheetBtn").addEventListener("click", async () => {
        const url = getEffectiveUrl();
        if (!isSupportedHttpUrl(url)) {
            showToast("Enter a valid http/https URL");
            return;
        }
        try {
            const cookiesText = await resolveOptionalCookiesText(url);
            const res = await shareToDesktop({
                url,
                title: el("pageTitle").textContent,
                mode: "sheet",
                referer: state.tab?.url || "",
                cookiesText
            });
            showToast(res?.viaProtocol ? "Sent via snaptube:// ✓" : "Opened Format Sheet in Snaptube ✓");
            refreshConnectionStatus();
        } catch (err) {
            showToast(err.message || "Could not reach Snaptube Desktop");
        }
    });

    document.querySelectorAll(".quick-btn[data-preset]").forEach((btn) => {
        btn.addEventListener("click", async () => {
            const url = getEffectiveUrl();
            if (!isSupportedHttpUrl(url)) {
                showToast("Enter a valid http/https URL");
                return;
            }
            const preset = btn.getAttribute("data-preset");
            try {
                const cookiesText = await resolveOptionalCookiesText(url);
                await downloadViaDesktop({
                    url,
                    title: el("pageTitle").textContent,
                    preset,
                    privateToVault: el("vaultToggle").checked,
                    referer: state.tab?.url || "",
                    cookiesText
                });
                showToast(`Queued ${preset.toUpperCase()} in Snaptube ✓`);
                refreshConnectionStatus();
            } catch (err) {
                showToast(err.message || "Download failed");
            }
        });
    });

    el("playAppBtn").addEventListener("click", async () => {
        const url = getEffectiveUrl();
        if (!isSupportedHttpUrl(url)) {
            showToast("Enter a valid http/https URL");
            return;
        }
        try {
            await playInDesktop({
                url,
                title: el("pageTitle").textContent,
                audioOnly: false
            });
            showToast("Opening player in Snaptube ▶");
        } catch (err) {
            showToast(err.message || "Unable to open player");
        }
    });

    el("extractBtn").addEventListener("click", runExtraction);

    el("syncCookiesBtn").addEventListener("click", async () => {
        const url = getEffectiveUrl();
        if (!isSupportedHttpUrl(url)) {
            showToast("Open a valid website first");
            return;
        }
        try {
            const cookies = await getCookiesForUrl(url);
            if (!cookies.length) {
                showToast("No cookies found for this site");
                return;
            }
            const netscape = cookiesToNetscapeText(cookies);
            await syncCookiesToDesktop(netscape, true);
            showToast(`Synced ${cookies.length} cookies to Snaptube ✓`);
        } catch (err) {
            showToast(err.message || "Cookie sync failed");
        }
    });

    el("toggleMoreFormatsBtn").addEventListener("click", () => {
        state.showMoreFormats = !state.showMoreFormats;
        renderExtractedFormats();
    });

    el("toggleAllPlaylistBtn").addEventListener("click", () => {
        const entries = state.extractedInfo?.playlistEntries || [];
        if (state.selectedPlaylistIds.size === entries.length) {
            state.selectedPlaylistIds.clear();
            el("toggleAllPlaylistBtn").textContent = "Select all";
        } else {
            entries.forEach((e) => state.selectedPlaylistIds.add(e.id));
            el("toggleAllPlaylistBtn").textContent = "Unselect all";
        }
        renderExtractedFormats();
    });

    el("downloadSelectedBtn").addEventListener("click", async () => {
        const info = state.extractedInfo;
        const fmt = state.selectedFormat;
        if (!info || !fmt) return;
        const privateToVault = el("vaultToggle").checked;
        const customTitle = el("customTitleInput").value.trim();
        const subtitleLang = el("subtitleSelect").value || null;
        const cookiesText = await resolveOptionalCookiesText(info.url);

        try {
            if (info.isPlaylist && info.playlistEntries?.length > 0) {
                const chosen = info.playlistEntries.filter((e) => state.selectedPlaylistIds.has(e.id));
                if (!chosen.length) {
                    showToast("Select at least one playlist item");
                    return;
                }
                await downloadViaDesktop({
                    playlistItems: chosen,
                    format: fmt,
                    privateToVault,
                    referer: state.tab?.url || "",
                    cookiesText
                });
                showToast(`Queued ${chosen.length} playlist items ✓`);
            } else {
                await downloadViaDesktop({
                    media: info,
                    format: fmt,
                    customTitle: customTitle || info.title,
                    subtitleLang,
                    privateToVault,
                    referer: state.tab?.url || "",
                    cookiesText
                });
                showToast(`Queued ${fmt.title} ✓`);
            }
            refreshConnectionStatus();
            switchTab("queue");
        } catch (err) {
            showToast(err.message || "Failed to queue download");
        }
    });

    el("refreshMediaBtn").addEventListener("click", loadPageMedia);
    el("openAppQueueBtn").addEventListener("click", () => {
        focusDesktopApp().catch(() => openProtocolUrl("snaptube://focus"));
    });

    state.tab = await getActiveTab();
    const initialUrl = isSupportedHttpUrl(state.tab?.url) ? state.tab.url : "";
    el("urlInput").value = initialUrl;

    await loadPageMedia();
    const displayUrl = state.pageInfo?.url || initialUrl;
    const displayTitle = state.pageInfo?.title || state.tab?.title || "";
    const displayThumb = state.pageInfo?.thumbnail || "";
    updateMediaHeader(displayUrl, displayTitle, displayThumb);

    const conn = await refreshConnectionStatus();
    if (conn?.health?.ok && settings.autoExtractPopup && isSupportedMediaSite(displayUrl)) {
        runExtraction();
    }
}

init();
