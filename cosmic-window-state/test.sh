#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../blur-app-shell"
if [[ ${1:-} != --inside ]]; then
    export ELYBIN=$HOME/.local/bin
    export PATH="$PWD/build/deps/usr/bin:$PATH" LD_LIBRARY_PATH="$PWD/build/deps/usr/lib/x86_64-linux-gnu"
    unset WAYLAND_DISPLAY COSMIC_SESSION_SOCK DBUS_SESSION_BUS_ADDRESS
    export GDK_DEBUG=no-portals GTK_A11Y=none XDG_CURRENT_DESKTOP=Test
    export HOME="$(mktemp -d "/tmp/window-test-XXXXXX")"
    export XDG_RUNTIME_DIR="$HOME/run" GDK_BACKEND=x11 GSK_RENDERER=cairo COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1
    export XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share" XDG_STATE_HOME="$HOME/.local/state"
    mkdir -m700 "$XDG_RUNTIME_DIR"
    exec xvfb-run -a -s '-screen 0 1280x900x24' dbus-run-session -- bash ../cosmic-window-state/test.sh --inside
fi
[[ "$HOME" == /tmp/window-test-* && "$XDG_CONFIG_HOME" == "$HOME/.config" ]]
echo "$HOME"
export GDK_BACKEND=wayland
shortcuts="$XDG_CONFIG_HOME/cosmic/com.system76.CosmicSettings.Shortcuts/v1"
mkdir -p "$shortcuts"
echo '{(modifiers:[Super],key:"Left"):Move(Left),(modifiers:[Super],key:"Right"):Move(Right),(modifiers:[Super],key:"m"):Maximize,}' >"$shortcuts/custom"
"${TEST_COMP:-build/cosmic-comp}" >"$HOME/render.log" 2>&1 & comp=$!
trap 'kill ${fg:-} "$comp" 2>/dev/null || true' EXIT
sleep 2
socket=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -n "$socket" ]]
export WAYLAND_DISPLAY="${socket##*/}"
state=$XDG_STATE_HOME/cosmic-window-state; mkdir -p "$state" "$XDG_STATE_HOME/cosmic-ely-windows"
echo "80 60 890 620 0" >"$XDG_STATE_HOME/cosmic-ely-windows/ely-doc"
echo "100 50 960 640 1" >"$state/ely-table.state"
if [[ ${SKIP_ELY:-0} != 1 && -x $ELYBIN/ely-doc && -x $ELYBIN/ely-table && -x $ELYBIN/ely-show && -x $ELYBIN/ely-pdf ]]; then
n=0
for app in ely-doc ely-table ely-show ely-pdf ely-doc ely-table ely-show; do
n=$((n+1))
env -u DISPLAY WAYLAND_DEBUG=client "$ELYBIN/$app" >"$HOME/$app.log" 2>&1 & fg=$!
sleep 3
if [[ $n == 3 || $n == 6 ]]; then python3 ../cosmic-window-state/keys.py toggle; sleep .6; fi
grep -E 'set_app_id|set_window_geometry|xdg_toplevel.*configure\(' "$HOME/$app.log"|tail -5 || true
python3 ../cosmic-window-state/keys.py
if kill -0 "$fg" 2>/dev/null; then echo force; fi
kill "$fg" 2>/dev/null || :
wait "$fg" || :
sleep .4
echo "$app"; cat "$state/$app.state" || true
done
[[ $(cat "$state/ely-doc.state") == "80 60 890 620 0" ]]
[[ $(cat "$state/ely-table.state") == "100 50 960 640 0" ]]
[[ $(cat "$state/ely-show.state") == *" 1" ]]
[[ $(cat "$state/ely-pdf.state") == *" 0" ]]
grep -q 'set_window_geometry(0, 0, 890, 620)' "$HOME/ely-doc.log"
grep -q 'set_window_geometry(0, 0, 1280, 800)' "$HOME/ely-show.log"
fi
for run in 1 2; do
    env WAYLAND_DEBUG=client python3 ../cosmic-window-state/client.py "$run" >"$HOME/gtk$run.log" 2>&1 & fg=$!
    wait "$fg"
    sleep .3
    cat "$state/org.example.StateTest.state"
    [[ $(cat "$state/org.example.StateTest.state") == *" 730 460 0" ]]
done
grep -q 'set_window_geometry(0, 0, 730, 460)' "$HOME/gtk2.log"
python3 ../cosmic-window-state/client.py fixed >"$HOME/fixed.log" 2>&1
[[ ! -f "$state/org.example.Fixed.state" ]]
# A resizable, parentless top-level with a dialog role must ignore stale
# state without deleting it or rewriting it on close.
aux="$state/org.example.FilesDialog.Rename.state"
echo '304 113 877 640 0' > "$aux"
env WAYLAND_DEBUG=client python3 ../cosmic-window-state/client.py aux >"$HOME/aux.log" 2>&1
grep -q 'set_window_geometry(0, 0, 400, 250)' "$HOME/aux.log"
! grep -q 'set_window_geometry(0, 0, 877, 640)' "$HOME/aux.log" || exit 1
[[ $(cat "$aux") == '304 113 877 640 0' ]]
display=$(ps --ppid "$comp" -o args= | awk '/Xwayland /{print $2;exit}')
echo "nested Xwayland $display"
if [[ $display =~ ^:[0-9]+$ ]] && command -v xterm >/dev/null; then
    for geometry in 90x26 50x18; do
        DISPLAY="$display" xterm -class WindowStateXTerm -geometry "$geometry" -e sleep 2 & fg=$!
        wait "$fg"
        sleep .5
        cat "$state/WindowStateXTerm.state"
        if [[ $geometry == 90x26 ]]; then original=$(cat "$state/WindowStateXTerm.state"); else [[ $(cat "$state/WindowStateXTerm.state") == "$original" ]]; fi
    done
fi
# This maximized fixture acknowledges every configure but never resizes.
# A snap must elicit exactly two identical size requests, never a loop.
for proto in stable/xdg-shell/xdg-shell staging/xdg-dialog/xdg-dialog-v1 unstable/xdg-decoration/xdg-decoration-unstable-v1; do
    xml=/usr/share/wayland-protocols/$proto.xml
    dest=$HOME/$(basename "$(dirname "$proto")")
    wayland-scanner client-header "$xml" "$dest.h"
    wayland-scanner private-code "$xml" "$dest.c"
done
cc -I"$HOME" tests/frame-client.c "$HOME"/xdg-*.c -lwayland-client -o "$HOME/stale-size"
for direction in left right responsive; do
    if [[ $direction == responsive ]]; then
        # A conforming GTK client accepts the very first snap.
        WAYLAND_DEBUG=client python3 tests/window.py SnapControl >"$HOME/$direction.log" 2>&1 & fg=$!
        sleep 1
        python3 ../cosmic-window-state/keys.py toggle
        python3 ../cosmic-window-state/keys.py right
    else
        WAYLAND_DEBUG=client "$HOME/stale-size" maximized >"$HOME/$direction.log" 2>&1 & fg=$!
        sleep 1
        python3 ../cosmic-window-state/keys.py "$direction"
    fi
    kill "$fg"
    wait "$fg" || :
    python3 - "$HOME/$direction.log" "$direction" <<'CHECK'
import re,sys
log=open(sys.argv[1]).read()
sizes=[(int(w),int(h)) for w,h in re.findall(r'xdg_toplevel[@#]\d+\.configure\((\d+), (\d+),',log)]
width,height=max(sizes)
snaps=[s for s in sizes[sizes.index((width,height))+1:] if 0 < s[0] <= width//2 and s[1] > height//2]
if sys.argv[2]=='responsive':
    assert len(snaps)==1, sizes
    w,h=snaps[0]
    assert f'set_window_geometry(0, 0, {w}, {h})' in log, sizes
else:
    assert len(snaps)==2 and snaps[0]==snaps[1], sizes
print('snap retry',sys.argv[1],snaps)
CHECK
done
echo PASS
