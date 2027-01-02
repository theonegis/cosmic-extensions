#!/bin/bash
# This test may only create real lock surfaces on its own nested compositor.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ${1:-} != --nested ]]; then
    root=$(mktemp -d /tmp/dam-lock-test-XXXXXX)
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
    local_deps="$PWD/build/lock-debs/samples/usr"
    tools="$PWD/../blur-app-shell/build/deps/usr"
    env -i HOME="$root" XDG_RUNTIME_DIR="$root/run" XDG_CONFIG_HOME="$root/config" \
      PATH="$local_deps/bin:$tools/bin:/usr/bin:/bin" LANG=zh_CN.UTF-8 GIO_USE_VFS=local GTK_USE_PORTAL=0 \
      LD_LIBRARY_PATH="$local_deps/lib/x86_64-linux-gnu:$tools/lib/x86_64-linux-gnu" \
      DBUS_SYSTEM_BUS_ADDRESS="unix:path=$root/no-system-bus" NO_AT_BRIDGE=1 \
      COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1 \
      xvfb-run -a -s '-screen 0 1280x800x24' dbus-run-session --config-file="$root/bus.conf" -- bash tests/lock.sh --nested
    exit
fi
[[ $HOME == /tmp/dam-lock-test-* && $XDG_RUNTIME_DIR == "$HOME/run" && $DISPLAY == :* ]]
[[ -z ${WAYLAND_DISPLAY:-} && -z ${WAYLAND_SOCKET:-} ]]
export GDK_BACKEND=wayland
/usr/bin/cosmic-comp --no-xwayland >"$HOME/comp.log" 2>&1 & comp=$!
trap 'kill "${locker:-$comp}" "$comp" 2>/dev/null || true' EXIT
sleep 2
socket=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -S $socket && $socket == "$XDG_RUNTIME_DIR"/wayland-* ]]
export WAYLAND_DISPLAY="$socket"
opts=(--layout="$PWD/lock/layout.xml" --style="$PWD/lock/style.css" --gtk-theme=Adwaita-dark --date-format='%-m月%-d日  %A' --time-format='%H:%M')
[[ ! -r build/wallpaper.jpg ]] || opts+=(--background="$PWD/build/wallpaper.jpg")
WAYLAND_DEBUG=client gtklock "${opts[@]}" >"$HOME/trace" 2>&1 & locker=$!
sleep 2
if ! grep -Eq 'ext_session_lock_v1[@#][0-9]+\.locked\(' "$HOME/trace" || grep -E 'CRITICAL|WARNING' "$HOME/trace"; then
    tail -30 "$HOME/trace"
    exit 1
fi
kill -0 "$locker"
python3 -B - <<'PY'
import os
from PIL import ImageGrab
im = ImageGrab.grab(xdisplay=os.environ['DISPLAY'])
assert im.size == (1280, 800)
def lights(left,top,right,bottom):
    return sum(min(im.getpixel((x,y))[:3]) > 235
               for y in range(top,bottom) for x in range(left,right))
assert lights(450, 55, 830, 220) > 2000, "clock missing"
assert lights(590, 520, 690, 650) > 200, "account missing"
assert lights(680, 650, 730, 715) > 4, "unlock button missing"
im.save('build/lock-preview.png')
PY

# A second process on an independent bus competes for the same nested seat.
if WAYLAND_DEBUG=client timeout 4 dbus-run-session --config-file="$HOME/bus.conf" -- gtklock "${opts[@]}" >"$HOME/second" 2>&1; then
    echo "Second lock unexpectedly succeeded" >&2
    exit 1
fi
grep -E 'ext_session_lock_v1[@#][0-9]+\.(locked|finished)\(' "$HOME/trace" "$HOME/second"
grep -Eq 'ext_session_lock_v1[@#][0-9]+\.finished\(' "$HOME/second"
kill -0 "$locker"
