"""Fixture for a private bus. No grants, no desktop portal and no real screenshot."""
import dbus,os,time,json
from pathlib import Path
root=Path(os.environ['XDG_RUNTIME_DIR'])
assert root.parent==Path.cwd()/'build' and root.name.startswith('private-')
bus=dbus.SessionBus()
assert not bus.name_has_owner('org.freedesktop.portal.Desktop')
assert bus.request_name('org.freedesktop.portal.Desktop')==1
def active():
    time.sleep(.25)
    return json.loads((root/'cosmic-privacy/status.json').read_text())['active']
def notify(path,interface,method,signature,*args):
    message=dbus.lowlevel.SignalMessage(path,'org.freedesktop.portal.'+interface,method)
    message.append(*args,signature=signature)
    bus.send_message(message)
    bus.flush()
def request(k,path,session,code):
    msg=dbus.lowlevel.MethodCallMessage('org.example.NoBackend','/org/freedesktop/portal/desktop','org.freedesktop.impl.portal.'+k,'Screenshot' if k=='Screenshot' else 'Start')
    if k=='Screenshot':msg.append(path,'org.example.Screen','',{},signature='ossa{sv}')
    else:msg.append(path,session,'org.example.Control','',{},signature='oossa{sv}')
    bus.send_message(msg)
    notify(path,'Request','Response','ua{sv}',code,{})
name=bus.get_unique_name()[1:].replace('.','_')
base='/org/freedesktop/portal/desktop/'
handle=base+'request/'+name+'/id'
session=base+'session/'+name+'/id'
request('Screenshot',handle,session,1)
assert not active(),active()
request('Screenshot',handle,session,0)
items=active()
assert any(i['kind']=='Shot' and i['app']=='org.example.Screen' for i in items),items
request('RemoteDesktop',handle,session,0)
items=active()
assert any(i['kind']=='Control' for i in items),items
notify(session,'Session','Closed','')
assert not any(i['kind']=='Control' for i in active())
print('PASS: cancelled vs successful screenshot, remote session start and close')
