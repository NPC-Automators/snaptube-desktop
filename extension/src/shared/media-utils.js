export const KNOWN_PLATFORMS = [
    { id: "youtube", name: "YouTube", hosts: ["youtube.com", "youtu.be", "music.youtube.com"] },
    { id: "instagram", name: "Instagram", hosts: ["instagram.com"] },
    { id: "tiktok", name: "TikTok", hosts: ["tiktok.com"] },
    { id: "facebook", name: "Facebook", hosts: ["facebook.com", "fb.watch"] },
    { id: "twitter", name: "Twitter/X", hosts: ["x.com", "twitter.com"] },
    { id: "vimeo", name: "Vimeo", hosts: ["vimeo.com"] },
    { id: "dailymotion", name: "Dailymotion", hosts: ["dailymotion.com", "dai.ly"] },
    { id: "soundcloud", name: "SoundCloud", hosts: ["soundcloud.com"] },
    { id: "twitch", name: "Twitch", hosts: ["twitch.tv", "clips.twitch.tv"] },
    { id: "reddit", name: "Reddit", hosts: ["reddit.com", "v.redd.it"] },
    { id: "bilibili", name: "Bilibili", hosts: ["bilibili.com", "b23.tv"] },
    { id: "pinterest", name: "Pinterest", hosts: ["pinterest.com", "pin.it"] },
    { id: "okru", name: "OK.ru", hosts: ["ok.ru"] },
    { id: "bandcamp", name: "Bandcamp", hosts: ["bandcamp.com"] },
    { id: "rumble", name: "Rumble", hosts: ["rumble.com"] },
    { id: "mixcloud", name: "Mixcloud", hosts: ["mixcloud.com"] },
    { id: "kick", name: "Kick", hosts: ["kick.com"] },
    { id: "linkedin", name: "LinkedIn", hosts: ["linkedin.com"] }
];

export const AD_TRACKER_DOMAINS = [
    "101com.com",
    "101order.com",
    "2mdn.net",
    "2o7.net",
    "360yield.com",
    "adnxs.com",
    "adservice.google.com",
    "ads.yahoo.com",
    "applovin.com",
    "criteo.com",
    "doubleclick.net",
    "googleadservices.com",
    "googlesyndication.com",
    "inmobi.com",
    "mbridge.com",
    "moatads.com",
    "outbrain.com",
    "pangleglobal.com",
    "pubnative.net",
    "scorecardresearch.com",
    "taboola.com",
    "vungle.com"
];

export function isAdBlockedUrl(url) {
    try {
        const host = new URL(url).hostname.toLowerCase();
        return AD_TRACKER_DOMAINS.some((tracker) => host === tracker || host.endsWith("." + tracker));
    } catch {
        return false;
    }
}

export function isSupportedHttpUrl(url) {
    if (!url || typeof url !== "string") return false;
    return /^https?:\/\//i.test(url.trim());
}

export function detectPlatform(url) {
    try {
        const parsed = new URL(url);
        const host = parsed.hostname.toLowerCase();
        for (const p of KNOWN_PLATFORMS) {
            if (p.hosts.some((h) => host === h || host.endsWith("." + h))) {
                return p;
            }
        }
        return { id: "web", name: host.replace(/^www\./, "") || "Web Media", hosts: [] };
    } catch {
        return { id: "web", name: "Web Media", hosts: [] };
    }
}

export function isSupportedMediaSite(url) {
    try {
        const host = new URL(url).hostname.toLowerCase();
        return KNOWN_PLATFORMS.some((p) => p.hosts.some((h) => host === h || host.endsWith("." + h)));
    } catch {
        return false;
    }
}

export function splitYouTubePlaylistInfo(url) {
    try {
        const u = new URL(url);
        const host = u.hostname.toLowerCase();
        if (!host.includes("youtube.com") && !host.includes("youtu.be")) {
            return { hasPlaylist: false, videoUrl: url, playlistUrl: null };
        }
        const videoId = u.searchParams.get("v");
        const listId = u.searchParams.get("list");
        if (videoId && listId) {
            const single = new URL(u.origin + u.pathname);
            single.searchParams.set("v", videoId);
            const playlist = new URL("https://www.youtube.com/playlist");
            playlist.searchParams.set("list", listId);
            return {
                hasPlaylist: true,
                videoUrl: single.toString(),
                playlistUrl: playlist.toString()
            };
        }
        return {
            hasPlaylist: Boolean(listId && u.pathname.includes("/playlist")),
            videoUrl: url,
            playlistUrl: listId ? `https://www.youtube.com/playlist?list=${encodeURIComponent(listId)}` : null
        };
    } catch {
        return { hasPlaylist: false, videoUrl: url, playlistUrl: null };
    }
}

export function extractYouTubeId(url) {
    try {
        const u = new URL(url);
        if (u.hostname.includes("youtu.be")) {
            return u.pathname.replace("/", "").split("/")[0] || null;
        }
        if (u.hostname.includes("youtube.com")) {
            if (u.searchParams.get("v")) return u.searchParams.get("v");
            const shortsMatch = u.pathname.match(/\/shorts\/([A-Za-z0-9_-]{6,})/);
            if (shortsMatch) return shortsMatch[1];
            const embedMatch = u.pathname.match(/\/embed\/([A-Za-z0-9_-]{6,})/);
            if (embedMatch) return embedMatch[1];
        }
        return null;
    } catch {
        return null;
    }
}

export function guessThumbnailUrl(url, metaThumb = "") {
    if (metaThumb) return metaThumb;
    const ytId = extractYouTubeId(url);
    if (ytId) return `https://i.ytimg.com/vi/${ytId}/hqdefault.jpg`;
    return "";
}

export function cookiesToNetscapeText(cookies) {
    if (!Array.isArray(cookies) || cookies.length === 0) return "";
    const lines = ["# Netscape HTTP Cookie File", "# Generated by Snaptube Desktop Browser Extension", ""];
    for (const c of cookies) {
        if (!c?.domain || !c?.name) continue;
        const domain = c.domain;
        const includeSubdomains = domain.startsWith(".") ? "TRUE" : "FALSE";
        const path = c.path || "/";
        const secure = c.secure ? "TRUE" : "FALSE";
        const expiry = c.expirationDate ? Math.floor(c.expirationDate) : 0;
        lines.push(`${domain}\t${includeSubdomains}\t${path}\t${secure}\t${expiry}\t${c.name}\t${c.value || ""}`);
    }
    return lines.join("\n") + "\n";
}

export function formatBytes(bytes) {
    if (!bytes || bytes <= 0) return "—";
    const kb = bytes / 1024;
    if (kb < 1024) return `${Math.round(kb)} KB`;
    const mb = kb / 1024;
    if (mb < 1024) return `${mb.toFixed(1)} MB`;
    return `${(mb / 1024).toFixed(2)} GB`;
}

export function formatDuration(seconds) {
    if (!seconds || seconds <= 0) return "";
    const s = Math.floor(seconds);
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const rem = s % 60;
    const pad = (n) => String(n).padStart(2, "0");
    return h > 0 ? `${h}:${pad(m)}:${pad(rem)}` : `${pad(m)}:${pad(rem)}`;
}

export function buildDeepLinkUrl(action, params) {
    const clean = new URL(`snaptube://${action}`);
    for (const [k, v] of Object.entries(params || {})) {
        if (v !== undefined && v !== null && v !== "") {
            clean.searchParams.set(k, String(v));
        }
    }
    return clean.toString();
}
