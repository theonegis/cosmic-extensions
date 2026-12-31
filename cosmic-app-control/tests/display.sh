#!/bin/bash
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/.."
if [[ ${1:-} != --inside ]];then
    mkdir -p build
    d=$(mktemp -d "$PWD"/build/display-XXXXXXXX)
    echo "$d"
    export XDG_RUNTIME_DIR="$d" XDG_DATA_HOME="$d/data" XDG_CONFIG_HOME="$d/config" XDG_CACHE_HOME="$d/cache" XDG_STATE_HOME="$d/state"
    export PIPEWIRE_RUNTIME_DIR="$d" TEST_PANEL="${TEST_PANEL:-$HOME/.local/lib/cosmic-panel-ime/cosmic-panel}"
    mkdir -p "$d/.local/lib/blur-app-shell" "$d/data/applications"
    cp "${TEST_COMP:-$HOME/.local/lib/blur-app-shell/cosmic-comp}" "$d/.local/lib/blur-app-shell/"
    export HOME="$d" COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1 XDG_CURRENT_DESKTOP=COSMIC LANG=zh_CN.UTF-8
    deps=$PWD/../blur-app-shell/build/deps/usr
    export PATH="${CARGO_TARGET_DIR:-$PWD/target}/release:$deps/bin:/usr/bin:/bin" LD_LIBRARY_PATH="$deps/lib/x86_64-linux-gnu"
    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    unset X_PRIVILEGED_WAYLAND_SOCKET PIPEWIRE_REMOTE WAYLAND_DISPLAY WAYLAND_SOCKET DBUS_SESSION_BUS_ADDRESS COSMIC_SESSION_SOCK
    cat >"$d/bus.conf" <<'BUS'
<busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen>
<policy context="default"><allow send_destination="*"/><allow receive_sender="*"/><allow own="*"/></policy></busconfig>
BUS
    exec xvfb-run -a -s '-screen 0 1280x800x24' dbus-run-session --config-file="$d/bus.conf" -- bash tests/display.sh --inside
fi
d=$XDG_RUNTIME_DIR
[[ $HOME == "$PWD"/build/display-* && $HOME == "$d" ]]
cp data/local.cosmic.AppControl.desktop "$d/data/applications/"
cfg=$XDG_CONFIG_HOME/cosmic/com.system76.CosmicPanel
mkdir -p "$cfg/v1" "$cfg.Panel/v1"
echo '["Panel"]' >"$cfg/v1/entries"
echo 'None' >"$cfg.Panel/v1/plugins_center"
echo 'Some((["local.cosmic.AppControl"], []))' >"$cfg.Panel/v1/plugins_wings"

cc -O2 tests/helper.c -o "$d/fixture" $(pkg-config --cflags --libs gtk+-3.0)
cat >"$d/data/applications/example.fixture.desktop" <<END
[Desktop Entry]
Name=Fixture
Exec=$d/fixture
Type=Application
Icon=utilities-system-monitor
END
"$d/.local/lib/blur-app-shell/cosmic-comp" --no-xwayland >"$d/comp.log" 2>&1 & comp=$!
trap 'kill ${panel:-} "$comp" 2>/dev/null || true; wait "$comp" 2>/dev/null || true' EXIT
sleep 2
socket=$(find "$d" -type s -name 'wayland-*' -print -quit)
[[ -n $socket ]]
export WAYLAND_DISPLAY="${socket##*/}" GDK_BACKEND=wayland NO_AT_BRIDGE=1
"$d/fixture" >"$d/fixture.log" 2>&1 &
"${TEST_PANEL}" >"$d/panel.log" 2>&1 & panel=$!
sleep 3
cosmic-app-control --check
python3 tests/click.py
ps --ppid "$panel" -o pid,comm,stat
kill -0 "$panel"
