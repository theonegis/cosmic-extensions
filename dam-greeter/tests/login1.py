"""Private login1 service shared by nested graphical tests."""
import os
from gi.repository import Gio, GLib
import power
bus=power.register()
name=power.name
mgr=power.mgr
session=mgr+'/session/test'
hints=[]
pipes=[]
shutdown_pipes=[]
deny_shutdown_delay=False
owners=[]
requests=[]
sleeping=False
def method(bus,sender,path,iface,member,args,call):
    if member.startswith('Can') or member in power.actions:
        power.respond(bus,sender,path,iface,member,args,call)
    elif member in ('GetSession','GetSessionByPID'):
        call.return_value(GLib.Variant('(o)',(session,)))
    elif member=='Inhibit':
        if args.unpack()[0] == "shutdown" and deny_shutdown_delay:
            call.return_dbus_error("org.freedesktop.DBus.Error.AccessDenied","mock denial")
            return
        r,w=os.pipe2(os.O_NONBLOCK)
        if args.unpack()[0] == "sleep":
            owner=bus.call_sync('org.freedesktop.DBus','/org/freedesktop/DBus',
                'org.freedesktop.DBus','GetConnectionUnixProcessID',GLib.Variant('(s)',(sender,)),
                None,Gio.DBusCallFlags.NONE,1000,None).unpack()[0]
            owners.append(owner)
            pipes.append(r)
        elif args.unpack()[0] == "shutdown":
            assert args.unpack()[3] == "delay"
            shutdown_pipes.append(r)
        fds=Gio.UnixFDList.new()
        fds.append(w)
        os.close(w)
        call.return_value_with_unix_fd_list(GLib.Variant('(h)',(0,)),fds)
    elif member=='ListInhibitors':
        rows=[('sleep','test','test','delay',os.getuid(),pid)
            for fd,pid in zip(pipes,owners) if held(fd)]
        call.return_value(GLib.Variant('(a(ssssuu))',(rows,)))
    elif member=='LockSession':
        requests.append(args.unpack()[0])
        bus.emit_signal(None,session,name+'.Session','Lock',None)
        call.return_value(None)
    elif member=='SetLockedHint':
        hints.append(args.unpack()[0])
        call.return_value(None)
def prop(bus,sender,path,iface,prop_name):
    if prop_name=="PreparingForSleep":return GLib.Variant('b',sleeping)
    if prop_name=="LockedHint":return GLib.Variant("b",bool(hints and hints[-1]))
    if prop_name=="VTNr":return GLib.Variant("u",3)  # simulated session, no controlling terminal
    if prop_name=="Id":return GLib.Variant("s","test")
    if prop_name=="Type":return GLib.Variant("s","wayland")
    if prop_name=="User":return GLib.Variant("(uo)",(os.getuid(),"/user"))
    return GLib.Variant('b',False)
for path,iface,xml in [(mgr,'Manager',power.xml+'''
    <property name="PreparingForSleep" type="b" access="read"/>
    <method name="GetSessionByPID"><arg type="u"/><arg type="o" direction="out"/></method>
    <method name="GetSession"><arg type="s"/><arg type="o" direction="out"/></method>
    <method name="ListInhibitors"><arg type="a(ssssuu)" direction="out"/></method>
    <method name="LockSession"><arg type="s"/></method>
    <method name="Inhibit"><arg type="s"/><arg type="s"/><arg type="s"/><arg type="s"/><arg type="h" direction="out"/></method>
    <signal name="PrepareForShutdown"><arg type="b"/></signal>
    <signal name="PrepareForSleep"><arg type="b"/></signal>'''),
    (session,'Session','''
    <property name="VTNr" type="u" access="read"/>
    <property name="Id" type="s" access="read"/>
    <property name="Type" type="s" access="read"/>
    <property name="Remote" type="b" access="read"/>
    <property name="User" type="(uo)" access="read"/>
    <property name="LockedHint" type="b" access="read"/>
    <method name="SetLockedHint"><arg type="b"/></method>
    <signal name="Lock"/>''')]:
    info=Gio.DBusNodeInfo.new_for_xml(f'<node><interface name="{name}.{iface}">{xml}</interface></node>')
    bus.register_object(path,info.interfaces[0],method,prop,None)
def held(fd):
    try: return os.read(fd,1)!=b''
    except BlockingIOError: return True
