"""Run the independent test binary against a private login1 bus, never the desktop."""
import os, time, subprocess, ctypes
from pathlib import Path
from gi.repository import GLib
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

import power
from login1 import bus, name, mgr, session, hints, pipes, shutdown_pipes, held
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
    power.check_popup(im, name)
    return im
trace=home/'trace'
with trace.open('w') as log:
    p=subprocess.Popen([home/'nested','--nested'],start_new_session=True,stderr=log,env=dict(os.environ,WAYLAND_DEBUG='client'))
try:
    wait(6,lambda: pipes and shutdown_pipes)
    assert held(shutdown_pipes[0])
    wait(.35)
    assert held(pipes[-1])
    wait(.65)
    # Carry Super across the lock boundary, then release it with the locker focused.
    xt.XTestFakeKeyEvent(display,133,1,24)
    x.XSync(display,0)
    wait(.15)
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
    assert '.inhibit_shortcuts(' in trace.read_text()
    for down in (1,0): xt.XTestFakeButtonEvent(display,4,down,40)
    x.XSync(display,0)
    field=(520,490,705,520)
    after=snap('no-zoom')
    assert im.crop(field).tobytes()==after.crop(field).tobytes()
    type_keys(53)
    assert snap("typed").crop(field).tobytes()!=im.crop(field).tobytes()
    xt.XTestFakeKeyEvent(display,133,0,24)
    x.XSync(display,0)
    type_keys(22)
    assert snap("erased").crop(field).tobytes()==im.crop(field).tobytes()
    print("PASS locked Super + scroll, keyboard input before click, release and backspace")
    power.exercise(xt,x,display,wait,snap,"lock")
    assert hints==[True]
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
    assert any("zwp_keyboard_shortcuts_inhibitor_v1#" in l and ".destroy()" in l
               for l in trace.read_text().splitlines())
    # Request sleep immediately after the first unlock notification.
    xt.XTestFakeKeyEvent(display,133,1,24)
    x.XSync(display,0)
    bus.emit_signal(None,mgr,name+'.Manager','PrepareForSleep',GLib.Variant('(b)',(True,)))
    wait(4,lambda:hints==[True,False,True])
    assert not held(pipes[-1])
    bus.emit_signal(None,mgr,name+'.Manager','PrepareForSleep',GLib.Variant('(b)',(False,)))
    wait(.7)
    snap("again")
    # An immediate relock can leave focus on the previous surface. A click
    # anywhere in the new field must give this surface keyboard focus.
    xt.XTestFakeMotionEvent(display,0,641,508,1)
    for down in [1,0]: xt.XTestFakeButtonEvent(display,1,down,55)
    x.XSync(display,0)
    wait(2,lambda:trace.read_text().count(".inhibit_shortcuts(")>=2)
    # Even if the release has not arrived, shortcuts must not eat x or y.
    type_keys(53,29,52,36)
    wait(4,lambda:hints==[True,False,True,False])
    xt.XTestFakeKeyEvent(display,133,0,24)
    x.XSync(display,0)
    print("PASS password and Enter with inherited Super on resume")
    wait(.65)
    bus.emit_signal(None,session,name+'.Session','Lock',None)
    wait(4,lambda:hints==[True,False,True,False,True])
    bus.emit_signal(None,session,name+'.Session','Lock',None)
    wait(.45)
    assert hints==[True,False,True,False,True]
    # A shutdown notification and its cancellation must never unlock or exit.
    # The rejected second client may already have acquired and dropped its own fd.
    assert [fd for fd in shutdown_pipes if held(fd)]==[shutdown_pipes[0]]
    prior=len(shutdown_pipes)
    for preparing in (True, False):
        bus.emit_signal(None,mgr,name+'.Manager','PrepareForShutdown',GLib.Variant('(b)',(preparing,)))
        if preparing:
            wait(1,lambda:not held(shutdown_pipes[0]))
        else:
            wait(1,lambda:len(shutdown_pipes)==prior+1 and held(shutdown_pipes[-1]))
        assert hints==[True,False,True,False,True] and not held(pipes[-1])
    assert trace.read_text().count("DAM shutdown VT handoff: unavailable")==1
    print("PASS shutdown delay released and rearmed on cancellation without unlocking")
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
