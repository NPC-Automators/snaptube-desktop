export const ext = globalThis.browser ?? globalThis.chrome;

export const DEFAULT_SETTINGS = {
    bridgePort: 17420,
    autoExtractPopup: true,
    showFloatingButton: true,
    fabOpacity: 100, // floating button opacity, percent 20-100 (see shared/fab-logic.js)
    defaultQuickPreset: "720p",
    themeMode: "auto", // "auto" | "dark" | "light"
    hiddenHosts: []
};

export async function getSettings() {
    try {
        const stored = await ext.storage.local.get("snaptubeSettings");
        return { ...DEFAULT_SETTINGS, ...(stored?.snaptubeSettings || {}) };
    } catch {
        return { ...DEFAULT_SETTINGS };
    }
}

export async function saveSettings(patch) {
    const current = await getSettings();
    const updated = { ...current, ...patch };
    await ext.storage.local.set({ snaptubeSettings: updated });
    return updated;
}

export async function getActiveTab() {
    const tabs = await ext.tabs.query({ active: true, currentWindow: true });
    return tabs?.[0] || null;
}

export function sendRuntimeMessage(message) {
    return new Promise((resolve, reject) => {
        try {
            const maybePromise = ext.runtime.sendMessage(message, (res) => {
                const err = ext.runtime?.lastError;
                if (err) reject(new Error(err.message));
                else resolve(res);
            });
            if (maybePromise && typeof maybePromise.then === "function") {
                maybePromise.then(resolve, reject);
            }
        } catch (err) {
            reject(err);
        }
    });
}

export function sendTabMessage(tabId, message) {
    return new Promise((resolve) => {
        if (!tabId) {
            resolve(null);
            return;
        }
        try {
            const maybePromise = ext.tabs.sendMessage(tabId, message, (res) => {
                if (ext.runtime?.lastError) resolve(null);
                else resolve(res ?? null);
            });
            if (maybePromise && typeof maybePromise.then === "function") {
                maybePromise.then((r) => resolve(r ?? null), () => resolve(null));
            }
        } catch {
            resolve(null);
        }
    });
}

export function sendNativeMessage(hostName, message) {
    return new Promise((resolve, reject) => {
        if (!ext.runtime?.sendNativeMessage) {
            reject(new Error("Native messaging API unavailable"));
            return;
        }
        try {
            const maybePromise = ext.runtime.sendNativeMessage(hostName, message, (res) => {
                const err = ext.runtime?.lastError;
                if (err) reject(new Error(err.message));
                else resolve(res);
            });
            if (maybePromise && typeof maybePromise.then === "function") {
                maybePromise.then(resolve, reject);
            }
        } catch (err) {
            reject(err);
        }
    });
}

export async function getCookiesForUrl(url) {
    if (!url || !/^https?:\/\//i.test(url) || !ext.cookies?.getAll) {
        return [];
    }
    try {
        const list = await ext.cookies.getAll({ url });
        return Array.isArray(list) ? list : [];
    } catch {
        return [];
    }
}

export async function openProtocolUrl(deepLinkUrl) {
    try {
        const created = await ext.tabs.create({ url: deepLinkUrl, active: false });
        if (created?.id) {
            setTimeout(() => {
                try {
                    const p = ext.tabs.remove(created.id);
                    if (p && typeof p.catch === "function") p.catch(() => {});
                } catch {
                    // Ignore already closed tab
                }
            }, 1800);
        }
        return true;
    } catch {
        return false;
    }
}

export function showBrowserNotification(title, message) {
    if (!ext.notifications?.create) return;
    try {
        ext.notifications.create({
            type: "basic",
            iconUrl: ext.runtime.getURL("icons/icon128.png"),
            title,
            message
        });
    } catch {
        // Ignore optional notification failure
    }
}
