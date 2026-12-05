// Pure decision logic for the floating Snaptube button (FAB).
//
// This file is intentionally a classic script (no imports/exports): the
// content script cannot load ES modules, and the options page loads this
// file with a plain <script> tag before its module script. Everything here
// is a pure function of plain data so it can be unit-tested under Node
// (see extension/tests/fab-logic.test.mjs).
//
// The content script collects "facts" about the page (location, meta tags,
// media elements) and asks evaluateFabVisibility() whether the floating
// button may be shown. The button is offered ONLY where the page actually
// has something downloadable:
//
//   - YouTube watch / shorts / playlist pages (the product's own rule).
//   - youtu.be/<videoId> short links.
//   - Any other page (supported site or not) that carries real media
//     evidence: an OpenGraph og:video / og:audio URL, a twitter:player
//     embed, an embedded YouTube/Vimeo/Dailymotion player iframe, or a
//     <video>/<audio> element with a playable source.
//   - Decorative background videos (muted + autoplay + loop + no controls)
//     and non-rendered elements never count. blob: (MSE) sources count
//     only in a supported-site context, where the player is a real one.
(function (global) {
    "use strict";

    var OPACITY_MIN = 20;
    var OPACITY_MAX = 100;
    var OPACITY_DEFAULT = 100;

    function normalizeFabOpacity(value) {
        if (value === null || value === undefined || value === "") return OPACITY_DEFAULT;
        var n = Number(value);
        if (!isFinite(n)) return OPACITY_DEFAULT;
        n = Math.round(n);
        if (n < OPACITY_MIN) return OPACITY_MIN;
        if (n > OPACITY_MAX) return OPACITY_MAX;
        return n;
    }

    function fabOpacityCss(value) {
        return String(normalizeFabOpacity(value) / 100);
    }

    function isHttpUrl(u) {
        return typeof u === "string" && /^https?:\/\//i.test(u.trim());
    }

    function isBlobUrl(u) {
        return typeof u === "string" && u.trim().toLowerCase().indexOf("blob:") === 0;
    }

    function anyPlayableSource(srcs, supportedSite) {
        if (!Array.isArray(srcs)) return false;
        for (var i = 0; i < srcs.length; i++) {
            if (isHttpUrl(srcs[i])) return true;
            if (isBlobUrl(srcs[i]) && supportedSite) return true;
        }
        return false;
    }

    function videoCounts(v, supportedSite) {
        if (!v) return false;
        if (v.rendered === false) return false;
        // Decorative hero/background pattern: muted, autoplaying, looping,
        // and offering no controls — not a downloadable feature video.
        if (v.muted && v.autoplay && v.loop && !v.controls) return false;
        return anyPlayableSource(v.srcs, supportedSite);
    }

    function audioCounts(a, supportedSite) {
        if (!a) return false;
        return anyPlayableSource(a.srcs, supportedSite);
    }

    function hasDownloadableMedia(facts) {
        if (!facts) return false;
        if (isHttpUrl(facts.ogVideo) || isHttpUrl(facts.ogAudio)) return true;
        if (facts.twitterPlayer) return true;
        if (facts.embedPlayer) return true;
        var supportedSite = Boolean(facts.supportedSite);
        var videos = facts.videos || [];
        for (var i = 0; i < videos.length; i++) {
            if (videoCounts(videos[i], supportedSite)) return true;
        }
        var audios = facts.audios || [];
        for (var j = 0; j < audios.length; j++) {
            if (audioCounts(audios[j], supportedSite)) return true;
        }
        return false;
    }

    function evaluateFabVisibility(facts) {
        if (!facts) return false;
        var host = (facts.hostname || "").toLowerCase();
        var path = facts.pathname || "/";
        if (host.indexOf("youtube.com") !== -1) {
            return (
                path.indexOf("/watch") === 0 ||
                path.indexOf("/shorts") === 0 ||
                path.indexOf("/playlist") === 0
            );
        }
        if (host === "youtu.be" || host.slice(-9) === ".youtu.be") {
            // A youtu.be/<videoId> short link is a video page; the bare
            // domain root is not.
            return path.length > 1;
        }
        return hasDownloadableMedia(facts);
    }

    global.SnaptubeFabLogic = {
        OPACITY_MIN: OPACITY_MIN,
        OPACITY_MAX: OPACITY_MAX,
        OPACITY_DEFAULT: OPACITY_DEFAULT,
        normalizeFabOpacity: normalizeFabOpacity,
        fabOpacityCss: fabOpacityCss,
        hasDownloadableMedia: hasDownloadableMedia,
        evaluateFabVisibility: evaluateFabVisibility
    };
})(typeof globalThis !== "undefined" ? globalThis : this);
