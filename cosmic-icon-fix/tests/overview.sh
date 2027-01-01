#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ${1:-} != --inside ]]; then
    bin="$PWD/../cosmic-switcher/target/release/cosmic-switcher"
    export TEST_BIN="${TEST_BIN:-$bin}"
    test -x "$TEST_BIN"
    deps="$PWD/../blur-app-shell/build/deps/usr"
    export PATH="$deps/bin:$PATH" LD_LIBRARY_PATH="$deps/lib/x86_64-linux-gnu"
    unset WAYLAND_DISPLAY WAYLAND_SOCKET COSMIC_SESSION_SOCK DBUS_SESSION_BUS_ADDRESS XDG_ACTIVATION_TOKEN
    real_home="$HOME"
    export HOME="$(mktemp -d "$PWD/build/session-XXXXXX")"
    echo "$HOME"
    export XDG_RUNTIME_DIR="$HOME/run" XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share" XDG_STATE_HOME="$HOME/.local/state"
    mkdir -m700 "$XDG_RUNTIME_DIR"
    mkdir -p "$XDG_DATA_HOME/applications" "$XDG_CONFIG_HOME/cosmic"
    cp -a "$real_home"/.config/cosmic/com.system76.CosmicTheme.{Light,Dark,Mode} "$XDG_CONFIG_HOME/cosmic/"
    ln -s "$real_home/.local/share/icons" "$XDG_DATA_HOME/icons"
    cp "$real_home"/.local/share/applications/wechat.desktop "$XDG_DATA_HOME/applications/"
    export GDK_DEBUG=no-portals GTK_A11Y=none XDG_CURRENT_DESKTOP=Test GDK_BACKEND=x11 GSK_RENDERER=cairo COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1
    exec xvfb-run -a -s '-screen 0 1280x900x24' dbus-run-session -- bash tests/overview.sh --inside
fi
[[ "$HOME" == "$PWD"/build/session-* && "$XDG_RUNTIME_DIR" == "$HOME/run" ]]
/usr/bin/cosmic-comp --no-xwayland >"$HOME/comp.log" 2>&1 & comp=$!
trap 'kill ${a:-} ${b:-} ${ws:-} "$comp" 2>/dev/null || true' EXIT
sleep 2
socket=$(find "$XDG_RUNTIME_DIR" -type s -name 'wayland-*' -print -quit)
[[ -n "$socket" ]]
export WAYLAND_DISPLAY="${socket##*/}" XDG_CURRENT_DESKTOP=COSMIC GDK_BACKEND=wayland
python3 tests/window.py wechat 微信 & a=$!
python3 tests/window.py com.system76.CosmicSettings 系统设置 & b=$!
sleep 2
env -u DISPLAY RUST_LOG=cosmic_switcher=debug "$TEST_BIN" >"$HOME/switcher.log" 2>&1 & ws=$!
sleep 3
switch() {
    busctl --user call local.cosmic.Switcher /local/cosmic/Switcher org.freedesktop.DbusActivation ActivateAction 'sasa{sv}' "$1" 0 0
}
for mode in mapped mapped-windows overview; do
    switch "$mode"
    sleep 2
    import -window root "$HOME/$mode.png"
    switch cancel
    sleep 1
done
grep 'Resolved icon:' "$HOME/switcher.log"
grep -q 'wechat.*com.tencent.WeChat.svg' "$HOME/switcher.log"
grep -q 'CosmicSettings.*CosmicSettings' "$HOME/switcher.log"
grep -q 'Received preview' "$HOME/switcher.log"
kill "$ws"
wait "$ws" || true
unset ws
env -u DISPLAY python3 ../cosmic-switcher/scripts/test_preview.py "$TEST_BIN" 3
env -u DISPLAY python3 ../cosmic-switcher/scripts/test_alt.py "$TEST_BIN" ../cosmic-switcher/data
echo PASS
