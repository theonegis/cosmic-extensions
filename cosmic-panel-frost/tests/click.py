from ctypes import CDLL,c_void_p
import os,time,subprocess,sys,pathlib
from PIL import ImageGrab,ImageChops,ImageStat
assert os.environ['HOME'].startswith('/tmp/panel-probe-')
out=pathlib.Path(sys.argv[1])
x=CDLL('libX11.so.6')
x.XOpenDisplay.restype=c_void_p
t=CDLL('libXtst.so.6')
d=c_void_p(x.XOpenDisplay(None))
win=int(subprocess.check_output(["xwininfo","-name","Smithay"]).decode().split("Window id: ")[1].split()[0],16)
x.XSetInputFocus(d,win,2,0)
def click(a,b):
    for pos in [a-5,a]:t.XTestFakeMotionEvent(d,0,pos,b,30)
    for state in (1,0):t.XTestFakeButtonEvent(d,1,state,45)
    x.XSync(d,0)
def snap():return ImageGrab.grab(xdisplay=os.environ["DISPLAY"]).convert('RGB').crop((380,40,900,690))
click(640,500)
time.sleep(.35)
for i in range(4):
    base=snap()
    click(640,16)
    a=time.monotonic()
    frames=[]
    while time.monotonic()-a<.43:
        now=time.monotonic()
        im=snap()
        if ImageChops.difference(im,frames[-1][1] if frames else base).getbbox():
            frames.append((round((now-a)*1000),im))
    print(i,'first changes in ms',[f[0] for f in frames][:8],flush=True)
    for j,(ms,im) in enumerate(frames[:6]):im.save(out/f'{i}-{j}.png')
    settled=snap()
    settled.save(out/f'{i}-final.png')
    click(50,480)
    time.sleep(.4)

    def contrast(frame):
        return ImageStat.Stat(frame.convert("L").crop((110,25,410,175))).stddev[0]
    first=contrast(frames[0][1])
    final=contrast(settled)
    print(f"contrast first={first:.1f} settled={final:.1f}")
    assert final>10 and first>final*.7
    assert not ImageChops.difference(snap(),base).getbbox()
