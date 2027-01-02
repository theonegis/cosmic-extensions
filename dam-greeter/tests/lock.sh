#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ${1:-} != --nested ]]; then exec bash tests/isolate.sh tests/lock.sh; fi
[[ $HOME == /tmp/dam-native-test-* && $XDG_RUNTIME_DIR == "$HOME/run" && $DISPLAY == :* ]]
[[ -z ${WAYLAND_DISPLAY:-} && -z ${WAYLAND_SOCKET:-} ]]
# Same native preference as the desktop. No host configuration is read.
conf="$XDG_CONFIG_HOME/cosmic/com.system76.CosmicComp/v1"
mkdir -p "$conf"
echo '(start_on_login:false,show_overlay:false,increment:50,view_moves:Continuously,enable_mouse_zoom_shortcuts:false,)' > "$conf/accessibility_zoom"
export GDK_BACKEND=wayland
/usr/bin/cosmic-comp --no-xwayland >"$HOME/comp.log" 2>&1 & comp=$!
trap 'kill "$comp" 2>/dev/null || true' EXIT
sleep 2
socket=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -S $socket && $socket == "$XDG_RUNTIME_DIR"/wayland-* ]]
export WAYLAND_DISPLAY="$socket"
export XDG_SESSION_ID=test
export DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS"
unset WAYLAND_SOCKET
cp build/nested "$HOME/nested"
if [[ -f build/wallpaper.jpg ]]; then cp build/wallpaper.jpg "$HOME/"; fi
printf "\x00\x19\x94\x65\xf3\xf3\xf3" > "$HOME/palette"
timeout 46 python3 -B tests/bus.py
