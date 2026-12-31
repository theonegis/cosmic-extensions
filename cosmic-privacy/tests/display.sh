#!/bin/bash
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/.."
if [[ ${1:-} != --inside ]];then
    mkdir -p build
    d=$(mktemp -d "$PWD"/build/display-XXXXXXXX)
    echo "$d"
    export XDG_RUNTIME_DIR="$d" XDG_DATA_HOME="$d/data" XDG_CONFIG_HOME="$d/config" XDG_CACHE_HOME="$d/cache" XDG_STATE_HOME="$d/state"
    export PIPEWIRE_RUNTIME_DIR="$d" TEST_PANEL="$HOME/.local/lib/cosmic-panel-ime/cosmic-panel"
    mkdir -p "$d/data/applications"

    if [[ -f "$HOME/.local/share/icons/Colloid-Tabler/index.theme" ]]; then
        mkdir -p "$d/data/icons"
        ln -s "$HOME/.local/share/icons/Colloid-Tabler" "$d/data/icons/"
        for mode in Light Dark; do
            theme="$XDG_CONFIG_HOME/cosmic/com.system76.CosmicTheme.$mode/v2"
            mkdir -p "$theme"
            echo '"Colloid-Tabler"' > "$theme/icon_theme"
        done
    fi
    export HOME="$d" COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1 XDG_CURRENT_DESKTOP=COSMIC LANG=zh_CN.UTF-8
    deps=$PWD/../blur-app-shell/build/deps/usr
    export PATH="$PWD/target/release:$deps/bin:/usr/bin:/bin" LD_LIBRARY_PATH="$deps/lib/x86_64-linux-gnu"
    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    unset PIPEWIRE_REMOTE WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS COSMIC_SESSION_SOCK
    cat >"$d/bus.conf" <<'BUS'
<busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen>
<policy context="default"><allow send_destination="*"/><allow receive_sender="*"/><allow own="*"/></policy></busconfig>
BUS
    exec xvfb-run -a -s '-screen 0 1280x800x24' dbus-run-session --config-file="$d/bus.conf" -- bash tests/display.sh --inside
fi
d=$XDG_RUNTIME_DIR
[[ $HOME == "$PWD"/build/display-* && $HOME == "$d" ]]
cp data/local.cosmic.Privacy.desktop "$d/data/applications/"
cfg=$XDG_CONFIG_HOME/cosmic/com.system76.CosmicPanel
mkdir -p "$cfg/v1" "$cfg.Panel/v1"
echo '["Panel"]' >"$cfg/v1/entries"
echo 'Some(["local.cosmic.Privacy"])' >"$cfg.Panel/v1/plugins_center"
echo 'None' >"$cfg.Panel/v1/plugins_wings"
"${TEST_COMP:-/usr/bin/cosmic-comp}" --no-xwayland >"$d/comp.log" 2>&1 & comp=$!
pipewire >"$d/pw.log" 2>&1 & pw=$!
trap 'kill "$pw" ${mon:-} ${panel:-} ${manager:-} "$comp" 2>/dev/null || true' EXIT
sleep 2
socket=$(find "$d" -type s -name 'wayland-*' -print -quit)
[[ -n $socket ]]
export WAYLAND_DISPLAY="${socket##*/}"
[[ -S $d/pipewire-0 ]]
cosmic-privacy --daemon >"$d/daemon.log" 2>&1 & mon=$!
"${TEST_PANEL}" >"$d/panel.log" 2>&1 & panel=$!
sleep 3
import -window root "$d/idle.png"
# UI fixture on a stock compositor. Portal and PipeWire parsers have separate tests.
cosmic-privacy --status
kill "$mon"; wait "$mon" || :; unset mon
python3 - <<'PYTHON' >"$d/cosmic-privacy/status.tmp"
import json, time
print(json.dumps(dict(active=[dict(kind=k, app="fixture", pid=0, via="Portal", since=int(time.time()), stream=None)
                              for k in ("Mic", "Camera", "Screen", "Shot", "Control", "Audio")],
                      recent=[], unavailable=[])))
PYTHON
mv "$d/cosmic-privacy/status.tmp" "$d/cosmic-privacy/status.json"
for _ in {1..40}; do
    sleep .2
    import -window root "$d/active.png"
    if ! compare -metric AE "$d/idle.png" "$d/active.png" null: 2>/dev/null; then break; fi
done
sleep .6
python3 - <<'PY'
from ctypes import CDLL,c_void_p
import time
lib=CDLL("libX11.so.6");lib.XOpenDisplay.restype=c_void_p
display=c_void_p(lib.XOpenDisplay(None))
import subprocess,re
win=re.search(r'(0x[0-9a-f]+) "Smithay"',subprocess.check_output(["xwininfo","-root","-tree"],text=True))
assert win
lib.XSetInputFocus(display,int(win[1],16),1,0);lib.XSync(display,0)
xt=CDLL("libXtst.so.6")
xt.XTestFakeMotionEvent(display,-1,640,15,0)
for state in [1,0]:
    lib.XSync(display,0);time.sleep(.15);xt.XTestFakeButtonEvent(display,1,state,0)
lib.XSync(display,0)
PY
sleep 1
import -window root "$d/popup.png"
python3 - "$d" <<'PYTHON'
from PIL import Image
import sys
def colors(name):
    with Image.open(sys.argv[1]+"/"+name+".png") as image:
        return len(image.convert("RGB").crop((470,55,800,213)).getcolors(60000))
assert colors("popup") > colors("idle")+100, "missing popup under the privacy icon"
PYTHON
cosmic-privacy --manage >"$d/manage.log" 2>&1 & manager=$!
sleep 3
import -window root "$d/manage.png"
kill -0 "$panel" "$manager" "$comp"
