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

# Check the supported main-window layouts, including translucent ChatGPT.
# The private sub-surface must work with blur disabled and hide in fullscreen.
kill "$child" "$bg"
wait "$fg" || true
unset fg bg
echo '{"chatgpt":{"enabled":true,"opacity":82}}' > "$dir/rules.json"
for spec in chatgpt:glass chatgpt:maximized chatgpt:fullscreen \
    wechat:disabled wechat:floating com.rokartur.rscode:floating wemeetapp:floating \
    com.follow.clash:mismatch com.follow.clash:floating com.follow.clash:maximized \
    com.follow.clash:fullscreen; do
    app=${spec%:*}
    mode=${spec#*:}
    if [[ $mode != glass ]]; then touch "$dir/disable-native"; fi
    launcher=$app
    if [[ $mode == mismatch ]]; then launcher=wechat; fi
    if [[ $mode != disabled ]]; then echo 3 > "$dir/controls-$app"; fi
    TEST_CONTROLS_APP="$app" "$native" --app "$launcher" -- "$HOME/frame-client" "controls-$mode" & fg=$!
    sleep 1.2
    kill -0 "$fg"
    python3 - "$app" "$mode" <<'PY'
from PIL import ImageGrab
import os,sys
app,mode=sys.argv[1:]
im=ImageGrab.grab(xdisplay=os.environ["DISPLAY"]).convert("RGB")
# The client has a white body below 36 rows of changing header colors.
threshold=205 if mode=="glass" else 252
mask=im.convert("L").point(lambda v:255 if v>=threshold else 0)
box=mask.getbbox()
assert box,sys.argv
left,_,right,_=box
# The light discs may be brighter than a translucent white client body.
mid=(left+right)//2
body=mask.crop((mid,0,mid+1,im.height)).getbbox()[1]
top=body-36
pitch,height={'chatgpt':(32,36),'wechat':(44,32),'com.rokartur.rscode':(46,35),'wemeetapp':(32,25),'com.follow.clash':(46,32)}[app]
draw=mode not in ("disabled","mismatch","fullscreen")
for n in range(3):
    center=right-pitch*(n+.5)
    if app=="wemeetapp":
        center-=[1.5,1.,1.][n]
    changed=original=0
    for y in range(2,35):
        background=im.getpixel((right-175,top+y))
        for x in range(right-pitch*(n+1),right-pitch*n):
            if x>=right-10 and y<11 or x>=right-2:
                continue
            pixel=im.getpixel((x,top+y))
            r,g,b=pixel
            if min(r,b)-g>70:
                original+=1
                continue
            delta=max(abs(a-b) for a,b in zip(pixel,background))
            if delta>3:
                assert draw and (x+.5-center)**2+(y+.5-height/2)**2<=12.5**2,(app,box,n,x,y,delta)
                changed+=1
    assert (original==0 if draw else original>=6),(app,mode,n,"visible native pixels",original)
    if draw:
        assert changed>=290,(app,box,n,changed)
        # Distinguish a visible symbol from a blank opaque button.
        patch=im.crop((int(center)-6,top+height//2-6,int(center)+6,top+height//2+6))
        lo,hi=patch.convert("L").getextrema()
        assert hi-lo>70,(app,mode,n,lo,hi)
print('controls',app,mode,box,'continuous background')
PY
    # Without a matching rule the launcher execs the application directly.
    if [[ $mode == disabled ]]; then
        kill "$fg"
    else
        kill "$(pgrep -P "$fg" -x frame-client)"
    fi
    wait "$fg" || true
    unset fg
done
