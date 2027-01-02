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
    toggle=(1233,757)
    click(*toggle)
    snap("power-"+mode)
    click(1160,656)
    snap("confirm-"+mode)
    assert not calls
    click(640,453)  # cancel
    assert not calls
    click(*toggle)
    click(1160,698)
    assert not calls
    click(640,411)
    assert calls==["PowerOff"],calls
    click(*toggle)
    click(1160,656)
    assert calls==["PowerOff"]
    click(640,411)
    assert calls==["PowerOff","Reboot"],calls
    click(*toggle)
    click(1160,614)
    assert calls==["PowerOff","Reboot","Suspend"],calls
    # Recheck if policy changed after opening the menu.
    click(*toggle)
    permissions["Suspend"]="challenge"
    click(1160,614)
    assert len(calls)==3
    click(300,300)
    permissions.update(Reboot="no",PowerOff="inhibited")
    click(*toggle)
    click(1160,698)
    assert len(calls)==3
    click(300,300)
    click(300,300)  # blank background must not prevent subsequent keyboard entry
    snap("closed-"+mode)
    print("PASS private power simulation",mode,calls,flush=True)


def check_popup(image, name, dark=False):
    """Check rendered label contrast, including backend quad/image ordering."""
    if name.startswith('power-'):
        rows = [(1171, y, 60) for y in (614, 656, 698)]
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
            assert min(edges) > .55, (name, y, edges)
        label = [luminance(i, j) for i in range(x-10, x+10) for j in range(y-6, y+6)]
        hi, lo = (max(label), max(edges)) if dark else (min(edges), min(label))
        assert (hi + .05) / (lo + .05) >= 4.5, (name, y, hi, lo)
    print("PASS rendered popup contrast", name, flush=True)
