import { getSettings, openProtocolUrl, sendNativeMessage } from "./browser-api.js";
import { buildDeepLinkUrl } from "./media-utils.js";

export const NATIVE_HOST_NAME = "com.snaptube.desktop";
const FALLBACK_PORT_OFFSET_MAX = 5;

async function fetchJsonWithTimeout(url, options = {}, timeoutMs = 1500) {
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), timeoutMs);
    try {
        const resp = await fetch(url, {
            ...options,
            signal: controller.signal,
            headers: {
                "X-Snaptube-Client": "browser-extension",
                ...(options.body ? { "Content-Type": "application/json" } : {}),
                ...(options.headers || {})
            }
        });
        const text = await resp.text();
        let data = null;
        try {
            data = text ? JSON.parse(text) : {};
        } catch {
            data = { ok: false, error: text || `HTTP ${resp.status}` };
        }
        if (!resp.ok) {
            throw new Error(data?.error || `HTTP ${resp.status}`);
        }
        return data;
    } finally {
        clearTimeout(timer);
    }
}

export async function findActiveBridgePort() {
    const settings = await getSettings();
    const basePort = Number(settings.bridgePort) || 17420;
    const ports = [basePort];
    for (let i = 1; i <= FALLBACK_PORT_OFFSET_MAX; i++) {
        if (basePort + i !== basePort) ports.push(basePort + i);
    }
    if (!ports.includes(17420)) ports.push(17420);

    for (const port of ports) {
        try {
            const health = await fetchJsonWithTimeout(`http://127.0.0.1:${port}/api/health`, { method: "GET" }, 550);
            if (health?.ok) {
                return { port, health };
            }
        } catch {
            // Try next port
        }
    }
    return null;
}

export async function ensureDesktopBridgeOnline() {
    const live = await findActiveBridgePort();
    if (live) return { ...live, autoLaunched: false };

    // Try launching Snaptube Desktop silently via Native Messaging Host
    try {
        const res = await sendNativeMessage(NATIVE_HOST_NAME, { action: "launch", payload: {} });
        if (res?.ok) {
            const port = Number(res.port) || 17420;
            const health = await fetchJsonWithTimeout(`http://127.0.0.1:${port}/api/health`, { method: "GET" }, 2000);
            return { port, health, autoLaunched: true };
        }
    } catch {
        // Native host might not be installed yet; caller can handle snaptube:// fallback
    }
    return null;
}

export async function requestBridge(path, method = "GET", payload = null, timeoutMs = 4000, autoLaunch = true) {
    let conn = await findActiveBridgePort();
    if (!conn && autoLaunch) {
        conn = await ensureDesktopBridgeOnline();
    }
    if (!conn) {
        const err = new Error("Snaptube Desktop is offline");
        err.code = "DESKTOP_OFFLINE";
        throw err;
    }
    return fetchJsonWithTimeout(
        `http://127.0.0.1:${conn.port}${path}`,
        {
            method,
            ...(payload !== null ? { body: JSON.stringify(payload) } : {})
        },
        timeoutMs
    );
}

export async function shareToDesktop(payload) {
    try {
        return await requestBridge("/api/share", "POST", payload, 5000, true);
    } catch (err) {
        if (err.code === "DESKTOP_OFFLINE") {
            const deepLink = buildDeepLinkUrl("share", {
                url: payload.url,
                title: payload.title || "",
                mode: payload.mode || "sheet",
                vault: payload.privateToVault ? "1" : "",
                referer: payload.referer || ""
            });
            const opened = await openProtocolUrl(deepLink);
            if (opened) {
                return {
                    ok: true,
                    viaProtocol: true,
                    action: payload.mode || "sheet",
                    message: "Sent via snaptube:// protocol handler"
                };
            }
        }
        throw err;
    }
}

export async function playInDesktop(payload) {
    try {
        return await requestBridge("/api/play", "POST", payload, 5000, true);
    } catch (err) {
        if (err.code === "DESKTOP_OFFLINE") {
            const deepLink = buildDeepLinkUrl("play", {
                url: payload.url,
                title: payload.title || "",
                audioOnly: payload.audioOnly ? "1" : "0"
            });
            const opened = await openProtocolUrl(deepLink);
            if (opened) {
                return { ok: true, viaProtocol: true, action: "play", message: "Launched Snaptube player" };
            }
        }
        throw err;
    }
}

export async function extractFormatsViaDesktop(url, title = "", cookiesText = "") {
    return requestBridge("/api/extract", "POST", { url, title, cookiesText }, 45000, true);
}

export async function downloadViaDesktop(payload) {
    try {
        return await requestBridge("/api/download", "POST", payload, 8000, true);
    } catch (err) {
        if (err.code === "DESKTOP_OFFLINE" && payload.url) {
            const deepLink = buildDeepLinkUrl("download", {
                url: payload.url,
                title: payload.title || "",
                preset: payload.preset || "720p",
                vault: payload.privateToVault ? "1" : "",
                referer: payload.referer || ""
            });
            const opened = await openProtocolUrl(deepLink);
            if (opened) {
                return { ok: true, viaProtocol: true, action: "download", message: "Queued via snaptube:// handler" };
            }
        }
        throw err;
    }
}

export async function fetchTasksFromDesktop() {
    return requestBridge("/api/tasks", "GET", null, 2500, false);
}

export async function performTaskAction(taskId, action) {
    return requestBridge("/api/tasks/action", "POST", { taskId, action }, 4000, false);
}

export async function focusDesktopApp() {
    return requestBridge("/api/focus", "POST", {}, 2500, true);
}

export async function syncCookiesToDesktop(cookiesText, setAsDefault = true) {
    return requestBridge("/api/cookies", "POST", { cookiesText, setAsDefault }, 4000, true);
}
