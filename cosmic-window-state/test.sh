#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../blur-app-shell"
if [[ ${1:-} != --inside ]]; then
    export SWITCHER=${TEST_SWITCHER:-"$PWD/../cosmic-switcher/target/release/cosmic-switcher"}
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
{
    echo '{'
    grep -F '): Move(' ../cosmic-dam/backend/shortcuts.ron
    echo '(modifiers:[Super],key:"m"):Maximize,}'
} >"$shortcuts/custom"
"${TEST_COMP:-build/cosmic-comp}" >"$HOME/render.log" 2>&1 & comp=$!
trap 'kill ${fg:-} ${sw:-} "$comp" 2>/dev/null || true' EXIT
sleep 2
socket=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -n "$socket" ]]
export WAYLAND_DISPLAY="${socket##*/}"
python3 tests/window.py NudgeTest >"$HOME/nudge.log" 2>&1 & fg=$!
sleep 1
python3 ../cosmic-window-state/keys.py nudge
kill "$fg"
wait "$fg" || :
unset fg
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
# Check the Rust extension on a private desktop, with no old window patch.
"$SWITCHER" >"$HOME/switch.log" 2>&1 & sw=$!
sleep 1
state=$XDG_STATE_HOME/cosmic-window-state/org.example.MemoryTest.maximized
for run in save restore; do
    WAYLAND_DEBUG=client python3 tests/window.py MemoryTest >"$HOME/$run.log" 2>&1 & fg=$!
    sleep 1
    if [[ $run == save ]]; then
        python3 ../cosmic-window-state/keys.py toggle
    else
        grep -Eq 'set_window_geometry\(0, 0, 1280, [78][0-9][0-9]\)' "$HOME/$run.log"
        python3 ../cosmic-window-state/keys.py toggle
    fi
    kill "$fg"
    wait "$fg" || :
    sleep .5
    if [[ $run == save ]]; then [[ $(cat "$state") == 1 ]]
    else [[ $(cat "$state") == 0 ]]; fi
done
echo PASS
