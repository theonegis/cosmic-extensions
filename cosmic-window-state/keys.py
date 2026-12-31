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
if sys.argv[1:] == ['nudge']:
    from PIL import ImageGrab

    def send(*events):
        for key,down in events:
            t.XTestFakeKeyEvent(d,key,down,15)
        x.XSync(d,0)
        time.sleep(.16)

    def rect():
        im = ImageGrab.grab(xdisplay=os.environ['DISPLAY'])
        # The isolated GTK fixture is the only white surface.
        return im.getchannel('R').point(lambda value: 255 if value > 245 else 0).getbbox()

    def tap(key):
        send((133,1),(50,1),(key,1),(key,0),(50,0),(133,0))

    initial = rect()
    print('Floating:',initial,flush=True)
    # The focus outline can cover one pixel on each side.
    assert initial and 538 <= initial[2]-initial[0] <= 540 and 418 <= initial[3]-initial[1] <= 420
    for key, dx, dy in [(114,8,0),(113,-8,0),(116,0,8),(111,0,-8)]:
        a1,b1,a2,b2 = rect()
        tap(key)
        after = rect()
        print('Step:',key,after,flush=True)
        assert after == (a1+dx,b1+dy,a2+dx,b2+dy)
    assert rect() == initial
    send((133,1),(50,1),(114,1))
    time.sleep(.42)
    send((50,0))
    held = rect()
    time.sleep(.22)
    assert rect() == held
    send((114,0),(133,0))
    delta = held[0]-initial[0]
    print('Held:',delta,flush=True)
    assert delta > 8 and delta % 8 == 0 and held[2]-initial[2] == delta
    assert rect() == held and held[1::2] == initial[1::2]
    send((133,1),(58,1),(58,0),(133,0))
    time.sleep(.45)
    maximized = rect()
    assert maximized[2]-maximized[0] > 1000
    tap(113)
    assert rect() == maximized
    send((133,1),(113,1),(113,0),(133,0))
    time.sleep(.45)
    snapped = rect()
    assert snapped[2]-snapped[0] <= 640 and snapped[3]-snapped[1] > 450
    tap(114)
    assert rect() == snapped
    print('Nudge PASS')
    sys.exit()
a,b = {"toggle": (133,58), "left": (133,113), "right": (133,114)}[sys.argv[1]] if len(sys.argv)>1 else (64,70)
for key,down in [(a,1),(b,1),(b,0),(a,0)]:
 t.XTestFakeKeyEvent(d,key,down,30)
 x.XSync(d,0)
time.sleep(.65)
