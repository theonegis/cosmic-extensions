#!/bin/bash
# Exercise hotplug with two virtual monitors, no DRM devices or session sockets.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ${1:-} != inner ]];then
    test -x target/release/cosmic-overlays
    export PATH="$PWD/build/multiscreen/usr/bin:/usr/bin:/bin"
    export LD_LIBRARY_PATH="$PWD/build/multiscreen/usr/lib/x86_64-linux-gnu:$PWD/build/deps/usr/lib/x86_64-linux-gnu"
    command -v sway
    export HOME="$(mktemp -d "$PWD/build/outputs.XXXXXXXX")"
    echo "$HOME"
    unset DISPLAY XAUTHORITY WAYLAND_DISPLAY WAYLAND_SOCKET X_PRIVILEGED_WAYLAND_SOCKET COSMIC_SESSION_SOCK DBUS_SESSION_BUS_ADDRESS SWAYSOCK I3SOCK
    export XDG_RUNTIME_DIR="/proc/$$/cwd/build/$(basename "$HOME")/run" XDG_CONFIG_HOME="$HOME/.config" XDG_DATA_HOME="$HOME/.local/share" XDG_CACHE_HOME="$HOME/.cache" XDG_STATE_HOME="$HOME/.local/state"
    mkdir -m700 "$XDG_RUNTIME_DIR"
    export GIO_USE_VFS=local GDK_DEBUG=no-portals GDK_BACKEND=wayland GTK_A11Y=none XDG_CURRENT_DESKTOP=Test GSK_RENDERER=cairo
    export WLR_BACKENDS=headless WLR_HEADLESS_OUTPUTS=2 WLR_RENDERER=pixman
    dbus-run-session -- bash tests/outputs.sh inner
    if [[ ${KEEP_TEST_OUTPUT:-0} != 1 ]]; then rm -rf -- "$HOME";fi
    exit
fi
[[ "$HOME" == "$PWD"/build/outputs.* && "$XDG_RUNTIME_DIR" -ef "$HOME/run" && "$WLR_BACKENDS" == headless ]]
printf 'xwayland disable\noutput HEADLESS-1 mode 960x600\noutput HEADLESS-2 mode 1280x720\n' >"$HOME/config"
mkdir "$HOME/Desktop"
echo sample >"$HOME/Desktop/sample.txt"
sway -c "$HOME/config" >"$HOME/sway.log" 2>&1 & comp=$!
trap 'kill ${icons:-} "$comp" 2>/dev/null || :' EXIT
sleep .8
socket=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -n "$socket" ]]
export WAYLAND_DISPLAY="${socket##*/}"
export SWAYSOCK="$(find "$XDG_RUNTIME_DIR" -type s -name 'sway-ipc*' -print -quit)"
[[ "$SWAYSOCK" == "$XDG_RUNTIME_DIR"/* ]]
log="$HOME/icons.log"
WAYLAND_DEBUG=client target/release/cosmic-overlays desktop >"$log" 2>&1 & icons=$!
sleep 1
grep -E 'layer_surface.+configure\([0-9]+, (960, 600|1280, 720)\)' "$log"
test "$(grep -c 'get_layer_surface' "$log")" = 2
swaymsg output HEADLESS-2 disable
sleep .6
grep -E 'zwlr_layer_surface_v1#[0-9]+.destroy' "$log"
swaymsg output HEADLESS-2 enable
sleep .6
test "$(grep -c 'get_layer_surface' "$log")" = 3
kill -0 "$icons"
if grep -E 'CRITICAL|panicked|Gtk-WARNING' "$log";then exit 1;fi
echo "hotplug passed"
