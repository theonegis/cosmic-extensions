"""Drive only the private Xvfb + cosmic-comp from desktop.sh."""
from ctypes import CDLL, c_void_p
import os
from pathlib import Path
import re
import subprocess
import time

from PIL import ImageGrab, ImageChops

home = Path.home()
assert home.parent == Path.cwd()/'build' and home.name.startswith('desktop.')
assert os.environ['XDG_RUNTIME_DIR'] == str(home/'run') and (home/'bus.conf').is_file()
tree = subprocess.check_output(['xwininfo','-root','-tree'],text=True)
win = re.search(r'(0x[0-9a-f]+) "Smithay": \("cosmic-comp" "cosmic-comp"\) +1280x800',tree)
assert win
lib=CDLL('libX11.so.6')
lib.XOpenDisplay.restype=c_void_p
d=c_void_p(lib.XOpenDisplay(None))
x=CDLL('libXtst.so.6')
lib.XSetInputFocus(d,int(win[1],16),1,0)
def sync():
    lib.XSync(d,0)
    time.sleep(.09)
def move(a,b):
    x.XTestFakeMotionEvent(d,-1,a,b,0)
    sync()
def click(a,b,key=1):
    move(a,b)
    for down in (1,0):
        x.XTestFakeButtonEvent(d,key,down,0)
        sync()
def key(value):
    code=lib.XKeysymToKeycode(d,lib.XStringToKeysym(value.encode()))
    assert code
    for down in (1,0):
        x.XTestFakeKeyEvent(d,code,down,0)
        sync()
def snap(name):
    time.sleep(.34)
    pic=ImageGrab.grab(xdisplay=os.environ['DISPLAY'])
    pic.save(home/(name+'.png'))
    return pic
config = home/'.config/cosmic/com.system76.CosmicFiles/v1/desktop'
if os.environ.get('WIDGET_LAST'):
    move(520,400)
    click(842,180,3)
    snap("calendar-last")
    raise SystemExit(0)
move(510,200)
click(842,180,3)
snap("calendar")
key("Escape")
time.sleep(.36)
move(501,220)
blank=snap('blank')
click(400,120,3)
frame=snap('menu')
box=ImageChops.difference(frame,blank).crop((0,0,700,800)).getbbox()
print('menu',box)
assert box and box[2]-box[0]>150
click(393,312)
snap("widgets")
click(390,149)
time.sleep(.3)
assert (home/"request").read_text().strip()=="--add weather"
click(400,120,3)
time.sleep(.2)
click(393,594)
snap("options")
click(304,145)
click(371,311)
time.sleep(.32)
assert "show_content: true" in config.read_text()
frame=snap('icons')
box=ImageChops.difference(frame,blank).crop((1130,0,1280,800)).getbbox()
print('icons',box)
assert box and box[0]>50 and box[3]<250
move(590,340);click(1220,155,3)
itemmenu = snap("filemenu")
assert ImageChops.difference(itemmenu,frame).crop((1130,0,1280,800)).getbbox()[3] > 270
key("Escape")
move(470,250);click(1220,155)
key("F2")
key("j")
key("Escape")
move(500,300)
time.sleep(.25)
assert (home/'Desktop/中文.txt').exists()
click(1220,155)
key("space")
snap("editor")
key("a")
key("Return")
snap("renamed")
assert (home/'Desktop/a.txt').is_file()
move(470,250);click(1220,155)
key('Return')
time.sleep(.4)
assert (home/'first').exists() and not (home/'second').exists()
(home/'.config/mimeapps.list').write_text('[Default Applications]\ntext/plain=second.desktop;\n')
time.sleep(.7)
click(1220,155)
click(1220,155)
time.sleep(.4)
assert (home/'second').exists()
move(1220,155)
x.XTestFakeButtonEvent(d,1,1,0)
sync()
for y in (147,132,112,85,64,48):
    move(1220,y)
x.XTestFakeButtonEvent(d,1,0,0)
sync()
snap('drop')
assert (home/'Desktop/Folder/a.txt').read_text()=='Useful file\n'
assert (home/'Desktop/a.txt').read_text()=='Useful file\n'
launcher=home/'Desktop/demo.desktop'
launcher.write_text('[Desktop Entry]\nType=Application\nName=Demo\n'
                    f'Exec=/usr/bin/touch "{home}/launched"\n')
launcher.chmod(0o755)
time.sleep(.6)
move(400,200)
click(1218,242)
key("Return")
time.sleep(.4)
assert (home/'launched').exists()
config.write_text('(show_content:false,show_trash:true,)')
trash=snap('trash')
config.write_text('(show_content:false,)')
off=snap('off')
assert ImageChops.difference(off,trash).crop((1130,0,1280,250)).getbbox()
# In this temporary profile no viewer is associated with generic binary data.
generic=home/'Desktop/0.zzz-opaque'
generic.write_bytes(b'\x00\x99\x00\x11\x00')
config.write_text('(show_content:true,)')
time.sleep(.55)
click(1220,145)
key("Return")
time.sleep(.28)
snap('chooser')
assert 'get_toplevel' in (home/'icons.log').read_text()
key("Escape")
config.write_text('(show_content:false,)')
