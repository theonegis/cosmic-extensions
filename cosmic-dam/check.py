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
capture('tools')
for i,page in enumerate(('live','auto','patches','desktop','panel','apps'),1):
    click(77,142+i*48)
    capture(page)
    if page=='live':
        click(867,244)  # Increase frequent apps, then save to the isolated HOME.
        click(925,244)
        assert (Path.home()/'.config/cosmic-search-light/frequent-count').read_text().strip()=='8'
