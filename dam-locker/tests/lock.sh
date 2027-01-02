#!/bin/bash
# This test may only create real lock surfaces on its own nested compositor.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ${1:-} != --nested ]]; then
    root=$(mktemp -d /tmp/dam-locker-test-XXXXXX)
    trap 'rm -rf -- "$root"' EXIT
    mkdir -m700 "$root/run"
    # Avoid activation of desktop portals and other host services on the test buses.
    cat > "$root/bus.conf" <<'BUS'
<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <policy context="default">
    <allow own="*"/>
    <allow send_destination="*"/>
    <allow receive_sender="*"/>
  </policy>
</busconfig>
BUS
    tools="$PWD/../blur-app-shell/build/deps/usr"
    env -i HOME="$root" XDG_RUNTIME_DIR="$root/run" XDG_CONFIG_HOME="$root/config" \
      PATH="$tools/bin:/usr/bin:/bin" LANG=zh_CN.UTF-8 GIO_USE_VFS=local GTK_USE_PORTAL=0 \
      LD_LIBRARY_PATH="$tools/lib/x86_64-linux-gnu" \
      DBUS_SYSTEM_BUS_ADDRESS="unix:path=$root/no-system-bus" NO_AT_BRIDGE=1 \
      COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1 \
      xvfb-run -a -s '-screen 0 1280x800x24' dbus-run-session --config-file="$root/bus.conf" -- bash tests/lock.sh --nested
    exit
fi
[[ $HOME == /tmp/dam-locker-test-* && $XDG_RUNTIME_DIR == "$HOME/run" && $DISPLAY == :* ]]
[[ -z ${WAYLAND_DISPLAY:-} && -z ${WAYLAND_SOCKET:-} ]]
export GDK_BACKEND=wayland
/usr/bin/cosmic-comp --no-xwayland >"$HOME/comp.log" 2>&1 & comp=$!
trap 'kill "${locker:-$comp}" "$comp" 2>/dev/null || true' EXIT
sleep 2
socket=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -S $socket && $socket == "$XDG_RUNTIME_DIR"/wayland-* ]]
export WAYLAND_DISPLAY="$socket"
export XDG_SESSION_ID=test
export DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS"
unset WAYLAND_SOCKET
timeout 36 python3 -B tests/bus.py
