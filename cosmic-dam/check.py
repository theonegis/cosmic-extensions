import ctypes as c
import os
import subprocess
from pathlib import Path
import re
import time

assert os.environ['HOME'].startswith('/tmp/dam-test-') and os.environ['DISPLAY'].startswith(':')
x=c.CDLL('libX11.so.6')
x.XOpenDisplay.restype=c.c_void_p
d=c.c_void_p(x.XOpenDisplay(None))
t=c.CDLL('libXtst.so.6')
tree=subprocess.check_output(['xwininfo','-root','-tree']).decode()
w=re.search(r'(0x[\da-f]+) "桌面外观管理器".*? (\d+)x(\d+)[+-]\d+[+-]\d+\s+\+(-?\d+)\+(-?\d+)',tree)
assert w,tree
wid,width,height,ox,oy=w.groups()
scale=int(os.environ['GDK_SCALE'])
assert int(width)==1000*scale and int(height)==714*scale
print(width,height,ox,oy)
def click(a,b):
    t.XTestFakeMotionEvent(d,-1,int(ox)+a*scale,int(oy)+b*scale,0)
    for button in [1,0]:
        t.XTestFakeButtonEvent(d,1,button,0)
    x.XSync(d,0)
    time.sleep(.55)
def capture(page):
    folder=os.getenv('DAM_TEST_IMAGES')
    if folder:
        subprocess.run(['import','-window',wid,str(Path(folder)/(page+'.png'))],check=True)
# Read the empty right edge of the selected row, away from text and icons.
from PIL import ImageGrab
def selected(channel):
    for _ in range(30):
        time.sleep(.1)
        image=ImageGrab.grab(xdisplay=os.environ['DISPLAY'])
        rgb=image.getpixel((int(ox)+188*scale,int(oy)+148*scale))[:3]
        if all(rgb[channel]>rgb[i]+15 for i in range(3) if i!=channel):
            return rgb
    raise AssertionError((channel,rgb))
root=Path.home()/'.config/cosmic'
mode=root/'com.system76.CosmicTheme.Mode/v1/is_dark'
accent=root/'com.system76.CosmicTheme.Light/v2/accent'
red=selected(0)
accent.with_suffix('.tmp').write_text('(base: "#2233EE",)')
accent.with_suffix('.tmp').replace(accent)
blue=selected(2)
mode.write_text('true')
green=selected(1)
mode.write_text('false')
assert selected(2)==blue
print('COSMIC theme',red,blue,green)
capture('tools')
for i,page in enumerate(('live','auto','desktop','panel','apps','keys'),1):
    click(77,142+i*48)
    capture(page)
    if page=='live':
        click(867,498)  # Increase frequent apps, then save to the isolated HOME.
        click(925,498)
        assert (Path.home()/'.config/cosmic-search-light/frequent-count').read_text().strip()=='8'

# Exercise the new keyboard page in the isolated profile, never the real desktop.
click(919,419)
click(887,470)
tree=subprocess.check_output(['xwininfo','-root','-tree']).decode()
dialog=re.search(r'\(has no name\): \("dam-gui" "dam-gui"\)\s+(\d+)x(\d+)\+(\d+)\+(\d+)',tree)
assert dialog,tree
dw,dh,dx,dy=map(int,dialog.groups())
click((dx+dw*3//4-int(ox))//scale,(dy+dh-int(oy))//scale-17)
for file in ('desktop-appearance-manager/shortcuts.ron','cosmic/com.system76.CosmicSettings.Shortcuts/v1/custom'):
    assert 'key: "0"): LastWorkspace' in (Path.home()/'.config'/file).read_text()
