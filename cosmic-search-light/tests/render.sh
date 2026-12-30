#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ${1:-} != --inside ]]; then
    export BLUR_BUILD=${BLUR_BUILD:-"$(realpath ../blur-app-shell/build)"}
    export PATH="$BLUR_BUILD/deps/usr/bin:$PATH" LD_LIBRARY_PATH="$BLUR_BUILD/deps/usr/lib/x86_64-linux-gnu"
    unset WAYLAND_DISPLAY COSMIC_SESSION_SOCK DBUS_SESSION_BUS_ADDRESS COSMIC_SEARCH_LIGHT_BLUR
    export HOME="$(mktemp -d /tmp/light-render.XXXXXXXX)"
    echo "Test images in $HOME"
    export XDG_RUNTIME_DIR="$HOME/run" GDK_BACKEND=x11 COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1
    export XDG_STATE_HOME="$HOME/.local/state" XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share"
    export GIO_USE_VFS=local GDK_DEBUG=no-portals GTK_A11Y=none XDG_CURRENT_DESKTOP=Test NO_AT_BRIDGE=1
    mkdir -m700 "$XDG_RUNTIME_DIR"
    exec xvfb-run -a -e /dev/stderr -s '-screen 0 1280x900x24' dbus-run-session -- bash tests/render.sh --inside
fi
[[ $HOME == /tmp/light-render.* && $XDG_RUNTIME_DIR == "$HOME/run" ]]
export GDK_BACKEND=wayland
"$BLUR_BUILD/cosmic-comp" --no-xwayland >"$HOME/render.log" 2>&1 & comp=$!
trap 'kill ${fg:-} ${bg:-} "$comp" 2>/dev/null || true' EXIT
sleep 2
socket=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -n $socket ]] || { tail "$HOME/render.log"; exit 1; }
export WAYLAND_DISPLAY="${socket##*/}"
echo init > "$HOME/phase"
python3 tests/scene.py backdrop & bg=$!
sleep 1.5
python3 tests/scene.py panel 2>"$HOME/panel.log" & fg=$!
for mode in init open blue small suggestions; do
    echo "$mode" > "$HOME/phase"
    if [[ $mode == init ]]; then sleep 3; else sleep 1.5; fi
    cp "$HOME/geometry" "$HOME/$mode.txt"
    echo "$mode $(cat "$HOME/geometry")"
    import -window root "$HOME/$mode.png"
done
echo stop > "$HOME/phase"
wait "$fg"
unset fg
echo init > "$HOME/phase"
COSMIC_SEARCH_LIGHT_BLUR=0 python3 tests/scene.py panel & fg=$!
sleep 1.5
cp "$HOME/geometry" "$HOME/plain.txt"
import -window root "$HOME/plain.png"
echo stop > "$HOME/phase"
wait "$fg"
unset fg
python3 tests/check_pixels.py
