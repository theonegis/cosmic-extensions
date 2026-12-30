"""Only use XTest via the private Xvfb session created by render.sh."""
import os, re, subprocess, time
from pathlib import Path
from PIL import ImageGrab, ImageChops

regions = {}

home=Path.home()
assert home.parent==Path.cwd()/'build' and home.name.startswith('test.')
assert os.environ['XDG_RUNTIME_DIR']==str(home/'run') and (home/'bus.conf').is_file()
def key(name):
    subprocess.run(['python3','tests/key.py',name],check=True)
def action(name,verb,text=None):
    app='io.github.theonegis.Cosmic'+('AppGrid' if name=='grid' else 'SearchLight')
    subprocess.run(['busctl','--user','--','call',app,'/'+app.replace('.','/'),'org.freedesktop.Application',
                    'ActivateAction','sava{sv}',verb,*(['1','s',text] if text!=None else ['0']),'0'],check=True)
def shot(name):
    time.sleep(.55)
    frame = ImageGrab.grab(xdisplay=os.environ['DISPLAY'])
    frame.save(home/(name+'.png'),compress_level=1)
    if name in ('closed', 'done', 'outside'):
        from PIL import Image
        with Image.open(home/'baseline.png') as base:
            assert not ImageChops.difference(frame,base).getbbox(), name
    if name.startswith(('grid','light')):
        s=(home/(name.split('-')[0]+'.log')).read_text(errors='replace')
        rects=re.findall(r'wl_region#\d+.add\((\d+), (\d+), (\d+), (\d{2,})\)',s)
        assert rects, name
        regions[name] = tuple(map(int,rects[-1]))
        print(name,regions[name],flush=True)
shot('baseline')
key('Super_L+space')
shot('grid-full')
key('hover')
shot('grid-hover')
key('w')
shot('grid-w')
key('e')
shot('grid-we')
key('BackSpace')
key('BackSpace')
shot('grid-clear')
key('Escape')
shot('closed')
key('Alt_L+space')
shot('light-full')
key('w')
shot('light-w')
key('Tab')
shot('light-modes')
key('Right')
count = home/'.config/cosmic-search-light/frequent-count'
assert count.read_text().strip() == '8'
key('Left')
assert count.read_text().strip() == '7'
key('Escape')
key('Escape')
shot('light-clear')
key('Escape')
shot('done')
for name in ('grid','light'):
    action(name,'input','微信')
    shot(name+'-cn')
    action(name,'close')
    time.sleep(.3)

key('Super_L+space')
time.sleep(.4)
key('outside')
shot('outside')
for name, rect in regions.items():
    start = regions[name.split('-')[0]+'-full']
    assert rect[:3] == start[:3], (name, rect, start)
for panel in ('grid','light'):
    assert regions[panel+'-clear'] == regions[panel+'-full']
assert regions['grid-full'][3] > regions['grid-cn'][3]
assert regions['light-full'][3] < regions['light-w'][3]

# Add a temporary launcher while both services are already running.
import json
marker = home/'activated'
desktop = home/'.local/share/applications/zz-test-86cf7.desktop'
desktop.parent.mkdir(exist_ok=True, parents=True)
desktop.write_text('[Desktop Entry]\nType=Application\nName=zz-test-86cf7\n'
                   f'Exec=/usr/bin/touch "{marker}"\nIcon=system-run\n')
time.sleep(1.4)
history = home/'.local/state/cosmic-search-light/frequent.json'
for name in ('grid','light'):
    action(name,'input','zz-test-86cf7')
    shot(name+'-temporary')
    key('Return')
    time.sleep(.5)
    assert marker.is_file(), name
    marker.unlink()
scores = json.loads(history.read_text())
assert list(scores) == [desktop.name] and scores[desktop.name][0] == 1
key('Alt_L+space')
shot('light-frequent')
assert regions['light-frequent'][3] > regions['light-full'][3]
key('Return')
time.sleep(.4)
assert marker.exists() and json.loads(history.read_text()) == scores
# Use an isolated Dock list and the same temporary entry to check both actions.
marker.unlink()
favorites=home/'.config/cosmic/com.system76.CosmicAppList/v1/favorites'
favorites.parent.mkdir(parents=True,exist_ok=True)
favorites.write_text('["existing",]')
original=desktop.read_bytes()
action('grid','input',desktop.stem)
shot('grid-context')
key('menu')
shot('unchecked')
key('pin')
shot('checked')
assert favorites.read_text().count(desktop.stem)==1
key('inside')
time.sleep(.35)
key('menu')
shot('reopened')
key('pin')
time.sleep(.3)
assert desktop.stem not in favorites.read_text() and '"existing"' in favorites.read_text()
key('hide')
shot('hidden')
assert 'Hidden=true' in desktop.read_text() and 'NoDisplay=true' in desktop.read_text()
assert not marker.exists()
key('Return')
time.sleep(.3)
assert not marker.exists()
action('grid','close')
time.sleep(.6)
action('grid','input',desktop.stem)
time.sleep(.4)
key('Return')
time.sleep(.3)
assert not marker.exists()
action('grid','close')
subprocess.run(['../cosmic-overlays/target/release/cosmic-overlays','grid','--unhide',desktop.name],check=True)
assert desktop.read_bytes()==original
desktop.unlink()
time.sleep(1.4)
key('Alt_L+space')
shot('light-removed')
assert regions['light-removed'] == regions['light-full']
key('outside')
shot('outside')
