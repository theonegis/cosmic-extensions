import os
if not os.environ.get("HOME","").startswith("/tmp/window-test-") or not os.environ.get("DISPLAY","").startswith(":"):
    raise SystemExit("Requires test.sh isolated session")
from ctypes import *
import subprocess,time
x=CDLL('libX11.so.6')
t=CDLL('libXtst.so.6')
x.XOpenDisplay.restype=c_void_p
d=c_void_p(x.XOpenDisplay(None))
w=int(subprocess.check_output(["xwininfo","-name","Smithay"]).decode().split("Window id: ")[1].split()[0],16)
x.XSetInputFocus(d,w,2,0)
x.XSync(d,0)
import sys
a,b = {"toggle": (133,58), "left": (133,113), "right": (133,114)}[sys.argv[1]] if len(sys.argv)>1 else (64,70)
for key,down in [(a,1),(b,1),(b,0),(a,0)]:
 t.XTestFakeKeyEvent(d,key,down,30)
 x.XSync(d,0)
time.sleep(.65)
