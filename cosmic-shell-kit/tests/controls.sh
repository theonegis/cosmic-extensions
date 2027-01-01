#!/bin/bash
# A private X server, session bus, compositor and home only. Never drive the actual session.
set -euo pipefail
cd "$(dirname "$0")/../.."
export PATH="$PWD/blur-app-shell/build/deps/usr/bin:/usr/bin:/bin"
export LD_LIBRARY_PATH="$PWD/blur-app-shell/build/deps/usr/lib/x86_64-linux-gnu:$PWD/cosmic-overlays/build/deps/usr/lib/x86_64-linux-gnu"
if [[ ${1:-} != inner ]];then
    unset DISPLAY XAUTHORITY WAYLAND_DISPLAY WAYLAND_SOCKET COSMIC_SESSION_SOCK X_PRIVILEGED_WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS COSMIC_NOTIFICATIONS
    export HOME="$(mktemp -d /tmp/dam-controls-XXXXXXXX)"
    trap 'rm -rf -- "$HOME"' EXIT
    export XDG_RUNTIME_DIR="$HOME/run" XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share" XDG_STATE_HOME="$HOME/.local/state"
    mkdir -m700 "$XDG_RUNTIME_DIR"
    export GDK_DEBUG=no-portals GTK_A11Y=none XDG_CURRENT_DESKTOP=Test GDK_BACKEND=x11 GSK_RENDERER=cairo COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1
    xvfb-run -a -s '-screen 0 1280x800x24' dbus-run-session -- bash cosmic-shell-kit/tests/controls.sh inner
    exit 0
fi
[[ "$HOME" == /tmp/dam-controls-* && "$XDG_CONFIG_HOME" == "$HOME/.config" ]]
export GDK_BACKEND=wayland GIO_USE_VFS=local
export XDG_CURRENT_DESKTOP=COSMIC GDK_BACKEND=wayland
cfg="$XDG_CONFIG_HOME/cosmic"
panel="$cfg/com.system76.CosmicPanel.Panel/v1"
kit="$HOME/.local/lib/cosmic-shell-kit"
mkdir -p "$panel" "$cfg/com.system76.CosmicPanel/v1" "$XDG_DATA_HOME/applications" "$kit" "$HOME/.local/bin"
echo '["Panel"]' > "$cfg/com.system76.CosmicPanel/v1/entries"
echo 'Some(["local.Tabler.TopbarNetwork","local.Tabler.TopbarBattery"])' > "$panel/plugins_center"
echo 'Some(([],[]))' > "$panel/plugins_wings"
echo '"Panel"' > "$panel/name"
echo 'Top' > "$panel/anchor"
touch "$kit/enabled"
cp cosmic-shell-kit/target/release/cosmic-shell-kit "$HOME/.local/bin/"
for name in Network Battery; do
cat > "$XDG_DATA_HOME/applications/local.Tabler.Topbar$name.desktop" <<EOF
[Desktop Entry]
Name=$name
Type=Application
Exec="$PWD/cosmic-tabler-icons/launch" cosmic-applet-${name,,}
NoDisplay=true
X-CosmicApplet=true
X-CosmicHoverPopup=Auto
EOF
done
/usr/bin/cosmic-comp --no-xwayland >"$HOME/comp.log" 2>&1 & comp=$!
trap 'kill ${p:-} "$comp" 2>/dev/null || :' EXIT
sleep 2
socket=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -n "$socket" ]]
export WAYLAND_DISPLAY="${socket##*/}"
/usr/bin/cosmic-panel >"$HOME/panel.log" 2>&1 & p=$!
sleep 5
python3 - <<'PY'
from ctypes import CDLL, c_void_p
import os
from PIL import ImageGrab
import subprocess
import time

assert os.environ['HOME'].startswith('/tmp/dam-controls-')
x=CDLL('libX11.so.6')
x.XOpenDisplay.restype=c_void_p
t=CDLL('libXtst.so.6')
d=c_void_p(x.XOpenDisplay(None))
win=int(subprocess.check_output(["xwininfo","-name","Smithay"]).decode().split("Window id: ")[1].split()[0],16)
x.XSetInputFocus(d,win,2,0)
def click(a,b):
    t.XTestFakeMotionEvent(d,0,a,b,100)
    x.XSync(d,0)
    time.sleep(.35)
    for state in (1,0):
        t.XTestFakeButtonEvent(d,1,state,90)
        x.XSync(d,0)
        time.sleep(.12)
    x.XSync(d,0)
    time.sleep(.4)
from PIL import ImageChops
def frame():
    return ImageGrab.grab(xdisplay=os.environ['DISPLAY']).convert('RGB')
# Wait until both SVGs are painted. Process startup alone is insufficient.
for _ in range(80):
    base=frame()
    boxes=[base.crop((x-9,8,x+9,24)).convert("L").getextrema() for x in (620,660)]
    if all(high-low>50 for low,high in boxes):
        break
    time.sleep(.2)
else:
    raise AssertionError("Panel controls did not render")
for mode, pos in [('network',620),('battery',660)]:
    subprocess.run(['pgrep','-f','^'+os.environ['HOME']+'/.local/bin/cosmic-shell-kit '+mode+'$'],check=True)
    click(pos,16)
    time.sleep(1)
    bounds=ImageChops.difference(base,frame()).crop((0,55,1280,800)).getbbox()
    print(mode, bounds)
    assert bounds and bounds[2]-bounds[0]>=300 and bounds[3]-bounds[1]>80
    click(30,750)
    time.sleep(.6)
    assert not ImageChops.difference(base,frame()).crop((0,75,1280,800)).getbbox()
PY
kill -0 "$p"
if grep -q 'panicked at' "$HOME/panel.log"; then exit 1; fi
