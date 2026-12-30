"""Input for render.sh. Refuse to run outside its private Xvfb session."""
from ctypes import CDLL, c_void_p
import os
from pathlib import Path
import re
import subprocess
import sys
import time

home = Path.home()
if (home.parent != Path.cwd() / 'build' or not home.name.startswith('test.')
        or os.environ['XDG_RUNTIME_DIR'] != str(home / 'run')
        or not (home / 'bus.conf').exists()):
    sys.exit('Only run inside render.sh')
tree = subprocess.check_output(['xwininfo', '-root', '-tree'], text=True)
match = re.search(r'(0x[0-9a-f]+) "Smithay": \("cosmic-comp" "cosmic-comp"\) +1280x800', tree)
if not match:
    sys.exit('Missing isolated test compositor')
lib = CDLL('libX11.so.6')
lib.XOpenDisplay.restype = c_void_p
display = c_void_p(lib.XOpenDisplay(None))
assert display
lib.XSetInputFocus(display, int(match[1], 16), 1, 0)
lib.XSync(display, 0)
xt = CDLL('libXtst.so.6')
positions = {
    "menu": (100, 205), "pin": (112, 275), "hide": (112, 235),
    "hover": (1177, 212), "inside": (100, 120), "outside": (100, 46),
}
action = sys.argv[1]
x, y = positions.get(action, (535, 50))
xt.XTestFakeMotionEvent(display, -1, x, y, 0)
lib.XSync(display, 0)
time.sleep(.08)
if action != 'hover':
    if action in positions:
        send, codes = xt.XTestFakeButtonEvent, [3 if action == 'menu' else 1]
    else:
        send = xt.XTestFakeKeyEvent
        codes = [lib.XKeysymToKeycode(display, lib.XStringToKeysym(k.encode()))
                 for k in action.split('+')]
        assert all(codes)
    for pressed in (1, 0):
        for code in codes if pressed else reversed(codes):
            send(display, code, pressed, 0)
        lib.XFlush(display)
        time.sleep(.065)
lib.XCloseDisplay(display)
