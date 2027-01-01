#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ ${1:-} != --inside ]]; then
    export PATH="$PWD/../blur-app-shell/build/deps/usr/bin:$PATH" LD_LIBRARY_PATH="$PWD/../blur-app-shell/build/deps/usr/lib/x86_64-linux-gnu"
    unset DISPLAY XAUTHORITY LD_PRELOAD WAYLAND_SOCKET WAYLAND_DISPLAY COSMIC_SESSION_SOCK DBUS_SESSION_BUS_ADDRESS
    export GDK_DEBUG=no-portals GTK_A11Y=none XDG_CURRENT_DESKTOP=Test
    session=$(mktemp -d /tmp/dam-native-test-XXXXXX)
    trap 'rm -rf -- "$session"' EXIT
    export HOME="$session"
    echo "Isolated display in $HOME"
    export XDG_RUNTIME_DIR="$HOME/run" GDK_BACKEND=x11 GSK_RENDERER=cairo COSMIC_BACKEND=winit LIBGL_ALWAYS_SOFTWARE=1
    export XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share" XDG_STATE_HOME="$HOME/.local/state"
    mkdir -m700 "$XDG_RUNTIME_DIR"
    xvfb-run -a -s '-screen 0 1280x800x24' dbus-run-session -- bash "$0" --inside
    exit 0
fi
[[ "$HOME" == /tmp/dam-native-test-* && "$XDG_CONFIG_HOME" == "$HOME/.config" ]]

export GDK_BACKEND=wayland GIO_USE_VFS=local GREETD_SOCK="$HOME/mock"
cp build/dam-greeter "$HOME/"
if [[ -f build/wallpaper.jpg ]]; then cp build/wallpaper.jpg "$HOME/";fi
if [[ ${TEST_THEME:-light} != fallback ]]; then
    theme="$HOME/fixture/cosmic/com.system76.CosmicTheme"
    mkdir -p "$theme.Mode/v1" "$theme.Light/v2" "$theme.Dark/v2"
    echo false > "$theme.Mode/v1/is_dark"
    echo '(base: "#199465FF",)' > "$theme.Light/v2/accent"
    echo '(base: "#F3F3F3FF",)' > "$theme.Light/v2/background"
    echo '(base: "#F6DD6A",)' > "$theme.Dark/v2/accent"
    echo '(base: "#202024FF",)' > "$theme.Dark/v2/background"
    touch "$HOME/palette"
    XDG_CONFIG_HOME="$HOME/fixture" "$HOME/dam-greeter" --sync-theme
    [[ $(od -An -tx1 "$HOME/palette" | tr -d ' ') == 00199465f3f3f3 ]]
    if [[ ${TEST_THEME:-light} == dark ]];then
        echo true > "$theme.Mode/v1/is_dark"
        XDG_CONFIG_HOME="$HOME/fixture" "$HOME/dam-greeter" --sync-theme
        [[ $(od -An -tx1 "$HOME/palette" | tr -d ' ') == 01f6dd6a202024 ]]
    fi
fi
echo 'Luna' >"$HOME/user"
python3 -B tests/mock.py & mock=$!
trap 'kill "$mock" ${comp:-} 2>/dev/null || :' EXIT
for _ in {1..60};do [[ -S "$GREETD_SOCK" ]] && break;sleep .05;done
sed "s|^base=.*|base=$HOME|" start > "$HOME/start"
chmod +x "$HOME/start"
"$HOME/start" >build/test.log 2>&1 & comp=$!
wait "$mock"
timeout 6 tail --pid="$comp" -f /dev/null
wait "$comp"

if grep -E "Gtk-WARNING|Theme parser error|CRITICAL|panicked" build/test.log; then exit 1; fi
