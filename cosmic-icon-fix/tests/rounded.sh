#!/bin/bash
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/.."
mkdir -p build
if [[ ${1:-} != --inside ]]; then
    export BIN="${BIN:-$PWD/../cosmic-switcher/target/release/cosmic-switcher}" COMP=/usr/bin/cosmic-comp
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
    screen=2560x1600
    export TEST_LARGE=1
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
fi
sleep 1
env -u DISPLAY WAYLAND_DEBUG=client "$BIN" >"$d/ws.log" 2>&1 & ws=$!
sleep 2
env -u DISPLAY "$BIN" --overview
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
        if image.getpixel((1150, 130))[channel] > 185 and image.getpixel((1210, 130))[1] > 170:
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
    left, right = (im.getpixel((x, 450)) for x in (w//2-100, w//2+100))
    print(left, right)
    if i in (0, 4):
        im.save(root / f"sample-{i}.png", compress_level=1)
    assert right[1] > 170 and right[0] < 90, "right side missing"
    if i < 4:
        assert left[0] > 185 and left[1] < 90, "left side missing"
    else:
        assert left[2] > 185 and left[0] < 90, "preview stopped updating"
        # A full window must leave a rounded, unpainted corner at all four edges.
        from PIL import ImageChops
        red,green,blue=im.convert('RGB').split()
        box=ImageChops.lighter(ImageChops.subtract(blue,red),ImageChops.subtract(green,red))
        box=box.point(lambda v:255 if v>140 else 0)
        l,t,r,b=box.crop((0,260,w,h)).getbbox()
        t+=260
        b+=260
        assert r-l>600 and b-t>380
        for x,dx in [(l,1),(r-1,-1)]:
            for y,dy in [(t,1),(b-1,-1)]:
                assert box.getpixel((x,y))==0 and box.getpixel((x+8*dx,y+8*dy))==255
CHECK
    echo 'PASS: large window content'
fi
