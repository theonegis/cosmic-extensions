#!/bin/bash
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/.."
mkdir -p build
if [[ ${1:-} != --inside ]]; then
    export BIN="${BIN:-$PWD/build/cosmic-workspaces-$(dpkg-query -W -f='${Version}' cosmic-workspaces)/target/release/cosmic-workspaces}" COMP="$HOME/.local/lib/blur-app-shell/cosmic-comp"
    deps=$PWD/../blur-app-shell/build/deps/usr
    export PATH="$deps/bin:/usr/bin:/bin" LD_LIBRARY_PATH="$deps/lib/x86_64-linux-gnu"
    d=$(mktemp -d "$PWD/build/drag-XXXXXX")
    echo "$d"
    export XDG_RUNTIME_DIR="$d" XDG_CONFIG_HOME="$d/config" XDG_CACHE_HOME="$d/cache" XDG_DATA_HOME="$d/data" XDG_STATE_HOME="$d/state"
    mkdir -p "$d/config/cosmic/com.system76.CosmicComp/v1"
    cp -a "$HOME"/.config/cosmic/com.system76.CosmicTheme.{Light,Dark,Mode} "$XDG_CONFIG_HOME/cosmic/"
    echo '(workspace_mode: OutputBound, workspace_layout: Horizontal)' > "$d/config/cosmic/com.system76.CosmicComp/v1/workspaces"
    export HOME="$d" COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1 XDG_CURRENT_DESKTOP=COSMIC GDK_DEBUG=no-portals GTK_A11Y=none GSK_RENDERER=cairo VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    unset WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS COSMIC_SESSION_SOCK XDG_ACTIVATION_TOKEN
    cat > "$d/bus.conf" <<'BUS'
<busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen>
<policy context="default"><allow send_destination="*"/><allow receive_sender="*"/><allow own="*"/></policy></busconfig>
BUS
    screen=1280x800
    if [[ ${1:-} == --large ]]; then
        export TEST_LARGE=1
        screen=2560x1600
    fi
    exec xvfb-run -a -s "-screen 0 ${screen}x24" dbus-run-session --config-file="$d/bus.conf" -- bash tests/rounded.sh --inside
fi
d=$XDG_RUNTIME_DIR
[[ $HOME == "$PWD"/build/drag-* && $d == "$HOME" ]]
"$COMP" --no-xwayland >"$d/comp.log" 2>&1 & comp=$!
trap 'kill ${a:-} ${b:-} ${ws:-} "$comp" 2>/dev/null || true' EXIT
sleep 2
socket=$(find "$d" -type s -name 'wayland-*' -print -quit)
[[ -n $socket ]]
export WAYLAND_DISPLAY="${socket##*/}" GDK_BACKEND=wayland
if [[ ${TEST_LARGE:-} == 1 ]]; then
    python3 - <<'RESIZE'
from ctypes import CDLL, c_void_p
import re, subprocess
lib = CDLL("libX11.so.6")
lib.XOpenDisplay.restype = c_void_p
display = c_void_p(lib.XOpenDisplay(None))
tree = subprocess.check_output(["xwininfo", "-root", "-tree"], text=True)
win = re.search(r'(0x[0-9a-f]+) "Smithay"', tree)
assert win and display
lib.XResizeWindow(display, int(win[1], 16), 2560, 1600)
lib.XSync(display, 0)
RESIZE
    sleep 1
    python3 tests/window.py example.large Large --large & a=$!
else
    python3 tests/window.py example.one One & a=$!
    sleep .6
    python3 tests/window.py example.two Two & b=$!
fi
sleep 1
env -u DISPLAY WAYLAND_DEBUG=client "$BIN" >"$d/ws.log" 2>&1 & ws=$!
sleep 2
busctl --user call com.system76.CosmicWorkspaces /com/system76/CosmicWorkspaces com.system76.CosmicWorkspaces Show
sleep 2
if [[ ${TEST_LARGE:-} == 1 ]]; then
    python3 - "$d" <<'CHECK'
import os, sys, time
from pathlib import Path
from PIL import ImageGrab

root = Path(sys.argv[1])
def capture():
    return ImageGrab.grab(xdisplay=os.environ["DISPLAY"])

# Wait for the native workspace thumbnail. A screenshot of the original
# full-size window before Overview appears must not count as a pass.
def wait_thumbnail(channel):
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        image = capture()
        if image.getpixel((86, 113))[channel] > 185 and image.getpixel((135, 113))[1] > 170:
            return
        time.sleep(.2)
    raise AssertionError("workspace thumbnail did not update")

wait_thumbnail(0)
assert 'buffer_size(2240, 1360)' in (root / 'ws.log').read_text()
for i in range(5):
    if i == 4:
        (root / "change-color").touch()
        wait_thumbnail(2)
    time.sleep(.6)
    im = capture()
    w, h = im.size
    left, right = (im.getpixel((x, h*3//5)) for x in (w*2//5, w*3//5))
    print(left, right)
    if i in (0, 4):
        im.save(root / f"sample-{i}.png", compress_level=1)
    assert right[1] > 170 and right[0] < 90, "right side missing"
    if i < 4:
        assert left[0] > 185 and left[1] < 90, "left side missing"
    else:
        assert left[2] > 185 and left[0] < 90, "preview stopped updating"
        # Check the large texture path also retained rounded corners.
        for x, dx in ((201, 1), (2358, -1)):
            for y, dy in ((273, 1), (1582, -1)):
                edge = im.getpixel((x, 960))
                assert im.getpixel((x, y)) != edge, (x, y)
                assert im.getpixel((x + 7*dx, y + 7*dy)) == edge, (x, y)
CHECK
    echo 'PASS: large window content'
    exit 0
fi
python3 - <<'PYTHON'
from ctypes import CDLL,c_void_p
import os,subprocess,re,time
root=os.environ['XDG_RUNTIME_DIR']
assert '/build/drag-' in root and os.environ['HOME']==root
lib=CDLL("libX11.so.6");lib.XOpenDisplay.restype=c_void_p
display=c_void_p(lib.XOpenDisplay(None))
win=re.search(r'(0x[0-9a-f]+) "Smithay"',subprocess.check_output(["xwininfo","-root","-tree"],text=True))
assert win
lib.XSetInputFocus(display,int(win[1],16),1,0)
xt=CDLL("libXtst.so.6")
def sync(delay=.06):
    lib.XSync(display,0);time.sleep(delay)
def move(x,y):
    xt.XTestFakeMotionEvent(display,-1,int(x),int(y),0);sync()
def shot(name):
    sync(.45); subprocess.run(['import','-window','root',root+'/'+name+'.png'],check=True)
x=260
move(x,520);shot('before')
xt.XTestFakeButtonEvent(display,1,1,0);sync(.2)
for i in range(1,21):move(x+(360-x)*i/20,520-22*i)
shot('drag')
xt.XTestFakeButtonEvent(display,1,0,0);sync(1.0)
move(20,260);shot('after')

from PIL import Image
# A blank GTK window spans 540 x 410 logical pixels. Test all four
# corners against the centre of the edge, independent of light/dark theme.
im=Image.open(root+'/after.png').convert("RGB")
for x,dx in ((370,1),(909,-1)):
    for y,dy in ((323,1),(732,-1)):
        def pixel(n):
            return im.getpixel((x+dx*n,y+dy*n))
        assert sum(abs(a-b) for a,b in zip(pixel(0),pixel(16)))>100, (x,y,pixel(0))
        assert pixel(7)==pixel(16), (x,y)
PYTHON
grep -q 'move_to_ext_workspace(' "$d/ws.log"
[[ $(grep -c 'workspace_manager_v1#.*\.workspace(new id' "$d/ws.log") -eq 3 ]]
echo 'PASS: clipped window corners, drag and dynamic workspace creation'
