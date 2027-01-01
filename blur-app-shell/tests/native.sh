#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ${1:-} != --inside ]]; then
    export PATH="$PWD/build/deps/usr/bin:$PATH" LD_LIBRARY_PATH="$PWD/build/deps/usr/lib/x86_64-linux-gnu"
    unset DISPLAY XAUTHORITY LD_PRELOAD WAYLAND_SOCKET WAYLAND_DISPLAY COSMIC_SESSION_SOCK DBUS_SESSION_BUS_ADDRESS
    export GDK_DEBUG=no-portals GTK_A11Y=none XDG_CURRENT_DESKTOP=Test
    session=$(mktemp -d /tmp/dam-native-test-XXXXXX)
    trap 'rm -rf -- "$session"' EXIT
    export HOME="$session"
    echo "Isolated display in $HOME"
    export XDG_RUNTIME_DIR="$HOME/run" GDK_BACKEND=x11 GSK_RENDERER=cairo COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1
    export XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share" XDG_STATE_HOME="$HOME/.local/state"
    mkdir -m700 "$XDG_RUNTIME_DIR"
    xvfb-run -a -s '-screen 0 1280x900x24' dbus-run-session -- bash tests/native.sh --inside
    exit 0
fi
[[ "$HOME" == /tmp/dam-native-test-* && "$XDG_CONFIG_HOME" == "$HOME/.config" ]]

export GDK_BACKEND=wayland
dir="$XDG_CONFIG_HOME/blur-app-shell"
mkdir -p "$dir"
export GIO_USE_VFS=local
/usr/bin/cosmic-comp --no-xwayland >"$HOME/render.log" 2>&1 & comp=$!
trap 'kill ${fg:-} ${bg:-} "$comp" 2>/dev/null || true' EXIT
sleep 2
socket=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -n "$socket" ]]
export WAYLAND_DISPLAY="${socket##*/}"
python3 tests/window.py Backdrop & bg=$!
sleep 1
export DAM_BLUR_TRACE=1
native="$PWD/build/native/release/cosmic-native-blur"
echo '{"org.example.Foreground":{"enabled":true,"opacity":75,"strength":10}}' > "$dir/rules.json"
# Check the mode actually negotiated with the stock compositor, including a
# client requesting server decorations before it sends the launch title.
for proto in stable/xdg-shell/xdg-shell staging/xdg-dialog/xdg-dialog-v1 unstable/xdg-decoration/xdg-decoration-unstable-v1; do
    xml=/usr/share/wayland-protocols/$proto.xml
    dest=$HOME/$(basename "$(dirname "$proto")")
    wayland-scanner client-header "$xml" "$dest.h"
    wayland-scanner private-code "$xml" "$dest.c"
done
cc -I"$HOME" tests/frame-client.c "$HOME"/xdg-*.c -lwayland-client -o "$HOME/frame-client"
for mode in check-main check-dialog check-splash check-default; do
    timeout 8 "$native" --app org.example.Foreground -- "$HOME/frame-client" "$mode"
done
"$native" --app org.example.Foreground -- python3 tests/window.py Foreground --splash & fg=$!
sleep 1
child=$(pgrep -P "$fg" -x python3)
for opacity in splash 75 82 off; do
    case "$opacity" in
        splash) ;; # Same app_id and geometry as the main view, rule already enabled.
        75) kill -USR2 "$child" ;;
        82|off)
            if [[ $opacity == off ]]; then echo '{}' > "$dir/new"
            else printf '{"org.example.Foreground":{"enabled":true,"opacity":%s,"strength":10}}' "$opacity" > "$dir/new"
            fi
            mv "$dir/new" "$dir/rules.json"
            sleep .1
            kill -USR1 "$child" ;;
    esac
    sleep 1.2
    kill -0 "$fg"
    python3 - "$opacity" <<'PY'
from PIL import ImageGrab,ImageStat
import os,sys
im=ImageGrab.grab(xdisplay=os.environ["DISPLAY"]).convert("L")
s=ImageStat.Stat(im.crop((600,330,760,430)))
v=sys.argv[1]
print(v,s.mean[0],s.stddev[0])
assert abs(s.mean[0]-{"splash":255,"75":223,"82":232,"off":255}[v])<2 and s.stddev[0]<3
PY
done

# Exercise the main-window profile without a ChatGPT install or account.
# The private sub-surface must work with blur disabled and hide in fullscreen.
kill "$child" "$bg"
wait "$fg" || true
unset fg bg
touch "$dir/disable-native"
echo 3 > "$dir/controls-chatgpt"
for mode in maximized fullscreen; do
    "$native" --app chatgpt -- "$HOME/frame-client" "controls-$mode" & fg=$!
    sleep 1.2
    kill -0 "$fg"
    python3 - "$mode" <<'PY'
from PIL import ImageGrab
import os,sys
im=ImageGrab.grab(xdisplay=os.environ["DISPLAY"]).convert("RGB")
# Locate the white test surface independently of compositor margins.
box=im.convert("L").point(lambda v:255 if v>=252 else 0).getbbox()
assert box,sys.argv
_,top,right,_=box
mask=im.crop((right-96,top+10,right,top+26)).convert("L")
for n in range(3):
    slot=mask.crop((32*n,0,32*(n+1),16))
    lo,hi=slot.getextrema()
    if sys.argv[1]=='fullscreen':
        assert lo>250,(box,lo,hi)
    else:
        assert lo<180 and hi<252,(box,lo,hi)
print("controls",sys.argv[1],box,mask.getextrema())
PY
    kill "$(pgrep -P "$fg" -x frame-client)"
    wait "$fg" || true
    unset fg
done
