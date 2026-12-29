#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ${1:-} != --inside ]]; then
    export PATH="$PWD/build/deps/usr/bin:$PATH" LD_LIBRARY_PATH="$PWD/build/deps/usr/lib/x86_64-linux-gnu"
    unset WAYLAND_DISPLAY COSMIC_SESSION_SOCK DBUS_SESSION_BUS_ADDRESS
    export GDK_DEBUG=no-portals GTK_A11Y=none XDG_CURRENT_DESKTOP=Test
    export HOME="$(mktemp -d "$PWD/build/session-XXXXXX")"
    export XDG_RUNTIME_DIR="$HOME/run" GDK_BACKEND=x11 GSK_RENDERER=cairo COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1
    export XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share" XDG_STATE_HOME="$HOME/.local/state"
    mkdir -m700 "$XDG_RUNTIME_DIR"
    exec xvfb-run -a -s '-screen 0 1280x900x24' dbus-run-session -- bash tests/client-frames.sh --inside
fi
[[ "$HOME" == "$PWD"/build/session-* && "$XDG_CONFIG_HOME" == "$HOME/.config" ]]
export GDK_BACKEND=wayland
dir="$XDG_CONFIG_HOME/blur-app-shell"
mkdir -p "$dir"
"${TEST_COMP:-build/cosmic-comp}" >"$HOME/render.log" 2>&1 & comp=$!
trap 'kill ${fg:-} ${bg:-} "$comp" 2>/dev/null || true' EXIT
sleep 2
socket=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -n "$socket" ]]
export WAYLAND_DISPLAY="${socket##*/}"
echo "$HOME"
xml=/usr/share/wayland-protocols/stable/xdg-shell/xdg-shell.xml
wayland-scanner client-header "$xml" "$HOME/xdg-shell.h"
wayland-scanner private-code "$xml" "$HOME/xdg-shell.c"
dialog_xml=/usr/share/wayland-protocols/staging/xdg-dialog/xdg-dialog-v1.xml
wayland-scanner client-header "$dialog_xml" "$HOME/xdg-dialog.h"
wayland-scanner private-code "$dialog_xml" "$HOME/xdg-dialog.c"
dec_xml=/usr/share/wayland-protocols/unstable/xdg-decoration/xdg-decoration-unstable-v1.xml
wayland-scanner client-header "$dec_xml" "$HOME/xdg-decoration.h"
wayland-scanner private-code "$dec_xml" "$HOME/xdg-decoration.c"
cc -I"$HOME" tests/frame-client.c "$HOME/xdg-decoration.c" "$HOME/xdg-dialog.c" "$HOME/xdg-shell.c" -lwayland-client -o "$HOME/client"
modes=(plain wl-csd wl-ssd wl-splash wl-welcome wl-document geometry geometry-offset geometry-wide geometry-one geometry-union geometry-hidpi
       unhinted alpha-full input input-thin input-split input-subtract opaque-inset modal nonmodal nonmodal-geometry gtk-main modal-geometry fixed fixed-geometry)
for mode in "${modes[@]}"; do
    "$HOME/client" "$mode" & fg=$!
    sleep 1
    import -window root "$HOME/$mode.png"
    kill "$fg"
    wait "$fg" || :
    sleep .3
done
python3 - "${modes[@]}" <<'PY'
import sys
from pathlib import Path
from PIL import Image
for mode in sys.argv[1:]:
    im=Image.open(Path.home() / (mode+'.png')).convert('RGB')
    row=[im.getpixel((x,300)) for x in range(640)]
    first=row.index((255,255,255))
    extra=sum(px!=row[0] for px in row[:first])
    print(mode,first,extra)
    assert (extra>0)==(mode in ('plain','wl-csd','wl-ssd','wl-document','geometry','geometry-offset','geometry-wide','geometry-one','geometry-hidpi','geometry-union','gtk-main'))
PY
display=$(ps --ppid "$comp" -o args= | awk '/Xwayland /{print $2;exit}')
[[ $display =~ ^:[0-9]+$ && $display != "$DISPLAY" ]]
cc tests/frame-x11.c -lX11 -o "$HOME/xclient"
modes=(xplain xborder xno-title xtitle xall xframe-csd xargb xargb-frame xtooltip-ssd xdialog-ssd xmodal xnonmodal xframe xframe-offset xframe-wide xframe-dialog xfixed xtransient xutility xsplash xsplash-ssd xrole-splash xskip wps-main wps-doc wps-standalone wps-unmarked wps-export wps-splash wps-dialog wps-transient transerr)
for mode in "${modes[@]}"; do
    DISPLAY="$display" "$HOME/xclient" "$mode" & fg=$!
    sleep 1.2
    import -window root "$HOME/$mode.png"
    kill "$fg"
    wait "$fg" || :
    sleep .35
done
python3 - "${modes[@]}" <<'PY'
import sys
from pathlib import Path
from PIL import Image
for mode in sys.argv[1:]:
    im=Image.open(Path.home() / (mode+'.png')).convert('RGB')
    row=[im.getpixel((x,300)) for x in range(640)]
    first=row.index((255,255,255))
    margin=0 if mode in ('xplain','xborder','xno-title','xtitle','xall','wps-main','wps-doc','wps-standalone','xargb','xargb-frame') else 20
    extra=sum(px!=row[0] for px in row[:first-margin])
    print(mode,first,extra)
    assert (extra>0)==(mode in ('xplain','xborder','xno-title','xtitle','xall','xframe-csd','xargb-frame','xframe','xframe-offset','xframe-wide','wps-main','wps-doc','wps-standalone'))

# Check the full upper edge too. A detached title bar will not change
# the horizontal midline. These fixtures should only contain client pixels.
for mode in ('xtooltip-ssd','xsplash','xsplash-ssd','xrole-splash','wps-splash','wl-splash','wl-welcome'):
    im=Image.open(Path.home() / (mode+'.png')).convert('RGB')
    white=(255,255,255)
    col=[im.getpixel((640,y)) for y in range(800)]
    top=col.index(white)
    margin=0 if mode.startswith('wl-') else 20
    assert set(col[:top-margin])=={col[0]}, (mode,'unexpected title bar or shadow')
    assert col.count(white)==390 and top>margin, (mode,'changed body')
    assert im.getpixel((330,top))==white,(mode,'clipped corner')
    print('bare surface:',mode)

# An X11 dialog without its own controls still needs the server title bar.
im=Image.open(Path.home() / 'xdialog-ssd.png').convert('RGB')
col=[im.getpixel((640,y)) for y in range(800)]
assert len(set(col[:col.index((255,255,255))-20]))>1, 'missing server title bar'

# Positive control: these clients explicitly request a server title bar.
for mode in ('wl-ssd','xtitle','xall'):
    im=Image.open(Path.home() / (mode+'.png')).convert('RGB')
    row=[im.getpixel((x,300)) for x in range(1280)]
    col=[im.getpixel((640,y)) for y in range(800)]
    white=(255,255,255)
    focus=row[row.index(white)-2]
    assert focus not in (row[0],white) and col.index(white)-col.index(focus)>10, mode
    print('server title:',mode)

# Reject any added decoration on all four sides, even on an edge with no margin.
for mode in ('unhinted','alpha-full','input','input-thin','input-split','input-subtract','opaque-inset',
             'nonmodal-geometry','xargb'):
    im=Image.open(Path.home() / (mode+'.png')).convert('RGB')
    white=(255,255,255)
    expected={'input-thin':(656,427),'input-subtract':(660,419)}.get(mode,(620,390))
    for line,width in zip(([im.getpixel((x,300)) for x in range(1280)],
                           [im.getpixel((640,y)) for y in range(800)]),expected):
        assert line.count(white)==width and set(line)=={white,line[0]}, (mode,width,line.count(white))
    print('no extra frame:',mode)

# Exercise symmetric and asymmetric shadow extents. From white toward the exterior
# expect the 1px COSMIC line immediately followed by the continuous focus band.
for mode in ('plain','wl-csd','wl-document','xplain','xborder','xno-title','wps-main','wps-doc','wps-standalone',
             'geometry','geometry-one','geometry-union','geometry-hidpi','gtk-main','xframe-csd','xargb-frame','xframe','geometry-offset','geometry-wide','xframe-offset','xframe-wide'):
    im=Image.open(Path.home() / (mode+'.png')).convert('RGB')
    white=(255,255,255)
    midlines=([im.getpixel((x,300)) for x in range(1280)],
              [im.getpixel((640,y)) for y in range(800)])
    expected = {'offset': (618,376), 'wide': (580,388), 'one': (660,419)}.get(mode.split('-')[-1], (620,390))
    if mode in ('plain','wl-csd','wl-document','xplain','xborder','xno-title','wps-main','wps-doc','wps-standalone'):
        expected=(660,430)
    # One pixel of the content on each side is covered by the system outline.
    for line,width in zip(midlines,expected):
        assert line.count(white)==width-2,(mode,width,line.count(white))
        for side in (line,line[::-1]):
            pos=side.index(white)
            band=side[pos-4:pos-1]
            assert len(set(band))==1 and band[0] not in (side[0],white,(0,0,0)),mode
            assert side[pos-1] not in (side[0],white,(0,0,0)),mode
    print('flush edges:',mode)
PY
