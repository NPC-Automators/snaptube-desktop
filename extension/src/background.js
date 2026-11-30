import {
    ext,
    getActiveTab,
    getSettings,
    showBrowserNotification
} from "./shared/browser-api.js";
import {
    downloadViaDesktop,
    findActiveBridgePort,
    playInDesktop,
    shareToDesktop
} from "./shared/bridge-client.js";
import {
    detectPlatform,
    isAdBlockedUrl,
    isSupportedHttpUrl
} from "./shared/media-utils.js";

const sniffedByTab = new Map();

const MEDIA_EXT_RE = /\.(mp4|webm|m3u8|mpd|mp3|m4a|aac|ogg|mov)(?:$|[?#])/i;
const FRAGMENT_RE = /\.(ts|m4s|key|vtt|srt|jpg|jpeg|png|webp|gif|svg|woff2?)(?:$|[?#])/i;
const MEDIA_MIME_PREFIXES = [
    "video/",
    "audio/",
    "application/vnd.apple.mpegurl",
    "application/x-mpegurl",
    "application/dash+xml"
];

function getTabSniffedMap(tabId) {
    if (!sniffedByTab.has(tabId)) {
        sniffedByTab.set(tabId, new Map());
    }
    return sniffedByTab.get(tabId);
}

function recordSniffedMedia(tabId, url, kind, sourceLabel, mime = "") {
    if (tabId < 0 || !isSupportedHttpUrl(url)) return;
    if (isAdBlockedUrl(url) || FRAGMENT_RE.test(url)) return;
    // Skip tiny chunked range requests on videoplayback CDN URLs to avoid flooding the list
    if (url.includes("googlevideo.com/videoplayback")) return;

    const tabMap = getTabSniffedMap(tabId);
    if (tabMap.has(url)) return;
    if (tabMap.size >= 30) {
        const oldestKey = tabMap.keys().next().value;
        if (oldestKey) tabMap.delete(oldestKey);
    }

    const cleanName = url.split("?")[0].split("#")[0].split("/").pop() || "Media Stream";
    tabMap.set(url, {
        url,
        kind,
        label: sourceLabel,
        mime,
        fileName: decodeSafe(cleanName).slice(0, 72),
        detectedAt: Date.now()
    });
}

function decodeSafe(s) {
    try {
        return decodeURIComponent(s);
    } catch {
        return s;
    }
}

function flashBadge(text, color = "#FFCD22", tabId = undefined) {
    if (!ext.action?.setBadgeText) return;
    try {
        ext.action.setBadgeBackgroundColor({ color });
        ext.action.setBadgeText({ text, ...(tabId !== undefined ? { tabId } : {}) });
        setTimeout(() => {
            refreshBadgeCount().catch(() => {});
        }, 2500);
    } catch {
        // Ignore badge error
    }
}

async function refreshBadgeCount() {
    if (!ext.action?.setBadgeText) return;
    try {
        const conn = await findActiveBridgePort();
        const activeCount = conn?.health?.activeDownloads || 0;
        if (activeCount > 0) {
            ext.action.setBadgeBackgroundColor({ color: "#FFCD22" });
            ext.action.setBadgeText({ text: String(Math.min(activeCount, 99)) });
        } else {
            ext.action.setBadgeText({ text: "" });
        }
    } catch {
        ext.action.setBadgeText({ text: "" });
    }
}

function setupContextMenus() {
    if (!ext.contextMenus) return;
    try {
        ext.contextMenus.removeAll(() => {
            const items = [
                {
                    id: "snaptube_share_page",
                    title: "Share page to Snaptube (Choose Format)",
                    contexts: ["page"]
                },
                {
                    id: "snaptube_quick_mp3",
                    title: "Quick Download Classic MP3 (Snaptube)",
                    contexts: ["page", "link", "video", "audio"]
                },
                {
                    id: "snaptube_quick_720p",
                    title: "Quick Download 720p HD (Snaptube)",
                    contexts: ["page", "link", "video"]
                },
                {
                    id: "snaptube_share_link",
                    title: "Share link to Snaptube",
                    contexts: ["link"]
                },
                {
                    id: "snaptube_share_media",
                    title: "Download video/audio with Snaptube",
                    contexts: ["video", "audio"]
                },
                {
                    id: "snaptube_share_selection",
                    title: "Open selected URL in Snaptube",
                    contexts: ["selection"]
                }
            ];
            for (const item of items) {
                ext.contextMenus.create(item, () => {
                    void ext.runtime?.lastError;
                });
            }
        });
    } catch {
        // Ignore context menu setup error
    }
}

async function handleShareAction({ url, title = "", mode = "sheet", referer = "", tabId = undefined }) {
    if (!isSupportedHttpUrl(url)) {
        throw new Error("Only http:// and https:// URLs can be shared to Snaptube");
    }
    const res = await shareToDesktop({
        url,
        title,
        mode,
        referer
    });
    flashBadge("✓", "#33C585", tabId);
    return res;
}

if (ext.runtime?.onInstalled) {
    ext.runtime.onInstalled.addListener(() => {
        setupContextMenus();
        refreshBadgeCount().catch(() => {});
    });
}

if (ext.runtime?.onStartup) {
    ext.runtime.onStartup.addListener(() => {
        setupContextMenus();
        refreshBadgeCount().catch(() => {});
    });
}

// Ensure menus exist even when service worker wakes cold
setupContextMenus();

if (ext.contextMenus?.onClicked) {
    ext.contextMenus.onClicked.addListener(async (info, tab) => {
        const targetUrl =
            info.menuItemId === "snaptube_share_selection"
                ? (info.selectionText || "").trim()
                : info.srcUrl || info.linkUrl || info.pageUrl || tab?.url || "";

        if (!isSupportedHttpUrl(targetUrl)) {
            showBrowserNotification("Snaptube Desktop", "No valid media URL found to share.");
            return;
        }

        let mode = "sheet";
        if (info.menuItemId === "snaptube_quick_mp3") mode = "quick_mp3";
        if (info.menuItemId === "snaptube_quick_720p") mode = "quick_720p";

        try {
            await handleShareAction({
                url: targetUrl,
                title: tab?.title || "",
                mode,
                referer: tab?.url || "",
                tabId: tab?.id
            });
            if (mode !== "sheet") {
                const label = mode === "quick_mp3" ? "Classic MP3" : "720p HD";
                showBrowserNotification("Snaptube Desktop", `Queued ${label}: ${tab?.title || targetUrl}`);
            }
        } catch (err) {
            flashBadge("!", "#FF4D4F", tab?.id);
            showBrowserNotification("Snaptube Desktop", err.message || "Could not reach Snaptube Desktop.");
        }
    });
}

if (ext.commands?.onCommand) {
    ext.commands.onCommand.addListener(async (command) => {
        const tab = await getActiveTab();
        if (!tab || !isSupportedHttpUrl(tab.url)) return;
        const mode = command === "quick-download-mp3" ? "quick_mp3" : "sheet";
        try {
            await handleShareAction({
                url: tab.url,
                title: tab.title || "",
                mode,
                referer: tab.url,
                tabId: tab.id
            });
            if (mode === "quick_mp3") {
                showBrowserNotification("Snaptube Desktop", `Queued Classic MP3: ${tab.title || tab.url}`);
            }
        } catch (err) {
            flashBadge("!", "#FF4D4F", tab.id);
            showBrowserNotification("Snaptube Desktop", err.message || "Launch Snaptube Desktop first.");
        }
    });
}

if (ext.webRequest?.onBeforeRequest) {
    ext.webRequest.onBeforeRequest.addListener(
        (details) => {
            if (details.tabId < 0 || !details.url) return;
            if (MEDIA_EXT_RE.test(details.url)) {
                const lower = details.url.toLowerCase();
                const kind = lower.includes(".mp3") || lower.includes(".m4a") || lower.includes(".aac") || lower.includes(".ogg")
                    ? "Audio"
                    : lower.includes(".m3u8") || lower.includes(".mpd")
                        ? "Stream"
                        : "Video";
                recordSniffedMedia(details.tabId, details.url, kind, "Network Request");
            }
        },
        { urls: ["http://*/*", "https://*/*"] }
    );
}

if (ext.webRequest?.onHeadersReceived) {
    ext.webRequest.onHeadersReceived.addListener(
        (details) => {
            if (details.tabId < 0 || !details.responseHeaders) return;
            const ctHeader = details.responseHeaders.find(
                (h) => h.name && h.name.toLowerCase() === "content-type"
            );
            const mime = (ctHeader?.value || "").toLowerCase().split(";")[0].trim();
            if (!mime) return;
            if (MEDIA_MIME_PREFIXES.some((prefix) => mime.startsWith(prefix))) {
                const kind = mime.startsWith("audio/")
                    ? "Audio"
                    : mime.includes("mpegurl") || mime.includes("dash")
                        ? "Stream"
                        : "Video";
                recordSniffedMedia(details.tabId, details.url, kind, "Media Response", mime);
            }
        },
        { urls: ["http://*/*", "https://*/*"] },
        ["responseHeaders"]
    );
}

if (ext.tabs?.onRemoved) {
    ext.tabs.onRemoved.addListener((tabId) => {
        sniffedByTab.delete(tabId);
    });
}

if (ext.tabs?.onUpdated) {
    ext.tabs.onUpdated.addListener((tabId, changeInfo) => {
        if (changeInfo.url) {
            sniffedByTab.delete(tabId);
        }
    });
}

ext.runtime.onMessage.addListener((message, sender, sendResponse) => {
    const run = async () => {
        switch (message?.type) {
            case "SNAPTUBE_SHARE": {
                const tabId = message.tabId ?? sender?.tab?.id;
                const url = message.url || sender?.tab?.url || "";
                const title = message.title || sender?.tab?.title || "";
                const mode = message.mode || "sheet";
                const referer = message.referer || sender?.tab?.url || "";
                return await handleShareAction({ url, title, mode, referer, tabId });
            }

            case "SNAPTUBE_DOWNLOAD": {
                const res = await downloadViaDesktop(message.payload);
                flashBadge("✓", "#33C585", sender?.tab?.id);
                return res;
            }

            case "SNAPTUBE_PLAY": {
                const res = await playInDesktop(message.payload);
                flashBadge("▶", "#FFCD22", sender?.tab?.id);
                return res;
            }

            case "SNAPTUBE_GET_SNIFFED": {
                const tabId = message.tabId;
                const entries = tabId >= 0 ? Array.from(getTabSniffedMap(tabId).values()) : [];
                return { ok: true, items: entries };
            }

            case "SNAPTUBE_CLEAR_SNIFFED": {
                if (message.tabId >= 0) sniffedByTab.delete(message.tabId);
                return { ok: true };
            }

            case "SNAPTUBE_GET_CONTEXT": {
                const settings = await getSettings();
                const tab = sender?.tab;
                return {
                    ok: true,
                    settings,
                    platform: detectPlatform(tab?.url || "")
                };
            }

            case "SNAPTUBE_REFRESH_BADGE": {
                await refreshBadgeCount();
                return { ok: true };
            }

            default:
                return { ok: false, error: "Unknown message type" };
        }
    };

    run()
        .then((res) => sendResponse(res))
        .catch((err) => sendResponse({ ok: false, error: err?.message || String(err) }));
    return true;
});
