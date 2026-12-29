"""Check quick release against real layer buffer submissions on a private bus.

Run in COSMIC with open windows. Reverse the first step before confirming so
the test does not deliberately activate a different application.
"""
import os
from pathlib import Path
import re
import subprocess
import sys
import threading
import time

if sys.argv[1:2] != ["--private"]:
    os.execvp("dbus-run-session", ["dbus-run-session", "--", sys.executable,
                                  __file__, "--private", *sys.argv[1:]])

binary = Path(sys.argv[2]).resolve()
server = subprocess.Popen([binary], text=True, stderr=subprocess.PIPE,
    env=dict(os.environ, RUST_LOG="cosmic_switcher=debug", WAYLAND_DEBUG="client"))
ready = threading.Event()
closed = threading.Event()
events = []
errors = []


def observe():
    surface = None
    for line in server.stderr:
        if "Ready with" in line:
            ready.set()
        if "panicked" in line or "Protocol error" in line:
            errors.append(line.strip())
        if ".get_layer_surface(" in line and '"cosmic-switcher"' in line:
            surface = re.search(r'wl_surface[#@]\d+', line)[0]
            record("create")
        elif surface and surface + ".attach(wl_buffer" in line:
            record("buffer")
        elif surface and surface + ".destroy()" in line:
            record("destroy")
            surface = None
            closed.set()
        elif "set_keyboard_interactivity(0)" in line:
            record("passive")
        elif surface and surface + ".set_input_region(wl_region" in line:
            record("input-region")
        elif "Activating window" in line:
            record("activate")
        elif "Drawn " in line and "content=true" in line:
            record("content")
        elif "Received preview" in line:
            record("preview")


def record(key):
    events.append((key, time.monotonic()))


def send(action):
    subprocess.run(["busctl", "--user", "--timeout=2", "call",
                    "local.cosmic.Switcher", "/local/cosmic/Switcher",
                    "org.freedesktop.DbusActivation", "ActivateAction",
                    "sasa{sv}", action, "0", "0"], check=True)


def tap(step, release):
    send(step)
    send(step + "-prev")
    send(release)


def elapsed(a, b):
    times = {}
    for key, stamp in events:
        times.setdefault(key, stamp)
    return times[b] - times[a]


threading.Thread(target=observe, daemon=True).start()
try:
    assert ready.wait(8)
    time.sleep(.4)
    for step, release in [("mapped-windows", "windows-commit"), ("mapped", "commit")]:
        events.clear()
        closed.clear()
        tap(step, release)
        assert closed.wait(3), events
        keys = [key for key, _ in events]
        assert keys.count("activate") == 1 and "passive" in keys, keys
        assert "input-region" in keys and elapsed("activate", "destroy") >= .12, events
        assert ("preview" in keys) == (step == "mapped-windows"), keys
        assert "content" in keys and elapsed("buffer", "destroy") >= .15, events
        print(f"{step}: first buffer {elapsed('create', 'buffer')*1000:.0f} ms, "
              f"visible {elapsed('buffer', 'destroy')*1000:.0f} ms")
        time.sleep(.1)

    for step, release in [("mapped", "commit"), ("mapped-windows", "windows-commit")]:
        events.clear()
        closed.clear()
        for _ in range(3):
            tap(step, release)
            send(release)  # Duplicate release must never activate twice.
            time.sleep(.045)
        assert closed.wait(2), events
        assert sum(k == "activate" for k, _ in events) == 3, events
        assert sum(k == "create" for k, _ in events) == 1, events
        assert sum(k == "content" for k, _ in events) >= 1, events
        print(f"{step}: three quick taps reused one overlay")

    # Reopen while a quick tap is still visible. Old timers and the other
    # modifier's release must not dismiss the new selection.
    closed.clear()
    events.clear()
    tap("mapped", "commit")
    time.sleep(.065)
    send("mapped-windows")
    send("commit")
    assert not closed.wait(1.1), events
    send("cancel")
    assert closed.wait(2), events
    assert sum(k == "activate" for k, _ in events) == 1, events
    assert not errors and server.poll() is None, errors
    print("Rapid reopen, independent releases and cancellation passed")
finally:
    server.terminate()
    server.wait(timeout=4)
