"""Run the independent test binary against a private login1 bus, never the desktop."""
import os, time, subprocess, ctypes
from pathlib import Path
from gi.repository import Gio, GLib
from PIL import ImageGrab

home = Path.home()
assert home.parent == Path('/tmp') and home.name.startswith('dam-native-test-')
assert os.environ['DISPLAY'].startswith(':') and Path(os.environ['WAYLAND_DISPLAY']).parent == home/'run'
assert os.environ['DBUS_SYSTEM_BUS_ADDRESS'] == os.environ['DBUS_SESSION_BUS_ADDRESS']
x = ctypes.CDLL('libX11.so.6')
xt = ctypes.CDLL('libXtst.so.6')
x.XOpenDisplay.restype = ctypes.c_void_p
display = ctypes.c_void_p(x.XOpenDisplay(None))
assert display.value
window=int(subprocess.check_output(["xwininfo","-name","Smithay"]).decode().split("Window id: ")[1].split()[0],16)
x.XSetInputFocus(display,window,2,0)
x.XSync(display,0)
def type_keys(*keys):
    for key in keys:
        for down in (1,0):
            xt.XTestFakeKeyEvent(display,key,down,24)
    x.XSync(display,0)

bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
name='org.freedesktop.login1'
mgr='/org/freedesktop/login1'
session=mgr+'/session/test'
bus.call_sync('org.freedesktop.DBus','/org/freedesktop/DBus','org.freedesktop.DBus','RequestName',
              GLib.Variant('(su)',(name,0)),None,Gio.DBusCallFlags.NONE,1000,None)
hints=[]
pipes=[]
def method(bus,sender,path,iface,member,args,call):
    if member=='GetSession':
        call.return_value(GLib.Variant('(o)',(session,)))
    elif member=='Inhibit':
        r,w=os.pipe2(os.O_NONBLOCK)
        pipes.append(r)
        fds=Gio.UnixFDList.new()
        fds.append(w)
        os.close(w)
        call.return_value_with_unix_fd_list(GLib.Variant('(h)',(0,)),fds)
    elif member=='SetLockedHint':
        hints.append(args.unpack()[0])
        call.return_value(None)
def prop(bus,sender,path,iface,prop_name):
    if prop_name=="LockedHint":return GLib.Variant("b",bool(hints and hints[-1]))
    if prop_name=="Id":return GLib.Variant("s","test")
    if prop_name=="Type":return GLib.Variant("s","wayland")
    if prop_name=="User":return GLib.Variant("(uo)",(os.getuid(),"/user"))
    return GLib.Variant('b',False)
for path,iface,xml in [(mgr,'Manager','''
    <property name="PreparingForSleep" type="b" access="read"/>
    <method name="GetSession"><arg type="s"/><arg type="o" direction="out"/></method>
    <method name="Inhibit"><arg type="s"/><arg type="s"/><arg type="s"/><arg type="s"/><arg type="h" direction="out"/></method>
    <signal name="PrepareForSleep"><arg type="b"/></signal>'''),
    (session,'Session','''
    <property name="Id" type="s" access="read"/>
    <property name="Type" type="s" access="read"/>
    <property name="Remote" type="b" access="read"/>
    <property name="User" type="(uo)" access="read"/>
    <property name="LockedHint" type="b" access="read"/>
    <method name="SetLockedHint"><arg type="b"/></method>
    <signal name="Lock"/>''')]:
    info=Gio.DBusNodeInfo.new_for_xml(f'<node><interface name="{name}.{iface}">{xml}</interface></node>')
    bus.register_object(path,info.interfaces[0],method,prop,None)
def wait(seconds,until=None):
    deadline=time.monotonic()+seconds
    while time.monotonic()<deadline:
        GLib.MainContext.default().iteration(False)
        if p.poll() is not None: raise RuntimeError(p.returncode)
        if until and until(): return
        time.sleep(.005)
    assert until is None or until(), (hints,len(pipes))
def snap(name):
    wait(.65)
    im=ImageGrab.grab(xdisplay=os.environ['DISPLAY'])
    im.save('build/'+name+'.png')
    return im
def held(fd):
    try: return os.read(fd,1)!=b''
    except BlockingIOError: return True

trace=home/'trace'
with trace.open('w') as log:
    p=subprocess.Popen([home/'nested','--nested'],stderr=log,env=dict(os.environ,WAYLAND_DEBUG='client'))
try:
    wait(6,lambda: pipes)
    wait(.35)
    assert held(pipes[-1])
    wait(.65)
    bus.emit_signal(None,session,name+'.Session','Lock',None)
    wait(5,lambda:hints==[True])
    assert not held(pipes[0])
    # A second client sees LockedHint on the same private bus.
    with (home/'second').open('w') as other:
        second=subprocess.Popen([home/'nested','--nested'],stderr=other,env=dict(os.environ,WAYLAND_DEBUG='client'))
        try:
            wait(6,lambda:second.poll() is not None)
            assert second.returncode==5 and '.finished()' in (home/'second').read_text()
            assert hints==[True]
        finally:
            second.terminate()
            second.wait(timeout=3)
    im=snap('locker')
    assert sum(min(im.getpixel((x,y)))>225 for y in range(35,280) for x in range(440,840))>1600
    xt.XTestFakeMotionEvent(display,0,621,508,1)
    for down in [1,0]: xt.XTestFakeButtonEvent(display,1,down,40)
    x.XSync(display,0);wait(.3)
    type_keys(38,36)
    wait(1.4)
    failed=snap("failed")
    assert failed.crop((520,535,760,566)).tobytes()!=im.crop((520,535,760,566)).tobytes()
    assert hints==[True]
    type_keys(53,29,52,36)
    wait(4,lambda:hints==[True,False])
    assert held(pipes[-1])
    # Request sleep immediately after the first unlock notification.
    bus.emit_signal(None,mgr,name+'.Manager','PrepareForSleep',GLib.Variant('(b)',(True,)))
    wait(4,lambda:hints==[True,False,True])
    assert not held(pipes[-1])
    bus.emit_signal(None,mgr,name+'.Manager','PrepareForSleep',GLib.Variant('(b)',(False,)))
    wait(.7)
    snap("again")
    xt.XTestFakeMotionEvent(display,0,641,508,1)
    for down in [1,0]: xt.XTestFakeButtonEvent(display,1,down,55)
    x.XSync(display,0);wait(.35)
    type_keys(53,29,52,36)
    wait(4,lambda:hints==[True,False,True,False])
    wait(.65)
    bus.emit_signal(None,session,name+'.Session','Lock',None)
    wait(4,lambda:hints==[True,False,True,False,True])
    bus.emit_signal(None,session,name+'.Session','Lock',None)
    wait(.45)
    assert hints==[True,False,True,False,True]
    # Kill only the nested test client. No client-side unlock may be sent.
    p.kill()
    p.wait(timeout=3)
    messages=trace.read_text()
    assert messages.count('.lock(new id ext_session_lock_v1')==3
    assert messages.count('.unlock_and_destroy()')==2
    print('PASS failure, unlock, suspend, resume, duplicate lock and client loss',hints)
finally:
    p.terminate()
    p.wait(timeout=3)
    for line in trace.read_text().splitlines():
        if any(s in line for s in ['panicked','login1:', 'ext_session_lock_v1#','ext_session_lock_surface_v1#','Error:', 'ERROR','WARN']): print(line[:170])
