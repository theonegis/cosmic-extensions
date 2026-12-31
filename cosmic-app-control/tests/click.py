"""Exercise the panel with one disposable, deliberately hung GTK application."""
from ctypes import CDLL, c_void_p
import os
from pathlib import Path
import re
import subprocess
import time

root = Path(os.environ["XDG_RUNTIME_DIR"])
assert "/build/display-" in str(root) and Path.home() == root
lib = CDLL("libX11.so.6")
lib.XOpenDisplay.restype = c_void_p
display = c_void_p(lib.XOpenDisplay(None))
tree = subprocess.check_output(["xwininfo", "-root", "-tree"], text=True)
win = re.search(r'(0x[0-9a-f]+) "Smithay"', tree)
assert win and display
lib.XSetInputFocus(display, int(win[1], 16), 1, 0)
xt = CDLL("libXtst.so.6")


def sync(delay=.06):
    lib.XSync(display, 0)
    time.sleep(delay)


def move(x, y):
    xt.XTestFakeMotionEvent(display, -1, x, y, 0)
    sync()


def shot(name):
    sync(.45)
    subprocess.run(["import", "-window", "root", root / (name + ".png")], check=True)


def click(x, y):
    move(x, y)
    sync(.22)
    for state in (1, 0):
        xt.XTestFakeButtonEvent(display, 1, state, 0)
        sync(.17)


def open_panel():
    # Cross the popup and layer surface boundaries before pressing the icon.
    for x, y in [(640, 390), (180, 70), (14, 12), (17, 15)]:
        move(x, y)
        sync(.45)
    click(20, 16)
    sync(3.5)


def check():
    return subprocess.check_output(["cosmic-app-control", "--check"], text=True).strip()


def fixture():
    found = check()
    match = re.fullmatch(r'example.fixture 1 Some\(\("(\d+)", 2\)\)', found)
    assert match, found
    pid = int(match[1])
    assert Path(f"/proc/{pid}/exe").readlink() == root / "fixture"
    return pid


original = fixture()
assert "blocked" in (root / "fixture.log").read_text()
open_panel()
shot("list")
click(105, 125)
click(244, 202)
shot("confirm")
click(170, 215)
sync(.6)
assert fixture() == original
click(244, 202)
sync(.6)
click(263, 215)
sync(3)
shot("relaunched")
assert fixture() != original
open_panel()
shot("reopen")
click(105, 125)
click(312, 202)
sync(.6)
shot("quit")
click(287, 215)
sync(1)
shot("empty")
assert not check()
for exe in Path("/proc").glob("[0-9]*/exe"):
    try:
        assert exe.readlink() != root / "fixture"
    except OSError:
        continue
print("cancel, restart, quit passed")
