#!/bin/bash
# A private X server, session bus, compositor and home only. Never drive the actual session.
set -euo pipefail
cd "$(dirname "$0")/../.."
export PATH="$PWD/blur-app-shell/build/deps/usr/bin:/usr/bin:/bin"
export LD_LIBRARY_PATH="$PWD/blur-app-shell/build/deps/usr/lib/x86_64-linux-gnu:$PWD/cosmic-overlays/build/deps/usr/lib/x86_64-linux-gnu"
if [[ ${1:-} != inner ]];then
    unset DISPLAY XAUTHORITY WAYLAND_DISPLAY WAYLAND_SOCKET COSMIC_SESSION_SOCK X_PRIVILEGED_WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS COSMIC_NOTIFICATIONS DAEMON_NOTIFICATIONS_FD PANEL_NOTIFICATIONS_FD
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
if [[ ${OVERVIEW_LIGHT:-0} == 1 ]]; then
    mode="$XDG_CONFIG_HOME/cosmic/com.system76.CosmicTheme.Mode/v1"
    mkdir -p "$mode"
    echo false >"$mode/is_dark"
fi
log=$PWD/cosmic-shell-kit/build
mkdir -p "$log"
/usr/bin/cosmic-comp --no-xwayland >"$log/comp.log" 2>&1 & comp=$!
trap 'kill ${third:-} ${fourth:-} ${wall:-} ${icons:-} ${bg:-} ${fg:-} ${app:-} "$comp" 2>/dev/null || :' EXIT
sleep 2
socket=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -n "$socket" ]]
export WAYLAND_DISPLAY="${socket##*/}"
if [[ ${ONLY_ISLAND:-0} == 1 ]]; then
    python3 -u cosmic-desktop-widgets/scripts/test_island.py
    exit
fi
if [[ ${ONLY_BANNERS:-0} == 1 ]]; then
    python3 -u cosmic-shell-kit/tests/banners.py
    exit
fi
dir="$XDG_CONFIG_HOME/cosmic/com.system76.CosmicFiles/v1"
mkdir -p "$HOME/Desktop" "$dir"
echo '(show_content:true,)' >"$dir/desktop"
touch "$HOME/Desktop/中文.txt" "$HOME/Desktop/Readme.pdf" "$HOME/Desktop/Hidden.pdf"
echo 'Hidden.pdf' >"$HOME/Desktop/.hidden"
snap(){
    sleep 1
    python3 - "$log/$1.png" <<'PY'
from PIL import ImageGrab
import os,sys,time
im=ImageGrab.grab(xdisplay=os.environ["DISPLAY"])
# Software rendering may still be showing placeholder icons during startup.
if sys.argv[1].endswith('/overview.png'):
    for _ in range(15):
        if im.getpixel((440,450)) == (255,255,255):
            break
        time.sleep(.2)
        im=ImageGrab.grab(xdisplay=os.environ["DISPLAY"])
im.save(sys.argv[1])
im.thumbnail((560,350))
im.save(sys.argv[1].replace('.png','-mini.png'))
PY
}
if [[ ${ONLY_OVERVIEW:-0} != 1 ]];then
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
fi
NO_AT_BRIDGE=1 python3 cosmic-shell-kit/tests/overview.py wallpaper & wall=$!
snap wallpaper
kill -0 "$wall"
python3 blur-app-shell/tests/window.py Backdrop & bg=$!
sleep .6
python3 blur-app-shell/tests/window.py Foreground & fg=$!
sleep .6
switcher=cosmic-switcher/target/release/cosmic-switcher
mkdir -p "$HOME/.local/lib/cosmic-shell-kit"
touch "$HOME/.local/lib/cosmic-shell-kit/overview"
PATH="$HOME/bin:$PATH" RUST_LOG=cosmic_switcher=debug "$switcher" >"$log/picker.log" 2>&1 & app=$!
sleep 1
mkdir -p "$HOME/.local/bin"
ln -s "$PWD/$switcher" "$HOME/.local/bin/cosmic-switcher"
cosmic-shell-kit/workspaces
snap overview
overview_bus(){
    busctl --user --timeout=2 --auto-start=no call com.system76.CosmicWorkspaces /com/system76/CosmicWorkspaces com.system76.CosmicWorkspaces "$1"
}
overview_bus Hide
sleep .4
python3 blur-app-shell/tests/window.py Third & third=$!
sleep .6
overview_bus Show
snap three
overview_bus Hide
sleep .4
python3 blur-app-shell/tests/window.py Fourth & fourth=$!
sleep .6
overview_bus Show
snap four
overview_bus Hide
kill "$fourth" "$third"
unset third fourth
sleep .6
overview_bus Show
sleep 1
drive(){ python3 cosmic-shell-kit/tests/overview.py "$@"; }
drive 440 420 720 118
snap moved
drive 640 120 450 120
snap reordered
drive key 114
snap switched
overview_bus Hide
sleep .4
mkdir -p "$HOME/bin" "$XDG_CONFIG_HOME/cosmic/com.system76.CosmicComp/v1"
echo '(workspace_mode: OutputBound, action_on_typing: OpenApplications,)' >"$XDG_CONFIG_HOME/cosmic/com.system76.CosmicComp/v1/workspaces"
printf '%s\n' '#!/bin/sh' 'echo "$@" > "$HOME/search"' >"$HOME/bin/cosmic-app-library"
chmod +x "$HOME/bin/cosmic-app-library"
overview_bus Show
overview_bus Show
sleep .6
drive key 38
sleep .6
cat "$HOME/search"
grep -qx 'input a' "$HOME/search"
kill -0 "$app"
python3 - "$log" <<'PY'
from PIL import Image,ImageChops,ImageStat
import os,sys
def pic(n):
 return Image.open(sys.argv[1]+'/'+n+'.png').convert('RGB')
if os.environ.get('ONLY_OVERVIEW')!='1':
 diff=ImageChops.difference(pic('desktop'),pic('disabled')).getbbox()
 print('desktop',diff)
 assert diff and diff[0]>900 and diff[3]<270
assert ImageChops.difference(pic("overview"),pic("moved")).getbbox()[2]>900
# A striped test window must move between actual workspace thumbnails.
def edges(scene,x):
 shot=pic(scene).convert('L')
 row=[shot.getpixel((x+i,125)) for i in range(0,120,2)]
 return sum(abs(a-b)>175 for a,b in zip(row,row[1:]))
assert edges('moved',390)>15 and edges('moved',570)<6
assert edges('reordered',390)<6 and edges('reordered',570)>15
# No residual blur around cards or below the empty-state label.
wall=pic('wallpaper')
overview=pic('overview')
switched=pic('switched')
# Count actual frosted surfaces across a band clear of the rounded corners.
for name,count,width in [('overview',2,382),('three',3,382),('four',4,283)]:
    diff=ImageChops.difference(pic(name),wall)
    band=diff.crop((0,270,wall.width,280))
    mask=[bool(band.crop((x,0,x+1,10)).getbbox()) for x in range(wall.width)]
    edges_x=[x for x in range(1,len(mask)) if mask[x]!=mask[x-1]]
    assert len(edges_x)==2*count and abs(edges_x[0]+edges_x[-1]-wall.width)<=2,(name,edges_x)
    assert all(abs(b-a-width)<=2 for a,b in zip(edges_x[::2],edges_x[1::2])),(name,edges_x)
    assert all(b-a>=14 for a,b in zip(edges_x[1::2],edges_x[2::2])),(name,edges_x)
for scene,boxes in [
    (overview,[(80,100,340,180),(636,260,644,670),(100,700,1180,730),(60,249,62,251)]),
    (switched,[(300,315,940,650)]),
]:
    for box in boxes:
        assert not ImageChops.difference(scene.crop(box),wall.crop(box)).getbbox(),box
# The colored wallpaper tints the glass, while its fine stripes disappear.
for scene,box in [(overview,(430,261,560,278)),(overview,(490,80,600,87)),
                  (switched,(560,253,696,258))]:
    glass=ImageStat.Stat(scene.crop(box))
    assert min(ImageStat.Stat(wall.crop(box)).stddev) > 10,box
    assert max(glass.stddev) < 8, (box,glass.stddev)
    assert max(glass.mean)-min(glass.mean) > 6, (box,glass.mean)
    assert (glass.mean[0] > 128) == (os.environ.get('OVERVIEW_LIGHT') == '1')
im=overview.convert('L')
box=im.crop((0,290,606,704)).point(lambda x:255 if x>244 else 0).getbbox()
assert box, "Foreground preview never arrived"
x,y,right,bottom=box
y+=290
bottom+=290
assert 290 < right-x < 320 and 220 < bottom-y < 250,box
for a,b,dx,dy in [(x,y,1,1),(right-1,y,-1,1),(x,bottom-1,1,-1),(right-1,bottom-1,-1,-1)]:
    assert abs(im.getpixel((a,b))-im.getpixel((a+8*dx,b-4*dy))) < 8 and im.getpixel((a+12*dx,b))>244
    assert im.getpixel((a,b+12*dy))>244
assert im.getpixel(((x+right)//2,(y+bottom)//2))==255
# The second window must still have crisp dark and light stripes.
strip=[im.getpixel((x,365)) for x in range(700,976)]
assert sum(abs(a-b)>100 for a,b in zip(strip,strip[1:]))>10
PY
grep -q 'Received workspace preview' "$log/picker.log"
[[ ${ONLY_OVERVIEW:-0} != 1 ]] || exit 0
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
