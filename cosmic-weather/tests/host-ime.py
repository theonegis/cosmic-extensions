from ctypes import CDLL, c_void_p
import os
from PIL import ImageGrab
import subprocess
import time

assert os.environ['HOME'].startswith('/tmp/weather-host-')
x=CDLL('libX11.so.6')
x.XOpenDisplay.restype=c_void_p
t=CDLL('libXtst.so.6')
d=c_void_p(x.XOpenDisplay(None))
win=int(subprocess.check_output(["xwininfo","-name","Smithay"]).decode().split("Window id: ")[1].split()[0],16)
x.XSetInputFocus(d,win,2,0)
def click(a,b):
    t.XTestFakeMotionEvent(d,0,a,b,100)
    x.XSync(d,0)
    time.sleep(.35)
    for state in (1,0):
        t.XTestFakeButtonEvent(d,1,state,90)
        x.XSync(d,0)
        time.sleep(.12)
    x.XSync(d,0)
    time.sleep(.4)

def key(k):
    for state in (1,0):
        t.XTestFakeKeyEvent(d,x.XKeysymToKeycode(d,ord(k)),state,50)
    x.XSync(d,0)

def snap(name):
    time.sleep(.6)
    ImageGrab.grab(xdisplay=os.environ["DISPLAY"]).save('build/host-ime/'+name+'.png')

click(650,200)
click(640,16)
time.sleep(.6)
snap('cities')
click(558,259)
t.XTestFakeKeyEvent(d,37,1,30)
key(' ')
t.XTestFakeKeyEvent(d,37,0,30)
x.XSync(d,0)
time.sleep(.4)
for c in 'shanghai':
    key(c)
snap('candidates')
key(' ')
snap('committed')
