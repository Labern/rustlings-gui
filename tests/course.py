"""Run the installed GUI against a disposable copy of the official course."""
import base64
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time
import urllib.request

EXE = "rustlings-gui.exe" if os.name == "nt" else "rustlings-gui"
BINARY = os.environ.get("GUI_BINARY") or str(Path("target/release", EXE).resolve())
os.environ["TERM"] = "xterm-256color"


def check_windows_gui(child):
    import ctypes
    from ctypes import wintypes

    ui = ctypes.windll.user32
    ui.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
    ui.FindWindowW.restype = wintypes.HWND
    ui.IsWindowVisible.argtypes = [wintypes.HWND]
    ui.IsZoomed.argtypes = [wintypes.HWND]
    ui.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
    pid = wintypes.DWORD()
    for _ in range(300):
        # The editor sets this title only after WebView2 has loaded the exercise.
        window = ui.FindWindowW(None, "intro1.rs — Rustlings")
        if window and ui.IsWindowVisible(window):
            ui.GetWindowThreadProcessId(window, ctypes.byref(pid))
            if pid.value == child.pid:
                assert ui.IsZoomed(window), "The native window did not open maximised"
                print("Windows displayed intro1.rs in a maximised window.")
                return
        if child.poll() is not None:
            break
        time.sleep(0.1)
    raise AssertionError("Windows did not display the first exercise")


def run(course):
    invite = course.parent / "connection"
    child = subprocess.Popen(
        [BINARY, "--test-connection", str(invite)], cwd=course
    )
    try:
        for _ in range(200):
            if invite.is_file() or child.poll() is not None:
                break
            time.sleep(0.1)
        host, pin = invite.read_text().split("/#connect=")
        icon = Path(__file__).resolve().parents[1] / "icons/rustlings-gui.ico"
        with urllib.request.urlopen(host + "/favicon.ico", timeout=10) as response:
            assert response.read() == icon.read_bytes()
        if os.name == "nt":
            check_windows_gui(child)

        def post(route, key, data):
            req = urllib.request.Request(
                host + route, json.dumps(data).encode(),
                headers={"Origin": host, "X-Session": key, "Content-Type": "application/json"},
            )
            with urllib.request.urlopen(req, timeout=20) as response:
                return json.load(response)

        session = post("/connect", pin, {})["key"]

        def api(action, **args):
            return post("/api", session, dict(action=action, **args))

        def wait(mode, name, passed=False):
            deadline = time.monotonic() + 70
            while True:
                state = api("poll", cursor=0, revision=0, file_revision=0)
                file = state["file"]
                if (state["mode"] == mode and state["passed"] == passed
                        and file["path"].endswith(name + ".rs")):
                    print(name, mode, file["completed"], flush=True)
                    return file
                if time.monotonic() > deadline or state["mode"] == "stopped":
                    out = base64.b64decode(state["output"]).decode(errors="replace")
                    raise AssertionError((name, state["mode"], state["notice"], repr(out[-1200:])))
                time.sleep(0.12)

        wait("welcome", "intro1")
        api("key", key="\r")
        wait("ready", "intro1", True)
        api("key", key="n")
        f = wait("ready", "intro2")
        assert f["completed"] == 1
        api("save", path=f["path"], base=f["text"], text=f["text"].replace("printline!", "println!"))
        assert wait("ready", "intro2", True)["completed"] == 1
        api("key", key="n")
        assert wait("ready", "variables1")["completed"] == 2
        api("key", key="q")
    finally:
        child.terminate()
        child.wait(timeout=10)


with tempfile.TemporaryDirectory(prefix="Rustlings GUI ") as temp:
    root = Path(temp)
    wrong = subprocess.run([BINARY], cwd=root, capture_output=True, timeout=10)
    assert wrong.returncode != 0 and b"No Rustlings course" in wrong.stderr
    subprocess.run(["rustlings", "init"], cwd=root, input=b"\n", check=True)
    course = root / "rustlings"
    run(course)
    saved = (course / ".rustlings-state.txt").read_text().strip().splitlines()
    assert saved[2] == "variables1" and saved[4:] == ["intro1", "intro2"]
    hint = subprocess.check_output(["rustlings", "hint"], cwd=course)
    assert hint == subprocess.check_output(["rustlings", "hint", "variables1"], cwd=course)
    print("Rustlings resumed the GUI's saved exercise.")
