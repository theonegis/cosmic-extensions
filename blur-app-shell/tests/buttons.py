"""Pointer and visual checks on tests/buttons.sh's disposable X server only."""
import ctypes as C
import os
import subprocess
import time
from pathlib import Path
from PIL import ImageGrab, ImageChops

home=Path.home()
assert home.parent==Path('/tmp') and home.name.startswith('dam-button-test-')
assert os.environ['XDG_RUNTIME_DIR']==str(home/'run') and os.environ['DISPLAY'].startswith(':')
x11=C.CDLL('libX11.so.6')
xt=C.CDLL('libXtst.so.6')
x11.XOpenDisplay.restype=C.c_void_p
d=C.c_void_p(x11.XOpenDisplay(None))
assert d.value

def point(x,y):
    xt.XTestFakeMotionEvent(d,0,x,y,0)
    x11.XSync(d,0)
    time.sleep(.18)

def snap():
    return ImageGrab.grab(xdisplay=os.environ['DISPLAY'])

point(520,400)
im=snap()
pts=[(x,y) for y in range(800) for x in range(1280)
     if im.getpixel((x,y))[1]-im.getpixel((x,y))[0]>86 and im.getpixel((x,y))[1]>180]
right=max(x for x,y in pts)-2
top=min(y for x,y in pts)+3
print('edge',right,top)
# The original 44 px slot leaves a 36 px strip with no button action.
point(right-110,top+18)
old=snap()
assert all(old.getpixel((u,v))==im.getpixel((u,v))
           for u in range(right-128,right-2) for v in range(top+2,top+34))
assert im.getpixel((right-110,top+21))[0]>150
for offset in (80,48,16):
    x,y=right-offset,top+18
    point(x,y)
    hover=snap()
    changed=[(u,v) for u in range(right-100,right-2) for v in range(top+2,top+34)
             if abs(hover.getpixel((u,v))[0]-im.getpixel((u,v))[0])>3]
    assert len(changed)>240, len(changed)
    assert all((u+.5-x)**2+(v+.5-y)**2<14**2 for u,v in changed)
point(right-130,top+45)
header=subprocess.check_output([home/'shot','--titlebar','org.example.Foreground'])
assert header.startswith(b'org.example.Foreground\n512 144\n') and len(header.split(b'\n',2)[2])==512*144
path=home/'.config/blur-app-shell/rules.json'
path.write_text('{"org.example.Foreground":{"enabled":true,"opacity":82}}')
time.sleep(.3)
restored=snap()
assert restored.getpixel((right-80,top+10))[0]>im.getpixel((right-80,top+10))[0]+4
assert restored.getpixel((right-110,top+21))[0]<140
print('Passed: capture, three independent hover regions and live disable')

# A GTK context menu can overlap the parent focus ring. Count only new pixels.
point(640,430)
before=snap()
for down in (1,0):
    xt.XTestFakeButtonEvent(d,3,down,40)
x11.XSync(d,0)
time.sleep(.55)
menu=snap()
box=(400,220,880,680)
assert ImageChops.difference(before.crop(box),menu.crop(box)).convert("L").getbbox()
def accent(im):
    return {(x,y) for y in range(box[1],box[3]) for x in range(box[0],box[2])
            if (rgb:=im.getpixel((x,y)))[1]-rgb[0]>86 and rgb[1]>180}
added=accent(menu)-accent(before)
print('additional menu focus pixels',len(added))
assert "100% alpha=false blur=true" in (home/"trace").read_text()
assert not added
