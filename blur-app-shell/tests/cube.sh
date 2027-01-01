#!/bin/bash
# Exercise only a nested compositor and synthetic windows, never the live session.
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/.."
if [[ ${1:-} != --inside ]]; then
    mkdir -p build
    export TEST_COMP="$(realpath "${TEST_COMP:-build/cosmic-comp}")"
    export HOME="$(mktemp -d "$PWD"/build/cube-test-XXXXXXXX)"
    echo "$HOME"
    export XDG_RUNTIME_DIR="$HOME" XDG_CONFIG_HOME="$HOME/config" XDG_CACHE_HOME="$HOME/cache"
    export XDG_DATA_HOME="$HOME/data" XDG_STATE_HOME="$HOME/state" PIPEWIRE_RUNTIME_DIR="$HOME"
    unset WAYLAND_DISPLAY WAYLAND_SOCKET COSMIC_SESSION_SOCK DBUS_SESSION_BUS_ADDRESS XDG_ACTIVATION_TOKEN
    export GDK_DEBUG=no-portals GTK_A11Y=none XDG_CURRENT_DESKTOP=COSMIC GDK_BACKEND=wayland
    export GSK_RENDERER=cairo COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1
    deps=$PWD/build/deps/usr
    export PATH="$deps/bin:/usr/bin:/bin" LD_LIBRARY_PATH="$deps/lib/x86_64-linux-gnu"
    cat >"$HOME/bus.conf" <<'BUS'
<busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen>
<policy context="default"><allow send_destination="*"/><allow receive_sender="*"/><allow own="*"/></policy></busconfig>
BUS
    exec xvfb-run -a -s '-screen 0 1280x800x24' dbus-run-session --config-file="$HOME/bus.conf" -- bash tests/cube.sh --inside
fi
[[ $HOME == "$PWD"/build/cube-test-* && $XDG_RUNTIME_DIR == "$HOME" ]]
config=$XDG_CONFIG_HOME/cosmic
shortcuts=$config/com.system76.CosmicSettings.Shortcuts/v1
comp=$config/com.system76.CosmicComp/v1
mkdir -p "$shortcuts" "$comp"
echo "(workspace_mode: ${TEST_MODE:-OutputBound}, workspace_layout: Horizontal)" >"$comp/workspaces"
echo '{(modifiers:[Super],key:"Right"):NextWorkspace,(modifiers:[Super],key:"Left"):PreviousWorkspace,(modifiers:[Super],key:"f"):Fullscreen,}' >"$shortcuts/custom"
if [[ ${FLAT:-0} == 1 ]]; then touch "$XDG_CONFIG_HOME/disable-workspace-cube"; fi
"$TEST_COMP" --no-xwayland >"$HOME/log" 2>&1 & pid=$!
trap 'kill ${follower:-} ${client:-} "$pid" 2>/dev/null || true' EXIT
sleep 2
socket=$(find "$HOME" -type s -name 'wayland-*' -print -quit)
[[ -n $socket ]]
export WAYLAND_DISPLAY="${socket##*/}"
if [[ -n ${TEST_WINDOW_SERVICE:-} ]]; then
    "$TEST_WINDOW_SERVICE" & follower=$!
fi
python3 - <<'PY' &
import gi, os
gi.require_version("Gtk","4.0")
from gi.repository import Gtk, GLib
GLib.set_prgname('cube.fixture')
Gtk.init()
w = Gtk.Window(decorated=False)
w.set_default_size(600,460)
css = Gtk.CssProvider()
css.load_from_data(b'window {background: #ed2660;} #anchor {background: #2057ad;}')
Gtk.StyleContext.add_provider_for_display(w.get_display(),css,800)
if os.getenv("TEST_WINDOW_SERVICE"):
    # Keep the origin workspace alive while DAM moves the pink window.
    other = Gtk.Window(decorated=False)
    other.set_default_size(400,300)
    other.set_name("anchor")
    other.present()
    GLib.timeout_add(250, w.present)
else:
    w.present()
GLib.MainLoop().run()
PY
client=$!
sleep 1.6
python3 - <<'PY'
from ctypes import CDLL, c_void_p
import subprocess, time, os
from PIL import ImageGrab
x = CDLL('libX11.so.6')
xt = CDLL('libXtst.so.6')
x.XOpenDisplay.restype = c_void_p
display = c_void_p(x.XOpenDisplay(None))
win = int(subprocess.check_output(['xwininfo','-name','Smithay']).split(b'Window id: ')[1].split()[0],16)
x.XSetInputFocus(display,win,2,0)
x.XSync(display,0)
def grab():
    return ImageGrab.grab(xdisplay=os.environ["DISPLAY"])
def pink(pixel):
    r,g,b=pixel
    return r>140 and g<85 and b<145
def hotkey(key):
    for k, down in [(133,1),(key,1),(key,0),(133,0)]:
        xt.XTestFakeKeyEvent(display,k,down,5)
    x.XSync(display,0)

def sample():
    peak, partial = 0, False
    until = time.monotonic()+.65
    while time.monotonic()<until:
        im = grab()
        heights = [sum(pink(im.getpixel((x,y))) for y in range(0,800,4))*4
                   for x in range(50,1280,50)]
        # Ignore columns touching the rounded corners or a subpixel edge.
        heights = [h for h in heights if h>300]
        if len(heights)>=4:
            peak = max(peak, max(heights)-min(heights))
        width = sum(pink(im.getpixel((x,400))) for x in range(0,1280,16))*16
        partial |= 48 < width < 560
    print('peak height difference:',peak,'partial slide:',partial)
    assert peak<=24, "unexpected perspective"
    if os.getenv('FLAT')!='1':
        assert not partial, "unexpected workspace slide"
    return partial

assert pink(grab().getpixel((400,400)))
slid = False
for key, visible in [(114,False),(113,True)] * 2:
    hotkey(key)
    slid |= sample()
    assert pink(grab().getpixel((400,400))) == visible, "workspace did not switch"
if os.getenv('FLAT')=='1':
    assert slid, 'missing stock workspace slide'
service = os.getenv('TEST_WINDOW_SERVICE')
if service:
    def check(count):
        out = subprocess.check_output([service,'--check'],text=True)
        print(out.strip())
        assert f'windows here: {count},' in out
    check(2)
    for count in (1,2):
        hotkey(41)  # Super+F
        sample()
        check(count)
        assert pink(grab().getpixel((20,400))) == (count==1)
PY
kill -0 "$pid" "$client" ${follower:-}
echo PASS
