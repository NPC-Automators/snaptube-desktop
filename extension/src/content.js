(() => {
    if (globalThis.__snaptubeContentInjected) return;
    globalThis.__snaptubeContentInjected = true;

    const ext = globalThis.browser ?? globalThis.chrome;
    const SUPPORTED_HOSTS = [
        "youtube.com",
        "youtu.be",
        "instagram.com",
        "tiktok.com",
        "facebook.com",
        "fb.watch",
        "x.com",
        "twitter.com",
        "vimeo.com",
        "dailymotion.com",
        "soundcloud.com",
        "twitch.tv",
        "reddit.com",
        "bilibili.com",
        "pinterest.com",
        "ok.ru",
        "bandcamp.com",
        "rumble.com",
        "mixcloud.com",
        "kick.com"
    ];

    let fabHost = null;
    let menuOpen = false;
    let currentHidden = false;
    let currentOpacity = 100;
    let lastCheckedUrl = location.href;

    function isSupportedSite(hostname) {
        const h = (hostname || "").toLowerCase();
        return SUPPORTED_HOSTS.some((d) => h === d || h.endsWith("." + d));
    }

    // Collect the plain-data "facts" the pure gate in shared/fab-logic.js
    // decides on: the floating button is shown only where the page actually
    // offers something downloadable (see fab-logic.js for the criteria).
    function collectFabFacts() {
        const meta = (selector) =>
            document.querySelector(selector)?.getAttribute("content")?.trim() || "";

        const elementSrcs = (el) => {
            const srcs = [];
            if (el.currentSrc) srcs.push(el.currentSrc);
            if (el.src && el.src !== el.currentSrc) srcs.push(el.src);
            el.querySelectorAll("source[src]").forEach((s) => {
                if (s.src) srcs.push(s.src);
            });
            return srcs;
        };

        const isRendered = (el) => {
            if (!el.getClientRects || el.getClientRects().length === 0) return false;
            const cs = window.getComputedStyle ? getComputedStyle(el) : null;
            if (cs && (cs.display === "none" || cs.visibility === "hidden")) return false;
            return true;
        };

        const videos = [];
        document.querySelectorAll("video").forEach((v) => {
            videos.push({
                srcs: elementSrcs(v),
                muted: Boolean(v.muted),
                autoplay: Boolean(v.autoplay),
                loop: Boolean(v.loop),
                controls: Boolean(v.controls),
                rendered: isRendered(v)
            });
        });

        const audios = [];
        document.querySelectorAll("audio").forEach((a) => {
            audios.push({ srcs: elementSrcs(a) });
        });

        let embedPlayer = false;
        document.querySelectorAll("iframe[src]").forEach((frame) => {
            if (/youtube\.com\/embed\/|player\.vimeo\.com\/|dailymotion\.com\/embed\//i.test(frame.src || "")) {
                embedPlayer = true;
            }
        });

        return {
            hostname: location.hostname,
            pathname: location.pathname,
            supportedSite: isSupportedSite(location.hostname),
            ogVideo:
                meta('meta[property="og:video:secure_url"]') ||
                meta('meta[property="og:video:url"]') ||
                meta('meta[property="og:video"]'),
            ogAudio:
                meta('meta[property="og:audio:secure_url"]') ||
                meta('meta[property="og:audio:url"]') ||
                meta('meta[property="og:audio"]'),
            twitterPlayer: Boolean(
                meta('meta[name="twitter:player"]') || meta('meta[name="twitter:player:stream"]')
            ),
            embedPlayer,
            videos,
            audios
        };
    }

    function isMediaPageCandidate() {
        const logic = globalThis.SnaptubeFabLogic;
        if (!logic) {
            // fab-logic.js is listed before content.js in the manifest; if it
            // somehow failed to load, fall back to the supported-site rule.
            return isSupportedSite(location.hostname);
        }
        return logic.evaluateFabVisibility(collectFabFacts());
    }

    function applyFabOpacity() {
        if (!fabHost) return;
        const logic = globalThis.SnaptubeFabLogic;
        fabHost.style.opacity = logic ? logic.fabOpacityCss(currentOpacity) : "1";
    }

    function collectDomMediaInfo() {
        const meta = (selector) =>
            document.querySelector(selector)?.getAttribute("content")?.trim() || "";

        const ogTitle = meta('meta[property="og:title"]') || meta('meta[name="twitter:title"]');
        const ogImage = meta('meta[property="og:image"]') || meta('meta[name="twitter:image"]');
        const ogVideo =
            meta('meta[property="og:video:secure_url"]') ||
            meta('meta[property="og:video:url"]') ||
            meta('meta[property="og:video"]');
        const ogAudio =
            meta('meta[property="og:audio:secure_url"]') ||
            meta('meta[property="og:audio:url"]') ||
            meta('meta[property="og:audio"]');

        const discovered = [];
        const seen = new Set();
        const pushItem = (url, kind, label) => {
            if (!url || !/^https?:\/\//i.test(url) || seen.has(url)) return;
            if (url.startsWith("blob:")) return;
            seen.add(url);
            discovered.push({
                url,
                kind,
                label,
                fileName: url.split("?")[0].split("#")[0].split("/").pop() || label
            });
        };

        if (ogVideo) pushItem(ogVideo, "Video", "OpenGraph Video");
        if (ogAudio) pushItem(ogAudio, "Audio", "OpenGraph Audio");

        document.querySelectorAll("video").forEach((v, idx) => {
            const src = v.currentSrc || v.src;
            if (src && !src.startsWith("blob:")) {
                const res = v.videoHeight ? `${v.videoHeight}p ` : "";
                pushItem(src, "Video", `HTML5 Video #${idx + 1} ${res}`.trim());
            }
            v.querySelectorAll("source[src]").forEach((s) => {
                pushItem(s.src, "Video", `Video <source>`);
            });
        });

        document.querySelectorAll("audio").forEach((a, idx) => {
            const src = a.currentSrc || a.src;
            if (src && !src.startsWith("blob:")) {
                pushItem(src, "Audio", `HTML5 Audio #${idx + 1}`);
            }
            a.querySelectorAll("source[src]").forEach((s) => {
                pushItem(s.src, "Audio", `Audio <source>`);
            });
        });

        document.querySelectorAll("iframe[src]").forEach((frame) => {
            const src = frame.src || "";
            if (/youtube\.com\/embed\/|player\.vimeo\.com\/|dailymotion\.com\/embed\//i.test(src)) {
                pushItem(src, "Embed", "Embedded Player");
            }
        });

        return {
            url: location.href,
            title: ogTitle || document.title || "",
            thumbnail: ogImage,
            mediaItems: discovered.slice(0, 25)
        };
    }

    function sendShare(mode, extraLabel = "") {
        return new Promise((resolve) => {
            ext.runtime.sendMessage(
                {
                    type: "SNAPTUBE_SHARE",
                    url: location.href,
                    title: document.title || extraLabel,
                    mode,
                    referer: location.href
                },
                (resp) => {
                    void ext.runtime?.lastError;
                    resolve(resp || { ok: false });
                }
            );
        });
    }

    function sendPlay(audioOnly = false) {
        return new Promise((resolve) => {
            ext.runtime.sendMessage(
                {
                    type: "SNAPTUBE_PLAY",
                    payload: {
                        url: location.href,
                        title: document.title || "",
                        audioOnly
                    }
                },
                (resp) => {
                    void ext.runtime?.lastError;
                    resolve(resp || { ok: false });
                }
            );
        });
    }

    function removeFloatingButton() {
        if (fabHost) {
            fabHost.remove();
            fabHost = null;
            menuOpen = false;
        }
    }

    function renderFloatingButton() {
        if (currentHidden || !document.body || !isMediaPageCandidate()) {
            removeFloatingButton();
            return;
        }
        if (fabHost) return;

        fabHost = document.createElement("div");
        fabHost.id = "snaptube-desktop-fab-root";
        fabHost.style.cssText =
            "position:fixed;right:20px;bottom:22px;z-index:2147483645;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;";
        applyFabOpacity();

        const shadow = fabHost.attachShadow({ mode: "open" });
        shadow.innerHTML = `
            <style>
                :host { all: initial; }
                .wrap { position: relative; display: flex; flex-direction: column; align-items: flex-end; gap: 8px; font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif; }
                .menu {
                    display: none;
                    flex-direction: column;
                    min-width: 210px;
                    background: #1C1C1E;
                    color: #FFFFFF;
                    border: 1px solid #38383A;
                    border-radius: 14px;
                    padding: 6px;
                    box-shadow: 0 12px 32px rgba(0,0,0,0.45);
                }
                .menu.open { display: flex; }
                .menu-btn {
                    all: unset;
                    box-sizing: border-box;
                    width: 100%;
                    padding: 8px 10px;
                    border-radius: 9px;
                    font-size: 12.5px;
                    font-weight: 500;
                    color: #F2F2F7;
                    cursor: pointer;
                    display: flex;
                    align-items: center;
                    justify-content: space-between;
                }
                .menu-btn:hover { background: #2C2C2E; }
                .menu-btn.primary { color: #FFCD22; font-weight: 700; }
                .menu-btn.muted { color: #8E8E93; font-size: 11.5px; border-top: 1px solid #2C2C2E; margin-top: 4px; padding-top: 8px; }
                .pill {
                    display: inline-flex;
                    align-items: center;
                    gap: 6px;
                    background: #FFCD22;
                    color: #171717;
                    border-radius: 999px;
                    padding: 7px 12px 7px 10px;
                    font-size: 12.5px;
                    font-weight: 800;
                    box-shadow: 0 6px 20px rgba(0,0,0,0.35);
                    cursor: pointer;
                    user-select: none;
                    border: 1.5px solid rgba(255,255,255,0.25);
                    transition: transform 0.14s ease, box-shadow 0.14s ease;
                }
                .pill:hover { transform: translateY(-1px); box-shadow: 0 8px 24px rgba(0,0,0,0.45); }
                .dot { width: 18px; height: 18px; border-radius: 50%; background: #171717; color: #FFCD22; display: inline-flex; align-items: center; justify-content: center; font-size: 11px; font-weight: 900; }
                .more { padding-left: 6px; border-left: 1px solid rgba(23,23,23,0.22); font-size: 11px; opacity: 0.85; }
                .status { font-size: 11px; background: #1C1C1E; color: #FFCD22; padding: 4px 10px; border-radius: 8px; border: 1px solid #38383A; display: none; }
                .status.show { display: block; }
            </style>
            <div class="wrap">
                <div class="status" id="st-status"></div>
                <div class="menu" id="st-menu">
                    <button class="menu-btn primary" data-action="sheet"><span>Choose Format in App</span><span>↗</span></button>
                    <button class="menu-btn" data-action="quick_mp3"><span>Classic MP3</span><span>♪</span></button>
                    <button class="menu-btn" data-action="quick_720p"><span>High Quality 720p</span><span>HD</span></button>
                    <button class="menu-btn" data-action="quick_1080p"><span>Full HD 1080p</span><span>FHD</span></button>
                    <button class="menu-btn" data-action="play"><span>Play in Snaptube</span><span>▶</span></button>
                    <button class="menu-btn muted" data-action="hide"><span>Hide on ${location.hostname}</span><span>✕</span></button>
                </div>
                <div class="pill" id="st-pill" title="Share to Snaptube Desktop">
                    <span class="dot">↓</span>
                    <span id="st-main">Snaptube</span>
                    <span class="more" id="st-toggle">▾</span>
                </div>
            </div>
        `;

        const pill = shadow.getElementById("st-pill");
        const toggle = shadow.getElementById("st-toggle");
        const menu = shadow.getElementById("st-menu");
        const statusEl = shadow.getElementById("st-status");

        const flashStatus = (msg) => {
            statusEl.textContent = msg;
            statusEl.classList.add("show");
            setTimeout(() => statusEl.classList.remove("show"), 2200);
        };

        toggle.addEventListener("click", (e) => {
            e.stopPropagation();
            menuOpen = !menuOpen;
            menu.classList.toggle("open", menuOpen);
        });

        pill.addEventListener("click", async () => {
            menuOpen = false;
            menu.classList.remove("open");
            flashStatus("Sharing to Snaptube...");
            const res = await sendShare("sheet");
            flashStatus(res?.ok ? "Opened in Snaptube ✓" : (res?.error || "Check Snaptube Desktop"));
        });

        menu.addEventListener("click", async (e) => {
            const btn = e.target.closest("[data-action]");
            if (!btn) return;
            e.stopPropagation();
            const action = btn.getAttribute("data-action");
            menuOpen = false;
            menu.classList.remove("open");

            if (action === "hide") {
                currentHidden = true;
                ext.storage.local.get("snaptubeSettings", (data) => {
                    const prev = data?.snaptubeSettings || {};
                    const hidden = Array.isArray(prev.hiddenHosts) ? prev.hiddenHosts : [];
                    if (!hidden.includes(location.hostname)) {
                        hidden.push(location.hostname);
                    }
                    ext.storage.local.set({ snaptubeSettings: { ...prev, hiddenHosts: hidden } });
                });
                removeFloatingButton();
                return;
            }

            if (action === "play") {
                flashStatus("Opening player...");
                const res = await sendPlay(false);
                flashStatus(res?.ok ? "Playing in Snaptube ▶" : (res?.error || "Failed"));
                return;
            }

            flashStatus("Sending to Snaptube...");
            const res = await sendShare(action);
            flashStatus(res?.ok ? "Queued in Snaptube ✓" : (res?.error || "Failed"));
        });

        document.addEventListener("click", () => {
            if (menuOpen) {
                menuOpen = false;
                menu.classList.remove("open");
            }
        });

        document.body.appendChild(fabHost);
    }

    function syncFloatingVisibility() {
        try {
            ext.storage.local.get("snaptubeSettings", (data) => {
                const s = data?.snaptubeSettings || {};
                const enabled = s.showFloatingButton !== false;
                const hiddenHosts = Array.isArray(s.hiddenHosts) ? s.hiddenHosts : [];
                const logic = globalThis.SnaptubeFabLogic;
                currentOpacity = logic ? logic.normalizeFabOpacity(s.fabOpacity) : 100;
                currentHidden = !enabled || hiddenHosts.includes(location.hostname);
                if (currentHidden) {
                    removeFloatingButton();
                } else {
                    renderFloatingButton();
                    applyFabOpacity();
                }
            });
        } catch {
            // Extension context invalidated
        }
    }

    // Re-evaluate the downloadable-media gate against the live DOM. Used by
    // the MutationObserver and the periodic tick so the button tracks media
    // appearing/disappearing on dynamic pages without a reload or a URL
    // change (SPA in-page navigation, lazy-loaded players, feeds).
    let reevaluateTimer = null;
    function reevaluateFab() {
        if (reevaluateTimer) return;
        reevaluateTimer = setTimeout(() => {
            reevaluateTimer = null;
            let candidate = false;
            try {
                candidate = isMediaPageCandidate();
            } catch {
                candidate = false;
            }
            if (!candidate) {
                removeFloatingButton();
            } else if (!fabHost) {
                syncFloatingVisibility();
            }
        }, 250);
    }

    function startMediaObserver() {
        if (!document.documentElement || typeof MutationObserver === "undefined") return;
        const observer = new MutationObserver(() => reevaluateFab());
        observer.observe(document.documentElement, {
            childList: true,
            subtree: true,
            attributes: true,
            attributeFilter: ["src", "content"]
        });
    }

    // Apply settings changes (including the transparency setting) live,
    // without waiting for the options page's broadcast message.
    try {
        ext.storage?.onChanged?.addListener((changes, areaName) => {
            if (areaName === "local" && changes.snaptubeSettings) {
                syncFloatingVisibility();
            }
        });
    } catch {
        // Extension context invalidated
    }

    function onRouteMaybeChanged() {
        if (location.href !== lastCheckedUrl) {
            lastCheckedUrl = location.href;
            removeFloatingButton();
            setTimeout(syncFloatingVisibility, 500);
        }
    }

    ext.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
        if (msg?.type === "SNAPTUBE_INSPECT_PAGE") {
            sendResponse({ ok: true, page: collectDomMediaInfo() });
            return false;
        }
        if (msg?.type === "SNAPTUBE_SETTINGS_UPDATED") {
            syncFloatingVisibility();
            sendResponse({ ok: true });
            return false;
        }
        return false;
    });

    window.addEventListener("yt-navigate-finish", () => {
        setTimeout(onRouteMaybeChanged, 250);
    });
    window.addEventListener("popstate", () => {
        setTimeout(onRouteMaybeChanged, 250);
    });
    window.addEventListener("hashchange", () => {
        setTimeout(onRouteMaybeChanged, 250);
    });
    setInterval(() => {
        onRouteMaybeChanged();
        reevaluateFab();
    }, 1200);

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", () => {
            syncFloatingVisibility();
            startMediaObserver();
            setTimeout(syncFloatingVisibility, 1800);
        });
    } else {
        syncFloatingVisibility();
        startMediaObserver();
        setTimeout(syncFloatingVisibility, 1800);
    }
})();
