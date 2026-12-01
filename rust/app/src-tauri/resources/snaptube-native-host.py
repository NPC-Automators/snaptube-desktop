#!/usr/bin/env python3
import json
import os
import shutil
import struct
import subprocess
import sys
import time
import urllib.error
import urllib.request

APP_DATA_DIR = os.environ.get(
    "SNAPTUBE_APP_DATA_DIR",
    os.path.join(os.path.expanduser("~"), ".local", "share", "snaptube-desktop"),
)
BRIDGE_FILE = os.path.join(APP_DATA_DIR, "bridge.json")
LAUNCHER_FILE = os.path.join(APP_DATA_DIR, "launcher.json")
DEFAULT_PORT = 17420


def read_json_file(path):
    try:
        with open(path, "r", encoding="utf-8") as fh:
            return json.load(fh)
    except Exception:
        return {}


def active_bridge_port():
    meta = read_json_file(BRIDGE_FILE)
    port = meta.get("port")
    if isinstance(port, int) and 1024 <= port <= 65535:
        return port
    return DEFAULT_PORT


def bridge_request(path, method="GET", payload=None, timeout=2.0):
    port = active_bridge_port()
    url = f"http://127.0.0.1:{port}{path}"
    data = None if payload is None else json.dumps(payload).encode("utf-8")
    req = urllib.request.Request(url, data=data, method=method)
    req.add_header("X-Snaptube-Client", "native-host")
    if data is not None:
        req.add_header("Content-Type", "application/json; charset=utf-8")
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        raw = resp.read().decode("utf-8")
        return json.loads(raw) if raw else {"ok": True}


def is_bridge_alive():
    try:
        res = bridge_request("/api/health", method="GET", timeout=0.8)
        return bool(res.get("ok"))
    except Exception:
        return False


def find_launch_command(arg_url=None):
    cfg = read_json_file(LAUNCHER_FILE)
    exe = cfg.get("executable") or ""
    local_app_data = os.environ.get("LOCALAPPDATA", "")
    candidates = [
        exe,
        "/opt/snaptube-desktop/bin/SnaptubeDesktop",
        "/Applications/SnaptubeDesktop.app/Contents/MacOS/SnaptubeDesktop",
        os.path.join(os.path.expanduser("~"), "Applications/SnaptubeDesktop.app/Contents/MacOS/SnaptubeDesktop"),
        os.path.join(local_app_data, "Programs", "SnaptubeDesktop", "SnaptubeDesktop.exe") if local_app_data else "",
        os.path.join(local_app_data, "SnaptubeDesktop", "SnaptubeDesktop.exe") if local_app_data else "",
        r"C:\Program Files\SnaptubeDesktop\SnaptubeDesktop.exe",
        shutil.which("SnaptubeDesktop") or "",
        shutil.which("snaptube-desktop") or "",
    ]
    for cand in candidates:
        if cand and os.path.isfile(cand) and (sys.platform == "win32" or os.access(cand, os.X_OK)):
            return [cand] + ([arg_url] if arg_url else [])

    repo_dir = cfg.get("repoDir") or ""
    gradlew_name = "gradlew.bat" if sys.platform == "win32" else "gradlew"
    gradlew = os.path.join(repo_dir, gradlew_name) if repo_dir else ""
    if gradlew and os.path.isfile(gradlew) and (sys.platform == "win32" or os.access(gradlew, os.X_OK)):
        cmd = [gradlew, "-p", repo_dir, "run"]
        if arg_url:
            cmd.append(f"--args={arg_url}")
        return cmd
    return None


def launch_app_and_wait(arg_url=None, wait_timeout=14.0):
    cmd = find_launch_command(arg_url)
    if not cmd:
        return False, "SnaptubeDesktop executable not found"
    env = os.environ.copy()
    popen_kwargs = {
        "stdout": subprocess.DEVNULL,
        "stderr": subprocess.DEVNULL,
        "stdin": subprocess.DEVNULL,
        "env": env,
    }
    if sys.platform == "win32":
        popen_kwargs["creationflags"] = subprocess.DETACHED_PROCESS | subprocess.CREATE_NEW_PROCESS_GROUP
    else:
        popen_kwargs["start_new_session"] = True
    subprocess.Popen(cmd, **popen_kwargs)
    deadline = time.time() + wait_timeout
    while time.time() < deadline:
        if is_bridge_alive():
            return True, ""
        time.sleep(0.25)
    return False, "Timed out waiting for SnaptubeDesktop bridge"


def read_native_message():
    raw_len = sys.stdin.buffer.read(4)
    if not raw_len or len(raw_len) < 4:
        return None
    msg_len = struct.unpack("<I", raw_len)[0]
    if msg_len <= 0 or msg_len > 8 * 1024 * 1024:
        return None
    raw_msg = sys.stdin.buffer.read(msg_len)
    if not raw_msg:
        return None
    return json.loads(raw_msg.decode("utf-8"))


def write_native_message(obj):
    encoded = json.dumps(obj).encode("utf-8")
    sys.stdout.buffer.write(struct.pack("<I", len(encoded)))
    sys.stdout.buffer.write(encoded)
    sys.stdout.buffer.flush()


def handle_message(msg):
    action = (msg.get("action") or "ping").lower()
    payload = msg.get("payload") or {}

    if action == "ping":
        alive = is_bridge_alive()
        return {"ok": True, "alive": alive, "port": active_bridge_port() if alive else None}

    if action == "launch":
        if is_bridge_alive():
            try:
                bridge_request("/api/focus", method="POST", payload={})
            except Exception:
                pass
            return {"ok": True, "launched": False, "port": active_bridge_port()}
        ok, err = launch_app_and_wait()
        return {"ok": ok, "launched": ok, "port": active_bridge_port() if ok else None, "error": err}

    if action in ("share", "download", "play", "extract", "focus"):
        endpoint_map = {
            "share": "/api/share",
            "download": "/api/download",
            "play": "/api/play",
            "extract": "/api/extract",
            "focus": "/api/focus",
        }
        if not is_bridge_alive():
            ok, err = launch_app_and_wait()
            if not ok:
                return {"ok": False, "error": err}
        try:
            timeout = 45.0 if action == "extract" else 5.0
            return bridge_request(endpoint_map[action], method="POST", payload=payload, timeout=timeout)
        except urllib.error.HTTPError as he:
            detail = he.read().decode("utf-8", errors="replace")
            return {"ok": False, "error": detail or str(he)}
        except Exception as exc:
            return {"ok": False, "error": str(exc)}

    return {"ok": False, "error": f"Unknown action: {action}"}


def main():
    if len(sys.argv) >= 3 and sys.argv[1] == "--uri":
        uri = sys.argv[2]
        cmd = find_launch_command(uri)
        if cmd:
            subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
        return

    msg = read_native_message()
    if msg is None:
        return
    try:
        resp = handle_message(msg)
    except Exception as exc:
        resp = {"ok": False, "error": str(exc)}
    write_native_message(resp)


if __name__ == "__main__":
    main()
