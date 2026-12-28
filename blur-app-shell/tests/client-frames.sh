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
cc -I"$HOME" tests/frame-client.c "$HOME/xdg-shell.c" -lwayland-client -o "$HOME/client"
for mode in plain geometry input; do
    "$HOME/client" "$mode" & fg=$!
    sleep 1
    import -window root "$HOME/$mode.png"
    kill "$fg"
    wait "$fg" || :
    sleep .3
done
python3 - <<'PY'
from pathlib import Path
from PIL import Image
for mode in ('plain', 'geometry', 'input'):
    im=Image.open(Path.home() / (mode+'.png')).convert('RGB')
    row=[im.getpixel((x,300)) for x in range(640)]
    first=row.index((255,255,255))
    extra=sum(px!=row[0] for px in row[:first])
    print(mode,first,extra)
    assert (extra>0)==(mode=='plain')
PY
display=$(ps --ppid "$comp" -o args= | awk '/Xwayland /{print $2;exit}')
[[ $display =~ ^:[0-9]+$ && $display != "$DISPLAY" ]]
cc tests/frame-x11.c -lX11 -o "$HOME/xclient"
for mode in xplain xframe; do
    DISPLAY="$display" "$HOME/xclient" "$mode" & fg=$!
    sleep 1.2
    import -window root "$HOME/$mode.png"
    kill "$fg"
    wait "$fg" || :
    sleep .35
done
python3 - <<'PY'
from pathlib import Path
from PIL import Image
for mode in ('xplain','xframe'):
    im=Image.open(Path.home() / (mode+'.png')).convert('RGB')
    row=[im.getpixel((x,300)) for x in range(640)]
    first=row.index((255,255,255))
    extra=sum(px!=row[0] for px in row[:first-20])
    print(mode,first,extra)
    assert (extra>0)==(mode=='xplain')
PY
