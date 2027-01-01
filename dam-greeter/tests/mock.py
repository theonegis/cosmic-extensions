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
def snap(name):
    time.sleep(.6)
    ImageGrab.grab(xdisplay=os.environ["DISPLAY"]).save("build/"+name+".png")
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
time.sleep(1.5)
snap('greeter')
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
