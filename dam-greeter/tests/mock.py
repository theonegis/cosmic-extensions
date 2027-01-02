import os
if not os.environ.get("HOME","").startswith("/tmp/dam-native-test-") or not os.environ.get("DISPLAY","").startswith(":"):
    raise SystemExit("Requires mock.sh isolated session")
from ctypes import CDLL,c_void_p
import subprocess,time
x=CDLL('libX11.so.6')
t=CDLL('libXtst.so.6')
x.XOpenDisplay.restype=c_void_p
d=c_void_p(x.XOpenDisplay(None))
import socket,struct,json
from PIL import ImageGrab
import power
from gi.repository import Gio, GLib
bus=power.register()
node=Gio.DBusNodeInfo.new_for_xml(f'<node><interface name="{power.name}.Manager">{power.xml}</interface></node>')
bus.register_object(power.mgr,node.interfaces[0],power.respond,None,None)
def wait(seconds):
    until=time.monotonic()+seconds
    while time.monotonic()<until:
        GLib.MainContext.default().iteration(False)
        time.sleep(.004)
def snap(name):
    time.sleep(.6)
    image=ImageGrab.grab(xdisplay=os.environ["DISPLAY"])
    image.save("build/"+name+".png")
    power.check_popup(image, name, os.getenv("TEST_THEME")=="dark")
    mode=os.getenv('TEST_THEME','light')
    if name=='greeter':
        image.save(f"build/greeter-{mode}.png")
        assert sum(min(image.getpixel((x,y)))>228 for y in range(44,155) for x in range(500,780))>900
        assert max(image.getpixel((653,366)))>210

    if name=='greeter' and mode in ('light','dark'):
        # Inspect the arrow button and empty space in the field in the 1280x800 fixture.
        accent=(25,148,101) if mode=='light' else (246,221,106)
        pixel=image.getpixel((750,500))
        assert max(abs(a-b) for a,b in zip(pixel,accent))<=2, pixel
        field=image.getpixel((680,510))
        assert min(field)>180 if mode=='light' else max(field)<70, field
    return image
def send():
    for k in [38,56,54,36]:
        for down in (1,0):
            t.XTestFakeKeyEvent(d,k,down,30)
    x.XSync(d,0)
server=socket.socket(socket.AF_UNIX)
server.bind(os.environ['GREETD_SOCK'])
server.listen()
server.settimeout(12)
conn=server.accept()[0]
conn.settimeout(6)
f=conn.makefile('rb')
def respond(exp,**kwargs):
    req=json.loads(f.read(struct.unpack('I',f.read(4))[0]))
    assert req['type']==exp,req['type']
    print(exp,flush=True)
    if exp=="post_auth_message_response":assert req["response"]=="abc"
    if exp=='start_session':
        assert req['cmd'][-1]=='start-cosmic'
        assert 'XDG_CURRENT_DESKTOP=COSMIC' in req['env']
    out=json.dumps(kwargs or {'type':'success'}).encode()
    conn.sendall(struct.pack('I',len(out))+out)
def prompt(key):
    respond(key,type='auth_message',auth_message_type='secret',auth_message='Password:')
prompt('create_session')
w=int(subprocess.check_output(["xwininfo","-name","Smithay"]).decode().split("Window id: ")[1].split()[0],16)
x.XSetInputFocus(d,w,2,0)
x.XSync(d,0)
wait(1.5)
snap('greeter')
def click(px,py):
    t.XTestFakeMotionEvent(d,0,px,py,1)
    for down in (1,0): t.XTestFakeButtonEvent(d,1,down,50)
    x.XSync(d,0)
    wait(.4)

mode=os.getenv("TEST_THEME","light")
click(1180,757)
snap("sessions-"+mode)
click(1180,757)
if mode=="light":
    power.exercise(t,x,d,wait,snap,"login")
else:
    click(1233,43)
    snap("power-"+mode)
    click(1160,144)
    snap("confirm-"+mode)
    click(640,453)
    assert not power.calls
send()
respond('post_auth_message_response',type='error',error_type='auth_error',description='Rejected')
prompt('create_session')
snap('retry')
t.XTestFakeMotionEvent(d,0,70,755,1)
for down in (1,0):t.XTestFakeButtonEvent(d,1,down,55)
x.XSync(d,0)
respond('cancel_session')
snap('choose')
send()
prompt('create_session')
time.sleep(.7)
send()
respond('post_auth_message_response')
respond('start_session')
assert conn.recv(1)==b''
