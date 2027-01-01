#!/bin/bash
# A private X server, session bus, compositor and home only. Never drive the actual session.
set -euo pipefail
cd "$(dirname "$0")/../.."
export PATH="$PWD/blur-app-shell/build/deps/usr/bin:/usr/bin:/bin"
export LD_LIBRARY_PATH="$PWD/blur-app-shell/build/deps/usr/lib/x86_64-linux-gnu:$PWD/cosmic-overlays/build/deps/usr/lib/x86_64-linux-gnu"
if [[ ${1:-} != inner ]];then
    unset DISPLAY XAUTHORITY WAYLAND_DISPLAY WAYLAND_SOCKET COSMIC_SESSION_SOCK X_PRIVILEGED_WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS COSMIC_NOTIFICATIONS
    export HOME="$(mktemp -d /tmp/dam-shell-test-XXXXXXXX)"
    trap 'rm -rf -- "$HOME"' EXIT
    export XDG_RUNTIME_DIR="$HOME/run" XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share" XDG_STATE_HOME="$HOME/.local/state"
    mkdir -m700 "$XDG_RUNTIME_DIR"
    export GDK_DEBUG=no-portals GTK_A11Y=none XDG_CURRENT_DESKTOP=Test GDK_BACKEND=x11 GSK_RENDERER=cairo COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1
    xvfb-run -a -s '-screen 0 1280x800x24' dbus-run-session -- bash cosmic-shell-kit/tests/nested.sh inner
    exit 0
fi
[[ "$HOME" == /tmp/dam-shell-test-* && "$XDG_CONFIG_HOME" == "$HOME/.config" ]]
export GDK_BACKEND=wayland GIO_USE_VFS=local
log=$PWD/cosmic-shell-kit/build
mkdir -p "$log"
/usr/bin/cosmic-comp --no-xwayland >"$log/comp.log" 2>&1 & comp=$!
trap 'kill ${icons:-} ${bg:-} ${fg:-} ${app:-} "$comp" 2>/dev/null || :' EXIT
sleep 2
socket=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -n "$socket" ]]
export WAYLAND_DISPLAY="${socket##*/}"
dir="$XDG_CONFIG_HOME/cosmic/com.system76.CosmicFiles/v1"
mkdir -p "$HOME/Desktop" "$dir"
echo '(show_content:true,)' >"$dir/desktop"
touch "$HOME/Desktop/中文.txt" "$HOME/Desktop/Readme.pdf" "$HOME/Desktop/Hidden.pdf"
echo 'Hidden.pdf' >"$HOME/Desktop/.hidden"
snap(){
    sleep 1
    python3 - "$log/$1.png" <<'PY'
from PIL import ImageGrab
import os,sys
im=ImageGrab.grab(xdisplay=os.environ["DISPLAY"])
im.save(sys.argv[1])
im.thumbnail((560,350))
im.save(sys.argv[1].replace('.png','-mini.png'))
PY
}
cosmic-overlays/target/release/cosmic-overlays desktop >"$log/icons.log" 2>&1 & icons=$!
snap desktop
python3 - <<'PYTHON'
from ctypes import CDLL,c_void_p
import os,subprocess,time
assert os.environ['HOME'].startswith('/tmp/dam-shell-test-')
x=CDLL('libX11.so.6')
x.XOpenDisplay.restype=c_void_p
t=CDLL('libXtst.so.6')
d=c_void_p(x.XOpenDisplay(None))
win=int(subprocess.check_output(["xwininfo","-name","Smithay"]).decode().split("Window id: ")[1].split()[0],16)
x.XSetInputFocus(d,win,2,0)
t.XTestFakeMotionEvent(d,0,1225,40,50)
for b in [1,0]:t.XTestFakeButtonEvent(d,1,b,40)
for k in [65,38,36]:
 for b in [1,0]:t.XTestFakeKeyEvent(d,k,b,90)
x.XSync(d,0)
PYTHON
snap renamed
test -e "$HOME/Desktop/a.pdf"
echo '(show_content:false,)' >"$dir/desktop"
snap disabled
kill -0 "$icons"
python3 blur-app-shell/tests/window.py Backdrop & bg=$!
sleep .6
python3 blur-app-shell/tests/window.py Foreground & fg=$!
sleep .6
switcher=cosmic-switcher/target/release/cosmic-switcher
RUST_LOG=cosmic_switcher=debug "$switcher" >"$log/picker.log" 2>&1 & app=$!
sleep 1
"$switcher" --overview
snap overview
python3 - <<'PYTHON'
from ctypes import CDLL,c_void_p
import os,subprocess,time
assert os.environ['HOME'].startswith('/tmp/dam-shell-test-')
x=CDLL('libX11.so.6')
x.XOpenDisplay.restype=c_void_p
t=CDLL('libXtst.so.6')
d=c_void_p(x.XOpenDisplay(None))
win=int(subprocess.check_output(["xwininfo","-name","Smithay"]).decode().split("Window id: ")[1].split()[0],16)
x.XSetInputFocus(d,win,2,0)
t.XTestFakeMotionEvent(d,0,320,420,30)
t.XTestFakeButtonEvent(d,1,1,50)
t.XTestFakeMotionEvent(d,0,560,250,50)
t.XTestFakeMotionEvent(d,0,720,100,100)
t.XTestFakeButtonEvent(d,1,0,100)
x.XSync(d,0)
PYTHON
snap moved
"$switcher" --cancel
kill -0 "$app"
python3 - "$log" <<'PY'
from PIL import Image,ImageChops
import sys
def pic(n):
 return Image.open(sys.argv[1]+'/'+n+'.png').convert('RGB')
diff=ImageChops.difference(pic('desktop'),pic('disabled')).getbbox()
print('desktop',diff)
assert diff and diff[0]>900 and diff[3]<270
assert ImageChops.difference(pic("overview"),pic("moved")).getbbox()[2]>900
im=pic('overview').convert('L')
box=im.crop((0,225,606,645)).point(lambda x:255 if x>244 else 0).getbbox()
x,y,right,bottom=box
y+=225
bottom+=225
assert right-x>400 and bottom-y>300
for a,b,dx,dy in [(x,y,1,1),(right-1,y,-1,1),(x,bottom-1,1,-1),(right-1,bottom-1,-1,-1)]:
    assert im.getpixel((a,b))<100 and im.getpixel((a+12*dx,b))>200
    assert im.getpixel((a,b+12*dy))>200
assert im.getpixel(((x+right)//2,(y+bottom)//2))==255
# The second window must still have crisp dark and light stripes.
strip=[im.getpixel((x,365)) for x in range(720,1090)]
assert sum(abs(a-b)>100 for a,b in zip(strip,strip[1:]))>10
PY
grep -q 'Received preview' "$log/picker.log"

# Resolve icons strictly within a stock applet on this isolated seat.
directory=$HOME/kit
mkdir -p "$directory/icons/Colloid-Tabler/status"
cp -r cosmic-tabler-icons/build/icons "$directory/icons/Colloid-Tabler/status/symbolic"
cat >"$directory/icons/Colloid-Tabler/index.theme" <<'THEME'
[Icon Theme]
Name=Colloid-Tabler
Directories=status/symbolic
Inherits=Cosmic
[status/symbolic]
Size=24
Type=Scalable
MinSize=1
MaxSize=512
Context=Status
THEME
for style in Light Dark;do
dir=$XDG_CONFIG_HOME/cosmic/com.system76.CosmicTheme.$style/v2
mkdir -p "$dir"
echo '"Colloid-Tabler"' >"$dir/icon_theme"
done
export XDG_DATA_DIRS="$directory:/usr/local/share:/usr/share" COSMIC_PANEL_NAME=Panel
for item in power bluetooth audio tiling; do
 timeout -k 1 1.5 strace -f -e trace=openat -o "$log/$item.trace" /usr/bin/cosmic-applet-$item >"$log/$item.log" 2>&1 || :
 grep -m1 -E '/kit/.+svg' "$log/$item.trace"
done
for action in overview grid;do
 "${KIT_BINARY:-$PWD/cosmic-shell-kit/target/release/cosmic-shell-kit}" "$action" >"$log/$action.log" 2>&1 & stage=$!
 sleep 1.2
 kill -0 "$stage"
 kill "$stage"
 wait "$stage" || :
done
