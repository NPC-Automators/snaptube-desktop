#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
APP_DATA_DIR="${SNAPTUBE_APP_DATA_DIR:-$HOME/.local/share/snaptube-desktop}"
HOST_SRC="${SCRIPT_DIR}/native-host/snaptube-native-host.py"
if [[ ! -f "${HOST_SRC}" ]]; then
    HOST_SRC="${REPO_DIR}/src/main/resources/snaptube-native-host.py"
fi

CHROMIUM_ID="andlgganhnpeicjbpjclaonenjdjlipo"
FIREFOX_ID="snaptube-desktop@snaptube.local"
HOST_NAME="com.snaptube.desktop"
EXTRA_ID="${1:-}"

mkdir -p "${APP_DATA_DIR}"
HOST_DST="${APP_DATA_DIR}/snaptube-native-host.py"
cp "${HOST_SRC}" "${HOST_DST}"
chmod +x "${HOST_DST}"

# Resolve desktop executable
EXE_PATH=""
for cand in \
    "/opt/snaptube-desktop/bin/SnaptubeDesktop" \
    "${REPO_DIR}/build/compose/binaries/main/app/SnaptubeDesktop/bin/SnaptubeDesktop" \
    "$(command -v SnaptubeDesktop 2>/dev/null || true)"
do
    if [[ -n "${cand}" && -x "${cand}" ]]; then
        EXE_PATH="${cand}"
        break
    fi
done

python3 - "${APP_DATA_DIR}" "${HOST_DST}" "${EXE_PATH}" "${REPO_DIR}" "${CHROMIUM_ID}" "${FIREFOX_ID}" "${HOST_NAME}" "${EXTRA_ID}" <<'PY'
import json
import os
import sys

app_data_dir, host_dst, exe_path, repo_dir, chromium_id, firefox_id, host_name, extra_id = sys.argv[1:]
home = os.path.expanduser("~")

with open(os.path.join(app_data_dir, "launcher.json"), "w", encoding="utf-8") as fh:
    json.dump({"executable": exe_path, "repoDir": repo_dir if os.path.isfile(os.path.join(repo_dir, "gradlew")) else ""}, fh, indent=2)

origins = [f"chrome-extension://{chromium_id}/"]
if extra_id:
    origins.append(f"chrome-extension://{extra_id}/")

chromium_manifest = {
    "name": host_name,
    "description": "Snaptube Desktop Browser Native Messaging Host",
    "path": host_dst,
    "type": "stdio",
    "allowed_origins": origins,
}

firefox_manifest = {
    "name": host_name,
    "description": "Snaptube Desktop Browser Native Messaging Host",
    "path": host_dst,
    "type": "stdio",
    "allowed_extensions": [firefox_id],
}

chromium_dirs = [
    ".config/BraveSoftware/Brave-Browser/NativeMessagingHosts",
    ".config/google-chrome/NativeMessagingHosts",
    ".config/chromium/NativeMessagingHosts",
    ".config/microsoft-edge/NativeMessagingHosts",
    ".config/vivaldi/NativeMessagingHosts",
]
for rel in chromium_dirs:
    d = os.path.join(home, rel)
    os.makedirs(d, exist_ok=True)
    with open(os.path.join(d, f"{host_name}.json"), "w", encoding="utf-8") as fh:
        json.dump(chromium_manifest, fh, indent=2)

firefox_dirs = [
    ".mozilla/native-messaging-hosts",
    ".librewolf/native-messaging-hosts",
]
for rel in firefox_dirs:
    d = os.path.join(home, rel)
    os.makedirs(d, exist_ok=True)
    with open(os.path.join(d, f"{host_name}.json"), "w", encoding="utf-8") as fh:
        json.dump(firefox_manifest, fh, indent=2)

apps_dir = os.path.join(home, ".local/share/applications")
os.makedirs(apps_dir, exist_ok=True)
launch_cmd = f'"{exe_path}" %u' if exe_path else f'"{host_dst}" --uri %u'
icon_path = "/opt/snaptube-desktop/lib/SnaptubeDesktop.png"
if not os.path.isfile(icon_path):
    repo_icon = os.path.join(repo_dir, "src/main/resources/icon.png")
    icon_path = repo_icon if os.path.isfile(repo_icon) else "video-x-generic"

desktop_path = os.path.join(apps_dir, "snaptube-desktop-handler.desktop")
with open(desktop_path, "w", encoding="utf-8") as fh:
    fh.write(f"""[Desktop Entry]
Name=Snaptube Desktop Share Handler
Comment=Share URLs directly into Snaptube Desktop
Exec={launch_cmd}
Icon={icon_path}
Terminal=false
Type=Application
Categories=AudioVideo;Network;
MimeType=x-scheme-handler/snaptube;
NoDisplay=true
StartupNotify=true
""")

print("Installed native host:", host_dst)
print("Installed snaptube:// handler:", desktop_path)
PY

if command -v xdg-mime >/dev/null 2>&1; then
    xdg-mime default snaptube-desktop-handler.desktop x-scheme-handler/snaptube || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$HOME/.local/share/applications" || true
fi
echo "Done! Load extension/chromium in Brave/Chrome/Edge or extension/firefox in Firefox."
