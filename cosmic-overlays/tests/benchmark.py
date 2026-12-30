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
def key(name, pressed):
    code=lib.XKeysymToKeycode(display,lib.XStringToKeysym(name.encode()))
    assert code
    xt.XTestFakeKeyEvent(display,code,pressed,0)
    lib.XFlush(display)
import statistics
def mem(name):
    pid=int((home/(name+'.pid')).read_text())
    path=Path('/proc')/str(pid)/'smaps_rollup'
    values={k:int(v) for k,v in re.findall(r'^(\w+):\s+(\d+) kB',path.read_text(),re.M)}
    return [round(n/1024,2) for n in [values['Rss'],values['Pss'],values['Private_Dirty']+values['Private_Clean']]]
def waitfor(name,start,offset):
    log=home/(name+'.log')
    released=False
    with log.open('rb') as f:
        lines=b''
        f.seek(offset)
        while time.monotonic()-start<3:
            if not released and time.monotonic()-start>.04:
                key('space',0)
                key(mod,0)
                released=True
            lines+=f.read()
            surf=re.search(rb'get_layer_surface\(.*?(wl_surface[#@]\d+),.*?"cosmic-',lines)
            after=lines.split(b'.set_blur_region(wl_region',1)
            if surf and len(after)==2 and re.search(re.escape(surf[1])+rb'\.attach\(wl_buffer.*?'+re.escape(surf[1])+rb'\.commit\(',after[1],re.S):
                stamp=time.monotonic()
                if not released:
                    time.sleep(max(0,.04-(stamp-start)))
                    key('space',0)
                    key(mod,0)
                return stamp
            time.sleep(.0007)
    print(log.read_text(errors='replace')[-1500:])
    raise RuntimeError('No frame')
results={'grid':[],'light':[]}
for n in results:print('initial',n,mem(n),flush=True)
for i in range(int(os.getenv('N','8'))):
    for name,mod in [('grid','Super_L'),('light','Alt_L')]:
        log=home/(name+'.log')
        offset=log.stat().st_size
        key(mod,1)
        time.sleep(.055)
        start=time.monotonic()
        key('space',1)
        end=waitfor(name,start,offset)
        ms=round((end-start)*1000,1)
        results[name].append(ms)
        time.sleep(.74 if i==0 else .28)
        visible=mem(name)
        key('Escape',1)
        time.sleep(.04)
        key('Escape',0)
        time.sleep(.19)
        print(name,i+1,ms,visible,mem(name),flush=True)
        assert re.search(rb'zwlr_layer_surface_v1#[0-9]+\.destroy',log.read_bytes()[offset:])
for name,vals in results.items():print(name,'median',statistics.median(vals[1:]),'first',vals[0])
lib.XCloseDisplay(display)
