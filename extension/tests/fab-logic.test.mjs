// Unit tests for the floating-button decision logic (src/shared/fab-logic.js).
// Dependency-free; run with:  node --test extension/tests/
// CI does not execute these (the workflow's extension step only builds);
// they exist so the gating and opacity rules stay pinned while editing.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const code = fs.readFileSync(new URL("../src/shared/fab-logic.js", import.meta.url), "utf8");
const sandbox = {};
vm.createContext(sandbox);
vm.runInContext(code, sandbox);
const logic = sandbox.SnaptubeFabLogic;

assert.ok(logic, "SnaptubeFabLogic global is exported");

const base = {
    hostname: "example.com",
    pathname: "/",
    supportedSite: false,
    ogVideo: "",
    ogAudio: "",
    twitterPlayer: false,
    embedPlayer: false,
    videos: [],
    audios: []
};
const facts = (patch) => ({ ...base, ...patch });
const httpVideo = (patch = {}) => ({
    srcs: ["https://cdn.example.com/movie.mp4"],
    muted: false,
    autoplay: false,
    loop: false,
    controls: true,
    rendered: true,
    ...patch
});

test("YouTube: only watch/shorts/playlist pages qualify", () => {
    const yt = (pathname) => facts({ hostname: "www.youtube.com", pathname, supportedSite: true });
    assert.equal(logic.evaluateFabVisibility(yt("/watch")), true);
    assert.equal(logic.evaluateFabVisibility(yt("/shorts/abc123")), true);
    assert.equal(logic.evaluateFabVisibility(yt("/playlist")), true);
    assert.equal(logic.evaluateFabVisibility(yt("/")), false);
    assert.equal(logic.evaluateFabVisibility(yt("/feed/subscriptions")), false);
    assert.equal(logic.evaluateFabVisibility(yt("/results")), false);
});

test("youtu.be: a video short link qualifies, the root does not", () => {
    assert.equal(logic.evaluateFabVisibility(facts({ hostname: "youtu.be", pathname: "/abc123" })), true);
    assert.equal(logic.evaluateFabVisibility(facts({ hostname: "youtu.be", pathname: "/" })), false);
});

test("supported site without any media evidence does not qualify", () => {
    assert.equal(
        logic.evaluateFabVisibility(facts({ hostname: "www.instagram.com", pathname: "/accounts/edit/", supportedSite: true })),
        false
    );
});

test("supported site with a real video qualifies", () => {
    assert.equal(
        logic.evaluateFabVisibility(
            facts({ hostname: "www.tiktok.com", pathname: "/@user/video/1", supportedSite: true, videos: [httpVideo()] })
        ),
        true
    );
});

test("generic site: og:video / og:audio meta qualifies", () => {
    assert.equal(logic.evaluateFabVisibility(facts({ ogVideo: "https://cdn.example.com/v.mp4" })), true);
    assert.equal(logic.evaluateFabVisibility(facts({ ogAudio: "https://cdn.example.com/a.mp3" })), true);
    assert.equal(logic.evaluateFabVisibility(facts({ ogVideo: "blob:https://example.com/x" })), false);
});

test("generic site: twitter player meta and embedded players qualify", () => {
    assert.equal(logic.evaluateFabVisibility(facts({ twitterPlayer: true })), true);
    assert.equal(logic.evaluateFabVisibility(facts({ embedPlayer: true })), true);
});

test("generic site: plain page with no media does not qualify", () => {
    assert.equal(logic.evaluateFabVisibility(facts({ pathname: "/about" })), false);
});

test("decorative background video never counts", () => {
    const bg = httpVideo({ muted: true, autoplay: true, loop: true, controls: false });
    assert.equal(logic.evaluateFabVisibility(facts({ videos: [bg] })), false);
    // Same element with controls is a real player again.
    assert.equal(logic.evaluateFabVisibility(facts({ videos: [httpVideo({ muted: true, autoplay: true, loop: true, controls: true })] })), true);
    // A decorative video plus a real one still qualifies via the real one.
    assert.equal(logic.evaluateFabVisibility(facts({ videos: [bg, httpVideo()] })), true);
});

test("non-rendered video does not count", () => {
    assert.equal(logic.evaluateFabVisibility(facts({ videos: [httpVideo({ rendered: false })] })), false);
});

test("blob: (MSE) sources count only on supported sites", () => {
    const blob = httpVideo({ srcs: ["blob:https://example.com/9f2c"] });
    assert.equal(logic.evaluateFabVisibility(facts({ videos: [blob], supportedSite: false })), false);
    assert.equal(
        logic.evaluateFabVisibility(facts({ hostname: "vimeo.com", videos: [blob], supportedSite: true })),
        true
    );
});

test("audio element with an http source counts; source-less audio does not", () => {
    assert.equal(logic.evaluateFabVisibility(facts({ audios: [{ srcs: ["https://example.com/song.mp3"] }] })), true);
    assert.equal(logic.evaluateFabVisibility(facts({ audios: [{ srcs: [] }] })), false);
    assert.equal(logic.evaluateFabVisibility(facts({ videos: [httpVideo({ srcs: [] })] })), false);
});

test("opacity normalization: default, clamping, rounding", () => {
    assert.equal(logic.normalizeFabOpacity(undefined), 100);
    assert.equal(logic.normalizeFabOpacity(null), 100);
    assert.equal(logic.normalizeFabOpacity("abc"), 100);
    assert.equal(logic.normalizeFabOpacity(100), 100);
    assert.equal(logic.normalizeFabOpacity(55), 55);
    assert.equal(logic.normalizeFabOpacity(55.6), 56);
    assert.equal(logic.normalizeFabOpacity(20), 20);
    assert.equal(logic.normalizeFabOpacity(5), 20);
    assert.equal(logic.normalizeFabOpacity(0), 20);
    assert.equal(logic.normalizeFabOpacity(250), 100);
    assert.equal(logic.normalizeFabOpacity("40"), 40);
});

test("opacity css conversion", () => {
    assert.equal(logic.fabOpacityCss(100), "1");
    assert.equal(logic.fabOpacityCss(50), "0.5");
    assert.equal(logic.fabOpacityCss(20), "0.2");
    assert.equal(logic.fabOpacityCss(undefined), "1");
});
