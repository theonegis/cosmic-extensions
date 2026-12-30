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
       inset-square inset-square-hidpi
       unhinted late-body alpha-full alpha-solid halo-offset halo-hidpi opaque-understated input input-thin input-split input-subtract opaque-inset modal nonmodal nonmodal-geometry gtk-main modal-geometry fixed fixed-geometry modal-shadow popup popup-shadow popup-round popup-round-wide popup-round-shadow popup-white maximized fullscreen geometry-partial modal-round modal-round-shadow modal-hidpi-border modal-gains-shadow modal-loses-shadow)
for mode in "${modes[@]}"; do
    "$HOME/client" "$mode" & fg=$!
    sleep 1
    import -window root "$HOME/$mode.png"
    kill "$fg"
    wait "$fg" || :
    sleep .18
done
python3 - "${modes[@]}" <<'PY'
import sys
from pathlib import Path
from PIL import Image
for mode in sys.argv[1:]:
    im=Image.open(Path.home() / (mode+'.png')).convert('RGB')
    if mode in ('maximized','fullscreen'):
        # The nested COSMIC output is 1280x800 inside the 1280x900 Xvfb.
        assert im.crop((0,0,1280,800)).getextrema()==((255,255),)*3,mode
        print('unframed:',mode)
        continue
    if mode.startswith('popup'):
        # Compare a white-on-white popup to its contrasting control.
        if mode=='popup-white':
            contrast=Image.open(Path.home() / 'popup.png').convert('RGB')
            from PIL import ImageChops
            mask=ImageChops.difference(contrast,im)
            x,y,right,bottom=mask.getbbox()
            assert (right-x,bottom-y)==(220,140),mask.getbbox()
            assert im.getpixel((x,y))[0]<253 and im.getpixel((x-1,y+70))[0]<245
            continue
        red=(255,0,0)
        col=[im.getpixel((640,y)) for y in range(900)]
        y=col.index(red)
        row=[im.getpixel((x,y+70)) for x in range(1280)]
        x=row.index(red)
        assert row.count(red)==220 and col.count(red)==140, mode
        # Shadow must continue around the corner, never a square white hole.
        for left,sx in ((x,1),(x+219,-1)):
            for top,sy in ((y,1),(y+139,-1)):
                corner=im.getpixel((left,top))
                if mode=='popup-shadow':
                    # Clipping would discard the client's shadow along with its corners.
                    assert corner==red,(mode,'client corner clipped',corner)
                    continue
                assert corner[1]>0 and corner[0]<253,(mode,corner)
                if mode=='popup-round-wide':
                    # The old square shadow mask punched out a white triangle.
                    assert im.getpixel((left+sx,top+sy))[0]<253,mode
                elif 'round' in mode:
                    # These four pixels are inside the client's own 4px arc.
                    assert im.getpixel((left+sx,top+sy))==red,mode
                else:
                    assert im.getpixel((left+sx,top+sy))!=red,mode
        for line in (row,col):
            for side in (line,line[::-1]):
                i=side.index(red)
                edge=side[i-50:i]
                assert edge[0]==(255,255,255)
                if mode in ('popup-shadow','popup-round-shadow'):
                    assert all(abs(c-207)<=1 for px in edge[-20:] for c in px), (mode,edge)
                    assert set(edge[:-20])=={(255,255,255)}, (mode,edge)
                else:
                    assert len(set(edge))>6 and edge[-1][0]<245, (mode,edge)
                    assert all(r==g==b for r,g,b in edge), mode
        print('popup:',mode,x,y)
        continue
    row=[im.getpixel((x,300)) for x in range(640)]
    first=row.index((255,255,255))
    extra=sum(px!=row[0] for px in row[:first])
    print(mode,first,extra)
    assert (extra>0)==(mode not in ('wl-splash','wl-welcome')),mode
    if mode in ('modal-gains-shadow','modal-loses-shadow'):
        expected='modal-round-shadow' if mode=='modal-gains-shadow' else 'modal-round'
        reference=Image.open(Path.home() / (expected+'.png')).convert('RGB')
        assert im.tobytes()==reference.tobytes(), (mode,'stale or double shadow')
    if mode=='modal-round-shadow':
        assert set(row[:first-20])=={row[0]} and len(set(row[first-20:first]))==1,mode
        assert row[first-1]!=row[0],mode
    if mode=='modal-hidpi-border':
        # A two-physical-pixel translucent edge is a 1x border, not a shadow.
        assert first==311 and len(set(row[first-40:first-1]))>=3,mode
    if mode=='geometry-partial':
        assert row.count((255,255,255))==309 and row[first-2]!=row[0], mode
    if mode=='modal-shadow':
        # A square body and its exterior are replaced together, not double-shadowed.
        reference=Image.open(Path.home() / 'modal.png').convert('RGB')
        assert im.tobytes()==reference.tobytes(),(mode,'residual square shadow')
PY
display=$(ps --ppid "$comp" -o args= | awk '/Xwayland /{print $2;exit}')
[[ $display =~ ^:[0-9]+$ && $display != "$DISPLAY" ]]
cc tests/frame-x11.c -lX11 -o "$HOME/xclient"
modes=(xplain xborder xno-title xtitle xall xframe-csd xargb xargb-frame xargb-menu xargb-menu-shadow xargb-menu-tooltip xtooltip-ssd xdialog-ssd xmodal xnonmodal xframe xframe-offset xframe-wide xframe-dialog xfixed xtransient xutility xsplash xsplash-ssd xrole-splash xskip wps-main wps-doc wps-standalone wps-unmarked wps-export wps-splash wps-dialog wps-transient transerr)
for mode in "${modes[@]}"; do
    DISPLAY="$display" "$HOME/xclient" "$mode" & fg=$!
    sleep 1.2
    import -window root "$HOME/$mode.png"
    kill "$fg"
    wait "$fg" || :
    sleep .18
done
python3 - "${modes[@]}" <<'PY'
import sys
from pathlib import Path
from PIL import Image
for mode in sys.argv[1:]:
    im=Image.open(Path.home() / (mode+'.png')).convert('RGB')
    row=[im.getpixel((x,300)) for x in range(640)]
    first=row.index((255,255,255))
    if mode.startswith('xargb-menu'):
        edge=row[first-60:first]
        if mode=='xargb-menu-tooltip':
            assert set(edge)=={row[0]},mode
        elif mode=='xargb-menu-shadow':
            # The client paints a flat 0x30 alpha band. No system falloff outside it.
            white=(255,255,255)
            col=[im.getpixel((640,y)) for y in range(800)]
            assert im.getpixel((first,col.index(white)))==white,(mode,'client corner clipped')
            for line in ([im.getpixel((x,300)) for x in range(1280)],col):
                for side in (line,line[::-1]):
                    i=side.index(white)
                    assert set(side[i-60:i-20])=={side[0]},(mode,'extra shadow')
                    band=side[i-20:i]
                    assert len(set(band))==1 and all(0<a<b for a,b in zip(band[0],side[0])),(mode,band)
        else:
            assert len(set(edge))>=3 and edge[-1]!=row[0],(mode,edge)
            col=[im.getpixel((640,y)) for y in range(800)]
            assert im.getpixel((first,col.index((255,255,255))))!=(255,255,255),mode
        print('override:',mode)
        continue
    margin=0 if mode in ('xplain','xborder','xno-title','xtitle','xall','wps-main','wps-doc','wps-standalone','xargb','xargb-frame') else 20
    extra=sum(px!=row[0] for px in row[:first-margin])
    print(mode,first,extra)
    assert (extra>0)==(mode not in ('xtooltip-ssd','xsplash','xsplash-ssd','xrole-splash','wps-splash')),mode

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

# Square dialogs gain rounded corners and shadow without an extra title or outline.
for mode in ('modal','modal-geometry','nonmodal','nonmodal-geometry','fixed','fixed-geometry'):
    im=Image.open(Path.home() / (mode+'.png')).convert('RGB')
    white=(255,255,255)
    row=[im.getpixel((x,300)) for x in range(1280)]
    col=[im.getpixel((640,y)) for y in range(800)]
    assert im.getpixel((row.index(white),col.index(white)))!=white, mode
    for line,width in ((row,620),(col,390)):
        assert line.count(white)==width, mode
        for side in (line,line[::-1]):
            i=side.index(white)
            edge=side[i-50:i]
            assert len(set(edge))>=3 and edge[-1]!=side[0], (mode,edge)
            assert all(all(a<=b for a,b in zip(px,side[0])) for px in edge), mode

# Exercise symmetric and asymmetric shadow extents. From white toward the exterior
# expect the 1px COSMIC line immediately followed by the continuous focus band.
for mode in ('unhinted','late-body','alpha-full','alpha-solid','halo-offset','halo-hidpi','opaque-understated',
             'inset-square','inset-square-hidpi',
             'input','input-thin','input-split','input-subtract','opaque-inset',
             'plain','wl-csd','wl-document','xplain','xborder','xno-title','wps-main','wps-doc','wps-standalone',
             'geometry','geometry-partial','geometry-one','geometry-union','geometry-hidpi','gtk-main','xframe-csd','xargb','xargb-frame','xframe','geometry-offset','geometry-wide','xframe-offset','xframe-wide'):
    im=Image.open(Path.home() / (mode+'.png')).convert('RGB')
    white=(255,255,255)
    midlines=([im.getpixel((x,300)) for x in range(1280)],
              [im.getpixel((640,y)) for y in range(800)])
    expected = {'offset': (618,376), 'wide': (580,388), 'one': (660,419)}.get(mode.split('-')[-1], (620,390))
    if mode in ('plain','wl-csd','wl-document','inset-square','inset-square-hidpi',
                'xplain','xborder','xno-title','wps-main','wps-doc','wps-standalone'):
        expected=(660,430)
    expected={'input-thin':(656,427), 'input-subtract':(660,419),
              'alpha-solid':(660,430), 'opaque-understated':(660,430),
              'halo-hidpi':(618,376)}.get(mode,expected)
    # One pixel of the content on each side is covered by the system outline.
    for line,width in zip(midlines,expected):
        assert line.count(white)==width-2,(mode,width,line.count(white))
        for side in (line,line[::-1]):
            pos=side.index(white)
            band=side[pos-4:pos-1]
            assert len(set(band))==1 and band[0] not in (side[0],white,(0,0,0)),mode
            assert side[pos-1] not in (side[0],white,(0,0,0)),mode
            if mode in ('plain','wl-csd','xplain'):
                assert len(set(side[pos-45:pos-5]))>=3,(mode,'missing main shadow')
    # Check one pixel inside the outline, where a square fill can protrude
    # even if the client's outermost row and column appear rounded.
    xs,ys=((line.index(white),len(line)-1-line[::-1].index(white)) for line in midlines)
    if mode.startswith('inset-square'):
        # The antialiased focus ring can partially cover a leak. Compare
        # against an equally sized, fully clipped body on the same output.
        reference=Image.open(Path.home() / 'plain.png').convert('RGB')
    for x in xs:
        for y in ys:
            assert im.getpixel((x,y))!=white, (mode,'square corner',x,y)
            if mode.startswith('inset-square'):
                actual=im.getpixel((x,y))
                expected=reference.getpixel((x,y))
                assert max(abs(a-b) for a,b in zip(actual,expected))<=2, (mode,x,y,actual,expected)
    print('flush edges:',mode)
PY
