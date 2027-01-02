#!/usr/bin/env python3
import argparse
import ctypes
import json
from collections.abc import Callable
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path


def find_xvfb() -> str:
    candidates = [
        os.environ.get("XVFB"),
        shutil.which("Xvfb"),
    ]
    for candidate in candidates:
        if candidate and os.path.isfile(candidate) and os.access(candidate, os.X_OK):
            return candidate
    raise RuntimeError("Xvfb not found; install xorg-server-xvfb or set XVFB=/path/to/Xvfb")


def find_real_hostd(repo_root: Path) -> Path | None:
    env_bin = os.environ.get("LEFTCAR_HOSTD_BIN")
    if env_bin and Path(env_bin).is_file():
        return Path(env_bin)
    for profile in ("release", "debug"):
        candidate = repo_root / "apps/host-desktop/src-tauri/target" / profile / "leftcar-hostd"
        if candidate.is_file():
            return candidate
    return None


class PanelProtocolServer:
    def __init__(self, token: str, first_run: bool = False):
        self.token = token
        self.commands: list[tuple[str, object]] = []
        self.connections = 0
        self.lock = threading.Lock()
        self.stop_event = threading.Event()
        self.clipboard_share = True
        self.privacy_curtain = False
        self.streaming_badge = True
        self.wan_access = False
        self.file_share = True
        self.experiments = {"maxEncodeInFlight": None, "frameTrace": False}
        self.share_queue = [] if first_run else [
            {"queueId": "q-demo-1", "name": "design-spec.pdf", "size": 245760}
        ]
        self.sessions = [] if first_run else [
            {
                "session": 7,
                "deviceName": "Galaxy Tab S9",
                "sourceIndex": 0,
                "sourceName": "Display 1 (DP-1)",
                "viewerAddr": "192.168.1.42",
                "mediaTransport": "udp",
                "state": "running",
                "fps": 60,
                "kbps": 11400,
                "dropped": 0,
                "inputEnabled": True,
                "inputRateHz": 120,
            }
        ]
        self.pending = [] if first_run else [
            {
                "offer_id": "offer-demo-1",
                "device_name": "Pixel 9 Pro",
                "requested_at": "10:30",
            }
        ]
        self.devices = [] if first_run else [
            {
                "device_id": "dev-tab-1",
                "name": "Galaxy Tab S9",
                "paired_at": "2027-01-01",
                "connected": True,
                "source_grants": {
                    "credentialId": "cred-1",
                    "stateRevision": 4,
                    "sourceIds": ["dp-1", "hdmi-1"],
                    "revision": 2,
                    "reviewRequired": False,
                    "input": True,
                },
            }
        ]
        self.sources = [
            {"sourceId": "dp-1", "index": 0, "name": "Display 1 (DP-1)", "width": 2560, "height": 1440},
            {"sourceId": "hdmi-1", "index": 1, "name": "Display 2 (HDMI-A-1)", "width": 1920, "height": 1080},
        ]
        self.sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        self.sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        self.sock.bind(("127.0.0.1", 0))
        self.port = self.sock.getsockname()[1]
        self.sock.listen(16)
        self.sock.settimeout(0.2)
        self.app_log = Path(os.devnull)
        self.thread = threading.Thread(target=self._serve, daemon=True)
        self.thread.start()

    def _dispatch(self, command: str, args: object) -> object:
        if command == "get_control_port":
            return 7777
        if command == "get_lan_ip":
            return "192.168.1.24"
        if command == "get_screen_permission":
            return True
        if command == "get_input_permission":
            return True
        if command == "request_input_permission":
            return True
        if command == "get_status":
            return {"sessions": self.sessions}
        if command == "list_input_requests":
            return []
        if command == "list_pending_pairings":
            return self.pending
        if command == "list_paired_device_state":
            return {"revision": 4, "devices": self.devices}
        if command == "list_host_sources":
            return self.sources
        if command == "get_file_share":
            return self.file_share
        if command == "set_file_share":
            self.file_share = bool(args.get("enabled")) if isinstance(args, dict) else False
            return None
        if command == "list_share_queue":
            return self.share_queue
        if command == "remove_share_file":
            qid = args.get("queueId") if isinstance(args, dict) else None
            self.share_queue = [entry for entry in self.share_queue if entry["queueId"] != qid]
            return None
        if command == "get_experiments":
            return self.experiments
        if command == "set_experiments":
            if isinstance(args, dict) and isinstance(args.get("experiment"), dict):
                self.experiments = args["experiment"]
            return self.experiments
        if command == "set_session_quality":
            if isinstance(args, dict):
                for s in self.sessions:
                    if s["session"] == args.get("session"):
                        s["qualityOverride"] = args.get("quality")
            return None
        if command == "begin_pairing":
            return {
                "offer_id": "offer-live-99",
                "qr_payload": "leftcar://pair?host=192.168.1.24&port=7777&code=482913",
                "code": "482913",
                "expires_in_secs": 180,
            }
        if command == "cancel_pairing":
            return None
        if command == "approve_pending_pairing":
            offer_id = args.get("offerId") if isinstance(args, dict) else None
            self.pending = [p for p in self.pending if p["offer_id"] != offer_id]
            return None
        if command == "reject_pending_pairing":
            offer_id = args.get("offerId") if isinstance(args, dict) else None
            self.pending = [p for p in self.pending if p["offer_id"] != offer_id]
            return None
        if command == "set_source_grants":
            if not isinstance(args, dict) or not isinstance(args.get("sourceIds"), list):
                raise ValueError("invalid argument sourceIds")
            if not all(isinstance(s, str) for s in args["sourceIds"]):
                raise ValueError("sourceIds must contain strings")
            return {
                "credentialId": args.get("credentialId", "cred-1"),
                "stateRevision": 5,
                "sourceIds": args["sourceIds"],
                "revision": 3,
                "reviewRequired": False,
                "input": True,
            }
        if command == "get_clipboard_share":
            return self.clipboard_share
        if command == "set_clipboard_share":
            self.clipboard_share = bool(args.get("enabled")) if isinstance(args, dict) else False
            return self.clipboard_share
        if command == "get_privacy_settings":
            return self.privacy_curtain
        if command == "set_privacy_curtain":
            self.privacy_curtain = bool(args.get("enabled")) if isinstance(args, dict) else False
            return None
        if command == "get_streaming_badge":
            return self.streaming_badge
        if command == "set_streaming_badge":
            self.streaming_badge = bool(args.get("enabled")) if isinstance(args, dict) else False
            return self.streaming_badge
        if command == "get_wan_access":
            return self.wan_access
        if command == "set_wan_access":
            self.wan_access = bool(args.get("enabled")) if isinstance(args, dict) else False
            return None
        if command == "set_language":
            return None
        if command == "set_session_input":
            if isinstance(args, dict):
                for s in self.sessions:
                    if s["session"] == args.get("session"):
                        s["inputEnabled"] = bool(args.get("enabled"))
            return None
        if command == "force_stop_session":
            if isinstance(args, dict):
                self.sessions = [s for s in self.sessions if s["session"] != args.get("session")]
            return None
        raise KeyError(f"unknown command: {command}")

    def _handle(self, conn: socket.socket) -> None:
        try:
            with conn:
                conn.settimeout(2.0)
                reader = conn.makefile("r", encoding="utf-8", newline="\n")
                token_line = reader.readline()
                if token_line.strip() != self.token:
                    return
                while True:
                    req_line = reader.readline()
                    if not req_line:
                        break
                    req = json.loads(req_line)
                    cmd = req.get("command", "")
                    args = req.get("args")
                    with self.lock:
                        self.commands.append((cmd, args))
                    try:
                        result = self._dispatch(cmd, args)
                        reply = {"id": req.get("id", 1), "ok": True, "result": result}
                    except Exception as exc:
                        reply = {"id": req.get("id", 1), "ok": False, "error": str(exc)}
                    conn.sendall((json.dumps(reply) + "\n").encode("utf-8"))
        except Exception:
            pass

    def _serve(self) -> None:
        while not self.stop_event.is_set():
            try:
                conn, _ = self.sock.accept()
            except socket.timeout:
                continue
            except OSError:
                break
            with self.lock:
                self.connections += 1
            threading.Thread(target=self._handle, args=(conn,), daemon=True).start()

    def seen_commands(self) -> set[str]:
        with self.lock:
            return {cmd for cmd, _ in self.commands}

    def command_log(self) -> list[tuple[str, object]]:
        with self.lock:
            return list(self.commands)

    def close(self) -> None:
        self.stop_event.set()
        self.sock.close()


class TrayHarness:
    LIVE_DOT = [255, 80, 85, 190]

    def __init__(self, repo_root: Path, tmp_dir: Path):
        started = subprocess.run(
            ["dbus-daemon", "--session", "--fork", "--print-address=1", "--print-pid=1"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout.splitlines()
        self.address, self.pid = started[0], int(started[1])
        self.request = tmp_dir / "tray-request.jsonl"
        self.response = tmp_dir / "tray-response.jsonl"
        self.sequence = 0
        env = dict(os.environ, DBUS_SESSION_BUS_ADDRESS=self.address)
        self.watcher_log = tmp_dir / "tray-watcher.log"
        log = self.watcher_log.open("wb")
        self.watcher = subprocess.Popen(
            [sys.executable, str(repo_root / "tools/unikit-host-smoke-watcher.py"), str(self.request), str(self.response)],
            env=env,
            stdout=log,
            stderr=subprocess.STDOUT,
        )
        deadline = time.monotonic() + 10.0
        while time.monotonic() < deadline:
            names = subprocess.run(
                ["busctl", "--user", "call", "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "ListNames"],
                env=env,
                capture_output=True,
                text=True,
            ).stdout
            if "org.kde.StatusNotifierWatcher" in names:
                return
            time.sleep(0.1)
        raise RuntimeError("mock StatusNotifierWatcher did not take its name")

    def call(self, command: str, **arguments) -> dict:
        self.sequence += 1
        with self.request.open("a", encoding="utf-8") as handle_file:
            handle_file.write(json.dumps({"seq": self.sequence, "cmd": command, **arguments}) + "\n")
        deadline = time.monotonic() + 10.0
        while time.monotonic() < deadline:
            if self.response.exists():
                for line in self.response.read_text(encoding="utf-8").splitlines():
                    reply = json.loads(line)
                    if reply.get("seq") == self.sequence:
                        if "error" in reply:
                            raise RuntimeError(f"tray {command} failed: {reply['error']}")
                        return reply
            time.sleep(0.05)
        raise RuntimeError(f"tray {command} produced no reply")

    def wait_item(self, app_log: Path) -> str:
        deadline = time.monotonic() + 15.0
        while time.monotonic() < deadline:
            service = self.call("wait_item").get("service")
            if service:
                return service
            time.sleep(0.2)
        raise RuntimeError(
            "the app never registered a tray item\n"
            f"watcher: {self.watcher_log.read_text(encoding='utf-8', errors='replace')[-800:]}\n"
            f"app: {app_log.read_text(encoding='utf-8', errors='replace')[-2400:]}"
        )

    def close(self) -> None:
        self.watcher.terminate()
        try:
            self.watcher.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.watcher.kill()
        subprocess.run(["kill", str(self.pid)], check=False)


def wait_for_command(server: "PanelProtocolServer", command: str) -> None:
    deadline = time.monotonic() + 10.0
    while time.monotonic() < deadline:
        if any(seen == command for seen, _ in server.command_log()):
            return
        time.sleep(0.1)
    raise RuntimeError(
        f"panel never received {command}; commands={[cmd for cmd, _ in server.command_log()]}\n"
        f"app: {server.app_log.read_text(encoding='utf-8', errors='replace')[-2400:]}"
    )


def start_xvfb(xvfb_bin: str, width: int, height: int, log_path: Path):
    r_fd, w_fd = os.pipe()
    log = log_path.open("wb")
    proc = subprocess.Popen(
        [
            xvfb_bin,
            "-displayfd",
            str(w_fd),
            "-screen",
            "0",
            f"{width}x{height}x24",
            "-nolisten",
            "tcp",
            "-ac",
        ],
        pass_fds=(w_fd,),
        stdout=log,
        stderr=subprocess.STDOUT,
    )
    os.close(w_fd)
    buf = b""
    deadline = time.monotonic() + 10.0
    while b"\n" not in buf and time.monotonic() < deadline:
        chunk = os.read(r_fd, 64)
        if not chunk:
            break
        buf += chunk
    os.close(r_fd)
    display_num = buf.decode("ascii", errors="ignore").strip()
    if not display_num:
        proc.kill()
        log.close()
        raise RuntimeError(f"Xvfb failed to start; see {log_path}")
    return proc, log, f":{display_num}"


def find_top_window(lib, dpy: int) -> int:
    root = lib.XDefaultRootWindow(ctypes.c_void_p(dpy))
    root_ret = ctypes.c_ulong()
    parent_ret = ctypes.c_ulong()
    children_ptr = ctypes.POINTER(ctypes.c_ulong)()
    nchildren = ctypes.c_uint()
    if lib.XQueryTree(
        ctypes.c_void_p(dpy),
        ctypes.c_ulong(root),
        ctypes.byref(root_ret),
        ctypes.byref(parent_ret),
        ctypes.byref(children_ptr),
        ctypes.byref(nchildren),
    ) == 0:
        return 0
    try:
        if nchildren.value == 0:
            return 0
        return int(children_ptr[nchildren.value - 1])
    finally:
        if children_ptr:
            lib.XFree(children_ptr)


def click_x11(xtst, lib, dpy: int, x: int, y: int) -> None:
    xtst.XTestFakeMotionEvent(ctypes.c_void_p(dpy), 0, int(x), int(y), 0)
    xtst.XTestFakeButtonEvent(ctypes.c_void_p(dpy), 1, 1, 0)
    xtst.XTestFakeButtonEvent(ctypes.c_void_p(dpy), 1, 0, 0)
    lib.XFlush(ctypes.c_void_p(dpy))


def capture_x11(display: str, capture_path: Path) -> None:
    env = dict(os.environ, DISPLAY=display)
    subprocess.run(
        ["import", "-window", "root", str(capture_path)],
        env=env,
        check=True,
        timeout=15,
    )


def drive_x11_session(
    display: str,
    width: int,
    height: int,
    capture_path: Path | None,
    extra_clicks: list[tuple[int, int, Path | None]] | None = None,
    before_close: Callable[[], None] | None = None,
    close_window: bool = True,
) -> int:
    lib = ctypes.CDLL("libX11.so.6")
    lib.XOpenDisplay.restype = ctypes.c_void_p
    lib.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
    lib.XDefaultRootWindow.restype = ctypes.c_ulong
    lib.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
    lib.XInternAtom.restype = ctypes.c_ulong

    xtst = None
    if extra_clicks:
        try:
            xtst = ctypes.CDLL("libXtst.so.6")
        except OSError:
            xtst = None

    dpy = lib.XOpenDisplay(display.encode("ascii"))
    if not dpy:
        raise RuntimeError(f"Cannot connect to Xvfb display {display}")
    try:
        win = 0
        deadline = time.monotonic() + 15.0
        while not win and time.monotonic() < deadline:
            win = find_top_window(lib, dpy)
            if not win:
                time.sleep(0.1)
        if not win:
            raise RuntimeError("No UniKit Skia window appeared on Xvfb")

        lib.XMoveResizeWindow(ctypes.c_void_p(dpy), ctypes.c_ulong(win), 0, 0, width, height)
        lib.XFlush(ctypes.c_void_p(dpy))
        time.sleep(1.2)

        if capture_path is not None:
            capture_x11(display, capture_path)

        if xtst is not None and extra_clicks:
            for cx, cy, shot in extra_clicks:
                click_x11(xtst, lib, dpy, cx, cy)
                time.sleep(0.7)
                if shot is not None:
                    capture_x11(display, shot)

        if before_close is not None:
            time.sleep(1.2)
            before_close()
        if not close_window:
            return win

        wm_protocols = lib.XInternAtom(ctypes.c_void_p(dpy), b"WM_PROTOCOLS", 0)
        wm_delete = lib.XInternAtom(ctypes.c_void_p(dpy), b"WM_DELETE_WINDOW", 0)

        class XClientMessageEvent(ctypes.Structure):
            _fields_ = [
                ("type", ctypes.c_int),
                ("serial", ctypes.c_ulong),
                ("send_event", ctypes.c_int),
                ("display", ctypes.c_void_p),
                ("window", ctypes.c_ulong),
                ("message_type", ctypes.c_ulong),
                ("format", ctypes.c_int),
                ("data", ctypes.c_long * 5),
            ]

        event = XClientMessageEvent()
        event.type = 33
        event.send_event = 1
        event.display = dpy
        event.window = win
        event.message_type = wm_protocols
        event.format = 32
        event.data[0] = wm_delete
        lib.XSendEvent(ctypes.c_void_p(dpy), ctypes.c_ulong(win), 0, 0, ctypes.byref(event))
        lib.XFlush(ctypes.c_void_p(dpy))
        return win
    finally:
        lib.XCloseDisplay(ctypes.c_void_p(dpy))


def run_viewport_check(
    repo_root: Path,
    xvfb_bin: str,
    width: int,
    height: int,
    screenshot_path: Path,
    offline: bool = False,
    first_run: bool = False,
    extra_clicks: list[tuple[int, int, Path | None]] | None = None,
    before_close: Callable[[PanelProtocolServer, "TrayHarness | None"], None] | None = None,
    with_tray: bool = False,
    close_window: bool = True,
) -> dict:
    with tempfile.TemporaryDirectory(prefix="leftcar-unikit-smoke-") as tmp:
        tmp_dir = Path(tmp)
        token = "smoke-panel-token-2027"
        server = None if offline else PanelProtocolServer(token, first_run=first_run)
        token_file = tmp_dir / "panel-token"
        port_file = tmp_dir / "panel-port"
        store_file = tmp_dir / "viewer-computers.json"
        if server is not None:
            token_file.write_text(token, encoding="utf-8")
            port_file.write_text(str(server.port), encoding="utf-8")
        store_file.write_text(
            json.dumps([{"name": "Studio Mac", "host": "127.0.0.1", "port": server.port if server else 7777}]),
            encoding="utf-8",
        )

        tray = TrayHarness(repo_root, tmp_dir) if with_tray else None
        xvfb_proc, xvfb_log, display = start_xvfb(xvfb_bin, width, height, tmp_dir / "xvfb.log")
        app_log = tmp_dir / "app.log"
        app_proc = None
        try:
            env = dict(os.environ)
            for key in ("WAYLAND_DISPLAY", "WAYLAND_SOCKET"):
                env.pop(key, None)
            env["DBUS_SESSION_BUS_ADDRESS"] = (
                tray.address if tray is not None else f"unix:path={tmp_dir}/no-session-bus"
            )
            env.update(
                {
                    "DISPLAY": display,
                    "LEFTCAR_AUTO_START_HOSTD": "0",
                    "LEFTCAR_PANEL_TOKEN_FILE": str(token_file),
                    "LEFTCAR_PANEL_PORT_FILE": str(port_file),
                    "LEFTCAR_VIEWER_STORE_FILE": str(store_file),
                }
            )
            with app_log.open("wb") as out:
                app_proc = subprocess.Popen(
                    ["bun", "run", "host:unikit:run"],
                    cwd=str(repo_root),
                    env=env,
                    stdout=out,
                    stderr=subprocess.STDOUT,
                )
                if server is not None:
                    required = {
                        "get_control_port",
                        "get_status",
                        "list_pending_pairings",
                        "list_paired_device_state",
                        "list_host_sources",
                        "get_file_share",
                        "list_share_queue",
                    }
                    deadline = time.monotonic() + 20.0
                    while time.monotonic() < deadline and app_proc.poll() is None:
                        if required.issubset(server.seen_commands()):
                            break
                        time.sleep(0.1)
                else:
                    time.sleep(1.5)

                time.sleep(0.8)
                if server is not None:
                    server.app_log = app_log
                drive_x11_session(
                    display,
                    width,
                    height,
                    screenshot_path,
                    extra_clicks=extra_clicks,
                    before_close=None if server is None or before_close is None else lambda: before_close(server, tray),
                    close_window=close_window,
                )
                exit_code = app_proc.wait(timeout=10)
            log_text = app_log.read_text(encoding="utf-8", errors="replace")
            log = server.command_log() if server is not None else []
            return {
                "viewport": f"{width}x{height}",
                "offline": offline,
                "firstRun": first_run,
                "exitCode": exit_code,
                "connections": server.connections if server is not None else 0,
                "commands": sorted({cmd for cmd, _ in log}),
                "commandCount": len(log),
                "beginPairing": sum(1 for cmd, _ in log if cmd == "begin_pairing"),
                "cancelPairing": sum(1 for cmd, _ in log if cmd == "cancel_pairing"),
                "screenshot": str(screenshot_path),
                "screenshotBytes": screenshot_path.stat().st_size if screenshot_path.exists() else 0,
                "logTail": log_text[-600:],
            }
        finally:
            if app_proc is not None and app_proc.poll() is None:
                app_proc.kill()
                app_proc.wait()
            xvfb_proc.terminate()
            try:
                xvfb_proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                xvfb_proc.kill()
            xvfb_log.close()
            if server is not None:
                server.close()
            if tray is not None:
                tray.close()


def run_real_hostd_check(repo_root: Path, xvfb_bin: str, hostd_bin: Path, screenshot_path: Path) -> dict:
    with tempfile.TemporaryDirectory(prefix="leftcar-real-hostd-") as tmp:
        tmp_dir = Path(tmp)
        runtime_dir = tmp_dir / "runtime"
        config_dir = tmp_dir / "config"
        data_dir = tmp_dir / "data"
        runtime_dir.mkdir(mode=0o700)
        config_dir.mkdir(mode=0o700)
        data_dir.mkdir(mode=0o700)
        token_file = runtime_dir / "leftcar" / "panel-token"
        port_file = runtime_dir / "leftcar" / "panel-port"
        store_file = data_dir / "viewer-computers.json"

        xvfb_proc, xvfb_log, display = start_xvfb(xvfb_bin, 1120, 760, tmp_dir / "xvfb.log")
        app_log = tmp_dir / "app.log"
        app_proc = None
        try:
            env = dict(os.environ)
            for key in ("WAYLAND_DISPLAY", "WAYLAND_SOCKET"):
                env.pop(key, None)
            env.update(
                {
                    "DISPLAY": display,
                    "DBUS_SESSION_BUS_ADDRESS": f"unix:path={tmp_dir}/no-session-bus",
                    "XDG_RUNTIME_DIR": str(runtime_dir),
                    "XDG_CONFIG_HOME": str(config_dir),
                    "XDG_DATA_HOME": str(data_dir),
                    "LEFTCAR_AUTO_START_HOSTD": "1",
                    "LEFTCAR_HOSTD_BIN": str(hostd_bin),
                    "LEFTCAR_PANEL_TOKEN_FILE": str(token_file),
                    "LEFTCAR_PANEL_PORT_FILE": str(port_file),
                    "LEFTCAR_VIEWER_STORE_FILE": str(store_file),
                }
            )
            with app_log.open("wb") as out:
                app_proc = subprocess.Popen(
                    ["bun", "run", "host:unikit:run"],
                    cwd=str(repo_root),
                    env=env,
                    stdout=out,
                    stderr=subprocess.STDOUT,
                )
                deadline = time.monotonic() + 20.0
                while time.monotonic() < deadline and app_proc.poll() is None:
                    if token_file.is_file() and port_file.is_file():
                        break
                    time.sleep(0.15)
                time.sleep(1.5)
                drive_x11_session(display, 1120, 760, screenshot_path)
                exit_code = app_proc.wait(timeout=10)

            panel_port = int(port_file.read_text().strip()) if port_file.is_file() else 0
            log_text = app_log.read_text(encoding="utf-8", errors="replace")
            return {
                "name": "real-hostd",
                "hostdBin": str(hostd_bin),
                "exitCode": exit_code,
                "panelPortCreated": panel_port,
                "tokenCreated": token_file.is_file(),
                "screenshot": str(screenshot_path),
                "screenshotBytes": screenshot_path.stat().st_size if screenshot_path.exists() else 0,
                "logTail": log_text[-600:],
            }
        finally:
            if app_proc is not None and app_proc.poll() is None:
                app_proc.kill()
                app_proc.wait()
            xvfb_proc.terminate()
            try:
                xvfb_proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                xvfb_proc.kill()
            xvfb_log.close()


def tray_quit_gate(item: dict) -> str | None:
    tray = item.get("tray") or {}
    before = tray.get("idle") or {}
    if not tray.get("quitClicked"):
        return "wide-tray-quit: the tray quit command was never sent"
    if before.get("tooltipDescription") != "공유 중 · 화면 1개":
        return f"wide-tray-quit: sharing tooltip was {before.get('tooltipDescription')!r}"
    if before.get("dotPixel") != TrayHarness.LIVE_DOT:
        return "wide-tray-quit: sharing icon must carry the live dot"
    return None


def tray_stop_gate(item: dict) -> str | None:
    tray = item.get("tray") or {}
    sharing, stopped = tray.get("sharing") or {}, tray.get("stopped") or {}
    name = item.get("name")
    if sharing.get("dotPixel") != TrayHarness.LIVE_DOT or sharing.get("tooltipDescription") != "공유 중 · 화면 1개":
        return f"{name}: tray did not report sharing: {sharing}"
    if {label for _, label in sharing.get("menu", [])} != {
        "화면 공유 관리",
        "연결 코드 만들기…",
        "모든 공유 중지",
        "Leftcar Host 종료",
    }:
        return f"{name}: sharing tray menu was {sharing.get('menu')}"
    if "force_stop_session" not in item["commands"]:
        return f"{name}: the tray stop command never reached the panel"
    if stopped.get("dotPixel") == TrayHarness.LIVE_DOT or stopped.get("tooltipDescription") != "연결 요청 1건 승인 대기":
        return f"{name}: tray did not follow the stop: {stopped}"
    if {label for _, label in stopped.get("menu", [])} != {
        "화면 공유 관리",
        "연결 코드 만들기…",
        "Leftcar Host 종료",
    }:
        return f"{name}: stopped tray menu was {stopped.get('menu')}"
    return None


def failed(reason: str) -> int:
    print(f"smoke gate failed: {reason}", file=sys.stderr)
    return 1


def snapshot_gate(item: dict) -> str | None:
    required = {
        "get_control_port",
        "get_status",
        "list_pending_pairings",
        "list_paired_device_state",
        "list_host_sources",
        "get_file_share",
        "list_share_queue",
    }
    name = item.get("name")
    missing = required - set(item["commands"])
    if missing:
        return f"{name}: panel commands never reached the daemon: {sorted(missing)}"
    if name == "wide-tray-stop":
        return tray_stop_gate(item)
    before_close = item.get("beforeClose") or {}
    if not before_close:
        return None
    if before_close["cancelPairing"] != 0 or before_close["beginPairing"] != 1:
        return f"{name}: pairing offer did not survive the language change: {before_close}"
    if not {"set_language", "begin_pairing"} <= set(before_close["commands"]):
        return f"{name}: language toggle or pairing was never exercised: {before_close}"
    if item.get("cancelPairingAtClose") != 1:
        return (
            f"{name}: closing the window must cancel the pairing offer exactly once, "
            f"got {item.get('cancelPairingAtClose')}"
        )
    return None


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out-dir", required=True)
    parser.add_argument("--real-hostd", action="store_true")
    args = parser.parse_args()

    repo_root = Path(__file__).resolve().parent.parent
    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    xvfb_bin = find_xvfb()

    results = []
    tab_clicks = [
        (110, 128, out_dir / "wide-pairing.png"),
        (330, 412, out_dir / "wide-pairing-qr.png"),
        (110, 178, out_dir / "wide-viewer.png"),
        (110, 228, out_dir / "wide-settings.png"),
        (37, 726, out_dir / "wide-en-settings.png"),
        (110, 128, out_dir / "wide-en-pairing.png"),
    ]
    cases = [
        ("wide-active", 1120, 760, False, False, tab_clicks),
        ("wide-tray-stop", 1120, 760, False, False, None),
        ("narrow-active", 560, 780, False, False, None),
        ("wide-first-run", 1120, 760, False, True, None),
        ("narrow-first-run", 560, 780, False, True, None),
        ("offline", 960, 680, True, False, None),
    ]
    def record_before_close(server: PanelProtocolServer, tray: TrayHarness | None) -> None:
        log = server.command_log()
        before_close["commands"] = sorted({cmd for cmd, _ in log})
        before_close["cancelPairing"] = sum(1 for cmd, _ in log if cmd == "cancel_pairing")
        before_close["beginPairing"] = sum(1 for cmd, _ in log if cmd == "begin_pairing")

    def record_tray_stop(server: PanelProtocolServer, tray: TrayHarness | None) -> None:
        assert tray is not None
        tray.wait_item(server.app_log)
        tray_report["sharing"] = tray.call("inspect")
        clicked = tray.call("click", label="모든 공유 중지")
        if not clicked.get("ok"):
            raise RuntimeError(f"tray stop click was rejected: {clicked}")
        wait_for_command(server, "force_stop_session")
        deadline = time.monotonic() + 10.0
        while time.monotonic() < deadline:
            tray_report["stopped"] = tray.call("inspect")
            if (
                tray_report["stopped"]["dotPixel"] != TrayHarness.LIVE_DOT
                and tray_report["stopped"]["tooltipDescription"] == "연결 요청 1건 승인 대기"
            ):
                break
            time.sleep(0.2)
        record_before_close(server, tray)

    def quit_from_tray(server: PanelProtocolServer, tray: TrayHarness | None) -> None:
        assert tray is not None
        tray.wait_item(server.app_log)
        tray_report["idle"] = tray.call("inspect")
        tray.call("activate")
        tray.call("click", label="Leftcar Host 종료")
        tray_report["quitClicked"] = True

    for name, width, height, offline, first_run, clicks in cases:
        shot = out_dir / f"{name}.png"
        before_close: dict[str, object] = {}
        tray_report: dict[str, object] = {}
        result = run_viewport_check(
            repo_root,
            xvfb_bin,
            width,
            height,
            shot,
            offline=offline,
            first_run=first_run,
            extra_clicks=clicks,
            before_close=(
                record_tray_stop
                if name == "wide-tray-stop"
                else record_before_close if clicks else None
            ),
            with_tray=name == "wide-tray-stop",
        )
        result["name"] = name
        result["beforeClose"] = before_close
        result["cancelPairingAtClose"] = result["cancelPairing"] - int(
            before_close.get("cancelPairing", 0)
        )
        if name == "wide-tray-stop":
            result["tray"] = tray_report
        results.append(result)

    before_close = {}
    tray_report = {}
    result = run_viewport_check(
        repo_root,
        xvfb_bin,
        1120,
        760,
        out_dir / "wide-tray-quit.png",
        before_close=quit_from_tray,
        with_tray=True,
        close_window=False,
    )
    result["name"] = "wide-tray-quit"
    result["beforeClose"] = before_close
    result["tray"] = tray_report
    results.append(result)

    if args.real_hostd:
        hostd_bin = find_real_hostd(repo_root)
        if hostd_bin is None:
            raise RuntimeError("--real-hostd requested but leftcar-hostd binary was not found")
        results.append(
            run_real_hostd_check(repo_root, xvfb_bin, hostd_bin, out_dir / "wide-real-hostd.png")
        )

    print(json.dumps(results, indent=2, ensure_ascii=False))

    for item in results:
        name = item.get("name")
        if item["exitCode"] != 0 or item["screenshotBytes"] <= 0:
            return failed(f"{name}: exitCode {item['exitCode']}, screenshot {item['screenshotBytes']} bytes")
        if name == "real-hostd":
            if not item.get("tokenCreated") or not item.get("panelPortCreated"):
                return failed(f"{name}: leftcar-hostd did not create the panel token and port")
            continue
        if item["offline"]:
            continue
        if name == "wide-tray-quit":
            reason = tray_quit_gate(item)
            if reason:
                return failed(reason)
            continue
        reason = snapshot_gate(item)
        if reason:
            return failed(reason)
    return 0


if __name__ == "__main__":
    sys.exit(main())
