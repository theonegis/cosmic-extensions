"""Power policy simulator on the private nested bus. No system calls."""
import os
from gi.repository import Gio, GLib

assert os.environ["HOME"].startswith("/tmp/dam-native-test-")
assert os.environ["DBUS_SYSTEM_BUS_ADDRESS"] == os.environ["DBUS_SESSION_BUS_ADDRESS"]
name = "org.freedesktop.login1"
mgr = "/org/freedesktop/login1"
actions = ("Suspend", "Reboot", "PowerOff")
permissions = dict.fromkeys(actions, "yes")
calls = []
xml = "".join(f'<method name="Can{a}"><arg type="s" direction="out"/></method>'
              f'<method name="{a}"><arg type="b"/></method>' for a in actions)


def register():
    bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    result = bus.call_sync('org.freedesktop.DBus','/org/freedesktop/DBus','org.freedesktop.DBus','RequestName',
        GLib.Variant('(su)',(name,4)),None,Gio.DBusCallFlags.NONE,1000,None)
    assert result.unpack() == (1,)
    # Synthetic indicators. No access to the host's Wi-Fi or battery.
    for service, path, interface, props in [
        ("org.freedesktop.NetworkManager","/org/freedesktop/NetworkManager","org.freedesktop.NetworkManager",
         {"State":("u",70),"PrimaryConnectionType":("s","802-11-wireless")}),
        ("org.freedesktop.UPower","/org/freedesktop/UPower/devices/DisplayDevice","org.freedesktop.UPower.Device",
         {"IsPresent":("b",True),"Percentage":("d",68.),"State":("u",2)})]:
        reply=bus.call_sync('org.freedesktop.DBus','/org/freedesktop/DBus','org.freedesktop.DBus','RequestName',
            GLib.Variant('(su)',(service,4)),None,Gio.DBusCallFlags.NONE,1000,None)
        assert reply.unpack()==(1,)
        properties=''.join(f'<property name="{k}" type="{v[0]}" access="read"/>' for k,v in props.items())
        info=Gio.DBusNodeInfo.new_for_xml(f'<node><interface name="{interface}">{properties}</interface></node>')
        def get_property(bus,sender,path,iface,key,props=props):
            return GLib.Variant(*props[key])
        bus.register_object(path,info.interfaces[0],None,get_property,None)
    return bus


def respond(bus, sender, path, iface, member, args, call):
    if member.startswith('Can'):
        call.return_value(GLib.Variant('(s)',(permissions[member[3:]],)))
    else:
        assert member in actions and args.unpack()==(False,)
        calls.append(member)
        call.return_value(None)


def exercise(xt, x, display, wait, snap, mode):
    def click(px,py):
        xt.XTestFakeMotionEvent(display,0,px,py,1)
        for down in (1,0):
            xt.XTestFakeButtonEvent(display,1,down,50)
        x.XSync(display,0)
        wait(.4)
    # All four icons must be visible over the light glass.
    shot=snap("status-"+mode)
    for cx in (1107,1149,1191,1233):
        assert sum(max(shot.getpixel((i,j)))<120 for i in range(cx-11,cx+12)
                   for j in range(32,55))>12, (mode,cx)
    # A click on an indicator must not open a menu or request an action.
    for x_pos in (1107,1149,1191):
        click(x_pos,43)
        assert not calls
    toggle=(1233,43)
    click(*toggle)
    enabled=snap("power-"+mode)
    click(1160,144)
    snap("confirm-"+mode)
    assert not calls
    click(640,453)  # cancel
    assert not calls
    click(*toggle)
    click(1160,186)
    assert not calls
    click(640,411)
    assert calls==["PowerOff"],calls
    click(*toggle)
    click(1160,144)
    assert calls==["PowerOff"]
    click(640,411)
    assert calls==["PowerOff","Reboot"],calls
    click(*toggle)
    click(1160,102)
    assert calls==["PowerOff","Reboot","Suspend"],calls
    # Recheck if policy changed after opening the menu.
    click(*toggle)
    permissions["Suspend"]="challenge"
    click(1160,102)
    assert len(calls)==3
    click(300,300)
    permissions.update(Reboot="no",PowerOff="inhibited")
    click(*toggle)
    disabled=snap("disabled-"+mode)
    for y in (102,144,186):
        # The same three labels remain visible, with lower contrast.
        def contrast(image):
            low, high=image.crop((1152,y-9,1190,y+9)).convert("L").getextrema()
            return high-low
        assert 20 < contrast(disabled) < .75*contrast(enabled), (mode,y)
        click(1160,y)
    assert len(calls)==3
    # A disabled click must not propagate to the backdrop and dismiss the panel.
    assert snap("still-disabled-"+mode).crop((1110,90,1220,199)).tobytes()==disabled.crop((1110,90,1220,199)).tobytes()
    click(300,300)
    click(300,300)  # blank background must not prevent subsequent keyboard entry
    snap("closed-"+mode)
    print("PASS private power simulation",mode,calls,flush=True)


def check_popup(image, name, dark=False):
    """Check rendered label contrast, including backend quad/image ordering."""
    if name.startswith('power-'):
        rows = [(1171, y, 60) for y in (102, 144, 186)]
    elif name.startswith('sessions-'):
        # The active session has a check in the left gutter, never an accent pill.
        # More than one installed desktop can move the first row up by 42px each.
        def checked(y):
            lo,hi=image.crop((1106,y-8,1122,y+8)).convert("L").getextrema()
            return hi-lo > 85
        y=next((cy for cy in range(698,80,-42) if checked(cy)),None)
        assert y is not None, (name,"missing active session mark")
        rows=[(1171,y,70),(1171,757,42)]
    elif name.startswith('confirm-'):
        rows = [(640, y, 78) for y in (339, 367, 453)]
    else:
        return

    def luminance(x, y):
        def linear(v):
            s = v / 255
            return s / 12.92 if s <= 0.04045 else ((s + 0.055) / 1.055) ** 2.4
        return sum(w * linear(v) for w, v in zip((.2126, .7152, .0722), image.getpixel((x, y))))

    for x, y, offset in rows:
        edges = [luminance(x + dx, y) for dx in (-offset, offset)]
        if not dark:
            assert min(edges) > .26, (name, y, edges)
        label = [luminance(i, j) for i in range(x-10, x+10) for j in range(y-6, y+6)]
        hi, lo = (max(label), max(edges)) if dark else (min(edges), min(label))
        assert (hi + .05) / (lo + .05) >= 4.5, (name, y, hi, lo)
    print("PASS rendered popup contrast", name, flush=True)
