"""Drive only the isolated Xvfb seat created by nested.sh."""
from ctypes import CDLL, c_void_p
from pathlib import Path
import subprocess
import sys

assert Path.home().parent == Path('/tmp') and Path.home().name.startswith('dam-shell-test-')
x = CDLL('libX11.so.6')
x.XOpenDisplay.restype = c_void_p
t = CDLL('libXtst.so.6')
d = c_void_p(x.XOpenDisplay(None))
win = int(subprocess.check_output(["xwininfo", "-name", "Smithay"]).decode().split("Window id: ")[1].split()[0],16)
x.XSetInputFocus(d,win,2,0)
if sys.argv[1]=='key':
    for value in (1,0):
        t.XTestFakeKeyEvent(d,int(sys.argv[2]),value,75)
else:
    start, sy, end, ey = map(int,sys.argv[1:])
    # The first absolute move from the desktop edge only enters the layer.
    t.XTestFakeMotionEvent(d,0,start-10,sy,80)
    t.XTestFakeMotionEvent(d,0,start,sy,100)
    t.XTestFakeButtonEvent(d,1,1,100)
    for i in range(1,6):
        t.XTestFakeMotionEvent(d,0,start+(end-start)*i//5,sy+(ey-sy)*i//5,60)
    t.XTestFakeButtonEvent(d,1,0,140)
x.XSync(d,0)
