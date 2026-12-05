#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const srcDir = path.join(__dirname, "src");
const chromiumDir = path.join(__dirname, "chromium");
const firefoxDir = path.join(__dirname, "firefox");
const distDir = path.join(__dirname, "dist");

const CHROMIUM_PUBLIC_KEY =
    "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEA5sjBKUEnBHs9/Lw6LhUKAoOjhtWo0piGo3ke+hsAH1OQdAg2ADTlLAVdC5j+uCB6vm4Y4eYUAgZSqXgqWdv5OB2Zi5WpzEkUcrE0A75iUHfUrEhMhS2HSV02M08wR/BenELld03iwrrOGN17OCEM9YJf9H5ttAM59gaRnT85yDG3QWStcKIxv8z9IP/peZcBQIoaW4jHp1gplILbwUxlbhQ81l19k/XbXyf7iUqamduDQpOLVy4xi2lUQJBo43Du3S8SaNNzJu3/VfGOrp2O/oCyws15DrRD1aCIFj2/yHxU+WIYGZtKSCWzwUH/4NPpS/WTlzMzZMxL0m6h3JaoWwIDAQAB";

const EXTENSION_VERSION = (process.env.EXTENSION_VERSION || "0.0.1").replace(/^v/, "");

const baseManifest = {
    manifest_version: 3,
    name: "Share to Snaptube Desktop",
    short_name: "Snaptube Share",
    version: EXTENSION_VERSION,
    description:
        "Share any video, music track, playlist, or sniffed stream from Brave, Chrome, or Firefox straight into Snaptube Desktop—just like Share to Snaptube on Android.",
    icons: {
        16: "icons/icon16.png",
        32: "icons/icon32.png",
        48: "icons/icon48.png",
        128: "icons/icon128.png"
    },
    action: {
        default_title: "Share to Snaptube Desktop",
        default_popup: "popup.html",
        default_icon: {
            16: "icons/icon16.png",
            32: "icons/icon32.png",
            48: "icons/icon48.png",
            128: "icons/icon128.png"
        }
    },
    options_ui: {
        page: "options.html",
        open_in_tab: true
    },
    permissions: [
        "activeTab",
        "tabs",
        "contextMenus",
        "storage",
        "webRequest",
        "nativeMessaging",
        "cookies",
        "notifications"
    ],
    host_permissions: [
        "http://127.0.0.1/*",
        "http://localhost/*",
        "http://*/*",
        "https://*/*"
    ],
    content_scripts: [
        {
            matches: ["http://*/*", "https://*/*"],
            js: ["shared/fab-logic.js", "content.js"],
            run_at: "document_idle"
        }
    ],
    commands: {
        "share-current-tab": {
            suggested_key: {
                default: "Alt+Shift+S"
            },
            description: "Share current page to Snaptube Desktop (Choose Format)"
        },
        "quick-download-mp3": {
            suggested_key: {
                default: "Alt+Shift+M"
            },
            description: "Quick download current page as Classic MP3"
        }
    }
};

const chromiumManifest = {
    ...baseManifest,
    key: CHROMIUM_PUBLIC_KEY,
    background: {
        service_worker: "background.js",
        type: "module"
    }
};

const firefoxManifest = {
    ...baseManifest,
    background: {
        scripts: ["background.js"],
        type: "module"
    },
    browser_specific_settings: {
        gecko: {
            id: "snaptube-desktop@snaptube.local",
            strict_min_version: "109.0",
            data_collection_permissions: {
                required: ["none"]
            }
        }
    }
};

function copyRecursive(from, to) {
    fs.mkdirSync(to, { recursive: true });
    for (const entry of fs.readdirSync(from, { withFileTypes: true })) {
        const srcPath = path.join(from, entry.name);
        const dstPath = path.join(to, entry.name);
        if (entry.isDirectory()) {
            copyRecursive(srcPath, dstPath);
        } else {
            fs.copyFileSync(srcPath, dstPath);
        }
    }
}

function buildTarget(targetDir, manifestObj) {
    fs.rmSync(targetDir, { recursive: true, force: true });
    copyRecursive(srcDir, targetDir);
    fs.writeFileSync(
        path.join(targetDir, "manifest.json"),
        JSON.stringify(manifestObj, null, 2) + "\n",
        "utf8"
    );
}

function createZipArchive(sourceDir, outFile) {
    fs.mkdirSync(path.dirname(outFile), { recursive: true });
    if (fs.existsSync(outFile)) fs.unlinkSync(outFile);
    execFileSync(
        "python3",
        [
            "-c",
            `import os, sys, zipfile
src, dst = sys.argv[1], sys.argv[2]
with zipfile.ZipFile(dst, "w", zipfile.ZIP_DEFLATED) as zf:
    for root, _, files in os.walk(src):
        for f in sorted(files):
            full = os.path.join(root, f)
            zf.write(full, os.path.relpath(full, src))`,
            sourceDir,
            outFile
        ],
        { stdio: "inherit" }
    );
}

buildTarget(chromiumDir, chromiumManifest);
buildTarget(firefoxDir, firefoxManifest);

const nativeHostSrc = path.resolve(__dirname, "..", "src", "main", "resources", "snaptube-native-host.py");
const nativeHostDstDir = path.join(__dirname, "native-host");
fs.mkdirSync(nativeHostDstDir, { recursive: true });
if (fs.existsSync(nativeHostSrc)) {
    const dst = path.join(nativeHostDstDir, "snaptube-native-host.py");
    fs.copyFileSync(nativeHostSrc, dst);
    fs.chmodSync(dst, 0o755);
}

createZipArchive(chromiumDir, path.join(distDir, "snaptube-desktop-chromium.zip"));
createZipArchive(firefoxDir, path.join(distDir, "snaptube-desktop-firefox.xpi"));

console.log("Built extension targets:");
console.log(" - Chromium/Brave/Chrome/Edge:", chromiumDir);
console.log(" - Firefox/LibreWolf:", firefoxDir);
console.log(" - Packages:", distDir);
