import { ext, getSettings, saveSettings, sendNativeMessage } from "./shared/browser-api.js";
import { findActiveBridgePort, NATIVE_HOST_NAME } from "./shared/bridge-client.js";

const el = (id) => document.getElementById(id);

function renderHiddenHosts(hiddenHosts) {
    const wrap = el("hiddenSitesWrap");
    wrap.innerHTML = "";
    if (!Array.isArray(hiddenHosts) || hiddenHosts.length === 0) {
        wrap.innerHTML = `<span class="diag">No hidden sites.</span>`;
        return;
    }
    hiddenHosts.forEach((host) => {
        const chip = document.createElement("span");
        chip.className = "chip";
        chip.innerHTML = `<span>${host}</span><button title="Restore">✕</button>`;
        chip.querySelector("button").addEventListener("click", async () => {
            const cur = await getSettings();
            const next = (cur.hiddenHosts || []).filter((h) => h !== host);
            await saveSettings({ hiddenHosts: next });
            renderHiddenHosts(next);
        });
        wrap.appendChild(chip);
    });
}

function normalizeOpacity(value) {
    const logic = globalThis.SnaptubeFabLogic;
    if (logic) return logic.normalizeFabOpacity(value);
    const n = Number(value);
    if (!Number.isFinite(n)) return 100;
    return Math.min(100, Math.max(20, Math.round(n)));
}

function setOpacityPreview(pct) {
    el("fabOpacityPreview").style.opacity = String(pct / 100);
}

async function init() {
    const s = await getSettings();
    el("bridgePortInput").value = s.bridgePort;
    el("autoExtractChk").checked = Boolean(s.autoExtractPopup);
    el("floatingBtnChk").checked = s.showFloatingButton !== false;
    el("themeSelect").value = s.themeMode || "auto";
    renderHiddenHosts(s.hiddenHosts || []);

    const initialOpacity = normalizeOpacity(s.fabOpacity);
    el("fabOpacityRange").value = initialOpacity;
    el("fabOpacityNumber").value = initialOpacity;
    setOpacityPreview(initialOpacity);
    el("fabOpacityRange").addEventListener("input", () => {
        const pct = normalizeOpacity(el("fabOpacityRange").value);
        el("fabOpacityNumber").value = pct;
        setOpacityPreview(pct);
    });
    el("fabOpacityNumber").addEventListener("input", () => {
        const pct = normalizeOpacity(el("fabOpacityNumber").value);
        el("fabOpacityRange").value = pct;
        setOpacityPreview(pct);
    });
    el("fabOpacityNumber").addEventListener("change", () => {
        el("fabOpacityNumber").value = normalizeOpacity(el("fabOpacityNumber").value);
    });

    el("extIdInfo").innerHTML = `Runtime Extension ID: <code>${ext.runtime.id}</code>`;

    el("saveBtn").addEventListener("click", async () => {
        const port = Number(el("bridgePortInput").value) || 17420;
        const updated = await saveSettings({
            bridgePort: port,
            autoExtractPopup: el("autoExtractChk").checked,
            showFloatingButton: el("floatingBtnChk").checked,
            fabOpacity: normalizeOpacity(el("fabOpacityNumber").value),
            themeMode: el("themeSelect").value
        });
        const tabs = await ext.tabs.query({}).catch(() => []);
        for (const tab of tabs) {
            if (tab.id) {
                ext.tabs.sendMessage(tab.id, { type: "SNAPTUBE_SETTINGS_UPDATED" }).catch?.(() => {});
            }
        }
        el("saveStatus").textContent = `Saved (Port ${updated.bridgePort})`;
        setTimeout(() => { el("saveStatus").textContent = ""; }, 2000);
    });

    el("testBridgeBtn").addEventListener("click", async () => {
        const diag = el("diagResult");
        diag.textContent = "Checking 127.0.0.1 bridge...";
        const conn = await findActiveBridgePort();
        if (conn?.health?.ok) {
            diag.innerHTML = `<span class="ok">Connected</span> on port <code>${conn.port}</code> • yt-dlp: ${conn.health.ytDlpAvailable ? "ready" : "missing"} • FFmpeg: ${conn.health.ffmpegAvailable ? "ready" : "missing"}`;
        } else {
            diag.innerHTML = `<span class="err">Offline</span> — Snaptube Desktop is not currently running on port ${el("bridgePortInput").value}.`;
        }
    });

    el("testNativeBtn").addEventListener("click", async () => {
        const diag = el("diagResult");
        diag.textContent = "Pinging native host com.snaptube.desktop...";
        try {
            const res = await sendNativeMessage(NATIVE_HOST_NAME, { action: "ping", payload: {} });
            if (res?.ok) {
                diag.innerHTML = `<span class="ok">Native Host Ready</span> • Desktop currently ${res.alive ? `running on port ${res.port}` : "closed (will auto-launch on share)"}`;
            } else {
                diag.innerHTML = `<span class="err">Native Host Error:</span> ${res?.error || "Unknown error"}`;
            }
        } catch (err) {
            diag.innerHTML = `<span class="err">Not installed for this browser/ID:</span> ${err.message}. Run "Install Native Bridge" inside Snaptube Desktop -> Settings -> Browser Extension.`;
        }
    });
}

init();
