"""Integration test: repeated preview capture must not disconnect Wayland.
Run on a COSMIC desktop with open windows. Uses a private session bus.
"""
import os
from pathlib import Path
import subprocess
import sys
import threading
import time


def test_preview(binary, rounds):
    env = dict(os.environ, RUST_LOG="cosmic_switcher=debug", WAYLAND_DEBUG="client")
    server = subprocess.Popen([binary], env=env, stderr=subprocess.PIPE, text=True)
    ready = threading.Event()
    preview = threading.Event()
    dismissed = threading.Event()
    errors = []
    frames = []

    def monitor():
        for line in server.stderr:
            if "Ready with" in line:
                ready.set()
            if "Received preview" in line:
                frames.append(time.monotonic())
                preview.set()
            if "Dismissed Windows" in line:
                dismissed.set()
            if "panicked" in line or "Protocol error" in line:
                errors.append(line.strip())

    reader = threading.Thread(target=monitor, daemon=True)
    reader.start()

    def check():
        if errors or server.poll() is not None:
            raise RuntimeError(f"preview process failed: {errors[:3]}, status {server.poll()}")

    def send(action):
        check()
        subprocess.run(["busctl", "--user", "--timeout=2", "call",
                        "local.cosmic.Switcher", "/local/cosmic/Switcher",
                        "org.freedesktop.DbusActivation", "ActivateAction",
                        "sasa{sv}", action, "0", "0"], check=True)

    try:
        assert ready.wait(5), "backend failed to initialize"
        for i in range(rounds):
            dismissed.clear()
            preview.clear()
            send("manual")
            preview.wait(1)
            check()
            assert preview.is_set(), f"no preview on round {i+1}"
            send("manual-prev")
            time.sleep(0.5 if i == 0 else 0.08)
            check()
            assert not dismissed.is_set(), "overlay dismissed before cancel"
            send("cancel")
            assert dismissed.wait(1), "overlay did not close"
            time.sleep(0.04)
        check()
        print(f"{rounds} preview sessions passed, {len(frames)} initial frames")
    finally:
        server.terminate()
        server.wait(timeout=3)
        reader.join(timeout=1)


if __name__ == "__main__":
    if sys.argv[1:2] != ["--private"]:
        os.execvp("dbus-run-session", ["dbus-run-session", "--", sys.executable,
                  __file__, "--private", *sys.argv[1:]])
    test_preview(Path(sys.argv[2]).resolve(), int(sys.argv[3]))
